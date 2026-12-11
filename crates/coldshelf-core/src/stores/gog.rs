//! Clean-room GOG Galaxy & DRM-free (`goggame-*.info`) adapter.

use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, Platform, StoreKind, StoreManifestFormat, StoreManifestRef};
use crate::stores::{
    calculate_dir_size, clean_store_install_path, find_candidate_executable,
    write_file_atomic_no_symlink, RestorePostAction, StoreAdapter, StoreRegistrationStatus,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
#[cfg(target_os = "windows")]
use std::io;
use std::path::{Component, Path, PathBuf};

/// Clean-room subset of GOG's `goggame-*.info` JSON metadata.
/// Note: GOG uses `version` either as a string (older/manual) or integer schema version (`1`),
/// so we deserialize `version` flexibly as `serde_json::Value`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GogInfoFile {
    game_id: Option<String>,
    name: Option<String>,
    build_id: Option<String>,
    version: Option<serde_json::Value>,
    #[serde(default)]
    play_tasks: Vec<GogPlayTask>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GogPlayTask {
    is_primary: Option<bool>,
    path: Option<String>,
}

/// GOG store adapter for Windows & Linux DRM-free installs.
#[derive(Debug, Default, Clone, Copy)]
pub struct GogAdapter;

impl GogAdapter {
    /// Returns only an explicitly primary play task from the matching local GOG manifest.
    pub fn declared_primary_executable(game: &GameEntry) -> Result<Option<String>> {
        if game.store != StoreKind::Gog
            || game.store_app_id.is_empty()
            || !game.store_app_id.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Ok(None);
        }
        let path = game.install_path.join(format!("goggame-{}.info", game.store_app_id));
        let raw = match fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let info: GogInfoFile = serde_json::from_str(&raw)?;
        if info.game_id.as_deref() != Some(game.store_app_id.as_str()) {
            return Ok(None);
        }
        let tasks: Vec<_> = info.play_tasks.iter().filter(|task| task.is_primary == Some(true)).collect();
        if tasks.len() != 1 {
            return Ok(None);
        }
        Ok(tasks[0].path.as_ref().filter(|path| !path.trim().is_empty())
            .map(|path| path.replace('\\', "/")))
    }

    fn candidate_roots() -> Vec<PathBuf> {
        let mut roots = Vec::new();
        #[cfg(target_os = "windows")]
        {
            use crate::stores::{join_drive_root, mounted_fixed_drive_roots};
            use winreg::enums::HKEY_LOCAL_MACHINE;
            use winreg::RegKey;
            let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
            for key_path in [r"SOFTWARE\WOW6432Node\GOG.com\Games", r"SOFTWARE\GOG.com\Games"] {
                if let Ok(games_key) = hklm.open_subkey(key_path) {
                    for sub_name in games_key.enum_keys().flatten() {
                        if let Ok(game_key) = games_key.open_subkey(&sub_name) {
                            if let Ok(install_path) = game_key.get_value::<String, _>("path") {
                                if !install_path.is_empty() {
                                    roots.push(PathBuf::from(install_path));
                                }
                            }
                        }
                    }
                }
            }
            for drive in mounted_fixed_drive_roots() {
                roots.push(drive.join("GOG Games"));
            }
            if let Some(sys_drive) = std::env::var_os("SystemDrive") {
                roots.push(join_drive_root(&sys_drive, "GOG Games"));
            }
            if let Some(pf86) = std::env::var_os("ProgramFiles(x86)") {
                roots.push(PathBuf::from(pf86).join(r"GOG Galaxy\Games"));
            }
            if let Some(pf) = std::env::var_os("ProgramFiles") {
                roots.push(PathBuf::from(pf).join(r"GOG Galaxy\Games"));
            }
        }
        if let Some(home) = dirs::home_dir() {
            roots.push(home.join("GOG Games"));
            roots.push(home.join("Games/GOG"));
        }
        roots
    }

    fn scan_game_dir(dir: &Path) -> Option<GameEntry> {
        let entries = fs::read_dir(dir).ok()?;
        let info_path = entries
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("goggame-") && n.ends_with(".info"))
            })?;

        let raw = fs::read_to_string(&info_path).ok()?;
        let info: GogInfoFile = serde_json::from_str(&raw).ok()?;

        let dir_name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("GOG Game")
            .to_owned();
        let game_id = info.game_id.unwrap_or_else(|| dir_name.clone());
        let title = info.name.unwrap_or_else(|| dir_name.clone());
        let version_str = info.version.and_then(|v| match v {
            serde_json::Value::String(s) if !s.is_empty() => Some(s),
            serde_json::Value::Number(n) => Some(n.to_string()),
            _ => None,
        });
        let build_version = info
            .build_id
            .filter(|s| !s.is_empty())
            .or(version_str)
            .unwrap_or_else(|| "unknown".to_owned());

        let executable_rel_path = info
            .play_tasks
            .iter()
            .find(|t| t.is_primary == Some(true))
            .or_else(|| info.play_tasks.first())
            .and_then(|t| t.path.clone())
            .map(|p| p.replace('\\', "/"))
            .or_else(|| find_candidate_executable(dir));

        Some(GameEntry {
            title,
            store: StoreKind::Gog,
            store_app_id: game_id,
            build_version,
            install_path: dir.to_path_buf(),
            install_dir_name: dir_name,
            executable_rel_path,
            size_bytes: calculate_dir_size(dir),
            platform: Platform::current(),
        })
    }

    pub(crate) fn is_valid_gog_id(id: &str) -> bool {
        !id.is_empty()
            && id.bytes().all(|byte| byte.is_ascii_digit())
            && id.parse::<u64>().is_ok_and(|n| n > 0)
    }

    pub(crate) fn build_gog_launch_uri(game_id: &str) -> Option<String> {
        Self::is_valid_gog_id(game_id).then(|| format!("goggalaxy://openGameView/{game_id}"))
    }

    #[cfg(any(target_os = "windows", test))]
    pub(crate) fn build_gog_registry_values(
        target_dir: &Path,
        manifest: &ArchiveManifest,
    ) -> BTreeMap<String, String> {
        let clean_target = clean_store_install_path(target_dir);
        let meta = &manifest.store_manifest.metadata;
        let game_id = meta
            .get("game_id")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| manifest.game.store_app_id.trim())
            .to_owned();

        let info = Self::scan_game_dir(&clean_target);
        let exe_rel = manifest
            .game
            .executable_rel_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| info.as_ref().and_then(|g| g.executable_rel_path.clone()))
            .or_else(|| find_candidate_executable(&clean_target));

        let exe_path = exe_rel
            .as_deref()
            .map(|rel| clean_target.join(rel.replace('/', "\\")));
        let exe_str = exe_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let exe_file = exe_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_owned();
        let launch_param = meta.get("launchParam").cloned().unwrap_or_default();
        let launch_command = if exe_str.is_empty() {
            String::new()
        } else if launch_param.is_empty() {
            format!("{exe_str} ")
        } else {
            format!("{exe_str} {launch_param}")
        };

        let non_unknown = |raw: Option<&String>| -> Option<String> {
            raw.map(|s| s.trim())
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("unknown"))
                .map(ToOwned::to_owned)
        };
        let build_id = non_unknown(meta.get("BUILDID"))
            .or_else(|| non_unknown(meta.get("build_version")))
            .or_else(|| {
                let b = manifest.game.build_version.trim();
                (!b.is_empty() && !b.eq_ignore_ascii_case("unknown")).then(|| b.to_owned())
            })
            .or_else(|| {
                info.as_ref()
                    .map(|g| g.build_version.clone())
                    .filter(|b| !b.eq_ignore_ascii_case("unknown"))
            })
            .unwrap_or_default();
        let ver = non_unknown(meta.get("ver"))
            .or_else(|| {
                let b = manifest.game.build_version.trim();
                (!b.is_empty() && !b.eq_ignore_ascii_case("unknown")).then(|| b.to_owned())
            })
            .unwrap_or_default();
        let language = meta
            .get("language")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("english")
            .to_owned();
        let lang_code = meta
            .get("lang_code")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("en-US")
            .to_owned();

        let target_str = clean_target.to_string_lossy().into_owned();
        let mut values = BTreeMap::new();
        values.insert("gameID".to_owned(), game_id.clone());
        values.insert("productID".to_owned(), game_id);
        values.insert("gameName".to_owned(), manifest.game.title.clone());
        values.insert("path".to_owned(), target_str.clone());
        values.insert("workingDir".to_owned(), target_str);
        values.insert("exe".to_owned(), exe_str);
        values.insert("exeFile".to_owned(), exe_file);
        values.insert("launchCommand".to_owned(), launch_command);
        values.insert("launchParam".to_owned(), launch_param);
        values.insert("BUILDID".to_owned(), build_id);
        values.insert("ver".to_owned(), ver);
        values.insert("language".to_owned(), language);
        values.insert("lang_code".to_owned(), lang_code);
        values.insert(
            "INSTALLDATE".to_owned(),
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        );
        values
    }

    pub(crate) fn restore_snapshot_info_files(
        target_dir: &Path,
        snapshot_dir: Option<&Path>,
    ) -> Result<()> {
        let Some(snap) = snapshot_dir else {
            return Ok(());
        };
        if !snap.is_dir() {
            return Ok(());
        }
        for entry in fs::read_dir(snap)? {
            let entry = entry?;
            let src = entry.path();
            let Some(fname) = src.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !fname.starts_with("goggame-") || !fname.ends_with(".info") {
                continue;
            }
            if !matches!(
                Path::new(fname).components().collect::<Vec<_>>().as_slice(),
                [Component::Normal(_)]
            ) {
                return Err(ColdShelfError::InvalidPath(format!(
                    "invalid GOG snapshot filename '{fname}'"
                )));
            }
            let dest = target_dir.join(fname);
            if !dest.exists() && src.is_file() {
                let bytes = fs::read(&src)?;
                write_file_atomic_no_symlink(&dest, &bytes)?;
            }
        }
        Ok(())
    }

    #[cfg(target_os = "windows")]
    fn write_gog_registry_values(
        game_id: &str,
        values: &BTreeMap<String, String>,
    ) -> io::Result<()> {
        use winreg::enums::HKEY_LOCAL_MACHINE;
        use winreg::RegKey;

        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let wow_key_path = format!(r"SOFTWARE\WOW6432Node\GOG.com\Games\{game_id}");
        let std_key_path = format!(r"SOFTWARE\GOG.com\Games\{game_id}");
        let (reg_key, _) = match hklm.create_subkey(&wow_key_path) {
            Ok(res) => res,
            Err(err) if err.kind() == io::ErrorKind::NotFound => hklm.create_subkey(&std_key_path)?,
            Err(err) => return Err(err),
        };
        for (k, v) in values {
            reg_key.set_value(k, v)?;
        }
        Ok(())
    }

    /// Scans only the provided GOG root or game directories (without host auto-discovery).
    pub fn scan_paths_only(&self, roots: &[PathBuf]) -> Vec<GameEntry> {
        let mut search_roots = BTreeSet::new();
        for p in roots {
            if p.is_dir() {
                search_roots.insert(p.clone());
            }
        }

        let mut games = Vec::new();
        let mut seen_ids = BTreeSet::new();

        for root in search_roots {
            if let Some(direct) = Self::scan_game_dir(&root) {
                if seen_ids.insert(direct.store_app_id.clone()) {
                    games.push(direct);
                }
                continue;
            }
            let Ok(children) = fs::read_dir(&root) else {
                continue;
            };
            for child in children.flatten() {
                let path = child.path();
                if path.is_dir() {
                    if let Some(game) = Self::scan_game_dir(&path) {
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

impl StoreAdapter for GogAdapter {
    fn store_kind(&self) -> StoreKind {
        StoreKind::Gog
    }

    fn detect_libraries(&self) -> Vec<PathBuf> {
        Self::candidate_roots()
            .into_iter()
            .filter(|p| p.is_dir())
            .collect()
    }

    fn scan_games(&self, custom_paths: &[PathBuf]) -> Result<Vec<GameEntry>> {
        let mut roots = self.detect_libraries();
        roots.extend(custom_paths.iter().cloned());
        Ok(self.scan_paths_only(&roots))
    }

    fn prepare_snapshot(&self, game: &GameEntry) -> Result<StoreManifestRef> {
        let mut metadata = BTreeMap::new();
        metadata.insert("game_id".to_owned(), game.store_app_id.clone());
        metadata.insert("build_version".to_owned(), game.build_version.clone());

        #[cfg(target_os = "windows")]
        {
            use winreg::enums::HKEY_LOCAL_MACHINE;
            use winreg::RegKey;
            let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
            for base in [r"SOFTWARE\WOW6432Node\GOG.com\Games", r"SOFTWARE\GOG.com\Games"] {
                if let Ok(key) = hklm.open_subkey(format!(r"{base}\{}", game.store_app_id)) {
                    for field in ["language", "lang_code", "ver", "BUILDID", "launchParam"] {
                        if let Ok(val) = key.get_value::<String, _>(field) {
                            let trimmed = val.trim();
                            if !trimmed.is_empty() {
                                metadata.insert(field.to_owned(), trimmed.to_owned());
                            }
                        }
                    }
                    break;
                }
            }
        }

        let mut snapshot_files = Vec::new();
        if let Ok(entries) = fs::read_dir(&game.install_path) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if let Some(s) = name.to_str() {
                    if s.starts_with("goggame-") && s.ends_with(".info") {
                        snapshot_files.push(s.to_owned());
                    }
                }
            }
        }

        Ok(StoreManifestRef {
            format: StoreManifestFormat::GogInfo,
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
        let clean_target = clean_store_install_path(target_dir);
        Self::restore_snapshot_info_files(&clean_target, snapshot_dir)?;

        let game_id = manifest
            .store_manifest
            .metadata
            .get("game_id")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| manifest.game.store_app_id.trim())
            .to_owned();
        let launch_uri = Self::build_gog_launch_uri(&game_id);

        #[cfg(target_os = "windows")]
        if Self::is_valid_gog_id(&game_id) {
            let values = Self::build_gog_registry_values(&clean_target, manifest);
            match Self::write_gog_registry_values(&game_id, &values) {
                Ok(()) => {
                    return Ok(RestorePostAction {
                        message: format!(
                            "Registered GOG game '{}' at {}. Restart GOG Galaxy if it is currently running so it appears ready to play.",
                            manifest.game.title,
                            clean_target.display()
                        ),
                        launch_uri,
                        registration_status: StoreRegistrationStatus::Registered,
                        requires_launcher_restart: true,
                    });
                }
                Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
                    return Ok(RestorePostAction {
                        message: format!(
                            "GOG DRM-free game '{}' restored at {}, but registering it in Windows HKLM registry for GOG Galaxy requires administrator permission.",
                            manifest.game.title,
                            clean_target.display()
                        ),
                        launch_uri,
                        registration_status: StoreRegistrationStatus::RequiresElevation,
                        requires_launcher_restart: false,
                    });
                }
                Err(err) => return Err(err.into()),
            }
        }

        let exe_hint = manifest
            .game
            .executable_rel_path
            .as_deref()
            .map(|rel| format!(" Launch executable: {}", clean_target.join(rel).display()))
            .unwrap_or_default();

        Ok(RestorePostAction {
            message: format!(
                "GOG DRM-free game '{}' restored at {}. No DRM login required.{}",
                manifest.game.title,
                clean_target.display(),
                exe_hint
            ),
            launch_uri,
            registration_status: StoreRegistrationStatus::NotApplicable,
            requires_launcher_restart: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ArchiveSummary, ChunkEntry, GameMetadata, MediaPreset, VolumeInfo};
    use tempfile::tempdir;

    #[test]
    fn builds_gog_registry_values_and_restores_missing_info_snapshot() {
        let tmp = tempdir().unwrap();
        let game_dir = tmp.path().join("GOG Games").join("The Coma Recut");
        let snap_dir = tmp.path().join("snapshot");
        fs::create_dir_all(&game_dir).unwrap();
        fs::create_dir_all(&snap_dir).unwrap();
        fs::write(game_dir.join("TheComaRecut.exe"), b"MZ").unwrap();
        fs::write(
            snap_dir.join("goggame-1163487128.info"),
            r#"{"gameId":"1163487128","name":"The Coma: Recut","buildId":"53611653"}"#,
        )
        .unwrap();

        GogAdapter::restore_snapshot_info_files(&game_dir, Some(&snap_dir)).unwrap();
        assert!(game_dir.join("goggame-1163487128.info").is_file());

        let mut metadata = BTreeMap::new();
        metadata.insert("game_id".to_owned(), "1163487128".to_owned());
        metadata.insert("BUILDID".to_owned(), "53611653498291655".to_owned());
        metadata.insert("ver".to_owned(), "2.1.5_GoG".to_owned());
        metadata.insert("language".to_owned(), "english".to_owned());
        metadata.insert("lang_code".to_owned(), "en-US".to_owned());
        let manifest = ArchiveManifest::new(
            Some("f47ac10b-58cc-4372-a567-0e02b2c3d479".to_owned()),
            GameMetadata {
                title: "The Coma: Recut".to_owned(),
                store: StoreKind::Gog,
                store_app_id: "1163487128".to_owned(),
                build_version: "53611653498291655".to_owned(),
                executable_rel_path: Some("TheComaRecut.exe".to_owned()),
                original_install_dir: "The Coma Recut".to_owned(),
                platform: Platform::Windows,
            },
            ArchiveSummary {
                original_size_bytes: 1024,
                compressed_size_bytes: 512,
                file_count: 2,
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
                    size_bytes: 512,
                    blake3: "a".repeat(64),
                }],
            },
            StoreManifestRef {
                format: StoreManifestFormat::GogInfo,
                snapshot_files: vec!["goggame-1163487128.info".to_owned()],
                metadata,
            },
        );

        let vals = GogAdapter::build_gog_registry_values(&game_dir, &manifest);
        assert_eq!(vals.get("gameID").map(String::as_str), Some("1163487128"));
        assert_eq!(vals.get("productID").map(String::as_str), Some("1163487128"));
        assert_eq!(vals.get("exeFile").map(String::as_str), Some("TheComaRecut.exe"));
        assert_eq!(vals.get("BUILDID").map(String::as_str), Some("53611653498291655"));
        assert_eq!(vals.get("language").map(String::as_str), Some("english"));
        assert_eq!(vals.get("lang_code").map(String::as_str), Some("en-US"));
        assert!(vals.get("path").unwrap().ends_with("The Coma Recut"));
        assert!(!vals.get("path").unwrap().starts_with(r"\\?\"));
        assert_eq!(
            GogAdapter::build_gog_launch_uri("1163487128").as_deref(),
            Some("goggalaxy://openGameView/1163487128")
        );
    }
}
