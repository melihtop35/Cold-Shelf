//! ColdShelf Core preservation library (`coldshelf-core`).
//!
//! Decoupled from all GUI/Tauri dependencies so archives remain verifiable
//! and recoverable decades from now via `coldshelf-cli` or standard tools.

pub mod advisor;
pub mod archive;
pub mod error;
pub mod iso;
pub mod manifest;
pub mod model;
pub mod restore;
pub mod stores;

/// Semantic version of `coldshelf-core`.
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

pub use error::{ColdShelfError, Result};
pub use manifest::{ArchiveManifest, SPEC_VERSION};
pub use model::{
    ArchiveSummary, ChunkEntry, GameEntry, GameMetadata, MediaPreset, Platform, ProgressReporter,
    StoreKind, StoreManifestFormat, StoreManifestRef, VolumeInfo, MAX_CHUNK_BYTES,
};
