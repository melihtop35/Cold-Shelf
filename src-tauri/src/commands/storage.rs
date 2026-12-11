use super::TauriTaskProgressReporter;
use crate::state::AppState;
use crate::watcher::collect_storage_devices;
use coldshelf_core::{
    advise_media, advise_media_with_progress, assert_eligible_archive_target,
    delete_archive_from_storage_with_progress, delete_shelf_archive_with_progress, inspect_volume,
    list_classified_storage_volumes, recommend_best_fit_device,
    reconcile_shelf_with_archive_folders, repair_shelf_volume_with_progress,
    scan_shelf_health_with_progress, ArchiveManifest, BestFitRecommendation,
    ClassifiedStorageVolume, ColdShelfCatalog, DeleteShelfArchiveResult, MediaAdvisorReport,
    ShelfHealthReport, ShelfRepairReport,
};
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub async fn inspect_archive_folder_cmd(path: PathBuf) -> Result<ClassifiedStorageVolume, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if !path.is_dir() {
            return Err(format!("Archive folder is not available: {}", path.display()));
        }
        let mut volume = assert_eligible_archive_target(&path).map_err(|e| e.to_string())?;
        volume.mount_path = coldshelf_core::storage::resolve_archive_path(&path)
            .map_err(|e| e.to_string())?.to_string_lossy().into_owned();
        Ok(volume)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn archive_available_cmd(path: PathBuf) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("iso")) {
            path.try_exists().map_err(|e| e.to_string())
        } else {
            match std::fs::File::open(path.join("coldshelf.toml")) {
                Ok(_) => Ok(true),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
                Err(err) => Err(err.to_string()),
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn advise_media_cmd(
    game_path: PathBuf,
    compression_level: i32,
) -> Result<MediaAdvisorReport, String> {
    tauri::async_runtime::spawn_blocking(move || advise_media(&game_path, compression_level))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn recommend_best_fit_cmd(
    app: AppHandle,
    game_path: PathBuf,
    compression_level: i32,
) -> Result<BestFitRecommendation, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let reporter = TauriTaskProgressReporter::new(app, "advise_media");
        let advisor = advise_media_with_progress(&game_path, compression_level, Some(&reporter))
            .map_err(|e| e.to_string())?;
        let volumes = list_classified_storage_volumes();
        Ok(recommend_best_fit_device(advisor, &volumes))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_storage_devices(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<ClassifiedStorageVolume>, String> {
    let catalog_path = state.catalog_path.clone();
    let folders = state.settings.lock().map_err(|e| e.to_string())?.archive_folders.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let volumes = collect_storage_devices();
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let reconciled = reconcile_shelf_with_archive_folders(&catalog, &volumes, &folders)
            .map_err(|e| e.to_string())?;
        if reconciled.has_changes() {
            let _ = app.emit("coldshelf://shelf-reconciled", &reconciled);
            if !reconciled.pruned_archive_ids.is_empty() {
                return Ok(collect_storage_devices());
            }
        }
        Ok(volumes)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn delete_shelf_archive_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    archive_id: String,
    delete_files_on_storage: bool,
) -> Result<DeleteShelfArchiveResult, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let reporter = TauriTaskProgressReporter::new(app, "delete_archive");
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let volumes = if delete_files_on_storage {
            reporter.emit_stage("checking_storage", 0, 0, "");
            list_classified_storage_volumes()
        } else {
            Vec::new()
        };
        delete_shelf_archive_with_progress(
            &catalog,
            &archive_id,
            delete_files_on_storage,
            &volumes,
            Some(&reporter),
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn delete_archive_from_storage_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    archive_path: PathBuf,
    archive_id: Option<String>,
) -> Result<DeleteShelfArchiveResult, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let reporter = TauriTaskProgressReporter::new(app, "delete_archive");
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        reporter.emit_stage("checking_storage", 0, 0, "");
        let volumes = list_classified_storage_volumes();
        delete_archive_from_storage_with_progress(
            &catalog,
            &archive_path,
            archive_id.as_deref(),
            &volumes,
            Some(&reporter),
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn inspect_coldshelf_media(path: PathBuf) -> Result<ArchiveManifest, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let start = std::time::Instant::now();
        crate::diagnostics::append_log(
            "INFO",
            "inspect_media",
            &format!("step=inspect status=started path={path:?}"),
        );
        let result = inspect_volume(&path).map_err(|e| e.to_string());
        match &result {
            Ok(manifest) => crate::diagnostics::append_log(
                "INFO",
                "inspect_media",
                &format!(
                    "step=inspect status=completed elapsed_ms={} title={:?} vol={}/{}",
                    start.elapsed().as_millis(),
                    manifest.game.title,
                    manifest.volume.index,
                    manifest.volume.total
                ),
            ),
            Err(error) => crate::diagnostics::append_log(
                "ERROR",
                "inspect_media",
                &format!(
                    "step=inspect status=failed elapsed_ms={} error={error:?}",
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
pub async fn scan_shelf_health_cmd(
    app: AppHandle,
    volume_dir: PathBuf,
) -> Result<ShelfHealthReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let reporter = TauriTaskProgressReporter::new(app, "scan_health");
        scan_shelf_health_with_progress(&volume_dir, Some(&reporter))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn repair_shelf_volume_cmd(
    app: AppHandle,
    volume_dir: PathBuf,
) -> Result<ShelfRepairReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _sleep_guard = crate::sleep_inhibitor::SleepInhibitor::acquire("repair_shelf_volume");
        let reporter = TauriTaskProgressReporter::new(app, "repair_volume");
        repair_shelf_volume_with_progress(&volume_dir, Some(&reporter))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}
