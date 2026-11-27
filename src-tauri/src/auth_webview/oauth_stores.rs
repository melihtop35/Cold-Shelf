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

fn amazon_init_script() -> &'static str {
    r#"(function () {
  var sent = false;
  function tryExtractAmazon() {
    if (sent) return;
    var host = (window.location.hostname || '').toLowerCase();
    var path = window.location.pathname || '';
    if (host.indexOf('.amazon.') === -1 && !host.endsWith('amazon.com')) return;
    var qParams = new URLSearchParams(window.location.search || '');
    var code = qParams.get('openid.oa2.authorization_code');
    if (!code && path.indexOf('/ap/maplanding') !== -1) {
      code = qParams.get('code');
    }
    if (!code && window.location.hash && window.location.hash.length > 1) {
      var hp = new URLSearchParams(window.location.hash.slice(1));
      code = hp.get('openid.oa2.authorization_code') || hp.get('code');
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
    q.set('token', String(tok));
    window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
  }
  function tryExtractEa() {
    if (sent) return;
    var host = (window.location.hostname || '').toLowerCase();
    var path = window.location.pathname || '';
    var hash = window.location.hash || '';
    if (hash.indexOf('access_token=') !== -1) {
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
  var readySeenAt = 0;
  var captured = { ticket: '', sessionId: '', userId: '', label: '' };
  function ingestSessionObj(obj) {
    if (!obj || typeof obj !== 'object') return;
    if (obj.ticket && !captured.ticket) captured.ticket = String(obj.ticket);
    if (obj.sessionId && !captured.sessionId) captured.sessionId = String(obj.sessionId);
    if (obj.userId && !captured.userId) captured.userId = String(obj.userId);
    if ((obj.nameOnPlatform || obj.username) && !captured.label) {
      captured.label = String(obj.nameOnPlatform || obj.username);
    }
  }
  if (window.fetch) {
    var origFetch = window.fetch;
    window.fetch = function () {
      return origFetch.apply(this, arguments).then(function (resp) {
        try {
          if (resp && resp.url && resp.url.indexOf('/profiles/sessions') !== -1 && resp.clone) {
            resp.clone().json().then(ingestSessionObj).catch(function () {});
          }
        } catch (_) {}
        return resp;
      });
    };
  }
  if (window.XMLHttpRequest && window.XMLHttpRequest.prototype) {
    var origOpen = window.XMLHttpRequest.prototype.open;
    var origSend = window.XMLHttpRequest.prototype.send;
    window.XMLHttpRequest.prototype.open = function (method, url) {
      this.__cs_url = String(url || '');
      return origOpen.apply(this, arguments);
    };
    window.XMLHttpRequest.prototype.send = function () {
      this.addEventListener('load', function () {
        try {
          if (this.__cs_url && this.__cs_url.indexOf('/profiles/sessions') !== -1 && this.responseText) {
            ingestSessionObj(JSON.parse(this.responseText));
          }
        } catch (_) {}
      });
      return origSend.apply(this, arguments);
    };
  }
  function scanStorage(st) {
    if (!st) return;
    try {
      for (var i = 0; i < st.length; i++) {
        var k = st.key(i) || '';
        var v = st.getItem(k) || '';
        if (v && (v.charAt(0) === '{' || v.charAt(0) === '[')) {
          try {
            var obj = JSON.parse(v);
            ingestSessionObj(obj);
            if (obj && typeof obj === 'object') {
              Object.keys(obj).forEach(function (subKey) {
                ingestSessionObj(obj[subKey]);
              });
            }
          } catch (_) {}
        }
      }
    } catch (_) {}
  }
  function tryExtractUbisoft() {
    if (sent) return;
    scanStorage(window.localStorage);
    scanStorage(window.sessionStorage);
    var host = (window.location.hostname || '').toLowerCase();
    var path = window.location.pathname || '';
    if (host.endsWith('ubisoft.com') && path.indexOf('/login') === -1) {
      if (!readySeenAt) readySeenAt = Date.now();
      var el = document.querySelector('[data-testid="username"], .username, .ubi-username');
      if (!captured.label && el) captured.label = (el.textContent || '').trim();
      var waitedEnough = Date.now() - readySeenAt > 4000;
      if (captured.ticket || (captured.label && waitedEnough)) {
        sent = true;
        var q = new URLSearchParams();
        q.set('store', 'ubisoft');
        if (captured.label) q.set('label', captured.label);
        if (captured.ticket) q.set('token', captured.ticket);
        if (captured.sessionId) q.set('session_id', captured.sessionId);
        if (captured.userId) q.set('user_id', captured.userId);
        window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
      }
    }
  }
  window.addEventListener('DOMContentLoaded', tryExtractUbisoft);
  setInterval(tryExtractUbisoft, 800);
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

pub(crate) fn store_launch_config(store: StoreKind) -> (String, Option<&'static str>) {
    match store {
        StoreKind::Steam => (
            "https://store.steampowered.com/login/?redir=account%2F".to_owned(),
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
        StoreKind::Ubisoft => (
            ubisoft::login_url().to_owned(),
            Some(ubisoft_init_script()),
        ),
        StoreKind::Xbox => (xbox::login_url(), Some(xbox_init_script())),
        StoreKind::Playstation => (
            playstation::login_url().to_owned(),
            Some(playstation_init_script()),
        ),
        StoreKind::Manual => unreachable!(),
    }
}

pub(crate) fn finalize_auth_in_background(
    app: AppHandle,
    store: StoreKind,
    params: HashMap<String, String>,
    amazon_error_note: Option<String>,
) {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let (amazon_paths, ea_paths, ubisoft_paths, include_xbox_game_pass) = state
            .settings
            .lock()
            .map(|s| {
                (
                    s.amazon_paths.clone(),
                    s.ea_paths.clone(),
                    s.ubisoft_paths.clone(),
                    s.include_xbox_game_pass,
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
                let code = params.get("code").map(String::as_str).unwrap_or("");
                let mut catalog =
                    ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
                link_gog_account_with_progress(&mut catalog, code, Some(&progress_cb))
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
                    let is_fallback = amazon_error_note.is_some();
                    link_amazon_with_fallback(
                        &mut catalog,
                        &amazon_paths,
                        Vec::new(),
                        amazon_error_note,
                    )
                    .map(|(info, _)| (info, is_fallback))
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
                if let Some(code) = params
                    .get("code")
                    .map(String::as_str)
                    .filter(|s| !s.is_empty())
                {
                    let (info, _) = link_xbox_oauth_code_with_options(
                        &mut catalog,
                        code,
                        include_xbox_game_pass,
                        Some(&progress_cb),
                    )
                    .map_err(|e| e.to_string())?;
                    append_log(
                        "INFO",
                        "xbox_sync",
                        &format!(
                            "linked={} count={} note={}",
                            info.linked,
                            info.owned_count,
                            info.status_note.as_deref().unwrap_or("none")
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
                let online_id = params.get("online_id").map(String::as_str);
                let account_id = params.get("account_id").map(String::as_str);
                let token = params.get("token").map(String::as_str);
                let games = params.get("games").map(String::as_str);
                let mut catalog =
                    ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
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
                append_log("WARN", "auth_webview", &format!("{}: {err}", store.as_str()));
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
