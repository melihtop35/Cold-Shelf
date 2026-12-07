use crate::state::AppState;
use chrono::Utc;
use coldshelf_core::{ColdShelfCatalog, GameEntry, ManualGameSpec, ScanConfig, StoreKind};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{get_current_pid, Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tauri::{AppHandle, Emitter, Manager};

const POLL: Duration = Duration::from_secs(5);
const MAX_INTERVAL: Duration = Duration::from_secs(12);
static EXECUTABLES_REVISION: AtomicU64 = AtomicU64::new(0);
type ProcessIdentity = (Pid, u64);

#[cfg(target_os = "windows")]
fn awake_time() -> Result<Duration, String> {
    let mut ticks = 0u64;
    let success = unsafe {
        windows_sys::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime(&mut ticks)
    };
    if success == 0 {
        return Err(format!(
            "Cannot read awake time: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(Duration::from_nanos(ticks.saturating_mul(100)))
}

#[cfg(target_os = "windows")]
fn precise_process_start(pid: Pid) -> Option<u64> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid.as_u32());
        if handle.is_null() {
            return None;
        }
        let mut creation = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut exit = creation;
        let mut kernel = creation;
        let mut user = creation;
        let success =
            GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) != 0;
        CloseHandle(handle);
        success
            .then_some(((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64)
            .filter(|value| *value != 0)
    }
}

#[cfg(target_os = "linux")]
fn precise_process_start(pid: Pid) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", pid.as_u32())).ok()?;
    let fields = stat.rsplit_once(')')?.1.split_whitespace();
    fields
        .skip(19)
        .next()?
        .parse()
        .ok()
        .filter(|value| *value != 0)
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn precise_process_start(_pid: Pid) -> Option<u64> {
    None
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Candidate {
    key: String,
    root: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Observation {
    candidate: Candidate,
    executable: PathBuf,
}

fn is_launcher(path: &Path) -> bool {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    [
        "launcher",
        "updater",
        "setup",
        "installer",
        "uninstall",
        "crash",
        "redist",
        "anticheat",
        "anti_cheat",
        "bootstrap",
    ]
    .iter()
    .any(|name| stem.contains(name))
        || matches!(
            stem.as_str(),
            "steam"
                | "steamwebhelper"
                | "epicgameslauncher"
                | "origin"
                | "eadesktop"
                | "eabackgroundservice"
                | "ealauncher"
                | "upc"
                | "uplay"
                | "ubisoftconnect"
                | "galaxyclient"
                | "galaxyclientservice"
                | "amazongames"
                | "xbox"
                | "gamingservices"
                | "coldshelf"
        )
}

fn validated_executable(root: &Path, relative: &Path) -> Result<PathBuf, String> {
    if relative.as_os_str().is_empty()
        || relative.is_absolute()
        || relative.components().any(|part| {
            matches!(
                part,
                std::path::Component::ParentDir
                    | std::path::Component::Prefix(_)
                    | std::path::Component::RootDir
            )
        })
    {
        return Err("The executable must be inside the game installation folder.".into());
    }
    let root = root
        .canonicalize()
        .map_err(|error| format!("Cannot access the game installation: {error}"))?;
    let executable = root
        .join(relative)
        .canonicalize()
        .map_err(|error| format!("Cannot access the selected executable: {error}"))?;
    if !executable.starts_with(&root) || !executable.is_file() {
        return Err("The executable must be a file inside the game installation folder.".into());
    }
    #[cfg(target_os = "windows")]
    if !executable
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        return Err("Select a Windows executable (.exe) file.".into());
    }
    if is_launcher(&executable) {
        return Err(
            "Launchers, clients, installers and known helper programs cannot be tracked as games."
                .into(),
        );
    }
    Ok(executable)
}

fn executable_candidates(
    games: &[GameEntry],
    manual_games: &[ManualGameSpec],
    overrides: &BTreeMap<String, String>,
    epic_paths: &[PathBuf],
) -> Result<HashMap<PathBuf, Option<Candidate>>, String> {
    let mut paths = HashMap::new();
    let mut explicit_paths = HashSet::new();
    let epic_declared =
        coldshelf_core::stores::epic::EpicAdapter::declared_activity_executables(epic_paths);
    for game in games {
        let key = format!("{}:{}", game.store.as_str(), game.store_app_id);
        let explicit = overrides.contains_key(&key);
        let relative = if let Some(path) = overrides.get(&key) {
            Some(path.clone())
        } else {
            match game.store {
                StoreKind::Gog => {
                    coldshelf_core::stores::gog::GogAdapter::declared_primary_executable(game)
                        .map_err(|error| error.to_string())?
                }
                StoreKind::Manual => manual_games
                    .iter()
                    .find(|manual| {
                        manual.title == game.title
                            && manual.install_path == game.install_path
                            && manual.executable_rel_path.is_some()
                            && manual.executable_rel_path == game.executable_rel_path
                    })
                    .and_then(|manual| manual.executable_rel_path.clone()),
                StoreKind::Ea => {
                    coldshelf_core::stores::ea::EaAdapter::declared_activity_executable(game)
                }
                StoreKind::Xbox => {
                    coldshelf_core::stores::xbox::XboxAdapter::declared_activity_executable(game)
                }
                StoreKind::Epic => game.install_path.canonicalize().ok().and_then(|root| {
                    epic_declared
                        .get(&(game.store_app_id.clone(), root))
                        .cloned()
                        .flatten()
                }),
                _ => None,
            }
        };
        let Some(relative) = relative else { continue };
        let Ok(root) = game.install_path.canonicalize() else {
            continue;
        };
        let Ok(executable) = validated_executable(&root, Path::new(&relative)) else {
            continue;
        };
        let candidate = Candidate { key, root };
        if explicit && !explicit_paths.contains(&executable) {
            paths.insert(executable.clone(), Some(candidate));
            explicit_paths.insert(executable);
        } else if explicit || !explicit_paths.contains(&executable) {
            paths
                .entry(executable)
                .and_modify(|previous: &mut Option<Candidate>| {
                    if previous.as_ref() != Some(&candidate) {
                        *previous = None;
                    }
                })
                .or_insert(Some(candidate));
        }
    }
    Ok(paths)
}

#[tauri::command]
pub fn get_activity_executable_cmd(
    state: tauri::State<'_, AppState>,
    game_key: String,
) -> Result<(Option<String>, Option<String>), String> {
    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|error| error.to_string())?;
    let selected = catalog
        .list_local_activity_executables()
        .map_err(|error| error.to_string())?
        .remove(&game_key);
    let error = selected.as_ref().and_then(|path| {
        let Some(games) = state.cached_installed_games(Duration::from_secs(u64::MAX)) else {
            return Some(
                "Wait for the installed game scan to verify the selected executable.".into(),
            );
        };
        let Some(game) = games
            .iter()
            .find(|game| format!("{}:{}", game.store.as_str(), game.store_app_id) == game_key)
        else {
            return Some(
                "The selected game installation was not found; refresh the library.".into(),
            );
        };
        validated_executable(&game.install_path, Path::new(path)).err()
    });
    Ok((selected, error))
}

#[tauri::command]
pub async fn pick_activity_executable_cmd(
    state: tauri::State<'_, AppState>,
    game_key: String,
) -> Result<Option<String>, String> {
    let games = state
        .cached_installed_games(Duration::from_secs(u64::MAX))
        .ok_or("Wait for the installed game scan before choosing an executable.")?;
    let mut matching = games
        .iter()
        .filter(|game| format!("{}:{}", game.store.as_str(), game.store_app_id) == game_key);
    let game = matching
        .next()
        .ok_or("The selected game is not installed or was not found.")?;
    if matching.next().is_some() {
        return Err(
            "The game installation is ambiguous; refresh the library before selecting a file."
                .into(),
        );
    }
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_directory(&game.install_path)
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    let root = game
        .install_path
        .canonicalize()
        .map_err(|error| format!("Cannot access the game installation: {error}"))?;
    let path = file
        .path()
        .canonicalize()
        .map_err(|error| format!("Cannot access the selected executable: {error}"))?;
    let relative = path
        .strip_prefix(&root)
        .map_err(|_| "The executable must be inside the game installation folder.")?;
    validated_executable(&root, relative)?;
    let relative = relative
        .to_str()
        .ok_or("The selected executable path is not valid Unicode.")?
        .to_owned();
    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|error| error.to_string())?;
    let mut overrides = catalog
        .list_local_activity_executables()
        .map_err(|error| error.to_string())?;
    overrides.insert(game_key.clone(), relative.clone());
    let config = state
        .settings
        .lock()
        .map_err(|error| error.to_string())
        .map(|settings| crate::commands::scan_config_from_settings(&settings))?;
    let candidates =
        executable_candidates(&games, &config.manual_games, &overrides, &config.epic_paths)?;
    if candidates
        .get(&path)
        .and_then(Option::as_ref)
        .map(|candidate| candidate.key.as_str())
        != Some(game_key.as_str())
    {
        return Err("This executable is already selected for another game. Clear the other selection first.".into());
    }
    catalog
        .set_local_activity_executable(&game_key, Some(&relative))
        .map_err(|error| error.to_string())?;
    EXECUTABLES_REVISION.fetch_add(1, Ordering::SeqCst);
    Ok(Some(relative))
}

#[tauri::command]
pub fn clear_activity_executable_cmd(
    state: tauri::State<'_, AppState>,
    game_key: String,
) -> Result<(), String> {
    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|error| error.to_string())?;
    catalog
        .set_local_activity_executable(&game_key, None)
        .map_err(|error| error.to_string())?;
    EXECUTABLES_REVISION.fetch_add(1, Ordering::SeqCst);
    Ok(())
}

fn tracking_games(
    cached: Option<Vec<GameEntry>>,
    config: &ScanConfig,
    scan: impl FnOnce(&ScanConfig) -> Vec<GameEntry>,
) -> Vec<GameEntry> {
    cached.unwrap_or_else(|| {
        let mut config = config.clone();
        config.discover_drm_free = false;
        scan(&config)
    })
}

fn continuously_observed(
    previous: &HashMap<ProcessIdentity, Observation>,
    current: &HashMap<ProcessIdentity, Observation>,
) -> Vec<String> {
    let mut keys: Vec<String> = current
        .iter()
        .filter_map(|(id, observation)| {
            (previous.get(id) == Some(observation)).then_some(observation.candidate.key.clone())
        })
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

fn valid_interval(elapsed: Duration, wall_elapsed: i64) -> bool {
    elapsed <= MAX_INTERVAL
        && wall_elapsed >= 0
        && (wall_elapsed - elapsed.as_millis() as i64).abs() <= 3000
}

#[cfg(target_os = "windows")]
fn observed_elapsed(started: Duration, ended: Duration) -> Option<Duration> {
    ended.checked_sub(started)
}

fn associate_processes(
    processes: &HashMap<ProcessIdentity, (Option<Pid>, PathBuf)>,
    previous: &HashMap<ProcessIdentity, Observation>,
    candidates: &HashMap<PathBuf, Option<Candidate>>,
) -> HashMap<ProcessIdentity, Observation> {
    let mut observed = HashMap::new();
    for (id, (_, path)) in processes {
        if let Some(Some(candidate)) = candidates.get(path) {
            observed.insert(
                *id,
                Observation {
                    candidate: candidate.clone(),
                    executable: path.clone(),
                },
            );
        } else if !candidates.contains_key(path) {
            if let Some(prior) = previous.get(id).filter(|prior| prior.executable == *path) {
                observed.insert(*id, prior.clone());
            }
        }
    }
    for _ in 0..processes.len() {
        let by_pid: HashMap<Pid, (u64, Candidate)> = observed
            .iter()
            .map(|((pid, started), observation)| (*pid, (*started, observation.candidate.clone())))
            .collect();
        let before = observed.len();
        for (id, (parent, path)) in processes {
            if !observed.contains_key(id) {
                if let Some((parent_started, candidate)) = parent.and_then(|pid| by_pid.get(&pid)) {
                    if *parent_started < id.1
                        && path.starts_with(&candidate.root)
                        && !candidates.contains_key(path)
                        && !is_launcher(path)
                    {
                        observed.insert(
                            *id,
                            Observation {
                                candidate: candidate.clone(),
                                executable: path.clone(),
                            },
                        );
                    }
                }
            }
        }
        if observed.len() == before {
            break;
        }
    }
    observed
}

fn current_user_processes(
    system: &mut System,
) -> Result<HashMap<ProcessIdentity, (Option<Pid>, PathBuf)>, String> {
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_user(UpdateKind::Always),
    );
    let uid = get_current_pid()
        .ok()
        .and_then(|pid| system.process(pid))
        .and_then(|process| process.user_id())
        .cloned()
        .ok_or(
            "Cannot determine the current process owner; local playtime tracking is unavailable.",
        )?;
    let mut processes = HashMap::new();
    for (pid, process) in system.processes() {
        if process.user_id() != Some(&uid) {
            continue;
        }
        let Some(started) = precise_process_start(*pid) else {
            continue;
        };
        let Some(exe) = process.exe() else { continue };
        if let Ok(path) = exe.canonicalize() {
            processes.insert((*pid, started), (process.parent(), path));
        }
    }
    Ok(processes)
}

fn set_error(app: &AppHandle, error: Option<String>) {
    let state = app.state::<AppState>();
    let mut changed = false;
    if let Ok(mut current) = state.activity_tracking_error.lock() {
        if *current != error {
            if let Some(message) = &error {
                crate::diagnostics::append_log("ERROR", "activity_tracking", message);
            }
            *current = error;
            changed = true;
        }
    }
    if changed {
        let _ = app.emit("coldshelf://local-activity-status", ());
    }
}

fn clear_error_if(app: &AppHandle, expected: &str) {
    let state = app.state::<AppState>();
    let changed = match state.activity_tracking_error.lock() {
        Ok(mut current) if current.as_deref() == Some(expected) => {
            *current = None;
            true
        }
        _ => false,
    };
    if changed {
        let _ = app.emit("coldshelf://local-activity-status", ());
    }
}

pub fn spawn_activity_tracker(app: AppHandle) {
    thread::spawn(move || {
        let mut system = System::new();
        let mut previous: HashMap<ProcessIdentity, Observation> = HashMap::new();
        let mut last_time: Option<(Instant, i64, Option<Duration>)> = None;
        let mut candidates = HashMap::new();
        let mut last_candidates: Option<Instant> = None;
        let mut last_revision = 0;
        let mut scan_error: Option<String> = None;
        #[cfg(target_os = "windows")]
        let mut clock_error: Option<String> = None;
        loop {
            thread::sleep(POLL);
            let state = app.state::<AppState>();
            if state.quitting.load(Ordering::SeqCst) {
                break;
            }
            let (enabled, scan_config) = match state.settings.lock() {
                Ok(settings) => (
                    settings.local_playtime_tracking,
                    crate::commands::scan_config_from_settings(&settings),
                ),
                Err(error) => {
                    set_error(&app, Some(error.to_string()));
                    previous.clear();
                    last_time = None;
                    continue;
                }
            };
            if !enabled {
                previous.clear();
                last_time = None;
                last_candidates = None;
                scan_error = None;
                set_error(&app, None);
                continue;
            }
            let revision = EXECUTABLES_REVISION.load(Ordering::SeqCst);
            if revision != last_revision
                || last_candidates.is_none_or(|last| last.elapsed() >= Duration::from_secs(60))
            {
                if revision != last_revision {
                    previous.clear();
                    last_time = None;
                }
                let games = tracking_games(
                    state.cached_installed_games(Duration::from_secs(u64::MAX)),
                    &scan_config,
                    coldshelf_core::scan_all_games,
                );
                let overrides = match ColdShelfCatalog::open(&state.catalog_path)
                    .and_then(|catalog| catalog.list_local_activity_executables())
                {
                    Ok(overrides) => overrides,
                    Err(error) => {
                        let error = error.to_string();
                        set_error(&app, Some(error.clone()));
                        scan_error = Some(error);
                        previous.clear();
                        last_time = None;
                        continue;
                    }
                };
                candidates = match executable_candidates(
                    &games,
                    &scan_config.manual_games,
                    &overrides,
                    &scan_config.epic_paths,
                ) {
                    Ok(candidates) => candidates,
                    Err(error) => {
                        set_error(&app, Some(error.clone()));
                        scan_error = Some(error);
                        previous.clear();
                        last_time = None;
                        continue;
                    }
                };
                let valid_candidates: HashSet<_> = candidates
                    .values()
                    .filter_map(|value| value.as_ref())
                    .cloned()
                    .collect();
                previous.retain(|_, observation| valid_candidates.contains(&observation.candidate));
                last_candidates = Some(Instant::now());
                last_revision = revision;
                if let Some(error) = scan_error.take() {
                    clear_error_if(&app, &error);
                }
            }
            let parents = match current_user_processes(&mut system) {
                Ok(processes) => processes,
                Err(error) => {
                    set_error(&app, Some(error));
                    previous.clear();
                    last_time = None;
                    continue;
                }
            };
            clear_error_if(&app, "Cannot determine the current process owner; local playtime tracking is unavailable.");
            let observed = associate_processes(&parents, &previous, &candidates);
            let now = Instant::now();
            let wall = Utc::now().timestamp_millis();
            #[cfg(target_os = "windows")]
            let awake = match awake_time() {
                Ok(value) => {
                    if let Some(error) = clock_error.take() {
                        clear_error_if(&app, &error);
                    }
                    Some(value)
                }
                Err(error) => {
                    set_error(&app, Some(error.clone()));
                    clock_error = Some(error);
                    previous.clear();
                    last_time = None;
                    continue;
                }
            };
            #[cfg(not(target_os = "windows"))]
            let awake: Option<Duration> = None;
            if let Some((before, wall_before, awake_before)) = last_time {
                let elapsed = now.duration_since(before);
                let wall_elapsed = wall.saturating_sub(wall_before);
                if valid_interval(elapsed, wall_elapsed) {
                    #[cfg(target_os = "windows")]
                    let elapsed = match awake_before
                        .zip(awake)
                        .and_then(|(a, b)| observed_elapsed(a, b))
                    {
                        Some(elapsed) => elapsed,
                        None => {
                            set_error(
                                &app,
                                Some("Cannot determine the awake activity interval.".into()),
                            );
                            previous.clear();
                            last_time = None;
                            continue;
                        }
                    };
                    #[cfg(not(target_os = "windows"))]
                    let _ = awake_before;
                    let keys = continuously_observed(&previous, &observed);
                    if !keys.is_empty() && !elapsed.is_zero() {
                        let result =
                            ColdShelfCatalog::open(&state.catalog_path).and_then(|mut catalog| {
                                catalog.record_local_game_activity(
                                    &keys,
                                    elapsed.as_millis() as u64,
                                    wall / 1000,
                                )
                            });
                        match result {
                            Ok(()) => {
                                set_error(&app, None);
                                let _ = app.emit("coldshelf://local-activity-updated", &keys);
                            }
                            Err(error) => set_error(&app, Some(error.to_string())),
                        }
                    }
                }
            }
            previous = observed;
            last_time = Some((now, wall, awake));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use coldshelf_core::{Platform, StoreKind};

    #[test]
    fn tracker_scans_configured_games_if_library_cache_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let executable = if cfg!(windows) { "game.exe" } else { "game" };
        std::fs::write(dir.path().join(executable), b"game").unwrap();
        let spec = ManualGameSpec {
            title: "Test".into(),
            install_path: dir.path().to_path_buf(),
            executable_rel_path: Some(executable.into()),
            version_tag: None,
        };
        let config = ScanConfig {
            manual_games: vec![spec.clone()],
            ..ScanConfig::default()
        };
        let games = tracking_games(None, &config, |config| {
            assert!(!config.discover_drm_free);
            coldshelf_core::stores::scan_games_isolated(config)
        });
        assert_eq!(games.len(), 1);
        assert_eq!(
            executable_candidates(&games, &[spec], &BTreeMap::new(), &[])
                .unwrap()
                .len(),
            1
        );
        assert!(tracking_games(Some(Vec::new()), &config, |_| panic!(
            "cache must be reused"
        ))
        .is_empty());
    }

    fn game(root: &Path, executable: &str, id: &str) -> GameEntry {
        GameEntry {
            title: "Test".into(),
            store: StoreKind::Steam,
            store_app_id: id.into(),
            build_version: String::new(),
            install_path: root.to_path_buf(),
            install_dir_name: "test".into(),
            executable_rel_path: Some(executable.into()),
            size_bytes: 0,
            platform: Platform::current(),
        }
    }

    #[test]
    fn ambiguous_executables_and_parent_traversal_are_not_matched() {
        let exe = std::env::current_exe().unwrap();
        let root = exe.parent().unwrap();
        let name = exe.file_name().unwrap().to_str().unwrap();
        let first = game(root, name, "1");
        let second = game(root, name, "2");
        let traversal = game(
            root,
            &format!("..{}{}", std::path::MAIN_SEPARATOR, name),
            "3",
        );
        let manual = |game: &GameEntry| ManualGameSpec {
            title: game.title.clone(),
            install_path: game.install_path.clone(),
            executable_rel_path: game.executable_rel_path.clone(),
            version_tag: None,
        };
        let mut first = first;
        let mut second = second;
        let mut traversal = traversal;
        first.store = StoreKind::Manual;
        second.store = StoreKind::Manual;
        traversal.store = StoreKind::Manual;
        let unique = executable_candidates(
            std::slice::from_ref(&first),
            &[manual(&first)],
            &BTreeMap::new(),
            &[],
        )
        .unwrap();
        assert_eq!(
            unique
                .get(&exe.canonicalize().unwrap())
                .and_then(Option::as_ref)
                .map(|candidate| candidate.key.as_str()),
            Some("manual:1")
        );
        let specs = [manual(&first), manual(&second), manual(&traversal)];
        let paths =
            executable_candidates(&[first, second, traversal], &specs, &BTreeMap::new(), &[])
                .unwrap();
        assert_eq!(paths.len(), 1);
        assert_eq!(paths.get(&exe.canonicalize().unwrap()), Some(&None));
    }

    #[test]
    fn guessed_executables_are_not_trusted_and_gog_requires_primary_manifest() {
        let exe = std::env::current_exe().unwrap();
        let root = exe.parent().unwrap();
        let name = exe.file_name().unwrap().to_str().unwrap();
        let steam = game(root, name, "1");
        assert!(executable_candidates(&[steam], &[], &BTreeMap::new(), &[])
            .unwrap()
            .is_empty());

        let dir = std::env::temp_dir().join(format!("coldshelf-activity-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let filename = if cfg!(windows) { "game.exe" } else { "game" };
        std::fs::copy(&exe, dir.join(filename)).unwrap();
        let mut gog = game(&dir, filename, "42");
        gog.store = StoreKind::Gog;
        assert!(
            executable_candidates(&[gog.clone()], &[], &BTreeMap::new(), &[])
                .unwrap()
                .is_empty()
        );
        std::fs::write(
            dir.join("goggame-42.info"),
            format!(r#"{{"gameId":"42","playTasks":[{{"isPrimary":true,"path":"{filename}"}}]}}"#),
        )
        .unwrap();
        assert_eq!(
            executable_candidates(&[gog], &[], &BTreeMap::new(), &[])
                .unwrap()
                .values()
                .next()
                .and_then(Option::as_ref)
                .map(|candidate| candidate.key.as_str()),
            Some("gog:42")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn selected_executables_work_for_each_installed_store_without_tracking_clients() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("game.exe"), b"game").unwrap();
        for name in [
            "steam.exe",
            "EpicGamesLauncher.exe",
            "EADesktop.exe",
            "upc.exe",
            "GalaxyClient.exe",
            "AmazonGames.exe",
            "Xbox.exe",
            "game_launcher.exe",
            "EasyAntiCheat.exe",
        ] {
            std::fs::write(root.join(name), b"client").unwrap();
            assert!(
                validated_executable(root, Path::new(name)).is_err(),
                "{name}"
            );
        }
        assert!(validated_executable(root, Path::new("../outside.exe")).is_err());
        for store in [
            StoreKind::Steam,
            StoreKind::Epic,
            StoreKind::Gog,
            StoreKind::Ea,
            StoreKind::Ubisoft,
            StoreKind::Amazon,
            StoreKind::Xbox,
        ] {
            let mut item = game(root, "game.exe", "42");
            item.store = store;
            let key = format!("{}:42", store.as_str());
            let overrides = BTreeMap::from([(key.clone(), "game.exe".into())]);
            let candidates = executable_candidates(&[item], &[], &overrides, &[]).unwrap();
            assert_eq!(
                candidates
                    .values()
                    .next()
                    .and_then(Option::as_ref)
                    .map(|value| &value.key),
                Some(&key)
            );
        }
    }

    #[test]
    fn explicit_choice_resolves_shared_install_but_conflicting_choices_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("game.exe"), b"game").unwrap();
        std::fs::write(
            root.join("goggame-1.info"),
            r#"{"gameId":"1","playTasks":[{"isPrimary":true,"path":"game.exe"}]}"#,
        )
        .unwrap();
        let mut gog = game(root, "game.exe", "1");
        gog.store = StoreKind::Gog;
        let steam = game(root, "game.exe", "2");
        let game_path = root.join("game.exe").canonicalize().unwrap();
        let selected = BTreeMap::from([("steam:2".into(), "game.exe".into())]);
        for games in [[gog.clone(), steam.clone()], [steam.clone(), gog.clone()]] {
            let paths = executable_candidates(&games, &[], &selected, &[]).unwrap();
            assert_eq!(paths[&game_path].as_ref().unwrap().key, "steam:2");
        }
        let conflicting = BTreeMap::from([
            ("steam:2".into(), "game.exe".into()),
            ("gog:1".into(), "game.exe".into()),
        ]);
        let paths = executable_candidates(&[gog, steam], &[], &conflicting, &[]).unwrap();
        assert_eq!(paths[&game_path], None);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn observes_a_real_selected_process_without_counting_a_launcher() {
        struct TestProcess(std::process::Child);
        impl Drop for TestProcess {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let system_root = std::env::var_os("SystemRoot").expect("SystemRoot");
        let ping = PathBuf::from(system_root).join("System32").join("PING.EXE");
        for name in ["game.exe", "game_launcher.exe"] {
            std::fs::copy(&ping, dir.path().join(name)).unwrap();
        }
        let launch = |name| {
            TestProcess(
                std::process::Command::new(dir.path().join(name))
                    .args(["-n", "15", "127.0.0.1"])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .unwrap(),
            )
        };
        let game_process = launch("game.exe");
        let launcher = launch("game_launcher.exe");
        let game = game(dir.path(), "game.exe", "42");
        let paths = executable_candidates(
            &[game],
            &[],
            &BTreeMap::from([("steam:42".into(), "game.exe".into())]),
            &[],
        )
        .unwrap();
        let mut system = System::new();
        let mut first = HashMap::new();
        for _ in 0..30 {
            let processes = current_user_processes(&mut system).unwrap();
            first = associate_processes(&processes, &HashMap::new(), &paths);
            if first
                .keys()
                .any(|(pid, _)| pid.as_u32() == game_process.0.id())
            {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        assert!(first
            .keys()
            .any(|(pid, _)| pid.as_u32() == game_process.0.id()));
        assert!(!first.keys().any(|(pid, _)| pid.as_u32() == launcher.0.id()));
        let second = associate_processes(
            &current_user_processes(&mut system).unwrap(),
            &first,
            &paths,
        );
        let keys = continuously_observed(&first, &second);
        assert_eq!(keys, vec!["steam:42"]);
        let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
        catalog
            .record_local_game_activity(&keys, 1000, 100)
            .unwrap();
        assert_eq!(
            catalog
                .get_local_game_activity("steam:42")
                .unwrap()
                .unwrap()
                .elapsed_millis,
            1000
        );
    }

    #[test]
    fn declared_store_executables_are_matched_without_accepting_guesses() {
        let dir = tempfile::tempdir().unwrap();
        let ea_root = dir.path().join("ea");
        let xbox_root = dir.path().join("xbox");
        let epic_root = dir.path().join("epic");
        let epic_manifests = dir.path().join("manifests");
        for root in [&ea_root, &xbox_root, &epic_root, &epic_manifests] {
            std::fs::create_dir_all(root).unwrap();
        }
        for root in [&ea_root, &xbox_root, &epic_root] {
            std::fs::write(root.join("game.exe"), b"game").unwrap();
        }
        std::fs::write(
            ea_root.join("installerdata.xml"),
            "<contentID>ea-id</contentID><filePath>game.exe</filePath>",
        )
        .unwrap();
        std::fs::write(
            xbox_root.join("MicrosoftGame.config"),
            "<Game><Identity Name=\"xbox-id\"/><Executable Name=\"game.exe\"/></Game>",
        )
        .unwrap();
        std::fs::write(
            epic_manifests.join("game.item"),
            serde_json::json!({
                "AppName":"epic-id", "InstallLocation":epic_root, "LaunchExecutable":"game.exe"
            })
            .to_string(),
        )
        .unwrap();
        let mut ea = game(&ea_root, "wrong.exe", "ea-id");
        ea.store = StoreKind::Ea;
        let mut xbox = game(&xbox_root, "wrong.exe", "xbox-id");
        xbox.store = StoreKind::Xbox;
        let mut epic = game(&epic_root, "wrong.exe", "epic-id");
        epic.store = StoreKind::Epic;
        let candidates = executable_candidates(
            &[ea.clone(), xbox.clone(), epic.clone()],
            &[],
            &BTreeMap::new(),
            &[epic_manifests],
        )
        .unwrap();
        assert_eq!(candidates.len(), 3);
        std::fs::write(
            ea_root.join("installerdata.xml"),
            "<contentID>other</contentID><filePath>game.exe</filePath>",
        )
        .unwrap();
        std::fs::write(xbox_root.join("MicrosoftGame.config"), "<Game><Identity Name=\"xbox-id\"/><Executable Name=\"game.exe\"/><Executable Name=\"other.exe\"/></Game>").unwrap();
        assert!(
            executable_candidates(&[ea, xbox], &[], &BTreeMap::new(), &[])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn child_tracking_rejects_external_ambiguous_and_reused_processes() {
        let root = PathBuf::from("game-root");
        let executable = root.join("game.exe");
        let child = root.join("child.exe");
        let candidate = Candidate {
            key: "gog:1".into(),
            root: root.clone(),
        };
        let candidates = HashMap::from([(executable.clone(), Some(candidate))]);
        let parent = (Pid::from_u32(1), 10);
        let child_id = (Pid::from_u32(2), 11);
        let equal_start = (Pid::from_u32(3), 10);
        let external = (Pid::from_u32(4), 12);
        let launcher = (Pid::from_u32(5), 12);
        let processes = HashMap::from([
            (parent, (None, executable)),
            (child_id, (Some(parent.0), child.clone())),
            (equal_start, (Some(parent.0), root.join("same.exe"))),
            (
                external,
                (Some(parent.0), PathBuf::from("other").join("browser.exe")),
            ),
            (launcher, (Some(parent.0), root.join("updater.exe"))),
        ]);
        let observed = associate_processes(&processes, &HashMap::new(), &candidates);
        assert_eq!(observed.len(), 2);
        assert!(observed.contains_key(&parent) && observed.contains_key(&child_id));
        let orphan = HashMap::from([(child_id, (None, child))]);
        assert!(associate_processes(&orphan, &observed, &candidates).contains_key(&child_id));
        let reused = HashMap::from([((child_id.0, 13), (None, root.join("child.exe")))]);
        assert!(associate_processes(&reused, &observed, &candidates).is_empty());
        let changed_executable = HashMap::from([(child_id, (None, root.join("other.exe")))]);
        assert!(associate_processes(&changed_executable, &observed, &candidates).is_empty());
        let ambiguous = HashMap::from([(root.join("game.exe"), None)]);
        assert!(associate_processes(&processes, &HashMap::new(), &ambiguous).is_empty());
    }

    #[test]
    fn current_process_has_a_precise_stable_start_identity() {
        let pid = get_current_pid().unwrap();
        let first = precise_process_start(pid).unwrap();
        assert!(first > 0);
        assert_eq!(precise_process_start(pid), Some(first));
    }

    #[test]
    fn discontinuous_intervals_are_not_counted() {
        assert!(valid_interval(Duration::from_secs(5), 5000));
        assert!(!valid_interval(Duration::from_secs(13), 13000));
        assert!(!valid_interval(Duration::from_secs(5), -1));
        assert!(!valid_interval(Duration::from_secs(5), 8001));
        assert!(!valid_interval(Duration::from_secs(5), 1999));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn awake_clock_excludes_suspended_time_and_rejects_reversal() {
        assert!(awake_time().is_ok());
        assert_eq!(
            observed_elapsed(Duration::from_secs(10), Duration::from_secs(12)),
            Some(Duration::from_secs(2))
        );
        assert_eq!(
            observed_elapsed(Duration::from_secs(12), Duration::from_secs(10)),
            None
        );
    }

    #[test]
    fn continuity_requires_same_process_identity_and_game_and_counts_each_game_once() {
        let a = (Pid::from_u32(1), 100);
        let b = (Pid::from_u32(2), 100);
        let reused = (Pid::from_u32(3), 101);
        let changed = (Pid::from_u32(4), 100);
        let exec_changed = (Pid::from_u32(5), 100);
        let observation = |key: &str, path: &str| Observation {
            candidate: Candidate {
                key: key.into(),
                root: PathBuf::from("root"),
            },
            executable: PathBuf::from(path),
        };
        let previous = HashMap::from([
            (a, observation("steam:1", "game")),
            (b, observation("steam:1", "child")),
            ((reused.0, 100), observation("steam:2", "game")),
            (changed, observation("steam:3", "game")),
            (exec_changed, observation("steam:5", "game")),
        ]);
        let current = HashMap::from([
            (a, observation("steam:1", "game")),
            (b, observation("steam:1", "child")),
            (reused, observation("steam:2", "game")),
            (changed, observation("steam:4", "game")),
            (exec_changed, observation("steam:5", "other")),
        ]);
        assert_eq!(continuously_observed(&previous, &current), vec!["steam:1"]);
    }
}
