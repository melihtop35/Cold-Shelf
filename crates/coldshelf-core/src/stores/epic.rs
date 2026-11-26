//! Clean-room Epic Games (`LauncherInstalled.dat`, `.item`, `.egstore`) adapter.

use crate::error::Result;
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, Platform, StoreKind, StoreManifestFormat, StoreManifestRef};
use crate::stores::{calculate_dir_size, find_candidate_executable, RestorePostAction, StoreAdapter};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EpicItemManifest {
    app_name: Option<String>,
    display_name: Option<String>,
    install_location: Option<String>,
    app_version_string: Option<String>,
    launch_executable: Option<String>,
    install_size: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LauncherInstalledFile {
    #[serde(default)]
    installation_list: Vec<LauncherInstalledEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LauncherInstalledEntry {
    install_location: String,
    app_name: String,
    app_version: Option<String>,
}

/// Epic Games store adapter using public `.item` / `LauncherInstalled.dat` / `.egstore` metadata.
#[derive(Debug, Default, Clone, Copy)]
pub struct EpicAdapter;

impl EpicAdapter {
    fn default_manifest_dirs() -> Vec<PathBuf> {
        let mut dirs_list = Vec::new();
        if cfg!(target_os = "windows") {
            if let Ok(program_data) = std::env::var("ProgramData") {
                let pd = PathBuf::from(program_data);
                dirs_list.push(pd.join(r"Epic\EpicGamesLauncher\Data\Manifests"));
                dirs_list.push(pd.join(r"Epic\UnrealEngineLauncher\LauncherInstalled.dat"));
            } else {
                dirs_list.push(PathBuf::from(r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests"));
                dirs_list.push(PathBuf::from(
                    r"C:\ProgramData\Epic\UnrealEngineLauncher\LauncherInstalled.dat",
                ));
            }
        }
        if let Some(home) = dirs::home_dir() {
            dirs_list.push(home.join("Games/Heroic"));
            dirs_list.push(home.join(".config/epic/manifests"));
        }
        dirs_list
    }

    fn parse_item_file(path: &Path) -> Option<GameEntry> {
        let raw = fs::read_to_string(path).ok()?;
        let item: EpicItemManifest = serde_json::from_str(&raw).ok()?;
        let install_loc = item.install_location?;
        let install_path = PathBuf::from(&install_loc);
        if !install_path.is_dir() {
            return None;
        }

        let app_id = item.app_name?;
        let title = item.display_name.unwrap_or_else(|| app_id.clone());
        let dir_name = install_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&app_id)
            .to_owned();
        let executable_rel_path = item
            .launch_executable
            .filter(|s| !s.is_empty())
            .map(|s| s.replace('\\', "/"))
            .or_else(|| find_candidate_executable(&install_path));
        let size_bytes = item
            .install_size
            .filter(|&s| s > 0)
            .unwrap_or_else(|| calculate_dir_size(&install_path));

        Some(GameEntry {
            title,
            store: StoreKind::Epic,
            store_app_id: app_id,
            build_version: item
                .app_version_string
                .unwrap_or_else(|| "unknown".to_owned()),
            install_path,
            install_dir_name: dir_name,
            executable_rel_path,
            size_bytes,
            platform: Platform::current(),
        })
    }

    fn parse_launcher_installed(path: &Path) -> Vec<GameEntry> {
        let Ok(raw) = fs::read_to_string(path) else {
            return Vec::new();
        };
        let Ok(parsed) = serde_json::from_str::<LauncherInstalledFile>(&raw) else {
            return Vec::new();
        };

        parsed
            .installation_list
            .into_iter()
            .filter_map(|entry| {
                let install_path = PathBuf::from(&entry.install_location);
                if !install_path.is_dir() {
                    return None;
                }
                let dir_name = install_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&entry.app_name)
                    .to_owned();
                Some(GameEntry {
                    title: dir_name.clone(),
                    store: StoreKind::Epic,
                    store_app_id: entry.app_name,
                    build_version: entry.app_version.unwrap_or_else(|| "unknown".to_owned()),
                    executable_rel_path: find_candidate_executable(&install_path),
                    size_bytes: calculate_dir_size(&install_path),
                    install_path,
                    install_dir_name: dir_name,
                    platform: Platform::current(),
                })
            })
            .collect()
    }

    fn scan_egstore_dir(game_dir: &Path) -> Option<GameEntry> {
        let egstore = game_dir.join(".egstore");
        if !egstore.is_dir() {
            return None;
        }
        let entries = fs::read_dir(&egstore).ok()?;
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("mancpn") {
                if let Ok(raw) = fs::read_to_string(&p) {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                        let app_name = val
                            .get("AppName")
                            .and_then(|v| v.as_str())
                            .unwrap_or("epic-game")
                            .to_owned();
                        let dir_name = game_dir
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(&app_name)
                            .to_owned();
                        return Some(GameEntry {
                            title: dir_name.clone(),
                            store: StoreKind::Epic,
                            store_app_id: app_name,
                            build_version: "unknown".to_owned(),
                            install_path: game_dir.to_path_buf(),
                            install_dir_name: dir_name,
                            executable_rel_path: find_candidate_executable(game_dir),
                            size_bytes: calculate_dir_size(game_dir),
                            platform: Platform::current(),
                        });
                    }
                }
            }
        }
        None
    }
    /// Scans only the provided Epic manifest/game paths (without host auto-discovery).
    pub fn scan_paths_only(&self, paths: &[PathBuf]) -> Vec<GameEntry> {
        let mut sources = BTreeSet::new();
        for p in paths {
            if p.exists() {
                sources.insert(p.clone());
            }
        }

        let mut games = Vec::new();
        let mut seen_ids = BTreeSet::new();

        for src in sources {
            if src.is_file() {
                if src.file_name().and_then(|n| n.to_str()) == Some("LauncherInstalled.dat") {
                    for game in Self::parse_launcher_installed(&src) {
                        if seen_ids.insert(game.store_app_id.clone()) {
                            games.push(game);
                        }
                    }
                } else if src.extension().and_then(|e| e.to_str()) == Some("item") {
                    if let Some(game) = Self::parse_item_file(&src) {
                        if seen_ids.insert(game.store_app_id.clone()) {
                            games.push(game);
                        }
                    }
                }
                continue;
            }

            if let Some(direct) = Self::scan_egstore_dir(&src) {
                if seen_ids.insert(direct.store_app_id.clone()) {
                    games.push(direct);
                }
                continue;
            }

            let Ok(entries) = fs::read_dir(&src) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("item") {
                    if let Some(game) = Self::parse_item_file(&p) {
                        if seen_ids.insert(game.store_app_id.clone()) {
                            games.push(game);
                        }
                    }
                } else if p.is_dir() {
                    if let Some(game) = Self::scan_egstore_dir(&p) {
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

impl StoreAdapter for EpicAdapter {
    fn store_kind(&self) -> StoreKind {
        StoreKind::Epic
    }

    fn detect_libraries(&self) -> Vec<PathBuf> {
        Self::default_manifest_dirs()
            .into_iter()
            .filter(|p| p.exists())
            .collect()
    }

    fn scan_games(&self, custom_paths: &[PathBuf]) -> Result<Vec<GameEntry>> {
        let mut sources = self.detect_libraries();
        sources.extend(custom_paths.iter().cloned());
        Ok(self.scan_paths_only(&sources))
    }

    fn prepare_snapshot(&self, game: &GameEntry) -> Result<StoreManifestRef> {
        let mut metadata = BTreeMap::new();
        metadata.insert("app_name".to_owned(), game.store_app_id.clone());
        metadata.insert("build_version".to_owned(), game.build_version.clone());

        Ok(StoreManifestRef {
            format: StoreManifestFormat::EpicItem,
            snapshot_files: Vec::new(),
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
                "Epic game '{}' restored at {}. Start the Epic Games install to the same directory and resume/verify to reuse these files without re-downloading.",
                manifest.game.title,
                target_dir.display()
            ),
            launch_uri: None,
        })
    }
}
