//! Standalone Emulator Profiles, separate ROM/game folder discovery, and
//! shell-free per-game launch resolution (Phase 2.24).
//!
//! Legal-use boundary: ColdShelf never bundles, downloads, or distributes
//! copyrighted games, ROMs, BIOS/firmware images, or decryption keys. Users are
//! responsible for supplying their own lawfully obtained emulator binaries,
//! firmware, and game dumps.

pub mod launch;
pub mod presets;
pub mod scanner;

#[cfg(test)]
mod tests;

pub use launch::{
    build_emulator_command, is_valid_emulator_executable, resolve_emulator_launch,
    spawn_emulator_launch,
};
pub use presets::{
    emulator_preset, list_emulator_presets, EmulatorPreset, EmulatorPresetId, EmulatorSupportTier,
};
pub use scanner::{
    clean_rom_title, preview_emulator_profile_scan, scan_emulator_profile, scan_emulator_profiles,
};

use crate::model::GameEntry;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

fn default_true() -> bool {
    true
}

pub(crate) fn contains_control_chars(s: &str) -> bool {
    s.bytes().any(|b| b == 0 || b == b'\r' || b == b'\n')
}

pub(crate) fn validate_absolute_path(path: &Path, label: &str) -> std::result::Result<(), String> {
    let raw = path.to_string_lossy();
    if raw.trim().is_empty() {
        return Err(format!("{label} cannot be empty."));
    }
    if contains_control_chars(&raw) {
        return Err(format!("{label} contains disallowed control characters."));
    }
    if !path.is_absolute() {
        return Err(format!("{label} must be an absolute path."));
    }
    Ok(())
}

pub(crate) fn normalize_extension(ext: &str) -> Option<String> {
    let clean = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    if clean.is_empty()
        || clean.len() > 12
        || !clean.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        None
    } else {
        Some(clean)
    }
}

pub(crate) fn validate_launch_args(args: &[String], label: &str) -> std::result::Result<(), String> {
    if args.is_empty() {
        return Err(format!("{label} must contain at least one argument (including {{rom}})."));
    }
    if args.len() > 32 {
        return Err(format!("{label} cannot exceed 32 arguments."));
    }
    let mut has_rom = false;
    for arg in args {
        if contains_control_chars(arg) {
            return Err(format!("{label} contains disallowed control characters."));
        }
        if arg.contains("{rom}") {
            has_rom = true;
        }
    }
    if !has_rom {
        return Err(format!("{label} must include the {{rom}} placeholder."));
    }
    Ok(())
}

/// User-configured standalone emulator profile with separate game/ROM folders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorProfile {
    pub id: String,
    pub name: String,
    pub preset: EmulatorPresetId,
    pub platform_label: String,
    pub executable_path: PathBuf,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub core_path: Option<PathBuf>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub working_dir: Option<PathBuf>,
    #[serde(default)]
    pub rom_folders: Vec<PathBuf>,
    #[serde(default)]
    pub file_extensions: Vec<String>,
    #[serde(default)]
    pub launch_args: Vec<String>,
    #[serde(default = "default_true")]
    pub recursive_scan: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl EmulatorProfile {
    /// Validates profile identifiers, paths, extensions, and argument placeholders.
    pub fn validate(&self) -> std::result::Result<(), String> {
        let id = self.id.trim();
        if id.is_empty()
            || id.len() > 64
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(
                "Emulator profile ID must be 1-64 ASCII letters, numbers, '-' or '_'.".to_owned(),
            );
        }
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > 120 || contains_control_chars(name) {
            return Err("Emulator profile name must be 1-120 valid characters.".to_owned());
        }
        let platform_label = self.platform_label.trim();
        if platform_label.is_empty()
            || platform_label.chars().count() > 80
            || contains_control_chars(platform_label)
        {
            return Err("Emulator platform label must be 1-80 valid characters.".to_owned());
        }

        validate_absolute_path(&self.executable_path, "Emulator executable path")?;

        let needs_core = self.preset.requires_core()
            || self.launch_args.iter().any(|arg| arg.contains("{core}"));
        if needs_core {
            let core = self.core_path.as_ref().ok_or_else(|| {
                "Emulator core path is required for this preset or {core} argument.".to_owned()
            })?;
            validate_absolute_path(core, "Emulator core path")?;
        } else if let Some(core) = self.core_path.as_ref() {
            if !core.as_os_str().is_empty() {
                validate_absolute_path(core, "Emulator core path")?;
            }
        }

        if let Some(work_dir) = self.working_dir.as_ref() {
            if !work_dir.as_os_str().is_empty() {
                validate_absolute_path(work_dir, "Emulator working directory")?;
            }
        }

        for folder in &self.rom_folders {
            validate_absolute_path(folder, "ROM folder path")?;
        }

        let mut valid_ext_count = 0usize;
        for ext in &self.file_extensions {
            if normalize_extension(ext).is_none() {
                return Err(format!(
                    "Invalid ROM file extension '{ext}': use 1-12 ASCII alphanumeric characters."
                ));
            }
            valid_ext_count += 1;
        }
        if valid_ext_count == 0 && !self.preset.supports_folder_games() {
            return Err(
                "At least one ROM file extension is required for this emulator preset.".to_owned(),
            );
        }

        validate_launch_args(&self.launch_args, "Emulator launch arguments")?;
        Ok(())
    }
}

/// Validates a collection of emulator profiles, enforcing unique IDs.
pub fn validate_emulator_profiles(
    profiles: &[EmulatorProfile],
) -> std::result::Result<(), String> {
    let mut seen_ids = HashSet::new();
    for profile in profiles {
        profile.validate()?;
        let normalized_id = profile.id.trim().to_ascii_lowercase();
        if !seen_ids.insert(normalized_id) {
            return Err(format!(
                "Duplicate emulator profile ID '{}'.",
                profile.id.trim()
            ));
        }
    }
    Ok(())
}

/// Metadata attached to `UnifiedGameEntry` for games discovered via an Emulator Profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorGameInfo {
    pub profile_id: String,
    pub profile_name: String,
    pub preset: EmulatorPresetId,
    pub platform_label: String,
    pub rom_path: PathBuf,
    pub is_single_file_rom: bool,
    pub requires_user_firmware: bool,
    pub has_custom_override: bool,
}

/// Per-game launch configuration stored in SQLite `emulator_game_configs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorGameLaunchOverride {
    pub game_key: String,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub profile_id: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub custom_args: Option<Vec<String>>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub core_path_override: Option<PathBuf>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub working_dir_override: Option<PathBuf>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub rom_path_override: Option<PathBuf>,
}

impl EmulatorGameLaunchOverride {
    /// Validates the per-game launch override keys, optional paths, and custom arguments.
    pub fn validate(&self) -> std::result::Result<(), String> {
        let key = self.game_key.trim();
        let Some(rest) = key.strip_prefix("manual:") else {
            return Err("Emulator game config key must start with 'manual:'.".to_owned());
        };
        if rest.trim().is_empty() || contains_control_chars(key) {
            return Err("Emulator game config key is invalid.".to_owned());
        }
        if let Some(pid) = self.profile_id.as_ref() {
            let trimmed = pid.trim();
            if trimmed.is_empty()
                || trimmed.len() > 64
                || !trimmed
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            {
                return Err("Override profile ID is invalid.".to_owned());
            }
        }
        if let Some(args) = self.custom_args.as_ref() {
            validate_launch_args(args, "Custom launch arguments")?;
        }
        if let Some(core) = self.core_path_override.as_ref() {
            validate_absolute_path(core, "Core override path")?;
        }
        if let Some(wd) = self.working_dir_override.as_ref() {
            validate_absolute_path(wd, "Working directory override")?;
        }
        if let Some(rom) = self.rom_path_override.as_ref() {
            validate_absolute_path(rom, "ROM override path")?;
        }
        Ok(())
    }
}

/// Fully resolved, shell-free emulator launch argv & working directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ResolvedEmulatorLaunch {
    pub profile_id: String,
    pub profile_name: String,
    pub preset: EmulatorPresetId,
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub working_dir: PathBuf,
    pub rom_path: PathBuf,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub core_path: Option<PathBuf>,
    pub uses_override: bool,
}

/// Per-folder scan summary produced during `preview_emulator_profile_scan`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorFolderScanStatus {
    pub folder_path: PathBuf,
    pub exists: bool,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub discovered_count: usize,
}

/// Dry-run preview of an emulator profile configuration and its discovered titles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorProfileScanPreview {
    pub profile_id: String,
    pub executable_exists: bool,
    pub core_required: bool,
    pub core_exists: bool,
    pub platform_supported: bool,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub discovered_count: usize,
    pub sample_titles: Vec<String>,
    pub folder_statuses: Vec<EmulatorFolderScanStatus>,
    pub warnings: Vec<String>,
}

/// Paired `GameEntry` and `EmulatorGameInfo` produced by scanning an emulator profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredEmulatorGame {
    pub entry: GameEntry,
    pub info: EmulatorGameInfo,
}
