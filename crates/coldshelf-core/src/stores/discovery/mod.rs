//! Dynamic multi-signal DRM-free game discovery engine.
//!
//! Combines pruned parallel filesystem traversal, OS-level installation/GPU/shortcut
//! hints, PE32/PE32+ binary inspection, middleware detection, and game asset
//! heuristics to locate standalone DRM-free games without hardcoded paths or titles.

pub mod classifier;
pub mod os_hints;
pub mod pe;

use crate::model::{GameEntry, Platform, StoreKind};
use crate::stores::steam::SteamAdapter;
use crate::stores::{calculate_dir_size, StoreAdapter};
use classifier::{classify_directory, is_protected_container_dir, ClassificationResult};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

pub use classifier::DiscoveryConfidence;

/// Configuration controlling dynamic DRM-free game discovery.
#[derive(Debug, Clone)]
pub struct DiscoveryConfig {
    /// Custom root directories to traverse; when empty, mounted fixed drives (or OS roots) are used.
    pub search_roots: Vec<PathBuf>,
    /// Whether to collect read-only OS registry, GPU preference, and shortcut candidate seeds.
    pub include_os_hints: bool,
    /// Maximum directory recursion depth per search root.
    pub max_depth: usize,
    /// Minimum heuristic score required to accept a candidate directory as a game.
    pub min_score: i32,
    /// Directory prefixes already owned/managed by store adapters (never re-discovered as DRM-free).
    pub exclude_paths: Vec<PathBuf>,
}

impl Default for DiscoveryConfig {
    fn default() -> Self {
        Self {
            search_roots: Vec::new(),
            include_os_hints: true,
            max_depth: 10,
            min_score: 60,
            exclude_paths: Vec::new(),
        }
    }
}

/// Discovered standalone DRM-free game together with scoring telemetry for `--explain`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredGame {
    pub entry: GameEntry,
    pub score: i32,
    pub confidence: DiscoveryConfidence,
    pub detected_engine: Option<String>,
    pub signals: Vec<String>,
    pub source: String,
}

#[derive(Debug, Clone)]
struct CandidateHit {
    result: ClassificationResult,
    source: String,
    norm_path: String,
}

pub(crate) fn normalize_path_key(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let trimmed = if raw.len() > 3 || !raw.ends_with('/') {
        raw.trim_end_matches('/')
    } else {
        raw.as_str()
    };
    if cfg!(target_os = "windows") {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.to_owned()
    }
}

fn is_path_excluded(norm_path: &str, excluded_norm: &[String]) -> bool {
    excluded_norm.iter().any(|ex| {
        if ex.is_empty() {
            return false;
        }
        norm_path == ex
            || (norm_path.starts_with(ex)
                && norm_path.as_bytes().get(ex.len()) == Some(&b'/'))
    })
}

fn is_reparse_or_symlink(meta: &fs::Metadata) -> bool {
    // On Windows `FileType::is_symlink()` returns true for both symbolic links
    // and NTFS directory junctions (`IO_REPARSE_TAG_MOUNT_POINT`), while returning
    // false for OneDrive cloud folders and WOF-compressed files.
    meta.file_type().is_symlink()
}

fn is_pruned_drive_root_dir(lower: &str) -> bool {
    matches!(
        lower,
        "windows"
            | "$recycle.bin"
            | "$windows.~bt"
            | "$winreagent"
            | "system volume information"
            | "recovery"
            | "perflogs"
            | "msocache"
            | "config.msi"
            | "boot"
            | "efi"
            | "programdata"
            | "onedrivetemp"
            | "drivers"
            | "swsetup"
    )
}

fn is_pruned_anywhere_dir(lower: &str) -> bool {
    matches!(
        lower,
        ".git"
            | ".hg"
            | ".svn"
            | ".vs"
            | ".vscode"
            | ".idea"
            | ".cargo"
            | ".rustup"
            | ".gradle"
            | ".m2"
            | ".npm"
            | ".nvm"
            | ".pnpm-store"
            | ".yarn"
            | ".venv"
            | "venv"
            | "__pycache__"
            | "node_modules"
            | "bower_components"
            | "site-packages"
            | ".nuget"
            | "winsxs"
            | "system32"
            | "syswow64"
            | "windowsapps"
            | "wpsystem"
            | "wudownloadcache"
            | "softwaredistribution"
            | "patchcache"
            | "package cache"
            | "microsoft visual studio"
            | "windows kits"
            | "jetbrains"
            | "docker"
            | "wsl"
            | "virtualbox vms"
            | "vmware"
            | "crashdumps"
            | "d3dscache"
            | "code cache"
            | "gpucache"
            | "shadercache"
            | ".gemini"
            | ".ollama"
            | ".docker"
            | ".kube"
            | "mingw"
            | "msys64"
            | "llvm"
            | "android"
            | "flutter"
            | "cache"
            | "caches"
            | "blob_storage"
            | "indexeddb"
            | "local storage"
            | "service worker"
            | "crashpad"
            | "logs"
            | "__macosx"
    )
}

fn is_pruned_appdata_vendor_dir(lower: &str) -> bool {
    matches!(
        lower,
        "microsoft"
            | "google"
            | "mozilla"
            | "bravesoftware"
            | "opera software"
            | "discord"
            | "spotify"
            | "slack"
            | "zoom"
            | "adobe"
            | "jetbrains"
            | "code"
            | "cursor"
            | "antigravity"
            | "npm"
            | "npm-cache"
            | "pip"
            | "uv"
            | "yarn"
            | "pnpm"
            | "nuget"
            | "nvidia"
            | "amd"
            | "intel"
            | "temp"
            | "packages"
            | "locallow"
            | "steam"
            | "epicgameslauncher"
            | "com.epicgames.eglv2"
            | "epic games"
            | "gog.com"
            | "origin"
            | "ea"
            | "ubisoft game launcher"
            | "coldshelf"
            | "obsidian"
            | "notion"
            | "postman"
            | "githubdesktop"
            | "claude"
            | "anthropic"
            | "openai"
    )
}

fn should_prune_dir(path: &Path, depth_from_drive_root: usize, in_appdata_depth: Option<usize>) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();

    if depth_from_drive_root <= 1 && is_pruned_drive_root_dir(&lower) {
        return true;
    }
    if is_pruned_anywhere_dir(&lower) {
        return true;
    }
    if let Some(ad_depth) = in_appdata_depth {
        if ad_depth > 5 {
            return true;
        }
        if ad_depth >= 2 && is_pruned_appdata_vendor_dir(&lower) {
            return true;
        }
    }

    // Prune active dev repos, ColdShelf archives, and store client installation roots quickly.
    path.join(".git").exists()
        || (path.join("Cargo.toml").is_file() && path.join("src").is_dir())
        || path.join("coldshelf.toml").is_file()
        || path.join("coldshelf-vault.toml").is_file()
        || [
            "steam.exe",
            "upc.exe",
            "ubisoftconnect.exe",
            "epicgameslauncher.exe",
            "galaxyclient.exe",
            "eadesktop.exe",
            "origin.exe",
            "battle.net.exe",
            "playnite.desktopapp.exe",
        ]
        .iter()
        .any(|client_exe| path.join(client_exe).is_file())
}

fn default_search_roots() -> Vec<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsString;
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDriveStringsW};
        const DRIVE_REMOVABLE: u32 = 2;
        const DRIVE_FIXED: u32 = 3;

        let mut buf = vec![0u16; 512];
        let len = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) } as usize;
        if len == 0 {
            return Vec::new();
        }
        if len > buf.len() {
            buf.resize(len + 1, 0);
            let _ = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) };
        }

        let mut roots = Vec::new();
        let mut start = 0usize;
        while start < len {
            let Some(rel_nul) = buf[start..].iter().position(|&c| c == 0) else {
                break;
            };
            if rel_nul == 0 {
                break;
            }
            let root_os = OsString::from_wide(&buf[start..start + rel_nul]);
            start += rel_nul + 1;
            let wide: Vec<u16> = root_os.encode_wide().chain(std::iter::once(0)).collect();
            let drive_type = unsafe { GetDriveTypeW(wide.as_ptr()) };
            if drive_type == DRIVE_FIXED || drive_type == DRIVE_REMOVABLE {
                roots.push(PathBuf::from(root_os));
            }
        }
        roots
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut roots = Vec::new();
        if let Some(home) = dirs::home_dir() {
            roots.push(home);
        }
        for candidate in ["/mnt", "/media", "/run/media", "/opt"] {
            let p = PathBuf::from(candidate);
            if p.is_dir() {
                roots.push(p);
            }
        }
        roots
    }
}

fn traverse_subtree(
    start_dir: &Path,
    start_depth: usize,
    start_appdata_depth: Option<usize>,
    config: &DiscoveryConfig,
    excluded_norm: &[String],
    out: &mut Vec<CandidateHit>,
) {
    let mut stack: Vec<(PathBuf, usize, Option<usize>)> =
        vec![(start_dir.to_path_buf(), start_depth, start_appdata_depth)];

    while let Some((dir, depth, appdata_depth)) = stack.pop() {
        if depth > config.max_depth {
            continue;
        }
        let norm = normalize_path_key(&dir);
        if is_path_excluded(&norm, excluded_norm) {
            continue;
        }
        if should_prune_dir(&dir, depth, appdata_depth) {
            continue;
        }

        if let Some(hit) = classify_directory(&dir, config.min_score) {
            out.push(CandidateHit {
                result: hit,
                source: "filesystem_scan".to_owned(),
                norm_path: norm,
            });
            // Stop descending once a game root has been classified.
            continue;
        }

        if depth >= config.max_depth {
            continue;
        }

        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let child_path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&child_path) else {
                continue;
            };
            if !meta.is_dir() || is_reparse_or_symlink(&meta) {
                continue;
            }
            let child_name_lower = child_path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            let next_appdata = match appdata_depth {
                Some(d) => Some(d + 1),
                None if child_name_lower == "appdata" => Some(0),
                None => None,
            };
            stack.push((child_path, depth + 1, next_appdata));
        }
    }
}

fn is_standard_game_subdir_rel(rel_lower: &str) -> bool {
    rel_lower.split('/').any(|seg| {
        matches!(
            seg,
            "bin"
                | "bin32"
                | "bin64"
                | "binaries"
                | "x64"
                | "x86"
                | "x86_64"
                | "amd64"
                | "win64"
                | "win32"
                | "engine"
                | "data"
                | "content"
                | "dlc"
                | "bonus"
                | "redist"
                | "mods"
                | "tools"
                | "system"
                | "system64"
        )
    })
}

fn resolve_overlaps_and_build_entries(hits: Vec<CandidateHit>, excluded_norm: &[String]) -> Vec<DiscoveredGame> {
    // 1. Deduplicate identical normalized paths (keep highest score, preferring filesystem_scan on tie).
    let mut by_path: BTreeMap<String, CandidateHit> = BTreeMap::new();
    for hit in hits {
        if is_path_excluded(&hit.norm_path, excluded_norm) {
            continue;
        }
        match by_path.get_mut(&hit.norm_path) {
            Some(existing) => {
                if hit.result.score > existing.result.score {
                    *existing = hit;
                }
            }
            None => {
                by_path.insert(hit.norm_path.clone(), hit);
            }
        }
    }

    let items: Vec<CandidateHit> = by_path.into_values().collect();
    let mut drop_indices = BTreeSet::new();

    for (i, ancestor) in items.iter().enumerate() {
        let prefix = format!("{}/", ancestor.norm_path.trim_end_matches('/'));
        let mut non_subdir_children = Vec::new();
        let mut subdir_children = Vec::new();

        for (j, other) in items.iter().enumerate() {
            if i == j {
                continue;
            }
            if let Some(rel) = other.norm_path.strip_prefix(&prefix) {
                if is_standard_game_subdir_rel(rel) {
                    subdir_children.push(j);
                } else {
                    non_subdir_children.push(j);
                }
            }
        }

        if non_subdir_children.len() >= 2 {
            // Ancestor is a container holding multiple separate games.
            drop_indices.insert(i);
        } else if !subdir_children.is_empty() || (!non_subdir_children.is_empty() && ancestor.result.detected_engine.is_some()) {
            for j in subdir_children {
                drop_indices.insert(j);
            }
            if ancestor.result.detected_engine.is_some() {
                for j in non_subdir_children {
                    drop_indices.insert(j);
                }
            }
        }
    }

    let mut results = Vec::new();
    for (idx, hit) in items.into_iter().enumerate() {
        if drop_indices.contains(&idx) {
            continue;
        }
        let dir_name = hit
            .result
            .install_path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Game")
            .to_owned();

        let slug: String = hit
            .result
            .title
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let clean_slug = slug.trim_matches('-');
        let slug_part = if clean_slug.is_empty() {
            "game"
        } else {
            clean_slug
        };

        let hash_hex = blake3::hash(hit.norm_path.as_bytes()).to_hex();
        let short_hash = &hash_hex[..8];
        let store_app_id = format!("discovered-{slug_part}-{short_hash}");

        let size_bytes = calculate_dir_size(&hit.result.install_path);

        results.push(DiscoveredGame {
            entry: GameEntry {
                title: hit.result.title,
                store: StoreKind::Manual,
                store_app_id,
                build_version: hit.result.build_version,
                install_path: hit.result.install_path,
                install_dir_name: dir_name,
                executable_rel_path: Some(hit.result.executable_rel_path),
                size_bytes,
                platform: Platform::current(),
            },
            score: hit.result.score,
            confidence: hit.result.confidence,
            detected_engine: hit.result.detected_engine,
            signals: hit.result.signals,
            source: hit.source,
        });
    }

    results.sort_by_key(|g| g.entry.title.to_lowercase());
    results
}

/// Discovers standalone DRM-free games using the provided `DiscoveryConfig`.
pub fn discover_drm_free_games(config: &DiscoveryConfig) -> Vec<DiscoveredGame> {
    let excluded_norm: Vec<String> = config
        .exclude_paths
        .iter()
        .map(|p| normalize_path_key(p))
        .collect();

    let roots = if config.search_roots.is_empty() {
        default_search_roots()
    } else {
        config.search_roots.clone()
    };

    // Build parallel work units: check non-protected roots directly, plus top-level children of each root.
    let mut work_units: Vec<(PathBuf, usize, Option<usize>)> = Vec::new();
    let mut direct_root_hits: Vec<CandidateHit> = Vec::new();

    for root in roots {
        if !root.is_dir() {
            continue;
        }
        let root_norm = normalize_path_key(&root);
        if is_path_excluded(&root_norm, &excluded_norm) {
            continue;
        }
        if !is_protected_container_dir(&root) {
            if let Some(hit) = classify_directory(&root, config.min_score) {
                direct_root_hits.push(CandidateHit {
                    result: hit,
                    source: "filesystem_scan".to_owned(),
                    norm_path: root_norm,
                });
                continue;
            }
        }
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let child = entry.path();
            let Ok(meta) = fs::symlink_metadata(&child) else {
                continue;
            };
            if !meta.is_dir() || is_reparse_or_symlink(&meta) {
                continue;
            }
            let child_name_lower = child
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            let appdata_depth = if child_name_lower == "appdata" {
                Some(0)
            } else {
                None
            };
            work_units.push((child, 1, appdata_depth));
        }
    }

    let mut all_hits: Vec<CandidateHit> = work_units
        .par_iter()
        .flat_map_iter(|(unit_dir, depth, appdata_depth)| {
            let mut local = Vec::new();
            traverse_subtree(
                unit_dir,
                *depth,
                *appdata_depth,
                config,
                &excluded_norm,
                &mut local,
            );
            local
        })
        .collect();
    all_hits.extend(direct_root_hits);

    if config.include_os_hints {
        let seen_paths: BTreeSet<String> = all_hits.iter().map(|h| h.norm_path.clone()).collect();
        let seeds = os_hints::collect_os_candidate_seeds();
        let hint_hits: Vec<CandidateHit> = seeds
            .par_iter()
            .filter_map(|seed| {
                let norm = normalize_path_key(&seed.path);
                if seen_paths.contains(&norm) || is_path_excluded(&norm, &excluded_norm) {
                    return None;
                }
                let hit = classify_directory(&seed.path, config.min_score)?;
                Some(CandidateHit {
                    result: hit,
                    source: seed.source.to_owned(),
                    norm_path: norm,
                })
            })
            .collect();
        all_hits.extend(hint_hits);
    }

    resolve_overlaps_and_build_entries(all_hits, &excluded_norm)
}

/// Discovers standalone DRM-free games while automatically excluding all known store
/// installations and Steam `steamapps` library trees.
pub fn discover_drm_free_games_excluding(known_games: &[GameEntry]) -> Vec<DiscoveredGame> {
    let mut exclude_paths: Vec<PathBuf> = known_games
        .iter()
        .map(|g| g.install_path.clone())
        .collect();

    for steam_lib in SteamAdapter.detect_libraries() {
        let steamapps = steam_lib.join("steamapps");
        if steamapps.is_dir() {
            for steamapps_noise in [
                "downloading",
                "temp",
                "shadercache",
                "compatdata",
                "workshop",
            ] {
                let p = steamapps.join(steamapps_noise);
                if p.is_dir() {
                    exclude_paths.push(p);
                }
            }
            let common = steamapps.join("common");
            if let Ok(entries) = fs::read_dir(&common) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        let lower = name.to_ascii_lowercase();
                        if lower == "steamworks shared"
                            || lower == "steamvr"
                            || lower.starts_with("proton")
                            || lower.starts_with("steamlinuxruntime")
                        {
                            exclude_paths.push(p);
                        }
                    }
                }
            }
            for client_subdir in [
                "bin",
                "package",
                "tenfoot",
                "appcache",
                "userdata",
                "friends",
                "servers",
                "controller_base",
                "public",
                "resource",
            ] {
                let p = steam_lib.join(client_subdir);
                if p.is_dir() {
                    exclude_paths.push(p);
                }
            }
        } else {
            exclude_paths.push(steam_lib);
        }
    }

    discover_drm_free_games(&DiscoveryConfig {
        exclude_paths,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stores::discovery::pe::tests::build_synthetic_pe;
    use tempfile::tempdir;

    fn write_bytes_sized(path: &Path, data: &[u8], min_total_bytes: usize) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let mut buf = data.to_vec();
        if buf.len() < min_total_bytes {
            buf.resize(min_total_bytes, 0);
        }
        fs::write(path, buf).unwrap();
    }

    fn write_dummy_exe(path: &Path, imports: &[&str], godot_pck: bool, size: usize) {
        let mut pe = build_synthetic_pe(true, 2, imports, false);
        if pe.len() < size {
            pe.resize(size, 0);
        }
        if godot_pck {
            pe.extend_from_slice(b"GDPC");
        }
        write_bytes_sized(path, &pe, size);
    }

    #[test]
    fn discovers_unity_unreal_godot_gamemaker_rpgmaker_renpy_gog_dosbox_and_custom_cpp() {
        let tmp = tempdir().unwrap();
        let root = tmp.path();

        // 1. Unity game
        let unity = root.join("Hollow Knight Silksong");
        write_dummy_exe(&unity.join("Silksong.exe"), &["kernel32.dll"], false, 64 * 1024);
        write_bytes_sized(&unity.join("UnityPlayer.dll"), b"MZ", 256 * 1024);
        write_bytes_sized(&unity.join("Silksong_Data/globalgamemanagers"), b"data", 4096);

        // 2. Unreal Engine game (nested Binaries/Win64 -> root must resolve to `ActionRPG`)
        let unreal = root.join("ActionRPG");
        fs::create_dir_all(unreal.join("Engine/Binaries")).unwrap();
        write_dummy_exe(
            &unreal.join("MyGame/Binaries/Win64/MyGame-Win64-Shipping.exe"),
            &["d3d12.dll", "xinput1_4.dll"],
            false,
            128 * 1024,
        );
        write_bytes_sized(
            &unreal.join("MyGame/Content/Paks/MyGame-WindowsNoEditor.pak"),
            b"PAK",
            300 * 1024,
        );

        // 3. Godot game with embedded GDPC
        let godot = root.join("Brotato Indie");
        write_dummy_exe(&godot.join("Brotato.exe"), &["opengl32.dll"], true, 300 * 1024);

        // 4. GameMaker game
        let gm = root.join("Katana Zero");
        write_dummy_exe(&gm.join("KatanaZero.exe"), &["d3d11.dll"], false, 64 * 1024);
        write_bytes_sized(&gm.join("data.win"), b"FORM\0\0\0\0", 260 * 1024);

        // 5. RPG Maker MV game (with Chromium runtime files + html5 game marker!)
        let rm = root.join("Omori Portable");
        write_dummy_exe(&rm.join("Game.exe"), &["d3d11.dll"], false, 64 * 1024);
        write_bytes_sized(&rm.join("icudtl.dat"), b"icu", 64 * 1024);
        write_bytes_sized(&rm.join("resources.pak"), b"pak", 256 * 1024);
        write_bytes_sized(&rm.join("www/js/rpg_core.js"), b"// rpg", 1024);
        write_bytes_sized(
            &rm.join("www/data/System.json"),
            br#"{"gameTitle":"OMORI"}"#,
            1024,
        );

        // 6. Ren'Py game
        let renpy = root.join("VisualNovel");
        write_dummy_exe(&renpy.join("VisualNovel.exe"), &["sdl2.dll"], false, 64 * 1024);
        write_bytes_sized(&renpy.join("renpy/common.py"), b"# renpy", 4096);
        write_bytes_sized(&renpy.join("game/archive.rpa"), b"RPA-3.0", 260 * 1024);

        // 7. Classic custom-engine C++ game (no engine DLLs, only PE imports + Data + .pak >= 5 MiB)
        let custom = root.join("Classic Shooter");
        write_dummy_exe(
            &custom.join("ClassicShooter.exe"),
            &["d3d9.dll", "dinput8.dll", "dsound.dll"],
            false,
            128 * 1024,
        );
        write_bytes_sized(&custom.join("Data/world.pak"), b"CUSTOMPAK", 5 * 1024 * 1024 + 1024);
        fs::create_dir_all(custom.join("Sounds")).unwrap();

        // 8. Middleware-only game (`fmodstudio.dll` + `bink2w64.dll`)
        let mw = root.join("Middleware Adventure");
        write_dummy_exe(&mw.join("Adventure.exe"), &["kernel32.dll"], false, 64 * 1024);
        write_bytes_sized(&mw.join("fmodstudio.dll"), b"MZ", 150 * 1024);
        write_bytes_sized(&mw.join("bink2w64.dll"), b"MZ", 150 * 1024);

        // 9. GOG offline game in arbitrary unlisted folder
        let gog = root.join("Arbitrary/MyGogTitle");
        write_dummy_exe(&gog.join("gog_game.exe"), &["kernel32.dll"], false, 300 * 1024);
        fs::write(
            gog.join("goggame-998877.info"),
            r#"{"gameId":"998877","name":"Unlisted GOG Gem","buildId":"42","playTasks":[{"isPrimary":true,"path":"gog_game.exe"}]}"#,
        )
        .unwrap();

        // 10. DOSBox-wrapped retro game
        let dos = root.join("RetroDOS");
        write_dummy_exe(&dos.join("dosbox.exe"), &["sdl.dll"], false, 300 * 1024);
        fs::write(
            dos.join("dosbox_retro.conf"),
            "[autoexec]\nmount c .\nc:\nretro.exe\n",
        )
        .unwrap();
        fs::write(dos.join("RETRO.DAT"), b"retrodata").unwrap();

        let discovered = discover_drm_free_games(&DiscoveryConfig {
            search_roots: vec![root.to_path_buf()],
            include_os_hints: false,
            max_depth: 6,
            min_score: 60,
            exclude_paths: Vec::new(),
        });

        let paths: BTreeSet<PathBuf> = discovered
            .iter()
            .map(|g| g.entry.install_path.clone())
            .collect();

        assert!(paths.contains(&unity), "missing Unity game");
        assert!(paths.contains(&unreal), "missing Unreal root game");
        assert!(paths.contains(&godot), "missing Godot game");
        assert!(paths.contains(&gm), "missing GameMaker game");
        assert!(paths.contains(&rm), "missing RPG Maker game");
        assert!(paths.contains(&renpy), "missing Ren'Py game");
        assert!(paths.contains(&custom), "missing Custom C++ game");
        assert!(paths.contains(&mw), "missing Middleware game");
        assert!(paths.contains(&gog), "missing GOG offline game");
        assert!(paths.contains(&dos), "missing DOSBox game");
        assert_eq!(
            discovered.len(),
            10,
            "unexpected extra hits: {discovered:?}"
        );

        let unreal_entry = discovered
            .iter()
            .find(|g| g.entry.install_path == unreal)
            .unwrap();
        assert_eq!(
            unreal_entry.entry.executable_rel_path.as_deref(),
            Some("MyGame/Binaries/Win64/MyGame-Win64-Shipping.exe")
        );
        let gog_entry = discovered
            .iter()
            .find(|g| g.entry.install_path == gog)
            .unwrap();
        assert_eq!(gog_entry.entry.title, "Unlisted GOG Gem");
        assert_eq!(gog_entry.entry.build_version, "42");
    }

    #[test]
    fn rejects_non_games_electron_repos_stores_installers_and_excluded_paths() {
        let tmp = tempdir().unwrap();
        let root = tmp.path();

        // 1. Chromium / Electron app (VS Code / Discord style)
        let electron = root.join("NotAGameEditor");
        write_dummy_exe(
            &electron.join("Code.exe"),
            &["d3d11.dll", "dxgi.dll"],
            false,
            1024 * 1024,
        );
        write_bytes_sized(&electron.join("resources.pak"), b"pak", 2 * 1024 * 1024);
        write_bytes_sized(&electron.join("chrome_100_percent.pak"), b"pak", 512 * 1024);
        write_bytes_sized(&electron.join("icudtl.dat"), b"icu", 256 * 1024);
        write_bytes_sized(&electron.join("d3dcompiler_47.dll"), b"MZ", 256 * 1024);

        // 2. CUI CLI tool
        let cli_dir = root.join("CliTool");
        let cui_pe = build_synthetic_pe(true, 3, &["kernel32.dll"], false);
        write_bytes_sized(&cli_dir.join("mytool.exe"), &cui_pe, 512 * 1024);

        // 3. Dev repository (.git + Cargo.toml + src)
        let repo = root.join("RustProject");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::write(repo.join("Cargo.toml"), "[package]\nname=\"x\"\n").unwrap();
        write_dummy_exe(&repo.join("target/app.exe"), &["d3d11.dll"], false, 512 * 1024);

        // 4. ColdShelf archive folder
        let archive = root.join("ArchivedGame");
        fs::create_dir_all(&archive).unwrap();
        fs::write(archive.join("coldshelf.toml"), "spec_version = \"1.0\"\n").unwrap();
        write_dummy_exe(&archive.join("game.exe"), &["d3d11.dll"], false, 512 * 1024);

        // 5. Store client (steam.exe) and internal client subdir (`shareplay` inside `upc.exe` root)
        let steam = root.join("SteamClient");
        write_dummy_exe(&steam.join("steam.exe"), &["d3d11.dll"], false, 512 * 1024);
        write_bytes_sized(&steam.join("resources.pak"), b"pak", 512 * 1024);
        write_dummy_exe(
            &steam.join("bin/fossilize-replay.exe"),
            &["kernel32.dll"],
            false,
            512 * 1024,
        );
        write_bytes_sized(&steam.join("bin/mss32.dll"), b"MZ", 512 * 1024);

        let ubi_client = root.join("UbisoftClient");
        write_dummy_exe(&ubi_client.join("upc.exe"), &["kernel32.dll"], false, 256 * 1024);
        write_dummy_exe(
            &ubi_client.join("shareplay/SharePlayClient.exe"),
            &["d3d11.dll", "xinput1_4.dll"],
            false,
            6 * 1024 * 1024,
        );

        // 6. Installer-only folder
        let installer = root.join("SetupBundle");
        write_dummy_exe(&installer.join("setup.exe"), &["kernel32.dll"], false, 512 * 1024);
        write_dummy_exe(
            &installer.join("vcredist_x64.exe"),
            &["kernel32.dll"],
            false,
            512 * 1024,
        );

        // 7. Media-only folder
        let media = root.join("MoviesFolder");
        write_bytes_sized(&media.join("clip.mp4"), b"MP4", 6 * 1024 * 1024);

        // 8. Valid game that is in `exclude_paths` (already known store game)
        let excluded_game = root.join("AlreadyKnownStoreGame");
        write_dummy_exe(
            &excluded_game.join("Known.exe"),
            &["kernel32.dll"],
            false,
            64 * 1024,
        );
        write_bytes_sized(&excluded_game.join("UnityPlayer.dll"), b"MZ", 300 * 1024);

        // 9. Media player bundling DirectX helper DLL (`d3dx9_43.dll`) + Shaders + Lang
        let media_player = root.join("PlayerApp");
        write_dummy_exe(
            &media_player.join("mpc-hc64.exe"),
            &["d3d9.dll", "dxgi.dll"],
            false,
            2 * 1024 * 1024,
        );
        write_bytes_sized(&media_player.join("d3dx9_43.dll"), b"MZ", 2 * 1024 * 1024);
        write_bytes_sized(&media_player.join("Shaders/hlsl.txt"), b"//", 2 * 1024 * 1024);
        fs::create_dir_all(media_player.join("Lang")).unwrap();

        // 10. Generic media/shader app with `d3dx9_43.dll` (unknown exe name, must still be rejected)
        let generic_dx_tool = root.join("ShaderViewer");
        write_dummy_exe(
            &generic_dx_tool.join("viewer.exe"),
            &["d3d9.dll"],
            false,
            2 * 1024 * 1024,
        );
        write_bytes_sized(&generic_dx_tool.join("d3dx9_43.dll"), b"MZ", 2 * 1024 * 1024);
        write_bytes_sized(&generic_dx_tool.join("Shaders/hlsl.txt"), b"//", 2 * 1024 * 1024);
        fs::create_dir_all(generic_dx_tool.join("Lang")).unwrap();

        // 11. System input redistributable (`xinput1_1/2/3.dll` + `*RedistService.exe`)
        let redist_dir = root.join("InputRedist/x64");
        write_dummy_exe(
            &redist_dir.join("InputRedistService.exe"),
            &["kernel32.dll"],
            false,
            300 * 1024,
        );
        write_bytes_sized(&redist_dir.join("xinput1_1.dll"), b"MZ", 100 * 1024);
        write_bytes_sized(&redist_dir.join("xinput1_2.dll"), b"MZ", 100 * 1024);
        write_bytes_sized(&redist_dir.join("xinput1_3.dll"), b"MZ", 100 * 1024);

        // 12. Overlay renderer service inside Unreal-like structure
        let overlay = root.join("OverlayRuntime");
        fs::create_dir_all(overlay.join("Engine/Binaries")).unwrap();
        write_dummy_exe(
            &overlay.join("Artifacts/OverlayRenderer-Win64-Shipping.exe"),
            &["d3d11.dll"],
            false,
            512 * 1024,
        );
        write_bytes_sized(
            &overlay.join("Artifacts/Content/Paks/overlay.pak"),
            b"PAK",
            512 * 1024,
        );

        // 13. Non-game Java application (`.jar` with `com/example/App.class`, no game markers)
        let java_tool = root.join("JavaBusinessApp");
        write_bytes_sized(
            &java_tool.join("app.jar"),
            b"PK\x03\x04dummy-zip-header-com/example/App.class",
            600 * 1024,
        );

        // 14. Regular static website folder (`index.html` + `app.js`, no game engine markers)
        let website = root.join("StaticWebsite");
        write_bytes_sized(&website.join("index.html"), b"<html><body>Hi</body></html>", 1024);
        write_bytes_sized(&website.join("app.js"), b"console.log('hello');", 512 * 1024);

        let discovered = discover_drm_free_games(&DiscoveryConfig {
            search_roots: vec![root.to_path_buf()],
            include_os_hints: false,
            max_depth: 6,
            min_score: 60,
            exclude_paths: vec![excluded_game],
        });

        assert!(
            discovered.is_empty(),
            "expected 0 hits for negative fixtures, got: {discovered:?}"
        );
    }

    #[test]
    fn container_holding_two_child_games_reports_children_not_container() {
        let tmp = tempdir().unwrap();
        let container = tmp.path().join("MyPortableCollection");

        let g1 = container.join("GameOne");
        write_dummy_exe(&g1.join("GameOne.exe"), &["kernel32.dll"], false, 64 * 1024);
        write_bytes_sized(&g1.join("UnityPlayer.dll"), b"MZ", 300 * 1024);

        let g2 = container.join("GameTwo");
        write_dummy_exe(&g2.join("GameTwo.exe"), &["opengl32.dll"], true, 300 * 1024);

        let discovered = discover_drm_free_games(&DiscoveryConfig {
            search_roots: vec![container.clone()],
            include_os_hints: false,
            max_depth: 6,
            min_score: 60,
            exclude_paths: Vec::new(),
        });

        let paths: BTreeSet<PathBuf> = discovered
            .iter()
            .map(|g| g.entry.install_path.clone())
            .collect();
        assert_eq!(paths.len(), 2);
        assert!(paths.contains(&g1));
        assert!(paths.contains(&g2));
        assert!(!paths.contains(&container));
    }

    #[test]
    fn discovers_statically_linked_custom_game_without_middleware_dlls() {
        let tmp = tempdir().unwrap();
        let game = tmp.path().join("StaticIndieGame");
        write_dummy_exe(
            &game.join("StaticIndie.exe"),
            &["d3d11.dll", "xinput1_4.dll"],
            false,
            256 * 1024,
        );
        write_bytes_sized(&game.join("Data/world.dat"), b"DAT", 6 * 1024 * 1024);

        let discovered = discover_drm_free_games(&DiscoveryConfig {
            search_roots: vec![tmp.path().to_path_buf()],
            include_os_hints: false,
            max_depth: 5,
            min_score: 60,
            exclude_paths: Vec::new(),
        });

        assert_eq!(discovered.len(), 1);
        assert_eq!(discovered[0].entry.install_path, game);
    }

    #[test]
    fn discovers_dotnet_java_webgl_rm2k_and_crash_named_games() {
        let tmp = tempdir().unwrap();
        let root = tmp.path();

        // 1. .NET / C# game with native DLLs nested in `runtimes/win-x64/native/`
        let dotnet_game = root.join("DotNetAdventure");
        write_dummy_exe(
            &dotnet_game.join("DotNetAdventure.exe"),
            &["mscoree.dll", "d3d11.dll"],
            false,
            128 * 1024,
        );
        write_bytes_sized(
            &dotnet_game.join("runtimes/win-x64/native/SDL2.dll"),
            b"MZ",
            200 * 1024,
        );
        write_bytes_sized(
            &dotnet_game.join("runtimes/win-x64/native/SharpDX.Direct3D11.dll"),
            b"MZ",
            200 * 1024,
        );

        // 2. Java `.jar`-only LWJGL game launched via `.bat` (zero `.exe`)
        let java_game = root.join("BlockCraftJava");
        let mut jar_bytes = vec![0u8; 320 * 1024];
        jar_bytes[0..4].copy_from_slice(b"PK\x03\x04");
        let marker = b"org/lwjgl/LWJGL.class";
        let tail = jar_bytes.len() - marker.len() - 4;
        jar_bytes[tail..tail + marker.len()].copy_from_slice(marker);
        write_bytes_sized(&java_game.join("BlockCraft.jar"), &jar_bytes, 320 * 1024);
        fs::write(java_game.join("play.bat"), "@echo off\njava -jar BlockCraft.jar\n").unwrap();

        // 3. Unity WebGL standalone folder (zero `.exe`)
        let webgl_game = root.join("WebGLPlatformer");
        write_bytes_sized(
            &webgl_game.join("index.html"),
            b"<!doctype html><html></html>",
            64,
        );
        write_bytes_sized(
            &webgl_game.join("Build/game.loader.js"),
            b"// unity loader",
            64 * 1024,
        );
        write_bytes_sized(&webgl_game.join("Build/game.wasm"), b"\0asm", 300 * 1024);

        // 4. RPG Maker 2000/2003
        let rm2k = root.join("ClassicRM2K");
        write_dummy_exe(&rm2k.join("RPG_RT.exe"), &["ddraw.dll"], false, 128 * 1024);
        write_bytes_sized(&rm2k.join("RPG_RT.ldb"), b"LDB", 300 * 1024);

        // 5. Game executable starting with `Crash` (must NOT be filtered as crash handler)
        let crash_game = root.join("Crash Bandicoot Trilogy");
        write_dummy_exe(
            &crash_game.join("CrashBandicoot.exe"),
            &["d3d11.dll", "xinput1_4.dll"],
            false,
            600 * 1024,
        );
        write_bytes_sized(&crash_game.join("Data/levels.pak"), b"PAK", 300 * 1024);

        let discovered = discover_drm_free_games(&DiscoveryConfig {
            search_roots: vec![root.to_path_buf()],
            include_os_hints: false,
            max_depth: 6,
            min_score: 60,
            exclude_paths: Vec::new(),
        });

        let paths: BTreeSet<PathBuf> = discovered
            .iter()
            .map(|g| g.entry.install_path.clone())
            .collect();
        assert!(paths.contains(&dotnet_game), "missing .NET game");
        assert!(paths.contains(&java_game), "missing Java LWJGL game");
        assert!(paths.contains(&webgl_game), "missing WebGL game");
        assert!(paths.contains(&rm2k), "missing RPG Maker 2000/2003 game");
        assert!(paths.contains(&crash_game), "missing CrashBandicoot game");
        assert_eq!(discovered.len(), 5, "unexpected hits: {discovered:?}");

        let java_entry = discovered
            .iter()
            .find(|g| g.entry.install_path == java_game)
            .unwrap();
        assert_eq!(java_entry.entry.executable_rel_path.as_deref(), Some("play.bat"));

        let webgl_entry = discovered
            .iter()
            .find(|g| g.entry.install_path == webgl_game)
            .unwrap();
        assert_eq!(webgl_entry.entry.executable_rel_path.as_deref(), Some("index.html"));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn skips_windows_ntfs_directory_junctions_without_duplication() {
        let tmp = tempdir().unwrap();
        let real_game = tmp.path().join("RealLocation").join("JunctionTestGame");
        write_dummy_exe(&real_game.join("Game.exe"), &["kernel32.dll"], false, 64 * 1024);
        write_bytes_sized(&real_game.join("UnityPlayer.dll"), b"MZ", 300 * 1024);

        let junction_parent = tmp.path().join("AliasedFolder");
        fs::create_dir_all(&junction_parent).unwrap();
        let junction_path = junction_parent.join("JunctionLink");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&junction_path)
            .arg(&real_game)
            .status()
            .expect("invoke mklink /J");
        assert!(status.success(), "mklink /J failed");

        let discovered = discover_drm_free_games(&DiscoveryConfig {
            search_roots: vec![tmp.path().to_path_buf()],
            include_os_hints: false,
            max_depth: 6,
            min_score: 60,
            exclude_paths: Vec::new(),
        });

        assert_eq!(discovered.len(), 1, "junction should not duplicate game: {discovered:?}");
        assert_eq!(discovered[0].entry.install_path, real_game);
    }

    #[test]
    fn consolidates_versioned_java_minecraft_layout_and_rejects_maven_libs_and_rgb_tools() {
        let tmp = tempdir().unwrap();
        let root = tmp.path();

        // 1. CurseForge / Minecraft versioned layout under `minecraft/Install`
        let mc_install = root.join("curseforge").join("minecraft").join("Install");
        let mut lwjgl_jar = vec![0u8; 320 * 1024];
        lwjgl_jar[0..4].copy_from_slice(b"PK\x03\x04");
        let lwjgl_marker = b"org/lwjgl/LWJGL.class";
        let lpos = lwjgl_jar.len() - lwjgl_marker.len() - 4;
        lwjgl_jar[lpos..lpos + lwjgl_marker.len()].copy_from_slice(lwjgl_marker);
        write_bytes_sized(
            &mc_install.join("libraries/org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3.jar"),
            &lwjgl_jar,
            320 * 1024,
        );

        let mut mc_jar = vec![0u8; 320 * 1024];
        mc_jar[0..4].copy_from_slice(b"PK\x03\x04");
        let mc_marker = b"net/minecraft/client/Main.class";
        let mpos = mc_jar.len() - mc_marker.len() - 4;
        mc_jar[mpos..mpos + mc_marker.len()].copy_from_slice(mc_marker);
        write_bytes_sized(
            &mc_install.join("libraries/net/minecraft/client/1.21.1/client-1.21.1-srg.jar"),
            &mc_jar,
            320 * 1024,
        );
        write_bytes_sized(
            &mc_install.join("versions/1.21.1/1.21.1.json"),
            br#"{"id":"1.21.1"}"#,
            128,
        );
        write_bytes_sized(&mc_install.join("assets/indexes/17.json"), b"{}", 128);
        write_bytes_sized(&mc_install.join("launcher_profiles.json"), b"{}", 128);

        // 2. Standalone Maven library tree without a game root (must yield 0 hits)
        write_bytes_sized(
            &root.join("cache/libraries/org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3.jar"),
            &lwjgl_jar,
            320 * 1024,
        );

        // 3. Hardware RGB add-on utility (`bass.dll` + `SharpDX.Direct3D11.dll`, no PE gfx/input)
        let rgb_tool = root.join("AuraAddOn");
        write_dummy_exe(
            &rgb_tool.join("LM_Support.exe"),
            &["kernel32.dll"],
            false,
            128 * 1024,
        );
        write_bytes_sized(&rgb_tool.join("bass.dll"), b"MZ", 150 * 1024);
        write_bytes_sized(&rgb_tool.join("SharpDX.Direct3D11.dll"), b"MZ", 150 * 1024);

        // 4. Game inside a user folder named `Libraries` (must NOT be pruned by folder name)
        let lib_game = root.join("Libraries").join("MyLibraryGame");
        write_dummy_exe(&lib_game.join("MyLibraryGame.exe"), &["kernel32.dll"], false, 64 * 1024);
        write_bytes_sized(&lib_game.join("UnityPlayer.dll"), b"MZ", 300 * 1024);

        let discovered = discover_drm_free_games(&DiscoveryConfig {
            search_roots: vec![root.to_path_buf()],
            include_os_hints: false,
            max_depth: 10,
            min_score: 60,
            exclude_paths: Vec::new(),
        });

        assert_eq!(discovered.len(), 2, "expected Minecraft + MyLibraryGame: {discovered:?}");
        let paths: BTreeSet<PathBuf> = discovered
            .iter()
            .map(|g| g.entry.install_path.clone())
            .collect();
        assert!(paths.contains(&mc_install));
        assert!(paths.contains(&lib_game));
        assert_eq!(
            discovered
                .iter()
                .find(|g| g.entry.install_path == mc_install)
                .unwrap()
                .entry
                .title,
            "Minecraft"
        );
    }

    #[test]
    fn discovers_console_emulator_bundled_games_and_rejects_bare_emulators() {
        let tmp = tempdir().unwrap();
        let root = tmp.path();

        // 1. Positive: Xbox 360 emulator bundle (`ConsoleTitle/xenia_canary_windows/xenia_canary.exe` + `game/default.xex` with XEX2 magic)
        let xenia_bundle = root.join("ConsoleTitle").join("xenia_canary_windows");
        write_dummy_exe(
            &xenia_bundle.join("xenia_canary.exe"),
            &["d3d12.dll", "xinput1_4.dll"],
            false,
            256 * 1024,
        );
        write_bytes_sized(&xenia_bundle.join("game/default.xex"), b"XEX2\0\0\0\0", 256 * 1024);

        // 2. Positive: PS3 emulator bundle (`ActionPS3/rpcs3/rpcs3.exe` + `PS3_GAME/USRDIR/EBOOT.BIN` with SCE\0 magic)
        let rpcs3_bundle = root.join("ActionPS3").join("rpcs3");
        write_dummy_exe(
            &rpcs3_bundle.join("rpcs3.exe"),
            &["vulkan-1.dll", "xinput1_4.dll"],
            false,
            256 * 1024,
        );
        write_bytes_sized(
            &rpcs3_bundle.join("PS3_GAME/USRDIR/EBOOT.BIN"),
            b"SCE\0\0\0\0\0",
            256 * 1024,
        );

        // 3. Negative: Bare standalone Xenia (no `.xex`/`.iso`, only config + cache)
        let bare_xenia = root.join("Tools").join("xenia_canary_windows");
        write_dummy_exe(
            &bare_xenia.join("xenia_canary.exe"),
            &["d3d12.dll", "xinput1_4.dll"],
            false,
            512 * 1024,
        );
        write_bytes_sized(&bare_xenia.join("xenia-canary.config.toml"), b"[GPU]", 1024);
        write_bytes_sized(&bare_xenia.join("cache/shader.bin"), b"CACHE", 6 * 1024 * 1024);

        // 4. Negative: Bare standalone RPCS3 (no `EBOOT.BIN`)
        let bare_rpcs3 = root.join("Tools").join("rpcs3");
        write_dummy_exe(
            &bare_rpcs3.join("rpcs3.exe"),
            &["vulkan-1.dll", "xinput1_4.dll"],
            false,
            6 * 1024 * 1024,
        );

        let discovered = discover_drm_free_games(&DiscoveryConfig {
            search_roots: vec![root.to_path_buf()],
            include_os_hints: false,
            max_depth: 8,
            min_score: 60,
            exclude_paths: Vec::new(),
        });

        assert_eq!(discovered.len(), 2, "expected only the 2 bundled games: {discovered:?}");

        let xenia_hit = discovered
            .iter()
            .find(|g| g.entry.install_path == xenia_bundle)
            .expect("missing Xbox 360 emulator bundle");
        assert_eq!(xenia_hit.entry.title, "ConsoleTitle");
        assert_eq!(
            xenia_hit.entry.executable_rel_path.as_deref(),
            Some("xenia_canary.exe")
        );
        assert_eq!(
            xenia_hit.detected_engine.as_deref(),
            Some("Xbox 360 Emulator (Xenia)")
        );

        let rpcs3_hit = discovered
            .iter()
            .find(|g| g.entry.install_path == rpcs3_bundle)
            .expect("missing PS3 emulator bundle");
        assert_eq!(rpcs3_hit.entry.title, "ActionPS3");
    }

    #[test]
    fn emulator_profile_scanning_preserves_existing_bundled_emulator_discovery() {
        let tmp = tempdir().unwrap();
        let root = tmp.path();

        // Separate ROM folder scanned via EmulatorProfile
        let roms = root.join("DolphinRoms");
        fs::create_dir_all(&roms).unwrap();
        fs::write(roms.join("Super Mario Sunshine (USA).rvz"), b"RVZ-DATA").unwrap();

        let dolphin_exe = root
            .join("Emulators")
            .join(if cfg!(windows) { "dolphin.exe" } else { "dolphin" });
        write_dummy_exe(&dolphin_exe, &["d3d12.dll"], false, 64 * 1024);

        let profile = crate::emulators::EmulatorProfile {
            id: "dolphin-gc".to_owned(),
            name: "Dolphin".to_owned(),
            preset: crate::emulators::EmulatorPresetId::Dolphin,
            platform_label: "GameCube / Wii".to_owned(),
            executable_path: dolphin_exe,
            core_path: None,
            working_dir: None,
            rom_folders: vec![roms],
            file_extensions: vec!["rvz".to_owned()],
            launch_args: vec!["-b".to_owned(), "-e".to_owned(), "{rom}".to_owned()],
            recursive_scan: true,
            enabled: true,
        };

        // Separate bundled console game (like existing discovery tests)
        let bundled = root.join("BundledTitles").join("ActionPS3").join("rpcs3");
        write_dummy_exe(&bundled.join("rpcs3.exe"), &["vulkan-1.dll"], false, 256 * 1024);
        write_bytes_sized(&bundled.join("PS3_GAME/USRDIR/EBOOT.BIN"), b"SCE\0\0\0\0\0", 256 * 1024);

        let emu_hits = crate::emulators::scan_emulator_profiles(&[profile]);
        assert_eq!(emu_hits.len(), 1);
        assert_eq!(emu_hits[0].entry.title, "Super Mario Sunshine");

        let known: Vec<_> = emu_hits.into_iter().map(|d| d.entry).collect();
        let drm_free = discover_drm_free_games(&DiscoveryConfig {
            search_roots: vec![root.join("BundledTitles")],
            include_os_hints: false,
            max_depth: 8,
            min_score: 60,
            exclude_paths: known.iter().map(|g| g.install_path.clone()).collect(),
        });
        assert_eq!(drm_free.len(), 1);
        assert_eq!(drm_free[0].entry.title, "ActionPS3");
    }
}
