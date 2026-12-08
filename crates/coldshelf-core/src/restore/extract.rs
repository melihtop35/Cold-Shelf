//! Streaming zstd -> tar extraction and `restore_archive` orchestration.

use super::source::{sanitize_rel_str, VolumeProvider, VolumeSource};
use super::store_register::register_restored_with_store;
use super::target_resolver::try_free_bytes_for_path;
use super::verify::{map_stream_err, parse_checksums_b3, run_with_readahead_chunk_reader};
use super::{RestoreJobOptions, RestoreResult};
use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::model::ProgressReporter;
use cap_fs_ext::DirExt;
use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Component, Path};
use std::sync::atomic::{AtomicBool, Ordering};

const RESTORE_COPY_BUFFER_BYTES: usize = 1024 * 1024;
const MAX_EXTRACT_WRITE_BUFFER_BYTES: usize = 4 * 1024 * 1024;
const MIN_EXTRACT_WRITE_BUFFER_BYTES: usize = 64 * 1024;
const MAX_PREVIEW_CHECKSUM_BYTES: u64 = 32 * 1024 * 1024;
const MAX_PREVIEW_CONFLICTS: usize = 500;

#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GameRestorePreview {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub file_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub conflict_count: usize,
    pub conflicts: Vec<String>,
}

/// Read-only snapshot of conflicts for paths listed in volume one's checksum file.
pub fn preview_game_restore(volume: &Path, destination: &Path) -> Result<GameRestorePreview> {
    if volume.as_os_str().is_empty() || destination.as_os_str().is_empty() {
        return Err(ColdShelfError::InvalidInput("Restore source and destination are required".into()));
    }
    let source = VolumeSource::open_path(volume)?;
    let manifest = source.read_manifest()?;
    if manifest.volume.index != 1 {
        return Err(ColdShelfError::InvalidInput("Restore preview requires volume 1".into()));
    }
    let mut raw = Vec::new();
    source.open_reader(".coldshelf/checksums.b3")?
        .take(MAX_PREVIEW_CHECKSUM_BYTES + 1)
        .read_to_end(&mut raw)?;
    if raw.len() as u64 > MAX_PREVIEW_CHECKSUM_BYTES {
        return Err(ColdShelfError::InvalidInput("Restore checksum list is too large to preview".into()));
    }
    let files = parse_checksums_b3(&raw)?;
    let destination = std::path::absolute(destination)?;
    let parent = destination.parent().ok_or_else(|| ColdShelfError::InvalidPath("restore destination must not be a filesystem root".into()))?;
    let name = destination.file_name().ok_or_else(|| ColdShelfError::InvalidPath("invalid restore destination".into()))?;
    let target = match Dir::open_ambient_dir(parent, ambient_authority()) {
        Ok(parent) => match parent.open_dir_nofollow(name) {
            Ok(dir) => Some(dir),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let mut conflict_count = 0;
    let mut conflicts = Vec::new();
    if let Some(target) = target {
        for path in files.keys() {
            let components: Vec<_> = Path::new(path).components().collect();
            let mut dir = target.try_clone()?;
            let mut missing = false;
            for component in &components[..components.len() - 1] {
                let Component::Normal(name) = component else {
                    return Err(ColdShelfError::InvalidPath(format!("unsafe restore path '{path}'")));
                };
                match dir.open_dir_nofollow(name) {
                    Ok(next) => dir = next,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => { missing = true; break; }
                    Err(error) => return Err(error.into()),
                }
            }
            if missing { continue; }
            let Some(Component::Normal(name)) = components.last() else {
                return Err(ColdShelfError::InvalidPath(format!("unsafe restore path '{path}'")));
            };
            match dir.symlink_metadata(name) {
                Ok(_) => {
                    conflict_count += 1;
                    if conflicts.len() < MAX_PREVIEW_CONFLICTS { conflicts.push(path.clone()); }
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
    Ok(GameRestorePreview { file_count: files.len(), conflict_count, conflicts })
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

/// Restores an archive onto `options.destination_dir`, verifies BLAKE3 integrity,
/// and optionally registers the game with its original store adapter.
pub fn restore_archive(
    options: &RestoreJobOptions,
    volume_provider: &dyn VolumeProvider,
    progress: Option<&dyn ProgressReporter>,
    cancel: Option<&AtomicBool>,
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
    check_restore_free_space(&destination, vol1_manifest.archive.original_size_bytes)?;
    let parent = destination.parent().ok_or_else(|| {
        ColdShelfError::InvalidPath("restore destination must not be a filesystem root".to_owned())
    })?;
    let name = destination
        .file_name()
        .ok_or_else(|| ColdShelfError::InvalidPath("invalid restore destination".to_owned()))?;
    fs::create_dir_all(parent).map_err(|err| map_restore_io_err(&destination, err))?;
    let parent_dir = Dir::open_ambient_dir(parent, ambient_authority())
        .map_err(|err| map_restore_io_err(&destination, err))?;
    match parent_dir.create_dir(name) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
        Err(err) => return Err(map_restore_io_err(&destination, err)),
    }
    let destination_dir = parent_dir
        .open_dir_nofollow(name)
        .map_err(|err| map_restore_io_err(&destination, err))?;
    let staging = match tempfile::Builder::new()
        .prefix(".coldshelf-restore-")
        .tempdir_in(parent)
    {
        Ok(dir) => dir,
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied && destination.is_dir() => {
            tempfile::Builder::new()
                .prefix(".coldshelf-restore-")
                .tempdir_in(&destination)
                .map_err(|inner| map_restore_io_err(&destination, inner))?
        }
        Err(err) => return Err(map_restore_io_err(&destination, err)),
    };

    let (_verified_chunks, restored_files) = stream_verify_and_maybe_extract(StreamVerifyArgs {
        volume_one_path: &options.volume_one_path,
        vol1_manifest: &vol1_manifest,
        expected_checksums: &expected_checksums,
        volume_provider,
        progress,
        cancel,
        extract_to: Some(staging.path()),
        verify_files: options.verify_extracted_files,
    })?;

    let staged_dir = Dir::open_ambient_dir(staging.path(), ambient_authority())?;
    install_staged_files(&staged_dir, &destination_dir, staging.path(), &destination, cancel)?;

    let post_action = if options.register_with_store {
        Some(register_restored_with_store(
            &vol1,
            &vol1_manifest,
            &options.destination_dir,
        )?)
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

fn clear_readonly_if_needed(dest_root: &Path, relative: &Path) -> io::Result<()> {
    let target = dest_root.join(relative);
    let meta = fs::symlink_metadata(&target)?;
    let mut perms = meta.permissions();
    if perms.readonly() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            perms.set_mode(perms.mode() | 0o200);
        }
        #[cfg(windows)]
        {
            // Windows uses a read-only attribute, not Unix permission bits.
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
        }
        fs::set_permissions(&target, perms)?;
    }
    Ok(())
}

fn install_staged_files(
    staged: &Dir,
    destination: &Dir,
    staging_path: &Path,
    dest_root: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<()> {
    for entry in walkdir::WalkDir::new(staging_path).min_depth(1) {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(ColdShelfError::Cancelled);
        }
        let entry = entry.map_err(|err| ColdShelfError::InvalidPath(err.to_string()))?;
        let relative = entry.path().strip_prefix(staging_path).map_err(|err| {
            ColdShelfError::InvalidPath(format!("invalid staged restore path: {err}"))
        })?;
        if relative
            .components()
            .next()
            .and_then(|c| c.as_os_str().to_str())
            .is_some_and(|first| first.starts_with(".coldshelf-restore-"))
        {
            continue;
        }
        if entry.file_type().is_dir() {
            open_destination_parent(destination, relative)?;
            continue;
        }
        if !entry.file_type().is_file() {
            return Err(ColdShelfError::InvalidPath(format!(
                "unsupported staged restore entry '{}'",
                relative.display()
            )));
        }
        let parent =
            open_destination_parent(destination, relative.parent().unwrap_or(Path::new("")))?;
        let name = relative.file_name().ok_or_else(|| {
            ColdShelfError::InvalidPath(format!("invalid restore path '{}'", relative.display()))
        })?;
        match parent.symlink_metadata(name) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(ColdShelfError::InvalidPath(format!(
                    "refusing to overwrite symbolic link '{}'",
                    relative.display()
                )));
            }
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(map_restore_io_err(dest_root, err)),
        }
        match staged.rename(relative, &parent, name) {
            Ok(()) => continue,
            Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
                if clear_readonly_if_needed(dest_root, relative).is_ok()
                    && staged.rename(relative, &parent, name).is_ok()
                {
                    continue;
                }
                return Err(map_restore_io_err(dest_root, err));
            }
            Err(err) if err.kind() == io::ErrorKind::CrossesDevices => {}
            Err(err) => return Err(map_restore_io_err(dest_root, err)),
        }
        let temporary_name = format!(".coldshelf-restore-{}", uuid::Uuid::new_v4());
        let mut temporary = parent
            .open_with(
                &temporary_name,
                OpenOptions::new().write(true).create_new(true),
            )
            .map_err(|err| map_restore_io_err(dest_root, err))?;
        let result = (|| -> Result<()> {
            let mut source = staged.open(relative)?;
            io::copy(&mut source, &mut temporary)?;
            temporary.flush()?;
            drop(temporary);
            match parent.rename(&temporary_name, &parent, name) {
                Ok(()) => Ok(()),
                Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
                    if clear_readonly_if_needed(dest_root, relative).is_ok() {
                        parent
                            .rename(&temporary_name, &parent, name)
                            .map_err(|e| map_restore_io_err(dest_root, e))
                    } else {
                        Err(map_restore_io_err(dest_root, err))
                    }
                }
                Err(err) => Err(map_restore_io_err(dest_root, err)),
            }
        })();
        if let Err(err) = result {
            if let Err(cleanup_err) = parent.remove_file(&temporary_name) {
                return Err(ColdShelfError::InvalidPath(format!(
                    "restore failed: {err}; failed to remove temporary file '{temporary_name}': {cleanup_err}"
                )));
            }
            return Err(err);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    use std::os::unix::fs::MetadataExt;

    #[cfg(unix)]
    #[test]
    fn clearing_readonly_only_adds_owner_write_permission() {
        use std::os::unix::fs::PermissionsExt;

        let destination = tempfile::tempdir().unwrap();
        let target = destination.path().join("data");
        fs::write(&target, b"old").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o444)).unwrap();

        clear_readonly_if_needed(destination.path(), Path::new("data")).unwrap();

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

        clear_readonly_if_needed(destination.path(), Path::new("data")).unwrap();

        assert!(!fs::metadata(target).unwrap().permissions().readonly());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn installs_across_filesystems_when_available() {
        let Ok(destination) = tempfile::tempdir_in("/dev/shm") else {
            eprintln!("Skipping cross-filesystem test: /dev/shm unavailable");
            return;
        };
        let staged = tempfile::tempdir().unwrap();
        if fs::metadata(destination.path()).unwrap().dev()
            == fs::metadata(staged.path()).unwrap().dev()
        {
            eprintln!("Skipping cross-filesystem test: temporary directories share a filesystem");
            return;
        }
        fs::write(staged.path().join("data"), b"verified").unwrap();
        fs::write(destination.path().join("data"), b"old").unwrap();
        let source = Dir::open_ambient_dir(staged.path(), ambient_authority()).unwrap();
        let target = Dir::open_ambient_dir(destination.path(), ambient_authority()).unwrap();
        install_staged_files(&source, &target, staged.path(), destination.path(), None).unwrap();
        assert_eq!(
            fs::read(destination.path().join("data")).unwrap(),
            b"verified"
        );
    }
}
