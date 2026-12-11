//! Isolated WebviewWindow lifecycle, SSO popup handling, deferred close, and session cleanup.

use super::oauth_stores::{finalize_auth_in_background, store_launch_config};
use super::{emit_auth_result, AccountAuthEventPayload, AUTH_CALLBACK_HOST};
use crate::diagnostics::append_log;
use coldshelf_core::accounts::{amazon, ea, gog, xbox};
use coldshelf_core::StoreKind;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};

fn store_slug(store: StoreKind) -> &'static str {
    store.as_str()
}

pub fn auth_window_label(store: StoreKind) -> String {
    format!("coldshelf-auth-{}", store_slug(store))
}

pub fn auth_session_dir(base_dir: &Path, store: StoreKind) -> PathBuf {
    base_dir.join("auth_sessions").join(store_slug(store))
}

/// Defers closing a secondary WebView window outside of WebView2's synchronous `on_navigation`
/// callback to avoid re-entrant COM/navigation crashes on Windows.
fn defer_close_webview(app: AppHandle, label: String) {
    tauri::async_runtime::spawn(async move {
        let _ = tauri::async_runtime::spawn_blocking(|| {
            thread::sleep(Duration::from_millis(60));
        })
        .await;
        let app_for_main = app.clone();
        if let Err(err) = app.run_on_main_thread(move || {
            if let Some(win) = app_for_main.get_webview_window(&label) {
                if let Err(err) = win.close() {
                    append_log(
                        "WARN",
                        "auth_webview",
                        &format!("Failed to close {label}: {err}"),
                    );
                }
            }
        }) {
            append_log(
                "WARN",
                "auth_webview",
                &format!("Failed to schedule window close: {err}"),
            );
        }
    });
}

fn watch_gog_login(app: AppHandle, label: String, handled: Arc<AtomicBool>, generation: Option<u64>) {
    tauri::async_runtime::spawn_blocking(move || {
        let account_url = Url::parse("https://www.gog.com/account/getFilteredProducts").unwrap();
        let identity_url = Url::parse("https://www.gog.com/userData.json").unwrap();
        let menu_url = Url::parse("https://menu.gog.com/v1/account/basic").unwrap();
        let mut consecutive_read_errors = 0u32;
        thread::sleep(Duration::from_millis(800));
        for _ in 0..150 {
            if handled.load(Ordering::SeqCst)
                || super::store_operations(StoreKind::Gog)
                    .zip(generation)
                    .is_some_and(|(ops, gen)| ops.generation() != gen)
            {
                return;
            }
            let Some(window) = app.get_webview_window(&label) else {
                return;
            };
            let read = |url: &Url| -> Result<(String, i64), String> {
                let cookies = window.cookies_for_url(url.clone()).map_err(|e| e.to_string())?;
                let expires_at = cookies.iter()
                    .filter_map(|cookie| cookie.expires_datetime().map(|expiry| expiry.unix_timestamp()))
                    .min().unwrap_or(i64::MAX);
                Ok((cookies.iter().map(|c| format!("{}={}", c.name(), c.value())).collect::<Vec<_>>().join("; "), expires_at))
            };
            let session = match (read(&account_url), read(&identity_url), read(&menu_url)) {
                (Ok((account_cookies, account_expiry)), Ok((identity_cookies, identity_expiry)), Ok((menu_cookies, menu_expiry))) => {
                    consecutive_read_errors = 0;
                    gog::GogWebSession {
                        account_cookies,
                        identity_cookies,
                        menu_cookies,
                        expires_at: (chrono::Utc::now().timestamp() + 24 * 60 * 60)
                            .min(account_expiry).min(identity_expiry).min(menu_expiry),
                    }
                }
                _ => {
                    consecutive_read_errors += 1;
                    if consecutive_read_errors >= 10 {
                        if !handled.swap(true, Ordering::SeqCst) {
                            emit_auth_result(&app, AccountAuthEventPayload {
                                store: StoreKind::Gog,
                                status: "error".to_owned(),
                                account: None,
                                message: Some("Could not read the GOG web session.".to_owned()),
                            });
                            defer_close_webview(app.clone(), label.clone());
                        }
                        return;
                    }
                    thread::sleep(Duration::from_secs(1));
                    continue;
                }
            };
            if !session.account_cookies.is_empty()
                && !session.menu_cookies.is_empty()
                && !session.identity_cookies.is_empty()
                && matches!(gog::session_username(&session), Ok(Some(_)))
            {
                if handled.swap(true, Ordering::SeqCst) {
                    return;
                }
                match serde_json::to_string(&session) {
                    Ok(serialized) => {
                        let mut params = HashMap::new();
                        params.insert("session".to_owned(), serialized);
                        if let Some(gen) = generation {
                            params.insert("generation".to_owned(), gen.to_string());
                        }
                        finalize_auth_in_background(app.clone(), StoreKind::Gog, params, None);
                    }
                    Err(_) => emit_auth_result(&app, AccountAuthEventPayload {
                        store: StoreKind::Gog,
                        status: "error".to_owned(),
                        account: None,
                        message: Some("Could not prepare the GOG web session.".to_owned()),
                    }),
                }
                defer_close_webview(app.clone(), label.clone());
                return;
            }
            thread::sleep(Duration::from_secs(2));
        }
        if !handled.swap(true, Ordering::SeqCst) {
            emit_auth_result(&app, AccountAuthEventPayload {
                store: StoreKind::Gog,
                status: "error".to_owned(),
                account: None,
                message: Some("GOG sign-in timed out; please try again.".to_owned()),
            });
            defer_close_webview(app, label);
        }
    });
}

fn read_cookie_header_and_login_secure(
    window: &tauri::WebviewWindow,
    url: &Url,
) -> Result<(String, Option<String>), String> {
    let cookies = window.cookies_for_url(url.clone()).map_err(|e| e.to_string())?;
    let mut login_secure: Option<String> = None;
    let header = cookies
        .iter()
        .map(|c| {
            if c.name() == "steamLoginSecure" {
                login_secure = Some(c.value().to_owned());
            }
            format!("{}={}", c.name(), c.value())
        })
        .collect::<Vec<_>>()
        .join("; ");
    Ok((header, login_secure))
}

fn complete_steam_callback_in_background(
    app: AppHandle,
    label: String,
    mut params: HashMap<String, String>,
) {
    tauri::async_runtime::spawn_blocking(move || {
        thread::sleep(Duration::from_millis(80));
        if !params.contains_key("cookie") {
            if let Some(win) = app.get_webview_window(&label) {
                let comm_url = Url::parse("https://steamcommunity.com/").unwrap();
                if let Ok((hdr, _)) = read_cookie_header_and_login_secure(&win, &comm_url) {
                    let essential = super::steam::filter_essential_steam_cookies(&hdr);
                    if !essential.is_empty() {
                        params.insert("cookie".to_owned(), essential);
                    }
                }
            }
        }
        finalize_auth_in_background(app.clone(), StoreKind::Steam, params, None);
        defer_close_webview(app, label);
    });
}

fn watch_steam_login(app: AppHandle, label: String, handled: Arc<AtomicBool>, generation: Option<u64>) {
    tauri::async_runtime::spawn_blocking(move || {
        let store_url = Url::parse("https://store.steampowered.com/").unwrap();
        let community_url = Url::parse("https://steamcommunity.com/").unwrap();
        let community_games_url =
            Url::parse("https://steamcommunity.com/my/games/?tab=all").unwrap();
        let mut last_rejected_cookie: Option<String> = None;
        let mut consecutive_read_errors = 0u32;
        let mut nudged_to_community = false;

        thread::sleep(Duration::from_millis(800));
        for _ in 0..300 {
            if handled.load(Ordering::SeqCst)
                || super::store_operations(StoreKind::Steam)
                    .zip(generation)
                    .is_some_and(|(ops, gen)| ops.generation() != gen)
            {
                return;
            }
            let Some(window) = app.get_webview_window(&label) else {
                return;
            };

            let store_res = read_cookie_header_and_login_secure(&window, &store_url);
            let comm_res = read_cookie_header_and_login_secure(&window, &community_url);
            let (store_secure, comm_header, comm_secure) = match (store_res, comm_res) {
                (Ok((_, ss)), Ok((ch, cs))) => {
                    consecutive_read_errors = 0;
                    (ss, ch, cs)
                }
                _ => {
                    consecutive_read_errors += 1;
                    if consecutive_read_errors >= 10 {
                        append_log(
                            "WARN",
                            "auth_webview",
                            "Steam cookie watcher failed repeatedly reading WebView cookies; falling back to DOM script.",
                        );
                        return;
                    }
                    thread::sleep(Duration::from_secs(1));
                    continue;
                }
            };

            if comm_secure.is_none() {
                if store_secure.is_some() && !nudged_to_community {
                    nudged_to_community = true;
                    defer_navigate_webview(
                        app.clone(),
                        label.clone(),
                        community_games_url.clone(),
                    );
                }
                thread::sleep(Duration::from_secs(1));
                continue;
            }

            if let Some(raw_val) = comm_secure {
                if last_rejected_cookie.as_deref() != Some(raw_val.as_str()) {
                    if let Some((cookie_steam_id, _)) =
                        super::steam::parse_steam_login_secure_cookie(&raw_val)
                    {
                        if let Some((steam_id, persona, token, essential_cookie)) =
                            super::steam::verify_steam_cookies_for_session(
                                &comm_header,
                                &cookie_steam_id,
                            )
                        {
                            if handled.swap(true, Ordering::SeqCst) {
                                return;
                            }
                            let mut params = HashMap::new();
                            params.insert("steamid".to_owned(), steam_id);
                            if let Some(gen) = generation {
                                params.insert("generation".to_owned(), gen.to_string());
                            }
                            if let Some(tok) = token {
                                params.insert("token".to_owned(), tok);
                            }
                            if !essential_cookie.is_empty() {
                                params.insert("cookie".to_owned(), essential_cookie);
                            }
                            if let Some(p) = persona {
                                params.insert("persona".to_owned(), p);
                            }
                            finalize_auth_in_background(
                                app.clone(),
                                StoreKind::Steam,
                                params,
                                None,
                            );
                            defer_close_webview(app, label);
                            return;
                        }
                    }
                    last_rejected_cookie = Some(raw_val);
                }
            }

            thread::sleep(Duration::from_secs(1));
        }
    });
}

fn watch_ea_login(app: AppHandle, label: String, handled: Arc<AtomicBool>, generation: Option<u64>) {
    tauri::async_runtime::spawn_blocking(move || {
        let accounts_url = Url::parse("https://accounts.ea.com/").unwrap();
        let mut last_rejected_cookie: Option<String> = None;
        let mut consecutive_read_errors = 0u32;

        thread::sleep(Duration::from_millis(800));
        for _ in 0..300 {
            if handled.load(Ordering::SeqCst)
                || super::store_operations(StoreKind::Ea)
                    .zip(generation)
                    .is_some_and(|(ops, gen)| ops.generation() != gen)
            {
                return;
            }
            let Some(window) = app.get_webview_window(&label) else {
                return;
            };
            let cookies = match window.cookies_for_url(accounts_url.clone()) {
                Ok(c) => {
                    consecutive_read_errors = 0;
                    c
                }
                Err(_) => {
                    consecutive_read_errors += 1;
                    if consecutive_read_errors >= 10 {
                        return;
                    }
                    thread::sleep(Duration::from_secs(1));
                    continue;
                }
            };

            let mut has_session = false;
            let header = cookies
                .iter()
                .map(|c| {
                    if (c.name() == "remid" || c.name() == "sid") && !c.value().trim().is_empty() {
                        has_session = true;
                    }
                    format!("{}={}", c.name(), c.value())
                })
                .collect::<Vec<_>>()
                .join("; ");

            if has_session && last_rejected_cookie.as_deref() != Some(header.as_str()) {
                if let Some(token) = super::oauth_stores::exchange_ea_cookies_for_token(&header) {
                    if handled.swap(true, Ordering::SeqCst) {
                        return;
                    }
                    let mut params = HashMap::new();
                    params.insert("token".to_owned(), token);
                    if let Some(generation) = generation {
                        params.insert("generation".to_owned(), generation.to_string());
                    }
                    finalize_auth_in_background(app.clone(), StoreKind::Ea, params, None);
                    defer_close_webview(app, label);
                    return;
                }
                last_rejected_cookie = Some(header);
            }

            thread::sleep(Duration::from_secs(1));
        }
    });
}

fn watch_playstation_login(
    app: AppHandle,
    label: String,
    handled: Arc<AtomicBool>,
    generation: Option<u64>,
) {
    tauri::async_runtime::spawn_blocking(move || {
        let sso_url = Url::parse("https://ca.account.sony.com/").unwrap();
        let mut last_rejected_cookie: Option<String> = None;
        let mut consecutive_read_errors = 0u32;

        thread::sleep(Duration::from_millis(800));
        for _ in 0..300 {
            if handled.load(Ordering::SeqCst)
                || super::store_operations(StoreKind::Playstation)
                    .zip(generation)
                    .is_some_and(|(ops, gen)| ops.generation() != gen)
            {
                return;
            }
            let Some(window) = app.get_webview_window(&label) else {
                return;
            };
            let cookies = match window.cookies_for_url(sso_url.clone()) {
                Ok(c) => {
                    consecutive_read_errors = 0;
                    c
                }
                Err(_) => {
                    consecutive_read_errors += 1;
                    if consecutive_read_errors >= 10 {
                        return;
                    }
                    thread::sleep(Duration::from_secs(1));
                    continue;
                }
            };

            let mut has_auth_cookie = false;
            let header = cookies
                .iter()
                .map(|c| {
                    if (c.name() == "npsso" || c.name() == "pdccws_p") && !c.value().trim().is_empty()
                    {
                        has_auth_cookie = true;
                    }
                    format!("{}={}", c.name(), c.value())
                })
                .collect::<Vec<_>>()
                .join("; ");

            if has_auth_cookie && last_rejected_cookie.as_deref() != Some(header.as_str()) {
                if let Some(npsso) = super::oauth_stores::verify_psn_cookies_for_npsso(&header) {
                    if handled.swap(true, Ordering::SeqCst) {
                        return;
                    }
                    let mut params = HashMap::new();
                    params.insert("token".to_owned(), npsso);
                    if let Some(gen) = generation {
                        params.insert("generation".to_owned(), gen.to_string());
                    }
                    finalize_auth_in_background(app.clone(), StoreKind::Playstation, params, None);
                    defer_close_webview(app, label);
                    return;
                }
                last_rejected_cookie = Some(header);
            }

            thread::sleep(Duration::from_secs(1));
        }
    });
}

fn is_epic_post_login_landing(url: &Url) -> bool {
    if url.scheme() != "https" || url.port().is_some() {
        return false;
    }
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let path = url.path();
    host == "store.epicgames.com"
        || (host == "www.epicgames.com" && path.starts_with("/account"))
}

fn extract_xbox_oauth_error(url: &Url) -> Option<(String, String)> {
    let host = url.host_str()?.to_ascii_lowercase();
    if url.scheme() != "https"
        || url.port().is_some()
        || host != "login.live.com"
        || url.path() != "/oauth20_desktop.srf"
    {
        return None;
    }
    let pairs: HashMap<String, String> = url
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if pairs.get("code").is_some_and(|c| !c.trim().is_empty()) {
        return None;
    }
    let err = pairs.get("error")?.trim().to_owned();
    if err.is_empty() {
        return None;
    }
    let desc = pairs
        .get("error_description")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| err.clone());
    Some((err, desc))
}

fn defer_navigate_webview(app: AppHandle, label: String, target_url: Url) {
    tauri::async_runtime::spawn(async move {
        let _ = tauri::async_runtime::spawn_blocking(|| {
            thread::sleep(Duration::from_millis(60));
        })
        .await;
        let app_main = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(win) = app_main.get_webview_window(&label) {
                let _ = win.navigate(target_url);
            }
        });
    });
}

fn is_ubisoft_completion_url(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("connect.ubisoft.com")
        && url.port().is_none()
        && url.path() == "/ready"
}

fn is_auth_callback(url: &Url, store: StoreKind, nonce: Option<&str>) -> bool {
    let valid_origin = url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str() == Some(AUTH_CALLBACK_HOST)
        && url.path() == "/auth-callback"
        && url.query_pairs().filter(|(key, _)| key == "store")
            .map(|(_, value)| value == store.as_str()).collect::<Vec<_>>() == [true];
    valid_origin && has_valid_nonce(url, nonce)
}

fn has_valid_nonce(url: &Url, nonce: Option<&str>) -> bool {
    nonce.is_none_or(|expected| {
        url.query_pairs().filter(|(key, _)| key == "nonce")
            .map(|(_, value)| value == expected).collect::<Vec<_>>() == [true]
    })
}

fn complete_ubisoft_login(app: AppHandle, label: String, handled: Arc<AtomicBool>, nonce: String) {
    tauri::async_runtime::spawn(async move {
        let _ = tauri::async_runtime::spawn_blocking(|| {
            thread::sleep(Duration::from_millis(180));
        })
        .await;
        let app_main = app.clone();
        let label_main = label.clone();
        let handled_main = Arc::clone(&handled);
        let result = app.run_on_main_thread(move || {
            let Some(win) = app_main.get_webview_window(&label_main) else {
                return;
            };
            if let Err(err) = win.eval(format!(
                "if (typeof window.__coldShelfUbisoftComplete === 'function') {{ window.__coldShelfUbisoftComplete(); }} else {{ window.location.href = 'https://coldshelf.internal/auth-callback?store=ubisoft&nonce={nonce}&error=Ubisoft%20session%20reader%20unavailable'; }}"
            )) {
                fail_ubisoft_login(&app_main, &label_main, &handled_main, &err.to_string());
            }
        });
        if let Err(err) = result {
            fail_ubisoft_login(&app, &label, &handled, &err.to_string());
        }
    });
}

fn fail_ubisoft_login(app: &AppHandle, label: &str, handled: &AtomicBool, error: &str) {
    append_log("ERROR", "auth_webview", &format!("Ubisoft completion failed: {error}"));
    if !handled.swap(true, Ordering::SeqCst) {
        emit_auth_result(
            app,
            AccountAuthEventPayload {
                store: StoreKind::Ubisoft,
                status: "error".to_owned(),
                account: None,
                message: Some("Could not read the Ubisoft session. Please sign in again.".to_owned()),
            },
        );
        defer_close_webview(app.clone(), label.to_owned());
    }
}

/// Closes auth windows and waits for their profile directory to be removed.
pub async fn wipe_auth_session_dir(app: &AppHandle, base_dir: &Path, store: StoreKind) -> Result<(), String> {
    let label = auth_window_label(store);
    let app_for_close = app.clone();
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let result: Result<(), String> = (|| {
            for (window_label, window) in app_for_close.webview_windows() {
                if window_label == label || window_label.starts_with(&format!("{label}-popup-")) {
                    window.close().map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        })();
        let _ = tx.send(result);
    }).map_err(|e| e.to_string())?;
    rx.await.map_err(|_| "Could not close authentication windows".to_owned())??;
    let dir = auth_session_dir(base_dir, store);
    tauri::async_runtime::spawn_blocking(move || remove_session_dir(&dir))
        .await.map_err(|e| e.to_string())?
}

fn remove_session_dir(dir: &Path) -> Result<(), String> {
    for attempt in 0..8 {
        match fs::remove_dir_all(dir) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) if attempt == 7 => return Err(format!("Could not clear authentication session: {e}")),
            Err(_) => thread::sleep(Duration::from_millis(350)),
        }
    }
    unreachable!()
}

pub(crate) async fn open_store_login_webview(
    app: AppHandle,
    base_dir: PathBuf,
    store: StoreKind,
    language: &str,
) -> Result<(), String> {
    if store == StoreKind::Manual {
        return Err("Manual store does not use webview login".to_owned());
    }

    let label = auth_window_label(store);
    if let Some(existing) = app.get_webview_window(&label) {
        let app_focus = app.clone();
        let label_focus = label.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(win) = app_focus.get_webview_window(&label_focus) {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
            }
        });
        let _ = existing;
        return Ok(());
    }

    let session_dir = auth_session_dir(&base_dir, store);
    let session_dir_create = session_dir.clone();
    tauri::async_runtime::spawn_blocking(move || fs::create_dir_all(&session_dir_create))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

    let store_title = match store {
        StoreKind::Playstation => "PlayStation Store",
        _ => store.display_name(),
    };
    let title = match language
        .trim()
        .to_lowercase()
        .split('-')
        .next()
        .unwrap_or("en")
    {
        "tr" => format!("ColdShelf — {store_title} ile Giriş Yap"),
        "es" => format!("ColdShelf — Iniciar sesión con {store_title}"),
        "fr" => format!("ColdShelf — Se connecter avec {store_title}"),
        "de" => format!("ColdShelf — Mit {store_title} anmelden"),
        "pt" => format!("ColdShelf — Entrar com {store_title}"),
        "zh" => format!("ColdShelf — 使用 {store_title} 登录"),
        "ru" => format!("ColdShelf — Войти через {store_title}"),
        "ja" => format!("ColdShelf — {store_title} でサインイン"),
        "ar" => format!("ColdShelf — تسجيل الدخول باستخدام {store_title}"),
        _ => format!("ColdShelf — Sign in with {store_title}"),
    };

    let (start_url_str, init_script) = store_launch_config(store);
    let start_url = Url::parse(&start_url_str).map_err(|e| e.to_string())?;
    let callback_nonce = super::store_operations(store)
        .map(|_| uuid::Uuid::new_v4().simple().to_string());
    let generation = super::store_operations(store).map(|ops| ops.generation());
    let init_script = init_script.map(|script| match &callback_nonce {
        Some(nonce) => script.replace("__COLD_SHELF_CALLBACK_NONCE__", nonce),
        None => script.to_owned(),
    });
    let popup_nonce = callback_nonce.clone();
    let handled = Arc::new(AtomicBool::new(false));
    let handled_nav = Arc::clone(&handled);
    let handled_close = Arc::clone(&handled);
    let handled_gog = Arc::clone(&handled);
    let handled_steam = Arc::clone(&handled);
    let handled_ea = Arc::clone(&handled);
    let handled_psn = Arc::clone(&handled);
    let ubisoft_completion_pending = Arc::new(AtomicBool::new(false));
    let epic_redirect_nudged = Arc::new(AtomicBool::new(false));
    let app_nav = app.clone();
    let app_popup = app.clone();
    let app_close = app.clone();
    let label_nav = label.clone();
    let label_popup_prefix = label.clone();
    let label_close_popups = label.clone();
    let session_dir_popup = session_dir.clone();
    let popup_seq = Arc::new(AtomicU32::new(1));

    let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), String>>();
    let app_for_build = app.clone();
    app.run_on_main_thread(move || {
        let mut builder =
            WebviewWindowBuilder::new(&app_for_build, &label, WebviewUrl::External(start_url))
                .title(title)
                .inner_size(980.0, 760.0)
                .center()
                .data_directory(session_dir)
                .on_new_window(move |_url, features| {
                    let seq = popup_seq.fetch_add(1, Ordering::Relaxed);
                    let popup_label = format!("{label_popup_prefix}-popup-{seq}");
                    let Ok(blank_url) = Url::parse("about:blank") else {
                        return NewWindowResponse::Deny;
                    };
                    let mut popup_builder = WebviewWindowBuilder::new(
                        &app_popup,
                        &popup_label,
                        WebviewUrl::External(blank_url),
                    )
                    .window_features(features)
                    .title("ColdShelf sign in")
                    .data_directory(session_dir_popup.clone());
                    if store == StoreKind::Gog {
                    popup_builder = popup_builder.incognito(true);
                    }
                    match popup_builder.build() {
                        Ok(window) => NewWindowResponse::Create { window },
                        Err(err) => {
                            append_log("WARN", "auth_webview_popup", &err.to_string());
                            NewWindowResponse::Deny
                        }
                    }
                })
                .on_navigation(move |url| {
                    let url_str = url.as_str();
                    if store == StoreKind::Ubisoft && is_ubisoft_completion_url(url) {
                        if !ubisoft_completion_pending.swap(true, Ordering::SeqCst) {
                            complete_ubisoft_login(
                                app_nav.clone(),
                                label_nav.clone(),
                                Arc::clone(&handled_nav),
                                callback_nonce.clone().unwrap_or_default(),
                            );
                        }
                        return false;
                    }
                    if matches!(store, StoreKind::Epic | StoreKind::Ea | StoreKind::Ubisoft)
                        && url.scheme() == "https"
                        && url.port().is_none()
                        && url.host_str() == Some(AUTH_CALLBACK_HOST)
                        && url.path() == "/close-social-popups"
                    {
                        if !has_valid_nonce(url, callback_nonce.as_deref()) {
                            return false;
                        }
                        for (popup_label, _) in app_nav.webview_windows() {
                            if popup_label.starts_with(&format!("{label_nav}-popup-")) {
                                defer_close_webview(app_nav.clone(), popup_label);
                            }

                        }
                        return false;
                    }
                    if url.host_str() == Some(AUTH_CALLBACK_HOST) {
                        if store == StoreKind::Gog || !is_auth_callback(url, store, callback_nonce.as_deref()) {
                            return false;
                        }
                        if handled_nav.swap(true, Ordering::SeqCst) {
                            return false;
                        }
                        let mut params: HashMap<String, String> = url
                            .query_pairs()
                            .map(|(k, v)| (k.into_owned(), v.into_owned()))
                            .collect();
                        if let Some(generation) = generation {
                            params.insert("generation".to_owned(), generation.to_string());
                        }
                        if store == StoreKind::Steam {
                            complete_steam_callback_in_background(
                                app_nav.clone(),
                                label_nav.clone(),
                                params,
                            );
                            return false;
                        }
                        finalize_auth_in_background(app_nav.clone(), store, params, None);
                        defer_close_webview(app_nav.clone(), label_nav.clone());
                        return false;
                    }

                    if store == StoreKind::Ea
                        && ((url.scheme() == "nucleus" && url.path() == "rest")
                            || (url.scheme() == "https"
                                && url.port().is_none()
                                && url.host_str() == Some("accounts.ea.com")
                                && url.path() == "/connect/auth"))
                    {
                        if let Some(tok) = ea::extract_access_token_from_url_or_json(url_str) {
                            if handled_nav.swap(true, Ordering::SeqCst) {
                                return false;
                            }
                            let mut params = HashMap::new();
                            params.insert("token".to_owned(), tok);
                            if let Some(generation) = generation {
                                params.insert("generation".to_owned(), generation.to_string());
                            }
                            finalize_auth_in_background(
                                app_nav.clone(),
                                StoreKind::Ea,
                                params,
                                None,
                            );
                            defer_close_webview(app_nav.clone(), label_nav.clone());
                            return false;
                        }
                    }

                    if store == StoreKind::Epic
                        && is_epic_post_login_landing(url)
                        && !epic_redirect_nudged.swap(true, Ordering::SeqCst)
                    {
                        if let Ok(redirect_url) = Url::parse(
                            "https://www.epicgames.com/id/api/redirect?clientId=34a02cf8f4414e29b15921876da36f9a&responseType=code",
                        ) {
                            defer_navigate_webview(
                                app_nav.clone(),
                                label_nav.clone(),
                                redirect_url,
                            );
                        }
                    }

                    if store == StoreKind::Xbox {
                        if let Some(code) = xbox::extract_oauth_code_from_redirect_url(url_str) {
                            if handled_nav.swap(true, Ordering::SeqCst) {
                                return false;
                            }
                            let mut params = HashMap::new();
                            params.insert("code".to_owned(), code);
                            if let Some(generation) = generation {
                                params.insert("generation".to_owned(), generation.to_string());
                            }
                            finalize_auth_in_background(
                                app_nav.clone(),
                                StoreKind::Xbox,
                                params,
                                None,
                            );
                            defer_close_webview(app_nav.clone(), label_nav.clone());
                            return false;
                        }
                        if let Some((err, desc)) = extract_xbox_oauth_error(url) {
                            if handled_nav.swap(true, Ordering::SeqCst) {
                                return false;
                            }
                            emit_auth_result(
                                &app_nav,
                                AccountAuthEventPayload {
                                    store: StoreKind::Xbox,
                                    status: if err == "access_denied" {
                                        "cancelled".to_owned()
                                    } else {
                                        "error".to_owned()
                                    },
                                    account: None,
                                    message: if err == "access_denied" {
                                        None
                                    } else {
                                        Some(desc)
                                    },
                                },
                            );
                            defer_close_webview(app_nav.clone(), label_nav.clone());
                            return false;
                        }
                    }

                    if store == StoreKind::Amazon {
                        match amazon::extract_amazon_auth_result(url_str) {
                            amazon::AmazonRedirectOutcome::Code(code) => {
                                if handled_nav.swap(true, Ordering::SeqCst) {
                                    return false;
                                }
                                let mut params = HashMap::new();
                                params.insert("code".to_owned(), code);
                                if let Some(generation) = generation {
                                    params.insert("generation".to_owned(), generation.to_string());
                                }
                                finalize_auth_in_background(
                                    app_nav.clone(),
                                    StoreKind::Amazon,
                                    params,
                                    None,
                                );
                                defer_close_webview(app_nav.clone(), label_nav.clone());
                                return false;
                            }
                            amazon::AmazonRedirectOutcome::Error(_) => {
                                if handled_nav.swap(true, Ordering::SeqCst) {
                                    return false;
                                }
                                let mut params = HashMap::new();
                                if let Some(generation) = generation {
                                    params.insert("generation".to_owned(), generation.to_string());
                                }
                                finalize_auth_in_background(
                                    app_nav.clone(),
                                    StoreKind::Amazon,
                                    params,
                                    Some("Amazon OAuth unavailable; synced local Amazon Games catalog instead.".to_owned()),
                                );
                                defer_close_webview(app_nav.clone(), label_nav.clone());
                                return false;
                            }
                            amazon::AmazonRedirectOutcome::NotFinal => {}
                        }
                    }

                    true
                });

        if let Some(script) = init_script {
            builder = builder.initialization_script(&script);
        }
        if store == StoreKind::Gog {
            builder = builder.incognito(true);
        }
        if store == StoreKind::Ea {
            let script = include_str!("ea_popup_init.js").replace("__COLD_SHELF_CALLBACK_NONCE__", popup_nonce.as_deref().unwrap_or(""));
            builder = builder.initialization_script(&script);
        }
        if store == StoreKind::Ubisoft {
            let script = include_str!("ubisoft_popup_init.js").replace("__COLD_SHELF_CALLBACK_NONCE__", popup_nonce.as_deref().unwrap_or(""));
            builder = builder.initialization_script(&script);
        }

        match builder.build() {
            Ok(window) => {
                if store == StoreKind::Gog {
                    watch_gog_login(app_for_build.clone(), label.clone(), handled_gog, generation);
                } else if store == StoreKind::Steam {
                    watch_steam_login(app_for_build.clone(), label.clone(), handled_steam, generation);
                } else if store == StoreKind::Ea {
                    watch_ea_login(app_for_build.clone(), label.clone(), handled_ea, generation);
                } else if store == StoreKind::Playstation {
                    watch_playstation_login(
                        app_for_build.clone(),
                        label.clone(),
                        handled_psn,
                        generation,
                    );
                }
                window.on_window_event(move |event| {
                    if matches!(
                        event,
                        WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed
                    ) {
                        for (win_label, win) in app_close.webview_windows() {
                            if win_label.starts_with(&format!("{label_close_popups}-popup-")) {
                                let _ = win.close();
                            }
                        }
                        if !handled_close.swap(true, Ordering::SeqCst) {
                            emit_auth_result(
                                &app_close,
                                AccountAuthEventPayload {
                                    store,
                                    status: "cancelled".to_owned(),
                                    account: None,
                                    message: None,
                                },
                            );
                        }
                    }
                });
                let _ = tx.send(Ok(()));
            }
            Err(err) => {
                append_log("ERROR", "auth_webview", &err.to_string());
                let _ = tx.send(Err(err.to_string()));
            }
        }
    })
    .map_err(|e| e.to_string())?;

    rx.await
        .map_err(|_| "Auth window creation channel closed unexpectedly".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callback_requires_exact_origin_path_and_store() {
        assert!(is_auth_callback(&Url::parse("https://coldshelf.internal/auth-callback?store=epic&nonce=expected&code=x").unwrap(), StoreKind::Epic, Some("expected")));
        for raw in [
            "http://coldshelf.internal/auth-callback?store=epic",
            "https://coldshelf.internal:444/auth-callback?store=epic",
            "https://coldshelf.internal/other?store=epic",
            "https://coldshelf.internal/auth-callback?store=gog",
            "https://coldshelf.internal/auth-callback?store=epic&store=epic",
            "https://coldshelf.internal.evil.example/auth-callback?store=epic",
            "https://coldshelf.internal/auth-callback?store=epic",
            "https://coldshelf.internal/auth-callback?store=epic&nonce=wrong",
            "https://coldshelf.internal/auth-callback?store=epic&nonce=expected&nonce=expected",
        ] {
            assert!(!is_auth_callback(&Url::parse(raw).unwrap(), StoreKind::Epic, Some("expected")));
        }
        assert!(is_auth_callback(&Url::parse("https://coldshelf.internal/auth-callback?store=playstation&nonce=expected").unwrap(), StoreKind::Playstation, Some("expected")));
        assert!(!is_auth_callback(&Url::parse("https://coldshelf.internal/auth-callback?store=playstation&nonce=wrong").unwrap(), StoreKind::Playstation, Some("expected")));
        assert!(is_auth_callback(&Url::parse("https://coldshelf.internal/auth-callback?store=steam&nonce=expected&steamid=76561198000000001").unwrap(), StoreKind::Steam, Some("expected")));
        assert!(!is_auth_callback(&Url::parse("https://coldshelf.internal/auth-callback?store=steam&steamid=76561198000000001").unwrap(), StoreKind::Steam, Some("expected")));
        assert!(is_auth_callback(&Url::parse("https://coldshelf.internal/auth-callback?store=amazon&nonce=expected&code=abc").unwrap(), StoreKind::Amazon, Some("expected")));
        assert!(!is_auth_callback(&Url::parse("https://coldshelf.internal/auth-callback?store=amazon&nonce=wrong&code=abc").unwrap(), StoreKind::Amazon, Some("expected")));
    }

    #[test]
    fn session_cleanup_removes_directory_and_is_idempotent() {
        let dir = std::env::temp_dir().join(format!("coldshelf-auth-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("session"), "test").unwrap();
        remove_session_dir(&dir).unwrap();
        assert!(!dir.exists());
        remove_session_dir(&dir).unwrap();
        fs::write(&dir, "not a directory").unwrap();
        assert!(remove_session_dir(&dir).is_err());
        fs::remove_file(dir).unwrap();
    }

    #[test]
    fn recognizes_only_ubisoft_completion_redirect() {
        assert!(is_ubisoft_completion_url(
            &Url::parse("https://connect.ubisoft.com/ready?token=example").unwrap()
        ));
        for url in [
            "http://connect.ubisoft.com/ready",
            "https://connect.ubisoft.com:444/ready",
            "https://connect.ubisoft.com/ready/other",
            "https://other.ubisoft.com/ready",
            "https://connect.ubisoft.com.evil.example/ready",
        ] {
            assert!(!is_ubisoft_completion_url(&Url::parse(url).unwrap()));
        }
    }

    #[test]
    fn recognizes_epic_post_login_landing_urls() {
        assert!(is_epic_post_login_landing(
            &Url::parse("https://store.epicgames.com/en-US/").unwrap()
        ));
        assert!(is_epic_post_login_landing(
            &Url::parse("https://www.epicgames.com/account/personal").unwrap()
        ));
        assert!(!is_epic_post_login_landing(
            &Url::parse("https://www.epicgames.com/id/login").unwrap()
        ));
        assert!(!is_epic_post_login_landing(
            &Url::parse("http://store.epicgames.com/").unwrap()
        ));
    }

    #[test]
    fn extracts_xbox_oauth_error_from_desktop_redirect() {
        assert_eq!(
            extract_xbox_oauth_error(
                &Url::parse("https://login.live.com/oauth20_desktop.srf?error=access_denied&error_description=User%20cancelled").unwrap()
            ),
            Some(("access_denied".to_owned(), "User cancelled".to_owned()))
        );
        assert_eq!(
            extract_xbox_oauth_error(
                &Url::parse("https://login.live.com/oauth20_desktop.srf?code=M.C501_BAY.2.U.abc").unwrap()
            ),
            None
        );
    }
}
