//! Clean-room Steam library (`libraryfolders.vdf`) and game (`appmanifest_*.acf`) adapter.

use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, Platform, StoreKind, StoreManifestFormat, StoreManifestRef};
use crate::stores::vdf::{escape_vdf_str, parse_vdf, VdfValue};
use crate::stores::{
    calculate_dir_size, find_candidate_executable, RestorePostAction, StoreAdapter,
    StoreRegistrationStatus,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Steam store adapter using clean-room VDF/ACF parsing.
#[derive(Debug, Default, Clone, Copy)]
pub struct SteamAdapter;

impl SteamAdapter {
    pub(crate) fn candidate_steam_roots() -> Vec<PathBuf> {
        let mut roots = Vec::new();
        #[cfg(target_os = "windows")]
        {
            use winreg::enums::HKEY_CURRENT_USER;
            use winreg::RegKey;
            if let Ok(hkcu) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam")
            {
                if let Ok(steam_path) = hkcu.get_value::<String, _>("SteamPath") {
                    if !steam_path.is_empty() {
                        roots.push(PathBuf::from(steam_path));
                    }
                }
            }
            if let Some(pf86) = std::env::var_os("ProgramFiles(x86)") {
                roots.push(PathBuf::from(pf86).join("Steam"));
            }
            if let Some(pf) = std::env::var_os("ProgramFiles") {
                roots.push(PathBuf::from(pf).join("Steam"));
            }
        }
        if let Some(data_dir) = dirs::data_dir() {
            roots.push(data_dir.join("Steam"));
        }
        if let Some(home) = dirs::home_dir() {
            roots.push(home.join(".local/share/Steam"));
            roots.push(home.join(".steam/steam"));
            roots.push(home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
            roots.push(home.join("snap/steam/common/.local/share/Steam"));
        }
        roots
    }

    pub(crate) fn expand_library_folders(steam_root: &Path) -> Vec<PathBuf> {
        let mut libs = Vec::new();
        if steam_root.join("steamapps").is_dir() {
            libs.push(steam_root.to_path_buf());
        } else if steam_root.file_name().is_some_and(|n| n == "steamapps") && steam_root.is_dir() {
            if let Some(parent) = steam_root.parent() {
                libs.push(parent.to_path_buf());
            }
        }

        let vdf_path = steam_root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(content) = fs::read_to_string(&vdf_path) {
            if let Ok(parsed) = parse_vdf(&content) {
                if let Some(map) = parsed.get_ci("libraryfolders").and_then(VdfValue::as_map) {
                    for (key, value) in map {
                        if let Some(path_str) = value
                            .get_ci("path")
                            .and_then(VdfValue::as_str)
                            .or_else(|| value.as_str())
                        {
                            if key.chars().all(|c| c.is_ascii_digit()) {
                                let p = PathBuf::from(path_str);
                                if p.join("steamapps").is_dir() {
                                    libs.push(p);
                                }
                            }
                        }
                    }
                }
            }
        }

        libs
    }

    fn parse_acf_file(acf_path: &Path, steamapps_dir: &Path) -> Option<GameEntry> {
        let content = fs::read_to_string(acf_path).ok()?;
        let parsed = parse_vdf(&content).ok()?;
        let app_state = parsed.get_ci("AppState")?;

        let appid = app_state.get_ci("appid")?.as_str()?.trim().to_owned();
        // Exclude Steamworks Common Redistributables shared runtime
        if appid == "228980" {
            return None;
        }
        let name = app_state
            .get_ci("name")
            .and_then(VdfValue::as_str)
            .unwrap_or("Unknown Steam Game")
            .to_owned();
        let install_dir_name = app_state
            .get_ci("installdir")
            .and_then(VdfValue::as_str)?
            .to_owned();
        let build_version = app_state
            .get_ci("buildid")
            .and_then(VdfValue::as_str)
            .unwrap_or("unknown")
            .to_owned();
        let size_hint = app_state
            .get_ci("SizeOnDisk")
            .and_then(VdfValue::as_str)
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|&sz| sz > 0);

        let install_path = steamapps_dir.join("common").join(&install_dir_name);
        if !install_path.is_dir() {
            return None;
        }

        let size_bytes = size_hint.unwrap_or_else(|| calculate_dir_size(&install_path));
        let executable_rel_path = find_candidate_executable(&install_path);

        Some(GameEntry {
            title: name,
            store: StoreKind::Steam,
            store_app_id: appid,
            build_version,
            install_path,
            install_dir_name,
            executable_rel_path,
            size_bytes,
            platform: Platform::current(),
        })
    }

    /// Scans only the provided Steam root/library paths (without host auto-discovery).
    pub fn scan_paths_only(&self, roots: &[PathBuf]) -> Vec<GameEntry> {
        let mut libraries = BTreeSet::new();
        for root in roots {
            for lib in Self::expand_library_folders(root) {
                libraries.insert(lib);
            }
        }

        let mut games = Vec::new();
        let mut seen_app_ids = BTreeSet::new();

        for lib in libraries {
            let steamapps = lib.join("steamapps");
            let Ok(entries) = fs::read_dir(&steamapps) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if fname.starts_with("appmanifest_") && fname.ends_with(".acf") {
                    if let Some(game) = Self::parse_acf_file(&path, &steamapps) {
                        if seen_app_ids.insert(game.store_app_id.clone()) {
                            games.push(game);
                        }
                    }
                }
            }
        }

        games.sort_by(|a, b| a.title.cmp(&b.title));
        games
    }

    /// Generates a valid `appmanifest_<appid>.acf` file body from a `ArchiveManifest`.
    pub fn build_acf_content(manifest: &ArchiveManifest) -> String {
        let appid = manifest
            .store_manifest
            .metadata
            .get("appid")
            .map(String::as_str)
            .unwrap_or(&manifest.game.store_app_id);
        let installdir = manifest
            .store_manifest
            .metadata
            .get("installdir")
            .map(String::as_str)
            .unwrap_or(&manifest.game.original_install_dir);
        let buildid = manifest
            .store_manifest
            .metadata
            .get("buildid")
            .map(String::as_str)
            .unwrap_or(&manifest.game.build_version);
        let universe = manifest
            .store_manifest
            .metadata
            .get("Universe")
            .map(String::as_str)
            .unwrap_or("1");

        format!(
            "\"AppState\"\n{{\n\t\"appid\"\t\t\"{appid}\"\n\t\"Universe\"\t\t\"{universe}\"\n\t\"name\"\t\t\"{name}\"\n\t\"StateFlags\"\t\t\"4\"\n\t\"installdir\"\t\t\"{installdir}\"\n\t\"SizeOnDisk\"\t\t\"{size}\"\n\t\"buildid\"\t\t\"{buildid}\"\n}}\n",
            appid = escape_vdf_str(appid),
            universe = escape_vdf_str(universe),
            name = escape_vdf_str(&manifest.game.title),
            installdir = escape_vdf_str(installdir),
            size = manifest.archive.original_size_bytes,
            buildid = escape_vdf_str(buildid),
        )
    }

    pub(crate) fn rewrite_acf_installdir(acf_content: &str, new_installdir: &str) -> String {
        let current = parse_vdf(acf_content)
            .ok()
            .and_then(|v| {
                v.get_ci("AppState")
                    .and_then(|app| app.get_ci("installdir"))
                    .and_then(VdfValue::as_str)
                    .map(ToOwned::to_owned)
            });
        if current.as_deref() == Some(new_installdir) {
            return acf_content.to_owned();
        }
        let escaped = escape_vdf_str(new_installdir);
        let mut replaced = false;
        let mut lines: Vec<String> = Vec::new();
        for line in acf_content.lines() {
            let trimmed = line.trim_start();
            if !replaced && trimmed.to_ascii_lowercase().starts_with("\"installdir\"") {
                let indent_len = line.len() - trimmed.len();
                let indent = &line[..indent_len];
                lines.push(format!("{indent}\"installdir\"\t\t\"{escaped}\""));
                replaced = true;
            } else {
                lines.push(line.to_owned());
            }
        }
        if !replaced {
            return acf_content.to_owned();
        }
        let mut out = lines.join("\n");
        if acf_content.ends_with('\n') {
            out.push('\n');
        }
        out
    }
}

impl StoreAdapter for SteamAdapter {
    fn store_kind(&self) -> StoreKind {
        StoreKind::Steam
    }

    fn detect_libraries(&self) -> Vec<PathBuf> {
        let mut unique = BTreeSet::new();
        for root in Self::candidate_steam_roots() {
            for lib in Self::expand_library_folders(&root) {
                unique.insert(lib);
            }
        }
        unique.into_iter().collect()
    }

    fn scan_games(&self, custom_paths: &[PathBuf]) -> Result<Vec<GameEntry>> {
        let mut roots = self.detect_libraries();
        roots.extend(custom_paths.iter().cloned());
        Ok(self.scan_paths_only(&roots))
    }

    fn prepare_snapshot(&self, game: &GameEntry) -> Result<StoreManifestRef> {
        let mut metadata = BTreeMap::new();
        metadata.insert("appid".to_owned(), game.store_app_id.clone());
        metadata.insert("installdir".to_owned(), game.install_dir_name.clone());
        metadata.insert("buildid".to_owned(), game.build_version.clone());
        metadata.insert("Universe".to_owned(), "1".to_owned());

        let mut snapshot_files = Vec::new();
        if let Some(steamapps) = game.install_path.parent().and_then(|p| p.parent()) {
            let acf_name = format!("appmanifest_{}.acf", game.store_app_id);
            let acf_path = steamapps.join(&acf_name);
            if acf_path.is_file() {
                snapshot_files.push(acf_name);
            }
        }

        Ok(StoreManifestRef {
            format: StoreManifestFormat::SteamAcf,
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
        let appid = &manifest.game.store_app_id;
        if appid.is_empty() || !appid.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(ColdShelfError::StoreError(
                "invalid Steam appid in coldshelf.toml".to_owned(),
            ));
        }

        let acf_name = format!("appmanifest_{appid}.acf");
        let steamapps_dir = target_dir
            .parent()
            .filter(|p| p.file_name().is_some_and(|n| n == "common"))
            .and_then(|common| common.parent())
            .map(Path::to_path_buf);

        let dest_acf = match steamapps_dir {
            Some(dir) if dir.is_dir() => dir.join(&acf_name),
            _ => target_dir.parent().unwrap_or(target_dir).join(&acf_name),
        };

        match fs::symlink_metadata(&dest_acf) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(ColdShelfError::InvalidPath(format!(
                    "refusing to overwrite symbolic link '{}'",
                    dest_acf.display()
                )));
            }
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err.into()),
        }
        let snapshot_acf = snapshot_dir
            .map(|d| d.join(&acf_name))
            .filter(|p| p.is_file());
        let mut staged = tempfile::NamedTempFile::new_in(dest_acf.parent().ok_or_else(|| {
            ColdShelfError::InvalidPath("invalid Steam manifest path".to_owned())
        })?)?;
        let target_dir_name = target_dir
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::trim)
            .filter(|n| !n.is_empty());

        if let Some(src) = snapshot_acf {
            if let (Some(dir_name), Ok(raw)) = (target_dir_name, fs::read_to_string(&src)) {
                let updated = Self::rewrite_acf_installdir(&raw, dir_name);
                staged.write_all(updated.as_bytes())?;
            } else {
                io::copy(&mut fs::File::open(src)?, &mut staged)?;
            }
        } else {
            let generated = Self::build_acf_content(manifest);
            let final_acf = match target_dir_name {
                Some(dir_name) => Self::rewrite_acf_installdir(&generated, dir_name),
                None => generated,
            };
            staged.write_all(final_acf.as_bytes())?;
        }
        staged.persist(&dest_acf).map_err(|err| err.error)?;

        Ok(RestorePostAction {
            message: format!(
                "Restored Steam manifest at {}. Launch or restart Steam to verify files.",
                dest_acf.display()
            ),
            launch_uri: Some(format!("steam://validate/{appid}")),
            registration_status: StoreRegistrationStatus::Registered,
            requires_launcher_restart: true,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ArchiveSummary, ChunkEntry, GameMetadata, MediaPreset, VolumeInfo};
    use tempfile::tempdir;

    #[test]
    fn register_restored_game_updates_snapshot_installdir_for_renamed_folder() {
        let tmp = tempdir().unwrap();
        let steamapps = tmp.path().join("SteamLibrary").join("steamapps");
        let target_dir = steamapps.join("common").join("Portal 2 Renamed");
        let snap_dir = tmp.path().join("snapshot");
        fs::create_dir_all(&target_dir).unwrap();
        fs::create_dir_all(&snap_dir).unwrap();
        fs::write(
            snap_dir.join("appmanifest_620.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"620\"\n\t\"name\"\t\t\"Portal 2\"\n\t\"installdir\"\t\t\"Portal 2\"\n\t\"buildid\"\t\t\"14289103\"\n}\n",
        )
        .unwrap();

        let mut metadata = BTreeMap::new();
        metadata.insert("appid".to_owned(), "620".to_owned());
        metadata.insert("installdir".to_owned(), "Portal 2".to_owned());
        let manifest = ArchiveManifest::new(
            Some("f47ac10b-58cc-4372-a567-0e02b2c3d479".to_owned()),
            GameMetadata {
                title: "Portal 2".to_owned(),
                store: StoreKind::Steam,
                store_app_id: "620".to_owned(),
                build_version: "14289103".to_owned(),
                executable_rel_path: Some("portal2.exe".to_owned()),
                original_install_dir: "Portal 2".to_owned(),
                platform: Platform::Windows,
            },
            ArchiveSummary {
                original_size_bytes: 1024,
                compressed_size_bytes: 512,
                file_count: 1,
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
                format: StoreManifestFormat::SteamAcf,
                snapshot_files: vec!["appmanifest_620.acf".to_owned()],
                metadata,
            },
        );

        let action = SteamAdapter
            .register_restored_game(&target_dir, &manifest, Some(&snap_dir))
            .unwrap();
        assert_eq!(action.registration_status, StoreRegistrationStatus::Registered);
        assert!(action.requires_launcher_restart);
        assert_eq!(action.launch_uri.as_deref(), Some("steam://validate/620"));

        let written = fs::read_to_string(steamapps.join("appmanifest_620.acf")).unwrap();
        let parsed = parse_vdf(&written).unwrap();
        assert_eq!(
            parsed
                .get_ci("AppState")
                .and_then(|s| s.get_ci("installdir"))
                .and_then(VdfValue::as_str),
            Some("Portal 2 Renamed")
        );
    }
}
