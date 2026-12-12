use super::{
    remove_cancel_token, scan_config_from_settings, JobErrorPayload, JobFinishedPayload,
    JobStartedDto, TauriProgressReporter, TauriTaskProgressReporter, VolumeSwapRequiredPayload,
};
use crate::diagnostics::append_log;
use crate::state::AppState;
use coldshelf_core::{
    encode_base64, inspect_volume, list_archive_extras, read_archive_extra_bytes,
    resolve_store_restore_targets, restore_archive_with_recovery, verify_archive, ArchiveManifest,
    ColdShelfError, ExtraFileEntry, ManualGameSpec, RestoreJobOptions, RestoreRecoveryStrategy,
    RestoreTargetSuggestion, SiblingOnlyVolumeProvider, StoreKind, VerifyReport, VolumeProvider,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc, LazyLock, Mutex};
use std::thread;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager, State};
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
    #[serde(default)]
    pub recovery_strategy: RestoreRecoveryStrategy,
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
        let catalog_path = app.state::<AppState>().catalog_path.clone();
        let reporter = TauriTaskProgressReporter::new(app, "verify_archive");
        verify_and_record(&path, &catalog_path, Some(&reporter))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn verify_and_record(
    path: &Path,
    catalog_path: &Path,
    reporter: Option<&dyn coldshelf_core::ProgressReporter>,
) -> Result<VerifyReport, String> {
    let canonical = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
    let report = verify_archive(path, &SiblingOnlyVolumeProvider, reporter, None)
        .map_err(|e| e.to_string())?;
    if std::fs::canonicalize(path).map_err(|e| e.to_string())? != canonical {
        return Err("Archive location changed during verification; result was not recorded".into());
    }
    let key = canonical.to_str().ok_or("Archive path is not valid Unicode")?;
    let catalog = coldshelf_core::ColdShelfCatalog::open(catalog_path)
        .map_err(|e| format!("Game payload verification succeeded, but its history could not be saved: {e}"))?;
    catalog.record_archive_verification(key, &report.archive_id, chrono::Utc::now())
        .map_err(|e| format!("Game payload verification succeeded, but its history could not be saved: {e}"))?;
    Ok(report)
}

#[tauri::command]
pub async fn last_archive_verification_cmd(
    state: State<'_, AppState>,
    path: PathBuf,
    archive_id: String,
) -> Result<Option<String>, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let canonical = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
        let key = canonical.to_str().ok_or("Archive path is not valid Unicode")?;
        let catalog = coldshelf_core::ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog.last_archive_verification(key, &archive_id).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())?
}

fn checked_archive_key(path: &Path, archive_id: &str) -> Result<String, String> {
    let canonical = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
    let manifest = inspect_volume(path).map_err(|e| e.to_string())?;
    if manifest.archive_id != archive_id || std::fs::canonicalize(path).map_err(|e| e.to_string())? != canonical {
        return Err("Archive identity or location changed".into());
    }
    canonical.to_str().map(str::to_owned).ok_or("Archive path is not valid Unicode".into())
}

#[tauri::command]
pub async fn get_offline_play_attestation_cmd(
    state: State<'_, AppState>, path: PathBuf, archive_id: String,
) -> Result<Option<String>, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let key = checked_archive_key(&path, &archive_id)?;
        let catalog = coldshelf_core::ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog.last_offline_play_attestation(&key, &archive_id).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn set_offline_play_attestation_cmd(
    state: State<'_, AppState>, path: PathBuf, archive_id: String, reported: bool,
) -> Result<Option<String>, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let key = checked_archive_key(&path, &archive_id)?;
        let catalog = coldshelf_core::ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        if reported {
            catalog.record_offline_play_attestation(&key, &archive_id, chrono::Utc::now()).map_err(|e| e.to_string())?;
        } else {
            catalog.clear_offline_play_attestation(&key, &archive_id).map_err(|e| e.to_string())?;
        }
        catalog.last_offline_play_attestation(&key, &archive_id).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())?
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ArchiveCopyLocation {
    pub path: PathBuf,
    pub last_verified_at: Option<String>,
    pub verification_status: coldshelf_core::CopyVerificationStatus,
    pub location: coldshelf_core::ArchiveLocationMetadata,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ArchiveFolderScanError {
    pub folder: PathBuf,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ArchiveCopySearchResult {
    pub copies: Vec<ArchiveCopyLocation>,
    pub errors: Vec<ArchiveFolderScanError>,
    pub summary: coldshelf_core::ArchiveCopiesSummary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum RememberedLocationStatus {
    Matching,
    Unavailable,
    Changed,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RememberedArchiveLocation {
    pub path: PathBuf,
    pub status: RememberedLocationStatus,
    pub detail: Option<String>,
    pub last_verified_at: Option<String>,
    pub verification_status: coldshelf_core::CopyVerificationStatus,
    pub location: coldshelf_core::ArchiveLocationMetadata,
}

fn remembered_locations(
    catalog_path: &Path,
    archive_id: &str,
    volumes: &[coldshelf_core::ClassifiedStorageVolume],
    now: chrono::DateTime<chrono::Utc>,
) -> Result<Vec<RememberedArchiveLocation>, String> {
    let catalog = coldshelf_core::ColdShelfCatalog::open(catalog_path).map_err(|e| e.to_string())?;
    let mut locations = Vec::new();
    for path in catalog.remembered_archive_locations(archive_id).map_err(|e| e.to_string())? {
        let last_verified_at = catalog.last_archive_verification(&path, archive_id).map_err(|e| e.to_string())?;
        let observed = (|| {
            let canonical = std::fs::canonicalize(&path).map_err(|e| (RememberedLocationStatus::Unavailable, e.to_string()))?;
            if canonical != Path::new(&path) {
                return Err((RememberedLocationStatus::Changed, "The location resolves to a different path".to_owned()));
            }
            let manifest = inspect_volume(&canonical).map_err(|e| (RememberedLocationStatus::Unavailable, e.to_string()))?;
            if manifest.archive_id != archive_id {
                return Err((RememberedLocationStatus::Changed, "The location contains a different archive".to_owned()));
            }
            if std::fs::canonicalize(&path).map_err(|e| (RememberedLocationStatus::Unavailable, e.to_string()))? != canonical {
                return Err((RememberedLocationStatus::Changed, "The location changed while being checked".to_owned()));
            }
            Ok(())
        })();
        let (status, detail) = match observed {
            Ok(()) => (RememberedLocationStatus::Matching, None),
            Err((status, detail)) => (status, Some(detail)),
        };
        let verification_status =
            coldshelf_core::classify_verification_status(last_verified_at.as_deref(), now);
        let location = coldshelf_core::classify_archive_location(
            Path::new(&path),
            volumes,
            status != RememberedLocationStatus::Unavailable,
        );
        locations.push(RememberedArchiveLocation {
            path: PathBuf::from(path),
            status,
            detail,
            last_verified_at,
            verification_status,
            location,
        });
    }
    Ok(locations)
}

#[tauri::command]
pub async fn list_remembered_archive_locations_cmd(
    state: State<'_, AppState>, archive_id: String,
) -> Result<Vec<RememberedArchiveLocation>, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let volumes = coldshelf_core::list_classified_storage_volumes();
        remembered_locations(&catalog_path, &archive_id, &volumes, chrono::Utc::now())
    })
        .await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn remember_archive_location_cmd(
    state: State<'_, AppState>, path: PathBuf, archive_id: String,
) -> Result<(), String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let key = checked_archive_key(&path, &archive_id)?;
        let catalog = coldshelf_core::ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog.remember_archive_location(&key, &archive_id).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn forget_archive_location_cmd(
    state: State<'_, AppState>, path: String, archive_id: String,
) -> Result<(), String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = coldshelf_core::ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog.forget_archive_location(&path, &archive_id).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
fn scan_registered_archive_locations(
    folders: &[PathBuf],
    archive_id: &str,
    catalog_path: &Path,
) -> Result<ArchiveCopySearchResult, String> {
    scan_archive_copy_locations(folders, &[], archive_id, catalog_path, chrono::Utc::now())
}

fn scan_archive_copy_locations(
    folders: &[PathBuf],
    volumes: &[coldshelf_core::ClassifiedStorageVolume],
    archive_id: &str,
    catalog_path: &Path,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<ArchiveCopySearchResult, String> {
    let catalog = coldshelf_core::ColdShelfCatalog::open(catalog_path).map_err(|e| e.to_string())?;
    let mut paths = std::collections::BTreeSet::new();
    let mut errors = Vec::new();
    for folder in folders {
        match coldshelf_core::storage::find_archive_locations(folder, archive_id) {
            Ok(found) => paths.extend(found),
            Err(error) => errors.push(ArchiveFolderScanError { folder: folder.clone(), message: error.to_string() }),
        }
    }
    paths.extend(coldshelf_core::find_archive_locations_on_volumes(volumes, archive_id));
    let mut copies = Vec::new();
    let mut summary_items = Vec::new();
    for path in paths {
        let key = path.to_str().ok_or("Archive path is not valid Unicode")?;
        let last_verified_at = catalog.last_archive_verification(key, archive_id).map_err(|e| e.to_string())?;
        let verification_status =
            coldshelf_core::classify_verification_status(last_verified_at.as_deref(), now);
        let location = coldshelf_core::classify_archive_location(&path, volumes, true);
        summary_items.push((location.clone(), verification_status));
        copies.push(ArchiveCopyLocation {
            path,
            last_verified_at,
            verification_status,
            location,
        });
    }
    let summary = coldshelf_core::summarize_archive_copies(&summary_items);
    Ok(ArchiveCopySearchResult { copies, errors, summary })
}

#[tauri::command]
pub async fn find_archive_copies_cmd(
    state: State<'_, AppState>,
    archive_id: String,
) -> Result<ArchiveCopySearchResult, String> {
    let folders = state.settings.lock().map_err(|e| e.to_string())?.archive_folders.clone();
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let volumes = coldshelf_core::list_classified_storage_volumes();
        scan_archive_copy_locations(&folders, &volumes, &archive_id, &catalog_path, chrono::Utc::now())
    })
        .await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_save_sets_cmd(path: PathBuf, expected_archive_id: Option<String>) -> Result<Vec<coldshelf_core::restore::saves::SaveSetSummary>, String> {
    let details = format!("archive={path:?}");
    run_logged_save_step("list", details, move || {
        coldshelf_core::restore::saves::list_save_sets_for_archive(&path, expected_archive_id.as_deref()).map_err(|e| e.to_string())
    }, |sets| format!("sets={}", sets.len())).await
}

#[tauri::command]
pub async fn create_original_save_directory_cmd(path: PathBuf, index: usize, expected_archive_id: String) -> Result<PathBuf, String> {
    let details = format!("archive={path:?} set_index={index}");
    run_logged_save_step("prepare_directory", details, move || {
        coldshelf_core::restore::saves::create_original_save_directory(&path, index, &expected_archive_id).map_err(|e| e.to_string())
    }, |target| format!("target={target:?}")).await
}

#[tauri::command]
pub async fn preview_save_restore_cmd(
    state: State<'_, AppState>,
    path: PathBuf,
    index: usize,
    target: PathBuf,
) -> Result<coldshelf_core::restore::saves::SaveRestorePreview, String> {
    let cloud_ctx = crate::commands::saves::build_cloud_conflict_context(&state);
    let details = format!("archive={path:?} set_index={index} target={target:?}");
    run_logged_save_step(
        "preview",
        details,
        move || {
            coldshelf_core::restore::saves::preview_save_restore_with_context(
                &path,
                index,
                &target,
                &cloud_ctx,
            )
            .map_err(|e| e.to_string())
        },
        |preview| {
            format!(
                "files={} conflicts={} steam_cloud_path={}",
                preview.files.len(),
                preview.conflicts.len(),
                preview.steam_cloud_path
            )
        },
    )
    .await
}

pub(crate) fn trace_save_step<T>(
    step: &str,
    details: &str,
    operation: impl FnOnce() -> Result<T, String>,
    summarize: impl FnOnce(&T) -> String,
    log: impl Fn(&str, &str, &str),
) -> Result<T, String> {
    let id = Uuid::new_v4();
    let start = Instant::now();
    log("INFO", "save_restore", &format!("step={step} operation_id={id} status=started {details}"));
    let result = operation();
    match &result {
        Ok(value) => log("INFO", "save_restore", &format!(
            "step={step} operation_id={id} status=completed elapsed_ms={} {}",
            start.elapsed().as_millis(), summarize(value)
        )),
        Err(error) => log("ERROR", "save_restore", &format!(
            "step={step} operation_id={id} status=failed elapsed_ms={} error={error:?}",
            start.elapsed().as_millis()
        )),
    }
    result
}

pub(crate) async fn run_logged_save_step<T: Send + 'static>(
    step: &'static str,
    details: String,
    operation: impl FnOnce() -> Result<T, String> + Send + 'static,
    summarize: impl FnOnce(&T) -> String + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        trace_save_step(step, &details, operation, summarize, append_log)
    }).await.map_err(|error| {
        let message = format!("Save restore {step} worker failed: {error}");
        append_log("ERROR", "save_restore", &message);
        message
    })?
}

#[tauri::command]
pub async fn preview_game_restore_cmd(
    app: AppHandle,
    path: PathBuf,
    target: PathBuf,
) -> Result<coldshelf_core::restore::extract::GameRestorePreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let start = Instant::now();
        let op_id = Uuid::new_v4();
        append_log(
            "INFO",
            "game_restore_preview",
            &format!("step=preview operation_id={op_id} status=started archive={path:?} target={target:?}"),
        );
        let reporter = TauriTaskProgressReporter::new(app, "game_restore_preview");
        let result = coldshelf_core::restore::extract::preview_game_restore_with_progress(
            &path,
            &target,
            None,
            Some(&reporter),
        )
        .map_err(|e| e.to_string());
        match &result {
            Ok(preview) => append_log(
                "INFO",
                "game_restore_preview",
                &format!(
                    "step=preview operation_id={op_id} status=completed elapsed_ms={} files={} conflicts={}",
                    start.elapsed().as_millis(),
                    preview.file_count,
                    preview.conflict_count
                ),
            ),
            Err(error) => append_log(
                "ERROR",
                "game_restore_preview",
                &format!(
                    "step=preview operation_id={op_id} status=failed elapsed_ms={} error={error:?}",
                    start.elapsed().as_millis()
                ),
            ),
        }
        result
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn discover_sibling_volumes_cmd(path: PathBuf) -> Result<coldshelf_core::restore::source::VolumeDiscoveryReport, String> {
    tauri::async_runtime::spawn_blocking(move || coldshelf_core::restore::source::discover_sibling_volumes(&path).map_err(|e| e.to_string()))
        .await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn restore_save_set_cmd(app: AppHandle, state: State<'_, AppState>, path: PathBuf, index: usize, target: PathBuf, expected_token: String) -> Result<coldshelf_core::restore::saves::SaveRestoreResult, String> {
    let base = state.base_dir();
    let details = format!("archive={path:?} set_index={index} target={target:?}");
    run_logged_save_step("restore", details, move || {
        let reporter = TauriTaskProgressReporter::new(app.clone(), "save_restore_action");
        reporter.emit_stage("restoring_saves", 0, 1, "");
        let _ = app.emit("coldshelf://restore-operations-changed", ());
        let result = coldshelf_core::restore::saves::restore_save_set_with_journal(&path, index, &target, &expected_token, &base)
            .map_err(|e| e.to_string());
        if result.is_ok() {
            reporter.emit_stage("restoring_saves", 1, 1, "");
        }
        let _ = app.emit("coldshelf://restore-operations-changed", ());
        result
    }, |result| format!("restored_files={} safety_copy={}", result.restored_files, result.safety_directory.is_some())).await
}

fn manual_app_id_for_title(title: &str) -> String {
    let slug: String = title
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    format!("manual-{}", slug.trim_matches('-'))
}

fn normalized_manual_path_key(path: &Path) -> String {
    let resolved = if path.exists() {
        std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    } else {
        std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
    };
    let mut normalized = resolved.to_string_lossy().replace('\\', "/");
    if let Some(stripped) = normalized.strip_prefix("//?/") {
        normalized = stripped.to_owned();
    }
    while normalized.len() > 1 && normalized.ends_with('/') {
        normalized.pop();
    }
    #[cfg(target_os = "windows")]
    {
        normalized.to_ascii_lowercase()
    }
    #[cfg(not(target_os = "windows"))]
    {
        normalized
    }
}

fn manual_game_spec_from_restore(
    manifest: &ArchiveManifest,
    destination_dir: &Path,
) -> ManualGameSpec {
    let title = {
        let trimmed = manifest.game.title.trim();
        if !trimmed.is_empty() {
            trimmed.to_owned()
        } else {
            destination_dir
                .file_name()
                .and_then(|name| name.to_str())
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .unwrap_or("Manual Game")
                .to_owned()
        }
    };
    let install_path =
        std::path::absolute(destination_dir).unwrap_or_else(|_| destination_dir.to_path_buf());
    let executable_rel_path = manifest
        .game
        .executable_rel_path
        .as_deref()
        .map(str::trim)
        .filter(|rel| !rel.is_empty())
        .map(str::to_owned);
    let version_tag = {
        let trimmed = manifest.game.build_version.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    };
    ManualGameSpec {
        title,
        install_path,
        executable_rel_path,
        version_tag,
    }
}

fn upsert_manual_game_spec(
    manual_games: &mut Vec<ManualGameSpec>,
    mut spec: ManualGameSpec,
    manifest_app_id: Option<&str>,
) {
    let target_path_key = normalized_manual_path_key(&spec.install_path);
    let target_title = spec.title.trim();
    let target_app_id = manual_app_id_for_title(target_title);
    let manifest_id = manifest_app_id.map(str::trim).filter(|id| !id.is_empty());

    let mut matched_indices = Vec::new();
    for (idx, existing) in manual_games.iter().enumerate() {
        let same_path = normalized_manual_path_key(&existing.install_path) == target_path_key;
        let same_title =
            !target_title.is_empty() && existing.title.trim().eq_ignore_ascii_case(target_title);
        let existing_app_id = manual_app_id_for_title(&existing.title);
        let same_app_id = existing_app_id != "manual-"
            && (existing_app_id == target_app_id
                || manifest_id.is_some_and(|id| existing_app_id.eq_ignore_ascii_case(id)));
        if same_path || same_title || same_app_id {
            matched_indices.push(idx);
        }
    }

    if let Some(&first_idx) = matched_indices.first() {
        if spec.executable_rel_path.is_none() {
            spec.executable_rel_path = manual_games[first_idx].executable_rel_path.clone();
        }
        if spec.version_tag.is_none() {
            spec.version_tag = manual_games[first_idx].version_tag.clone();
        }
        manual_games[first_idx] = spec;
        for &dup_idx in matched_indices.iter().skip(1).rev() {
            manual_games.remove(dup_idx);
        }
    } else {
        manual_games.push(spec);
    }
}

fn persist_restored_manual_game(
    state: &AppState,
    manifest: &ArchiveManifest,
    destination_dir: &Path,
) -> Result<ManualGameSpec, String> {
    let spec = manual_game_spec_from_restore(manifest, destination_dir);
    let mut updated = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    upsert_manual_game_spec(
        &mut updated.manual_games,
        spec.clone(),
        Some(&manifest.game.store_app_id),
    );
    state.persist_settings(updated)?;
    Ok(spec)
}

#[tauri::command]
pub fn start_restore_job(
    app: AppHandle,
    state: State<'_, AppState>,
    request: RestoreJobRequest,
) -> Result<JobStartedDto, String> {
    let journal_base = state.base_dir();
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
            "Spawning restore job job_id={} vol1='{}' dest='{}' verify={} strategy={:?}",
            jid,
            request.volume_one_path.display(),
            request.destination_dir.display(),
            request.verify_extracted_files,
            request.recovery_strategy
        ),
    );
    thread::spawn(move || {
        let _sleep_guard = crate::sleep_inhibitor::SleepInhibitor::acquire("restore_job");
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
            recovery_strategy: request.recovery_strategy,
        };
        let preloaded_manifest = inspect_volume(&opts.volume_one_path).ok();
        let _ = app.emit("coldshelf://restore-operations-changed", ());
        let res = restore_archive_with_recovery(
            &opts,
            Some(&journal_base),
            &provider,
            Some(&reporter),
            Some(&cancel),
            None,
            None,
        )
        .map_err(|err| err.to_string());
        let _ = app.emit("coldshelf://restore-operations-changed", ());
        remove_cancel_token(&app, &jid);
        match res {
            Ok(result) => {
                let app_state = app.state::<AppState>();
                if let Some(manifest) = preloaded_manifest
                    .as_ref()
                    .filter(|manifest| manifest.game.store == StoreKind::Manual)
                {
                    match persist_restored_manual_game(
                        &app_state,
                        manifest,
                        &result.destination_dir,
                    ) {
                        Ok(spec) => {
                            append_log(
                                "INFO",
                                "restore_job",
                                &format!(
                                    "Registered restored manual game title='{}' path='{}'",
                                    spec.title,
                                    spec.install_path.display()
                                ),
                            );
                        }
                        Err(err) => {
                            append_log(
                                "WARN",
                                "restore_job",
                                &format!(
                                    "Failed to register restored manual game title='{}': {}",
                                    manifest.game.title, err
                                ),
                            );
                            app_state.invalidate_scan_cache();
                        }
                    }
                } else {
                    app_state.invalidate_scan_cache();
                }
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

fn resolve_existing_restore_initial_dir(initial_dir: Option<PathBuf>) -> Option<PathBuf> {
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
pub async fn pick_restore_target_dir_cmd(
    initial_dir: Option<PathBuf>,
) -> Result<Option<String>, String> {
    let mut dialog = rfd::AsyncFileDialog::new();
    if let Some(dir) = resolve_existing_restore_initial_dir(initial_dir) {
        dialog = dialog.set_directory(dir);
    }
    let picked = dialog.pick_folder().await;
    Ok(picked.map(|h| h.path().to_string_lossy().into_owned()))
}

#[tauri::command]
pub async fn check_restore_target_writable_cmd(
    destination_dir: PathBuf,
) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || coldshelf_core::is_path_writable(&destination_dir))
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{AppSettings, CachedInstalledScan};
    use crate::watcher::WatcherControl;
    use coldshelf_core::{
        ArchiveSummary, GameMetadata, MediaPreset, Platform, StoreManifestFormat, StoreManifestRef,
        VolumeInfo,
    };
    use std::collections::{BTreeMap, HashMap};
    use std::sync::atomic::AtomicU64;
    use std::time::Instant;

    #[test]
    fn save_restore_diagnostics_record_success_and_failure_without_changing_results() {
        let entries = std::cell::RefCell::new(Vec::new());
        let log = |level: &str, source: &str, message: &str| {
            entries.borrow_mut().push((level.to_owned(), source.to_owned(), message.to_owned()));
        };
        let value = trace_save_step("preview", "set_index=0", || Ok(5), |count| format!("files={count}"), log).unwrap();
        assert_eq!(value, 5);
        let error = trace_save_step::<()>("restore", "set_index=0", || Err("Access denied (os error 5)".into()), |_| String::new(), log).unwrap_err();
        assert_eq!(error, "Access denied (os error 5)");
        let entries = entries.borrow();
        assert_eq!(entries.len(), 4);
        assert!(entries[0].2.contains("step=preview") && entries[0].2.contains("status=started"));
        assert!(entries[1].2.contains("status=completed") && entries[1].2.contains("files=5"));
        assert!(entries[2].2.contains("step=restore") && entries[2].2.contains("status=started"));
        assert_eq!(entries[3].0, "ERROR");
        assert!(entries[3].2.contains("status=failed") && entries[3].2.contains("os error 5"));
    }

    #[test]
    fn game_restore_preview_is_read_only_and_lists_existing_paths() {
        use coldshelf_core::{pack_archive, ArchiveJobOptions};
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("game");
        std::fs::create_dir_all(source.join("nested")).unwrap();
        std::fs::write(source.join("nested").join("game.bin"), b"new").unwrap();
        std::fs::write(source.join("other.bin"), b"new").unwrap();
        let game = coldshelf_core::GameEntry {
            title: "Test".into(), store: StoreKind::Manual, store_app_id: "test".into(),
            build_version: "1".into(), install_path: source.clone(), install_dir_name: "game".into(),
            executable_rel_path: None, size_bytes: 6, platform: Platform::current(),
        };
        let packed = pack_archive(&game, &ArchiveJobOptions {
            source_dir: source, output_dir: temp.path().join("archive"),
            media_preset: MediaPreset::SingleDrive, custom_volume_bytes: None, max_chunk_bytes: None,
            compression_level: 1, emit_iso: false, parity_redundancy_pct: None,
            extra_files: Vec::new(), extra_notes: Default::default(),
        }, None, None).unwrap();
        assert_eq!(
            checked_archive_key(&packed.output_paths[0], &packed.manifest.archive_id).unwrap(),
            std::fs::canonicalize(&packed.output_paths[0]).unwrap().to_str().unwrap()
        );
        assert!(checked_archive_key(&packed.output_paths[0], "other-archive").is_err());
        let catalog_path = temp.path().join("catalog.sqlite");
        let catalog = coldshelf_core::ColdShelfCatalog::open(&catalog_path).unwrap();
        let key = checked_archive_key(&packed.output_paths[0], &packed.manifest.archive_id).unwrap();
        catalog.remember_archive_location(&key, &packed.manifest.archive_id).unwrap();
        let remembered = remembered_locations(&catalog_path, &packed.manifest.archive_id, &[], chrono::Utc::now()).unwrap();
        assert!(matches!(remembered[0].status, RememberedLocationStatus::Matching));
        let moved = temp.path().join("temporarily-moved");
        std::fs::rename(&packed.output_paths[0], &moved).unwrap();
        let remembered = remembered_locations(&catalog_path, &packed.manifest.archive_id, &[], chrono::Utc::now()).unwrap();
        assert!(matches!(remembered[0].status, RememberedLocationStatus::Unavailable));
        std::fs::rename(&moved, &packed.output_paths[0]).unwrap();
        let manifest_path = packed.output_paths[0].join("coldshelf.toml");
        let original_manifest = std::fs::read(&manifest_path).unwrap();
        let mut other_manifest = packed.manifest.clone();
        other_manifest.archive_id = "different".into();
        std::fs::write(&manifest_path, other_manifest.to_toml_string().unwrap()).unwrap();
        let remembered = remembered_locations(&catalog_path, &packed.manifest.archive_id, &[], chrono::Utc::now()).unwrap();
        assert!(matches!(remembered[0].status, RememberedLocationStatus::Changed));
        std::fs::write(&manifest_path, original_manifest).unwrap();
        let target = temp.path().join("target");
        let preview = coldshelf_core::restore::extract::preview_game_restore(&packed.output_paths[0], &target).unwrap();
        assert_eq!(preview.file_count, 2);
        assert_eq!(preview.conflict_count, 0);
        assert!(!target.exists());
        std::fs::create_dir_all(target.join("nested")).unwrap();
        std::fs::write(target.join("nested").join("game.bin"), b"old").unwrap();
        std::fs::write(target.join("unrelated"), b"keep").unwrap();
        let preview = coldshelf_core::restore::extract::preview_game_restore(&packed.output_paths[0], &target).unwrap();
        assert_eq!(preview.conflicts, vec!["nested/game.bin"]);
        assert_eq!(preview.conflict_count, 1);
        assert_eq!(std::fs::read(target.join("nested").join("game.bin")).unwrap(), b"old");
        assert_eq!(std::fs::read(target.join("unrelated")).unwrap(), b"keep");
        assert!(coldshelf_core::restore::extract::preview_game_restore(&temp.path().join("missing"), &target).is_err());
        assert!(coldshelf_core::restore::extract::preview_game_restore(&packed.output_paths[0], Path::new("")).is_err());
        let blocked_target = temp.path().join("blocked");
        std::fs::create_dir(&blocked_target).unwrap();
        std::fs::write(blocked_target.join("nested"), b"not a directory").unwrap();
        assert!(coldshelf_core::restore::extract::preview_game_restore(&packed.output_paths[0], &blocked_target).is_err());
        let siblings = temp.path().join("siblings");
        let first = siblings.join("vol_001");
        let second = siblings.join("vol_002");
        let third = siblings.join("vol_003");
        for dir in [&first, &second, &third] { std::fs::create_dir_all(dir).unwrap(); }
        let mut manifest = packed.manifest.clone();
        manifest.volume.total = 3;
        std::fs::write(first.join("coldshelf.toml"), manifest.to_toml_string().unwrap()).unwrap();
        manifest.volume.index = 2;
        manifest.archive_id = "wrong-id".into();
        std::fs::write(second.join("coldshelf.toml"), manifest.to_toml_string().unwrap()).unwrap();
        manifest.volume.index = 3;
        manifest.archive_id = packed.manifest.archive_id.clone();
        std::fs::write(third.join("coldshelf.toml"), manifest.to_toml_string().unwrap()).unwrap();
        let discovery = coldshelf_core::restore::source::discover_sibling_volumes(&first).unwrap();
        assert_eq!(discovery.total, 3);
        assert_eq!(discovery.not_discovered, vec![2]);
        assert_eq!(discovery.issues.len(), 1);
        assert_eq!(discovery.issues[0].index, 2);
    }

    #[test]
    fn save_sets_and_offline_reports_enforce_archive_identity_and_copy_isolation() {
        use coldshelf_core::{pack_archive_with_saves, ArchiveJobOptions, GameEntry};

        let temp = tempfile::tempdir().unwrap();
        let game_a_dir = temp.path().join("game_a");
        let save_a_dir = temp.path().join("save_a");
        let game_b_dir = temp.path().join("game_b");
        let save_b_dir = temp.path().join("save_b");
        for dir in [&game_a_dir, &save_a_dir, &game_b_dir, &save_b_dir] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(game_a_dir.join("a.bin"), b"game-a").unwrap();
        std::fs::write(save_a_dir.join("slot1.sav"), b"save-a-1").unwrap();
        std::fs::write(game_b_dir.join("b.bin"), b"game-b").unwrap();
        std::fs::write(save_b_dir.join("slot2.sav"), b"save-b-2").unwrap();
        std::fs::write(save_b_dir.join("slot3.sav"), b"save-b-3").unwrap();

        let game_a = GameEntry {
            title: "Game A".into(),
            store: StoreKind::Manual,
            store_app_id: "manual-a".into(),
            build_version: "1".into(),
            install_path: game_a_dir.clone(),
            install_dir_name: "game_a".into(),
            executable_rel_path: None,
            size_bytes: 6,
            platform: Platform::current(),
        };
        let packed_a = pack_archive_with_saves(
            &game_a,
            &ArchiveJobOptions {
                source_dir: game_a_dir,
                output_dir: temp.path().join("archive_a"),
                media_preset: MediaPreset::SingleDrive,
                custom_volume_bytes: None,
                max_chunk_bytes: None,
                compression_level: 1,
                emit_iso: false,
                parity_redundancy_pct: None,
                extra_files: Vec::new(),
                extra_notes: Default::default(),
            },
            &[save_a_dir],
            None,
            None,
        )
        .unwrap();

        let game_b = GameEntry {
            title: "Game B".into(),
            store: StoreKind::Manual,
            store_app_id: "manual-b".into(),
            build_version: "2".into(),
            install_path: game_b_dir.clone(),
            install_dir_name: "game_b".into(),
            executable_rel_path: None,
            size_bytes: 6,
            platform: Platform::current(),
        };
        let packed_b = pack_archive_with_saves(
            &game_b,
            &ArchiveJobOptions {
                source_dir: game_b_dir,
                output_dir: temp.path().join("archive_b"),
                media_preset: MediaPreset::SingleDrive,
                custom_volume_bytes: None,
                max_chunk_bytes: None,
                compression_level: 1,
                emit_iso: false,
                parity_redundancy_pct: None,
                extra_files: Vec::new(),
                extra_notes: Default::default(),
            },
            &[save_b_dir],
            None,
            None,
        )
        .unwrap();

        let vol_a = &packed_a.output_paths[0];
        let vol_b = &packed_b.output_paths[0];
        let copy_a2 = temp.path().join("archive_a_copy2");
        for entry in walkdir::WalkDir::new(vol_a) {
            let entry = entry.unwrap();
            let dst = copy_a2.join(entry.path().strip_prefix(vol_a).unwrap());
            if entry.file_type().is_dir() {
                std::fs::create_dir_all(dst).unwrap();
            } else {
                std::fs::copy(entry.path(), dst).unwrap();
            }
        }

        // Offline-play attestations remain isolated between copies of the same archive_id at different paths.
        let catalog_path = temp.path().join("catalog.sqlite");
        let catalog = coldshelf_core::ColdShelfCatalog::open(&catalog_path).unwrap();
        let key_a1 = checked_archive_key(vol_a, &packed_a.manifest.archive_id).unwrap();
        let key_a2 = checked_archive_key(&copy_a2, &packed_a.manifest.archive_id).unwrap();
        catalog
            .record_offline_play_attestation(&key_a1, &packed_a.manifest.archive_id, chrono::Utc::now())
            .unwrap();
        assert!(catalog
            .last_offline_play_attestation(&key_a1, &packed_a.manifest.archive_id)
            .unwrap()
            .is_some());
        assert_eq!(
            catalog
                .last_offline_play_attestation(&key_a2, &packed_a.manifest.archive_id)
                .unwrap(),
            None
        );

        // Save-set lookup succeeds for Archive A, fails on mismatch if Archive B replaces the path,
        // and loads Archive B's save sets when queried with Archive B's ID.
        let sets_a = coldshelf_core::restore::saves::list_save_sets_for_archive(
            vol_a,
            Some(&packed_a.manifest.archive_id),
        )
        .unwrap();
        assert_eq!(sets_a.len(), 1);
        assert_eq!(sets_a[0].file_count, 1);

        let moved_a = temp.path().join("moved_a");
        std::fs::rename(vol_a, &moved_a).unwrap();
        std::fs::rename(vol_b, vol_a).unwrap();

        assert!(checked_archive_key(vol_a, &packed_a.manifest.archive_id).is_err());
        let mismatch_err = coldshelf_core::restore::saves::list_save_sets_for_archive(
            vol_a,
            Some(&packed_a.manifest.archive_id),
        )
        .unwrap_err();
        assert!(mismatch_err.to_string().contains("Archive changed"));

        let sets_b = coldshelf_core::restore::saves::list_save_sets_for_archive(
            vol_a,
            Some(&packed_b.manifest.archive_id),
        )
        .unwrap();
        assert_eq!(sets_b.len(), 1);
        assert_eq!(sets_b[0].file_count, 2);
    }

    #[test]
    fn verification_history_records_success_but_not_corrupted_attempts() {
        use coldshelf_core::{pack_archive, ArchiveJobOptions};
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("game");
        std::fs::create_dir(&source).unwrap();
        std::fs::write(source.join("game.bin"), vec![42; 8192]).unwrap();
        let game = coldshelf_core::GameEntry {
            title: "Test".into(),
            store: StoreKind::Manual,
            store_app_id: "test".into(),
            build_version: "1".into(),
            install_path: source.clone(),
            install_dir_name: "game".into(),
            executable_rel_path: None,
            size_bytes: 8192,
            platform: Platform::current(),
        };
        let packed = pack_archive(&game, &ArchiveJobOptions {
            source_dir: source,
            output_dir: temp.path().join("archive"),
            media_preset: MediaPreset::SingleDrive,
            custom_volume_bytes: None,
            max_chunk_bytes: None,
            compression_level: 1,
            emit_iso: false,
            parity_redundancy_pct: None,
            extra_files: Vec::new(),
            extra_notes: Default::default(),
        }, None, None).unwrap();
        let volume = &packed.output_paths[0];
        let catalog_path = temp.path().join("catalog.sqlite");
        let report = verify_and_record(volume, &catalog_path, None).unwrap();
        let key = std::fs::canonicalize(volume).unwrap().to_str().unwrap().to_owned();
        let catalog = coldshelf_core::ColdShelfCatalog::open(&catalog_path).unwrap();
        let recorded = catalog.last_archive_verification(&key, &report.archive_id).unwrap().unwrap();
        let copied = temp.path().join("copy");
        for entry in walkdir::WalkDir::new(volume) {
            let entry = entry.unwrap();
            let target = copied.join(entry.path().strip_prefix(volume).unwrap());
            if entry.file_type().is_dir() {
                std::fs::create_dir_all(target).unwrap();
            } else {
                std::fs::copy(entry.path(), target).unwrap();
            }
        }
        let copied_key = std::fs::canonicalize(&copied).unwrap().to_str().unwrap().to_owned();
        assert_eq!(catalog.last_archive_verification(&copied_key, &report.archive_id).unwrap(), None);
        let vault_root = temp.path().join("vault");
        let vault_game = vault_root.join("games").join("test");
        std::fs::create_dir_all(&vault_game).unwrap();
        std::fs::copy(volume.join("coldshelf.toml"), vault_game.join("coldshelf.toml")).unwrap();
        let now = chrono::Utc::now();
        let vault = coldshelf_core::vault::VaultManifest {
            spec_version: coldshelf_core::vault::VAULT_SPEC_VERSION.into(),
            vault_id: "vault".into(), vault_label: "Test".into(), created_at: now, updated_at: now,
            created_by: "test".into(),
            games: vec![coldshelf_core::vault::VaultGameRecord {
                archive_id: report.archive_id.clone(), title: "Test".into(), store: StoreKind::Manual,
                store_app_id: "test".into(), build_version: "1".into(), rel_dir: "games/test".into(),
                original_size_bytes: 8192, compressed_size_bytes: 1, archived_at: now,
            }],
        };
        coldshelf_core::vault::write_vault_manifest_atomic(&vault_root, &vault).unwrap();
        let locations = scan_registered_archive_locations(
            &[temp.path().to_path_buf(), copied.clone(), temp.path().join("offline")],
            &report.archive_id,
            &catalog_path,
        ).unwrap();
        assert_eq!(locations.copies.len(), 3);
        assert_eq!(locations.errors.len(), 1);
        assert!(locations.copies.iter().any(|item| item.path == vault_game.canonicalize().unwrap()));
        assert!(locations.copies.iter().find(|item| item.path == copied.canonicalize().unwrap()).unwrap().last_verified_at.is_none());
        assert!(locations.copies.iter().find(|item| item.path == volume.canonicalize().unwrap()).unwrap().last_verified_at.is_some());
        let mut escaping_vault = vault;
        escaping_vault.games[0].rel_dir = "../copy".into();
        coldshelf_core::vault::write_vault_manifest_atomic(&vault_root, &escaping_vault).unwrap();
        let unsafe_location = scan_registered_archive_locations(&[vault_root], &report.archive_id, &catalog_path).unwrap();
        assert!(unsafe_location.copies.is_empty());
        assert_eq!(unsafe_location.errors.len(), 1);
        assert_eq!(verify_and_record(&copied, &catalog_path, None).unwrap().archive_id, report.archive_id);
        assert!(catalog.last_archive_verification(&copied_key, &report.archive_id).unwrap().is_some());
        let invalid_parent = temp.path().join("not-a-directory");
        std::fs::write(&invalid_parent, b"file").unwrap();
        let error = verify_and_record(&copied, &invalid_parent.join("catalog.sqlite"), None).unwrap_err();
        assert!(error.contains("verification succeeded, but its history could not be saved"));
        std::fs::write(volume.join(&packed.manifest.volume.chunks[0].path), b"corrupted").unwrap();
        assert!(verify_and_record(volume, &catalog_path, None).is_err());
        assert_eq!(catalog.last_archive_verification(&key, &report.archive_id).unwrap(), Some(recorded));
    }

    #[test]
    fn disconnected_stale_sync_and_removable_copies_report_independent_status_without_remote_claims() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("game");
        let fixed_root = temp.path().join("fixed");
        let sync_archive = fixed_root.join("Nextcloud").join("ColdShelf").join("test");
        let usb_root = temp.path().join("usb");
        let usb_archive = usb_root.join("ColdShelf").join("test");
        let disconnected_archive = temp.path().join("offline_usb").join("ColdShelf").join("test");

        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("save.bin"), vec![42u8; 2048]).unwrap();
        std::fs::create_dir_all(&sync_archive).unwrap();
        std::fs::create_dir_all(&usb_archive).unwrap();
        std::fs::create_dir_all(&disconnected_archive).unwrap();

        let game = coldshelf_core::GameEntry {
            title: "Test".into(),
            store: StoreKind::Manual,
            store_app_id: "test".into(),
            build_version: "1".into(),
            install_path: source.clone(),
            install_dir_name: "game".into(),
            executable_rel_path: None,
            size_bytes: 2048,
            platform: Platform::current(),
        };
        let options = coldshelf_core::ArchiveJobOptions {
            source_dir: source,
            output_dir: sync_archive.clone(),
            media_preset: MediaPreset::SingleDrive,
            custom_volume_bytes: None,
            max_chunk_bytes: None,
            compression_level: 1,
            emit_iso: false,
            parity_redundancy_pct: None,
            extra_files: Vec::new(),
            extra_notes: BTreeMap::new(),
        };
        let packed = coldshelf_core::pack_archive(&game, &options, None, None).unwrap();
        for dest in [&usb_archive, &disconnected_archive] {
            for entry in walkdir::WalkDir::new(&sync_archive) {
                let entry = entry.unwrap();
                let target = dest.join(entry.path().strip_prefix(&sync_archive).unwrap());
                if entry.file_type().is_dir() {
                    std::fs::create_dir_all(target).unwrap();
                } else {
                    std::fs::copy(entry.path(), target).unwrap();
                }
            }
        }

        let catalog_path = temp.path().join("catalog.sqlite");
        let catalog = coldshelf_core::ColdShelfCatalog::open(&catalog_path).unwrap();
        let sync_key = checked_archive_key(&sync_archive, &packed.manifest.archive_id).unwrap();
        let usb_key = checked_archive_key(&usb_archive, &packed.manifest.archive_id).unwrap();
        let offline_key = checked_archive_key(&disconnected_archive, &packed.manifest.archive_id).unwrap();
        catalog
            .remember_archive_location(&sync_key, &packed.manifest.archive_id)
            .unwrap();
        catalog
            .remember_archive_location(&usb_key, &packed.manifest.archive_id)
            .unwrap();
        catalog
            .remember_archive_location(&offline_key, &packed.manifest.archive_id)
            .unwrap();

        let now = chrono::Utc::now();
        let stale_at = now - chrono::Duration::days(120);
        let fresh_at = now - chrono::Duration::days(2);
        catalog
            .record_archive_verification(&offline_key, &packed.manifest.archive_id, stale_at)
            .unwrap();
        catalog
            .record_archive_verification(&sync_key, &packed.manifest.archive_id, fresh_at)
            .unwrap();

        // Disconnect the offline drive and replace usb_archive with a different archive ID.
        std::fs::remove_dir_all(&disconnected_archive).unwrap();
        let mut altered = packed.manifest.clone();
        altered.archive_id = "other-archive-id".into();
        std::fs::write(
            usb_archive.join("coldshelf.toml"),
            altered.to_toml_string().unwrap(),
        )
        .unwrap();

        // Restore valid manifest on usb_archive? Keep usb_archive changed for remembered check,
        // and add a second valid USB volume for discovery.
        let valid_usb_root = temp.path().join("usb2");
        let valid_usb_archive = valid_usb_root.join("ColdShelf").join("test");
        std::fs::create_dir_all(&valid_usb_archive).unwrap();
        for entry in walkdir::WalkDir::new(&sync_archive) {
            let entry = entry.unwrap();
            let target = valid_usb_archive.join(entry.path().strip_prefix(&sync_archive).unwrap());
            if entry.file_type().is_dir() {
                std::fs::create_dir_all(target).unwrap();
            } else {
                std::fs::copy(entry.path(), target).unwrap();
            }
        }
        let valid_usb_manifest = inspect_volume(&valid_usb_archive).unwrap();

        let volumes = vec![
            coldshelf_core::ClassifiedStorageVolume {
                mount_path: fixed_root.canonicalize().unwrap().to_string_lossy().into_owned(),
                label: "Local Disk".into(),
                file_system: "NTFS".into(),
                bus_type: coldshelf_core::StorageBusType::Nvme,
                os_drive_type: coldshelf_core::OsDriveType::Fixed,
                is_removable_media: false,
                partition_class: coldshelf_core::PartitionClass::StandardData,
                free_bytes: 10_000_000_000,
                total_bytes: 50_000_000_000,
                eligibility: coldshelf_core::StorageEligibility::BlockedInternalFixed,
                eligibility_reason: "fixed".into(),
                manifest: None,
                manifests: Vec::new(),
                vault: None,
            },
            coldshelf_core::ClassifiedStorageVolume {
                mount_path: valid_usb_root.canonicalize().unwrap().to_string_lossy().into_owned(),
                label: "Shelf USB #2".into(),
                file_system: "exFAT".into(),
                bus_type: coldshelf_core::StorageBusType::Usb,
                os_drive_type: coldshelf_core::OsDriveType::Removable,
                is_removable_media: true,
                partition_class: coldshelf_core::PartitionClass::StandardData,
                free_bytes: 10_000_000_000,
                total_bytes: 32_000_000_000,
                eligibility: coldshelf_core::StorageEligibility::EligibleRemovable,
                eligibility_reason: "usb".into(),
                manifest: None,
                manifests: vec![coldshelf_core::ArchiveManifestSummary::from(&valid_usb_manifest)],
                vault: None,
            },
        ];

        // Notice ArchiveManifestSummary::from doesn't set archive_path; set it explicitly like probe_all does.
        let mut usb_summary = coldshelf_core::ArchiveManifestSummary::from(&valid_usb_manifest);
        usb_summary.archive_path = Some(valid_usb_archive.canonicalize().unwrap());
        let mut volumes = volumes;
        volumes[1].manifests = vec![usb_summary];

        let remembered =
            remembered_locations(&catalog_path, &packed.manifest.archive_id, &volumes, now).unwrap();
        assert_eq!(remembered.len(), 3);
        let offline_entry = remembered
            .iter()
            .find(|item| item.path == Path::new(&offline_key))
            .unwrap();
        assert_eq!(offline_entry.status, RememberedLocationStatus::Unavailable);
        assert_eq!(
            offline_entry.verification_status,
            coldshelf_core::CopyVerificationStatus::StaleHistorical
        );
        assert!(offline_entry.last_verified_at.is_some());
        assert!(!offline_entry.location.remote_verified);

        let changed_entry = remembered
            .iter()
            .find(|item| item.path == Path::new(&usb_key))
            .unwrap();
        assert_eq!(changed_entry.status, RememberedLocationStatus::Changed);

        let sync_entry = remembered
            .iter()
            .find(|item| item.path == Path::new(&sync_key))
            .unwrap();
        assert_eq!(sync_entry.status, RememberedLocationStatus::Matching);
        assert_eq!(
            sync_entry.verification_status,
            coldshelf_core::CopyVerificationStatus::VerifiedHistorical
        );
        assert_eq!(
            sync_entry.location.storage_kind,
            coldshelf_core::CopyStorageKind::LocalSyncFolder
        );
        assert_eq!(
            sync_entry.location.sync_provider.as_deref(),
            Some("Nextcloud / ownCloud")
        );
        assert!(!sync_entry.location.remote_verified);

        let scanned = scan_archive_copy_locations(
            &[fixed_root.join("Nextcloud")],
            &volumes,
            &packed.manifest.archive_id,
            &catalog_path,
            now,
        )
        .unwrap();
        assert_eq!(scanned.copies.len(), 2);
        assert_eq!(scanned.summary.total_copies, 2);
        assert_eq!(scanned.summary.distinct_mounted_volumes, 2);
        assert_eq!(scanned.summary.local_sync_folder_copies, 1);
        assert_eq!(scanned.summary.removable_device_copies, 1);
        assert_eq!(scanned.summary.same_volume_copies, 0);
        assert_eq!(scanned.summary.stale_or_unverified_copies, 1);
        assert!(!scanned.summary.remote_copy_verified);
    }

    fn test_app_state(root: &Path) -> AppState {
        AppState {
            settings: Mutex::new(AppSettings::default()),
            settings_path: root.join("settings.json"),
            catalog_path: root.join("catalog.sqlite"),
            cache_dir: root.join("cache"),
            cancel_tokens: Mutex::new(HashMap::new()),
            metadata_enrichment_running: Arc::new(AtomicBool::new(false)),
            metadata_enrichment_generation: Arc::new(AtomicU64::new(0)),
            installed_scan_cache: Mutex::new(Some(CachedInstalledScan {
                scanned_at: Instant::now(),
                entries: Vec::new(),
            })),
            watcher_control: Arc::new(WatcherControl::default()),
            quitting: Arc::new(AtomicBool::new(false)),
            activity_tracking_error: Arc::new(Mutex::new(None)),
            scheduled_backup_error: Arc::new(Mutex::new(None)),
            periodic_verification_running: Arc::new(AtomicBool::new(false)),
            periodic_verification_error: Arc::new(Mutex::new(None)),
            launch_restore_intent: Mutex::new(None),
        }
    }

    fn manual_manifest(
        title: &str,
        app_id: &str,
        executable_rel_path: Option<&str>,
        build_version: &str,
    ) -> ArchiveManifest {
        ArchiveManifest::new(
            Some("f47ac10b-58cc-4372-a567-0e02b2c3d479".to_owned()),
            GameMetadata {
                title: title.to_owned(),
                store: StoreKind::Manual,
                store_app_id: app_id.to_owned(),
                build_version: build_version.to_owned(),
                executable_rel_path: executable_rel_path.map(str::to_owned),
                original_install_dir: title.to_owned(),
                platform: Platform::Windows,
            },
            ArchiveSummary {
                original_size_bytes: 1024,
                compressed_size_bytes: 512,
                file_count: 1,
                compression_algo: "zstd".to_owned(),
                compression_level: 6,
                checksum_algo: "blake3".to_owned(),
                stream_blake3: "0".repeat(64),
                read_only: false,
            },
            VolumeInfo {
                index: 1,
                total: 1,
                media_preset: MediaPreset::SingleDrive,
                chunks: Vec::new(),
            },
            StoreManifestRef {
                format: StoreManifestFormat::ManualNone,
                snapshot_files: Vec::new(),
                metadata: BTreeMap::new(),
            },
        )
    }

    #[test]
    fn persist_restored_manual_game_inserts_updates_path_and_avoids_duplicates() {
        let root = std::env::temp_dir().join(format!("coldshelf-restore-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let state = test_app_state(&root);

        let first_dir = root.join("OldLocation").join("Chrono Quest");
        std::fs::create_dir_all(&first_dir).unwrap();
        let manifest_v1 = manual_manifest(
            "Chrono Quest",
            "manual-chrono-quest",
            Some("bin/ChronoQuest.exe"),
            "1.0.0",
        );

        let inserted = persist_restored_manual_game(&state, &manifest_v1, &first_dir).unwrap();
        assert_eq!(inserted.title, "Chrono Quest");
        assert_eq!(inserted.install_path, first_dir);
        assert_eq!(inserted.executable_rel_path.as_deref(), Some("bin/ChronoQuest.exe"));
        assert_eq!(inserted.version_tag.as_deref(), Some("1.0.0"));
        assert!(state.installed_scan_cache.lock().unwrap().is_none());

        // Restore the same game to a new destination folder with updated executable/version:
        // should update the existing entry instead of creating a duplicate.
        let second_dir = root.join("NewSSD").join("Chrono Quest");
        std::fs::create_dir_all(&second_dir).unwrap();
        let manifest_v2 = manual_manifest(
            "Chrono Quest",
            "manual-chrono-quest",
            Some("ChronoQuest_x64.exe"),
            "1.2.5",
        );

        let updated = persist_restored_manual_game(&state, &manifest_v2, &second_dir).unwrap();
        assert_eq!(updated.install_path, second_dir);

        let settings = state.settings.lock().unwrap().clone();
        assert_eq!(settings.manual_games.len(), 1);
        assert_eq!(settings.manual_games[0].install_path, second_dir);
        assert_eq!(
            settings.manual_games[0].executable_rel_path.as_deref(),
            Some("ChronoQuest_x64.exe")
        );
        assert_eq!(settings.manual_games[0].version_tag.as_deref(), Some("1.2.5"));

        let persisted: AppSettings =
            serde_json::from_str(&std::fs::read_to_string(&state.settings_path).unwrap()).unwrap();
        assert_eq!(persisted.manual_games.len(), 1);
        assert_eq!(persisted.manual_games[0].install_path, second_dir);

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn upsert_manual_game_spec_updates_by_normalized_path_and_deduplicates() {
        let root = std::env::temp_dir().join(format!("coldshelf-upsert-test-{}", Uuid::new_v4()));
        let game_dir = root.join("Games").join("Starlight");
        std::fs::create_dir_all(&game_dir).unwrap();

        let alt_path = PathBuf::from(format!("{}/", game_dir.to_string_lossy().replace('\\', "/")));
        let mut list = vec![
            ManualGameSpec {
                title: "Starlight Legacy".to_owned(),
                install_path: alt_path,
                executable_rel_path: Some("old.exe".to_owned()),
                version_tag: Some("0.9".to_owned()),
            },
            ManualGameSpec {
                title: "Starlight".to_owned(),
                install_path: root.join("Other").join("Starlight"),
                executable_rel_path: None,
                version_tag: None,
            },
        ];

        let manifest = manual_manifest("Starlight", "manual-starlight", None, "2.0");
        let spec = manual_game_spec_from_restore(&manifest, &game_dir);
        upsert_manual_game_spec(&mut list, spec, Some(&manifest.game.store_app_id));

        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "Starlight");
        assert_eq!(list[0].install_path, game_dir);
        // Preserves existing executable_rel_path when new manifest didn't specify one.
        assert_eq!(list[0].executable_rel_path.as_deref(), Some("old.exe"));
        assert_eq!(list[0].version_tag.as_deref(), Some("2.0"));

        std::fs::remove_dir_all(&root).unwrap();
    }
}
