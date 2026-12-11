use coldshelf_core::{
    list_classified_storage_volumes, reconcile_shelf_with_archive_folders, ClassifiedStorageVolume,
    ColdShelfCatalog,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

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
        || prev
            .manifests
            .iter()
            .map(|m| m.archive_id.as_str())
            .ne(dev.manifests.iter().map(|m| m.archive_id.as_str()))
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

/// Lightweight OS-level mount signature so background mode can spot USB
/// plug/unplug events within ~2 seconds without performing any disk I/O.
pub(crate) fn fast_mount_signature() -> Option<u64> {
    #[cfg(target_os = "windows")]
    {
        let mask = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
        Some(mask as u64)
    }
    #[cfg(target_os = "linux")]
    {
        let bytes = std::fs::read("/proc/mounts").ok()?;
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for b in bytes {
            hash ^= b as u64;
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        Some(hash)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        None
    }
}

fn detected_archive_label(dev: &ClassifiedStorageVolume) -> Option<String> {
    if dev.manifests.len() > 1 {
        return Some(format!("{} ({} archives)", dev.label, dev.manifests.len()));
    }
    if let Some(m) = &dev.manifest {
        return Some(m.game_title.clone());
    }
    if let Some(v) = &dev.vault {
        return Some(format!("{} ({} games)", v.vault_label, v.game_count));
    }
    None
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
        let mut last_sig = fast_mount_signature();
        let mut last_full_scan = Instant::now();
        let mut last_folder_scan: Option<Instant> = None;

        loop {
            let currently_visible = control.is_visible();
            let sleep_for = if currently_visible {
                next_poll_interval(true, consecutive_idle)
            } else {
                Duration::from_secs(2)
            };
            let (visible, woken) = control.wait_timeout_or_wake(sleep_for, &mut seen_seq);
            if woken {
                consecutive_idle = 0;
            }
            let current_sig = fast_mount_signature();
            let mount_sig_changed = current_sig.is_some() && current_sig != last_sig;
            if mount_sig_changed {
                last_sig = current_sig;
            }
            if !visible
                && !mount_sig_changed
                && (woken
                    || last_full_scan.elapsed() < next_poll_interval(false, consecutive_idle))
            {
                continue;
            }

            last_full_scan = Instant::now();
            let mut current_list = collect_storage_devices();
            let mut current_map = BTreeMap::new();
            for dev in &current_list {
                current_map.insert(dev.mount_path.clone(), dev.clone());
            }

            let folders = match app.state::<crate::state::AppState>().settings.lock() {
                Ok(settings) => settings.archive_folders.clone(),
                Err(err) => {
                    crate::diagnostics::append_log("ERROR", "watcher", &err.to_string());
                    Vec::new()
                }
            };
            let folder_scan_due = !folders.is_empty()
                && (woken || last_folder_scan.is_none_or(|last| last.elapsed() >= Duration::from_secs(30)));
            if !topology_changed(&known, &current_map) && !folder_scan_due {
                consecutive_idle = consecutive_idle.saturating_add(1);
                continue;
            }

            consecutive_idle = 0;
            if !folders.is_empty() {
                last_folder_scan = Some(Instant::now());
            }
            if let Ok(catalog) = ColdShelfCatalog::open(&catalog_path) {
                match reconcile_shelf_with_archive_folders(&catalog, &current_list, &folders) {
                    Ok(reconciled) => {
                        if reconciled.has_changes() {
                            let _ = app.emit("coldshelf://shelf-reconciled", &reconciled);
                            if !reconciled.pruned_archive_ids.is_empty() {
                                current_list = collect_storage_devices();
                                current_map.clear();
                                for dev in &current_list {
                                    current_map.insert(dev.mount_path.clone(), dev.clone());
                                }
                            }
                        }
                    }
                    Err(err) => crate::diagnostics::append_log("ERROR", "watcher", &err.to_string()),
                }
            }

            let mut detected_titles: Vec<String> = Vec::new();
            for (mount, dev) in &current_map {
                let changed = match known.get(mount) {
                    None => true,
                    Some(prev) => volume_changed(prev, dev),
                };
                if changed {
                    let _ = app.emit("coldshelf://media-mounted", dev);
                    if let Some(title) = detected_archive_label(dev) {
                        detected_titles.push(title);
                    }
                }
            }

            if !detected_titles.is_empty() {
                if let Some(tray) = app.tray_by_id(crate::TRAY_ID) {
                    let _ = tray.set_tooltip(Some(format!(
                        "ColdShelf — Detected: {}",
                        detected_titles.join(", ")
                    )));
                }
                if !control.is_visible() {
                    crate::show_main_window(&app);
                }
            } else if current_map
                .values()
                .all(|dev| dev.manifest.is_none() && dev.vault.is_none())
            {
                if let Some(tray) = app.tray_by_id(crate::TRAY_ID) {
                    let _ = tray.set_tooltip(Some("ColdShelf — Ready in background"));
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

    #[test]
    fn fast_mount_signature_returns_value_on_supported_os() {
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        assert!(fast_mount_signature().is_some());
    }
}
