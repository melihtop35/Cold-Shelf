use coldshelf_core::ManualGameSpec;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

/// Persisted studio preferences managed by `src-tauri`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub language: String,
    pub steam_paths: Vec<PathBuf>,
    pub gog_paths: Vec<PathBuf>,
    pub epic_paths: Vec<PathBuf>,
    pub manual_games: Vec<ManualGameSpec>,
    pub temp_dir: PathBuf,
    pub default_compression_level: i32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: "en".to_owned(),
            steam_paths: Vec::new(),
            gog_paths: Vec::new(),
            epic_paths: Vec::new(),
            manual_games: Vec::new(),
            temp_dir: std::env::temp_dir().join("coldshelf"),
            default_compression_level: 6,
        }
    }
}

/// Thread-safe application state shared across Tauri commands and background tasks.
pub struct AppState {
    pub settings: Mutex<AppSettings>,
    pub settings_path: PathBuf,
    pub cancel_tokens: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl AppState {
    pub fn load() -> Self {
        let base_dir = dirs::config_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("coldshelf");
        let settings_path = base_dir.join("settings.json");

        let settings = fs::read_to_string(&settings_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<AppSettings>(&raw).ok())
            .unwrap_or_default();

        Self {
            settings: Mutex::new(settings),
            settings_path,
            cancel_tokens: Mutex::new(HashMap::new()),
        }
    }

    pub fn persist_settings(&self, updated: AppSettings) -> Result<AppSettings, String> {
        if let Some(parent) = self.settings_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(&updated).map_err(|e| e.to_string())?;
        fs::write(&self.settings_path, json).map_err(|e| e.to_string())?;
        if let Ok(mut guard) = self.settings.lock() {
            *guard = updated.clone();
        }
        Ok(updated)
    }
}
