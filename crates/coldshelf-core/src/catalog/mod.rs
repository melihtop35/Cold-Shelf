//! Local SQLite ColdShelf Catalog tracking archived shelf media and synced cloud ownership.

use crate::error::Result;
use crate::model::{
    CatalogStats, GameEntry, GameLibraryStatus, OwnedCloudGame, Platform, ShelfArchiveRecord,
    StoreKind, UnifiedGameEntry,
};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Persistent SQLite catalog storing physical shelf archive records and cloud ownership caches.
pub struct ColdShelfCatalog {
    conn: Connection,
}

fn store_to_str(store: StoreKind) -> &'static str {
    match store {
        StoreKind::Steam => "steam",
        StoreKind::Gog => "gog",
        StoreKind::Epic => "epic",
        StoreKind::Amazon => "amazon",
        StoreKind::Manual => "manual",
    }
}

fn str_to_store(s: &str) -> StoreKind {
    match s {
        "steam" => StoreKind::Steam,
        "gog" => StoreKind::Gog,
        "epic" => StoreKind::Epic,
        "amazon" => StoreKind::Amazon,
        _ => StoreKind::Manual,
    }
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

impl ColdShelfCatalog {
    /// Opens or creates the SQLite catalog database at `db_path`.
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "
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
            ",
        )?;
        // Backward-compatible schema upgrade for Phase 2.6 Multi-Game Vault columns
        let _ = conn.execute("ALTER TABLE shelf_archives ADD COLUMN vault_id TEXT", []);
        let _ = conn.execute("ALTER TABLE shelf_archives ADD COLUMN vault_label TEXT", []);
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
        let rows = stmt.query_map([], |row| {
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
        })?;

        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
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

    /// Merges locally installed games, physical shelf archives, and linked cloud ownership
    /// into a single unified 3-state library list.
    pub fn build_unified_library(&self, installed: &[GameEntry]) -> Result<Vec<UnifiedGameEntry>> {
        let archives = self.list_shelf_archives()?;
        let owned = self.list_owned_games()?;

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
            });
            entry.status.archived_on_shelf = true;
            entry.shelf_archives.push(arch);
        }

        for cloud in owned {
            let key = (store_to_str(cloud.store).to_owned(), cloud.store_app_id.clone());
            map.entry(key).or_insert_with(|| UnifiedGameEntry {
                title: cloud.title,
                store: cloud.store,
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
            });
        }

        let mut list: Vec<UnifiedGameEntry> = map.into_values().collect();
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
}
