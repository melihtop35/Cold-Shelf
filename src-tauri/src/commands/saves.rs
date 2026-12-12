use super::restore::run_logged_save_step;
use crate::state::AppState;
use coldshelf_core::cloud_conflict::CloudConflictContext;
use coldshelf_core::restore::saves::{SaveRestorePreview, SaveRestoreResult};
use coldshelf_core::save_backups::{
    create_original_save_backup_directory, create_save_backup_with_progress, delete_save_backup,
    list_save_backups, preview_save_backup_restore_with_context, restore_save_backup_with_journal,
    SaveBackupVersionSummary,
};
use coldshelf_core::{ColdShelfCatalog, GameEntry, VerifiedSaveLocation};
use std::path::PathBuf;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::{AppHandle, Emitter, State};

pub(crate) fn build_cloud_conflict_context(state: &AppState) -> CloudConflictContext {
    let (steam_roots, ubisoft_roots) = {
        let settings = state
            .settings
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (settings.steam_paths.clone(), settings.ubisoft_paths.clone())
    };
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let running_processes = sys
        .processes()
        .values()
        .map(|proc| proc.name().to_string_lossy().into_owned())
        .collect();
    CloudConflictContext {
        steam_roots,
        ubisoft_roots,
        cache_dir: Some(state.cache_dir.clone()),
        running_processes,
        use_default_roots: true,
        ..Default::default()
    }
}

fn resolve_backup_root(state: &AppState, override_root: Option<PathBuf>) -> PathBuf {
    override_root
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| state.effective_save_backups_dir())
}

#[tauri::command]
pub async fn default_save_backups_dir_cmd(state: State<'_, AppState>) -> Result<String, String> {
    Ok(state.default_save_backups_dir().to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn list_verified_save_locations_cmd(
    state: State<'_, AppState>,
    game_key: String,
) -> Result<Vec<VerifiedSaveLocation>, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog
            .list_verified_save_locations(&game_key)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn add_verified_save_location_cmd(
    state: State<'_, AppState>,
    game_key: String,
    path: PathBuf,
) -> Result<VerifiedSaveLocation, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog
            .save_verified_save_location(&game_key, &path)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn remove_verified_save_location_cmd(
    state: State<'_, AppState>,
    game_key: String,
    path: PathBuf,
) -> Result<bool, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog
            .remove_verified_save_location(&game_key, &path)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn create_save_backup_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    game: GameEntry,
    save_paths: Vec<PathBuf>,
    label: Option<String>,
    backup_root: Option<PathBuf>,
) -> Result<SaveBackupVersionSummary, String> {
    let root = resolve_backup_root(&state, backup_root);
    let details = format!(
        "game={}:{} root={root:?} sources={}",
        game.store.as_str(),
        game.store_app_id,
        save_paths.len()
    );
    run_logged_save_step(
        "backup_create",
        details,
        move || {
            let reporter = super::TauriTaskProgressReporter::new(app, "save_backup_action");
            create_save_backup_with_progress(&root, &game, &save_paths, label.as_deref(), Some(&reporter))
                .map_err(|e| e.to_string())
        },
        |summary| {
            format!(
                "backup_id={} files={} bytes={}",
                summary.backup_id, summary.total_files, summary.total_bytes
            )
        },
    )
    .await
}

#[tauri::command]
pub async fn list_save_backups_cmd(
    state: State<'_, AppState>,
    game_key: Option<String>,
    backup_root: Option<PathBuf>,
) -> Result<Vec<SaveBackupVersionSummary>, String> {
    let root = resolve_backup_root(&state, backup_root);
    tauri::async_runtime::spawn_blocking(move || {
        list_save_backups(&root, game_key.as_deref()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn create_original_save_backup_directory_cmd(
    backup_path: PathBuf,
    index: usize,
    expected_backup_id: String,
) -> Result<PathBuf, String> {
    let details = format!("backup={backup_path:?} set_index={index}");
    run_logged_save_step(
        "backup_prepare_directory",
        details,
        move || {
            create_original_save_backup_directory(&backup_path, index, &expected_backup_id)
                .map_err(|e| e.to_string())
        },
        |target| format!("target={target:?}"),
    )
    .await
}

#[tauri::command]
pub async fn preview_save_backup_restore_cmd(
    state: State<'_, AppState>,
    backup_path: PathBuf,
    index: usize,
    target: PathBuf,
) -> Result<SaveRestorePreview, String> {
    let cloud_ctx = build_cloud_conflict_context(&state);
    let details = format!("backup={backup_path:?} set_index={index} target={target:?}");
    run_logged_save_step(
        "backup_preview",
        details,
        move || {
            preview_save_backup_restore_with_context(&backup_path, index, &target, &cloud_ctx)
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

#[tauri::command]
pub async fn restore_save_backup_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    backup_path: PathBuf,
    index: usize,
    target: PathBuf,
    expected_token: String,
) -> Result<SaveRestoreResult, String> {
    let base = state.base_dir();
    let details = format!("backup={backup_path:?} set_index={index} target={target:?}");
    run_logged_save_step(
        "backup_restore",
        details,
        move || {
            let reporter = super::TauriTaskProgressReporter::new(app.clone(), "save_backup_action");
            reporter.emit_stage("restoring_saves", 0, 1, "");
            let _ = app.emit("coldshelf://restore-operations-changed", ());
            let result = restore_save_backup_with_journal(
                &backup_path,
                index,
                &target,
                &expected_token,
                &base,
            )
            .map_err(|e| e.to_string());
            if result.is_ok() {
                reporter.emit_stage("restoring_saves", 1, 1, "");
            }
            let _ = app.emit("coldshelf://restore-operations-changed", ());
            result
        },
        |result| {
            format!(
                "restored_files={} safety_copy={}",
                result.restored_files,
                result.safety_directory.is_some()
            )
        },
    )
    .await
}

#[tauri::command]
pub async fn delete_save_backup_cmd(
    state: State<'_, AppState>,
    backup_path: PathBuf,
    expected_backup_id: String,
    backup_root: Option<PathBuf>,
) -> Result<(), String> {
    let root = resolve_backup_root(&state, backup_root);
    let details = format!("backup={backup_path:?} backup_id={expected_backup_id}");
    run_logged_save_step(
        "backup_delete",
        details,
        move || delete_save_backup(&root, &backup_path, &expected_backup_id).map_err(|e| e.to_string()),
        |()| "deleted=true".to_owned(),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppSettings;
    use crate::watcher::WatcherControl;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, AtomicU64};
    use std::sync::{Arc, Mutex};
    use tempfile::tempdir;

    fn test_state(base: &std::path::Path, custom_backup_dir: Option<PathBuf>) -> AppState {
        let settings = AppSettings {
            save_backups_dir: custom_backup_dir,
            ..AppSettings::default()
        };
        AppState {
            settings: Mutex::new(settings),
            settings_path: base.join("settings.json"),
            catalog_path: base.join("catalog.sqlite"),
            cache_dir: base.join("cache"),
            cancel_tokens: Mutex::new(HashMap::new()),
            metadata_enrichment_running: Arc::new(AtomicBool::new(false)),
            metadata_enrichment_generation: Arc::new(AtomicU64::new(0)),
            installed_scan_cache: Mutex::new(None),
            watcher_control: Arc::new(WatcherControl::default()),
            quitting: Arc::new(AtomicBool::new(false)),
            activity_tracking_error: Arc::new(Mutex::new(None)),
            scheduled_backup_error: Arc::new(Mutex::new(None)),
            periodic_verification_running: Arc::new(AtomicBool::new(false)),
            periodic_verification_error: Arc::new(Mutex::new(None)),
            launch_restore_intent: Mutex::new(None),
        }
    }

    #[test]
    fn resolves_default_and_overridden_save_backup_roots() {
        let temp = tempdir().unwrap();
        let state = test_state(temp.path(), None);
        assert_eq!(state.default_save_backups_dir(), temp.path().join("save_backups"));
        assert_eq!(resolve_backup_root(&state, None), temp.path().join("save_backups"));

        let configured = temp.path().join("custom_saves");
        let state_with_setting = test_state(temp.path(), Some(configured.clone()));
        assert_eq!(resolve_backup_root(&state_with_setting, None), configured);

        let explicit = temp.path().join("override_saves");
        assert_eq!(
            resolve_backup_root(&state_with_setting, Some(explicit.clone())),
            explicit
        );
    }
}
