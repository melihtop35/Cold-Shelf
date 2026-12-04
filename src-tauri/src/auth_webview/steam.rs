//! Steam WebView session extraction script, native cookie verifier & credential finalization.

use coldshelf_core::accounts::link_steam_session_with_progress;
use coldshelf_core::accounts::steam::parse_steam_async_config_token;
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

/// Parses a `steamLoginSecure` cookie value (`<steamId64>||<jwt>` or `<steamId64>%7C%7C<jwt>`).
pub(crate) fn parse_steam_login_secure_cookie(raw_value: &str) -> Option<(String, String)> {
    let trimmed = raw_value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let decoded = if trimmed.contains("||") {
        trimmed.to_owned()
    } else {
        let idx = trimmed.to_ascii_lowercase().find("%7c%7c")?;
        format!("{}||{}", &trimmed[..idx], &trimmed[idx + 6..])
    };
    let (steam_id, jwt) = decoded.split_once("||")?;
    let steam_id = steam_id.trim();
    let jwt = jwt.trim();
    if steam_id.len() < 16 || !steam_id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if jwt.is_empty() || !jwt.contains('.') {
        return None;
    }
    Some((steam_id.to_owned(), jwt.to_owned()))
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

/// Verifies WebView2 Steam session cookies against Steam's authenticated endpoints so stale
/// pre-existing cookies never trigger a false login. Returns `(steam_id64, persona, token, cookie_header)`.
pub(crate) fn verify_steam_cookies_for_session(
    store_cookie_header: &str,
    community_cookie_header: &str,
    fallback_steam_id: &str,
) -> Option<(String, Option<String>, String, String)> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(STEAM_VERIFY_UA)
        .build()
        .ok()?;

    let mut store_token: Option<String> = None;
    if !store_cookie_header.trim().is_empty() {
        if let Ok(resp) = client
            .get("https://store.steampowered.com/pointssummary/ajaxgetasyncconfig")
            .header("Cookie", store_cookie_header)
            .send()
        {
            if resp.status().is_success() {
                if let Ok(body) = resp.text() {
                    store_token = parse_steam_async_config_token(&body);
                }
            }
        }
    }

    let mut community_session: Option<(String, Option<String>, String)> = None;
    if !community_cookie_header.trim().is_empty() {
        if let Ok(resp) = client
            .get("https://steamcommunity.com/chat/clientjstoken")
            .header("Cookie", community_cookie_header)
            .send()
        {
            if resp.status().is_success() {
                if let Ok(body) = resp.text() {
                    community_session = parse_client_js_token_response(&body);
                }
            }
        }
    }

    let token = store_token.or_else(|| community_session.as_ref().map(|s| s.2.clone()))?;
    let steam_id = community_session
        .as_ref()
        .map(|s| s.0.clone())
        .filter(|id| !id.is_empty())
        .or_else(|| {
            let trimmed = fallback_steam_id.trim();
            (trimmed.len() >= 16 && trimmed.chars().all(|c| c.is_ascii_digit()))
                .then(|| trimmed.to_owned())
        })?;
    let persona = community_session.and_then(|s| s.1);
    let best_cookie = if !community_cookie_header.trim().is_empty() {
        community_cookie_header.to_owned()
    } else {
        store_cookie_header.to_owned()
    };

    Some((steam_id, persona, token, best_cookie))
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
    q.set('steamid', String(steamId));
    if (persona) q.set('persona', String(persona));
    if (token) q.set('token', String(token));
    if (!token && gamesJson) q.set('games', String(gamesJson));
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
    if (ctx.steamId && ctx.token) {
      emitSteam(ctx.steamId, ctx.persona, ctx.token, '');
      return;
    }

    var now = Date.now();
    if (isDomain('steampowered.com') && window.fetch && !cfgInFlight && now - lastCfgAttemptMs >= 2500) {
      cfgInFlight = true;
      lastCfgAttemptMs = now;
      window.fetch('https://store.steampowered.com/pointssummary/ajaxgetasyncconfig', { credentials: 'include' })
        .then(function (r) { return r.json(); })
        .then(function (d) {
          var tok = d && d.data && d.data.webapi_token;
          var sid = ctx.steamId || decodeSteamIdFromJwt(tok);
          if (sid && tok) {
            emitSteam(sid, ctx.persona, tok, '');
          } else if (ctx.steamId && ctx.gamesJson) {
            emitSteam(ctx.steamId, ctx.persona, '', ctx.gamesJson);
          } else if (ctx.steamId && path.indexOf('/account') !== 0) {
            window.location.href = 'https://steamcommunity.com/profiles/' + ctx.steamId + '/games/?tab=all';
          }
        })
        .catch(function () {})
        .finally(function () { cfgInFlight = false; });
      return;
    }

    if (ctx.steamId && ctx.gamesJson) {
      emitSteam(ctx.steamId, ctx.persona, '', ctx.gamesJson);
      return;
    }

    if (isDomain('steamcommunity.com') && window.fetch && !commInFlight && now - lastCommAttemptMs >= 2500) {
      commInFlight = true;
      lastCommAttemptMs = now;
      window.fetch('https://steamcommunity.com/chat/clientjstoken', { credentials: 'include' })
        .then(function (r) { return r.json(); })
        .then(function (d) {
          var tok = d && d.token;
          var sid = (d && d.steamid) || ctx.steamId || decodeSteamIdFromJwt(tok);
          if (d && d.logged_in && sid && tok) {
            emitSteam(sid, d.account_name || ctx.persona || '', tok, '');
          } else if (d && d.logged_in && path.indexOf('/games') === -1) {
            window.location.href = 'https://steamcommunity.com/my/games/?tab=all';
          }
        })
        .catch(function () {})
        .finally(function () { commInFlight = false; });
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
        assert!(script.contains("if (!token && gamesJson)"));
        assert!(script.contains("lastCfgAttemptMs"));
    }
}
