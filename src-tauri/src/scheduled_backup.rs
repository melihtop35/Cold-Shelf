use crate::application_backup;
use crate::state::{AppSettings, AppState};
use chrono::Utc;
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LastBackup {
    directory: PathBuf,
    path: PathBuf,
    #[serde(with = "chrono::serde::ts_seconds")]
    created_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ScheduledBackupStatus {
    pub last_path: Option<PathBuf>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub last_at: Option<i64>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub free_bytes: Option<u64>,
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

fn write_record(base: &Path, name: &str, record: &LastBackup) -> Result<(), String> {
    let mut marker = tempfile::NamedTempFile::new_in(base).map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut marker, record).map_err(|e| e.to_string())?;
    marker.as_file().sync_all().map_err(|e| e.to_string())?;
    marker
        .persist(base.join(name))
        .map_err(|e| e.error.to_string())?;
    Ok(())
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

fn create_due(
    base: &Path,
    catalog: &Path,
    settings: &AppSettings,
    now: chrono::DateTime<Utc>,
) -> Result<Option<PathBuf>, String> {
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
    application_backup::create(base, catalog, settings, &output)?;
    write_record(base, MARKER, &record)?;
    fs::remove_file(base.join(PENDING)).map_err(|e| e.to_string())?;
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
    let last = read_last(&state.base_dir())?;
    let settings = read_settings(&state.settings_path)?;
    let free_bytes = settings
        .and_then(|settings| settings.scheduled_backup_dir)
        .filter(|directory| directory.is_dir())
        .and_then(|directory| coldshelf_core::try_free_bytes_for_path(&directory));
    let error = state
        .scheduled_backup_error
        .lock()
        .map_err(|e| e.to_string())?
        .clone();
    Ok(ScheduledBackupStatus {
        last_path: last.as_ref().map(|value| value.path.clone()),
        last_at: last.map(|value| value.created_at.timestamp()),
        free_bytes,
        error,
    })
}

#[cfg(test)]
#[path = "scheduled_backup_tests.rs"]
mod tests;
