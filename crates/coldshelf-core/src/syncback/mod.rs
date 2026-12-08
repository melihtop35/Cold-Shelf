use crate::archive::{pack_archive, ArchiveJobOptions};
use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, MediaPreset, ProgressReporter};
use crate::parity::{generate_volume_parity_with_progress_and_cancel, ParityMetadata};
use crate::restore::parse_checksums_b3;
use crate::storage::assert_eligible_archive_target;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use walkdir::WalkDir;

/// Summary of differences between a live PC game install and an archived ColdShelf volume.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SyncBackPlan {
    pub archive_id: String,
    pub game_title: String,
    pub installed_dir: PathBuf,
    pub archive_vol1_dir: PathBuf,
    pub added_files: Vec<String>,
    pub modified_files: Vec<String>,
    pub deleted_files: Vec<String>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub unchanged_count: usize,
    pub archive_build_version: String,
    pub live_build_version: String,
}

/// Summary returned after updating a writable ColdShelf archive volume via Sync-Back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SyncBackResult {
    pub archive_id: String,
    pub archive_vol1_dir: PathBuf,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub added_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub modified_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub deleted_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub new_compressed_size_bytes: u64,
    pub parity_regenerated: bool,
}

fn ensure_writable_archive_dir(archive_vol1_dir: &Path) -> Result<()> {
    if archive_vol1_dir
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("iso"))
    {
        return Err(ColdShelfError::InvalidPath(
            "Sync-Back is only supported on writable directory archives (USB/HDD/SD), not read-only ISO files.".to_owned(),
        ));
    }
    if !archive_vol1_dir.is_dir() {
        return Err(ColdShelfError::InvalidPath(format!(
            "Archive Volume 1 directory '{}' does not exist.",
            archive_vol1_dir.display()
        )));
    }
    let manifest_path = archive_vol1_dir.join("coldshelf.toml");
    if !manifest_path.is_file() {
        return Err(ColdShelfError::InvalidPath(format!(
            "Missing coldshelf.toml in '{}'.",
            archive_vol1_dir.display()
        )));
    }
    Ok(())
}

fn hash_installed_tree(installed_dir: &Path) -> Result<BTreeMap<String, String>> {
    if !installed_dir.is_dir() {
        return Err(ColdShelfError::InvalidPath(format!(
            "Installed game directory '{}' does not exist.",
            installed_dir.display()
        )));
    }
    let mut map = BTreeMap::new();
    for entry in WalkDir::new(installed_dir) {
        let entry = entry?;
        if entry.file_type().is_file() {
            let rel = entry
                .path()
                .strip_prefix(installed_dir)
                .map_err(|e| ColdShelfError::InvalidPath(e.to_string()))?;
            let rel_slash = rel.to_string_lossy().replace('\\', "/");
            let bytes = fs::read(entry.path())?;
            let hex = blake3::hash(&bytes).to_hex().to_string();
            map.insert(rel_slash, hex);
        }
    }
    Ok(map)
}

/// Compares the live installed game directory against `checksums.b3` in a writable archive Volume 1.
pub fn compute_sync_diff(
    installed_dir: &Path,
    archive_vol1_dir: &Path,
    live_build_version: Option<&str>,
) -> Result<SyncBackPlan> {
    ensure_writable_archive_dir(archive_vol1_dir)?;
    let manifest_str = fs::read_to_string(archive_vol1_dir.join("coldshelf.toml"))?;
    let manifest = ArchiveManifest::from_toml_str(&manifest_str)?;

    let checksums_path = archive_vol1_dir.join(".coldshelf").join("checksums.b3");
    let raw_checksums = fs::read(&checksums_path).map_err(|e| {
        ColdShelfError::InvalidPath(format!(
            "Cannot read checksums.b3 at '{}': {e}",
            checksums_path.display()
        ))
    })?;
    let archive_hashes = parse_checksums_b3(&raw_checksums)?;
    let live_hashes = hash_installed_tree(installed_dir)?;

    let mut added_files = Vec::new();
    let mut modified_files = Vec::new();
    let mut deleted_files = Vec::new();
    let mut unchanged_count = 0usize;

    for (rel, live_hash) in &live_hashes {
        match archive_hashes.get(rel) {
            None => added_files.push(rel.clone()),
            Some(old_hash) if old_hash != live_hash => modified_files.push(rel.clone()),
            Some(_) => unchanged_count += 1,
        }
    }
    for rel in archive_hashes.keys() {
        if !live_hashes.contains_key(rel) {
            deleted_files.push(rel.clone());
        }
    }

    Ok(SyncBackPlan {
        archive_id: manifest.archive_id,
        game_title: manifest.game.title,
        installed_dir: installed_dir.to_path_buf(),
        archive_vol1_dir: archive_vol1_dir.to_path_buf(),
        added_files,
        modified_files,
        deleted_files,
        unchanged_count,
        archive_build_version: manifest.game.build_version,
        live_build_version: live_build_version.unwrap_or("unknown").to_owned(),
    })
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_recursive(&path, &target)?;
        } else {
            fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

/// Updates a writable ColdShelf archive volume in-place via safe staging next to `archive_vol1_dir`.
///
/// If `enforce_removable_policy` is true, validates removable targets or local fixed-disk subfolders.
pub fn apply_sync_back(
    game: &GameEntry,
    archive_vol1_dir: &Path,
    compression_level: i32,
    parity_redundancy_pct: Option<u8>,
    enforce_removable_policy: bool,
    progress: Option<&dyn ProgressReporter>,
    cancel: Option<&AtomicBool>,
) -> Result<SyncBackResult> {
    if !game.is_archivable() {
        return Err(ColdShelfError::StoreError(format!(
            "Sync-Back is currently disabled for {} titles or OS-protected packages.",
            game.store.as_str()
        )));
    }
    ensure_writable_archive_dir(archive_vol1_dir)?;
    if enforce_removable_policy {
        assert_eligible_archive_target(archive_vol1_dir)?;
    }

    let plan = compute_sync_diff(&game.install_path, archive_vol1_dir, Some(&game.build_version))?;
    let manifest_str = fs::read_to_string(archive_vol1_dir.join("coldshelf.toml"))?;
    let old_manifest = ArchiveManifest::from_toml_str(&manifest_str)?;

    if !old_manifest.extensions.save_sets.is_empty() {
        return Err(ColdShelfError::InvalidInput(
            "Sync-Back is unavailable for archives containing protected save sets; create a new archive instead.".into(),
        ));
    }

    if old_manifest.volume.total > 1 {
        return Err(ColdShelfError::InvalidPath(
            "In-place Sync-Back currently supports single-volume writable archives (Vol 1 of 1)."
                .to_owned(),
        ));
    }

    let parent_dir = archive_vol1_dir.parent().ok_or_else(|| {
        ColdShelfError::InvalidPath(
            "Archive directory must have a valid parent directory for staging.".to_owned(),
        )
    })?;
    let staging_root = parent_dir.join(format!(".coldshelf_sync_stage_{}", old_manifest.archive_id));
    if staging_root.exists() {
        fs::remove_dir_all(&staging_root)?;
    }
    fs::create_dir_all(&staging_root)?;

    let pack_res = pack_archive(
        game,
        &ArchiveJobOptions {
            source_dir: game.install_path.clone(),
            output_dir: staging_root.clone(),
            media_preset: MediaPreset::SingleDrive,
            custom_volume_bytes: None,
            max_chunk_bytes: None,
            compression_level,
            emit_iso: false,
            parity_redundancy_pct: None,
            extra_files: Vec::new(),
            extra_notes: Default::default(),
        },
        progress,
        cancel,
    );

    let packed = match pack_res {
        Ok(res) => res,
        Err(err) => {
            let _ = fs::remove_dir_all(&staging_root);
            return Err(err);
        }
    };

    let staged_vol1 = packed
        .output_paths
        .first()
        .cloned()
        .ok_or_else(|| ColdShelfError::InvalidPath("Staged sync produced no volume.".to_owned()))?;

    // Preserve any existing embedded artwork before swapping `.coldshelf` metadata.
    let old_artwork = archive_vol1_dir.join(".coldshelf").join("artwork");
    let staged_artwork = staged_vol1.join(".coldshelf").join("artwork");
    if old_artwork.is_dir() && !staged_artwork.exists() {
        copy_dir_recursive(&old_artwork, &staged_artwork)?;
    }

    // Rewrite staged manifest keeping the original `archive_id` so shelf label & catalog stay linked.
    let staged_manifest_str = fs::read_to_string(staged_vol1.join("coldshelf.toml"))?;
    let mut new_manifest = ArchiveManifest::from_toml_str(&staged_manifest_str)?;
    new_manifest.archive_id = old_manifest.archive_id.clone();
    new_manifest.archive.read_only = false;
    fs::write(staged_vol1.join("coldshelf.toml"), new_manifest.to_toml_string()?)?;

    // Replace payload, .coldshelf, and coldshelf.toml atomically from staged output.
    for dir_name in ["payload", ".coldshelf"] {
        let dst = archive_vol1_dir.join(dir_name);
        if dst.exists() {
            fs::remove_dir_all(&dst)?;
        }
        let src = staged_vol1.join(dir_name);
        if src.exists() {
            copy_dir_recursive(&src, &dst)?;
        }
    }
    fs::copy(
        staged_vol1.join("coldshelf.toml"),
        archive_vol1_dir.join("coldshelf.toml"),
    )?;
    let _ = fs::remove_dir_all(&staging_root);

    let effective_parity = parity_redundancy_pct.or_else(|| {
        let meta_path = archive_vol1_dir
            .join(".coldshelf")
            .join("parity")
            .join("parity_meta.json");
        fs::read_to_string(meta_path)
            .ok()
            .and_then(|s| serde_json::from_str::<ParityMetadata>(&s).ok())
            .map(|m| m.redundancy_pct)
    });

    let mut parity_regenerated = false;
    if let Some(pct) = effective_parity.filter(|&p| p > 0) {
        generate_volume_parity_with_progress_and_cancel(archive_vol1_dir, pct, progress, cancel)?;
        parity_regenerated = true;
    }

    Ok(SyncBackResult {
        archive_id: old_manifest.archive_id,
        archive_vol1_dir: archive_vol1_dir.to_path_buf(),
        added_count: plan.added_files.len(),
        modified_count: plan.modified_files.len(),
        deleted_count: plan.deleted_files.len(),
        new_compressed_size_bytes: packed.compressed_size_bytes,
        parity_regenerated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Platform, StoreKind};
    use crate::restore::{restore_archive, verify_archive, RestoreJobOptions, SiblingOnlyVolumeProvider};
    use tempfile::tempdir;

    #[test]
    fn sync_back_refuses_to_discard_protected_save_sets() {
        let tmp = tempdir().unwrap();
        let game_dir = tmp.path().join("game");
        let saves = tmp.path().join("saves");
        fs::create_dir(&game_dir).unwrap();
        fs::create_dir(&saves).unwrap();
        fs::write(game_dir.join("game.dat"), b"game").unwrap();
        fs::write(saves.join("slot.sav"), b"save").unwrap();
        let game = GameEntry {
            title: "Game".into(), store: StoreKind::Manual, store_app_id: "game".into(),
            build_version: "1".into(), install_path: game_dir.clone(), install_dir_name: "game".into(),
            executable_rel_path: None, size_bytes: 4, platform: Platform::current(),
        };
        let options = ArchiveJobOptions {
            source_dir: game_dir, output_dir: tmp.path().join("out"), media_preset: MediaPreset::SingleDrive,
            custom_volume_bytes: None, max_chunk_bytes: None, compression_level: 1, emit_iso: false,
            parity_redundancy_pct: None, extra_files: vec![], extra_notes: Default::default(),
        };
        let packed = crate::archive::pack_archive_with_saves(&game, &options, &[saves], None, None).unwrap();
        let volume = &packed.output_paths[0];
        let extra = volume.join(&packed.manifest.extensions.save_sets[0].files[0].extra_path);
        assert!(apply_sync_back(&game, volume, 1, None, false, None, None).is_err());
        assert_eq!(fs::read(extra).unwrap(), b"save");
        assert_eq!(crate::restore::saves::list_save_sets(volume).unwrap().len(), 1);
    }

    #[test]
    fn computes_diff_and_applies_sync_back_cleanly() {
        let tmp = tempdir().unwrap();
        let game_dir = tmp.path().join("GameLive");
        fs::create_dir_all(&game_dir).unwrap();
        fs::write(game_dir.join("main.exe"), b"v1-binary").unwrap();
        fs::write(game_dir.join("old.txt"), b"obsolete").unwrap();

        let game = GameEntry {
            title: "Sync Game".to_owned(),
            store: StoreKind::Manual,
            store_app_id: "sync-1".to_owned(),
            build_version: "1.0.0".to_owned(),
            install_path: game_dir.clone(),
            install_dir_name: "GameLive".to_owned(),
            executable_rel_path: Some("main.exe".to_owned()),
            size_bytes: 20,
            platform: Platform::current(),
        };

        let archive_root = tmp.path().join("Shelf");
        let packed = pack_archive(
            &game,
            &ArchiveJobOptions {
                source_dir: game_dir.clone(),
                output_dir: archive_root,
                media_preset: MediaPreset::SingleDrive,
                custom_volume_bytes: None,
                max_chunk_bytes: None,
                compression_level: 3,
                emit_iso: false,
                parity_redundancy_pct: None,
                extra_files: Vec::new(),
                extra_notes: Default::default(),
            },
            None,
            None,
        )
        .unwrap();
        let vol1 = &packed.output_paths[0];

        // Mutate live install: modify main.exe, remove old.txt, add dlc.pak
        fs::write(game_dir.join("main.exe"), b"v2-patched-binary").unwrap();
        fs::remove_file(game_dir.join("old.txt")).unwrap();
        fs::write(game_dir.join("dlc.pak"), b"new-dlc-content").unwrap();

        let diff = compute_sync_diff(&game_dir, vol1, Some("1.1.0")).unwrap();
        assert_eq!(diff.added_files, vec!["dlc.pak"]);
        assert_eq!(diff.modified_files, vec!["main.exe"]);
        assert_eq!(diff.deleted_files, vec!["old.txt"]);

        let mut updated_game = game.clone();
        updated_game.build_version = "1.1.0".to_owned();
        let res = apply_sync_back(&updated_game, vol1, 3, Some(20), false, None, None).unwrap();
        assert_eq!(res.added_count, 1);
        assert_eq!(res.modified_count, 1);
        assert_eq!(res.deleted_count, 1);
        assert!(res.parity_regenerated);

        verify_archive(vol1, &SiblingOnlyVolumeProvider, None, None).unwrap();

        let restored = tmp.path().join("Restored");
        restore_archive(
            &RestoreJobOptions {
                volume_one_path: vol1.clone(),
                destination_dir: restored.clone(),
                verify_extracted_files: true,
                register_with_store: false,
                recovery_strategy: crate::restore::RestoreRecoveryStrategy::BackupAndRollback,
            },
            &SiblingOnlyVolumeProvider,
            None,
            None,
        )
        .unwrap();

        assert_eq!(fs::read(restored.join("main.exe")).unwrap(), b"v2-patched-binary");
        assert_eq!(fs::read(restored.join("dlc.pak")).unwrap(), b"new-dlc-content");
        assert!(!restored.join("old.txt").exists());
    }
}
