use super::scan_config_from_settings;
use crate::auth_webview;
use crate::commands::library::trigger_background_metadata_enrichment;
use crate::state::AppState;
use coldshelf_core::accounts;
use coldshelf_core::{
    AccountSyncProgress, ColdShelfCatalog, LinkedAccountInfo, OAuthConfigUrls, StoreKind,
};
use tauri::{AppHandle, Emitter, Manager, State};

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
pub async fn get_steam_game_activity_cmd(
    state: State<'_, AppState>,
    app_id: String,
    language: String,
) -> Result<accounts::StoreGameActivity, String> {
    let info = state
        .settings
        .lock()
        .map_err(|e| e.to_string())?
        .linked_accounts
        .iter()
        .find(|a| a.store == StoreKind::Steam && a.linked)
        .cloned()
        .ok_or("Steam account is not linked")?;
    let language = match language.split('-').next().unwrap_or("") {
        "tr" => "turkish",
        "de" => "german",
        "fr" => "french",
        "es" => "spanish",
        "pt" => "brazilian",
        "ru" => "russian",
        "ja" => "japanese",
        "zh" => "schinese",
        "ar" => "arabic",
        _ => "english",
    }
    .to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        accounts::fetch_steam_game_activity(&info, &app_id, &language).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_store_game_activity_cmd(
    state: State<'_, AppState>,
    store: StoreKind,
    app_id: String,
    language: String,
) -> Result<accounts::StoreGameActivity, String> {
    if store == StoreKind::Gog {
        let language = match language.split('-').next().unwrap_or("") {
            "tr" => "tr-TR", "de" => "de-DE", "fr" => "fr-FR", "es" => "es-ES",
            "pt" => "pt-BR", "ru" => "ru-RU", "ja" => "ja-JP", "zh" => "zh-CN",
            "ar" => "ar-SA", _ => "en-US",
        }.to_owned();
        let generation = auth_webview::gog_generation();
        let info = state.settings.lock().map_err(|e| e.to_string())?
            .linked_accounts.iter().find(|a| a.store == store && a.linked)
            .cloned().ok_or("Store account is not linked")?;
        let catalog_path = state.catalog_path.clone();
        return tauri::async_runtime::spawn_blocking(move || {
            let _guard = auth_webview::GOG_OPERATION_LOCK.lock().map_err(|_| "GOG operation lock failed".to_owned())?;
            if generation != auth_webview::gog_generation() {
                return Err("The account operation was cancelled by sign-out.".into());
            }
            let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
            let result = accounts::fetch_store_game_activity(&catalog, &info, &app_id, &language).map_err(|e| e.to_string());
            if generation != auth_webview::gog_generation() {
                return Err("The account operation was cancelled by sign-out.".into());
            }
            result
        }).await.map_err(|e| e.to_string())?;
    }
    if !matches!(store, StoreKind::Playstation | StoreKind::Xbox | StoreKind::Epic | StoreKind::Ea | StoreKind::Ubisoft) {
        return Err("Activity is not supported for this store".into());
    }
    let operations = auth_webview::store_operations(store).ok_or("Account operation lock unavailable")?;
    let generation = operations.generation();
    let _operation_lock = operations.lock().await;
    if operations.generation() != generation {
        return Err("The account operation was cancelled by sign-out.".into());
    }
    let info = state.settings.lock().map_err(|e| e.to_string())?
        .linked_accounts.iter().find(|a| a.store == store && a.linked)
        .cloned().ok_or("Store account is not linked")?;
    let language = match language.split('-').next().unwrap_or("") {
        "tr" => "tr-TR", "de" => "de-DE", "fr" => "fr-FR", "es" => "es-ES",
        "pt" => "pt-BR", "ru" => "ru-RU", "ja" => "ja-JP", "zh" => "zh-CN",
        "ar" => "ar-SA", _ => "en-US",
    }.to_owned();
    let catalog_path = state.catalog_path.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        accounts::fetch_store_game_activity(&catalog, &info, &app_id, &language).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())?;
    if operations.generation() != generation {
        return Err("The account operation was cancelled by sign-out.".into());
    }
    result
}

#[tauri::command]
pub async fn start_store_webview_login_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    store: StoreKind,
) -> Result<(), String> {
    let operations = auth_webview::store_operations(store);
    let generation = operations.map(|ops| ops.generation());
    let _operation_lock = match operations {
        Some(ops) => Some(ops.lock().await),
        None => None,
    };
    if operations.zip(generation).is_some_and(|(ops, generation)| ops.generation() != generation) {
        return Err("The account operation was cancelled by sign-out.".to_owned());
    }
    if store == StoreKind::Gog {
        accounts::remove_legacy_gog_token().map_err(|e| e.to_string())?;
        if app.get_webview_window(&auth_webview::auth_window_label(store)).is_none() {
            if store == StoreKind::Gog {
                auth_webview::invalidate_gog_login();
            }
            auth_webview::wipe_auth_session_dir(&app, &state.base_dir(), store).await?;
        }
    }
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
pub async fn link_epic_account(
    app: AppHandle,
    state: State<'_, AppState>,
    auth_code: String,
) -> Result<LinkedAccountInfo, String> {
    let operations = auth_webview::store_operations(StoreKind::Epic)
        .ok_or("Epic operation lock unavailable")?;
    let generation = operations.generation();
    let _operation_lock = operations.lock().await;
    if operations.generation() != generation {
        return Err("The account operation was cancelled by sign-out.".to_owned());
    }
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

    if operations.generation() != generation {
        return Err("The account operation was cancelled by sign-out.".to_owned());
    }
    state.upsert_linked_account(info.clone())?;
    let _ = trigger_background_metadata_enrichment(&app, &state, false);
    Ok(info)
}

#[tauri::command]
pub async fn link_playstation_npsso_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    npsso: String,
) -> Result<LinkedAccountInfo, String> {
    let operations = auth_webview::store_operations(StoreKind::Playstation)
        .ok_or("PlayStation operation lock unavailable")?;
    let generation = operations.generation();
    let _operation_lock = operations.lock().await;
    if operations.generation() != generation {
        return Err("The account operation was cancelled by sign-out.".to_owned());
    }
    let catalog_path = state.catalog_path.clone();
    let (info, _) = tauri::async_runtime::spawn_blocking(move || {
        let mut catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        accounts::link_playstation_npsso(&mut catalog, &npsso).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    if operations.generation() != generation {
        return Err("The account operation was cancelled by sign-out.".to_owned());
    }
    state.upsert_linked_account(info.clone())?;
    state.invalidate_scan_cache();
    let _ = trigger_background_metadata_enrichment(&app, &state, false);
    Ok(info)
}

#[tauri::command]
pub async fn sync_single_account_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    store: StoreKind,
) -> Result<LinkedAccountInfo, String> {
    sync_one_account(&app, &state, store, false, true).await
}

async fn sync_one_account(
    app: &AppHandle,
    state: &AppState,
    store: StoreKind,
    tolerate_failure: bool,
    trigger_enrichment: bool,
) -> Result<LinkedAccountInfo, String> {
    let operations = auth_webview::store_operations(store);
    let generation = operations.map(|ops| ops.generation());
    let _operation_lock = match operations {
        Some(ops) => Some(ops.lock().await),
        None => None,
    };
    if operations.zip(generation).is_some_and(|(ops, generation)| ops.generation() != generation) {
        return Err("The account operation was cancelled by sign-out.".to_owned());
    }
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
    let existing_for_failure = existing.clone();

    let refreshed = tauri::async_runtime::spawn_blocking(move || {
        let mut catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let cb = move |p: AccountSyncProgress| {
            let _ = app_prog.emit("coldshelf://account-sync-progress", p);
        };
        accounts::refresh_account_with_progress(&mut catalog, &existing, &scan_config, Some(&cb))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?;
    let refreshed = match refreshed {
        Ok(refreshed) => refreshed,
        Err(_) if tolerate_failure => {
            failed_sync_account(existing_for_failure)
        }
        Err(error) => return Err(error),
    };
    if operations.zip(generation).is_some_and(|(ops, generation)| ops.generation() != generation) {
        return Err("The account operation was cancelled by sign-out.".to_owned());
    }

    if refreshed.status_note.is_some() || store == StoreKind::Xbox {
        crate::diagnostics::append_log(
            "INFO",
            "account_sync",
            &format!(
                "store={} count={} has_note={}",
                store.as_str(),
                refreshed.owned_count,
                refreshed.status_note.is_some()
            ),
        );
    }

    state.upsert_linked_account(refreshed.clone())?;
    state.invalidate_scan_cache();
    if trigger_enrichment {
        let _ = trigger_background_metadata_enrichment(app, state, false);
    }
    Ok(refreshed)
}

#[tauri::command]
pub async fn sync_all_accounts(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<LinkedAccountInfo>, String> {
    let linked = state
        .settings
        .lock()
        .map(|s| s.linked_accounts.clone())
        .map_err(|e| e.to_string())?;
    let first_store = std::sync::atomic::AtomicBool::new(true);
    let skipped = sync_accounts_with(&linked, |store| {
        let app_ref = &app;
        let state_ref = &state;
        let stagger = !first_store.swap(false, std::sync::atomic::Ordering::Relaxed);
        async move {
            if stagger {
                tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            }
            sync_one_account(app_ref, state_ref, store, true, false).await
        }
    })
    .await;
    for store in skipped {
        crate::diagnostics::append_log(
            "WARN",
            "account_sync",
            &format!("store={} synchronization skipped", store.as_str()),
        );
    }
    state.invalidate_scan_cache();
    let _ = trigger_background_metadata_enrichment(&app, &state, false);
    let accounts = state.settings.lock().map(|s| s.linked_accounts.clone()).map_err(|e| e.to_string())?;
    Ok(accounts)
}

async fn sync_accounts_with<F, Fut>(linked: &[LinkedAccountInfo], mut sync: F) -> Vec<StoreKind>
where
    F: FnMut(StoreKind) -> Fut,
    Fut: std::future::Future<Output = Result<LinkedAccountInfo, String>>,
{
    let mut skipped = Vec::new();
    for account in linked {
        if sync(account.store).await.is_err() {
            skipped.push(account.store);
        }
    }
    skipped
}

fn failed_sync_account(mut account: LinkedAccountInfo) -> LinkedAccountInfo {
    account.status_note = Some("Synchronization failed; retry or sign in again.".to_owned());
    account
}

#[tauri::command]
pub async fn unlink_account(
    app: AppHandle,
    state: State<'_, AppState>,
    store: StoreKind,
) -> Result<(), String> {
    if store == StoreKind::Gog {
        auth_webview::invalidate_gog_login();
    }
    let operations = auth_webview::store_operations(store);
    if let Some(ops) = operations {
        ops.invalidate();
    }
    let _operation_lock = match operations {
        Some(ops) => {
            let guard = ops.lock().await;
            ops.invalidate();
            Some(guard)
        }
        None => None,
    };
    let label = state
        .settings
        .lock()
        .map_err(|e| e.to_string())?
        .linked_accounts
        .iter()
        .find(|a| a.store == store)
        .and_then(|a| a.account_label.clone());

    auth_webview::wipe_auth_session_dir(&app, &state.base_dir(), store).await?;
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _gog_lock = if store == StoreKind::Gog {
            Some(auth_webview::GOG_OPERATION_LOCK.lock().map_err(|_| "GOG operation lock failed".to_owned())?)
        } else {
            None
        };
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        accounts::unlink_account(&catalog, store, label.as_deref()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    state.remove_linked_account(store)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(store: StoreKind, count: usize) -> LinkedAccountInfo {
        LinkedAccountInfo {
            store,
            linked: true,
            account_label: None,
            last_synced_at: None,
            owned_count: count,
            auth_mode: None,
            status_note: None,
        }
    }

    #[test]
    fn failed_sync_preserves_account() {
        let output = failed_sync_account(account(StoreKind::Epic, 10));
        assert_eq!(output.owned_count, 10);
        assert!(output.status_note.as_deref().unwrap().contains("failed"));
    }

    #[test]
    fn bulk_sync_continues_after_cancelled_store() {
        let input = vec![account(StoreKind::Epic, 1), account(StoreKind::Playstation, 2)];
        let seen = std::sync::Mutex::new(Vec::new());
        let skipped = tauri::async_runtime::block_on(sync_accounts_with(&input, |store| {
            seen.lock().unwrap().push(store);
            async move {
                if store == StoreKind::Epic {
                    Err("cancelled".to_owned())
                } else {
                    Ok(account(store, 2))
                }
            }
        }));
        assert_eq!(*seen.lock().unwrap(), vec![StoreKind::Epic, StoreKind::Playstation]);
        assert_eq!(skipped, vec![StoreKind::Epic]);
    }
}
