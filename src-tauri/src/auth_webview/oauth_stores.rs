//! OAuth & session extractors for GOG, Epic, Amazon, EA, Ubisoft, Xbox, and PlayStation.

use super::steam::{finalize_steam_auth, steam_init_script};
use super::{emit_auth_result, emit_sync_progress, AccountAuthEventPayload};
use crate::commands::library::trigger_background_metadata_enrichment;
use crate::diagnostics::append_log;
use crate::state::AppState;
use coldshelf_core::accounts::{
    amazon, ea, epic, gog, link_amazon_oauth_with_progress, link_amazon_with_fallback,
    link_ea_session_with_progress, link_epic_account_with_progress, link_gog_account_with_progress,
    link_playstation_session, link_ubisoft_session_with_progress,
    link_xbox_oauth_code_with_options, link_xbox_session, playstation, ubisoft, xbox,
};
use coldshelf_core::{AccountSyncProgress, ColdShelfCatalog, LinkedAccountInfo, StoreKind};
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

static AMAZON_PKCE_PENDING: std::sync::OnceLock<Mutex<Option<amazon::AmazonPkceChallenge>>> =
    std::sync::OnceLock::new();

fn amazon_pkce_slot() -> &'static Mutex<Option<amazon::AmazonPkceChallenge>> {
    AMAZON_PKCE_PENDING.get_or_init(|| Mutex::new(None))
}

fn check_playstation_account(existing: Option<&str>, current: &str) -> Result<(), String> {
    if !existing.is_some_and(|label| label.eq_ignore_ascii_case(current)) {
        return Err(
            "Disconnect the existing PlayStation account before linking a different account."
                .to_owned(),
        );
    }
    Ok(())
}

/// Exchanges WebView2 `accounts.ea.com` session cookies (`remid`/`sid`) for an `ORIGIN_JS_SDK`
/// OAuth access token via EA's silent `prompt=none` endpoint without depending on DOM redirects.
pub(crate) fn exchange_ea_cookies_for_token(accounts_cookie_header: &str) -> Option<String> {
    if accounts_cookie_header.trim().is_empty() {
        return None;
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    let resp = client
        .get(ea::silent_token_url())
        .header(reqwest::header::COOKIE, accounts_cookie_header)
        .send()
        .ok()?;
    if let Some(loc) = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(tok) = ea::extract_access_token_from_url_or_json(loc) {
            return Some(tok);
        }
    }
    let body = resp.text().ok()?;
    ea::extract_access_token_from_url_or_json(&body)
}

/// Fetches and validates a PlayStation NPSSO token directly from Sony's `ssocookie` endpoint
/// using WebView2's native `ca.account.sony.com` cookies (avoids cross-origin CORS limits).
pub(crate) fn verify_psn_cookies_for_npsso(sony_cookie_header: &str) -> Option<String> {
    if sony_cookie_header.trim().is_empty() {
        return None;
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .ok()?;
    let resp = client
        .get(playstation::sso_cookie_url())
        .header(reqwest::header::COOKIE, sony_cookie_header)
        .send()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = resp.text().ok()?;
    playstation::extract_npsso_token(&body).ok()
}

fn epic_init_script() -> &'static str {
    include_str!("epic_init.js")
}

fn amazon_init_script() -> &'static str {
    r#"(function () {
  var sent = false;
  function tryExtractAmazon() {
    if (sent) return;
    var host = (window.location.hostname || '').toLowerCase();
    var path = window.location.pathname || '';
    var domains = ['amazon.com', 'amazon.com.tr', 'amazon.co.uk', 'amazon.de', 'amazon.fr',
      'amazon.it', 'amazon.es', 'amazon.co.jp', 'amazon.ca', 'amazon.com.au', 'amazon.com.br',
      'amazon.in', 'amazon.nl', 'amazon.se', 'amazon.pl', 'amazon.sg', 'amazon.ae',
      'amazon.sa', 'amazon.com.mx', 'amazon.com.be', 'amazon.eg'];
    if (window.location.protocol !== 'https:' || window.location.port ||
        !domains.some(function (d) { return host === d || host.endsWith('.' + d); })) return;
    var qParams = new URLSearchParams(window.location.search || '');
    var code = qParams.get('openid.oa2.authorization_code');
    if (!code && path === '/ap/maplanding') {
      code = qParams.get('code');
    }
    if (!code && window.location.hash && window.location.hash.length > 1) {
      var hp = new URLSearchParams(window.location.hash.slice(1));
      code = hp.get('openid.oa2.authorization_code');
      if (!code && path === '/ap/maplanding') code = hp.get('code');
    }
    if (code) {
      sent = true;
      var q = new URLSearchParams();
      q.set('store', 'amazon');
      q.set('code', String(code));
      window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
    }
  }
  window.addEventListener('DOMContentLoaded', tryExtractAmazon);
  setInterval(tryExtractAmazon, 600);
})();"#
}

fn ea_init_script() -> &'static str {
    r#"(function () {
  var sent = false;
  function emitEaToken(tok) {
    if (sent || !tok) return;
    sent = true;
    var q = new URLSearchParams();
    q.set('store', 'ea');
    q.set('nonce', '__COLD_SHELF_CALLBACK_NONCE__');
    q.set('token', String(tok));
    window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
  }
  function tryExtractEa() {
    if (sent) return;
    var host = (window.location.hostname || '').toLowerCase();
    var path = window.location.pathname || '';
    var hash = window.location.hash || '';
    if (window.location.protocol === 'https:' && !window.location.port &&
        host === 'accounts.ea.com' && path === '/connect/auth' && hash.indexOf('access_token=') !== -1) {
      var hp = new URLSearchParams(hash.slice(1));
      var hTok = hp.get('access_token');
      if (hTok) {
        emitEaToken(hTok);
        return;
      }
    }
    if (host === 'accounts.ea.com' && path.indexOf('/connect/auth') === 0) {
      var text = (document.body && (document.body.innerText || document.body.textContent)) || '';
      if (text.indexOf('access_token') !== -1) {
        try {
          var parsed = JSON.parse(text);
          if (parsed && parsed.access_token) {
            emitEaToken(parsed.access_token);
            return;
          }
        } catch (_) {}
      }
    }
    var isEaPortal = (host === 'www.ea.com' || host === 'myaccount.ea.com' || host.endsWith('.ea.com')) &&
      host !== 'signin.ea.com' && host !== 'accounts.ea.com';
    if (isEaPortal && (path === '/login_check' || path.indexOf('/login') !== 0)) {
      var tried = false;
      try {
        tried = window.sessionStorage.getItem('cs_ea_token_exchange_tried') === '1';
      } catch (_) {}
      if (!tried) {
        try { window.sessionStorage.setItem('cs_ea_token_exchange_tried', '1'); } catch (_) {}
        window.location.href = 'https://accounts.ea.com/connect/auth?client_id=ORIGIN_JS_SDK&response_type=token&redirect_uri=nucleus:rest&prompt=none';
        return;
      }
      var label = '';
      var el = document.querySelector('[data-ea-id], [data-testid="profile-username"], .ea-username');
      if (el) label = (el.textContent || el.getAttribute('data-ea-id') || '').trim();
      var hasSessionCookie = document.cookie.indexOf('remid=') !== -1 || document.cookie.indexOf('sid=') !== -1 || Boolean(label);
      if (hasSessionCookie && label) {
        sent = true;
        var q3 = new URLSearchParams();
        q3.set('store', 'ea');
        q3.set('nonce', '__COLD_SHELF_CALLBACK_NONCE__');
        q3.set('label', label);
        window.location.href = 'https://coldshelf.internal/auth-callback?' + q3.toString();
      }
    }
  }
  window.addEventListener('DOMContentLoaded', tryExtractEa);
  setInterval(tryExtractEa, 750);
})();"#
}

fn ubisoft_init_script() -> &'static str {
    r#"(function () {
  var sent = false;
  window.__coldShelfUbisoftComplete = function () {
    if (sent) return;
    var session;
    try {
      if (window.location.hostname === 'connect.ubisoft.com') {
        session = JSON.parse(window.localStorage.getItem('PRODloginData') || 'null');
      }
    } catch (_) {}
    var q = new URLSearchParams();
    q.set('store', 'ubisoft');
    q.set('nonce', '__COLD_SHELF_CALLBACK_NONCE__');
    if (session && typeof session.ticket === 'string' && session.ticket.trim() &&
        (!session.expirationDate || session.expirationDate > Date.now())) {
      q.set('token', session.ticket);
      if (session.sessionId) q.set('session_id', String(session.sessionId));
      if (session.userId) q.set('user_id', String(session.userId));
      if (session.nameOnPlatform || session.username) q.set('label', String(session.nameOnPlatform || session.username));
    } else {
      q.set('error', 'Ubisoft login completed, but no valid session ticket was found. Please sign in again.');
    }
    sent = true;
    window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
  };
})();"#
}

fn xbox_init_script() -> &'static str {
    r#"(function () {
  var sent = false;
  function tryExtractXbox() {
    if (sent) return;
    var host = (window.location.hostname || '').toLowerCase();
    var path = window.location.pathname || '';
    if (window.location.protocol === 'https:' && !window.location.port &&
        (host === 'xbox.com' || host.endsWith('.xbox.com')) && path.indexOf('/auth/') === -1) {
      var gtEl = document.querySelector('#mectrl_currentAccount_primary, [data-testid="gamertag"]');
      var gamertag = gtEl ? (gtEl.textContent || '').trim() : '';
      if (gamertag) {
        sent = true;
        var q = new URLSearchParams();
        q.set('store', 'xbox');
        q.set('nonce', '__COLD_SHELF_CALLBACK_NONCE__');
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
  var navigatedSso = false;
  function tryExtractPsn() {
    if (sent) return;
    var host = (window.location.hostname || '').toLowerCase();
    var path = window.location.pathname || '';
    if (window.location.protocol !== 'https:' || window.location.port) return;

    if (host === 'ca.account.sony.com' && path === '/api/v1/ssocookie') {
      var text = (document.body && (document.body.innerText || document.body.textContent)) || '';
      try {
        var parsed = JSON.parse(text);
        if (parsed && parsed.npsso) {
          sent = true;
          var q1 = new URLSearchParams();
          q1.set('store', 'playstation');
          q1.set('nonce', '__COLD_SHELF_CALLBACK_NONCE__');
          q1.set('token', String(parsed.npsso));
          try {
            var savedId = window.sessionStorage.getItem('cs_psn_online_id');
            if (savedId) q1.set('online_id', savedId);
          } catch (_) {}
          window.location.href = 'https://coldshelf.internal/auth-callback?' + q1.toString();
        }
      } catch (_) {}
      return;
    }

    if ((host === 'playstation.com' || host.endsWith('.playstation.com')) && !navigatedSso) {
      var idEl = document.querySelector('[data-qa="shared-nav-account-online-id"], .psw-online-id');
      var onlineId = idEl ? (idEl.textContent || '').trim() : '';
      if (onlineId) {
        navigatedSso = true;
        try {
          window.sessionStorage.setItem('cs_psn_online_id', onlineId);
        } catch (_) {}
        window.location.href = 'https://ca.account.sony.com/api/v1/ssocookie';
      }
    }
  }
  window.addEventListener('DOMContentLoaded', tryExtractPsn);
  setInterval(tryExtractPsn, 1000);
})();"#
}

pub(crate) fn store_launch_config(store: StoreKind) -> (String, Option<&'static str>) {
    match store {
        StoreKind::Steam => (
            "https://steamcommunity.com/login/home/?goto=my%2Fgames%2F%3Ftab%3Dall".to_owned(),
            Some(steam_init_script()),
        ),
        StoreKind::Gog => (gog::authorization_url(), None),
        StoreKind::Epic => (
            epic::authorization_url().to_owned(),
            Some(epic_init_script()),
        ),
        StoreKind::Amazon => {
            let pkce = amazon::build_pkce_challenge();
            let url = pkce.auth_url.clone();
            if let Ok(mut guard) = amazon_pkce_slot().lock() {
                *guard = Some(pkce);
            }
            (url, Some(amazon_init_script()))
        }
        StoreKind::Ea => (ea::login_url().to_owned(), Some(ea_init_script())),
        StoreKind::Ubisoft => (ubisoft::login_url().to_owned(), Some(ubisoft_init_script())),
        StoreKind::Xbox => (xbox::login_url(), Some(xbox_init_script())),
        StoreKind::Playstation => (
            playstation::login_url().to_owned(),
            Some(playstation_init_script()),
        ),
        StoreKind::Manual => unreachable!(),
    }
}

fn sanitize_auth_log_error(err: &str) -> String {
    let sanitized: String = err
        .split_whitespace()
        .map(|tok| {
            if tok.starts_with("http://") || tok.starts_with("https://") {
                tok.split_once('?').map_or(tok, |(base, _)| base)
            } else {
                tok
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    sanitized.chars().take(240).collect()
}

pub(crate) fn finalize_auth_in_background(
    app: AppHandle,
    store: StoreKind,
    params: HashMap<String, String>,
    amazon_error_note: Option<String>,
) {
    tauri::async_runtime::spawn_blocking(move || {
        let operations = super::store_operations(store);
        let _operation_lock = operations.map(|ops| ops.blocking_lock());
        if let Some(ops) = operations {
            if params
                .get("generation")
                .and_then(|value| value.parse::<u64>().ok())
                != Some(ops.generation())
            {
                return;
            }
        }
        let _gog_lock = if store == StoreKind::Gog {
            let Ok(guard) = super::GOG_OPERATION_LOCK.lock() else {
                emit_auth_result(
                    &app,
                    AccountAuthEventPayload {
                        store,
                        status: "error".to_owned(),
                        account: None,
                        message: Some("GOG operation lock failed".to_owned()),
                    },
                );
                return;
            };
            if params
                .get("generation")
                .and_then(|value| value.parse::<u64>().ok())
                != Some(super::gog_generation())
            {
                return;
            }
            Some(guard)
        } else {
            None
        };
        let state = app.state::<AppState>();
        let (amazon_paths, ea_paths, ubisoft_paths) = state
            .settings
            .lock()
            .map(|s| {
                (
                    s.amazon_paths.clone(),
                    s.ea_paths.clone(),
                    s.ubisoft_paths.clone(),
                )
            })
            .unwrap_or_default();

        let app_prog = app.clone();
        let progress_cb = move |p: AccountSyncProgress| {
            emit_sync_progress(&app_prog, p);
        };

        let result: Result<(LinkedAccountInfo, bool), String> = (|| match store {
            StoreKind::Steam => finalize_steam_auth(&state.catalog_path, &params, &progress_cb),
            StoreKind::Gog => {
                let session: gog::GogWebSession =
                    serde_json::from_str(params.get("session").ok_or("GOG session missing")?)
                        .map_err(|_| "GOG session is invalid".to_owned())?;
                let mut catalog =
                    ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
                link_gog_account_with_progress(&mut catalog, &session, Some(&progress_cb))
                    .map(|(info, _)| (info, false))
                    .map_err(|e| e.to_string())
            }
            StoreKind::Epic => {
                let code = params.get("code").map(String::as_str).unwrap_or("");
                let mut catalog =
                    ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
                link_epic_account_with_progress(&mut catalog, code, Some(&progress_cb))
                    .map(|(info, _)| (info, false))
                    .map_err(|e| e.to_string())
            }
            StoreKind::Amazon => {
                let mut catalog =
                    ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
                let pending_pkce = amazon_pkce_slot()
                    .lock()
                    .ok()
                    .and_then(|mut guard| guard.take());
                if let (Some(code), Some(pkce)) = (
                    params
                        .get("code")
                        .map(String::as_str)
                        .filter(|s| !s.is_empty()),
                    pending_pkce,
                ) {
                    match link_amazon_oauth_with_progress(
                        &mut catalog,
                        code,
                        &pkce,
                        &amazon_paths,
                        Some(&progress_cb),
                    ) {
                        Ok((info, _)) => Ok((info, false)),
                        Err(err) => link_amazon_with_fallback(
                            &mut catalog,
                            &amazon_paths,
                            Vec::new(),
                            Some(format!(
                                "Amazon API sync fallback ({err}); synced local Amazon Games catalog."
                            )),
                        )
                        .map(|(info, _)| (info, true))
                        .map_err(|e| e.to_string()),
                    }
                } else {
                    link_amazon_with_fallback(
                        &mut catalog,
                        &amazon_paths,
                        Vec::new(),
                        Some(amazon_error_note.unwrap_or_else(|| {
                            "Amazon authorization could not be completed; synced local Amazon Games catalog instead.".to_owned()
                        })),
                    )
                    .map(|(info, _)| (info, true))
                    .map_err(|e| e.to_string())
                }
            }
            StoreKind::Ea => {
                let label = params.get("label").map(String::as_str);
                let token = params.get("token").map(String::as_str);
                let games = params.get("games").map(String::as_str);
                let mut catalog =
                    ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
                link_ea_session_with_progress(
                    &mut catalog,
                    label,
                    token,
                    games,
                    &ea_paths,
                    Some(&progress_cb),
                )
                .map(|(info, _)| (info, false))
                .map_err(|e| e.to_string())
            }
            StoreKind::Ubisoft => {
                if let Some(error) = params.get("error") {
                    return Err(error.clone());
                }
                let label = params.get("label").map(String::as_str);
                let token = params.get("token").map(String::as_str);
                let session_id = params.get("session_id").map(String::as_str);
                let user_id = params.get("user_id").map(String::as_str);
                let games = params.get("games").map(String::as_str);
                let mut catalog =
                    ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
                link_ubisoft_session_with_progress(
                    &mut catalog,
                    label,
                    token,
                    session_id,
                    user_id,
                    games,
                    &ubisoft_paths,
                    Some(&progress_cb),
                )
                .map(|(info, _)| (info, false))
                .map_err(|e| e.to_string())
            }
            StoreKind::Xbox => {
                let mut catalog =
                    ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
                let include_game_pass = state
                    .settings
                    .lock()
                    .map(|settings| settings.include_xbox_game_pass)
                    .map_err(|e| e.to_string())?;
                if let Some(code) = params
                    .get("code")
                    .map(String::as_str)
                    .filter(|s| !s.is_empty())
                {
                    let (info, _) = link_xbox_oauth_code_with_options(
                        &mut catalog,
                        code,
                        include_game_pass,
                        Some(&progress_cb),
                    )
                    .map_err(|e| e.to_string())?;
                    append_log(
                        "INFO",
                        "xbox_sync",
                        &format!(
                            "linked={} count={} has_note={}",
                            info.linked,
                            info.owned_count,
                            info.status_note.is_some()
                        ),
                    );
                    Ok((info, false))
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
                let online_id = params
                    .get("online_id")
                    .map(String::as_str)
                    .map(str::trim)
                    .filter(|id| !id.is_empty());
                let token = params
                    .get("token")
                    .map(String::as_str)
                    .filter(|token| !token.trim().is_empty())
                    .ok_or("Could not read the PlayStation session; please sign in again")?;
                let existing_label: Option<String> = {
                    let settings = state.settings.lock().map_err(|e| e.to_string())?;
                    settings
                        .linked_accounts
                        .iter()
                        .find(|account| account.store == StoreKind::Playstation)
                        .map(|account| account.account_label.clone().unwrap_or_default())
                };
                if let Some(ref existing) = existing_label {
                    let existing_opt = (!existing.is_empty()).then_some(existing.as_str());
                    if let Some(id) = online_id {
                        check_playstation_account(existing_opt, id)?;
                    } else {
                        let snapshot = playstation::fetch_library_with_npsso(token)
                            .map_err(|e| e.to_string())?;
                        let resolved_id = snapshot.online_id.as_deref().unwrap_or("");
                        check_playstation_account(existing_opt, resolved_id)?;
                    }
                }
                let mut catalog =
                    ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
                link_playstation_session(&mut catalog, online_id, None, Some(token), None)
                    .map(|(info, _)| (info, false))
                    .map_err(|e| e.to_string())
            }

            StoreKind::Manual => Err("Manual store does not support webview login".to_owned()),
        })();

        if operations.is_some_and(|ops| {
            params
                .get("generation")
                .and_then(|value| value.parse::<u64>().ok())
                != Some(ops.generation())
        }) {
            return;
        }
        match result {
            Ok((info, is_fallback)) => {
                if let Err(e) = state.upsert_linked_account(info.clone()) {
                    append_log("ERROR", "auth_webview", &e);
                    emit_sync_progress(
                        &app,
                        AccountSyncProgress {
                            store,
                            stage: "error".to_owned(),
                            fetched_count: 0,
                            total_estimated: None,
                            current_page: None,
                            message: Some(e.clone()),
                        },
                    );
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
                append_log(
                    "WARN",
                    "auth_webview",
                    &format!(
                        "{}: authentication or synchronization failed: {}",
                        store.as_str(),
                        sanitize_auth_log_error(&err)
                    ),
                );
                emit_sync_progress(
                    &app,
                    AccountSyncProgress {
                        store,
                        stage: "error".to_owned(),
                        fetched_count: 0,
                        total_estimated: None,
                        current_page: None,
                        message: Some(err.clone()),
                    },
                );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ea_and_ubisoft_callbacks_include_operation_nonce() {
        assert_eq!(ea_init_script().matches("__COLD_SHELF_CALLBACK_NONCE__").count(), 2);
        assert_eq!(ubisoft_init_script().matches("__COLD_SHELF_CALLBACK_NONCE__").count(), 1);
        assert!(super::super::store_operations(StoreKind::Ea).is_some());
        assert!(super::super::store_operations(StoreKind::Ubisoft).is_some());
    }

    #[test]
    fn playstation_relink_rejects_different_account() {
        assert!(check_playstation_account(Some("PlayerOne"), "playerone").is_ok());
        assert!(check_playstation_account(None, "PlayerOne").is_err());
        assert!(check_playstation_account(Some("PlayerOne"), "PlayerTwo").is_err());
    }
}
