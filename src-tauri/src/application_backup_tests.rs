use super::*;
use coldshelf_core::{
    BoxArtTemplate, LinkedAccountInfo, OwnedCloudGame, PersonalGameData, Platform,
    SavedPrintDesign, ShelfArchiveRecord, StoreKind,
};

fn image() -> Vec<u8> {
    coldshelf_core::decode_base64("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAusB9WlP6jAAAAAASUVORK5CYII=").unwrap()
}

#[test]
fn backup_includes_history_artwork_and_excludes_account_links() {
    let dir = tempfile::tempdir().unwrap();
    let artwork = dir.path().join("personal_artwork");
    let first = personal_artwork::store(&artwork, &image()).unwrap();
    let mut second_image = image();
    second_image.push(0);
    let second = personal_artwork::store(&artwork, &second_image).unwrap();
    let path = dir.path().join("catalog.sqlite");
    let mut catalog = ColdShelfCatalog::open(&path).unwrap();
    let keys = vec!["steam:42".into()];
    let expected = catalog.reconcile_personal_game_group(&keys).unwrap();
    let mut data = PersonalGameData {
        cover_override: Some(first.clone()),
        ..Default::default()
    };
    catalog.save_personal_game_group(&expected, &data).unwrap();
    let expected = catalog.reconcile_personal_game_group(&keys).unwrap();
    data.cover_override = Some(second);
    catalog.save_personal_game_group(&expected, &data).unwrap();
    catalog
        .record_local_game_activity(&keys, 1000, 100)
        .unwrap();
    let settings = AppSettings {
        temp_dir: dir.path().to_path_buf(),
        print_output_dir: None,
            linked_accounts: vec![LinkedAccountInfo {
            store: StoreKind::Steam,
            linked: true,
            account_label: Some("private-account".into()),
            last_synced_at: None,
            owned_count: 1,
            auth_mode: None,
            status_note: None,
            sync_status: coldshelf_core::AccountSyncStatus::Unknown,
            last_sync_attempt_at: None,
        }],
        steam_paths: vec![dir.path().join("missing")],
        ..Default::default()
    };
    let destination = dir.path().join("backup.coldshelf");
    create(dir.path(), &path, &settings, &destination).unwrap();
    let preview = inspect(&destination).unwrap();
    assert_eq!(preview.format_version, 1);
    assert_eq!(preview.encryption_state, BackupEncryptionState::Unencrypted);
    assert_eq!(preview.file_count, 4);
    assert_eq!(preview.personal_artwork_count, 2);
    assert_eq!(preview.inaccessible_paths, vec![dir.path().join("missing")]);
    let mut archive =
        tar::Archive::new(zstd::Decoder::new(File::open(&destination).unwrap()).unwrap());
    for item in archive.entries().unwrap() {
        let mut item = item.unwrap();
        if item.path().unwrap().as_ref() == Path::new("settings.json") {
            let mut value = String::new();
            item.read_to_string(&mut value).unwrap();
            assert!(!value.contains("private-account"));
        }
    }
    assert!(create(dir.path(), &path, &settings, &destination).is_err());
    fs::remove_file(personal_artwork::resolve(&artwork, &first).unwrap()).unwrap();
    assert!(create(
        dir.path(),
        &path,
        &settings,
        &dir.path().join("missing.coldshelf")
    )
    .is_err());
    assert!(!dir.path().join("missing.coldshelf").exists());
}

#[test]
fn rejects_unexpected_duplicate_and_non_file_entries() {
    let dir = tempfile::tempdir().unwrap();
    for mode in ["unexpected", "duplicate", "symlink"] {
        let path = dir.path().join(mode);
        let encoder = zstd::Encoder::new(File::create(&path).unwrap(), 1).unwrap();
        let mut tar = tar::Builder::new(encoder);
        if mode == "unexpected" {
            add_bytes(&mut tar, "unknown", b"x").unwrap();
        } else if mode == "duplicate" {
            add_bytes(&mut tar, "settings.json", b"x").unwrap();
            add_bytes(&mut tar, "settings.json", b"x").unwrap();
        } else {
            let mut header = tar::Header::new_gnu();
            header.set_entry_type(tar::EntryType::Symlink);
            header.set_size(0);
            header.set_mode(0o600);
            header.set_link_name("elsewhere").unwrap();
            header.set_cksum();
            tar.append_data(&mut header, "settings.json", &[][..])
                .unwrap();
        }

        tar.into_inner().unwrap().finish().unwrap();
        assert!(inspect(&path).is_err(), "{mode}");
    }
}

#[test]
fn rejects_changed_contents_and_unsupported_versions() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = dir.path().join("catalog.sqlite");
    ColdShelfCatalog::open(&catalog).unwrap();
    let valid = dir.path().join("valid");
    create(dir.path(), &catalog, &AppSettings::default(), &valid).unwrap();
    for mode in ["changed", "version"] {
        let output = dir.path().join(mode);
        let mut input = tar::Archive::new(zstd::Decoder::new(File::open(&valid).unwrap()).unwrap());
        let mut out =
            tar::Builder::new(zstd::Encoder::new(File::create(&output).unwrap(), 1).unwrap());
        for item in input.entries().unwrap() {
            let mut item = item.unwrap();
            let name = item.path().unwrap().to_string_lossy().to_string();
            let mut bytes = Vec::new();
            item.read_to_end(&mut bytes).unwrap();
            if mode == "changed" && name == "settings.json" {
                bytes.push(b' ');
            }
            if mode == "version" && name == "manifest.json" {
                let mut manifest: BackupManifest = serde_json::from_slice(&bytes).unwrap();
                manifest.format_version = 999;
                bytes = serde_json::to_vec(&manifest).unwrap();
            }
            add_bytes(&mut out, &name, &bytes).unwrap();
        }
        out.into_inner().unwrap().finish().unwrap();
        assert!(inspect(&output).is_err(), "{mode}");
    }
}

#[test]
fn create_aborts_on_insufficient_space_without_writing_destination() {
    let dir = tempfile::tempdir().unwrap();
    let catalog_path = dir.path().join("catalog.sqlite");
    ColdShelfCatalog::open(&catalog_path).unwrap();
    let settings = AppSettings::default();
    let estimated = estimate_application_data_bytes(dir.path(), &catalog_path);
    let required = required_backup_space_bytes(estimated);
    let dest = dir.path().join("no-space.coldshelf-backup");

    let err = create_with_progress_and_space_check(
        dir.path(),
        &catalog_path,
        &settings,
        &dest,
        None,
        |_| Some(required.saturating_sub(1)),
    )
    .unwrap_err();
    assert!(err.contains("Insufficient free space"), "{err}");
    assert!(!dest.exists());

    create_with_progress_and_space_check(
        dir.path(),
        &catalog_path,
        &settings,
        &dest,
        None,
        |_| Some(required),
    )
    .unwrap();
    assert!(dest.is_file());
}

#[test]
fn rehearse_recovery_verifies_counts_exclusions_empty_folder_and_safety_guards() {
    let dir = tempfile::tempdir().unwrap();
    let live_base = dir.path().join("live");
    fs::create_dir_all(&live_base).unwrap();
    let artwork_dir = live_base.join("personal_artwork");
    let art_token = personal_artwork::store(&artwork_dir, &image()).unwrap();
    let catalog_path = live_base.join("catalog.sqlite");
    let mut catalog = ColdShelfCatalog::open(&catalog_path).unwrap();

    catalog
        .replace_owned_games(
            StoreKind::Steam,
            &[OwnedCloudGame {
                title: "Test Game".into(),
                store: StoreKind::Steam,
                store_app_id: "42".into(),
                platform: Platform::Windows,
            }],
        )
        .unwrap();
    catalog
        .upsert_shelf_archive(&ShelfArchiveRecord {
            archive_id: "arch-1".into(),
            store: StoreKind::Steam,
            store_app_id: "42".into(),
            title: "Test Game".into(),
            build_version: "1.0".into(),
            media_label: "USB".into(),
            shelf_id: Some("S1".into()),
            volume_count: 1,
            original_size_bytes: 100,
            compressed_size_bytes: 50,
            archive_path: "E:\\ColdShelf\\test".into(),
            archived_at: chrono::Utc::now(),
            vault_id: None,
            vault_label: None,
        })
        .unwrap();
    let keys = vec!["steam:42".to_owned()];
    let group_id = catalog.reconcile_personal_game_group(&keys).unwrap();
    catalog
        .save_personal_game_group(
            &group_id,
            &PersonalGameData {
                cover_override: Some(art_token),
                notes: "Keep safe".into(),
                ..Default::default()
            },
        )
        .unwrap();
    catalog
        .save_verified_save_location("steam:42", &dir.path().join("saves"))
        .unwrap();
    let now_dt = chrono::Utc::now();
    catalog
        .upsert_print_design(&SavedPrintDesign {
            design_id: "design-1".into(),
            game_key: "steam:42".into(),
            game_title: "Test Game".into(),
            template_kind: BoxArtTemplate::BlurayCase,
            design_json: "{}".into(),
            pdf_path: None,
            preview_thumb_path: None,
            created_at: now_dt,
            updated_at: now_dt,
        })
        .unwrap();

    let settings = AppSettings {
        language: "en".into(),
        scheduled_backup_dir: Some(dir.path().join("sched")),
        scheduled_backup_retention: ScheduledBackupRetentionPolicy {
            enabled: true,
            max_count: Some(5),
            max_age_days: None,
        },
        linked_accounts: vec![LinkedAccountInfo {
            store: StoreKind::Steam,
            linked: true,
            account_label: Some("secret-user".into()),
            last_synced_at: None,
            owned_count: 1,
            auth_mode: None,
            status_note: None,
            sync_status: coldshelf_core::AccountSyncStatus::Complete,
            last_sync_attempt_at: None,
        }],
        ..AppSettings::default()
    };
    let backup_path = dir.path().join("rehearsal.coldshelf-backup");
    create(&live_base, &catalog_path, &settings, &backup_path).unwrap();

    // Mutate live catalog after backup creation to verify rehearsal never overwrites live data.
    catalog
        .record_local_game_activity(&keys, 9999, 50)
        .unwrap();
    drop(catalog);

    let result = rehearse_recovery(&backup_path, Some(&live_base), Some(&catalog_path), None, None).unwrap();
    assert!(result.sqlite_integrity_ok);
    assert!(result.catalog_schema_compatible);
    assert_eq!(result.catalog_game_count, 1);
    assert_eq!(result.shelf_archive_count, 1);
    assert_eq!(result.personal_game_count, 1);
    assert_eq!(result.verified_save_location_count, 1);
    assert_eq!(result.print_design_count, 1);
    assert_eq!(result.personal_artwork_verified_count, 1);
    assert!(result.settings_valid);
    assert!(result.accounts_excluded);
    assert!(result.scheduling_disabled_after_restore);
    assert!(result.live_data_untouched);
    assert_eq!(result.preview.encryption_state, BackupEncryptionState::Unencrypted);
    assert!(result.rehearsal_output_dir.is_none());

    // Live catalog activity remains intact.
    let live_check = ColdShelfCatalog::open(&catalog_path).unwrap();
    assert!(live_check.get_local_game_activity("steam:42").unwrap().is_some());
    drop(live_check);

    // Rehearsal to an empty disposable folder writes verified files safely.
    let empty_out = dir.path().join("rehearsal-out");
    fs::create_dir_all(&empty_out).unwrap();
    let exported = rehearse_recovery(
        &backup_path,
        Some(&live_base),
        Some(&catalog_path),
        Some(&empty_out),
        None,
    )
    .unwrap();
    assert!(exported.rehearsal_output_dir.is_some());
    assert!(empty_out.join("catalog.sqlite").is_file());
    assert!(empty_out.join("settings.json").is_file());
    assert!(empty_out.join("rehearsal-summary.json").is_file());
    let exported_settings: AppSettings =
        serde_json::from_slice(&fs::read(empty_out.join("settings.json")).unwrap()).unwrap();
    assert!(exported_settings.linked_accounts.is_empty());
    assert!(exported_settings.scheduled_backup_dir.is_none());
    assert!(!exported_settings.scheduled_backup_retention.enabled);

    // Non-empty output folder must be rejected.
    assert!(rehearse_recovery(
        &backup_path,
        Some(&live_base),
        Some(&catalog_path),
        Some(&empty_out),
        None,
    )
    .is_err());

    // Overlapping live directory must be rejected.
    let inside_live = live_base.join("empty-inside-live");
    fs::create_dir_all(&inside_live).unwrap();
    assert!(rehearse_recovery(
        &backup_path,
        Some(&live_base),
        Some(&catalog_path),
        Some(&inside_live),
        None,
    )
    .is_err());

    // Low live restore space emits warning and sufficient_space_for_restore == Some(false).
    let low_space = rehearse_recovery_with_space_check(
        &backup_path,
        Some(&live_base),
        Some(&catalog_path),
        None,
        None,
        |_| Some(1024),
    )
    .unwrap();
    assert_eq!(low_space.sufficient_space_for_restore, Some(false));
    assert!(!low_space.warnings.is_empty());
}

#[test]
fn rehearse_recovery_rejects_corrupt_sqlite_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = dir.path().join("catalog.sqlite");
    ColdShelfCatalog::open(&catalog).unwrap();
    let valid = dir.path().join("valid.coldshelf-backup");
    create(dir.path(), &catalog, &AppSettings::default(), &valid).unwrap();

    let corrupt = dir.path().join("corrupt.coldshelf-backup");
    let mut input = tar::Archive::new(zstd::Decoder::new(File::open(&valid).unwrap()).unwrap());
    let mut out =
        tar::Builder::new(zstd::Encoder::new(File::create(&corrupt).unwrap(), 1).unwrap());
    let mut new_files = BTreeMap::new();
    for item in input.entries().unwrap() {
        let mut item = item.unwrap();
        let name = item.path().unwrap().to_string_lossy().to_string();
        let mut bytes = Vec::new();
        item.read_to_end(&mut bytes).unwrap();
        if name == "catalog.sqlite" {
            let garbage = b"corrupted sqlite header and payload";
            new_files.insert(name.clone(), record(garbage));
            add_bytes(&mut out, &name, garbage).unwrap();
        } else if name == "settings.json" {
            new_files.insert(name.clone(), record(&bytes));
            add_bytes(&mut out, &name, &bytes).unwrap();
        }
    }
    let manifest = serde_json::to_vec(&BackupManifest {
        format_version: FORMAT_VERSION,
        files: new_files,
    })
    .unwrap();
    add_bytes(&mut out, "manifest.json", &manifest).unwrap();
    out.into_inner().unwrap().finish().unwrap();

    assert!(rehearse_recovery(&corrupt, None, None, None, None).is_err());
}
