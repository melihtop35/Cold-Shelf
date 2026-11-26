//! Clean-room Steam Web API & authenticated Webview session client.

use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct SteamOwnedGamesEnvelope {
    response: SteamOwnedGamesResponse,
}

#[derive(Debug, Deserialize)]
struct SteamOwnedGamesResponse {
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
    let mut out: Vec<OwnedCloudGame> = rows
        .into_iter()
        .map(|row| {
            let app_id = row.appid.to_string();
            let title = row
                .name
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("Steam App {app_id}"));
            OwnedCloudGame {
                store: StoreKind::Steam,
                store_app_id: app_id,
                title,
                platform: Platform::current(),
            }
        })
        .collect();
    out.sort_by_key(|g| g.title.to_lowercase());
    out.dedup_by(|a, b| a.store_app_id == b.store_app_id);
    out
}

/// Parses a Steam Web API `GetOwnedGames` JSON payload into `OwnedCloudGame` entries.
pub fn parse_owned_games_json(body: &str) -> Result<Vec<OwnedCloudGame>> {
    let env: SteamOwnedGamesEnvelope = serde_json::from_str(body)?;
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

/// Fetches owned Steam games via `IPlayerService/GetOwnedGames/v1/` using a Steam Web API key.
pub fn fetch_owned_games(steam_id64: &str, api_key: &str) -> Result<Vec<OwnedCloudGame>> {
    fetch_owned_games_query(&[
        ("key", api_key),
        ("steamid", steam_id64),
        ("include_appinfo", "1"),
        ("include_played_free_games", "1"),
    ])
}

/// Fetches owned Steam games via `IPlayerService/GetOwnedGames/v1/` using the user's own
/// Webview session `access_token` (no Steam Web API key required; works on private profiles).
pub fn fetch_owned_games_with_access_token(
    steam_id64: &str,
    access_token: &str,
) -> Result<Vec<OwnedCloudGame>> {
    fetch_owned_games_query(&[
        ("access_token", access_token),
        ("steamid", steam_id64),
        ("include_appinfo", "1"),
        ("include_played_free_games", "1"),
    ])
}

fn fetch_owned_games_query(query: &[(&str, &str)]) -> Result<Vec<OwnedCloudGame>> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    let resp = client
        .get("https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/")
        .query(query)
        .send()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "Steam API returned HTTP {}",
            resp.status()
        )));
    }
    let body = resp.text().map_err(|e| ColdShelfError::Http(e.to_string()))?;
    parse_owned_games_json(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_steam_get_owned_games_payload() {
        let json = r#"{
            "response": {
                "game_count": 2,
                "games": [
                    { "appid": 620, "name": "Portal 2" },
                    { "appid": 400, "name": "Portal" }
                ]
            }
        }"#;
        let games = parse_owned_games_json(json).unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].title, "Portal");
        assert_eq!(games[1].store_app_id, "620");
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
}
