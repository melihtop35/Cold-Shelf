//! Multi-Game Vault (`coldshelf-vault.toml`) reader, atomic writer, and batch packager.

use crate::archive::{pack_archive_with_saves, ArchiveJobOptions};
use crate::error::{ColdShelfError, Result};
use crate::iso::sanitize_slug;
use crate::model::{GameEntry, MediaPreset, ProgressReporter, StoreKind};
use crate::storage::assert_eligible_archive_target;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use uuid::Uuid;

pub const VAULT_MANIFEST_FILENAME: &str = "coldshelf-vault.toml";
pub const VAULT_SPEC_VERSION: &str = "1.2";

/// Single archived game entry inside `coldshelf-vault.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultGameRecord {
    pub archive_id: String,
    pub title: String,
    pub store: StoreKind,
    pub store_app_id: String,
    pub build_version: String,
    pub rel_dir: String,
    pub original_size_bytes: u64,
    pub compressed_size_bytes: u64,
    pub archived_at: DateTime<Utc>,
}

/// Root manifest for a Multi-Game Vault (`coldshelf-vault.toml`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultManifest {
    pub spec_version: String,
    pub vault_id: String,
    pub vault_label: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub created_by: String,
    #[serde(default)]
    pub games: Vec<VaultGameRecord>,
}

/// IPC-friendly summary of one game archived inside a Multi-Game Vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VaultGameSummary {
    pub archive_id: String,
    pub title: String,
    pub store: StoreKind,
    pub store_app_id: String,
    pub build_version: String,
    pub rel_dir: String,
    pub full_path: PathBuf,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub original_size_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub compressed_size_bytes: u64,
    pub archived_at: DateTime<Utc>,
}

/// Compact summary returned by `inspect_vault`, `MediaWatcher`, and `StorageVolume`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VaultSummary {
    pub vault_id: String,
    pub vault_label: String,
    pub root_path: PathBuf,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub game_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_original_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_compressed_bytes: u64,
    pub games: Vec<VaultGameSummary>,
}

/// Result returned by `pack_games_into_vault`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VaultPackResult {
    pub vault_id: String,
    pub vault_label: String,
    pub vault_root: PathBuf,
    pub packed_games: Vec<VaultGameSummary>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_original_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_compressed_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_games_in_vault: usize,
}

/// Loads and validates `coldshelf-vault.toml` inside `vault_root`.
pub fn load_vault_manifest(vault_root: &Path) -> Result<VaultManifest> {
    let manifest_path = vault_root.join(VAULT_MANIFEST_FILENAME);
    let raw = fs::read_to_string(&manifest_path)?;
    let parsed: VaultManifest = toml::from_str(&raw)?;
    if parsed.spec_version != VAULT_SPEC_VERSION {
        return Err(ColdShelfError::UnsupportedSpecVersion(parsed.spec_version));
    }
    Ok(parsed)
}

/// Atomically writes `coldshelf-vault.toml` via a sibling `.tmp` file.
pub fn write_vault_manifest_atomic(vault_root: &Path, manifest: &VaultManifest) -> Result<()> {
    fs::create_dir_all(vault_root)?;
    let dest = vault_root.join(VAULT_MANIFEST_FILENAME);
    let tmp = vault_root.join(format!("{VAULT_MANIFEST_FILENAME}.tmp"));
    let text = toml::to_string_pretty(manifest)?;
    fs::write(&tmp, text)?;
    if dest.exists() {
        let _ = fs::remove_file(&dest);
    }
    fs::rename(&tmp, &dest)?;
    Ok(())
}

/// Finds the nearest ColdShelf Vault root directory containing `coldshelf-vault.toml`
/// by inspecting `archive_path` and up to three parent directories.
pub fn find_vault_root_for_archive(archive_path: &Path) -> Option<PathBuf> {
    let mut cur = Some(archive_path);
    for _ in 0..4 {
        let dir = cur?;
        if dir.join(VAULT_MANIFEST_FILENAME).is_file() {
            return Some(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    None
}

/// Removes a game identified by `archive_id` from `coldshelf-vault.toml`.
/// When the last game is removed, deletes `coldshelf-vault.toml` and removes the
/// `games` directory if it is empty. Returns `true` if the manifest was modified.
pub fn remove_game_from_vault(vault_root: &Path, archive_id: &str) -> Result<bool> {
    let manifest_path = vault_root.join(VAULT_MANIFEST_FILENAME);
    if !manifest_path.is_file() {
        return Ok(false);
    }
    let mut manifest = load_vault_manifest(vault_root)?;
    let before = manifest.games.len();
    manifest.games.retain(|g| g.archive_id != archive_id);
    if manifest.games.len() == before {
        return Ok(false);
    }

    if manifest.games.is_empty() {
        let _ = fs::remove_file(&manifest_path);
        let _ = fs::remove_dir(vault_root.join("games"));
    } else {
        manifest.updated_at = Utc::now();
        write_vault_manifest_atomic(vault_root, &manifest)?;
    }
    Ok(true)
}

/// Inspects a Multi-Game Vault directory and resolves full paths to every contained game archive.
pub fn inspect_vault(vault_root: &Path) -> Result<VaultSummary> {
    let manifest = load_vault_manifest(vault_root)?;
    let mut total_original_bytes = 0u64;
    let mut total_compressed_bytes = 0u64;
    let games = manifest
        .games
        .iter()
        .filter(|rec| vault_root.join(&rec.rel_dir).join("coldshelf.toml").is_file())
        .map(|rec| {
            total_original_bytes = total_original_bytes.saturating_add(rec.original_size_bytes);
            total_compressed_bytes =
                total_compressed_bytes.saturating_add(rec.compressed_size_bytes);
            VaultGameSummary {
                archive_id: rec.archive_id.clone(),
                title: rec.title.clone(),
                store: rec.store,
                store_app_id: rec.store_app_id.clone(),
                build_version: rec.build_version.clone(),
                rel_dir: rec.rel_dir.clone(),
                full_path: vault_root.join(&rec.rel_dir),
                original_size_bytes: rec.original_size_bytes,
                compressed_size_bytes: rec.compressed_size_bytes,
                archived_at: rec.archived_at,
            }
        })
        .collect::<Vec<_>>();

    Ok(VaultSummary {
        vault_id: manifest.vault_id,
        vault_label: manifest.vault_label,
        root_path: vault_root.to_path_buf(),
        game_count: games.len(),
        total_original_bytes,
        total_compressed_bytes,
        games,
    })
}

fn resolve_game_rel_dir(manifest: &VaultManifest, vault_root: &Path, game: &GameEntry) -> String {
    if let Some(existing) = manifest
        .games
        .iter()
        .find(|g| g.store == game.store && g.store_app_id == game.store_app_id)
    {
        return existing.rel_dir.clone();
    }

    let base_slug = sanitize_slug(&game.title);
    let candidate = format!("games/{base_slug}");
    let collision = manifest.games.iter().any(|g| g.rel_dir == candidate)
        || vault_root.join(&candidate).exists();

    if !collision {
        return candidate;
    }

    let app_slug = sanitize_slug(&game.store_app_id);
    let mut idx = 1usize;
    loop {
        let next = if idx == 1 {
            format!("games/{base_slug}-{app_slug}")
        } else {
            format!("games/{base_slug}-{app_slug}-{idx}")
        };
        if !manifest.games.iter().any(|g| g.rel_dir == next) && !vault_root.join(&next).exists() {
            return next;
        }
        idx += 1;
    }
}

/// Configuration for packing or appending multiple games into a Multi-Game Vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultPackOptions {
    pub vault_root: PathBuf,
    pub vault_label: String,
    pub games: Vec<GameEntry>,
    pub compression_level: i32,
    pub parity_redundancy_pct: Option<u8>,
    pub enforce_removable_policy: bool,
}

/// Packs or appends multiple games into a writable Multi-Game Vault (`coldshelf-vault.toml`).
pub fn pack_games_into_vault(
    options: &VaultPackOptions,
    progress: Option<&dyn ProgressReporter>,
    cancel: Option<&AtomicBool>,
) -> Result<VaultPackResult> {
    pack_games_into_vault_with_saves(options, &Default::default(), progress, cancel)
}

pub fn pack_games_into_vault_with_saves(
    options: &VaultPackOptions,
    save_paths: &std::collections::BTreeMap<String, Vec<PathBuf>>,
    progress: Option<&dyn ProgressReporter>,
    cancel: Option<&AtomicBool>,
) -> Result<VaultPackResult> {
    let vault_root = &options.vault_root;
    let vault_label = &options.vault_label;
    let games = &options.games;
    let compression_level = options.compression_level;
    let parity_redundancy_pct = options.parity_redundancy_pct;
    let enforce_removable_policy = options.enforce_removable_policy;
    if games.is_empty() {
        return Err(ColdShelfError::InvalidPath(
            "Select at least one game to pack into the Multi-Game Vault.".to_owned(),
        ));
    }
    let game_keys: std::collections::HashSet<_> = games.iter().map(crate::vault_planner::game_key).collect();
    if save_paths.keys().any(|key| !game_keys.contains(key)) {
        return Err(ColdShelfError::InvalidInput("Save selection refers to a game outside the vault".into()));
    }
    if let Some(blocked) = games.iter().find(|g| !g.is_archivable()) {
        return Err(ColdShelfError::StoreError(format!(
            "Archiving is currently disabled for {} titles ('{}') or OS-protected packages to prevent platform compatibility issues.",
            blocked.store.as_str(),
            blocked.title
        )));
    }
    if enforce_removable_policy {
        assert_eligible_archive_target(vault_root)?;
    }

    let resolved_root = crate::storage::resolve_archive_path(vault_root)?;
    for game in games {
        let source = crate::storage::resolve_archive_path(&game.install_path)?;
        if resolved_root.starts_with(&source) || source.starts_with(&resolved_root) {
            return Err(ColdShelfError::InvalidPath(
                "Vault destination overlaps a source game directory.".to_owned(),
            ));
        }
    }
    if vault_root.exists()
        && !vault_root.join(VAULT_MANIFEST_FILENAME).is_file()
        && (!vault_root.is_dir() || fs::read_dir(vault_root)?.next().is_some())
    {
        return Err(ColdShelfError::InvalidPath(format!(
            "Vault destination is not empty: {}", vault_root.display()
        )));
    }
    fs::create_dir_all(vault_root.join("games"))?;

    let mut manifest = if vault_root.join(VAULT_MANIFEST_FILENAME).is_file() {
        let mut loaded = load_vault_manifest(vault_root)?;
        let trimmed = vault_label.trim();
        if !trimmed.is_empty() {
            loaded.vault_label = trimmed.to_owned();
        }
        loaded
    } else {
        let now = Utc::now();
        let trimmed = vault_label.trim();
        VaultManifest {
            spec_version: VAULT_SPEC_VERSION.to_owned(),
            vault_id: Uuid::new_v4().to_string(),
            vault_label: if trimmed.is_empty() {
                "ColdShelf Vault".to_owned()
            } else {
                trimmed.to_owned()
            },
            created_at: now,
            updated_at: now,
            created_by: format!("coldshelf-core/{}", env!("CARGO_PKG_VERSION")),
            games: Vec::new(),
        }
    };

    let mut packed_games = Vec::with_capacity(games.len());
    for (idx, game) in games.iter().enumerate() {
        if let Some(cb) = progress {
            cb.on_progress(
                "vault_packing",
                idx as u64,
                games.len() as u64,
                &game.title,
            );
        }

        let rel_dir = resolve_game_rel_dir(&manifest, vault_root, game);
        let staging_root = vault_root
            .join("games")
            .join(format!(".staging_{}", Uuid::new_v4()));
        fs::create_dir_all(&staging_root)?;

        let packed_res = pack_archive_with_saves(
            game,
            &ArchiveJobOptions {
                source_dir: game.install_path.clone(),
                output_dir: staging_root.clone(),
                media_preset: MediaPreset::SingleDrive,
                custom_volume_bytes: None,
                max_chunk_bytes: None,
                compression_level,
                emit_iso: false,
                parity_redundancy_pct,
                extra_files: Vec::new(),
                extra_notes: Default::default(),
            },
            save_paths.get(&crate::vault_planner::game_key(game)).map(Vec::as_slice).unwrap_or(&[]),
            progress,
            cancel,
        );

        let packed = match packed_res {
            Ok(res) => res,
            Err(err) => {
                let _ = fs::remove_dir_all(&staging_root);
                return Err(err);
            }
        };

        let staged_vol1 = packed.output_paths.first().cloned().ok_or_else(|| {
            ColdShelfError::InvalidPath("Archive produced no Volume 1 output.".to_owned())
        })?;
        let dest_dir = vault_root.join(&rel_dir);
        if dest_dir.exists() {
            fs::remove_dir_all(&dest_dir)?;
        }
        fs::rename(&staged_vol1, &dest_dir)?;
        let _ = fs::remove_dir_all(&staging_root);

        let now = Utc::now();
        let rec = VaultGameRecord {
            archive_id: packed.archive_id.clone(),
            title: game.title.clone(),
            store: game.store,
            store_app_id: game.store_app_id.clone(),
            build_version: game.build_version.clone(),
            rel_dir: rel_dir.clone(),
            original_size_bytes: packed.original_size_bytes,
            compressed_size_bytes: packed.compressed_size_bytes,
            archived_at: now,
        };

        manifest
            .games
            .retain(|g| !(g.store == game.store && g.store_app_id == game.store_app_id));
        manifest.games.push(rec.clone());
        manifest.updated_at = now;
        write_vault_manifest_atomic(vault_root, &manifest)?;

        packed_games.push(VaultGameSummary {
            archive_id: rec.archive_id,
            title: rec.title,
            store: rec.store,
            store_app_id: rec.store_app_id,
            build_version: rec.build_version,
            rel_dir: rec.rel_dir,
            full_path: dest_dir,
            original_size_bytes: rec.original_size_bytes,
            compressed_size_bytes: rec.compressed_size_bytes,
            archived_at: rec.archived_at,
        });
    }

    let total_original_bytes = manifest
        .games
        .iter()
        .map(|g| g.original_size_bytes)
        .fold(0u64, u64::saturating_add);
    let total_compressed_bytes = manifest
        .games
        .iter()
        .map(|g| g.compressed_size_bytes)
        .fold(0u64, u64::saturating_add);

    Ok(VaultPackResult {
        vault_id: manifest.vault_id,
        vault_label: manifest.vault_label,
        vault_root: vault_root.to_path_buf(),
        packed_games,
        total_original_bytes,
        total_compressed_bytes,
        total_games_in_vault: manifest.games.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Platform;
    use tempfile::tempdir;

    #[test]
    fn vault_preserves_save_selection_only_for_the_matching_game() {
        let tmp = tempdir().unwrap();
        let saves = tmp.path().join("saves");
        fs::create_dir(&saves).unwrap();
        fs::write(saves.join("slot.sav"), b"progress").unwrap();
        let mut games = Vec::new();
        for id in ["first", "second"] {
            let dir = tmp.path().join(id);
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("game.dat"), b"game").unwrap();
            games.push(GameEntry {
                title: id.into(), store: StoreKind::Manual, store_app_id: id.into(),
                build_version: "1".into(), install_path: dir, install_dir_name: id.into(),
                executable_rel_path: None, size_bytes: 4, platform: Platform::current(),
            });
        }
        let selection = [(crate::vault_planner::game_key(&games[0]), vec![saves])].into_iter().collect();
        let options = VaultPackOptions {
            vault_root: tmp.path().join("vault"), vault_label: "Vault".into(), games,
            compression_level: 1, parity_redundancy_pct: None, enforce_removable_policy: false,
        };
        let result = pack_games_into_vault_with_saves(&options, &selection, None, None).unwrap();
        let first = &result.packed_games[0].full_path;
        let second = &result.packed_games[1].full_path;
        assert_eq!(crate::restore::saves::list_save_sets(first).unwrap().len(), 1);
        assert!(crate::restore::saves::list_save_sets(second).unwrap().is_empty());
    }

    #[test]
    fn creates_and_appends_multi_game_vault_atomically() {
        let tmp = tempdir().unwrap();
        let g1_dir = tmp.path().join("GameOne");
        let g2_dir = tmp.path().join("GameTwo");
        fs::create_dir_all(&g1_dir).unwrap();
        fs::create_dir_all(&g2_dir).unwrap();
        fs::write(g1_dir.join("alpha.bin"), b"ALPHA-DATA").unwrap();
        fs::write(g2_dir.join("beta.bin"), b"BETA-DATA").unwrap();

        let g1 = GameEntry {
            title: "Alpha Quest".to_owned(),
            store: StoreKind::Manual,
            store_app_id: "alpha".to_owned(),
            build_version: "1.0".to_owned(),
            install_path: g1_dir,
            install_dir_name: "GameOne".to_owned(),
            executable_rel_path: None,
            size_bytes: 10,
            platform: Platform::current(),
        };
        let g2 = GameEntry {
            title: "Beta Quest".to_owned(),
            store: StoreKind::Gog,
            store_app_id: "beta".to_owned(),
            build_version: "2.0".to_owned(),
            install_path: g2_dir,
            install_dir_name: "GameTwo".to_owned(),
            executable_rel_path: None,
            size_bytes: 9,
            platform: Platform::current(),
        };

        let vault_root = tmp.path().join("VaultDrive");
        let res1 = pack_games_into_vault(
            &VaultPackOptions {
                vault_root: vault_root.clone(),
                vault_label: "Vault #01".to_owned(),
                games: vec![g1],
                compression_level: 1,
                parity_redundancy_pct: None,
                enforce_removable_policy: false,
            },
            None,
            None,
        )
        .unwrap();
        assert_eq!(res1.total_games_in_vault, 1);

        // Append second game without overwriting Game 1
        let res2 = pack_games_into_vault(
            &VaultPackOptions {
                vault_root: vault_root.clone(),
                vault_label: "Vault #01".to_owned(),
                games: vec![g2],
                compression_level: 1,
                parity_redundancy_pct: None,
                enforce_removable_policy: false,
            },
            None,
            None,
        )
        .unwrap();
        assert_eq!(res2.total_games_in_vault, 2);
        assert_eq!(res2.vault_id, res1.vault_id);

        let inspected = inspect_vault(&vault_root).unwrap();
        assert_eq!(inspected.game_count, 2);
        assert!(inspected.games[0].full_path.join("coldshelf.toml").is_file());
        assert!(inspected.games[1].full_path.join("coldshelf.toml").is_file());
    }

    #[test]
    fn blocks_vault_packing_for_xbox_and_playstation() {
        let tmp = tempdir().unwrap();
        let g_dir = tmp.path().join("ConsoleTitle");
        let protected_xbox_dir = tmp.path().join("WindowsApps").join("ConsoleTitle");
        fs::create_dir_all(&g_dir).unwrap();
        fs::create_dir_all(&protected_xbox_dir).unwrap();
        fs::write(g_dir.join("game.bin"), b"DATA").unwrap();
        fs::write(protected_xbox_dir.join("game.bin"), b"DATA").unwrap();

        for (blocked_store, install_path) in [
            (StoreKind::Playstation, g_dir),
            (StoreKind::Xbox, protected_xbox_dir),
        ] {
            let game = GameEntry {
                title: "Blocked Vault Title".to_owned(),
                store: blocked_store,
                store_app_id: "blk-1".to_owned(),
                build_version: "1.0".to_owned(),
                install_path,
                install_dir_name: "ConsoleTitle".to_owned(),
                executable_rel_path: None,
                size_bytes: 4,
                platform: Platform::current(),
            };
            let err = pack_games_into_vault(
                &VaultPackOptions {
                    vault_root: tmp.path().join("Vault"),
                    vault_label: "Blocked".to_owned(),
                    games: vec![game],
                    compression_level: 1,
                    parity_redundancy_pct: None,
                    enforce_removable_policy: false,
                },
                None,
                None,
            )
            .unwrap_err();
            assert!(matches!(err, ColdShelfError::StoreError(_)));
        }
    }
}
