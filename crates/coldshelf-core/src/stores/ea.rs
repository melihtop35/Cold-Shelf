//! Clean-room EA App / Origin (`__Installer/installerdata.xml`) store adapter.

use crate::error::Result;
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, Platform, StoreKind, StoreManifestFormat, StoreManifestRef};
use crate::stores::{
    calculate_dir_size, clean_store_install_path, find_candidate_executable,
    write_file_atomic_no_symlink, RestorePostAction, StoreAdapter, StoreRegistrationStatus,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
#[cfg(target_os = "windows")]
use std::io;
use std::path::{Path, PathBuf};

/// EA Games / EA App store adapter using public `__Installer/installerdata.xml` metadata.
#[derive(Debug, Default, Clone, Copy)]
pub struct EaAdapter;

fn extract_tag_text(xml: &str, tag: &str) -> Option<String> {
    let open_prefix = format!("<{tag}");
    let close_tag = format!("</{tag}>");
    let mut search_from = 0;
    while let Some(rel_start) = xml[search_from..].find(&open_prefix) {
        let start = search_from + rel_start;
        let after_name = &xml[start + open_prefix.len()..];
        let Some(first_ch) = after_name.chars().next() else {
            break;
        };
        if !matches!(first_ch, '>' | ' ' | '\t' | '\r' | '\n' | '/') {
            search_from = start + open_prefix.len();
            continue;
        }
        let Some(gt_rel) = after_name.find('>') else {
            break;
        };
        if after_name[..gt_rel].trim_end().ends_with('/') {
            search_from = start + open_prefix.len() + gt_rel + 1;
            continue;
        }
        let content_start = start + open_prefix.len() + gt_rel + 1;
        let Some(end_rel) = xml[content_start..].find(&close_tag) else {
            break;
        };
        let raw = xml[content_start..content_start + end_rel].trim();
        if !raw.is_empty() {
            return Some(decode_xml_entities(raw));
        }
        search_from = content_start + end_rel + close_tag.len();
    }
    None
}

fn extract_preferred_game_title(xml: &str) -> Option<String> {
    let mut search_from = 0;
    let mut first_match: Option<String> = None;
    while let Some(rel_start) = xml[search_from..].find("<gameTitle") {
        let start = search_from + rel_start;
        let Some(gt_rel) = xml[start..].find('>') else {
            break;
        };
        let open_slice = &xml[start..start + gt_rel + 1];
        let content_start = start + gt_rel + 1;
        let Some(end_rel) = xml[content_start..].find("</gameTitle>") else {
            break;
        };
        let val = decode_xml_entities(xml[content_start..content_start + end_rel].trim());
        if !val.is_empty() {
            if open_slice.contains("en_US") || open_slice.contains("en_GB") {
                return Some(val);
            }
            if first_match.is_none() {
                first_match = Some(val);
            }
        }
        search_from = content_start + end_rel + "</gameTitle>".len();
    }
    first_match
}

fn extract_tag_attr(xml: &str, tag: &str, attr: &str) -> Option<String> {
    let open_prefix = format!("<{tag}");
    let start = xml.find(&open_prefix)?;
    let gt_rel = xml[start..].find('>')?;
    let header = &xml[start..start + gt_rel + 1];
    let needle = format!("{attr}=\"");
    let attr_pos = header.find(&needle)?;
    let rest = &header[attr_pos + needle.len()..];
    let end_quote = rest.find('"')?;
    let val = rest[..end_quote].trim();
    if val.is_empty() {
        None
    } else {
        Some(decode_xml_entities(val))
    }
}

fn decode_xml_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn normalize_ea_exe_path(raw: &str) -> Option<String> {
    let mut cleaned = raw.trim().replace('\\', "/");
    if cleaned.starts_with('[') {
        if let Some(idx) = cleaned.find(']') {
            cleaned = cleaned[idx + 1..].trim_start_matches('/').to_owned();
        }
    }
    let cleaned = cleaned.trim_start_matches('/').to_owned();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

impl EaAdapter {
    /// Only accept a single executable explicitly declared by the matching installer metadata.
    pub fn declared_activity_executable(game: &GameEntry) -> Option<String> {
        if game.store != StoreKind::Ea {
            return None;
        }
        let xml = fs::read_to_string(Self::installer_xml_path(&game.install_path)?).ok()?;
        let id =
            extract_tag_text(&xml, "contentID").unwrap_or_else(|| game.install_dir_name.clone());
        if id != game.store_app_id || xml.matches("<filePath").count() != 1 {
            return None;
        }
        extract_tag_text(&xml, "filePath").and_then(|path| normalize_ea_exe_path(&path))
    }

    fn candidate_roots() -> Vec<PathBuf> {
        let mut roots = Vec::new();
        #[cfg(target_os = "windows")]
        {
            use crate::stores::{join_drive_root, mounted_fixed_drive_roots};
            use winreg::enums::HKEY_LOCAL_MACHINE;
            use winreg::RegKey;
            let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
            for key_path in [
                r"SOFTWARE\WOW6432Node\EA Games",
                r"SOFTWARE\EA Games",
                r"SOFTWARE\WOW6432Node\Origin Games",
                r"SOFTWARE\Origin Games",
            ] {
                if let Ok(games_key) = hklm.open_subkey(key_path) {
                    for sub_name in games_key.enum_keys().flatten() {
                        if let Ok(game_key) = games_key.open_subkey(&sub_name) {
                            if let Ok(install_dir) = game_key.get_value::<String, _>("Install Dir")
                            {
                                if !install_dir.trim().is_empty() {
                                    roots.push(PathBuf::from(install_dir.trim()));
                                }
                            }
                        }
                    }
                }
            }
            if let Ok(ea_desktop) = hklm.open_subkey(r"SOFTWARE\Electronic Arts\EA Desktop") {
                if let Ok(loc) = ea_desktop.get_value::<String, _>("InstallLocation") {
                    if !loc.trim().is_empty() {
                        roots.push(PathBuf::from(loc.trim()));
                    }
                }
            }
            if let Some(pf) = std::env::var_os("ProgramFiles") {
                roots.push(PathBuf::from(pf).join("EA Games"));
            }
            if let Some(pf86) = std::env::var_os("ProgramFiles(x86)") {
                roots.push(PathBuf::from(pf86).join("Origin Games"));
            }
            for drive in mounted_fixed_drive_roots() {
                roots.push(drive.join("EA Games"));
                roots.push(drive.join("Origin Games"));
            }
            if let Some(sys_drive) = std::env::var_os("SystemDrive") {
                roots.push(join_drive_root(&sys_drive, "EA Games"));
            }
        }
        if let Some(home) = dirs::home_dir() {
            roots.push(home.join("Games/EA"));
        }
        roots
    }

    fn installer_xml_path(dir: &Path) -> Option<PathBuf> {
        let nested = dir.join("__Installer").join("installerdata.xml");
        if nested.is_file() {
            return Some(nested);
        }
        let direct = dir.join("installerdata.xml");
        if direct.is_file() {
            return Some(direct);
        }
        None
    }

    fn scan_game_dir(dir: &Path) -> Option<GameEntry> {
        let lower_dir = dir
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if matches!(
            lower_dir.as_str(),
            "ea desktop" | "origin" | "eacoreserver" | "directx" | "vcredist" | "__installer"
        ) {
            return None;
        }
        let xml_path = Self::installer_xml_path(dir)?;
        let xml = fs::read_to_string(&xml_path).ok()?;
        let dir_name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("EA Game")
            .to_owned();

        let store_app_id = extract_tag_text(&xml, "contentID").unwrap_or_else(|| dir_name.clone());
        let title = extract_preferred_game_title(&xml)
            .or_else(|| extract_tag_text(&xml, "title"))
            .unwrap_or_else(|| dir_name.clone());
        let build_version = extract_tag_attr(&xml, "gameVersion", "version")
            .or_else(|| extract_tag_text(&xml, "gameVersion"))
            .unwrap_or_else(|| "unknown".to_owned());
        let executable_rel_path = extract_tag_text(&xml, "filePath")
            .and_then(|raw| normalize_ea_exe_path(&raw))
            .filter(|rel| dir.join(rel).is_file())
            .or_else(|| find_candidate_executable(dir));

        Some(GameEntry {
            title,
            store: StoreKind::Ea,
            store_app_id,
            build_version,
            install_path: dir.to_path_buf(),
            install_dir_name: dir_name,
            executable_rel_path,
            size_bytes: calculate_dir_size(dir),
            platform: Platform::current(),
        })
    }

    pub(crate) fn is_allowed_ea_registry_target(subkey: &str, value_name: &str) -> bool {
        if !matches!(value_name, "Install Dir" | "InstallDir") {
            return false;
        }
        let trimmed = subkey.trim();
        if trimmed.is_empty()
            || trimmed.contains("..")
            || trimmed.contains('/')
            || trimmed.chars().any(|c| c.is_control())
            || trimmed.ends_with('\\')
        {
            return false;
        }
        let lower = trimmed.to_ascii_lowercase();
        const ALLOWED_PREFIXES: &[&str] = &[
            r"software\ea games\",
            r"software\ea sports\",
            r"software\electronic arts\",
            r"software\origin games\",
            r"software\bioware\",
            r"software\maxis\",
            r"software\respawn\",
            r"software\popcap\",
            r"software\dice\",
            r"software\wow6432node\ea games\",
            r"software\wow6432node\ea sports\",
            r"software\wow6432node\electronic arts\",
            r"software\wow6432node\origin games\",
            r"software\wow6432node\bioware\",
            r"software\wow6432node\maxis\",
            r"software\wow6432node\respawn\",
            r"software\wow6432node\popcap\",
            r"software\wow6432node\dice\",
        ];
        ALLOWED_PREFIXES.iter().any(|prefix| {
            lower
                .strip_prefix(prefix)
                .is_some_and(|rest| !rest.trim().is_empty() && !rest.trim().starts_with('\\'))
        })
    }

    /// Extracts validated `(subkey, value_name)` pairs from `[HKEY_LOCAL_MACHINE\...\Install Dir]`
    /// references inside an EA `installerdata.xml`.
    pub(crate) fn extract_hklm_install_dir_targets(xml: &str) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        let needle = "[HKEY_LOCAL_MACHINE\\";
        let mut search_from = 0usize;
        while let Some(rel) = xml[search_from..].find(needle) {
            let start = search_from + rel + needle.len();
            let Some(end_rel) = xml[start..].find(']') else {
                break;
            };
            let inner = &xml[start..start + end_rel];
            if let Some(last_slash) = inner.rfind('\\') {
                let subkey = inner[..last_slash].trim();
                let value_name = inner[last_slash + 1..].trim();
                if Self::is_allowed_ea_registry_target(subkey, value_name) {
                    let dedup_key = (subkey.to_ascii_lowercase(), value_name.to_owned());
                    if seen.insert(dedup_key) {
                        out.push((subkey.to_owned(), value_name.to_owned()));
                    }
                }
            }
            search_from = start + end_rel + 1;
        }
        out
    }

    pub(crate) fn restore_snapshot_installer_xml(
        target_dir: &Path,
        snapshot_dir: Option<&Path>,
    ) -> Result<()> {
        if Self::installer_xml_path(target_dir).is_some() {
            return Ok(());
        }
        let Some(snap) = snapshot_dir else {
            return Ok(());
        };
        let src = snap.join("installerdata.xml");
        if src.is_file() {
            let dest = target_dir.join("__Installer").join("installerdata.xml");
            let bytes = fs::read(&src)?;
            write_file_atomic_no_symlink(&dest, &bytes)?;
        }
        Ok(())
    }

    fn build_ea_launch_uri(content_id: &str) -> Option<String> {
        let id = content_id.trim();
        let valid = !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':'));
        valid.then(|| format!("origin2://game/launch/?offerIds={id}"))
    }

    #[cfg(target_os = "windows")]
    fn paired_hklm_subkey(subkey: &str) -> Option<String> {
        let lower = subkey.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix(r"software\wow6432node\") {
            let offset = r"software\wow6432node\".len();
            let _ = rest;
            Some(format!(r"SOFTWARE\{}", &subkey[offset..]))
        } else if lower.starts_with(r"software\") {
            let offset = r"software\".len();
            Some(format!(r"SOFTWARE\WOW6432Node\{}", &subkey[offset..]))
        } else {
            None
        }
    }

    #[cfg(target_os = "windows")]
    fn write_ea_registry_targets(
        targets: &[(String, String)],
        install_dir_with_slash: &str,
        display_name: &str,
        locale: Option<&str>,
    ) -> std::result::Result<(), io::Error> {
        use winreg::enums::HKEY_LOCAL_MACHINE;
        use winreg::RegKey;

        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let mut all_keys: Vec<(String, String)> = Vec::new();
        let mut seen = BTreeSet::new();
        for (subkey, val_name) in targets {
            if seen.insert((subkey.to_ascii_lowercase(), val_name.clone())) {
                all_keys.push((subkey.clone(), val_name.clone()));
            }
            if let Some(paired) = Self::paired_hklm_subkey(subkey) {
                if seen.insert((paired.to_ascii_lowercase(), val_name.clone())) {
                    all_keys.push((paired, val_name.clone()));
                }
            }
        }

        let mut wrote_any = false;
        let mut last_perm_err: Option<io::Error> = None;
        for (subkey, val_name) in all_keys {
            match hklm.create_subkey(&subkey) {
                Ok((reg_key, _)) => {
                    reg_key.set_value(&val_name, &install_dir_with_slash)?;
                    reg_key.set_value("DisplayName", &display_name)?;
                    if let Some(loc) = locale.filter(|l| !l.trim().is_empty()) {
                        reg_key.set_value("Locale", &loc.trim())?;
                    }
                    wrote_any = true;
                }
                Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
                    last_perm_err = Some(err);
                }
                Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
                Err(err) => return Err(err),
            }
        }
        if !wrote_any {
            if let Some(err) = last_perm_err {
                return Err(err);
            }
        }
        Ok(())
    }

    /// Scans only the provided EA root or game directories (without host auto-discovery).
    pub fn scan_paths_only(&self, roots: &[PathBuf]) -> Vec<GameEntry> {
        let mut search_roots = BTreeSet::new();
        for p in roots {
            if p.is_dir() {
                search_roots.insert(p.clone());
            }
        }

        let mut games = Vec::new();
        let mut seen_ids = BTreeSet::new();

        for root in search_roots {
            if let Some(direct) = Self::scan_game_dir(&root) {
                if seen_ids.insert(direct.store_app_id.clone()) {
                    games.push(direct);
                }
                continue;
            }
            let Ok(children) = fs::read_dir(&root) else {
                continue;
            };
            for child in children.flatten() {
                let path = child.path();
                if path.is_dir() {
                    if let Some(game) = Self::scan_game_dir(&path) {
                        if seen_ids.insert(game.store_app_id.clone()) {
                            games.push(game);
                        }
                    }
                }
            }
        }

        games.sort_by(|a, b| a.title.cmp(&b.title));
        games
    }
}

impl StoreAdapter for EaAdapter {
    fn store_kind(&self) -> StoreKind {
        StoreKind::Ea
    }

    fn detect_libraries(&self) -> Vec<PathBuf> {
        Self::candidate_roots()
            .into_iter()
            .filter(|p| p.is_dir())
            .collect()
    }

    fn scan_games(&self, custom_paths: &[PathBuf]) -> Result<Vec<GameEntry>> {
        let mut roots = self.detect_libraries();
        roots.extend(custom_paths.iter().cloned());
        Ok(self.scan_paths_only(&roots))
    }

    fn prepare_snapshot(&self, game: &GameEntry) -> Result<StoreManifestRef> {
        let mut metadata = BTreeMap::new();
        metadata.insert("content_id".to_owned(), game.store_app_id.clone());
        metadata.insert("build_version".to_owned(), game.build_version.clone());

        let mut snapshot_files = Vec::new();
        if let Some(xml_path) = Self::installer_xml_path(&game.install_path) {
            snapshot_files.push("installerdata.xml".to_owned());
            if let Ok(xml) = fs::read_to_string(&xml_path) {
                let targets = Self::extract_hklm_install_dir_targets(&xml);
                if let Some((subkey, value_name)) = targets.first() {
                    metadata.insert("registry_key".to_owned(), subkey.clone());
                    metadata.insert("registry_value".to_owned(), value_name.clone());

                    #[cfg(target_os = "windows")]
                    {
                        use winreg::enums::HKEY_LOCAL_MACHINE;
                        use winreg::RegKey;
                        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
                        let mut keys_to_try = vec![subkey.clone()];
                        if let Some(paired) = Self::paired_hklm_subkey(subkey) {
                            keys_to_try.push(paired);
                        }
                        for key_path in keys_to_try {
                            if let Ok(reg_key) = hklm.open_subkey(&key_path) {
                                if let Ok(loc) = reg_key.get_value::<String, _>("Locale") {
                                    if !loc.trim().is_empty() {
                                        metadata.insert("locale".to_owned(), loc.trim().to_owned());
                                    }
                                }
                                if let Ok(guid) = reg_key.get_value::<String, _>("Product GUID") {
                                    if !guid.trim().is_empty() {
                                        metadata.insert(
                                            "product_guid".to_owned(),
                                            guid.trim().to_owned(),
                                        );
                                    }
                                }
                                break;
                            }
                        }
                    }
                }
            }
        }

        Ok(StoreManifestRef {
            format: StoreManifestFormat::EaInstaller,
            snapshot_files,
            metadata,
        })
    }

    fn register_restored_game(
        &self,
        target_dir: &Path,
        manifest: &ArchiveManifest,
        snapshot_dir: Option<&Path>,
    ) -> Result<RestorePostAction> {
        let clean_target = clean_store_install_path(target_dir);
        Self::restore_snapshot_installer_xml(&clean_target, snapshot_dir)?;

        let content_id = manifest
            .store_manifest
            .metadata
            .get("content_id")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| manifest.game.store_app_id.trim());
        let launch_uri = Self::build_ea_launch_uri(content_id);

        #[cfg(target_os = "windows")]
        {
            let mut targets = Self::installer_xml_path(&clean_target)
                .and_then(|p| fs::read_to_string(p).ok())
                .map(|xml| Self::extract_hklm_install_dir_targets(&xml))
                .unwrap_or_default();

            if targets.is_empty() {
                if let (Some(k), v) = (
                    manifest.store_manifest.metadata.get("registry_key"),
                    manifest
                        .store_manifest
                        .metadata
                        .get("registry_value")
                        .map(String::as_str)
                        .unwrap_or("Install Dir"),
                ) {
                    if Self::is_allowed_ea_registry_target(k, v) {
                        targets.push((k.clone(), v.to_owned()));
                    }
                }
            }

            if targets.is_empty() {
                let dir_name = clean_target
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && !s.contains('\\') && !s.contains('/'))
                    .unwrap_or("EAGame");
                let fallback_key = format!(r"SOFTWARE\EA Games\{dir_name}");
                if Self::is_allowed_ea_registry_target(&fallback_key, "Install Dir") {
                    targets.push((fallback_key, "Install Dir".to_owned()));
                }
            }

            if !targets.is_empty() {
                let mut install_dir = clean_target.to_string_lossy().into_owned();
                if !install_dir.ends_with('\\') {
                    install_dir.push('\\');
                }
                let locale = manifest
                    .store_manifest
                    .metadata
                    .get("locale")
                    .map(String::as_str);
                match Self::write_ea_registry_targets(
                    &targets,
                    &install_dir,
                    &manifest.game.title,
                    locale,
                ) {
                    Ok(()) => {
                        return Ok(RestorePostAction {
                            message: format!(
                                "Registered EA game '{}' at {}. Restart EA App if it is currently running so it appears ready to play.",
                                manifest.game.title,
                                clean_target.display()
                            ),
                            launch_uri,
                            registration_status: StoreRegistrationStatus::Registered,
                            requires_launcher_restart: true,
                        });
                    }
                    Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
                        return Ok(RestorePostAction {
                            message: format!(
                                "EA game '{}' restored at {}, but registering it in Windows HKLM registry requires administrator permission.",
                                manifest.game.title,
                                clean_target.display()
                            ),
                            launch_uri,
                            registration_status: StoreRegistrationStatus::RequiresElevation,
                            requires_launcher_restart: false,
                        });
                    }
                    Err(err) => return Err(err.into()),
                }
            }
        }

        Ok(RestorePostAction {
            message: format!(
                "EA game '{}' restored at {}. In EA App, choose Download and point it to this folder (or launch directly if DRM-free) to verify files.",
                manifest.game.title,
                clean_target.display()
            ),
            launch_uri,
            registration_status: StoreRegistrationStatus::ManualActionRequired,
            requires_launcher_restart: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn scans_ea_installerdata_xml_fixture() {
        let root = tempdir().unwrap();
        let game_dir = root.path().join("Mass Effect");
        let installer_dir = game_dir.join("__Installer");
        fs::create_dir_all(&installer_dir).unwrap();
        fs::write(game_dir.join("MassEffect.exe"), b"MZ-ea").unwrap();
        fs::write(
            installer_dir.join("installerdata.xml"),
            r#"<DiPManifest version="4.0">
                <contentIDs><contentID>10112233</contentID></contentIDs>
                <gameTitles>
                    <gameTitle locale="fr_FR">Mass Effect FR</gameTitle>
                    <gameTitle locale="en_US">Mass Effect Legendary</gameTitle>
                </gameTitles>
                <buildMetaData>
                    <gameVersion version="1.0.42.0"/>
                </buildMetaData>
                <runtime>
                    <launcher>
                        <filePath>[InstallDir]\MassEffect.exe</filePath>
                    </launcher>
                </runtime>
            </DiPManifest>"#,
        )
        .unwrap();

        let games = EaAdapter.scan_paths_only(&[root.path().to_path_buf()]);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].store, StoreKind::Ea);
        assert_eq!(games[0].store_app_id, "10112233");
        assert_eq!(games[0].title, "Mass Effect Legendary");
        assert_eq!(games[0].build_version, "1.0.42.0");
        assert_eq!(
            games[0].executable_rel_path.as_deref(),
            Some("MassEffect.exe")
        );
    }

    #[test]
    fn extracts_only_allowlisted_ea_hklm_targets_and_restores_installer_xml() {
        let xml = r#"<DiPManifest version="4.0">
            <runtime>
                <launcher>
                    <filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\EA Sports\EA SPORTS FC 27\Install Dir]Game.exe</filePath>
                </launcher>
                <launcher>
                    <filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Run\Evil]evil.exe</filePath>
                </launcher>
                <launcher>
                    <filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\EA Games\..\Evil\Install Dir]evil.exe</filePath>
                </launcher>
            </runtime>
        </DiPManifest>"#;

        let targets = EaAdapter::extract_hklm_install_dir_targets(xml);
        assert_eq!(
            targets,
            vec![(
                r"SOFTWARE\EA Sports\EA SPORTS FC 27".to_owned(),
                "Install Dir".to_owned()
            )]
        );
        assert!(!EaAdapter::is_allowed_ea_registry_target(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run",
            "Install Dir"
        ));
        assert!(!EaAdapter::is_allowed_ea_registry_target(
            r"SOFTWARE\EA Games\Valid",
            "NotInstallDir"
        ));

        let tmp = tempdir().unwrap();
        let game_dir = tmp.path().join("EA Games").join("FC 27");
        let snap_dir = tmp.path().join("snapshot");
        fs::create_dir_all(&game_dir).unwrap();
        fs::create_dir_all(&snap_dir).unwrap();
        fs::write(snap_dir.join("installerdata.xml"), xml).unwrap();

        EaAdapter::restore_snapshot_installer_xml(&game_dir, Some(&snap_dir)).unwrap();
        assert!(game_dir.join("__Installer").join("installerdata.xml").is_file());
    }
}
