//! Clean-room Steam Web API (`IPlayerService/GetOwnedGames`) client.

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
struct SteamOwnedGameRow {
    appid: u64,
    #[serde(default)]
    name: Option<String>,
}

/// Parses a Steam Web API `GetOwnedGames` JSON payload into `OwnedCloudGame` entries.
pub fn parse_owned_games_json(body: &str) -> Result<Vec<OwnedCloudGame>> {
    let env: SteamOwnedGamesEnvelope = serde_json::from_str(body)?;
    let mut out: Vec<OwnedCloudGame> = env
        .response
        .games
        .into_iter()
        .map(|row| {
            let app_id = row.appid.to_string();
            let title = row
                .name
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
    Ok(out)
}

/// Fetches owned Steam games via `IPlayerService/GetOwnedGames/v1/`.
pub fn fetch_owned_games(steam_id64: &str, api_key: &str) -> Result<Vec<OwnedCloudGame>> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    let resp = client
        .get("https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/")
        .query(&[
            ("key", api_key),
            ("steamid", steam_id64),
            ("include_appinfo", "1"),
            ("include_played_free_games", "1"),
        ])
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
}
