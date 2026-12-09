//! Clean-room Amazon Games local SQLite database adapter.
//!
//! Reads `GameInstallInfo.sqlite` and `ProductDetails.sqlite` strictly in
//! read-only mode (no launcher code copied, no DPAPI scraping).

use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::model::{
    GameEntry, OwnedCloudGame, Platform, StoreKind, StoreManifestFormat, StoreManifestRef,
};
use crate::stores::{
    calculate_dir_size, clean_store_install_path, find_candidate_executable, RestorePostAction,
    StoreAdapter, StoreRegistrationStatus,
};
use rusqlite::{params_from_iter, types::Value as SqlValue, Connection, OpenFlags};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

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

    fn is_valid_amazon_product_id(id: &str) -> bool {
        !id.is_empty()
            && id.len() <= 256
            && !matches!(id, "." | "..")
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    }

    fn build_amazon_launch_uri(product_id: &str) -> Option<String> {
        Self::is_valid_amazon_product_id(product_id)
            .then(|| format!("amazon-games://play/{product_id}"))
    }

    fn dbset_columns(conn: &Connection) -> HashSet<String> {
        let mut cols = HashSet::new();
        let Ok(mut stmt) = conn.prepare("PRAGMA table_info(DbSet)") else {
            return cols;
        };
        let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(1)) else {
            return cols;
        };
        for col in rows.flatten() {
            cols.insert(col);
        }
        cols
    }

    fn read_existing_dbset_fields(
        conn: &Connection,
        cols: &HashSet<String>,
        product_id: &str,
    ) -> HashMap<String, String> {
        let mut out = HashMap::new();
        let wanted: Vec<&str> = [
            "InstallVersion",
            "InstallVersionName",
            "ProductAsin",
            "ProductTitle",
            "ManifestSignature",
            "ManifestSignatureKeyId",
        ]
        .into_iter()
        .filter(|c| cols.contains(*c))
        .collect();
        if wanted.is_empty() || !cols.contains("Id") {
            return out;
        }
        let sql = format!("SELECT {} FROM DbSet WHERE Id = ?1 LIMIT 1", wanted.join(", "));
        let Ok(mut stmt) = conn.prepare(&sql) else {
            return out;
        };
        let _ = stmt.query_row([product_id], |row| {
            for (idx, col) in wanted.iter().enumerate() {
                if let Ok(Some(val)) = row.get::<_, Option<String>>(idx) {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        out.insert((*col).to_owned(), trimmed.to_owned());
                    }
                }
            }
            Ok(())
        });
        out
    }

    fn is_sqlite_permission_error(err: &rusqlite::Error) -> bool {
        match err {
            rusqlite::Error::SqliteFailure(ffi_err, _) => matches!(
                ffi_err.code,
                rusqlite::ErrorCode::ReadOnly | rusqlite::ErrorCode::PermissionDenied
            ),
            _ => false,
        }
    }

    pub(crate) fn register_restored_game_in_sql_dirs(
        target_dir: &Path,
        manifest: &ArchiveManifest,
        sql_dirs: &[PathBuf],
    ) -> Result<RestorePostAction> {
        let clean_target = clean_store_install_path(target_dir);
        let install_dir_str = clean_target.to_string_lossy().into_owned();
        let meta = &manifest.store_manifest.metadata;
        let product_id = meta
            .get("product_id")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| manifest.game.store_app_id.trim())
            .to_owned();
        let launch_uri = Self::build_amazon_launch_uri(&product_id);

        if product_id.is_empty() {
            return Ok(RestorePostAction {
                message: format!(
                    "Amazon Games title '{}' restored at {}.",
                    manifest.game.title,
                    clean_target.display()
                ),
                launch_uri: None,
                registration_status: StoreRegistrationStatus::ManualActionRequired,
                requires_launcher_restart: false,
            });
        }

        let db_path = sql_dirs
            .iter()
            .filter_map(|p| Self::resolve_sql_dir(p))
            .map(|dir| dir.join("GameInstallInfo.sqlite"))
            .find(|p| p.exists());

        let Some(db_path) = db_path else {
            return Ok(RestorePostAction {
                message: format!(
                    "Amazon Games title '{}' restored at {}. Launch Amazon Games and locate or reinstall to this folder if it does not appear automatically.",
                    manifest.game.title,
                    clean_target.display()
                ),
                launch_uri,
                registration_status: StoreRegistrationStatus::ManualActionRequired,
                requires_launcher_restart: false,
            });
        };

        if let Ok(file_meta) = fs::symlink_metadata(&db_path) {
            if file_meta.file_type().is_symlink() {
                return Err(ColdShelfError::InvalidPath(format!(
                    "refusing to open symbolic link '{}'",
                    db_path.display()
                )));
            }
        }

        let conn = match Connection::open_with_flags(
            &db_path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) {
            Ok(c) => c,
            Err(err) if Self::is_sqlite_permission_error(&err) => {
                return Ok(RestorePostAction {
                    message: format!(
                        "Amazon Games title '{}' restored at {}, but updating GameInstallInfo.sqlite requires elevated permissions.",
                        manifest.game.title,
                        clean_target.display()
                    ),
                    launch_uri,
                    registration_status: StoreRegistrationStatus::RequiresElevation,
                    requires_launcher_restart: false,
                });
            }
            Err(err) => return Err(err.into()),
        };
        let _ = conn.busy_timeout(Duration::from_secs(5));

        let cols = Self::dbset_columns(&conn);
        if !cols.contains("Id") || !cols.contains("InstallDirectory") || !cols.contains("Installed") {
            return Ok(RestorePostAction {
                message: format!(
                    "Amazon Games title '{}' restored at {}.",
                    manifest.game.title,
                    clean_target.display()
                ),
                launch_uri,
                registration_status: StoreRegistrationStatus::ManualActionRequired,
                requires_launcher_restart: false,
            });
        }

        let existing = Self::read_existing_dbset_fields(&conn, &cols, &product_id);
        let non_empty_meta = |key: &str| -> Option<String> {
            meta.get(key)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
        };
        let non_unknown = |raw: Option<String>| -> Option<String> {
            raw.filter(|v| !v.eq_ignore_ascii_case("unknown"))
        };

        let install_version = if meta.contains_key("install_version_name") {
            non_unknown(non_empty_meta("install_version"))
                .or_else(|| existing.get("InstallVersion").cloned())
        } else {
            existing
                .get("InstallVersion")
                .cloned()
                .or_else(|| non_unknown(non_empty_meta("install_version")))
        };
        let install_version_name = non_unknown(non_empty_meta("install_version_name"))
            .or_else(|| existing.get("InstallVersionName").cloned())
            .or_else(|| {
                if !manifest.game.build_version.trim().is_empty()
                    && !manifest.game.build_version.eq_ignore_ascii_case("unknown")
                    && install_version.as_deref() != Some(manifest.game.build_version.trim())
                {
                    Some(manifest.game.build_version.trim().to_owned())
                } else {
                    None
                }
            });
        let product_title = {
            let trimmed = manifest.game.title.trim();
            if !trimmed.is_empty() {
                Some(trimmed.to_owned())
            } else {
                existing.get("ProductTitle").cloned()
            }
        };
        let product_asin =
            non_empty_meta("product_asin").or_else(|| existing.get("ProductAsin").cloned());
        let manifest_sig = non_empty_meta("manifest_signature")
            .or_else(|| existing.get("ManifestSignature").cloned());
        let manifest_key_id = non_empty_meta("manifest_signature_key_id")
            .or_else(|| existing.get("ManifestSignatureKeyId").cloned());
        let now_utc = chrono::Utc::now().to_rfc3339();

        let mut col_names: Vec<&str> = Vec::new();
        let mut values: Vec<SqlValue> = Vec::new();
        let mut updates: Vec<String> = Vec::new();

        let push_text = |col: &'static str,
                         val: Option<String>,
                         col_names: &mut Vec<&'static str>,
                         values: &mut Vec<SqlValue>,
                         updates: &mut Vec<String>,
                         preserve_existing_on_null: bool| {
            col_names.push(col);
            values.push(match val {
                Some(s) => SqlValue::Text(s),
                None => SqlValue::Null,
            });
            if col != "Id" {
                if preserve_existing_on_null {
                    updates.push(format!(
                        "{col} = COALESCE(excluded.{col}, DbSet.{col})"
                    ));
                } else {
                    updates.push(format!("{col} = excluded.{col}"));
                }
            }
        };

        col_names.push("Id");
        values.push(SqlValue::Text(product_id));

        push_text(
            "InstallDirectory",
            Some(install_dir_str),
            &mut col_names,
            &mut values,
            &mut updates,
            false,
        );

        col_names.push("Installed");
        values.push(SqlValue::Integer(1));
        updates.push("Installed = 1".to_owned());

        if cols.contains("ProductTitle") {
            push_text(
                "ProductTitle",
                product_title,
                &mut col_names,
                &mut values,
                &mut updates,
                true,
            );
        }
        if cols.contains("InstallVersion") {
            push_text(
                "InstallVersion",
                install_version,
                &mut col_names,
                &mut values,
                &mut updates,
                true,
            );
        }
        if cols.contains("InstallVersionName") {
            push_text(
                "InstallVersionName",
                install_version_name,
                &mut col_names,
                &mut values,
                &mut updates,
                true,
            );
        }
        if cols.contains("ProductAsin") {
            push_text(
                "ProductAsin",
                product_asin,
                &mut col_names,
                &mut values,
                &mut updates,
                true,
            );
        }
        if cols.contains("ManifestSignature") {
            push_text(
                "ManifestSignature",
                manifest_sig,
                &mut col_names,
                &mut values,
                &mut updates,
                true,
            );
        }
        if cols.contains("ManifestSignatureKeyId") {
            push_text(
                "ManifestSignatureKeyId",
                manifest_key_id,
                &mut col_names,
                &mut values,
                &mut updates,
                true,
            );
        }
        if cols.contains("InstallDate") {
            push_text(
                "InstallDate",
                Some(now_utc.clone()),
                &mut col_names,
                &mut values,
                &mut updates,
                false,
            );
        }
        if cols.contains("LastUpdated") {
            push_text(
                "LastUpdated",
                Some(now_utc),
                &mut col_names,
                &mut values,
                &mut updates,
                false,
            );
        }

        let placeholders: Vec<&str> = (0..col_names.len()).map(|_| "?").collect();
        let sql = format!(
            "INSERT INTO DbSet ({}) VALUES ({}) ON CONFLICT(Id) DO UPDATE SET {}",
            col_names.join(", "),
            placeholders.join(", "),
            updates.join(", ")
        );

        match conn.execute(&sql, params_from_iter(values)) {
            Ok(_) => Ok(RestorePostAction {
                message: format!(
                    "Registered Amazon Games title '{}' at {}. Restart Amazon Games if it is currently running so it appears ready to play.",
                    manifest.game.title,
                    clean_target.display()
                ),
                launch_uri,
                registration_status: StoreRegistrationStatus::Registered,
                requires_launcher_restart: true,
            }),
            Err(err) if Self::is_sqlite_permission_error(&err) => Ok(RestorePostAction {
                message: format!(
                    "Amazon Games title '{}' restored at {}, but updating GameInstallInfo.sqlite requires elevated permissions.",
                    manifest.game.title,
                    clean_target.display()
                ),
                launch_uri,
                registration_status: StoreRegistrationStatus::RequiresElevation,
                requires_launcher_restart: false,
            }),
            Err(err) => Err(err.into()),
        }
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

        for sql_dir in Self::default_sql_dirs() {
            let db_path = sql_dir.join("GameInstallInfo.sqlite");
            if !db_path.is_file() {
                continue;
            }
            let Ok(conn) = Connection::open_with_flags(
                &db_path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            ) else {
                continue;
            };
            let cols = Self::dbset_columns(&conn);
            let fields = Self::read_existing_dbset_fields(&conn, &cols, &game.store_app_id);
            if let Some(v) = fields.get("InstallVersion") {
                metadata.insert("install_version".to_owned(), v.clone());
            }
            if let Some(v) = fields.get("InstallVersionName") {
                metadata.insert("install_version_name".to_owned(), v.clone());
            }
            if let Some(v) = fields.get("ProductAsin") {
                metadata.insert("product_asin".to_owned(), v.clone());
            }
            if let Some(v) = fields.get("ManifestSignature") {
                metadata.insert("manifest_signature".to_owned(), v.clone());
            }
            if let Some(v) = fields.get("ManifestSignatureKeyId") {
                metadata.insert("manifest_signature_key_id".to_owned(), v.clone());
            }
            break;
        }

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
        Self::register_restored_game_in_sql_dirs(target_dir, manifest, &Self::default_sql_dirs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ArchiveSummary, ChunkEntry, GameMetadata, MediaPreset, VolumeInfo};
    use tempfile::tempdir;

    fn sample_amazon_manifest(product_id: &str, title: &str) -> ArchiveManifest {
        let mut metadata = BTreeMap::new();
        metadata.insert("product_id".to_owned(), product_id.to_owned());
        ArchiveManifest::new(
            Some("f47ac10b-58cc-4372-a567-0e02b2c3d479".to_owned()),
            GameMetadata {
                title: title.to_owned(),
                store: StoreKind::Amazon,
                store_app_id: product_id.to_owned(),
                build_version: "1.0.2".to_owned(),
                executable_rel_path: Some("10SecondNinjaX.exe".to_owned()),
                original_install_dir: "10 Second Ninja X".to_owned(),
                platform: Platform::Windows,
            },
            ArchiveSummary {
                original_size_bytes: 500_000,
                compressed_size_bytes: 250_000,
                file_count: 10,
                compression_algo: "zstd".to_owned(),
                compression_level: 6,
                checksum_algo: "blake3".to_owned(),
                stream_blake3: "0".repeat(64),
                read_only: true,
            },
            VolumeInfo {
                index: 1,
                total: 1,
                media_preset: MediaPreset::SingleDrive,
                chunks: vec![ChunkEntry {
                    path: "payload/data.tar.zst.001".to_owned(),
                    size_bytes: 250_000,
                    blake3: "a".repeat(64),
                }],
            },
            StoreManifestRef {
                format: StoreManifestFormat::AmazonSqlite,
                snapshot_files: Vec::new(),
                metadata,
            },
        )
    }

    #[test]
    fn upserts_amazon_sqlite_row_and_preserves_signature_fields() {
        let tmp = tempdir().unwrap();
        let sql_dir = tmp.path().join("Sql");
        let game_dir = tmp.path().join("AmazonGames").join("10 Second Ninja X");
        fs::create_dir_all(&sql_dir).unwrap();
        fs::create_dir_all(&game_dir).unwrap();
        fs::write(game_dir.join("10SecondNinjaX.exe"), b"MZ").unwrap();

        let db_path = sql_dir.join("GameInstallInfo.sqlite");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "CREATE TABLE DbSet (
                Id TEXT NOT NULL PRIMARY KEY,
                InstallDate TEXT,
                InstallDirectory TEXT,
                InstallVersion TEXT,
                InstallVersionName TEXT,
                Installed INTEGER NOT NULL,
                LastUpdated TEXT,
                ProductAsin TEXT,
                ProductTitle TEXT,
                ManifestSignature TEXT,
                ManifestSignatureKeyId TEXT
            )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO DbSet (Id, InstallDirectory, InstallVersion, Installed, ProductTitle, ManifestSignatureKeyId)
             VALUES (?1, ?2, ?3, 0, ?4, ?5)",
            rusqlite::params![
                "13a0d6e1-fce9-4b6c-9f3a-582a0f04b6b7",
                "C:\\OldPath",
                "d98db9bc-d9a8-489c-8dd2-49b975139aa6",
                "10 Second Ninja X",
                "d5dc8b8b-86c8-4fc4-ae93-18c0def5314d"
            ],
        )
        .unwrap();
        drop(conn);

        let manifest =
            sample_amazon_manifest("13a0d6e1-fce9-4b6c-9f3a-582a0f04b6b7", "10 Second Ninja X");
        let action = AmazonAdapter::register_restored_game_in_sql_dirs(
            &game_dir,
            &manifest,
            std::slice::from_ref(&sql_dir),
        )
        .unwrap();

        assert_eq!(action.registration_status, StoreRegistrationStatus::Registered);
        assert!(action.requires_launcher_restart);
        assert_eq!(
            action.launch_uri.as_deref(),
            Some("amazon-games://play/13a0d6e1-fce9-4b6c-9f3a-582a0f04b6b7")
        );

        let scanned = AmazonAdapter.scan_paths_only(&[sql_dir]);
        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].install_path, game_dir);

        let verify_conn = Connection::open(&db_path).unwrap();
        let (ver, key_id): (String, String) = verify_conn
            .query_row(
                "SELECT InstallVersion, ManifestSignatureKeyId FROM DbSet WHERE Id = ?1",
                ["13a0d6e1-fce9-4b6c-9f3a-582a0f04b6b7"],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(ver, "d98db9bc-d9a8-489c-8dd2-49b975139aa6");
        assert_eq!(key_id, "d5dc8b8b-86c8-4fc4-ae93-18c0def5314d");
    }

    #[test]
    fn returns_manual_action_required_when_amazon_sqlite_missing() {
        let tmp = tempdir().unwrap();
        let game_dir = tmp.path().join("AmazonGames").join("MissingSql");
        fs::create_dir_all(&game_dir).unwrap();
        let manifest = sample_amazon_manifest("prod-123", "Sample Game");

        let action =
            AmazonAdapter::register_restored_game_in_sql_dirs(&game_dir, &manifest, &[]).unwrap();
        assert_eq!(
            action.registration_status,
            StoreRegistrationStatus::ManualActionRequired
        );
        assert_eq!(
            action.launch_uri.as_deref(),
            Some("amazon-games://play/prod-123")
        );
    }
}
