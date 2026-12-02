//! Crash diagnostics: Rust panic hook, rotating `<app_log_dir>/coldshelf.log`,
//! and frontend ErrorBoundary / unhandled rejection IPC logging.

use chrono::{Local, SecondsFormat};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::panic::PanicHookInfo;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

const MAX_LOG_BYTES: u64 = 10 * 1024 * 1024;

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
static LOG_MUTEX: OnceLock<Mutex<()>> = OnceLock::new();

fn default_log_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("coldshelf")
        .join("logs")
        .join("coldshelf.log")
}

fn log_path() -> PathBuf {
    LOG_PATH.get().cloned().unwrap_or_else(default_log_path)
}

/// Returns the resolved path of the rotating ColdShelf diagnostic log file.
pub fn current_log_path() -> PathBuf {
    log_path()
}

/// Appends a timestamped diagnostic entry to the rotating log file (never panics).
pub fn append_log(level: &str, source: &str, message: &str) {
    let lock = LOG_MUTEX.get_or_init(|| Mutex::new(()));
    let Ok(_guard) = lock.lock() else {
        return;
    };

    let path = log_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() >= MAX_LOG_BYTES {
            let rotated = path.with_extension("log.1");
            let _ = fs::remove_file(&rotated);
            let _ = fs::rename(&path, &rotated);
        }
    }

    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let ts = Local::now().to_rfc3339_opts(SecondsFormat::Millis, false);
        let _ = writeln!(file, "[{ts}] [{level}] [{source}] {message}");
    }
}

fn format_panic_message(info: &PanicHookInfo<'_>) -> String {
    let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = info.payload().downcast_ref::<String>() {
        s.clone()
    } else {
        "Non-string panic payload".to_owned()
    };
    let location = info
        .location()
        .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
        .unwrap_or_else(|| "unknown location".to_owned());
    let backtrace = std::backtrace::Backtrace::force_capture();
    format!("PANIC at {location}: {payload}\nBacktrace:\n{backtrace}")
}

/// Initializes the rotating crash log path and installs the global Rust panic hook.
pub fn init_diagnostics(app_log_dir: Option<PathBuf>) {
    let resolved = app_log_dir
        .map(|d| d.join("coldshelf.log"))
        .unwrap_or_else(default_log_path);
    let _ = LOG_PATH.set(resolved.clone());
    let _ = LOG_MUTEX.get_or_init(|| Mutex::new(()));
    coldshelf_core::set_log_sink(append_log);

    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = format_panic_message(info);
        append_log("FATAL", "rust_panic", &msg);
        prev(info);
    }));

    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(0);
    append_log(
        "INFO",
        "startup",
        &format!(
            "ColdShelf diagnostics initialized version={} profile={} os={} cpu_threads={} log_path={}",
            env!("CARGO_PKG_VERSION"),
            profile,
            std::env::consts::OS,
            cores,
            resolved.display()
        ),
    );
}

#[tauri::command]
pub fn get_log_file_path_cmd() -> String {
    current_log_path().to_string_lossy().into_owned()
}

#[tauri::command]
pub async fn log_frontend_error_cmd(
    source: String,
    message: String,
    stack: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let combined = match stack.filter(|s| !s.trim().is_empty()) {
            Some(st) => format!("{message}\nStack:\n{st}"),
            None => message,
        };
        append_log("ERROR", &source, &combined);
    })
    .await
    .map_err(|e| e.to_string())
}
