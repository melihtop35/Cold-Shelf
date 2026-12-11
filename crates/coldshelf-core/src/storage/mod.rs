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
    pub manifests: Vec<ArchiveManifestSummary>,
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
}
