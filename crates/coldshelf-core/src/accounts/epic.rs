//! Clean-room Epic Games OAuth2 authorization code exchange & paginated library-service client.

use crate::accounts::{emit_progress, SyncProgressFn};
use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};

const EPIC_AUTH_HEADER: &str =
    "MzRhMDJjZjhmNDQxNGUyOWIxNTkyMTg3NmRhMzZmOWE6ZGFhZmJjY2M3Mzc3NDUwMzlkZmZlNTNkOTRmYzc2Y2Y=";

#[derive(Debug, Deserialize)]
pub struct EpicTokenResponse {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub account_id: Option<String>,
    #[serde(alias = "displayName")]
    pub display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpicAssetRow {
    app_name: Option<String>,
    catalog_item_id: Option<String>,
    namespace: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpicLibraryItemsResponse {
    #[serde(default)]
    records: Vec<EpicLibraryRecord>,
    #[serde(default)]
    response_metadata: Option<EpicResponseMetadata>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpicResponseMetadata {
    next_cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpicLibraryRecord {
    namespace: Option<String>,
    catalog_item_id: Option<String>,
    app_name: Option<String>,
    sandbox_name: Option<String>,
    record_type: Option<String>,
    #[serde(default)]
    metadata: Option<EpicRecordMeta>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpicRecordMeta {
    title: Option<String>,
    display_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct EpicLibraryPage {
    pub games: Vec<OwnedCloudGame>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpicRedirectCodeBody {
    authorization_code: Option<String>,
}

/// Returns the Epic Games login redirect URL for obtaining an authorization code.
pub fn authorization_url() -> &'static str {
    "https://www.epicgames.com/id/login?redirectUrl=https%3A%2F%2Fwww.epicgames.com%2Fid%2Fapi%2Fredirect%3FclientId%3D34a02cf8f4414e29b15921876da36f9a%26responseType%3Dcode"
}

/// Extracts `authorizationCode` cleanly from Epic's `/id/api/redirect` JSON response
/// (or accepts a trimmed raw authorization code fallback).
pub fn extract_authorization_code_from_json(body: &str) -> Option<String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('{') {
        if let Ok(parsed) = serde_json::from_str::<EpicRedirectCodeBody>(trimmed) {
            return parsed
                .authorization_code
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
        }
    }
    if trimmed.chars().all(|c| !c.is_whitespace()) {
        return Some(trimmed.to_owned());
    }
    None
}

/// Exchanges an Epic authorization code for OAuth2 tokens.
pub fn exchange_code(authorization_code: &str) -> Result<EpicTokenResponse> {
    let clean_code = extract_authorization_code_from_json(authorization_code)
        .unwrap_or_else(|| authorization_code.trim().to_owned());

    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    let resp = client
        .post("https://account-public-service-prod03.ol.epicgames.com/account/api/oauth/token")
        .header("Authorization", format!("Basic {EPIC_AUTH_HEADER}"))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", clean_code.as_str()),
        ])
        .send()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "Epic token exchange failed: HTTP {}",
            resp.status()
        )));
    }
    resp.json::<EpicTokenResponse>()
        .map_err(|e| ColdShelfError::Http(e.to_string()))
}

pub fn refresh_access_token(refresh_token: &str) -> Result<EpicTokenResponse> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    let resp = client
        .post("https://account-public-service-prod03.ol.epicgames.com/account/api/oauth/token")
        .header("Authorization", format!("Basic {EPIC_AUTH_HEADER}"))
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
        ])
        .send()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "Epic token refresh failed: HTTP {}",
            resp.status()
        )));
    }
    resp.json::<EpicTokenResponse>()
        .map_err(|e| ColdShelfError::Http(e.to_string()))
}

fn looks_like_hex_uuid(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.len() >= 24 && trimmed.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// Fetches Epic Games user `displayName` from the Account Public Service when omitted in token payload.
pub fn fetch_account_display_name(access_token: &str, account_id: &str) -> Option<String> {
    let id = account_id.trim();
    if id.is_empty() {
        return None;
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .ok()?;
    let url = format!(
        "https://account-public-service-prod03.ol.epicgames.com/account/api/public/account/{id}"
    );
    let resp = client.get(&url).bearer_auth(access_token).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: serde_json::Value = resp.json().ok()?;
    val.get("displayName")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

/// Parses one page from Epic's `library-service.live.use1a.on.epicgames.com/library/api/public/items`.
pub fn parse_library_items_page_json(body: &str) -> Result<EpicLibraryPage> {
    let parsed: EpicLibraryItemsResponse = serde_json::from_str(body)?;
    let next_cursor = parsed
        .response_metadata
        .and_then(|m| m.next_cursor)
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    let mut games = Vec::new();
    for rec in parsed.records {
        let ns = rec.namespace.as_deref().unwrap_or("").trim();
        let sandbox = rec.sandbox_name.as_deref().unwrap_or("").trim();
        if ns.eq_ignore_ascii_case("ue") || sandbox.eq_ignore_ascii_case("ue") {
            continue;
        }
        if let Some(rt) = rec.record_type.as_deref() {
            let rt_up = rt.trim().to_ascii_uppercase();
            if matches!(rt_up.as_str(), "ADD_ON" | "DLC" | "DIGITAL_EXTRA" | "CONSUMABLE") {
                continue;
            }
        }
        let app_id = rec
            .app_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                rec.catalog_item_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .map(ToOwned::to_owned);
        let Some(store_app_id) = app_id else {
            continue;
        };

        let meta_title = rec.metadata.as_ref().and_then(|m| {
            m.title
                .as_deref()
                .or(m.display_name.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
        });
        let title = meta_title
            .or_else(|| {
                let sb = sandbox.trim();
                if !sb.is_empty() && !looks_like_hex_uuid(sb) {
                    Some(sb.to_owned())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| store_app_id.clone());

        games.push(OwnedCloudGame {
            store: StoreKind::Epic,
            store_app_id,
            title,
            platform: Platform::current(),
        });
    }

    Ok(EpicLibraryPage { games, next_cursor })
}

/// Parses Epic launcher assets JSON array into `OwnedCloudGame` entries (filtering Unreal Engine `ue` assets).
pub fn parse_assets_json(body: &str) -> Result<Vec<OwnedCloudGame>> {
    let rows: Vec<EpicAssetRow> = serde_json::from_str(body)?;
    let mut games: Vec<OwnedCloudGame> = rows
        .into_iter()
        .filter(|row| {
            !row.namespace
                .as_deref()
                .is_some_and(|n| n.trim().eq_ignore_ascii_case("ue"))
        })
        .filter_map(|row| {
            let app_id = row.app_name.or(row.catalog_item_id)?;
            let title = row
                .display_name
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| app_id.clone());
            Some(OwnedCloudGame {
                store: StoreKind::Epic,
                store_app_id: app_id,
                title,
                platform: Platform::current(),
            })
        })
        .collect();
    games.sort_by_key(|g| g.title.to_lowercase());
    games.dedup_by(|a, b| a.store_app_id == b.store_app_id);
    Ok(games)
}

/// Fetches ALL owned Epic Games items using full `nextCursor` pagination + launcher assets merge.
pub fn fetch_owned_games(access_token: &str) -> Result<Vec<OwnedCloudGame>> {
    fetch_owned_games_with_progress(access_token, None)
}

/// Fetches ALL owned Epic Games items with real-time per-page `AccountSyncProgress` callbacks.
pub fn fetch_owned_games_with_progress(
    access_token: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    let mut cursor: Option<String> = None;
    let mut seen_cursors: HashSet<String> = HashSet::new();
    let mut library_ok = false;

    for page_idx in 1..=100u32 {
        let mut req = client
            .get("https://library-service.live.use1a.on.epicgames.com/library/api/public/items")
            .query(&[("includeMetadata", "true")])
            .bearer_auth(access_token);
        if let Some(ref c) = cursor {
            req = req.query(&[("cursor", c.as_str())]);
        }

        let resp = match req.send() {
            Ok(r) => r,
            Err(err) => {
                if page_idx == 1 {
                    return Err(ColdShelfError::Http(err.to_string()));
                }
                break;
            }
        };

        if !resp.status().is_success() {
            if page_idx == 1 {
                // Fall back to launcher assets endpoint if library-service returns non-2xx
                break;
            }
            return Err(ColdShelfError::AccountError(format!(
                "Epic library-service page {page_idx} failed: HTTP {}",
                resp.status()
            )));
        }

        library_ok = true;
        let body = resp.text().map_err(|e| ColdShelfError::Http(e.to_string()))?;
        let page = parse_library_items_page_json(&body)?;
        for g in page.games {
            by_id
                .entry(g.store_app_id.clone())
                .and_modify(|existing| {
                    if existing.title == existing.store_app_id && g.title != g.store_app_id {
                        existing.title = g.title.clone();
                    }
                })
                .or_insert(g);
        }

        emit_progress(
            progress,
            StoreKind::Epic,
            "fetching_pages",
            by_id.len(),
            None,
            Some(page_idx),
            Some(format!("Fetched page {page_idx} ({} titles)", by_id.len())),
        );

        match page.next_cursor {
            Some(next) if seen_cursors.insert(next.clone()) => cursor = Some(next),
            _ => break,
        }
    }

    // Merge launcher assets endpoint for any missing titles / Windows appName mappings.
    if let Ok(assets_resp) = client
        .get("https://launcher-public-service-prod06.ol.epicgames.com/launcher/api/public/assets/Windows")
        .bearer_auth(access_token)
        .send()
    {
        if assets_resp.status().is_success() {
            if let Ok(body) = assets_resp.text() {
                if let Ok(assets) = parse_assets_json(&body) {
                    for g in assets {
                        by_id.entry(g.store_app_id.clone()).or_insert(g);
                    }
                }
            }
        } else if !library_ok {
            return Err(ColdShelfError::AccountError(format!(
                "Epic library request failed: HTTP {}",
                assets_resp.status()
            )));
        }
    } else if !library_ok {
        return Err(ColdShelfError::AccountError(
            "Epic library request failed on both library-service and launcher assets".to_owned(),
        ));
    }

    let mut games: Vec<OwnedCloudGame> = by_id.into_values().collect();
    games.sort_by_key(|g| g.title.to_lowercase());
    emit_progress(
        progress,
        StoreKind::Epic,
        "merging_catalog",
        games.len(),
        Some(games.len()),
        None,
        None,
    );
    Ok(games)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_epic_assets_payload() {
        let json = r#"[
            {"appName":"Salt","catalogItemId":"cat-1","namespace":"ns-celeste"},
            {"appName":"Cuckoo","catalogItemId":"cat-2","namespace":"ns-twd"}
        ]"#;
        let list = parse_assets_json(json).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].store_app_id, "Cuckoo");
    }

    #[test]
    fn extracts_authorization_code_from_redirect_json_or_raw() {
        let json = r#"{"redirectUrl":"https://localhost/redirect","authorizationCode":"epic_code_987","sid":null}"#;
        assert_eq!(
            extract_authorization_code_from_json(json).as_deref(),
            Some("epic_code_987")
        );
        assert_eq!(
            extract_authorization_code_from_json("  raw_code_555  ").as_deref(),
            Some("raw_code_555")
        );
        assert!(extract_authorization_code_from_json("{}").is_none());
    }

    #[test]
    fn parses_3_page_next_cursor_library_items_filters_ue_and_extracts_display_name() {
        let token_json = r#"{
            "access_token": "tok_123",
            "refresh_token": "ref_123",
            "account_id": "33a977aa11bb",
            "displayName": "ArchivistVault"
        }"#;
        let tok: EpicTokenResponse = serde_json::from_str(token_json).unwrap();
        assert_eq!(tok.display_name.as_deref(), Some("ArchivistVault"));

        let page1 = r#"{
            "records": [
                {"namespace":"ns-1","catalogItemId":"cid-1","appName":"AppOne","sandboxName":"Alpha Quest","recordType":"APPLICATION","metadata":{"title":"Alpha Quest"}},
                {"namespace":"ue","catalogItemId":"ue-asset","appName":"UEPlugin","sandboxName":"ue"}
            ],
            "responseMetadata": {"nextCursor": "cursor_2"}
        }"#;
        let page2 = r#"{
            "records": [
                {"namespace":"ns-2","catalogItemId":"cid-2","appName":"AppTwo","sandboxName":"Beta Drift","recordType":"APPLICATION"},
                {"namespace":"ns-2","catalogItemId":"cid-2-dlc","appName":"AppTwoDlc","sandboxName":"Beta Drift DLC","recordType":"ADD_ON"}
            ],
            "responseMetadata": {"nextCursor": "cursor_3"}
        }"#;
        let page3 = r#"{
            "records": [
                {"namespace":"ns-3","catalogItemId":"cid-3","appName":"AppThree","sandboxName":"33a97700112233445566778899aabbcc","metadata":{"displayName":"Gamma Station"}}
            ],
            "responseMetadata": {}
        }"#;

        let p1 = parse_library_items_page_json(page1).unwrap();
        let p2 = parse_library_items_page_json(page2).unwrap();
        let p3 = parse_library_items_page_json(page3).unwrap();

        assert_eq!(p1.next_cursor.as_deref(), Some("cursor_2"));
        assert_eq!(p2.next_cursor.as_deref(), Some("cursor_3"));
        assert!(p3.next_cursor.is_none());

        let mut merged = Vec::new();
        merged.extend(p1.games);
        merged.extend(p2.games);
        merged.extend(p3.games);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].title, "Alpha Quest");
        assert_eq!(merged[1].title, "Beta Drift");
        assert_eq!(merged[2].title, "Gamma Station");
    }
}
