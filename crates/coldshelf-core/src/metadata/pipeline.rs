//! Identity-first resolution pipeline, cross-library gap filling, interactive Fix Match search,
//! and media gallery harvesting for `coldshelf-core::metadata`.

use super::artwork_io::{
    build_http_client, commit_banner_fallback_if_needed, download_image_if_valid,
    existing_valid_path, fetch_cover_candidate, inspect_image_dimensions_path, merge_gallery_asset,
    try_set_cover_from_candidate, update_cover_aspect_from_path,
};
use super::matcher::MIN_MATCH_CONFIDENCE;
use super::providers::epic::search_epic_store_catalog;
use super::providers::gog::{fetch_gog_product_by_id, parse_gog_catalog_candidates};
use super::providers::load_steamgriddb_api_key;
use super::providers::open_sources::{
    fetch_steamgriddb_assets, parse_steamgriddb_asset_urls, parse_steamgriddb_search_best_id,
    resolve_amazon_local_metadata, search_lutris, search_pcgamingwiki, search_wikipedia_fallback,
};
use super::providers::steam::{parse_steam_appdetails_json, parse_steam_storesearch_candidates};
use super::providers::xbox::{fetch_microsoft_store_by_id, search_microsoft_store};
use super::steam_local::{
    collect_local_store_gallery_with_roots, enrich_steam_appid_exact, push_steam_cdn_gallery,
    resolve_local_store_cache_with_roots,
};
use super::types::{
    metadata_game_key, normalize_title_for_search, percent_encode, sanitize_cache_dir_name,
    ArtworkBundle, DownloadedCoverCandidate, MetadataResolveInput,
};
use crate::error::Result;
use crate::model::{
    CoverAspect, GameRichMetadata, MediaAssetKind, MediaAssetOption, MetadataSearchCandidate,
    StoreKind, CURRENT_METADATA_SCHEMA_VERSION,
};
use crate::stores::epic::EpicAdapter;
use crate::stores::steam::SteamAdapter;
use chrono::Utc;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

pub(crate) fn apply_candidate_fields(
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
            // Identity-First Branch 1: Steam Exact-ID Lock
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

            // Cross-Library Completeness Gap-Filling Pipeline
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

            // Optional SteamGridDB override ONLY if user configured a key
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
