//! 100% API-keyless 3-tier Universal Metadata & Artwork Engine (`coldshelf-core::metadata`).
//!
//! Tier 1: Local offline Store caches (`Steam/appcache/librarycache/` + GOG/Epic/Manual assets)
//! Tier 2: Keyless Steam Store Search & Public CDN (`shared.fastly.steamstatic.com` + `appdetails`)
//! Tier 3: Keyless GOG Public Catalog fallback (`catalog.gog.com/v1/catalog`)
//! Optional override: User-supplied SteamGridDB API key when present in OS keyring.

use crate::artwork::{fetch_game_artwork, has_steamgriddb_api_key};
use crate::error::Result;
use crate::model::{GameRichMetadata, StoreKind};
use crate::stores::steam::SteamAdapter;
use chrono::Utc;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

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

/// Computes the canonical metadata key (`{store}:{store_app_id}`) matching `vault_planner::game_key`.
pub fn metadata_game_key(store: StoreKind, store_app_id: &str) -> String {
    let store_str = match store {
        StoreKind::Steam => "steam",
        StoreKind::Gog => "gog",
        StoreKind::Epic => "epic",
        StoreKind::Amazon => "amazon",
        StoreKind::Manual => "manual",
    };
    format!("{store_str}:{store_app_id}")
}

fn sanitize_cache_dir_name(game_key: &str) -> String {
    let mut out = String::with_capacity(game_key.len());
    for ch in game_key.chars() {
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

fn percent_encode(raw: &str) -> String {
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

    // Normalize whitespace and colons/dashes spacing
    let mut cleaned = s.split_whitespace().collect::<Vec<_>>().join(" ");

    loop {
        let lower = cleaned.to_ascii_lowercase();
        let mut trimmed_any = false;
        for suffix in EDITION_SUFFIXES {
            if lower.ends_with(suffix) {
                let cut_at = cleaned.len().saturating_sub(suffix.len());
                cleaned = cleaned[..cut_at]
                    .trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '-' | '–' | '—'))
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
) -> (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>, Option<PathBuf>) {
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
                    if let Some(found) = copy_cached_asset(&install_dir.join(name), dest_dir, "cover") {
                        cover = Some(found);
                        break;
                    }
                }
            }
            if hero.is_none() {
                for name in ["hero.jpg", "hero.png", "banner.jpg", "banner.png"] {
                    if let Some(found) = copy_cached_asset(&install_dir.join(name), dest_dir, "hero") {
                        hero = Some(found);
                        break;
                    }
                }
            }
            if icon.is_none() {
                for name in ["icon.png", "icon.jpg"] {
                    if let Some(found) = copy_cached_asset(&install_dir.join(name), dest_dir, "icon") {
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

fn download_image_if_valid(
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

fn existing_valid_path(path: Option<&PathBuf>) -> Option<PathBuf> {
    path.filter(|p| p.is_file()).cloned()
}

/// Resolves complete rich metadata & artwork using the 3-tier keyless chain.
/// Network errors degrade gracefully so offline launches always preserve Tier 1 / partial results.
pub fn resolve_game_metadata(
    input: &MetadataResolveInput,
    cache_root: &Path,
    existing: Option<&GameRichMetadata>,
) -> Result<GameRichMetadata> {
    let game_key = metadata_game_key(input.store, &input.store_app_id);
    let asset_dir = cache_root
        .join("artwork_cache")
        .join(sanitize_cache_dir_name(&game_key));
    fs::create_dir_all(&asset_dir)?;

    let mut meta = GameRichMetadata {
        game_key: game_key.clone(),
        title: input.title.clone(),
        description: existing.and_then(|e| e.description.clone()),
        developer: existing.and_then(|e| e.developer.clone()),
        publisher: existing.and_then(|e| e.publisher.clone()),
        franchise: existing.and_then(|e| e.franchise.clone()),
        release_year: existing.and_then(|e| e.release_year.clone()),
        genres: existing.map(|e| e.genres.clone()).unwrap_or_default(),
        cover_path: existing_valid_path(existing.and_then(|e| e.cover_path.as_ref())),
        hero_path: existing_valid_path(existing.and_then(|e| e.hero_path.as_ref())),
        logo_path: existing_valid_path(existing.and_then(|e| e.logo_path.as_ref())),
        icon_path: existing_valid_path(existing.and_then(|e| e.icon_path.as_ref())),
        source: existing
            .map(|e| e.source.clone())
            .unwrap_or_else(|| "local_heuristic".to_owned()),
        updated_at: Utc::now(),
    };

    // Tier 1: Local offline Store caches
    let steam_roots = SteamAdapter::candidate_steam_roots();
    let (local_cover, local_hero, local_logo, local_icon) =
        resolve_local_store_cache_with_roots(input, &steam_roots, &asset_dir);
    if meta.cover_path.is_none() {
        meta.cover_path = local_cover;
    }
    if meta.hero_path.is_none() {
        meta.hero_path = local_hero;
    }
    if meta.logo_path.is_none() {
        meta.logo_path = local_logo;
    }
    if meta.icon_path.is_none() {
        meta.icon_path = local_icon;
    }
    if meta.cover_path.is_some() || meta.hero_path.is_some() {
        meta.source = "local_steam_cache".to_owned();
    }

    let needs_network = meta.cover_path.is_none()
        || meta.hero_path.is_none()
        || meta.description.is_none()
        || meta.developer.is_none();

    if needs_network {
        if let Ok(client) = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(8))
            .user_agent("ColdShelf/0.2")
            .build()
        {
            let clean_title = normalize_title_for_search(&input.title);
            let search_title = if clean_title.is_empty() {
                input.title.as_str()
            } else {
                clean_title.as_str()
            };

            // Tier 2: Keyless Steam Store Search & Public CDN (all stores)
            let direct_steam_id = if input.store == StoreKind::Steam
                && input.store_app_id.chars().all(|c| c.is_ascii_digit())
            {
                Some(input.store_app_id.clone())
            } else {
                None
            };

            let steam_app_id = direct_steam_id.or_else(|| {
                let search_url = format!(
                    "https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US",
                    percent_encode(search_title)
                );
                let body = client.get(&search_url).send().ok()?.text().ok()?;
                parse_steam_storesearch_appid(&body, search_title)
            });

            if let Some(appid) = steam_app_id {
                if meta.cover_path.is_none() {
                    let cover_urls = [
                        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_600x900_2x.jpg"),
                        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_600x900.jpg"),
                        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/header.jpg"),
                    ];
                    meta.cover_path = cover_urls
                        .iter()
                        .find_map(|url| download_image_if_valid(&client, url, &asset_dir, "cover", "jpg"));
                }
                if meta.hero_path.is_none() {
                    let hero_url = format!(
                        "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_hero.jpg"
                    );
                    meta.hero_path =
                        download_image_if_valid(&client, &hero_url, &asset_dir, "hero", "jpg");
                }
                if meta.logo_path.is_none() {
                    let logo_url = format!(
                        "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/logo.png"
                    );
                    meta.logo_path =
                        download_image_if_valid(&client, &logo_url, &asset_dir, "logo", "png");
                }

                if meta.description.is_none()
                    || meta.developer.is_none()
                    || meta.release_year.is_none()
                    || meta.genres.is_empty()
                {
                    let details_url = format!(
                        "https://store.steampowered.com/api/appdetails?appids={appid}&l=english"
                    );
                    if let Some(details_json) =
                        client.get(&details_url).send().ok().and_then(|r| r.text().ok())
                    {
                        if let Some(details) = parse_steam_appdetails_json(&details_json, &appid) {
                            if meta.description.is_none() {
                                meta.description = details.description;
                            }
                            if meta.developer.is_none() {
                                meta.developer = details.developer;
                            }
                            if meta.publisher.is_none() {
                                meta.publisher = details.publisher;
                            }
                            if meta.release_year.is_none() {
                                meta.release_year = details.release_year;
                            }
                            if meta.genres.is_empty() {
                                meta.genres = details.genres;
                            }
                        }
                    }
                }

                if meta.cover_path.is_some()
                    || meta.hero_path.is_some()
                    || meta.description.is_some()
                {
                    meta.source = "steam_keyless".to_owned();
                }
            }

            // Tier 3: Keyless GOG Public Catalog Fallback
            if meta.cover_path.is_none() || meta.developer.is_none() {
                let gog_url = format!(
                    "https://catalog.gog.com/v1/catalog?query=like:{}",
                    percent_encode(search_title)
                );
                if let Some(gog_json) = client
                    .get(&gog_url)
                    .send()
                    .ok()
                    .and_then(|r| r.text().ok())
                {
                    if let Some(gog) = parse_gog_catalog_json(&gog_json) {
                        if meta.cover_path.is_none() {
                            if let Some(url) = gog.cover_vertical.as_deref() {
                                meta.cover_path =
                                    download_image_if_valid(&client, url, &asset_dir, "cover", "jpg");
                            }
                        }
                        if meta.hero_path.is_none() {
                            if let Some(url) = gog.cover_horizontal.as_deref() {
                                meta.hero_path =
                                    download_image_if_valid(&client, url, &asset_dir, "hero", "jpg");
                            }
                        }
                        if meta.developer.is_none() {
                            meta.developer = gog.developer;
                        }
                        if meta.publisher.is_none() {
                            meta.publisher = gog.publisher;
                        }
                        if meta.release_year.is_none() {
                            meta.release_year = gog.release_year;
                        }
                        if meta.genres.is_empty() {
                            meta.genres = gog.genres;
                        }
                        if meta.cover_path.is_some() {
                            meta.source = "gog_keyless".to_owned();
                        }
                    }
                }
            }
        }
    }

    // Optional power-user SteamGridDB override (only when user explicitly saved a key)
    if (meta.cover_path.is_none() || meta.hero_path.is_none() || meta.logo_path.is_none())
        && has_steamgriddb_api_key().unwrap_or(false)
    {
        if let Ok(bundle) = fetch_game_artwork(
            &input.title,
            input.store,
            &input.store_app_id,
            &cache_root.join("artwork_cache"),
        ) {
            if meta.cover_path.is_none() {
                meta.cover_path = bundle.cover_path;
            }
            if meta.hero_path.is_none() {
                meta.hero_path = bundle.hero_path;
            }
            if meta.logo_path.is_none() {
                meta.logo_path = bundle.logo_path;
            }
            if bundle.source == "steamgriddb" {
                meta.source = "steamgriddb".to_owned();
            }
        }
    }

    meta.updated_at = Utc::now();
    Ok(meta)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn normalizes_titles_stripping_trademarks_and_editions() {
        assert_eq!(
            normalize_title_for_search("Starlight Chronicles: Definitive Edition™"),
            "Starlight Chronicles"
        );
        assert_eq!(
            normalize_title_for_search("Nebula Drift (Store) [2024]"),
            "Nebula Drift"
        );
        assert_eq!(
            normalize_title_for_search("Horizon Signal® Ultimate Edition"),
            "Horizon Signal"
        );
    }

    #[test]
    fn parses_steam_storesearch_json_fixture() {
        let json = r#"{
            "total": 2,
            "items": [
                { "id": 6200, "name": "Portal 2 Soundtrack" },
                { "id": 620, "name": "Portal 2" }
            ]
        }"#;
        assert_eq!(
            parse_steam_storesearch_appid(json, "Portal 2"),
            Some("620".to_owned())
        );
    }

    #[test]
    fn parses_steam_appdetails_json_fixture() {
        let json = r#"{
            "620": {
                "success": true,
                "data": {
                    "short_description": "The <b>Perpetual Testing Initiative</b> expands co-op!",
                    "developers": ["Valve"],
                    "publishers": ["Valve"],
                    "release_date": { "coming_soon": false, "date": "18 Apr, 2011" },
                    "genres": [
                        { "id": "1", "description": "Action" },
                        { "id": "25", "description": "Adventure" }
                    ]
                }
            }
        }"#;
        let details = parse_steam_appdetails_json(json, "620").unwrap();
        assert_eq!(
            details.description.as_deref(),
            Some("The Perpetual Testing Initiative expands co-op!")
        );
        assert_eq!(details.developer.as_deref(), Some("Valve"));
        assert_eq!(details.publisher.as_deref(), Some("Valve"));
        assert_eq!(details.release_year.as_deref(), Some("2011"));
        assert_eq!(details.genres, vec!["Action", "Adventure"]);
    }

    #[test]
    fn parses_gog_catalog_json_fixture() {
        let json = r#"{
            "products": [
                {
                    "id": "1163487128",
                    "title": "The Coma: Recut",
                    "coverVertical": "https://images.gog.com/coma_v.jpg",
                    "coverHorizontal": "https://images.gog.com/coma_h.jpg",
                    "developers": ["Devespresso Games"],
                    "publishers": ["Digerati"],
                    "releaseDate": "2017.09.22",
                    "genres": [{ "name": "Adventure" }, { "name": "Indie" }]
                }
            ]
        }"#;
        let parsed = parse_gog_catalog_json(json).unwrap();
        assert_eq!(parsed.title, "The Coma: Recut");
        assert_eq!(
            parsed.cover_vertical.as_deref(),
            Some("https://images.gog.com/coma_v.jpg")
        );
        assert_eq!(parsed.developer.as_deref(), Some("Devespresso Games"));
        assert_eq!(parsed.release_year.as_deref(), Some("2017"));
        assert_eq!(parsed.genres, vec!["Adventure", "Indie"]);
    }

    #[test]
    fn tier1_reads_local_steam_librarycache_offline() {
        let dir = tempdir().unwrap();
        let steam_root = dir.path().join("Steam");
        let cache = steam_root.join("appcache").join("librarycache");
        fs::create_dir_all(&cache).unwrap();

        fs::write(cache.join("620_library_600x900.jpg"), b"fake-jpg-cover").unwrap();
        fs::write(cache.join("620_library_hero.jpg"), b"fake-jpg-hero").unwrap();
        fs::write(cache.join("620_logo.png"), b"fake-png-logo").unwrap();

        let dest = dir.path().join("out");
        fs::create_dir_all(&dest).unwrap();

        let input = MetadataResolveInput {
            title: "Portal 2".to_owned(),
            store: StoreKind::Steam,
            store_app_id: "620".to_owned(),
            install_path: None,
        };
        let (cover, hero, logo, icon) =
            resolve_local_store_cache_with_roots(&input, &[steam_root], &dest);

        assert!(cover.as_ref().is_some_and(|p| p.is_file()));
        assert!(hero.as_ref().is_some_and(|p| p.is_file()));
        assert!(logo.as_ref().is_some_and(|p| p.is_file()));
        assert!(icon.is_none());
    }
}
