//! Local SQLite ColdShelf Catalog tracking archived shelf media, synced cloud ownership,
//! cached metadata, Print Studio designs, and Duplicate Hider exclusions.

mod activity;
mod dedup_repo;
mod emulators_repo;
mod game_actions_repo;
mod games;
mod metadata_repo;
mod personal;
mod print_designs;
mod saves_repo;
pub mod shelf_sync;
mod snapshot;

#[cfg(test)]
mod personal_tests;
#[cfg(test)]
mod tests;

pub use activity::{
    validate_and_normalize_tracking_config, LocalActivityTrackingConfig,
    LocalActivityTrackingStatus, ProcessTrackingMode, DEFAULT_ACTIVITY_MAX_GAP_SECONDS,
    DEFAULT_ACTIVITY_POLL_SECONDS, MAX_ADDITIONAL_EXECUTABLES, MAX_IGNORED_EXECUTABLES,
};
pub use saves_repo::VerifiedSaveLocation;
pub use snapshot::CatalogRehearsalSummary;
pub use shelf_sync::{
    delete_archive_from_storage_with_progress, delete_archive_from_storage_with_volumes,
    delete_shelf_archive_with_progress, delete_shelf_archive_with_volumes,
    reconcile_shelf_with_archive_folders, reconcile_shelf_with_mounted_volumes,
    DeleteShelfArchiveResult, ReconcileShelfResult,
};

use crate::error::Result;
use crate::model::{Platform, StoreKind, CURRENT_METADATA_SCHEMA_VERSION};
use rusqlite::{params, Connection};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Persistent SQLite catalog storing physical shelf archive records and cloud ownership caches.
pub struct ColdShelfCatalog {
    pub(crate) conn: Connection,
}

pub(crate) fn store_to_str(store: StoreKind) -> &'static str {
    store.as_str()
}

pub(crate) fn str_to_store(s: &str) -> StoreKind {
    StoreKind::from_str_lossy(s)
}

pub(crate) fn platform_to_str(p: Platform) -> &'static str {
    match p {
        Platform::Windows => "windows",
        Platform::Linux => "linux",
    }
}

pub(crate) fn str_to_platform(s: &str) -> Platform {
    if s == "linux" {
        Platform::Linux
    } else {
        Platform::Windows
    }
}

impl ColdShelfCatalog {
    /// Returns the default per-user SQLite catalog path (`<config_dir>/coldshelf/catalog.sqlite`).
    pub fn default_catalog_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("coldshelf").join("catalog.sqlite"))
    }

    /// Opens or creates the SQLite catalog database at `db_path`.
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)?;
        conn.busy_timeout(Duration::from_millis(5000))?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            CREATE TABLE IF NOT EXISTS shelf_archives (
                archive_id TEXT PRIMARY KEY,
                store TEXT NOT NULL,
                store_app_id TEXT NOT NULL,
                title TEXT NOT NULL,
                build_version TEXT NOT NULL,
                media_label TEXT NOT NULL,
                shelf_id TEXT,
                volume_count INTEGER NOT NULL,
                original_size_bytes INTEGER NOT NULL,
                compressed_size_bytes INTEGER NOT NULL,
                archive_path TEXT NOT NULL,
                archived_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS folder_archive_ids (
                archive_id TEXT PRIMARY KEY
            );
            CREATE TABLE IF NOT EXISTS archive_verification_history (
                archive_path TEXT NOT NULL,
                archive_id TEXT NOT NULL,
                verified_at TEXT NOT NULL,
                PRIMARY KEY (archive_path, archive_id)
            );
            CREATE TABLE IF NOT EXISTS offline_play_attestations (
                archive_path TEXT NOT NULL,
                archive_id TEXT NOT NULL,
                reported_at TEXT NOT NULL,
                PRIMARY KEY (archive_path, archive_id)
            );
            CREATE TABLE IF NOT EXISTS remembered_archive_locations (
                archive_id TEXT NOT NULL,
                archive_path TEXT NOT NULL,
                PRIMARY KEY (archive_id, archive_path)
            );
            CREATE TRIGGER IF NOT EXISTS delete_folder_archive_marker
            AFTER DELETE ON shelf_archives
            BEGIN
                DELETE FROM folder_archive_ids WHERE archive_id = OLD.archive_id;
            END;
            CREATE TABLE IF NOT EXISTS owned_games (
                store TEXT NOT NULL,
                store_app_id TEXT NOT NULL,
                title TEXT NOT NULL,
                platform TEXT NOT NULL,
                synced_at TEXT NOT NULL,
                PRIMARY KEY (store, store_app_id)
            );
            CREATE TABLE IF NOT EXISTS epic_launch_targets (
                store_app_id TEXT PRIMARY KEY,
                namespace TEXT NOT NULL,
                catalog_item_id TEXT NOT NULL,
                artifact_id TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS xbox_package_identities (
                store_app_id TEXT PRIMARY KEY,
                package_family_name TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS game_pass_catalog (
                store_app_id TEXT PRIMARY KEY,
                title TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS game_metadata (
                game_key TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                description TEXT,
                developer TEXT,
                publisher TEXT,
                franchise TEXT,
                release_year TEXT,
                genres_json TEXT NOT NULL,
                cover_path TEXT,
                hero_path TEXT,
                logo_path TEXT,
                icon_path TEXT,
                source TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS print_designs (
                design_id TEXT PRIMARY KEY,
                game_key TEXT NOT NULL,
                game_title TEXT NOT NULL,
                template_kind TEXT NOT NULL,
                design_json TEXT NOT NULL,
                pdf_path TEXT,
                preview_thumb_path TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS dedup_exclusions (
                game_key TEXT PRIMARY KEY,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS personal_games (
                game_key TEXT PRIMARY KEY,
                data_json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS personal_game_history (
                id INTEGER PRIMARY KEY,
                game_key TEXT NOT NULL,
                data_json TEXT NOT NULL,
                saved_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_personal_game_history_key ON personal_game_history(game_key, id);
            CREATE TABLE IF NOT EXISTS personal_group_snapshot (
                id INTEGER PRIMARY KEY CHECK(id = 1)
            );
            CREATE TABLE IF NOT EXISTS personal_group_membership (
                game_key TEXT PRIMARY KEY,
                members_json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS local_game_activity (
                game_key TEXT PRIMARY KEY,
                elapsed_millis INTEGER NOT NULL,
                last_played INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS local_activity_executables (
                game_key TEXT PRIMARY KEY,
                relative_path TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS verified_save_locations (
                game_key TEXT NOT NULL,
                path_key TEXT NOT NULL,
                path TEXT NOT NULL,
                verified_at TEXT NOT NULL,
                PRIMARY KEY (game_key, path_key)
            );
            CREATE TABLE IF NOT EXISTS emulator_game_configs (
                game_key TEXT PRIMARY KEY,
                config_json TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS game_launch_actions (
                game_key TEXT NOT NULL,
                action_id TEXT NOT NULL,
                sort_order INTEGER NOT NULL DEFAULT 0,
                action_json TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                PRIMARY KEY (game_key, action_id)
            );
            CREATE TABLE IF NOT EXISTS local_activity_configs (
                game_key TEXT PRIMARY KEY,
                config_json TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_game_launch_actions_game ON game_launch_actions(game_key, sort_order, action_id);
            CREATE INDEX IF NOT EXISTS idx_verified_save_locations_game ON verified_save_locations(game_key);
            CREATE INDEX IF NOT EXISTS idx_print_designs_updated ON print_designs(updated_at DESC);
            ",
        )?;
        // Backward-compatible schema upgrades
        let _ = conn.execute("ALTER TABLE shelf_archives ADD COLUMN vault_id TEXT", []);
        let _ = conn.execute("ALTER TABLE shelf_archives ADD COLUMN vault_label TEXT", []);
        let _ = conn.execute("ALTER TABLE game_metadata ADD COLUMN franchise TEXT", []);
        let _ = conn.execute("ALTER TABLE game_metadata ADD COLUMN canonical_id TEXT", []);
        let _ = conn.execute(
            "ALTER TABLE game_metadata ADD COLUMN match_confidence REAL",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE game_metadata ADD COLUMN schema_version INTEGER NOT NULL DEFAULT 1",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE game_metadata ADD COLUMN user_locked INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = conn.execute("ALTER TABLE game_metadata ADD COLUMN cover_aspect TEXT", []);
        let _ = conn.execute(
            "ALTER TABLE game_metadata ADD COLUMN cover_width INTEGER",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE game_metadata ADD COLUMN cover_height INTEGER",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE game_metadata ADD COLUMN gallery_assets_json TEXT NOT NULL DEFAULT '[]'",
            [],
        );
        // Invalidate stale unlocked metadata from older schema versions so mis-matched covers re-resolve cleanly.
        conn.execute(
            "DELETE FROM game_metadata WHERE user_locked = 0 AND schema_version < ?1",
            params![CURRENT_METADATA_SCHEMA_VERSION],
        )?;
        Ok(Self { conn })
    }
}
