use crate::state::{AppSettings, AppState};
use crate::watcher::collect_storage_devices;
use chrono::Utc;
use coldshelf_core::accounts;
use coldshelf_core::{
    advise_media, apply_sync_back, assert_eligible_archive_target, compute_sync_diff,
    encode_base64, fetch_game_artwork, generate_case_pdf, has_steamgriddb_api_key, inspect_vault,
    inspect_volume, list_archive_extras, list_classified_storage_volumes, metadata_game_key,
    pack_archive, pack_games_into_vault, plan_vault_bundles, read_archive_extra_bytes,
    recommend_best_fit_device, repair_shelf_volume, resolve_game_metadata, restore_archive,
    save_steamgriddb_api_key, scan_all_games, scan_shelf_health, verify_archive,
    ArchiveJobOptions, ArchiveManifest, ArtworkBundle, BestFitRecommendation, CatalogStats,
    ClassifiedStorageVolume, ColdShelfCatalog, ColdShelfError, ExtraFileEntry, GameEntry,
    GameRichMetadata, LinkedAccountInfo, ManualAdapter, ManualGameSpec, MediaAdvisorReport,
    MediaPreset, MetadataResolveInput, OAuthConfigUrls, Platform, PrintCaseRequest,
    PrintCaseResult, ProgressReporter, RestoreJobOptions, RestoreResult, ScanConfig,
    ShelfArchiveRecord, ShelfHealthReport, ShelfRepairReport, SiblingOnlyVolumeProvider,
    StoreKind, SyncBackPlan, SyncBackResult, UnifiedGameEntry, VaultBundlePlan, VaultPackOptions,
    VaultSummary, VerifyReport, VolumeProvider, CORE_VERSION, SPEC_VERSION,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Instant;
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub core_version: &'static str,
    pub spec_version: &'static str,
    pub platform: Platform,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobStartedDto {
    pub job_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobProgressPayload {
    job_id: String,
    phase: String,
    current_file: String,
    bytes_processed: u64,
    total_bytes: u64,
    bytes_per_sec: u64,
    eta_seconds: Option<u64>,
    current_volume: u32,
    total_volumes: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct VolumeSwapRequiredPayload {
    job_id: String,
    archive_id: String,
    game_title: String,
    expected_volume_index: u32,
    total_volumes: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobFinishedPayload<T: Serialize> {
    job_id: String,
    result: T,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobErrorPayload {
    job_id: String,
    error: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveJobRequest {
    pub game: GameEntry,
    pub output_dir: PathBuf,
    pub media_preset: MediaPreset,
    pub custom_volume_bytes: Option<u64>,
    pub compression_level: i32,
    pub emit_iso: bool,
    #[serde(default)]
    pub parity_redundancy_pct: Option<u8>,
    #[serde(default)]
    pub extra_files: Vec<PathBuf>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultArchiveJobRequest {
    pub vault_root: PathBuf,
    pub vault_label: String,
    pub games: Vec<GameEntry>,
    pub compression_level: i32,
    #[serde(default)]
    pub parity_redundancy_pct: Option<u8>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtraPreviewDto {
    pub relative_path: String,
    pub mime_type: String,
    pub size_bytes: usize,
    pub text_content: Option<String>,
    pub data_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreJobRequest {
    pub volume_one_path: PathBuf,
    pub destination_dir: PathBuf,
    pub verify_extracted_files: bool,
    pub register_with_store: bool,
}

struct TauriProgressReporter {
    app: AppHandle,
    event_name: &'static str,
    job_id: String,
    started_at: Instant,
    last_emit: Mutex<Instant>,
}

impl TauriProgressReporter {
    fn new(app: AppHandle, event_name: &'static str, job_id: String) -> Self {
        Self {
            app,
            event_name,
            job_id,
            started_at: Instant::now(),
            last_emit: Mutex::new(Instant::now()),
        }
    }
}

impl ProgressReporter for TauriProgressReporter {
    fn on_progress(&self, phase: &str, bytes_processed: u64, total_bytes: u64, current_item: &str) {
        let should_emit = if let Ok(mut last) = self.last_emit.lock() {
            if last.elapsed().as_millis() >= 100 || bytes_processed >= total_bytes {
                *last = Instant::now();
                true
            } else {
                false
            }
        } else {
            true
        };
        if !should_emit {
            return;
        }

        let elapsed = self.started_at.elapsed().as_secs_f64().max(0.05);
        let speed = (bytes_processed as f64 / elapsed) as u64;
        let eta_seconds = if speed > 0 && total_bytes > bytes_processed {
            Some((total_bytes - bytes_processed) / speed)
        } else {
            Some(0)
        };

        let _ = self.app.emit(
            self.event_name,
            JobProgressPayload {
                job_id: self.job_id.clone(),
                phase: phase.to_owned(),
                current_file: current_item.to_owned(),
                bytes_processed,
                total_bytes,
                bytes_per_sec: speed,
                eta_seconds,
                current_volume: 1,
                total_volumes: 1,
            },
        );
    }
}

type SwapWaiterMap = Arc<Mutex<std::collections::HashMap<String, mpsc::Sender<PathBuf>>>>;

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

fn scan_config_from_settings(settings: &AppSettings) -> ScanConfig {
    ScanConfig {
        steam_paths: settings.steam_paths.clone(),
        gog_paths: settings.gog_paths.clone(),
        epic_paths: settings.epic_paths.clone(),
        amazon_paths: settings.amazon_paths.clone(),
        manual_games: settings.manual_games.clone(),
    }
}

#[tauri::command]
pub fn get_app_info() -> AppInfo {
    AppInfo {
        name: "ColdShelf",
        version: env!("CARGO_PKG_VERSION"),
        core_version: CORE_VERSION,
        spec_version: SPEC_VERSION,
        platform: Platform::current(),
    }
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    state.persist_settings(settings)
}

#[tauri::command]
pub fn scan_installed_games(state: State<'_, AppState>) -> Result<Vec<GameEntry>, String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    Ok(scan_all_games(&scan_config_from_settings(&settings)))
}

#[tauri::command]
pub fn get_unified_library(state: State<'_, AppState>) -> Result<Vec<UnifiedGameEntry>, String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    let installed = scan_all_games(&scan_config_from_settings(&settings));
    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    catalog
        .build_unified_library(&installed)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn add_manual_game(
    state: State<'_, AppState>,
    spec: ManualGameSpec,
) -> Result<GameEntry, String> {
    let entry = ManualAdapter::from_spec(&spec).map_err(|e| e.to_string())?;
    let mut updated = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    updated.manual_games.push(spec);
    state.persist_settings(updated)?;
    Ok(entry)
}

#[tauri::command]
pub fn advise_media_cmd(
    game_path: PathBuf,
    compression_level: i32,
) -> Result<MediaAdvisorReport, String> {
    advise_media(&game_path, compression_level).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn recommend_best_fit_cmd(
    game_path: PathBuf,
    compression_level: i32,
) -> Result<BestFitRecommendation, String> {
    let advisor = advise_media(&game_path, compression_level).map_err(|e| e.to_string())?;
    let volumes = list_classified_storage_volumes();
    Ok(recommend_best_fit_device(advisor, &volumes))
}

#[tauri::command]
pub fn list_storage_devices() -> Vec<ClassifiedStorageVolume> {
    collect_storage_devices()
}

#[tauri::command]
pub fn inspect_coldshelf_media(path: PathBuf) -> Result<ArchiveManifest, String> {
    inspect_volume(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn verify_archive_cmd(path: PathBuf) -> Result<VerifyReport, String> {
    verify_archive(&path, &SiblingOnlyVolumeProvider, None, None).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn start_archive_job(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ArchiveJobRequest,
) -> Result<JobStartedDto, String> {
    // Enforce Strict Removable Media Policy before starting any loose archive job!
    let target_media_label = if !request.emit_iso {
        let vol = assert_eligible_archive_target(&request.output_dir).map_err(|e| e.to_string())?;
        vol.label
    } else {
        format!("ISO ({:?})", request.media_preset)
    };

    let job_id = Uuid::new_v4().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut map) = state.cancel_tokens.lock() {
        map.insert(job_id.clone(), Arc::clone(&cancel));
    }

    let jid = job_id.clone();
    let catalog_path = state.catalog_path.clone();
    thread::spawn(move || {
        let reporter =
            TauriProgressReporter::new(app.clone(), "coldshelf://archive-progress", jid.clone());
        let opts = ArchiveJobOptions {
            source_dir: request.game.install_path.clone(),
            output_dir: request.output_dir,
            media_preset: request.media_preset,
            custom_volume_bytes: request.custom_volume_bytes,
            max_chunk_bytes: None,
            compression_level: request.compression_level,
            emit_iso: request.emit_iso,
            parity_redundancy_pct: request.parity_redundancy_pct,
            extra_files: request.extra_files,
        };
        match pack_archive(&request.game, &opts, Some(&reporter), Some(&cancel)) {
            Ok(result) => {
                if let Ok(catalog) = ColdShelfCatalog::open(&catalog_path) {
                    let archive_path = result
                        .output_paths
                        .first()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let _ = catalog.upsert_shelf_archive(&ShelfArchiveRecord {
                        archive_id: result.archive_id.clone(),
                        store: request.game.store,
                        store_app_id: request.game.store_app_id.clone(),
                        title: request.game.title.clone(),
                        build_version: request.game.build_version.clone(),
                        media_label: target_media_label,
                        shelf_id: None,
                        volume_count: result.volume_count,
                        original_size_bytes: result.original_size_bytes,
                        compressed_size_bytes: result.compressed_size_bytes,
                        archive_path,
                        archived_at: Utc::now(),
                        vault_id: None,
                        vault_label: None,
                    });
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
    thread::spawn(move || {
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
        let res: Result<RestoreResult, ColdShelfError> =
            restore_archive(&opts, &provider, Some(&reporter), Some(&cancel));
        match res {
            Ok(result) => {
                let _ = app.emit(
                    "coldshelf://job-finished",
                    JobFinishedPayload {
                        job_id: jid,
                        result,
                    },
                );
            }
            Err(err) => {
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

static SWAP_WAITERS: std::sync::LazyLock<SwapWaiterMap> =
    std::sync::LazyLock::new(|| Arc::new(Mutex::new(std::collections::HashMap::new())));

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
pub fn cancel_job(state: State<'_, AppState>, job_id: String) -> Result<(), String> {
    if let Ok(map) = state.cancel_tokens.lock() {
        if let Some(flag) = map.get(&job_id) {
            flag.store(true, Ordering::Relaxed);
        }
    }
    if let Ok(mut waiters) = SWAP_WAITERS.lock() {
        waiters.remove(&job_id);
    }
    Ok(())
}

#[tauri::command]
pub fn get_linked_accounts(state: State<'_, AppState>) -> Result<Vec<LinkedAccountInfo>, String> {
    state
        .settings
        .lock()
        .map(|s| s.linked_accounts.clone())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_oauth_urls() -> OAuthConfigUrls {
    accounts::get_oauth_urls()
}

#[tauri::command]
pub fn link_steam_account(
    state: State<'_, AppState>,
    steam_id64: String,
    api_key: String,
) -> Result<LinkedAccountInfo, String> {
    let mut catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    let (info, _) =
        accounts::link_steam_account(&mut catalog, &steam_id64, &api_key).map_err(|e| e.to_string())?;
    state.upsert_linked_account(info.clone())?;
    Ok(info)
}

#[tauri::command]
pub fn link_gog_account(
    state: State<'_, AppState>,
    auth_code: String,
) -> Result<LinkedAccountInfo, String> {
    let mut catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    let (info, _) =
        accounts::link_gog_account(&mut catalog, &auth_code).map_err(|e| e.to_string())?;
    state.upsert_linked_account(info.clone())?;
    Ok(info)
}

#[tauri::command]
pub fn link_epic_account(
    state: State<'_, AppState>,
    auth_code: String,
) -> Result<LinkedAccountInfo, String> {
    let mut catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    let (info, _) =
        accounts::link_epic_account(&mut catalog, &auth_code).map_err(|e| e.to_string())?;
    state.upsert_linked_account(info.clone())?;
    Ok(info)
}

#[tauri::command]
pub fn sync_amazon_library(state: State<'_, AppState>) -> Result<LinkedAccountInfo, String> {
    let amazon_paths = state
        .settings
        .lock()
        .map(|s| s.amazon_paths.clone())
        .map_err(|e| e.to_string())?;
    let mut catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    let (info, _) =
        accounts::sync_amazon_local(&mut catalog, &amazon_paths).map_err(|e| e.to_string())?;
    state.upsert_linked_account(info.clone())?;
    Ok(info)
}

#[tauri::command]
pub fn sync_all_accounts(state: State<'_, AppState>) -> Result<Vec<LinkedAccountInfo>, String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    let mut catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    let mut updated = Vec::new();
    for acc in &settings.linked_accounts {
        let res = accounts::refresh_account(&mut catalog, acc, &settings.amazon_paths)
            .map_err(|e| e.to_string())?;
        updated.push(res);
    }
    let mut new_settings = settings;
    new_settings.linked_accounts = updated.clone();
    state.persist_settings(new_settings)?;
    Ok(updated)
}

#[tauri::command]
pub fn unlink_account(state: State<'_, AppState>, store: StoreKind) -> Result<(), String> {
    let label = state
        .settings
        .lock()
        .map_err(|e| e.to_string())?
        .linked_accounts
        .iter()
        .find(|a| a.store == store)
        .and_then(|a| a.account_label.clone());

    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    accounts::unlink_account(&catalog, store, label.as_deref()).map_err(|e| e.to_string())?;
    state.remove_linked_account(store)?;
    Ok(())
}

#[tauri::command]
pub fn save_steamgriddb_key(api_key: String) -> Result<bool, String> {
    save_steamgriddb_api_key(&api_key).map_err(|e| e.to_string())?;
    has_steamgriddb_api_key().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn has_steamgriddb_key_cmd() -> Result<bool, String> {
    has_steamgriddb_api_key().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn fetch_game_artwork_cmd(
    state: State<'_, AppState>,
    title: String,
    store: StoreKind,
    app_id: String,
) -> Result<ArtworkBundle, String> {
    let key = metadata_game_key(store, &app_id);
    if let Ok(catalog) = ColdShelfCatalog::open(&state.catalog_path) {
        if let Ok(Some(meta)) = catalog.get_game_metadata(&key) {
            if meta.cover_path.as_ref().is_some_and(|p| p.is_file()) {
                return Ok(ArtworkBundle {
                    game_title: meta.title,
                    source: meta.source,
                    cover_path: meta.cover_path.clone(),
                    grid_path: meta.cover_path,
                    hero_path: meta.hero_path,
                    logo_path: meta.logo_path,
                    notes: vec!["Resolved from local keyless metadata cache.".to_owned()],
                });
            }
        }
    }
    let cache_root = state.cache_dir.join("artwork_cache");
    let resolved = resolve_game_metadata(
        &MetadataResolveInput {
            title: title.clone(),
            store,
            store_app_id: app_id.clone(),
            install_path: None,
        },
        &state.cache_dir,
        None,
    );
    if let Ok(meta) = resolved {
        if let Ok(catalog) = ColdShelfCatalog::open(&state.catalog_path) {
            let _ = catalog.upsert_game_metadata(&meta);
        }
        return Ok(ArtworkBundle {
            game_title: title,
            source: meta.source,
            cover_path: meta.cover_path.clone(),
            grid_path: meta.cover_path,
            hero_path: meta.hero_path,
            logo_path: meta.logo_path,
            notes: vec!["Resolved via keyless metadata engine.".to_owned()],
        });
    }
    fetch_game_artwork(&title, store, &app_id, &cache_root).map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MetadataUpdatedPayload {
    game_key: String,
    metadata: GameRichMetadata,
    completed: usize,
    total: usize,
}

struct AtomicFlagResetGuard(Arc<AtomicBool>);

impl Drop for AtomicFlagResetGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[tauri::command]
pub fn get_game_metadata_cmd(
    state: State<'_, AppState>,
    game_key: String,
) -> Result<Option<GameRichMetadata>, String> {
    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    catalog
        .get_game_metadata(&game_key)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn start_metadata_enrichment_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<usize, String> {
    if state
        .metadata_enrichment_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Ok(0);
    }

    let reset_guard = AtomicFlagResetGuard(Arc::clone(&state.metadata_enrichment_running));
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    let installed = scan_all_games(&scan_config_from_settings(&settings));
    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    let unified = catalog
        .build_unified_library(&installed)
        .map_err(|e| e.to_string())?;

    let force = force_refresh.unwrap_or(false);
    let mut targets: Vec<(MetadataResolveInput, Option<GameRichMetadata>)> = Vec::new();
    for entry in unified {
        let missing_art = entry
            .metadata
            .as_ref()
            .and_then(|m| m.cover_path.as_ref())
            .is_none_or(|p| !p.is_file());
        let missing_info = entry
            .metadata
            .as_ref()
            .is_none_or(|m| m.description.is_none() || m.developer.is_none());
        if force || entry.metadata.is_none() || missing_art || missing_info {
            targets.push((
                MetadataResolveInput {
                    title: entry.title,
                    store: entry.store,
                    store_app_id: entry.store_app_id,
                    install_path: entry.install_path,
                },
                if force { None } else { entry.metadata },
            ));
        }
    }

    let total = targets.len();
    if total == 0 {
        drop(reset_guard);
        return Ok(0);
    }

    let catalog_path = state.catalog_path.clone();
    let cache_dir = state.cache_dir.clone();
    thread::spawn(move || {
        let _guard = reset_guard;
        let catalog = ColdShelfCatalog::open(&catalog_path).ok();
        for (idx, (input, existing)) in targets.into_iter().enumerate() {
            if let Ok(meta) = resolve_game_metadata(&input, &cache_dir, existing.as_ref()) {
                if let Some(cat) = catalog.as_ref() {
                    let _ = cat.upsert_game_metadata(&meta);
                }
                let _ = app.emit(
                    "coldshelf://metadata-updated",
                    MetadataUpdatedPayload {
                        game_key: meta.game_key.clone(),
                        metadata: meta,
                        completed: idx + 1,
                        total,
                    },
                );
            }
            thread::sleep(std::time::Duration::from_millis(200));
        }
    });

    Ok(total)
}

#[tauri::command]
pub fn generate_case_pdf_cmd(request: PrintCaseRequest) -> Result<PrintCaseResult, String> {
    generate_case_pdf(&request).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn preview_sync_back_cmd(
    installed_dir: PathBuf,
    archive_vol1_dir: PathBuf,
    live_build_version: Option<String>,
) -> Result<SyncBackPlan, String> {
    compute_sync_diff(
        &installed_dir,
        &archive_vol1_dir,
        live_build_version.as_deref(),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn run_sync_back_cmd(
    game: GameEntry,
    archive_vol1_dir: PathBuf,
    compression_level: i32,
    parity_redundancy_pct: Option<u8>,
) -> Result<SyncBackResult, String> {
    apply_sync_back(
        &game,
        &archive_vol1_dir,
        compression_level,
        parity_redundancy_pct,
        true,
        None,
        None,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn scan_shelf_health_cmd(volume_dir: PathBuf) -> Result<ShelfHealthReport, String> {
    scan_shelf_health(&volume_dir).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn repair_shelf_volume_cmd(volume_dir: PathBuf) -> Result<ShelfRepairReport, String> {
    repair_shelf_volume(&volume_dir).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_catalog_stats_cmd(state: State<'_, AppState>) -> Result<CatalogStats, String> {
    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    catalog.compute_catalog_stats().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_archive_extras_cmd(volume_one_path: PathBuf) -> Result<Vec<ExtraFileEntry>, String> {
    list_archive_extras(&volume_one_path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn read_archive_extra_preview_cmd(
    volume_one_path: PathBuf,
    relative_path: String,
) -> Result<ExtraPreviewDto, String> {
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
}

#[tauri::command]
pub fn read_local_image_data_url_cmd(path: PathBuf) -> Result<Option<String>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    if meta.len() > 10 * 1024 * 1024 {
        return Ok(None);
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => return Ok(None),
    };
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    Ok(Some(format!(
        "data:{mime};base64,{}",
        encode_base64(&bytes)
    )))
}

#[tauri::command]
pub fn plan_vault_bundles_cmd(
    state: State<'_, AppState>,
    target_mount_path: String,
    anchor_game_key: Option<String>,
    compression_level: i32,
) -> Result<VaultBundlePlan, String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    let installed = scan_all_games(&scan_config_from_settings(&settings));
    let metadata_map = ColdShelfCatalog::open(&state.catalog_path)
        .and_then(|c| c.list_all_game_metadata())
        .unwrap_or_default();
    let volumes = list_classified_storage_volumes();

    let norm = |s: &str| s.replace('\\', "/").trim_end_matches('/').to_ascii_lowercase();
    let target_norm = norm(&target_mount_path);
    let target_volume = volumes
        .iter()
        .find(|v| norm(&v.mount_path) == target_norm)
        .ok_or_else(|| format!("Removable volume '{}' not found.", target_mount_path))?;

    Ok(plan_vault_bundles(
        target_volume,
        &installed,
        &metadata_map,
        anchor_game_key.as_deref(),
        compression_level,
    ))
}

#[tauri::command]
pub fn inspect_coldshelf_vault_cmd(path: PathBuf) -> Result<VaultSummary, String> {
    inspect_vault(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn start_vault_archive_job(
    app: AppHandle,
    state: State<'_, AppState>,
    request: VaultArchiveJobRequest,
) -> Result<JobStartedDto, String> {
    let vol = assert_eligible_archive_target(&request.vault_root).map_err(|e| e.to_string())?;
    let target_media_label = vol.label;

    let job_id = Uuid::new_v4().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut map) = state.cancel_tokens.lock() {
        map.insert(job_id.clone(), Arc::clone(&cancel));
    }

    let jid = job_id.clone();
    let catalog_path = state.catalog_path.clone();
    thread::spawn(move || {
        let reporter =
            TauriProgressReporter::new(app.clone(), "coldshelf://archive-progress", jid.clone());
        match pack_games_into_vault(
            &VaultPackOptions {
                vault_root: request.vault_root,
                vault_label: request.vault_label,
                games: request.games,
                compression_level: request.compression_level,
                parity_redundancy_pct: request.parity_redundancy_pct,
                enforce_removable_policy: true,
            },
            Some(&reporter),
            Some(&cancel),
        ) {
            Ok(result) => {
                if let Ok(catalog) = ColdShelfCatalog::open(&catalog_path) {
                    for g in &result.packed_games {
                        let _ = catalog.upsert_shelf_archive(&ShelfArchiveRecord {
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
                        });
                    }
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
