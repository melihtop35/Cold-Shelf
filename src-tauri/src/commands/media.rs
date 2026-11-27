use crate::state::AppState;
use chrono::Utc;
use coldshelf_core::{
    cache_remote_media_asset, decode_base64, default_print_output_dir, encode_base64,
    extract_palette_from_image, fetch_game_artwork, format_box_art_filename, generate_box_art_pdf,
    generate_case_pdf, generate_qr_matrix, harvest_game_media_gallery, has_steamgriddb_api_key,
    inspect_image_dimensions_path, metadata_game_key, resolve_game_metadata,
    save_steamgriddb_api_key, save_uploaded_media_asset, ArtworkBundle, BoxArtDesign,
    BoxArtExportRequest, BoxArtExportResult, BoxArtPalette, ColdShelfCatalog, CoverAspect,
    GameRichMetadata, MediaAssetOption, MetadataResolveInput, PrintCaseRequest, PrintCaseResult,
    QrMatrixDto, SavedPrintDesign, StoreKind,
};
use serde::Serialize;
use std::path::PathBuf;
use tauri::State;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CachedMediaAssetDto {
    pub local_path: PathBuf,
    pub data_url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ArtworkSlot {
    Cover,
    Hero,
    Logo,
    Icon,
}

#[tauri::command]
pub async fn save_steamgriddb_key(api_key: String) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        save_steamgriddb_api_key(&api_key).map_err(|e| e.to_string())?;
        has_steamgriddb_api_key().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn has_steamgriddb_key_cmd() -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(|| has_steamgriddb_api_key().map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn fetch_game_artwork_cmd(
    state: State<'_, AppState>,
    title: String,
    store: StoreKind,
    app_id: String,
) -> Result<ArtworkBundle, String> {
    let catalog_path = state.catalog_path.clone();
    let cache_dir = state.cache_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let key = metadata_game_key(store, &app_id);
        if let Ok(catalog) = ColdShelfCatalog::open(&catalog_path) {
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
            &cache_dir,
            None,
        ) {
            if let Ok(catalog) = ColdShelfCatalog::open(&catalog_path) {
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

        fetch_game_artwork(&title, store, &app_id, &cache_dir).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn generate_case_pdf_cmd(request: PrintCaseRequest) -> Result<PrintCaseResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        generate_case_pdf(&request).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn default_print_output_dir_cmd(state: State<'_, AppState>) -> Result<PathBuf, String> {
    let configured = state
        .settings
        .lock()
        .ok()
        .and_then(|s| s.print_output_dir.clone())
        .filter(|p| !p.as_os_str().is_empty());
    Ok(configured.unwrap_or_else(default_print_output_dir))
}

#[tauri::command]
pub async fn next_catalog_number_cmd(state: State<'_, AppState>) -> Result<String, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog.next_catalog_number().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn extract_box_art_palette_cmd(image_path: PathBuf) -> Result<BoxArtPalette, String> {
    tauri::async_runtime::spawn_blocking(move || {
        extract_palette_from_image(&image_path).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn generate_qr_matrix_cmd(payload: String) -> Result<QrMatrixDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        generate_qr_matrix(&payload).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn persist_saved_design_record(
    catalog_path: &std::path::Path,
    mut design: BoxArtDesign,
    pdf_path: Option<PathBuf>,
) -> Result<SavedPrintDesign, String> {
    let catalog = ColdShelfCatalog::open(catalog_path).map_err(|e| e.to_string())?;
    let design_id = design
        .design_id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    design.design_id = Some(design_id.clone());

    let existing = catalog
        .get_print_design(&design_id)
        .map_err(|e| e.to_string())?;
    let now = Utc::now();
    let created_at = existing.map(|e| e.created_at).unwrap_or(now);
    let design_json = serde_json::to_string(&design).map_err(|e| e.to_string())?;

    let saved = SavedPrintDesign {
        design_id,
        game_key: design.game_key.clone(),
        game_title: design.title.clone(),
        template_kind: design.template,
        design_json,
        pdf_path,
        preview_thumb_path: design.cover_image_path.clone(),
        created_at,
        updated_at: now,
    };
    catalog
        .upsert_print_design(&saved)
        .map_err(|e| e.to_string())?;
    Ok(saved)
}

#[tauri::command]
pub async fn save_print_design_cmd(
    state: State<'_, AppState>,
    design: BoxArtDesign,
    pdf_path: Option<PathBuf>,
) -> Result<SavedPrintDesign, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        persist_saved_design_record(&catalog_path, design, pdf_path)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_saved_print_designs_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<SavedPrintDesign>, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog.list_print_designs().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn delete_print_design_cmd(
    state: State<'_, AppState>,
    design_id: String,
) -> Result<bool, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        catalog
            .delete_print_design(&design_id)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn export_box_art_pdf_cmd(
    state: State<'_, AppState>,
    mut request: BoxArtExportRequest,
) -> Result<BoxArtExportResult, String> {
    let design_id = request
        .design
        .design_id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    request.design.design_id = Some(design_id);

    let configured_dir = state
        .settings
        .lock()
        .ok()
        .and_then(|s| s.print_output_dir.clone())
        .filter(|p| !p.as_os_str().is_empty());
    let catalog_path = state.catalog_path.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let output_dir = request
            .output_dir
            .clone()
            .filter(|p| !p.as_os_str().is_empty())
            .or(configured_dir)
            .unwrap_or_else(default_print_output_dir);

        let out_path = match request
            .output_pdf_path
            .clone()
            .filter(|p| !p.as_os_str().is_empty())
        {
            Some(p) => p,
            None => output_dir.join(format_box_art_filename(
                &request.design.catalog_number,
                &request.design.title,
                request.design.template,
            )),
        };

        let res = generate_box_art_pdf(&request.design, &out_path).map_err(|e| e.to_string())?;
        let _ = persist_saved_design_record(
            &catalog_path,
            request.design,
            Some(res.output_pdf_path.clone()),
        );
        Ok(res)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn open_path_in_os_cmd(path: PathBuf) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if !path.exists() {
            return Err(format!("Path does not exist: {}", path.display()));
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            std::process::Command::new("cmd")
                .args(["/C", "start", "", &path.to_string_lossy()])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("Failed to open path: {e}"))?;
            Ok(())
        }
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .arg(&path)
                .spawn()
                .map_err(|e| format!("Failed to open path: {e}"))?;
            Ok(())
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            std::process::Command::new("xdg-open")
                .arg(&path)
                .spawn()
                .map_err(|e| format!("Failed to open path: {e}"))?;
            Ok(())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn reveal_path_in_folder_cmd(path: PathBuf) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if !path.exists() {
            return Err(format!("Path does not exist: {}", path.display()));
        }
        #[cfg(target_os = "windows")]
        {
            let select_arg = format!("/select,{}", path.display());
            std::process::Command::new("explorer.exe")
                .arg(select_arg)
                .spawn()
                .map_err(|e| format!("Failed to reveal file in Explorer: {e}"))?;
            Ok(())
        }
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .args(["-R", &path.to_string_lossy()])
                .spawn()
                .map_err(|e| format!("Failed to reveal file in Finder: {e}"))?;
            Ok(())
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let target = path.parent().unwrap_or(&path);
            std::process::Command::new("xdg-open")
                .arg(target)
                .spawn()
                .map_err(|e| format!("Failed to open containing folder: {e}"))?;
            Ok(())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn read_local_image_data_url_cmd(path: PathBuf) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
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
    })
    .await
    .map_err(|e| e.to_string())?
}

fn encode_local_image_data_url(path: &std::path::Path) -> Result<String, String> {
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
        _ => "image/png",
    };
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    Ok(format!("data:{mime};base64,{}", encode_base64(&bytes)))
}

#[tauri::command]
pub async fn fetch_game_media_gallery_cmd(
    state: State<'_, AppState>,
    title: String,
    store: StoreKind,
    store_app_id: String,
    install_path: Option<PathBuf>,
) -> Result<Vec<MediaAssetOption>, String> {
    let catalog_path = state.catalog_path.clone();
    let cache_dir = state.cache_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let key = metadata_game_key(store, &store_app_id);
        let catalog = ColdShelfCatalog::open(&catalog_path).ok();
        let existing = catalog
            .as_ref()
            .and_then(|c| c.get_game_metadata(&key).ok().flatten());
        let input = MetadataResolveInput {
            title: title.clone(),
            store,
            store_app_id,
            install_path,
        };
        let gallery =
            harvest_game_media_gallery(&input, &cache_dir, existing.as_ref()).map_err(|e| e.to_string())?;

        if let Some(cat) = catalog.as_ref() {
            let mut updated = existing.unwrap_or_else(|| GameRichMetadata {
                game_key: key,
                title,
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
                source: "gallery_harvest".to_owned(),
                match_confidence: None,
                user_locked: false,
                schema_version: coldshelf_core::CURRENT_METADATA_SCHEMA_VERSION,
                updated_at: Utc::now(),
            });
            updated.gallery_assets = gallery.clone();
            updated.updated_at = Utc::now();
            let _ = cat.upsert_game_metadata(&updated);
        }

        Ok(gallery)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn cache_remote_media_asset_cmd(
    state: State<'_, AppState>,
    game_key: String,
    url: String,
    slot_hint: String,
) -> Result<CachedMediaAssetDto, String> {
    let cache_dir = state.cache_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let local_path = cache_remote_media_asset(&game_key, &url, &slot_hint, &cache_dir)
            .map_err(|e| e.to_string())?;
        let data_url = encode_local_image_data_url(&local_path)?;
        Ok(CachedMediaAssetDto {
            local_path,
            data_url,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn save_uploaded_media_asset_cmd(
    state: State<'_, AppState>,
    game_key: String,
    file_name: String,
    base64_data: String,
) -> Result<CachedMediaAssetDto, String> {
    let cache_dir = state.cache_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = decode_base64(&base64_data).map_err(|e| e.to_string())?;
        let local_path = save_uploaded_media_asset(&game_key, &file_name, &bytes, &cache_dir)
            .map_err(|e| e.to_string())?;
        let data_url = encode_local_image_data_url(&local_path)?;
        Ok(CachedMediaAssetDto {
            local_path,
            data_url,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn set_game_artwork_slot_cmd(
    state: State<'_, AppState>,
    game_key: String,
    slot: ArtworkSlot,
    local_path: PathBuf,
) -> Result<GameRichMetadata, String> {
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if !local_path.is_file() {
            return Err(format!("Artwork file not found: {}", local_path.display()));
        }
        let catalog = ColdShelfCatalog::open(&catalog_path).map_err(|e| e.to_string())?;
        let mut meta = catalog
            .get_game_metadata(&game_key)
            .map_err(|e| e.to_string())?
            .unwrap_or_else(|| GameRichMetadata {
                game_key: game_key.clone(),
                title: game_key.clone(),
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
                source: "user_custom_artwork".to_owned(),
                match_confidence: Some(1.0),
                user_locked: true,
                schema_version: coldshelf_core::CURRENT_METADATA_SCHEMA_VERSION,
                updated_at: Utc::now(),
            });

        match slot {
            ArtworkSlot::Cover => {
                meta.cover_path = Some(local_path.clone());
                if let Some((w, h)) = inspect_image_dimensions_path(&local_path) {
                    meta.cover_width = Some(w);
                    meta.cover_height = Some(h);
                    let ratio = (w as f64) / (h as f64);
                    meta.cover_aspect = Some(if h > w && ratio <= 0.88 {
                        CoverAspect::Portrait
                    } else if ratio <= 1.15 {
                        if h > w {
                            CoverAspect::Portrait
                        } else {
                            CoverAspect::Square
                        }
                    } else {
                        CoverAspect::Landscape
                    });
                }
            }
            ArtworkSlot::Hero => meta.hero_path = Some(local_path),
            ArtworkSlot::Logo => meta.logo_path = Some(local_path),
            ArtworkSlot::Icon => meta.icon_path = Some(local_path),
        }
        meta.user_locked = true;
        meta.updated_at = Utc::now();
        catalog
            .upsert_game_metadata(&meta)
            .map_err(|e| e.to_string())?;
        Ok(meta)
    })
    .await
    .map_err(|e| e.to_string())?
}
