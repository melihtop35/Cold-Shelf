pub mod activity_tracking;
pub mod application_backup;
pub mod application_restore;
pub mod auth_webview;
mod autostart;
pub mod commands;
pub mod diagnostics;
pub mod gamepad;
pub mod periodic_verification;
mod personal_artwork;
pub mod restore_journal;
pub mod scheduled_backup;
pub mod sleep_inhibitor;
pub mod state;
pub mod updater;
pub mod watcher;

use commands::ConfirmQuitActiveJobPayload;
use state::AppState;
use std::sync::atomic::Ordering;
use tauri::{
    menu::{MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager,
};

pub const TRAY_ID: &str = "coldshelf-tray";

pub(crate) fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    let app_state = app.state::<AppState>();
    app_state.watcher_control.set_visible(true);
    app_state.watcher_control.wake();
}

#[cfg(target_os = "linux")]
use std::{path::Path, process::Command};

#[cfg(target_os = "linux")]
const DEBIAN_PACKAGE_NAME: &str = "cold-shelf";

#[cfg(target_os = "linux")]
fn is_deb_installation() -> bool {
    Path::new("/etc/apt/sources.list.d/coldshelf.sources").is_file()
        || Command::new("dpkg")
            .args(["-s", DEBIAN_PACKAGE_NAME])
            .output()
            .is_ok_and(|output| output.status.success())
}

pub(crate) fn update_installation_kind_value() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else {
        #[cfg(target_os = "linux")]
        {
            if std::env::var_os("APPIMAGE").is_some() {
                return "appimage";
            }
            if is_deb_installation() {
                return "deb";
            }
        }
        "unsupported"
    }
}

#[tauri::command]
fn update_installation_kind() -> &'static str {
    update_installation_kind_value()
}

#[tauri::command]
fn set_window_visibility_cmd(state: tauri::State<'_, AppState>, visible: bool) {
    state.watcher_control.set_visible(visible);
}

#[tauri::command]
fn set_window_fullscreen_cmd(app: tauri::AppHandle, fullscreen: bool) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        window
            .set_fullscreen(fullscreen)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn install_deb_apt_update() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        if !is_deb_installation() {
            return Err(
                "APT updates are only supported for Debian package installations".to_owned(),
            );
        }
        let update_command =
            format!("apt-get update && apt-get install --only-upgrade -y {DEBIAN_PACKAGE_NAME}");
        let output = Command::new("pkexec")
            .args(["sh", "-c", &update_command])
            .output()
            .map_err(|error| format!("Could not start the privileged APT update: {error}"))?;
        if output.status.success() {
            Ok(())
        } else {
            let detail = String::from_utf8_lossy(&output.stderr);
            let detail = detail.trim();
            if detail.is_empty() {
                Err(format!(
                    "The privileged APT update failed with {}",
                    output.status
                ))
            } else {
                Err(format!("The privileged APT update failed: {detail}"))
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("APT updates are only supported on Linux".to_owned())
    }
}

#[tauri::command]
async fn latest_deb_update_version() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        if !is_deb_installation() {
            return Err(
                "Stable APT update checks are only supported for Debian package installations"
                    .to_owned(),
            );
        }

        let response = reqwest::get(
            "https://github.com/melihtop35/Cold-Shelf/releases/latest/download/latest.json",
        )
        .await
        .map_err(|error| format!("Could not check the stable update manifest: {error}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "Stable update check failed with HTTP {}",
                response.status()
            ));
        }
        let manifest: serde_json::Value = response
            .json()
            .await
            .map_err(|error| format!("Could not read the stable update manifest: {error}"))?;
        manifest
            .get("version")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| "The stable update manifest has no version".to_owned())
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("Stable APT update checks are only supported on Linux".to_owned())
    }
}

/// Launches the Tauri v2 desktop application.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let (instance_lock, _) = match application_restore::acquire(&AppState::default_base_dir()) {
        Ok(value) => value,
        Err(error) => {
            rfd::MessageDialog::new()
                .set_title("ColdShelf")
                .set_description(&error)
                .set_level(rfd::MessageLevel::Error)
                .show();
            return;
        }
    };
    let builder = tauri::Builder::default()
        .register_uri_scheme_protocol("coldshelf-sdk", |ctx, request| {
            let (status, content_type, body) =
                commands::themes::handle_sdk_protocol_request(ctx.app_handle(), request.uri().path());
            tauri::http::Response::builder()
                .status(status)
                .header("Content-Type", content_type)
                .header(
                    "Content-Security-Policy",
                    coldshelf_core::themes::SDK_IFRAME_CSP_HTTP,
                )
                .header("X-Content-Type-Options", "nosniff")
                .header("Cache-Control", "no-store")
                .body(body)
                .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
        })
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState::load())
        .manage(instance_lock)
        .setup(|app| {
            let log_dir = app.path().app_log_dir().ok();
            diagnostics::init_diagnostics(log_dir);
            let legacy_gog = app.state::<AppState>().settings.lock()
                .map(|settings| settings.linked_accounts.iter().any(|account|
                    account.store == coldshelf_core::StoreKind::Gog
                        && account.auth_mode.as_deref() == Some("oauth2")))
                .unwrap_or(false);
            if legacy_gog {
                if let Err(error) = coldshelf_core::accounts::remove_legacy_gog_token() {
                    diagnostics::append_log("ERROR", "gog_migration", &error.to_string());
                    if let Ok(mut settings) = app.state::<AppState>().settings.lock() {
                        if let Some(account) = settings.linked_accounts.iter_mut()
                            .find(|account| account.store == coldshelf_core::StoreKind::Gog) {
                            account.status_note = Some("Could not remove the old GOG credential; unlock the system keyring and try signing in again.".to_owned());
                        }
                    }
                }
            }
            let app_state = app.state::<AppState>();
            let catalog_path = app_state.catalog_path.clone();
            let watcher_control = std::sync::Arc::clone(&app_state.watcher_control);
            let mut tray_ready = false;
            if let Ok(open_item) =
                MenuItemBuilder::with_id("tray-open", "Open ColdShelf").build(app)
            {
                if let Ok(quit_item) =
                    MenuItemBuilder::with_id("tray-quit", "Quit ColdShelf").build(app)
                {
                    if let Ok(menu) = MenuBuilder::new(app)
                        .item(&open_item)
                        .separator()
                        .item(&quit_item)
                        .build()
                    {
                        let mut tray_builder = TrayIconBuilder::with_id(TRAY_ID)
                            .menu(&menu)
                            .tooltip("ColdShelf — Ready in background")
                            .show_menu_on_left_click(false)
                            .on_menu_event(|app, event| match event.id().as_ref() {
                                "tray-open" => show_main_window(app),
                                "tray-quit" => {
                                    let st = app.state::<AppState>();
                                    if st.has_active_jobs() {
                                        show_main_window(app);
                                        let _ = app.emit(
                                            "coldshelf://confirm-quit-active-job",
                                            ConfirmQuitActiveJobPayload {
                                                active_job_count: st.active_job_count(),
                                            },
                                        );
                                    } else {
                                        sleep_inhibitor::release_all_for_exit();
                                        st.quitting.store(true, Ordering::SeqCst);
                                        app.exit(0);
                                    }
                                }
                                _ => {}
                            })
                            .on_tray_icon_event(|tray, event| {
                                if let TrayIconEvent::Click {
                                    button: MouseButton::Left,
                                    button_state: MouseButtonState::Up,
                                    ..
                                } = event
                                {
                                    show_main_window(tray.app_handle());
                                }
                            });
                        if let Some(icon) = app.default_window_icon().cloned() {
                            tray_builder = tray_builder.icon(icon);
                        }
                        match tray_builder.build(app) {
                            Ok(_) => tray_ready = true,
                            Err(err) => diagnostics::append_log("WARN", "tray", &err.to_string()),
                        }
                    }
                }
            }
            if let Some(main_window) = app.get_webview_window("main") {
                if autostart::should_start_hidden(tray_ready, std::env::args_os()) {
                    if let Err(error) = main_window.hide() {
                        diagnostics::append_log("ERROR", "autostart", &error.to_string());
                    } else {
                        watcher_control.set_visible(false);
                    }
                }
                let focus_control = std::sync::Arc::clone(&watcher_control);
                let app_handle = app.handle().clone();
                let window_handle = main_window.clone();
                main_window.on_window_event(move |event| match event {
                    tauri::WindowEvent::Focused(true) => {
                        focus_control.set_visible(true);
                        focus_control.wake();
                    }
                    tauri::WindowEvent::CloseRequested { api, .. } => {
                        let st = app_handle.state::<AppState>();
                        let quitting = st.quitting.load(Ordering::SeqCst);
                        let run_in_background = st
                            .settings
                            .lock()
                            .map(|s| s.run_in_background)
                            .unwrap_or(true);
                        if !quitting {
                            if run_in_background {
                                api.prevent_close();
                                let _ = window_handle.hide();
                                focus_control.set_visible(false);
                            } else if st.has_active_jobs() {
                                api.prevent_close();
                                show_main_window(&app_handle);
                                let _ = app_handle.emit(
                                    "coldshelf://confirm-quit-active-job",
                                    ConfirmQuitActiveJobPayload {
                                        active_job_count: st.active_job_count(),
                                    },
                                );
                            }
                        }
                    }
                    _ => {}
                });
            }
            watcher::spawn_media_watcher(app.handle().clone(), catalog_path, std::sync::Arc::clone(&watcher_control));
            gamepad::spawn_gamepad_poller(app.handle().clone(), watcher_control);
            activity_tracking::spawn_activity_tracker(app.handle().clone());
            scheduled_backup::spawn(app.handle().clone());
            periodic_verification::spawn(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            update_installation_kind,
            updater::check_beta_update_cmd,
            updater::install_signed_beta_update_cmd,
            install_deb_apt_update,
            latest_deb_update_version,
            set_window_visibility_cmd,
            set_window_fullscreen_cmd,
            diagnostics::log_frontend_error_cmd,
            diagnostics::get_log_file_path_cmd,
            commands::get_app_info,
            commands::consume_launch_restore_intent_cmd,
            commands::relaunch_as_admin_cmd,
            commands::get_settings,
            commands::save_settings,
            autostart::get_autostart_cmd,
            autostart::set_autostart_cmd,
            commands::cancel_job,
            commands::cancel_active_jobs_and_quit,
            gamepad::get_native_gamepad_state_cmd,
            gamepad::trigger_gamepad_rumble_cmd,
            commands::library::scan_installed_games,
            commands::library::get_unified_library,
            commands::library::get_cached_grouped_library_cmd,
            commands::library::get_grouped_library_cmd,
            commands::library::get_local_activity_cmd,
            activity_tracking::get_activity_executable_cmd,
            activity_tracking::pick_activity_executable_cmd,
            activity_tracking::clear_activity_executable_cmd,
            activity_tracking::get_activity_tracking_config_cmd,
            activity_tracking::save_activity_tracking_config_cmd,
            activity_tracking::clear_activity_tracking_config_cmd,
            activity_tracking::pick_activity_relative_executable_cmd,
            application_backup::pick_application_backup_cmd,
            application_backup::create_application_backup_cmd,
            application_backup::inspect_application_backup_cmd,
            application_backup::rehearse_application_backup_cmd,
            application_restore::schedule_application_restore_cmd,
            application_restore::application_restore_result_cmd,
            application_restore::cancel_scheduled_application_restore_cmd,
            application_restore::scheduled_application_restore_cmd,
            application_restore::clear_application_restore_result_cmd,
            scheduled_backup::scheduled_backup_status_cmd,
            scheduled_backup::preview_scheduled_backup_retention_cmd,
            periodic_verification::get_periodic_verification_status_cmd,
            periodic_verification::run_periodic_verification_now_cmd,
            restore_journal::list_restore_operations_cmd,
            restore_journal::acknowledge_restore_operation_cmd,
            restore_journal::rollback_restore_operation_cmd,
            restore_journal::resume_restore_operation_cmd,
            commands::restore::list_save_sets_cmd,
            commands::restore::create_original_save_directory_cmd,
            commands::restore::preview_save_restore_cmd,
            commands::restore::preview_game_restore_cmd,
            commands::restore::get_offline_play_attestation_cmd,
            commands::restore::set_offline_play_attestation_cmd,
            commands::restore::list_remembered_archive_locations_cmd,
            commands::restore::remember_archive_location_cmd,
            commands::restore::forget_archive_location_cmd,
            commands::restore::discover_sibling_volumes_cmd,
            commands::restore::restore_save_set_cmd,
            commands::archive::discover_save_candidates_cmd,
            commands::archive::update_save_location_database_cmd,
            commands::saves::default_save_backups_dir_cmd,
            commands::saves::list_verified_save_locations_cmd,
            commands::saves::add_verified_save_location_cmd,
            commands::saves::remove_verified_save_location_cmd,
            commands::saves::create_save_backup_cmd,
            commands::saves::list_save_backups_cmd,
            commands::saves::create_original_save_backup_directory_cmd,
            commands::saves::preview_save_backup_restore_cmd,
            commands::saves::restore_save_backup_cmd,
            commands::saves::delete_save_backup_cmd,
            commands::library::reconcile_personal_game_group_cmd,
            commands::library::save_personal_game_group_cmd,
            commands::library::personal_game_history_cmd,
            commands::library::patch_personal_game_groups_cmd,
            commands::library::unmerge_duplicate_copy_cmd,
            commands::library::reset_dedup_exclusions_cmd,
            commands::library::list_dedup_exclusions_cmd,
            commands::library::add_manual_game,
            commands::launcher::open_game_in_store_cmd,
            commands::launcher::open_restore_launch_uri_cmd,
            commands::game_actions::list_game_launch_actions_cmd,
            commands::game_actions::save_game_launch_action_cmd,
            commands::game_actions::delete_game_launch_action_cmd,
            commands::game_actions::preview_game_launch_action_cmd,
            commands::game_actions::run_game_launch_action_cmd,
            commands::game_actions::pick_game_action_executable_cmd,
            commands::game_actions::pick_game_action_working_dir_cmd,
            commands::themes::pick_theme_import_cmd,
            commands::themes::export_theme_cmd,
            commands::themes::pick_theme_package_import_cmd,
            commands::themes::install_theme_package_cmd,
            commands::themes::uninstall_theme_package_cmd,
            commands::themes::load_theme_package_runtime_cmd,
            commands::themes::export_theme_sdk_starter_cmd,
            commands::themes::remove_trusted_theme_key_cmd,
            commands::emulators::list_emulator_presets_cmd,
            commands::emulators::preview_emulator_profile_scan_cmd,
            commands::emulators::pick_emulator_executable_cmd,
            commands::emulators::pick_emulator_core_cmd,
            commands::emulators::pick_emulator_rom_file_cmd,
            commands::emulators::get_emulator_game_config_cmd,
            commands::emulators::save_emulator_game_config_cmd,
            commands::emulators::clear_emulator_game_config_cmd,
            commands::emulators::preview_emulator_launch_cmd,
            commands::library::get_catalog_stats_cmd,
            commands::library::start_metadata_enrichment_cmd,
            commands::library::clear_metadata_cache_cmd,
            commands::library::get_game_metadata_cmd,
            commands::library::resolve_single_game_metadata_cmd,
            commands::library::search_metadata_candidates_cmd,
            commands::library::apply_metadata_match_cmd,
            commands::storage::advise_media_cmd,
            commands::storage::recommend_best_fit_cmd,
            commands::storage::list_storage_devices,
            commands::storage::inspect_archive_folder_cmd,
            commands::storage::archive_available_cmd,
            commands::storage::delete_shelf_archive_cmd,
            commands::storage::delete_archive_from_storage_cmd,
            commands::storage::inspect_coldshelf_media,
            commands::storage::scan_shelf_health_cmd,
            commands::storage::repair_shelf_volume_cmd,
            commands::archive::start_archive_job,
            commands::archive::preview_sync_back_cmd,
            commands::archive::run_sync_back_cmd,
            commands::archive::pick_archive_output_dir_cmd,
            commands::archive::suggest_archive_output_dir_cmd,
            commands::archive::pick_archive_extra_files_cmd,
            commands::archive::pick_archive_extra_folder_cmd,
            commands::archive::inspect_archive_extra_paths_cmd,
            commands::restore::verify_archive_cmd,
            commands::restore::last_archive_verification_cmd,
            commands::restore::find_archive_copies_cmd,
            commands::restore::start_restore_job,
            commands::restore::confirm_volume_swap,
            commands::restore::list_archive_extras_cmd,
            commands::restore::read_archive_extra_preview_cmd,
            commands::restore::resolve_restore_target_cmd,
            commands::restore::pick_restore_target_dir_cmd,
            commands::restore::check_restore_target_writable_cmd,
            commands::accounts::get_linked_accounts,
            commands::accounts::get_steam_game_activity_cmd,
            commands::accounts::get_store_game_activity_cmd,
            commands::accounts::get_oauth_urls,
            commands::accounts::start_store_webview_login_cmd,
            commands::accounts::link_steam_account,
            commands::accounts::link_epic_account,
            commands::accounts::link_playstation_npsso_cmd,
            commands::accounts::sync_single_account_cmd,
            commands::accounts::sync_all_accounts,
            commands::accounts::unlink_account,
            commands::media::save_steamgriddb_key,
            commands::media::has_steamgriddb_key_cmd,
            commands::media::fetch_game_artwork_cmd,
            commands::media::generate_case_pdf_cmd,
            commands::media::default_print_output_dir_cmd,
            commands::media::next_catalog_number_cmd,
            commands::media::extract_box_art_palette_cmd,
            commands::media::generate_qr_matrix_cmd,
            commands::media::save_print_design_cmd,
            commands::media::list_saved_print_designs_cmd,
            commands::media::delete_print_design_cmd,
            commands::media::export_box_art_pdf_cmd,
            commands::media::open_path_in_os_cmd,
            commands::media::reveal_path_in_folder_cmd,
            commands::media::read_local_image_data_url_cmd,
            commands::media::upload_personal_artwork_cmd,
            commands::media::fetch_game_media_gallery_cmd,
            commands::media::fetch_console_screenshots_cmd,
            commands::media::cache_remote_media_asset_cmd,
            commands::media::save_uploaded_media_asset_cmd,
            commands::media::set_game_artwork_slot_cmd,
            commands::media::save_studio_snapshot_png_cmd,
            commands::media::export_case_stl_cmd,
            commands::media::build_printable_case_cmd,
            commands::media::build_box_art_scene_cmd,
            commands::media::get_physical_specs_cmd,
            commands::media::open_external_url_cmd,
            commands::media::export_design_share_code_cmd,
            commands::media::import_design_share_code_cmd,
            commands::media::export_design_csbox_cmd,
            commands::media::import_design_csbox_cmd,
            commands::vault::plan_vault_bundles_cmd,
            commands::vault::start_vault_archive_job,
            commands::vault::inspect_coldshelf_vault_cmd,
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        diagnostics::append_log("FATAL", "tauri_run", &err.to_string());
        eprintln!("ColdShelf application error: {err}");
    }
}
