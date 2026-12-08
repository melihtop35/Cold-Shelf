use crate::error::{ColdShelfError, Result};
use crate::model::{GameEntry, StoreKind};
use crate::stores::discovery::normalize_path_key;
use cap_fs_ext::DirExt;
use cap_std::{ambient_authority, fs::Dir};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

mod database;
mod manifest;
pub use database::update_save_location_database;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SaveDatabaseStatus {
    pub origin: String,
    pub revision: String,
    pub game_count: usize,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SaveDiscoveryWarning {
    UnmatchedGame,
    AmbiguousGame,
    UnsupportedEntries,
    ScanLimit,
    LocalScanFailed,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SaveDiscoveryReport {
    pub candidates: Vec<SaveCandidate>,
    pub database: SaveDatabaseStatus,
    pub matched_game: Option<String>,
    pub warnings: Vec<SaveDiscoveryWarning>,
}

pub fn discover_save_locations(
    game: &GameEntry,
    configured_steam_paths: &[PathBuf],
    cache_dir: &Path,
) -> Result<SaveDiscoveryReport> {
    let database = database::load(cache_dir)?;
    let mut report = manifest::discover(&database, game, configured_steam_paths);
    match discover_save_candidates(game, configured_steam_paths) {
        Ok(candidates) => report.candidates.extend(candidates),
        Err(error) => {
            crate::diag::log_warn("save_discovery", error.to_string());
            report.warnings.push(SaveDiscoveryWarning::LocalScanFailed);
        }
    }
    let mut unique = BTreeMap::new();
    for candidate in report.candidates {
        match fs::canonicalize(&candidate.path) {
            Ok(path) => {
                unique.entry(normalize_path_key(&path)).or_insert(candidate);
            }
            Err(error) => {
                crate::diag::log_warn("save_discovery", error.to_string());
                report.warnings.push(SaveDiscoveryWarning::LocalScanFailed);
            }
        }
    }
    report.candidates = unique.into_values().collect();
    if report.candidates.len() > 256 {
        report.candidates.truncate(256);
        report.warnings.push(SaveDiscoveryWarning::ScanLimit);
    }
    report.warnings.sort();
    report.warnings.dedup();
    Ok(report)
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SaveCandidate {
    pub path: PathBuf,
    pub source: String,
    pub confidence: String,
}

fn game_named_save_candidates(
    install_dir_name: &str,
    documents: Option<&Path>,
    local_data: Option<&Path>,
) -> Result<Vec<SaveCandidate>> {
    let name = install_dir_name.trim();
    let mut components = Path::new(name).components();
    if name.contains(['/', '\\', ':'])
        || !matches!(components.next(), Some(Component::Normal(_)))
        || components.next().is_some()
    {
        return Ok(Vec::new());
    }
    let mut result = Vec::new();
    for (root, parts, source) in [
        (documents, vec!["My Games", name], "documents_my_games"),
        (local_data, vec![name, "Saved", "SaveGames"], "local_data_savegames"),
    ] {
        let Some(mut path) = root.map(Path::to_path_buf) else { continue };
        let mut dir = match Dir::open_ambient_dir(&path, ambient_authority()) {
            Ok(dir) => dir,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        let mut present = true;
        for part in parts {
            match dir.symlink_metadata(part) {
                Ok(meta) if meta.file_type().is_dir() => {
                    dir = dir.open_dir_nofollow(part)?;
                    path.push(part);
                }
                Ok(_) => { present = false; break; }
                Err(error) if error.kind() == ErrorKind::NotFound => { present = false; break; }
                Err(error) => return Err(error.into()),
            }
        }
        if present {
            result.push(SaveCandidate { path, source: source.into(), confidence: "candidate".into() });
        }
    }
    Ok(result)
}

pub fn discover_save_candidates(game: &GameEntry, configured_steam_paths: &[PathBuf]) -> Result<Vec<SaveCandidate>> {
    let mut candidates = Vec::new();
    let mut install_paths = BTreeSet::new();
    if game.install_path.is_absolute() {
        match fs::symlink_metadata(&game.install_path) {
            Ok(meta) if meta.file_type().is_dir() => {
                for name in ["save", "saves", "savegame", "savegames", "savedata",
                    "Save", "Saves", "SaveGame", "SaveGames", "SaveData"] {
                    let path = game.install_path.join(name);
                    match fs::symlink_metadata(&path) {
                        Ok(meta) if meta.file_type().is_dir() => {
                            if install_paths.insert(fs::canonicalize(&path)?) {
                                candidates.push(SaveCandidate {
                                    path, source: "game_directory".into(), confidence: "candidate".into(),
                                });
                            }
                        }
                        Ok(_) => {}
                        Err(error) if error.kind() == ErrorKind::NotFound => {}
                        Err(error) => return Err(error.into()),
                    }
                }
            }
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }

    if game.install_path.is_absolute() {
        for candidate in game_named_save_candidates(
            &game.install_dir_name,
            dirs::document_dir().as_deref(),
            dirs::data_local_dir().as_deref(),
        )? {
            if install_paths.insert(fs::canonicalize(&candidate.path)?) {
                candidates.push(candidate);
            }
        }
    }

    if game.store != StoreKind::Steam || game.store_app_id.is_empty() || !game.store_app_id.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(candidates);
    }

    let mut roots: BTreeSet<PathBuf> = crate::stores::steam::SteamAdapter::candidate_steam_roots().into_iter().collect();
    roots.extend(configured_steam_paths.iter().cloned());
    let mut found = BTreeMap::new();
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
                Ok(meta) if meta.file_type().is_dir() => {
                    let key = normalize_path_key(&fs::canonicalize(&candidate)?);
                    found.entry(key).or_insert(candidate);
                }
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
    candidates.extend(found.into_values().map(|path| SaveCandidate {
        path, source: "steam_userdata_remote".into(), confidence: "candidate".into(),
    }));
    Ok(candidates)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Platform;

    #[test]
    fn combines_offline_database_and_heuristics_without_duplicate_candidates() {
        use flate2::{write::GzEncoder, Compression};
        use std::io::Write;
        let temp = tempfile::tempdir().unwrap();
        let cache = temp.path().join("cache");
        fs::create_dir_all(cache.join("save-locations")).unwrap();
        let mut output = GzEncoder::new(Vec::new(), Compression::default());
        output.write_all(br#"
Game:
  steam: {id: 42}
  files:
    "<base>/saves": {tags: [save]}
"#).unwrap();
        fs::write(cache.join("save-locations").join("manifest.yaml.gz"), output.finish().unwrap()).unwrap();
        let install = temp.path().join("game");
        fs::create_dir_all(install.join("saves")).unwrap();
        let game = GameEntry {
            title: "Game".into(), store: StoreKind::Steam, store_app_id: "42".into(),
            build_version: "1".into(), install_path: install.clone(), install_dir_name: "Game".into(),
            executable_rel_path: None, size_bytes: 0, platform: Platform::current(),
        };
        let report = discover_save_locations(&game, &[], &cache).unwrap();
        let save_path = fs::canonicalize(install.join("saves")).unwrap();
        let matches: Vec<_> = report.candidates.iter().filter(|candidate| {
            fs::canonicalize(&candidate.path).unwrap() == save_path
        }).collect();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].source, "ludusavi_manifest");
        assert_eq!(report.matched_game.as_deref(), Some("Game"));
        assert!(report.warnings.is_empty());
    }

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

    #[test]
    fn deduplicates_steam_candidates_from_equivalent_roots() {
        let temp = tempfile::tempdir().unwrap();
        let candidate = temp.path().join("userdata").join("123").join("456").join("remote");
        fs::create_dir_all(&candidate).unwrap();
        let game = GameEntry {
            title: "Game".into(), store: StoreKind::Steam, store_app_id: "456".into(),
            build_version: "1".into(), install_path: temp.path().join("game"), install_dir_name: "game".into(),
            executable_rel_path: None, size_bytes: 0, platform: Platform::current(),
        };
        let mut roots = vec![temp.path().to_path_buf(), temp.path().join(".")];
        if cfg!(windows) {
            roots.push(PathBuf::from(temp.path().to_string_lossy().replace('\\', "/").to_ascii_uppercase()));
        }
        let results = discover_save_candidates(&game, &roots).unwrap();
        let canonical = fs::canonicalize(&candidate).unwrap();
        assert_eq!(results.iter().filter(|item| {
            item.source == "steam_userdata_remote"
                && fs::canonicalize(&item.path).unwrap() == canonical
        }).count(), 1);
    }

    #[test]
    fn suggests_game_directory_saves_for_non_steam_games() {
        let temp = tempfile::tempdir().unwrap();
        let install = temp.path().join("game");
        let saves = install.join("Saves");
        fs::create_dir_all(&saves).unwrap();
        fs::write(install.join("savegame"), b"not a directory").unwrap();
        let game = GameEntry {
            title: "Game".into(), store: StoreKind::Gog, store_app_id: "123".into(),
            build_version: "1".into(), install_path: install, install_dir_name: "game".into(),
            executable_rel_path: None, size_bytes: 0, platform: Platform::current(),
        };
        let results = discover_save_candidates(&game, &[]).unwrap();
        assert!(results.iter().any(|item| fs::canonicalize(&item.path).unwrap() == fs::canonicalize(&saves).unwrap()
            && item.source == "game_directory" && item.confidence == "candidate"));
        assert!(!results.iter().any(|item| item.path.ends_with("savegame")));
        let relative = GameEntry { install_path: PathBuf::from("game"), ..game };
        assert!(discover_save_candidates(&relative, &[]).unwrap().is_empty());
    }

    #[test]
    fn suggests_only_exact_game_named_paths_and_rejects_traversal() {
        let temp = tempfile::tempdir().unwrap();
        let documents = temp.path().join("documents");
        let data = temp.path().join("data");
        let doc_save = documents.join("My Games").join("Example");
        let data_save = data.join("Example").join("Saved").join("SaveGames");
        fs::create_dir_all(&doc_save).unwrap();
        fs::create_dir_all(&data_save).unwrap();
        fs::create_dir_all(documents.join("My Games").join("Other")).unwrap();
        let results = game_named_save_candidates("Example", Some(&documents), Some(&data)).unwrap();
        assert_eq!(results.len(), 2);
        assert!(results.iter().any(|item| item.path == doc_save && item.source == "documents_my_games"));
        assert!(results.iter().any(|item| item.path == data_save && item.source == "local_data_savegames"));
        assert!(results.iter().all(|item| item.confidence == "candidate"));
        for name in ["../Example", "Other/../Example", "C:\\Example", ".", ""] {
            assert!(game_named_save_candidates(name, Some(&documents), Some(&data)).unwrap().is_empty());
        }
    }

    #[cfg(unix)]
    #[test]
    fn ignores_linked_game_named_paths() {
        let temp = tempfile::tempdir().unwrap();
        let documents = temp.path().join("documents");
        fs::create_dir_all(documents.join("My Games")).unwrap();
        fs::create_dir_all(temp.path().join("outside")).unwrap();
        std::os::unix::fs::symlink(temp.path().join("outside"), documents.join("My Games").join("Example")).unwrap();
        assert!(game_named_save_candidates("Example", Some(&documents), None).unwrap().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn ignores_linked_save_directories() {
        let temp = tempfile::tempdir().unwrap();
        let install = temp.path().join("game");
        let outside = temp.path().join("outside");
        fs::create_dir_all(&install).unwrap();
        fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, install.join("saves")).unwrap();
        let game = GameEntry {
            title: "Game".into(), store: StoreKind::Gog, store_app_id: "123".into(),
            build_version: "1".into(), install_path: install, install_dir_name: "game".into(),
            executable_rel_path: None, size_bytes: 0, platform: Platform::current(),
        };
        assert!(discover_save_candidates(&game, &[]).unwrap().is_empty());
    }
}
