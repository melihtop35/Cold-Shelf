//! Streaming multi-volume BLAKE3 chunk/stream/file verification.

use super::extract::{stream_verify_and_maybe_extract, StreamVerifyArgs};
use super::source::{resolve_volume_source, sanitize_rel_str, VolumeProvider, VolumeSource};
use super::VerifyReport;
use crate::error::{ColdShelfError, Result};
use crate::manifest::ArchiveManifest;
use crate::model::ProgressReporter;
use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) fn parse_checksums_b3(raw: &[u8]) -> Result<BTreeMap<String, String>> {
    let text = String::from_utf8(raw.to_vec())
        .map_err(|e| ColdShelfError::InvalidPath(format!("non-UTF8 checksums.b3: {e}")))?;
    let mut map = BTreeMap::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Some((digest, path)) = line.split_once("  ") else {
            return Err(ColdShelfError::InvalidPath(format!(
                "malformed checksums.b3 line: '{line}'"
            )));
        };
        let clean_path = sanitize_rel_str(path)?;
        map.insert(clean_path, digest.trim().to_ascii_lowercase());
    }
    Ok(map)
}

/// Streaming `Read` adapter that spans multi-volume chunks, verifies every chunk's BLAKE3,
/// and validates the whole-stream BLAKE3 upon EOF.
pub(crate) struct MultiVolumeChunkReader<'a> {
    vol1_path: &'a Path,
    vol1_manifest: &'a ArchiveManifest,
    provider: &'a dyn VolumeProvider,
    cancel: Option<&'a AtomicBool>,
    progress: Option<&'a dyn ProgressReporter>,
    phase: &'a str,
    current_vol_index: u32,
    current_manifest: ArchiveManifest,
    current_source: VolumeSource,
    chunk_cursor: usize,
    active_reader: Option<Box<dyn Read>>,
    active_chunk_hasher: blake3::Hasher,
    active_chunk_bytes: u64,
    stream_hasher: blake3::Hasher,
    total_stream_read: u64,
    pub(crate) verified_chunks: usize,
    stream_verified: bool,
}

impl<'a> MultiVolumeChunkReader<'a> {
    pub(crate) fn new(
        vol1_path: &'a Path,
        vol1_manifest: &'a ArchiveManifest,
        provider: &'a dyn VolumeProvider,
        progress: Option<&'a dyn ProgressReporter>,
        cancel: Option<&'a AtomicBool>,
        phase: &'a str,
    ) -> Result<Self> {
        let src = VolumeSource::open_path(vol1_path)?;
        Ok(Self {
            vol1_path,
            vol1_manifest,
            provider,
            cancel,
            progress,
            phase,
            current_vol_index: 1,
            current_manifest: vol1_manifest.clone(),
            current_source: src,
            chunk_cursor: 0,
            active_reader: None,
            active_chunk_hasher: blake3::Hasher::new(),
            active_chunk_bytes: 0,
            stream_hasher: blake3::Hasher::new(),
            total_stream_read: 0,
            verified_chunks: 0,
            stream_verified: false,
        })
    }

    fn advance_chunk(&mut self) -> Result<bool> {
        if let Some(_prev) = self.active_reader.take() {
            let expected = &self.current_manifest.volume.chunks[self.chunk_cursor];
            let actual_hash = self.active_chunk_hasher.finalize().to_hex().to_string();
            if actual_hash != expected.blake3 || self.active_chunk_bytes != expected.size_bytes {
                return Err(ColdShelfError::ChecksumMismatch {
                    path: expected.path.clone(),
                    expected: expected.blake3.clone(),
                    actual: actual_hash,
                });
            }
            self.verified_chunks += 1;
            self.chunk_cursor += 1;
        }

        while self.chunk_cursor >= self.current_manifest.volume.chunks.len() {
            if self.current_vol_index >= self.vol1_manifest.volume.total {
                return Ok(false);
            }
            self.current_vol_index += 1;
            let (next_src, next_manifest) = resolve_volume_source(
                self.vol1_path,
                self.vol1_manifest,
                self.current_vol_index,
                self.provider,
            )?;
            self.current_source = next_src;
            self.current_manifest = next_manifest;
            self.chunk_cursor = 0;
        }

        let chunk_meta = &self.current_manifest.volume.chunks[self.chunk_cursor];
        let reader = self.current_source.open_reader(&chunk_meta.path)?;
        self.active_reader = Some(reader);
        self.active_chunk_hasher = blake3::Hasher::new();
        self.active_chunk_bytes = 0;
        Ok(true)
    }

    pub(crate) fn verify_active_chunk_on_error(&mut self) -> Option<ColdShelfError> {
        let mut reader = self.active_reader.take()?;
        let expected = &self.current_manifest.volume.chunks[self.chunk_cursor];
        let mut buf = [0u8; 64 * 1024];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 {
                break;
            }
            self.active_chunk_hasher.update(&buf[..n]);
            self.active_chunk_bytes += n as u64;
        }
        let actual_hash = self.active_chunk_hasher.finalize().to_hex().to_string();
        if actual_hash != expected.blake3 || self.active_chunk_bytes != expected.size_bytes {
            Some(ColdShelfError::ChecksumMismatch {
                path: expected.path.clone(),
                expected: expected.blake3.clone(),
                actual: actual_hash,
            })
        } else {
            None
        }
    }

    pub(crate) fn finalize_stream_check(&mut self) -> Result<()> {
        if self.stream_verified {
            return Ok(());
        }
        let actual_stream = self.stream_hasher.finalize().to_hex().to_string();
        if actual_stream != self.vol1_manifest.archive.stream_blake3 {
            return Err(ColdShelfError::ChecksumMismatch {
                path: "<compressed-stream>".to_owned(),
                expected: self.vol1_manifest.archive.stream_blake3.clone(),
                actual: actual_stream,
            });
        }
        self.stream_verified = true;
        Ok(())
    }
}

impl Read for MultiVolumeChunkReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        if buf.is_empty() {
            return Ok(0);
        }

        loop {
            if self.active_reader.is_none() {
                let has_more = self
                    .advance_chunk()
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
                if !has_more {
                    self.finalize_stream_check()
                        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
                    return Ok(0);
                }
            }

            if let Some(ref mut reader) = self.active_reader {
                let n = reader.read(buf)?;
                if n > 0 {
                    self.active_chunk_hasher.update(&buf[..n]);
                    self.stream_hasher.update(&buf[..n]);
                    self.active_chunk_bytes += n as u64;
                    self.total_stream_read += n as u64;
                    if let Some(cb) = self.progress {
                        cb.on_progress(
                            self.phase,
                            self.total_stream_read,
                            self.vol1_manifest.archive.compressed_size_bytes,
                            &self.current_manifest.volume.chunks[self.chunk_cursor].path,
                        );
                    }
                    return Ok(n);
                }
                let has_more = self
                    .advance_chunk()
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
                if !has_more {
                    self.finalize_stream_check()
                        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
                    return Ok(0);
                }
            }
        }
    }
}

pub(crate) fn handle_tar_stream_error(
    mut chunk_reader: MultiVolumeChunkReader<'_>,
    err: io::Error,
    cancel: Option<&AtomicBool>,
) -> ColdShelfError {
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return ColdShelfError::Cancelled;
    }
    if let Some(mismatch) = chunk_reader.verify_active_chunk_on_error() {
        return mismatch;
    }
    map_stream_err(err, cancel)
}

fn map_stream_err(err: io::Error, cancel: Option<&AtomicBool>) -> ColdShelfError {
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return ColdShelfError::Cancelled;
    }
    let msg = err.to_string();
    if msg.contains("checksum mismatch") {
        ColdShelfError::ChecksumMismatch {
            path: "<stream>".to_owned(),
            expected: "manifest digest".to_owned(),
            actual: msg,
        }
    } else if msg.contains("volume") {
        ColdShelfError::VolumeNotFound(msg)
    } else {
        ColdShelfError::Io(err)
    }
}

/// Verifies an entire single- or multi-volume archive (chunks, stream, and archived file BLAKE3s)
/// without writing extracted game files to disk.
pub fn verify_archive(
    volume_one_path: &Path,
    volume_provider: &dyn VolumeProvider,
    progress: Option<&dyn ProgressReporter>,
    cancel: Option<&AtomicBool>,
) -> Result<VerifyReport> {
    let vol1 = VolumeSource::open_path(volume_one_path)?;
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
    let (verified_chunks, verified_files) = stream_verify_and_maybe_extract(StreamVerifyArgs {
        volume_one_path,
        vol1_manifest: &vol1_manifest,
        expected_checksums: &expected_checksums,
        volume_provider,
        progress,
        cancel,
        extract_to: None,
        verify_files: true,
    })?;

    Ok(VerifyReport {
        archive_id: vol1_manifest.archive_id,
        game_title: vol1_manifest.game.title,
        volume_count: vol1_manifest.volume.total,
        verified_chunks,
        verified_files,
        stream_blake3_valid: true,
    })
}
