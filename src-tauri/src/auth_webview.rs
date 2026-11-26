use crate::commands::library::trigger_background_metadata_enrichment;
use crate::diagnostics::append_log;
use crate::state::AppState;
use coldshelf_core::accounts::{
    amazon, ea, epic, gog, link_amazon_with_fallback, link_ea_session, link_epic_account,
    link_gog_account, link_playstation_session, link_steam_session, link_ubisoft_session,
    link_xbox_oauth_code, link_xbox_session, playstation, ubisoft, xbox,
};
use coldshelf_core::{ColdShelfCatalog, LinkedAccountInfo, StoreKind};
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};

const AUTH_CALLBACK_HOST: &str = "coldshelf.internal";

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AccountAuthEventPayload {
    pub store: StoreKind,
    pub status: String,
    pub account: Option<LinkedAccountInfo>,
    pub message: Option<String>,
}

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
        let _ = app.run_on_main_thread(move || {
            if let Some(win) = app_for_main.get_webview_window(&label) {
                let _ = win.close();
            }
        });
    });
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

fn steam_init_script() -> &'static str {
    r#"(function () {
  var sent = false;
  function tryExtractSteam() {
    if (sent) return;
    var host = (window.location.hostname || '').toLowerCase();
    if (!host.endsWith('steamcommunity.com') && !host.endsWith('steampowered.com')) return;
    var path = window.location.pathname || '';
    if (path.indexOf('/login') === 0) return;

    var steamId = null;
    var persona = '';
    var token = '';
    var gamesJson = '';

    var appCfg = document.getElementById('application_config');
    if (appCfg) {
      try {
        var userInfoRaw = appCfg.getAttribute('data-userinfo');
        if (userInfoRaw) {
          var ui = JSON.parse(userInfoRaw);
          if (ui && ui.logged_in && ui.steamid) {
            steamId = String(ui.steamid);
            persona = String(ui.account_name || '');
          }
        }
      } catch (_) {}
      try {
        var tokRaw = appCfg.getAttribute('data-loyalty_webapi_token');
        if (tokRaw) {
          var parsedTok = JSON.parse(tokRaw);
          if (typeof parsedTok === 'string' && parsedTok.length > 0) {
            token = parsedTok;
          }
        }
      } catch (_) {}
    }

    var glCfg = document.getElementById('gameslist_config');
    if (glCfg) {
      try {
        var glRaw = glCfg.getAttribute('data-profile-gameslist');
        if (glRaw) {
          var gl = JSON.parse(glRaw);
          if (Array.isArray(gl && gl.rgGames)) {
            gamesJson = JSON.stringify(
              gl.rgGames.slice(0, 1500).map(function (g) { return { appid: g.appid, name: g.name }; })
            );
          }
        }
      } catch (_) {}
    }

    if (steamId && (token || gamesJson)) {
      sent = true;
      var q = new URLSearchParams();
      q.set('store', 'steam');
      q.set('steamid', steamId);
      if (persona) q.set('persona', persona);
      if (token) q.set('token', token);
      if (!token && gamesJson) q.set('games', gamesJson);
      window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
      return;
    }

    if (host.endsWith('steamcommunity.com') && window.fetch) {
      window.fetch('https://steamcommunity.com/chat/clientjstoken', { credentials: 'include' })
        .then(function (r) { return r.json(); })
        .then(function (d) {
          if (d && d.logged_in && d.steamid && d.token && !sent) {
            sent = true;
            var q = new URLSearchParams();
            q.set('store', 'steam');
            q.set('steamid', String(d.steamid));
            if (d.account_name) q.set('persona', String(d.account_name));
            q.set('token', String(d.token));
            window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
          } else if (d && d.logged_in && path.indexOf('/games') === -1 && !sent) {
            window.location.href = 'https://steamcommunity.com/my/games/?tab=all';
          }
        })
        .catch(function () {});
    }
  }
  window.addEventListener('DOMContentLoaded', tryExtractSteam);
  setInterval(tryExtractSteam, 1200);
})();"#
}

fn epic_init_script() -> &'static str {
    r#"(function () {
  var sent = false;
  function tryExtractEpic() {
    if (sent) return;
    var host = (window.location.hostname || '').toLowerCase();
    var path = window.location.pathname || '';
    if (host === 'www.epicgames.com' && path.indexOf('/id/api/redirect') === 0) {
      var text = (document.body && (document.body.innerText || document.body.textContent)) || '';
      try {
        var parsed = JSON.parse(text);
        if (parsed && parsed.authorizationCode) {
          sent = true;
          var q = new URLSearchParams();
          q.set('store', 'epic');
          q.set('code', String(parsed.authorizationCode));
          window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
        }
      } catch (_) {}
    }
  }
  window.addEventListener('DOMContentLoaded', tryExtractEpic);
  setInterval(tryExtractEpic, 800);
})();"#
}

fn ea_init_script() -> &'static str {
    r#"(function () {
  var sent = false;
  function tryExtractEa() {
    if (sent) return;
    var host = (window.location.hostname || '').toLowerCase();
    var path = window.location.pathname || '';
    if ((host === 'www.ea.com' || host.endsWith('.ea.com')) && host !== 'signin.ea.com' && host !== 'accounts.ea.com' && path.indexOf('/login') === -1) {
      var label = '';
      var el = document.querySelector('[data-ea-id], [data-testid="profile-username"], .ea-username');
      if (el) label = (el.textContent || el.getAttribute('data-ea-id') || '').trim();
      var hasSessionCookie = document.cookie.indexOf('remid=') !== -1 || document.cookie.indexOf('sid=') !== -1 || Boolean(label);
      if (hasSessionCookie) {
        sent = true;
        var q = new URLSearchParams();
        q.set('store', 'ea');
        if (label) q.set('label', label);
        window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
      }
    }
  }
  window.addEventListener('DOMContentLoaded', tryExtractEa);
  setInterval(tryExtractEa, 1200);
})();"#
}

fn ubisoft_init_script() -> &'static str {
    r#"(function () {
  var sent = false;
  function tryExtractUbisoft() {
    if (sent) return;
    var host = (window.location.hostname || '').toLowerCase();
    var path = window.location.pathname || '';
    if (host.endsWith('ubisoft.com') && path.indexOf('/login') === -1) {
      var label = '';
      var el = document.querySelector('[data-testid="username"], .username, .ubi-username');
      if (el) label = (el.textContent || '').trim();
      var hasSession = Boolean(label) || (window.localStorage && (window.localStorage.getItem('ubi-session') || window.localStorage.getItem('token')));
      if (hasSession) {
        sent = true;
        var q = new URLSearchParams();
        q.set('store', 'ubisoft');
        if (label) q.set('label', label);
        window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
      }
    }
  }
  window.addEventListener('DOMContentLoaded', tryExtractUbisoft);
  setInterval(tryExtractUbisoft, 1200);
})();"#
}

fn xbox_init_script() -> &'static str {
    r#"(function () {
  var sent = false;
  function tryExtractXbox() {
    if (sent) return;
    var host = (window.location.hostname || '').toLowerCase();
    var path = window.location.pathname || '';
    if (host.endsWith('xbox.com') && path.indexOf('/auth/') === -1) {
      var gtEl = document.querySelector('#mectrl_currentAccount_primary, [data-testid="gamertag"]');
      var gamertag = gtEl ? (gtEl.textContent || '').trim() : '';
      if (gamertag) {
        sent = true;
        var q = new URLSearchParams();
        q.set('store', 'xbox');
        q.set('gamertag', gamertag);
        window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
      }
    }
  }
  window.addEventListener('DOMContentLoaded', tryExtractXbox);
  setInterval(tryExtractXbox, 1200);
})();"#
}

fn playstation_init_script() -> &'static str {
    r#"(function () {
  var sent = false;
  function tryExtractPsn() {
    if (sent) return;
    var host = (window.location.hostname || '').toLowerCase();
    if (host.endsWith('playstation.com') && host !== 'id.sonyentertainmentnetwork.com' && host !== 'ca.account.sony.com') {
      var idEl = document.querySelector('[data-qa="shared-nav-account-online-id"], .psw-online-id');
      var onlineId = idEl ? (idEl.textContent || '').trim() : '';
      if (onlineId) {
        sent = true;
        var q = new URLSearchParams();
        q.set('store', 'playstation');
        q.set('online_id', onlineId);
        if (window.fetch) {
          window.fetch('https://ca.account.sony.com/api/v1/ssocookie', { credentials: 'include' })
            .then(function (r) { return r.json(); })
            .then(function (d) {
              if (d && d.npsso) q.set('token', String(d.npsso));
              window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
            })
            .catch(function () {
              window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
            });
        } else {
          window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
        }
      }
    }
  }
  window.addEventListener('DOMContentLoaded', tryExtractPsn);
  setInterval(tryExtractPsn, 1200);
})();"#
}

fn emit_auth_result(app: &AppHandle, payload: AccountAuthEventPayload) {
    let _ = app.emit("coldshelf://account-auth-result", payload);
}

fn finalize_auth_in_background(
    app: AppHandle,
    store: StoreKind,
    params: HashMap<String, String>,
    amazon_error_note: Option<String>,
) {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let (amazon_paths, ea_paths, ubisoft_paths) = state
            .settings
            .lock()
            .map(|s| (s.amazon_paths.clone(), s.ea_paths.clone(), s.ubisoft_paths.clone()))
            .unwrap_or_default();

        let result: Result<(LinkedAccountInfo, bool), String> = (|| match store {
            StoreKind::Steam => {
                let steam_id = params.get("steamid").map(String::as_str).unwrap_or("");
                let persona = params.get("persona").map(String::as_str);
                let token = params.get("token").map(String::as_str);
                let games = params.get("games").map(String::as_str);
                let mut catalog = ColdShelfCatalog::open(&state.catalog_path)
                    .map_err(|e| e.to_string())?;
                link_steam_session(&mut catalog, steam_id, persona, token, games)
                    .map(|(info, _)| (info, false))
                    .map_err(|e| e.to_string())
            }
            StoreKind::Gog => {
                let code = params.get("code").map(String::as_str).unwrap_or("");
                let mut catalog = ColdShelfCatalog::open(&state.catalog_path)
                    .map_err(|e| e.to_string())?;
                link_gog_account(&mut catalog, code)
                    .map(|(info, _)| (info, false))
                    .map_err(|e| e.to_string())
            }
            StoreKind::Epic => {
                let code = params.get("code").map(String::as_str).unwrap_or("");
                let mut catalog = ColdShelfCatalog::open(&state.catalog_path)
                    .map_err(|e| e.to_string())?;
                link_epic_account(&mut catalog, code)
                    .map(|(info, _)| (info, false))
                    .map_err(|e| e.to_string())
            }
            StoreKind::Amazon => {
                let mut catalog = ColdShelfCatalog::open(&state.catalog_path)
                    .map_err(|e| e.to_string())?;
                let is_fallback = amazon_error_note.is_some();
                link_amazon_with_fallback(&mut catalog, &amazon_paths, Vec::new(), amazon_error_note)
                    .map(|(info, _)| (info, is_fallback))
                    .map_err(|e| e.to_string())
            }
            StoreKind::Ea => {
                let label = params.get("label").map(String::as_str);
                let token = params.get("token").map(String::as_str);
                let games = params.get("games").map(String::as_str);
                let mut catalog = ColdShelfCatalog::open(&state.catalog_path)
                    .map_err(|e| e.to_string())?;
                link_ea_session(&mut catalog, label, token, games, &ea_paths)
                    .map(|(info, _)| (info, false))
                    .map_err(|e| e.to_string())
            }
            StoreKind::Ubisoft => {
                let label = params.get("label").map(String::as_str);
                let token = params.get("token").map(String::as_str);
                let games = params.get("games").map(String::as_str);
                let mut catalog = ColdShelfCatalog::open(&state.catalog_path)
                    .map_err(|e| e.to_string())?;
                link_ubisoft_session(&mut catalog, label, token, games, &ubisoft_paths)
                    .map(|(info, _)| (info, false))
                    .map_err(|e| e.to_string())
            }
            StoreKind::Xbox => {
                let mut catalog = ColdShelfCatalog::open(&state.catalog_path)
                    .map_err(|e| e.to_string())?;
                if let Some(code) = params.get("code").map(String::as_str).filter(|s| !s.is_empty()) {
                    link_xbox_oauth_code(&mut catalog, code)
                        .map(|(info, _)| (info, false))
                        .map_err(|e| e.to_string())
                } else {
                    let gamertag = params.get("gamertag").map(String::as_str);
                    let xuid = params.get("xuid").map(String::as_str);
                    let token = params.get("token").map(String::as_str);
                    let games = params.get("games").map(String::as_str);
                    link_xbox_session(&mut catalog, gamertag, xuid, token, games)
                        .map(|(info, _)| (info, false))
                        .map_err(|e| e.to_string())
                }
            }
            StoreKind::Playstation => {
                let online_id = params.get("online_id").map(String::as_str);
                let account_id = params.get("account_id").map(String::as_str);
                let token = params.get("token").map(String::as_str);
                let games = params.get("games").map(String::as_str);
                let mut catalog = ColdShelfCatalog::open(&state.catalog_path)
                    .map_err(|e| e.to_string())?;
                link_playstation_session(&mut catalog, online_id, account_id, token, games)
                    .map(|(info, _)| (info, false))
                    .map_err(|e| e.to_string())
            }
            StoreKind::Manual => Err("Manual store does not support webview login".to_owned()),
        })();

        match result {
            Ok((info, is_fallback)) => {
                if let Err(e) = state.upsert_linked_account(info.clone()) {
                    append_log("ERROR", "auth_webview", &e);
                    emit_auth_result(
                        &app,
                        AccountAuthEventPayload {
                            store,
                            status: "error".to_owned(),
                            account: None,
                            message: Some(e),
                        },
                    );
                    return;
                }
                let _ = trigger_background_metadata_enrichment(&app, &state, false);
                emit_auth_result(
                    &app,
                    AccountAuthEventPayload {
                        store,
                        status: if is_fallback {
                            "local_fallback".to_owned()
                        } else {
                            "linked".to_owned()
                        },
                        message: info.status_note.clone(),
                        account: Some(info),
                    },
                );
            }
            Err(err) => {
                append_log("WARN", "auth_webview", &format!("{}: {err}", store.as_str()));
                emit_auth_result(
                    &app,
                    AccountAuthEventPayload {
                        store,
                        status: "error".to_owned(),
                        account: None,
                        message: Some(err),
                    },
                );
            }
        }
    });
}

/// Opens an isolated secondary Tauri WebviewWindow for official first-party store sign-in.
/// Must be called from an async command and never holds a `Mutex` guard across window creation.
pub async fn open_store_login_webview(
    app: AppHandle,
    base_dir: PathBuf,
    store: StoreKind,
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

    let (title, start_url_str, init_script) = match store {
        StoreKind::Steam => (
            "ColdShelf — Sign in with Steam",
            "https://steamcommunity.com/login/home/?goto=%2Fmy%2Fgames%2F%3Ftab%3Dall".to_owned(),
            Some(steam_init_script()),
        ),
        StoreKind::Gog => (
            "ColdShelf — Sign in with GOG",
            gog::authorization_url(),
            None,
        ),
        StoreKind::Epic => (
            "ColdShelf — Sign in with Epic Games",
            epic::authorization_url().to_owned(),
            Some(epic_init_script()),
        ),
        StoreKind::Amazon => (
            "ColdShelf — Sign in with Amazon Games",
            amazon::build_pkce_challenge().auth_url,
            None,
        ),
        StoreKind::Ea => (
            "ColdShelf — Sign in with EA Games",
            ea::login_url().to_owned(),
            Some(ea_init_script()),
        ),
        StoreKind::Ubisoft => (
            "ColdShelf — Sign in with Ubisoft Connect",
            ubisoft::login_url().to_owned(),
            Some(ubisoft_init_script()),
        ),
        StoreKind::Xbox => (
            "ColdShelf — Sign in with Xbox",
            xbox::login_url(),
            Some(xbox_init_script()),
        ),
        StoreKind::Playstation => (
            "ColdShelf — Sign in with PlayStation Store",
            playstation::login_url().to_owned(),
            Some(playstation_init_script()),
        ),
        StoreKind::Manual => unreachable!(),
    };

    let start_url = Url::parse(&start_url_str).map_err(|e| e.to_string())?;
    let handled = Arc::new(AtomicBool::new(false));
    let handled_nav = Arc::clone(&handled);
    let handled_close = Arc::clone(&handled);
    let app_nav = app.clone();
    let app_close = app.clone();
    let label_nav = label.clone();

    let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), String>>();
    let app_for_build = app.clone();
    app.run_on_main_thread(move || {
        let mut builder =
            WebviewWindowBuilder::new(&app_for_build, &label, WebviewUrl::External(start_url))
                .title(title)
                .inner_size(980.0, 760.0)
                .center()
                .data_directory(session_dir)
                .on_navigation(move |url| {
                    let url_str = url.as_str();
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

        match builder.build() {
            Ok(window) => {
                window.on_window_event(move |event| {
                    if matches!(
                        event,
                        WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed
                    ) && !handled_close.swap(true, Ordering::SeqCst)
                    {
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
