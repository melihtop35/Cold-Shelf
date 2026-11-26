//! Clean-room GOG OAuth2 authorization code exchange & paginated owned library fetcher.

use crate::accounts::{emit_progress, SyncProgressFn};
use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use serde::Deserialize;
use std::collections::HashSet;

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
#[serde(rename_all = "camelCase")]
struct GogFilteredProductsResponse {
    #[serde(default)]
    total_pages: u32,
    #[serde(default)]
    products: Vec<GogFilteredProduct>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GogFilteredProduct {
    id: u64,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    is_game: Option<bool>,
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

/// Parses one page of GOG's `account/getFilteredProducts?mediaType=1&page={n}` endpoint,
/// filtering out non-game extras/movies (`isGame == Some(false)`).
pub fn parse_filtered_products_page_json(body: &str) -> Result<(Vec<OwnedCloudGame>, u32)> {
    let parsed: GogFilteredProductsResponse = serde_json::from_str(body)?;
    let mut out = Vec::with_capacity(parsed.products.len());
    for prod in parsed.products {
        if prod.is_game == Some(false) {
            continue;
        }
        let title = prod
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("GOG Game {}", prod.id));
        out.push(OwnedCloudGame {
            store: StoreKind::Gog,
            store_app_id: prod.id.to_string(),
            title,
            platform: Platform::current(),
        });
    }
    Ok((out, parsed.total_pages.max(1)))
}

/// Fetches owned GOG game IDs via `getFilteredProducts` pagination (`mediaType=1`),
/// emitting real-time progress and falling back to `/user/data/games` if needed.
pub fn fetch_owned_games_with_progress(
    access_token: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    let mut games = Vec::new();
    let mut seen_ids = HashSet::new();

    for page in 1..=100u32 {
        let url = format!(
            "https://embed.gog.com/account/getFilteredProducts?mediaType=1&page={page}"
        );
        let resp = match client.get(&url).bearer_auth(access_token).send() {
            Ok(r) if r.status().is_success() => r,
            _ if page > 1 => break,
            Ok(r) => {
                eprintln!(
                    "[GOG sync] {} returned HTTP {}; falling back to /user/data/games",
                    url,
                    r.status()
                );
                break;
            }
            Err(err) => {
                eprintln!(
                    "[GOG sync] {} request failed ({}); falling back to /user/data/games",
                    url, err
                );
                break;
            }
        };

        let body = match resp.text() {
            Ok(t) => t,
            Err(_) => break,
        };
        let (page_games, total_pages) = match parse_filtered_products_page_json(&body) {
            Ok(res) => res,
            Err(_) => break,
        };
        for g in page_games {
            if seen_ids.insert(g.store_app_id.clone()) {
                games.push(g);
            }
        }
        emit_progress(
            progress,
            StoreKind::Gog,
            "fetching_pages",
            games.len(),
            None,
            Some(page),
            Some(format!("Page {page}/{total_pages}")),
        );
        if page >= total_pages {
            break;
        }
    }

    if !games.is_empty() {
        games.sort_by_key(|g| g.title.to_lowercase());
        return Ok(games);
    }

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

    let total = ids.len();
    for (idx, id) in ids.into_iter().enumerate() {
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
        if (idx + 1) % 25 == 0 || idx + 1 == total {
            emit_progress(
                progress,
                StoreKind::Gog,
                "fetching_pages",
                games.len(),
                Some(total),
                None,
                None,
            );
        }
    }

    games.sort_by_key(|g| g.title.to_lowercase());
    Ok(games)
}

/// Fetches owned GOG game titles via GOG API.
pub fn fetch_owned_games(access_token: &str) -> Result<Vec<OwnedCloudGame>> {
    fetch_owned_games_with_progress(access_token, None)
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
    fn parses_filtered_products_page_and_excludes_non_games() {
        let json = r#"{
            "page": 1,
            "totalPages": 3,
            "products": [
                { "id": 1163487128, "title": "The Coma: Recut", "isGame": true },
                { "id": 9999999999, "title": "Bonus Documentary Video", "isGame": false },
                { "id": 1440148836, "title": "Fallout", "isGame": true }
            ]
        }"#;
        let (games, total_pages) = parse_filtered_products_page_json(json).unwrap();
        assert_eq!(total_pages, 3);
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].store_app_id, "1163487128");
        assert_eq!(games[1].title, "Fallout");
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
