//! Personal data is stored per store copy so regrouping never discards it.

use super::ColdShelfCatalog;
use crate::error::{ColdShelfError, Result};
use crate::model::{PersonalGameCopy, PersonalGameData, PersonalGamePatch, PersonalGameRevision};
use rusqlite::{params, OptionalExtension, Transaction, TransactionBehavior};
use std::collections::BTreeSet;

const MAX_PERSONAL_LABEL_LEN: usize = 120;

fn validate_optional_label(value: Option<&str>, field_name: &str) -> Result<Option<String>> {
    match value {
        None => Ok(None),
        Some(raw) => {
            if raw.bytes().any(|b| b == 0 || b == b'\r' || b == b'\n') {
                return Err(ColdShelfError::InvalidInput(format!(
                    "{field_name} contains disallowed control characters"
                )));
            }
            let trimmed = raw.trim();
            if trimmed.chars().count() > MAX_PERSONAL_LABEL_LEN {
                return Err(ColdShelfError::InvalidInput(format!(
                    "{field_name} cannot exceed {MAX_PERSONAL_LABEL_LEN} characters"
                )));
            }
            if trimmed.is_empty() {
                Ok(None)
            } else {
                Ok(Some(trimmed.to_owned()))
            }
        }
    }
}

fn validate_personal_data(data: &PersonalGameData) -> Result<PersonalGameData> {
    if let Some(rating) = data.rating {
        if !(1..=5).contains(&rating) {
            return Err(ColdShelfError::InvalidInput(
                "personal rating must be between 1 and 5".into(),
            ));
        }
    }
    let mut normalized = data.clone();
    normalized.platform_label = validate_optional_label(
        data.platform_label.as_deref(),
        "platform label",
    )?;
    normalized.edition = validate_optional_label(data.edition.as_deref(), "edition")?;
    Ok(normalized)
}

fn validate_keys(keys: &[String]) -> Result<Vec<String>> {
    if keys.is_empty() {
        return Err(ColdShelfError::InvalidInput(
            "no game copies selected".into(),
        ));
    }
    let mut unique = BTreeSet::new();
    for key in keys {
        let Some((store, id)) = key.split_once(':') else {
            return Err(ColdShelfError::InvalidInput("invalid game key".into()));
        };
        if !matches!(
            store,
            "steam"
                | "gog"
                | "epic"
                | "amazon"
                | "ea"
                | "ubisoft"
                | "xbox"
                | "playstation"
                | "manual"
        ) || id.trim().is_empty()
            || id != id.trim()
        {
            return Err(ColdShelfError::InvalidInput("invalid game key".into()));
        }
        unique.insert(key.clone());
    }
    Ok(unique.into_iter().collect())
}

fn read_copies(tx: &Transaction<'_>, keys: &[String]) -> Result<Vec<PersonalGameCopy>> {
    let mut statement = tx.prepare("SELECT data_json FROM personal_games WHERE game_key = ?1")?;
    keys.iter()
        .map(|key| {
            let json: Option<String> = statement.query_row([key], |row| row.get(0)).optional()?;
            Ok(PersonalGameCopy {
                game_key: key.clone(),
                data: json.map(|value| serde_json::from_str(&value)).transpose()?,
            })
        })
        .collect()
}

fn check_group_membership(tx: &Transaction<'_>, keys: &[String]) -> Result<()> {
    let has_snapshot: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM personal_group_snapshot WHERE id = 1)",
        [],
        |row| row.get(0),
    )?;
    if !has_snapshot {
        return Ok(());
    }

    let expected = serde_json::to_string(keys)?;
    let mut statement =
        tx.prepare("SELECT members_json FROM personal_group_membership WHERE game_key = ?1")?;
    for key in keys {
        let current: Option<String> = statement.query_row([key], |row| row.get(0)).optional()?;
        if current.as_deref() != Some(expected.as_str()) {
            return Err(ColdShelfError::PersonalDataConflict);
        }
    }
    Ok(())
}

fn preserve_previous(
    tx: &Transaction<'_>,
    copy: &PersonalGameCopy,
    next: &PersonalGameData,
) -> Result<()> {
    if let Some(previous) = copy.data.as_ref().filter(|previous| *previous != next) {
        tx.execute(
            "INSERT INTO personal_game_history (game_key, data_json, saved_at) VALUES (?1, ?2, unixepoch())",
            params![copy.game_key, serde_json::to_string(previous)?],
        )?;
    }
    Ok(())
}

fn reconcile_group(tx: &Transaction<'_>, keys: &[String]) -> Result<Vec<PersonalGameCopy>> {
    let mut copies = read_copies(tx, keys)?;
    let values: Vec<&PersonalGameData> = copies
        .iter()
        .filter_map(|copy| copy.data.as_ref())
        .collect();
    let unique = values
        .first()
        .filter(|first| values.iter().all(|value| *value == **first))
        .copied()
        .cloned();
    if let Some(data) = unique {
        let json = serde_json::to_string(&data)?;
        for copy in &mut copies {
            if copy.data.is_none() {
                tx.execute(
                    "INSERT INTO personal_games (game_key, data_json) VALUES (?1, ?2)",
                    params![copy.game_key, json],
                )?;
                copy.data = Some(data.clone());
            }
        }
    }
    Ok(copies)
}

impl ColdShelfCatalog {
    /// Synchronizes unambiguous group data to newly discovered copies.
    /// Conflicting values are returned unchanged for explicit user resolution.
    pub fn reconcile_personal_game_group(
        &mut self,
        keys: &[String],
    ) -> Result<Vec<PersonalGameCopy>> {
        let keys = validate_keys(keys)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        check_group_membership(&tx, &keys)?;
        let copies = reconcile_group(&tx, &keys)?;
        tx.commit()?;
        Ok(copies)
    }

    /// Remembers unambiguous data on all members before presentation groups can change.
    pub fn reconcile_personal_game_groups(
        &mut self,
        groups: &[Vec<String>],
    ) -> Result<Vec<Vec<PersonalGameCopy>>> {
        let keys = groups
            .iter()
            .map(|group| validate_keys(group))
            .collect::<Result<Vec<_>>>()?;
        let mut all_keys = BTreeSet::new();
        if keys
            .iter()
            .flatten()
            .any(|key| !all_keys.insert(key.clone()))
        {
            return Err(ColdShelfError::InvalidInput("duplicate game key".into()));
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT OR IGNORE INTO personal_group_snapshot (id) VALUES (1)",
            [],
        )?;
        tx.execute("DELETE FROM personal_group_membership", [])?;
        {
            let mut statement = tx.prepare(
                "INSERT INTO personal_group_membership (game_key, members_json) VALUES (?1, ?2)",
            )?;
            for group in &keys {
                let members = serde_json::to_string(group)?;
                for key in group {
                    statement.execute(params![key, members])?;
                }
            }
        }
        let has_personal_data: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM personal_games LIMIT 1)",
            [],
            |row| row.get(0),
        )?;
        let mut results = Vec::with_capacity(keys.len());
        for group in keys {
            results.push(if has_personal_data {
                reconcile_group(&tx, &group)?
                    .into_iter()
                    .filter(|copy| copy.data.is_some())
                    .collect()
            } else {
                Vec::new()
            });
        }
        tx.commit()?;
        Ok(results)
    }

    /// Saves only if every selected copy still matches the version shown to the user.
    pub fn save_personal_game_group(
        &mut self,
        expected: &[PersonalGameCopy],
        data: &PersonalGameData,
    ) -> Result<()> {
        let data = validate_personal_data(data)?;
        let keys = validate_keys(
            &expected
                .iter()
                .map(|copy| copy.game_key.clone())
                .collect::<Vec<_>>(),
        )?;
        if keys.len() != expected.len() {
            return Err(ColdShelfError::InvalidInput("duplicate game key".into()));
        }
        let mut expected = expected.to_vec();
        expected.sort_by(|a, b| a.game_key.cmp(&b.game_key));
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        check_group_membership(&tx, &keys)?;
        if read_copies(&tx, &keys)? != expected {
            return Err(ColdShelfError::PersonalDataConflict);
        }
        let json = serde_json::to_string(&data)?;
        for (key, previous) in keys.into_iter().zip(&expected) {
            preserve_previous(&tx, previous, &data)?;
            tx.execute(
                "INSERT INTO personal_games (game_key, data_json) VALUES (?1, ?2)
                 ON CONFLICT(game_key) DO UPDATE SET data_json = excluded.data_json",
                params![key, json],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Applies selected fields atomically, preserving unselected fields for each group.
    pub fn patch_personal_game_groups(
        &mut self,
        groups: &[Vec<PersonalGameCopy>],
        patch: &PersonalGamePatch,
    ) -> Result<Vec<PersonalGameCopy>> {
        if groups.is_empty()
            || (patch.favorite.is_none()
                && patch.play_status.is_none()
                && patch.tags.is_none()
                && patch.collections.is_none()
                && patch.platform_label.is_none()
                && patch.edition.is_none()
                && patch.rating.is_none())
        {
            return Err(ColdShelfError::InvalidInput(
                "no groups or changes selected".into(),
            ));
        }
        if let Some(rating) = patch.rating {
            if rating > 5 {
                return Err(ColdShelfError::InvalidInput(
                    "personal rating must be between 1 and 5 (or 0 to clear)".into(),
                ));
            }
        }
        let parsed_platform = patch
            .platform_label
            .as_deref()
            .map(|raw| validate_optional_label(Some(raw), "platform label"))
            .transpose()?;
        let parsed_edition = patch
            .edition
            .as_deref()
            .map(|raw| validate_optional_label(Some(raw), "edition"))
            .transpose()?;
        let mut all_keys = BTreeSet::new();
        let mut normalized = Vec::with_capacity(groups.len());
        for group in groups {
            let keys = validate_keys(
                &group
                    .iter()
                    .map(|copy| copy.game_key.clone())
                    .collect::<Vec<_>>(),
            )?;
            if keys.len() != group.len() || keys.iter().any(|key| !all_keys.insert(key.clone())) {
                return Err(ColdShelfError::InvalidInput("duplicate game key".into()));
            }
            let mut expected = group.clone();
            expected.sort_by(|a, b| a.game_key.cmp(&b.game_key));
            normalized.push((keys, expected));
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut changed = Vec::new();
        for (keys, expected) in normalized {
            check_group_membership(&tx, &keys)?;
            if read_copies(&tx, &keys)? != expected {
                return Err(ColdShelfError::PersonalDataConflict);
            }
            let mut values = expected.iter().filter_map(|copy| copy.data.as_ref());
            let mut data = values.next().cloned().unwrap_or_default();
            if values.any(|value| *value != data) {
                return Err(ColdShelfError::PersonalDataConflict);
            }
            if let Some(value) = patch.favorite {
                data.favorite = value;
            }
            if let Some(value) = patch.play_status {
                data.play_status = value;
            }
            if let Some(value) = &patch.tags {
                data.tags = value.clone();
            }
            if let Some(value) = &patch.collections {
                data.collections = value.clone();
            }
            if let Some(ref platform_update) = parsed_platform {
                data.platform_label = platform_update.clone();
            }
            if let Some(ref edition_update) = parsed_edition {
                data.edition = edition_update.clone();
            }
            if let Some(rating) = patch.rating {
                data.rating = if rating == 0 { None } else { Some(rating) };
            }
            let json = serde_json::to_string(&data)?;
            for (key, previous) in keys.into_iter().zip(&expected) {
                preserve_previous(&tx, previous, &data)?;
                tx.execute(
                    "INSERT INTO personal_games (game_key, data_json) VALUES (?1, ?2)
                     ON CONFLICT(game_key) DO UPDATE SET data_json = excluded.data_json",
                    params![key, json],
                )?;
                changed.push(PersonalGameCopy {
                    game_key: key,
                    data: Some(data.clone()),
                });
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Returns preserved versions for the selected game copies, newest first.
    pub fn personal_game_history(&mut self, keys: &[String]) -> Result<Vec<PersonalGameRevision>> {
        let keys = validate_keys(keys)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        check_group_membership(&tx, &keys)?;
        let mut revisions = Vec::new();
        {
            let mut statement = tx.prepare(
                "SELECT id, saved_at, data_json FROM personal_game_history WHERE game_key = ?1 ORDER BY id DESC",
            )?;
            for key in keys {
                let rows = statement.query_map([&key], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })?;
                for row in rows {
                    let (id, saved_at, data) = row?;
                    revisions.push(PersonalGameRevision {
                        id,
                        game_key: key.clone(),
                        saved_at,
                        data: serde_json::from_str(&data)?,
                    });
                }
            }
        }
        revisions.sort_by_key(|revision| std::cmp::Reverse(revision.id));
        tx.commit()?;
        Ok(revisions)
    }
}
