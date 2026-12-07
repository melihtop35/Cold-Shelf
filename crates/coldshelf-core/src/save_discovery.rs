use crate::error::{ColdShelfError, Result};
use crate::model::{GameEntry, StoreKind};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SaveCandidate {
    pub path: PathBuf,
    pub source: String,
    pub confidence: String,
}

pub fn discover_save_candidates(game: &GameEntry, configured_steam_paths: &[PathBuf]) -> Result<Vec<SaveCandidate>> {
    if game.store != StoreKind::Steam || game.store_app_id.is_empty() || !game.store_app_id.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(Vec::new());
    }

    let mut roots: BTreeSet<PathBuf> = crate::stores::steam::SteamAdapter::candidate_steam_roots().into_iter().collect();
    roots.extend(configured_steam_paths.iter().cloned());
    let mut found = BTreeSet::new();
    for root in roots {
        let userdata = root.join("userdata");
        let entries = match fs::read_dir(&userdata) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        for (index, entry) in entries.enumerate() {
            if index >= 10_000 { return Err(ColdShelfError::InvalidInput("Too many Steam userdata entries".into())); }
            let entry = entry?;
            let account = entry.file_name();
            if !account.to_str().is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())) || !entry.file_type()?.is_dir() {
                continue;
            }
            let candidate = entry.path().join(&game.store_app_id).join("remote");
            match fs::symlink_metadata(&candidate) {
                Ok(meta) if meta.file_type().is_dir() => { found.insert(candidate); }
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
    Ok(found.into_iter().map(|path| SaveCandidate {
        path, source: "steam_userdata_remote".into(), confidence: "candidate".into(),
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Platform;

    #[test]
    fn finds_only_numeric_steam_account_and_exact_game_candidates() {
        let temp = tempfile::tempdir().unwrap();
        let candidate = temp.path().join("userdata").join("123").join("456").join("remote");
        fs::create_dir_all(&candidate).unwrap();
        fs::create_dir_all(temp.path().join("userdata").join("not-an-account").join("456").join("remote")).unwrap();
        let game = GameEntry {
            title: "Game".into(), store: StoreKind::Steam, store_app_id: "456".into(),
            build_version: "1".into(), install_path: temp.path().join("game"), install_dir_name: "game".into(),
            executable_rel_path: None, size_bytes: 0, platform: Platform::current(),
        };
        let results = discover_save_candidates(&game, &[temp.path().to_path_buf()]).unwrap();
        assert!(results.iter().any(|item| item.path == candidate && item.confidence == "candidate"));
        assert!(!results.iter().any(|item| item.path.to_string_lossy().contains("not-an-account")));
        let invalid = GameEntry { store_app_id: "../456".into(), ..game };
        assert!(discover_save_candidates(&invalid, &[temp.path().to_path_buf()]).unwrap().is_empty());
    }
}
