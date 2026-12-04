use crate::diagnostics::append_log;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicUsize, Ordering};

static ACTIVE_INHIBITORS: AtomicUsize = AtomicUsize::new(0);

/// Returns the number of currently active `SleepInhibitor` guards across worker threads.
pub fn active_count() -> usize {
    ACTIVE_INHIBITORS.load(Ordering::SeqCst)
}

#[cfg(target_os = "windows")]
mod platform {
    use super::append_log;
    use std::cell::Cell;
    use windows_sys::Win32::System::Power::{
        SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
    };

    thread_local! {
        static THREAD_INHIBIT_DEPTH: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) struct Inner;

    pub(super) fn acquire(reason: &'static str) -> Inner {
        THREAD_INHIBIT_DEPTH.with(|depth| {
            let prev = depth.get();
            depth.set(prev.saturating_add(1));
            if prev == 0 {
                let prev_state =
                    unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
                if prev_state == 0 {
                    append_log(
                        "WARN",
                        "sleep_inhibitor",
                        &format!("SetThreadExecutionState failed when acquiring for '{reason}'"),
                    );
                }
            }
        });
        Inner
    }

    pub(super) fn release(_inner: &mut Inner) {
        THREAD_INHIBIT_DEPTH.with(|depth| {
            let cur = depth.get();
            let next = cur.saturating_sub(1);
            depth.set(next);
            if cur > 0 && next == 0 {
                let _ = unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
            }
        });
    }

    pub(super) fn release_all_for_exit() {}
}

#[cfg(target_os = "linux")]
mod platform {
    use std::collections::HashMap;
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{LazyLock, Mutex};

    static NEXT_GUARD_ID: AtomicU64 = AtomicU64::new(1);
    static LINUX_CHILDREN: LazyLock<Mutex<HashMap<u64, Child>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));

    pub(super) struct Inner {
        id: u64,
    }

    pub(super) fn acquire(_reason: &'static str) -> Inner {
        let id = NEXT_GUARD_ID.fetch_add(1, Ordering::Relaxed);
        if let Ok(child) = Command::new("systemd-inhibit")
            .args([
                "--what=idle:sleep",
                "--who=ColdShelf",
                "--why=ColdShelf archive/restore in progress",
                "--mode=block",
                "sleep",
                "infinity",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Ok(mut map) = LINUX_CHILDREN.lock() {
                map.insert(id, child);
            }
        }
        Inner { id }
    }

    pub(super) fn release(inner: &mut Inner) {
        let child = LINUX_CHILDREN
            .lock()
            .ok()
            .and_then(|mut map| map.remove(&inner.id));
        if let Some(mut child) = child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub(super) fn release_all_for_exit() {
        let children: Vec<Child> = LINUX_CHILDREN
            .lock()
            .ok()
            .map(|mut map| map.drain().map(|(_, child)| child).collect())
            .unwrap_or_default();
        for mut child in children {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod platform {
    pub(super) struct Inner;

    pub(super) fn acquire(_reason: &'static str) -> Inner {
        Inner
    }

    pub(super) fn release(_inner: &mut Inner) {}

    pub(super) fn release_all_for_exit() {}
}

/// Cross-platform RAII wake-lock guard that prevents system sleep while long-running
/// archive, restore, sync-back, or parity-repair work is active and restores normal
/// power management automatically on `Drop` (including errors and panics).
///
/// Intentionally `!Send` so thread-scoped execution states (e.g. Windows
/// `SetThreadExecutionState`) are always acquired and released on the same thread.
pub struct SleepInhibitor {
    reason: &'static str,
    inner: platform::Inner,
    _not_send: PhantomData<*const ()>,
}

impl SleepInhibitor {
    /// Acquires a sleep-inhibition guard for the given job `reason`.
    pub fn acquire(reason: &'static str) -> Self {
        let count = ACTIVE_INHIBITORS.fetch_add(1, Ordering::SeqCst) + 1;
        let inner = platform::acquire(reason);
        append_log(
            "INFO",
            "sleep_inhibitor",
            &format!("Acquired wake lock reason='{reason}' active_count={count}"),
        );
        Self {
            reason,
            inner,
            _not_send: PhantomData,
        }
    }
}

impl Drop for SleepInhibitor {
    fn drop(&mut self) {
        platform::release(&mut self.inner);
        let prev = ACTIVE_INHIBITORS.fetch_sub(1, Ordering::SeqCst);
        let remaining = prev.saturating_sub(1);
        append_log(
            "INFO",
            "sleep_inhibitor",
            &format!(
                "Released wake lock reason='{}' active_count={remaining}",
                self.reason
            ),
        );
    }
}

/// Releases any external sleep-inhibition subprocesses before forced application exit.
pub fn release_all_for_exit() {
    platform::release_all_for_exit();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn nested_acquire_and_drop_restores_zero_active_count() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(active_count(), 0);
        {
            let _outer = SleepInhibitor::acquire("test_outer");
            assert_eq!(active_count(), 1);
            {
                let _inner = SleepInhibitor::acquire("test_inner");
                assert_eq!(active_count(), 2);
            }
            assert_eq!(active_count(), 1);
        }
        assert_eq!(active_count(), 0);
    }

    #[test]
    fn panic_unwind_automatically_releases_guard() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(active_count(), 0);
        let res = std::panic::catch_unwind(|| {
            let _guard = SleepInhibitor::acquire("test_panic");
            assert_eq!(active_count(), 1);
            panic!("simulated worker panic");
        });
        assert!(res.is_err());
        assert_eq!(active_count(), 0);
    }

    #[test]
    fn concurrent_worker_threads_release_all_guards_on_join() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(active_count(), 0);
        let handles: Vec<_> = (0..4)
            .map(|_| {
                std::thread::spawn(|| {
                    let _g = SleepInhibitor::acquire("test_thread");
                    std::thread::sleep(std::time::Duration::from_millis(15));
                    assert!(active_count() >= 1);
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(active_count(), 0);
    }
}
