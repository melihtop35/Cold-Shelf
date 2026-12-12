use super::ColdShelfCatalog;
use crate::error::{ColdShelfError, Result};
use crate::model::PersonalGameData;
use rusqlite::{Connection, OpenFlags};
use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogRehearsalSummary {
    pub integrity_ok: bool,
    pub owned_game_count: usize,
    pub shelf_archive_count: usize,
    pub personal_game_count: usize,
    pub verified_save_location_count: usize,
    pub print_design_count: usize,
}

fn count_table_if_present(conn: &Connection, table_name: &str) -> Result<usize> {
    let query = match table_name {
        "owned_games" => "SELECT COUNT(*) FROM owned_games",
        "shelf_archives" => "SELECT COUNT(*) FROM shelf_archives",
        "personal_games" => "SELECT COUNT(*) FROM personal_games",
        "verified_save_locations" => "SELECT COUNT(*) FROM verified_save_locations",
        "print_designs" => "SELECT COUNT(*) FROM print_designs",
        _ => {
            return Err(ColdShelfError::InvalidInput(format!(
                "unsupported catalog table for rehearsal: {table_name}"
            )))
        }
    };
    let present: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_schema WHERE type = 'table' AND name = ?1",
        [table_name],
        |row| row.get(0),
    )?;
    if present == 0 {
        return Ok(0);
    }
    let count: i64 = conn.query_row(query, [], |row| row.get(0))?;
    usize::try_from(count).map_err(|_| {
        ColdShelfError::InvalidInput(format!("invalid row count for table {table_name}"))
    })
}

impl ColdShelfCatalog {
    /// Performs a read-only integrity check and row-count summary on a catalog snapshot.
    pub fn rehearse_snapshot(snapshot: &Path) -> Result<CatalogRehearsalSummary> {
        let conn = Connection::open_with_flags(snapshot, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.execute_batch("PRAGMA trusted_schema = OFF")?;
        let mut stmt = conn.prepare("PRAGMA integrity_check")?;
        let rows: Vec<String> = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if rows.len() != 1 || rows[0] != "ok" {
            let detail = if rows.is_empty() {
                "no integrity_check result".to_owned()
            } else {
                rows.join("; ")
            };
            return Err(ColdShelfError::InvalidInput(format!(
                "catalog snapshot integrity check failed: {detail}"
            )));
        }
        Ok(CatalogRehearsalSummary {
            integrity_ok: true,
            owned_game_count: count_table_if_present(&conn, "owned_games")?,
            shelf_archive_count: count_table_if_present(&conn, "shelf_archives")?,
            personal_game_count: count_table_if_present(&conn, "personal_games")?,
            verified_save_location_count: count_table_if_present(&conn, "verified_save_locations")?,
            print_design_count: count_table_if_present(&conn, "print_designs")?,
        })
    }

    pub fn snapshot_archive_paths(snapshot: &Path) -> Result<BTreeSet<String>> {
        let conn = Connection::open_with_flags(snapshot, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.execute_batch("PRAGMA trusted_schema = OFF")?;
        let mut statement = conn.prepare("SELECT archive_path FROM shelf_archives")?;
        let mut paths = BTreeSet::new();
        for path in statement.query_map([], |row| row.get::<_, String>(0))? {
            paths.insert(path?);
        }
        Ok(paths)
    }

    /// Checkpoints the WAL and rejects a database that another connection keeps busy.
    pub fn checkpoint_for_restore(&self) -> Result<()> {
        let (busy, _, _): (i64, i64, i64) =
            self.conn
                .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                })?;
        if busy != 0 {
            return Err(ColdShelfError::InvalidInput(
                "catalog is busy; cannot restore".into(),
            ));
        }
        Ok(())
    }

    /// Reads all current and historical artwork references from an already-created snapshot.
    pub fn snapshot_personal_artwork_references(snapshot: &Path) -> Result<BTreeSet<String>> {
        let conn = Connection::open_with_flags(snapshot, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.execute_batch("PRAGMA trusted_schema = OFF")?;
        let integrity: String = conn.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
        if integrity != "ok" {
            return Err(ColdShelfError::InvalidInput(format!(
                "invalid catalog snapshot: {integrity}"
            )));
        }
        let allowed_tables = [
            "shelf_archives",
            "folder_archive_ids",
            "archive_verification_history",
            "offline_play_attestations",
            "remembered_archive_locations",
            "owned_games",
            "epic_launch_targets",
            "xbox_package_identities",
            "game_pass_catalog",
            "game_metadata",
            "print_designs",
            "dedup_exclusions",
            "personal_games",
            "personal_game_history",
            "personal_group_snapshot",
            "personal_group_membership",
            "local_game_activity",
            "local_activity_executables",
            "verified_save_locations",
            "emulator_game_configs",
            "game_launch_actions",
            "local_activity_configs",
            "sqlite_sequence",
        ];
        let mut schema = conn.prepare(
            "SELECT type, name, sql FROM sqlite_schema WHERE type IN ('table', 'view', 'trigger')",
        )?;
        let rows = schema.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?;
        for row in rows {
            let (kind, name, sql) = row?;
            let normalized = sql
                .unwrap_or_default()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_lowercase();
            let valid = match kind.as_str() {
                "table" => allowed_tables.contains(&name.as_str()) && !normalized.starts_with("create virtual table"),
                "trigger" => name == "delete_folder_archive_marker"
                    && normalized == "create trigger delete_folder_archive_marker after delete on shelf_archives begin delete from folder_archive_ids where archive_id = old.archive_id; end",
                _ => false,
            };
            if !valid {
                return Err(ColdShelfError::InvalidInput(format!(
                    "unsupported catalog schema object: {name}"
                )));
            }
        }
        let mut statement = conn.prepare(
            "SELECT data_json FROM personal_games UNION ALL SELECT data_json FROM personal_game_history",
        )?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        let mut references = BTreeSet::new();
        for row in rows {
            let data: PersonalGameData = serde_json::from_str(&row?)?;
            references.extend(
                [data.cover_override, data.hero_override]
                    .into_iter()
                    .flatten(),
            );
        }
        Ok(references)
    }

    /// Writes a consistent standalone SQLite snapshot, including committed WAL data.
    /// The caller must supply a new file in a directory under its control.
    pub fn snapshot_to(&self, destination: &Path) -> Result<()> {
        match fs::symlink_metadata(destination) {
            Ok(_) => {
                return Err(ColdShelfError::InvalidPath(
                    "snapshot destination already exists".into(),
                ))
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        let path = destination.to_str().ok_or_else(|| {
            ColdShelfError::InvalidPath("snapshot destination is not valid Unicode".into())
        })?;
        self.conn.execute("VACUUM INTO ?1", [path])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use tempfile::tempdir;

    #[test]
    fn snapshot_contains_committed_wal_data_and_is_independent() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("catalog.sqlite");
        let mut catalog = ColdShelfCatalog::open(&path).unwrap();
        let writer = Connection::open(&path).unwrap();
        writer
            .execute_batch("PRAGMA wal_autocheckpoint = 0")
            .unwrap();
        writer
            .execute(
                "INSERT INTO personal_games VALUES (?1, ?2)",
                ["steam:42", r#"{"favorite":false,"playStatus":"unspecified","tags":[],"collections":[],"notes":""}"#],
            )
            .unwrap();
        catalog
            .set_local_activity_executable("steam:42", Some("bin/game.exe"))
            .unwrap();
        let snapshot = dir.path().join("snapshot.sqlite");
        catalog.snapshot_to(&snapshot).unwrap();
        ColdShelfCatalog::snapshot_personal_artwork_references(&snapshot).unwrap();
        catalog
            .record_local_game_activity(&["steam:42".into()], 1000, 100)
            .unwrap();

        let copy = Connection::open(&snapshot).unwrap();
        let selected: String = copy
            .query_row(
                "SELECT relative_path FROM local_activity_executables WHERE game_key = 'steam:42'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let key: String = copy
            .query_row("SELECT game_key FROM personal_games", [], |row| row.get(0))
            .unwrap();
        let count: i64 = copy
            .query_row("SELECT COUNT(*) FROM local_game_activity", [], |row| {
                row.get(0)
            })
            .unwrap();
        let integrity: String = copy
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(key, "steam:42");
        assert_eq!(selected, "bin/game.exe");
        assert_eq!(count, 0);
        assert_eq!(integrity, "ok");
    }

    #[test]
    fn snapshot_never_overwrites_an_existing_file() {
        let dir = tempdir().unwrap();
        let catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
        let destination = dir.path().join("snapshot.sqlite");
        fs::write(&destination, b"existing data").unwrap();
        assert!(catalog.snapshot_to(&destination).is_err());
        assert_eq!(fs::read(destination).unwrap(), b"existing data");
    }

    #[test]
    fn snapshot_includes_artwork_references_from_current_and_history() {
        let dir = tempdir().unwrap();
        let catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
        let writer = Connection::open(dir.path().join("catalog.sqlite")).unwrap();
        writer.execute("INSERT INTO personal_games VALUES (?1, ?2)",
            ["steam:42", r#"{"favorite":false,"playStatus":"unspecified","tags":[],"collections":[],"notes":"","coverOverride":"personal-artwork:current.png"}"#]).unwrap();
        writer.execute("INSERT INTO personal_game_history (game_key, data_json, saved_at) VALUES (?1, ?2, 1)",
            ["steam:42", r#"{"favorite":false,"playStatus":"unspecified","tags":[],"collections":[],"notes":"","heroOverride":"personal-artwork:old.jpg"}"#]).unwrap();
        let snapshot = dir.path().join("snapshot.sqlite");
        catalog.snapshot_to(&snapshot).unwrap();
        assert_eq!(
            ColdShelfCatalog::snapshot_personal_artwork_references(&snapshot).unwrap(),
            BTreeSet::from([
                "personal-artwork:current.png".to_owned(),
                "personal-artwork:old.jpg".to_owned()
            ])
        );
    }

    #[test]
    fn snapshot_rejects_unknown_tables_and_triggers() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("catalog.sqlite");
        let catalog = ColdShelfCatalog::open(&path).unwrap();
        let writer = Connection::open(&path).unwrap();
        writer
            .execute_batch("CREATE TABLE unexpected_data (value TEXT)")
            .unwrap();
        let snapshot = dir.path().join("snapshot.sqlite");
        catalog.snapshot_to(&snapshot).unwrap();
        assert!(ColdShelfCatalog::snapshot_personal_artwork_references(&snapshot).is_err());
        writer.execute_batch("DROP TABLE unexpected_data; CREATE TRIGGER unexpected_trigger AFTER DELETE ON owned_games BEGIN DELETE FROM personal_games; END;").unwrap();
        let snapshot2 = dir.path().join("snapshot2.sqlite");
        catalog.snapshot_to(&snapshot2).unwrap();
        assert!(ColdShelfCatalog::snapshot_personal_artwork_references(&snapshot2).is_err());
    }

    #[test]
    fn rehearse_snapshot_reports_counts_and_rejects_corrupt_sqlite() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("catalog.sqlite");
        let mut catalog = ColdShelfCatalog::open(&path).unwrap();
        let keys = vec!["steam:42".to_owned()];
        let expected = catalog.reconcile_personal_game_group(&keys).unwrap();
        catalog
            .save_personal_game_group(
                &expected,
                &PersonalGameData {
                    notes: "preserved".to_owned(),
                    ..Default::default()
                },
            )
            .unwrap();
        catalog
            .save_verified_save_location("steam:42", &dir.path().join("saves"))
            .unwrap();
        let snapshot = dir.path().join("snapshot.sqlite");
        catalog.snapshot_to(&snapshot).unwrap();

        let summary = ColdShelfCatalog::rehearse_snapshot(&snapshot).unwrap();
        assert!(summary.integrity_ok);
        assert_eq!(summary.personal_game_count, 1);
        assert_eq!(summary.verified_save_location_count, 1);
        assert_eq!(summary.owned_game_count, 0);
        assert_eq!(summary.shelf_archive_count, 0);
        assert_eq!(summary.print_design_count, 0);

        let corrupt = dir.path().join("corrupt.sqlite");
        fs::write(&corrupt, b"not a valid sqlite database").unwrap();
        assert!(ColdShelfCatalog::rehearse_snapshot(&corrupt).is_err());
    }

    #[test]
    fn snapshot_allows_game_launch_actions_and_local_activity_configs_tables() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("catalog.sqlite");
        let catalog = ColdShelfCatalog::open(&path).unwrap();
        catalog
            .save_game_launch_action(&crate::game_actions::GameLaunchAction {
                id: "dx12".to_owned(),
                game_key: "steam:42".to_owned(),
                label: "Launch DX12".to_owned(),
                executable_path: std::path::PathBuf::from("bin/game.exe"),
                args: vec!["-dx12".to_owned()],
                working_dir: None,
                sort_order: 1,
            })
            .unwrap();
        catalog
            .save_activity_tracking_config(&crate::catalog::LocalActivityTrackingConfig {
                game_key: "steam:42".to_owned(),
                tracking_mode: crate::catalog::ProcessTrackingMode::LauncherToChild,
                primary_executable: Some("bin/game.exe".to_owned()),
                additional_executables: vec![],
                launcher_executable: Some("launcher.exe".to_owned()),
                ignored_executables: vec!["crashhandler.exe".to_owned()],
                allow_external_children: false,
            })
            .unwrap();

        let snapshot = dir.path().join("snapshot.sqlite");
        catalog.snapshot_to(&snapshot).unwrap();
        assert!(ColdShelfCatalog::snapshot_personal_artwork_references(&snapshot).is_ok());
        assert!(ColdShelfCatalog::rehearse_snapshot(&snapshot).unwrap().integrity_ok);
    }
}
