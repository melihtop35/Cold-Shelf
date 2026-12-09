use coldshelf_core::restore::{
    preview_game_restore_with_progress, rollback_restore_operation_with_progress,
};
use coldshelf_core::restore::saves::{
    preview_save_restore_with_override, restore_save_set_with_recovery,
};
use coldshelf_core::save_backups::{
    create_save_backup, preview_save_backup_restore, restore_save_backup_with_recovery,
};
use coldshelf_core::{
    acknowledge_restore_operation, inspect_volume, list_restore_operations, pack_archive,
    pack_archive_with_saves, preview_game_restore, restore_archive_with_recovery,
    resume_restore_operation_with_hook, rollback_restore_operation_with_hook, ArchiveJobOptions,
    ColdShelfError, GameEntry, ManualAdapter, ManualGameSpec, MediaPreset, Platform,
    ProgressReporter, RecoveryProbeOverride, RestoreFaultHook, RestoreHookPoint, RestoreJobOptions,
    RestoreOperationStage, RestoreRecoveryStrategy, SiblingOnlyVolumeProvider, StoreKind,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tempfile::tempdir;

struct FailOnHook<F>
where
    F: Fn(&RestoreHookPoint) -> bool + Send + Sync,
{
    predicate: F,
    armed: AtomicBool,
}

impl<F> FailOnHook<F>
where
    F: Fn(&RestoreHookPoint) -> bool + Send + Sync,
{
    fn once(predicate: F) -> Self {
        Self {
            predicate,
            armed: AtomicBool::new(true),
        }
    }
}

impl<F> RestoreFaultHook for FailOnHook<F>
where
    F: Fn(&RestoreHookPoint) -> bool + Send + Sync,
{
    fn on_point(&self, point: &RestoreHookPoint) -> coldshelf_core::Result<()> {
        if self.armed.load(Ordering::SeqCst) && (self.predicate)(point) {
            self.armed.store(false, Ordering::SeqCst);
            return Err(ColdShelfError::InvalidInput(format!(
                "injected fault at {point:?}"
            )));
        }
        Ok(())
    }
}

fn pack_multi_file_game(root: &Path) -> (PathBuf, BTreeMap<String, Vec<u8>>) {
    let source = root.join("src_game");
    fs::create_dir_all(source.join("sub/deep")).unwrap();
    fs::create_dir_all(source.join("newonly")).unwrap();

    let mut expected = BTreeMap::new();
    let files = [
        ("alpha.bin", b"new-alpha-payload".to_vec()),
        ("sub/beta.bin", b"new-beta-payload".to_vec()),
        ("sub/deep/gamma.bin", b"new-gamma-payload".to_vec()),
        ("newonly/delta.bin", b"new-delta-payload".to_vec()),
    ];
    for (rel, data) in files {
        fs::write(source.join(rel), &data).unwrap();
        expected.insert(rel.to_owned(), data);
    }

    let game = ManualAdapter::from_spec(&ManualGameSpec {
        title: "Recovery Test Game".to_owned(),
        install_path: source.clone(),
        executable_rel_path: Some("alpha.bin".to_owned()),
        version_tag: Some("1.0".to_owned()),
    })
    .unwrap();

    let packed = pack_archive(
        &game,
        &ArchiveJobOptions {
            source_dir: source,
            output_dir: root.join("archive_out"),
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

    (packed.output_paths[0].clone(), expected)
}

fn seed_destination_with_conflicts_and_unrelated(dest: &Path) {
    fs::create_dir_all(dest.join("sub")).unwrap();
    fs::create_dir_all(dest.join("unrelated_dir/nested")).unwrap();
    fs::write(dest.join("alpha.bin"), b"original-alpha").unwrap();
    fs::write(dest.join("sub/beta.bin"), b"original-beta").unwrap();
    fs::write(dest.join("unrelated_root.txt"), b"keep-root-forever").unwrap();
    fs::write(
        dest.join("unrelated_dir/nested/keep.dat"),
        b"keep-nested-forever",
    )
    .unwrap();
}

fn assert_destination_matches_original_and_unrelated(dest: &Path) {
    assert_eq!(fs::read(dest.join("alpha.bin")).unwrap(), b"original-alpha");
    assert_eq!(
        fs::read(dest.join("sub/beta.bin")).unwrap(),
        b"original-beta"
    );
    assert!(!dest.join("sub/deep/gamma.bin").exists());
    assert!(!dest.join("sub/deep").exists());
    assert!(!dest.join("newonly/delta.bin").exists());
    assert!(!dest.join("newonly").exists());
    assert_eq!(
        fs::read(dest.join("unrelated_root.txt")).unwrap(),
        b"keep-root-forever"
    );
    assert_eq!(
        fs::read(dest.join("unrelated_dir/nested/keep.dat")).unwrap(),
        b"keep-nested-forever"
    );
}

fn assert_destination_matches_restored_and_unrelated(
    dest: &Path,
    expected: &BTreeMap<String, Vec<u8>>,
) {
    for (rel, bytes) in expected {
        assert_eq!(&fs::read(dest.join(rel)).unwrap(), bytes, "file {rel}");
    }
    assert_eq!(
        fs::read(dest.join("unrelated_root.txt")).unwrap(),
        b"keep-root-forever"
    );
    assert_eq!(
        fs::read(dest.join("unrelated_dir/nested/keep.dat")).unwrap(),
        b"keep-nested-forever"
    );
}

#[test]
fn game_restore_interrupted_during_staging_rolls_back_and_resumes() {
    let tmp = tempdir().unwrap();
    let (archive, expected) = pack_multi_file_game(tmp.path());
    let base = tmp.path().join("journal");
    let dest = tmp.path().join("dest");
    seed_destination_with_conflicts_and_unrelated(&dest);

    let hook = FailOnHook::once(|pt| matches!(pt, RestoreHookPoint::DuringStaging { file_index: 1 }));
    let opts = RestoreJobOptions {
        volume_one_path: archive,
        destination_dir: dest.clone(),
        verify_extracted_files: true,
        register_with_store: false,
        recovery_strategy: RestoreRecoveryStrategy::BackupAndRollback,
    };
    let err = restore_archive_with_recovery(
        &opts,
        Some(&base),
        &SiblingOnlyVolumeProvider,
        None,
        None,
        Some(&hook),
        None,
    )
    .unwrap_err();
    assert!(err.to_string().contains("injected fault"));
    assert_destination_matches_original_and_unrelated(&dest);

    let ops = list_restore_operations(&base).unwrap();
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0].stage, RestoreOperationStage::Failed);
    assert!(ops[0].can_rollback);
    assert!(ops[0].can_resume);

    let res = resume_restore_operation_with_hook(
        &base,
        &ops[0].id,
        &SiblingOnlyVolumeProvider,
        None,
        None,
        None,
    )
    .unwrap();
    assert_eq!(res.action, "resume");
    assert_destination_matches_restored_and_unrelated(&dest, &expected);
    assert!(list_restore_operations(&base).unwrap().is_empty());

    // Now test rollback from Staging failure on a fresh destination
    let dest2 = tmp.path().join("dest2");
    seed_destination_with_conflicts_and_unrelated(&dest2);
    let hook2 = FailOnHook::once(|pt| matches!(pt, RestoreHookPoint::DuringStaging { file_index: 0 }));
    let opts2 = RestoreJobOptions {
        destination_dir: dest2.clone(),
        ..opts
    };
    let _ = restore_archive_with_recovery(
        &opts2,
        Some(&base),
        &SiblingOnlyVolumeProvider,
        None,
        None,
        Some(&hook2),
        None,
    )
    .unwrap_err();
    let ops2 = list_restore_operations(&base).unwrap();
    let rb = rollback_restore_operation_with_hook(&base, &ops2[0].id, None).unwrap();
    assert_eq!(rb.action, "rollback");
    assert_eq!(rb.restored_original_files, 0);
    assert_destination_matches_original_and_unrelated(&dest2);
    assert!(list_restore_operations(&base).unwrap().is_empty());
}

#[test]
fn game_restore_interrupted_at_staged_verified_and_after_backup_before_write() {
    let tmp = tempdir().unwrap();
    let (archive, expected) = pack_multi_file_game(tmp.path());
    let base = tmp.path().join("journal");

    // Case A: StagedVerified interruption -> resume installs directly from stage
    let dest_a = tmp.path().join("dest_a");
    seed_destination_with_conflicts_and_unrelated(&dest_a);
    let hook_a = FailOnHook::once(|pt| matches!(pt, RestoreHookPoint::AfterStagedVerified));
    let opts_a = RestoreJobOptions {
        volume_one_path: archive.clone(),
        destination_dir: dest_a.clone(),
        verify_extracted_files: true,
        register_with_store: false,
        recovery_strategy: RestoreRecoveryStrategy::BackupAndRollback,
    };
    assert!(restore_archive_with_recovery(
        &opts_a,
        Some(&base),
        &SiblingOnlyVolumeProvider,
        None,
        None,
        Some(&hook_a),
        None,
    )
    .is_err());
    assert_destination_matches_original_and_unrelated(&dest_a);
    let ops_a = list_restore_operations(&base).unwrap();
    assert!(ops_a[0].can_resume && ops_a[0].can_rollback);
    resume_restore_operation_with_hook(
        &base,
        &ops_a[0].id,
        &SiblingOnlyVolumeProvider,
        None,
        None,
        None,
    )
    .unwrap();
    assert_destination_matches_restored_and_unrelated(&dest_a, &expected);

    // Case B: Interrupted AFTER backing up alpha.bin and BEFORE writing new alpha.bin
    let dest_b = tmp.path().join("dest_b");
    seed_destination_with_conflicts_and_unrelated(&dest_b);
    let hook_b = FailOnHook::once(|pt| {
        matches!(
            pt,
            RestoreHookPoint::AfterBackupBeforeInstall { file_index: 0, .. }
        )
    });
    let opts_b = RestoreJobOptions {
        destination_dir: dest_b.clone(),
        ..opts_a
    };
    assert!(restore_archive_with_recovery(
        &opts_b,
        Some(&base),
        &SiblingOnlyVolumeProvider,
        None,
        None,
        Some(&hook_b),
        None,
    )
    .is_err());
    // alpha.bin was moved to backup and not yet replaced!
    assert!(!dest_b.join("alpha.bin").exists());
    let ops_b = list_restore_operations(&base).unwrap();
    let rb = rollback_restore_operation_with_hook(&base, &ops_b[0].id, None).unwrap();
    assert_eq!(rb.restored_original_files, 1);
    assert_destination_matches_original_and_unrelated(&dest_b);
}

#[test]
fn game_restore_interrupted_mid_install_with_readonly_file_rolls_back_and_resumes() {
    let tmp = tempdir().unwrap();
    let (archive, expected) = pack_multi_file_game(tmp.path());
    let base = tmp.path().join("journal");

    // Case A: Mid-install rollback with read-only conflicting file + nested unrelated files
    let dest_rb = tmp.path().join("dest_rb");
    seed_destination_with_conflicts_and_unrelated(&dest_rb);
    let mut perms = fs::metadata(dest_rb.join("alpha.bin")).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(dest_rb.join("alpha.bin"), perms).unwrap();

    let hook_rb =
        FailOnHook::once(|pt| matches!(pt, RestoreHookPoint::AfterInstallFile { file_index: 1, .. }));
    let opts = RestoreJobOptions {
        volume_one_path: archive.clone(),
        destination_dir: dest_rb.clone(),
        verify_extracted_files: true,
        register_with_store: false,
        recovery_strategy: RestoreRecoveryStrategy::BackupAndRollback,
    };
    assert!(restore_archive_with_recovery(
        &opts,
        Some(&base),
        &SiblingOnlyVolumeProvider,
        None,
        None,
        Some(&hook_rb),
        None,
    )
    .is_err());

    let ops = list_restore_operations(&base).unwrap();
    assert_eq!(ops.len(), 1);
    assert!(ops[0].installed_files >= 2);
    assert!(ops[0].backed_up_files >= 1);

    let rb = rollback_restore_operation_with_hook(&base, &ops[0].id, None).unwrap();
    assert!(rb.restored_original_files >= 1);
    assert!(rb.cleaned_workspace);
    assert_destination_matches_original_and_unrelated(&dest_rb);
    assert!(list_restore_operations(&base).unwrap().is_empty());

    // Case B: Mid-install resume finishes remaining files byte-for-byte
    let dest_res = tmp.path().join("dest_res");
    seed_destination_with_conflicts_and_unrelated(&dest_res);
    let hook_res =
        FailOnHook::once(|pt| matches!(pt, RestoreHookPoint::AfterInstallFile { file_index: 1, .. }));
    let opts_res = RestoreJobOptions {
        destination_dir: dest_res.clone(),
        ..opts
    };
    assert!(restore_archive_with_recovery(
        &opts_res,
        Some(&base),
        &SiblingOnlyVolumeProvider,
        None,
        None,
        Some(&hook_res),
        None,
    )
    .is_err());
    let ops_res = list_restore_operations(&base).unwrap();
    let out = resume_restore_operation_with_hook(
        &base,
        &ops_res[0].id,
        &SiblingOnlyVolumeProvider,
        None,
        None,
        None,
    )
    .unwrap();
    assert_eq!(out.installed_files, 4);
    assert_destination_matches_restored_and_unrelated(&dest_res, &expected);
    assert!(list_restore_operations(&base).unwrap().is_empty());
}

#[test]
fn game_restore_interrupted_during_steam_registration_and_rollback_interrupted_mid_rollback() {
    let tmp = tempdir().unwrap();
    let steamapps = tmp.path().join("SteamLib/steamapps");
    let src_game = steamapps.join("common/SpaceGame");
    fs::create_dir_all(&src_game).unwrap();
    fs::write(src_game.join("game.exe"), b"new-steam-exe").unwrap();
    fs::write(
        steamapps.join("appmanifest_999.acf"),
        "\"AppState\"\n{\n\t\"appid\" \"999\"\n\t\"name\" \"SpaceGame\"\n\t\"installdir\" \"SpaceGame\"\n\t\"buildid\" \"200\"\n}\n",
    )
    .unwrap();
    let game = GameEntry {
        title: "SpaceGame".to_owned(),
        store: StoreKind::Steam,
        store_app_id: "999".to_owned(),
        build_version: "200".to_owned(),
        install_path: src_game,
        install_dir_name: "SpaceGame".to_owned(),
        executable_rel_path: Some("game.exe".to_owned()),
        size_bytes: 13,
        platform: Platform::current(),
    };
    let packed = pack_archive(
        &game,
        &ArchiveJobOptions {
            source_dir: game.install_path.clone(),
            output_dir: tmp.path().join("arch"),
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

    let base = tmp.path().join("journal");
    let dest_steamapps = tmp.path().join("TargetSteam/steamapps");
    let dest = dest_steamapps.join("common/SpaceGame");
    fs::create_dir_all(&dest).unwrap();
    fs::write(dest.join("game.exe"), b"old-steam-exe").unwrap();
    fs::write(dest_steamapps.join("appmanifest_999.acf"), b"old-acf-data").unwrap();

    let hook = FailOnHook::once(|pt| matches!(pt, RestoreHookPoint::BeforeStoreRegister));
    let opts = RestoreJobOptions {
        volume_one_path: packed.output_paths[0].clone(),
        destination_dir: dest.clone(),
        verify_extracted_files: true,
        register_with_store: true,
        recovery_strategy: RestoreRecoveryStrategy::BackupAndRollback,
    };
    assert!(restore_archive_with_recovery(
        &opts,
        Some(&base),
        &SiblingOnlyVolumeProvider,
        None,
        None,
        Some(&hook),
        None,
    )
    .is_err());

    let ops = list_restore_operations(&base).unwrap();
    // Inject a fault mid-rollback, verify RollingBack prevents resume and retry rollback succeeds!
    let rb_hook =
        FailOnHook::once(|pt| matches!(pt, RestoreHookPoint::DuringRollback { file_index: 0, .. }));
    assert!(rollback_restore_operation_with_hook(&base, &ops[0].id, Some(&rb_hook)).is_err());
    let mid_rb_ops = list_restore_operations(&base).unwrap();
    assert_eq!(mid_rb_ops[0].stage, RestoreOperationStage::RollingBack);
    assert!(!mid_rb_ops[0].can_resume);
    assert!(mid_rb_ops[0].can_rollback);

    rollback_restore_operation_with_hook(&base, &mid_rb_ops[0].id, None).unwrap();
    assert_eq!(fs::read(dest.join("game.exe")).unwrap(), b"old-steam-exe");
    assert_eq!(
        fs::read(dest_steamapps.join("appmanifest_999.acf")).unwrap(),
        b"old-acf-data"
    );
}

#[test]
fn insufficient_space_and_unsupported_filesystems_are_reported_and_never_mutate_destination() {
    let tmp = tempdir().unwrap();
    let (archive, expected) = pack_multi_file_game(tmp.path());
    let base = tmp.path().join("journal");
    let dest = tmp.path().join("dest");
    seed_destination_with_conflicts_and_unrelated(&dest);

    // 1. Insufficient space preflight and execution block before modifying destination
    let low_space = RecoveryProbeOverride {
        available_bytes: Some(Some(8)),
        ..Default::default()
    };
    let opts = RestoreJobOptions {
        volume_one_path: archive.clone(),
        destination_dir: dest.clone(),
        verify_extracted_files: true,
        register_with_store: false,
        recovery_strategy: RestoreRecoveryStrategy::BackupAndRollback,
    };
    let space_err = restore_archive_with_recovery(
        &opts,
        Some(&base),
        &SiblingOnlyVolumeProvider,
        None,
        None,
        None,
        Some(&low_space),
    )
    .unwrap_err();
    assert!(matches!(space_err, ColdShelfError::InsufficientSpace { .. }));
    assert_destination_matches_original_and_unrelated(&dest);
    assert!(list_restore_operations(&base).unwrap().is_empty());

    // 2. Unsupported network filesystem reports explicit reason and blocks BackupAndRollback
    let cifs = RecoveryProbeOverride {
        filesystem_type: Some("cifs".to_owned()),
        ..Default::default()
    };
    let unsupp_err = restore_archive_with_recovery(
        &opts,
        Some(&base),
        &SiblingOnlyVolumeProvider,
        None,
        None,
        None,
        Some(&cifs),
    )
    .unwrap_err();
    assert!(matches!(unsupp_err, ColdShelfError::UnsupportedRecovery { .. }));
    assert_destination_matches_original_and_unrelated(&dest);

    // 3. Cross-filesystem staging is reported & blocked for BackupAndRollback
    let cross_fs = RecoveryProbeOverride {
        same_filesystem_staging: Some(false),
        ..Default::default()
    };
    assert!(matches!(
        restore_archive_with_recovery(
            &opts,
            Some(&base),
            &SiblingOnlyVolumeProvider,
            None,
            None,
            None,
            Some(&cross_fs),
        )
        .unwrap_err(),
        ColdShelfError::UnsupportedRecovery { .. }
    ));

    // 4. DirectReplaceNoRollback proceeds on cifs and marks recovery_supported=false if interrupted
    let hook =
        FailOnHook::once(|pt| matches!(pt, RestoreHookPoint::AfterInstallFile { file_index: 0, .. }));
    let direct_opts = RestoreJobOptions {
        recovery_strategy: RestoreRecoveryStrategy::DirectReplaceNoRollback,
        ..opts
    };
    assert!(restore_archive_with_recovery(
        &direct_opts,
        Some(&base),
        &SiblingOnlyVolumeProvider,
        None,
        None,
        Some(&hook),
        Some(&cifs),
    )
    .is_err());
    let ops = list_restore_operations(&base).unwrap();
    assert_eq!(ops.len(), 1);
    assert!(!ops[0].recovery_supported);
    assert!(!ops[0].can_rollback);
    assert!(!ops[0].can_resume);
    assert!(ops[0]
        .unsupported_reason
        .as_deref()
        .is_some_and(|r| r.contains("cifs")));
    acknowledge_restore_operation(&base, &ops[0].id).unwrap();

    // Clean full direct restore works when uninterrupted
    let dest_clean = tmp.path().join("dest_clean");
    seed_destination_with_conflicts_and_unrelated(&dest_clean);
    restore_archive_with_recovery(
        &RestoreJobOptions {
            destination_dir: dest_clean.clone(),
            ..direct_opts
        },
        Some(&base),
        &SiblingOnlyVolumeProvider,
        None,
        None,
        None,
        Some(&cifs),
    )
    .unwrap();
    assert_destination_matches_restored_and_unrelated(&dest_clean, &expected);
    assert!(preview_game_restore(&archive, &dest_clean).unwrap().recovery.destination_exists);
}

#[test]
fn recovery_failure_preserves_state_and_unrelated_files_until_repaired() {
    let tmp = tempdir().unwrap();
    let (archive, _) = pack_multi_file_game(tmp.path());
    let base = tmp.path().join("journal");
    let dest = tmp.path().join("dest");
    seed_destination_with_conflicts_and_unrelated(&dest);

    let hook =
        FailOnHook::once(|pt| matches!(pt, RestoreHookPoint::AfterInstallFile { file_index: 1, .. }));
    let opts = RestoreJobOptions {
        volume_one_path: archive,
        destination_dir: dest.clone(),
        verify_extracted_files: true,
        register_with_store: false,
        recovery_strategy: RestoreRecoveryStrategy::BackupAndRollback,
    };
    assert!(restore_archive_with_recovery(
        &opts,
        Some(&base),
        &SiblingOnlyVolumeProvider,
        None,
        None,
        Some(&hook),
        None,
    )
    .is_err());

    let ops = list_restore_operations(&base).unwrap();
    let ws = ops[0].workspace_dir.clone().unwrap();

    // Case 1: Tamper with a staged file -> Resume fails with RecoveryFailed, preserving backup & journal!
    let staged_gamma = ws.join("stage/sub/deep/gamma.bin");
    let saved_gamma = fs::read(&staged_gamma).unwrap();
    fs::write(&staged_gamma, b"corrupted-stage").unwrap();
    let resume_err = resume_restore_operation_with_hook(
        &base,
        &ops[0].id,
        &SiblingOnlyVolumeProvider,
        None,
        None,
        None,
    )
    .unwrap_err();
    assert!(matches!(resume_err, ColdShelfError::RecoveryFailed { .. }));
    assert_eq!(list_restore_operations(&base).unwrap().len(), 1);
    assert_eq!(
        fs::read(dest.join("unrelated_root.txt")).unwrap(),
        b"keep-root-forever"
    );
    fs::write(&staged_gamma, saved_gamma).unwrap();

    // Case 2: Hide backup of alpha.bin -> Rollback fails with RecoveryFailed and retains journal & remaining backups!
    let bkp_alpha = ws.join("backup/alpha.bin");
    let hidden_alpha = tmp.path().join("hidden_alpha.bin");
    fs::rename(&bkp_alpha, &hidden_alpha).unwrap();
    let rb_err = rollback_restore_operation_with_hook(&base, &ops[0].id, None).unwrap_err();
    assert!(matches!(rb_err, ColdShelfError::RecoveryFailed { .. }));
    assert_eq!(list_restore_operations(&base).unwrap().len(), 1);
    assert_eq!(
        fs::read(dest.join("unrelated_root.txt")).unwrap(),
        b"keep-root-forever"
    );

    // Put backup back and retry rollback -> succeeds cleanly!
    fs::rename(&hidden_alpha, &bkp_alpha).unwrap();
    rollback_restore_operation_with_hook(&base, &ops[0].id, None).unwrap();
    assert_destination_matches_original_and_unrelated(&dest);
    assert!(list_restore_operations(&base).unwrap().is_empty());
}

#[test]
fn archive_save_and_independent_save_backup_interrupted_mid_install_rollback_and_resume() {
    let tmp = tempdir().unwrap();
    let base = tmp.path().join("journal");
    let game_src = tmp.path().join("game_src");
    fs::create_dir_all(&game_src).unwrap();
    fs::write(game_src.join("game.exe"), b"exe").unwrap();

    let save_src = tmp.path().join("save_src");
    fs::create_dir_all(save_src.join("slots")).unwrap();
    fs::write(save_src.join("slot1.sav"), b"archived-save-1").unwrap();
    fs::write(save_src.join("slots/slot2.sav"), b"archived-save-2").unwrap();

    let game = ManualAdapter::from_spec(&ManualGameSpec {
        title: "Save Recovery Game".to_owned(),
        install_path: game_src.clone(),
        executable_rel_path: None,
        version_tag: None,
    })
    .unwrap();

    let packed = pack_archive_with_saves(
        &game,
        &ArchiveJobOptions {
            source_dir: game_src,
            output_dir: tmp.path().join("arch"),
            media_preset: MediaPreset::SingleDrive,
            custom_volume_bytes: None,
            max_chunk_bytes: None,
            compression_level: 1,
            emit_iso: false,
            parity_redundancy_pct: None,
            extra_files: Vec::new(),
            extra_notes: Default::default(),
        },
        std::slice::from_ref(&save_src),
        None,
        None,
    )
    .unwrap();
    let vol1 = &packed.output_paths[0];

    // Check unsupported hard-link / low-space save preflight
    let fat32 = RecoveryProbeOverride {
        filesystem_type: Some("FAT32".to_owned()),
        supports_hard_links: Some(false),
        ..Default::default()
    };
    let save_dest = tmp.path().join("save_dest");
    fs::create_dir_all(&save_dest).unwrap();
    fs::write(save_dest.join("slot1.sav"), b"current-save-1").unwrap();
    fs::write(save_dest.join("unrelated.sav"), b"keep-me-safe").unwrap();
    let unsupp_preview = preview_save_restore_with_override(vol1, 0, &save_dest, Some(&fat32)).unwrap();
    assert!(!unsupp_preview.recovery.supports_rollback);
    assert!(!unsupp_preview.recovery.supports_hard_links);
    assert!(restore_save_set_with_recovery(
        vol1,
        0,
        &save_dest,
        &unsupp_preview.token,
        Some(&base),
        None,
        Some(&fat32),
    )
    .is_err());
    assert_eq!(fs::read(save_dest.join("slot1.sav")).unwrap(), b"current-save-1");

    // 1. Archive save restore interrupted after installing file 0 -> Rollback restores original + cleans new + cleans safety
    let preview = preview_save_restore_with_override(vol1, 0, &save_dest, None).unwrap();
    assert!(preview.recovery.supports_rollback);
    let save_hook =
        FailOnHook::once(|pt| matches!(pt, RestoreHookPoint::AfterInstallFile { file_index: 0, .. }));
    assert!(restore_save_set_with_recovery(
        vol1,
        0,
        &save_dest,
        &preview.token,
        Some(&base),
        Some(&save_hook),
        None,
    )
    .is_err());

    let ops = list_restore_operations(&base).unwrap();
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0].kind, "save");
    assert!(ops[0].can_rollback && ops[0].can_resume);
    let rb = rollback_restore_operation_with_hook(&base, &ops[0].id, None).unwrap();
    assert_eq!(rb.restored_original_files, 1);
    assert_eq!(fs::read(save_dest.join("slot1.sav")).unwrap(), b"current-save-1");
    assert_eq!(fs::read(save_dest.join("unrelated.sav")).unwrap(), b"keep-me-safe");
    assert!(!save_dest.join("slots/slot2.sav").exists());

    // 2. Independent versioned save backup interrupted mid-install -> Resume completes cleanly
    let backup_root = tmp.path().join("save_backups");
    let backup = create_save_backup(&backup_root, &game, &[save_src], Some("v1")).unwrap();
    let bkp_preview = preview_save_backup_restore(&backup.backup_path, 0, &save_dest).unwrap();
    let bkp_hook =
        FailOnHook::once(|pt| matches!(pt, RestoreHookPoint::AfterInstallFile { file_index: 0, .. }));
    assert!(restore_save_backup_with_recovery(
        &backup.backup_path,
        0,
        &save_dest,
        &bkp_preview.token,
        Some(&base),
        Some(&bkp_hook),
        None,
    )
    .is_err());

    let ops_bkp = list_restore_operations(&base).unwrap();
    assert_eq!(ops_bkp.len(), 1);
    let resumed = resume_restore_operation_with_hook(
        &base,
        &ops_bkp[0].id,
        &SiblingOnlyVolumeProvider,
        None,
        None,
        None,
    )
    .unwrap();
    assert_eq!(resumed.installed_files, 2);
    assert_eq!(fs::read(save_dest.join("slot1.sav")).unwrap(), b"archived-save-1");
    assert_eq!(
        fs::read(save_dest.join("slots/slot2.sav")).unwrap(),
        b"archived-save-2"
    );
    assert_eq!(fs::read(save_dest.join("unrelated.sav")).unwrap(), b"keep-me-safe");
    assert!(list_restore_operations(&base).unwrap().is_empty());
}

struct CrashOnFirstInstallHook;
impl RestoreFaultHook for CrashOnFirstInstallHook {
    fn on_point(&self, point: &RestoreHookPoint) -> coldshelf_core::Result<()> {
        if matches!(point, RestoreHookPoint::AfterInstallFile { file_index: 0, .. }) {
            std::process::exit(42);
        }
        Ok(())
    }
}

#[test]
fn child_process_crash_during_restore_helper() {
    let Some(root_str) = std::env::var_os("COLDSHELF_TEST_CRASH_RESTORE_ROOT") else {
        return;
    };
    let root = PathBuf::from(root_str);
    let archive = root.join("archive_out").join(
        fs::read_dir(root.join("archive_out"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .file_name(),
    );
    // Support direct vol_001 or single archive dir
    let vol1 = if archive.join("coldshelf.toml").is_file() {
        archive
    } else {
        let mut found = archive.clone();
        for e in walkdir::WalkDir::new(&archive).max_depth(3) {
            let e = e.unwrap();
            if e.file_name() == "coldshelf.toml" {
                found = e.path().parent().unwrap().to_path_buf();
                break;
            }
        }
        found
    };
    let _ = inspect_volume(&vol1).unwrap();
    let opts = RestoreJobOptions {
        volume_one_path: vol1,
        destination_dir: root.join("dest"),
        verify_extracted_files: true,
        register_with_store: false,
        recovery_strategy: RestoreRecoveryStrategy::BackupAndRollback,
    };
    let _ = restore_archive_with_recovery(
        &opts,
        Some(&root.join("journal")),
        &SiblingOnlyVolumeProvider,
        None,
        None,
        Some(&CrashOnFirstInstallHook),
        None,
    );
}

#[test]
fn real_process_crash_mid_game_install_rolls_back_cleanly() {
    let tmp = tempdir().unwrap();
    let _ = pack_multi_file_game(tmp.path());
    let dest = tmp.path().join("dest");
    seed_destination_with_conflicts_and_unrelated(&dest);
    let base = tmp.path().join("journal");

    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("child_process_crash_during_restore_helper")
        .env("COLDSHELF_TEST_CRASH_RESTORE_ROOT", tmp.path())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(42));

    let ops = list_restore_operations(&base).unwrap();
    assert_eq!(ops.len(), 1);
    assert!(!ops[0].active);
    assert_eq!(ops[0].stage, RestoreOperationStage::Installing);
    assert!(ops[0].can_rollback);
    assert!(ops[0].can_resume);

    rollback_restore_operation_with_hook(&base, &ops[0].id, None).unwrap();
    assert_destination_matches_original_and_unrelated(&dest);
    assert!(list_restore_operations(&base).unwrap().is_empty());
}

#[derive(Default)]
struct RecordingPreviewProgress {
    events: Mutex<Vec<(String, u64, u64, String)>>,
}

impl ProgressReporter for RecordingPreviewProgress {
    fn on_progress(&self, phase: &str, current: u64, total: u64, current_item: &str) {
        self.events.lock().unwrap().push((
            phase.to_owned(),
            current,
            total,
            current_item.to_owned(),
        ));
    }
}

#[test]
fn preview_game_restore_tree_scan_reports_progress_and_preserves_readonly_guarantees() {
    let tmp = tempdir().unwrap();
    let source = tmp.path().join("many_files_game");
    for d in 0..8 {
        fs::create_dir_all(source.join(format!("dir_{d:02}/nested"))).unwrap();
    }
    let total_files = 720usize;
    for i in 0..total_files {
        let dir_idx = i % 8;
        let rel = format!("dir_{dir_idx:02}/nested/asset_{i:04}.dat");
        fs::write(source.join(&rel), format!("archive-payload-{i:04}")).unwrap();
    }

    let game = ManualAdapter::from_spec(&ManualGameSpec {
        title: "ManyFilesGame".to_owned(),
        install_path: source.clone(),
        executable_rel_path: Some("dir_00/nested/asset_0000.dat".to_owned()),
        version_tag: Some("1.0".to_owned()),
    })
    .unwrap();
    let archive_out = tmp.path().join("archive_out");
    let packed = pack_archive(
        &game,
        &ArchiveJobOptions {
            source_dir: source,
            output_dir: archive_out,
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
    let vol1 = packed.output_paths[0].clone();

    let dest = tmp.path().join("dest");
    // Populate only dir_00..dir_05 so dir_06..dir_07 are missing subtrees (tests subtree skip),
    // and add 540 real conflicts to test sorting & MAX_PREVIEW_CONFLICTS=500 truncation cleanly.
    let mut expected_conflicts = Vec::new();
    let mut expected_conflict_bytes = 0u64;
    for i in 0..total_files {
        let dir_idx = i % 8;
        if dir_idx >= 6 {
            continue;
        }
        let rel = format!("dir_{dir_idx:02}/nested/asset_{i:04}.dat");
        let full = dest.join(&rel);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        let data = b"old-dest-data".to_vec();
        expected_conflict_bytes += data.len() as u64;
        fs::write(&full, &data).unwrap();
        expected_conflicts.push(rel);
    }
    expected_conflicts.sort();
    fs::write(dest.join("unrelated.keep"), b"untouched").unwrap();

    let recorder = RecordingPreviewProgress::default();
    let preview = preview_game_restore_with_progress(&vol1, &dest, None, Some(&recorder)).unwrap();

    assert_eq!(preview.file_count, total_files);
    assert_eq!(preview.conflict_count, 540);
    assert_eq!(preview.conflicts.len(), 500);
    assert_eq!(preview.conflicts, expected_conflicts[..500]);
    assert_eq!(preview.recovery.conflict_bytes, expected_conflict_bytes);

    let events = recorder.events.lock().unwrap();
    assert!(events.iter().any(|(phase, _, _, _)| phase == "reading_checksums"));
    let scan_events: Vec<_> = events
        .iter()
        .filter(|(phase, _, _, _)| phase == "scanning_conflicts")
        .collect();
    assert!(!scan_events.is_empty());
    assert_eq!(scan_events.last().unwrap().1, total_files as u64);
    assert_eq!(scan_events.last().unwrap().2, total_files as u64);
    assert!(events
        .iter()
        .any(|(phase, _, _, _)| phase == "probing_filesystem"));

    // Read-only guarantee: unrelated and existing files remain untouched, no .coldshelf-op-* created
    assert_eq!(fs::read(dest.join("unrelated.keep")).unwrap(), b"untouched");
    assert_eq!(
        fs::read(dest.join("dir_00/nested/asset_0000.dat")).unwrap(),
        b"old-dest-data"
    );
    let temp_ops: Vec<_> = fs::read_dir(&dest)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with(".coldshelf-op-"))
        .collect();
    assert!(temp_ops.is_empty());

    // Blocked parent component (file occupying directory path) still returns Err
    let blocked = tmp.path().join("blocked_dest");
    fs::create_dir_all(&blocked).unwrap();
    fs::write(blocked.join("dir_00"), b"not-a-directory").unwrap();
    assert!(preview_game_restore_with_progress(&vol1, &blocked, None, None).is_err());
}

#[test]
fn restore_and_rollback_emit_multiphase_percentage_progress_events() {
    let tmp = tempdir().unwrap();
    let (archive, expected) = pack_multi_file_game(tmp.path());
    let base = tmp.path().join("journal");
    let dest = tmp.path().join("dest");
    seed_destination_with_conflicts_and_unrelated(&dest);

    let recorder = RecordingPreviewProgress::default();
    let opts = RestoreJobOptions {
        volume_one_path: archive.clone(),
        destination_dir: dest.clone(),
        verify_extracted_files: true,
        register_with_store: false,
        recovery_strategy: RestoreRecoveryStrategy::BackupAndRollback,
    };
    restore_archive_with_recovery(
        &opts,
        Some(&base),
        &SiblingOnlyVolumeProvider,
        Some(&recorder),
        None,
        None,
        None,
    )
    .unwrap();
    assert_destination_matches_restored_and_unrelated(&dest, &expected);

    {
        let events = recorder.events.lock().unwrap();
        let file_count = expected.len() as u64;
        for phase in [
            "preparing_backup",
            "backing_up_and_installing",
            "cleaning_workspace",
        ] {
            let phase_events: Vec<_> = events.iter().filter(|(p, _, _, _)| p == phase).collect();
            assert!(!phase_events.is_empty(), "missing progress events for {phase}");
            let last = phase_events.last().unwrap();
            assert_eq!(last.1, last.2, "{phase} did not finish at 100%");
            if phase != "cleaning_workspace" {
                assert_eq!(last.2, file_count, "{phase} total did not match file count");
            }
        }
    }

    // Now test rollback progress reporting after an interrupted restore
    let dest_rb = tmp.path().join("dest_rb");
    seed_destination_with_conflicts_and_unrelated(&dest_rb);
    let hook = FailOnHook::once(|pt| {
        matches!(pt, RestoreHookPoint::AfterInstallFile { file_index: 1, .. })
    });
    assert!(restore_archive_with_recovery(
        &RestoreJobOptions {
            destination_dir: dest_rb.clone(),
            ..opts
        },
        Some(&base),
        &SiblingOnlyVolumeProvider,
        None,
        None,
        Some(&hook),
        None,
    )
    .is_err());

    let ops = list_restore_operations(&base).unwrap();
    assert_eq!(ops.len(), 1);
    let rb_recorder = RecordingPreviewProgress::default();
    rollback_restore_operation_with_progress(&base, &ops[0].id, Some(&rb_recorder), None).unwrap();
    assert_destination_matches_original_and_unrelated(&dest_rb);

    let rb_events = rb_recorder.events.lock().unwrap();
    for phase in ["rolling_back", "cleaning_workspace"] {
        let phase_events: Vec<_> = rb_events.iter().filter(|(p, _, _, _)| p == phase).collect();
        assert!(!phase_events.is_empty(), "missing rollback events for {phase}");
        let last = phase_events.last().unwrap();
        assert_eq!(last.1, last.2, "{phase} did not finish at 100%");
    }
}
