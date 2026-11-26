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
            commands::get_unified_library,
            commands::add_manual_game,
            commands::advise_media_cmd,
            commands::recommend_best_fit_cmd,
            commands::list_storage_devices,
            commands::inspect_coldshelf_media,
            commands::verify_archive_cmd,
            commands::start_archive_job,
            commands::start_restore_job,
            commands::confirm_volume_swap,
            commands::cancel_job,
            commands::get_linked_accounts,
            commands::get_oauth_urls,
            commands::link_steam_account,
            commands::link_gog_account,
            commands::link_epic_account,
            commands::sync_amazon_library,
            commands::sync_all_accounts,
            commands::unlink_account,
            commands::save_steamgriddb_key,
            commands::has_steamgriddb_key_cmd,
            commands::fetch_game_artwork_cmd,
            commands::generate_case_pdf_cmd,
            commands::preview_sync_back_cmd,
            commands::run_sync_back_cmd,
            commands::scan_shelf_health_cmd,
            commands::repair_shelf_volume_cmd,
            commands::get_catalog_stats_cmd,
            commands::list_archive_extras_cmd,
            commands::read_archive_extra_preview_cmd,
            commands::read_local_image_data_url_cmd,
            commands::plan_vault_bundles_cmd,
            commands::start_vault_archive_job,
            commands::inspect_coldshelf_vault_cmd,
            commands::start_metadata_enrichment_cmd,
            commands::get_game_metadata_cmd,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ColdShelf Tauri application");
}
