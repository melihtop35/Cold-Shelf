use crate::watcher::WatcherControl;
use coldshelf_core::{GameEntry, LinkedAccountInfo, ManualGameSpec, StoreKind};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn default_true() -> bool {
    true
}

fn default_ui_sound_volume() -> f32 {
    0.5
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum LibraryViewMode {
    #[default]
    Grid,
    Card,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ConsoleViewMode {
    #[default]
    Slider,
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum UiMode {
    #[default]
    Desktop,
    Console,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum HapticIntensity {
    Subtle,
    #[default]
    Balanced,
    Strong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ControllerGlyphStyle {
    #[default]
    Auto,
    Playstation,
    Xbox,
}

/// Explicit opt-in retention policy for scheduled application backups.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ScheduledBackupRetentionPolicy {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub max_count: Option<u32>,
    #[serde(default)]
    pub max_age_days: Option<u32>,
}

impl ScheduledBackupRetentionPolicy {
    pub fn validate(&self) -> Result<(), String> {
        if self.enabled {
            if self.max_count.is_none() && self.max_age_days.is_none() {
                return Err(
                    "Enable at least one retention limit (maximum count or maximum age) before turning on automatic deletion."
                        .to_owned(),
                );
            }
            if self.max_count == Some(0) {
                return Err("Maximum scheduled backup count must be at least 1.".to_owned());
            }
            if self.max_age_days == Some(0) {
                return Err("Maximum scheduled backup age must be at least 1 day.".to_owned());
            }
        }
        Ok(())
    }
}

fn default_periodic_interval_days() -> u32 {
    30
}

fn default_periodic_max_archives() -> u32 {
    3
}

/// Explicit opt-in policy for bounded background archive verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PeriodicVerificationPolicy {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_periodic_interval_days")]
    pub interval_days: u32,
    #[serde(default = "default_periodic_max_archives")]
    pub max_archives_per_run: u32,
    #[serde(default)]
    pub include_parity_scan: bool,
}

impl Default for PeriodicVerificationPolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_days: default_periodic_interval_days(),
            max_archives_per_run: default_periodic_max_archives(),
            include_parity_scan: false,
        }
    }
}

impl PeriodicVerificationPolicy {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=365).contains(&self.interval_days) {
            return Err("Periodic verification interval must be between 1 and 365 days.".to_owned());
        }
        if !(1..=50).contains(&self.max_archives_per_run) {
            return Err("Maximum archives per periodic run must be between 1 and 50.".to_owned());
        }
        Ok(())
    }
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
    #[serde(default)]
    pub emulator_profiles: Vec<coldshelf_core::EmulatorProfile>,
    pub temp_dir: PathBuf,
    #[serde(default)]
    pub archive_folders: Vec<PathBuf>,
    pub default_compression_level: i32,
    #[serde(default)]
    pub linked_accounts: Vec<LinkedAccountInfo>,
    #[serde(default = "default_true")]
    pub dynamic_ambient_lighting: bool,
    #[serde(default = "default_true")]
    pub ui_sound_effects: bool,
    #[serde(default)]
    pub print_output_dir: Option<PathBuf>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub save_backups_dir: Option<PathBuf>,
    #[serde(default = "default_true")]
    pub hide_duplicates: bool,
    #[serde(default = "default_true")]
    pub fuzzy_duplicate_matching: bool,
    #[serde(default = "coldshelf_core::default_store_priority_order")]
    pub store_priority_order: Vec<StoreKind>,
    #[serde(default)]
    pub include_xbox_game_pass: bool,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(as = "Option<bool>", optional))]
    pub include_beta_updates: bool,
    #[serde(default = "default_true")]
    pub run_in_background: bool,
    #[serde(default = "default_true")]
    pub local_playtime_tracking: bool,
    #[serde(default)]
    pub scheduled_backup_dir: Option<PathBuf>,
    #[serde(default)]
    pub scheduled_backup_retention: ScheduledBackupRetentionPolicy,
    #[serde(default)]
    pub periodic_verification: PeriodicVerificationPolicy,
    #[serde(default)]
    pub library_view_mode: LibraryViewMode,
    #[serde(default)]
    pub console_view_mode: ConsoleViewMode,
    #[serde(default)]
    pub ui_mode: UiMode,
    #[serde(default)]
    pub console_fullscreen: bool,
    #[serde(default = "default_true")]
    pub haptic_feedback_enabled: bool,
    #[serde(default)]
    pub haptic_intensity: HapticIntensity,
    #[serde(default = "default_ui_sound_volume")]
    pub ui_sound_volume: f32,
    #[serde(default)]
    pub controller_glyph_style: ControllerGlyphStyle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub metadata_field_sources: Option<coldshelf_core::MetadataFieldSources>,
    #[serde(
        default,
        deserialize_with = "coldshelf_core::themes::deserialize_appearance_lenient"
    )]
    pub appearance: coldshelf_core::AppearanceSettings,
}

impl AppSettings {
    /// Returns configured per-field metadata source preferences or defaults.
    pub fn effective_metadata_field_sources(&self) -> coldshelf_core::MetadataFieldSources {
        self.metadata_field_sources.clone().unwrap_or_default()
    }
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
            emulator_profiles: Vec::new(),
            temp_dir: std::env::temp_dir().join("coldshelf"),
            archive_folders: Vec::new(),
            default_compression_level: 6,
            linked_accounts: Vec::new(),
            dynamic_ambient_lighting: true,
            ui_sound_effects: true,
            print_output_dir: Some(coldshelf_core::default_print_output_dir()),
            save_backups_dir: None,
            hide_duplicates: true,
            fuzzy_duplicate_matching: true,
            store_priority_order: coldshelf_core::default_store_priority_order(),
            include_xbox_game_pass: false,
            include_beta_updates: false,
            run_in_background: true,
            local_playtime_tracking: true,
            scheduled_backup_dir: None,
            scheduled_backup_retention: ScheduledBackupRetentionPolicy::default(),
            periodic_verification: PeriodicVerificationPolicy::default(),
            library_view_mode: LibraryViewMode::Grid,
            console_view_mode: ConsoleViewMode::Slider,
            ui_mode: UiMode::Desktop,
            console_fullscreen: false,
            haptic_feedback_enabled: true,
            haptic_intensity: HapticIntensity::Balanced,
            ui_sound_volume: default_ui_sound_volume(),
            controller_glyph_style: ControllerGlyphStyle::Auto,
            metadata_field_sources: None,
            appearance: coldshelf_core::AppearanceSettings::default(),
        }
    }
}

/// Short-lived cache of installed game scan results so startup/enrichment avoids
/// redundant multi-store disk traversals.
#[derive(Debug, Clone)]
pub struct CachedInstalledScan {
    pub scanned_at: Instant,
    pub entries: Vec<GameEntry>,
}

/// Pending restore parameters passed via CLI arguments (e.g., after UAC elevation relaunch).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LaunchRestoreIntent {
    pub source_path: String,
    pub destination_dir: Option<String>,
}

fn parse_launch_restore_intent_from_args<I: IntoIterator<Item = String>>(
    args: I,
) -> Option<LaunchRestoreIntent> {
    let mut source_path: Option<String> = None;
    let mut destination_dir: Option<String> = None;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        if arg == "--restore-source" {
            if let Some(val) = iter.next() {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    source_path = Some(trimmed.to_owned());
                }
            }
        } else if let Some(val) = arg.strip_prefix("--restore-source=") {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                source_path = Some(trimmed.to_owned());
            }
        } else if arg == "--restore-dest" {
            if let Some(val) = iter.next() {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    destination_dir = Some(trimmed.to_owned());
                }
            }
        } else if let Some(val) = arg.strip_prefix("--restore-dest=") {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                destination_dir = Some(trimmed.to_owned());
            }
        }
    }
    source_path.map(|src| LaunchRestoreIntent {
        source_path: src,
        destination_dir,
    })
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
    pub installed_scan_cache: Mutex<Option<CachedInstalledScan>>,
    pub watcher_control: Arc<WatcherControl>,
    pub quitting: Arc<AtomicBool>,
    pub activity_tracking_error: Arc<Mutex<Option<String>>>,
    pub scheduled_backup_error: Arc<Mutex<Option<String>>>,
    pub periodic_verification_running: Arc<AtomicBool>,
    pub periodic_verification_error: Arc<Mutex<Option<String>>>,
    pub launch_restore_intent: Mutex<Option<LaunchRestoreIntent>>,
}

impl AppState {
    pub fn default_base_dir() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("coldshelf")
    }

    pub fn base_dir(&self) -> PathBuf {
        self.settings_path
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("coldshelf"))
    }

    pub fn default_save_backups_dir(&self) -> PathBuf {
        self.base_dir().join("save_backups")
    }

    pub fn themes_dir(&self) -> PathBuf {
        self.base_dir().join("themes")
    }

    pub fn effective_save_backups_dir(&self) -> PathBuf {
        self.settings
            .lock()
            .ok()
            .and_then(|s| s.save_backups_dir.clone())
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| self.default_save_backups_dir())
    }

    pub fn load() -> Self {
        let base_dir = Self::default_base_dir();
        let settings_path = base_dir.join("settings.json");
        let catalog_path = base_dir.join("catalog.sqlite");
        let cache_dir = base_dir.join("cache");

        let mut settings = fs::read_to_string(&settings_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<AppSettings>(&raw).ok())
            .unwrap_or_default();
        for account in &mut settings.linked_accounts {
            if account.store == StoreKind::Gog && account.auth_mode.as_deref() == Some("oauth2") {
                account.sync_status = coldshelf_core::AccountSyncStatus::Expired;
                account.status_note = Some("GOG sign-in must be renewed for the web session.".to_owned());
            }
        }

        let launch_restore_intent = parse_launch_restore_intent_from_args(std::env::args());

        Self {
            settings: Mutex::new(settings),
            settings_path,
            catalog_path,
            cache_dir,
            cancel_tokens: Mutex::new(HashMap::new()),
            metadata_enrichment_running: Arc::new(AtomicBool::new(false)),
            metadata_enrichment_generation: Arc::new(AtomicU64::new(0)),
            installed_scan_cache: Mutex::new(None),
            watcher_control: Arc::new(WatcherControl::default()),
            quitting: Arc::new(AtomicBool::new(false)),
            activity_tracking_error: Arc::new(Mutex::new(None)),
            scheduled_backup_error: Arc::new(Mutex::new(None)),
            periodic_verification_running: Arc::new(AtomicBool::new(false)),
            periodic_verification_error: Arc::new(Mutex::new(None)),
            launch_restore_intent: Mutex::new(launch_restore_intent),
        }
    }

    pub fn cached_installed_games(&self, max_age: Duration) -> Option<Vec<GameEntry>> {
        let guard = self.installed_scan_cache.lock().ok()?;
        let cached = guard.as_ref()?;
        if cached.scanned_at.elapsed() <= max_age {
            Some(cached.entries.clone())
        } else {
            None
        }
    }

    pub fn store_installed_games(&self, entries: Vec<GameEntry>) {
        if let Ok(mut guard) = self.installed_scan_cache.lock() {
            *guard = Some(CachedInstalledScan {
                scanned_at: Instant::now(),
                entries,
            });
        }
    }

    pub fn invalidate_scan_cache(&self) {
        if let Ok(mut guard) = self.installed_scan_cache.lock() {
            *guard = None;
        }
    }

    /// Returns `true` if any archive, vault, or restore job is currently active.
    pub fn has_active_jobs(&self) -> bool {
        self.cancel_tokens
            .lock()
            .map(|map| !map.is_empty())
            .unwrap_or(false)
    }

    /// Returns the number of currently active jobs tracked by `cancel_tokens`.
    pub fn active_job_count(&self) -> usize {
        self.cancel_tokens
            .lock()
            .map(|map| map.len())
            .unwrap_or(0)
    }

    /// Signals cancellation for every active job and returns their job IDs.
    pub fn cancel_all_active_jobs(&self) -> Vec<String> {
        let Ok(map) = self.cancel_tokens.lock() else {
            return Vec::new();
        };
        let mut ids = Vec::with_capacity(map.len());
        for (job_id, flag) in map.iter() {
            flag.store(true, Ordering::SeqCst);
            ids.push(job_id.clone());
        }
        ids
    }

    fn write_settings(&self, updated: &AppSettings) -> Result<(), String> {
        if let Some(parent) = self.settings_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(updated).map_err(|e| e.to_string())?;
        fs::write(&self.settings_path, json).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn persist_settings(&self, updated: AppSettings) -> Result<AppSettings, String> {
        self.persist_settings_inner(updated, false)
    }

    /// Persists a settings snapshot coming from the frontend. Backend-owned
    /// manual game specs are kept, since the frontend copy can be stale after
    /// `add_manual_game` or a restore updates them.
    pub fn persist_frontend_settings(&self, updated: AppSettings) -> Result<AppSettings, String> {
        self.persist_settings_inner(updated, true)
    }

    fn persist_settings_inner(
        &self,
        mut updated: AppSettings,
        keep_manual_games: bool,
    ) -> Result<AppSettings, String> {
        if updated.scheduled_backup_dir.is_none() {
            updated.scheduled_backup_retention.enabled = false;
        }
        updated.scheduled_backup_retention.validate()?;
        updated.periodic_verification.validate()?;
        coldshelf_core::validate_emulator_profiles(&updated.emulator_profiles)?;
        coldshelf_core::themes::validate_appearance_settings(&updated.appearance)?;
        let mut guard = self.settings.lock().map_err(|e| e.to_string())?;
        updated.linked_accounts = guard.linked_accounts.clone();
        if keep_manual_games {
            updated.manual_games = guard.manual_games.clone();
        }
        self.write_settings(&updated)?;
        *guard = updated.clone();
        drop(guard);
        self.invalidate_scan_cache();
        self.watcher_control.wake();
        Ok(updated)
    }

    pub fn upsert_linked_account(&self, info: LinkedAccountInfo) -> Result<Vec<LinkedAccountInfo>, String> {
        let mut guard = self.settings.lock().map_err(|e| e.to_string())?;
        let mut settings = guard.clone();
        settings.linked_accounts.retain(|a| a.store != info.store);
        settings.linked_accounts.push(info);
        let list = settings.linked_accounts.clone();
        self.write_settings(&settings)?;
        *guard = settings;
        Ok(list)
    }

    pub fn remove_linked_account(&self, store: StoreKind) -> Result<Vec<LinkedAccountInfo>, String> {
        let mut guard = self.settings.lock().map_err(|e| e.to_string())?;
        let mut settings = guard.clone();
        settings.linked_accounts.retain(|a| a.store != store);
        let list = settings.linked_accounts.clone();
        self.write_settings(&settings)?;
        *guard = settings;
        Ok(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_stale_settings_does_not_restore_signed_out_account() {
        let dir = std::env::temp_dir().join(format!("coldshelf-settings-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let state = AppState {
            settings: Mutex::new(AppSettings::default()),
            settings_path: dir.join("settings.json"),
            catalog_path: dir.join("catalog.sqlite"),
            cache_dir: dir.join("cache"),
            cancel_tokens: Mutex::new(HashMap::new()),
            metadata_enrichment_running: Arc::new(AtomicBool::new(false)),
            metadata_enrichment_generation: Arc::new(AtomicU64::new(0)),
            installed_scan_cache: Mutex::new(None),
            watcher_control: Arc::new(WatcherControl::default()),
            quitting: Arc::new(AtomicBool::new(false)),
            launch_restore_intent: Mutex::new(None),
            activity_tracking_error: Arc::new(Mutex::new(None)),
            scheduled_backup_error: Arc::new(Mutex::new(None)),
            periodic_verification_running: Arc::new(AtomicBool::new(false)),
            periodic_verification_error: Arc::new(Mutex::new(None)),
        };
        let account = LinkedAccountInfo {
            store: StoreKind::Epic,
            linked: true,
            account_label: None,
            last_synced_at: None,
            owned_count: 0,
            auth_mode: None,
            status_note: None,
            sync_status: coldshelf_core::AccountSyncStatus::Unknown,
            last_sync_attempt_at: None,
        };
        state.upsert_linked_account(account).unwrap();
        let stale = state.settings.lock().unwrap().clone();
        state.remove_linked_account(StoreKind::Epic).unwrap();
        state.persist_settings(stale).unwrap();
        assert!(state.settings.lock().unwrap().linked_accounts.is_empty());
        let persisted: AppSettings = serde_json::from_str(&fs::read_to_string(&state.settings_path).unwrap()).unwrap();
        assert!(persisted.linked_accounts.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn frontend_settings_save_keeps_backend_added_manual_games() {
        let dir = std::env::temp_dir().join(format!("coldshelf-manual-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let state = AppState {
            settings: Mutex::new(AppSettings::default()),
            settings_path: dir.join("settings.json"),
            catalog_path: dir.join("catalog.sqlite"),
            cache_dir: dir.join("cache"),
            cancel_tokens: Mutex::new(HashMap::new()),
            metadata_enrichment_running: Arc::new(AtomicBool::new(false)),
            metadata_enrichment_generation: Arc::new(AtomicU64::new(0)),
            installed_scan_cache: Mutex::new(None),
            watcher_control: Arc::new(WatcherControl::default()),
            quitting: Arc::new(AtomicBool::new(false)),
            launch_restore_intent: Mutex::new(None),
            activity_tracking_error: Arc::new(Mutex::new(None)),
            scheduled_backup_error: Arc::new(Mutex::new(None)),
            periodic_verification_running: Arc::new(AtomicBool::new(false)),
            periodic_verification_error: Arc::new(Mutex::new(None)),
        };
        let stale_frontend = state.settings.lock().unwrap().clone();
        let mut with_manual = stale_frontend.clone();
        with_manual.manual_games.push(coldshelf_core::ManualGameSpec {
            title: "Manual Game".into(),
            install_path: dir.join("game"),
            executable_rel_path: None,
            version_tag: None,
        });
        state.persist_settings(with_manual).unwrap();

        let mut frontend_edit = stale_frontend;
        frontend_edit.ui_sound_effects = false;
        let saved = state.persist_frontend_settings(frontend_edit).unwrap();

        assert!(!saved.ui_sound_effects);
        assert_eq!(saved.manual_games.len(), 1);
        let persisted: AppSettings = serde_json::from_str(&fs::read_to_string(&state.settings_path).unwrap()).unwrap();
        assert_eq!(persisted.manual_games.len(), 1);
        assert_eq!(persisted.manual_games[0].title, "Manual Game");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn has_active_jobs_and_cancel_all_track_tokens_accurately() {
        let dir = std::env::temp_dir().join(format!("coldshelf-jobs-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let state = AppState {
            settings: Mutex::new(AppSettings::default()),
            settings_path: dir.join("settings.json"),
            catalog_path: dir.join("catalog.sqlite"),
            cache_dir: dir.join("cache"),
            cancel_tokens: Mutex::new(HashMap::new()),
            metadata_enrichment_running: Arc::new(AtomicBool::new(false)),
            metadata_enrichment_generation: Arc::new(AtomicU64::new(0)),
            installed_scan_cache: Mutex::new(None),
            watcher_control: Arc::new(WatcherControl::default()),
            quitting: Arc::new(AtomicBool::new(false)),
            launch_restore_intent: Mutex::new(None),
            activity_tracking_error: Arc::new(Mutex::new(None)),
            scheduled_backup_error: Arc::new(Mutex::new(None)),
            periodic_verification_running: Arc::new(AtomicBool::new(false)),
            periodic_verification_error: Arc::new(Mutex::new(None)),
        };

        assert!(!state.has_active_jobs());
        assert_eq!(state.active_job_count(), 0);

        let tok1 = Arc::new(AtomicBool::new(false));
        let tok2 = Arc::new(AtomicBool::new(false));
        {
            let mut map = state.cancel_tokens.lock().unwrap();
            map.insert("job-1".to_owned(), Arc::clone(&tok1));
            map.insert("job-2".to_owned(), Arc::clone(&tok2));
        }
        assert!(state.has_active_jobs());
        assert_eq!(state.active_job_count(), 2);

        let cancelled = state.cancel_all_active_jobs();
        assert_eq!(cancelled.len(), 2);
        assert!(tok1.load(Ordering::SeqCst));
        assert!(tok2.load(Ordering::SeqCst));

        {
            let mut map = state.cancel_tokens.lock().unwrap();
            map.clear();
        }
        assert!(!state.has_active_jobs());
        assert_eq!(state.active_job_count(), 0);

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn legacy_settings_json_deserializes_with_console_and_haptic_defaults() {
        let legacy_json = r#"{
            "language": "tr",
            "steamPaths": [],
            "gogPaths": [],
            "epicPaths": [],
            "manualGames": [],
            "tempDir": "/tmp/coldshelf",
            "defaultCompressionLevel": 6
        }"#;
        let parsed: AppSettings = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(parsed.language, "tr");
        assert_eq!(parsed.library_view_mode, LibraryViewMode::Grid);
        assert_eq!(parsed.console_view_mode, ConsoleViewMode::Slider);
        assert_eq!(parsed.ui_mode, UiMode::Desktop);
        assert!(!parsed.console_fullscreen);
        assert!(parsed.haptic_feedback_enabled);
        assert_eq!(parsed.haptic_intensity, HapticIntensity::Balanced);
        assert!((parsed.ui_sound_volume - 0.5).abs() < f32::EPSILON);
        assert_eq!(parsed.controller_glyph_style, ControllerGlyphStyle::Auto);
        assert!(!parsed.scheduled_backup_retention.enabled);
        assert_eq!(parsed.scheduled_backup_retention.max_count, None);
        assert_eq!(parsed.scheduled_backup_retention.max_age_days, None);
        assert!(!parsed.periodic_verification.enabled);
        assert_eq!(parsed.periodic_verification.interval_days, 30);
        assert_eq!(parsed.periodic_verification.max_archives_per_run, 3);
        assert!(!parsed.periodic_verification.include_parity_scan);
        assert!(parsed.emulator_profiles.is_empty());
        assert_eq!(parsed.appearance, coldshelf_core::AppearanceSettings::default());
    }

    #[test]
    fn damaged_appearance_block_does_not_reset_other_settings() {
        let json = r#"{
            "language": "de",
            "steamPaths": [],
            "gogPaths": [],
            "epicPaths": [],
            "manualGames": [],
            "tempDir": "/tmp/coldshelf",
            "defaultCompressionLevel": 6,
            "appearance": { "desktop": { "themeId": "custom-gone" }, "customThemes": "nope" }
        }"#;
        let parsed: AppSettings = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.language, "de");
        assert_eq!(parsed.appearance.desktop.theme_id, "obsidian");
    }

    #[test]
    fn invalid_appearance_is_rejected_by_persist_settings() {
        let dir = std::env::temp_dir().join(format!(
            "coldshelf-theme-settings-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&dir).unwrap();
        let state = AppState {
            settings: Mutex::new(AppSettings::default()),
            settings_path: dir.join("settings.json"),
            catalog_path: dir.join("catalog.sqlite"),
            cache_dir: dir.join("cache"),
            cancel_tokens: Mutex::new(HashMap::new()),
            metadata_enrichment_running: Arc::new(AtomicBool::new(false)),
            metadata_enrichment_generation: Arc::new(AtomicU64::new(0)),
            installed_scan_cache: Mutex::new(None),
            watcher_control: Arc::new(WatcherControl::default()),
            quitting: Arc::new(AtomicBool::new(false)),
            launch_restore_intent: Mutex::new(None),
            activity_tracking_error: Arc::new(Mutex::new(None)),
            scheduled_backup_error: Arc::new(Mutex::new(None)),
            periodic_verification_running: Arc::new(AtomicBool::new(false)),
            periodic_verification_error: Arc::new(Mutex::new(None)),
        };
        let mut invalid = AppSettings::default();
        invalid.appearance.console.theme_id = "custom-missing".to_owned();
        assert!(state.persist_frontend_settings(invalid).is_err());
        assert!(!state.settings_path.exists());

        let mut valid = AppSettings::default();
        valid.appearance.desktop.theme_id = "high-contrast".to_owned();
        valid.appearance.console_follows_desktop = false;
        let saved = state.persist_frontend_settings(valid).unwrap();
        assert_eq!(saved.appearance.desktop.theme_id, "high-contrast");
        let persisted: AppSettings =
            serde_json::from_str(&fs::read_to_string(&state.settings_path).unwrap()).unwrap();
        assert!(!persisted.appearance.console_follows_desktop);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn invalid_emulator_profiles_are_rejected_by_persist_settings() {
        let dir = std::env::temp_dir().join(format!(
            "coldshelf-emu-settings-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&dir).unwrap();
        let state = AppState {
            settings: Mutex::new(AppSettings::default()),
            settings_path: dir.join("settings.json"),
            catalog_path: dir.join("catalog.sqlite"),
            cache_dir: dir.join("cache"),
            cancel_tokens: Mutex::new(HashMap::new()),
            metadata_enrichment_running: Arc::new(AtomicBool::new(false)),
            metadata_enrichment_generation: Arc::new(AtomicU64::new(0)),
            installed_scan_cache: Mutex::new(None),
            watcher_control: Arc::new(WatcherControl::default()),
            quitting: Arc::new(AtomicBool::new(false)),
            launch_restore_intent: Mutex::new(None),
            activity_tracking_error: Arc::new(Mutex::new(None)),
            scheduled_backup_error: Arc::new(Mutex::new(None)),
            periodic_verification_running: Arc::new(AtomicBool::new(false)),
            periodic_verification_error: Arc::new(Mutex::new(None)),
        };

        let invalid = AppSettings {
            emulator_profiles: vec![coldshelf_core::EmulatorProfile {
                id: "bad id!".to_owned(),
                name: "Dolphin".to_owned(),
                preset: coldshelf_core::EmulatorPresetId::Dolphin,
                platform_label: "GameCube".to_owned(),
                executable_path: dir.join("dolphin.exe"),
                core_path: None,
                working_dir: None,
                rom_folders: vec![],
                file_extensions: vec!["rvz".to_owned()],
                launch_args: vec!["-e".to_owned(), "{rom}".to_owned()],
                recursive_scan: true,
                enabled: true,
            }],
            ..AppSettings::default()
        };
        assert!(state.persist_settings(invalid).is_err());

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn retention_policy_validation_and_disable_behavior() {
        let dir = std::env::temp_dir().join(format!(
            "coldshelf-retention-settings-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&dir).unwrap();
        let state = AppState {
            settings: Mutex::new(AppSettings::default()),
            settings_path: dir.join("settings.json"),
            catalog_path: dir.join("catalog.sqlite"),
            cache_dir: dir.join("cache"),
            cancel_tokens: Mutex::new(HashMap::new()),
            metadata_enrichment_running: Arc::new(AtomicBool::new(false)),
            metadata_enrichment_generation: Arc::new(AtomicU64::new(0)),
            installed_scan_cache: Mutex::new(None),
            watcher_control: Arc::new(WatcherControl::default()),
            quitting: Arc::new(AtomicBool::new(false)),
            launch_restore_intent: Mutex::new(None),
            activity_tracking_error: Arc::new(Mutex::new(None)),
            scheduled_backup_error: Arc::new(Mutex::new(None)),
            periodic_verification_running: Arc::new(AtomicBool::new(false)),
            periodic_verification_error: Arc::new(Mutex::new(None)),
        };

        let no_limits = AppSettings {
            scheduled_backup_dir: Some(dir.join("backups")),
            scheduled_backup_retention: ScheduledBackupRetentionPolicy {
                enabled: true,
                max_count: None,
                max_age_days: None,
            },
            ..AppSettings::default()
        };
        assert!(state.persist_settings(no_limits).is_err());

        let zero_count = AppSettings {
            scheduled_backup_dir: Some(dir.join("backups")),
            scheduled_backup_retention: ScheduledBackupRetentionPolicy {
                enabled: true,
                max_count: Some(0),
                max_age_days: None,
            },
            ..AppSettings::default()
        };
        assert!(state.persist_settings(zero_count).is_err());

        let zero_age = AppSettings {
            scheduled_backup_dir: Some(dir.join("backups")),
            scheduled_backup_retention: ScheduledBackupRetentionPolicy {
                enabled: true,
                max_count: None,
                max_age_days: Some(0),
            },
            ..AppSettings::default()
        };
        assert!(state.persist_settings(zero_age).is_err());

        let valid = AppSettings {
            scheduled_backup_dir: Some(dir.join("backups")),
            scheduled_backup_retention: ScheduledBackupRetentionPolicy {
                enabled: true,
                max_count: Some(5),
                max_age_days: Some(30),
            },
            ..AppSettings::default()
        };
        let saved = state.persist_settings(valid).unwrap();
        assert!(saved.scheduled_backup_retention.enabled);

        let disabled_dir = AppSettings {
            scheduled_backup_dir: None,
            scheduled_backup_retention: saved.scheduled_backup_retention,
            ..AppSettings::default()
        };
        let cleared = state.persist_settings(disabled_dir).unwrap();
        assert!(!cleared.scheduled_backup_retention.enabled);
        assert_eq!(cleared.scheduled_backup_retention.max_count, Some(5));
        assert_eq!(cleared.scheduled_backup_retention.max_age_days, Some(30));

        let bad_interval = AppSettings {
            periodic_verification: PeriodicVerificationPolicy {
                enabled: true,
                interval_days: 0,
                ..PeriodicVerificationPolicy::default()
            },
            ..AppSettings::default()
        };
        assert!(state.persist_settings(bad_interval).is_err());

        let bad_batch = AppSettings {
            periodic_verification: PeriodicVerificationPolicy {
                enabled: true,
                max_archives_per_run: 51,
                ..PeriodicVerificationPolicy::default()
            },
            ..AppSettings::default()
        };
        assert!(state.persist_settings(bad_batch).is_err());

        fs::remove_dir_all(&dir).unwrap();
    }
}
