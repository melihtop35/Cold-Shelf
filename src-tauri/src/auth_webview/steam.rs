//! Steam WebView session extraction script & credential finalization.

use coldshelf_core::accounts::link_steam_session_with_progress;
use coldshelf_core::{AccountSyncProgress, ColdShelfCatalog, LinkedAccountInfo};
use std::collections::HashMap;
use std::path::Path;

pub(crate) fn steam_init_script() -> &'static str {
    r#"(function () {
  var sent = false;
  var fetchedCfg = false;
  function emitSteam(steamId, persona, token, gamesJson) {
    if (sent) return;
    sent = true;
    var q = new URLSearchParams();
    q.set('store', 'steam');
    q.set('steamid', String(steamId));
    if (persona) q.set('persona', String(persona));
    if (token) q.set('token', String(token));
    if (gamesJson) q.set('games', String(gamesJson));
    window.location.href = 'https://coldshelf.internal/auth-callback?' + q.toString();
  }
  function tryExtractSteam() {
    if (sent) return;
    var host = (window.location.hostname || '').toLowerCase();
    function isDomain(domain) { return host === domain || host.endsWith('.' + domain); }
    if (window.location.protocol !== 'https:' || window.location.port ||
        (!isDomain('steamcommunity.com') && !isDomain('steampowered.com'))) return;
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
              gl.rgGames.slice(0, 2500).map(function (g) { return { appid: g.appid, name: g.name }; })
            );
          }
        }
      } catch (_) {}
    }

    if (steamId && token) {
      emitSteam(steamId, persona, token, gamesJson);
      return;
    }

    if (isDomain('steampowered.com') && !fetchedCfg && window.fetch) {
      fetchedCfg = true;
      window.fetch('https://store.steampowered.com/pointssummary/ajaxgetasyncconfig', { credentials: 'include' })
        .then(function (r) { return r.json(); })
        .then(function (d) {
          var tok = d && d.data && d.data.webapi_token;
          if (tok && steamId) {
            emitSteam(steamId, persona, tok, gamesJson);
          } else if (steamId && gamesJson) {
            emitSteam(steamId, persona, '', gamesJson);
          } else if (steamId) {
            window.location.href = 'https://steamcommunity.com/profiles/' + steamId + '/games/?tab=all';
          }
        })
        .catch(function () {});
      return;
    }

    if (steamId && gamesJson) {
      emitSteam(steamId, persona, '', gamesJson);
      return;
    }

    if (isDomain('steamcommunity.com') && window.fetch) {
      window.fetch('https://steamcommunity.com/chat/clientjstoken', { credentials: 'include' })
        .then(function (r) { return r.json(); })
        .then(function (d) {
          if (d && d.logged_in && d.steamid && d.token) {
            emitSteam(d.steamid, d.account_name || '', d.token, gamesJson);
          } else if (d && d.logged_in && path.indexOf('/games') === -1) {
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
