//! Streaming `tar` + `zstd` archiver, `blake3` manifest writer, and FAT32/ISO-safe chunk splitter.

use crate::model::MediaPreset;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Configuration for creating a ColdShelf cold-storage archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveJobOptions {
    pub source_dir: PathBuf,
    pub output_dir: PathBuf,
    pub media_preset: MediaPreset,
    pub custom_volume_bytes: Option<u64>,
    pub compression_level: i32,
    pub emit_iso: bool,
}
