use coldshelf_core::{list_classified_storage_volumes, ClassifiedStorageVolume};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MediaRemovedPayload {
    mount_path: String,
}

/// Collects dynamically classified mounted storage volumes (read-only).
pub fn collect_storage_devices() -> Vec<ClassifiedStorageVolume> {
    list_classified_storage_volumes()
}

/// Spawns a background polling watcher that emits `coldshelf://media-mounted`
/// and `coldshelf://media-removed` when removable media or mounted ISOs change.
pub fn spawn_media_watcher(app: AppHandle) {
    thread::spawn(move || {
        let mut known: BTreeMap<String, ClassifiedStorageVolume> = BTreeMap::new();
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
                            || prev.vault.as_ref().map(|v| (&v.vault_id, v.game_count))
                                != dev.vault.as_ref().map(|v| (&v.vault_id, v.game_count))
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
