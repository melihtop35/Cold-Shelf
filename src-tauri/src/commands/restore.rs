use super::{
    remove_cancel_token, scan_config_from_settings, JobErrorPayload, JobFinishedPayload,
    JobStartedDto, TauriProgressReporter, TauriTaskProgressReporter, VolumeSwapRequiredPayload,
};
use crate::diagnostics::append_log;
use crate::state::AppState;
use coldshelf_core::{
    encode_base64, list_archive_extras, read_archive_extra_bytes, resolve_store_restore_targets,
    restore_archive, verify_archive, ColdShelfError, ExtraFileEntry, RestoreJobOptions,
    RestoreResult, RestoreTargetSuggestion, SiblingOnlyVolumeProvider, StoreKind, VerifyReport,
    VolumeProvider,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc, LazyLock, Mutex};
use std::thread;
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ExtraPreviewDto {
    pub relative_path: String,
    pub mime_type: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub size_bytes: usize,
    pub text_content: Option<String>,
    pub data_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RestoreJobRequest {
    pub volume_one_path: PathBuf,
    pub destination_dir: PathBuf,
    pub verify_extracted_files: bool,
    pub register_with_store: bool,
}

type SwapWaiterMap = Arc<Mutex<std::collections::HashMap<String, mpsc::Sender<PathBuf>>>>;

static SWAP_WAITERS: LazyLock<SwapWaiterMap> =
    LazyLock::new(|| Arc::new(Mutex::new(std::collections::HashMap::new())));

pub(crate) fn clear_swap_waiter(job_id: &str) {
    if let Ok(mut waiters) = SWAP_WAITERS.lock() {
        waiters.remove(job_id);
    }
}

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

        let path = rx.recv().map_err(|_| ColdShelfError::Cancelled)?;
        Ok(path)
    }
}

#[tauri::command]
pub async fn verify_archive_cmd(app: AppHandle, path: PathBuf) -> Result<VerifyReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let reporter = TauriTaskProgressReporter::new(app, "verify_archive");
        verify_archive(&path, &SiblingOnlyVolumeProvider, Some(&reporter), None)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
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
    let swap_registry = SWAP_WAITERS.clone();
    append_log(
        "INFO",
        "restore_job",
        &format!(
            "Spawning restore job job_id={} vol1='{}' dest='{}' verify={}",
            jid,
            request.volume_one_path.display(),
            request.destination_dir.display(),
            request.verify_extracted_files
        ),
    );
    thread::spawn(move || {
        let reporter =
            TauriProgressReporter::new(app.clone(), "coldshelf://restore-progress", jid.clone());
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
        remove_cancel_token(&app, &jid);
        match res {
            Ok(result) => {
                append_log(
                    "INFO",
                    "restore_job",
                    &format!(
                        "Restore job finished job_id={} title='{}' files={}",
                        jid, result.game_title, result.restored_files
                    ),
                );
                let _ = app.emit(
                    "coldshelf://job-finished",
                    JobFinishedPayload {
                        job_id: jid,
                        result,
                    },
                );
            }
            Err(err) => {
                append_log(
                    "ERROR",
                    "restore_job",
                    &format!("Restore job ended with error job_id={} error='{}'", jid, err),
                );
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
pub fn confirm_volume_swap(job_id: String, volume_path: PathBuf) -> Result<(), String> {
    let sender = SWAP_WAITERS
        .lock()
        .map_err(|e| e.to_string())?
        .remove(&job_id)
        .ok_or_else(|| format!("no pending volume swap for job '{job_id}'"))?;
    sender.send(volume_path).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_archive_extras_cmd(
    volume_one_path: PathBuf,
) -> Result<Vec<ExtraFileEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        list_archive_extras(&volume_one_path).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn read_archive_extra_preview_cmd(
    volume_one_path: PathBuf,
    relative_path: String,
) -> Result<ExtraPreviewDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (mime_type, bytes) =
            read_archive_extra_bytes(&volume_one_path, &relative_path).map_err(|e| e.to_string())?;
        let size_bytes = bytes.len();
        let is_text = mime_type.starts_with("text/") || mime_type == "application/json";
        let text_content = if is_text {
            Some(String::from_utf8_lossy(&bytes).into_owned())
        } else {
            None
        };
        let data_url = if mime_type.starts_with("image/") || mime_type == "application/pdf" {
            Some(format!("data:{mime_type};base64,{}", encode_base64(&bytes)))
        } else {
            None
        };

        Ok(ExtraPreviewDto {
            relative_path,
            mime_type,
            size_bytes,
            text_content,
            data_url,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn resolve_restore_target_cmd(
    state: State<'_, AppState>,
    store: StoreKind,
    original_install_dir: String,
    game_title: String,
    required_bytes: Option<u64>,
) -> Result<RestoreTargetSuggestion, String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    let cfg = scan_config_from_settings(&settings);
    tauri::async_runtime::spawn_blocking(move || {
        resolve_store_restore_targets(
            store,
            &original_install_dir,
            &game_title,
            required_bytes,
            &cfg,
        )
    })
    .await
    .map_err(|e| e.to_string())
}
