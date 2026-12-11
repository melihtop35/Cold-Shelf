use crate::error::{ColdShelfError, Result};
use crate::model::{ArchiveSummary, ExtraFileEntry, GameMetadata, StoreManifestRef, VolumeInfo};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Current `coldshelf.toml` specification version.
pub const SPEC_VERSION: &str = "1.0";

/// Optional `[extensions]` section supporting v1.1+ features while maintaining v1.0 compatibility.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestExtensions {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extras: Vec<ExtraFileEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub save_sets: Vec<SaveSet>,
}

/// User-selected save source and its mapping to checksummed archive extras.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveSet {
    pub source: String,
    pub is_directory: bool,
    pub files: Vec<SaveFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveFile {
    pub relative_path: String,
    pub extra_path: String,
}

impl ManifestExtensions {
    pub fn is_empty(&self) -> bool {
        self.extras.is_empty() && self.save_sets.is_empty()
    }
}

/// Root structure of a `coldshelf.toml` volume manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct ArchiveManifest {
    pub spec_version: String,
    pub archive_id: String,
    pub created_at: DateTime<Utc>,
    pub created_by: String,
    pub game: GameMetadata,
    pub archive: ArchiveSummary,
    pub volume: VolumeInfo,
    pub store_manifest: StoreManifestRef,
    #[serde(default, skip_serializing_if = "ManifestExtensions::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extensions: ManifestExtensions,
}

impl ArchiveManifest {
    /// Creates a new `ArchiveManifest` stamped with the current spec version and UTC timestamp.
    pub fn new(
        archive_id: Option<String>,
        game: GameMetadata,
        archive: ArchiveSummary,
        volume: VolumeInfo,
        store_manifest: StoreManifestRef,
    ) -> Self {
        Self {
            spec_version: SPEC_VERSION.to_owned(),
            archive_id: archive_id.unwrap_or_else(|| Uuid::new_v4().to_string()),
            created_at: Utc::now(),
            created_by: format!("coldshelf-core/{}", env!("CARGO_PKG_VERSION")),
            game,
            archive,
            volume,
            store_manifest,
            extensions: ManifestExtensions::default(),
        }
    }

    /// Serializes the manifest to human-readable TOML.
    pub fn to_toml_string(&self) -> Result<String> {
        Ok(toml::to_string_pretty(self)?)
    }

    /// Parses and validates a `coldshelf.toml` document (`1.0` or `1.1`).
    pub fn from_toml_str(input: &str) -> Result<Self> {
        let parsed: Self = toml::from_str(input)?;
        if !matches!(parsed.spec_version.as_str(), "1.0" | "1.1") {
            return Err(ColdShelfError::UnsupportedSpecVersion(parsed.spec_version));
        }
        Ok(parsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        ChunkEntry, MediaPreset, Platform, StoreKind, StoreManifestFormat, VolumeInfo,
    };
    use std::collections::BTreeMap;

    fn sample_manifest() -> ArchiveManifest {
        let mut metadata = BTreeMap::new();
        metadata.insert("appid".to_owned(), "620".to_owned());
        metadata.insert("installdir".to_owned(), "Portal 2".to_owned());
        metadata.insert("buildid".to_owned(), "14289103".to_owned());

        ArchiveManifest::new(
            Some("f47ac10b-58cc-4372-a567-0e02b2c3d479".to_owned()),
            GameMetadata {
                title: "Portal 2".to_owned(),
                store: StoreKind::Steam,
                store_app_id: "620".to_owned(),
                build_version: "14289103".to_owned(),
                executable_rel_path: Some("portal2.exe".to_owned()),
                original_install_dir: "Portal 2".to_owned(),
                platform: Platform::Windows,
            },
            ArchiveSummary {
                original_size_bytes: 12_345_678_901,
                compressed_size_bytes: 7_516_192_768,
                file_count: 1482,
                compression_algo: "zstd".to_owned(),
                compression_level: 6,
                checksum_algo: "blake3".to_owned(),
                stream_blake3: "0".repeat(64),
                read_only: true,
            },
            VolumeInfo {
                index: 1,
                total: 2,
                media_preset: MediaPreset::Dvd5,
                chunks: vec![ChunkEntry {
                    path: "payload/data.tar.zst.001".to_owned(),
                    size_bytes: 2_147_483_648,
                    blake3: "a".repeat(64),
                }],
            },
            StoreManifestRef {
                format: StoreManifestFormat::SteamAcf,
                snapshot_files: vec!["appmanifest_620.acf".to_owned()],
                metadata,
            },
        )
    }

    #[test]
    fn round_trip_toml_manifest() {
        let original = sample_manifest();
        let serialized = original.to_toml_string().expect("serialize manifest");
        let parsed = ArchiveManifest::from_toml_str(&serialized).expect("parse manifest");
        assert_eq!(original, parsed);
    }

    #[test]
    fn rejects_unsupported_spec_version() {
        let mut manifest = sample_manifest();
        manifest.spec_version = "99.0".to_owned();
        let serialized = manifest.to_toml_string().expect("serialize manifest");
        let err = ArchiveManifest::from_toml_str(&serialized).unwrap_err();
        assert!(matches!(err, ColdShelfError::UnsupportedSpecVersion(v) if v == "99.0"));
    }

    #[test]
    fn parses_manifest_with_incomplete_optional_metadata() {
        let manifest = ArchiveManifest::new(
            Some("incomplete-manifest-1".to_owned()),
            GameMetadata {
                title: "Incomplete Entry".to_owned(),
                store: StoreKind::Manual,
                store_app_id: String::new(),
                build_version: String::new(),
                executable_rel_path: None,
                original_install_dir: String::new(),
                platform: Platform::Windows,
            },
            ArchiveSummary {
                original_size_bytes: 128,
                compressed_size_bytes: 64,
                file_count: 1,
                compression_algo: "zstd".to_owned(),
                compression_level: 1,
                checksum_algo: "blake3".to_owned(),
                stream_blake3: String::new(),
                read_only: false,
            },
            VolumeInfo {
                index: 1,
                total: 1,
                media_preset: MediaPreset::SingleDrive,
                chunks: Vec::new(),
            },
            StoreManifestRef {
                format: StoreManifestFormat::ManualNone,
                snapshot_files: Vec::new(),
                metadata: BTreeMap::new(),
            },
        );
        let serialized = manifest.to_toml_string().expect("serialize incomplete manifest");
        let parsed = ArchiveManifest::from_toml_str(&serialized).expect("parse incomplete manifest");
        assert_eq!(parsed, manifest);
        assert!(parsed.game.store_app_id.is_empty());
        assert!(parsed.game.build_version.is_empty());
        assert!(parsed.game.executable_rel_path.is_none());
        assert!(parsed.store_manifest.snapshot_files.is_empty());
    }
}
