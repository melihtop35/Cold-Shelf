use super::{
    classify_volume_policy, probe_all_coldshelf_manifest_summaries, probe_coldshelf_vault,
    ClassifiedStorageVolume, OsDriveType, PartitionClass, StorageBusType,
};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use sysinfo::Disks;

fn read_mount_devices() -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(mounts) = fs::read_to_string("/proc/mounts") else {
        return map;
    };
    for line in mounts.lines() {
        let mut parts = line.split_whitespace();
        let Some(dev) = parts.next() else { continue };
        let Some(mount) = parts.next() else { continue };
        let unescaped = mount.replace("\\040", " ");
        map.insert(unescaped, dev.to_owned());
    }
    map
}

fn block_name_from_dev(dev_path: &str) -> Option<String> {
    let name = Path::new(dev_path).file_name()?.to_str()?;
    if name.starts_with("nvme") || name.starts_with("mmcblk") {
        // e.g. nvme0n1p1 -> nvme0n1, mmcblk0p1 -> mmcblk0
        if let Some((base, suffix)) = name.rsplit_once('p') {
            if !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()) {
                return Some(base.to_owned());
            }
        }
        return Some(name.to_owned());
    }
    let trimmed = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn inspect_sys_block(dev_path: &str) -> (StorageBusType, bool) {
    let Some(block) = block_name_from_dev(dev_path) else {
        return (StorageBusType::Unknown, false);
    };
    let sys_dir = Path::new("/sys/block").join(&block);
    let removable = fs::read_to_string(sys_dir.join("removable"))
        .map(|s| s.trim() == "1")
        .unwrap_or(false);

    if block.starts_with("mmcblk") {
        return (StorageBusType::Mmc, true);
    }
    if block.starts_with("nvme") {
        return (StorageBusType::Nvme, false);
    }

    if let Ok(resolved) = fs::canonicalize(sys_dir.join("device")) {
        let path_str = resolved.to_string_lossy();
        if path_str.contains("/usb") {
            return (StorageBusType::Usb, true);
        }
        if path_str.contains("/mmc") {
            return (StorageBusType::Mmc, true);
        }
        if path_str.contains("/ata") {
            return (StorageBusType::Sata, removable);
        }
    }

    if removable {
        (StorageBusType::Usb, true)
    } else {
        (StorageBusType::Scsi, false)
    }
}

pub fn enumerate_volumes() -> Vec<ClassifiedStorageVolume> {
    let disks = Disks::new_with_refreshed_list();
    let mount_devs = read_mount_devices();
    let mut volumes = Vec::new();

    for disk in disks.list() {
        let mount = disk.mount_point().to_path_buf();
        let mount_path = mount.to_string_lossy().into_owned();
        let fs_str = disk.file_system().to_string_lossy().into_owned();
        let label_raw = disk.name().to_string_lossy().into_owned();
        let label = if label_raw.is_empty() {
            mount_path.clone()
        } else {
            label_raw
        };

        let (bus_type, sys_removable) = mount_devs
            .get(&mount_path)
            .map(|dev| inspect_sys_block(dev))
            .unwrap_or((StorageBusType::Unknown, disk.is_removable()));

        let is_removable = sys_removable || disk.is_removable();
        let os_drive_type = if fs_str.eq_ignore_ascii_case("iso9660") || fs_str.eq_ignore_ascii_case("udf") {
            OsDriveType::CdRom
        } else if is_removable {
            OsDriveType::Removable
        } else {
            OsDriveType::Fixed
        };

        let partition_class = if mount_path.starts_with("/boot") {
            PartitionClass::EfiSystemPartition
        } else {
            PartitionClass::StandardData
        };

        let (eligibility, eligibility_reason) = classify_volume_policy(
            bus_type,
            is_removable,
            os_drive_type,
            partition_class,
            disk.total_space(),
        );

        let manifests = probe_all_coldshelf_manifest_summaries(&mount);
        let manifest = manifests.first().cloned();

        volumes.push(ClassifiedStorageVolume {
            mount_path,
            label,
            file_system: fs_str,
            bus_type,
            os_drive_type,
            is_removable_media: is_removable,
            partition_class,
            free_bytes: disk.available_space(),
            total_bytes: disk.total_space(),
            eligibility,
            eligibility_reason,
            manifest,
            manifests,
            vault: probe_coldshelf_vault(&mount),
        });
    }

    volumes
}
