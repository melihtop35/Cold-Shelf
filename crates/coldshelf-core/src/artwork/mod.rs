use crate::accounts::keyring_store::{delete_secret, load_secret, store_secret};
use crate::error::{ColdShelfError, Result};
use crate::model::StoreKind;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const STEAMGRIDDB_API_KEY_SECRET: &str = "coldshelf:steamgriddb_api_key";

/// Local artwork files fetched or resolved for a game title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

fn sanitize_cache_slug(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "game".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn percent_encode_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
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

fn extension_from_url(url: &str, default_ext: &str) -> &'static str {
    let path_part = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    if path_part.ends_with(".jpg") || path_part.ends_with(".jpeg") {
        "jpg"
    } else if path_part.ends_with(".png") {
        "png"
    } else if path_part.ends_with(".webp") {
        "webp"
    } else if default_ext == "jpg" {
        "jpg"
    } else {
        "png"
    }
}

fn download_asset_to_file(
    client: &reqwest::blocking::Client,
    url: &str,
    dest_without_ext: &Path,
    default_ext: &str,
) -> Option<PathBuf> {
    let response = client.get(url).send().ok()?;
    if !response.status().is_success() {
        return None;
    }
    let ext = extension_from_url(url, default_ext);
    let dest = dest_without_ext.with_extension(ext);
    let bytes = response.bytes().ok()?;
    if bytes.is_empty() {
        return None;
    }
    fs::write(&dest, &bytes).ok()?;
    Some(dest)
}

fn fetch_steamgriddb_bundle(
    client: &reqwest::blocking::Client,
    api_key: &str,
    title: &str,
    cache_dir: &Path,
    notes: &mut Vec<String>,
) -> ArtworkBundle {
    let mut bundle = ArtworkBundle {
        game_title: title.to_owned(),
        source: "steamgriddb".to_owned(),
        cover_path: None,
        grid_path: None,
        hero_path: None,
        logo_path: None,
        notes: Vec::new(),
    };

    let search_url = format!(
        "https://www.steamgriddb.com/api/v2/search/autocomplete/{}",
        percent_encode_component(title)
    );
    let resp = match client
        .get(&search_url)
        .bearer_auth(api_key)
        .send()
    {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            notes.push(format!("SteamGridDB search returned HTTP {}", r.status()));
            return bundle;
        }
        Err(err) => {
            notes.push(format!("SteamGridDB search failed: {err}"));
            return bundle;
        }
    };

    let body = match resp.text() {
        Ok(text) => text,
        Err(err) => {
            notes.push(format!("SteamGridDB search body unreadable: {err}"));
            return bundle;
        }
    };

    let Some(game_id) = parse_steamgriddb_search_first_id(&body) else {
        notes.push(format!("No SteamGridDB title match found for '{title}'."));
        return bundle;
    };

    let fetch_first = |endpoint: &str, stem: &str, default_ext: &str| -> Option<PathBuf> {
        let url = format!("https://www.steamgriddb.com/api/v2/{endpoint}/game/{game_id}");
        let res = client.get(&url).bearer_auth(api_key).send().ok()?;
        if !res.status().is_success() {
            return None;
        }
        let json = res.text().ok()?;
        let asset_url = parse_steamgriddb_asset_url(&json)?;
        download_asset_to_file(client, &asset_url, &cache_dir.join(stem), default_ext)
    };

    bundle.grid_path = fetch_first("grids", "grid", "png");
    bundle.cover_path = bundle.grid_path.clone();
    bundle.hero_path = fetch_first("heroes", "hero", "jpg");
    bundle.logo_path = fetch_first("logos", "logo", "png");
    bundle
}

/// Fetches artwork into `cache_root/<game-slug>` using SteamGridDB (if API key is present)
/// and falls back to Steam public CDN assets for Steam titles.
pub fn fetch_game_artwork(
    title: &str,
    store: StoreKind,
    app_id: &str,
    cache_root: &Path,
) -> Result<ArtworkBundle> {
    let cache_dir = cache_root.join(sanitize_cache_slug(title));
    fs::create_dir_all(&cache_dir)?;

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(format!("ColdShelf/{}", crate::CORE_VERSION))
        .build()
        .map_err(|e| ColdShelfError::Http(format!("HTTP client init failed: {e}")))?;

    let mut notes = Vec::new();
    let mut bundle = ArtworkBundle {
        game_title: title.to_owned(),
        source: "none".to_owned(),
        cover_path: None,
        grid_path: None,
        hero_path: None,
        logo_path: None,
        notes: Vec::new(),
    };

    if let Some(api_key) = load_secret(STEAMGRIDDB_API_KEY_SECRET)? {
        let trimmed = api_key.trim();
        if !trimmed.is_empty() {
            let sgdb = fetch_steamgriddb_bundle(&client, trimmed, title, &cache_dir, &mut notes);
            if sgdb.cover_path.is_some()
                || sgdb.hero_path.is_some()
                || sgdb.logo_path.is_some()
            {
                bundle = sgdb;
            }
        }
    } else {
        notes.push("No SteamGridDB API key configured; trying store CDN fallback.".to_owned());
    }

    if store == StoreKind::Steam && app_id.chars().all(|c| c.is_ascii_digit()) && !app_id.is_empty()
    {
        if bundle.cover_path.is_none() {
            let cover_2x = format!(
                "https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/library_600x900_2x.jpg"
            );
            let cover_1x = format!(
                "https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/library_600x900.jpg"
            );
            bundle.cover_path =
                download_asset_to_file(&client, &cover_2x, &cache_dir.join("cover"), "jpg")
                    .or_else(|| {
                        download_asset_to_file(&client, &cover_1x, &cache_dir.join("cover"), "jpg")
                    });
            if bundle.grid_path.is_none() {
                bundle.grid_path = bundle.cover_path.clone();
            }
        }
        if bundle.hero_path.is_none() {
            let hero_url =
                format!("https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/library_hero.jpg");
            bundle.hero_path =
                download_asset_to_file(&client, &hero_url, &cache_dir.join("hero"), "jpg");
        }
        if bundle.logo_path.is_none() {
            let logo_url =
                format!("https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/logo.png");
            bundle.logo_path =
                download_asset_to_file(&client, &logo_url, &cache_dir.join("logo"), "png");
        }
        if bundle.source == "none"
            && (bundle.cover_path.is_some()
                || bundle.hero_path.is_some()
                || bundle.logo_path.is_some())
        {
            bundle.source = "steam_cdn".to_owned();
        }
    }

    bundle.notes = notes;
    Ok(bundle)
}

/// Copies cached artwork assets into `<vol1_dir>/.coldshelf/artwork/` alongside `artwork.json`.
pub fn embed_artwork_into_archive(vol1_dir: &Path, bundle: &ArtworkBundle) -> Result<Vec<PathBuf>> {
    let artwork_dir = vol1_dir.join(".coldshelf").join("artwork");
    fs::create_dir_all(&artwork_dir)?;

    let mut copied = Vec::new();
    let candidates = [
        ("cover", &bundle.cover_path),
        ("grid", &bundle.grid_path),
        ("hero", &bundle.hero_path),
        ("logo", &bundle.logo_path),
    ];

    for (name, maybe_path) in candidates {
        if let Some(src) = maybe_path {
            if src.is_file() {
                let ext = src
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("bin");
                let dest = artwork_dir.join(format!("{name}.{ext}"));
                fs::copy(src, &dest)?;
                copied.push(dest);
            }
        }
    }

    let meta_path = artwork_dir.join("artwork.json");
    let meta_json = serde_json::to_string_pretty(bundle)?;
    fs::write(&meta_path, meta_json)?;
    copied.push(meta_path);

    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn parses_steamgriddb_search_and_media_json() {
        let search_json = r#"{
            "success": true,
            "data": [
                { "id": 54321, "name": "Portal 2" },
                { "id": 99999, "name": "Portal Reloaded" }
            ]
        }"#;
        assert_eq!(parse_steamgriddb_search_first_id(search_json), Some(54321));

        let assets_json = r#"{
            "success": true,
            "data": [
                { "id": 1, "url": "https://cdn2.steamgriddb.com/grid/abc.png" },
                { "id": 2, "url": "https://cdn2.steamgriddb.com/grid/def.jpg" }
            ]
        }"#;
        assert_eq!(
            parse_steamgriddb_asset_url(assets_json).as_deref(),
            Some("https://cdn2.steamgriddb.com/grid/def.jpg")
        );
    }

    #[test]
    fn embeds_artwork_files_into_archive_directory() {
        let tmp = tempdir().unwrap();
        let cache = tmp.path().join("cache");
        let vol1 = tmp.path().join("Vol1");
        fs::create_dir_all(&cache).unwrap();
        fs::create_dir_all(&vol1).unwrap();

        let cover_src = cache.join("cover.jpg");
        let logo_src = cache.join("logo.png");
        fs::write(&cover_src, b"\xFF\xD8\xFF\xD9").unwrap();
        fs::write(&logo_src, b"PNGDATA").unwrap();

        let bundle = ArtworkBundle {
            game_title: "Test Game".to_owned(),
            source: "steam_cdn".to_owned(),
            cover_path: Some(cover_src),
            grid_path: None,
            hero_path: None,
            logo_path: Some(logo_src),
            notes: vec![],
        };

        let copied = embed_artwork_into_archive(&vol1, &bundle).unwrap();
        assert_eq!(copied.len(), 3);
        assert!(vol1.join(".coldshelf/artwork/cover.jpg").is_file());
        assert!(vol1.join(".coldshelf/artwork/logo.png").is_file());
        assert!(vol1.join(".coldshelf/artwork/artwork.json").is_file());
    }
}
