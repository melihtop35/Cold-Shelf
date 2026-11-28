//! Clean-room PlayStation Store Webview session parser (catalog-only; archiving disabled).

use crate::error::{ColdShelfError, Result};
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

fn authorization_code_from_redirect(location: &str) -> Result<String> {
    let invalid = || ColdShelfError::AccountError("PlayStation authorization redirect is invalid".to_owned());
    let parsed_loc = reqwest::Url::parse(location).map_err(|_| invalid())?;
    if parsed_loc.scheme() != "com.scee.psxandroid.sceplibrary"
        || parsed_loc.host_str() != Some("redirect")
        || parsed_loc.port().is_some()
        || !parsed_loc.username().is_empty()
        || parsed_loc.password().is_some()
        || !matches!(parsed_loc.path(), "" | "/")
    {
        return Err(invalid());
    }
    let codes: Vec<_> = parsed_loc.query_pairs()
        .filter(|(k, _)| k == "code")
        .map(|(_, v)| v.into_owned())
        .collect();
    match codes.as_slice() {
        [code] if !code.is_empty() => Ok(code.clone()),
        _ => Err(ColdShelfError::AccountError("PlayStation authorization code is missing or invalid".to_owned())),
    }
}

/// Fetches PSN titles using an NPSSO session with a strict timeout.
pub fn fetch_titles_with_npsso(npsso: &str) -> Result<Vec<OwnedCloudGame>> {
    let trimmed = npsso.trim();
    if trimmed.is_empty() {
        return Err(ColdShelfError::AccountError("PlayStation session is missing".to_owned()));
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(format!("ColdShelf/{}", crate::CORE_VERSION))
        .build()
        .map_err(|_| ColdShelfError::AccountError("Could not initialize PlayStation connection".to_owned()))?;
    let auth_url = "https://ca.account.sony.com/api/authz/v3/oauth/authorize?access_type=offline&client_id=09515159-7237-4370-9b40-3806e67c0891&redirect_uri=com.scee.psxandroid.sceplibrary://redirect&response_type=code&scope=psn:mobile.v2.core%20psn:clientapp";
    let resp = client
        .get(auth_url)
        .header("Cookie", format!("npsso={trimmed}"))
        .send()
        .map_err(|_| ColdShelfError::AccountError("PlayStation authorization request failed".to_owned()))?;
    if !resp.status().is_redirection() {
        return Err(ColdShelfError::AccountError(format!("PlayStation authorization failed: HTTP {}", resp.status())));
    }
    let location = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| ColdShelfError::AccountError("PlayStation authorization response has no redirect".to_owned()))?;
    let code = authorization_code_from_redirect(location)?;

    let tok_resp = client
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
        .map_err(|_| ColdShelfError::AccountError("PlayStation token exchange failed".to_owned()))?;
    if !tok_resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!("PlayStation token exchange failed: HTTP {}", tok_resp.status())));
    }
    let tok_json = tok_resp.json::<serde_json::Value>()
        .map_err(|_| ColdShelfError::AccountError("PlayStation token response is invalid".to_owned()))?;
    let access_token = tok_json.get("access_token").and_then(|v| v.as_str()).filter(|v| !v.is_empty())
        .ok_or_else(|| ColdShelfError::AccountError("PlayStation token response is invalid".to_owned()))?;
    let titles_resp = client
        .get("https://m.np.playstation.com/api/gamelist/v2/users/me/titles?limit=200")
        .bearer_auth(access_token)
        .send()
        .map_err(|_| ColdShelfError::AccountError("PlayStation library request failed".to_owned()))?;
    if !titles_resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!("PlayStation library request failed: HTTP {}", titles_resp.status())));
    }
    let val = titles_resp.json::<serde_json::Value>()
        .map_err(|_| ColdShelfError::AccountError("PlayStation library response is invalid".to_owned()))?;
    let arr = val.get("titles").and_then(|v| v.as_array())
        .ok_or_else(|| ColdShelfError::AccountError("PlayStation library response is invalid".to_owned()))?;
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
    Ok(out)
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
    fn authorization_redirect_requires_expected_target_and_single_code() {
        assert_eq!(
            authorization_code_from_redirect("com.scee.psxandroid.sceplibrary://redirect?code=example").unwrap(),
            "example"
        );
        for location in [
            "https://example.com/?code=example",
            "com.scee.psxandroid.sceplibrary://other?code=example",
            "com.scee.psxandroid.sceplibrary://redirect/other?code=example",
            "com.scee.psxandroid.sceplibrary://redirect?code=one&code=two",
            "com.scee.psxandroid.sceplibrary://redirect?code=",
        ] {
            assert!(authorization_code_from_redirect(location).is_err());
        }
    }

    #[test]
    fn empty_session_is_an_error_not_an_empty_library() {
        assert!(fetch_titles_with_npsso(" ").is_err());
    }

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
