use crate::error::{ColdShelfError, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

const PARITY_DIR_REL: &str = ".coldshelf/parity";
const PARITY_META_FILE: &str = "parity_meta.json";
const DEFAULT_DATA_SHARDS: usize = 16;

/// Overall bit-rot health classification for an archive volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
#[serde(rename_all = "camelCase")]
pub struct ShelfHealthReport {
    pub volume_dir: PathBuf,
    pub status: ShelfHealthStatus,
    pub redundancy_pct: u8,
    pub total_data_shards: usize,
    pub total_parity_shards: usize,
    pub damaged_data_shards: Vec<usize>,
    pub damaged_parity_shards: Vec<usize>,
    pub damaged_files: Vec<String>,
    pub message: String,
}

/// Result returned by `repair_shelf_volume`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShelfRepairReport {
    pub volume_dir: PathBuf,
    pub repaired: bool,
    pub repaired_data_shards: usize,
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

fn mul_row_by_shards(coeffs: &[u8], shards: &[&[u8]], shard_size: usize) -> Vec<u8> {
    let mut out = vec![0u8; shard_size];
    for (&coeff, &shard) in coeffs.iter().zip(shards.iter()) {
        if coeff == 0 {
            continue;
        }
        if coeff == 1 {
            for (dst, &src) in out.iter_mut().zip(shard.iter()) {
                *dst ^= src;
            }
        } else {
            for (dst, &src) in out.iter_mut().zip(shard.iter()) {
                *dst ^= gf_mul(coeff, src);
            }
        }
    }
    out
}

fn collect_payload_files_sorted(volume_dir: &Path) -> Result<Vec<ParityPayloadFile>> {
    let payload_root = volume_dir.join("payload");
    if !payload_root.is_dir() {
        return Ok(Vec::new());
    }

    let mut rel_paths = Vec::new();
    for entry in WalkDir::new(&payload_root) {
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

    let mut files = Vec::with_capacity(rel_paths.len());
    for rel in rel_paths {
        let full = volume_dir.join(&rel);
        let bytes = fs::read(&full)?;
        let hash = blake3::hash(&bytes).to_hex().to_string();
        files.push(ParityPayloadFile {
            relative_path: rel,
            size_bytes: bytes.len() as u64,
            blake3: hash,
        });
    }
    Ok(files)
}

fn read_concatenated_payload(
    volume_dir: &Path,
    files: &[ParityPayloadFile],
    shard_size: usize,
    k: usize,
) -> Result<(Vec<Vec<u8>>, Vec<bool>)> {
    let mut blocks = vec![vec![0u8; shard_size]; k];
    let mut file_intact = Vec::with_capacity(files.len());
    let mut stream = Vec::new();

    for pf in files {
        let path = volume_dir.join(&pf.relative_path);
        match fs::read(&path) {
            Ok(mut bytes) => {
                let hash_ok =
                    bytes.len() as u64 == pf.size_bytes && blake3::hash(&bytes).to_hex().as_str() == pf.blake3;
                file_intact.push(hash_ok);
                bytes.resize(pf.size_bytes as usize, 0);
                stream.extend_from_slice(&bytes);
            }
            Err(_) => {
                file_intact.push(false);
                stream.resize(stream.len() + pf.size_bytes as usize, 0);
            }
        }
    }

    for (idx, block) in blocks.iter_mut().enumerate() {
        let start = idx * shard_size;
        if start < stream.len() {
            let end = (start + shard_size).min(stream.len());
            block[..end - start].copy_from_slice(&stream[start..end]);
        }
    }

    Ok((blocks, file_intact))
}

fn parity_shard_path(volume_dir: &Path, parity_idx: usize) -> PathBuf {
    volume_dir
        .join(PARITY_DIR_REL)
        .join(format!("shard_p{parity_idx:03}.rs"))
}

/// Generates systematic Reed-Solomon `GF(2^8)` parity shards inside `<volume_dir>/.coldshelf/parity/`.
pub fn generate_volume_parity(volume_dir: &Path, redundancy_pct: u8) -> Result<ParityMetadata> {
    let pct = redundancy_pct.clamp(5, 100);
    let payload_files = collect_payload_files_sorted(volume_dir)?;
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

    let (data_blocks, _) = read_concatenated_payload(volume_dir, &payload_files, shard_size, k)?;
    let data_refs: Vec<&[u8]> = data_blocks.iter().map(Vec::as_slice).collect();
    let matrix = build_systematic_matrix(k, m)?;

    let parity_dir = volume_dir.join(PARITY_DIR_REL);
    fs::create_dir_all(&parity_dir)?;

    let data_block_hashes: Vec<String> = data_blocks
        .iter()
        .map(|b| blake3::hash(b).to_hex().to_string())
        .collect();

    let mut parity_block_hashes = Vec::with_capacity(m);
    for p_idx in 0..m {
        let shard = mul_row_by_shards(&matrix[k + p_idx], &data_refs, shard_size);
        let hash = blake3::hash(&shard).to_hex().to_string();
        fs::write(parity_shard_path(volume_dir, p_idx), &shard)?;
        parity_block_hashes.push(hash);
    }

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

/// Scans an archive volume directory against its stored parity metadata and BLAKE3 shard hashes.
pub fn scan_shelf_health(volume_dir: &Path) -> Result<ShelfHealthReport> {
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

    let (data_blocks, intact_files) = read_concatenated_payload(
        volume_dir,
        &meta.payload_files,
        meta.shard_size_bytes,
        meta.data_shards,
    )?;

    let mut damaged_files = Vec::new();
    for (pf, &ok) in meta.payload_files.iter().zip(intact_files.iter()) {
        if !ok {
            damaged_files.push(pf.relative_path.clone());
        }
    }

    let mut damaged_data_shards = Vec::new();
    for (idx, (block, expected_hash)) in data_blocks
        .iter()
        .zip(meta.data_block_hashes.iter())
        .enumerate()
    {
        if blake3::hash(block).to_hex().as_str() != expected_hash {
            damaged_data_shards.push(idx);
        }
    }

    let mut damaged_parity_shards = Vec::new();
    for (idx, expected_hash) in meta.parity_block_hashes.iter().enumerate() {
        let p_path = parity_shard_path(volume_dir, idx);
        let ok = fs::read(&p_path)
            .map(|bytes| {
                bytes.len() == meta.shard_size_bytes
                    && blake3::hash(&bytes).to_hex().as_str() == expected_hash
            })
            .unwrap_or(false);
        if !ok {
            damaged_parity_shards.push(idx);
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

/// Repairs bit-rot in payload chunks and/or parity shards using surviving `GF(2^8)` shards.
pub fn repair_shelf_volume(volume_dir: &Path) -> Result<ShelfRepairReport> {
    let report = scan_shelf_health(volume_dir)?;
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
    let matrix = build_systematic_matrix(k, m)?;

    let (current_data, _) = read_concatenated_payload(
        volume_dir,
        &meta.payload_files,
        meta.shard_size_bytes,
        k,
    )?;

    let mut chosen_rows: Vec<Vec<u8>> = Vec::with_capacity(k);
    let mut chosen_shards: Vec<Vec<u8>> = Vec::with_capacity(k);

    for (idx, block) in current_data.iter().enumerate() {
        if chosen_rows.len() == k {
            break;
        }
        if !report.damaged_data_shards.contains(&idx) {
            chosen_rows.push(matrix[idx].clone());
            chosen_shards.push(block.clone());
        }
    }

    for p_idx in 0..m {
        if chosen_rows.len() == k {
            break;
        }
        if !report.damaged_parity_shards.contains(&p_idx) {
            let bytes = fs::read(parity_shard_path(volume_dir, p_idx))?;
            chosen_rows.push(matrix[k + p_idx].clone());
            chosen_shards.push(bytes);
        }
    }

    if chosen_rows.len() < k {
        return Err(ColdShelfError::IsoFormat(
            "Insufficient surviving shards to invert decoding matrix.".to_owned(),
        ));
    }

    let inv = invert_gf_matrix(chosen_rows)?;
    let shard_refs: Vec<&[u8]> = chosen_shards.iter().map(Vec::as_slice).collect();

    let mut recovered_data = Vec::with_capacity(k);
    for inv_row in &inv {
        recovered_data.push(mul_row_by_shards(inv_row, &shard_refs, meta.shard_size_bytes));
    }

    // Reassemble original concatenated byte stream and restore every payload file cleanly.
    let mut stream = Vec::with_capacity(meta.total_data_bytes as usize);
    for block in &recovered_data {
        let remaining = (meta.total_data_bytes as usize).saturating_sub(stream.len());
        if remaining == 0 {
            break;
        }
        let take = remaining.min(block.len());
        stream.extend_from_slice(&block[..take]);
    }

    let mut offset = 0usize;
    for pf in &meta.payload_files {
        let len = pf.size_bytes as usize;
        let full_path = volume_dir.join(&pf.relative_path);
        if let Some(parent) = full_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut f = File::create(&full_path)?;
        f.write_all(&stream[offset..offset + len])?;
        f.flush()?;
        offset += len;
    }

    // Regenerate any damaged parity shards from recovered data blocks.
    let recovered_refs: Vec<&[u8]> = recovered_data.iter().map(Vec::as_slice).collect();
    for &p_idx in &report.damaged_parity_shards {
        let shard = mul_row_by_shards(&matrix[k + p_idx], &recovered_refs, meta.shard_size_bytes);
        fs::write(parity_shard_path(volume_dir, p_idx), &shard)?;
    }

    let post_scan = scan_shelf_health(volume_dir)?;
    Ok(ShelfRepairReport {
        volume_dir: volume_dir.to_path_buf(),
        repaired: post_scan.status == ShelfHealthStatus::Healthy,
        repaired_data_shards: report.damaged_data_shards.len(),
        repaired_parity_shards: report.damaged_parity_shards.len(),
        final_status: post_scan.status,
        message: post_scan.message,
    })
}

/// Utility helper for corrupting a specific byte offset (used in parity self-tests).
#[allow(dead_code)]
fn corrupt_bytes_at(path: &Path, offset: u64, xor_mask: u8, count: usize) -> Result<()> {
    let mut file = fs::OpenOptions::new().read(true).write(true).open(path)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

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
        // Corrupt every data shard + every parity shard
        fs::write(vol.join("payload/data.tar.zst.001"), vec![0x00u8; 4096]).unwrap();
        for p in 0..meta.parity_shards {
            fs::write(parity_shard_path(&vol, p), vec![0x00u8; meta.shard_size_bytes]).unwrap();
        }

        let report = scan_shelf_health(&vol).unwrap();
        assert_eq!(report.status, ShelfHealthStatus::DamagedUnrepairable);
        assert!(repair_shelf_volume(&vol).is_err());
    }
}
