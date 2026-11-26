//! Clean-room GOG Galaxy & DRM-free (`goggame-*.info`) adapter.

use crate::error::Result;
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, Platform, StoreKind, StoreManifestFormat, StoreManifestRef};
use crate::stores::{calculate_dir_size, find_candidate_executable, RestorePostAction, StoreAdapter};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Clean-room subset of GOG's `goggame-*.info` JSON metadata.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GogInfoFile {
    game_id: Option<String>,
    name: Option<String>,
    build_id: Option<String>,
    version: Option<String>,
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
    fn candidate_roots() -> Vec<PathBuf> {
        let mut roots = Vec::new();
        if cfg!(target_os = "windows") {
            roots.push(PathBuf::from(r"C:\GOG Games"));
            roots.push(PathBuf::from(r"C:\Program Files (x86)\GOG Galaxy\Games"));
            roots.push(PathBuf::from(r"C:\Program Files\GOG Galaxy\Games"));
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
        let build_version = info
            .build_id
            .or(info.version)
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
        let mut search_roots = BTreeSet::new();
        for p in self.detect_libraries() {
            search_roots.insert(p);
        }
        for p in custom_paths {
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
        Ok(games)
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
