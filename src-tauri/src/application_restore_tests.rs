use super::*;

#[test]
fn restore_waits_for_other_instances_and_preserves_a_safety_backup() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source");
    let target = temp.path().join("target");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&target).unwrap();
    let mut source_catalog = ColdShelfCatalog::open(&source.join("catalog.sqlite")).unwrap();
    source_catalog
        .record_local_game_activity(&["steam:new".into()], 1000, 100)
        .unwrap();
    drop(source_catalog);
    let source_settings = AppSettings {
        language: "en".into(),
        ..AppSettings::default()
    };
    let backup = temp.path().join("source.backup");
    application_backup::create(
        &source,
        &source.join("catalog.sqlite"),
        &source_settings,
        &backup,
    )
    .unwrap();
    let mut old = ColdShelfCatalog::open(&target.join("catalog.sqlite")).unwrap();
    old.record_local_game_activity(&["steam:old".into()], 2000, 200)
        .unwrap();
    drop(old);
    let old_settings = AppSettings {
        language: "tr".into(),
        ..AppSettings::default()
    };
    fs::write(
        target.join("settings.json"),
        serde_json::to_vec(&old_settings).unwrap(),
    )
    .unwrap();

    let (other_instance, _) = acquire(&target).unwrap();
    fs::copy(&backup, target.join(PENDING)).unwrap();
    assert!(acquire(&target).is_err());
    drop(other_instance);
    let (_lock, result) = acquire(&target).unwrap();
    let result = result.unwrap();
    assert!(result.success, "{}", result.detail);
    assert!(result.safety_backup.unwrap().is_file());
    let restored = ColdShelfCatalog::open(&target.join("catalog.sqlite")).unwrap();
    assert!(restored
        .get_local_game_activity("steam:new")
        .unwrap()
        .is_some());
    assert!(restored
        .get_local_game_activity("steam:old")
        .unwrap()
        .is_none());
    let restored_settings = read_current_settings(&target).unwrap();
    assert_eq!(restored_settings.language, "en");
    assert!(!target.join(PENDING).exists());
    assert!(!target.join(JOURNAL).exists());
}

#[test]
fn interrupted_swap_rolls_back_before_launch() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path();
    let stage = base.join(".restore-stage-test");
    fs::create_dir(&stage).unwrap();
    fs::write(stage.join("old-catalog.sqlite"), b"old catalog").unwrap();
    fs::write(stage.join("old-settings.json"), b"old settings").unwrap();
    fs::write(base.join("catalog.sqlite"), b"new catalog").unwrap();
    fs::write(base.join("settings.json"), b"new settings").unwrap();
    let journal = Journal {
        stage: ".restore-stage-test".into(),
        catalog_existed: true,
        settings_existed: true,
        safety_backup: "before-restore.backup".into(),
    };
    fs::write(base.join(JOURNAL), serde_json::to_vec(&journal).unwrap()).unwrap();
    let (_lock, result) = acquire(base).unwrap();
    assert!(!result.unwrap().success);
    assert_eq!(
        fs::read(base.join("catalog.sqlite")).unwrap(),
        b"old catalog"
    );
    assert_eq!(
        fs::read(base.join("settings.json")).unwrap(),
        b"old settings"
    );
    assert!(!base.join(JOURNAL).exists());
}

#[test]
fn rollback_handles_each_partial_swap_and_missing_original_settings() {
    for phase in 0..=4 {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();
        let stage = base.join(".restore-stage-test");
        fs::create_dir(&stage).unwrap();
        let catalog = base.join("catalog.sqlite");
        let settings = base.join("settings.json");
        fs::write(&catalog, b"old catalog").unwrap();
        fs::write(&settings, b"old settings").unwrap();
        if phase >= 1 {
            fs::rename(&catalog, stage.join("old-catalog.sqlite")).unwrap();
        }
        if phase >= 2 {
            fs::write(&catalog, b"new catalog").unwrap();
        }
        if phase >= 3 {
            fs::rename(&settings, stage.join("old-settings.json")).unwrap();
        }
        if phase >= 4 {
            fs::write(&settings, b"new settings").unwrap();
        }
        let journal = Journal {
            stage: ".restore-stage-test".into(),
            catalog_existed: true,
            settings_existed: true,
            safety_backup: "backup".into(),
        };
        fs::write(base.join(JOURNAL), serde_json::to_vec(&journal).unwrap()).unwrap();
        rollback(base, &journal).unwrap();
        assert_eq!(fs::read(catalog).unwrap(), b"old catalog", "phase {phase}");
        assert_eq!(
            fs::read(settings).unwrap(),
            b"old settings",
            "phase {phase}"
        );
    }

    let temp = tempfile::tempdir().unwrap();
    let base = temp.path();
    fs::create_dir(base.join(".restore-stage-test")).unwrap();
    fs::write(base.join("settings.json"), b"new settings").unwrap();
    fs::write(base.join(JOURNAL), b"journal").unwrap();
    let journal = Journal {
        stage: ".restore-stage-test".into(),
        catalog_existed: false,
        settings_existed: false,
        safety_backup: "backup".into(),
    };
    rollback(base, &journal).unwrap();
    assert!(!base.join("settings.json").exists());
}

#[test]
fn restore_aborts_on_insufficient_space_without_modifying_existing_data() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source");
    let target = temp.path().join("target");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&target).unwrap();
    ColdShelfCatalog::open(&source.join("catalog.sqlite")).unwrap();
    let backup = temp.path().join("source.backup");
    application_backup::create(
        &source,
        &source.join("catalog.sqlite"),
        &AppSettings::default(),
        &backup,
    )
    .unwrap();

    let mut existing = ColdShelfCatalog::open(&target.join("catalog.sqlite")).unwrap();
    existing
        .record_local_game_activity(&["steam:keep".into()], 500, 10)
        .unwrap();
    drop(existing);
    let existing_settings = AppSettings {
        language: "tr".into(),
        ..AppSettings::default()
    };
    fs::write(
        target.join("settings.json"),
        serde_json::to_vec(&existing_settings).unwrap(),
    )
    .unwrap();
    fs::copy(&backup, target.join(PENDING)).unwrap();

    let (err, safety) = install_with_space_check(&target, |_| Some(1024)).unwrap_err();
    assert!(err.contains("Insufficient free space"), "{err}");
    assert!(safety.is_none());

    let check = ColdShelfCatalog::open(&target.join("catalog.sqlite")).unwrap();
    assert!(check.get_local_game_activity("steam:keep").unwrap().is_some());
    assert_eq!(read_current_settings(&target).unwrap().language, "tr");
}

#[test]
fn restore_disables_scheduled_backup_and_retention_and_surfaces_safety_backup_on_post_safety_error() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source");
    let target = temp.path().join("target");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&target).unwrap();
    ColdShelfCatalog::open(&source.join("catalog.sqlite")).unwrap();

    let backup = temp.path().join("source.backup");
    application_backup::create(
        &source,
        &source.join("catalog.sqlite"),
        &AppSettings {
            scheduled_backup_dir: Some(temp.path().join("sched")),
            scheduled_backup_retention: ScheduledBackupRetentionPolicy {
                enabled: true,
                max_count: Some(3),
                max_age_days: Some(7),
            },
            periodic_verification: crate::state::PeriodicVerificationPolicy {
                enabled: true,
                interval_days: 7,
                max_archives_per_run: 2,
                include_parity_scan: true,
            },
            ..AppSettings::default()
        },
        &backup,
    )
    .unwrap();

    // Even if a backup were crafted with scheduled settings enabled, restore disables both.
    ColdShelfCatalog::open(&target.join("catalog.sqlite")).unwrap();
    fs::copy(&backup, target.join(PENDING)).unwrap();
    let (_lock, result) = acquire(&target).unwrap();
    let result = result.unwrap();
    assert!(result.success, "{}", result.detail);
    let restored_settings = read_current_settings(&target).unwrap();
    assert!(restored_settings.scheduled_backup_dir.is_none());
    assert!(!restored_settings.scheduled_backup_retention.enabled);
    assert!(!restored_settings.periodic_verification.enabled);

    // Simulated failure after safety backup creation preserves the verified safety backup path.
    drop(_lock);
    fs::copy(&backup, target.join(PENDING)).unwrap();
    let (err, safety) = install_with_hooks(&target, |_| None, || {
        Err("simulated post-safety failure".into())
    })
    .unwrap_err();
    assert_eq!(err, "simulated post-safety failure");
    assert!(
        safety.is_some_and(|path| path.is_file()),
        "Expected safety backup path to be preserved in failure result"
    );
}
