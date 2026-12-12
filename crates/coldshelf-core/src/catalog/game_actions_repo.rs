use super::ColdShelfCatalog;
use crate::error::{ColdShelfError, Result};
use crate::game_actions::{validate_game_launch_action, GameLaunchAction, MAX_GAME_LAUNCH_ACTIONS};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};

impl ColdShelfCatalog {
    /// Lists per-game alternative launch actions ordered by `(sort_order ASC, action_id ASC)`.
    pub fn list_game_launch_actions(&self, game_key: &str) -> Result<Vec<GameLaunchAction>> {
        let mut stmt = self.conn.prepare(
            "SELECT action_json FROM game_launch_actions
             WHERE game_key = ?1
             ORDER BY sort_order ASC, action_id ASC",
        )?;
        let rows = stmt.query_map([game_key], |row| row.get::<_, String>(0))?;
        let mut actions = Vec::new();
        for row in rows {
            let raw = row?;
            let action: GameLaunchAction = serde_json::from_str(&raw).map_err(|e| {
                ColdShelfError::InvalidInput(format!("Invalid stored game launch action: {e}"))
            })?;
            actions.push(action);
        }
        Ok(actions)
    }

    /// Reads one alternative launch action by `(game_key, action_id)`.
    pub fn get_game_launch_action(
        &self,
        game_key: &str,
        action_id: &str,
    ) -> Result<Option<GameLaunchAction>> {
        let json: Option<String> = self
            .conn
            .query_row(
                "SELECT action_json FROM game_launch_actions WHERE game_key = ?1 AND action_id = ?2",
                params![game_key, action_id],
                |row| row.get(0),
            )
            .optional()?;
        json.map(|raw| {
            serde_json::from_str::<GameLaunchAction>(&raw).map_err(|e| {
                ColdShelfError::InvalidInput(format!("Invalid stored game launch action: {e}"))
            })
        })
        .transpose()
    }

    /// Validates and persists an alternative launch action for a game copy, returning the updated list.
    pub fn save_game_launch_action(
        &self,
        action: &GameLaunchAction,
    ) -> Result<Vec<GameLaunchAction>> {
        validate_game_launch_action(action)?;
        let game_key = action.game_key.trim();
        let action_id = action.id.trim();

        let existing: Option<i64> = self
            .conn
            .query_row(
                "SELECT 1 FROM game_launch_actions WHERE game_key = ?1 AND action_id = ?2",
                params![game_key, action_id],
                |row| row.get(0),
            )
            .optional()?;

        if existing.is_none() {
            let count: i64 = self.conn.query_row(
                "SELECT COUNT(*) FROM game_launch_actions WHERE game_key = ?1",
                [game_key],
                |row| row.get(0),
            )?;
            if usize::try_from(count).unwrap_or(MAX_GAME_LAUNCH_ACTIONS) >= MAX_GAME_LAUNCH_ACTIONS
            {
                return Err(ColdShelfError::InvalidInput(format!(
                    "A game copy can have at most {MAX_GAME_LAUNCH_ACTIONS} alternative launch actions."
                )));
            }
        }

        let clean = GameLaunchAction {
            id: action_id.to_owned(),
            game_key: game_key.to_owned(),
            label: action.label.trim().to_owned(),
            executable_path: action.executable_path.clone(),
            args: action.args.clone(),
            working_dir: action.working_dir.clone(),
            sort_order: action.sort_order,
        };
        let json = serde_json::to_string(&clean)?;
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO game_launch_actions (game_key, action_id, sort_order, action_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(game_key, action_id) DO UPDATE SET
                sort_order = excluded.sort_order,
                action_json = excluded.action_json,
                updated_at = excluded.updated_at",
            params![clean.game_key, clean.id, i64::from(clean.sort_order), json, now],
        )?;

        self.list_game_launch_actions(game_key)
    }

    /// Deletes one alternative launch action and returns the remaining actions for that game copy.
    pub fn delete_game_launch_action(
        &self,
        game_key: &str,
        action_id: &str,
    ) -> Result<Vec<GameLaunchAction>> {
        self.conn.execute(
            "DELETE FROM game_launch_actions WHERE game_key = ?1 AND action_id = ?2",
            params![game_key, action_id],
        )?;
        self.list_game_launch_actions(game_key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::tempdir;

    #[test]
    fn launch_actions_crud_ordering_and_max_cap_persist_across_reopen() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("catalog.sqlite");
        let catalog = ColdShelfCatalog::open(&db).unwrap();

        let dx12 = GameLaunchAction {
            id: "dx12".to_owned(),
            game_key: "steam:42".to_owned(),
            label: "Launch DX12".to_owned(),
            executable_path: PathBuf::from("bin/game_dx12.exe"),
            args: vec!["-dx12".to_owned(), "--windowed".to_owned()],
            working_dir: Some(PathBuf::from("bin")),
            sort_order: 2,
        };
        let mod_mgr = GameLaunchAction {
            id: "mod-mgr".to_owned(),
            game_key: "steam:42".to_owned(),
            label: "Mod Manager".to_owned(),
            executable_path: PathBuf::from("tools/mods.exe"),
            args: vec![],
            working_dir: None,
            sort_order: 1,
        };

        catalog.save_game_launch_action(&dx12).unwrap();
        let list = catalog.save_game_launch_action(&mod_mgr).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, "mod-mgr");
        assert_eq!(list[1].id, "dx12");

        drop(catalog);
        let catalog = ColdShelfCatalog::open(&db).unwrap();
        let loaded = catalog.get_game_launch_action("steam:42", "dx12").unwrap().unwrap();
        assert_eq!(loaded.args, vec!["-dx12", "--windowed"]);

        // Enforce per-game cap
        for idx in 2..MAX_GAME_LAUNCH_ACTIONS {
            let extra = GameLaunchAction {
                id: format!("act-{idx}"),
                game_key: "steam:42".to_owned(),
                label: format!("Action {idx}"),
                executable_path: PathBuf::from("game.exe"),
                args: vec![],
                working_dir: None,
                sort_order: idx as u32 + 10,
            };
            catalog.save_game_launch_action(&extra).unwrap();
        }
        let overflow = GameLaunchAction {
            id: "act-overflow".to_owned(),
            game_key: "steam:42".to_owned(),
            label: "Overflow".to_owned(),
            executable_path: PathBuf::from("game.exe"),
            args: vec![],
            working_dir: None,
            sort_order: 99,
        };
        assert!(catalog.save_game_launch_action(&overflow).is_err());

        // Existing action update succeeds even at capacity.
        let mut updated_dx12 = dx12.clone();
        updated_dx12.label = "Launch DX12 Updated".to_owned();
        let after_update = catalog.save_game_launch_action(&updated_dx12).unwrap();
        assert_eq!(
            after_update.iter().find(|a| a.id == "dx12").unwrap().label,
            "Launch DX12 Updated"
        );

        let after_delete = catalog.delete_game_launch_action("steam:42", "mod-mgr").unwrap();
        assert_eq!(after_delete.len(), MAX_GAME_LAUNCH_ACTIONS - 1);
        assert!(catalog.get_game_launch_action("steam:42", "mod-mgr").unwrap().is_none());
    }
}
