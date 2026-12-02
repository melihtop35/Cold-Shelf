pub mod accounts;
pub mod archive;
pub mod library;
pub mod launcher;
pub mod media;
pub mod restore;
pub mod storage;
pub mod vault;

use crate::state::{AppSettings, AppState};
use coldshelf_core::{Platform, ProgressReporter, ScanConfig, CORE_VERSION, SPEC_VERSION};
use serde::Serialize;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub core_version: &'static str,
    pub spec_version: &'static str,
    pub platform: Platform,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct JobStartedDto {
    pub job_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct JobProgressPayload {
    pub job_id: String,
    pub phase: String,
    pub current_file: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub bytes_processed: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub bytes_per_sec: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub eta_seconds: Option<u64>,
    pub current_volume: u32,
    pub total_volumes: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VolumeSwapRequiredPayload {
    pub job_id: String,
    pub archive_id: String,
    pub game_title: String,
    pub expected_volume_index: u32,
    pub total_volumes: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct JobFinishedPayload<T> {
    pub job_id: String,
    pub result: T,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct JobErrorPayload {
    pub job_id: String,
    pub error: String,
}

pub(crate) struct TauriProgressReporter {
    app: AppHandle,
    event_name: &'static str,
    job_id: String,
    started_at: Instant,
    last_emit: Mutex<Instant>,
}

impl TauriProgressReporter {
    pub(crate) fn new(app: AppHandle, event_name: &'static str, job_id: String) -> Self {
        Self {
            app,
            event_name,
            job_id,
            started_at: Instant::now(),
            last_emit: Mutex::new(Instant::now()),
        }
    }
}

impl ProgressReporter for TauriProgressReporter {
    fn on_progress(&self, phase: &str, bytes_processed: u64, total_bytes: u64, current_item: &str) {
        let should_emit = if let Ok(mut last) = self.last_emit.lock() {
            if last.elapsed().as_millis() >= 100 || bytes_processed >= total_bytes {
                *last = Instant::now();
                true
            } else {
                false
            }
        } else {
            true
        };
        if !should_emit {
            return;
        }

        let elapsed = self.started_at.elapsed().as_secs_f64().max(0.05);
        let speed = (bytes_processed as f64 / elapsed) as u64;
        let eta_seconds = if speed > 0 && total_bytes > bytes_processed {
            Some((total_bytes - bytes_processed) / speed)
        } else {
            Some(0)
        };

        let _ = self.app.emit(
            self.event_name,
            JobProgressPayload {
                job_id: self.job_id.clone(),
                phase: phase.to_owned(),
                current_file: current_item.to_owned(),
                bytes_processed,
                total_bytes,
                bytes_per_sec: speed,
                eta_seconds,
                current_volume: 1,
                total_volumes: 1,
            },
        );
    }
}

pub(crate) fn scan_config_from_settings(settings: &AppSettings) -> ScanConfig {
    ScanConfig {
        steam_paths: settings.steam_paths.clone(),
        gog_paths: settings.gog_paths.clone(),
        epic_paths: settings.epic_paths.clone(),
        amazon_paths: settings.amazon_paths.clone(),
        ea_paths: settings.ea_paths.clone(),
        ubisoft_paths: settings.ubisoft_paths.clone(),
        manual_games: settings.manual_games.clone(),
        include_xbox_game_pass: settings.include_xbox_game_pass,
        discover_drm_free: true,
    }
}

#[tauri::command]
pub fn get_app_info() -> AppInfo {
    AppInfo {
        name: "ColdShelf",
        version: env!("CARGO_PKG_VERSION"),
        core_version: CORE_VERSION,
        spec_version: SPEC_VERSION,
        platform: Platform::current(),
    }
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    state.persist_settings(settings)
}

#[tauri::command]
pub fn cancel_job(state: State<'_, AppState>, job_id: String) -> Result<(), String> {
    if let Ok(map) = state.cancel_tokens.lock() {
        if let Some(flag) = map.get(&job_id) {
            flag.store(true, Ordering::Relaxed);
        }
    }
    restore::clear_swap_waiter(&job_id);
    Ok(())
}
