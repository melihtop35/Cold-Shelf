//! Read-only Xbox PC (`XboxGames/*/Content/MicrosoftGame.config`) catalog adapter.
//!
//! Strictly catalog-only: never reads protected `WindowsApps` containers and explicitly
//! disables archiving, vault packing, and restore registration to prevent compatibility issues.

use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::model::{GameEntry, Platform, StoreKind, StoreManifestRef};
use crate::stores::{RestorePostAction, StoreAdapter};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Read-only Xbox store adapter for listing installed `XboxGames` titles in the Unified Library.
#[derive(Debug, Default, Clone, Copy)]
pub struct XboxAdapter;

fn extract_attr(slice: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=\"");
    let pos = slice.find(&needle)?;
    let rest = &slice[pos + needle.len()..];
    let end = rest.find('"')?;
    let val = rest[..end].trim();
    if val.is_empty() {
        None
    } else {
        Some(
            val.replace("&amp;", "&")
                .replace("&quot;", "\"")
                .replace("&apos;", "'"),
        )
    }
}

fn extract_element_attr(xml: &str, tag: &str, attr: &str) -> Option<String> {
    let open = format!("<{tag}");
    let start = xml.find(&open)?;
    let end = xml[start..].find('>')?;
    extract_attr(&xml[start..start + end + 1], attr)
}

impl XboxAdapter {
    fn default_xbox_roots() -> Vec<PathBuf> {
        let mut roots = Vec::new();
        #[cfg(target_os = "windows")]
        {
            if let Some(sys_drive) = std::env::var_os("SystemDrive") {
                roots.push(PathBuf::from(sys_drive).join("XboxGames"));
            }
        }
        roots
    }

    fn scan_game_dir(dir: &Path) -> Option<GameEntry> {
        let config_path = dir.join("Content").join("MicrosoftGame.config");
        if !config_path.is_file() {
            return None;
        }
        let xml = fs::read_to_string(&config_path).ok()?;
        let dir_name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Xbox Game")
            .to_owned();
        let store_app_id =
            extract_element_attr(&xml, "Identity", "Name").unwrap_or_else(|| dir_name.clone());
        let title = extract_element_attr(&xml, "ShellVisuals", "DefaultDisplayName")
            .unwrap_or_else(|| dir_name.clone());
        let build_version = extract_element_attr(&xml, "Identity", "Version")
            .unwrap_or_else(|| "unknown".to_owned());

        Some(GameEntry {
            title,
            store: StoreKind::Xbox,
            store_app_id,
            build_version,
            install_path: dir.to_path_buf(),
            install_dir_name: dir_name,
            executable_rel_path: None,
            size_bytes: 0,
            platform: Platform::current(),
        })
    }

    /// Scans only the provided XboxGames root or game directories (read-only catalog).
    pub fn scan_paths_only(&self, roots: &[PathBuf]) -> Vec<GameEntry> {
        let mut games = Vec::new();
        let mut seen_ids = BTreeSet::new();

        for root in roots {
            if !root.is_dir() {
                continue;
            }
            if let Some(direct) = Self::scan_game_dir(root) {
                if seen_ids.insert(direct.store_app_id.clone()) {
                    games.push(direct);
                }
                continue;
            }
            let Ok(children) = fs::read_dir(root) else {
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

impl StoreAdapter for XboxAdapter {
    fn store_kind(&self) -> StoreKind {
        StoreKind::Xbox
    }

    fn detect_libraries(&self) -> Vec<PathBuf> {
        Self::default_xbox_roots()
            .into_iter()
            .filter(|p| p.is_dir())
            .collect()
    }

    fn scan_games(&self, custom_paths: &[PathBuf]) -> Result<Vec<GameEntry>> {
        let mut roots = self.detect_libraries();
        roots.extend(custom_paths.iter().cloned());
        Ok(self.scan_paths_only(&roots))
    }

    fn prepare_snapshot(&self, _game: &GameEntry) -> Result<StoreManifestRef> {
        Err(ColdShelfError::StoreError(
            "Archiving and restoring are currently disabled for Xbox titles.".to_owned(),
        ))
    }

    fn register_restored_game(
        &self,
        _target_dir: &Path,
        _manifest: &ArchiveManifest,
        _snapshot_dir: Option<&Path>,
    ) -> Result<RestorePostAction> {
        Err(ColdShelfError::StoreError(
            "Archiving and restoring are currently disabled for Xbox titles.".to_owned(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn scans_xbox_microsoft_game_config_and_blocks_archiving() {
        let root = tempdir().unwrap();
        let game_dir = root.path().join("Halo Infinite");
        let content_dir = game_dir.join("Content");
        fs::create_dir_all(&content_dir).unwrap();
        fs::write(
            content_dir.join("MicrosoftGame.config"),
            r#"<?xml version="1.0" encoding="utf-8"?>
            <Game configVersion="1">
                <Identity Name="Microsoft.254428597CFE2" Publisher="CN=Microsoft" Version="1.0.0.0"/>
                <ShellVisuals DefaultDisplayName="Halo Infinite" PublisherDisplayName="Xbox Game Studios"/>
            </Game>"#,
        )
        .unwrap();

        let games = XboxAdapter.scan_paths_only(&[root.path().to_path_buf()]);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].store, StoreKind::Xbox);
        assert_eq!(games[0].store_app_id, "Microsoft.254428597CFE2");
        assert_eq!(games[0].title, "Halo Infinite");
        assert!(XboxAdapter.prepare_snapshot(&games[0]).is_err());
    }
}
