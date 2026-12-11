use super::artwork_io::{
    commit_banner_fallback_if_needed, save_uploaded_media_asset, try_set_cover_from_candidate,
};
use super::types::DownloadedCoverCandidate;
use super::*;
use crate::model::{
    CoverAspect, GameRichMetadata, MetadataSearchCandidate, StoreKind,
    CURRENT_METADATA_SCHEMA_VERSION,
};
use chrono::Utc;
use std::fs;
use std::path::PathBuf;
use tempfile::tempdir;

#[test]
fn gallery_harvest_merge_does_not_let_one_category_exclude_another() {
    use super::artwork_io::merge_gallery_asset_unlimited;
    use crate::model::{MediaAssetKind, MediaAssetOption};

    let mut gallery = Vec::new();
    for index in 0..50 {
        merge_gallery_asset_unlimited(&mut gallery, MediaAssetOption {
            id: index.to_string(),
            kind: MediaAssetKind::Screenshot,
            provider: "test".into(),
            label: "screenshot".into(),
            url: Some(format!("https://example.test/{index}")),
            local_path: None,
            width: None,
            height: None,
        });
    }
    let cover = MediaAssetOption {
        id: "cover".into(),
        kind: MediaAssetKind::Cover,
        provider: "test".into(),
        label: "cover".into(),
        url: Some("https://example.test/cover".into()),
        local_path: None,
        width: None,
        height: None,
    };
    merge_gallery_asset_unlimited(&mut gallery, cover.clone());
    merge_gallery_asset_unlimited(&mut gallery, cover);
    assert_eq!(gallery.len(), 51);
    assert!(gallery.iter().any(|asset| asset.kind == MediaAssetKind::Cover));
}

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
fn generates_low_noise_fuzzy_queries_from_acronym_titles() {
    let queries = generate_fuzzy_fallback_queries("TWD The Telltale Definitive Series");
    assert!(queries.contains(&"The Telltale Definitive Series".to_owned()));

    let lowercase = generate_fuzzy_fallback_queries("twd The Telltale Definitive Series");
    assert!(lowercase.contains(&"The Telltale Definitive Series".to_owned()));

    assert!(generate_fuzzy_fallback_queries("AB 24").is_empty());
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
    assert_eq!(
        parse_steam_storesearch_appid(unrelated, "Nebula Drift"),
        None
    );
}

#[test]
fn steam_exact_id_falls_back_to_same_appid_header_on_404_never_cross_store() {
    let fallback_header =
        "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/730/header.jpg";
    let selected = select_steam_exact_id_cover_url("730", &[fallback_header.to_owned()], |url| {
        url.ends_with("/apps/730/header.jpg")
    });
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
    assert_eq!(classify_cover_aspect(160, 90), CoverAspect::Landscape);
    assert!(!is_preferred_portrait(160, 90));

    assert_eq!(
        inspect_image_dimensions_bytes(&portrait_bytes),
        Some((60, 90))
    );
    assert_eq!(classify_cover_aspect(60, 90), CoverAspect::Portrait);
    assert!(is_preferred_portrait(60, 90));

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
        source_url: None,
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
        source_url: None,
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

    let mut fallback_only_meta = GameRichMetadata {
        cover_path: None,
        cover_aspect: None,
        cover_width: None,
        cover_height: None,
        ..meta
    };
    commit_banner_fallback_if_needed(&mut fallback_only_meta, fallback, &asset_dir);
    assert_eq!(
        fallback_only_meta.cover_aspect,
        Some(CoverAspect::Landscape)
    );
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
        .write_to(
            &mut std::io::Cursor::new(&mut png_bytes),
            image::ImageFormat::Png,
        )
        .unwrap();

    let saved =
        save_uploaded_media_asset("steam:620", "custom_art.png", &png_bytes, dir.path()).unwrap();
    assert!(saved.is_file());
    assert!(saved.to_string_lossy().contains("upload_"));
    assert!(
        save_uploaded_media_asset("steam:620", "bad.png", b"not-an-image", dir.path()).is_err()
    );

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

#[test]
fn generates_generic_search_queries_and_parses_hashed_steam_browse_and_steamcmd() {
    let queries =
        generate_search_queries("Solaris Chronicles II: Distant Echoes™ (Deluxe Edition)");
    assert_eq!(queries[0], "Solaris Chronicles II: Distant Echoes");
    assert!(queries.contains(&"Solaris Chronicles 2: Distant Echoes".to_owned()));
    assert!(queries.contains(&"Solaris Chronicles II".to_owned()));

    let browse_json = r#"{
        "response": {
            "store_items": [{
                "appid": 4080220,
                "name": "Sample Sports 27",
                "basic_info": {
                    "short_description": "Play the <b>world</b> game.",
                    "developers": [{"name": "Studio North"}],
                    "publishers": [{"name": "Global Pub"}],
                    "franchises": [{"name": "Sample Sports"}]
                },
                "release": { "steam_release_date": 1790208000 },
                "assets": {
                    "asset_url_format": "steam/apps/4080220/${FILENAME}?t=123",
                    "library_capsule": "abc123/library_capsule.jpg",
                    "library_capsule_2x": "abc123/library_capsule_2x.jpg",
                    "library_hero_2x": "def456/library_hero_2x.jpg",
                    "header": "ghi789/header.jpg",
                    "community_icon": "iconhash1"
                }
            }]
        }
    }"#;
    let parsed = parse_steam_store_browse_json(browse_json);
    assert_eq!(parsed.len(), 1);
    let (id, assets) = &parsed[0];
    assert_eq!(id, "4080220");
    assert_eq!(assets.franchise.as_deref(), Some("Sample Sports"));
    assert_eq!(assets.developer.as_deref(), Some("Studio North"));
    assert_eq!(assets.publisher.as_deref(), Some("Global Pub"));
    assert_eq!(assets.description.as_deref(), Some("Play the world game."));
    assert!(assets.cover_portrait_urls[0].contains("abc123/library_capsule_2x.jpg?t=123"));
    assert!(assets.hero_urls[0].contains("def456/library_hero_2x.jpg?t=123"));
    assert!(assets
        .icon_url
        .as_deref()
        .unwrap()
        .contains("iconhash1.jpg"));

    let cmd_json = r#"{
        "data": {
            "4080220": {
                "common": {
                    "icon": "iconhash1",
                    "library_assets_full": {
                        "library_logo": {
                            "image": { "english": "logohash/logo.png" },
                            "image2x": { "english": "logohash/logo_2x.png" }
                        }
                    }
                }
            }
        }
    }"#;
    let cmd = parse_steamcmd_info_json(cmd_json, "4080220").unwrap();
    assert!(cmd.logo_urls[0].contains("logohash/logo_2x.png"));
    assert!(cmd.logo_urls[1].contains("logohash/logo.png"));
    assert!(cmd.icon_url.as_deref().unwrap().contains("iconhash1.jpg"));
}

#[test]
fn parses_epic_lowercase_media_lutris_provider_games_and_pcgw_infobox() {
    let epic_json = r#"{
        "data": {"Catalog": {"searchStore": {"elements": [{
            "title": "Sample Football 27",
            "id": "e6a2",
            "namespace": "ns27",
            "effectiveDate": "2026-09-24T00:00:00Z",
            "seller": {"name": "EA"},
            "tags": [{"name": "Windows"}, {"name": "Sports"}, {"name": "Simulation"}],
            "keyImages": [
                {"type": "OfferImageTall", "url": "https://cdn.example/tall.jpg"},
                {"type": "OfferImageWide", "url": "https://cdn.example/wide.jpg"},
                {"type": "featuredMedia", "url": "https://cdn.example/feat.jpg"}
            ]
        }]}}}
    }"#;
    let epic = parse_epic_graphql_json(epic_json, "Sample Football 27", None);
    assert_eq!(epic.len(), 1);
    assert_eq!(epic[0].genres, vec!["Sports", "Simulation"]);
    assert_eq!(
        epic[0].extra_assets[2].kind,
        crate::model::MediaAssetKind::Hero
    );

    let lutris_json = r#"{
        "results": [{
            "id": 9001,
            "name": "Orbital Quest",
            "year": 2024,
            "banner_url": "https://lutris.net/banners/orbital.jpg",
            "coverart": "https://lutris.net/covers/orbital.jpg",
            "provider_games": [
                {"service": "steam", "slug": "554433"}
            ]
        }]
    }"#;
    let lutris = parse_lutris_search_json(lutris_json, "Orbital Quest");
    assert_eq!(lutris.len(), 1);
    assert_eq!(lutris[0].provider_id, "steam:554433");
    assert_eq!(
        lutris[0].hero_url.as_deref(),
        Some("https://lutris.net/banners/orbital.jpg")
    );

    let wikitext = r#"{{Infobox game
|developers = [[Studio Alpha]]
|publishers = [[Pub Beta]]
|released = {{Released|2025|May|15}}
|genres = [[Action]], [[First-person shooter]]
|steam appid = 3017860
|gogcom id = 1499999
}}"#;
    let pcgw =
        parse_pcgamingwiki_wikitext_infobox("Doom: The Dark Ages", wikitext, "DOOM: The Dark Ages")
            .unwrap();
    assert_eq!(pcgw.provider_id, "steam:3017860");
    assert_eq!(pcgw.developer.as_deref(), Some("Studio Alpha"));
    assert_eq!(pcgw.publisher.as_deref(), Some("Pub Beta"));
    assert_eq!(pcgw.release_year.as_deref(), Some("2025"));
    assert_eq!(pcgw.genres, vec!["Action", "First-person shooter"]);
}

#[test]
fn filter_search_candidates_with_filters_retains_year_and_tags_beyond_top_15() {
    let mut cands = Vec::new();
    for idx in 0..18 {
        cands.push(crate::model::MetadataSearchCandidate {
            provider: "steam".to_owned(),
            provider_id: format!("100{idx}"),
            title: "Sonic the Hedgehog".to_owned(),
            release_year: Some("1991".to_owned()),
            developer: Some("Sonic Team".to_owned()),
            publisher: Some("SEGA".to_owned()),
            description: None,
            genres: vec!["Action".to_owned(), "2D Platformer".to_owned()],
            cover_url: None,
            preview_url: None,
            hero_url: None,
            logo_url: None,
            extra_assets: Vec::new(),
            confidence: 0.99 - (idx as f64) * 0.01,
        });
    }
    // Lower confidence 2006 entry placed past position 15 before filtering
    cands.push(crate::model::MetadataSearchCandidate {
        provider: "lutris".to_owned(),
        provider_id: "190927".to_owned(),
        title: "Sonic the Hedgehog".to_owned(),
        release_year: Some("2006".to_owned()),
        developer: Some("Sonic Team".to_owned()),
        publisher: Some("SEGA".to_owned()),
        description: None,
        genres: vec!["Action".to_owned(), "Platformer".to_owned()],
        cover_url: None,
        preview_url: None,
        hero_url: None,
        logo_url: None,
        extra_assets: Vec::new(),
        confidence: 0.72,
    });

    let parsed_year = parse_search_query("Sonic the Hedgehog #year:2006");
    let year_hits = filter_search_candidates_with_filters(cands.clone(), &parsed_year.filters);
    assert_eq!(year_hits.len(), 1);
    assert_eq!(year_hits[0].provider, "lutris");
    assert_eq!(year_hits[0].provider_id, "190927");

    let parsed_combo = parse_search_query(
        r#"Sonic #tag:platformer #provider:lutris #dev:"Sonic Team" #pub:sega #id:190927"#,
    );
    let combo_hits = filter_search_candidates_with_filters(cands, &parsed_combo.filters);
    assert_eq!(combo_hits.len(), 1);
    assert_eq!(combo_hits[0].release_year.as_deref(), Some("2006"));
}

#[test]
fn cache_remote_media_asset_streams_chunked_png_past_chunk_timeout() {
    use std::io::{Cursor, Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    let img = image::RgbaImage::from_fn(96, 96, |x, y| {
        image::Rgba([
            ((x * 7 + y) % 255) as u8,
            ((x + y * 5) % 255) as u8,
            ((x ^ y) % 255) as u8,
            255,
        ])
    });
    let mut png_bytes = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .unwrap();
    assert!(png_bytes.len() >= 512);

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/shot.png?t=123", listener.local_addr().unwrap());
    let payload = png_bytes.clone();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut req_buf = Vec::new();
        let mut byte = [0];
        while !req_buf.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).unwrap();
            req_buf.push(byte[0]);
        }
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            payload.len()
        )
        .unwrap();
        stream.flush().unwrap();
        for chunk in payload.chunks((payload.len() / 4).max(1)) {
            std::thread::sleep(Duration::from_millis(120));
            stream.write_all(chunk).unwrap();
            stream.flush().unwrap();
        }
    });

    let dir = tempdir().unwrap();
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_millis(250))
        .build()
        .unwrap();
    let saved = cache_remote_media_asset_with_client(
        &client,
        "steam:1086940",
        &url,
        "console_screenshot",
        dir.path(),
    )
    .unwrap();
    server.join().unwrap();
    assert!(saved.is_file());
    assert_eq!(fs::read(&saved).unwrap(), png_bytes);
    assert_eq!(lookup_cached_artwork_url(&saved).as_deref(), Some(url.as_str()));
}

#[test]
fn cache_remote_media_asset_reports_http_and_invalid_image_errors_without_invalid_path() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let url_404 = format!("http://{addr}/missing.jpg");
    let url_bad_img = format!("http://{addr}/not_image.jpg");
    let server = std::thread::spawn(move || {
        for attempt in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req_buf = Vec::new();
            let mut byte = [0];
            while !req_buf.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).unwrap();
                req_buf.push(byte[0]);
            }
            if attempt == 0 {
                write!(
                    stream,
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
                .unwrap();
            } else {
                let garbage = vec![b'x'; 1024];
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    garbage.len()
                )
                .unwrap();
                stream.write_all(&garbage).unwrap();
            }
        }
    });

    let dir = tempdir().unwrap();
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();

    let err_404 = cache_remote_media_asset_with_client(
        &client,
        "steam:1",
        &url_404,
        "console_screenshot",
        dir.path(),
    )
    .unwrap_err();
    assert!(
        matches!(&err_404, crate::ColdShelfError::Http(msg) if msg.contains("404")),
        "unexpected error variant: {err_404:?}"
    );

    let err_bad = cache_remote_media_asset_with_client(
        &client,
        "steam:1",
        &url_bad_img,
        "console_screenshot",
        dir.path(),
    )
    .unwrap_err();
    server.join().unwrap();
    assert!(
        matches!(&err_bad, crate::ColdShelfError::Http(msg) if msg.contains("not a supported image")),
        "unexpected error variant: {err_bad:?}"
    );
}
