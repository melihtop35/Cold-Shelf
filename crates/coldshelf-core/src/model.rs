use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Maximum payload chunk size (2 GiB) for universal FAT32 and ISO 9660 compatibility.
pub const MAX_CHUNK_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Supported game store sources in Phase 1 (Xbox/UWP is explicitly out of scope).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoreKind {
    Steam,
    Gog,
    Epic,
    Manual,
}

/// Target operating system of the archived game installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Windows,
    Linux,
}

impl Platform {
    /// Returns the host platform at compile time.
    pub fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

/// Media capacity presets supported by the Smart Media Advisor, Splitter, and ISO Builder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaPreset {
    SingleDrive,
    Cd700,
    Dvd5,
    Dvd9,
    Bd25,
    Bd50,
    Custom,
}

impl MediaPreset {
    /// Returns the usable payload budget per volume in bytes (after filesystem & manifest headroom).
    /// Returns `None` for `SingleDrive` (unbounded single-volume target) or `Custom` (user-supplied).
    pub const fn usable_payload_bytes(self) -> Option<u64> {
        match self {
            Self::SingleDrive | Self::Custom => None,
            Self::Cd700 => Some(665 * 1024 * 1024),
            Self::Dvd5 => Some(4_400 * 1024 * 1024),
            Self::Dvd9 => Some(8_050 * 1024 * 1024),
            Self::Bd25 => Some(23_700 * 1024 * 1024),
            Self::Bd50 => Some(47_500 * 1024 * 1024),
        }
    }
}

/// Format identifier for preserved store manifest metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoreManifestFormat {
    SteamAcf,
    GogInfo,
    EpicItem,
    ManualNone,
}

/// Installed game entry discovered by a store scanner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameEntry {
    pub title: String,
    pub store: StoreKind,
    pub store_app_id: String,
    pub build_version: String,
    pub install_path: PathBuf,
    pub install_dir_name: String,
    pub executable_rel_path: Option<String>,
    pub size_bytes: u64,
    pub platform: Platform,
}

/// `[game]` table inside `coldshelf.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameMetadata {
    pub title: String,
    pub store: StoreKind,
    pub store_app_id: String,
    pub build_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable_rel_path: Option<String>,
    pub original_install_dir: String,
    pub platform: Platform,
}

/// `[archive]` table inside `coldshelf.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveSummary {
    pub original_size_bytes: u64,
    pub compressed_size_bytes: u64,
    pub file_count: u64,
    pub compression_algo: String,
    pub compression_level: i32,
    pub checksum_algo: String,
    pub stream_blake3: String,
    pub read_only: bool,
}

/// Individual payload chunk entry under `[[volume.chunks]]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkEntry {
    pub path: String,
    pub size_bytes: u64,
    pub blake3: String,
}

/// `[volume]` table inside `coldshelf.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeInfo {
    pub index: u32,
    pub total: u32,
    pub media_preset: MediaPreset,
    #[serde(default)]
    pub chunks: Vec<ChunkEntry>,
}

/// `[store_manifest]` table inside `coldshelf.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreManifestRef {
    pub format: StoreManifestFormat,
    #[serde(default)]
    pub snapshot_files: Vec<String>,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

/// Progress reporting hook implemented by CLI and Tauri IPC callers.
pub trait ProgressReporter: Send + Sync {
    /// Called periodically with current operation progress.
    fn on_progress(&self, phase: &str, bytes_processed: u64, total_bytes: u64, current_item: &str);
}
