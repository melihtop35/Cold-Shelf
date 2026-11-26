//! Post-restore store registration helper (Steam .acf / GOG / Epic / Amazon / Manual).

use super::source::VolumeSource;
use crate::error::Result;
use crate::manifest::ArchiveManifest;
use crate::stores::{adapter_for, RestorePostAction};
use std::fs;
use std::path::Path;

pub(crate) fn register_restored_with_store(
    vol1: &VolumeSource,
    vol1_manifest: &ArchiveManifest,
    destination_dir: &Path,
) -> Result<RestorePostAction> {
    let temp_snap_dir = if !vol1_manifest.store_manifest.snapshot_files.is_empty() {
        let dir = destination_dir.join(".coldshelf-restore-tmp");
        fs::create_dir_all(&dir)?;
        for fname in &vol1_manifest.store_manifest.snapshot_files {
            if let Ok(bytes) = vol1.read_bytes(&format!(".coldshelf/store_snapshot/{fname}")) {
                fs::write(dir.join(fname), bytes)?;
            }
        }
        Some(dir)
    } else {
        None
    };

    let adapter = adapter_for(vol1_manifest.game.store);
    let action = adapter.register_restored_game(
        destination_dir,
        vol1_manifest,
        temp_snap_dir.as_deref(),
    )?;
    if let Some(dir) = temp_snap_dir {
        let _ = fs::remove_dir_all(dir);
    }
    Ok(action)
}
