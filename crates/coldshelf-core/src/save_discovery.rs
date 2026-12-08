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
    discover_save_locations_with_roots(game, configured_steam_paths, &[], cache_dir)
}

pub fn discover_save_locations_with_roots(
    game: &GameEntry,
    configured_steam_paths: &[PathBuf],
    configured_ubisoft_paths: &[PathBuf],
    cache_dir: &Path,
) -> Result<SaveDiscoveryReport> {
    let database = database::load(cache_dir)?;
    let mut report = manifest::discover(&database, game, configured_steam_paths, configured_ubisoft_paths);
    match discover_save_candidates_with_roots(game, configured_steam_paths, configured_ubisoft_paths) {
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

pub(crate) fn ubisoft_launcher_roots(game: &GameEntry, configured_ubisoft_paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for path in configured_ubisoft_paths {
        if path.is_absolute() {
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("games"))
            {
                if let Some(parent) = path.parent() {
                    roots.push(parent.to_path_buf());
                }
            }
            roots.push(path.clone());
        }
    }
    if let Some(parent) = game.install_path.parent() {
        if parent.is_absolute() {
            if parent
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("games"))
            {
                if let Some(launcher) = parent.parent() {
                    roots.push(launcher.to_path_buf());
                }
            }
            roots.push(parent.to_path_buf());
        }
    }
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::HKEY_LOCAL_MACHINE;
        use winreg::RegKey;
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        for key_path in [
            r"SOFTWARE\WOW6432Node\Ubisoft\Launcher",
            r"SOFTWARE\Ubisoft\Launcher",
        ] {
            if let Ok(key) = hklm.open_subkey(key_path) {
                if let Ok(install_dir) = key.get_value::<String, _>("InstallDir") {
                    let trimmed = install_dir.trim();
                    if !trimmed.is_empty() {
                        let p = PathBuf::from(trimmed);
                        if p.is_absolute() {
                            roots.push(p);
                        }
                    }
                }
            }
        }
        if let Some(pf86) = std::env::var_os("ProgramFiles(x86)") {
            roots.push(PathBuf::from(pf86).join(r"Ubisoft\Ubisoft Game Launcher"));
        }
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            roots.push(PathBuf::from(pf).join(r"Ubisoft\Ubisoft Game Launcher"));
        }
        for drive in crate::stores::mounted_fixed_drive_roots() {
            roots.push(drive.join("Ubisoft Game Launcher"));
        }
    }
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join("Games/Ubisoft"));
    }
    let mut unique = BTreeMap::new();
    for root in roots.into_iter().filter(|p| p.is_absolute()) {
        unique.entry(normalize_path_key(&root)).or_insert(root);
    }
    unique.into_values().collect()
}

fn is_reparse_point_std(meta: &fs::Metadata) -> bool {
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

fn is_reparse_point_cap(meta: &cap_std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use cap_std::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

fn safe_single_component(raw: &str) -> Option<&str> {
    let name = raw.trim();
    let mut components = Path::new(name).components();
    if name.is_empty()
        || name.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*', '\0'])
        || name.chars().any(|c| c <= '\u{1f}')
        || !matches!(components.next(), Some(Component::Normal(_)))
        || components.next().is_some()
    {
        return None;
    }
    Some(name)
}

fn unique_candidate_names(game: &GameEntry) -> Vec<String> {
    let mut names = Vec::new();
    let mut seen = BTreeSet::new();
    for raw in [&game.install_dir_name, &game.title] {
        let stripped = raw.replace(['™', '®'], "");
        for candidate in [raw.as_str(), stripped.as_str()] {
            if let Some(name) = safe_single_component(candidate) {
                let key = if cfg!(windows) {
                    name.to_ascii_lowercase()
                } else {
                    name.to_owned()
                };
                if seen.insert(key) {
                    names.push(name.to_owned());
                }
            }
        }
    }
    names
}

#[derive(Default)]
struct LocalHeuristicRoots<'a> {
    documents: Option<&'a Path>,
    local_data: Option<&'a Path>,
    roaming_data: Option<&'a Path>,
    local_low: Option<&'a Path>,
    saved_games: Option<&'a Path>,
    xdg_data: Option<&'a Path>,
    xdg_config: Option<&'a Path>,
}

fn check_rel_dir(root: &Path, parts: &[&str], source: &str) -> Result<Option<SaveCandidate>> {
    let mut path = root.to_path_buf();
    let mut dir = match Dir::open_ambient_dir(&path, ambient_authority()) {
        Ok(dir) => dir,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    for part in parts {
        match dir.symlink_metadata(part) {
            Ok(meta) if !meta.file_type().is_symlink() && !is_reparse_point_cap(&meta) && meta.file_type().is_dir() => {
                dir = dir.open_dir_nofollow(part)?;
                path.push(part);
            }
            Ok(_) => return Ok(None),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        }
    }
    Ok(Some(SaveCandidate {
        path,
        source: source.into(),
        confidence: "candidate".into(),
    }))
}

fn discover_local_low_developer_candidates(
    local_low: &Path,
    names: &[String],
) -> Result<Vec<SaveCandidate>> {
    let mut result = Vec::new();
    let root_dir = match Dir::open_ambient_dir(local_low, ambient_authority()) {
        Ok(dir) => dir,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(result),
        Err(error) => return Err(error.into()),
    };
    let entries = root_dir.entries()?;
    for (index, entry) in entries.enumerate() {
        if index >= 512 {
            break;
        }
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        let dev_name = entry.file_name();
        let Ok(meta) = root_dir.symlink_metadata(&dev_name) else {
            continue;
        };
        if meta.file_type().is_symlink() || is_reparse_point_cap(&meta) || !meta.file_type().is_dir() {
            continue;
        }
        let Ok(dev_dir) = root_dir.open_dir_nofollow(&dev_name) else {
            continue;
        };
        for name in names {
            match dev_dir.symlink_metadata(name) {
                Ok(child_meta)
                    if !child_meta.file_type().is_symlink()
                        && !is_reparse_point_cap(&child_meta)
                        && child_meta.file_type().is_dir() =>
                {
                    if dev_dir.open_dir_nofollow(name).is_ok() {
                        result.push(SaveCandidate {
                            path: local_low.join(&dev_name).join(name),
                            source: "local_low_developer".into(),
                            confidence: "candidate".into(),
                        });
                    }
                }
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
    Ok(result)
}

fn game_named_save_candidates_with_roots(
    names: &[String],
    roots: &LocalHeuristicRoots<'_>,
) -> Result<Vec<SaveCandidate>> {
    let mut result = Vec::new();
    for raw_name in names {
        let Some(name) = safe_single_component(raw_name) else {
            continue;
        };
        for (root, parts, source) in [
            (roots.documents, vec!["My Games", name], "documents_my_games"),
            (roots.documents, vec![name], "documents_game"),
            (roots.saved_games, vec![name], "saved_games"),
            (roots.roaming_data, vec![name], "roaming_appdata"),
            (roots.local_data, vec![name, "Saved", "SaveGames"], "local_data_savegames"),
            (roots.local_low, vec![name], "local_low"),
            (roots.xdg_data, vec![name], "xdg_data"),
            (roots.xdg_config, vec![name], "xdg_config"),
        ] {
            let Some(root) = root else { continue };
            if let Some(candidate) = check_rel_dir(root, &parts, source)? {
                result.push(candidate);
            }
        }
    }
    if let Some(local_low) = roots.local_low {
        result.extend(discover_local_low_developer_candidates(local_low, names)?);
    }
    Ok(result)
}

#[cfg(test)]
fn game_named_save_candidates(
    install_dir_name: &str,
    documents: Option<&Path>,
    local_data: Option<&Path>,
) -> Result<Vec<SaveCandidate>> {
    let Some(name) = safe_single_component(install_dir_name) else {
        return Ok(Vec::new());
    };
    game_named_save_candidates_with_roots(
        &[name.to_owned()],
        &LocalHeuristicRoots {
            documents,
            local_data,
            ..Default::default()
        },
    )
}

fn discover_ubisoft_save_candidates(
    game: &GameEntry,
    configured_ubisoft_paths: &[PathBuf],
) -> Result<Vec<SaveCandidate>> {
    if game.store != StoreKind::Ubisoft
        || game.store_app_id.is_empty()
        || !game.store_app_id.bytes().all(|b| b.is_ascii_digit())
    {
        return Ok(Vec::new());
    }
    let mut found = BTreeMap::new();
    for root in ubisoft_launcher_roots(game, configured_ubisoft_paths) {
        let savegames = root.join("savegames");
        let savegames_dir = match Dir::open_ambient_dir(&savegames, ambient_authority()) {
            Ok(dir) => dir,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        let entries = savegames_dir.entries()?;
        for (index, entry) in entries.enumerate() {
            if index >= 1_000 {
                break;
            }
            let entry = entry?;
            let account_name = entry.file_name();
            let Ok(meta) = savegames_dir.symlink_metadata(&account_name) else {
                continue;
            };
            if meta.file_type().is_symlink() || is_reparse_point_cap(&meta) || !meta.file_type().is_dir() {
                continue;
            }
            let Ok(account_dir) = savegames_dir.open_dir_nofollow(&account_name) else {
                continue;
            };
            match account_dir.symlink_metadata(&game.store_app_id) {
                Ok(game_meta)
                    if !game_meta.file_type().is_symlink()
                        && !is_reparse_point_cap(&game_meta)
                        && game_meta.file_type().is_dir() =>
                {
                    if account_dir.open_dir_nofollow(&game.store_app_id).is_ok() {
                        let candidate = savegames.join(&account_name).join(&game.store_app_id);
                        if let Ok(canonical) = fs::canonicalize(&candidate) {
                            found
                                .entry(normalize_path_key(&canonical))
                                .or_insert(SaveCandidate {
                                    path: candidate,
                                    source: "ubisoft_savegames".into(),
                                    confidence: "candidate".into(),
                                });
                        }
                    }
                }
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
    Ok(found.into_values().collect())
}

fn discover_gog_save_candidates(
    game: &GameEntry,
    local_data: Option<&Path>,
) -> Result<Vec<SaveCandidate>> {
    if game.store != StoreKind::Gog
        || game.store_app_id.is_empty()
        || !game.store_app_id.bytes().all(|b| b.is_ascii_digit())
    {
        return Ok(Vec::new());
    }
    let Some(local_data) = local_data else {
        return Ok(Vec::new());
    };
    Ok(check_rel_dir(
        local_data,
        &[
            "GOG.com",
            "Galaxy",
            "Applications",
            &game.store_app_id,
            "Storage",
            "Shared",
            "Files",
        ],
        "gog_galaxy_storage",
    )?
    .into_iter()
    .collect())
}

fn discover_xbox_save_candidates(
    game: &GameEntry,
    local_data: Option<&Path>,
) -> Result<Vec<SaveCandidate>> {
    if game.store != StoreKind::Xbox {
        return Ok(Vec::new());
    }
    let Some(local_data) = local_data else {
        return Ok(Vec::new());
    };
    let mut identity_prefixes = Vec::new();
    let mut seen_prefixes = BTreeSet::new();
    let manifest_identity = game
        .install_path
        .is_absolute()
        .then(|| crate::stores::xbox::xbox_package_identity_name(&game.install_path))
        .flatten();
    for raw in manifest_identity
        .as_deref()
        .into_iter()
        .chain(std::iter::once(game.store_app_id.as_str()))
    {
        if let Some(clean) = safe_single_component(raw) {
            if seen_prefixes.insert(clean.to_ascii_lowercase()) {
                identity_prefixes.push(clean.to_owned());
            }
        }
    }
    if identity_prefixes.is_empty() {
        return Ok(Vec::new());
    }

    let local_dir = match Dir::open_ambient_dir(local_data, ambient_authority()) {
        Ok(dir) => dir,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let packages_dir = match local_dir.symlink_metadata("Packages") {
        Ok(meta)
            if !meta.file_type().is_symlink()
                && !is_reparse_point_cap(&meta)
                && meta.file_type().is_dir() =>
        {
            local_dir.open_dir_nofollow("Packages")?
        }
        Ok(_) => return Ok(Vec::new()),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let packages_path = local_data.join("Packages");

    let mut found = BTreeMap::new();
    let entries = packages_dir.entries()?;
    for (index, entry) in entries.enumerate() {
        if index >= 512 {
            break;
        }
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        let pkg_os = entry.file_name();
        let Some(pkg_name) = pkg_os.to_str() else {
            continue;
        };
        let matches_identity = identity_prefixes.iter().any(|prefix| {
            let pkg_lower = pkg_name.to_ascii_lowercase();
            let expected = format!("{}_", prefix.to_ascii_lowercase());
            pkg_lower.starts_with(&expected) && pkg_lower.len() > expected.len()
        });
        if !matches_identity {
            continue;
        }
        let Ok(pkg_meta) = packages_dir.symlink_metadata(&pkg_os) else {
            continue;
        };
        if pkg_meta.file_type().is_symlink()
            || is_reparse_point_cap(&pkg_meta)
            || !pkg_meta.file_type().is_dir()
        {
            continue;
        }
        let pkg_root = packages_path.join(&pkg_os);
        for (rel, source) in [
            (["SystemAppData", "wgs"].as_slice(), "xbox_wgs"),
            (["RoamingState"].as_slice(), "xbox_roaming_state"),
        ] {
            if let Some(candidate) = check_rel_dir(&pkg_root, rel, source)? {
                let canonical = fs::canonicalize(&candidate.path)?;
                found.entry(normalize_path_key(&canonical)).or_insert(candidate);
            }
        }
    }
    Ok(found.into_values().collect())
}

fn discover_ea_save_candidates(
    names: &[String],
    documents: Option<&Path>,
) -> Result<Vec<SaveCandidate>> {
    let Some(documents) = documents else {
        return Ok(Vec::new());
    };
    let mut found = BTreeMap::new();
    for name in names {
        for (sub_root, source) in [
            ("Electronic Arts", "documents_ea"),
            ("BioWare", "documents_bioware"),
        ] {
            if let Some(candidate) = check_rel_dir(documents, &[sub_root, name], source)? {
                let canonical = fs::canonicalize(&candidate.path)?;
                found.entry(normalize_path_key(&canonical)).or_insert(candidate);
            }
        }
    }
    Ok(found.into_values().collect())
}

fn discover_epic_save_candidates(
    game: &GameEntry,
    names: &[String],
    local_data: Option<&Path>,
) -> Result<Vec<SaveCandidate>> {
    let Some(local_data) = local_data else {
        return Ok(Vec::new());
    };
    let mut found = BTreeMap::new();
    for name in names
        .iter()
        .map(String::as_str)
        .chain(safe_single_component(&game.store_app_id))
    {
        if let Some(candidate) = check_rel_dir(
            local_data,
            &["EpicGamesLauncher", "Saved", "Saves", name],
            "epic_launcher_saves",
        )? {
            let canonical = fs::canonicalize(&candidate.path)?;
            found.entry(normalize_path_key(&canonical)).or_insert(candidate);
        }
    }
    Ok(found.into_values().collect())
}

pub fn discover_save_candidates(game: &GameEntry, configured_steam_paths: &[PathBuf]) -> Result<Vec<SaveCandidate>> {
    discover_save_candidates_with_roots(game, configured_steam_paths, &[])
}

pub(crate) fn cloud_supported_for_game(
    cache_dir: &Path,
    store: StoreKind,
    store_app_id: &str,
    title: &str,
    install_dir_name: &str,
) -> Result<Option<(String, String)>> {
    let database = database::load(cache_dir)?;
    let probe = GameEntry {
        title: title.to_owned(),
        store,
        store_app_id: store_app_id.to_owned(),
        build_version: String::new(),
        install_path: PathBuf::new(),
        install_dir_name: install_dir_name.to_owned(),
        executable_rel_path: None,
        size_bytes: 0,
        platform: crate::model::Platform::current(),
    };
    Ok(manifest::cloud_support(&database, &probe))
}

pub fn discover_save_candidates_with_roots(
    game: &GameEntry,
    configured_steam_paths: &[PathBuf],
    configured_ubisoft_paths: &[PathBuf],
) -> Result<Vec<SaveCandidate>> {
    let mut candidates = Vec::new();
    let mut install_paths = BTreeSet::new();
    if game.install_path.is_absolute() {
        match fs::symlink_metadata(&game.install_path) {
            Ok(meta) if !meta.file_type().is_symlink() && !is_reparse_point_std(&meta) && meta.file_type().is_dir() => {
                for name in ["save", "saves", "savegame", "savegames", "savedata",
                    "Save", "Saves", "SaveGame", "SaveGames", "SaveData"] {
                    let path = game.install_path.join(name);
                    match fs::symlink_metadata(&path) {
                        Ok(meta) if !meta.file_type().is_symlink() && !is_reparse_point_std(&meta) && meta.file_type().is_dir() => {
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

    let names = unique_candidate_names(game);
    let documents = dirs::document_dir();
    let local_data = dirs::data_local_dir();
    let roaming_data = if cfg!(windows) { dirs::data_dir() } else { None };
    let local_low = if cfg!(windows) {
        local_data
            .as_deref()
            .and_then(|p| p.parent().map(|parent| parent.join("LocalLow")))
    } else {
        None
    };
    let saved_games = if cfg!(windows) {
        dirs::home_dir().map(|home| home.join("Saved Games"))
    } else {
        None
    };
    let xdg_data = if !cfg!(windows) { dirs::data_dir() } else { None };
    let xdg_config = if !cfg!(windows) { dirs::config_dir() } else { None };
    if game.install_path.is_absolute() {
        for candidate in game_named_save_candidates_with_roots(
            &names,
            &LocalHeuristicRoots {
                documents: documents.as_deref(),
                local_data: local_data.as_deref(),
                roaming_data: roaming_data.as_deref(),
                local_low: local_low.as_deref(),
                saved_games: saved_games.as_deref(),
                xdg_data: xdg_data.as_deref(),
                xdg_config: xdg_config.as_deref(),
            },
        )? {
            if install_paths.insert(fs::canonicalize(&candidate.path)?) {
                candidates.push(candidate);
            }
        }
    }

    for candidate in discover_ubisoft_save_candidates(game, configured_ubisoft_paths)? {
        if install_paths.insert(fs::canonicalize(&candidate.path)?) {
            candidates.push(candidate);
        }
    }
    for candidate in discover_gog_save_candidates(game, local_data.as_deref())? {
        if install_paths.insert(fs::canonicalize(&candidate.path)?) {
            candidates.push(candidate);
        }
    }
    for candidate in discover_xbox_save_candidates(game, local_data.as_deref())? {
        if install_paths.insert(fs::canonicalize(&candidate.path)?) {
            candidates.push(candidate);
        }
    }
    if game.store == StoreKind::Ea {
        for candidate in discover_ea_save_candidates(&names, documents.as_deref())? {
            if install_paths.insert(fs::canonicalize(&candidate.path)?) {
                candidates.push(candidate);
            }
        }
    }
    if game.store == StoreKind::Epic {
        for candidate in discover_epic_save_candidates(game, &names, local_data.as_deref())? {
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
                Ok(meta) if !meta.file_type().is_symlink() && !is_reparse_point_std(&meta) && meta.file_type().is_dir() => {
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

    #[test]
    fn discovers_non_steam_ubisoft_gog_and_cross_store_heuristic_candidates() {
        let temp = tempfile::tempdir().unwrap();
        let ubisoft_root = temp.path().join("Ubisoft Game Launcher");
        let ubisoft_save = ubisoft_root.join("savegames").join("abc-uuid").join("5059");
        fs::create_dir_all(&ubisoft_save).unwrap();
        let ubisoft_game = GameEntry {
            title: "Sample Ubisoft".into(),
            store: StoreKind::Ubisoft,
            store_app_id: "5059".into(),
            build_version: "1".into(),
            install_path: ubisoft_root.join("games").join("Sample Ubisoft"),
            install_dir_name: "Sample Ubisoft".into(),
            executable_rel_path: None,
            size_bytes: 0,
            platform: Platform::current(),
        };
        let ubisoft_hits = discover_ubisoft_save_candidates(&ubisoft_game, &[]).unwrap();
        assert_eq!(ubisoft_hits.len(), 1);
        assert_eq!(ubisoft_hits[0].source, "ubisoft_savegames");
        assert_eq!(ubisoft_hits[0].confidence, "candidate");
        assert_eq!(
            fs::canonicalize(&ubisoft_hits[0].path).unwrap(),
            fs::canonicalize(&ubisoft_save).unwrap()
        );

        let invalid_ubisoft = GameEntry { store_app_id: "../5059".into(), ..ubisoft_game };
        assert!(discover_ubisoft_save_candidates(&invalid_ubisoft, &[]).unwrap().is_empty());

        let local_data = temp.path().join("local");
        let gog_storage = local_data
            .join("GOG.com")
            .join("Galaxy")
            .join("Applications")
            .join("1163487128")
            .join("Storage")
            .join("Shared")
            .join("Files");
        fs::create_dir_all(&gog_storage).unwrap();
        let gog_game = GameEntry {
            title: "The Coma: Recut".into(),
            store: StoreKind::Gog,
            store_app_id: "1163487128".into(),
            build_version: "1".into(),
            install_path: temp.path().join("GOG").join("The Coma Recut"),
            install_dir_name: "The Coma Recut".into(),
            executable_rel_path: None,
            size_bytes: 0,
            platform: Platform::current(),
        };
        let gog_hits = discover_gog_save_candidates(&gog_game, Some(&local_data)).unwrap();
        assert_eq!(gog_hits.len(), 1);
        assert_eq!(gog_hits[0].source, "gog_galaxy_storage");
        assert_eq!(gog_hits[0].confidence, "candidate");

        let documents = temp.path().join("documents");
        let roaming = temp.path().join("roaming");
        let local_low = temp.path().join("locallow");
        let saved_games = temp.path().join("saved_games");
        let xdg_data = temp.path().join("xdg_data");
        let xdg_config = temp.path().join("xdg_config");
        for path in [
            documents.join("My Indie"),
            saved_games.join("My Indie"),
            roaming.join("MyIndieDir"),
            local_low.join("StudioX").join("My Indie"),
            xdg_data.join("My Indie"),
            xdg_config.join("MyIndieDir"),
        ] {
            fs::create_dir_all(path).unwrap();
        }
        let manual_game = GameEntry {
            title: "My Indie™".into(),
            store: StoreKind::Manual,
            store_app_id: "manual-my-indie".into(),
            build_version: "1".into(),
            install_path: temp.path().join("Games").join("MyIndieDir"),
            install_dir_name: "MyIndieDir".into(),
            executable_rel_path: None,
            size_bytes: 0,
            platform: Platform::current(),
        };
        let names = unique_candidate_names(&manual_game);
        let hits = game_named_save_candidates_with_roots(
            &names,
            &LocalHeuristicRoots {
                documents: Some(&documents),
                local_data: Some(&local_data),
                roaming_data: Some(&roaming),
                local_low: Some(&local_low),
                saved_games: Some(&saved_games),
                xdg_data: Some(&xdg_data),
                xdg_config: Some(&xdg_config),
            },
        )
        .unwrap();
        assert!(hits.iter().all(|c| c.confidence == "candidate"));
        for expected in [
            "documents_game",
            "saved_games",
            "roaming_appdata",
            "local_low_developer",
            "xdg_data",
            "xdg_config",
        ] {
            assert!(
                hits.iter().any(|c| c.source == expected),
                "missing expected heuristic source {expected}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn ignores_windows_junction_in_heuristic_roots() {
        let temp = tempfile::tempdir().unwrap();
        let documents = temp.path().join("documents");
        let outside = temp.path().join("outside");
        fs::create_dir_all(&documents).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let junction = documents.join("LinkedGame");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&junction)
            .arg(&outside)
            .status()
            .unwrap();
        assert!(status.success(), "failed to create test junction");
        let hits = game_named_save_candidates_with_roots(
            &["LinkedGame".into()],
            &LocalHeuristicRoots {
                documents: Some(&documents),
                ..Default::default()
            },
        )
        .unwrap();
        let _ = fs::remove_dir(&junction);
        assert!(hits.is_empty());
    }

    #[test]
    fn discovers_xbox_ea_and_epic_save_candidates() {
        let temp = tempfile::tempdir().unwrap();
        let local_data = temp.path().join("local");
        let documents = temp.path().join("documents");

        let xbox_install = temp.path().join("XboxGames").join("Starfield");
        fs::create_dir_all(xbox_install.join("Content")).unwrap();
        fs::write(
            xbox_install.join("Content").join("MicrosoftGame.config"),
            "<Game><Identity Name=\"BethesdaSoftworks.Starfield\" Publisher=\"CN=Test\" /></Game>",
        )
        .unwrap();
        let wgs_dir = local_data
            .join("Packages")
            .join("BethesdaSoftworks.Starfield_3275kfvn8vcwc")
            .join("SystemAppData")
            .join("wgs");
        let roaming_dir = local_data
            .join("Packages")
            .join("BethesdaSoftworks.Starfield_3275kfvn8vcwc")
            .join("RoamingState");
        fs::create_dir_all(&wgs_dir).unwrap();
        fs::create_dir_all(&roaming_dir).unwrap();
        let xbox_game = GameEntry {
            title: "Starfield".into(),
            store: StoreKind::Xbox,
            store_app_id: "9NCX80P567F4".into(),
            build_version: "1".into(),
            install_path: xbox_install,
            install_dir_name: "Starfield".into(),
            executable_rel_path: None,
            size_bytes: 0,
            platform: Platform::current(),
        };
        let xbox_hits = discover_xbox_save_candidates(&xbox_game, Some(&local_data)).unwrap();
        assert!(xbox_hits.iter().any(|c| c.source == "xbox_wgs" && c.confidence == "candidate"));
        assert!(xbox_hits
            .iter()
            .any(|c| c.source == "xbox_roaming_state" && c.confidence == "candidate"));

        let ea_dir = documents.join("Electronic Arts").join("The Sims 4");
        let bioware_dir = documents.join("BioWare").join("The Sims 4");
        fs::create_dir_all(&ea_dir).unwrap();
        fs::create_dir_all(&bioware_dir).unwrap();
        let ea_hits = discover_ea_save_candidates(&["The Sims 4".into()], Some(&documents)).unwrap();
        assert!(ea_hits.iter().any(|c| c.source == "documents_ea" && c.confidence == "candidate"));
        assert!(ea_hits
            .iter()
            .any(|c| c.source == "documents_bioware" && c.confidence == "candidate"));

        let epic_dir = local_data
            .join("EpicGamesLauncher")
            .join("Saved")
            .join("Saves")
            .join("Alan Wake 2");
        fs::create_dir_all(&epic_dir).unwrap();
        let epic_game = GameEntry {
            title: "Alan Wake 2".into(),
            store: StoreKind::Epic,
            store_app_id: "epic-aw2".into(),
            build_version: "1".into(),
            install_path: temp.path().join("Epic Games").join("AlanWake2"),
            install_dir_name: "AlanWake2".into(),
            executable_rel_path: None,
            size_bytes: 0,
            platform: Platform::current(),
        };
        let epic_hits =
            discover_epic_save_candidates(&epic_game, &["Alan Wake 2".into()], Some(&local_data))
                .unwrap();
        assert_eq!(epic_hits.len(), 1);
        assert_eq!(epic_hits[0].source, "epic_launcher_saves");
        assert_eq!(epic_hits[0].confidence, "candidate");
    }
}
