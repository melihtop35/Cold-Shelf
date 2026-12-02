use coldshelf_core::{
    list_classified_storage_volumes, reconcile_shelf_with_mounted_volumes, ClassifiedStorageVolume,
    ColdShelfCatalog,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MediaRemovedPayload {
    pub mount_path: String,
}

#[derive(Debug)]
struct WatcherSignal {
    visible: bool,
    wake_seq: u64,
}

/// Shared visibility/focus controller that slows background disk polling when
/// the window is hidden or minimized and wakes immediately on regain.
#[derive(Debug)]
pub struct WatcherControl {
    state: Mutex<WatcherSignal>,
    cvar: Condvar,
}

impl Default for WatcherControl {
    fn default() -> Self {
        Self {
            state: Mutex::new(WatcherSignal {
                visible: true,
                wake_seq: 0,
            }),
            cvar: Condvar::new(),
        }
    }
}

impl WatcherControl {
    pub fn set_visible(&self, visible: bool) {
        if let Ok(mut guard) = self.state.lock() {
            let became_visible = visible && !guard.visible;
            guard.visible = visible;
            if became_visible {
                guard.wake_seq = guard.wake_seq.saturating_add(1);
                self.cvar.notify_all();
            }
        }
    }

    pub fn wake(&self) {
        if let Ok(mut guard) = self.state.lock() {
            if guard.visible {
                guard.wake_seq = guard.wake_seq.saturating_add(1);
                self.cvar.notify_all();
            }
        }
    }

    pub fn is_visible(&self) -> bool {
        self.state.lock().map(|g| g.visible).unwrap_or(true)
    }

    fn wait_timeout_or_wake(&self, duration: Duration, seen_seq: &mut u64) -> (bool, bool) {
        let Ok(guard) = self.state.lock() else {
            thread::sleep(duration);
            return (true, false);
        };
        if guard.wake_seq != *seen_seq {
            *seen_seq = guard.wake_seq;
            return (guard.visible, true);
        }
        let (after, _) = self
            .cvar
            .wait_timeout_while(guard, duration, |sig| sig.wake_seq == *seen_seq)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let woken = after.wake_seq != *seen_seq;
        *seen_seq = after.wake_seq;
        (after.visible, woken)
    }
}

pub(crate) fn next_poll_interval(visible: bool, consecutive_idle: u32) -> Duration {
    if !visible {
        return Duration::from_secs(30);
    }
    match consecutive_idle {
        0 => Duration::from_secs(5),
        1 => Duration::from_secs(10),
        _ => Duration::from_secs(15),
    }
}

fn volume_changed(prev: &ClassifiedStorageVolume, dev: &ClassifiedStorageVolume) -> bool {
    prev.manifest.as_ref().map(|m| &m.archive_id) != dev.manifest.as_ref().map(|m| &m.archive_id)
        || prev.vault.as_ref().map(|v| (&v.vault_id, v.game_count))
            != dev.vault.as_ref().map(|v| (&v.vault_id, v.game_count))
}

fn topology_changed(
    known: &BTreeMap<String, ClassifiedStorageVolume>,
    current: &BTreeMap<String, ClassifiedStorageVolume>,
) -> bool {
    if known.len() != current.len() {
        return true;
    }
    current
        .iter()
        .any(|(mount, dev)| match known.get(mount) {
            None => true,
            Some(prev) => volume_changed(prev, dev),
        })
}

/// Collects dynamically classified mounted storage volumes (read-only).
pub fn collect_storage_devices() -> Vec<ClassifiedStorageVolume> {
    list_classified_storage_volumes()
}

/// Spawns an adaptive background polling watcher that emits `coldshelf://media-mounted`,
/// `coldshelf://media-removed`, and `coldshelf://shelf-reconciled` when removable media or archives change.
pub fn spawn_media_watcher(
    app: AppHandle,
    catalog_path: PathBuf,
    control: Arc<WatcherControl>,
) {
    thread::spawn(move || {
        let mut known: BTreeMap<String, ClassifiedStorageVolume> = BTreeMap::new();
        for dev in collect_storage_devices() {
            known.insert(dev.mount_path.clone(), dev);
        }
        let mut consecutive_idle: u32 = 0;
        let mut seen_seq: u64 = 0;

        loop {
            let sleep_for = next_poll_interval(control.is_visible(), consecutive_idle);
            let (visible, woken) = control.wait_timeout_or_wake(sleep_for, &mut seen_seq);
            if woken {
                consecutive_idle = 0;
            }
            if !visible {
                // Skip polling while hidden if another spurious wake occurred; when the 30s timer elapses cleanly, still run a single low-cost volume check.
                if woken {
                    continue;
                }
            }

            let mut current_list = collect_storage_devices();
            let mut current_map = BTreeMap::new();
            for dev in &current_list {
                current_map.insert(dev.mount_path.clone(), dev.clone());
            }

            if !topology_changed(&known, &current_map) {
                consecutive_idle = consecutive_idle.saturating_add(1);
                continue;
            }

            consecutive_idle = 0;
            if let Ok(catalog) = ColdShelfCatalog::open(&catalog_path) {
                if let Ok(reconciled) = reconcile_shelf_with_mounted_volumes(&catalog, &current_list)
                {
                    if !reconciled.pruned_archive_ids.is_empty() {
                        let _ = app.emit("coldshelf://shelf-reconciled", &reconciled);
                        current_list = collect_storage_devices();
                        current_map.clear();
                        for dev in &current_list {
                            current_map.insert(dev.mount_path.clone(), dev.clone());
                        }
                    }
                }
            }

            for (mount, dev) in &current_map {
                let changed = match known.get(mount) {
                    None => true,
                    Some(prev) => volume_changed(prev, dev),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_poll_intervals_back_off_when_idle_and_hidden() {
        assert_eq!(next_poll_interval(true, 0), Duration::from_secs(5));
        assert_eq!(next_poll_interval(true, 1), Duration::from_secs(10));
        assert_eq!(next_poll_interval(true, 2), Duration::from_secs(15));
        assert_eq!(next_poll_interval(true, 99), Duration::from_secs(15));
        assert_eq!(next_poll_interval(false, 0), Duration::from_secs(30));
        assert_eq!(next_poll_interval(false, 5), Duration::from_secs(30));
    }

    #[test]
    fn watcher_control_tracks_visibility_and_wakes_on_restore() {
        let control = WatcherControl::default();
        assert!(control.is_visible());
        control.set_visible(false);
        assert!(!control.is_visible());

        let mut seen = 0;
        let (vis, woken) = control.wait_timeout_or_wake(Duration::from_millis(5), &mut seen);
        assert!(!vis);
        assert!(!woken);

        control.set_visible(true);
        assert!(control.is_visible());
        let (vis2, woken2) = control.wait_timeout_or_wake(Duration::from_millis(5), &mut seen);
        assert!(vis2);
        assert!(woken2);
    }
}
