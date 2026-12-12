use super::*;
use chrono::{TimeZone, Utc};
use coldshelf_core::{
    pack_archive, repair_shelf_volume, ArchiveJobOptions, ColdShelfCatalog, GameEntry, MediaPreset,
    PackResult, Platform, ShelfArchiveRecord, StoreKind,
};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use tempfile::tempdir;
use walkdir::WalkDir;

fn incompressible_bytes(len: usize, seed: u64) -> Vec<u8> {
    let mut state = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut out = vec![0u8; len];
    for chunk in out.chunks_mut(8) {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let bytes = state.to_le_bytes();
        let take = chunk.len().min(8);
        chunk[..take].copy_from_slice(&bytes[..take]);
    }
    out
}

fn create_test_archive(
    root: &Path,
    name: &str,
    payload_bytes: usize,
    custom_volume_bytes: Option<u64>,
    parity_pct: Option<u8>,
) -> PackResult {
    let src = root.join(format!("src_{name}"));
    let out = root.join(format!("out_{name}"));
    fs::create_dir_all(&src).unwrap();
    fs::write(
        src.join("game.bin"),
        incompressible_bytes(payload_bytes, name.len() as u64 + 17),
    )
    .unwrap();

    let game = GameEntry {
        title: format!("Test Game {name}"),
        store: StoreKind::Manual,
        store_app_id: format!("app-{name}"),
        build_version: "1.0".to_owned(),
        install_path: src.clone(),
        install_dir_name: format!("Game_{name}"),
        executable_rel_path: None,
        size_bytes: payload_bytes as u64,
        platform: Platform::current(),
    };

    let media_preset = if custom_volume_bytes.is_some() {
        MediaPreset::Custom
    } else {
        MediaPreset::SingleDrive
    };

    pack_archive(
        &game,
        &ArchiveJobOptions {
            source_dir: src,
            output_dir: out,
            media_preset,
            custom_volume_bytes,
            max_chunk_bytes: None,
            compression_level: 1,
            emit_iso: false,
            parity_redundancy_pct: parity_pct,
            extra_files: Vec::new(),
            extra_notes: Default::default(),
        },
        None,
        None,
    )
    .unwrap()
}

fn register_pack_in_catalog(
    catalog: &ColdShelfCatalog,
    name: &str,
    pack: &PackResult,
    archived_at: chrono::DateTime<Utc>,
) {
    let record = ShelfArchiveRecord {
        archive_id: pack.archive_id.clone(),
        store: StoreKind::Manual,
        store_app_id: format!("app-{name}"),
        title: format!("Test Game {name}"),
        build_version: "1.0".to_owned(),
        media_label: format!("Media-{name}"),
        shelf_id: Some("Shelf-A".to_owned()),
        volume_count: pack.volume_count,
        original_size_bytes: pack.original_size_bytes,
        compressed_size_bytes: pack.compressed_size_bytes,
        archive_path: pack.output_paths[0].to_string_lossy().into_owned(),
        archived_at,
        vault_id: None,
        vault_label: None,
    };
    catalog.upsert_shelf_archive(&record).unwrap();
}

fn snapshot_tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut map = BTreeMap::new();
    for entry in WalkDir::new(root) {
        let entry = entry.unwrap();
        if entry.file_type().is_file() {
            let rel = entry.path().strip_prefix(root).unwrap().to_path_buf();
            map.insert(rel, fs::read(entry.path()).unwrap());
        }
    }
    map
}

fn first_payload_chunk(vol_dir: &Path) -> PathBuf {
    let payload_dir = vol_dir.join("payload");
    let mut files: Vec<PathBuf> = fs::read_dir(&payload_dir)
        .unwrap()
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    files
        .into_iter()
        .next()
        .expect("archive volume must contain at least one payload chunk")
}

fn flip_first_byte(path: &Path) {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap();
    let mut buf = [0u8; 1];
    file.read_exact(&mut buf).unwrap();
    buf[0] ^= 0xFF;
    file.seek(SeekFrom::Start(0)).unwrap();
    file.write_all(&buf).unwrap();
    file.sync_all().unwrap();
}

#[test]
fn disconnected_media_reports_unavailable_and_preserves_prior_verification_without_marking_healthy() {
    let temp = tempdir().unwrap();
    let base = temp.path().join("app");
    let catalog_path = base.join("catalog.sqlite");
    fs::create_dir_all(&base).unwrap();
    let catalog = ColdShelfCatalog::open(&catalog_path).unwrap();

    let t0 = Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap();
    let pack = create_test_archive(temp.path(), "offline", 64 * 1024, None, Some(20));
    register_pack_in_catalog(&catalog, "offline", &pack, t0);

    // Pretend this location was previously verified before unplugging the drive.
    let canonical = fs::canonicalize(&pack.output_paths[0]).unwrap();
    catalog
        .record_archive_verification(canonical.to_str().unwrap(), &pack.archive_id, t0)
        .unwrap();

    // Simulate disconnecting media by removing/renaming the archive folder.
    fs::rename(
        &pack.output_paths[0],
        temp.path().join("disconnected_offline"),
    )
    .unwrap();

    let policy = PeriodicVerificationPolicy {
        enabled: true,
        interval_days: 7,
        max_archives_per_run: 5,
        include_parity_scan: true,
    };
    let t1 = Utc.with_ymd_and_hms(2026, 2, 1, 12, 0, 0).unwrap();
    let status = run_periodic_verification_pass(
        &base,
        &catalog_path,
        &policy,
        t1,
        &AtomicBool::new(false),
        false,
        false,
    )
    .unwrap();

    assert_eq!(status.unavailable_count, 1);
    assert_eq!(status.healthy_count, 0);
    assert_eq!(status.verified_no_parity_count, 0);
    assert_eq!(status.entries.len(), 1);
    assert_eq!(
        status.entries[0].outcome,
        ArchivePeriodicOutcome::UnavailableMedia
    );
    assert_eq!(status.entries[0].last_verified_at, Some(t0.to_rfc3339()));
}

#[test]
fn incomplete_multivolume_set_reports_missing_volumes_and_is_never_healthy() {
    let temp = tempdir().unwrap();
    let base = temp.path().join("app");
    let catalog_path = base.join("catalog.sqlite");
    fs::create_dir_all(&base).unwrap();
    let catalog = ColdShelfCatalog::open(&catalog_path).unwrap();

    let t0 = Utc.with_ymd_and_hms(2026, 1, 5, 10, 0, 0).unwrap();
    let pack = create_test_archive(
        temp.path(),
        "multivol",
        450 * 1024,
        Some(200 * 1024),
        Some(10),
    );
    assert!(pack.volume_count >= 2, "Expected at least 2 volumes");
    register_pack_in_catalog(&catalog, "multivol", &pack, t0);

    // Delete Volume 2 to simulate missing disc / incomplete multi-volume set.
    fs::remove_dir_all(&pack.output_paths[1]).unwrap();

    let policy = PeriodicVerificationPolicy {
        enabled: true,
        interval_days: 7,
        max_archives_per_run: 5,
        include_parity_scan: true,
    };
    let status = run_periodic_verification_pass(
        &base,
        &catalog_path,
        &policy,
        t0,
        &AtomicBool::new(false),
        false,
        true,
    )
    .unwrap();

    assert_eq!(status.missing_volumes_count, 1);
    assert_eq!(status.healthy_count, 0);
    assert_eq!(status.entries.len(), 1);
    assert_eq!(
        status.entries[0].outcome,
        ArchivePeriodicOutcome::MissingVolumes
    );
    assert!(status.entries[0].missing_volumes.contains(&2));
}

#[test]
fn payload_verification_failure_without_parity_marks_failed_and_does_not_record_timestamp() {
    let temp = tempdir().unwrap();
    let base = temp.path().join("app");
    let catalog_path = base.join("catalog.sqlite");
    fs::create_dir_all(&base).unwrap();
    let catalog = ColdShelfCatalog::open(&catalog_path).unwrap();

    let t0 = Utc.with_ymd_and_hms(2026, 1, 10, 8, 0, 0).unwrap();
    let pack = create_test_archive(temp.path(), "corrupt_nopar", 64 * 1024, None, None);
    register_pack_in_catalog(&catalog, "corrupt_nopar", &pack, t0);

    flip_first_byte(&first_payload_chunk(&pack.output_paths[0]));

    let policy = PeriodicVerificationPolicy {
        enabled: true,
        interval_days: 30,
        max_archives_per_run: 5,
        include_parity_scan: false,
    };
    let status = run_periodic_verification_pass(
        &base,
        &catalog_path,
        &policy,
        t0,
        &AtomicBool::new(false),
        false,
        true,
    )
    .unwrap();

    assert_eq!(status.failed_count, 1);
    assert_eq!(status.healthy_count, 0);
    assert_eq!(
        status.entries[0].outcome,
        ArchivePeriodicOutcome::VerificationFailed
    );
    assert_eq!(status.entries[0].last_verified_at, None);
    assert!(status.entries[0].detail.is_some());
}

#[test]
fn repairable_and_unrepairable_damage_leave_unrelated_archive_byte_identical() {
    let temp = tempdir().unwrap();
    let base = temp.path().join("app");
    let catalog_path = base.join("catalog.sqlite");
    fs::create_dir_all(&base).unwrap();
    let catalog = ColdShelfCatalog::open(&catalog_path).unwrap();

    let t0 = Utc.with_ymd_and_hms(2026, 1, 15, 9, 0, 0).unwrap();
    let pack_a = create_test_archive(temp.path(), "repairable", 64 * 1024, None, Some(20));
    let pack_b = create_test_archive(temp.path(), "unrelated", 64 * 1024, None, Some(20));
    let pack_c = create_test_archive(temp.path(), "unrepairable", 64 * 1024, None, Some(10));

    register_pack_in_catalog(&catalog, "repairable", &pack_a, t0);
    register_pack_in_catalog(&catalog, "unrelated", &pack_b, t0);
    register_pack_in_catalog(&catalog, "unrepairable", &pack_c, t0);

    let unrelated_root = temp.path().join("out_unrelated");
    let unrelated_before = snapshot_tree(&unrelated_root);

    // 1) Corrupt 1 byte in archive_a (single shard -> repairable)
    flip_first_byte(&first_payload_chunk(&pack_a.output_paths[0]));

    // 2) Corrupt payload AND all parity shards in archive_c (-> unrepairable)
    let c_chunk = first_payload_chunk(&pack_c.output_paths[0]);
    let c_len = fs::metadata(&c_chunk).unwrap().len() as usize;
    fs::write(&c_chunk, vec![0x00u8; c_len]).unwrap();
    for item in fs::read_dir(pack_c.output_paths[0].join(".coldshelf/parity")).unwrap() {
        let path = item.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            let plen = fs::metadata(&path).unwrap().len() as usize;
            fs::write(&path, vec![0x00u8; plen]).unwrap();
        }
    }

    let policy = PeriodicVerificationPolicy {
        enabled: true,
        interval_days: 30,
        max_archives_per_run: 10,
        include_parity_scan: true,
    };
    let status = run_periodic_verification_pass(
        &base,
        &catalog_path,
        &policy,
        t0,
        &AtomicBool::new(false),
        false,
        true,
    )
    .unwrap();

    assert_eq!(status.healthy_count, 1);
    assert_eq!(status.repairable_count, 1);
    assert_eq!(status.unrepairable_count, 1);

    let by_id: HashMap<String, ArchivePeriodicOutcome> = status
        .entries
        .iter()
        .map(|e| (e.archive_id.clone(), e.outcome))
        .collect();
    assert_eq!(
        by_id.get(&pack_a.archive_id),
        Some(&ArchivePeriodicOutcome::DamagedRepairable)
    );
    assert_eq!(
        by_id.get(&pack_b.archive_id),
        Some(&ArchivePeriodicOutcome::Healthy)
    );
    assert_eq!(
        by_id.get(&pack_c.archive_id),
        Some(&ArchivePeriodicOutcome::DamagedUnrepairable)
    );

    // Repair archive_a and confirm periodic scan sees it return to Healthy
    let repair = repair_shelf_volume(&pack_a.output_paths[0]).unwrap();
    assert!(repair.repaired);

    let t1 = Utc.with_ymd_and_hms(2026, 1, 16, 9, 0, 0).unwrap();
    let after_repair = run_periodic_verification_pass(
        &base,
        &catalog_path,
        &policy,
        t1,
        &AtomicBool::new(false),
        false,
        true,
    )
    .unwrap();
    assert_eq!(after_repair.healthy_count, 2);
    assert_eq!(after_repair.repairable_count, 0);
    assert_eq!(after_repair.unrepairable_count, 1);

    // Unrelated archive must be 100% byte-for-byte identical.
    assert_eq!(snapshot_tree(&unrelated_root), unrelated_before);
}

#[test]
fn periodic_policy_is_opt_in_bounds_batch_size_rotates_oldest_and_defers_on_active_jobs() {
    let default_policy = PeriodicVerificationPolicy::default();
    assert!(!default_policy.enabled);

    let temp = tempdir().unwrap();
    let base = temp.path().join("app");
    let catalog_path = base.join("catalog.sqlite");
    fs::create_dir_all(&base).unwrap();
    let catalog = ColdShelfCatalog::open(&catalog_path).unwrap();

    let t0 = Utc.with_ymd_and_hms(2026, 2, 1, 10, 0, 0).unwrap();
    let p1 = create_test_archive(temp.path(), "rot1", 32 * 1024, None, None);
    let p2 = create_test_archive(temp.path(), "rot2", 32 * 1024, None, None);
    let p3 = create_test_archive(temp.path(), "rot3", 32 * 1024, None, None);
    register_pack_in_catalog(&catalog, "rot1", &p1, t0);
    register_pack_in_catalog(&catalog, "rot2", &p2, t0 + chrono::Duration::seconds(10));
    register_pack_in_catalog(&catalog, "rot3", &p3, t0 + chrono::Duration::seconds(20));

    // Disabled policy with force_run=false touches nothing.
    let disabled_status = run_periodic_verification_pass(
        &base,
        &catalog_path,
        &default_policy,
        t0,
        &AtomicBool::new(false),
        false,
        false,
    )
    .unwrap();
    assert!(!disabled_status.enabled);
    assert_eq!(disabled_status.checked_count, 0);
    assert_eq!(disabled_status.last_run_at, None);

    // Enabled policy with active jobs defers without running verification.
    let enabled_policy = PeriodicVerificationPolicy {
        enabled: true,
        interval_days: 7,
        max_archives_per_run: 1,
        include_parity_scan: false,
    };
    let deferred = run_periodic_verification_pass(
        &base,
        &catalog_path,
        &enabled_policy,
        t0,
        &AtomicBool::new(false),
        true,
        false,
    )
    .unwrap();
    assert_eq!(deferred.deferred_reason.as_deref(), Some("active_jobs"));
    assert_eq!(deferred.checked_count, 0);
    assert_eq!(deferred.last_run_at, None);

    // Pass 1: verifies only 1 archive (oldest never-verified: rot1) and defers the remaining 2.
    let pass1 = run_periodic_verification_pass(
        &base,
        &catalog_path,
        &enabled_policy,
        t0,
        &AtomicBool::new(false),
        false,
        false,
    )
    .unwrap();
    assert_eq!(pass1.deferred_reason, None);
    assert_eq!(pass1.checked_count, 1);
    assert_eq!(pass1.deferred_count, 2);
    assert_eq!(pass1.verified_no_parity_count, 1);
    assert_eq!(pass1.entries[0].archive_id, p1.archive_id);

    // Before interval_days elapses, non-forced run skips and returns previous state.
    let too_soon = run_periodic_verification_pass(
        &base,
        &catalog_path,
        &enabled_policy,
        t0 + chrono::Duration::days(2),
        &AtomicBool::new(false),
        false,
        false,
    )
    .unwrap();
    assert_eq!(too_soon.last_run_at, Some(t0.timestamp()));

    // Pass 2 after 7 days: picks next never-verified archive (rot2) and retains rot1's prior entry.
    let t2 = t0 + chrono::Duration::days(7);
    let pass2 = run_periodic_verification_pass(
        &base,
        &catalog_path,
        &enabled_policy,
        t2,
        &AtomicBool::new(false),
        false,
        false,
    )
    .unwrap();
    assert_eq!(pass2.checked_count, 1);
    assert_eq!(pass2.verified_no_parity_count, 2);
    assert!(pass2.entries.iter().any(|e| e.archive_id == p2.archive_id));
    assert!(pass2.entries.iter().any(|e| e.archive_id == p1.archive_id));
}
