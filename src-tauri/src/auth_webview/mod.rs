//! Tauri v2 isolated WebView authentication broker.

mod oauth_stores;
mod steam;
mod window;

pub use window::{auth_session_dir, auth_window_label, wipe_auth_session_dir};

use coldshelf_core::{AccountSyncProgress, LinkedAccountInfo, StoreKind};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::{AppHandle, Emitter};

pub(crate) const AUTH_CALLBACK_HOST: &str = "coldshelf.internal";

pub(crate) struct StoreOperations {
    lock: tokio::sync::Mutex<()>,
    generation: AtomicU64,
}

impl StoreOperations {
    const fn new() -> Self {
        Self {
            lock: tokio::sync::Mutex::const_new(()),
            generation: AtomicU64::new(0),
        }
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    pub(crate) fn invalidate(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    pub(crate) async fn lock(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.lock.lock().await
    }

    fn blocking_lock(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.lock.blocking_lock()
    }
}

static STEAM_OPERATIONS: StoreOperations = StoreOperations::new();
static GOG_OPERATIONS: StoreOperations = StoreOperations::new();
static EPIC_OPERATIONS: StoreOperations = StoreOperations::new();
static AMAZON_OPERATIONS: StoreOperations = StoreOperations::new();
static PLAYSTATION_OPERATIONS: StoreOperations = StoreOperations::new();
static XBOX_OPERATIONS: StoreOperations = StoreOperations::new();
static EA_OPERATIONS: StoreOperations = StoreOperations::new();
static UBISOFT_OPERATIONS: StoreOperations = StoreOperations::new();

pub(crate) fn store_operations(store: StoreKind) -> Option<&'static StoreOperations> {
    match store {
        StoreKind::Steam => Some(&STEAM_OPERATIONS),
        StoreKind::Gog => Some(&GOG_OPERATIONS),
        StoreKind::Epic => Some(&EPIC_OPERATIONS),
        StoreKind::Amazon => Some(&AMAZON_OPERATIONS),
        StoreKind::Playstation => Some(&PLAYSTATION_OPERATIONS),
        StoreKind::Xbox => Some(&XBOX_OPERATIONS),
        StoreKind::Ea => Some(&EA_OPERATIONS),
        StoreKind::Ubisoft => Some(&UBISOFT_OPERATIONS),
        StoreKind::Manual => None,
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::sync::{mpsc, Arc};
    use std::thread;

    #[test]
    fn sign_out_invalidates_queued_operation_and_waits_for_current_operation() {
        let operations = Arc::new(StoreOperations::new());
        let generation = operations.generation();
        let guard = operations.blocking_lock();
        let (started_tx, started_rx) = mpsc::channel();
        let (finished_tx, finished_rx) = mpsc::channel();
        let queued = Arc::clone(&operations);
        let thread = thread::spawn(move || {
            started_tx.send(()).unwrap();
            let _guard = queued.blocking_lock();
            finished_tx.send(queued.generation() == generation).unwrap();
        });
        started_rx.recv().unwrap();
        operations.invalidate();
        assert!(finished_rx.try_recv().is_err());
        drop(guard);
        assert!(!finished_rx.recv().unwrap());
        thread.join().unwrap();
    }

    #[test]
    fn sign_out_cleans_up_after_an_in_flight_write() {
        let operations = Arc::new(StoreOperations::new());
        let stored = Arc::new(AtomicBool::new(false));
        let (started_tx, started_rx) = mpsc::channel();
        let (continue_tx, continue_rx) = mpsc::channel();
        let running_ops = Arc::clone(&operations);
        let running_stored = Arc::clone(&stored);
        let worker = thread::spawn(move || {
            let _guard = running_ops.blocking_lock();
            started_tx.send(()).unwrap();
            continue_rx.recv().unwrap();
            running_stored.store(true, Ordering::SeqCst);
        });
        started_rx.recv().unwrap();
        operations.invalidate();
        let logout_ops = Arc::clone(&operations);
        let logout_stored = Arc::clone(&stored);
        let logout = thread::spawn(move || {
            let _guard = logout_ops.blocking_lock();
            logout_stored.store(false, Ordering::SeqCst);
        });
        continue_tx.send(()).unwrap();
        worker.join().unwrap();
        logout.join().unwrap();
        assert!(!stored.load(Ordering::SeqCst));
    }

    #[test]
    fn all_eight_stores_have_serialized_operations() {
        for store in [
            StoreKind::Steam,
            StoreKind::Gog,
            StoreKind::Epic,
            StoreKind::Amazon,
            StoreKind::Ea,
            StoreKind::Ubisoft,
            StoreKind::Xbox,
            StoreKind::Playstation,
        ] {
            assert!(
                store_operations(store).is_some(),
                "expected serialized StoreOperations for {:?}",
                store
            );
        }
        assert!(store_operations(StoreKind::Manual).is_none());
    }
}
