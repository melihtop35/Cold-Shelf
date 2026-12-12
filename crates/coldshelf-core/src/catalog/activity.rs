use super::ColdShelfCatalog;
use crate::error::{ColdShelfError, Result};
use crate::model::LocalGameActivity;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path};

pub const MAX_ADDITIONAL_EXECUTABLES: usize = 8;
pub const MAX_IGNORED_EXECUTABLES: usize = 16;
pub const DEFAULT_ACTIVITY_POLL_SECONDS: u64 = 5;
pub const DEFAULT_ACTIVITY_MAX_GAP_SECONDS: u64 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ProcessTrackingMode {
    #[default]
    Automatic,
    DirectOnly,
    LauncherToChild,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LocalActivityTrackingConfig {
    pub game_key: String,
    #[serde(default)]
    pub tracking_mode: ProcessTrackingMode,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub primary_executable: Option<String>,
    #[serde(default)]
    pub additional_executables: Vec<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub launcher_executable: Option<String>,
    #[serde(default)]
    pub ignored_executables: Vec<String>,
    #[serde(default)]
    pub allow_external_children: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LocalActivityTrackingStatus {
    pub config: LocalActivityTrackingConfig,
    pub validation_warnings: Vec<String>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub poll_interval_seconds: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub max_gap_seconds: u64,
}

fn contains_control_chars(value: &str) -> bool {
    value.bytes().any(|b| b == 0 || b == b'\r' || b == b'\n')
}

fn normalize_relative_entry(raw: &str, allow_bare_name: bool) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || contains_control_chars(trimmed) {
        return Err(ColdShelfError::InvalidInput(
            "Executable entry cannot be empty or contain control characters.".into(),
        ));
    }
    let normalized = trimmed.replace('\\', "/");
    let stripped = normalized.trim_start_matches("./").trim_end_matches('/');
    if stripped.is_empty() {
        return Err(ColdShelfError::InvalidInput(
            "Executable path cannot be empty.".into(),
        ));
    }
    if stripped.starts_with('/') || stripped.starts_with("//") {
        return Err(ColdShelfError::InvalidPath(
            "Executable path must be relative to the install folder.".into(),
        ));
    }
    // Reject Windows drive-letter prefixes such as "C:foo" or "C:/foo".
    let bytes = stripped.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(ColdShelfError::InvalidPath(
            "Executable path must be relative to the install folder.".into(),
        ));
    }
    let path = Path::new(stripped);
    if path.is_absolute()
        || path
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(ColdShelfError::InvalidPath(
            "Executable path cannot be absolute or contain '..'.".into(),
        ));
    }
    if !allow_bare_name && stripped == "." {
        return Err(ColdShelfError::InvalidPath(
            "Executable path cannot refer to the directory root.".into(),
        ));
    }
    Ok(stripped.to_owned())
}

fn dedup_relative_list(items: Vec<String>, limit: usize, label: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for raw in items {
        if raw.trim().is_empty() {
            continue;
        }
        let clean = normalize_relative_entry(&raw, true)?;
        let fold = clean.to_ascii_lowercase();
        if seen.insert(fold) {
            if out.len() >= limit {
                return Err(ColdShelfError::InvalidInput(format!(
                    "{label} cannot exceed {limit} entries."
                )));
            }
            out.push(clean);
        }
    }
    Ok(out)
}

/// Validates and normalizes a `LocalActivityTrackingConfig` without reading files from disk.
pub fn validate_and_normalize_tracking_config(
    config: &LocalActivityTrackingConfig,
) -> Result<LocalActivityTrackingConfig> {
    let game_key = config.game_key.trim();
    if game_key.is_empty() || game_key.len() > 256 || contains_control_chars(game_key) {
        return Err(ColdShelfError::InvalidInput(
            "Invalid game key for activity tracking configuration.".into(),
        ));
    }

    let primary_executable = config
        .primary_executable
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| normalize_relative_entry(s, false))
        .transpose()?;

    let launcher_executable = config
        .launcher_executable
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| normalize_relative_entry(s, false))
        .transpose()?;

    let additional_executables = dedup_relative_list(
        config.additional_executables.clone(),
        MAX_ADDITIONAL_EXECUTABLES,
        "Additional tracked executables",
    )?;

    let ignored_executables = dedup_relative_list(
        config.ignored_executables.clone(),
        MAX_IGNORED_EXECUTABLES,
        "Ignored executables",
    )?;

    Ok(LocalActivityTrackingConfig {
        game_key: game_key.to_owned(),
        tracking_mode: config.tracking_mode,
        primary_executable,
        additional_executables,
        launcher_executable,
        ignored_executables,
        allow_external_children: config.allow_external_children,
    })
}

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
            let normalized = normalize_relative_entry(path, false)?;
            self.conn.execute(
                "INSERT INTO local_activity_executables (game_key, relative_path) VALUES (?1, ?2)
                 ON CONFLICT(game_key) DO UPDATE SET relative_path = excluded.relative_path",
                params![key, normalized],
            )?;
            if let Some(mut existing) = self.get_stored_tracking_config(key)? {
                existing.primary_executable = Some(normalized);
                self.upsert_tracking_config_row(&existing)?;
            }
        } else {
            self.conn.execute(
                "DELETE FROM local_activity_executables WHERE game_key = ?1",
                [key],
            )?;
            if let Some(mut existing) = self.get_stored_tracking_config(key)? {
                existing.primary_executable = None;
                self.upsert_tracking_config_row(&existing)?;
            }
        }
        Ok(())
    }

    fn get_stored_tracking_config(&self, key: &str) -> Result<Option<LocalActivityTrackingConfig>> {
        let json: Option<String> = self
            .conn
            .query_row(
                "SELECT config_json FROM local_activity_configs WHERE game_key = ?1",
                [key],
                |row| row.get(0),
            )
            .optional()?;
        json.map(|raw| {
            serde_json::from_str::<LocalActivityTrackingConfig>(&raw).map_err(|e| {
                ColdShelfError::InvalidInput(format!("Invalid stored tracking config: {e}"))
            })
        })
        .transpose()
    }

    fn upsert_tracking_config_row(&self, config: &LocalActivityTrackingConfig) -> Result<()> {
        let json = serde_json::to_string(config)?;
        let now = chrono::Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO local_activity_configs (game_key, config_json, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(game_key) DO UPDATE SET
                config_json = excluded.config_json,
                updated_at = excluded.updated_at",
            params![config.game_key, json, now],
        )?;
        Ok(())
    }

    /// Reads the effective local process tracking config for `game_key`, merging any legacy
    /// `local_activity_executables` entry when no dedicated config row exists yet.
    pub fn get_activity_tracking_config(
        &self,
        game_key: &str,
    ) -> Result<Option<LocalActivityTrackingConfig>> {
        if let Some(cfg) = self.get_stored_tracking_config(game_key)? {
            return Ok(Some(cfg));
        }
        let legacy: Option<String> = self
            .conn
            .query_row(
                "SELECT relative_path FROM local_activity_executables WHERE game_key = ?1",
                [game_key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(legacy.map(|primary| LocalActivityTrackingConfig {
            game_key: game_key.to_owned(),
            tracking_mode: ProcessTrackingMode::Automatic,
            primary_executable: Some(primary),
            additional_executables: Vec::new(),
            launcher_executable: None,
            ignored_executables: Vec::new(),
            allow_external_children: false,
        }))
    }

    /// Returns all effective tracking configurations indexed by `game_key`, merging legacy
    /// `local_activity_executables` rows with explicit `local_activity_configs` rows.
    pub fn all_activity_tracking_configs(
        &self,
    ) -> Result<HashMap<String, LocalActivityTrackingConfig>> {
        let mut map = HashMap::new();
        for (key, rel) in self.list_local_activity_executables()? {
            map.insert(
                key.clone(),
                LocalActivityTrackingConfig {
                    game_key: key,
                    tracking_mode: ProcessTrackingMode::Automatic,
                    primary_executable: Some(rel),
                    additional_executables: Vec::new(),
                    launcher_executable: None,
                    ignored_executables: Vec::new(),
                    allow_external_children: false,
                },
            );
        }

        let mut stmt = self
            .conn
            .prepare("SELECT game_key, config_json FROM local_activity_configs")?;
        let rows = stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
        for row in rows {
            let (key, raw) = row?;
            if let Ok(mut cfg) = serde_json::from_str::<LocalActivityTrackingConfig>(&raw) {
                if cfg.game_key.trim().is_empty() {
                    cfg.game_key = key.clone();
                }
                map.insert(key, cfg);
            }
        }
        Ok(map)
    }

    /// Validates, saves, and synchronizes a `LocalActivityTrackingConfig`.
    pub fn save_activity_tracking_config(
        &self,
        config: &LocalActivityTrackingConfig,
    ) -> Result<LocalActivityTrackingConfig> {
        let clean = validate_and_normalize_tracking_config(config)?;
        self.upsert_tracking_config_row(&clean)?;
        if let Some(primary) = &clean.primary_executable {
            self.conn.execute(
                "INSERT INTO local_activity_executables (game_key, relative_path) VALUES (?1, ?2)
                 ON CONFLICT(game_key) DO UPDATE SET relative_path = excluded.relative_path",
                params![clean.game_key, primary],
            )?;
        } else {
            self.conn.execute(
                "DELETE FROM local_activity_executables WHERE game_key = ?1",
                [&clean.game_key],
            )?;
        }
        Ok(clean)
    }

    /// Clears all process tracking overrides (advanced config and primary executable) for `game_key`.
    pub fn clear_activity_tracking_config(&self, game_key: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM local_activity_configs WHERE game_key = ?1",
            [game_key],
        )?;
        self.conn.execute(
            "DELETE FROM local_activity_executables WHERE game_key = ?1",
            [game_key],
        )?;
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
    fn tracking_config_falls_back_to_legacy_executable_and_syncs_bidirectionally() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("catalog.sqlite");
        let catalog = ColdShelfCatalog::open(&db).unwrap();

        // Legacy executable shows up via get_activity_tracking_config and all_activity_tracking_configs.
        catalog
            .set_local_activity_executable("steam:100", Some("bin\\MainGame.exe"))
            .unwrap();
        let loaded = catalog.get_activity_tracking_config("steam:100").unwrap().unwrap();
        assert_eq!(loaded.tracking_mode, ProcessTrackingMode::Automatic);
        assert_eq!(loaded.primary_executable.as_deref(), Some("bin/MainGame.exe"));

        // Save advanced LauncherToChild config and confirm legacy table syncs too.
        let saved = catalog
            .save_activity_tracking_config(&LocalActivityTrackingConfig {
                game_key: "steam:100".to_owned(),
                tracking_mode: ProcessTrackingMode::LauncherToChild,
                primary_executable: Some("./bin/dx12.exe".to_owned()),
                additional_executables: vec!["bin/dx11.exe".to_owned(), "BIN/DX11.exe".to_owned()],
                launcher_executable: Some("launcher/paradox-launcher.exe".to_owned()),
                ignored_executables: vec!["crashpad_handler.exe".to_owned()],
                allow_external_children: true,
            })
            .unwrap();
        assert_eq!(saved.primary_executable.as_deref(), Some("bin/dx12.exe"));
        assert_eq!(saved.additional_executables, vec!["bin/dx11.exe"]);
        assert_eq!(
            catalog.list_local_activity_executables().unwrap()["steam:100"],
            "bin/dx12.exe"
        );

        let all = catalog.all_activity_tracking_configs().unwrap();
        assert_eq!(all["steam:100"].tracking_mode, ProcessTrackingMode::LauncherToChild);
        assert_eq!(
            all["steam:100"].launcher_executable.as_deref(),
            Some("launcher/paradox-launcher.exe")
        );

        // Updating legacy executable preserves advanced fields.
        catalog
            .set_local_activity_executable("steam:100", Some("bin/dx12-alt.exe"))
            .unwrap();
        let updated = catalog.get_activity_tracking_config("steam:100").unwrap().unwrap();
        assert_eq!(updated.tracking_mode, ProcessTrackingMode::LauncherToChild);
        assert_eq!(updated.primary_executable.as_deref(), Some("bin/dx12-alt.exe"));

        // Clear wipes both tables.
        catalog.clear_activity_tracking_config("steam:100").unwrap();
        assert!(catalog.get_activity_tracking_config("steam:100").unwrap().is_none());
        assert!(!catalog.list_local_activity_executables().unwrap().contains_key("steam:100"));
    }

    #[test]
    fn tracking_config_rejects_traversal_and_absolute_paths() {
        let base = LocalActivityTrackingConfig {
            game_key: "gog:9".to_owned(),
            ..Default::default()
        };
        assert!(validate_and_normalize_tracking_config(&LocalActivityTrackingConfig {
            primary_executable: Some("../evil.exe".to_owned()),
            ..base.clone()
        })
        .is_err());
        assert!(validate_and_normalize_tracking_config(&LocalActivityTrackingConfig {
            launcher_executable: Some("C:/Games/launcher.exe".to_owned()),
            ..base.clone()
        })
        .is_err());
        assert!(validate_and_normalize_tracking_config(&LocalActivityTrackingConfig {
            ignored_executables: vec!["/usr/bin/helper".to_owned()],
            ..base
        })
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
