//! Clean-room EA App 3.0 OAuth (`ORIGIN_JS_SDK`) + Juno GraphQL / Consolidated Entitlements client.

use crate::accounts::{emit_progress, StoreAchievement, StoreGameActivity, SyncProgressFn};
use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use crate::stores::ea::EaAdapter;
use crate::stores::StoreAdapter;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EaGameRow {
    #[serde(alias = "contentId", alias = "offerId", alias = "gameId")]
    id: Option<String>,
    #[serde(alias = "title", alias = "displayName", alias = "gameName")]
    name: Option<String>,
}

fn ea_achievements(value: &serde_json::Value) -> Result<Vec<StoreAchievement>> {
    let sets = value.pointer("/data/achievements").and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("EA achievements unavailable".into()))?;
    let mut ids = std::collections::HashSet::new();
    let mut result = Vec::new();
    for set in sets {
        let set_id = set.get("id").and_then(|v| v.as_str()).filter(|v| !v.is_empty())
            .ok_or_else(|| ColdShelfError::AccountError("Invalid EA achievement set".into()))?;
        let rows = set.get("achievements").and_then(|v| v.as_array())
            .ok_or_else(|| ColdShelfError::AccountError("Invalid EA achievements".into()))?;
        for row in rows {
            let id = row.get("id").and_then(|v| v.as_str()).filter(|v| !v.is_empty())
                .ok_or_else(|| ColdShelfError::AccountError("Invalid EA achievement ID".into()))?;
            let id = format!("{set_id}:{id}");
            if !ids.insert(id.clone()) {
                return Err(ColdShelfError::AccountError("Duplicate EA achievement".into()));
            }
            let unlocked = row.get("awardCount").and_then(|v| v.as_u64())
                .ok_or_else(|| ColdShelfError::AccountError("Invalid EA achievement status".into()))? > 0;
            let unlocked_at = if unlocked {
                row.get("date").and_then(|v| v.as_str())
                    .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
                    .and_then(|v| u64::try_from(v.timestamp()).ok())
            } else { None };
            result.push(StoreAchievement {
                id,
                name: row.get("name").and_then(|v| v.as_str()).map(str::to_owned),
                description: row.get("description").and_then(|v| v.as_str()).map(str::to_owned),
                unlocked,
                unlocked_at,
            });
        }
    }
    Ok(result)
}

fn ea_owned_game<'a>(library: &'a serde_json::Value, id: &str) -> Result<&'a serde_json::Value> {
    let items = library.pointer("/data/me/ownedGameProducts/items").and_then(|v| v.as_array())
        .filter(|v| v.len() < 9999)
        .ok_or_else(|| ColdShelfError::AccountError("EA owned game identities unavailable or incomplete".into()))?;
    let mut matches = items.iter().filter(|item|
        item.get("originOfferId").and_then(|v| v.as_str()) == Some(id)
            || item.pointer("/product/id").and_then(|v| v.as_str()) == Some(id));
    let game = matches.next().ok_or_else(|| ColdShelfError::AccountError("EA game identity missing or ambiguous".into()))?;
    if matches.next().is_some() {
        return Err(ColdShelfError::AccountError("EA game identity missing or ambiguous".into()));
    }
    Ok(game)
}

fn ea_recent_game<'a>(value: &'a serde_json::Value, slug: &str) -> Result<Option<&'a serde_json::Value>> {
    let items = value.pointer("/data/me/recentGames/items").and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("EA playtime response unavailable".into()))?;
    match items.as_slice() {
        [] => Ok(None),
        [item] if item.get("gameSlug").and_then(|v| v.as_str()) == Some(slug) => Ok(Some(item)),
        _ => Err(ColdShelfError::AccountError("EA playtime identity missing or ambiguous".into())),
    }
}

fn ea_playtime(item: &serde_json::Value) -> Result<u64> {
    let value = item.get("totalPlayTimeSeconds")
        .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
        .ok_or_else(|| ColdShelfError::AccountError("Invalid EA playtime".into()))?;
    Ok(value / 60)
}

fn ea_last_played(item: &serde_json::Value) -> Result<Option<u64>> {
    match item.get("lastSessionEndDate") {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(value) => value.as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .and_then(|date| u64::try_from(date.timestamp()).ok())
            .map(Some)
            .ok_or_else(|| ColdShelfError::AccountError("Invalid EA last played date".into())),
    }
}

pub fn fetch_game_activity(access_token: &str, id: &str) -> Result<StoreGameActivity> {
    if id.trim().is_empty() || id.len() > 200 {
        return Err(ColdShelfError::AccountError("Invalid EA game ID".into()));
    }
    let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none()).build()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    let query = |query: &str, variables: serde_json::Value| -> Result<serde_json::Value> {
        let response = client.post("https://service-aggregation-layer.juno.ea.com/graphql")
            .bearer_auth(access_token)
            .header("x-client-id", "EAX-JUNO-CLIENT")
            .header(reqwest::header::REFERER, "https://pc.ea.com/")
            .header(reqwest::header::USER_AGENT, "EAApp/PC/13.680.0.6193")
            .json(&serde_json::json!({"query": query, "variables": variables}))
            .send().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        if !response.status().is_success() {
            return Err(ColdShelfError::AccountError(format!("EA activity request failed: HTTP {}", response.status())));
        }
        let value: serde_json::Value = response.json().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        if value.get("errors").and_then(|v| v.as_array()).is_some_and(|v| !v.is_empty()) {
            return Err(ColdShelfError::AccountError("EA activity query returned errors".into()));
        }
        Ok(value)
    };
    let library = query(
        r#"query { me { player { psd } ownedGameProducts(locale: "DEFAULT", storefronts: [EA], platforms: [PC], entitlementEnabled: true, productFound: true, ownershipMethod: [PURCHASE, REDEMPTION, ENTITLEMENT_GRANT, DIRECT_ENTITLEMENT], type: [DIGITAL_FULL_GAME, PACKAGED_FULL_GAME], paging: { limit: 9999 }) { items { originOfferId product { id gameSlug } } } } }"#,
        serde_json::json!({}),
    );
    let result = (|| -> Result<Vec<StoreAchievement>> {
        let library = library.as_ref().map_err(|e| ColdShelfError::AccountError(e.to_string()))?;
        let psd = library.pointer("/data/me/player/psd").and_then(|v| v.as_str()).filter(|v| !v.is_empty())
            .ok_or_else(|| ColdShelfError::AccountError("EA player identity unavailable".into()))?;
        let offer = ea_owned_game(library, id)?.get("originOfferId").and_then(|v| v.as_str()).filter(|v| !v.is_empty())
            .ok_or_else(|| ColdShelfError::AccountError("EA game offer ID unavailable".into()))?;
        let value = query(
            "query GetAchievements($offerId: String!, $playerPsd: String!, $locale: Locale!) { achievements(offerId: $offerId, playerPsd: $playerPsd, showHidden: true, locale: $locale) { id achievements { id name description awardCount date } } }",
            serde_json::json!({"offerId": offer, "playerPsd": psd, "locale": "US"}),
        )?;
        ea_achievements(&value)
    })();
    let recent = (|| -> Result<Option<serde_json::Value>> {
        let library = library.as_ref().map_err(|e| ColdShelfError::AccountError(e.to_string()))?;
        let slug = ea_owned_game(library, id)?.pointer("/product/gameSlug").and_then(|v| v.as_str())
            .filter(|v| !v.is_empty())
            .ok_or_else(|| ColdShelfError::AccountError("EA playtime game identity unavailable".into()))?;
        let value = query(
            "query Activity($slugs: [String!]) { me { recentGames(gameSlugs: $slugs) { items { gameSlug totalPlayTimeSeconds lastSessionEndDate } } } }",
            serde_json::json!({"slugs": [slug]}),
        )?;
        Ok(ea_recent_game(&value, slug)?.cloned())
    })();
    let (playtime_minutes, playtime_error, last_played, last_played_error) = match recent {
        Ok(Some(item)) => {
            let (time, time_error) = match ea_playtime(&item) { Ok(v) => (Some(v), None), Err(e) => (None, Some(e.to_string())) };
            let (last, last_error) = match ea_last_played(&item) { Ok(v) => (v, None), Err(e) => (None, Some(e.to_string())) };
            (time, time_error, last, last_error)
        }
        Ok(None) => (None, None, None, None),
        Err(e) => (None, Some(e.to_string()), None, Some(e.to_string())),
    };
    let (achievements, achievements_error) = match result { Ok(value) => (Some(value), None), Err(e) => (None, Some(e.to_string())) };
    Ok(StoreGameActivity { playtime_minutes, last_played, last_played_error, playtime_error, achievements, achievements_error, ..Default::default() })
}

/// Official EA web login URL (`EADOTCOM-WEB-SERVER`) opened inside ColdShelf's isolated auth webview,
/// followed by silent `ORIGIN_JS_SDK` `prompt=none` bearer token exchange once EA session cookies are set.
pub fn login_url() -> &'static str {
    "https://accounts.ea.com/connect/auth?client_id=EADOTCOM-WEB-SERVER&response_type=code&redirect_uri=https%3A%2F%2Fwww.ea.com%2Flogin_check&locale=en_US"
}

/// Silent EA token exchange URL used immediately after EA web sign-in sets `remid`/`sid` session cookies.
pub fn silent_token_url() -> &'static str {
    "https://accounts.ea.com/connect/auth?client_id=ORIGIN_JS_SDK&response_type=token&redirect_uri=nucleus:rest&prompt=none"
}

/// Extracts an EA OAuth `access_token` from `nucleus:rest#access_token=...`, query params, or JSON.
pub fn extract_access_token_from_url_or_json(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('{') {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            return val
                .get("access_token")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
        }
    }
    if let Ok(parsed) = reqwest::Url::parse(trimmed) {
        if let Some(frag) = parsed.fragment() {
            for (k, v) in url_form_pairs(frag) {
                if k == "access_token" && !v.trim().is_empty() {
                    return Some(v.trim().to_owned());
                }
            }
        }
        for (k, v) in parsed.query_pairs() {
            if k == "access_token" && !v.trim().is_empty() {
                return Some(v.trim().to_owned());
            }
        }
    }
    None
}

fn url_form_pairs(raw: &str) -> Vec<(String, String)> {
    reqwest::Url::parse(&format!("https://localhost/?{raw}"))
        .map(|u| {
            u.query_pairs()
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect()
        })
        .unwrap_or_default()
}

/// Parses EA App 3.0 `service-aggregation-layer.juno.ea.com/graphql` response JSON.
/// Returns `(display_name, deduplicated_games, raw_item_count)`.
fn parse_ea_juno_graphql_page_json(raw_json: &str) -> Result<(Option<String>, Vec<OwnedCloudGame>, usize)> {
    let val: serde_json::Value = serde_json::from_str(raw_json)?;
    if val
        .get("errors")
        .and_then(|v| v.as_array())
        .is_some_and(|errors| !errors.is_empty())
    {
        return Err(ColdShelfError::AccountError(
            "EA Juno GraphQL returned errors".to_owned(),
        ));
    }
    let me = val.get("data").and_then(|d| d.get("me"));
    let display_name = me
        .and_then(|m| {
            m.get("player")
                .and_then(|p| p.get("displayName"))
                .or_else(|| m.get("displayName"))
                .or_else(|| m.get("persona").and_then(|p| p.get("displayName")))
        })
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let items = me
        .and_then(|m| m.get("ownedGameProducts"))
        .and_then(|o| o.get("items"))
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            ColdShelfError::AccountError("EA Juno GraphQL response is missing owned games".to_owned())
        })?;
    let raw_count = items.len();

    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    for item in items {
        let product = item
            .get("product")
            .filter(|value| value.is_object())
            .ok_or_else(|| {
                ColdShelfError::AccountError(
                    "EA Juno GraphQL returned an entitlement without product details".to_owned(),
                )
            })?;
        let game_type = product
            .get("baseItem")
            .or_else(|| item.get("baseItem"))
            .and_then(|b| b.get("gameType"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if game_type.eq_ignore_ascii_case("DLC")
            || game_type.eq_ignore_ascii_case("EXTRA_CONTENT")
            || game_type.eq_ignore_ascii_case("ADDON")
            || game_type.eq_ignore_ascii_case("EXPANSION")
            || game_type.eq_ignore_ascii_case("MICRO_CONTENT")
        {
            continue;
        }
        if product
            .get("trialDetails")
            .and_then(|details| details.get("trialType"))
            .and_then(|v| v.as_str())
            .is_some_and(|trial_type| !trial_type.trim().is_empty())
        {
            continue;
        }
        if let Some(methods) = product
            .get("gameProductUser")
            .and_then(|user| user.get("ownershipMethods"))
            .and_then(|v| v.as_array())
        {
            if !methods.is_empty()
                && methods.iter().all(|method| {
                    method.as_str().is_some_and(|name| name.eq_ignore_ascii_case("XGP_VAULT"))
                })
            {
                continue;
            }
        }
        let id = item
            .get("originOfferId")
            .or_else(|| product.get("id"))
            .or_else(|| item.get("id"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let Some(store_app_id) = id else {
            continue;
        };
        let title = product
            .get("name")
            .or_else(|| item.get("title"))
            .or_else(|| item.get("name"))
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
                store: StoreKind::Ea,
                store_app_id,
                title,
                platform: Platform::Windows,
            });
    }
    let mut out: Vec<OwnedCloudGame> = by_id.into_values().collect();
    out.sort_by_key(|g| g.title.to_lowercase());
    Ok((display_name, out, raw_count))
}

/// Parses EA App 3.0 `service-aggregation-layer.juno.ea.com/graphql` response JSON.
pub fn parse_ea_juno_graphql_json(raw_json: &str) -> Result<(Option<String>, Vec<OwnedCloudGame>)> {
    let (name, games, _) = parse_ea_juno_graphql_page_json(raw_json)?;
    Ok((name, games))
}

/// Parses Origin/EA legacy `consolidatedentitlements` JSON payload.
pub fn parse_ea_consolidated_entitlements_json(raw_json: &str) -> Result<Vec<OwnedCloudGame>> {
    let val: serde_json::Value = serde_json::from_str(raw_json)?;
    let arr = val
        .get("entitlements")
        .and_then(|v| v.as_array())
        .cloned()
        .ok_or_else(|| ColdShelfError::AccountError("EA response is missing entitlements".to_owned()))?;
    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    for ent in arr {
        let ent_type = ent
            .get("entitlementType")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if !ent_type.is_empty() && !ent_type.eq_ignore_ascii_case("DEFAULT") {
            continue;
        }
        let id = ent
            .get("offerId")
            .or_else(|| ent.get("entitlementId"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let Some(store_app_id) = id else {
            continue;
        };
        let title = ent
            .get("title")
            .or_else(|| ent.get("entitlementTag"))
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
                store: StoreKind::Ea,
                store_app_id,
                title,
                platform: Platform::Windows,
            });
    }
    let mut out: Vec<OwnedCloudGame> = by_id.into_values().collect();
    out.sort_by_key(|g| g.title.to_lowercase());
    Ok(out)
}

/// Fetches owned EA App titles via Juno GraphQL (`service-aggregation-layer.juno.ea.com/graphql`)
/// with fallback to `gateway.ea.com` + `api1.origin.com/ecommerce2/consolidatedentitlements`.
pub fn fetch_owned_games_with_progress(
    access_token: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<(Option<String>, Vec<OwnedCloudGame>)> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;

    const LIMIT: usize = 9999;
    const QUERY: &str = r#"query {
      me {
        player { displayName }
        ownedGameProducts(locale: "DEFAULT", storefronts: [EA], platforms: [PC],
          entitlementEnabled: true, productFound: true,
          ownershipMethod: [PURCHASE, REDEMPTION, ENTITLEMENT_GRANT, DIRECT_ENTITLEMENT],
          type: [DIGITAL_FULL_GAME, PACKAGED_FULL_GAME], paging: { limit: 9999 }) {
          items { originOfferId product { id name baseItem { gameType }
            trialDetails { trialType } gameProductUser { ownershipMethods } } }
        }
      }
    }"#;
    emit_progress(
        progress,
        StoreKind::Ea,
        "fetching_pages",
        0,
        None,
        Some(1),
        Some("Querying EA Juno GraphQL ownedGameProducts".to_owned()),
    );
    let juno_result = (|| -> Result<(Option<String>, Vec<OwnedCloudGame>)> {
        let resp = client
            .get("https://service-aggregation-layer.juno.ea.com/graphql")
            .query(&[("query", QUERY)])
            .header("x-client-id", "EAX-JUNO-CLIENT")
            .header("referer", "https://pc.ea.com/")
            .bearer_auth(access_token)
            .send()
            .map_err(|e| {
                ColdShelfError::Http(format!("EA Juno GraphQL failed: {}", e.without_url()))
            })?;
        if !resp.status().is_success() {
            return Err(ColdShelfError::AccountError(format!(
                "EA Juno GraphQL returned HTTP {}",
                resp.status()
            )));
        }
        let body = resp.text().map_err(|e| {
            ColdShelfError::Http(format!("EA Juno GraphQL response failed: {}", e.without_url()))
        })?;
        let (name, games, count) = parse_ea_juno_graphql_page_json(&body)?;
        if count >= LIMIT {
            return Err(ColdShelfError::AccountError(
                "EA Juno GraphQL result reached the request limit".to_owned(),
            ));
        }
        Ok((name, games))
    })();

    let juno_err = match juno_result {
        Ok((display_name, games)) => {
            emit_progress(
                progress,
                StoreKind::Ea,
                "merging_catalog",
                games.len(),
                Some(games.len()),
                None,
                None,
            );
            return Ok((display_name, games));
        }
        Err(err) => err.to_string(),
    };

    // Fallback: identity pid + consolidatedentitlements
    let pid_resp = client
        .get("https://gateway.ea.com/proxy/identity/pids/me")
        .bearer_auth(access_token)
        .send()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    if !pid_resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "EA identity request failed: HTTP {} ({juno_err})",
            pid_resp.status()
        )));
    }
    let pid_val: serde_json::Value = pid_resp
        .json()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    let pid = pid_val
        .get("pid")
        .and_then(|p| p.get("pidId"))
        .and_then(|v| {
            v.as_u64()
                .map(|n| n.to_string())
                .or_else(|| v.as_str().map(ToOwned::to_owned))
        })
        .ok_or_else(|| ColdShelfError::AccountError("Missing pidId from EA identity".to_owned()))?;
    let email_name = pid_val
        .get("pid")
        .and_then(|p| p.get("externalRefValue").or_else(|| p.get("email")))
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned);

    let ent_url = format!(
        "https://api1.origin.com/ecommerce2/consolidatedentitlements/{pid}?machine_hash=1"
    );
    let ent_resp = client
        .get(&ent_url)
        .bearer_auth(access_token)
        .header("Accept", "application/vnd.origin.v3+json; x-cache/force-write")
        .send()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    if !ent_resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "EA consolidatedentitlements returned HTTP {} ({juno_err})",
            ent_resp.status(),
        )));
    }
    let body = ent_resp.text().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    let games = parse_ea_consolidated_entitlements_json(&body)?;
    emit_progress(
        progress,
        StoreKind::Ea,
        "merging_catalog",
        games.len(),
        Some(games.len()),
        Some(1),
        None,
    );
    Ok((email_name, games))
}

/// Parses JSON entitlements captured from an authenticated EA webview session.
pub fn parse_ea_games_json(raw_json: &str) -> Result<Vec<OwnedCloudGame>> {
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<EaGameRow> = serde_json::from_str(trimmed)?;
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
            store: StoreKind::Ea,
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
pub struct ParsedEaSession {
    pub account_label: Option<String>,
    pub access_token: Option<String>,
    pub cloud_games: Vec<OwnedCloudGame>,
}

/// Validates and normalizes captured EA Webview session metadata and game list.
pub fn parse_ea_session_payload(
    account_label: Option<&str>,
    access_token: Option<&str>,
    games_json: Option<&str>,
) -> Result<ParsedEaSession> {
    let account_label = account_label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let access_token = access_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let cloud_games = match games_json {
        Some(raw) if !raw.trim().is_empty() => parse_ea_games_json(raw)?,
        _ => Vec::new(),
    };
    Ok(ParsedEaSession {
        account_label,
        access_token,
        cloud_games,
    })
}

/// Reconciles cloud-discovered EA titles with locally scanned EA installs.
pub fn reconcile_with_local(
    cloud_games: Vec<OwnedCloudGame>,
    custom_paths: &[PathBuf],
) -> Result<Vec<OwnedCloudGame>> {
    let local = EaAdapter.scan_games(custom_paths)?;
    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    for g in local.into_iter().map(|e| OwnedCloudGame {
        store: StoreKind::Ea,
        store_app_id: e.store_app_id,
        title: e.title,
        platform: e.platform,
    }) {
        by_id.insert(g.store_app_id.clone(), g);
    }
    for g in cloud_games {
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
    fn playtime_matches_owned_game_and_never_treats_missing_as_zero() {
        let library = serde_json::json!({"data":{"me":{"ownedGameProducts":{"items":[
            {"originOfferId":"offer","product":{"id":"product","gameSlug":"game"}}
        ]}}}});
        assert_eq!(ea_owned_game(&library, "product").unwrap()["product"]["gameSlug"], "game");
        assert!(ea_owned_game(&library, "other").is_err());
        let mut duplicate = library.clone();
        duplicate["data"]["me"]["ownedGameProducts"]["items"].as_array_mut().unwrap().push(library["data"]["me"]["ownedGameProducts"]["items"][0].clone());
        assert!(ea_owned_game(&duplicate, "offer").is_err());
        let response = serde_json::json!({"data":{"me":{"recentGames":{"items":[
            {"gameSlug":"game","totalPlayTimeSeconds":"3660","lastSessionEndDate":"2023-11-14T22:13:20Z"}
        ]}}}});
        let item = ea_recent_game(&response, "game").unwrap().unwrap();
        assert_eq!(ea_playtime(item).unwrap(), 61);
        assert_eq!(ea_last_played(item).unwrap(), Some(1700000000));
        assert!(ea_recent_game(&response, "wrong").is_err());
        assert!(ea_playtime(&serde_json::json!({})).is_err());
        assert_eq!(ea_playtime(&serde_json::json!({"totalPlayTimeSeconds":0})).unwrap(), 0);
        assert!(ea_last_played(&serde_json::json!({"lastSessionEndDate":"bad"})).is_err());
        let empty = serde_json::json!({"data":{"me":{"recentGames":{"items":[]}}}});
        assert!(ea_recent_game(&empty, "game").unwrap().is_none());
    }

    #[test]
    fn achievements_require_explicit_status_and_unique_set_identity() {
        let value = serde_json::json!({"data":{"achievements":[{"id":"set","achievements":[
            {"id":"1","name":"First","awardCount":1,"date":"2023-11-14T22:13:20Z"},
            {"id":"2","awardCount":0}
        ]}]}});
        let items = ea_achievements(&value).unwrap();
        assert_eq!(items[0].id, "set:1");
        assert_eq!(items[0].unlocked_at, Some(1700000000));
        assert!(!items[1].unlocked);
        assert!(ea_achievements(&serde_json::json!({"data":{"achievements":[{"id":"set","achievements":[{"id":"1"}]}]}})).is_err());
    }

    #[test]
    fn missing_entitlements_is_not_an_empty_library() {
        assert!(parse_ea_consolidated_entitlements_json("{}").is_err());
        assert!(parse_ea_consolidated_entitlements_json(r#"{"entitlements":[]}"#).unwrap().is_empty());
    }

    #[test]
    fn parses_ea_session_payload_cleanly() {
        let raw = r#"[{"id":"10112233","name":"Mass Effect Legendary"},{"contentId":"109988","title":"Dead Space"}]"#;
        let parsed = parse_ea_session_payload(Some("Commander"), Some("ea_tok_1"), Some(raw)).unwrap();
        assert_eq!(parsed.account_label.as_deref(), Some("Commander"));
        assert_eq!(parsed.access_token.as_deref(), Some("ea_tok_1"));
        assert_eq!(parsed.cloud_games.len(), 2);
        assert_eq!(parsed.cloud_games[0].store, StoreKind::Ea);
        assert_eq!(parsed.cloud_games[0].title, "Dead Space");
    }

    #[test]
    fn parses_ea_juno_graphql_and_consolidated_entitlements_and_token() {
        assert_eq!(
            extract_access_token_from_url_or_json(
                "nucleus:rest#access_token=ea_tok_999&token_type=Bearer"
            )
            .as_deref(),
            Some("ea_tok_999")
        );
        assert_eq!(
            extract_access_token_from_url_or_json(r#"{"access_token":"ea_json_tok"}"#).as_deref(),
            Some("ea_json_tok")
        );

        let juno_json = r#"{
            "data": {
                "me": {
                    "player": { "displayName": "ShepardN7" },
                    "ownedGameProducts": {
                        "items": [
                            {"originOfferId":"OFB-EAST:101","product":{"id":"prod-1","name":"Mass Effect Trilogy","baseItem":{"gameType":"BASE_GAME"}}},
                            {"originOfferId":"OFB-EAST:102","product":{"id":"prod-2","name":"Soundtrack DLC","baseItem":{"gameType":"DLC"}}}
                        ]
                    }
                }
            }
        }"#;
        let (name, games) = parse_ea_juno_graphql_json(juno_json).unwrap();
        assert_eq!(name.as_deref(), Some("ShepardN7"));
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "Mass Effect Trilogy");

        assert_eq!(
            login_url(),
            "https://accounts.ea.com/connect/auth?client_id=EADOTCOM-WEB-SERVER&response_type=code&redirect_uri=https%3A%2F%2Fwww.ea.com%2Flogin_check&locale=en_US"
        );
        assert!(silent_token_url().contains("client_id=ORIGIN_JS_SDK"));
        assert!(silent_token_url().contains("prompt=none"));

        let ent_json = r#"{"entitlements":[
            {"offerId":"OFB-202","entitlementType":"DEFAULT","title":"Titanfall 2"},
            {"offerId":"OFB-202","entitlementType":"DEFAULT","title":"Zzz Duplicate Offer"}
        ]}"#;
        let ent_games = parse_ea_consolidated_entitlements_json(ent_json).unwrap();
        assert_eq!(ent_games.len(), 1);
        assert_eq!(ent_games[0].title, "Titanfall 2");
    }

    #[test]
    fn juno_rejects_graphql_errors_and_missing_data_but_accepts_empty_library() {
        assert!(parse_ea_juno_graphql_json(
            r#"{"data":{"me":{"ownedGameProducts":{"items":[]}}},"errors":[{"message":"failure"}]}"#
        )
        .is_err());
        assert!(parse_ea_juno_graphql_json(r#"{"data":null}"#).is_err());
        assert!(parse_ea_juno_graphql_json(r#"{"data":{"me":{"ownedGameProducts":{}}}}"#).is_err());
        assert!(parse_ea_juno_graphql_json(
            r#"{"data":{"me":{"ownedGameProducts":{"items":[{"originOfferId":"addon","product":null}]}}}}"#
        )
        .is_err());
        let (_, games) =
            parse_ea_juno_graphql_json(r#"{"data":{"me":{"ownedGameProducts":{"items":[]}}}}"#)
                .unwrap();
        assert!(games.is_empty());
    }

    #[test]
    fn juno_excludes_addons_trials_and_subscription_only_products() {
        let response = r#"{"data":{"me":{"ownedGameProducts":{"items":[
            {"originOfferId":"owned","product":{"name":"Owned","baseItem":{"gameType":"BASE_GAME"},"gameProductUser":{"ownershipMethods":["PURCHASE"]}}},
            {"originOfferId":"mixed","product":{"name":"Mixed","baseItem":{"gameType":"BASE_GAME"},"gameProductUser":{"ownershipMethods":["XGP_VAULT","PURCHASE"]}}},
            {"originOfferId":"subscription","product":{"name":"Subscription","baseItem":{"gameType":"BASE_GAME"},"gameProductUser":{"ownershipMethods":["XGP_VAULT"]}}},
            {"originOfferId":"trial","product":{"name":"Trial","baseItem":{"gameType":"BASE_GAME"},"trialDetails":{"trialType":"TIMED"}}},
            {"originOfferId":"expansion","product":{"name":"Expansion","baseItem":{"gameType":"EXPANSION"}}},
            {"originOfferId":"micro","product":{"name":"Microcontent","baseItem":{"gameType":"MICRO_CONTENT"}}},
            {"originOfferId":"direct","product":{"name":"Direct","baseItem":{"gameType":"BASE_GAME"},"gameProductUser":{"ownershipMethods":["DIRECT_ENTITLEMENT"]}}},
            {"originOfferId":"unknown","product":{"name":"Unknown"}}
        ]}}}}"#;
        let (_, games, count) = parse_ea_juno_graphql_page_json(response).unwrap();
        let ids: Vec<_> = games.iter().map(|game| game.store_app_id.as_str()).collect();
        assert_eq!(count, 8);
        assert_eq!(ids, ["direct", "mixed", "owned", "unknown"]);
    }
}
