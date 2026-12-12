use crate::application_backup::{self, BackupPreview};
use crate::personal_artwork;
use crate::state::{AppSettings, AppState, ScheduledBackupRetentionPolicy};
use coldshelf_core::ColdShelfCatalog;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use tauri::State;

const PENDING: &str = "pending-application-restore.backup";
const JOURNAL: &str = "application-restore-journal.json";
const RESULT: &str = "application-restore-result.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ApplicationRestoreResult {
    pub success: bool,
    pub detail: String,
    pub safety_backup: Option<PathBuf>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    stage: String,
    catalog_existed: bool,
    settings_existed: bool,
    safety_backup: String,
}

pub struct InstanceLock {
    _file: File,
}

fn exists_regular(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_file() => Ok(true),
        Ok(_) => Err(format!("Not a regular file: {}", path.display())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.to_string()),
    }
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())
}

fn safe_stage(base: &Path, name: &str) -> Result<PathBuf, String> {
    if !name.starts_with(".restore-stage-")
        || name.len() > 100
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return Err("Invalid restore journal stage".into());
    }
    let stage = base.join(name);
    if !fs::symlink_metadata(&stage)
        .map_err(|e| e.to_string())?
        .file_type()
        .is_dir()
    {
        return Err("Restore stage is not a directory".into());
    }
    Ok(stage)
}

fn rollback_file(base: &Path, stage: &Path, name: &str, existed: bool) -> Result<(), String> {
    let current = base.join(name);
    let old = stage.join(format!("old-{name}"));
    if exists_regular(&old)? {
        if exists_regular(&current)? {
            fs::remove_file(&current).map_err(|e| e.to_string())?;
        }
        fs::rename(&old, &current).map_err(|e| e.to_string())?;
    } else if !existed && exists_regular(&current)? {
        fs::remove_file(&current).map_err(|e| e.to_string())?;
    } else if existed && !exists_regular(&current)? {
        return Err(format!("Original file is missing during rollback: {name}"));
    }
    Ok(())
}

fn rollback(base: &Path, journal: &Journal) -> Result<(), String> {
    let stage = safe_stage(base, &journal.stage)?;
    rollback_file(base, &stage, "settings.json", journal.settings_existed)?;
    rollback_file(base, &stage, "catalog.sqlite", journal.catalog_existed)?;
    fs::remove_file(base.join(JOURNAL)).map_err(|e| e.to_string())?;
    Ok(())
}

fn read_journal(base: &Path) -> Result<Option<Journal>, String> {
    let path = base.join(JOURNAL);
    if !exists_regular(&path)? {
        return Ok(None);
    }
    let data = fs::read(path).map_err(|e| e.to_string())?;
    if data.len() > 16 * 1024 {
        return Err("Restore journal is too large".into());
    }
    serde_json::from_slice(&data)
        .map(Some)
        .map_err(|e| e.to_string())
}

fn read_current_settings(base: &Path) -> Result<AppSettings, String> {
    let path = base.join("settings.json");
    if !exists_regular(&path)? {
        return Ok(AppSettings::default());
    }
    let raw = fs::read(path).map_err(|e| e.to_string())?;
    serde_json::from_slice(&raw).map_err(|e| e.to_string())
}

fn result_file(base: &Path, result: &ApplicationRestoreResult) -> Result<(), String> {
    let mut temp = tempfile::NamedTempFile::new_in(base).map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut temp, result).map_err(|e| e.to_string())?;
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    temp.persist(base.join(RESULT))
        .map_err(|e| e.error.to_string())?;
    Ok(())
}

fn fail_pending(base: &Path) -> Result<(), String> {
    let pending = base.join(PENDING);
    if exists_regular(&pending)? {
        let failed = base.join(format!(
            "failed-restore-{}.coldshelf-backup",
            uuid::Uuid::new_v4()
        ));
        fs::hard_link(&pending, failed).map_err(|e| e.to_string())?;
        fs::remove_file(pending).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn install(base: &Path) -> Result<PathBuf, (String, Option<PathBuf>)> {
    install_with_space_check(base, coldshelf_core::try_free_bytes_for_path)
}

pub(crate) fn install_with_space_check<F>(
    base: &Path,
    free_space_fn: F,
) -> Result<PathBuf, (String, Option<PathBuf>)>
where
    F: FnOnce(&Path) -> Option<u64>,
{
    install_with_hooks(base, free_space_fn, || Ok(()))
}

pub(crate) fn install_with_hooks<F, H>(
    base: &Path,
    free_space_fn: F,
    after_safety_hook: H,
) -> Result<PathBuf, (String, Option<PathBuf>)>
where
    F: FnOnce(&Path) -> Option<u64>,
    H: FnOnce() -> Result<(), String>,
{
    let pending = base.join(PENDING);
    let catalog_path = base.join("catalog.sqlite");
    let pending_bytes = fs::metadata(&pending).map(|m| m.len()).unwrap_or(0);
    let required_bytes = pending_bytes
        .saturating_add(application_backup::estimate_application_data_bytes(
            base,
            &catalog_path,
        ))
        .saturating_add(application_backup::BACKUP_SPACE_HEADROOM_BYTES);
    if let Some(available_bytes) = free_space_fn(base) {
        if available_bytes < required_bytes {
            return Err((
                format!(
                    "Insufficient free space to restore application backup safely: need at least {required_bytes} bytes, only {available_bytes} bytes available."
                ),
                None,
            ));
        }
    }
    let mut verified =
        application_backup::verify_and_stage(&pending, Some(base)).map_err(|e| (e, None))?;
    let stage_path = verified.stage.path().to_path_buf();
    let artwork = stage_path.join("personal_artwork");
    if artwork.exists() {
        for item in fs::read_dir(&artwork).map_err(|e| (e.to_string(), None))? {
            let item = item.map_err(|e| (e.to_string(), None))?;
            if !item
                .file_type()
                .map_err(|e| (e.to_string(), None))?
                .is_file()
            {
                return Err(("Invalid staged artwork".into(), None));
            }
            let bytes = fs::read(item.path()).map_err(|e| (e.to_string(), None))?;
            let token =
                personal_artwork::store(&base.join("personal_artwork"), &bytes).map_err(|e| (e, None))?;
            if token.strip_prefix("personal-artwork:") != item.file_name().to_str() {
                return Err(("Staged artwork does not match its name".into(), None));
            }
        }
    }
    let settings = read_current_settings(base).map_err(|e| (e, None))?;
    let safety = base.join(format!(
        "before-restore-{}.coldshelf-backup",
        uuid::Uuid::new_v4()
    ));
    application_backup::create(base, &catalog_path, &settings, &safety).map_err(|e| (e, None))?;
    application_backup::inspect(&safety).map_err(|e| (e, None))?;
    after_safety_hook().map_err(|e| (e, Some(safety.clone())))?;
    let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| (e.to_string(), Some(safety.clone())))?;
    catalog
        .checkpoint_for_restore()
        .map_err(|e| (e.to_string(), Some(safety.clone())))?;
    drop(catalog);
    for suffix in ["-wal", "-shm"] {
        if exists_regular(&base.join(format!("catalog.sqlite{suffix}")))
            .map_err(|e| (e, Some(safety.clone())))?
        {
            return Err((
                "Catalog is still open; close every ColdShelf instance before restoring".into(),
                Some(safety),
            ));
        }
    }
    let settings_path = base.join("settings.json");
    verified.settings.scheduled_backup_dir = None;
    verified.settings.scheduled_backup_retention = ScheduledBackupRetentionPolicy::default();
    verified.settings.periodic_verification.enabled = false;
    let clean_settings = serde_json::to_vec_pretty(&verified.settings)
        .map_err(|e| (e.to_string(), Some(safety.clone())))?;
    write_new(&stage_path.join("clean-settings.json"), &clean_settings)
        .map_err(|e| (e, Some(safety.clone())))?;
    let journal = Journal {
        stage: stage_path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| ("Invalid restore stage".to_owned(), Some(safety.clone())))?
            .to_owned(),
        catalog_existed: exists_regular(&catalog_path).map_err(|e| (e, Some(safety.clone())))?,
        settings_existed: exists_regular(&settings_path)
            .map_err(|e| (e, Some(safety.clone())))?,
        safety_backup: safety
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| ("Invalid safety backup path".to_owned(), Some(safety.clone())))?
            .to_owned(),
    };
    let stage_path = verified.stage.keep();
    let mut journal_file =
        tempfile::NamedTempFile::new_in(base).map_err(|e| (e.to_string(), Some(safety.clone())))?;
    serde_json::to_writer(&mut journal_file, &journal)
        .map_err(|e| (e.to_string(), Some(safety.clone())))?;
    journal_file
        .as_file()
        .sync_all()
        .map_err(|e| (e.to_string(), Some(safety.clone())))?;
    journal_file
        .persist_noclobber(base.join(JOURNAL))
        .map_err(|e| (e.error.to_string(), Some(safety.clone())))?;
    let swap = (|| {
        if journal.catalog_existed {
            fs::rename(&catalog_path, stage_path.join("old-catalog.sqlite"))
                .map_err(|e| e.to_string())?;
        }
        fs::rename(stage_path.join("catalog.sqlite"), &catalog_path).map_err(|e| e.to_string())?;
        if journal.settings_existed {
            fs::rename(&settings_path, stage_path.join("old-settings.json"))
                .map_err(|e| e.to_string())?;
        }
        fs::rename(stage_path.join("clean-settings.json"), &settings_path)
            .map_err(|e| e.to_string())?;
        fs::remove_file(&pending).map_err(|e| e.to_string())?;
        fs::remove_file(base.join(JOURNAL)).map_err(|e| e.to_string())?;
        Ok::<(), String>(())
    })();
    if let Err(error) = swap {
        rollback(base, &journal).map_err(|rollback_error| {
            (
                format!("{error}; rollback failed: {rollback_error}"),
                Some(safety.clone()),
            )
        })?;
        return Err((error, Some(safety)));
    }
    if let Err(error) = fs::remove_dir_all(&stage_path) {
        crate::diagnostics::append_log(
            "WARN",
            "application_restore",
            &format!("Could not remove restore stage: {error}"),
        );
    }
    Ok(safety)
}

pub fn acquire(base: &Path) -> Result<(InstanceLock, Option<ApplicationRestoreResult>), String> {
    fs::create_dir_all(base).map_err(|e| e.to_string())?;
    let lock_path = base.join("application.lock");
    let _ = exists_regular(&lock_path)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)
        .map_err(|e| e.to_string())?;
    let needs_exclusive =
        exists_regular(&base.join(PENDING))? || exists_regular(&base.join(JOURNAL))?;
    let mut result = None;
    if needs_exclusive {
        file.try_lock()
            .map_err(|_| "Close all other ColdShelf instances before restoring".to_owned())?;
        if let Some(journal) = read_journal(base)? {
            rollback(base, &journal)?;
            fail_pending(base)?;
            result = Some(ApplicationRestoreResult {
                success: false,
                detail: "An interrupted restore was rolled back.".into(),
                safety_backup: Some(base.join(journal.safety_backup)),
            });
        } else if exists_regular(&base.join(PENDING))? {
            result = Some(match install(base) {
                Ok(safety) => ApplicationRestoreResult {
                    success: true,
                    detail: "Application backup restored. Sign in again.".into(),
                    safety_backup: Some(safety),
                },
                Err((error, safety)) => {
                    if read_journal(base)?.is_some() {
                        return Err(error);
                    }
                    fail_pending(base)?;
                    ApplicationRestoreResult {
                        success: false,
                        detail: error,
                        safety_backup: safety,
                    }
                }
            });
        }
        if let Some(result) = &result {
            result_file(base, result)?;
        }
        file.unlock().map_err(|e| e.to_string())?;
    }
    file.try_lock_shared()
        .map_err(|e| format!("Cannot lock application data: {e}"))?;
    Ok((InstanceLock { _file: file }, result))
}

#[tauri::command]
pub async fn schedule_application_restore_cmd(
    state: State<'_, AppState>,
    path: PathBuf,
    expected_hash: String,
) -> Result<BackupPreview, String> {
    if !state
        .cancel_tokens
        .lock()
        .map_err(|e| e.to_string())?
        .is_empty()
    {
        return Err("Wait for active jobs before scheduling a restore".into());
    }
    let base = state.base_dir();
    tauri::async_runtime::spawn_blocking(move || {
        let verified = application_backup::verify_and_stage(&path, Some(&base))?;
        if verified.preview.source_blake3 != expected_hash {
            return Err("Backup changed after preview; inspect it again".into());
        }
        let source = verified.stage.path().join("source.backup");
        fs::hard_link(source, base.join(PENDING)).map_err(|e| e.to_string())?;
        Ok(verified.preview)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn application_restore_result_cmd(
    state: State<'_, AppState>,
) -> Result<Option<ApplicationRestoreResult>, String> {
    let path = state.base_dir().join(RESULT);
    if !exists_regular(&path)? {
        return Ok(None);
    }
    serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map(Some)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cancel_scheduled_application_restore_cmd(state: State<'_, AppState>) -> Result<(), String> {
    let path = state.base_dir().join(PENDING);
    if !exists_regular(&path)? {
        return Err("No application restore is scheduled".into());
    }
    fs::remove_file(path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn scheduled_application_restore_cmd(state: State<'_, AppState>) -> Result<bool, String> {
    exists_regular(&state.base_dir().join(PENDING))
}

#[tauri::command]
pub fn clear_application_restore_result_cmd(state: State<'_, AppState>) -> Result<(), String> {
    let path = state.base_dir().join(RESULT);
    if exists_regular(&path)? {
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "application_restore_tests.rs"]
mod tests;
