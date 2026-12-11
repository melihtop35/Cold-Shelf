//! Physical Shelf deletion and safe live storage-device reconciliation.

use crate::catalog::ColdShelfCatalog;
use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::model::{ProgressReporter, ShelfArchiveRecord};
use crate::restore::inspect_volume;
use crate::storage::{
    find_owning_volume, probe_all_coldshelf_manifests, probe_all_coldshelf_vaults,
    scan_archive_folder, ClassifiedStorageVolume, OsDriveType, StorageEligibility,
};
use crate::vault::{find_vault_root_for_archive, remove_game_from_vault};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// Summary returned after removing a game from the Physical Shelf and/or storage medium.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DeleteShelfArchiveResult {
    pub archive_id: String,
    pub removed_from_catalog: bool,
    pub deleted_from_storage: bool,
    pub storage_was_offline: bool,
    pub deleted_paths: Vec<String>,
    pub updated_vault: bool,
}

/// Summary of catalog entries automatically pruned, imported, or relocated
/// during reconciliation with currently mounted storage volumes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ReconcileShelfResult {
    pub pruned_archive_ids: Vec<String>,
    pub pruned_titles: Vec<String>,
    #[serde(default)]
    pub imported_archive_ids: Vec<String>,
    #[serde(default)]
    pub imported_titles: Vec<String>,
    #[serde(default)]
    pub updated_archive_ids: Vec<String>,
}

impl ReconcileShelfResult {
    /// Returns `true` if reconciliation pruned, imported, or updated any archive record.
    pub fn has_changes(&self) -> bool {
        !self.pruned_archive_ids.is_empty()
            || !self.imported_archive_ids.is_empty()
            || !self.updated_archive_ids.is_empty()
    }
}

pub(crate) fn normalize_path_cmp(path: &Path) -> String {
    let replaced = path.to_string_lossy().replace('\\', "/");
    let lower = if cfg!(target_os = "windows") {
        replaced.to_ascii_lowercase()
    } else {
        replaced
    };
    let trimmed = lower.trim_end_matches('/');
    if trimmed.is_empty() && lower.starts_with('/') {
        "/".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn is_volume_root(path: &Path, volumes: &[ClassifiedStorageVolume]) -> bool {
    if path.parent().is_none() {
        return true;
    }
    let norm = normalize_path_cmp(&crate::storage::resolve_for_volume_match(path));
    volumes.iter().any(|v| {
        normalize_path_cmp(&crate::storage::resolve_for_volume_match(Path::new(
            &v.mount_path,
        ))) == norm
    })
}

fn iso_sibling_path(first_iso: &Path, vol_index: u32) -> Option<PathBuf> {
    let file_name = first_iso.file_name()?.to_string_lossy();
    let lower = file_name.to_ascii_lowercase();
    let needle = "disk1.iso";
    let pos = lower.rfind(needle)?;
    let prefix = &file_name[..pos];
    let replacement = format!("Disk{vol_index}.iso");
    Some(first_iso.with_file_name(format!("{prefix}{replacement}")))
}

fn collect_dir_entries_bottom_up(
    dir: &Path,
    progress: Option<&dyn ProgressReporter>,
    scanned: &mut u64,
) -> Result<(Vec<(PathBuf, bool)>, u64)> {
    let mut entries = Vec::new();
    let mut file_count = 0u64;
    for entry in WalkDir::new(dir).follow_links(false).contents_first(true) {
        let entry = entry?;
        let is_dir = entry.file_type().is_dir();
        entries.push((entry.into_path(), is_dir));
        if !is_dir {
            *scanned += 1;
            file_count += 1;
            if let Some(cb) = progress {
                cb.on_progress("scanning_files", *scanned, 0, "");
            }
        }
    }
    Ok((entries, file_count))
}

fn remove_collected_entries(
    entries: &[(PathBuf, bool)],
    progress: Option<&dyn ProgressReporter>,
    deleted: &mut u64,
    total: u64,
) -> Result<()> {
    for (path, is_dir) in entries {
        if *is_dir {
            fs::remove_dir(path)?;
        } else {
            if let Err(err) = fs::remove_file(path) {
                if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
                    fs::remove_dir(path)?;
                } else {
                    return Err(err.into());
                }
            }
            *deleted += 1;
            if let Some(cb) = progress {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default();
                cb.on_progress("deleting_files", *deleted, total, name);
            }
        }
    }
    Ok(())
}

fn remove_volume_root_coldshelf_artifacts(
    root: &Path,
    deleted_paths: &mut Vec<String>,
    progress: Option<&dyn ProgressReporter>,
) -> Result<()> {
    let toml = root.join("coldshelf.toml");
    let has_toml = toml.is_file();
    let mut scanned = u64::from(has_toml);
    let mut total_files = u64::from(has_toml);
    if has_toml {
        if let Some(cb) = progress {
            cb.on_progress("scanning_files", scanned, 0, "");
        }
    }

    let mut subdir_batches: Vec<(PathBuf, Vec<(PathBuf, bool)>)> = Vec::new();
    for subdir in ["payload", ".coldshelf", "extras", "parity", "artwork"] {
        let dir = root.join(subdir);
        if dir.is_dir() {
            let (entries, count) = collect_dir_entries_bottom_up(&dir, progress, &mut scanned)?;
            total_files = total_files.saturating_add(count);
            subdir_batches.push((dir, entries));
        }
    }

    if total_files > 0 {
        if let Some(cb) = progress {
            cb.on_progress("deleting_files", 0, total_files, "");
        }
    }

    let mut deleted = 0u64;
    if has_toml {
        fs::remove_file(&toml)?;
        deleted_paths.push(toml.to_string_lossy().into_owned());
        deleted += 1;
        if let Some(cb) = progress {
            cb.on_progress("deleting_files", deleted, total_files, "coldshelf.toml");
        }
    }
    for (dir, entries) in subdir_batches {
        remove_collected_entries(&entries, progress, &mut deleted, total_files)?;
        deleted_paths.push(dir.to_string_lossy().into_owned());
    }
    Ok(())
}

/// Safely deletes ColdShelf archive files on disk (supporting standalone folders, volume-root
/// archives, multi-volume `vol_001..vol_NNN`, vault game folders, and Split ISOs).
///
/// Returns `(deleted_from_storage, storage_was_offline, deleted_paths, updated_vault)`.
fn delete_archive_files_on_disk(
    archive_path: &Path,
    archive_id: Option<&str>,
    volume_count: u32,
    volumes: &[ClassifiedStorageVolume],
    progress: Option<&dyn ProgressReporter>,
) -> Result<(bool, bool, Vec<String>, bool)> {
    let inferred_archive_id: Option<String> = archive_id.map(str::to_owned).or_else(|| {
        if archive_path.join("coldshelf.toml").is_file() || archive_path.is_file() {
            inspect_volume(archive_path).ok().map(|m| m.archive_id)
        } else {
            None
        }
    });

    let mut deleted_from_storage = false;
    let mut storage_was_offline = false;
    let mut deleted_paths = Vec::new();
    let mut updated_vault = false;

    let is_iso = archive_path
        .to_string_lossy()
        .to_ascii_lowercase()
        .ends_with(".iso");

    if is_iso && archive_path.is_file() {
        let mut iso_paths = vec![archive_path.to_path_buf()];
        if volume_count > 1 {
            for idx in 2..=volume_count {
                if let Some(sib) = iso_sibling_path(archive_path, idx) {
                    if sib.is_file() {
                        iso_paths.push(sib);
                    }
                }
            }
        }
        let total = iso_paths.len() as u64;
        if let Some(cb) = progress {
            cb.on_progress("deleting_files", 0, total, "");
        }
        for (idx, iso_file) in iso_paths.into_iter().enumerate() {
            fs::remove_file(&iso_file)?;
            let name = iso_file
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_owned();
            deleted_paths.push(iso_file.to_string_lossy().into_owned());
            if let Some(cb) = progress {
                cb.on_progress("deleting_files", (idx + 1) as u64, total, &name);
            }
        }
        deleted_from_storage = true;
    } else if archive_path.is_dir() {
        let has_manifest = archive_path.join("coldshelf.toml").is_file();
        let vault_root_nearby = find_vault_root_for_archive(archive_path);
        if !has_manifest && !(inferred_archive_id.is_some() && vault_root_nearby.is_some()) {
            return Err(ColdShelfError::InvalidPath(
                "Target directory does not contain a ColdShelf archive manifest (coldshelf.toml)."
                    .to_owned(),
            ));
        }

        if is_volume_root(archive_path, volumes) {
            remove_volume_root_coldshelf_artifacts(archive_path, &mut deleted_paths, progress)?;
            deleted_from_storage = !deleted_paths.is_empty();
        } else {
            let mut target_roots = vec![archive_path.to_path_buf()];
            let is_multi_vol_root = archive_path.file_name().and_then(|s| s.to_str())
                == Some("vol_001")
                && volume_count > 1;
            if is_multi_vol_root {
                if let Some(parent) = archive_path.parent() {
                    for idx in 2..=volume_count {
                        let sib = parent.join(format!("vol_{idx:03}"));
                        if sib.is_dir() && sib.join("coldshelf.toml").is_file() {
                            target_roots.push(sib);
                        }
                    }
                }
            }

            let mut scanned = 0u64;
            let mut total_files = 0u64;
            let mut batches = Vec::with_capacity(target_roots.len());
            for root in target_roots {
                let (entries, count) =
                    collect_dir_entries_bottom_up(&root, progress, &mut scanned)?;
                total_files = total_files.saturating_add(count);
                batches.push((root, entries));
            }
            if total_files > 0 {
                if let Some(cb) = progress {
                    cb.on_progress("deleting_files", 0, total_files, "");
                }
            }
            let mut deleted = 0u64;
            for (root, entries) in batches {
                remove_collected_entries(&entries, progress, &mut deleted, total_files)?;
                deleted_paths.push(root.to_string_lossy().into_owned());
            }
            deleted_from_storage = true;

            if is_multi_vol_root {
                if let Some(parent) = archive_path.parent() {
                    if !is_volume_root(parent, volumes) {
                        let _ = fs::remove_dir(parent);
                    }
                }
            }
        }
    } else {
        // Target file or directory is not present on disk right now.
        if find_owning_volume(archive_path, volumes).is_none() {
            storage_was_offline = true;
        }
    }

    if !storage_was_offline {
        if let Some(vault_root) = find_vault_root_for_archive(archive_path) {
            if let Some(aid) = inferred_archive_id.as_deref() {
                if let Some(cb) = progress {
                    cb.on_progress("updating_catalog", 0, 0, "");
                }
                match remove_game_from_vault(&vault_root, aid) {
                    Ok(true) => updated_vault = true,
                    Ok(false) => {}
                    Err(ColdShelfError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(err) => return Err(err),
                }
            }
        }
    }

    Ok((
        deleted_from_storage,
        storage_was_offline,
        deleted_paths,
        updated_vault,
    ))
}

/// Removes an archive entry from the Physical Shelf catalog and optionally deletes its files on storage.
pub fn delete_shelf_archive_with_volumes(
    catalog: &ColdShelfCatalog,
    archive_id: &str,
    delete_files_on_storage: bool,
    volumes: &[ClassifiedStorageVolume],
) -> Result<DeleteShelfArchiveResult> {
    delete_shelf_archive_with_progress(catalog, archive_id, delete_files_on_storage, volumes, None)
}

/// Progress-reporting variant of [`delete_shelf_archive_with_volumes`].
pub fn delete_shelf_archive_with_progress(
    catalog: &ColdShelfCatalog,
    archive_id: &str,
    delete_files_on_storage: bool,
    volumes: &[ClassifiedStorageVolume],
    progress: Option<&dyn ProgressReporter>,
) -> Result<DeleteShelfArchiveResult> {
    let Some(rec) = catalog.get_shelf_archive(archive_id)? else {
        return Ok(DeleteShelfArchiveResult {
            archive_id: archive_id.to_owned(),
            removed_from_catalog: false,
            deleted_from_storage: false,
            storage_was_offline: false,
            deleted_paths: Vec::new(),
            updated_vault: false,
        });
    };

    let (deleted_from_storage, storage_was_offline, deleted_paths, updated_vault) =
        if delete_files_on_storage {
            delete_archive_files_on_disk(
                Path::new(&rec.archive_path),
                Some(&rec.archive_id),
                rec.volume_count,
                volumes,
                progress,
            )?
        } else {
            (false, false, Vec::new(), false)
        };

    if let Some(cb) = progress {
        cb.on_progress("updating_catalog", 0, 0, "");
    }
    let removed_from_catalog = catalog.delete_shelf_archive(archive_id)?;
    Ok(DeleteShelfArchiveResult {
        archive_id: archive_id.to_owned(),
        removed_from_catalog,
        deleted_from_storage,
        storage_was_offline,
        deleted_paths,
        updated_vault,
    })
}

/// Deletes ColdShelf archive files directly from storage AND removes any corresponding entries
/// from the Physical Shelf catalog + Vault manifest.
pub fn delete_archive_from_storage_with_volumes(
    catalog: &ColdShelfCatalog,
    archive_path: &Path,
    archive_id: Option<&str>,
    volumes: &[ClassifiedStorageVolume],
) -> Result<DeleteShelfArchiveResult> {
    delete_archive_from_storage_with_progress(catalog, archive_path, archive_id, volumes, None)
}

/// Progress-reporting variant of [`delete_archive_from_storage_with_volumes`].
pub fn delete_archive_from_storage_with_progress(
    catalog: &ColdShelfCatalog,
    archive_path: &Path,
    archive_id: Option<&str>,
    volumes: &[ClassifiedStorageVolume],
    progress: Option<&dyn ProgressReporter>,
) -> Result<DeleteShelfArchiveResult> {
    let target_norm = normalize_path_cmp(archive_path);
    let catalog_records = catalog.list_shelf_archives()?;

    let matching_record = archive_id
        .and_then(|aid| catalog_records.iter().find(|r| r.archive_id == aid))
        .or_else(|| {
            catalog_records
                .iter()
                .find(|r| normalize_path_cmp(Path::new(&r.archive_path)) == target_norm)
        });

    let inspected = inspect_volume(archive_path).ok();
    let resolved_id = archive_id
        .map(str::to_owned)
        .or_else(|| inspected.as_ref().map(|m| m.archive_id.clone()))
        .or_else(|| matching_record.map(|r| r.archive_id.clone()));

    let volume_count = matching_record
        .map(|r| r.volume_count)
        .or_else(|| inspected.as_ref().map(|m| m.volume.total))
        .unwrap_or(1);

    let (deleted_from_storage, storage_was_offline, deleted_paths, updated_vault) =
        delete_archive_files_on_disk(
            archive_path,
            resolved_id.as_deref(),
            volume_count,
            volumes,
            progress,
        )?;

    if let Some(cb) = progress {
        cb.on_progress("updating_catalog", 0, 0, "");
    }
    let mut removed_from_catalog = false;
    if let Some(aid) = resolved_id.as_deref() {
        if catalog.delete_shelf_archive(aid)? {
            removed_from_catalog = true;
        }
    }
    let path_removed = catalog.delete_shelf_archives_by_path(&archive_path.to_string_lossy())?;
    if !path_removed.is_empty() {
        removed_from_catalog = true;
    }

    Ok(DeleteShelfArchiveResult {
        archive_id: resolved_id.unwrap_or_default(),
        removed_from_catalog,
        deleted_from_storage,
        storage_was_offline,
        deleted_paths,
        updated_vault,
    })
}

fn confirm_missing_archive_belongs_to_mounted_volume(
    archive_path: &Path,
    media_label: &str,
    vault_id: Option<&str>,
    vol: &ClassifiedStorageVolume,
    volumes: &[ClassifiedStorageVolume],
) -> bool {
    if vol.os_drive_type == OsDriveType::Fixed && !vol.is_removable_media {
        return true;
    }

    if let Some(vid) = vault_id {
        if vol.vault.as_ref().is_some_and(|v| v.vault_id == vid) {
            return true;
        }
    }

    let trimmed_label = media_label.trim();
    if !trimmed_label.is_empty()
        && !trimmed_label.starts_with("ISO (")
        && vol.label.trim().eq_ignore_ascii_case(trimmed_label)
    {
        return true;
    }

    if let Some(parent) = archive_path.parent() {
        if parent.is_dir() && !is_volume_root(parent, volumes) {
            if trimmed_label.starts_with("ISO (") || parent.join("coldshelf-vault.toml").is_file()
            {
                return true;
            }
            if let Some(parent_name) = parent.file_name().and_then(|s| s.to_str()) {
                if parent_name.eq_ignore_ascii_case("ColdShelf")
                    || parent_name.eq_ignore_ascii_case("games")
                {
                    return true;
                }
            }
        }
    }

    false
}

fn volume_media_label(vol: &ClassifiedStorageVolume) -> String {
    let trimmed = vol.label.trim();
    if trimmed.is_empty() {
        vol.mount_path.clone()
    } else {
        trimmed.to_owned()
    }
}

#[allow(clippy::too_many_arguments)]
fn import_or_relocate_record(
    catalog: &ColdShelfCatalog,
    existing_by_id: &mut HashMap<String, ShelfArchiveRecord>,
    archive_id: &str,
    candidate_path: &Path,
    media_label: &str,
    vault_id: Option<&str>,
    vault_label: Option<&str>,
    build_new: impl FnOnce() -> ShelfArchiveRecord,
    imported_archive_ids: &mut Vec<String>,
    imported_titles: &mut Vec<String>,
    updated_archive_ids: &mut Vec<String>,
) -> Result<()> {
    if let Some(existing) = existing_by_id.get(archive_id).cloned() {
        let path_changed =
            normalize_path_cmp(Path::new(&existing.archive_path)) != normalize_path_cmp(candidate_path);
        let vault_changed = (vault_id.is_some() && existing.vault_id.as_deref() != vault_id)
            || (vault_label.is_some() && existing.vault_label.as_deref() != vault_label);
        if path_changed || vault_changed {
            let mut updated = existing;
            updated.archive_path = candidate_path.to_string_lossy().into_owned();
            updated.media_label = media_label.to_owned();
            if let Some(vid) = vault_id {
                updated.vault_id = Some(vid.to_owned());
            }
            if let Some(vlabel) = vault_label {
                updated.vault_label = Some(vlabel.to_owned());
            }
            catalog.upsert_shelf_archive(&updated)?;
            existing_by_id.insert(archive_id.to_owned(), updated);
            updated_archive_ids.push(archive_id.to_owned());
        }
        return Ok(());
    }

    let record = build_new();
    let title = record.title.clone();
    catalog.upsert_shelf_archive(&record)?;
    existing_by_id.insert(archive_id.to_owned(), record);
    imported_archive_ids.push(archive_id.to_owned());
    imported_titles.push(title);
    Ok(())
}

/// Safely reconciles cataloged Physical Shelf records with currently mounted volumes.
///
/// 1. Scans eligible mounted removable volumes for standalone archives (`coldshelf.toml`)
///    and Multi-Game Vaults (`coldshelf-vault.toml`), automatically importing missing
///    records and silently updating `archive_path` when a drive letter / mount point changes.
/// 2. Prunes a missing archive only if its owning storage device is confirmed mounted right now;
///    drives that are unplugged/offline or swapped with a different medium are untouched.
pub fn reconcile_shelf_with_mounted_volumes(
    catalog: &ColdShelfCatalog,
    volumes: &[ClassifiedStorageVolume],
) -> Result<ReconcileShelfResult> {
    reconcile_shelf_with_archive_folders(catalog, volumes, &[])
}

/// Reconciles removable volumes and explicitly registered local archive folders.
pub fn reconcile_shelf_with_archive_folders(
    catalog: &ColdShelfCatalog,
    volumes: &[ClassifiedStorageVolume],
    folders: &[PathBuf],
) -> Result<ReconcileShelfResult> {
    let mut scan_volumes = volumes.to_vec();
    let mut folder_paths = HashSet::new();
    let mut protected_folders = HashSet::new();
    for folder in folders {
        protected_folders.insert(normalize_path_cmp(folder));
        protected_folders.insert(normalize_path_cmp(&crate::storage::resolve_for_volume_match(
            folder,
        )));
        if !folder.is_dir() {
            continue;
        }
        let resolved = crate::storage::resolve_archive_path(folder)?;
        protected_folders.insert(normalize_path_cmp(&resolved));
        let owning = find_owning_volume(&resolved, volumes).ok_or_else(|| {
            ColdShelfError::InvalidPath(format!("Storage volume not found for {}", folder.display()))
        })?;
        let owning_mount = crate::storage::resolve_for_volume_match(Path::new(&owning.mount_path));
        if owning.eligibility != StorageEligibility::EligibleRemovable
            && !(owning.eligibility == StorageEligibility::BlockedInternalFixed
                && owning.os_drive_type == OsDriveType::Fixed
                && normalize_path_cmp(&resolved) != normalize_path_cmp(&owning_mount))
        {
            return Err(ColdShelfError::IneligibleStorageTarget(format!(
                "Archive folder is not eligible: {}", folder.display()
            )));
        }
        let key = normalize_path_cmp(&resolved);
        if folder_paths.insert(key) {
            let mut folder_volume = owning.clone();
            folder_volume.mount_path = resolved.to_string_lossy().into_owned();
            folder_volume.label = folder.to_string_lossy().into_owned();
            folder_volume.eligibility = StorageEligibility::EligibleRemovable;
            folder_volume.manifest = None;
            folder_volume.vault = None;
            scan_volumes.push(folder_volume);
        }
    }
    let mut existing_by_id: HashMap<String, ShelfArchiveRecord> = catalog
        .list_shelf_archives()?
        .into_iter()
        .map(|rec| (rec.archive_id.clone(), rec))
        .collect();
    let mut imported_archive_ids = Vec::new();
    let mut imported_titles = Vec::new();
    let mut updated_archive_ids = Vec::new();
    let mut seen_archive_ids = HashSet::new();

    for vol in scan_volumes
        .iter()
        .filter(|v| v.eligibility == StorageEligibility::EligibleRemovable)
    {
        let mount_path = Path::new(&vol.mount_path);
        let media_label = volume_media_label(vol);
        let registered_folder = folder_paths.contains(&normalize_path_cmp(mount_path));
        let folder_contents = if registered_folder {
            Some(scan_archive_folder(mount_path)?)
        } else {
            None
        };

        // 1a. Multi-Game Vaults on the removable drive
        let mut vaults = folder_contents.as_ref().map(|(_, v)| v.clone())
            .unwrap_or_else(|| probe_all_coldshelf_vaults(mount_path));
        if let Some(extra_vault) = &vol.vault {
            if !vaults.iter().any(|v| v.vault_id == extra_vault.vault_id) {
                vaults.push(extra_vault.clone());
            }
        }
        for vault in vaults {
            for game in &vault.games {
                if !game.full_path.join("coldshelf.toml").is_file() {
                    continue;
                }
                if registered_folder {
                    catalog.preserve_missing_folder_archive(&game.archive_id)?;
                }
                if !seen_archive_ids.insert(game.archive_id.clone()) {
                    continue;
                }
                let game_path = game.full_path.clone();
                let vid = vault.vault_id.clone();
                let vlabel = vault.vault_label.clone();
                let ml = media_label.clone();
                import_or_relocate_record(
                    catalog,
                    &mut existing_by_id,
                    &game.archive_id,
                    &game_path,
                    &ml,
                    Some(&vid),
                    Some(&vlabel),
                    || {
                        let volume_count =
                            inspect_volume(&game_path).map(|m| m.volume.total).unwrap_or(1);
                        ShelfArchiveRecord {
                            archive_id: game.archive_id.clone(),
                            store: game.store,
                            store_app_id: game.store_app_id.clone(),
                            title: game.title.clone(),
                            build_version: game.build_version.clone(),
                            media_label: ml.clone(),
                            shelf_id: None,
                            volume_count,
                            original_size_bytes: game.original_size_bytes,
                            compressed_size_bytes: game.compressed_size_bytes,
                            archive_path: game_path.to_string_lossy().into_owned(),
                            archived_at: game.archived_at,
                            vault_id: Some(vid.clone()),
                            vault_label: Some(vlabel.clone()),
                        }
                    },
                    &mut imported_archive_ids,
                    &mut imported_titles,
                    &mut updated_archive_ids,
                )?;
            }
        }

        // 1b. Standalone ColdShelf archives on the removable drive
        let mut manifests = folder_contents.map(|(m, _)| m)
            .unwrap_or_else(|| probe_all_coldshelf_manifests(mount_path));
        if let Some(summary_path) = vol.manifest.as_ref().and_then(|m| m.archive_path.as_ref()) {
            if summary_path.join("coldshelf.toml").is_file() {
                if let Ok(m) = inspect_volume(summary_path) {
                    if m.volume.index == 1
                        && !manifests.iter().any(|(_, found)| found.archive_id == m.archive_id)
                    {
                        manifests.push((summary_path.clone(), m));
                    }
                }
            }
        }
        for (dir, manifest) in manifests {
            if manifest.volume.index != 1 {
                continue;
            }
            if registered_folder {
                catalog.preserve_missing_folder_archive(&manifest.archive_id)?;
            }
            if !seen_archive_ids.insert(manifest.archive_id.clone()) {
                continue;
            }
            let ml = media_label.clone();
            import_or_relocate_record(
                catalog,
                &mut existing_by_id,
                &manifest.archive_id,
                &dir,
                &ml,
                None,
                None,
                || ShelfArchiveRecord {
                    archive_id: manifest.archive_id.clone(),
                    store: manifest.game.store,
                    store_app_id: manifest.game.store_app_id.clone(),
                    title: manifest.game.title.clone(),
                    build_version: manifest.game.build_version.clone(),
                    media_label: ml.clone(),
                    shelf_id: None,
                    volume_count: manifest.volume.total,
                    original_size_bytes: manifest.archive.original_size_bytes,
                    compressed_size_bytes: manifest.archive.compressed_size_bytes,
                    archive_path: dir.to_string_lossy().into_owned(),
                    archived_at: manifest.created_at,
                    vault_id: None,
                    vault_label: None,
                },
                &mut imported_archive_ids,
                &mut imported_titles,
                &mut updated_archive_ids,
            )?;
        }
    }

    let records = catalog.list_shelf_archives()?;
    let mut pruned_archive_ids = Vec::new();
    let mut pruned_titles = Vec::new();

    for rec in records {
        let p = Path::new(&rec.archive_path);
        let is_iso = rec.archive_path.to_ascii_lowercase().ends_with(".iso");

        if catalog.is_folder_archive(&rec.archive_id)? {
            continue;
        }

        if is_iso {
            if p.is_file() {
                continue;
            }
        } else {
            let toml_path = p.join("coldshelf.toml");
            if toml_path.is_file() {
                let intact = fs::read_to_string(&toml_path)
                    .ok()
                    .and_then(|raw| ArchiveManifest::from_toml_str(&raw).ok())
                    .is_some_and(|m| m.archive_id == rec.archive_id);
                if intact {
                    continue;
                }
            }
        }

        let Some(vol) = find_owning_volume(p, volumes) else {
            // Storage device is unplugged / offline -> preserve catalog record.
            continue;
        };

        let archive_path = normalize_path_cmp(&crate::storage::resolve_for_volume_match(p));
        if protected_folders.iter().any(|folder| {
            archive_path == *folder
                || archive_path.strip_prefix(folder).is_some_and(|suffix| suffix.starts_with('/'))
        }) {
            continue;
        }
        // A missing file on a fixed disk may be a temporarily unavailable
        // cloud placeholder. Do not treat it as proof of deletion.
        if !is_iso && vol.os_drive_type == OsDriveType::Fixed && !vol.is_removable_media
            && vol.eligibility != StorageEligibility::EligibleRemovable
        {
            continue;
        }

        if !confirm_missing_archive_belongs_to_mounted_volume(
            p,
            &rec.media_label,
            rec.vault_id.as_deref(),
            vol,
            volumes,
        ) {
            continue;
        }

        if let Some(rec_vault_id) = rec.vault_id.as_deref() {
            if let Some(vol_vault) = vol.vault.as_ref().filter(|v| v.vault_id == rec_vault_id) {
                let _ = remove_game_from_vault(&vol_vault.root_path, &rec.archive_id);
            } else if let Some(found_vr) = find_vault_root_for_archive(p) {
                if crate::vault::load_vault_manifest(&found_vr)
                    .is_ok_and(|vm| vm.vault_id == rec_vault_id)
                {
                    let _ = remove_game_from_vault(&found_vr, &rec.archive_id);
                }
            }
        }

        pruned_archive_ids.push(rec.archive_id);
        pruned_titles.push(rec.title);
    }

    if !pruned_archive_ids.is_empty() {
        catalog.delete_shelf_archives_by_ids(&pruned_archive_ids)?;
    }

    Ok(ReconcileShelfResult {
        pruned_archive_ids,
        pruned_titles,
        imported_archive_ids,
        imported_titles,
        updated_archive_ids,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Platform, ShelfArchiveRecord, StoreKind};
    use crate::storage::{PartitionClass, StorageBusType, StorageEligibility};
    use crate::vault::{
        inspect_vault, load_vault_manifest, write_vault_manifest_atomic, VaultGameRecord,
        VaultManifest, VAULT_MANIFEST_FILENAME, VAULT_SPEC_VERSION,
    };
    use chrono::Utc;
    use tempfile::tempdir;

    fn make_volume(
        mount_path: &Path,
        label: &str,
        os_drive_type: OsDriveType,
        is_removable_media: bool,
        vault: Option<crate::vault::VaultSummary>,
    ) -> ClassifiedStorageVolume {
        ClassifiedStorageVolume {
            mount_path: mount_path.to_string_lossy().into_owned(),
            label: label.to_owned(),
            file_system: "exFAT".to_owned(),
            bus_type: if is_removable_media {
                StorageBusType::Usb
            } else {
                StorageBusType::Nvme
            },
            os_drive_type,
            is_removable_media,
            partition_class: PartitionClass::StandardData,
            free_bytes: 50_000_000_000,
            total_bytes: 128_000_000_000,
            eligibility: if is_removable_media {
                StorageEligibility::EligibleRemovable
            } else {
                StorageEligibility::BlockedInternalFixed
            },
            eligibility_reason: "test fixture".to_owned(),
            manifest: None,
            manifests: Vec::new(),
            vault,
        }
    }

    fn make_record(
        archive_id: &str,
        title: &str,
        media_label: &str,
        archive_path: &Path,
        volume_count: u32,
        vault_id: Option<&str>,
    ) -> ShelfArchiveRecord {
        ShelfArchiveRecord {
            archive_id: archive_id.to_owned(),
            store: StoreKind::Manual,
            store_app_id: format!("app-{archive_id}"),
            title: title.to_owned(),
            build_version: "1.0".to_owned(),
            media_label: media_label.to_owned(),
            shelf_id: Some("SHELF-T1".to_owned()),
            volume_count,
            original_size_bytes: 1_000_000,
            compressed_size_bytes: 500_000,
            archive_path: archive_path.to_string_lossy().into_owned(),
            archived_at: Utc::now(),
            vault_id: vault_id.map(str::to_owned),
            vault_label: vault_id.map(|_| "Test Vault".to_owned()),
        }
    }

    fn write_minimal_manifest(dir: &Path, archive_id: &str, title: &str) {
        fs::create_dir_all(dir.join("payload")).unwrap();
        fs::create_dir_all(dir.join(".coldshelf")).unwrap();
        fs::write(dir.join("payload").join("data.tar.zst"), b"payload").unwrap();
        fs::write(
            dir.join("coldshelf.toml"),
            format!(
                r#"spec_version = "1.0"
archive_id = "{archive_id}"
created_at = "2026-11-27T00:00:00Z"
created_by = "coldshelf-test"

[game]
title = "{title}"
store = "manual"
store_app_id = "app-{archive_id}"
build_version = "1.0"
original_install_dir = "{title}"
platform = "windows"

[archive]
original_size_bytes = 100
compressed_size_bytes = 50
file_count = 1
compression_algo = "zstd"
compression_level = 6
checksum_algo = "blake3"
stream_blake3 = "0000000000000000000000000000000000000000000000000000000000000000"
read_only = true

[volume]
index = 1
total = 1
media_preset = "single_drive"

[[volume.chunks]]
path = "payload/data.tar.zst"
size_bytes = 7
blake3 = "0000000000000000000000000000000000000000000000000000000000000000"

[store_manifest]
format = "manual_none"
"#
            ),
        )
        .unwrap();
    }

    #[test]
    fn registered_fixed_folder_imports_all_archives_and_preserves_missing_records() {
        let tmp = tempdir().unwrap();
        let cat = ColdShelfCatalog::open(&tmp.path().join("cat.sqlite")).unwrap();
        let root = tmp.path().join("sync");
        for index in 0..40 {
            write_minimal_manifest(
                &root.join("ColdShelf").join(format!("game-{index}")),
                &format!("archive-{index}"),
                &format!("Game {index}"),
            );
        }
        let vault_root = root.join("ColdShelfVaults").join("local-vault");
        write_minimal_manifest(&vault_root.join("games").join("vault-game"), "vault-game", "Vault Game");
        write_vault_manifest_atomic(&vault_root, &VaultManifest {
            spec_version: VAULT_SPEC_VERSION.to_owned(),
            vault_id: "local-vault".to_owned(),
            vault_label: "Local Vault".to_owned(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            created_by: "test".to_owned(),
            games: vec![VaultGameRecord {
                archive_id: "vault-game".to_owned(),
                title: "Vault Game".to_owned(),
                store: StoreKind::Manual,
                store_app_id: "vault-game".to_owned(),
                build_version: "1".to_owned(),
                rel_dir: "games/vault-game".to_owned(),
                original_size_bytes: 100,
                compressed_size_bytes: 50,
                archived_at: Utc::now(),
            }],
        }).unwrap();
        let fixed = make_volume(tmp.path(), "Fixed", OsDriveType::Fixed, false, None);
        let result = reconcile_shelf_with_archive_folders(
            &cat,
            std::slice::from_ref(&fixed),
            std::slice::from_ref(&root),
        )
        .unwrap();
        assert_eq!(result.imported_archive_ids.len(), 41);
        assert_eq!(cat.get_shelf_archive("vault-game").unwrap().unwrap().vault_id.as_deref(), Some("local-vault"));
        fs::remove_file(root.join("ColdShelf").join("game-0").join("coldshelf.toml")).unwrap();
        let result = reconcile_shelf_with_archive_folders(&cat, &[fixed], &[root]).unwrap();
        assert!(result.pruned_archive_ids.is_empty());
        assert!(cat.get_shelf_archive("archive-0").unwrap().is_some());
        assert_eq!(cat.list_shelf_archives().unwrap().len(), 41);
    }

    #[test]
    fn folder_archive_on_removable_media_stays_when_folder_is_unregistered_and_missing() {
        let tmp = tempdir().unwrap();
        let cat = ColdShelfCatalog::open(&tmp.path().join("cat.sqlite")).unwrap();
        let drive = tmp.path().join("usb");
        let folder = drive.join("sync");
        let archive = folder.join("game");
        write_minimal_manifest(&archive, "folder-usb", "Folder USB");
        let volume = make_volume(&drive, "USB", OsDriveType::Removable, true, None);
        reconcile_shelf_with_archive_folders(&cat, std::slice::from_ref(&volume), &[folder]).unwrap();
        fs::remove_file(archive.join("coldshelf.toml")).unwrap();
        let result = reconcile_shelf_with_mounted_volumes(&cat, &[volume]).unwrap();
        assert!(result.pruned_archive_ids.is_empty());
        assert!(cat.get_shelf_archive("folder-usb").unwrap().is_some());
        cat.delete_shelf_archive("folder-usb").unwrap();
        assert!(!cat.is_folder_archive("folder-usb").unwrap());
    }

    #[test]
    fn reconcile_matches_non_canonical_mount_paths_with_resolved_folders() {
        let tmp = tempdir().unwrap();
        let cat = ColdShelfCatalog::open(&tmp.path().join("cat.sqlite")).unwrap();
        let alias = tmp.path().join("alias");
        let drive = tmp.path().join("usb");
        fs::create_dir_all(&alias).unwrap();
        let folder = drive.join("sync");
        let archive = folder.join("game");
        write_minimal_manifest(&archive, "alias-usb", "Alias USB");

        let non_canonical_mount = alias.join("..").join("usb");
        let volume = make_volume(&non_canonical_mount, "USB", OsDriveType::Removable, true, None);
        let result = reconcile_shelf_with_archive_folders(
            &cat,
            std::slice::from_ref(&volume),
            &[folder],
        )
        .unwrap();
        assert_eq!(result.imported_archive_ids, vec!["alias-usb"]);
    }

    #[test]
    fn delete_catalog_only_preserves_disk_files_and_removes_row() {
        let tmp = tempdir().unwrap();
        let cat = ColdShelfCatalog::open(&tmp.path().join("cat.sqlite")).unwrap();
        let usb = tmp.path().join("UsbDrive");
        let arch = usb.join("MyGame");
        write_minimal_manifest(&arch, "arch-keep-files", "Keep Files");

        let rec = make_record("arch-keep-files", "Keep Files", "USB_DRIVE", &arch, 1, None);
        cat.upsert_shelf_archive(&rec).unwrap();

        let vol = make_volume(&usb, "USB_DRIVE", OsDriveType::Removable, true, None);
        let res =
            delete_shelf_archive_with_volumes(&cat, "arch-keep-files", false, &[vol]).unwrap();
        assert!(res.removed_from_catalog);
        assert!(!res.deleted_from_storage);
        assert!(arch.join("coldshelf.toml").is_file());
        assert!(cat.list_shelf_archives().unwrap().is_empty());
    }

    #[test]
    fn delete_with_storage_handles_subfolder_and_volume_root_safely() {
        let tmp = tempdir().unwrap();
        let cat = ColdShelfCatalog::open(&tmp.path().join("cat.sqlite")).unwrap();

        // 1. Subfolder archive
        let sub_usb = tmp.path().join("UsbSub");
        let sub_arch = sub_usb.join("SpaceQuest");
        write_minimal_manifest(&sub_arch, "arch-sub", "Space Quest");
        cat.upsert_shelf_archive(&make_record(
            "arch-sub",
            "Space Quest",
            "SUB",
            &sub_arch,
            1,
            None,
        ))
        .unwrap();

        // 2. Volume-root archive with unrelated user folder on same USB root
        let root_usb = tmp.path().join("UsbRoot");
        write_minimal_manifest(&root_usb, "arch-root", "Root Game");
        fs::create_dir_all(root_usb.join("MyPhotos")).unwrap();
        fs::write(root_usb.join("MyPhotos").join("vacation.jpg"), b"img").unwrap();
        cat.upsert_shelf_archive(&make_record(
            "arch-root",
            "Root Game",
            "ROOT_USB",
            &root_usb,
            1,
            None,
        ))
        .unwrap();

        let volumes = vec![
            make_volume(&sub_usb, "SUB", OsDriveType::Removable, true, None),
            make_volume(&root_usb, "ROOT_USB", OsDriveType::Removable, true, None),
        ];

        let r1 = delete_shelf_archive_with_volumes(&cat, "arch-sub", true, &volumes).unwrap();
        assert!(r1.removed_from_catalog);
        assert!(r1.deleted_from_storage);
        assert!(!sub_arch.exists());

        let r2 = delete_shelf_archive_with_volumes(&cat, "arch-root", true, &volumes).unwrap();
        assert!(r2.removed_from_catalog);
        assert!(r2.deleted_from_storage);
        assert!(!root_usb.join("coldshelf.toml").exists());
        assert!(!root_usb.join("payload").exists());
        // Unrelated user files on volume root stay untouched!
        assert!(root_usb.join("MyPhotos").join("vacation.jpg").is_file());
    }

    #[test]
    fn delete_vault_game_updates_and_cleans_manifest_and_split_isos() {
        let tmp = tempdir().unwrap();
        let cat = ColdShelfCatalog::open(&tmp.path().join("cat.sqlite")).unwrap();

        let vault_root = tmp.path().join("UsbVault").join("ColdShelf");
        let g1_dir = vault_root.join("games").join("alpha");
        let g2_dir = vault_root.join("games").join("beta");
        write_minimal_manifest(&g1_dir, "v-g1", "Alpha");
        write_minimal_manifest(&g2_dir, "v-g2", "Beta");

        let vm = VaultManifest {
            spec_version: VAULT_SPEC_VERSION.to_owned(),
            vault_id: "vault-123".to_owned(),
            vault_label: "Vault 123".to_owned(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            created_by: "test".to_owned(),
            games: vec![
                VaultGameRecord {
                    archive_id: "v-g1".to_owned(),
                    title: "Alpha".to_owned(),
                    store: StoreKind::Manual,
                    store_app_id: "a1".to_owned(),
                    build_version: "1.0".to_owned(),
                    rel_dir: "games/alpha".to_owned(),
                    original_size_bytes: 100,
                    compressed_size_bytes: 50,
                    archived_at: Utc::now(),
                },
                VaultGameRecord {
                    archive_id: "v-g2".to_owned(),
                    title: "Beta".to_owned(),
                    store: StoreKind::Manual,
                    store_app_id: "b2".to_owned(),
                    build_version: "1.0".to_owned(),
                    rel_dir: "games/beta".to_owned(),
                    original_size_bytes: 100,
                    compressed_size_bytes: 50,
                    archived_at: Utc::now(),
                },
            ],
        };
        write_vault_manifest_atomic(&vault_root, &vm).unwrap();

        cat.upsert_shelf_archive(&make_record(
            "v-g1",
            "Alpha",
            "VAULT_USB",
            &g1_dir,
            1,
            Some("vault-123"),
        ))
        .unwrap();
        cat.upsert_shelf_archive(&make_record(
            "v-g2",
            "Beta",
            "VAULT_USB",
            &g2_dir,
            1,
            Some("vault-123"),
        ))
        .unwrap();

        let summary = inspect_vault(&vault_root).unwrap();
        let vol = make_volume(
            &tmp.path().join("UsbVault"),
            "VAULT_USB",
            OsDriveType::Removable,
            true,
            Some(summary),
        );

        let d1 =
            delete_archive_from_storage_with_volumes(&cat, &g1_dir, Some("v-g1"), std::slice::from_ref(&vol))
                .unwrap();
        assert!(d1.deleted_from_storage);
        assert!(d1.removed_from_catalog);
        assert!(d1.updated_vault);
        assert!(!g1_dir.exists());
        assert_eq!(load_vault_manifest(&vault_root).unwrap().games.len(), 1);

        let d2 = delete_shelf_archive_with_volumes(&cat, "v-g2", true, &[vol]).unwrap();
        assert!(d2.deleted_from_storage);
        assert!(d2.updated_vault);
        assert!(!vault_root.join(VAULT_MANIFEST_FILENAME).exists());
        assert!(cat.list_shelf_archives().unwrap().is_empty());

        // Split ISO multi-disc deletion
        let iso_dir = tmp.path().join("FixedIso");
        fs::create_dir_all(&iso_dir).unwrap();
        let disk1 = iso_dir.join("Game_Disk1.iso");
        let disk2 = iso_dir.join("Game_Disk2.iso");
        fs::write(&disk1, b"iso1").unwrap();
        fs::write(&disk2, b"iso2").unwrap();
        cat.upsert_shelf_archive(&make_record(
            "iso-1",
            "Iso Game",
            "ISO (Dvd5)",
            &disk1,
            2,
            None,
        ))
        .unwrap();
        let fixed_vol = make_volume(&iso_dir, "C:", OsDriveType::Fixed, false, None);
        let iso_del = delete_shelf_archive_with_volumes(&cat, "iso-1", true, &[fixed_vol]).unwrap();
        assert_eq!(iso_del.deleted_paths.len(), 2);
        assert!(!disk1.exists());
        assert!(!disk2.exists());
    }

    #[test]
    fn reconcile_protects_offline_or_swapped_usb_and_prunes_externally_deleted_mounted_games() {
        let _ = Platform::current();
        let tmp = tempdir().unwrap();
        let cat = ColdShelfCatalog::open(&tmp.path().join("cat.sqlite")).unwrap();

        let usb_mount = tmp.path().join("RemovableE");
        let missing_on_usb = usb_mount.join("DeletedGame");
        fs::create_dir_all(&usb_mount).unwrap();

        let fixed_mount = tmp.path().join("FixedC");
        let missing_iso = fixed_mount.join("DeletedGame_Disk1.iso");
        fs::create_dir_all(&fixed_mount).unwrap();

        cat.upsert_shelf_archive(&make_record(
            "usb-1",
            "USB Game",
            "GAME_USB",
            &missing_on_usb,
            1,
            None,
        ))
        .unwrap();
        cat.upsert_shelf_archive(&make_record(
            "iso-2",
            "ISO Game",
            "ISO (Dvd5)",
            &missing_iso,
            1,
            None,
        ))
        .unwrap();

        // 1. Offline USB (no volumes mounted) -> nothing pruned
        let res_offline = reconcile_shelf_with_mounted_volumes(&cat, &[]).unwrap();
        assert!(res_offline.pruned_archive_ids.is_empty());
        assert_eq!(cat.list_shelf_archives().unwrap().len(), 2);

        // 2. Different USB drive mounted at same path (label mismatch!) -> USB game still protected
        let other_usb = make_volume(&usb_mount, "OTHER_PHOTOS_USB", OsDriveType::Removable, true, None);
        let res_swapped = reconcile_shelf_with_mounted_volumes(&cat, &[other_usb]).unwrap();
        assert!(res_swapped.pruned_archive_ids.is_empty());
        assert_eq!(cat.list_shelf_archives().unwrap().len(), 2);

        // 3. Matching USB (GAME_USB) AND fixed drive mounted -> both externally deleted games pruned
        let matching_usb = make_volume(&usb_mount, "GAME_USB", OsDriveType::Removable, true, None);
        let fixed_vol = make_volume(&fixed_mount, "LocalDisk", OsDriveType::Fixed, false, None);
        let res_mounted =
            reconcile_shelf_with_mounted_volumes(&cat, &[matching_usb, fixed_vol]).unwrap();
        assert_eq!(res_mounted.pruned_archive_ids.len(), 2);
        assert!(cat.list_shelf_archives().unwrap().is_empty());
    }

    #[test]
    fn reconcile_auto_imports_standalone_and_vault_archives_into_fresh_catalog() {
        let tmp = tempdir().unwrap();
        let cat = ColdShelfCatalog::open(&tmp.path().join("fresh.sqlite")).unwrap();

        let usb_mount = tmp.path().join("LegacyUsb");
        let standalone_dir = usb_mount.join("ColdShelf").join("chrono-trigger");
        write_minimal_manifest(&standalone_dir, "arch-standalone-1", "Chrono Trigger");

        let vault_root = usb_mount.join("ColdShelfVaults").join("weekend-pack");
        let vg1_dir = vault_root.join("games").join("hollow-knight");
        let vg2_dir = vault_root.join("games").join("celeste");
        write_minimal_manifest(&vg1_dir, "arch-vault-1", "Hollow Knight");
        write_minimal_manifest(&vg2_dir, "arch-vault-2", "Celeste");

        let vm = VaultManifest {
            spec_version: VAULT_SPEC_VERSION.to_owned(),
            vault_id: "vault-legacy-99".to_owned(),
            vault_label: "Weekend Pack".to_owned(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            created_by: "test".to_owned(),
            games: vec![
                VaultGameRecord {
                    archive_id: "arch-vault-1".to_owned(),
                    title: "Hollow Knight".to_owned(),
                    store: StoreKind::Gog,
                    store_app_id: "hk-1".to_owned(),
                    build_version: "1.5".to_owned(),
                    rel_dir: "games/hollow-knight".to_owned(),
                    original_size_bytes: 500,
                    compressed_size_bytes: 250,
                    archived_at: Utc::now(),
                },
                VaultGameRecord {
                    archive_id: "arch-vault-2".to_owned(),
                    title: "Celeste".to_owned(),
                    store: StoreKind::Steam,
                    store_app_id: "cel-2".to_owned(),
                    build_version: "1.4".to_owned(),
                    rel_dir: "games/celeste".to_owned(),
                    original_size_bytes: 300,
                    compressed_size_bytes: 150,
                    archived_at: Utc::now(),
                },
            ],
        };
        write_vault_manifest_atomic(&vault_root, &vm).unwrap();

        // Also place a stray manifest on a non-eligible fixed drive; it must NOT be auto-imported.
        let fixed_mount = tmp.path().join("InternalFixed");
        let fixed_archive = fixed_mount.join("ColdShelf").join("ignored-fixed");
        write_minimal_manifest(&fixed_archive, "arch-fixed-ignored", "Ignored Fixed");

        let usb_vol = make_volume(&usb_mount, "LEGACY_USB", OsDriveType::Removable, true, None);
        let fixed_vol = make_volume(&fixed_mount, "SYSTEM", OsDriveType::Fixed, false, None);

        let res = reconcile_shelf_with_mounted_volumes(&cat, &[usb_vol.clone(), fixed_vol.clone()])
            .unwrap();
        assert!(res.has_changes());
        assert!(res.pruned_archive_ids.is_empty());
        assert!(res.updated_archive_ids.is_empty());
        assert_eq!(res.imported_archive_ids.len(), 3);
        assert!(res
            .imported_archive_ids
            .contains(&"arch-standalone-1".to_owned()));
        assert!(res.imported_archive_ids.contains(&"arch-vault-1".to_owned()));
        assert!(res.imported_archive_ids.contains(&"arch-vault-2".to_owned()));
        assert!(!res
            .imported_archive_ids
            .contains(&"arch-fixed-ignored".to_owned()));

        let all = cat.list_shelf_archives().unwrap();
        assert_eq!(all.len(), 3);
        let standalone = cat.get_shelf_archive("arch-standalone-1").unwrap().unwrap();
        assert_eq!(standalone.title, "Chrono Trigger");
        assert_eq!(standalone.media_label, "LEGACY_USB");
        assert!(standalone.vault_id.is_none());

        let vault_g1 = cat.get_shelf_archive("arch-vault-1").unwrap().unwrap();
        assert_eq!(vault_g1.vault_id.as_deref(), Some("vault-legacy-99"));
        assert_eq!(vault_g1.vault_label.as_deref(), Some("Weekend Pack"));

        // Second reconcile with same volumes is completely idempotent
        let res_second = reconcile_shelf_with_mounted_volumes(&cat, &[usb_vol, fixed_vol]).unwrap();
        assert!(!res_second.has_changes());
    }

    #[test]
    fn reconcile_updates_archive_path_silently_when_usb_drive_letter_changes() {
        let tmp = tempdir().unwrap();
        let cat = ColdShelfCatalog::open(&tmp.path().join("relocate.sqlite")).unwrap();

        let old_usb = tmp.path().join("DriveE");
        let new_usb = tmp.path().join("DriveF");

        // Old mount had the archive at DriveE/ColdShelf/portal-2, with user-assigned shelf_id
        let old_arch = old_usb.join("ColdShelf").join("portal-2");
        cat.upsert_shelf_archive(&make_record(
            "arch-relocate-1",
            "Portal 2",
            "ARCHIVE_USB",
            &old_arch,
            1,
            None,
        ))
        .unwrap();

        // Vault game previously recorded under DriveE
        let old_vault_game = old_usb
            .join("ColdShelfVaults")
            .join("coop")
            .join("games")
            .join("left4dead2");
        cat.upsert_shelf_archive(&make_record(
            "arch-relocate-vault",
            "Left 4 Dead 2",
            "ARCHIVE_USB",
            &old_vault_game,
            1,
            Some("vault-coop"),
        ))
        .unwrap();

        // Now the physical USB is mounted under DriveF instead of DriveE
        let new_arch = new_usb.join("ColdShelf").join("portal-2");
        write_minimal_manifest(&new_arch, "arch-relocate-1", "Portal 2");

        let new_vault_root = new_usb.join("ColdShelfVaults").join("coop");
        let new_vault_game = new_vault_root.join("games").join("left4dead2");
        write_minimal_manifest(&new_vault_game, "arch-relocate-vault", "Left 4 Dead 2");
        write_vault_manifest_atomic(
            &new_vault_root,
            &VaultManifest {
                spec_version: VAULT_SPEC_VERSION.to_owned(),
                vault_id: "vault-coop".to_owned(),
                vault_label: "Co-Op Vault".to_owned(),
                created_at: Utc::now(),
                updated_at: Utc::now(),
                created_by: "test".to_owned(),
                games: vec![VaultGameRecord {
                    archive_id: "arch-relocate-vault".to_owned(),
                    title: "Left 4 Dead 2".to_owned(),
                    store: StoreKind::Steam,
                    store_app_id: "550".to_owned(),
                    build_version: "2.0".to_owned(),
                    rel_dir: "games/left4dead2".to_owned(),
                    original_size_bytes: 100,
                    compressed_size_bytes: 50,
                    archived_at: Utc::now(),
                }],
            },
        )
        .unwrap();

        let mounted_f = make_volume(&new_usb, "ARCHIVE_USB", OsDriveType::Removable, true, None);
        let res = reconcile_shelf_with_mounted_volumes(&cat, &[mounted_f]).unwrap();

        assert!(res.has_changes());
        assert!(res.pruned_archive_ids.is_empty());
        assert!(res.imported_archive_ids.is_empty());
        assert_eq!(res.updated_archive_ids.len(), 2);

        let rec1 = cat.get_shelf_archive("arch-relocate-1").unwrap().unwrap();
        assert_eq!(PathBuf::from(&rec1.archive_path), new_arch);
        assert_eq!(rec1.shelf_id.as_deref(), Some("SHELF-T1"));

        let rec2 = cat
            .get_shelf_archive("arch-relocate-vault")
            .unwrap()
            .unwrap();
        assert_eq!(PathBuf::from(&rec2.archive_path), new_vault_game);
        assert_eq!(rec2.shelf_id.as_deref(), Some("SHELF-T1"));
        assert_eq!(rec2.vault_label.as_deref(), Some("Co-Op Vault"));
    }

    #[test]
    fn legacy_and_store_grouped_archives_coexist_reconcile_and_delete_cleanly() {
        let tmp = tempdir().unwrap();
        let cat = ColdShelfCatalog::open(&tmp.path().join("coexist.sqlite")).unwrap();

        let usb = tmp.path().join("DriveE");
        let legacy_dir = usb.join("ColdShelf").join("10-second-ninja-x");
        let steam_dir = usb.join("ColdShelf").join("steam").join("10-second-ninja-x");
        let amazon_dir = usb.join("ColdShelf").join("amazon").join("10-second-ninja-x");

        write_minimal_manifest(&legacy_dir, "arch-legacy", "10 Second Ninja X");
        write_minimal_manifest(&steam_dir, "arch-steam", "10 Second Ninja X");
        write_minimal_manifest(&amazon_dir, "arch-amazon", "10 Second Ninja X");

        let found = crate::storage::probe_all_coldshelf_manifests(&usb);
        let found_ids: HashSet<String> = found
            .iter()
            .map(|(_, manifest)| manifest.archive_id.clone())
            .collect();
        assert_eq!(
            found_ids,
            HashSet::from([
                "arch-legacy".to_owned(),
                "arch-steam".to_owned(),
                "arch-amazon".to_owned()
            ])
        );

        let vol = make_volume(&usb, "DRIVE_E", OsDriveType::Removable, true, None);
        let res = reconcile_shelf_with_mounted_volumes(&cat, std::slice::from_ref(&vol)).unwrap();
        assert_eq!(res.imported_archive_ids.len(), 3);
        assert_eq!(cat.list_shelf_archives().unwrap().len(), 3);

        // Registered archive folder scan & ID lookup see both legacy and store-grouped copies.
        let folder_canon = fs::canonicalize(&usb).unwrap();
        assert_eq!(
            crate::storage::find_archive_locations(&usb, "arch-legacy").unwrap(),
            vec![folder_canon.join("ColdShelf").join("10-second-ninja-x")]
        );
        assert_eq!(
            crate::storage::find_archive_locations(&usb, "arch-amazon").unwrap(),
            vec![folder_canon
                .join("ColdShelf")
                .join("amazon")
                .join("10-second-ninja-x")]
        );

        // Deleting one store-grouped archive leaves both legacy and sibling store archives intact.
        let del = delete_shelf_archive_with_volumes(&cat, "arch-amazon", true, &[vol]).unwrap();
        assert!(del.removed_from_catalog);
        assert!(del.deleted_from_storage);
        assert!(!amazon_dir.exists());
        assert!(legacy_dir.join("coldshelf.toml").is_file());
        assert!(steam_dir.join("coldshelf.toml").is_file());
        assert_eq!(cat.list_shelf_archives().unwrap().len(), 2);
    }

    #[test]
    fn delete_shelf_archive_with_progress_emits_deleting_files_and_updating_catalog_stages() {
        use std::sync::Mutex;

        #[derive(Default)]
        struct RecordingProgress {
            events: Mutex<Vec<(String, u64, u64, String)>>,
        }

        impl ProgressReporter for RecordingProgress {
            fn on_progress(&self, stage: &str, current: u64, total: u64, current_item: &str) {
                self.events.lock().unwrap().push((
                    stage.to_owned(),
                    current,
                    total,
                    current_item.to_owned(),
                ));
            }
        }

        let tmp = tempdir().unwrap();
        let cat = ColdShelfCatalog::open(&tmp.path().join("prog.sqlite")).unwrap();
        let usb = tmp.path().join("DriveProg");
        let arch = usb.join("ColdShelf").join("steam").join("portal-2");
        write_minimal_manifest(&arch, "arch-prog", "Portal 2");
        fs::write(arch.join("payload").join("data.tar.zst.001"), b"chunk1").unwrap();
        fs::write(arch.join("payload").join("data.tar.zst.002"), b"chunk2").unwrap();
        fs::write(arch.join(".coldshelf").join("checksums.b3"), b"sums").unwrap();

        cat.upsert_shelf_archive(&make_record(
            "arch-prog",
            "Portal 2",
            "DRIVE_PROG",
            &arch,
            1,
            None,
        ))
        .unwrap();

        let vol = make_volume(&usb, "DRIVE_PROG", OsDriveType::Removable, true, None);
        let recorder = RecordingProgress::default();
        let res =
            delete_shelf_archive_with_progress(&cat, "arch-prog", true, &[vol], Some(&recorder))
                .unwrap();

        assert!(res.removed_from_catalog);
        assert!(res.deleted_from_storage);
        assert!(!arch.exists());
        assert!(cat.list_shelf_archives().unwrap().is_empty());

        let events = recorder.events.lock().unwrap();
        assert!(events.iter().any(|(stage, _, _, _)| stage == "scanning_files"));
        let deleting_events: Vec<_> = events
            .iter()
            .filter(|(stage, _, _, _)| stage == "deleting_files")
            .collect();
        assert!(
            deleting_events
                .iter()
                .any(|(_, current, total, _)| *total >= 4 && *current == *total),
            "expected deleting_files to reach current == total >= 4, got {deleting_events:?}"
        );
        assert!(events.iter().any(|(stage, _, _, _)| stage == "updating_catalog"));
    }
}
