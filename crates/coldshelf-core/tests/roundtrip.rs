use coldshelf_core::{
    advise_media, apply_sync_back, compute_sync_diff, inspect_vault, inspect_volume,
    list_archive_extras, pack_archive, pack_games_into_vault, read_archive_extra_bytes,
    repair_shelf_volume, restore_archive, scan_games_isolated, scan_shelf_health, verify_archive,
    ArchiveJobOptions, ColdShelfError, GameEntry, ManualAdapter, ManualGameSpec, MediaPreset,
    Platform, RestoreJobOptions, ScanConfig, ShelfHealthStatus, SiblingOnlyVolumeProvider,
    StoreKind, VaultPackOptions, VolumeProvider,
};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::tempdir;

fn make_pseudo_random_bytes(len: usize, seed_init: u64) -> Vec<u8> {
    let mut seed = seed_init;
    let mut out = vec![0u8; len];
    for b in &mut out {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *b = (seed >> 56) as u8;
    }
    out
}

fn create_sample_game_tree(dir: &Path) {
    fs::create_dir_all(dir.join("bin")).unwrap();
    fs::create_dir_all(dir.join("assets/levels")).unwrap();
    fs::write(dir.join("game.exe"), b"MZ-COLDSHELF-GAME-EXE").unwrap();
    fs::write(
        dir.join("bin/config.json"),
        br#"{"resolution":"1920x1080"}"#,
    )
    .unwrap();
    // Large incompressible blobs so compressed stream reliably spans multiple volumes
    fs::write(
        dir.join("assets/pack1.bin"),
        make_pseudo_random_bytes(320 * 1024, 111),
    )
    .unwrap();
    fs::write(
        dir.join("assets/levels/lvl2.bin"),
        make_pseudo_random_bytes(320 * 1024, 222),
    )
    .unwrap();
}

fn pack_restore_fixture(root: &Path) -> PathBuf {
    let source = root.join("source");
    fs::create_dir_all(source.join("sub")).unwrap();
    fs::write(source.join("sub/data.bin"), b"verified data").unwrap();
    let game = ManualAdapter::from_spec(&ManualGameSpec {
        title: "Restore fixture".to_owned(),
        install_path: source.clone(),
        executable_rel_path: None,
        version_tag: None,
    })
    .unwrap();
    pack_archive(
        &game,
        &ArchiveJobOptions {
            source_dir: source,
            output_dir: root.join("archive"),
            media_preset: MediaPreset::SingleDrive,
            custom_volume_bytes: None,
            max_chunk_bytes: None,
            compression_level: 1,
            emit_iso: false,
            parity_redundancy_pct: None,
            extra_files: Vec::new(),
            extra_notes: Default::default(),
        },
        None,
        None,
    )
    .unwrap()
    .output_paths[0]
        .clone()
}

#[test]
fn adaptive_level_is_recorded_and_incompressible_data_roundtrips() {
    let tmp = tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();
    let data = make_pseudo_random_bytes(512 * 1024, 17);
    fs::write(source.join("asset.zip"), &data).unwrap();
    let game = ManualAdapter::from_spec(&ManualGameSpec {
        title: "Adaptive".to_owned(),
        install_path: source.clone(),
        executable_rel_path: None,
        version_tag: None,
    }).unwrap();
    let packed = pack_archive(
        &game,
        &ArchiveJobOptions {
            source_dir: source,
            output_dir: tmp.path().join("archive"),
            media_preset: MediaPreset::SingleDrive,
            custom_volume_bytes: None,
            max_chunk_bytes: None,
            compression_level: 19,
            emit_iso: false,
            parity_redundancy_pct: None,
            extra_files: Vec::new(),
            extra_notes: Default::default(),
        },
        None,
        None,
    ).unwrap();
    assert_eq!(packed.manifest.archive.compression_level, -3);
    assert_eq!(inspect_volume(&packed.output_paths[0]).unwrap().archive.compression_level, -3);
    let destination = tmp.path().join("restored");
    restore_archive(
        &RestoreJobOptions {
            volume_one_path: packed.output_paths[0].clone(),
            destination_dir: destination.clone(),
            verify_extracted_files: true,
            register_with_store: false,
            recovery_strategy: coldshelf_core::RestoreRecoveryStrategy::BackupAndRollback,
        },
        &SiblingOnlyVolumeProvider,
        None,
        None,
    ).unwrap();
    assert_eq!(fs::read(destination.join("asset.zip")).unwrap(), data);
}

#[test]
fn corrupt_restore_does_not_replace_existing_files() {
    let tmp = tempdir().unwrap();
    let archive = pack_restore_fixture(tmp.path());
    let checksums = archive.join(".coldshelf/checksums.b3");
    fs::write(&checksums, format!("{}  sub/data.bin\n", "0".repeat(64))).unwrap();
    let destination = tmp.path().join("destination");
    fs::create_dir_all(destination.join("sub")).unwrap();
    fs::write(destination.join("sub/data.bin"), b"existing data").unwrap();

    let result = restore_archive(
        &RestoreJobOptions {
            volume_one_path: archive,
            destination_dir: destination.clone(),
            verify_extracted_files: true,
            register_with_store: false,
            recovery_strategy: coldshelf_core::RestoreRecoveryStrategy::BackupAndRollback,
        },
        &SiblingOnlyVolumeProvider,
        None,
        None,
    );
    assert!(result.is_err());
    assert_eq!(
        fs::read(destination.join("sub/data.bin")).unwrap(),
        b"existing data"
    );
}

#[cfg(unix)]
#[test]
fn restore_rejects_destination_symlinks() {
    use std::os::unix::fs::symlink;
    let tmp = tempdir().unwrap();
    let archive = pack_restore_fixture(tmp.path());
    let destination = tmp.path().join("destination");
    let outside = tmp.path().join("outside");
    fs::create_dir_all(&destination).unwrap();
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("data.bin"), b"outside data").unwrap();
    symlink(&outside, destination.join("sub")).unwrap();

    let result = restore_archive(
        &RestoreJobOptions {
            volume_one_path: archive,
            destination_dir: destination,
            verify_extracted_files: true,
            register_with_store: false,
            recovery_strategy: coldshelf_core::RestoreRecoveryStrategy::BackupAndRollback,
        },
        &SiblingOnlyVolumeProvider,
        None,
        None,
    );
    assert!(result.is_err());
    assert_eq!(fs::read(outside.join("data.bin")).unwrap(), b"outside data");
}

#[cfg(unix)]
#[test]
fn restore_rejects_existing_file_symlink() {
    use std::os::unix::fs::symlink;
    let tmp = tempdir().unwrap();
    let archive = pack_restore_fixture(tmp.path());
    let destination = tmp.path().join("destination");
    let outside = tmp.path().join("outside");
    fs::create_dir_all(destination.join("sub")).unwrap();
    fs::write(&outside, b"outside data").unwrap();
    symlink(&outside, destination.join("sub/data.bin")).unwrap();
    let result = restore_archive(
        &RestoreJobOptions {
            volume_one_path: archive,
            destination_dir: destination,
            verify_extracted_files: true,
            register_with_store: false,
            recovery_strategy: coldshelf_core::RestoreRecoveryStrategy::BackupAndRollback,
        },
        &SiblingOnlyVolumeProvider,
        None,
        None,
    );
    assert!(result.is_err());
    assert_eq!(fs::read(outside).unwrap(), b"outside data");
}

#[cfg(windows)]
#[test]
fn restore_rejects_directory_junctions() {
    let tmp = tempdir().unwrap();
    let archive = pack_restore_fixture(tmp.path());
    let destination = tmp.path().join("destination");
    let outside = tmp.path().join("outside");
    fs::create_dir_all(&destination).unwrap();
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("data.bin"), b"outside data").unwrap();
    let junction = destination.join("sub");
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&junction)
        .arg(&outside)
        .status()
        .unwrap();
    assert!(status.success(), "failed to create test junction");
    let result = restore_archive(
        &RestoreJobOptions {
            volume_one_path: archive,
            destination_dir: destination,
            verify_extracted_files: true,
            register_with_store: false,
            recovery_strategy: coldshelf_core::RestoreRecoveryStrategy::BackupAndRollback,
        },
        &SiblingOnlyVolumeProvider,
        None,
        None,
    );
    assert!(result.is_err());
    assert_eq!(fs::read(outside.join("data.bin")).unwrap(), b"outside data");
    fs::remove_dir(junction).unwrap();
}

#[test]
fn restore_rejects_unsafe_store_metadata() {
    let tmp = tempdir().unwrap();
    let archive = pack_restore_fixture(tmp.path());
    let mut manifest = inspect_volume(&archive).unwrap();
    manifest.store_manifest.snapshot_files = vec!["../escape".to_owned()];
    fs::write(
        archive.join("coldshelf.toml"),
        manifest.to_toml_string().unwrap(),
    )
    .unwrap();
    let options = RestoreJobOptions {
        volume_one_path: archive.clone(),
        destination_dir: tmp.path().join("destination"),
        verify_extracted_files: true,
        register_with_store: true,
        recovery_strategy: coldshelf_core::RestoreRecoveryStrategy::BackupAndRollback,
    };
    assert!(restore_archive(&options, &SiblingOnlyVolumeProvider, None, None).is_err());
    assert!(!tmp.path().join("escape").exists());

    manifest.store_manifest.snapshot_files.clear();
    manifest.game.store = StoreKind::Steam;
    manifest.game.store_app_id = "../../escape".to_owned();
    fs::write(
        archive.join("coldshelf.toml"),
        manifest.to_toml_string().unwrap(),
    )
    .unwrap();
    assert!(restore_archive(&options, &SiblingOnlyVolumeProvider, None, None).is_err());
    assert!(!tmp.path().join("escape.acf").exists());
}

struct MapVolumeProvider {
    volumes: HashMap<u32, PathBuf>,
}

impl VolumeProvider for MapVolumeProvider {
    fn request_volume(
        &self,
        _archive_id: &str,
        _game_title: &str,
        volume_index: u32,
        _total_volumes: u32,
    ) -> coldshelf_core::Result<PathBuf> {
        self.volumes
            .get(&volume_index)
            .cloned()
            .ok_or_else(|| ColdShelfError::VolumeNotFound(format!("vol {volume_index}")))
    }
}

#[test]
fn single_volume_steam_roundtrip_writes_acf_and_matches_bytes() {
    let tmp = tempdir().unwrap();
    let steamapps = tmp.path().join("SteamLibrary/steamapps");
    let game_dir = steamapps.join("common/Space Test");
    create_sample_game_tree(&game_dir);

    fs::write(
        steamapps.join("appmanifest_4242.acf"),
        "\"AppState\"\n{\n\t\"appid\" \"4242\"\n\t\"name\" \"Space Test\"\n\t\"installdir\" \"Space Test\"\n\t\"buildid\" \"998877\"\n}\n",
    )
    .unwrap();

    let game = GameEntry {
        title: "Space Test".to_owned(),
        store: StoreKind::Steam,
        store_app_id: "4242".to_owned(),
        build_version: "998877".to_owned(),
        install_path: game_dir.clone(),
        install_dir_name: "Space Test".to_owned(),
        executable_rel_path: Some("game.exe".to_owned()),
        size_bytes: 650_000,
        platform: Platform::current(),
    };

    let advisor = advise_media(&game_dir, 6).unwrap();
    assert!(advisor.file_count >= 4);

    let archive_out = tmp.path().join("archives");
    let packed = pack_archive(
        &game,
        &ArchiveJobOptions {
            source_dir: game_dir.clone(),
            output_dir: archive_out,
            media_preset: MediaPreset::SingleDrive,
            custom_volume_bytes: None,
            max_chunk_bytes: None,
            compression_level: 3,
            emit_iso: false,
            parity_redundancy_pct: None,
            extra_files: Vec::new(),
            extra_notes: Default::default(),
        },
        None,
        None,
    )
    .unwrap();

    assert_eq!(packed.volume_count, 1);
    assert!(packed.output_paths[0]
        .join("payload/data.tar.zst")
        .is_file());

    let verify = verify_archive(
        &packed.output_paths[0],
        &SiblingOnlyVolumeProvider,
        None,
        None,
    )
    .unwrap();
    assert_eq!(verify.verified_files, 4);
    assert!(verify.stream_blake3_valid);

    let restore_target = tmp.path().join("RestoredSteam/steamapps/common/Space Test");
    let restored = restore_archive(
        &RestoreJobOptions {
            volume_one_path: packed.output_paths[0].clone(),
            destination_dir: restore_target.clone(),
            verify_extracted_files: true,
            register_with_store: true,
        recovery_strategy: coldshelf_core::RestoreRecoveryStrategy::BackupAndRollback,
        },
        &SiblingOnlyVolumeProvider,
        None,
        None,
    )
    .unwrap();

    assert_eq!(restored.restored_files, 4);
    assert_eq!(
        restored
            .post_action
            .as_ref()
            .and_then(|a| a.launch_uri.as_deref()),
        Some("steam://validate/4242")
    );
    assert!(tmp
        .path()
        .join("RestoredSteam/steamapps/appmanifest_4242.acf")
        .is_file());
    assert_eq!(
        fs::read(restore_target.join("assets/pack1.bin")).unwrap(),
        fs::read(game_dir.join("assets/pack1.bin")).unwrap()
    );
}

#[test]
fn multi_volume_and_split_iso_roundtrip_and_corruption_detection() {
    let tmp = tempdir().unwrap();
    let game_dir = tmp.path().join("IndieGame");
    create_sample_game_tree(&game_dir);

    let games = scan_games_isolated(&ScanConfig {
        manual_games: vec![ManualGameSpec {
            title: "Indie Game".to_owned(),
            install_path: game_dir.clone(),
            executable_rel_path: Some("game.exe".to_owned()),
            version_tag: Some("v2.1".to_owned()),
        }],
        ..Default::default()
    });
    assert_eq!(games.len(), 1);
    let game = ManualAdapter::from_spec(&ManualGameSpec {
        title: "Indie Game".to_owned(),
        install_path: game_dir.clone(),
        executable_rel_path: Some("game.exe".to_owned()),
        version_tag: Some("v2.1".to_owned()),
    })
    .unwrap();

    // 1. Multi-volume Split ISO mode (force ~220 KiB per disc so 640 KiB splits across 3 ISOs)
    let iso_out = tmp.path().join("iso_out");
    let iso_pack = pack_archive(
        &game,
        &ArchiveJobOptions {
            source_dir: game_dir.clone(),
            output_dir: iso_out,
            media_preset: MediaPreset::Custom,
            custom_volume_bytes: Some(220 * 1024),
            max_chunk_bytes: Some(150 * 1024),
            compression_level: 1,
            emit_iso: true,
            parity_redundancy_pct: None,
            extra_files: Vec::new(),
            extra_notes: Default::default(),
        },
        None,
        None,
    )
    .unwrap();

    assert!(iso_pack.volume_count >= 2);
    assert!(iso_pack.output_paths[0].ends_with("indie-game/Disk1.iso"));
    assert!(iso_pack.output_paths[1].ends_with("indie-game/Disk2.iso"));

    let m2 = inspect_volume(&iso_pack.output_paths[1]).unwrap();
    assert_eq!(m2.volume.index, 2);
    assert_eq!(m2.archive_id, iso_pack.archive_id);

    // Move Disk2+ to isolated folder so MapVolumeProvider (simulating manual disc swap) is exercised!
    let swap_dir = tmp.path().join("swapped_discs");
    fs::create_dir_all(&swap_dir).unwrap();
    let mut vol_map = HashMap::new();
    for (idx, p) in iso_pack.output_paths.iter().enumerate().skip(1) {
        let dest = swap_dir.join(p.file_name().unwrap());
        fs::rename(p, &dest).unwrap();
        vol_map.insert((idx + 1) as u32, dest);
    }
    let provider = MapVolumeProvider { volumes: vol_map };

    let verify = verify_archive(&iso_pack.output_paths[0], &provider, None, None).unwrap();
    assert_eq!(verify.verified_files, 4);
    assert_eq!(verify.volume_count, iso_pack.volume_count);

    let restored_dir = tmp.path().join("restored_from_iso");
    let restore_res = restore_archive(
        &RestoreJobOptions {
            volume_one_path: iso_pack.output_paths[0].clone(),
            destination_dir: restored_dir.clone(),
            verify_extracted_files: true,
            register_with_store: true,
        recovery_strategy: coldshelf_core::RestoreRecoveryStrategy::BackupAndRollback,
        },
        &provider,
        None,
        None,
    )
    .unwrap();
    assert_eq!(restore_res.restored_files, 4);
    assert_eq!(
        fs::read(restored_dir.join("assets/levels/lvl2.bin")).unwrap(),
        fs::read(game_dir.join("assets/levels/lvl2.bin")).unwrap()
    );

    // 2. Loose single-volume corruption detection check
    let loose_out = tmp.path().join("loose_out");
    let loose_pack = pack_archive(
        &game,
        &ArchiveJobOptions {
            source_dir: game_dir,
            output_dir: loose_out,
            media_preset: MediaPreset::SingleDrive,
            custom_volume_bytes: None,
            max_chunk_bytes: None,
            compression_level: 1,
            emit_iso: false,
            parity_redundancy_pct: None,
            extra_files: Vec::new(),
            extra_notes: Default::default(),
        },
        None,
        None,
    )
    .unwrap();
    let chunk_path = loose_pack.output_paths[0].join("payload/data.tar.zst");
    let mut corrupted = fs::read(&chunk_path).unwrap();
    corrupted[0] ^= 0xFF;
    fs::write(&chunk_path, corrupted).unwrap();

    let err = verify_archive(
        &loose_pack.output_paths[0],
        &SiblingOnlyVolumeProvider,
        None,
        None,
    )
    .unwrap_err();
    assert!(matches!(err, ColdShelfError::ChecksumMismatch { .. }));
}

#[test]
fn parity_pack_bitrot_repair_and_syncback_roundtrip() {
    let tmp = tempdir().unwrap();
    let game_dir = tmp.path().join("ParitySyncGame");
    create_sample_game_tree(&game_dir);

    let game = GameEntry {
        title: "Parity Sync Game".to_owned(),
        store: StoreKind::Manual,
        store_app_id: "parity-sync-1".to_owned(),
        build_version: "1.0.0".to_owned(),
        install_path: game_dir.clone(),
        install_dir_name: "ParitySyncGame".to_owned(),
        executable_rel_path: Some("game.exe".to_owned()),
        size_bytes: 650_000,
        platform: Platform::current(),
    };

    // 1. Pack with 20% Reed-Solomon GF(2^8) parity
    let shelf = tmp.path().join("Shelf");
    let packed = pack_archive(
        &game,
        &ArchiveJobOptions {
            source_dir: game_dir.clone(),
            output_dir: shelf,
            media_preset: MediaPreset::SingleDrive,
            custom_volume_bytes: None,
            max_chunk_bytes: None,
            compression_level: 3,
            emit_iso: false,
            parity_redundancy_pct: Some(20),
            extra_files: Vec::new(),
            extra_notes: Default::default(),
        },
        None,
        None,
    )
    .unwrap();
    let vol1 = &packed.output_paths[0];

    let healthy = scan_shelf_health(vol1).unwrap();
    assert_eq!(healthy.status, ShelfHealthStatus::Healthy);

    // 2. Simulate bit-rot in payload archive chunk and verify repair + restore
    let chunk_path = vol1.join("payload/data.tar.zst");
    let mut bytes = fs::read(&chunk_path).unwrap();
    let len = bytes.len();
    for b in &mut bytes[len / 4..len / 4 + 128] {
        *b ^= 0xAA;
    }
    fs::write(&chunk_path, bytes).unwrap();

    let damaged = scan_shelf_health(vol1).unwrap();
    assert_eq!(damaged.status, ShelfHealthStatus::DamagedRepairable);

    let repair = repair_shelf_volume(vol1).unwrap();
    assert!(repair.repaired);
    assert_eq!(repair.final_status, ShelfHealthStatus::Healthy);

    verify_archive(vol1, &SiblingOnlyVolumeProvider, None, None).unwrap();

    // 3. Mutate live install (DLC added + exe updated) and Sync-Back into archive
    fs::write(game_dir.join("game.exe"), b"MZ-PATCHED-V2").unwrap();
    fs::write(game_dir.join("dlc_pack.bin"), b"BONUS-LEVEL-DATA").unwrap();

    let diff = compute_sync_diff(&game_dir, vol1, Some("2.0.0")).unwrap();
    assert_eq!(diff.added_files, vec!["dlc_pack.bin"]);
    assert_eq!(diff.modified_files, vec!["game.exe"]);

    let mut v2_game = game.clone();
    v2_game.build_version = "2.0.0".to_owned();
    let sync_res = apply_sync_back(&v2_game, vol1, 3, Some(20), false, None, None).unwrap();
    assert_eq!(sync_res.added_count, 1);
    assert_eq!(sync_res.modified_count, 1);
    assert!(sync_res.parity_regenerated);

    assert_eq!(
        scan_shelf_health(vol1).unwrap().status,
        ShelfHealthStatus::Healthy
    );
    verify_archive(vol1, &SiblingOnlyVolumeProvider, None, None).unwrap();

    let restored = tmp.path().join("RestoredAfterSync");
    restore_archive(
        &RestoreJobOptions {
            volume_one_path: vol1.clone(),
            destination_dir: restored.clone(),
            verify_extracted_files: true,
            register_with_store: false,
            recovery_strategy: coldshelf_core::RestoreRecoveryStrategy::BackupAndRollback,
        },
        &SiblingOnlyVolumeProvider,
        None,
        None,
    )
    .unwrap();
    assert_eq!(
        fs::read(restored.join("game.exe")).unwrap(),
        b"MZ-PATCHED-V2"
    );
    assert_eq!(
        fs::read(restored.join("dlc_pack.bin")).unwrap(),
        b"BONUS-LEVEL-DATA"
    );
}

#[test]
fn extras_pack_list_preview_and_iso_roundtrip() {
    let tmp = tempdir().unwrap();
    let game_dir = tmp.path().join("ExtrasGame");
    create_sample_game_tree(&game_dir);

    let extras_src = tmp.path().join("extras_src");
    fs::create_dir_all(&extras_src).unwrap();
    let pdf_path = extras_src.join("manual.pdf");
    let png_path = extras_src.join("world_map.png");
    let txt_path = extras_src.join("hints.txt");
    fs::write(&pdf_path, b"%PDF-1.4\n%Mock Manual\n%%EOF\n").unwrap();
    fs::write(&png_path, b"\x89PNG\r\n\x1a\nFAKEPNG").unwrap();
    fs::write(&txt_path, b"Up Up Down Down").unwrap();

    let game = GameEntry {
        title: "Extras Quest".to_owned(),
        store: StoreKind::Manual,
        store_app_id: "extras-quest".to_owned(),
        build_version: "1.0".to_owned(),
        install_path: game_dir.clone(),
        install_dir_name: "ExtrasGame".to_owned(),
        executable_rel_path: Some("game.exe".to_owned()),
        size_bytes: 650_000,
        platform: Platform::current(),
    };

    // 1. Loose folder archive with extras
    let loose_out = tmp.path().join("loose_extras");
    let loose = pack_archive(
        &game,
        &ArchiveJobOptions {
            source_dir: game_dir.clone(),
            output_dir: loose_out,
            media_preset: MediaPreset::SingleDrive,
            custom_volume_bytes: None,
            max_chunk_bytes: None,
            compression_level: 3,
            emit_iso: false,
            parity_redundancy_pct: None,
            extra_files: vec![pdf_path.clone(), png_path.clone(), txt_path.clone()],
            extra_notes: [(txt_path.clone(), "Save location: Documents".to_owned())].into_iter().collect(),
        },
        None,
        None,
    )
    .unwrap();
    let vol1 = &loose.output_paths[0];
    let extras = list_archive_extras(vol1).unwrap();
    assert_eq!(extras.len(), 3);
    assert_eq!(extras.iter().find(|e| e.file_name == "hints.txt").unwrap().note.as_deref(), Some("Save location: Documents"));
    assert!(extras.iter().find(|e| e.file_name == "world_map.png").unwrap().note.is_none());
    let (mime_pdf, pdf_bytes) =
        read_archive_extra_bytes(vol1, ".coldshelf/extras/manual.pdf").unwrap();
    assert_eq!(mime_pdf, "application/pdf");
    assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
    let (mime_txt, txt_bytes) =
        read_archive_extra_bytes(vol1, ".coldshelf/extras/hints.txt").unwrap();
    assert_eq!(mime_txt, "text/plain; charset=utf-8");
    assert_eq!(txt_bytes, b"Up Up Down Down");
    assert!(read_archive_extra_bytes(vol1, "../coldshelf.toml").is_err());

    verify_archive(vol1, &SiblingOnlyVolumeProvider, None, None).unwrap();

    // 2. ISO archive with extras
    let iso_out = tmp.path().join("iso_extras");
    let iso_pack = pack_archive(
        &game,
        &ArchiveJobOptions {
            source_dir: game_dir,
            output_dir: iso_out,
            media_preset: MediaPreset::SingleDrive,
            custom_volume_bytes: None,
            max_chunk_bytes: None,
            compression_level: 1,
            emit_iso: true,
            parity_redundancy_pct: None,
            extra_files: vec![pdf_path, png_path, txt_path.clone()],
            extra_notes: [(txt_path, "Save location: Documents".to_owned())].into_iter().collect(),
        },
        None,
        None,
    )
    .unwrap();
    let iso1 = &iso_pack.output_paths[0];
    let iso_extras = list_archive_extras(iso1).unwrap();
    assert_eq!(iso_extras.len(), 3);
    assert_eq!(iso_extras.iter().find(|e| e.file_name == "hints.txt").unwrap().note.as_deref(), Some("Save location: Documents"));
    let (_mime, iso_png) =
        read_archive_extra_bytes(iso1, ".coldshelf/extras/world_map.png").unwrap();
    assert_eq!(iso_png, b"\x89PNG\r\n\x1a\nFAKEPNG");

    let restored_dir = tmp.path().join("restored_extras_iso");
    restore_archive(
        &RestoreJobOptions {
            volume_one_path: iso1.clone(),
            destination_dir: restored_dir,
            verify_extracted_files: true,
            register_with_store: false,
            recovery_strategy: coldshelf_core::RestoreRecoveryStrategy::BackupAndRollback,
        },
        &SiblingOnlyVolumeProvider,
        None,
        None,
    )
    .unwrap();
}

#[test]
fn multi_game_vault_pack_append_inspect_verify_and_single_restore_roundtrip() {
    let tmp = tempdir().unwrap();
    let g1_dir = tmp.path().join("VaultGame1");
    let g2_dir = tmp.path().join("VaultGame2");
    create_sample_game_tree(&g1_dir);
    create_sample_game_tree(&g2_dir);
    fs::write(g2_dir.join("game2_unique.txt"), b"SECOND-GAME-UNIQUE").unwrap();

    let game1 = GameEntry {
        title: "Half-Life".to_owned(),
        store: StoreKind::Manual,
        store_app_id: "hl1".to_owned(),
        build_version: "1.0".to_owned(),
        install_path: g1_dir,
        install_dir_name: "VaultGame1".to_owned(),
        executable_rel_path: Some("game.exe".to_owned()),
        size_bytes: 650_000,
        platform: Platform::current(),
    };
    let game2 = GameEntry {
        title: "Half-Life 2".to_owned(),
        store: StoreKind::Manual,
        store_app_id: "hl2".to_owned(),
        build_version: "2.0".to_owned(),
        install_path: g2_dir.clone(),
        install_dir_name: "VaultGame2".to_owned(),
        executable_rel_path: Some("game.exe".to_owned()),
        size_bytes: 650_020,
        platform: Platform::current(),
    };

    let vault_root = tmp.path().join("VaultDrive");
    let res1 = pack_games_into_vault(
        &VaultPackOptions {
            vault_root: vault_root.clone(),
            vault_label: "Valve Vault #01".to_owned(),
            games: vec![game1],
            compression_level: 3,
            parity_redundancy_pct: None,
            enforce_removable_policy: false,
        },
        None,
        None,
    )
    .unwrap();
    assert_eq!(res1.total_games_in_vault, 1);

    // Append Game 2 to the existing Vault without overwriting Game 1
    let res2 = pack_games_into_vault(
        &VaultPackOptions {
            vault_root: vault_root.clone(),
            vault_label: "Valve Vault #01".to_owned(),
            games: vec![game2],
            compression_level: 3,
            parity_redundancy_pct: None,
            enforce_removable_policy: false,
        },
        None,
        None,
    )
    .unwrap();
    assert_eq!(res2.total_games_in_vault, 2);

    let inspected = inspect_vault(&vault_root).unwrap();
    assert_eq!(inspected.game_count, 2);
    assert_eq!(inspected.vault_label, "Valve Vault #01");

    // Both contained sub-archives must verify and restore cleanly as standalone ColdShelf volumes
    for vg in &inspected.games {
        verify_archive(&vg.full_path, &SiblingOnlyVolumeProvider, None, None).unwrap();
    }

    let g2_summary = inspected
        .games
        .iter()
        .find(|g| g.title == "Half-Life 2")
        .unwrap();
    let restored_g2 = tmp.path().join("RestoredG2");
    restore_archive(
        &RestoreJobOptions {
            volume_one_path: g2_summary.full_path.clone(),
            destination_dir: restored_g2.clone(),
            verify_extracted_files: true,
            register_with_store: false,
            recovery_strategy: coldshelf_core::RestoreRecoveryStrategy::BackupAndRollback,
        },
        &SiblingOnlyVolumeProvider,
        None,
        None,
    )
    .unwrap();
    assert_eq!(
        fs::read(restored_g2.join("game2_unique.txt")).unwrap(),
        b"SECOND-GAME-UNIQUE"
    );
    assert_eq!(
        fs::read(restored_g2.join("assets/pack1.bin")).unwrap(),
        fs::read(g2_dir.join("assets/pack1.bin")).unwrap()
    );
}
