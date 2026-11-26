use super::{JobErrorPayload, JobFinishedPayload, JobStartedDto, TauriProgressReporter};
use crate::state::AppState;
use chrono::Utc;
use coldshelf_core::{
    apply_sync_back, assert_eligible_archive_target, compute_sync_diff, pack_archive,
    ArchiveJobOptions, ColdShelfCatalog, GameEntry, MediaPreset, ShelfArchiveRecord, SyncBackPlan,
    SyncBackResult,
};
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::thread;
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ArchiveJobRequest {
    pub game: GameEntry,
    pub output_dir: PathBuf,
    pub media_preset: MediaPreset,
    #[cfg_attr(feature = "ts-bindings", ts(optional, type = "number"))]
    pub custom_volume_bytes: Option<u64>,
    pub compression_level: i32,
    pub emit_iso: bool,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub parity_redundancy_pct: Option<u8>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub extra_files: Option<Vec<PathBuf>>,
}

#[tauri::command]
pub async fn start_archive_job(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ArchiveJobRequest,
) -> Result<JobStartedDto, String> {
    if !request.game.is_archivable() {
        return Err(format!(
            "Archiving is currently disabled for {} titles or OS-protected packages.",
            request.game.store.as_str()
        ));
    }
    // Enforce Strict Removable Media Policy off the main UI thread!
    let emit_iso = request.emit_iso;
    let output_dir_check = request.output_dir.clone();
    let media_preset = request.media_preset;
    let target_media_label = tauri::async_runtime::spawn_blocking(move || {
        if !emit_iso {
            let vol =
                assert_eligible_archive_target(&output_dir_check).map_err(|e| e.to_string())?;
            Ok::<String, String>(vol.label)
        } else {
            Ok(format!("ISO ({:?})", media_preset))
        }
    })
    .await
    .map_err(|e| e.to_string())??;

    let job_id = Uuid::new_v4().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut map) = state.cancel_tokens.lock() {
        map.insert(job_id.clone(), Arc::clone(&cancel));
    }

    let jid = job_id.clone();
    let catalog_path = state.catalog_path.clone();
    thread::spawn(move || {
        let reporter =
            TauriProgressReporter::new(app.clone(), "coldshelf://archive-progress", jid.clone());
        let opts = ArchiveJobOptions {
            source_dir: request.game.install_path.clone(),
            output_dir: request.output_dir,
            media_preset: request.media_preset,
            custom_volume_bytes: request.custom_volume_bytes,
            max_chunk_bytes: None,
            compression_level: request.compression_level,
            emit_iso: request.emit_iso,
            parity_redundancy_pct: request.parity_redundancy_pct,
            extra_files: request.extra_files.unwrap_or_default(),
        };
        match pack_archive(&request.game, &opts, Some(&reporter), Some(&cancel)) {
            Ok(result) => {
                if let Ok(catalog) = ColdShelfCatalog::open(&catalog_path) {
                    let archive_path = result
                        .output_paths
                        .first()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let _ = catalog.upsert_shelf_archive(&ShelfArchiveRecord {
                        archive_id: result.archive_id.clone(),
                        store: request.game.store,
                        store_app_id: request.game.store_app_id.clone(),
                        title: request.game.title.clone(),
                        build_version: request.game.build_version.clone(),
                        media_label: target_media_label,
                        shelf_id: None,
                        volume_count: result.volume_count,
                        original_size_bytes: result.original_size_bytes,
                        compressed_size_bytes: result.compressed_size_bytes,
                        archive_path,
                        archived_at: Utc::now(),
                        vault_id: None,
                        vault_label: None,
                    });
                }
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
pub async fn preview_sync_back_cmd(
    installed_dir: PathBuf,
    archive_vol1_dir: PathBuf,
    live_build_version: Option<String>,
) -> Result<SyncBackPlan, String> {
    tauri::async_runtime::spawn_blocking(move || {
        compute_sync_diff(
            &installed_dir,
            &archive_vol1_dir,
            live_build_version.as_deref(),
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn run_sync_back_cmd(
    game: GameEntry,
    archive_vol1_dir: PathBuf,
    compression_level: i32,
    parity_redundancy_pct: Option<u8>,
) -> Result<SyncBackResult, String> {
    if !game.is_archivable() {
        return Err(format!(
            "Sync-Back is currently disabled for {} titles or OS-protected packages.",
            game.store.as_str()
        ));
    }
    tauri::async_runtime::spawn_blocking(move || {
        apply_sync_back(
            &game,
            &archive_vol1_dir,
            compression_level,
            parity_redundancy_pct,
            true,
            None,
            None,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
