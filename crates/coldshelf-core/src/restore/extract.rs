//! Streaming zstd -> tar extraction and `restore_archive` orchestration.

use super::source::{sanitize_rel_str, VolumeProvider, VolumeSource};
use super::store_register::register_restored_with_store;
use super::verify::{handle_tar_stream_error, parse_checksums_b3, MultiVolumeChunkReader};
use super::{RestoreJobOptions, RestoreResult};
use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::model::ProgressReporter;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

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

/// Shared streaming verification + optional file extraction over `MultiVolumeChunkReader`.
pub(crate) fn stream_verify_and_maybe_extract(args: StreamVerifyArgs<'_>) -> Result<(usize, usize)> {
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
    let chunk_reader = MultiVolumeChunkReader::new(
        volume_one_path,
        vol1_manifest,
        volume_provider,
        progress,
        cancel,
        phase,
    )?;

    let zstd_decoder = zstd::Decoder::new(chunk_reader)?;
    let mut tar_archive = tar::Archive::new(zstd_decoder);
    let mut processed_files = 0usize;
    let mut buf = vec![0u8; 256 * 1024];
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
                    Some(File::create(out_path)?)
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
        let chunk_reader = tar_archive.into_inner().finish().into_inner();
        return Err(handle_tar_stream_error(chunk_reader, err, cancel));
    }

    let mut zstd_decoder = tar_archive.into_inner();
    if let Err(err) = io::copy(&mut zstd_decoder, &mut io::sink()) {
        let chunk_reader = zstd_decoder.finish().into_inner();
        return Err(handle_tar_stream_error(chunk_reader, err, cancel));
    }
    let mut chunk_reader = zstd_decoder.finish().into_inner();
    chunk_reader.finalize_stream_check()?;
    let verified_chunks = chunk_reader.verified_chunks;

    if verify_files && processed_files != expected_checksums.len() {
        return Err(ColdShelfError::ChecksumMismatch {
            path: "<file-count>".to_owned(),
            expected: expected_checksums.len().to_string(),
            actual: processed_files.to_string(),
        });
    }

    Ok((verified_chunks, processed_files))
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
    fs::create_dir_all(&options.destination_dir)?;

    let (_verified_chunks, restored_files) = stream_verify_and_maybe_extract(StreamVerifyArgs {
        volume_one_path: &options.volume_one_path,
        vol1_manifest: &vol1_manifest,
        expected_checksums: &expected_checksums,
        volume_provider,
        progress,
        cancel,
        extract_to: Some(&options.destination_dir),
        verify_files: options.verify_extracted_files,
    })?;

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
