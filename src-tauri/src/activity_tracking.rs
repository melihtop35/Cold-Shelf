use crate::state::AppState;
use chrono::Utc;
use coldshelf_core::{ColdShelfCatalog, GameEntry, ManualGameSpec, ScanConfig, StoreKind};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{get_current_pid, Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tauri::{AppHandle, Emitter, Manager};

const POLL: Duration = Duration::from_secs(5);
const MAX_INTERVAL: Duration = Duration::from_secs(12);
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
    ["launcher", "updater", "setup", "installer", "uninstall"]
        .iter()
        .any(|name| stem.contains(name))
}

fn executable_candidates(
    games: &[GameEntry],
    manual_games: &[ManualGameSpec],
) -> Result<HashMap<PathBuf, Option<Candidate>>, String> {
    let mut paths = HashMap::new();
    for game in games {
        let relative = match game.store {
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
            _ => None,
        };
        let Some(relative) = relative else { continue };
        let relative = Path::new(&relative);
        if relative.is_absolute()
            || relative
                .components()
                .any(|part| matches!(part, std::path::Component::ParentDir))
        {
            continue;
        }
        if is_launcher(relative) {
            continue;
        }
        let Ok(root) = game.install_path.canonicalize() else {
            continue;
        };
        let Ok(executable) = root.join(relative).canonicalize() else {
            continue;
        };
        if !executable.starts_with(&root) || !executable.is_file() {
            continue;
        }
        let candidate = Candidate {
            key: format!("{}:{}", game.store.as_str(), game.store_app_id),
            root,
        };
        paths
            .entry(executable)
            .and_modify(|previous: &mut Option<Candidate>| {
                if previous.as_ref() != Some(&candidate) {
                    *previous = None;
                }
            })
            .or_insert(Some(candidate));
    }
    Ok(paths)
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
            if last_candidates.is_none_or(|last| last.elapsed() >= Duration::from_secs(60)) {
                let games = tracking_games(
                    state.cached_installed_games(Duration::from_secs(u64::MAX)),
                    &scan_config,
                    coldshelf_core::scan_all_games,
                );
                candidates = match executable_candidates(&games, &scan_config.manual_games) {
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
                if let Some(error) = scan_error.take() {
                    clear_error_if(&app, &error);
                }
            }
            system.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing()
                    .with_exe(UpdateKind::Always)
                    .with_user(UpdateKind::Always),
            );
            let current_uid = get_current_pid()
                .ok()
                .and_then(|pid| system.process(pid))
                .and_then(|process| process.user_id())
                .cloned();
            let Some(current_uid) = current_uid else {
                set_error(&app, Some("Cannot determine the current process owner; local playtime tracking is unavailable.".into()));
                previous.clear();
                last_time = None;
                continue;
            };
            clear_error_if(&app, "Cannot determine the current process owner; local playtime tracking is unavailable.");
            let mut parents = HashMap::new();
            for (pid, process) in system.processes() {
                if process.user_id() != Some(&current_uid) {
                    continue;
                }
                let Some(started) = precise_process_start(*pid) else {
                    continue;
                };
                let id = (*pid, started);
                let Some(exe) = process.exe() else { continue };
                if let Ok(path) = exe.canonicalize() {
                    parents.insert(id, (process.parent(), path));
                }
            }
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
        let config = ScanConfig { manual_games: vec![spec.clone()], ..ScanConfig::default() };
        let games = tracking_games(None, &config, |config| {
            assert!(!config.discover_drm_free);
            coldshelf_core::stores::scan_games_isolated(config)
        });
        assert_eq!(games.len(), 1);
        assert_eq!(executable_candidates(&games, &[spec]).unwrap().len(), 1);
        assert!(tracking_games(Some(Vec::new()), &config, |_| panic!("cache must be reused")).is_empty());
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
        let unique =
            executable_candidates(std::slice::from_ref(&first), &[manual(&first)]).unwrap();
        assert_eq!(
            unique
                .get(&exe.canonicalize().unwrap())
                .and_then(Option::as_ref)
                .map(|candidate| candidate.key.as_str()),
            Some("manual:1")
        );
        let specs = [manual(&first), manual(&second), manual(&traversal)];
        let paths = executable_candidates(&[first, second, traversal], &specs).unwrap();
        assert_eq!(paths.len(), 1);
        assert_eq!(paths.get(&exe.canonicalize().unwrap()), Some(&None));
    }

    #[test]
    fn guessed_executables_are_not_trusted_and_gog_requires_primary_manifest() {
        let exe = std::env::current_exe().unwrap();
        let root = exe.parent().unwrap();
        let name = exe.file_name().unwrap().to_str().unwrap();
        let steam = game(root, name, "1");
        assert!(executable_candidates(&[steam], &[]).unwrap().is_empty());

        let dir = std::env::temp_dir().join(format!("coldshelf-activity-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let filename = if cfg!(windows) { "game.exe" } else { "game" };
        std::fs::copy(&exe, dir.join(filename)).unwrap();
        let mut gog = game(&dir, filename, "42");
        gog.store = StoreKind::Gog;
        assert!(executable_candidates(&[gog.clone()], &[])
            .unwrap()
            .is_empty());
        std::fs::write(
            dir.join("goggame-42.info"),
            format!(r#"{{"gameId":"42","playTasks":[{{"isPrimary":true,"path":"{filename}"}}]}}"#),
        )
        .unwrap();
        assert_eq!(
            executable_candidates(&[gog], &[])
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
