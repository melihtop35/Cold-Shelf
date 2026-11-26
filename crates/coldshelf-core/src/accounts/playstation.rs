//! Clean-room PlayStation Store Webview session parser (catalog-only; archiving disabled).

use crate::error::Result;
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PsnGameRow {
    #[serde(alias = "titleId", alias = "productId")]
    id: Option<String>,
    #[serde(alias = "title")]
    name: Option<String>,
}

/// Official PlayStation Library login URL opened inside ColdShelf's isolated auth webview.
pub fn login_url() -> &'static str {
    "https://library.playstation.com/"
}

/// Parses PSN library JSON entries captured from an authenticated Webview session.
pub fn parse_playstation_games_json(raw_json: &str) -> Result<Vec<OwnedCloudGame>> {
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<PsnGameRow> = serde_json::from_str(trimmed)?;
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
                store: StoreKind::Playstation,
                store_app_id: id,
                title,
                platform: Platform::Linux,
            })
        })
        .collect();
    out.sort_by_key(|g| g.title.to_lowercase());
    out.dedup_by(|a, b| a.store_app_id == b.store_app_id);
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedPlaystationSession {
    pub account_label: Option<String>,
    pub access_token: Option<String>,
    pub cloud_games: Vec<OwnedCloudGame>,
}

/// Validates and normalizes captured PlayStation Webview session metadata and game list.
pub fn parse_playstation_session_payload(
    online_id: Option<&str>,
    account_id: Option<&str>,
    access_token: Option<&str>,
    games_json: Option<&str>,
) -> Result<ParsedPlaystationSession> {
    let account_label = online_id
        .or(account_id)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let access_token = access_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let cloud_games = match games_json {
        Some(raw) if !raw.trim().is_empty() => parse_playstation_games_json(raw)?,
        _ => Vec::new(),
    };
    Ok(ParsedPlaystationSession {
        account_label,
        access_token,
        cloud_games,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_playstation_session_payload_cleanly() {
        let raw = r#"[{"titleId":"CUSA00552","name":"Bloodborne"},{"productId":"PPSA01421","title":"Astro's Playroom"}]"#;
        let parsed = parse_playstation_session_payload(
            Some("Hunter"),
            None,
            Some("psn_tok_1"),
            Some(raw),
        )
        .unwrap();
        assert_eq!(parsed.account_label.as_deref(), Some("Hunter"));
        assert_eq!(parsed.cloud_games.len(), 2);
        assert_eq!(parsed.cloud_games[0].store, StoreKind::Playstation);
        assert_eq!(parsed.cloud_games[0].title, "Astro's Playroom");
    }
}
