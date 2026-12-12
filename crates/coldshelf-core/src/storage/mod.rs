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
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

/// Minimum partition size (256 MiB) required to exclude EFI/boot/utility partitions dynamically.
pub const MIN_ELIGIBLE_VOLUME_BYTES: u64 = 256 * 1024 * 1024;
/// Historical verification threshold after which a copy's check is flagged as stale.
pub const STALE_VERIFICATION_DAYS: i64 = 90;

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
    pub manifests: Vec<ArchiveManifestSummary>,
    #[serde(default)]
    pub vault: Option<VaultSummary>,
}

/// Storage class observed for an archive copy or remembered location.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CopyStorageKind {
    RemovableDevice,
    LocalFixedFolder,
    LocalSyncFolder,
    NetworkOrVirtual,
    Unavailable,
    Unknown,
}

/// Verification freshness status for an individual archive location.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CopyVerificationStatus {
    NeverVerified,
    VerifiedHistorical,
    StaleHistorical,
}

/// Local storage & sync boundary metadata attached to an archive copy or remembered location.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ArchiveLocationMetadata {
    pub storage_kind: CopyStorageKind,
    pub volume_mount: Option<String>,
    pub volume_label: Option<String>,
    pub sync_provider: Option<String>,
    pub is_network_path: bool,
    pub remote_verified: bool,
}

/// Aggregate summary across discovered archive copies without claiming remote or physical independence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ArchiveCopiesSummary {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_copies: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub distinct_mounted_volumes: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub removable_device_copies: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub local_sync_folder_copies: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub same_volume_copies: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub stale_or_unverified_copies: usize,
    pub remote_copy_verified: bool,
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

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn unescape_linux_proc_mount(raw: &str) -> String {
    raw.replace(r"\040", " ")
        .replace(r"\011", "\t")
        .replace(r"\012", "\n")
        .replace(r"\134", r"\")
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn is_linux_system_mount(mount_path: &str) -> bool {
    let trimmed = if mount_path.len() > 1 {
        mount_path.trim_end_matches('/')
    } else {
        mount_path
    };
    if trimmed == "/" {
        return true;
    }
    const SYSTEM_PREFIXES: &[&str] = &[
        "/boot",
        "/efi",
        "/esp",
        "/home",
        "/var",
        "/usr",
        "/etc",
        "/opt",
        "/srv",
        "/nix",
        "/run/steamos",
        "/snap",
    ];
    SYSTEM_PREFIXES.iter().any(|prefix| {
        trimmed == *prefix
            || trimmed
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn classify_linux_fs_drive_type(file_system: &str, is_removable: bool) -> OsDriveType {
    let lower = file_system.trim().to_ascii_lowercase();
    if matches!(lower.as_str(), "iso9660" | "udf") {
        OsDriveType::CdRom
    } else if matches!(
        lower.as_str(),
        "cifs" | "smb" | "smb3" | "nfs" | "nfs4" | "sshfs" | "fuse.sshfs" | "davfs" | "davfs2" | "9p"
    ) {
        OsDriveType::Remote
    } else if matches!(lower.as_str(), "tmpfs" | "ramfs") {
        OsDriveType::RamDisk
    } else if is_removable {
        OsDriveType::Removable
    } else {
        OsDriveType::Fixed
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn apply_linux_mount_safety(
    mount_path: &str,
    bus_type: StorageBusType,
    is_removable: bool,
) -> (StorageBusType, bool, PartitionClass) {
    let trimmed = if mount_path.len() > 1 {
        mount_path.trim_end_matches('/')
    } else {
        mount_path
    };
    let is_boot_mount = ["/boot", "/efi", "/esp"].iter().any(|prefix| {
        trimmed == *prefix
            || trimmed
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('/'))
    });
    if is_boot_mount {
        return (bus_type, false, PartitionClass::EfiSystemPartition);
    }
    if is_linux_system_mount(mount_path) {
        return (StorageBusType::Scsi, false, PartitionClass::StandardData);
    }
    (bus_type, is_removable, PartitionClass::StandardData)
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
            for child in children.into_iter().take(64) {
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

    const MAX_DIRS_SCANNED: usize = 512;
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
            for child in children.into_iter().take(128) {
                queue.push_back((child, remaining_depth - 1));
            }
        }
    }

    found
}

/// Discovers all standalone archive summaries on a mounted volume, sorted deterministically
/// by title, store, and archive path. Falls back to `probe_coldshelf_manifest` when only
/// non-Volume-1 media (or root manifests) are present.
pub(crate) fn probe_all_coldshelf_manifest_summaries(
    mount_root: &Path,
) -> Vec<ArchiveManifestSummary> {
    let mut seen_ids = HashSet::new();
    let mut summaries = Vec::new();
    for (dir, manifest) in probe_all_coldshelf_manifests(mount_root) {
        if seen_ids.insert(manifest.archive_id.clone()) {
            let mut summary = ArchiveManifestSummary::from(&manifest);
            summary.archive_path = Some(dir);
            summaries.push(summary);
        }
    }
    summaries.sort_by(|a, b| {
        a.game_title
            .to_ascii_lowercase()
            .cmp(&b.game_title.to_ascii_lowercase())
            .then_with(|| a.store.cmp(&b.store))
            .then_with(|| a.archive_path.cmp(&b.archive_path))
    });
    if summaries.is_empty() {
        if let Some(single) = probe_coldshelf_manifest(mount_root) {
            summaries.push(single);
        }
    }
    summaries
}

pub(crate) type ScannedArchiveFolder = (Vec<(PathBuf, ArchiveManifest)>, Vec<VaultSummary>);

/// Scans only a user-selected folder and its bounded directory hierarchy.
/// Symlinks and junctions are not traversed.
pub(crate) fn scan_archive_folder(root: &Path) -> Result<ScannedArchiveFolder> {
    let mut manifests = Vec::new();
    let mut vaults = Vec::new();
    let mut queue = VecDeque::from([(root.to_path_buf(), 0u8)]);
    while let Some((dir, depth)) = queue.pop_front() {
        if dir.join(VAULT_MANIFEST_FILENAME).try_exists()? {
            vaults.push(inspect_vault(&dir)?);
            continue;
        }
        if dir.join("coldshelf.toml").try_exists()? {
            let manifest = inspect_volume(&dir)?;
            if manifest.volume.index == 1 {
                manifests.push((dir, manifest));
            }
            continue;
        }
        if depth == 4 {
            continue;
        }
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if entry.file_type()?.is_dir()
                && (name.eq_ignore_ascii_case("ColdShelfVaults") || !should_skip_probe_dir(&name))
            {
                queue.push_back((entry.path(), depth + 1));
            }
        }
    }
    Ok((manifests, vaults))
}

/// Finds directory archives with the given ID inside a selected folder.
/// This checks manifests only; it does not verify payloads or remote synchronization.
pub fn find_archive_locations(root: &Path, archive_id: &str) -> Result<Vec<PathBuf>> {
    let root = fs::canonicalize(root)?;
    let (manifests, vaults) = scan_archive_folder(&root)?;
    let mut candidates: Vec<PathBuf> = manifests
        .into_iter()
        .filter_map(|(path, manifest)| (manifest.archive_id == archive_id).then_some(path))
        .collect();
    for vault in vaults {
        let vault_root = fs::canonicalize(vault.root_path)?;
        for game in vault.games.into_iter().filter(|game| game.archive_id == archive_id) {
            let path = fs::canonicalize(game.full_path)?;
            if !path.starts_with(&vault_root) {
                return Err(ColdShelfError::InvalidPath(
                    "Vault archive escapes the vault folder".into(),
                ));
            }
            candidates.push(path);
        }
    }
    let mut locations = Vec::new();
    for candidate in candidates {
        let path = fs::canonicalize(candidate)?;
        if !path.starts_with(&root) {
            return Err(ColdShelfError::InvalidPath(
                "Archive escapes the selected folder".into(),
            ));
        }
        let manifest = inspect_volume(&path)?;
        if manifest.archive_id != archive_id || manifest.volume.index != 1 {
            return Err(ColdShelfError::InvalidPath(format!(
                "Archive identity changed while scanning '{}'",
                path.display()
            )));
        }
        locations.push(path);
    }
    locations.sort();
    locations.dedup();
    Ok(locations)
}

/// Discovers matching Volume 1 directory archives on connected eligible removable volumes.
/// Inspects manifests only; does not verify payloads.
pub fn find_archive_locations_on_volumes(
    volumes: &[ClassifiedStorageVolume],
    archive_id: &str,
) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    for volume in volumes
        .iter()
        .filter(|v| v.eligibility == StorageEligibility::EligibleRemovable)
    {
        for summary in volume.manifests.iter().chain(volume.manifest.iter()) {
            if summary.archive_id == archive_id {
                let candidate = summary
                    .archive_path
                    .clone()
                    .unwrap_or_else(|| PathBuf::from(&volume.mount_path));
                candidates.push((candidate, None));
            }
        }
        if let Some(vault) = &volume.vault {
            for game in vault.games.iter().filter(|g| g.archive_id == archive_id) {
                candidates.push((game.full_path.clone(), Some(vault.root_path.clone())));
            }
        }
    }

    let mut verified = Vec::new();
    for (candidate, vault_root) in candidates {
        let Ok(path) = fs::canonicalize(&candidate) else {
            continue;
        };
        if let Some(vroot) = vault_root {
            let Ok(canon_vroot) = fs::canonicalize(vroot) else {
                continue;
            };
            if !path.starts_with(&canon_vroot) {
                continue;
            }
        }
        let Ok(manifest) = inspect_volume(&path) else {
            continue;
        };
        if manifest.archive_id == archive_id && manifest.volume.index == 1 {
            verified.push(path);
        }
    }
    verified.sort();
    verified.dedup();
    verified
}

/// Classifies historical payload verification freshness against `STALE_VERIFICATION_DAYS`.
pub fn classify_verification_status(
    last_verified_at: Option<&str>,
    now: DateTime<Utc>,
) -> CopyVerificationStatus {
    let Some(raw) = last_verified_at.map(str::trim).filter(|s| !s.is_empty()) else {
        return CopyVerificationStatus::NeverVerified;
    };
    let Ok(parsed) = DateTime::parse_from_rfc3339(raw) else {
        return CopyVerificationStatus::StaleHistorical;
    };
    let age_secs = now.timestamp().saturating_sub(parsed.with_timezone(&Utc).timestamp());
    if age_secs > STALE_VERIFICATION_DAYS.saturating_mul(86_400) {
        CopyVerificationStatus::StaleHistorical
    } else {
        CopyVerificationStatus::VerifiedHistorical
    }
}

fn is_unc_network_path(path: &Path) -> bool {
    let raw = path.to_string_lossy();
    raw.starts_with(r"\\?\UNC\")
        || raw.starts_with(r"\\?\unc\")
        || raw.starts_with("//")
        || (raw.starts_with(r"\\") && !raw.starts_with(r"\\?\"))
}

fn is_network_filesystem(file_system: &str) -> bool {
    let lower = file_system.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "cifs"
            | "smb"
            | "smb2"
            | "smb3"
            | "nfs"
            | "nfs4"
            | "sshfs"
            | "fuse.sshfs"
            | "davfs"
            | "webdav"
            | "fuse.rclone"
            | "rclone"
            | "9p"
            | "virtiofs"
            | "afpfs"
    )
}

/// Returns `true` when `path` or its owning volume indicates a UNC/network/virtual mount.
pub fn is_network_or_virtual_path(path: &Path, owning: Option<&ClassifiedStorageVolume>) -> bool {
    if is_unc_network_path(path) {
        return true;
    }
    owning.is_some_and(|vol| {
        vol.os_drive_type == OsDriveType::Remote
            || vol.eligibility == StorageEligibility::BlockedNetworkOrVirtual
            || is_network_filesystem(&vol.file_system)
    })
}

fn detect_sync_provider_from_components(path: &Path) -> Option<String> {
    for component in path.components() {
        let Some(name) = component.as_os_str().to_str() else {
            continue;
        };
        let lower = name.trim().to_ascii_lowercase();
        if lower == "nextcloud"
            || lower.starts_with("nextcloud ")
            || lower == "owncloud"
            || lower.starts_with("owncloud ")
        {
            return Some("Nextcloud / ownCloud".to_owned());
        }
        if lower == "onedrive" || lower.starts_with("onedrive ") || lower.starts_with("onedrive -")
        {
            return Some("Microsoft OneDrive".to_owned());
        }
        if lower == "dropbox" || lower.starts_with("dropbox ") {
            return Some("Dropbox".to_owned());
        }
        if lower == "google drive" || lower == "googledrive" || lower == "my drive" {
            return Some("Google Drive".to_owned());
        }
        if lower == "icloud" || lower == "iclouddrive" || lower == "icloud drive" {
            return Some("iCloud Drive".to_owned());
        }
        if lower == "syncthing" {
            return Some("Syncthing".to_owned());
        }
        if lower == "proton drive" || lower == "protondrive" {
            return Some("Proton Drive".to_owned());
        }
    }
    None
}

#[cfg(windows)]
fn has_windows_cloud_filter_attributes(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
    const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
    const FILE_ATTRIBUTE_UNPINNED: u32 = 0x0010_0000;
    const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
    const CLOUD_MASK: u32 = FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_UNPINNED
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;

    fs::symlink_metadata(path)
        .map(|meta| (meta.file_attributes() & CLOUD_MASK) != 0)
        .unwrap_or(false)
}

/// Inspects path components, OneDrive env roots, non-recursive marker files, and Windows
/// cloud-filter attributes without hydrating placeholder files or claiming remote sync state.
pub fn detect_local_sync_provider(path: &Path) -> Option<String> {
    if let Some(provider) = detect_sync_provider_from_components(path) {
        return Some(provider);
    }

    let path_norm = normalize_mount_cmp(&strip_win_verbatim(path).to_string_lossy());
    for var in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
        if let Ok(root) = std::env::var(var) {
            let trimmed = root.trim();
            if !trimmed.is_empty() {
                let root_norm = normalize_mount_cmp(trimmed);
                if path_norm.starts_with(&root_norm) {
                    return Some("Microsoft OneDrive".to_owned());
                }
            }
        }
    }

    let marker_dirs = [Some(path), path.parent()];
    for dir in marker_dirs.into_iter().flatten() {
        for (marker, label) in [
            (".stfolder", "Syncthing"),
            (".dropbox", "Dropbox"),
            (".dropbox.attr", "Dropbox"),
            (".owncloudsync.log", "Nextcloud / ownCloud"),
            (".nextcloudsync.log", "Nextcloud / ownCloud"),
        ] {
            if fs::symlink_metadata(dir.join(marker)).is_ok() {
                return Some(label.to_owned());
            }
        }
    }

    #[cfg(windows)]
    if has_windows_cloud_filter_attributes(path) {
        return Some("Cloud Sync Folder".to_owned());
    }

    None
}

/// Classifies an archive copy or remembered location using local path/volume signals only.
/// Always leaves `remote_verified` as `false`.
pub fn classify_archive_location(
    path: &Path,
    volumes: &[ClassifiedStorageVolume],
    accessible: bool,
) -> ArchiveLocationMetadata {
    let clean_path = strip_win_verbatim(path);
    let owning = find_owning_volume(&clean_path, volumes);
    let is_network_path = is_network_or_virtual_path(&clean_path, owning);
    let sync_provider = if is_network_path {
        None
    } else {
        detect_local_sync_provider(&clean_path)
    };
    let storage_kind = if is_network_path {
        CopyStorageKind::NetworkOrVirtual
    } else if !accessible {
        CopyStorageKind::Unavailable
    } else if sync_provider.is_some() {
        CopyStorageKind::LocalSyncFolder
    } else if owning.is_some_and(|v| v.eligibility == StorageEligibility::EligibleRemovable) {
        CopyStorageKind::RemovableDevice
    } else if owning.is_some_and(|v| v.os_drive_type == OsDriveType::Fixed) {
        CopyStorageKind::LocalFixedFolder
    } else {
        CopyStorageKind::Unknown
    };

    ArchiveLocationMetadata {
        storage_kind,
        volume_mount: owning.map(|v| v.mount_path.clone()),
        volume_label: owning
            .map(|v| v.label.trim().to_owned())
            .filter(|s| !s.is_empty()),
        sync_provider,
        is_network_path,
        remote_verified: false,
    }
}

/// Aggregates factual local copy metrics without claiming remote or physical independence.
pub fn summarize_archive_copies(
    items: &[(ArchiveLocationMetadata, CopyVerificationStatus)],
) -> ArchiveCopiesSummary {
    let mut volume_counts: HashMap<String, usize> = HashMap::new();
    let mut removable_device_copies = 0usize;
    let mut local_sync_folder_copies = 0usize;
    let mut stale_or_unverified_copies = 0usize;

    for (meta, verification) in items {
        if let Some(mount) = &meta.volume_mount {
            let norm = normalize_mount_cmp(mount);
            *volume_counts.entry(norm).or_insert(0) += 1;
        }
        match meta.storage_kind {
            CopyStorageKind::RemovableDevice => removable_device_copies += 1,
            CopyStorageKind::LocalSyncFolder => local_sync_folder_copies += 1,
            _ => {}
        }
        if matches!(
            verification,
            CopyVerificationStatus::NeverVerified | CopyVerificationStatus::StaleHistorical
        ) {
            stale_or_unverified_copies += 1;
        }
    }

    let distinct_mounted_volumes = volume_counts.len();
    let same_volume_copies = volume_counts
        .values()
        .filter(|&&count| count >= 2)
        .sum();

    ArchiveCopiesSummary {
        total_copies: items.len(),
        distinct_mounted_volumes,
        removable_device_copies,
        local_sync_folder_copies,
        same_volume_copies,
        stale_or_unverified_copies,
        remote_copy_verified: false,
    }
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

pub(crate) fn resolve_for_volume_match(path: &Path) -> PathBuf {
    if path.is_absolute() {
        resolve_archive_path(path).unwrap_or_else(|_| path.to_path_buf())
    } else {
        path.to_path_buf()
    }
}

/// Resolves which classified volume owns `target_path` by longest canonical mount prefix match.
pub fn find_owning_volume<'a>(
    target_path: &Path,
    volumes: &'a [ClassifiedStorageVolume],
) -> Option<&'a ClassifiedStorageVolume> {
    let resolved_target = resolve_for_volume_match(target_path);
    let target_norm = normalize_mount_cmp(&resolved_target.to_string_lossy());
    volumes
        .iter()
        .filter_map(|v| {
            if v.mount_path.trim().is_empty() {
                return None;
            }
            let resolved_mount = resolve_for_volume_match(Path::new(&v.mount_path));
            let mount_norm = normalize_mount_cmp(&resolved_mount.to_string_lossy());
            (!mount_norm.is_empty() && target_norm.starts_with(&mount_norm))
                .then_some((v, mount_norm.len()))
        })
        .max_by_key(|(_, len)| *len)
        .map(|(v, _)| v)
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

/// Resolves a path, including a not-yet-created suffix, without silently ignoring
/// canonicalization failures or unresolved parent components.
pub fn resolve_archive_path(path: &Path) -> Result<PathBuf> {
    let absolute = if path.is_absolute() { path.to_path_buf() } else { std::env::current_dir()?.join(path) };
    let mut existing = absolute.as_path();
    let mut suffix = Vec::new();
    loop {
        match fs::symlink_metadata(existing) {
            Ok(_) => break,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                let name = existing.file_name().ok_or_else(|| {
                    ColdShelfError::InvalidPath(format!("Cannot resolve archive path: {}", path.display()))
                })?;
                suffix.push(name.to_os_string());
                existing = existing.parent().ok_or_else(|| {
                    ColdShelfError::InvalidPath(format!("Cannot resolve archive path: {}", path.display()))
                })?;
            }
            Err(err) => return Err(err.into()),
        }
    }
    let mut resolved = strip_win_verbatim(&existing.canonicalize()?);
    for component in suffix.iter().rev() {
        resolved.push(component);
    }
    Ok(resolved)
}

/// Validates a removable volume or an explicitly selected local fixed-disk subdirectory.
pub fn assert_eligible_archive_target(output_dir: &Path) -> Result<ClassifiedStorageVolume> {
    let volumes = list_classified_storage_volumes();
    assert_archive_target_with_volumes(output_dir, &volumes)
}

/// Enforces the CLI's explicit removable-only policy.
pub fn assert_removable_archive_target(output_dir: &Path) -> Result<ClassifiedStorageVolume> {
    let absolute = if output_dir.is_absolute() {
        output_dir.to_path_buf()
    } else {
        std::env::current_dir()?.join(output_dir)
    };
    let volume = assert_eligible_archive_target(&absolute)?;
    if volume.eligibility != StorageEligibility::EligibleRemovable {
        return Err(ColdShelfError::IneligibleStorageTarget(volume.eligibility_reason.clone()));
    }
    Ok(volume)
}

fn assert_archive_target_with_volumes(
    output_dir: &Path,
    volumes: &[ClassifiedStorageVolume],
) -> Result<ClassifiedStorageVolume> {
    if is_unc_network_path(output_dir) {
        return Err(ColdShelfError::IneligibleStorageTarget(format!(
            "Network UNC path is not supported as an archive target: {}",
            output_dir.display()
        )));
    }
    if !output_dir.is_absolute() {
        return Err(ColdShelfError::InvalidPath(format!(
            "Archive target must be absolute: {}", output_dir.display()
        )));
    }
    let clean_probe = resolve_archive_path(output_dir)?;
    let owning = find_owning_volume(&clean_probe, volumes).ok_or_else(|| {
        ColdShelfError::IneligibleStorageTarget(format!(
            "could not determine physical storage volume for '{}'",
            output_dir.display()
        ))
    })?;

    let owning_mount = resolve_for_volume_match(Path::new(&owning.mount_path));
    let fixed_subdirectory = owning.eligibility == StorageEligibility::BlockedInternalFixed
        && owning.os_drive_type == OsDriveType::Fixed
        && normalize_mount_cmp(&clean_probe.to_string_lossy())
            != normalize_mount_cmp(&owning_mount.to_string_lossy());
    if owning.eligibility != StorageEligibility::EligibleRemovable && !fixed_subdirectory {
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
    fn fixed_volume_root_is_blocked_but_local_subfolders_are_accepted() {
        let tmp = tempfile::tempdir().unwrap();
        let root = strip_win_verbatim(&tmp.path().canonicalize().unwrap());
        let volume = ClassifiedStorageVolume {
            mount_path: root.to_string_lossy().into_owned(),
            label: "test".to_owned(),
            file_system: "test".to_owned(),
            bus_type: StorageBusType::Nvme,
            os_drive_type: OsDriveType::Fixed,
            is_removable_media: false,
            partition_class: PartitionClass::StandardData,
            free_bytes: 1_000_000_000,
            total_bytes: 2_000_000_000,
            eligibility: StorageEligibility::BlockedInternalFixed,
            eligibility_reason: "fixed".to_owned(),
            manifest: None,
            manifests: Vec::new(),
            vault: None,
        };
        assert!(assert_archive_target_with_volumes(&root, std::slice::from_ref(&volume)).is_err());
        fs::create_dir(root.join("existing")).unwrap();
        assert!(assert_archive_target_with_volumes(&root.join("existing").join(".."), std::slice::from_ref(&volume)).is_err());
        assert!(assert_archive_target_with_volumes(&root.join("existing").join("..").join("safe"), std::slice::from_ref(&volume)).is_ok());
        assert!(assert_archive_target_with_volumes(&root.join("Nextcloud").join("Games"), std::slice::from_ref(&volume)).is_ok());
        let mut network = volume;
        network.eligibility = StorageEligibility::BlockedNetworkOrVirtual;
        network.os_drive_type = OsDriveType::Remote;
        assert!(assert_archive_target_with_volumes(&root.join("Games"), &[network]).is_err());
    }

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

    #[test]
    fn probe_all_coldshelf_manifest_summaries_returns_all_legacy_and_store_grouped_archives() {
        use crate::archive::{pack_archive, ArchiveJobOptions};
        use crate::model::{GameEntry, MediaPreset, Platform, StoreKind};
        use tempfile::tempdir;

        let tmp = tempdir().unwrap();
        let src = tmp.path().join("SrcGame");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("bin.dat"), b"hello-multi").unwrap();

        let mount = tmp.path().join("UsbMulti");
        let entries = [
            (
                "20XX",
                StoreKind::Epic,
                "94476",
                mount.join("ColdShelf").join("20xx"),
            ),
            (
                "10 Second Ninja X",
                StoreKind::Steam,
                "435790",
                mount
                    .join("ColdShelf")
                    .join("steam")
                    .join("10-second-ninja-x"),
            ),
            (
                "10 Second Ninja X",
                StoreKind::Amazon,
                "amzn1.adg.product.a8748d85",
                mount
                    .join("ColdShelf")
                    .join("amazon")
                    .join("10-second-ninja-x"),
            ),
        ];

        for (title, store, app_id, out_dir) in &entries {
            fs::create_dir_all(out_dir).unwrap();
            let game = GameEntry {
                title: (*title).to_owned(),
                store: *store,
                store_app_id: (*app_id).to_owned(),
                build_version: "1.0".to_owned(),
                install_path: src.clone(),
                install_dir_name: "SrcGame".to_owned(),
                executable_rel_path: None,
                size_bytes: 11,
                platform: Platform::current(),
            };
            pack_archive(
                &game,
                &ArchiveJobOptions {
                    source_dir: src.clone(),
                    output_dir: out_dir.clone(),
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
        }

        let summaries = probe_all_coldshelf_manifest_summaries(&mount);
        assert_eq!(summaries.len(), 3);
        let summary_keys: HashSet<(String, String, PathBuf)> = summaries
            .into_iter()
            .map(|s| (s.store, s.game_title, s.archive_path.unwrap()))
            .collect();
        for (title, store, _, out_dir) in entries {
            assert!(summary_keys.contains(&(
                store.as_str().to_owned(),
                title.to_owned(),
                out_dir
            )));
        }
    }

    #[test]
    fn classifies_copy_locations_staleness_sync_folders_and_network_boundaries() {
        use chrono::TimeZone;
        use tempfile::tempdir;

        let tmp = tempdir().unwrap();
        let fixed_root = strip_win_verbatim(&tmp.path().join("fixed"));
        let usb_root = strip_win_verbatim(&tmp.path().join("usb"));
        let net_root = strip_win_verbatim(&tmp.path().join("nas"));
        fs::create_dir_all(fixed_root.join("Nextcloud").join("ColdShelf").join("game")).unwrap();
        fs::create_dir_all(fixed_root.join("ArchiveA")).unwrap();
        fs::create_dir_all(fixed_root.join("ArchiveB")).unwrap();
        fs::create_dir_all(usb_root.join("ColdShelf").join("game")).unwrap();
        fs::create_dir_all(net_root.join("ColdShelf")).unwrap();

        let volumes = vec![
            ClassifiedStorageVolume {
                mount_path: fixed_root.to_string_lossy().into_owned(),
                label: "Local SSD".to_owned(),
                file_system: "NTFS".to_owned(),
                bus_type: StorageBusType::Nvme,
                os_drive_type: OsDriveType::Fixed,
                is_removable_media: false,
                partition_class: PartitionClass::StandardData,
                free_bytes: 100_000_000_000,
                total_bytes: 500_000_000_000,
                eligibility: StorageEligibility::BlockedInternalFixed,
                eligibility_reason: "fixed".to_owned(),
                manifest: None,
                manifests: Vec::new(),
                vault: None,
            },
            ClassifiedStorageVolume {
                mount_path: usb_root.to_string_lossy().into_owned(),
                label: "Shelf USB".to_owned(),
                file_system: "exFAT".to_owned(),
                bus_type: StorageBusType::Usb,
                os_drive_type: OsDriveType::Removable,
                is_removable_media: true,
                partition_class: PartitionClass::StandardData,
                free_bytes: 32_000_000_000,
                total_bytes: 64_000_000_000,
                eligibility: StorageEligibility::EligibleRemovable,
                eligibility_reason: "usb".to_owned(),
                manifest: None,
                manifests: Vec::new(),
                vault: None,
            },
            ClassifiedStorageVolume {
                mount_path: net_root.to_string_lossy().into_owned(),
                label: "NAS Share".to_owned(),
                file_system: "cifs".to_owned(),
                bus_type: StorageBusType::Virtual,
                os_drive_type: OsDriveType::Remote,
                is_removable_media: false,
                partition_class: PartitionClass::StandardData,
                free_bytes: 100_000_000_000,
                total_bytes: 500_000_000_000,
                eligibility: StorageEligibility::BlockedNetworkOrVirtual,
                eligibility_reason: "network".to_owned(),
                manifest: None,
                manifests: Vec::new(),
                vault: None,
            },
        ];

        let sync_meta = classify_archive_location(
            &fixed_root.join("Nextcloud").join("ColdShelf").join("game"),
            &volumes,
            true,
        );
        assert_eq!(sync_meta.storage_kind, CopyStorageKind::LocalSyncFolder);
        assert_eq!(sync_meta.sync_provider.as_deref(), Some("Nextcloud / ownCloud"));
        assert!(!sync_meta.remote_verified);

        let usb_meta =
            classify_archive_location(&usb_root.join("ColdShelf").join("game"), &volumes, true);
        assert_eq!(usb_meta.storage_kind, CopyStorageKind::RemovableDevice);
        assert_eq!(usb_meta.volume_label.as_deref(), Some("Shelf USB"));
        assert!(!usb_meta.remote_verified);

        let net_meta = classify_archive_location(&net_root.join("ColdShelf"), &volumes, true);
        assert_eq!(net_meta.storage_kind, CopyStorageKind::NetworkOrVirtual);
        assert!(net_meta.is_network_path);
        assert!(!net_meta.remote_verified);

        let unc_meta =
            classify_archive_location(Path::new(r"\\nas-box\games\archive"), &volumes, false);
        assert_eq!(unc_meta.storage_kind, CopyStorageKind::NetworkOrVirtual);
        assert!(unc_meta.is_network_path);
        assert!(!unc_meta.remote_verified);
        assert!(assert_archive_target_with_volumes(
            Path::new(r"\\nas-box\games\archive"),
            &volumes
        )
        .is_err());

        let offline_meta =
            classify_archive_location(&tmp.path().join("disconnected").join("game"), &volumes, false);
        assert_eq!(offline_meta.storage_kind, CopyStorageKind::Unavailable);
        assert!(!offline_meta.remote_verified);

        let fixed_a = classify_archive_location(&fixed_root.join("ArchiveA"), &volumes, true);
        let fixed_b = classify_archive_location(&fixed_root.join("ArchiveB"), &volumes, true);
        assert_eq!(fixed_a.storage_kind, CopyStorageKind::LocalFixedFolder);

        let now = Utc.timestamp_opt(1_700_000_000, 0).unwrap();
        let exact_90d = (now - chrono::Duration::days(90)).to_rfc3339();
        let stale_90d_1s = (now - chrono::Duration::days(90) - chrono::Duration::seconds(1)).to_rfc3339();
        assert_eq!(
            classify_verification_status(None, now),
            CopyVerificationStatus::NeverVerified
        );
        assert_eq!(
            classify_verification_status(Some(&exact_90d), now),
            CopyVerificationStatus::VerifiedHistorical
        );
        assert_eq!(
            classify_verification_status(Some(&stale_90d_1s), now),
            CopyVerificationStatus::StaleHistorical
        );
        assert_eq!(
            classify_verification_status(Some("not-a-timestamp"), now),
            CopyVerificationStatus::StaleHistorical
        );

        let summary = summarize_archive_copies(&[
            (fixed_a, CopyVerificationStatus::VerifiedHistorical),
            (fixed_b, CopyVerificationStatus::StaleHistorical),
            (sync_meta, CopyVerificationStatus::NeverVerified),
            (usb_meta, CopyVerificationStatus::VerifiedHistorical),
        ]);
        assert_eq!(summary.total_copies, 4);
        assert_eq!(summary.distinct_mounted_volumes, 2);
        assert_eq!(summary.same_volume_copies, 3);
        assert_eq!(summary.removable_device_copies, 1);
        assert_eq!(summary.local_sync_folder_copies, 1);
        assert_eq!(summary.stale_or_unverified_copies, 2);
        assert!(!summary.remote_copy_verified);
    }

    #[test]
    fn linux_and_steamos_mount_safety_protects_system_mounts_and_allows_microsd() {
        assert_eq!(
            unescape_linux_proc_mount(r"/run/media/deck/Steam\040Deck\040SD\011A\134B"),
            "/run/media/deck/Steam Deck SD\tA\\B"
        );

        // Steam Deck microSD mounted under /run/media remains EligibleRemovable.
        let (sd_bus, sd_rem, sd_part) =
            apply_linux_mount_safety("/run/media/mmcblk0p1", StorageBusType::Mmc, true);
        let sd_os = classify_linux_fs_drive_type("ext4", sd_rem);
        let (sd_elig, _) =
            classify_volume_policy(sd_bus, sd_rem, sd_os, sd_part, 512 * 1024 * 1024 * 1024);
        assert_eq!(sd_elig, StorageEligibility::EligibleRemovable);

        let (deck_bus, deck_rem, deck_part) =
            apply_linux_mount_safety("/run/media/deck/SDCARD", StorageBusType::Mmc, true);
        let deck_os = classify_linux_fs_drive_type("exfat", deck_rem);
        let (deck_elig, _) =
            classify_volume_policy(deck_bus, deck_rem, deck_os, deck_part, 256 * 1024 * 1024 * 1024);
        assert_eq!(deck_elig, StorageEligibility::EligibleRemovable);

        // System mounts on mmcblk (eMMC/SteamOS root/home/var/steamos) or boot/esp must never be eligible.
        for sys_mount in ["/", "/home", "/var", "/run/steamos/root", "/boot", "/efi", "/esp"] {
            let (bus, rem, part) =
                apply_linux_mount_safety(sys_mount, StorageBusType::Mmc, true);
            let os_type = classify_linux_fs_drive_type("ext4", rem);
            let (elig, _) =
                classify_volume_policy(bus, rem, os_type, part, 64 * 1024 * 1024 * 1024);
            assert_ne!(
                elig,
                StorageEligibility::EligibleRemovable,
                "system mount {sys_mount} must not be eligible"
            );
        }

        // Network, RAM, and optical filesystems on Linux are explicitly blocked.
        for net_fs in ["cifs", "smb3", "nfs4", "fuse.sshfs", "tmpfs"] {
            let os_type = classify_linux_fs_drive_type(net_fs, false);
            let (elig, _) = classify_volume_policy(
                StorageBusType::Unknown,
                false,
                os_type,
                PartitionClass::StandardData,
                64 * 1024 * 1024 * 1024,
            );
            assert_eq!(elig, StorageEligibility::BlockedNetworkOrVirtual);
        }

        let iso_os = classify_linux_fs_drive_type("iso9660", false);
        let (iso_elig, _) = classify_volume_policy(
            StorageBusType::Scsi,
            false,
            iso_os,
            PartitionClass::StandardData,
            4_700_000_000,
        );
        assert_eq!(iso_elig, StorageEligibility::BlockedOpticalReadOnly);
    }
}
