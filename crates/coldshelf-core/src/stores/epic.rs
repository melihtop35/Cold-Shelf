//! Clean-room Epic Games (`installations.jsonl`, `LauncherInstalled.dat`, `.item`, `.egstore`) adapter.

use crate::accounts::epic::EpicLaunchTarget;
use crate::error::Result;
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, Platform, StoreKind, StoreManifestFormat, StoreManifestRef};
use crate::stores::{
    calculate_dir_size, find_candidate_executable, join_drive_root, RestorePostAction, StoreAdapter,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EpicItemManifest {
    app_name: Option<String>,
    display_name: Option<String>,
    install_location: Option<String>,
    app_version_string: Option<String>,
    launch_executable: Option<String>,
    install_size: Option<u64>,
    catalog_namespace: Option<String>,
    catalog_item_id: Option<String>,
    main_game_catalog_item_id: Option<String>,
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
    launch_executable: Option<String>,
}

#[derive(Debug, Clone)]
struct EpicV2ResolvedEntry {
    complete: bool,
    deleted: bool,
    install_path: PathBuf,
    namespace: Option<String>,
    item_id: Option<String>,
    artifact_id: String,
    version: Option<String>,
    launch_executable: Option<String>,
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

    fn default_manifest_dirs() -> Vec<PathBuf> {
        let mut dirs_list = Vec::new();
        for v2_root in Self::default_v2_data_roots() {
            dirs_list.push(v2_root.join("installations.jsonl"));
        }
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
                dirs_list
                    .push(program_data.join(r"Epic\UnrealEngineLauncher\LauncherInstalled.dat"));
            }
        }
        if let Some(home) = dirs::home_dir() {
            dirs_list.push(home.join("Games/Heroic"));
            dirs_list.push(home.join(".config/epic/manifests"));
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

        Ok(StoreManifestRef {
            format: StoreManifestFormat::EpicItem,
            snapshot_files: Vec::new(),
            metadata,
        })
    }

    fn register_restored_game(
        &self,
        target_dir: &Path,
        manifest: &ArchiveManifest,
        _snapshot_dir: Option<&Path>,
    ) -> Result<RestorePostAction> {
        Ok(RestorePostAction {
            message: format!(
                "Epic game '{}' restored at {}. Start the Epic Games install to the same directory and resume/verify to reuse these files without re-downloading.",
                manifest.game.title,
                target_dir.display()
            ),
            launch_uri: None,
        })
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
}
