//! Strict dynamic OS-level removable storage inspection & enforcement.
//!
//! ZERO HARDCODING POLICY: Never checks or assumes drive letters, mount paths,
//! or volume labels to classify fixed vs removable storage. Uses OS hardware
//! bus properties, media flags, and partition attributes exclusively.

#[cfg(not(target_os = "windows"))]
mod linux;
#[cfg(target_os = "windows")]
mod windows;

use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::model::ArchiveManifestSummary;
use crate::restore::inspect_volume;
use crate::vault::{inspect_vault, VaultSummary, VAULT_MANIFEST_FILENAME};
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

/// Minimum partition size (256 MiB) required to exclude EFI/boot/utility partitions dynamically.
pub const MIN_ELIGIBLE_VOLUME_BYTES: u64 = 256 * 1024 * 1024;

/// Physical transport bus reported by the OS storage stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum StorageBusType {
    Usb,
    Sd,
    Mmc,
    FireWire1394,
    Nvme,
    Sata,
    Ata,
    Scsi,
    Sas,
    Raid,
    Virtual,
    FileBackedVirtual,
    Spaces,
    Unknown,
}

impl StorageBusType {
    pub const fn is_external_removable_bus(self) -> bool {
        matches!(self, Self::Usb | Self::Sd | Self::Mmc | Self::FireWire1394)
    }

    pub const fn is_internal_fixed_bus(self) -> bool {
        matches!(
            self,
            Self::Nvme | Self::Sata | Self::Ata | Self::Scsi | Self::Sas | Self::Raid
        )
    }

    pub const fn is_virtual_bus(self) -> bool {
        matches!(self, Self::Virtual | Self::FileBackedVirtual | Self::Spaces)
    }
}

/// High-level OS drive type reported before/alongside bus query.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum OsDriveType {
    Removable,
    Fixed,
    Remote,
    CdRom,
    RamDisk,
    Unknown,
}

/// Dynamic partition role determined from GPT GUIDs / MBR type bytes / Linux mount attributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum PartitionClass {
    StandardData,
    EfiSystemPartition,
    MicrosoftReserved,
    WindowsRecovery,
    Unknown,
}

/// ColdShelf storage target eligibility decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum StorageEligibility {
    EligibleRemovable,
    BlockedInternalFixed,
    BlockedOpticalReadOnly,
    BlockedNetworkOrVirtual,
    FilteredSystemBootOrSmall,
}

/// Dynamically inspected storage volume with hardware/partition classification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ClassifiedStorageVolume {
    pub mount_path: String,
    pub label: String,
    pub file_system: String,
    pub bus_type: StorageBusType,
    pub os_drive_type: OsDriveType,
    pub is_removable_media: bool,
    pub partition_class: PartitionClass,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub free_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_bytes: u64,
    pub eligibility: StorageEligibility,
    pub eligibility_reason: String,
    pub manifest: Option<ArchiveManifestSummary>,
    #[serde(default)]
    pub vault: Option<VaultSummary>,
}

/// Pure, OS-independent eligibility classifier evaluated from hardware & partition signals.
pub fn classify_volume_policy(
    bus_type: StorageBusType,
    is_removable_media: bool,
    os_drive_type: OsDriveType,
    partition_class: PartitionClass,
    total_bytes: u64,
) -> (StorageEligibility, String) {
    if matches!(
        partition_class,
        PartitionClass::EfiSystemPartition
            | PartitionClass::MicrosoftReserved
            | PartitionClass::WindowsRecovery
    ) {
        return (
            StorageEligibility::FilteredSystemBootOrSmall,
            format!("Filtered system/boot partition ({partition_class:?})"),
        );
    }

    if total_bytes < MIN_ELIGIBLE_VOLUME_BYTES {
        return (
            StorageEligibility::FilteredSystemBootOrSmall,
            "Filtered utility/boot partition smaller than 256 MiB".to_owned(),
        );
    }

    if os_drive_type == OsDriveType::CdRom {
        return (
            StorageEligibility::BlockedOpticalReadOnly,
            "Optical read-only drive — use Split ISO mode instead".to_owned(),
        );
    }

    if matches!(os_drive_type, OsDriveType::Remote | OsDriveType::RamDisk)
        || bus_type.is_virtual_bus()
    {
        return (
            StorageEligibility::BlockedNetworkOrVirtual,
            "Network or virtual drive — cannot be used for physical Cold Storage".to_owned(),
        );
    }

    if bus_type.is_external_removable_bus() {
        return (
            StorageEligibility::EligibleRemovable,
            format!("Eligible external removable storage ({bus_type:?})"),
        );
    }

    if is_removable_media && !bus_type.is_internal_fixed_bus() {
        return (
            StorageEligibility::EligibleRemovable,
            "Eligible removable media device".to_owned(),
        );
    }

    (
        StorageEligibility::BlockedInternalFixed,
        format!("Internal fixed drive ({bus_type:?}) — cannot be used for Cold Storage"),
    )
}

fn should_skip_probe_dir(dir_name: &str) -> bool {
    let lower = dir_name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "payload"
            | ".coldshelf"
            | "extras"
            | "parity"
            | "artwork"
            | "store_snapshot"
            | "$recycle.bin"
            | "system volume information"
            | "coldshelfvaults"
            | "lost+found"
            | ".trash"
            | ".trash-1000"
            | "node_modules"
            | ".git"
    )
}

fn manifest_summary_for_dir(dir: &Path) -> Option<ArchiveManifestSummary> {
    if !dir.join("coldshelf.toml").is_file() {
        return None;
    }
    let manifest = inspect_volume(dir).ok()?;
    let mut summary = ArchiveManifestSummary::from(&manifest);
    summary.archive_path = Some(dir.to_path_buf());
    Some(summary)
}

/// Inspects a mounted volume for a ColdShelf archive (`coldshelf.toml`), checking the
/// volume root first and then doing a fast, bounded scan of `ColdShelf/` (up to depth 3)
/// and top-level subdirectories (up to depth 2) without mutating anything.
pub(crate) fn probe_coldshelf_manifest(mount_root: &Path) -> Option<ArchiveManifestSummary> {
    if let Some(summary) = manifest_summary_for_dir(mount_root) {
        return Some(summary);
    }

    const MAX_DIRS_SCANNED: usize = 128;
    let mut visited: usize = 0;
    let mut queue: VecDeque<(PathBuf, u8)> = VecDeque::new();

    // Prioritize ColdShelf/ subtree (supports ColdShelf/<slug> and nested ColdShelf/<slug>/<slug>)
    let coldshelf_dir = mount_root.join("ColdShelf");
    if coldshelf_dir.is_dir() {
        queue.push_back((coldshelf_dir, 3));
    }

    // Also inspect top-level directories on the removable drive up to depth 2
    if let Ok(entries) = fs::read_dir(mount_root) {
        let mut top_dirs: Vec<PathBuf> = entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if !p.is_dir() {
                    return None;
                }
                let name = e.file_name().to_string_lossy().into_owned();
                if name.eq_ignore_ascii_case("ColdShelf") || should_skip_probe_dir(&name) {
                    return None;
                }
                Some(p)
            })
            .collect();
        top_dirs.sort();
        for dir in top_dirs.into_iter().take(32) {
            queue.push_back((dir, 2));
        }
    }

    while let Some((dir, remaining_depth)) = queue.pop_front() {
        if visited >= MAX_DIRS_SCANNED {
            break;
        }
        visited += 1;

        if let Some(summary) = manifest_summary_for_dir(&dir) {
            return Some(summary);
        }

        if remaining_depth == 0 {
            continue;
        }

        if let Ok(entries) = fs::read_dir(&dir) {
            let mut children: Vec<PathBuf> = entries
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    if !p.is_dir() {
                        return None;
                    }
                    let name = e.file_name().to_string_lossy().into_owned();
                    if should_skip_probe_dir(&name) {
                        return None;
                    }
                    Some(p)
                })
                .collect();
            children.sort();
            for child in children.into_iter().take(32) {
                queue.push_back((child, remaining_depth - 1));
            }
        }
    }

    None
}

/// Inspects a mounted volume for a Multi-Game Vault (`coldshelf-vault.toml`) at root,
/// `ColdShelf/`, `ColdShelfVaults/`, or their immediate vault subdirectories.
pub(crate) fn probe_coldshelf_vault(mount_root: &Path) -> Option<VaultSummary> {
    probe_all_coldshelf_vaults(mount_root).into_iter().next()
}

/// Discovers all valid Multi-Game Vaults (`coldshelf-vault.toml`) on a mounted volume
/// without mutating storage.
pub(crate) fn probe_all_coldshelf_vaults(mount_root: &Path) -> Vec<VaultSummary> {
    let mut candidates = vec![
        mount_root.to_path_buf(),
        mount_root.join("ColdShelf"),
        mount_root.join("ColdShelfVaults"),
    ];
    for parent in [mount_root.join("ColdShelfVaults"), mount_root.join("ColdShelf")] {
        if let Ok(entries) = fs::read_dir(&parent) {
            let mut subdirs: Vec<PathBuf> = entries
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    if !p.is_dir() {
                        return None;
                    }
                    let name = e.file_name().to_string_lossy().into_owned();
                    if name.eq_ignore_ascii_case("payload") || name.starts_with('.') {
                        return None;
                    }
                    Some(p)
                })
                .collect();
            subdirs.sort();
            candidates.extend(subdirs.into_iter().take(64));
        }
    }
    if let Ok(entries) = fs::read_dir(mount_root) {
        let mut top_dirs: Vec<PathBuf> = entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if !p.is_dir() {
                    return None;
                }
                let name = e.file_name().to_string_lossy().into_owned();
                if name.eq_ignore_ascii_case("ColdShelf")
                    || name.eq_ignore_ascii_case("ColdShelfVaults")
                    || should_skip_probe_dir(&name)
                {
                    return None;
                }
                Some(p)
            })
            .collect();
        top_dirs.sort();
        candidates.extend(top_dirs.into_iter().take(32));
    }

    let mut seen_vault_ids = HashSet::new();
    let mut vaults = Vec::new();
    for candidate in candidates {
        if candidate.join(VAULT_MANIFEST_FILENAME).is_file() {
            if let Ok(summary) = inspect_vault(&candidate) {
                if seen_vault_ids.insert(summary.vault_id.clone()) {
                    vaults.push(summary);
                }
            }
        }
    }
    vaults
}

/// Discovers all valid standalone Volume-1 ColdShelf archives (`coldshelf.toml`)
/// on a mounted volume (skipping vault directories handled by `probe_all_coldshelf_vaults`).
pub(crate) fn probe_all_coldshelf_manifests(mount_root: &Path) -> Vec<(PathBuf, ArchiveManifest)> {
    let mut found = Vec::new();
    if mount_root.join(VAULT_MANIFEST_FILENAME).is_file() {
        return found;
    }
    if mount_root.join("coldshelf.toml").is_file() {
        if let Ok(manifest) = inspect_volume(mount_root) {
            if manifest.volume.index == 1 {
                found.push((mount_root.to_path_buf(), manifest));
            }
        }
        return found;
    }

    const MAX_DIRS_SCANNED: usize = 256;
    let mut visited: usize = 0;
    let mut queue: VecDeque<(PathBuf, u8)> = VecDeque::new();

    let coldshelf_dir = mount_root.join("ColdShelf");
    if coldshelf_dir.is_dir() {
        queue.push_back((coldshelf_dir, 3));
    }

    if let Ok(entries) = fs::read_dir(mount_root) {
        let mut top_dirs: Vec<PathBuf> = entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if !p.is_dir() {
                    return None;
                }
                let name = e.file_name().to_string_lossy().into_owned();
                if name.eq_ignore_ascii_case("ColdShelf") || should_skip_probe_dir(&name) {
                    return None;
                }
                Some(p)
            })
            .collect();
        top_dirs.sort();
        for dir in top_dirs.into_iter().take(32) {
            queue.push_back((dir, 2));
        }
    }

    while let Some((dir, remaining_depth)) = queue.pop_front() {
        if visited >= MAX_DIRS_SCANNED {
            break;
        }
        visited += 1;

        if dir.join(VAULT_MANIFEST_FILENAME).is_file() {
            continue;
        }
        if dir.join("coldshelf.toml").is_file() {
            if let Ok(manifest) = inspect_volume(&dir) {
                if manifest.volume.index == 1 {
                    found.push((dir, manifest));
                }
            }
            continue;
        }

        if remaining_depth == 0 {
            continue;
        }

        if let Ok(entries) = fs::read_dir(&dir) {
            let mut children: Vec<PathBuf> = entries
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    if !p.is_dir() {
                        return None;
                    }
                    let name = e.file_name().to_string_lossy().into_owned();
                    if should_skip_probe_dir(&name) {
                        return None;
                    }
                    Some(p)
                })
                .collect();
            children.sort();
            for child in children.into_iter().take(32) {
                queue.push_back((child, remaining_depth - 1));
            }
        }
    }

    found
}

/// Enumerates and dynamically classifies all mounted volumes on the current OS (read-only).
pub fn list_classified_storage_volumes() -> Vec<ClassifiedStorageVolume> {
    #[cfg(target_os = "windows")]
    {
        windows::enumerate_volumes()
    }
    #[cfg(not(target_os = "windows"))]
    {
        linux::enumerate_volumes()
    }
}

/// Resolves which classified volume owns `target_path` by longest canonical mount prefix match.
pub fn find_owning_volume<'a>(
    target_path: &Path,
    volumes: &'a [ClassifiedStorageVolume],
) -> Option<&'a ClassifiedStorageVolume> {
    let target_norm = normalize_mount_cmp(&target_path.to_string_lossy());
    volumes
        .iter()
        .filter(|v| {
            let mount_norm = normalize_mount_cmp(&v.mount_path);
            !mount_norm.is_empty() && target_norm.starts_with(&mount_norm)
        })
        .max_by_key(|v| normalize_mount_cmp(&v.mount_path).len())
}

fn normalize_mount_cmp(s: &str) -> String {
    let replaced = s.replace('\\', "/");
    let lower = if cfg!(target_os = "windows") {
        replaced.to_ascii_lowercase()
    } else {
        replaced
    };
    lower.trim_end_matches('/').to_owned() + "/"
}

/// Enforces the Strict Removable Media Policy before writing loose cold-storage archives.
pub fn assert_eligible_archive_target(output_dir: &Path) -> Result<ClassifiedStorageVolume> {
    let volumes = list_classified_storage_volumes();
    let probe_path = if output_dir.exists() {
        output_dir.canonicalize().unwrap_or_else(|_| output_dir.to_path_buf())
    } else if let Some(parent) = output_dir.parent().filter(|p| p.exists()) {
        parent.canonicalize().unwrap_or_else(|_| parent.to_path_buf())
    } else {
        output_dir.to_path_buf()
    };

    let clean_probe = strip_win_verbatim(&probe_path);
    let owning = find_owning_volume(&clean_probe, &volumes).ok_or_else(|| {
        ColdShelfError::IneligibleStorageTarget(format!(
            "could not determine physical storage volume for '{}'",
            output_dir.display()
        ))
    })?;

    if owning.eligibility != StorageEligibility::EligibleRemovable {
        return Err(ColdShelfError::IneligibleStorageTarget(format!(
            "{} ({}): {}",
            owning.mount_path, owning.label, owning.eligibility_reason
        )));
    }

    Ok(owning.clone())
}

fn strip_win_verbatim(p: &Path) -> std::path::PathBuf {
    let s = p.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        std::path::PathBuf::from(stripped)
    } else {
        p.to_path_buf()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_classifies_usb_and_external_drives_as_eligible() {
        let (elig, _) = classify_volume_policy(
            StorageBusType::Usb,
            true,
            OsDriveType::Removable,
            PartitionClass::StandardData,
            8_000_000_000,
        );
        assert_eq!(elig, StorageEligibility::EligibleRemovable);

        // External USB HDD reported by Windows as Fixed + Usb bus
        let (elig_hdd, _) = classify_volume_policy(
            StorageBusType::Usb,
            false,
            OsDriveType::Fixed,
            PartitionClass::StandardData,
            128_000_000_000,
        );
        assert_eq!(elig_hdd, StorageEligibility::EligibleRemovable);

        // MicroSD / SD reader
        let (elig_sd, _) = classify_volume_policy(
            StorageBusType::Sd,
            true,
            OsDriveType::Removable,
            PartitionClass::StandardData,
            64_000_000_000,
        );
        assert_eq!(elig_sd, StorageEligibility::EligibleRemovable);
    }

    #[test]
    fn policy_blocks_internal_fixed_and_filters_efi_or_tiny_partitions() {
        for bus in [
            StorageBusType::Nvme,
            StorageBusType::Sata,
            StorageBusType::Scsi,
            StorageBusType::Ata,
            StorageBusType::Raid,
        ] {
            let (elig, _) = classify_volume_policy(
                bus,
                false,
                OsDriveType::Fixed,
                PartitionClass::StandardData,
                500_000_000_000,
            );
            assert_eq!(elig, StorageEligibility::BlockedInternalFixed);
        }

        // Ventoy EFI helper partition on a USB stick (32 MiB + EFI partition type)
        let (efi_elig, _) = classify_volume_policy(
            StorageBusType::Usb,
            true,
            OsDriveType::Removable,
            PartitionClass::EfiSystemPartition,
            33_554_432,
        );
        assert_eq!(efi_elig, StorageEligibility::FilteredSystemBootOrSmall);

        // Tiny utility partition even if StandardData
        let (tiny_elig, _) = classify_volume_policy(
            StorageBusType::Usb,
            true,
            OsDriveType::Removable,
            PartitionClass::StandardData,
            64 * 1024 * 1024,
        );
        assert_eq!(tiny_elig, StorageEligibility::FilteredSystemBootOrSmall);

        // Optical CD-ROM
        let (cd_elig, _) = classify_volume_policy(
            StorageBusType::Sata,
            true,
            OsDriveType::CdRom,
            PartitionClass::Unknown,
            4_700_000_000,
        );
        assert_eq!(cd_elig, StorageEligibility::BlockedOpticalReadOnly);

        // Virtual / VHD
        let (virt_elig, _) = classify_volume_policy(
            StorageBusType::FileBackedVirtual,
            false,
            OsDriveType::Fixed,
            PartitionClass::StandardData,
            10_000_000_000,
        );
        assert_eq!(virt_elig, StorageEligibility::BlockedNetworkOrVirtual);
    }

    #[test]
    fn probes_coldshelf_manifests_in_root_subdirs_and_vaults() {
        use crate::archive::{pack_archive, ArchiveJobOptions};
        use crate::model::{GameEntry, MediaPreset, Platform, StoreKind};
        use crate::vault::{
            write_vault_manifest_atomic, VaultManifest, VAULT_SPEC_VERSION,
        };
        use chrono::Utc;
        use tempfile::tempdir;

        let tmp = tempdir().unwrap();
        let src = tmp.path().join("SourceGame");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("bin.dat"), b"hello-coldshelf").unwrap();

        let game = GameEntry {
            title: "Probe Sample".to_owned(),
            store: StoreKind::Manual,
            store_app_id: "probe-1".to_owned(),
            build_version: "1.0".to_owned(),
            install_path: src.clone(),
            install_dir_name: "SourceGame".to_owned(),
            executable_rel_path: None,
            size_bytes: 15,
            platform: Platform::current(),
        };

        // 1. Double-nested ColdShelf/<slug>/<slug>/coldshelf.toml
        let mount_nested = tmp.path().join("usb_nested");
        let double_out = mount_nested.join("ColdShelf").join("probe-sample").join("probe-sample");
        fs::create_dir_all(&double_out).unwrap();
        pack_archive(
            &game,
            &ArchiveJobOptions {
                source_dir: src.clone(),
                output_dir: double_out.clone(),
                media_preset: MediaPreset::SingleDrive,
                custom_volume_bytes: None,
                max_chunk_bytes: None,
                compression_level: 1,
                emit_iso: false,
                parity_redundancy_pct: None,
                extra_files: Vec::new(),
                extra_notes: Default::default(),
            },
            None,
            None,
        )
        .unwrap();

        let found_nested = probe_coldshelf_manifest(&mount_nested).expect("nested archive");
        assert_eq!(found_nested.game_title, "Probe Sample");
        assert_eq!(found_nested.archive_path.as_deref(), Some(double_out.as_path()));

        // 2. Single-nested ColdShelf/<slug>/coldshelf.toml
        let mount_single = tmp.path().join("usb_single");
        let coldshelf_root = mount_single.join("ColdShelf");
        fs::create_dir_all(&coldshelf_root).unwrap();
        pack_archive(
            &game,
            &ArchiveJobOptions {
                source_dir: src,
                output_dir: coldshelf_root.clone(),
                media_preset: MediaPreset::SingleDrive,
                custom_volume_bytes: None,
                max_chunk_bytes: None,
                compression_level: 1,
                emit_iso: false,
                parity_redundancy_pct: None,
                extra_files: Vec::new(),
                extra_notes: Default::default(),
            },
            None,
            None,
        )
        .unwrap();

        let found_single = probe_coldshelf_manifest(&mount_single).expect("single archive");
        assert_eq!(
            found_single.archive_path.as_deref(),
            Some(coldshelf_root.join("probe-sample").as_path())
        );

        // 3. Vault under ColdShelfVaults/<vault>/coldshelf-vault.toml
        let mount_vault = tmp.path().join("usb_vault");
        let vault_dir = mount_vault.join("ColdShelfVaults").join("weekend-vault");
        fs::create_dir_all(&vault_dir).unwrap();
        let vm = VaultManifest {
            spec_version: VAULT_SPEC_VERSION.to_owned(),
            vault_id: "v-1".to_owned(),
            vault_label: "Weekend Vault".to_owned(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            created_by: "coldshelf-test".to_owned(),
            games: Vec::new(),
        };
        write_vault_manifest_atomic(&vault_dir, &vm).unwrap();

        let found_vault = probe_coldshelf_vault(&mount_vault).expect("vault under ColdShelfVaults");
        assert_eq!(found_vault.vault_id, "v-1");
        assert_eq!(found_vault.vault_label, "Weekend Vault");
    }
}
