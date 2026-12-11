use super::*;
use coldshelf_core::{LinkedAccountInfo, PersonalGameData, StoreKind};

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
    assert_eq!(preview.file_count, 4);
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
