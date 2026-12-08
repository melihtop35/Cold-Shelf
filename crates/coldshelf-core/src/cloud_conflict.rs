use crate::model::StoreKind;
use crate::save_discovery::cloud_supported_for_game;
use crate::stores::discovery::normalize_path_key;
use crate::stores::vdf::{parse_vdf, VdfValue};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

const MAX_VDF_BYTES: u64 = 16 * 1024 * 1024;
const MAX_YAML_BYTES: u64 = 1024 * 1024;
const MAX_DIR_ENTRIES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CloudConflictSignalKind {
    SteamRemoteCache,
    SteamAutoCloud,
    SteamPendingSync,
    SteamCloudEnabled,
    UbisoftCloudSyncEnabled,
    UbisoftPendingSync,
    XboxWgsContainer,
    OneDriveFolder,
    CloudFilterAttribute,
    NextcloudFolder,
    DropboxFolder,
    LudusaviCloudKnown,
    SteamUserdataPathHint,
    StoreClientRunning,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CloudSignalEvidence {
    pub label: String,
    pub path: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CloudConflictSignal {
    pub kind: CloudConflictSignalKind,
    pub severity: String,
    pub store_or_provider: String,
    pub summary_key: String,
    pub evidence: Vec<CloudSignalEvidence>,
    pub affected_files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CloudConflictReport {
    pub risk_level: String,
    pub remote_server_checked: bool,
    pub cloud_client_running: Option<String>,
    pub signals: Vec<CloudConflictSignal>,
}

#[derive(Debug, Clone)]
pub struct CloudConflictContext {
    pub title: String,
    pub store: StoreKind,
    pub store_app_id: String,
    pub install_dir_name: String,
    pub original_install_dir: Option<PathBuf>,
    pub target: PathBuf,
    pub restore_files: Vec<String>,
    pub steam_cloud_path: bool,
    pub steam_roots: Vec<PathBuf>,
    pub ubisoft_roots: Vec<PathBuf>,
    pub onedrive_roots: Vec<PathBuf>,
    pub cache_dir: Option<PathBuf>,
    pub running_client: Option<String>,
    pub running_processes: Vec<String>,
    pub use_default_roots: bool,
}

impl Default for CloudConflictContext {
    fn default() -> Self {
        Self {
            title: String::new(),
            store: StoreKind::Manual,
            store_app_id: String::new(),
            install_dir_name: String::new(),
            original_install_dir: None,
            target: PathBuf::new(),
            restore_files: Vec::new(),
            steam_cloud_path: false,
            steam_roots: Vec::new(),
            ubisoft_roots: Vec::new(),
            onedrive_roots: Vec::new(),
            cache_dir: None,
            running_client: None,
            running_processes: Vec::new(),
            use_default_roots: true,
        }
    }
}

fn match_process_name(processes: &[String], candidates: &[&str]) -> bool {
    processes.iter().any(|proc_name| {
        let lower = proc_name.to_ascii_lowercase();
        let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
        candidates.contains(&stem)
    })
}

fn resolve_running_client(ctx: &CloudConflictContext, has_onedrive: bool) -> Option<String> {
    if let Some(explicit) = ctx.running_client.as_deref().filter(|s| !s.is_empty()) {
        return Some(explicit.to_owned());
    }
    if ctx.running_processes.is_empty() {
        return None;
    }
    let store_match = match ctx.store {
        StoreKind::Steam => match_process_name(&ctx.running_processes, &["steam"])
            .then_some("Steam Client"),
        StoreKind::Ubisoft => match_process_name(&ctx.running_processes, &["upc", "ubisoftconnect"])
            .then_some("Ubisoft Connect"),
        StoreKind::Epic => match_process_name(&ctx.running_processes, &["epicgameslauncher"])
            .then_some("Epic Games Launcher"),
        StoreKind::Ea => match_process_name(&ctx.running_processes, &["eadesktop", "origin"])
            .then_some("EA app"),
        StoreKind::Gog => match_process_name(&ctx.running_processes, &["galaxyclient"])
            .then_some("GOG Galaxy"),
        StoreKind::Xbox => match_process_name(&ctx.running_processes, &["gamingservices", "xboxappservices"])
            .then_some("Xbox Gaming Services"),
        StoreKind::Amazon | StoreKind::Manual | StoreKind::Playstation => None,
    };
    if let Some(matched) = store_match {
        return Some(matched.to_owned());
    }
    if ctx.steam_cloud_path && match_process_name(&ctx.running_processes, &["steam"]) {
        return Some("Steam Client".to_owned());
    }
    if has_onedrive && match_process_name(&ctx.running_processes, &["onedrive"]) {
        return Some("Microsoft OneDrive".to_owned());
    }
    None
}

pub fn detect_cloud_conflicts(ctx: &CloudConflictContext) -> CloudConflictReport {
    let mut signals = Vec::new();
    let target_key = normalized_existing_or_lexical(&ctx.target);

    detect_steam_signals(ctx, &target_key, &mut signals);
    detect_ubisoft_signals(ctx, &target_key, &mut signals);
    detect_xbox_signals(ctx, &target_key, &mut signals);
    detect_os_sync_signals(ctx, &target_key, &mut signals);
    detect_ludusavi_signal(ctx, &mut signals);

    if ctx.steam_cloud_path {
        signals.push(CloudConflictSignal {
            kind: CloudConflictSignalKind::SteamUserdataPathHint,
            severity: "medium".into(),
            store_or_provider: "Steam Cloud".into(),
            summary_key: "saveCloudConflict.signal.steam_userdata_path_hint".into(),
            evidence: vec![CloudSignalEvidence {
                label: "Target path".into(),
                path: Some(ctx.target.to_string_lossy().into_owned()),
                detail: Some("Matches userdata/<account>/<appId>/remote layout".into()),
            }],
            affected_files: Vec::new(),
        });
    }

    if let Some(client) = resolve_running_client(
        ctx,
        signals.iter().any(|s| s.kind == CloudConflictSignalKind::OneDriveFolder),
    ) {
        signals.push(CloudConflictSignal {
            kind: CloudConflictSignalKind::StoreClientRunning,
            severity: "high".into(),
            store_or_provider: client.clone(),
            summary_key: "saveCloudConflict.signal.store_client_running".into(),
            evidence: vec![CloudSignalEvidence {
                label: "Active local process".into(),
                path: None,
                detail: Some(client.clone()),
            }],
            affected_files: Vec::new(),
        });
        let risk_level = if signals.iter().any(|s| s.severity == "high") {
            "high"
        } else {
            "medium"
        };
        return CloudConflictReport {
            risk_level: risk_level.to_owned(),
            remote_server_checked: false,
            cloud_client_running: Some(client),
            signals,
        };
    }

    let risk_level = if signals.iter().any(|s| s.severity == "high") {
        "high"
    } else if !signals.is_empty() {
        "medium"
    } else {
        "unknown"
    };

    CloudConflictReport {
        risk_level: risk_level.to_owned(),
        remote_server_checked: false,
        cloud_client_running: None,
        signals,
    }
}

fn normalized_existing_or_lexical(path: &Path) -> String {
    let resolved = resolve_safe_canonical_target(path).unwrap_or_else(|| lexical_normalize(path));
    normalize_path_key(&resolved)
}

fn resolve_safe_canonical_target(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    if let Ok(meta) = fs::symlink_metadata(path) {
        if !meta.file_type().is_symlink() {
            return fs::canonicalize(path).ok();
        }
        return None;
    }
    let mut tail = Vec::new();
    let mut cursor = path;
    while let Some(parent) = cursor.parent() {
        if let Some(name) = cursor.file_name() {
            tail.push(name.to_os_string());
        }
        if let Ok(meta) = fs::symlink_metadata(parent) {
            if !meta.file_type().is_symlink() && meta.file_type().is_dir() {
                let mut base = fs::canonicalize(parent).ok()?;
                for part in tail.iter().rev() {
                    base.push(part);
                }
                return Some(base);
            }
            return None;
        }
        cursor = parent;
    }
    None
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(
                    out.components().next_back(),
                    Some(Component::RootDir | Component::Prefix(_))
                ) {
                    out.pop();
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn read_regular_file_limited(path: &Path, max_bytes: u64) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() || meta.len() > max_bytes {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn normalize_rel_file(rel: &str) -> String {
    rel.replace('\\', "/").trim_start_matches('/').to_ascii_lowercase()
}

fn collect_steam_roots(ctx: &CloudConflictContext) -> Vec<PathBuf> {
    let mut roots = BTreeMap::new();
    let iter = ctx.steam_roots.iter().cloned().chain(if ctx.use_default_roots {
        crate::stores::steam::SteamAdapter::candidate_steam_roots()
    } else {
        Vec::new()
    });
    for root in iter {
        let key = normalized_existing_or_lexical(&root);
        roots.entry(key).or_insert(root);
    }
    roots.into_values().collect()
}

fn resolve_steam_root_prefix(
    root_id: &str,
    account_app_dir: &Path,
    ctx: &CloudConflictContext,
) -> Option<PathBuf> {
    match root_id {
        "" | "0" => Some(account_app_dir.join("remote")),
        "1" => ctx.original_install_dir.clone(),
        "2" => dirs::document_dir(),
        "3" => {
            if cfg!(windows) {
                dirs::data_dir()
            } else {
                None
            }
        }
        "4" => dirs::data_local_dir(),
        "12" => {
            if cfg!(windows) {
                dirs::data_local_dir()
                    .and_then(|p| p.parent().map(|parent| parent.join("LocalLow")))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn path_is_inside_or_equal(target_key: &str, root_path: &Path) -> bool {
    let root_key = normalized_existing_or_lexical(root_path);
    target_key == root_key
        || (target_key.starts_with(&root_key)
            && target_key[root_key.len()..].starts_with(std::path::MAIN_SEPARATOR))
        || (target_key.starts_with(&root_key)
            && target_key[root_key.len()..].starts_with('/'))
}

fn detect_steam_signals(
    ctx: &CloudConflictContext,
    target_key: &str,
    signals: &mut Vec<CloudConflictSignal>,
) {
    let is_steam_game = ctx.store == StoreKind::Steam
        && !ctx.store_app_id.is_empty()
        && ctx.store_app_id.bytes().all(|b| b.is_ascii_digit());

    let steam_roots = collect_steam_roots(ctx);
    let restore_file_lookup: BTreeMap<String, String> = ctx
        .restore_files
        .iter()
        .map(|raw| (normalize_rel_file(raw), raw.clone()))
        .collect();

    let mut remote_cache_evidence = Vec::new();
    let mut remote_cache_files = BTreeSet::new();
    let mut autocloud_evidence = Vec::new();
    let mut autocloud_files = BTreeSet::new();
    let mut pending_evidence = Vec::new();
    let mut pending_files = BTreeSet::new();
    let mut cloud_enabled_evidence = Vec::new();

    for steam_root in steam_roots {
        let userdata = steam_root.join("userdata");
        let Ok(entries) = fs::read_dir(&userdata) else {
            continue;
        };
        for (idx, entry) in entries.enumerate() {
            if idx >= MAX_DIR_ENTRIES {
                break;
            }
            let Ok(entry) = entry else {
                continue;
            };
            let uid = entry.file_name();
            let Some(uid_str) = uid.to_str() else {
                continue;
            };
            if uid_str.is_empty() || !uid_str.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                continue;
            }
            let account_dir = entry.path();
            if !is_steam_game {
                continue;
            }

            let app_dir = account_dir.join(&ctx.store_app_id);
            let remotecache_path = app_dir.join("remotecache.vdf");
            if let Some(raw) = read_regular_file_limited(&remotecache_path, MAX_VDF_BYTES) {
                if let Ok(parsed) = parse_vdf(&raw) {
                    let entries_map = parsed
                        .get_ci("remotecache")
                        .and_then(VdfValue::as_map)
                        .or_else(|| parsed.as_map());
                    if let Some(map) = entries_map {
                        let remote_dir = app_dir.join("remote");
                        let target_in_remote =
                            ctx.steam_cloud_path || path_is_inside_or_equal(target_key, &remote_dir);
                        let mut tracked_remote_count = 0usize;
                        let mut tracked_autocloud_count = 0usize;

                        for (entry_key, entry_val) in map {
                            let Some(fields) = entry_val.as_map() else {
                                continue;
                            };
                            let root_id = fields
                                .iter()
                                .find(|(k, _)| k.eq_ignore_ascii_case("root"))
                                .and_then(|(_, v)| v.as_str())
                                .unwrap_or("0");
                            let syncstate = fields
                                .iter()
                                .find(|(k, _)| k.eq_ignore_ascii_case("syncstate"))
                                .and_then(|(_, v)| v.as_str());

                            let norm_key = normalize_rel_file(entry_key);
                            let matched_restore = restore_file_lookup.iter().find_map(|(r_norm, raw)| {
                                if r_norm == &norm_key
                                    || norm_key.ends_with(&format!("/{r_norm}"))
                                    || r_norm.ends_with(&format!("/{norm_key}"))
                                {
                                    Some(raw.clone())
                                } else {
                                    None
                                }
                            });

                            if matches!(syncstate, Some(state) if state != "1") {
                                let state_code = syncstate.unwrap_or("unknown");
                                pending_evidence.push(CloudSignalEvidence {
                                    label: format!("remotecache.vdf syncstate={state_code}"),
                                    path: Some(remotecache_path.to_string_lossy().into_owned()),
                                    detail: Some(entry_key.clone()),
                                });
                                if let Some(raw) = &matched_restore {
                                    pending_files.insert(raw.clone());
                                }
                            }

                            if root_id == "0" || root_id.is_empty() {
                                if target_in_remote || matched_restore.is_some() {
                                    tracked_remote_count += 1;
                                    if let Some(raw) = &matched_restore {
                                        remote_cache_files.insert(raw.clone());
                                    }
                                }
                            } else if let Some(prefix) =
                                resolve_steam_root_prefix(root_id, &app_dir, ctx)
                            {
                                let entry_full = prefix.join(entry_key);
                                if path_is_inside_or_equal(target_key, &prefix)
                                    || path_is_inside_or_equal(target_key, &entry_full)
                                    || entry_full
                                        .parent()
                                        .is_some_and(|p| path_is_inside_or_equal(target_key, p))
                                {
                                    tracked_autocloud_count += 1;
                                    if let Some(raw) = &matched_restore {
                                        autocloud_files.insert(raw.clone());
                                    }
                                }
                            }
                        }

                        if tracked_remote_count > 0 {
                            remote_cache_evidence.push(CloudSignalEvidence {
                                label: format!("remotecache.vdf ({tracked_remote_count} tracked)"),
                                path: Some(remotecache_path.to_string_lossy().into_owned()),
                                detail: Some(format!("Account {uid_str}, app {}", ctx.store_app_id)),
                            });
                        }
                        if tracked_autocloud_count > 0 {
                            autocloud_evidence.push(CloudSignalEvidence {
                                label: format!(
                                    "remotecache.vdf AutoCloud ({tracked_autocloud_count} entries)"
                                ),
                                path: Some(remotecache_path.to_string_lossy().into_owned()),
                                detail: Some(format!("Account {uid_str}, app {}", ctx.store_app_id)),
                            });
                        }
                    }
                }
            }

            let localconfig_path = account_dir.join("config").join("localconfig.vdf");
            if let Some(raw) = read_regular_file_limited(&localconfig_path, MAX_VDF_BYTES) {
                if let Ok(parsed) = parse_vdf(&raw) {
                    let root_map = parsed.get_ci("UserLocalConfigStore").unwrap_or(&parsed);
                    let cloud_enabled = root_map
                        .get_ci("Software")
                        .and_then(|v| v.get_ci("Valve"))
                        .and_then(|v| v.get_ci("Steam"))
                        .and_then(|v| v.get_ci("Apps"))
                        .and_then(|v| v.get_ci(&ctx.store_app_id))
                        .and_then(|v| v.get_ci("CloudEnabled"))
                        .and_then(VdfValue::as_str);
                    if cloud_enabled == Some("1") {
                        cloud_enabled_evidence.push(CloudSignalEvidence {
                            label: "localconfig.vdf CloudEnabled=1".into(),
                            path: Some(localconfig_path.to_string_lossy().into_owned()),
                            detail: Some(format!("Account {uid_str}, app {}", ctx.store_app_id)),
                        });
                    }
                }
            }
        }
    }

    if !remote_cache_evidence.is_empty() {
        signals.push(CloudConflictSignal {
            kind: CloudConflictSignalKind::SteamRemoteCache,
            severity: "high".into(),
            store_or_provider: "Steam Cloud".into(),
            summary_key: "saveCloudConflict.signal.steam_remote_cache".into(),
            evidence: remote_cache_evidence,
            affected_files: remote_cache_files.into_iter().collect(),
        });
    }
    if !autocloud_evidence.is_empty() {
        signals.push(CloudConflictSignal {
            kind: CloudConflictSignalKind::SteamAutoCloud,
            severity: "high".into(),
            store_or_provider: "Steam AutoCloud".into(),
            summary_key: "saveCloudConflict.signal.steam_auto_cloud".into(),
            evidence: autocloud_evidence,
            affected_files: autocloud_files.into_iter().collect(),
        });
    }
    if !pending_evidence.is_empty() {
        signals.push(CloudConflictSignal {
            kind: CloudConflictSignalKind::SteamPendingSync,
            severity: "high".into(),
            store_or_provider: "Steam Cloud".into(),
            summary_key: "saveCloudConflict.signal.steam_pending_sync".into(),
            evidence: pending_evidence,
            affected_files: pending_files.into_iter().collect(),
        });
    }
    if !cloud_enabled_evidence.is_empty() {
        signals.push(CloudConflictSignal {
            kind: CloudConflictSignalKind::SteamCloudEnabled,
            severity: "medium".into(),
            store_or_provider: "Steam Cloud".into(),
            summary_key: "saveCloudConflict.signal.steam_cloud_enabled".into(),
            evidence: cloud_enabled_evidence,
            affected_files: Vec::new(),
        });
    }
}

fn collect_ubisoft_settings_candidates(ctx: &CloudConflictContext) -> Vec<PathBuf> {
    let mut paths = BTreeMap::new();
    let mut add_root = |root: &Path| {
        for rel in [
            vec!["settings.yaml"],
            vec!["settings.yml"],
            vec!["cache", "settings.yaml"],
        ] {
            let mut p = root.to_path_buf();
            for part in rel {
                p.push(part);
            }
            paths.entry(normalized_existing_or_lexical(&p)).or_insert(p);
        }
    };
    for root in &ctx.ubisoft_roots {
        add_root(root);
    }
    if ctx.use_default_roots {
        if let Some(local_data) = dirs::data_local_dir() {
            add_root(&local_data.join("Ubisoft Game Launcher"));
        }
    }
    paths.into_values().collect()
}

fn detect_ubisoft_signals(
    ctx: &CloudConflictContext,
    target_key: &str,
    signals: &mut Vec<CloudConflictSignal>,
) {
    let target_looks_ubisoft =
        target_key.contains("ubisoft game launcher") && target_key.contains("savegames");
    if ctx.store != StoreKind::Ubisoft && !target_looks_ubisoft {
        return;
    }

    for candidate in collect_ubisoft_settings_candidates(ctx) {
        if let Some(yaml) = read_regular_file_limited(&candidate, MAX_YAML_BYTES) {
            let has_sync = yaml.lines().any(|line| {
                let lower = line.trim().to_ascii_lowercase();
                lower.starts_with("syncsavegames:")
                    && lower.trim_start_matches("syncsavegames:").trim() == "true"
            });
            if has_sync {
                signals.push(CloudConflictSignal {
                    kind: CloudConflictSignalKind::UbisoftCloudSyncEnabled,
                    severity: "medium".into(),
                    store_or_provider: "Ubisoft Connect".into(),
                    summary_key: "saveCloudConflict.signal.ubisoft_cloud_sync_enabled".into(),
                    evidence: vec![CloudSignalEvidence {
                        label: "settings.yaml syncsavegames: true".into(),
                        path: Some(candidate.to_string_lossy().into_owned()),
                        detail: None,
                    }],
                    affected_files: Vec::new(),
                });
                break;
            }
        }
    }

    if let Ok(entries) = fs::read_dir(&ctx.target) {
        let mut pending_paths = Vec::new();
        for (idx, entry) in entries.enumerate() {
            if idx >= MAX_DIR_ENTRIES {
                break;
            }
            let Ok(entry) = entry else {
                continue;
            };
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            if name_str.ends_with(".upload") || name_str.ends_with(".metadata") {
                pending_paths.push(CloudSignalEvidence {
                    label: format!("Ubisoft sync marker ({name_str})"),
                    path: Some(entry.path().to_string_lossy().into_owned()),
                    detail: None,
                });
            }
        }
        if !pending_paths.is_empty() {
            signals.push(CloudConflictSignal {
                kind: CloudConflictSignalKind::UbisoftPendingSync,
                severity: "high".into(),
                store_or_provider: "Ubisoft Connect".into(),
                summary_key: "saveCloudConflict.signal.ubisoft_pending_sync".into(),
                evidence: pending_paths,
                affected_files: Vec::new(),
            });
        }
    }
}

fn detect_xbox_signals(
    ctx: &CloudConflictContext,
    target_key: &str,
    signals: &mut Vec<CloudConflictSignal>,
) {
    let target_looks_xbox_wgs = target_key.contains("packages")
        && target_key.contains("systemappdata")
        && target_key.contains("wgs");
    let has_containers_index = fs::symlink_metadata(ctx.target.join("containers.index"))
        .is_ok_and(|meta| !meta.file_type().is_symlink() && meta.file_type().is_file());

    if target_looks_xbox_wgs
        || (ctx.store == StoreKind::Xbox && (has_containers_index || target_key.ends_with("wgs")))
    {
        let mut evidence = vec![CloudSignalEvidence {
            label: "Xbox Live WGS container store".into(),
            path: Some(ctx.target.to_string_lossy().into_owned()),
            detail: None,
        }];
        if has_containers_index {
            evidence.push(CloudSignalEvidence {
                label: "containers.index present".into(),
                path: Some(ctx.target.join("containers.index").to_string_lossy().into_owned()),
                detail: None,
            });
        }
        signals.push(CloudConflictSignal {
            kind: CloudConflictSignalKind::XboxWgsContainer,
            severity: "high".into(),
            store_or_provider: "Xbox Cloud".into(),
            summary_key: "saveCloudConflict.signal.xbox_wgs_container".into(),
            evidence,
            affected_files: Vec::new(),
        });
    }
}

fn detect_os_sync_signals(
    ctx: &CloudConflictContext,
    target_key: &str,
    signals: &mut Vec<CloudConflictSignal>,
) {
    let mut onedrive_roots: Vec<PathBuf> = ctx.onedrive_roots.clone();
    if ctx.use_default_roots {
        for var in ["OneDrive", "OneDriveCommercial", "OneDriveConsumer"] {
            if let Some(val) = std::env::var_os(var) {
                if !val.is_empty() {
                    onedrive_roots.push(PathBuf::from(val));
                }
            }
        }
    }

    let matched_onedrive_root = onedrive_roots
        .iter()
        .find(|root| path_is_inside_or_equal(target_key, root));
    let has_onedrive_component = ctx.target.components().any(|c| {
        c.as_os_str()
            .to_str()
            .is_some_and(|s| s.to_ascii_lowercase().starts_with("onedrive"))
    });
    if matched_onedrive_root.is_some() || has_onedrive_component {
        signals.push(CloudConflictSignal {
            kind: CloudConflictSignalKind::OneDriveFolder,
            severity: "high".into(),
            store_or_provider: "Microsoft OneDrive".into(),
            summary_key: "saveCloudConflict.signal.onedrive_folder".into(),
            evidence: vec![CloudSignalEvidence {
                label: "OneDrive-synced directory".into(),
                path: Some(
                    matched_onedrive_root
                        .unwrap_or(&ctx.target)
                        .to_string_lossy()
                        .into_owned(),
                ),
                detail: None,
            }],
            affected_files: Vec::new(),
        });
    }

    let has_component = |needle: &[&str]| {
        ctx.target.components().any(|c| {
            c.as_os_str().to_str().is_some_and(|s| {
                let lower = s.to_ascii_lowercase();
                needle.iter().any(|n| lower == *n || lower.starts_with(n))
            })
        })
    };
    if has_component(&["nextcloud", "owncloud"]) {
        signals.push(CloudConflictSignal {
            kind: CloudConflictSignalKind::NextcloudFolder,
            severity: "high".into(),
            store_or_provider: "Nextcloud / ownCloud".into(),
            summary_key: "saveCloudConflict.signal.nextcloud_folder".into(),
            evidence: vec![CloudSignalEvidence {
                label: "Nextcloud / ownCloud folder component".into(),
                path: Some(ctx.target.to_string_lossy().into_owned()),
                detail: None,
            }],
            affected_files: Vec::new(),
        });
    }
    if has_component(&["dropbox"]) {
        signals.push(CloudConflictSignal {
            kind: CloudConflictSignalKind::DropboxFolder,
            severity: "high".into(),
            store_or_provider: "Dropbox".into(),
            summary_key: "saveCloudConflict.signal.dropbox_folder".into(),
            evidence: vec![CloudSignalEvidence {
                label: "Dropbox folder component".into(),
                path: Some(ctx.target.to_string_lossy().into_owned()),
                detail: None,
            }],
            affected_files: Vec::new(),
        });
    }

    #[cfg(windows)]
    detect_ntfs_cloud_filter_attributes(ctx, signals);
}

#[cfg(windows)]
fn detect_ntfs_cloud_filter_attributes(
    ctx: &CloudConflictContext,
    signals: &mut Vec<CloudConflictSignal>,
) {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
    const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
    const FILE_ATTRIBUTE_PINNED: u32 = 0x0008_0000;
    const FILE_ATTRIBUTE_UNPINNED: u32 = 0x0010_0000;
    const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

    fn flag_labels(attrs: u32) -> Vec<&'static str> {
        let mut labels = Vec::new();
        if attrs & FILE_ATTRIBUTE_OFFLINE != 0 {
            labels.push("OFFLINE");
        }
        if attrs & FILE_ATTRIBUTE_RECALL_ON_OPEN != 0 {
            labels.push("RECALL_ON_OPEN");
        }
        if attrs & FILE_ATTRIBUTE_PINNED != 0 {
            labels.push("PINNED");
        }
        if attrs & FILE_ATTRIBUTE_UNPINNED != 0 {
            labels.push("UNPINNED");
        }
        if attrs & FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS != 0 {
            labels.push("RECALL_ON_DATA_ACCESS");
        }
        labels
    }

    fn inspect_path(
        path: &Path,
        flag_labels: fn(u32) -> Vec<&'static str>,
        evidence: &mut Vec<CloudSignalEvidence>,
    ) {
        let Ok(meta) = fs::symlink_metadata(path) else {
            return;
        };
        let attrs = meta.file_attributes();
        let flags = flag_labels(attrs);
        if !flags.is_empty() {
            evidence.push(CloudSignalEvidence {
                label: format!("NTFS cloud filter: {}", flags.join(", ")),
                path: Some(path.to_string_lossy().into_owned()),
                detail: Some(format!("0x{attrs:x}")),
            });
        }
    }

    let mut evidence = Vec::new();
    inspect_path(&ctx.target, flag_labels, &mut evidence);
    if let Ok(entries) = fs::read_dir(&ctx.target) {
        for (idx, entry) in entries.enumerate() {
            if idx >= 64 || evidence.len() >= 8 {
                break;
            }
            if let Ok(entry) = entry {
                inspect_path(&entry.path(), flag_labels, &mut evidence);
            }
        }
    } else if let Some(parent) = ctx.target.parent() {
        inspect_path(parent, flag_labels, &mut evidence);
    }

    if !evidence.is_empty() {
        signals.push(CloudConflictSignal {
            kind: CloudConflictSignalKind::CloudFilterAttribute,
            severity: "high".into(),
            store_or_provider: "Windows Cloud Filter".into(),
            summary_key: "saveCloudConflict.signal.cloud_filter_attribute".into(),
            evidence,
            affected_files: Vec::new(),
        });
    }
}

fn detect_ludusavi_signal(ctx: &CloudConflictContext, signals: &mut Vec<CloudConflictSignal>) {
    let Some(cache_dir) = ctx.cache_dir.as_deref() else {
        return;
    };
    let Ok(Some((matched_title, store_key))) = cloud_supported_for_game(
        cache_dir,
        ctx.store,
        &ctx.store_app_id,
        &ctx.title,
        &ctx.install_dir_name,
    ) else {
        return;
    };
    signals.push(CloudConflictSignal {
        kind: CloudConflictSignalKind::LudusaviCloudKnown,
        severity: "medium".into(),
        store_or_provider: store_key.clone(),
        summary_key: "saveCloudConflict.signal.ludusavi_cloud_known".into(),
        evidence: vec![CloudSignalEvidence {
            label: format!("Ludusavi manifest cloud.{store_key}=true"),
            path: Some(cache_dir.to_string_lossy().into_owned()),
            detail: Some(matched_title),
        }],
        affected_files: Vec::new(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_steam_remotecache_pending_sync_and_localconfig_without_claiming_remote_check() {
        let temp = tempfile::tempdir().unwrap();
        let steam_root = temp.path().join("Steam");
        let account_app = steam_root.join("userdata").join("123456").join("620");
        let remote_dir = account_app.join("remote");
        let config_dir = steam_root.join("userdata").join("123456").join("config");
        fs::create_dir_all(&remote_dir).unwrap();
        fs::create_dir_all(&config_dir).unwrap();

        fs::write(
            account_app.join("remotecache.vdf"),
            r#"
"remotecache"
{
    "save1.sav"
    {
        "root" "0"
        "syncstate" "2"
    }
    "save2.sav"
    {
        "root" "0"
        "syncstate" "1"
    }
}
"#,
        )
        .unwrap();

        fs::write(
            config_dir.join("localconfig.vdf"),
            r#"
"UserLocalConfigStore"
{
    "Software"
    {
        "Valve"
        {
            "Steam"
            {
                "Apps"
                {
                    "620"
                    {
                        "CloudEnabled" "1"
                    }
                }
            }
        }
    }
}
"#,
        )
        .unwrap();

        let report = detect_cloud_conflicts(&CloudConflictContext {
            title: "Portal 2".into(),
            store: StoreKind::Steam,
            store_app_id: "620".into(),
            install_dir_name: "Portal 2".into(),
            target: remote_dir,
            restore_files: vec!["save1.sav".into(), "save2.sav".into()],
            steam_cloud_path: true,
            steam_roots: vec![steam_root],
            use_default_roots: false,
            ..Default::default()
        });

        assert!(!report.remote_server_checked);
        assert_eq!(report.risk_level, "high");
        assert!(report
            .signals
            .iter()
            .any(|s| s.kind == CloudConflictSignalKind::SteamRemoteCache
                && s.affected_files.contains(&"save1.sav".into())
                && s.affected_files.contains(&"save2.sav".into())));
        assert!(report
            .signals
            .iter()
            .any(|s| s.kind == CloudConflictSignalKind::SteamPendingSync
                && s.affected_files == vec!["save1.sav".to_string()]));
        assert!(report
            .signals
            .iter()
            .any(|s| s.kind == CloudConflictSignalKind::SteamCloudEnabled));
    }

    #[test]
    fn detects_ubisoft_xbox_onedrive_and_ludusavi_signals() {
        let temp = tempfile::tempdir().unwrap();
        let ubi_root = temp.path().join("Ubisoft Game Launcher");
        let ubi_save = ubi_root.join("savegames").join("uid-1").join("5059");
        fs::create_dir_all(&ubi_save).unwrap();
        fs::write(ubi_root.join("settings.yaml"), "user:\n  syncsavegames: true\n").unwrap();
        fs::write(ubi_save.join("1.save.upload"), b"pending").unwrap();

        let ubi_report = detect_cloud_conflicts(&CloudConflictContext {
            title: "Anno 1800".into(),
            store: StoreKind::Ubisoft,
            store_app_id: "5059".into(),
            target: ubi_save,
            ubisoft_roots: vec![ubi_root],
            running_client: Some("Ubisoft Connect (upc.exe)".into()),
            use_default_roots: false,
            ..Default::default()
        });
        assert!(!ubi_report.remote_server_checked);
        assert_eq!(ubi_report.risk_level, "high");
        assert!(ubi_report
            .signals
            .iter()
            .any(|s| s.kind == CloudConflictSignalKind::UbisoftCloudSyncEnabled));
        assert!(ubi_report
            .signals
            .iter()
            .any(|s| s.kind == CloudConflictSignalKind::UbisoftPendingSync));
        assert!(ubi_report
            .signals
            .iter()
            .any(|s| s.kind == CloudConflictSignalKind::StoreClientRunning));

        let xbox_wgs = temp
            .path()
            .join("Packages")
            .join("Studio.Game_123")
            .join("SystemAppData")
            .join("wgs");
        fs::create_dir_all(&xbox_wgs).unwrap();
        fs::write(xbox_wgs.join("containers.index"), b"wgs").unwrap();
        let xbox_report = detect_cloud_conflicts(&CloudConflictContext {
            store: StoreKind::Xbox,
            store_app_id: "Studio.Game".into(),
            target: xbox_wgs,
            use_default_roots: false,
            ..Default::default()
        });
        assert!(xbox_report
            .signals
            .iter()
            .any(|s| s.kind == CloudConflictSignalKind::XboxWgsContainer));

        let onedrive_root = temp.path().join("MySyncRoot");
        let doc_target = onedrive_root.join("Documents").join("20XX");
        fs::create_dir_all(&doc_target).unwrap();
        let onedrive_report = detect_cloud_conflicts(&CloudConflictContext {
            title: "20XX".into(),
            store: StoreKind::Steam,
            store_app_id: "322110".into(),
            target: doc_target,
            onedrive_roots: vec![onedrive_root],
            cache_dir: Some(temp.path().join("cache")),
            use_default_roots: false,
            ..Default::default()
        });
        assert!(!onedrive_report.remote_server_checked);
        assert!(onedrive_report
            .signals
            .iter()
            .any(|s| s.kind == CloudConflictSignalKind::OneDriveFolder));
        assert!(onedrive_report
            .signals
            .iter()
            .any(|s| s.kind == CloudConflictSignalKind::LudusaviCloudKnown));
    }

    #[test]
    fn clean_separate_folder_has_unknown_risk_and_never_checks_remote() {
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("RestoredSaves");
        fs::create_dir_all(&target).unwrap();
        let report = detect_cloud_conflicts(&CloudConflictContext {
            title: "Unlisted Indie".into(),
            store: StoreKind::Manual,
            store_app_id: "manual-unlisted".into(),
            target,
            use_default_roots: false,
            ..Default::default()
        });
        assert!(!report.remote_server_checked);
        assert_eq!(report.risk_level, "unknown");
        assert!(report.signals.is_empty());
    }
}
