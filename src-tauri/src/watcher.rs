use coldshelf_core::{
    list_classified_storage_volumes, reconcile_shelf_with_mounted_volumes, ClassifiedStorageVolume,
    ColdShelfCatalog,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MediaRemovedPayload {
    pub mount_path: String,
}

/// Collects dynamically classified mounted storage volumes (read-only).
pub fn collect_storage_devices() -> Vec<ClassifiedStorageVolume> {
    list_classified_storage_volumes()
}

/// Spawns a background polling watcher that emits `coldshelf://media-mounted`,
/// `coldshelf://media-removed`, and `coldshelf://shelf-reconciled` when removable media or archives change.
pub fn spawn_media_watcher(app: AppHandle, catalog_path: PathBuf) {
    thread::spawn(move || {
        let mut known: BTreeMap<String, ClassifiedStorageVolume> = BTreeMap::new();
        for dev in collect_storage_devices() {
            known.insert(dev.mount_path.clone(), dev);
        }

        loop {
            thread::sleep(Duration::from_secs(3));
            let mut current_list = collect_storage_devices();
            if let Ok(catalog) = ColdShelfCatalog::open(&catalog_path) {
                if let Ok(reconciled) = reconcile_shelf_with_mounted_volumes(&catalog, &current_list)
                {
                    if !reconciled.pruned_archive_ids.is_empty() {
                        let _ = app.emit("coldshelf://shelf-reconciled", &reconciled);
                        current_list = collect_storage_devices();
                    }
                }
            }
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
