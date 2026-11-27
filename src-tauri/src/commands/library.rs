use super::scan_config_from_settings;
use crate::state::AppState;
use coldshelf_core::{
    apply_metadata_candidate, group_library_entries, resolve_game_metadata, scan_all_games,
    search_metadata_candidates, CatalogStats, ColdShelfCatalog, DedupConfig, GameEntry,
    GameRichMetadata, GroupedGameEntry, ManualAdapter, ManualGameSpec, MetadataResolveInput,
    MetadataSearchCandidate, StoreKind, UnifiedGameEntry,
};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use tauri::{AppHandle, Emitter, State};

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

struct AtomicFlagResetGuard(Arc<AtomicBool>);

impl Drop for AtomicFlagResetGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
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
        catalog
            .build_unified_library(&installed)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_grouped_library_cmd(
    state: State<'_, AppState>,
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

    tauri::async_runtime::spawn_blocking(move || {
        let installed = scan_all_games(&cfg);
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let volumes = coldshelf_core::list_classified_storage_volumes();
        let _ = coldshelf_core::reconcile_shelf_with_mounted_volumes(&catalog, &volumes);
        let unified = catalog
            .build_unified_library(&installed)
            .map_err(|e| e.to_string())?;
        let exclusions: std::collections::HashSet<String> = catalog
            .list_dedup_exclusions()
            .map_err(|e| e.to_string())?
            .into_iter()
            .collect();
        Ok(group_library_entries(&unified, &exclusions, &dedup_cfg))
    })
    .await
    .map_err(|e| e.to_string())?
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
        catalog
            .clear_dedup_exclusions()
            .map_err(|e| e.to_string())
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
    let entry =
        tauri::async_runtime::spawn_blocking(move || ManualAdapter::from_spec(&spec_clone))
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
    tauri::async_runtime::spawn_blocking(move || {
        let key = coldshelf_core::metadata_game_key(store, &store_app_id);
        let existing = ColdShelfCatalog::open(&catalog_path)
            .ok()
            .and_then(|c| c.get_game_metadata(&key).ok().flatten());
        let resolved = resolve_game_metadata(
            &MetadataResolveInput {
                title,
                store,
                store_app_id,
                install_path,
            },
            &cache_dir,
            existing.as_ref(),
        )
        .map_err(|e| e.to_string())?;

        if let Ok(cat) = ColdShelfCatalog::open(&catalog_path) {
            let _ = cat.upsert_game_metadata(&resolved);
        }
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

fn prepare_enrichment_targets(
    cfg: &coldshelf_core::ScanConfig,
    catalog_path: &std::path::Path,
    force: bool,
) -> Result<Vec<(MetadataResolveInput, Option<GameRichMetadata>)>, String> {
    let installed = scan_all_games(cfg);
    let catalog = ColdShelfCatalog::open(catalog_path).map_err(|e| e.to_string())?;
    let unified = catalog
        .build_unified_library(&installed)
        .map_err(|e| e.to_string())?;

    let mut targets = Vec::new();
    for entry in unified {
        if entry.metadata.as_ref().is_some_and(|m| m.user_locked) {
            continue;
        }
        let missing_art = entry
            .metadata
            .as_ref()
            .and_then(|m| m.cover_path.as_ref())
            .is_none_or(|p| !p.is_file())
            || entry
                .metadata
                .as_ref()
                .and_then(|m| m.hero_path.as_ref())
                .is_none_or(|p| !p.is_file());
        let missing_info = entry
            .metadata
            .as_ref()
            .is_none_or(|m| m.description.is_none() || m.developer.is_none());
        let stale_schema = entry
            .metadata
            .as_ref()
            .is_some_and(|m| m.schema_version < coldshelf_core::CURRENT_METADATA_SCHEMA_VERSION);
        if force || stale_schema || entry.metadata.is_none() || missing_art || missing_info {
            targets.push((
                entry.status.installed,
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
    // Enrich installed games before cloud-only titles so active home/library games get full logos & art first.
    targets.sort_by_key(|(installed, input, _)| (!*installed, input.title.to_lowercase()));
    Ok(targets
        .into_iter()
        .map(|(_, input, meta)| (input, meta))
        .collect())
}

/// Spawns non-blocking background metadata enrichment for games missing cached artwork or info.
pub fn trigger_background_metadata_enrichment(
    app: &AppHandle,
    state: &AppState,
    force: bool,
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
    let cfg = scan_config_from_settings(&settings);
    let catalog_path = state.catalog_path.clone();
    let cache_dir = state.cache_dir.clone();
    let app_handle = app.clone();

    let targets = prepare_enrichment_targets(&cfg, &catalog_path, force)?;
    let total = targets.len();
    if total == 0 {
        drop(reset_guard);
        return Ok(0);
    }

    thread::spawn(move || {
        let _guard = reset_guard;
        let catalog = ColdShelfCatalog::open(&catalog_path).ok();
        for (idx, (input, existing)) in targets.into_iter().enumerate() {
            if let Ok(meta) = resolve_game_metadata(&input, &cache_dir, existing.as_ref()) {
                if let Some(cat) = catalog.as_ref() {
                    let _ = cat.upsert_game_metadata(&meta);
                }
                let _ = app_handle.emit(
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
pub async fn start_metadata_enrichment_cmd(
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
    let cfg = scan_config_from_settings(&settings);
    let catalog_path = state.catalog_path.clone();
    let cache_dir = state.cache_dir.clone();
    let force = force_refresh.unwrap_or(false);

    let targets = tauri::async_runtime::spawn_blocking(move || {
        prepare_enrichment_targets(&cfg, &catalog_path, force)
    })
    .await
    .map_err(|e| e.to_string())??;

    let total = targets.len();
    if total == 0 {
        drop(reset_guard);
        return Ok(0);
    }

    let catalog_path_bg = state.catalog_path.clone();
    thread::spawn(move || {
        let _guard = reset_guard;
        let catalog = ColdShelfCatalog::open(&catalog_path_bg).ok();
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
