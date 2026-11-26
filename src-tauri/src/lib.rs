mod commands;
mod state;
mod watcher;

use state::AppState;

/// Launches the Tauri v2 desktop application.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState::load())
        .setup(|app| {
            watcher::spawn_media_watcher(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::get_settings,
            commands::save_settings,
            commands::scan_installed_games,
            commands::add_manual_game,
            commands::advise_media_cmd,
            commands::list_storage_devices,
            commands::inspect_coldshelf_media,
            commands::verify_archive_cmd,
            commands::start_archive_job,
            commands::start_restore_job,
            commands::confirm_volume_swap,
            commands::cancel_job,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ColdShelf Tauri application");
}
