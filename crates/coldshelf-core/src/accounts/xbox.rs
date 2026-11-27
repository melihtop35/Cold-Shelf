//! Clean-room Xbox Live MSA OAuth2 -> XBL -> XSTS -> TitleHub + Microsoft Store Collections
//! + PC Game Pass Catalog client.

use crate::accounts::{emit_progress, SyncProgressFn};
use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use crate::stores::xbox::XboxAdapter;
use crate::stores::StoreAdapter;
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

const XBOX_CLIENT_ID: &str = "00000000402b5328";
const XBOX_REDIRECT_URI: &str = "https://login.live.com/oauth20_desktop.srf";
pub const PC_GAMEPASS_SIGLS_ID: &str = "fdd9e2a7-0fee-49f6-ad69-4354098401ff";
const DISPLAYCATALOG_BATCH_SIZE: usize = 20;
const DISPLAYCATALOG_WORKERS: usize = 6;

const KNOWN_GAMEPASS_PRODUCT_IDS: &[&str] = &[
    "CFQ7TTC0KGQ8", // PC Game Pass
    "CFQ7TTC0KHS0", // Xbox Game Pass Ultimate
    "CFQ7TTC0K6L8", // Xbox Game Pass Console
    "CFQ7TTC0P85B", // Xbox Game Pass Core
    "CFQ7TTC0QH5H", // Xbox Game Pass Standard
];

#[derive(Debug, Deserialize)]
struct XboxTitlesEnvelope {
    #[serde(default)]
    titles: Vec<XboxTitleRow>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct XboxTitleRow {
    #[serde(alias = "id", alias = "pfn")]
    title_id: Option<String>,
    #[serde(alias = "title")]
    name: Option<String>,
    #[serde(default)]
    modern_title_id: Option<String>,
    #[serde(default, rename = "type")]
    title_type: Option<String>,
    #[serde(default)]
    detail: Option<TitleHubDetail>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TitleHubDetail {
    #[serde(default)]
    availabilities: Vec<TitleHubAvailability>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TitleHubAvailability {
    #[serde(default)]
    product_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MsaTokenResponse {
    pub access_token: String,
    pub refresh_token: Option<String>,
}

#[derive(Debug, Clone)]
pub struct XstsSession {
    pub xsts_token: String,
    pub uhs: String,
    pub xuid: String,
    pub gamertag: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct XboxCollectionsResult {
    pub games: Vec<OwnedCloudGame>,
    pub has_game_pass: bool,
    pub warning: Option<String>,
}

/// Official Xbox / Microsoft OAuth2 login URL opened inside ColdShelf's isolated auth webview.
pub fn login_url() -> String {
    format!(
        "https://login.live.com/oauth20_authorize.srf?client_id={XBOX_CLIENT_ID}&response_type=code&redirect_uri={}&scope=XboxLive.signin+offline_access",
        "https%3A%2F%2Flogin.live.com%2Foauth20_desktop.srf"
    )
}

/// Extracts `?code=...` from Microsoft's `oauth20_desktop.srf` redirect URL.
pub fn extract_oauth_code_from_redirect_url(url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    if host != "login.live.com" || !parsed.path().contains("oauth20_desktop.srf") {
        return None;
    }
    parsed
        .query_pairs()
        .find(|(k, _)| k == "code")
        .map(|(_, v)| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn build_http_client() -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(format!("ColdShelf/{}", crate::CORE_VERSION))
        .build()
        .map_err(|e| ColdShelfError::Http(e.to_string()))
}

/// Exchanges an MSA OAuth2 authorization code for an access + refresh token.
pub fn exchange_msa_code(code: &str) -> Result<MsaTokenResponse> {
    let client = build_http_client()?;
    let resp = client
        .post("https://login.live.com/oauth20_token.srf")
        .form(&[
            ("client_id", XBOX_CLIENT_ID),
            ("grant_type", "authorization_code"),
            ("code", code.trim()),
            ("redirect_uri", XBOX_REDIRECT_URI),
            ("scope", "XboxLive.signin offline_access"),
        ])
        .send()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "Xbox MSA token exchange failed: HTTP {}",
            resp.status()
        )));
    }
    resp.json::<MsaTokenResponse>()
        .map_err(|e| ColdShelfError::Http(e.to_string()))
}

/// Refreshes an MSA OAuth2 token using a stored refresh token.
pub fn refresh_msa_token(refresh_token: &str) -> Result<MsaTokenResponse> {
    let client = build_http_client()?;
    let resp = client
        .post("https://login.live.com/oauth20_token.srf")
        .form(&[
            ("client_id", XBOX_CLIENT_ID),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token.trim()),
            ("redirect_uri", XBOX_REDIRECT_URI),
            ("scope", "XboxLive.signin offline_access"),
        ])
        .send()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "Xbox MSA token refresh failed: HTTP {}",
            resp.status()
        )));
    }
    resp.json::<MsaTokenResponse>()
        .map_err(|e| ColdShelfError::Http(e.to_string()))
}

/// Authenticates an MSA access token with `user.auth.xboxlive.com` to obtain an XBL user token.
pub fn authenticate_xbl_user(msa_access_token: &str) -> Result<String> {
    let client = build_http_client()?;
    for prefix in ["d=", "t="] {
        let body = serde_json::json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("{prefix}{msa_access_token}")
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        });
        let resp = client
            .post("https://user.auth.xboxlive.com/user/authenticate")
            .header("x-xbl-contract-version", "1")
            .json(&body)
            .send()
            .map_err(|e| ColdShelfError::Http(e.to_string()))?;
        if !resp.status().is_success() {
            if prefix == "d=" {
                continue;
            }
            return Err(ColdShelfError::AccountError(format!(
                "Xbox XBL authentication failed: HTTP {}",
                resp.status()
            )));
        }
        let val: serde_json::Value = resp
            .json()
            .map_err(|e| ColdShelfError::Http(e.to_string()))?;
        if let Some(tok) = val
            .get("Token")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Ok(tok.to_owned());
        }
    }
    Err(ColdShelfError::AccountError(
        "Missing XBL Token in response".to_owned(),
    ))
}

/// Parses an `xsts.auth.xboxlive.com/xsts/authorize` JSON response into `XstsSession`.
pub fn parse_xsts_response_json(raw_json: &str) -> Result<XstsSession> {
    let val: serde_json::Value = serde_json::from_str(raw_json)?;
    let xsts_token = val
        .get("Token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ColdShelfError::AccountError("Missing XSTS Token".to_owned()))?
        .to_owned();
    let xui = val
        .get("DisplayClaims")
        .and_then(|d| d.get("xui"))
        .and_then(|a| a.as_array())
        .and_then(|a| a.first())
        .ok_or_else(|| ColdShelfError::AccountError("Missing XSTS DisplayClaims.xui".to_owned()))?;
    let uhs = xui
        .get("uhs")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ColdShelfError::AccountError("Missing XSTS user hash (uhs)".to_owned()))?
        .to_owned();
    let xuid = xui
        .get("xid")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&uhs)
        .to_owned();
    let gamertag = xui
        .get("gtg")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    Ok(XstsSession {
        xsts_token,
        uhs,
        xuid,
        gamertag,
    })
}

/// Authorizes an XBL user token with `xsts.auth.xboxlive.com` for the requested RelyingParty.
pub fn authorize_xsts_for_relying_party(xbl_token: &str, relying_party: &str) -> Result<XstsSession> {
    let client = build_http_client()?;
    let body = serde_json::json!({
        "Properties": {
            "SandboxId": "RETAIL",
            "UserTokens": [xbl_token]
        },
        "RelyingParty": relying_party,
        "TokenType": "JWT"
    });
    let resp = client
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .header("x-xbl-contract-version", "1")
        .json(&body)
        .send()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "Xbox XSTS authorization ({relying_party}) failed: HTTP {}",
            resp.status()
        )));
    }
    let text = resp.text().map_err(|e| ColdShelfError::Http(e.to_string()))?;
    parse_xsts_response_json(&text)
}

/// Authorizes an XBL user token with `xsts.auth.xboxlive.com` for TitleHub API access.
pub fn authorize_xsts(xbl_token: &str) -> Result<XstsSession> {
    authorize_xsts_for_relying_party(xbl_token, "http://xboxlive.com")
}

/// Resolves the numeric Xbox XUID when XSTS omitted `xid` (e.g. `uhs` fallback) by calling Profile API.
pub fn resolve_numeric_xuid(session: &XstsSession) -> String {
    let cur = session.xuid.trim();
    if !cur.is_empty() && cur != session.uhs && cur.chars().all(|c| c.is_ascii_digit()) {
        return cur.to_owned();
    }
    if let Ok(client) = build_http_client() {
        if let Ok(resp) = client
            .get("https://profile.xboxlive.com/users/me/profile/settings?settings=Gamertag")
            .header(
                "Authorization",
                format!("XBL3.0 x={};{}", session.uhs, session.xsts_token),
            )
            .header("x-xbl-contract-version", "2")
            .send()
        {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<serde_json::Value>() {
                    if let Some(id) = val
                        .get("profileUsers")
                        .and_then(|v| v.as_array())
                        .and_then(|a| a.first())
                        .and_then(|u| u.get("id"))
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
                    {
                        return id.to_owned();
                    }
                }
            }
        }
    }
    session.xuid.clone()
}

/// Fetches played/owned Xbox titles from TitleHub using `maxItems=1000` and continuation tokens.
pub fn fetch_titlehub_games(session: &XstsSession) -> Result<Vec<OwnedCloudGame>> {
    fetch_titlehub_games_with_progress(session, None)
}

/// Fetches TitleHub titles with `maxItems=1000`, continuation pagination, and live progress callbacks.
pub fn fetch_titlehub_games_with_progress(
    session: &XstsSession,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    let client = build_http_client()?;
    let xuid = resolve_numeric_xuid(session);
    let base_candidates = [
        format!("https://titlehub.xboxlive.com/users/xuid({xuid})/titles/titlehistory/decoration/detail,image?maxItems=1000"),
        format!("https://titlehub.xboxlive.com/users/xuid({xuid})/titles/titlehistory/decoration/detail"),
        "https://titlehub.xboxlive.com/users/me/titles/titlehistory/decoration/detail".to_owned(),
    ];

    let mut active_base = base_candidates[0].clone();
    let mut all = Vec::new();
    let mut continuation: Option<String> = None;
    let mut seen_tokens: HashSet<String> = HashSet::new();

    for page_idx in 1..=25u32 {
        let mut resp_opt = None;
        let mut last_err = None;

        if page_idx == 1 && continuation.is_none() {
            for cand in &base_candidates {
                let r = client
                    .get(cand)
                    .header(
                        "Authorization",
                        format!("XBL3.0 x={};{}", session.uhs, session.xsts_token),
                    )
                    .header("x-xbl-contract-version", "2")
                    .header("Accept-Language", "en-US")
                    .send()
                    .map_err(|e| ColdShelfError::Http(e.to_string()))?;
                if r.status().is_success() {
                    active_base = cand.clone();
                    resp_opt = Some(r);
                    break;
                }
                let st = r.status();
                let snippet: String = r.text().unwrap_or_default().chars().take(120).collect();
                last_err = Some(format!("HTTP {st}: {snippet}"));
                if st.as_u16() != 400 && st.as_u16() != 404 {
                    break;
                }
            }
        } else {
            let sep = if active_base.contains('?') { '&' } else { '?' };
            let url = match &continuation {
                Some(tok) => format!(
                    "{active_base}{sep}continuationToken={}",
                    crate::metadata::providers::percent_encode(tok)
                ),
                None => active_base.clone(),
            };
            let r = client
                .get(&url)
                .header(
                    "Authorization",
                    format!("XBL3.0 x={};{}", session.uhs, session.xsts_token),
                )
                .header("x-xbl-contract-version", "2")
                .header("Accept-Language", "en-US")
                .send()
                .map_err(|e| ColdShelfError::Http(e.to_string()))?;
            if r.status().is_success() {
                resp_opt = Some(r);
            } else {
                last_err = Some(format!("HTTP {}", r.status()));
            }
        }

        let Some(resp) = resp_opt else {
            return Err(ColdShelfError::AccountError(format!(
                "Xbox TitleHub request failed: {}",
                last_err.unwrap_or_else(|| "unknown error".to_owned())
            )));
        };

        let header_cont = resp
            .headers()
            .get("x-continuation-token")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let body = resp.text().map_err(|e| ColdShelfError::Http(e.to_string()))?;
        let next_from_body = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| {
                v.get("continuationToken")
                    .and_then(|t| t.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
            });

        let parsed = parse_xbox_games_json(&body)?;
        all.extend(parsed);
        emit_progress(
            progress,
            StoreKind::Xbox,
            "fetching_pages",
            all.len(),
            None,
            Some(page_idx),
            Some(format!("TitleHub page {page_idx}: {} titles", all.len())),
        );

        match next_from_body.or(header_cont) {
            Some(tok) if seen_tokens.insert(tok.clone()) => continuation = Some(tok),
            _ => break,
        }
    }

    Ok(all)
}

/// Parses Microsoft Store Collections API (`collections.mp.microsoft.com/v7.0/beneficiaries/me/products`) JSON,
/// also returning whether an active Game Pass subscription item was detected.
pub fn parse_microsoft_collections_detailed_json(
    raw_json: &str,
) -> Result<(Vec<OwnedCloudGame>, bool, Option<String>)> {
    let val: serde_json::Value = serde_json::from_str(raw_json)?;
    let continuation = val
        .get("continuationToken")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let items = val
        .get("items")
        .or_else(|| val.get("Items"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    let mut has_game_pass = false;

    for item in items {
        let product_kind = item
            .get("productKind")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let product_id_raw = item
            .get("productId")
            .or_else(|| item.get("ProductId"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        let status_str = item
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let is_revoked = matches!(status_str.as_str(), "revoked" | "expired" | "canceled");

        if !is_revoked
            && (product_kind.eq_ignore_ascii_case("Pass")
                || product_id_raw.as_deref().is_some_and(|pid| {
                    KNOWN_GAMEPASS_PRODUCT_IDS
                        .iter()
                        .any(|gp| gp.eq_ignore_ascii_case(pid))
                }))
        {
            has_game_pass = true;
        }

        if !product_kind.is_empty()
            && !product_kind.eq_ignore_ascii_case("Game")
            && !product_kind.eq_ignore_ascii_case("Games")
        {
            continue;
        }
        let Some(store_app_id) = product_id_raw else {
            continue;
        };
        let title = item
            .get("productTitle")
            .or_else(|| item.get("title"))
            .or_else(|| item.get("ProductTitle"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&store_app_id)
            .to_owned();
        by_id.entry(store_app_id.clone()).or_insert(OwnedCloudGame {
            store: StoreKind::Xbox,
            store_app_id,
            title,
            platform: Platform::Windows,
        });
    }

    Ok((by_id.into_values().collect(), has_game_pass, continuation))
}

/// Parses Microsoft Store Collections API (`collections.mp.microsoft.com/v7.0/beneficiaries/me/products`) JSON.
pub fn parse_microsoft_collections_json(raw_json: &str) -> Result<(Vec<OwnedCloudGame>, Option<String>)> {
    let (games, _, cont) = parse_microsoft_collections_detailed_json(raw_json)?;
    Ok((games, cont))
}

/// Fetches owned Microsoft Store PC game entitlements + active Game Pass subscription state.
pub fn fetch_microsoft_collections_detailed(
    xbl_token: &str,
    msa_access_token: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> XboxCollectionsResult {
    let Ok(client) = build_http_client() else {
        return XboxCollectionsResult::default();
    };
    let mut auth_candidates: Vec<String> = Vec::new();
    for rp in [
        "http://mp.microsoft.com/",
        "https://onestore.microsoft.com/",
        "http://licensing.xboxlive.com",
        "https://collections.mp.microsoft.com",
    ] {
        if let Ok(s) = authorize_xsts_for_relying_party(xbl_token, rp) {
            auth_candidates.push(format!("XBL3.0 x={};{}", s.uhs, s.xsts_token));
        }
    }
    auth_candidates.push(format!("Bearer {msa_access_token}"));

    let mut out_by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    let mut has_game_pass = false;
    let mut warning: Option<String> = None;

    for auth_header in auth_candidates {
        let mut temp_games = Vec::new();
        let mut temp_gp = false;
        let mut continuation: Option<String> = None;
        let mut seen_tokens: HashSet<String> = HashSet::new();
        let mut page_ok = false;

        for page_idx in 1..=25u32 {
            let mut url =
                "https://collections.mp.microsoft.com/v7.0/beneficiaries/me/products?maxPageSize=200"
                    .to_owned();
            if let Some(ref tok) = continuation {
                url.push_str("&continuationToken=");
                url.push_str(&crate::metadata::providers::percent_encode(tok));
            }
            let resp = match client
                .get(&url)
                .header("Authorization", &auth_header)
                .header("MS-CV", "ColdShelf.1")
                .header("Accept-Language", "en-US")
                .send()
            {
                Ok(r) => r,
                Err(e) => {
                    warning = Some(format!("Collections HTTP error: {e}"));
                    break;
                }
            };
            if !resp.status().is_success() {
                warning = Some(format!("Collections API returned HTTP {}", resp.status()));
                break;
            }
            let Ok(body) = resp.text() else {
                break;
            };
            let Ok((games, gp_page, next)) = parse_microsoft_collections_detailed_json(&body) else {
                break;
            };
            page_ok = true;
            temp_gp |= gp_page;
            temp_games.extend(games);
            emit_progress(
                progress,
                StoreKind::Xbox,
                "fetching_pages",
                temp_games.len(),
                None,
                Some(page_idx),
                Some(format!("Microsoft Store entitlements: {}", temp_games.len())),
            );
            match next {
                Some(tok) if seen_tokens.insert(tok.clone()) => continuation = Some(tok),
                _ => break,
            }
        }

        if page_ok {
            warning = None;
            has_game_pass = temp_gp;
            for g in temp_games {
                out_by_id.entry(g.store_app_id.clone()).or_insert(g);
            }
            break;
        }
    }

    // Resolve any Microsoft Store product IDs whose title fell back to BigId via DisplayCatalog v7.
    let missing_ids: Vec<String> = out_by_id
        .values()
        .filter(|g| g.title == g.store_app_id)
        .map(|g| g.store_app_id.clone())
        .collect();
    if !missing_ids.is_empty() {
        if let Ok(resolved) = resolve_displaycatalog_products(&missing_ids, progress) {
            for r in resolved {
                out_by_id
                    .entry(r.store_app_id.clone())
                    .and_modify(|existing| {
                        if existing.title == existing.store_app_id {
                            existing.title = r.title.clone();
                        }
                    })
                    .or_insert(r);
            }
        }
    }

    XboxCollectionsResult {
        games: out_by_id.into_values().collect(),
        has_game_pass,
        warning,
    }
}

/// Best-effort fetch of owned Microsoft Store PC game entitlements (`collections.mp.microsoft.com`).
pub fn fetch_microsoft_collections_games(
    xbl_token: &str,
    msa_access_token: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> Vec<OwnedCloudGame> {
    fetch_microsoft_collections_detailed(xbl_token, msa_access_token, progress).games
}

/// Parses `catalog.gamepass.com/sigls/v2` JSON array, skipping metadata elements without `"id"`.
pub fn parse_gamepass_sigls_json(body: &str) -> Result<Vec<String>> {
    let arr: Vec<serde_json::Value> = serde_json::from_str(body)?;
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    for item in arr {
        if let Some(id) = item
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if seen.insert(id.to_owned()) {
                ids.push(id.to_owned());
            }
        }
    }
    Ok(ids)
}

/// Parses `displaycatalog.mp.microsoft.com/v7.0/products?bigIds=...` response JSON into games.
pub fn parse_displaycatalog_products_json(body: &str) -> Result<Vec<OwnedCloudGame>> {
    let val: serde_json::Value = serde_json::from_str(body)?;
    let products = val
        .get("Products")
        .or_else(|| val.get("products"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    for prod in products {
        let kind = prod
            .get("ProductKind")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if !kind.is_empty()
            && !kind.eq_ignore_ascii_case("Game")
            && !kind.eq_ignore_ascii_case("Games")
        {
            continue;
        }
        let Some(store_app_id) = prod
            .get("ProductId")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
        else {
            continue;
        };
        let title = prod
            .get("LocalizedProperties")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|lp| lp.get("ProductTitle"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&store_app_id)
            .to_owned();
        by_id.entry(store_app_id.clone()).or_insert(OwnedCloudGame {
            store: StoreKind::Xbox,
            store_app_id,
            title,
            platform: Platform::Windows,
        });
    }
    Ok(by_id.into_values().collect())
}

/// Resolves Microsoft Store product BigIDs in parallel chunks of 20 via DisplayCatalog v7.
pub fn resolve_displaycatalog_products(
    big_ids: &[String],
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    if big_ids.is_empty() {
        return Ok(Vec::new());
    }
    let client = build_http_client()?;
    let chunks: Vec<Vec<String>> = big_ids
        .chunks(DISPLAYCATALOG_BATCH_SIZE)
        .map(|c| c.to_vec())
        .collect();
    let total_chunks = chunks.len();
    let queue = Mutex::new(chunks.into_iter().enumerate());
    let resolved: Mutex<BTreeMap<String, OwnedCloudGame>> = Mutex::new(BTreeMap::new());
    let worker_count = total_chunks.clamp(1, DISPLAYCATALOG_WORKERS);
    let (tx, rx) = std::sync::mpsc::channel::<(usize, usize)>();

    std::thread::scope(|s| {
        for _ in 0..worker_count {
            let tx_worker = tx.clone();
            let queue_ref = &queue;
            let resolved_ref = &resolved;
            let client_ref = &client;
            s.spawn(move || loop {
                let next_task = {
                    let Ok(mut g) = queue_ref.lock() else {
                        break;
                    };
                    g.next()
                };
                let Some((idx, chunk)) = next_task else {
                    break;
                };
                let csv = chunk.join(",");
                let url = format!(
                    "https://displaycatalog.mp.microsoft.com/v7.0/products?bigIds={}&market=US&languages=en-us&MS-CV=ColdShelf.1",
                    crate::metadata::providers::percent_encode(&csv)
                );
                if let Ok(resp) = client_ref.get(&url).send() {
                    if resp.status().is_success() {
                        if let Ok(body) = resp.text() {
                            if let Ok(items) = parse_displaycatalog_products_json(&body) {
                                if let Ok(mut guard) = resolved_ref.lock() {
                                    for g in items {
                                        guard.entry(g.store_app_id.clone()).or_insert(g);
                                    }
                                }
                            }
                        }
                    }
                }
                let count = resolved_ref.lock().map(|g| g.len()).unwrap_or(0);
                let _ = tx_worker.send((idx + 1, count));
            });
        }
        drop(tx);
        for (done_chunk, count) in rx {
            if done_chunk == 1 || done_chunk % 4 == 0 || done_chunk == total_chunks {
                emit_progress(
                    progress,
                    StoreKind::Xbox,
                    "fetching_pages",
                    count,
                    Some(big_ids.len()),
                    Some(done_chunk as u32),
                    Some(format!("Resolving PC Game Pass catalog ({done_chunk}/{total_chunks})")),
                );
            }
        }
    });

    Ok(resolved
        .into_inner()
        .unwrap_or_default()
        .into_values()
        .collect())
}

/// Fetches the active PC Game Pass catalog via official `catalog.gamepass.com` + `displaycatalog.mp.microsoft.com`.
pub fn fetch_pc_gamepass_catalog_games(
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    let client = build_http_client()?;
    let url = format!(
        "https://catalog.gamepass.com/sigls/v2?id={PC_GAMEPASS_SIGLS_ID}&language=en-us&market=US"
    );
    let resp = client
        .get(&url)
        .send()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "Game Pass catalog request failed: HTTP {}",
            resp.status()
        )));
    }
    let body = resp.text().map_err(|e| ColdShelfError::Http(e.to_string()))?;
    let big_ids = parse_gamepass_sigls_json(&body)?;
    resolve_displaycatalog_products(&big_ids, progress)
}

fn map_xbox_rows(rows: Vec<XboxTitleRow>) -> Vec<OwnedCloudGame> {
    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    for r in rows {
        // Keep all games (Xbox PC, Play Anywhere, Game Pass, etc.) and only exclude explicit non-game apps.
        let keep = r.title_type.as_deref().is_none_or(|t| {
            !matches!(
                t.trim().to_ascii_lowercase().as_str(),
                "application" | "app" | "system" | "dlc"
            )
        });
        if !keep {
            continue;
        }
        let product_id = r
            .detail
            .and_then(|d| d.availabilities.into_iter().find_map(|a| a.product_id))
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let Some(id) = product_id
            .or_else(|| {
                r.modern_title_id
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
            })
            .or_else(|| {
                r.title_id
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
            })
        else {
            continue;
        };
        let title = r
            .name
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| id.clone());
        by_id
            .entry(id.clone())
            .and_modify(|existing| {
                if existing.title == existing.store_app_id && title != id {
                    existing.title = title.clone();
                }
            })
            .or_insert(OwnedCloudGame {
                store: StoreKind::Xbox,
                store_app_id: id,
                title,
                platform: Platform::Windows,
            });
    }
    let mut out: Vec<OwnedCloudGame> = by_id.into_values().collect();
    out.sort_by_key(|g| g.title.to_lowercase());
    out
}

/// Parses Xbox title history (`{"titles": [...]}`) or array JSON captured from TitleHub/Webview.
pub fn parse_xbox_games_json(raw_json: &str) -> Result<Vec<OwnedCloudGame>> {
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if trimmed.starts_with('[') {
        let rows: Vec<XboxTitleRow> = serde_json::from_str(trimmed)?;
        return Ok(map_xbox_rows(rows));
    }
    let env: XboxTitlesEnvelope = serde_json::from_str(trimmed)?;
    Ok(map_xbox_rows(env.titles))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedXboxSession {
    pub account_label: Option<String>,
    pub access_token: Option<String>,
    pub cloud_games: Vec<OwnedCloudGame>,
}

/// Validates and normalizes captured Xbox Webview session metadata and game list.
pub fn parse_xbox_session_payload(
    gamertag: Option<&str>,
    xuid: Option<&str>,
    access_token: Option<&str>,
    games_json: Option<&str>,
) -> Result<ParsedXboxSession> {
    let account_label = gamertag
        .or(xuid)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let access_token = access_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let cloud_games = match games_json {
        Some(raw) if !raw.trim().is_empty() => parse_xbox_games_json(raw)?,
        _ => Vec::new(),
    };
    Ok(ParsedXboxSession {
        account_label,
        access_token,
        cloud_games,
    })
}

/// Deduplicates and merges local Xbox installs, Collections, TitleHub history, and PC Game Pass catalog
/// across `StoreId` / `TitleId` / `PFN` and normalized title.
pub fn merge_and_deduplicate_xbox_sources(
    local: Vec<OwnedCloudGame>,
    titlehub: Vec<OwnedCloudGame>,
    collections: Vec<OwnedCloudGame>,
    gamepass: Vec<OwnedCloudGame>,
) -> Vec<OwnedCloudGame> {
    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    let mut seen_titles: HashSet<String> = HashSet::new();

    for g in local
        .into_iter()
        .chain(collections)
        .chain(titlehub)
        .chain(gamepass)
    {
        let id_key = g.store_app_id.trim().to_ascii_uppercase();
        if id_key.is_empty() {
            continue;
        }
        let norm_title = crate::metadata::matcher::normalize_for_matching(&g.title);
        if by_id.contains_key(&id_key) {
            continue;
        }
        if !norm_title.is_empty() && !seen_titles.insert(norm_title) {
            // Keep canonical StoreId (12-char alphanumeric) if an earlier entry used numeric TitleId
            if id_key.len() == 12 && id_key.chars().all(|c| c.is_ascii_alphanumeric()) {
                if let Some(old_key) = by_id
                    .iter()
                    .find(|(_, existing)| {
                        crate::metadata::matcher::normalize_for_matching(&existing.title)
                            == crate::metadata::matcher::normalize_for_matching(&g.title)
                    })
                    .map(|(k, _)| k.clone())
                {
                    if old_key.len() != 12 {
                        by_id.remove(&old_key);
                        by_id.insert(id_key, g);
                    }
                }
            }
            continue;
        }
        by_id.insert(id_key, g);
    }

    let mut merged: Vec<OwnedCloudGame> = by_id.into_values().collect();
    merged.sort_by_key(|g| g.title.to_lowercase());
    merged
}

/// Deduplicates and merges local Xbox installs, TitleHub history, and Microsoft Store collections
/// across `StoreId` / `TitleId` / `PFN` and normalized title.
pub fn merge_and_deduplicate_xbox_games(
    local: Vec<OwnedCloudGame>,
    titlehub: Vec<OwnedCloudGame>,
    collections: Vec<OwnedCloudGame>,
) -> Vec<OwnedCloudGame> {
    merge_and_deduplicate_xbox_sources(local, titlehub, collections, Vec::new())
}

/// Reconciles cloud-discovered Xbox titles with read-only local `XboxAdapter` entries.
pub fn reconcile_with_local(cloud_games: Vec<OwnedCloudGame>) -> Vec<OwnedCloudGame> {
    let local: Vec<OwnedCloudGame> = XboxAdapter
        .scan_games(&[])
        .unwrap_or_default()
        .into_iter()
        .map(|e| OwnedCloudGame {
            store: StoreKind::Xbox,
            store_app_id: e.store_app_id,
            title: e.title,
            platform: e.platform,
        })
        .collect();
    merge_and_deduplicate_xbox_games(local, cloud_games, Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_xbox_title_history_and_array_payloads() {
        let env_json = r#"{"titles":[
            {"titleId":"1805418762","name":"Forza Horizon 5","type":"Game","detail":{"availabilities":[{"productId":"9NNX1VVR3KNQ"}]}},
            {"titleId":"9999","name":"Xbox App","type":"Application"}
        ]}"#;
        let parsed =
            parse_xbox_session_payload(Some("Spartan117"), None, Some("xbl_tok"), Some(env_json))
                .unwrap();
        assert_eq!(parsed.account_label.as_deref(), Some("Spartan117"));
        assert_eq!(parsed.cloud_games.len(), 1);
        assert_eq!(parsed.cloud_games[0].store, StoreKind::Xbox);
        assert_eq!(parsed.cloud_games[0].store_app_id, "9NNX1VVR3KNQ");
        assert_eq!(parsed.cloud_games[0].title, "Forza Horizon 5");

        let arr_json = r#"[{"id":"111","name":"Halo Infinite"}]"#;
        assert_eq!(parse_xbox_games_json(arr_json).unwrap().len(), 1);
    }

    #[test]
    fn extracts_msa_oauth_code_and_parses_xsts_json() {
        let code = extract_oauth_code_from_redirect_url(
            "https://login.live.com/oauth20_desktop.srf?code=M.R3_BAY.abc123&lc=1033",
        );
        assert_eq!(code.as_deref(), Some("M.R3_BAY.abc123"));
        assert!(extract_oauth_code_from_redirect_url("https://www.xbox.com/").is_none());

        let xsts = parse_xsts_response_json(
            r#"{"Token":"xsts_tok","DisplayClaims":{"xui":[{"uhs":"userhash1","xid":"2533274790000001","gtg":"Archivist"}]}}"#,
        )
        .unwrap();
        assert_eq!(xsts.xsts_token, "xsts_tok");
        assert_eq!(xsts.uhs, "userhash1");
        assert_eq!(xsts.xuid, "2533274790000001");
        assert_eq!(xsts.gamertag.as_deref(), Some("Archivist"));
    }

    #[test]
    fn parses_gamepass_sigls_displaycatalog_and_detects_subscription() {
        let sigls_json = r#"[
            {"siglId":"fdd9e2a7-0fee-49f6-ad69-4354098401ff","title":"PC Game Pass"},
            {"id":"9P8LR42PTRGJ"},
            {"id":"9NNM7PKZN3JF"}
        ]"#;
        let ids = parse_gamepass_sigls_json(sigls_json).unwrap();
        assert_eq!(ids, vec!["9P8LR42PTRGJ", "9NNM7PKZN3JF"]);

        let dc_json = r#"{
            "Products": [
                {"ProductId":"9P8LR42PTRGJ","ProductKind":"Game","LocalizedProperties":[{"ProductTitle":"33 Immortals"}]},
                {"ProductId":"9NNM7PKZN3JF","ProductKind":"Game","LocalizedProperties":[{"ProductTitle":"9 Kings"}]},
                {"ProductId":"9DLC00000001","ProductKind":"Consumable","LocalizedProperties":[{"ProductTitle":"Coin Pack"}]}
            ]
        }"#;
        let gp_games = parse_displaycatalog_products_json(dc_json).unwrap();
        assert_eq!(gp_games.len(), 2);
        assert_eq!(gp_games[0].title, "9 Kings");
        assert_eq!(gp_games[1].title, "33 Immortals");

        let coll_json = r#"{"items":[
            {"productId":"CFQ7TTC0KGQ8","productTitle":"PC Game Pass","productKind":"Pass","status":"Active"},
            {"productId":"9CCCC3333DDD","productTitle":"Owned RPG","productKind":"Game"}
        ],"continuationToken":null}"#;
        let (coll_games, has_gp, _) = parse_microsoft_collections_detailed_json(coll_json).unwrap();
        assert!(has_gp);
        assert_eq!(coll_games.len(), 1);
        assert_eq!(coll_games[0].title, "Owned RPG");

        let merged = merge_and_deduplicate_xbox_sources(
            Vec::new(),
            vec![],
            coll_games,
            gp_games,
        );
        assert_eq!(merged.len(), 3);
    }

    #[test]
    fn merges_and_deduplicates_titlehub_collections_and_local_xbox_titles() {
        let th_json = r#"{"titles":[
            {"titleId":"1111","name":"Game One","type":"Game","detail":{"availabilities":[{"productId":"9AAAA1111BBB"}]}},
            {"titleId":"2222","name":"PC Game Two","type":"PCGame"},
            {"titleId":"3333","name":"Xbox Accessories","type":"Application"}
        ]}"#;
        let th_games = parse_xbox_games_json(th_json).unwrap();
        assert_eq!(th_games.len(), 2);

        let coll_json = r#"{"items":[
            {"productId":"9AAAA1111BBB","productTitle":"Game One","productKind":"Game"},
            {"productId":"9CCCC3333DDD","productTitle":"Game Three","productKind":"Game"}
        ],"continuationToken":null}"#;
        let (coll_games, next) = parse_microsoft_collections_json(coll_json).unwrap();
        assert!(next.is_none());
        assert_eq!(coll_games.len(), 2);

        let local = vec![OwnedCloudGame {
            store: StoreKind::Xbox,
            store_app_id: "9AAAA1111BBB".to_owned(),
            title: "Game One".to_owned(),
            platform: Platform::Windows,
        }];
        let merged = merge_and_deduplicate_xbox_games(local, th_games, coll_games);
        assert_eq!(merged.len(), 3);
        assert!(merged.iter().any(|g| g.title == "Game One"));
        assert!(merged.iter().any(|g| g.title == "PC Game Two"));
        assert!(merged.iter().any(|g| g.title == "Game Three"));
    }
}
