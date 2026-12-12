//! Shelf archive, owned cloud game CRUD, and unified 3-state library assembly.

use super::{
    platform_to_str, shelf_sync, store_to_str, str_to_platform, str_to_store, ColdShelfCatalog,
};
use crate::error::Result;
use crate::accounts::epic::EpicLaunchTarget;
use crate::model::{
    GameEntry, GameLibraryStatus, OwnedCloudGame, Platform, ShelfArchiveRecord, StoreKind,
    UnifiedGameEntry,
};
use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension};
use std::collections::BTreeMap;
use std::path::Path;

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
    /// Records a successful game-payload verification for one archive location.
    pub fn record_archive_verification(&self, path: &str, archive_id: &str, verified_at: DateTime<Utc>) -> Result<()> {
        self.conn.execute(
            "INSERT INTO archive_verification_history (archive_path, archive_id, verified_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT (archive_path, archive_id) DO UPDATE SET verified_at = excluded.verified_at
             WHERE excluded.verified_at > archive_verification_history.verified_at",
            params![path, archive_id, verified_at.to_rfc3339()],
        )?;
        Ok(())
    }

    /// Returns historical evidence, not a guarantee of current archive integrity.
    pub fn last_archive_verification(&self, path: &str, archive_id: &str) -> Result<Option<String>> {
        Ok(self.conn.query_row(
            "SELECT verified_at FROM archive_verification_history WHERE archive_path = ?1 AND archive_id = ?2",
            params![path, archive_id],
            |row| row.get(0),
        ).optional()?)
    }

    /// Looks up the latest verification timestamp for an archive using normalized path matching
    /// when direct lookup misses (for example, disconnected media or Windows verbatim prefixes).
    pub fn last_archive_verification_fallback(
        &self,
        stored_path: &str,
        archive_id: &str,
    ) -> Result<Option<String>> {
        fn history_path_key(path: &Path) -> String {
            #[cfg(windows)]
            let resolved = {
                use std::path::{Component, Prefix};

                let local_absolute = matches!(
                    path.components().next(),
                    Some(Component::Prefix(prefix))
                        if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
                ) && path.has_root();
                if local_absolute {
                    path.ancestors().find_map(|ancestor| {
                        let canonical = std::fs::canonicalize(ancestor).ok()?;
                        let remainder = path.strip_prefix(ancestor).ok()?;
                        Some(canonical.join(remainder))
                    })
                } else {
                    None
                }
            };
            #[cfg(not(windows))]
            let resolved: Option<std::path::PathBuf> = None;

            let normalized = shelf_sync::normalize_path_cmp(resolved.as_deref().unwrap_or(path));
            if normalized.get(..8).is_some_and(|prefix| prefix.eq_ignore_ascii_case("//?/unc/")) {
                format!("//{}", &normalized[8..])
            } else {
                normalized.strip_prefix("//?/").unwrap_or(&normalized).to_owned()
            }
        }

        let target = history_path_key(Path::new(stored_path));

        let mut stmt = self.conn.prepare(
            "SELECT archive_path, verified_at
             FROM archive_verification_history
             WHERE archive_id = ?1
             ORDER BY verified_at DESC",
        )?;
        let rows = stmt.query_map(params![archive_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (candidate_path, verified_at) = row?;
            if history_path_key(Path::new(&candidate_path)) == target {
                return Ok(Some(verified_at));
            }
        }
        Ok(None)
    }

    pub fn record_offline_play_attestation(&self, path: &str, archive_id: &str, at: DateTime<Utc>) -> Result<()> {
        self.conn.execute(
            "INSERT INTO offline_play_attestations (archive_path, archive_id, reported_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT (archive_path, archive_id) DO UPDATE SET reported_at = excluded.reported_at",
            params![path, archive_id, at.to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn last_offline_play_attestation(&self, path: &str, archive_id: &str) -> Result<Option<String>> {
        Ok(self.conn.query_row(
            "SELECT reported_at FROM offline_play_attestations WHERE archive_path = ?1 AND archive_id = ?2",
            params![path, archive_id],
            |row| row.get(0),
        ).optional()?)
    }

    pub fn clear_offline_play_attestation(&self, path: &str, archive_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM offline_play_attestations WHERE archive_path = ?1 AND archive_id = ?2",
            params![path, archive_id],
        )?;
        Ok(())
    }

    pub fn remember_archive_location(&self, path: &str, archive_id: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO remembered_archive_locations (archive_id, archive_path) VALUES (?1, ?2)",
            params![archive_id, path],
        )?;
        Ok(())
    }

    pub fn remembered_archive_locations(&self, archive_id: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT archive_path FROM remembered_archive_locations WHERE archive_id = ?1 ORDER BY archive_path",
        )?;
        let rows = stmt.query_map([archive_id], |row| row.get(0))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn forget_archive_location(&self, path: &str, archive_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM remembered_archive_locations WHERE archive_id = ?1 AND archive_path = ?2",
            params![archive_id, path],
        )?;
        Ok(())
    }

    /// Marks an archive whose absence can be caused by folder synchronization.
    pub fn preserve_missing_folder_archive(&self, archive_id: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO folder_archive_ids (archive_id) VALUES (?1)",
            [archive_id],
        )?;
        Ok(())
    }

    pub(crate) fn is_folder_archive(&self, archive_id: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM folder_archive_ids WHERE archive_id = ?1)",
            [archive_id],
            |row| row.get(0),
        )?)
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
    pub fn replace_owned_games(
        &mut self,
        store: StoreKind,
        games: &[OwnedCloudGame],
    ) -> Result<()> {
        let identities = if store == StoreKind::Xbox { Some(&[][..]) } else { None };
        self.replace_owned_games_with_targets(store, games, &[], identities)
    }

    pub fn replace_epic_owned_games(
        &mut self,
        games: &[OwnedCloudGame],
        targets: &[EpicLaunchTarget],
    ) -> Result<()> {
        self.replace_owned_games_with_targets(StoreKind::Epic, games, targets, None)
    }

    pub fn replace_xbox_owned_games(
        &mut self,
        games: &[OwnedCloudGame],
        identities: Option<&[crate::accounts::xbox::XboxPackageIdentity]>,
    ) -> Result<()> {
        self.replace_owned_games_with_targets(StoreKind::Xbox, games, &[], identities)
    }

    fn replace_owned_games_with_targets(
        &mut self,
        store: StoreKind,
        games: &[OwnedCloudGame],
        targets: &[EpicLaunchTarget],
        xbox_identities: Option<&[crate::accounts::xbox::XboxPackageIdentity]>,
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        let store_key = store_to_str(store);
        tx.execute(
            "DELETE FROM owned_games WHERE store = ?1",
            params![store_key],
        )?;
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
        if store == StoreKind::Epic {
            tx.execute("DELETE FROM epic_launch_targets", [])?;
            let mut stmt = tx.prepare(
                "INSERT INTO epic_launch_targets (store_app_id, namespace, catalog_item_id, artifact_id)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for target in targets {
                if games.iter().any(|game| game.store_app_id == target.store_app_id) {
                    stmt.execute(params![
                        target.store_app_id,
                        target.namespace,
                        target.catalog_item_id,
                        target.artifact_id
                    ])?;
                }
            }
        }
        if store == StoreKind::Xbox {
            if let Some(identities) = xbox_identities {
                tx.execute("DELETE FROM xbox_package_identities", [])?;
                let mut unique = std::collections::BTreeMap::<&str, Option<&str>>::new();
                for identity in identities {
                    if games.iter().any(|game| game.store_app_id == identity.store_app_id) {
                        unique.entry(&identity.store_app_id).and_modify(|pfn| {
                            if pfn.is_some_and(|p| !p.eq_ignore_ascii_case(&identity.package_family_name)) {
                                *pfn = None;
                            }
                        }).or_insert(Some(&identity.package_family_name));
                    }
                }
                let mut stmt = tx.prepare(
                    "INSERT INTO xbox_package_identities (store_app_id, package_family_name) VALUES (?1, ?2)",
                )?;
                for (id, pfn) in unique {
                    if let Some(pfn) = pfn {
                        stmt.execute(params![id, pfn])?;
                    }
                }
            } else {
                tx.execute(
                    "DELETE FROM xbox_package_identities WHERE store_app_id NOT IN (SELECT store_app_id FROM owned_games WHERE store = 'xbox')",
                    [],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_epic_launch_target(&self, app_id: &str) -> Result<Option<EpicLaunchTarget>> {
        Ok(self.conn.query_row(
            "SELECT store_app_id, namespace, catalog_item_id, artifact_id
             FROM epic_launch_targets WHERE store_app_id = ?1",
            params![app_id],
            |row| Ok(EpicLaunchTarget {
                store_app_id: row.get(0)?,
                namespace: row.get(1)?,
                catalog_item_id: row.get(2)?,
                artifact_id: row.get(3)?,
            }),
        ).optional()?)
    }

    /// Removes all cached owned titles for `store` (e.g., on account unlink).
    pub fn clear_owned_games(&self, store: StoreKind) -> Result<()> {
        if store == StoreKind::Epic {
            self.conn.execute("DELETE FROM epic_launch_targets", [])?;
        }
        if store == StoreKind::Xbox {
            self.conn.execute("DELETE FROM xbox_package_identities", [])?;
        }
        self.conn.execute(
            "DELETE FROM owned_games WHERE store = ?1",
            params![store_to_str(store)],
        )?;
        Ok(())
    }

    pub fn get_xbox_package_identity(&self, app_id: &str) -> Result<Option<(String, String)>> {
        Ok(self.conn.query_row(
            "SELECT g.title, i.package_family_name FROM owned_games g JOIN xbox_package_identities i ON i.store_app_id = g.store_app_id WHERE g.store = 'xbox' AND g.store_app_id = ?1",
            params![app_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional()?)
    }

    pub fn xbox_catalog_product_id(&self, app_id: &str) -> Result<Option<String>> {
        Ok(self.conn.query_row(
            "SELECT c.store_app_id FROM game_pass_catalog c LEFT JOIN owned_games g ON g.store = 'xbox' AND g.store_app_id = c.store_app_id WHERE c.store_app_id = ?1 AND (g.store_app_id IS NULL OR g.title = c.title COLLATE NOCASE)",
            params![app_id],
            |row| row.get(0),
        ).optional()?)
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

    /// Atomically replaces the public PC Game Pass catalog, independently of account ownership.
    pub fn replace_game_pass_catalog(&mut self, games: &[OwnedCloudGame]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM game_pass_catalog", [])?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO game_pass_catalog (store_app_id, title) VALUES (?1, ?2)",
            )?;
            for game in games {
                stmt.execute(params![game.store_app_id, game.title])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn clear_game_pass_catalog(&mut self) -> Result<()> {
        self.conn.execute("DELETE FROM game_pass_catalog", [])?;
        Ok(())
    }

    /// Merges locally installed games, physical shelf archives, and linked cloud ownership
    /// into a single unified 3-state library list.
    pub fn build_unified_library(&self, installed: &[GameEntry]) -> Result<Vec<UnifiedGameEntry>> {
        self.build_unified_library_with_game_pass(installed, true)
    }

    pub fn build_unified_library_with_game_pass(
        &self,
        installed: &[GameEntry],
        include_game_pass: bool,
    ) -> Result<Vec<UnifiedGameEntry>> {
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
                    game_pass_catalog: None,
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
                    emulator_game: None,
                },
            );
        }

        for arch in archives {
            let key = (
                store_to_str(arch.store).to_owned(),
                arch.store_app_id.clone(),
            );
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
                game_pass_catalog: None,
                shelf_archives: Vec::new(),
                installed_game: None,
                metadata: None,
                archival_blocked_reason: if arch.store == StoreKind::Playstation {
                    Some("catalog_only_store".to_owned())
                } else {
                    None
                },
                emulator_game: None,
            });
            entry.status.archived_on_shelf = true;
            entry.shelf_archives.push(arch);
        }

        for cloud in owned {
            let key = (
                store_to_str(cloud.store).to_owned(),
                cloud.store_app_id.clone(),
            );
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
                game_pass_catalog: None,
                shelf_archives: Vec::new(),
                installed_game: None,
                metadata: None,
                archival_blocked_reason: if store_val == StoreKind::Playstation {
                    Some("catalog_only_store".to_owned())
                } else {
                    None
                },
                emulator_game: None,
            });
        }

        if include_game_pass {
            let mut stmt = self
                .conn
                .prepare("SELECT store_app_id, title FROM game_pass_catalog")?;
            let catalog_games = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for game in catalog_games {
                let (id, title) = game?;
                let key = (store_to_str(StoreKind::Xbox).to_owned(), id.clone());
                let entry = map.entry(key).or_insert_with(|| UnifiedGameEntry {
                    title,
                    store: StoreKind::Xbox,
                    store_app_id: id,
                    build_version: "cloud".to_owned(),
                    install_path: None,
                    install_dir_name: None,
                    executable_rel_path: None,
                    size_bytes: 0,
                    platform: Platform::Windows,
                    status: GameLibraryStatus {
                        installed: false,
                        archived_on_shelf: false,
                        owned_cloud_only: false,
                    },
                    game_pass_catalog: Some(true),
                    shelf_archives: Vec::new(),
                    installed_game: None,
                    metadata: None,
                    archival_blocked_reason: None,
                    emulator_game: None,
                });
                entry.game_pass_catalog = Some(true);
            }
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

    /// Attaches discovered emulator-profile metadata and `single_file_rom` archival guards
    /// onto matching `UnifiedGameEntry` items.
    pub fn attach_emulator_game_info(
        &self,
        entries: &mut [UnifiedGameEntry],
        discovered: &[crate::emulators::DiscoveredEmulatorGame],
    ) -> Result<()> {
        if discovered.is_empty() {
            return Ok(());
        }
        let overrides = self.list_emulator_game_configs()?;
        let by_id: BTreeMap<&str, &crate::emulators::DiscoveredEmulatorGame> = discovered
            .iter()
            .map(|d| (d.entry.store_app_id.as_str(), d))
            .collect();

        for entry in entries {
            if entry.store != StoreKind::Manual {
                continue;
            }
            if let Some(hit) = by_id.get(entry.store_app_id.as_str()) {
                let mut info = hit.info.clone();
                let game_key = format!("manual:{}", entry.store_app_id);
                if overrides.contains_key(&game_key) {
                    info.has_custom_override = true;
                }
                if info.is_single_file_rom && entry.archival_blocked_reason.is_none() {
                    entry.archival_blocked_reason = Some("single_file_rom".to_owned());
                }
                entry.emulator_game = Some(info);
            }
        }
        Ok(())
    }
}
