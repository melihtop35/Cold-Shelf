//! Clean-room EA App 3.0 OAuth (`ORIGIN_JS_SDK`) + Juno GraphQL / Consolidated Entitlements client.

use crate::accounts::{emit_progress, SyncProgressFn};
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
        .cloned()
        .unwrap_or_default();
    let raw_count = items.len();

    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    for item in items {
        let game_type = item
            .get("baseItem")
            .and_then(|b| b.get("gameType"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if game_type.eq_ignore_ascii_case("DLC")
            || game_type.eq_ignore_ascii_case("EXTRA_CONTENT")
            || game_type.eq_ignore_ascii_case("ADDON")
        {
            continue;
        }
        let product = item.get("product").unwrap_or(&item);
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
        .unwrap_or_default();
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
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    let mut display_name: Option<String> = None;
    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    let mut juno_ok = false;
    let mut juno_err: Option<String> = None;
    const PAGE_LIMIT: usize = 200;

    for page_idx in 0..10usize {
        let offset = page_idx * PAGE_LIMIT;
        emit_progress(
            progress,
            StoreKind::Ea,
            "fetching_pages",
            by_id.len(),
            None,
            Some((page_idx + 1) as u32),
            Some("Querying EA Juno GraphQL ownedGameProducts".to_owned()),
        );

        let gql = serde_json::json!({
            "query": format!(
                "query getOwnedGames {{ me {{ player {{ displayName }} ownedGameProducts(paging: {{ limit: {PAGE_LIMIT}, offset: {offset} }}) {{ items {{ originOfferId baseItem {{ gameType }} product {{ id name }} }} }} }} }}"
            )
        });
        match client
            .post("https://service-aggregation-layer.juno.ea.com/graphql")
            .bearer_auth(access_token)
            .json(&gql)
            .send()
        {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(body) = resp.text() {
                    if let Ok((name, page_games, raw_count)) = parse_ea_juno_graphql_page_json(&body)
                    {
                        if display_name.is_none() {
                            display_name = name;
                        }
                        let before = by_id.len();
                        for g in page_games {
                            by_id.entry(g.store_app_id.clone()).or_insert(g);
                        }
                        juno_ok = true;
                        let added = by_id.len() - before;
                        if raw_count < PAGE_LIMIT || (page_idx > 0 && added == 0) {
                            break;
                        }
                        continue;
                    }
                }
                juno_err = Some("EA Juno GraphQL returned unparseable body".to_owned());
                break;
            }
            Ok(resp) => {
                juno_err = Some(format!("EA Juno GraphQL returned HTTP {}", resp.status()));
                break;
            }
            Err(err) => {
                juno_err = Some(format!("EA Juno GraphQL failed: {err}"));
                break;
            }
        }
    }

    if juno_ok && (!by_id.is_empty() || display_name.is_some()) {
        let mut games: Vec<OwnedCloudGame> = by_id.into_values().collect();
        games.sort_by_key(|g| g.title.to_lowercase());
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

    // Fallback: identity pid + consolidatedentitlements
    let pid_resp = client
        .get("https://gateway.ea.com/proxy/identity/pids/me")
        .bearer_auth(access_token)
        .send()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;
    if !pid_resp.status().is_success() {
        let juno_ctx = juno_err
            .map(|e| format!(" ({e})"))
            .unwrap_or_default();
        return Err(ColdShelfError::AccountError(format!(
            "EA identity request failed: HTTP {}{juno_ctx}",
            pid_resp.status()
        )));
    }
    let pid_val: serde_json::Value = pid_resp
        .json()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;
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
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;
    if !ent_resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "EA consolidatedentitlements returned HTTP {}",
            ent_resp.status()
        )));
    }
    let body = ent_resp.text().map_err(|e| ColdShelfError::Http(e.to_string()))?;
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
) -> Vec<OwnedCloudGame> {
    let local = EaAdapter.scan_games(custom_paths).unwrap_or_default();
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
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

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
                            {"originOfferId":"OFB-EAST:101","baseItem":{"gameType":"BASE_GAME"},"product":{"id":"prod-1","name":"Mass Effect Trilogy"}},
                            {"originOfferId":"OFB-EAST:102","baseItem":{"gameType":"DLC"},"product":{"id":"prod-2","name":"Soundtrack DLC"}}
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
}
