use super::scan_config_from_settings;
use crate::state::AppState;
use coldshelf_core::{
    resolve_game_metadata, scan_all_games, CatalogStats, ColdShelfCatalog, GameEntry,
    GameRichMetadata, ManualAdapter, ManualGameSpec, MetadataResolveInput, UnifiedGameEntry,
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
pub fn get_catalog_stats_cmd(state: State<'_, AppState>) -> Result<CatalogStats, String> {
    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    catalog.compute_catalog_stats().map_err(|e| e.to_string())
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
pub fn resolve_single_game_metadata_cmd(
    state: State<'_, AppState>,
    title: String,
    store: coldshelf_core::StoreKind,
    store_app_id: String,
    install_path: Option<std::path::PathBuf>,
) -> Result<GameRichMetadata, String> {
    let key = coldshelf_core::metadata_game_key(store, &store_app_id);
    let existing = ColdShelfCatalog::open(&state.catalog_path)
        .ok()
        .and_then(|c| c.get_game_metadata(&key).ok().flatten());
    let resolved = resolve_game_metadata(
        &MetadataResolveInput {
            title,
            store,
            store_app_id,
            install_path,
        },
        &state.cache_dir,
        existing.as_ref(),
    )
    .map_err(|e| e.to_string())?;

    if let Ok(cat) = ColdShelfCatalog::open(&state.catalog_path) {
        let _ = cat.upsert_game_metadata(&resolved);
    }
    Ok(resolved)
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
    let installed = scan_all_games(&scan_config_from_settings(&settings));
    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    let unified = catalog
        .build_unified_library(&installed)
        .map_err(|e| e.to_string())?;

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
    let app_handle = app.clone();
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
pub fn start_metadata_enrichment_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<usize, String> {
    trigger_background_metadata_enrichment(&app, &state, force_refresh.unwrap_or(false))
}
