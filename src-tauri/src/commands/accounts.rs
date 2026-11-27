use super::scan_config_from_settings;
use crate::auth_webview;
use crate::commands::library::trigger_background_metadata_enrichment;
use crate::state::AppState;
use coldshelf_core::accounts;
use coldshelf_core::{
    AccountSyncProgress, ColdShelfCatalog, LinkedAccountInfo, OAuthConfigUrls, StoreKind,
};
use tauri::{AppHandle, Emitter, State};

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
pub async fn start_store_webview_login_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    store: StoreKind,
) -> Result<(), String> {
    let base_dir = state.base_dir();
    let language = state
        .settings
        .lock()
        .map(|s| s.language.clone())
        .unwrap_or_else(|_| "en".to_owned());
    auth_webview::open_store_login_webview(app, base_dir, store, &language).await
}

#[tauri::command]
pub async fn link_steam_account(
    app: AppHandle,
    state: State<'_, AppState>,
    steam_id64: String,
    api_key: String,
) -> Result<LinkedAccountInfo, String> {
    let catalog_path = state.catalog_path.clone();
    let (info, _) = tauri::async_runtime::spawn_blocking(move || {
        let mut catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        accounts::link_steam_account(&mut catalog, &steam_id64, &api_key).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    state.upsert_linked_account(info.clone())?;
    let _ = trigger_background_metadata_enrichment(&app, &state, false);
    Ok(info)
}

#[tauri::command]
pub async fn link_gog_account(
    app: AppHandle,
    state: State<'_, AppState>,
    auth_code: String,
) -> Result<LinkedAccountInfo, String> {
    let catalog_path = state.catalog_path.clone();
    let app_prog = app.clone();
    let (info, _) = tauri::async_runtime::spawn_blocking(move || {
        let mut catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let cb = move |p: AccountSyncProgress| {
            let _ = app_prog.emit("coldshelf://account-sync-progress", p);
        };
        accounts::link_gog_account_with_progress(&mut catalog, &auth_code, Some(&cb))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    state.upsert_linked_account(info.clone())?;
    let _ = trigger_background_metadata_enrichment(&app, &state, false);
    Ok(info)
}

#[tauri::command]
pub async fn link_epic_account(
    app: AppHandle,
    state: State<'_, AppState>,
    auth_code: String,
) -> Result<LinkedAccountInfo, String> {
    let catalog_path = state.catalog_path.clone();
    let app_prog = app.clone();
    let (info, _) = tauri::async_runtime::spawn_blocking(move || {
        let mut catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let cb = move |p: AccountSyncProgress| {
            let _ = app_prog.emit("coldshelf://account-sync-progress", p);
        };
        accounts::link_epic_account_with_progress(&mut catalog, &auth_code, Some(&cb))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    state.upsert_linked_account(info.clone())?;
    let _ = trigger_background_metadata_enrichment(&app, &state, false);
    Ok(info)
}

#[tauri::command]
pub async fn sync_single_account_cmd(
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
    let scan_config = scan_config_from_settings(&settings);
    let catalog_path = state.catalog_path.clone();
    let app_prog = app.clone();

    let refreshed = tauri::async_runtime::spawn_blocking(move || {
        let mut catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let cb = move |p: AccountSyncProgress| {
            let _ = app_prog.emit("coldshelf://account-sync-progress", p);
        };
        accounts::refresh_account_with_progress(&mut catalog, &existing, &scan_config, Some(&cb))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    if refreshed.status_note.is_some() || store == StoreKind::Xbox {
        crate::diagnostics::append_log(
            "INFO",
            "account_sync",
            &format!(
                "store={} count={} note={}",
                store.as_str(),
                refreshed.owned_count,
                refreshed.status_note.as_deref().unwrap_or("none")
            ),
        );
    }

    state.upsert_linked_account(refreshed.clone())?;
    let _ = trigger_background_metadata_enrichment(&app, &state, false);
    Ok(refreshed)
}

#[tauri::command]
pub async fn sync_all_accounts(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<LinkedAccountInfo>, String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    let scan_config = scan_config_from_settings(&settings);
    let catalog_path = state.catalog_path.clone();
    let linked = settings.linked_accounts.clone();
    let app_prog = app.clone();

    let updated = tauri::async_runtime::spawn_blocking(move || {
        let mut catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let cb = move |p: AccountSyncProgress| {
            let _ = app_prog.emit("coldshelf://account-sync-progress", p);
        };
        let mut out = Vec::new();
        for acc in &linked {
            let res =
                accounts::refresh_account_with_progress(&mut catalog, acc, &scan_config, Some(&cb))
                    .map_err(|e| e.to_string())?;
            out.push(res);
        }
        Ok::<Vec<LinkedAccountInfo>, String>(out)
    })
    .await
    .map_err(|e| e.to_string())??;

    let mut new_settings = settings;
    new_settings.linked_accounts = updated.clone();
    state.persist_settings(new_settings)?;
    let _ = trigger_background_metadata_enrichment(&app, &state, false);
    Ok(updated)
}

#[tauri::command]
pub async fn unlink_account(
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

    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        accounts::unlink_account(&catalog, store, label.as_deref()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    auth_webview::wipe_auth_session_dir(&app, &state.base_dir(), store);
    state.remove_linked_account(store)?;
    Ok(())
}
