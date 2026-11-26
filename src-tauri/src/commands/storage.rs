use crate::watcher::collect_storage_devices;
use coldshelf_core::{
    advise_media, inspect_volume, list_classified_storage_volumes, recommend_best_fit_device,
    repair_shelf_volume, scan_shelf_health, ArchiveManifest, BestFitRecommendation,
    ClassifiedStorageVolume, MediaAdvisorReport, ShelfHealthReport, ShelfRepairReport,
};
use std::path::PathBuf;

#[tauri::command]
pub fn advise_media_cmd(
    game_path: PathBuf,
    compression_level: i32,
) -> Result<MediaAdvisorReport, String> {
    advise_media(&game_path, compression_level).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn recommend_best_fit_cmd(
    game_path: PathBuf,
    compression_level: i32,
) -> Result<BestFitRecommendation, String> {
    let advisor = advise_media(&game_path, compression_level).map_err(|e| e.to_string())?;
    let volumes = list_classified_storage_volumes();
    Ok(recommend_best_fit_device(advisor, &volumes))
}

#[tauri::command]
pub fn list_storage_devices() -> Vec<ClassifiedStorageVolume> {
    collect_storage_devices()
}

#[tauri::command]
pub fn inspect_coldshelf_media(path: PathBuf) -> Result<ArchiveManifest, String> {
    inspect_volume(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn scan_shelf_health_cmd(volume_dir: PathBuf) -> Result<ShelfHealthReport, String> {
    scan_shelf_health(&volume_dir).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn repair_shelf_volume_cmd(volume_dir: PathBuf) -> Result<ShelfRepairReport, String> {
    repair_shelf_volume(&volume_dir).map_err(|e| e.to_string())
}
