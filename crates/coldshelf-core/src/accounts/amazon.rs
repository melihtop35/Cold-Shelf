//! Clean-room Amazon Games OAuth/PKCE Webview flow + local `ProductDetails.sqlite` &
//! `GameInstallInfo.sqlite` catalog reconciliation.

use crate::model::OwnedCloudGame;
use crate::stores::amazon::AmazonAdapter;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::PathBuf;
use uuid::Uuid;

const AMAZON_OA_CLIENT_ID: &str = "amzn1.application-oa-client.8f94d1e2b4b14b3aa6e1b2d56e9c4012";
const AMAZON_REDIRECT_URI: &str = "https://www.amazon.com/ap/maplanding";

/// PKCE parameters for opening the official Amazon login page inside ColdShelf's auth webview.
#[derive(Debug, Clone)]
pub struct AmazonPkceChallenge {
    pub verifier: String,
    pub challenge: String,
    pub state: String,
    pub auth_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AmazonRedirectOutcome {
    Code(String),
    Error(String),
    NotFinal,
}

fn base64url_nopad(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0b11) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0b1111) << 2) | (b2 >> 6)) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0b0011_1111) as usize] as char);
        }
    }
    out
}

/// Generates PKCE S256 verifier/challenge pair and official Amazon OAuth login URL.
pub fn build_pkce_challenge() -> AmazonPkceChallenge {
    let verifier_raw = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let mut hasher = Sha256::new();
    hasher.update(verifier_raw.as_bytes());
    let challenge = base64url_nopad(&hasher.finalize());
    let state = Uuid::new_v4().simple().to_string();

    let auth_url = reqwest::Url::parse_with_params(
        "https://www.amazon.com/ap/oa",
        &[
            ("client_id", AMAZON_OA_CLIENT_ID),
            ("scope", "profile"),
            ("response_type", "code"),
            ("redirect_uri", AMAZON_REDIRECT_URI),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
            ("state", state.as_str()),
        ],
    )
    .map(|u| u.to_string())
    .unwrap_or_else(|_| "https://www.amazon.com/ap/oa".to_owned());

    AmazonPkceChallenge {
        verifier: verifier_raw,
        challenge,
        state,
        auth_url,
    }
}

/// Inspects an auth webview navigation URL for Amazon OAuth redirect completion or error.
pub fn extract_amazon_auth_result(url: &str) -> AmazonRedirectOutcome {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return AmazonRedirectOutcome::NotFinal;
    };
    let host = parsed.host_str().unwrap_or_default();
    let is_amazon_host = host == "www.amazon.com" || host.ends_with(".amazon.com");
    if !is_amazon_host {
        return AmazonRedirectOutcome::NotFinal;
    }

    let pairs: BTreeMap<String, String> = parsed
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();

    if let Some(code) = pairs
        .get("openid.oa2.authorization_code")
        .or_else(|| pairs.get("code"))
        .filter(|s| !s.trim().is_empty())
    {
        return AmazonRedirectOutcome::Code(code.trim().to_owned());
    }

    if let Some(err) = pairs.get("error").filter(|s| !s.trim().is_empty()) {
        let desc = pairs
            .get("error_description")
            .cloned()
            .unwrap_or_else(|| err.clone());
        return AmazonRedirectOutcome::Error(desc);
    }

    AmazonRedirectOutcome::NotFinal
}

/// Deduplicates and merges cloud-discovered Amazon titles with locally cached SQLite entries.
pub fn reconcile_amazon_owned_games(
    cloud_games: Vec<OwnedCloudGame>,
    local_games: Vec<OwnedCloudGame>,
) -> Vec<OwnedCloudGame> {
    let mut by_id: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
    for g in local_games.into_iter().chain(cloud_games) {
        by_id
            .entry(g.store_app_id.clone())
            .and_modify(|existing| {
                if existing.title.trim().is_empty() || existing.title == existing.store_app_id {
                    existing.title = g.title.clone();
                }
            })
            .or_insert(g);
    }
    let mut out: Vec<OwnedCloudGame> = by_id.into_values().collect();
    out.sort_by_key(|g| g.title.to_lowercase());
    out
}

/// Collects owned Amazon Games titles from local Amazon Games SQLite caches without external client snooping.
pub fn collect_owned_games(custom_paths: &[PathBuf]) -> Vec<OwnedCloudGame> {
    AmazonAdapter::read_local_owned_catalog(custom_paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Platform, StoreKind};

    #[test]
    fn builds_valid_pkce_s256_challenge_and_parses_redirect_outcomes() {
        let pkce = build_pkce_challenge();
        assert!(pkce.auth_url.contains("code_challenge_method=S256"));
        assert!(!pkce.verifier.is_empty());
        assert!(!pkce.challenge.contains('='));

        assert_eq!(
            extract_amazon_auth_result("https://www.amazon.com/ap/maplanding?code=amzn_code_42"),
            AmazonRedirectOutcome::Code("amzn_code_42".to_owned())
        );
        assert_eq!(
            extract_amazon_auth_result(
                "https://www.amazon.com/ap/oa?error=invalid_request&error_description=Unregistered+redirect"
            ),
            AmazonRedirectOutcome::Error("Unregistered redirect".to_owned())
        );
        assert_eq!(
            extract_amazon_auth_result("https://www.amazon.com/ap/signin"),
            AmazonRedirectOutcome::NotFinal
        );
    }

    #[test]
    fn reconciles_cloud_and_local_amazon_titles_without_duplicates() {
        let local = vec![OwnedCloudGame {
            store: StoreKind::Amazon,
            store_app_id: "amzn-1".to_owned(),
            title: "10 Second Ninja X".to_owned(),
            platform: Platform::Windows,
        }];
        let cloud = vec![
            OwnedCloudGame {
                store: StoreKind::Amazon,
                store_app_id: "amzn-1".to_owned(),
                title: "10 Second Ninja X".to_owned(),
                platform: Platform::Windows,
            },
            OwnedCloudGame {
                store: StoreKind::Amazon,
                store_app_id: "amzn-2".to_owned(),
                title: "Ape Out".to_owned(),
                platform: Platform::Windows,
            },
        ];
        let merged = reconcile_amazon_owned_games(cloud, local);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].title, "10 Second Ninja X");
        assert_eq!(merged[1].title, "Ape Out");
    }
}
