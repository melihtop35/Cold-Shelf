//! Classification of store-activity failures and a small on-disk cache of the last successful result.
//!
//! Achievements and playtime are fetched live with credentials that can expire independently of the
//! cached library. This module turns raw errors into a user-actionable [`ActivityErrorKind`] and keeps
//! the last good result so the UI can keep showing it (flagged as stale) when a live fetch fails.

use super::{classify_account_error, AccountSyncStatus, ActivityErrorKind, StoreGameActivity};
use crate::model::StoreKind;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const CACHE_SUBDIR: &str = "store_activity";

#[derive(Serialize, Deserialize)]
struct CachedActivity {
    cached_at: u64,
    activity: StoreGameActivity,
}

/// Maps a raw activity error message to a coarse, user-actionable kind.
pub fn classify_activity_error(raw: &str) -> ActivityErrorKind {
    if classify_account_error(raw) == AccountSyncStatus::Expired {
        return ActivityErrorKind::SessionExpired;
    }
    let lower = raw.to_ascii_lowercase();
    const NETWORK: [&str; 10] = [
        "timed out", "timeout", "error sending request", "connection", "dns", "http 5", "http 429",
        "too many requests", "temporarily", "unreachable",
    ];
    if NETWORK.iter().any(|m| lower.contains(m)) {
        return ActivityErrorKind::Network;
    }
    const UNREADABLE: [&str; 6] = [
        "unavailable or incomplete", "incomplete", "invalid", "unexpected", "could not parse", "malformed",
    ];
    if UNREADABLE.iter().any(|m| lower.contains(m)) {
        return ActivityErrorKind::DataUnreadable;
    }
    ActivityErrorKind::Unknown
}

fn field_errors(activity: &StoreGameActivity) -> impl Iterator<Item = &str> {
    [&activity.achievements_error, &activity.playtime_error, &activity.last_played_error]
        .into_iter()
        .filter_map(|e| e.as_deref())
}

/// Returns the first error message in `activity` that indicates an expired/missing session.
pub fn expired_session_message(activity: &StoreGameActivity) -> Option<String> {
    field_errors(activity)
        .find(|e| classify_activity_error(e) == ActivityErrorKind::SessionExpired)
        .map(str::to_owned)
}

/// Sets `error_kind`, preferring an expired session over other causes.
pub fn annotate(activity: &mut StoreGameActivity) {
    let kinds: Vec<ActivityErrorKind> = field_errors(activity).map(classify_activity_error).collect();
    activity.error_kind = [
        ActivityErrorKind::SessionExpired,
        ActivityErrorKind::Network,
        ActivityErrorKind::DataUnreadable,
        ActivityErrorKind::Unknown,
    ]
    .into_iter()
    .find(|k| kinds.contains(k));
}

fn cache_path(cache_dir: &Path, store: StoreKind, app_id: &str) -> PathBuf {
    let mut id = String::with_capacity(app_id.len());
    for b in app_id.bytes().take(120) {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' {
            id.push(b as char);
        } else {
            id.push_str(&format!("%{b:02x}"));
        }
    }
    cache_dir.join(CACHE_SUBDIR).join(format!("{}_{id}.json", store.as_str()))
}

fn load(cache_dir: &Path, store: StoreKind, app_id: &str) -> Option<CachedActivity> {
    let raw = std::fs::read_to_string(cache_path(cache_dir, store, app_id)).ok()?;
    serde_json::from_str(&raw).ok()
}

fn save(cache_dir: &Path, store: StoreKind, app_id: &str, activity: &StoreGameActivity, now: u64) {
    let path = cache_path(cache_dir, store, app_id);
    let mut stored = activity.clone();
    stored.error_kind = None;
    stored.stale_since = None;
    let Ok(json) = serde_json::to_string(&CachedActivity { cached_at: now, activity: stored }) else {
        return;
    };
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, json).is_ok() && std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// Removes every cached activity entry of a store (used on sign-out).
pub fn clear_store(cache_dir: &Path, store: StoreKind) {
    let prefix = format!("{}_", store.as_str());
    let Ok(entries) = std::fs::read_dir(cache_dir.join(CACHE_SUBDIR)) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(&prefix) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Classifies errors, stores successful results, and falls back to the last good result when the live
/// fetch failed. A whole-request failure becomes an activity carrying the error so the UI can explain it.
pub fn resolve(
    cache_dir: &Path,
    store: StoreKind,
    app_id: &str,
    result: Result<StoreGameActivity, String>,
    now: u64,
) -> StoreGameActivity {
    let mut activity = match result {
        Ok(activity) => activity,
        Err(error) => StoreGameActivity {
            playtime_error: Some(error.clone()),
            achievements_error: Some(error),
            ..Default::default()
        },
    };
    annotate(&mut activity);
    let failed = activity.achievements_error.is_some() || activity.playtime_error.is_some();
    if !failed {
        if activity.achievements.is_some() {
            save(cache_dir, store, app_id, &activity, now);
        }
        return activity;
    }
    if let Some(cached) = load(cache_dir, store, app_id) {
        let mut used = false;
        if activity.achievements.is_none() && cached.activity.achievements.is_some() {
            activity.achievements = cached.activity.achievements;
            used = true;
        }
        if activity.playtime_minutes.is_none() && cached.activity.playtime_minutes.is_some() {
            activity.playtime_minutes = cached.activity.playtime_minutes;
            used = true;
        }
        if activity.last_played.is_none() && cached.activity.last_played.is_some() {
            activity.last_played = cached.activity.last_played;
            used = true;
        }
        if used {
            activity.stale_since = Some(cached.cached_at);
        }
    }
    activity
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::StoreAchievement;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("coldshelf-activity-cache-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn ok_activity() -> StoreGameActivity {
        StoreGameActivity {
            playtime_minutes: Some(120),
            achievements: Some(vec![StoreAchievement {
                id: "a".into(),
                name: Some("A".into()),
                description: None,
                unlocked: true,
                unlocked_at: Some(5),
            }]),
            ..Default::default()
        }
    }

    #[test]
    fn classifies_expired_network_unreadable_and_unknown() {
        use ActivityErrorKind::*;
        assert_eq!(classify_activity_error("GOG session expired; sign in again"), SessionExpired);
        assert_eq!(classify_activity_error("Steam Community returned HTTP 403"), SessionExpired);
        assert_eq!(classify_activity_error("Steam Community session unavailable; reconnect Steam"), SessionExpired);
        assert_eq!(classify_activity_error("operation timed out"), Network);
        assert_eq!(classify_activity_error("Steam Community returned HTTP 503"), Network);
        assert_eq!(classify_activity_error("Steam Community achievement data is unavailable or incomplete"), DataUnreadable);
        assert_eq!(classify_activity_error("something odd"), Unknown);
    }

    #[test]
    fn annotate_prefers_expired_session() {
        let mut a = StoreGameActivity {
            playtime_error: Some("operation timed out".into()),
            achievements_error: Some("HTTP 401".into()),
            ..Default::default()
        };
        annotate(&mut a);
        assert_eq!(a.error_kind, Some(ActivityErrorKind::SessionExpired));
        assert_eq!(expired_session_message(&a).as_deref(), Some("HTTP 401"));
    }

    #[test]
    fn success_is_cached_and_served_stale_after_expiry() {
        let d = dir("stale");
        let fresh = resolve(&d, StoreKind::Gog, "123/x", Ok(ok_activity()), 1000);
        assert_eq!(fresh.stale_since, None);
        assert_eq!(fresh.error_kind, None);

        let stale = resolve(&d, StoreKind::Gog, "123/x", Err("GOG session expired; sign in again".into()), 2000);
        assert_eq!(stale.error_kind, Some(ActivityErrorKind::SessionExpired));
        assert_eq!(stale.stale_since, Some(1000));
        assert_eq!(stale.achievements.as_ref().map(Vec::len), Some(1));
        assert_eq!(stale.playtime_minutes, Some(120));
        assert!(stale.achievements_error.is_some());

        clear_store(&d, StoreKind::Gog);
        let none = resolve(&d, StoreKind::Gog, "123/x", Err("GOG session expired".into()), 3000);
        assert_eq!(none.stale_since, None);
        assert!(none.achievements.is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
