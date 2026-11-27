//! Tauri v2 isolated WebView authentication broker.

mod oauth_stores;
mod steam;
mod window;

pub use window::{auth_session_dir, auth_window_label, wipe_auth_session_dir};

use coldshelf_core::{AccountSyncProgress, LinkedAccountInfo, StoreKind};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter};

pub(crate) const AUTH_CALLBACK_HOST: &str = "coldshelf.internal";
pub(crate) const MODERN_DESKTOP_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AccountAuthEventPayload {
    pub store: StoreKind,
    pub status: String,
    pub account: Option<LinkedAccountInfo>,
    pub message: Option<String>,
}

pub(crate) fn emit_auth_result(app: &AppHandle, payload: AccountAuthEventPayload) {
    let _ = app.emit("coldshelf://account-auth-result", payload);
}

pub(crate) fn emit_sync_progress(app: &AppHandle, payload: AccountSyncProgress) {
    let _ = app.emit("coldshelf://account-sync-progress", payload);
}

/// Opens an isolated secondary Tauri WebviewWindow for official first-party store sign-in.
/// Must be called from an async command and never holds a `Mutex` guard across window creation.
pub async fn open_store_login_webview(
    app: AppHandle,
    base_dir: PathBuf,
    store: StoreKind,
    language: &str,
) -> Result<(), String> {
    window::open_store_login_webview(app, base_dir, store, language).await
}
