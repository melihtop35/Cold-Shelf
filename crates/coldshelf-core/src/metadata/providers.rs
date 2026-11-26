//! Unified metadata & artwork providers (Tier 1 local cache, Tier 2 Steam keyless,
//! Tier 3 GOG keyless, and optional SteamGridDB keyring override).

use crate::accounts::keyring_store::{delete_secret, load_secret, store_secret};
use crate::error::Result;
use crate::model::StoreKind;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const STEAMGRIDDB_API_KEY_SECRET: &str = "coldshelf:steamgriddb_api_key";

const EDITION_SUFFIXES: &[&str] = &[
    "game of the year edition",
    "definitive edition",
    "complete edition",
    "ultimate edition",
    "enhanced edition",
    "deluxe edition",
    "collector's edition",
    "collectors edition",
    "director's cut",
    "directors cut",
    "anniversary edition",
    "special edition",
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
    pub description: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub release_year: Option<String>,
    pub genres: Vec<String>,
}

/// Parsed match from GOG's public `catalog.gog.com/v1/catalog` JSON endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GogCatalogMatch {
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

fn normalized_tokens(input: &str) -> HashSet<String> {
    normalize_title_for_search(input)
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

/// Parses Steam's keyless `storesearch` JSON response and picks the closest AppID for `query_title`.
pub fn parse_steam_storesearch_appid(json_str: &str, query_title: &str) -> Option<String> {
    let parsed: serde_json::Value = serde_json::from_str(json_str).ok()?;
    let items = parsed.get("items")?.as_array()?;
    if items.is_empty() {
        return None;
    }

    let query_norm = normalize_title_for_search(query_title).to_ascii_lowercase();
    let query_tokens = normalized_tokens(query_title);

    let mut best: Option<(usize, String)> = None;
    for (idx, item) in items.iter().enumerate() {
        let id = item.get("id").and_then(|v| {
            v.as_u64()
                .map(|n| n.to_string())
                .or_else(|| v.as_str().map(ToOwned::to_owned))
        });
        let Some(id_str) = id else {
            continue;
        };
        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let name_norm = normalize_title_for_search(name).to_ascii_lowercase();

        if !query_norm.is_empty() && name_norm == query_norm {
            return Some(id_str);
        }

        let item_tokens = normalized_tokens(name);
        let overlap = query_tokens.intersection(&item_tokens).count();
        let score = overlap * 100 + usize::from(idx == 0) * 10;
        match &best {
            Some((best_score, _)) if score <= *best_score => {}
            _ => best = Some((score, id_str)),
        }
    }

    best.map(|(_, id)| id)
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

    Some(SteamAppDetails {
        description,
        developer,
        publisher,
        release_year,
        genres,
    })
}

/// Parses GOG's public `catalog.gog.com/v1/catalog` JSON search response.
pub fn parse_gog_catalog_json(json_str: &str) -> Option<GogCatalogMatch> {
    let parsed: serde_json::Value = serde_json::from_str(json_str).ok()?;
    let product = parsed.get("products")?.as_array()?.first()?;
    let title = product.get("title")?.as_str()?.trim().to_owned();

    let cover_vertical = product
        .get("coverVertical")
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned);
    let cover_horizontal = product
        .get("coverHorizontal")
        .and_then(|v| v.as_str())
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
        title,
        cover_vertical,
        cover_horizontal,
        developer,
        publisher,
        release_year,
        genres,
    })
}

/// Extracts the first SteamGridDB game ID from `/search/autocomplete/{term}` JSON.
pub fn parse_steamgriddb_search_first_id(json: &str) -> Option<u64> {
    let parsed: serde_json::Value = serde_json::from_str(json).ok()?;
    if parsed.get("success").and_then(|v| v.as_bool()) == Some(false) {
        return None;
    }
    parsed
        .get("data")?
        .as_array()?
        .first()?
        .get("id")?
        .as_u64()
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

/// Tier 1 offline resolver that scans known local Steam `appcache/librarycache` roots and install dirs.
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
            if cover.is_none() {
                let candidates = [
                    lib_cache.join(format!("{appid}_library_600x900.jpg")),
                    lib_cache.join(appid).join("library_600x900.jpg"),
                    lib_cache.join(format!("{appid}_library_capsule.jpg")),
                ];
                cover = candidates
                    .iter()
                    .find_map(|p| copy_cached_asset(p, dest_dir, "cover"));
            }
            if hero.is_none() {
                let candidates = [
                    lib_cache.join(format!("{appid}_library_hero.jpg")),
                    lib_cache.join(appid).join("library_hero.jpg"),
                ];
                hero = candidates
                    .iter()
                    .find_map(|p| copy_cached_asset(p, dest_dir, "hero"));
            }
            if logo.is_none() {
                let candidates = [
                    lib_cache.join(format!("{appid}_logo.png")),
                    lib_cache.join(appid).join("logo.png"),
                ];
                logo = candidates
                    .iter()
                    .find_map(|p| copy_cached_asset(p, dest_dir, "logo"));
            }
            if icon.is_none() {
                let candidates = [
                    lib_cache.join(format!("{appid}_icon.jpg")),
                    lib_cache.join(appid).join("icon.jpg"),
                ];
                icon = candidates
                    .iter()
                    .find_map(|p| copy_cached_asset(p, dest_dir, "icon"));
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

pub(crate) fn download_image_if_valid(
    client: &reqwest::blocking::Client,
    url: &str,
    dest_dir: &Path,
    base_name: &str,
    default_ext: &str,
) -> Option<PathBuf> {
    let resp = client.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().ok()?;
    if bytes.len() < 512 {
        return None;
    }
    let ext = extension_from_url(url, default_ext);
    let dest = dest_dir.join(format!("{base_name}.{ext}"));
    fs::write(&dest, &bytes).ok()?;
    Some(dest)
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

    let Some(game_id) = parse_steamgriddb_search_first_id(&body) else {
        notes.push(format!("No SteamGridDB title match found for '{title}'."));
        return None;
    };

    let fetch_first = |endpoint: &str, stem: &str, default_ext: &str| -> Option<PathBuf> {
        let url = format!("https://www.steamgriddb.com/api/v2/{endpoint}/game/{game_id}");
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
