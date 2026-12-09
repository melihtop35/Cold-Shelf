//! 3-tier dynamic Xbox / PC Game Pass / Microsoft Store local discovery adapter.
//!
//! Tier 1: Dynamic `.GamingRoot` (`RGBX` + UTF-16LE relative folder) across all mounted fixed volumes.
//! Tier 2: Windows `GamingServices` & `AppModel\Repository\Packages` registry discovery (catches
//!         `WindowsApps` & protected installs while filtering out system utilities and DLCs).
//! Tier 3: Archival capability check distinguishing readable GDK folders from OS-protected/encrypted
//!         `WindowsApps` containers without crashing on `Access Denied`.

use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, Platform, StoreKind, StoreManifestFormat, StoreManifestRef};
use crate::stores::{
    calculate_dir_size, clean_store_install_path, find_candidate_executable,
    mounted_fixed_drive_roots, write_file_atomic_no_symlink, RestorePostAction, StoreAdapter,
    StoreRegistrationStatus,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Archival capability classification for a locally detected Xbox/Microsoft Store installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XboxArchivalCapability {
    ReadableGdk,
    ProtectedOrEncrypted,
}

/// Inspects whether an installed Xbox/GDK directory is directly readable or OS-protected/encrypted.
pub fn inspect_xbox_archival_capability(install_path: &Path) -> XboxArchivalCapability {
    let lower = install_path.to_string_lossy().to_ascii_lowercase();
    if lower.contains("windowsapps") || lower.contains("\\mutable") || lower.contains("/mutable") {
        return XboxArchivalCapability::ProtectedOrEncrypted;
    }
    if fs::read_dir(install_path).is_err() {
        return XboxArchivalCapability::ProtectedOrEncrypted;
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_ENCRYPTED: u32 = 0x0000_4000;
        let check_encrypted = |p: &Path| -> bool {
            fs::metadata(p)
                .map(|m| (m.file_attributes() & FILE_ATTRIBUTE_ENCRYPTED) != 0)
                .unwrap_or(false)
        };
        if check_encrypted(install_path) || check_encrypted(&install_path.join("Content")) {
            return XboxArchivalCapability::ProtectedOrEncrypted;
        }
        if let Ok(entries) = fs::read_dir(install_path.join("Content")) {
            for entry in entries.flatten().take(12) {
                let p = entry.path();
                if p.extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                    && check_encrypted(&p)
                {
                    return XboxArchivalCapability::ProtectedOrEncrypted;
                }
            }
        }
    }

    XboxArchivalCapability::ReadableGdk
}

/// Convenience predicate indicating whether archiving should be blocked for an Xbox path.
pub fn is_xbox_install_protected(install_path: &Path) -> bool {
    inspect_xbox_archival_capability(install_path) == XboxArchivalCapability::ProtectedOrEncrypted
}

/// Parses a Windows `.GamingRoot` binary pointer (`"RGBX"` magic + u32 version + UTF-16LE relative path).
pub fn parse_gaming_root_bytes(bytes: &[u8]) -> Option<PathBuf> {
    if bytes.len() < 10 || &bytes[0..4] != b"RGBX" {
        return None;
    }
    let payload = &bytes[8..];
    let mut u16_units = Vec::with_capacity(payload.len() / 2);
    for &pair in payload.as_chunks::<2>().0 {
        let code = u16::from_le_bytes(pair);
        if code == 0 {
            break;
        }
        u16_units.push(code);
    }
    if u16_units.is_empty() {
        return None;
    }
    let decoded = String::from_utf16(&u16_units).ok()?;
    let trimmed = decoded.trim().trim_matches(['\\', '/']);
    if trimmed.is_empty() || trimmed.contains("..") {
        return None;
    }
    Some(PathBuf::from(trimmed))
}

fn decode_xml_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn extract_attr(slice: &str, attr: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let needle = format!("{attr}={quote}");
        if let Some(pos) = slice.find(&needle) {
            let rest = &slice[pos + needle.len()..];
            if let Some(end) = rest.find(quote) {
                let val = rest[..end].trim();
                if !val.is_empty() {
                    return Some(decode_xml_entities(val));
                }
            }
        }
    }
    None
}

fn extract_element_attr(xml: &str, tag: &str, attr: &str) -> Option<String> {
    let open = format!("<{tag}");
    let mut search_from = 0usize;
    while let Some(rel) = xml[search_from..].find(&open) {
        let start = search_from + rel;
        let after = &xml[start + open.len()..];
        let Some(next_ch) = after.chars().next() else {
            break;
        };
        if !matches!(next_ch, '>' | ' ' | '\t' | '\r' | '\n' | '/') {
            search_from = start + open.len();
            continue;
        }
        let end = xml[start..].find('>')?;
        if let Some(found) = extract_attr(&xml[start..start + end + 1], attr) {
            return Some(found);
        }
        search_from = start + end + 1;
    }
    None
}

pub(crate) fn xbox_package_identity_name(install_path: &Path) -> Option<String> {
    for rel in [
        ["Content", "MicrosoftGame.config"].as_slice(),
        ["MicrosoftGame.config"].as_slice(),
        ["Content", "AppxManifest.xml"].as_slice(),
        ["AppxManifest.xml"].as_slice(),
    ] {
        let mut candidate = install_path.to_path_buf();
        for part in rel {
            candidate.push(part);
        }
        let Ok(meta) = fs::symlink_metadata(&candidate) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.file_type().is_file() || meta.len() > 1_048_576 {
            continue;
        }
        if let Ok(xml) = fs::read_to_string(&candidate) {
            if let Some(name) = extract_element_attr(&xml, "Identity", "Name") {
                if !name.is_empty() && !name.contains(['/', '\\', '\0']) {
                    return Some(name);
                }
            }
        }
    }
    None
}

fn extract_tag_text(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut search_from = 0usize;
    while let Some(rel) = xml[search_from..].find(&open) {
        let start = search_from + rel;
        let after = &xml[start + open.len()..];
        let Some(next_ch) = after.chars().next() else {
            break;
        };
        if !matches!(next_ch, '>' | ' ' | '\t' | '\r' | '\n') {
            search_from = start + open.len();
            continue;
        }
        let gt_rel = after.find('>')?;
        let content_start = start + open.len() + gt_rel + 1;
        let end_rel = xml[content_start..].find(&close)?;
        let raw = xml[content_start..content_start + end_rel].trim();
        if !raw.is_empty() {
            return Some(decode_xml_entities(raw));
        }
        search_from = content_start + end_rel + close.len();
    }
    None
}

fn is_valid_display_name(raw: &str) -> bool {
    let t = raw.trim();
    !t.is_empty() && !t.to_ascii_lowercase().starts_with("ms-resource:")
}

fn is_dlc_or_non_game_manifest(combined_xml: &str) -> bool {
    let lower = combined_xml.to_ascii_lowercase();
    if lower.contains("<mainpackagedependency")
        || lower.contains("framework=\"true\"")
        || lower.contains("framework='true'")
        || lower.contains("resourcepackage=\"true\"")
        || lower.contains("resourcepackage='true'")
    {
        return true;
    }
    // Must declare a launchable game executable or application entry.
    let has_exe = lower.contains("<executable ")
        || lower.contains("<application ")
        || lower.contains("executable=\"");
    !has_exe
}

fn looks_like_store_id(s: &str) -> bool {
    let t = s.trim();
    t.len() == 12 && t.chars().all(|c| c.is_ascii_alphanumeric())
}

#[cfg(target_os = "windows")]
fn clean_package_fallback_title(package_name: &str) -> String {
    let base = package_name.split('_').next().unwrap_or(package_name);
    let after_dot = base.rsplit('.').next().unwrap_or(base).trim();
    if after_dot.is_empty() {
        base.to_owned()
    } else {
        after_dot.to_owned()
    }
}

/// Read-only / 3-tier Xbox PC (`MicrosoftGame.config`, `AppxManifest.xml`, `.GamingRoot`,
/// and `GamingServices` registry) store adapter.
#[derive(Debug, Default, Clone, Copy)]
pub struct XboxAdapter;

impl XboxAdapter {
    /// Use a uniquely declared application executable, never the scan's guessed fallback.
    pub fn declared_activity_executable(game: &GameEntry) -> Option<String> {
        if game.store != StoreKind::Xbox {
            return None;
        }
        for (path, in_content, tag, attr) in [
            (
                game.install_path
                    .join("Content")
                    .join("MicrosoftGame.config"),
                true,
                "Executable",
                "Name",
            ),
            (
                game.install_path.join("MicrosoftGame.config"),
                false,
                "Executable",
                "Name",
            ),
            (
                game.install_path.join("Content").join("AppxManifest.xml"),
                true,
                "Application",
                "Executable",
            ),
            (
                game.install_path.join("AppxManifest.xml"),
                false,
                "Application",
                "Executable",
            ),
        ] {
            if !path.is_file() {
                continue;
            }
            let xml = fs::read_to_string(path).ok()?;
            let id = extract_tag_text(&xml, "StoreId")
                .filter(|value| looks_like_store_id(value))
                .or_else(|| extract_element_attr(&xml, "Identity", "Name"))
                .unwrap_or_else(|| game.install_dir_name.clone());
            if id != game.store_app_id || xml.matches(&format!("<{tag} ")).count() != 1 {
                return None;
            }
            let executable = extract_element_attr(&xml, tag, attr)?.replace('\\', "/");
            let executable = executable.trim_start_matches('/');
            return Some(
                if in_content && !executable.to_ascii_lowercase().starts_with("content/") {
                    format!("Content/{executable}")
                } else {
                    executable.to_owned()
                },
            );
        }
        None
    }

    fn default_xbox_roots() -> Vec<PathBuf> {
        let mut roots = BTreeSet::new();

        for drive in mounted_fixed_drive_roots() {
            let gaming_root_file = drive.join(".GamingRoot");
            if let Ok(bytes) = fs::read(&gaming_root_file) {
                if let Some(rel) = parse_gaming_root_bytes(&bytes) {
                    let resolved = drive.join(rel);
                    if resolved.is_dir() {
                        roots.insert(resolved);
                    }
                }
            }
            let standard = drive.join("XboxGames");
            if standard.is_dir() {
                roots.insert(standard);
            }
        }

        #[cfg(target_os = "windows")]
        if roots.is_empty() {
            use crate::stores::join_drive_root;
            if let Some(sys_drive) = std::env::var_os("SystemDrive") {
                let candidate = join_drive_root(&sys_drive, "XboxGames");
                if candidate.is_dir() {
                    roots.insert(candidate);
                }
            }
        }

        roots.into_iter().collect()
    }

    fn scan_game_dir_with_identity(dir: &Path) -> Option<(GameEntry, Option<String>)> {
        let mg_content = dir.join("Content").join("MicrosoftGame.config");
        let mg_root = dir.join("MicrosoftGame.config");
        let appx_content = dir.join("Content").join("AppxManifest.xml");
        let appx_root = dir.join("AppxManifest.xml");

        let (mg_xml, mg_in_content) = if mg_content.is_file() {
            (fs::read_to_string(&mg_content).ok(), true)
        } else if mg_root.is_file() {
            (fs::read_to_string(&mg_root).ok(), false)
        } else {
            (None, false)
        };

        let (appx_xml, appx_in_content) = if appx_content.is_file() {
            (fs::read_to_string(&appx_content).ok(), true)
        } else if appx_root.is_file() {
            (fs::read_to_string(&appx_root).ok(), false)
        } else {
            (None, false)
        };

        if mg_xml.is_none() && appx_xml.is_none() {
            return None;
        }

        let combined = format!(
            "{}\n{}",
            mg_xml.as_deref().unwrap_or(""),
            appx_xml.as_deref().unwrap_or("")
        );
        if is_dlc_or_non_game_manifest(&combined) {
            return None;
        }

        let dir_name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Xbox Game")
            .to_owned();

        let identity_name = mg_xml
            .as_deref()
            .and_then(|x| extract_element_attr(x, "Identity", "Name"))
            .or_else(|| {
                appx_xml
                    .as_deref()
                    .and_then(|x| extract_element_attr(x, "Identity", "Name"))
            });

        let store_id = mg_xml
            .as_deref()
            .and_then(|x| extract_tag_text(x, "StoreId"))
            .filter(|s| looks_like_store_id(s));

        let store_app_id = store_id
            .or_else(|| identity_name.clone())
            .unwrap_or_else(|| dir_name.clone());

        let title = mg_xml
            .as_deref()
            .and_then(|x| extract_element_attr(x, "ShellVisuals", "DefaultDisplayName"))
            .filter(|s| is_valid_display_name(s))
            .or_else(|| {
                appx_xml
                    .as_deref()
                    .and_then(|x| extract_tag_text(x, "DisplayName"))
                    .filter(|s| is_valid_display_name(s))
            })
            .or_else(|| {
                mg_xml
                    .as_deref()
                    .and_then(|x| extract_element_attr(x, "ShellVisuals", "Description"))
                    .filter(|s| is_valid_display_name(s))
            })
            .unwrap_or_else(|| dir_name.clone());

        let build_version = mg_xml
            .as_deref()
            .and_then(|x| extract_element_attr(x, "Identity", "Version"))
            .or_else(|| {
                appx_xml
                    .as_deref()
                    .and_then(|x| extract_element_attr(x, "Identity", "Version"))
            })
            .unwrap_or_else(|| "unknown".to_owned());

        let raw_exe = mg_xml
            .as_deref()
            .and_then(|x| extract_element_attr(x, "Executable", "Name"))
            .map(|e| (e, mg_in_content))
            .or_else(|| {
                appx_xml
                    .as_deref()
                    .and_then(|x| extract_element_attr(x, "Application", "Executable"))
                    .map(|e| (e, appx_in_content))
            });

        let executable_rel_path = raw_exe
            .map(|(exe, in_content)| {
                let norm = exe.replace('\\', "/").trim_start_matches('/').to_owned();
                if in_content && !norm.to_ascii_lowercase().starts_with("content/") {
                    format!("Content/{norm}")
                } else {
                    norm
                }
            })
            .or_else(|| {
                find_candidate_executable(&dir.join("Content")).map(|e| format!("Content/{e}"))
            })
            .or_else(|| find_candidate_executable(dir));

        let size_bytes = calculate_dir_size(dir);

        Some((
            GameEntry {
                title,
                store: StoreKind::Xbox,
                store_app_id,
                build_version,
                install_path: dir.to_path_buf(),
                install_dir_name: dir_name,
                executable_rel_path,
                size_bytes,
                platform: Platform::current(),
            },
            identity_name,
        ))
    }

    #[cfg(target_os = "windows")]
    fn scan_gaming_services_registry(
        seen_ids: &mut BTreeSet<String>,
        seen_identities: &mut BTreeSet<String>,
        seen_paths: &mut BTreeSet<String>,
        games: &mut Vec<GameEntry>,
    ) {
        use std::collections::HashSet;
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        use winreg::RegKey;

        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let mut reg_candidates: Vec<(String, Option<PathBuf>)> = Vec::new();
        let mut game_config_packages: HashSet<String> = HashSet::new();

        if let Ok(gc_key) = hklm.open_subkey(r"SOFTWARE\Microsoft\GamingServices\GameConfig") {
            for sub in gc_key.enum_keys().flatten() {
                game_config_packages.insert(sub.to_ascii_lowercase());
            }
        }

        if let Ok(root_key) =
            hklm.open_subkey(r"SOFTWARE\Microsoft\GamingServices\PackageRepository\Root")
        {
            for guid_name in root_key.enum_keys().flatten() {
                if let Ok(guid_key) = root_key.open_subkey(&guid_name) {
                    for pkg_key_name in guid_key.enum_keys().flatten() {
                        if let Ok(entry_key) = guid_key.open_subkey(&pkg_key_name) {
                            let pkg_full: String = entry_key
                                .get_value::<String, _>("Package")
                                .unwrap_or_default();
                            let root_str: String =
                                entry_key.get_value::<String, _>("Root").unwrap_or_default();
                            let clean_root = root_str
                                .trim()
                                .trim_start_matches(r"\\?\")
                                .trim_end_matches(['\\', '/'])
                                .to_owned();
                            if !pkg_full.is_empty() {
                                game_config_packages.insert(pkg_full.to_ascii_lowercase());
                                let path_opt =
                                    (!clean_root.is_empty()).then(|| PathBuf::from(clean_root));
                                reg_candidates.push((pkg_full, path_opt));
                            }
                        }
                    }
                }
            }
        }

        // Also inspect AppModel Repository Packages ONLY when confirmed by GamingServices OR MicrosoftGame.config
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(app_pkgs) = hkcu.open_subkey(
            r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages",
        ) {
            for pkg_full in app_pkgs.enum_keys().flatten() {
                if let Ok(pkg_key) = app_pkgs.open_subkey(&pkg_full) {
                    let folder: String = pkg_key
                        .get_value::<String, _>("PackageRootFolder")
                        .unwrap_or_default();
                    if folder.trim().is_empty() {
                        continue;
                    }
                    let path = PathBuf::from(folder.trim());
                    let is_gaming_pkg = game_config_packages.contains(&pkg_full.to_ascii_lowercase())
                        || path.join("MicrosoftGame.config").is_file()
                        || path.join("Content").join("MicrosoftGame.config").is_file();
                    if is_gaming_pkg {
                        reg_candidates.push((pkg_full, Some(path)));
                    }
                }
            }
        }

        for (pkg_full, root_opt) in reg_candidates {
            let pkg_identity = pkg_full.split('_').next().unwrap_or(&pkg_full).to_owned();
            if seen_identities.contains(&pkg_identity.to_ascii_lowercase()) {
                continue;
            }
            if let Some(root_path) = root_opt {
                let norm_path = root_path
                    .to_string_lossy()
                    .replace('\\', "/")
                    .trim_end_matches('/')
                    .to_ascii_lowercase();
                if seen_paths.contains(&norm_path) {
                    continue;
                }

                // Prefer direct manifest scan when directory is readable
                if let Some((game, ident)) = Self::scan_game_dir_with_identity(&root_path) {
                    seen_paths.insert(norm_path);
                    if let Some(id) = ident {
                        seen_identities.insert(id.to_ascii_lowercase());
                    }
                    seen_identities.insert(pkg_identity.to_ascii_lowercase());
                    if seen_ids.insert(game.store_app_id.clone()) {
                        games.push(game);
                    }
                    continue;
                }

                // Also check if root_path is a protected WindowsApps folder confirmed by GamingServices
                // (but skip obvious DLC/PreorderContent entries by inspecting package name if unreadable)
                let lower_pkg = pkg_full.to_ascii_lowercase();
                if lower_pkg.contains("preorder") || lower_pkg.contains("framework") {
                    continue;
                }
                if is_xbox_install_protected(&root_path)
                    && game_config_packages.contains(&lower_pkg)
                {
                    let version = pkg_full
                        .split('_')
                        .nth(1)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("unknown")
                        .to_owned();
                    let fallback_title = clean_package_fallback_title(&pkg_full);
                    seen_paths.insert(norm_path);
                    seen_identities.insert(pkg_identity.to_ascii_lowercase());
                    if seen_ids.insert(pkg_identity.clone()) {
                        games.push(GameEntry {
                            title: fallback_title,
                            store: StoreKind::Xbox,
                            store_app_id: pkg_identity,
                            build_version: version,
                            install_path: root_path.clone(),
                            install_dir_name: root_path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or(&pkg_full)
                                .to_owned(),
                            executable_rel_path: None,
                            size_bytes: calculate_dir_size(&root_path),
                            platform: Platform::current(),
                        });
                    }
                }
            }
        }
    }

    fn scan_roots_internal(
        &self,
        roots: &[PathBuf],
        include_registry_tier2: bool,
    ) -> Vec<GameEntry> {
        let mut games = Vec::new();
        let mut seen_ids = BTreeSet::new();
        let mut seen_identities = BTreeSet::new();
        let mut seen_paths = BTreeSet::new();

        for root in roots {
            if !root.is_dir() {
                continue;
            }
            if let Some((direct, ident)) = Self::scan_game_dir_with_identity(root) {
                let norm_path = direct
                    .install_path
                    .to_string_lossy()
                    .replace('\\', "/")
                    .trim_end_matches('/')
                    .to_ascii_lowercase();
                seen_paths.insert(norm_path);
                if let Some(id) = ident {
                    seen_identities.insert(id.to_ascii_lowercase());
                }
                if seen_ids.insert(direct.store_app_id.clone()) {
                    games.push(direct);
                }
                continue;
            }
            let Ok(children) = fs::read_dir(root) else {
                continue;
            };
            for child in children.flatten() {
                let path = child.path();
                if path.is_dir() {
                    if let Some((game, ident)) = Self::scan_game_dir_with_identity(&path) {
                        let norm_path = game
                            .install_path
                            .to_string_lossy()
                            .replace('\\', "/")
                            .trim_end_matches('/')
                            .to_ascii_lowercase();
                        seen_paths.insert(norm_path);
                        if let Some(id) = ident {
                            seen_identities.insert(id.to_ascii_lowercase());
                        }
                        if seen_ids.insert(game.store_app_id.clone()) {
                            games.push(game);
                        }
                    }
                }
            }
        }

        #[cfg(target_os = "windows")]
        if include_registry_tier2 {
            Self::scan_gaming_services_registry(
                &mut seen_ids,
                &mut seen_identities,
                &mut seen_paths,
                &mut games,
            );
        }
        #[cfg(not(target_os = "windows"))]
        let _ = include_registry_tier2;

        games.sort_by_key(|g| g.title.to_lowercase());
        games
    }

    pub(crate) fn build_xbox_launch_uri(store_id: &str) -> Option<String> {
        let trimmed = store_id.trim();
        looks_like_store_id(trimmed).then(|| format!("msxbox://game/?productId={trimmed}"))
    }

    pub(crate) fn restore_snapshot_game_config(
        target_dir: &Path,
        snapshot_dir: Option<&Path>,
    ) -> Result<()> {
        let content_cfg = target_dir.join("Content").join("MicrosoftGame.config");
        let root_cfg = target_dir.join("MicrosoftGame.config");
        if content_cfg.exists() || root_cfg.exists() {
            return Ok(());
        }
        let Some(snap) = snapshot_dir else {
            return Ok(());
        };
        let src = snap.join("MicrosoftGame.config");
        if src.is_file() {
            let dest = if target_dir.join("Content").is_dir() {
                content_cfg
            } else {
                root_cfg
            };
            let bytes = fs::read(&src)?;
            write_file_atomic_no_symlink(&dest, &bytes)?;
        }
        Ok(())
    }

    #[cfg(target_os = "windows")]
    fn find_appx_manifest_no_symlink(target_dir: &Path) -> Result<Option<PathBuf>> {
        for candidate in [
            target_dir.join("Content").join("AppxManifest.xml"),
            target_dir.join("AppxManifest.xml"),
        ] {
            match fs::symlink_metadata(&candidate) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    return Err(ColdShelfError::InvalidPath(format!(
                        "refusing to register symbolic link '{}'",
                        candidate.display()
                    )));
                }
                Ok(meta) if meta.is_file() => return Ok(Some(candidate)),
                Ok(_) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(err.into()),
            }
        }
        Ok(None)
    }

    #[cfg(target_os = "windows")]
    fn register_appx_manifest(manifest_path: &Path) -> bool {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Add-AppxPackage -Register -DisableDevelopmentMode -Path $env:COLDSHELF_APPX_MANIFEST",
            ])
            .env("COLDSHELF_APPX_MANIFEST", manifest_path)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|output| output.status.success())
    }

    /// Scans only the provided XboxGames root or game directories (strictly isolated for tests).
    pub fn scan_paths_only(&self, roots: &[PathBuf]) -> Vec<GameEntry> {
        self.scan_roots_internal(roots, false)
    }
}

impl StoreAdapter for XboxAdapter {
    fn store_kind(&self) -> StoreKind {
        StoreKind::Xbox
    }

    fn detect_libraries(&self) -> Vec<PathBuf> {
        Self::default_xbox_roots()
    }

    fn scan_games(&self, custom_paths: &[PathBuf]) -> Result<Vec<GameEntry>> {
        let mut roots = self.detect_libraries();
        roots.extend(custom_paths.iter().cloned());
        Ok(self.scan_roots_internal(&roots, true))
    }

    fn prepare_snapshot(&self, game: &GameEntry) -> Result<StoreManifestRef> {
        if is_xbox_install_protected(&game.install_path) {
            return Err(ColdShelfError::StoreError(
                "This Xbox/WindowsApps package is OS-protected or encrypted and cannot be directly cold-archived."
                    .to_owned(),
            ));
        }

        let mut metadata = BTreeMap::new();
        metadata.insert("store_id".to_owned(), game.store_app_id.clone());
        metadata.insert("build_version".to_owned(), game.build_version.clone());

        let mut snapshot_files = Vec::new();
        if game
            .install_path
            .join("Content")
            .join("MicrosoftGame.config")
            .is_file()
            || game.install_path.join("MicrosoftGame.config").is_file()
        {
            snapshot_files.push("MicrosoftGame.config".to_owned());
        }

        Ok(StoreManifestRef {
            format: StoreManifestFormat::XboxCatalog,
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
        Self::restore_snapshot_game_config(&clean_target, snapshot_dir)?;

        let store_id = manifest
            .store_manifest
            .metadata
            .get("store_id")
            .map(|s| s.trim())
            .filter(|s| looks_like_store_id(s))
            .unwrap_or_else(|| manifest.game.store_app_id.trim());
        let launch_uri = Self::build_xbox_launch_uri(store_id);

        #[cfg(target_os = "windows")]
        if let Some(appx_path) = Self::find_appx_manifest_no_symlink(&clean_target)? {
            if Self::register_appx_manifest(&appx_path) {
                return Ok(RestorePostAction {
                    message: format!(
                        "Registered Xbox / GDK game '{}' at {}.",
                        manifest.game.title,
                        clean_target.display()
                    ),
                    launch_uri,
                    registration_status: StoreRegistrationStatus::Registered,
                    requires_launcher_restart: false,
                });
            }
        }

        let exe_hint = manifest
            .game
            .executable_rel_path
            .as_deref()
            .map(|rel| format!(" Launch executable: {}", clean_target.join(rel).display()))
            .unwrap_or_default();

        Ok(RestorePostAction {
            message: format!(
                "Xbox / GDK game '{}' restored at {}. Verify or repair in the Xbox App if prompted.{}",
                manifest.game.title,
                clean_target.display(),
                exe_hint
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
    fn parses_gaming_root_rgbx_utf16le_pointer() {
        let mut bytes = b"RGBX\x01\x00\x00\x00".to_vec();
        for unit in "XboxGames\0".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(
            parse_gaming_root_bytes(&bytes),
            Some(PathBuf::from("XboxGames"))
        );

        assert!(parse_gaming_root_bytes(b"NOPE\x01\x00\x00\x00").is_none());
        assert!(parse_gaming_root_bytes(b"RGBX").is_none());
    }

    #[test]
    fn scans_xbox_microsoft_game_config_filters_dlc_and_resolves_ms_resource_fallback() {
        let root = tempdir().unwrap();

        // 1. Main GDK game with StoreId + Executable + real size
        let game_dir = root.path().join("Alpha GDK");
        let content_dir = game_dir.join("Content");
        fs::create_dir_all(&content_dir).unwrap();
        fs::write(content_dir.join("AlphaGame.exe"), b"MZ-xbox-main").unwrap();
        fs::write(
            content_dir.join("MicrosoftGame.config"),
            r#"<?xml version="1.0" encoding="utf-8"?>
            <Game configVersion="1">
                <Identity Name="Studio.AlphaGdk" Publisher="CN=Studio" Version="1.2.3.0"/>
                <ExecutableList>
                    <Executable Name="AlphaGame.exe" TargetDeviceFamily="PC"/>
                </ExecutableList>
                <ShellVisuals DefaultDisplayName="Alpha GDK Title" PublisherDisplayName="Studio"/>
                <StoreId>9ABC1234DEF5</StoreId>
            </Game>"#,
        )
        .unwrap();

        // 2. DLC package with MainPackageDependency (must be filtered out!)
        let dlc_dir = root.path().join("Alpha GDK Skin DLC");
        let dlc_content = dlc_dir.join("Content");
        fs::create_dir_all(&dlc_content).unwrap();
        fs::write(
            dlc_content.join("MicrosoftGame.config"),
            r#"<?xml version="1.0" encoding="utf-8"?>
            <Game configVersion="1">
                <Identity Name="Studio.AlphaSkinDlc" Version="0.0.1.0"/>
                <ShellVisuals DefaultDisplayName="Alpha Skin DLC"/>
                <DesktopRegistration>
                    <MainPackageDependency Name="Studio.AlphaGdk" />
                </DesktopRegistration>
            </Game>"#,
        )
        .unwrap();

        // 3. AppxManifest-only game with ms-resource indirect DisplayName (must fall back cleanly to folder name)
        let appx_dir = root.path().join("Beta Block Builder");
        let appx_content = appx_dir.join("Content");
        fs::create_dir_all(&appx_content).unwrap();
        fs::write(appx_content.join("Beta.exe"), b"MZ-beta").unwrap();
        fs::write(
            appx_content.join("AppxManifest.xml"),
            r#"<?xml version="1.0" encoding="utf-8"?>
            <Package>
                <Identity Name="Studio.BetaBuilder" Version="2.0.0.0"/>
                <Properties>
                    <DisplayName>ms-resource:AppTitle</DisplayName>
                </Properties>
                <Applications>
                    <Application Id="Game" Executable="Beta.exe"/>
                </Applications>
            </Package>"#,
        )
        .unwrap();

        let games = XboxAdapter.scan_paths_only(&[root.path().to_path_buf()]);
        assert_eq!(games.len(), 2);

        let alpha = games
            .iter()
            .find(|g| g.store_app_id == "9ABC1234DEF5")
            .unwrap();
        assert_eq!(alpha.title, "Alpha GDK Title");
        assert_eq!(
            alpha.executable_rel_path.as_deref(),
            Some("Content/AlphaGame.exe")
        );
        assert!(alpha.size_bytes > 0);
        assert_eq!(
            inspect_xbox_archival_capability(&alpha.install_path),
            XboxArchivalCapability::ReadableGdk
        );
        assert!(XboxAdapter.prepare_snapshot(alpha).is_ok());

        let beta = games
            .iter()
            .find(|g| g.store_app_id == "Studio.BetaBuilder")
            .unwrap();
        assert_eq!(beta.title, "Beta Block Builder");
    }

    #[test]
    fn handles_protected_windowsapps_paths_gracefully_without_panicking() {
        let root = tempdir().unwrap();
        let protected = root
            .path()
            .join("WindowsApps")
            .join("Studio.ProtectedGame_1.0_x64");
        fs::create_dir_all(&protected).unwrap();
        assert_eq!(
            inspect_xbox_archival_capability(&protected),
            XboxArchivalCapability::ProtectedOrEncrypted
        );

        let missing = root.path().join("DoesNotExist");
        assert_eq!(
            inspect_xbox_archival_capability(&missing),
            XboxArchivalCapability::ProtectedOrEncrypted
        );

        let protected_entry = GameEntry {
            title: "Protected Game".to_owned(),
            store: StoreKind::Xbox,
            store_app_id: "Studio.ProtectedGame".to_owned(),
            build_version: "1.0".to_owned(),
            install_path: protected,
            install_dir_name: "Studio.ProtectedGame".to_owned(),
            executable_rel_path: None,
            size_bytes: 0,
            platform: Platform::current(),
        };
        assert!(!protected_entry.is_archivable());
        assert!(XboxAdapter.prepare_snapshot(&protected_entry).is_err());
    }

    #[test]
    fn restores_xbox_game_config_snapshot_and_validates_store_uri() {
        let tmp = tempdir().unwrap();
        let game_dir = tmp.path().join("XboxGames").join("Alpha GDK");
        let snap_dir = tmp.path().join("snapshot");
        fs::create_dir_all(game_dir.join("Content")).unwrap();
        fs::create_dir_all(&snap_dir).unwrap();
        fs::write(snap_dir.join("MicrosoftGame.config"), b"<Game/>").unwrap();

        XboxAdapter::restore_snapshot_game_config(&game_dir, Some(&snap_dir)).unwrap();
        assert!(game_dir
            .join("Content")
            .join("MicrosoftGame.config")
            .is_file());

        assert_eq!(
            XboxAdapter::build_xbox_launch_uri("9ABC1234DEF5").as_deref(),
            Some("msxbox://game/?productId=9ABC1234DEF5")
        );
        assert!(XboxAdapter::build_xbox_launch_uri("Studio.AlphaGdk").is_none());
    }
}
