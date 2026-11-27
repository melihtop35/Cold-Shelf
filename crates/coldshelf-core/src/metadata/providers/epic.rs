//! Keyless Epic Games Public Store GraphQL catalog provider.

use crate::metadata::matcher::score_candidate;
use crate::metadata::types::{extract_year_from_date, normalize_url, strip_html_tags};
use crate::model::{MediaAssetKind, MediaAssetOption, MetadataSearchCandidate};

fn is_descriptive_epic_tag(tag_name: &str) -> bool {
    !matches!(
        tag_name.to_ascii_lowercase().as_str(),
        "windows"
            | "mac os"
            | "macos"
            | "linux"
            | "single player"
            | "multiplayer"
            | "co-op"
            | "controller support"
            | "achievements"
            | "cloud saves"
            | "competitive"
            | "cross platform"
            | "online multiplayer"
            | "local multiplayer"
    )
}

/// Parses Epic Games Public Store GraphQL `Catalog.searchStore` JSON response.
pub fn parse_epic_graphql_json(
    json_str: &str,
    query: &str,
    namespace_hint: Option<&str>,
) -> Vec<MetadataSearchCandidate> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return Vec::new();
    };
    let Some(elements) = val
        .get("data")
        .and_then(|d| d.get("Catalog"))
        .and_then(|c| c.get("searchStore"))
        .and_then(|s| s.get("elements"))
        .and_then(|e| e.as_array())
    else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for el in elements {
        let Some(title) = el
            .get("title")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let ns = el.get("namespace").and_then(|v| v.as_str()).unwrap_or("");
        let id = el.get("id").and_then(|v| v.as_str()).unwrap_or(ns);
        let ns_match = namespace_hint.is_some_and(|h| !h.is_empty() && h == ns);
        let mut confidence = score_candidate(query, title);
        if ns_match {
            confidence = 1.0;
        }

        let description = el
            .get("description")
            .and_then(|v| v.as_str())
            .map(strip_html_tags)
            .filter(|s| !s.is_empty());
        let developer = el
            .get("developer")
            .and_then(|v| v.as_str())
            .or_else(|| {
                el.get("seller")
                    .and_then(|s| s.get("name"))
                    .and_then(|v| v.as_str())
            })
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let publisher = el
            .get("publisher")
            .and_then(|v| v.as_str())
            .or_else(|| {
                el.get("seller")
                    .and_then(|s| s.get("name"))
                    .and_then(|v| v.as_str())
            })
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let release_year = el
            .get("effectiveDate")
            .and_then(|v| v.as_str())
            .and_then(extract_year_from_date);
        let genres = el
            .get("tags")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|tag| tag.get("name").and_then(|v| v.as_str()))
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && is_descriptive_epic_tag(s))
                    .take(4)
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();

        let mut cover_url = None;
        let mut hero_url = None;
        let mut logo_url = None;
        let mut extra_assets = Vec::new();
        if let Some(images) = el.get("keyImages").and_then(|v| v.as_array()) {
            for (idx, img) in images.iter().enumerate() {
                let k = img.get("type").and_then(|v| v.as_str()).unwrap_or("");
                let k_lower = k.to_ascii_lowercase();
                let Some(u) = img
                    .get("url")
                    .and_then(|v| v.as_str())
                    .and_then(normalize_url)
                else {
                    continue;
                };
                let kind = match k_lower.as_str() {
                    "dieselgameboxtall" | "offerimagetall" | "coderedemption_340x440" => {
                        MediaAssetKind::Cover
                    }
                    "dieselgamebox"
                    | "offerimagewide"
                    | "dieselstorefrontwide"
                    | "featuredmedia" => MediaAssetKind::Hero,
                    "dieselgameboxlogo" | "productlogo" => MediaAssetKind::Logo,
                    "thumbnail" => MediaAssetKind::Icon,
                    _ => MediaAssetKind::Screenshot,
                };
                extra_assets.push(MediaAssetOption {
                    id: format!("epic-{id}-{idx}"),
                    kind,
                    provider: "epic_graphql".to_owned(),
                    label: format!("{title} — Epic {k}"),
                    url: Some(u),
                    local_path: None,
                    width: None,
                    height: None,
                });
            }
            for kind in ["dieselgameboxtall", "offerimagetall", "thumbnail"] {
                if cover_url.is_none() {
                    cover_url = images.iter().find_map(|img| {
                        let k = img.get("type").and_then(|v| v.as_str())?;
                        if k.eq_ignore_ascii_case(kind) {
                            img.get("url")
                                .and_then(|v| v.as_str())
                                .and_then(normalize_url)
                        } else {
                            None
                        }
                    });
                }
            }
            for kind in ["dieselgamebox", "offerimagewide", "dieselstorefrontwide"] {
                if hero_url.is_none() {
                    hero_url = images.iter().find_map(|img| {
                        let k = img.get("type").and_then(|v| v.as_str())?;
                        if k.eq_ignore_ascii_case(kind) {
                            img.get("url")
                                .and_then(|v| v.as_str())
                                .and_then(normalize_url)
                        } else {
                            None
                        }
                    });
                }
            }
            for kind in ["dieselgameboxlogo", "productlogo"] {
                if logo_url.is_none() {
                    logo_url = images.iter().find_map(|img| {
                        let k = img.get("type").and_then(|v| v.as_str())?;
                        if k.eq_ignore_ascii_case(kind) {
                            img.get("url")
                                .and_then(|v| v.as_str())
                                .and_then(normalize_url)
                        } else {
                            None
                        }
                    });
                }
            }
        }

        let preview_url = cover_url.clone().or_else(|| hero_url.clone());
        out.push(MetadataSearchCandidate {
            provider: "epic_graphql".to_owned(),
            provider_id: if ns.is_empty() {
                id.to_owned()
            } else {
                format!("{ns}:{id}")
            },
            title: title.to_owned(),
            release_year,
            developer,
            publisher,
            description,
            genres,
            cover_url,
            preview_url,
            hero_url,
            logo_url,
            extra_assets,
            confidence,
        });
    }
    out
}

/// Queries Epic Games' keyless public GraphQL store catalog (`store.epicgames.com/graphql`),
/// searching with `search_query` while scoring returned titles against `score_target`.
pub(crate) fn search_epic_store_catalog_scored(
    client: &reqwest::blocking::Client,
    search_query: &str,
    score_target: &str,
    namespace_hint: Option<&str>,
) -> Vec<MetadataSearchCandidate> {
    let gql = serde_json::json!({
        "query": "query searchStoreQuery($keywords: String!, $count: Int, $country: String!, $locale: String) { Catalog { searchStore(keywords: $keywords, count: $count, country: $country, locale: $locale, category: \"games/edition/base|software/edition/base|games/edition\") { elements { title id namespace description effectiveDate seller { name } tags { name } keyImages { type url } } } } }",
        "variables": {
            "keywords": search_query,
            "count": 8,
            "country": "US",
            "locale": "en-US"
        }
    });
    let Ok(resp) = client
        .post("https://store.epicgames.com/graphql")
        .json(&gql)
        .send()
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(body) = resp.text() else {
        return Vec::new();
    };
    parse_epic_graphql_json(&body, score_target, namespace_hint)
}

/// Queries Epic Games' keyless public GraphQL store catalog (`store.epicgames.com/graphql`).
pub fn search_epic_store_catalog(
    client: &reqwest::blocking::Client,
    query: &str,
    namespace_hint: Option<&str>,
) -> Vec<MetadataSearchCandidate> {
    search_epic_store_catalog_scored(client, query, query, namespace_hint)
}
