//! Clean-room Ubisoft Connect Webview session + `public-ubiservices.ubi.com` client.

use crate::accounts::{emit_progress, StoreAchievement, StoreGameActivity, SyncProgressFn};
use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use crate::stores::ubisoft::UbisoftAdapter;
use crate::stores::StoreAdapter;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

pub const UBI_APP_ID: &str = "f35adcb5-1911-440c-b1c9-48fdc1701c68";
pub const UBI_GENOME_ID: &str = "5b36b900-65d8-47f3-93c8-86bdaa48ab50";
const UBI_LIBRARY_APP_ID: &str = "f68a4bb5-608a-4ff2-8123-be8ef797e0a6";
const UBI_HISTORY_APP_ID: &str = "4391c956-8943-48eb-8859-07b0778f47b9";
const UBI_LIBRARY_URL: &str = "https://public-ubiservices.ubi.com/v1/profiles/me/uplay/graphql";
pub const UBI_PLATFORM_TYPE: &str = "uplay";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UbisoftGameRow {
    #[serde(
        alias = "spaceId",
        alias = "productId",
        alias = "uplayId",
        alias = "applicationId"
    )]
    id: Option<String>,
    #[serde(alias = "title", alias = "displayName")]
    name: Option<String>,
}

fn ubisoft_achievements(value: &serde_json::Value) -> Result<Vec<StoreAchievement>> {
    if value.get("errors").and_then(|v| v.as_array()).is_some_and(|v| !v.is_empty()) {
        return Err(ColdShelfError::AccountError("Ubisoft achievement query returned errors".into()));
    }
    let connection = value.pointer("/data/game/viewer/meta/achievements")
        .ok_or_else(|| ColdShelfError::AccountError("Ubisoft achievements unavailable".into()))?;
    let rows = connection.get("nodes").and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("Invalid Ubisoft achievements".into()))?;
    if connection.get("totalCount").and_then(|v| v.as_u64()) != Some(rows.len() as u64) {
        return Err(ColdShelfError::AccountError("Incomplete Ubisoft achievements".into()));
    }
    let mut ids = std::collections::HashSet::new();
    let mut result = Vec::new();
    for row in rows {
        let id = row.get("achievementId").and_then(|v| v.as_u64()).filter(|v| *v > 0)
            .ok_or_else(|| ColdShelfError::AccountError("Invalid Ubisoft achievement ID".into()))?.to_string();
        if !ids.insert(id.clone()) {
            return Err(ColdShelfError::AccountError("Duplicate Ubisoft achievement".into()));
        }
        let meta = row.pointer("/viewer/meta")
            .ok_or_else(|| ColdShelfError::AccountError("Ubisoft achievement status unavailable".into()))?;
        let unlocked = meta.get("isCompleted").and_then(|v| v.as_bool())
            .ok_or_else(|| ColdShelfError::AccountError("Invalid Ubisoft achievement status".into()))?;
        let unlocked_at = if unlocked {
            meta.get("completionDate").and_then(|v| v.as_str()).and_then(|v| {
                chrono::DateTime::parse_from_rfc3339(v).map(|d| d.timestamp()).ok()
                    .or_else(|| chrono::NaiveDateTime::parse_from_str(v, "%Y-%m-%dT%H:%M:%S%.f").ok().map(|d| d.and_utc().timestamp()))
            }).and_then(|v| u64::try_from(v).ok())
        } else { None };
        result.push(StoreAchievement {
            id,
            name: row.get("title").and_then(|v| v.as_str()).map(str::to_owned),
            description: row.get("description").and_then(|v| v.as_str()).map(str::to_owned),
            unlocked, unlocked_at,
        });
    }
    Ok(result)
}

fn ubisoft_last_played(value: &serde_json::Value, space_id: &str) -> Result<Option<u64>> {
    let rows = value.get("gamesPlayed").unwrap_or(value).as_array()
        .ok_or_else(|| ColdShelfError::AccountError("Invalid Ubisoft play history".into()))?;
    if rows.len() >= 100 {
        return Err(ColdShelfError::AccountError("Ubisoft play history may be incomplete".into()));
    }
    let mut found = None;
    for row in rows {
        let space = row.get("spaceId").and_then(|v| v.as_str()).ok_or_else(|| ColdShelfError::AccountError("Invalid Ubisoft history game identity".into()))?;
        let platform = row.get("spacePlatformType").or_else(|| row.get("platformType"))
            .and_then(|v| v.as_str()).ok_or_else(|| ColdShelfError::AccountError("Invalid Ubisoft history platform".into()))?;
        if space != space_id || !matches!(platform, "PC" | "uplay") { continue; }
        let date = row.pointer("/lastPlayed/updatedAt").or_else(|| row.pointer("/lastPlayed/date")).and_then(|v| v.as_str())
            .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
            .and_then(|v| u64::try_from(v.timestamp()).ok())
            .ok_or_else(|| ColdShelfError::AccountError("Invalid Ubisoft last played date".into()))?;
        if found.replace(date).is_some() {
            return Err(ColdShelfError::AccountError("Ubisoft play history identity is ambiguous".into()));
        }
    }
    Ok(found)
}

fn ubisoft_owned_game(value: &serde_json::Value, id: &str) -> Result<(String, u64)> {
    let rows = value.get("entitlements").and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("Ubisoft entitlements unavailable".into()))?;
    let mut identities = std::collections::HashSet::new();
    for row in rows {
        if !row.get("type").and_then(|v| v.as_str()).is_some_and(|v| v.eq_ignore_ascii_case("game"))
            || !row.get("accessLevel").and_then(|v| v.as_str()).is_some_and(|v| v.eq_ignore_ascii_case("owned"))
            || row.get("availability").and_then(|v| v.as_str()).is_some_and(|v| v.eq_ignore_ascii_case("expired")) {
            continue;
        }
        let product = row.get("productId").and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
        let space = row.get("spaceId").and_then(|v| v.as_str());
        let matches = product.is_some_and(|v| v.to_string() == id) || space == Some(id);
        if matches {
            let product = product.filter(|v| *v > 0)
                .ok_or_else(|| ColdShelfError::AccountError("Invalid Ubisoft product identity".into()))?;
            let space = space.filter(|v| uuid::Uuid::parse_str(v).is_ok())
                .ok_or_else(|| ColdShelfError::AccountError("Invalid Ubisoft game identity".into()))?;
            identities.insert((space.to_owned(), product));
        }
    }
    if identities.len() != 1 {
        return Err(ColdShelfError::AccountError("Ubisoft game identity missing or ambiguous".into()));
    }
    identities.into_iter().next()
        .ok_or_else(|| ColdShelfError::AccountError("Ubisoft game identity unavailable".into()))
}

fn ubisoft_playtime(value: &serde_json::Value, space_id: &str) -> Result<Option<u64>> {
    let cards = value.get("Statscards").and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("Ubisoft playtime statistics unavailable".into()))?;
    let mut totals = cards.iter().filter(|card| card.get("format").and_then(|v| v.as_str()) == Some("LongTimespan")
        && ["statName", "displayName"].iter().any(|key| {
            let name: String = card.get(key).and_then(|v| v.as_str()).unwrap_or("")
                .chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect();
            matches!(name.as_str(), "playtime" | "timeplayed" | "timeplayedtotal" | "totalplaytime" | "totalduration")
        }));
    let Some(card) = totals.next() else { return Ok(None) };
    if totals.next().is_some() {
        return Err(ColdShelfError::AccountError("Ubisoft playtime statistics are ambiguous".into()));
    }
    let raw = match card.get("value") {
        None | Some(serde_json::Value::Null) => return Ok(None),
        Some(serde_json::Value::String(s)) if s.trim().is_empty() => return Ok(None),
        Some(value) => value.as_f64().or_else(|| value.as_str().and_then(|s| s.parse().ok()))
            .filter(|v| v.is_finite() && *v >= 0.0)
            .ok_or_else(|| ColdShelfError::AccountError("Invalid Ubisoft playtime".into()))?,
    };
    let unit = card.get("unit").and_then(|v| v.as_str())
        .ok_or_else(|| ColdShelfError::AccountError("Invalid Ubisoft playtime unit".into()))?;
    let minutes = match unit {
        // Champions of Anteria reports milliseconds as Hours.
        "Hours" if space_id == "4b20d5ee-461e-4d27-8c56-e258577c5ed3"
            && card.get("statName").and_then(|v| v.as_str()) == Some("TotalDuration") => raw / 60000.0,
        "Hours" => raw * 60.0,
        "Minutes" => raw,
        "Seconds" => raw / 60.0,
        "Miliseconds" | "Milliseconds" => raw / 60000.0,
        _ => return Err(ColdShelfError::AccountError("Unsupported Ubisoft playtime unit".into())),
    };
    if !minutes.is_finite() || minutes >= u64::MAX as f64 {
        return Err(ColdShelfError::AccountError("Invalid Ubisoft playtime".into()));
    }
    Ok(Some(minutes.floor() as u64))
}

pub fn fetch_game_activity(ticket: &str, session_id: &str, user_id: Option<&str>, space_id: &str, language: &str) -> Result<StoreGameActivity> {
    if space_id.is_empty() || space_id.len() > 128 || !space_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || ticket.is_empty() || session_id.is_empty() {
        return Err(ColdShelfError::AccountError("Ubisoft activity identity unavailable".into()));
    }
    let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none()).build()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    let send = |request: reqwest::blocking::RequestBuilder| -> Result<serde_json::Value> {
        let response = request.send().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        if !response.status().is_success() {
            return Err(ColdShelfError::AccountError(format!("Ubisoft activity request failed: HTTP {}", response.status())));
        }
        response.json().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))
    };
    let desktop = (|| -> Result<serde_json::Value> {
        let session = send(client.put("https://public-ubiservices.ubi.com/v3/profiles/sessions")
            .header("Authorization", format!("Ubi_v1 t={ticket}"))
            .header("Ubi-AppId", UBI_LIBRARY_APP_ID)
            .header("Ubi-SessionId", session_id)
            .header("Ubi-RequestedPlatformType", UBI_PLATFORM_TYPE)
            .json(&serde_json::json!({"rememberMe":false})))?;
        if session.get("ticket").and_then(|v| v.as_str()).filter(|v| !v.is_empty()).is_none()
            || session.get("sessionId").and_then(|v| v.as_str()).filter(|v| !v.is_empty()).is_none() {
            return Err(ColdShelfError::AccountError("Ubisoft desktop session unavailable".into()));
        }
        if let Some(expected) = user_id {
            if session.get("userId").or_else(|| session.get("profileId")).and_then(|v| v.as_str()) != Some(expected) {
                return Err(ColdShelfError::AccountError("Ubisoft session account mismatch".into()));
            }
        }
        Ok(session)
    })();
    let desktop_session = || desktop.as_ref().map_err(|e| ColdShelfError::AccountError(e.to_string()));
    let headers = |request: reqwest::blocking::RequestBuilder| -> Result<_> {
        let session = desktop_session()?;
        let client_ticket = session.get("ticket").and_then(|v| v.as_str())
            .ok_or_else(|| ColdShelfError::AccountError("Ubisoft desktop ticket unavailable".into()))?;
        let client_sid = session.get("sessionId").and_then(|v| v.as_str())
            .ok_or_else(|| ColdShelfError::AccountError("Ubisoft desktop session ID unavailable".into()))?;
        Ok(request.header("Authorization", format!("Ubi_v1 t={client_ticket}"))
            .header("Ubi-AppId", UBI_LIBRARY_APP_ID)
            .header("Ubi-SessionId", client_sid))
    };
    let entitlements = headers(client.get("https://api-ubiservices.ubi.com/v1/profiles/me/global/ubiconnect/entitlement/api/entitlements"))
        .and_then(&send);
    let owned = entitlements.as_ref().map_err(|e| ColdShelfError::AccountError(e.to_string()))
        .and_then(|data| ubisoft_owned_game(data, space_id));
    let resolved_space = || -> Result<&str> {
        if uuid::Uuid::parse_str(space_id).is_ok() { return Ok(space_id); }
        owned.as_ref().map(|(space, _)| space.as_str()).map_err(|e| ColdShelfError::AccountError(e.to_string()))
    };
    let history = (|| -> Result<Option<u64>> {
        let space_id = resolved_space()?;
        let session = send(client.post("https://public-ubiservices.ubi.com/v3/profiles/sessions")
            .header("Authorization", format!("Ubi_v1 t={ticket}"))
            .header("Ubi-AppId", UBI_HISTORY_APP_ID)
            .header("Ubi-SessionId", session_id)
            .header("Ubi-RequestedPlatformType", UBI_PLATFORM_TYPE)
            .json(&serde_json::json!({})))?;
        let history_ticket = session.get("ticket").and_then(|v| v.as_str()).filter(|v| !v.is_empty())
            .ok_or_else(|| ColdShelfError::AccountError("Ubisoft history session unavailable".into()))?;
        let history_sid = session.get("sessionId").and_then(|v| v.as_str()).filter(|v| !v.is_empty())
            .ok_or_else(|| ColdShelfError::AccountError("Ubisoft history session ID unavailable".into()))?;
        if let Some(expected) = user_id {
            if session.get("userId").and_then(|v| v.as_str()) != Some(expected) {
                return Err(ColdShelfError::AccountError("Ubisoft history account mismatch".into()));
            }
        }
        let value = send(client.get("https://public-ubiservices.ubi.com/v1/profiles/me/gamesplayed")
            .header("Authorization", format!("Ubi_v1 t={history_ticket}"))
            .header("Ubi-AppId", UBI_HISTORY_APP_ID)
            .header("Ubi-SessionId", history_sid)
            .query(&[("spaceIds", space_id), ("limit", "100")]))?;
        ubisoft_last_played(&value, space_id)
    })();
    let result = (|| -> Result<Vec<StoreAchievement>> {
        let (space_id, product_id) = owned.as_ref().map_err(|e| ColdShelfError::AccountError(e.to_string()))?;
        let value = send(headers(client.post(UBI_LIBRARY_URL))?.header("Ubi-LocaleCode", language).json(&serde_json::json!({
            "operationName":"GetAchievements",
            "query":"query GetAchievements($spaceId: String!, $productId: Int) { game(spaceId: $spaceId) { viewer { meta { achievements(productId: $productId) { totalCount nodes { achievementId title description viewer { meta { completionDate isCompleted } } } } } } } }",
            "variables":{"spaceId":space_id,"productId":product_id}
        })))?;
        ubisoft_achievements(&value)
    })();
    let playtime = (|| -> Result<Option<u64>> {
        let space_id = resolved_space()?;
        let user = desktop_session()?.get("userId").and_then(|v| v.as_str())
            .filter(|v| uuid::Uuid::parse_str(v).is_ok())
            .ok_or_else(|| ColdShelfError::AccountError("Ubisoft playtime user identity unavailable".into()))?;
        let response = headers(client.get(format!("https://public-ubiservices.ubi.com/v1/profiles/{user}/statscard")))?
            .header("Ubi-RequestedPlatformType", UBI_PLATFORM_TYPE)
            .header("Ubi-LocaleCode", "en-GB")
            .query(&[("spaceId", space_id)]).send()
            .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        if response.status() == reqwest::StatusCode::PRECONDITION_FAILED { return Ok(None); }
        if !response.status().is_success() {
            return Err(ColdShelfError::AccountError(format!("Ubisoft playtime request failed: HTTP {}", response.status())));
        }
        let value = response.json().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        ubisoft_playtime(&value, space_id)
    })();
    let (achievements, achievements_error) = match result { Ok(value) => (Some(value), None), Err(e) => (None, Some(e.to_string())) };
    let (last_played, last_played_error) = match history { Ok(value) => (value, None), Err(e) => (None, Some(e.to_string())) };
    let (playtime_minutes, playtime_error) = match playtime { Ok(value) => (value, None), Err(e) => (None, Some(e.to_string())) };
    Ok(StoreGameActivity { playtime_minutes, last_played, last_played_error, playtime_error, achievements, achievements_error, ..Default::default() })
}

/// Official Ubisoft Connect login URL opened inside ColdShelf's isolated auth webview.
pub fn login_url() -> &'static str {
    "https://connect.ubisoft.com/login?appId=f35adcb5-1911-440c-b1c9-48fdc1701c68&genomeId=5b36b900-65d8-47f3-93c8-86bdaa48ab50&lang=en-US&nextUrl=https%3A%2F%2Fconnect.ubisoft.com%2Fready"
}

/// Parses Ubisoft `public-ubiservices.ubi.com` owned applications/games JSON payload.
pub fn parse_ubisoft_applications_json(raw_json: &str) -> Result<Vec<OwnedCloudGame>> {
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if trimmed.starts_with('[') {
        return parse_ubisoft_games_json(trimmed);
    }
    let val: serde_json::Value = serde_json::from_str(trimmed)?;
    let arr = val
        .get("applications")
        .or_else(|| val.get("games"))
        .or_else(|| val.get("items"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    for item in arr {
        let app_type = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if app_type.eq_ignore_ascii_case("Dlc") || app_type.eq_ignore_ascii_case("Package") {
            continue;
        }
        let id = item
            .get("applicationId")
            .or_else(|| item.get("spaceId"))
            .or_else(|| item.get("productId"))
            .or_else(|| item.get("uplayId"))
            .or_else(|| item.get("id"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let Some(store_app_id) = id else {
            continue;
        };
        let title = item
            .get("name")
            .or_else(|| item.get("title"))
            .or_else(|| item.get("displayName"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&store_app_id)
            .to_owned();
        by_id
            .entry(store_app_id.clone())
            .and_modify(|existing| {
                if existing.title == existing.store_app_id && title != store_app_id {
                    existing.title = title.clone();
                }
            })
            .or_insert(OwnedCloudGame {
                store: StoreKind::Ubisoft,
                store_app_id,
                title,
                platform: Platform::Windows,
            });
    }
    let mut out: Vec<OwnedCloudGame> = by_id.into_values().collect();
    out.sort_by_key(|g| g.title.to_lowercase());
    Ok(out)
}

fn fetch_ubisoft_library(
    client: &reqwest::blocking::Client,
    endpoint: &str,
    ticket: &str,
    session_id: Option<&str>,
) -> Result<Vec<OwnedCloudGame>> {
    const PAGE_SIZE: usize = 50;
    const MAX_PAGES: usize = 200;
    const QUERY: &str = "query OwnedGames($limit: Int, $offset: Int) { viewer { games(limit: $limit, offset: $offset) { totalCount nodes { id spaceId name } } } }";
    let mut by_id = BTreeMap::new();
    let mut offset = 0;
    for _ in 0..MAX_PAGES {
        let mut req = client
            .post(endpoint)
            .header("Authorization", format!("Ubi_v1 t={ticket}"))
            .header("Ubi-AppId", UBI_LIBRARY_APP_ID)
            .header("Ubi-RequestedPlatformType", UBI_PLATFORM_TYPE)
            .json(&serde_json::json!({
                "operationName": "OwnedGames",
                "query": QUERY,
                "variables": { "limit": PAGE_SIZE, "offset": offset }
            }));
        if let Some(sid) = session_id.map(str::trim).filter(|s| !s.is_empty()) {
            req = req.header("Ubi-SessionId", sid);
        }
        let response = req
            .send()
            .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        if !response.status().is_success() {
            return Err(ColdShelfError::AccountError(format!(
                "Ubisoft library request returned HTTP {}",
                response.status()
            )));
        }
        let body: serde_json::Value = response
            .json()
            .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        if body
            .get("errors")
            .and_then(|v| v.as_array())
            .is_some_and(|e| !e.is_empty())
        {
            return Err(ColdShelfError::AccountError(
                "Ubisoft library GraphQL request returned errors".to_owned(),
            ));
        }
        let page = body.pointer("/data/viewer/games").ok_or_else(|| {
            ColdShelfError::AccountError("Ubisoft library response is missing games".to_owned())
        })?;
        let nodes = page
            .get("nodes")
            .and_then(|v| v.as_array())
            .ok_or_else(|| {
                ColdShelfError::AccountError(
                    "Ubisoft library response is missing game nodes".to_owned(),
                )
            })?;
        let total = page
            .get("totalCount")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| {
                ColdShelfError::AccountError(
                    "Ubisoft library response is missing totalCount".to_owned(),
                )
            })?;
        for node in nodes {
            let id = node
                .get("spaceId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    ColdShelfError::AccountError(
                        "Ubisoft library game is missing spaceId".to_owned(),
                    )
                })?;
            let name = node
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    ColdShelfError::AccountError("Ubisoft library game is missing name".to_owned())
                })?;
            by_id
                .entry(id.to_owned())
                .or_insert_with(|| OwnedCloudGame {
                    store: StoreKind::Ubisoft,
                    store_app_id: id.to_owned(),
                    title: name.to_owned(),
                    platform: Platform::Windows,
                });
        }
        offset += nodes.len();
        if offset as u64 >= total {
            let mut games: Vec<_> = by_id.into_values().collect();
            games.sort_by_key(|g| g.title.to_lowercase());
            return Ok(games);
        }
        if nodes.is_empty() {
            return Err(ColdShelfError::AccountError(
                "Ubisoft library pagination ended before totalCount".to_owned(),
            ));
        }
    }
    Err(ColdShelfError::AccountError(
        "Ubisoft library pagination exceeded 200 pages".to_owned(),
    ))
}

/// Fetches the Ubisoft Connect game library using the authenticated GraphQL endpoint.
pub fn fetch_owned_games_with_progress(
    ticket: &str,
    session_id: Option<&str>,
    _user_id: Option<&str>,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    let clean_ticket = ticket.trim();
    if clean_ticket.is_empty() {
        return Err(ColdShelfError::AccountError(
            "Ubisoft session ticket was empty; please sign in again".to_owned(),
        ));
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;

    emit_progress(
        progress,
        StoreKind::Ubisoft,
        "fetching_pages",
        0,
        None,
        Some(1),
        Some("Querying Ubisoft Connect game library".to_owned()),
    );

    let games = fetch_ubisoft_library(&client, UBI_LIBRARY_URL, clean_ticket, session_id)?;
    emit_progress(
        progress,
        StoreKind::Ubisoft,
        "merging_catalog",
        games.len(),
        Some(games.len()),
        Some(1),
        None,
    );
    Ok(games)
}

/// Parses JSON game entries captured from an authenticated Ubisoft webview session.
pub fn parse_ubisoft_games_json(raw_json: &str) -> Result<Vec<OwnedCloudGame>> {
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<UbisoftGameRow> = serde_json::from_str(trimmed)?;
    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    for r in rows {
        let Some(id) = r.id.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()) else {
            continue;
        };
        let title = r
            .name
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| id.clone());
        by_id.entry(id.clone()).or_insert(OwnedCloudGame {
            store: StoreKind::Ubisoft,
            store_app_id: id,
            title,
            platform: Platform::current(),
        });
    }
    let mut out: Vec<OwnedCloudGame> = by_id.into_values().collect();
    out.sort_by_key(|g| g.title.to_lowercase());
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUbisoftSession {
    pub account_label: Option<String>,
    pub session_token: Option<String>,
    pub cloud_games: Vec<OwnedCloudGame>,
}

/// Validates and normalizes captured Ubisoft Connect session metadata and game list.
pub fn parse_ubisoft_session_payload(
    account_label: Option<&str>,
    session_token: Option<&str>,
    games_json: Option<&str>,
) -> Result<ParsedUbisoftSession> {
    let account_label = account_label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let session_token = session_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let cloud_games = match games_json {
        Some(raw) if !raw.trim().is_empty() => parse_ubisoft_games_json(raw)?,
        _ => Vec::new(),
    };
    Ok(ParsedUbisoftSession {
        account_label,
        session_token,
        cloud_games,
    })
}

/// Reconciles cloud-discovered Ubisoft titles with locally scanned Ubisoft installs.
pub fn reconcile_with_local(
    cloud_games: Vec<OwnedCloudGame>,
    custom_paths: &[PathBuf],
) -> Result<Vec<OwnedCloudGame>> {
    let local = UbisoftAdapter.scan_games(custom_paths)?;
    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    for g in local.into_iter().map(|e| OwnedCloudGame {
        store: StoreKind::Ubisoft,
        store_app_id: e.store_app_id,
        title: e.title,
        platform: e.platform,
    }) {
        by_id.insert(g.store_app_id.clone(), g);
    }
    // The client's own ownership cache lists every owned game with its numeric Uplay ID,
    // which the install/launch URIs need and the cloud library does not expose.
    for c in crate::stores::ubisoft_cache::read_cached_owned_games() {
        let id = c.uplay_id.to_string();
        by_id.entry(id.clone()).or_insert(OwnedCloudGame {
            store: StoreKind::Ubisoft,
            store_app_id: id,
            title: c.name,
            platform: Platform::Windows,
        });
    }
    let mut seen_titles = std::collections::BTreeSet::new();
    by_id.retain(|_, g| seen_titles.insert(g.title.to_lowercase()));
    let local_titles = seen_titles;
    for g in cloud_games {
        // Stale cached local rows or cloud rows for an installed game must not duplicate the local entry.
        if local_titles.contains(&g.title.to_lowercase()) {
            continue;
        }
        by_id.entry(g.store_app_id.clone()).or_insert(g);
    }
    let mut merged: Vec<OwnedCloudGame> = by_id.into_values().collect();
    merged.sort_by_key(|g| g.title.to_lowercase());
    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owned_game_maps_product_and_space_without_guessing() {
        let space = "00000000-0000-0000-0000-000000000001";
        let entry = serde_json::json!({"productId":"123","spaceId":space,"type":"Game","accessLevel":"Owned"});
        let mut data = serde_json::json!({"entitlements":[entry.clone(), entry]});
        assert_eq!(ubisoft_owned_game(&data, "123").unwrap(), (space.to_owned(), 123));
        assert_eq!(ubisoft_owned_game(&data, space).unwrap(), (space.to_owned(), 123));
        assert!(ubisoft_owned_game(&data, "124").is_err());
        data["entitlements"].as_array_mut().unwrap().push(serde_json::json!({
            "productId":123,"spaceId":"00000000-0000-0000-0000-000000000002","type":"Game","accessLevel":"Owned"
        }));
        assert!(ubisoft_owned_game(&data, "123").is_err());
        data["entitlements"][2]["spaceId"] = "invalid".into();
        assert!(ubisoft_owned_game(&data, "123").is_err());
        assert!(ubisoft_owned_game(&serde_json::json!({"entitlements":[
            {"productId":123,"spaceId":space,"type":"Game","accessLevel":"Subscription"}
        ]}), "123").is_err());
    }

    #[test]
    fn playtime_uses_only_unambiguous_named_totals_and_preserves_unknown() {
        let id = "00000000-0000-0000-0000-000000000001";
        let card = |unit, value| serde_json::json!({"Statscards":[
            {"format":"LongTimespan","statName":"TotalDuration","unit":unit,"value":value}
        ]});
        for (unit, value) in [("Seconds", "3660"), ("Minutes", "61"), ("Hours", "1.0166666667"), ("Miliseconds", "3660000")] {
            assert_eq!(ubisoft_playtime(&card(unit, value), id).unwrap(), Some(61));
        }
        assert_eq!(ubisoft_playtime(&card("Seconds", "0"), id).unwrap(), Some(0));
        assert_eq!(ubisoft_playtime(&card("Seconds", ""), id).unwrap(), None);
        let mut null = card("Seconds", "");
        null["Statscards"][0]["value"] = serde_json::Value::Null;
        assert_eq!(ubisoft_playtime(&null, id).unwrap(), None);
        assert!(ubisoft_playtime(&card("Seconds", "-1"), id).is_err());
        assert!(ubisoft_playtime(&card("Seconds", "NaN"), id).is_err());
        assert!(ubisoft_playtime(&card("Unknown", "1"), id).is_err());
        assert_eq!(ubisoft_playtime(&card("Hours", "3600000"), "4b20d5ee-461e-4d27-8c56-e258577c5ed3").unwrap(), Some(60));
        let mut data = card("Seconds", "60");
        let duplicate = data["Statscards"][0].clone();
        data["Statscards"].as_array_mut().unwrap().push(duplicate);
        assert!(ubisoft_playtime(&data, id).is_err());
        assert_eq!(ubisoft_playtime(&serde_json::json!({"Statscards":[
            {"format":"LongTimespan","statName":"CombatTime","unit":"Seconds","value":"60"}
        ]}), id).unwrap(), None);
        let mut for_honor = serde_json::json!({"Statscards":[
            {"format":"LongTimespan","statName":"TimePlayedTotal","unit":"Seconds","value":"3660"},
            {"format":"LongTimespan","statName":"TimePlayedPVP","unit":"Seconds","value":"3600"}
        ]});
        assert_eq!(ubisoft_playtime(&for_honor, id).unwrap(), Some(61));
        for_honor["Statscards"][0]["value"] = "".into();
        assert_eq!(ubisoft_playtime(&for_honor, id).unwrap(), None);
    }

    #[test]
    fn last_played_requires_exact_space_platform_and_valid_history() {
        let rows = serde_json::json!([
            {"spaceId":"game","platformType":"psn","lastPlayed":{"date":"2024-01-01T00:00:00Z"}},
            {"spaceId":"game","platformType":"uplay","lastPlayed":{"date":"2023-11-14T22:13:20Z"}}
        ]);
        assert_eq!(ubisoft_last_played(&rows, "game").unwrap(), Some(1700000000));
        assert_eq!(ubisoft_last_played(&rows, "other").unwrap(), None);
        assert!(ubisoft_last_played(&serde_json::json!({}), "game").is_err());
        assert!(ubisoft_last_played(&serde_json::json!([{"spaceId":"game","platformType":"uplay","lastPlayed":{"date":"bad"}}]), "game").is_err());
        assert!(ubisoft_last_played(&serde_json::json!([{},{}]), "game").is_err());
        assert!(ubisoft_last_played(&serde_json::json!([rows[1], rows[1]]), "game").is_err());
        assert!(ubisoft_last_played(&serde_json::Value::Array(vec![rows[0].clone(); 100]), "game").is_err());
    }

    #[test]
    fn last_played_accepts_current_gamesplayed_schema_without_inventing_missing_dates() {
        let mut response = serde_json::json!({"gamesPlayed":[
            {"spaceId":"game","spacePlatformType":"psn","lastPlayed":{"updatedAt":"2024-01-01T00:00:00Z"}},
            {"spaceId":"other","spacePlatformType":"PC","lastPlayed":{"updatedAt":"2024-01-01T00:00:00Z"}},
            {"spaceId":"game","spacePlatformType":"PC","lastPlayed":{"updatedAt":"2023-11-14T22:13:20Z"}}
        ]});
        assert_eq!(ubisoft_last_played(&response, "game").unwrap(), Some(1700000000));
        assert_eq!(ubisoft_last_played(&response, "missing").unwrap(), None);
        assert_eq!(ubisoft_last_played(&serde_json::json!({"gamesPlayed":[]}), "game").unwrap(), None);
        assert!(ubisoft_last_played(&serde_json::json!({"gamesPlayed":null}), "game").is_err());
        response["gamesPlayed"][2]["lastPlayed"] = serde_json::json!({"lastModified":"2023-11-14T22:13:20Z"});
        assert!(ubisoft_last_played(&response, "game").is_err());
        response["gamesPlayed"][2]["lastPlayed"] = serde_json::json!({"updatedAt":"bad"});
        assert!(ubisoft_last_played(&response, "game").is_err());
        response["gamesPlayed"][2]["lastPlayed"] = serde_json::json!({"updatedAt":"2023-11-14T22:13:20Z"});
        let duplicate = response["gamesPlayed"][2].clone();
        response["gamesPlayed"].as_array_mut().unwrap().push(duplicate);
        assert!(ubisoft_last_played(&response, "game").is_err());
    }

    #[test]
    fn activity_rejects_incomplete_achievement_lists_and_missing_status() {
        let value = serde_json::json!({"data":{"game":{"viewer":{"meta":{"achievements":{
            "totalCount":1,"nodes":[{"achievementId":1,"title":"First","viewer":{"meta":{"isCompleted":true,"completionDate":"2023-11-14T22:13:20"}}}]
        }}}}}});
        let items = ubisoft_achievements(&value).unwrap();
        assert_eq!(items[0].unlocked_at, Some(1700000000));
        assert!(ubisoft_achievements(&serde_json::json!({"data":{"game":{"viewer":{"meta":{"achievements":{"totalCount":2,"nodes":[]}}}}}})).is_err());
        assert!(ubisoft_achievements(&serde_json::json!({"data":{"game":{"viewer":{"meta":{"achievements":{"totalCount":1,"nodes":[{"achievementId":1}]}}}}}})).is_err());
    }
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn serve_library(responses: Vec<String>) -> (String, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/library", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let mut offset = 0;
            for response in responses {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut request = Vec::new();
                let mut buf = [0; 4096];
                let (header_end, length) = loop {
                    let n = stream.read(&mut buf).unwrap();
                    assert!(n > 0);
                    request.extend_from_slice(&buf[..n]);
                    if let Some(pos) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&request[..pos]).to_ascii_lowercase();
                        assert!(headers.starts_with("post /library "));
                        assert!(headers.contains("authorization: ubi_v1 t=test-ticket"));
                        assert!(headers.contains("ubi-sessionid: test-session"));
                        let length = headers
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length:"))
                            .unwrap()
                            .trim()
                            .parse::<usize>()
                            .unwrap();
                        break (pos + 4, length);
                    }
                };
                while request.len() < header_end + length {
                    let n = stream.read(&mut buf).unwrap();
                    assert!(n > 0);
                    request.extend_from_slice(&buf[..n]);
                }
                let body: serde_json::Value =
                    serde_json::from_slice(&request[header_end..header_end + length]).unwrap();
                assert_eq!(body["variables"]["offset"], offset);
                let response_json: serde_json::Value = serde_json::from_str(&response).unwrap();
                offset += response_json
                    .pointer("/data/viewer/games/nodes")
                    .and_then(|v| v.as_array())
                    .map_or(0, |v| v.len());
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    response.len(),
                    response
                )
                .unwrap();
            }
        });
        (endpoint, handle)
    }

    #[test]
    fn fetches_library_pages_with_names_instead_of_profile_applications() {
        let first = serde_json::json!({"data":{"viewer":{"games":{
            "totalCount": 2, "nodes":[{"spaceId":"game-one","name":"Watch Dogs 2","id":"node"}]
        }}}})
        .to_string();
        let second = serde_json::json!({"data":{"viewer":{"games":{
            "totalCount": 2, "nodes":[{"spaceId":"game-two","name":"Rayman Legends","id":"node-2"}]
        }}}})
        .to_string();
        let (endpoint, server) = serve_library(vec![first, second]);
        let games = fetch_ubisoft_library(
            &reqwest::blocking::Client::new(),
            &endpoint,
            "test-ticket",
            Some("test-session"),
        )
        .unwrap();
        server.join().unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].store_app_id, "game-two");
        assert_eq!(games[0].title, "Rayman Legends");
        assert_eq!(games[1].title, "Watch Dogs 2");
    }

    #[test]
    fn rejects_graphql_errors_and_incomplete_pages() {
        for response in [
            r#"{"errors":[{"message":"not authorized"}],"data":{"viewer":{"games":{"totalCount":0,"nodes":[]}}}}"#,
            r#"{"data":{"viewer":{"games":{"totalCount":1,"nodes":[]}}}}"#,
            r#"{"data":{"viewer":{"games":{"totalCount":1,"nodes":[{"spaceId":"id"}]}}}}"#,
        ] {
            let (endpoint, server) = serve_library(vec![response.to_owned()]);
            assert!(fetch_ubisoft_library(
                &reqwest::blocking::Client::new(),
                &endpoint,
                "test-ticket",
                Some("test-session")
            )
            .is_err());
            server.join().unwrap();
        }
    }

    #[test]
    fn accepts_an_empty_library() {
        let response = r#"{"data":{"viewer":{"games":{"totalCount":0,"nodes":[]}}}}"#;
        let (endpoint, server) = serve_library(vec![response.to_owned()]);
        let games = fetch_ubisoft_library(
            &reqwest::blocking::Client::new(),
            &endpoint,
            "test-ticket",
            Some("test-session"),
        )
        .unwrap();
        server.join().unwrap();
        assert!(games.is_empty());
    }

    #[test]
    fn parses_ubisoft_session_payload_cleanly() {
        let raw = r#"[{"spaceId":"2688","name":"Watch Dogs 2"},{"id":"5120","title":"Assassin's Creed Odyssey"}]"#;
        let parsed =
            parse_ubisoft_session_payload(Some("Ezio"), Some("ubi_tok_1"), Some(raw)).unwrap();
        assert_eq!(parsed.account_label.as_deref(), Some("Ezio"));
        assert_eq!(parsed.session_token.as_deref(), Some("ubi_tok_1"));
        assert_eq!(parsed.cloud_games.len(), 2);
        assert_eq!(parsed.cloud_games[0].store, StoreKind::Ubisoft);
        assert_eq!(parsed.cloud_games[0].title, "Assassin's Creed Odyssey");
    }

    #[test]
    fn parses_ubisoft_public_services_applications_response() {
        assert_eq!(UBI_APP_ID, "f35adcb5-1911-440c-b1c9-48fdc1701c68");
        assert!(login_url().contains("appId=f35adcb5-1911-440c-b1c9-48fdc1701c68"));
        assert!(login_url().contains("genomeId=5b36b900-65d8-47f3-93c8-86bdaa48ab50"));

        let api_json = r#"{
            "applications": [
                {"applicationId":"app-101","spaceId":"sp-1","name":"Rayman Legends","type":"Game"},
                {"applicationId":"app-101","spaceId":"sp-1","name":"Zzz Duplicate Rayman","type":"Game"},
                {"applicationId":"app-dlc","spaceId":"sp-2","name":"Season Pass","type":"Dlc"}
            ]
        }"#;
        let games = parse_ubisoft_applications_json(api_json).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].store_app_id, "app-101");
        assert_eq!(games[0].title, "Rayman Legends");
    }
}
