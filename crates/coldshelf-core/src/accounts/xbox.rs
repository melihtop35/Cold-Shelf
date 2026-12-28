//! Clean-room Xbox Live MSA OAuth2 -> XBL -> XSTS -> TitleHub + Microsoft Store Collections
//! + PC Game Pass Catalog client.

use crate::accounts::{emit_progress, SyncProgressFn};
use crate::accounts::{StoreAchievement, StoreGameActivity};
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
const EA_PLAY_SIGLS_ID: &str = "1d33fbb9-b895-4732-a8ca-a55c8b99fa2c";
const DISPLAYCATALOG_BATCH_SIZE: usize = 20;
const MAX_DISPLAYCATALOG_WORKERS: usize = 4;

const PC_GAMEPASS_PRODUCT_IDS: &[&str] = &[
    "CFQ7TTC0KGQ8", // PC Game Pass
    "CFQ7TTC0KHS0", // Xbox Game Pass Ultimate
];

fn deserialize_optional_id<'de, D>(deserializer: D) -> std::result::Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Id {
        String(String),
        Number(u64),
    }

    Ok(Option::<Id>::deserialize(deserializer)?.map(|id| match id {
        Id::String(value) => value,
        Id::Number(value) => value.to_string(),
    }))
}

#[derive(Debug, Deserialize)]
struct XboxTitlesEnvelope {
    titles: Vec<XboxTitleRow>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct XboxTitleRow {
    #[serde(default, deserialize_with = "deserialize_optional_id")]
    title_id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_id")]
    id: Option<String>,
    #[serde(default)]
    pfn: Option<String>,
    name: Option<String>,
    title: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_id")]
    modern_title_id: Option<String>,
    #[serde(default, rename = "type")]
    title_type: Option<String>,
    #[serde(default)]
    devices: Option<Vec<String>>,
    #[serde(default)]
    detail: Option<TitleHubDetail>,
    #[serde(default)]
    last_time_played: Option<String>,
    #[serde(default)]
    title_history: Option<XboxPlayedHistory>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct XboxPlayedHistory {
    last_time_played: Option<String>,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XboxPackageIdentity {
    pub store_app_id: String,
    pub package_family_name: String,
}

#[derive(Debug, Default)]
pub struct XboxTitleHistory {
    pub games: Vec<OwnedCloudGame>,
    pub identities: Vec<XboxPackageIdentity>,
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

fn xbox_datetime(raw: Option<&str>) -> Option<u64> {
    let time = chrono::DateTime::parse_from_rfc3339(raw?).ok()?.timestamp();
    u64::try_from(time).ok()
}

fn xbox_find_title(rows: &[XboxTitleRow], store_id: &str) -> Result<Option<(String, Option<u64>)>> {
    let mut matches = Vec::new();
    for row in rows {
        let matches_identity = row.detail.as_ref().is_some_and(|d| d.availabilities.iter()
            .any(|a| a.product_id.as_deref().is_some_and(|id| id.eq_ignore_ascii_case(store_id))))
            || [row.modern_title_id.as_deref(), row.title_id.as_deref(), row.id.as_deref(), row.pfn.as_deref()]
                .into_iter().flatten().any(|id| id.eq_ignore_ascii_case(store_id));
        if matches_identity {
            let title_id = row.title_id.as_deref().filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
                .ok_or_else(|| ColdShelfError::AccountError("Xbox history lacks a numeric title ID".into()))?;
            let last = row.title_history.as_ref().and_then(|history| history.last_time_played.as_deref())
                .or(row.last_time_played.as_deref());
            matches.push((title_id.to_owned(), xbox_datetime(last)));
        }
    }
    if matches.len() > 1 { return Err(ColdShelfError::AccountError("Xbox title identity is ambiguous".into())); }
    Ok(matches.pop())
}

fn xbox_minutes_played(value: &serde_json::Value, xuid: &str) -> Result<Option<u64>> {
    let lists = value.get("statlistscollection").and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("Invalid Xbox statistics response".into()))?;
    let mut found = None;
    for list in lists {
        let stats = list.get("stats").and_then(|v| v.as_array())
            .ok_or_else(|| ColdShelfError::AccountError("Invalid Xbox statistics list".into()))?;
        for stat in stats {
            if stat.get("name").and_then(|v| v.as_str()) != Some("MinutesPlayed") { continue; }
            if stat.get("xuid").and_then(|v| v.as_str()) != Some(xuid) || found.is_some() {
                return Err(ColdShelfError::AccountError("Xbox statistics identity is inconsistent".into()));
            }
            let minutes = stat.get("value").and_then(|v| v.as_str()).and_then(|v| v.parse::<u64>().ok())
                .ok_or_else(|| ColdShelfError::AccountError("Invalid Xbox playtime value".into()))?;
            found = Some(minutes);
        }
    }
    Ok(found)
}

fn xbox_achievement_rows(value: &serde_json::Value) -> Result<Vec<StoreAchievement>> {
    let rows = value.get("achievements").and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("Invalid Xbox achievements response".into()))?;
    rows.iter().map(|row| {
        let id = row.get("id").and_then(|v| v.as_str()).filter(|v| !v.is_empty())
            .ok_or_else(|| ColdShelfError::AccountError("Invalid Xbox achievement ID".into()))?;
        let unlocked = match row.get("progressState").and_then(|v| v.as_str()) {
            Some("Achieved") => true,
            Some("NotStarted" | "InProgress") => false,
            _ => return Err(ColdShelfError::AccountError("Invalid Xbox achievement status".into())),
        };
        Ok(StoreAchievement {
            id: id.to_owned(),
            name: row.get("name").and_then(|v| v.as_str()).map(str::to_owned),
            description: row.get(if unlocked { "description" } else { "lockedDescription" })
                .and_then(|v| v.as_str()).map(str::to_owned),
            unlocked,
            unlocked_at: if unlocked { xbox_datetime(row.get("progression").and_then(|v| v.get("timeUnlocked")).and_then(|v| v.as_str())) } else { None },
        })
    }).collect()
}

pub fn fetch_game_activity(session: &XstsSession, store_id: &str, language: &str) -> Result<StoreGameActivity> {
    if store_id.is_empty() || store_id.len() > 128 || !store_id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-')) {
        return Err(ColdShelfError::AccountError("Invalid Xbox game ID".into()));
    }
    let client = build_http_client()?;
    let xuid = resolve_numeric_xuid(session);
    if xuid.is_empty() || !xuid.bytes().all(|b| b.is_ascii_digit()) || xuid == session.uhs {
        return Err(ColdShelfError::AccountError("Xbox account ID unavailable".into()));
    }
    let authorization = format!("XBL3.0 x={};{}", session.uhs, session.xsts_token);
    let get = |url: &str, query: &[(&str, &str)]| -> Result<(serde_json::Value, Option<String>)> {
        let response = client.get(url).header("Authorization", &authorization)
            .header("x-xbl-contract-version", "2").header("Accept-Language", language)
            .query(query).send().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        if !response.status().is_success() {
            return Err(ColdShelfError::AccountError(format!("Xbox activity request failed: HTTP {}", response.status())));
        }
        let next = response.headers().get("x-continuation-token").and_then(|v| v.to_str().ok())
            .filter(|v| !v.is_empty()).map(str::to_owned);
        let body = response.json().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        Ok((body, next))
    };
    let history = || -> Result<(String, Option<u64>)> {
        let url = format!("https://titlehub.xboxlive.com/users/xuid({xuid})/titles/titlehistory/decoration/detail");
        let mut continuation = String::new();
        let mut seen = HashSet::new();
        let mut found = None;
        for _ in 0..25 {
            let mut query = vec![("maxItems", "1000")];
            if !continuation.is_empty() { query.push(("continuationToken", &continuation)); }
            let (value, header_next) = get(&url, &query)?;
            let rows: Vec<XboxTitleRow> = serde_json::from_value(value.get("titles").cloned()
                .ok_or_else(|| ColdShelfError::AccountError("Invalid Xbox history".into()))?)?;
            if let Some(item) = xbox_find_title(&rows, store_id)? {
                if found.is_some() { return Err(ColdShelfError::AccountError("Xbox title identity is ambiguous".into())); }
                found = Some(item);
            }
            let next = value.get("continuationToken").and_then(|v| v.as_str()).filter(|v| !v.is_empty()).map(str::to_owned).or(header_next);
            match next {
                Some(next) if seen.insert(next.clone()) => continuation = next,
                Some(_) => return Err(ColdShelfError::AccountError("Repeated Xbox history continuation".into())),
                None => return found.ok_or_else(|| ColdShelfError::AccountError("Xbox game not found in play history".into())),
            }
        }
        Err(ColdShelfError::AccountError("Xbox history exceeds page limit".into()))
    };
    let (title_id, last_played) = history()?;
    let playtime_result = (|| -> Result<Option<u64>> {
        let response = client.post("https://userstats.xboxlive.com/batch")
            .header("Authorization", &authorization)
            .header("x-xbl-contract-version", "2")
            .json(&serde_json::json!({
                "arrangebyfield": "xuid",
                "groups": [{"name": "Hero", "titleId": &title_id}],
                "stats": [{"name": "MinutesPlayed", "titleId": &title_id}],
                "xuids": [&xuid]
            }))
            .send().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        if !response.status().is_success() {
            return Err(ColdShelfError::AccountError(format!("Xbox statistics request failed: HTTP {}", response.status())));
        }
        let value = response.json().map_err(|e: reqwest::Error| ColdShelfError::Http(e.without_url().to_string()))?;
        xbox_minutes_played(&value, &xuid)
    })();
    let achievements_result = (|| -> Result<Vec<StoreAchievement>> {
        let url = format!("https://achievements.xboxlive.com/users/xuid({xuid})/achievements");
        let mut continuation = String::new();
        let mut seen = HashSet::new();
        let mut ids = HashSet::new();
        let mut all = Vec::new();
        for _ in 0..25 {
            let mut query = vec![("titleId", title_id.as_str()), ("maxItems", "100")];
            if !continuation.is_empty() { query.push(("continuationToken", &continuation)); }
            let (value, header_next) = get(&url, &query)?;
            if !value.get("pagingInfo").is_some_and(|v| v.is_object()) {
                return Err(ColdShelfError::AccountError("Invalid Xbox achievements pagination".into()));
            }
            if value.get("achievements").and_then(|v| v.as_array()).is_some_and(|rows| rows.iter().any(|row| {
                row.get("titleAssociations").and_then(|v| v.as_array()).is_some_and(|associations|
                    !associations.iter().any(|association| association.get("id").is_some_and(|v|
                        v.as_u64().map(|n| n.to_string()) == Some(title_id.clone()) || v.as_str() == Some(title_id.as_str()))))
            })) {
                return Err(ColdShelfError::AccountError("Xbox returned achievements for a different title".into()));
            }
            for item in xbox_achievement_rows(&value)? {
                if !ids.insert(item.id.clone()) { return Err(ColdShelfError::AccountError("Duplicate Xbox achievement".into())); }
                all.push(item);
            }
            let next = value.get("pagingInfo").and_then(|v| v.get("continuationToken")).and_then(|v| v.as_str()).filter(|v| !v.is_empty()).map(str::to_owned).or(header_next);
            match next {
                Some(next) if seen.insert(next.clone()) => continuation = next,
                Some(_) => return Err(ColdShelfError::AccountError("Repeated Xbox achievements continuation".into())),
                None => return Ok(all),
            }
        }
        Err(ColdShelfError::AccountError("Xbox achievements exceed page limit".into()))
    })();
    let (achievements, achievements_error) = match achievements_result {
        Ok(items) => (Some(items), None),
        Err(e) => (None, Some(e.to_string())),
    };
    let (playtime_minutes, playtime_error) = match playtime_result {
        Ok(value) => (value, None),
        Err(e) => (None, Some(e.to_string())),
    };
    Ok(StoreGameActivity { playtime_minutes, last_played, last_played_error: None, playtime_error, achievements, achievements_error, ..Default::default() })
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
    if parsed.scheme() != "https"
        || parsed.port().is_some()
        || host != "login.live.com"
        || parsed.path() != "/oauth20_desktop.srf"
    {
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
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))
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
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "Xbox MSA token exchange failed: HTTP {}",
            resp.status()
        )));
    }
    resp.json::<MsaTokenResponse>()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))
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
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "Xbox MSA token refresh failed: HTTP {}",
            resp.status()
        )));
    }
    resp.json::<MsaTokenResponse>()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))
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
            .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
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
            .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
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
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "Xbox XSTS authorization ({relying_party}) failed: HTTP {}",
            resp.status()
        )));
    }
    let text = resp.text().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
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

/// Fetches Xbox play history from TitleHub using `maxItems=1000` and continuation tokens.
pub fn fetch_titlehub_games(session: &XstsSession) -> Result<Vec<OwnedCloudGame>> {
    fetch_titlehub_games_with_progress(session, None)
}

/// Fetches TitleHub titles with `maxItems=1000`, continuation pagination, and live progress callbacks.
pub fn fetch_titlehub_games_with_progress(
    session: &XstsSession,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    Ok(fetch_titlehub_history_with_progress(session, progress)?.games)
}

pub fn fetch_titlehub_history_with_progress(
    session: &XstsSession,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<XboxTitleHistory> {
    let client = build_http_client()?;
    let xuid = resolve_numeric_xuid(session);
    let base_candidates = [
        format!("https://titlehub.xboxlive.com/users/xuid({xuid})/titles/titlehistory/decoration/detail,image?maxItems=1000"),
        format!("https://titlehub.xboxlive.com/users/xuid({xuid})/titles/titlehistory/decoration/detail"),
        "https://titlehub.xboxlive.com/users/me/titles/titlehistory/decoration/detail".to_owned(),
    ];

    let mut active_base = base_candidates[0].clone();
    let mut all = Vec::new();
    let mut identities = Vec::new();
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
                    .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
                if r.status().is_success() {
                    active_base = cand.clone();
                    resp_opt = Some(r);
                    break;
                }
                let st = r.status();
                last_err = Some(format!("HTTP {st}"));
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
                .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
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
        let body = resp.text().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        let next_from_body = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| {
                v.get("continuationToken")
                    .and_then(|t| t.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
            });

        let parsed = parse_xbox_history_json(&body)?;
        all.extend(parsed.games);
        identities.extend(parsed.identities);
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
            Some(tok) if !seen_tokens.insert(tok.clone()) => {
                return Err(ColdShelfError::AccountError(
                    "Xbox TitleHub returned a repeated continuation token".to_owned(),
                ));
            }
            Some(_) if page_idx == 25 => {
                return Err(ColdShelfError::AccountError(
                    "Xbox TitleHub exceeded the 25-page limit".to_owned(),
                ));
            }
            Some(tok) => continuation = Some(tok),
            None => break,
        }
    }

    Ok(XboxTitleHistory { games: all, identities })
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
        if status_str == "active"
            && product_id_raw.as_deref().is_some_and(|pid| {
                PC_GAMEPASS_PRODUCT_IDS
                    .iter()
                    .any(|gp| gp.eq_ignore_ascii_case(pid))
            })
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

/// Reports that publisher-scoped Store entitlements are not available to this client.
pub fn fetch_microsoft_collections_detailed(
    _xbl_token: &str,
    _msa_access_token: &str,
    _progress: Option<SyncProgressFn<'_>>,
) -> XboxCollectionsResult {
    XboxCollectionsResult {
        warning: Some("Microsoft Store ownership and Game Pass subscription could not be verified: the Collections API requires authorized publisher access".to_owned()),
        ..XboxCollectionsResult::default()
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
        .ok_or_else(|| ColdShelfError::AccountError("DisplayCatalog response is missing Products".to_owned()))?;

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

fn parse_displaycatalog_chunk(body: &str, requested_ids: &[String]) -> Result<Vec<OwnedCloudGame>> {
    let value: serde_json::Value = serde_json::from_str(body)?;
    let products = value.get("Products").or_else(|| value.get("products"))
        .and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("DisplayCatalog response is missing Products".to_owned()))?;
    let returned: HashSet<String> = products.iter()
        .filter_map(|product| product.get("ProductId").and_then(|id| id.as_str()))
        .map(str::to_ascii_uppercase)
        .collect();
    if requested_ids.iter().any(|id| !returned.contains(&id.to_ascii_uppercase())) {
        return Err(ColdShelfError::AccountError(
            "DisplayCatalog returned an incomplete product batch".to_owned(),
        ));
    }
    parse_displaycatalog_products_json(body)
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
    let max_workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(1, MAX_DISPLAYCATALOG_WORKERS);
    let worker_count = total_chunks.clamp(1, max_workers);
    let (tx, rx) = std::sync::mpsc::channel::<Result<Vec<OwnedCloudGame>>>();

    let fetch_result: Result<()> = std::thread::scope(|s| {
        for _ in 0..worker_count {
            let tx_worker = tx.clone();
            let queue_ref = &queue;
            let client_ref = &client;
            s.spawn(move || loop {
                let next_task = queue_ref.lock().expect("catalog queue lock poisoned").next();
                let Some((_, chunk)) = next_task else {
                    break;
                };
                let csv = chunk.join(",");
                let url = format!(
                    "https://displaycatalog.mp.microsoft.com/v7.0/products?bigIds={}&market=US&languages=en-us&MS-CV=ColdShelf.1",
                    crate::metadata::providers::percent_encode(&csv)
                );
                let result = (|| {
                    let resp = client_ref.get(&url).send()
                        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
                    if !resp.status().is_success() {
                        return Err(ColdShelfError::AccountError(format!(
                            "DisplayCatalog request failed: HTTP {}", resp.status()
                        )));
                    }
                    let body = resp.text().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
                    parse_displaycatalog_chunk(&body, &chunk)
                })();
                if tx_worker.send(result).is_err() {
                    break;
                }
            });
        }
        drop(tx);
        let mut first_error = None;
        let mut done_chunk = 0;
        for result in rx {
            done_chunk += 1;
            match result {
                Ok(items) => {
                    let mut guard = resolved.lock().expect("catalog results lock poisoned");
                    for game in items {
                        guard.entry(game.store_app_id.clone()).or_insert(game);
                    }
                }
                Err(error) => {
                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                }
            }
            let count = resolved.lock().expect("catalog results lock poisoned").len();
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
        match first_error {
            Some(error) => Err(error),
            None if done_chunk != total_chunks => Err(ColdShelfError::AccountError(
                "DisplayCatalog did not complete all requests".to_owned(),
            )),
            None => Ok(()),
        }
    });
    fetch_result?;

    Ok(resolved
        .into_inner()
        .expect("catalog results lock poisoned")
        .into_values()
        .collect())
}

/// Fetches the public US PC Game Pass catalog; this does not verify account access.
pub fn fetch_pc_gamepass_catalog_games(
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    let client = build_http_client()?;
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    for sigl in [PC_GAMEPASS_SIGLS_ID, EA_PLAY_SIGLS_ID] {
        let url = format!(
            "https://catalog.gamepass.com/sigls/v2?id={sigl}&language=en-us&market=US"
        );
        let resp = client
            .get(&url)
            .send()
            .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        if !resp.status().is_success() {
            return Err(ColdShelfError::AccountError(format!(
                "Game Pass catalog request failed: HTTP {}",
                resp.status()
            )));
        }
        let body = resp.text().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        let feed_ids = parse_gamepass_sigls_json(&body)?;
        if feed_ids.is_empty() {
            return Err(ColdShelfError::AccountError(format!(
                "Game Pass catalog {sigl} returned no products"
            )));
        }
        for id in feed_ids {
            if seen.insert(id.clone()) {
                ids.push(id);
            }
        }
    }
    let games = resolve_displaycatalog_products(&ids, progress)?;
    if games.is_empty() {
        return Err(ColdShelfError::AccountError(
            "Game Pass catalog contained no resolved games".to_owned(),
        ));
    }
    Ok(games)
}

fn map_xbox_rows(rows: Vec<XboxTitleRow>) -> XboxTitleHistory {
    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    let mut identities: BTreeMap<String, Option<String>> = BTreeMap::new();
    for r in rows {
        let keep = r.title_type.as_deref().is_none_or(|t| {
            !matches!(
                t.trim().to_ascii_lowercase().as_str(),
                "application" | "app" | "system" | "dlc"
            )
        });
        let is_pc = r.devices.as_ref().is_none_or(|devices| {
            devices.iter().any(|device| device.eq_ignore_ascii_case("PC"))
        });
        if !keep || !is_pc {
            continue;
        }
        let pfn = r.pfn.clone().map(|p| p.trim().to_owned())
            .filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')));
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
            .or_else(|| r.id.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()))
            .or_else(|| r.pfn.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()))
        else {
            continue;
        };
        if let Some(pfn) = pfn {
            identities.entry(id.clone()).and_modify(|existing| {
                if existing.as_ref().is_some_and(|value| !value.eq_ignore_ascii_case(&pfn)) {
                    *existing = None;
                }
            }).or_insert(Some(pfn));
        }
        let title = r
            .name
            .or(r.title)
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
    XboxTitleHistory {
        games: out,
        identities: identities.into_iter().filter_map(|(store_app_id, package_family_name)| {
            package_family_name.map(|package_family_name| XboxPackageIdentity { store_app_id, package_family_name })
        }).collect(),
    }
}

/// Parses Xbox title history (`{"titles": [...]}`) or array JSON captured from TitleHub/Webview.
pub fn parse_xbox_games_json(raw_json: &str) -> Result<Vec<OwnedCloudGame>> {
    Ok(parse_xbox_history_json(raw_json)?.games)
}

pub fn parse_xbox_history_json(raw_json: &str) -> Result<XboxTitleHistory> {
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return Ok(XboxTitleHistory::default());
    }
    let value: serde_json::Value = serde_json::from_str(trimmed)?;
    if value.is_array() {
        let rows: Vec<XboxTitleRow> = serde_json::from_value(value)?;
        return Ok(map_xbox_rows(rows));
    }
    let env: XboxTitlesEnvelope = serde_json::from_value(value)?;
    Ok(map_xbox_rows(env.titles))
}

fn valid_store_product_id(id: &str) -> bool {
    id.len() == 12 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn xbox_search_ids(body: &str, title: &str) -> Result<Vec<String>> {
    let json: serde_json::Value = serde_json::from_str(body)?;
    let groups = json.get("Results").and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("Microsoft catalog search returned an invalid response".into()))?;
    let mut ids = std::collections::BTreeSet::new();
    for group in groups {
        let products = group.get("Products").and_then(|v| v.as_array())
            .ok_or_else(|| ColdShelfError::AccountError("Microsoft catalog search returned an invalid product group".into()))?;
        for product in products {
            if product.get("Title").and_then(|v| v.as_str()).is_some_and(|candidate| candidate.trim().eq_ignore_ascii_case(title.trim())) {
                let id = product.get("ProductId").and_then(|v| v.as_str()).filter(|id| valid_store_product_id(id))
                    .ok_or_else(|| ColdShelfError::AccountError("Microsoft catalog returned an invalid product ID".into()))?;
                ids.insert(id.to_ascii_uppercase());
            }
        }
    }
    if ids.len() > 50 {
        return Err(ColdShelfError::AccountError("Microsoft catalog returned too many exact title matches".into()));
    }
    Ok(ids.into_iter().collect())
}

fn xbox_match_catalog_products(body: &str, ids: &[String], title: &str, pfn: &str) -> Result<Vec<String>> {
    let json: serde_json::Value = serde_json::from_str(body)?;
    let products = json.get("Products").and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("Microsoft catalog returned invalid product details".into()))?;
    let mut returned = HashSet::new();
    let mut matches = HashSet::new();
    for product in products {
        let id = product.get("ProductId").and_then(|v| v.as_str()).filter(|id| valid_store_product_id(id))
            .ok_or_else(|| ColdShelfError::AccountError("Microsoft catalog returned an invalid product ID".into()))?
            .to_ascii_uppercase();
        if !ids.contains(&id) || !returned.insert(id.clone()) {
            return Err(ColdShelfError::AccountError("Microsoft catalog returned unexpected product details".into()));
        }
        let product_title = product.get("LocalizedProperties").and_then(|v| v.as_array()).and_then(|v| v.first())
            .and_then(|v| v.get("ProductTitle")).and_then(|v| v.as_str());
        let family = product.get("Properties").and_then(|v| v.get("PackageFamilyName")).and_then(|v| v.as_str());
        let game = product.get("ProductKind").and_then(|v| v.as_str()).is_some_and(|kind| kind.eq_ignore_ascii_case("Game"));
        if game && product_title.is_some_and(|t| t.trim().eq_ignore_ascii_case(title.trim()))
            && family.is_some_and(|f| f.trim().eq_ignore_ascii_case(pfn.trim())) {
            matches.insert(id);
        }
    }
    if returned.len() != ids.len() {
        return Err(ColdShelfError::AccountError("Microsoft catalog returned incomplete product details".into()));
    }
    Ok(matches.into_iter().collect())
}

/// Resolves only an exact title and package-family match. Missing or ambiguous matches stay unresolved.
pub fn resolve_store_product_for_package(title: &str, pfn: &str) -> Result<Option<String>> {
    if title.trim().is_empty() || pfn.trim().is_empty() {
        return Err(ColdShelfError::AccountError("Xbox title or package family is missing".into()));
    }
    let client = build_http_client()?;
    let search = client.get("https://displaycatalog.mp.microsoft.com/v7.0/productFamilies/autosuggest")
        .query(&[("market", "US"), ("languages", "en-US"), ("query", title), ("productFamilyNames", "Games")])
        .send().and_then(|response| response.error_for_status()).and_then(|response| response.text())
        .map_err(|error| ColdShelfError::Http(error.without_url().to_string()))?;
    let ids = xbox_search_ids(&search, title)?;
    if ids.is_empty() {
        return Ok(None);
    }
    let mut matches = Vec::new();
    for batch in ids.chunks(DISPLAYCATALOG_BATCH_SIZE) {
        let details = client.get("https://displaycatalog.mp.microsoft.com/v7.0/products")
            .query(&[("bigIds", batch.join(",")), ("market", "US".into()), ("languages", "en-US".into())])
            .send().and_then(|response| response.error_for_status()).and_then(|response| response.text())
            .map_err(|error| ColdShelfError::Http(error.without_url().to_string()))?;
        matches.extend(xbox_match_catalog_products(&details, batch, title, pfn)?);
    }
    Ok(if matches.len() == 1 { matches.pop() } else { None })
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
    fn playtime_distinguishes_missing_zero_and_invalid_statistics() {
        let value = serde_json::json!({"statlistscollection":[{"stats":[{"name":"MinutesPlayed","xuid":"123","value":"0"}]}]});
        assert_eq!(xbox_minutes_played(&value, "123").unwrap(), Some(0));
        assert!(xbox_minutes_played(&value, "456").is_err());
        assert_eq!(xbox_minutes_played(&serde_json::json!({"statlistscollection":[{"stats":[]}]}), "123").unwrap(), None);
        assert!(xbox_minutes_played(&serde_json::json!({}), "123").is_err());
        assert!(xbox_minutes_played(&serde_json::json!({"statlistscollection":[{"stats":[{"name":"MinutesPlayed","xuid":"123","value":"-1"}]}]}), "123").is_err());
    }

    #[test]
    fn activity_matches_store_product_to_numeric_title_without_name_guessing() {
        let rows: Vec<XboxTitleRow> = serde_json::from_value(serde_json::json!([
            {"titleId": 123, "name":"Test","titleHistory":{"lastTimePlayed":"2023-11-14T22:13:20Z"},
             "detail":{"availabilities":[{"productId":"OTHER"},{"productId":"9ABC12345678"}]}}
        ])).unwrap();
        assert_eq!(xbox_find_title(&rows, "9ABC12345678").unwrap(), Some(("123".into(), Some(1700000000))));
        assert_eq!(xbox_find_title(&rows, "Test").unwrap(), None);
        let duplicate: Vec<XboxTitleRow> = serde_json::from_value(serde_json::json!([
            {"titleId":123,"detail":{"availabilities":[{"productId":"9ABC12345678"}]}},
            {"titleId":456,"detail":{"availabilities":[{"productId":"9ABC12345678"}]}}
        ])).unwrap();
        assert!(xbox_find_title(&duplicate, "9ABC12345678").is_err());
    }

    #[test]
    fn activity_parses_achievement_states_without_assuming_missing_values() {
        let value = serde_json::json!({"achievements":[
            {"id":"1","name":"First","description":"Done","progressState":"Achieved","progression":{"timeUnlocked":"2023-11-14T22:13:20Z"}},
            {"id":"2","lockedDescription":"Keep going","progressState":"InProgress"}
        ]});
        let rows = xbox_achievement_rows(&value).unwrap();
        assert_eq!(rows[0].unlocked_at, Some(1700000000));
        assert_eq!(rows[1].description.as_deref(), Some("Keep going"));
        assert!(!rows[1].unlocked);
        assert!(xbox_achievement_rows(&serde_json::json!({"achievements":[{"id":"3"}]})).is_err());
        assert!(xbox_achievement_rows(&serde_json::json!({})).is_err());
    }

    #[test]
    #[ignore = "queries the live Microsoft catalog"]
    fn xbox_live_package_product_resolution() {
        let title = std::env::var("COLDSHELF_TEST_XBOX_TITLE").expect("Set COLDSHELF_TEST_XBOX_TITLE");
        let pfn = std::env::var("COLDSHELF_TEST_XBOX_PFN").expect("Set COLDSHELF_TEST_XBOX_PFN");
        let expected = std::env::var("COLDSHELF_TEST_XBOX_PRODUCT_ID").expect("Set COLDSHELF_TEST_XBOX_PRODUCT_ID");
        assert_eq!(resolve_store_product_for_package(&title, &pfn).unwrap(), Some(expected));
    }

    #[test]
    fn history_preserves_unambiguous_package_family_for_each_selected_id() {
        let history = parse_xbox_history_json(r#"{"titles":[
            {"titleId":"123","name":"Example","devices":["PC"],"pfn":"Studio.Game_pub"},
            {"titleId":"456","name":"Ambiguous","devices":["PC"],"pfn":"Studio.One_pub"},
            {"titleId":"456","name":"Ambiguous","devices":["PC"],"pfn":"Studio.Two_pub"},
            {"titleId":"789","name":"Console","devices":["XboxSeries"],"pfn":"Studio.Console_pub"}
        ]}"#).unwrap();
        assert_eq!(history.identities, vec![XboxPackageIdentity {
            store_app_id: "123".into(), package_family_name: "Studio.Game_pub".into()
        }]);
    }

    #[test]
    fn catalog_matching_requires_exact_title_and_package_and_complete_results() {
        let ids = xbox_search_ids(r#"{"Results":[{"Products":[
            {"ProductId":"9AAAA1111BBB","Title":"Example for Windows"},
            {"ProductId":"9CCCC2222DDD","Title":"Example for Windows"},
            {"ProductId":"9EEEE3333FFF","Title":"Example for Windows + Launcher"}
        ]}]}"#, "Example for Windows").unwrap();
        assert_eq!(ids.len(), 2);
        let details = r#"{"Products":[
          {"ProductId":"9AAAA1111BBB","ProductKind":"Game","LocalizedProperties":[{"ProductTitle":"Example for Windows"}],"Properties":{"PackageFamilyName":"Studio.Game_pub"}},
          {"ProductId":"9CCCC2222DDD","ProductKind":"Game","LocalizedProperties":[{"ProductTitle":"Example for Windows"}],"Properties":{"PackageFamilyName":"Studio.Other_pub"}}
        ]}"#;
        assert_eq!(xbox_match_catalog_products(details, &ids, "Example for Windows", "studio.game_PUB").unwrap(), vec!["9AAAA1111BBB"]);
        assert!(xbox_match_catalog_products(details, &ids, "Example for Windows", "missing_pub").unwrap().is_empty());
        assert!(xbox_match_catalog_products(r#"{"Products":[]}"#, &ids, "Example for Windows", "Studio.Game_pub").is_err());
        let ambiguous = details.replace("Studio.Other_pub", "Studio.Game_pub");
        assert_eq!(xbox_match_catalog_products(&ambiguous, &ids, "Example for Windows", "Studio.Game_pub").unwrap().len(), 2);
    }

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
    fn parses_title_history_with_multiple_identifiers() {
        let games = parse_xbox_games_json(
            r#"{"titles":[
                {"id":"legacy-id","titleId":"1805418762","titleId":1805418762,"modernTitleId":"modern-id","pfn":"package","name":"Forza","title":"Other"},
                {"id":"fallback-id","pfn":"fallback-package","title":"Halo"}
            ]}"#,
        )
        .unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].store_app_id, "modern-id");
        assert_eq!(games[0].title, "Forza");
        assert_eq!(games[1].store_app_id, "fallback-id");
        assert_eq!(games[1].title, "Halo");
    }

    #[test]
    fn title_history_excludes_console_only_games_and_apps() {
        let games = parse_xbox_games_json(r#"{"titles":[
            {"pfn":"pc.game","name":"PC game","type":"Game","devices":["PC"]},
            {"pfn":"both.game","name":"Both","type":"Game","devices":["XboxOne","PC"]},
            {"titleId":"123","name":"Console only","type":"Game","devices":["XboxSeries"]},
            {"pfn":"app","name":"App","type":"Application","devices":["PC"]}
        ]}"#).unwrap();
        assert_eq!(games.len(), 2);
        assert!(games.iter().any(|game| game.store_app_id == "pc.game"));
        assert!(games.iter().any(|game| game.store_app_id == "both.game"));
    }

    #[test]
    fn malformed_title_history_is_not_treated_as_an_empty_library() {
        assert!(parse_xbox_games_json(r#"{"error":"unavailable"}"#).is_err());
        assert!(parse_xbox_games_json(r#"{"titles":[]}"#).unwrap().is_empty());
    }

    #[test]
    fn malformed_displaycatalog_is_not_treated_as_empty() {
        assert!(parse_displaycatalog_products_json(r#"{"error":"unavailable"}"#).is_err());
        assert!(parse_displaycatalog_products_json(r#"{"Products":[]}"#).unwrap().is_empty());
        assert!(parse_displaycatalog_chunk(
            r#"{"Products":[{"ProductId":"one","ProductKind":"Game"}]}"#,
            &["one".to_owned(), "two".to_owned()],
        ).is_err());
    }

    #[test]
    fn game_pass_detection_requires_active_pc_eligible_subscription() {
        for (id, status, expected) in [
            ("CFQ7TTC0KGQ8", "Active", true),
            ("CFQ7TTC0KHS0", "Active", true),
            ("CFQ7TTC0K6L8", "Active", false),
            ("CFQ7TTC0KGQ8", "Expired", false),
            ("CFQ7TTC0KGQ8", "", false),
            ("OTHERPASS", "Active", false),
        ] {
            let body = serde_json::json!({"items": [{
                "productId": id, "productKind": "Pass", "status": status
            }]}).to_string();
            let (_, has_pc_pass, _) = parse_microsoft_collections_detailed_json(&body).unwrap();
            assert_eq!(has_pc_pass, expected, "{id} {status}");
        }
    }

    #[test]
    fn collections_unavailable_is_reported_as_unknown_not_success() {
        let result = fetch_microsoft_collections_detailed("", "", None);
        assert!(result.warning.is_some());
        assert!(!result.has_game_pass);
        assert!(result.games.is_empty());
    }

    #[test]
    fn extracts_msa_oauth_code_and_parses_xsts_json() {
        let code = extract_oauth_code_from_redirect_url(
            "https://login.live.com/oauth20_desktop.srf?code=M.R3_BAY.abc123&lc=1033",
        );
        assert_eq!(code.as_deref(), Some("M.R3_BAY.abc123"));
        assert!(extract_oauth_code_from_redirect_url("https://www.xbox.com/").is_none());
        assert!(extract_oauth_code_from_redirect_url("http://login.live.com/oauth20_desktop.srf?code=x").is_none());
        assert!(extract_oauth_code_from_redirect_url("https://login.live.com/other/oauth20_desktop.srf?code=x").is_none());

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
