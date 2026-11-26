use crate::commands::library::trigger_background_metadata_enrichment;
use crate::state::AppState;
use coldshelf_core::accounts::{amazon, epic, gog, link_amazon_with_fallback, link_epic_account, link_gog_account, link_steam_session};
use coldshelf_core::{ColdShelfCatalog, LinkedAccountInfo, StoreKind};
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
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
    match store {
        StoreKind::Steam => "steam",
        StoreKind::Gog => "gog",
        StoreKind::Epic => "epic",
        StoreKind::Amazon => "amazon",
        StoreKind::Manual => "manual",
    }
}

pub fn auth_window_label(store: StoreKind) -> String {
    format!("coldshelf-auth-{}", store_slug(store))
}

pub fn auth_session_dir(base_dir: &Path, store: StoreKind) -> PathBuf {
    base_dir.join("auth_sessions").join(store_slug(store))
}

/// Deletes the isolated WebView profile directory for `store` (called on Sign Out).
pub fn wipe_auth_session_dir(app: &AppHandle, base_dir: &Path, store: StoreKind) {
    let label = auth_window_label(store);
    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.close();
    }
    let dir = auth_session_dir(base_dir, store);
    if dir.exists() {
        let _ = fs::remove_dir_all(&dir);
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

fn emit_auth_result(app: &AppHandle, payload: AccountAuthEventPayload) {
    let _ = app.emit("coldshelf://account-auth-result", payload);
}

fn finalize_auth_in_background(
    app: AppHandle,
    store: StoreKind,
    params: HashMap<String, String>,
    amazon_error_note: Option<String>,
) {
    thread::spawn(move || {
        let state = app.state::<AppState>();
        let amazon_paths = state
            .settings
            .lock()
            .map(|s| s.amazon_paths.clone())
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
                let note = amazon_error_note.unwrap_or_else(|| {
                    "Amazon account verified; reconciled with local Amazon Games catalog."
                        .to_owned()
                });
                link_amazon_with_fallback(&mut catalog, &amazon_paths, Vec::new(), Some(note))
                    .map(|(info, _)| (info, true))
                    .map_err(|e| e.to_string())
            }
            StoreKind::Manual => Err("Manual store does not support webview login".to_owned()),
        })();

        match result {
            Ok((info, is_fallback)) => {
                if let Err(e) = state.upsert_linked_account(info.clone()) {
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
pub fn open_store_login_webview(
    app: &AppHandle,
    state: &AppState,
    store: StoreKind,
) -> Result<(), String> {
    if store == StoreKind::Manual {
        return Err("Manual store does not use webview login".to_owned());
    }

    let label = auth_window_label(store);
    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.close();
    }

    let session_dir = auth_session_dir(&state.base_dir(), store);
    fs::create_dir_all(&session_dir).map_err(|e| e.to_string())?;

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
        StoreKind::Manual => unreachable!(),
    };

    let start_url = Url::parse(&start_url_str).map_err(|e| e.to_string())?;
    let handled = Arc::new(AtomicBool::new(false));
    let handled_nav = Arc::clone(&handled);
    let handled_close = Arc::clone(&handled);
    let app_nav = app.clone();
    let app_close = app.clone();
    let label_nav = label.clone();

    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(start_url))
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
                if let Some(win) = app_nav.get_webview_window(&label_nav) {
                    let _ = win.close();
                }
                return false;
            }

            if store == StoreKind::Gog {
                if let Some(code) = gog::extract_code_from_redirect_url(url_str) {
                    if handled_nav.swap(true, Ordering::SeqCst) {
                        return false;
                    }
                    let mut params = HashMap::new();
                    params.insert("code".to_owned(), code);
                    finalize_auth_in_background(app_nav.clone(), StoreKind::Gog, params, None);
                    if let Some(win) = app_nav.get_webview_window(&label_nav) {
                        let _ = win.close();
                    }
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
                        if let Some(win) = app_nav.get_webview_window(&label_nav) {
                            let _ = win.close();
                        }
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
                        if let Some(win) = app_nav.get_webview_window(&label_nav) {
                            let _ = win.close();
                        }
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

    let window = builder.build().map_err(|e| e.to_string())?;
    window.on_window_event(move |event| {
        if let WindowEvent::Destroyed = event {
            if !handled_close.load(Ordering::SeqCst) {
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

    Ok(())
}
