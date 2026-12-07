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
