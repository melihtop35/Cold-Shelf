use crate::auth_webview;
use crate::commands::library::trigger_background_metadata_enrichment;
use crate::state::AppState;
use coldshelf_core::accounts;
use coldshelf_core::{ColdShelfCatalog, LinkedAccountInfo, OAuthConfigUrls, StoreKind};
use tauri::{AppHandle, State};

#[tauri::command]
pub fn get_linked_accounts(state: State<'_, AppState>) -> Result<Vec<LinkedAccountInfo>, String> {
    state
        .settings
        .lock()
        .map(|s| s.linked_accounts.clone())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_oauth_urls() -> OAuthConfigUrls {
    accounts::get_oauth_urls()
}

#[tauri::command]
pub fn start_store_webview_login_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    store: StoreKind,
) -> Result<(), String> {
    auth_webview::open_store_login_webview(&app, &state, store)
}

#[tauri::command]
pub fn link_steam_account(
    app: AppHandle,
    state: State<'_, AppState>,
    steam_id64: String,
    api_key: String,
) -> Result<LinkedAccountInfo, String> {
    let mut catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    let (info, _) =
        accounts::link_steam_account(&mut catalog, &steam_id64, &api_key).map_err(|e| e.to_string())?;
    state.upsert_linked_account(info.clone())?;
    let _ = trigger_background_metadata_enrichment(&app, &state, false);
    Ok(info)
}

#[tauri::command]
pub fn link_gog_account(
    app: AppHandle,
    state: State<'_, AppState>,
    auth_code: String,
) -> Result<LinkedAccountInfo, String> {
    let mut catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    let (info, _) =
        accounts::link_gog_account(&mut catalog, &auth_code).map_err(|e| e.to_string())?;
    state.upsert_linked_account(info.clone())?;
    let _ = trigger_background_metadata_enrichment(&app, &state, false);
    Ok(info)
}

#[tauri::command]
pub fn link_epic_account(
    app: AppHandle,
    state: State<'_, AppState>,
    auth_code: String,
) -> Result<LinkedAccountInfo, String> {
    let mut catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    let (info, _) =
        accounts::link_epic_account(&mut catalog, &auth_code).map_err(|e| e.to_string())?;
    state.upsert_linked_account(info.clone())?;
    let _ = trigger_background_metadata_enrichment(&app, &state, false);
    Ok(info)
}

#[tauri::command]
pub fn sync_amazon_library(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LinkedAccountInfo, String> {
    let amazon_paths = state
        .settings
        .lock()
        .map(|s| s.amazon_paths.clone())
        .map_err(|e| e.to_string())?;
    let mut catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    let (info, _) =
        accounts::sync_amazon_local(&mut catalog, &amazon_paths).map_err(|e| e.to_string())?;
    state.upsert_linked_account(info.clone())?;
    let _ = trigger_background_metadata_enrichment(&app, &state, false);
    Ok(info)
}

#[tauri::command]
pub fn sync_single_account_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    store: StoreKind,
) -> Result<LinkedAccountInfo, String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    let existing = settings
        .linked_accounts
        .iter()
        .find(|a| a.store == store)
        .cloned()
        .ok_or_else(|| format!("Account for {:?} is not currently linked", store))?;
    let mut catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    let refreshed = accounts::refresh_account(&mut catalog, &existing, &settings.amazon_paths)
        .map_err(|e| e.to_string())?;
    state.upsert_linked_account(refreshed.clone())?;
    let _ = trigger_background_metadata_enrichment(&app, &state, false);
    Ok(refreshed)
}

#[tauri::command]
pub fn sync_all_accounts(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<LinkedAccountInfo>, String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    let mut catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    let mut updated = Vec::new();
    for acc in &settings.linked_accounts {
        let res = accounts::refresh_account(&mut catalog, acc, &settings.amazon_paths)
            .map_err(|e| e.to_string())?;
        updated.push(res);
    }
    let mut new_settings = settings;
    new_settings.linked_accounts = updated.clone();
    state.persist_settings(new_settings)?;
    let _ = trigger_background_metadata_enrichment(&app, &state, false);
    Ok(updated)
}

#[tauri::command]
pub fn unlink_account(
    app: AppHandle,
    state: State<'_, AppState>,
    store: StoreKind,
) -> Result<(), String> {
    let label = state
        .settings
        .lock()
        .map_err(|e| e.to_string())?
        .linked_accounts
        .iter()
        .find(|a| a.store == store)
        .and_then(|a| a.account_label.clone());

    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    accounts::unlink_account(&catalog, store, label.as_deref()).map_err(|e| e.to_string())?;
    auth_webview::wipe_auth_session_dir(&app, &state.base_dir(), store);
    state.remove_linked_account(store)?;
    Ok(())
}
