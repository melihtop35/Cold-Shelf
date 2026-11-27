//! Keyless Steam `storesearch` and `appdetails` JSON parsers.

use crate::metadata::matcher::{score_candidate, MIN_MATCH_CONFIDENCE};
use crate::metadata::types::{extract_year_from_date, strip_html_tags, SteamAppDetails};
use crate::model::{MediaAssetKind, MediaAssetOption, MetadataSearchCandidate};

/// Parses Steam's keyless `storesearch` JSON response into scored candidates.
pub fn parse_steam_storesearch_candidates(
    json_str: &str,
    query_title: &str,
) -> Vec<MetadataSearchCandidate> {
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return Vec::new();
    };
    let Some(items) = parsed.get("items").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        let id = item.get("id").and_then(|v| {
            v.as_u64()
                .map(|n| n.to_string())
                .or_else(|| v.as_str().map(ToOwned::to_owned))
        });
        let Some(id_str) = id else {
            continue;
        };
        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
        if name.is_empty() {
            continue;
        }
        let confidence = score_candidate(query_title, name);
        let cover_url = Some(format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id_str}/library_600x900.jpg"
        ));
        let tiny_image = item
            .get("tiny_image")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
            .map(ToOwned::to_owned);
        let preview_url = tiny_image.or_else(|| {
            Some(format!(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id_str}/header.jpg"
            ))
        });
        let hero_url = Some(format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id_str}/library_hero.jpg"
        ));
        let logo_url = Some(format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id_str}/logo.png"
        ));
        let mut extra_assets = Vec::new();
        if let Some(ref c) = cover_url {
            extra_assets.push(MediaAssetOption {
                id: format!("steam-{id_str}-cover"),
                kind: MediaAssetKind::Cover,
                provider: "steam".to_owned(),
                label: format!("{name} — Steam Cover"),
                url: Some(c.clone()),
                local_path: None,
                width: Some(600),
                height: Some(900),
            });
        }
        if let Some(ref h) = hero_url {
            extra_assets.push(MediaAssetOption {
                id: format!("steam-{id_str}-hero"),
                kind: MediaAssetKind::Hero,
                provider: "steam".to_owned(),
                label: format!("{name} — Steam Hero"),
                url: Some(h.clone()),
                local_path: None,
                width: None,
                height: None,
            });
        }
        extra_assets.push(MediaAssetOption {
            id: format!("steam-{id_str}-header"),
            kind: MediaAssetKind::Hero,
            provider: "steam".to_owned(),
            label: format!("{name} — Steam Header"),
            url: Some(format!(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id_str}/header.jpg"
            )),
            local_path: None,
            width: Some(460),
            height: Some(215),
        });
        if let Some(ref l) = logo_url {
            extra_assets.push(MediaAssetOption {
                id: format!("steam-{id_str}-logo"),
                kind: MediaAssetKind::Logo,
                provider: "steam".to_owned(),
                label: format!("{name} — Steam Logo"),
                url: Some(l.clone()),
                local_path: None,
                width: None,
                height: None,
            });
        }
        out.push(MetadataSearchCandidate {
            provider: "steam".to_owned(),
            provider_id: id_str,
            title: name.to_owned(),
            release_year: None,
            developer: None,
            publisher: None,
            description: None,
            genres: Vec::new(),
            cover_url,
            preview_url,
            hero_url,
            logo_url,
            extra_assets,
            confidence,
        });
    }
    out.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    out
}

/// Parses Steam's keyless `storesearch` JSON response and picks the highest-scoring AppID >= `MIN_MATCH_CONFIDENCE`.
pub fn parse_steam_storesearch_appid(json_str: &str, query_title: &str) -> Option<String> {
    parse_steam_storesearch_candidates(json_str, query_title)
        .into_iter()
        .find(|c| c.confidence >= MIN_MATCH_CONFIDENCE)
        .map(|c| c.provider_id)
}

/// Parses Steam's keyless `store.steampowered.com/api/appdetails` JSON for `app_id`.
pub fn parse_steam_appdetails_json(json_str: &str, app_id: &str) -> Option<SteamAppDetails> {
    let parsed: serde_json::Value = serde_json::from_str(json_str).ok()?;
    let entry = parsed.get(app_id)?;
    if entry.get("success").and_then(|v| v.as_bool()) == Some(false) {
        return None;
    }
    let data = entry.get("data")?;

    let title = data
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let description = data
        .get("short_description")
        .and_then(|v| v.as_str())
        .map(strip_html_tags)
        .filter(|s| !s.is_empty());
    let developer = data
        .get("developers")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let publisher = data
        .get("publishers")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let release_year = data
        .get("release_date")
        .and_then(|v| v.get("date"))
        .and_then(|v| v.as_str())
        .and_then(extract_year_from_date);
    let genres = data
        .get("genres")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.get("description").and_then(|v| v.as_str()))
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .take(4)
                .collect()
        })
        .unwrap_or_default();
    let header_image = data
        .get("header_image")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let capsule_image = data
        .get("capsule_image")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let background_raw = data
        .get("background_raw")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let background = data
        .get("background")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let screenshots = data
        .get("screenshots")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    item.get("path_full")
                        .or_else(|| item.get("path_thumbnail"))
                        .and_then(|v| v.as_str())
                })
                .map(str::trim)
                .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
                .take(8)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let movie_thumbnails = data
        .get("movies")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.get("thumbnail").and_then(|v| v.as_str()))
                .map(str::trim)
                .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
                .take(3)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();

    Some(SteamAppDetails {
        title,
        description,
        developer,
        publisher,
        release_year,
        genres,
        header_image,
        capsule_image,
        background_raw,
        background,
        screenshots,
        movie_thumbnails,
    })
}
