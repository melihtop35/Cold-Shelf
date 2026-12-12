//! Clean-room store detection and post-restore registration adapters.
//!
//! Supports Steam, GOG, Epic Games, Amazon Games, EA Games, Ubisoft Connect, Xbox PC
//! (3-tier `.GamingRoot`, `GamingServices`/Appx registry, readable GDK vs OS-protected
//! `WindowsApps`), and Manual DRM-free folders, plus cloud/console catalog-only PlayStation Store.

pub mod amazon;
pub mod discovery;
pub mod ea;
pub mod epic;
pub mod gog;
pub mod manual;
pub mod playstation;
pub mod steam;
pub mod ubisoft;
pub mod ubisoft_cache;
pub mod vdf;
pub mod xbox;

use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, StoreKind, StoreManifestRef};
use amazon::AmazonAdapter;
use ea::EaAdapter;
use epic::EpicAdapter;
use gog::GogAdapter;
use manual::{ManualAdapter, ManualGameSpec};
use playstation::PlaystationAdapter;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use steam::SteamAdapter;
use ubisoft::UbisoftAdapter;
use walkdir::WalkDir;
use xbox::XboxAdapter;

/// Outcome of registering a restored game with its native storefront.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum StoreRegistrationStatus {
    Registered,
    RequiresElevation,
    ManualActionRequired,
    #[default]
    NotApplicable,
}

/// Post-restore guidance returned to the UI or CLI after store injection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RestorePostAction {
    pub message: String,
    pub launch_uri: Option<String>,
    #[serde(default)]
    pub registration_status: StoreRegistrationStatus,
    #[serde(default)]
    pub requires_launcher_restart: bool,
}

/// Clean-room store adapter contract implemented per storefront.
pub trait StoreAdapter: Send + Sync {
    /// Store identifier handled by this adapter.
    fn store_kind(&self) -> StoreKind;

    /// Discovers default store library roots on the current operating system.
    fn detect_libraries(&self) -> Vec<PathBuf>;

    /// Scans default and custom library roots for installed games.
    fn scan_games(&self, custom_paths: &[PathBuf]) -> Result<Vec<GameEntry>>;

    /// Extracts metadata and snapshot file references to preserve inside `.coldshelf/store_snapshot/`.
    fn prepare_snapshot(&self, game: &GameEntry) -> Result<StoreManifestRef>;

    /// Registers a restored game folder back with its store when supported.
    fn register_restored_game(
        &self,
        target_dir: &Path,
        manifest: &ArchiveManifest,
        snapshot_dir: Option<&Path>,
    ) -> Result<RestorePostAction>;
}

fn default_true() -> bool {
    true
}

/// Custom store paths and user-defined manual folders passed to `scan_all_games`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanConfig {
    #[serde(default)]
    pub steam_paths: Vec<PathBuf>,
    #[serde(default)]
    pub gog_paths: Vec<PathBuf>,
    #[serde(default)]
    pub epic_paths: Vec<PathBuf>,
    #[serde(default)]
    pub amazon_paths: Vec<PathBuf>,
    #[serde(default)]
    pub ea_paths: Vec<PathBuf>,
    #[serde(default)]
    pub ubisoft_paths: Vec<PathBuf>,
    #[serde(default)]
    pub manual_games: Vec<ManualGameSpec>,
    #[serde(default)]
    pub emulator_profiles: Vec<crate::emulators::EmulatorProfile>,
    #[serde(default)]
    pub include_xbox_game_pass: bool,
    #[serde(default = "default_true")]
    pub discover_drm_free: bool,
}

impl Default for ScanConfig {
    fn default() -> Self {
        Self {
            steam_paths: Vec::new(),
            gog_paths: Vec::new(),
            epic_paths: Vec::new(),
            amazon_paths: Vec::new(),
            ea_paths: Vec::new(),
            ubisoft_paths: Vec::new(),
            manual_games: Vec::new(),
            emulator_profiles: Vec::new(),
            include_xbox_game_pass: false,
            discover_drm_free: true,
        }
    }
}

/// Scans all supported storefronts and returns sorted game entries.
pub fn scan_all_games(config: &ScanConfig) -> Vec<GameEntry> {
    scan_all_games_with_progress(config, |_| {})
}

/// Reports storefront and explicitly configured games before slower DRM-free discovery.
pub fn scan_all_games_with_progress(
    config: &ScanConfig,
    on_store_scan: impl FnOnce(&[GameEntry]),
) -> Vec<GameEntry> {
    let mut all = Vec::new();
    if let Ok(mut steam) = SteamAdapter.scan_games(&config.steam_paths) {
        all.append(&mut steam);
    }
    if let Ok(mut gog) = GogAdapter.scan_games(&config.gog_paths) {
        all.append(&mut gog);
    }
    if let Ok(mut epic) = EpicAdapter.scan_games(&config.epic_paths) {
        all.append(&mut epic);
    }
    if let Ok(mut amazon) = AmazonAdapter.scan_games(&config.amazon_paths) {
        all.append(&mut amazon);
    }
    if let Ok(mut ea) = EaAdapter.scan_games(&config.ea_paths) {
        all.append(&mut ea);
    }
    if let Ok(mut ubisoft) = UbisoftAdapter.scan_games(&config.ubisoft_paths) {
        all.append(&mut ubisoft);
    }
    if let Ok(mut xbox) = XboxAdapter.scan_games(&[]) {
        all.append(&mut xbox);
    }
    if let Ok(mut ps) = PlaystationAdapter.scan_games(&[]) {
        all.append(&mut ps);
    }
    for manual_spec in &config.manual_games {
        if let Ok(entry) = ManualAdapter::from_spec(manual_spec) {
            all.push(entry);
        }
    }
    if !config.emulator_profiles.is_empty() {
        let mut seen_paths: std::collections::BTreeSet<String> = all
            .iter()
            .map(|g| discovery::normalize_path_key(&g.install_path))
            .collect();
        for discovered in crate::emulators::scan_emulator_profiles(&config.emulator_profiles) {
            let key = discovery::normalize_path_key(&discovered.entry.install_path);
            if seen_paths.insert(key) {
                all.push(discovered.entry);
            }
        }
    }
    all.sort_by_key(|a| a.title.to_lowercase());
    on_store_scan(&all);
    if config.discover_drm_free {
        let mut seen_paths: std::collections::BTreeSet<String> = all
            .iter()
            .map(|g| discovery::normalize_path_key(&g.install_path))
            .collect();
        for discovered in discovery::discover_drm_free_games_excluding(&all) {
            let key = discovery::normalize_path_key(&discovered.entry.install_path);
            if seen_paths.insert(key) {
                all.push(discovered.entry);
            }
        }
    }
    all.sort_by_key(|a| a.title.to_lowercase());
    all
}

/// Scans only the paths and manual specs explicitly supplied in `config` (skipping host auto-discovery).
pub fn scan_games_isolated(config: &ScanConfig) -> Vec<GameEntry> {
    let mut all = SteamAdapter.scan_paths_only(&config.steam_paths);
    all.extend(GogAdapter.scan_paths_only(&config.gog_paths));
    all.extend(EpicAdapter.scan_paths_only(&config.epic_paths));
    all.extend(AmazonAdapter.scan_paths_only(&config.amazon_paths));
    all.extend(EaAdapter.scan_paths_only(&config.ea_paths));
    all.extend(UbisoftAdapter.scan_paths_only(&config.ubisoft_paths));
    for manual_spec in &config.manual_games {
        if let Ok(entry) = ManualAdapter::from_spec(manual_spec) {
            all.push(entry);
        }
    }
    if !config.emulator_profiles.is_empty() {
        for discovered in crate::emulators::scan_emulator_profiles(&config.emulator_profiles) {
            all.push(discovered.entry);
        }
    }
    all.sort_by_key(|a| a.title.to_lowercase());
    all
}

/// Returns the store adapter implementation for a given `StoreKind`.
pub fn adapter_for(kind: StoreKind) -> Box<dyn StoreAdapter> {
    match kind {
        StoreKind::Steam => Box::new(SteamAdapter),
        StoreKind::Gog => Box::new(GogAdapter),
        StoreKind::Epic => Box::new(EpicAdapter),
        StoreKind::Amazon => Box::new(AmazonAdapter),
        StoreKind::Ea => Box::new(EaAdapter),
        StoreKind::Ubisoft => Box::new(UbisoftAdapter),
        StoreKind::Xbox => Box::new(XboxAdapter),
        StoreKind::Playstation => Box::new(PlaystationAdapter),
        StoreKind::Manual => Box::new(ManualAdapter),
    }
}

/// Sums regular file sizes under `dir` (safely ignoring `Access Denied` entries).
pub fn calculate_dir_size(dir: &Path) -> u64 {
    WalkDir::new(dir)
        .follow_links(false)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

/// Safely joins a Windows `SystemDrive` env var (`"C:"`) with a root-relative subdirectory
/// (`"C:\\XboxGames"` instead of the drive-relative bug `"C:XboxGames"`).
pub(crate) fn join_drive_root(drive: &std::ffi::OsStr, subdir: &str) -> PathBuf {
    let raw = drive.to_string_lossy();
    let trimmed = raw.trim().trim_end_matches(['\\', '/']);
    let base = if trimmed.ends_with(':') {
        format!("{trimmed}\\")
    } else {
        format!("{trimmed}/")
    };
    PathBuf::from(base).join(subdir)
}

/// Dynamically enumerates all mounted fixed local drive roots on Windows (zero hardcoded letters).
pub(crate) fn mounted_fixed_drive_roots() -> Vec<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsString;
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDriveStringsW};
        const DRIVE_FIXED: u32 = 3;

        let mut buf = vec![0u16; 512];
        let len = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) } as usize;
        if len == 0 {
            return Vec::new();
        }
        if len > buf.len() {
            buf.resize(len + 1, 0);
            let _ = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) };
        }

        let mut roots = Vec::new();
        let mut start = 0usize;
        while start < len {
            let Some(rel_nul) = buf[start..].iter().position(|&c| c == 0) else {
                break;
            };
            if rel_nul == 0 {
                break;
            }
            let root_os = OsString::from_wide(&buf[start..start + rel_nul]);
            start += rel_nul + 1;
            let wide: Vec<u16> = root_os.encode_wide().chain(std::iter::once(0)).collect();
            let drive_type = unsafe { GetDriveTypeW(wide.as_ptr()) };
            if drive_type == DRIVE_FIXED {
                roots.push(PathBuf::from(root_os));
            }
        }
        roots
    }
    #[cfg(not(target_os = "windows"))]
    {
        Vec::new()
    }
}

/// Resolves an absolute path and strips any Windows verbatim (`\\?\`) prefix
/// so external launchers and registry entries receive clean OS paths.
pub(crate) fn clean_store_install_path(path: &Path) -> PathBuf {
    let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = abs.to_string_lossy();
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        abs
    }
}

/// Atomically writes `bytes` to `dest`, refusing to overwrite an existing symlink.
pub(crate) fn write_file_atomic_no_symlink(dest: &Path, bytes: &[u8]) -> Result<()> {
    match fs::symlink_metadata(dest) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(ColdShelfError::InvalidPath(format!(
                "refusing to overwrite symbolic link '{}'",
                dest.display()
            )));
        }
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }
    let parent = dest.parent().ok_or_else(|| {
        ColdShelfError::InvalidPath(format!("invalid destination path '{}'", dest.display()))
    })?;
    fs::create_dir_all(parent)?;
    use std::io::Write;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    staged.write_all(bytes)?;
    staged.flush()?;
    staged.persist(dest).map_err(|err| err.error)?;
    Ok(())
}

/// Attempts to locate a primary top-level executable inside a game folder.
pub fn find_candidate_executable(dir: &Path) -> Option<String> {
    let entries = fs::read_dir(dir).ok()?;
    let mut candidates: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_file() {
                return None;
            }
            let name = path.file_name()?.to_str()?;
            let lower = name.to_ascii_lowercase();
            let is_win_exe = lower.ends_with(".exe")
                && !lower.contains("unins")
                && !lower.contains("crash")
                && !lower.contains("redist")
                && lower != "installer.exe";
            let is_linux_sh = lower.ends_with(".sh") || lower.ends_with(".x86_64");
            if is_win_exe || is_linux_sh {
                Some(name.to_owned())
            } else {
                None
            }
        })
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use tempfile::tempdir;

    #[test]
    fn scans_steam_gog_epic_and_amazon_fixtures() {
        let root = tempdir().expect("tempdir");

        // Steam fixture
        let steam_root = root.path().join("Steam");
        let steamapps = steam_root.join("steamapps");
        let steam_game = steamapps.join("common").join("Portal 2");
        fs::create_dir_all(&steam_game).unwrap();
        fs::write(steam_game.join("portal2.exe"), b"MZ-dummy").unwrap();
        fs::write(
            steamapps.join("appmanifest_620.acf"),
            r#"
            "AppState"
            {
                "appid" "620"
                "name" "Portal 2"
                "installdir" "Portal 2"
                "buildid" "14289103"
            }
            "#,
        )
        .unwrap();

        let steam_games = SteamAdapter.scan_paths_only(&[steam_root]);
        assert_eq!(steam_games.len(), 1);
        assert_eq!(steam_games[0].title, "Portal 2");
        assert_eq!(steam_games[0].store_app_id, "620");
        assert_eq!(
            steam_games[0].executable_rel_path.as_deref(),
            Some("portal2.exe")
        );

        // GOG fixture (including integer `version: 1` + `buildId` as real GOG Galaxy emits)
        let gog_root = root.path().join("GOG");
        let gog_game = gog_root.join("Hollow Knight");
        fs::create_dir_all(&gog_game).unwrap();
        fs::write(gog_game.join("hollow_knight.exe"), b"MZ-gog").unwrap();
        fs::write(
            gog_game.join("goggame-1308320804.info"),
            r#"{"gameId":"1308320804","name":"Hollow Knight","buildId":"53611653","version":1,"playTasks":[{"isPrimary":true,"path":"hollow_knight.exe"}]}"#,
        )
        .unwrap();

        let gog_games = GogAdapter.scan_paths_only(&[gog_root]);
        assert_eq!(gog_games.len(), 1);
        assert_eq!(gog_games[0].title, "Hollow Knight");
        assert_eq!(gog_games[0].build_version, "53611653");

        // Epic fixture
        let epic_manifests = root.path().join("EpicManifests");
        let epic_game = root.path().join("EpicGames").join("Celeste");
        fs::create_dir_all(&epic_manifests).unwrap();
        fs::create_dir_all(&epic_game).unwrap();
        fs::write(epic_game.join("Celeste.exe"), b"MZ-epic").unwrap();
        let item_json = serde_json::json!({
            "AppName": "Salt",
            "DisplayName": "Celeste",
            "InstallLocation": epic_game.to_string_lossy(),
            "AppVersionString": "1.4.0.0",
            "LaunchExecutable": "Celeste.exe"
        });
        fs::write(epic_manifests.join("Salt.item"), item_json.to_string()).unwrap();

        let epic_games = EpicAdapter.scan_paths_only(&[epic_manifests]);
        assert_eq!(epic_games.len(), 1);
        assert_eq!(epic_games[0].title, "Celeste");
        assert_eq!(epic_games[0].store_app_id, "Salt");

        // Amazon Games SQLite fixture
        let amz_sql = root.path().join("AmazonSql");
        let amz_game = root.path().join("AmazonGames/10 Second Ninja X");
        fs::create_dir_all(&amz_sql).unwrap();
        fs::create_dir_all(&amz_game).unwrap();
        fs::write(amz_game.join("10SecondNinjaX.exe"), b"MZ-amz").unwrap();

        let conn = Connection::open(amz_sql.join("GameInstallInfo.sqlite")).unwrap();
        conn.execute(
            "CREATE TABLE DbSet (Id TEXT PRIMARY KEY, InstallDirectory TEXT, InstallVersion TEXT, InstallVersionName TEXT, Installed INTEGER, ProductTitle TEXT)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO DbSet (Id, InstallDirectory, InstallVersion, InstallVersionName, Installed, ProductTitle) VALUES (?1, ?2, ?3, ?4, 1, ?5)",
            rusqlite::params![
                "13a0d6e1-fce9-4b6c-9f3a-582a0f04b6b7",
                amz_game.to_string_lossy().to_string(),
                "v1.0",
                "1.0.2",
                "10 Second Ninja X"
            ],
        )
        .unwrap();

        let amz_games = AmazonAdapter.scan_paths_only(&[amz_sql]);
        assert_eq!(amz_games.len(), 1);
        assert_eq!(amz_games[0].store, StoreKind::Amazon);
        assert_eq!(amz_games[0].title, "10 Second Ninja X");
        assert_eq!(amz_games[0].build_version, "1.0.2");
    }
}
