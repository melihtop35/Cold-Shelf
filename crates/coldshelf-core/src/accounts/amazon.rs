//! Clean-room Amazon Games Device Registration + PKCE S256 OAuth flow +
//! paginated `gaming.amazon.com/api/distribution/entitlements` client + local SQLite fallback.

use crate::accounts::{emit_progress, SyncProgressFn};
use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use crate::stores::amazon::AmazonAdapter;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;

pub const AMAZON_DEVICE_TYPE: &str = "A2UMVHOX7UP4V7";
pub const AMAZON_APP_NAME: &str = "AGSLauncher for Windows";
pub const AMAZON_APP_VERSION: &str = "1.0.0";
const AMAZON_RETURN_TO: &str = "https://www.amazon.com/ap/maplanding";
const AMAZON_ENTITLEMENTS_URL: &str = "https://gaming.amazon.com/api/distribution/entitlements";
const AMAZON_ENTITLEMENTS_KEY_ID: &str = "d5dc8b8b-86c8-4fc4-ae93-18c0def5314d";

/// PKCE + Device Registration parameters for opening the official Amazon login page.
#[derive(Debug, Clone)]
pub struct AmazonPkceChallenge {
    pub verifier: String,
    pub challenge: String,
    pub device_serial: String,
    pub client_id_hex: String,
    pub auth_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AmazonRedirectOutcome {
    Code(String),
    Error(String),
    NotFinal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmazonDeviceTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub customer_name: Option<String>,
    pub device_serial: String,
}

#[derive(Debug, Clone)]
pub struct AmazonEntitlementsPage {
    pub games: Vec<OwnedCloudGame>,
    pub next_token: Option<String>,
}

fn base64url_nopad(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0b11) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0b1111) << 2) | (b2 >> 6)) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0b0011_1111) as usize] as char);
        }
    }
    out
}

fn hex_encode_lower(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Generates PKCE S256 verifier/challenge + Device Registration client_id and official Amazon signin URL.
pub fn build_pkce_challenge() -> AmazonPkceChallenge {
    let verifier_raw = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let mut hasher = Sha256::new();
    hasher.update(verifier_raw.as_bytes());
    let challenge = base64url_nopad(&hasher.finalize());

    let device_serial = Uuid::new_v4().simple().to_string().to_ascii_uppercase();
    let client_id_src = format!("{device_serial}#{AMAZON_DEVICE_TYPE}");
    let client_id_hex = hex_encode_lower(client_id_src.as_bytes());
    let oa2_client_id = format!("device:{client_id_hex}");

    let auth_url = reqwest::Url::parse_with_params(
        "https://www.amazon.com/ap/signin",
        &[
            ("openid.ns", "http://specs.openid.net/auth/2.0"),
            ("openid.claimed_id", "http://specs.openid.net/auth/2.0/identifier_select"),
            ("openid.identity", "http://specs.openid.net/auth/2.0/identifier_select"),
            ("openid.mode", "checkid_setup"),
            ("openid.ns.oa2", "http://www.amazon.com/ap/ext/oauth/2"),
            ("openid.ns.pape", "http://specs.openid.net/extensions/pape/1.0"),
            ("openid.oa2.scope", "device_auth_access"),
            ("openid.oa2.response_type", "code"),
            ("openid.oa2.code_challenge_method", "S256"),
            ("openid.oa2.code_challenge", challenge.as_str()),
            ("openid.oa2.client_id", oa2_client_id.as_str()),
            ("openid.assoc_handle", "amzn_sonic_games_launcher"),
            ("openid.return_to", AMAZON_RETURN_TO),
            ("pageId", "amzn_sonic_games_launcher"),
            ("accountStatusPolicy", "P1"),
            ("openid.pape.max_auth_age", "0"),
            ("disableLoginPrepopulate", "1"),
            ("forceMobileLayout", "0"),
            ("language", "en_US"),
        ],
    )
    .map(|u| u.to_string())
    .unwrap_or_else(|_| "https://www.amazon.com/ap/signin".to_owned());

    AmazonPkceChallenge {
        verifier: verifier_raw,
        challenge,
        device_serial,
        client_id_hex,
        auth_url,
    }
}

/// Inspects an auth webview navigation URL for Amazon OAuth redirect completion or error.
pub fn extract_amazon_auth_result(url: &str) -> AmazonRedirectOutcome {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return AmazonRedirectOutcome::NotFinal;
    };
    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    let domains = [
        "amazon.com", "amazon.com.tr", "amazon.co.uk", "amazon.de", "amazon.fr",
        "amazon.it", "amazon.es", "amazon.co.jp", "amazon.ca", "amazon.com.au",
        "amazon.com.br", "amazon.in", "amazon.nl", "amazon.se", "amazon.pl",
        "amazon.sg", "amazon.ae", "amazon.sa", "amazon.com.mx", "amazon.com.be",
        "amazon.eg",
    ];
    let is_amazon_host = domains.iter().any(|domain| {
        host == *domain || host.strip_suffix(domain).is_some_and(|prefix| prefix.ends_with('.'))
    });
    if parsed.scheme() != "https" || parsed.port().is_some() || !is_amazon_host {
        return AmazonRedirectOutcome::NotFinal;
    }

    let pairs: BTreeMap<String, String> = parsed
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();

    if let Some(code) = pairs
        .get("openid.oa2.authorization_code")
        .or_else(|| {
            if parsed.path() == "/ap/maplanding" {
                pairs.get("code")
            } else {
                None
            }
        })
        .filter(|s| !s.trim().is_empty())
    {
        return AmazonRedirectOutcome::Code(code.trim().to_owned());
    }

    if let Some(err) = pairs.get("error").filter(|s| !s.trim().is_empty()) {
        let desc = pairs
            .get("error_description")
            .cloned()
            .unwrap_or_else(|| err.clone());
        return AmazonRedirectOutcome::Error(desc);
    }

    AmazonRedirectOutcome::NotFinal
}

/// Parses `https://api.amazon.com/auth/register` JSON response into bearer tokens + customer name.
pub fn parse_device_register_json(body: &str, device_serial: &str) -> Result<AmazonDeviceTokens> {
    let val: serde_json::Value = serde_json::from_str(body)?;
    let success = val
        .get("response")
        .and_then(|r| r.get("success"))
        .ok_or_else(|| ColdShelfError::AccountError("Missing Amazon auth register success object".to_owned()))?;
    let bearer = success
        .get("tokens")
        .and_then(|t| t.get("bearer"))
        .ok_or_else(|| ColdShelfError::AccountError("Missing Amazon bearer tokens".to_owned()))?;
    let access_token = bearer
        .get("access_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ColdShelfError::AccountError("Missing Amazon access_token".to_owned()))?
        .to_owned();
    let refresh_token = bearer
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let customer_name = success
        .get("extensions")
        .and_then(|e| e.get("customer_info"))
        .and_then(|c| c.get("name"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    Ok(AmazonDeviceTokens {
        access_token,
        refresh_token,
        customer_name,
        device_serial: device_serial.to_owned(),
    })
}

/// Exchanges an `openid.oa2.authorization_code` + PKCE verifier at `https://api.amazon.com/auth/register`.
pub fn register_device(auth_code: &str, pkce: &AmazonPkceChallenge) -> Result<AmazonDeviceTokens> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    register_device_at(
        &client,
        "https://api.amazon.com/auth/register",
        auth_code,
        pkce,
    )
}

fn register_device_at(
    client: &reqwest::blocking::Client,
    endpoint: &str,
    auth_code: &str,
    pkce: &AmazonPkceChallenge,
) -> Result<AmazonDeviceTokens> {
    let payload = serde_json::json!({
        "auth_data": {
            "authorization_code": auth_code.trim(),
            "client_domain": "DeviceLegacy",
            "client_id": pkce.client_id_hex,
            "code_algorithm": "SHA-256",
            "code_verifier": pkce.verifier,
            "use_global_authentication": false,
        },
        "registration_data": {
            "app_name": AMAZON_APP_NAME,
            "app_version": AMAZON_APP_VERSION,
            "device_model": "Windows",
            "device_name": serde_json::Value::Null,
            "device_serial": pkce.device_serial,
            "device_type": AMAZON_DEVICE_TYPE,
            "domain": "Device",
            "os_version": "10.0.19044.0"
        },
        "requested_extensions": ["customer_info", "device_info"],
        "requested_token_type": ["bearer", "mac_dms"],
        "user_context_map": {}
    });

    let resp = client
        .post(endpoint)
        .header(
            reqwest::header::USER_AGENT,
            concat!("ColdShelf/", env!("CARGO_PKG_VERSION")),
        )
        .json(&payload)
        .send()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.json::<serde_json::Value>().ok();
        let field = |name: &str, max: usize| {
            body.as_ref()
                .and_then(|b| b.get("response")?.get("error")?.get(name)?.as_str())
                .map(|s| s.chars().take(max).collect::<String>())
                .filter(|s| {
                    !s.is_empty()
                        && !s.contains(auth_code.trim())
                        && !s.contains(&pkce.verifier)
                        && s.chars()
                            .all(|c| c.is_ascii_alphanumeric() || " .,:'_-".contains(c))
                })
        };
        let detail = match (field("code", 40), field("message", 120)) {
            (Some(code), Some(message)) => format!(" ({code}: {message})"),
            (Some(code), None) => format!(" ({code})"),
            _ => String::new(),
        };
        return Err(ColdShelfError::AccountError(format!(
            "Amazon auth register returned HTTP {status}{detail}"
        )));
    }
    let body = resp.text().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    parse_device_register_json(&body, &pkce.device_serial)
}

/// Refreshes an Amazon bearer access token using a stored refresh token.
pub fn refresh_access_token(refresh_token: &str) -> Result<String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    let payload = serde_json::json!({
        "app_name": AMAZON_APP_NAME,
        "app_version": AMAZON_APP_VERSION,
        "source_token_type": "refresh_token",
        "source_token": refresh_token.trim(),
        "requested_token_type": "access_token",
    });
    let resp = client
        .post("https://api.amazon.com/auth/token")
        .json(&payload)
        .send()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "Amazon token refresh returned HTTP {}",
            resp.status()
        )));
    }
    let val: serde_json::Value = resp
        .json()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    val.get("access_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .ok_or_else(|| ColdShelfError::AccountError("Missing access_token in Amazon refresh".to_owned()))
}

/// Parses one page of `https://gaming.amazon.com/api/distribution/entitlements` JSON.
pub fn parse_entitlements_page_json(body: &str) -> Result<AmazonEntitlementsPage> {
    let val: serde_json::Value = serde_json::from_str(body)?;
    let next_token = val
        .get("nextToken")
        .or_else(|| val.get("NextToken"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let arr = val
        .get("entitlements")
        .and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("Missing Amazon entitlements array".to_owned()))?;

    let mut games = Vec::new();
    for item in arr {
        let product = item.get("product").unwrap_or(item);
        if let Some(product_line) = product.get("productLine").and_then(|v| v.as_str()) {
            let pl = product_line.trim().to_ascii_lowercase();
            if matches!(pl.as_str(), "addon" | "dlc" | "consumable" | "in_game_content" | "ingame") {
                continue;
            }
        }
        let id = product
            .get("id")
            .or_else(|| item.get("id"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let Some(store_app_id) = id else {
            continue;
        };
        let title = product
            .get("title")
            .or_else(|| item.get("title"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&store_app_id)
            .to_owned();
        games.push(OwnedCloudGame {
            store: StoreKind::Amazon,
            store_app_id,
            title,
            platform: Platform::Windows,
        });
    }

    Ok(AmazonEntitlementsPage { games, next_token })
}

fn amazon_hardware_hash(device_serial: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(device_serial.trim().as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{b:02X}"));
    }
    out
}

/// Fetches ALL owned Amazon Games entitlements via `NextToken` pagination.
pub fn fetch_entitlements_with_progress(
    access_token: &str,
    device_serial: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    fetch_entitlements_from(
        AMAZON_ENTITLEMENTS_URL,
        access_token,
        device_serial,
        progress,
    )
}

fn fetch_entitlements_from(
    endpoint: &str,
    access_token: &str,
    device_serial: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("com.amazon.agslauncher.win/3.0.9202.1")
        .build()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;

    let hardware_hash = amazon_hardware_hash(device_serial);
    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    let mut next_token: Option<String> = None;
    let mut seen_tokens: HashSet<String> = HashSet::new();

    for page_idx in 1..=100u32 {
        let mut body = serde_json::json!({
            "Operation": "GetEntitlements",
            "clientId": "Sonic",
            "syncPoint": serde_json::Value::Null,
            "keyId": AMAZON_ENTITLEMENTS_KEY_ID,
            "hardwareHash": hardware_hash,
            "maxResults": 50,
        });
        if let Some(ref tok) = next_token {
            body["nextToken"] = serde_json::Value::String(tok.clone());
        }

        let resp = client
            .post(endpoint)
            .header("x-amz-target", "com.amazon.animusdistributionservice.entitlement.AnimusEntitlementsService.GetEntitlements")
            .header("Content-Encoding", "amz-1.0")
            .header("x-amzn-token", access_token)
            .json(&body)
            .send()
            .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;

        if !resp.status().is_success() {
            return Err(ColdShelfError::AccountError(format!(
                "Amazon entitlements request returned HTTP {}",
                resp.status()
            )));
        }
        let text = resp.text().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        let page = parse_entitlements_page_json(&text)?;
        for g in page.games {
            by_id.entry(g.store_app_id.clone()).or_insert(g);
        }
        emit_progress(
            progress,
            StoreKind::Amazon,
            "fetching_pages",
            by_id.len(),
            None,
            Some(page_idx),
            Some(format!("Page {page_idx}: {} games", by_id.len())),
        );

        match page.next_token {
            Some(tok) if !seen_tokens.insert(tok.clone()) => {
                return Err(ColdShelfError::AccountError(
                    "Amazon entitlements pagination repeated a token".to_owned(),
                ));
            }
            Some(_) if page_idx == 100 => {
                return Err(ColdShelfError::AccountError(
                    "Amazon entitlements pagination exceeded 100 pages".to_owned(),
                ));
            }
            Some(tok) => next_token = Some(tok),
            None => break,
        }
    }

    let mut out: Vec<OwnedCloudGame> = by_id.into_values().collect();
    out.sort_by_key(|g| g.title.to_lowercase());
    Ok(out)
}

/// Deduplicates and merges cloud-discovered Amazon titles with locally cached SQLite entries.
pub fn reconcile_amazon_owned_games(
    cloud_games: Vec<OwnedCloudGame>,
    local_games: Vec<OwnedCloudGame>,
) -> Vec<OwnedCloudGame> {
    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    for g in local_games.into_iter().chain(cloud_games) {
        by_id
            .entry(g.store_app_id.clone())
            .and_modify(|existing| {
                if existing.title.trim().is_empty() || existing.title == existing.store_app_id {
                    existing.title = g.title.clone();
                }
            })
            .or_insert(g);
    }
    let mut out: Vec<OwnedCloudGame> = by_id.into_values().collect();
    out.sort_by_key(|g| g.title.to_lowercase());
    out
}

/// Collects owned Amazon Games titles from local Amazon Games SQLite caches without external client snooping.
pub fn collect_owned_games(custom_paths: &[PathBuf]) -> Vec<OwnedCloudGame> {
    AmazonAdapter::read_local_owned_catalog(custom_paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Platform, StoreKind};
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn builds_valid_pkce_s256_challenge_and_parses_redirect_outcomes() {
        let pkce = build_pkce_challenge();
        assert!(pkce.auth_url.contains("openid.oa2.code_challenge_method=S256"));
        assert!(pkce.auth_url.contains("openid.oa2.client_id=device%3A"));
        assert!(pkce
            .auth_url
            .contains("openid.ns.oa2=http%3A%2F%2Fwww.amazon.com%2Fap%2Fext%2Foauth%2F2"));
        assert!(pkce
            .auth_url
            .contains("openid.return_to=https%3A%2F%2Fwww.amazon.com%2Fap%2Fmaplanding"));
        assert!(!pkce.verifier.is_empty());
        assert!(!pkce.challenge.contains('='));

        assert_eq!(
            extract_amazon_auth_result(
                "https://www.amazon.com/ap/maplanding?openid.oa2.authorization_code=amzn_code_42"
            ),
            AmazonRedirectOutcome::Code("amzn_code_42".to_owned())
        );
        assert_eq!(
            extract_amazon_auth_result(
                "https://www.amazon.com.tr/ap/maplanding?openid.oa2.authorization_code=amzn_code_tr"
            ),
            AmazonRedirectOutcome::Code("amzn_code_tr".to_owned())
        );
        assert_eq!(
            extract_amazon_auth_result("https://www.amazon.evil.example/ap/maplanding?code=x"),
            AmazonRedirectOutcome::NotFinal
        );
        assert_eq!(
            extract_amazon_auth_result("http://www.amazon.com/ap/maplanding?code=x"),
            AmazonRedirectOutcome::NotFinal
        );
        assert_eq!(
            extract_amazon_auth_result(
                "https://www.amazon.com/ap/oa?error=invalid_request&error_description=Unregistered+redirect"
            ),
            AmazonRedirectOutcome::Error("Unregistered redirect".to_owned())
        );
        assert_eq!(
            extract_amazon_auth_result("https://www.amazon.com/ap/signin"),
            AmazonRedirectOutcome::NotFinal
        );
        assert_eq!(
            extract_amazon_auth_result("https://www.amazon.com/ap/signin?code=intermediate"),
            AmazonRedirectOutcome::NotFinal
        );
        assert_eq!(
            extract_amazon_auth_result("https://www.amazon.com/ap/maplanding?code=authorization"),
            AmazonRedirectOutcome::Code("authorization".to_owned())
        );
    }

    #[test]
    fn parses_device_register_and_paginated_entitlements_json() {
        let reg_json = r#"{
            "response": {
                "success": {
                    "tokens": {
                        "bearer": {
                            "access_token": "Atna|amazon_tok",
                            "refresh_token": "Atnr|amazon_ref"
                        }
                    },
                    "extensions": {
                        "customer_info": { "name": "Prime Collector" }
                    }
                }
            }
        }"#;
        let tokens = parse_device_register_json(reg_json, "serial-001").unwrap();
        assert_eq!(tokens.access_token, "Atna|amazon_tok");
        assert_eq!(tokens.refresh_token.as_deref(), Some("Atnr|amazon_ref"));
        assert_eq!(tokens.customer_name.as_deref(), Some("Prime Collector"));

        let page1 = r#"{
            "entitlements": [
                {"id":"ent-1","product":{"id":"amzn-100","title":"10 Second Ninja X"}}
            ],
            "nextToken": "page_2_tok"
        }"#;
        let parsed = parse_entitlements_page_json(page1).unwrap();
        assert_eq!(parsed.games.len(), 1);
        assert_eq!(parsed.games[0].title, "10 Second Ninja X");
        assert_eq!(parsed.next_token.as_deref(), Some("page_2_tok"));
        assert!(parse_entitlements_page_json(r#"{"error":"invalid"}"#).is_err());
    }

    #[test]
    fn registration_sends_context_and_reports_only_safe_error_details() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/register", listener.local_addr().unwrap());
        let pkce = build_pkce_challenge();
        let expected = pkce.clone();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = Vec::new();
            let mut chunk = [0; 4096];
            let (header_end, content_length) = loop {
                let n = stream.read(&mut chunk).unwrap();
                assert!(n > 0);
                request.extend_from_slice(&chunk[..n]);
                if let Some(pos) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&request[..pos]).to_ascii_lowercase();
                    assert!(headers.contains("user-agent: coldshelf/"));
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
            while request.len() < header_end + content_length {
                let n = stream.read(&mut chunk).unwrap();
                assert!(n > 0);
                request.extend_from_slice(&chunk[..n]);
            }
            let body: serde_json::Value = serde_json::from_slice(
                &request[header_end..header_end + content_length],
            )
            .unwrap();
            assert_eq!(body["auth_data"]["authorization_code"], "test-code");
            assert_eq!(body["auth_data"]["client_id"], expected.client_id_hex);
            assert_eq!(body["auth_data"]["code_verifier"], expected.verifier);
            assert_eq!(
                body["registration_data"]["device_serial"],
                expected.device_serial
            );
            assert_eq!(body["user_context_map"], serde_json::json!({}));
            assert!(body["registration_data"]["device_name"].is_null());
            let response = r#"{"response":{"error":{"code":"InvalidValue","message":"Bad value test-code"}}}"#;
            write!(
                stream,
                "HTTP/1.1 400 Bad Request\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                response.len(),
                response
            )
            .unwrap();
        });
        let error = register_device_at(
            &reqwest::blocking::Client::new(),
            &endpoint,
            "test-code",
            &pkce,
        )
        .unwrap_err()
        .to_string();
        server.join().unwrap();
        assert!(error.contains("400 Bad Request (InvalidValue)"));
        assert!(!error.contains("Bad value"));
        assert!(!error.contains("test-code"));
    }

    #[test]
    fn entitlement_requests_include_required_fields_and_follow_pagination() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/entitlements", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for page in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut request = Vec::new();
                let mut chunk = [0; 4096];
                let (header_end, content_length) = loop {
                    let n = stream.read(&mut chunk).unwrap();
                    assert!(n > 0);
                    request.extend_from_slice(&chunk[..n]);
                    if let Some(pos) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&request[..pos]).to_ascii_lowercase();
                        assert!(headers.contains("x-amzn-token: test-token"));
                        assert!(headers.contains("animusentitlementsservice.getentitlements"));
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
                while request.len() < header_end + content_length {
                    let n = stream.read(&mut chunk).unwrap();
                    assert!(n > 0);
                    request.extend_from_slice(&chunk[..n]);
                }
                let body: serde_json::Value = serde_json::from_slice(
                    &request[header_end..header_end + content_length],
                )
                .unwrap();
                assert_eq!(body["keyId"], "d5dc8b8b-86c8-4fc4-ae93-18c0def5314d");
                assert_eq!(body["maxResults"], 50);
                assert_eq!(
                    body["hardwareHash"],
                    "C96F1146FF76668E779FF36A0CFCF57600E9668B29D99369D128025CCA547BC9"
                );
                if page == 0 {
                    assert!(body.get("nextToken").is_none());
                } else {
                    assert_eq!(body["nextToken"], "next-page");
                }
                let response = if page == 0 {
                    r#"{"entitlements":[{"product":{"id":"game-1","title":"First"}}],"nextToken":"next-page"}"#
                } else {
                    r#"{"entitlements":[{"product":{"id":"game-2","title":"Second"}}]}"#
                };
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    response.len(),
                    response
                )
                .unwrap();
            }
        });
        let games = fetch_entitlements_from(&endpoint, "test-token", "test-serial", None).unwrap();
        server.join().unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].store_app_id, "game-1");
        assert_eq!(games[1].store_app_id, "game-2");
    }

    #[test]
    fn reconciles_cloud_and_local_amazon_titles_without_duplicates() {
        let local = vec![OwnedCloudGame {
            store: StoreKind::Amazon,
            store_app_id: "amzn-1".to_owned(),
            title: "10 Second Ninja X".to_owned(),
            platform: Platform::Windows,
        }];
        let cloud = vec![
            OwnedCloudGame {
                store: StoreKind::Amazon,
                store_app_id: "amzn-1".to_owned(),
                title: "10 Second Ninja X".to_owned(),
                platform: Platform::Windows,
            },
            OwnedCloudGame {
                store: StoreKind::Amazon,
                store_app_id: "amzn-2".to_owned(),
                title: "Ape Out".to_owned(),
                platform: Platform::Windows,
            },
        ];
        let merged = reconcile_amazon_owned_games(cloud, local);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].title, "10 Second Ninja X");
        assert_eq!(merged[1].title, "Ape Out");
    }
}
