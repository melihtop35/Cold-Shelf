//! Unified metadata & artwork providers (Tier 1 local cache, Tier 2 Steam keyless,
//! Tier 3 GOG keyless, and optional SteamGridDB keyring override).

use crate::accounts::keyring_store::{delete_secret, load_secret, store_secret};
use crate::error::Result;
use crate::metadata::matcher::{score_candidate, MIN_MATCH_CONFIDENCE};
use crate::model::{CoverAspect, MediaAssetKind, MediaAssetOption, MetadataSearchCandidate, StoreKind};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

const STEAMGRIDDB_API_KEY_SECRET: &str = "coldshelf:steamgriddb_api_key";

const EDITION_SUFFIXES: &[&str] = &[
    "game of the year edition",
    "definitive edition",
    "complete edition",
    "ultimate edition",
    "enhanced edition",
    "extended edition",
    "standard edition",
    "deluxe edition",
    "collector's edition",
    "collectors edition",
    "director's cut",
    "directors cut",
    "anniversary edition",
    "special edition",
    "windows edition",
    "pc edition",
    "amazon prime",
    "prime gaming",
    "twitch prime",
    "remastered",
    "goty edition",
    "goty",
];

/// Input parameters required to resolve rich metadata and artwork for any game.
#[derive(Debug, Clone)]
pub struct MetadataResolveInput {
    pub title: String,
    pub store: StoreKind,
    pub store_app_id: String,
    pub install_path: Option<PathBuf>,
}

/// Parsed fields from Steam's public `store/api/appdetails` JSON endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamAppDetails {
    pub title: Option<String>,
    pub description: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub release_year: Option<String>,
    pub genres: Vec<String>,
    pub header_image: Option<String>,
    pub capsule_image: Option<String>,
    pub background_raw: Option<String>,
    pub background: Option<String>,
    pub screenshots: Vec<String>,
    pub movie_thumbnails: Vec<String>,
}

/// Parsed match from GOG's public `catalog.gog.com/v1/catalog` JSON endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GogCatalogMatch {
    pub id: String,
    pub title: String,
    pub cover_vertical: Option<String>,
    pub cover_horizontal: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub release_year: Option<String>,
    pub genres: Vec<String>,
}

/// Local artwork files fetched or resolved for a game title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ArtworkBundle {
    pub game_title: String,
    pub source: String,
    pub cover_path: Option<PathBuf>,
    pub grid_path: Option<PathBuf>,
    pub hero_path: Option<PathBuf>,
    pub logo_path: Option<PathBuf>,
    pub notes: Vec<String>,
}

/// Saves (or clears when empty) the user's SteamGridDB API key in the OS credential vault.
pub fn save_steamgriddb_api_key(api_key: &str) -> Result<()> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        return delete_secret(STEAMGRIDDB_API_KEY_SECRET);
    }
    store_secret(STEAMGRIDDB_API_KEY_SECRET, trimmed)
}

/// Returns `true` if a SteamGridDB API key is stored in the OS credential vault.
pub fn has_steamgriddb_api_key() -> Result<bool> {
    Ok(load_secret(STEAMGRIDDB_API_KEY_SECRET)?
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false))
}

pub(crate) fn load_steamgriddb_api_key() -> Result<Option<String>> {
    Ok(load_secret(STEAMGRIDDB_API_KEY_SECRET)?
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty()))
}

pub(crate) fn sanitize_cache_dir_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "game".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub(crate) fn percent_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(*byte as char);
        } else if *byte == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

fn strip_delimited_segments(input: &str, open: char, close: char) -> String {
    let mut out = String::with_capacity(input.len());
    let mut depth = 0usize;
    for ch in input.chars() {
        if ch == open {
            depth += 1;
        } else if ch == close && depth > 0 {
            depth -= 1;
        } else if depth == 0 {
            out.push(ch);
        }
    }
    out
}

/// Strips trademark symbols, parenthetical tags, and edition suffixes for accurate store search.
pub fn normalize_title_for_search(title: &str) -> String {
    let mut s = title.replace(['™', '®', '©'], " ");
    s = strip_delimited_segments(&s, '(', ')');
    s = strip_delimited_segments(&s, '[', ']');

    let mut cleaned = s.split_whitespace().collect::<Vec<_>>().join(" ");

    loop {
        let lower = cleaned.to_ascii_lowercase();
        let mut trimmed_any = false;
        for suffix in EDITION_SUFFIXES {
            if lower.ends_with(suffix) {
                let cut_at = cleaned.len().saturating_sub(suffix.len());
                cleaned = cleaned[..cut_at]
                    .trim_end_matches(|c: char| {
                        c.is_whitespace() || matches!(c, ':' | '-' | '–' | '—')
                    })
                    .to_owned();
                trimmed_any = true;
                break;
            }
        }
        if !trimmed_any {
            break;
        }
    }

    cleaned
        .trim_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '-' | '–' | '—'))
        .to_owned()
}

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

fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn extract_year_from_date(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    for win in bytes.windows(4) {
        if win.iter().all(|b| b.is_ascii_digit()) {
            let year_str = std::str::from_utf8(win).ok()?;
            if let Ok(year) = year_str.parse::<u16>() {
                if (1970..=2099).contains(&year) {
                    return Some(year_str.to_owned());
                }
            }
        }
    }
    None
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

fn parse_gog_product_obj(product: &serde_json::Value) -> Option<GogCatalogMatch> {
    let title = product.get("title")?.as_str()?.trim().to_owned();
    let id = product
        .get("id")
        .and_then(|v| {
            v.as_str()
                .map(ToOwned::to_owned)
                .or_else(|| v.as_u64().map(|n| n.to_string()))
        })
        .unwrap_or_else(|| title.clone());

    let cover_vertical = product
        .get("boxArtImage")
        .or_else(|| product.get("coverVertical"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let cover_horizontal = product
        .get("coverHorizontal")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let developer = product
        .get("developers")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned);
    let publisher = product
        .get("publishers")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned);
    let release_year = product
        .get("releaseDate")
        .and_then(|v| v.as_str())
        .and_then(extract_year_from_date);
    let genres = product
        .get("genres")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|g| {
                    g.get("name")
                        .and_then(|v| v.as_str())
                        .or_else(|| g.as_str())
                })
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .take(4)
                .collect()
        })
        .unwrap_or_default();

    Some(GogCatalogMatch {
        id,
        title,
        cover_vertical,
        cover_horizontal,
        developer,
        publisher,
        release_year,
        genres,
    })
}

/// Parses GOG's public `catalog.gog.com/v1/catalog` JSON search response into scored candidates.
pub fn parse_gog_catalog_candidates(
    json_str: &str,
    query_title: &str,
) -> Vec<MetadataSearchCandidate> {
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return Vec::new();
    };
    let Some(products) = parsed.get("products").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out: Vec<MetadataSearchCandidate> = products
        .iter()
        .filter_map(parse_gog_product_obj)
        .map(|m| {
            let preview_url = m.cover_vertical.clone().or_else(|| m.cover_horizontal.clone());
            let mut extra_assets = Vec::new();
            if let Some(ref cv) = m.cover_vertical {
                extra_assets.push(MediaAssetOption {
                    id: format!("gog-{}-cover", m.id),
                    kind: MediaAssetKind::Cover,
                    provider: "gog".to_owned(),
                    label: format!("{} — GOG Box Art", m.title),
                    url: Some(cv.clone()),
                    local_path: None,
                    width: None,
                    height: None,
                });
            }
            if let Some(ref ch) = m.cover_horizontal {
                extra_assets.push(MediaAssetOption {
                    id: format!("gog-{}-hero", m.id),
                    kind: MediaAssetKind::Hero,
                    provider: "gog".to_owned(),
                    label: format!("{} — GOG Banner", m.title),
                    url: Some(ch.clone()),
                    local_path: None,
                    width: None,
                    height: None,
                });
            }
            MetadataSearchCandidate {
                provider: "gog".to_owned(),
                provider_id: m.id,
                confidence: score_candidate(query_title, &m.title),
                title: m.title,
                release_year: m.release_year,
                developer: m.developer,
                publisher: m.publisher,
                description: None,
                genres: m.genres,
                cover_url: m.cover_vertical,
                preview_url,
                hero_url: m.cover_horizontal,
                logo_url: None,
                extra_assets,
            }
        })
        .collect();
    out.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    out
}

/// Parses GOG's public `catalog.gog.com/v1/catalog` JSON search response (first entry for legacy callers).
pub fn parse_gog_catalog_json(json_str: &str) -> Option<GogCatalogMatch> {
    let parsed: serde_json::Value = serde_json::from_str(json_str).ok()?;
    let product = parsed.get("products")?.as_array()?.first()?;
    parse_gog_product_obj(product)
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

fn copy_cached_asset(src: &Path, dest_dir: &Path, base_name: &str) -> Option<PathBuf> {
    if !src.is_file() {
        return None;
    }
    let ext = src
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "jpg" | "jpeg" | "png" | "webp"))
        .unwrap_or_else(|| "jpg".to_owned());
    let normalized_ext = if ext == "jpeg" { "jpg" } else { ext.as_str() };
    let dest = dest_dir.join(format!("{base_name}.{normalized_ext}"));
    if fs::copy(src, &dest).is_ok() {
        Some(dest)
    } else {
        None
    }
}

fn find_in_steam_appid_dir(appid_dir: &Path, filenames: &[&str]) -> Option<PathBuf> {
    for name in filenames {
        let direct = appid_dir.join(name);
        if direct.is_file() {
            return Some(direct);
        }
    }
    // Modern Steam clients store hashed subdirectories inside `librarycache/<appid>/<hash>/<file>`.
    let entries = fs::read_dir(appid_dir).ok()?;
    for entry in entries.flatten() {
        let sub = entry.path();
        if sub.is_dir() {
            for name in filenames {
                let nested = sub.join(name);
                if nested.is_file() {
                    return Some(nested);
                }
            }
        }
    }
    None
}

/// Tier 1 offline resolver that scans known local Steam `appcache/librarycache` roots (flat + hashed subdirs) and install dirs.
pub fn resolve_local_store_cache_with_roots(
    input: &MetadataResolveInput,
    steam_roots: &[PathBuf],
    dest_dir: &Path,
) -> (
    Option<PathBuf>,
    Option<PathBuf>,
    Option<PathBuf>,
    Option<PathBuf>,
) {
    let mut cover = None;
    let mut hero = None;
    let mut logo = None;
    let mut icon = None;

    if input.store == StoreKind::Steam && !input.store_app_id.trim().is_empty() {
        let appid = input.store_app_id.trim();
        for root in steam_roots {
            let lib_cache = root.join("appcache").join("librarycache");
            if !lib_cache.is_dir() {
                continue;
            }
            let appid_dir = lib_cache.join(appid);
            if cover.is_none() {
                let flat = [
                    lib_cache.join(format!("{appid}_library_600x900.jpg")),
                    lib_cache.join(format!("{appid}_library_capsule.jpg")),
                ];
                cover = flat
                    .iter()
                    .find_map(|p| copy_cached_asset(p, dest_dir, "cover"))
                    .or_else(|| {
                        find_in_steam_appid_dir(
                            &appid_dir,
                            &["library_600x900.jpg", "library_capsule.jpg"],
                        )
                        .and_then(|p| copy_cached_asset(&p, dest_dir, "cover"))
                    });
            }
            if hero.is_none() {
                let flat = [
                    lib_cache.join(format!("{appid}_library_hero.jpg")),
                    lib_cache.join(format!("{appid}_header.jpg")),
                ];
                hero = flat
                    .iter()
                    .find_map(|p| copy_cached_asset(p, dest_dir, "hero"))
                    .or_else(|| {
                        find_in_steam_appid_dir(&appid_dir, &["library_hero.jpg", "header.jpg"])
                            .and_then(|p| copy_cached_asset(&p, dest_dir, "hero"))
                    });
            }
            if logo.is_none() {
                let flat = [lib_cache.join(format!("{appid}_logo.png"))];
                logo = flat
                    .iter()
                    .find_map(|p| copy_cached_asset(p, dest_dir, "logo"))
                    .or_else(|| {
                        find_in_steam_appid_dir(&appid_dir, &["logo.png"])
                            .and_then(|p| copy_cached_asset(&p, dest_dir, "logo"))
                    });
            }
            if icon.is_none() {
                let flat = [lib_cache.join(format!("{appid}_icon.jpg"))];
                icon = flat
                    .iter()
                    .find_map(|p| copy_cached_asset(p, dest_dir, "icon"))
                    .or_else(|| {
                        find_in_steam_appid_dir(&appid_dir, &["icon.jpg"])
                            .and_then(|p| copy_cached_asset(&p, dest_dir, "icon"))
                    });
            }
        }
    }

    if let Some(install_dir) = &input.install_path {
        if install_dir.is_dir() {
            if cover.is_none() {
                for name in ["cover.jpg", "cover.png", "poster.jpg", "poster.png"] {
                    if let Some(found) =
                        copy_cached_asset(&install_dir.join(name), dest_dir, "cover")
                    {
                        cover = Some(found);
                        break;
                    }
                }
            }
            if hero.is_none() {
                for name in ["hero.jpg", "hero.png", "banner.jpg", "banner.png"] {
                    if let Some(found) =
                        copy_cached_asset(&install_dir.join(name), dest_dir, "hero")
                    {
                        hero = Some(found);
                        break;
                    }
                }
            }
            if icon.is_none() {
                for name in ["icon.png", "icon.jpg"] {
                    if let Some(found) =
                        copy_cached_asset(&install_dir.join(name), dest_dir, "icon")
                    {
                        icon = Some(found);
                        break;
                    }
                }
            }
        }
    }

    (cover, hero, logo, icon)
}

/// Scans local Steam `librarycache` roots and optional install dir for all available offline image variants.
pub(crate) fn collect_local_store_gallery_with_roots(
    input: &MetadataResolveInput,
    steam_roots: &[PathBuf],
) -> Vec<MediaAssetOption> {
    let mut assets = Vec::new();
    if input.store == StoreKind::Steam && !input.store_app_id.trim().is_empty() {
        let appid = input.store_app_id.trim();
        let candidates = [
            ("library_600x900_2x.jpg", MediaAssetKind::Cover, "Steam Local 600x900 2x"),
            ("library_600x900.jpg", MediaAssetKind::Cover, "Steam Local 600x900"),
            ("library_capsule.jpg", MediaAssetKind::Cover, "Steam Local Capsule"),
            ("library_hero.jpg", MediaAssetKind::Hero, "Steam Local Hero"),
            ("header.jpg", MediaAssetKind::Hero, "Steam Local Header"),
            ("logo.png", MediaAssetKind::Logo, "Steam Local Logo"),
            ("icon.jpg", MediaAssetKind::Icon, "Steam Local Icon"),
        ];
        for root in steam_roots {
            let lib_cache = root.join("appcache").join("librarycache");
            if !lib_cache.is_dir() {
                continue;
            }
            let appid_dir = lib_cache.join(appid);
            for (fname, kind, label) in candidates {
                let flat = lib_cache.join(format!("{appid}_{fname}"));
                let found = if flat.is_file() {
                    Some(flat)
                } else {
                    find_in_steam_appid_dir(&appid_dir, &[fname])
                };
                if let Some(p) = found {
                    let dims = inspect_image_dimensions_path(&p);
                    assets.push(MediaAssetOption {
                        id: format!("local-steam-{appid}-{fname}"),
                        kind,
                        provider: "local_steam_cache".to_owned(),
                        label: label.to_owned(),
                        url: None,
                        local_path: Some(p),
                        width: dims.map(|(w, _)| w),
                        height: dims.map(|(_, h)| h),
                    });
                }
            }
        }
    }

    if let Some(install_dir) = &input.install_path {
        if install_dir.is_dir() {
            for (fname, kind, label) in [
                ("cover.jpg", MediaAssetKind::Cover, "Local Folder Cover"),
                ("cover.png", MediaAssetKind::Cover, "Local Folder Cover"),
                ("poster.jpg", MediaAssetKind::Cover, "Local Folder Poster"),
                ("hero.jpg", MediaAssetKind::Hero, "Local Folder Hero"),
                ("banner.jpg", MediaAssetKind::Hero, "Local Folder Banner"),
                ("icon.png", MediaAssetKind::Icon, "Local Folder Icon"),
            ] {
                let p = install_dir.join(fname);
                if p.is_file() {
                    let dims = inspect_image_dimensions_path(&p);
                    assets.push(MediaAssetOption {
                        id: format!("local-dir-{fname}"),
                        kind,
                        provider: "local_install".to_owned(),
                        label: label.to_owned(),
                        url: None,
                        local_path: Some(p),
                        width: dims.map(|(w, _)| w),
                        height: dims.map(|(_, h)| h),
                    });
                }
            }
        }
    }
    assets
}

fn extension_from_url(url: &str, default_ext: &str) -> &'static str {
    let path_part = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    if path_part.ends_with(".jpg") || path_part.ends_with(".jpeg") {
        "jpg"
    } else if path_part.ends_with(".png") {
        "png"
    } else if path_part.ends_with(".webp") {
        "webp"
    } else if default_ext == "png" {
        "png"
    } else {
        "jpg"
    }
}

/// Lightweight header-only image dimension decoding from memory bytes.
pub fn inspect_image_dimensions_bytes(bytes: &[u8]) -> Option<(u32, u32)> {
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let (w, h) = reader.into_dimensions().ok()?;
    if w > 0 && h > 0 {
        Some((w, h))
    } else {
        None
    }
}

/// Lightweight header-only image dimension decoding from a cached file path.
pub fn inspect_image_dimensions_path(path: &Path) -> Option<(u32, u32)> {
    let reader = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let (w, h) = reader.into_dimensions().ok()?;
    if w > 0 && h > 0 {
        Some((w, h))
    } else {
        None
    }
}

/// Classifies an image's dimensions into `Portrait`, `Square`, or `Landscape`.
pub fn classify_cover_aspect(width: u32, height: u32) -> CoverAspect {
    if width == 0 || height == 0 {
        return CoverAspect::Portrait;
    }
    let ratio = (width as f64) / (height as f64);
    if height > width && ratio <= 0.88 {
        CoverAspect::Portrait
    } else if ratio <= 1.15 {
        if height > width {
            CoverAspect::Portrait
        } else {
            CoverAspect::Square
        }
    } else {
        CoverAspect::Landscape
    }
}

/// Returns `true` when dimensions represent a genuine vertical box-art poster (`height > width`, `0.50..=0.88`).
pub fn is_preferred_portrait(width: u32, height: u32) -> bool {
    if width == 0 || height == 0 || height <= width {
        return false;
    }
    let ratio = (width as f64) / (height as f64);
    (0.50..=0.88).contains(&ratio)
}

pub(crate) struct DownloadedCoverCandidate {
    pub bytes: Vec<u8>,
    pub ext: &'static str,
    pub dims: Option<(u32, u32)>,
    pub aspect: Option<CoverAspect>,
}

impl DownloadedCoverCandidate {
    pub fn write_to(&self, dest_dir: &Path, base_name: &str) -> Option<PathBuf> {
        let dest = dest_dir.join(format!("{base_name}.{}", self.ext));
        fs::write(&dest, &self.bytes).ok()?;
        Some(dest)
    }
}

pub(crate) fn fetch_cover_candidate(
    client: &reqwest::blocking::Client,
    url: &str,
    default_ext: &str,
) -> Option<DownloadedCoverCandidate> {
    let resp = client.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().ok()?;
    if bytes.len() < 512 {
        return None;
    }
    let dims = inspect_image_dimensions_bytes(&bytes);
    let aspect = dims.map(|(w, h)| classify_cover_aspect(w, h));
    let ext = extension_from_url(url, default_ext);
    Some(DownloadedCoverCandidate {
        bytes: bytes.to_vec(),
        ext,
        dims,
        aspect,
    })
}

pub(crate) fn download_image_if_valid(
    client: &reqwest::blocking::Client,
    url: &str,
    dest_dir: &Path,
    base_name: &str,
    default_ext: &str,
) -> Option<PathBuf> {
    let cand = fetch_cover_candidate(client, url, default_ext)?;
    cand.write_to(dest_dir, base_name)
}

pub(crate) struct PluggableSteamGridAssets {
    pub cover_path: Option<PathBuf>,
    pub hero_path: Option<PathBuf>,
    pub logo_path: Option<PathBuf>,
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
        notes.push(format!("No confident SteamGridDB title match found for '{title}'."));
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
