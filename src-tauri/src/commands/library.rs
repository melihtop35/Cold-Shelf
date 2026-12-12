use super::{scan_config_from_settings, TauriTaskProgressReporter};
use crate::state::AppState;
use chrono::Utc;
use coldshelf_core::{
    apply_metadata_candidate, group_library_entries, metadata_game_key,
    resolve_game_metadata_with_policy, scan_all_games, search_metadata_candidates, CatalogStats,
    ColdShelfCatalog, CoverAspect, DedupConfig, GameEntry, GameRichMetadata, GroupedGameEntry,
    LocalGameActivity, ManualAdapter, ManualGameSpec, MetadataFieldSources, MetadataResolveInput,
    MetadataSearchCandidate, PersonalGameCopy, PersonalGameData, PersonalGamePatch,
    PersonalGameRevision, StoreKind, UnifiedGameEntry, CURRENT_METADATA_SCHEMA_VERSION,
};
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

const SCAN_CACHE_TTL: Duration = Duration::from_secs(15);
const ENRICHMENT_SCAN_CACHE_TTL: Duration = Duration::from_secs(30);
const ENRICHMENT_STAGGER_DELAY_MS: u64 = 1200;
/// Cooldown before automatically re-querying games already attempted on the current
/// schema version that still lack fields (e.g., no transparent logo on any provider
/// or `no_confident_match`). Manual/force refreshes (`force = true`) bypass this.
const INCOMPLETE_METADATA_RETRY_COOLDOWN_SECS: i64 = 7 * 24 * 60 * 60;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LocalActivitySnapshot {
    pub games: BTreeMap<String, LocalGameActivity>,
    pub error: Option<String>,
}

#[tauri::command]
pub async fn get_local_activity_cmd(state: State<'_, AppState>) -> Result<LocalActivitySnapshot, String> {
    let catalog_path = state.catalog_path.clone();
    let error = state.activity_tracking_error.lock().map_err(|e| e.to_string())?.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let games = catalog.list_local_game_activity().map_err(|e| e.to_string())?;
        Ok(LocalActivitySnapshot { games, error })
    }).await.map_err(|e| e.to_string())?
}

fn reconcile_personal_groups(
    catalog: &mut ColdShelfCatalog,
    groups: &mut [GroupedGameEntry],
) -> Result<(), String> {
    let keys: Vec<Vec<String>> = groups.iter()
        .map(|group| group.copies.iter()
            .map(|copy| format!("{}:{}", copy.store.as_str(), copy.store_app_id))
            .collect())
        .collect();
    let personal = catalog.reconcile_personal_game_groups(&keys).map_err(|e| e.to_string())?;
    for (group, data) in groups.iter_mut().zip(personal) {
        group.personal = if data.is_empty() { None } else { Some(data) };
    }
    Ok(())
}

#[tauri::command]
pub async fn reconcile_personal_game_group_cmd(
    state: State<'_, AppState>,
    keys: Vec<String>,
) -> Result<Vec<PersonalGameCopy>, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog.reconcile_personal_game_group(&keys).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn save_personal_game_group_cmd(
    state: State<'_, AppState>,
    expected: Vec<PersonalGameCopy>,
    data: PersonalGameData,
) -> Result<(), String> {
    let catalog_path = state.catalog_path.clone();
    let personal_root = state.base_dir().join("personal_artwork");
    tauri::async_runtime::spawn_blocking(move || {
        for token in [&data.cover_override, &data.hero_override].into_iter().flatten() {
            crate::personal_artwork::resolve(&personal_root, token)?;
        }
        let mut catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog.save_personal_game_group(&expected, &data).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn personal_game_history_cmd(
    state: State<'_, AppState>,
    keys: Vec<String>,
) -> Result<Vec<PersonalGameRevision>, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog.personal_game_history(&keys).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn patch_personal_game_groups_cmd(
    state: State<'_, AppState>,
    groups: Vec<Vec<PersonalGameCopy>>,
    patch: PersonalGamePatch,
) -> Result<Vec<PersonalGameCopy>, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog.patch_personal_game_groups(&groups, &patch).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())?
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MetadataUpdatedPayload {
    pub game_key: String,
    pub metadata: GameRichMetadata,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub completed: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total: usize,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ClearMetadataCacheResult {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub deleted_rows: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub cleared_files: usize,
}

struct AtomicFlagResetGuard {
    running: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
    my_generation: u64,
}

impl Drop for AtomicFlagResetGuard {
    fn drop(&mut self) {
        if self.generation.load(Ordering::SeqCst) == self.my_generation {
            self.running.store(false, Ordering::SeqCst);
        }
    }
}

#[tauri::command]
pub async fn scan_installed_games(state: State<'_, AppState>) -> Result<Vec<GameEntry>, String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    let cfg = scan_config_from_settings(&settings);
    tauri::async_runtime::spawn_blocking(move || scan_all_games(&cfg))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_unified_library(
    state: State<'_, AppState>,
) -> Result<Vec<UnifiedGameEntry>, String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    let cfg = scan_config_from_settings(&settings);
    let catalog_path = state.catalog_path.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let installed = scan_all_games(&cfg);
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let volumes = coldshelf_core::list_classified_storage_volumes();
        let _ = coldshelf_core::reconcile_shelf_with_mounted_volumes(&catalog, &volumes);
        let mut entries = catalog
            .build_unified_library_with_game_pass(&installed, settings.include_xbox_game_pass)
            .map_err(|e| e.to_string())?;
        let emu_discovered = coldshelf_core::scan_emulator_profiles(&settings.emulator_profiles);
        catalog
            .attach_emulator_game_info(&mut entries, &emu_discovered)
            .map_err(|e| e.to_string())?;
        Ok(entries)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_cached_grouped_library_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<GroupedGameEntry>, String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    let dedup_cfg = DedupConfig {
        hide_duplicates: settings.hide_duplicates,
        fuzzy_matching: settings.fuzzy_duplicate_matching,
        store_priority_order: settings.store_priority_order.clone(),
    };
    let catalog_path = state.catalog_path.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let mut catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let unified = catalog
            .build_unified_library_with_game_pass(&[], settings.include_xbox_game_pass)
            .map_err(|e| e.to_string())?;
        let exclusions: std::collections::HashSet<String> = catalog
            .list_dedup_exclusions()
            .map_err(|e| e.to_string())?
            .into_iter()
            .collect();
        let mut groups = group_library_entries(&unified, &exclusions, &dedup_cfg);
        reconcile_personal_groups(&mut catalog, &mut groups)?;
        Ok(groups)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_grouped_library_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<Vec<GroupedGameEntry>, String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    let cfg = scan_config_from_settings(&settings);
    let dedup_cfg = DedupConfig {
        hide_duplicates: settings.hide_duplicates,
        fuzzy_matching: settings.fuzzy_duplicate_matching,
        store_priority_order: settings.store_priority_order.clone(),
    };
    let catalog_path = state.catalog_path.clone();
    let cached_installed = if force_refresh.unwrap_or(false) {
        None
    } else {
        state.cached_installed_games(SCAN_CACHE_TTL)
    };

    let (grouped, fresh_installed) = tauri::async_runtime::spawn_blocking(move || {
        let reporter = TauriTaskProgressReporter::new(app.clone(), "scan_library");
        let (installed, scanned_fresh) = match cached_installed {
            Some(cached) => (cached, None),
            None => {
                reporter.emit_stage("scanning_stores", 1, 3, "");
                let scanned = coldshelf_core::stores::scan_all_games_with_progress(&cfg, |games| {
                    app.state::<AppState>().store_installed_games(games.to_vec());
                    if let Err(error) = app.emit("coldshelf://installed-scan-partial", ()) {
                        crate::diagnostics::append_log("WARN", "scan_library", &format!("Failed to publish installed game scan: {error}"));
                    }
                });
                (scanned.clone(), Some(scanned))
            }
        };
        reporter.emit_stage("reconciling_shelf", 2, 3, "");
        let mut catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let volumes = coldshelf_core::list_classified_storage_volumes();
        let _ = coldshelf_core::reconcile_shelf_with_mounted_volumes(&catalog, &volumes);
        reporter.emit_stage("grouping_library", 3, 3, "");
        let mut unified = catalog
            .build_unified_library_with_game_pass(&installed, settings.include_xbox_game_pass)
            .map_err(|e| e.to_string())?;
        let emu_discovered = coldshelf_core::scan_emulator_profiles(&settings.emulator_profiles);
        catalog
            .attach_emulator_game_info(&mut unified, &emu_discovered)
            .map_err(|e| e.to_string())?;
        let exclusions: std::collections::HashSet<String> = catalog
            .list_dedup_exclusions()
            .map_err(|e| e.to_string())?
            .into_iter()
            .collect();
        let mut groups = group_library_entries(&unified, &exclusions, &dedup_cfg);
        reconcile_personal_groups(&mut catalog, &mut groups)?;
        Ok::<_, String>((groups, fresh_installed_opt(scanned_fresh)))
    })
    .await
    .map_err(|e| e.to_string())??;

    if let Some(entries) = fresh_installed {
        state.store_installed_games(entries);
    }
    Ok(grouped)
}

fn fresh_installed_opt(scanned: Option<Vec<GameEntry>>) -> Option<Vec<GameEntry>> {
    scanned
}

#[tauri::command]
pub async fn unmerge_duplicate_copy_cmd(
    state: State<'_, AppState>,
    game_key: String,
) -> Result<Vec<String>, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog
            .add_dedup_exclusion(&game_key)
            .map_err(|e| e.to_string())?;
        catalog.list_dedup_exclusions().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn reset_dedup_exclusions_cmd(state: State<'_, AppState>) -> Result<usize, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog.clear_dedup_exclusions().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_dedup_exclusions_cmd(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog.list_dedup_exclusions().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn add_manual_game(
    state: State<'_, AppState>,
    spec: ManualGameSpec,
) -> Result<GameEntry, String> {
    let spec_clone = spec.clone();
    let entry = tauri::async_runtime::spawn_blocking(move || ManualAdapter::from_spec(&spec_clone))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

    let mut updated = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    updated.manual_games.push(spec);
    state.persist_settings(updated)?;
    state.invalidate_scan_cache();
    Ok(entry)
}

#[tauri::command]
pub async fn get_catalog_stats_cmd(state: State<'_, AppState>) -> Result<CatalogStats, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog.compute_catalog_stats().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_game_metadata_cmd(
    state: State<'_, AppState>,
    game_key: String,
) -> Result<Option<GameRichMetadata>, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog
            .get_game_metadata(&game_key)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn resolve_single_game_metadata_cmd(
    state: State<'_, AppState>,
    title: String,
    store: StoreKind,
    store_app_id: String,
    install_path: Option<std::path::PathBuf>,
) -> Result<GameRichMetadata, String> {
    let catalog_path = state.catalog_path.clone();
    let cache_dir = state.cache_dir.clone();
    let policy = state
        .settings
        .lock()
        .map(|s| s.effective_metadata_field_sources())
        .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let key = coldshelf_core::metadata_game_key(store, &store_app_id);
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let existing = catalog.get_game_metadata(&key).map_err(|e| e.to_string())?;
        let resolved = resolve_game_metadata_with_policy(
            &MetadataResolveInput {
                title,
                store,
                store_app_id,
                install_path,
            },
            &cache_dir,
            existing.as_ref(),
            &policy,
        )
        .map_err(|e| e.to_string())?;

        catalog.upsert_game_metadata(&resolved).map_err(|e| e.to_string())?;
        Ok(resolved)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn search_metadata_candidates_cmd(
    query: String,
    store: Option<StoreKind>,
) -> Result<Vec<MetadataSearchCandidate>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        search_metadata_candidates(&query, store).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn apply_metadata_match_cmd(
    state: State<'_, AppState>,
    game_key: String,
    candidate: MetadataSearchCandidate,
) -> Result<GameRichMetadata, String> {
    let catalog_path = state.catalog_path.clone();
    let cache_dir = state.cache_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let applied = apply_metadata_candidate(&game_key, &candidate, &cache_dir)
            .map_err(|e| e.to_string())?;
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog
            .upsert_game_metadata(&applied)
            .map_err(|e| e.to_string())?;
        Ok(applied)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn count_files_recursive(dir: &std::path::Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut count = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            count += count_files_recursive(&path);
        } else {
            count += 1;
        }
    }
    count
}

#[tauri::command]
pub async fn clear_metadata_cache_cmd(
    state: State<'_, AppState>,
    include_locked: Option<bool>,
) -> Result<ClearMetadataCacheResult, String> {
    // Cancel any active background enrichment worker before wiping DB/artwork files.
    state
        .metadata_enrichment_generation
        .fetch_add(1, Ordering::SeqCst);
    state
        .metadata_enrichment_running
        .store(false, Ordering::SeqCst);

    let catalog_path = state.catalog_path.clone();
    let artwork_cache_dir = state.cache_dir.join("artwork_cache");
    let clear_locked = include_locked.unwrap_or(true);

    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let deleted_rows = catalog
            .clear_metadata_cache(clear_locked)
            .map_err(|e| e.to_string())?;

        let cleared_files = if artwork_cache_dir.exists() {
            let count = count_files_recursive(&artwork_cache_dir);
            std::fs::remove_dir_all(&artwork_cache_dir).map_err(|e| e.to_string())?;
            count
        } else {
            0
        };
        std::fs::create_dir_all(&artwork_cache_dir).map_err(|e| e.to_string())?;

        Ok(ClearMetadataCacheResult {
            deleted_rows,
            cleared_files,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

fn metadata_needs_enrichment(meta: Option<&GameRichMetadata>) -> bool {
    metadata_needs_enrichment_at(meta, Utc::now())
}

fn metadata_needs_enrichment_at(
    meta: Option<&GameRichMetadata>,
    now: chrono::DateTime<Utc>,
) -> bool {
    let Some(m) = meta else {
        return true;
    };

    // Always re-resolve rows from older schema versions or previous hard errors.
    if m.schema_version < CURRENT_METADATA_SCHEMA_VERSION || m.source == "error" {
        return true;
    }

    // Always repair cached artwork paths that were previously downloaded but deleted from disk.
    let broken_cached_file = m.cover_path.as_ref().is_some_and(|p| !p.is_file())
        || m.hero_path.as_ref().is_some_and(|p| !p.is_file())
        || m.logo_path.as_ref().is_some_and(|p| !p.is_file());
    if broken_cached_file {
        return true;
    }

    // Only check the 8 core metadata/artwork pillars plus unresolved status.
    // `gallery_assets` is intentionally excluded because `resolve_via_unified_pipeline`
    // only queries online providers when `!is_metadata_complete(&meta)`.
    let missing_core_data = m.cover_path.is_none()
        || m.cover_aspect != Some(CoverAspect::Portrait)
        || m.hero_path.is_none()
        || m.logo_path.is_none()
        || m.description.is_none()
        || m.developer.is_none()
        || m.publisher.is_none()
        || m.release_year.is_none()
        || m.genres.is_empty()
        || m.source == "no_confident_match";

    if !missing_core_data {
        return false;
    }

    now.signed_duration_since(m.updated_at).num_seconds()
        >= INCOMPLETE_METADATA_RETRY_COOLDOWN_SECS
}

type EnrichmentTarget = (MetadataResolveInput, Option<GameRichMetadata>);

struct PreparedEnrichmentTargets {
    targets: Vec<EnrichmentTarget>,
    freshly_scanned: Option<Vec<GameEntry>>,
}

fn prepare_enrichment_targets(
    cfg: &coldshelf_core::ScanConfig,
    catalog_path: &std::path::Path,
    force: bool,
    cached_installed: Option<Vec<GameEntry>>,
) -> Result<PreparedEnrichmentTargets, String> {
    let (installed, freshly_scanned) = match cached_installed {
        Some(entries) => (entries, None),
        None => {
            let scanned = scan_all_games(cfg);
            (scanned.clone(), Some(scanned))
        }
    };
    let catalog = ColdShelfCatalog::open(catalog_path).map_err(|e| e.to_string())?;
    let unified = catalog
        .build_unified_library_with_game_pass(&installed, cfg.include_xbox_game_pass)
        .map_err(|e| e.to_string())?;

    let mut targets = Vec::new();
    for entry in unified {
        let is_locked = entry.metadata.as_ref().is_some_and(|m| m.user_locked);
        let needs_repair = metadata_needs_enrichment(entry.metadata.as_ref());

        if is_locked {
            // Preserve user's Fix Match identity while repairing missing artwork/info or when forced.
            if force || needs_repair {
                targets.push((
                    entry.status.installed,
                    MetadataResolveInput {
                        title: entry.title,
                        store: entry.store,
                        store_app_id: entry.store_app_id,
                        install_path: entry.install_path,
                    },
                    entry.metadata,
                ));
            }
            continue;
        }

        if force || needs_repair {
            targets.push((
                entry.status.installed,
                MetadataResolveInput {
                    title: entry.title,
                    store: entry.store,
                    store_app_id: entry.store_app_id,
                    install_path: entry.install_path,
                },
                entry.metadata,
            ));
        }
    }
    // Enrich installed games before cloud-only titles so active home/library games get full logos & art first.
    targets.sort_by_key(|(installed, input, _)| (!*installed, input.title.to_lowercase()));
    Ok(PreparedEnrichmentTargets {
        targets: targets
            .into_iter()
            .map(|(_, input, meta)| (input, meta))
            .collect(),
        freshly_scanned,
    })
}

struct EnrichmentWorkerConfig {
    catalog_path: std::path::PathBuf,
    cache_dir: std::path::PathBuf,
    policy: MetadataFieldSources,
    force: bool,
    initial_delay_ms: u64,
}

fn spawn_enrichment_workers(
    app: AppHandle,
    guard: AtomicFlagResetGuard,
    targets: Vec<(MetadataResolveInput, Option<GameRichMetadata>)>,
    config: EnrichmentWorkerConfig,
) {
    let total = targets.len();
    let catalog_path = config.catalog_path;
    let cache_dir = config.cache_dir;
    let policy = config.policy;
    let force = config.force;
    let initial_delay_ms = config.initial_delay_ms;

    thread::spawn(move || {
        // Stagger non-forced startup enrichment so UI rendering and disk scans settle first.
        let mut remaining_ms = initial_delay_ms;
        while remaining_ms > 0 {
            if guard.generation.load(Ordering::SeqCst) != guard.my_generation {
                return;
            }
            let step = remaining_ms.min(100);
            thread::sleep(Duration::from_millis(step));
            remaining_ms -= step;
        }

        let queue = Mutex::new(VecDeque::from(targets));
        let completed = AtomicUsize::new(0);
        let max_workers = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2)
            .clamp(1, 2);
        let worker_count = total.clamp(1, max_workers);

        thread::scope(|scope| {
            for _ in 0..worker_count {
                scope.spawn(|| {
                    let catalog = ColdShelfCatalog::open(&catalog_path).ok();
                    loop {
                        if guard.generation.load(Ordering::SeqCst) != guard.my_generation {
                            break;
                        }
                        let next_item = {
                            let Ok(mut q) = queue.lock() else {
                                break;
                            };
                            q.pop_front()
                        };
                        let Some((input, existing)) = next_item else {
                            break;
                        };
                        if guard.generation.load(Ordering::SeqCst) != guard.my_generation {
                            break;
                        }

                        let meta = match resolve_game_metadata_with_policy(
                            &input,
                            &cache_dir,
                            existing.as_ref(),
                            &policy,
                        ) {
                                Ok(m) => {
                                    if let Some(cat) = catalog.as_ref() {
                                        let replace = force && !m.user_locked;
                                        let _ = cat.upsert_game_metadata_with_replace(&m, replace);
                                    }
                                    m
                                }
                                Err(_) => existing.unwrap_or_else(|| GameRichMetadata {
                                    game_key: metadata_game_key(input.store, &input.store_app_id),
                                    title: input.title.clone(),
                                    description: None,
                                    developer: None,
                                    publisher: None,
                                    franchise: None,
                                    canonical_id: None,
                                    release_year: None,
                                    genres: Vec::new(),
                                    cover_path: None,
                                    cover_aspect: None,
                                    cover_width: None,
                                    cover_height: None,
                                    hero_path: None,
                                    logo_path: None,
                                    icon_path: None,
                                    gallery_assets: Vec::new(),
                                    source: "error".to_owned(),
                                    match_confidence: None,
                                    user_locked: false,
                                    schema_version: CURRENT_METADATA_SCHEMA_VERSION,
                                    updated_at: Utc::now(),
                                }),
                            };

                        if guard.generation.load(Ordering::SeqCst) != guard.my_generation {
                            break;
                        }
                        let done = completed.fetch_add(1, Ordering::SeqCst) + 1;
                        let _ = app.emit(
                            "coldshelf://metadata-updated",
                            MetadataUpdatedPayload {
                                game_key: meta.game_key.clone(),
                                metadata: meta,
                                completed: done,
                                total,
                            },
                        );
                        thread::sleep(Duration::from_millis(200));
                    }
                });
            }
        });
    });
}

fn acquire_enrichment_slot(state: &AppState, force: bool) -> Option<u64> {
    if force {
        let next_gen = state
            .metadata_enrichment_generation
            .fetch_add(1, Ordering::SeqCst)
            + 1;
        state
            .metadata_enrichment_running
            .store(true, Ordering::SeqCst);
        Some(next_gen)
    } else if state
        .metadata_enrichment_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        Some(state.metadata_enrichment_generation.load(Ordering::SeqCst))
    } else {
        None
    }
}

/// Spawns non-blocking background metadata enrichment for games missing cached artwork or info.
pub fn trigger_background_metadata_enrichment(
    app: &AppHandle,
    state: &AppState,
    force: bool,
) -> Result<usize, String> {
    let Some(my_gen) = acquire_enrichment_slot(state, force) else {
        return Ok(0);
    };

    let guard = AtomicFlagResetGuard {
        running: Arc::clone(&state.metadata_enrichment_running),
        generation: Arc::clone(&state.metadata_enrichment_generation),
        my_generation: my_gen,
    };
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    let cfg = scan_config_from_settings(&settings);
    let catalog_path = state.catalog_path.clone();
    let cache_dir = state.cache_dir.clone();

    let cached_installed = if force {
        None
    } else {
        state.cached_installed_games(ENRICHMENT_SCAN_CACHE_TTL)
    };
    let PreparedEnrichmentTargets {
        targets,
        freshly_scanned,
    } = prepare_enrichment_targets(&cfg, &catalog_path, force, cached_installed)?;
    if let Some(entries) = freshly_scanned {
        state.store_installed_games(entries);
    }
    let total = targets.len();
    if total == 0 {
        drop(guard);
        return Ok(0);
    }

    let policy = settings.effective_metadata_field_sources();
    let initial_delay_ms = if force { 0 } else { ENRICHMENT_STAGGER_DELAY_MS };
    spawn_enrichment_workers(
        app.clone(),
        guard,
        targets,
        EnrichmentWorkerConfig {
            catalog_path,
            cache_dir,
            policy,
            force,
            initial_delay_ms,
        },
    );
    Ok(total)
}

#[tauri::command]
pub async fn start_metadata_enrichment_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<usize, String> {
    let force = force_refresh.unwrap_or(false);
    let Some(my_gen) = acquire_enrichment_slot(&state, force) else {
        return Ok(0);
    };

    let guard = AtomicFlagResetGuard {
        running: Arc::clone(&state.metadata_enrichment_running),
        generation: Arc::clone(&state.metadata_enrichment_generation),
        my_generation: my_gen,
    };
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())?;
    let cfg = scan_config_from_settings(&settings);
    let catalog_path = state.catalog_path.clone();
    let cache_dir = state.cache_dir.clone();
    let cached_installed = if force {
        None
    } else {
        state.cached_installed_games(ENRICHMENT_SCAN_CACHE_TTL)
    };

    let catalog_path_scan = catalog_path.clone();
    let PreparedEnrichmentTargets {
        targets,
        freshly_scanned,
    } = tauri::async_runtime::spawn_blocking(move || {
        prepare_enrichment_targets(&cfg, &catalog_path_scan, force, cached_installed)
    })
    .await
    .map_err(|e| e.to_string())??;

    if let Some(entries) = freshly_scanned {
        state.store_installed_games(entries);
    }

    let total = targets.len();
    if total == 0 {
        drop(guard);
        return Ok(0);
    }

    let policy = settings.effective_metadata_field_sources();
    let initial_delay_ms = if force { 0 } else { ENRICHMENT_STAGGER_DELAY_MS };
    spawn_enrichment_workers(
        app,
        guard,
        targets,
        EnrichmentWorkerConfig {
            catalog_path,
            cache_dir,
            policy,
            force,
            initial_delay_ms,
        },
    );
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TempDirGuard(PathBuf);

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn make_temp_artwork_dir() -> TempDirGuard {
        let dir = std::env::temp_dir().join(format!("coldshelf_lib_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("cover.jpg"), b"cover").unwrap();
        std::fs::write(dir.join("hero.jpg"), b"hero").unwrap();
        std::fs::write(dir.join("logo.png"), b"logo").unwrap();
        TempDirGuard(dir)
    }

    fn complete_meta(dir: &std::path::Path, now: chrono::DateTime<Utc>) -> GameRichMetadata {
        GameRichMetadata {
            game_key: "steam:400".to_owned(),
            title: "Portal".to_owned(),
            description: Some("A puzzle game.".to_owned()),
            developer: Some("Valve".to_owned()),
            publisher: Some("Valve".to_owned()),
            franchise: Some("Portal".to_owned()),
            canonical_id: Some("steam:400".to_owned()),
            release_year: Some("2007".to_owned()),
            genres: vec!["Puzzle".to_owned()],
            cover_path: Some(dir.join("cover.jpg")),
            cover_aspect: Some(CoverAspect::Portrait),
            cover_width: Some(600),
            cover_height: Some(900),
            hero_path: Some(dir.join("hero.jpg")),
            logo_path: Some(dir.join("logo.png")),
            icon_path: None,
            gallery_assets: Vec::new(),
            source: "steam_exact_id".to_owned(),
            match_confidence: Some(1.0),
            user_locked: false,
            schema_version: CURRENT_METADATA_SCHEMA_VERSION,
            updated_at: now,
        }
    }

    #[test]
    fn none_metadata_always_needs_enrichment() {
        assert!(metadata_needs_enrichment_at(None, Utc::now()));
    }

    #[test]
    fn forced_enrichment_keeps_existing_fields_for_source_policy_and_personal_data() {
        let dir = make_temp_artwork_dir();
        let catalog_path = dir.0.join("catalog.sqlite");
        let mut catalog = ColdShelfCatalog::open(&catalog_path).unwrap();
        let meta = complete_meta(&dir.0, Utc::now());
        catalog.upsert_game_metadata(&meta).unwrap();
        let keys = vec!["steam:400".to_owned()];
        let copies = catalog.reconcile_personal_game_group(&keys).unwrap();
        let personal = PersonalGameData {
            edition: Some("Deluxe".into()),
            rating: Some(5),
            ..Default::default()
        };
        catalog.save_personal_game_group(&copies, &personal).unwrap();
        let installed = GameEntry {
            title: "Portal".into(),
            store: StoreKind::Steam,
            store_app_id: "400".into(),
            build_version: "1".into(),
            install_path: dir.0.clone(),
            install_dir_name: "Portal".into(),
            executable_rel_path: None,
            size_bytes: 0,
            platform: coldshelf_core::Platform::Windows,
        };
        let prepared = prepare_enrichment_targets(
            &coldshelf_core::ScanConfig::default(), &catalog_path, true, Some(vec![installed]),
        ).unwrap();
        assert_eq!(prepared.targets.len(), 1);
        assert_eq!(prepared.targets[0].1.as_ref().unwrap().description, meta.description);
        assert_eq!(catalog.reconcile_personal_game_group(&keys).unwrap()[0].data.as_ref(), Some(&personal));
    }

    #[test]
    fn complete_on_disk_metadata_with_empty_gallery_does_not_retrigger() {
        let dir = make_temp_artwork_dir();
        let now = Utc::now();
        let meta = complete_meta(&dir.0, now - chrono::TimeDelta::days(30));
        assert!(!metadata_needs_enrichment_at(Some(&meta), now));
    }

    #[test]
    fn recently_attempted_incomplete_or_unresolved_metadata_respects_cooldown() {
        let dir = make_temp_artwork_dir();
        let now = Utc::now();

        let mut missing_logo = complete_meta(&dir.0, now - chrono::TimeDelta::hours(1));
        missing_logo.logo_path = None;
        assert!(!metadata_needs_enrichment_at(Some(&missing_logo), now));

        let mut unresolved = complete_meta(&dir.0, now - chrono::TimeDelta::days(1));
        unresolved.source = "no_confident_match".to_owned();
        assert!(!metadata_needs_enrichment_at(Some(&unresolved), now));

        missing_logo.updated_at = now - chrono::TimeDelta::days(8);
        assert!(metadata_needs_enrichment_at(Some(&missing_logo), now));
    }

    #[test]
    fn broken_cached_files_stale_schema_and_errors_always_repair() {
        let dir = make_temp_artwork_dir();
        let now = Utc::now();
        let recent = now - chrono::TimeDelta::minutes(1);

        let mut broken_file = complete_meta(&dir.0, recent);
        broken_file.cover_path = Some(dir.0.join("deleted_cover.jpg"));
        assert!(metadata_needs_enrichment_at(Some(&broken_file), now));

        let mut stale_schema = complete_meta(&dir.0, recent);
        stale_schema.schema_version = CURRENT_METADATA_SCHEMA_VERSION - 1;
        assert!(metadata_needs_enrichment_at(Some(&stale_schema), now));

        let mut errored = complete_meta(&dir.0, recent);
        errored.source = "error".to_owned();
        assert!(metadata_needs_enrichment_at(Some(&errored), now));
    }
}
