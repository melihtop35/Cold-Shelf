//! Clean-room EA App / Origin (`__Installer/installerdata.xml`) store adapter.

use crate::error::Result;
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, Platform, StoreKind, StoreManifestFormat, StoreManifestRef};
use crate::stores::{
    calculate_dir_size, find_candidate_executable, RestorePostAction, StoreAdapter,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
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
        if Self::installer_xml_path(&game.install_path).is_some() {
            snapshot_files.push("installerdata.xml".to_owned());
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
        _snapshot_dir: Option<&Path>,
    ) -> Result<RestorePostAction> {
        Ok(RestorePostAction {
            message: format!(
                "EA game '{}' restored at {}. In EA App, choose Download and point it to this folder (or launch directly if DRM-free) to verify files.",
                manifest.game.title,
                target_dir.display()
            ),
            launch_uri: None,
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
}
