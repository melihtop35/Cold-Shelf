//! Independent, immutable, versioned save-backup snapshots stored outside game archives.

use crate::cloud_conflict::{detect_cloud_conflicts, CloudConflictContext};
use crate::error::{ColdShelfError, Result};
use crate::model::{GameEntry, ProgressReporter, StoreKind};
use crate::restore::recovery::{
    probe_filesystem_recovery_with_override, RecoveryProbeOverride, RestoreFaultHook,
};
use crate::restore::saves::{
    commit_staged_save_restore_with_recovery, create_original_directory_from_set,
    hash_directory_identity, matches_steam_cloud_path, open_nofollow, path_parts, target_dir,
    target_hash_and_len, CommitSaveArgs, SaveRestorePreview, SaveRestoreResult, SaveSetSummary,
    MAX_FILE, MAX_FILES, MAX_MANIFEST,
};
use crate::stores::discovery::normalize_path_key;
use cap_fs_ext::DirExt;
use cap_std::ambient_authority;
use cap_std::fs::Dir;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{self, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};
use uuid::Uuid;
use walkdir::WalkDir;

pub const SAVE_BACKUP_SPEC_VERSION: &str = "1.0";
pub const SAVE_BACKUP_MANIFEST_FILE: &str = "coldshelf-save-backup.toml";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveBackupManifest {
    pub spec_version: String,
    pub backup_id: String,
    pub created_at: DateTime<Utc>,
    pub created_by: String,
    pub game_key: String,
    pub game_title: String,
    pub store: StoreKind,
    pub store_app_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default)]
    pub save_sets: Vec<SaveBackupSet>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveBackupSet {
    pub source: String,
    pub is_directory: bool,
    pub files: Vec<SaveBackupFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveBackupFile {
    pub relative_path: String,
    pub payload_path: String,
    pub size_bytes: u64,
    pub blake3: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SaveBackupVersionSummary {
    pub backup_id: String,
    pub backup_path: PathBuf,
    pub game_key: String,
    pub game_title: String,
    pub store: StoreKind,
    pub store_app_id: String,
    pub created_at: String,
    pub label: Option<String>,
    pub save_sets: Vec<SaveSetSummary>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_files: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_bytes: u64,
}

fn invalid(message: impl Into<String>) -> ColdShelfError {
    ColdShelfError::InvalidPath(message.into())
}

fn is_reparse_point(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

fn is_reparse_point_cap(meta: &cap_std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use cap_std::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

fn game_key_for_entry(game: &GameEntry) -> String {
    format!("{}:{}", game.store.as_str(), game.store_app_id)
}

fn sanitize_slug(raw: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
        if slug.len() >= 64 {
            break;
        }
    }
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        "game".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn game_folder_name(game: &GameEntry) -> String {
    format!(
        "{}-{}",
        sanitize_slug(&game.title),
        sanitize_slug(&game_key_for_entry(game))
    )
}

fn normalize_label(label: Option<&str>) -> Option<String> {
    let trimmed = label?.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(200).collect())
}

fn open_save_source_file(root: &Dir, rel: &Path) -> Result<cap_std::fs::File> {
    let mut parts = Vec::new();
    for component in rel.components() {
        let Component::Normal(name) = component else {
            return Err(invalid("Invalid save filename"));
        };
        parts.push(name);
    }
    let Some((file_name, dirs)) = parts.split_last() else {
        return Err(invalid("Empty save path"));
    };
    let mut dir = root.try_clone()?;
    for name in dirs {
        let meta = dir.symlink_metadata(name)?;
        if meta.file_type().is_symlink() || is_reparse_point_cap(&meta) || !meta.is_dir() {
            return Err(invalid(format!("Unsafe save subdirectory: {}", rel.display())));
        }
        dir = dir.open_dir_nofollow(name)?;
    }
    let meta = dir.symlink_metadata(file_name)?;
    if meta.file_type().is_symlink() || is_reparse_point_cap(&meta) || !meta.is_file() {
        return Err(invalid(format!("Not a regular save file: {}", rel.display())));
    }
    open_nofollow(&dir, &file_name.to_string_lossy())?
        .ok_or_else(|| invalid(format!("Save file disappeared: {}", rel.display())))
}

fn parse_manifest_bytes(bytes: &[u8]) -> Result<SaveBackupManifest> {
    if bytes.len() as u64 > MAX_MANIFEST {
        return Err(invalid("Save backup manifest is too large"));
    }
    let text = std::str::from_utf8(bytes).map_err(|e| invalid(e.to_string()))?;
    let parsed: SaveBackupManifest = toml::from_str(text)?;
    if parsed.spec_version != SAVE_BACKUP_SPEC_VERSION {
        return Err(ColdShelfError::UnsupportedSpecVersion(parsed.spec_version));
    }
    Ok(parsed)
}

fn read_backup_manifest(backup_dir: &Path) -> Result<(Dir, SaveBackupManifest, Vec<u8>)> {
    let meta = fs::symlink_metadata(backup_dir)?;
    if meta.file_type().is_symlink() || is_reparse_point(&meta) || !meta.is_dir() {
        return Err(invalid("Save backup path must be a regular directory"));
    }
    let dir = Dir::open_ambient_dir(backup_dir, ambient_authority())?;
    let manifest_file = open_nofollow(&dir, SAVE_BACKUP_MANIFEST_FILE)?
        .ok_or_else(|| invalid("Save backup manifest is missing"))?;
    let mut bytes = Vec::new();
    manifest_file
        .take(MAX_MANIFEST + 1)
        .read_to_end(&mut bytes)?;
    let manifest = parse_manifest_bytes(&bytes)?;
    Ok((dir, manifest, bytes))
}

fn summarize_manifest(backup_dir: PathBuf, manifest: &SaveBackupManifest) -> SaveBackupVersionSummary {
    let mut total_files = 0usize;
    let mut total_bytes = 0u64;
    let mut save_sets = Vec::with_capacity(manifest.save_sets.len());
    for set in &manifest.save_sets {
        total_files = total_files.saturating_add(set.files.len());
        for file in &set.files {
            total_bytes = total_bytes.saturating_add(file.size_bytes);
        }
        save_sets.push(SaveSetSummary {
            source: set.source.clone(),
            is_directory: set.is_directory,
            file_count: set.files.len(),
        });
    }
    SaveBackupVersionSummary {
        backup_id: manifest.backup_id.clone(),
        backup_path: backup_dir,
        game_key: manifest.game_key.clone(),
        game_title: manifest.game_title.clone(),
        store: manifest.store,
        store_app_id: manifest.store_app_id.clone(),
        created_at: manifest.created_at.to_rfc3339(),
        label: manifest.label.clone(),
        save_sets,
        total_files,
        total_bytes,
    }
}

/// Creates a new immutable, timestamped, BLAKE3-verified save backup version under `root`.
pub fn create_save_backup(
    root: &Path,
    game: &GameEntry,
    save_paths: &[PathBuf],
    label: Option<&str>,
) -> Result<SaveBackupVersionSummary> {
    create_save_backup_with_progress(root, game, save_paths, label, None)
}

/// Creates a new immutable, timestamped, BLAKE3-verified save backup version under `root`,
/// reporting file progress via `progress`.
pub fn create_save_backup_with_progress(
    root: &Path,
    game: &GameEntry,
    save_paths: &[PathBuf],
    label: Option<&str>,
    progress: Option<&dyn ProgressReporter>,
) -> Result<SaveBackupVersionSummary> {
    if !root.is_absolute()
        || root
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return Err(invalid(
            "Save backup root must be an absolute path without parent traversal",
        ));
    }
    if save_paths.is_empty() {
        return Err(ColdShelfError::InvalidInput(
            "Select at least one save location to back up".into(),
        ));
    }

    let mut unique_sources = BTreeMap::new();
    for source in save_paths {
        if !source.is_absolute()
            || source
                .components()
                .any(|part| matches!(part, Component::ParentDir))
        {
            return Err(invalid(
                "Save source must be an absolute path without parent traversal",
            ));
        }
        let metadata = fs::symlink_metadata(source)?;
        if metadata.file_type().is_symlink()
            || is_reparse_point(&metadata)
            || !(metadata.is_dir() || metadata.is_file())
        {
            return Err(invalid(format!(
                "Save source must be a regular file or directory: {}",
                source.display()
            )));
        }
        let canonical = fs::canonicalize(source)?;
        unique_sources
            .entry(normalize_path_key(&canonical))
            .or_insert_with(|| source.clone());
    }

    let mut prepared_sources = Vec::new();
    let mut total_save_files = 0u64;
    for source in unique_sources.values() {
        let source_text = source
            .to_str()
            .ok_or_else(|| invalid("Save path is not valid UTF-8"))?;
        let metadata = fs::symlink_metadata(source)?;
        if metadata.file_type().is_symlink()
            || is_reparse_point(&metadata)
            || !(metadata.is_dir() || metadata.is_file())
        {
            return Err(invalid(format!(
                "Save source must be a regular file or directory: {source_text}"
            )));
        }
        let parent = source
            .parent()
            .ok_or_else(|| invalid("Save source has no parent"))?;
        let name = source
            .file_name()
            .ok_or_else(|| invalid("Invalid save source"))?;
        let parent_dir = Dir::open_ambient_dir(parent, ambient_authority())?;
        let is_directory = metadata.is_dir();
        let source_root = if is_directory {
            parent_dir.open_dir_nofollow(name)?
        } else {
            parent_dir
        };

        let mut paths = Vec::new();
        if is_directory {
            for entry in WalkDir::new(source).min_depth(1).follow_links(false) {
                let entry = entry?;
                let entry_meta = fs::symlink_metadata(entry.path())?;
                if entry_meta.file_type().is_symlink() || is_reparse_point(&entry_meta) {
                    return Err(invalid(format!(
                        "Unsupported linked save entry: {}",
                        entry.path().display()
                    )));
                }
                if entry_meta.is_file() {
                    paths.push(
                        entry
                            .path()
                            .strip_prefix(source)
                            .map_err(|e| invalid(e.to_string()))?
                            .to_path_buf(),
                    );
                } else if !entry_meta.is_dir() {
                    return Err(invalid(format!(
                        "Unsupported save entry: {}",
                        entry.path().display()
                    )));
                }
            }
            paths.sort();
        } else {
            paths.push(PathBuf::from(name));
        }

        if paths.is_empty() {
            return Err(invalid(format!("No save files found in {source_text}")));
        }
        if paths.len() > MAX_FILES {
            return Err(invalid("Save set contains too many files"));
        }
        total_save_files += paths.len() as u64;
        prepared_sources.push((source_text.to_owned(), is_directory, source_root, paths));
    }

    let game_dir = root.join(game_folder_name(game));
    fs::create_dir_all(&game_dir)?;

    let backup_id = Uuid::new_v4().to_string();
    let created_at = Utc::now();
    let temp_dir = game_dir.join(format!(".tmp-{}", backup_id));
    let files_dir = temp_dir.join("files");
    fs::create_dir_all(&files_dir)?;

    if let Some(reporter) = progress {
        reporter.on_progress("backing_up_saves", 0, total_save_files, "");
    }
    let mut copied_count = 0u64;

    let build = (|| -> Result<SaveBackupManifest> {
        let mut sets = Vec::new();
        for (source_text, is_directory, source_root, paths) in prepared_sources {
            let mut set_files = Vec::new();
            let mut total_size = 0u64;
            for rel_path in paths {
                let mut parts = Vec::new();
                for component in rel_path.components() {
                    let Component::Normal(part) = component else {
                        return Err(invalid("Invalid save filename"));
                    };
                    let part_str = part
                        .to_str()
                        .ok_or_else(|| invalid("Save filename is not UTF-8"))?;
                    if part_str.contains('\\') {
                        return Err(invalid("Save filename contains a backslash"));
                    }
                    parts.push(part_str);
                }
                let relative = parts.join("/");
                path_parts(&relative)?;

                let mut input = open_save_source_file(&source_root, &rel_path)?;
                let payload_name = format!("save-{}.bin", Uuid::new_v4());
                let payload_full = files_dir.join(&payload_name);
                let out_file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&payload_full)?;
                let mut output = BufWriter::new(out_file);
                let mut hasher = blake3::Hasher::new();
                let mut buffer = vec![0u8; 256 * 1024];
                let mut size = 0u64;
                loop {
                    let count = input.read(&mut buffer)?;
                    if count == 0 {
                        break;
                    }
                    output.write_all(&buffer[..count])?;
                    hasher.update(&buffer[..count]);
                    size = size
                        .checked_add(count as u64)
                        .ok_or_else(|| invalid("Save file too large"))?;
                    if size > MAX_FILE || total_size.saturating_add(size) > MAX_FILE {
                        return Err(invalid("Save set exceeds size limit"));
                    }
                }
                output.flush()?;
                output
                    .into_inner()
                    .map_err(|e| e.into_error())?
                    .sync_all()?;
                total_size += size;
                copied_count += 1;
                if let Some(reporter) = progress {
                    reporter.on_progress("backing_up_saves", copied_count, total_save_files, &relative);
                }
                set_files.push(SaveBackupFile {
                    relative_path: relative,
                    payload_path: format!("files/{payload_name}"),
                    size_bytes: size,
                    blake3: hasher.finalize().to_hex().to_string(),
                });
            }
            sets.push(SaveBackupSet {
                source: source_text,
                is_directory,
                files: set_files,
            });
        }

        let manifest = SaveBackupManifest {
            spec_version: SAVE_BACKUP_SPEC_VERSION.to_owned(),
            backup_id: backup_id.clone(),
            created_at,
            created_by: format!("coldshelf-core/{}", env!("CARGO_PKG_VERSION")),
            game_key: game_key_for_entry(game),
            game_title: game.title.clone(),
            store: game.store,
            store_app_id: game.store_app_id.clone(),
            label: normalize_label(label),
            save_sets: sets,
        };
        let toml_text = toml::to_string_pretty(&manifest)?;
        let mut manifest_file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(temp_dir.join(SAVE_BACKUP_MANIFEST_FILE))?;
        manifest_file.write_all(toml_text.as_bytes())?;
        manifest_file.sync_all()?;
        Ok(manifest)
    })();

    let manifest = match build {
        Ok(manifest) => manifest,
        Err(error) => {
            let _ = fs::remove_dir_all(&temp_dir);
            return Err(error);
        }
    };

    let short_id: String = backup_id.chars().filter(|c| *c != '-').take(8).collect();
    let final_dir = game_dir.join(format!(
        "{}-{}",
        created_at.format("%Y%m%dT%H%M%SZ"),
        short_id
    ));
    if let Err(error) = fs::rename(&temp_dir, &final_dir) {
        let _ = fs::remove_dir_all(&temp_dir);
        return Err(error.into());
    }

    Ok(summarize_manifest(final_dir, &manifest))
}

/// Lists immutable save-backup versions under `root`, optionally filtered by `game_key`, newest-first.
pub fn list_save_backups(
    root: &Path,
    game_key: Option<&str>,
) -> Result<Vec<SaveBackupVersionSummary>> {
    let root_dir = match fs::symlink_metadata(root) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || is_reparse_point(&meta) || !meta.is_dir() {
                return Err(invalid("Save backup root must be a regular directory"));
            }
            Dir::open_ambient_dir(root, ambient_authority())?
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };

    let expected_key = game_key.map(str::trim).filter(|s| !s.is_empty());
    let mut entries = Vec::new();
    let mut scanned = 0usize;

    for game_entry in root_dir.entries()? {
        if scanned >= MAX_FILES {
            break;
        }
        let game_entry = game_entry?;
        let game_name = game_entry.file_name();
        let Ok(game_meta) = root_dir.symlink_metadata(&game_name) else {
            continue;
        };
        if game_meta.file_type().is_symlink()
            || is_reparse_point_cap(&game_meta)
            || !game_meta.is_dir()
        {
            continue;
        }
        let Ok(game_dir) = root_dir.open_dir_nofollow(&game_name) else {
            continue;
        };
        for version_entry in game_dir.entries()? {
            if scanned >= MAX_FILES {
                break;
            }
            scanned += 1;
            let version_entry = version_entry?;
            let version_name = version_entry.file_name();
            if version_name.to_string_lossy().starts_with(".tmp-") {
                continue;
            }
            let Ok(ver_meta) = game_dir.symlink_metadata(&version_name) else {
                continue;
            };
            if ver_meta.file_type().is_symlink()
                || is_reparse_point_cap(&ver_meta)
                || !ver_meta.is_dir()
            {
                continue;
            }
            let version_path = root.join(&game_name).join(&version_name);
            let Ok((_, manifest, _)) = read_backup_manifest(&version_path) else {
                continue;
            };
            if expected_key.is_some_and(|key| manifest.game_key != key) {
                continue;
            }
            entries.push((manifest.created_at, manifest.backup_id.clone(), summarize_manifest(version_path, &manifest)));
        }
    }

    entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    Ok(entries.into_iter().map(|(_, _, summary)| summary).collect())
}

/// Inspects a single save-backup version directory and optionally validates `expected_backup_id`.
pub fn inspect_save_backup(
    backup_dir: &Path,
    expected_backup_id: Option<&str>,
) -> Result<SaveBackupVersionSummary> {
    let (_, manifest, _) = read_backup_manifest(backup_dir)?;
    if expected_backup_id.is_some_and(|expected| manifest.backup_id != expected) {
        return Err(invalid("Save backup changed; inspect it again"));
    }
    Ok(summarize_manifest(backup_dir.to_path_buf(), &manifest))
}

/// Creates the original save directory recorded in `backup_dir` set `index` when its parent exists.
pub fn create_original_save_backup_directory(
    backup_dir: &Path,
    index: usize,
    expected_backup_id: &str,
) -> Result<PathBuf> {
    let (_, manifest, _) = read_backup_manifest(backup_dir)?;
    if manifest.backup_id != expected_backup_id {
        return Err(invalid("Save backup changed; inspect it again"));
    }
    let set = manifest
        .save_sets
        .get(index)
        .ok_or_else(|| invalid("Save set not found"))?;
    create_original_directory_from_set(&set.source, set.is_directory)
}

struct PreparedBackupRestore {
    stage: tempfile::TempDir,
    target: Dir,
    preview: SaveRestorePreview,
    originals: Vec<Option<blake3::Hash>>,
    file_blake3s: Vec<String>,
    backup_id: String,
}

fn open_payload_file(backup_root: &Dir, payload_path: &str) -> Result<cap_std::fs::File> {
    let name = payload_path
        .strip_prefix("files/")
        .ok_or_else(|| invalid("Invalid save backup payload path"))?;
    if !name.starts_with("save-")
        || !name.ends_with(".bin")
        || name.contains('/')
        || name.contains('\\')
    {
        return Err(invalid("Invalid save backup payload name"));
    }
    let files_dir = backup_root.open_dir_nofollow("files")?;
    open_nofollow(&files_dir, name)?
        .ok_or_else(|| invalid(format!("Save backup payload is missing: {name}")))
}

fn prepare_backup_restore(
    backup_dir: &Path,
    index: usize,
    target: &Path,
    cloud_ctx: Option<&CloudConflictContext>,
    probe_override: Option<&RecoveryProbeOverride>,
) -> Result<PreparedBackupRestore> {
    let (backup_root, manifest, manifest_bytes) = read_backup_manifest(backup_dir)?;
    let set = manifest
        .save_sets
        .get(index)
        .ok_or_else(|| invalid("Save set not found"))?;
    if set.files.is_empty()
        || set.files.len() > MAX_FILES
        || (!set.is_directory && set.files.len() != 1)
    {
        return Err(invalid("Invalid save set file count"));
    }
    let target_handle = target_dir(target)?;
    let stage = tempfile::tempdir()?;
    let mut hasher = blake3::Hasher::new();
    hasher.update(&manifest_bytes);
    hasher.update(&index.to_le_bytes());
    hasher.update(target.to_string_lossy().as_bytes());
    hash_directory_identity(&target_handle, &mut hasher)?;

    let mut files = Vec::new();
    let mut file_blake3s = Vec::new();
    let mut conflicts = Vec::new();
    let mut originals = Vec::new();
    let mut names = HashSet::new();
    let mut used_payloads = HashSet::new();
    let mut total_size = 0u64;
    let mut conflict_bytes = 0u64;

    for (number, file) in set.files.iter().enumerate() {
        let parts = path_parts(&file.relative_path)?;
        let name_key = if cfg!(windows) {
            file.relative_path.to_lowercase()
        } else {
            file.relative_path.clone()
        };
        if !names.insert(name_key) || !used_payloads.insert(&file.payload_path) {
            return Err(invalid("Duplicate saved file or backup payload"));
        }
        if file.size_bytes > MAX_FILE {
            return Err(invalid("Save file exceeds size limit"));
        }
        total_size = total_size
            .checked_add(file.size_bytes)
            .ok_or_else(|| invalid("Save set is too large"))?;
        if total_size > MAX_FILE {
            return Err(invalid("Save set exceeds size limit"));
        }

        let mut reader = open_payload_file(&backup_root, &file.payload_path)?.take(file.size_bytes + 1);
        let mut output = fs::File::create(stage.path().join(number.to_string()))?;
        let mut digest = blake3::Hasher::new();
        let mut buffer = [0u8; 65536];
        let mut total = 0u64;
        loop {
            let n = reader.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            total += n as u64;
            digest.update(&buffer[..n]);
            output.write_all(&buffer[..n])?;
        }
        let actual_hex = digest.finalize().to_hex().to_string();
        if total != file.size_bytes || actual_hex != file.blake3 {
            return Err(invalid(format!(
                "Save backup checksum mismatch: {}",
                file.relative_path
            )));
        }
        output.sync_all()?;

        hasher.update(&(file.relative_path.len() as u64).to_le_bytes());
        hasher.update(file.relative_path.as_bytes());
        let original_info = target_hash_and_len(&target_handle, &parts)?;
        let original = original_info.map(|(h, _)| h);
        if let Some((hash, len)) = original_info {
            conflicts.push(file.relative_path.clone());
            conflict_bytes = conflict_bytes.saturating_add(len);
            hasher.update(b"existing");
            hasher.update(hash.as_bytes());
        } else {
            hasher.update(b"missing");
        }
        originals.push(original);
        file_blake3s.push(actual_hex);
        files.push(file.relative_path.clone());
    }

    let mut sorted: Vec<_> = if cfg!(windows) {
        files.iter().map(|path| path.to_lowercase()).collect()
    } else {
        files.clone()
    };
    sorted.sort();
    if sorted
        .windows(2)
        .any(|pair| pair[1].starts_with(&(pair[0].clone() + "/")))
    {
        return Err(invalid("A saved file overlaps another file's directory"));
    }

    let steam_cloud_path = manifest.store == StoreKind::Steam
        && matches_steam_cloud_path(target, &manifest.store_app_id);
    let cloud_report = cloud_ctx.map(|base_ctx| {
        let mut ctx = base_ctx.clone();
        ctx.title = manifest.game_title.clone();
        ctx.store = manifest.store;
        ctx.store_app_id = manifest.store_app_id.clone();
        ctx.target = target.to_path_buf();
        ctx.restore_files = files.clone();
        ctx.steam_cloud_path = steam_cloud_path;
        detect_cloud_conflicts(&ctx)
    });

    let recovery = probe_filesystem_recovery_with_override(
        target,
        total_size.saturating_add(conflict_bytes),
        conflict_bytes,
        true,
        probe_override,
    );

    Ok(PreparedBackupRestore {
        stage,
        target: target_handle,
        preview: SaveRestorePreview {
            source: set.source.clone(),
            target: target.to_path_buf(),
            files,
            conflicts,
            steam_cloud_path,
            token: hasher.finalize().to_hex().to_string(),
            cloud_report,
            recovery,
        },
        originals,
        file_blake3s,
        backup_id: manifest.backup_id,
    })
}

/// Verifies a save-backup set's payloads and previews destination files and conflicts without modifying `target`.
pub fn preview_save_backup_restore(
    backup_dir: &Path,
    index: usize,
    target: &Path,
) -> Result<SaveRestorePreview> {
    preview_save_backup_restore_with_context(
        backup_dir,
        index,
        target,
        &CloudConflictContext::default(),
    )
}

/// Verifies a save-backup set's payloads and previews destination files and local cloud-conflict signals.
pub fn preview_save_backup_restore_with_context(
    backup_dir: &Path,
    index: usize,
    target: &Path,
    context: &CloudConflictContext,
) -> Result<SaveRestorePreview> {
    Ok(prepare_backup_restore(backup_dir, index, target, Some(context), None)?.preview)
}

/// Restores a verified save-backup set into `target`, preserving conflicting originals in a safety directory.
pub fn restore_save_backup(
    backup_dir: &Path,
    index: usize,
    target: &Path,
    expected_token: &str,
) -> Result<SaveRestoreResult> {
    restore_save_backup_with_recovery(backup_dir, index, target, expected_token, None, None, None)
}

/// Restores a verified save-backup set into `target` with durable recovery journaling.
pub fn restore_save_backup_with_journal(
    backup_dir: &Path,
    index: usize,
    target: &Path,
    expected_token: &str,
    journal_base: &Path,
) -> Result<SaveRestoreResult> {
    restore_save_backup_with_recovery(
        backup_dir,
        index,
        target,
        expected_token,
        Some(journal_base),
        None,
        None,
    )
}

pub fn restore_save_backup_with_recovery(
    backup_dir: &Path,
    index: usize,
    target: &Path,
    expected_token: &str,
    journal_base: Option<&Path>,
    hook: Option<&dyn RestoreFaultHook>,
    probe_override: Option<&RecoveryProbeOverride>,
) -> Result<SaveRestoreResult> {
    let prepared = prepare_backup_restore(backup_dir, index, target, None, probe_override)?;
    if prepared.preview.token != expected_token {
        return Err(invalid(
            "Save backup or target changed after preview; inspect again",
        ));
    }
    commit_staged_save_restore_with_recovery(CommitSaveArgs {
        root: &prepared.target,
        target,
        stage: prepared.stage.path(),
        files: &prepared.preview.files,
        file_blake3s: &prepared.file_blake3s,
        conflicts: &prepared.preview.conflicts,
        originals: &prepared.originals,
        recovery: &prepared.preview.recovery,
        source: backup_dir,
        archive_id: Some(&prepared.backup_id),
        save_set_index: index,
        save_source_kind: "backup",
        journal_base,
        hook,
    })
}

/// Explicitly deletes a single immutable save-backup version strictly contained under `root`.
pub fn delete_save_backup(
    root: &Path,
    backup_dir: &Path,
    expected_backup_id: &str,
) -> Result<()> {
    let root_meta = fs::symlink_metadata(root)?;
    if root_meta.file_type().is_symlink() || is_reparse_point(&root_meta) || !root_meta.is_dir() {
        return Err(invalid("Save backup root must be a regular directory"));
    }
    let backup_meta = fs::symlink_metadata(backup_dir)?;
    if backup_meta.file_type().is_symlink()
        || is_reparse_point(&backup_meta)
        || !backup_meta.is_dir()
    {
        return Err(invalid("Save backup path must be a regular directory"));
    }

    let canonical_root = fs::canonicalize(root)?;
    let canonical_backup = fs::canonicalize(backup_dir)?;
    if canonical_backup == canonical_root || !canonical_backup.starts_with(&canonical_root) {
        return Err(invalid(
            "Refusing to delete a save backup outside the configured backup root",
        ));
    }

    let (_, manifest, _) = read_backup_manifest(&canonical_backup)?;
    if manifest.backup_id != expected_backup_id {
        return Err(invalid("Save backup changed; inspect it again"));
    }

    fs::remove_dir_all(&canonical_backup)?;
    Ok(())
}
