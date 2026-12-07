use super::{
    remove_cancel_token, scan_config_from_settings, JobErrorPayload, JobFinishedPayload,
    JobStartedDto, TauriProgressReporter, TauriTaskProgressReporter,
};
use crate::diagnostics::append_log;
use crate::state::AppState;
use coldshelf_core::{
    assert_eligible_archive_target, inspect_vault,
    plan_vault_bundles_with_progress, scan_all_games, ColdShelfCatalog,
    GameEntry, ShelfArchiveRecord, VaultBundlePlan, VaultPackOptions, VaultSummary,
};
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VaultArchiveJobRequest {
    pub vault_root: PathBuf,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub target_base: Option<PathBuf>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub preserve_missing: Option<bool>,
    pub vault_label: String,
    pub games: Vec<GameEntry>,
    pub compression_level: i32,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub parity_redundancy_pct: Option<u8>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub save_paths: Option<std::collections::BTreeMap<String, Vec<PathBuf>>>,
}

#[tauri::command]
pub async fn plan_vault_bundles_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    target_mount_path: String,
    anchor_game_key: Option<String>,
    compression_level: i32,
    parity_redundancy_pct: Option<u8>,
) -> Result<VaultBundlePlan, String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    let cfg = scan_config_from_settings(&settings);
    let catalog_path = state.catalog_path.clone();
    let cached_installed = state.cached_installed_games(Duration::from_secs(60));

    tauri::async_runtime::spawn_blocking(move || {
        let reporter = TauriTaskProgressReporter::new(app.clone(), "plan_vault");
        let installed = if let Some(entries) = cached_installed {
            entries
        } else {
            reporter.emit_stage("scanning_library", 0, 0, "");
            let entries = scan_all_games(&cfg);
            app.state::<AppState>().store_installed_games(entries.clone());
            entries
        };
        let metadata_map = ColdShelfCatalog::open(&catalog_path)
            .and_then(|c| c.list_all_game_metadata())
            .unwrap_or_default();
        let target = PathBuf::from(&target_mount_path);
        if !target.is_dir() {
            return Err(format!("Archive folder is not available: {}", target.display()));
        }
        let mut target_volume = assert_eligible_archive_target(&target).map_err(|e| e.to_string())?;
        target_volume.mount_path = target_mount_path.clone();

        Ok(plan_vault_bundles_with_progress(
            &target_volume,
            &installed,
            &metadata_map,
            anchor_game_key.as_deref(),
            compression_level,
            parity_redundancy_pct,
            Some(&reporter),
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn inspect_coldshelf_vault_cmd(path: PathBuf) -> Result<VaultSummary, String> {
    tauri::async_runtime::spawn_blocking(move || inspect_vault(&path).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn start_vault_archive_job(
    app: AppHandle,
    state: State<'_, AppState>,
    request: VaultArchiveJobRequest,
) -> Result<JobStartedDto, String> {
    if let Some(blocked) = request.games.iter().find(|g| !g.is_archivable()) {
        return Err(format!(
            "Vault archiving is currently disabled for {} titles or OS-protected packages ('{}').",
            blocked.store.as_str(),
            blocked.title
        ));
    }
    let vault_root_check = request.vault_root.clone();
    let target_base = request.target_base.clone();
    let vol = tauri::async_runtime::spawn_blocking(move || {
        if let Some(base) = target_base {
            assert_eligible_archive_target(&base).map_err(|e| e.to_string())?;
            let resolved_base = coldshelf_core::storage::resolve_archive_path(&base)
                .map_err(|e| e.to_string())?;
            let resolved_root = coldshelf_core::storage::resolve_archive_path(&vault_root_check)
                .map_err(|e| e.to_string())?;
            if !resolved_root.starts_with(&resolved_base) || resolved_root == resolved_base {
                return Err("Vault must be inside the selected archive folder.".to_owned());
            }
        }
        assert_eligible_archive_target(&vault_root_check).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    let target_media_label = vol.label;

    let job_id = Uuid::new_v4().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut map) = state.cancel_tokens.lock() {
        map.insert(job_id.clone(), Arc::clone(&cancel));
    }

    let jid = job_id.clone();
    let catalog_path = state.catalog_path.clone();
    append_log(
        "INFO",
        "vault_job",
        &format!(
            "Spawning vault job job_id={} label='{}' games={} parity_pct={:?} root='{}'",
            jid,
            request.vault_label,
            request.games.len(),
            request.parity_redundancy_pct,
            request.vault_root.display()
        ),
    );
    thread::spawn(move || {
        let _sleep_guard = crate::sleep_inhibitor::SleepInhibitor::acquire("vault_archive_job");
        let reporter =
            TauriProgressReporter::new(app.clone(), "coldshelf://archive-progress", jid.clone());
        let outcome = coldshelf_core::vault::pack_games_into_vault_with_saves(
            &VaultPackOptions {
                vault_root: request.vault_root,
                vault_label: request.vault_label,
                games: request.games,
                compression_level: request.compression_level,
                parity_redundancy_pct: request.parity_redundancy_pct,
                enforce_removable_policy: true,
            },
            &request.save_paths.unwrap_or_default(),
            Some(&reporter),
            Some(&cancel),
        );
        remove_cancel_token(&app, &jid);
        match outcome {
            Ok(result) => {
                append_log(
                    "INFO",
                    "vault_job",
                    &format!(
                        "Vault job finished job_id={} label='{}' packed_games={} total_original_bytes={} total_compressed_bytes={}",
                        jid,
                        result.vault_label,
                        result.packed_games.len(),
                        result.total_original_bytes,
                        result.total_compressed_bytes
                    ),
                );
                let registration = (|| -> Result<(), String> {
                    let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
                    for g in &result.packed_games {
                        catalog.upsert_shelf_archive(&ShelfArchiveRecord {
                            archive_id: g.archive_id.clone(),
                            store: g.store,
                            store_app_id: g.store_app_id.clone(),
                            title: g.title.clone(),
                            build_version: g.build_version.clone(),
                            media_label: target_media_label.clone(),
                            shelf_id: None,
                            volume_count: 1,
                            original_size_bytes: g.original_size_bytes,
                            compressed_size_bytes: g.compressed_size_bytes,
                            archive_path: g.full_path.to_string_lossy().into_owned(),
                            archived_at: g.archived_at,
                            vault_id: Some(result.vault_id.clone()),
                            vault_label: Some(result.vault_label.clone()),
                        }).map_err(|e| e.to_string())?;
                        if request.preserve_missing.unwrap_or(false) {
                            catalog.preserve_missing_folder_archive(&g.archive_id)
                                .map_err(|e| e.to_string())?;
                        }
                    }
                    Ok(())
                })();
                if let Err(err) = registration {
                    let message = format!("Vault was created, but catalog registration failed: {err}");
                    append_log("ERROR", "vault_job", &message);
                    let _ = app.emit("coldshelf://job-error", JobErrorPayload {
                        job_id: jid,
                        error: message,
                    });
                    return;
                }
                let _ = app.emit(
                    "coldshelf://job-finished",
                    JobFinishedPayload {
                        job_id: jid,
                        result,
                    },
                );
            }
            Err(err) => {
                append_log(
                    "ERROR",
                    "vault_job",
                    &format!("Vault job ended with error job_id={} error='{}'", jid, err),
                );
                let _ = app.emit(
                    "coldshelf://job-error",
                    JobErrorPayload {
                        job_id: jid,
                        error: err.to_string(),
                    },
                );
            }
        }
    });

    Ok(JobStartedDto { job_id })
}
