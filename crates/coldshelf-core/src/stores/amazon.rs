//! Clean-room Amazon Games local SQLite database adapter.
//!
//! Reads `GameInstallInfo.sqlite` and `ProductDetails.sqlite` strictly in
//! read-only mode (no launcher code copied, no DPAPI scraping).

use crate::error::Result;
use crate::manifest::ArchiveManifest;
use crate::model::{
    GameEntry, OwnedCloudGame, Platform, StoreKind, StoreManifestFormat, StoreManifestRef,
};
use crate::stores::{calculate_dir_size, find_candidate_executable, RestorePostAction, StoreAdapter};
use rusqlite::{Connection, OpenFlags};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// Amazon Games adapter reading local SQLite install & product caches.
#[derive(Debug, Default, Clone, Copy)]
pub struct AmazonAdapter;

impl AmazonAdapter {
    fn default_sql_dirs() -> Vec<PathBuf> {
        let mut list = Vec::new();
        if let Some(local_data) = dirs::data_local_dir() {
            list.push(local_data.join("Amazon Games").join("Data").join("Games").join("Sql"));
        }
        list
    }

    fn read_product_titles(sql_dir: &Path) -> HashMap<String, String> {
        let mut map = HashMap::new();
        let db_path = sql_dir.join("ProductDetails.sqlite");
        if !db_path.is_file() {
            return map;
        }
        let Ok(conn) = Connection::open_with_flags(
            &db_path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) else {
            return map;
        };
        let Ok(mut stmt) = conn.prepare("SELECT key, value FROM game_product_info") else {
            return map;
        };
        let Ok(rows) = stmt.query_map([], |row| {
            let key: String = row.get(0)?;
            let val: Vec<u8> = row.get(1)?;
            Ok((key, val))
        }) else {
            return map;
        };
        for (key, raw) in rows.flatten() {
            if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&raw) {
                if let Some(title) = json.get("ProductTitle").and_then(|v| v.as_str()) {
                    if !title.is_empty() {
                        map.insert(key, title.to_owned());
                    }
                }
            }
        }
        map
    }

    fn resolve_sql_dir(path: &Path) -> Option<PathBuf> {
        if path.is_file()
            && path.file_name().and_then(|n| n.to_str()) == Some("GameInstallInfo.sqlite")
        {
            return path.parent().map(Path::to_path_buf);
        }
        if path.join("GameInstallInfo.sqlite").is_file() {
            return Some(path.to_path_buf());
        }
        let nested = path.join("Data").join("Games").join("Sql");
        if nested.join("GameInstallInfo.sqlite").is_file() {
            return Some(nested);
        }
        None
    }

    fn scan_sql_dir(sql_dir: &Path) -> Vec<GameEntry> {
        let db_path = sql_dir.join("GameInstallInfo.sqlite");
        if !db_path.is_file() {
            return Vec::new();
        }
        let Ok(conn) = Connection::open_with_flags(
            &db_path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) else {
            return Vec::new();
        };
        let product_titles = Self::read_product_titles(sql_dir);
        let Ok(mut stmt) = conn.prepare(
            "SELECT Id, ProductTitle, InstallDirectory, InstallVersion, InstallVersionName \
             FROM DbSet WHERE Installed = 1",
        ) else {
            return Vec::new();
        };

        let Ok(rows) = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        }) else {
            return Vec::new();
        };

        let mut games = Vec::new();
        for (id, title_opt, dir_opt, ver_opt, ver_name_opt) in rows.flatten() {
            let Some(dir_str) = dir_opt.filter(|s| !s.is_empty()) else {
                continue;
            };
            let install_path = PathBuf::from(&dir_str);
            if !install_path.is_dir() {
                continue;
            }
            let dir_name = install_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&id)
                .to_owned();
            let title = title_opt
                .filter(|s| !s.is_empty())
                .or_else(|| product_titles.get(&id).cloned())
                .unwrap_or_else(|| dir_name.clone());
            let build_version = ver_name_opt
                .filter(|s| !s.is_empty())
                .or_else(|| ver_opt.filter(|s| !s.is_empty()))
                .unwrap_or_else(|| "unknown".to_owned());

            games.push(GameEntry {
                title,
                store: StoreKind::Amazon,
                store_app_id: id,
                build_version,
                executable_rel_path: find_candidate_executable(&install_path),
                size_bytes: calculate_dir_size(&install_path),
                install_path,
                install_dir_name: dir_name,
                platform: Platform::current(),
            });
        }
        games
    }

    /// Scans only the provided Amazon SQL directories (without host auto-discovery).
    pub fn scan_paths_only(&self, paths: &[PathBuf]) -> Vec<GameEntry> {
        let mut seen_ids = BTreeSet::new();
        let mut games = Vec::new();
        for p in paths {
            let Some(sql_dir) = Self::resolve_sql_dir(p) else {
                continue;
            };
            for game in Self::scan_sql_dir(&sql_dir) {
                if seen_ids.insert(game.store_app_id.clone()) {
                    games.push(game);
                }
            }
        }
        games.sort_by(|a, b| a.title.cmp(&b.title));
        games
    }

    /// Reads locally cached Amazon Games product/install titles (for Account Sync without scraping).
    pub fn read_local_owned_catalog(custom_paths: &[PathBuf]) -> Vec<OwnedCloudGame> {
        let mut dirs_to_check: BTreeSet<PathBuf> = Self::default_sql_dirs()
            .into_iter()
            .filter(|d| d.is_dir())
            .collect();
        for p in custom_paths {
            if let Some(sql_dir) = Self::resolve_sql_dir(p) {
                dirs_to_check.insert(sql_dir);
            }
        }

        let mut map: BTreeMap<String, OwnedCloudGame> = BTreeMap::new();
        for sql_dir in dirs_to_check {
            for (id, title) in Self::read_product_titles(&sql_dir) {
                map.insert(
                    id.clone(),
                    OwnedCloudGame {
                        store: StoreKind::Amazon,
                        store_app_id: id,
                        title,
                        platform: Platform::Windows,
                    },
                );
            }
            for installed in Self::scan_sql_dir(&sql_dir) {
                map.entry(installed.store_app_id.clone()).or_insert(OwnedCloudGame {
                    store: StoreKind::Amazon,
                    store_app_id: installed.store_app_id,
                    title: installed.title,
                    platform: installed.platform,
                });
            }
        }

        let mut list: Vec<OwnedCloudGame> = map.into_values().collect();
        list.sort_by_key(|g| g.title.to_lowercase());
        list
    }
}

impl StoreAdapter for AmazonAdapter {
    fn store_kind(&self) -> StoreKind {
        StoreKind::Amazon
    }

    fn detect_libraries(&self) -> Vec<PathBuf> {
        Self::default_sql_dirs()
            .into_iter()
            .filter(|d| d.join("GameInstallInfo.sqlite").is_file())
            .collect()
    }

    fn scan_games(&self, custom_paths: &[PathBuf]) -> Result<Vec<GameEntry>> {
        let mut paths = self.detect_libraries();
        paths.extend(custom_paths.iter().cloned());
        Ok(self.scan_paths_only(&paths))
    }

    fn prepare_snapshot(&self, game: &GameEntry) -> Result<StoreManifestRef> {
        let mut metadata = BTreeMap::new();
        metadata.insert("product_id".to_owned(), game.store_app_id.clone());
        metadata.insert("install_version".to_owned(), game.build_version.clone());

        Ok(StoreManifestRef {
            format: StoreManifestFormat::AmazonSqlite,
            snapshot_files: Vec::new(),
            metadata,
        })
    }

    fn register_restored_game(
        &self,
        target_dir: &Path,
        manifest: &ArchiveManifest,
        _snapshot_dir: Option<&Path>,
    ) -> Result<RestorePostAction> {
        let exe_hint = manifest
            .game
            .executable_rel_path
            .as_deref()
            .map(|rel| format!(" Launch executable: {}", target_dir.join(rel).display()))
            .unwrap_or_default();

        Ok(RestorePostAction {
            message: format!(
                "Amazon Games title '{}' restored cleanly at {}.{}",
                manifest.game.title,
                target_dir.display(),
                exe_hint
            ),
            launch_uri: None,
        })
    }
}
