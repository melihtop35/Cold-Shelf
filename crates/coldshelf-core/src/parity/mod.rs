use crate::error::{ColdShelfError, Result};
use crate::model::{ChunkEntry, ProgressReporter};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;
use std::time::Instant;
use walkdir::WalkDir;

const PARITY_DIR_REL: &str = ".coldshelf/parity";
const PARITY_META_FILE: &str = "parity_meta.json";
const DEFAULT_DATA_SHARDS: usize = 16;
const DEFAULT_STRIPE_BYTES: usize = 8 * 1024 * 1024;
const SMALL_STRIPE_BYTES: usize = 4 * 1024 * 1024;
const SUBBLOCK_BYTES: usize = 64 * 1024;
const IO_BUF_BYTES: usize = 4 * 1024 * 1024;

/// Precomputed 64 KiB `GF(2^8)` multiplication lookup table (`0x11D` polynomial).
static GF_MUL_TABLE: LazyLock<Box<[[u8; 256]; 256]>> = LazyLock::new(|| {
    let mut table = Box::new([[0u8; 256]; 256]);
    for (a, row) in table.iter_mut().enumerate() {
        for (b, cell) in row.iter_mut().enumerate() {
            *cell = gf_mul(a as u8, b as u8);
        }
    }
    table
});

/// Overall bit-rot health classification for an archive volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ShelfHealthStatus {
    Healthy,
    DamagedRepairable,
    DamagedUnrepairable,
    NoParityData,
}

/// Recorded layout and checksums for systematic Cauchy Reed-Solomon parity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParityMetadata {
    pub version: u32,
    pub redundancy_pct: u8,
    pub data_shards: usize,
    pub parity_shards: usize,
    pub shard_size_bytes: usize,
    pub total_data_bytes: u64,
    pub payload_files: Vec<ParityPayloadFile>,
    pub data_block_hashes: Vec<String>,
    pub parity_block_hashes: Vec<String>,
}

/// Ordered payload file range covered by systematic RS parity blocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParityPayloadFile {
    pub relative_path: String,
    pub size_bytes: u64,
    pub blake3: String,
}

/// Diagnostic report returned by `scan_shelf_health`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ShelfHealthReport {
    pub volume_dir: PathBuf,
    pub status: ShelfHealthStatus,
    pub redundancy_pct: u8,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_data_shards: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_parity_shards: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number[]"))]
    pub damaged_data_shards: Vec<usize>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number[]"))]
    pub damaged_parity_shards: Vec<usize>,
    pub damaged_files: Vec<String>,
    pub message: String,
}

/// Result returned by `repair_shelf_volume`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ShelfRepairReport {
    pub volume_dir: PathBuf,
    pub repaired: bool,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub repaired_data_shards: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub repaired_parity_shards: usize,
    pub final_status: ShelfHealthStatus,
    pub message: String,
}

/// GF(2^8) multiplication using AES/ISO-18004 primitive polynomial `x^8 + x^4 + x^3 + x^2 + 1` (`0x11D`).
#[inline]
fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut acc = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            acc ^= a;
        }
        let carry = a & 0x80;
        a <<= 1;
        if carry != 0 {
            a ^= 0x1D;
        }
        b >>= 1;
    }
    acc
}

fn gf_pow(mut base: u8, mut exp: u8) -> u8 {
    let mut res = 1u8;
    while exp > 0 {
        if (exp & 1) != 0 {
            res = gf_mul(res, base);
        }
        base = gf_mul(base, base);
        exp >>= 1;
    }
    res
}

#[inline]
fn gf_inv(a: u8) -> Result<u8> {
    if a == 0 {
        return Err(ColdShelfError::IsoFormat(
            "Division by zero in GF(2^8) parity solver.".to_owned(),
        ));
    }
    Ok(gf_pow(a, 254))
}

/// Builds a `(K + M) x K` systematic Cauchy encoding matrix:
/// top `K` rows are `I_K`, bottom `M` rows are `inv((K + r) ^ c)`.
fn build_systematic_matrix(k: usize, m: usize) -> Result<Vec<Vec<u8>>> {
    if k == 0 || k + m > 255 {
        return Err(ColdShelfError::InvalidPath(format!(
            "Unsupported RS shard count k={k}, m={m} (must satisfy 1 <= k and k+m <= 255)."
        )));
    }
    let mut mat = vec![vec![0u8; k]; k + m];
    for (i, row) in mat.iter_mut().take(k).enumerate() {
        row[i] = 1;
    }
    for r in 0..m {
        let y = (k + r) as u8;
        for (c, cell) in mat[k + r].iter_mut().enumerate().take(k) {
            let x = c as u8;
            *cell = gf_inv(y ^ x)?;
        }
    }
    Ok(mat)
}

fn invert_gf_matrix(mut a: Vec<Vec<u8>>) -> Result<Vec<Vec<u8>>> {
    let n = a.len();
    let mut inv = vec![vec![0u8; n]; n];
    for (i, row) in inv.iter_mut().enumerate() {
        row[i] = 1;
    }

    for col in 0..n {
        let pivot_row = (col..n)
            .find(|&r| a[r][col] != 0)
            .ok_or_else(|| ColdShelfError::IsoFormat("Singular RS decoding matrix.".to_owned()))?;
        if pivot_row != col {
            a.swap(col, pivot_row);
            inv.swap(col, pivot_row);
        }
        let inv_pivot = gf_inv(a[col][col])?;
        for c in 0..n {
            a[col][c] = gf_mul(a[col][c], inv_pivot);
            inv[col][c] = gf_mul(inv[col][c], inv_pivot);
        }
        for r in 0..n {
            if r != col && a[r][col] != 0 {
                let factor = a[r][col];
                for c in 0..n {
                    a[r][c] ^= gf_mul(factor, a[col][c]);
                    inv[r][c] ^= gf_mul(factor, inv[col][c]);
                }
            }
        }
    }
    Ok(inv)
}

/// Computes `out[..] = sum_i coeffs[i] * shards[i][..]` in parallel 64 KiB L1/L2-friendly sub-blocks
/// using the precomputed `GF_MUL_TABLE` lookup table.
fn mul_row_into_parallel(coeffs: &[u8], shards: &[&[u8]], out: &mut [u8]) {
    let table = &*GF_MUL_TABLE;
    out.par_chunks_mut(SUBBLOCK_BYTES)
        .enumerate()
        .for_each(|(chunk_idx, out_chunk)| {
            let start = chunk_idx * SUBBLOCK_BYTES;
            let len = out_chunk.len();
            out_chunk.fill(0);
            for (&coeff, &shard) in coeffs.iter().zip(shards.iter()) {
                if coeff == 0 {
                    continue;
                }
                let src_slice = &shard[start..start + len];
                if coeff == 1 {
                    for (dst, &src) in out_chunk.iter_mut().zip(src_slice.iter()) {
                        *dst ^= src;
                    }
                } else {
                    let mul_row = &table[coeff as usize];
                    for (dst, &src) in out_chunk.iter_mut().zip(src_slice.iter()) {
                        *dst ^= mul_row[src as usize];
                    }
                }
            }
        });
}

/// Streaming BLAKE3 hash of a single file using a reusable I/O buffer (never loads full file into RAM).
fn stream_hash_file(
    path: &Path,
    buf: &mut [u8],
    cancel: Option<&AtomicBool>,
) -> Result<(u64, String)> {
    stream_hash_file_with_progress(path, buf, cancel, |_| {})
}

fn stream_hash_file_with_progress<F>(
    path: &Path,
    buf: &mut [u8],
    cancel: Option<&AtomicBool>,
    mut on_chunk: F,
) -> Result<(u64, String)>
where
    F: FnMut(u64),
{
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut total = 0u64;
    loop {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(ColdShelfError::Cancelled);
        }
        let n = file.read(buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
        on_chunk(n as u64);
    }
    Ok((total, hasher.finalize().to_hex().to_string()))
}

fn collect_payload_rel_paths_sorted(
    volume_dir: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<String>> {
    let payload_root = volume_dir.join("payload");
    if !payload_root.is_dir() {
        return Ok(Vec::new());
    }

    let mut rel_paths = Vec::new();
    for entry in WalkDir::new(&payload_root) {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(ColdShelfError::Cancelled);
        }
        let entry = entry?;
        if entry.file_type().is_file() {
            let rel = entry
                .path()
                .strip_prefix(volume_dir)
                .map_err(|e| ColdShelfError::InvalidPath(e.to_string()))?;
            let rel_slash = rel.to_string_lossy().replace('\\', "/");
            rel_paths.push(rel_slash);
        }
    }
    rel_paths.sort();
    Ok(rel_paths)
}

fn is_valid_blake3_hex(digest: &str) -> bool {
    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
}

fn try_resolve_from_known_chunks(
    volume_dir: &Path,
    rel_paths: &[String],
    known_chunks: &[ChunkEntry],
) -> Result<Option<Vec<ParityPayloadFile>>> {
    if known_chunks.is_empty() || known_chunks.len() != rel_paths.len() {
        return Ok(None);
    }
    let chunk_map: BTreeMap<&str, &ChunkEntry> =
        known_chunks.iter().map(|c| (c.path.as_str(), c)).collect();
    if chunk_map.len() != rel_paths.len() {
        return Ok(None);
    }

    let mut files = Vec::with_capacity(rel_paths.len());
    for rel in rel_paths {
        let Some(chunk) = chunk_map.get(rel.as_str()) else {
            return Ok(None);
        };
        if !is_valid_blake3_hex(&chunk.blake3) {
            return Ok(None);
        }
        let full = volume_dir.join(rel);
        let meta_len = fs::metadata(&full)?.len();
        if meta_len != chunk.size_bytes {
            return Ok(None);
        }
        files.push(ParityPayloadFile {
            relative_path: rel.clone(),
            size_bytes: chunk.size_bytes,
            blake3: chunk.blake3.to_ascii_lowercase(),
        });
    }
    Ok(Some(files))
}

fn try_resolve_from_volumes_b3(
    volume_dir: &Path,
    rel_paths: &[String],
) -> Result<Option<Vec<ParityPayloadFile>>> {
    let volumes_b3_path = volume_dir.join(".coldshelf").join("volumes.b3");
    if !volumes_b3_path.is_file() {
        return Ok(None);
    }
    let Ok(raw) = fs::read(&volumes_b3_path) else {
        return Ok(None);
    };
    let Ok(parsed) = crate::restore::parse_checksums_b3(&raw) else {
        return Ok(None);
    };

    let mut files = Vec::with_capacity(rel_paths.len());
    for rel in rel_paths {
        let Some(digest) = parsed.get(rel.as_str()) else {
            return Ok(None);
        };
        if !is_valid_blake3_hex(digest) {
            return Ok(None);
        }
        let full = volume_dir.join(rel);
        let size_bytes = fs::metadata(&full)?.len();
        files.push(ParityPayloadFile {
            relative_path: rel.clone(),
            size_bytes,
            blake3: digest.clone(),
        });
    }
    Ok(Some(files))
}

fn resolve_payload_files(
    volume_dir: &Path,
    known_chunks: Option<&[ChunkEntry]>,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<ParityPayloadFile>> {
    let rel_paths = collect_payload_rel_paths_sorted(volume_dir, cancel)?;
    if rel_paths.is_empty() {
        return Ok(Vec::new());
    }

    if let Some(chunks) = known_chunks {
        if let Some(files) = try_resolve_from_known_chunks(volume_dir, &rel_paths, chunks)? {
            crate::diag::log_info(
                "parity",
                format!(
                    "Reused {} pre-computed ChunkEntry BLAKE3 digests (skipped full payload re-hash) volume={}",
                    files.len(),
                    volume_dir.display()
                ),
            );
            return Ok(files);
        }
    }

    if let Some(files) = try_resolve_from_volumes_b3(volume_dir, &rel_paths)? {
        crate::diag::log_info(
            "parity",
            format!(
                "Reused {} pre-computed volumes.b3 BLAKE3 digests (skipped full payload re-hash) volume={}",
                files.len(),
                volume_dir.display()
            ),
        );
        return Ok(files);
    }

    let mut io_buf = vec![0u8; IO_BUF_BYTES];
    let mut files = Vec::with_capacity(rel_paths.len());
    for rel in rel_paths {
        let full = volume_dir.join(&rel);
        let (size_bytes, hash) = stream_hash_file(&full, &mut io_buf, cancel)?;
        files.push(ParityPayloadFile {
            relative_path: rel,
            size_bytes,
            blake3: hash,
        });
    }
    Ok(files)
}

#[derive(Debug, Clone)]
struct PayloadSegment {
    full_path: PathBuf,
    logical_start: u64,
    size_bytes: u64,
}

/// Seekable logical-stream reader over ordered payload files.
/// Zero-fills past `total_data_bytes` or if a damaged file is missing/truncated on disk.
struct LogicalPayloadReader {
    segments: Vec<PayloadSegment>,
    handles: Vec<Option<File>>,
    total_data_bytes: u64,
}

impl LogicalPayloadReader {
    fn open(volume_dir: &Path, files: &[ParityPayloadFile], total_data_bytes: u64) -> Self {
        let mut segments = Vec::with_capacity(files.len());
        let mut handles = Vec::with_capacity(files.len());
        let keep_open = files.len() <= 128;
        let mut cursor = 0u64;
        for pf in files {
            let full_path = volume_dir.join(&pf.relative_path);
            let handle = if keep_open {
                File::open(&full_path).ok()
            } else {
                None
            };
            segments.push(PayloadSegment {
                full_path,
                logical_start: cursor,
                size_bytes: pf.size_bytes,
            });
            handles.push(handle);
            cursor = cursor.saturating_add(pf.size_bytes);
        }
        Self {
            segments,
            handles,
            total_data_bytes,
        }
    }

    fn read_range(&mut self, global_start: u64, out: &mut [u8]) -> Result<()> {
        out.fill(0);
        if out.is_empty() || global_start >= self.total_data_bytes {
            return Ok(());
        }
        let global_end = global_start
            .saturating_add(out.len() as u64)
            .min(self.total_data_bytes);

        for (seg, handle_slot) in self.segments.iter().zip(self.handles.iter_mut()) {
            let seg_end = seg.logical_start.saturating_add(seg.size_bytes);
            if seg_end <= global_start {
                continue;
            }
            if seg.logical_start >= global_end {
                break;
            }
            let overlap_start = global_start.max(seg.logical_start);
            let overlap_end = global_end.min(seg_end);
            let file_off = overlap_start - seg.logical_start;
            let buf_off = (overlap_start - global_start) as usize;
            let len = (overlap_end - overlap_start) as usize;

            let mut temp_file = None;
            let file_ref = if let Some(f) = handle_slot.as_mut() {
                f
            } else if let Ok(f) = File::open(&seg.full_path) {
                temp_file.insert(f)
            } else {
                continue;
            };

            if file_ref.seek(SeekFrom::Start(file_off)).is_err() {
                continue;
            }
            let target = &mut out[buf_off..buf_off + len];
            let mut filled = 0usize;
            while filled < len {
                match file_ref.read(&mut target[filled..]) {
                    Ok(0) => break,
                    Ok(n) => filled += n,
                    Err(_) => break,
                }
            }
        }
        Ok(())
    }
}

/// Seekable logical-stream writer over ordered payload files for streaming bit-rot repair.
struct LogicalPayloadWriter {
    segments: Vec<PayloadSegment>,
    total_data_bytes: u64,
}

impl LogicalPayloadWriter {
    fn prepare(volume_dir: &Path, files: &[ParityPayloadFile], total_data_bytes: u64) -> Result<Self> {
        let mut segments = Vec::with_capacity(files.len());
        let mut cursor = 0u64;
        for pf in files {
            let full_path = volume_dir.join(&pf.relative_path);
            if let Some(parent) = full_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let f = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&full_path)?;
            f.set_len(pf.size_bytes)?;
            segments.push(PayloadSegment {
                full_path,
                logical_start: cursor,
                size_bytes: pf.size_bytes,
            });
            cursor = cursor.saturating_add(pf.size_bytes);
        }
        Ok(Self {
            segments,
            total_data_bytes,
        })
    }

    fn write_range(&self, global_start: u64, data: &[u8]) -> Result<()> {
        if data.is_empty() || global_start >= self.total_data_bytes {
            return Ok(());
        }
        let global_end = global_start
            .saturating_add(data.len() as u64)
            .min(self.total_data_bytes);

        for seg in &self.segments {
            let seg_end = seg.logical_start.saturating_add(seg.size_bytes);
            if seg_end <= global_start {
                continue;
            }
            if seg.logical_start >= global_end {
                break;
            }
            let overlap_start = global_start.max(seg.logical_start);
            let overlap_end = global_end.min(seg_end);
            let file_off = overlap_start - seg.logical_start;
            let buf_off = (overlap_start - global_start) as usize;
            let len = (overlap_end - overlap_start) as usize;

            let mut f = OpenOptions::new().write(true).open(&seg.full_path)?;
            f.seek(SeekFrom::Start(file_off))?;
            f.write_all(&data[buf_off..buf_off + len])?;
        }
        Ok(())
    }
}

fn parity_shard_path(volume_dir: &Path, parity_idx: usize) -> PathBuf {
    volume_dir
        .join(PARITY_DIR_REL)
        .join(format!("shard_p{parity_idx:03}.rs"))
}

fn choose_stripe_bytes(k: usize, m: usize) -> usize {
    if k + m <= 32 {
        DEFAULT_STRIPE_BYTES
    } else {
        SMALL_STRIPE_BYTES
    }
}

fn choose_generate_io_params(_k: usize, m: usize, shard_size: usize) -> (usize, usize) {
    let (stripe_target, writer_buf_target) = match m {
        0..=2 => (16 * 1024 * 1024, 32 * 1024 * 1024),
        3..=4 => (12 * 1024 * 1024, 24 * 1024 * 1024),
        5..=8 => (8 * 1024 * 1024, 16 * 1024 * 1024),
        9..=16 => (8 * 1024 * 1024, 8 * 1024 * 1024),
        _ => (4 * 1024 * 1024, 4 * 1024 * 1024),
    };
    let stripe_bytes = stripe_target.max(1).min(shard_size.max(1));
    let writer_buf_bytes = writer_buf_target.min(shard_size.max(64 * 1024));
    (stripe_bytes, writer_buf_bytes)
}

/// Generates systematic Reed-Solomon `GF(2^8)` parity shards inside `<volume_dir>/.coldshelf/parity/`.
pub fn generate_volume_parity(volume_dir: &Path, redundancy_pct: u8) -> Result<ParityMetadata> {
    generate_volume_parity_internal(volume_dir, redundancy_pct, None, None, None, None)
}

/// Generates systematic Reed-Solomon `GF(2^8)` parity shards with optional live progress reporting.
pub fn generate_volume_parity_with_progress(
    volume_dir: &Path,
    redundancy_pct: u8,
    progress: Option<&dyn ProgressReporter>,
) -> Result<ParityMetadata> {
    generate_volume_parity_internal(volume_dir, redundancy_pct, None, None, progress, None)
}

/// Generates systematic Reed-Solomon `GF(2^8)` parity shards with live progress reporting and cancellation.
pub fn generate_volume_parity_with_progress_and_cancel(
    volume_dir: &Path,
    redundancy_pct: u8,
    progress: Option<&dyn ProgressReporter>,
    cancel: Option<&AtomicBool>,
) -> Result<ParityMetadata> {
    generate_volume_parity_internal(volume_dir, redundancy_pct, None, None, progress, cancel)
}

/// Generates systematic Reed-Solomon `GF(2^8)` parity shards using pre-computed `ChunkEntry` metadata
/// so the packed payload does not have to be read and re-hashed a second time.
pub fn generate_volume_parity_with_known_chunks(
    volume_dir: &Path,
    redundancy_pct: u8,
    known_chunks: &[ChunkEntry],
    progress: Option<&dyn ProgressReporter>,
    cancel: Option<&AtomicBool>,
) -> Result<ParityMetadata> {
    generate_volume_parity_internal(
        volume_dir,
        redundancy_pct,
        Some(known_chunks),
        None,
        progress,
        cancel,
    )
}

fn generate_volume_parity_internal(
    volume_dir: &Path,
    redundancy_pct: u8,
    known_chunks: Option<&[ChunkEntry]>,
    stripe_override: Option<usize>,
    progress: Option<&dyn ProgressReporter>,
    cancel: Option<&AtomicBool>,
) -> Result<ParityMetadata> {
    let parity_start = Instant::now();
    let pct = redundancy_pct.clamp(5, 100);
    let payload_files = resolve_payload_files(volume_dir, known_chunks, cancel)?;
    if payload_files.is_empty() {
        return Err(ColdShelfError::InvalidPath(format!(
            "No payload files found under '{}' to protect with parity.",
            volume_dir.display()
        )));
    }

    let total_data_bytes: u64 = payload_files.iter().map(|f| f.size_bytes).sum();
    if total_data_bytes == 0 {
        return Err(ColdShelfError::InvalidPath(
            "Payload files are empty; cannot compute parity.".to_owned(),
        ));
    }

    let k = (total_data_bytes as usize).clamp(1, DEFAULT_DATA_SHARDS);
    let shard_size = (total_data_bytes as usize).div_ceil(k).max(1);
    let m = ((k * pct as usize).div_ceil(100)).clamp(2, 64);

    let matrix = build_systematic_matrix(k, m)?;
    let parity_dir = volume_dir.join(PARITY_DIR_REL);
    fs::create_dir_all(&parity_dir)?;

    let (default_stripe, writer_buf_bytes) = choose_generate_io_params(k, m, shard_size);
    let stripe_bytes = stripe_override
        .unwrap_or(default_stripe)
        .max(1)
        .min(shard_size);

    crate::diag::log_info(
        "parity",
        format!(
            "Starting RS {k}+{m} parity generation volume={} total_data_bytes={} shard_size={} stripe_bytes={} writer_buf_bytes={}",
            volume_dir.display(),
            total_data_bytes,
            shard_size,
            stripe_bytes,
            writer_buf_bytes
        ),
    );

    let mut payload_reader = LogicalPayloadReader::open(volume_dir, &payload_files, total_data_bytes);
    let mut data_stripes: Vec<Vec<u8>> = (0..k).map(|_| vec![0u8; stripe_bytes]).collect();
    let mut parity_buf = vec![0u8; stripe_bytes];
    let mut data_hashers: Vec<blake3::Hasher> = (0..k).map(|_| blake3::Hasher::new()).collect();
    let mut parity_hashers: Vec<blake3::Hasher> = (0..m).map(|_| blake3::Hasher::new()).collect();

    let mut parity_writers: Vec<BufWriter<File>> = (0..m)
        .map(|p_idx| {
            let f = File::create(parity_shard_path(volume_dir, p_idx))?;
            Ok(BufWriter::with_capacity(writer_buf_bytes, f))
        })
        .collect::<Result<Vec<_>>>()?;

    // Ensure lookup table is initialized once before entering parallel stripe loop.
    let _ = &*GF_MUL_TABLE;

    let total_work_bytes = total_data_bytes.saturating_add((m as u64).saturating_mul(shard_size as u64));
    let mut work_done = 0u64;
    let mut offset = 0usize;
    let rs_label = format!("RS {k}+{m}");
    if let Some(cb) = progress {
        cb.on_progress("generating_parity", 0, total_work_bytes, &rs_label);
    }

    while offset < shard_size {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            drop(parity_writers);
            drop(payload_reader);
            let _ = fs::remove_dir_all(&parity_dir);
            crate::diag::log_warn(
                "parity",
                format!("Cancelled RS {k}+{m} parity generation at offset={offset}/{shard_size}"),
            );
            return Err(ColdShelfError::Cancelled);
        }
        let len = (shard_size - offset).min(stripe_bytes);
        for (idx, stripe) in data_stripes.iter_mut().enumerate() {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                drop(parity_writers);
                drop(payload_reader);
                let _ = fs::remove_dir_all(&parity_dir);
                return Err(ColdShelfError::Cancelled);
            }
            let global_off = (idx as u64)
                .saturating_mul(shard_size as u64)
                .saturating_add(offset as u64);
            payload_reader.read_range(global_off, &mut stripe[..len])?;
            let valid_in_shard = total_data_bytes.saturating_sub(global_off).min(len as u64);
            work_done = work_done.saturating_add(valid_in_shard);
            if let Some(cb) = progress {
                cb.on_progress(
                    "generating_parity",
                    work_done.min(total_work_bytes),
                    total_work_bytes,
                    &rs_label,
                );
            }
        }

        let data_refs: Vec<&[u8]> = data_stripes.iter().map(|b| &b[..len]).collect();
        data_hashers
            .par_iter_mut()
            .zip(data_refs.par_iter())
            .for_each(|(hasher, slice)| {
                hasher.update(slice);
            });

        for (p_idx, writer) in parity_writers.iter_mut().enumerate() {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                drop(parity_writers);
                drop(payload_reader);
                let _ = fs::remove_dir_all(&parity_dir);
                return Err(ColdShelfError::Cancelled);
            }
            mul_row_into_parallel(&matrix[k + p_idx], &data_refs, &mut parity_buf[..len]);
            parity_hashers[p_idx].update(&parity_buf[..len]);
            writer.write_all(&parity_buf[..len])?;
            work_done = work_done.saturating_add(len as u64);
            if let Some(cb) = progress {
                cb.on_progress(
                    "generating_parity",
                    work_done.min(total_work_bytes),
                    total_work_bytes,
                    &rs_label,
                );
            }
        }

        offset += len;
    }

    for writer in &mut parity_writers {
        writer.flush()?;
    }

    if let Some(cb) = progress {
        cb.on_progress("generating_parity", total_work_bytes, total_work_bytes, &rs_label);
    }

    let elapsed = parity_start.elapsed().as_secs_f64().max(0.001);
    let mib_per_sec = (total_data_bytes as f64 / (1024.0 * 1024.0)) / elapsed;
    crate::diag::log_info(
        "parity",
        format!(
            "Completed RS {k}+{m} parity generation elapsed_s={elapsed:.2} throughput_mib_s={mib_per_sec:.2}"
        ),
    );

    let data_block_hashes: Vec<String> = data_hashers
        .into_iter()
        .map(|h| h.finalize().to_hex().to_string())
        .collect();
    let parity_block_hashes: Vec<String> = parity_hashers
        .into_iter()
        .map(|h| h.finalize().to_hex().to_string())
        .collect();

    let meta = ParityMetadata {
        version: 1,
        redundancy_pct: pct,
        data_shards: k,
        parity_shards: m,
        shard_size_bytes: shard_size,
        total_data_bytes,
        payload_files,
        data_block_hashes,
        parity_block_hashes,
    };

    let meta_json = serde_json::to_string_pretty(&meta)?;
    fs::write(parity_dir.join(PARITY_META_FILE), meta_json)?;
    Ok(meta)
}

fn load_parity_meta(volume_dir: &Path) -> Result<Option<ParityMetadata>> {
    let meta_path = volume_dir.join(PARITY_DIR_REL).join(PARITY_META_FILE);
    if !meta_path.is_file() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&meta_path)?;
    let parsed: ParityMetadata = serde_json::from_str(&raw)?;
    Ok(Some(parsed))
}

/// Scans an archive volume directory against its stored parity metadata and BLAKE3 shard hashes
/// using bounded streaming I/O.
pub fn scan_shelf_health(volume_dir: &Path) -> Result<ShelfHealthReport> {
    scan_shelf_health_with_progress(volume_dir, None)
}

/// Scans an archive volume directory against its stored parity metadata with optional live progress.
pub fn scan_shelf_health_with_progress(
    volume_dir: &Path,
    progress: Option<&dyn ProgressReporter>,
) -> Result<ShelfHealthReport> {
    let Some(meta) = load_parity_meta(volume_dir)? else {
        return Ok(ShelfHealthReport {
            volume_dir: volume_dir.to_path_buf(),
            status: ShelfHealthStatus::NoParityData,
            redundancy_pct: 0,
            total_data_shards: 0,
            total_parity_shards: 0,
            damaged_data_shards: Vec::new(),
            damaged_parity_shards: Vec::new(),
            damaged_files: Vec::new(),
            message: "No ColdShelf Reed-Solomon parity data found on this volume.".to_owned(),
        });
    };

    let mut io_buf = vec![0u8; IO_BUF_BYTES];
    let mut damaged_files = Vec::new();
    let payload_total_bytes: u64 = meta.payload_files.iter().map(|pf| pf.size_bytes).sum();
    if payload_total_bytes > 0 {
        if let Some(cb) = progress {
            let first_rel = meta
                .payload_files
                .first()
                .map(|pf| pf.relative_path.as_str())
                .unwrap_or("");
            cb.on_progress("verifying_payload", 0, payload_total_bytes, first_rel);
        }
    }
    let mut payload_bytes_done = 0u64;
    for pf in &meta.payload_files {
        let path = volume_dir.join(&pf.relative_path);
        let expected_end = payload_bytes_done.saturating_add(pf.size_bytes);
        let ok = stream_hash_file_with_progress(&path, &mut io_buf, None, |n| {
            payload_bytes_done = payload_bytes_done.saturating_add(n);
            if let Some(cb) = progress {
                cb.on_progress(
                    "verifying_payload",
                    payload_bytes_done.min(payload_total_bytes),
                    payload_total_bytes,
                    &pf.relative_path,
                );
            }
        })
        .map(|(sz, hash)| sz == pf.size_bytes && hash == pf.blake3)
        .unwrap_or(false);
        if payload_bytes_done < expected_end {
            payload_bytes_done = expected_end;
            if let Some(cb) = progress {
                cb.on_progress(
                    "verifying_payload",
                    payload_bytes_done.min(payload_total_bytes),
                    payload_total_bytes,
                    &pf.relative_path,
                );
            }
        }
        if !ok {
            damaged_files.push(pf.relative_path.clone());
        }
    }
    if payload_total_bytes > 0 {
        if let Some(cb) = progress {
            cb.on_progress("verifying_payload", payload_total_bytes, payload_total_bytes, "");
        }
    }

    let k = meta.data_shards;
    let shard_size = meta.shard_size_bytes;
    let total_data_bytes = meta.total_data_bytes;
    let stripe_bytes = choose_stripe_bytes(k, meta.parity_shards).min(shard_size.max(1));
    let mut payload_reader =
        LogicalPayloadReader::open(volume_dir, &meta.payload_files, total_data_bytes);
    let mut data_stripes: Vec<Vec<u8>> = (0..k).map(|_| vec![0u8; stripe_bytes]).collect();
    let mut data_hashers: Vec<blake3::Hasher> = (0..k).map(|_| blake3::Hasher::new()).collect();

    if total_data_bytes > 0 {
        if let Some(cb) = progress {
            cb.on_progress("scanning_shards", 0, total_data_bytes, "");
        }
    }
    let mut scanned_bytes = 0u64;
    let mut offset = 0usize;
    while offset < shard_size {
        let len = (shard_size - offset).min(stripe_bytes);
        for (idx, stripe) in data_stripes.iter_mut().enumerate() {
            let global_off = (idx as u64)
                .saturating_mul(shard_size as u64)
                .saturating_add(offset as u64);
            payload_reader.read_range(global_off, &mut stripe[..len])?;
            let valid_in_shard = total_data_bytes.saturating_sub(global_off).min(len as u64);
            scanned_bytes = scanned_bytes.saturating_add(valid_in_shard);
            if total_data_bytes > 0 {
                if let Some(cb) = progress {
                    cb.on_progress(
                        "scanning_shards",
                        scanned_bytes.min(total_data_bytes),
                        total_data_bytes,
                        &format!("shard {}/{k}", idx + 1),
                    );
                }
            }
        }
        data_hashers
            .par_iter_mut()
            .zip(data_stripes.par_iter())
            .for_each(|(hasher, buf)| {
                hasher.update(&buf[..len]);
            });
        offset += len;
    }
    if total_data_bytes > 0 {
        if let Some(cb) = progress {
            cb.on_progress("scanning_shards", total_data_bytes, total_data_bytes, "");
        }
    }

    let mut damaged_data_shards = Vec::new();
    for (idx, (hasher, expected_hash)) in data_hashers
        .into_iter()
        .zip(meta.data_block_hashes.iter())
        .enumerate()
    {
        if hasher.finalize().to_hex().as_str() != expected_hash {
            damaged_data_shards.push(idx);
        }
    }

    let mut damaged_parity_shards = Vec::new();
    let parity_total_bytes =
        (meta.parity_block_hashes.len() as u64).saturating_mul(shard_size as u64);
    if parity_total_bytes > 0 {
        if let Some(cb) = progress {
            cb.on_progress("verifying_parity", 0, parity_total_bytes, "");
        }
    }
    let mut parity_bytes_done = 0u64;
    for (idx, expected_hash) in meta.parity_block_hashes.iter().enumerate() {
        let shard_name = format!("shard_p{idx:03}.rs");
        let p_path = parity_shard_path(volume_dir, idx);
        let expected_end = parity_bytes_done.saturating_add(shard_size as u64);
        let ok = stream_hash_file_with_progress(&p_path, &mut io_buf, None, |n| {
            parity_bytes_done = parity_bytes_done.saturating_add(n);
            if parity_total_bytes > 0 {
                if let Some(cb) = progress {
                    cb.on_progress(
                        "verifying_parity",
                        parity_bytes_done.min(parity_total_bytes),
                        parity_total_bytes,
                        &shard_name,
                    );
                }
            }
        })
        .map(|(sz, hash)| sz == shard_size as u64 && hash == *expected_hash)
        .unwrap_or(false);
        if parity_bytes_done < expected_end {
            parity_bytes_done = expected_end;
            if parity_total_bytes > 0 {
                if let Some(cb) = progress {
                    cb.on_progress(
                        "verifying_parity",
                        parity_bytes_done.min(parity_total_bytes),
                        parity_total_bytes,
                        &shard_name,
                    );
                }
            }
        }
        if !ok {
            damaged_parity_shards.push(idx);
        }
    }
    if parity_total_bytes > 0 {
        if let Some(cb) = progress {
            cb.on_progress("verifying_parity", parity_total_bytes, parity_total_bytes, "");
        }
    }

    let healthy_shards = (meta.data_shards - damaged_data_shards.len())
        + (meta.parity_shards - damaged_parity_shards.len());
    let status = if damaged_data_shards.is_empty()
        && damaged_parity_shards.is_empty()
        && damaged_files.is_empty()
    {
        ShelfHealthStatus::Healthy
    } else if healthy_shards >= meta.data_shards {
        ShelfHealthStatus::DamagedRepairable
    } else {
        ShelfHealthStatus::DamagedUnrepairable
    };

    let message = match status {
        ShelfHealthStatus::Healthy => format!(
            "All {} data shards and {} parity shards passed BLAKE3 verification.",
            meta.data_shards, meta.parity_shards
        ),
        ShelfHealthStatus::DamagedRepairable => format!(
            "Detected {} damaged data shard(s) and {} damaged parity shard(s). Recoverable via GF(2^8) Reed-Solomon ({healthy_shards}/{} healthy shards available).",
            damaged_data_shards.len(),
            damaged_parity_shards.len(),
            meta.data_shards
        ),
        ShelfHealthStatus::DamagedUnrepairable => format!(
            "Damage exceeds parity budget: only {healthy_shards} healthy shards available, {} required.",
            meta.data_shards
        ),
        ShelfHealthStatus::NoParityData => String::new(),
    };

    Ok(ShelfHealthReport {
        volume_dir: volume_dir.to_path_buf(),
        status,
        redundancy_pct: meta.redundancy_pct,
        total_data_shards: meta.data_shards,
        total_parity_shards: meta.parity_shards,
        damaged_data_shards,
        damaged_parity_shards,
        damaged_files,
        message,
    })
}

#[derive(Debug, Clone, Copy)]
enum SurvivingSource {
    Data(usize),
    Parity(usize),
}

/// Repairs bit-rot in payload chunks and/or parity shards using surviving `GF(2^8)` shards
/// via bounded streaming stripes.
pub fn repair_shelf_volume(volume_dir: &Path) -> Result<ShelfRepairReport> {
    repair_shelf_volume_with_progress(volume_dir, None)
}

/// Repairs bit-rot in payload chunks and/or parity shards with optional live progress reporting.
pub fn repair_shelf_volume_with_progress(
    volume_dir: &Path,
    progress: Option<&dyn ProgressReporter>,
) -> Result<ShelfRepairReport> {
    let report = scan_shelf_health_with_progress(volume_dir, progress)?;
    if report.status == ShelfHealthStatus::Healthy {
        return Ok(ShelfRepairReport {
            volume_dir: volume_dir.to_path_buf(),
            repaired: false,
            repaired_data_shards: 0,
            repaired_parity_shards: 0,
            final_status: ShelfHealthStatus::Healthy,
            message: "Volume is already healthy; no repair needed.".to_owned(),
        });
    }
    if report.status != ShelfHealthStatus::DamagedRepairable {
        return Err(ColdShelfError::IsoFormat(report.message));
    }

    let meta = load_parity_meta(volume_dir)?.ok_or_else(|| {
        ColdShelfError::InvalidPath("Parity metadata missing unexpectedly.".to_owned())
    })?;
    let k = meta.data_shards;
    let m = meta.parity_shards;
    let shard_size = meta.shard_size_bytes;
    let matrix = build_systematic_matrix(k, m)?;

    let mut chosen_rows: Vec<Vec<u8>> = Vec::with_capacity(k);
    let mut chosen_sources: Vec<SurvivingSource> = Vec::with_capacity(k);

    for (idx, row) in matrix.iter().enumerate().take(k) {
        if chosen_rows.len() == k {
            break;
        }
        if !report.damaged_data_shards.contains(&idx) {
            chosen_rows.push(row.clone());
            chosen_sources.push(SurvivingSource::Data(idx));
        }
    }

    for p_idx in 0..m {
        if chosen_rows.len() == k {
            break;
        }
        if !report.damaged_parity_shards.contains(&p_idx) {
            chosen_rows.push(matrix[k + p_idx].clone());
            chosen_sources.push(SurvivingSource::Parity(p_idx));
        }
    }

    if chosen_rows.len() < k {
        return Err(ColdShelfError::IsoFormat(
            "Insufficient surviving shards to invert decoding matrix.".to_owned(),
        ));
    }

    let inv = invert_gf_matrix(chosen_rows)?;
    let stripe_bytes = choose_stripe_bytes(k, m).min(shard_size.max(1));

    let mut payload_reader =
        LogicalPayloadReader::open(volume_dir, &meta.payload_files, meta.total_data_bytes);
    let payload_writer =
        LogicalPayloadWriter::prepare(volume_dir, &meta.payload_files, meta.total_data_bytes)?;

    let mut parity_readers: Vec<Option<File>> = (0..m)
        .map(|p_idx| {
            if chosen_sources
                .iter()
                .any(|s| matches!(s, SurvivingSource::Parity(idx) if *idx == p_idx))
            {
                File::open(parity_shard_path(volume_dir, p_idx)).ok()
            } else {
                None
            }
        })
        .collect();

    let mut parity_writers: Vec<(usize, BufWriter<File>)> = report
        .damaged_parity_shards
        .iter()
        .map(|&p_idx| {
            let f = File::create(parity_shard_path(volume_dir, p_idx))?;
            Ok((p_idx, BufWriter::with_capacity(IO_BUF_BYTES, f)))
        })
        .collect::<Result<Vec<_>>>()?;

    let mut surviving_stripes: Vec<Vec<u8>> = (0..k).map(|_| vec![0u8; stripe_bytes]).collect();
    let mut full_data_stripes: Vec<Vec<u8>> = (0..k).map(|_| vec![0u8; stripe_bytes]).collect();
    let mut parity_out_buf = vec![0u8; stripe_bytes];
    let need_all_data_stripes = !report.damaged_parity_shards.is_empty();

    let _ = &*GF_MUL_TABLE;

    let mut offset = 0usize;
    while offset < shard_size {
        let len = (shard_size - offset).min(stripe_bytes);
        if let Some(cb) = progress {
            cb.on_progress("repairing_shards", offset as u64, shard_size as u64, "");
        }
        for (slot, src) in surviving_stripes.iter_mut().zip(chosen_sources.iter()) {
            let buf = &mut slot[..len];
            match *src {
                SurvivingSource::Data(d_idx) => {
                    let global_off = (d_idx as u64)
                        .saturating_mul(shard_size as u64)
                        .saturating_add(offset as u64);
                    payload_reader.read_range(global_off, buf)?;
                }
                SurvivingSource::Parity(p_idx) => {
                    let file = parity_readers[p_idx].as_mut().ok_or_else(|| {
                        ColdShelfError::InvalidPath(format!(
                            "Surviving parity shard {p_idx} unreadable during repair."
                        ))
                    })?;
                    file.seek(SeekFrom::Start(offset as u64))?;
                    file.read_exact(buf)?;
                }
            }
        }

        let surviving_refs: Vec<&[u8]> = surviving_stripes.iter().map(|b| &b[..len]).collect();

        if need_all_data_stripes {
            for (d_idx, data_buf) in full_data_stripes.iter_mut().enumerate() {
                if let Some(surv_pos) = chosen_sources
                    .iter()
                    .position(|s| matches!(s, SurvivingSource::Data(idx) if *idx == d_idx))
                {
                    data_buf[..len].copy_from_slice(&surviving_stripes[surv_pos][..len]);
                } else {
                    mul_row_into_parallel(&inv[d_idx], &surviving_refs, &mut data_buf[..len]);
                }
                if report.damaged_data_shards.contains(&d_idx) {
                    let global_off = (d_idx as u64)
                        .saturating_mul(shard_size as u64)
                        .saturating_add(offset as u64);
                    payload_writer.write_range(global_off, &data_buf[..len])?;
                }
            }

            let data_refs: Vec<&[u8]> = full_data_stripes.iter().map(|b| &b[..len]).collect();
            for (p_idx, writer) in &mut parity_writers {
                mul_row_into_parallel(&matrix[k + *p_idx], &data_refs, &mut parity_out_buf[..len]);
                writer.write_all(&parity_out_buf[..len])?;
            }
        } else {
            for &d_idx in &report.damaged_data_shards {
                mul_row_into_parallel(&inv[d_idx], &surviving_refs, &mut full_data_stripes[0][..len]);
                let global_off = (d_idx as u64)
                    .saturating_mul(shard_size as u64)
                    .saturating_add(offset as u64);
                payload_writer.write_range(global_off, &full_data_stripes[0][..len])?;
            }
        }

        offset += len;
    }

    for (_, writer) in &mut parity_writers {
        writer.flush()?;
    }

    let post_scan = scan_shelf_health_with_progress(volume_dir, progress)?;
    Ok(ShelfRepairReport {
        volume_dir: volume_dir.to_path_buf(),
        repaired: post_scan.status == ShelfHealthStatus::Healthy,
        repaired_data_shards: report.damaged_data_shards.len(),
        repaired_parity_shards: report.damaged_parity_shards.len(),
        final_status: post_scan.status,
        message: post_scan.message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn corrupt_bytes_at(path: &Path, offset: u64, xor_mask: u8, count: usize) -> Result<()> {
        let mut file = OpenOptions::new().read(true).write(true).open(path)?;
        file.seek(SeekFrom::Start(offset))?;
        let mut buf = vec![0u8; count];
        let n = file.read(&mut buf)?;
        for b in &mut buf[..n] {
            *b ^= xor_mask;
        }
        file.seek(SeekFrom::Start(offset))?;
        file.write_all(&buf[..n])?;
        Ok(())
    }

    /// Reference single-threaded full-buffer GF(2^8) parity calculation for compatibility tests.
    fn naive_mul_row_by_shards(coeffs: &[u8], shards: &[&[u8]], shard_size: usize) -> Vec<u8> {
        let mut out = vec![0u8; shard_size];
        for (&coeff, &shard) in coeffs.iter().zip(shards.iter()) {
            if coeff == 0 {
                continue;
            }
            for (dst, &src) in out.iter_mut().zip(shard.iter()) {
                *dst ^= gf_mul(coeff, src);
            }
        }
        out
    }

    #[test]
    fn generates_parity_and_repairs_multi_shard_bit_rot() {
        let tmp = tempdir().unwrap();
        let vol = tmp.path().join("Vol1");
        fs::create_dir_all(vol.join("payload")).unwrap();

        let original: Vec<u8> = (0..16_384).map(|i| ((i * 37 + 13) % 251) as u8).collect();
        let chunk_path = vol.join("payload/data.tar.zst.001");
        fs::write(&chunk_path, &original).unwrap();

        let meta = generate_volume_parity(&vol, 20).unwrap();
        assert_eq!(meta.data_shards, 16);
        assert!(meta.parity_shards >= 4);

        let clean = scan_shelf_health(&vol).unwrap();
        assert_eq!(clean.status, ShelfHealthStatus::Healthy);

        // Corrupt 2 distinct payload shard regions + 1 parity shard (within 4-parity budget)
        corrupt_bytes_at(&chunk_path, 128, 0xA5, 64).unwrap();
        corrupt_bytes_at(&chunk_path, 4_200, 0x5A, 64).unwrap();
        corrupt_bytes_at(&parity_shard_path(&vol, 1), 10, 0xFF, 16).unwrap();

        let damaged = scan_shelf_health(&vol).unwrap();
        assert_eq!(damaged.status, ShelfHealthStatus::DamagedRepairable);
        assert!(damaged.damaged_data_shards.len() >= 2);
        assert_eq!(damaged.damaged_parity_shards, vec![1]);

        let repair = repair_shelf_volume(&vol).unwrap();
        assert!(repair.repaired);
        assert_eq!(repair.final_status, ShelfHealthStatus::Healthy);
        assert_eq!(fs::read(&chunk_path).unwrap(), original);
    }

    #[test]
    fn reports_unrepairable_when_corruption_exceeds_parity_budget() {
        let tmp = tempdir().unwrap();
        let vol = tmp.path().join("Vol1");
        fs::create_dir_all(vol.join("payload")).unwrap();
        fs::write(vol.join("payload/data.tar.zst.001"), vec![0x42u8; 4096]).unwrap();

        let meta = generate_volume_parity(&vol, 10).unwrap();
        fs::write(vol.join("payload/data.tar.zst.001"), vec![0x00u8; 4096]).unwrap();
        for p in 0..meta.parity_shards {
            fs::write(parity_shard_path(&vol, p), vec![0x00u8; meta.shard_size_bytes]).unwrap();
        }

        let report = scan_shelf_health(&vol).unwrap();
        assert_eq!(report.status, ShelfHealthStatus::DamagedUnrepairable);
        assert!(repair_shelf_volume(&vol).is_err());
    }

    #[test]
    fn streaming_encoder_matches_naive_reference_byte_for_byte() {
        let tmp = tempdir().unwrap();
        let vol = tmp.path().join("VolRef");
        fs::create_dir_all(vol.join("payload")).unwrap();

        let data_a: Vec<u8> = (0..25_003).map(|i| ((i * 53 + 7) % 256) as u8).collect();
        let data_b: Vec<u8> = (0..17_777).map(|i| ((i * 97 + 31) % 256) as u8).collect();
        fs::write(vol.join("payload/data.tar.zst.001"), &data_a).unwrap();
        fs::write(vol.join("payload/data.tar.zst.002"), &data_b).unwrap();

        // Force small 512-byte stripes so multiple stripes execute.
        let meta =
            generate_volume_parity_internal(&vol, 15, None, Some(512), None, None).unwrap();
        let k = meta.data_shards;
        let m = meta.parity_shards;
        let shard_size = meta.shard_size_bytes;
        let matrix = build_systematic_matrix(k, m).unwrap();

        let mut stream = Vec::with_capacity(data_a.len() + data_b.len());
        stream.extend_from_slice(&data_a);
        stream.extend_from_slice(&data_b);
        let mut ref_blocks = vec![vec![0u8; shard_size]; k];
        for (idx, block) in ref_blocks.iter_mut().enumerate() {
            let start = idx * shard_size;
            if start < stream.len() {
                let end = (start + shard_size).min(stream.len());
                block[..end - start].copy_from_slice(&stream[start..end]);
            }
        }
        let ref_slices: Vec<&[u8]> = ref_blocks.iter().map(Vec::as_slice).collect();

        for p_idx in 0..m {
            let expected = naive_mul_row_by_shards(&matrix[k + p_idx], &ref_slices, shard_size);
            let actual = fs::read(parity_shard_path(&vol, p_idx)).unwrap();
            assert_eq!(actual, expected, "parity shard {p_idx} differed from reference");
        }
    }

    #[test]
    fn multi_file_multi_stripe_repair_restores_across_stripe_boundaries() {
        let tmp = tempdir().unwrap();
        let vol = tmp.path().join("VolMulti");
        fs::create_dir_all(vol.join("payload")).unwrap();

        let f1: Vec<u8> = (0..13_500).map(|i| ((i * 19 + 5) % 251) as u8).collect();
        let f2: Vec<u8> = (0..29_100).map(|i| ((i * 41 + 11) % 251) as u8).collect();
        let f3: Vec<u8> = (0..8_900).map(|i| ((i * 73 + 29) % 251) as u8).collect();

        let p1 = vol.join("payload/data.tar.zst.001");
        let p2 = vol.join("payload/data.tar.zst.002");
        let p3 = vol.join("payload/data.tar.zst.003");
        fs::write(&p1, &f1).unwrap();
        fs::write(&p2, &f2).unwrap();
        fs::write(&p3, &f3).unwrap();

        let meta =
            generate_volume_parity_internal(&vol, 25, None, Some(700), None, None).unwrap();
        assert!(meta.shard_size_bytes > 700 * 3);
        assert!(meta.parity_shards >= 4);

        // Corrupt across stripe boundary in file 2 + corrupt file 1 + corrupt 1 parity shard
        corrupt_bytes_at(&p1, 500, 0x3C, 128).unwrap();
        corrupt_bytes_at(&p2, 650, 0xA5, 300).unwrap();
        corrupt_bytes_at(&parity_shard_path(&vol, 0), 600, 0xFF, 250).unwrap();

        let damaged = scan_shelf_health(&vol).unwrap();
        assert_eq!(damaged.status, ShelfHealthStatus::DamagedRepairable);
        assert!(!damaged.damaged_files.is_empty());

        let repair = repair_shelf_volume(&vol).unwrap();
        assert!(repair.repaired);
        assert_eq!(repair.final_status, ShelfHealthStatus::Healthy);
        assert_eq!(fs::read(&p1).unwrap(), f1);
        assert_eq!(fs::read(&p2).unwrap(), f2);
        assert_eq!(fs::read(&p3).unwrap(), f3);
    }

    #[test]
    fn parity_generation_respects_cancel_flag() {
        let tmp = tempdir().unwrap();
        let vol = tmp.path().join("VolCancel");
        fs::create_dir_all(vol.join("payload")).unwrap();
        fs::write(vol.join("payload/data.tar.zst.001"), vec![0x5Au8; 64 * 1024]).unwrap();

        let cancel = AtomicBool::new(true);
        let res = generate_volume_parity_with_progress_and_cancel(&vol, 10, None, Some(&cancel));
        assert!(matches!(res, Err(ColdShelfError::Cancelled)));
        assert!(!vol.join(PARITY_DIR_REL).exists());
    }

    #[test]
    fn reuses_known_chunks_and_volumes_b3_and_reports_monotonic_progress() {
        use std::sync::Mutex;

        struct RecordingProgress {
            events: Mutex<Vec<(String, u64, u64, String)>>,
        }
        impl ProgressReporter for RecordingProgress {
            fn on_progress(&self, phase: &str, bytes_processed: u64, total_bytes: u64, item: &str) {
                self.events.lock().unwrap().push((
                    phase.to_owned(),
                    bytes_processed,
                    total_bytes,
                    item.to_owned(),
                ));
            }
        }

        let tmp = tempdir().unwrap();
        let vol_known = tmp.path().join("VolKnown");
        let vol_b3 = tmp.path().join("VolB3");
        let vol_ref = tmp.path().join("VolRef");
        for v in [&vol_known, &vol_b3, &vol_ref] {
            fs::create_dir_all(v.join("payload")).unwrap();
        }

        let data: Vec<u8> = (0..48_000).map(|i| ((i * 31 + 17) % 251) as u8).collect();
        let digest = blake3::hash(&data).to_hex().to_string();
        for v in [&vol_known, &vol_b3, &vol_ref] {
            fs::write(v.join("payload/data.tar.zst"), &data).unwrap();
        }

        // Write volumes.b3 for VolB3
        fs::create_dir_all(vol_b3.join(".coldshelf")).unwrap();
        fs::write(
            vol_b3.join(".coldshelf/volumes.b3"),
            format!("{digest}  payload/data.tar.zst\n"),
        )
        .unwrap();

        let recorder = RecordingProgress {
            events: Mutex::new(Vec::new()),
        };
        let known = vec![ChunkEntry {
            path: "payload/data.tar.zst".to_owned(),
            size_bytes: data.len() as u64,
            blake3: digest,
        }];

        let meta_known =
            generate_volume_parity_with_known_chunks(&vol_known, 10, &known, Some(&recorder), None)
                .unwrap();
        let meta_b3 = generate_volume_parity(&vol_b3, 10).unwrap();
        let meta_ref = generate_volume_parity(&vol_ref, 10).unwrap();

        assert_eq!(meta_known.payload_files, meta_ref.payload_files);
        assert_eq!(meta_known.data_block_hashes, meta_ref.data_block_hashes);
        assert_eq!(meta_known.parity_block_hashes, meta_ref.parity_block_hashes);
        assert_eq!(meta_b3.parity_block_hashes, meta_ref.parity_block_hashes);

        let events = recorder.events.lock().unwrap();
        assert!(!events.is_empty());
        assert!(events.iter().all(|(phase, _, _, _)| phase == "generating_parity"));
        assert_eq!(events.first().unwrap().1, 0);
        let total_expected = events.first().unwrap().2;
        assert!(total_expected >= data.len() as u64);
        assert_eq!(events.last().unwrap().1, total_expected);
        for pair in events.windows(2) {
            assert!(pair[1].1 >= pair[0].1);
        }
    }

    #[test]
    fn generate_io_params_stay_within_rss_budget_across_all_parity_tiers() {
        for m in 2..=64 {
            let (stripe, writer_buf) = choose_generate_io_params(16, m, 1024 * 1024 * 1024);
            let total_buf_bytes = (16 + 1) * stripe + m * writer_buf;
            assert!(
                total_buf_bytes <= 360 * 1024 * 1024,
                "m={m} exceeded 360 MiB buffer cap: {total_buf_bytes}"
            );
        }
    }

    #[test]
    fn scan_shelf_health_with_progress_emits_byte_progress_for_all_stages() {
        use std::sync::Mutex;

        struct RecordingProgress {
            events: Mutex<Vec<(String, u64, u64, String)>>,
        }
        impl ProgressReporter for RecordingProgress {
            fn on_progress(&self, phase: &str, current: u64, total: u64, item: &str) {
                self.events.lock().unwrap().push((
                    phase.to_owned(),
                    current,
                    total,
                    item.to_owned(),
                ));
            }
        }

        let tmp = tempdir().unwrap();
        let vol = tmp.path().join("VolScanProg");
        fs::create_dir_all(vol.join("payload")).unwrap();
        let data: Vec<u8> = (0..128_000).map(|i| ((i * 29 + 7) % 251) as u8).collect();
        fs::write(vol.join("payload/data.tar.zst"), &data).unwrap();
        generate_volume_parity(&vol, 10).unwrap();

        let recorder = RecordingProgress {
            events: Mutex::new(Vec::new()),
        };
        let report = scan_shelf_health_with_progress(&vol, Some(&recorder)).unwrap();
        assert_eq!(report.status, ShelfHealthStatus::Healthy);

        let events = recorder.events.lock().unwrap();
        for stage in ["verifying_payload", "scanning_shards", "verifying_parity"] {
            let stage_events: Vec<_> = events
                .iter()
                .filter(|(s, _, _, _)| s == stage)
                .collect();
            assert!(!stage_events.is_empty(), "missing stage {stage}");
            let total = stage_events.first().unwrap().2;
            assert!(total > 0, "expected positive byte total for {stage}");
            assert_eq!(
                stage_events.last().unwrap().1,
                total,
                "expected final progress == total for {stage}"
            );
        }
    }
}
