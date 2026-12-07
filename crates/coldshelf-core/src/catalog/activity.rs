use super::ColdShelfCatalog;
use crate::error::{ColdShelfError, Result};
use crate::model::LocalGameActivity;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use std::collections::{BTreeMap, BTreeSet};

impl ColdShelfCatalog {
    pub fn list_local_activity_executables(&self) -> Result<BTreeMap<String, String>> {
        let mut statement = self.conn.prepare(
            "SELECT game_key, relative_path FROM local_activity_executables ORDER BY game_key",
        )?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut paths = BTreeMap::new();
        for row in rows {
            let (key, path) = row?;
            paths.insert(key, path);
        }
        Ok(paths)
    }

    pub fn set_local_activity_executable(
        &self,
        key: &str,
        relative_path: Option<&str>,
    ) -> Result<()> {
        if key.trim().is_empty() || relative_path.is_some_and(|path| path.trim().is_empty()) {
            return Err(ColdShelfError::InvalidInput(
                "invalid local activity executable".into(),
            ));
        }
        if let Some(path) = relative_path {
            self.conn.execute(
                "INSERT INTO local_activity_executables (game_key, relative_path) VALUES (?1, ?2)
                 ON CONFLICT(game_key) DO UPDATE SET relative_path = excluded.relative_path",
                params![key, path],
            )?;
        } else {
            self.conn.execute(
                "DELETE FROM local_activity_executables WHERE game_key = ?1",
                [key],
            )?;
        }
        Ok(())
    }

    /// Commits observed intervals only; unknown or unobserved time is never inferred.
    pub fn record_local_game_activity(
        &mut self,
        keys: &[String],
        elapsed_millis: u64,
        at: i64,
    ) -> Result<()> {
        let millis = i64::try_from(elapsed_millis)
            .map_err(|_| ColdShelfError::InvalidInput("activity interval is too large".into()))?;
        if millis == 0 || at <= 0 || keys.is_empty() || keys.iter().any(|key| key.trim().is_empty())
        {
            return Err(ColdShelfError::InvalidInput(
                "invalid activity interval".into(),
            ));
        }

        let unique: BTreeSet<_> = keys.iter().collect();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        for key in unique {
            let changed = tx.execute(
                "INSERT INTO local_game_activity (game_key, elapsed_millis, last_played) VALUES (?1, ?2, ?3)
                 ON CONFLICT(game_key) DO UPDATE SET
                    elapsed_millis = local_game_activity.elapsed_millis + excluded.elapsed_millis,
                    last_played = MAX(local_game_activity.last_played, excluded.last_played)
                 WHERE local_game_activity.elapsed_millis <= 9223372036854775807 - excluded.elapsed_millis",
                params![key, millis, at],
            )?;
            if changed != 1 {
                return Err(ColdShelfError::InvalidInput(
                    "activity total overflow".into(),
                ));
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_local_game_activity(&self, key: &str) -> Result<Option<LocalGameActivity>> {
        let result: Option<(i64, i64)> = self
            .conn
            .query_row(
                "SELECT elapsed_millis, last_played FROM local_game_activity WHERE game_key = ?1",
                [key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        result
            .map(|(elapsed, last_played)| {
                let elapsed_millis = u64::try_from(elapsed)
                    .map_err(|_| ColdShelfError::InvalidInput("invalid stored activity".into()))?;
                Ok(LocalGameActivity {
                    elapsed_millis,
                    last_played,
                })
            })
            .transpose()
    }

    pub fn list_local_game_activity(&self) -> Result<BTreeMap<String, LocalGameActivity>> {
        let mut statement = self.conn.prepare(
            "SELECT game_key, elapsed_millis, last_played FROM local_game_activity ORDER BY game_key",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        let mut result = BTreeMap::new();
        for row in rows {
            let (key, elapsed, last_played) = row?;
            let elapsed_millis = u64::try_from(elapsed)
                .map_err(|_| ColdShelfError::InvalidInput("invalid stored activity".into()))?;
            result.insert(
                key,
                LocalGameActivity {
                    elapsed_millis,
                    last_played,
                },
            );
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn executable_choices_persist_per_copy_and_can_be_cleared() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("catalog.sqlite");
        let catalog = ColdShelfCatalog::open(&db).unwrap();
        catalog
            .set_local_activity_executable("steam:42", Some("bin/game.exe"))
            .unwrap();
        catalog
            .set_local_activity_executable("epic:42", Some("game.exe"))
            .unwrap();
        drop(catalog);
        let catalog = ColdShelfCatalog::open(&db).unwrap();
        assert_eq!(
            catalog.list_local_activity_executables().unwrap()["steam:42"],
            "bin/game.exe"
        );
        catalog
            .set_local_activity_executable("steam:42", None)
            .unwrap();
        assert_eq!(catalog.list_local_activity_executables().unwrap().len(), 1);
        assert!(catalog
            .set_local_activity_executable("", Some("game.exe"))
            .is_err());
    }

    #[test]
    fn observed_time_is_deduplicated_and_persists_without_replacing_newer_date() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("catalog.sqlite");
        let mut catalog = ColdShelfCatalog::open(&path).unwrap();
        assert_eq!(catalog.get_local_game_activity("steam:42").unwrap(), None);
        catalog
            .record_local_game_activity(&["steam:42".into(), "steam:42".into()], 1000, 100)
            .unwrap();
        catalog
            .record_local_game_activity(&["steam:42".into()], 500, 90)
            .unwrap();
        drop(catalog);
        let catalog = ColdShelfCatalog::open(&path).unwrap();
        assert_eq!(
            catalog.get_local_game_activity("steam:42").unwrap(),
            Some(LocalGameActivity {
                elapsed_millis: 1500,
                last_played: 100
            }),
        );
    }

    #[test]
    fn invalid_intervals_and_overflow_do_not_partially_update_other_games() {
        let dir = tempdir().unwrap();
        let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
        assert!(catalog
            .record_local_game_activity(&["steam:42".into()], 0, 100)
            .is_err());
        assert!(catalog
            .record_local_game_activity(&["".into()], 1, 100)
            .is_err());
        assert!(catalog
            .record_local_game_activity(&["steam:42".into()], 1, 0)
            .is_err());
        catalog
            .record_local_game_activity(&["steam:42".into()], i64::MAX as u64, 100)
            .unwrap();
        assert!(catalog
            .record_local_game_activity(&["gog:1".into(), "steam:42".into()], 1, 101)
            .is_err());
        assert_eq!(catalog.get_local_game_activity("gog:1").unwrap(), None);
        assert_eq!(
            catalog
                .get_local_game_activity("steam:42")
                .unwrap()
                .unwrap()
                .elapsed_millis,
            i64::MAX as u64
        );
    }

    #[test]
    fn listing_activity_preserves_copy_identity_and_excludes_unknown_games() {
        let dir = tempdir().unwrap();
        let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
        assert!(catalog.list_local_game_activity().unwrap().is_empty());
        catalog
            .record_local_game_activity(&["steam:42".into()], 1000, 100)
            .unwrap();
        catalog
            .record_local_game_activity(&["gog:42".into()], 500, 101)
            .unwrap();
        let activity = catalog.list_local_game_activity().unwrap();
        assert_eq!(activity.len(), 2);
        assert_eq!(
            activity["steam:42"],
            LocalGameActivity {
                elapsed_millis: 1000,
                last_played: 100
            }
        );
        assert_eq!(
            activity["gog:42"],
            LocalGameActivity {
                elapsed_millis: 500,
                last_played: 101
            }
        );
        assert!(!activity.contains_key("manual:missing"));
    }
}
