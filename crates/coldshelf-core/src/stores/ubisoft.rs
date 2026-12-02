//! Clean-room Ubisoft Connect / Uplay (`uplay_install.state` / registry) store adapter.

use crate::error::Result;
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, Platform, StoreKind, StoreManifestFormat, StoreManifestRef};
use crate::stores::{
    calculate_dir_size, find_candidate_executable, RestorePostAction, StoreAdapter,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Ubisoft Connect store adapter using local install markers and registry entries.
#[derive(Debug, Default, Clone, Copy)]
pub struct UbisoftAdapter;

impl UbisoftAdapter {
    fn candidate_entries() -> Vec<(PathBuf, Option<String>)> {
        let mut entries = Vec::new();
        #[cfg(target_os = "windows")]
        {
            use crate::stores::mounted_fixed_drive_roots;
            use winreg::enums::HKEY_LOCAL_MACHINE;
            use winreg::RegKey;
            let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
            for key_path in [
                r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs",
                r"SOFTWARE\Ubisoft\Launcher\Installs",
            ] {
                if let Ok(installs_key) = hklm.open_subkey(key_path) {
                    for sub_name in installs_key.enum_keys().flatten() {
                        if let Ok(game_key) = installs_key.open_subkey(&sub_name) {
                            if let Ok(install_dir) = game_key.get_value::<String, _>("InstallDir") {
                                let trimmed = install_dir.trim();
                                if !trimmed.is_empty() {
                                    entries.push((PathBuf::from(trimmed), Some(sub_name)));
                                }
                            }
                        }
                    }
                }
            }
            if let Some(pf86) = std::env::var_os("ProgramFiles(x86)") {
                entries.push((
                    PathBuf::from(pf86).join(r"Ubisoft\Ubisoft Game Launcher\games"),
                    None,
                ));
            }
            if let Some(pf) = std::env::var_os("ProgramFiles") {
                entries.push((
                    PathBuf::from(pf).join(r"Ubisoft\Ubisoft Game Launcher\games"),
                    None,
                ));
            }
            for drive in mounted_fixed_drive_roots() {
                entries.push((drive.join(r"Ubisoft Game Launcher\games"), None));
                entries.push((drive.join("Ubisoft"), None));
            }
        }
        if let Some(home) = dirs::home_dir() {
            entries.push((home.join("Games/Ubisoft"), None));
        }
        entries
    }

    fn has_ubisoft_marker(dir: &Path) -> bool {
        dir.join("uplay_install.state").is_file()
            || dir.join("uplay_install.manifest").is_file()
            || dir.join("upc_install.manifest").is_file()
    }

    fn read_state_app_id(dir: &Path) -> Option<String> {
        let state_path = dir.join("uplay_install.state");
        let raw = fs::read(&state_path).ok()?;
        let text = String::from_utf8_lossy(&raw);
        for line in text.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed
                .strip_prefix("game_id:")
                .or_else(|| trimmed.strip_prefix("product_id:"))
                .or_else(|| trimmed.strip_prefix("uplay_id:"))
            {
                let id = rest.trim().trim_matches('"');
                if !id.is_empty() {
                    return Some(id.to_owned());
                }
            }
        }
        None
    }

    fn scan_game_dir(dir: &Path, registry_id: Option<&str>) -> Option<GameEntry> {
        if !dir.is_dir() {
            return None;
        }
        let lower_dir = dir
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if matches!(
            lower_dir.as_str(),
            "ubisoft game launcher" | "directx" | "vcredist" | "cache" | "logs" | "data"
        ) {
            return None;
        }
        if registry_id.is_none() && !Self::has_ubisoft_marker(dir) {
            return None;
        }
        let dir_name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Ubisoft Game")
            .to_owned();
        let store_app_id = registry_id
            .map(ToOwned::to_owned)
            .or_else(|| Self::read_state_app_id(dir))
            .unwrap_or_else(|| dir_name.clone());

        Some(GameEntry {
            title: dir_name.clone(),
            store: StoreKind::Ubisoft,
            store_app_id,
            build_version: "unknown".to_owned(),
            install_path: dir.to_path_buf(),
            install_dir_name: dir_name,
            executable_rel_path: find_candidate_executable(dir),
            size_bytes: calculate_dir_size(dir),
            platform: Platform::current(),
        })
    }

    /// Scans only the provided Ubisoft root or game directories (without host auto-discovery).
    pub fn scan_paths_only(&self, roots: &[PathBuf]) -> Vec<GameEntry> {
        let entries: Vec<(PathBuf, Option<String>)> =
            roots.iter().cloned().map(|p| (p, None)).collect();
        self.scan_entries(&entries)
    }

    fn normalized_path(path: &Path) -> String {
        path.to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_ascii_lowercase()
    }

    /// One install directory yields one entry; a numeric registry ID wins over a directory-name fallback ID.
    fn push_unique(games: &mut Vec<GameEntry>, seen_ids: &mut BTreeSet<String>, game: GameEntry) {
        let path = Self::normalized_path(&game.install_path);
        if let Some(existing) = games
            .iter_mut()
            .find(|g| Self::normalized_path(&g.install_path) == path)
        {
            let is_numeric = |id: &str| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit());
            if is_numeric(&game.store_app_id) && !is_numeric(&existing.store_app_id) {
                seen_ids.remove(&existing.store_app_id);
                seen_ids.insert(game.store_app_id.clone());
                *existing = game;
            }
            return;
        }
        if seen_ids.insert(game.store_app_id.clone()) {
            games.push(game);
        }
    }

    fn scan_entries(&self, entries: &[(PathBuf, Option<String>)]) -> Vec<GameEntry> {
        let mut games: Vec<GameEntry> = Vec::new();
        let mut seen_ids = BTreeSet::new();

        for (root, reg_id) in entries {
            if !root.is_dir() {
                continue;
            }
            if let Some(direct) = Self::scan_game_dir(root, reg_id.as_deref()) {
                Self::push_unique(&mut games, &mut seen_ids, direct);
                continue;
            }
            let Ok(children) = fs::read_dir(root) else {
                continue;
            };
            for child in children.flatten() {
                let path = child.path();
                if path.is_dir() {
                    if let Some(game) = Self::scan_game_dir(&path, None) {
                        Self::push_unique(&mut games, &mut seen_ids, game);
                    }
                }
            }
        }

        games.sort_by(|a, b| a.title.cmp(&b.title));
        games
    }
}

impl StoreAdapter for UbisoftAdapter {
    fn store_kind(&self) -> StoreKind {
        StoreKind::Ubisoft
    }

    fn detect_libraries(&self) -> Vec<PathBuf> {
        Self::candidate_entries()
            .into_iter()
            .map(|(p, _)| p)
            .filter(|p| p.is_dir())
            .collect()
    }

    fn scan_games(&self, custom_paths: &[PathBuf]) -> Result<Vec<GameEntry>> {
        let mut entries = Self::candidate_entries();
        for p in custom_paths {
            entries.push((p.clone(), None));
        }
        Ok(self.scan_entries(&entries))
    }

    fn prepare_snapshot(&self, game: &GameEntry) -> Result<StoreManifestRef> {
        let mut metadata = BTreeMap::new();
        metadata.insert("uplay_id".to_owned(), game.store_app_id.clone());
        metadata.insert("build_version".to_owned(), game.build_version.clone());

        let mut snapshot_files = Vec::new();
        if game.install_path.join("uplay_install.state").is_file() {
            snapshot_files.push("uplay_install.state".to_owned());
        }

        Ok(StoreManifestRef {
            format: StoreManifestFormat::UbisoftConnect,
            snapshot_files,
            metadata,
        })
    }

    fn register_restored_game(
        &self,
        target_dir: &Path,
        manifest: &ArchiveManifest,
        _snapshot_dir: Option<&Path>,
    ) -> Result<RestorePostAction> {
        let launch_uri = manifest
            .store_manifest
            .metadata
            .get("uplay_id")
            .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()))
            .map(|id| format!("uplay://launch/{id}/0"));

        Ok(RestorePostAction {
            message: format!(
                "Ubisoft Connect title '{}' restored at {}. In Ubisoft Connect, click 'Locate installed game' and select this directory to verify files.",
                manifest.game.title,
                target_dir.display()
            ),
            launch_uri,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn scans_ubisoft_install_state_fixture() {
        let root = tempdir().unwrap();
        let game_dir = root.path().join("Watch Dogs 2");
        fs::create_dir_all(&game_dir).unwrap();
        fs::write(game_dir.join("WatchDogs2.exe"), b"MZ-ubi").unwrap();
        fs::write(game_dir.join("uplay_install.state"), b"game_id: 2688\n").unwrap();

        let games = UbisoftAdapter.scan_paths_only(&[root.path().to_path_buf()]);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].store, StoreKind::Ubisoft);
        assert_eq!(games[0].store_app_id, "2688");
        assert_eq!(games[0].title, "Watch Dogs 2");
        assert_eq!(
            games[0].executable_rel_path.as_deref(),
            Some("WatchDogs2.exe")
        );
    }

    #[test]
    fn registry_id_wins_over_directory_name_for_same_install() {
        let root = tempdir().unwrap();
        let game_dir = root.path().join("Child of Light");
        fs::create_dir_all(&game_dir).unwrap();
        fs::write(game_dir.join("uplay_install.state"), b"\x08\x01binary").unwrap();

        let entries = vec![
            (root.path().to_path_buf(), None),
            (game_dir.clone(), Some("609".to_owned())),
        ];
        let games = UbisoftAdapter.scan_entries(&entries);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].store_app_id, "609");
    }
}
