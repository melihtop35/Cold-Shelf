//! Streaming `tar` + `zstd` archiver, `blake3` manifest writer, and FAT32/ISO-safe chunk splitter.

mod adaptive;

use crate::error::{ColdShelfError, Result};
use crate::iso;
use crate::manifest::ArchiveManifest;
use crate::model::{
    ArchiveSummary, ChunkEntry, ExtraFileEntry, GameEntry, GameMetadata, MediaPreset,
    ProgressReporter, StoreKind, VolumeInfo, MAX_CHUNK_BYTES,
};
use crate::stores::adapter_for;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use uuid::Uuid;
use walkdir::WalkDir;

/// Configuration for creating a ColdShelf cold-storage archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveJobOptions {
    pub source_dir: PathBuf,
    pub output_dir: PathBuf,
    pub media_preset: MediaPreset,
    pub custom_volume_bytes: Option<u64>,
    pub max_chunk_bytes: Option<u64>,
    /// Retained for compatibility; the actual level is selected automatically.
    pub compression_level: i32,
    pub emit_iso: bool,
    #[serde(default)]
    pub parity_redundancy_pct: Option<u8>,
    #[serde(default)]
    pub extra_files: Vec<PathBuf>,
}

pub(crate) fn detect_mime_type(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "txt" | "md" | "nfo" | "log" => "text/plain; charset=utf-8",
        "json" => "application/json",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

fn sanitize_extra_filename(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('.');
    if trimmed.is_empty() {
        "extra.bin".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn pack_extras(vol1_dir: &Path, extra_files: &[PathBuf]) -> Result<Vec<ExtraFileEntry>> {
    if extra_files.is_empty() {
        return Ok(Vec::new());
    }
    let extras_dir = vol1_dir.join(".coldshelf").join("extras");
    fs::create_dir_all(&extras_dir)?;

    let mut used_names = std::collections::HashSet::new();
    let mut entries = Vec::new();
    for src in extra_files {
        if !src.is_file() {
            return Err(ColdShelfError::InvalidPath(format!(
                "Extra file does not exist or is not a regular file: {}",
                src.display()
            )));
        }
        let raw_name = src
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("extra.bin");
        let base = sanitize_extra_filename(raw_name);
        let mut candidate = base.clone();
        let mut suffix = 1usize;
        while !used_names.insert(candidate.clone()) {
            let path_obj = Path::new(&base);
            let stem = path_obj
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("extra");
            let ext = path_obj.extension().and_then(|s| s.to_str());
            candidate = match ext {
                Some(e) => format!("{stem}_{suffix}.{e}"),
                None => format!("{stem}_{suffix}"),
            };
            suffix += 1;
        }

        let dest = extras_dir.join(&candidate);
        fs::copy(src, &dest)?;
        let bytes = fs::read(&dest)?;
        let blake3 = blake3::hash(&bytes).to_hex().to_string();
        entries.push(ExtraFileEntry {
            relative_path: format!(".coldshelf/extras/{candidate}"),
            file_name: candidate,
            size_bytes: bytes.len() as u64,
            mime_type: detect_mime_type(src).to_owned(),
            blake3,
        });
    }
    Ok(entries)
}

/// Summary returned after packing an archive (loose volumes or split ISOs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PackResult {
    pub archive_id: String,
    pub output_paths: Vec<PathBuf>,
    pub volume_count: u32,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub original_size_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub compressed_size_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub file_count: u64,
    pub stream_blake3: String,
    pub manifest: ArchiveManifest,
}

#[derive(Debug)]
struct CompletedVolume {
    dir: PathBuf,
    chunks: Vec<ChunkEntry>,
}

struct ChunkedVolumeWriter {
    base_dir: PathBuf,
    volume_budget: u64,
    max_chunk_bytes: u64,
    volumes: Vec<CompletedVolume>,
    current_vol_dir: PathBuf,
    current_vol_bytes: u64,
    current_vol_chunks: Vec<ChunkEntry>,
    chunk_global_index: u32,
    current_chunk_file: Option<BufWriter<File>>,
    current_chunk_rel_path: String,
    current_chunk_bytes: u64,
    current_chunk_hasher: blake3::Hasher,
    stream_hasher: blake3::Hasher,
    total_compressed_bytes: u64,
}

impl ChunkedVolumeWriter {
    fn new(base_dir: PathBuf, volume_budget: u64, max_chunk_bytes: u64) -> Result<Self> {
        let vol_dir = base_dir.join("vol_001");
        fs::create_dir_all(vol_dir.join("payload"))?;
        Ok(Self {
            base_dir,
            volume_budget: volume_budget.max(64 * 1024),
            max_chunk_bytes: max_chunk_bytes.max(16 * 1024),
            volumes: Vec::new(),
            current_vol_dir: vol_dir,
            current_vol_bytes: 0,
            current_vol_chunks: Vec::new(),
            chunk_global_index: 0,
            current_chunk_file: None,
            current_chunk_rel_path: String::new(),
            current_chunk_bytes: 0,
            current_chunk_hasher: blake3::Hasher::new(),
            stream_hasher: blake3::Hasher::new(),
            total_compressed_bytes: 0,
        })
    }

    fn open_next_chunk(&mut self) -> io::Result<()> {
        if self.current_vol_bytes >= self.volume_budget {
            let next_vol_num = self.volumes.len() + 2;
            let finished = CompletedVolume {
                dir: self.current_vol_dir.clone(),
                chunks: std::mem::take(&mut self.current_vol_chunks),
            };
            self.volumes.push(finished);

            self.current_vol_dir = self.base_dir.join(format!("vol_{next_vol_num:03}"));
            fs::create_dir_all(self.current_vol_dir.join("payload"))?;
            self.current_vol_bytes = 0;
        }

        self.chunk_global_index += 1;
        let rel = format!("payload/data.tar.zst.{:03}", self.chunk_global_index);
        let full = self.current_vol_dir.join(&rel);
        let file = File::create(full)?;
        self.current_chunk_file = Some(BufWriter::with_capacity(256 * 1024, file));
        self.current_chunk_rel_path = rel;
        self.current_chunk_bytes = 0;
        self.current_chunk_hasher = blake3::Hasher::new();
        Ok(())
    }

    fn close_current_chunk(&mut self) -> io::Result<()> {
        if let Some(mut writer) = self.current_chunk_file.take() {
            writer.flush()?;
            let hash = self.current_chunk_hasher.finalize().to_hex().to_string();
            self.current_vol_chunks.push(ChunkEntry {
                path: self.current_chunk_rel_path.clone(),
                size_bytes: self.current_chunk_bytes,
                blake3: hash,
            });
        }
        Ok(())
    }

    fn finish(mut self) -> io::Result<(Vec<CompletedVolume>, u64, String)> {
        self.close_current_chunk()?;
        if !self.current_vol_chunks.is_empty() || self.volumes.is_empty() {
            self.volumes.push(CompletedVolume {
                dir: self.current_vol_dir,
                chunks: self.current_vol_chunks,
            });
        }
        let stream_blake3 = self.stream_hasher.finalize().to_hex().to_string();
        Ok((self.volumes, self.total_compressed_bytes, stream_blake3))
    }
}

impl Write for ChunkedVolumeWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut offset = 0usize;
        while offset < buf.len() {
            if self.current_chunk_file.is_none() {
                self.open_next_chunk()?;
            }
            let vol_rem = self.volume_budget.saturating_sub(self.current_vol_bytes);
            let chunk_rem = self.max_chunk_bytes.saturating_sub(self.current_chunk_bytes);
            let room = vol_rem.min(chunk_rem);
            if room == 0 {
                self.close_current_chunk()?;
                continue;
            }
            let to_write = (buf.len() - offset).min(room as usize);
            let slice = &buf[offset..offset + to_write];
            if let Some(ref mut writer) = self.current_chunk_file {
                writer.write_all(slice)?;
            }
            self.current_chunk_hasher.update(slice);
            self.stream_hasher.update(slice);
            self.current_chunk_bytes += to_write as u64;
            self.current_vol_bytes += to_write as u64;
            self.total_compressed_bytes += to_write as u64;
            offset += to_write;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(ref mut writer) = self.current_chunk_file {
            writer.flush()?;
        }
        Ok(())
    }
}

fn resolve_volume_budget(preset: MediaPreset, custom_bytes: Option<u64>) -> u64 {
    match preset {
        MediaPreset::SingleDrive => u64::MAX / 2,
        MediaPreset::Custom => custom_bytes
            .unwrap_or(4_400 * 1024 * 1024)
            .max(128 * 1024),
        other => other.usable_payload_bytes().unwrap_or(u64::MAX / 2),
    }
}

fn to_posix_rel_path(root: &Path, path: &Path) -> Result<String> {
    let rel = path
        .strip_prefix(root)
        .map_err(|_| ColdShelfError::InvalidPath(path.display().to_string()))?;
    let mut parts = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(os) => {
                let s = os
                    .to_str()
                    .ok_or_else(|| ColdShelfError::InvalidPath("non-UTF8 path component".to_owned()))?;
                parts.push(s.to_owned());
            }
            _ => {
                return Err(ColdShelfError::InvalidPath(format!(
                    "unsafe path component in {}",
                    rel.display()
                )));
            }
        }
    }
    if parts.is_empty() {
        return Err(ColdShelfError::InvalidPath("empty relative path".to_owned()));
    }
    Ok(parts.join("/"))
}

fn copy_store_snapshot(game: &GameEntry, snapshot_files: &[String], dest_dir: &Path) -> Result<()> {
    if snapshot_files.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(dest_dir)?;
    if game.store == StoreKind::Steam {
        if let Some(steamapps) = game.install_path.parent().and_then(|p| p.parent()) {
            for fname in snapshot_files {
                let src = steamapps.join(fname);
                if src.is_file() {
                    fs::copy(src, dest_dir.join(fname))?;
                }
            }
        }
    } else if game.store == StoreKind::Gog {
        for fname in snapshot_files {
            let src = game.install_path.join(fname);
            if src.is_file() {
                fs::copy(src, dest_dir.join(fname))?;
            }
        }
    } else if game.store == StoreKind::Ea {
        for fname in snapshot_files {
            let nested = game.install_path.join("__Installer").join(fname);
            let direct = game.install_path.join(fname);
            let src = if nested.is_file() { nested } else { direct };
            if src.is_file() {
                fs::copy(src, dest_dir.join(fname))?;
            }
        }
    } else if game.store == StoreKind::Ubisoft {
        for fname in snapshot_files {
            let src = game.install_path.join(fname);
            if src.is_file() {
                fs::copy(src, dest_dir.join(fname))?;
            }
        }
    }
    Ok(())
}

/// Packs an installed game directory into a self-contained ColdShelf archive (or split ISO set).
pub fn pack_archive(
    game: &GameEntry,
    options: &ArchiveJobOptions,
    progress: Option<&dyn ProgressReporter>,
    cancel: Option<&AtomicBool>,
) -> Result<PackResult> {
    if !game.is_archivable() {
        return Err(ColdShelfError::StoreError(format!(
            "Archiving is currently disabled for {} titles (or OS-protected WindowsApps packages) to prevent platform compatibility issues.",
            game.store.as_str()
        )));
    }
    if !options.source_dir.is_dir() {
        return Err(ColdShelfError::InvalidPath(format!(
            "source directory does not exist: {}",
            options.source_dir.display()
        )));
    }

    let check_cancel = || -> Result<()> {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            Err(ColdShelfError::Cancelled)
        } else {
            Ok(())
        }
    };

    // 1. Collect sorted file & directory entries deterministically
    let mut files: Vec<(String, PathBuf, u64)> = Vec::new();
    let mut original_size_bytes = 0u64;

    for entry in WalkDir::new(&options.source_dir).follow_links(false) {
        check_cancel()?;
        let entry = entry?;
        if entry.file_type().is_file() {
            let path = entry.into_path();
            let rel = to_posix_rel_path(&options.source_dir, &path)?;
            let len = fs::metadata(&path)?.len();
            original_size_bytes = original_size_bytes.saturating_add(len);
            files.push((rel, path, len));
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let archive_id = Uuid::new_v4().to_string();
    let slug = iso::sanitize_slug(&game.title);
    let workers = std::thread::available_parallelism()
        .map(|n| n.get() as u32)
        .unwrap_or(4)
        .clamp(1, 8);
    if let Some(cb) = progress {
        cb.on_progress("analyzing_compression", 0, 0, &game.title);
    }
    fs::create_dir_all(&options.output_dir)?;
    let level = adaptive::select_level(&files, &options.output_dir, workers, cancel)?;
    check_cancel()?;

    // Stage into `<output_dir>/<slug>` for multi-volume/single-drive, or temporary staging for ISO mode
    let staging_root = if options.emit_iso {
        options.output_dir.join(format!(".coldshelf-staging-{archive_id}"))
    } else {
        options.output_dir.join(&slug)
    };
    if staging_root.exists() {
        fs::remove_dir_all(&staging_root)?;
    }
    fs::create_dir_all(&staging_root)?;

    let cleanup_on_err = |err: ColdShelfError| -> ColdShelfError {
        if options.emit_iso {
            let _ = fs::remove_dir_all(&staging_root);
        }
        err
    };

    let volume_budget = resolve_volume_budget(options.media_preset, options.custom_volume_bytes);
    let max_chunk = options
        .max_chunk_bytes
        .unwrap_or(MAX_CHUNK_BYTES)
        .min(volume_budget);

    let chunk_writer =
        ChunkedVolumeWriter::new(staging_root.clone(), volume_budget, max_chunk).map_err(cleanup_on_err)?;
    let mut zstd_encoder = zstd::Encoder::new(chunk_writer, level).map_err(|e| cleanup_on_err(e.into()))?;
    zstd_encoder.multithread(workers).map_err(|e| cleanup_on_err(e.into()))?;
    let mut tar_builder = tar::Builder::new(zstd_encoder);

    let mut file_checksums: BTreeMap<String, String> = BTreeMap::new();
    let mut bytes_processed = 0u64;
    let mut copy_buf = vec![0u8; 256 * 1024];

    for (rel, abs_path, file_len) in &files {
        if let Err(e) = check_cancel() {
            return Err(cleanup_on_err(e));
        }

        if let Some(cb) = progress {
            cb.on_progress("archiving", bytes_processed, original_size_bytes, rel);
        }

        // Compute file BLAKE3 while streaming into tar
        let f = File::open(abs_path).map_err(|e| cleanup_on_err(e.into()))?;
        let mut reader = io::BufReader::with_capacity(1024 * 1024, f);
        let mut hasher = blake3::Hasher::new();

        // Read metadata and prepare tar header
        let meta = fs::metadata(abs_path).map_err(|e| cleanup_on_err(e.into()))?;
        let mut header = tar::Header::new_gnu();
        header.set_metadata(&meta);
        header.set_size(*file_len);
        header.set_cksum();

        // Stream directly via pipe-like TeeReader so large files never load fully in RAM
        struct HashingReader<'a> {
            inner: &'a mut io::BufReader<File>,
            hasher: &'a mut blake3::Hasher,
            bytes_processed: &'a mut u64,
            last_reported_bytes: u64,
            total_bytes: u64,
            rel: &'a str,
            progress: Option<&'a dyn ProgressReporter>,
            cancel: Option<&'a AtomicBool>,
        }

        impl Read for HashingReader<'_> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                const PROGRESS_STEP_BYTES: u64 = 4 * 1024 * 1024;
                if self.cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
                }
                let n = self.inner.read(buf)?;
                if n > 0 {
                    self.hasher.update(&buf[..n]);
                    *self.bytes_processed += n as u64;
                    if let Some(cb) = self.progress {
                        if *self.bytes_processed - self.last_reported_bytes >= PROGRESS_STEP_BYTES
                            || *self.bytes_processed >= self.total_bytes
                        {
                            self.last_reported_bytes = *self.bytes_processed;
                            cb.on_progress(
                                "archiving",
                                *self.bytes_processed,
                                self.total_bytes,
                                self.rel,
                            );
                        }
                    }
                }
                Ok(n)
            }
        }

        let initial_reported = bytes_processed;
        let _ = &mut copy_buf; // keep buffer reuse pattern clean if extended
        let mut hr = HashingReader {
            inner: &mut reader,
            hasher: &mut hasher,
            bytes_processed: &mut bytes_processed,
            last_reported_bytes: initial_reported,
            total_bytes: original_size_bytes,
            rel,
            progress,
            cancel,
        };

        if let Err(err) = tar_builder.append_data(&mut header, rel, &mut hr) {
            let mapped = if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                ColdShelfError::Cancelled
            } else {
                ColdShelfError::Io(err)
            };
            return Err(cleanup_on_err(mapped));
        }

        file_checksums.insert(rel.clone(), hasher.finalize().to_hex().to_string());
    }

    let zstd_encoder = tar_builder.into_inner().map_err(|e| cleanup_on_err(e.into()))?;
    let chunk_writer = zstd_encoder.finish().map_err(|e| cleanup_on_err(e.into()))?;
    let (mut volumes, compressed_size_bytes, stream_blake3) =
        chunk_writer.finish().map_err(|e| cleanup_on_err(e.into()))?;

    // If single volume with single chunk, simplify `data.tar.zst.001` -> `data.tar.zst` per SPEC.md §2.1
    if volumes.len() == 1 && volumes[0].chunks.len() == 1 {
        let old_rel = &volumes[0].chunks[0].path;
        let new_rel = "payload/data.tar.zst".to_owned();
        if old_rel != &new_rel {
            fs::rename(volumes[0].dir.join(old_rel), volumes[0].dir.join(&new_rel))
                .map_err(|e| cleanup_on_err(e.into()))?;
            volumes[0].chunks[0].path = new_rel;
        }
    }

    // If loose single-volume drive output, flatten `vol_001/*` directly into `staging_root`
    if !options.emit_iso && volumes.len() == 1 {
        let single_dir = volumes[0].dir.clone();
        let target_payload = staging_root.join("payload");
        fs::rename(single_dir.join("payload"), &target_payload)
            .map_err(|e| cleanup_on_err(e.into()))?;
        fs::remove_dir_all(&single_dir).map_err(|e| cleanup_on_err(e.into()))?;
        volumes[0].dir = staging_root.clone();
    }

    let adapter = adapter_for(game.store);
    let store_manifest = adapter
        .prepare_snapshot(game)
        .map_err(cleanup_on_err)?;

    // Write `.coldshelf/checksums.b3`, `.coldshelf/volumes.b3`, and `store_snapshot/` on Volume 1
    let vol1_meta_dir = volumes[0].dir.join(".coldshelf");
    fs::create_dir_all(&vol1_meta_dir).map_err(|e| cleanup_on_err(e.into()))?;

    let mut checksums_text = String::new();
    for (rel, digest) in &file_checksums {
        checksums_text.push_str(&format!("{digest}  {rel}\n"));
    }
    fs::write(vol1_meta_dir.join("checksums.b3"), checksums_text)
        .map_err(|e| cleanup_on_err(e.into()))?;

    let mut volumes_b3_text = String::new();
    for vol in &volumes {
        for ch in &vol.chunks {
            volumes_b3_text.push_str(&format!("{}  {}\n", ch.blake3, ch.path));
        }
    }
    fs::write(vol1_meta_dir.join("volumes.b3"), volumes_b3_text)
        .map_err(|e| cleanup_on_err(e.into()))?;

    copy_store_snapshot(
        game,
        &store_manifest.snapshot_files,
        &vol1_meta_dir.join("store_snapshot"),
    )
    .map_err(cleanup_on_err)?;

    // Write `coldshelf.toml` on every volume
    let total_volumes = volumes.len() as u32;
    let game_meta = GameMetadata {
        title: game.title.clone(),
        store: game.store,
        store_app_id: game.store_app_id.clone(),
        build_version: game.build_version.clone(),
        executable_rel_path: game.executable_rel_path.clone(),
        original_install_dir: game.install_dir_name.clone(),
        platform: game.platform,
    };
    let archive_summary = ArchiveSummary {
        original_size_bytes,
        compressed_size_bytes,
        file_count: files.len() as u64,
        compression_algo: "zstd".to_owned(),
        compression_level: level,
        checksum_algo: "blake3".to_owned(),
        stream_blake3: stream_blake3.clone(),
        read_only: true,
    };

    let extra_entries = pack_extras(&volumes[0].dir, &options.extra_files).map_err(cleanup_on_err)?;

    let mut first_manifest: Option<ArchiveManifest> = None;
    for (idx, vol) in volumes.iter().enumerate() {
        let mut vol_manifest = ArchiveManifest::new(
            Some(archive_id.clone()),
            game_meta.clone(),
            archive_summary.clone(),
            VolumeInfo {
                index: (idx + 1) as u32,
                total: total_volumes,
                media_preset: options.media_preset,
                chunks: vol.chunks.clone(),
            },
            store_manifest.clone(),
        );
        if idx == 0 && !extra_entries.is_empty() {
            vol_manifest.extensions.extras = extra_entries.clone();
        }
        let toml_str = vol_manifest.to_toml_string().map_err(cleanup_on_err)?;
        fs::write(vol.dir.join("coldshelf.toml"), toml_str)
            .map_err(|e| cleanup_on_err(e.into()))?;
        if first_manifest.is_none() {
            first_manifest = Some(vol_manifest);
        }
    }

    if let Some(pct) = options.parity_redundancy_pct.filter(|&p| p > 0) {
        for vol in &volumes {
            crate::parity::generate_volume_parity(&vol.dir, pct).map_err(cleanup_on_err)?;
        }
    }

    let output_paths = if options.emit_iso {
        if let Some(cb) = progress {
            cb.on_progress(
                "building_iso",
                original_size_bytes,
                original_size_bytes,
                &game.title,
            );
        }
        let vol_dirs: Vec<PathBuf> = volumes.iter().map(|v| v.dir.clone()).collect();
        let isos = iso::build_split_isos(&vol_dirs, &options.output_dir, &game.title)
            .map_err(cleanup_on_err)?;
        let _ = fs::remove_dir_all(&staging_root);
        isos
    } else {
        volumes.iter().map(|v| v.dir.clone()).collect()
    };

    Ok(PackResult {
        archive_id,
        output_paths,
        volume_count: total_volumes,
        original_size_bytes,
        compressed_size_bytes,
        file_count: files.len() as u64,
        stream_blake3,
        manifest: first_manifest.ok_or_else(|| {
            ColdShelfError::InvalidPath("no volume manifest produced".to_owned())
        })?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Platform;
    use tempfile::tempdir;

    #[test]
    fn blocks_archiving_protected_xbox_and_playstation_titles() {
        let tmp = tempdir().unwrap();
        let src = tmp.path().join("Game");
        let protected_xbox_src = tmp.path().join("WindowsApps").join("XboxPkg");
        let out = tmp.path().join("Out");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&protected_xbox_src).unwrap();
        fs::write(src.join("data.bin"), b"test").unwrap();
        fs::write(protected_xbox_src.join("data.bin"), b"test").unwrap();

        for (blocked_store, blocked_path) in [
            (StoreKind::Playstation, src.clone()),
            (StoreKind::Xbox, protected_xbox_src),
        ] {
            let game = GameEntry {
                title: "Blocked Title".to_owned(),
                store: blocked_store,
                store_app_id: "id-1".to_owned(),
                build_version: "1.0".to_owned(),
                install_path: blocked_path.clone(),
                install_dir_name: "Game".to_owned(),
                executable_rel_path: None,
                size_bytes: 4,
                platform: Platform::current(),
            };
            assert!(!game.is_archivable());
            let err = pack_archive(
                &game,
                &ArchiveJobOptions {
                    source_dir: blocked_path,
                    output_dir: out.clone(),
                    media_preset: MediaPreset::SingleDrive,
                    custom_volume_bytes: None,
                    max_chunk_bytes: None,
                    compression_level: 1,
                    emit_iso: false,
                    parity_redundancy_pct: None,
                    extra_files: Vec::new(),
                },
                None,
                None,
            )
            .unwrap_err();
            assert!(matches!(err, ColdShelfError::StoreError(_)));
        }

        for allowed_store in [
            StoreKind::Steam,
            StoreKind::Gog,
            StoreKind::Epic,
            StoreKind::Amazon,
            StoreKind::Ea,
            StoreKind::Ubisoft,
            StoreKind::Xbox,
            StoreKind::Manual,
        ] {
            assert!(allowed_store.is_archivable());
        }
    }
}
