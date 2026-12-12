use crate::manifest::ArchiveManifest;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Maximum payload chunk size (2 GiB) for universal FAT32 and ISO 9660 compatibility.
pub const MAX_CHUNK_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Supported game store sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum StoreKind {
    Steam,
    Gog,
    Epic,
    Amazon,
    Ea,
    Ubisoft,
    Xbox,
    Playstation,
    Manual,
}

impl StoreKind {
    /// Returns the canonical lowercase/snake_case store identifier.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Steam => "steam",
            Self::Gog => "gog",
            Self::Epic => "epic",
            Self::Amazon => "amazon",
            Self::Ea => "ea",
            Self::Ubisoft => "ubisoft",
            Self::Xbox => "xbox",
            Self::Playstation => "playstation",
            Self::Manual => "manual",
        }
    }

    /// Returns the clean human-readable display name for UI labels and vault scenarios.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Steam => "Steam",
            Self::Gog => "GOG",
            Self::Epic => "Epic Games",
            Self::Amazon => "Amazon Games",
            Self::Ea => "EA Games",
            Self::Ubisoft => "Ubisoft Connect",
            Self::Xbox => "Xbox",
            Self::Playstation => "PlayStation",
            Self::Manual => "Manual / DRM-Free",
        }
    }

    /// Parses a store identifier string case-insensitively, defaulting to `Manual`.
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "steam" => Self::Steam,
            "gog" => Self::Gog,
            "epic" => Self::Epic,
            "amazon" => Self::Amazon,
            "ea" | "ea_games" | "origin" => Self::Ea,
            "ubisoft" | "uplay" | "ubisoft_connect" => Self::Ubisoft,
            "xbox" => Self::Xbox,
            "playstation" | "psn" => Self::Playstation,
            _ => Self::Manual,
        }
    }

    /// Returns whether ColdShelf permits archiving, vault packing, and sync-back for this store.
    /// PlayStation Store is always catalog-only; Xbox eligibility depends on per-package protection.
    pub const fn is_archivable(self) -> bool {
        !matches!(self, Self::Playstation)
    }
}

/// Current metadata schema version; incrementing invalidates stale unlocked SQLite metadata rows.
pub const CURRENT_METADATA_SCHEMA_VERSION: u32 = 5;

/// Visual aspect-ratio classification for cached game cover artwork.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CoverAspect {
    Portrait,
    Landscape,
    Square,
}

impl CoverAspect {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Portrait => "portrait",
            Self::Landscape => "landscape",
            Self::Square => "square",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "portrait" => Some(Self::Portrait),
            "landscape" => Some(Self::Landscape),
            "square" => Some(Self::Square),
            _ => None,
        }
    }
}

/// Target operating system of the archived game installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum MediaPreset {
    SingleDrive,
    #[serde(rename = "cd_700")]
    #[serde(alias = "cd700")]
    #[cfg_attr(feature = "ts-bindings", ts(rename = "cd_700"))]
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum StoreManifestFormat {
    SteamAcf,
    GogInfo,
    EpicItem,
    AmazonSqlite,
    EaInstaller,
    UbisoftConnect,
    XboxCatalog,
    PlaystationCatalog,
    ManualNone,
}

/// Installed game entry discovered by a store scanner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GameEntry {
    pub title: String,
    pub store: StoreKind,
    pub store_app_id: String,
    pub build_version: String,
    pub install_path: PathBuf,
    pub install_dir_name: String,
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub executable_rel_path: Option<String>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub size_bytes: u64,
    pub platform: Platform,
}

impl GameEntry {
    /// Returns whether this specific installed game can be archived to Cold Storage.
    /// PlayStation is always catalog-only; Xbox packages inside protected `WindowsApps` or
    /// encrypted containers are excluded while readable GDK folders remain archivable.
    pub fn is_archivable(&self) -> bool {
        if !self.store.is_archivable() {
            return false;
        }
        if self.store == StoreKind::Xbox
            && crate::stores::xbox::is_xbox_install_protected(&self.install_path)
        {
            return false;
        }
        if self.store == StoreKind::Manual
            && self.store_app_id.starts_with("emu-")
            && !self.install_path.is_dir()
        {
            return false;
        }
        true
    }
}

/// Compact summary of a detected `coldshelf.toml` on a mounted storage device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ArchiveManifestSummary {
    pub archive_id: String,
    pub game_title: String,
    pub store: String,
    pub build_version: String,
    pub volume_index: u32,
    pub total_volumes: u32,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub original_size_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub compressed_size_bytes: u64,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub archive_path: Option<PathBuf>,
}

impl From<&ArchiveManifest> for ArchiveManifestSummary {
    fn from(m: &ArchiveManifest) -> Self {
        Self {
            archive_id: m.archive_id.clone(),
            game_title: m.game.title.clone(),
            store: format!("{:?}", m.game.store).to_lowercase(),
            build_version: m.game.build_version.clone(),
            volume_index: m.volume.index,
            total_volumes: m.volume.total,
            original_size_bytes: m.archive.original_size_bytes,
            compressed_size_bytes: m.archive.compressed_size_bytes,
            archive_path: None,
        }
    }
}

/// Physical ColdShelf archive record persisted in the local SQLite catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ShelfArchiveRecord {
    pub archive_id: String,
    pub store: StoreKind,
    pub store_app_id: String,
    pub title: String,
    pub build_version: String,
    pub media_label: String,
    pub shelf_id: Option<String>,
    pub volume_count: u32,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub original_size_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub compressed_size_bytes: u64,
    pub archive_path: String,
    pub archived_at: DateTime<Utc>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub vault_id: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub vault_label: Option<String>,
}

/// Owned game title synced from a linked store account or local entitlement database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnedCloudGame {
    pub store: StoreKind,
    pub store_app_id: String,
    pub title: String,
    pub platform: Platform,
}

/// Three independent lifecycle flags tracked per game in the Unified Library view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GameLibraryStatus {
    pub installed: bool,
    pub archived_on_shelf: bool,
    pub owned_cloud_only: bool,
}

/// Visual category for artwork candidates collected across metadata providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum MediaAssetKind {
    Cover,
    Hero,
    Logo,
    Screenshot,
    Background,
    Icon,
}

/// Individual artwork option (local cached file or remote provider URL) available for Print Studio & Shelf customization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MediaAssetOption {
    pub id: String,
    pub kind: MediaAssetKind,
    pub provider: String,
    pub label: String,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub url: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub local_path: Option<PathBuf>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub width: Option<u32>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub height: Option<u32>,
}

/// Rich game metadata and local artwork paths resolved by the multi-source keyless engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GameRichMetadata {
    pub game_key: String,
    pub title: String,
    pub description: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub franchise: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub canonical_id: Option<String>,
    pub release_year: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    pub cover_path: Option<PathBuf>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub cover_aspect: Option<CoverAspect>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub cover_width: Option<u32>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub cover_height: Option<u32>,
    pub hero_path: Option<PathBuf>,
    pub logo_path: Option<PathBuf>,
    pub icon_path: Option<PathBuf>,
    #[serde(default)]
    pub gallery_assets: Vec<MediaAssetOption>,
    pub source: String,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub match_confidence: Option<f64>,
    #[serde(default)]
    pub user_locked: bool,
    #[serde(default)]
    pub schema_version: u32,
    pub updated_at: DateTime<Utc>,
}

/// Scored candidate returned by multi-source metadata search for interactive Fix Match selection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MetadataSearchCandidate {
    pub provider: String,
    pub provider_id: String,
    pub title: String,
    pub release_year: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    pub cover_url: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub preview_url: Option<String>,
    pub hero_url: Option<String>,
    pub logo_url: Option<String>,
    #[serde(default)]
    pub extra_assets: Vec<MediaAssetOption>,
    pub confidence: f64,
}

/// User-maintained state, separate from downloaded store metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum PersonalPlayStatus {
    #[default]
    Unspecified,
    Playing,
    Completed,
    Planned,
    Abandoned,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PersonalGameData {
    pub favorite: bool,
    pub play_status: PersonalPlayStatus,
    pub tags: Vec<String>,
    pub collections: Vec<String>,
    pub notes: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub title_override: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub description_override: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub cover_override: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub hero_override: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub platform_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub edition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub rating: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PersonalGameRevision {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub id: i64,
    pub game_key: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub saved_at: i64,
    pub data: PersonalGameData,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PersonalGamePatch {
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub favorite: Option<bool>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub play_status: Option<PersonalPlayStatus>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub collections: Option<Vec<String>>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub platform_label: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub edition: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub rating: Option<u8>,
}

/// One copy's stored data, used to identify and resolve group conflicts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PersonalGameCopy {
    pub game_key: String,
    pub data: Option<PersonalGameData>,
}

/// Locally observed activity, independent of store-reported playtime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LocalGameActivity {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub elapsed_millis: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub last_played: i64,
}

/// Unified game entry merging local installs, physical ColdShelf archives, and linked cloud ownership.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct UnifiedGameEntry {
    pub title: String,
    pub store: StoreKind,
    pub store_app_id: String,
    pub build_version: String,
    pub install_path: Option<PathBuf>,
    pub install_dir_name: Option<String>,
    pub executable_rel_path: Option<String>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub size_bytes: u64,
    pub platform: Platform,
    pub status: GameLibraryStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub game_pass_catalog: Option<bool>,
    pub shelf_archives: Vec<ShelfArchiveRecord>,
    pub installed_game: Option<GameEntry>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub metadata: Option<GameRichMetadata>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub archival_blocked_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub emulator_game: Option<crate::emulators::EmulatorGameInfo>,
}

/// Installation/ownership state for an individual store copy badge inside a grouped card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum StoreCopyStatus {
    Installed,
    ArchivedOnShelf,
    OwnedCloudOnly,
    GamePassCatalog,
}

/// Top-right store emblem badge summary for a copy within a Duplicate Hider group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StoreBadgeInfo {
    pub store: StoreKind,
    pub game_key: String,
    pub status: StoreCopyStatus,
    pub is_primary: bool,
}

/// Non-destructively grouped library presentation DTO produced by `coldshelf-core::dedup`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GroupedGameEntry {
    pub group_id: String,
    pub primary: UnifiedGameEntry,
    pub copies: Vec<UnifiedGameEntry>,
    pub store_badges: Vec<StoreBadgeInfo>,
    pub has_installed_copy: bool,
    pub has_archived_copy: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub personal: Option<Vec<PersonalGameCopy>>,
}

/// `[game]` table inside `coldshelf.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct GameMetadata {
    pub title: String,
    pub store: StoreKind,
    pub store_app_id: String,
    pub build_version: String,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub executable_rel_path: Option<String>,
    pub original_install_dir: String,
    pub platform: Platform,
}

/// `[archive]` table inside `coldshelf.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ArchiveSummary {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub original_size_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub compressed_size_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub file_count: u64,
    pub compression_algo: String,
    pub compression_level: i32,
    pub checksum_algo: String,
    pub stream_blake3: String,
    pub read_only: bool,
}

/// Individual payload chunk entry under `[[volume.chunks]]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ChunkEntry {
    pub path: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub size_bytes: u64,
    pub blake3: String,
}

/// `[volume]` table inside `coldshelf.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct VolumeInfo {
    pub index: u32,
    pub total: u32,
    pub media_preset: MediaPreset,
    #[serde(default)]
    pub chunks: Vec<ChunkEntry>,
}

/// `[store_manifest]` table inside `coldshelf.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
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

/// Metadata entry for optional user-supplied manual, map, screenshot, or save files
/// stored inside `.coldshelf/extras/` (`coldshelf.toml` v1.1 `[extensions.extras]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ExtraFileEntry {
    pub relative_path: String,
    pub file_name: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub size_bytes: u64,
    pub mime_type: String,
    pub blake3: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub note: Option<String>,
}

/// Aggregated physical preservation telemetry displayed on the Library/Shelf Hero Strip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CatalogStats {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub archived_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_original_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_compressed_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_saved_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub verified_or_parity_count: usize,
    pub health_pct: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_dto_serde_uses_camel_case_contract() {
        let entry = GameEntry {
            title: "Portal 2".to_owned(),
            store: StoreKind::Steam,
            store_app_id: "620".to_owned(),
            build_version: "14289103".to_owned(),
            install_path: PathBuf::from("C:/Steam/steamapps/common/Portal 2"),
            install_dir_name: "Portal 2".to_owned(),
            executable_rel_path: Some("portal2.exe".to_owned()),
            size_bytes: 12_345,
            platform: Platform::Windows,
        };
        let json = serde_json::to_value(&entry).unwrap();
        assert_eq!(json["installPath"], "C:/Steam/steamapps/common/Portal 2");
        assert_eq!(json["storeAppId"], "620");
        assert_eq!(json["sizeBytes"], 12_345);
        assert_eq!(json["buildVersion"], "14289103");
        assert_eq!(json["installDirName"], "Portal 2");
        assert_eq!(json["executableRelPath"], "portal2.exe");
        assert!(json.get("install_path").is_none());

        let round_trip: GameEntry = serde_json::from_value(json).unwrap();
        assert_eq!(round_trip, entry);

        let meta = GameRichMetadata {
            game_key: "steam:620".to_owned(),
            title: "Portal 2".to_owned(),
            description: Some("Co-op puzzle platformer".to_owned()),
            developer: Some("Valve".to_owned()),
            publisher: Some("Valve".to_owned()),
            franchise: Some("Portal".to_owned()),
            canonical_id: None,
            release_year: Some("2011".to_owned()),
            genres: vec!["Action".to_owned(), "Adventure".to_owned()],
            cover_path: Some(PathBuf::from("cache/cover.jpg")),
            cover_aspect: Some(CoverAspect::Portrait),
            cover_width: Some(600),
            cover_height: Some(900),
            hero_path: Some(PathBuf::from("cache/hero.jpg")),
            logo_path: Some(PathBuf::from("cache/logo.png")),
            icon_path: None,
            gallery_assets: Vec::new(),
            source: "local_steam_cache".to_owned(),
            match_confidence: Some(1.0),
            user_locked: false,
            schema_version: CURRENT_METADATA_SCHEMA_VERSION,
            updated_at: Utc::now(),
        };
        let meta_json = serde_json::to_value(&meta).unwrap();
        assert_eq!(meta_json["gameKey"], "steam:620");
        assert_eq!(meta_json["releaseYear"], "2011");
        assert_eq!(meta_json["coverPath"], "cache/cover.jpg");
        assert_eq!(meta_json["heroPath"], "cache/hero.jpg");
        assert_eq!(meta_json["logoPath"], "cache/logo.png");
        assert!(meta_json.get("game_key").is_none());
    }
}
