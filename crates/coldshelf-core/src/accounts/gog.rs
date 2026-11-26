//! Clean-room GOG OAuth2 authorization code exchange & owned library fetcher.

use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use serde::Deserialize;

const GOG_CLIENT_ID: &str = "46899977096215655";
const GOG_CLIENT_SECRET: &str = "9d85c43b1482497dbbce61f6e4aa173a433796eeae2ca8c5f6129f2dc4de46d9";
const GOG_REDIRECT_URI: &str = "https://embed.gog.com/on_login_success?origin=client";

#[derive(Debug, Deserialize)]
pub struct GogTokenResponse {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub user_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GogAccountGamesResponse {
    #[serde(default)]
    owned: Vec<u64>,
}

#[derive(Debug, Deserialize)]
struct GogProductMeta {
    title: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GogUserDataResponse {
    username: Option<String>,
}

/// Returns the browser URL where the user can authorize ColdShelf read-only GOG access.
pub fn authorization_url() -> String {
    format!(
        "https://auth.gog.com/auth?client_id={GOG_CLIENT_ID}&redirect_uri={GOG_REDIRECT_URI}&response_type=code&layout=client2"
    )
}

/// Extracts `?code=...` from GOG's OAuth2 `on_login_success` redirect URL.
pub fn extract_code_from_redirect_url(redirect_url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(redirect_url).ok()?;
    let host = parsed.host_str()?;
    if host != "embed.gog.com" || !parsed.path().contains("on_login_success") {
        return None;
    }
    parsed
        .query_pairs()
        .find(|(k, _)| k == "code")
        .map(|(_, v)| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

/// Best-effort fetch of authenticated GOG display username.
pub fn fetch_user_display_name(access_token: &str) -> Option<String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .ok()?;
    let resp = client
        .get("https://embed.gog.com/userData.json")
        .bearer_auth(access_token)
        .send()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<GogUserDataResponse>()
        .ok()
        .and_then(|u| u.username)
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// Exchanges a GOG authorization code for OAuth2 tokens.
pub fn exchange_code(code: &str) -> Result<GogTokenResponse> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    let resp = client
        .get("https://auth.gog.com/token")
        .query(&[
            ("client_id", GOG_CLIENT_ID),
            ("client_secret", GOG_CLIENT_SECRET),
            ("grant_type", "authorization_code"),
            ("code", code.trim()),
            ("redirect_uri", GOG_REDIRECT_URI),
        ])
        .send()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "GOG token exchange failed: HTTP {}",
            resp.status()
        )));
    }
    resp.json::<GogTokenResponse>()
        .map_err(|e| ColdShelfError::Http(e.to_string()))
}

pub fn refresh_access_token(refresh_token: &str) -> Result<GogTokenResponse> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    let resp = client
        .get("https://auth.gog.com/token")
        .query(&[
            ("client_id", GOG_CLIENT_ID),
            ("client_secret", GOG_CLIENT_SECRET),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
        ])
        .send()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "GOG token refresh failed: HTTP {}",
            resp.status()
        )));
    }
    resp.json::<GogTokenResponse>()
        .map_err(|e| ColdShelfError::Http(e.to_string()))
}

/// Parses GOG `getOwned` ID list into `OwnedCloudGame` skeletons.
pub fn parse_owned_ids_json(body: &str) -> Result<Vec<u64>> {
    let parsed: GogAccountGamesResponse = serde_json::from_str(body)?;
    Ok(parsed.owned)
}

/// Fetches owned GOG game IDs and resolves public titles via GOG API.
pub fn fetch_owned_games(access_token: &str) -> Result<Vec<OwnedCloudGame>> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    let resp = client
        .get("https://embed.gog.com/user/data/games")
        .bearer_auth(access_token)
        .send()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "GOG library request failed: HTTP {}",
            resp.status()
        )));
    }

    let body = resp.text().map_err(|e| ColdShelfError::Http(e.to_string()))?;
    let ids = parse_owned_ids_json(&body)?;

    let mut games = Vec::with_capacity(ids.len());
    for id in ids {
        let title = client
            .get(format!("https://api.gog.com/products/{id}"))
            .send()
            .ok()
            .and_then(|r| r.json::<GogProductMeta>().ok())
            .and_then(|m| m.title)
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| format!("GOG Game {id}"));

        games.push(OwnedCloudGame {
            store: StoreKind::Gog,
            store_app_id: id.to_string(),
            title,
            platform: Platform::current(),
        });
    }

    games.sort_by_key(|g| g.title.to_lowercase());
    Ok(games)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gog_owned_ids() {
        let ids = parse_owned_ids_json(r#"{"owned":[1163487128,1207658924]}"#).unwrap();
        assert_eq!(ids, vec![1163487128, 1207658924]);
    }

    #[test]
    fn extracts_code_from_gog_oauth_redirect_url() {
        let code = extract_code_from_redirect_url(
            "https://embed.gog.com/on_login_success?origin=client&code=gog_auth_xyz123",
        );
        assert_eq!(code.as_deref(), Some("gog_auth_xyz123"));
        assert!(extract_code_from_redirect_url("https://auth.gog.com/auth").is_none());
    }
}
