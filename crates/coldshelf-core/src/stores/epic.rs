//! Clean-room Epic Games (`installations.jsonl`, `LauncherInstalled.dat`, `.item`, `.egstore`) adapter.

use crate::accounts::epic::EpicLaunchTarget;
use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, Platform, StoreKind, StoreManifestFormat, StoreManifestRef};
use crate::stores::{
    calculate_dir_size, clean_store_install_path, find_candidate_executable, join_drive_root,
    write_file_atomic_no_symlink, RestorePostAction, StoreAdapter, StoreRegistrationStatus,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EpicItemManifest {
    app_name: Option<String>,
    display_name: Option<String>,
    install_location: Option<String>,
    app_version_string: Option<String>,
    launch_executable: Option<String>,
    launch_command: Option<String>,
    install_size: Option<u64>,
    catalog_namespace: Option<String>,
    catalog_item_id: Option<String>,
    main_game_catalog_item_id: Option<String>,
    installation_guid: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LauncherInstalledFile {
    #[serde(default)]
    installation_list: Vec<LauncherInstalledEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LauncherInstalledEntry {
    install_location: String,
    app_name: String,
    app_version: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpicV2InstallationLine {
    installation_id: Option<String>,
    complete: Option<bool>,
    deleted: Option<bool>,
    removed: Option<bool>,
    dir: Option<String>,
    namespace: Option<String>,
    item_id: Option<String>,
    artifact_id: Option<String>,
    version: Option<serde_json::Value>,
    pending_version: Option<serde_json::Value>,
    launch_executable: Option<String>,
    launch_command: Option<String>,
}

#[derive(Debug, Clone)]
struct EpicV2ResolvedEntry {
    installation_id: String,
    complete: bool,
    deleted: bool,
    install_path: PathBuf,
    namespace: Option<String>,
    item_id: Option<String>,
    artifact_id: String,
    version: Option<String>,
    launch_executable: Option<String>,
    launch_command: Option<String>,
}

struct EpicRegistrationParams<'a> {
    clean_target: &'a Path,
    artifact_id: &'a str,
    namespace: &'a str,
    item_id: &'a str,
    version: &'a str,
    launch_executable: &'a str,
    launch_command: &'a str,
    platform: Platform,
}

#[derive(Debug, Default, Clone)]
struct EpicResolvedMetadata {
    namespace: Option<String>,
    item_id: Option<String>,
    version: Option<String>,
    launch_executable: Option<String>,
    launch_command: Option<String>,
    installation_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct EpicV2CatalogCacheFile {
    #[serde(default)]
    items: HashMap<String, EpicV2CatalogCacheRecord>,
}

#[derive(Debug, Deserialize)]
struct EpicV2CatalogCacheRecord {
    item: Option<EpicV2CatalogCacheItem>,
}

#[derive(Debug, Deserialize)]
struct EpicV2CatalogCacheItem {
    title: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpicV2AppId {
    namespace_id: Option<String>,
    item_id: Option<String>,
    app_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpicV2LibraryCacheFile {
    #[serde(default)]
    items: Vec<EpicV2LibraryCacheItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpicV2LibraryCacheItem {
    app_id: Option<EpicV2AppId>,
    title: Option<String>,
}

#[derive(Debug, Deserialize)]
struct EpicV2DiskSizeCacheFile {
    #[serde(default)]
    entries: Vec<EpicV2DiskSizeCacheEntry>,
}

#[derive(Debug, Deserialize)]
struct EpicV2DiskSizeCacheEntry {
    app_id: Option<EpicV2AppId>,
    bytes: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpicV2AppSettingsFile {
    default_install_dir: Option<String>,
}

#[derive(Debug, Default)]
struct EpicV2Enrichment {
    titles_by_item_id: HashMap<String, String>,
    titles_by_app_name: HashMap<String, String>,
    sizes_by_item_id: HashMap<String, u64>,
    sizes_by_app_name: HashMap<String, u64>,
}

fn non_empty_trimmed(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

/// Epic Games store adapter using EGLv2 (`installations.jsonl`) and legacy `.item` / `LauncherInstalled.dat` / `.egstore` metadata.
#[derive(Debug, Default, Clone, Copy)]
pub struct EpicAdapter;

impl EpicAdapter {
    /// Collect executable paths explicitly declared by matching installation records.
    pub fn declared_activity_executables(
        custom_paths: &[PathBuf],
    ) -> HashMap<(String, PathBuf), Option<String>> {
        let mut sources = Self::default_manifest_dirs();
        sources.extend(custom_paths.iter().cloned());
        let mut declared: HashMap<(String, PathBuf), Option<String>> = HashMap::new();
        let mut add = |id: String, root: PathBuf, path: String| {
            let Ok(root) = root.canonicalize() else {
                return;
            };
            let path = path.replace('\\', "/");
            declared
                .entry((id, root))
                .and_modify(|previous| {
                    if previous.as_deref() != Some(path.as_str()) {
                        *previous = None;
                    }
                })
                .or_insert(Some(path));
        };
        let mut seen = HashSet::new();
        for source in sources {
            if !seen.insert(source.clone()) {
                continue;
            }
            let v2 = if source.is_dir() {
                source.join("installations.jsonl")
            } else {
                source.clone()
            };
            if v2.file_name().and_then(|name| name.to_str()) == Some("installations.jsonl") {
                for entry in Self::parse_v2_installations_entries(&v2) {
                    if let Some(path) = entry.launch_executable {
                        add(entry.artifact_id, entry.install_path, path);
                    }
                }
            }
            let items: Vec<PathBuf> = if source.is_dir() {
                fs::read_dir(&source)
                    .ok()
                    .into_iter()
                    .flatten()
                    .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                    .collect()
            } else {
                vec![source]
            };
            for item in items {
                if item.extension().and_then(|extension| extension.to_str()) != Some("item") {
                    continue;
                }
                let Some(item) = fs::read(&item)
                    .ok()
                    .and_then(|raw| serde_json::from_slice::<EpicItemManifest>(&raw).ok())
                else {
                    continue;
                };
                if let (Some(id), Some(root), Some(path)) =
                    (item.app_name, item.install_location, item.launch_executable)
                {
                    if !id.trim().is_empty() && !path.trim().is_empty() {
                        add(id, PathBuf::from(root), path);
                    }
                }
            }
        }
        declared
    }

    pub(crate) fn default_v2_data_roots() -> Vec<PathBuf> {
        let mut roots = Vec::new();
        if cfg!(target_os = "windows") {
            if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .or_else(dirs::data_local_dir)
            {
                roots.push(local_app_data.join("com.epicgames.eglv2"));
            }
        }
        if let Some(home) = dirs::home_dir() {
            roots.push(home.join("Library/Application Support/com.epicgames.eglv2"));
            roots.push(home.join(".local/share/com.epicgames.eglv2"));
        }
        roots
    }

    /// Legacy EGLv1 `.item` manifest directories on the host.
    pub fn legacy_manifest_dirs() -> Vec<PathBuf> {
        let mut dirs_list = Vec::new();
        if cfg!(target_os = "windows") {
            if let Some(program_data) =
                std::env::var_os("ProgramData")
                    .map(PathBuf::from)
                    .or_else(|| {
                        std::env::var_os("SystemDrive")
                            .map(|sd| join_drive_root(&sd, "ProgramData"))
                    })
            {
                dirs_list.push(program_data.join(r"Epic\EpicGamesLauncher\Data\Manifests"));
            }
        }
        if let Some(home) = dirs::home_dir() {
            dirs_list.push(home.join(".config/epic/manifests"));
        }
        dirs_list
    }

    pub(crate) fn legacy_launcher_installed_paths() -> Vec<PathBuf> {
        let mut list = Vec::new();
        if cfg!(target_os = "windows") {
            if let Some(program_data) =
                std::env::var_os("ProgramData")
                    .map(PathBuf::from)
                    .or_else(|| {
                        std::env::var_os("SystemDrive")
                            .map(|sd| join_drive_root(&sd, "ProgramData"))
                    })
            {
                list.push(program_data.join(r"Epic\UnrealEngineLauncher\LauncherInstalled.dat"));
            }
        }
        list
    }

    fn default_manifest_dirs() -> Vec<PathBuf> {
        let mut dirs_list = Vec::new();
        for v2_root in Self::default_v2_data_roots() {
            dirs_list.push(v2_root.join("installations.jsonl"));
        }
        dirs_list.extend(Self::legacy_manifest_dirs());
        dirs_list.extend(Self::legacy_launcher_installed_paths());
        if let Some(home) = dirs::home_dir() {
            dirs_list.push(home.join("Games/Heroic"));
        }
        dirs_list
    }

    fn load_v2_enrichment(eglv2_dir: &Path) -> EpicV2Enrichment {
        let mut enrichment = EpicV2Enrichment::default();

        let catalog_cache_path = eglv2_dir
            .join("cache")
            .join("prod")
            .join("catalog-cache.json");
        if let Ok(raw) = fs::read_to_string(&catalog_cache_path) {
            if let Ok(parsed) = serde_json::from_str::<EpicV2CatalogCacheFile>(&raw) {
                for (item_id, record) in parsed.items {
                    if let Some(title) = record
                        .item
                        .and_then(|item| non_empty_trimmed(item.title.as_deref()))
                    {
                        enrichment.titles_by_item_id.insert(item_id, title);
                    }
                }
            }
        }

        let account_cache_dir = eglv2_dir.join("cache").join("prod").join("account");
        if let Ok(entries) = fs::read_dir(&account_cache_dir) {
            for entry in entries.flatten() {
                let lib_cache_path = entry.path().join("library-cache.json");
                if !lib_cache_path.is_file() {
                    continue;
                }
                let Ok(raw) = fs::read_to_string(&lib_cache_path) else {
                    continue;
                };
                let Ok(parsed) = serde_json::from_str::<EpicV2LibraryCacheFile>(&raw) else {
                    continue;
                };
                for item in parsed.items {
                    let Some(title) = non_empty_trimmed(item.title.as_deref()) else {
                        continue;
                    };
                    let Some(app_id) = item.app_id else {
                        continue;
                    };
                    if let Some(item_id) = non_empty_trimmed(app_id.item_id.as_deref()) {
                        enrichment
                            .titles_by_item_id
                            .entry(item_id)
                            .or_insert_with(|| title.clone());
                    }
                    if let Some(app_name) = non_empty_trimmed(app_id.app_name.as_deref()) {
                        enrichment
                            .titles_by_app_name
                            .entry(app_name)
                            .or_insert(title);
                    }
                }
            }
        }

        let disk_size_path = eglv2_dir.join("cache").join("disk-size-cache.json");
        if let Ok(raw) = fs::read_to_string(&disk_size_path) {
            if let Ok(parsed) = serde_json::from_str::<EpicV2DiskSizeCacheFile>(&raw) {
                for entry in parsed.entries {
                    let Some(bytes_f64) = entry.bytes else {
                        continue;
                    };
                    if !bytes_f64.is_finite() || bytes_f64 <= 0.0 {
                        continue;
                    }
                    let bytes = bytes_f64.round() as u64;
                    if bytes == 0 {
                        continue;
                    }
                    let Some(app_id) = entry.app_id else {
                        continue;
                    };
                    if let Some(item_id) = non_empty_trimmed(app_id.item_id.as_deref()) {
                        enrichment.sizes_by_item_id.insert(item_id, bytes);
                    }
                    if let Some(app_name) = non_empty_trimmed(app_id.app_name.as_deref()) {
                        enrichment.sizes_by_app_name.insert(app_name, bytes);
                    }
                }
            }
        }

        enrichment
    }

    fn parse_v2_installations_entries(path: &Path) -> Vec<EpicV2ResolvedEntry> {
        let Ok(raw) = fs::read_to_string(path) else {
            return Vec::new();
        };

        let mut by_install_id: HashMap<String, EpicV2ResolvedEntry> = HashMap::new();
        let mut order: Vec<String> = Vec::new();

        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(parsed) = serde_json::from_str::<EpicV2InstallationLine>(trimmed) else {
                continue;
            };
            let installation_id = non_empty_trimmed(parsed.installation_id.as_deref());
            let artifact_id = non_empty_trimmed(parsed.artifact_id.as_deref());
            let key = match installation_id.clone().or_else(|| artifact_id.clone()) {
                Some(k) => k,
                None => continue,
            };

            let dir_str = non_empty_trimmed(parsed.dir.as_deref()).unwrap_or_default();
            let resolved = EpicV2ResolvedEntry {
                installation_id: key.clone(),
                complete: parsed.complete == Some(true),
                deleted: parsed.deleted == Some(true) || parsed.removed == Some(true),
                install_path: PathBuf::from(dir_str),
                namespace: non_empty_trimmed(parsed.namespace.as_deref()),
                item_id: non_empty_trimmed(parsed.item_id.as_deref()),
                artifact_id: artifact_id.unwrap_or_default(),
                version: parsed
                    .version
                    .as_ref()
                    .and_then(|v| v.as_str())
                    .and_then(|s| non_empty_trimmed(Some(s))),
                launch_executable: non_empty_trimmed(parsed.launch_executable.as_deref())
                    .map(|s| s.replace('\\', "/")),
                launch_command: non_empty_trimmed(parsed.launch_command.as_deref()),
            };

            if !by_install_id.contains_key(&key) {
                order.push(key.clone());
            }
            by_install_id.insert(key, resolved);
        }

        order
            .into_iter()
            .filter_map(|k| by_install_id.remove(&k))
            .filter(|entry| {
                !entry.deleted
                    && entry.complete
                    && !entry.artifact_id.is_empty()
                    && !entry.install_path.as_os_str().is_empty()
                    && entry.install_path.is_dir()
            })
            .collect()
    }

    fn parse_v2_installations_jsonl(path: &Path) -> Vec<GameEntry> {
        let entries = Self::parse_v2_installations_entries(path);
        if entries.is_empty() {
            return Vec::new();
        }
        let enrichment = path
            .parent()
            .map(Self::load_v2_enrichment)
            .unwrap_or_default();

        entries
            .into_iter()
            .map(|entry| {
                let dir_name = entry
                    .install_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&entry.artifact_id)
                    .to_owned();

                let title = entry
                    .item_id
                    .as_deref()
                    .and_then(|id| enrichment.titles_by_item_id.get(id))
                    .or_else(|| enrichment.titles_by_app_name.get(&entry.artifact_id))
                    .cloned()
                    .unwrap_or_else(|| dir_name.clone());

                let size_bytes = enrichment
                    .sizes_by_app_name
                    .get(&entry.artifact_id)
                    .copied()
                    .or_else(|| {
                        entry
                            .item_id
                            .as_deref()
                            .and_then(|id| enrichment.sizes_by_item_id.get(id).copied())
                    })
                    .filter(|&s| s > 0)
                    .unwrap_or_else(|| calculate_dir_size(&entry.install_path));

                let executable_rel_path = entry
                    .launch_executable
                    .or_else(|| find_candidate_executable(&entry.install_path));

                GameEntry {
                    title,
                    store: StoreKind::Epic,
                    store_app_id: entry.artifact_id,
                    build_version: entry.version.unwrap_or_else(|| "unknown".to_owned()),
                    install_path: entry.install_path,
                    install_dir_name: dir_name,
                    executable_rel_path,
                    size_bytes,
                    platform: Platform::current(),
                }
            })
            .collect()
    }

    fn v2_jsonl_candidates_in_sources(sources: &[PathBuf]) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for src in sources {
            let candidate = if src.is_file()
                && src.file_name().and_then(|n| n.to_str()) == Some("installations.jsonl")
            {
                Some(src.clone())
            } else if src.is_dir() {
                let nested = src.join("installations.jsonl");
                if nested.is_file() {
                    Some(nested)
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(p) = candidate {
                if seen.insert(p.clone()) {
                    out.push(p);
                }
            }
        }
        out
    }

    /// Reads `defaultInstallDir` from EGLv2 `settings/app-settings.json` when available.
    pub fn read_v2_default_install_dir() -> Option<PathBuf> {
        for root in Self::default_v2_data_roots() {
            let settings_path = root.join("settings").join("app-settings.json");
            let Ok(raw) = fs::read_to_string(&settings_path) else {
                continue;
            };
            let Ok(parsed) = serde_json::from_str::<EpicV2AppSettingsFile>(&raw) else {
                continue;
            };
            if let Some(dir) = non_empty_trimmed(parsed.default_install_dir.as_deref()) {
                return Some(PathBuf::from(dir));
            }
        }
        None
    }

    /// Fault-tolerantly reads an `EpicLaunchTarget` from EGLv2 `cache/prod/account/*/library-cache.json`.
    pub fn read_v2_library_cache_target(app_id: &str) -> Option<EpicLaunchTarget> {
        let target_id = app_id.trim();
        if target_id.is_empty() {
            return None;
        }
        for root in Self::default_v2_data_roots() {
            if let Some(found) = Self::read_v2_library_cache_target_in_root(&root, target_id) {
                return Some(found);
            }
        }
        None
    }

    fn read_v2_library_cache_target_in_root(
        eglv2_dir: &Path,
        target_id: &str,
    ) -> Option<EpicLaunchTarget> {
        let account_cache_dir = eglv2_dir.join("cache").join("prod").join("account");
        let entries = fs::read_dir(&account_cache_dir).ok()?;
        for entry in entries.flatten() {
            let lib_cache_path = entry.path().join("library-cache.json");
            if !lib_cache_path.is_file() {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&lib_cache_path) else {
                continue;
            };
            let Ok(parsed) = serde_json::from_str::<EpicV2LibraryCacheFile>(&raw) else {
                continue;
            };
            for item in parsed.items {
                let Some(ids) = item.app_id else {
                    continue;
                };
                let Some(ns) = non_empty_trimmed(ids.namespace_id.as_deref()) else {
                    continue;
                };
                let Some(item_id) = non_empty_trimmed(ids.item_id.as_deref()) else {
                    continue;
                };
                let Some(app_name) = non_empty_trimmed(ids.app_name.as_deref()) else {
                    continue;
                };
                if app_name == target_id || item_id == target_id {
                    return Some(EpicLaunchTarget {
                        store_app_id: target_id.to_owned(),
                        namespace: ns,
                        catalog_item_id: item_id,
                        artifact_id: app_name,
                    });
                }
            }
        }
        None
    }

    /// Resolves `(namespace, catalog_item_id, artifact_id)` for an installed Epic game from
    /// EGLv2 `installations.jsonl`, legacy `.item` manifests, or `.egstore/*.mancpn`.
    pub fn resolve_installed_launch_target(
        &self,
        app_id: &str,
        install_path: Option<&Path>,
        custom_paths: &[PathBuf],
    ) -> Option<EpicLaunchTarget> {
        let mut sources = self.detect_libraries();
        sources.extend(custom_paths.iter().cloned());
        self.resolve_installed_launch_target_in_paths(app_id, install_path, &sources)
    }

    fn resolve_installed_launch_target_in_paths(
        &self,
        app_id: &str,
        install_path: Option<&Path>,
        sources: &[PathBuf],
    ) -> Option<EpicLaunchTarget> {
        let target_id = app_id.trim();
        if target_id.is_empty() {
            return None;
        }

        for jsonl_path in Self::v2_jsonl_candidates_in_sources(sources) {
            for entry in Self::parse_v2_installations_entries(&jsonl_path) {
                let matches_id =
                    entry.artifact_id == target_id || entry.item_id.as_deref() == Some(target_id);
                if !matches_id {
                    continue;
                }
                if let (Some(ns), Some(item_id)) = (entry.namespace, entry.item_id) {
                    return Some(EpicLaunchTarget {
                        store_app_id: target_id.to_owned(),
                        namespace: ns,
                        catalog_item_id: item_id,
                        artifact_id: entry.artifact_id,
                    });
                }
            }
        }

        for dir in sources {
            if !dir.is_dir() {
                continue;
            }
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|e| e.to_str()) != Some("item") {
                        continue;
                    }
                    let Ok(raw) = fs::read_to_string(&p) else {
                        continue;
                    };
                    let Ok(item) = serde_json::from_str::<EpicItemManifest>(&raw) else {
                        continue;
                    };
                    if item.app_name.as_deref() == Some(target_id)
                        || item.catalog_item_id.as_deref() == Some(target_id)
                    {
                        let ns = non_empty_trimmed(item.catalog_namespace.as_deref());
                        let cid = non_empty_trimmed(
                            item.main_game_catalog_item_id
                                .as_deref()
                                .or(item.catalog_item_id.as_deref()),
                        );
                        let art = non_empty_trimmed(item.app_name.as_deref());
                        if let (Some(ns), Some(cid), Some(art)) = (ns, cid, art) {
                            return Some(EpicLaunchTarget {
                                store_app_id: target_id.to_owned(),
                                namespace: ns,
                                catalog_item_id: cid,
                                artifact_id: art,
                            });
                        }
                    }
                }
            }
        }

        if let Some(path) = install_path {
            let egstore = path.join(".egstore");
            if let Ok(entries) = fs::read_dir(egstore) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|e| e.to_str()) != Some("mancpn") {
                        continue;
                    }
                    let Ok(raw) = fs::read_to_string(&p) else {
                        continue;
                    };
                    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
                        continue;
                    };
                    let ns =
                        non_empty_trimmed(val.get("CatalogNamespace").and_then(|v| v.as_str()));
                    let cid = non_empty_trimmed(val.get("CatalogItemId").and_then(|v| v.as_str()));
                    let art = non_empty_trimmed(val.get("AppName").and_then(|v| v.as_str()));
                    if let (Some(ns), Some(cid), Some(art)) = (ns, cid, art) {
                        if art == target_id || cid == target_id {
                            return Some(EpicLaunchTarget {
                                store_app_id: target_id.to_owned(),
                                namespace: ns,
                                catalog_item_id: cid,
                                artifact_id: art,
                            });
                        }
                    }
                }
            }
        }

        None
    }

    /// Looks up `(CatalogNamespace, CatalogItemId)` from local Epic `installations.jsonl`, `.item` manifests, or `.egstore`.
    pub fn read_item_catalog_ids(
        app_name: &str,
        install_path: Option<&Path>,
    ) -> Option<(Option<String>, Option<String>)> {
        let dirs = Self::default_manifest_dirs();
        for jsonl_path in Self::v2_jsonl_candidates_in_sources(&dirs) {
            for entry in Self::parse_v2_installations_entries(&jsonl_path) {
                if (entry.artifact_id == app_name || entry.item_id.as_deref() == Some(app_name))
                    && (entry.namespace.is_some() || entry.item_id.is_some())
                {
                    return Some((entry.namespace, entry.item_id));
                }
            }
        }

        for dir in dirs {
            if !dir.is_dir() {
                continue;
            }
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|e| e.to_str()) == Some("item") {
                        if let Ok(raw) = fs::read_to_string(&p) {
                            if let Ok(item) = serde_json::from_str::<EpicItemManifest>(&raw) {
                                if item.app_name.as_deref() == Some(app_name)
                                    || item.catalog_item_id.as_deref() == Some(app_name)
                                {
                                    let item_id =
                                        item.main_game_catalog_item_id.or(item.catalog_item_id);
                                    return Some((item.catalog_namespace, item_id));
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(path) = install_path {
            let egstore = path.join(".egstore");
            if let Ok(entries) = fs::read_dir(egstore) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|e| e.to_str()) == Some("mancpn") {
                        if let Ok(raw) = fs::read_to_string(&p) {
                            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                                let ns = val
                                    .get("CatalogNamespace")
                                    .and_then(|v| v.as_str())
                                    .map(ToOwned::to_owned);
                                let cid = val
                                    .get("CatalogItemId")
                                    .and_then(|v| v.as_str())
                                    .map(ToOwned::to_owned);
                                if ns.is_some() || cid.is_some() {
                                    return Some((ns, cid));
                                }
                            }
                        }
                    }
                }
            }
        }
        None
    }

    fn parse_item_file(path: &Path) -> Option<GameEntry> {
        let raw = fs::read_to_string(path).ok()?;
        let item: EpicItemManifest = serde_json::from_str(&raw).ok()?;
        let install_loc = item.install_location?;
        let install_path = PathBuf::from(&install_loc);
        if !install_path.is_dir() {
            return None;
        }

        let app_id = item.app_name?;
        let title = item.display_name.unwrap_or_else(|| app_id.clone());
        let dir_name = install_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&app_id)
            .to_owned();
        let executable_rel_path = item
            .launch_executable
            .filter(|s| !s.is_empty())
            .map(|s| s.replace('\\', "/"))
            .or_else(|| find_candidate_executable(&install_path));
        let size_bytes = item
            .install_size
            .filter(|&s| s > 0)
            .unwrap_or_else(|| calculate_dir_size(&install_path));

        Some(GameEntry {
            title,
            store: StoreKind::Epic,
            store_app_id: app_id,
            build_version: item
                .app_version_string
                .unwrap_or_else(|| "unknown".to_owned()),
            install_path,
            install_dir_name: dir_name,
            executable_rel_path,
            size_bytes,
            platform: Platform::current(),
        })
    }

    fn parse_launcher_installed(path: &Path) -> Vec<GameEntry> {
        let Ok(raw) = fs::read_to_string(path) else {
            return Vec::new();
        };
        let Ok(parsed) = serde_json::from_str::<LauncherInstalledFile>(&raw) else {
            return Vec::new();
        };

        parsed
            .installation_list
            .into_iter()
            .filter_map(|entry| {
                let install_path = PathBuf::from(&entry.install_location);
                if !install_path.is_dir() {
                    return None;
                }
                let dir_name = install_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&entry.app_name)
                    .to_owned();
                Some(GameEntry {
                    title: dir_name.clone(),
                    store: StoreKind::Epic,
                    store_app_id: entry.app_name,
                    build_version: entry.app_version.unwrap_or_else(|| "unknown".to_owned()),
                    executable_rel_path: find_candidate_executable(&install_path),
                    size_bytes: calculate_dir_size(&install_path),
                    install_path,
                    install_dir_name: dir_name,
                    platform: Platform::current(),
                })
            })
            .collect()
    }

    fn scan_egstore_dir(game_dir: &Path) -> Option<GameEntry> {
        let egstore = game_dir.join(".egstore");
        if !egstore.is_dir() {
            return None;
        }
        let entries = fs::read_dir(&egstore).ok()?;
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("mancpn") {
                if let Ok(raw) = fs::read_to_string(&p) {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                        let app_name = val
                            .get("AppName")
                            .and_then(|v| v.as_str())
                            .unwrap_or("epic-game")
                            .to_owned();
                        let dir_name = game_dir
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(&app_name)
                            .to_owned();
                        return Some(GameEntry {
                            title: dir_name.clone(),
                            store: StoreKind::Epic,
                            store_app_id: app_name,
                            build_version: "unknown".to_owned(),
                            install_path: game_dir.to_path_buf(),
                            install_dir_name: dir_name,
                            executable_rel_path: find_candidate_executable(game_dir),
                            size_bytes: calculate_dir_size(game_dir),
                            platform: Platform::current(),
                        });
                    }
                }
            }
        }
        None
    }
    fn is_valid_epic_identifier(value: &str) -> bool {
        !value.is_empty()
            && value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
    }

    fn build_epic_launch_uri(ns: &str, item_id: &str, artifact_id: &str) -> Option<String> {
        if Self::is_valid_epic_identifier(ns)
            && Self::is_valid_epic_identifier(item_id)
            && Self::is_valid_epic_identifier(artifact_id)
        {
            Some(format!(
                "com.epicgames.launcher://apps/{ns}%3A{item_id}%3A{artifact_id}?action=launch&silent=true"
            ))
        } else {
            None
        }
    }

    /// Reads the latest known metadata for `artifact_id` across ALL lines of `installations.jsonl`,
    /// including previously tombstoned (`deleted: true`) or incomplete entries.
    fn read_v2_historical_metadata(jsonl_path: &Path, artifact_id: &str) -> EpicResolvedMetadata {
        let mut out = EpicResolvedMetadata::default();
        let Ok(raw) = fs::read_to_string(jsonl_path) else {
            return out;
        };
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(parsed) = serde_json::from_str::<EpicV2InstallationLine>(trimmed) else {
                continue;
            };
            let matches_artifact = parsed.artifact_id.as_deref() == Some(artifact_id)
                || parsed.item_id.as_deref() == Some(artifact_id);
            if !matches_artifact {
                continue;
            }
            if let Some(ns) = non_empty_trimmed(parsed.namespace.as_deref()) {
                out.namespace = Some(ns);
            }
            if let Some(cid) = non_empty_trimmed(parsed.item_id.as_deref()) {
                out.item_id = Some(cid);
            }
            if let Some(ver) = parsed
                .version
                .as_ref()
                .or(parsed.pending_version.as_ref())
                .and_then(|v| v.as_str())
                .and_then(|s| non_empty_trimmed(Some(s)))
            {
                out.version = Some(ver);
            }
            if let Some(exe) = non_empty_trimmed(parsed.launch_executable.as_deref()) {
                out.launch_executable = Some(exe.replace('\\', "/"));
            }
            if let Some(cmd) = non_empty_trimmed(parsed.launch_command.as_deref()) {
                out.launch_command = Some(cmd);
            }
            if let Some(inst_id) = non_empty_trimmed(parsed.installation_id.as_deref()) {
                out.installation_id = Some(inst_id);
            }
        }
        out
    }

    fn read_item_metadata_in_dir(
        dir: &Path,
        artifact_id: &str,
    ) -> Option<(EpicResolvedMetadata, Option<PathBuf>)> {
        let entries = fs::read_dir(dir).ok()?;
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("item") {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&p) else {
                continue;
            };
            let Ok(item) = serde_json::from_str::<EpicItemManifest>(&raw) else {
                continue;
            };
            if item.app_name.as_deref() == Some(artifact_id)
                || item.catalog_item_id.as_deref() == Some(artifact_id)
            {
                let meta = EpicResolvedMetadata {
                    namespace: non_empty_trimmed(item.catalog_namespace.as_deref()),
                    item_id: non_empty_trimmed(
                        item.main_game_catalog_item_id
                            .as_deref()
                            .or(item.catalog_item_id.as_deref()),
                    ),
                    version: non_empty_trimmed(item.app_version_string.as_deref()),
                    launch_executable: non_empty_trimmed(item.launch_executable.as_deref())
                        .map(|s| s.replace('\\', "/")),
                    launch_command: non_empty_trimmed(item.launch_command.as_deref()),
                    installation_id: non_empty_trimmed(item.installation_guid.as_deref()),
                };
                return Some((meta, Some(p)));
            }
        }
        None
    }

    fn read_egstore_mancpn_ids(install_dir: &Path, artifact_id: &str) -> Option<(String, String)> {
        let egstore = install_dir.join(".egstore");
        let entries = fs::read_dir(&egstore).ok()?;
        let mut fallback: Option<(String, String)> = None;
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("mancpn") {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&p) else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
                continue;
            };
            let ns = non_empty_trimmed(val.get("CatalogNamespace").and_then(|v| v.as_str()));
            let cid = non_empty_trimmed(val.get("CatalogItemId").and_then(|v| v.as_str()));
            let art = non_empty_trimmed(val.get("AppName").and_then(|v| v.as_str()));
            if let (Some(ns), Some(cid)) = (ns, cid) {
                if art.as_deref() == Some(artifact_id) || cid == artifact_id {
                    return Some((ns, cid));
                }
                if fallback.is_none() {
                    fallback = Some((ns, cid));
                }
            }
        }
        fallback
    }

    fn find_existing_egstore_manifest(install_dir: &Path) -> Option<(String, PathBuf)> {
        let egstore = install_dir.join(".egstore");
        let entries = fs::read_dir(&egstore).ok()?;
        let mut manifests: Vec<(String, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) != Some("manifest") {
                    return None;
                }
                let meta = fs::symlink_metadata(&p).ok()?;
                if meta.file_type().is_symlink() || !meta.is_file() {
                    return None;
                }
                let stem = p.file_stem()?.to_str()?.trim();
                if stem.is_empty() {
                    return None;
                }
                Some((stem.to_owned(), p))
            })
            .collect();
        manifests.sort_by(|a, b| a.0.cmp(&b.0));
        manifests.into_iter().next()
    }

    fn is_jsonl_header_line(line: &str) -> bool {
        let Ok(val) = serde_json::from_str::<serde_json::Value>(line) else {
            return false;
        };
        let Some(obj) = val.as_object() else {
            return false;
        };
        obj.contains_key("version")
            && obj.contains_key("entries")
            && !obj.contains_key("installationId")
    }

    fn sync_eglv2_installations_jsonl(
        v2_root: &Path,
        params: &EpicRegistrationParams<'_>,
    ) -> Result<Option<String>> {
        let clean_target = params.clean_target;
        let artifact_id = params.artifact_id;
        let ns = params.namespace;
        let item_id = params.item_id;
        let version = params.version;
        let launch_executable = params.launch_executable;
        let launch_command = params.launch_command;
        let platform = params.platform;
        if !v2_root.is_dir() {
            return Ok(None);
        }
        let jsonl_path = v2_root.join("installations.jsonl");
        match fs::symlink_metadata(&jsonl_path) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(ColdShelfError::InvalidPath(format!(
                    "refusing to overwrite symbolic link '{}'",
                    jsonl_path.display()
                )));
            }
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err.into()),
        }

        let mut data_lines: Vec<String> = Vec::new();
        if jsonl_path.is_file() {
            let raw = fs::read_to_string(&jsonl_path)?;
            for (idx, line) in raw.lines().enumerate() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if idx == 0 && Self::is_jsonl_header_line(trimmed) {
                    continue;
                }
                data_lines.push(trimmed.to_owned());
            }
        }

        let mut used_ids: HashSet<String> = HashSet::new();
        let mut active_by_id: HashMap<String, (String, String)> = HashMap::new();
        let mut active_order: Vec<String> = Vec::new();
        for line in &data_lines {
            let Ok(parsed) = serde_json::from_str::<EpicV2InstallationLine>(line) else {
                continue;
            };
            let Some(inst_id) = non_empty_trimmed(parsed.installation_id.as_deref()) else {
                continue;
            };
            used_ids.insert(inst_id.clone());
            let is_deleted = parsed.deleted == Some(true) || parsed.removed == Some(true);
            if is_deleted {
                active_by_id.remove(&inst_id);
                continue;
            }
            if let Some(art) = non_empty_trimmed(parsed.artifact_id.as_deref()) {
                if !active_by_id.contains_key(&inst_id) {
                    active_order.push(inst_id.clone());
                }
                let iid = non_empty_trimmed(parsed.item_id.as_deref()).unwrap_or_default();
                active_by_id.insert(inst_id, (art, iid));
            }
        }

        let installation_id = match Self::find_existing_egstore_manifest(clean_target) {
            Some((existing_stem, existing_manifest_path)) => {
                if !used_ids.contains(&existing_stem) {
                    existing_stem
                } else {
                    let fresh = Uuid::new_v4().simple().to_string().to_uppercase();
                    let bytes = fs::read(&existing_manifest_path)?;
                    let dest_manifest = clean_target
                        .join(".egstore")
                        .join(format!("{fresh}.manifest"));
                    write_file_atomic_no_symlink(&dest_manifest, &bytes)?;
                    fresh
                }
            }
            None => Uuid::new_v4().simple().to_string().to_uppercase(),
        };

        let written_at = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
        for old_id in active_order {
            if let Some((art, iid)) = active_by_id.get(&old_id) {
                if art == artifact_id || iid == item_id {
                    let tombstone = serde_json::json!({
                        "installationId": old_id,
                        "deleted": true,
                        "writtenAt": written_at,
                    });
                    data_lines.push(tombstone.to_string());
                }
            }
        }

        let platform_str = match platform {
            Platform::Windows => "Windows",
            Platform::Linux => {
                if cfg!(target_os = "macos") {
                    "Mac"
                } else {
                    "Linux"
                }
            }
        };
        let new_entry = serde_json::json!({
            "installationId": installation_id,
            "complete": true,
            "dir": clean_target.to_string_lossy(),
            "platform": platform_str,
            "namespace": ns,
            "itemId": item_id,
            "artifactId": artifact_id,
            "version": version,
            "tags": [""],
            "sidecar": { "revision": 0 },
            "launchCommand": launch_command,
            "launchExecutable": launch_executable,
            "writtenAt": written_at,
        });
        data_lines.push(new_entry.to_string());

        let header = serde_json::json!({
            "version": 1,
            "writtenAt": written_at,
            "entries": data_lines.len(),
        })
        .to_string();

        let mut output = String::with_capacity(header.len() + data_lines.len() * 256);
        output.push_str(&header);
        output.push('\n');
        for line in &data_lines {
            output.push_str(line);
            output.push('\n');
        }
        write_file_atomic_no_symlink(&jsonl_path, output.as_bytes())?;
        Ok(Some(installation_id))
    }

    fn sync_legacy_item_manifest(
        manifest_dir: &Path,
        snapshot_item_path: Option<&Path>,
        manifest: &ArchiveManifest,
        installation_id: &str,
        params: &EpicRegistrationParams<'_>,
    ) -> Result<()> {
        let clean_target = params.clean_target;
        let artifact_id = params.artifact_id;
        let ns = params.namespace;
        let item_id = params.item_id;
        let version = params.version;
        let launch_executable = params.launch_executable;
        let launch_command = params.launch_command;
        let mut obj = snapshot_item_path
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();

        let install_loc = clean_target.to_string_lossy().into_owned();
        let manifest_loc = clean_target.join(".egstore").to_string_lossy().into_owned();

        obj.insert("FormatVersion".to_owned(), serde_json::json!(0));
        obj.insert("bIsIncompleteInstall".to_owned(), serde_json::json!(false));
        obj.insert("bNeedsValidation".to_owned(), serde_json::json!(false));
        obj.insert("bIsApplication".to_owned(), serde_json::json!(true));
        obj.insert("bIsExecutable".to_owned(), serde_json::json!(true));
        obj.insert("AppName".to_owned(), serde_json::json!(artifact_id));
        obj.insert("DisplayName".to_owned(), serde_json::json!(manifest.game.title));
        obj.insert("InstallLocation".to_owned(), serde_json::json!(install_loc));
        obj.insert("ManifestLocation".to_owned(), serde_json::json!(manifest_loc));
        obj.insert("AppVersionString".to_owned(), serde_json::json!(version));
        obj.insert("LaunchExecutable".to_owned(), serde_json::json!(launch_executable));
        obj.insert("LaunchCommand".to_owned(), serde_json::json!(launch_command));
        obj.insert("CatalogNamespace".to_owned(), serde_json::json!(ns));
        obj.insert("CatalogItemId".to_owned(), serde_json::json!(item_id));
        obj.insert("MainGameAppName".to_owned(), serde_json::json!(artifact_id));
        obj.insert("MainGameCatalogNamespace".to_owned(), serde_json::json!(ns));
        obj.insert("MainGameCatalogItemId".to_owned(), serde_json::json!(item_id));
        obj.insert("InstallationGuid".to_owned(), serde_json::json!(installation_id));
        obj.insert(
            "InstallSize".to_owned(),
            serde_json::json!(manifest.archive.original_size_bytes),
        );

        let dest = manifest_dir.join(format!("{installation_id}.item"));
        let serialized = serde_json::to_string_pretty(&serde_json::Value::Object(obj))?;
        write_file_atomic_no_symlink(&dest, serialized.as_bytes())
    }

    fn sync_launcher_installed_dat(
        dat_path: &Path,
        clean_target: &Path,
        artifact_id: &str,
        ns: &str,
        item_id: &str,
        version: &str,
    ) -> Result<()> {
        let mut root_obj = if dat_path.is_file() {
            fs::read_to_string(dat_path)
                .ok()
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default()
        } else {
            serde_json::Map::new()
        };

        let mut list = root_obj
            .get("InstallationList")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        list.retain(|entry| {
            entry.get("AppName").and_then(|v| v.as_str()) != Some(artifact_id)
        });
        list.push(serde_json::json!({
            "InstallLocation": clean_target.to_string_lossy(),
            "NamespaceId": ns,
            "ItemId": item_id,
            "ArtifactId": artifact_id,
            "AppVersion": version,
            "AppName": artifact_id,
        }));
        root_obj.insert("InstallationList".to_owned(), serde_json::Value::Array(list));

        let serialized = serde_json::to_string_pretty(&serde_json::Value::Object(root_obj))?;
        write_file_atomic_no_symlink(dat_path, serialized.as_bytes())
    }

    pub(crate) fn register_restored_game_with_roots(
        &self,
        target_dir: &Path,
        manifest: &ArchiveManifest,
        snapshot_dir: Option<&Path>,
        v2_roots: &[PathBuf],
        v1_manifest_dirs: &[PathBuf],
        v1_launcher_installed_paths: &[PathBuf],
    ) -> Result<RestorePostAction> {
        let clean_target = clean_store_install_path(target_dir);
        let artifact_id = non_empty_trimmed(
            manifest
                .store_manifest
                .metadata
                .get("app_name")
                .map(String::as_str),
        )
        .unwrap_or_else(|| manifest.game.store_app_id.trim().to_owned());

        let snapshot_item = snapshot_dir.and_then(|d| Self::read_item_metadata_in_dir(d, &artifact_id));
        let mancpn_ids = Self::read_egstore_mancpn_ids(&clean_target, &artifact_id);

        let mut v2_history = EpicResolvedMetadata::default();
        let mut v2_lib_target: Option<EpicLaunchTarget> = None;
        for root in v2_roots {
            let jsonl = root.join("installations.jsonl");
            if jsonl.is_file() {
                let hist = Self::read_v2_historical_metadata(&jsonl, &artifact_id);
                if hist.namespace.is_some() {
                    v2_history.namespace = hist.namespace;
                }
                if hist.item_id.is_some() {
                    v2_history.item_id = hist.item_id;
                }
                if hist.version.is_some() {
                    v2_history.version = hist.version;
                }
                if hist.launch_executable.is_some() {
                    v2_history.launch_executable = hist.launch_executable;
                }
                if hist.launch_command.is_some() {
                    v2_history.launch_command = hist.launch_command;
                }
            }
            if v2_lib_target.is_none() {
                v2_lib_target = Self::read_v2_library_cache_target_in_root(root, &artifact_id);
            }
        }

        let mut v1_item_meta: Option<EpicResolvedMetadata> = None;
        for dir in v1_manifest_dirs {
            if let Some((meta, _)) = Self::read_item_metadata_in_dir(dir, &artifact_id) {
                v1_item_meta = Some(meta);
                break;
            }
        }

        let meta_ns = non_empty_trimmed(
            manifest
                .store_manifest
                .metadata
                .get("namespace")
                .map(String::as_str),
        );
        let meta_cid = non_empty_trimmed(
            manifest
                .store_manifest
                .metadata
                .get("catalog_item_id")
                .map(String::as_str),
        );

        let namespace = meta_ns
            .or_else(|| {
                snapshot_item
                    .as_ref()
                    .and_then(|(m, _)| m.namespace.clone())
            })
            .or_else(|| mancpn_ids.as_ref().map(|(ns, _)| ns.clone()))
            .or_else(|| v2_history.namespace.clone())
            .or_else(|| v2_lib_target.as_ref().map(|t| t.namespace.clone()))
            .or_else(|| v1_item_meta.as_ref().and_then(|m| m.namespace.clone()));

        let item_id = meta_cid
            .or_else(|| {
                snapshot_item
                    .as_ref()
                    .and_then(|(m, _)| m.item_id.clone())
            })
            .or_else(|| mancpn_ids.as_ref().map(|(_, cid)| cid.clone()))
            .or_else(|| v2_history.item_id.clone())
            .or_else(|| v2_lib_target.as_ref().map(|t| t.catalog_item_id.clone()))
            .or_else(|| v1_item_meta.as_ref().and_then(|m| m.item_id.clone()));

        let non_unknown = |raw: Option<&str>| -> Option<String> {
            non_empty_trimmed(raw).filter(|v| !v.eq_ignore_ascii_case("unknown"))
        };
        let version = non_unknown(
            manifest
                .store_manifest
                .metadata
                .get("build_version")
                .map(String::as_str),
        )
        .or_else(|| non_unknown(Some(manifest.game.build_version.as_str())))
        .or_else(|| v2_history.version.clone())
        .or_else(|| {
            snapshot_item
                .as_ref()
                .and_then(|(m, _)| m.version.clone())
        })
        .or_else(|| v1_item_meta.as_ref().and_then(|m| m.version.clone()))
        .unwrap_or_else(|| "unknown".to_owned());

        let launch_executable = non_empty_trimmed(
            manifest
                .store_manifest
                .metadata
                .get("launch_executable")
                .map(String::as_str),
        )
        .or_else(|| {
            snapshot_item
                .as_ref()
                .and_then(|(m, _)| m.launch_executable.clone())
        })
        .or_else(|| v2_history.launch_executable.clone())
        .or_else(|| non_empty_trimmed(manifest.game.executable_rel_path.as_deref()))
        .or_else(|| {
            v1_item_meta
                .as_ref()
                .and_then(|m| m.launch_executable.clone())
        })
        .or_else(|| find_candidate_executable(&clean_target))
        .unwrap_or_default();

        let launch_command = non_empty_trimmed(
            manifest
                .store_manifest
                .metadata
                .get("launch_command")
                .map(String::as_str),
        )
        .or_else(|| {
            snapshot_item
                .as_ref()
                .and_then(|(m, _)| m.launch_command.clone())
        })
        .or_else(|| v2_history.launch_command.clone())
        .or_else(|| v1_item_meta.as_ref().and_then(|m| m.launch_command.clone()))
        .unwrap_or_default();

        let (Some(ns), Some(cid)) = (
            namespace.filter(|s| Self::is_valid_epic_identifier(s)),
            item_id.filter(|s| Self::is_valid_epic_identifier(s)),
        ) else {
            return Ok(RestorePostAction {
                message: format!(
                    "Epic game '{}' restored at {}. Start the Epic Games install to the same directory and resume/verify to reuse these files without re-downloading.",
                    manifest.game.title,
                    clean_target.display()
                ),
                launch_uri: None,
                registration_status: StoreRegistrationStatus::ManualActionRequired,
                requires_launcher_restart: false,
            });
        };

        if !Self::is_valid_epic_identifier(&artifact_id) {
            return Ok(RestorePostAction {
                message: format!(
                    "Epic game '{}' restored at {}. Start the Epic Games install to the same directory and resume/verify to reuse these files without re-downloading.",
                    manifest.game.title,
                    clean_target.display()
                ),
                launch_uri: None,
                registration_status: StoreRegistrationStatus::ManualActionRequired,
                requires_launcher_restart: false,
            });
        }

        let launch_uri = Self::build_epic_launch_uri(&ns, &cid, &artifact_id);
        let reg_params = EpicRegistrationParams {
            clean_target: &clean_target,
            artifact_id: &artifact_id,
            namespace: &ns,
            item_id: &cid,
            version: &version,
            launch_executable: &launch_executable,
            launch_command: &launch_command,
            platform: manifest.game.platform,
        };
        let mut registered_any = false;
        let mut permission_denied = false;
        let mut chosen_install_id: Option<String> = None;

        for v2_root in v2_roots {
            if !v2_root.is_dir() {
                continue;
            }
            match Self::sync_eglv2_installations_jsonl(v2_root, &reg_params) {
                Ok(Some(id)) => {
                    registered_any = true;
                    if chosen_install_id.is_none() {
                        chosen_install_id = Some(id);
                    }
                }
                Ok(None) => {}
                Err(ColdShelfError::Io(err)) if err.kind() == io::ErrorKind::PermissionDenied => {
                    permission_denied = true;
                }
                Err(err) => return Err(err),
            }
        }

        let v1_install_id = chosen_install_id.unwrap_or_else(|| {
            Self::find_existing_egstore_manifest(&clean_target)
                .map(|(stem, _)| stem)
                .unwrap_or_else(|| Uuid::new_v4().simple().to_string().to_uppercase())
        });
        let snapshot_item_path = snapshot_item.as_ref().and_then(|(_, p)| p.as_deref());

        for dir in v1_manifest_dirs {
            if !dir.is_dir() {
                continue;
            }
            match Self::sync_legacy_item_manifest(
                dir,
                snapshot_item_path,
                manifest,
                &v1_install_id,
                &reg_params,
            ) {
                Ok(()) => registered_any = true,
                Err(ColdShelfError::Io(err)) if err.kind() == io::ErrorKind::PermissionDenied => {
                    permission_denied = true;
                }
                Err(err) => return Err(err),
            }
        }

        for dat_path in v1_launcher_installed_paths {
            let can_write_dat = dat_path.is_file()
                || dat_path.parent().is_some_and(|parent| parent.is_dir());
            if !can_write_dat {
                continue;
            }
            match Self::sync_launcher_installed_dat(
                dat_path,
                &clean_target,
                &artifact_id,
                &ns,
                &cid,
                &version,
            ) {
                Ok(()) => registered_any = true,
                Err(ColdShelfError::Io(err)) if err.kind() == io::ErrorKind::PermissionDenied => {
                    permission_denied = true;
                }
                Err(err) => return Err(err),
            }
        }

        if registered_any {
            Ok(RestorePostAction {
                message: format!(
                    "Registered Epic Games title '{}' at {}. Restart Epic Games Launcher if it is currently running so it appears ready to play.",
                    manifest.game.title,
                    clean_target.display()
                ),
                launch_uri,
                registration_status: StoreRegistrationStatus::Registered,
                requires_launcher_restart: true,
            })
        } else if permission_denied {
            Ok(RestorePostAction {
                message: format!(
                    "Epic game '{}' restored at {}, but updating Epic Games Launcher metadata requires administrator permission.",
                    manifest.game.title,
                    clean_target.display()
                ),
                launch_uri,
                registration_status: StoreRegistrationStatus::RequiresElevation,
                requires_launcher_restart: false,
            })
        } else {
            Ok(RestorePostAction {
                message: format!(
                    "Epic game '{}' restored at {}. Start the Epic Games install to the same directory and resume/verify to reuse these files without re-downloading.",
                    manifest.game.title,
                    clean_target.display()
                ),
                launch_uri,
                registration_status: StoreRegistrationStatus::ManualActionRequired,
                requires_launcher_restart: false,
            })
        }
    }

    /// Scans only the provided Epic manifest/game paths (without host auto-discovery).
    pub fn scan_paths_only(&self, paths: &[PathBuf]) -> Vec<GameEntry> {
        let mut sources = Vec::new();
        let mut seen_sources = HashSet::new();
        for p in paths {
            if p.exists() && seen_sources.insert(p.clone()) {
                sources.push(p.clone());
            }
        }

        let mut games = Vec::new();
        let mut seen_ids = BTreeSet::new();

        for src in sources {
            if src.is_file() {
                let file_name = src.file_name().and_then(|n| n.to_str());
                if file_name == Some("installations.jsonl") {
                    for game in Self::parse_v2_installations_jsonl(&src) {
                        if seen_ids.insert(game.store_app_id.clone()) {
                            games.push(game);
                        }
                    }
                } else if file_name == Some("LauncherInstalled.dat") {
                    for game in Self::parse_launcher_installed(&src) {
                        if seen_ids.insert(game.store_app_id.clone()) {
                            games.push(game);
                        }
                    }
                } else if src.extension().and_then(|e| e.to_str()) == Some("item") {
                    if let Some(game) = Self::parse_item_file(&src) {
                        if seen_ids.insert(game.store_app_id.clone()) {
                            games.push(game);
                        }
                    }
                }
                continue;
            }

            let v2_jsonl = src.join("installations.jsonl");
            if v2_jsonl.is_file() {
                for game in Self::parse_v2_installations_jsonl(&v2_jsonl) {
                    if seen_ids.insert(game.store_app_id.clone()) {
                        games.push(game);
                    }
                }
            }

            if let Some(direct) = Self::scan_egstore_dir(&src) {
                if seen_ids.insert(direct.store_app_id.clone()) {
                    games.push(direct);
                }
                continue;
            }

            let Ok(entries) = fs::read_dir(&src) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("item") {
                    if let Some(game) = Self::parse_item_file(&p) {
                        if seen_ids.insert(game.store_app_id.clone()) {
                            games.push(game);
                        }
                    }
                } else if p.is_dir() {
                    if let Some(game) = Self::scan_egstore_dir(&p) {
                        if seen_ids.insert(game.store_app_id.clone()) {
                            games.push(game);
                        }
                    }
                }
            }
        }

        games.sort_by(|a, b| a.title.cmp(&b.title));
        games
    }
}

impl StoreAdapter for EpicAdapter {
    fn store_kind(&self) -> StoreKind {
        StoreKind::Epic
    }

    fn detect_libraries(&self) -> Vec<PathBuf> {
        Self::default_manifest_dirs()
            .into_iter()
            .filter(|p| p.exists())
            .collect()
    }

    fn scan_games(&self, custom_paths: &[PathBuf]) -> Result<Vec<GameEntry>> {
        let mut sources = self.detect_libraries();
        sources.extend(custom_paths.iter().cloned());
        Ok(self.scan_paths_only(&sources))
    }

    fn prepare_snapshot(&self, game: &GameEntry) -> Result<StoreManifestRef> {
        let mut metadata = BTreeMap::new();
        metadata.insert("app_name".to_owned(), game.store_app_id.clone());
        metadata.insert("build_version".to_owned(), game.build_version.clone());

        let mut namespace: Option<String> = None;
        let mut catalog_item_id: Option<String> = None;
        let mut launch_executable: Option<String> = game.executable_rel_path.clone();
        let mut launch_command: Option<String> = None;
        let mut installation_id: Option<String> = None;

        if let Some(target) = self
            .resolve_installed_launch_target(&game.store_app_id, Some(&game.install_path), &[])
            .or_else(|| Self::read_v2_library_cache_target(&game.store_app_id))
        {
            namespace = Some(target.namespace);
            catalog_item_id = Some(target.catalog_item_id);
        } else if let Some((ns, cid)) =
            Self::read_item_catalog_ids(&game.store_app_id, Some(&game.install_path))
        {
            namespace = ns;
            catalog_item_id = cid;
        }

        for v2_root in Self::default_v2_data_roots() {
            let jsonl = v2_root.join("installations.jsonl");
            if !jsonl.is_file() {
                continue;
            }
            for entry in Self::parse_v2_installations_entries(&jsonl) {
                if entry.artifact_id == game.store_app_id
                    || entry.item_id.as_deref() == Some(game.store_app_id.as_str())
                {
                    if namespace.is_none() {
                        namespace = entry.namespace;
                    }
                    if catalog_item_id.is_none() {
                        catalog_item_id = entry.item_id;
                    }
                    if let Some(exe) = entry.launch_executable {
                        launch_executable = Some(exe);
                    }
                    if entry.launch_command.is_some() {
                        launch_command = entry.launch_command;
                    }
                    installation_id = Some(entry.installation_id);
                    break;
                }
            }
        }

        let mut snapshot_files = Vec::new();
        for dir in Self::legacy_manifest_dirs() {
            if let Some((item_meta, Some(item_path))) =
                Self::read_item_metadata_in_dir(&dir, &game.store_app_id)
            {
                if namespace.is_none() {
                    namespace = item_meta.namespace;
                }
                if catalog_item_id.is_none() {
                    catalog_item_id = item_meta.item_id;
                }
                if launch_executable.is_none() {
                    launch_executable = item_meta.launch_executable;
                }
                if launch_command.is_none() {
                    launch_command = item_meta.launch_command;
                }
                if installation_id.is_none() {
                    installation_id = item_meta.installation_id;
                }
                if let Some(fname) = item_path.file_name().and_then(|n| n.to_str()) {
                    snapshot_files.push(fname.to_owned());
                }
                break;
            }
        }

        if let Some(ns) = non_empty_trimmed(namespace.as_deref()) {
            metadata.insert("namespace".to_owned(), ns);
        }
        if let Some(cid) = non_empty_trimmed(catalog_item_id.as_deref()) {
            metadata.insert("catalog_item_id".to_owned(), cid);
        }
        if let Some(exe) = non_empty_trimmed(launch_executable.as_deref()) {
            metadata.insert("launch_executable".to_owned(), exe);
        }
        if let Some(cmd) = non_empty_trimmed(launch_command.as_deref()) {
            metadata.insert("launch_command".to_owned(), cmd);
        }
        if let Some(inst_id) = non_empty_trimmed(installation_id.as_deref()) {
            metadata.insert("installation_id".to_owned(), inst_id);
        }

        Ok(StoreManifestRef {
            format: StoreManifestFormat::EpicItem,
            snapshot_files,
            metadata,
        })
    }

    fn register_restored_game(
        &self,
        target_dir: &Path,
        manifest: &ArchiveManifest,
        snapshot_dir: Option<&Path>,
    ) -> Result<RestorePostAction> {
        let v2_roots = Self::default_v2_data_roots();
        let v1_manifest_dirs = Self::legacy_manifest_dirs();
        let v1_launcher_installed = Self::legacy_launcher_installed_paths();
        self.register_restored_game_with_roots(
            target_dir,
            manifest,
            snapshot_dir,
            &v2_roots,
            &v1_manifest_dirs,
            &v1_launcher_installed,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn parses_v2_installations_jsonl_with_last_line_wins_and_cache_enrichment() {
        let tmp = tempdir().unwrap();
        let v2_root = tmp.path().join("com.epicgames.eglv2");
        let games_root = tmp.path().join("Games");
        let astro_dir = games_root.join("AstroDuel2");
        let twd_dir = games_root.join("TWDTTDS");
        let twentyxx_dir = games_root.join("TwentyXX");
        let pending_dir = games_root.join("PendingOnly");
        let deleted_dir = games_root.join("DeletedGame");
        for dir in [
            &astro_dir,
            &twd_dir,
            &twentyxx_dir,
            &pending_dir,
            &deleted_dir,
        ] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(astro_dir.join("AstroDuel2_EOS.exe"), b"MZ").unwrap();
        fs::write(twd_dir.join("WDC.exe"), b"MZ").unwrap();
        fs::write(twentyxx_dir.join("20XX.exe"), b"MZ").unwrap();
        fs::write(pending_dir.join("Pending.exe"), b"MZ").unwrap();
        fs::write(deleted_dir.join("Deleted.exe"), b"MZ").unwrap();

        fs::create_dir_all(v2_root.join("cache/prod/account/acc1")).unwrap();
        fs::write(
            v2_root.join("cache/prod/catalog-cache.json"),
            serde_json::json!({
                "items": {
                    "item-astro": { "item": { "title": "Astro Duel 2" } },
                    "item-twd": { "item": { "title": "TWD The Telltale Definitive Series" } }
                }
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            v2_root.join("cache/prod/account/acc1/library-cache.json"),
            serde_json::json!({
                "items": [
                    {
                        "appId": {
                            "namespaceId": "ns-20xx",
                            "itemId": "item-20xx",
                            "appName": "Quail"
                        },
                        "title": "20XX"
                    }
                ]
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            v2_root.join("cache/disk-size-cache.json"),
            r#"{"entries":[{"app_id":{"namespaceId":"ns-twd","itemId":"item-twd","appName":"Cuckoo"},"bytes":50460476359.0},{"app_id":{"namespaceId":"ns-20xx","itemId":"item-20xx","appName":"Quail"},"bytes":1663566884.0}]}"#,
        )
        .unwrap();

        let missing_dir = games_root.join("MissingOnDisk");
        let lines = vec![
            r#"{"version":1,"writtenAt":"2026-12-03T16:37:31Z","entries":5}"#.to_owned(),
            String::new(),
            "{bad-json-line".to_owned(),
            serde_json::json!({
                "installationId": "id-astro",
                "complete": true,
                "dir": astro_dir,
                "namespace": "ns-astro",
                "itemId": "item-astro",
                "artifactId": "art-astro",
                "version": "73",
                "launchExecutable": "AstroDuel2_EOS.exe"
            })
            .to_string(),
            serde_json::json!({
                "installationId": "id-twd",
                "complete": true,
                "dir": twd_dir,
                "namespace": "ns-twd",
                "itemId": "item-twd",
                "artifactId": "Cuckoo",
                "version": "Season 106-RC",
                "launchExecutable": "WDC.exe"
            })
            .to_string(),
            serde_json::json!({
                "installationId": "id-20xx",
                "complete": false,
                "dir": twentyxx_dir,
                "namespace": "ns-20xx",
                "itemId": "item-20xx",
                "artifactId": "Quail",
                "pendingVersion": "1.42.13rc1",
                "launchExecutable": "20XX.exe"
            })
            .to_string(),
            serde_json::json!({
                "installationId": "id-20xx",
                "complete": true,
                "dir": twentyxx_dir,
                "namespace": "ns-20xx",
                "itemId": "item-20xx",
                "artifactId": "Quail",
                "version": "1.42.13rc1",
                "launchExecutable": "20XX.exe"
            })
            .to_string(),
            serde_json::json!({
                "installationId": "id-pending",
                "complete": false,
                "dir": pending_dir,
                "namespace": "ns-pending",
                "itemId": "item-pending",
                "artifactId": "PendingApp",
                "launchExecutable": "Pending.exe"
            })
            .to_string(),
            serde_json::json!({
                "installationId": "id-deleted",
                "complete": true,
                "dir": deleted_dir,
                "namespace": "ns-deleted",
                "itemId": "item-deleted",
                "artifactId": "DeletedApp"
            })
            .to_string(),
            serde_json::json!({
                "installationId": "id-deleted",
                "complete": true,
                "deleted": true,
                "dir": deleted_dir,
                "namespace": "ns-deleted",
                "itemId": "item-deleted",
                "artifactId": "DeletedApp"
            })
            .to_string(),
            serde_json::json!({
                "installationId": "id-missing",
                "complete": true,
                "dir": missing_dir,
                "namespace": "ns-missing",
                "itemId": "item-missing",
                "artifactId": "MissingApp"
            })
            .to_string(),
        ];

        let jsonl_path = v2_root.join("installations.jsonl");
        fs::write(&jsonl_path, lines.join("\n")).unwrap();

        let games = EpicAdapter.scan_paths_only(std::slice::from_ref(&jsonl_path));
        assert_eq!(games.len(), 3);

        let twentyxx = games.iter().find(|g| g.store_app_id == "Quail").unwrap();
        assert_eq!(twentyxx.title, "20XX");
        assert_eq!(twentyxx.build_version, "1.42.13rc1");
        assert_eq!(twentyxx.executable_rel_path.as_deref(), Some("20XX.exe"));
        assert_eq!(twentyxx.size_bytes, 1_663_566_884);

        let astro = games
            .iter()
            .find(|g| g.store_app_id == "art-astro")
            .unwrap();
        assert_eq!(astro.title, "Astro Duel 2");
        assert_eq!(astro.size_bytes, 2);

        let twd = games.iter().find(|g| g.store_app_id == "Cuckoo").unwrap();
        assert_eq!(twd.title, "TWD The Telltale Definitive Series");
        assert_eq!(twd.size_bytes, 50_460_476_359);

        let target = EpicAdapter
            .resolve_installed_launch_target_in_paths("Quail", Some(&twentyxx_dir), &[jsonl_path])
            .unwrap();
        assert_eq!(target.namespace, "ns-20xx");
        assert_eq!(target.catalog_item_id, "item-20xx");
        assert_eq!(target.artifact_id, "Quail");

        let lib_target =
            EpicAdapter::read_v2_library_cache_target_in_root(&v2_root, "Quail").unwrap();
        assert_eq!(lib_target.namespace, "ns-20xx");
        assert_eq!(lib_target.catalog_item_id, "item-20xx");
        assert_eq!(lib_target.artifact_id, "Quail");
    }

    #[test]
    fn resolves_launch_target_from_legacy_item_and_mancpn_and_preserves_v2_priority() {
        let tmp = tempdir().unwrap();
        let v2_dir = tmp.path().join("v2");
        let v1_dir = tmp.path().join("v1");
        let game_dir = tmp.path().join("GameDir");
        fs::create_dir_all(&v2_dir).unwrap();
        fs::create_dir_all(&v1_dir).unwrap();
        fs::create_dir_all(game_dir.join(".egstore")).unwrap();
        fs::write(game_dir.join("Game.exe"), b"MZ").unwrap();

        fs::write(
            v2_dir.join("installations.jsonl"),
            serde_json::json!({
                "installationId": "inst-1",
                "complete": true,
                "dir": game_dir,
                "namespace": "ns-v2",
                "itemId": "item-v2",
                "artifactId": "SharedApp",
                "version": "2.0",
                "launchExecutable": "Game.exe"
            })
            .to_string(),
        )
        .unwrap();

        fs::write(
            v1_dir.join("SharedApp.item"),
            serde_json::json!({
                "AppName": "SharedApp",
                "DisplayName": "Old V1 Title",
                "InstallLocation": game_dir,
                "AppVersionString": "1.0",
                "CatalogNamespace": "ns-v1",
                "CatalogItemId": "item-v1"
            })
            .to_string(),
        )
        .unwrap();

        let games =
            EpicAdapter.scan_paths_only(&[v2_dir.join("installations.jsonl"), v1_dir.clone()]);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].build_version, "2.0");

        let item_target = EpicAdapter
            .resolve_installed_launch_target_in_paths("SharedApp", None, &[v1_dir])
            .unwrap();
        assert_eq!(item_target.namespace, "ns-v1");
        assert_eq!(item_target.catalog_item_id, "item-v1");

        fs::write(
            game_dir.join(".egstore/abc.mancpn"),
            serde_json::json!({
                "FormatVersion": 0,
                "CatalogNamespace": "ns-mancpn",
                "CatalogItemId": "item-mancpn",
                "AppName": "MancpnApp"
            })
            .to_string(),
        )
        .unwrap();
        let mancpn_target = EpicAdapter
            .resolve_installed_launch_target_in_paths("MancpnApp", Some(&game_dir), &[])
            .unwrap();
        assert_eq!(mancpn_target.namespace, "ns-mancpn");
        assert_eq!(mancpn_target.catalog_item_id, "item-mancpn");
        assert_eq!(mancpn_target.artifact_id, "MancpnApp");
    }

    fn sample_epic_manifest(app_name: &str, title: &str, version: &str) -> ArchiveManifest {
        use crate::model::{ArchiveSummary, ChunkEntry, GameMetadata, MediaPreset, VolumeInfo};
        let mut metadata = BTreeMap::new();
        metadata.insert("app_name".to_owned(), app_name.to_owned());
        metadata.insert("build_version".to_owned(), version.to_owned());
        ArchiveManifest::new(
            Some("f47ac10b-58cc-4372-a567-0e02b2c3d479".to_owned()),
            GameMetadata {
                title: title.to_owned(),
                store: StoreKind::Epic,
                store_app_id: app_name.to_owned(),
                build_version: version.to_owned(),
                executable_rel_path: Some("20XX.exe".to_owned()),
                original_install_dir: "TwentyXX".to_owned(),
                platform: Platform::Windows,
            },
            ArchiveSummary {
                original_size_bytes: 1_663_566_884,
                compressed_size_bytes: 800_000_000,
                file_count: 3743,
                compression_algo: "zstd".to_owned(),
                compression_level: 6,
                checksum_algo: "blake3".to_owned(),
                stream_blake3: "0".repeat(64),
                read_only: true,
            },
            VolumeInfo {
                index: 1,
                total: 1,
                media_preset: MediaPreset::SingleDrive,
                chunks: vec![ChunkEntry {
                    path: "payload/data.tar.zst.001".to_owned(),
                    size_bytes: 800_000_000,
                    blake3: "a".repeat(64),
                }],
            },
            StoreManifestRef {
                format: StoreManifestFormat::EpicItem,
                snapshot_files: Vec::new(),
                metadata,
            },
        )
    }

    #[test]
    fn registers_restored_game_into_eglv2_from_tombstoned_history_and_relinks_egstore_manifest() {
        let tmp = tempdir().unwrap();
        let v2_root = tmp.path().join("eglv2");
        let game_dir = tmp.path().join("Epic Games").join("TwentyXX");
        fs::create_dir_all(&v2_root).unwrap();
        fs::create_dir_all(game_dir.join(".egstore")).unwrap();
        fs::write(game_dir.join("20XX.exe"), b"MZ").unwrap();
        fs::write(
            game_dir.join(".egstore").join("OLDINST01.manifest"),
            b"manifest-bytes",
        )
        .unwrap();

        let jsonl_path = v2_root.join("installations.jsonl");
        let initial_lines = [
            r#"{"version":1,"writtenAt":"2026-12-08T18:18:57Z","entries":3}"#.to_owned(),
            serde_json::json!({
                "installationId": "OLDINST01",
                "complete": true,
                "dir": game_dir,
                "platform": "Windows",
                "namespace": "4c7117cadb714722950338f02850fd8d",
                "itemId": "017e3132e017486bbb3a9a641c984b3a",
                "artifactId": "Quail",
                "version": "1.42.13rc1",
                "launchExecutable": "20XX.exe",
                "writtenAt": "2026-12-08T17:15:00Z"
            })
            .to_string(),
            serde_json::json!({
                "installationId": "OLDINST01",
                "deleted": true,
                "writtenAt": "2026-12-08T18:18:57Z"
            })
            .to_string(),
            serde_json::json!({
                "installationId": "OTHERGAME01",
                "complete": true,
                "dir": game_dir,
                "platform": "Windows",
                "namespace": "ns-other",
                "itemId": "item-other",
                "artifactId": "OtherApp",
                "version": "1.0",
                "launchExecutable": "20XX.exe",
                "writtenAt": "2026-12-08T18:00:00Z"
            })
            .to_string(),
        ];
        fs::write(&jsonl_path, initial_lines.join("\n") + "\n").unwrap();

        let manifest = sample_epic_manifest("Quail", "20XX", "unknown");
        let action = EpicAdapter
            .register_restored_game_with_roots(
                &game_dir,
                &manifest,
                None,
                std::slice::from_ref(&v2_root),
                &[],
                &[],
            )
            .unwrap();

        assert_eq!(action.registration_status, StoreRegistrationStatus::Registered);
        assert!(action.requires_launcher_restart);
        assert_eq!(
            action.launch_uri.as_deref(),
            Some("com.epicgames.launcher://apps/4c7117cadb714722950338f02850fd8d%3A017e3132e017486bbb3a9a641c984b3a%3AQuail?action=launch&silent=true")
        );

        let updated = fs::read_to_string(&jsonl_path).unwrap();
        let lines: Vec<&str> = updated.lines().collect();
        assert_eq!(lines.len(), 5);
        let header: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(header.get("entries").and_then(|v| v.as_u64()), Some(4));

        let new_entry: serde_json::Value = serde_json::from_str(lines.last().unwrap()).unwrap();
        let new_id = new_entry
            .get("installationId")
            .and_then(|v| v.as_str())
            .unwrap();
        assert_ne!(new_id, "OLDINST01");
        assert_eq!(
            new_entry.get("version").and_then(|v| v.as_str()),
            Some("1.42.13rc1")
        );
        assert!(game_dir
            .join(".egstore")
            .join(format!("{new_id}.manifest"))
            .is_file());

        let games = EpicAdapter.scan_paths_only(&[jsonl_path]);
        assert!(games
            .iter()
            .any(|g| g.store_app_id == "Quail" && g.install_path == game_dir));
    }

    #[test]
    fn supersedes_active_eglv2_entry_and_registers_legacy_v1_files() {
        let tmp = tempdir().unwrap();
        let v2_root = tmp.path().join("eglv2");
        let v1_manifests = tmp.path().join("Manifests");
        let dat_path = tmp.path().join("LauncherInstalled.dat");
        let old_dir = tmp.path().join("Old").join("Celeste");
        let new_dir = tmp.path().join("New").join("Celeste");
        fs::create_dir_all(&v2_root).unwrap();
        fs::create_dir_all(&v1_manifests).unwrap();
        fs::create_dir_all(&old_dir).unwrap();
        fs::create_dir_all(&new_dir).unwrap();
        fs::write(new_dir.join("Celeste.exe"), b"MZ").unwrap();

        fs::write(
            v2_root.join("installations.jsonl"),
            [
                r#"{"version":1,"writtenAt":"2026-12-08T10:00:00Z","entries":1}"#.to_owned(),
                serde_json::json!({
                    "installationId": "ACTIVEOLD1",
                    "complete": true,
                    "dir": old_dir,
                    "platform": "Windows",
                    "namespace": "ns-celeste",
                    "itemId": "item-celeste",
                    "artifactId": "Salt",
                    "version": "1.4.0.0",
                    "launchExecutable": "Celeste.exe",
                    "writtenAt": "2026-12-08T10:00:00Z"
                })
                .to_string(),
            ]
            .join("\n")
                + "\n",
        )
        .unwrap();

        let mut manifest = sample_epic_manifest("Salt", "Celeste", "1.4.0.0");
        manifest
            .store_manifest
            .metadata
            .insert("namespace".to_owned(), "ns-celeste".to_owned());
        manifest
            .store_manifest
            .metadata
            .insert("catalog_item_id".to_owned(), "item-celeste".to_owned());
        manifest
            .store_manifest
            .metadata
            .insert("launch_executable".to_owned(), "Celeste.exe".to_owned());

        let action = EpicAdapter
            .register_restored_game_with_roots(
                &new_dir,
                &manifest,
                None,
                std::slice::from_ref(&v2_root),
                std::slice::from_ref(&v1_manifests),
                std::slice::from_ref(&dat_path),
            )
            .unwrap();

        assert_eq!(action.registration_status, StoreRegistrationStatus::Registered);
        let v2_games = EpicAdapter.scan_paths_only(&[v2_root.join("installations.jsonl")]);
        assert_eq!(v2_games.len(), 1);
        assert_eq!(v2_games[0].install_path, new_dir);

        let v1_games = EpicAdapter.scan_paths_only(&[v1_manifests]);
        assert_eq!(v1_games.len(), 1);
        assert_eq!(v1_games[0].store_app_id, "Salt");
        assert_eq!(v1_games[0].install_path, new_dir);

        let dat_games = EpicAdapter.scan_paths_only(&[dat_path]);
        assert_eq!(dat_games.len(), 1);
        assert_eq!(dat_games[0].install_path, new_dir);
    }

    #[test]
    fn returns_manual_action_required_when_epic_catalog_ids_or_roots_missing() {
        let tmp = tempdir().unwrap();
        let game_dir = tmp.path().join("UnknownEpicGame");
        fs::create_dir_all(&game_dir).unwrap();
        let manifest = sample_epic_manifest("UnknownApp", "Unknown Game", "1.0");

        let no_ids = EpicAdapter
            .register_restored_game_with_roots(&game_dir, &manifest, None, &[], &[], &[])
            .unwrap();
        assert_eq!(
            no_ids.registration_status,
            StoreRegistrationStatus::ManualActionRequired
        );
        assert!(no_ids.launch_uri.is_none());

        let mut with_ids = manifest;
        with_ids
            .store_manifest
            .metadata
            .insert("namespace".to_owned(), "ns-1".to_owned());
        with_ids
            .store_manifest
            .metadata
            .insert("catalog_item_id".to_owned(), "item-1".to_owned());
        let no_roots = EpicAdapter
            .register_restored_game_with_roots(&game_dir, &with_ids, None, &[], &[], &[])
            .unwrap();
        assert_eq!(
            no_roots.registration_status,
            StoreRegistrationStatus::ManualActionRequired
        );
        assert!(no_roots.launch_uri.is_some());
    }
}
