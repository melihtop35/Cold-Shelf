//! Store account linking & owned-library synchronization.
//!
//! All API keys and OAuth tokens are persisted exclusively inside OS-native keyrings
//! (`Windows Credential Manager` / `Linux Secret Service`) — never in plaintext settings
//! or inside physical archive media.

pub mod activity_cache;
pub mod amazon;
pub mod ea;
pub mod epic;
pub mod gog;
pub mod keyring_store;
pub mod playstation;
pub mod steam;
pub mod ubisoft;
pub mod xbox;

use crate::catalog::ColdShelfCatalog;
use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, StoreKind};
use crate::stores::ScanConfig;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Live progress telemetry emitted during store account authentication and library pagination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AccountSyncProgress {
    pub store: StoreKind,
    pub stage: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub fetched_count: usize,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub total_estimated: Option<usize>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub current_page: Option<u32>,
    #[serde(default)]
    pub message: Option<String>,
}

pub type SyncProgressFn<'a> = &'a dyn Fn(AccountSyncProgress);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StoreAchievement {
    pub id: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub unlocked: bool,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub unlocked_at: Option<u64>,
}

/// Coarse, user-actionable cause of a failed store-activity fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ActivityErrorKind {
    SessionExpired,
    Network,
    DataUnreadable,
    Unknown,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StoreGameActivity {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub playtime_minutes: Option<u64>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub last_played: Option<u64>,
    pub last_played_error: Option<String>,
    pub playtime_error: Option<String>,
    pub achievements: Option<Vec<StoreAchievement>>,
    pub achievements_error: Option<String>,
    /// Most relevant cause of the errors above, when any.
    #[serde(default)]
    pub error_kind: Option<ActivityErrorKind>,
    /// Unix seconds of the cached result being shown in place of live data, when stale.
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub stale_since: Option<u64>,
}

pub(crate) fn emit_progress(
    cb: Option<SyncProgressFn<'_>>,
    store: StoreKind,
    stage: &str,
    fetched_count: usize,
    total_estimated: Option<usize>,
    current_page: Option<u32>,
    message: Option<String>,
) {
    if let Some(f) = cb {
        f(AccountSyncProgress {
            store,
            stage: stage.to_owned(),
            fetched_count,
            total_estimated,
            current_page,
            message,
        });
    }
}

/// Sync outcome classification for linked store accounts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum AccountSyncStatus {
    Complete,
    Partial,
    Failed,
    Expired,
    #[default]
    Unknown,
}

/// Non-secret account link metadata stored in `settings.json` and sent to UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LinkedAccountInfo {
    pub store: StoreKind,
    pub linked: bool,
    pub account_label: Option<String>,
    pub last_synced_at: Option<DateTime<Utc>>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub owned_count: usize,
    #[serde(default)]
    pub auth_mode: Option<String>,
    #[serde(default)]
    pub status_note: Option<String>,
    #[serde(default)]
    pub sync_status: AccountSyncStatus,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub last_sync_attempt_at: Option<DateTime<Utc>>,
}

/// Strips URL query/fragment parameters and common credential tokens from error text before logging or display.
pub fn sanitize_account_error(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len().min(240));
    let mut first = true;
    for tok in raw.split_whitespace() {
        let mut s = tok.to_owned();
        if let Some(pos) = s.find("http://").or_else(|| s.find("https://")) {
            let prefix = &s[..pos];
            let rest = &s[pos..];
            let end_idx = rest
                .find([')', ']', '}', '"', '\'', ',', ';'])
                .unwrap_or(rest.len());
            let url_part = &rest[..end_idx];
            let suffix = &rest[end_idx..];
            let stripped = url_part
                .split_once('?')
                .or_else(|| url_part.split_once('#'))
                .map_or(url_part, |(base, _)| base);
            s = format!("{prefix}{stripped}{suffix}");
        }

        let lower = s.to_ascii_lowercase();
        const SECRET_KV_KEYS: &[&str] = &[
            "steamloginsecure=",
            "sessionid=",
            "steamrememberlogin=",
            "npsso=",
            "access_token=",
            "refresh_token=",
            "authorization_code=",
            "code=",
            "key=",
            "token=",
            "ticket=",
            "t=",
        ];
        if let Some((k_idx, key)) = SECRET_KV_KEYS
            .iter()
            .filter_map(|key| lower.find(key).map(|idx| (idx, *key)))
            .find(|(idx, _)| {
                *idx == 0
                    || matches!(
                        s.as_bytes()[*idx - 1],
                        b'?' | b'&' | b'#' | b';' | b',' | b'(' | b'"' | b'\''
                    )
            })
        {
            let val_start = k_idx + key.len();
            let suffix_pos = s[val_start..]
                .find(['&', ';', ')', ']', '}', '"', '\'', ','])
                .map(|off| val_start + off)
                .unwrap_or(s.len());
            s = format!("{}[REDACTED]{}", &s[..val_start], &s[suffix_pos..]);
        }

        if !first {
            cleaned.push(' ');
        }
        first = false;
        cleaned.push_str(&s);
    }

    for marker in ["Bearer ", "Basic ", "Ubi_v1 t=", "XBL3.0 x=", "Authorization: ", "Cookie: "] {
        loop {
            let lower = cleaned.to_ascii_lowercase();
            let marker_lower = marker.to_ascii_lowercase();
            let Some(idx) = lower.find(&marker_lower) else {
                break;
            };
            let val_start = idx + marker.len();
            if cleaned[val_start..].starts_with("[REDACTED]") {
                break;
            }
            let end = if marker == "Cookie: " {
                cleaned[val_start..]
                    .find(['"', '\'', ')', ']', '}', '\n', '\r'])
                    .map(|off| val_start + off)
                    .unwrap_or(cleaned.len())
            } else if marker == "XBL3.0 x=" {
                cleaned[val_start..]
                    .find([' ', '"', '\'', ')', ']', '}', ','])
                    .map(|off| val_start + off)
                    .unwrap_or(cleaned.len())
            } else {
                cleaned[val_start..]
                    .find([' ', '"', '\'', ')', ']', '}', ',', ';'])
                    .map(|off| val_start + off)
                    .unwrap_or(cleaned.len())
            };
            if end == val_start {
                break;
            }
            cleaned.replace_range(val_start..end, "[REDACTED]");
        }
    }

    cleaned.chars().take(240).collect()
}

/// Classifies an account refresh/auth failure as `Expired` or `Failed`.
pub fn classify_account_error(error: &str) -> AccountSyncStatus {
    let lower = error.to_ascii_lowercase();
    const EXPIRED_PATTERNS: &[&str] = &[
        "http 401",
        "http 403",
        "401 unauthorized",
        "403 forbidden",
        "expired",
        "missing from os keyring",
        "session missing",
        "session is missing",
        "session is invalid",
        "not authenticated",
        "sign in again",
        "reconnect steam",
        "must be renewed",
        "invalid_grant",
        "unauthorized",
        "token missing",
        "sessions do not match",
        "session ticket was empty",
    ];
    if EXPIRED_PATTERNS.iter().any(|p| lower.contains(p)) {
        AccountSyncStatus::Expired
    } else {
        AccountSyncStatus::Failed
    }
}

/// Builds a failed/expired `LinkedAccountInfo` while preserving the previous `last_synced_at` and `owned_count`.
pub fn build_failed_sync_account(
    mut existing: LinkedAccountInfo,
    raw_error: &str,
) -> LinkedAccountInfo {
    let sanitized = sanitize_account_error(raw_error);
    let status = classify_account_error(&sanitized);
    existing.sync_status = status;
    existing.last_sync_attempt_at = Some(Utc::now());
    existing.status_note = Some(match status {
        AccountSyncStatus::Expired => format!(
            "Session expired or missing ({sanitized}); sign in again. Cached library retained."
        ),
        _ => format!("Synchronization failed ({sanitized}); cached library retained."),
    });
    existing
}

fn last_complete_sync(info: &LinkedAccountInfo, status_note: &Option<String>) -> Option<DateTime<Utc>> {
    if status_note.is_some() {
        info.last_synced_at
    } else {
        Some(Utc::now())
    }
}

fn resolve_ea_refresh(
    cached: Vec<OwnedCloudGame>,
    previous_label: Option<String>,
    result: Result<(Option<String>, Vec<OwnedCloudGame>)>,
) -> (Vec<OwnedCloudGame>, Option<String>, Option<String>, AccountSyncStatus) {
    match result {
        Ok((name, fetched)) => (fetched, name.or(previous_label), None, AccountSyncStatus::Complete),
        Err(err) => {
            let safe = sanitize_account_error(&err.to_string());
            eprintln!("[EA refresh] API fetch failed: {safe}");
            let status = classify_account_error(&safe);
            (
                cached,
                previous_label,
                Some(format!("EA API sync fallback ({safe}); using cached and local EA catalog.")),
                status,
            )
        }
    }
}

fn steam_session_link_info(label: String, owned_count: usize, complete: bool) -> LinkedAccountInfo {
    let now = Utc::now();
    LinkedAccountInfo {
        store: StoreKind::Steam,
        linked: true,
        account_label: Some(label),
        last_synced_at: complete.then_some(now),
        owned_count,
        auth_mode: Some("webview_session".to_owned()),
        status_note: if complete {
            None
        } else {
            Some("Steam fallback may be incomplete; cached titles were retained.".to_owned())
        },
        sync_status: if complete {
            AccountSyncStatus::Complete
        } else {
            AccountSyncStatus::Partial
        },
        last_sync_attempt_at: Some(now),
    }
}

fn steam_refresh_info(info: &LinkedAccountInfo, owned_count: usize, complete: bool) -> LinkedAccountInfo {
    let status_note = if complete {
        None
    } else {
        Some("Steam fallback may be incomplete; cached titles were retained.".to_owned())
    };
    LinkedAccountInfo {
        last_synced_at: last_complete_sync(info, &status_note),
        owned_count,
        status_note,
        sync_status: if complete {
            AccountSyncStatus::Complete
        } else {
            AccountSyncStatus::Partial
        },
        last_sync_attempt_at: Some(Utc::now()),
        ..info.clone()
    }
}

/// OAuth authorization URLs presented to users when linking GOG or Epic Games.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OAuthConfigUrls {
    pub gog_auth_url: String,
    pub epic_auth_url: String,
}

pub fn get_oauth_urls() -> OAuthConfigUrls {
    OAuthConfigUrls {
        gog_auth_url: gog::authorization_url(),
        epic_auth_url: epic::authorization_url().to_owned(),
    }
}

fn secret_key_steam_api(steam_id64: &str) -> String {
    format!("steam_api_key:{steam_id64}")
}

fn secret_key_steam_webapi_token() -> &'static str {
    "steam_webapi_token"
}

fn secret_key_steam_id64() -> &'static str {
    "steam_session_id64"
}

fn secret_key_steam_cookie() -> &'static str {
    "steam_session_cookie"
}

pub fn fetch_steam_game_activity(
    info: &LinkedAccountInfo,
    app_id: &str,
    language: &str,
) -> Result<StoreGameActivity> {
    if info.store != StoreKind::Steam || !info.linked {
        return Err(ColdShelfError::AccountError(
            "Steam account is not linked".to_owned(),
        ));
    }
    let app_id: u32 = app_id
        .parse()
        .map_err(|_| ColdShelfError::AccountError("Invalid Steam app ID".to_owned()))?;
    if app_id == 0 {
        return Err(ColdShelfError::AccountError(
            "Invalid Steam app ID".to_owned(),
        ));
    }
    let id = keyring_store::load_secret(secret_key_steam_id64())?.ok_or_else(|| {
        ColdShelfError::AccountError("Steam account ID missing from OS keyring".to_owned())
    })?;
    let (name, credential) = if info.auth_mode.as_deref() == Some("api_key") {
        (
            "key",
            keyring_store::load_secret(&secret_key_steam_api(&id))?,
        )
    } else {
        let token = keyring_store::load_secret(secret_key_steam_webapi_token())?;
        let token = match token {
            Some(token) => Some(token),
            None => keyring_store::load_secret(secret_key_steam_cookie())?
                .and_then(|cookie| steam::token_from_cookie(&cookie, &id)),
        };
        ("access_token", token)
    };
    let credential = credential.ok_or_else(|| {
        ColdShelfError::AccountError(
            "Steam Web API credential unavailable; reconnect Steam or use an API key".to_owned(),
        )
    })?;
    let cookie = keyring_store::load_secret(secret_key_steam_cookie())?;
    steam::fetch_game_activity(&id, name, &credential, app_id, language, cookie.as_deref())
}

fn secret_key_gog_refresh() -> &'static str {
    "gog_refresh_token"
}

fn secret_key_gog_session() -> &'static str {
    "gog_web_session"
}

fn load_gog_session(key: &str) -> Result<gog::GogWebSession> {
    let stored = keyring_store::load_large_secret(key)?
        .ok_or_else(|| ColdShelfError::AccountError("GOG session missing; sign in again".to_owned()))?;
    serde_json::from_str(&stored)
        .map_err(|_| ColdShelfError::AccountError("GOG session is invalid; sign in again".to_owned()))
}

pub fn remove_legacy_gog_token() -> Result<()> {
    keyring_store::delete_secret(secret_key_gog_refresh())
}

fn secret_key_epic_refresh() -> &'static str {
    "epic_refresh_token"
}

fn secret_key_amazon_refresh() -> &'static str {
    "amazon_refresh_token"
}

fn secret_key_amazon_serial() -> &'static str {
    "amazon_device_serial"
}

fn secret_key_ea_session() -> &'static str {
    "ea_session_token"
}

fn secret_key_ubisoft_session() -> &'static str {
    "ubisoft_session_token"
}

fn secret_key_ubisoft_meta() -> &'static str {
    "ubisoft_session_meta"
}

fn secret_key_xbox_session() -> &'static str {
    "xbox_session_token"
}

fn secret_key_xbox_refresh() -> &'static str {
    "xbox_refresh_token"
}

fn secret_key_playstation_session() -> &'static str {
    "playstation_session_token"
}

pub fn fetch_store_game_activity(catalog: &ColdShelfCatalog, info: &LinkedAccountInfo, id: &str, language: &str) -> Result<StoreGameActivity> {
    if !info.linked {
        return Err(ColdShelfError::AccountError("Store account is not linked".into()));
    }
    match info.store {
        StoreKind::Steam => fetch_steam_game_activity(info, id, language),
        StoreKind::Gog => {
            let session = load_gog_session(secret_key_gog_session())?;
            gog::fetch_game_activity(&session, id, language)
        }
        StoreKind::Ea => {
            let token = keyring_store::load_secret(secret_key_ea_session())?
                .ok_or_else(|| ColdShelfError::AccountError("EA session missing; sign in again".into()))?;
            ea::fetch_game_activity(&token, id)
        }
        StoreKind::Ubisoft => {
            let ticket = keyring_store::load_large_secret(secret_key_ubisoft_session())?
                .ok_or_else(|| ColdShelfError::AccountError("Ubisoft session missing; sign in again".into()))?;
            let meta = keyring_store::load_secret(secret_key_ubisoft_meta())?
                .ok_or_else(|| ColdShelfError::AccountError("Ubisoft session metadata missing; sign in again".into()))?;
            let meta: serde_json::Value = serde_json::from_str(&meta)
                .map_err(|_| ColdShelfError::AccountError("Ubisoft session metadata invalid".into()))?;
            let sid = meta.get("sessionId").and_then(|v| v.as_str())
                .ok_or_else(|| ColdShelfError::AccountError("Ubisoft session ID missing; sign in again".into()))?;
            let uid = meta.get("userId").and_then(|v| v.as_str());
            ubisoft::fetch_game_activity(&ticket, sid, uid, id, language)
        }
        StoreKind::Playstation => {
            let npsso = keyring_store::load_secret(secret_key_playstation_session())?
                .ok_or_else(|| ColdShelfError::AccountError("PlayStation session missing; sign in again".into()))?;
            playstation::fetch_game_activity(&npsso, id)
        }
        StoreKind::Xbox => {
            let refresh = keyring_store::load_secret(secret_key_xbox_refresh())?
                .ok_or_else(|| ColdShelfError::AccountError("Xbox refresh token missing; sign in again".into()))?;
            let msa = xbox::refresh_msa_token(&refresh)?;
            if let Some(token) = msa.refresh_token {
                keyring_store::store_secret(secret_key_xbox_refresh(), &token)?;
            }
            let xbl = xbox::authenticate_xbl_user(&msa.access_token)?;
            let session = xbox::authorize_xsts(&xbl)?;
            xbox::fetch_game_activity(&session, id, language)
        }
        StoreKind::Epic => {
            let target = catalog.get_epic_launch_target(id)?
                .ok_or_else(|| ColdShelfError::AccountError("Epic game identity unavailable; sync the account first".into()))?;
            let refresh = keyring_store::load_secret(secret_key_epic_refresh())?
                .ok_or_else(|| ColdShelfError::AccountError("Epic session missing; sign in again".into()))?;
            let token = epic::refresh_access_token(&refresh)?;
            if let Some(new_refresh) = &token.refresh_token {
                keyring_store::store_secret(secret_key_epic_refresh(), new_refresh)?;
            }
            let account_id = token.account_id.as_deref()
                .ok_or_else(|| ColdShelfError::AccountError("Epic account ID missing from token response".into()))?;
            epic::fetch_game_activity(&token.access_token, account_id, &target, language, || {
                let refresh = keyring_store::load_secret(secret_key_epic_refresh())?
                    .ok_or_else(|| ColdShelfError::AccountError("Epic session missing; sign in again".into()))?;
                let renewed = epic::refresh_access_token(&refresh)?;
                if renewed.account_id.as_deref() != Some(account_id) {
                    return Err(ColdShelfError::AccountError("Epic refreshed session account mismatch".into()));
                }
                if let Some(refresh) = &renewed.refresh_token {
                    keyring_store::store_secret(secret_key_epic_refresh(), refresh)?;
                }
                Ok(renewed.access_token)
            })
        }
        _ => Err(ColdShelfError::AccountError("Activity is not supported for this store".into())),
    }
}

fn persist_webview_session(
    catalog: &mut ColdShelfCatalog,
    store: StoreKind,
    secret_key: &str,
    token: Option<&str>,
    account_label: Option<String>,
    default_label: &str,
    games: Vec<OwnedCloudGame>,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    if let Some(tok) = token {
        if store == StoreKind::Ubisoft {
            keyring_store::store_large_secret(secret_key, tok)?;
        } else {
            keyring_store::store_secret(secret_key, tok)?;
        }
    }
    catalog.replace_owned_games(store, &games)?;
    let now = Utc::now();
    let info = LinkedAccountInfo {
        store,
        linked: true,
        account_label: Some(account_label.unwrap_or_else(|| default_label.to_owned())),
        last_synced_at: Some(now),
        owned_count: games.len(),
        auth_mode: Some("webview_session".to_owned()),
        status_note: None,
        sync_status: AccountSyncStatus::Complete,
        last_sync_attempt_at: Some(now),
    };
    Ok((info, games))
}

/// Links a Steam account via API key + SteamID64 (Advanced / Manual Token fallback).
pub fn link_steam_account(
    catalog: &mut ColdShelfCatalog,
    steam_id64: &str,
    api_key: &str,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    let id = steam_id64.trim();
    let key = api_key.trim();
    if id.is_empty() || key.is_empty() {
        return Err(ColdShelfError::AccountError(
            "SteamID64 and Steam Web API key are required".to_owned(),
        ));
    }

    let games = steam::fetch_owned_games(id, key)?;
    keyring_store::store_secret(&secret_key_steam_api(id), key)?;
    keyring_store::store_secret(secret_key_steam_id64(), id)?;
    catalog.replace_owned_games(StoreKind::Steam, &games)?;

    let now = Utc::now();
    let info = LinkedAccountInfo {
        store: StoreKind::Steam,
        linked: true,
        account_label: Some(id.to_owned()),
        last_synced_at: Some(now),
        owned_count: games.len(),
        auth_mode: Some("api_key".to_owned()),
        status_note: None,
        sync_status: AccountSyncStatus::Complete,
        last_sync_attempt_at: Some(now),
    };
    Ok((info, games))
}

/// Links a Steam account directly from an authenticated Webview session with ZERO Web API key.
pub fn link_steam_session(
    catalog: &mut ColdShelfCatalog,
    steam_id64: &str,
    persona_name: Option<&str>,
    access_token: Option<&str>,
    fallback_games_json: Option<&str>,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    link_steam_session_with_progress(
        catalog,
        steam_id64,
        persona_name,
        access_token,
        None,
        fallback_games_json,
        None,
    )
}

/// Links a Steam account from Webview session with cookie fallback and live sync progress.
pub fn link_steam_session_with_progress(
    catalog: &mut ColdShelfCatalog,
    steam_id64: &str,
    persona_name: Option<&str>,
    access_token: Option<&str>,
    cookie_header: Option<&str>,
    fallback_games_json: Option<&str>,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    emit_progress(
        progress,
        StoreKind::Steam,
        "authenticating",
        0,
        None,
        None,
        None,
    );
    let parsed = steam::parse_steam_session_payload(
        steam_id64,
        persona_name,
        access_token,
        fallback_games_json,
    )?;
    let id = parsed.steam_id64;
    let clean_persona = parsed.persona_name;
    let clean_token = parsed.access_token;
    let fallback_games = parsed.fallback_games;
    let clean_cookie = cookie_header
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    keyring_store::store_secret(secret_key_steam_id64(), &id)?;
    if let Some(ref c) = clean_cookie {
        let _ = keyring_store::store_secret(secret_key_steam_cookie(), c);
    }

    let (mut games, complete) = {
        let mut resolved: Option<(Vec<OwnedCloudGame>, bool)> = None;
        let mut comm_err: Option<ColdShelfError> = None;
        let mut api_err: Option<ColdShelfError> = None;

        if let Some(ref c) = clean_cookie {
            match steam::fetch_owned_games_from_community_page_progress(&id, c, progress) {
                Ok(html_games) if !html_games.is_empty() || fallback_games.is_empty() => {
                    let _ = keyring_store::delete_secret(secret_key_steam_webapi_token());
                    resolved = Some((html_games, true));
                }
                Ok(_) => {}
                Err(e) => comm_err = Some(e),
            }
        }

        if resolved.is_none() && !fallback_games.is_empty() {
            let _ = keyring_store::delete_secret(secret_key_steam_webapi_token());
            let is_complete = fallback_games.len() < 2500;
            resolved = Some((fallback_games, is_complete));
        }

        if resolved.is_none() {
            let fallback_token = clean_token
                .clone()
                .or_else(|| clean_cookie.as_deref().and_then(|c| steam::token_from_cookie(c, &id)));
            if let Some(ref tok) = fallback_token {
                match steam::fetch_owned_games_with_access_token_progress(&id, tok, progress) {
                    Ok(fetched) => {
                        if clean_token.is_some() {
                            keyring_store::store_secret(secret_key_steam_webapi_token(), tok)?;
                        }
                        resolved = Some((fetched, true));
                    }
                    Err(e) => {
                        let _ = keyring_store::delete_secret(secret_key_steam_webapi_token());
                        api_err = Some(e);
                    }
                }
            }
        }

        match resolved {
            Some(res) => res,
            None => {
                return Err(match (comm_err, api_err) {
                    (Some(ce), Some(ae)) => ColdShelfError::AccountError(format!(
                        "{ce}; Web API fallback failed: {ae}"
                    )),
                    (Some(ce), None) => ce,
                    (None, Some(ae)) => ae,
                    (None, None) => ColdShelfError::AccountError(
                        "Steam session did not yield an access token, cookie, or owned games list"
                            .to_owned(),
                    ),
                });
            }
        }
    };

    if !complete {
        games.extend(cached_cloud_for_store(catalog, StoreKind::Steam)?);
        games.sort_by(|a, b| a.store_app_id.cmp(&b.store_app_id));
        games.dedup_by(|a, b| a.store_app_id == b.store_app_id);
    }
    catalog.replace_owned_games(StoreKind::Steam, &games)?;
    let label = clean_persona.unwrap_or_else(|| id.clone());
    let info = steam_session_link_info(label, games.len(), complete);
    emit_progress(
        progress,
        StoreKind::Steam,
        "done",
        games.len(),
        Some(games.len()),
        None,
        None,
    );
    Ok((info, games))
}

/// Links a GOG account with live progress callbacks.
pub fn link_gog_account_with_progress(
    catalog: &mut ColdShelfCatalog,
    session: &gog::GogWebSession,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    emit_progress(
        progress,
        StoreKind::Gog,
        "authenticating",
        0,
        None,
        None,
        None,
    );
    remove_legacy_gog_token()?;
    let display_name = gog::session_username(session)?.ok_or_else(|| {
        ColdShelfError::AccountError("GOG session expired; sign in again".to_owned())
    })?;
    emit_progress(
        progress,
        StoreKind::Gog,
        "fetching_pages",
        0,
        None,
        Some(1),
        None,
    );
    let games = gog::fetch_owned_games_with_progress(session, progress)?;
    let serialized = serde_json::to_string(session)?;
    keyring_store::store_large_secret(secret_key_gog_session(), &serialized)?;
    emit_progress(
        progress,
        StoreKind::Gog,
        "merging_catalog",
        games.len(),
        Some(games.len()),
        Some(1),
        None,
    );
    catalog.replace_owned_games(StoreKind::Gog, &games)?;

    let now = Utc::now();
    let info = LinkedAccountInfo {
        store: StoreKind::Gog,
        linked: true,
        account_label: Some(display_name),
        last_synced_at: Some(now),
        owned_count: games.len(),
        auth_mode: Some("webview_session".to_owned()),
        status_note: None,
        sync_status: AccountSyncStatus::Complete,
        last_sync_attempt_at: Some(now),
    };
    emit_progress(
        progress,
        StoreKind::Gog,
        "done",
        games.len(),
        Some(games.len()),
        None,
        None,
    );
    Ok((info, games))
}

/// Links an Epic Games account from an OAuth2 authorization code and stores refresh token in OS keyring.
pub fn link_epic_account(
    catalog: &mut ColdShelfCatalog,
    auth_code: &str,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    link_epic_account_with_progress(catalog, auth_code, None)
}

/// Links an Epic Games account with full `nextCursor` pagination and live progress callbacks.
pub fn link_epic_account_with_progress(
    catalog: &mut ColdShelfCatalog,
    auth_code: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    emit_progress(
        progress,
        StoreKind::Epic,
        "authenticating",
        0,
        None,
        None,
        None,
    );
    let token = epic::exchange_code(auth_code)?;
    let refresh = token
        .refresh_token
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            ColdShelfError::AccountError(
                "Epic did not return a refresh token; sign in again".to_owned(),
            )
        })?;
    let (games, targets) = epic::fetch_owned_games_and_targets_with_progress(&token.access_token, progress)?;
    keyring_store::store_secret(secret_key_epic_refresh(), refresh)?;
    catalog.replace_epic_owned_games(&games, &targets)?;

    let fetched_name = token
        .display_name
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            token
                .account_id
                .as_deref()
                .and_then(|aid| epic::fetch_account_display_name(&token.access_token, aid))
        });
    let label = fetched_name
        .or(token.account_id)
        .unwrap_or_else(|| "Epic Account".to_owned());
    let now = Utc::now();
    let info = LinkedAccountInfo {
        store: StoreKind::Epic,
        linked: true,
        account_label: Some(label),
        last_synced_at: Some(now),
        owned_count: games.len(),
        auth_mode: Some("oauth2".to_owned()),
        status_note: None,
        sync_status: AccountSyncStatus::Complete,
        last_sync_attempt_at: Some(now),
    };
    emit_progress(
        progress,
        StoreKind::Epic,
        "done",
        games.len(),
        Some(games.len()),
        None,
        None,
    );
    Ok((info, games))
}

/// Links Amazon Games via Device Registration + PKCE code exchange + paginated entitlements.
pub fn link_amazon_oauth_with_progress(
    catalog: &mut ColdShelfCatalog,
    auth_code: &str,
    pkce: &amazon::AmazonPkceChallenge,
    custom_paths: &[PathBuf],
    progress: Option<SyncProgressFn<'_>>,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    emit_progress(
        progress,
        StoreKind::Amazon,
        "authenticating",
        0,
        None,
        None,
        None,
    );
    let tokens = amazon::register_device(auth_code, pkce)?;
    if let Some(ref refresh) = tokens.refresh_token {
        keyring_store::store_secret(secret_key_amazon_refresh(), refresh)?;
    }
    keyring_store::store_secret(secret_key_amazon_serial(), &tokens.device_serial)?;

    let cloud_games = amazon::fetch_entitlements_with_progress(
        &tokens.access_token,
        &tokens.device_serial,
        progress,
    )?;
    let local_games = amazon::collect_owned_games(custom_paths);
    let merged = amazon::reconcile_amazon_owned_games(cloud_games, local_games);
    emit_progress(
        progress,
        StoreKind::Amazon,
        "merging_catalog",
        merged.len(),
        Some(merged.len()),
        None,
        None,
    );
    catalog.replace_owned_games(StoreKind::Amazon, &merged)?;

    let now = Utc::now();
    let info = LinkedAccountInfo {
        store: StoreKind::Amazon,
        linked: true,
        account_label: Some(
            tokens
                .customer_name
                .unwrap_or_else(|| "Amazon Account".to_owned()),
        ),
        last_synced_at: Some(now),
        owned_count: merged.len(),
        auth_mode: Some("oauth2_device".to_owned()),
        status_note: None,
        sync_status: AccountSyncStatus::Complete,
        last_sync_attempt_at: Some(now),
    };
    emit_progress(
        progress,
        StoreKind::Amazon,
        "done",
        merged.len(),
        Some(merged.len()),
        None,
        None,
    );
    Ok((info, merged))
}

/// Merges any cloud-discovered Amazon Games titles with local SQLite catalog entries,
/// keeping local catalog sync intact even when OAuth redirects are rejected or rate-limited.
pub fn link_amazon_with_fallback(
    catalog: &mut ColdShelfCatalog,
    custom_paths: &[PathBuf],
    cloud_games: Vec<OwnedCloudGame>,
    status_note: Option<String>,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    let local_games = amazon::collect_owned_games(custom_paths);
    let mut cached = cached_cloud_for_store(catalog, StoreKind::Amazon)?;
    cached.extend(cloud_games);
    let merged = amazon::reconcile_amazon_owned_games(cached, local_games);
    catalog.replace_owned_games(StoreKind::Amazon, &merged)?;

    let sanitized_note = status_note.map(|n| sanitize_account_error(&n));
    let info = LinkedAccountInfo {
        store: StoreKind::Amazon,
        linked: false,
        account_label: None,
        last_synced_at: None,
        owned_count: merged.len(),
        auth_mode: None,
        status_note: sanitized_note,
        sync_status: AccountSyncStatus::Partial,
        last_sync_attempt_at: Some(Utc::now()),
    };
    Ok((info, merged))
}

/// Links an EA Games account from an authenticated Webview session and reconciles local installs.
pub fn link_ea_session(
    catalog: &mut ColdShelfCatalog,
    account_label: Option<&str>,
    access_token: Option<&str>,
    games_json: Option<&str>,
    custom_paths: &[PathBuf],
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    link_ea_session_with_progress(
        catalog,
        account_label,
        access_token,
        games_json,
        custom_paths,
        None,
    )
}

/// Links an EA Games account with Juno GraphQL / Consolidated Entitlements sync + live progress.
pub fn link_ea_session_with_progress(
    catalog: &mut ColdShelfCatalog,
    account_label: Option<&str>,
    access_token: Option<&str>,
    games_json: Option<&str>,
    custom_paths: &[PathBuf],
    progress: Option<SyncProgressFn<'_>>,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    emit_progress(
        progress,
        StoreKind::Ea,
        "authenticating",
        0,
        None,
        None,
        None,
    );
    let parsed = ea::parse_ea_session_payload(account_label, access_token, games_json)?;
    let mut fetched_label = parsed.account_label;
    let mut cloud_games = parsed.cloud_games;
    let mut status_note = None;
    let mut complete = false;
    let mut sync_status = AccountSyncStatus::Partial;
    if cloud_games.is_empty() {
        if let Some(ref tok) = parsed.access_token {
            match ea::fetch_owned_games_with_progress(tok, progress) {
                Ok((api_name, api_games)) => {
                    complete = true;
                    sync_status = AccountSyncStatus::Complete;
                    if fetched_label.is_none() {
                        fetched_label = api_name;
                    }
                    cloud_games = api_games;
                }
                Err(err) => {
                    let safe = sanitize_account_error(&err.to_string());
                    eprintln!("[EA sync] API fetch failed: {safe}");
                    sync_status = classify_account_error(&safe);
                    status_note = Some(format!(
                        "EA API sync fallback ({safe}); using cached and local EA catalog."
                    ));
                }
            }
        }
    }
    if !complete {
        cloud_games.extend(cached_cloud_for_store(catalog, StoreKind::Ea)?);
        if status_note.is_none() {
            status_note =
                Some("EA session data may be incomplete; cached titles were retained.".to_owned());
        }
    }
    let merged = ea::reconcile_with_local(cloud_games, custom_paths)?;
    let (mut info, games) = persist_webview_session(
        catalog,
        StoreKind::Ea,
        secret_key_ea_session(),
        parsed.access_token.as_deref(),
        fetched_label,
        "EA Account",
        merged,
    )?;
    if status_note.is_some() {
        info.last_synced_at = None;
    }
    info.status_note = status_note;
    info.sync_status = sync_status;
    emit_progress(
        progress,
        StoreKind::Ea,
        "done",
        games.len(),
        Some(games.len()),
        None,
        None,
    );
    Ok((info, games))
}

/// Links a Ubisoft Connect account from an authenticated Webview session and reconciles local installs.
pub fn link_ubisoft_session(
    catalog: &mut ColdShelfCatalog,
    account_label: Option<&str>,
    session_token: Option<&str>,
    games_json: Option<&str>,
    custom_paths: &[PathBuf],
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    link_ubisoft_session_with_progress(
        catalog,
        account_label,
        session_token,
        None,
        None,
        games_json,
        custom_paths,
        None,
    )
}

/// Links a Ubisoft Connect account with `public-ubiservices.ubi.com` fetch + live progress.
#[allow(clippy::too_many_arguments)]
pub fn link_ubisoft_session_with_progress(
    catalog: &mut ColdShelfCatalog,
    account_label: Option<&str>,
    session_token: Option<&str>,
    session_id: Option<&str>,
    user_id: Option<&str>,
    games_json: Option<&str>,
    custom_paths: &[PathBuf],
    progress: Option<SyncProgressFn<'_>>,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    emit_progress(
        progress,
        StoreKind::Ubisoft,
        "authenticating",
        0,
        None,
        None,
        None,
    );
    let parsed = ubisoft::parse_ubisoft_session_payload(account_label, session_token, games_json)?;
    let mut cloud_games = parsed.cloud_games;
    let mut complete = false;
    if cloud_games.is_empty() {
        if let Some(ref ticket) = parsed.session_token {
            cloud_games =
                ubisoft::fetch_owned_games_with_progress(ticket, session_id, user_id, progress)?;
            complete = true;
        }
    }
    if !complete {
        cloud_games.extend(cached_cloud_for_store(catalog, StoreKind::Ubisoft)?);
    }
    if session_id.is_some() || user_id.is_some() {
        let meta_json = serde_json::json!({
            "sessionId": session_id,
            "userId": user_id,
        })
        .to_string();
        keyring_store::store_secret(secret_key_ubisoft_meta(), &meta_json)?;
    }
    let merged = ubisoft::reconcile_with_local(cloud_games, custom_paths)?;
    let (mut info, games) = persist_webview_session(
        catalog,
        StoreKind::Ubisoft,
        secret_key_ubisoft_session(),
        parsed.session_token.as_deref(),
        parsed.account_label,
        "Ubisoft Account",
        merged,
    )?;
    if !complete {
        info.last_synced_at = None;
        info.sync_status = AccountSyncStatus::Partial;
        info.status_note =
            Some("Ubisoft session data may be incomplete; cached titles were retained.".to_owned());
    }
    emit_progress(
        progress,
        StoreKind::Ubisoft,
        "done",
        games.len(),
        Some(games.len()),
        None,
        None,
    );
    Ok((info, games))
}

struct XboxCloudFetchOutcome {
    merged: Vec<OwnedCloudGame>,
    identities: Option<Vec<xbox::XboxPackageIdentity>>,
    label: Option<String>,
    status_note: Option<String>,
    titlehub_ok: bool,
}

fn merge_xbox_sync_results(
    titlehub: Result<Vec<OwnedCloudGame>>,
    local: Result<Vec<OwnedCloudGame>>,
    fallback_cached: Vec<OwnedCloudGame>,
) -> (Vec<OwnedCloudGame>, Option<String>) {
    let mut warnings = Vec::new();
    let titlehub = match titlehub {
        Ok(games) => games,
        Err(e) => {
            let safe = sanitize_account_error(&e.to_string());
            eprintln!("[Xbox sync] TitleHub failed: {safe}");
            warnings.push(format!("Xbox title history failed: {safe}"));
            fallback_cached.clone()
        }
    };
    let local = match local {
        Ok(games) => games,
        Err(e) => {
            let safe = sanitize_account_error(&e.to_string());
            eprintln!("[Xbox sync] Local scan failed: {safe}");
            warnings.push(format!("Xbox local scan failed: {safe}"));
            fallback_cached
        }
    };
    let merged = xbox::merge_and_deduplicate_xbox_games(local, titlehub, Vec::new());
    let status_note = if warnings.is_empty() {
        None
    } else {
        Some(warnings.join(" | "))
    };
    (merged, status_note)
}

fn fetch_and_merge_xbox_library(
    msa_access_token: &str,
    fallback_cached: Vec<OwnedCloudGame>,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<XboxCloudFetchOutcome> {
    use crate::stores::StoreAdapter;

    let xbl = xbox::authenticate_xbl_user(msa_access_token)?;
    let xsts = xbox::authorize_xsts(&xbl)?;
    let label = xsts.gamertag.clone().or_else(|| Some(xsts.xuid.clone()));

    let titlehub = xbox::fetch_titlehub_history_with_progress(&xsts, progress);
    let titlehub_ok = titlehub.is_ok();
    let (titlehub, identities) = match titlehub {
        Ok(history) => (Ok(history.games), Some(history.identities)),
        Err(error) => (Err(error), None),
    };
    let local = crate::stores::xbox::XboxAdapter
        .scan_games(&[])
        .map(|games| {
            games
                .into_iter()
                .map(|e| OwnedCloudGame {
                    store: StoreKind::Xbox,
                    store_app_id: e.store_app_id,
                    title: e.title,
                    platform: e.platform,
                })
                .collect()
        });
    let (merged, status_note) = merge_xbox_sync_results(titlehub, local, fallback_cached);

    Ok(XboxCloudFetchOutcome {
        merged,
        identities,
        label,
        status_note,
        titlehub_ok,
    })
}

fn refresh_public_game_pass_catalog(
    catalog: &mut ColdShelfCatalog,
    include_game_pass: bool,
    progress: Option<SyncProgressFn<'_>>,
) -> Option<String> {
    if !include_game_pass {
        return None;
    }
    match xbox::fetch_pc_gamepass_catalog_games(progress) {
        Ok(games) => match catalog.replace_game_pass_catalog(&games) {
            Ok(()) => None,
            Err(error) => {
                eprintln!("[Xbox sync] Game Pass catalog could not be saved: {error}");
                Some(format!("Game Pass catalog could not be saved: {error}"))
            }
        },
        Err(error) => {
            eprintln!("[Xbox sync] Game Pass catalog failed: {error}");
            Some(format!(
                "Game Pass catalog refresh failed; cached catalog retained: {error}"
            ))
        }
    }
}

fn combine_xbox_warnings(first: Option<String>, second: Option<String>) -> Option<String> {
    match (first, second) {
        (Some(a), Some(b)) => Some(format!("{a} | {b}")),
        (Some(warning), None) | (None, Some(warning)) => Some(warning),
        (None, None) => None,
    }
}

/// Links an Xbox account via MSA OAuth2 authorization code -> XBL -> XSTS -> TitleHub
/// and merges with local installed Xbox titles.
pub fn link_xbox_oauth_code(
    catalog: &mut ColdShelfCatalog,
    auth_code: &str,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    link_xbox_oauth_code_with_progress(catalog, auth_code, None)
}

/// Links an Xbox account via MSA OAuth2 + TitleHub.
pub fn link_xbox_oauth_code_with_options(
    catalog: &mut ColdShelfCatalog,
    auth_code: &str,
    include_game_pass: bool,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    emit_progress(
        progress,
        StoreKind::Xbox,
        "authenticating",
        0,
        None,
        None,
        None,
    );
    let msa = xbox::exchange_msa_code(auth_code)?;
    let cached = cached_cloud_for_store(catalog, StoreKind::Xbox)?;
    let outcome = fetch_and_merge_xbox_library(&msa.access_token, Vec::new(), progress)?;
    if !outcome.titlehub_ok && !cached.is_empty() {
        return Err(ColdShelfError::AccountError(
            outcome
                .status_note
                .unwrap_or_else(|| "Xbox title history failed".to_owned()),
        ));
    }
    if let Some(ref refresh) = msa.refresh_token {
        keyring_store::store_secret(secret_key_xbox_refresh(), refresh)?;
    }
    let count = outcome.merged.len();
    emit_progress(
        progress,
        StoreKind::Xbox,
        "merging_catalog",
        count,
        Some(count),
        None,
        None,
    );
    catalog.replace_xbox_owned_games(&outcome.merged, outcome.identities.as_deref())?;
    let status_note = combine_xbox_warnings(
        outcome.status_note,
        refresh_public_game_pass_catalog(catalog, include_game_pass, progress),
    );

    let now = Utc::now();
    let sync_status = if status_note.is_none() {
        AccountSyncStatus::Complete
    } else if outcome.titlehub_ok {
        AccountSyncStatus::Partial
    } else {
        classify_account_error(status_note.as_deref().unwrap_or(""))
    };
    let info = LinkedAccountInfo {
        store: StoreKind::Xbox,
        linked: true,
        account_label: outcome.label.or_else(|| Some("Xbox Account".to_owned())),
        last_synced_at: status_note.is_none().then_some(now),
        owned_count: count,
        auth_mode: Some("oauth2_xsts".to_owned()),
        status_note,
        sync_status,
        last_sync_attempt_at: Some(now),
    };
    emit_progress(
        progress,
        StoreKind::Xbox,
        "done",
        count,
        Some(count),
        None,
        None,
    );
    Ok((info, outcome.merged))
}

/// Links an Xbox account via MSA OAuth2 + TitleHub and reports live progress.
pub fn link_xbox_oauth_code_with_progress(
    catalog: &mut ColdShelfCatalog,
    auth_code: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    link_xbox_oauth_code_with_options(catalog, auth_code, false, progress)
}

/// Links an Xbox account from an authenticated Webview session (reconciling local installs).
pub fn link_xbox_session(
    catalog: &mut ColdShelfCatalog,
    gamertag: Option<&str>,
    xuid: Option<&str>,
    access_token: Option<&str>,
    games_json: Option<&str>,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    let parsed = xbox::parse_xbox_session_payload(gamertag, xuid, access_token, games_json)?;
    let mut identities = match games_json {
        Some(raw) => xbox::parse_xbox_history_json(raw)?.identities,
        None => Vec::new(),
    };
    let cached = cached_cloud_for_store(catalog, StoreKind::Xbox)?;
    for game in &cached {
        if let Some((_, package_family_name)) = catalog.get_xbox_package_identity(&game.store_app_id)? {
            identities.push(xbox::XboxPackageIdentity {
                store_app_id: game.store_app_id.clone(),
                package_family_name,
            });
        }
    }
    let mut merged = xbox::reconcile_with_local(parsed.cloud_games);
    for game in cached {
        if !merged.iter().any(|entry| entry.store_app_id.eq_ignore_ascii_case(&game.store_app_id)) {
            merged.push(game);
        }
    }
    for identity in &mut identities {
        if let Some(game) = merged.iter().find(|game| game.store_app_id.eq_ignore_ascii_case(&identity.store_app_id)) {
            identity.store_app_id = game.store_app_id.clone();
        }
    }
    let (mut info, games) = persist_webview_session(
        catalog,
        StoreKind::Xbox,
        secret_key_xbox_session(),
        parsed.access_token.as_deref(),
        parsed.account_label,
        "Xbox Account",
        merged,
    )?;
    catalog.replace_xbox_owned_games(&games, Some(&identities))?;
    info.last_synced_at = None;
    info.sync_status = AccountSyncStatus::Partial;
    info.status_note = Some("Xbox session data may be incomplete; cached titles were retained.".to_owned());
    Ok((info, games))
}

/// Links a PlayStation Store account from an authenticated Webview session (experimental Beta; console catalog-only).
/// The legacy `games_json` argument is ignored; titles must come from the authenticated provider request.
pub fn link_playstation_session(
    catalog: &mut ColdShelfCatalog,
    online_id: Option<&str>,
    account_id: Option<&str>,
    access_token: Option<&str>,
    _games_json: Option<&str>,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    let parsed =
        playstation::parse_playstation_session_payload(online_id, account_id, access_token, None)?;
    let token = parsed.access_token.as_deref().ok_or_else(|| {
        ColdShelfError::AccountError("PlayStation session missing; sign in again".to_owned())
    })?;
    let snapshot = playstation::fetch_library_with_npsso(token)?;
    let cached = cached_cloud_for_store(catalog, StoreKind::Playstation)?;
    let cloud_games = playstation::merge_playstation_titles(snapshot.games, cached);
    let label = parsed.account_label.or(snapshot.online_id);
    let (mut info, games) = persist_webview_session(
        catalog,
        StoreKind::Playstation,
        secret_key_playstation_session(),
        parsed.access_token.as_deref(),
        label,
        "PlayStation Account",
        cloud_games,
    )?;
    info.sync_status = AccountSyncStatus::Partial;
    info.status_note = Some(
        "PlayStation (Beta): console catalog only; results may be incomplete and cached titles were retained."
            .to_owned(),
    );
    info.last_synced_at = None;
    Ok((info, games))
}

/// Links a PlayStation Store account using a user-supplied NPSSO token or `ssocookie` JSON payload (experimental Beta).
pub fn link_playstation_npsso(
    catalog: &mut ColdShelfCatalog,
    raw_npsso: &str,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    let token = playstation::extract_npsso_token(raw_npsso)?;
    let snapshot = playstation::fetch_library_with_npsso(&token)?;
    let cached = cached_cloud_for_store(catalog, StoreKind::Playstation)?;
    let cloud_games = playstation::merge_playstation_titles(snapshot.games, cached);
    let (mut info, games) = persist_webview_session(
        catalog,
        StoreKind::Playstation,
        secret_key_playstation_session(),
        Some(&token),
        snapshot.online_id,
        "PlayStation Account",
        cloud_games,
    )?;
    info.auth_mode = Some("npsso_beta".to_owned());
    info.sync_status = AccountSyncStatus::Partial;
    info.status_note = Some(
        "PlayStation (Beta): console catalog only; results may be incomplete and cached titles were retained."
            .to_owned(),
    );
    info.last_synced_at = None;
    Ok((info, games))
}

fn cached_cloud_for_store(
    catalog: &ColdShelfCatalog,
    store: StoreKind,
) -> Result<Vec<OwnedCloudGame>> {
    Ok(catalog
        .list_owned_games()?
        .into_iter()
        .filter(|g| g.store == store)
        .collect())
}

/// Refreshes owned games for a previously linked account using stored OS-keyring credentials.
pub fn refresh_account(
    catalog: &mut ColdShelfCatalog,
    info: &LinkedAccountInfo,
    scan_config: &ScanConfig,
) -> Result<LinkedAccountInfo> {
    refresh_account_with_progress(catalog, info, scan_config, None)
}

/// Refreshes owned games for a linked account while emitting live `AccountSyncProgress` updates.
pub fn refresh_account_with_progress(
    catalog: &mut ColdShelfCatalog,
    info: &LinkedAccountInfo,
    scan_config: &ScanConfig,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<LinkedAccountInfo> {
    emit_progress(progress, info.store, "authenticating", 0, None, None, None);
    let res: Result<LinkedAccountInfo> = match info.store {
        StoreKind::Steam => {
            let stored_id = keyring_store::load_secret(secret_key_steam_id64())?;
            let id = stored_id
                .as_deref()
                .or(info.account_label.as_deref())
                .ok_or_else(|| {
                    ColdShelfError::AccountError("missing SteamID64 in account metadata".to_owned())
                })?;

            let (mut games, complete) = if let Some(cookie) =
                keyring_store::load_secret(secret_key_steam_cookie())?
            {
                match steam::fetch_owned_games_from_community_page_progress(id, &cookie, progress)
                {
                    Ok(g) => (g, true),
                    Err(comm_err) => {
                        let fallback_token = keyring_store::load_secret(secret_key_steam_webapi_token())?
                            .or_else(|| steam::token_from_cookie(&cookie, id));
                        if let Some(webapi_tok) = fallback_token {
                            match steam::fetch_owned_games_with_access_token_progress(
                                id,
                                &webapi_tok,
                                progress,
                            ) {
                                Ok(g) => (g, true),
                                Err(api_err) => {
                                    return Err(ColdShelfError::AccountError(format!(
                                        "Steam community session sync failed ({comm_err}); Web API fallback failed: {api_err}"
                                    )));
                                }
                            }
                        } else {
                            return Err(comm_err);
                        }
                    }
                }
            } else if let Some(webapi_tok) =
                keyring_store::load_secret(secret_key_steam_webapi_token())?
            {
                (
                    steam::fetch_owned_games_with_access_token_progress(id, &webapi_tok, progress)?,
                    true,
                )
            } else {
                let api_key =
                    keyring_store::load_secret(&secret_key_steam_api(id))?.ok_or_else(|| {
                        ColdShelfError::AccountError(
                            "Steam session token or API key missing from OS keyring".to_owned(),
                        )
                    })?;
                (
                    steam::fetch_owned_games_with_progress(id, &api_key, progress)?,
                    true,
                )
            };

            if !complete {
                games.extend(cached_cloud_for_store(catalog, StoreKind::Steam)?);
                games.sort_by(|a, b| a.store_app_id.cmp(&b.store_app_id));
                games.dedup_by(|a, b| a.store_app_id == b.store_app_id);
            }
            catalog.replace_owned_games(StoreKind::Steam, &games)?;
            Ok(steam_refresh_info(info, games.len(), complete))
        }
        StoreKind::Gog => {
            remove_legacy_gog_token()?;
            let session = load_gog_session(secret_key_gog_session())?;
            emit_progress(
                progress,
                StoreKind::Gog,
                "fetching_pages",
                0,
                None,
                Some(1),
                None,
            );
            let games = gog::fetch_owned_games_with_progress(&session, progress)?;
            catalog.replace_owned_games(StoreKind::Gog, &games)?;
            let now = Utc::now();
            Ok(LinkedAccountInfo {
                last_synced_at: Some(now),
                owned_count: games.len(),
                status_note: None,
                sync_status: AccountSyncStatus::Complete,
                last_sync_attempt_at: Some(now),
                ..info.clone()
            })
        }
        StoreKind::Epic => {
            let refresh =
                keyring_store::load_secret(secret_key_epic_refresh())?.ok_or_else(|| {
                    ColdShelfError::AccountError("Epic token missing from OS keyring".to_owned())
                })?;
            let token = epic::refresh_access_token(&refresh)?;
            if let Some(ref new_refresh) = token.refresh_token {
                keyring_store::store_secret(secret_key_epic_refresh(), new_refresh)?;
            }
            let (games, targets) = epic::fetch_owned_games_and_targets_with_progress(&token.access_token, progress)?;
            catalog.replace_epic_owned_games(&games, &targets)?;
            let next_label = token
                .display_name
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    token
                        .account_id
                        .as_deref()
                        .and_then(|aid| epic::fetch_account_display_name(&token.access_token, aid))
                })
                .or_else(|| info.account_label.clone());
            let now = Utc::now();
            Ok(LinkedAccountInfo {
                account_label: next_label,
                last_synced_at: Some(now),
                owned_count: games.len(),
                status_note: None,
                sync_status: AccountSyncStatus::Complete,
                last_sync_attempt_at: Some(now),
                ..info.clone()
            })
        }
        StoreKind::Amazon => {
            let existing_cloud = cached_cloud_for_store(catalog, StoreKind::Amazon)?;
            let cloud_result = (|| {
                let refresh =
                    keyring_store::load_secret(secret_key_amazon_refresh())?.ok_or_else(|| {
                        ColdShelfError::AccountError(
                            "Amazon refresh token missing from OS keyring".to_owned(),
                        )
                    })?;
                let serial =
                    keyring_store::load_secret(secret_key_amazon_serial())?.ok_or_else(|| {
                        ColdShelfError::AccountError(
                            "Amazon device serial missing from OS keyring".to_owned(),
                        )
                    })?;
                let token = amazon::refresh_access_token(&refresh)?;
                amazon::fetch_entitlements_with_progress(&token, &serial, progress)
            })();
            let (cloud, status_note, sync_status) = match cloud_result {
                Ok(games) => (games, None, AccountSyncStatus::Complete),
                Err(err) => {
                    let safe = sanitize_account_error(&err.to_string());
                    let status = classify_account_error(&safe);
                    (
                        existing_cloud,
                        Some(format!(
                            "Amazon API sync fallback ({safe}); using cached and local Amazon Games catalog."
                        )),
                        status,
                    )
                }
            };
            let local_games = amazon::collect_owned_games(&scan_config.amazon_paths);
            let merged = amazon::reconcile_amazon_owned_games(cloud, local_games);
            catalog.replace_owned_games(StoreKind::Amazon, &merged)?;
            let now = Utc::now();
            Ok(LinkedAccountInfo {
                last_synced_at: if status_note.is_some() {
                    info.last_synced_at
                } else {
                    Some(now)
                },
                owned_count: merged.len(),
                status_note,
                sync_status,
                last_sync_attempt_at: Some(now),
                ..info.clone()
            })
        }
        StoreKind::Ea => {
            let mut cloud = cached_cloud_for_store(catalog, StoreKind::Ea)?;
            let mut next_label = info.account_label.clone();
            let status_note;
            let sync_status;
            if let Some(tok) = keyring_store::load_secret(secret_key_ea_session())? {
                (cloud, next_label, status_note, sync_status) = resolve_ea_refresh(
                    cloud,
                    next_label,
                    ea::fetch_owned_games_with_progress(&tok, progress),
                );
            } else {
                status_note = Some("EA session is missing; sign in again to sync the library.".to_owned());
                sync_status = AccountSyncStatus::Expired;
            }
            let merged = ea::reconcile_with_local(cloud, &scan_config.ea_paths)?;
            catalog.replace_owned_games(StoreKind::Ea, &merged)?;
            let now = Utc::now();
            Ok(LinkedAccountInfo {
                account_label: next_label,
                last_synced_at: if status_note.is_some() {
                    info.last_synced_at
                } else {
                    Some(now)
                },
                owned_count: merged.len(),
                status_note,
                sync_status,
                last_sync_attempt_at: Some(now),
                ..info.clone()
            })
        }
        StoreKind::Ubisoft => {
            let mut cloud = cached_cloud_for_store(catalog, StoreKind::Ubisoft)?;
            let mut status_note = None;
            let mut sync_status = AccountSyncStatus::Complete;
            if let Some(ticket) = keyring_store::load_large_secret(secret_key_ubisoft_session())? {
                let meta_val = keyring_store::load_secret(secret_key_ubisoft_meta())
                    .ok()
                    .flatten()
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
                let sid = meta_val
                    .as_ref()
                    .and_then(|v| v.get("sessionId"))
                    .and_then(|v| v.as_str());
                let uid = meta_val
                    .as_ref()
                    .and_then(|v| v.get("userId"))
                    .and_then(|v| v.as_str());
                match ubisoft::fetch_owned_games_with_progress(&ticket, sid, uid, progress) {
                    Ok(fetched) => cloud = fetched,
                    Err(err) => {
                        let safe = sanitize_account_error(&err.to_string());
                        eprintln!("[Ubisoft refresh] API fetch failed: {safe}");
                        sync_status = classify_account_error(&safe);
                        status_note = Some(format!(
                            "Ubisoft library sync failed ({safe}); using cached and local catalog."
                        ));
                    }
                }
            } else {
                sync_status = AccountSyncStatus::Expired;
                status_note = Some(
                    "Ubisoft session is missing; sign in again to sync the library.".to_owned(),
                );
            }
            let merged = ubisoft::reconcile_with_local(cloud, &scan_config.ubisoft_paths)?;
            catalog.replace_owned_games(StoreKind::Ubisoft, &merged)?;
            let now = Utc::now();
            Ok(LinkedAccountInfo {
                last_synced_at: if status_note.is_some() {
                    info.last_synced_at
                } else {
                    Some(now)
                },
                owned_count: merged.len(),
                status_note,
                sync_status,
                last_sync_attempt_at: Some(now),
                ..info.clone()
            })
        }
        StoreKind::Xbox => {
            let cached = cached_cloud_for_store(catalog, StoreKind::Xbox)?;
            let refresh_res = if let Ok(Some(refresh)) =
                keyring_store::load_secret(secret_key_xbox_refresh())
            {
                match xbox::refresh_msa_token(&refresh) {
                    Ok(msa) => {
                        if let Some(ref new_ref) = msa.refresh_token {
                            let _ = keyring_store::store_secret(secret_key_xbox_refresh(), new_ref);
                        }
                        match fetch_and_merge_xbox_library(
                            &msa.access_token,
                            cached.clone(),
                            progress,
                        ) {
                            Ok(outcome) => outcome,
                            Err(err) => {
                                let safe = sanitize_account_error(&err.to_string());
                                eprintln!("[Xbox refresh] XBL/XSTS auth failed: {safe}");
                                XboxCloudFetchOutcome {
                                    merged: cached,
                                    identities: None,
                                    label: info.account_label.clone(),
                                    status_note: Some(format!("Xbox cloud auth failed: {safe}")),
                                    titlehub_ok: false,
                                }
                            }
                        }
                    }
                    Err(err) => {
                        let safe = sanitize_account_error(&err.to_string());
                        eprintln!("[Xbox refresh] MSA token refresh failed: {safe}");
                        XboxCloudFetchOutcome {
                            merged: cached,
                            identities: None,
                            label: info.account_label.clone(),
                            status_note: Some(format!("Xbox token refresh failed: {safe}")),
                            titlehub_ok: false,
                        }
                    }
                }
            } else {
                use crate::stores::StoreAdapter;
                let local: Vec<OwnedCloudGame> = crate::stores::xbox::XboxAdapter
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
                let merged = xbox::merge_and_deduplicate_xbox_games(local, cached, Vec::new());
                XboxCloudFetchOutcome {
                    merged,
                    identities: None,
                    label: info.account_label.clone(),
                    status_note: Some("Xbox session is missing; sign in again to sync the library.".to_owned()),
                    titlehub_ok: false,
                }
            };
            catalog.replace_xbox_owned_games(&refresh_res.merged, refresh_res.identities.as_deref())?;
            let gp_warning = refresh_public_game_pass_catalog(
                catalog,
                scan_config.include_xbox_game_pass,
                progress,
            )
            .map(|w| sanitize_account_error(&w));
            let status_note = combine_xbox_warnings(refresh_res.status_note, gp_warning);
            let sync_status = if status_note.is_none() {
                AccountSyncStatus::Complete
            } else if refresh_res.titlehub_ok {
                AccountSyncStatus::Partial
            } else {
                classify_account_error(status_note.as_deref().unwrap_or(""))
            };
            let now = Utc::now();
            Ok(LinkedAccountInfo {
                account_label: refresh_res.label.or_else(|| info.account_label.clone()),
                last_synced_at: if status_note.is_some() {
                    info.last_synced_at
                } else {
                    Some(now)
                },
                owned_count: refresh_res.merged.len(),
                status_note,
                sync_status,
                last_sync_attempt_at: Some(now),
                ..info.clone()
            })
        }
        StoreKind::Playstation => {
            let existing_cloud = cached_cloud_for_store(catalog, StoreKind::Playstation)?;
            let npsso =
                keyring_store::load_secret(secret_key_playstation_session())?.ok_or_else(|| {
                    ColdShelfError::AccountError(
                        "PlayStation session missing; sign in again".to_owned(),
                    )
                })?;
            let snapshot = playstation::fetch_library_with_npsso(&npsso)?;
            let merged = playstation::merge_playstation_titles(snapshot.games, existing_cloud);
            catalog.replace_owned_games(StoreKind::Playstation, &merged)?;
            Ok(LinkedAccountInfo {
                last_synced_at: info.last_synced_at,
                owned_count: merged.len(),
                account_label: snapshot.online_id.or_else(|| info.account_label.clone()),
                status_note: Some(
                    "PlayStation (Beta): console catalog only; results may be incomplete and cached titles were retained."
                        .to_owned(),
                ),
                sync_status: AccountSyncStatus::Partial,
                last_sync_attempt_at: Some(Utc::now()),
                ..info.clone()
            })
        }
        StoreKind::Manual => Ok(info.clone()),
    };

    match &res {
        Ok(updated) => emit_progress(
            progress,
            info.store,
            "done",
            updated.owned_count,
            Some(updated.owned_count),
            None,
            None,
        ),
        Err(err) => emit_progress(
            progress,
            info.store,
            "error",
            0,
            None,
            None,
            Some(sanitize_account_error(&err.to_string())),
        ),
    }
    res
}

/// Deletes stored OS-keyring credentials and clears cached cloud entries for `store`.
pub fn unlink_account(
    catalog: &ColdShelfCatalog,
    store: StoreKind,
    account_label: Option<&str>,
) -> Result<()> {
    match store {
        StoreKind::Steam => {
            let stored_id = keyring_store::load_secret(secret_key_steam_id64())
                .ok()
                .flatten();
            keyring_store::delete_secrets(&[
                secret_key_steam_webapi_token(),
                secret_key_steam_id64(),
                secret_key_steam_cookie(),
            ])?;
            if let Some(id) = stored_id.as_deref().or(account_label) {
                keyring_store::delete_secret(&secret_key_steam_api(id))?;
            }
        }
        StoreKind::Gog => {
            remove_legacy_gog_token()?;
            keyring_store::delete_large_secret(secret_key_gog_session())?;
        }
        StoreKind::Epic => keyring_store::delete_secret(secret_key_epic_refresh())?,
        StoreKind::Amazon => keyring_store::delete_secrets(&[
            secret_key_amazon_refresh(),
            secret_key_amazon_serial(),
        ])?,
        StoreKind::Ea => keyring_store::delete_secret(secret_key_ea_session())?,
        StoreKind::Ubisoft => {
            keyring_store::delete_large_secret(secret_key_ubisoft_session())?;
            keyring_store::delete_secret(secret_key_ubisoft_meta())?;
        }
        StoreKind::Xbox => {
            keyring_store::delete_secrets(&[secret_key_xbox_session(), secret_key_xbox_refresh()])?
        }
        StoreKind::Playstation => keyring_store::delete_secret(secret_key_playstation_session())?,
        StoreKind::Manual => {}
    }
    catalog.clear_owned_games(store)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Platform;
    use tempfile::tempdir;

    #[test]
    fn incomplete_sync_preserves_last_complete_timestamp() {
        let previous = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let mut info = LinkedAccountInfo {
            store: StoreKind::Amazon,
            linked: true,
            account_label: None,
            last_synced_at: Some(previous),
            owned_count: 12,
            auth_mode: None,
            status_note: None,
            sync_status: AccountSyncStatus::Complete,
            last_sync_attempt_at: Some(previous),
        };
        assert_eq!(last_complete_sync(&info, &Some("cached results".into())), Some(previous));
        info.last_synced_at = None;
        assert_eq!(last_complete_sync(&info, &Some("cached results".into())), None);
        assert!(last_complete_sync(&info, &None).is_some());
    }

    #[test]
    fn ea_refresh_does_not_confuse_missing_display_name_with_missing_session() {
        let game = |id: &str| OwnedCloudGame {
            store: StoreKind::Ea, store_app_id: id.into(), title: id.into(), platform: Platform::Windows,
        };
        let (games, label, warning, status) = resolve_ea_refresh(
            vec![game("cached")], Some("previous".into()), Ok((None, vec![game("fresh")])),
        );
        assert_eq!(games[0].store_app_id, "fresh");
        assert_eq!(label.as_deref(), Some("previous"));
        assert!(warning.is_none());
        assert_eq!(status, AccountSyncStatus::Complete);
        let (games, label, warning, status) = resolve_ea_refresh(
            vec![game("cached")], Some("previous".into()),
            Err(ColdShelfError::AccountError("offline".into())),
        );
        assert_eq!(games[0].store_app_id, "cached");
        assert_eq!(label.as_deref(), Some("previous"));
        assert!(warning.unwrap().contains("using cached"));
        assert_eq!(status, AccountSyncStatus::Failed);
    }

    #[test]
    fn incomplete_steam_link_does_not_report_a_successful_sync_time() {
        let incomplete = steam_session_link_info("account".into(), 2500, false);
        assert!(incomplete.last_synced_at.is_none());
        assert!(incomplete.status_note.is_some());
        let complete = steam_session_link_info("account".into(), 2, true);
        assert!(complete.last_synced_at.is_some());
        assert!(complete.status_note.is_none());
    }

    #[test]
    fn incomplete_steam_refresh_keeps_the_previous_success_time() {
        let previous = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let mut info = steam_session_link_info("account".into(), 5, true);
        info.last_synced_at = Some(previous);
        let incomplete = steam_refresh_info(&info, 6, false);
        assert_eq!(incomplete.last_synced_at, Some(previous));
        assert!(incomplete.status_note.is_some());
        let complete = steam_refresh_info(&info, 7, true);
        assert!(complete.last_synced_at.unwrap() > previous);
        assert!(complete.status_note.is_none());
    }

    #[test]
    fn incomplete_ea_session_retains_cached_games_without_success_time() {
        let dir = tempdir().unwrap();
        let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
        let cached = OwnedCloudGame {
            store: StoreKind::Ea, store_app_id: "cached".into(), title: "Cached".into(), platform: Platform::Windows,
        };
        catalog.replace_owned_games(StoreKind::Ea, &[cached]).unwrap();
        let (info, games) = link_ea_session(
            &mut catalog, None, None, Some(r#"[{"id":"fresh","name":"Fresh"}]"#), &[],
        ).unwrap();
        assert!(games.iter().any(|game| game.store_app_id == "cached"));
        assert!(games.iter().any(|game| game.store_app_id == "fresh"));
        assert!(info.last_synced_at.is_none());
        assert!(info.status_note.is_some());
    }

    #[test]
    fn incomplete_xbox_session_retains_cached_games_and_package_identity() {
        let dir = tempdir().unwrap();
        let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
        let cached = OwnedCloudGame {
            store: StoreKind::Xbox, store_app_id: "cached".into(), title: "Cached".into(), platform: Platform::Windows,
        };
        let identity = xbox::XboxPackageIdentity {
            store_app_id: "cached".into(), package_family_name: "Studio.Game_pub".into(),
        };
        catalog.replace_xbox_owned_games(&[cached], Some(&[identity])).unwrap();
        let (info, games) = link_xbox_session(
            &mut catalog, None, None, None, Some(r#"[{"id":"fresh","name":"Fresh"}]"#),
        ).unwrap();
        assert!(games.iter().any(|game| game.store_app_id == "cached"));
        assert!(games.iter().any(|game| game.store_app_id == "fresh"));
        assert_eq!(catalog.get_xbox_package_identity("cached").unwrap().unwrap().1, "Studio.Game_pub");
        assert!(info.last_synced_at.is_none());
        assert!(info.status_note.is_some());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "uses temporary Windows Credential Manager entries"]
    fn gog_session_loads_chunked_and_legacy_credentials() {
        let key = format!("coldshelf_test_gog_{}", uuid::Uuid::new_v4());
        let result = (|| -> Result<()> {
            for cookies in ["short".to_owned(), "x".repeat(3000)] {
                let expected = gog::GogWebSession {
                    account_cookies: cookies.clone(),
                    identity_cookies: "identity".to_owned(),
                    menu_cookies: "menu".to_owned(),
                    expires_at: 123,
                };
                keyring_store::store_large_secret(&key, &serde_json::to_string(&expected)?)?;
                let actual = load_gog_session(&key)?;
                if actual.account_cookies != cookies || actual.identity_cookies != expected.identity_cookies
                    || actual.menu_cookies != expected.menu_cookies || actual.expires_at != expected.expires_at {
                    return Err(ColdShelfError::AccountError("GOG session round trip failed".to_owned()));
                }
            }
            Ok(())
        })();
        let cleanup = keyring_store::delete_large_secret(&key);
        result.unwrap();
        cleanup.unwrap();
    }

    #[test]
    fn incomplete_playstation_link_preserves_cached_titles() {
        let dir = tempdir().unwrap();
        let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
        catalog
            .replace_owned_games(
                StoreKind::Playstation,
                &[OwnedCloudGame {
                    store: StoreKind::Playstation,
                    store_app_id: "cached".to_owned(),
                    title: "Cached".to_owned(),
                    platform: Platform::Linux,
                }],
            )
            .unwrap();
        assert!(link_playstation_session(
            &mut catalog,
            Some("player"),
            None,
            None,
            Some(r#"[{"titleId":"fake"}]"#)
        )
        .is_err());
        assert_eq!(catalog.list_owned_games().unwrap().len(), 1);
    }

    #[test]
    fn xbox_history_sync_preserves_cache_only_when_history_fails() {
        let game = |id: &str| OwnedCloudGame {
            store: StoreKind::Xbox,
            store_app_id: id.to_owned(),
            title: id.to_owned(),
            platform: Platform::Windows,
        };
        let (merged, warning) = merge_xbox_sync_results(
            Ok(vec![game("played")]),
            Ok(vec![game("installed")]),
            vec![game("old")],
        );
        assert_eq!(merged.len(), 2);
        assert!(merged.iter().any(|g| g.store_app_id == "played"));
        assert!(merged.iter().any(|g| g.store_app_id == "installed"));
        assert!(warning.is_none());

        let (merged, warning) = merge_xbox_sync_results(
            Err(ColdShelfError::AccountError("offline".to_owned())),
            Ok(vec![game("installed")]),
            vec![game("old")],
        );
        assert_eq!(merged.len(), 2);
        assert!(merged.iter().any(|g| g.store_app_id == "old"));
        assert!(warning.unwrap().contains("offline"));
    }

    #[test]
    fn amazon_fallback_preserves_local_catalog_and_reconciles() {
        let dir = tempdir().unwrap();
        let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
        catalog
            .replace_owned_games(
                StoreKind::Amazon,
                &[OwnedCloudGame {
                    store: StoreKind::Amazon,
                    store_app_id: "amzn-cached".to_owned(),
                    title: "Cached Game".to_owned(),
                    platform: Platform::Windows,
                }],
            )
            .unwrap();

        let (info, merged) = link_amazon_with_fallback(
            &mut catalog,
            &[dir.path().to_path_buf()],
            vec![OwnedCloudGame {
                store: StoreKind::Amazon,
                store_app_id: "amzn-cloud-1".to_owned(),
                title: "Cloud Prime Game".to_owned(),
                platform: Platform::Windows,
            }],
            Some("OAuth redirect not registered; local catalog preserved".to_owned()),
        )
        .unwrap();

        assert!(!info.linked);
        assert!(info.last_synced_at.is_none());
        assert_eq!(info.owned_count, merged.len());
        assert!(merged.iter().any(|g| g.title == "Cached Game"));
        assert!(merged.iter().any(|g| g.title == "Cloud Prime Game"));
        assert!(info
            .status_note
            .as_deref()
            .unwrap()
            .contains("local catalog preserved"));

        catalog.clear_owned_games(StoreKind::Amazon).unwrap();
        assert!(catalog.list_owned_games().unwrap().is_empty());
    }

    #[test]
    fn sanitize_account_error_strips_query_tokens_and_redacts_secrets() {
        let raw = "Request https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/?key=SECRETKEY123&steamid=76561198000000001 failed; \
            redirect=https://accounts.ea.com/connect/auth#access_token=EA_TOK_999; \
            steamLoginSecure=76561198000000001||JWT_SECRET; npsso=PSN_NPSSO_ABC; \
            Authorization: Bearer BEARER_XYZ; Authorization: Basic BASE64_CRED; \
            Ubi_v1 t=UBI_TICKET_1; XBL3.0 x=12345;XSTS_TOK; Cookie: sessionid=abc; other=def";
        let sanitized = sanitize_account_error(raw);
        for secret in [
            "SECRETKEY123",
            "EA_TOK_999",
            "JWT_SECRET",
            "PSN_NPSSO_ABC",
            "BEARER_XYZ",
            "BASE64_CRED",
            "UBI_TICKET_1",
            "XSTS_TOK",
            "sessionid=abc",
        ] {
            assert!(!sanitized.contains(secret), "leaked secret '{secret}' in '{sanitized}'");
        }
        assert!(sanitized.contains("https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/"));
        assert!(sanitized.contains("[REDACTED]"));

        let normal = "Steam returned HTTP 503 Service Unavailable";
        assert_eq!(sanitize_account_error(normal), normal);
    }

    #[test]
    fn classify_account_error_distinguishes_expired_from_transient_failures() {
        for err in [
            "GOG library page 1 failed: HTTP 401",
            "Epic token refresh failed: HTTP 403",
            "GOG session expired; sign in again",
            "Steam session token or API key missing from OS keyring",
            "PlayStation session missing; sign in again",
            "Ubisoft session is missing; sign in again to sync the library.",
            "GOG sign-in must be renewed for the web session.",
            "invalid_grant",
        ] {
            assert_eq!(
                classify_account_error(err),
                AccountSyncStatus::Expired,
                "expected Expired for '{err}'"
            );
        }

        for err in [
            "GOG library page 2 failed: HTTP 500",
            "Request timed out",
            "GOG library contains hidden products; synchronization cannot safely replace the cache",
            "GOG library pagination changed during synchronization",
        ] {
            assert_eq!(
                classify_account_error(err),
                AccountSyncStatus::Failed,
                "expected Failed for '{err}'"
            );
        }
    }

    #[test]
    fn build_failed_sync_account_preserves_last_complete_sync_and_count() {
        let prev = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let base = LinkedAccountInfo {
            store: StoreKind::Gog,
            linked: true,
            account_label: Some("Archivist".to_owned()),
            last_synced_at: Some(prev),
            owned_count: 84,
            auth_mode: Some("webview_session".to_owned()),
            status_note: None,
            sync_status: AccountSyncStatus::Complete,
            last_sync_attempt_at: Some(prev),
        };

        let expired = build_failed_sync_account(
            base.clone(),
            "GOG session check failed: HTTP 401 with Cookie: gog-al=SECRET_COOKIE",
        );
        assert_eq!(expired.sync_status, AccountSyncStatus::Expired);
        assert_eq!(expired.last_synced_at, Some(prev));
        assert_eq!(expired.owned_count, 84);
        assert!(expired.last_sync_attempt_at.is_some());
        let exp_note = expired.status_note.as_deref().unwrap();
        assert!(!exp_note.contains("SECRET_COOKIE"));
        assert!(exp_note.contains("Session expired or missing"));

        let failed = build_failed_sync_account(base, "Network error: connection reset");
        assert_eq!(failed.sync_status, AccountSyncStatus::Failed);
        assert_eq!(failed.last_synced_at, Some(prev));
        assert_eq!(failed.owned_count, 84);
        assert!(failed
            .status_note
            .as_deref()
            .unwrap()
            .contains("Synchronization failed"));
    }

    #[test]
    fn legacy_linked_account_json_without_sync_status_deserializes_to_unknown() {
        let legacy_json = r#"{
            "store": "steam",
            "linked": true,
            "accountLabel": "LegacyUser",
            "lastSyncedAt": "2026-12-01T10:00:00Z",
            "ownedCount": 12,
            "authMode": "webview_session",
            "statusNote": null
        }"#;
        let parsed: LinkedAccountInfo = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(parsed.sync_status, AccountSyncStatus::Unknown);
        assert!(parsed.last_sync_attempt_at.is_none());
        assert_eq!(parsed.owned_count, 12);
    }

    #[test]
    fn partial_and_failed_refreshes_do_not_replace_complete_cached_catalog() {
        let dir = tempdir().unwrap();
        let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();

        let previous_sync = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let ea_cached = OwnedCloudGame {
            store: StoreKind::Ea,
            store_app_id: "ea-complete-1".to_owned(),
            title: "Complete EA Game".to_owned(),
            platform: Platform::Windows,
        };
        catalog.replace_owned_games(StoreKind::Ea, &[ea_cached]).unwrap();

        let (ea_info, ea_games) =
            link_ea_session(&mut catalog, Some("EAUser"), None, Some("[]"), &[]).unwrap();
        assert_eq!(ea_info.sync_status, AccountSyncStatus::Partial);
        assert!(ea_info.last_synced_at.is_none());
        assert!(ea_games.iter().any(|g| g.store_app_id == "ea-complete-1"));

        let xb_cached = OwnedCloudGame {
            store: StoreKind::Xbox,
            store_app_id: "xb-complete-1".to_owned(),
            title: "Complete Xbox Game".to_owned(),
            platform: Platform::Windows,
        };
        catalog
            .replace_xbox_owned_games(
                &[xb_cached],
                Some(&[xbox::XboxPackageIdentity {
                    store_app_id: "xb-complete-1".to_owned(),
                    package_family_name: "Studio.Xbox_pub".to_owned(),
                }]),
            )
            .unwrap();
        let (xb_info, xb_games) =
            link_xbox_session(&mut catalog, Some("Gamertag"), None, None, Some("[]")).unwrap();
        assert_eq!(xb_info.sync_status, AccountSyncStatus::Partial);
        assert!(xb_info.last_synced_at.is_none());
        assert!(xb_games.iter().any(|g| g.store_app_id == "xb-complete-1"));
        assert_eq!(
            catalog
                .get_xbox_package_identity("xb-complete-1")
                .unwrap()
                .unwrap()
                .1,
            "Studio.Xbox_pub"
        );

        let steam_prev = LinkedAccountInfo {
            store: StoreKind::Steam,
            linked: true,
            account_label: Some("SteamUser".to_owned()),
            last_synced_at: Some(previous_sync),
            owned_count: 5,
            auth_mode: Some("webview_session".to_owned()),
            status_note: None,
            sync_status: AccountSyncStatus::Complete,
            last_sync_attempt_at: Some(previous_sync),
        };
        let steam_partial = steam_refresh_info(&steam_prev, 5, false);
        assert_eq!(steam_partial.sync_status, AccountSyncStatus::Partial);
        assert_eq!(steam_partial.last_synced_at, Some(previous_sync));
    }
}
