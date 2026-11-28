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

fn watch_gog_login(app: AppHandle, label: String, handled: Arc<AtomicBool>) {
    let generation = super::gog_generation();
    tauri::async_runtime::spawn_blocking(move || {
        let account_url = Url::parse("https://www.gog.com/account/getFilteredProducts").unwrap();
        let identity_url = Url::parse("https://www.gog.com/userData.json").unwrap();
        let menu_url = Url::parse("https://menu.gog.com/v1/account/basic").unwrap();
        for _ in 0..150 {
            if handled.load(Ordering::SeqCst) {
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
                (Ok((account_cookies, account_expiry)), Ok((identity_cookies, identity_expiry)), Ok((menu_cookies, menu_expiry))) => gog::GogWebSession {
                    account_cookies,
                    identity_cookies,
                    menu_cookies,
                    expires_at: (chrono::Utc::now().timestamp() + 24 * 60 * 60)
                        .min(account_expiry).min(identity_expiry).min(menu_expiry),
                },
                _ => {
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
                        params.insert("generation".to_owned(), generation.to_string());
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
    nonce.map_or(true, |expected| {
        url.query_pairs().filter(|(key, _)| key == "nonce")
            .map(|(_, value)| value == expected).collect::<Vec<_>>() == [true]
    })
}

fn complete_ubisoft_login(app: AppHandle, label: String, handled: Arc<AtomicBool>) {
    tauri::async_runtime::spawn(async move {
        let _ = tauri::async_runtime::spawn_blocking(|| {
            thread::sleep(Duration::from_millis(60));
        })
        .await;
        let app_main = app.clone();
        let label_main = label.clone();
        let handled_main = Arc::clone(&handled);
        let result = app.run_on_main_thread(move || {
            let Some(win) = app_main.get_webview_window(&label_main) else {
                return;
            };
            if let Err(err) = win.eval(
                "if (typeof window.__coldShelfUbisoftComplete === 'function') { window.__coldShelfUbisoftComplete(); } else { window.location.href = 'https://coldshelf.internal/auth-callback?store=ubisoft&error=Ubisoft%20session%20reader%20unavailable'; }",
            ) {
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

    let is_tr = language.trim().eq_ignore_ascii_case("tr");
    let store_title = match store {
        StoreKind::Playstation => "PlayStation Store",
        _ => store.display_name(),
    };
    let title = if is_tr {
        format!("ColdShelf — {store_title} ile Giriş Yap")
    } else {
        format!("ColdShelf — Sign in with {store_title}")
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
    let handled = Arc::new(AtomicBool::new(false));
    let handled_nav = Arc::clone(&handled);
    let handled_close = Arc::clone(&handled);
    let handled_gog = Arc::clone(&handled);
    let ubisoft_completion_pending = Arc::new(AtomicBool::new(false));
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

                    if store == StoreKind::Xbox {
                        if let Some(code) = xbox::extract_oauth_code_from_redirect_url(url_str) {
                            if handled_nav.swap(true, Ordering::SeqCst) {
                                return false;
                            }
                            let mut params = HashMap::new();
                            params.insert("code".to_owned(), code);
                            finalize_auth_in_background(
                                app_nav.clone(),
                                StoreKind::Xbox,
                                params,
                                None,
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
                                finalize_auth_in_background(
                                    app_nav.clone(),
                                    StoreKind::Amazon,
                                    HashMap::new(),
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
            builder = builder.initialization_script(include_str!("ea_popup_init.js"));
        }
        if store == StoreKind::Ubisoft {
            builder = builder.initialization_script(include_str!("ubisoft_popup_init.js"));
        }

        match builder.build() {
            Ok(window) => {
                if store == StoreKind::Gog {
                    watch_gog_login(app_for_build.clone(), label.clone(), handled_gog);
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
}
