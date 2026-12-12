use crate::state::AppState;
use coldshelf_core::themes::{self, ThemeImportPreview, ThemeTokens, MAX_THEME_FILE_BYTES};
use std::io::Read;
use std::path::{Path, PathBuf};
use tauri::State;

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

pub fn preview_theme_path(
    path: &Path,
    existing: &[coldshelf_core::CustomTheme],
) -> Result<ThemeImportPreview, String> {
    let bytes = read_theme_file_bounded(path)?;
    themes::parse_theme_file(&bytes, existing)
}

/// Opens a file picker and returns a validated preview. Nothing is saved; the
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
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "theme" } else { slug };
    format!("{slug}.coldshelf-theme.json")
}

/// Validates tokens, then writes an integrity-checked theme file.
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
        std::fs::write(&path, themes::export_theme_file("Deep Sea", None, &tokens()).unwrap()).unwrap();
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
        assert_eq!(suggested_file_name("Deep Sea"), "deep-sea.coldshelf-theme.json");
        assert_eq!(suggested_file_name("../.."), "theme.coldshelf-theme.json");
    }
}
