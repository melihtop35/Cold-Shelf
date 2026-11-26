//! Clean-room Amazon Games local owned library sync via `ProductDetails.sqlite` & `GameInstallInfo.sqlite`.

use crate::model::OwnedCloudGame;
use crate::stores::amazon::AmazonAdapter;
use std::path::PathBuf;

/// Collects owned Amazon Games titles from local Amazon Games SQLite caches without brittle web scraping.
pub fn collect_owned_games(custom_paths: &[PathBuf]) -> Vec<OwnedCloudGame> {
    AmazonAdapter::read_local_owned_catalog(custom_paths)
}
