pub mod accounts;
pub mod archive;
pub mod emulators;
pub mod game_actions;
pub mod launcher;
pub mod library;
pub mod media;
pub mod restore;
pub mod saves;
pub mod storage;
pub mod themes;
pub mod vault;

use crate::diagnostics::append_log;
use crate::state::{AppSettings, AppState, LaunchRestoreIntent};
use coldshelf_core::{Platform, ProgressReporter, ScanConfig, CORE_VERSION, SPEC_VERSION};
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub core_version: &'static str,
    pub spec_version: &'static str,
    pub platform: Platform,
    pub is_elevated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct JobStartedDto {
    pub job_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct JobProgressPayload {
    pub job_id: String,
    pub phase: String,
    pub current_file: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub bytes_processed: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub bytes_per_sec: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub eta_seconds: Option<u64>,
    pub current_volume: u32,
    pub total_volumes: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VolumeSwapRequiredPayload {
    pub job_id: String,
    pub archive_id: String,
    pub game_title: String,
    pub expected_volume_index: u32,
    pub total_volumes: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct JobFinishedPayload<T> {
    pub job_id: String,
    pub result: T,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TaskProgressPayload {
    pub task: String,
    pub stage: String,
    pub current_item: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub current: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total: u64,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct JobErrorPayload {
    pub job_id: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ConfirmQuitActiveJobPayload {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub active_job_count: usize,
}

struct ProgressTracker {
    job_started_at: Instant,
    phase: String,
    phase_started_at: Instant,
    samples: VecDeque<(Instant, u64)>,
    last_emit: Instant,
    last_log: Instant,
}

pub(crate) struct TauriProgressReporter {
    app: AppHandle,
    event_name: &'static str,
    job_id: String,
    tracker: Mutex<ProgressTracker>,
}

impl TauriProgressReporter {
    pub(crate) fn new(app: AppHandle, event_name: &'static str, job_id: String) -> Self {
        let now = Instant::now();
        Self {
            app,
            event_name,
            job_id,
            tracker: Mutex::new(ProgressTracker {
                job_started_at: now,
                phase: String::new(),
                phase_started_at: now,
                samples: VecDeque::with_capacity(128),
                last_emit: now - Duration::from_millis(200),
                last_log: now,
            }),
        }
    }
}

impl ProgressReporter for TauriProgressReporter {
    fn on_progress(&self, phase: &str, bytes_processed: u64, total_bytes: u64, current_item: &str) {
        const ROLLING_WINDOW: Duration = Duration::from_secs(10);
        const LOG_INTERVAL: Duration = Duration::from_secs(30);

        let now = Instant::now();
        let (should_emit, speed, eta_seconds) = if let Ok(mut tr) = self.tracker.lock() {
            let phase_changed = tr.phase != phase;
            if phase_changed {
                if !tr.phase.is_empty() {
                    let prev_secs = tr.phase_started_at.elapsed().as_secs_f64();
                    append_log(
                        "INFO",
                        "job_progress",
                        &format!(
                            "job_id={} phase_end={} duration_s={prev_secs:.2}",
                            self.job_id, tr.phase
                        ),
                    );
                }
                tr.phase = phase.to_owned();
                tr.phase_started_at = now;
                tr.samples.clear();
                tr.last_log = now;
                append_log(
                    "INFO",
                    "job_progress",
                    &format!(
                        "job_id={} phase_start={} total_bytes={} item='{}'",
                        self.job_id, phase, total_bytes, current_item
                    ),
                );
            }

            tr.samples.push_back((now, bytes_processed));
            while tr
                .samples
                .front()
                .is_some_and(|(t, _)| now.duration_since(*t) > ROLLING_WINDOW && tr.samples.len() > 2)
            {
                tr.samples.pop_front();
            }

            let rolling_speed = tr.samples.front().and_then(|&(t0, b0)| {
                let dt = now.duration_since(t0).as_secs_f64();
                if dt >= 0.5 && bytes_processed >= b0 {
                    Some(((bytes_processed - b0) as f64 / dt) as u64)
                } else {
                    None
                }
            });
            let phase_dt = now.duration_since(tr.phase_started_at).as_secs_f64();
            let phase_avg_speed = if phase_dt >= 0.25 && bytes_processed > 0 {
                (bytes_processed as f64 / phase_dt) as u64
            } else {
                0
            };
            let speed = rolling_speed.unwrap_or(phase_avg_speed);

            let eta_seconds = if total_bytes == 0 {
                None
            } else if bytes_processed >= total_bytes {
                Some(0)
            } else {
                (total_bytes - bytes_processed).checked_div(speed)
            };

            if total_bytes > 0 && now.duration_since(tr.last_log) >= LOG_INTERVAL {
                tr.last_log = now;
                let pct = (bytes_processed as f64 / total_bytes as f64) * 100.0;
                let rolling_mib_s = speed as f64 / (1024.0 * 1024.0);
                let phase_mib_s = phase_avg_speed as f64 / (1024.0 * 1024.0);
                let total_elapsed_s = now.duration_since(tr.job_started_at).as_secs_f64();
                append_log(
                    "INFO",
                    "job_progress",
                    &format!(
                        "job_id={} phase={} pct={pct:.1}% processed={}/{} rolling_mib_s={rolling_mib_s:.2} phase_avg_mib_s={phase_mib_s:.2} eta_s={:?} elapsed_s={total_elapsed_s:.1} item='{}'",
                        self.job_id,
                        phase,
                        bytes_processed,
                        total_bytes,
                        eta_seconds,
                        current_item
                    ),
                );
            }

            let at_end = total_bytes > 0 && bytes_processed >= total_bytes;
            let emit = phase_changed || at_end || now.duration_since(tr.last_emit).as_millis() >= 100;
            if emit {
                tr.last_emit = now;
            }
            (emit, speed, eta_seconds)
        } else {
            (true, 0, None)
        };

        if !should_emit {
            return;
        }

        let _ = self.app.emit(
            self.event_name,
            JobProgressPayload {
                job_id: self.job_id.clone(),
                phase: phase.to_owned(),
                current_file: current_item.to_owned(),
                bytes_processed,
                total_bytes,
                bytes_per_sec: speed,
                eta_seconds,
                current_volume: 1,
                total_volumes: 1,
            },
        );
    }
}

pub(crate) fn remove_cancel_token(app: &AppHandle, job_id: &str) {
    if let Ok(mut map) = app.state::<AppState>().cancel_tokens.lock() {
        map.remove(job_id);
    }
}

pub(crate) struct TauriTaskProgressReporter {
    app: AppHandle,
    task: String,
    last_emit: Mutex<(String, Instant)>,
}

impl TauriTaskProgressReporter {
    pub(crate) fn new(app: AppHandle, task: &str) -> Self {
        let past = Instant::now() - std::time::Duration::from_secs(1);
        Self {
            app,
            task: task.to_owned(),
            last_emit: Mutex::new((String::new(), past)),
        }
    }

    pub(crate) fn emit_stage(&self, stage: &str, current: u64, total: u64, current_item: &str) {
        self.on_progress(stage, current, total, current_item);
    }
}

impl ProgressReporter for TauriTaskProgressReporter {
    fn on_progress(&self, stage: &str, current: u64, total: u64, current_item: &str) {
        let should_emit = if let Ok(mut guard) = self.last_emit.lock() {
            let stage_changed = guard.0 != stage;
            let at_end = total > 0 && current >= total;
            if stage_changed || at_end || guard.1.elapsed().as_millis() >= 80 {
                guard.0 = stage.to_owned();
                guard.1 = Instant::now();
                true
            } else {
                false
            }
        } else {
            true
        };
        if !should_emit {
            return;
        }
        let _ = self.app.emit(
            "coldshelf://task-progress",
            TaskProgressPayload {
                task: self.task.clone(),
                stage: stage.to_owned(),
                current_item: current_item.to_owned(),
                current,
                total,
                done: false,
            },
        );
    }
}

impl Drop for TauriTaskProgressReporter {
    fn drop(&mut self) {
        let _ = self.app.emit(
            "coldshelf://task-progress",
            TaskProgressPayload {
                task: self.task.clone(),
                stage: String::new(),
                current_item: String::new(),
                current: 0,
                total: 0,
                done: true,
            },
        );
    }
}

pub(crate) fn scan_config_from_settings(settings: &AppSettings) -> ScanConfig {
    ScanConfig {
        steam_paths: settings.steam_paths.clone(),
        gog_paths: settings.gog_paths.clone(),
        epic_paths: settings.epic_paths.clone(),
        amazon_paths: settings.amazon_paths.clone(),
        ea_paths: settings.ea_paths.clone(),
        ubisoft_paths: settings.ubisoft_paths.clone(),
        manual_games: settings.manual_games.clone(),
        emulator_profiles: settings.emulator_profiles.clone(),
        include_xbox_game_pass: settings.include_xbox_game_pass,
        discover_drm_free: true,
    }
}

pub(crate) fn is_process_elevated() -> bool {
    #[cfg(target_os = "windows")]
    {
        unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

#[cfg(target_os = "windows")]
fn quote_windows_arg(arg: &str) -> Result<String, String> {
    if arg.contains('\0') || arg.contains('\r') || arg.contains('\n') {
        return Err("Launch argument contains disallowed control characters".to_owned());
    }
    let needs_quotes = arg.is_empty() || arg.chars().any(|c| c == ' ' || c == '\t' || c == '"');
    if !needs_quotes {
        return Ok(arg.to_owned());
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            out.push_str(&"\\".repeat(backslashes * 2 + 1));
            out.push('"');
            backslashes = 0;
        } else {
            if backslashes > 0 {
                out.push_str(&"\\".repeat(backslashes));
                backslashes = 0;
            }
            out.push(ch);
        }
    }
    if backslashes > 0 {
        out.push_str(&"\\".repeat(backslashes * 2));
    }
    out.push('"');
    Ok(out)
}

#[cfg(target_os = "windows")]
fn build_relaunch_parameters(
    restore_source: Option<&str>,
    restore_dest: Option<&str>,
) -> Result<String, String> {
    let mut parts = Vec::new();
    if let Some(src) = restore_source.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push("--restore-source".to_owned());
        parts.push(quote_windows_arg(src)?);
        if let Some(dest) = restore_dest.map(str::trim).filter(|s| !s.is_empty()) {
            parts.push("--restore-dest".to_owned());
            parts.push(quote_windows_arg(dest)?);
        }
    }
    Ok(parts.join(" "))
}

#[tauri::command]
pub fn get_app_info() -> AppInfo {
    AppInfo {
        name: "ColdShelf",
        version: env!("CARGO_PKG_VERSION"),
        core_version: CORE_VERSION,
        spec_version: SPEC_VERSION,
        platform: Platform::current(),
        is_elevated: is_process_elevated(),
    }
}

#[tauri::command]
pub fn consume_launch_restore_intent_cmd(state: State<'_, AppState>) -> Option<LaunchRestoreIntent> {
    state
        .launch_restore_intent
        .lock()
        .ok()
        .and_then(|mut guard| guard.take())
}

#[tauri::command]
pub fn relaunch_as_admin_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    restore_source: Option<String>,
    restore_dest: Option<String>,
) -> Result<(), String> {
    if state.has_active_jobs() {
        return Err(
            "Cannot restart as Administrator while an archive or restore job is running.".to_owned(),
        );
    }

    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW};

        let exe = std::env::current_exe()
            .map_err(|e| format!("Could not determine ColdShelf executable path: {e}"))?;
        let params = build_relaunch_parameters(restore_source.as_deref(), restore_dest.as_deref())?;

        let verb_w: Vec<u16> = OsStr::new("runas")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let exe_w: Vec<u16> = exe
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let params_w: Vec<u16> = OsStr::new(&params)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOASYNC;
        info.lpVerb = verb_w.as_ptr();
        info.lpFile = exe_w.as_ptr();
        info.lpParameters = if params.is_empty() {
            std::ptr::null()
        } else {
            params_w.as_ptr()
        };
        info.nShow = 1;

        let ok = unsafe { ShellExecuteExW(&mut info) };
        if ok == 0 {
            let os_err = std::io::Error::last_os_error();
            if os_err.raw_os_error() == Some(1223) {
                return Err("UAC elevation was cancelled by the user.".to_owned());
            }
            return Err(format!("Could not relaunch ColdShelf as Administrator: {os_err}"));
        }

        append_log(
            "INFO",
            "elevation",
            "Relaunching ColdShelf with UAC elevation; exiting current instance.",
        );
        crate::sleep_inhibitor::release_all_for_exit();
        state.quitting.store(true, Ordering::SeqCst);
        app.exit(0);
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, restore_source, restore_dest);
        Err("Administrator relaunch is only supported on Windows.".to_owned())
    }
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    state
        .settings
        .lock()
        .map(|s| s.clone())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    state.persist_frontend_settings(settings)
}

#[tauri::command]
pub fn cancel_job(state: State<'_, AppState>, job_id: String) -> Result<(), String> {
    let mut found = false;
    if let Ok(map) = state.cancel_tokens.lock() {
        if let Some(flag) = map.get(&job_id) {
            flag.store(true, Ordering::SeqCst);
            found = true;
        }
    }
    append_log(
        "WARN",
        "cancel_job",
        &format!("Cancel requested job_id={job_id} token_found={found}"),
    );
    restore::clear_swap_waiter(&job_id);
    Ok(())
}

#[tauri::command]
pub async fn cancel_active_jobs_and_quit(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let cancelled_ids = state.cancel_all_active_jobs();
    for job_id in &cancelled_ids {
        restore::clear_swap_waiter(job_id);
    }
    append_log(
        "WARN",
        "quit_guard",
        &format!(
            "User confirmed quit with active jobs; signalling cancel to {} job(s): {:?}",
            cancelled_ids.len(),
            cancelled_ids
        ),
    );

    if !cancelled_ids.is_empty() {
        let app_wait = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let deadline = Instant::now() + Duration::from_millis(1500);
            while Instant::now() < deadline {
                if !app_wait.state::<AppState>().has_active_jobs() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        })
        .await;
    }

    crate::sleep_inhibitor::release_all_for_exit();
    state.quitting.store(true, Ordering::SeqCst);
    app.exit(0);
    Ok(())
}
