use crate::diagnostics::append_log;
use crate::state::AppState;
pub use coldshelf_core::{
    acknowledge_restore_operation, list_restore_operations, resume_restore_operation,
    rollback_restore_operation, rollback_restore_operation_with_progress, RestoreOperation,
    RestoreOperationStage, RestoreRecoveryOutcome, RestoreRecoveryPreflight,
    RestoreRecoveryStrategy, SiblingOnlyVolumeProvider,
};
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
pub fn list_restore_operations_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<RestoreOperation>, String> {
    list_restore_operations(&state.base_dir()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn acknowledge_restore_operation_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    acknowledge_restore_operation(&state.base_dir(), &id).map_err(|e| e.to_string())?;
    let _ = app.emit("coldshelf://restore-operations-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn rollback_restore_operation_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<RestoreRecoveryOutcome, String> {
    let base = state.base_dir();
    let op_id = id.clone();
    let reporter_app = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let reporter =
            crate::commands::TauriTaskProgressReporter::new(reporter_app, "restore_recovery_action");
        rollback_restore_operation_with_progress(&base, &op_id, Some(&reporter), None)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?;

    let _ = app.emit("coldshelf://restore-operations-changed", ());
    match &res {
        Ok(outcome) => {
            app.state::<AppState>().invalidate_scan_cache();
            append_log(
                "INFO",
                "restore_recovery",
                &format!(
                    "Rolled back operation id={} kind={} restored={} removed={}",
                    outcome.operation_id,
                    outcome.kind,
                    outcome.restored_original_files,
                    outcome.removed_new_files
                ),
            );
        }
        Err(err) => {
            append_log(
                "ERROR",
                "restore_recovery",
                &format!("Rollback failed id={id} error={err}"),
            );
        }
    }
    res
}

#[tauri::command]
pub async fn resume_restore_operation_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<RestoreRecoveryOutcome, String> {
    let base = state.base_dir();
    let op_id = id.clone();
    let reporter_app = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let reporter =
            crate::commands::TauriTaskProgressReporter::new(reporter_app, "restore_recovery_action");
        resume_restore_operation(&base, &op_id, &SiblingOnlyVolumeProvider, Some(&reporter), None)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?;

    let _ = app.emit("coldshelf://restore-operations-changed", ());
    match &res {
        Ok(outcome) => {
            app.state::<AppState>().invalidate_scan_cache();
            append_log(
                "INFO",
                "restore_recovery",
                &format!(
                    "Resumed operation id={} kind={} installed={}",
                    outcome.operation_id, outcome.kind, outcome.installed_files
                ),
            );
        }
        Err(err) => {
            append_log(
                "ERROR",
                "restore_recovery",
                &format!("Resume failed id={id} error={err}"),
            );
        }
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use coldshelf_core::{BeginRestoreOperation, PendingRestoreOperation};
    use std::fs;
    use std::path::{Path, PathBuf};
    use uuid::Uuid;

    fn begin_test_op(
        base: &Path,
        kind: &str,
        source: &Path,
        target: &Path,
    ) -> PendingRestoreOperation {
        PendingRestoreOperation::begin(
            base,
            BeginRestoreOperation {
                id: Uuid::new_v4().to_string(),
                kind: kind.to_owned(),
                source: source.to_path_buf(),
                target: target.to_path_buf(),
                strategy: RestoreRecoveryStrategy::BackupAndRollback,
                archive_id: None,
                save_set_index: None,
                save_source_kind: None,
                workspace_dir: None,
                safety_dir: None,
                destination_existed_before: false,
                verify_extracted_files: true,
                register_with_store: false,
                filesystem_type: None,
                recovery_supported: false,
                unsupported_reason: Some("Test notice".to_owned()),
            },
        )
        .unwrap()
    }

    #[test]
    fn interrupted_operations_remain_visible_until_acknowledged() {
        let dir = tempfile::tempdir().unwrap();
        let pending = begin_test_op(dir.path(), "save", Path::new("source"), Path::new("target"));
        let id = pending.id().to_owned();
        assert!(list_restore_operations(dir.path()).unwrap()[0].active);
        assert!(acknowledge_restore_operation(dir.path(), &id).is_err());
        drop(pending);
        let records = list_restore_operations(dir.path()).unwrap();
        assert_eq!(records.len(), 1);
        assert!(!records[0].active);
        assert_eq!(records[0].target, std::path::absolute("target").unwrap());
        acknowledge_restore_operation(dir.path(), &id).unwrap();
        assert!(list_restore_operations(dir.path()).unwrap().is_empty());
        assert!(acknowledge_restore_operation(dir.path(), "../settings").is_err());
    }

    #[test]
    fn successful_operation_clears_its_record() {
        let dir = tempfile::tempdir().unwrap();
        begin_test_op(dir.path(), "game", Path::new("source"), Path::new("target"))
            .complete()
            .unwrap();
        assert!(list_restore_operations(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn child_holds_restore_operation_for_interruption_test() {
        let Some(base) = std::env::var_os("COLDSHELF_TEST_RESTORE_JOURNAL_CHILD") else {
            return;
        };
        let base = PathBuf::from(base);
        let _pending = begin_test_op(
            &base,
            "game",
            Path::new("archive"),
            Path::new("destination"),
        );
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
            .spawn()
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !dir.path().join("ready").exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let ready = dir.path().join("ready").exists();
        let active = if ready {
            list_restore_operations(dir.path())
                .unwrap()
                .first()
                .is_some_and(|record| record.active)
        } else {
            false
        };
        fs::write(dir.path().join("stop"), b"stop").unwrap();
        let status = child.wait().unwrap();
        assert!(ready, "child did not create an operation");
        assert!(active);
        assert_eq!(status.code(), Some(42));
        let records = list_restore_operations(dir.path()).unwrap();
        assert_eq!(records.len(), 1);
        assert!(!records[0].active);
        assert_eq!(
            records[0].target,
            std::path::absolute("destination").unwrap()
        );
        acknowledge_restore_operation(dir.path(), &records[0].id).unwrap();
    }
}
