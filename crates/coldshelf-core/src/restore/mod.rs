//! Multi-volume verification, volume-swap state machine, and safe game restoration.

use crate::archive::detect_mime_type;
use crate::error::{ColdShelfError, Result};
use crate::iso::reader::IsoImage;
use crate::manifest::ArchiveManifest;
use crate::model::{ExtraFileEntry, ProgressReporter};
use crate::stores::{adapter_for, RestorePostAction};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Configuration for verifying and restoring a ColdShelf archive back to an SSD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreJobOptions {
    pub volume_one_path: PathBuf,
    pub destination_dir: PathBuf,
    pub verify_extracted_files: bool,
    pub register_with_store: bool,
}

/// Summary produced after verifying an entire ColdShelf archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyReport {
    pub archive_id: String,
    pub game_title: String,
    pub volume_count: u32,
    pub verified_chunks: usize,
    pub verified_files: usize,
    pub stream_blake3_valid: bool,
}

/// Summary returned after successfully extracting, verifying, and registering a game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    pub archive_id: String,
    pub game_title: String,
    pub destination_dir: PathBuf,
    pub restored_files: usize,
    pub post_action: Option<RestorePostAction>,
}

/// Callback interface used when a multi-volume restore requires the next disc or drive.
pub trait VolumeProvider: Send + Sync {
    /// Requests the filesystem path (directory or `.iso` file) for `volume_index` (`1..=total_volumes`).
    fn request_volume(
        &self,
        archive_id: &str,
        game_title: &str,
        volume_index: u32,
        total_volumes: u32,
    ) -> Result<PathBuf>;
}

/// Default `VolumeProvider` that searches sibling directories/ISOs and otherwise errors.
#[derive(Debug, Default)]
pub struct SiblingOnlyVolumeProvider;

impl VolumeProvider for SiblingOnlyVolumeProvider {
    fn request_volume(
        &self,
        archive_id: &str,
        game_title: &str,
        volume_index: u32,
        total_volumes: u32,
    ) -> Result<PathBuf> {
        Err(ColdShelfError::VolumeNotFound(format!(
            "volume {volume_index}/{total_volumes} for '{game_title}' ({archive_id}) not found"
        )))
    }
}

/// Unified abstraction over an archive volume stored either as a directory or an `.iso` file.
pub enum VolumeSource {
    Directory(PathBuf),
    Iso(IsoImage),
}

impl VolumeSource {
    /// Opens either a directory containing `coldshelf.toml` or a `.iso` image file.
    pub fn open_path(path: &Path) -> Result<Self> {
        if path.is_file() {
            let is_iso = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("iso"));
            if !is_iso {
                return Err(ColdShelfError::InvalidPath(format!(
                    "expected directory or .iso file, got '{}'",
                    path.display()
                )));
            }
            return Ok(Self::Iso(IsoImage::open(path)?));
        }
        if path.is_dir() {
            return Ok(Self::Directory(path.to_path_buf()));
        }
        Err(ColdShelfError::VolumeNotFound(path.display().to_string()))
    }

    pub fn read_bytes(&self, rel_path: &str) -> Result<Vec<u8>> {
        let normalized = sanitize_rel_str(rel_path)?;
        match self {
            Self::Directory(dir) => Ok(fs::read(dir.join(&normalized))?),
            Self::Iso(iso) => iso.read_file_to_vec(&normalized),
        }
    }

    pub fn open_reader(&self, rel_path: &str) -> Result<Box<dyn Read>> {
        let normalized = sanitize_rel_str(rel_path)?;
        match self {
            Self::Directory(dir) => Ok(Box::new(File::open(dir.join(&normalized))?)),
            Self::Iso(iso) => Ok(Box::new(iso.open_file_reader(&normalized)?)),
        }
    }

    pub fn read_manifest(&self) -> Result<ArchiveManifest> {
        let bytes = self.read_bytes("coldshelf.toml")?;
        let text = String::from_utf8(bytes)
            .map_err(|e| ColdShelfError::InvalidPath(format!("non-UTF8 coldshelf.toml: {e}")))?;
        ArchiveManifest::from_toml_str(&text)
    }
}

/// Inspects `coldshelf.toml` on any mounted directory or `.iso` image.
pub fn inspect_volume(path: &Path) -> Result<ArchiveManifest> {
    VolumeSource::open_path(path)?.read_manifest()
}

fn sanitize_rel_str(rel: &str) -> Result<String> {
    let trimmed = rel.trim().trim_start_matches("./").trim_start_matches('/');
    let mut parts = Vec::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(s) => {
                let text = s
                    .to_str()
                    .ok_or_else(|| ColdShelfError::InvalidPath("non-UTF8 relative path".to_owned()))?;
                parts.push(text.to_owned());
            }
            _ => {
                return Err(ColdShelfError::InvalidPath(format!(
                    "unsafe path traversal in '{rel}'"
                )));
            }
        }
    }
    if parts.is_empty() {
        return Err(ColdShelfError::InvalidPath("empty relative path".to_owned()));
    }
    Ok(parts.join("/"))
}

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

fn try_discover_sibling_volume(
    vol1_path: &Path,
    archive_id: &str,
    target_index: u32,
) -> Option<PathBuf> {
    let parent = vol1_path.parent()?;
    let candidates = [
        parent.join(format!("Disk{target_index}.iso")),
        parent.join(format!("vol_{target_index:03}")),
        parent.join(format!("Volume{target_index}")),
    ];
    for cand in candidates {
        if cand.exists() {
            if let Ok(m) = inspect_volume(&cand) {
                if m.archive_id == archive_id && m.volume.index == target_index {
                    return Some(cand);
                }
            }
        }
    }
    None
}

fn resolve_volume_source(
    vol1_path: &Path,
    vol1_manifest: &ArchiveManifest,
    index: u32,
    provider: &dyn VolumeProvider,
) -> Result<(VolumeSource, ArchiveManifest)> {
    if index == 1 {
        let src = VolumeSource::open_path(vol1_path)?;
        let m = src.read_manifest()?;
        if m.volume.index != 1 {
            return Err(ColdShelfError::VolumeMismatch {
                expected_archive_id: vol1_manifest.archive_id.clone(),
                actual_archive_id: m.archive_id,
                expected_index: 1,
                actual_index: m.volume.index,
            });
        }
        return Ok((src, m));
    }

    let cand_path = match try_discover_sibling_volume(vol1_path, &vol1_manifest.archive_id, index) {
        Some(p) => p,
        None => provider.request_volume(
            &vol1_manifest.archive_id,
            &vol1_manifest.game.title,
            index,
            vol1_manifest.volume.total,
        )?,
    };

    let src = VolumeSource::open_path(&cand_path)?;
    let m = src.read_manifest()?;
    if m.archive_id != vol1_manifest.archive_id || m.volume.index != index {
        return Err(ColdShelfError::VolumeMismatch {
            expected_archive_id: vol1_manifest.archive_id.clone(),
            actual_archive_id: m.archive_id,
            expected_index: index,
            actual_index: m.volume.index,
        });
    }
    Ok((src, m))
}

/// Streaming `Read` adapter that spans multi-volume chunks, verifies every chunk's BLAKE3,
/// and validates the whole-stream BLAKE3 upon EOF.
struct MultiVolumeChunkReader<'a> {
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
    verified_chunks: usize,
    stream_verified: bool,
}

impl<'a> MultiVolumeChunkReader<'a> {
    fn new(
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

    fn verify_active_chunk_on_error(&mut self) -> Option<ColdShelfError> {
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

    fn finalize_stream_check(&mut self) -> Result<()> {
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
                // Current chunk hit EOF; verify & advance on next iteration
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

fn handle_tar_stream_error(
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

struct StreamVerifyArgs<'a> {
    volume_one_path: &'a Path,
    vol1_manifest: &'a ArchiveManifest,
    expected_checksums: &'a BTreeMap<String, String>,
    volume_provider: &'a dyn VolumeProvider,
    progress: Option<&'a dyn ProgressReporter>,
    cancel: Option<&'a AtomicBool>,
    extract_to: Option<&'a Path>,
    verify_files: bool,
}

/// Shared streaming verification + optional file extraction over `MultiVolumeChunkReader`.
fn stream_verify_and_maybe_extract(args: StreamVerifyArgs<'_>) -> Result<(usize, usize)> {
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
        let temp_snap_dir = if !vol1_manifest.store_manifest.snapshot_files.is_empty() {
            let dir = options.destination_dir.join(".coldshelf-restore-tmp");
            fs::create_dir_all(&dir)?;
            for fname in &vol1_manifest.store_manifest.snapshot_files {
                if let Ok(bytes) = vol1.read_bytes(&format!(".coldshelf/store_snapshot/{fname}")) {
                    fs::write(dir.join(fname), bytes)?;
                }
            }
            Some(dir)
        } else {
            None
        };

        let adapter = adapter_for(vol1_manifest.game.store);
        let action = adapter.register_restored_game(
            &options.destination_dir,
            &vol1_manifest,
            temp_snap_dir.as_deref(),
        )?;
        if let Some(dir) = temp_snap_dir {
            let _ = fs::remove_dir_all(dir);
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
}

const MAX_EXTRA_PREVIEW_BYTES: usize = 16 * 1024 * 1024;
const BASE64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Pure-Rust standard Base64 encoder for image and PDF preview data URLs.
pub fn encode_base64(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(BASE64_TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(BASE64_TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            BASE64_TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            BASE64_TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Lists optional user-supplied extras and embedded artwork bundled in Volume 1 or `Disk1.iso`.
pub fn list_archive_extras(volume_one_path: &Path) -> Result<Vec<ExtraFileEntry>> {
    let vol1 = VolumeSource::open_path(volume_one_path)?;
    let manifest = vol1.read_manifest()?;

    let mut entries = manifest.extensions.extras;
    let mut seen: std::collections::HashSet<String> =
        entries.iter().map(|e| e.relative_path.clone()).collect();

    if let VolumeSource::Directory(ref dir) = vol1 {
        for sub in ["extras", "artwork"] {
            let sub_dir = dir.join(".coldshelf").join(sub);
            if !sub_dir.is_dir() {
                continue;
            }
            if let Ok(read_dir) = fs::read_dir(&sub_dir) {
                for entry in read_dir.flatten() {
                    let path = entry.path();
                    if !path.is_file() {
                        continue;
                    }
                    let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                        continue;
                    };
                    if sub == "artwork" && fname == "artwork.json" {
                        continue;
                    }
                    let rel = format!(".coldshelf/{sub}/{fname}");
                    if seen.insert(rel.clone()) {
                        let bytes = fs::read(&path)?;
                        entries.push(ExtraFileEntry {
                            relative_path: rel,
                            file_name: fname.to_owned(),
                            size_bytes: bytes.len() as u64,
                            mime_type: detect_mime_type(&path).to_owned(),
                            blake3: blake3::hash(&bytes).to_hex().to_string(),
                        });
                    }
                }
            }
        }
    } else {
        for candidate in [
            ".coldshelf/artwork/cover.jpg",
            ".coldshelf/artwork/cover.png",
            ".coldshelf/artwork/hero.jpg",
            ".coldshelf/artwork/logo.png",
        ] {
            if !seen.contains(candidate) {
                if let Ok(bytes) = vol1.read_bytes(candidate) {
                    let fname = candidate.rsplit('/').next().unwrap_or(candidate).to_owned();
                    entries.push(ExtraFileEntry {
                        relative_path: candidate.to_owned(),
                        file_name: fname.clone(),
                        size_bytes: bytes.len() as u64,
                        mime_type: detect_mime_type(Path::new(&fname)).to_owned(),
                        blake3: blake3::hash(&bytes).to_hex().to_string(),
                    });
                    seen.insert(candidate.to_owned());
                }
            }
        }
    }

    Ok(entries)
}

/// Safely reads an extra or artwork file from `.coldshelf/extras/` or `.coldshelf/artwork/`
/// inside a directory volume or `Disk1.iso`, rejecting path traversal and oversized previews.
pub fn read_archive_extra_bytes(volume_one_path: &Path, relative_path: &str) -> Result<(String, Vec<u8>)> {
    let normalized = sanitize_rel_str(relative_path)?;
    if !normalized.starts_with(".coldshelf/extras/")
        && !normalized.starts_with(".coldshelf/artwork/")
    {
        return Err(ColdShelfError::InvalidPath(format!(
            "Extra preview path must live under .coldshelf/extras/ or .coldshelf/artwork/: '{normalized}'"
        )));
    }
    let vol1 = VolumeSource::open_path(volume_one_path)?;
    let bytes = vol1.read_bytes(&normalized)?;
    if bytes.len() > MAX_EXTRA_PREVIEW_BYTES {
        return Err(ColdShelfError::InvalidPath(format!(
            "Extra file '{}' exceeds 16 MiB inline preview cap ({} bytes).",
            normalized,
            bytes.len()
        )));
    }
    Ok((detect_mime_type(Path::new(&normalized)).to_owned(), bytes))
}
