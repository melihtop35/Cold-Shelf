use crate::application_backup;
use crate::state::{AppSettings, AppState, ScheduledBackupRetentionPolicy};
use chrono::{NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

const INTERVAL_SECS: i64 = 24 * 60 * 60;
const MARKER: &str = "scheduled-backup.json";
const PENDING: &str = "scheduled-backup-pending.json";
const RUN_STATE: &str = "scheduled-backup-state.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LastBackup {
    directory: PathBuf,
    path: PathBuf,
    #[serde(with = "chrono::serde::ts_seconds")]
    created_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ScheduledBackupRunState {
    last_attempt_at: Option<i64>,
    last_error: Option<String>,
    last_pruned_count: usize,
    last_pruned_at: Option<i64>,
    retention_warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ScheduledBackupEntry {
    pub path: PathBuf,
    pub file_name: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RetentionPreview {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_scheduled_backups: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub eligible_for_deletion_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub retained_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub reclaimable_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ScheduledBackupStatus {
    pub last_path: Option<PathBuf>,
    pub last_path_exists: bool,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub last_at: Option<i64>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub last_attempt_at: Option<i64>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub next_due_at: Option<i64>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub free_bytes: Option<u64>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub estimated_backup_bytes: Option<u64>,
    pub low_space_warning: bool,
    pub insufficient_space: bool,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub backup_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub backups_total_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub last_pruned_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub last_pruned_at: Option<i64>,
    pub retention_warning: Option<String>,
    pub available_backups: Vec<ScheduledBackupEntry>,
    pub error: Option<String>,
}

fn read_record(base: &Path, name: &str) -> Result<Option<LastBackup>, String> {
    match fs::read(base.join(name)) {
        Ok(bytes) => {
            if bytes.len() > 64 * 1024 {
                return Err("Scheduled backup record is too large".into());
            }
            serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|e| e.to_string())
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

fn read_last(base: &Path) -> Result<Option<LastBackup>, String> {
    read_record(base, MARKER)
}

fn write_json_atomic<T: Serialize>(base: &Path, name: &str, value: &T) -> Result<(), String> {
    let mut marker = tempfile::NamedTempFile::new_in(base).map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut marker, value).map_err(|e| e.to_string())?;
    marker.as_file().sync_all().map_err(|e| e.to_string())?;
    marker
        .persist(base.join(name))
        .map_err(|e| e.error.to_string())?;
    Ok(())
}

fn write_record(base: &Path, name: &str, record: &LastBackup) -> Result<(), String> {
    write_json_atomic(base, name, record)
}

fn read_run_state(base: &Path) -> Result<ScheduledBackupRunState, String> {
    match fs::read(base.join(RUN_STATE)) {
        Ok(bytes) => {
            if bytes.len() > 64 * 1024 {
                return Err("Scheduled backup state is too large".into());
            }
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(ScheduledBackupRunState::default()),
        Err(error) => Err(error.to_string()),
    }
}

fn write_run_state(base: &Path, state: &ScheduledBackupRunState) -> Result<(), String> {
    write_json_atomic(base, RUN_STATE, state)
}

fn read_settings(path: &Path) -> Result<Option<AppSettings>, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|error| format!("Cannot read scheduled backup settings: {error}")),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Cannot read scheduled backup settings: {error}")),
    }
}

fn due(last: Option<&LastBackup>, now: i64) -> Result<bool, String> {
    let Some(last) = last else {
        return Ok(true);
    };
    let elapsed = now - last.created_at.timestamp();
    if elapsed < 0 {
        return Err("System clock is earlier than the last scheduled backup".into());
    }
    Ok(elapsed >= INTERVAL_SECS)
}

fn parse_scheduled_backup_timestamp(file_name: &str) -> Option<i64> {
    let inner = file_name
        .strip_prefix("ColdShelf-")?
        .strip_suffix(".coldshelf-backup")?;
    if inner.len() <= 17 {
        return None;
    }
    let (ts_part, rest) = inner.split_at(16);
    let ts_bytes = ts_part.as_bytes();
    if ts_bytes.get(8) != Some(&b'T') || ts_bytes.get(15) != Some(&b'Z') {
        return None;
    }
    let uuid_part = rest.strip_prefix('-')?;
    if uuid::Uuid::parse_str(uuid_part).is_err() {
        return None;
    }
    let parsed = NaiveDateTime::parse_from_str(ts_part, "%Y%m%dT%H%M%SZ").ok()?;
    Some(parsed.and_utc().timestamp())
}

pub fn list_scheduled_backups(directory: &Path) -> Result<Vec<ScheduledBackupEntry>, String> {
    if !directory.is_dir() {
        return Ok(Vec::new());
    }
    let mut entries = Vec::new();
    for item in fs::read_dir(directory).map_err(|e| e.to_string())? {
        let item = item.map_err(|e| e.to_string())?;
        let path = item.path();
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        if meta.file_type().is_symlink() || !meta.file_type().is_file() {
            continue;
        }
        let Some(file_name) = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_owned)
        else {
            continue;
        };
        let Some(created_at) = parse_scheduled_backup_timestamp(&file_name) else {
            continue;
        };
        entries.push(ScheduledBackupEntry {
            path,
            file_name,
            created_at,
            size_bytes: meta.len(),
        });
    }
    entries.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| b.file_name.cmp(&a.file_name))
    });
    Ok(entries)
}

pub fn evaluate_retention(
    entries_newest_first: &[ScheduledBackupEntry],
    policy: &ScheduledBackupRetentionPolicy,
    now: chrono::DateTime<Utc>,
) -> (Vec<ScheduledBackupEntry>, Vec<ScheduledBackupEntry>) {
    if !policy.enabled
        || (policy.max_count.is_none() && policy.max_age_days.is_none())
        || entries_newest_first.len() <= 1
    {
        return (entries_newest_first.to_vec(), Vec::new());
    }
    let mut kept = Vec::new();
    let mut candidates = Vec::new();
    let now_ts = now.timestamp();
    for (idx, entry) in entries_newest_first.iter().enumerate() {
        if idx == 0 {
            // Always pin the newest backup in kept so retention never deletes down to zero.
            kept.push(entry.clone());
            continue;
        }
        let over_count = policy
            .max_count
            .is_some_and(|max| max >= 1 && idx >= max as usize);
        let over_age = policy.max_age_days.is_some_and(|days| {
            days >= 1 && now_ts.saturating_sub(entry.created_at) > (days as i64).saturating_mul(86_400)
        });
        if over_count || over_age {
            candidates.push(entry.clone());
        } else {
            kept.push(entry.clone());
        }
    }
    (kept, candidates)
}

fn is_recoverable_backup(entry: &ScheduledBackupEntry, preverified_path: Option<&Path>) -> bool {
    if preverified_path.is_some_and(|verified| verified == entry.path.as_path()) {
        return true;
    }
    application_backup::inspect(&entry.path).is_ok()
}

pub fn apply_retention(
    directory: &Path,
    policy: &ScheduledBackupRetentionPolicy,
    now: chrono::DateTime<Utc>,
    preverified_path: Option<&Path>,
) -> Result<(usize, Option<String>), String> {
    if !policy.enabled {
        return Ok((0, None));
    }
    policy.validate()?;
    let entries = list_scheduled_backups(directory)?;
    let (kept, mut candidates) = evaluate_retention(&entries, policy, now);
    if candidates.is_empty() {
        return Ok((0, None));
    }

    let mut warnings = Vec::new();
    let kept_has_recoverable = kept
        .iter()
        .any(|entry| is_recoverable_backup(entry, preverified_path));
    if !kept_has_recoverable {
        if let Some(rescue_idx) = candidates
            .iter()
            .position(|entry| is_recoverable_backup(entry, preverified_path))
        {
            let rescued = candidates.remove(rescue_idx);
            warnings.push(format!(
                "Preserved older verified backup '{}' because newer backup(s) could not be verified.",
                rescued.file_name
            ));
        } else {
            return Ok((
                0,
                Some(
                    "Retention skipped: no verified recoverable backup was found in the backup folder."
                        .to_owned(),
                ),
            ));
        }
    }

    let mut pruned = 0usize;
    for candidate in candidates {
        if candidate.path.parent() != Some(directory) {
            continue;
        }
        match fs::symlink_metadata(&candidate.path) {
            Ok(meta) if !meta.file_type().is_symlink() && meta.file_type().is_file() => {
                match fs::remove_file(&candidate.path) {
                    Ok(()) => pruned += 1,
                    Err(error) => warnings.push(format!(
                        "Could not remove expired backup '{}': {error}",
                        candidate.file_name
                    )),
                }
            }
            Ok(_) => warnings.push(format!(
                "Skipped removing '{}' because it is not a regular file.",
                candidate.file_name
            )),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => warnings.push(format!(
                "Could not inspect '{}' before retention cleanup: {error}",
                candidate.file_name
            )),
        }
    }

    let warning = if warnings.is_empty() {
        None
    } else {
        Some(warnings.join(" "))
    };
    Ok((pruned, warning))
}

fn create_due(
    base: &Path,
    catalog: &Path,
    settings: &AppSettings,
    now: chrono::DateTime<Utc>,
) -> Result<Option<PathBuf>, String> {
    create_due_with_space_check(
        base,
        catalog,
        settings,
        now,
        coldshelf_core::try_free_bytes_for_path,
    )
}

pub(crate) fn create_due_with_space_check<F>(
    base: &Path,
    catalog: &Path,
    settings: &AppSettings,
    now: chrono::DateTime<Utc>,
    free_space_fn: F,
) -> Result<Option<PathBuf>, String>
where
    F: Fn(&Path) -> Option<u64>,
{
    if let Some(pending) = read_record(base, PENDING)? {
        if pending.path.parent() != Some(pending.directory.as_path())
            || !pending
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("ColdShelf-") && n.ends_with(".coldshelf-backup"))
        {
            return Err("Invalid pending scheduled backup record".into());
        }
        if !pending.directory.is_dir() {
            return Err(format!(
                "Pending backup folder is unavailable: {}",
                pending.directory.display()
            ));
        }
        if pending.path.try_exists().map_err(|e| e.to_string())? {
            application_backup::inspect(&pending.path)?;
            write_record(base, MARKER, &pending)?;
        }
        fs::remove_file(base.join(PENDING)).map_err(|e| e.to_string())?;
    }
    let Some(directory) = &settings.scheduled_backup_dir else {
        return Ok(None);
    };
    if !directory.is_dir() {
        return Err(format!(
            "Scheduled backup folder is unavailable: {}",
            directory.display()
        ));
    }
    let last = read_last(base)?;
    if !due(last.as_ref(), now.timestamp())? {
        return Ok(None);
    }

    let mut run_state = read_run_state(base)?;
    run_state.last_attempt_at = Some(now.timestamp());
    write_run_state(base, &run_state)?;

    let estimated = application_backup::estimate_application_data_bytes(base, catalog);
    let required = application_backup::required_backup_space_bytes(estimated);
    if let Some(available) = free_space_fn(directory) {
        if available < required {
            let msg = format!(
                "Insufficient free space in scheduled backup folder: need at least {required} bytes, only {available} bytes available."
            );
            run_state.last_error = Some(msg.clone());
            write_run_state(base, &run_state)?;
            return Err(msg);
        }
    }

    let output = directory.join(format!(
        "ColdShelf-{}-{}.coldshelf-backup",
        now.format("%Y%m%dT%H%M%SZ"),
        uuid::Uuid::new_v4()
    ));
    let record = LastBackup {
        directory: directory.clone(),
        path: output.clone(),
        created_at: now,
    };
    write_record(base, PENDING, &record)?;
    if let Err(err) = application_backup::create_with_progress_and_space_check(
        base,
        catalog,
        settings,
        &output,
        None,
        &free_space_fn,
    )
    .and_then(|()| application_backup::inspect(&output).map(|_| ()))
    {
        if output.exists() {
            let _ = fs::remove_file(&output);
        }
        let _ = fs::remove_file(base.join(PENDING));
        run_state.last_error = Some(err.clone());
        let _ = write_run_state(base, &run_state);
        return Err(err);
    }
    write_record(base, MARKER, &record)?;
    fs::remove_file(base.join(PENDING)).map_err(|e| e.to_string())?;

    run_state.last_error = None;
    match apply_retention(directory, &settings.scheduled_backup_retention, now, Some(&output)) {
        Ok((pruned, warning)) => {
            if pruned > 0 {
                run_state.last_pruned_count = pruned;
                run_state.last_pruned_at = Some(now.timestamp());
            }
            run_state.retention_warning = warning;
        }
        Err(warning) => {
            run_state.retention_warning = Some(warning);
        }
    }
    write_run_state(base, &run_state)?;
    Ok(Some(output))
}

fn set_error(app: &AppHandle, error: Option<String>) {
    let state = app.state::<AppState>();
    let changed = match state.scheduled_backup_error.lock() {
        Ok(mut current) if *current != error => {
            if let Some(message) = &error {
                crate::diagnostics::append_log("ERROR", "scheduled_backup", message);
            }
            *current = error;
            true
        }
        _ => false,
    };
    if changed {
        let _ = app.emit("coldshelf://scheduled-backup-status", ());
    }
}

pub fn spawn(app: AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(Duration::from_secs(30));
        let state = app.state::<AppState>();
        if state.quitting.load(Ordering::SeqCst) {
            break;
        }
        let base = state.base_dir();
        let run = || -> Result<Option<PathBuf>, String> {
            let lock = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(base.join("scheduled-backup.lock"))
                .map_err(|e| e.to_string())?;
            lock.lock().map_err(|e| e.to_string())?;
            let Some(settings) = read_settings(&state.settings_path)? else {
                return Ok(None);
            };
            create_due(&base, &state.catalog_path, &settings, Utc::now())
        };
        match run() {
            Ok(Some(_)) => {
                set_error(&app, None);
                let _ = app.emit("coldshelf://scheduled-backup-status", ());
            }
            Ok(None) => set_error(&app, None),
            Err(error) => set_error(&app, Some(error)),
        }
    });
}

#[tauri::command]
pub fn scheduled_backup_status_cmd(
    state: State<'_, AppState>,
) -> Result<ScheduledBackupStatus, String> {
    let base = state.base_dir();
    let last = read_last(&base)?;
    let run_state = read_run_state(&base)?;
    let settings = read_settings(&state.settings_path)?;
    let backup_dir = settings.and_then(|s| s.scheduled_backup_dir);
    let available_backups = match &backup_dir {
        Some(directory) if directory.is_dir() => list_scheduled_backups(directory)?,
        _ => Vec::new(),
    };
    let backup_count = available_backups.len();
    let backups_total_bytes = available_backups
        .iter()
        .fold(0u64, |acc, item| acc.saturating_add(item.size_bytes));
    let free_bytes = backup_dir
        .as_deref()
        .filter(|directory| directory.is_dir())
        .and_then(coldshelf_core::try_free_bytes_for_path);
    let estimated_backup_bytes = if backup_dir.is_some() {
        let estimated = application_backup::estimate_application_data_bytes(&base, &state.catalog_path);
        Some(application_backup::required_backup_space_bytes(estimated))
    } else {
        None
    };
    let insufficient_space = match (free_bytes, estimated_backup_bytes) {
        (Some(free), Some(required)) => free < required,
        _ => false,
    };
    let low_space_warning =
        free_bytes.is_some_and(|free| free < application_backup::LOW_SPACE_WARNING_BYTES);
    let last_path = last.as_ref().map(|value| value.path.clone());
    let last_path_exists = last_path.as_ref().is_some_and(|path| path.is_file());
    let last_at = last.as_ref().map(|value| value.created_at.timestamp());
    let next_due_at = if backup_dir.is_some() {
        last_at.map(|ts| ts.saturating_add(INTERVAL_SECS))
    } else {
        None
    };
    let live_error = state
        .scheduled_backup_error
        .lock()
        .map_err(|e| e.to_string())?
        .clone();
    Ok(ScheduledBackupStatus {
        last_path,
        last_path_exists,
        last_at,
        last_attempt_at: run_state.last_attempt_at,
        next_due_at,
        free_bytes,
        estimated_backup_bytes,
        low_space_warning,
        insufficient_space,
        backup_count,
        backups_total_bytes,
        last_pruned_count: run_state.last_pruned_count,
        last_pruned_at: run_state.last_pruned_at,
        retention_warning: run_state.retention_warning,
        available_backups,
        error: if backup_dir.is_some() {
            live_error.or(run_state.last_error)
        } else {
            live_error
        },
    })
}

#[tauri::command]
pub async fn preview_scheduled_backup_retention_cmd(
    state: State<'_, AppState>,
    policy: ScheduledBackupRetentionPolicy,
) -> Result<RetentionPreview, String> {
    policy.validate()?;
    let backup_dir = state
        .settings
        .lock()
        .map_err(|e| e.to_string())?
        .scheduled_backup_dir
        .clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(directory) = backup_dir else {
            return Ok(RetentionPreview {
                total_scheduled_backups: 0,
                eligible_for_deletion_count: 0,
                retained_count: 0,
                reclaimable_bytes: 0,
            });
        };
        if !directory.is_dir() {
            return Ok(RetentionPreview {
                total_scheduled_backups: 0,
                eligible_for_deletion_count: 0,
                retained_count: 0,
                reclaimable_bytes: 0,
            });
        }
        let entries = list_scheduled_backups(&directory)?;
        let (kept, candidates) = evaluate_retention(&entries, &policy, Utc::now());
        let reclaimable_bytes = candidates
            .iter()
            .fold(0u64, |acc, item| acc.saturating_add(item.size_bytes));
        Ok(RetentionPreview {
            total_scheduled_backups: entries.len(),
            eligible_for_deletion_count: candidates.len(),
            retained_count: kept.len(),
            reclaimable_bytes,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
#[path = "scheduled_backup_tests.rs"]
mod tests;
