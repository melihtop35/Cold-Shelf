//! Streaming zstd -> tar extraction, preflight preview, and durable `restore_archive` orchestration.

use super::recovery::{
    are_on_same_filesystem, clear_readonly_if_needed_path, collect_missing_dirs_deepest_first,
    hash_file_blake3, is_reparse_or_symlink, is_reparse_or_symlink_cap,
    probe_filesystem_recovery_with_override, remove_workspace_with_progress, write_operation_plan,
    write_record_raw, BeginRestoreOperation, OperationPlan, PendingRestoreOperation,
    PlannedRestoreFile, PlannedStoreFile, RecoveryProbeOverride, RestoreFaultHook,
    RestoreHookPoint, RestoreOperation, RestoreOperationStage, RestoreRecoveryPreflight,
    RestoreRecoveryStrategy,
};
use super::source::{sanitize_rel_str, VolumeProvider, VolumeSource};
use super::store_register::register_restored_with_store;
#[cfg(test)]
use super::target_resolver::try_free_bytes_for_path;
use super::verify::{map_stream_err, parse_checksums_b3, run_with_readahead_chunk_reader};
use super::{RestoreJobOptions, RestoreResult};
use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::model::{ProgressReporter, StoreKind};
use cap_fs_ext::DirExt;
use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};
use chrono::Utc;
use std::collections::{BTreeMap, HashMap, HashSet};
#[cfg(not(target_os = "windows"))]
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use uuid::Uuid;

const RESTORE_COPY_BUFFER_BYTES: usize = 1024 * 1024;
const MAX_EXTRACT_WRITE_BUFFER_BYTES: usize = 4 * 1024 * 1024;
const MIN_EXTRACT_WRITE_BUFFER_BYTES: usize = 64 * 1024;
const MAX_PREVIEW_CHECKSUM_BYTES: u64 = 32 * 1024 * 1024;
const MAX_PREVIEW_CONFLICTS: usize = 500;
const MAX_GAME_ORIGINAL_HASH_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GameRestorePreview {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub file_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub conflict_count: usize,
    pub conflicts: Vec<String>,
    pub recovery: RestoreRecoveryPreflight,
}

/// Read-only snapshot of conflicts, free space, and recovery support for a game restore.
pub fn preview_game_restore(volume: &Path, destination: &Path) -> Result<GameRestorePreview> {
    preview_game_restore_with_progress(volume, destination, None, None)
}

pub fn preview_game_restore_with_override(
    volume: &Path,
    destination: &Path,
    probe_override: Option<&RecoveryProbeOverride>,
) -> Result<GameRestorePreview> {
    preview_game_restore_with_progress(volume, destination, probe_override, None)
}

#[derive(Default)]
struct PreviewDirNode {
    files: Vec<(String, String)>,
    subdirs: BTreeMap<String, PreviewDirNode>,
    total_files: usize,
}

#[cfg(target_os = "windows")]
type PreviewLookupKey = String;
#[cfg(not(target_os = "windows"))]
type PreviewLookupKey = OsString;

#[cfg(target_os = "windows")]
fn preview_lookup_key_str(name: &str) -> PreviewLookupKey {
    name.to_lowercase()
}

#[cfg(not(target_os = "windows"))]
fn preview_lookup_key_str(name: &str) -> PreviewLookupKey {
    OsString::from(name)
}

#[cfg(target_os = "windows")]
fn preview_lookup_key_os(name: &std::ffi::OsStr) -> PreviewLookupKey {
    name.to_string_lossy().to_lowercase()
}

#[cfg(not(target_os = "windows"))]
fn preview_lookup_key_os(name: &std::ffi::OsStr) -> PreviewLookupKey {
    name.to_os_string()
}

fn build_preview_tree(files: &BTreeMap<String, String>) -> Result<PreviewDirNode> {
    let mut root = PreviewDirNode::default();
    for path in files.keys() {
        let components: Vec<_> = Path::new(path).components().collect();
        if components.is_empty() {
            return Err(ColdShelfError::InvalidPath(format!(
                "unsafe restore path '{path}'"
            )));
        }
        let mut dir_parts = Vec::with_capacity(components.len() - 1);
        for component in &components[..components.len() - 1] {
            let Component::Normal(name) = component else {
                return Err(ColdShelfError::InvalidPath(format!(
                    "unsafe restore path '{path}'"
                )));
            };
            dir_parts.push(
                name.to_str()
                    .ok_or_else(|| ColdShelfError::InvalidPath(format!("unsafe restore path '{path}'")))?
                    .to_owned(),
            );
        }
        let Some(Component::Normal(file_os)) = components.last() else {
            return Err(ColdShelfError::InvalidPath(format!(
                "unsafe restore path '{path}'"
            )));
        };
        let file_name = file_os
            .to_str()
            .ok_or_else(|| ColdShelfError::InvalidPath(format!("unsafe restore path '{path}'")))?
            .to_owned();

        let mut node = &mut root;
        node.total_files += 1;
        for part in dir_parts {
            node = node.subdirs.entry(part).or_default();
            node.total_files += 1;
        }
        node.files.push((file_name, path.clone()));
    }
    Ok(root)
}

struct ConflictScanState<'a> {
    conflict_count: usize,
    conflict_bytes: u64,
    conflicts: Vec<String>,
    checked_files: u64,
    total_files: u64,
    last_reported: u64,
    progress: Option<&'a dyn ProgressReporter>,
}

impl ConflictScanState<'_> {
    fn maybe_report(&mut self, item: &str, force: bool) {
        let Some(reporter) = self.progress else {
            return;
        };
        if force
            || self.checked_files == self.total_files
            || self.checked_files.saturating_sub(self.last_reported) >= 64
        {
            self.last_reported = self.checked_files;
            reporter.on_progress(
                "scanning_conflicts",
                self.checked_files,
                self.total_files,
                item,
            );
        }
    }
}

fn scan_preview_dir(
    dir: &Dir,
    node: &PreviewDirNode,
    state: &mut ConflictScanState<'_>,
) -> Result<()> {
    let needed_files: HashSet<PreviewLookupKey> = node
        .files
        .iter()
        .map(|(name, _)| preview_lookup_key_str(name))
        .collect();
    let needed_subdirs: HashSet<PreviewLookupKey> = node
        .subdirs
        .keys()
        .map(|name| preview_lookup_key_str(name))
        .collect();

    let mut present_files: HashMap<PreviewLookupKey, Option<u64>> =
        HashMap::with_capacity(needed_files.len());
    let mut present_subdirs: HashSet<PreviewLookupKey> =
        HashSet::with_capacity(needed_subdirs.len());

    if !needed_files.is_empty() || !needed_subdirs.is_empty() {
        for entry_res in dir.entries()? {
            let entry = entry_res?;
            let os_name = entry.file_name();
            let key = preview_lookup_key_os(&os_name);
            if needed_files.contains(&key) {
                let len = entry.metadata().ok().map(|meta| meta.len());
                present_files.insert(key.clone(), len);
            }
            if needed_subdirs.contains(&key) {
                present_subdirs.insert(key);
            }
        }
    }

    for (file_name, full_rel_path) in &node.files {
        let key = preview_lookup_key_str(file_name);
        match present_files.get(&key) {
            Some(Some(len)) => {
                state.conflict_count += 1;
                state.conflict_bytes = state.conflict_bytes.saturating_add(*len);
                state.conflicts.push(full_rel_path.clone());
            }
            Some(None) => match dir.symlink_metadata(file_name) {
                Ok(meta) => {
                    state.conflict_count += 1;
                    state.conflict_bytes = state.conflict_bytes.saturating_add(meta.len());
                    state.conflicts.push(full_rel_path.clone());
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            },
            None => {
                #[cfg(target_os = "windows")]
                if !file_name.is_ascii() {
                    match dir.symlink_metadata(file_name) {
                        Ok(meta) => {
                            state.conflict_count += 1;
                            state.conflict_bytes = state.conflict_bytes.saturating_add(meta.len());
                            state.conflicts.push(full_rel_path.clone());
                        }
                        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                        Err(error) => return Err(error.into()),
                    }
                }
            }
        }
        state.checked_files += 1;
        state.maybe_report(full_rel_path, false);
    }

    for (subdir_name, child_node) in &node.subdirs {
        let key = preview_lookup_key_str(subdir_name);
        let might_exist = present_subdirs.contains(&key) || {
            #[cfg(target_os = "windows")]
            {
                !subdir_name.is_ascii()
            }
            #[cfg(not(target_os = "windows"))]
            {
                false
            }
        };
        if !might_exist {
            state.checked_files += child_node.total_files as u64;
            state.maybe_report(subdir_name, true);
            continue;
        }
        match dir.open_dir_nofollow(subdir_name) {
            Ok(child_dir) => scan_preview_dir(&child_dir, child_node, state)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                state.checked_files += child_node.total_files as u64;
                state.maybe_report(subdir_name, true);
            }
            Err(error) => return Err(error.into()),
        }
    }

    Ok(())
}

/// Read-only snapshot of conflicts, free space, and recovery support for a game restore,
/// reporting scan stages to an optional `ProgressReporter`.
pub fn preview_game_restore_with_progress(
    volume: &Path,
    destination: &Path,
    probe_override: Option<&RecoveryProbeOverride>,
    progress: Option<&dyn ProgressReporter>,
) -> Result<GameRestorePreview> {
    if volume.as_os_str().is_empty() || destination.as_os_str().is_empty() {
        return Err(ColdShelfError::InvalidInput(
            "Restore source and destination are required".into(),
        ));
    }
    if let Some(reporter) = progress {
        reporter.on_progress("reading_checksums", 0, 0, ".coldshelf/checksums.b3");
    }
    let source = VolumeSource::open_path(volume)?;
    let manifest = source.read_manifest()?;
    if manifest.volume.index != 1 {
        return Err(ColdShelfError::InvalidInput(
            "Restore preview requires volume 1".into(),
        ));
    }
    let mut raw = Vec::new();
    source
        .open_reader(".coldshelf/checksums.b3")?
        .take(MAX_PREVIEW_CHECKSUM_BYTES + 1)
        .read_to_end(&mut raw)?;
    if raw.len() as u64 > MAX_PREVIEW_CHECKSUM_BYTES {
        return Err(ColdShelfError::InvalidInput(
            "Restore checksum list is too large to preview".into(),
        ));
    }
    let files = parse_checksums_b3(&raw)?;
    let tree = build_preview_tree(&files)?;
    let destination = std::path::absolute(destination)?;
    let parent = destination.parent().ok_or_else(|| {
        ColdShelfError::InvalidPath("restore destination must not be a filesystem root".into())
    })?;
    let name = destination
        .file_name()
        .ok_or_else(|| ColdShelfError::InvalidPath("invalid restore destination".into()))?;
    let total_files = files.len() as u64;
    if let Some(reporter) = progress {
        reporter.on_progress("scanning_conflicts", 0, total_files, "");
    }
    let target = match Dir::open_ambient_dir(parent, ambient_authority()) {
        Ok(parent) => match parent.open_dir_nofollow(name) {
            Ok(dir) => Some(dir),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let mut scan_state = ConflictScanState {
        conflict_count: 0,
        conflict_bytes: 0,
        conflicts: Vec::new(),
        checked_files: 0,
        total_files,
        last_reported: 0,
        progress,
    };
    if let Some(target) = target {
        scan_preview_dir(&target, &tree, &mut scan_state)?;
    } else {
        scan_state.checked_files = total_files;
        scan_state.maybe_report("", true);
    }
    scan_state.conflicts.sort();
    scan_state.conflicts.truncate(MAX_PREVIEW_CONFLICTS);
    if let Some(reporter) = progress {
        let dest_str = destination.to_string_lossy();
        reporter.on_progress("probing_filesystem", total_files, total_files, &dest_str);
    }
    let recovery = probe_filesystem_recovery_with_override(
        &destination,
        manifest.archive.original_size_bytes,
        scan_state.conflict_bytes,
        false,
        probe_override,
    );
    Ok(GameRestorePreview {
        file_count: files.len(),
        conflict_count: scan_state.conflict_count,
        conflicts: scan_state.conflicts,
        recovery,
    })
}

pub(crate) struct StreamVerifyArgs<'a> {
    pub volume_one_path: &'a Path,
    pub vol1_manifest: &'a ArchiveManifest,
    pub expected_checksums: &'a BTreeMap<String, String>,
    pub volume_provider: &'a dyn VolumeProvider,
    pub progress: Option<&'a dyn ProgressReporter>,
    pub cancel: Option<&'a AtomicBool>,
    pub extract_to: Option<&'a Path>,
    pub verify_files: bool,
    pub hook: Option<&'a dyn RestoreFaultHook>,
}

/// Shared streaming verification + optional file extraction over `run_with_readahead_chunk_reader`.
pub(crate) fn stream_verify_and_maybe_extract(
    args: StreamVerifyArgs<'_>,
) -> Result<(usize, usize)> {
    let StreamVerifyArgs {
        volume_one_path,
        vol1_manifest,
        expected_checksums,
        volume_provider,
        progress,
        cancel,
        extract_to,
        verify_files,
        hook,
    } = args;
    let phase = if extract_to.is_some() {
        "restoring"
    } else {
        "verifying"
    };

    run_with_readahead_chunk_reader(
        volume_one_path,
        vol1_manifest,
        volume_provider,
        progress,
        cancel,
        phase,
        |chunk_reader| {
            let zstd_decoder = zstd::Decoder::new(chunk_reader)?;
            let mut tar_archive = tar::Archive::new(zstd_decoder);
            let mut processed_files = 0usize;
            let mut buf = vec![0u8; RESTORE_COPY_BUFFER_BYTES];
            let mut stream_io_err: Option<io::Error> = None;

            {
                let entries = match tar_archive.entries() {
                    Ok(e) => Some(e),
                    Err(err) => {
                        stream_io_err = Some(err);
                        None
                    }
                };

                if let Some(entries) = entries {
                    for entry_res in entries {
                        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                            return Err(ColdShelfError::Cancelled);
                        }
                        let mut entry = match entry_res {
                            Ok(e) => e,
                            Err(err) => {
                                stream_io_err = Some(err);
                                break;
                            }
                        };
                        let entry_type = entry.header().entry_type();
                        let rel_raw = match entry.path() {
                            Ok(p) => p.to_string_lossy().replace('\\', "/"),
                            Err(err) => {
                                stream_io_err = Some(err);
                                break;
                            }
                        };
                        let clean_rel = sanitize_rel_str(&rel_raw)?;

                        if entry_type.is_dir() {
                            if let Some(dest) = extract_to {
                                fs::create_dir_all(dest.join(&clean_rel))?;
                            }
                            continue;
                        }
                        if !entry_type.is_file() {
                            return Err(ColdShelfError::InvalidPath(format!(
                                "unsupported non-regular tar entry '{clean_rel}'"
                            )));
                        }

                        if let Some(h) = hook {
                            h.on_point(&RestoreHookPoint::DuringStaging {
                                file_index: processed_files,
                            })?;
                        }

                        let mut out_file = if let Some(dest) = extract_to {
                            let out_path = dest.join(&clean_rel);
                            if let Some(parent) = out_path.parent() {
                                fs::create_dir_all(parent)?;
                            }
                            let raw_file = File::create(out_path)?;
                            let declared_len = entry.header().size().unwrap_or(0) as usize;
                            let buf_cap = declared_len.clamp(
                                MIN_EXTRACT_WRITE_BUFFER_BYTES,
                                MAX_EXTRACT_WRITE_BUFFER_BYTES,
                            );
                            Some(BufWriter::with_capacity(buf_cap, raw_file))
                        } else {
                            None
                        };

                        let mut hasher = blake3::Hasher::new();
                        loop {
                            let n = match entry.read(&mut buf) {
                                Ok(n) => n,
                                Err(err) => {
                                    stream_io_err = Some(err);
                                    break;
                                }
                            };
                            if n == 0 {
                                break;
                            }
                            if let Some(ref mut f) = out_file {
                                f.write_all(&buf[..n])?;
                            }
                            if verify_files {
                                hasher.update(&buf[..n]);
                            }
                        }
                        if stream_io_err.is_some() {
                            break;
                        }
                        if let Some(ref mut f) = out_file {
                            f.flush()?;
                        }

                        if verify_files {
                            let actual = hasher.finalize().to_hex().to_string();
                            let expected = expected_checksums.get(&clean_rel).ok_or_else(|| {
                                ColdShelfError::InvalidPath(format!(
                                    "file '{clean_rel}' missing from checksums.b3"
                                ))
                            })?;
                            if &actual != expected {
                                return Err(ColdShelfError::ChecksumMismatch {
                                    path: clean_rel,
                                    expected: expected.clone(),
                                    actual,
                                });
                            }
                        }

                        processed_files += 1;
                    }
                }
            }

            if let Some(err) = stream_io_err {
                let pipe_err = tar_archive.into_inner().finish().into_inner().take_error();
                return Err(pipe_err.unwrap_or_else(|| map_stream_err(err, cancel)));
            }

            let mut zstd_decoder = tar_archive.into_inner();
            if let Err(err) = io::copy(&mut zstd_decoder, &mut io::sink()) {
                let pipe_err = zstd_decoder.finish().into_inner().take_error();
                return Err(pipe_err.unwrap_or_else(|| map_stream_err(err, cancel)));
            }

            if verify_files && processed_files != expected_checksums.len() {
                return Err(ColdShelfError::ChecksumMismatch {
                    path: "<file-count>".to_owned(),
                    expected: expected_checksums.len().to_string(),
                    actual: processed_files.to_string(),
                });
            }

            Ok(processed_files)
        },
    )
}

/// Verifies pre-flight free space on the target drive before staging/extracting an archive.
#[cfg(test)]
pub(crate) fn check_restore_free_space(destination: &Path, required_bytes: u64) -> Result<()> {
    if required_bytes == 0 {
        return Ok(());
    }
    if let Some(available_bytes) = try_free_bytes_for_path(destination) {
        if available_bytes < required_bytes {
            return Err(ColdShelfError::InsufficientSpace {
                target_path: destination.display().to_string(),
                required_bytes,
                available_bytes,
                estimated_payload_bytes: required_bytes,
                estimated_parity_bytes: 0,
                metadata_margin_bytes: 0,
            });
        }
    }
    Ok(())
}

fn map_restore_io_err(path: &Path, err: io::Error) -> ColdShelfError {
    if err.kind() == io::ErrorKind::PermissionDenied {
        ColdShelfError::PermissionDenied {
            path: path.display().to_string(),
            detail: err.to_string(),
        }
    } else {
        ColdShelfError::Io(err)
    }
}

fn steam_acf_target_path(target_dir: &Path, manifest: &ArchiveManifest) -> Option<PathBuf> {
    if manifest.game.store != StoreKind::Steam {
        return None;
    }
    let appid = &manifest.game.store_app_id;
    if appid.is_empty() || !appid.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let acf_name = format!("appmanifest_{appid}.acf");
    let steamapps_dir = target_dir
        .parent()
        .filter(|p| p.file_name().is_some_and(|n| n == "common"))
        .and_then(|common| common.parent())
        .map(Path::to_path_buf);
    Some(match steamapps_dir {
        Some(dir) if dir.is_dir() => dir.join(&acf_name),
        _ => target_dir.parent().unwrap_or(target_dir).join(&acf_name),
    })
}

struct BuildGamePlanArgs<'a> {
    operation_id: &'a str,
    manifest: &'a ArchiveManifest,
    expected_checksums: &'a BTreeMap<String, String>,
    workspace: &'a Path,
    stage_path: &'a Path,
    destination: &'a Path,
    destination_existed_before: bool,
    register_with_store: bool,
    progress: Option<&'a dyn ProgressReporter>,
}

fn build_game_operation_plan(args: BuildGamePlanArgs<'_>) -> Result<OperationPlan> {
    let BuildGamePlanArgs {
        operation_id,
        manifest,
        expected_checksums,
        workspace,
        stage_path,
        destination,
        destination_existed_before,
        register_with_store,
        progress,
    } = args;
    let mut rel_files = Vec::new();
    for entry in walkdir::WalkDir::new(stage_path).min_depth(1) {
        let entry = entry.map_err(|err| ColdShelfError::InvalidPath(err.to_string()))?;
        let relative = entry.path().strip_prefix(stage_path).map_err(|err| {
            ColdShelfError::InvalidPath(format!("invalid staged restore path: {err}"))
        })?;
        let rel_posix = relative.to_string_lossy().replace('\\', "/");
        if entry.file_type().is_dir() {
            continue;
        }
        if !entry.file_type().is_file() {
            return Err(ColdShelfError::InvalidPath(format!(
                "unsupported staged restore entry '{rel_posix}'"
            )));
        }
        rel_files.push(rel_posix);
    }
    rel_files.sort();

    let created_dirs =
        collect_missing_dirs_deepest_first(destination, rel_files.iter().map(String::as_str));

    let total_plan_files = rel_files.len() as u64;
    if let Some(reporter) = progress {
        reporter.on_progress("preparing_backup", 0, total_plan_files, "");
    }

    let mut files = Vec::with_capacity(rel_files.len());
    for (idx, rel_posix) in rel_files.iter().enumerate() {
        let staged_file = stage_path.join(rel_posix);
        let expected_blake3 = match expected_checksums.get(rel_posix) {
            Some(digest) => digest.clone(),
            None => hash_file_blake3(&staged_file)?,
        };

        // Check destination path safely without following symlinks/junctions
        let mut cur = destination.to_path_buf();
        let mut existed_before = false;
        let mut original_size_bytes = None;
        let mut original_blake3 = None;
        let components: Vec<_> = Path::new(rel_posix).components().collect();
        for (idx, comp) in components.iter().enumerate() {
            let Component::Normal(seg) = comp else {
                return Err(ColdShelfError::InvalidPath(format!(
                    "unsafe restore path '{rel_posix}'"
                )));
            };
            cur.push(seg);
            match fs::symlink_metadata(&cur) {
                Ok(meta) => {
                    if is_reparse_or_symlink(&meta) {
                        return Err(ColdShelfError::InvalidPath(format!(
                            "refusing to overwrite symbolic link or junction '{rel_posix}'"
                        )));
                    }
                    if idx + 1 < components.len() {
                        if !meta.is_dir() {
                            return Err(ColdShelfError::InvalidPath(format!(
                                "cannot create directory under existing file '{}'",
                                cur.display()
                            )));
                        }
                    } else {
                        if meta.is_dir() {
                            return Err(ColdShelfError::InvalidPath(format!(
                                "cannot overwrite existing directory with file '{rel_posix}'"
                            )));
                        }
                        existed_before = true;
                        original_size_bytes = Some(meta.len());
                        if meta.len() <= MAX_GAME_ORIGINAL_HASH_BYTES {
                            original_blake3 = Some(hash_file_blake3(&cur)?);
                        }
                    }
                }
                Err(err) if err.kind() == io::ErrorKind::NotFound => break,
                Err(err) => return Err(map_restore_io_err(destination, err)),
            }
        }

        files.push(PlannedRestoreFile {
            rel_path: rel_posix.clone(),
            expected_blake3,
            existed_before,
            original_blake3,
            original_size_bytes,
        });
        if let Some(reporter) = progress {
            let done = (idx + 1) as u64;
            if done == 1 || done.is_multiple_of(16) || done == total_plan_files {
                reporter.on_progress("preparing_backup", done, total_plan_files, rel_posix);
            }
        }
    }

    let mut store_files = Vec::new();
    if register_with_store {
        if let Some(acf_path) = steam_acf_target_path(destination, manifest) {
            let existed_before = match fs::symlink_metadata(&acf_path) {
                Ok(meta) => {
                    if is_reparse_or_symlink(&meta) {
                        return Err(ColdShelfError::InvalidPath(format!(
                            "refusing to overwrite symbolic link '{}'",
                            acf_path.display()
                        )));
                    }
                    meta.is_file()
                }
                Err(err) if err.kind() == io::ErrorKind::NotFound => false,
                Err(err) => return Err(err.into()),
            };
            let backup_name = acf_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("appmanifest.acf")
                .to_owned();
            let original_blake3 = if existed_before {
                let store_backup_dir = workspace.join("store_backup");
                fs::create_dir_all(&store_backup_dir)?;
                let bkp = store_backup_dir.join(&backup_name);
                fs::copy(&acf_path, &bkp)?;
                Some(hash_file_blake3(&bkp)?)
            } else {
                None
            };
            store_files.push(PlannedStoreFile {
                path: acf_path,
                existed_before,
                backup_name,
                original_blake3,
            });
        }
    }

    Ok(OperationPlan {
        version: 1,
        operation_id: operation_id.to_owned(),
        kind: "game".to_owned(),
        archive_id: Some(manifest.archive_id.clone()),
        destination: destination.to_path_buf(),
        destination_existed_before,
        created_dirs,
        files,
        store_files,
    })
}

fn open_destination_parent(root: &Dir, path: &Path) -> Result<Dir> {
    let mut dir = root.try_clone()?;
    for component in path.components() {
        let Component::Normal(name) = component else {
            return Err(ColdShelfError::InvalidPath(format!(
                "unsafe restore path '{}'",
                path.display()
            )));
        };
        match dir.create_dir(name) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err.into()),
        }
        dir = dir.open_dir_nofollow(name)?;
    }
    Ok(dir)
}

fn install_planned_game_files(
    plan: &OperationPlan,
    workspace: &Path,
    strategy: RestoreRecoveryStrategy,
    cancel: Option<&AtomicBool>,
    progress: Option<&dyn ProgressReporter>,
    hook: Option<&dyn RestoreFaultHook>,
    mut on_progress: impl FnMut(usize, usize),
) -> Result<usize> {
    let stage_path = workspace.join("stage");
    let backup_path = workspace.join("backup");
    let staged_dir = Dir::open_ambient_dir(&stage_path, ambient_authority())?;
    let destination_dir = Dir::open_ambient_dir(&plan.destination, ambient_authority())?;
    let use_backup = strategy == RestoreRecoveryStrategy::BackupAndRollback;

    let mut installed = 0usize;
    let mut backed_up = 0usize;
    let total_files = plan.files.len() as u64;
    if let Some(reporter) = progress {
        reporter.on_progress("backing_up_and_installing", 0, total_files, "");
    }

    for (file_index, file) in plan.files.iter().enumerate() {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(ColdShelfError::Cancelled);
        }

        let relative = Path::new(&file.rel_path);
        let src_staged = stage_path.join(relative);
        let dst_full = plan.destination.join(relative);

        if !src_staged.exists() {
            // Already moved in an earlier attempt before interruption
            installed += 1;
            continue;
        }

        let parent_rel = relative.parent().unwrap_or(Path::new(""));
        let parent = open_destination_parent(&destination_dir, parent_rel)?;
        let name = relative.file_name().ok_or_else(|| {
            ColdShelfError::InvalidPath(format!("invalid restore path '{}'", relative.display()))
        })?;

        match parent.symlink_metadata(name) {
            Ok(metadata) if is_reparse_or_symlink_cap(&metadata) => {
                return Err(ColdShelfError::InvalidPath(format!(
                    "refusing to overwrite symbolic link '{}'",
                    relative.display()
                )));
            }
            Ok(_) if use_backup && !file.existed_before => {
                return Err(ColdShelfError::RecoveryFailed {
                    detail: format!(
                        "unexpected file '{}' appeared in destination after staging; aborting before overwrite",
                        file.rel_path
                    ),
                });
            }
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(map_restore_io_err(&plan.destination, err)),
        }

        if let Some(h) = hook {
            h.on_point(&RestoreHookPoint::BeforeBackupFile {
                rel_path: file.rel_path.clone(),
                file_index,
            })?;
        }

        if use_backup && file.existed_before {
            let bkp_full = backup_path.join(relative);
            if !bkp_full.exists() && dst_full.exists() {
                if let Some(bkp_parent) = bkp_full.parent() {
                    fs::create_dir_all(bkp_parent)?;
                }
                let _ = clear_readonly_if_needed_path(&dst_full);
                fs::rename(&dst_full, &bkp_full).map_err(|err| map_restore_io_err(&plan.destination, err))?;
                backed_up += 1;
            }
        }

        if let Some(h) = hook {
            h.on_point(&RestoreHookPoint::AfterBackupBeforeInstall {
                rel_path: file.rel_path.clone(),
                file_index,
            })?;
        }

        if !use_backup && dst_full.exists() {
            let _ = clear_readonly_if_needed_path(&dst_full);
        }

        match staged_dir.rename(relative, &parent, name) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
                if clear_readonly_if_needed_path(&dst_full).is_ok()
                    && staged_dir.rename(relative, &parent, name).is_ok()
                {
                    // renamed after clearing readonly
                } else {
                    return Err(map_restore_io_err(&plan.destination, err));
                }
            }
            Err(err) if err.kind() == io::ErrorKind::CrossesDevices => {
                if use_backup {
                    return Err(ColdShelfError::UnsupportedRecovery {
                        reason: "Staging workspace and destination crossed filesystems during install."
                            .to_owned(),
                    });
                }
                let temporary_name = format!(".coldshelf-restore-{}", Uuid::new_v4());
                let mut temporary = parent
                    .open_with(
                        &temporary_name,
                        OpenOptions::new().write(true).create_new(true),
                    )
                    .map_err(|err| map_restore_io_err(&plan.destination, err))?;
                let copy_res = (|| -> Result<()> {
                    let mut source = staged_dir.open(relative)?;
                    io::copy(&mut source, &mut temporary)?;
                    temporary.flush()?;
                    drop(temporary);
                    match parent.rename(&temporary_name, &parent, name) {
                        Ok(()) => Ok(()),
                        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
                            if clear_readonly_if_needed_path(&dst_full).is_ok() {
                                parent
                                    .rename(&temporary_name, &parent, name)
                                    .map_err(|e| map_restore_io_err(&plan.destination, e))
                            } else {
                                Err(map_restore_io_err(&plan.destination, err))
                            }
                        }
                        Err(err) => Err(map_restore_io_err(&plan.destination, err)),
                    }
                })();
                if let Err(err) = copy_res {
                    let _ = parent.remove_file(&temporary_name);
                    return Err(err);
                }
                let _ = fs::remove_file(&src_staged);
            }
            Err(err) => return Err(map_restore_io_err(&plan.destination, err)),
        }

        installed += 1;
        on_progress(installed, backed_up);
        if let Some(reporter) = progress {
            let done = installed as u64;
            if done == 1 || done.is_multiple_of(16) || done == total_files {
                reporter.on_progress(
                    "backing_up_and_installing",
                    done,
                    total_files,
                    &file.rel_path,
                );
            }
        }

        if let Some(h) = hook {
            h.on_point(&RestoreHookPoint::AfterInstallFile {
                rel_path: file.rel_path.clone(),
                file_index,
            })?;
        }
    }

    Ok(installed)
}

/// Resumes a staged/installing/registering game restore operation from its durable plan.
pub(crate) fn resume_game_operation(
    base: &Path,
    _lock_file: &File,
    record: &mut RestoreOperation,
    workspace: &Path,
    plan: &OperationPlan,
    progress: Option<&dyn ProgressReporter>,
    hook: Option<&dyn RestoreFaultHook>,
) -> Result<usize> {
    if !plan.destination.is_dir() {
        fs::create_dir_all(&plan.destination)?;
    }

    record.stage = RestoreOperationStage::Installing;
    record.updated_at = Some(Utc::now().to_rfc3339());
    write_record_raw(base, record)?;

    let total_files = plan.files.len();
    let initial_backed_up = record.backed_up_files;
    let install_res = install_planned_game_files(
        plan,
        workspace,
        record.strategy,
        None,
        progress,
        hook,
        |inst, bkp| {
            record.installed_files = inst;
            record.backed_up_files = initial_backed_up.max(record.backed_up_files).max(bkp);
            if inst == 1 || inst.is_multiple_of(64) || inst == total_files || hook.is_some() {
                let _ = write_record_raw(base, record);
            }
        },
    );
    if install_res.is_err() {
        let _ = write_record_raw(base, record);
    }
    let installed = install_res?;

    if record.register_with_store {
        record.stage = RestoreOperationStage::Registering;
        record.updated_at = Some(Utc::now().to_rfc3339());
        write_record_raw(base, record)?;

        if let Some(reporter) = progress {
            reporter.on_progress("registering_store", 0, 1, "");
        }

        if let Some(h) = hook {
            h.on_point(&RestoreHookPoint::BeforeStoreRegister)?;
        }

        let vol1 = VolumeSource::open_path(&record.source)?;
        let vol1_manifest = vol1.read_manifest()?;
        register_restored_with_store(&vol1, &vol1_manifest, &plan.destination)?;
        if let Some(reporter) = progress {
            reporter.on_progress("registering_store", 1, 1, &vol1_manifest.game.title);
        }
    }

    remove_workspace_with_progress(workspace, progress)?;
    Ok(installed)
}

/// Restores an archive onto `options.destination_dir`, verifies BLAKE3 integrity,
/// and optionally registers the game with its original store adapter.
pub fn restore_archive(
    options: &RestoreJobOptions,
    volume_provider: &dyn VolumeProvider,
    progress: Option<&dyn ProgressReporter>,
    cancel: Option<&AtomicBool>,
) -> Result<RestoreResult> {
    restore_archive_with_recovery(options, None, volume_provider, progress, cancel, None, None)
}

/// Restores an archive with optional durable operation journaling, fault hooks, and test overrides.
pub fn restore_archive_with_recovery(
    options: &RestoreJobOptions,
    journal_base: Option<&Path>,
    volume_provider: &dyn VolumeProvider,
    progress: Option<&dyn ProgressReporter>,
    cancel: Option<&AtomicBool>,
    hook: Option<&dyn RestoreFaultHook>,
    probe_override: Option<&RecoveryProbeOverride>,
) -> Result<RestoreResult> {
    let vol1 = VolumeSource::open_path(&options.volume_one_path)?;
    let vol1_manifest = vol1.read_manifest()?;
    if vol1_manifest.volume.index != 1 {
        return Err(ColdShelfError::VolumeMismatch {
            expected_archive_id: vol1_manifest.archive_id.clone(),
            actual_archive_id: vol1_manifest.archive_id,
            expected_index: 1,
            actual_index: vol1_manifest.volume.index,
        });
    }

    let expected_checksums = parse_checksums_b3(&vol1.read_bytes(".coldshelf/checksums.b3")?)?;
    let destination = std::path::absolute(&options.destination_dir)?;
    let preflight = probe_filesystem_recovery_with_override(
        &destination,
        vol1_manifest.archive.original_size_bytes,
        0,
        false,
        probe_override,
    );

    if preflight.has_sufficient_space == Some(false) {
        return Err(ColdShelfError::InsufficientSpace {
            target_path: destination.display().to_string(),
            required_bytes: preflight.required_bytes,
            available_bytes: preflight.available_bytes.unwrap_or(0),
            estimated_payload_bytes: preflight.required_bytes,
            estimated_parity_bytes: 0,
            metadata_margin_bytes: 0,
        });
    }

    if options.recovery_strategy == RestoreRecoveryStrategy::BackupAndRollback
        && !preflight.supports_rollback
    {
        return Err(ColdShelfError::UnsupportedRecovery {
            reason: preflight
                .unsupported_reason
                .unwrap_or_else(|| "Target filesystem does not support safe rollback".to_owned()),
        });
    }

    let parent = destination.parent().ok_or_else(|| {
        ColdShelfError::InvalidPath("restore destination must not be a filesystem root".to_owned())
    })?;
    let name = destination
        .file_name()
        .ok_or_else(|| ColdShelfError::InvalidPath("invalid restore destination".into()))?;
    let destination_existed_before = destination.exists();

    fs::create_dir_all(parent).map_err(|err| map_restore_io_err(&destination, err))?;
    let parent_dir = Dir::open_ambient_dir(parent, ambient_authority())
        .map_err(|err| map_restore_io_err(&destination, err))?;
    match parent_dir.create_dir(name) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
        Err(err) => return Err(map_restore_io_err(&destination, err)),
    }
    let _destination_dir = parent_dir
        .open_dir_nofollow(name)
        .map_err(|err| map_restore_io_err(&destination, err))?;

    let op_id = Uuid::new_v4().to_string();
    let ws_name = format!(".coldshelf-op-{op_id}");
    let workspace_path = match fs::create_dir(parent.join(&ws_name)) {
        Ok(()) => parent.join(&ws_name),
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied && destination.is_dir() => {
            let fallback = destination.join(&ws_name);
            fs::create_dir(&fallback).map_err(|inner| map_restore_io_err(&destination, inner))?;
            fallback
        }
        Err(err) => return Err(map_restore_io_err(&destination, err)),
    };

    let same_fs = probe_override
        .and_then(|ov| ov.same_filesystem_staging)
        .unwrap_or_else(|| are_on_same_filesystem(&workspace_path, &destination).unwrap_or(true));
    if options.recovery_strategy == RestoreRecoveryStrategy::BackupAndRollback && !same_fs {
        let _ = fs::remove_dir_all(&workspace_path);
        if !destination_existed_before {
            let _ = fs::remove_dir(&destination);
        }
        return Err(ColdShelfError::UnsupportedRecovery {
            reason: "Staging workspace and destination reside on different filesystems; atomic rename rollback is unsupported.".to_owned(),
        });
    }

    let stage_path = workspace_path.join("stage");
    fs::create_dir_all(&stage_path)?;

    let mut pending = if let Some(base) = journal_base {
        Some(PendingRestoreOperation::begin(
            base,
            BeginRestoreOperation {
                id: op_id.clone(),
                kind: "game".to_owned(),
                source: options.volume_one_path.clone(),
                target: options.destination_dir.clone(),
                strategy: options.recovery_strategy,
                archive_id: Some(vol1_manifest.archive_id.clone()),
                save_set_index: None,
                save_source_kind: None,
                workspace_dir: Some(workspace_path.clone()),
                safety_dir: None,
                destination_existed_before,
                verify_extracted_files: options.verify_extracted_files,
                register_with_store: options.register_with_store,
                filesystem_type: preflight.filesystem_type.clone(),
                recovery_supported: preflight.supports_rollback
                    && options.recovery_strategy == RestoreRecoveryStrategy::BackupAndRollback,
                unsupported_reason: preflight.unsupported_reason.clone(),
            },
        )?)
    } else {
        None
    };

    let run = (|| -> Result<RestoreResult> {
        if let Some(h) = hook {
            h.on_point(&RestoreHookPoint::AfterPreparing)?;
        }

        if let Some(ref mut p) = pending {
            p.update(|rec| {
                rec.stage = RestoreOperationStage::Staging;
                rec.total_files = expected_checksums.len();
            })?;
        }

        let (_verified_chunks, restored_files) = stream_verify_and_maybe_extract(StreamVerifyArgs {
            volume_one_path: &options.volume_one_path,
            vol1_manifest: &vol1_manifest,
            expected_checksums: &expected_checksums,
            volume_provider,
            progress,
            cancel,
            extract_to: Some(&stage_path),
            verify_files: options.verify_extracted_files,
            hook,
        })?;

        let plan = build_game_operation_plan(BuildGamePlanArgs {
            operation_id: &op_id,
            manifest: &vol1_manifest,
            expected_checksums: &expected_checksums,
            workspace: &workspace_path,
            stage_path: &stage_path,
            destination: &destination,
            destination_existed_before,
            register_with_store: options.register_with_store,
            progress,
        })?;
        write_operation_plan(&workspace_path, &plan)?;

        if let Some(ref mut p) = pending {
            let file_count = plan.files.len();
            p.update(|rec| {
                rec.stage = RestoreOperationStage::StagedVerified;
                rec.total_files = file_count;
                rec.staged_files = file_count;
            })?;
        }

        if let Some(h) = hook {
            h.on_point(&RestoreHookPoint::AfterStagedVerified)?;
        }

        if let Some(ref mut p) = pending {
            p.update(|rec| {
                rec.stage = RestoreOperationStage::Installing;
            })?;
        }

        let total_plan_files = plan.files.len();
        let mut latest_counts: Option<(usize, usize)> = None;
        let install_res = install_planned_game_files(
            &plan,
            &workspace_path,
            options.recovery_strategy,
            cancel,
            progress,
            hook,
            |installed, backed_up| {
                latest_counts = Some((installed, backed_up));
                if installed == 1
                    || installed.is_multiple_of(64)
                    || installed == total_plan_files
                    || hook.is_some()
                {
                    if let Some(ref mut p) = pending {
                        let _ = p.update(|rec| {
                            rec.installed_files = installed;
                            rec.backed_up_files = backed_up;
                        });
                    }
                }
            },
        );
        if let Err(err) = install_res {
            if let (Some(ref mut p), Some((installed, backed_up))) = (&mut pending, latest_counts) {
                let _ = p.update(|rec| {
                    rec.installed_files = installed;
                    rec.backed_up_files = backed_up;
                });
            }
            return Err(err);
        }

        let post_action = if options.register_with_store {
            if let Some(ref mut p) = pending {
                p.update(|rec| {
                    rec.stage = RestoreOperationStage::Registering;
                })?;
            }
            if let Some(reporter) = progress {
                reporter.on_progress("registering_store", 0, 1, &vol1_manifest.game.title);
            }
            if let Some(h) = hook {
                h.on_point(&RestoreHookPoint::BeforeStoreRegister)?;
            }
            let action = register_restored_with_store(
                &vol1,
                &vol1_manifest,
                &options.destination_dir,
            )?;
            if let Some(reporter) = progress {
                reporter.on_progress("registering_store", 1, 1, &vol1_manifest.game.title);
            }
            Some(action)
        } else {
            None
        };

        Ok(RestoreResult {
            archive_id: vol1_manifest.archive_id,
            game_title: vol1_manifest.game.title,
            destination_dir: options.destination_dir.clone(),
            restored_files,
            post_action,
        })
    })();

    match run {
        Ok(result) => {
            let _ = remove_workspace_with_progress(&workspace_path, progress);
            if let Some(p) = pending {
                p.complete()?;
            }
            Ok(result)
        }
        Err(err) => {
            if let Some(mut p) = pending {
                let _ = p.record_failure(&err.to_string());
            } else {
                // Non-journaled caller (e.g. CLI/tests without base): clean up if staging failed,
                // or perform automatic in-process rollback if BackupAndRollback already wrote plan.json.
                let has_plan = workspace_path.join("plan.json").is_file();
                if has_plan && options.recovery_strategy == RestoreRecoveryStrategy::BackupAndRollback {
                    let _ = rollback_ephemeral_workspace(&workspace_path);
                } else {
                    let _ = fs::remove_dir_all(&workspace_path);
                    if !destination_existed_before && destination.is_dir() {
                        let _ = fs::remove_dir(&destination);
                    }
                }
            }
            Err(err)
        }
    }
}

fn rollback_ephemeral_workspace(workspace: &Path) -> Result<()> {
    let plan = super::recovery::read_operation_plan(workspace)?;
    let backup_root = workspace.join("backup");
    let store_backup_root = workspace.join("store_backup");
    for store_file in &plan.store_files {
        if store_file.existed_before {
            let bkp = store_backup_root.join(&store_file.backup_name);
            if bkp.is_file() {
                let _ = clear_readonly_if_needed_path(&store_file.path);
                let _ = fs::rename(&bkp, &store_file.path);
            }
        } else if store_file.path.is_file() {
            let _ = fs::remove_file(&store_file.path);
        }
    }
    for file in &plan.files {
        let dst = plan.destination.join(&file.rel_path);
        let bkp = backup_root.join(&file.rel_path);
        if file.existed_before {
            if bkp.is_file() {
                if let Some(parent) = dst.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = clear_readonly_if_needed_path(&dst);
                let _ = fs::rename(&bkp, &dst);
            }
        } else if dst.is_file() {
            let _ = clear_readonly_if_needed_path(&dst);
            let _ = fs::remove_file(&dst);
        }
    }
    for rel in &plan.created_dirs {
        let _ = fs::remove_dir(plan.destination.join(rel));
    }
    let _ = fs::remove_dir_all(workspace);
    if !plan.destination_existed_before && plan.destination.is_dir() {
        let _ = fs::remove_dir(&plan.destination);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn clearing_readonly_only_adds_owner_write_permission() {
        use std::os::unix::fs::PermissionsExt;

        let destination = tempfile::tempdir().unwrap();
        let target = destination.path().join("data");
        fs::write(&target, b"old").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o444)).unwrap();

        clear_readonly_if_needed_path(&target).unwrap();

        assert_eq!(
            fs::metadata(target).unwrap().permissions().mode() & 0o777,
            0o644
        );
    }

    #[cfg(windows)]
    #[test]
    fn clearing_readonly_removes_windows_attribute() {
        let destination = tempfile::tempdir().unwrap();
        let target = destination.path().join("data");
        fs::write(&target, b"old").unwrap();
        let mut permissions = fs::metadata(&target).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&target, permissions).unwrap();

        clear_readonly_if_needed_path(&target).unwrap();

        assert!(!fs::metadata(target).unwrap().permissions().readonly());
    }
}
