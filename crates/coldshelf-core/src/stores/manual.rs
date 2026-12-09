//! Manual / DRM-Free local folder game adapter.

use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, Platform, StoreKind, StoreManifestFormat, StoreManifestRef};
use crate::stores::{
    calculate_dir_size, find_candidate_executable, RestorePostAction, StoreAdapter,
    StoreRegistrationStatus,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// User-defined local DRM-free game entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ManualGameSpec {
    pub title: String,
    pub install_path: PathBuf,
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub executable_rel_path: Option<String>,
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub version_tag: Option<String>,
}

/// Manual folder adapter for arbitrary DRM-free game directories.
#[derive(Debug, Default, Clone, Copy)]
pub struct ManualAdapter;

impl ManualAdapter {
    /// Builds a `GameEntry` directly from a `ManualGameSpec`.
    pub fn from_spec(spec: &ManualGameSpec) -> Result<GameEntry> {
        if !spec.install_path.is_dir() {
            return Err(ColdShelfError::InvalidPath(format!(
                "game directory does not exist: {}",
                spec.install_path.display()
            )));
        }

        let dir_name = spec
            .install_path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("ManualGame")
            .to_owned();

        let slug: String = spec
            .title
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();

        Ok(GameEntry {
            title: spec.title.clone(),
            store: StoreKind::Manual,
            store_app_id: format!("manual-{}", slug.trim_matches('-')),
            build_version: spec
                .version_tag
                .clone()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "1.0".to_owned()),
            install_path: spec.install_path.clone(),
            install_dir_name: dir_name,
            executable_rel_path: spec
                .executable_rel_path
                .clone()
                .filter(|s| !s.is_empty())
                .or_else(|| find_candidate_executable(&spec.install_path)),
            size_bytes: calculate_dir_size(&spec.install_path),
            platform: Platform::current(),
        })
    }
}

impl StoreAdapter for ManualAdapter {
    fn store_kind(&self) -> StoreKind {
        StoreKind::Manual
    }

    fn detect_libraries(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    fn scan_games(&self, custom_paths: &[PathBuf]) -> Result<Vec<GameEntry>> {
        let mut games = Vec::new();
        for path in custom_paths {
            if !path.is_dir() {
                continue;
            }
            let title = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Manual Game")
                .to_owned();
            if let Ok(entry) = Self::from_spec(&ManualGameSpec {
                title,
                install_path: path.clone(),
                executable_rel_path: None,
                version_tag: None,
            }) {
                games.push(entry);
            }
        }
        Ok(games)
    }

    fn prepare_snapshot(&self, game: &GameEntry) -> Result<StoreManifestRef> {
        let mut metadata = BTreeMap::new();
        metadata.insert("version_tag".to_owned(), game.build_version.clone());
        Ok(StoreManifestRef {
            format: StoreManifestFormat::ManualNone,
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
        let exe_hint = manifest
            .game
            .executable_rel_path
            .as_deref()
            .map(|rel| format!(" Executable: {}", target_dir.join(rel).display()))
            .unwrap_or_default();

        Ok(RestorePostAction {
            message: format!(
                "Manual game '{}' restored cleanly to {}.{}",
                manifest.game.title,
                target_dir.display(),
                exe_hint
            ),
            launch_uri: None,
            registration_status: StoreRegistrationStatus::NotApplicable,
            requires_launcher_restart: false,
        })
    }
}
