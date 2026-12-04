//! Clean-room Steam Web API & authenticated Webview session client.

use crate::accounts::{emit_progress, SyncProgressFn};
use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use serde::Deserialize;

const STEAM_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Deserialize)]
struct SteamOwnedGamesEnvelope {
    response: SteamOwnedGamesResponse,
}

#[derive(Debug, Deserialize)]
struct SteamOwnedGamesResponse {
    game_count: usize,
    #[serde(default)]
    games: Vec<SteamOwnedGameRow>,
}

#[derive(Debug, Deserialize)]
struct SteamCommunityGamesEnvelope {
    #[serde(default, alias = "rgGames")]
    rg_games: Vec<SteamOwnedGameRow>,
}

#[derive(Debug, Deserialize)]
struct SteamOwnedGameRow {
    appid: u64,
    #[serde(default)]
    name: Option<String>,
}

fn map_steam_rows(rows: Vec<SteamOwnedGameRow>) -> Vec<OwnedCloudGame> {
    let mut by_id = std::collections::BTreeMap::new();
    for row in rows {
        let app_id = row.appid.to_string();
        let title = row
            .name
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("Steam App {app_id}"));
        by_id
            .entry(app_id.clone())
            .and_modify(|existing: &mut OwnedCloudGame| {
                if existing.title.starts_with("Steam App ") && !title.starts_with("Steam App ") {
                    existing.title = title.clone();
                }
            })
            .or_insert(OwnedCloudGame {
                store: StoreKind::Steam,
                store_app_id: app_id,
                title,
                platform: Platform::current(),
            });
    }
    let mut out: Vec<OwnedCloudGame> = by_id.into_values().collect();
    out.sort_by_key(|g| g.title.to_lowercase());
    out
}

/// Parses a Steam Web API `GetOwnedGames` JSON payload into `OwnedCloudGame` entries.
pub fn parse_owned_games_json(body: &str) -> Result<Vec<OwnedCloudGame>> {
    let env: SteamOwnedGamesEnvelope = serde_json::from_str(body)?;
    if env.response.game_count != env.response.games.len() {
        return Err(ColdShelfError::AccountError(
            "Steam owned games response is incomplete".to_owned(),
        ));
    }
    Ok(map_steam_rows(env.response.games))
}

/// Parses a Steam Community `rgGames` JSON array or object payload extracted from
/// `steamcommunity.com/my/games/?tab=all` (including private profiles while signed in).
pub fn parse_community_games_json(raw_json: &str) -> Result<Vec<OwnedCloudGame>> {
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if trimmed.starts_with('[') {
        let rows: Vec<SteamOwnedGameRow> = serde_json::from_str(trimmed)?;
        return Ok(map_steam_rows(rows));
    }
    let env: SteamCommunityGamesEnvelope = serde_json::from_str(trimmed)?;
    Ok(map_steam_rows(env.rg_games))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSteamSession {
    pub steam_id64: String,
    pub persona_name: Option<String>,
    pub access_token: Option<String>,
    pub fallback_games: Vec<OwnedCloudGame>,
}

/// Validates and normalizes captured Steam Webview session identity and optional fallback list.
pub fn parse_steam_session_payload(
    steam_id64: &str,
    persona_name: Option<&str>,
    access_token: Option<&str>,
    fallback_games_json: Option<&str>,
) -> Result<ParsedSteamSession> {
    let id = steam_id64.trim();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err(ColdShelfError::AccountError(
            "Valid numeric SteamID64 was not found in Steam session".to_owned(),
        ));
    }
    let persona_name = persona_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let access_token = access_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let fallback_games = match fallback_games_json {
        Some(raw) if !raw.trim().is_empty() => parse_community_games_json(raw)?,
        _ => Vec::new(),
    };
    Ok(ParsedSteamSession {
        steam_id64: id.to_owned(),
        persona_name,
        access_token,
        fallback_games,
    })
}

/// Extracts `webapi_token` from `https://store.steampowered.com/pointssummary/ajaxgetasyncconfig` JSON.
pub fn parse_steam_async_config_token(raw_json: &str) -> Option<String> {
    let parsed: serde_json::Value = serde_json::from_str(raw_json).ok()?;
    parsed
        .get("data")
        .and_then(|d| d.get("webapi_token"))
        .or_else(|| parsed.get("webapi_token"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn unescape_html_attr(raw: &str) -> String {
    raw.replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#39;", "'")
        .replace("&#039;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
}

/// Extracts owned games from Steam Community `games/?tab=all` HTML (`#gameslist_config` or `var rgGames = [...]`).
pub fn parse_steam_games_page_html(html: &str) -> Result<Vec<OwnedCloudGame>> {
    if let Some(attr_idx) = html.find("data-profile-gameslist=") {
        let rest = &html[attr_idx + "data-profile-gameslist=".len()..];
        let trimmed = rest.trim_start();
        if let Some(quote) = trimmed.chars().next().filter(|c| *c == '"' || *c == '\'') {
            if let Some(end) = trimmed[1..].find(quote) {
                let raw_attr = &trimmed[1..1 + end];
                let unescaped = unescape_html_attr(raw_attr);
                if let Ok(games) = parse_community_games_json(&unescaped) {
                    if !games.is_empty() {
                        return Ok(games);
                    }
                }
            }
        }
    }

    if let Some(rg_idx) = html.find("rgGames") {
        let after = &html[rg_idx..];
        if let Some(eq_idx) = after.find('=') {
            let after_eq = after[eq_idx + 1..].trim_start();
            if after_eq.starts_with('[') {
                let mut depth = 0i32;
                let mut in_str = false;
                let mut esc = false;
                let mut end_pos = None;
                for (i, ch) in after_eq.char_indices() {
                    if esc {
                        esc = false;
                        continue;
                    }
                    if ch == '\\' && in_str {
                        esc = true;
                        continue;
                    }
                    if ch == '"' {
                        in_str = !in_str;
                        continue;
                    }
                    if !in_str {
                        if ch == '[' {
                            depth += 1;
                        } else if ch == ']' {
                            depth -= 1;
                            if depth == 0 {
                                end_pos = Some(i + 1);
                                break;
                            }
                        }
                    }
                }
                if let Some(end) = end_pos {
                    return parse_community_games_json(&after_eq[..end]);
                }
            }
        }
    }

    Ok(Vec::new())
}

/// Fetches owned Steam games via `IPlayerService/GetOwnedGames/v1/` using a Steam Web API key.
pub fn fetch_owned_games(steam_id64: &str, api_key: &str) -> Result<Vec<OwnedCloudGame>> {
    fetch_owned_games_with_progress(steam_id64, api_key, None)
}

/// Fetches owned Steam games via API key with progress callbacks.
pub fn fetch_owned_games_with_progress(
    steam_id64: &str,
    api_key: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    emit_progress(
        progress,
        StoreKind::Steam,
        "fetching_pages",
        0,
        None,
        Some(1),
        Some("Querying Steam Web API GetOwnedGames".to_owned()),
    );
    let games = fetch_owned_games_query(
        &[
            ("key", api_key),
            ("steamid", steam_id64),
            ("include_appinfo", "1"),
            ("include_played_free_games", "1"),
            ("skip_unvetted_apps", "0"),
        ],
        steam_id64,
    )?;
    emit_progress(
        progress,
        StoreKind::Steam,
        "merging_catalog",
        games.len(),
        Some(games.len()),
        Some(1),
        None,
    );
    Ok(games)
}

/// Fetches owned Steam games via `IPlayerService/GetOwnedGames/v1/` using the user's own
/// Webview session `access_token` (no Steam Web API key required; works on private profiles).
pub fn fetch_owned_games_with_access_token(
    steam_id64: &str,
    access_token: &str,
) -> Result<Vec<OwnedCloudGame>> {
    fetch_owned_games_with_access_token_progress(steam_id64, access_token, None)
}

/// Fetches owned Steam games using session `webapi_token` with progress callbacks.
pub fn fetch_owned_games_with_access_token_progress(
    steam_id64: &str,
    access_token: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    emit_progress(
        progress,
        StoreKind::Steam,
        "fetching_pages",
        0,
        None,
        Some(1),
        Some("Querying Steam GetOwnedGames with session token".to_owned()),
    );
    let games = fetch_owned_games_query(
        &[
            ("access_token", access_token),
            ("steamid", steam_id64),
            ("include_appinfo", "1"),
            ("include_played_free_games", "1"),
            ("skip_unvetted_apps", "0"),
        ],
        steam_id64,
    )?;
    emit_progress(
        progress,
        StoreKind::Steam,
        "merging_catalog",
        games.len(),
        Some(games.len()),
        Some(1),
        None,
    );
    Ok(games)
}

fn extract_html_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start_tag = lower.find("<title>")?;
    let rest_start = start_tag + "<title>".len();
    let end_rel = lower[rest_start..].find("</title>")?;
    let raw = &html[rest_start..rest_start + end_rel];
    let collapsed: String = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect();
    let trimmed = collapsed.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Parses a Steam community `games/?tab=all` page only after verifying that the HTML
/// came from an authenticated session (contains game list payload markers rather than a login gate).
pub fn parse_authenticated_steam_games_page_html(html: &str) -> Result<Vec<OwnedCloudGame>> {
    let has_games_marker = html.contains("gameslist_config")
        || html.contains("data-profile-gameslist")
        || html.contains("rgGames");
    if !has_games_marker {
        let msg = match extract_html_title(html) {
            Some(title) => format!(
                "Steam community session is not authenticated for this profile (page title: '{title}')"
            ),
            None => "Steam community session is not authenticated for this profile".to_owned(),
        };
        return Err(ColdShelfError::AccountError(msg));
    }
    parse_steam_games_page_html(html)
}

/// Fallback: fetches owned games from `steamcommunity.com/profiles/{steam_id64}/games/?tab=all`
/// using authenticated session cookies if `webapi_token` returns 401/403.
pub fn fetch_owned_games_from_community_page(
    steam_id64: &str,
    cookie_header: &str,
) -> Result<Vec<OwnedCloudGame>> {
    fetch_owned_games_from_community_page_progress(steam_id64, cookie_header, None)
}

/// Fetches owned Steam games from the authenticated Steam Community profile page with progress callbacks.
pub fn fetch_owned_games_from_community_page_progress(
    steam_id64: &str,
    cookie_header: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    emit_progress(
        progress,
        StoreKind::Steam,
        "fetching_pages",
        0,
        None,
        Some(1),
        Some("Fetching Steam library from authenticated community session".to_owned()),
    );
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(STEAM_USER_AGENT)
        .build()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    let url = format!("https://steamcommunity.com/profiles/{steam_id64}/games/?tab=all");
    let resp = client
        .get(&url)
        .header("Cookie", cookie_header)
        .header(
            "Accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Referer", "https://steamcommunity.com/")
        .send()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "Steam community games page ({url}) returned HTTP {}",
            resp.status()
        )));
    }
    let html = resp
        .text()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    let games = parse_authenticated_steam_games_page_html(&html)?;
    emit_progress(
        progress,
        StoreKind::Steam,
        "merging_catalog",
        games.len(),
        Some(games.len()),
        Some(1),
        None,
    );
    Ok(games)
}

fn fetch_owned_games_query(
    query: &[(&str, &str)],
    steam_id64: &str,
) -> Result<Vec<OwnedCloudGame>> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(STEAM_USER_AGENT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    let endpoint = "https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/";
    let resp = client
        .get(endpoint)
        .query(query)
        .send()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;

    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "Steam API {endpoint} returned HTTP {} for steamid {steam_id64}",
            resp.status()
        )));
    }
    let body = resp.text().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    parse_owned_games_json(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_steam_get_owned_games_payload() {
        let json = r#"{
            "response": {
                "game_count": 3,
                "games": [
                    { "appid": 620, "name": "Portal 2" },
                    { "appid": 400, "name": "Portal" },
                    { "appid": 620, "name": "Zzz Duplicate AppId" }
                ]
            }
        }"#;
        let games = parse_owned_games_json(json).unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].title, "Portal");
        assert_eq!(games[1].store_app_id, "620");
        assert_eq!(games[1].title, "Portal 2");
        assert!(parse_owned_games_json(r#"{"response":{}}"#).is_err());
        assert!(parse_owned_games_json(r#"{"response":{"game_count":1,"games":[]}}"#).is_err());
        assert!(parse_owned_games_json(r#"{"response":{"game_count":0}}"#).unwrap().is_empty());
    }

    #[test]
    fn parses_steam_community_rggames_array_and_session_payload() {
        let raw_rg = r#"[
            {"appid": 730, "name": "Counter-Strike 2"},
            {"appid": 440, "name": "Team Fortress 2"}
        ]"#;
        let parsed = parse_steam_session_payload(
            "76561198000000001",
            Some("Archivist"),
            Some("tok_abc123"),
            Some(raw_rg),
        )
        .unwrap();
        assert_eq!(parsed.steam_id64, "76561198000000001");
        assert_eq!(parsed.persona_name.as_deref(), Some("Archivist"));
        assert_eq!(parsed.access_token.as_deref(), Some("tok_abc123"));
        assert_eq!(parsed.fallback_games.len(), 2);
        assert_eq!(parsed.fallback_games[0].title, "Counter-Strike 2");
        assert_eq!(parsed.fallback_games[1].store_app_id, "440");

        let obj_rg = r#"{"rgGames":[{"appid": 220, "name": "Half-Life 2"}]}"#;
        let parsed_obj = parse_community_games_json(obj_rg).unwrap();
        assert_eq!(parsed_obj.len(), 1);
        assert_eq!(parsed_obj[0].title, "Half-Life 2");
    }

    #[test]
    fn parses_steam_async_config_token_and_html_games_page_fallback() {
        let cfg = r#"{"success":1,"data":{"webapi_token":"eyAidHlwIjogIkpXVCJ9.sample"}}"#;
        assert_eq!(
            parse_steam_async_config_token(cfg).as_deref(),
            Some("eyAidHlwIjogIkpXVCJ9.sample")
        );

        let html_cfg = r#"<html><div id="gameslist_config" data-profile-gameslist="{&quot;rgGames&quot;:[{&quot;appid&quot;:620,&quot;name&quot;:&quot;Portal 2&quot;}]}"></div></html>"#;
        let games = parse_steam_games_page_html(html_cfg).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].store_app_id, "620");
        assert_eq!(games[0].title, "Portal 2");

        let html_script = r#"<script>var rgGames = [{"appid":400,"name":"Portal"}];</script>"#;
        let script_games = parse_steam_games_page_html(html_script).unwrap();
        assert_eq!(script_games.len(), 1);
        assert_eq!(script_games[0].store_app_id, "400");
    }

    #[test]
    fn parse_authenticated_steam_games_page_html_requires_auth_markers() {
        let logged_out_html =
            r#"<html><head><title>Sign In</title></head><body><div>Please log in</div></body></html>"#;
        let err = parse_authenticated_steam_games_page_html(logged_out_html).unwrap_err();
        assert!(err.to_string().contains("Sign In"));

        let empty_authed = r#"<html><div id="gameslist_config" data-profile-gameslist="{&quot;rgGames&quot;:[]}"></div></html>"#;
        let empty_games = parse_authenticated_steam_games_page_html(empty_authed).unwrap();
        assert!(empty_games.is_empty());

        let populated_authed = r#"<html><div id="gameslist_config" data-profile-gameslist="{&quot;rgGames&quot;:[{&quot;appid&quot;:570,&quot;name&quot;:&quot;Dota &#039;Test&#039;&quot;}]}"></div></html>"#;
        let games = parse_authenticated_steam_games_page_html(populated_authed).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].store_app_id, "570");
        assert_eq!(games[0].title, "Dota 'Test'");
    }
}
