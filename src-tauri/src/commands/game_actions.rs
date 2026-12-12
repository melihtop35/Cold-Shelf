use crate::diagnostics::append_log;
use crate::state::AppState;
use coldshelf_core::{
    resolve_game_launch_action, spawn_game_launch_action, ColdShelfCatalog, GameActionLaunchResult,
    GameLaunchAction, ResolvedGameLaunchAction,
};
use std::path::PathBuf;
use std::time::Duration;
use tauri::State;

fn resolve_install_path_for_game(
    state: &AppState,
    game_key: &str,
    install_path: Option<String>,
) -> Option<PathBuf> {
    if let Some(raw) = install_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return Some(PathBuf::from(raw));
    }
    state
        .cached_installed_games(Duration::from_secs(u64::MAX))
        .and_then(|games| {
            games
                .into_iter()
                .find(|g| format!("{}:{}", g.store.as_str(), g.store_app_id) == game_key)
                .map(|g| g.install_path)
        })
}

fn apply_initial_dir(
    mut dialog: rfd::AsyncFileDialog,
    initial_dir: Option<&str>,
) -> rfd::AsyncFileDialog {
    if let Some(dir) = initial_dir.map(str::trim).filter(|s| !s.is_empty()) {
        let path = PathBuf::from(dir);
        if path.is_dir() {
            dialog = dialog.set_directory(path);
        } else if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
            dialog = dialog.set_directory(parent);
        }
    }
    dialog
}

fn prefer_relative_to_base(chosen: PathBuf, base_dir: Option<&str>) -> String {
    if let Some(base) = base_dir.map(str::trim).filter(|s| !s.is_empty()) {
        if let (Ok(root), Ok(canonical)) = (PathBuf::from(base).canonicalize(), chosen.canonicalize()) {
            if let Ok(rel) = canonical.strip_prefix(&root) {
                if !rel.as_os_str().is_empty() {
                    return rel.to_string_lossy().replace('\\', "/");
                }
            }
        }
    }
    chosen.to_string_lossy().to_string()
}

#[tauri::command]
pub fn list_game_launch_actions_cmd(
    state: State<'_, AppState>,
    game_key: String,
) -> Result<Vec<GameLaunchAction>, String> {
    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    catalog
        .list_game_launch_actions(&game_key)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_game_launch_action_cmd(
    state: State<'_, AppState>,
    action: GameLaunchAction,
) -> Result<Vec<GameLaunchAction>, String> {
    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    catalog
        .save_game_launch_action(&action)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_game_launch_action_cmd(
    state: State<'_, AppState>,
    game_key: String,
    action_id: String,
) -> Result<Vec<GameLaunchAction>, String> {
    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    catalog
        .delete_game_launch_action(&game_key, &action_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn preview_game_launch_action_cmd(
    state: State<'_, AppState>,
    game_key: String,
    action_id: String,
    install_path: Option<String>,
) -> Result<ResolvedGameLaunchAction, String> {
    let resolved_install = resolve_install_path_for_game(&state, &game_key, install_path);
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let action = catalog
            .get_game_launch_action(&game_key, &action_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("Alternative launch action '{action_id}' was not found."))?;
        resolve_game_launch_action(&action, resolved_install.as_deref()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn run_game_launch_action_cmd(
    state: State<'_, AppState>,
    game_key: String,
    action_id: String,
    install_path: Option<String>,
) -> Result<GameActionLaunchResult, String> {
    let resolved_install = resolve_install_path_for_game(&state, &game_key, install_path);
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let action = catalog
            .get_game_launch_action(&game_key, &action_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("Alternative launch action '{action_id}' was not found."))?;
        let resolved = match resolve_game_launch_action(&action, resolved_install.as_deref()) {
            Ok(resolved) => resolved,
            Err(err) => {
                append_log(
                    "WARN",
                    "game_actions",
                    &format!("Action resolution failed for {game_key}/{action_id}: {err}"),
                );
                return Err(err.to_string());
            }
        };
        match spawn_game_launch_action(&resolved) {
            Ok(result) => {
                append_log(
                    "INFO",
                    "game_actions",
                    &format!(
                        "Launched alternative action '{}/{}' (pid={}): {}",
                        game_key, result.action_id, result.pid, result.command_preview_placeholder()
                    ),
                );
                Ok(result)
            }
            Err(err) => {
                append_log(
                    "WARN",
                    "game_actions",
                    &format!("Action launch failed for {game_key}/{action_id}: {err}"),
                );
                Err(err.to_string())
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

trait LogSummaryExt {
    fn command_preview_placeholder(&self) -> String;
}

impl LogSummaryExt for GameActionLaunchResult {
    fn command_preview_placeholder(&self) -> String {
        format!(
            "{} (cwd={})",
            self.executable.display(),
            self.working_dir.display()
        )
    }
}

#[tauri::command]
pub async fn pick_game_action_executable_cmd(
    initial_dir: Option<String>,
) -> Result<Option<String>, String> {
    let mut dialog = rfd::AsyncFileDialog::new();
    #[cfg(target_os = "windows")]
    {
        dialog = dialog.add_filter("Executable", &["exe", "com"]);
    }
    dialog = apply_initial_dir(dialog, initial_dir.as_deref());
    Ok(dialog
        .pick_file()
        .await
        .map(|f| prefer_relative_to_base(f.path().to_path_buf(), initial_dir.as_deref())))
}

#[tauri::command]
pub async fn pick_game_action_working_dir_cmd(
    initial_dir: Option<String>,
) -> Result<Option<String>, String> {
    let dialog = apply_initial_dir(rfd::AsyncFileDialog::new(), initial_dir.as_deref());
    Ok(dialog
        .pick_folder()
        .await
        .map(|f| prefer_relative_to_base(f.path().to_path_buf(), initial_dir.as_deref())))
}
