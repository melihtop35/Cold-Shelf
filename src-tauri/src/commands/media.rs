use crate::state::AppState;
use coldshelf_core::{
    encode_base64, fetch_game_artwork, generate_case_pdf, has_steamgriddb_api_key,
    metadata_game_key, resolve_game_metadata, save_steamgriddb_api_key, ArtworkBundle,
    ColdShelfCatalog, MetadataResolveInput, PrintCaseRequest, PrintCaseResult, StoreKind,
};
use std::path::PathBuf;
use tauri::State;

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
                    notes: vec!["Resolved from local unified metadata cache.".to_owned()],
                });
            }
        }
    }

    if let Ok(meta) = resolve_game_metadata(
        &MetadataResolveInput {
            title: title.clone(),
            store,
            store_app_id: app_id.clone(),
            install_path: None,
        },
        &state.cache_dir,
        None,
    ) {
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
            notes: vec!["Resolved via unified keyless metadata pipeline.".to_owned()],
        });
    }

    fetch_game_artwork(&title, store, &app_id, &state.cache_dir).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn generate_case_pdf_cmd(request: PrintCaseRequest) -> Result<PrintCaseResult, String> {
    generate_case_pdf(&request).map_err(|e| e.to_string())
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
