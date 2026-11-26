//! Clean-room store detection and post-restore registration adapters.
//!
//! Phase 1 will implement `steam`, `gog`, `epic`, and `manual` sub-modules.
//! Xbox / Microsoft Store / UWP containers are explicitly out of scope.

use crate::error::Result;
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, StoreKind, StoreManifestRef};
use std::path::{Path, PathBuf};

/// Post-restore guidance returned to the UI or CLI after store injection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestorePostAction {
    pub message: String,
    pub launch_uri: Option<String>,
}

/// Clean-room store adapter contract implemented per storefront in Phase 1.
pub trait StoreAdapter: Send + Sync {
    /// Store identifier handled by this adapter.
    fn store_kind(&self) -> StoreKind;

    /// Discovers default store library roots on the current operating system.
    fn detect_libraries(&self) -> Vec<PathBuf>;

    /// Scans default and custom library roots for installed games.
    fn scan_games(&self, custom_paths: &[PathBuf]) -> Result<Vec<GameEntry>>;

    /// Extracts metadata and snapshot file references to preserve inside `.coldshelf/store_snapshot/`.
    fn prepare_snapshot(&self, game: &GameEntry) -> Result<StoreManifestRef>;

    /// Registers a restored game folder back with its store when supported.
    fn register_restored_game(
        &self,
        target_dir: &Path,
        manifest: &ArchiveManifest,
        snapshot_dir: Option<&Path>,
    ) -> Result<RestorePostAction>;
}
