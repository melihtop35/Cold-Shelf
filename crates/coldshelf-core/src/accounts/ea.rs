//! Clean-room EA Games Webview session parser and local library reconciliation.

use crate::error::Result;
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use crate::stores::ea::EaAdapter;
use crate::stores::StoreAdapter;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EaGameRow {
    #[serde(alias = "contentId", alias = "offerId", alias = "gameId")]
    id: Option<String>,
    #[serde(alias = "title", alias = "displayName", alias = "gameName")]
    name: Option<String>,
}

/// Official EA login URL opened inside ColdShelf's isolated auth webview.
pub fn login_url() -> &'static str {
    "https://www.ea.com/login"
}

/// Parses JSON entitlements captured from an authenticated EA webview session.
pub fn parse_ea_games_json(raw_json: &str) -> Result<Vec<OwnedCloudGame>> {
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<EaGameRow> = serde_json::from_str(trimmed)?;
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
                store: StoreKind::Ea,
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
pub struct ParsedEaSession {
    pub account_label: Option<String>,
    pub access_token: Option<String>,
    pub cloud_games: Vec<OwnedCloudGame>,
}

/// Validates and normalizes captured EA Webview session metadata and game list.
pub fn parse_ea_session_payload(
    account_label: Option<&str>,
    access_token: Option<&str>,
    games_json: Option<&str>,
) -> Result<ParsedEaSession> {
    let account_label = account_label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let access_token = access_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let cloud_games = match games_json {
        Some(raw) if !raw.trim().is_empty() => parse_ea_games_json(raw)?,
        _ => Vec::new(),
    };
    Ok(ParsedEaSession {
        account_label,
        access_token,
        cloud_games,
    })
}

/// Reconciles cloud-discovered EA titles with locally scanned EA installs.
pub fn reconcile_with_local(
    cloud_games: Vec<OwnedCloudGame>,
    custom_paths: &[PathBuf],
) -> Vec<OwnedCloudGame> {
    let local = EaAdapter.scan_games(custom_paths).unwrap_or_default();
    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    for g in local.into_iter().map(|e| OwnedCloudGame {
        store: StoreKind::Ea,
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
    fn parses_ea_session_payload_cleanly() {
        let raw = r#"[{"id":"10112233","name":"Mass Effect Legendary"},{"contentId":"109988","title":"Dead Space"}]"#;
        let parsed = parse_ea_session_payload(Some("Commander"), Some("ea_tok_1"), Some(raw)).unwrap();
        assert_eq!(parsed.account_label.as_deref(), Some("Commander"));
        assert_eq!(parsed.access_token.as_deref(), Some("ea_tok_1"));
        assert_eq!(parsed.cloud_games.len(), 2);
        assert_eq!(parsed.cloud_games[0].store, StoreKind::Ea);
        assert_eq!(parsed.cloud_games[0].title, "Dead Space");
    }
}
