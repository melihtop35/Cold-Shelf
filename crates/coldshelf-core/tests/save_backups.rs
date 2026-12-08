use coldshelf_core::cloud_conflict::{CloudConflictContext, CloudConflictSignalKind};
use coldshelf_core::save_backups::{
    create_original_save_backup_directory, create_save_backup, delete_save_backup,
    inspect_save_backup, list_save_backups, preview_save_backup_restore,
    preview_save_backup_restore_with_context, restore_save_backup, SAVE_BACKUP_MANIFEST_FILE,
};
use coldshelf_core::save_discovery::discover_save_locations_with_roots;
use coldshelf_core::{ColdShelfCatalog, GameEntry, Platform, StoreKind};
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use tempfile::tempdir;

fn sample_game(store: StoreKind, app_id: &str, title: &str, install_path: PathBuf) -> GameEntry {
    let install_dir_name = install_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("SampleGame")
        .to_owned();
    GameEntry {
        title: title.to_owned(),
        store,
        store_app_id: app_id.to_owned(),
        build_version: "1.0".to_owned(),
        install_path,
        install_dir_name,
        executable_rel_path: None,
        size_bytes: 1024,
        platform: Platform::current(),
    }
}

#[test]
fn version_selection_restores_distinct_contents_to_separate_targets() {
    let tmp = tempdir().unwrap();
    let backup_root = tmp.path().join("save_backups");
    let install = tmp.path().join("GOG Games").join("Sample Quest");
    let save_dir = tmp.path().join("saves").join("Sample Quest");
    fs::create_dir_all(&install).unwrap();
    fs::create_dir_all(save_dir.join("profile")).unwrap();
    fs::write(save_dir.join("slot1.sav"), b"v1-slot1").unwrap();
    fs::write(save_dir.join("profile").join("meta.json"), br#"{"chapter":1}"#).unwrap();

    let game = sample_game(StoreKind::Gog, "1163487128", "Sample Quest", install);
    let v1 = create_save_backup(&backup_root, &game, std::slice::from_ref(&save_dir), Some("Before boss")).unwrap();
    assert_eq!(v1.label.as_deref(), Some("Before boss"));
    assert_eq!(v1.total_files, 2);
    assert_eq!(v1.save_sets.len(), 1);

    thread::sleep(Duration::from_millis(15));

    fs::write(save_dir.join("slot1.sav"), b"v2-slot1-updated").unwrap();
    fs::write(save_dir.join("profile").join("meta.json"), br#"{"chapter":2}"#).unwrap();
    fs::write(save_dir.join("slot2.sav"), b"v2-slot2-new").unwrap();

    let v2 = create_save_backup(&backup_root, &game, std::slice::from_ref(&save_dir), Some("After boss")).unwrap();
    assert_eq!(v2.label.as_deref(), Some("After boss"));
    assert_eq!(v2.total_files, 3);

    let versions = list_save_backups(&backup_root, Some("gog:1163487128")).unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[0].backup_id, v2.backup_id);
    assert_eq!(versions[1].backup_id, v1.backup_id);

    let target_v1 = tmp.path().join("restore_v1");
    let target_v2 = tmp.path().join("restore_v2");
    fs::create_dir_all(&target_v1).unwrap();
    fs::create_dir_all(&target_v2).unwrap();

    let p1 = preview_save_backup_restore(&v1.backup_path, 0, &target_v1).unwrap();
    assert!(p1.conflicts.is_empty());
    assert!(!p1.steam_cloud_path);
    let r1 = restore_save_backup(&v1.backup_path, 0, &target_v1, &p1.token).unwrap();
    assert_eq!(r1.restored_files, 2);
    assert!(r1.safety_directory.is_none());

    let p2 = preview_save_backup_restore(&v2.backup_path, 0, &target_v2).unwrap();
    assert!(p2.conflicts.is_empty());
    let r2 = restore_save_backup(&v2.backup_path, 0, &target_v2, &p2.token).unwrap();
    assert_eq!(r2.restored_files, 3);

    assert_eq!(fs::read(target_v1.join("slot1.sav")).unwrap(), b"v1-slot1");
    assert_eq!(
        fs::read(target_v1.join("profile").join("meta.json")).unwrap(),
        br#"{"chapter":1}"#
    );
    assert!(!target_v1.join("slot2.sav").exists());

    assert_eq!(fs::read(target_v2.join("slot1.sav")).unwrap(), b"v2-slot1-updated");
    assert_eq!(
        fs::read(target_v2.join("profile").join("meta.json")).unwrap(),
        br#"{"chapter":2}"#
    );
    assert_eq!(fs::read(target_v2.join("slot2.sav")).unwrap(), b"v2-slot2-new");
}

#[test]
fn conflict_preview_and_restore_preserve_existing_and_unrelated_data() {
    let tmp = tempdir().unwrap();
    let backup_root = tmp.path().join("save_backups");
    let install = tmp.path().join("Epic").join("SampleEpic");
    let save_dir = tmp.path().join("saves");
    fs::create_dir_all(&install).unwrap();
    fs::create_dir_all(&save_dir).unwrap();
    fs::write(save_dir.join("slot1.sav"), b"archived-backup-data").unwrap();

    let game = sample_game(StoreKind::Epic, "epic-123", "Sample Epic", install);
    let backup = create_save_backup(&backup_root, &game, &[save_dir], None).unwrap();

    let target = tmp.path().join("target_conflict");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("slot1.sav"), b"existing-progress").unwrap();
    fs::write(target.join("notes.txt"), b"unrelated-keep").unwrap();

    let preview = preview_save_backup_restore(&backup.backup_path, 0, &target).unwrap();
    assert_eq!(preview.conflicts, vec!["slot1.sav".to_owned()]);
    assert!(!preview.steam_cloud_path);
    // Preview must not modify the target directory.
    assert_eq!(fs::read(target.join("slot1.sav")).unwrap(), b"existing-progress");
    assert_eq!(fs::read(target.join("notes.txt")).unwrap(), b"unrelated-keep");

    let result = restore_save_backup(&backup.backup_path, 0, &target, &preview.token).unwrap();
    assert_eq!(result.restored_files, 1);
    assert_eq!(fs::read(target.join("slot1.sav")).unwrap(), b"archived-backup-data");
    assert_eq!(fs::read(target.join("notes.txt")).unwrap(), b"unrelated-keep");

    let safety = result.safety_directory.expect("safety directory created");
    assert_eq!(fs::read(safety.join("slot1.sav")).unwrap(), b"existing-progress");
    let displaced_entries: Vec<_> = fs::read_dir(&safety)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".coldshelf-displaced-"))
        .collect();
    assert_eq!(displaced_entries.len(), 1);
    assert_eq!(
        fs::read(displaced_entries[0].path().join("0")).unwrap(),
        b"existing-progress"
    );
}

#[test]
fn rejects_stale_preview_token_tampered_payload_and_missing_or_empty_sources() {
    let tmp = tempdir().unwrap();
    let backup_root = tmp.path().join("save_backups");
    let install = tmp.path().join("Game");
    let save_dir = tmp.path().join("saves");
    fs::create_dir_all(&install).unwrap();
    fs::create_dir_all(&save_dir).unwrap();
    let game = sample_game(StoreKind::Manual, "manual-game", "Game", install);

    // Missing source path & empty directory are rejected cleanly with zero leftover dirs.
    assert!(create_save_backup(&backup_root, &game, &[tmp.path().join("missing")], None).is_err());
    assert!(create_save_backup(&backup_root, &game, std::slice::from_ref(&save_dir), None).is_err());
    assert!(list_save_backups(&backup_root, None).unwrap().is_empty());

    fs::write(save_dir.join("slot1.sav"), b"v1").unwrap();
    let backup = create_save_backup(&backup_root, &game, &[save_dir], None).unwrap();

    let target = tmp.path().join("target");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("slot1.sav"), b"before").unwrap();
    let preview = preview_save_backup_restore(&backup.backup_path, 0, &target).unwrap();

    // Mutate target after preview -> token must be rejected and mutated file preserved.
    fs::write(target.join("slot1.sav"), b"changed-after-preview").unwrap();
    assert!(restore_save_backup(&backup.backup_path, 0, &target, &preview.token).is_err());
    assert_eq!(fs::read(target.join("slot1.sav")).unwrap(), b"changed-after-preview");

    // Tamper with payload inside backup -> preview must fail checksum validation.
    let bin_file = fs::read_dir(backup.backup_path.join("files"))
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().ends_with(".bin"))
        .unwrap()
        .path();
    fs::write(bin_file, b"tampered").unwrap();
    assert!(preview_save_backup_restore(&backup.backup_path, 0, &target).is_err());
}

#[test]
fn flags_only_matching_steam_userdata_remote_path_hint() {
    let tmp = tempdir().unwrap();
    let backup_root = tmp.path().join("save_backups");
    let install = tmp.path().join("Steam").join("steamapps").join("common").join("SampleSteam");
    let save_dir = tmp.path().join("saves");
    fs::create_dir_all(&install).unwrap();
    fs::create_dir_all(&save_dir).unwrap();
    fs::write(save_dir.join("slot1.sav"), b"steam-save").unwrap();

    let steam_game = sample_game(StoreKind::Steam, "4242", "Sample Steam", install.clone());
    let steam_backup = create_save_backup(&backup_root, &steam_game, std::slice::from_ref(&save_dir), None).unwrap();

    let matching_remote = tmp
        .path()
        .join("Steam")
        .join("userdata")
        .join("12345")
        .join("4242")
        .join("remote");
    let non_matching_remote = tmp
        .path()
        .join("Steam")
        .join("userdata")
        .join("12345")
        .join("9999")
        .join("remote");
    fs::create_dir_all(&matching_remote).unwrap();
    fs::create_dir_all(&non_matching_remote).unwrap();

    let p_match = preview_save_backup_restore(&steam_backup.backup_path, 0, &matching_remote).unwrap();
    assert!(p_match.steam_cloud_path);

    let p_other = preview_save_backup_restore(&steam_backup.backup_path, 0, &non_matching_remote).unwrap();
    assert!(!p_other.steam_cloud_path);

    let gog_game = sample_game(StoreKind::Gog, "4242", "Sample GOG", install);
    let gog_backup = create_save_backup(&backup_root, &gog_game, &[save_dir], None).unwrap();
    let p_gog = preview_save_backup_restore(&gog_backup.backup_path, 0, &matching_remote).unwrap();
    assert!(!p_gog.steam_cloud_path);
}

#[test]
fn original_directory_creation_and_explicit_version_deletion() {
    let tmp = tempdir().unwrap();
    let backup_root = tmp.path().join("save_backups");
    let install = tmp.path().join("Game");
    let save_dir = tmp.path().join("orig_parent").join("MySaveDir");
    fs::create_dir_all(&install).unwrap();
    fs::create_dir_all(&save_dir).unwrap();
    fs::write(save_dir.join("slot.dat"), b"orig").unwrap();

    let game = sample_game(StoreKind::Manual, "manual-orig", "Orig", install);
    let v1 = create_save_backup(&backup_root, &game, std::slice::from_ref(&save_dir), Some("First")).unwrap();
    thread::sleep(Duration::from_millis(15));
    let v2 = create_save_backup(&backup_root, &game, std::slice::from_ref(&save_dir), Some("Second")).unwrap();

    fs::remove_dir_all(&save_dir).unwrap();
    assert!(create_original_save_backup_directory(&v1.backup_path, 0, "wrong-id").is_err());
    assert!(!save_dir.exists());

    let recreated = create_original_save_backup_directory(&v1.backup_path, 0, &v1.backup_id).unwrap();
    assert_eq!(recreated, save_dir);
    assert!(save_dir.is_dir());

    // Refuse deleting outside root or with wrong backup ID.
    let outside = tmp.path().join("outside_dir");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join(SAVE_BACKUP_MANIFEST_FILE), b"invalid").unwrap();
    assert!(delete_save_backup(&backup_root, &outside, &v1.backup_id).is_err());
    assert!(delete_save_backup(&backup_root, &v1.backup_path, "wrong-id").is_err());
    assert!(v1.backup_path.is_dir());

    // Delete v1 and confirm v2 remains intact.
    delete_save_backup(&backup_root, &v1.backup_path, &v1.backup_id).unwrap();
    assert!(!v1.backup_path.exists());
    assert!(inspect_save_backup(&v2.backup_path, Some(&v2.backup_id)).is_ok());
    let remaining = list_save_backups(&backup_root, Some("manual:manual-orig")).unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].backup_id, v2.backup_id);
}

#[test]
fn non_steam_discovery_and_missing_verified_locations_end_to_end() {
    let tmp = tempdir().unwrap();
    let cache_dir = tmp.path().join("cache");
    let ubisoft_root = tmp.path().join("Ubisoft Game Launcher");
    let save_dir = ubisoft_root.join("savegames").join("user-uuid").join("5059");
    fs::create_dir_all(&save_dir).unwrap();
    fs::write(save_dir.join("1.save"), b"ubi-save").unwrap();

    let ubi_game = sample_game(
        StoreKind::Ubisoft,
        "5059",
        "Sample Ubisoft",
        ubisoft_root.join("games").join("Sample Ubisoft"),
    );
    let report = discover_save_locations_with_roots(
        &ubi_game,
        &[],
        std::slice::from_ref(&ubisoft_root),
        &cache_dir,
    )
    .unwrap();
    assert!(report
        .candidates
        .iter()
        .all(|c| c.confidence == "candidate"));
    assert!(report.candidates.iter().any(|c| {
        fs::canonicalize(&c.path).unwrap() == fs::canonicalize(&save_dir).unwrap()
    }));

    // Discovered suggestions are not auto-verified in catalog.
    let catalog = ColdShelfCatalog::open(&tmp.path().join("catalog.sqlite")).unwrap();
    assert!(catalog
        .list_verified_save_locations("ubisoft:5059")
        .unwrap()
        .is_empty());

    // Explicit verification records the location, and deleting it marks it missing.
    let verified = catalog
        .save_verified_save_location("ubisoft:5059", &save_dir)
        .unwrap();
    assert!(verified.exists);
    fs::remove_dir_all(&save_dir).unwrap();
    let listed = catalog
        .list_verified_save_locations("ubisoft:5059")
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert!(!listed[0].exists);
}

#[test]
fn detects_steam_remotecache_and_localconfig_during_backup_preview() {
    let tmp = tempdir().unwrap();
    let backup_root = tmp.path().join("save_backups");
    let steam_root = tmp.path().join("Steam");
    let install = steam_root.join("steamapps").join("common").join("SampleSteam");
    let save_dir = tmp.path().join("source_saves");
    fs::create_dir_all(&install).unwrap();
    fs::create_dir_all(&save_dir).unwrap();
    fs::write(save_dir.join("slot1.sav"), b"steam-save-v1").unwrap();

    let game = sample_game(StoreKind::Steam, "4242", "Sample Steam", install);
    let backup = create_save_backup(&backup_root, &game, &[save_dir], Some("v1")).unwrap();

    let account_app = steam_root.join("userdata").join("987654").join("4242");
    let target_remote = account_app.join("remote");
    let config_dir = steam_root.join("userdata").join("987654").join("config");
    fs::create_dir_all(&target_remote).unwrap();
    fs::create_dir_all(&config_dir).unwrap();
    fs::write(
        account_app.join("remotecache.vdf"),
        "\"remotecache\"\n{\n  \"slot1.sav\"\n  {\n    \"root\" \"0\"\n    \"syncstate\" \"2\"\n  }\n}\n",
    )
    .unwrap();
    fs::write(
        config_dir.join("localconfig.vdf"),
        "\"UserLocalConfigStore\"\n{\n  \"Software\"\n  {\n    \"Valve\"\n    {\n      \"Steam\"\n      {\n        \"Apps\"\n        {\n          \"4242\"\n          {\n            \"CloudEnabled\" \"1\"\n          }\n        }\n      }\n    }\n  }\n}\n",
    )
    .unwrap();

    let ctx = CloudConflictContext {
        steam_roots: vec![steam_root],
        running_processes: vec!["steam.exe".into()],
        use_default_roots: false,
        ..Default::default()
    };
    let preview =
        preview_save_backup_restore_with_context(&backup.backup_path, 0, &target_remote, &ctx)
            .unwrap();
    let report = preview.cloud_report.expect("cloud report present");
    assert!(!report.remote_server_checked);
    assert_eq!(report.risk_level, "high");
    assert_eq!(report.cloud_client_running.as_deref(), Some("Steam Client"));
    assert!(report
        .signals
        .iter()
        .any(|s| s.kind == CloudConflictSignalKind::SteamRemoteCache));
    assert!(report
        .signals
        .iter()
        .any(|s| s.kind == CloudConflictSignalKind::SteamPendingSync));
    assert!(report
        .signals
        .iter()
        .any(|s| s.kind == CloudConflictSignalKind::SteamCloudEnabled));
    assert!(report
        .signals
        .iter()
        .any(|s| s.kind == CloudConflictSignalKind::StoreClientRunning));
}
