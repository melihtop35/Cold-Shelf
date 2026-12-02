//! Lightweight decoupled diagnostic log hook for `coldshelf-core`.
//!
//! Host applications (such as `coldshelf-app`) register a sink once at startup via
//! [`set_log_sink`] so core operations emit timestamped diagnostics without depending
//! on Tauri or any specific logging framework.

use std::sync::OnceLock;

/// Callback signature invoked for core diagnostic log events.
pub type LogSink = fn(level: &str, source: &str, message: &str);

static LOG_SINK: OnceLock<LogSink> = OnceLock::new();

/// Registers the global diagnostic log sink for `coldshelf-core`.
/// Subsequent calls are ignored if a sink is already installed.
pub fn set_log_sink(sink: LogSink) {
    let _ = LOG_SINK.set(sink);
}

#[inline]
pub(crate) fn log(level: &str, source: &str, message: impl AsRef<str>) {
    if let Some(sink) = LOG_SINK.get() {
        sink(level, source, message.as_ref());
    }
}

#[inline]
pub(crate) fn log_info(source: &str, message: impl AsRef<str>) {
    log("INFO", source, message);
}

#[inline]
pub(crate) fn log_warn(source: &str, message: impl AsRef<str>) {
    log("WARN", source, message);
}
