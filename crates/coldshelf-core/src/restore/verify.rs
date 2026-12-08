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
use std::sync::{mpsc, Mutex};

const PROGRESS_REPORT_STEP_BYTES: u64 = 4 * 1024 * 1024;
const READAHEAD_BLOCK_BYTES: usize = 4 * 1024 * 1024;
const READAHEAD_QUEUE_DEPTH: usize = 8;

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
    active_reader: Option<Box<dyn Read + Send>>,
    active_chunk_hasher: blake3::Hasher,
    active_chunk_bytes: u64,
    stream_hasher: blake3::Hasher,
    total_stream_read: u64,
    last_reported_bytes: u64,
    last_error: Option<ColdShelfError>,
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
            last_reported_bytes: 0,
            last_error: None,
            verified_chunks: 0,
            stream_verified: false,
        })
    }

    pub(crate) fn take_last_error(&mut self) -> Option<ColdShelfError> {
        self.last_error.take()
    }

    fn report_progress_throttled(&mut self, force: bool) {
        let Some(cb) = self.progress else {
            return;
        };
        if force
            || self.total_stream_read.saturating_sub(self.last_reported_bytes)
                >= PROGRESS_REPORT_STEP_BYTES
        {
            self.last_reported_bytes = self.total_stream_read;
            let detail = self
                .current_manifest
                .volume
                .chunks
                .get(self.chunk_cursor)
                .map(|c| c.path.as_str())
                .unwrap_or("");
            cb.on_progress(
                self.phase,
                self.total_stream_read,
                self.vol1_manifest.archive.compressed_size_bytes,
                detail,
            );
        }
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
            self.last_error = Some(ColdShelfError::Cancelled);
            return Err(io::Error::other("cancelled"));
        }
        if buf.is_empty() {
            return Ok(0);
        }

        loop {
            if self.active_reader.is_none() {
                let has_more = match self.advance_chunk() {
                    Ok(v) => v,
                    Err(e) => {
                        let msg = e.to_string();
                        self.last_error = Some(e);
                        return Err(io::Error::new(io::ErrorKind::InvalidData, msg));
                    }
                };
                if !has_more {
                    if let Err(e) = self.finalize_stream_check() {
                        let msg = e.to_string();
                        self.last_error = Some(e);
                        return Err(io::Error::new(io::ErrorKind::InvalidData, msg));
                    }
                    self.report_progress_throttled(true);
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
                    self.report_progress_throttled(false);
                    return Ok(n);
                }
                let has_more = match self.advance_chunk() {
                    Ok(v) => v,
                    Err(e) => {
                        let msg = e.to_string();
                        self.last_error = Some(e);
                        return Err(io::Error::new(io::ErrorKind::InvalidData, msg));
                    }
                };
                if !has_more {
                    if let Err(e) = self.finalize_stream_check() {
                        let msg = e.to_string();
                        self.last_error = Some(e);
                        return Err(io::Error::new(io::ErrorKind::InvalidData, msg));
                    }
                    self.report_progress_throttled(true);
                    return Ok(0);
                }
            }
        }
    }
}

pub(crate) struct PipelinedChunkReader<'a> {
    rx: mpsc::Receiver<Result<Vec<u8>>>,
    recycle_tx: mpsc::SyncSender<Vec<u8>>,
    aborted: &'a AtomicBool,
    cur_buf: Vec<u8>,
    cur_pos: usize,
    eof: bool,
    stream_error: Option<ColdShelfError>,
}

impl<'a> PipelinedChunkReader<'a> {
    pub(crate) fn take_error(&mut self) -> Option<ColdShelfError> {
        self.stream_error.take()
    }
}

impl Drop for PipelinedChunkReader<'_> {
    fn drop(&mut self) {
        self.aborted.store(true, Ordering::Relaxed);
    }
}

impl Read for PipelinedChunkReader<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() || self.eof {
            return Ok(0);
        }

        while self.cur_pos >= self.cur_buf.len() {
            if !self.cur_buf.is_empty() {
                let mut recycled = std::mem::take(&mut self.cur_buf);
                recycled.clear();
                let _ = self.recycle_tx.try_send(recycled);
                self.cur_pos = 0;
            }
            match self.rx.recv() {
                Ok(Ok(next_buf)) => {
                    self.cur_buf = next_buf;
                    self.cur_pos = 0;
                }
                Ok(Err(err)) => {
                    let msg = err.to_string();
                    self.stream_error = Some(err);
                    return Err(io::Error::new(io::ErrorKind::InvalidData, msg));
                }
                Err(_) => {
                    self.eof = true;
                    return Ok(0);
                }
            }
        }

        let avail = self.cur_buf.len() - self.cur_pos;
        let to_copy = avail.min(out.len());
        out[..to_copy].copy_from_slice(&self.cur_buf[self.cur_pos..self.cur_pos + to_copy]);
        self.cur_pos += to_copy;
        Ok(to_copy)
    }
}

/// Overlaps sequential USB/ISO chunk reading & BLAKE3 hashing on a scoped producer
/// thread with Zstd decompression, tar parsing, and SSD extraction on the consumer thread.
pub(crate) fn run_with_readahead_chunk_reader<F, T>(
    vol1_path: &Path,
    vol1_manifest: &ArchiveManifest,
    provider: &dyn VolumeProvider,
    progress: Option<&dyn ProgressReporter>,
    cancel: Option<&AtomicBool>,
    phase: &str,
    consume: F,
) -> Result<(usize, T)>
where
    F: FnOnce(&mut PipelinedChunkReader<'_>) -> Result<T>,
{
    let chunk_reader = MultiVolumeChunkReader::new(
        vol1_path,
        vol1_manifest,
        provider,
        progress,
        cancel,
        phase,
    )?;

    let (data_tx, data_rx) = mpsc::sync_channel::<Result<Vec<u8>>>(READAHEAD_QUEUE_DEPTH);
    let (recycle_tx, recycle_rx) = mpsc::sync_channel::<Vec<u8>>(READAHEAD_QUEUE_DEPTH);
    for _ in 0..READAHEAD_QUEUE_DEPTH {
        let _ = recycle_tx.try_send(Vec::with_capacity(READAHEAD_BLOCK_BYTES));
    }

    let aborted = AtomicBool::new(false);
    let aborted_ref = &aborted;
    let producer_error: Mutex<Option<ColdShelfError>> = Mutex::new(None);
    let producer_error_ref = &producer_error;

    std::thread::scope(|scope| {
        let mut reader = chunk_reader;
        let producer_handle = scope.spawn(move || -> usize {
            loop {
                if aborted_ref.load(Ordering::Relaxed) {
                    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                        if let Ok(mut slot) = producer_error_ref.lock() {
                            *slot = Some(ColdShelfError::Cancelled);
                        }
                    } else if let Some(mismatch) = reader.verify_active_chunk_on_error() {
                        if let Ok(mut slot) = producer_error_ref.lock() {
                            *slot = Some(mismatch);
                        }
                    }
                    break;
                }

                let mut buf = recycle_rx
                    .try_recv()
                    .unwrap_or_else(|_| Vec::with_capacity(READAHEAD_BLOCK_BYTES));
                buf.resize(READAHEAD_BLOCK_BYTES, 0);
                let mut filled = 0usize;
                let mut hit_eof = false;
                let mut err_opt: Option<ColdShelfError> = None;

                while filled < buf.len() {
                    if aborted_ref.load(Ordering::Relaxed) {
                        break;
                    }
                    match reader.read(&mut buf[filled..]) {
                        Ok(0) => {
                            hit_eof = true;
                            break;
                        }
                        Ok(n) => filled += n,
                        Err(io_err) => {
                            let core_err = reader
                                .take_last_error()
                                .unwrap_or_else(|| handle_tar_io_error(&mut reader, io_err, cancel));
                            err_opt = Some(core_err);
                            break;
                        }
                    }
                }

                if filled > 0 && !aborted_ref.load(Ordering::Relaxed) {
                    buf.truncate(filled);
                    if data_tx.send(Ok(buf)).is_err() {
                        // Consumer dropped receiver (early abort / Zstd frame failure): inspect active chunk.
                        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                            if let Ok(mut slot) = producer_error_ref.lock() {
                                *slot = Some(ColdShelfError::Cancelled);
                            }
                        } else if let Some(mismatch) = reader.verify_active_chunk_on_error() {
                            if let Ok(mut slot) = producer_error_ref.lock() {
                                *slot = Some(mismatch);
                            }
                        }
                        break;
                    }
                }

                if let Some(err) = err_opt {
                    if let Ok(mut slot) = producer_error_ref.lock() {
                        *slot = Some(err);
                    }
                    // Send a companion marker so consumer wakes cleanly if still reading.
                    let _ = data_tx.send(Err(ColdShelfError::Cancelled));
                    break;
                }

                if hit_eof {
                    break;
                }
            }
            reader.verified_chunks
        });

        let mut pipe_reader = PipelinedChunkReader {
            rx: data_rx,
            recycle_tx,
            aborted: &aborted,
            cur_buf: Vec::new(),
            cur_pos: 0,
            eof: false,
            stream_error: None,
        };

        let consumer_res = consume(&mut pipe_reader);
        let pipe_err = pipe_reader.take_error();
        aborted.store(true, Ordering::Relaxed);
        drop(pipe_reader);

        let verified_chunks = producer_handle.join().unwrap_or(0);
        let prod_err = producer_error_ref
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
            .or(pipe_err);

        match consumer_res {
            Ok(val) => {
                if let Some(err) = prod_err {
                    Err(err)
                } else {
                    Ok((verified_chunks, val))
                }
            }
            Err(err) => Err(prod_err.unwrap_or(err)),
        }
    })
}

fn handle_tar_io_error(
    chunk_reader: &mut MultiVolumeChunkReader<'_>,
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

pub(crate) fn map_stream_err(err: io::Error, cancel: Option<&AtomicBool>) -> ColdShelfError {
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
        hook: None,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::restore::{inspect_volume, list_archive_extras, resolve_store_restore_targets, SiblingOnlyVolumeProvider};
    use crate::storage::{list_classified_storage_volumes, StorageEligibility};
    use crate::stores::ScanConfig;
    use std::fs;
    use std::sync::atomic::AtomicU64;
    use std::time::Instant;

    #[test]
    fn pipelined_verify_catches_chunk_corruption_and_cancellation() {
        use crate::archive::{pack_archive, ArchiveJobOptions};
        use crate::model::{GameEntry, MediaPreset, Platform, StoreKind};
        use crate::restore::extract::check_restore_free_space;
        use tempfile::tempdir;

        let tmp = tempdir().unwrap();
        let src = tmp.path().join("GameSrc");
        fs::create_dir_all(&src).unwrap();
        let payload = vec![0x3Cu8; 512 * 1024];
        fs::write(src.join("big.bin"), &payload).unwrap();

        let game = GameEntry {
            title: "Pipeline Verify Test".to_owned(),
            store: StoreKind::Manual,
            store_app_id: "pv-1".to_owned(),
            build_version: "1.0".to_owned(),
            install_path: src.clone(),
            install_dir_name: "GameSrc".to_owned(),
            executable_rel_path: None,
            size_bytes: payload.len() as u64,
            platform: Platform::current(),
        };

        let out = tmp.path().join("Out");
        let packed = pack_archive(
            &game,
            &ArchiveJobOptions {
                source_dir: src,
                output_dir: out,
                media_preset: MediaPreset::SingleDrive,
                custom_volume_bytes: None,
                max_chunk_bytes: None,
                compression_level: 1,
                emit_iso: false,
                parity_redundancy_pct: None,
                extra_files: Vec::new(),
                extra_notes: Default::default(),
            },
            None,
            None,
        )
        .unwrap();
        let vol_dir = &packed.output_paths[0];

        // 1. Pre-flight free-space check rejects absurdly huge size cleanly.
        let space_err = check_restore_free_space(tmp.path(), u64::MAX / 2).unwrap_err();
        assert!(matches!(space_err, ColdShelfError::InsufficientSpace { .. }));

        // 2. Cooperative cancel aborts cleanly without hanging.
        let cancel_flag = AtomicBool::new(true);
        let cancelled = verify_archive(
            vol_dir,
            &SiblingOnlyVolumeProvider,
            None,
            Some(&cancel_flag),
        )
        .unwrap_err();
        assert!(matches!(cancelled, ColdShelfError::Cancelled));

        // 3. Valid archive passes pipelined verify.
        let report =
            verify_archive(vol_dir, &SiblingOnlyVolumeProvider, None, None).unwrap();
        assert_eq!(report.verified_files, 1);
        assert!(report.stream_blake3_valid);

        // 4. Corrupting the chunk file surfaces ChecksumMismatch.
        let chunk_rel = &packed.manifest.volume.chunks[0].path;
        let chunk_path = vol_dir.join(chunk_rel);
        let mut bytes = std::fs::read(&chunk_path).unwrap();
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xFF;
        std::fs::write(&chunk_path, &bytes).unwrap();

        let corrupt_err =
            verify_archive(vol_dir, &SiblingOnlyVolumeProvider, None, None).unwrap_err();
        assert!(
            matches!(corrupt_err, ColdShelfError::ChecksumMismatch { .. }),
            "expected ChecksumMismatch, got {corrupt_err:?}"
        );
    }

    #[test]
    #[ignore = "Requires a removable USB drive with a ColdShelf archive; strictly read-only"]
    fn bench_plug_and_play_readonly_from_env() {
        let limit_mib: u64 = std::env::var("COLDSHELF_BENCH_LIMIT_MIB")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(3072);
        let warmup_mib: u64 = std::env::var("COLDSHELF_BENCH_WARMUP_MIB")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let limit_bytes = limit_mib * 1024 * 1024;
        let warmup_bytes = warmup_mib * 1024 * 1024;

        let t_disc = Instant::now();
        let volumes = list_classified_storage_volumes();
        let disc_ms = t_disc.elapsed().as_secs_f64() * 1000.0;

        let discovered = volumes.iter().find(|v| {
            v.eligibility == StorageEligibility::EligibleRemovable && v.manifest.is_some()
        });
        let archive_dir = if let Some(override_path) = std::env::var_os("COLDSHELF_BENCH_ARCHIVE") {
            std::path::PathBuf::from(override_path)
        } else if let Some(dev) = discovered {
            dev.manifest
                .as_ref()
                .and_then(|m| m.archive_path.clone())
                .unwrap_or_else(|| std::path::PathBuf::from(&dev.mount_path))
        } else {
            panic!("No eligible removable ColdShelf archive found via list_classified_storage_volumes()");
        };

        println!("[PNP-BENCH] discovery_ms={disc_ms:.2} archive_dir={}", archive_dir.display());
        if let Some(dev) = discovered {
            if let Some(m) = &dev.manifest {
                println!(
                    "[PNP-BENCH] detected mount={} label={} title='{}' compressed={} original={}",
                    dev.mount_path, dev.label, m.game_title, m.compressed_size_bytes, m.original_size_bytes
                );
            }
        }

        let t_inspect = Instant::now();
        let manifest = inspect_volume(&archive_dir).expect("inspect_volume");
        let inspect_ms = t_inspect.elapsed().as_secs_f64() * 1000.0;

        let t_extras = Instant::now();
        let extras = list_archive_extras(&archive_dir).unwrap_or_default();
        let extras_ms = t_extras.elapsed().as_secs_f64() * 1000.0;

        let t_target = Instant::now();
        let target = resolve_store_restore_targets(
            manifest.game.store,
            &manifest.game.original_install_dir,
            &manifest.game.title,
            Some(manifest.archive.original_size_bytes),
            &ScanConfig::default(),
        );
        let target_ms = t_target.elapsed().as_secs_f64() * 1000.0;
        let parity_present = archive_dir
            .join(".coldshelf")
            .join("parity")
            .join("parity_meta.json")
            .is_file();

        println!(
            "[PNP-BENCH] inspect_ms={inspect_ms:.2} extras_ms={extras_ms:.2} extras_count={} target_ms={target_ms:.2} recommended_dir={} target_reason={} parity_present={}",
            extras.len(),
            target.recommended_dir.display(),
            target.reason,
            parity_present
        );

        struct BenchReporter {
            bytes: AtomicU64,
            warmup_bytes: AtomicU64,
            warmup_ms: AtomicU64,
            origin: Instant,
            warmup: u64,
            limit: u64,
            cancel: AtomicBool,
        }
        impl ProgressReporter for BenchReporter {
            fn on_progress(&self, _phase: &str, processed: u64, _total: u64, _detail: &str) {
                self.bytes.store(processed, Ordering::Relaxed);
                if self.warmup > 0
                    && processed >= self.warmup
                    && self.warmup_bytes.load(Ordering::Relaxed) == 0
                {
                    let _ = self.warmup_bytes.compare_exchange(
                        0,
                        processed,
                        Ordering::Relaxed,
                        Ordering::Relaxed,
                    );
                    let _ = self.warmup_ms.compare_exchange(
                        0,
                        self.origin.elapsed().as_millis() as u64,
                        Ordering::Relaxed,
                        Ordering::Relaxed,
                    );
                }
                if self.limit > 0 && processed >= self.limit {
                    self.cancel.store(true, Ordering::Relaxed);
                }
            }
        }

        let t_stream = Instant::now();
        let reporter = BenchReporter {
            bytes: AtomicU64::new(0),
            warmup_bytes: AtomicU64::new(0),
            warmup_ms: AtomicU64::new(0),
            origin: t_stream,
            warmup: warmup_bytes,
            limit: limit_bytes,
            cancel: AtomicBool::new(false),
        };

        let res = verify_archive(
            &archive_dir,
            &SiblingOnlyVolumeProvider,
            Some(&reporter),
            Some(&reporter.cancel),
        );
        let elapsed = t_stream.elapsed().as_secs_f64();
        let processed = reporter.bytes.load(Ordering::Relaxed);
        let mib_s = (processed as f64 / (1024.0 * 1024.0)) / elapsed.max(1e-6);

        let w_bytes = reporter.warmup_bytes.load(Ordering::Relaxed);
        let w_elapsed = reporter.warmup_ms.load(Ordering::Relaxed) as f64 / 1000.0;
        let cold_info = if warmup_bytes > 0 && processed > w_bytes && elapsed > w_elapsed {
            let cold_bytes = processed - w_bytes;
            let cold_s = elapsed - w_elapsed;
            let cold_mib_s = (cold_bytes as f64 / (1024.0 * 1024.0)) / cold_s.max(1e-6);
            format!(
                " cold_window_mib={:.2} cold_elapsed_s={cold_s:.2} cold_speed_mib_s={cold_mib_s:.2}",
                cold_bytes as f64 / (1024.0 * 1024.0)
            )
        } else {
            String::new()
        };

        match res {
            Ok(report) => {
                println!(
                    "[PNP-BENCH] FULL_VERIFY title='{}' chunks={} files={} bytes={} elapsed_s={elapsed:.2} speed_mib_s={mib_s:.2}{cold_info}",
                    report.game_title, report.verified_chunks, report.verified_files, processed
                );
            }
            Err(ColdShelfError::Cancelled) => {
                println!(
                    "[PNP-BENCH] SAMPLED_VERIFY bytes={} ({:.2} MiB) elapsed_s={elapsed:.2} speed_mib_s={mib_s:.2}{cold_info}",
                    processed,
                    processed as f64 / (1024.0 * 1024.0)
                );
            }
            Err(e) => panic!("unexpected verify error: {e:?}"),
        }
    }
}
