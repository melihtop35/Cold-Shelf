use super::*;
use crate::model::{
    CoverAspect, GameEntry, GameRichMetadata, MediaAssetOption, OwnedCloudGame, Platform,
    ShelfArchiveRecord, StoreKind, CURRENT_METADATA_SCHEMA_VERSION,
};
use crate::print_studio::{BoxArtTemplate, SavedPrintDesign};
use chrono::Utc;
use std::path::PathBuf;
use tempfile::tempdir;

#[test]
fn offline_play_reports_are_scoped_to_archive_and_location_and_survive_snapshot() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("catalog.sqlite");
    let catalog = ColdShelfCatalog::open(&path).unwrap();
    let at = chrono::DateTime::from_timestamp(1_700_000_000, 0).unwrap();
    catalog.record_offline_play_attestation("copy-a", "one", at).unwrap();
    assert_eq!(catalog.last_offline_play_attestation("copy-a", "one").unwrap(), Some(at.to_rfc3339()));
    assert_eq!(catalog.last_offline_play_attestation("copy-b", "one").unwrap(), None);
    assert_eq!(catalog.last_offline_play_attestation("copy-a", "two").unwrap(), None);
    let snapshot = dir.path().join("snapshot.sqlite");
    catalog.snapshot_to(&snapshot).unwrap();
    ColdShelfCatalog::snapshot_personal_artwork_references(&snapshot).unwrap();
    let backup = ColdShelfCatalog::open(&snapshot).unwrap();
    assert_eq!(backup.last_offline_play_attestation("copy-a", "one").unwrap(), Some(at.to_rfc3339()));
    catalog.clear_offline_play_attestation("copy-a", "one").unwrap();
    assert_eq!(catalog.last_offline_play_attestation("copy-a", "one").unwrap(), None);
}

#[test]
fn remembered_locations_are_scoped_and_can_be_forgotten_without_deleting_files() {
    let dir = tempdir().unwrap();
    let catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
    let file = dir.path().join("archive-marker");
    std::fs::write(&file, b"keep").unwrap();
    let location = file.to_str().unwrap();
    catalog.remember_archive_location(location, "one").unwrap();
    catalog.remember_archive_location(location, "one").unwrap();
    catalog.remember_archive_location(location, "two").unwrap();
    assert_eq!(catalog.remembered_archive_locations("one").unwrap(), vec![location]);
    let snapshot = dir.path().join("snapshot.sqlite");
    catalog.snapshot_to(&snapshot).unwrap();
    ColdShelfCatalog::snapshot_personal_artwork_references(&snapshot).unwrap();
    let backup = ColdShelfCatalog::open(&snapshot).unwrap();
    assert_eq!(backup.remembered_archive_locations("one").unwrap(), vec![location]);
    catalog.forget_archive_location(location, "one").unwrap();
    assert!(catalog.remembered_archive_locations("one").unwrap().is_empty());
    assert_eq!(catalog.remembered_archive_locations("two").unwrap(), vec![location]);
    assert_eq!(std::fs::read(file).unwrap(), b"keep");
}

#[test]
fn verification_history_is_persistent_and_scoped_to_archive_and_location() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("catalog.sqlite");
    let catalog = ColdShelfCatalog::open(&path).unwrap();
    let older = chrono::DateTime::from_timestamp(1_700_000_000, 0).unwrap();
    let newer = chrono::DateTime::from_timestamp(1_700_000_100, 0).unwrap();
    catalog.record_archive_verification("copy-a", "archive", newer).unwrap();
    catalog.record_archive_verification("copy-a", "archive", older).unwrap();
    assert_eq!(catalog.last_archive_verification("copy-a", "archive").unwrap(), Some(newer.to_rfc3339()));
    assert_eq!(catalog.last_archive_verification("copy-b", "archive").unwrap(), None);
    assert_eq!(catalog.last_archive_verification("copy-a", "other").unwrap(), None);
    let snapshot = dir.path().join("snapshot.sqlite");
    catalog.snapshot_to(&snapshot).unwrap();
    ColdShelfCatalog::snapshot_personal_artwork_references(&snapshot).unwrap();
    drop(catalog);
    let reopened = ColdShelfCatalog::open(&path).unwrap();
    assert_eq!(reopened.last_archive_verification("copy-a", "archive").unwrap(), Some(newer.to_rfc3339()));
}

#[test]
fn verification_history_fallback_matches_verbatim_and_stored_paths_for_same_archive_only() {
    let dir = tempdir().unwrap();
    let catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
    let ts = chrono::DateTime::from_timestamp(1_700_000_200, 0).unwrap();
    let canonical_style = r"\\?\E:\Shelf\MyGame_v1\";
    catalog
        .record_archive_verification(canonical_style, "archive-1", ts)
        .unwrap();

    assert_eq!(
        catalog
            .last_archive_verification_fallback(r"E:\Shelf\MyGame_v1", "archive-1")
            .unwrap(),
        Some(ts.to_rfc3339())
    );
    assert_eq!(
        catalog
            .last_archive_verification_fallback(r"E:\Shelf\OtherCopy", "archive-1")
            .unwrap(),
        None
    );
    assert_eq!(
        catalog
            .last_archive_verification_fallback(r"E:\Shelf\MyGame_v1", "archive-other")
            .unwrap(),
        None
    );
}

#[cfg(windows)]
#[test]
fn verification_history_fallback_resolves_windows_junction_for_online_and_offline_archives() {
    let dir = tempdir().unwrap();
    let real = dir.path().join("real");
    let alias = dir.path().join("alias");
    std::fs::create_dir(&real).unwrap();
    let output = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&alias)
        .arg(&real)
        .output()
        .unwrap();
    assert!(output.status.success(), "mklink failed: {output:?}");

    let archive = alias.join("archive");
    std::fs::create_dir(&archive).unwrap();
    let canonical = std::fs::canonicalize(&archive).unwrap();
    let catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
    let older = chrono::DateTime::from_timestamp(1_700_000_100, 0).unwrap();
    let newer = chrono::DateTime::from_timestamp(1_700_000_200, 0).unwrap();
    let archive_path = archive.to_str().unwrap();
    catalog.record_archive_verification(canonical.to_str().unwrap(), "archive", newer).unwrap();

    assert_eq!(
        catalog.last_archive_verification_fallback(archive_path, "archive").unwrap(),
        Some(newer.to_rfc3339())
    );
    std::fs::rename(&archive, alias.join("removed")).unwrap();
    assert_eq!(
        catalog.last_archive_verification_fallback(archive_path, "archive").unwrap(),
        Some(newer.to_rfc3339())
    );
    catalog.record_archive_verification(archive_path, "archive", older).unwrap();
    assert_eq!(
        catalog.last_archive_verification_fallback(archive_path, "archive").unwrap(),
        Some(newer.to_rfc3339())
    );
    assert_eq!(
        catalog.last_archive_verification_fallback(alias.join("other").to_str().unwrap(), "archive").unwrap(),
        None
    );
    assert_eq!(
        catalog.last_archive_verification_fallback(archive_path, "different").unwrap(),
        None
    );
}

#[test]
fn verification_history_fallback_matches_verbatim_unc_without_matching_other_locations() {
    let dir = tempdir().unwrap();
    let catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
    let ts = chrono::DateTime::from_timestamp(1_700_000_200, 0).unwrap();
    catalog
        .record_archive_verification(r"\\?\UNC\server\share\archive", "archive", ts)
        .unwrap();
    assert_eq!(
        catalog.last_archive_verification_fallback(r"\\server\share\archive", "archive").unwrap(),
        Some(ts.to_rfc3339())
    );
    assert_eq!(
        catalog.last_archive_verification_fallback(r"server\share\archive", "archive").unwrap(),
        None
    );
}

#[test]
fn xbox_identity_provenance_is_replaced_and_catalog_ids_are_not_guessed() {
    use crate::accounts::xbox::XboxPackageIdentity;
    let dir = tempdir().unwrap();
    let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
    let game = OwnedCloudGame {
        store: StoreKind::Xbox, store_app_id: "123".into(), title: "Example".into(), platform: Platform::Windows,
    };
    let identity = XboxPackageIdentity { store_app_id: "123".into(), package_family_name: "Studio.Game_pub".into() };
    catalog.replace_xbox_owned_games(std::slice::from_ref(&game), Some(std::slice::from_ref(&identity))).unwrap();
    assert_eq!(catalog.get_xbox_package_identity("123").unwrap(), Some(("Example".into(), "Studio.Game_pub".into())));
    catalog.replace_xbox_owned_games(std::slice::from_ref(&game), None).unwrap();
    assert!(catalog.get_xbox_package_identity("123").unwrap().is_some());
    catalog.replace_xbox_owned_games(std::slice::from_ref(&game), Some(&[identity.clone(), XboxPackageIdentity { package_family_name: "Other.Game_pub".into(), ..identity }])).unwrap();
    assert_eq!(catalog.get_xbox_package_identity("123").unwrap(), None);
    catalog.replace_game_pass_catalog(&[OwnedCloudGame { store_app_id: "9AAAA1111BBB".into(), ..game.clone() }]).unwrap();
    assert_eq!(catalog.xbox_catalog_product_id("9AAAA1111BBB").unwrap(), Some("9AAAA1111BBB".into()));
    assert_eq!(catalog.xbox_catalog_product_id("123").unwrap(), None);
    catalog.clear_owned_games(StoreKind::Xbox).unwrap();
    assert_eq!(catalog.get_xbox_package_identity("123").unwrap(), None);
}

#[test]
fn epic_targets_are_replaced_atomically_with_the_owned_library() {
    use crate::accounts::epic::EpicLaunchTarget;
    let dir = tempdir().unwrap();
    let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
    let game = OwnedCloudGame {
        store: StoreKind::Epic,
        store_app_id: "app".into(),
        title: "Test".into(),
        platform: Platform::Windows,
    };
    let target = EpicLaunchTarget {
        store_app_id: "app".into(),
        namespace: "ns".into(),
        catalog_item_id: "catalog".into(),
        artifact_id: "artifact".into(),
    };
    catalog.replace_epic_owned_games(std::slice::from_ref(&game), std::slice::from_ref(&target)).unwrap();
    assert_eq!(catalog.get_epic_launch_target("app").unwrap(), Some(target.clone()));
    assert!(catalog.replace_epic_owned_games(&[game], &[target.clone(), target.clone()]).is_err());
    assert_eq!(catalog.get_epic_launch_target("app").unwrap(), Some(target));
    catalog.clear_owned_games(StoreKind::Epic).unwrap();
    assert_eq!(catalog.get_epic_launch_target("app").unwrap(), None);
}

#[test]
fn game_pass_catalog_is_separate_from_owned_games_and_can_be_refreshed() {
    let dir = tempdir().unwrap();
    let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
    let game = |id: &str| OwnedCloudGame {
        store: StoreKind::Xbox,
        store_app_id: id.to_owned(),
        title: id.to_owned(),
        platform: Platform::Windows,
    };
    catalog
        .replace_owned_games(StoreKind::Xbox, &[game("owned")])
        .unwrap();
    catalog
        .replace_game_pass_catalog(&[game("owned"), game("catalog-only")])
        .unwrap();
    let library = catalog.build_unified_library(&[]).unwrap();
    let owned = library.iter().find(|g| g.store_app_id == "owned").unwrap();
    assert!(owned.status.owned_cloud_only && owned.game_pass_catalog == Some(true));
    let catalog_only = library
        .iter()
        .find(|g| g.store_app_id == "catalog-only")
        .unwrap();
    assert!(!catalog_only.status.owned_cloud_only && catalog_only.game_pass_catalog == Some(true));
    assert_eq!(catalog.list_owned_games().unwrap().len(), 1);

    catalog.replace_game_pass_catalog(&[game("new")]).unwrap();
    let library = catalog.build_unified_library(&[]).unwrap();
    assert!(library.iter().all(|g| g.store_app_id != "catalog-only"));
    assert_eq!(
        library
            .iter()
            .find(|g| g.store_app_id == "owned")
            .unwrap()
            .game_pass_catalog,
        None
    );
    assert_eq!(
        library
            .iter()
            .find(|g| g.store_app_id == "new")
            .unwrap()
            .game_pass_catalog,
        Some(true)
    );

    let without_game_pass = catalog
        .build_unified_library_with_game_pass(&[], false)
        .unwrap();
    assert!(without_game_pass.iter().all(|g| g.store_app_id != "new"));
}

#[test]
fn merges_installed_archived_and_cloud_only_states() {
    let dir = tempdir().unwrap();
    let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();

    let installed = vec![
        GameEntry {
            title: "Portal 2".to_owned(),
            store: StoreKind::Steam,
            store_app_id: "620".to_owned(),
            build_version: "142".to_owned(),
            install_path: PathBuf::from("C:/Steam/Portal 2"),
            install_dir_name: "Portal 2".to_owned(),
            executable_rel_path: Some("portal2.exe".to_owned()),
            size_bytes: 10_000,
            platform: Platform::Windows,
        },
        GameEntry {
            title: "Dead Cells".to_owned(),
            store: StoreKind::Steam,
            store_app_id: "588650".to_owned(),
            build_version: "99".to_owned(),
            install_path: PathBuf::from("C:/Steam/Dead Cells"),
            install_dir_name: "Dead Cells".to_owned(),
            executable_rel_path: None,
            size_bytes: 20_000,
            platform: Platform::Windows,
        },
    ];

    catalog
        .upsert_shelf_archive(&ShelfArchiveRecord {
            archive_id: "arch-1".to_owned(),
            store: StoreKind::Steam,
            store_app_id: "588650".to_owned(),
            title: "Dead Cells".to_owned(),
            build_version: "99".to_owned(),
            media_label: "USB-64GB".to_owned(),
            shelf_id: Some("SHELF-A1".to_owned()),
            volume_count: 1,
            original_size_bytes: 20_000,
            compressed_size_bytes: 12_000,
            archive_path: "E:\\dead-cells".to_owned(),
            archived_at: Utc::now(),
            vault_id: Some("vault-a1".to_owned()),
            vault_label: Some("Vault #01".to_owned()),
        })
        .unwrap();

    catalog
        .upsert_shelf_archive(&ShelfArchiveRecord {
            archive_id: "arch-2".to_owned(),
            store: StoreKind::Gog,
            store_app_id: "999".to_owned(),
            title: "Hollow Knight".to_owned(),
            build_version: "1.5".to_owned(),
            media_label: "DVD-5".to_owned(),
            shelf_id: None,
            volume_count: 2,
            original_size_bytes: 7_000_000,
            compressed_size_bytes: 4_000_000,
            archive_path: "D:\\hollow-knight".to_owned(),
            archived_at: Utc::now(),
            vault_id: None,
            vault_label: None,
        })
        .unwrap();

    catalog
        .replace_owned_games(
            StoreKind::Steam,
            &[
                OwnedCloudGame {
                    store: StoreKind::Steam,
                    store_app_id: "620".to_owned(),
                    title: "Portal 2".to_owned(),
                    platform: Platform::Windows,
                },
                OwnedCloudGame {
                    store: StoreKind::Steam,
                    store_app_id: "400".to_owned(),
                    title: "Portal".to_owned(),
                    platform: Platform::Windows,
                },
            ],
        )
        .unwrap();

    let unified = catalog.build_unified_library(&installed).unwrap();
    assert_eq!(unified.len(), 4);

    let dead_cells = unified.iter().find(|g| g.title == "Dead Cells").unwrap();
    assert!(dead_cells.status.installed && dead_cells.status.archived_on_shelf);
    assert!(!dead_cells.status.owned_cloud_only);

    let hollow = unified.iter().find(|g| g.title == "Hollow Knight").unwrap();
    assert!(!hollow.status.installed && hollow.status.archived_on_shelf);

    let portal = unified.iter().find(|g| g.title == "Portal").unwrap();
    assert!(!portal.status.installed && !portal.status.archived_on_shelf);
    assert!(portal.status.owned_cloud_only);

    let stats = catalog.compute_catalog_stats().unwrap();
    assert_eq!(stats.archived_count, 2);
    assert_eq!(stats.total_original_bytes, 7_020_000);
    assert_eq!(stats.total_compressed_bytes, 4_012_000);
    assert_eq!(stats.total_saved_bytes, 3_008_000);
}

#[test]
fn persists_rich_metadata_and_attaches_to_unified_library() {
    let dir = tempdir().unwrap();
    let catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();

    let meta = GameRichMetadata {
        game_key: "steam:620".to_owned(),
        title: "Portal 2".to_owned(),
        description: Some("First-person puzzle classic".to_owned()),
        developer: Some("Valve".to_owned()),
        publisher: Some("Valve".to_owned()),
        franchise: Some("Portal".to_owned()),
        canonical_id: None,
        release_year: Some("2011".to_owned()),
        genres: vec!["Action".to_owned(), "Puzzle".to_owned()],
        cover_path: Some(PathBuf::from("cache/cover.jpg")),
        cover_aspect: Some(CoverAspect::Portrait),
        cover_width: Some(600),
        cover_height: Some(900),
        hero_path: Some(PathBuf::from("cache/hero.jpg")),
        logo_path: Some(PathBuf::from("cache/logo.png")),
        icon_path: None,
        gallery_assets: vec![MediaAssetOption {
            id: "steam-ss-1".to_owned(),
            kind: crate::model::MediaAssetKind::Screenshot,
            provider: "steam".to_owned(),
            label: "Screenshot 1".to_owned(),
            url: Some("https://cdn.example/ss1.jpg".to_owned()),
            local_path: None,
            width: Some(1920),
            height: Some(1080),
        }],
        source: "steam_keyless".to_owned(),
        match_confidence: Some(1.0),
        user_locked: false,
        schema_version: CURRENT_METADATA_SCHEMA_VERSION,
        updated_at: Utc::now(),
    };
    catalog.upsert_game_metadata(&meta).unwrap();

    let fetched = catalog.get_game_metadata("steam:620").unwrap().unwrap();
    assert_eq!(fetched.developer.as_deref(), Some("Valve"));
    assert_eq!(fetched.genres, vec!["Action", "Puzzle"]);
    assert_eq!(fetched.gallery_assets.len(), 1);
    assert_eq!(fetched.gallery_assets[0].id, "steam-ss-1");

    let installed = vec![GameEntry {
        title: "Portal 2".to_owned(),
        store: StoreKind::Steam,
        store_app_id: "620".to_owned(),
        build_version: "142".to_owned(),
        install_path: PathBuf::from("C:/Steam/Portal 2"),
        install_dir_name: "Portal 2".to_owned(),
        executable_rel_path: None,
        size_bytes: 10_000,
        platform: Platform::Windows,
    }];
    let unified = catalog.build_unified_library(&installed).unwrap();
    let p2 = unified.first().unwrap();
    assert_eq!(
        p2.metadata.as_ref().and_then(|m| m.release_year.as_deref()),
        Some("2011")
    );
}

#[test]
fn print_designs_crud_and_catalog_numbering_in_tempdir() {
    let dir = tempdir().unwrap();
    let catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();

    assert_eq!(catalog.next_catalog_number().unwrap(), "#001");

    let now = Utc::now();
    let record = SavedPrintDesign {
        design_id: "design-1".to_owned(),
        game_key: "steam:620".to_owned(),
        game_title: "Portal 2".to_owned(),
        template_kind: BoxArtTemplate::BlurayCase,
        design_json: r#"{"title":"Portal 2"}"#.to_owned(),
        pdf_path: Some(dir.path().join("ColdShelf_001_Portal_2_Bluray_A4.pdf")),
        preview_thumb_path: None,
        created_at: now,
        updated_at: now,
    };
    catalog.upsert_print_design(&record).unwrap();
    assert_eq!(catalog.next_catalog_number().unwrap(), "#002");

    let fetched = catalog.get_print_design("design-1").unwrap().unwrap();
    assert_eq!(fetched.game_title, "Portal 2");
    assert_eq!(fetched.template_kind, BoxArtTemplate::BlurayCase);

    let list = catalog.list_print_designs().unwrap();
    assert_eq!(list.len(), 1);

    assert!(catalog.delete_print_design("design-1").unwrap());
    assert!(catalog.list_print_designs().unwrap().is_empty());
}

#[test]
fn persists_modular_usb_media_holder_and_cradle_dimensions_in_print_designs() {
    use crate::print_studio::{
        preset_palette, BoxArtDesign, FrontCoverStyle, ImageSlotTransform, MediaHolderKind,
        PaletteMode, SpineAlignment, UsbConnectorKind, UsbCradleSpec,
    };

    let dir = tempdir().unwrap();
    let db_path = dir.path().join("catalog.sqlite");
    let catalog = ColdShelfCatalog::open(&db_path).unwrap();

    let design = BoxArtDesign {
        schema_version: 2,
        design_id: Some("design-usb-1".to_owned()),
        game_key: "steam:220".to_owned(),
        template: BoxArtTemplate::BlurayCase,
        palette_mode: PaletteMode::TactileObsidian,
        palette: preset_palette(PaletteMode::TactileObsidian, None),
        front_style: FrontCoverStyle::FullBleed,
        cover_image_path: None,
        hero_image_path: None,
        logo_image_path: None,
        cover_zoom: 1.0,
        cover_offset_x: 0.0,
        cover_offset_y: 0.0,
        hero_zoom: 1.0,
        hero_offset_x: 0.0,
        hero_offset_y: 0.0,
        spine_alignment: SpineAlignment::Center,
        spine_title_bold: true,
        show_catalog_number: true,
        show_store_badge: true,
        show_hero_strip: true,
        show_description: true,
        show_specs_table: true,
        show_qr_code: true,
        show_bleed_and_crop_marks: true,
        show_fold_guides: true,
        show_calibration_ruler: true,
        title: "Half-Life 2".to_owned(),
        subtitle: None,
        store: StoreKind::Steam,
        catalog_number: "#007".to_owned(),
        developer: None,
        publisher: None,
        release_year: None,
        genres: vec![],
        description: None,
        build_version: "1.0".to_owned(),
        archive_id: None,
        media_label: None,
        volume_index: 1,
        total_volumes: 1,
        original_size_bytes: 0,
        compressed_size_bytes: 0,
        qr_payload: "coldshelf://steam/220".to_owned(),
        cover_transform: ImageSlotTransform::default(),
        hero_transform: ImageSlotTransform::default(),
        logo_transform: ImageSlotTransform::default(),
        show_logo: true,
        back_bg_image_path: None,
        back_bg_transform: ImageSlotTransform::default(),
        screenshot_paths: vec![],
        screenshot_transforms: vec![],
        show_screenshots: true,
        spine_image_path: None,
        spine_transform: ImageSlotTransform::default(),
        disc_image_path: None,
        disc_transform: ImageSlotTransform::default(),
        font_family: "sans".to_owned(),
        front_overlay_style: "gradient".to_owned(),
        front_overlay_opacity: 0.72,
        age_rating: None,
        edition_badge: None,
        feature_tags: vec![],
        case_plastic_color: "#0b3d91".to_owned(),
        finish_style: "glossy".to_owned(),
        border_frame: "none".to_owned(),
        back_pattern: "none".to_owned(),
        media_holder: MediaHolderKind::ModularUsb,
        usb_cradle: UsbCradleSpec {
            connector: UsbConnectorKind::UsbC,
            body_width_mm: 22.0,
            body_thickness_mm: 11.0,
            body_length_mm: 52.0,
        },
        micro_sd_backup_slot: false,
        cardstock_thickness_mm: 0.45,
    };

    let now = Utc::now();
    let record = SavedPrintDesign {
        design_id: "design-usb-1".to_owned(),
        game_key: design.game_key.clone(),
        game_title: design.title.clone(),
        template_kind: design.template,
        design_json: serde_json::to_string(&design).unwrap(),
        pdf_path: None,
        preview_thumb_path: None,
        created_at: now,
        updated_at: now,
    };
    catalog.upsert_print_design(&record).unwrap();

    let loaded = catalog.get_print_design("design-usb-1").unwrap().unwrap();
    let parsed: BoxArtDesign = serde_json::from_str(&loaded.design_json).unwrap();
    assert_eq!(parsed.media_holder, MediaHolderKind::ModularUsb);
    assert_eq!(parsed.usb_cradle.connector, UsbConnectorKind::UsbC);
    assert_eq!(parsed.usb_cradle.body_width_mm, 22.0);
    assert_eq!(parsed.usb_cradle.body_thickness_mm, 11.0);
    assert_eq!(parsed.usb_cradle.body_length_mm, 52.0);
    assert!(!parsed.micro_sd_backup_slot);
}

#[test]
fn enables_wal_mode_and_invalidates_stale_unlocked_metadata_schema() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("catalog.sqlite");
    {
        let catalog = ColdShelfCatalog::open(&db_path).unwrap();
        let mode: String = catalog
            .conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode.to_ascii_lowercase(), "wal");

        catalog
            .upsert_game_metadata(&GameRichMetadata {
                game_key: "epic:stale".to_owned(),
                title: "Stale Game".to_owned(),
                description: None,
                developer: None,
                publisher: None,
                franchise: None,
                canonical_id: None,
                release_year: None,
                genres: vec![],
                cover_path: Some(PathBuf::from("stale/cover.jpg")),
                cover_aspect: None,
                cover_width: None,
                cover_height: None,
                hero_path: None,
                logo_path: None,
                icon_path: None,
                gallery_assets: vec![],
                source: "steam_keyless".to_owned(),
                match_confidence: Some(0.4),
                user_locked: false,
                schema_version: 1,
                updated_at: Utc::now(),
            })
            .unwrap();
        catalog
            .upsert_game_metadata(&GameRichMetadata {
                game_key: "epic:locked".to_owned(),
                title: "Locked Game".to_owned(),
                description: None,
                developer: None,
                publisher: None,
                franchise: None,
                canonical_id: None,
                release_year: None,
                genres: vec![],
                cover_path: Some(PathBuf::from("locked/cover.jpg")),
                cover_aspect: Some(CoverAspect::Portrait),
                cover_width: Some(600),
                cover_height: Some(900),
                hero_path: None,
                logo_path: None,
                icon_path: None,
                gallery_assets: vec![],
                source: "user_locked:steam".to_owned(),
                match_confidence: Some(1.0),
                user_locked: true,
                schema_version: 1,
                updated_at: Utc::now(),
            })
            .unwrap();
    }

    let reopened = ColdShelfCatalog::open(&db_path).unwrap();
    assert!(reopened.get_game_metadata("epic:stale").unwrap().is_none());
    let locked = reopened
        .get_game_metadata("epic:locked")
        .unwrap()
        .expect("user_locked metadata must survive schema bump");
    assert!(locked.user_locked);
}

#[test]
fn persists_and_clears_dedup_exclusions_in_tempdir() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("catalog.sqlite");
    let catalog = ColdShelfCatalog::open(&db_path).unwrap();

    assert!(catalog.list_dedup_exclusions().unwrap().is_empty());
    catalog.add_dedup_exclusion("epic:delta-horizon").unwrap();
    catalog.add_dedup_exclusion("gog:123456").unwrap();

    let listed = catalog.list_dedup_exclusions().unwrap();
    assert_eq!(
        listed,
        vec!["epic:delta-horizon".to_owned(), "gog:123456".to_owned()]
    );

    let cleared = catalog.clear_dedup_exclusions().unwrap();
    assert_eq!(cleared, 2);
    assert!(catalog.list_dedup_exclusions().unwrap().is_empty());
}

#[test]
fn clears_metadata_cache_and_force_replaces_stale_unlocked_fields() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("catalog.sqlite");
    let mut catalog = ColdShelfCatalog::open(&db_path).unwrap();
    let keys = vec!["ea:101".to_owned()];
    let copies = catalog.reconcile_personal_game_group(&keys).unwrap();
    let personal = crate::model::PersonalGameData {
        title_override: Some("Custom title".into()),
        description_override: Some("Custom description".into()),
        platform_label: Some("PC".into()),
        edition: Some("Collector's Edition".into()),
        rating: Some(5),
        ..Default::default()
    };
    catalog.save_personal_game_group(&copies, &personal).unwrap();

    let unlocked = GameRichMetadata {
        game_key: "ea:101".to_owned(),
        title: "Sample Game".to_owned(),
        description: Some("Old description".to_owned()),
        developer: Some("Old Dev".to_owned()),
        publisher: None,
        franchise: None,
        canonical_id: None,
        release_year: None,
        genres: vec!["OldGenre".to_owned()],
        cover_path: Some(PathBuf::from("old/cover.jpg")),
        cover_aspect: Some(CoverAspect::Landscape),
        cover_width: Some(460),
        cover_height: Some(215),
        hero_path: None,
        logo_path: None,
        icon_path: None,
        gallery_assets: vec![],
        source: "steam".to_owned(),
        match_confidence: Some(0.9),
        user_locked: false,
        schema_version: CURRENT_METADATA_SCHEMA_VERSION,
        updated_at: Utc::now(),
    };
    let locked = GameRichMetadata {
        game_key: "steam:202".to_owned(),
        user_locked: true,
        ..unlocked.clone()
    };
    catalog.upsert_game_metadata(&unlocked).unwrap();
    catalog.upsert_game_metadata(&locked).unwrap();

    // Force-replace unlocked row clears stale fields when replacement has None/empty
    let replacement = GameRichMetadata {
        description: None,
        developer: Some("New Dev".to_owned()),
        genres: vec![],
        cover_aspect: Some(CoverAspect::Portrait),
        ..unlocked.clone()
    };
    catalog
        .upsert_game_metadata_with_replace(&replacement, true)
        .unwrap();
    let updated = catalog.get_game_metadata("ea:101").unwrap().unwrap();
    assert!(updated.description.is_none());
    assert_eq!(updated.developer.as_deref(), Some("New Dev"));
    assert!(updated.genres.is_empty());
    assert_eq!(updated.cover_aspect, Some(CoverAspect::Portrait));

    // clear_metadata_cache(false) preserves user_locked rows
    let deleted_unlocked = catalog.clear_metadata_cache(false).unwrap();
    assert_eq!(deleted_unlocked, 1);
    assert!(catalog.get_game_metadata("ea:101").unwrap().is_none());
    assert!(catalog.get_game_metadata("steam:202").unwrap().is_some());

    // clear_metadata_cache(true) wipes everything including locked rows
    let deleted_all = catalog.clear_metadata_cache(true).unwrap();
    assert_eq!(deleted_all, 1);
    assert!(catalog.get_game_metadata("steam:202").unwrap().is_none());
    assert_eq!(
        catalog.reconcile_personal_game_group(&keys).unwrap()[0].data.as_ref(),
        Some(&personal)
    );
}

#[test]
fn emulator_game_config_crud_and_snapshot_allowlist() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("catalog.sqlite");
    let snapshot_path = dir.path().join("snapshot.sqlite");
    let catalog = ColdShelfCatalog::open(&db_path).unwrap();

    let rom_override = dir.path().join("alt_disc.chd");
    let cfg = crate::emulators::EmulatorGameLaunchOverride {
        game_key: "manual:emu-duck-1234567890ab".to_owned(),
        profile_id: Some("duck-ps1".to_owned()),
        custom_args: Some(vec!["-fullscreen".to_owned(), "{rom}".to_owned()]),
        core_path_override: None,
        working_dir_override: None,
        rom_path_override: Some(rom_override.clone()),
    };
    catalog.upsert_emulator_game_config(&cfg).unwrap();

    let fetched = catalog
        .get_emulator_game_config("manual:emu-duck-1234567890ab")
        .unwrap()
        .unwrap();
    assert_eq!(fetched, cfg);
    assert_eq!(catalog.list_emulator_game_configs().unwrap().len(), 1);

    // Ensure application backup snapshot allowlist accepts emulator_game_configs
    catalog.snapshot_to(&snapshot_path).unwrap();
    let summary = ColdShelfCatalog::rehearse_snapshot(&snapshot_path).unwrap();
    assert!(summary.integrity_ok);
    let _refs = ColdShelfCatalog::snapshot_personal_artwork_references(&snapshot_path).unwrap();

    assert!(catalog
        .delete_emulator_game_config("manual:emu-duck-1234567890ab")
        .unwrap());
    assert!(catalog
        .get_emulator_game_config("manual:emu-duck-1234567890ab")
        .unwrap()
        .is_none());
}
