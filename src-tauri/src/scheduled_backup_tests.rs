use super::*;
use chrono::TimeZone;
use coldshelf_core::ColdShelfCatalog;

#[test]
fn scheduled_backups_are_opt_in_daily_and_never_delete_previous_backups() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("base");
    let output = temp.path().join("backups");
    fs::create_dir(&base).unwrap();
    fs::create_dir(&output).unwrap();
    let catalog = base.join("catalog.sqlite");
    ColdShelfCatalog::open(&catalog).unwrap();
    let mut settings = AppSettings::default();
    let now = Utc.timestamp_opt(1_700_000_000, 0).unwrap();
    assert!(create_due(&base, &catalog, &settings, now)
        .unwrap()
        .is_none());
    settings.scheduled_backup_dir = Some(output.clone());
    let first = create_due(&base, &catalog, &settings, now)
        .unwrap()
        .unwrap();
    assert!(first.is_file());
    assert!(create_due(
        &base,
        &catalog,
        &settings,
        now + chrono::Duration::hours(23)
    )
    .unwrap()
    .is_none());
    let other_output = temp.path().join("other-backups");
    fs::create_dir(&other_output).unwrap();
    settings.scheduled_backup_dir = Some(other_output);
    assert!(create_due(
        &base,
        &catalog,
        &settings,
        now + chrono::Duration::hours(23)
    )
    .unwrap()
    .is_none());
    settings.scheduled_backup_dir = Some(output);
    let second = create_due(
        &base,
        &catalog,
        &settings,
        now + chrono::Duration::hours(24),
    )
    .unwrap()
    .unwrap();
    assert_ne!(first, second);
    assert!(first.is_file() && second.is_file());
    assert!(create_due(
        &base,
        &catalog,
        &settings,
        now - chrono::Duration::seconds(1)
    )
    .is_err());
    fs::write(base.join(MARKER), b"invalid").unwrap();
    assert!(create_due(&base, &catalog, &settings, now + chrono::Duration::days(2)).is_err());
}

#[test]
fn scheduled_settings_are_read_from_disk_and_malformed_data_is_an_error() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("settings.json");
    assert!(read_settings(&path).unwrap().is_none());
    let settings = AppSettings {
        scheduled_backup_dir: Some(temp.path().join("backups")),
        ..AppSettings::default()
    };
    fs::write(&path, serde_json::to_vec(&settings).unwrap()).unwrap();
    assert_eq!(
        read_settings(&path).unwrap().unwrap().scheduled_backup_dir,
        settings.scheduled_backup_dir
    );
    fs::write(&path, b"truncated").unwrap();
    assert!(read_settings(&path).is_err());
}

#[test]
fn completed_backup_is_recovered_after_marker_write_interruption() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("base");
    let output = temp.path().join("backups");
    fs::create_dir(&base).unwrap();
    fs::create_dir(&output).unwrap();
    let catalog = base.join("catalog.sqlite");
    ColdShelfCatalog::open(&catalog).unwrap();
    let settings = AppSettings {
        scheduled_backup_dir: Some(output.clone()),
        ..AppSettings::default()
    };
    let now = Utc.timestamp_opt(1_700_000_000, 0).unwrap();
    let path = output.join("ColdShelf-recovery.coldshelf-backup");
    write_record(
        &base,
        PENDING,
        &LastBackup {
            directory: output.clone(),
            path: path.clone(),
            created_at: now,
        },
    )
    .unwrap();
    application_backup::create(&base, &catalog, &settings, &path).unwrap();
    assert!(create_due(
        &base,
        &catalog,
        &settings,
        now + chrono::Duration::minutes(1)
    )
    .unwrap()
    .is_none());
    assert_eq!(read_last(&base).unwrap().unwrap().path, path);
    assert!(!base.join(PENDING).exists());
    assert_eq!(fs::read_dir(output).unwrap().count(), 1);
}

fn create_valid_scheduled_backup_at(
    base: &Path,
    catalog: &Path,
    output_dir: &Path,
    ts: chrono::DateTime<Utc>,
) -> PathBuf {
    let path = output_dir.join(format!(
        "ColdShelf-{}-{}.coldshelf-backup",
        ts.format("%Y%m%dT%H%M%SZ"),
        uuid::Uuid::new_v4()
    ));
    application_backup::create(base, catalog, &AppSettings::default(), &path).unwrap();
    path
}

#[test]
fn retention_respects_count_age_boundaries_and_ignores_non_scheduled_files() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("base");
    let output = temp.path().join("backups");
    fs::create_dir_all(&base).unwrap();
    fs::create_dir_all(&output).unwrap();
    let catalog = base.join("catalog.sqlite");
    ColdShelfCatalog::open(&catalog).unwrap();

    let now = Utc.timestamp_opt(1_700_000_000, 0).unwrap();
    let t_future = now + chrono::Duration::hours(2);
    let t_exact_boundary = now - chrono::Duration::days(7);
    let t_one_sec_over = now - chrono::Duration::days(7) - chrono::Duration::seconds(1);
    let t_mid = now - chrono::Duration::days(2);

    let b_future = create_valid_scheduled_backup_at(&base, &catalog, &output, t_future);
    let b_mid = create_valid_scheduled_backup_at(&base, &catalog, &output, t_mid);
    let b_exact = create_valid_scheduled_backup_at(&base, &catalog, &output, t_exact_boundary);
    let b_expired = create_valid_scheduled_backup_at(&base, &catalog, &output, t_one_sec_over);

    // Unrelated files in the same directory must never be touched by retention.
    let manual = output.join("manual-backup.coldshelf-backup");
    let safety = output.join("before-restore-abc.coldshelf-backup");
    let note = output.join("notes.txt");
    fs::write(&manual, b"manual").unwrap();
    fs::write(&safety, b"safety").unwrap();
    fs::write(&note, b"keep me").unwrap();

    // Disabled policy deletes nothing.
    let (pruned_disabled, _) = apply_retention(
        &output,
        &ScheduledBackupRetentionPolicy {
            enabled: false,
            max_count: Some(1),
            max_age_days: Some(1),
        },
        now,
        None,
    )
    .unwrap();
    assert_eq!(pruned_disabled, 0);
    assert!(b_expired.is_file());

    // Age policy: keeps exact 7-day boundary and future backup, deletes 7d+1s backup.
    let (pruned_age, warning_age) = apply_retention(
        &output,
        &ScheduledBackupRetentionPolicy {
            enabled: true,
            max_count: None,
            max_age_days: Some(7),
        },
        now,
        None,
    )
    .unwrap();
    assert_eq!(pruned_age, 1);
    assert!(warning_age.is_none());
    assert!(b_future.is_file());
    assert!(b_mid.is_file());
    assert!(b_exact.is_file());
    assert!(!b_expired.exists());

    // Count policy: max_count=2 deletes only oldest of the remaining 3 (b_exact).
    let (pruned_count, warning_count) = apply_retention(
        &output,
        &ScheduledBackupRetentionPolicy {
            enabled: true,
            max_count: Some(2),
            max_age_days: None,
        },
        now,
        None,
    )
    .unwrap();
    assert_eq!(pruned_count, 1);
    assert!(warning_count.is_none());
    assert!(b_future.is_file());
    assert!(b_mid.is_file());
    assert!(!b_exact.exists());

    // Non-scheduled files remain untouched.
    assert!(manual.is_file());
    assert!(safety.is_file());
    assert!(note.is_file());
}

#[test]
fn retention_always_preserves_a_verified_recoverable_backup() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("base");
    let output = temp.path().join("backups");
    fs::create_dir_all(&base).unwrap();
    fs::create_dir_all(&output).unwrap();
    let catalog = base.join("catalog.sqlite");
    ColdShelfCatalog::open(&catalog).unwrap();

    let now = Utc.timestamp_opt(1_700_000_000, 0).unwrap();
    let b_newest_corrupt = create_valid_scheduled_backup_at(
        &base,
        &catalog,
        &output,
        now - chrono::Duration::days(10),
    );
    let b_older_valid = create_valid_scheduled_backup_at(
        &base,
        &catalog,
        &output,
        now - chrono::Duration::days(20),
    );
    let b_oldest_valid = create_valid_scheduled_backup_at(
        &base,
        &catalog,
        &output,
        now - chrono::Duration::days(30),
    );

    // Corrupt the newest backup.
    fs::write(&b_newest_corrupt, b"corrupted archive bytes").unwrap();

    // Even when max_age_days=1 and max_count=1 would target all older entries,
    // retention rescues b_older_valid because b_newest_corrupt fails verification.
    let (pruned, warning) = apply_retention(
        &output,
        &ScheduledBackupRetentionPolicy {
            enabled: true,
            max_count: Some(1),
            max_age_days: Some(1),
        },
        now,
        None,
    )
    .unwrap();
    assert_eq!(pruned, 1);
    assert!(warning.is_some());
    assert!(b_newest_corrupt.is_file());
    assert!(b_older_valid.is_file());
    assert!(!b_oldest_valid.exists());

    // If ALL backups are corrupted, retention deletes nothing and returns a warning.
    fs::write(&b_older_valid, b"also corrupted").unwrap();
    let (pruned_none, warning_none) = apply_retention(
        &output,
        &ScheduledBackupRetentionPolicy {
            enabled: true,
            max_count: Some(1),
            max_age_days: Some(1),
        },
        now,
        None,
    )
    .unwrap();
    assert_eq!(pruned_none, 0);
    assert!(warning_none.is_some());
    assert!(b_newest_corrupt.is_file());
    assert!(b_older_valid.is_file());
}

#[test]
fn insufficient_space_aborts_scheduled_backup_without_losing_last_success_or_pruning() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("base");
    let output = temp.path().join("backups");
    fs::create_dir_all(&base).unwrap();
    fs::create_dir_all(&output).unwrap();
    let catalog = base.join("catalog.sqlite");
    ColdShelfCatalog::open(&catalog).unwrap();

    let mut settings = AppSettings {
        scheduled_backup_dir: Some(output.clone()),
        scheduled_backup_retention: ScheduledBackupRetentionPolicy {
            enabled: true,
            max_count: Some(1),
            max_age_days: None,
        },
        ..AppSettings::default()
    };

    let t0 = Utc.timestamp_opt(1_700_000_000, 0).unwrap();
    let first = create_due_with_space_check(&base, &catalog, &settings, t0, |_| None)
        .unwrap()
        .unwrap();
    assert!(first.is_file());

    // Create an older backup manually in output dir so retention would prune if run.
    let older = create_valid_scheduled_backup_at(
        &base,
        &catalog,
        &output,
        t0 - chrono::Duration::days(5),
    );

    let estimated = application_backup::estimate_application_data_bytes(&base, &catalog);
    let required = application_backup::required_backup_space_bytes(estimated);
    let t1 = t0 + chrono::Duration::hours(25);
    let err = create_due_with_space_check(&base, &catalog, &settings, t1, |_| {
        Some(required.saturating_sub(1))
    })
    .unwrap_err();
    assert!(err.contains("Insufficient free space"), "{err}");

    // Previous successful marker is preserved, attempt/error recorded, and older backup was NOT pruned.
    let last = read_last(&base).unwrap().unwrap();
    assert_eq!(last.path, first);
    assert_eq!(last.created_at, t0);
    let run_state = read_run_state(&base).unwrap();
    assert_eq!(run_state.last_attempt_at, Some(t1.timestamp()));
    assert!(run_state.last_error.is_some());
    assert!(older.is_file());

    // Once exact required space is available, next backup succeeds and retention prunes the older backup.
    settings.scheduled_backup_retention.max_count = Some(2);
    let t2 = t1 + chrono::Duration::minutes(1);
    let second = create_due_with_space_check(&base, &catalog, &settings, t2, |_| Some(required))
        .unwrap()
        .unwrap();
    assert!(second.is_file());
    assert!(first.is_file());
    assert!(!older.exists());
    let run_state_after = read_run_state(&base).unwrap();
    assert!(run_state_after.last_error.is_none());
    assert_eq!(run_state_after.last_pruned_count, 1);
}
