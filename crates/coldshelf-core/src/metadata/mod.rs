//! Identity-First Multi-Source Keyless Metadata & Artwork Engine (`coldshelf-core::metadata`).
//!
//! 1. Identity-First Store Locks:
//!    - Steam numeric AppID: NEVER falls back to fuzzy title search; exhausts local flat/hashed
//!      `librarycache`, exact Steam CDN asset chain (`library_600x900_2x` -> `header.jpg`), and `appdetails`.
//!    - Xbox `StoreId`: queries Microsoft DisplayCatalog `bigIds` before cross-store search.
//!    - Epic Games: reads `.item` `CatalogNamespace`/`CatalogItemId` and queries Epic GraphQL first.
//!    - GOG numeric ID: queries `api.gog.com/products/{id}` first.
//!    - Amazon Games: reads local `ProductDetails.sqlite` artwork/details first.
//! 2. Cross-Store Multi-Source Scored Pipeline:
//!    Queries Steam `storesearch`, Epic GraphQL, GOG Catalog, Microsoft DisplayCatalog,
//!    PCGamingWiki Cargo, Wikipedia, and optional SteamGridDB, strictly gated by
//!    `matcher::MIN_MATCH_CONFIDENCE` (`0.65`) to eliminate false-positive covers.

pub mod matcher;
pub mod providers;
pub mod providers_extended;

use crate::error::{ColdShelfError, Result};
use crate::model::{
    CoverAspect, GameRichMetadata, MediaAssetKind, MediaAssetOption, MetadataSearchCandidate,
    StoreKind, CURRENT_METADATA_SCHEMA_VERSION,
};
use crate::stores::epic::EpicAdapter;
use crate::stores::steam::SteamAdapter;
use chrono::Utc;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub use matcher::{score_candidate, MIN_MATCH_CONFIDENCE};
pub use providers::{
    classify_cover_aspect, has_steamgriddb_api_key, inspect_image_dimensions_bytes,
    inspect_image_dimensions_path, is_preferred_portrait, normalize_title_for_search,
    parse_gog_catalog_candidates, parse_gog_catalog_json, parse_steam_appdetails_json,
    parse_steam_storesearch_appid, parse_steam_storesearch_candidates, parse_steamgriddb_asset_url,
    parse_steamgriddb_search_best_id, parse_steamgriddb_search_first_id,
    resolve_local_store_cache_with_roots, save_steamgriddb_api_key, ArtworkBundle,
    GogCatalogMatch, MetadataResolveInput, SteamAppDetails,
};
pub use providers_extended::{
    parse_epic_graphql_json, parse_lutris_search_json, parse_microsoft_displaycatalog_json,
    parse_pcgamingwiki_cargo_json,
};

use providers::{
    collect_local_store_gallery_with_roots, download_image_if_valid, fetch_cover_candidate,
    fetch_steamgriddb_assets, load_steamgriddb_api_key, parse_steamgriddb_asset_urls,
    percent_encode, sanitize_cache_dir_name, DownloadedCoverCandidate,
};
use providers_extended::{
    fetch_gog_product_by_id, fetch_microsoft_store_by_id, resolve_amazon_local_metadata,
    search_epic_store_catalog, search_lutris, search_microsoft_store, search_pcgamingwiki,
    search_wikipedia_fallback,
};

/// Computes the canonical metadata key (`{store}:{store_app_id}`) matching `vault_planner::game_key`.
pub fn metadata_game_key(store: StoreKind, store_app_id: &str) -> String {
    format!("{}:{store_app_id}", store.as_str())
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

/// True vertical Steam CDN poster URLs tried in strict order for an exact Steam AppID.
pub fn steam_exact_id_portrait_cover_urls(appid: &str) -> Vec<String> {
    vec![
        format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_600x900_2x.jpg"
        ),
        format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_600x900.jpg"
        ),
        format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_capsule.jpg"
        ),
    ]
}

/// Wide Steam CDN banner URLs used ONLY as a `banner_fallback` (never mistaken for a portrait cover).
pub fn steam_exact_id_banner_fallback_urls(appid: &str) -> Vec<String> {
    vec![
        format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/capsule_616x353.jpg"
        ),
        format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/header.jpg"
        ),
    ]
}

/// Official Steam CDN asset URLs tried in strict order for an exact Steam AppID.
pub fn steam_exact_id_cover_urls(appid: &str) -> Vec<String> {
    let mut urls = steam_exact_id_portrait_cover_urls(appid);
    urls.extend(steam_exact_id_banner_fallback_urls(appid));
    urls
}

/// Probes exact-ID Steam CDN URLs followed by `appdetails` fallback URLs for the same AppID.
pub fn select_steam_exact_id_cover_url<F>(
    appid: &str,
    appdetails_fallback_urls: &[String],
    mut probe: F,
) -> Option<String>
where
    F: FnMut(&str) -> bool,
{
    for url in steam_exact_id_cover_urls(appid) {
        if probe(&url) {
            return Some(url);
        }
    }
    for url in appdetails_fallback_urls {
        if probe(url) {
            return Some(url.clone());
        }
    }
    None
}

fn update_cover_aspect_from_path(meta: &mut GameRichMetadata) {
    if let Some(ref p) = meta.cover_path {
        if let Some((w, h)) = inspect_image_dimensions_path(p) {
            meta.cover_width = Some(w);
            meta.cover_height = Some(h);
            meta.cover_aspect = Some(classify_cover_aspect(w, h));
        }
    }
}

fn try_set_cover_from_candidate(
    meta: &mut GameRichMetadata,
    cand: DownloadedCoverCandidate,
    asset_dir: &Path,
    banner_fallback: &mut Option<DownloadedCoverCandidate>,
    overwrite_portrait: bool,
) -> bool {
    let is_portrait = cand
        .dims
        .map(|(w, h)| is_preferred_portrait(w, h))
        .unwrap_or(cand.aspect == Some(CoverAspect::Portrait));

    if is_portrait {
        if overwrite_portrait || meta.cover_aspect != Some(CoverAspect::Portrait) {
            if let Some(p) = cand.write_to(asset_dir, "cover") {
                meta.cover_path = Some(p);
                meta.cover_aspect = Some(CoverAspect::Portrait);
                meta.cover_width = cand.dims.map(|(w, _)| w);
                meta.cover_height = cand.dims.map(|(_, h)| h);
                return true;
            }
        }
    } else if banner_fallback.is_none() {
        *banner_fallback = Some(cand);
    }
    false
}

fn try_download_cover_urls(
    client: &reqwest::blocking::Client,
    urls: &[String],
    meta: &mut GameRichMetadata,
    asset_dir: &Path,
    banner_fallback: &mut Option<DownloadedCoverCandidate>,
    overwrite_portrait: bool,
) -> bool {
    for url in urls {
        if let Some(cand) = fetch_cover_candidate(client, url, "jpg") {
            if try_set_cover_from_candidate(
                meta,
                cand,
                asset_dir,
                banner_fallback,
                overwrite_portrait,
            ) {
                return true;
            }
        }
    }
    false
}

fn commit_banner_fallback_if_needed(
    meta: &mut GameRichMetadata,
    banner_fallback: Option<DownloadedCoverCandidate>,
    asset_dir: &Path,
) {
    if meta.cover_path.is_none() {
        if let Some(fb) = banner_fallback {
            if let Some(p) = fb.write_to(asset_dir, "cover") {
                meta.cover_path = Some(p);
                meta.cover_aspect = fb.aspect.or(Some(CoverAspect::Landscape));
                meta.cover_width = fb.dims.map(|(w, _)| w);
                meta.cover_height = fb.dims.map(|(_, h)| h);
            }
        }
    }
}

fn merge_gallery_asset(gallery: &mut Vec<MediaAssetOption>, asset: MediaAssetOption) {
    if gallery.len() >= 48 {
        return;
    }
    let norm_url = asset
        .url
        .as_deref()
        .map(|s| s.trim().trim_end_matches('/').to_ascii_lowercase());
    let norm_path = asset
        .local_path
        .as_ref()
        .map(|p| p.to_string_lossy().replace('\\', "/").to_ascii_lowercase());

    if norm_url.is_none() && norm_path.is_none() {
        return;
    }

    let dup = gallery.iter().any(|existing| {
        if let (Some(u1), Some(u2)) = (
            norm_url.as_deref(),
            existing
                .url
                .as_deref()
                .map(|s| s.trim().trim_end_matches('/').to_ascii_lowercase())
                .as_deref(),
        ) {
            if u1 == u2 {
                return true;
            }
        }
        if let (Some(p1), Some(p2)) = (
            norm_path.as_deref(),
            existing
                .local_path
                .as_ref()
                .map(|p| p.to_string_lossy().replace('\\', "/").to_ascii_lowercase())
                .as_deref(),
        ) {
            if p1 == p2 {
                return true;
            }
        }
        false
    });

    if !dup {
        gallery.push(asset);
    }
}

fn push_steam_cdn_gallery(gallery: &mut Vec<MediaAssetOption>, appid: &str) {
    let entries = [
        (
            format!("steam-{appid}-poster2x"),
            MediaAssetKind::Cover,
            "Steam Poster 2x",
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_600x900_2x.jpg"),
            Some((600, 900)),
        ),
        (
            format!("steam-{appid}-poster"),
            MediaAssetKind::Cover,
            "Steam Poster",
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_600x900.jpg"),
            Some((600, 900)),
        ),
        (
            format!("steam-{appid}-hero2x"),
            MediaAssetKind::Hero,
            "Steam Hero 2x",
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_hero_2x.jpg"),
            None,
        ),
        (
            format!("steam-{appid}-hero"),
            MediaAssetKind::Hero,
            "Steam Hero",
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_hero.jpg"),
            None,
        ),
        (
            format!("steam-{appid}-header"),
            MediaAssetKind::Hero,
            "Steam Header Banner",
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/header.jpg"),
            Some((460, 215)),
        ),
        (
            format!("steam-{appid}-capsule"),
            MediaAssetKind::Hero,
            "Steam Capsule 616x353",
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/capsule_616x353.jpg"),
            Some((616, 353)),
        ),
        (
            format!("steam-{appid}-logo"),
            MediaAssetKind::Logo,
            "Steam Transparent Logo",
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/logo.png"),
            None,
        ),
    ];
    for (id, kind, label, url, dims) in entries {
        merge_gallery_asset(
            gallery,
            MediaAssetOption {
                id,
                kind,
                provider: "steam".to_owned(),
                label: label.to_owned(),
                url: Some(url),
                local_path: None,
                width: dims.map(|(w, _)| w),
                height: dims.map(|(_, h)| h),
            },
        );
    }
}

fn apply_candidate_fields(
    meta: &mut GameRichMetadata,
    cand: &MetadataSearchCandidate,
    client: Option<&reqwest::blocking::Client>,
    asset_dir: &Path,
    banner_fallback: &mut Option<DownloadedCoverCandidate>,
    overwrite_art: bool,
) {
    for asset in &cand.extra_assets {
        merge_gallery_asset(&mut meta.gallery_assets, asset.clone());
    }
    if let Some(ref c) = cand.cover_url {
        merge_gallery_asset(
            &mut meta.gallery_assets,
            MediaAssetOption {
                id: format!("{}-{}-cover", cand.provider, cand.provider_id),
                kind: MediaAssetKind::Cover,
                provider: cand.provider.clone(),
                label: format!("{} — Cover", cand.title),
                url: Some(c.clone()),
                local_path: None,
                width: None,
                height: None,
            },
        );
    }
    if let Some(ref h) = cand.hero_url {
        merge_gallery_asset(
            &mut meta.gallery_assets,
            MediaAssetOption {
                id: format!("{}-{}-hero", cand.provider, cand.provider_id),
                kind: MediaAssetKind::Hero,
                provider: cand.provider.clone(),
                label: format!("{} — Hero", cand.title),
                url: Some(h.clone()),
                local_path: None,
                width: None,
                height: None,
            },
        );
    }
    if let Some(ref l) = cand.logo_url {
        merge_gallery_asset(
            &mut meta.gallery_assets,
            MediaAssetOption {
                id: format!("{}-{}-logo", cand.provider, cand.provider_id),
                kind: MediaAssetKind::Logo,
                provider: cand.provider.clone(),
                label: format!("{} — Logo", cand.title),
                url: Some(l.clone()),
                local_path: None,
                width: None,
                height: None,
            },
        );
    }
    let need_portrait = overwrite_art || meta.cover_aspect != Some(CoverAspect::Portrait);
    if need_portrait {
        if let (Some(cl), Some(url)) = (client, cand.cover_url.as_deref()) {
            if let Some(dl) = fetch_cover_candidate(cl, url, "jpg") {
                try_set_cover_from_candidate(meta, dl, asset_dir, banner_fallback, overwrite_art);
            }
        }
    }
    if overwrite_art || meta.hero_path.is_none() {
        if let (Some(cl), Some(url)) = (client, cand.hero_url.as_deref()) {
            meta.hero_path = download_image_if_valid(cl, url, asset_dir, "hero", "jpg");
        }
    }
    if overwrite_art || meta.logo_path.is_none() {
        if let (Some(cl), Some(url)) = (client, cand.logo_url.as_deref()) {
            meta.logo_path = download_image_if_valid(cl, url, asset_dir, "logo", "png");
        }
    }
    if meta.description.is_none() {
        meta.description = cand.description.clone();
    }
    if meta.developer.is_none() {
        meta.developer = cand.developer.clone();
    }
    if meta.publisher.is_none() {
        meta.publisher = cand.publisher.clone();
    }
    if meta.release_year.is_none() {
        meta.release_year = cand.release_year.clone();
    }
    if meta.genres.is_empty() && !cand.genres.is_empty() {
        meta.genres = cand.genres.clone();
    }
    if meta.canonical_id.is_none() {
        if cand.provider == "steam" {
            meta.canonical_id = Some(format!("steam:{}", cand.provider_id));
        } else if cand.provider == "pcgamingwiki"
            && (cand.provider_id.starts_with("steam:") || cand.provider_id.starts_with("gog:"))
        {
            meta.canonical_id = Some(cand.provider_id.clone());
        }
    }
}

fn enrich_steam_appid_exact(
    client: &reqwest::blocking::Client,
    appid: &str,
    meta: &mut GameRichMetadata,
    asset_dir: &Path,
    banner_fallback: &mut Option<DownloadedCoverCandidate>,
) -> Option<String> {
    let mut resolved_title = None;
    if meta.canonical_id.is_none() {
        meta.canonical_id = Some(format!("steam:{appid}"));
    }
    push_steam_cdn_gallery(&mut meta.gallery_assets, appid);
    if meta.cover_aspect != Some(CoverAspect::Portrait) {
        let portrait_urls = steam_exact_id_portrait_cover_urls(appid);
        try_download_cover_urls(client, &portrait_urls, meta, asset_dir, banner_fallback, false);
    }
    if meta.hero_path.is_none() {
        let hero_url = format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_hero.jpg"
        );
        meta.hero_path = download_image_if_valid(client, &hero_url, asset_dir, "hero", "jpg");
    }
    if meta.logo_path.is_none() {
        let logo_url = format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/logo.png"
        );
        meta.logo_path = download_image_if_valid(client, &logo_url, asset_dir, "logo", "png");
    }

    if meta.description.is_none()
        || meta.developer.is_none()
        || meta.publisher.is_none()
        || meta.release_year.is_none()
        || meta.genres.is_empty()
        || meta.cover_aspect != Some(CoverAspect::Portrait)
        || meta.hero_path.is_none()
    {
        let details_url =
            format!("https://store.steampowered.com/api/appdetails?appids={appid}&l=english");
        if let Some(details_json) = client
            .get(&details_url)
            .send()
            .ok()
            .and_then(|r| r.text().ok())
        {
            if let Some(details) = parse_steam_appdetails_json(&details_json, appid) {
                resolved_title = details.title;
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
                if meta.cover_aspect != Some(CoverAspect::Portrait) {
                    let fallback_urls: Vec<String> = [details.header_image.clone(), details.capsule_image]
                        .into_iter()
                        .flatten()
                        .chain(steam_exact_id_banner_fallback_urls(appid))
                        .collect();
                    try_download_cover_urls(
                        client,
                        &fallback_urls,
                        meta,
                        asset_dir,
                        banner_fallback,
                        false,
                    );
                }
                if meta.hero_path.is_none() {
                    if let Some(bg) = details
                        .background_raw
                        .as_deref()
                        .or(details.header_image.as_deref())
                    {
                        meta.hero_path =
                            download_image_if_valid(client, bg, asset_dir, "hero", "jpg");
                    }
                }
                if let Some(ref bg_raw) = details.background_raw {
                    merge_gallery_asset(
                        &mut meta.gallery_assets,
                        MediaAssetOption {
                            id: format!("steam-{appid}-bgraw"),
                            kind: MediaAssetKind::Background,
                            provider: "steam".to_owned(),
                            label: "Steam Key Art Background".to_owned(),
                            url: Some(bg_raw.clone()),
                            local_path: None,
                            width: None,
                            height: None,
                        },
                    );
                }
                if let Some(ref bg) = details.background {
                    merge_gallery_asset(
                        &mut meta.gallery_assets,
                        MediaAssetOption {
                            id: format!("steam-{appid}-bg"),
                            kind: MediaAssetKind::Background,
                            provider: "steam".to_owned(),
                            label: "Steam Store Backdrop".to_owned(),
                            url: Some(bg.clone()),
                            local_path: None,
                            width: None,
                            height: None,
                        },
                    );
                }
                for (idx, ss_url) in details.screenshots.iter().enumerate() {
                    merge_gallery_asset(
                        &mut meta.gallery_assets,
                        MediaAssetOption {
                            id: format!("steam-{appid}-ss-{idx}"),
                            kind: MediaAssetKind::Screenshot,
                            provider: "steam".to_owned(),
                            label: format!("Steam Screenshot {}", idx + 1),
                            url: Some(ss_url.clone()),
                            local_path: None,
                            width: None,
                            height: None,
                        },
                    );
                }
                for (idx, thumb) in details.movie_thumbnails.iter().enumerate() {
                    merge_gallery_asset(
                        &mut meta.gallery_assets,
                        MediaAssetOption {
                            id: format!("steam-{appid}-mv-{idx}"),
                            kind: MediaAssetKind::Screenshot,
                            provider: "steam".to_owned(),
                            label: format!("Steam Trailer Still {}", idx + 1),
                            url: Some(thumb.clone()),
                            local_path: None,
                            width: None,
                            height: None,
                        },
                    );
                }
            }
        }
    }
    resolved_title
}

fn resolve_via_unified_pipeline(
    input: &MetadataResolveInput,
    asset_dir: &Path,
    existing: Option<&GameRichMetadata>,
    notes: &mut Vec<String>,
) -> Result<GameRichMetadata> {
    if let Some(prev) = existing {
        if prev.user_locked {
            return Ok(prev.clone());
        }
    }

    fs::create_dir_all(asset_dir)?;
    let game_key = metadata_game_key(input.store, &input.store_app_id);

    // Ignore stale pre-v2 cached metadata so mis-matched records cleanly re-resolve.
    let valid_existing = existing.filter(|e| e.schema_version >= CURRENT_METADATA_SCHEMA_VERSION);

    let mut meta = GameRichMetadata {
        game_key,
        title: input.title.clone(),
        description: valid_existing.and_then(|e| e.description.clone()),
        developer: valid_existing.and_then(|e| e.developer.clone()),
        publisher: valid_existing.and_then(|e| e.publisher.clone()),
        franchise: valid_existing.and_then(|e| e.franchise.clone()),
        canonical_id: valid_existing.and_then(|e| e.canonical_id.clone()),
        release_year: valid_existing.and_then(|e| e.release_year.clone()),
        genres: valid_existing.map(|e| e.genres.clone()).unwrap_or_default(),
        cover_path: existing_valid_path(valid_existing.and_then(|e| e.cover_path.as_ref())),
        cover_aspect: valid_existing.and_then(|e| e.cover_aspect),
        cover_width: valid_existing.and_then(|e| e.cover_width),
        cover_height: valid_existing.and_then(|e| e.cover_height),
        hero_path: existing_valid_path(valid_existing.and_then(|e| e.hero_path.as_ref())),
        logo_path: existing_valid_path(valid_existing.and_then(|e| e.logo_path.as_ref())),
        icon_path: existing_valid_path(valid_existing.and_then(|e| e.icon_path.as_ref())),
        gallery_assets: valid_existing
            .map(|e| e.gallery_assets.clone())
            .unwrap_or_default(),
        source: valid_existing
            .map(|e| e.source.clone())
            .unwrap_or_else(|| "local_heuristic".to_owned()),
        match_confidence: valid_existing.and_then(|e| e.match_confidence),
        user_locked: false,
        schema_version: CURRENT_METADATA_SCHEMA_VERSION,
        updated_at: Utc::now(),
    };
    update_cover_aspect_from_path(&mut meta);
    let mut banner_fallback: Option<DownloadedCoverCandidate> = None;

    // Tier 1: Local offline Store caches (flat + hashed Steam librarycache + local install assets)
    let steam_roots = SteamAdapter::candidate_steam_roots();
    let (local_cover, local_hero, local_logo, local_icon) =
        resolve_local_store_cache_with_roots(input, &steam_roots, asset_dir);
    if meta.cover_path.is_none() {
        meta.cover_path = local_cover;
        update_cover_aspect_from_path(&mut meta);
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
        meta.match_confidence = Some(1.0);
    }
    for local_opt in collect_local_store_gallery_with_roots(input, &steam_roots) {
        merge_gallery_asset(&mut meta.gallery_assets, local_opt);
    }

    // Amazon local ProductDetails.sqlite metadata check
    let mut effective_title = input.title.clone();
    if input.store == StoreKind::Amazon {
        if let Some(amz) = resolve_amazon_local_metadata(&input.store_app_id, &[]) {
            if let Some(t) = amz.title {
                effective_title = t;
            }
            if meta.description.is_none() {
                meta.description = amz.description;
            }
            if meta.developer.is_none() {
                meta.developer = amz.developer;
            }
            if meta.publisher.is_none() {
                meta.publisher = amz.publisher;
            }
            if let Some(client) = build_http_client(15) {
                if meta.cover_aspect != Some(CoverAspect::Portrait) {
                    if let Some(url) = amz.cover_url.as_deref() {
                        if let Some(dl) = fetch_cover_candidate(&client, url, "jpg") {
                            try_set_cover_from_candidate(
                                &mut meta,
                                dl,
                                asset_dir,
                                &mut banner_fallback,
                                false,
                            );
                        }
                    }
                }
                if meta.hero_path.is_none() {
                    if let Some(url) = amz.hero_url.as_deref() {
                        meta.hero_path =
                            download_image_if_valid(&client, url, asset_dir, "hero", "jpg");
                    }
                }
                if meta.icon_path.is_none() {
                    if let Some(url) = amz.icon_url.as_deref() {
                        meta.icon_path =
                            download_image_if_valid(&client, url, asset_dir, "icon", "png");
                    }
                }
            }
            if meta.cover_path.is_some() {
                meta.source = "amazon_local_catalog".to_owned();
                meta.match_confidence = Some(1.0);
            }
        }
    }

    let needs_network = !is_metadata_complete(&meta);

    if needs_network {
        if let Some(client) = build_http_client(15) {
            // Identity-First Branch 1: Steam Exact-ID Lock (keeps verified Steam title/ID, then fills missing logo/art gaps cross-library)
            let is_steam_exact = input.store == StoreKind::Steam
                && !input.store_app_id.trim().is_empty()
                && input.store_app_id.trim().chars().all(|c| c.is_ascii_digit());

            if is_steam_exact {
                let steam_id = input.store_app_id.trim();
                meta.canonical_id = Some(format!("steam:{steam_id}"));
                if let Some(steam_title) = enrich_steam_appid_exact(
                    &client,
                    steam_id,
                    &mut meta,
                    asset_dir,
                    &mut banner_fallback,
                ) {
                    effective_title = steam_title;
                }
                if !is_metadata_complete(&meta) {
                    let _ = enrich_missing_fields_cross_library(
                        &client,
                        &effective_title,
                        0.88,
                        false,
                        &mut meta,
                        asset_dir,
                        &mut banner_fallback,
                        notes,
                    );
                }
                commit_banner_fallback_if_needed(&mut meta, banner_fallback, asset_dir);
                if meta.cover_path.is_some()
                    || meta.hero_path.is_some()
                    || meta.description.is_some()
                {
                    meta.source = "steam_exact_id".to_owned();
                }
                meta.match_confidence = Some(1.0);
                meta.updated_at = Utc::now();
                return Ok(meta);
            }

            let mut native_matched = false;

            // Identity-First Branch 2: Xbox StoreId DisplayCatalog lookup
            if input.store == StoreKind::Xbox {
                if let Some(ms) = fetch_microsoft_store_by_id(&client, &input.store_app_id) {
                    effective_title = ms.title.clone();
                    apply_candidate_fields(
                        &mut meta,
                        &ms,
                        Some(&client),
                        asset_dir,
                        &mut banner_fallback,
                        false,
                    );
                    meta.source = "microsoft_displaycatalog".to_owned();
                    meta.match_confidence = Some(1.0);
                    native_matched = true;
                }
            }

            // Identity-First Branch 3: Epic Native CatalogNamespace + GraphQL lookup
            if input.store == StoreKind::Epic {
                let ns_hint = EpicAdapter::read_item_catalog_ids(
                    &input.store_app_id,
                    input.install_path.as_deref(),
                )
                .and_then(|(ns, _)| ns);
                let mut epic_cands =
                    search_epic_store_catalog(&client, &effective_title, ns_hint.as_deref());
                epic_cands.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
                if let Some(best) = epic_cands
                    .into_iter()
                    .find(|c| c.confidence >= MIN_MATCH_CONFIDENCE)
                {
                    effective_title = best.title.clone();
                    apply_candidate_fields(
                        &mut meta,
                        &best,
                        Some(&client),
                        asset_dir,
                        &mut banner_fallback,
                        false,
                    );
                    meta.source = "epic_graphql".to_owned();
                    meta.match_confidence = Some(best.confidence);
                    native_matched = true;
                }
            }

            // Identity-First Branch 4: GOG Exact-ID Product lookup
            if input.store == StoreKind::Gog {
                let trimmed_id = input.store_app_id.trim();
                if !trimmed_id.is_empty() && trimmed_id.chars().all(|c| c.is_ascii_digit()) {
                    meta.canonical_id = Some(format!("gog:{trimmed_id}"));
                }
                if let Some(gog_exact) = fetch_gog_product_by_id(&client, &input.store_app_id) {
                    effective_title = gog_exact.title.clone();
                    apply_candidate_fields(
                        &mut meta,
                        &gog_exact,
                        Some(&client),
                        asset_dir,
                        &mut banner_fallback,
                        false,
                    );
                    meta.source = "gog_exact_id".to_owned();
                    meta.match_confidence = Some(1.0);
                    native_matched = true;
                }
            }

            // Cross-Library Completeness Gap-Filling Pipeline (fills missing transparent logo, genres, hero, portrait cover, dates)
            if !is_metadata_complete(&meta) {
                let min_conf = if native_matched || input.store == StoreKind::Amazon {
                    0.80
                } else {
                    MIN_MATCH_CONFIDENCE
                };
                if let Some((best_prov, best_conf)) = enrich_missing_fields_cross_library(
                    &client,
                    &effective_title,
                    min_conf,
                    true,
                    &mut meta,
                    asset_dir,
                    &mut banner_fallback,
                    notes,
                ) {
                    if meta.source == "local_heuristic" || meta.source == "no_confident_match" {
                        meta.source = best_prov;
                    }
                    meta.match_confidence = Some(
                        meta.match_confidence
                            .map(|c| c.max(best_conf))
                            .unwrap_or(best_conf),
                    );
                } else if meta.cover_path.is_none() && banner_fallback.is_none() {
                    meta.source = "no_confident_match".to_owned();
                    meta.match_confidence = Some(0.0);
                }
            }

            // Optional SteamGridDB override ONLY if user configured a key (also gated by MIN_MATCH_CONFIDENCE)
            if meta.cover_aspect != Some(CoverAspect::Portrait)
                || meta.hero_path.is_none()
                || meta.logo_path.is_none()
            {
                if let Ok(Some(api_key)) = load_steamgriddb_api_key() {
                    if let Some(sgdb) = fetch_steamgriddb_assets(
                        &client,
                        &api_key,
                        &effective_title,
                        asset_dir,
                        notes,
                    ) {
                        if meta.cover_aspect != Some(CoverAspect::Portrait) {
                            if let Some(sg_cover) = sgdb.cover_path {
                                meta.cover_path = Some(sg_cover);
                                update_cover_aspect_from_path(&mut meta);
                            }
                        }
                        if meta.hero_path.is_none() {
                            meta.hero_path = sgdb.hero_path;
                        }
                        if meta.logo_path.is_none() {
                            meta.logo_path = sgdb.logo_path;
                        }
                        if meta.source == "local_heuristic" || meta.source == "no_confident_match" {
                            meta.source = "steamgriddb".to_owned();
                        }
                    }
                }
            }
        }
    }

    commit_banner_fallback_if_needed(&mut meta, banner_fallback, asset_dir);
    meta.updated_at = Utc::now();
    Ok(meta)
}

fn collect_provider_candidates(
    client: &reqwest::blocking::Client,
    search_title: &str,
    include_steam: bool,
    skip_ms_when_exact_found: bool,
) -> Vec<MetadataSearchCandidate> {
    let mut all = Vec::new();

    if include_steam {
        let steam_url = format!(
            "https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US",
            percent_encode(search_title)
        );
        if let Some(body) = client.get(&steam_url).send().ok().and_then(|r| r.text().ok()) {
            all.extend(parse_steam_storesearch_candidates(&body, search_title));
        }
    }

    all.extend(search_epic_store_catalog(client, search_title, None));

    let gog_url = format!(
        "https://catalog.gog.com/v1/catalog?query=like:{}",
        percent_encode(search_title)
    );
    if let Some(body) = client.get(&gog_url).send().ok().and_then(|r| r.text().ok()) {
        all.extend(parse_gog_catalog_candidates(&body, search_title));
    }

    all.extend(search_lutris(client, search_title));
    all.extend(search_pcgamingwiki(client, search_title));

    let has_exact_already = skip_ms_when_exact_found
        && all
            .iter()
            .any(|c| c.confidence >= 0.92 && (c.cover_url.is_some() || c.logo_url.is_some()));
    if !has_exact_already {
        all.extend(search_microsoft_store(client, search_title));
    }

    all
}

/// Returns `true` only when all 8 core artwork and metadata pillars are populated.
pub fn is_metadata_complete(meta: &GameRichMetadata) -> bool {
    meta.cover_aspect == Some(CoverAspect::Portrait)
        && meta.hero_path.is_some()
        && meta.logo_path.is_some()
        && meta.description.is_some()
        && meta.developer.is_some()
        && meta.publisher.is_some()
        && meta.release_year.is_some()
        && !meta.genres.is_empty()
}

/// Counts how many of the 8 core metadata & artwork pillars remain missing.
pub fn metadata_missing_fields_count(meta: &GameRichMetadata) -> usize {
    usize::from(meta.cover_aspect != Some(CoverAspect::Portrait))
        + usize::from(meta.hero_path.is_none())
        + usize::from(meta.logo_path.is_none())
        + usize::from(meta.description.is_none())
        + usize::from(meta.developer.is_none())
        + usize::from(meta.publisher.is_none())
        + usize::from(meta.release_year.is_none())
        + usize::from(meta.genres.is_empty())
}

fn candidate_gap_fill_score(meta: &GameRichMetadata, cand: &MetadataSearchCandidate) -> i32 {
    let mut pts = 0i32;
    if meta.logo_path.is_none() && cand.logo_url.is_some() {
        pts += 5;
    }
    if meta.cover_aspect != Some(CoverAspect::Portrait) && cand.cover_url.is_some() {
        pts += 4;
    }
    if meta.hero_path.is_none() && cand.hero_url.is_some() {
        pts += 3;
    }
    if meta.description.is_none() && cand.description.is_some() {
        pts += 2;
    }
    if meta.developer.is_none() && cand.developer.is_some() {
        pts += 1;
    }
    if meta.publisher.is_none() && cand.publisher.is_some() {
        pts += 1;
    }
    if meta.release_year.is_none() && cand.release_year.is_some() {
        pts += 1;
    }
    if meta.genres.is_empty() && !cand.genres.is_empty() {
        pts += 1;
    }
    if matches!(
        cand.provider.as_str(),
        "steam" | "pcgamingwiki" | "epic_graphql"
    ) {
        pts += 1;
    }
    pts
}

/// Ranks metadata candidates by confidence (3% tolerance) while prioritizing providers
/// that supply fields currently missing from `meta` (especially transparent logos).
pub fn rank_candidates_for_gaps(
    meta: &GameRichMetadata,
    cands: &mut [MetadataSearchCandidate],
) {
    cands.sort_by(|a, b| {
        let conf_diff = (a.confidence - b.confidence).abs();
        if conf_diff <= 0.03 {
            let gap_a = candidate_gap_fill_score(meta, a);
            let gap_b = candidate_gap_fill_score(meta, b);
            if gap_a != gap_b {
                return gap_b.cmp(&gap_a);
            }
        }
        b.confidence
            .total_cmp(&a.confidence)
            .then_with(|| candidate_gap_fill_score(meta, b).cmp(&candidate_gap_fill_score(meta, a)))
            .then_with(|| b.cover_url.is_some().cmp(&a.cover_url.is_some()))
    });
}

#[allow(clippy::too_many_arguments)]
fn enrich_missing_fields_cross_library(
    client: &reqwest::blocking::Client,
    raw_title: &str,
    min_confidence: f64,
    include_steam: bool,
    meta: &mut GameRichMetadata,
    asset_dir: &Path,
    banner_fallback: &mut Option<DownloadedCoverCandidate>,
    notes: &mut Vec<String>,
) -> Option<(String, f64)> {
    if is_metadata_complete(meta) {
        return None;
    }
    let clean = normalize_title_for_search(raw_title);
    let search_title = if clean.is_empty() {
        raw_title.trim()
    } else {
        clean.as_str()
    };
    if search_title.is_empty() {
        return None;
    }

    let mut best_source: Option<(String, f64)> = None;

    // Fast Stage 1: Single Steam storesearch call fills transparent logo.png, hero, 600x900, genres & canonical_id
    if include_steam {
        let steam_url = format!(
            "https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US",
            percent_encode(search_title)
        );
        if let Some(body) = client.get(&steam_url).send().ok().and_then(|r| r.text().ok()) {
            let mut steam_cands = parse_steam_storesearch_candidates(&body, search_title);
            steam_cands.retain(|c| c.confidence >= min_confidence);
            rank_candidates_for_gaps(meta, &mut steam_cands);
            if let Some(top_steam) = steam_cands.first() {
                best_source = Some(("steam".to_owned(), top_steam.confidence));
                if meta.canonical_id.is_none() {
                    meta.canonical_id = Some(format!("steam:{}", top_steam.provider_id));
                }
                enrich_steam_appid_exact(
                    client,
                    &top_steam.provider_id,
                    meta,
                    asset_dir,
                    banner_fallback,
                );
            }
        }
    }

    // Stage 2: Query remaining keyless libraries for any fields still missing
    if !is_metadata_complete(meta) {
        let mut candidates = collect_provider_candidates(client, search_title, false, true);

        candidates.retain(|c| c.confidence >= min_confidence);
        rank_candidates_for_gaps(meta, &mut candidates);

        if let Some(first) = candidates.first() {
            if best_source
                .as_ref()
                .is_none_or(|(_, conf)| first.confidence > *conf)
            {
                best_source = Some((first.provider.clone(), first.confidence));
            }
        }

        for cand in candidates.iter().take(6) {
            if cand.provider == "pcgamingwiki" {
                if meta.canonical_id.is_none()
                    && (cand.provider_id.starts_with("steam:")
                        || cand.provider_id.starts_with("gog:"))
                {
                    meta.canonical_id = Some(cand.provider_id.clone());
                }
                if let Some(steam_id) = cand.provider_id.strip_prefix("steam:") {
                    enrich_steam_appid_exact(client, steam_id, meta, asset_dir, banner_fallback);
                } else if let Some(gog_id) = cand.provider_id.strip_prefix("gog:") {
                    if let Some(gog_cand) = fetch_gog_product_by_id(client, gog_id) {
                        apply_candidate_fields(
                            meta,
                            &gog_cand,
                            Some(client),
                            asset_dir,
                            banner_fallback,
                            false,
                        );
                    }
                }
                apply_candidate_fields(
                    meta,
                    cand,
                    Some(client),
                    asset_dir,
                    banner_fallback,
                    false,
                );
            } else {
                apply_candidate_fields(
                    meta,
                    cand,
                    Some(client),
                    asset_dir,
                    banner_fallback,
                    false,
                );
            }
            if is_metadata_complete(meta) {
                break;
            }
        }
    }

    // Stage 3: Wikipedia fallback strictly for missing description text
    if meta.description.is_none() {
        if let Some(wiki) = search_wikipedia_fallback(client, search_title) {
            if best_source.is_none() {
                best_source = Some(("wikipedia".to_owned(), wiki.confidence));
            }
            apply_candidate_fields(meta, &wiki, None, asset_dir, banner_fallback, false);
        }
    }

    if best_source.is_none() && meta.cover_path.is_none() && banner_fallback.is_none() {
        notes.push(format!(
            "No candidate met confidence threshold ({min_confidence}) for '{search_title}'."
        ));
    }
    best_source
}

/// Filters, deduplicates, and ranks interactive Fix Match candidates.
/// Hides low-confidence noise (< 25%) whenever at least one candidate scores >= 25%.
pub fn filter_search_candidates(mut cands: Vec<MetadataSearchCandidate>) -> Vec<MetadataSearchCandidate> {
    cands.sort_by(|a, b| {
        b.confidence
            .total_cmp(&a.confidence)
            .then_with(|| b.cover_url.is_some().cmp(&a.cover_url.is_some()))
    });

    let mut seen = HashSet::new();
    cands.retain(|c| seen.insert((c.provider.clone(), c.provider_id.clone())));

    if cands.iter().any(|c| c.confidence >= 0.25) {
        cands.retain(|c| c.confidence >= 0.25);
        cands.truncate(15);
    } else {
        cands.truncate(5);
    }
    cands
}

/// Interactive Playnite-style search across all keyless metadata providers for Fix Match UI.
pub fn search_metadata_candidates(
    query: &str,
    _store_hint: Option<StoreKind>,
) -> Result<Vec<MetadataSearchCandidate>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let Some(client) = build_http_client(15) else {
        return Ok(Vec::new());
    };
    let clean = normalize_title_for_search(trimmed);
    let search_q = if clean.is_empty() {
        trimmed
    } else {
        clean.as_str()
    };

    let cands = collect_provider_candidates(&client, search_q, true, false);

    Ok(filter_search_candidates(cands))
}

/// Applies and locks a user-chosen `MetadataSearchCandidate` for `game_key` (`user_locked = true`).
pub fn apply_metadata_candidate(
    game_key: &str,
    candidate: &MetadataSearchCandidate,
    cache_root: &Path,
) -> Result<GameRichMetadata> {
    let asset_dir = cache_root
        .join("artwork_cache")
        .join(sanitize_cache_dir_name(game_key));
    fs::create_dir_all(&asset_dir)?;

    let mut meta = GameRichMetadata {
        game_key: game_key.to_owned(),
        title: candidate.title.clone(),
        description: candidate.description.clone(),
        developer: candidate.developer.clone(),
        publisher: candidate.publisher.clone(),
        franchise: None,
        canonical_id: Some(format!("{}:{}", candidate.provider, candidate.provider_id)),
        release_year: candidate.release_year.clone(),
        genres: candidate.genres.clone(),
        cover_path: None,
        cover_aspect: None,
        cover_width: None,
        cover_height: None,
        hero_path: None,
        logo_path: None,
        icon_path: None,
        gallery_assets: Vec::new(),
        source: format!("user_locked:{}", candidate.provider),
        match_confidence: Some(candidate.confidence),
        user_locked: true,
        schema_version: CURRENT_METADATA_SCHEMA_VERSION,
        updated_at: Utc::now(),
    };

    let mut banner_fallback: Option<DownloadedCoverCandidate> = None;
    if let Some(client) = build_http_client(15) {
        if candidate.provider == "steam" {
            enrich_steam_appid_exact(
                &client,
                &candidate.provider_id,
                &mut meta,
                &asset_dir,
                &mut banner_fallback,
            );
        } else if candidate.provider == "pcgamingwiki" {
            if let Some(steam_id) = candidate.provider_id.strip_prefix("steam:") {
                enrich_steam_appid_exact(
                    &client,
                    steam_id,
                    &mut meta,
                    &asset_dir,
                    &mut banner_fallback,
                );
            } else {
                apply_candidate_fields(
                    &mut meta,
                    candidate,
                    Some(&client),
                    &asset_dir,
                    &mut banner_fallback,
                    true,
                );
            }
        } else {
            apply_candidate_fields(
                &mut meta,
                candidate,
                Some(&client),
                &asset_dir,
                &mut banner_fallback,
                true,
            );
        }
        if !is_metadata_complete(&meta) {
            let mut notes = Vec::new();
            let _ = enrich_missing_fields_cross_library(
                &client,
                &meta.title.clone(),
                0.85,
                candidate.provider != "steam",
                &mut meta,
                &asset_dir,
                &mut banner_fallback,
                &mut notes,
            );
        }
        commit_banner_fallback_if_needed(&mut meta, banner_fallback, &asset_dir);
    }

    Ok(meta)
}

/// Resolves complete rich metadata & artwork using the identity-first multi-source pipeline.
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

/// Deeply harvests alternative covers, heroes, logos, screenshots, backgrounds, and icons
/// across local caches, exact store APIs, cross-store providers, and optional SteamGridDB.
pub fn harvest_game_media_gallery(
    input: &MetadataResolveInput,
    cache_root: &Path,
    existing: Option<&GameRichMetadata>,
) -> Result<Vec<MediaAssetOption>> {
    let game_key = metadata_game_key(input.store, &input.store_app_id);
    let asset_dir = cache_root
        .join("artwork_cache")
        .join(sanitize_cache_dir_name(&game_key));
    fs::create_dir_all(&asset_dir)?;

    let mut gallery: Vec<MediaAssetOption> = Vec::new();
    if let Some(ex) = existing {
        for (idx, p_opt, kind, label) in [
            ("cached-cover", ex.cover_path.as_ref(), MediaAssetKind::Cover, "Cached Cover"),
            ("cached-hero", ex.hero_path.as_ref(), MediaAssetKind::Hero, "Cached Hero"),
            ("cached-logo", ex.logo_path.as_ref(), MediaAssetKind::Logo, "Cached Logo"),
            ("cached-icon", ex.icon_path.as_ref(), MediaAssetKind::Icon, "Cached Icon"),
        ] {
            if let Some(p) = p_opt.filter(|p| p.is_file()) {
                let dims = inspect_image_dimensions_path(p);
                merge_gallery_asset(
                    &mut gallery,
                    MediaAssetOption {
                        id: idx.to_owned(),
                        kind,
                        provider: ex.source.clone(),
                        label: label.to_owned(),
                        url: None,
                        local_path: Some(p.clone()),
                        width: dims.map(|(w, _)| w),
                        height: dims.map(|(_, h)| h),
                    },
                );
            }
        }
        for item in &ex.gallery_assets {
            merge_gallery_asset(&mut gallery, item.clone());
        }
    }

    let steam_roots = SteamAdapter::candidate_steam_roots();
    for item in collect_local_store_gallery_with_roots(input, &steam_roots) {
        merge_gallery_asset(&mut gallery, item);
    }

    if input.store == StoreKind::Amazon {
        if let Some(amz) = resolve_amazon_local_metadata(&input.store_app_id, &[]) {
            for item in amz.extra_assets {
                merge_gallery_asset(&mut gallery, item);
            }
        }
    }

    if let Some(client) = build_http_client(15) {
        let mut search_title = input.title.clone();

        if input.store == StoreKind::Steam
            && !input.store_app_id.trim().is_empty()
            && input.store_app_id.trim().chars().all(|c| c.is_ascii_digit())
        {
            let appid = input.store_app_id.trim();
            push_steam_cdn_gallery(&mut gallery, appid);
            let details_url =
                format!("https://store.steampowered.com/api/appdetails?appids={appid}&l=english");
            if let Some(body) = client.get(&details_url).send().ok().and_then(|r| r.text().ok()) {
                if let Some(details) = parse_steam_appdetails_json(&body, appid) {
                    if let Some(t) = details.title {
                        search_title = t;
                    }
                    if let Some(bg_raw) = details.background_raw {
                        merge_gallery_asset(
                            &mut gallery,
                            MediaAssetOption {
                                id: format!("steam-{appid}-bgraw"),
                                kind: MediaAssetKind::Background,
                                provider: "steam".to_owned(),
                                label: "Steam Key Art Background".to_owned(),
                                url: Some(bg_raw),
                                local_path: None,
                                width: None,
                                height: None,
                            },
                        );
                    }
                    if let Some(bg) = details.background {
                        merge_gallery_asset(
                            &mut gallery,
                            MediaAssetOption {
                                id: format!("steam-{appid}-bg"),
                                kind: MediaAssetKind::Background,
                                provider: "steam".to_owned(),
                                label: "Steam Store Backdrop".to_owned(),
                                url: Some(bg),
                                local_path: None,
                                width: None,
                                height: None,
                            },
                        );
                    }
                    for (idx, ss_url) in details.screenshots.into_iter().enumerate() {
                        merge_gallery_asset(
                            &mut gallery,
                            MediaAssetOption {
                                id: format!("steam-{appid}-ss-{idx}"),
                                kind: MediaAssetKind::Screenshot,
                                provider: "steam".to_owned(),
                                label: format!("Steam Screenshot {}", idx + 1),
                                url: Some(ss_url),
                                local_path: None,
                                width: None,
                                height: None,
                            },
                        );
                    }
                    for (idx, thumb) in details.movie_thumbnails.into_iter().enumerate() {
                        merge_gallery_asset(
                            &mut gallery,
                            MediaAssetOption {
                                id: format!("steam-{appid}-mv-{idx}"),
                                kind: MediaAssetKind::Screenshot,
                                provider: "steam".to_owned(),
                                label: format!("Steam Trailer Still {}", idx + 1),
                                url: Some(thumb),
                                local_path: None,
                                width: None,
                                height: None,
                            },
                        );
                    }
                }
            }
        } else if input.store == StoreKind::Gog {
            if let Some(gog_exact) = fetch_gog_product_by_id(&client, &input.store_app_id) {
                search_title = gog_exact.title;
                for item in gog_exact.extra_assets {
                    merge_gallery_asset(&mut gallery, item);
                }
            }
        } else if input.store == StoreKind::Xbox {
            if let Some(ms) = fetch_microsoft_store_by_id(&client, &input.store_app_id) {
                search_title = ms.title;
                for item in ms.extra_assets {
                    merge_gallery_asset(&mut gallery, item);
                }
            }
        }

        let clean = normalize_title_for_search(&search_title);
        let q = if clean.is_empty() {
            search_title.trim()
        } else {
            clean.as_str()
        };
        if !q.is_empty() {
            let mut cands = collect_provider_candidates(&client, q, true, false);
            cands.retain(|c| c.confidence >= 0.85);
            cands.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));

            for cand in cands.iter().take(6) {
                for item in &cand.extra_assets {
                    merge_gallery_asset(&mut gallery, item.clone());
                }
                if cand.provider == "steam" {
                    let details_url = format!(
                        "https://store.steampowered.com/api/appdetails?appids={}&l=english",
                        cand.provider_id
                    );
                    if let Some(body) = client.get(&details_url).send().ok().and_then(|r| r.text().ok()) {
                        if let Some(details) = parse_steam_appdetails_json(&body, &cand.provider_id) {
                            for (idx, ss_url) in details.screenshots.into_iter().take(4).enumerate() {
                                merge_gallery_asset(
                                    &mut gallery,
                                    MediaAssetOption {
                                        id: format!("steam-{}-ss-{idx}", cand.provider_id),
                                        kind: MediaAssetKind::Screenshot,
                                        provider: "steam".to_owned(),
                                        label: format!("Steam Screenshot {}", idx + 1),
                                        url: Some(ss_url),
                                        local_path: None,
                                        width: None,
                                        height: None,
                                    },
                                );
                            }
                        }
                    }
                }
            }

            if let Ok(Some(api_key)) = load_steamgriddb_api_key() {
                let search_url = format!(
                    "https://www.steamgriddb.com/api/v2/search/autocomplete/{}",
                    percent_encode(q)
                );
                if let Some(s_body) = client
                    .get(&search_url)
                    .bearer_auth(&api_key)
                    .send()
                    .ok()
                    .filter(|r| r.status().is_success())
                    .and_then(|r| r.text().ok())
                {
                    if let Some(sg_id) = parse_steamgriddb_search_best_id(&s_body, Some(q)) {
                        for (ep, kind, label_prefix, extra_q) in [
                            ("grids", MediaAssetKind::Cover, "SteamGridDB Cover", "?dimensions=600x900,342x482,660x930"),
                            ("heroes", MediaAssetKind::Hero, "SteamGridDB Hero", ""),
                            ("logos", MediaAssetKind::Logo, "SteamGridDB Logo", ""),
                            ("icons", MediaAssetKind::Icon, "SteamGridDB Icon", ""),
                        ] {
                            let url = format!(
                                "https://www.steamgriddb.com/api/v2/{ep}/game/{sg_id}{extra_q}"
                            );
                            if let Some(json) = client
                                .get(&url)
                                .bearer_auth(&api_key)
                                .send()
                                .ok()
                                .filter(|r| r.status().is_success())
                                .and_then(|r| r.text().ok())
                            {
                                for (idx, (asset_u, w, h)) in
                                    parse_steamgriddb_asset_urls(&json, 4).into_iter().enumerate()
                                {
                                    merge_gallery_asset(
                                        &mut gallery,
                                        MediaAssetOption {
                                            id: format!("sgdb-{sg_id}-{ep}-{idx}"),
                                            kind,
                                            provider: "steamgriddb".to_owned(),
                                            label: format!("{label_prefix} #{}", idx + 1),
                                            url: Some(asset_u),
                                            local_path: None,
                                            width: w,
                                            height: h,
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(gallery)
}

/// Downloads and validates a remote image URL into `<cache_root>/artwork_cache/<game_key>/`.
pub fn cache_remote_media_asset(
    game_key: &str,
    url: &str,
    slot_hint: &str,
    cache_root: &Path,
) -> Result<PathBuf> {
    let trimmed = url.trim();
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err(ColdShelfError::InvalidPath(
            "Remote artwork URL must start with http:// or https://".to_owned(),
        ));
    }
    let asset_dir = cache_root
        .join("artwork_cache")
        .join(sanitize_cache_dir_name(game_key));
    fs::create_dir_all(&asset_dir)?;

    let hash_hex = blake3::hash(trimmed.as_bytes()).to_hex().to_string();
    let short_hash = &hash_hex[..12];
    let safe_slot = sanitize_cache_dir_name(slot_hint);

    for ext in ["jpg", "png", "webp"] {
        let existing = asset_dir.join(format!("{safe_slot}_{short_hash}.{ext}"));
        if existing.is_file() {
            return Ok(existing);
        }
    }

    let client = build_http_client(20).ok_or_else(|| {
        ColdShelfError::InvalidPath("Failed to initialize HTTP client".to_owned())
    })?;
    let cand = fetch_cover_candidate(&client, trimmed, "jpg").ok_or_else(|| {
        ColdShelfError::InvalidPath(format!("Failed to download valid image from {trimmed}"))
    })?;
    if cand.dims.is_none() {
        return Err(ColdShelfError::InvalidPath(
            "Downloaded payload is not a supported image".to_owned(),
        ));
    }
    let stem = format!("{safe_slot}_{short_hash}");
    cand.write_to(&asset_dir, &stem).ok_or_else(|| {
        ColdShelfError::InvalidPath("Failed to write cached remote artwork".to_owned())
    })
}

/// Validates and saves a user-uploaded image buffer into `<cache_root>/artwork_cache/<game_key>/`.
pub fn save_uploaded_media_asset(
    game_key: &str,
    file_name: &str,
    bytes: &[u8],
    cache_root: &Path,
) -> Result<PathBuf> {
    const MAX_UPLOAD_BYTES: usize = 15 * 1024 * 1024;
    if bytes.is_empty() || bytes.len() > MAX_UPLOAD_BYTES {
        return Err(ColdShelfError::InvalidPath(
            "Uploaded image must be between 1 byte and 15 MiB".to_owned(),
        ));
    }
    if inspect_image_dimensions_bytes(bytes).is_none() {
        return Err(ColdShelfError::InvalidPath(
            "Uploaded file is not a valid PNG/JPG/WebP image".to_owned(),
        ));
    }
    let asset_dir = cache_root
        .join("artwork_cache")
        .join(sanitize_cache_dir_name(game_key));
    fs::create_dir_all(&asset_dir)?;

    let ext = Path::new(file_name)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif"))
        .map(|s| if s == "jpeg" { "jpg".to_owned() } else { s })
        .unwrap_or_else(|| {
            if bytes.starts_with(b"\x89PNG") {
                "png".to_owned()
            } else if bytes.starts_with(b"RIFF") {
                "webp".to_owned()
            } else {
                "jpg".to_owned()
            }
        });
    let hash_hex = blake3::hash(bytes).to_hex().to_string();
    let dest = asset_dir.join(format!("upload_{}.{ext}", &hash_hex[..12]));
    fs::write(&dest, bytes)?;
    Ok(dest)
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
    fn parses_steam_storesearch_json_and_rejects_unrelated_hits() {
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

        let unrelated = r#"{
            "total": 1,
            "items": [{ "id": 99999, "name": "Solar Farm Simulator" }]
        }"#;
        assert_eq!(parse_steam_storesearch_appid(unrelated, "Nebula Drift"), None);
    }

    #[test]
    fn steam_exact_id_falls_back_to_same_appid_header_on_404_never_cross_store() {
        let fallback_header =
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/730/header.jpg";
        let selected = select_steam_exact_id_cover_url(
            "730",
            &[fallback_header.to_owned()],
            |url| url.ends_with("/apps/730/header.jpg"),
        );
        assert_eq!(selected.as_deref(), Some(fallback_header));
    }

    #[test]
    fn parses_steam_appdetails_json_fixture() {
        let json = r#"{
            "620": {
                "success": true,
                "data": {
                    "name": "Portal 2",
                    "short_description": "The <b>Perpetual Testing Initiative</b> expands co-op!",
                    "developers": ["Valve"],
                    "publishers": ["Valve"],
                    "release_date": { "coming_soon": false, "date": "18 Apr, 2011" },
                    "header_image": "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/620/header.jpg",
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
        assert!(details.header_image.is_some());
    }

    #[test]
    fn parses_gog_microsoft_epic_and_pcgamingwiki_json_fixtures() {
        let gog_json = r#"{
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
        let gog_cands = parse_gog_catalog_candidates(gog_json, "The Coma: Recut");
        assert_eq!(gog_cands.len(), 1);
        assert_eq!(gog_cands[0].confidence, 1.0);

        let ms_json = r#"{
            "Products": [{
                "ProductId": "9PH9X0760B0T",
                "MarketProperties": [{"OriginalReleaseDate": "2025-05-15T00:00:00Z"}],
                "Properties": {"Categories": ["Action & adventure"]},
                "LocalizedProperties": [{
                    "ProductTitle": "DOOM: The Dark Ages",
                    "ShortDescription": "Stand and fight.",
                    "DeveloperName": "id Software",
                    "PublisherName": "Bethesda Softworks",
                    "Images": [
                        {"ImagePurpose": "Poster", "Uri": "//store-images.s-microsoft.com/poster.jpg"},
                        {"ImagePurpose": "SuperHeroArt", "Uri": "//store-images.s-microsoft.com/hero.jpg"}
                    ]
                }]
            }]
        }"#;
        let ms = parse_microsoft_displaycatalog_json(ms_json, None).unwrap();
        assert_eq!(ms.title, "DOOM: The Dark Ages");
        assert_eq!(ms.release_year.as_deref(), Some("2025"));
        assert_eq!(
            ms.cover_url.as_deref(),
            Some("https://store-images.s-microsoft.com/poster.jpg")
        );

        let epic_json = r#"{
            "data": {"Catalog": {"searchStore": {"elements": [{
                "title": "Alan Wake 2",
                "id": "cat-aw2",
                "namespace": "ns-aw2",
                "effectiveDate": "2023-10-27T00:00:00Z",
                "seller": {"name": "Epic Games Publishing"},
                "keyImages": [{"type": "DieselGameBoxTall", "url": "https://cdn1.epicgames.com/aw2.jpg"}]
            }]}}}
        }"#;
        let epic = parse_epic_graphql_json(epic_json, "Alan Wake 2", Some("ns-aw2"));
        assert_eq!(epic.len(), 1);
        assert_eq!(epic[0].confidence, 1.0);

        let pcgw_json = r#"{
            "cargoquery": [{
                "title": {
                    "Title": "Celeste",
                    "Developers": "Maddy Makes Games",
                    "Publishers": "Maddy Makes Games",
                    "Released": "2018-01-25",
                    "Steam AppID": "504230"
                }
            }]
        }"#;
        let pcgw = parse_pcgamingwiki_cargo_json(pcgw_json, "Celeste");
        assert_eq!(pcgw.len(), 1);
        assert_eq!(pcgw[0].confidence, 1.0);
        assert!(pcgw[0].cover_url.as_deref().unwrap().contains("504230"));
    }

    #[test]
    fn tier1_reads_local_steam_librarycache_flat_and_hashed_subdirs_offline() {
        let dir = tempdir().unwrap();
        let steam_root = dir.path().join("Steam");
        let hashed_dir = steam_root
            .join("appcache")
            .join("librarycache")
            .join("620")
            .join("abcdef123456");
        fs::create_dir_all(&hashed_dir).unwrap();

        fs::write(hashed_dir.join("library_600x900.jpg"), b"fake-jpg-cover").unwrap();
        fs::write(hashed_dir.join("library_hero.jpg"), b"fake-jpg-hero").unwrap();
        fs::write(hashed_dir.join("logo.png"), b"fake-png-logo").unwrap();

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
        assert_eq!(
            parse_steamgriddb_search_best_id(search_json, Some("Unrelated Nebula")),
            None
        );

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

    #[test]
    fn aspect_classifier_prefers_portrait_and_flags_landscape_fallback() {
        let dir = tempdir().unwrap();
        let asset_dir = dir.path().join("assets");
        fs::create_dir_all(&asset_dir).unwrap();

        let make_png = |w: u32, h: u32| -> Vec<u8> {
            let img = image::RgbImage::new(w, h);
            let mut out = Vec::new();
            image::DynamicImage::ImageRgb8(img)
                .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
                .unwrap();
            out
        };

        let landscape_bytes = make_png(160, 90);
        let portrait_bytes = make_png(60, 90);

        assert_eq!(
            inspect_image_dimensions_bytes(&landscape_bytes),
            Some((160, 90))
        );
        assert_eq!(
            classify_cover_aspect(160, 90),
            CoverAspect::Landscape
        );
        assert!(!is_preferred_portrait(160, 90));

        assert_eq!(
            inspect_image_dimensions_bytes(&portrait_bytes),
            Some((60, 90))
        );
        assert_eq!(classify_cover_aspect(60, 90), CoverAspect::Portrait);
        assert!(is_preferred_portrait(60, 90));

        // Simulate receiving a landscape banner first, then a portrait poster: portrait wins.
        let mut meta = GameRichMetadata {
            game_key: "epic:test".to_owned(),
            title: "Test".to_owned(),
            description: None,
            developer: None,
            publisher: None,
            franchise: None,
            canonical_id: None,
            release_year: None,
            genres: vec![],
            cover_path: None,
            cover_aspect: None,
            cover_width: None,
            cover_height: None,
            hero_path: None,
            logo_path: None,
            icon_path: None,
            gallery_assets: vec![],
            source: "test".to_owned(),
            match_confidence: None,
            user_locked: false,
            schema_version: CURRENT_METADATA_SCHEMA_VERSION,
            updated_at: Utc::now(),
        };
        let mut fallback: Option<DownloadedCoverCandidate> = None;

        let landscape_cand = DownloadedCoverCandidate {
            bytes: landscape_bytes,
            ext: "png",
            dims: Some((160, 90)),
            aspect: Some(CoverAspect::Landscape),
        };
        assert!(!try_set_cover_from_candidate(
            &mut meta,
            landscape_cand,
            &asset_dir,
            &mut fallback,
            false
        ));
        assert!(meta.cover_path.is_none());
        assert!(fallback.is_some());

        let portrait_cand = DownloadedCoverCandidate {
            bytes: portrait_bytes,
            ext: "png",
            dims: Some((60, 90)),
            aspect: Some(CoverAspect::Portrait),
        };
        assert!(try_set_cover_from_candidate(
            &mut meta,
            portrait_cand,
            &asset_dir,
            &mut fallback,
            false
        ));
        assert_eq!(meta.cover_aspect, Some(CoverAspect::Portrait));
        assert_eq!(meta.cover_width, Some(60));
        assert_eq!(meta.cover_height, Some(90));

        // When no portrait exists, banner fallback is committed with Landscape flag.
        let mut fallback_only_meta = GameRichMetadata {
            cover_path: None,
            cover_aspect: None,
            cover_width: None,
            cover_height: None,
            ..meta
        };
        commit_banner_fallback_if_needed(&mut fallback_only_meta, fallback, &asset_dir);
        assert_eq!(fallback_only_meta.cover_aspect, Some(CoverAspect::Landscape));
        assert_eq!(fallback_only_meta.cover_width, Some(160));
        assert_eq!(fallback_only_meta.cover_height, Some(90));
    }

    #[test]
    fn parses_lutris_search_json_and_filters_low_confidence_fix_match_candidates() {
        let lutris_json = r#"{
            "count": 1,
            "results": [{
                "id": 4242,
                "name": "Nebula Drift",
                "slug": "nebula-drift",
                "year": 2024,
                "genre": "Action, Indie",
                "coverart": "https://lutris.net/media/coverart/nebula-drift.jpg",
                "banner": "https://lutris.net/media/banners/nebula-drift.jpg"
            }]
        }"#;
        let lutris_cands = parse_lutris_search_json(lutris_json, "Nebula Drift");
        assert_eq!(lutris_cands.len(), 1);
        assert_eq!(lutris_cands[0].provider, "lutris");
        assert_eq!(lutris_cands[0].confidence, 1.0);
        assert_eq!(
            lutris_cands[0].cover_url.as_deref(),
            Some("https://lutris.net/media/coverart/nebula-drift.jpg")
        );

        let noise = MetadataSearchCandidate {
            provider: "gog".to_owned(),
            provider_id: "999".to_owned(),
            title: "Unrelated Farming Game".to_owned(),
            release_year: None,
            developer: None,
            publisher: None,
            description: None,
            genres: vec![],
            cover_url: None,
            preview_url: None,
            hero_url: None,
            logo_url: None,
            extra_assets: vec![],
            confidence: 0.08,
        };
        let filtered = filter_search_candidates(vec![noise.clone(), lutris_cands[0].clone()]);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].title, "Nebula Drift");

        // When ZERO candidates pass 25%, keep top results so user can still pick manually.
        let low_only = filter_search_candidates(vec![noise]);
        assert_eq!(low_only.len(), 1);
    }

    #[test]
    fn is_metadata_complete_requires_logo_portrait_hero_and_core_specs() {
        let mut meta = GameRichMetadata {
            game_key: "xbox:9PH9X0760B0T".to_owned(),
            title: "Sample Title".to_owned(),
            description: Some("Action campaign.".to_owned()),
            developer: Some("Studio".to_owned()),
            publisher: None,
            franchise: None,
            canonical_id: None,
            release_year: None,
            genres: vec![],
            cover_path: Some(PathBuf::from("cover.jpg")),
            cover_aspect: Some(CoverAspect::Portrait),
            cover_width: Some(600),
            cover_height: Some(900),
            hero_path: Some(PathBuf::from("hero.jpg")),
            logo_path: None,
            icon_path: None,
            gallery_assets: vec![],
            source: "microsoft_displaycatalog".to_owned(),
            match_confidence: Some(1.0),
            user_locked: false,
            schema_version: CURRENT_METADATA_SCHEMA_VERSION,
            updated_at: Utc::now(),
        };

        // Missing logo_path / publisher / release_year / genres must NOT count as complete.
        assert!(!is_metadata_complete(&meta));
        assert_eq!(metadata_missing_fields_count(&meta), 4);

        meta.logo_path = Some(PathBuf::from("logo.png"));
        meta.publisher = Some("Publisher".to_owned());
        meta.release_year = Some("2025".to_owned());
        meta.genres = vec!["Action".to_owned()];

        assert!(is_metadata_complete(&meta));
        assert_eq!(metadata_missing_fields_count(&meta), 0);
    }

    #[test]
    fn rank_candidates_for_gaps_prioritizes_logo_provider_when_logo_missing() {
        let meta = GameRichMetadata {
            game_key: "xbox:123".to_owned(),
            title: "Sample".to_owned(),
            description: Some("Desc".to_owned()),
            developer: Some("Dev".to_owned()),
            publisher: Some("Pub".to_owned()),
            franchise: None,
            canonical_id: None,
            release_year: Some("2025".to_owned()),
            genres: vec!["Action".to_owned()],
            cover_path: Some(PathBuf::from("cover.jpg")),
            cover_aspect: Some(CoverAspect::Portrait),
            cover_width: Some(600),
            cover_height: Some(900),
            hero_path: Some(PathBuf::from("hero.jpg")),
            logo_path: None,
            icon_path: None,
            gallery_assets: vec![],
            source: "microsoft_displaycatalog".to_owned(),
            match_confidence: Some(1.0),
            user_locked: false,
            schema_version: CURRENT_METADATA_SCHEMA_VERSION,
            updated_at: Utc::now(),
        };

        let gog_no_logo = MetadataSearchCandidate {
            provider: "gog".to_owned(),
            provider_id: "1".to_owned(),
            title: "Sample".to_owned(),
            release_year: Some("2025".to_owned()),
            developer: Some("Dev".to_owned()),
            publisher: Some("Pub".to_owned()),
            description: Some("Desc".to_owned()),
            genres: vec!["Action".to_owned()],
            cover_url: Some("https://cdn.example/gog_cover.jpg".to_owned()),
            preview_url: None,
            hero_url: None,
            logo_url: None,
            extra_assets: vec![],
            confidence: 1.0,
        };
        let steam_with_logo = MetadataSearchCandidate {
            provider: "steam".to_owned(),
            provider_id: "55".to_owned(),
            title: "Sample".to_owned(),
            release_year: Some("2025".to_owned()),
            developer: Some("Dev".to_owned()),
            publisher: Some("Pub".to_owned()),
            description: Some("Desc".to_owned()),
            genres: vec!["Action".to_owned()],
            cover_url: Some("https://cdn.example/steam_cover.jpg".to_owned()),
            preview_url: None,
            hero_url: Some("https://cdn.example/steam_hero.jpg".to_owned()),
            logo_url: Some("https://cdn.example/steam_logo.png".to_owned()),
            extra_assets: vec![],
            confidence: 1.0,
        };

        let mut cands = vec![gog_no_logo, steam_with_logo];
        rank_candidates_for_gaps(&meta, &mut cands);
        assert_eq!(cands[0].provider, "steam");
    }

    #[test]
    fn saves_uploaded_media_asset_and_parses_steam_screenshots_gallery() {
        let dir = tempdir().unwrap();
        let img = image::RgbImage::new(32, 32);
        let mut png_bytes = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .unwrap();

        let saved = save_uploaded_media_asset("steam:620", "custom_art.png", &png_bytes, dir.path()).unwrap();
        assert!(saved.is_file());
        assert!(saved.to_string_lossy().contains("upload_"));
        assert!(save_uploaded_media_asset("steam:620", "bad.png", b"not-an-image", dir.path()).is_err());

        let json = r#"{
            "620": {
                "success": true,
                "data": {
                    "name": "Portal 2",
                    "screenshots": [
                        { "path_full": "https://shared.fastly.steamstatic.com/ss1.jpg" },
                        { "path_full": "https://shared.fastly.steamstatic.com/ss2.jpg" }
                    ],
                    "movies": [
                        { "thumbnail": "https://shared.fastly.steamstatic.com/mv1.jpg" }
                    ]
                }
            }
        }"#;
        let details = parse_steam_appdetails_json(json, "620").unwrap();
        assert_eq!(details.screenshots.len(), 2);
        assert_eq!(details.movie_thumbnails.len(), 1);
    }
}
