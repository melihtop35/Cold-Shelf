use super::scan_config_from_settings;
use crate::auth_webview;
use crate::commands::library::trigger_background_metadata_enrichment;
use crate::diagnostics::append_log;
use crate::state::AppState;
use coldshelf_core::accounts;
use coldshelf_core::{
    AccountSyncProgress, ColdShelfCatalog, LinkedAccountInfo, OAuthConfigUrls, StoreKind,
};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

fn log_store_activity_outcome(
    store: StoreKind,
    app_id: &str,
    auth_mode: Option<&str>,
    elapsed_ms: u128,
    result: &Result<accounts::StoreGameActivity, String>,
    log: impl Fn(&str, &str, &str),
) {
    let auth = auth_mode.unwrap_or("none");
    match result {
        Err(error) => log(
            "WARN",
            "store_activity",
            &format!(
                "store={} app_id={} auth_mode={} elapsed_ms={} status=failed error={error:?}",
                store.as_str(),
                app_id,
                auth,
                elapsed_ms
            ),
        ),
        Ok(activity)
            if activity.playtime_error.is_some()
                || activity.last_played_error.is_some()
                || activity.achievements_error.is_some() =>
        {
            log(
                "WARN",
                "store_activity",
                &format!(
                    "store={} app_id={} auth_mode={} elapsed_ms={} status=partial_error playtime_error={:?} last_played_error={:?} achievements_error={:?}",
                    store.as_str(),
                    app_id,
                    auth,
                    elapsed_ms,
                    activity.playtime_error,
                    activity.last_played_error,
                    activity.achievements_error
                ),
            )
        }
        Ok(activity) => log(
            "INFO",
            "store_activity",
            &format!(
                "store={} app_id={} auth_mode={} elapsed_ms={} status=ok playtime={:?} last_played={:?} achievements={:?}",
                store.as_str(),
                app_id,
                auth,
                elapsed_ms,
                activity.playtime_minutes,
                activity.last_played,
                activity.achievements.as_ref().map(Vec::len)
            ),
        ),
    }
}

fn log_store_activity_diagnosis(
    store: StoreKind,
    app_id: &str,
    activity: &accounts::StoreGameActivity,
    marked_expired: bool,
    log: impl Fn(&str, &str, &str),
) {
    if let Some(kind) = activity.error_kind {
        log(
            "WARN",
            "store_activity",
            &format!(
                "store={} app_id={} cause={:?} stale_since={:?} account_marked_expired={}",
                store.as_str(),
                app_id,
                kind,
                activity.stale_since,
                marked_expired
            ),
        );
    }
}

/// Classifies activity failures, serves the last good result as stale data, and flags the account as
/// expired when the store rejected its session.
fn finish_store_activity(
    state: &AppState,
    store: StoreKind,
    app_id: &str,
    info: &LinkedAccountInfo,
    result: Result<accounts::StoreGameActivity, String>,
) -> accounts::StoreGameActivity {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut activity =
        accounts::activity_cache::resolve(&state.cache_dir, store, app_id, result, now);
    for error in [
        &mut activity.playtime_error,
        &mut activity.last_played_error,
        &mut activity.achievements_error,
    ] {
        if let Some(raw) = error.take() {
            *error = Some(accounts::sanitize_account_error(&raw));
        }
    }
    let mut marked_expired = false;
    if let Some(message) = accounts::activity_cache::expired_session_message(&activity) {
        if info.sync_status != accounts::AccountSyncStatus::Expired {
            let marked = accounts::build_failed_sync_account(info.clone(), &message);
            match state.upsert_linked_account(marked) {
                Ok(_) => marked_expired = true,
                Err(error) => append_log(
                    "WARN",
                    "store_activity",
                    &format!("store={} could not mark account expired: {error}", store.as_str()),
                ),
            }
        }
    }
    log_store_activity_diagnosis(store, app_id, &activity, marked_expired, append_log);
    activity
}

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
    let start = Instant::now();
    let operations =
        auth_webview::store_operations(StoreKind::Steam).ok_or("Steam operation lock unavailable")?;
    let generation = operations.generation();
    let _operation_lock = operations.lock().await;
    if operations.generation() != generation {
        return Err("The account operation was cancelled by sign-out.".into());
    }
    let info = match state
        .settings
        .lock()
        .map_err(|e| e.to_string())?
        .linked_accounts
        .iter()
        .find(|a| a.store == StoreKind::Steam && a.linked)
        .cloned()
        .ok_or_else(|| "Steam account is not linked".to_owned())
    {
        Ok(info) => info,
        Err(err) => {
            let result = Err(err);
            log_store_activity_outcome(
                StoreKind::Steam,
                &app_id,
                None,
                start.elapsed().as_millis(),
                &result,
                append_log,
            );
            return result;
        }
    };
    let auth_mode = info.auth_mode.clone();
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
    let app_id_for_log = app_id.clone();
    let info_for_status = info.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        accounts::fetch_steam_game_activity(&info, &app_id, &language).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|res| res);
    if operations.generation() != generation {
        return Err("The account operation was cancelled by sign-out.".into());
    }
    let result = result.map_err(|err| accounts::sanitize_account_error(&err));
    log_store_activity_outcome(
        StoreKind::Steam,
        &app_id_for_log,
        auth_mode.as_deref(),
        start.elapsed().as_millis(),
        &result,
        append_log,
    );
    Ok(finish_store_activity(&state, StoreKind::Steam, &app_id_for_log, &info_for_status, result))
}

#[tauri::command]
pub async fn get_store_game_activity_cmd(
    state: State<'_, AppState>,
    store: StoreKind,
    app_id: String,
    language: String,
) -> Result<accounts::StoreGameActivity, String> {
    let start = Instant::now();
    if !matches!(
        store,
        StoreKind::Gog
            | StoreKind::Playstation
            | StoreKind::Xbox
            | StoreKind::Epic
            | StoreKind::Ea
            | StoreKind::Ubisoft
    ) {
        return Err("Activity is not supported for this store".into());
    }
    let operations = auth_webview::store_operations(store).ok_or("Account operation lock unavailable")?;
    let generation = operations.generation();
    let _operation_lock = operations.lock().await;
    if operations.generation() != generation {
        return Err("The account operation was cancelled by sign-out.".into());
    }
    let info = match state.settings.lock().map_err(|e| e.to_string())?
        .linked_accounts.iter().find(|a| a.store == store && a.linked)
        .cloned().ok_or_else(|| "Store account is not linked".to_owned())
    {
        Ok(info) => info,
        Err(err) => {
            let result = Err(err);
            log_store_activity_outcome(store, &app_id, None, start.elapsed().as_millis(), &result, append_log);
            return result;
        }
    };
    let auth_mode = info.auth_mode.clone();
    let language = match language.split('-').next().unwrap_or("") {
        "tr" => "tr-TR", "de" => "de-DE", "fr" => "fr-FR", "es" => "es-ES",
        "pt" => "pt-BR", "ru" => "ru-RU", "ja" => "ja-JP", "zh" => "zh-CN",
        "ar" => "ar-SA", _ => "en-US",
    }.to_owned();
    let catalog_path = state.catalog_path.clone();
    let app_id_for_log = app_id.clone();
    let info_for_status = info.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        accounts::fetch_store_game_activity(&catalog, &info, &app_id, &language).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string()).and_then(|res| res);
    if operations.generation() != generation {
        return Err("The account operation was cancelled by sign-out.".into());
    }
    let result = result.map_err(|err| accounts::sanitize_account_error(&err));
    log_store_activity_outcome(store, &app_id_for_log, auth_mode.as_deref(), start.elapsed().as_millis(), &result, append_log);
    Ok(finish_store_activity(&state, store, &app_id_for_log, &info_for_status, result))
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
            if let Some(ops) = operations {
                ops.invalidate();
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
    let operations = auth_webview::store_operations(StoreKind::Steam)
        .ok_or("Steam operation lock unavailable")?;
    let generation = operations.generation();
    let _operation_lock = operations.lock().await;
    if operations.generation() != generation {
        return Err("The account operation was cancelled by sign-out.".to_owned());
    }
    let catalog_path = state.catalog_path.clone();
    let (info, _) = tauri::async_runtime::spawn_blocking(move || {
        let mut catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        accounts::link_steam_account(&mut catalog, &steam_id64, &api_key)
            .map_err(|e| accounts::sanitize_account_error(&e.to_string()))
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
            .map_err(|e| accounts::sanitize_account_error(&e.to_string()))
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
    sync_one_account(&app, &state, store, true).await
}

async fn sync_one_account(
    app: &AppHandle,
    state: &AppState,
    store: StoreKind,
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
    if operations.zip(generation).is_some_and(|(ops, generation)| ops.generation() != generation) {
        return Err("The account operation was cancelled by sign-out.".to_owned());
    }
    let refreshed = match refreshed {
        Ok(refreshed) => refreshed,
        Err(error) => {
            let failed = failed_sync_account(existing_for_failure, &error);
            crate::diagnostics::append_log(
                "WARN",
                "account_sync",
                &format!(
                    "store={} sync_status={:?} note={}",
                    store.as_str(),
                    failed.sync_status,
                    failed.status_note.as_deref().unwrap_or("")
                ),
            );
            state.upsert_linked_account(failed.clone())?;
            state.invalidate_scan_cache();
            return Ok(failed);
        }
    };

    if refreshed.status_note.is_some() || store == StoreKind::Xbox {
        crate::diagnostics::append_log(
            "INFO",
            "account_sync",
            &format!(
                "store={} sync_status={:?} count={} has_note={}",
                store.as_str(),
                refreshed.sync_status,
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
            sync_one_account(app_ref, state_ref, store, false).await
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

fn failed_sync_account(account: LinkedAccountInfo, error: &str) -> LinkedAccountInfo {
    accounts::build_failed_sync_account(account, error)
}

#[tauri::command]
pub async fn unlink_account(
    app: AppHandle,
    state: State<'_, AppState>,
    store: StoreKind,
) -> Result<(), String> {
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
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        accounts::unlink_account(&catalog, store, label.as_deref()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    accounts::activity_cache::clear_store(&state.cache_dir, store);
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
            sync_status: coldshelf_core::AccountSyncStatus::Unknown,
            last_sync_attempt_at: None,
        }
    }

    #[test]
    fn failed_sync_preserves_account_and_classifies_expired() {
        let prev = chrono::DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let mut base = account(StoreKind::Epic, 10);
        base.last_synced_at = Some(prev);
        let output = failed_sync_account(
            base.clone(),
            "https://api.example.test/items?access_token=secret123 returned HTTP 500",
        );
        assert_eq!(output.owned_count, 10);
        assert_eq!(output.last_synced_at, Some(prev));
        assert!(output.last_sync_attempt_at.is_some());
        assert_eq!(output.sync_status, coldshelf_core::AccountSyncStatus::Failed);
        let note = output.status_note.as_deref().unwrap();
        assert!(note.contains("failed"));
        assert!(!note.contains("secret123"));

        let expired = failed_sync_account(base, "GOG session expired; HTTP 401");
        assert_eq!(expired.sync_status, coldshelf_core::AccountSyncStatus::Expired);
        assert_eq!(expired.last_synced_at, Some(prev));
    }

    #[test]
    fn bulk_sync_continues_after_cancelled_and_failed_stores() {
        let prev = chrono::DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let mut steam = account(StoreKind::Steam, 12);
        steam.last_synced_at = Some(prev);
        let input = vec![
            account(StoreKind::Epic, 1),
            steam.clone(),
            account(StoreKind::Playstation, 2),
        ];
        let seen = std::sync::Mutex::new(Vec::new());
        let outcomes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let skipped = tauri::async_runtime::block_on(sync_accounts_with(&input, |store| {
            seen.lock().unwrap().push(store);
            let steam_copy = steam.clone();
            let outcomes_ref = std::sync::Arc::clone(&outcomes);
            async move {
                match store {
                    StoreKind::Epic => Err("The account operation was cancelled by sign-out.".to_owned()),
                    StoreKind::Steam => {
                        let failed = failed_sync_account(steam_copy, "HTTP 503");
                        outcomes_ref.lock().unwrap().push(failed.clone());
                        Ok(failed)
                    }
                    _ => {
                        let ok = account(store, 2);
                        outcomes_ref.lock().unwrap().push(ok.clone());
                        Ok(ok)
                    }
                }
            }
        }));
        assert_eq!(
            *seen.lock().unwrap(),
            vec![StoreKind::Epic, StoreKind::Steam, StoreKind::Playstation]
        );
        assert_eq!(skipped, vec![StoreKind::Epic]);
        let collected = outcomes.lock().unwrap();
        assert_eq!(collected.len(), 2);
        assert_eq!(collected[0].store, StoreKind::Steam);
        assert_eq!(collected[0].sync_status, coldshelf_core::AccountSyncStatus::Failed);
        assert_eq!(collected[0].last_synced_at, Some(prev));
    }

    #[test]
    fn store_activity_diagnostics_log_partial_and_failed_outcomes() {
        let entries = std::cell::RefCell::new(Vec::new());
        let log = |level: &str, source: &str, message: &str| {
            entries
                .borrow_mut()
                .push((level.to_owned(), source.to_owned(), message.to_owned()));
        };

        log_store_activity_outcome(
            StoreKind::Steam,
            "435790",
            Some("webview_session"),
            12,
            &Err("Steam Web API credential unavailable".to_owned()),
            log,
        );
        log_store_activity_outcome(
            StoreKind::Steam,
            "435790",
            Some("webview_session"),
            25,
            &Ok(accounts::StoreGameActivity {
                playtime_minutes: None,
                last_played: None,
                last_played_error: Some("Steam returned HTTP 401".to_owned()),
                playtime_error: Some("Steam returned HTTP 401".to_owned()),
                achievements: None,
                achievements_error: Some("Steam returned HTTP 403".to_owned()),
                ..Default::default()
            }),
            log,
        );
        log_store_activity_outcome(
            StoreKind::Steam,
            "435790",
            Some("api_key"),
            18,
            &Ok(accounts::StoreGameActivity {
                playtime_minutes: Some(90),
                last_played: Some(1_700_000_000),
                last_played_error: None,
                playtime_error: None,
                achievements: Some(Vec::new()),
                achievements_error: None,
                ..Default::default()
            }),
            log,
        );

        let entries = entries.borrow();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].0, "WARN");
        assert_eq!(entries[0].1, "store_activity");
        assert!(entries[0].2.contains("status=failed"));
        assert!(entries[0].2.contains("435790"));
        assert_eq!(entries[1].0, "WARN");
        assert!(entries[1].2.contains("status=partial_error"));
        assert!(entries[1].2.contains("Steam returned HTTP 401"));
        assert_eq!(entries[2].0, "INFO");
        assert!(entries[2].2.contains("status=ok"));
        assert!(entries[2].2.contains("achievements=Some(0)"));
    }
}
