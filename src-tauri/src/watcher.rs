use coldshelf_core::{inspect_volume, ArchiveManifest};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use sysinfo::Disks;
use tauri::{AppHandle, Emitter};

/// Compact summary of a detected `coldshelf.toml` on a mounted storage device.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveManifestSummary {
    pub archive_id: String,
    pub game_title: String,
    pub store: String,
    pub build_version: String,
    pub volume_index: u32,
    pub total_volumes: u32,
    pub original_size_bytes: u64,
    pub compressed_size_bytes: u64,
}

impl From<&ArchiveManifest> for ArchiveManifestSummary {
    fn from(m: &ArchiveManifest) -> Self {
        Self {
            archive_id: m.archive_id.clone(),
            game_title: m.game.title.clone(),
            store: format!("{:?}", m.game.store).to_lowercase(),
            build_version: m.game.build_version.clone(),
            volume_index: m.volume.index,
            total_volumes: m.volume.total,
            original_size_bytes: m.archive.original_size_bytes,
            compressed_size_bytes: m.archive.compressed_size_bytes,
        }
    }
}

/// Mounted drive or ColdShelf volume reported to the frontend.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageDeviceDto {
    pub mount_path: String,
    pub label: String,
    pub file_system: String,
    pub is_removable: bool,
    pub free_bytes: u64,
    pub total_bytes: u64,
    pub manifest: Option<ArchiveManifestSummary>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MediaRemovedPayload {
    mount_path: String,
}

/// Collects current mounted drives and inspects each root for `coldshelf.toml`.
pub fn collect_storage_devices() -> Vec<StorageDeviceDto> {
    let disks = Disks::new_with_refreshed_list();
    let mut result = Vec::new();
    for disk in disks.list() {
        let mount = disk.mount_point().to_path_buf();
        let mount_str = mount.to_string_lossy().into_owned();
        let label_raw = disk.name().to_string_lossy().into_owned();
        let label = if label_raw.is_empty() {
            mount_str.clone()
        } else {
            label_raw
        };
        let manifest = if mount.join("coldshelf.toml").is_file() {
            inspect_volume(&mount)
                .ok()
                .map(|m| ArchiveManifestSummary::from(&m))
        } else {
            None
        };
        result.push(StorageDeviceDto {
            mount_path: mount_str,
            label,
            file_system: disk.file_system().to_string_lossy().into_owned(),
            is_removable: disk.is_removable(),
            free_bytes: disk.available_space(),
            total_bytes: disk.total_space(),
            manifest,
        });
    }
    result
}

/// Spawns a background polling watcher that emits `coldshelf://media-mounted`
/// and `coldshelf://media-removed` when removable media or mounted ISOs change.
pub fn spawn_media_watcher(app: AppHandle) {
    thread::spawn(move || {
        let mut known: BTreeMap<String, StorageDeviceDto> = BTreeMap::new();
        for dev in collect_storage_devices() {
            known.insert(dev.mount_path.clone(), dev);
        }

        loop {
            thread::sleep(Duration::from_secs(3));
            let current_list = collect_storage_devices();
            let mut current_map = BTreeMap::new();
            for dev in current_list {
                current_map.insert(dev.mount_path.clone(), dev);
            }

            for (mount, dev) in &current_map {
                let changed = match known.get(mount) {
                    None => true,
                    Some(prev) => {
                        prev.manifest.as_ref().map(|m| &m.archive_id)
                            != dev.manifest.as_ref().map(|m| &m.archive_id)
                    }
                };
                if changed {
                    let _ = app.emit("coldshelf://media-mounted", dev);
                }
            }

            for mount in known.keys() {
                if !current_map.contains_key(mount) {
                    let _ = app.emit(
                        "coldshelf://media-removed",
                        MediaRemovedPayload {
                            mount_path: PathBuf::from(mount).to_string_lossy().into_owned(),
                        },
                    );
                }
            }

            known = current_map;
        }
    });
}
