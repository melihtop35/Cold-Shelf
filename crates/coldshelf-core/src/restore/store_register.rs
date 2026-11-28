//! Post-restore store registration helper (Steam .acf / GOG / Epic / Amazon / Manual).

use super::source::VolumeSource;
use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::stores::{adapter_for, RestorePostAction};
use std::fs;
use std::path::{Component, Path};

pub(crate) fn register_restored_with_store(
    vol1: &VolumeSource,
    vol1_manifest: &ArchiveManifest,
    destination_dir: &Path,
) -> Result<RestorePostAction> {
    let temp_snap_dir = if !vol1_manifest.store_manifest.snapshot_files.is_empty() {
        let dir = tempfile::tempdir()?;
        for fname in &vol1_manifest.store_manifest.snapshot_files {
            if !matches!(
                Path::new(fname).components().collect::<Vec<_>>().as_slice(),
                [Component::Normal(_)]
            ) {
                return Err(ColdShelfError::InvalidPath(format!(
                    "invalid store snapshot filename '{fname}'"
                )));
            }
            let bytes = vol1.read_bytes(&format!(".coldshelf/store_snapshot/{fname}"))?;
            fs::write(dir.path().join(fname), bytes)?;
        }
        Some(dir)
    } else {
        None
    };

    let adapter = adapter_for(vol1_manifest.game.store);
    let action = adapter.register_restored_game(
        destination_dir,
        vol1_manifest,
        temp_snap_dir.as_ref().map(|dir| dir.path()),
    )?;
    Ok(action)
}
