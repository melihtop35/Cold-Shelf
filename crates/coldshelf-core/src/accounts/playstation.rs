//! Clean-room PlayStation Store Webview & NPSSO session client (experimental Beta; console catalog-only).

use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use reqwest::blocking::Client;
use serde::Deserialize;
use std::collections::HashSet;
use std::time::Duration;

const MAX_PSN_PAGES: usize = 50;
const PSN_PAGE_LIMIT: usize = 200;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PsnGameRow {
    #[serde(alias = "titleId", alias = "productId")]
    id: Option<String>,
    #[serde(alias = "title")]
    name: Option<String>,
}

/// Official PlayStation Library login URL opened inside ColdShelf's isolated auth webview.
pub fn login_url() -> &'static str {
    "https://library.playstation.com/"
}

/// Official Sony SSO cookie endpoint where authenticated browser sessions expose the NPSSO JSON payload.
pub fn sso_cookie_url() -> &'static str {
    "https://ca.account.sony.com/api/v1/ssocookie"
}

/// Normalizes and validates either a raw NPSSO token or a copied `ssocookie` JSON object.
pub fn extract_npsso_token(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ColdShelfError::AccountError(
            "PlayStation NPSSO token is missing".to_owned(),
        ));
    }
    let token = if trimmed.starts_with('{') {
        let parsed: serde_json::Value = serde_json::from_str(trimmed).map_err(|_| {
            ColdShelfError::AccountError("PlayStation NPSSO JSON payload is invalid".to_owned())
        })?;
        parsed
            .get("npsso")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                ColdShelfError::AccountError(
                    "PlayStation JSON does not contain a non-empty 'npsso' field".to_owned(),
                )
            })?
            .to_owned()
    } else {
        trimmed.to_owned()
    };

    if token.len() > 512
        || !token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'='))
    {
        return Err(ColdShelfError::AccountError(
            "PlayStation NPSSO token contains invalid characters".to_owned(),
        ));
    }

    Ok(token)
}

/// Snapshot returned after authenticating a PlayStation Network session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PsnLibrarySnapshot {
    pub online_id: Option<String>,
    pub games: Vec<OwnedCloudGame>,
}

/// Parses PSN library JSON entries captured from an authenticated Webview session.
pub fn parse_playstation_games_json(raw_json: &str) -> Result<Vec<OwnedCloudGame>> {
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<PsnGameRow> = serde_json::from_str(trimmed)?;
    let mut out: Vec<OwnedCloudGame> = rows
        .into_iter()
        .filter_map(|r| {
            let id = r.id.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())?;
            let title = r
                .name
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| id.clone());
            Some(OwnedCloudGame {
                store: StoreKind::Playstation,
                store_app_id: id,
                title,
                platform: Platform::Linux,
            })
        })
        .collect();
    out.sort_by_key(|g| g.title.to_lowercase());
    out.dedup_by(|a, b| a.store_app_id == b.store_app_id);
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedPlaystationSession {
    pub account_label: Option<String>,
    pub access_token: Option<String>,
    pub cloud_games: Vec<OwnedCloudGame>,
}

fn authorization_code_from_redirect(location: &str) -> Result<String> {
    let invalid = || ColdShelfError::AccountError("PlayStation authorization redirect is invalid".to_owned());
    let parsed_loc = reqwest::Url::parse(location).map_err(|_| invalid())?;
    if parsed_loc.scheme() != "com.scee.psxandroid.sceplibrary"
        || parsed_loc.host_str() != Some("redirect")
        || parsed_loc.port().is_some()
        || !parsed_loc.username().is_empty()
        || parsed_loc.password().is_some()
        || !matches!(parsed_loc.path(), "" | "/")
    {
        return Err(invalid());
    }
    let codes: Vec<_> = parsed_loc
        .query_pairs()
        .filter(|(k, _)| k == "code")
        .map(|(_, v)| v.into_owned())
        .collect();
    match codes.as_slice() {
        [code] if !code.is_empty() => Ok(code.clone()),
        _ => Err(ColdShelfError::AccountError(
            "PlayStation authorization code is missing or invalid".to_owned(),
        )),
    }
}

fn exchange_npsso_for_access_token(client: &Client, npsso: &str) -> Result<String> {
    let auth_url = "https://ca.account.sony.com/api/authz/v3/oauth/authorize?access_type=offline&client_id=09515159-7237-4370-9b40-3806e67c0891&redirect_uri=com.scee.psxandroid.sceplibrary://redirect&response_type=code&scope=psn:mobile.v2.core%20psn:clientapp";
    let resp = client
        .get(auth_url)
        .header("Cookie", format!("npsso={npsso}"))
        .send()
        .map_err(|_| {
            ColdShelfError::AccountError("PlayStation authorization request failed".to_owned())
        })?;
    if !resp.status().is_redirection() {
        return Err(ColdShelfError::AccountError(format!(
            "PlayStation authorization failed: HTTP {}",
            resp.status()
        )));
    }
    let location = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| {
            ColdShelfError::AccountError("PlayStation authorization response has no redirect".to_owned())
        })?;
    let code = authorization_code_from_redirect(location)?;

    let tok_resp = client
        .post("https://ca.account.sony.com/api/authz/v3/oauth/token")
        .header(
            "Authorization",
            "Basic MDk1MTUxNTktNzIzNy00MzcwLTliNDAtMzgwNmU2N2MwODkxOnVjUGprYTV0bnRCMktxc1A=",
        )
        .form(&[
            ("code", code.as_str()),
            ("redirect_uri", "com.scee.psxandroid.sceplibrary://redirect"),
            ("grant_type", "authorization_code"),
            ("token_format", "jwt"),
        ])
        .send()
        .map_err(|_| ColdShelfError::AccountError("PlayStation token exchange failed".to_owned()))?;
    if !tok_resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "PlayStation token exchange failed: HTTP {}",
            tok_resp.status()
        )));
    }
    let tok_json = tok_resp.json::<serde_json::Value>().map_err(|_| {
        ColdShelfError::AccountError("PlayStation token response is invalid".to_owned())
    })?;
    tok_json
        .get("access_token")
        .and_then(|v| v.as_str())
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned)
        .ok_or_else(|| {
            ColdShelfError::AccountError("PlayStation token response is invalid".to_owned())
        })
}

fn next_page_offset(val: &serde_json::Value, current_offset: usize) -> Option<usize> {
    let next = val.get("nextOffset")?.as_u64()? as usize;
    (next > current_offset).then_some(next)
}

fn is_non_game_psn_category(category: Option<&str>) -> bool {
    let Some(cat) = category.map(|c| c.trim().to_ascii_lowercase()) else {
        return false;
    };
    cat.contains("media") || cat == "app" || cat.ends_with("_app")
}

/// Parses one page of `gamelist/v2/users/me/titles` into `OwnedCloudGame` items and optional next offset.
pub fn parse_gamelist_v2_page(
    val: &serde_json::Value,
    current_offset: usize,
) -> Result<(Vec<OwnedCloudGame>, Option<usize>)> {
    let arr = val
        .get("titles")
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            ColdShelfError::AccountError("PlayStation library response is invalid".to_owned())
        })?;
    let mut out = Vec::new();
    for item in arr {
        let category = item.get("category").and_then(|v| v.as_str());
        if is_non_game_psn_category(category) {
            continue;
        }
        let Some(id) = item
            .get("titleId")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let title = item
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(id)
            .to_owned();
        out.push(OwnedCloudGame {
            store: StoreKind::Playstation,
            store_app_id: id.to_owned(),
            title,
            platform: Platform::Linux,
        });
    }
    Ok((out, next_page_offset(val, current_offset)))
}

/// Parses one page of `trophy/v1/users/me/trophyTitles` into `OwnedCloudGame` items and optional next offset.
pub fn parse_trophy_titles_page(
    val: &serde_json::Value,
    current_offset: usize,
) -> Result<(Vec<OwnedCloudGame>, Option<usize>)> {
    let arr = val
        .get("trophyTitles")
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            ColdShelfError::AccountError("PlayStation trophy response is invalid".to_owned())
        })?;
    let mut out = Vec::new();
    for item in arr {
        let Some(id) = item
            .get("npCommunicationId")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let title = item
            .get("trophyTitleName")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(id)
            .to_owned();
        out.push(OwnedCloudGame {
            store: StoreKind::Playstation,
            store_app_id: id.to_owned(),
            title,
            platform: Platform::Linux,
        });
    }
    Ok((out, next_page_offset(val, current_offset)))
}

fn normalized_psn_title_key(title: &str) -> String {
    title
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Merges primary played-game titles (`gamelist/v2`) with secondary trophy/cached titles
/// without duplicating entries that share either an app ID or a normalized title.
pub fn merge_playstation_titles(
    primary: Vec<OwnedCloudGame>,
    secondary: Vec<OwnedCloudGame>,
) -> Vec<OwnedCloudGame> {
    let mut merged = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut seen_titles: HashSet<String> = HashSet::new();

    for game in primary.into_iter().chain(secondary) {
        let id_key = game.store_app_id.trim().to_ascii_uppercase();
        if id_key.is_empty() || seen_ids.contains(&id_key) {
            continue;
        }
        let title_key = normalized_psn_title_key(&game.title);
        if !title_key.is_empty() && seen_titles.contains(&title_key) {
            continue;
        }
        seen_ids.insert(id_key);
        if !title_key.is_empty() {
            seen_titles.insert(title_key);
        }
        merged.push(game);
    }

    merged.sort_by_key(|g| g.title.to_lowercase());
    merged
}

fn fetch_paginated_gamelist(client: &Client, access_token: &str) -> Result<Vec<OwnedCloudGame>> {
    let mut games = Vec::new();
    let mut offset = 0usize;
    for _ in 0..MAX_PSN_PAGES {
        let url = format!(
            "https://m.np.playstation.com/api/gamelist/v2/users/me/titles?limit={PSN_PAGE_LIMIT}&offset={offset}"
        );
        let resp = client
            .get(&url)
            .bearer_auth(access_token)
            .send()
            .map_err(|_| {
                ColdShelfError::AccountError("PlayStation library request failed".to_owned())
            })?;
        if !resp.status().is_success() {
            return Err(ColdShelfError::AccountError(format!(
                "PlayStation library request failed: HTTP {}",
                resp.status()
            )));
        }
        let val = resp.json::<serde_json::Value>().map_err(|_| {
            ColdShelfError::AccountError("PlayStation library response is invalid".to_owned())
        })?;
        let (page_items, next) = parse_gamelist_v2_page(&val, offset)?;
        games.extend(page_items);
        match next {
            Some(next_offset) => offset = next_offset,
            None => break,
        }
    }
    Ok(games)
}

fn fetch_paginated_trophies(client: &Client, access_token: &str) -> Result<Vec<OwnedCloudGame>> {
    let mut games = Vec::new();
    let mut offset = 0usize;
    for _ in 0..MAX_PSN_PAGES {
        let url = format!(
            "https://m.np.playstation.com/api/trophy/v1/users/me/trophyTitles?limit={PSN_PAGE_LIMIT}&offset={offset}"
        );
        let resp = client
            .get(&url)
            .bearer_auth(access_token)
            .send()
            .map_err(|_| {
                ColdShelfError::AccountError("PlayStation trophy request failed".to_owned())
            })?;
        if !resp.status().is_success() {
            return Err(ColdShelfError::AccountError(format!(
                "PlayStation trophy request failed: HTTP {}",
                resp.status()
            )));
        }
        let val = resp.json::<serde_json::Value>().map_err(|_| {
            ColdShelfError::AccountError("PlayStation trophy response is invalid".to_owned())
        })?;
        let (page_items, next) = parse_trophy_titles_page(&val, offset)?;
        games.extend(page_items);
        match next {
            Some(next_offset) => offset = next_offset,
            None => break,
        }
    }
    Ok(games)
}

fn fetch_online_id_best_effort(client: &Client, access_token: &str) -> Option<String> {
    let resp = client
        .get("https://m.np.playstation.com/api/userProfile/v1/internal/users/me/profiles")
        .bearer_auth(access_token)
        .send()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val = resp.json::<serde_json::Value>().ok()?;
    val.get("onlineId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

/// Authenticates via NPSSO and fetches paginated played games, trophy titles, and best-effort online ID.
pub fn fetch_library_with_npsso(npsso: &str) -> Result<PsnLibrarySnapshot> {
    let clean_token = extract_npsso_token(npsso)?;
    let client = Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(format!("ColdShelf/{}", crate::CORE_VERSION))
        .build()
        .map_err(|_| {
            ColdShelfError::AccountError("Could not initialize PlayStation connection".to_owned())
        })?;

    let access_token = exchange_npsso_for_access_token(&client, &clean_token)?;
    let online_id = fetch_online_id_best_effort(&client, &access_token);
    let gamelist = fetch_paginated_gamelist(&client, &access_token);
    let trophies = fetch_paginated_trophies(&client, &access_token);

    let games = match (gamelist, trophies) {
        (Ok(primary), Ok(secondary)) => merge_playstation_titles(primary, secondary),
        (Ok(primary), Err(_)) => merge_playstation_titles(primary, Vec::new()),
        (Err(_), Ok(secondary)) => merge_playstation_titles(Vec::new(), secondary),
        (Err(primary_err), Err(_)) => return Err(primary_err),
    };

    Ok(PsnLibrarySnapshot { online_id, games })
}

/// Fetches PSN titles using an NPSSO session with a strict timeout.
pub fn fetch_titles_with_npsso(npsso: &str) -> Result<Vec<OwnedCloudGame>> {
    Ok(fetch_library_with_npsso(npsso)?.games)
}

/// Validates and normalizes captured PlayStation Webview session metadata and game list.
pub fn parse_playstation_session_payload(
    online_id: Option<&str>,
    account_id: Option<&str>,
    access_token: Option<&str>,
    games_json: Option<&str>,
) -> Result<ParsedPlaystationSession> {
    let account_label = online_id
        .or(account_id)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let access_token = access_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let cloud_games = match games_json {
        Some(raw) if !raw.trim().is_empty() => parse_playstation_games_json(raw)?,
        _ => Vec::new(),
    };
    Ok(ParsedPlaystationSession {
        account_label,
        access_token,
        cloud_games,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorization_redirect_requires_expected_target_and_single_code() {
        assert_eq!(
            authorization_code_from_redirect("com.scee.psxandroid.sceplibrary://redirect?code=example").unwrap(),
            "example"
        );
        for location in [
            "https://example.com/?code=example",
            "com.scee.psxandroid.sceplibrary://other?code=example",
            "com.scee.psxandroid.sceplibrary://redirect/other?code=example",
            "com.scee.psxandroid.sceplibrary://redirect?code=one&code=two",
            "com.scee.psxandroid.sceplibrary://redirect?code=",
        ] {
            assert!(authorization_code_from_redirect(location).is_err());
        }
    }

    #[test]
    fn empty_session_is_an_error_not_an_empty_library() {
        assert!(fetch_titles_with_npsso(" ").is_err());
    }

    #[test]
    fn extract_npsso_token_handles_raw_and_json_and_rejects_bad_input() {
        assert_eq!(
            extract_npsso_token("  AbCdEf123456_-.=  ").unwrap(),
            "AbCdEf123456_-.="
        );
        assert_eq!(
            extract_npsso_token(r#"{"npsso":"JsonToken987"}"#).unwrap(),
            "JsonToken987"
        );
        for bad in ["", "   ", r#"{"npsso":""}"#, r#"{"other":"abc"}"#, "bad token with space", "bad\ntoken"] {
            assert!(extract_npsso_token(bad).is_err());
        }
    }

    #[test]
    fn parse_gamelist_v2_and_trophies_paginate_and_filter_media_apps() {
        let gl = serde_json::json!({
            "titles": [
                { "titleId": "CUSA00552", "name": "Bloodborne", "category": "ps4_game" },
                { "titleId": "CUSA99999", "name": "Media Player", "category": "media_app" },
                { "titleId": "PPSA01421", "name": "Astro's Playroom", "category": "ps5_native_game" }
            ],
            "nextOffset": 200
        });
        let (gl_games, gl_next) = parse_gamelist_v2_page(&gl, 0).unwrap();
        assert_eq!(gl_games.len(), 2);
        assert_eq!(gl_next, Some(200));

        let tr = serde_json::json!({
            "trophyTitles": [
                { "npCommunicationId": "NPWR10001_00", "trophyTitleName": "Bloodborne" },
                { "npCommunicationId": "NPWR10002_00", "trophyTitleName": "Demon's Souls" }
            ],
            "nextOffset": 0
        });
        let (tr_games, tr_next) = parse_trophy_titles_page(&tr, 0).unwrap();
        assert_eq!(tr_games.len(), 2);
        assert_eq!(tr_next, None);

        let merged = merge_playstation_titles(gl_games, tr_games);
        assert_eq!(merged.len(), 3);
        let titles: Vec<&str> = merged.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, vec!["Astro's Playroom", "Bloodborne", "Demon's Souls"]);
    }

    #[test]
    fn parses_playstation_session_payload_cleanly() {
        let raw = r#"[{"titleId":"CUSA00552","name":"Bloodborne"},{"productId":"PPSA01421","title":"Astro's Playroom"}]"#;
        let parsed = parse_playstation_session_payload(
            Some("Hunter"),
            None,
            Some("psn_tok_1"),
            Some(raw),
        )
        .unwrap();
        assert_eq!(parsed.account_label.as_deref(), Some("Hunter"));
        assert_eq!(parsed.cloud_games.len(), 2);
        assert_eq!(parsed.cloud_games[0].store, StoreKind::Playstation);
        assert_eq!(parsed.cloud_games[0].title, "Astro's Playroom");
    }
}
