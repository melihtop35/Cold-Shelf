//! Steam WebView session extraction script, native cookie verifier & credential finalization.

use coldshelf_core::accounts::link_steam_session_with_progress;
use coldshelf_core::accounts::steam::{
    fetch_owned_games_from_community_page, fetch_owned_games_with_access_token,
};
pub(crate) use coldshelf_core::accounts::steam::parse_steam_login_secure_cookie;
use coldshelf_core::{AccountSyncProgress, ColdShelfCatalog, LinkedAccountInfo};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

const STEAM_VERIFY_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Deserialize)]
struct ClientJsTokenPayload {
    #[serde(default)]
    logged_in: bool,
    #[serde(default)]
    steamid: Option<String>,
    #[serde(default)]
    account_name: Option<String>,
    #[serde(default)]
    token: Option<String>,
}

/// Parses a `https://steamcommunity.com/chat/clientjstoken` JSON payload when logged in.
pub(crate) fn parse_client_js_token_response(
    raw_json: &str,
) -> Option<(String, Option<String>, String)> {
    let parsed: ClientJsTokenPayload = serde_json::from_str(raw_json).ok()?;
    if !parsed.logged_in {
        return None;
    }
    let steam_id = parsed.steamid?.trim().to_owned();
    if steam_id.len() < 16 || !steam_id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let token = parsed.token?.trim().to_owned();
    if token.is_empty() {
        return None;
    }
    let persona = parsed
        .account_name
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    Some((steam_id, persona, token))
}

/// Filters a full WebView2 `Cookie` header down to only the Steam auth cookies needed for
/// community/store verification so the secret fits comfortably inside Windows Credential Manager (~2560 B).
pub(crate) fn filter_essential_steam_cookies(raw_cookie_header: &str) -> String {
    const KEEP: [&str; 4] = [
        "steamLoginSecure",
        "sessionid",
        "steamRememberLogin",
        "steamCountry",
    ];
    let mut kept = Vec::new();
    for part in raw_cookie_header.split(';') {
        let trimmed = part.trim();
        if let Some((name, _)) = trimmed.split_once('=') {
            let name = name.trim();
            if KEEP.iter().any(|k| k.eq_ignore_ascii_case(name)) {
                kept.push(trimmed);
            }
        }
    }
    kept.join("; ")
}

/// Verifies WebView2 Steam Community session cookies against Steam endpoints so stale
/// pre-existing cookies never trigger a false login, and confirms actual owned-games access.
/// Returns `(steam_id64, persona, optional_verified_token, essential_cookie_header)`.
pub(crate) fn verify_steam_cookies_for_session(
    community_cookie_header: &str,
    fallback_steam_id: &str,
) -> Option<(String, Option<String>, Option<String>, String)> {
    let essential_cookie = filter_essential_steam_cookies(community_cookie_header);
    if essential_cookie.is_empty() {
        return None;
    }

    let cookie_login_secure = community_cookie_header
        .split(';')
        .map(str::trim)
        .find_map(|part| {
            let (name, val) = part.split_once('=')?;
            name.trim()
                .eq_ignore_ascii_case("steamLoginSecure")
                .then_some(val.trim())
        })
        .and_then(parse_steam_login_secure_cookie);

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(STEAM_VERIFY_UA)
        .build()
        .ok()?;

    let mut community_identity: Option<(String, Option<String>)> = None;
    if let Ok(resp) = client
        .get("https://steamcommunity.com/chat/clientjstoken")
        .header("Cookie", &essential_cookie)
        .send()
    {
        if resp.status().is_success() {
            if let Ok(body) = resp.text() {
                if let Some((sid, persona, _chat_tok)) = parse_client_js_token_response(&body) {
                    community_identity = Some((sid, persona));
                }
            }
        }
    }

    let steam_id = community_identity
        .as_ref()
        .map(|s| s.0.clone())
        .filter(|id| !id.is_empty())
        .or_else(|| cookie_login_secure.as_ref().map(|(sid, _)| sid.clone()))
        .or_else(|| {
            let trimmed = fallback_steam_id.trim();
            (trimmed.len() >= 16 && trimmed.chars().all(|c| c.is_ascii_digit()))
                .then(|| trimmed.to_owned())
        })?;
    let persona = community_identity.and_then(|s| s.1);

    if fetch_owned_games_from_community_page(&steam_id, &essential_cookie).is_ok() {
        return Some((steam_id, persona, None, essential_cookie));
    }

    if let Some((_, jwt)) = cookie_login_secure {
        if fetch_owned_games_with_access_token(&steam_id, &jwt).is_ok() {
            return Some((steam_id, persona, Some(jwt), essential_cookie));
        }
    }

    None
}

pub(crate) fn steam_init_script() -> &'static str {
    r#"(function () {
  var sent = false;
  var cfgInFlight = false;
  var lastCfgAttemptMs = 0;
  var commInFlight = false;
  var lastCommAttemptMs = 0;

  function decodeSteamIdFromJwt(jwt) {
    try {
      if (!jwt || typeof jwt !== 'string') return '';
      var parts = jwt.split('.');
      if (parts.length < 2) return '';
      var b64 = parts[1].replace(/-/g, '+').replace(/_/g, '/');
      while (b64.length % 4) b64 += '=';
      var payload = JSON.parse(atob(b64));
      if (payload && payload.sub && /^\d{16,20}$/.test(String(payload.sub))) {
        return String(payload.sub);
      }
    } catch (_) {}
    return '';
  }

  function accountIdToSteamId64(accountId) {
    try {
      var n = Number(accountId);
      if (Number.isInteger(n) && n > 0 && typeof BigInt === 'function') {
        return (BigInt('76561197960265728') + BigInt(n)).toString();
      }
    } catch (_) {}
    return '';
  }

  function emitSteam(steamId, persona, token, gamesJson) {
    if (sent || !steamId) return;
    sent = true;
    var q = new URLSearchParams();
    q.set('store', 'steam');
    q.set('nonce', '__COLD_SHELF_CALLBACK_NONCE__');
    q.set('steamid', String(steamId));
    if (persona) q.set('persona', String(persona));
    if (token) q.set('token', String(token));
    if (gamesJson && gamesJson.length <= 45000) q.set('games', String(gamesJson));
    window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
  }

  function extractPageContext() {
    var steamId = '';
    var persona = '';
    var token = '';
    var gamesJson = '';

    var appCfg = document.getElementById('application_config');
    if (appCfg) {
      try {
        var userInfoRaw = appCfg.getAttribute('data-userinfo');
        if (userInfoRaw) {
          var ui = JSON.parse(userInfoRaw);
          if (ui && ui.logged_in) {
            if (ui.steamid && /^\d{16,20}$/.test(String(ui.steamid))) {
              steamId = String(ui.steamid);
            } else if (ui.accountid) {
              steamId = accountIdToSteamId64(ui.accountid);
            }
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

    if (!steamId && typeof window.g_steamID === 'string' && /^\d{16,20}$/.test(window.g_steamID)) {
      steamId = window.g_steamID;
    }
    if (!steamId && typeof window.g_AccountID === 'number' && window.g_AccountID > 0) {
      steamId = accountIdToSteamId64(window.g_AccountID);
    }
    if (!steamId) {
      var profileLink = document.querySelector('a[href*="steamcommunity.com/profiles/"]');
      if (profileLink) {
        var m = (profileLink.getAttribute('href') || '').match(/\/profiles\/(7656\d{13})/);
        if (m) steamId = m[1];
      }
    }
    if (!persona) {
      var pulldown = document.getElementById('account_pulldown') || document.querySelector('.persona_name');
      if (pulldown && pulldown.textContent) {
        persona = pulldown.textContent.trim();
      }
    }
    if (!steamId && token) {
      steamId = decodeSteamIdFromJwt(token);
    }

    var glCfg = document.getElementById('gameslist_config');
    if (glCfg) {
      try {
        var glRaw = glCfg.getAttribute('data-profile-gameslist');
        if (glRaw) {
          var gl = JSON.parse(glRaw);
          if (Array.isArray(gl && gl.rgGames)) {
            gamesJson = JSON.stringify(
              gl.rgGames.slice(0, 2500).map(function (g) { return { appid: g.appid, name: g.name }; })
            );
          }
        }
      } catch (_) {}
    }
    var ssrEl = document.getElementById('valve-ssr-data');
    if (ssrEl && ssrEl.textContent) {
      try {
        var ssr = JSON.parse(ssrEl.textContent);
        if (ssr && ssr.UserConfig && ssr.UserConfig.logged_in) {
          if (!steamId && ssr.UserConfig.steamid && /^\d{16,20}$/.test(String(ssr.UserConfig.steamid))) {
            steamId = String(ssr.UserConfig.steamid);
          } else if (!steamId && ssr.UserConfig.accountid) {
            steamId = accountIdToSteamId64(ssr.UserConfig.accountid);
          }
          if (!persona) {
            persona = String(ssr.UserConfig.persona_name || ssr.UserConfig.account_name || '');
          }
        }
        if (!gamesJson && ssr && ssr.renderContext && ssr.renderContext.queryData) {
          var qd = typeof ssr.renderContext.queryData === 'string'
            ? JSON.parse(ssr.renderContext.queryData)
            : ssr.renderContext.queryData;
          if (qd && Array.isArray(qd.queries)) {
            for (var qi = 0; qi < qd.queries.length; qi++) {
              var q = qd.queries[qi];
              if (q && Array.isArray(q.queryKey) && q.queryKey[0] === 'OwnedGames' && q.state && q.state.status === 'success') {
                var rows = Array.isArray(q.state.data)
                  ? q.state.data
                  : (q.state.data && (q.state.data.games || q.state.data.rgGames));
                if (Array.isArray(rows)) {
                  gamesJson = JSON.stringify(
                    rows.slice(0, 2500).map(function (g) { return { appid: g.appid, name: g.name }; })
                  );
                  break;
                }
              }
            }
          }
        }
      } catch (_) {}
    }

    if (!gamesJson && Array.isArray(window.rgGames)) {
      try {
        gamesJson = JSON.stringify(
          window.rgGames.slice(0, 2500).map(function (g) { return { appid: g.appid, name: g.name }; })
        );
      } catch (_) {}
    }

    return { steamId: steamId, persona: persona, token: token, gamesJson: gamesJson };
  }

  function tryExtractSteam() {
    if (sent) return;
    var host = (window.location.hostname || '').toLowerCase();
    function isDomain(domain) { return host === domain || host.endsWith('.' + domain); }
    if (window.location.protocol !== 'https:' || window.location.port ||
        (!isDomain('steamcommunity.com') && !isDomain('steampowered.com'))) return;
    var path = window.location.pathname || '';
    if (path.indexOf('/login') === 0) return;

    var ctx = extractPageContext();
    var now = Date.now();
    if (isDomain('steampowered.com')) {
      if (ctx.steamId && !cfgInFlight && now - lastCfgAttemptMs >= 4000) {
        cfgInFlight = true;
        lastCfgAttemptMs = now;
        window.location.href = 'https://steamcommunity.com/my/games/?tab=all';
      }
      return;
    }

    if (path.indexOf('/games') === -1) {
      if (ctx.steamId) {
        if (!commInFlight && now - lastCommAttemptMs >= 4000) {
          commInFlight = true;
          lastCommAttemptMs = now;
          window.location.href = 'https://steamcommunity.com/my/games/?tab=all';
        }
      } else if (window.fetch && !commInFlight && now - lastCommAttemptMs >= 2500) {
        commInFlight = true;
        lastCommAttemptMs = now;
        window.fetch('https://steamcommunity.com/chat/clientjstoken', { credentials: 'include' })
          .then(function (r) { return r.json(); })
          .then(function (d) {
            if (d && d.logged_in) {
              window.location.href = 'https://steamcommunity.com/my/games/?tab=all';
            }
          })
          .catch(function () {})
          .finally(function () { commInFlight = false; });
      }
      return;
    }

    if (ctx.steamId && ctx.gamesJson) {
      emitSteam(ctx.steamId, ctx.persona, ctx.token, ctx.gamesJson);
      return;
    }
    if (ctx.steamId && document.readyState === 'complete') {
      emitSteam(ctx.steamId, ctx.persona, ctx.token, '');
      return;
    }
  }
  window.addEventListener('DOMContentLoaded', tryExtractSteam);
  setInterval(tryExtractSteam, 1200);
})();"#
}

pub(crate) fn finalize_steam_auth(
    catalog_path: &Path,
    params: &HashMap<String, String>,
    progress_cb: &dyn Fn(AccountSyncProgress),
) -> Result<(LinkedAccountInfo, bool), String> {
    let steam_id = params.get("steamid").map(String::as_str).unwrap_or("");
    let persona = params.get("persona").map(String::as_str);
    let token = params.get("token").map(String::as_str);
    let cookie = params.get("cookie").map(String::as_str);
    let games = params.get("games").map(String::as_str);
    let mut catalog = ColdShelfCatalog::open(catalog_path).map_err(|e| e.to_string())?;
    link_steam_session_with_progress(
        &mut catalog,
        steam_id,
        persona,
        token,
        cookie,
        games,
        Some(progress_cb),
    )
    .map(|(info, _)| (info, false))
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_steam_login_secure_cookie_encoded_and_plain() {
        assert_eq!(
            parse_steam_login_secure_cookie("76561198000000001%7C%7CeyJhbGciOiJFZERTQSJ9.payload.sig"),
            Some((
                "76561198000000001".to_owned(),
                "eyJhbGciOiJFZERTQSJ9.payload.sig".to_owned(),
            ))
        );
        assert_eq!(
            parse_steam_login_secure_cookie("76561198000000001%7c%7cheader.body.sig"),
            Some(("76561198000000001".to_owned(), "header.body.sig".to_owned()))
        );
        assert_eq!(
            parse_steam_login_secure_cookie("76561198000000001||header.body.sig"),
            Some(("76561198000000001".to_owned(), "header.body.sig".to_owned()))
        );
        assert_eq!(parse_steam_login_secure_cookie(""), None);
        assert_eq!(parse_steam_login_secure_cookie("12345||header.body.sig"), None);
        assert_eq!(parse_steam_login_secure_cookie("76561198000000001||nodots"), None);
    }

    #[test]
    fn parses_client_js_token_response_when_logged_in() {
        let valid = r#"{"logged_in":true,"steamid":"76561198000000001","account_name":"Archivist","token":"tok.abc.def"}"#;
        assert_eq!(
            parse_client_js_token_response(valid),
            Some((
                "76561198000000001".to_owned(),
                Some("Archivist".to_owned()),
                "tok.abc.def".to_owned(),
            ))
        );
        let logged_out = r#"{"logged_in":false,"steamid":"","token":""}"#;
        assert_eq!(parse_client_js_token_response(logged_out), None);
    }

    #[test]
    fn steam_init_script_decodes_jwt_sub_and_avoids_url_bloat() {
        let script = steam_init_script();
        assert!(script.contains("decodeSteamIdFromJwt"));
        assert!(script.contains("payload.sub"));
        assert!(script.contains("valve-ssr-data"));
        assert!(script.contains("gamesJson.length <= 45000"));
        assert!(script.contains("lastCfgAttemptMs"));
        assert!(script.contains("__COLD_SHELF_CALLBACK_NONCE__"));
        assert!(!script.contains("d.token"));
    }

    #[test]
    fn filters_essential_steam_cookies_for_keyring_budget() {
        let raw = "browserid=12345; steamLoginSecure=76561198000000001%7C%7Ctok; timezoneOffset=10800,0; sessionid=abc999; steamCountry=TR%7Cxyz; _ga=foo; steamRememberLogin=76561198000000001%7C%7Crem";
        let filtered = filter_essential_steam_cookies(raw);
        assert_eq!(
            filtered,
            "steamLoginSecure=76561198000000001%7C%7Ctok; sessionid=abc999; steamCountry=TR%7Cxyz; steamRememberLogin=76561198000000001%7C%7Crem"
        );
    }
}
