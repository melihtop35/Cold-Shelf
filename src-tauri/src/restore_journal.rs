use crate::state::AppState;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

const DIR: &str = "restore-operations";
const LOCK: &str = "restore-operations.lock";
const MAX_RECORD: u64 = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RestoreOperation {
    pub id: String,
    pub kind: String,
    pub source: PathBuf,
    pub target: PathBuf,
    pub started_at: String,
    #[serde(default)]
    pub active: bool,
}

fn lock_base(base: &Path) -> Result<File, String> {
    let file = OpenOptions::new().read(true).write(true).create(true).truncate(false)
        .open(base.join(LOCK)).map_err(|e| e.to_string())?;
    file.lock().map_err(|e| e.to_string())?;
    Ok(file)
}

fn operation_path(base: &Path, id: &str) -> Result<PathBuf, String> {
    let uuid = Uuid::parse_str(id).map_err(|_| "Invalid restore operation ID".to_owned())?;
    if uuid.to_string() != id {
        return Err("Invalid restore operation ID".to_owned());
    }
    Ok(base.join(DIR).join(format!("{id}.json")))
}

pub struct PendingRestore {
    base: PathBuf,
    id: String,
    file: File,
}

impl PendingRestore {
    pub fn begin(base: &Path, kind: &str, source: &Path, target: &Path) -> Result<Self, String> {
        let source = std::path::absolute(source).map_err(|e| e.to_string())?;
        let target = std::path::absolute(target).map_err(|e| e.to_string())?;
        let _lock = lock_base(base)?;
        fs::create_dir_all(base.join(DIR)).map_err(|e| e.to_string())?;
        let id = Uuid::new_v4().to_string();
        let path = operation_path(base, &id)?;
        let file = OpenOptions::new().read(true).write(true).create_new(true)
            .open(path.with_extension("lock")).map_err(|e| e.to_string())?;
        file.lock().map_err(|e| e.to_string())?;
        let record = RestoreOperation {
            id: id.clone(), kind: kind.to_owned(), source,
            target, started_at: Utc::now().to_rfc3339(), active: false,
        };
        let bytes = serde_json::to_vec(&record).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_RECORD {
            return Err("Restore operation record is too large".into());
        }
        let mut record_file = tempfile::NamedTempFile::new_in(base.join(DIR)).map_err(|e| e.to_string())?;
        record_file.write_all(&bytes).map_err(|e| e.to_string())?;
        record_file.flush().map_err(|e| e.to_string())?;
        record_file.as_file().sync_all().map_err(|e| e.to_string())?;
        record_file.persist_noclobber(path).map_err(|e| e.error.to_string())?;
        Ok(Self { base: base.to_path_buf(), id, file })
    }

    pub fn complete(self) -> Result<(), String> {
        let _lock = lock_base(&self.base)?;
        let path = operation_path(&self.base, &self.id)?;
        fs::remove_file(&path).map_err(|e| e.to_string())?;
        drop(self.file);
        fs::remove_file(path.with_extension("lock")).map_err(|e| e.to_string())
    }
}

fn list(base: &Path) -> Result<Vec<RestoreOperation>, String> {
    let _lock = lock_base(base)?;
    let directory = base.join(DIR);
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut records = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().into_string().map_err(|_| "Invalid restore operation filename".to_owned())?;
        if !name.ends_with(".json") {
            continue;
        }
        let id = name.strip_suffix(".json").ok_or("Invalid restore operation filename")?;
        let path = operation_path(base, id)?;
        let lock = OpenOptions::new().read(true).write(true).open(path.with_extension("lock")).map_err(|e| e.to_string())?;
        let active = match lock.try_lock() {
            Ok(()) => false,
            Err(std::fs::TryLockError::WouldBlock) => true,
            Err(std::fs::TryLockError::Error(e)) => return Err(e.to_string()),
        };
        let mut file = File::open(path).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        (&mut file).take(MAX_RECORD + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_RECORD {
            return Err("Restore operation record is too large".into());
        }
        let mut record: RestoreOperation = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if record.id != id || !matches!(record.kind.as_str(), "game" | "save") {
            return Err("Invalid restore operation record".into());
        }
        record.active = active;
        records.push(record);
    }
    records.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    Ok(records)
}

fn acknowledge(base: &Path, id: &str) -> Result<(), String> {
    let _lock = lock_base(base)?;
    let path = operation_path(base, id)?;
    let file = OpenOptions::new().read(true).write(true).open(path.with_extension("lock")).map_err(|e| e.to_string())?;
    file.try_lock().map_err(|e| format!("Restore operation is active or cannot be locked: {e}"))?;
    fs::remove_file(&path).map_err(|e| e.to_string())?;
    drop(file);
    fs::remove_file(path.with_extension("lock")).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_restore_operations_cmd(state: State<'_, AppState>) -> Result<Vec<RestoreOperation>, String> {
    list(&state.base_dir())
}

#[tauri::command]
pub fn acknowledge_restore_operation_cmd(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    acknowledge(&state.base_dir(), &id)?;
    let _ = app.emit("coldshelf://restore-operations-changed", ());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_operations_remain_visible_until_acknowledged() {
        let dir = tempfile::tempdir().unwrap();
        let pending = PendingRestore::begin(dir.path(), "save", Path::new("source"), Path::new("target")).unwrap();
        let id = pending.id.clone();
        assert!(list(dir.path()).unwrap()[0].active);
        assert!(acknowledge(dir.path(), &id).is_err());
        drop(pending);
        let records = list(dir.path()).unwrap();
        assert_eq!(records.len(), 1);
        assert!(!records[0].active);
        assert_eq!(records[0].target, std::path::absolute("target").unwrap());
        acknowledge(dir.path(), &id).unwrap();
        assert!(list(dir.path()).unwrap().is_empty());
        assert!(acknowledge(dir.path(), "../settings").is_err());
    }

    #[test]
    fn successful_operation_clears_its_record() {
        let dir = tempfile::tempdir().unwrap();
        PendingRestore::begin(dir.path(), "game", Path::new("source"), Path::new("target")).unwrap().complete().unwrap();
        assert!(list(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn child_holds_restore_operation_for_interruption_test() {
        let Some(base) = std::env::var_os("COLDSHELF_TEST_RESTORE_JOURNAL_CHILD") else { return };
        let base = PathBuf::from(base);
        let _pending = PendingRestore::begin(&base, "game", Path::new("archive"), Path::new("destination")).unwrap();
        fs::write(base.join("ready"), b"ready").unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !base.join("stop").exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        std::process::exit(42);
    }

    #[test]
    fn process_interruption_leaves_an_unlocked_notice() {
        let dir = tempfile::tempdir().unwrap();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg("restore_journal::tests::child_holds_restore_operation_for_interruption_test")
            .env("COLDSHELF_TEST_RESTORE_JOURNAL_CHILD", dir.path())
            .spawn().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !dir.path().join("ready").exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let ready = dir.path().join("ready").exists();
        let active = if ready { list(dir.path()).unwrap().first().is_some_and(|record| record.active) } else { false };
        fs::write(dir.path().join("stop"), b"stop").unwrap();
        let status = child.wait().unwrap();
        assert!(ready, "child did not create an operation");
        assert!(active);
        assert_eq!(status.code(), Some(42));
        let records = list(dir.path()).unwrap();
        assert_eq!(records.len(), 1);
        assert!(!records[0].active);
        assert_eq!(records[0].target, std::path::absolute("destination").unwrap());
        acknowledge(dir.path(), &records[0].id).unwrap();
    }
}
