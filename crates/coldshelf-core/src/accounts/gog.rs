//! GOG web-session account and paginated owned-library client.

use crate::accounts::{emit_progress, SyncProgressFn};
use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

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
