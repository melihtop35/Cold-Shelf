use super::{
    remove_cancel_token, scan_config_from_settings, JobErrorPayload, JobFinishedPayload,
    JobStartedDto, TauriProgressReporter, TauriTaskProgressReporter, VolumeSwapRequiredPayload,
};
use crate::diagnostics::append_log;
use crate::state::AppState;
use coldshelf_core::{
    encode_base64, inspect_volume, list_archive_extras, read_archive_extra_bytes,
    resolve_store_restore_targets, restore_archive, verify_archive, ArchiveManifest,
    ColdShelfError, ExtraFileEntry, ManualGameSpec, RestoreJobOptions, RestoreResult,
    RestoreTargetSuggestion, SiblingOnlyVolumeProvider, StoreKind, VerifyReport, VolumeProvider,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc, LazyLock, Mutex};
use std::thread;
use tauri::{AppHandle, Emitter, Manager, State};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ExtraPreviewDto {
    pub relative_path: String,
    pub mime_type: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub size_bytes: usize,
    pub text_content: Option<String>,
    pub data_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RestoreJobRequest {
    pub volume_one_path: PathBuf,
    pub destination_dir: PathBuf,
    pub verify_extracted_files: bool,
    pub register_with_store: bool,
}

type SwapWaiterMap = Arc<Mutex<std::collections::HashMap<String, mpsc::Sender<PathBuf>>>>;

static SWAP_WAITERS: LazyLock<SwapWaiterMap> =
    LazyLock::new(|| Arc::new(Mutex::new(std::collections::HashMap::new())));

pub(crate) fn clear_swap_waiter(job_id: &str) {
    if let Ok(mut waiters) = SWAP_WAITERS.lock() {
        waiters.remove(job_id);
    }
}

struct TauriVolumeSwapProvider {
    app: AppHandle,
    job_id: String,
    swap_waiters: SwapWaiterMap,
}

impl VolumeProvider for TauriVolumeSwapProvider {
    fn request_volume(
        &self,
        archive_id: &str,
        game_title: &str,
        volume_index: u32,
        total_volumes: u32,
    ) -> coldshelf_core::Result<PathBuf> {
        let (tx, rx) = mpsc::channel();
        if let Ok(mut map) = self.swap_waiters.lock() {
            map.insert(self.job_id.clone(), tx);
        }

        let _ = self.app.emit(
            "coldshelf://volume-swap-required",
            VolumeSwapRequiredPayload {
                job_id: self.job_id.clone(),
                archive_id: archive_id.to_owned(),
                game_title: game_title.to_owned(),
                expected_volume_index: volume_index,
                total_volumes,
            },
        );

        let path = rx.recv().map_err(|_| ColdShelfError::Cancelled)?;
        Ok(path)
    }
}

#[tauri::command]
pub async fn verify_archive_cmd(app: AppHandle, path: PathBuf) -> Result<VerifyReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let reporter = TauriTaskProgressReporter::new(app, "verify_archive");
        verify_archive(&path, &SiblingOnlyVolumeProvider, Some(&reporter), None)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_save_sets_cmd(path: PathBuf) -> Result<Vec<coldshelf_core::restore::saves::SaveSetSummary>, String> {
    tauri::async_runtime::spawn_blocking(move || coldshelf_core::restore::saves::list_save_sets(&path).map_err(|e| e.to_string()))
        .await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn preview_save_restore_cmd(path: PathBuf, index: usize, target: PathBuf) -> Result<coldshelf_core::restore::saves::SaveRestorePreview, String> {
    tauri::async_runtime::spawn_blocking(move || coldshelf_core::restore::saves::preview_save_restore(&path, index, &target).map_err(|e| e.to_string()))
        .await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn restore_save_set_cmd(path: PathBuf, index: usize, target: PathBuf, expected_token: String) -> Result<coldshelf_core::restore::saves::SaveRestoreResult, String> {
    tauri::async_runtime::spawn_blocking(move || coldshelf_core::restore::saves::restore_save_set(&path, index, &target, &expected_token).map_err(|e| e.to_string()))
        .await.map_err(|e| e.to_string())?
}

fn manual_app_id_for_title(title: &str) -> String {
    let slug: String = title
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    format!("manual-{}", slug.trim_matches('-'))
}

fn normalized_manual_path_key(path: &Path) -> String {
    let resolved = if path.exists() {
        std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    } else {
        std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
    };
    let mut normalized = resolved.to_string_lossy().replace('\\', "/");
    if let Some(stripped) = normalized.strip_prefix("//?/") {
        normalized = stripped.to_owned();
    }
    while normalized.len() > 1 && normalized.ends_with('/') {
        normalized.pop();
    }
    #[cfg(target_os = "windows")]
    {
        normalized.to_ascii_lowercase()
    }
    #[cfg(not(target_os = "windows"))]
    {
        normalized
    }
}

fn manual_game_spec_from_restore(
    manifest: &ArchiveManifest,
    destination_dir: &Path,
) -> ManualGameSpec {
    let title = {
        let trimmed = manifest.game.title.trim();
        if !trimmed.is_empty() {
            trimmed.to_owned()
        } else {
            destination_dir
                .file_name()
                .and_then(|name| name.to_str())
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .unwrap_or("Manual Game")
                .to_owned()
        }
    };
    let install_path =
        std::path::absolute(destination_dir).unwrap_or_else(|_| destination_dir.to_path_buf());
    let executable_rel_path = manifest
        .game
        .executable_rel_path
        .as_deref()
        .map(str::trim)
        .filter(|rel| !rel.is_empty())
        .map(str::to_owned);
    let version_tag = {
        let trimmed = manifest.game.build_version.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    };
    ManualGameSpec {
        title,
        install_path,
        executable_rel_path,
        version_tag,
    }
}

fn upsert_manual_game_spec(
    manual_games: &mut Vec<ManualGameSpec>,
    mut spec: ManualGameSpec,
    manifest_app_id: Option<&str>,
) {
    let target_path_key = normalized_manual_path_key(&spec.install_path);
    let target_title = spec.title.trim();
    let target_app_id = manual_app_id_for_title(target_title);
    let manifest_id = manifest_app_id.map(str::trim).filter(|id| !id.is_empty());

    let mut matched_indices = Vec::new();
    for (idx, existing) in manual_games.iter().enumerate() {
        let same_path = normalized_manual_path_key(&existing.install_path) == target_path_key;
        let same_title =
            !target_title.is_empty() && existing.title.trim().eq_ignore_ascii_case(target_title);
        let existing_app_id = manual_app_id_for_title(&existing.title);
        let same_app_id = existing_app_id != "manual-"
            && (existing_app_id == target_app_id
                || manifest_id.is_some_and(|id| existing_app_id.eq_ignore_ascii_case(id)));
        if same_path || same_title || same_app_id {
            matched_indices.push(idx);
        }
    }

    if let Some(&first_idx) = matched_indices.first() {
        if spec.executable_rel_path.is_none() {
            spec.executable_rel_path = manual_games[first_idx].executable_rel_path.clone();
        }
        if spec.version_tag.is_none() {
            spec.version_tag = manual_games[first_idx].version_tag.clone();
        }
        manual_games[first_idx] = spec;
        for &dup_idx in matched_indices.iter().skip(1).rev() {
            manual_games.remove(dup_idx);
        }
    } else {
        manual_games.push(spec);
    }
}

fn persist_restored_manual_game(
    state: &AppState,
    manifest: &ArchiveManifest,
    destination_dir: &Path,
) -> Result<ManualGameSpec, String> {
    let spec = manual_game_spec_from_restore(manifest, destination_dir);
    let mut updated = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    upsert_manual_game_spec(
        &mut updated.manual_games,
        spec.clone(),
        Some(&manifest.game.store_app_id),
    );
    state.persist_settings(updated)?;
    Ok(spec)
}

#[tauri::command]
pub fn start_restore_job(
    app: AppHandle,
    state: State<'_, AppState>,
    request: RestoreJobRequest,
) -> Result<JobStartedDto, String> {
    let job_id = Uuid::new_v4().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut map) = state.cancel_tokens.lock() {
        map.insert(job_id.clone(), Arc::clone(&cancel));
    }

    let jid = job_id.clone();
    let swap_registry = SWAP_WAITERS.clone();
    append_log(
        "INFO",
        "restore_job",
        &format!(
            "Spawning restore job job_id={} vol1='{}' dest='{}' verify={}",
            jid,
            request.volume_one_path.display(),
            request.destination_dir.display(),
            request.verify_extracted_files
        ),
    );
    thread::spawn(move || {
        let _sleep_guard = crate::sleep_inhibitor::SleepInhibitor::acquire("restore_job");
        let reporter =
            TauriProgressReporter::new(app.clone(), "coldshelf://restore-progress", jid.clone());
        let provider = TauriVolumeSwapProvider {
            app: app.clone(),
            job_id: jid.clone(),
            swap_waiters: swap_registry,
        };
        let opts = RestoreJobOptions {
            volume_one_path: request.volume_one_path,
            destination_dir: request.destination_dir,
            verify_extracted_files: request.verify_extracted_files,
            register_with_store: request.register_with_store,
        };
        let preloaded_manifest = inspect_volume(&opts.volume_one_path).ok();
        let res: Result<RestoreResult, ColdShelfError> =
            restore_archive(&opts, &provider, Some(&reporter), Some(&cancel));
        remove_cancel_token(&app, &jid);
        match res {
            Ok(result) => {
                let app_state = app.state::<AppState>();
                if let Some(manifest) = preloaded_manifest
                    .as_ref()
                    .filter(|manifest| manifest.game.store == StoreKind::Manual)
                {
                    match persist_restored_manual_game(
                        &app_state,
                        manifest,
                        &result.destination_dir,
                    ) {
                        Ok(spec) => {
                            append_log(
                                "INFO",
                                "restore_job",
                                &format!(
                                    "Registered restored manual game title='{}' path='{}'",
                                    spec.title,
                                    spec.install_path.display()
                                ),
                            );
                        }
                        Err(err) => {
                            append_log(
                                "WARN",
                                "restore_job",
                                &format!(
                                    "Failed to register restored manual game title='{}': {}",
                                    manifest.game.title, err
                                ),
                            );
                            app_state.invalidate_scan_cache();
                        }
                    }
                } else {
                    app_state.invalidate_scan_cache();
                }
                append_log(
                    "INFO",
                    "restore_job",
                    &format!(
                        "Restore job finished job_id={} title='{}' files={}",
                        jid, result.game_title, result.restored_files
                    ),
                );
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
                    "restore_job",
                    &format!("Restore job ended with error job_id={} error='{}'", jid, err),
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

#[tauri::command]
pub fn confirm_volume_swap(job_id: String, volume_path: PathBuf) -> Result<(), String> {
    let sender = SWAP_WAITERS
        .lock()
        .map_err(|e| e.to_string())?
        .remove(&job_id)
        .ok_or_else(|| format!("no pending volume swap for job '{job_id}'"))?;
    sender.send(volume_path).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_archive_extras_cmd(
    volume_one_path: PathBuf,
) -> Result<Vec<ExtraFileEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        list_archive_extras(&volume_one_path).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn read_archive_extra_preview_cmd(
    volume_one_path: PathBuf,
    relative_path: String,
) -> Result<ExtraPreviewDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (mime_type, bytes) =
            read_archive_extra_bytes(&volume_one_path, &relative_path).map_err(|e| e.to_string())?;
        let size_bytes = bytes.len();
        let is_text = mime_type.starts_with("text/") || mime_type == "application/json";
        let text_content = if is_text {
            Some(String::from_utf8_lossy(&bytes).into_owned())
        } else {
            None
        };
        let data_url = if mime_type.starts_with("image/") || mime_type == "application/pdf" {
            Some(format!("data:{mime_type};base64,{}", encode_base64(&bytes)))
        } else {
            None
        };

        Ok(ExtraPreviewDto {
            relative_path,
            mime_type,
            size_bytes,
            text_content,
            data_url,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn resolve_restore_target_cmd(
    state: State<'_, AppState>,
    store: StoreKind,
    original_install_dir: String,
    game_title: String,
    required_bytes: Option<u64>,
) -> Result<RestoreTargetSuggestion, String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    let cfg = scan_config_from_settings(&settings);
    tauri::async_runtime::spawn_blocking(move || {
        resolve_store_restore_targets(
            store,
            &original_install_dir,
            &game_title,
            required_bytes,
            &cfg,
        )
    })
    .await
    .map_err(|e| e.to_string())
}

fn resolve_existing_restore_initial_dir(initial_dir: Option<PathBuf>) -> Option<PathBuf> {
    let mut cur = initial_dir?;
    loop {
        if cur.is_dir() {
            return Some(cur);
        }
        if !cur.pop() {
            return None;
        }
    }
}

#[tauri::command]
pub async fn pick_restore_target_dir_cmd(
    initial_dir: Option<PathBuf>,
) -> Result<Option<String>, String> {
    let mut dialog = rfd::AsyncFileDialog::new();
    if let Some(dir) = resolve_existing_restore_initial_dir(initial_dir) {
        dialog = dialog.set_directory(dir);
    }
    let picked = dialog.pick_folder().await;
    Ok(picked.map(|h| h.path().to_string_lossy().into_owned()))
}

#[tauri::command]
pub async fn check_restore_target_writable_cmd(
    destination_dir: PathBuf,
) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || coldshelf_core::is_path_writable(&destination_dir))
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{AppSettings, CachedInstalledScan};
    use crate::watcher::WatcherControl;
    use coldshelf_core::{
        ArchiveSummary, GameMetadata, MediaPreset, Platform, StoreManifestFormat, StoreManifestRef,
        VolumeInfo,
    };
    use std::collections::{BTreeMap, HashMap};
    use std::sync::atomic::AtomicU64;
    use std::time::Instant;

    fn test_app_state(root: &Path) -> AppState {
        AppState {
            settings: Mutex::new(AppSettings::default()),
            settings_path: root.join("settings.json"),
            catalog_path: root.join("catalog.sqlite"),
            cache_dir: root.join("cache"),
            cancel_tokens: Mutex::new(HashMap::new()),
            metadata_enrichment_running: Arc::new(AtomicBool::new(false)),
            metadata_enrichment_generation: Arc::new(AtomicU64::new(0)),
            installed_scan_cache: Mutex::new(Some(CachedInstalledScan {
                scanned_at: Instant::now(),
                entries: Vec::new(),
            })),
            watcher_control: Arc::new(WatcherControl::default()),
            quitting: Arc::new(AtomicBool::new(false)),
            activity_tracking_error: Arc::new(Mutex::new(None)),
            scheduled_backup_error: Arc::new(Mutex::new(None)),
            launch_restore_intent: Mutex::new(None),
        }
    }

    fn manual_manifest(
        title: &str,
        app_id: &str,
        executable_rel_path: Option<&str>,
        build_version: &str,
    ) -> ArchiveManifest {
        ArchiveManifest::new(
            Some("f47ac10b-58cc-4372-a567-0e02b2c3d479".to_owned()),
            GameMetadata {
                title: title.to_owned(),
                store: StoreKind::Manual,
                store_app_id: app_id.to_owned(),
                build_version: build_version.to_owned(),
                executable_rel_path: executable_rel_path.map(str::to_owned),
                original_install_dir: title.to_owned(),
                platform: Platform::Windows,
            },
            ArchiveSummary {
                original_size_bytes: 1024,
                compressed_size_bytes: 512,
                file_count: 1,
                compression_algo: "zstd".to_owned(),
                compression_level: 6,
                checksum_algo: "blake3".to_owned(),
                stream_blake3: "0".repeat(64),
                read_only: false,
            },
            VolumeInfo {
                index: 1,
                total: 1,
                media_preset: MediaPreset::SingleDrive,
                chunks: Vec::new(),
            },
            StoreManifestRef {
                format: StoreManifestFormat::ManualNone,
                snapshot_files: Vec::new(),
                metadata: BTreeMap::new(),
            },
        )
    }

    #[test]
    fn persist_restored_manual_game_inserts_updates_path_and_avoids_duplicates() {
        let root = std::env::temp_dir().join(format!("coldshelf-restore-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let state = test_app_state(&root);

        let first_dir = root.join("OldLocation").join("Chrono Quest");
        std::fs::create_dir_all(&first_dir).unwrap();
        let manifest_v1 = manual_manifest(
            "Chrono Quest",
            "manual-chrono-quest",
            Some("bin/ChronoQuest.exe"),
            "1.0.0",
        );

        let inserted = persist_restored_manual_game(&state, &manifest_v1, &first_dir).unwrap();
        assert_eq!(inserted.title, "Chrono Quest");
        assert_eq!(inserted.install_path, first_dir);
        assert_eq!(inserted.executable_rel_path.as_deref(), Some("bin/ChronoQuest.exe"));
        assert_eq!(inserted.version_tag.as_deref(), Some("1.0.0"));
        assert!(state.installed_scan_cache.lock().unwrap().is_none());

        // Restore the same game to a new destination folder with updated executable/version:
        // should update the existing entry instead of creating a duplicate.
        let second_dir = root.join("NewSSD").join("Chrono Quest");
        std::fs::create_dir_all(&second_dir).unwrap();
        let manifest_v2 = manual_manifest(
            "Chrono Quest",
            "manual-chrono-quest",
            Some("ChronoQuest_x64.exe"),
            "1.2.5",
        );

        let updated = persist_restored_manual_game(&state, &manifest_v2, &second_dir).unwrap();
        assert_eq!(updated.install_path, second_dir);

        let settings = state.settings.lock().unwrap().clone();
        assert_eq!(settings.manual_games.len(), 1);
        assert_eq!(settings.manual_games[0].install_path, second_dir);
        assert_eq!(
            settings.manual_games[0].executable_rel_path.as_deref(),
            Some("ChronoQuest_x64.exe")
        );
        assert_eq!(settings.manual_games[0].version_tag.as_deref(), Some("1.2.5"));

        let persisted: AppSettings =
            serde_json::from_str(&std::fs::read_to_string(&state.settings_path).unwrap()).unwrap();
        assert_eq!(persisted.manual_games.len(), 1);
        assert_eq!(persisted.manual_games[0].install_path, second_dir);

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn upsert_manual_game_spec_updates_by_normalized_path_and_deduplicates() {
        let root = std::env::temp_dir().join(format!("coldshelf-upsert-test-{}", Uuid::new_v4()));
        let game_dir = root.join("Games").join("Starlight");
        std::fs::create_dir_all(&game_dir).unwrap();

        let alt_path = PathBuf::from(format!("{}/", game_dir.to_string_lossy().replace('\\', "/")));
        let mut list = vec![
            ManualGameSpec {
                title: "Starlight Legacy".to_owned(),
                install_path: alt_path,
                executable_rel_path: Some("old.exe".to_owned()),
                version_tag: Some("0.9".to_owned()),
            },
            ManualGameSpec {
                title: "Starlight".to_owned(),
                install_path: root.join("Other").join("Starlight"),
                executable_rel_path: None,
                version_tag: None,
            },
        ];

        let manifest = manual_manifest("Starlight", "manual-starlight", None, "2.0");
        let spec = manual_game_spec_from_restore(&manifest, &game_dir);
        upsert_manual_game_spec(&mut list, spec, Some(&manifest.game.store_app_id));

        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "Starlight");
        assert_eq!(list[0].install_path, game_dir);
        // Preserves existing executable_rel_path when new manifest didn't specify one.
        assert_eq!(list[0].executable_rel_path.as_deref(), Some("old.exe"));
        assert_eq!(list[0].version_tag.as_deref(), Some("2.0"));

        std::fs::remove_dir_all(&root).unwrap();
    }
}
