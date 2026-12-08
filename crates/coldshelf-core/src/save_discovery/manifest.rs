use super::database::{Constraint, Database, FileRule, Game};
use super::{SaveCandidate, SaveDiscoveryReport, SaveDiscoveryWarning};
use crate::model::{GameEntry, StoreKind};
use crate::stores::discovery::normalize_path_key;
use cap_fs_ext::DirExt;
use cap_std::{ambient_authority, fs::Dir};
use glob::{MatchOptions, Pattern};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Component, Path, PathBuf};

const MAX_NODES: usize = 50_000;
const MAX_RESULTS: usize = 256;
const MAX_DEPTH: usize = 32;

fn normalized_name(name: &str) -> String {
    name.replace(['™', '®'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn canonical_game<'a>(database: &'a Database, title: &'a str) -> Option<(&'a str, &'a Game)> {
    let mut current = title;
    let mut visited = BTreeSet::new();
    for _ in 0..16 {
        if !visited.insert(current) {
            return None;
        }
        let game = database.games.get(current)?;
        match &game.alias {
            Some(alias) => current = alias,
            None => return Some((current, game)),
        }
    }
    None
}

fn identify<'a>(
    database: &'a Database,
    game: &GameEntry,
) -> Result<(&'a str, &'a Game), SaveDiscoveryWarning> {
    let id = game.store_app_id.parse::<u64>().ok();
    let exact_ids: Vec<_> = database
        .games
        .iter()
        .filter(|(_, entry)| {
            entry.alias.is_none()
                && id.is_some_and(|id| match game.store {
                    StoreKind::Steam => {
                        entry.steam.id == Some(id) || entry.id.steam_extra.contains(&id)
                    }
                    StoreKind::Gog => entry.gog.id == Some(id) || entry.id.gog_extra.contains(&id),
                    _ => false,
                })
        })
        .map(|(title, _)| title.as_str())
        .collect();
    let title = normalized_name(&game.title);
    let install = normalized_name(&game.install_dir_name);
    let exact_titles = || {
        database
            .games
            .keys()
            .filter(|name| !title.is_empty() && normalized_name(name) == title)
            .map(String::as_str)
            .collect::<Vec<_>>()
    };
    let names = if exact_ids.is_empty() {
        exact_titles()
    } else {
        exact_ids
    };
    let names = if names.is_empty() && !install.is_empty() {
        database
            .games
            .iter()
            .filter(|(_, entry)| {
                entry.alias.is_none()
                    && entry
                        .install_dir
                        .keys()
                        .any(|name| normalized_name(name) == install)
            })
            .map(|(title, _)| title.as_str())
            .collect()
    } else {
        names
    };
    let mut resolved = BTreeMap::new();
    for name in names {
        let Some((title, entry)) = canonical_game(database, name) else {
            return Err(SaveDiscoveryWarning::UnsupportedEntries);
        };
        resolved.insert(title, entry);
    }
    match resolved.len() {
        0 => Err(SaveDiscoveryWarning::UnmatchedGame),
        1 => Ok(resolved.into_iter().next().expect("one matched game")),
        _ => Err(SaveDiscoveryWarning::AmbiguousGame),
    }
}

fn store_name(store: StoreKind) -> &'static str {
    match store {
        StoreKind::Ea => "origin",
        StoreKind::Ubisoft => "uplay",
        StoreKind::Xbox => "microsoft",
        StoreKind::Manual => "other",
        _ => store.as_str(),
    }
}

pub(super) fn cloud_support(database: &Database, game: &GameEntry) -> Option<(String, String)> {
    let (matched_title, entry) = identify(database, game).ok()?;
    let store_key = store_name(game.store);
    if entry.cloud.get(store_key).copied() == Some(true) {
        Some((matched_title.to_owned(), store_key.to_owned()))
    } else {
        None
    }
}

fn applies(
    rule: &FileRule,
    os: &str,
    store: &str,
    warnings: &mut BTreeSet<SaveDiscoveryWarning>,
) -> bool {
    if !rule.includes_saves() {
        return false;
    }
    if rule.when.is_empty() {
        return true;
    }
    rule.when
        .iter()
        .any(|constraint| condition_applies(constraint, os, store, warnings))
}

fn condition_applies(
    condition: &Constraint,
    os: &str,
    store: &str,
    warnings: &mut BTreeSet<SaveDiscoveryWarning>,
) -> bool {
    if !condition.unknown.is_empty() {
        warnings.insert(SaveDiscoveryWarning::UnsupportedEntries);
        return false;
    }
    if let Some(target) = condition.os.as_deref() {
        if !matches!(target, "windows" | "linux" | "mac") {
            warnings.insert(SaveDiscoveryWarning::UnsupportedEntries);
            return false;
        }
        if target != os {
            return false;
        }
    }
    if let Some(target) = condition.store.as_deref() {
        if !matches!(
            target,
            "steam" | "gog" | "epic" | "amazon" | "origin" | "uplay" | "microsoft" | "other"
        ) {
            warnings.insert(SaveDiscoveryWarning::UnsupportedEntries);
            return false;
        }
        if target != store {
            return false;
        }
    }
    true
}

struct Context {
    os: &'static str,
    anchors: BTreeMap<&'static str, Vec<PathBuf>>,
    protected: BTreeSet<String>,
}

impl Context {
    fn native(game: &GameEntry, steam_roots: &[PathBuf], ubisoft_roots: &[PathBuf]) -> Self {
        let mut anchors = BTreeMap::<_, Vec<_>>::new();
        let mut insert = |key, path: Option<PathBuf>| {
            if let Some(path) = path.filter(|path| path.is_absolute()) {
                anchors.insert(key, vec![path]);
            }
        };
        insert("<home>", dirs::home_dir());
        insert("<base>", Some(game.install_path.clone()));
        insert("<xdgData>", dirs::data_dir());
        insert("<xdgConfig>", dirs::config_dir());
        if cfg!(windows) {
            insert("<winDocuments>", dirs::document_dir());
            insert("<winAppData>", dirs::data_dir());
            insert("<winLocalAppData>", dirs::data_local_dir());
            insert(
                "<winLocalAppDataLow>",
                dirs::data_local_dir().and_then(|path| path.parent().map(|p| p.join("LocalLow"))),
            );
            insert("<winPublic>", std::env::var_os("PUBLIC").map(PathBuf::from));
            insert(
                "<winProgramData>",
                std::env::var_os("PROGRAMDATA").map(PathBuf::from),
            );
            insert("<winDir>", std::env::var_os("WINDIR").map(PathBuf::from));
        }
        let roots = if game.store == StoreKind::Steam {
            let mut roots = crate::stores::steam::SteamAdapter::candidate_steam_roots();
            roots.extend_from_slice(steam_roots);
            if let Some(library) = game
                .install_path
                .parent()
                .filter(|p| p.file_name().is_some_and(|name| name == "common"))
                .and_then(Path::parent)
                .filter(|p| p.file_name().is_some_and(|name| name == "steamapps"))
                .and_then(Path::parent)
            {
                roots.push(library.to_path_buf());
            }
            roots
        } else if game.store == StoreKind::Ubisoft {
            super::ubisoft_launcher_roots(game, ubisoft_roots)
        } else {
            game.install_path
                .parent()
                .map(Path::to_path_buf)
                .into_iter()
                .collect()
        };
        let mut dedup_roots = BTreeMap::new();
        for path in roots.into_iter().filter(|path| path.is_absolute()) {
            dedup_roots
                .entry(normalize_path_key(&path))
                .or_insert(path);
        }
        anchors.insert("<root>", dedup_roots.into_values().collect());
        let protected = anchors
            .values()
            .flatten()
            .map(|path| normalize_path_key(path))
            .collect();
        Self {
            os: if cfg!(windows) { "windows" } else { "linux" },
            anchors,
            protected,
        }
    }
}

struct Scan {
    nodes: usize,
    results: BTreeMap<String, PathBuf>,
    warnings: BTreeSet<SaveDiscoveryWarning>,
}

impl Scan {
    fn new() -> Self {
        Self {
            nodes: 0,
            results: BTreeMap::new(),
            warnings: BTreeSet::new(),
        }
    }

    fn visit(&mut self) -> bool {
        if self.nodes >= MAX_NODES || self.results.len() >= MAX_RESULTS {
            self.warnings.insert(SaveDiscoveryWarning::ScanLimit);
            return false;
        }
        self.nodes += 1;
        true
    }

    fn io_error(&mut self, error: io::Error) {
        if error.kind() != io::ErrorKind::NotFound {
            crate::diag::log_warn("save_discovery", error.to_string());
            self.warnings.insert(SaveDiscoveryWarning::LocalScanFailed);
        }
    }

    fn resolve(&mut self, template: &str, context: &Context, game: &GameEntry) {
        let Some((anchor_name, suffix)) = template.split_once('>') else {
            self.warnings
                .insert(SaveDiscoveryWarning::UnsupportedEntries);
            return;
        };
        let anchor_name = format!("{anchor_name}>");
        let Some(anchors) = context.anchors.get(anchor_name.as_str()) else {
            self.warnings
                .insert(SaveDiscoveryWarning::UnsupportedEntries);
            return;
        };
        if !suffix.starts_with('/') {
            self.warnings
                .insert(SaveDiscoveryWarning::UnsupportedEntries);
            return;
        }
        let mut suffix = suffix.trim_start_matches('/').to_owned();
        for (placeholder, value) in [
            ("<game>", Some(game.install_dir_name.as_str())),
            ("<storeGameId>", Some(game.store_app_id.as_str())),
        ] {
            if suffix.contains(placeholder) {
                let Some(value) = value.filter(|value| safe_component(value)) else {
                    self.warnings
                        .insert(SaveDiscoveryWarning::UnsupportedEntries);
                    return;
                };
                suffix = suffix.replace(placeholder, &Pattern::escape(value));
            }
        }
        if suffix.contains("<osUserName>") {
            let username = dirs::home_dir()
                .and_then(|path| path.file_name().map(|s| s.to_string_lossy().into_owned()));
            let Some(username) = username.filter(|value| safe_component(value)) else {
                self.warnings
                    .insert(SaveDiscoveryWarning::UnsupportedEntries);
                return;
            };
            suffix = suffix.replace("<osUserName>", &Pattern::escape(&username));
        }
        suffix = suffix.replace("<storeUserId>", "*");
        let parts: Vec<_> = suffix.split('/').filter(|part| !part.is_empty()).collect();
        if parts.is_empty()
            || parts.len() > MAX_DEPTH
            || parts.iter().any(|part| {
                matches!(*part, "." | "..")
                    || part.contains(['\\', ':', '<', '>', '\0'])
                    || part.contains("**")
            })
            || !parts
                .iter()
                .any(|part| part.chars().any(char::is_alphanumeric))
        {
            self.warnings
                .insert(SaveDiscoveryWarning::UnsupportedEntries);
            return;
        }
        let patterns: Result<Vec<_>, _> = parts.iter().map(|part| Pattern::new(part)).collect();
        let Ok(patterns) = patterns else {
            self.warnings
                .insert(SaveDiscoveryWarning::UnsupportedEntries);
            return;
        };
        for anchor in anchors {
            if !self.visit() {
                break;
            }
            // Only roots supplied by the app/OS are opened with ambient authority.
            // Every manifest-controlled descendant is opened without following links.
            let directory = match Dir::open_ambient_dir(anchor, ambient_authority()) {
                Ok(dir) => dir,
                Err(error) => {
                    self.io_error(error);
                    continue;
                }
            };
            self.walk(&directory, anchor, &patterns, context);
        }
    }

    fn walk(&mut self, directory: &Dir, path: &Path, patterns: &[Pattern], context: &Context) {
        let Some((pattern, remaining)) = patterns.split_first() else {
            return;
        };
        if !pattern.as_str().contains(['*', '?', '[']) {
            if self.visit() {
                self.inspect(
                    directory,
                    path,
                    std::ffi::OsStr::new(pattern.as_str()),
                    remaining,
                    context,
                );
            }
            return;
        }
        let entries = match directory.entries() {
            Ok(entries) => entries,
            Err(error) => {
                self.io_error(error);
                return;
            }
        };
        for entry in entries {
            if !self.visit() {
                break;
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    self.io_error(error);
                    continue;
                }
            };
            let name = entry.file_name();
            if !pattern.matches_with(
                &name.to_string_lossy(),
                MatchOptions {
                    case_sensitive: !cfg!(windows),
                    require_literal_separator: true,
                    require_literal_leading_dot: false,
                },
            ) {
                continue;
            }
            self.inspect(directory, path, &name, remaining, context);
        }
    }

    fn inspect(
        &mut self,
        directory: &Dir,
        path: &Path,
        name: &std::ffi::OsStr,
        remaining: &[Pattern],
        context: &Context,
    ) {
        let metadata = match directory.symlink_metadata(name) {
            Ok(metadata) => metadata,
            Err(error) => {
                self.io_error(error);
                return;
            }
        };
        if metadata.file_type().is_symlink() || is_reparse_point(&metadata) {
            self.warnings
                .insert(SaveDiscoveryWarning::UnsupportedEntries);
            return;
        }
        let next_path = path.join(name);
        if remaining.is_empty() {
            if (metadata.is_dir() || metadata.is_file())
                && !context.protected.contains(&normalize_path_key(&next_path))
            {
                self.results
                    .entry(normalize_path_key(&next_path))
                    .or_insert(next_path);
            } else {
                self.warnings
                    .insert(SaveDiscoveryWarning::UnsupportedEntries);
            }
        } else if metadata.is_dir() {
            match directory.open_dir_nofollow(name) {
                Ok(child) => self.walk(&child, &next_path, remaining, context),
                Err(error) => self.io_error(error),
            }
        }
    }
}

fn safe_component(value: &str) -> bool {
    !value.is_empty()
        && !value.contains(['/', '\\', ':', '<', '>', '\0'])
        && matches!(
            Path::new(value).components().next(),
            Some(Component::Normal(_))
        )
}

fn is_reparse_point(metadata: &cap_std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use cap_std::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        let _ = metadata;
        false
    }
}

pub(super) fn discover(
    database: &Database,
    game: &GameEntry,
    steam_roots: &[PathBuf],
    ubisoft_roots: &[PathBuf],
) -> SaveDiscoveryReport {
    let mut scan = Scan::new();
    let matched = identify(database, game);
    let mut matched_game = None;
    match matched {
        Ok((title, entry)) => {
            matched_game = Some(title.to_owned());
            let context = Context::native(game, steam_roots, ubisoft_roots);
            for (pattern, rule) in &entry.files {
                if applies(rule, context.os, store_name(game.store), &mut scan.warnings) {
                    scan.resolve(pattern, &context, game);
                }
            }

            if entry
                .registry
                .values()
                .any(|rule| applies(rule, context.os, store_name(game.store), &mut scan.warnings))
            {
                scan.warnings
                    .insert(SaveDiscoveryWarning::UnsupportedEntries);
            }
        }
        Err(warning) => {
            scan.warnings.insert(warning);
        }
    }
    SaveDiscoveryReport {
        candidates: scan
            .results
            .into_values()
            .map(|path| SaveCandidate {
                path,
                source: "ludusavi_manifest".into(),
                confidence: "candidate".into(),
            })
            .collect(),
        database: database.status.clone(),
        matched_game,
        warnings: scan.warnings.into_iter().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Platform;
    use crate::save_discovery::database;
    use crate::save_discovery::SaveDatabaseStatus;
    use std::fs;

    fn fixture_database(yaml: &str) -> Database {
        database::parse(
            yaml.as_bytes(),
            SaveDatabaseStatus {
                origin: "bundled".into(),
                revision: "fixture".into(),
                game_count: 0,
                updated_at: None,
            },
        )
        .unwrap()
    }

    fn game(path: &Path) -> GameEntry {
        GameEntry {
            title: "Game".into(),
            store: StoreKind::Steam,
            store_app_id: "42".into(),
            build_version: "1".into(),
            install_path: path.to_path_buf(),
            install_dir_name: "Game".into(),
            executable_rel_path: None,
            size_bytes: 0,
            platform: Platform::current(),
        }
    }

    fn context(root: &Path) -> Context {
        Context {
            os: "windows",
            anchors: BTreeMap::from([
                ("<winDocuments>", vec![root.to_path_buf()]),
                ("<base>", vec![root.to_path_buf()]),
                ("<root>", vec![root.to_path_buf()]),
            ]),
            protected: BTreeSet::from([normalize_path_key(root)]),
        }
    }

    #[test]
    fn matches_store_ids_before_names_and_uses_extra_ids_aliases_and_cross_store_names() {
        let database = fixture_database(
            r#"
            Correct:
              steam: {id: 42}
              gog: {id: 99}
              id: {steamExtra: [43], gogExtra: [100]}
            Game:
              steam: {id: 77}
            Alias: {alias: Correct}
            "#,
        );
        let mut game = game(Path::new("unused"));
        assert_eq!(identify(&database, &game).unwrap().0, "Correct");
        game.store_app_id = "43".into();
        assert_eq!(identify(&database, &game).unwrap().0, "Correct");
        game.store = StoreKind::Gog;
        game.store_app_id = "100".into();
        assert_eq!(identify(&database, &game).unwrap().0, "Correct");
        game.store = StoreKind::Epic;
        game.title = "  ALIAS ".into();
        assert_eq!(identify(&database, &game).unwrap().0, "Correct");
        game.title = "Correct Deluxe".into();
        assert_eq!(
            identify(&database, &game).unwrap_err(),
            SaveDiscoveryWarning::UnmatchedGame
        );
    }

    #[test]
    fn only_unambiguous_install_names_match_and_alias_cycles_are_reported() {
        let database = fixture_database(
            r#"
            A: {installDir: {Shared: {}}}
            B: {installDir: {Shared: {}}}
            C: {alias: D}
            D: {alias: C}
            Unique: {installDir: {Only: {}}}
            "#,
        );
        let mut game = game(Path::new("unused"));
        game.install_dir_name = "Shared".into();
        assert_eq!(
            identify(&database, &game).unwrap_err(),
            SaveDiscoveryWarning::AmbiguousGame
        );
        game.install_dir_name = "Only".into();
        assert_eq!(identify(&database, &game).unwrap().0, "Unique");
        game.title = "C".into();
        assert_eq!(
            identify(&database, &game).unwrap_err(),
            SaveDiscoveryWarning::UnsupportedEntries
        );
    }

    #[test]
    fn filters_config_and_applies_os_and_store_conditions_without_ignoring_unknown_constraints() {
        let database = fixture_database(
            r#"
            Game:
              files:
                config: {tags: [config]}
                save: {tags: [save, config], when: [{os: windows, store: steam}, {os: linux, store: gog}]}
                future: {when: [{os: windows, futureConstraint: important}]}
              registry:
                HKEY_CURRENT_USER/Game: {tags: [save]}
            "#,
        );
        let files = &database.games["Game"].files;
        let mut warnings = BTreeSet::new();
        assert!(!applies(
            &files["config"],
            "windows",
            "steam",
            &mut warnings
        ));
        assert!(applies(&files["save"], "windows", "steam", &mut warnings));
        assert!(applies(&files["save"], "linux", "gog", &mut warnings));
        assert!(!applies(&files["save"], "linux", "steam", &mut warnings));
        assert!(!applies(
            &files["future"],
            "windows",
            "steam",
            &mut warnings
        ));
        assert!(warnings.contains(&SaveDiscoveryWarning::UnsupportedEntries));
        let report = discover(&database, &game(Path::new("unused")), &[], &[]);
        assert!(report
            .warnings
            .contains(&SaveDiscoveryWarning::UnsupportedEntries));
    }

    #[test]
    fn strips_trademark_symbols_without_fuzzy_matching_editions() {
        let database = fixture_database(
            r#"
            Control:
              files:
                "<winLocalAppData>/Remedy/Control": {tags: [save]}
            "#,
        );
        let mut entry = game(Path::new("unused"));
        entry.store = StoreKind::Epic;
        entry.store_app_id = "control-app".into();
        entry.title = "Control™".into();
        assert_eq!(identify(&database, &entry).unwrap().0, "Control");
        entry.title = "Control®".into();
        assert_eq!(identify(&database, &entry).unwrap().0, "Control");
        entry.title = "Control Deluxe".into();
        assert_eq!(
            identify(&database, &entry).unwrap_err(),
            SaveDiscoveryWarning::UnmatchedGame
        );
    }

    #[test]
    fn resolves_ubisoft_root_savegames_with_configured_launcher_root() {
        let temp = tempfile::tempdir().unwrap();
        let launcher_root = temp.path().join("Ubisoft Game Launcher");
        let save_dir = launcher_root
            .join("savegames")
            .join("1111-2222-3333-4444")
            .join("5059");
        fs::create_dir_all(&save_dir).unwrap();
        let install_dir = launcher_root.join("games").join("Sample Ubisoft");
        fs::create_dir_all(&install_dir).unwrap();

        let database = fixture_database(
            r#"
            Sample Ubisoft:
              files:
                "<root>/savegames/<storeUserId>/5059":
                  tags: [save]
                  when:
                    - store: uplay
            "#,
        );
        let entry = GameEntry {
            title: "Sample Ubisoft".into(),
            store: StoreKind::Ubisoft,
            store_app_id: "5059".into(),
            build_version: "1".into(),
            install_path: install_dir,
            install_dir_name: "Sample Ubisoft".into(),
            executable_rel_path: None,
            size_bytes: 0,
            platform: Platform::current(),
        };
        let report = discover(&database, &entry, &[], &[]);
        assert_eq!(report.matched_game.as_deref(), Some("Sample Ubisoft"));
        assert_eq!(report.candidates.len(), 1);
        assert_eq!(
            fs::canonicalize(&report.candidates[0].path).unwrap(),
            fs::canonicalize(&save_dir).unwrap()
        );
        assert_eq!(report.candidates[0].confidence, "candidate");
    }

    #[test]
    fn resolves_redirected_documents_and_only_matching_existing_account_save_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let documents = root.join("redirected");
        fs::create_dir_all(documents.join("20XX")).unwrap();
        let remote = root.join("userdata").join("123").join("42").join("remote");
        fs::create_dir_all(&remote).unwrap();
        fs::write(remote.join("user_1.dat"), b"save").unwrap();
        fs::write(remote.join("options.json"), b"config").unwrap();
        let mut context = context(root);
        context
            .anchors
            .insert("<winDocuments>", vec![documents.clone()]);
        let mut scan = Scan::new();
        let game = game(root);
        scan.resolve("<winDocuments>/20XX", &context, &game);
        scan.resolve(
            "<root>/userdata/<storeUserId>/<storeGameId>/remote/user_*.dat",
            &context,
            &game,
        );
        assert_eq!(scan.results.len(), 2);
        assert!(scan
            .results
            .values()
            .any(|path| path == &documents.join("20XX")));
        assert!(scan
            .results
            .values()
            .any(|path| path == &remote.join("user_1.dat")));
        assert!(scan.warnings.is_empty());
    }

    #[test]
    fn rejects_escape_unknown_absolute_recursive_and_whole_root_patterns_and_escapes_injected_globs(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root[1]");
        fs::create_dir_all(root.join("Game[1]")).unwrap();
        fs::create_dir_all(root.join("Game1")).unwrap();
        let context = context(&root);
        let mut game = game(&root);
        game.install_dir_name = "Game[1]".into();
        let mut scan = Scan::new();
        scan.resolve("<base>/<game>", &context, &game);
        assert_eq!(scan.results.len(), 1);
        assert!(scan.results.values().any(|path| path.ends_with("Game[1]")));
        for template in [
            "<base>",
            "<base>/..",
            "<base>/../outside",
            "<base>/*",
            "<base>/**/save",
            "<base>/C:/anything",
            "<base>/../../outside",
            "<base>/<unknown>/save",
            "/arbitrary/path",
            "<unknown>/Game",
            "<base>/./Game",
        ] {
            let mut rejected = Scan::new();
            rejected.resolve(template, &context, &game);
            assert!(rejected.results.is_empty(), "{template}");
            assert!(
                rejected
                    .warnings
                    .contains(&SaveDiscoveryWarning::UnsupportedEntries),
                "{template}"
            );
        }
    }

    #[test]
    fn stops_at_candidate_and_node_budgets_and_reports_partial_results() {
        let temp = tempfile::tempdir().unwrap();
        for index in 0..MAX_RESULTS + 1 {
            fs::write(temp.path().join(format!("save{index}.dat")), b"save").unwrap();
        }
        let context = context(temp.path());
        let game = game(temp.path());
        let mut scan = Scan::new();
        scan.resolve("<base>/save*.dat", &context, &game);
        assert_eq!(scan.results.len(), MAX_RESULTS);
        assert!(scan.warnings.contains(&SaveDiscoveryWarning::ScanLimit));
        let mut scan = Scan {
            nodes: MAX_NODES - 1,
            ..Scan::new()
        };
        scan.resolve("<base>/save1.dat", &context, &game);
        assert!(scan.results.is_empty());
        assert!(scan.warnings.contains(&SaveDiscoveryWarning::ScanLimit));
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_links_inside_manifest_paths() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        let outside = temp.path().join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("save.dat"), b"private").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("linked")).unwrap();
        let mut scan = Scan::new();
        scan.resolve("<base>/linked/*.dat", &context(&root), &game(&root));
        assert!(scan.results.is_empty());
        assert!(scan
            .warnings
            .contains(&SaveDiscoveryWarning::UnsupportedEntries));
    }
}
