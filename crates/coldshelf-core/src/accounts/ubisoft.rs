//! Clean-room Ubisoft Connect Webview session parser and local library reconciliation.

use crate::error::Result;
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use crate::stores::ubisoft::UbisoftAdapter;
use crate::stores::StoreAdapter;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UbisoftGameRow {
    #[serde(alias = "spaceId", alias = "productId", alias = "uplayId")]
    id: Option<String>,
    #[serde(alias = "title", alias = "displayName")]
    name: Option<String>,
}

/// Official Ubisoft Connect login URL opened inside ColdShelf's isolated auth webview.
pub fn login_url() -> &'static str {
    "https://connect.ubisoft.com/login"
}

/// Parses JSON game entries captured from an authenticated Ubisoft webview session.
pub fn parse_ubisoft_games_json(raw_json: &str) -> Result<Vec<OwnedCloudGame>> {
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<UbisoftGameRow> = serde_json::from_str(trimmed)?;
    let mut out: Vec<OwnedCloudGame> = rows
        .into_iter()
        .filter_map(|r| {
            let id = r.id.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())?;
            let title = r
                .name
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| id.clone());
            Some(OwnedCloudGame {
                store: StoreKind::Ubisoft,
                store_app_id: id,
                title,
                platform: Platform::current(),
            })
        })
        .collect();
    out.sort_by_key(|g| g.title.to_lowercase());
    out.dedup_by(|a, b| a.store_app_id == b.store_app_id);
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
) -> Vec<OwnedCloudGame> {
    let local = UbisoftAdapter.scan_games(custom_paths).unwrap_or_default();
    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    for g in local.into_iter().map(|e| OwnedCloudGame {
        store: StoreKind::Ubisoft,
        store_app_id: e.store_app_id,
        title: e.title,
        platform: e.platform,
    }) {
        by_id.insert(g.store_app_id.clone(), g);
    }
    for g in cloud_games {
        by_id.entry(g.store_app_id.clone()).or_insert(g);
    }
    let mut merged: Vec<OwnedCloudGame> = by_id.into_values().collect();
    merged.sort_by_key(|g| g.title.to_lowercase());
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
