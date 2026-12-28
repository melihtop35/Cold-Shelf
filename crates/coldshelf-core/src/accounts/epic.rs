//! Clean-room Epic Games OAuth2 authorization code exchange, paginated library-service client,
//! and Catalog API metadata/DLC/Fab filtering.

use crate::accounts::{emit_progress, sanitize_account_error, SyncProgressFn};
use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::error::Error as StdError;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const EPIC_MAX_JSON_BYTES: usize = 64 * 1024 * 1024;
const EPIC_MAX_TOKEN_BYTES: usize = 4 * 1024 * 1024;
const EPIC_BODY_TOTAL_DEADLINE: Duration = Duration::from_secs(120);
const EPIC_RETRY_DELAYS: &[Duration] = &[Duration::from_millis(400), Duration::from_millis(1000)];

fn strip_url_clause(raw: &str) -> &str {
    raw.split(" for url (").next().unwrap_or(raw)
}

fn format_epic_reqwest_error_parts(
    context: &str,
    is_timeout: bool,
    is_connect: bool,
    base_msg: &str,
    source: Option<&(dyn StdError + 'static)>,
) -> ColdShelfError {
    if is_timeout {
        return ColdShelfError::Http(format!("{context}: request timed out"));
    }
    let clean_base = sanitize_account_error(strip_url_clause(base_msg));
    if is_connect {
        let mut msg = format!("{context}: connection failed ({clean_base})");
        if let Some(src) = source {
            let src_text = sanitize_account_error(strip_url_clause(&src.to_string()));
            if !src_text.is_empty() {
                msg.push_str(&format!(": {src_text}"));
            }
        }
        return ColdShelfError::Http(msg);
    }
    let mut msg = format!("{context}: {clean_base}");
    if let Some(src) = source {
        let src_text = sanitize_account_error(strip_url_clause(&src.to_string()));
        if !src_text.is_empty() && !msg.contains(&src_text) {
            msg.push_str(&format!(" ({src_text})"));
        }
    }
    ColdShelfError::Http(msg)
}

fn format_epic_reqwest_error(context: &str, err: reqwest::Error) -> ColdShelfError {
    let safe = err.without_url();
    format_epic_reqwest_error_parts(
        context,
        safe.is_timeout(),
        safe.is_connect(),
        &safe.to_string(),
        StdError::source(&safe),
    )
}

fn format_epic_reqwest_error_ref(context: &str, err: &reqwest::Error) -> ColdShelfError {
    format_epic_reqwest_error_parts(
        context,
        err.is_timeout(),
        err.is_connect(),
        &err.to_string(),
        StdError::source(err),
    )
}

fn read_response_text_bounded(
    resp: &mut reqwest::blocking::Response,
    max_bytes: usize,
    max_total: Duration,
    context: &str,
) -> Result<String> {
    let started = Instant::now();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        if started.elapsed() >= max_total {
            return Err(ColdShelfError::Http(format!(
                "{context}: timed out after {}s while reading response body",
                max_total.as_secs()
            )));
        }
        match resp.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if buf.len().saturating_add(n) > max_bytes {
                    return Err(ColdShelfError::Http(format!(
                        "{context}: response exceeded {} bytes",
                        max_bytes
                    )));
                }
                buf.extend_from_slice(&chunk[..n]);
            }
            Err(err) => {
                if err.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                if err.kind() == std::io::ErrorKind::TimedOut {
                    return Err(ColdShelfError::Http(format!(
                        "{context}: timed out while reading response body"
                    )));
                }
                if let Some(req_err) = err
                    .get_ref()
                    .and_then(|inner| inner.downcast_ref::<reqwest::Error>())
                {
                    if req_err.is_timeout() {
                        return Err(ColdShelfError::Http(format!(
                            "{context}: timed out while reading response body"
                        )));
                    }
                    return Err(format_epic_reqwest_error_ref(
                        &format!("{context} body"),
                        req_err,
                    ));
                }
                return Err(ColdShelfError::Http(format!(
                    "{context}: failed while reading response body ({})",
                    sanitize_account_error(&err.to_string())
                )));
            }
        }
    }
    String::from_utf8(buf).map_err(|err| {
        ColdShelfError::Http(format!("{context}: invalid UTF-8 response body ({err})"))
    })
}

fn is_transient_http_status(status: reqwest::StatusCode) -> bool {
    matches!(status.as_u16(), 429 | 500 | 502 | 503 | 504)
}

fn send_epic_get_text_with_backoff<F>(
    mut build_request: F,
    context: &str,
    max_bytes: usize,
    max_total: Duration,
    retry_delays: &[Duration],
) -> Result<String>
where
    F: FnMut() -> reqwest::blocking::RequestBuilder,
{
    for attempt in 0..=retry_delays.len() {
        let send_res = build_request().send();
        let mut resp = match send_res {
            Ok(resp) => resp,
            Err(err) => {
                let mapped = format_epic_reqwest_error(context, err);
                if attempt < retry_delays.len() {
                    std::thread::sleep(retry_delays[attempt]);
                    continue;
                }
                return Err(mapped);
            }
        };

        let status = resp.status();
        if !status.is_success() {
            if is_transient_http_status(status) && attempt < retry_delays.len() {
                std::thread::sleep(retry_delays[attempt]);
                continue;
            }
            return Err(ColdShelfError::AccountError(format!(
                "{context} failed: HTTP {status}"
            )));
        }

        match read_response_text_bounded(&mut resp, max_bytes, max_total, context) {
            Ok(body) => return Ok(body),
            Err(err) => {
                if attempt < retry_delays.len() {
                    std::thread::sleep(retry_delays[attempt]);
                    continue;
                }
                return Err(err);
            }
        }
    }
    unreachable!("retry loop always returns on final attempt")
}

fn send_epic_get_text<F>(build_request: F, context: &str) -> Result<String>
where
    F: FnMut() -> reqwest::blocking::RequestBuilder,
{
    send_epic_get_text_with_backoff(
        build_request,
        context,
        EPIC_MAX_JSON_BYTES,
        EPIC_BODY_TOTAL_DEADLINE,
        EPIC_RETRY_DELAYS,
    )
}

const EPIC_AUTH_HEADER: &str =
    "MzRhMDJjZjhmNDQxNGUyOWIxNTkyMTg3NmRhMzZmOWE6ZGFhZmJjY2M3Mzc3NDUwMzlkZmZlNTNkOTRmYzc2Y2Y=";
const CATALOG_BATCH_SIZE: usize = 40;
const MAX_CATALOG_WORKERS: usize = 4;
const MAX_LAST_PLAYED_BYTES: u64 = 1024 * 1024;
const TOKEN_ENDPOINT: &str = "https://account-public-service-prod03.ol.epicgames.com/account/api/oauth/token";
const ACHIEVEMENT_ENDPOINT: &str = "https://launcher.store.epicgames.com/graphql";
const LAUNCHER_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) EpicGamesLauncher";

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
    artifact_id: Option<String>,
    catalog_item_id: Option<String>,
    namespace: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpicLibraryItemsResponse {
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
    artifact_id: Option<String>,
    sandbox_name: Option<String>,
    record_type: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    sandbox_type: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    product_id: Option<String>,
    #[serde(default)]
    metadata: Option<EpicRecordMeta>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpicRecordMeta {
    title: Option<String>,
    display_name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpicCategory {
    pub path: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpicCatalogItem {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub item_type: Option<String>,
    #[serde(default)]
    pub categories: Vec<EpicCategory>,
    #[serde(default)]
    pub main_game_item: Option<serde_json::Value>,
}

#[derive(Debug, Clone)]
struct EpicLibraryCandidate {
    namespace: String,
    catalog_item_id: String,
    app_name: Option<String>,
    artifact_id: Option<String>,
    launch_identity_conflict: bool,
    sandbox_name: String,
    metadata_title: Option<String>,
    asset_display_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct EpicLibraryPage {
    pub games: Vec<OwnedCloudGame>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpicLaunchTarget {
    pub store_app_id: String,
    pub namespace: String,
    pub catalog_item_id: String,
    pub artifact_id: String,
}

fn parse_playtime(body: &str, account_id: &str, artifact_id: &str) -> Result<Option<u64>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Row {
        account_id: String,
        artifact_id: String,
        total_time: u64,
    }
    let rows: Vec<Row> = serde_json::from_str(body)?;
    if rows.iter().any(|row| row.account_id != account_id) {
        return Err(ColdShelfError::AccountError("Epic playtime account mismatch".into()));
    }
    let matching: Vec<_> = rows.iter().filter(|row| row.artifact_id == artifact_id).collect();
    if matching.len() > 1 {
        return Err(ColdShelfError::AccountError("Epic playtime identity is ambiguous".into()));
    }
    Ok(matching.first().map(|row| row.total_time / 60))
}

fn read_launcher_last_played(roots: &[PathBuf], account_id: &str, target: &EpicLaunchTarget) -> Result<Option<u64>> {
    if [account_id, &target.namespace, &target.catalog_item_id, &target.artifact_id]
        .iter().any(|part| part.is_empty() || part.contains(':')) {
        return Err(ColdShelfError::AccountError("Invalid Epic launcher activity identity".into()));
    }
    let key = format!("{}:{}:{}", target.namespace, target.catalog_item_id, target.artifact_id);
    for root in roots {
        let file = match std::fs::File::open(root.join("last-played.json")) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(ColdShelfError::AccountError(format!("Epic launcher last-played file could not be opened: {error}"))),
        };
        let mut bytes = Vec::new();
        file.take(MAX_LAST_PLAYED_BYTES + 1).read_to_end(&mut bytes)
            .map_err(|error| ColdShelfError::AccountError(format!("Epic launcher last-played file could not be read: {error}")))?;
        if bytes.len() as u64 > MAX_LAST_PLAYED_BYTES {
            return Err(ColdShelfError::AccountError("Epic launcher last-played file exceeds the size limit".into()));
        }
        let value: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|_| ColdShelfError::AccountError("Invalid Epic launcher last-played JSON".into()))?;
        let accounts = value.as_object()
            .ok_or_else(|| ColdShelfError::AccountError("Invalid Epic launcher last-played account map".into()))?;
        let Some(account) = accounts.get(account_id) else { continue; };
        let games = account.as_object()
            .ok_or_else(|| ColdShelfError::AccountError("Invalid Epic launcher last-played game map".into()))?;
        let Some(value) = games.get(&key) else { continue; };
        let timestamp = value.as_str().and_then(|raw| chrono::DateTime::parse_from_rfc3339(raw).ok())
            .and_then(|date| u64::try_from(date.timestamp()).ok()).filter(|date| *date > 0)
            .ok_or_else(|| ColdShelfError::AccountError("Invalid Epic launcher last-played timestamp".into()))?;
        return Ok(Some(timestamp));
    }
    Ok(None)
}

fn epic_achievement_schema(value: &serde_json::Value) -> Result<(&str, &[serde_json::Value])> {
    if value.get("errors").and_then(|v| v.as_array()).is_some_and(|v| !v.is_empty()) {
        return Err(ColdShelfError::AccountError("Epic achievement query returned errors".into()));
    }
    let record = value.pointer("/data/Achievement/productAchievementsRecordBySandbox")
        .and_then(|v| v.as_object())
        .ok_or_else(|| ColdShelfError::AccountError("Epic achievement schema unavailable".into()))?;
    if record.get("productId").is_some_and(serde_json::Value::is_null)
        && record.get("achievements").is_some_and(serde_json::Value::is_null) {
        return Err(ColdShelfError::AccountError("Epic returned no achievement data for this game's sandbox; Epic Games Store achievements may not be supported for this game".into()));
    }
    let product = record.get("productId").and_then(|v| v.as_str()).filter(|v| !v.is_empty())
        .ok_or_else(|| ColdShelfError::AccountError("Epic achievement product ID unavailable".into()))?;
    let rows = record.get("achievements").and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("Invalid Epic achievement schema".into()))?;
    Ok((product, rows))
}

fn epic_achievements(schema: &serde_json::Value, progress: &serde_json::Value, account_id: &str, sandbox_id: &str) -> Result<Vec<crate::accounts::StoreAchievement>> {
    let (_, definitions) = epic_achievement_schema(schema)?;
    if progress.get("errors").and_then(|v| v.as_array()).is_some_and(|v| !v.is_empty()) {
        return Err(ColdShelfError::AccountError("Epic achievement progress query returned errors".into()));
    }
    let records = progress.pointer("/data/PlayerAchievement/playerAchievementGameRecordsBySandbox/records")
        .and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("Epic achievement progress unavailable".into()))?;
    if records.len() != 1 {
        return Err(ColdShelfError::AccountError("Epic achievement progress record is missing or ambiguous".into()));
    }
    let total_unlocked = records[0].get("totalUnlocked").and_then(|v| v.as_u64())
        .ok_or_else(|| ColdShelfError::AccountError("Epic achievement unlock total unavailable".into()))?;
    let states = records[0].get("playerAchievements").and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("Epic achievement progress unavailable".into()))?;
    let mut by_id = HashMap::new();
    let mut unlocked_count = 0u64;
    for row in states {
        let state = row.get("playerAchievement").ok_or_else(|| ColdShelfError::AccountError("Invalid Epic achievement progress".into()))?;
        if state.get("epicAccountId").and_then(|v| v.as_str()) != Some(account_id)
            || state.get("sandboxId").and_then(|v| v.as_str()) != Some(sandbox_id) {
            return Err(ColdShelfError::AccountError("Epic achievement progress identity mismatch".into()));
        }
        let id = state.get("achievementName").and_then(|v| v.as_str()).filter(|v| !v.is_empty())
            .ok_or_else(|| ColdShelfError::AccountError("Invalid Epic achievement ID".into()))?;
        let unlocked = state.get("unlocked").and_then(|v| v.as_bool())
            .ok_or_else(|| ColdShelfError::AccountError("Invalid Epic achievement status".into()))?;
        unlocked_count += u64::from(unlocked);
        if by_id.insert(id, state).is_some() {
            return Err(ColdShelfError::AccountError("Duplicate Epic achievement progress".into()));
        }
    }
    if unlocked_count != total_unlocked {
        return Err(ColdShelfError::AccountError("Incomplete Epic achievement progress".into()));
    }
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for row in definitions {
        let definition = row.get("achievement").ok_or_else(|| ColdShelfError::AccountError("Invalid Epic achievement".into()))?;
        let id = definition.get("name").and_then(|v| v.as_str()).filter(|v| !v.is_empty())
            .ok_or_else(|| ColdShelfError::AccountError("Invalid Epic achievement ID".into()))?;
        if !seen.insert(id) {
            return Err(ColdShelfError::AccountError("Duplicate Epic achievement".into()));
        }
        let state = by_id.remove(id);
        // Epic omits locked entries; only infer locked after verifying the complete unlock total.
        let unlocked = state.and_then(|v| v.get("unlocked")).and_then(|v| v.as_bool()) == Some(true);
        let unlocked_at = if unlocked {
            state.and_then(|v| v.get("unlockDate")).and_then(|v| v.as_str())
                .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
                .and_then(|v| u64::try_from(v.timestamp()).ok())
        } else { None };
        result.push(crate::accounts::StoreAchievement {
            id: id.to_owned(),
            name: definition.get("unlockedDisplayName").and_then(|v| v.as_str()).map(str::to_owned),
            description: definition.get("unlockedDescription").and_then(|v| v.as_str()).map(str::to_owned),
            unlocked,
            unlocked_at,
        });
    }
    if !by_id.is_empty() {
        return Err(ColdShelfError::AccountError("Inconsistent Epic achievement progress".into()));
    }
    Ok(result)
}

fn query_achievements(
    client: &reqwest::blocking::Client,
    endpoint: &str,
    payload: &serde_json::Value,
    language: &str,
    access_token: &mut String,
    refresh: &mut impl FnMut() -> Result<String>,
) -> Result<serde_json::Value> {
    for attempt in 0..2 {
        let mut response = client.post(endpoint)
            .header(reqwest::header::AUTHORIZATION, format!("bearer {access_token}"))
            .header(reqwest::header::USER_AGENT, LAUNCHER_USER_AGENT)
            .header(reqwest::header::ACCEPT, "application/json")
            .header(reqwest::header::ACCEPT_LANGUAGE, language)
            .json(payload)
            .send()
            .map_err(|e| format_epic_reqwest_error("Epic achievement request", e))?;
        if attempt == 0 && matches!(response.status(), reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN) {
            *access_token = refresh()?;
            continue;
        }
        if !response.status().is_success() {
            return Err(ColdShelfError::AccountError(format!("Epic achievement request failed: HTTP {}", response.status())));
        }
        let body = read_response_text_bounded(
            &mut response,
            16 * 1024 * 1024,
            Duration::from_secs(60),
            "Epic achievement request",
        )?;
        return serde_json::from_str(&body).map_err(|err| {
            ColdShelfError::AccountError(format!(
                "Epic achievement request returned invalid JSON: {err}"
            ))
        });
    }
    unreachable!("the second achievement request returns its result")
}

pub fn fetch_game_activity(access_token: &str, account_id: &str, target: &EpicLaunchTarget, language: &str, mut refresh: impl FnMut() -> Result<String>) -> Result<crate::accounts::StoreGameActivity> {
    let artifact_id = target.artifact_id.as_str();
    let namespace = target.namespace.as_str();
    if account_id.is_empty() || account_id.len() > 128 || !account_id.bytes().all(|b| b.is_ascii_alphanumeric())
        || artifact_id.is_empty() || namespace.is_empty() {
        return Err(ColdShelfError::AccountError("Invalid Epic activity identity".into()));
    }
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none()).build()
        .map_err(|e| format_epic_reqwest_error("Epic activity HTTP client", e))?;
    let url = format!("https://library-service.live.use1a.on.epicgames.com/library/api/public/playtime/account/{account_id}/all");
    let playtime = (|| -> Result<Option<u64>> {
        let mut response = client.get(url).bearer_auth(access_token).send()
            .map_err(|e| format_epic_reqwest_error("Epic playtime request", e))?;
        if !response.status().is_success() {
            return Err(ColdShelfError::AccountError(format!("Epic playtime request failed: HTTP {}", response.status())));
        }
        let body = read_response_text_bounded(
            &mut response,
            16 * 1024 * 1024,
            Duration::from_secs(60),
            "Epic playtime request",
        )?;
        parse_playtime(&body, account_id, artifact_id)
    })();
    let mut achievement_token = access_token.to_owned();
    let achievements = (|| -> Result<Vec<crate::accounts::StoreAchievement>> {
        let mut query = |query: &str, variables: serde_json::Value| -> Result<serde_json::Value> {
            query_achievements(&client, ACHIEVEMENT_ENDPOINT,
                &serde_json::json!({"query": query, "variables": variables}),
                language, &mut achievement_token, &mut refresh)
        };
        let schema = query(
            "query Achievement($SandboxId: String!, $Locale: String!) { Achievement { productAchievementsRecordBySandbox(sandboxId: $SandboxId, locale: $Locale) { productId achievements { achievement { name unlockedDisplayName unlockedDescription } } } } }",
            serde_json::json!({"SandboxId": namespace, "Locale": language}),
        )?;
        let (_, rows) = epic_achievement_schema(&schema)?;
        if rows.is_empty() { return Ok(Vec::new()); }
        let progress = query(
            "query PlayerAchievement($epicAccountId: String!, $sandboxId: String!) { PlayerAchievement { playerAchievementGameRecordsBySandbox(epicAccountId: $epicAccountId, sandboxId: $sandboxId) { records { totalUnlocked playerAchievements { playerAchievement { sandboxId epicAccountId achievementName unlocked unlockDate } } } } } }",
            serde_json::json!({"epicAccountId": account_id, "sandboxId": namespace}),
        )?;
        epic_achievements(&schema, &progress, account_id, namespace)
    })();
    let last_played = read_launcher_last_played(&crate::stores::epic::EpicAdapter::default_v2_data_roots(), account_id, target);
    let (playtime_minutes, playtime_error) = match playtime { Ok(value) => (value, None), Err(e) => (None, Some(e.to_string())) };
    let (last_played, last_played_error) = match last_played { Ok(value) => (value, None), Err(e) => (None, Some(e.to_string())) };
    let (achievements, achievements_error) = match achievements { Ok(value) => (Some(value), None), Err(e) => (None, Some(e.to_string())) };
    Ok(crate::accounts::StoreGameActivity {
        playtime_minutes,
        last_played,
        last_played_error,
        playtime_error,
        achievements,
        achievements_error,
        ..Default::default()
    })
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
        return serde_json::from_str::<EpicRedirectCodeBody>(trimmed)
            .ok()?
            .authorization_code
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
    }
    if trimmed.chars().all(|c| !c.is_whitespace()) {
        return Some(trimmed.to_owned());
    }
    None
}

/// Exchanges an Epic authorization code for OAuth2 tokens.
pub fn exchange_code(authorization_code: &str) -> Result<EpicTokenResponse> {
    let clean_code = extract_authorization_code_from_json(authorization_code).ok_or_else(|| {
        ColdShelfError::AccountError("Invalid Epic authorization code".to_owned())
    })?;

    request_tokens(TOKEN_ENDPOINT, "authorization_code", "code", &clean_code, "exchange")
}

pub fn refresh_access_token(refresh_token: &str) -> Result<EpicTokenResponse> {
    request_tokens(TOKEN_ENDPOINT, "refresh_token", "refresh_token", refresh_token, "refresh")
}

fn request_tokens(endpoint: &str, grant_type: &str, credential_key: &str, credential: &str, operation: &str) -> Result<EpicTokenResponse> {
    let context = format!("Epic token {operation}");
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| format_epic_reqwest_error(&context, e))?;

    let mut resp = client
        .post(endpoint)
        .header("Authorization", format!("Basic {EPIC_AUTH_HEADER}"))
        .form(&[
            ("grant_type", grant_type),
            (credential_key, credential),
            // The launcher GraphQL endpoint requires EG1 rather than the default opaque token.
            ("token_type", "eg1"),
        ])
        .send()
        .map_err(|e| format_epic_reqwest_error(&context, e))?;

    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "{context} failed: HTTP {}",
            resp.status()
        )));
    }
    let body = read_response_text_bounded(
        &mut resp,
        EPIC_MAX_TOKEN_BYTES,
        Duration::from_secs(60),
        &context,
    )?;
    serde_json::from_str::<EpicTokenResponse>(&body).map_err(|err| {
        ColdShelfError::AccountError(format!("{context} returned invalid JSON: {err}"))
    })
}

fn looks_like_hex_uuid(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.len() >= 24 && trimmed.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

fn is_hex32(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.len() == 32 && trimmed.chars().all(|c| c.is_ascii_hexdigit())
}

fn is_excluded_epic_sandbox_or_namespace(ns: &str, sandbox: &str) -> bool {
    let ns_low = ns.trim().to_ascii_lowercase();
    let sb_low = sandbox.trim().to_ascii_lowercase();
    ns_low == "ue"
        || ns_low == "fab"
        || sb_low == "ue"
        || sb_low == "fab"
        || sb_low.starts_with("fab-")
}

fn is_excluded_record_type(rt: &str) -> bool {
    matches!(
        rt.trim().to_ascii_uppercase().as_str(),
        "ADD_ON"
            | "DLC"
            | "DIGITAL_EXTRA"
            | "CONSUMABLE"
            | "MOD"
            | "ENGINE"
            | "PLUGIN"
            | "ASSET"
            | "SUBSCRIPTION"
    )
}

fn is_generic_sandbox_label(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || looks_like_hex_uuid(trimmed) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "live" | "production" | "staging" | "dev" | "default" | "qa" | "test"
    ) || lower.ends_with(" production")
        || lower.ends_with(" live")
        || lower.ends_with(" staging")
}

/// Fetches Epic Games user `displayName` from the Account Public Service when omitted in token payload.
pub fn fetch_account_display_name(access_token: &str, account_id: &str) -> Option<String> {
    let id = account_id.trim();
    if id.is_empty() {
        return None;
    }
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(12))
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

fn parse_library_items_page_candidates(
    body: &str,
) -> Result<(Vec<EpicLibraryCandidate>, Option<String>)> {
    let parsed: EpicLibraryItemsResponse = serde_json::from_str(body)?;
    let next_cursor = parsed
        .response_metadata
        .and_then(|m| m.next_cursor)
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    let mut candidates = Vec::new();
    for rec in parsed.records {
        let ns = rec.namespace.as_deref().unwrap_or("").trim().to_owned();
        let sandbox = rec.sandbox_name.as_deref().unwrap_or("").trim().to_owned();
        if is_excluded_epic_sandbox_or_namespace(&ns, &sandbox) {
            continue;
        }
        if let Some(rt) = rec.record_type.as_deref() {
            if is_excluded_record_type(rt) {
                continue;
            }
        }
        let app_name = rec
            .app_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let explicit_catalog_item_id = rec
            .catalog_item_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let artifact_id = launcher_artifact_id(
            rec.artifact_id.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            app_name.as_deref(),
            &ns,
            explicit_catalog_item_id.as_deref(),
        );
        let catalog_item_id = explicit_catalog_item_id
            .or_else(|| app_name.clone())
            .unwrap_or_default();
        if catalog_item_id.is_empty() && app_name.is_none() {
            continue;
        }
        let metadata_title = rec.metadata.as_ref().and_then(|m| {
            m.title
                .as_deref()
                .or(m.display_name.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
        });
        candidates.push(EpicLibraryCandidate {
            namespace: ns,
            catalog_item_id,
            app_name,
            artifact_id,
            launch_identity_conflict: false,
            sandbox_name: sandbox,
            metadata_title,
            asset_display_name: None,
        });
    }

    Ok((candidates, next_cursor))
}

fn resolve_candidate_title(
    catalog_title: Option<&str>,
    cand: &EpicLibraryCandidate,
    store_app_id: &str,
) -> String {
    catalog_title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| cand.metadata_title.clone())
        .or_else(|| cand.asset_display_name.clone())
        .or_else(|| {
            if !is_generic_sandbox_label(&cand.sandbox_name) {
                Some(cand.sandbox_name.clone())
            } else {
                None
            }
        })
        .unwrap_or_else(|| store_app_id.to_owned())
}

/// Parses one page from Epic's `library-service.live.use1a.on.epicgames.com/library/api/public/items`.
pub fn parse_library_items_page_json(body: &str) -> Result<EpicLibraryPage> {
    let (candidates, next_cursor) = parse_library_items_page_candidates(body)?;
    let mut games = Vec::with_capacity(candidates.len());
    for cand in candidates {
        let store_app_id = cand
            .app_name
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| cand.catalog_item_id.clone());
        if store_app_id.is_empty() {
            continue;
        }
        let title = resolve_candidate_title(None, &cand, &store_app_id);
        games.push(OwnedCloudGame {
            store: StoreKind::Epic,
            store_app_id,
            title,
            platform: Platform::current(),
        });
    }
    Ok(EpicLibraryPage { games, next_cursor })
}

/// Parses Epic launcher assets JSON array into `OwnedCloudGame` entries (filtering `ue`/`fab` assets).
pub fn parse_assets_json(body: &str) -> Result<Vec<OwnedCloudGame>> {
    let rows: Vec<EpicAssetRow> = serde_json::from_str(body)?;
    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    for row in rows {
        let ns = row.namespace.as_deref().unwrap_or("");
        if is_excluded_epic_sandbox_or_namespace(ns, "") {
            continue;
        }
        let Some(app_id) = row
            .app_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                row.catalog_item_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .map(ToOwned::to_owned)
        else {
            continue;
        };
        let title = row
            .display_name
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| app_id.clone());
        by_id
            .entry(app_id.clone())
            .and_modify(|existing| {
                if existing.title == existing.store_app_id && title != app_id {
                    existing.title = title.clone();
                }
            })
            .or_insert(OwnedCloudGame {
                store: StoreKind::Epic,
                store_app_id: app_id,
                title,
                platform: Platform::current(),
            });
    }
    let mut games: Vec<OwnedCloudGame> = by_id.into_values().collect();
    games.sort_by_key(|g| g.title.to_lowercase());
    Ok(games)
}

fn parse_assets_rows_filtered(body: &str) -> Result<Vec<EpicAssetRow>> {
    let rows: Vec<EpicAssetRow> = serde_json::from_str(body)?;
    Ok(rows
        .into_iter()
        .filter(|row| {
            let ns = row.namespace.as_deref().unwrap_or("");
            !is_excluded_epic_sandbox_or_namespace(ns, "")
        })
        .collect())
}

/// Parses `catalog-public-service-prod06.ol.epicgames.com/catalog/api/shared/namespace/{ns}/bulk/items`
/// JSON object keyed by `catalogItemId`.
pub fn parse_catalog_bulk_items_json(body: &str) -> Result<HashMap<String, EpicCatalogItem>> {
    let map: HashMap<String, Option<EpicCatalogItem>> = serde_json::from_str(body)?;
    let mut out = HashMap::with_capacity(map.len());
    for (k, v) in map {
        if let Some(item) = v {
            out.insert(k, item);
        }
    }
    Ok(out)
}

/// Excludes known DLC/add-ons and tools; unknown catalog categories remain eligible.
pub fn is_catalog_item_base_game(item: &EpicCatalogItem) -> bool {
    if let Some(main_id) = item
        .main_game_item
        .as_ref()
        .and_then(|main| main.get("id"))
        .and_then(|id| id.as_str())
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        if item.id.as_deref().map(str::trim) != Some(main_id) {
            return false;
        }
    }
    if let Some(ref item_type) = item.item_type {
        if matches!(
            item_type.trim().to_ascii_uppercase().as_str(),
            "ADD_ON" | "DLC" | "CONSUMABLE" | "DIGITAL_EXTRA" | "SUBSCRIPTION"
        ) {
            return false;
        }
    }

    for cat in &item.categories {
        let p = cat.path.trim().to_ascii_lowercase();
        if p.is_empty() {
            continue;
        }
        let is_excluded_path = p.split('/').any(|part| {
            matches!(
                part,
                "addons"
                    | "dlc"
                    | "engines"
                    | "plugins"
                    | "assets"
                    | "digitalextras"
                    | "soundtracks"
                    | "mods"
                    | "editors"
                    | "fab"
                    | "unreal"
                    | "marketplace"
            )
        });
        if is_excluded_path {
            return false;
        }
    }

    true
}

fn fetch_catalog_bulk_map(
    client: &reqwest::blocking::Client,
    access_token: &str,
    candidates: &[EpicLibraryCandidate],
    progress: Option<SyncProgressFn<'_>>,
) -> Result<HashMap<(String, String), EpicCatalogItem>> {
    let mut ids_by_ns: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut seen_pair: HashSet<(String, String)> = HashSet::new();

    for c in candidates {
        let ns = c.namespace.trim();
        let cid = c.catalog_item_id.trim();
        if ns.is_empty() || cid.is_empty() || !is_hex32(cid) {
            continue;
        }
        let key = (ns.to_ascii_lowercase(), cid.to_owned());
        if seen_pair.insert(key) {
            ids_by_ns
                .entry(ns.to_owned())
                .or_default()
                .push(cid.to_owned());
        }
    }

    let mut tasks: Vec<(String, Vec<String>)> = Vec::new();
    for (ns, ids) in ids_by_ns {
        for chunk in ids.chunks(CATALOG_BATCH_SIZE) {
            tasks.push((ns.clone(), chunk.to_vec()));
        }
    }
    if tasks.is_empty() {
        return Ok(HashMap::new());
    }

    let total_batches = tasks.len();
    let queue = Mutex::new(tasks.into_iter());
    let max_workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(1, MAX_CATALOG_WORKERS);
    let worker_count = total_batches.clamp(1, max_workers);
    let (tx, rx) = std::sync::mpsc::channel();
    let mut results = HashMap::new();

    std::thread::scope(|s| -> Result<()> {
        for _ in 0..worker_count {
            let tx_worker = tx.clone();
            let queue_ref = &queue;
            let client_ref = client;
            s.spawn(move || loop {
                let next_task = {
                    let Ok(mut guard) = queue_ref.lock() else {
                        break;
                    };
                    guard.next()
                };
                let Some((ns, chunk)) = next_task else {
                    break;
                };

                let url = format!(
                    "https://catalog-public-service-prod06.ol.epicgames.com/catalog/api/shared/namespace/{ns}/bulk/items"
                );
                let mut query: Vec<(&str, &str)> = Vec::with_capacity(chunk.len() + 4);
                for id in &chunk {
                    query.push(("id", id.as_str()));
                }
                query.push(("includeDLCDetails", "true"));
                query.push(("includeMainGameDetails", "true"));
                query.push(("country", "US"));
                query.push(("locale", "en-US"));

                let result: Result<(String, HashMap<String, EpicCatalogItem>)> = (|| {
                    let body = send_epic_get_text(
                        || {
                            client_ref
                                .get(&url)
                                .query(&query)
                                .bearer_auth(access_token)
                        },
                        "Epic catalog request",
                    )?;
                    let parsed = parse_catalog_bulk_items_json(&body)?;
                    Ok((ns.to_ascii_lowercase(), parsed))
                })();

                if tx_worker.send(result).is_err() {
                    break;
                }
            });
        }
        drop(tx);
        let mut completed = 0;
        for result in rx {
            let (ns, parsed) = result?;
            for (cid, item) in parsed {
                let key_id = item
                    .id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(cid.as_str())
                    .to_owned();
                results.insert((ns.clone(), key_id), item);
            }
            completed += 1;
            if completed == 1 || completed % 5 == 0 || completed == total_batches {
                emit_progress(
                    progress,
                    StoreKind::Epic,
                    "resolving_metadata",
                    results.len(),
                    Some(candidates.len()),
                    Some(completed as u32),
                    Some(format!(
                        "Resolving catalog metadata ({completed}/{total_batches})"
                    )),
                );
            }
        }
        if completed != total_batches {
            return Err(ColdShelfError::AccountError(
                "Epic catalog requests did not complete".to_owned(),
            ));
        }
        Ok(())
    })?;

    Ok(results)
}

fn finalize_epic_candidates(
    candidates: Vec<EpicLibraryCandidate>,
    catalog_map: &HashMap<(String, String), EpicCatalogItem>,
) -> Vec<OwnedCloudGame> {
    let mut by_app_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();

    for cand in candidates {
        let ns_low = cand.namespace.trim().to_ascii_lowercase();
        let cat_item = catalog_map.get(&(ns_low.clone(), cand.catalog_item_id.clone()));
        if let Some(cat) = cat_item {
            if !is_catalog_item_base_game(cat) {
                continue;
            }
        }
        let store_app_id = cand
            .app_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(cand.catalog_item_id.as_str())
            .to_owned();
        if store_app_id.is_empty() {
            continue;
        }
        let cat_title = cat_item.and_then(|c| c.title.as_deref());
        let title = resolve_candidate_title(cat_title, &cand, &store_app_id);

        let game = OwnedCloudGame {
            store: StoreKind::Epic,
            store_app_id: store_app_id.clone(),
            title,
            platform: Platform::current(),
        };
        by_app_id
            .entry(store_app_id)
            .and_modify(|existing| {
                if (existing.title == existing.store_app_id
                    || is_generic_sandbox_label(&existing.title))
                    && !is_generic_sandbox_label(&game.title)
                {
                    existing.title = game.title.clone();
                }
            })
            .or_insert(game);
    }

    let mut games: Vec<OwnedCloudGame> = by_app_id.into_values().collect();
    games.sort_by_key(|g| g.title.to_lowercase());
    games
}

fn next_library_cursor(
    next: Option<String>,
    seen: &mut HashSet<String>,
    page: u32,
) -> Result<Option<String>> {
    let Some(next) = next else {
        return Ok(None);
    };
    if !seen.insert(next.clone()) {
        return Err(ColdShelfError::AccountError(format!(
            "Epic library pagination repeated a cursor on page {page}"
        )));
    }
    if page == 200 {
        return Err(ColdShelfError::AccountError(
            "Epic library pagination exceeded 200 pages".to_owned(),
        ));
    }
    Ok(Some(next))
}

/// Fetches ALL owned Epic Games base games using `nextCursor` pagination + Windows assets + Catalog filtering.
pub fn fetch_owned_games(access_token: &str) -> Result<Vec<OwnedCloudGame>> {
    fetch_owned_games_with_progress(access_token, None)
}

/// Fetches ALL owned Epic Games base games with real-time per-page `AccountSyncProgress` callbacks.
pub fn fetch_owned_games_with_progress(
    access_token: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    fetch_owned_games_and_targets_with_progress(access_token, progress).map(|(games, _)| games)
}

/// Fetches owned games and their unambiguous Epic launcher identifiers together.
pub fn fetch_owned_games_and_targets_with_progress(
    access_token: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<(Vec<OwnedCloudGame>, Vec<EpicLaunchTarget>)> {
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| format_epic_reqwest_error("Epic HTTP client", e))?;

    let mut candidates_by_key: BTreeMap<(String, String), EpicLibraryCandidate> = BTreeMap::new();
    let mut cursor: Option<String> = None;
    let mut seen_cursors: HashSet<String> = HashSet::new();
    for page_idx in 1..=200u32 {
        let context = format!("Epic library-service page {page_idx}");
        let body = send_epic_get_text(
            || {
                let mut req = client
                    .get("https://library-service.live.use1a.on.epicgames.com/library/api/public/items")
                    .query(&[("includeMetadata", "true")])
                    .bearer_auth(access_token);
                if let Some(ref c) = cursor {
                    req = req.query(&[("cursor", c.as_str())]);
                }
                req
            },
            &context,
        )?;
        let (page_candidates, next_cursor) = parse_library_items_page_candidates(&body)?;
        for c in page_candidates {
            let key = (
                c.namespace.to_ascii_lowercase(),
                if !c.catalog_item_id.is_empty() {
                    c.catalog_item_id.clone()
                } else {
                    c.app_name.clone().unwrap_or_default()
                },
            );
            candidates_by_key
                .entry(key)
                .and_modify(|existing| {
                    if existing.app_name.is_some() && c.app_name.is_some() && existing.app_name != c.app_name {
                        existing.launch_identity_conflict = true;
                    }
                    if existing.artifact_id.is_some() && c.artifact_id.is_some() && existing.artifact_id != c.artifact_id {
                        existing.launch_identity_conflict = true;
                    }
                    if existing.app_name.is_none() && c.app_name.is_some() {
                        existing.app_name = c.app_name.clone();
                    }
                    if existing.artifact_id.is_none() {
                        existing.artifact_id = c.artifact_id.clone();
                    }
                    if existing.metadata_title.is_none() && c.metadata_title.is_some() {
                        existing.metadata_title = c.metadata_title.clone();
                    }
                })
                .or_insert(c);
        }

        emit_progress(
            progress,
            StoreKind::Epic,
            "fetching_pages",
            candidates_by_key.len(),
            None,
            Some(page_idx),
            Some(format!(
                "Fetched page {page_idx} ({} raw records)",
                candidates_by_key.len()
            )),
        );

        match next_library_cursor(next_cursor, &mut seen_cursors, page_idx)? {
            Some(next) => cursor = Some(next),
            None => break,
        }
    }

    // Merge Windows launcher assets to enrich `app_name` and Windows-only titles before Catalog filtering.
    let body = send_epic_get_text(
        || {
            client
                .get("https://launcher-public-service-prod06.ol.epicgames.com/launcher/api/public/assets/Windows")
                .bearer_auth(access_token)
        },
        "Epic launcher assets",
    )?;
    for row in parse_assets_rows_filtered(&body)? {
        let ns = row.namespace.unwrap_or_default().trim().to_owned();
        let app_name = row
            .app_name
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let explicit_artifact_id = row.artifact_id.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        let explicit_catalog_item_id = row
            .catalog_item_id
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let artifact_id = launcher_artifact_id(
            explicit_artifact_id.as_deref(),
            app_name.as_deref(),
            &ns,
            explicit_catalog_item_id.as_deref(),
        );
        let catalog_item_id = explicit_catalog_item_id
            .or_else(|| app_name.clone())
            .unwrap_or_default();
        if catalog_item_id.is_empty() && app_name.is_none() {
            continue;
        }
        let display_name = row
            .display_name
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let key = (ns.to_ascii_lowercase(), catalog_item_id.clone());
        candidates_by_key
            .entry(key)
            .and_modify(|existing| {
                if existing.app_name.is_some() && app_name.is_some() && existing.app_name != app_name {
                    existing.launch_identity_conflict = true;
                }
                if existing.artifact_id.is_some() && artifact_id.is_some() && existing.artifact_id != artifact_id {
                    existing.launch_identity_conflict = true;
                }
                if existing.app_name.is_none() && app_name.is_some() {
                    existing.app_name = app_name.clone();
                }
                if existing.artifact_id.is_none() {
                    existing.artifact_id = artifact_id.clone();
                }
                if existing.asset_display_name.is_none() && display_name.is_some() {
                    existing.asset_display_name = display_name.clone();
                }
            })
            .or_insert(EpicLibraryCandidate {
                namespace: ns,
                catalog_item_id,
                app_name,
                artifact_id,
                launch_identity_conflict: false,
                sandbox_name: String::new(),
                metadata_title: None,
                asset_display_name: display_name,
            });
    }

    let candidates: Vec<EpicLibraryCandidate> = candidates_by_key.into_values().collect();
    let catalog_map = fetch_catalog_bulk_map(&client, access_token, &candidates, progress)?;
    let games = finalize_epic_candidates(candidates.clone(), &catalog_map);
    let targets = launch_targets_for_games(&candidates, &games);

    emit_progress(
        progress,
        StoreKind::Epic,
        "merging_catalog",
        games.len(),
        Some(games.len()),
        None,
        None,
    );
    Ok((games, targets))
}

fn launcher_artifact_id(
    artifact_id: Option<&str>,
    app_name: Option<&str>,
    namespace: &str,
    catalog_item_id: Option<&str>,
) -> Option<String> {
    artifact_id
        .or_else(|| {
            // Launcher library appName is an application identifier, not the artifact's display name.
            if namespace.is_empty() || catalog_item_id.is_none() {
                None
            } else {
                app_name
            }
        })
        .map(str::to_owned)
}

fn launch_targets_for_games(
    candidates: &[EpicLibraryCandidate],
    games: &[OwnedCloudGame],
) -> Vec<EpicLaunchTarget> {
    let game_ids: HashSet<&str> = games.iter().map(|game| game.store_app_id.as_str()).collect();
    let mut targets: BTreeMap<String, Option<EpicLaunchTarget>> = BTreeMap::new();
    for candidate in candidates {
        let app_id = candidate.app_name.as_deref().unwrap_or(&candidate.catalog_item_id);
        if !game_ids.contains(app_id) {
            continue;
        }
        let target = candidate.artifact_id.as_deref().filter(|artifact| {
            !candidate.launch_identity_conflict
                && !candidate.namespace.is_empty()
                && !candidate.catalog_item_id.is_empty()
                && candidate.catalog_item_id != *artifact
                && candidate.catalog_item_id != app_id
        }).map(|artifact| EpicLaunchTarget {
                store_app_id: app_id.to_owned(),
                namespace: candidate.namespace.clone(),
                catalog_item_id: candidate.catalog_item_id.clone(),
                artifact_id: artifact.to_owned(),
            });
        targets
            .entry(app_id.to_owned())
            .and_modify(|existing| {
                if *existing != target {
                    *existing = None;
                }
            })
            .or_insert(target);
    }
    targets.into_values().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_last_played_requires_exact_account_and_game_and_never_writes() {
        let directory = tempfile::tempdir().unwrap();
        let roots = vec![directory.path().join("missing"), directory.path().to_owned()];
        let target = EpicLaunchTarget {
            store_app_id: "store-id".into(), namespace: "sandbox".into(),
            catalog_item_id: "catalog".into(), artifact_id: "artifact".into(),
        };
        assert_eq!(read_launcher_last_played(&roots, "account", &target).unwrap(), None);
        let path = directory.path().join("last-played.json");
        let bytes = br#"{"account":{"sandbox:catalog:artifact":"2023-11-14T22:13:20Z"}}"#;
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(read_launcher_last_played(&roots, "account", &target).unwrap(), Some(1700000000));
        assert_eq!(read_launcher_last_played(&roots, "other-account", &target).unwrap(), None);
        for different in [
            EpicLaunchTarget { namespace: "other".into(), ..target.clone() },
            EpicLaunchTarget { catalog_item_id: "other".into(), ..target.clone() },
            EpicLaunchTarget { artifact_id: "other".into(), ..target.clone() },
        ] {
            assert_eq!(read_launcher_last_played(&roots, "account", &different).unwrap(), None);
        }
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }

    #[test]
    fn launcher_last_played_rejects_malformed_and_oversized_records() {
        let directory = tempfile::tempdir().unwrap();
        let roots = vec![directory.path().to_owned()];
        let path = directory.path().join("last-played.json");
        let target = EpicLaunchTarget {
            store_app_id: "store-id".into(), namespace: "sandbox".into(),
            catalog_item_id: "catalog".into(), artifact_id: "artifact".into(),
        };
        for body in [
            "{",
            "[]",
            r#"{"account":[]}"#,
            r#"{"account":{"sandbox:catalog:artifact":null}}"#,
            r#"{"account":{"sandbox:catalog:artifact":1700000000}}"#,
            r#"{"account":{"sandbox:catalog:artifact":"not-a-date"}}"#,
            r#"{"account":{"sandbox:catalog:artifact":"1969-12-31T23:59:59Z"}}"#,
        ] {
            std::fs::write(&path, body).unwrap();
            assert!(read_launcher_last_played(&roots, "account", &target).is_err());
        }
        std::fs::write(&path, vec![b' '; (MAX_LAST_PLAYED_BYTES + 1) as usize]).unwrap();
        assert!(read_launcher_last_played(&roots, "account", &target).unwrap_err().to_string().contains("size limit"));
        let ambiguous = EpicLaunchTarget { catalog_item_id: "catalog:artifact".into(), ..target };
        assert!(read_launcher_last_played(&roots, "account", &ambiguous).unwrap_err().to_string().contains("identity"));
    }

    #[test]
    fn token_exchange_and_refresh_request_eg1_and_surface_http_errors() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::time::{Duration, Instant};

        for (grant, key, status) in [
            ("authorization_code", "code", 200),
            ("refresh_token", "refresh_token", 200),
            ("refresh_token", "refresh_token", 400),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let endpoint = format!("http://{}/token", listener.local_addr().unwrap());
            let server = std::thread::spawn(move || {
                let start = Instant::now();
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(start.elapsed() < Duration::from_secs(5), "token request timed out");
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("test server failed: {error}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut bytes = Vec::new();
                let mut byte = [0];
                while !bytes.ends_with(b"\r\n\r\n") {
                    stream.read_exact(&mut byte).unwrap();
                    bytes.push(byte[0]);
                }
                let headers = String::from_utf8(bytes).unwrap().to_ascii_lowercase();
                assert!(headers.contains("content-type: application/x-www-form-urlencoded\r\n"));
                assert!(headers.contains(&format!("authorization: basic {}\r\n", EPIC_AUTH_HEADER.to_ascii_lowercase())));
                let length: usize = headers.lines().find_map(|line| line.strip_prefix("content-length: ")).unwrap().parse().unwrap();
                let mut body = vec![0; length];
                stream.read_exact(&mut body).unwrap();
                assert_eq!(String::from_utf8(body).unwrap(), format!("grant_type={grant}&{key}=test%2B%26credential&token_type=eg1"));
                let response = if status == 200 {
                    r#"{"access_token":"eg1~test","refresh_token":"rotated","account_id":"test-account"}"#
                } else {
                    "private-response-body"
                };
                write!(stream, "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
            });
            let result = request_tokens(&endpoint, grant, key, "test+&credential", "test");
            server.join().unwrap();
            if status == 200 {
                let token = result.unwrap();
                assert_eq!(token.access_token, "eg1~test");
                assert_eq!(token.refresh_token.as_deref(), Some("rotated"));
                assert_eq!(token.account_id.as_deref(), Some("test-account"));
            } else {
                let error = result.unwrap_err().to_string();
                assert!(error.contains("400"));
                assert!(!error.contains("private-response-body"));
                assert!(!error.contains("credential"));
            }
        }
    }

    #[test]
    fn achievement_requests_use_launcher_headers_and_retry_auth_only_once() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::time::Duration;

        for (statuses, refresh_fails) in [
            (vec![200], false),
            (vec![401, 200], false),
            (vec![403, 200], false),
            (vec![403, 403], false),
            (vec![500], false),
            (vec![401], true),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let endpoint = format!("http://{}/graphql", listener.local_addr().unwrap());
            let responses = statuses.clone();
            let server = std::thread::spawn(move || {
                for (index, status) in responses.into_iter().enumerate() {
                    let start = std::time::Instant::now();
                    let mut stream = loop {
                        match listener.accept() {
                            Ok((stream, _)) => break stream,
                            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                                assert!(start.elapsed() < Duration::from_secs(5), "request timed out");
                                std::thread::sleep(Duration::from_millis(5));
                            }
                            Err(error) => panic!("test server failed: {error}"),
                        }
                    };
                    stream.set_nonblocking(false).unwrap();
                    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                    let mut bytes = Vec::new();
                    let mut byte = [0];
                    while !bytes.ends_with(b"\r\n\r\n") {
                        stream.read_exact(&mut byte).unwrap();
                        bytes.push(byte[0]);
                    }
                    let headers = String::from_utf8(bytes).unwrap().to_ascii_lowercase();
                    assert!(headers.contains(&format!("user-agent: {}", LAUNCHER_USER_AGENT.to_ascii_lowercase())));
                    assert!(headers.contains("accept: application/json\r\n"));
                    assert!(headers.contains("accept-language: tr-tr\r\n"));
                    let token = if index == 0 { "initial" } else { "renewed" };
                    assert!(headers.contains(&format!("authorization: bearer {token}\r\n")));
                    let length: usize = headers.lines().find_map(|line| line.strip_prefix("content-length: ")).unwrap().parse().unwrap();
                    let mut body = vec![0; length];
                    stream.read_exact(&mut body).unwrap();
                    assert_eq!(serde_json::from_slice::<serde_json::Value>(&body).unwrap(), serde_json::json!({"query":"test"}));
                    write!(stream, "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}").unwrap();
                }
            });
            let client = reqwest::blocking::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build().unwrap();
            let mut token = "initial".to_owned();
            let mut renewals = 0;
            let result = query_achievements(&client, &endpoint, &serde_json::json!({"query":"test"}), "tr-TR", &mut token, &mut || {
                renewals += 1;
                if refresh_fails {
                    return Err(ColdShelfError::AccountError("test refresh failed".into()));
                }
                Ok("renewed".to_owned())
            });
            server.join().unwrap();
            assert_eq!(renewals, usize::from(statuses.len() == 2 || refresh_fails));
            assert_eq!(result.is_ok(), statuses.last() == Some(&200));
            if let Err(error) = result {
                if refresh_fails {
                    assert!(error.to_string().contains("test refresh failed"));
                } else {
                    assert!(error.to_string().contains(&statuses.last().unwrap().to_string()));
                }
            }
        }
    }

    #[test]
    fn achievements_accept_sparse_progress_only_with_verified_unlock_total() {
        let schema = serde_json::json!({"data":{"Achievement":{"productAchievementsRecordBySandbox":{
            "productId":"product","achievements":[{"achievement":{"name":"first","unlockedDisplayName":"First"}},{"achievement":{"name":"second"}}]
        }}}});
        let progress = serde_json::json!({"data":{"PlayerAchievement":{"playerAchievementGameRecordsBySandbox":{"records":[{
            "totalUnlocked":1,"playerAchievements":[
                {"playerAchievement":{"achievementName":"first","epicAccountId":"account","sandboxId":"sandbox","unlocked":true,"unlockDate":"2023-11-14T22:13:20Z"}}
            ]
        }]}}}});
        let items = epic_achievements(&schema, &progress, "account", "sandbox").unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].unlocked_at, Some(1700000000));
        assert!(!items[1].unlocked);
        assert!(items[1].unlocked_at.is_none());
        assert!(epic_achievements(&schema, &progress, "other-account", "sandbox").is_err());
        assert!(epic_achievements(&schema, &progress, "account", "other-sandbox").is_err());

        let path = "/data/PlayerAchievement/playerAchievementGameRecordsBySandbox/records/0";
        for invalid in [serde_json::Value::Null, serde_json::json!(0), serde_json::json!(2)] {
            let mut incomplete = progress.clone();
            incomplete.pointer_mut(path).unwrap()["totalUnlocked"] = invalid;
            assert!(epic_achievements(&schema, &incomplete, "account", "sandbox").is_err());
        }
        let mut zero = progress.clone();
        let record = zero.pointer_mut(path).unwrap();
        record["totalUnlocked"] = serde_json::json!(0);
        record["playerAchievements"] = serde_json::json!([]);
        let items = epic_achievements(&schema, &zero, "account", "sandbox").unwrap();
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|item| !item.unlocked));

        let mut duplicate = progress.clone();
        let rows = duplicate.pointer_mut(path).unwrap()["playerAchievements"].as_array_mut().unwrap();
        rows.push(rows[0].clone());
        duplicate.pointer_mut(path).unwrap()["totalUnlocked"] = serde_json::json!(2);
        assert!(epic_achievements(&schema, &duplicate, "account", "sandbox").is_err());

        for field in ["achievementName", "unlocked"] {
            let mut invalid = progress.clone();
            let state = &mut invalid.pointer_mut(path).unwrap()["playerAchievements"][0]["playerAchievement"];
            state[field] = if field == "achievementName" { serde_json::json!("unknown") } else { serde_json::Value::Null };
            assert!(epic_achievements(&schema, &invalid, "account", "sandbox").is_err());
        }
        assert!(epic_achievements(&schema, &serde_json::json!({"errors":[{"message":"denied"}]}), "account", "sandbox").is_err());
        let missing = serde_json::json!({"data":{"PlayerAchievement":{"playerAchievementGameRecordsBySandbox":{"records":null}}}});
        assert!(epic_achievements(&schema, &missing, "account", "sandbox").is_err());
        let unavailable = serde_json::json!({"data":{"Achievement":{"productAchievementsRecordBySandbox":{"productId":null,"achievements":null}}}});
        let error = epic_achievement_schema(&unavailable).unwrap_err().to_string();
        assert!(error.contains("Epic returned no achievement data"));
    }

    #[test]
    fn playtime_requires_matching_account_and_artifact() {
        let body = r#"[{"accountId":"acct","artifactId":"game","totalTime":3661}]"#;
        assert_eq!(parse_playtime(body, "acct", "game").unwrap(), Some(61));
        assert_eq!(parse_playtime(body, "acct", "other").unwrap(), None);
        assert!(parse_playtime(body, "other", "game").is_err());
        assert!(parse_playtime(r#"[{"accountId":"acct","artifactId":"game","totalTime":0},{"accountId":"acct","artifactId":"game","totalTime":1}]"#, "acct", "game").is_err());
        assert!(parse_playtime(r#"[{"accountId":"acct","artifactId":"game"}]"#, "acct", "game").is_err());
    }

    #[test]
    fn launcher_app_name_requires_its_catalog_and_namespace() {
        assert_eq!(
            launcher_artifact_id(None, Some("Quail"), "sandbox", Some("catalog")),
            Some("Quail".into())
        );
        assert_eq!(launcher_artifact_id(None, Some("Quail"), "", Some("catalog")), None);
        assert_eq!(launcher_artifact_id(None, Some("Quail"), "sandbox", None), None);
        assert_eq!(
            launcher_artifact_id(Some("artifact"), Some("different-name"), "sandbox", Some("catalog")),
            Some("artifact".into())
        );
    }

    #[test]
    fn launcher_targets_require_unambiguous_complete_identifiers() {
        let body = r#"{"records":[
          {"namespace":"ns","catalogItemId":"cat","appName":"app","artifactId":"artifact"},
          {"namespace":"ns","appName":"missing"},
          {"namespace":"ns","catalogItemId":"cat2","appName":"ambiguous","artifactId":"a"},
          {"namespace":"ns","catalogItemId":"cat3","appName":"ambiguous","artifactId":"b"},
          {"namespace":"ns","catalogItemId":"cat4","appName":"incomplete","artifactId":"a"},
          {"namespace":"","catalogItemId":"cat5","appName":"incomplete"},
          {"namespace":"ns","catalogItemId":"cat6","appName":"game-app"}
        ]}"#;
        let (candidates, _) = parse_library_items_page_candidates(body).unwrap();
        let games = ["app", "missing", "ambiguous", "incomplete", "game-app"].into_iter().map(|id| OwnedCloudGame {
            store: StoreKind::Epic,
            store_app_id: id.to_owned(),
            title: id.to_owned(),
            platform: Platform::Windows,
        }).collect::<Vec<_>>();
        assert_eq!(launch_targets_for_games(&candidates, &games), vec![
            EpicLaunchTarget {
                store_app_id: "app".into(),
                namespace: "ns".into(),
                catalog_item_id: "cat".into(),
                artifact_id: "artifact".into(),
            },
            EpicLaunchTarget {
                store_app_id: "game-app".into(),
                namespace: "ns".into(),
                catalog_item_id: "cat6".into(),
                artifact_id: "game-app".into(),
            },
        ]);
    }

    #[test]
    fn parses_epic_assets_payload_and_deduplicates_non_adjacent_ids() {
        let json = r#"[
            {"appName":"Salt","catalogItemId":"cat-1","namespace":"ns-celeste","displayName":"Celeste"},
            {"appName":"Cuckoo","catalogItemId":"cat-2","namespace":"ns-twd"},
            {"appName":"Salt","catalogItemId":"cat-1","namespace":"ns-celeste","displayName":"Zzz Dup"}
        ]"#;
        let list = parse_assets_json(json).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].store_app_id, "Salt");
        assert_eq!(list[0].title, "Celeste");
        assert_eq!(list[1].store_app_id, "Cuckoo");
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
        assert!(extract_authorization_code_from_json("{invalid").is_none());
        assert!(extract_authorization_code_from_json("  ").is_none());
        assert!(exchange_code("{invalid").is_err());
    }

    #[test]
    fn parses_3_page_next_cursor_library_items_filters_ue_and_fab_and_extracts_display_name() {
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
                {"namespace":"ue","catalogItemId":"ue-asset","appName":"UEPlugin","sandboxName":"ue"},
                {"namespace":"89efe5924d3d467c839449ab6ab52e7f","catalogItemId":"fab-1","appName":"AncientGame_5.0","sandboxName":"fab-listing-live","recordType":"APPLICATION"}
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

    #[test]
    fn catalog_resolution_filters_dlcs_and_editors_but_keeps_distinct_apps() {
        let base_id = "02855a2f4c044aa1a813b19f8c447fe1".to_owned();
        let dup_hex_id = "81ed1e946da54050af4b3be7774ea038".to_owned();
        let dlc_id = "03855a2f4c044aa1a813b19f8c447fe2".to_owned();
        let devkit_id = "04855a2f4c044aa1a813b19f8c447fe3".to_owned();
        let live_game_id = "05855a2f4c044aa1a813b19f8c447fe4".to_owned();

        let candidates = vec![
            EpicLibraryCandidate {
                namespace: "77f2b98e2cef40c8a7437518bf420e47".to_owned(),
                catalog_item_id: base_id.clone(),
                app_name: Some("Ginger".to_owned()),
                artifact_id: None,
                launch_identity_conflict: false,
                sandbox_name: "uniform Production".to_owned(),
                metadata_title: None,
                asset_display_name: None,
            },
            EpicLibraryCandidate {
                namespace: "77f2b98e2cef40c8a7437518bf420e47".to_owned(),
                catalog_item_id: dup_hex_id.clone(),
                app_name: None,
                artifact_id: None,
                launch_identity_conflict: false,
                sandbox_name: "Live".to_owned(),
                metadata_title: None,
                asset_display_name: None,
            },
            EpicLibraryCandidate {
                namespace: "77f2b98e2cef40c8a7437518bf420e47".to_owned(),
                catalog_item_id: dlc_id.clone(),
                app_name: Some("GingerPhantom".to_owned()),
                artifact_id: None,
                launch_identity_conflict: false,
                sandbox_name: "Live".to_owned(),
                metadata_title: None,
                asset_display_name: None,
            },
            EpicLibraryCandidate {
                namespace: "arkns".to_owned(),
                catalog_item_id: devkit_id.clone(),
                app_name: Some("ARKDevKit".to_owned()),
                artifact_id: None,
                launch_identity_conflict: false,
                sandbox_name: "Live".to_owned(),
                metadata_title: None,
                asset_display_name: None,
            },
            EpicLibraryCandidate {
                namespace: "subnautica".to_owned(),
                catalog_item_id: live_game_id.clone(),
                app_name: Some("Jaguar".to_owned()),
                artifact_id: None,
                launch_identity_conflict: false,
                sandbox_name: "Live".to_owned(),
                metadata_title: None,
                asset_display_name: None,
            },
        ];

        let catalog_json = format!(
            r#"{{
                "{base_id}": {{
                    "id": "{base_id}",
                    "title": "Cyberpunk 2077",
                    "itemType": "BASE_GAME",
                    "categories": [{{"path": "games"}}, {{"path": "games/edition/base"}}],
                    "mainGameItem": null
                }},
                "{dup_hex_id}": {{
                    "id": "{dup_hex_id}",
                    "title": "Cyberpunk 2077",
                    "itemType": "BASE_GAME",
                    "categories": [{{"path": "games"}}],
                    "mainGameItem": null
                }},
                "{dlc_id}": {{
                    "id": "{dlc_id}",
                    "title": "Cyberpunk 2077: Phantom Liberty",
                    "itemType": "BASE_GAME",
                    "categories": [{{"path": "addons"}}],
                    "mainGameItem": {{"id": "{base_id}"}}
                }},
                "{devkit_id}": {{
                    "id": "{devkit_id}",
                    "title": "ARK Dev Kit",
                    "categories": [{{"path": "editors"}}],
                    "mainGameItem": null
                }},
                "{live_game_id}": {{
                    "id": "{live_game_id}",
                    "title": "Subnautica",
                    "categories": [{{"path": "games"}}],
                    "mainGameItem": null
                }}
            }}"#
        );
        let parsed = parse_catalog_bulk_items_json(&catalog_json).unwrap();
        let mut catalog_map = HashMap::new();
        for (cid, item) in parsed {
            let ns = if cid == devkit_id {
                "arkns"
            } else if cid == live_game_id {
                "subnautica"
            } else {
                "77f2b98e2cef40c8a7437518bf420e47"
            };
            catalog_map.insert((ns.to_owned(), cid), item);
        }

        let games = finalize_epic_candidates(candidates, &catalog_map);
        assert_eq!(games.len(), 3);
        assert!(games.iter().any(|g| g.store_app_id == "Ginger"));
        assert!(games.iter().any(|g| g.store_app_id == dup_hex_id));
        assert!(games.iter().any(|g| g.store_app_id == "Jaguar"));
    }

    #[test]
    fn preserves_base_and_beta_apps_and_opaque_unresolved_records() {
        let body = r#"{"records":[
            {"namespace":"game","catalogItemId":"base","appName":"base-app","metadata":{"title":"Example Game"}},
            {"namespace":"game","catalogItemId":"beta","appName":"beta-app","metadata":{"title":"Example Game (Beta)"}},
            {"namespace":"other","catalogItemId":"123456789012345678901234567890ab","sandboxName":"Live"},
            {"namespace":"demo","catalogItemId":"demo","appName":"demo-app","recordType":"DEMO"},
            {"namespace":"trial","catalogItemId":"trial","appName":"trial-app","recordType":"TRIAL"},
            {"namespace":"addon","catalogItemId":"addon","appName":"addon-app","recordType":"ADD_ON"}
        ]}"#;
        let (candidates, _) = parse_library_items_page_candidates(body).unwrap();
        let games = finalize_epic_candidates(candidates, &HashMap::new());
        assert_eq!(games.len(), 5);
        for id in [
            "base-app",
            "beta-app",
            "123456789012345678901234567890ab",
            "demo-app",
            "trial-app",
        ] {
            assert!(games.iter().any(|game| game.store_app_id == id), "{id}");
        }
    }

    #[test]
    fn catalog_only_excludes_known_non_game_categories_or_other_main_game() {
        let item = |value: &str| serde_json::from_str::<EpicCatalogItem>(value).unwrap();
        assert!(is_catalog_item_base_game(&item(
            r#"{"id":"base","mainGameItem":{},"categories":[{"path":"new-category"}]}"#
        )));
        assert!(is_catalog_item_base_game(&item(
            r#"{"id":"base","mainGameItem":{"id":"base"},"categories":[{"path":"games/dlc-free"}]}"#
        )));
        assert!(!is_catalog_item_base_game(&item(
            r#"{"id":"addon","mainGameItem":{"id":"base"},"categories":[{"path":"games"}]}"#
        )));
        assert!(!is_catalog_item_base_game(&item(
            r#"{"categories":[{"path":"applications"},{"path":"engines/ue4"}]}"#
        )));
    }

    #[test]
    fn pagination_rejects_repeated_cursors_and_incomplete_page_limit() {
        let mut seen = HashSet::new();
        assert_eq!(
            next_library_cursor(Some("next".to_owned()), &mut seen, 1).unwrap(),
            Some("next".to_owned())
        );
        assert!(next_library_cursor(Some("next".to_owned()), &mut seen, 2).is_err());
        assert!(next_library_cursor(Some("more".to_owned()), &mut seen, 200).is_err());
        assert_eq!(next_library_cursor(None, &mut seen, 200).unwrap(), None);
    }

    #[test]
    fn malformed_library_response_is_not_an_empty_library() {
        assert!(parse_library_items_page_candidates(r#"{"error":"unavailable"}"#).is_err());
        assert!(parse_library_items_page_candidates(r#"{"records":[]}"#).is_ok());
    }

    #[test]
    fn streamed_epic_get_succeeds_across_slow_chunks_longer_than_chunk_timeout() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/items", listener.local_addr().unwrap());
        let body = r#"{"records":[{"namespace":"ns","catalogItemId":"cid","appName":"app1"}]}"#;
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req_buf = Vec::new();
            let mut byte = [0];
            while !req_buf.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).unwrap();
                req_buf.push(byte[0]);
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.flush().unwrap();
            for chunk in body.as_bytes().chunks((body.len() / 4).max(1)) {
                std::thread::sleep(Duration::from_millis(120));
                stream.write_all(chunk).unwrap();
                stream.flush().unwrap();
            }
        });

        let client = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_millis(250))
            .build()
            .unwrap();
        let res = send_epic_get_text_with_backoff(
            || client.get(&url),
            "Epic test stream",
            EPIC_MAX_JSON_BYTES,
            Duration::from_secs(5),
            &[],
        )
        .unwrap();
        server.join().unwrap();
        assert_eq!(res, body);
    }

    #[test]
    fn epic_get_retries_transient_503_and_truncated_drop_but_never_retries_401() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/retry", listener.local_addr().unwrap());
        let expected = r#"{"ok":true}"#;
        let server = std::thread::spawn(move || {
            for attempt in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req_buf = Vec::new();
                let mut byte = [0];
                while !req_buf.ends_with(b"\r\n\r\n") {
                    stream.read_exact(&mut byte).unwrap();
                    req_buf.push(byte[0]);
                }
                match attempt {
                    0 => {
                        write!(
                            stream,
                            "HTTP/1.1 503 Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        )
                        .unwrap();
                    }
                    1 => {
                        write!(
                            stream,
                            "HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\n{{\"partial\":"
                        )
                        .unwrap();
                    }
                    _ => {
                        write!(
                            stream,
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{expected}",
                            expected.len()
                        )
                        .unwrap();
                    }
                }
            }
        });

        let client = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let body = send_epic_get_text_with_backoff(
            || client.get(&url),
            "Epic retry test",
            EPIC_MAX_JSON_BYTES,
            Duration::from_secs(5),
            &[Duration::from_millis(10), Duration::from_millis(10)],
        )
        .unwrap();
        server.join().unwrap();
        assert_eq!(body, expected);

        let listener_401 = TcpListener::bind("127.0.0.1:0").unwrap();
        let url_401 = format!("http://{}/unauth", listener_401.local_addr().unwrap());
        let attempts = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let attempts_server = std::sync::Arc::clone(&attempts);
        let server_401 = std::thread::spawn(move || {
            let (mut stream, _) = listener_401.accept().unwrap();
            attempts_server.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let mut req_buf = Vec::new();
            let mut byte = [0];
            while !req_buf.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).unwrap();
                req_buf.push(byte[0]);
            }
            write!(
                stream,
                "HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
        });
        let err = send_epic_get_text_with_backoff(
            || client.get(&url_401),
            "Epic auth test",
            EPIC_MAX_JSON_BYTES,
            Duration::from_secs(5),
            &[Duration::from_millis(10), Duration::from_millis(10)],
        )
        .unwrap_err()
        .to_string();
        server_401.join().unwrap();
        assert_eq!(attempts.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(err.contains("Epic auth test failed: HTTP 401"));
    }

    #[test]
    fn stalled_epic_body_reports_stage_annotated_timeout() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/stall", listener.local_addr().unwrap());
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req_buf = Vec::new();
            let mut byte = [0];
            while !req_buf.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).unwrap();
                req_buf.push(byte[0]);
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: 500\r\nConnection: close\r\n\r\n{{\"part\":1"
            )
            .unwrap();
            stream.flush().unwrap();
            let _ = done_rx.recv_timeout(Duration::from_secs(5));
        });

        let client = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_millis(150))
            .build()
            .unwrap();
        let err = send_epic_get_text_with_backoff(
            || client.get(&url),
            "Epic stall stage",
            EPIC_MAX_JSON_BYTES,
            Duration::from_secs(5),
            &[],
        )
        .unwrap_err()
        .to_string();
        let _ = done_tx.send(());
        server.join().unwrap();
        assert!(err.contains("Epic stall stage"), "unexpected error: {err}");
        assert!(err.contains("timed out"), "unexpected error: {err}");
        assert!(
            !err.contains("error decoding response body"),
            "bare reqwest timeout leak: {err}"
        );
    }

    #[test]
    fn request_tokens_decodes_gzip_payload_and_redacts_invalid_json_body() {
        use flate2::write::GzEncoder;
        use flate2::Compression;
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/token", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for attempt in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req_buf = Vec::new();
                let mut byte = [0];
                while !req_buf.ends_with(b"\r\n\r\n") {
                    stream.read_exact(&mut byte).unwrap();
                    req_buf.push(byte[0]);
                }
                let headers = String::from_utf8_lossy(&req_buf).to_ascii_lowercase();
                assert!(headers.contains("accept-encoding:"));
                assert!(headers.contains("gzip"));
                let content_len: usize = headers
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: "))
                    .unwrap()
                    .trim()
                    .parse()
                    .unwrap();
                let mut req_body = vec![0; content_len];
                stream.read_exact(&mut req_body).unwrap();

                if attempt == 0 {
                    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
                    encoder
                        .write_all(br#"{"access_token":"eg1~gzipped","refresh_token":"ref~gzip","account_id":"acct-gz","displayName":"GzipPlayer"}"#)
                        .unwrap();
                    let compressed = encoder.finish().unwrap();
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        compressed.len()
                    )
                    .unwrap();
                    stream.write_all(&compressed).unwrap();
                } else {
                    let bad_body = "not-json-secret-token-xyz";
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{bad_body}",
                        bad_body.len()
                    )
                    .unwrap();
                }
            }
        });

        let ok = request_tokens(&endpoint, "authorization_code", "code", "abc", "exchange").unwrap();
        assert_eq!(ok.access_token, "eg1~gzipped");
        assert_eq!(ok.refresh_token.as_deref(), Some("ref~gzip"));
        assert_eq!(ok.display_name.as_deref(), Some("GzipPlayer"));

        let err = request_tokens(&endpoint, "authorization_code", "code", "abc", "exchange")
            .unwrap_err()
            .to_string();
        server.join().unwrap();
        assert!(err.contains("Epic token exchange returned invalid JSON"));
        assert!(!err.contains("not-json-secret-token-xyz"));
    }
}
