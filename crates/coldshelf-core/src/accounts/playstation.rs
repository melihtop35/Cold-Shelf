//! Clean-room PlayStation Store Webview session parser (catalog-only; archiving disabled).

use crate::error::Result;
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use serde::Deserialize;
use std::time::Duration;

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

/// Best-effort PSN NPSSO-to-access-token exchange with strict 20s timeout.
/// Returns `Ok(Vec::new())` if Sony blocks automated code exchange so session-captured titles/ID remain intact.
pub fn fetch_titles_with_npsso(npsso: &str) -> Vec<OwnedCloudGame> {
    let trimmed = npsso.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let Ok(client) = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(format!("ColdShelf/{}", crate::CORE_VERSION))
        .build()
    else {
        return Vec::new();
    };
    let auth_url = "https://ca.account.sony.com/api/authz/v3/oauth/authorize?access_type=offline&client_id=09515159-7237-4370-9b40-3806e67c0891&redirect_uri=com.scee.psxandroid.sceplibrary://redirect&response_type=code&scope=psn:mobile.v2.core%20psn:clientapp";
    let Ok(resp) = client
        .get(auth_url)
        .header("Cookie", format!("npsso={trimmed}"))
        .send()
    else {
        return Vec::new();
    };
    let Some(location) = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
    else {
        return Vec::new();
    };
    let Ok(parsed_loc) = reqwest::Url::parse(location) else {
        return Vec::new();
    };
    let Some(code) = parsed_loc
        .query_pairs()
        .find(|(k, _)| k == "code")
        .map(|(_, v)| v.into_owned())
    else {
        return Vec::new();
    };

    let Ok(tok_resp) = client
        .post("https://ca.account.sony.com/api/authz/v3/oauth/token")
        .header(
            "Authorization",
            "Basic MDk1MTUxNTktNzIzNy00MzcwLTliNDAtMzgwNmU2N2MwODkxOnVjUGprYTV0bnRCMktxc1A=",
        )
        .form(&[
            ("code", code.as_str()),
            ("redirect_uri", "com.scee.psxandroid.sceplibrary://redirect"),
            ("grant_type", "authorization_code"),
            ("token_format", "jwt"),
        ])
        .send()
    else {
        return Vec::new();
    };
    if !tok_resp.status().is_success() {
        return Vec::new();
    }
    let Ok(tok_json) = tok_resp.json::<serde_json::Value>() else {
        return Vec::new();
    };
    let Some(access_token) = tok_json.get("access_token").and_then(|v| v.as_str()) else {
        return Vec::new();
    };
    let Ok(titles_resp) = client
        .get("https://m.np.playstation.com/api/gamelist/v2/users/me/titles?limit=200")
        .bearer_auth(access_token)
        .send()
    else {
        return Vec::new();
    };
    if !titles_resp.status().is_success() {
        return Vec::new();
    }
    let Ok(val) = titles_resp.json::<serde_json::Value>() else {
        return Vec::new();
    };
    let Some(arr) = val.get("titles").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        let Some(id) = item
            .get("titleId")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let title = item
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(id)
            .to_owned();
        out.push(OwnedCloudGame {
            store: StoreKind::Playstation,
            store_app_id: id.to_owned(),
            title,
            platform: Platform::Linux,
        });
    }
    out.sort_by_key(|g| g.title.to_lowercase());
    out.dedup_by(|a, b| a.store_app_id == b.store_app_id);
    out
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
