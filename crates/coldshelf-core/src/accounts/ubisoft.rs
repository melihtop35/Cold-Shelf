//! Clean-room Ubisoft Connect Webview session + `public-ubiservices.ubi.com` client.

use crate::accounts::{emit_progress, SyncProgressFn};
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
const UBI_LEGACY_CLUB_APP_ID: &str = "314d4fef-e568-454a-ae06-43e3bece12a6";
pub const UBI_PLATFORM_TYPE: &str = "uplay";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UbisoftGameRow {
    #[serde(alias = "spaceId", alias = "productId", alias = "uplayId", alias = "applicationId")]
    id: Option<String>,
    #[serde(alias = "title", alias = "displayName")]
    name: Option<String>,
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

fn query_ubisoft_endpoint(
    client: &reqwest::blocking::Client,
    endpoint: &str,
    clean_ticket: &str,
    app_id: &str,
    session_id: Option<&str>,
) -> std::result::Result<Vec<OwnedCloudGame>, (u16, String)> {
    let mut req = client
        .get(endpoint)
        .header("Authorization", format!("Ubi_v1 t={clean_ticket}"))
        .header("Ubi-AppId", app_id)
        .header("Ubi-RequestedPlatformType", UBI_PLATFORM_TYPE);
    if let Some(sid) = session_id.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.header("Ubi-SessionId", sid);
    }
    let resp = req.send().map_err(|e| (0, e.to_string()))?;
    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        let detail = resp.text().unwrap_or_default();
        let snippet: String = detail.chars().take(120).collect();
        return Err((code, format!("HTTP {code}: {snippet}")));
    }
    let body = resp.text().map_err(|e| (0, e.to_string()))?;
    parse_ubisoft_applications_json(&body).map_err(|e| (0, e.to_string()))
}

/// Fetches owned Ubisoft Connect applications using `Ubi_v1` ticket + required headers.
pub fn fetch_owned_games_with_progress(
    ticket: &str,
    session_id: Option<&str>,
    user_id: Option<&str>,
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
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    emit_progress(
        progress,
        StoreKind::Ubisoft,
        "fetching_pages",
        0,
        None,
        Some(1),
        Some("Querying Ubisoft Services owned applications".to_owned()),
    );

    let clean_uid = user_id.map(str::trim).filter(|s| !s.is_empty());
    let mut candidates: Vec<(String, &str)> = Vec::new();
    if let Some(uid) = clean_uid {
        candidates.push((
            format!("https://public-ubiservices.ubi.com/v2/profiles/{uid}/applications"),
            UBI_APP_ID,
        ));
        candidates.push((
            format!("https://public-ubiservices.ubi.com/v2/profiles/{uid}/applications"),
            UBI_LEGACY_CLUB_APP_ID,
        ));
    }
    candidates.push((
        "https://public-ubiservices.ubi.com/v1/profiles/me/applications".to_owned(),
        UBI_APP_ID,
    ));
    candidates.push((
        "https://public-ubiservices.ubi.com/v1/profiles/me/applications".to_owned(),
        UBI_LEGACY_CLUB_APP_ID,
    ));

    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    let mut any_ok = false;
    let mut last_err: Option<(String, String)> = None;

    for (endpoint, app_id) in &candidates {
        match query_ubisoft_endpoint(&client, endpoint, clean_ticket, app_id, session_id) {
            Ok(games) => {
                any_ok = true;
                for g in games {
                    by_id.entry(g.store_app_id.clone()).or_insert(g);
                }
                if !by_id.is_empty() {
                    break;
                }
            }
            Err((code, msg)) => {
                last_err = Some((endpoint.clone(), msg));
                if code != 401 && code != 403 && code != 404 && code != 0 {
                    break;
                }
            }
        }
    }

    if by_id.is_empty() {
        let owned_endpoint = match clean_uid {
            Some(uid) => format!("https://public-ubiservices.ubi.com/v1/profiles/{uid}/ownedgames"),
            None => "https://public-ubiservices.ubi.com/v1/profiles/me/ownedgames".to_owned(),
        };
        if let Ok(owned) =
            query_ubisoft_endpoint(&client, &owned_endpoint, clean_ticket, UBI_APP_ID, session_id)
        {
            any_ok = true;
            for g in owned {
                by_id.entry(g.store_app_id.clone()).or_insert(g);
            }
        }
    }

    if !any_ok {
        let (ep, msg) = last_err.unwrap_or_else(|| ("ubiservices".to_owned(), "Unknown error".to_owned()));
        return Err(ColdShelfError::AccountError(format!(
            "Ubisoft Services ({ep}) returned {msg}"
        )));
    }

    let mut games: Vec<OwnedCloudGame> = by_id.into_values().collect();
    games.sort_by_key(|g| g.title.to_lowercase());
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
) -> Vec<OwnedCloudGame> {
    let local = UbisoftAdapter.scan_games(custom_paths).unwrap_or_default();
    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    for g in local.into_iter().map(|e| OwnedCloudGame {
        store: StoreKind::Ubisoft,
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
