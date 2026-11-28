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

fn is_ubisoft_completion_url(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("connect.ubisoft.com")
        && url.port().is_none()
        && url.path() == "/ready"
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

/// Closes any open auth window and safely retries wiping the WebView `data_directory`
/// after WebView2 releases open file handles (called on Sign Out).
pub fn wipe_auth_session_dir(app: &AppHandle, base_dir: &Path, store: StoreKind) {
    let label = auth_window_label(store);
    let app_for_close = app.clone();
    let label_for_close = label.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(existing) = app_for_close.get_webview_window(&label_for_close) {
            let _ = existing.close();
        }
    });
    let dir = auth_session_dir(base_dir, store);
    if dir.exists() {
        thread::spawn(move || {
            for _ in 0..8 {
                if !dir.exists() || fs::remove_dir_all(&dir).is_ok() {
                    break;
                }
                thread::sleep(Duration::from_millis(350));
            }
        });
    }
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
    let handled = Arc::new(AtomicBool::new(false));
    let handled_nav = Arc::clone(&handled);
    let handled_close = Arc::clone(&handled);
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
                .on_new_window(move |url, features| {
                    let seq = popup_seq.fetch_add(1, Ordering::Relaxed);
                    let popup_label = format!("{label_popup_prefix}-popup-{seq}");
                    let Ok(blank_url) = Url::parse("about:blank") else {
                        return NewWindowResponse::Deny;
                    };
                    let popup_builder = WebviewWindowBuilder::new(
                        &app_popup,
                        &popup_label,
                        WebviewUrl::External(blank_url),
                    )
                    .window_features(features)
                    .title(url.as_str())
                    .data_directory(session_dir_popup.clone());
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
                        && url.host_str() == Some(AUTH_CALLBACK_HOST)
                        && url.path() == "/close-social-popups"
                    {
                        for (popup_label, _) in app_nav.webview_windows() {
                            if popup_label.starts_with(&format!("{label_nav}-popup-")) {
                                defer_close_webview(app_nav.clone(), popup_label);
                            }

                        }
                        return false;
                    }
                    if url.host_str() == Some(AUTH_CALLBACK_HOST) {
                        if handled_nav.swap(true, Ordering::SeqCst) {
                            return false;
                        }
                        let params: HashMap<String, String> = url
                            .query_pairs()
                            .map(|(k, v)| (k.into_owned(), v.into_owned()))
                            .collect();
                        finalize_auth_in_background(app_nav.clone(), store, params, None);
                        defer_close_webview(app_nav.clone(), label_nav.clone());
                        return false;
                    }

                    if store == StoreKind::Ea {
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

                    if store == StoreKind::Gog {
                        if let Some(code) = gog::extract_code_from_redirect_url(url_str) {
                            if handled_nav.swap(true, Ordering::SeqCst) {
                                return false;
                            }
                            let mut params = HashMap::new();
                            params.insert("code".to_owned(), code);
                            finalize_auth_in_background(
                                app_nav.clone(),
                                StoreKind::Gog,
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
                            amazon::AmazonRedirectOutcome::Error(err_msg) => {
                                if handled_nav.swap(true, Ordering::SeqCst) {
                                    return false;
                                }
                                finalize_auth_in_background(
                                    app_nav.clone(),
                                    StoreKind::Amazon,
                                    HashMap::new(),
                                    Some(format!(
                                        "Amazon OAuth unavailable ({err_msg}); synced local Amazon Games catalog instead."
                                    )),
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
            builder = builder.initialization_script(script);
        }
        if store == StoreKind::Ea {
            builder = builder.initialization_script(include_str!("ea_popup_init.js"));
        }
        if store == StoreKind::Ubisoft {
            builder = builder.initialization_script(include_str!("ubisoft_popup_init.js"));
        }

        match builder.build() {
            Ok(window) => {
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
