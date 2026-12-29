use crate::state::{AppSettings, AppState};
use coldshelf_core::themes::{
    self, ThemeImportPreview, ThemePackageImportPreview, ThemePackageRuntimePayload,
    ThemeTokens, TrustedThemeKey, MAX_THEME_FILE_BYTES, MAX_THEME_PACKAGE_COMPRESSED_BYTES,
    SDK_BRIDGE_JS,
};
use std::io::Read;
use std::path::{Path, PathBuf};
use tauri::{Manager, State};

/// Reads at most `MAX_THEME_FILE_BYTES + 1` bytes so oversized files are
/// rejected without loading them fully into memory.
pub fn read_theme_file_bounded(path: &Path) -> Result<Vec<u8>, String> {
    let metadata = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !metadata.is_file() {
        return Err("Theme path is not a regular file.".to_owned());
    }
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_THEME_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// Reads at most `MAX_THEME_PACKAGE_COMPRESSED_BYTES + 1` bytes for `.cstheme` v2 packages.
pub fn read_theme_package_bounded(path: &Path) -> Result<Vec<u8>, String> {
    let metadata = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !metadata.is_file() {
        return Err("Theme package path is not a regular file.".to_owned());
    }
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_THEME_PACKAGE_COMPRESSED_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

pub fn preview_theme_path(
    path: &Path,
    existing: &[coldshelf_core::CustomTheme],
) -> Result<ThemeImportPreview, String> {
    let bytes = read_theme_file_bounded(path)?;
    themes::parse_theme_file(&bytes, existing)
}

pub fn preview_theme_package_path(
    path: &Path,
    existing: &[coldshelf_core::CustomTheme],
    trusted_keys: &[TrustedThemeKey],
) -> Result<ThemePackageImportPreview, String> {
    let bytes = read_theme_package_bounded(path)?;
    let parsed = themes::inspect_theme_package_bytes(
        &bytes,
        &path.to_string_lossy(),
        existing,
        trusted_keys,
    )?;
    Ok(parsed.preview)
}

/// Opens a file picker and returns a validated v1 preview. Nothing is saved; the
/// frontend persists the theme only after explicit user confirmation.
#[tauri::command]
pub async fn pick_theme_import_cmd(
    state: State<'_, AppState>,
) -> Result<Option<ThemeImportPreview>, String> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .add_filter("ColdShelf theme", &["json"])
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    let existing = state
        .settings
        .lock()
        .map_err(|e| e.to_string())?
        .appearance
        .custom_themes
        .clone();
    let path = file.path().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || preview_theme_path(&path, &existing))
        .await
        .map_err(|e| e.to_string())?
        .map(Some)
}

fn suggested_file_name(name: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "theme" } else { slug };
    format!("{slug}.coldshelf-theme.json")
}

/// Validates tokens, then writes an integrity-checked v1 theme file.
#[tauri::command]
pub async fn export_theme_cmd(
    name: String,
    author: Option<String>,
    tokens: ThemeTokens,
) -> Result<Option<PathBuf>, String> {
    let json = themes::export_theme_file(&name, author.as_deref(), &tokens)?;
    let Some(file) = rfd::AsyncFileDialog::new()
        .add_filter("ColdShelf theme", &["json"])
        .set_file_name(suggested_file_name(&name))
        .save_file()
        .await
    else {
        return Ok(None);
    };
    let path = file.path().to_path_buf();
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(Some(path))
}

/// Opens a file picker for `.cstheme` v2 packages and returns a validated preview without installing.
#[tauri::command]
pub async fn pick_theme_package_import_cmd(
    state: State<'_, AppState>,
) -> Result<Option<ThemePackageImportPreview>, String> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .add_filter("ColdShelf Theme Package", &["cstheme"])
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    let (existing, trusted_keys) = {
        let guard = state.settings.lock().map_err(|e| e.to_string())?;
        (
            guard.appearance.custom_themes.clone(),
            guard.appearance.trusted_theme_keys.clone(),
        )
    };
    let path = file.path().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || {
        preview_theme_package_path(&path, &existing, &trusted_keys)
    })
    .await
    .map_err(|e| e.to_string())?
    .map(Some)
}

/// Re-validates a `.cstheme` package, extracts it atomically into `<themes_dir>/<id>/`, and updates settings.
#[tauri::command]
pub async fn install_theme_package_cmd(
    state: State<'_, AppState>,
    source_path: PathBuf,
    enable_code_themes: bool,
    trust_signer_key: bool,
    signer_label: Option<String>,
    target: String,
) -> Result<AppSettings, String> {
    let themes_dir = state.themes_dir();
    let current = state.settings.lock().map_err(|e| e.to_string())?.clone();
    let parsed = tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_theme_package_bounded(&source_path)?;
        let parsed = themes::inspect_theme_package_bytes(
            &bytes,
            &source_path.to_string_lossy(),
            &current.appearance.custom_themes,
            &current.appearance.trusted_theme_keys,
        )?;
        themes::extract_verified_theme_package(&parsed, &themes_dir)?;
        Ok::<_, String>((parsed, current))
    })
    .await
    .map_err(|e| e.to_string())??;

    let (parsed, mut updated) = parsed;
    if trust_signer_key {
        if let (Some(key_id), Some(pub_key)) = (
            parsed.preview.signer_key_id.clone(),
            parsed.preview.signer_public_key.clone(),
        ) {
            let label = signer_label
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or(parsed.preview.theme.author.as_deref())
                .unwrap_or("Publisher")
                .chars()
                .take(48)
                .collect::<String>();
            let candidate = TrustedThemeKey {
                key_id: key_id.clone(),
                label,
                public_key: pub_key,
            };
            themes::validate_trusted_theme_key(&candidate)?;
            if !updated
                .appearance
                .trusted_theme_keys
                .iter()
                .any(|k| k.key_id.eq_ignore_ascii_case(&key_id))
            {
                updated.appearance.trusted_theme_keys.push(candidate);
            }
        }
    }

    let mut installed_theme = parsed.preview.theme;
    if let Some(pkg) = installed_theme.package.as_mut() {
        if let Some(key_id) = &pkg.signer_key_id {
            if updated
                .appearance
                .trusted_theme_keys
                .iter()
                .any(|k| k.key_id.eq_ignore_ascii_case(key_id))
            {
                pkg.trust_state = themes::ThemeTrustState::SignedTrusted;
            }
        }
    }
    let theme_id = installed_theme.id.clone();
    updated
        .appearance
        .custom_themes
        .retain(|existing| existing.id != theme_id);
    updated.appearance.custom_themes.push(installed_theme);

    if enable_code_themes {
        updated.appearance.code_themes_enabled = true;
        updated.appearance.theme_safe_mode = false;
    }

    if target == "console" && !updated.appearance.console_follows_desktop {
        updated.appearance.console.theme_id = theme_id;
    } else {
        updated.appearance.desktop.theme_id = theme_id;
    }

    state.persist_frontend_settings(updated)
}

/// Removes a custom theme package from settings and deletes its installed directory.
#[tauri::command]
pub async fn uninstall_theme_package_cmd(
    state: State<'_, AppState>,
    theme_id: String,
) -> Result<AppSettings, String> {
    if !theme_id.starts_with(themes::CUSTOM_THEME_ID_PREFIX)
        || theme_id.contains('/')
        || theme_id.contains('\\')
        || theme_id.contains("..")
    {
        return Err("Invalid custom theme identifier.".to_owned());
    }
    let mut updated = state.settings.lock().map_err(|e| e.to_string())?.clone();
    updated
        .appearance
        .custom_themes
        .retain(|existing| existing.id != theme_id);
    if updated.appearance.desktop.theme_id == theme_id {
        updated.appearance.desktop.theme_id = themes::DEFAULT_THEME_ID.to_owned();
    }
    if updated.appearance.console.theme_id == theme_id {
        updated.appearance.console.theme_id = themes::DEFAULT_THEME_ID.to_owned();
    }
    let saved = state.persist_frontend_settings(updated)?;

    let pkg_dir = state.themes_dir().join(&theme_id);
    tauri::async_runtime::spawn_blocking(move || {
        if pkg_dir.exists() {
            std::fs::remove_dir_all(&pkg_dir).map_err(|e| e.to_string())?;
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| e.to_string())??;

    Ok(saved)
}

/// Loads and re-verifies an installed `.cstheme` v2 runtime payload when code themes are enabled.
#[tauri::command]
pub async fn load_theme_package_runtime_cmd(
    state: State<'_, AppState>,
    theme_id: String,
) -> Result<Option<ThemePackageRuntimePayload>, String> {
    let (enabled, safe_mode, is_package) = {
        let guard = state.settings.lock().map_err(|e| e.to_string())?;
        let app = &guard.appearance;
        let is_pkg = app
            .custom_themes
            .iter()
            .any(|t| t.id == theme_id && t.package.is_some());
        (app.code_themes_enabled, app.theme_safe_mode, is_pkg)
    };
    if !enabled || safe_mode || !is_package {
        return Ok(None);
    }
    let themes_dir = state.themes_dir();
    tauri::async_runtime::spawn_blocking(move || {
        themes::load_verified_installed_theme_runtime(&theme_id, &themes_dir).map(Some)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Scaffolds a starter `.cstheme` v2 SDK project into a user-selected directory.
#[tauri::command]
pub async fn export_theme_sdk_starter_cmd(
    name: Option<String>,
    author: Option<String>,
    with_component: Option<bool>,
) -> Result<Option<PathBuf>, String> {
    let Some(folder) = rfd::AsyncFileDialog::new().pick_folder().await else {
        return Ok(None);
    };
    let dest = folder.path().to_path_buf();
    let theme_name = name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("My ColdShelf Theme")
        .to_owned();
    let include_component = with_component.unwrap_or(true);
    tauri::async_runtime::spawn_blocking(move || {
        themes::scaffold_theme_package_dir(&dest, &theme_name, author.as_deref(), include_component)?;
        Ok::<PathBuf, String>(dest)
    })
    .await
    .map_err(|e| e.to_string())?
    .map(Some)
}

/// Removes a pinned Ed25519 publisher key from settings.
#[tauri::command]
pub async fn remove_trusted_theme_key_cmd(
    state: State<'_, AppState>,
    key_id: String,
) -> Result<AppSettings, String> {
    let mut updated = state.settings.lock().map_err(|e| e.to_string())?.clone();
    updated
        .appearance
        .trusted_theme_keys
        .retain(|k| !k.key_id.eq_ignore_ascii_case(&key_id));
    for theme in &mut updated.appearance.custom_themes {
        if let Some(pkg) = theme.package.as_mut() {
            if pkg
                .signer_key_id
                .as_deref()
                .is_some_and(|id| id.eq_ignore_ascii_case(&key_id))
            {
                pkg.trust_state = themes::ThemeTrustState::SignedUntrustedKey;
            }
        }
    }
    state.persist_frontend_settings(updated)
}

/// Pure, unit-testable handler backing the `coldshelf-sdk://` custom URI scheme.
pub fn resolve_sdk_protocol_response(
    themes_dir: &Path,
    enabled: bool,
    safe_mode: bool,
    uri_path: &str,
) -> (u16, &'static str, Vec<u8>) {
    let segments: Vec<&str> = uri_path
        .trim_start_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    if segments.len() == 2 && segments[1] == "sdk-bridge.js" {
        return (
            200,
            "application/javascript; charset=utf-8",
            SDK_BRIDGE_JS.as_bytes().to_vec(),
        );
    }
    if !enabled || safe_mode {
        return (
            403,
            "text/plain; charset=utf-8",
            b"Code-based themes are disabled or Safe Mode is active.".to_vec(),
        );
    }
    if segments.len() == 3 && segments[1] == "component" {
        let theme_id = segments[0];
        let component_id = segments[2];
        return match themes::load_verified_sandbox_component_html(
            theme_id,
            component_id,
            themes_dir,
        ) {
            Ok(html) => (200, "text/html; charset=utf-8", html.into_bytes()),
            Err(err) => (403, "text/plain; charset=utf-8", err.into_bytes()),
        };
    }
    (404, "text/plain; charset=utf-8", b"Not found".to_vec())
}

pub fn handle_sdk_protocol_request(
    app: &tauri::AppHandle,
    uri_path: &str,
) -> (u16, &'static str, Vec<u8>) {
    let state = app.state::<AppState>();
    let (enabled, safe_mode) = state
        .settings
        .lock()
        .map(|s| (s.appearance.code_themes_enabled, s.appearance.theme_safe_mode))
        .unwrap_or((false, true));
    let themes_dir = state.themes_dir();
    resolve_sdk_protocol_response(&themes_dir, enabled, safe_mode, uri_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens() -> ThemeTokens {
        ThemeTokens {
            accent: "#38bdf8".to_owned(),
            surface_base: "#070b12".to_owned(),
            surface_panel: "#0e1520".to_owned(),
            surface_plate: "#152030".to_owned(),
            text_primary: "#f1f5f9".to_owned(),
            text_muted: "#a3b1c6".to_owned(),
            focus_ring: "#38bdf8".to_owned(),
            console_focus: "#7dd3fc".to_owned(),
        }
    }

    #[test]
    fn previews_exported_file_from_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("midnight.coldshelf-theme.json");
        std::fs::write(
            &path,
            themes::export_theme_file("Deep Sea", None, &tokens()).unwrap(),
        )
        .unwrap();
        let preview = preview_theme_path(&path, &[]).unwrap();
        assert_eq!(preview.theme.id, "custom-deep-sea");
    }

    #[test]
    fn rejects_oversized_files_and_directories() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.json");
        std::fs::write(&path, vec![b' '; MAX_THEME_FILE_BYTES * 4]).unwrap();
        let err = preview_theme_path(&path, &[]).unwrap_err();
        assert!(err.contains("limit"), "{err}");
        assert!(preview_theme_path(dir.path(), &[]).is_err());
    }

    #[test]
    fn suggested_file_names_are_safe() {
        assert_eq!(
            suggested_file_name("Deep Sea"),
            "deep-sea.coldshelf-theme.json"
        );
        assert_eq!(suggested_file_name("../.."), "theme.coldshelf-theme.json");
    }

    #[test]
    fn sdk_protocol_enforces_enabled_safe_mode_and_serves_bridge() {
        let dir = tempfile::tempdir().unwrap();
        let (status, mime, body) =
            resolve_sdk_protocol_response(dir.path(), false, true, "/custom-x/sdk-bridge.js");
        assert_eq!(status, 200);
        assert!(mime.contains("javascript"));
        assert!(String::from_utf8(body).unwrap().contains("ColdShelfSDK"));

        let (status, _, _) = resolve_sdk_protocol_response(
            dir.path(),
            false,
            false,
            "/custom-x/component/widget",
        );
        assert_eq!(status, 403);

        let (status, _, _) = resolve_sdk_protocol_response(
            dir.path(),
            true,
            true,
            "/custom-x/component/widget",
        );
        assert_eq!(status, 403);

        let (status, _, _) =
            resolve_sdk_protocol_response(dir.path(), true, false, "/unknown/path");
        assert_eq!(status, 404);
    }

    #[test]
    fn sdk_protocol_serves_verified_sandbox_component_and_rejects_tamper() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("pkg-src");
        themes::scaffold_theme_package_dir(&src, "SDK Widget Theme", Some("Author"), false).unwrap();
        std::fs::create_dir_all(src.join("components")).unwrap();
        let html = "<div id=\"app\">Hello SDK</div>";
        std::fs::write(src.join("components/strip.html"), html).unwrap();

        let manifest_path = src.join("theme.json");
        let mut manifest: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&manifest_path).unwrap()).unwrap();
        manifest["permissions"]["sandboxComponents"] = serde_json::json!(true);
        manifest["components"] = serde_json::json!([{
            "id": "strip",
            "name": "Telemetry Strip",
            "slot": "library_header",
            "mode": "sandbox_iframe",
            "entry": "components/strip.html",
            "heightPx": 48,
            "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
            "dataScopes": ["theme_tokens"]
        }]);
        std::fs::write(&manifest_path, serde_json::to_string_pretty(&manifest).unwrap()).unwrap();

        let pkg_path = tmp.path().join("sdk-widget.cstheme");
        themes::pack_theme_directory(&src, &pkg_path, None).unwrap();
        let bytes = read_theme_package_bounded(&pkg_path).unwrap();
        let parsed = themes::inspect_theme_package_bytes(&bytes, "sdk-widget.cstheme", &[], &[]).unwrap();
        let themes_dir = tmp.path().join("themes");
        let installed = themes::extract_verified_theme_package(&parsed, &themes_dir).unwrap();
        let tid = &parsed.preview.theme.id;

        let (status, mime, body) = resolve_sdk_protocol_response(
            &themes_dir,
            true,
            false,
            &format!("/{tid}/component/strip"),
        );
        assert_eq!(status, 200);
        assert!(mime.contains("text/html"));
        let doc = String::from_utf8(body).unwrap();
        assert!(doc.contains("Hello SDK"));
        assert!(doc.contains("ColdShelfSDK"));
        assert!(!doc.contains("/sdk-bridge.js"));

        std::fs::write(installed.join("components/strip.html"), "<div>Tampered</div>").unwrap();
        let (status, _, _) = resolve_sdk_protocol_response(
            &themes_dir,
            true,
            false,
            &format!("/{tid}/component/strip"),
        );
        assert_eq!(status, 403);
    }
}
