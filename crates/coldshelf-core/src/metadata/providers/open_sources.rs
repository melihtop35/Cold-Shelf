//! Open/community metadata providers: Amazon local SQLite, PCGamingWiki Cargo,
//! Lutris Public API, Wikipedia REST summary fallback, and optional SteamGridDB keyring client.

use crate::metadata::artwork_io::download_image_if_valid;
use crate::metadata::matcher::{score_candidate, MIN_MATCH_CONFIDENCE};
use crate::metadata::types::{
    extract_year_from_date, normalize_url, percent_encode, strip_html_tags, AmazonLocalMeta,
    PluggableSteamGridAssets,
};
use crate::model::{MediaAssetKind, MediaAssetOption, MetadataSearchCandidate};
use rusqlite::{Connection, OpenFlags};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Reads Amazon Games local `ProductDetails.sqlite` (`game_product_info`) for `product_id`.
pub fn resolve_amazon_local_metadata(
    product_id: &str,
    custom_paths: &[PathBuf],
) -> Option<AmazonLocalMeta> {
    let mut dirs_to_check = BTreeSet::new();
    if let Some(local_data) = dirs::data_local_dir() {
        dirs_to_check.insert(
            local_data
                .join("Amazon Games")
                .join("Data")
                .join("Games")
                .join("Sql"),
        );
    }
    for p in custom_paths {
        dirs_to_check.insert(p.clone());
    }

    for dir in dirs_to_check {
        let db = dir.join("ProductDetails.sqlite");
        if !db.is_file() {
            continue;
        }
        let Ok(conn) = Connection::open_with_flags(
            &db,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) else {
            continue;
        };
        let Ok(raw): rusqlite::Result<Vec<u8>> = conn.query_row(
            "SELECT value FROM game_product_info WHERE key = ?1",
            rusqlite::params![product_id],
            |r| r.get(0),
        ) else {
            continue;
        };
        let Ok(val) = serde_json::from_slice::<serde_json::Value>(&raw) else {
            continue;
        };
        let product = val.get("Product").unwrap_or(&val);
        let detail = product.get("ProductDetail").unwrap_or(product);
        let details_inner = detail.get("Details").unwrap_or(detail);

        let title = val
            .get("ProductTitle")
            .or_else(|| product.get("Title"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let description = details_inner
            .get("ShortDescription")
            .or_else(|| details_inner.get("Description"))
            .and_then(|v| v.as_str())
            .map(strip_html_tags)
            .filter(|s| !s.is_empty());
        let developer = details_inner
            .get("Developer")
            .and_then(|v| v.as_str())
            .map(ToOwned::to_owned);
        let publisher = details_inner
            .get("Publisher")
            .and_then(|v| v.as_str())
            .map(ToOwned::to_owned);
        let cover_url = details_inner
            .get("BoxArtUrl")
            .or_else(|| detail.get("IconUrl"))
            .and_then(|v| v.as_str())
            .and_then(normalize_url);
        let hero_url = details_inner
            .get("BackgroundUrl1")
            .or_else(|| details_inner.get("HeroUrl"))
            .and_then(|v| v.as_str())
            .and_then(normalize_url);
        let icon_url = detail
            .get("IconUrl")
            .and_then(|v| v.as_str())
            .and_then(normalize_url);

        let mut extra_assets = Vec::new();
        if let Some(ref c) = cover_url {
            extra_assets.push(MediaAssetOption {
                id: format!("amz-{product_id}-cover"),
                kind: MediaAssetKind::Cover,
                provider: "amazon".to_owned(),
                label: "Amazon Box Art".to_owned(),
                url: Some(c.clone()),
                local_path: None,
                width: None,
                height: None,
            });
        }
        if let Some(ref h) = hero_url {
            extra_assets.push(MediaAssetOption {
                id: format!("amz-{product_id}-hero"),
                kind: MediaAssetKind::Hero,
                provider: "amazon".to_owned(),
                label: "Amazon Hero".to_owned(),
                url: Some(h.clone()),
                local_path: None,
                width: None,
                height: None,
            });
        }
        if let Some(bg2) = details_inner
            .get("BackgroundUrl2")
            .and_then(|v| v.as_str())
            .and_then(normalize_url)
        {
            extra_assets.push(MediaAssetOption {
                id: format!("amz-{product_id}-bg2"),
                kind: MediaAssetKind::Background,
                provider: "amazon".to_owned(),
                label: "Amazon Background 2".to_owned(),
                url: Some(bg2),
                local_path: None,
                width: None,
                height: None,
            });
        }
        if let Some(logo_u) = details_inner
            .get("LogoUrl")
            .and_then(|v| v.as_str())
            .and_then(normalize_url)
        {
            extra_assets.push(MediaAssetOption {
                id: format!("amz-{product_id}-logo"),
                kind: MediaAssetKind::Logo,
                provider: "amazon".to_owned(),
                label: "Amazon Logo".to_owned(),
                url: Some(logo_u),
                local_path: None,
                width: None,
                height: None,
            });
        }
        if let Some(shots) = details_inner.get("Screenshots").and_then(|v| v.as_array()) {
            for (idx, item) in shots.iter().take(6).enumerate() {
                if let Some(u) = item
                    .get("Url")
                    .or(item.get("url"))
                    .or(Some(item))
                    .and_then(|v| v.as_str())
                    .and_then(normalize_url)
                {
                    extra_assets.push(MediaAssetOption {
                        id: format!("amz-{product_id}-ss-{idx}"),
                        kind: MediaAssetKind::Screenshot,
                        provider: "amazon".to_owned(),
                        label: format!("Amazon Screenshot {}", idx + 1),
                        url: Some(u),
                        local_path: None,
                        width: None,
                        height: None,
                    });
                }
            }
        }

        return Some(AmazonLocalMeta {
            title,
            description,
            developer,
            publisher,
            cover_url,
            hero_url,
            icon_url,
            extra_assets,
        });
    }
    None
}

/// Parses PCGamingWiki Cargo API JSON response (`cargoquery`) into scored candidates.
/// Preserves Steam AppID / GOG ID mappings so abbreviated titles resolve to exact vertical store posters.
pub fn parse_pcgamingwiki_cargo_json(
    json_str: &str,
    query: &str,
) -> Vec<MetadataSearchCandidate> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return Vec::new();
    };
    let Some(rows) = val.get("cargoquery").and_then(|v| v.as_array()) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for row in rows {
        let Some(title_obj) = row.get("title") else {
            continue;
        };
        let Some(title) = title_obj
            .get("Title")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let confidence = score_candidate(query, title);
        let steam_id = title_obj
            .get("Steam AppID")
            .or_else(|| title_obj.get("Steam_AppID"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()));
        let gog_id = title_obj
            .get("GOGcom ID")
            .or_else(|| title_obj.get("GOGcom_ID"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()));
        let cover_url = steam_id
            .map(|id| {
                format!(
                    "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id}/library_600x900.jpg"
                )
            })
            .or_else(|| {
                title_obj
                    .get("Cover URL")
                    .or_else(|| title_obj.get("Cover_URL"))
                    .and_then(|v| v.as_str())
                    .and_then(normalize_url)
            });
        let preview_url = steam_id
            .map(|id| {
                format!(
                    "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id}/header.jpg"
                )
            })
            .or_else(|| cover_url.clone());
        let hero_url = steam_id.map(|id| {
            format!(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id}/library_hero.jpg"
            )
        });
        let logo_url = steam_id.map(|id| {
            format!(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id}/logo.png"
            )
        });
        let developer = title_obj
            .get("Developers")
            .and_then(|v| v.as_str())
            .map(|s| s.split(',').next().unwrap_or(s).trim().to_owned())
            .filter(|s| !s.is_empty());
        let publisher = title_obj
            .get("Publishers")
            .and_then(|v| v.as_str())
            .map(|s| s.split(',').next().unwrap_or(s).trim().to_owned())
            .filter(|s| !s.is_empty());
        let release_year = title_obj
            .get("Released")
            .and_then(|v| v.as_str())
            .and_then(extract_year_from_date);

        let provider_id = if let Some(sid) = steam_id {
            format!("steam:{sid}")
        } else if let Some(gid) = gog_id {
            format!("gog:{gid}")
        } else {
            title.to_owned()
        };

        out.push(MetadataSearchCandidate {
            provider: "pcgamingwiki".to_owned(),
            provider_id,
            title: title.to_owned(),
            release_year,
            developer,
            publisher,
            description: None,
            genres: Vec::new(),
            cover_url,
            preview_url,
            hero_url,
            logo_url,
            extra_assets: Vec::new(),
            confidence,
        });
    }
    out
}

/// Parses Lutris Public Keyless API (`https://lutris.net/api/games?search=...&format=json`) JSON.
pub fn parse_lutris_search_json(json_str: &str, query: &str) -> Vec<MetadataSearchCandidate> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return Vec::new();
    };
    let Some(results) = val.get("results").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in results {
        let Some(title) = item
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let id = item
            .get("id")
            .and_then(|v| v.as_u64().map(|n| n.to_string()))
            .or_else(|| {
                item.get("slug")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned)
            })
            .unwrap_or_else(|| title.to_owned());
        let confidence = score_candidate(query, title);
        let cover_url = item
            .get("coverart")
            .and_then(|v| v.as_str())
            .and_then(normalize_url);
        let hero_url = item
            .get("banner")
            .and_then(|v| v.as_str())
            .and_then(normalize_url);
        let release_year = item.get("year").and_then(|v| {
            v.as_u64()
                .map(|y| y.to_string())
                .or_else(|| v.as_str().and_then(extract_year_from_date))
        });
        let genres = item
            .get("genre")
            .and_then(|v| v.as_str())
            .map(|s| {
                s.split(',')
                    .map(|p| p.trim().to_owned())
                    .filter(|p| !p.is_empty())
                    .take(4)
                    .collect()
            })
            .unwrap_or_default();
        let preview_url = cover_url.clone().or_else(|| hero_url.clone());
        let mut extra_assets = Vec::new();
        if let Some(ref c) = cover_url {
            extra_assets.push(MediaAssetOption {
                id: format!("lutris-{id}-cover"),
                kind: MediaAssetKind::Cover,
                provider: "lutris".to_owned(),
                label: format!("{title} — Lutris Cover"),
                url: Some(c.clone()),
                local_path: None,
                width: None,
                height: None,
            });
        }
        if let Some(ref h) = hero_url {
            extra_assets.push(MediaAssetOption {
                id: format!("lutris-{id}-hero"),
                kind: MediaAssetKind::Hero,
                provider: "lutris".to_owned(),
                label: format!("{title} — Lutris Banner"),
                url: Some(h.clone()),
                local_path: None,
                width: None,
                height: None,
            });
        }
        if let Some(icon_u) = item
            .get("icon_url")
            .and_then(|v| v.as_str())
            .and_then(normalize_url)
        {
            extra_assets.push(MediaAssetOption {
                id: format!("lutris-{id}-icon"),
                kind: MediaAssetKind::Icon,
                provider: "lutris".to_owned(),
                label: format!("{title} — Lutris Icon"),
                url: Some(icon_u),
                local_path: None,
                width: None,
                height: None,
            });
        }

        out.push(MetadataSearchCandidate {
            provider: "lutris".to_owned(),
            provider_id: id,
            title: title.to_owned(),
            release_year,
            developer: None,
            publisher: None,
            description: None,
            genres,
            cover_url,
            preview_url,
            hero_url,
            logo_url: None,
            extra_assets,
            confidence,
        });
    }
    out.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    out
}

/// Queries the keyless Lutris Public API for vertical cover posters (`coverart`).
pub fn search_lutris(
    client: &reqwest::blocking::Client,
    query: &str,
) -> Vec<MetadataSearchCandidate> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let url = format!(
        "https://lutris.net/api/games?search={}&format=json",
        percent_encode(trimmed)
    );
    let Ok(resp) = client.get(&url).send() else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(body) = resp.text() else {
        return Vec::new();
    };
    parse_lutris_search_json(&body, trimmed)
}

/// Queries the keyless PCGamingWiki Cargo API (`Infobox_game`).
pub fn search_pcgamingwiki(
    client: &reqwest::blocking::Client,
    query: &str,
) -> Vec<MetadataSearchCandidate> {
    let safe_where: String = query
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ')
        .collect();
    let trimmed = safe_where.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let where_clause = format!("_pageName LIKE '%{trimmed}%'");
    let url = format!(
        "https://www.pcgamingwiki.com/w/api.php?action=cargoquery&tables=Infobox_game&fields=_pageName%3DTitle,Cover_URL,Developers,Publishers,Released,Steam_AppID,GOGcom_ID&where={}&limit=6&format=json",
        percent_encode(&where_clause)
    );
    let Ok(body) = client.get(&url).send().and_then(|r| r.text()) else {
        return Vec::new();
    };
    parse_pcgamingwiki_cargo_json(&body, query)
}

/// Optional keyless Wikipedia search + REST summary fallback strictly gated by `MIN_MATCH_CONFIDENCE`.
pub fn search_wikipedia_fallback(
    client: &reqwest::blocking::Client,
    query: &str,
) -> Option<MetadataSearchCandidate> {
    let search_url = format!(
        "https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch={}%20video%20game&srlimit=3&format=json",
        percent_encode(query)
    );
    let body = client.get(&search_url).send().ok()?.text().ok()?;
    let val: serde_json::Value = serde_json::from_str(&body).ok()?;
    let hits = val.get("query")?.get("search")?.as_array()?;

    for hit in hits {
        let raw_title = hit.get("title").and_then(|v| v.as_str())?;
        let cleaned_title = raw_title
            .trim_end_matches(" (video game)")
            .trim_end_matches(" (game)")
            .trim();
        let confidence = score_candidate(query, cleaned_title);
        if confidence < MIN_MATCH_CONFIDENCE {
            continue;
        }
        let summary_url = format!(
            "https://en.wikipedia.org/api/rest_v1/page/summary/{}",
            percent_encode(raw_title)
        );
        let summary_body = client.get(&summary_url).send().ok()?.text().ok()?;
        let s_val: serde_json::Value = serde_json::from_str(&summary_body).ok()?;
        let description = s_val
            .get("extract")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let cover_url = s_val
            .get("thumbnail")
            .and_then(|t| t.get("source"))
            .and_then(|v| v.as_str())
            .and_then(normalize_url);
        let preview_url = cover_url.clone();
        return Some(MetadataSearchCandidate {
            provider: "wikipedia".to_owned(),
            provider_id: raw_title.to_owned(),
            title: cleaned_title.to_owned(),
            release_year: None,
            developer: None,
            publisher: None,
            description,
            genres: Vec::new(),
            cover_url,
            preview_url,
            hero_url: None,
            logo_url: None,
            extra_assets: Vec::new(),
            confidence,
        });
    }
    None
}

/// Extracts the highest-scoring SteamGridDB game ID >= `MIN_MATCH_CONFIDENCE` from `/search/autocomplete/{term}`.
pub fn parse_steamgriddb_search_best_id(json: &str, query_title: Option<&str>) -> Option<u64> {
    let parsed: serde_json::Value = serde_json::from_str(json).ok()?;
    if parsed.get("success").and_then(|v| v.as_bool()) == Some(false) {
        return None;
    }
    let arr = parsed.get("data")?.as_array()?;
    let Some(q) = query_title else {
        return arr.first()?.get("id")?.as_u64();
    };
    let mut best: Option<(f64, u64)> = None;
    for item in arr {
        let Some(id) = item.get("id").and_then(|v| v.as_u64()) else {
            continue;
        };
        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let score = score_candidate(q, name);
        if score >= MIN_MATCH_CONFIDENCE {
            match best {
                Some((b_score, _)) if score <= b_score => {}
                _ => best = Some((score, id)),
            }
        }
    }
    best.map(|(_, id)| id)
}

/// Extracts the first SteamGridDB game ID from `/search/autocomplete/{term}` JSON.
pub fn parse_steamgriddb_search_first_id(json: &str) -> Option<u64> {
    parse_steamgriddb_search_best_id(json, None)
}

/// Extracts up to `limit` downloadable asset URLs (with optional dimensions) from a SteamGridDB response.
pub fn parse_steamgriddb_asset_urls(
    json: &str,
    limit: usize,
) -> Vec<(String, Option<u32>, Option<u32>)> {
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    if parsed.get("success").and_then(|v| v.as_bool()) == Some(false) {
        return Vec::new();
    }
    let Some(items) = parsed.get("data").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items.iter().take(limit) {
        if let Some(url) = item.get("url").and_then(|v| v.as_str()) {
            let w = item.get("width").and_then(|v| v.as_u64()).and_then(|n| u32::try_from(n).ok());
            let h = item.get("height").and_then(|v| v.as_u64()).and_then(|n| u32::try_from(n).ok());
            out.push((url.to_owned(), w, h));
        }
    }
    out
}

/// Extracts the best downloadable asset URL from a SteamGridDB `/grids|heroes|logos/game/{id}` JSON response.
pub fn parse_steamgriddb_asset_url(json: &str) -> Option<String> {
    let parsed: serde_json::Value = serde_json::from_str(json).ok()?;
    if parsed.get("success").and_then(|v| v.as_bool()) == Some(false) {
        return None;
    }
    let items = parsed.get("data")?.as_array()?;
    // Prefer JPEG assets first so pure-Rust PDF DCTDecode embedding succeeds without transcoding.
    for item in items {
        if let Some(url) = item.get("url").and_then(|v| v.as_str()) {
            let lower = url.to_ascii_lowercase();
            if lower.contains(".jpg") || lower.contains(".jpeg") {
                return Some(url.to_owned());
            }
        }
    }
    items
        .iter()
        .find_map(|item| item.get("url").and_then(|v| v.as_str()).map(ToOwned::to_owned))
}

/// Pluggable optional SteamGridDB provider sharing the unified pipeline's HTTP client & `asset_dir`.
pub(crate) fn fetch_steamgriddb_assets(
    client: &reqwest::blocking::Client,
    api_key: &str,
    title: &str,
    asset_dir: &Path,
    notes: &mut Vec<String>,
) -> Option<PluggableSteamGridAssets> {
    let search_url = format!(
        "https://www.steamgriddb.com/api/v2/search/autocomplete/{}",
        percent_encode(title)
    );
    let resp = match client.get(&search_url).bearer_auth(api_key).send() {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            notes.push(format!("SteamGridDB search returned HTTP {}", r.status()));
            return None;
        }
        Err(err) => {
            notes.push(format!("SteamGridDB search failed: {err}"));
            return None;
        }
    };

    let body = match resp.text() {
        Ok(text) => text,
        Err(err) => {
            notes.push(format!("SteamGridDB search body unreadable: {err}"));
            return None;
        }
    };

    let Some(game_id) = parse_steamgriddb_search_best_id(&body, Some(title)) else {
        notes.push(format!(
            "No confident SteamGridDB title match found for '{title}'."
        ));
        return None;
    };

    let fetch_first = |endpoint: &str, stem: &str, default_ext: &str| -> Option<PathBuf> {
        let mut url = format!("https://www.steamgriddb.com/api/v2/{endpoint}/game/{game_id}");
        if endpoint == "grids" {
            url.push_str("?dimensions=600x900,342x482,660x930");
        }
        let res = client.get(&url).bearer_auth(api_key).send().ok()?;
        if !res.status().is_success() {
            return None;
        }
        let json = res.text().ok()?;
        let asset_url = parse_steamgriddb_asset_url(&json)?;
        download_image_if_valid(client, &asset_url, asset_dir, stem, default_ext)
    };

    let cover_path = fetch_first("grids", "cover", "png");
    let hero_path = fetch_first("heroes", "hero", "jpg");
    let logo_path = fetch_first("logos", "logo", "png");

    if cover_path.is_none() && hero_path.is_none() && logo_path.is_none() {
        return None;
    }

    Some(PluggableSteamGridAssets {
        cover_path,
        hero_path,
        logo_path,
    })
}
