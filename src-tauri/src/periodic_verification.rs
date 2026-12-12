use crate::state::{AppSettings, AppState, PeriodicVerificationPolicy};
use chrono::{DateTime, Utc};
use coldshelf_core::restore::source::discover_sibling_volumes;
use coldshelf_core::{
    inspect_volume, scan_shelf_health, verify_archive, ColdShelfCatalog, ShelfArchiveRecord,
    ShelfHealthStatus, SiblingOnlyVolumeProvider,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

const STATE_FILE: &str = "periodic-verification-state.json";
const LOCK_FILE: &str = "periodic-verification.lock";
const EVENT_STATUS: &str = "coldshelf://periodic-verification-status";
const POLL_INTERVAL_SECS: u64 = 15 * 60;
const STARTUP_DELAY_SECS: u64 = 60;
const MAX_STATE_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ArchivePeriodicOutcome {
    Healthy,
    VerifiedNoParity,
    DamagedRepairable,
    DamagedUnrepairable,
    VerificationFailed,
    MissingVolumes,
    UnavailableMedia,
    IdentityChanged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PeriodicVerificationEntry {
    pub archive_id: String,
    pub title: String,
    pub archive_path: String,
    pub media_label: String,
    pub outcome: ArchivePeriodicOutcome,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub checked_at: i64,
    pub last_verified_at: Option<String>,
    pub missing_volumes: Vec<u32>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PeriodicVerificationStatus {
    pub enabled: bool,
    pub running: bool,
    pub interval_days: u32,
    pub max_archives_per_run: u32,
    pub include_parity_scan: bool,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub last_run_at: Option<i64>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub last_attempt_at: Option<i64>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub next_due_at: Option<i64>,
    pub deferred_reason: Option<String>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub checked_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub healthy_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub verified_no_parity_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub unavailable_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub missing_volumes_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub repairable_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub unrepairable_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub failed_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub deferred_count: usize,
    pub entries: Vec<PeriodicVerificationEntry>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct PersistedPeriodicState {
    last_run_at: Option<i64>,
    last_attempt_at: Option<i64>,
    deferred_reason: Option<String>,
    checked_count: usize,
    deferred_count: usize,
    entries: Vec<PeriodicVerificationEntry>,
    last_error: Option<String>,
}

fn read_persisted_state(base: &Path) -> Result<PersistedPeriodicState, String> {
    match fs::read(base.join(STATE_FILE)) {
        Ok(bytes) => {
            if bytes.len() > MAX_STATE_BYTES {
                return Err("Periodic verification state file is too large".to_owned());
            }
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(PersistedPeriodicState::default()),
        Err(err) => Err(err.to_string()),
    }
}

fn write_persisted_state(base: &Path, state: &PersistedPeriodicState) -> Result<(), String> {
    fs::create_dir_all(base).map_err(|e| e.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(base).map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut temp, state).map_err(|e| e.to_string())?;
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    temp.persist(base.join(STATE_FILE))
        .map_err(|e| e.error.to_string())?;
    Ok(())
}

fn build_status(
    policy: &PeriodicVerificationPolicy,
    persisted: PersistedPeriodicState,
    running: bool,
    live_error: Option<String>,
) -> PeriodicVerificationStatus {
    let mut healthy_count = 0usize;
    let mut verified_no_parity_count = 0usize;
    let mut unavailable_count = 0usize;
    let mut missing_volumes_count = 0usize;
    let mut repairable_count = 0usize;
    let mut unrepairable_count = 0usize;
    let mut failed_count = 0usize;

    for entry in &persisted.entries {
        match entry.outcome {
            ArchivePeriodicOutcome::Healthy => healthy_count += 1,
            ArchivePeriodicOutcome::VerifiedNoParity => verified_no_parity_count += 1,
            ArchivePeriodicOutcome::UnavailableMedia => unavailable_count += 1,
            ArchivePeriodicOutcome::MissingVolumes => missing_volumes_count += 1,
            ArchivePeriodicOutcome::DamagedRepairable => repairable_count += 1,
            ArchivePeriodicOutcome::DamagedUnrepairable => unrepairable_count += 1,
            ArchivePeriodicOutcome::VerificationFailed | ArchivePeriodicOutcome::IdentityChanged => {
                failed_count += 1
            }
        }
    }

    let next_due_at = if policy.enabled {
        let interval_secs = i64::from(policy.interval_days).saturating_mul(86_400);
        persisted
            .last_run_at
            .map(|ts| ts.saturating_add(interval_secs))
    } else {
        None
    };

    PeriodicVerificationStatus {
        enabled: policy.enabled,
        running,
        interval_days: policy.interval_days,
        max_archives_per_run: policy.max_archives_per_run,
        include_parity_scan: policy.include_parity_scan,
        last_run_at: persisted.last_run_at,
        last_attempt_at: persisted.last_attempt_at,
        next_due_at,
        deferred_reason: persisted.deferred_reason,
        checked_count: persisted.checked_count,
        healthy_count,
        verified_no_parity_count,
        unavailable_count,
        missing_volumes_count,
        repairable_count,
        unrepairable_count,
        failed_count,
        deferred_count: persisted.deferred_count,
        entries: persisted.entries,
        error: live_error.or(persisted.last_error),
    }
}

fn is_due(persisted: &PersistedPeriodicState, policy: &PeriodicVerificationPolicy, now: DateTime<Utc>) -> Result<bool, String> {
    let Some(last) = persisted.last_run_at else {
        return Ok(true);
    };
    let elapsed = now.timestamp() - last;
    if elapsed < 0 {
        return Err("System clock is earlier than the last periodic verification run".to_owned());
    }
    let interval_secs = i64::from(policy.interval_days).saturating_mul(86_400);
    Ok(elapsed >= interval_secs)
}

fn is_archive_accessible(path: &Path) -> bool {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("iso"))
    {
        path.is_file()
    } else {
        path.join("coldshelf.toml").is_file()
    }
}

fn is_iso_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("iso"))
}

fn classify_parity_outcome(path: &Path, verify_error: Option<&str>) -> (ArchivePeriodicOutcome, Option<String>) {
    match scan_shelf_health(path) {
        Ok(report) => match report.status {
            ShelfHealthStatus::Healthy => {
                if let Some(err) = verify_error {
                    (
                        ArchivePeriodicOutcome::VerificationFailed,
                        Some(format!("{err} (parity scan reported healthy: {})", report.message)),
                    )
                } else {
                    (ArchivePeriodicOutcome::Healthy, None)
                }
            }
            ShelfHealthStatus::DamagedRepairable => (
                ArchivePeriodicOutcome::DamagedRepairable,
                Some(match verify_error {
                    Some(err) => format!("{err} — {}", report.message),
                    None => report.message,
                }),
            ),
            ShelfHealthStatus::DamagedUnrepairable => (
                ArchivePeriodicOutcome::DamagedUnrepairable,
                Some(match verify_error {
                    Some(err) => format!("{err} — {}", report.message),
                    None => report.message,
                }),
            ),
            ShelfHealthStatus::NoParityData => match verify_error {
                Some(err) => (ArchivePeriodicOutcome::VerificationFailed, Some(err.to_owned())),
                None => (ArchivePeriodicOutcome::VerifiedNoParity, None),
            },
        },
        Err(scan_err) => match verify_error {
            Some(err) => (
                ArchivePeriodicOutcome::VerificationFailed,
                Some(format!("{err} (parity scan failed: {scan_err})")),
            ),
            None => (
                ArchivePeriodicOutcome::VerifiedNoParity,
                Some(format!("Payload verified; parity scan failed: {scan_err}")),
            ),
        },
    }
}

fn evaluate_accessible_archive(
    catalog: &ColdShelfCatalog,
    archive: &ShelfArchiveRecord,
    previous_verified_at: Option<String>,
    policy: &PeriodicVerificationPolicy,
    now: DateTime<Utc>,
    cancel: &AtomicBool,
    verified_this_run: &mut usize,
) -> Option<PeriodicVerificationEntry> {
    let path = PathBuf::from(&archive.archive_path);
    let checked_at = now.timestamp();

    if !is_archive_accessible(&path) {
        return Some(PeriodicVerificationEntry {
            archive_id: archive.archive_id.clone(),
            title: archive.title.clone(),
            archive_path: archive.archive_path.clone(),
            media_label: archive.media_label.clone(),
            outcome: ArchivePeriodicOutcome::UnavailableMedia,
            checked_at,
            last_verified_at: previous_verified_at,
            missing_volumes: Vec::new(),
            detail: None,
        });
    }

    let manifest = match inspect_volume(&path) {
        Ok(manifest) => manifest,
        Err(err) => {
            return Some(PeriodicVerificationEntry {
                archive_id: archive.archive_id.clone(),
                title: archive.title.clone(),
                archive_path: archive.archive_path.clone(),
                media_label: archive.media_label.clone(),
                outcome: ArchivePeriodicOutcome::IdentityChanged,
                checked_at,
                last_verified_at: previous_verified_at,
                missing_volumes: Vec::new(),
                detail: Some(err.to_string()),
            });
        }
    };

    if manifest.archive_id != archive.archive_id {
        return Some(PeriodicVerificationEntry {
            archive_id: archive.archive_id.clone(),
            title: archive.title.clone(),
            archive_path: archive.archive_path.clone(),
            media_label: archive.media_label.clone(),
            outcome: ArchivePeriodicOutcome::IdentityChanged,
            checked_at,
            last_verified_at: previous_verified_at,
            missing_volumes: Vec::new(),
            detail: Some(format!(
                "Expected archive identity {}, found {}",
                archive.archive_id, manifest.archive_id
            )),
        });
    }

    if manifest.volume.total > 1 || archive.volume_count > 1 {
        match discover_sibling_volumes(&path) {
            Ok(report) if !report.not_discovered.is_empty() => {
                let detail = report.issues.first().map(|issue| issue.message.clone());
                return Some(PeriodicVerificationEntry {
                    archive_id: archive.archive_id.clone(),
                    title: archive.title.clone(),
                    archive_path: archive.archive_path.clone(),
                    media_label: archive.media_label.clone(),
                    outcome: ArchivePeriodicOutcome::MissingVolumes,
                    checked_at,
                    last_verified_at: previous_verified_at,
                    missing_volumes: report.not_discovered,
                    detail,
                });
            }
            Err(err) => {
                return Some(PeriodicVerificationEntry {
                    archive_id: archive.archive_id.clone(),
                    title: archive.title.clone(),
                    archive_path: archive.archive_path.clone(),
                    media_label: archive.media_label.clone(),
                    outcome: ArchivePeriodicOutcome::IdentityChanged,
                    checked_at,
                    last_verified_at: previous_verified_at,
                    missing_volumes: Vec::new(),
                    detail: Some(err.to_string()),
                });
            }
            Ok(_) => {}
        }
    }

    if *verified_this_run >= policy.max_archives_per_run as usize {
        return None;
    }

    *verified_this_run += 1;

    let canonical_before = match fs::canonicalize(&path) {
        Ok(canonical) => canonical,
        Err(err) => {
            return Some(PeriodicVerificationEntry {
                archive_id: archive.archive_id.clone(),
                title: archive.title.clone(),
                archive_path: archive.archive_path.clone(),
                media_label: archive.media_label.clone(),
                outcome: ArchivePeriodicOutcome::UnavailableMedia,
                checked_at,
                last_verified_at: previous_verified_at,
                missing_volumes: Vec::new(),
                detail: Some(err.to_string()),
            });
        }
    };

    match verify_archive(&path, &SiblingOnlyVolumeProvider, None, Some(cancel)) {
        Ok(report) => {
            let canonical_after = fs::canonicalize(&path).ok();
            let valid_location = canonical_after.as_ref() == Some(&canonical_before);
            let mut updated_verified_at = previous_verified_at;
            if valid_location {
                if let Some(key) = canonical_before.to_str() {
                    if catalog
                        .record_archive_verification(key, &report.archive_id, now)
                        .is_ok()
                    {
                        updated_verified_at = Some(now.to_rfc3339());
                    }
                }
            }

            let (outcome, detail) = if !valid_location {
                (
                    ArchivePeriodicOutcome::IdentityChanged,
                    Some("Archive location changed during periodic verification".to_owned()),
                )
            } else if policy.include_parity_scan && !is_iso_path(&path) {
                classify_parity_outcome(&path, None)
            } else {
                (ArchivePeriodicOutcome::VerifiedNoParity, None)
            };

            Some(PeriodicVerificationEntry {
                archive_id: archive.archive_id.clone(),
                title: archive.title.clone(),
                archive_path: archive.archive_path.clone(),
                media_label: archive.media_label.clone(),
                outcome,
                checked_at,
                last_verified_at: updated_verified_at,
                missing_volumes: Vec::new(),
                detail,
            })
        }
        Err(err) => {
            let err_str = err.to_string();
            let (outcome, detail) = if policy.include_parity_scan && !is_iso_path(&path) {
                classify_parity_outcome(&path, Some(&err_str))
            } else {
                (ArchivePeriodicOutcome::VerificationFailed, Some(err_str))
            };
            Some(PeriodicVerificationEntry {
                archive_id: archive.archive_id.clone(),
                title: archive.title.clone(),
                archive_path: archive.archive_path.clone(),
                media_label: archive.media_label.clone(),
                outcome,
                checked_at,
                last_verified_at: previous_verified_at,
                missing_volumes: Vec::new(),
                detail,
            })
        }
    }
}

pub fn run_periodic_verification_pass(
    base: &Path,
    catalog_path: &Path,
    policy: &PeriodicVerificationPolicy,
    now: DateTime<Utc>,
    cancel: &AtomicBool,
    skip_if_active_jobs: bool,
    force_run: bool,
) -> Result<PeriodicVerificationStatus, String> {
    policy.validate()?;
    fs::create_dir_all(base).map_err(|e| e.to_string())?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(base.join(LOCK_FILE))
        .map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;

    let mut persisted = read_persisted_state(base)?;

    if !force_run && !policy.enabled {
        return Ok(build_status(policy, persisted, false, None));
    }

    if !force_run && !is_due(&persisted, policy, now)? {
        return Ok(build_status(policy, persisted, false, None));
    }

    if skip_if_active_jobs {
        persisted.last_attempt_at = Some(now.timestamp());
        persisted.deferred_reason = Some("active_jobs".to_owned());
        write_persisted_state(base, &persisted)?;
        return Ok(build_status(policy, persisted, false, None));
    }

    persisted.last_attempt_at = Some(now.timestamp());
    persisted.deferred_reason = None;
    persisted.last_error = None;

    let catalog = ColdShelfCatalog::open(catalog_path).map_err(|e| e.to_string())?;
    let archives = catalog.list_shelf_archives().map_err(|e| e.to_string())?;

    let prior_map: HashMap<(String, String), PeriodicVerificationEntry> = persisted
        .entries
        .into_iter()
        .map(|entry| ((entry.archive_id.clone(), entry.archive_path.clone()), entry))
        .collect();

    let mut candidates: Vec<(ShelfArchiveRecord, Option<String>)> = Vec::with_capacity(archives.len());
    for archive in archives {
        let last_verified_at = catalog
            .last_archive_verification_fallback(&archive.archive_path, &archive.archive_id)
            .map_err(|e| e.to_string())?;
        candidates.push((archive, last_verified_at));
    }

    // Never-verified archives first (None < Some(_)), then oldest verification, then oldest archive.
    candidates.sort_by(|(a, a_ts), (b, b_ts)| {
        a_ts.cmp(b_ts)
            .then_with(|| a.archived_at.cmp(&b.archived_at))
            .then_with(|| a.archive_id.cmp(&b.archive_id))
    });

    let mut verified_this_run = 0usize;
    let mut checked_count = 0usize;
    let mut deferred_count = 0usize;
    let mut next_entries = Vec::with_capacity(candidates.len());

    for (archive, prev_verified_at) in candidates {
        if cancel.load(Ordering::Relaxed) {
            deferred_count += 1;
            if let Some(prev_entry) =
                prior_map.get(&(archive.archive_id.clone(), archive.archive_path.clone()))
            {
                next_entries.push(prev_entry.clone());
            }
            continue;
        }

        match evaluate_accessible_archive(
            &catalog,
            &archive,
            prev_verified_at,
            policy,
            now,
            cancel,
            &mut verified_this_run,
        ) {
            Some(entry) => {
                checked_count += 1;
                next_entries.push(entry);
            }
            None => {
                deferred_count += 1;
                if let Some(prev_entry) =
                    prior_map.get(&(archive.archive_id.clone(), archive.archive_path.clone()))
                {
                    next_entries.push(prev_entry.clone());
                }
            }
        }
    }

    persisted.last_run_at = Some(now.timestamp());
    persisted.checked_count = checked_count;
    persisted.deferred_count = deferred_count;
    persisted.entries = next_entries;
    write_persisted_state(base, &persisted)?;

    Ok(build_status(policy, persisted, false, None))
}

fn read_settings_snapshot(state: &AppState) -> AppSettings {
    state
        .settings
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default()
}

pub fn spawn(app: AppHandle) {
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(STARTUP_DELAY_SECS));
        loop {
            let state = app.state::<AppState>();
            if state.quitting.load(Ordering::SeqCst) {
                break;
            }
            let settings = read_settings_snapshot(&state);
            let policy = settings.periodic_verification;
            if policy.enabled
                && state
                    .periodic_verification_running
                    .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            {
                let base = state.base_dir();
                let catalog_path = state.catalog_path.clone();
                let cancel = std::sync::Arc::clone(&state.quitting);
                let has_active_jobs = state.has_active_jobs();
                let res = run_periodic_verification_pass(
                    &base,
                    &catalog_path,
                    &policy,
                    Utc::now(),
                    cancel.as_ref(),
                    has_active_jobs,
                    false,
                );
                state
                    .periodic_verification_running
                    .store(false, Ordering::SeqCst);

                match res {
                    Ok(status) => {
                        if let Ok(mut err) = state.periodic_verification_error.lock() {
                            *err = None;
                        }
                        let _ = app.emit(EVENT_STATUS, status);
                    }
                    Err(message) => {
                        crate::diagnostics::append_log("ERROR", "periodic_verification", &message);
                        if let Ok(mut err) = state.periodic_verification_error.lock() {
                            *err = Some(message);
                        }
                        if let Ok(status) = build_status_from_state(&state) {
                            let _ = app.emit(EVENT_STATUS, status);
                        }
                    }
                }
            }

            // Sleep in short slices so quitting exits promptly.
            let mut slept = 0u64;
            while slept < POLL_INTERVAL_SECS {
                if state.quitting.load(Ordering::SeqCst) {
                    return;
                }
                thread::sleep(Duration::from_secs(10));
                slept += 10;
            }
        }
    });
}

fn build_status_from_state(state: &AppState) -> Result<PeriodicVerificationStatus, String> {
    let settings = read_settings_snapshot(state);
    let persisted = read_persisted_state(&state.base_dir())?;
    let running = state.periodic_verification_running.load(Ordering::SeqCst);
    let live_error = state
        .periodic_verification_error
        .lock()
        .map_err(|e| e.to_string())?
        .clone();
    Ok(build_status(
        &settings.periodic_verification,
        persisted,
        running,
        live_error,
    ))
}

#[tauri::command]
pub fn get_periodic_verification_status_cmd(
    state: State<'_, AppState>,
) -> Result<PeriodicVerificationStatus, String> {
    build_status_from_state(&state)
}

#[tauri::command]
pub async fn run_periodic_verification_now_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PeriodicVerificationStatus, String> {
    if state.has_active_jobs() {
        return Err(
            "Periodic verification deferred because archive or restore jobs are currently running."
                .to_owned(),
        );
    }
    if state
        .periodic_verification_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("A periodic verification batch is already running.".to_owned());
    }

    let settings = read_settings_snapshot(&state);
    let policy = settings.periodic_verification;
    let base = state.base_dir();
    let catalog_path = state.catalog_path.clone();
    let cancel = std::sync::Arc::clone(&state.quitting);
    let running_flag = std::sync::Arc::clone(&state.periodic_verification_running);
    let error_slot = std::sync::Arc::clone(&state.periodic_verification_error);

    let result = tauri::async_runtime::spawn_blocking(move || {
        run_periodic_verification_pass(
            &base,
            &catalog_path,
            &policy,
            Utc::now(),
            cancel.as_ref(),
            false,
            true,
        )
    })
    .await
    .map_err(|e| {
        running_flag.store(false, Ordering::SeqCst);
        e.to_string()
    })?;

    running_flag.store(false, Ordering::SeqCst);

    match result {
        Ok(status) => {
            if let Ok(mut err) = error_slot.lock() {
                *err = None;
            }
            let _ = app.emit(EVENT_STATUS, &status);
            Ok(status)
        }
        Err(message) => {
            if let Ok(mut err) = error_slot.lock() {
                *err = Some(message.clone());
            }
            Err(message)
        }
    }
}

#[cfg(test)]
#[path = "periodic_verification_tests.rs"]
mod tests;
