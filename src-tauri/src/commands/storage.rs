use crate::watcher::collect_storage_devices;
use coldshelf_core::{
    advise_media, inspect_volume, list_classified_storage_volumes, recommend_best_fit_device,
    repair_shelf_volume, scan_shelf_health, ArchiveManifest, BestFitRecommendation,
    ClassifiedStorageVolume, MediaAdvisorReport, ShelfHealthReport, ShelfRepairReport,
};
use std::path::PathBuf;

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
    game_path: PathBuf,
    compression_level: i32,
) -> Result<BestFitRecommendation, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let advisor = advise_media(&game_path, compression_level).map_err(|e| e.to_string())?;
        let volumes = list_classified_storage_volumes();
        Ok(recommend_best_fit_device(advisor, &volumes))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_storage_devices() -> Result<Vec<ClassifiedStorageVolume>, String> {
    tauri::async_runtime::spawn_blocking(collect_storage_devices)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn inspect_coldshelf_media(path: PathBuf) -> Result<ArchiveManifest, String> {
    tauri::async_runtime::spawn_blocking(move || inspect_volume(&path))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn scan_shelf_health_cmd(volume_dir: PathBuf) -> Result<ShelfHealthReport, String> {
    tauri::async_runtime::spawn_blocking(move || scan_shelf_health(&volume_dir))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn repair_shelf_volume_cmd(volume_dir: PathBuf) -> Result<ShelfRepairReport, String> {
    tauri::async_runtime::spawn_blocking(move || repair_shelf_volume(&volume_dir))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}
