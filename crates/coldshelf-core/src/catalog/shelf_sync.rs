//! Physical Shelf deletion and safe live storage-device reconciliation.

use crate::catalog::ColdShelfCatalog;
use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::restore::inspect_volume;
use crate::storage::{find_owning_volume, ClassifiedStorageVolume, OsDriveType};
use crate::vault::{find_vault_root_for_archive, remove_game_from_vault};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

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

/// Summary of catalog entries automatically pruned because their archive was deleted on mounted storage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ReconcileShelfResult {
    pub pruned_archive_ids: Vec<String>,
    pub pruned_titles: Vec<String>,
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
    let norm = normalize_path_cmp(path);
    volumes
        .iter()
        .any(|v| normalize_path_cmp(Path::new(&v.mount_path)) == norm)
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

fn remove_volume_root_coldshelf_artifacts(root: &Path, deleted_paths: &mut Vec<String>) -> Result<()> {
    let toml = root.join("coldshelf.toml");
    if toml.is_file() {
        fs::remove_file(&toml)?;
        deleted_paths.push(toml.to_string_lossy().into_owned());
    }
    for subdir in ["payload", ".coldshelf", "extras", "parity", "artwork"] {
        let dir = root.join(subdir);
        if dir.is_dir() {
            fs::remove_dir_all(&dir)?;
            deleted_paths.push(dir.to_string_lossy().into_owned());
        }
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
        fs::remove_file(archive_path)?;
        deleted_paths.push(archive_path.to_string_lossy().into_owned());
        deleted_from_storage = true;
        if volume_count > 1 {
            for idx in 2..=volume_count {
                if let Some(sib) = iso_sibling_path(archive_path, idx) {
                    if sib.is_file() {
                        fs::remove_file(&sib)?;
                        deleted_paths.push(sib.to_string_lossy().into_owned());
                    }
                }
            }
        }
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
            remove_volume_root_coldshelf_artifacts(archive_path, &mut deleted_paths)?;
            deleted_from_storage = !deleted_paths.is_empty();
        } else {
            fs::remove_dir_all(archive_path)?;
            deleted_paths.push(archive_path.to_string_lossy().into_owned());
            deleted_from_storage = true;

            if archive_path.file_name().and_then(|s| s.to_str()) == Some("vol_001")
                && volume_count > 1
            {
                if let Some(parent) = archive_path.parent() {
                    for idx in 2..=volume_count {
                        let sib = parent.join(format!("vol_{idx:03}"));
                        if sib.is_dir() && sib.join("coldshelf.toml").is_file() {
                            fs::remove_dir_all(&sib)?;
                            deleted_paths.push(sib.to_string_lossy().into_owned());
                        }
                    }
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
            )?
        } else {
            (false, false, Vec::new(), false)
        };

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
        delete_archive_files_on_disk(archive_path, resolved_id.as_deref(), volume_count, volumes)?;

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

/// Safely reconciles cataloged Physical Shelf records with currently mounted volumes.
///
/// Only prunes a missing archive if its owning storage device is confirmed mounted right now;
/// drives that are unplugged/offline or swapped with a different medium are untouched.
pub fn reconcile_shelf_with_mounted_volumes(
    catalog: &ColdShelfCatalog,
    volumes: &[ClassifiedStorageVolume],
) -> Result<ReconcileShelfResult> {
    let records = catalog.list_shelf_archives()?;
    let mut pruned_archive_ids = Vec::new();
    let mut pruned_titles = Vec::new();

    for rec in records {
        let p = Path::new(&rec.archive_path);
        let is_iso = rec.archive_path.to_ascii_lowercase().ends_with(".iso");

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
format = "none"
"#
            ),
        )
        .unwrap();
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
}
