use crate::state::AppState;
use chrono::Utc;
use coldshelf_core::{
    ColdShelfCatalog, GameEntry, LocalActivityTrackingConfig, LocalActivityTrackingStatus,
    ManualGameSpec, ProcessTrackingMode, ScanConfig, StoreKind, DEFAULT_ACTIVITY_MAX_GAP_SECONDS,
    DEFAULT_ACTIVITY_POLL_SECONDS,
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{get_current_pid, Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tauri::{AppHandle, Emitter, Manager};

const POLL: Duration = Duration::from_secs(DEFAULT_ACTIVITY_POLL_SECONDS);
const MAX_INTERVAL: Duration = Duration::from_secs(DEFAULT_ACTIVITY_MAX_GAP_SECONDS);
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
    let mut fields = stat.rsplit_once(')')?.1.split_whitespace();
    fields
        .nth(19)?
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

#[derive(Clone, Debug)]
struct ResolvedTrackingGame {
    root: PathBuf,
    mode: ProcessTrackingMode,
    launcher_executable: Option<PathBuf>,
    ignored_paths: HashSet<PathBuf>,
    ignored_names: HashSet<String>,
    allow_external_children: bool,
}

impl ResolvedTrackingGame {
    fn new(root: PathBuf, mode: ProcessTrackingMode) -> Self {
        Self {
            root,
            mode,
            launcher_executable: None,
            ignored_paths: HashSet::new(),
            ignored_names: HashSet::new(),
            allow_external_children: false,
        }
    }

    fn is_ignored(&self, exe: &Path) -> bool {
        if self.ignored_paths.contains(exe) {
            return true;
        }
        let file_name = exe
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_ascii_lowercase);
        if file_name
            .as_deref()
            .is_some_and(|n| self.ignored_names.contains(n))
        {
            return true;
        }
        let stem = exe
            .file_stem()
            .and_then(|n| n.to_str())
            .map(str::to_ascii_lowercase);
        stem.as_deref()
            .is_some_and(|s| self.ignored_names.contains(s))
    }
}

#[derive(Clone, Debug, Default)]
struct TrackingRegistry {
    candidates: HashMap<PathBuf, Option<Candidate>>,
    launchers: HashMap<PathBuf, Option<Candidate>>,
    games: HashMap<String, ResolvedTrackingGame>,
    roots: Vec<(String, PathBuf)>,
}

fn is_store_client(path: &Path) -> bool {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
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

fn is_system_shell_or_runtime(path: &Path) -> bool {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
        stem.as_str(),
        "cmd"
            | "powershell"
            | "pwsh"
            | "conhost"
            | "explorer"
            | "rundll32"
            | "regsvr32"
            | "svchost"
            | "dllhost"
            | "msiexec"
            | "taskhostw"
            | "sh"
            | "bash"
            | "dash"
            | "zsh"
            | "fish"
            | "ash"
            | "xdg-open"
            | "gio"
            | "systemd"
            | "dbus-daemon"
    ) || is_store_client(path)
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
        || is_store_client(path)
}

fn validated_executable_with_options(
    root: &Path,
    relative: &Path,
    allow_launcher: bool,
) -> Result<PathBuf, String> {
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
    if is_store_client(&executable) {
        return Err(
            "Launchers, clients, installers and known helper programs cannot be tracked as games."
                .into(),
        );
    }
    if !allow_launcher && is_launcher(&executable) {
        return Err(
            "Launchers, clients, installers and known helper programs cannot be tracked as games."
                .into(),
        );
    }
    Ok(executable)
}

fn validated_executable(root: &Path, relative: &Path) -> Result<PathBuf, String> {
    validated_executable_with_options(root, relative, false)
}

fn store_declared_executable(
    game: &GameEntry,
    manual_games: &[ManualGameSpec],
    epic_declared: &HashMap<(String, PathBuf), Option<String>>,
) -> Result<Option<String>, String> {
    match game.store {
        StoreKind::Gog => {
            coldshelf_core::stores::gog::GogAdapter::declared_primary_executable(game)
                .map_err(|error| error.to_string())
        }
        StoreKind::Manual => Ok(manual_games
            .iter()
            .find(|manual| {
                manual.title == game.title
                    && manual.install_path == game.install_path
                    && manual.executable_rel_path.is_some()
                    && manual.executable_rel_path == game.executable_rel_path
            })
            .and_then(|manual| manual.executable_rel_path.clone())),
        StoreKind::Ea => {
            Ok(coldshelf_core::stores::ea::EaAdapter::declared_activity_executable(game))
        }
        StoreKind::Xbox => {
            Ok(coldshelf_core::stores::xbox::XboxAdapter::declared_activity_executable(game))
        }
        StoreKind::Epic => Ok(game.install_path.canonicalize().ok().and_then(|root| {
            epic_declared
                .get(&(game.store_app_id.clone(), root))
                .cloned()
                .flatten()
        })),
        _ => Ok(None),
    }
}

fn register_candidate_path(
    paths: &mut HashMap<PathBuf, Option<Candidate>>,
    explicit_paths: &mut HashSet<PathBuf>,
    executable: PathBuf,
    candidate: Candidate,
    explicit: bool,
) {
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

fn populate_ignored_entries(resolved: &mut ResolvedTrackingGame, entries: &[String]) {
    for raw in entries {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let normalized = trimmed.replace('\\', "/");
        if let Ok(canonical) = resolved.root.join(&normalized).canonicalize() {
            if canonical.starts_with(&resolved.root) {
                resolved.ignored_paths.insert(canonical);
            }
        }
        if !normalized.contains('/') {
            resolved
                .ignored_names
                .insert(normalized.to_ascii_lowercase());
        } else if let Some(name) = Path::new(&normalized)
            .file_name()
            .and_then(|n| n.to_str())
        {
            // Keep full relative path matching canonicalized above; only bare entries match by name.
            let _ = name;
        }
    }
}

fn tracking_registry(
    games: &[GameEntry],
    manual_games: &[ManualGameSpec],
    configs: &HashMap<String, LocalActivityTrackingConfig>,
    epic_paths: &[PathBuf],
) -> Result<TrackingRegistry, String> {
    let mut registry = TrackingRegistry::default();
    let mut explicit_candidate_paths = HashSet::new();
    let mut explicit_launcher_paths = HashSet::new();
    let epic_declared =
        coldshelf_core::stores::epic::EpicAdapter::declared_activity_executables(epic_paths);

    for game in games {
        let key = format!("{}:{}", game.store.as_str(), game.store_app_id);
        let Ok(root) = game.install_path.canonicalize() else {
            continue;
        };
        registry.roots.push((key.clone(), root.clone()));

        let cfg = configs.get(&key);
        let mode = cfg
            .map(|c| c.tracking_mode)
            .unwrap_or(ProcessTrackingMode::Automatic);
        let mut resolved_game = ResolvedTrackingGame::new(root.clone(), mode);
        if let Some(c) = cfg {
            resolved_game.allow_external_children = c.allow_external_children;
            populate_ignored_entries(&mut resolved_game, &c.ignored_executables);
        }

        let explicit_primary = cfg.and_then(|c| c.primary_executable.as_ref());
        let primary_rel = if let Some(path) = explicit_primary {
            Some((path.clone(), true))
        } else {
            store_declared_executable(game, manual_games, &epic_declared)?.map(|p| (p, false))
        };

        let candidate = Candidate {
            key: key.clone(),
            root: root.clone(),
        };

        if let Some((rel, explicit)) = primary_rel {
            if let Ok(exe) = validated_executable(&root, Path::new(&rel)) {
                if !resolved_game.is_ignored(&exe) {
                    register_candidate_path(
                        &mut registry.candidates,
                        &mut explicit_candidate_paths,
                        exe,
                        candidate.clone(),
                        explicit,
                    );
                }
            }
        }

        if let Some(c) = cfg {
            for rel in &c.additional_executables {
                if let Ok(exe) = validated_executable(&root, Path::new(rel)) {
                    if !resolved_game.is_ignored(&exe) {
                        register_candidate_path(
                            &mut registry.candidates,
                            &mut explicit_candidate_paths,
                            exe,
                            candidate.clone(),
                            true,
                        );
                    }
                }
            }
            if mode == ProcessTrackingMode::LauncherToChild {
                if let Some(launcher_rel) = &c.launcher_executable {
                    if let Ok(launcher_exe) =
                        validated_executable_with_options(&root, Path::new(launcher_rel), true)
                    {
                        resolved_game.launcher_executable = Some(launcher_exe.clone());
                        register_candidate_path(
                            &mut registry.launchers,
                            &mut explicit_launcher_paths,
                            launcher_exe,
                            candidate.clone(),
                            true,
                        );
                    }
                }
            }
        }

        registry.games.insert(key, resolved_game);
    }

    Ok(registry)
}

#[cfg(test)]
fn executable_candidates(
    games: &[GameEntry],
    manual_games: &[ManualGameSpec],
    overrides: &std::collections::BTreeMap<String, String>,
    epic_paths: &[PathBuf],
) -> Result<HashMap<PathBuf, Option<Candidate>>, String> {
    let configs: HashMap<String, LocalActivityTrackingConfig> = overrides
        .iter()
        .map(|(key, path)| {
            (
                key.clone(),
                LocalActivityTrackingConfig {
                    game_key: key.clone(),
                    tracking_mode: ProcessTrackingMode::Automatic,
                    primary_executable: Some(path.clone()),
                    additional_executables: Vec::new(),
                    launcher_executable: None,
                    ignored_executables: Vec::new(),
                    allow_external_children: false,
                },
            )
        })
        .collect();
    Ok(tracking_registry(games, manual_games, &configs, epic_paths)?.candidates)
}

fn find_single_installed_game<'a>(
    games: &'a [GameEntry],
    game_key: &str,
) -> Result<&'a GameEntry, String> {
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
    Ok(game)
}

fn build_tracking_status(
    catalog: &ColdShelfCatalog,
    state: &AppState,
    game_key: &str,
) -> Result<LocalActivityTrackingStatus, String> {
    let config = catalog
        .get_activity_tracking_config(game_key)
        .map_err(|e| e.to_string())?
        .unwrap_or_else(|| LocalActivityTrackingConfig {
            game_key: game_key.to_owned(),
            ..Default::default()
        });

    let mut warnings = Vec::new();
    let has_specific_paths = config.primary_executable.is_some()
        || !config.additional_executables.is_empty()
        || config.launcher_executable.is_some();

    if config.tracking_mode == ProcessTrackingMode::LauncherToChild
        && config.launcher_executable.is_none()
    {
        warnings.push(
            "Launcher-to-child mode works best when you select the bootstrap launcher executable."
                .to_owned(),
        );
    }

    if let Some(games) = state.cached_installed_games(Duration::from_secs(u64::MAX)) {
        if let Some(game) = games
            .iter()
            .find(|g| format!("{}:{}", g.store.as_str(), g.store_app_id) == game_key)
        {
            if let Some(primary) = &config.primary_executable {
                if let Err(err) = validated_executable(&game.install_path, Path::new(primary)) {
                    warnings.push(format!("Primary executable ({primary}): {err}"));
                }
            }
            for extra in &config.additional_executables {
                if let Err(err) = validated_executable(&game.install_path, Path::new(extra)) {
                    warnings.push(format!("Additional executable ({extra}): {err}"));
                }
            }
            if let Some(launcher) = &config.launcher_executable {
                if let Err(err) = validated_executable_with_options(
                    &game.install_path,
                    Path::new(launcher),
                    true,
                ) {
                    warnings.push(format!("Launcher executable ({launcher}): {err}"));
                }
            }
        } else if has_specific_paths {
            warnings.push(
                "The selected game installation was not found; refresh the library.".to_owned(),
            );
        }
    } else if has_specific_paths {
        warnings.push(
            "Wait for the installed game scan to verify configured executables.".to_owned(),
        );
    }

    Ok(LocalActivityTrackingStatus {
        config,
        validation_warnings: warnings,
        poll_interval_seconds: DEFAULT_ACTIVITY_POLL_SECONDS,
        max_gap_seconds: DEFAULT_ACTIVITY_MAX_GAP_SECONDS,
    })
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
pub async fn pick_activity_relative_executable_cmd(
    state: tauri::State<'_, AppState>,
    game_key: String,
    allow_launcher: bool,
) -> Result<Option<String>, String> {
    let games = state
        .cached_installed_games(Duration::from_secs(u64::MAX))
        .ok_or("Wait for the installed game scan before choosing an executable.")?;
    let game = find_single_installed_game(&games, &game_key)?;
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
    validated_executable_with_options(&root, relative, allow_launcher)?;
    let relative = relative
        .to_str()
        .ok_or("The selected executable path is not valid Unicode.")?
        .replace('\\', "/");
    Ok(Some(relative))
}

#[tauri::command]
pub async fn pick_activity_executable_cmd(
    state: tauri::State<'_, AppState>,
    game_key: String,
) -> Result<Option<String>, String> {
    let games = state
        .cached_installed_games(Duration::from_secs(u64::MAX))
        .ok_or("Wait for the installed game scan before choosing an executable.")?;
    let game = find_single_installed_game(&games, &game_key)?;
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
    let mut configs = catalog
        .all_activity_tracking_configs()
        .map_err(|error| error.to_string())?;
    configs
        .entry(game_key.clone())
        .or_insert_with(|| LocalActivityTrackingConfig {
            game_key: game_key.clone(),
            ..Default::default()
        })
        .primary_executable = Some(relative.clone());
    let scan_config = state
        .settings
        .lock()
        .map_err(|error| error.to_string())
        .map(|settings| crate::commands::scan_config_from_settings(&settings))?;
    let registry = tracking_registry(
        &games,
        &scan_config.manual_games,
        &configs,
        &scan_config.epic_paths,
    )?;
    if registry
        .candidates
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

#[tauri::command]
pub fn get_activity_tracking_config_cmd(
    state: tauri::State<'_, AppState>,
    game_key: String,
) -> Result<LocalActivityTrackingStatus, String> {
    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    build_tracking_status(&catalog, &state, &game_key)
}

#[tauri::command]
pub fn save_activity_tracking_config_cmd(
    state: tauri::State<'_, AppState>,
    config: LocalActivityTrackingConfig,
) -> Result<LocalActivityTrackingStatus, String> {
    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    let saved = catalog
        .save_activity_tracking_config(&config)
        .map_err(|e| e.to_string())?;
    EXECUTABLES_REVISION.fetch_add(1, Ordering::SeqCst);
    build_tracking_status(&catalog, &state, &saved.game_key)
}

#[tauri::command]
pub fn clear_activity_tracking_config_cmd(
    state: tauri::State<'_, AppState>,
    game_key: String,
) -> Result<LocalActivityTrackingStatus, String> {
    let catalog = ColdShelfCatalog::open(&state.catalog_path).map_err(|e| e.to_string())?;
    catalog
        .clear_activity_tracking_config(&game_key)
        .map_err(|e| e.to_string())?;
    EXECUTABLES_REVISION.fetch_add(1, Ordering::SeqCst);
    build_tracking_status(&catalog, &state, &game_key)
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

fn associate_processes_with_registry(
    processes: &HashMap<ProcessIdentity, (Option<Pid>, PathBuf)>,
    previous: &HashMap<ProcessIdentity, Observation>,
    promoted_children: &mut HashMap<ProcessIdentity, Observation>,
    registry: &TrackingRegistry,
) -> HashMap<ProcessIdentity, Observation> {
    let mut observed: HashMap<ProcessIdentity, Observation> = HashMap::new();
    let mut bootstrap_parents: HashMap<Pid, (u64, Candidate)> = HashMap::new();

    // Prune exited processes from promoted_children (guards against PID reuse across restarts).
    promoted_children.retain(|id, obs| {
        processes
            .get(id)
            .is_some_and(|(_, exe)| *exe == obs.executable)
            && !registry
                .games
                .get(&obs.candidate.key)
                .is_some_and(|g| g.is_ignored(&obs.executable))
    });

    // Step A: Direct configured/declared candidates, bootstrap launchers (uncounted), and
    // surviving child processes promoted on prior polls.
    for (id, (_, path)) in processes {
        if let Some(Some(candidate)) = registry.candidates.get(path) {
            if !registry
                .games
                .get(&candidate.key)
                .is_some_and(|g| g.is_ignored(path))
            {
                observed.insert(
                    *id,
                    Observation {
                        candidate: candidate.clone(),
                        executable: path.clone(),
                    },
                );
            }
            continue;
        }

        if let Some(Some(candidate)) = registry.launchers.get(path) {
            // Track as bootstrap parent only — NEVER add the launcher itself to `observed`.
            bootstrap_parents.insert(id.0, (id.1, candidate.clone()));
            continue;
        }

        if registry.candidates.contains_key(path) || registry.launchers.contains_key(path) {
            continue;
        }

        if let Some(prior) = promoted_children
            .get(id)
            .or_else(|| previous.get(id))
            .filter(|prior| prior.executable == *path)
        {
            if !registry
                .games
                .get(&prior.candidate.key)
                .is_some_and(|g| g.is_ignored(path))
            {
                observed.insert(*id, prior.clone());
            }
        }
    }

    // Step B: Descendant propagation (child processes of observed processes OR bootstrap launchers).
    for _ in 0..processes.len() {
        let observed_by_pid: HashMap<Pid, (u64, Candidate)> = observed
            .iter()
            .map(|((pid, started), obs)| (*pid, (*started, obs.candidate.clone())))
            .collect();
        let before = observed.len() + bootstrap_parents.len();

        for (id, (parent, path)) in processes {
            if observed.contains_key(id) || bootstrap_parents.contains_key(&id.0) {
                continue;
            }
            let Some(parent_pid) = *parent else { continue };

            let (from_bootstrap, parent_started, candidate) =
                if let Some((started, cand)) = bootstrap_parents.get(&parent_pid) {
                    (true, *started, cand.clone())
                } else if let Some((started, cand)) = observed_by_pid.get(&parent_pid) {
                    (false, *started, cand.clone())
                } else {
                    continue;
                };

            if parent_started > id.1 {
                continue;
            }
            if registry.candidates.contains_key(path) || registry.launchers.contains_key(path) {
                continue;
            }
            if is_store_client(path) {
                continue;
            }

            let resolved = registry.games.get(&candidate.key);
            let mode = resolved
                .map(|g| g.mode)
                .unwrap_or(ProcessTrackingMode::Automatic);
            if !from_bootstrap && mode == ProcessTrackingMode::DirectOnly {
                continue;
            }
            if resolved.is_some_and(|g| g.is_ignored(path)) {
                continue;
            }

            let in_game_root = path.starts_with(&candidate.root);
            let external_allowed = resolved.is_some_and(|g| g.allow_external_children)
                && !is_system_shell_or_runtime(path)
                && !registry
                    .roots
                    .iter()
                    .any(|(other_key, other_root)| *other_key != candidate.key && path.starts_with(other_root));

            if !in_game_root && !external_allowed {
                continue;
            }

            if is_launcher(path) {
                // Multi-hop launcher chains pass ancestry along when bootstrapped, without counting.
                if from_bootstrap {
                    bootstrap_parents.insert(id.0, (id.1, candidate));
                }
                continue;
            }

            let obs = Observation {
                candidate,
                executable: path.clone(),
            };
            observed.insert(*id, obs.clone());
            promoted_children.insert(*id, obs);
        }

        if observed.len() + bootstrap_parents.len() == before {
            break;
        }
    }

    observed
}

#[cfg(test)]
fn associate_processes(
    processes: &HashMap<ProcessIdentity, (Option<Pid>, PathBuf)>,
    previous: &HashMap<ProcessIdentity, Observation>,
    candidates: &HashMap<PathBuf, Option<Candidate>>,
) -> HashMap<ProcessIdentity, Observation> {
    let mut games = HashMap::new();
    let mut roots = Vec::new();
    for cand in candidates.values().flatten() {
        games.entry(cand.key.clone()).or_insert_with(|| {
            roots.push((cand.key.clone(), cand.root.clone()));
            ResolvedTrackingGame::new(
                cand.root.clone(),
                ProcessTrackingMode::Automatic,
            )
        });
    }
    let registry = TrackingRegistry {
        candidates: candidates.clone(),
        launchers: HashMap::new(),
        games,
        roots,
    };
    let mut promoted = HashMap::new();
    associate_processes_with_registry(processes, previous, &mut promoted, &registry)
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
        let mut promoted_children: HashMap<ProcessIdentity, Observation> = HashMap::new();
        let mut last_time: Option<(Instant, i64, Option<Duration>)> = None;
        let mut registry = TrackingRegistry::default();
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
                    promoted_children.clear();
                    last_time = None;
                    continue;
                }
            };
            if !enabled {
                previous.clear();
                promoted_children.clear();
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
                    promoted_children.clear();
                    last_time = None;
                }
                let games = tracking_games(
                    state.cached_installed_games(Duration::from_secs(u64::MAX)),
                    &scan_config,
                    coldshelf_core::scan_all_games,
                );
                let configs = match ColdShelfCatalog::open(&state.catalog_path)
                    .and_then(|catalog| catalog.all_activity_tracking_configs())
                {
                    Ok(configs) => configs,
                    Err(error) => {
                        let error = error.to_string();
                        set_error(&app, Some(error.clone()));
                        scan_error = Some(error);
                        previous.clear();
                        promoted_children.clear();
                        last_time = None;
                        continue;
                    }
                };
                registry = match tracking_registry(
                    &games,
                    &scan_config.manual_games,
                    &configs,
                    &scan_config.epic_paths,
                ) {
                    Ok(next) => next,
                    Err(error) => {
                        set_error(&app, Some(error.clone()));
                        scan_error = Some(error);
                        previous.clear();
                        promoted_children.clear();
                        last_time = None;
                        continue;
                    }
                };
                previous.retain(|_, observation| registry.games.contains_key(&observation.candidate.key));
                promoted_children
                    .retain(|_, observation| registry.games.contains_key(&observation.candidate.key));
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
                    promoted_children.clear();
                    last_time = None;
                    continue;
                }
            };
            clear_error_if(&app, "Cannot determine the current process owner; local playtime tracking is unavailable.");
            let observed = associate_processes_with_registry(
                &parents,
                &previous,
                &mut promoted_children,
                &registry,
            );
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
    use std::collections::BTreeMap;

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
        assert_eq!(observed.len(), 3);
        assert!(
            observed.contains_key(&parent)
                && observed.contains_key(&child_id)
                && observed.contains_key(&equal_start)
        );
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
    fn launcher_to_child_tracks_spawned_child_only_and_continues_after_launcher_exits() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let exe_name = |s: &str| if cfg!(windows) { format!("{s}.exe") } else { s.to_owned() };

        std::fs::write(root.join(exe_name("paradox_launcher")), b"launcher").unwrap();
        std::fs::write(root.join(exe_name("sub_bootstrap")), b"bootstrap").unwrap();
        std::fs::write(root.join(exe_name("real_game")), b"game").unwrap();
        std::fs::write(root.join(exe_name("crash_helper")), b"helper").unwrap();
        std::fs::write(root.join(exe_name("alt_dx12")), b"dx12").unwrap();

        let game_entry = game(&root, &exe_name("real_game"), "42");
        let configs = HashMap::from([(
            "steam:42".to_owned(),
            LocalActivityTrackingConfig {
                game_key: "steam:42".to_owned(),
                tracking_mode: ProcessTrackingMode::LauncherToChild,
                primary_executable: None,
                additional_executables: vec![exe_name("alt_dx12")],
                launcher_executable: Some(exe_name("paradox_launcher")),
                ignored_executables: vec![exe_name("crash_helper")],
                allow_external_children: false,
            },
        )]);

        let registry = tracking_registry(&[game_entry], &[], &configs, &[]).unwrap();
        let mut promoted = HashMap::new();

        let launcher_id = (Pid::from_u32(100), 50);
        let sub_launcher_id = (Pid::from_u32(101), 51);
        let child_game_id = (Pid::from_u32(102), 52);
        let ignored_id = (Pid::from_u32(103), 52);
        let launcher_path = root.join(exe_name("paradox_launcher")).canonicalize().unwrap();
        let sub_launcher_path = root.join(exe_name("sub_bootstrap")).canonicalize().unwrap();
        let child_game_path = root.join(exe_name("real_game")).canonicalize().unwrap();
        let ignored_path = root.join(exe_name("crash_helper")).canonicalize().unwrap();

        // Poll 1: Only bootstrap launcher runs -> 0 observed game processes (launcher idle not counted).
        let poll1_procs = HashMap::from([(launcher_id, (None, launcher_path.clone()))]);
        let obs1 =
            associate_processes_with_registry(&poll1_procs, &HashMap::new(), &mut promoted, &registry);
        assert!(obs1.is_empty());

        // Poll 2: Launcher -> sub_bootstrap -> real_game + crash_helper.
        let poll2_procs = HashMap::from([
            (launcher_id, (None, launcher_path)),
            (sub_launcher_id, (Some(launcher_id.0), sub_launcher_path)),
            (child_game_id, (Some(sub_launcher_id.0), child_game_path.clone())),
            (ignored_id, (Some(launcher_id.0), ignored_path)),
        ]);
        let obs2 = associate_processes_with_registry(&poll2_procs, &obs1, &mut promoted, &registry);
        assert_eq!(obs2.len(), 1);
        assert!(obs2.contains_key(&child_game_id));
        assert!(!obs2.contains_key(&launcher_id));
        assert!(!obs2.contains_key(&sub_launcher_id));
        assert!(!obs2.contains_key(&ignored_id));

        // Poll 3: Both launchers exited; real_game keeps running as an orphan -> continues tracking!
        let poll3_procs = HashMap::from([(child_game_id, (None, child_game_path.clone()))]);
        let obs3 = associate_processes_with_registry(&poll3_procs, &obs2, &mut promoted, &registry);
        assert!(obs3.contains_key(&child_game_id));
        assert_eq!(continuously_observed(&obs2, &obs3), vec!["steam:42"]);

        // Poll 4: Child process exits and PID 102 is reused with a new start time -> stopped tracking!
        let reused_procs = HashMap::from([((Pid::from_u32(102), 99), (None, child_game_path))]);
        let obs4 = associate_processes_with_registry(&reused_procs, &obs3, &mut promoted, &registry);
        assert!(obs4.is_empty());
        assert!(continuously_observed(&obs3, &obs4).is_empty());
    }

    #[test]
    fn direct_only_and_external_children_and_multi_exe_dedup_behave_as_configured() {
        let dir = tempfile::tempdir().unwrap();
        let root_a = dir.path().join("game_a");
        let root_b = dir.path().join("game_b");
        let external_dir = dir.path().join("shared_runtime");
        std::fs::create_dir_all(&root_a).unwrap();
        std::fs::create_dir_all(&root_b).unwrap();
        std::fs::create_dir_all(&external_dir).unwrap();

        let exe_name = |s: &str| if cfg!(windows) { format!("{s}.exe") } else { s.to_owned() };
        for p in [
            root_a.join(exe_name("main")),
            root_a.join(exe_name("dx12")),
            root_a.join(exe_name("child")),
            root_b.join(exe_name("other_game")),
            external_dir.join(exe_name("companion")),
            external_dir.join(exe_name("cmd")),
        ] {
            std::fs::write(&p, b"bin").unwrap();
        }

        let entry_a = game(&root_a, &exe_name("main"), "a");
        let entry_b = game(&root_b, &exe_name("other_game"), "b");

        // Case 1: DirectOnly ignores child processes.
        let configs_direct = HashMap::from([(
            "steam:a".to_owned(),
            LocalActivityTrackingConfig {
                game_key: "steam:a".to_owned(),
                tracking_mode: ProcessTrackingMode::DirectOnly,
                primary_executable: Some(exe_name("main")),
                additional_executables: vec![exe_name("dx12")],
                launcher_executable: None,
                ignored_executables: vec![],
                allow_external_children: false,
            },
        )]);
        let reg_direct = tracking_registry(std::slice::from_ref(&entry_a), &[], &configs_direct, &[]).unwrap();
        let p_main = (Pid::from_u32(10), 1);
        let p_dx12 = (Pid::from_u32(11), 2);
        let p_child = (Pid::from_u32(12), 3);
        let procs = HashMap::from([
            (p_main, (None, root_a.join(exe_name("main")).canonicalize().unwrap())),
            (p_dx12, (None, root_a.join(exe_name("dx12")).canonicalize().unwrap())),
            (p_child, (Some(p_main.0), root_a.join(exe_name("child")).canonicalize().unwrap())),
        ]);
        let mut promoted = HashMap::new();
        let obs = associate_processes_with_registry(&procs, &HashMap::new(), &mut promoted, &reg_direct);
        assert_eq!(obs.len(), 2);
        assert!(!obs.contains_key(&p_child));
        // Running both main + dx12 counts steam:a only once per interval.
        let obs_next = associate_processes_with_registry(&procs, &obs, &mut promoted, &reg_direct);
        assert_eq!(continuously_observed(&obs, &obs_next), vec!["steam:a"]);

        // Case 2: allow_external_children allows external companion, still blocks OS shell & other game root.
        let configs_ext = HashMap::from([(
            "steam:a".to_owned(),
            LocalActivityTrackingConfig {
                game_key: "steam:a".to_owned(),
                tracking_mode: ProcessTrackingMode::Automatic,
                primary_executable: Some(exe_name("main")),
                additional_executables: vec![],
                launcher_executable: None,
                ignored_executables: vec![],
                allow_external_children: true,
            },
        )]);
        let reg_ext = tracking_registry(&[entry_a, entry_b], &[], &configs_ext, &[]).unwrap();
        let p_comp = (Pid::from_u32(20), 5);
        let p_shell = (Pid::from_u32(21), 5);
        let p_other_root = (Pid::from_u32(22), 5);
        let procs_ext = HashMap::from([
            (p_main, (None, root_a.join(exe_name("main")).canonicalize().unwrap())),
            (p_comp, (Some(p_main.0), external_dir.join(exe_name("companion")).canonicalize().unwrap())),
            (p_shell, (Some(p_main.0), external_dir.join(exe_name("cmd")).canonicalize().unwrap())),
            (p_other_root, (Some(p_main.0), root_b.join(exe_name("other_game")).canonicalize().unwrap())),
        ]);
        let mut promoted_ext = HashMap::new();
        let obs_ext = associate_processes_with_registry(&procs_ext, &HashMap::new(), &mut promoted_ext, &reg_ext);
        assert!(obs_ext.contains_key(&p_comp));
        assert!(!obs_ext.contains_key(&p_shell));
        assert!(!obs_ext.contains_key(&p_other_root));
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
