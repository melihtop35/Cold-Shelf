//! Multi-volume verification, volume-swap state machine, and safe game restoration.

pub mod extract;
pub mod saves;
pub mod source;
pub mod store_register;
pub mod target_resolver;
pub mod verify;

use crate::stores::RestorePostAction;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub use extract::restore_archive;
pub use source::{
    decode_base64, encode_base64, inspect_volume, list_archive_extras, read_archive_extra_bytes,
    SiblingOnlyVolumeProvider, VolumeProvider, VolumeSource,
};
pub use target_resolver::{
    free_bytes_for_path, is_path_writable, resolve_store_restore_targets,
    sanitize_install_dir_name, try_free_bytes_for_path, RestoreTargetCandidate,
    RestoreTargetSuggestion,
};
pub use verify::verify_archive;
pub(crate) use verify::parse_checksums_b3;

/// Configuration for verifying and restoring a ColdShelf archive back to an SSD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreJobOptions {
    pub volume_one_path: PathBuf,
    pub destination_dir: PathBuf,
    pub verify_extracted_files: bool,
    pub register_with_store: bool,
}

/// Summary produced after verifying an entire ColdShelf archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VerifyReport {
    pub archive_id: String,
    pub game_title: String,
    pub volume_count: u32,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub verified_chunks: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub verified_files: usize,
    pub stream_blake3_valid: bool,
}

/// Summary returned after successfully extracting, verifying, and registering a game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    pub archive_id: String,
    pub game_title: String,
    pub destination_dir: PathBuf,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub restored_files: usize,
    pub post_action: Option<RestorePostAction>,
}
