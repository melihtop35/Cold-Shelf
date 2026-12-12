use super::ColdShelfCatalog;
use crate::emulators::EmulatorGameLaunchOverride;
use crate::error::{ColdShelfError, Result};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use std::collections::BTreeMap;

impl ColdShelfCatalog {
    /// Reads an optional per-game emulator launch override by `game_key` (`manual:emu-...`).
    pub fn get_emulator_game_config(
        &self,
        game_key: &str,
    ) -> Result<Option<EmulatorGameLaunchOverride>> {
        let row: Option<String> = self
            .conn
            .query_row(
                "SELECT config_json FROM emulator_game_configs WHERE game_key = ?1",
                params![game_key],
                |row| row.get(0),
            )
            .optional()?;
        row.map(|raw| serde_json::from_str::<EmulatorGameLaunchOverride>(&raw))
            .transpose()
            .map_err(Into::into)
    }

    /// Validates and persists a per-game emulator launch override.
    pub fn upsert_emulator_game_config(&self, config: &EmulatorGameLaunchOverride) -> Result<()> {
        config.validate().map_err(ColdShelfError::InvalidInput)?;
        let json = serde_json::to_string(config)?;
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO emulator_game_configs (game_key, config_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(game_key) DO UPDATE SET
                config_json = excluded.config_json,
                updated_at = excluded.updated_at",
            params![config.game_key, json, now],
        )?;
        Ok(())
    }

    /// Removes a per-game emulator launch override, returning whether a row was deleted.
    pub fn delete_emulator_game_config(&self, game_key: &str) -> Result<bool> {
        let deleted = self.conn.execute(
            "DELETE FROM emulator_game_configs WHERE game_key = ?1",
            params![game_key],
        )?;
        Ok(deleted > 0)
    }

    /// Lists all persisted per-game emulator launch overrides keyed by `game_key`.
    pub fn list_emulator_game_configs(&self) -> Result<BTreeMap<String, EmulatorGameLaunchOverride>> {
        let mut stmt = self
            .conn
            .prepare("SELECT game_key, config_json FROM emulator_game_configs")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut out = BTreeMap::new();
        for row in rows {
            let (key, raw) = row?;
            if let Ok(parsed) = serde_json::from_str::<EmulatorGameLaunchOverride>(&raw) {
                out.insert(key, parsed);
            }
        }
        Ok(out)
    }
}
