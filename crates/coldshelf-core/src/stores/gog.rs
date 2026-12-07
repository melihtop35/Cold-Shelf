//! Clean-room GOG Galaxy & DRM-free (`goggame-*.info`) adapter.

use crate::error::Result;
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, Platform, StoreKind, StoreManifestFormat, StoreManifestRef};
use crate::stores::{
    calculate_dir_size, find_candidate_executable, RestorePostAction, StoreAdapter,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Clean-room subset of GOG's `goggame-*.info` JSON metadata.
/// Note: GOG uses `version` either as a string (older/manual) or integer schema version (`1`),
/// so we deserialize `version` flexibly as `serde_json::Value`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GogInfoFile {
    game_id: Option<String>,
    name: Option<String>,
    build_id: Option<String>,
    version: Option<serde_json::Value>,
    #[serde(default)]
    play_tasks: Vec<GogPlayTask>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GogPlayTask {
    is_primary: Option<bool>,
    path: Option<String>,
}

/// GOG store adapter for Windows & Linux DRM-free installs.
#[derive(Debug, Default, Clone, Copy)]
pub struct GogAdapter;

impl GogAdapter {
    /// Returns only an explicitly primary play task from the matching local GOG manifest.
    pub fn declared_primary_executable(game: &GameEntry) -> Result<Option<String>> {
        if game.store != StoreKind::Gog
            || game.store_app_id.is_empty()
            || !game.store_app_id.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Ok(None);
        }
        let path = game.install_path.join(format!("goggame-{}.info", game.store_app_id));
        let raw = match fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let info: GogInfoFile = serde_json::from_str(&raw)?;
        if info.game_id.as_deref() != Some(game.store_app_id.as_str()) {
            return Ok(None);
        }
        let tasks: Vec<_> = info.play_tasks.iter().filter(|task| task.is_primary == Some(true)).collect();
        if tasks.len() != 1 {
            return Ok(None);
        }
        Ok(tasks[0].path.as_ref().filter(|path| !path.trim().is_empty())
            .map(|path| path.replace('\\', "/")))
    }

    fn candidate_roots() -> Vec<PathBuf> {
        let mut roots = Vec::new();
        #[cfg(target_os = "windows")]
        {
            use crate::stores::{join_drive_root, mounted_fixed_drive_roots};
            use winreg::enums::HKEY_LOCAL_MACHINE;
            use winreg::RegKey;
            let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
            for key_path in [r"SOFTWARE\WOW6432Node\GOG.com\Games", r"SOFTWARE\GOG.com\Games"] {
                if let Ok(games_key) = hklm.open_subkey(key_path) {
                    for sub_name in games_key.enum_keys().flatten() {
                        if let Ok(game_key) = games_key.open_subkey(&sub_name) {
                            if let Ok(install_path) = game_key.get_value::<String, _>("path") {
                                if !install_path.is_empty() {
                                    roots.push(PathBuf::from(install_path));
                                }
                            }
                        }
                    }
                }
            }
            for drive in mounted_fixed_drive_roots() {
                roots.push(drive.join("GOG Games"));
            }
            if let Some(sys_drive) = std::env::var_os("SystemDrive") {
                roots.push(join_drive_root(&sys_drive, "GOG Games"));
            }
            if let Some(pf86) = std::env::var_os("ProgramFiles(x86)") {
                roots.push(PathBuf::from(pf86).join(r"GOG Galaxy\Games"));
            }
            if let Some(pf) = std::env::var_os("ProgramFiles") {
                roots.push(PathBuf::from(pf).join(r"GOG Galaxy\Games"));
            }
        }
        if let Some(home) = dirs::home_dir() {
            roots.push(home.join("GOG Games"));
            roots.push(home.join("Games/GOG"));
        }
        roots
    }

    fn scan_game_dir(dir: &Path) -> Option<GameEntry> {
        let entries = fs::read_dir(dir).ok()?;
        let info_path = entries
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("goggame-") && n.ends_with(".info"))
            })?;

        let raw = fs::read_to_string(&info_path).ok()?;
        let info: GogInfoFile = serde_json::from_str(&raw).ok()?;

        let dir_name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("GOG Game")
            .to_owned();
        let game_id = info.game_id.unwrap_or_else(|| dir_name.clone());
        let title = info.name.unwrap_or_else(|| dir_name.clone());
        let version_str = info.version.and_then(|v| match v {
            serde_json::Value::String(s) if !s.is_empty() => Some(s),
            serde_json::Value::Number(n) => Some(n.to_string()),
            _ => None,
        });
        let build_version = info
            .build_id
            .filter(|s| !s.is_empty())
            .or(version_str)
            .unwrap_or_else(|| "unknown".to_owned());

        let executable_rel_path = info
            .play_tasks
            .iter()
            .find(|t| t.is_primary == Some(true))
            .or_else(|| info.play_tasks.first())
            .and_then(|t| t.path.clone())
            .map(|p| p.replace('\\', "/"))
            .or_else(|| find_candidate_executable(dir));

        Some(GameEntry {
            title,
            store: StoreKind::Gog,
            store_app_id: game_id,
            build_version,
            install_path: dir.to_path_buf(),
            install_dir_name: dir_name,
            executable_rel_path,
            size_bytes: calculate_dir_size(dir),
            platform: Platform::current(),
        })
    }

    /// Scans only the provided GOG root or game directories (without host auto-discovery).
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

impl StoreAdapter for GogAdapter {
    fn store_kind(&self) -> StoreKind {
        StoreKind::Gog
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
        metadata.insert("game_id".to_owned(), game.store_app_id.clone());
        metadata.insert("build_version".to_owned(), game.build_version.clone());

        let mut snapshot_files = Vec::new();
        if let Ok(entries) = fs::read_dir(&game.install_path) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if let Some(s) = name.to_str() {
                    if s.starts_with("goggame-") && s.ends_with(".info") {
                        snapshot_files.push(s.to_owned());
                    }
                }
            }
        }

        Ok(StoreManifestRef {
            format: StoreManifestFormat::GogInfo,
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
        let exe_hint = manifest
            .game
            .executable_rel_path
            .as_deref()
            .map(|rel| format!(" Launch executable: {}", target_dir.join(rel).display()))
            .unwrap_or_default();

        Ok(RestorePostAction {
            message: format!(
                "GOG DRM-free game '{}' restored at {}. No DRM login required.{}",
                manifest.game.title,
                target_dir.display(),
                exe_hint
            ),
            launch_uri: None,
        })
    }
}
