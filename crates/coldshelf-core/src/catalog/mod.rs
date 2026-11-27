//! Local SQLite ColdShelf Catalog tracking archived shelf media and synced cloud ownership.

pub mod shelf_sync;

pub use shelf_sync::{
    delete_archive_from_storage_with_volumes, delete_shelf_archive_with_volumes,
    reconcile_shelf_with_mounted_volumes, DeleteShelfArchiveResult, ReconcileShelfResult,
};

use crate::error::Result;
use crate::model::{
    CatalogStats, CoverAspect, GameEntry, GameLibraryStatus, GameRichMetadata, MediaAssetOption,
    OwnedCloudGame, Platform, ShelfArchiveRecord, StoreKind, UnifiedGameEntry,
    CURRENT_METADATA_SCHEMA_VERSION,
};
use crate::print_studio::{BoxArtTemplate, SavedPrintDesign};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Persistent SQLite catalog storing physical shelf archive records and cloud ownership caches.
pub struct ColdShelfCatalog {
    conn: Connection,
}

fn store_to_str(store: StoreKind) -> &'static str {
    store.as_str()
}

fn str_to_store(s: &str) -> StoreKind {
    StoreKind::from_str_lossy(s)
}

fn platform_to_str(p: Platform) -> &'static str {
    match p {
        Platform::Windows => "windows",
        Platform::Linux => "linux",
    }
}

fn str_to_platform(s: &str) -> Platform {
    if s == "linux" {
        Platform::Linux
    } else {
        Platform::Windows
    }
}

fn row_to_shelf_archive(row: &rusqlite::Row<'_>) -> rusqlite::Result<ShelfArchiveRecord> {
    let store_s: String = row.get(1)?;
    let orig: i64 = row.get(8)?;
    let comp: i64 = row.get(9)?;
    let ts_s: String = row.get(11)?;
    let archived_at = DateTime::parse_from_rfc3339(&ts_s)
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now());
    Ok(ShelfArchiveRecord {
        archive_id: row.get(0)?,
        store: str_to_store(&store_s),
        store_app_id: row.get(2)?,
        title: row.get(3)?,
        build_version: row.get(4)?,
        media_label: row.get(5)?,
        shelf_id: row.get(6)?,
        volume_count: row.get(7)?,
        original_size_bytes: orig.max(0) as u64,
        compressed_size_bytes: comp.max(0) as u64,
        archive_path: row.get(10)?,
        archived_at,
        vault_id: row.get(12)?,
        vault_label: row.get(13)?,
    })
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
            CREATE TABLE IF NOT EXISTS owned_games (
                store TEXT NOT NULL,
                store_app_id TEXT NOT NULL,
                title TEXT NOT NULL,
                platform TEXT NOT NULL,
                synced_at TEXT NOT NULL,
                PRIMARY KEY (store, store_app_id)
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
            CREATE INDEX IF NOT EXISTS idx_print_designs_updated ON print_designs(updated_at DESC);
            ",
        )?;
        // Backward-compatible schema upgrades
        let _ = conn.execute("ALTER TABLE shelf_archives ADD COLUMN vault_id TEXT", []);
        let _ = conn.execute("ALTER TABLE shelf_archives ADD COLUMN vault_label TEXT", []);
        let _ = conn.execute("ALTER TABLE game_metadata ADD COLUMN franchise TEXT", []);
        let _ = conn.execute("ALTER TABLE game_metadata ADD COLUMN canonical_id TEXT", []);
        let _ = conn.execute("ALTER TABLE game_metadata ADD COLUMN match_confidence REAL", []);
        let _ = conn.execute(
            "ALTER TABLE game_metadata ADD COLUMN schema_version INTEGER NOT NULL DEFAULT 1",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE game_metadata ADD COLUMN user_locked INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = conn.execute("ALTER TABLE game_metadata ADD COLUMN cover_aspect TEXT", []);
        let _ = conn.execute("ALTER TABLE game_metadata ADD COLUMN cover_width INTEGER", []);
        let _ = conn.execute("ALTER TABLE game_metadata ADD COLUMN cover_height INTEGER", []);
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

    /// Inserts or updates a physical shelf archive record.
    pub fn upsert_shelf_archive(&self, record: &ShelfArchiveRecord) -> Result<()> {
        self.conn.execute(
            "INSERT INTO shelf_archives (
                archive_id, store, store_app_id, title, build_version, media_label,
                shelf_id, volume_count, original_size_bytes, compressed_size_bytes,
                archive_path, archived_at, vault_id, vault_label
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(archive_id) DO UPDATE SET
                media_label = excluded.media_label,
                shelf_id = excluded.shelf_id,
                archive_path = excluded.archive_path,
                archived_at = excluded.archived_at,
                vault_id = excluded.vault_id,
                vault_label = excluded.vault_label",
            params![
                record.archive_id,
                store_to_str(record.store),
                record.store_app_id,
                record.title,
                record.build_version,
                record.media_label,
                record.shelf_id,
                record.volume_count,
                record.original_size_bytes as i64,
                record.compressed_size_bytes as i64,
                record.archive_path,
                record.archived_at.to_rfc3339(),
                record.vault_id,
                record.vault_label,
            ],
        )?;
        Ok(())
    }

    /// Lists all archived games stored in the catalog.
    pub fn list_shelf_archives(&self) -> Result<Vec<ShelfArchiveRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT archive_id, store, store_app_id, title, build_version, media_label,
                    shelf_id, volume_count, original_size_bytes, compressed_size_bytes,
                    archive_path, archived_at, vault_id, vault_label
             FROM shelf_archives ORDER BY archived_at DESC",
        )?;
        let rows = stmt.query_map([], row_to_shelf_archive)?;

        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    /// Retrieves a single archived shelf record by `archive_id`.
    pub fn get_shelf_archive(&self, archive_id: &str) -> Result<Option<ShelfArchiveRecord>> {
        let row = self
            .conn
            .query_row(
                "SELECT archive_id, store, store_app_id, title, build_version, media_label,
                        shelf_id, volume_count, original_size_bytes, compressed_size_bytes,
                        archive_path, archived_at, vault_id, vault_label
                 FROM shelf_archives WHERE archive_id = ?1",
                params![archive_id],
                row_to_shelf_archive,
            )
            .optional()?;
        Ok(row)
    }

    /// Removes a single archive record from the physical shelf catalog by `archive_id`.
    pub fn delete_shelf_archive(&self, archive_id: &str) -> Result<bool> {
        let removed = self.conn.execute(
            "DELETE FROM shelf_archives WHERE archive_id = ?1",
            params![archive_id],
        )?;
        Ok(removed > 0)
    }

    /// Removes multiple archive records in a single SQLite transaction.
    pub fn delete_shelf_archives_by_ids(&self, archive_ids: &[String]) -> Result<usize> {
        if archive_ids.is_empty() {
            return Ok(0);
        }
        self.conn.execute_batch("BEGIN IMMEDIATE TRANSACTION")?;
        let mut total_removed = 0usize;
        let run: Result<()> = (|| {
            let mut stmt = self
                .conn
                .prepare("DELETE FROM shelf_archives WHERE archive_id = ?1")?;
            for id in archive_ids {
                total_removed += stmt.execute(params![id])?;
            }
            Ok(())
        })();
        match run {
            Ok(()) => {
                self.conn.execute_batch("COMMIT")?;
                Ok(total_removed)
            }
            Err(err) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                Err(err)
            }
        }
    }

    /// Removes any shelf records whose `archive_path` matches `archive_path` (normalized across separators/case).
    pub fn delete_shelf_archives_by_path(&self, archive_path: &str) -> Result<Vec<String>> {
        let target = shelf_sync::normalize_path_cmp(Path::new(archive_path));
        let matching_ids: Vec<String> = self
            .list_shelf_archives()?
            .into_iter()
            .filter(|rec| shelf_sync::normalize_path_cmp(Path::new(&rec.archive_path)) == target)
            .map(|rec| rec.archive_id)
            .collect();
        self.delete_shelf_archives_by_ids(&matching_ids)?;
        Ok(matching_ids)
    }

    /// Replaces cached owned titles for a specific store account.
    pub fn replace_owned_games(&mut self, store: StoreKind, games: &[OwnedCloudGame]) -> Result<()> {
        let tx = self.conn.transaction()?;
        let store_key = store_to_str(store);
        tx.execute("DELETE FROM owned_games WHERE store = ?1", params![store_key])?;
        let now = Utc::now().to_rfc3339();
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO owned_games (store, store_app_id, title, platform, synced_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for g in games {
                stmt.execute(params![
                    store_key,
                    g.store_app_id,
                    g.title,
                    platform_to_str(g.platform),
                    now
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Removes all cached owned titles for `store` (e.g., on account unlink).
    pub fn clear_owned_games(&self, store: StoreKind) -> Result<()> {
        self.conn.execute(
            "DELETE FROM owned_games WHERE store = ?1",
            params![store_to_str(store)],
        )?;
        Ok(())
    }

    /// Persists a user "Split / Not a Duplicate" exclusion override for `game_key`.
    pub fn add_dedup_exclusion(&self, game_key: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO dedup_exclusions (game_key, created_at) VALUES (?1, ?2)",
            params![game_key.trim(), Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    /// Lists all persisted Duplicate Hider exclusion keys sorted deterministically.
    pub fn list_dedup_exclusions(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT game_key FROM dedup_exclusions ORDER BY game_key ASC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    /// Clears all persisted Duplicate Hider exclusion overrides and returns the removed row count.
    pub fn clear_dedup_exclusions(&self) -> Result<usize> {
        let removed = self.conn.execute("DELETE FROM dedup_exclusions", [])?;
        Ok(removed)
    }

    /// Lists all cached cloud-owned titles across linked stores.
    pub fn list_owned_games(&self) -> Result<Vec<OwnedCloudGame>> {
        let mut stmt = self
            .conn
            .prepare("SELECT store, store_app_id, title, platform FROM owned_games")?;
        let rows = stmt.query_map([], |row| {
            let store_s: String = row.get(0)?;
            let plat_s: String = row.get(3)?;
            Ok(OwnedCloudGame {
                store: str_to_store(&store_s),
                store_app_id: row.get(1)?,
                title: row.get(2)?,
                platform: str_to_platform(&plat_s),
            })
        })?;

        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    /// Inserts or updates cached rich metadata and local artwork paths for a game key.
    /// Respects `user_locked` rows so background sync never overwrites manual Fix Match locks.
    pub fn upsert_game_metadata(&self, meta: &GameRichMetadata) -> Result<()> {
        if !meta.user_locked {
            let locked: Option<i64> = self
                .conn
                .query_row(
                    "SELECT user_locked FROM game_metadata WHERE game_key = ?1",
                    params![meta.game_key],
                    |r| r.get(0),
                )
                .optional()?;
            if locked == Some(1) {
                return Ok(());
            }
        }

        let genres_json =
            serde_json::to_string(&meta.genres).unwrap_or_else(|_| "[]".to_owned());
        let gallery_assets_json =
            serde_json::to_string(&meta.gallery_assets).unwrap_or_else(|_| "[]".to_owned());
        let schema_version = if meta.schema_version == 0 {
            CURRENT_METADATA_SCHEMA_VERSION
        } else {
            meta.schema_version
        };
        let user_locked_int: i64 = if meta.user_locked { 1 } else { 0 };

        self.conn.execute(
            "INSERT INTO game_metadata (
                game_key, title, description, developer, publisher, franchise, canonical_id, release_year,
                genres_json, cover_path, cover_aspect, cover_width, cover_height,
                hero_path, logo_path, icon_path, gallery_assets_json, source,
                match_confidence, schema_version, user_locked, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)
             ON CONFLICT(game_key) DO UPDATE SET
                title = excluded.title,
                description = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version THEN excluded.description
                    ELSE COALESCE(excluded.description, game_metadata.description)
                END,
                developer = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version THEN excluded.developer
                    ELSE COALESCE(excluded.developer, game_metadata.developer)
                END,
                publisher = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version THEN excluded.publisher
                    ELSE COALESCE(excluded.publisher, game_metadata.publisher)
                END,
                franchise = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version THEN excluded.franchise
                    ELSE COALESCE(excluded.franchise, game_metadata.franchise)
                END,
                canonical_id = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version THEN excluded.canonical_id
                    ELSE COALESCE(excluded.canonical_id, game_metadata.canonical_id)
                END,
                release_year = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version THEN excluded.release_year
                    ELSE COALESCE(excluded.release_year, game_metadata.release_year)
                END,
                genres_json = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version THEN excluded.genres_json
                    WHEN excluded.genres_json != '[]' THEN excluded.genres_json
                    ELSE game_metadata.genres_json
                END,
                cover_path = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version THEN excluded.cover_path
                    ELSE COALESCE(excluded.cover_path, game_metadata.cover_path)
                END,
                cover_aspect = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version THEN excluded.cover_aspect
                    ELSE COALESCE(excluded.cover_aspect, game_metadata.cover_aspect)
                END,
                cover_width = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version THEN excluded.cover_width
                    ELSE COALESCE(excluded.cover_width, game_metadata.cover_width)
                END,
                cover_height = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version THEN excluded.cover_height
                    ELSE COALESCE(excluded.cover_height, game_metadata.cover_height)
                END,
                hero_path = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version THEN excluded.hero_path
                    ELSE COALESCE(excluded.hero_path, game_metadata.hero_path)
                END,
                logo_path = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version THEN excluded.logo_path
                    ELSE COALESCE(excluded.logo_path, game_metadata.logo_path)
                END,
                icon_path = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version THEN excluded.icon_path
                    ELSE COALESCE(excluded.icon_path, game_metadata.icon_path)
                END,
                gallery_assets_json = CASE
                    WHEN excluded.gallery_assets_json != '[]' THEN excluded.gallery_assets_json
                    ELSE game_metadata.gallery_assets_json
                END,
                source = excluded.source,
                match_confidence = excluded.match_confidence,
                schema_version = excluded.schema_version,
                user_locked = excluded.user_locked,
                updated_at = excluded.updated_at",
            params![
                meta.game_key,
                meta.title,
                meta.description,
                meta.developer,
                meta.publisher,
                meta.franchise,
                meta.canonical_id,
                meta.release_year,
                genres_json,
                meta.cover_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                meta.cover_aspect.map(|a| a.as_str().to_owned()),
                meta.cover_width.map(i64::from),
                meta.cover_height.map(i64::from),
                meta.hero_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                meta.logo_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                meta.icon_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                gallery_assets_json,
                meta.source,
                meta.match_confidence,
                schema_version,
                user_locked_int,
                meta.updated_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    fn row_to_game_metadata(row: &rusqlite::Row<'_>) -> rusqlite::Result<GameRichMetadata> {
        let genres_raw: String = row.get(8)?;
        let genres: Vec<String> = serde_json::from_str(&genres_raw).unwrap_or_default();
        let cover_s: Option<String> = row.get(9)?;
        let cover_aspect_s: Option<String> = row.get(10)?;
        let cover_width: Option<u32> = row.get::<_, Option<i64>>(11)?.and_then(|v| u32::try_from(v).ok());
        let cover_height: Option<u32> = row.get::<_, Option<i64>>(12)?.and_then(|v| u32::try_from(v).ok());
        let hero_s: Option<String> = row.get(13)?;
        let logo_s: Option<String> = row.get(14)?;
        let icon_s: Option<String> = row.get(15)?;
        let gallery_raw: Option<String> = row.get(16)?;
        let gallery_assets: Vec<MediaAssetOption> = gallery_raw
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        let match_confidence: Option<f64> = row.get(18)?;
        let schema_version: u32 = row.get::<_, Option<u32>>(19)?.unwrap_or(1);
        let user_locked: bool = row.get::<_, Option<i64>>(20)?.unwrap_or(0) != 0;
        let ts_s: String = row.get(21)?;
        let updated_at = DateTime::parse_from_rfc3339(&ts_s)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());

        Ok(GameRichMetadata {
            game_key: row.get(0)?,
            title: row.get(1)?,
            description: row.get(2)?,
            developer: row.get(3)?,
            publisher: row.get(4)?,
            franchise: row.get(5)?,
            canonical_id: row.get(6)?,
            release_year: row.get(7)?,
            genres,
            cover_path: cover_s.map(PathBuf::from),
            cover_aspect: cover_aspect_s.as_deref().and_then(CoverAspect::from_str_opt),
            cover_width,
            cover_height,
            hero_path: hero_s.map(PathBuf::from),
            logo_path: logo_s.map(PathBuf::from),
            icon_path: icon_s.map(PathBuf::from),
            gallery_assets,
            source: row.get(17)?,
            match_confidence,
            user_locked,
            schema_version,
            updated_at,
        })
    }

    /// Reads cached rich metadata for a single `{store}:{store_app_id}` key.
    pub fn get_game_metadata(&self, game_key: &str) -> Result<Option<GameRichMetadata>> {
        let mut stmt = self.conn.prepare(
            "SELECT game_key, title, description, developer, publisher, franchise, canonical_id, release_year,
                    genres_json, cover_path, cover_aspect, cover_width, cover_height,
                    hero_path, logo_path, icon_path, gallery_assets_json, source,
                    match_confidence, schema_version, user_locked, updated_at
             FROM game_metadata WHERE game_key = ?1",
        )?;
        let item = stmt
            .query_row(params![game_key], Self::row_to_game_metadata)
            .optional()?;
        Ok(item)
    }

    /// Loads all cached rich metadata keyed by `{store}:{store_app_id}`.
    pub fn list_all_game_metadata(&self) -> Result<HashMap<String, GameRichMetadata>> {
        let mut stmt = self.conn.prepare(
            "SELECT game_key, title, description, developer, publisher, franchise, canonical_id, release_year,
                    genres_json, cover_path, cover_aspect, cover_width, cover_height,
                    hero_path, logo_path, icon_path, gallery_assets_json, source,
                    match_confidence, schema_version, user_locked, updated_at
             FROM game_metadata",
        )?;
        let rows = stmt.query_map([], Self::row_to_game_metadata)?;
        let mut map = HashMap::new();
        for r in rows {
            let item = r?;
            map.insert(item.game_key.clone(), item);
        }
        Ok(map)
    }

    /// Merges locally installed games, physical shelf archives, and linked cloud ownership
    /// into a single unified 3-state library list.
    pub fn build_unified_library(&self, installed: &[GameEntry]) -> Result<Vec<UnifiedGameEntry>> {
        let archives = self.list_shelf_archives()?;
        let owned = self.list_owned_games()?;
        let metadata_map = self.list_all_game_metadata()?;

        let mut map: BTreeMap<(String, String), UnifiedGameEntry> = BTreeMap::new();

        for g in installed {
            let key = (store_to_str(g.store).to_owned(), g.store_app_id.clone());
            map.insert(
                key,
                UnifiedGameEntry {
                    title: g.title.clone(),
                    store: g.store,
                    store_app_id: g.store_app_id.clone(),
                    build_version: g.build_version.clone(),
                    install_path: Some(g.install_path.clone()),
                    install_dir_name: Some(g.install_dir_name.clone()),
                    executable_rel_path: g.executable_rel_path.clone(),
                    size_bytes: g.size_bytes,
                    platform: g.platform,
                    status: GameLibraryStatus {
                        installed: true,
                        archived_on_shelf: false,
                        owned_cloud_only: false,
                    },
                    shelf_archives: Vec::new(),
                    installed_game: Some(g.clone()),
                    metadata: None,
                    archival_blocked_reason: if g.store == StoreKind::Playstation {
                        Some("catalog_only_store".to_owned())
                    } else if g.store == StoreKind::Xbox
                        && crate::stores::xbox::is_xbox_install_protected(&g.install_path)
                    {
                        Some("protected_xbox_package".to_owned())
                    } else {
                        None
                    },
                },
            );
        }

        for arch in archives {
            let key = (store_to_str(arch.store).to_owned(), arch.store_app_id.clone());
            let entry = map.entry(key).or_insert_with(|| UnifiedGameEntry {
                title: arch.title.clone(),
                store: arch.store,
                store_app_id: arch.store_app_id.clone(),
                build_version: arch.build_version.clone(),
                install_path: None,
                install_dir_name: None,
                executable_rel_path: None,
                size_bytes: arch.original_size_bytes,
                platform: Platform::current(),
                status: GameLibraryStatus {
                    installed: false,
                    archived_on_shelf: true,
                    owned_cloud_only: false,
                },
                shelf_archives: Vec::new(),
                installed_game: None,
                metadata: None,
                archival_blocked_reason: if arch.store == StoreKind::Playstation {
                    Some("catalog_only_store".to_owned())
                } else {
                    None
                },
            });
            entry.status.archived_on_shelf = true;
            entry.shelf_archives.push(arch);
        }

        for cloud in owned {
            let key = (store_to_str(cloud.store).to_owned(), cloud.store_app_id.clone());
            let store_val = cloud.store;
            map.entry(key).or_insert_with(|| UnifiedGameEntry {
                title: cloud.title,
                store: store_val,
                store_app_id: cloud.store_app_id,
                build_version: "cloud".to_owned(),
                install_path: None,
                install_dir_name: None,
                executable_rel_path: None,
                size_bytes: 0,
                platform: cloud.platform,
                status: GameLibraryStatus {
                    installed: false,
                    archived_on_shelf: false,
                    owned_cloud_only: true,
                },
                shelf_archives: Vec::new(),
                installed_game: None,
                metadata: None,
                archival_blocked_reason: if store_val == StoreKind::Playstation {
                    Some("catalog_only_store".to_owned())
                } else {
                    None
                },
            });
        }

        let mut list: Vec<UnifiedGameEntry> = map
            .into_values()
            .map(|mut entry| {
                let meta_key = format!("{}:{}", store_to_str(entry.store), entry.store_app_id);
                entry.metadata = metadata_map.get(&meta_key).cloned();
                entry
            })
            .collect();
        list.sort_by_key(|e| e.title.to_lowercase());
        Ok(list)
    }

    /// Aggregates Collector & Preservation Hero Strip telemetry across all archived shelf items.
    pub fn compute_catalog_stats(&self) -> Result<CatalogStats> {
        let archives = self.list_shelf_archives()?;
        let archived_count = archives.len();
        let mut total_original_bytes = 0u64;
        let mut total_compressed_bytes = 0u64;
        let mut verified_or_parity_count = 0usize;

        for rec in &archives {
            total_original_bytes = total_original_bytes.saturating_add(rec.original_size_bytes);
            total_compressed_bytes =
                total_compressed_bytes.saturating_add(rec.compressed_size_bytes);

            let p = Path::new(&rec.archive_path);
            let is_protected_or_verified = p.join(".coldshelf/parity/parity_meta.json").is_file()
                || p.join(".coldshelf/checksums.b3").is_file()
                || p.is_file();
            if is_protected_or_verified {
                verified_or_parity_count += 1;
            }
        }

        let total_saved_bytes = total_original_bytes.saturating_sub(total_compressed_bytes);
        let health_pct = (verified_or_parity_count * 100)
            .checked_div(archived_count)
            .unwrap_or(100)
            .min(100) as u8;

        Ok(CatalogStats {
            archived_count,
            total_original_bytes,
            total_compressed_bytes,
            total_saved_bytes,
            verified_or_parity_count,
            health_pct,
        })
    }

    /// Inserts or updates a Print Studio design entry in SQLite.
    pub fn upsert_print_design(&self, design: &SavedPrintDesign) -> Result<()> {
        self.conn.execute(
            "INSERT INTO print_designs (
                design_id, game_key, game_title, template_kind, design_json,
                pdf_path, preview_thumb_path, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(design_id) DO UPDATE SET
                game_key = excluded.game_key,
                game_title = excluded.game_title,
                template_kind = excluded.template_kind,
                design_json = excluded.design_json,
                pdf_path = COALESCE(excluded.pdf_path, print_designs.pdf_path),
                preview_thumb_path = COALESCE(excluded.preview_thumb_path, print_designs.preview_thumb_path),
                updated_at = excluded.updated_at",
            params![
                design.design_id,
                design.game_key,
                design.game_title,
                design.template_kind.as_str(),
                design.design_json,
                design
                    .pdf_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                design
                    .preview_thumb_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                design.created_at.to_rfc3339(),
                design.updated_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    fn row_to_print_design(row: &rusqlite::Row<'_>) -> rusqlite::Result<SavedPrintDesign> {
        let tpl_s: String = row.get(3)?;
        let pdf_s: Option<String> = row.get(5)?;
        let thumb_s: Option<String> = row.get(6)?;
        let created_s: String = row.get(7)?;
        let updated_s: String = row.get(8)?;
        Ok(SavedPrintDesign {
            design_id: row.get(0)?,
            game_key: row.get(1)?,
            game_title: row.get(2)?,
            template_kind: BoxArtTemplate::from_str_slug(&tpl_s),
            design_json: row.get(4)?,
            pdf_path: pdf_s.map(PathBuf::from),
            preview_thumb_path: thumb_s.map(PathBuf::from),
            created_at: DateTime::parse_from_rfc3339(&created_s)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now()),
            updated_at: DateTime::parse_from_rfc3339(&updated_s)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now()),
        })
    }

    /// Lists all saved Print Studio designs ordered by most recently updated.
    pub fn list_print_designs(&self) -> Result<Vec<SavedPrintDesign>> {
        let mut stmt = self.conn.prepare(
            "SELECT design_id, game_key, game_title, template_kind, design_json,
                    pdf_path, preview_thumb_path, created_at, updated_at
             FROM print_designs ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], Self::row_to_print_design)?;
        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    /// Reads one saved Print Studio design by `design_id`.
    pub fn get_print_design(&self, design_id: &str) -> Result<Option<SavedPrintDesign>> {
        let mut stmt = self.conn.prepare(
            "SELECT design_id, game_key, game_title, template_kind, design_json,
                    pdf_path, preview_thumb_path, created_at, updated_at
             FROM print_designs WHERE design_id = ?1",
        )?;
        let item = stmt
            .query_row(params![design_id], Self::row_to_print_design)
            .optional()?;
        Ok(item)
    }

    /// Deletes a saved Print Studio design record by `design_id`.
    pub fn delete_print_design(&self, design_id: &str) -> Result<bool> {
        let affected = self.conn.execute(
            "DELETE FROM print_designs WHERE design_id = ?1",
            params![design_id],
        )?;
        Ok(affected > 0)
    }

    /// Computes the next available sequential archival catalog number (e.g. `#001`, `#002`).
    pub fn next_catalog_number(&self) -> Result<String> {
        let archives_count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM shelf_archives", [], |r| r.get(0))?;
        let designs_count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM print_designs", [], |r| r.get(0))?;
        let next = archives_count.max(designs_count).max(0) + 1;
        Ok(format!("#{next:03}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::tempdir;

    #[test]
    fn merges_installed_archived_and_cloud_only_states() {
        let dir = tempdir().unwrap();
        let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();

        let installed = vec![
            GameEntry {
                title: "Portal 2".to_owned(),
                store: StoreKind::Steam,
                store_app_id: "620".to_owned(),
                build_version: "142".to_owned(),
                install_path: PathBuf::from("C:/Steam/Portal 2"),
                install_dir_name: "Portal 2".to_owned(),
                executable_rel_path: Some("portal2.exe".to_owned()),
                size_bytes: 10_000,
                platform: Platform::Windows,
            },
            GameEntry {
                title: "Dead Cells".to_owned(),
                store: StoreKind::Steam,
                store_app_id: "588650".to_owned(),
                build_version: "99".to_owned(),
                install_path: PathBuf::from("C:/Steam/Dead Cells"),
                install_dir_name: "Dead Cells".to_owned(),
                executable_rel_path: None,
                size_bytes: 20_000,
                platform: Platform::Windows,
            },
        ];

        catalog
            .upsert_shelf_archive(&ShelfArchiveRecord {
                archive_id: "arch-1".to_owned(),
                store: StoreKind::Steam,
                store_app_id: "588650".to_owned(),
                title: "Dead Cells".to_owned(),
                build_version: "99".to_owned(),
                media_label: "USB-64GB".to_owned(),
                shelf_id: Some("SHELF-A1".to_owned()),
                volume_count: 1,
                original_size_bytes: 20_000,
                compressed_size_bytes: 12_000,
                archive_path: "E:\\dead-cells".to_owned(),
                archived_at: Utc::now(),
                vault_id: Some("vault-a1".to_owned()),
                vault_label: Some("Vault #01".to_owned()),
            })
            .unwrap();

        catalog
            .upsert_shelf_archive(&ShelfArchiveRecord {
                archive_id: "arch-2".to_owned(),
                store: StoreKind::Gog,
                store_app_id: "999".to_owned(),
                title: "Hollow Knight".to_owned(),
                build_version: "1.5".to_owned(),
                media_label: "DVD-5".to_owned(),
                shelf_id: None,
                volume_count: 2,
                original_size_bytes: 7_000_000,
                compressed_size_bytes: 4_000_000,
                archive_path: "D:\\hollow-knight".to_owned(),
                archived_at: Utc::now(),
                vault_id: None,
                vault_label: None,
            })
            .unwrap();

        catalog
            .replace_owned_games(
                StoreKind::Steam,
                &[
                    OwnedCloudGame {
                        store: StoreKind::Steam,
                        store_app_id: "620".to_owned(),
                        title: "Portal 2".to_owned(),
                        platform: Platform::Windows,
                    },
                    OwnedCloudGame {
                        store: StoreKind::Steam,
                        store_app_id: "400".to_owned(),
                        title: "Portal".to_owned(),
                        platform: Platform::Windows,
                    },
                ],
            )
            .unwrap();

        let unified = catalog.build_unified_library(&installed).unwrap();
        assert_eq!(unified.len(), 4);

        let dead_cells = unified.iter().find(|g| g.title == "Dead Cells").unwrap();
        assert!(dead_cells.status.installed && dead_cells.status.archived_on_shelf);
        assert!(!dead_cells.status.owned_cloud_only);

        let hollow = unified.iter().find(|g| g.title == "Hollow Knight").unwrap();
        assert!(!hollow.status.installed && hollow.status.archived_on_shelf);

        let portal = unified.iter().find(|g| g.title == "Portal").unwrap();
        assert!(!portal.status.installed && !portal.status.archived_on_shelf);
        assert!(portal.status.owned_cloud_only);

        let stats = catalog.compute_catalog_stats().unwrap();
        assert_eq!(stats.archived_count, 2);
        assert_eq!(stats.total_original_bytes, 7_020_000);
        assert_eq!(stats.total_compressed_bytes, 4_012_000);
        assert_eq!(stats.total_saved_bytes, 3_008_000);
    }

    #[test]
    fn persists_rich_metadata_and_attaches_to_unified_library() {
        let dir = tempdir().unwrap();
        let catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();

        let meta = GameRichMetadata {
            game_key: "steam:620".to_owned(),
            title: "Portal 2".to_owned(),
            description: Some("First-person puzzle classic".to_owned()),
            developer: Some("Valve".to_owned()),
            publisher: Some("Valve".to_owned()),
            franchise: Some("Portal".to_owned()),
            canonical_id: None,
            release_year: Some("2011".to_owned()),
            genres: vec!["Action".to_owned(), "Puzzle".to_owned()],
            cover_path: Some(PathBuf::from("cache/cover.jpg")),
            cover_aspect: Some(CoverAspect::Portrait),
            cover_width: Some(600),
            cover_height: Some(900),
            hero_path: Some(PathBuf::from("cache/hero.jpg")),
            logo_path: Some(PathBuf::from("cache/logo.png")),
            icon_path: None,
            gallery_assets: vec![MediaAssetOption {
                id: "steam-ss-1".to_owned(),
                kind: crate::model::MediaAssetKind::Screenshot,
                provider: "steam".to_owned(),
                label: "Screenshot 1".to_owned(),
                url: Some("https://cdn.example/ss1.jpg".to_owned()),
                local_path: None,
                width: Some(1920),
                height: Some(1080),
            }],
            source: "steam_keyless".to_owned(),
            match_confidence: Some(1.0),
            user_locked: false,
            schema_version: CURRENT_METADATA_SCHEMA_VERSION,
            updated_at: Utc::now(),
        };
        catalog.upsert_game_metadata(&meta).unwrap();

        let fetched = catalog.get_game_metadata("steam:620").unwrap().unwrap();
        assert_eq!(fetched.developer.as_deref(), Some("Valve"));
        assert_eq!(fetched.genres, vec!["Action", "Puzzle"]);
        assert_eq!(fetched.gallery_assets.len(), 1);
        assert_eq!(fetched.gallery_assets[0].id, "steam-ss-1");

        let installed = vec![GameEntry {
            title: "Portal 2".to_owned(),
            store: StoreKind::Steam,
            store_app_id: "620".to_owned(),
            build_version: "142".to_owned(),
            install_path: PathBuf::from("C:/Steam/Portal 2"),
            install_dir_name: "Portal 2".to_owned(),
            executable_rel_path: None,
            size_bytes: 10_000,
            platform: Platform::Windows,
        }];
        let unified = catalog.build_unified_library(&installed).unwrap();
        let p2 = unified.first().unwrap();
        assert_eq!(
            p2.metadata.as_ref().and_then(|m| m.release_year.as_deref()),
            Some("2011")
        );
    }

    #[test]
    fn print_designs_crud_and_catalog_numbering_in_tempdir() {
        let dir = tempdir().unwrap();
        let catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();

        assert_eq!(catalog.next_catalog_number().unwrap(), "#001");

        let now = Utc::now();
        let record = SavedPrintDesign {
            design_id: "design-1".to_owned(),
            game_key: "steam:620".to_owned(),
            game_title: "Portal 2".to_owned(),
            template_kind: BoxArtTemplate::BlurayCase,
            design_json: r#"{"title":"Portal 2"}"#.to_owned(),
            pdf_path: Some(dir.path().join("ColdShelf_001_Portal_2_Bluray_A4.pdf")),
            preview_thumb_path: None,
            created_at: now,
            updated_at: now,
        };
        catalog.upsert_print_design(&record).unwrap();
        assert_eq!(catalog.next_catalog_number().unwrap(), "#002");

        let fetched = catalog.get_print_design("design-1").unwrap().unwrap();
        assert_eq!(fetched.game_title, "Portal 2");
        assert_eq!(fetched.template_kind, BoxArtTemplate::BlurayCase);

        let list = catalog.list_print_designs().unwrap();
        assert_eq!(list.len(), 1);

        assert!(catalog.delete_print_design("design-1").unwrap());
        assert!(catalog.list_print_designs().unwrap().is_empty());
    }

    #[test]
    fn enables_wal_mode_and_invalidates_stale_unlocked_metadata_schema() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("catalog.sqlite");
        {
            let catalog = ColdShelfCatalog::open(&db_path).unwrap();
            let mode: String = catalog
                .conn
                .query_row("PRAGMA journal_mode", [], |r| r.get(0))
                .unwrap();
            assert_eq!(mode.to_ascii_lowercase(), "wal");

            // Insert a v1 unlocked record and a v1 user_locked record.
            catalog
                .upsert_game_metadata(&GameRichMetadata {
                    game_key: "epic:stale".to_owned(),
                    title: "Stale Game".to_owned(),
                    description: None,
                    developer: None,
                    publisher: None,
                    franchise: None,
                    canonical_id: None,
                    release_year: None,
                    genres: vec![],
                    cover_path: Some(PathBuf::from("stale/cover.jpg")),
                    cover_aspect: None,
                    cover_width: None,
                    cover_height: None,
                    hero_path: None,
                    logo_path: None,
                    icon_path: None,
                    gallery_assets: vec![],
                    source: "steam_keyless".to_owned(),
                    match_confidence: Some(0.4),
                    user_locked: false,
                    schema_version: 1,
                    updated_at: Utc::now(),
                })
                .unwrap();
            catalog
                .upsert_game_metadata(&GameRichMetadata {
                    game_key: "epic:locked".to_owned(),
                    title: "Locked Game".to_owned(),
                    description: None,
                    developer: None,
                    publisher: None,
                    franchise: None,
                    canonical_id: None,
                    release_year: None,
                    genres: vec![],
                    cover_path: Some(PathBuf::from("locked/cover.jpg")),
                    cover_aspect: Some(CoverAspect::Portrait),
                    cover_width: Some(600),
                    cover_height: Some(900),
                    hero_path: None,
                    logo_path: None,
                    icon_path: None,
                    gallery_assets: vec![],
                    source: "user_locked:steam".to_owned(),
                    match_confidence: Some(1.0),
                    user_locked: true,
                    schema_version: 1,
                    updated_at: Utc::now(),
                })
                .unwrap();
        }

        // Reopen triggers schema_version < CURRENT_METADATA_SCHEMA_VERSION invalidation.
        let reopened = ColdShelfCatalog::open(&db_path).unwrap();
        assert!(reopened.get_game_metadata("epic:stale").unwrap().is_none());
        let locked = reopened
            .get_game_metadata("epic:locked")
            .unwrap()
            .expect("user_locked metadata must survive schema bump");
        assert!(locked.user_locked);
    }

    #[test]
    fn persists_and_clears_dedup_exclusions_in_tempdir() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("catalog.sqlite");
        let catalog = ColdShelfCatalog::open(&db_path).unwrap();

        assert!(catalog.list_dedup_exclusions().unwrap().is_empty());
        catalog.add_dedup_exclusion("epic:delta-horizon").unwrap();
        catalog.add_dedup_exclusion("gog:123456").unwrap();

        let listed = catalog.list_dedup_exclusions().unwrap();
        assert_eq!(
            listed,
            vec!["epic:delta-horizon".to_owned(), "gog:123456".to_owned()]
        );

        let cleared = catalog.clear_dedup_exclusions().unwrap();
        assert_eq!(cleared, 2);
        assert!(catalog.list_dedup_exclusions().unwrap().is_empty());
    }
}
