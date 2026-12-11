use super::{
    remove_cancel_token, JobErrorPayload, JobFinishedPayload, JobStartedDto,
    TauriProgressReporter, TauriTaskProgressReporter,
};
use crate::diagnostics::append_log;
use crate::state::AppState;
use chrono::Utc;
use coldshelf_core::{
    apply_sync_back, assert_eligible_archive_target, compute_sync_diff, pack_archive_with_saves,
    suggest_archive_output_dir, ArchiveJobOptions, ColdShelfCatalog, GameEntry, MediaPreset,
    ShelfArchiveRecord, StoreKind, SyncBackPlan, SyncBackResult,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::thread;
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StagedExtraItemDto {
    pub path: String,
    pub file_name: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub size_bytes: u64,
    pub is_dir: bool,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub file_count: u64,
    pub category: String,
}

fn classify_extra_category(path: &Path, is_dir: bool) -> &'static str {
    if is_dir {
        return "folder";
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "pdf" | "epub" | "chm" => "manual",
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg" => "image",
        "zip" | "7z" | "rar" | "sav" | "tar" | "gz" | "zst" => "save",
        "mp3" | "flac" | "ogg" | "wav" | "mp4" | "mkv" | "webm" => "audio_video",
        "txt" | "md" | "nfo" | "log" | "ini" | "cfg" | "json" | "xml" => "note",
        _ => "other",
    }
}

fn inspect_single_extra_path(path: &Path) -> Result<StagedExtraItemDto, String> {
    if !path.exists() {
        return Err(format!("Path does not exist: {}", path.display()));
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_owned)
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let path_str = path.to_string_lossy().into_owned();

    if path.is_dir() {
        let mut size_bytes = 0u64;
        let mut file_count = 0u64;
        for entry in WalkDir::new(path).follow_links(false) {
            let entry = entry.map_err(|e| format!("Failed to read '{}': {e}", path.display()))?;
            if entry.file_type().is_file() {
                file_count = file_count.saturating_add(1);
                let len = fs::metadata(entry.path()).map(|m| m.len()).unwrap_or(0);
                size_bytes = size_bytes.saturating_add(len);
            }
        }
        return Ok(StagedExtraItemDto {
            path: path_str,
            file_name,
            size_bytes,
            is_dir: true,
            file_count,
            category: classify_extra_category(path, true).to_owned(),
        });
    }

    if path.is_file() {
        let size_bytes = fs::metadata(path)
            .map_err(|e| format!("Failed to read metadata for '{}': {e}", path.display()))?
            .len();
        return Ok(StagedExtraItemDto {
            path: path_str,
            file_name,
            size_bytes,
            is_dir: false,
            file_count: 1,
            category: classify_extra_category(path, false).to_owned(),
        });
    }

    Err(format!(
        "Unsupported file type (expected file or folder): {}",
        path.display()
    ))
}

fn resolve_existing_initial_dir(initial_dir: Option<PathBuf>) -> Option<PathBuf> {
    let mut cur = initial_dir?;
    loop {
        if cur.is_dir() {
            return Some(cur);
        }
        if !cur.pop() {
            return None;
        }
    }
}

#[tauri::command]
pub async fn suggest_archive_output_dir_cmd(
    base_dir: PathBuf,
    store: StoreKind,
    title: String,
    store_app_id: String,
    under_coldshelf_subdir: bool,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let suggested = suggest_archive_output_dir(
            &base_dir,
            store,
            &title,
            &store_app_id,
            under_coldshelf_subdir,
        );
        Ok(suggested.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn pick_archive_output_dir_cmd(
    initial_dir: Option<PathBuf>,
) -> Result<Option<String>, String> {
    let mut dialog = rfd::AsyncFileDialog::new();
    if let Some(dir) = resolve_existing_initial_dir(initial_dir) {
        dialog = dialog.set_directory(dir);
    }
    let picked = dialog.pick_folder().await;
    Ok(picked.map(|h| h.path().to_string_lossy().into_owned()))
}

#[tauri::command]
pub async fn pick_archive_extra_files_cmd() -> Result<Vec<StagedExtraItemDto>, String> {
    let picked = rfd::AsyncFileDialog::new().pick_files().await;
    let Some(handles) = picked else {
        return Ok(Vec::new());
    };
    let paths: Vec<PathBuf> = handles.into_iter().map(|h| h.path().to_path_buf()).collect();
    tauri::async_runtime::spawn_blocking(move || {
        paths
            .iter()
            .map(|p| inspect_single_extra_path(p))
            .collect::<Result<Vec<_>, _>>()
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn pick_archive_extra_folder_cmd() -> Result<Option<StagedExtraItemDto>, String> {
    let picked = rfd::AsyncFileDialog::new().pick_folder().await;
    let Some(handle) = picked else {
        return Ok(None);
    };
    let path = handle.path().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || inspect_single_extra_path(&path).map(Some))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn inspect_archive_extra_paths_cmd(
    paths: Vec<PathBuf>,
) -> Result<Vec<StagedExtraItemDto>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        paths
            .iter()
            .map(|p| inspect_single_extra_path(p))
            .collect::<Result<Vec<_>, _>>()
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn discover_save_candidates_cmd(
    state: State<'_, AppState>,
    game: GameEntry,
) -> Result<coldshelf_core::save_discovery::SaveDiscoveryReport, String> {
    let (steam_roots, ubisoft_roots) = {
        let settings = state.settings.lock().map_err(|e| e.to_string())?;
        (settings.steam_paths.clone(), settings.ubisoft_paths.clone())
    };
    let cache_dir = state.cache_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        coldshelf_core::save_discovery::discover_save_locations_with_roots(
            &game,
            &steam_roots,
            &ubisoft_roots,
            &cache_dir,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn update_save_location_database_cmd(
    state: State<'_, AppState>,
) -> Result<coldshelf_core::save_discovery::SaveDatabaseStatus, String> {
    let cache_dir = state.cache_dir.clone();
    tauri::async_runtime::spawn_blocking(move || coldshelf_core::save_discovery::update_save_location_database(&cache_dir).map_err(|e| e.to_string()))
        .await.map_err(|e| e.to_string())?
}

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
    pub preserve_missing: Option<bool>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub parity_redundancy_pct: Option<u8>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub extra_files: Option<Vec<PathBuf>>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub extra_notes: Option<std::collections::BTreeMap<PathBuf, String>>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub save_paths: Option<Vec<PathBuf>>,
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
    // Validate storage off the main UI thread.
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
    append_log(
        "INFO",
        "archive_job",
        &format!(
            "Spawning archive job job_id={} title='{}' preset={:?} emit_iso={} parity_pct={:?} out='{}'",
            jid,
            request.game.title,
            request.media_preset,
            request.emit_iso,
            request.parity_redundancy_pct,
            request.output_dir.display()
        ),
    );
    thread::spawn(move || {
        let _sleep_guard = crate::sleep_inhibitor::SleepInhibitor::acquire("archive_job");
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
            extra_notes: request.extra_notes.unwrap_or_default(),
        };
        let outcome = pack_archive_with_saves(&request.game, &opts, request.save_paths.as_deref().unwrap_or(&[]), Some(&reporter), Some(&cancel));
        remove_cancel_token(&app, &jid);
        match outcome {
            Ok(result) => {
                append_log(
                    "INFO",
                    "archive_job",
                    &format!(
                        "Archive job finished job_id={} title='{}' level={} volumes={} original_bytes={} compressed_bytes={}",
                        jid,
                        request.game.title,
                        result.manifest.archive.compression_level,
                        result.volume_count,
                        result.original_size_bytes,
                        result.compressed_size_bytes
                    ),
                );
                let registration = (|| -> Result<(), String> {
                    let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
                    let archive_path = result
                        .output_paths
                        .first()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    catalog.upsert_shelf_archive(&ShelfArchiveRecord {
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
                    }).map_err(|e| e.to_string())?;
                    if request.preserve_missing.unwrap_or(false) {
                        catalog.preserve_missing_folder_archive(&result.archive_id)
                            .map_err(|e| e.to_string())?;
                    }
                    Ok(())
                })();
                if let Err(err) = registration {
                    let message = format!("Archive was created, but catalog registration failed: {err}");
                    append_log("ERROR", "archive_job", &message);
                    let _ = app.emit("coldshelf://job-error", JobErrorPayload {
                        job_id: jid,
                        error: message,
                    });
                    return;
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
                append_log(
                    "ERROR",
                    "archive_job",
                    &format!(
                        "Archive job ended with error job_id={} title='{}' error='{}'",
                        jid, request.game.title, err
                    ),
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
pub async fn preview_sync_back_cmd(
    app: AppHandle,
    installed_dir: PathBuf,
    archive_vol1_dir: PathBuf,
    live_build_version: Option<String>,
) -> Result<SyncBackPlan, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let reporter = TauriTaskProgressReporter::new(app, "preview_sync_back");
        reporter.emit_stage("diffing_files", 0, 0, "");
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
    app: AppHandle,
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
        let _sleep_guard = crate::sleep_inhibitor::SleepInhibitor::acquire("run_sync_back");
        let reporter = TauriTaskProgressReporter::new(app, "run_sync_back");
        apply_sync_back(
            &game,
            &archive_vol1_dir,
            compression_level,
            parity_redundancy_pct,
            true,
            Some(&reporter),
            None,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
