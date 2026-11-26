use crate::state::{AppSettings, AppState};
use crate::watcher::{collect_storage_devices, StorageDeviceDto};
use coldshelf_core::{
    advise_media, inspect_volume, pack_archive, restore_archive, scan_all_games, verify_archive,
    ArchiveJobOptions, ArchiveManifest, ColdShelfError, GameEntry, ManualAdapter, ManualGameSpec,
    MediaAdvisorReport, MediaPreset, Platform, ProgressReporter, RestoreJobOptions, RestoreResult,
    ScanConfig, SiblingOnlyVolumeProvider, VerifyReport, VolumeProvider, CORE_VERSION,
    SPEC_VERSION,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Instant;
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub core_version: &'static str,
    pub spec_version: &'static str,
    pub platform: Platform,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobStartedDto {
    pub job_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobProgressPayload {
    job_id: String,
    phase: String,
    current_file: String,
    bytes_processed: u64,
    total_bytes: u64,
    bytes_per_sec: u64,
    eta_seconds: Option<u64>,
    current_volume: u32,
    total_volumes: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct VolumeSwapRequiredPayload {
    job_id: String,
    archive_id: String,
    game_title: String,
    expected_volume_index: u32,
    total_volumes: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobFinishedPayload<T: Serialize> {
    job_id: String,
    result: T,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobErrorPayload {
    job_id: String,
    error: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveJobRequest {
    pub game: GameEntry,
    pub output_dir: PathBuf,
    pub media_preset: MediaPreset,
    pub custom_volume_bytes: Option<u64>,
    pub compression_level: i32,
    pub emit_iso: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreJobRequest {
    pub volume_one_path: PathBuf,
    pub destination_dir: PathBuf,
    pub verify_extracted_files: bool,
    pub register_with_store: bool,
}

struct TauriProgressReporter {
    app: AppHandle,
    event_name: &'static str,
    job_id: String,
    started_at: Instant,
    last_emit: Mutex<Instant>,
}

impl TauriProgressReporter {
    fn new(app: AppHandle, event_name: &'static str, job_id: String) -> Self {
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

type SwapWaiterMap = Arc<Mutex<std::collections::HashMap<String, mpsc::Sender<PathBuf>>>>;

struct TauriVolumeSwapProvider {
    app: AppHandle,
    job_id: String,
    swap_waiters: SwapWaiterMap,
}

impl VolumeProvider for TauriVolumeSwapProvider {
    fn request_volume(
        &self,
        archive_id: &str,
        game_title: &str,
        volume_index: u32,
        total_volumes: u32,
    ) -> coldshelf_core::Result<PathBuf> {
        let (tx, rx) = mpsc::channel();
        if let Ok(mut map) = self.swap_waiters.lock() {
            map.insert(self.job_id.clone(), tx);
        }

        let _ = self.app.emit(
            "coldshelf://volume-swap-required",
            VolumeSwapRequiredPayload {
                job_id: self.job_id.clone(),
                archive_id: archive_id.to_owned(),
                game_title: game_title.to_owned(),
                expected_volume_index: volume_index,
                total_volumes,
            },
        );

        let path = rx
            .recv()
            .map_err(|_| ColdShelfError::Cancelled)?;
        Ok(path)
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
pub fn scan_installed_games(state: State<'_, AppState>) -> Result<Vec<GameEntry>, String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    Ok(scan_all_games(&ScanConfig {
        steam_paths: settings.steam_paths,
        gog_paths: settings.gog_paths,
        epic_paths: settings.epic_paths,
        manual_games: settings.manual_games,
    }))
}

#[tauri::command]
pub fn add_manual_game(
    state: State<'_, AppState>,
    spec: ManualGameSpec,
) -> Result<GameEntry, String> {
    let entry = ManualAdapter::from_spec(&spec).map_err(|e| e.to_string())?;
    let mut updated = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    updated.manual_games.push(spec);
    state.persist_settings(updated)?;
    Ok(entry)
}

#[tauri::command]
pub fn advise_media_cmd(
    game_path: PathBuf,
    compression_level: i32,
) -> Result<MediaAdvisorReport, String> {
    advise_media(&game_path, compression_level).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_storage_devices() -> Vec<StorageDeviceDto> {
    collect_storage_devices()
}

#[tauri::command]
pub fn inspect_coldshelf_media(path: PathBuf) -> Result<ArchiveManifest, String> {
    inspect_volume(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn verify_archive_cmd(path: PathBuf) -> Result<VerifyReport, String> {
    verify_archive(&path, &SiblingOnlyVolumeProvider, None, None).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn start_archive_job(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ArchiveJobRequest,
) -> Result<JobStartedDto, String> {
    let job_id = Uuid::new_v4().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut map) = state.cancel_tokens.lock() {
        map.insert(job_id.clone(), Arc::clone(&cancel));
    }

    let jid = job_id.clone();
    thread::spawn(move || {
        let reporter = TauriProgressReporter::new(
            app.clone(),
            "coldshelf://archive-progress",
            jid.clone(),
        );
        let opts = ArchiveJobOptions {
            source_dir: request.game.install_path.clone(),
            output_dir: request.output_dir,
            media_preset: request.media_preset,
            custom_volume_bytes: request.custom_volume_bytes,
            max_chunk_bytes: None,
            compression_level: request.compression_level,
            emit_iso: request.emit_iso,
        };
        match pack_archive(&request.game, &opts, Some(&reporter), Some(&cancel)) {
            Ok(result) => {
                let _ = app.emit(
                    "coldshelf://job-finished",
                    JobFinishedPayload {
                        job_id: jid,
                        result,
                    },
                );
            }
            Err(err) => {
                let _ = app.emit(
                    "coldshelf://job-error",
                    JobErrorPayload {
                        job_id: jid,
                        error: err.to_string(),
                    },
                );
            }
        }
    });

    Ok(JobStartedDto { job_id })
}

#[tauri::command]
pub fn start_restore_job(
    app: AppHandle,
    state: State<'_, AppState>,
    request: RestoreJobRequest,
) -> Result<JobStartedDto, String> {
    let job_id = Uuid::new_v4().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut map) = state.cancel_tokens.lock() {
        map.insert(job_id.clone(), Arc::clone(&cancel));
    }

    let jid = job_id.clone();
    // Move swap waiter map handle into a standalone channel bridge via Arc if needed;
    // since State cannot outlive the command, store swap sender via a per-process registry.
    let swap_registry = SWAP_WAITERS.clone();
    thread::spawn(move || {
        let reporter = TauriProgressReporter::new(
            app.clone(),
            "coldshelf://restore-progress",
            jid.clone(),
        );
        let provider = TauriVolumeSwapProvider {
            app: app.clone(),
            job_id: jid.clone(),
            swap_waiters: swap_registry,
        };
        let opts = RestoreJobOptions {
            volume_one_path: request.volume_one_path,
            destination_dir: request.destination_dir,
            verify_extracted_files: request.verify_extracted_files,
            register_with_store: request.register_with_store,
        };
        let res: Result<RestoreResult, ColdShelfError> =
            restore_archive(&opts, &provider, Some(&reporter), Some(&cancel));
        match res {
            Ok(result) => {
                let _ = app.emit(
                    "coldshelf://job-finished",
                    JobFinishedPayload {
                        job_id: jid,
                        result,
                    },
                );
            }
            Err(err) => {
                let _ = app.emit(
                    "coldshelf://job-error",
                    JobErrorPayload {
                        job_id: jid,
                        error: err.to_string(),
                    },
                );
            }
        }
    });

    Ok(JobStartedDto { job_id })
}

static SWAP_WAITERS: std::sync::LazyLock<SwapWaiterMap> =
    std::sync::LazyLock::new(|| Arc::new(Mutex::new(std::collections::HashMap::new())));

#[tauri::command]
pub fn confirm_volume_swap(job_id: String, volume_path: PathBuf) -> Result<(), String> {
    let sender = SWAP_WAITERS
        .lock()
        .map_err(|e| e.to_string())?
        .remove(&job_id)
        .ok_or_else(|| format!("no pending volume swap for job '{job_id}'"))?;
    sender.send(volume_path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cancel_job(state: State<'_, AppState>, job_id: String) -> Result<(), String> {
    if let Ok(map) = state.cancel_tokens.lock() {
        if let Some(flag) = map.get(&job_id) {
            flag.store(true, Ordering::Relaxed);
        }
    }
    if let Ok(mut waiters) = SWAP_WAITERS.lock() {
        waiters.remove(&job_id);
    }
    Ok(())
}
