//! Unified 3-tier Universal Metadata & Artwork Engine (`coldshelf-core::metadata`).
//!
//! Tier 1: Local offline Store caches (`Steam/appcache/librarycache/` + GOG/Epic/Manual assets)
//! Tier 2: Keyless Steam Store Search & Public CDN (`shared.fastly.steamstatic.com` + `appdetails`)
//! Tier 3: Keyless GOG Public Catalog fallback (`catalog.gog.com/v1/catalog`)
//! Optional pluggable override: User-supplied SteamGridDB API key when present in OS keyring.

pub mod providers;

use crate::error::Result;
use crate::model::{GameRichMetadata, StoreKind};
use crate::stores::steam::SteamAdapter;
use chrono::Utc;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub use providers::{
    has_steamgriddb_api_key, normalize_title_for_search, parse_gog_catalog_json,
    parse_steam_appdetails_json, parse_steam_storesearch_appid, parse_steamgriddb_asset_url,
    parse_steamgriddb_search_first_id, resolve_local_store_cache_with_roots,
    save_steamgriddb_api_key, ArtworkBundle, GogCatalogMatch, MetadataResolveInput,
    SteamAppDetails,
};

use providers::{
    download_image_if_valid, fetch_steamgriddb_assets, load_steamgriddb_api_key, percent_encode,
    sanitize_cache_dir_name,
};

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

fn existing_valid_path(path: Option<&PathBuf>) -> Option<PathBuf> {
    path.filter(|p| p.is_file()).cloned()
}

fn build_http_client(timeout_secs: u64) -> Option<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(format!("ColdShelf/{}", crate::CORE_VERSION))
        .build()
        .ok()
}

fn resolve_via_unified_pipeline(
    input: &MetadataResolveInput,
    asset_dir: &Path,
    existing: Option<&GameRichMetadata>,
    notes: &mut Vec<String>,
) -> Result<GameRichMetadata> {
    fs::create_dir_all(asset_dir)?;
    let game_key = metadata_game_key(input.store, &input.store_app_id);

    let mut meta = GameRichMetadata {
        game_key,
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
        resolve_local_store_cache_with_roots(input, &steam_roots, asset_dir);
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
        || meta.logo_path.is_none()
        || meta.description.is_none()
        || meta.developer.is_none();

    if needs_network {
        if let Some(client) = build_http_client(12) {
            let clean_title = normalize_title_for_search(&input.title);
            let search_title = if clean_title.is_empty() {
                input.title.as_str()
            } else {
                clean_title.as_str()
            };

            // Tier 2: Keyless Steam Store Search & Public CDN (all stores)
            let direct_steam_id = if input.store == StoreKind::Steam
                && !input.store_app_id.is_empty()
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
                    meta.cover_path = cover_urls.iter().find_map(|url| {
                        download_image_if_valid(&client, url, asset_dir, "cover", "jpg")
                    });
                }
                if meta.hero_path.is_none() {
                    let hero_url = format!(
                        "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_hero.jpg"
                    );
                    meta.hero_path =
                        download_image_if_valid(&client, &hero_url, asset_dir, "hero", "jpg");
                }
                if meta.logo_path.is_none() {
                    let logo_url = format!(
                        "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/logo.png"
                    );
                    meta.logo_path =
                        download_image_if_valid(&client, &logo_url, asset_dir, "logo", "png");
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
                                meta.cover_path = download_image_if_valid(
                                    &client, url, asset_dir, "cover", "jpg",
                                );
                            }
                        }
                        if meta.hero_path.is_none() {
                            if let Some(url) = gog.cover_horizontal.as_deref() {
                                meta.hero_path = download_image_if_valid(
                                    &client, url, asset_dir, "hero", "jpg",
                                );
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

            // Pluggable optional SteamGridDB keyring provider (fills any missing visual slots)
            if meta.cover_path.is_none() || meta.hero_path.is_none() || meta.logo_path.is_none() {
                match load_steamgriddb_api_key()? {
                    Some(api_key) => {
                        if let Some(sgdb) = fetch_steamgriddb_assets(
                            &client,
                            &api_key,
                            &input.title,
                            asset_dir,
                            notes,
                        ) {
                            if meta.cover_path.is_none() {
                                meta.cover_path = sgdb.cover_path;
                            }
                            if meta.hero_path.is_none() {
                                meta.hero_path = sgdb.hero_path;
                            }
                            if meta.logo_path.is_none() {
                                meta.logo_path = sgdb.logo_path;
                            }
                            if meta.source == "local_heuristic" {
                                meta.source = "steamgriddb".to_owned();
                            }
                        }
                    }
                    None => {
                        notes.push("No SteamGridDB API key configured; keyless pipeline used.".to_owned());
                    }
                }
            }
        }
    }

    meta.updated_at = Utc::now();
    Ok(meta)
}

/// Resolves complete rich metadata & artwork using the unified 3-tier keyless chain.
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
    let mut notes = Vec::new();
    resolve_via_unified_pipeline(input, &asset_dir, existing, &mut notes)
}

/// Unified artwork facade delegating directly to the single metadata & artwork pipeline.
/// `cache_dir` is the base cache directory (containing `artwork_cache/`).
pub fn fetch_game_artwork(
    title: &str,
    store: StoreKind,
    app_id: &str,
    cache_dir: &Path,
) -> Result<ArtworkBundle> {
    let game_key = metadata_game_key(store, app_id);
    let asset_dir = cache_dir
        .join("artwork_cache")
        .join(sanitize_cache_dir_name(&game_key));
    let mut notes = Vec::new();
    let input = MetadataResolveInput {
        title: title.to_owned(),
        store,
        store_app_id: app_id.to_owned(),
        install_path: None,
    };
    let meta = resolve_via_unified_pipeline(&input, &asset_dir, None, &mut notes)?;

    Ok(ArtworkBundle {
        game_title: meta.title,
        source: meta.source,
        cover_path: meta.cover_path.clone(),
        grid_path: meta.cover_path,
        hero_path: meta.hero_path,
        logo_path: meta.logo_path,
        notes,
    })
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
