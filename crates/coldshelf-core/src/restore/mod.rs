//! Multi-volume verification, volume-swap state machine, and safe game restoration.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Configuration for verifying and restoring a ColdShelf archive back to an SSD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreJobOptions {
    pub volume_one_path: PathBuf,
    pub destination_dir: PathBuf,
    pub verify_extracted_files: bool,
}
