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
const UBI_LIBRARY_APP_ID: &str = "f68a4bb5-608a-4ff2-8123-be8ef797e0a6";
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
            .map_err(|e| ColdShelfError::Http(e.to_string()))?;
        if !response.status().is_success() {
            return Err(ColdShelfError::AccountError(format!(
                "Ubisoft library request returned HTTP {}",
                response.status()
            )));
        }
        let body: serde_json::Value = response
            .json()
            .map_err(|e| ColdShelfError::Http(e.to_string()))?;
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
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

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
