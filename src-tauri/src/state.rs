use coldshelf_core::{LinkedAccountInfo, ManualGameSpec, StoreKind};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex};

fn default_true() -> bool {
    true
}

/// Persisted studio preferences managed by `src-tauri` (contains ZERO credentials).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub language: String,
    pub steam_paths: Vec<PathBuf>,
    pub gog_paths: Vec<PathBuf>,
    pub epic_paths: Vec<PathBuf>,
    #[serde(default)]
    pub amazon_paths: Vec<PathBuf>,
    #[serde(default)]
    pub ea_paths: Vec<PathBuf>,
    #[serde(default)]
    pub ubisoft_paths: Vec<PathBuf>,
    pub manual_games: Vec<ManualGameSpec>,
    pub temp_dir: PathBuf,
    pub default_compression_level: i32,
    #[serde(default)]
    pub linked_accounts: Vec<LinkedAccountInfo>,
    #[serde(default = "default_true")]
    pub dynamic_ambient_lighting: bool,
    #[serde(default = "default_true")]
    pub ui_sound_effects: bool,
    #[serde(default)]
    pub print_output_dir: Option<PathBuf>,
    #[serde(default = "default_true")]
    pub hide_duplicates: bool,
    #[serde(default = "default_true")]
    pub fuzzy_duplicate_matching: bool,
    #[serde(default = "coldshelf_core::default_store_priority_order")]
    pub store_priority_order: Vec<StoreKind>,
    #[serde(default)]
    pub include_xbox_game_pass: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: "en".to_owned(),
            steam_paths: Vec::new(),
            gog_paths: Vec::new(),
            epic_paths: Vec::new(),
            amazon_paths: Vec::new(),
            ea_paths: Vec::new(),
            ubisoft_paths: Vec::new(),
            manual_games: Vec::new(),
            temp_dir: std::env::temp_dir().join("coldshelf"),
            default_compression_level: 6,
            linked_accounts: Vec::new(),
            dynamic_ambient_lighting: true,
            ui_sound_effects: true,
            print_output_dir: Some(coldshelf_core::default_print_output_dir()),
            hide_duplicates: true,
            fuzzy_duplicate_matching: true,
            store_priority_order: coldshelf_core::default_store_priority_order(),
            include_xbox_game_pass: false,
        }
    }
}

/// Thread-safe application state shared across Tauri commands and background tasks.
pub struct AppState {
    pub settings: Mutex<AppSettings>,
    pub settings_path: PathBuf,
    pub catalog_path: PathBuf,
    pub cache_dir: PathBuf,
    pub cancel_tokens: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub metadata_enrichment_running: Arc<AtomicBool>,
    pub metadata_enrichment_generation: Arc<AtomicU64>,
}

impl AppState {
    pub fn base_dir(&self) -> PathBuf {
        self.settings_path
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("coldshelf"))
    }

    pub fn load() -> Self {
        let base_dir = dirs::config_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("coldshelf");
        let settings_path = base_dir.join("settings.json");
        let catalog_path = base_dir.join("catalog.sqlite");
        let cache_dir = base_dir.join("cache");

        let settings = fs::read_to_string(&settings_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<AppSettings>(&raw).ok())
            .unwrap_or_default();

        Self {
            settings: Mutex::new(settings),
            settings_path,
            catalog_path,
            cache_dir,
            cancel_tokens: Mutex::new(HashMap::new()),
            metadata_enrichment_running: Arc::new(AtomicBool::new(false)),
            metadata_enrichment_generation: Arc::new(AtomicU64::new(0)),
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

    pub fn upsert_linked_account(&self, info: LinkedAccountInfo) -> Result<Vec<LinkedAccountInfo>, String> {
        let mut settings = self
            .settings
            .lock()
            .map(|s| s.clone())
            .map_err(|e| e.to_string())?;
        settings.linked_accounts.retain(|a| a.store != info.store);
        settings.linked_accounts.push(info);
        let list = settings.linked_accounts.clone();
        self.persist_settings(settings)?;
        Ok(list)
    }

    pub fn remove_linked_account(&self, store: StoreKind) -> Result<Vec<LinkedAccountInfo>, String> {
        let mut settings = self
            .settings
            .lock()
            .map(|s| s.clone())
            .map_err(|e| e.to_string())?;
        settings.linked_accounts.retain(|a| a.store != store);
        let list = settings.linked_accounts.clone();
        self.persist_settings(settings)?;
        Ok(list)
    }
}
