//! SQLite `verified_save_locations` repository storing user-verified save files and folders per game.

use super::ColdShelfCatalog;
use crate::error::{ColdShelfError, Result};
use crate::stores::discovery::normalize_path_key;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VerifiedSaveLocation {
    pub game_key: String,
    pub path: PathBuf,
    pub verified_at: String,
    pub exists: bool,
    pub is_directory: bool,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub file_count: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub size_bytes: u64,
}

fn is_reparse_point(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

fn inspect_verified_path(path: &Path) -> (bool, bool, u64, u64) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return (false, false, 0, 0);
    };
    if meta.file_type().is_symlink() || is_reparse_point(&meta) {
        return (false, false, 0, 0);
    }
    if meta.is_file() {
        return (true, false, 1, meta.len());
    }
    if !meta.is_dir() {
        return (false, false, 0, 0);
    }
    let mut file_count = 0u64;
    let mut size_bytes = 0u64;
    for entry in WalkDir::new(path).follow_links(false) {
        let Ok(entry) = entry else {
            return (false, true, file_count, size_bytes);
        };
        if entry.file_type().is_symlink() {
            continue;
        }
        if entry.file_type().is_file() {
            if let Ok(entry_meta) = fs::symlink_metadata(entry.path()) {
                if !is_reparse_point(&entry_meta) {
                    file_count = file_count.saturating_add(1);
                    size_bytes = size_bytes.saturating_add(entry_meta.len());
                    if file_count > crate::restore::saves::MAX_FILES as u64 {
                        break;
                    }
                }
            }
        }
    }
    (true, true, file_count, size_bytes)
}

fn validated_path_and_key(path: &Path) -> Result<(String, String)> {
    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return Err(ColdShelfError::InvalidPath(
            "Verified save location must be an absolute path without parent traversal".into(),
        ));
    }
    let path_str = path.to_str().ok_or_else(|| {
        ColdShelfError::InvalidPath("Verified save location path is not valid UTF-8".into())
    })?;
    let key_source = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    Ok((normalize_path_key(&key_source), path_str.to_owned()))
}

impl ColdShelfCatalog {
    /// Lists persisted user-verified save locations for `game_key`, inspecting current disk presence.
    pub fn list_verified_save_locations(&self, game_key: &str) -> Result<Vec<VerifiedSaveLocation>> {
        let key = game_key.trim();
        if key.is_empty() {
            return Ok(Vec::new());
        }
        let mut stmt = self.conn.prepare(
            "SELECT path, verified_at FROM verified_save_locations
             WHERE game_key = ?1
             ORDER BY verified_at DESC, path ASC",
        )?;
        let rows = stmt.query_map(params![key], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (path_str, verified_at) = row?;
            let path = PathBuf::from(path_str);
            let (exists, is_directory, file_count, size_bytes) = inspect_verified_path(&path);
            out.push(VerifiedSaveLocation {
                game_key: key.to_owned(),
                path,
                verified_at,
                exists,
                is_directory,
                file_count,
                size_bytes,
            });
        }
        Ok(out)
    }

    /// Saves or refreshes a user-verified save location for `game_key`.
    pub fn save_verified_save_location(
        &self,
        game_key: &str,
        path: &Path,
    ) -> Result<VerifiedSaveLocation> {
        let key = game_key.trim();
        if key.is_empty() {
            return Err(ColdShelfError::InvalidInput(
                "Game key is required to save a verified save location".into(),
            ));
        }
        let (path_key, path_str) = validated_path_and_key(path)?;
        let verified_at = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT OR REPLACE INTO verified_save_locations (game_key, path_key, path, verified_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![key, path_key, path_str, verified_at],
        )?;
        let stored_path = PathBuf::from(path_str);
        let (exists, is_directory, file_count, size_bytes) = inspect_verified_path(&stored_path);
        Ok(VerifiedSaveLocation {
            game_key: key.to_owned(),
            path: stored_path,
            verified_at,
            exists,
            is_directory,
            file_count,
            size_bytes,
        })
    }

    /// Removes a remembered verified save location without modifying any files on disk.
    pub fn remove_verified_save_location(&self, game_key: &str, path: &Path) -> Result<bool> {
        let key = game_key.trim();
        if key.is_empty() {
            return Ok(false);
        }
        let raw_key = normalize_path_key(path);
        let canonical_key = fs::canonicalize(path)
            .map(|p| normalize_path_key(&p))
            .unwrap_or_else(|_| raw_key.clone());
        let raw_str = path.to_string_lossy();
        let removed = self.conn.execute(
            "DELETE FROM verified_save_locations
             WHERE game_key = ?1 AND (path_key = ?2 OR path_key = ?3 OR path = ?4)",
            params![key, raw_key, canonical_key, raw_str.as_ref()],
        )?;
        Ok(removed > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn saves_lists_detects_missing_and_removes_without_deleting_files() {
        let dir = tempdir().unwrap();
        let catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
        let save_dir = dir.path().join("MySaves");
        fs::create_dir_all(&save_dir).unwrap();
        fs::write(save_dir.join("slot1.sav"), b"save-data-1").unwrap();

        let saved = catalog
            .save_verified_save_location("gog:1163487128", &save_dir)
            .unwrap();
        assert!(saved.exists);
        assert!(saved.is_directory);
        assert_eq!(saved.file_count, 1);
        assert_eq!(saved.size_bytes, 11);

        // Equivalent trailing-slash variant updates the same record without duplicating.
        let slash_variant = PathBuf::from(format!("{}/", save_dir.display()));
        catalog
            .save_verified_save_location("gog:1163487128", &slash_variant)
            .unwrap();
        let list = catalog
            .list_verified_save_locations("gog:1163487128")
            .unwrap();
        assert_eq!(list.len(), 1);

        // Deleting the folder on disk makes the verified entry visibly missing.
        fs::remove_dir_all(&save_dir).unwrap();
        let missing_list = catalog
            .list_verified_save_locations("gog:1163487128")
            .unwrap();
        assert_eq!(missing_list.len(), 1);
        assert!(!missing_list[0].exists);
        assert_eq!(missing_list[0].file_count, 0);

        // Removing the record only forgets it in SQLite.
        let other_file = dir.path().join("keep.sav");
        fs::write(&other_file, b"keep-me").unwrap();
        catalog
            .save_verified_save_location("gog:1163487128", &other_file)
            .unwrap();
        assert!(catalog
            .remove_verified_save_location("gog:1163487128", &other_file)
            .unwrap());
        assert!(other_file.is_file());
        assert_eq!(
            catalog
                .list_verified_save_locations("gog:1163487128")
                .unwrap()
                .len(),
            1
        );

        // Snapshot schema validation accepts verified_save_locations.
        let snapshot = dir.path().join("snapshot.sqlite");
        catalog.snapshot_to(&snapshot).unwrap();
        ColdShelfCatalog::snapshot_personal_artwork_references(&snapshot).unwrap();
    }
}
