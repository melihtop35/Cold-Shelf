//! Store account linking & owned-library synchronization.
//!
//! All API keys and OAuth tokens are persisted exclusively inside OS-native keyrings
//! (`Windows Credential Manager` / `Linux Secret Service`) — never in plaintext settings
//! or inside physical archive media.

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

fn secret_key_gog_refresh() -> &'static str {
    "gog_refresh_token"
}

fn secret_key_epic_refresh() -> &'static str {
    "epic_refresh_token"
}

fn secret_key_amazon_refresh() -> &'static str {
    "amazon_refresh_token"
}

fn secret_key_ea_session() -> &'static str {
    "ea_session_token"
}

fn secret_key_ubisoft_session() -> &'static str {
    "ubisoft_session_token"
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
        keyring_store::store_secret(secret_key, tok)?;
    }
    catalog.replace_owned_games(store, &games)?;
    let info = LinkedAccountInfo {
        store,
        linked: true,
        account_label: Some(account_label.unwrap_or_else(|| default_label.to_owned())),
        last_synced_at: Some(Utc::now()),
        owned_count: games.len(),
        auth_mode: Some("webview_session".to_owned()),
        status_note: None,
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

    let info = LinkedAccountInfo {
        store: StoreKind::Steam,
        linked: true,
        account_label: Some(id.to_owned()),
        last_synced_at: Some(Utc::now()),
        owned_count: games.len(),
        auth_mode: Some("api_key".to_owned()),
        status_note: None,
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
    let parsed =
        steam::parse_steam_session_payload(steam_id64, persona_name, access_token, fallback_games_json)?;
    let id = parsed.steam_id64;
    let clean_persona = parsed.persona_name;
    let clean_token = parsed.access_token;
    let fallback_games = parsed.fallback_games;

    let games = if let Some(ref tok) = clean_token {
        keyring_store::store_secret(secret_key_steam_webapi_token(), tok)?;
        keyring_store::store_secret(secret_key_steam_id64(), &id)?;
        match steam::fetch_owned_games_with_access_token(&id, tok) {
            Ok(fetched) if !fetched.is_empty() => fetched,
            Ok(_) | Err(_) if !fallback_games.is_empty() => fallback_games,
            Ok(empty) => empty,
            Err(e) => return Err(e),
        }
    } else if !fallback_games.is_empty() {
        keyring_store::store_secret(secret_key_steam_id64(), &id)?;
        fallback_games
    } else {
        return Err(ColdShelfError::AccountError(
            "Steam session did not yield an access token or owned games list".to_owned(),
        ));
    };

    catalog.replace_owned_games(StoreKind::Steam, &games)?;
    let label = clean_persona.unwrap_or_else(|| id.clone());
    let info = LinkedAccountInfo {
        store: StoreKind::Steam,
        linked: true,
        account_label: Some(label),
        last_synced_at: Some(Utc::now()),
        owned_count: games.len(),
        auth_mode: Some("webview_session".to_owned()),
        status_note: None,
    };
    Ok((info, games))
}

/// Links a GOG account from an OAuth2 authorization code and stores refresh token in OS keyring.
pub fn link_gog_account(
    catalog: &mut ColdShelfCatalog,
    auth_code: &str,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    let token = gog::exchange_code(auth_code)?;
    if let Some(ref refresh) = token.refresh_token {
        keyring_store::store_secret(secret_key_gog_refresh(), refresh)?;
    }
    let display_name = gog::fetch_user_display_name(&token.access_token);
    let games = gog::fetch_owned_games(&token.access_token)?;
    catalog.replace_owned_games(StoreKind::Gog, &games)?;

    let info = LinkedAccountInfo {
        store: StoreKind::Gog,
        linked: true,
        account_label: display_name
            .or(token.user_id)
            .or_else(|| Some("GOG Account".to_owned())),
        last_synced_at: Some(Utc::now()),
        owned_count: games.len(),
        auth_mode: Some("oauth2".to_owned()),
        status_note: None,
    };
    Ok((info, games))
}

/// Links an Epic Games account from an OAuth2 authorization code and stores refresh token in OS keyring.
pub fn link_epic_account(
    catalog: &mut ColdShelfCatalog,
    auth_code: &str,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    let token = epic::exchange_code(auth_code)?;
    if let Some(ref refresh) = token.refresh_token {
        keyring_store::store_secret(secret_key_epic_refresh(), refresh)?;
    }
    let games = epic::fetch_owned_games(&token.access_token)?;
    catalog.replace_owned_games(StoreKind::Epic, &games)?;

    let label = token
        .display_name
        .or(token.account_id)
        .unwrap_or_else(|| "Epic Account".to_owned());
    let info = LinkedAccountInfo {
        store: StoreKind::Epic,
        linked: true,
        account_label: Some(label),
        last_synced_at: Some(Utc::now()),
        owned_count: games.len(),
        auth_mode: Some("oauth2".to_owned()),
        status_note: None,
    };
    Ok((info, games))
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
    let has_cloud = !cloud_games.is_empty();
    let merged = amazon::reconcile_amazon_owned_games(cloud_games, local_games);
    catalog.replace_owned_games(StoreKind::Amazon, &merged)?;

    let info = LinkedAccountInfo {
        store: StoreKind::Amazon,
        linked: !merged.is_empty() || has_cloud || status_note.is_some(),
        account_label: Some("Amazon Account".to_owned()),
        last_synced_at: Some(Utc::now()),
        owned_count: merged.len(),
        auth_mode: Some("webview_session".to_owned()),
        status_note,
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
    let parsed = ea::parse_ea_session_payload(account_label, access_token, games_json)?;
    let merged = ea::reconcile_with_local(parsed.cloud_games, custom_paths);
    persist_webview_session(
        catalog,
        StoreKind::Ea,
        secret_key_ea_session(),
        parsed.access_token.as_deref(),
        parsed.account_label,
        "EA Account",
        merged,
    )
}

/// Links a Ubisoft Connect account from an authenticated Webview session and reconciles local installs.
pub fn link_ubisoft_session(
    catalog: &mut ColdShelfCatalog,
    account_label: Option<&str>,
    session_token: Option<&str>,
    games_json: Option<&str>,
    custom_paths: &[PathBuf],
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    let parsed = ubisoft::parse_ubisoft_session_payload(account_label, session_token, games_json)?;
    let merged = ubisoft::reconcile_with_local(parsed.cloud_games, custom_paths);
    persist_webview_session(
        catalog,
        StoreKind::Ubisoft,
        secret_key_ubisoft_session(),
        parsed.session_token.as_deref(),
        parsed.account_label,
        "Ubisoft Account",
        merged,
    )
}

/// Links an Xbox account via MSA OAuth2 authorization code -> XBL -> XSTS -> TitleHub
/// and merges with local installed Xbox titles.
pub fn link_xbox_oauth_code(
    catalog: &mut ColdShelfCatalog,
    auth_code: &str,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    let msa = xbox::exchange_msa_code(auth_code)?;
    if let Some(ref refresh) = msa.refresh_token {
        keyring_store::store_secret(secret_key_xbox_refresh(), refresh)?;
    }
    let xbl = xbox::authenticate_xbl_user(&msa.access_token)?;
    let xsts = xbox::authorize_xsts(&xbl)?;
    let cloud = xbox::fetch_titlehub_games(&xsts).unwrap_or_default();
    let merged = xbox::reconcile_with_local(cloud);
    catalog.replace_owned_games(StoreKind::Xbox, &merged)?;

    let label = xsts.gamertag.unwrap_or(xsts.xuid);
    let info = LinkedAccountInfo {
        store: StoreKind::Xbox,
        linked: true,
        account_label: Some(label),
        last_synced_at: Some(Utc::now()),
        owned_count: merged.len(),
        auth_mode: Some("oauth2_xsts".to_owned()),
        status_note: None,
    };
    Ok((info, merged))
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
    let merged = xbox::reconcile_with_local(parsed.cloud_games);
    persist_webview_session(
        catalog,
        StoreKind::Xbox,
        secret_key_xbox_session(),
        parsed.access_token.as_deref(),
        parsed.account_label,
        "Xbox Account",
        merged,
    )
}

/// Links a PlayStation Store account from an authenticated Webview session (catalog-only; archiving disabled).
pub fn link_playstation_session(
    catalog: &mut ColdShelfCatalog,
    online_id: Option<&str>,
    account_id: Option<&str>,
    access_token: Option<&str>,
    games_json: Option<&str>,
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    let parsed =
        playstation::parse_playstation_session_payload(online_id, account_id, access_token, games_json)?;
    let cloud_games = if parsed.cloud_games.is_empty() {
        parsed
            .access_token
            .as_deref()
            .map(playstation::fetch_titles_with_npsso)
            .unwrap_or_default()
    } else {
        parsed.cloud_games
    };
    persist_webview_session(
        catalog,
        StoreKind::Playstation,
        secret_key_playstation_session(),
        parsed.access_token.as_deref(),
        parsed.account_label,
        "PlayStation Account",
        cloud_games,
    )
}

fn cached_cloud_for_store(catalog: &ColdShelfCatalog, store: StoreKind) -> Result<Vec<OwnedCloudGame>> {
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
    match info.store {
        StoreKind::Steam => {
            let stored_id = keyring_store::load_secret(secret_key_steam_id64())?;
            let id = stored_id
                .as_deref()
                .or(info.account_label.as_deref())
                .ok_or_else(|| {
                    ColdShelfError::AccountError("missing SteamID64 in account metadata".to_owned())
                })?;

            let games = if let Some(webapi_tok) =
                keyring_store::load_secret(secret_key_steam_webapi_token())?
            {
                steam::fetch_owned_games_with_access_token(id, &webapi_tok)?
            } else {
                let api_key = keyring_store::load_secret(&secret_key_steam_api(id))?.ok_or_else(|| {
                    ColdShelfError::AccountError(
                        "Steam session token or API key missing from OS keyring".to_owned(),
                    )
                })?;
                steam::fetch_owned_games(id, &api_key)?
            };

            catalog.replace_owned_games(StoreKind::Steam, &games)?;
            Ok(LinkedAccountInfo {
                last_synced_at: Some(Utc::now()),
                owned_count: games.len(),
                status_note: None,
                ..info.clone()
            })
        }
        StoreKind::Gog => {
            let refresh =
                keyring_store::load_secret(secret_key_gog_refresh())?.ok_or_else(|| {
                    ColdShelfError::AccountError("GOG token missing from OS keyring".to_owned())
                })?;
            let token = gog::refresh_access_token(&refresh)?;
            if let Some(ref new_refresh) = token.refresh_token {
                keyring_store::store_secret(secret_key_gog_refresh(), new_refresh)?;
            }
            let games = gog::fetch_owned_games(&token.access_token)?;
            catalog.replace_owned_games(StoreKind::Gog, &games)?;
            Ok(LinkedAccountInfo {
                last_synced_at: Some(Utc::now()),
                owned_count: games.len(),
                status_note: None,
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
            let games = epic::fetch_owned_games(&token.access_token)?;
            catalog.replace_owned_games(StoreKind::Epic, &games)?;
            Ok(LinkedAccountInfo {
                last_synced_at: Some(Utc::now()),
                owned_count: games.len(),
                status_note: None,
                ..info.clone()
            })
        }
        StoreKind::Amazon => {
            let existing_cloud = cached_cloud_for_store(catalog, StoreKind::Amazon)?;
            let local_games = amazon::collect_owned_games(&scan_config.amazon_paths);
            let merged = amazon::reconcile_amazon_owned_games(existing_cloud, local_games);
            catalog.replace_owned_games(StoreKind::Amazon, &merged)?;
            Ok(LinkedAccountInfo {
                last_synced_at: Some(Utc::now()),
                owned_count: merged.len(),
                ..info.clone()
            })
        }
        StoreKind::Ea => {
            let existing_cloud = cached_cloud_for_store(catalog, StoreKind::Ea)?;
            let merged = ea::reconcile_with_local(existing_cloud, &scan_config.ea_paths);
            catalog.replace_owned_games(StoreKind::Ea, &merged)?;
            Ok(LinkedAccountInfo {
                last_synced_at: Some(Utc::now()),
                owned_count: merged.len(),
                ..info.clone()
            })
        }
        StoreKind::Ubisoft => {
            let existing_cloud = cached_cloud_for_store(catalog, StoreKind::Ubisoft)?;
            let merged = ubisoft::reconcile_with_local(existing_cloud, &scan_config.ubisoft_paths);
            catalog.replace_owned_games(StoreKind::Ubisoft, &merged)?;
            Ok(LinkedAccountInfo {
                last_synced_at: Some(Utc::now()),
                owned_count: merged.len(),
                ..info.clone()
            })
        }
        StoreKind::Xbox => {
            let mut cloud = cached_cloud_for_store(catalog, StoreKind::Xbox)?;
            if let Ok(Some(refresh)) = keyring_store::load_secret(secret_key_xbox_refresh()) {
                if let Ok(msa) = xbox::refresh_msa_token(&refresh) {
                    if let Some(ref new_ref) = msa.refresh_token {
                        let _ = keyring_store::store_secret(secret_key_xbox_refresh(), new_ref);
                    }
                    if let Ok(xbl) = xbox::authenticate_xbl_user(&msa.access_token) {
                        if let Ok(xsts) = xbox::authorize_xsts(&xbl) {
                            if let Ok(fetched) = xbox::fetch_titlehub_games(&xsts) {
                                if !fetched.is_empty() {
                                    cloud = fetched;
                                }
                            }
                        }
                    }
                }
            }
            let merged = xbox::reconcile_with_local(cloud);
            catalog.replace_owned_games(StoreKind::Xbox, &merged)?;
            Ok(LinkedAccountInfo {
                last_synced_at: Some(Utc::now()),
                owned_count: merged.len(),
                ..info.clone()
            })
        }
        StoreKind::Playstation => {
            let mut existing_cloud = cached_cloud_for_store(catalog, StoreKind::Playstation)?;
            if existing_cloud.is_empty() {
                if let Ok(Some(npsso)) = keyring_store::load_secret(secret_key_playstation_session())
                {
                    let fetched = playstation::fetch_titles_with_npsso(&npsso);
                    if !fetched.is_empty() {
                        catalog.replace_owned_games(StoreKind::Playstation, &fetched)?;
                        existing_cloud = fetched;
                    }
                }
            }
            Ok(LinkedAccountInfo {
                last_synced_at: Some(Utc::now()),
                owned_count: existing_cloud.len(),
                ..info.clone()
            })
        }
        StoreKind::Manual => Ok(info.clone()),
    }
}

/// Deletes stored OS-keyring credentials and clears cached cloud entries for `store`.
pub fn unlink_account(
    catalog: &ColdShelfCatalog,
    store: StoreKind,
    account_label: Option<&str>,
) -> Result<()> {
    match store {
        StoreKind::Steam => {
            let stored_id = keyring_store::load_secret(secret_key_steam_id64()).ok().flatten();
            keyring_store::delete_secrets(&[
                secret_key_steam_webapi_token(),
                secret_key_steam_id64(),
            ])?;
            if let Some(id) = stored_id.as_deref().or(account_label) {
                keyring_store::delete_secret(&secret_key_steam_api(id))?;
            }
        }
        StoreKind::Gog => keyring_store::delete_secret(secret_key_gog_refresh())?,
        StoreKind::Epic => keyring_store::delete_secret(secret_key_epic_refresh())?,
        StoreKind::Amazon => keyring_store::delete_secret(secret_key_amazon_refresh())?,
        StoreKind::Ea => keyring_store::delete_secret(secret_key_ea_session())?,
        StoreKind::Ubisoft => keyring_store::delete_secret(secret_key_ubisoft_session())?,
        StoreKind::Xbox => keyring_store::delete_secrets(&[
            secret_key_xbox_session(),
            secret_key_xbox_refresh(),
        ])?,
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
    fn amazon_fallback_preserves_local_catalog_and_reconciles() {
        let dir = tempdir().unwrap();
        let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();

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

        assert!(info.linked);
        assert!(info.owned_count >= 1);
        assert!(merged.iter().any(|g| g.title == "Cloud Prime Game"));
        assert!(info
            .status_note
            .as_deref()
            .unwrap()
            .contains("local catalog preserved"));

        catalog.clear_owned_games(StoreKind::Amazon).unwrap();
        assert!(catalog.list_owned_games().unwrap().is_empty());
    }
}
