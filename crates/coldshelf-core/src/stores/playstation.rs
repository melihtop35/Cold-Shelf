//! Catalog-only PlayStation Store adapter.
//!
//! PlayStation Store titles are populated via account sync for library browsing, metadata,
//! and Print Studio box art; archiving and restoring are intentionally disabled.

use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, StoreKind, StoreManifestRef};
use crate::stores::{RestorePostAction, StoreAdapter};
use std::path::{Path, PathBuf};

/// Catalog-only PlayStation Store adapter.
#[derive(Debug, Default, Clone, Copy)]
pub struct PlaystationAdapter;

impl StoreAdapter for PlaystationAdapter {
    fn store_kind(&self) -> StoreKind {
        StoreKind::Playstation
    }

    fn detect_libraries(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    fn scan_games(&self, _custom_paths: &[PathBuf]) -> Result<Vec<GameEntry>> {
        Ok(Vec::new())
    }

    fn prepare_snapshot(&self, _game: &GameEntry) -> Result<StoreManifestRef> {
        Err(ColdShelfError::StoreError(
            "Archiving and restoring are currently disabled for PlayStation Store titles."
                .to_owned(),
        ))
    }

    fn register_restored_game(
        &self,
        _target_dir: &Path,
        _manifest: &ArchiveManifest,
        _snapshot_dir: Option<&Path>,
    ) -> Result<RestorePostAction> {
        Err(ColdShelfError::StoreError(
            "Archiving and restoring are currently disabled for PlayStation Store titles."
                .to_owned(),
        ))
    }
}
