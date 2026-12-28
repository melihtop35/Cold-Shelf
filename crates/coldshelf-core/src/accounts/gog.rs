//! GOG web-session account and paginated owned-library client.

use crate::accounts::{emit_progress, StoreAchievement, StoreGameActivity, SyncProgressFn};
use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Read;

#[derive(Serialize, Deserialize)]
pub struct GogWebSession {
    pub account_cookies: String,
    pub identity_cookies: String,
    pub menu_cookies: String,
    pub expires_at: i64,
}

#[derive(Debug, Deserialize)]
struct GogAccountGamesResponse {
    owned: Vec<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GogFilteredProductsResponse {
    page: u32,
    total_pages: u32,
    total_products: usize,
    has_hidden_products: bool,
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
#[serde(rename_all = "camelCase")]
struct GogAccountBasic {
    is_logged_in: bool,
    username: Option<String>,
}

pub fn authorization_url() -> String {
    "https://www.gog.com/account/".to_owned()
}

fn client() -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))
}

fn gog_stats_page(value: &serde_json::Value, id: &str) -> Result<Option<(Option<u64>, Option<u64>)>> {
    let rows = value.pointer("/_embedded/items").and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("Invalid GOG activity page".into()))?;
    let mut found = None;
    for row in rows {
        let game_id = row.pointer("/game/id").and_then(|v| v.as_str())
            .ok_or_else(|| ColdShelfError::AccountError("Invalid GOG activity game ID".into()))?;
        if game_id != id { continue; }
        if found.is_some() {
            return Err(ColdShelfError::AccountError("Duplicate GOG activity game".into()));
        }
        let stats = row.get("stats").ok_or_else(|| ColdShelfError::AccountError("Invalid GOG activity stats".into()))?;
        let (playtime, last) = match stats {
            serde_json::Value::Array(items) if items.is_empty() => (None, None),
            serde_json::Value::Object(items) if items.is_empty() => (None, None),
            serde_json::Value::Object(items) if items.len() == 1 => {
                let entry = items.values().next().unwrap();
                let playtime = entry.get("playtime").and_then(|v| v.as_u64())
                    .ok_or_else(|| ColdShelfError::AccountError("Invalid GOG playtime".into()))?;
                let last = match entry.get("lastSession") {
                    None | Some(serde_json::Value::Null) => None,
                    Some(value) => {
                        let time = value.as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                            .and_then(|date| u64::try_from(date.timestamp()).ok())
                            .ok_or_else(|| ColdShelfError::AccountError("Invalid GOG last session".into()))?;
                        Some(time)
                    }
                };
                (Some(playtime), last)
            }
            _ => return Err(ColdShelfError::AccountError("GOG activity stats are ambiguous".into())),
        };
        found = Some((playtime, last));
    }
    Ok(found)
}

fn fetch_game_stats(session: &GogWebSession, id: &str, username: &str) -> Result<(Option<u64>, Option<u64>)> {
    let client = client()?;
    let mut url = reqwest::Url::parse("https://www.gog.com/").map_err(|e| ColdShelfError::Http(e.to_string()))?;
    url.path_segments_mut().map_err(|_| ColdShelfError::AccountError("Invalid GOG activity URL".into()))?
        .extend(["u", username, "games", "stats"]);
    let mut found = None;
    let mut expected_pages = None;
    let mut expected_total = None;
    let mut total_rows = 0usize;
    for page in 1..=100u64 {
        let response = client.get(url.clone()).header(reqwest::header::COOKIE, &session.identity_cookies)
            .query(&[("sort", "recent_playtime"), ("order", "desc"), ("page", &page.to_string())])
            .send().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        if !response.status().is_success() {
            return Err(ColdShelfError::AccountError(format!("GOG activity request failed: HTTP {}", response.status())));
        }
        let value: serde_json::Value = response.json().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        let pages = value.get("pages").and_then(|v| v.as_u64()).filter(|v| *v <= 100)
            .ok_or_else(|| ColdShelfError::AccountError("Invalid GOG activity pagination".into()))?.max(1);
        let total = value.get("total").and_then(|v| v.as_u64())
            .ok_or_else(|| ColdShelfError::AccountError("Invalid GOG activity count".into()))?;
        let rows = value.pointer("/_embedded/items").and_then(|v| v.as_array())
            .ok_or_else(|| ColdShelfError::AccountError("Invalid GOG activity page".into()))?;
        total_rows += rows.len();
        if value.get("page").and_then(|v| v.as_u64()) != Some(page)
            || expected_pages.is_some_and(|p| p != pages) || expected_total.is_some_and(|n| n != total) {
            return Err(ColdShelfError::AccountError("GOG activity pagination changed".into()));
        }
        expected_pages = Some(pages);
        expected_total = Some(total);
        if let Some(stats) = gog_stats_page(&value, id)? {
            if found.replace(stats).is_some() {
                return Err(ColdShelfError::AccountError("Duplicate GOG activity game".into()));
            }
        }
        if page == pages {
            if total_rows as u64 != total {
                return Err(ColdShelfError::AccountError("Incomplete GOG activity response".into()));
            }
            return Ok(found.unwrap_or((None, None)));
        }
    }
    Err(ColdShelfError::AccountError("GOG activity exceeds page limit".into()))
}

fn gog_build_meta_path(value: &serde_json::Value, id: &str) -> Result<(String, String)> {
    let rows = value.get("items").and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("Invalid GOG build list".into()))?;
    let row = rows.iter().find(|row| row.get("product_id").and_then(|v| v.as_str()) == Some(id)
        && row.get("public").and_then(|v| v.as_bool()) == Some(true)
        && row.get("branch").is_some_and(|v| v.is_null())
        && row.get("generation").and_then(|v| v.as_u64()) == Some(2))
        .ok_or_else(|| ColdShelfError::AccountError("GOG public build metadata unavailable".into()))?;
    let build_id = row.get("build_id").and_then(|v| v.as_str())
        .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| ColdShelfError::AccountError("Invalid GOG build ID".into()))?;
    let link = row.get("link").and_then(|v| v.as_str()).and_then(|v| reqwest::Url::parse(v).ok())
        .ok_or_else(|| ColdShelfError::AccountError("Invalid GOG build metadata link".into()))?;
    let parts: Vec<_> = link.path().split('/').filter(|v| !v.is_empty()).collect();
    if parts.len() != 6 || parts[..3] != ["content-system", "v2", "meta"]
        || parts[3].len() != 2 || parts[4].len() != 2 || parts[5].len() != 32
        || !parts[5].bytes().all(|b| b.is_ascii_hexdigit())
        || &parts[5][..2] != parts[3] || &parts[5][2..4] != parts[4] {
        return Err(ColdShelfError::AccountError("Invalid GOG build metadata path".into()));
    }
    Ok((format!("https://cdn.gog.com{}", link.path()), build_id.to_owned()))
}

fn gog_build_client_id(value: &serde_json::Value, product_id: &str, build_id: &str) -> Result<String> {
    if value.get("baseProductId").and_then(|v| v.as_str()) != Some(product_id)
        || value.get("buildId").and_then(|v| v.as_str()) != Some(build_id) {
        return Err(ColdShelfError::AccountError("GOG build identity mismatch".into()));
    }
    value.get("clientId").and_then(|v| v.as_str())
        .filter(|v| !v.is_empty() && v.len() <= 128 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
        .map(str::to_owned)
        .ok_or_else(|| ColdShelfError::AccountError("GOG achievement client identity unavailable".into()))
}

fn gog_achievement_page(value: &serde_json::Value) -> Result<(Vec<StoreAchievement>, u64, Option<String>)> {
    let invalid = || ColdShelfError::AccountError("Invalid GOG achievement response".into());
    let total = value.get("total_count").and_then(|v| v.as_u64()).ok_or_else(invalid)?;
    let rows = value.get("items").and_then(|v| v.as_array()).ok_or_else(invalid)?;
    let mut result = Vec::new();
    for row in rows {
        let id = ["achievement_key", "achievement_id", "id"].iter()
            .find_map(|key| row.get(key).and_then(|v| v.as_str()).filter(|v| !v.trim().is_empty()))
            .ok_or_else(invalid)?;
        let unlocked_at = match row.get("date_unlocked") {
            Some(serde_json::Value::Null) => None,
            Some(value) => Some(value.as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s)
                .or_else(|_| chrono::DateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%z")).ok())
                .and_then(|d| u64::try_from(d.timestamp()).ok()).ok_or_else(invalid)?),
            None => return Err(invalid()),
        };
        result.push(StoreAchievement {
            id: id.to_owned(),
            name: row.get("name").and_then(|v| v.as_str()).map(str::to_owned),
            description: row.get("description").and_then(|v| v.as_str()).map(str::to_owned),
            unlocked: unlocked_at.is_some(), unlocked_at,
        });
    }
    let next = match value.get("page_token") {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(token)) if token.is_empty() => None,
        Some(serde_json::Value::String(token)) if token.len() <= 1024 => Some(token.clone()),
        _ => return Err(invalid()),
    };
    Ok((result, total, next))
}

fn fetch_achievements(session: &GogWebSession, id: &str, username: &str, language: &str) -> Result<Vec<StoreAchievement>> {
    let client = client()?;
    let get_json = |request: reqwest::blocking::RequestBuilder| -> Result<serde_json::Value> {
        let response = request.send().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        if !response.status().is_success() {
            return Err(ColdShelfError::AccountError(format!("GOG achievement request failed: HTTP {}", response.status())));
        }
        response.json().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))
    };
    let account = get_json(client.get("https://menu.gog.com/v1/account/basic")
        .header(reqwest::header::COOKIE, &session.menu_cookies))?;
    if account.get("isLoggedIn").and_then(|v| v.as_bool()) != Some(true)
        || account.get("username").and_then(|v| v.as_str()).map(str::trim) != Some(username) {
        return Err(ColdShelfError::AccountError("GOG achievement session does not match the linked account".into()));
    }
    let user_id = account.get("userId").and_then(|v| v.as_str())
        .filter(|v| !v.is_empty() && v.len() <= 20 && v.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| ColdShelfError::AccountError("GOG achievement user identity unavailable".into()))?;
    let token = ["accessToken", "access_token"].iter().find_map(|key| account.get(key).and_then(|v| v.as_str()).filter(|v| !v.is_empty()))
        .ok_or_else(|| ColdShelfError::AccountError("GOG achievement session token unavailable".into()))?;
    let builds = get_json(client.get(format!("https://content-system.gog.com/products/{id}/os/windows/builds"))
        .query(&[("generation", "2")]))?;
    let (meta_url, build_id) = gog_build_meta_path(&builds, id)?;
    let response = client.get(meta_url).send().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    if !response.status().is_success() {
        return Err(ColdShelfError::AccountError(format!("GOG build metadata request failed: HTTP {}", response.status())));
    }
    let mut compressed = Vec::new();
    response.take(4 * 1024 * 1024 + 1).read_to_end(&mut compressed).map_err(|e| ColdShelfError::Http(e.to_string()))?;
    if compressed.len() > 4 * 1024 * 1024 { return Err(ColdShelfError::AccountError("GOG build metadata is too large".into())); }
    let mut decoded = Vec::new();
    flate2::read::ZlibDecoder::new(compressed.as_slice()).take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut decoded).map_err(|_| ColdShelfError::AccountError("Invalid compressed GOG build metadata".into()))?;
    if decoded.len() > 8 * 1024 * 1024 { return Err(ColdShelfError::AccountError("GOG build metadata is too large".into())); }
    let meta: serde_json::Value = serde_json::from_slice(&decoded)?;
    let client_id = gog_build_client_id(&meta, id, &build_id)?;
    let url = format!("https://gameplay.gog.com/clients/{client_id}/users/{user_id}/achievements");
    let mut result = Vec::new();
    let mut ids = HashSet::new();
    let mut cursors = HashSet::new();
    let mut cursor: Option<String> = None;
    let mut expected = None;
    for _ in 0..20 {
        let mut request = client.get(&url).bearer_auth(token).query(&[("locale", language), ("limit", "200")]);
        if let Some(token) = &cursor { request = request.query(&[("page_token", token)]); }
        let (rows, total, next) = gog_achievement_page(&get_json(request)?)?;
        if expected.is_some_and(|n| n != total) { return Err(ColdShelfError::AccountError("GOG achievement count changed".into())); }
        expected = Some(total);
        for row in rows {
            if !ids.insert(row.id.clone()) { return Err(ColdShelfError::AccountError("Duplicate GOG achievement".into())); }
            result.push(row);
        }
        if result.len() as u64 == total { return Ok(result); }
        if result.len() as u64 > total { return Err(ColdShelfError::AccountError("Invalid GOG achievement count".into())); }
        let next = next.filter(|v| cursors.insert(v.clone()))
            .ok_or_else(|| ColdShelfError::AccountError("Incomplete GOG achievement pages".into()))?;
        cursor = Some(next);
    }
    Err(ColdShelfError::AccountError("GOG achievement page limit exceeded".into()))
}

pub fn fetch_game_activity(session: &GogWebSession, id: &str, language: &str) -> Result<StoreGameActivity> {
    if id.is_empty() || id.len() > 20 || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ColdShelfError::AccountError("Invalid GOG game ID".into()));
    }
    let username = session_username(session)?
        .ok_or_else(|| ColdShelfError::AccountError("GOG session expired; sign in again".into()))?;
    let (playtime_minutes, last_played, playtime_error) = match fetch_game_stats(session, id, &username) {
        Ok((playtime, last)) => (playtime, last, None),
        Err(error) => (None, None, Some(error.to_string())),
    };
    let (achievements, achievements_error) = match fetch_achievements(session, id, &username, language) {
        Ok(items) => (Some(items), None),
        Err(error) => (None, Some(error.to_string())),
    };
    Ok(StoreGameActivity { playtime_minutes, last_played, last_played_error: None, playtime_error, achievements, achievements_error, ..Default::default() })
}

pub fn session_username(session: &GogWebSession) -> Result<Option<String>> {
    if chrono::Utc::now().timestamp() >= session.expires_at {
        return Err(ColdShelfError::AccountError("GOG session expired; sign in again".to_owned()));
    }
    let client = client()?;
    let response = client
        .get("https://menu.gog.com/v1/account/basic")
        .header(reqwest::header::COOKIE, &session.menu_cookies)
        .send()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    if !response.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "GOG session check failed: HTTP {}",
            response.status()
        )));
    }
    let account: GogAccountBasic = response
        .json()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    if !account.is_logged_in {
        return Ok(None);
    }
    let username = account
        .username
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| ColdShelfError::AccountError("GOG account has no username".to_owned()))?;
    let response = client.get("https://www.gog.com/userData.json")
        .header(reqwest::header::COOKIE, &session.identity_cookies)
        .send().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    if !response.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "GOG identity check failed: HTTP {}", response.status()
        )));
    }
    let identity: GogAccountBasic = response.json()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    if !identity.is_logged_in || identity.username.as_deref() != Some(username.as_str()) {
        return Err(ColdShelfError::AccountError(
            "GOG web sessions do not match; sign in again".to_owned(),
        ));
    }
    Ok(Some(username))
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

fn collect_filtered_pages(
    mut fetch_page: impl FnMut(u32) -> Result<String>,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    let first = fetch_page(1)?;
    let first_info: GogFilteredProductsResponse = serde_json::from_str(&first)?;
    if first_info.has_hidden_products {
        return Err(ColdShelfError::AccountError(
            "GOG library contains hidden products; synchronization cannot safely replace the cache".to_owned(),
        ));
    }
    let total_pages = first_info.total_pages.max(1);
    let total_products = first_info.total_products;
    if total_pages > 100 {
        return Err(ColdShelfError::AccountError(
            "GOG library pagination exceeds 100 pages".to_owned(),
        ));
    }

    let mut games = Vec::new();
    let mut seen_ids = HashSet::new();
    let mut product_count = 0;
    for page in 1..=total_pages {
        let body = if page == 1 { first.clone() } else { fetch_page(page)? };
        let page_info: GogFilteredProductsResponse = serde_json::from_str(&body)?;
        if page_info.has_hidden_products || page_info.page != page || page_info.total_pages.max(1) != total_pages || page_info.total_products != total_products {
            return Err(ColdShelfError::AccountError(
                "GOG library pagination changed during synchronization".to_owned(),
            ));
        }
        product_count += page_info.products.len();
        let (page_games, _) = parse_filtered_products_page_json(&body)?;
        for game in page_games {
            if !seen_ids.insert(game.store_app_id.clone()) {
                return Err(ColdShelfError::AccountError(
                    "GOG library contains duplicate products across pages".to_owned(),
                ));
            }
            games.push(game);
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
    }
    if product_count != total_products {
        return Err(ColdShelfError::AccountError(
            "GOG library response is incomplete".to_owned(),
        ));
    }
    games.sort_by_key(|game| game.title.to_lowercase());
    Ok(games)
}

/// Fetches the complete owned library using a validated GOG web session.
pub fn fetch_owned_games_with_progress(
    session: &GogWebSession,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    if session_username(session)?.is_none() {
        return Err(ColdShelfError::AccountError(
            "GOG session expired; sign in again".to_owned(),
        ));
    }
    let client = client()?;
    collect_filtered_pages(
        |page| {
            let url = format!(
                "https://www.gog.com/account/getFilteredProducts?hiddenFlag=0&mediaType=1&page={page}&sortBy=title"
            );
            let resp = client
                .get(&url)
                .header(reqwest::header::COOKIE, &session.account_cookies)
                .send()
                .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
            if !resp.status().is_success() {
                return Err(ColdShelfError::AccountError(format!(
                    "GOG library page {page} failed: HTTP {}",
                    resp.status()
                )));
            }
            resp.text()
                .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))
        },
        progress,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn achievement_build_mapping_requires_product_and_build_identity() {
        let builds = serde_json::json!({"items":[{"product_id":"123","public":true,"branch":null,"generation":2,
            "build_id":"456","link":"https://gog-cdn.gcdn.co/content-system/v2/meta/ab/cd/abcdef0123456789abcdef0123456789"}]});
        let (url, build) = gog_build_meta_path(&builds, "123").unwrap();
        assert_eq!(url, "https://cdn.gog.com/content-system/v2/meta/ab/cd/abcdef0123456789abcdef0123456789");
        let meta = serde_json::json!({"baseProductId":"123","buildId":"456","clientId":"client-1"});
        assert_eq!(gog_build_client_id(&meta, "123", &build).unwrap(), "client-1");
        assert!(gog_build_client_id(&meta, "124", &build).is_err());
        assert!(gog_build_client_id(&meta, "123", "457").is_err());
        assert!(gog_build_meta_path(&builds, "124").is_err());
        let mut bad = builds;
        bad["items"][0]["link"] = "https://evil.example/other".into();
        assert!(gog_build_meta_path(&bad, "123").is_err());
    }

    #[test]
    fn achievements_require_explicit_status_and_total() {
        let value = serde_json::json!({"total_count":2,"page_token":null,"items":[
            {"achievement_key":"ONE","name":"First","date_unlocked":"2023-11-14T22:13:20Z"},
            {"id":"TWO","date_unlocked":null}
        ]});
        let (items, total, next) = gog_achievement_page(&value).unwrap();
        assert_eq!(total, 2);
        assert_eq!(next, None);
        assert_eq!(items[0].unlocked_at, Some(1700000000));
        assert!(!items[1].unlocked);
        let mut invalid = value.clone();
        invalid["items"][0]["date_unlocked"] = "2023-11-15T00:13:20+0200".into();
        assert_eq!(gog_achievement_page(&invalid).unwrap().0[0].unlocked_at, Some(1700000000));
        invalid["items"][0]["date_unlocked"] = "not-a-date".into();
        assert!(gog_achievement_page(&invalid).is_err());
        invalid = value.clone();
        invalid["items"][1].as_object_mut().unwrap().remove("date_unlocked");
        assert!(gog_achievement_page(&invalid).is_err());
        invalid = value;
        invalid.as_object_mut().unwrap().remove("total_count");
        assert!(gog_achievement_page(&invalid).is_err());
    }

    #[test]
    fn activity_requires_unambiguous_game_stats() {
        let page = serde_json::json!({"_embedded":{"items":[
            {"game":{"id":"123"},"stats":{"pc":{"playtime":61,"lastSession":"2023-11-14T22:13:20Z"}}},
            {"game":{"id":"456"},"stats":[]}
        ]}});
        assert_eq!(gog_stats_page(&page, "123").unwrap(), Some((Some(61), Some(1700000000))));
        assert_eq!(gog_stats_page(&page, "456").unwrap(), Some((None, None)));
        assert_eq!(gog_stats_page(&page, "789").unwrap(), None);
        assert!(gog_stats_page(&serde_json::json!({"_embedded":{"items":[{"game":{"id":"123"},"stats":{"pc":{},"other":{}}}]}}), "123").is_err());
    }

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
            "totalProducts": 3,
            "hasHiddenProducts": false,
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
    fn uses_gog_web_login() {
        assert_eq!(authorization_url(), "https://www.gog.com/account/");
        let session = GogWebSession {
            account_cookies: String::new(),
            identity_cookies: String::new(),
            menu_cookies: String::new(),
            expires_at: 0,
        };
        assert!(session_username(&session).is_err());
    }

    #[test]
    fn refuses_incomplete_or_inconsistent_filtered_library() {
        let first = r#"{"page":1,"totalPages":2,"totalProducts":2,"hasHiddenProducts":false,"products":[{"id":1,"title":"First"}]}"#;
        let result = collect_filtered_pages(
            |page| {
                if page == 1 {
                    Ok(first.to_owned())
                } else {
                    Err(ColdShelfError::AccountError("page unavailable".to_owned()))
                }
            },
            None,
        );
        assert!(result.is_err());

        let result = collect_filtered_pages(
            |page| {
                Ok(if page == 1 {
                    first
                } else {
                    r#"{"page":2,"totalPages":1,"totalProducts":2,"hasHiddenProducts":false,"products":[]}"#
                }
                .to_owned())
            },
            None,
        );
        assert!(result.is_err());
        assert!(collect_filtered_pages(
            |_| Ok(r#"{"page":1,"totalPages":101,"totalProducts":0,"hasHiddenProducts":false,"products":[]}"#.to_owned()),
            None
        )
        .is_err());
    }

    #[test]
    fn collects_all_filtered_pages_and_rejects_repeated_products() {
        let games = collect_filtered_pages(
            |page| {
                Ok(if page == 1 {
                    r#"{"page":1,"totalPages":2,"totalProducts":2,"hasHiddenProducts":false,"products":[{"id":1,"title":"Z"}]}"#
                } else {
                    r#"{"page":2,"totalPages":2,"totalProducts":2,"hasHiddenProducts":false,"products":[{"id":2,"title":"A"}]}"#
                }
                .to_owned())
            },
            None,
        )
        .unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].title, "A");
        assert_eq!(games[1].title, "Z");
        assert!(collect_filtered_pages(|page| Ok(format!(
            r#"{{"page":{page},"totalPages":2,"totalProducts":2,"hasHiddenProducts":false,"products":[{{"id":1,"title":"Z"}}]}}"#
        )), None).is_err());
    }

    #[test]
    fn empty_filtered_library_requires_complete_response() {
        let games =
            collect_filtered_pages(|_| Ok(r#"{"page":1,"totalPages":0,"totalProducts":0,"hasHiddenProducts":false,"products":[]}"#.to_owned()), None)
                .unwrap();
        assert!(games.is_empty());
        assert!(collect_filtered_pages(|_| Ok(r#"{"page":1,"totalPages":1,"totalProducts":1,"hasHiddenProducts":false,"products":[]}"#.to_owned()), None).is_err());
        assert!(collect_filtered_pages(|_| Ok(r#"{"page":1,"totalPages":1,"totalProducts":0,"hasHiddenProducts":true,"products":[]}"#.to_owned()), None).is_err());
        assert!(parse_owned_ids_json(r#"{"owned":[]}"#).unwrap().is_empty());
        assert!(parse_filtered_products_page_json("{}").is_err());
        assert!(parse_owned_ids_json("{}").is_err());
    }
}
