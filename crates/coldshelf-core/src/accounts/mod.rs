//! Optional store account linking & owned-library synchronization.
//!
//! All API keys and OAuth tokens are persisted exclusively inside OS-native keyrings
//! (`Windows Credential Manager` / `Linux Secret Service`) — never in plaintext settings
//! or inside physical archive media.

pub mod amazon;
pub mod epic;
pub mod gog;
pub mod keyring_store;
pub mod steam;

use crate::catalog::ColdShelfCatalog;
use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, StoreKind};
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

fn secret_key_gog_refresh() -> &'static str {
    "gog_refresh_token"
}

fn secret_key_epic_refresh() -> &'static str {
    "epic_refresh_token"
}

/// Links a Steam account by saving the API key in the OS keyring and syncing owned games.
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
    catalog.replace_owned_games(StoreKind::Steam, &games)?;

    let info = LinkedAccountInfo {
        store: StoreKind::Steam,
        linked: true,
        account_label: Some(id.to_owned()),
        last_synced_at: Some(Utc::now()),
        owned_count: games.len(),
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
    let games = gog::fetch_owned_games(&token.access_token)?;
    catalog.replace_owned_games(StoreKind::Gog, &games)?;

    let info = LinkedAccountInfo {
        store: StoreKind::Gog,
        linked: true,
        account_label: token.user_id.or_else(|| Some("GOG Account".to_owned())),
        last_synced_at: Some(Utc::now()),
        owned_count: games.len(),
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
    };
    Ok((info, games))
}

/// Syncs Amazon Games owned titles from local Amazon Games SQLite databases.
pub fn sync_amazon_local(
    catalog: &mut ColdShelfCatalog,
    custom_paths: &[PathBuf],
) -> Result<(LinkedAccountInfo, Vec<OwnedCloudGame>)> {
    let games = amazon::collect_owned_games(custom_paths);
    catalog.replace_owned_games(StoreKind::Amazon, &games)?;
    let info = LinkedAccountInfo {
        store: StoreKind::Amazon,
        linked: !games.is_empty(),
        account_label: Some("Local Amazon SQLite".to_owned()),
        last_synced_at: Some(Utc::now()),
        owned_count: games.len(),
    };
    Ok((info, games))
}

/// Refreshes owned games for a previously linked account using stored OS-keyring credentials.
pub fn refresh_account(
    catalog: &mut ColdShelfCatalog,
    info: &LinkedAccountInfo,
    amazon_paths: &[PathBuf],
) -> Result<LinkedAccountInfo> {
    match info.store {
        StoreKind::Steam => {
            let id = info.account_label.as_deref().ok_or_else(|| {
                ColdShelfError::AccountError("missing SteamID64 in account metadata".to_owned())
            })?;
            let api_key = keyring_store::load_secret(&secret_key_steam_api(id))?.ok_or_else(|| {
                ColdShelfError::AccountError("Steam API key missing from OS keyring".to_owned())
            })?;
            let games = steam::fetch_owned_games(id, &api_key)?;
            catalog.replace_owned_games(StoreKind::Steam, &games)?;
            Ok(LinkedAccountInfo {
                last_synced_at: Some(Utc::now()),
                owned_count: games.len(),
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
                ..info.clone()
            })
        }
        StoreKind::Amazon => {
            let (updated, _) = sync_amazon_local(catalog, amazon_paths)?;
            Ok(updated)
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
            if let Some(id) = account_label {
                keyring_store::delete_secret(&secret_key_steam_api(id))?;
            }
        }
        StoreKind::Gog => keyring_store::delete_secret(secret_key_gog_refresh())?,
        StoreKind::Epic => keyring_store::delete_secret(secret_key_epic_refresh())?,
        StoreKind::Amazon | StoreKind::Manual => {}
    }
    catalog.clear_owned_games(store)
}
