//! Dynamic store-aware restore target resolver.
//!
//! Given the store recorded in an archived `coldshelf.toml`, dynamically discovers
//! active library folders on the current machine (Steam `libraryfolders.vdf`,
//! GOG/EA/Ubisoft registry & installed roots, Epic/Amazon installed game parent
//! directories, Xbox `.GamingRoot`, user settings, and fixed-drive scans) and ranks
//! them by existence, available SSD space, and store fidelity.

use crate::model::StoreKind;
use crate::stores::amazon::AmazonAdapter;
use crate::stores::ea::EaAdapter;
use crate::stores::epic::EpicAdapter;
use crate::stores::gog::GogAdapter;
use crate::stores::steam::SteamAdapter;
use crate::stores::ubisoft::UbisoftAdapter;
use crate::stores::xbox::XboxAdapter;
use crate::stores::{mounted_fixed_drive_roots, ScanConfig, StoreAdapter};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Candidate store library directory and suggested destination folder for restoring a game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RestoreTargetCandidate {
    pub library_root: PathBuf,
    pub suggested_game_dir: PathBuf,
    pub source: String,
    pub exists: bool,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub free_bytes: u64,
    pub is_recommended: bool,
    #[serde(default)]
    pub requires_elevation: bool,
}

/// Complete store-aware target suggestion returned to RestoreWizard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RestoreTargetSuggestion {
    pub store: StoreKind,
    pub game_folder_name: String,
    pub recommended_dir: PathBuf,
    pub candidates: Vec<RestoreTargetCandidate>,
    pub reason: String,
}

/// Sanitizes an original install folder name or game title into a safe single directory segment.
pub fn sanitize_install_dir_name(original_install_dir: &str, game_title: &str) -> String {
    let raw_segment = original_install_dir
        .trim()
        .rsplit(['\\', '/'])
        .find(|s| !s.trim().is_empty())
        .unwrap_or("");

    let clean = |s: &str| -> String {
        s.chars()
            .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
            .collect::<String>()
            .trim()
            .trim_end_matches('.')
            .to_owned()
    };

    let primary = clean(raw_segment);
    if !primary.is_empty() && primary != "." && primary != ".." {
        return primary;
    }
    let fallback = clean(game_title);
    if !fallback.is_empty() && fallback != "." && fallback != ".." {
        return fallback;
    }
    "RestoredGame".to_owned()
}

/// Returns free bytes available on the filesystem hosting `path` (walking up to the nearest existing ancestor),
/// or `None` if no existing ancestor exists or the OS disk query fails.
pub fn try_free_bytes_for_path(path: &Path) -> Option<u64> {
    let mut probe = Some(path);
    let mut existing: Option<&Path> = None;
    while let Some(cur) = probe {
        if cur.exists() {
            existing = Some(cur);
            break;
        }
        probe = cur.parent();
    }
    let target = existing?;

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

        let wide: Vec<u16> = target
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut free_avail: u64 = 0;
        let mut total_bytes: u64 = 0;
        let mut total_free: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free_avail,
                &mut total_bytes,
                &mut total_free,
            )
        };
        if ok != 0 {
            Some(free_avail)
        } else {
            None
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        use sysinfo::Disks;
        let canon = fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
        let disks = Disks::new_with_refreshed_list();
        let mut best: Option<(usize, u64)> = None;
        for d in disks.list() {
            let mp = d.mount_point();
            if canon.starts_with(mp) {
                let len = mp.as_os_str().len();
                if best.is_none_or(|(b_len, _)| len > b_len) {
                    best = Some((len, d.available_space()));
                }
            }
        }
        best.map(|(_, free)| free)
    }
}

/// Returns free bytes available on the filesystem hosting `path` (walking up to the nearest existing ancestor).
pub fn free_bytes_for_path(path: &Path) -> u64 {
    try_free_bytes_for_path(path).unwrap_or(0)
}

/// Returns `true` if the current process can create and write files inside `path`
/// (walking up to its nearest existing directory ancestor).
pub fn is_path_writable(path: &Path) -> bool {
    if path.as_os_str().is_empty() {
        return false;
    }
    let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut probe = Some(abs.as_path());
    let mut existing_dir: Option<&Path> = None;
    while let Some(cur) = probe {
        if cur.is_dir() {
            existing_dir = Some(cur);
            break;
        }
        if cur.exists() {
            // Existing path is a file, not a directory.
            return false;
        }
        probe = cur.parent();
    }
    let Some(dir) = existing_dir else {
        return false;
    };
    tempfile::Builder::new()
        .prefix(".coldshelf-write-probe-")
        .tempfile_in(dir)
        .is_ok()
}

fn normalize_path_key(p: &Path) -> String {
    let raw = p.to_string_lossy().replace('\\', "/");
    let trimmed = raw.trim_end_matches('/');
    #[cfg(target_os = "windows")]
    {
        trimmed.to_ascii_lowercase()
    }
    #[cfg(not(target_os = "windows"))]
    {
        trimmed.to_owned()
    }
}

fn is_metadata_only_dir(store: StoreKind, dir: &Path) -> bool {
    let lower = dir.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    match store {
        StoreKind::Epic => {
            lower.ends_with("/manifests")
                || lower.ends_with("/launcherinstalled.dat")
                || lower.ends_with("/installations.jsonl")
                || lower.contains("com.epicgames.eglv2")
                || lower.contains("epicgameslauncher/data/manifests")
                || lower.contains(".config/epic/manifests")
        }
        StoreKind::Amazon => {
            lower.ends_with("/data/games/sql") || lower.ends_with("/gameinstallinfo.sqlite")
        }
        StoreKind::Xbox => lower.contains("windowsapps") || lower.contains("/mutable"),
        _ => false,
    }
}

fn has_gog_info_file(dir: &Path) -> bool {
    fs::read_dir(dir).ok().is_some_and(|entries| {
        entries.flatten().any(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.starts_with("goggame-") && n.ends_with(".info"))
        })
    })
}

fn push_candidate(
    out: &mut Vec<(PathBuf, String, u8)>,
    seen: &mut HashSet<String>,
    root: PathBuf,
    source: &str,
    priority: u8,
) {
    if root.as_os_str().is_empty() {
        return;
    }
    let key = normalize_path_key(&root);
    if key.is_empty() {
        return;
    }
    if seen.insert(key) {
        out.push((root, source.to_owned(), priority));
    }
}

fn default_fallback_root(store: StoreKind) -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Some(sys_drive) = std::env::var_os("SystemDrive") {
        use crate::stores::join_drive_root;
        let sub = match store {
            StoreKind::Steam => "SteamLibrary",
            StoreKind::Gog => "GOG Games",
            StoreKind::Epic => "Epic Games",
            StoreKind::Amazon => r"Amazon Games\Library",
            StoreKind::Ea => "EA Games",
            StoreKind::Ubisoft => r"Ubisoft Game Launcher\games",
            StoreKind::Xbox => "XboxGames",
            StoreKind::Playstation | StoreKind::Manual => "Games",
        };
        return join_drive_root(&sys_drive, sub);
    }

    let base = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let sub = match store {
        StoreKind::Steam => "Games/Steam",
        StoreKind::Gog => "GOG Games",
        StoreKind::Epic => "Games/Epic",
        StoreKind::Amazon => "Games/Amazon",
        StoreKind::Ea => "Games/EA",
        StoreKind::Ubisoft => "Games/Ubisoft",
        StoreKind::Xbox => "Games/Xbox",
        StoreKind::Playstation | StoreKind::Manual => "Games",
    };
    base.join(sub)
}

#[cfg(target_os = "windows")]
fn read_gog_galaxy_registry_root() -> Option<PathBuf> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    for key_path in [
        r"SOFTWARE\WOW6432Node\GOG.com\GalaxyClient\paths",
        r"SOFTWARE\GOG.com\GalaxyClient\paths",
    ] {
        if let Ok(key) = hklm.open_subkey(key_path) {
            if let Ok(client_dir) = key.get_value::<String, _>("client") {
                let games = PathBuf::from(client_dir.trim()).join("Games");
                if games.is_dir() {
                    return Some(games);
                }
            }
        }
    }
    None
}

fn collect_store_candidates(
    store: StoreKind,
    scan_config: &ScanConfig,
    include_host_discovery: bool,
) -> Vec<(PathBuf, String, u8)> {
    let mut raw: Vec<(PathBuf, String, u8)> = Vec::new();
    let mut seen = HashSet::new();

    match store {
        StoreKind::Steam => {
            for custom in &scan_config.steam_paths {
                for lib in SteamAdapter::expand_library_folders(custom) {
                    push_candidate(&mut raw, &mut seen, lib, "settings_custom", 95);
                }
                if custom.is_dir() {
                    push_candidate(&mut raw, &mut seen, custom.clone(), "settings_custom", 85);
                }
            }
            if include_host_discovery {
                for lib in SteamAdapter.detect_libraries() {
                    push_candidate(&mut raw, &mut seen, lib, "steam_vdf", 100);
                }
                for drive in mounted_fixed_drive_roots() {
                    for sub in ["SteamLibrary", "Steam", r"Program Files (x86)\Steam"] {
                        let cand = drive.join(sub);
                        if cand.join("steamapps").is_dir() {
                            push_candidate(&mut raw, &mut seen, cand, "fixed_drive_scan", 80);
                        }
                    }
                }
            }
        }
        StoreKind::Gog => {
            for custom in &scan_config.gog_paths {
                let root = if has_gog_info_file(custom) {
                    custom.parent().unwrap_or(custom).to_path_buf()
                } else {
                    custom.clone()
                };
                push_candidate(&mut raw, &mut seen, root, "settings_custom", 95);
            }
            if include_host_discovery {
                #[cfg(target_os = "windows")]
                if let Some(galaxy_games) = read_gog_galaxy_registry_root() {
                    push_candidate(&mut raw, &mut seen, galaxy_games, "gog_registry", 98);
                }
                for detected in GogAdapter.detect_libraries() {
                    let (root, src, prio) = if has_gog_info_file(&detected) {
                        (
                            detected.parent().unwrap_or(&detected).to_path_buf(),
                            "gog_registry",
                            100,
                        )
                    } else {
                        (detected, "gog_registry", 95)
                    };
                    push_candidate(&mut raw, &mut seen, root, src, prio);
                }
                for drive in mounted_fixed_drive_roots() {
                    for sub in ["GOG Games", r"GOG Galaxy\Games"] {
                        let cand = drive.join(sub);
                        if cand.is_dir() {
                            push_candidate(&mut raw, &mut seen, cand, "fixed_drive_scan", 80);
                        }
                    }
                }
            }
        }
        StoreKind::Epic => {
            let installed = if include_host_discovery {
                EpicAdapter
                    .scan_games(&scan_config.epic_paths)
                    .unwrap_or_default()
            } else {
                EpicAdapter.scan_paths_only(&scan_config.epic_paths)
            };
            for g in installed {
                if let Some(parent) = g.install_path.parent() {
                    if !is_metadata_only_dir(StoreKind::Epic, parent) {
                        push_candidate(
                            &mut raw,
                            &mut seen,
                            parent.to_path_buf(),
                            "epic_installed",
                            100,
                        );
                    }
                }
            }
            for custom in &scan_config.epic_paths {
                if !is_metadata_only_dir(StoreKind::Epic, custom) {
                    push_candidate(&mut raw, &mut seen, custom.clone(), "settings_custom", 90);
                }
            }
            if include_host_discovery {
                if let Some(default_dir) = EpicAdapter::read_v2_default_install_dir() {
                    if !is_metadata_only_dir(StoreKind::Epic, &default_dir) {
                        push_candidate(
                            &mut raw,
                            &mut seen,
                            default_dir,
                            "epic_v2_settings",
                            95,
                        );
                    }
                }
                if let Some(home_epic) = dirs::home_dir().map(|h| h.join("Epic Games")) {
                    if home_epic.is_dir() && !is_metadata_only_dir(StoreKind::Epic, &home_epic) {
                        push_candidate(
                            &mut raw,
                            &mut seen,
                            home_epic,
                            "fixed_drive_scan",
                            85,
                        );
                    }
                }
                if let Some(pf) = std::env::var_os("ProgramFiles") {
                    let cand = PathBuf::from(pf).join("Epic Games");
                    if cand.is_dir() {
                        push_candidate(&mut raw, &mut seen, cand, "fixed_drive_scan", 82);
                    }
                }
                for drive in mounted_fixed_drive_roots() {
                    let cand = drive.join("Epic Games");
                    if cand.is_dir() {
                        push_candidate(&mut raw, &mut seen, cand, "fixed_drive_scan", 80);
                    }
                }
            }
        }
        StoreKind::Amazon => {
            let installed = if include_host_discovery {
                AmazonAdapter
                    .scan_games(&scan_config.amazon_paths)
                    .unwrap_or_default()
            } else {
                AmazonAdapter.scan_paths_only(&scan_config.amazon_paths)
            };
            for g in installed {
                if let Some(parent) = g.install_path.parent() {
                    if !is_metadata_only_dir(StoreKind::Amazon, parent) {
                        push_candidate(
                            &mut raw,
                            &mut seen,
                            parent.to_path_buf(),
                            "amazon_sqlite",
                            100,
                        );
                    }
                }
            }
            for custom in &scan_config.amazon_paths {
                if !is_metadata_only_dir(StoreKind::Amazon, custom) {
                    push_candidate(&mut raw, &mut seen, custom.clone(), "settings_custom", 90);
                }
            }
            if include_host_discovery {
                for drive in mounted_fixed_drive_roots() {
                    for sub in [r"Amazon Games\Library", "Amazon Games"] {
                        let cand = drive.join(sub);
                        if cand.is_dir() && !is_metadata_only_dir(StoreKind::Amazon, &cand) {
                            push_candidate(&mut raw, &mut seen, cand, "fixed_drive_scan", 80);
                        }
                    }
                }
            }
        }
        StoreKind::Ea => {
            let installed = if include_host_discovery {
                EaAdapter.scan_games(&scan_config.ea_paths).unwrap_or_default()
            } else {
                EaAdapter.scan_paths_only(&scan_config.ea_paths)
            };
            for g in installed {
                if let Some(parent) = g.install_path.parent() {
                    push_candidate(
                        &mut raw,
                        &mut seen,
                        parent.to_path_buf(),
                        "ea_registry",
                        100,
                    );
                }
            }
            for custom in &scan_config.ea_paths {
                let root = if custom.join("__Installer").is_dir() {
                    custom.parent().unwrap_or(custom).to_path_buf()
                } else {
                    custom.clone()
                };
                push_candidate(&mut raw, &mut seen, root, "settings_custom", 92);
            }
            if include_host_discovery {
                for detected in EaAdapter.detect_libraries() {
                    let lower_name = detected
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|s| s.to_ascii_lowercase())
                        .unwrap_or_default();
                    if lower_name == "ea desktop" || lower_name == "origin" {
                        continue;
                    }
                    let root = if detected.join("__Installer").is_dir() {
                        detected.parent().unwrap_or(&detected).to_path_buf()
                    } else {
                        detected
                    };
                    push_candidate(&mut raw, &mut seen, root, "ea_registry", 90);
                }
                for drive in mounted_fixed_drive_roots() {
                    for sub in ["EA Games", "Origin Games"] {
                        let cand = drive.join(sub);
                        if cand.is_dir() {
                            push_candidate(&mut raw, &mut seen, cand, "fixed_drive_scan", 80);
                        }
                    }
                }
            }
        }
        StoreKind::Ubisoft => {
            let installed = if include_host_discovery {
                UbisoftAdapter
                    .scan_games(&scan_config.ubisoft_paths)
                    .unwrap_or_default()
            } else {
                UbisoftAdapter.scan_paths_only(&scan_config.ubisoft_paths)
            };
            for g in installed {
                if let Some(parent) = g.install_path.parent() {
                    push_candidate(
                        &mut raw,
                        &mut seen,
                        parent.to_path_buf(),
                        "ubisoft_registry",
                        100,
                    );
                }
            }
            for custom in &scan_config.ubisoft_paths {
                let root = if custom.join("uplay_install.state").is_file() {
                    custom.parent().unwrap_or(custom).to_path_buf()
                } else {
                    custom.clone()
                };
                push_candidate(&mut raw, &mut seen, root, "settings_custom", 92);
            }
            if include_host_discovery {
                for detected in UbisoftAdapter.detect_libraries() {
                    let root = if detected.join("uplay_install.state").is_file() {
                        detected.parent().unwrap_or(&detected).to_path_buf()
                    } else {
                        detected
                    };
                    push_candidate(&mut raw, &mut seen, root, "ubisoft_registry", 90);
                }
                for drive in mounted_fixed_drive_roots() {
                    for sub in [r"Ubisoft Game Launcher\games", "Ubisoft"] {
                        let cand = drive.join(sub);
                        if cand.is_dir() {
                            push_candidate(&mut raw, &mut seen, cand, "fixed_drive_scan", 80);
                        }
                    }
                }
            }
        }
        StoreKind::Xbox => {
            if include_host_discovery {
                for lib in XboxAdapter.detect_libraries() {
                    if !is_metadata_only_dir(StoreKind::Xbox, &lib) {
                        push_candidate(&mut raw, &mut seen, lib, "xbox_gaming_root", 100);
                    }
                }
                for drive in mounted_fixed_drive_roots() {
                    let cand = drive.join("XboxGames");
                    if cand.is_dir() && !is_metadata_only_dir(StoreKind::Xbox, &cand) {
                        push_candidate(&mut raw, &mut seen, cand, "fixed_drive_scan", 82);
                    }
                }
            }
        }
        StoreKind::Manual | StoreKind::Playstation => {
            for spec in &scan_config.manual_games {
                if let Some(parent) = spec.install_path.parent() {
                    if parent.is_dir() {
                        push_candidate(
                            &mut raw,
                            &mut seen,
                            parent.to_path_buf(),
                            "settings_custom",
                            95,
                        );
                    }
                }
            }
            if include_host_discovery {
                for drive in mounted_fixed_drive_roots() {
                    let cand = drive.join("Games");
                    if cand.is_dir() {
                        push_candidate(&mut raw, &mut seen, cand, "fixed_drive_scan", 80);
                    }
                }
            }
        }
    }

    if raw.is_empty() {
        push_candidate(
            &mut raw,
            &mut seen,
            default_fallback_root(store),
            "fallback_default",
            10,
        );
    }

    raw
}

fn build_suggested_game_dir(store: StoreKind, library_root: &Path, folder_name: &str) -> PathBuf {
    match store {
        StoreKind::Steam => {
            if library_root
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("common"))
            {
                library_root.join(folder_name)
            } else if library_root
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("steamapps"))
            {
                library_root.join("common").join(folder_name)
            } else {
                library_root
                    .join("steamapps")
                    .join("common")
                    .join(folder_name)
            }
        }
        _ => library_root.join(folder_name),
    }
}

/// Internal testable core allowing isolated fixture tests without host auto-discovery.
pub(crate) fn resolve_store_restore_targets_internal(
    store: StoreKind,
    original_install_dir: &str,
    game_title: &str,
    required_bytes: Option<u64>,
    scan_config: &ScanConfig,
    include_host_discovery: bool,
) -> RestoreTargetSuggestion {
    let game_folder_name = sanitize_install_dir_name(original_install_dir, game_title);
    let raw = collect_store_candidates(store, scan_config, include_host_discovery);

    let mut scored: Vec<(u8, bool, bool, bool, u64, RestoreTargetCandidate)> = raw
        .into_iter()
        .map(|(root, source, priority)| {
            let exists = root.is_dir();
            let free_bytes = free_bytes_for_path(&root);
            let fits = required_bytes.is_none_or(|req| free_bytes == 0 || free_bytes >= req);
            let requires_elevation = !is_path_writable(&root);
            let suggested_game_dir = build_suggested_game_dir(store, &root, &game_folder_name);
            let cand = RestoreTargetCandidate {
                library_root: root,
                suggested_game_dir,
                source,
                exists,
                free_bytes,
                is_recommended: false,
                requires_elevation,
            };
            (priority, exists, fits, !requires_elevation, free_bytes, cand)
        })
        .collect();

    scored.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| b.3.cmp(&a.3))
            .then_with(|| b.0.cmp(&a.0))
            .then_with(|| b.4.cmp(&a.4))
            .then_with(|| a.5.library_root.cmp(&b.5.library_root))
    });

    let mut candidates: Vec<RestoreTargetCandidate> =
        scored.into_iter().map(|(_, _, _, _, _, c)| c).collect();

    if let Some(first) = candidates.first_mut() {
        first.is_recommended = true;
    }

    let recommended_dir = candidates
        .first()
        .map(|c| c.suggested_game_dir.clone())
        .unwrap_or_else(|| {
            build_suggested_game_dir(store, &default_fallback_root(store), &game_folder_name)
        });

    let reason = match candidates.first().map(|c| c.source.as_str()) {
        Some("settings_custom") => "custom_path_found",
        Some("fallback_default") => "default_store_fallback",
        _ => "store_library_found",
    }
    .to_owned();

    RestoreTargetSuggestion {
        store,
        game_folder_name,
        recommended_dir,
        candidates,
        reason,
    }
}

/// Dynamically discovers active library folders for `store` on this machine and
/// recommends the best target SSD destination folder for restoring the archived game.
pub fn resolve_store_restore_targets(
    store: StoreKind,
    original_install_dir: &str,
    game_title: &str,
    required_bytes: Option<u64>,
    scan_config: &ScanConfig,
) -> RestoreTargetSuggestion {
    resolve_store_restore_targets_internal(
        store,
        original_install_dir,
        game_title,
        required_bytes,
        scan_config,
        true,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use tempfile::tempdir;

    #[test]
    fn resolves_steam_vdf_multi_library_into_steamapps_common() {
        let dir = tempdir().unwrap();
        let steam_main = dir.path().join("SteamMain");
        let steam_ssd2 = dir.path().join("SSD2_SteamLibrary");
        fs::create_dir_all(steam_main.join("steamapps").join("common")).unwrap();
        fs::create_dir_all(steam_ssd2.join("steamapps").join("common")).unwrap();

        let vdf = format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}",
            steam_main.to_string_lossy().replace('\\', "\\\\"),
            steam_ssd2.to_string_lossy().replace('\\', "\\\\")
        );
        fs::write(steam_main.join("steamapps").join("libraryfolders.vdf"), vdf).unwrap();

        let cfg = ScanConfig {
            steam_paths: vec![steam_main.clone()],
            ..Default::default()
        };

        let suggestion = resolve_store_restore_targets_internal(
            StoreKind::Steam,
            "Portal 2",
            "Portal 2",
            Some(1_024),
            &cfg,
            false,
        );

        assert_eq!(suggestion.store, StoreKind::Steam);
        assert_eq!(suggestion.game_folder_name, "Portal 2");
        assert!(suggestion.candidates.len() >= 2);
        assert!(suggestion
            .candidates
            .iter()
            .any(|c| c.suggested_game_dir == steam_main.join("steamapps").join("common").join("Portal 2")));
        assert!(suggestion
            .candidates
            .iter()
            .any(|c| c.suggested_game_dir == steam_ssd2.join("steamapps").join("common").join("Portal 2")));
        assert!(suggestion.candidates[0].is_recommended);
    }

    #[test]
    fn epic_and_amazon_exclude_metadata_dirs_and_prefer_existing_game_parents() {
        let dir = tempdir().unwrap();

        // Epic fixture: Manifests dir vs actual game library parent
        let epic_manifests = dir.path().join("Epic").join("Manifests");
        let epic_lib = dir.path().join("EpicGamesLibrary");
        let epic_game = epic_lib.join("Celeste");
        fs::create_dir_all(&epic_manifests).unwrap();
        fs::create_dir_all(&epic_game).unwrap();
        fs::write(epic_game.join("Celeste.exe"), b"MZ").unwrap();
        fs::write(
            epic_manifests.join("Salt.item"),
            serde_json::json!({
                "AppName": "Salt",
                "DisplayName": "Celeste",
                "InstallLocation": epic_game.to_string_lossy(),
                "AppVersionString": "1.4.0",
                "LaunchExecutable": "Celeste.exe"
            })
            .to_string(),
        )
        .unwrap();

        let epic_cfg = ScanConfig {
            epic_paths: vec![epic_manifests.clone()],
            ..Default::default()
        };
        let epic_sugg = resolve_store_restore_targets_internal(
            StoreKind::Epic,
            "Alan Wake 2",
            "Alan Wake 2",
            None,
            &epic_cfg,
            false,
        );
        assert_eq!(epic_sugg.recommended_dir, epic_lib.join("Alan Wake 2"));
        assert!(!epic_sugg
            .candidates
            .iter()
            .any(|c| c.library_root == epic_manifests));

        // Amazon fixture: Sql dir vs actual Amazon Games Library dir
        let amz_sql = dir.path().join("Amazon Games").join("Data").join("Games").join("Sql");
        let amz_lib = dir.path().join("AmazonGamesLibrary");
        let amz_game = amz_lib.join("10 Second Ninja X");
        fs::create_dir_all(&amz_sql).unwrap();
        fs::create_dir_all(&amz_game).unwrap();
        let conn = Connection::open(amz_sql.join("GameInstallInfo.sqlite")).unwrap();
        conn.execute(
            "CREATE TABLE DbSet (Id TEXT PRIMARY KEY, InstallDirectory TEXT, InstallVersion TEXT, InstallVersionName TEXT, Installed INTEGER, ProductTitle TEXT)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO DbSet (Id, InstallDirectory, InstallVersion, InstallVersionName, Installed, ProductTitle) VALUES ('id1', ?1, '1.0', '1.0', 1, '10 Second Ninja X')",
            rusqlite::params![amz_game.to_string_lossy().to_string()],
        )
        .unwrap();

        let amz_cfg = ScanConfig {
            amazon_paths: vec![amz_sql.clone()],
            ..Default::default()
        };
        let amz_sugg = resolve_store_restore_targets_internal(
            StoreKind::Amazon,
            "10 Second Ninja X",
            "10 Second Ninja X",
            None,
            &amz_cfg,
            false,
        );
        assert_eq!(amz_sugg.recommended_dir, amz_lib.join("10 Second Ninja X"));
        assert!(!amz_sugg.candidates.iter().any(|c| c.library_root == amz_sql));
    }

    #[test]
    fn gog_strips_single_game_dir_and_sanitizes_dir_names() {
        let dir = tempdir().unwrap();
        let gog_lib = dir.path().join("GOG Games");
        let gog_game = gog_lib.join("Hollow Knight");
        fs::create_dir_all(&gog_game).unwrap();
        fs::write(
            gog_game.join("goggame-123.info"),
            r#"{"gameId":"123","name":"Hollow Knight"}"#,
        )
        .unwrap();

        let cfg = ScanConfig {
            gog_paths: vec![gog_game],
            ..Default::default()
        };
        let sugg = resolve_store_restore_targets_internal(
            StoreKind::Gog,
            r"C:\OldDrive\GOG Games\Silksong: Special?",
            "Hollow Knight: Silksong",
            None,
            &cfg,
            false,
        );
        assert_eq!(sugg.game_folder_name, "Silksong Special");
        assert_eq!(sugg.recommended_dir, gog_lib.join("Silksong Special"));
    }

    #[test]
    fn epic_excludes_v2_eglv2_installations_jsonl_metadata_dir() {
        let dir = tempdir().unwrap();
        let eglv2_dir = dir.path().join("com.epicgames.eglv2");
        let epic_lib = dir.path().join("EpicLibrary");
        let epic_game = epic_lib.join("TwentyXX");
        fs::create_dir_all(&eglv2_dir).unwrap();
        fs::create_dir_all(&epic_game).unwrap();
        fs::write(epic_game.join("20XX.exe"), b"MZ").unwrap();
        let jsonl = eglv2_dir.join("installations.jsonl");
        fs::write(
            &jsonl,
            serde_json::json!({
                "installationId": "inst-1",
                "complete": true,
                "dir": epic_game,
                "namespace": "ns-1",
                "itemId": "item-1",
                "artifactId": "Quail",
                "version": "1.42",
                "launchExecutable": "20XX.exe"
            })
            .to_string(),
        )
        .unwrap();

        let cfg = ScanConfig {
            epic_paths: vec![eglv2_dir.clone(), jsonl.clone()],
            ..Default::default()
        };
        let sugg = resolve_store_restore_targets_internal(
            StoreKind::Epic,
            "AstroDuel2",
            "Astro Duel 2",
            None,
            &cfg,
            false,
        );
        assert_eq!(sugg.recommended_dir, epic_lib.join("AstroDuel2"));
        assert!(!sugg
            .candidates
            .iter()
            .any(|c| c.library_root == eglv2_dir || c.library_root == jsonl));
    }

    #[test]
    fn is_path_writable_and_candidate_flag_work_for_writable_dirs() {
        let dir = tempdir().unwrap();
        let nested = dir.path().join("NonExistent").join("Child");
        assert!(is_path_writable(dir.path()));
        assert!(is_path_writable(&nested));
        assert!(!is_path_writable(Path::new("")));

        let lib_dir = dir.path().join("GOG Games");
        fs::create_dir_all(&lib_dir).unwrap();
        let cfg = ScanConfig {
            gog_paths: vec![lib_dir.clone()],
            ..Default::default()
        };
        let sugg = resolve_store_restore_targets_internal(
            StoreKind::Gog,
            "Sample",
            "Sample",
            None,
            &cfg,
            false,
        );
        assert!(!sugg.candidates.is_empty());
        assert!(sugg.candidates.iter().all(|c| !c.requires_elevation));
    }
}
