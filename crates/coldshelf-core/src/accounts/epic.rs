//! Clean-room Epic Games OAuth2 authorization code exchange & owned entitlements parser.

use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use serde::Deserialize;

const EPIC_AUTH_HEADER: &str = "MzRhMDJjZjhmNDQxNGUyOWIxNTkyMTg3NmRhMzZmOWE6ZGFhZmJjY2M3Mzc3NDUwMzlkZmZlNTNkOTRmYzc2Y2Y=";

#[derive(Debug, Deserialize)]
pub struct EpicTokenResponse {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub account_id: Option<String>,
    pub display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpicAssetRow {
    app_name: Option<String>,
    catalog_item_id: Option<String>,
    namespace: Option<String>,
}

/// Returns the Epic Games login redirect URL for obtaining an authorization code.
pub fn authorization_url() -> &'static str {
    "https://www.epicgames.com/id/login?redirectUrl=https%3A%2F%2Fwww.epicgames.com%2Fid%2Fapi%2Fredirect%3FclientId%3D34a02cf8f4414e29b15921876da36f9a%26responseType%3Dcode"
}

/// Exchanges an Epic authorization code for OAuth2 tokens.
pub fn exchange_code(authorization_code: &str) -> Result<EpicTokenResponse> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    let resp = client
        .post("https://account-public-service-prod03.ol.epicgames.com/account/api/oauth/token")
        .header("Authorization", format!("Basic {EPIC_AUTH_HEADER}"))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", authorization_code.trim()),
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

/// Parses Epic launcher assets JSON array into `OwnedCloudGame` entries.
pub fn parse_assets_json(body: &str) -> Result<Vec<OwnedCloudGame>> {
    let rows: Vec<EpicAssetRow> = serde_json::from_str(body)?;
    let mut games: Vec<OwnedCloudGame> = rows
        .into_iter()
        .filter_map(|row| {
            let app_id = row.app_name.or(row.catalog_item_id)?;
            let title = row
                .namespace
                .filter(|ns| !ns.is_empty() && ns != "ue")
                .map(|_| app_id.clone())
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
    Ok(games)
}

/// Fetches owned Epic Games launcher assets using an active OAuth access token.
pub fn fetch_owned_games(access_token: &str) -> Result<Vec<OwnedCloudGame>> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    let resp = client
        .get("https://launcher-public-service-prod06.ol.epicgames.com/launcher/api/public/assets/Windows")
        .bearer_auth(access_token)
        .send()
        .map_err(|e| ColdShelfError::Http(e.to_string()))?;

    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "Epic library request failed: HTTP {}",
            resp.status()
        )));
    }
    let body = resp.text().map_err(|e| ColdShelfError::Http(e.to_string()))?;
    parse_assets_json(&body)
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
}
