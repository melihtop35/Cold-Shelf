use crate::state::AppState;
use chrono::Utc;
use coldshelf_core::{
    build_artwork_http_client, build_box_art_scene, cache_remote_media_asset,
    cache_remote_media_asset_with_client, decode_base64, default_physical_specs_catalog,
    default_print_output_dir, encode_base64, encode_design_share_code_with_meta, export_case_stl,
    export_design_csbox, extract_palette_from_image, fetch_game_artwork, format_box_art_filename,
    format_stl_filename, generate_box_art_pdf, generate_case_pdf, generate_qr_matrix,
    harvest_game_media_gallery_for_kind, has_steamgriddb_api_key, import_design_csbox,
    import_design_share_code_with_metadata, inspect_image_dimensions_path, metadata_game_key,
    models_3d_output_dir, resolve_game_metadata, resolve_slot_sources_from_metadata,
    save_steamgriddb_api_key, save_uploaded_media_asset, snapshots_output_dir, ArtworkBundle,
    BoxArtDesign, BoxArtExportRequest, BoxArtExportResult, BoxArtPalette, BoxArtScene,
    ColdShelfCatalog, CoverAspect, CsboxExportResult, GameRichMetadata, ImportedDesignResult,
    MediaAssetKind, MediaAssetOption, MetadataResolveInput, PhysicalSpecsCatalog, PrintCaseRequest,
    PrintCaseResult, QrMatrixDto, SavedPrintDesign, SceneBuildOptions, ShareCodeExportResult,
    StlExportRequest, StlExportResult, StoreKind, StudioSnapshotResult,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use tauri::State;
use uuid::Uuid;

#[tauri::command]
pub async fn build_printable_case_cmd(design: BoxArtDesign) -> Result<coldshelf_core::PrintableCase, String> {
    tauri::async_runtime::spawn_blocking(move || coldshelf_core::build_printable_case(&design).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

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
        crate::commands::launcher::open_target_safely(path.as_os_str())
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
pub async fn read_local_image_data_url_cmd(state: State<'_, AppState>, path: PathBuf) -> Result<Option<String>, String> {
    let personal_root = state.base_dir().join("personal_artwork");
    tauri::async_runtime::spawn_blocking(move || {
        let path = if path.to_str().is_some_and(crate::personal_artwork::is_reference) {
            crate::personal_artwork::resolve(&personal_root, path.to_str().ok_or("Invalid artwork reference")?)?
        } else {
            path
        };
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

#[tauri::command]
pub async fn upload_personal_artwork_cmd(state: State<'_, AppState>, base64_data: String) -> Result<String, String> {
    if base64_data.len() > 14 * 1024 * 1024 {
        return Err("Personal artwork exceeds the 10 MiB limit".into());
    }
    let root = state.base_dir().join("personal_artwork");
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = decode_base64(&base64_data).map_err(|e| e.to_string())?;
        crate::personal_artwork::store(&root, &bytes)
    }).await.map_err(|e| e.to_string())?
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
    preferred_kind: Option<MediaAssetKind>,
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
            harvest_game_media_gallery_for_kind(&input, &cache_dir, existing.as_ref(), preferred_kind).map_err(|e| e.to_string())?;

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

fn console_screenshot_index_path(cache_dir: &std::path::Path, game_key: &str) -> PathBuf {
    let name = blake3::hash(game_key.as_bytes()).to_hex().to_string();
    cache_dir.join("artwork_cache").join("console_screenshots").join(format!("{name}.json"))
}

fn read_console_screenshot_index(path: &std::path::Path) -> Result<Vec<MediaAssetOption>, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(format!("Failed to read screenshot index: {err}")),
    };
    let items: Vec<MediaAssetOption> = serde_json::from_slice(&bytes)
        .map_err(|err| format!("Invalid screenshot index: {err}"))?;
    Ok(items.into_iter().filter(|asset| {
        asset.kind == MediaAssetKind::Screenshot
            && !asset.label.starts_with("Steam Trailer Still ")
            && asset.local_path.as_ref().is_some_and(|path| path.is_file())
    }).take(8).collect())
}

fn write_console_screenshot_index(path: &std::path::Path, items: &[MediaAssetOption]) -> Result<(), String> {
    let parent = path.parent().ok_or("Screenshot index has no parent directory")?;
    std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    let bytes = serde_json::to_vec(items).map_err(|err| err.to_string())?;
    let temp_path = path.with_extension(format!("{}.tmp", Uuid::new_v4()));
    std::fs::write(&temp_path, bytes).map_err(|err| format!("Failed to save screenshot index: {err}"))?;
    if let Err(err) = std::fs::rename(&temp_path, path) {
        if let Err(cleanup_err) = std::fs::remove_file(&temp_path) {
            eprintln!("Failed to remove temporary screenshot index: {cleanup_err}");
        }
        return Err(format!("Failed to replace screenshot index: {err}"));
    }
    Ok(())
}

const MAX_CONSECUTIVE_SCREENSHOT_FAILURES: usize = 3;

fn collect_uncached_console_screenshots<F, L>(
    gallery: Vec<MediaAssetOption>,
    mut cache_fn: F,
    mut on_error: L,
) -> (Vec<MediaAssetOption>, Option<String>)
where
    F: FnMut(&str) -> Result<PathBuf, String>,
    L: FnMut(&str, &str),
{
    let mut screenshots = Vec::new();
    let mut last_error = None;
    let mut consecutive_failures = 0usize;
    for mut asset in gallery.into_iter().filter(|a| {
        a.kind == MediaAssetKind::Screenshot && !a.label.starts_with("Steam Trailer Still ")
    }) {
        if screenshots.len() >= 8 {
            break;
        }
        if !asset.local_path.as_ref().is_some_and(|path| path.is_file()) {
            let Some(url) = asset.url.as_deref() else {
                continue;
            };
            match cache_fn(url) {
                Ok(path) => {
                    consecutive_failures = 0;
                    asset.local_path = Some(path);
                }
                Err(err) => {
                    on_error(url, &err);
                    last_error = Some(err);
                    consecutive_failures += 1;
                    if consecutive_failures >= MAX_CONSECUTIVE_SCREENSHOT_FAILURES {
                        break;
                    }
                    continue;
                }
            }
        } else {
            consecutive_failures = 0;
        }
        screenshots.push(asset);
    }
    (screenshots, last_error)
}

fn load_console_screenshots(
    catalog_path: &std::path::Path,
    cache_dir: &std::path::Path,
    input: MetadataResolveInput,
) -> Result<Vec<MediaAssetOption>, String> {
    let key = metadata_game_key(input.store, &input.store_app_id);
    let index_path = console_screenshot_index_path(cache_dir, &key);
    let indexed = read_console_screenshot_index(&index_path)?;
    if !indexed.is_empty() {
        return Ok(indexed);
    }
    let catalog = ColdShelfCatalog::open(catalog_path).map_err(|e| e.to_string())?;
    let existing = catalog.get_game_metadata(&key).map_err(|e| e.to_string())?;
    let cached: Vec<_> = existing.as_ref().into_iter()
        .flat_map(|meta| &meta.gallery_assets)
        .filter(|asset| asset.kind == MediaAssetKind::Screenshot
                && !asset.label.starts_with("Steam Trailer Still ")
                && asset.local_path.as_ref().is_some_and(|path| path.is_file()))
        .take(8).cloned().collect();
    if !cached.is_empty() {
        write_console_screenshot_index(&index_path, &cached)?;
        return Ok(cached);
    }

    let gallery = harvest_game_media_gallery_for_kind(
        &input, cache_dir, existing.as_ref(), Some(MediaAssetKind::Screenshot),
    ).map_err(|e| e.to_string())?;
    let mut shared_client: Option<reqwest::blocking::Client> = None;
    let (screenshots, last_error) = collect_uncached_console_screenshots(
        gallery,
        |url| {
            let client = match shared_client.as_ref() {
                Some(client) => client,
                None => {
                    let built = build_artwork_http_client().map_err(|e| e.to_string())?;
                    shared_client.insert(built)
                }
            };
            cache_remote_media_asset_with_client(
                client,
                &key,
                url,
                "console_screenshot",
                cache_dir,
            )
            .map_err(|e| e.to_string())
        },
        |url, err| {
            let safe_url = coldshelf_core::accounts::sanitize_account_error(url);
            let safe_err = coldshelf_core::accounts::sanitize_account_error(err);
            crate::diagnostics::append_log(
                "WARN",
                "console_screenshots",
                &format!("game={key} url={safe_url} error={safe_err}"),
            );
        },
    );
    if screenshots.is_empty() {
        if let Some(err) = last_error { return Err(err); }
        return Ok(screenshots);
    }
    write_console_screenshot_index(&index_path, &screenshots)?;
    Ok(screenshots)
}

#[tauri::command]
pub async fn fetch_console_screenshots_cmd(
    state: State<'_, AppState>,
    title: String,
    store: StoreKind,
    store_app_id: String,
    install_path: Option<PathBuf>,
) -> Result<Vec<MediaAssetOption>, String> {
    let catalog_path = state.catalog_path.clone();
    let cache_dir = state.cache_dir.clone();
    let input = MetadataResolveInput { title, store, store_app_id, install_path };
    tauri::async_runtime::spawn_blocking(move || {
        load_console_screenshots(&catalog_path, &cache_dir, input)
    }).await.map_err(|e| e.to_string())?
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

fn sanitize_snapshot_stem(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_us = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            out.push(ch);
            prev_us = false;
        } else if !prev_us && !out.is_empty() {
            out.push('_');
            prev_us = true;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "ColdShelf_3D_Snapshot".to_owned()
    } else {
        trimmed.chars().take(64).collect()
    }
}

#[tauri::command]
pub async fn save_studio_snapshot_png_cmd(
    state: State<'_, AppState>,
    file_name: String,
    png_base64: String,
    output_dir: Option<PathBuf>,
) -> Result<StudioSnapshotResult, String> {
    let configured_dir = state
        .settings
        .lock()
        .ok()
        .and_then(|s| s.print_output_dir.clone())
        .filter(|p| !p.as_os_str().is_empty());

    tauri::async_runtime::spawn_blocking(move || {
        let b64_clean = png_base64
            .split_once("base64,")
            .map(|(_, rest)| rest)
            .unwrap_or(&png_base64)
            .trim();
        let bytes = decode_base64(b64_clean).map_err(|e| e.to_string())?;
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("Invalid PNG snapshot payload".to_owned());
        }

        let base_dir = output_dir
            .filter(|p| !p.as_os_str().is_empty())
            .or(configured_dir)
            .unwrap_or_else(default_print_output_dir);
        let snap_dir = snapshots_output_dir(&base_dir);
        std::fs::create_dir_all(&snap_dir).map_err(|e| e.to_string())?;

        let raw_stem = std::path::Path::new(&file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&file_name);
        let stem = sanitize_snapshot_stem(raw_stem);
        let stamp = Utc::now().format("%Y%m%d_%H%M%S");
        let out_path = snap_dir.join(format!("{stem}_{stamp}.png"));
        std::fs::write(&out_path, &bytes).map_err(|e| e.to_string())?;

        Ok(StudioSnapshotResult {
            output_png_path: out_path,
            bytes_written: bytes.len() as u64,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn export_case_stl_cmd(
    state: State<'_, AppState>,
    request: StlExportRequest,
) -> Result<StlExportResult, String> {
    let configured_dir = state
        .settings
        .lock()
        .ok()
        .and_then(|s| s.print_output_dir.clone())
        .filter(|p| !p.as_os_str().is_empty());

    tauri::async_runtime::spawn_blocking(move || {
        let base_dir = request
            .output_dir
            .clone()
            .filter(|p| !p.as_os_str().is_empty())
            .or(configured_dir)
            .unwrap_or_else(default_print_output_dir);
        let models_dir = models_3d_output_dir(&base_dir);

        let out_path = match request
            .output_stl_path
            .clone()
            .filter(|p| !p.as_os_str().is_empty())
        {
            Some(p) => p,
            None => models_dir.join(format_stl_filename(
                &request.design.catalog_number,
                request.design.template,
                request.mode,
                request.design.media_holder,
                &request.design.usb_cradle,
            )),
        };

        export_case_stl(&request.design, request.mode, &out_path).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn build_box_art_scene_cmd(
    design: BoxArtDesign,
    include_print_marks: bool,
    options: Option<SceneBuildOptions>,
) -> Result<BoxArtScene, String> {
    let mut opts = options.unwrap_or_default();
    opts.include_print_marks = include_print_marks;
    Ok(build_box_art_scene(&design, &opts))
}

#[tauri::command]
pub fn get_physical_specs_cmd() -> PhysicalSpecsCatalog {
    default_physical_specs_catalog()
}

#[tauri::command]
pub async fn open_external_url_cmd(url: String) -> Result<(), String> {
    let parsed = tauri::Url::parse(url.trim()).map_err(|e| format!("Invalid external URL: {e}"))?;
    if parsed.scheme() != "https" {
        return Err("Only HTTPS external URLs are permitted.".to_owned());
    }
    let Some(host) = parsed.host_str() else {
        return Err("External URL must include a valid host.".to_owned());
    };
    if host.is_empty() {
        return Err("External URL host cannot be empty.".to_owned());
    }
    let clean_url = parsed.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        crate::commands::launcher::open_target_safely(std::ffi::OsStr::new(&clean_url))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn resolve_share_slot_sources(
    catalog_path: &std::path::Path,
    cache_dir: &std::path::Path,
    design: &BoxArtDesign,
    slot_urls: BTreeMap<String, String>,
) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let catalog = ColdShelfCatalog::open(catalog_path).ok();
    let meta = catalog
        .as_ref()
        .and_then(|c| c.get_game_metadata(&design.game_key).ok().flatten());

    let (mut resolved_urls, mut resolved_meta_slots) =
        resolve_slot_sources_from_metadata(design, meta.as_ref(), &slot_urls);

    let slots: [(&str, Option<&PathBuf>); 9] = [
        ("cover", design.cover_image_path.as_ref()),
        ("logo", design.logo_image_path.as_ref()),
        ("hero", design.hero_image_path.as_ref()),
        ("back_bg", design.back_bg_image_path.as_ref()),
        ("spine", design.spine_image_path.as_ref()),
        ("disc", design.disc_image_path.as_ref()),
        ("screenshot_0", design.screenshot_paths.first()),
        ("screenshot_1", design.screenshot_paths.get(1)),
        ("screenshot_2", design.screenshot_paths.get(2)),
    ];

    let needs_gallery_harvest = slots.iter().any(|(slot, maybe_path)| {
        let Some(path) = maybe_path.filter(|p| !p.as_os_str().is_empty()) else {
            return false;
        };
        let is_upload = path
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.to_ascii_lowercase().starts_with("upload_"));
        !is_upload && !resolved_urls.contains_key(*slot)
    });

    if needs_gallery_harvest {
        let (store, app_id) = design
            .game_key
            .split_once(':')
            .map(|(s, id)| (StoreKind::from_str_lossy(s), id.to_owned()))
            .unwrap_or((design.store, design.game_key.clone()));
        let input = MetadataResolveInput {
            title: design.title.clone(),
            store,
            store_app_id: app_id,
            install_path: None,
        };
        if let Ok(harvested) =
            harvest_game_media_gallery_for_kind(&input, cache_dir, meta.as_ref(), None)
        {
            if !harvested.is_empty() {
                let mut augmented = meta.clone().unwrap_or_else(|| GameRichMetadata {
                    game_key: design.game_key.clone(),
                    title: design.title.clone(),
                    description: design.description.clone(),
                    developer: design.developer.clone(),
                    publisher: design.publisher.clone(),
                    franchise: None,
                    canonical_id: None,
                    release_year: design.release_year.clone(),
                    genres: design.genres.clone(),
                    cover_path: design.cover_image_path.clone(),
                    cover_aspect: None,
                    cover_width: None,
                    cover_height: None,
                    hero_path: design.hero_image_path.clone(),
                    logo_path: design.logo_image_path.clone(),
                    icon_path: None,
                    gallery_assets: Vec::new(),
                    source: "share_harvest".to_owned(),
                    match_confidence: None,
                    user_locked: false,
                    schema_version: coldshelf_core::CURRENT_METADATA_SCHEMA_VERSION,
                    updated_at: Utc::now(),
                });
                augmented.gallery_assets = harvested;
                (resolved_urls, resolved_meta_slots) =
                    resolve_slot_sources_from_metadata(design, Some(&augmented), &resolved_urls);
            }
        }
    }

    (resolved_urls, resolved_meta_slots)
}

#[tauri::command]
pub async fn export_design_share_code_cmd(
    state: State<'_, AppState>,
    design: BoxArtDesign,
    slot_urls: Option<BTreeMap<String, String>>,
) -> Result<ShareCodeExportResult, String> {
    let catalog_path = state.catalog_path.clone();
    let cache_dir = state.cache_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (resolved_urls, resolved_meta_slots) = resolve_share_slot_sources(
            &catalog_path,
            &cache_dir,
            &design,
            slot_urls.unwrap_or_default(),
        );
        encode_design_share_code_with_meta(&design, &resolved_urls, &resolved_meta_slots)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn import_design_share_code_cmd(
    state: State<'_, AppState>,
    code: String,
    target_game_key: Option<String>,
) -> Result<ImportedDesignResult, String> {
    let catalog_path = state.catalog_path.clone();
    let cache_dir = state.cache_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let target_clone = target_game_key.clone();
        import_design_share_code_with_metadata(
            &code,
            &cache_dir,
            target_game_key.as_deref(),
            |orig_gk, orig_title, orig_store| {
                let catalog = ColdShelfCatalog::open(&catalog_path).ok();
                let existing = catalog.as_ref().and_then(|c| {
                    c.get_game_metadata(orig_gk).ok().flatten().or_else(|| {
                        target_clone
                            .as_deref()
                            .and_then(|tk| c.get_game_metadata(tk).ok().flatten())
                    })
                });
                if let Some(ref m) = existing {
                    let has_any_art = [
                        m.cover_path.as_ref(),
                        m.hero_path.as_ref(),
                        m.logo_path.as_ref(),
                        m.icon_path.as_ref(),
                    ]
                    .into_iter()
                    .flatten()
                    .any(|p| p.is_file());
                    if has_any_art {
                        return Some(m.clone());
                    }
                }
                let app_id = orig_gk
                    .split_once(':')
                    .map(|(_, id)| id)
                    .unwrap_or(orig_gk)
                    .to_owned();
                let input = MetadataResolveInput {
                    title: orig_title.to_owned(),
                    store: orig_store,
                    store_app_id: app_id,
                    install_path: None,
                };
                let resolved = resolve_game_metadata(&input, &cache_dir, existing.as_ref()).ok()?;
                if let Some(ref cat) = catalog {
                    let _ = cat.upsert_game_metadata(&resolved);
                }
                Some(resolved)
            },
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn export_design_csbox_cmd(
    state: State<'_, AppState>,
    design: BoxArtDesign,
    slot_urls: Option<BTreeMap<String, String>>,
    output_path: Option<PathBuf>,
) -> Result<Option<CsboxExportResult>, String> {
    let resolved_path = match output_path.filter(|p| !p.as_os_str().is_empty()) {
        Some(p) => p,
        None => {
            let stem = sanitize_snapshot_stem(&design.title);
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_file_name(format!("{stem}.csbox"))
                .add_filter("ColdShelf Box Package", &["csbox"])
                .save_file()
                .await
            else {
                return Ok(None);
            };
            file.path().to_path_buf()
        }
    };

    let catalog_path = state.catalog_path.clone();
    let cache_dir = state.cache_dir.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let (resolved_urls, _) = resolve_share_slot_sources(
            &catalog_path,
            &cache_dir,
            &design,
            slot_urls.unwrap_or_default(),
        );
        export_design_csbox(&design, &resolved_urls, &resolved_path).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    Ok(Some(result))
}

#[tauri::command]
pub async fn import_design_csbox_cmd(
    state: State<'_, AppState>,
    package_path: Option<PathBuf>,
    target_game_key: Option<String>,
) -> Result<Option<ImportedDesignResult>, String> {
    let resolved_path = match package_path.filter(|p| !p.as_os_str().is_empty()) {
        Some(p) => p,
        None => {
            let Some(file) = rfd::AsyncFileDialog::new()
                .add_filter("ColdShelf Box Package", &["csbox"])
                .pick_file()
                .await
            else {
                return Ok(None);
            };
            file.path().to_path_buf()
        }
    };

    let cache_dir = state.cache_dir.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        import_design_csbox(&resolved_path, &cache_dir, target_game_key.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    Ok(Some(result))
}

#[cfg(test)]
mod screenshot_index_tests {
    use super::*;

    #[test]
    fn screenshot_index_survives_metadata_changes_and_ignores_missing_files() {
        let root = std::env::temp_dir().join(format!("coldshelf-screenshots-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let image = root.join("screenshot.jpg");
        std::fs::write(&image, b"local image").unwrap();
        let index = console_screenshot_index_path(&root, "steam:123");
        let asset = MediaAssetOption {
            id: "shot".to_owned(),
            kind: MediaAssetKind::Screenshot,
            provider: "steam".to_owned(),
            label: "Screenshot".to_owned(),
            url: Some("https://example.test/shot.jpg".to_owned()),
            local_path: Some(image.clone()),
            width: None,
            height: None,
        };
        write_console_screenshot_index(&index, std::slice::from_ref(&asset)).unwrap();
        write_console_screenshot_index(&index, std::slice::from_ref(&asset)).unwrap();
        let input = MetadataResolveInput {
            title: "Game".to_owned(),
            store: StoreKind::Steam,
            store_app_id: "123".to_owned(),
            install_path: None,
        };
        assert_eq!(
            load_console_screenshots(&root.join("missing").join("catalog.db"), &root, input).unwrap(),
            vec![asset]
        );
        assert_ne!(index, console_screenshot_index_path(&root, "gog:123"));
        std::fs::remove_file(image).unwrap();
        assert!(read_console_screenshot_index(&index).unwrap().is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn consecutive_screenshot_failure_cap_stops_early_and_resets_on_success() {
        let make_shot = |id: &str| MediaAssetOption {
            id: id.to_owned(),
            kind: MediaAssetKind::Screenshot,
            provider: "steam".to_owned(),
            label: format!("Screenshot {id}"),
            url: Some(format!("https://example.test/{id}.jpg")),
            local_path: None,
            width: None,
            height: None,
        };

        let gallery_all_fail: Vec<_> = (0..8).map(|i| make_shot(&format!("f{i}"))).collect();
        let mut attempted = Vec::new();
        let mut logged = 0usize;
        let (shots, last_err) = collect_uncached_console_screenshots(
            gallery_all_fail,
            |url| {
                attempted.push(url.to_owned());
                Err("HTTP 503".to_owned())
            },
            |_url, _err| logged += 1,
        );
        assert!(shots.is_empty());
        assert_eq!(attempted.len(), MAX_CONSECUTIVE_SCREENSHOT_FAILURES);
        assert_eq!(logged, MAX_CONSECUTIVE_SCREENSHOT_FAILURES);
        assert_eq!(last_err.as_deref(), Some("HTTP 503"));

        let root = std::env::temp_dir().join(format!("coldshelf-shot-cap-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let saved_path = root.join("ok.jpg");
        std::fs::write(&saved_path, b"ok").unwrap();

        // Fail twice, succeed once (resets streak), then fail 3 times -> stops at index 5 (6 attempts total, not all 8).
        let gallery_mixed: Vec<_> = (0..8).map(|i| make_shot(&format!("m{i}"))).collect();
        let mut mixed_attempts = 0usize;
        let (mixed_shots, _) = collect_uncached_console_screenshots(
            gallery_mixed,
            |_url| {
                let idx = mixed_attempts;
                mixed_attempts += 1;
                if idx == 2 {
                    Ok(saved_path.clone())
                } else {
                    Err("timeout".to_owned())
                }
            },
            |_url, _err| {},
        );
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(mixed_shots.len(), 1);
        assert_eq!(mixed_attempts, 6);
    }
}
