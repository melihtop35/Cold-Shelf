//! Clean-room Xbox / Microsoft account session parser (catalog-only; archiving disabled).

use crate::error::Result;
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use crate::stores::xbox::XboxAdapter;
use crate::stores::StoreAdapter;
use serde::Deserialize;
use std::collections::BTreeMap;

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
}

/// Official Xbox login URL opened inside ColdShelf's isolated auth webview.
pub fn login_url() -> &'static str {
    "https://www.xbox.com/auth/msa?action=logIn"
}

fn map_xbox_rows(rows: Vec<XboxTitleRow>) -> Vec<OwnedCloudGame> {
    let mut out: Vec<OwnedCloudGame> = rows
        .into_iter()
        .filter_map(|r| {
            let id = r
                .title_id
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())?;
            let title = r
                .name
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| id.clone());
            Some(OwnedCloudGame {
                store: StoreKind::Xbox,
                store_app_id: id,
                title,
                platform: Platform::Windows,
            })
        })
        .collect();
    out.sort_by_key(|g| g.title.to_lowercase());
    out.dedup_by(|a, b| a.store_app_id == b.store_app_id);
    out
}

/// Parses Xbox title history (`{"titles": [...]}`) or array JSON captured from Webview.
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

/// Reconciles cloud-discovered Xbox titles with read-only local `XboxGames` entries.
pub fn reconcile_with_local(cloud_games: Vec<OwnedCloudGame>) -> Vec<OwnedCloudGame> {
    let local = XboxAdapter.scan_games(&[]).unwrap_or_default();
    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    for g in local.into_iter().map(|e| OwnedCloudGame {
        store: StoreKind::Xbox,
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
    fn parses_xbox_title_history_and_array_payloads() {
        let env_json = r#"{"titles":[{"titleId":"1805418762","name":"Forza Horizon 5"}]}"#;
        let parsed =
            parse_xbox_session_payload(Some("Spartan117"), None, Some("xbl_tok"), Some(env_json))
                .unwrap();
        assert_eq!(parsed.account_label.as_deref(), Some("Spartan117"));
        assert_eq!(parsed.cloud_games.len(), 1);
        assert_eq!(parsed.cloud_games[0].store, StoreKind::Xbox);
        assert_eq!(parsed.cloud_games[0].title, "Forza Horizon 5");

        let arr_json = r#"[{"id":"111","name":"Halo Infinite"}]"#;
        assert_eq!(parse_xbox_games_json(arr_json).unwrap().len(), 1);
    }
}
