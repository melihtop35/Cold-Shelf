use crate::state::AppState;
use coldshelf_core::{
    list_emulator_presets, preview_emulator_profile_scan, resolve_emulator_launch,
    scan_emulator_profiles, ColdShelfCatalog, EmulatorGameLaunchOverride, EmulatorPreset,
    EmulatorProfile, EmulatorProfileScanPreview, Platform, ResolvedEmulatorLaunch,
};
use std::path::PathBuf;
use tauri::State;

#[tauri::command]
pub fn list_emulator_presets_cmd() -> Vec<EmulatorPreset> {
    list_emulator_presets()
}

#[tauri::command]
pub async fn preview_emulator_profile_scan_cmd(
    profile: EmulatorProfile,
) -> Result<EmulatorProfileScanPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        Ok(preview_emulator_profile_scan(&profile, Platform::current()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn pick_emulator_executable_cmd(
    initial_dir: Option<String>,
) -> Result<Option<String>, String> {
    let mut dialog = rfd::AsyncFileDialog::new();
    #[cfg(target_os = "windows")]
    {
        dialog = dialog.add_filter("Executable", &["exe"]);
    }
    if let Some(dir) = initial_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let path = PathBuf::from(dir);
        if path.is_dir() {
            dialog = dialog.set_directory(path);
        } else if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
            dialog = dialog.set_directory(parent);
        }
    }
    Ok(dialog
        .pick_file()
        .await
        .map(|f| f.path().to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn pick_emulator_core_cmd(initial_dir: Option<String>) -> Result<Option<String>, String> {
    let mut dialog = rfd::AsyncFileDialog::new();
    #[cfg(target_os = "windows")]
    {
        dialog = dialog.add_filter("libretro Core", &["dll"]);
    }
    #[cfg(target_os = "macos")]
    {
        dialog = dialog.add_filter("libretro Core", &["dylib"]);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        dialog = dialog.add_filter("libretro Core", &["so"]);
    }
    if let Some(dir) = initial_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let path = PathBuf::from(dir);
        if path.is_dir() {
            dialog = dialog.set_directory(path);
        } else if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
            dialog = dialog.set_directory(parent);
        }
    }
    Ok(dialog
        .pick_file()
        .await
        .map(|f| f.path().to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn pick_emulator_rom_file_cmd(
    initial_dir: Option<String>,
) -> Result<Option<String>, String> {
    let mut dialog = rfd::AsyncFileDialog::new();
    if let Some(dir) = initial_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let path = PathBuf::from(dir);
        if path.is_dir() {
            dialog = dialog.set_directory(path);
        } else if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
            dialog = dialog.set_directory(parent);
        }
    }
    Ok(dialog
        .pick_file()
        .await
        .map(|f| f.path().to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn get_emulator_game_config_cmd(
    state: State<'_, AppState>,
    game_key: String,
) -> Result<Option<EmulatorGameLaunchOverride>, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog
            .get_emulator_game_config(&game_key)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn save_emulator_game_config_cmd(
    state: State<'_, AppState>,
    config: EmulatorGameLaunchOverride,
) -> Result<EmulatorGameLaunchOverride, String> {
    config.validate()?;
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog
            .upsert_emulator_game_config(&config)
            .map_err(|e| e.to_string())?;
        Ok(config)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn clear_emulator_game_config_cmd(
    state: State<'_, AppState>,
    game_key: String,
) -> Result<bool, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog
            .delete_emulator_game_config(&game_key)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn preview_emulator_launch_cmd(
    state: State<'_, AppState>,
    game_key: String,
    install_path: Option<String>,
    draft_override: Option<EmulatorGameLaunchOverride>,
) -> Result<ResolvedEmulatorLaunch, String> {
    let profiles = state
        .settings
        .lock()
        .map_err(|e| e.to_string())?
        .emulator_profiles
        .clone();
    let catalog_path = state.catalog_path.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let store_app_id = game_key
            .strip_prefix("manual:")
            .ok_or_else(|| "Only emulator-managed entries support emulator launch preview.".to_owned())?;
        let discovered = scan_emulator_profiles(&profiles);
        let hit = discovered
            .into_iter()
            .find(|d| d.entry.store_app_id == store_app_id);

        let saved_override = if draft_override.is_some() {
            None
        } else {
            let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
            catalog
                .get_emulator_game_config(&game_key)
                .map_err(|e| e.to_string())?
        };
        let active_override = draft_override.or(saved_override);

        let default_profile_id = hit
            .as_ref()
            .map(|h| h.info.profile_id.clone())
            .or_else(|| {
                active_override
                    .as_ref()
                    .and_then(|ov| ov.profile_id.clone())
            })
            .ok_or_else(|| "No emulator profile matches this game.".to_owned())?;

        let rom_path = hit
            .as_ref()
            .map(|h| h.info.rom_path.clone())
            .or_else(|| install_path.map(PathBuf::from))
            .ok_or_else(|| "ROM path is unavailable for this game.".to_owned())?;

        resolve_emulator_launch(
            &profiles,
            &default_profile_id,
            &rom_path,
            active_override.as_ref(),
            Platform::current(),
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
