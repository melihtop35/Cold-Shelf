//! Identity-first resolution pipeline, cross-library gap filling, interactive Fix Match search,
//! and media gallery harvesting for `coldshelf-core::metadata`.

use super::artwork_io::{
    build_http_client, commit_banner_fallback_if_needed, download_image_if_valid,
    existing_valid_path, fetch_cover_candidate, inspect_image_dimensions_path, merge_gallery_asset,
    try_set_cover_from_candidate, update_cover_aspect_from_path,
};
use super::matcher::{normalize_for_matching, MIN_MATCH_CONFIDENCE};
use super::query_filter::{parse_search_query, ProviderMask, SearchQueryFilters};
use super::providers::epic::{search_epic_store_catalog, search_epic_store_catalog_scored};
use super::providers::gog::{fetch_gog_product_by_id, parse_gog_catalog_candidates};
use super::providers::load_steamgriddb_api_key;
use super::providers::open_sources::{
    fetch_steamgriddb_assets, parse_steamgriddb_asset_urls, parse_steamgriddb_search_best_id,
    resolve_amazon_local_metadata, search_lutris_scored, search_pcgamingwiki_scored,
    search_wikipedia_fallback_scored,
};
use super::providers::steam::{
    fetch_steam_store_browse_items, fetch_steamcmd_library_assets, parse_steam_appdetails_json,
    parse_steam_storesearch_candidates,
};
use super::providers::xbox::{fetch_microsoft_store_by_id, search_microsoft_store_scored};
use super::source_policy::{
    apply_field_level_candidates, source_matches_provider, MetadataFieldSources, MetadataSourceId,
};
use super::steam_local::{
    collect_local_store_gallery_with_roots, enrich_steam_appid_exact,
    enrich_steam_appid_exact_with_artwork, push_steam_cdn_gallery,
    resolve_local_store_cache_with_roots,
};
use super::types::{
    generate_fuzzy_fallback_queries, generate_search_queries, metadata_game_key,
    normalize_title_for_search, percent_encode, sanitize_cache_dir_name, ArtworkBundle,
    DownloadedCoverCandidate, MetadataResolveInput,
};
use crate::error::Result;
use crate::model::{
    CoverAspect, GameRichMetadata, MediaAssetKind, MediaAssetOption, MetadataSearchCandidate,
    StoreKind, CURRENT_METADATA_SCHEMA_VERSION,
};
use crate::stores::epic::EpicAdapter;
use crate::stores::steam::SteamAdapter;
use chrono::Utc;
use std::collections::{HashMap, HashSet};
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
    if overwrite_art || meta.icon_path.is_none() {
        if let Some(cl) = client {
            if let Some(icon_url) = cand
                .extra_assets
                .iter()
                .find(|a| a.kind == MediaAssetKind::Icon)
                .and_then(|a| a.url.as_deref())
            {
                meta.icon_path = download_image_if_valid(cl, icon_url, asset_dir, "icon", "jpg");
            }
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
        } else if matches!(cand.provider.as_str(), "pcgamingwiki" | "lutris")
            && (cand.provider_id.starts_with("steam:") || cand.provider_id.starts_with("gog:"))
        {
            meta.canonical_id = Some(cand.provider_id.clone());
        }
    }
}

pub(super) fn apply_policy_candidate(
    meta: &mut GameRichMetadata,
    candidate: &MetadataSearchCandidate,
    client: Option<&reqwest::blocking::Client>,
    asset_dir: &Path,
    banner_fallback: &mut Option<DownloadedCoverCandidate>,
    (policy, native_store): (&MetadataFieldSources, StoreKind),
) {
    apply_field_level_candidates(meta, std::slice::from_ref(candidate), native_store, policy);
    apply_policy_artwork(meta, candidate, client, asset_dir, banner_fallback, (policy, native_store));
}

fn apply_policy_artwork(
    meta: &mut GameRichMetadata,
    candidate: &MetadataSearchCandidate,
    client: Option<&reqwest::blocking::Client>,
    asset_dir: &Path,
    banner_fallback: &mut Option<DownloadedCoverCandidate>,
    (policy, native_store): (&MetadataFieldSources, StoreKind),
) {
    if !source_matches_provider(policy.artwork, &candidate.provider, native_store) {
        return;
    }
    // The legacy artwork helper also fills text; strip it so disabled sources stay disabled.
    let mut artwork = candidate.clone();
    artwork.description = None;
    artwork.developer = None;
    artwork.publisher = None;
    artwork.release_year = None;
    artwork.genres.clear();
    if (meta.user_locked || policy.preserve_existing_fields_on_refresh) && meta.cover_path.is_some() {
        artwork.cover_url = None;
    }
    apply_candidate_fields(meta, &artwork, client, asset_dir, banner_fallback, false);
}

fn enrich_steam_with_policy(
    client: &reqwest::blocking::Client,
    appid: &str,
    meta: &mut GameRichMetadata,
    asset_dir: &Path,
    banner_fallback: &mut Option<DownloadedCoverCandidate>,
    (policy, native_store): (&MetadataFieldSources, StoreKind),
) -> Option<String> {
    let mut resolved = meta.clone();
    resolved.description = None;
    resolved.developer = None;
    resolved.publisher = None;
    resolved.release_year = None;
    resolved.genres.clear();
    let title = enrich_steam_appid_exact_with_artwork(
        client, appid, &mut resolved, asset_dir, banner_fallback,
        source_matches_provider(policy.artwork, "steam", native_store),
        meta.user_locked || policy.preserve_existing_fields_on_refresh,
    );
    let candidate = MetadataSearchCandidate {
        provider: "steam".into(),
        provider_id: appid.into(),
        title: title.clone().unwrap_or_else(|| meta.title.clone()),
        description: resolved.description.clone(),
        developer: resolved.developer.clone(),
        publisher: resolved.publisher.clone(),
        release_year: resolved.release_year.clone(),
        genres: resolved.genres.clone(),
        cover_url: None,
        preview_url: None,
        hero_url: None,
        logo_url: None,
        extra_assets: vec![],
        confidence: 1.0,
    };
    resolved.description = meta.description.clone();
    resolved.developer = meta.developer.clone();
    resolved.publisher = meta.publisher.clone();
    resolved.release_year = meta.release_year.clone();
    resolved.genres = meta.genres.clone();
    apply_field_level_candidates(&mut resolved, &[candidate], native_store, policy);
    *meta = resolved;
    title
}

fn repair_user_locked_metadata(
    prev: &GameRichMetadata,
    asset_dir: &Path,
    notes: &mut Vec<String>,
    native_store: StoreKind,
    policy: &MetadataFieldSources,
) -> Result<GameRichMetadata> {
    fs::create_dir_all(asset_dir)?;
    let mut meta = prev.clone();
    meta.cover_path = existing_valid_path(prev.cover_path.as_ref());
    meta.hero_path = existing_valid_path(prev.hero_path.as_ref());
    meta.logo_path = existing_valid_path(prev.logo_path.as_ref());
    meta.icon_path = existing_valid_path(prev.icon_path.as_ref());
    if meta.cover_path.is_none() {
        meta.cover_aspect = None;
        meta.cover_width = None;
        meta.cover_height = None;
    } else {
        update_cover_aspect_from_path(&mut meta);
    }

    if let Some(client) = build_http_client(15) {
        let mut banner_fallback: Option<DownloadedCoverCandidate> = None;

        if let Some(canon) = meta.canonical_id.clone() {
            if let Some(steam_id) = canon.strip_prefix("steam:") {
                enrich_steam_with_policy(
                    &client,
                    steam_id,
                    &mut meta,
                    asset_dir,
                    &mut banner_fallback,
                    (policy, native_store),
                );
            } else if let Some(gog_id) = canon.strip_prefix("gog:") {
                if let Some(gog_cand) = fetch_gog_product_by_id(&client, gog_id) {
                    apply_policy_candidate(
                        &mut meta,
                        &gog_cand,
                        Some(&client),
                        asset_dir,
                        &mut banner_fallback,
                        (policy, native_store),
                    );
                }
            } else if let Some(ms_id) = canon.strip_prefix("microsoft_store:") {
                if let Some(ms_cand) = fetch_microsoft_store_by_id(&client, ms_id) {
                    apply_policy_candidate(
                        &mut meta,
                        &ms_cand,
                        Some(&client),
                        asset_dir,
                        &mut banner_fallback,
                        (policy, native_store),
                    );
                }
            }
        }

        if !is_metadata_complete(&meta) {
            let locked_title = meta.title.clone();
            let ctx = CrossLibraryEnrichCtx {
                client: &client,
                raw_title: &locked_title,
                min_confidence: 0.85,
                include_steam: true,
                native_store,
                policy,
            };
            let _ = enrich_missing_fields_cross_library(&ctx, &mut meta, asset_dir, &mut banner_fallback, notes);
        }

        if policy.artwork == MetadataSourceId::Auto
            && (meta.cover_aspect != Some(CoverAspect::Portrait)
                || meta.hero_path.is_none()
                || meta.logo_path.is_none())
        {
            if let Ok(Some(api_key)) = load_steamgriddb_api_key() {
                if let Some(sgdb) =
                    fetch_steamgriddb_assets(&client, &api_key, &meta.title, asset_dir, notes)
                {
                    if meta.cover_path.is_none() {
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
                }
            }
        }

        commit_banner_fallback_if_needed(&mut meta, banner_fallback, asset_dir);
    }

    meta.user_locked = true;
    meta.schema_version = CURRENT_METADATA_SCHEMA_VERSION;
    meta.updated_at = Utc::now();
    Ok(meta)
}

fn resolve_via_unified_pipeline(
    input: &MetadataResolveInput,
    asset_dir: &Path,
    existing: Option<&GameRichMetadata>,
    policy: &MetadataFieldSources,
    notes: &mut Vec<String>,
) -> Result<GameRichMetadata> {
    if let Some(prev) = existing {
        if prev.user_locked {
            if is_metadata_complete_on_disk(prev)
                && prev.schema_version >= CURRENT_METADATA_SCHEMA_VERSION
            {
                return Ok(prev.clone());
            }
            return repair_user_locked_metadata(prev, asset_dir, notes, input.store, policy);
        }
    }

    fs::create_dir_all(asset_dir)?;
    let game_key = metadata_game_key(input.store, &input.store_app_id);

    // Ignore stale pre-v5 cached metadata so mis-matched records cleanly re-resolve.
    let valid_existing = existing.filter(|e| e.schema_version >= CURRENT_METADATA_SCHEMA_VERSION);

    let cover_path = existing_valid_path(valid_existing.and_then(|e| e.cover_path.as_ref()));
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
        cover_aspect: cover_path
            .as_ref()
            .and(valid_existing.and_then(|e| e.cover_aspect)),
        cover_width: cover_path
            .as_ref()
            .and(valid_existing.and_then(|e| e.cover_width)),
        cover_height: cover_path
            .as_ref()
            .and(valid_existing.and_then(|e| e.cover_height)),
        cover_path,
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
        if source_matches_provider(policy.artwork, input.store.as_str(), input.store) {
            resolve_local_store_cache_with_roots(input, &steam_roots, asset_dir)
        } else {
            (None, None, None, None)
        };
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
    if source_matches_provider(policy.artwork, input.store.as_str(), input.store) {
        for local_opt in collect_local_store_gallery_with_roots(input, &steam_roots) {
            merge_gallery_asset(&mut meta.gallery_assets, local_opt);
        }
    }

    // Amazon local ProductDetails.sqlite metadata check
    let mut effective_title = input.title.clone();
    if input.store == StoreKind::Amazon {
        if let Some(amz) = resolve_amazon_local_metadata(&input.store_app_id, &[]) {
            if let Some(t) = amz.title {
                effective_title = t;
            }
            if meta.description.is_none() && source_matches_provider(policy.description, "amazon", input.store) {
                meta.description = amz.description;
            }
            if meta.developer.is_none() && source_matches_provider(policy.developer_publisher, "amazon", input.store) {
                meta.developer = amz.developer;
            }
            if meta.publisher.is_none() && source_matches_provider(policy.developer_publisher, "amazon", input.store) {
                meta.publisher = amz.publisher;
            }
            if source_matches_provider(policy.artwork, "amazon", input.store) {
                if let Some(client) = build_http_client(15) {
                    if meta.cover_aspect != Some(CoverAspect::Portrait)
                        && (!policy.preserve_existing_fields_on_refresh || meta.cover_path.is_none()) {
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
            }
            if meta.cover_path.is_some() {
                meta.source = "amazon_local_catalog".to_owned();
                meta.match_confidence = Some(1.0);
            }
        }
    }

    let needs_network = !is_metadata_complete(&meta)
        || !policy.preserve_existing_fields_on_refresh
        || *policy != MetadataFieldSources::default();

    if needs_network {
        if let Some(client) = build_http_client(15) {
            // Identity-First Branch 1: Steam Exact-ID Lock
            let is_steam_exact = input.store == StoreKind::Steam
                && !input.store_app_id.trim().is_empty()
                && input
                    .store_app_id
                    .trim()
                    .chars()
                    .all(|c| c.is_ascii_digit());

            if is_steam_exact {
                let steam_id = input.store_app_id.trim();
                meta.canonical_id = Some(format!("steam:{steam_id}"));
                if let Some(steam_title) = enrich_steam_with_policy(
                    &client,
                    steam_id,
                    &mut meta,
                    asset_dir,
                    &mut banner_fallback,
                    (policy, input.store),
                ) {
                    effective_title = steam_title;
                }
                {
                    let ctx = CrossLibraryEnrichCtx {
                        client: &client,
                        raw_title: &effective_title,
                        min_confidence: 0.88,
                        include_steam: true,
                        native_store: input.store,
                        policy,
                    };
                    let _ = enrich_missing_fields_cross_library(&ctx, &mut meta, asset_dir, &mut banner_fallback, notes);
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
                    apply_policy_candidate(
                        &mut meta,
                        &ms,
                        Some(&client),
                        asset_dir,
                        &mut banner_fallback,
                        (policy, input.store),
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
                let mut best_epic = epic_cands
                    .into_iter()
                    .find(|c| c.confidence >= MIN_MATCH_CONFIDENCE);
                if best_epic.is_none() {
                    for fq in generate_fuzzy_fallback_queries(&effective_title)
                        .into_iter()
                        .take(2)
                    {
                        let mut relaxed = search_epic_store_catalog_scored(
                            &client,
                            &fq,
                            &effective_title,
                            ns_hint.as_deref(),
                        );
                        relaxed.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
                        if let Some(found) = relaxed
                            .into_iter()
                            .find(|c| c.confidence >= MIN_MATCH_CONFIDENCE)
                        {
                            best_epic = Some(found);
                            break;
                        }
                    }
                }
                if let Some(best) = best_epic {
                    effective_title = best.title.clone();
                    apply_policy_candidate(
                        &mut meta,
                        &best,
                        Some(&client),
                        asset_dir,
                        &mut banner_fallback,
                        (policy, input.store),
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
                    apply_policy_candidate(
                        &mut meta,
                        &gog_exact,
                        Some(&client),
                        asset_dir,
                        &mut banner_fallback,
                        (policy, input.store),
                    );
                    meta.source = "gog_exact_id".to_owned();
                    meta.match_confidence = Some(1.0);
                    native_matched = true;
                }
            }

            // Cross-Library Completeness Gap-Filling Pipeline
            {
                let min_conf = if native_matched || input.store == StoreKind::Amazon {
                    0.80
                } else {
                    MIN_MATCH_CONFIDENCE
                };
                let ctx = CrossLibraryEnrichCtx {
                    client: &client,
                    raw_title: &effective_title,
                    min_confidence: min_conf,
                    include_steam: true,
                    native_store: input.store,
                    policy,
                };
                if let Some((best_prov, best_conf)) = enrich_missing_fields_cross_library(
                    &ctx,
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
            if policy.artwork == MetadataSourceId::Auto
                && (meta.cover_aspect != Some(CoverAspect::Portrait)
                    || meta.hero_path.is_none()
                    || meta.logo_path.is_none())
            {
                if let Ok(Some(api_key)) = load_steamgriddb_api_key() {
                    if let Some(sgdb) = fetch_steamgriddb_assets(
                        &client,
                        &api_key,
                        &effective_title,
                        asset_dir,
                        notes,
                    ) {
                        if meta.cover_aspect != Some(CoverAspect::Portrait)
                            && (!policy.preserve_existing_fields_on_refresh || meta.cover_path.is_none()) {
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

fn apply_cross_provider_consensus(cands: &mut [MetadataSearchCandidate]) {
    let mut providers_per_key: HashMap<String, HashSet<String>> = HashMap::new();
    for c in cands.iter() {
        if c.confidence < 0.70 {
            continue;
        }
        let norm_key = normalize_for_matching(&c.title);
        if !norm_key.is_empty() {
            providers_per_key
                .entry(format!("t:{norm_key}"))
                .or_default()
                .insert(c.provider.clone());
        }
        if c.provider == "steam" {
            providers_per_key
                .entry(format!("id:steam:{}", c.provider_id))
                .or_default()
                .insert(c.provider.clone());
        } else if c.provider_id.starts_with("steam:") || c.provider_id.starts_with("gog:") {
            providers_per_key
                .entry(format!("id:{}", c.provider_id))
                .or_default()
                .insert(c.provider.clone());
        }
    }

    for c in cands.iter_mut() {
        if c.confidence < 0.70 {
            continue;
        }
        let norm_key = format!("t:{}", normalize_for_matching(&c.title));
        let title_agreed = providers_per_key
            .get(&norm_key)
            .is_some_and(|s| s.len() >= 2);
        let id_key = if c.provider == "steam" {
            Some(format!("id:steam:{}", c.provider_id))
        } else if c.provider_id.starts_with("steam:") || c.provider_id.starts_with("gog:") {
            Some(format!("id:{}", c.provider_id))
        } else {
            None
        };
        let id_agreed = id_key
            .as_deref()
            .and_then(|k| providers_per_key.get(k))
            .is_some_and(|s| s.len() >= 2);
        if title_agreed || id_agreed {
            c.confidence = (c.confidence + 0.03).min(1.0);
        }
    }
}

fn enrich_steam_search_candidates(
    client: &reqwest::blocking::Client,
    cands: &mut [MetadataSearchCandidate],
    max_items: usize,
    min_confidence: f64,
) {
    let steam_ids: Vec<String> = cands
        .iter()
        .filter(|c| c.provider == "steam" && c.confidence >= min_confidence)
        .take(max_items)
        .map(|c| c.provider_id.clone())
        .collect();
    if steam_ids.is_empty() {
        return;
    }
    let id_refs: Vec<&str> = steam_ids.iter().map(String::as_str).collect();
    let browse_map = fetch_steam_store_browse_items(client, &id_refs);
    if browse_map.is_empty() {
        return;
    }
    for cand in cands.iter_mut() {
        if cand.provider != "steam" {
            continue;
        }
        let Some(b) = browse_map.get(&cand.provider_id) else {
            continue;
        };
        if let Some(first_cover) = b.cover_portrait_urls.first() {
            cand.cover_url = Some(first_cover.clone());
            cand.preview_url = Some(first_cover.clone());
        } else if let Some(first_banner) = b.banner_urls.first() {
            cand.preview_url = Some(first_banner.clone());
        }
        if let Some(first_hero) = b.hero_urls.first() {
            cand.hero_url = Some(first_hero.clone());
        }
        if let Some(first_logo) = b.logo_urls.first() {
            cand.logo_url = Some(first_logo.clone());
        }
        if cand.description.is_none() {
            cand.description = b.description.clone();
        }
        if cand.developer.is_none() {
            cand.developer = b.developer.clone();
        }
        if cand.publisher.is_none() {
            cand.publisher = b.publisher.clone();
        }
        if cand.release_year.is_none() {
            cand.release_year = b.release_year.clone();
        }
        if let Some(ref ic) = b.icon_url {
            merge_gallery_asset(
                &mut cand.extra_assets,
                MediaAssetOption {
                    id: format!("steam-{}-icon", cand.provider_id),
                    kind: MediaAssetKind::Icon,
                    provider: "steam".to_owned(),
                    label: format!("{} — Steam Icon", cand.title),
                    url: Some(ic.clone()),
                    local_path: None,
                    width: None,
                    height: None,
                },
            );
        }
    }
}

fn collect_provider_candidates_with_providers(
    client: &reqwest::blocking::Client,
    search_query: &str,
    score_target: &str,
    mask: ProviderMask,
    skip_ms_when_exact_found: bool,
    steam_enrich_limit: usize,
    steam_enrich_min_conf: f64,
) -> Vec<MetadataSearchCandidate> {
    let (mut steam_cands, epic_cands, gog_cands, lutris_cands, pcgw_cands) =
        std::thread::scope(|s| {
            let steam_h = s.spawn(|| {
                if !mask.steam {
                    return Vec::new();
                }
                let steam_url = format!(
                    "https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US",
                    percent_encode(search_query)
                );
                client
                    .get(&steam_url)
                    .send()
                    .ok()
                    .and_then(|r| r.text().ok())
                    .map(|body| parse_steam_storesearch_candidates(&body, score_target))
                    .unwrap_or_default()
            });
            let epic_h = s.spawn(|| {
                if !mask.epic {
                    return Vec::new();
                }
                search_epic_store_catalog_scored(client, search_query, score_target, None)
            });
            let gog_h = s.spawn(|| {
                if !mask.gog {
                    return Vec::new();
                }
                let gog_url = format!(
                    "https://catalog.gog.com/v1/catalog?query=like:{}",
                    percent_encode(search_query)
                );
                client
                    .get(&gog_url)
                    .send()
                    .ok()
                    .and_then(|r| r.text().ok())
                    .map(|body| parse_gog_catalog_candidates(&body, score_target))
                    .unwrap_or_default()
            });
            let lutris_h = s.spawn(|| {
                if !mask.lutris {
                    return Vec::new();
                }
                search_lutris_scored(client, search_query, score_target)
            });
            let pcgw_h = s.spawn(|| {
                if !mask.pcgamingwiki {
                    return Vec::new();
                }
                search_pcgamingwiki_scored(client, search_query, score_target)
            });

            (
                steam_h.join().unwrap_or_default(),
                epic_h.join().unwrap_or_default(),
                gog_h.join().unwrap_or_default(),
                lutris_h.join().unwrap_or_default(),
                pcgw_h.join().unwrap_or_default(),
            )
        });

    if mask.steam && !steam_cands.is_empty() {
        enrich_steam_search_candidates(
            client,
            &mut steam_cands,
            steam_enrich_limit,
            steam_enrich_min_conf,
        );
    }

    let mut all = Vec::new();
    all.extend(steam_cands);
    all.extend(epic_cands);
    all.extend(gog_cands);
    all.extend(lutris_cands);
    all.extend(pcgw_cands);

    let has_exact_already = skip_ms_when_exact_found
        && all
            .iter()
            .any(|c| c.confidence >= 0.92 && (c.cover_url.is_some() || c.logo_url.is_some()));
    if mask.microsoft_store && !has_exact_already {
        all.extend(search_microsoft_store_scored(
            client,
            search_query,
            score_target,
        ));
    }

    apply_cross_provider_consensus(&mut all);
    all
}

fn collect_provider_candidates_scored(
    client: &reqwest::blocking::Client,
    search_query: &str,
    score_target: &str,
    include_steam: bool,
    skip_ms_when_exact_found: bool,
) -> Vec<MetadataSearchCandidate> {
    collect_provider_candidates_with_providers(
        client,
        search_query,
        score_target,
        ProviderMask {
            steam: include_steam,
            ..ProviderMask::all()
        },
        skip_ms_when_exact_found,
        6,
        0.45,
    )
}

fn collect_provider_candidates(
    client: &reqwest::blocking::Client,
    search_title: &str,
    include_steam: bool,
    skip_ms_when_exact_found: bool,
) -> Vec<MetadataSearchCandidate> {
    collect_provider_candidates_scored(
        client,
        search_title,
        search_title,
        include_steam,
        skip_ms_when_exact_found,
    )
}

fn collect_provider_candidates_with_fallback(
    client: &reqwest::blocking::Client,
    raw_title: &str,
    min_confidence: f64,
    include_steam: bool,
    skip_ms_when_exact_found: bool,
) -> Vec<MetadataSearchCandidate> {
    let score_target = if normalize_title_for_search(raw_title).is_empty() {
        raw_title.trim()
    } else {
        raw_title
    };

    for query in generate_search_queries(raw_title) {
        let mut candidates = collect_provider_candidates_scored(
            client,
            &query,
            score_target,
            include_steam,
            skip_ms_when_exact_found,
        );
        candidates.retain(|candidate| candidate.confidence >= min_confidence);
        if !candidates.is_empty() {
            return candidates;
        }
    }

    for query in generate_fuzzy_fallback_queries(raw_title)
        .into_iter()
        .take(3)
    {
        let mut candidates = collect_provider_candidates_scored(
            client,
            &query,
            score_target,
            include_steam,
            skip_ms_when_exact_found,
        );
        candidates.retain(|candidate| candidate.confidence >= min_confidence);
        if !candidates.is_empty() {
            return candidates;
        }
    }

    Vec::new()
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

/// Returns `true` when all 8 pillars are populated AND cached image files exist on disk.
pub fn is_metadata_complete_on_disk(meta: &GameRichMetadata) -> bool {
    is_metadata_complete(meta)
        && meta.cover_path.as_ref().is_some_and(|p| p.is_file())
        && meta.hero_path.as_ref().is_some_and(|p| p.is_file())
        && meta.logo_path.as_ref().is_some_and(|p| p.is_file())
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
pub fn rank_candidates_for_gaps(meta: &GameRichMetadata, cands: &mut [MetadataSearchCandidate]) {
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

struct CrossLibraryEnrichCtx<'a> {
    client: &'a reqwest::blocking::Client,
    raw_title: &'a str,
    min_confidence: f64,
    include_steam: bool,
    native_store: StoreKind,
    policy: &'a MetadataFieldSources,
}

fn enrich_missing_fields_cross_library(
    ctx: &CrossLibraryEnrichCtx<'_>,
    meta: &mut GameRichMetadata,
    asset_dir: &Path,
    banner_fallback: &mut Option<DownloadedCoverCandidate>,
    notes: &mut Vec<String>,
) -> Option<(String, f64)> {
    let client = ctx.client;
    let raw_title = ctx.raw_title;
    let min_confidence = ctx.min_confidence;
    let include_steam = ctx.include_steam;
    let native_store = ctx.native_store;
    let policy = ctx.policy;

    if is_metadata_complete(meta) && *policy == MetadataFieldSources::default() {
        return None;
    }
    let queries = generate_search_queries(raw_title);
    let primary_query = queries.first()?.clone();
    let score_against = if normalize_title_for_search(raw_title).is_empty() {
        raw_title.trim()
    } else {
        raw_title
    };

    let mut best_source: Option<(String, f64)> = None;

    if include_steam && *policy == MetadataFieldSources::default() {
        let mut steam_cands = Vec::new();
        for q_str in queries
            .iter()
            .chain(generate_fuzzy_fallback_queries(raw_title).iter().take(3))
        {
            let steam_url = format!(
                "https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US",
                percent_encode(q_str)
            );
            if let Some(body) = client
                .get(&steam_url)
                .send()
                .ok()
                .and_then(|r| r.text().ok())
            {
                let mut parsed = parse_steam_storesearch_candidates(&body, score_against);
                parsed.retain(|c| c.confidence >= min_confidence);
                if !parsed.is_empty() {
                    steam_cands = parsed;
                    break;
                }
            }
        }
        rank_candidates_for_gaps(meta, &mut steam_cands);
        if let Some(top_steam) = steam_cands.first() {
            best_source = Some(("steam".to_owned(), top_steam.confidence));
            if meta.canonical_id.is_none() {
                meta.canonical_id = Some(format!("steam:{}", top_steam.provider_id));
            }
            enrich_steam_with_policy(
                client,
                &top_steam.provider_id,
                meta,
                asset_dir,
                banner_fallback,
                (policy, native_store),
            );
        }
    }

    if !is_metadata_complete(meta) || *policy != MetadataFieldSources::default() {
        let mut candidates = collect_provider_candidates_with_fallback(
            client,
            score_against,
            min_confidence,
            include_steam,
            false,
        );

        if policy.description == MetadataSourceId::Wikipedia || meta.description.is_none() {
            if let Some(wiki) = search_wikipedia_fallback_scored(client, &primary_query, score_against) {
                candidates.push(wiki);
            }
        }
        rank_candidates_for_gaps(meta, &mut candidates);

        if let Some(first) = candidates.first() {
            if best_source
                .as_ref()
                .is_none_or(|(_, conf)| first.confidence > *conf)
            {
                best_source = Some((first.provider.clone(), first.confidence));
            }
        }

        // Apply per-field source selection rules before iterating artwork fallbacks.
        let preferred_art = apply_field_level_candidates(meta, &candidates, native_store, policy);
        if let Some(art_cand) = preferred_art {
            candidates.retain(|c| {
                !(c.provider == art_cand.provider && c.provider_id == art_cand.provider_id)
            });
            candidates.insert(0, art_cand);
        }

        for cand in candidates.iter().take(6) {
            if policy.artwork == MetadataSourceId::Disabled
                || (policy.artwork != MetadataSourceId::Auto
                    && !source_matches_provider(policy.artwork, &cand.provider, native_store))
            {
                // Still merge non-artwork fields only if enabled/unlocked; skip artwork download.
                continue;
            }
            if matches!(cand.provider.as_str(), "pcgamingwiki" | "lutris")
                && meta.canonical_id.is_none()
                    && (cand.provider_id.starts_with("steam:")
                        || cand.provider_id.starts_with("gog:"))
            {
                meta.canonical_id = Some(cand.provider_id.clone());
            }
            apply_policy_artwork(meta, cand, Some(client), asset_dir, banner_fallback, (policy, native_store));
            if is_metadata_complete(meta) {
                break;
            }
        }
    }

    if meta.description.is_none() && policy.description != MetadataSourceId::Disabled {
        let mut wiki = search_wikipedia_fallback_scored(client, &primary_query, score_against);
        if wiki.is_none() {
            for query in generate_fuzzy_fallback_queries(raw_title)
                .into_iter()
                .take(3)
            {
                wiki = search_wikipedia_fallback_scored(client, &query, score_against);
                if wiki.is_some() {
                    break;
                }
            }
        }
        if let Some(wiki) = wiki {
            if best_source.is_none() {
                best_source = Some(("wikipedia".to_owned(), wiki.confidence));
            }
            apply_policy_candidate(meta, &wiki, None, asset_dir, banner_fallback, (policy, native_store));
        }
    }

    if best_source.is_none() && meta.cover_path.is_none() && banner_fallback.is_none() {
        notes.push(format!(
            "No candidate met confidence threshold ({min_confidence}) for '{primary_query}'."
        ));
    }
    best_source
}

/// Filters, deduplicates, applies optional `#key:value` query filters, and ranks interactive
/// Fix Match candidates. Hides low-confidence noise (< 25%) whenever at least one candidate scores >= 25%.
pub fn filter_search_candidates_with_filters(
    mut cands: Vec<MetadataSearchCandidate>,
    filters: &SearchQueryFilters,
) -> Vec<MetadataSearchCandidate> {
    cands.sort_by(|a, b| {
        b.confidence
            .total_cmp(&a.confidence)
            .then_with(|| b.cover_url.is_some().cmp(&a.cover_url.is_some()))
    });

    let mut seen = HashSet::new();
    cands.retain(|c| seen.insert((c.provider.clone(), c.provider_id.clone())));

    if !filters.is_empty() {
        cands.retain(|c| filters.matches_candidate(c));
    }

    if cands.iter().any(|c| c.confidence >= 0.25) {
        cands.retain(|c| c.confidence >= 0.25);
        cands.truncate(15);
    } else {
        cands.truncate(5);
    }
    cands
}

/// Filters, deduplicates, and ranks interactive Fix Match candidates.
/// Hides low-confidence noise (< 25%) whenever at least one candidate scores >= 25%.
pub fn filter_search_candidates(cands: Vec<MetadataSearchCandidate>) -> Vec<MetadataSearchCandidate> {
    filter_search_candidates_with_filters(cands, &SearchQueryFilters::default())
}

/// Interactive Playnite-style search across all keyless metadata providers for Fix Match UI.
/// Supports inline `#year:`, `#tag:`, `#provider:`, `#dev:`, `#pub:`, and `#id:` filters.
pub fn search_metadata_candidates(
    query: &str,
    _store_hint: Option<StoreKind>,
) -> Result<Vec<MetadataSearchCandidate>> {
    let parsed = parse_search_query(query);
    let trimmed = parsed.text_query.trim();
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

    let mask = parsed.filters.provider_mask();
    let (steam_enrich_limit, steam_enrich_min_conf) = if parsed.filters.is_empty() {
        (6, 0.45)
    } else {
        (12, 0.25)
    };

    let mut cands = collect_provider_candidates_with_providers(
        &client,
        search_q,
        trimmed,
        mask,
        false,
        steam_enrich_limit,
        steam_enrich_min_conf,
    );
    if !cands
        .iter()
        .any(|candidate| candidate.confidence >= MIN_MATCH_CONFIDENCE && parsed.filters.matches_candidate(candidate))
    {
        for fallback_query in generate_fuzzy_fallback_queries(trimmed).into_iter().take(3) {
            let mut fallback_candidates = collect_provider_candidates_with_providers(
                &client,
                &fallback_query,
                trimmed,
                mask,
                false,
                steam_enrich_limit,
                steam_enrich_min_conf,
            );
            let found_confident_match = fallback_candidates.iter().any(|candidate| {
                candidate.confidence >= MIN_MATCH_CONFIDENCE
                    && parsed.filters.matches_candidate(candidate)
            });
            cands.append(&mut fallback_candidates);
            if found_confident_match {
                break;
            }
        }
    }

    if let Some(year) = parsed.filters.exact_year() {
        if !cands.iter().any(|c| parsed.filters.matches_candidate(c)) {
            let year_query = format!("{search_q} {year}");
            let mut year_candidates = collect_provider_candidates_with_providers(
                &client,
                &year_query,
                trimmed,
                mask,
                false,
                steam_enrich_limit,
                steam_enrich_min_conf,
            );
            cands.append(&mut year_candidates);
        }
    }

    Ok(filter_search_candidates_with_filters(cands, &parsed.filters))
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
        } else if matches!(candidate.provider.as_str(), "pcgamingwiki" | "lutris") {
            if let Some(steam_id) = candidate.provider_id.strip_prefix("steam:") {
                enrich_steam_appid_exact(
                    &client,
                    steam_id,
                    &mut meta,
                    &asset_dir,
                    &mut banner_fallback,
                );
            } else if let Some(gog_id) = candidate.provider_id.strip_prefix("gog:") {
                if let Some(gog_cand) = fetch_gog_product_by_id(&client, gog_id) {
                    apply_candidate_fields(
                        &mut meta,
                        &gog_cand,
                        Some(&client),
                        &asset_dir,
                        &mut banner_fallback,
                        true,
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
        if meta.cover_path.is_none() {
            meta.cover_aspect = None;
            meta.cover_width = None;
            meta.cover_height = None;
        }
        if !is_metadata_complete(&meta) {
            let mut notes = Vec::new();
            let default_policy = MetadataFieldSources::default();
            let ctx = CrossLibraryEnrichCtx {
                client: &client,
                raw_title: &meta.title.clone(),
                min_confidence: 0.85,
                include_steam: candidate.provider != "steam",
                native_store: StoreKind::Manual,
                policy: &default_policy,
            };
            let _ = enrich_missing_fields_cross_library(&ctx, &mut meta, &asset_dir, &mut banner_fallback, &mut notes);
        }
        commit_banner_fallback_if_needed(&mut meta, banner_fallback, &asset_dir);
    }

    Ok(meta)
}

/// Resolves complete rich metadata & artwork using default source selection rules.
pub fn resolve_game_metadata(
    input: &MetadataResolveInput,
    cache_root: &Path,
    existing: Option<&GameRichMetadata>,
) -> Result<GameRichMetadata> {
    resolve_game_metadata_with_policy(
        input,
        cache_root,
        existing,
        &MetadataFieldSources::default(),
    )
}

/// Resolves complete rich metadata & artwork using an explicit `MetadataFieldSources` policy.
/// Network errors degrade gracefully so offline launches always preserve Tier 1 / partial results.
pub fn resolve_game_metadata_with_policy(
    input: &MetadataResolveInput,
    cache_root: &Path,
    existing: Option<&GameRichMetadata>,
    policy: &MetadataFieldSources,
) -> Result<GameRichMetadata> {
    let game_key = metadata_game_key(input.store, &input.store_app_id);
    let asset_dir = cache_root
        .join("artwork_cache")
        .join(sanitize_cache_dir_name(&game_key));
    let mut notes = Vec::new();
    resolve_via_unified_pipeline(input, &asset_dir, existing, policy, &mut notes)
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
    let meta = resolve_via_unified_pipeline(
        &input,
        &asset_dir,
        None,
        &MetadataFieldSources::default(),
        &mut notes,
    )?;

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
    harvest_game_media_gallery_for_kind(input, cache_root, existing, None)
}

pub fn harvest_game_media_gallery_for_kind(
    input: &MetadataResolveInput,
    cache_root: &Path,
    existing: Option<&GameRichMetadata>,
    preferred_kind: Option<MediaAssetKind>,
) -> Result<Vec<MediaAssetOption>> {
    use super::artwork_io::merge_gallery_asset_unlimited as merge_gallery_asset;
    let game_key = metadata_game_key(input.store, &input.store_app_id);
    let asset_dir = cache_root
        .join("artwork_cache")
        .join(sanitize_cache_dir_name(&game_key));
    fs::create_dir_all(&asset_dir)?;

    let mut gallery: Vec<MediaAssetOption> = Vec::new();
    if let Some(ex) = existing {
        for (idx, p_opt, kind, label) in [
            (
                "cached-cover",
                ex.cover_path.as_ref(),
                MediaAssetKind::Cover,
                "Cached Cover",
            ),
            (
                "cached-hero",
                ex.hero_path.as_ref(),
                MediaAssetKind::Hero,
                "Cached Hero",
            ),
            (
                "cached-logo",
                ex.logo_path.as_ref(),
                MediaAssetKind::Logo,
                "Cached Logo",
            ),
            (
                "cached-icon",
                ex.icon_path.as_ref(),
                MediaAssetKind::Icon,
                "Cached Icon",
            ),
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
            && input
                .store_app_id
                .trim()
                .chars()
                .all(|c| c.is_ascii_digit())
        {
            let appid = input.store_app_id.trim();
            let browse_map = fetch_steam_store_browse_items(&client, &[appid]);
            if let Some(b) = browse_map.get(appid) {
                if let Some(ref t) = b.title {
                    search_title = t.clone();
                }
                for (idx, u) in b.cover_portrait_urls.iter().enumerate() {
                    merge_gallery_asset(
                        &mut gallery,
                        MediaAssetOption {
                            id: format!("steam-{appid}-browse-cover-{idx}"),
                            kind: MediaAssetKind::Cover,
                            provider: "steam".to_owned(),
                            label: if idx == 0 {
                                "Steam Poster 2x".to_owned()
                            } else {
                                "Steam Poster".to_owned()
                            },
                            url: Some(u.clone()),
                            local_path: None,
                            width: Some(600),
                            height: Some(900),
                        },
                    );
                }
                for (idx, u) in b.hero_urls.iter().enumerate() {
                    merge_gallery_asset(
                        &mut gallery,
                        MediaAssetOption {
                            id: format!("steam-{appid}-browse-hero-{idx}"),
                            kind: MediaAssetKind::Hero,
                            provider: "steam".to_owned(),
                            label: if idx == 0 {
                                "Steam Hero 2x".to_owned()
                            } else {
                                "Steam Hero".to_owned()
                            },
                            url: Some(u.clone()),
                            local_path: None,
                            width: None,
                            height: None,
                        },
                    );
                }
                for (idx, u) in b.banner_urls.iter().take(2).enumerate() {
                    merge_gallery_asset(
                        &mut gallery,
                        MediaAssetOption {
                            id: format!("steam-{appid}-browse-banner-{idx}"),
                            kind: MediaAssetKind::Hero,
                            provider: "steam".to_owned(),
                            label: "Steam Header Banner".to_owned(),
                            url: Some(u.clone()),
                            local_path: None,
                            width: None,
                            height: None,
                        },
                    );
                }
                for (idx, bg) in b.background_urls.iter().enumerate() {
                    merge_gallery_asset(
                        &mut gallery,
                        MediaAssetOption {
                            id: format!("steam-{appid}-browse-bg-{idx}"),
                            kind: MediaAssetKind::Background,
                            provider: "steam".to_owned(),
                            label: "Steam Key Art Background".to_owned(),
                            url: Some(bg.clone()),
                            local_path: None,
                            width: None,
                            height: None,
                        },
                    );
                }
                if let Some(ref ic) = b.icon_url {
                    merge_gallery_asset(
                        &mut gallery,
                        MediaAssetOption {
                            id: format!("steam-{appid}-icon"),
                            kind: MediaAssetKind::Icon,
                            provider: "steam".to_owned(),
                            label: "Steam App Icon".to_owned(),
                            url: Some(ic.clone()),
                            local_path: None,
                            width: None,
                            height: None,
                        },
                    );
                }
            } else {
                let mut cdn_assets = Vec::new();
                push_steam_cdn_gallery(&mut cdn_assets, appid);
                for item in cdn_assets {
                    merge_gallery_asset(&mut gallery, item);
                }
            }
            if let Some(cmd) = fetch_steamcmd_library_assets(&client, appid) {
                for (idx, u) in cmd.logo_urls.into_iter().enumerate() {
                    merge_gallery_asset(
                        &mut gallery,
                        MediaAssetOption {
                            id: format!("steam-{appid}-cmd-logo-{idx}"),
                            kind: MediaAssetKind::Logo,
                            provider: "steam".to_owned(),
                            label: "Steam Transparent Logo".to_owned(),
                            url: Some(u),
                            local_path: None,
                            width: None,
                            height: None,
                        },
                    );
                }
            }
            let details_url =
                format!("https://store.steampowered.com/api/appdetails?appids={appid}&l=english");
            if let Some(body) = client
                .get(&details_url)
                .send()
                .ok()
                .and_then(|r| r.text().ok())
            {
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
            if cands.is_empty() {
                for fallback_query in generate_fuzzy_fallback_queries(&search_title)
                    .into_iter()
                    .take(3)
                {
                    let mut fallback_cands = collect_provider_candidates_scored(
                        &client,
                        &fallback_query,
                        &search_title,
                        true,
                        false,
                    );
                    fallback_cands.retain(|c| c.confidence >= 0.85);
                    cands.extend(fallback_cands);
                    if !cands.is_empty() {
                        break;
                    }
                }
            }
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
                    if let Some(body) = client
                        .get(&details_url)
                        .send()
                        .ok()
                        .and_then(|r| r.text().ok())
                    {
                        if let Some(details) = parse_steam_appdetails_json(&body, &cand.provider_id)
                        {
                            for (idx, ss_url) in details.screenshots.into_iter().enumerate()
                            {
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
                        let mut endpoints = [
                            ("grids", MediaAssetKind::Cover, "SteamGridDB Cover"),
                            ("heroes", MediaAssetKind::Hero, "SteamGridDB Hero"),
                            ("logos", MediaAssetKind::Logo, "SteamGridDB Logo"),
                            ("icons", MediaAssetKind::Icon, "SteamGridDB Icon"),
                        ];
                        endpoints.sort_by_key(|(_, kind, _)| Some(*kind) != preferred_kind);
                        for (ep, kind, label_prefix) in endpoints {
                            let url = format!("https://www.steamgriddb.com/api/v2/{ep}/game/{sg_id}");
                            if let Some(json) = client
                                .get(&url)
                                .bearer_auth(&api_key)
                                .send()
                                .ok()
                                .filter(|r| r.status().is_success())
                                .and_then(|r| r.text().ok())
                            {
                                let limit = if Some(kind) == preferred_kind { 50 } else { 4 };
                                for (idx, (asset_u, w, h)) in parse_steamgriddb_asset_urls(&json, limit)
                                    .into_iter()
                                    .enumerate()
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
