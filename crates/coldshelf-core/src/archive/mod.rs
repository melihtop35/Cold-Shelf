//! Streaming `tar` + `zstd` archiver, `blake3` manifest writer, and FAT32/ISO-safe chunk splitter.

mod adaptive;

use crate::advisor::{evaluate_archive_capacity, CapacityCheckStatus};
use crate::error::{ColdShelfError, Result};
use crate::iso;
use crate::manifest::{ArchiveManifest, SaveFile, SaveSet};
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
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::Instant;
use uuid::Uuid;
use walkdir::WalkDir;
use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::{Dir, OpenOptions as CapOpenOptions};
use cap_std::ambient_authority;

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
    #[serde(default)]
    pub extra_notes: BTreeMap<PathBuf, String>,
}

pub(crate) fn detect_mime_type(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "epub" => "application/epub+zip",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "txt" | "md" | "nfo" | "log" | "ini" | "cfg" => "text/plain; charset=utf-8",
        "xml" => "application/xml",
        "json" => "application/json",
        "zip" => "application/zip",
        "7z" => "application/x-7z-compressed",
        "rar" => "application/vnd.rar",
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "sav" => "application/octet-stream",
        _ => "application/octet-stream",
    }
}

fn parity_shard_counts(pct: u8) -> (u64, u64) {
    let k = 16usize;
    let clamped = pct.clamp(5, 100) as usize;
    let m = ((k * clamped).div_ceil(100)).clamp(2, 64);
    (k as u64, m as u64)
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

fn allocate_unique_extra_name(base: &str, used_names: &mut std::collections::HashSet<String>) -> String {
    let mut candidate = base.to_owned();
    let mut suffix = 1usize;
    while !used_names.insert(candidate.clone()) {
        let path_obj = Path::new(base);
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
    candidate
}

fn copy_and_hash_extra_file(
    src: &Path,
    extras_dir: &Path,
    base_name: &str,
    used_names: &mut std::collections::HashSet<String>,
    cancel: Option<&AtomicBool>,
) -> Result<ExtraFileEntry> {
    let candidate = allocate_unique_extra_name(base_name, used_names);
    let dest = extras_dir.join(&candidate);

    let mut reader = io::BufReader::with_capacity(256 * 1024, File::open(src)?);
    let mut writer = BufWriter::with_capacity(256 * 1024, File::create(&dest)?);
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut size_bytes = 0u64;

    loop {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(ColdShelfError::Cancelled);
        }
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n])?;
        hasher.update(&buf[..n]);
        size_bytes += n as u64;
    }
    writer.flush()?;

    let blake3 = hasher.finalize().to_hex().to_string();
    Ok(ExtraFileEntry {
        relative_path: format!(".coldshelf/extras/{candidate}"),
        file_name: candidate,
        size_bytes,
        mime_type: detect_mime_type(src).to_owned(),
        blake3,
        note: None,
    })
}

fn estimate_extra_files_bytes(
    extra_files: &[PathBuf],
    cancel: Option<&AtomicBool>,
) -> Result<u64> {
    let mut total = 0u64;
    for src in extra_files {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(ColdShelfError::Cancelled);
        }
        if src.is_dir() {
            for entry in WalkDir::new(src).follow_links(false) {
                if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    return Err(ColdShelfError::Cancelled);
                }
                let entry = entry?;
                if entry.file_type().is_file() {
                    total = total.saturating_add(entry.metadata()?.len());
                }
            }
        } else if src.is_file() {
            total = total.saturating_add(fs::metadata(src)?.len());
        }
    }
    Ok(total)
}

    fn open_save_file(root: &Dir, relative: &Path) -> Result<cap_std::fs::File> {
        let mut parent = root.try_clone()?;
        let mut components = relative.components().peekable();
        while let Some(component) = components.next() {
            let Component::Normal(name) = component else {
                return Err(ColdShelfError::InvalidPath(format!("Invalid save path: {}", relative.display())));
            };
            if components.peek().is_none() {
                let mut options = CapOpenOptions::new();
                options.read(true).follow(FollowSymlinks::No);
                #[cfg(unix)]
                {
                    use cap_std::fs::OpenOptionsExt;
                    options.custom_flags(libc::O_NONBLOCK);
                }
                let file = parent.open_with(name, &options)?;
                if !file.metadata()?.is_file() {
                    return Err(ColdShelfError::InvalidPath(format!("Save is not a regular file: {}", relative.display())));
                }
                return Ok(file);
            }
            parent = parent.open_dir_nofollow(name)?;
        }
        Err(ColdShelfError::InvalidPath("Empty save path".into()))
    }

    fn pack_saves(
        vol1_dir: &Path,
        sources: &[PathBuf],
        extras: &mut Vec<ExtraFileEntry>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Vec<SaveSet>> {
        let mut sets = Vec::new();
        let extras_dir = vol1_dir.join(".coldshelf").join("extras");
        if !sources.is_empty() {
            fs::create_dir_all(&extras_dir)?;
        }
        for source in sources {
            let source_text = source.to_str().ok_or_else(|| ColdShelfError::InvalidPath("Save path is not UTF-8".into()))?;
            let metadata = fs::symlink_metadata(source)?;
            if metadata.file_type().is_symlink() || !(metadata.is_dir() || metadata.is_file()) {
                return Err(ColdShelfError::InvalidPath(format!("Save source must be a regular file or directory: {source_text}")));
            }
            let parent = source.parent().ok_or_else(|| ColdShelfError::InvalidPath("Save source has no parent".into()))?;
            let name = source.file_name().ok_or_else(|| ColdShelfError::InvalidPath("Invalid save source".into()))?;
            let parent_dir = Dir::open_ambient_dir(parent, ambient_authority())?;
            let is_directory = metadata.is_dir();
            let root = if is_directory { parent_dir.open_dir_nofollow(name)? } else { parent_dir };
            let mut paths = Vec::new();
            if is_directory {
                for entry in WalkDir::new(source).min_depth(1).follow_links(false) {
                    let entry = entry?;
                    if entry.file_type().is_file() {
                        paths.push(entry.path().strip_prefix(source).map_err(|e| ColdShelfError::InvalidPath(e.to_string()))?.to_path_buf());
                    } else if !entry.file_type().is_dir() {
                        return Err(ColdShelfError::InvalidPath(format!("Unsupported save entry: {}", entry.path().display())));
                    }
                }
                paths.sort();
            } else {
                paths.push(PathBuf::from(name));
            }
            if paths.is_empty() {
                return Err(ColdShelfError::InvalidPath(format!("No save files found in {source_text}")));
            }
            if paths.len() > crate::restore::saves::MAX_FILES {
                return Err(ColdShelfError::InvalidPath("Save set contains too many files".into()));
            }
            let mut files = Vec::new();
            let mut total_size = 0u64;
            for path in paths {
                let mut parts = Vec::new();
                for component in path.components() {
                    let Component::Normal(name) = component else {
                        return Err(ColdShelfError::InvalidPath("Invalid save filename".into()));
                    };
                    let name = name.to_str().ok_or_else(|| ColdShelfError::InvalidPath("Save filename is not UTF-8".into()))?;
                    if name.contains('\\') {
                        return Err(ColdShelfError::InvalidPath("Save filename contains a backslash".into()));
                    }
                    parts.push(name);
                }
                let relative = parts.join("/");
                crate::restore::saves::path_parts(&relative)?;
                let mut input = open_save_file(&root, &path)?;
                let name = format!("save-{}.bin", Uuid::new_v4());
                let mut output = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(extras_dir.join(&name))?);
                let mut hasher = blake3::Hasher::new();
                let mut buffer = vec![0u8; 256 * 1024];
                let mut size = 0u64;
                loop {
                    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) { return Err(ColdShelfError::Cancelled); }
                    let count = input.read(&mut buffer)?;
                    if count == 0 { break; }
                    output.write_all(&buffer[..count])?;
                    hasher.update(&buffer[..count]);
                    size = size.checked_add(count as u64).ok_or_else(|| ColdShelfError::InvalidPath("Save file too large".into()))?;
                    if size > crate::restore::saves::MAX_FILE || total_size.saturating_add(size) > crate::restore::saves::MAX_FILE {
                        return Err(ColdShelfError::InvalidPath("Save set exceeds size limit".into()));
                    }
                }
                total_size += size;
                output.flush()?;
                let extra_path = format!(".coldshelf/extras/{name}");
                extras.push(ExtraFileEntry {
                    relative_path: extra_path.clone(),
                    file_name: name,
                    size_bytes: size,
                    mime_type: "application/octet-stream".into(),
                    blake3: hasher.finalize().to_hex().to_string(),
                    note: None,
                });
                files.push(SaveFile { relative_path: relative, extra_path });
            }
            sets.push(SaveSet { source: source_text.to_owned(), is_directory, files });
        }
        Ok(sets)
    }

fn pack_extras(
    vol1_dir: &Path,
    extra_files: &[PathBuf],
    extra_notes: &BTreeMap<PathBuf, String>,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<ExtraFileEntry>> {
    if extra_files.is_empty() {
        return Ok(Vec::new());
    }
    let extras_dir = vol1_dir.join(".coldshelf").join("extras");
    fs::create_dir_all(&extras_dir)?;

    let mut used_names = std::collections::HashSet::new();
    let mut entries = Vec::new();
    for src in extra_files {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(ColdShelfError::Cancelled);
        }
        if src.is_dir() {
            let dir_label = src
                .file_name()
                .and_then(|n| n.to_str())
                .map(sanitize_extra_filename)
                .unwrap_or_else(|| "folder".to_owned());

            let mut dir_files: Vec<(String, PathBuf)> = Vec::new();
            for entry in WalkDir::new(src).follow_links(false) {
                if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    return Err(ColdShelfError::Cancelled);
                }
                let entry = entry?;
                if entry.file_type().is_file() {
                    let path = entry.into_path();
                    let rel = to_posix_rel_path(src, &path)?;
                    dir_files.push((rel, path));
                }
            }
            dir_files.sort_by(|a, b| a.0.cmp(&b.0));

            let note = extra_notes.get(src).filter(|note| !note.trim().is_empty());
            if dir_files.is_empty() {
                if let Some(note) = note {
                    let name = allocate_unique_extra_name(
                        &sanitize_extra_filename(&format!("{dir_label}__note.txt")),
                        &mut used_names,
                    );
                    fs::write(extras_dir.join(&name), note)?;
                    entries.push(ExtraFileEntry {
                        relative_path: format!(".coldshelf/extras/{name}"),
                        file_name: name,
                        size_bytes: note.len() as u64,
                        mime_type: "text/plain; charset=utf-8".to_owned(),
                        blake3: blake3::hash(note.as_bytes()).to_hex().to_string(),
                        note: Some(note.clone()),
                    });
                }
            }
            for (rel, file_path) in dir_files {
                let flattened_rel = rel.replace('/', "__");
                let base = sanitize_extra_filename(&format!("{dir_label}__{flattened_rel}"));
                let mut entry = copy_and_hash_extra_file(
                    &file_path,
                    &extras_dir,
                    &base,
                    &mut used_names,
                    cancel,
                )?;
                entry.note = note.cloned();
                entries.push(entry);
            }
        } else if src.is_file() {
            let raw_name = src
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("extra.bin");
            let base = sanitize_extra_filename(raw_name);
            let mut entry = copy_and_hash_extra_file(
                src,
                &extras_dir,
                &base,
                &mut used_names,
                cancel,
            )?;
            entry.note = extra_notes.get(src).filter(|note| !note.trim().is_empty()).cloned();
            entries.push(entry);
        } else {
            return Err(ColdShelfError::InvalidPath(format!(
                "Extra file or directory does not exist: {}",
                src.display()
            )));
        }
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

const ZSTD_INPUT_BUF_BYTES: usize = 2 * 1024 * 1024;
const ASYNC_BLOCK_BYTES: usize = 4 * 1024 * 1024;
const ASYNC_QUEUE_DEPTH: usize = 8;
const CHUNK_FILE_BUF_BYTES: usize = 8 * 1024 * 1024;

enum WriterCommand {
    OpenChunk { vol_dir: PathBuf, rel_path: String },
    WriteBlock(Vec<u8>),
    CloseChunk,
    Flush,
    Finish,
}

fn writer_thread_loop(
    rx: mpsc::Receiver<WriterCommand>,
    recycle_tx: mpsc::Sender<Vec<u8>>,
    abort_flag: Arc<AtomicBool>,
) -> io::Result<()> {
    let mut current_file: Option<BufWriter<File>> = None;

    let mut run = || -> io::Result<()> {
        while let Ok(cmd) = rx.recv() {
            if abort_flag.load(Ordering::Acquire) {
                return Err(io::Error::other("cancelled"));
            }
            match cmd {
                WriterCommand::OpenChunk { vol_dir, rel_path } => {
                    if let Some(mut prev) = current_file.take() {
                        prev.flush()?;
                    }
                    fs::create_dir_all(vol_dir.join("payload"))?;
                    let file = File::create(vol_dir.join(&rel_path))?;
                    current_file = Some(BufWriter::with_capacity(CHUNK_FILE_BUF_BYTES, file));
                }
                WriterCommand::WriteBlock(mut block) => {
                    let writer = current_file
                        .as_mut()
                        .ok_or_else(|| io::Error::other("writer received block without open chunk"))?;
                    writer.write_all(&block)?;
                    block.clear();
                    let _ = recycle_tx.send(block);
                }
                WriterCommand::CloseChunk => {
                    if let Some(mut writer) = current_file.take() {
                        writer.flush()?;
                    }
                }
                WriterCommand::Flush => {
                    if let Some(ref mut writer) = current_file {
                        writer.flush()?;
                    }
                }
                WriterCommand::Finish => {
                    if let Some(mut writer) = current_file.take() {
                        writer.flush()?;
                    }
                    return Ok(());
                }
            }
        }
        if abort_flag.load(Ordering::Acquire) {
            return Err(io::Error::other("cancelled"));
        }
        if let Some(mut writer) = current_file.take() {
            writer.flush()?;
        }
        Ok(())
    };

    let res = run();
    // Always drop open file handle before thread returns so Windows cleanup never hits sharing violations.
    drop(current_file);
    res
}

struct ChunkedVolumeWriter<'a> {
    base_dir: PathBuf,
    volume_budget: u64,
    max_chunk_bytes: u64,
    volumes: Vec<CompletedVolume>,
    current_vol_dir: PathBuf,
    current_vol_bytes: u64,
    current_vol_chunks: Vec<ChunkEntry>,
    chunk_global_index: u32,
    chunk_open: bool,
    current_chunk_rel_path: String,
    current_chunk_bytes: u64,
    current_chunk_hasher: blake3::Hasher,
    stream_hasher: blake3::Hasher,
    total_compressed_bytes: u64,
    staging_buf: Vec<u8>,
    tx: Option<mpsc::SyncSender<WriterCommand>>,
    recycle_rx: mpsc::Receiver<Vec<u8>>,
    abort_flag: Arc<AtomicBool>,
    writer_handle: Option<JoinHandle<io::Result<()>>>,
    cancel: Option<&'a AtomicBool>,
}

impl<'a> ChunkedVolumeWriter<'a> {
    fn new(
        base_dir: PathBuf,
        volume_budget: u64,
        max_chunk_bytes: u64,
        cancel: Option<&'a AtomicBool>,
    ) -> Result<Self> {
        let vol_dir = base_dir.join("vol_001");
        fs::create_dir_all(vol_dir.join("payload"))?;
        let (tx, rx) = mpsc::sync_channel::<WriterCommand>(ASYNC_QUEUE_DEPTH);
        let (recycle_tx, recycle_rx) = mpsc::channel::<Vec<u8>>();
        let abort_flag = Arc::new(AtomicBool::new(false));
        let thread_abort = Arc::clone(&abort_flag);
        let writer_handle = std::thread::Builder::new()
            .name("coldshelf-usb-writer".to_owned())
            .spawn(move || writer_thread_loop(rx, recycle_tx, thread_abort))
            .map_err(ColdShelfError::Io)?;

        Ok(Self {
            base_dir,
            volume_budget: volume_budget.max(64 * 1024),
            max_chunk_bytes: max_chunk_bytes.max(16 * 1024),
            volumes: Vec::new(),
            current_vol_dir: vol_dir,
            current_vol_bytes: 0,
            current_vol_chunks: Vec::new(),
            chunk_global_index: 0,
            chunk_open: false,
            current_chunk_rel_path: String::new(),
            current_chunk_bytes: 0,
            current_chunk_hasher: blake3::Hasher::new(),
            stream_hasher: blake3::Hasher::new(),
            total_compressed_bytes: 0,
            staging_buf: Vec::with_capacity(ASYNC_BLOCK_BYTES),
            tx: Some(tx),
            recycle_rx,
            abort_flag,
            writer_handle: Some(writer_handle),
            cancel,
        })
    }

    fn is_cancelled(&self) -> bool {
        if self.cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            self.abort_flag.store(true, Ordering::Release);
            true
        } else {
            false
        }
    }

    fn join_writer(&mut self) -> io::Result<()> {
        if let Some(handle) = self.writer_handle.take() {
            match handle.join() {
                Ok(res) => res,
                Err(_) => Err(io::Error::other("archive writer thread panicked")),
            }
        } else {
            Ok(())
        }
    }

    fn send_cmd(&mut self, cmd: WriterCommand) -> io::Result<()> {
        if self.is_cancelled() {
            return Err(io::Error::other("cancelled"));
        }
        let Some(tx) = self.tx.as_ref() else {
            return Err(io::Error::other("archive writer channel closed"));
        };
        if tx.send(cmd).is_err() {
            self.tx.take();
            return match self.join_writer() {
                Err(err) => Err(err),
                Ok(()) => Err(io::Error::other("archive writer thread exited unexpectedly")),
            };
        }
        Ok(())
    }

    fn flush_staging_buf(&mut self) -> io::Result<()> {
        if self.staging_buf.is_empty() {
            return Ok(());
        }
        let next_buf = self
            .recycle_rx
            .try_recv()
            .unwrap_or_else(|_| Vec::with_capacity(ASYNC_BLOCK_BYTES));
        let block = std::mem::replace(&mut self.staging_buf, next_buf);
        self.send_cmd(WriterCommand::WriteBlock(block))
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
            self.current_vol_bytes = 0;
        }

        self.chunk_global_index += 1;
        let rel = format!("payload/data.tar.zst.{:03}", self.chunk_global_index);
        self.send_cmd(WriterCommand::OpenChunk {
            vol_dir: self.current_vol_dir.clone(),
            rel_path: rel.clone(),
        })?;
        self.chunk_open = true;
        self.current_chunk_rel_path = rel;
        self.current_chunk_bytes = 0;
        self.current_chunk_hasher = blake3::Hasher::new();
        Ok(())
    }

    fn close_current_chunk(&mut self) -> io::Result<()> {
        if self.chunk_open {
            self.flush_staging_buf()?;
            self.send_cmd(WriterCommand::CloseChunk)?;
            self.chunk_open = false;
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
        self.send_cmd(WriterCommand::Finish)?;
        drop(self.tx.take());
        self.join_writer()?;
        if !self.current_vol_chunks.is_empty() || self.volumes.is_empty() {
            self.volumes.push(CompletedVolume {
                dir: std::mem::take(&mut self.current_vol_dir),
                chunks: std::mem::take(&mut self.current_vol_chunks),
            });
        }
        let stream_blake3 = self.stream_hasher.finalize().to_hex().to_string();
        Ok((
            std::mem::take(&mut self.volumes),
            self.total_compressed_bytes,
            stream_blake3,
        ))
    }
}

impl Drop for ChunkedVolumeWriter<'_> {
    fn drop(&mut self) {
        if self.writer_handle.is_some() {
            self.abort_flag.store(true, Ordering::Release);
            drop(self.tx.take());
            let _ = self.join_writer();
        }
    }
}

impl Write for ChunkedVolumeWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.is_cancelled() {
            return Err(io::Error::other("cancelled"));
        }
        let mut offset = 0usize;
        while offset < buf.len() {
            if !self.chunk_open {
                self.open_next_chunk()?;
            }
            let vol_rem = self.volume_budget.saturating_sub(self.current_vol_bytes);
            let chunk_rem = self.max_chunk_bytes.saturating_sub(self.current_chunk_bytes);
            let room = vol_rem.min(chunk_rem);
            if room == 0 {
                self.close_current_chunk()?;
                continue;
            }
            let space = ASYNC_BLOCK_BYTES.saturating_sub(self.staging_buf.len());
            if space == 0 {
                self.flush_staging_buf()?;
                continue;
            }
            let to_write = (buf.len() - offset).min(room as usize).min(space);
            let slice = &buf[offset..offset + to_write];
            self.staging_buf.extend_from_slice(slice);
            self.current_chunk_hasher.update(slice);
            self.stream_hasher.update(slice);
            self.current_chunk_bytes += to_write as u64;
            self.current_vol_bytes += to_write as u64;
            self.total_compressed_bytes += to_write as u64;
            offset += to_write;
            if self.staging_buf.len() >= ASYNC_BLOCK_BYTES {
                self.flush_staging_buf()?;
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.is_cancelled() {
            return Err(io::Error::other("cancelled"));
        }
        self.flush_staging_buf()?;
        if self.chunk_open {
            self.send_cmd(WriterCommand::Flush)?;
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
    } else if game.store == StoreKind::Epic {
        let manifest_dirs = crate::stores::epic::EpicAdapter::legacy_manifest_dirs();
        for fname in snapshot_files {
            for dir in &manifest_dirs {
                let src = dir.join(fname);
                if src.is_file() {
                    fs::copy(src, dest_dir.join(fname))?;
                    break;
                }
            }
        }
    }
    Ok(())
}

/// Packs an installed game directory into a self-contained ColdShelf archive (or split ISO set).
fn short_store_app_id(store_app_id: &str) -> Option<String> {
    let trimmed = store_app_id.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.chars().any(|c| c.is_ascii_alphanumeric()) {
        let sanitized = iso::sanitize_slug(trimmed);
        if sanitized.len() <= 12 {
            return Some(sanitized);
        }
    }
    let hash = blake3::hash(trimmed.to_ascii_lowercase().as_bytes())
        .to_hex()
        .to_string();
    Some(hash[..8].to_owned())
}

fn is_archive_dir_available(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => true,
        Ok(meta) if meta.is_dir() => fs::read_dir(path)
            .map(|mut it| it.next().is_none())
            .unwrap_or(false),
        _ => false,
    }
}

/// Suggests a store-grouped single-game archive destination directory:
/// `<root>/<store>/<slug>`, falling back to `-<short_id>` and `-<counter>` if occupied.
pub fn suggest_archive_output_dir(
    base_dir: &Path,
    store: StoreKind,
    title: &str,
    store_app_id: &str,
    under_coldshelf_subdir: bool,
) -> PathBuf {
    let base_matches = |target: &Path, expected: &str| -> bool {
        target
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(expected))
    };

    let root = if under_coldshelf_subdir && !base_matches(base_dir, "ColdShelf") {
        base_dir.join("ColdShelf")
    } else {
        base_dir.to_path_buf()
    };

    let store_slug = store.as_str();
    let store_dir = if base_matches(&root, store_slug) {
        root
    } else {
        root.join(store_slug)
    };

    let slug = iso::sanitize_slug(title);
    let primary = store_dir.join(&slug);
    if is_archive_dir_available(&primary) {
        return primary;
    }

    let short_id = short_store_app_id(store_app_id).filter(|sid| !sid.eq_ignore_ascii_case(&slug));
    if let Some(ref sid) = short_id {
        let with_id = store_dir.join(format!("{slug}-{sid}"));
        if is_archive_dir_available(&with_id) {
            return with_id;
        }
    }

    for idx in 2..=9999 {
        let candidate = match &short_id {
            Some(sid) => store_dir.join(format!("{slug}-{sid}-{idx}")),
            None => store_dir.join(format!("{slug}-{idx}")),
        };
        if is_archive_dir_available(&candidate) {
            return candidate;
        }
    }

    let suffix = Uuid::new_v4().simple().to_string();
    store_dir.join(format!("{slug}-{}", &suffix[..8]))
}

pub fn pack_archive(
    game: &GameEntry,
    options: &ArchiveJobOptions,
    progress: Option<&dyn ProgressReporter>,
    cancel: Option<&AtomicBool>,
) -> Result<PackResult> {
    pack_archive_with_saves(game, options, &[], progress, cancel)
}

pub fn pack_archive_with_saves(
    game: &GameEntry,
    options: &ArchiveJobOptions,
    save_paths: &[PathBuf],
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
    let source = crate::storage::resolve_archive_path(&options.source_dir)?;
    let output = crate::storage::resolve_archive_path(&options.output_dir)?;
    if output == source || output.starts_with(&source) {
        return Err(ColdShelfError::InvalidPath(
            "Archive output cannot be inside the source game directory.".to_owned(),
        ));
    }
    for path in save_paths {
        let save = crate::storage::resolve_archive_path(path)?;
        if output.starts_with(&save) || save.starts_with(&output) {
            return Err(ColdShelfError::InvalidPath(
                "Archive output must not overlap a selected save source.".to_owned(),
            ));
        }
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

    let job_start = Instant::now();
    let archive_id = Uuid::new_v4().to_string();
    let slug = iso::sanitize_slug(&game.title);
    let workers = std::thread::available_parallelism()
        .map(|n| n.get().saturating_sub(1) as u32)
        .unwrap_or(4)
        .clamp(1, 16);
    crate::diag::log_info(
        "archive",
        format!(
            "Starting pack_archive title='{}' files={} original_bytes={} workers={} preset={:?} emit_iso={} parity_pct={:?} src='{}' out='{}'",
            game.title,
            files.len(),
            original_size_bytes,
            workers,
            options.media_preset,
            options.emit_iso,
            options.parity_redundancy_pct,
            options.source_dir.display(),
            options.output_dir.display()
        ),
    );
    if let Some(cb) = progress {
        cb.on_progress("analyzing_compression", 0, 0, &game.title);
    }
    fs::create_dir_all(&options.output_dir)?;
    let adaptive_plan =
        adaptive::select_level_plan(&files, &options.output_dir, workers, cancel)?;
    let level = adaptive_plan.level;
    check_cancel()?;
    crate::diag::log_info(
        "archive",
        format!(
            "Selected Zstd level={} est_ratio={:.4} for '{}' after {:.2}s",
            level,
            adaptive_plan.estimated_ratio,
            game.title,
            job_start.elapsed().as_secs_f64()
        ),
    );

    if let Some(available_bytes) = crate::restore::try_free_bytes_for_path(&options.output_dir) {
        let estimated_extras_bytes = estimate_extra_files_bytes(&options.extra_files, cancel)?
            .saturating_add(estimate_extra_files_bytes(save_paths, cancel)?);
        let estimated_payload_bytes = ((original_size_bytes as f64) * adaptive_plan.estimated_ratio)
            .ceil()
            .max(0.0) as u64
            + (files.len() as u64).saturating_mul(512);
        let precheck = evaluate_archive_capacity(
            available_bytes,
            estimated_payload_bytes,
            estimated_extras_bytes,
            options.parity_redundancy_pct,
        );
        match precheck.status {
            CapacityCheckStatus::Insufficient => {
                crate::diag::log_warn(
                    "archive",
                    format!(
                        "Pre-flight capacity check failed target='{}' available={} required={} (payload={} extras={} parity={} margin={}) deficit={}",
                        options.output_dir.display(),
                        precheck.available_bytes,
                        precheck.required_bytes,
                        precheck.estimated_payload_bytes,
                        precheck.estimated_extras_bytes,
                        precheck.estimated_parity_bytes,
                        precheck.metadata_margin_bytes,
                        precheck.deficit_bytes
                    ),
                );
                return Err(ColdShelfError::InsufficientSpace {
                    target_path: options.output_dir.display().to_string(),
                    required_bytes: precheck.required_bytes,
                    available_bytes: precheck.available_bytes,
                    estimated_payload_bytes: precheck.estimated_payload_bytes,
                    estimated_parity_bytes: precheck.estimated_parity_bytes,
                    metadata_margin_bytes: precheck.metadata_margin_bytes,
                });
            }
            CapacityCheckStatus::TightMargin => {
                crate::diag::log_warn(
                    "archive",
                    format!(
                        "Pre-flight capacity check warning (tight margin) target='{}' available={} required={} remaining_est={} comfortable_required={}",
                        options.output_dir.display(),
                        precheck.available_bytes,
                        precheck.required_bytes,
                        precheck.estimated_remaining_bytes,
                        precheck.comfortable_required_bytes
                    ),
                );
            }
            CapacityCheckStatus::Comfortable => {}
        }
    }

    // Stage into `<output_dir>` directly when `output_dir` already ends with `slug`
    // (or a collision-suffixed `<slug>-...`), otherwise `<output_dir>/<slug>`, or a
    // temporary staging dir for ISO mode.
    let output_matches_slug = options
        .output_dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| {
            let prefix = format!("{slug}-");
            if cfg!(target_os = "windows") {
                let lower = name.to_ascii_lowercase();
                lower == slug || lower.starts_with(&prefix)
            } else {
                name == slug || name.starts_with(&prefix)
            }
        });
    let staging_root = if options.emit_iso {
        options.output_dir.join(format!(".coldshelf-staging-{archive_id}"))
    } else if output_matches_slug {
        options.output_dir.clone()
    } else {
        options.output_dir.join(&slug)
    };
    let resolved_staging = crate::storage::resolve_archive_path(&staging_root)?;
    if source.starts_with(&resolved_staging) || resolved_staging.starts_with(&source) {
        return Err(ColdShelfError::InvalidPath(
            "Archive output overlaps the source game directory.".to_owned(),
        ));
    }
    if staging_root.exists()
        && (!staging_root.is_dir() || fs::read_dir(&staging_root)?.next().is_some())
    {
        return Err(ColdShelfError::InvalidPath(format!(
            "Archive destination is not empty: {}",
            staging_root.display()
        )));
    }
    fs::create_dir_all(&staging_root)?;

    let cleanup_staging = |err: ColdShelfError| -> ColdShelfError {
        let rm_res = if staging_root == options.output_dir {
            let _ = fs::remove_file(staging_root.join("coldshelf.toml"));
            let _ = fs::remove_dir_all(staging_root.join("payload"));
            fs::remove_dir_all(staging_root.join(".coldshelf"))
        } else {
            fs::remove_dir_all(&staging_root)
        };
        crate::diag::log_warn(
            "archive",
            format!(
                "Cleaning staging_root='{}' after err='{}' removed={}",
                staging_root.display(),
                err,
                rm_res.is_ok()
            ),
        );
        err
    };

    let mut volume_budget = resolve_volume_budget(options.media_preset, options.custom_volume_bytes);
    if options.media_preset != MediaPreset::SingleDrive {
        if let Some(pct) = options.parity_redundancy_pct.filter(|&p| p > 0) {
            let (k, m) = parity_shard_counts(pct);
            volume_budget = (volume_budget.saturating_mul(k) / (k + m)).max(128 * 1024);
        }
    }
    let max_chunk = options
        .max_chunk_bytes
        .unwrap_or(MAX_CHUNK_BYTES)
        .min(volume_budget);

    let chunk_writer =
        ChunkedVolumeWriter::new(staging_root.clone(), volume_budget, max_chunk, cancel)
            .map_err(&cleanup_staging)?;
    let mut zstd_encoder =
        zstd::Encoder::new(chunk_writer, level).map_err(|e| cleanup_staging(e.into()))?;
    zstd_encoder
        .multithread(workers)
        .map_err(|e| cleanup_staging(e.into()))?;
    // Coalesce tar's small 512B/8KiB writes into 2 MiB blocks before hitting zstdmt workers.
    let zstd_buf = BufWriter::with_capacity(ZSTD_INPUT_BUF_BYTES, zstd_encoder);
    let mut tar_builder = tar::Builder::new(zstd_buf);

    let mut file_checksums: BTreeMap<String, String> = BTreeMap::new();
    let mut bytes_processed = 0u64;
    let stream_start = Instant::now();

    for (rel, abs_path, file_len) in &files {
        if let Err(e) = check_cancel() {
            drop(tar_builder);
            return Err(cleanup_staging(e));
        }

        if let Some(cb) = progress {
            cb.on_progress("archiving", bytes_processed, original_size_bytes, rel);
        }

        // Compute file BLAKE3 while streaming into tar
        let f = match File::open(abs_path) {
            Ok(f) => f,
            Err(e) => {
                drop(tar_builder);
                return Err(cleanup_staging(e.into()));
            }
        };
        let mut reader = io::BufReader::with_capacity(1024 * 1024, f);
        let mut hasher = blake3::Hasher::new();

        // Read metadata and prepare tar header
        let meta = match fs::metadata(abs_path) {
            Ok(m) => m,
            Err(e) => {
                drop(tar_builder);
                return Err(cleanup_staging(e.into()));
            }
        };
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
                    return Err(io::Error::other("cancelled"));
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
            drop(tar_builder);
            let mapped = if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                ColdShelfError::Cancelled
            } else {
                ColdShelfError::Io(err)
            };
            return Err(cleanup_staging(mapped));
        }

        file_checksums.insert(rel.clone(), hasher.finalize().to_hex().to_string());
    }

    let zstd_buf = match tar_builder.into_inner() {
        Ok(b) => b,
        Err(e) => {
            let mapped = if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                ColdShelfError::Cancelled
            } else {
                ColdShelfError::Io(e)
            };
            return Err(cleanup_staging(mapped));
        }
    };
    let zstd_encoder = match zstd_buf.into_inner() {
        Ok(enc) => enc,
        Err(e) => {
            let inner_err = e.into_error();
            let mapped = if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                ColdShelfError::Cancelled
            } else {
                ColdShelfError::Io(inner_err)
            };
            return Err(cleanup_staging(mapped));
        }
    };
    let chunk_writer = match zstd_encoder.finish() {
        Ok(cw) => cw,
        Err(e) => {
            let mapped = if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                ColdShelfError::Cancelled
            } else {
                ColdShelfError::Io(e)
            };
            return Err(cleanup_staging(mapped));
        }
    };
    let (mut volumes, compressed_size_bytes, stream_blake3) = match chunk_writer.finish() {
        Ok(res) => res,
        Err(e) => {
            let mapped = if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                ColdShelfError::Cancelled
            } else {
                ColdShelfError::Io(e)
            };
            return Err(cleanup_staging(mapped));
        }
    };

    let stream_secs = stream_start.elapsed().as_secs_f64().max(0.001);
    let stream_mib_s = (original_size_bytes as f64 / (1024.0 * 1024.0)) / stream_secs;
    crate::diag::log_info(
        "archive",
        format!(
            "Finished tar+zstd stream for '{}' elapsed_s={stream_secs:.2} avg_mib_s={stream_mib_s:.2} compressed_bytes={compressed_size_bytes} volumes={}",
            game.title,
            volumes.len()
        ),
    );

    // If single volume with single chunk, simplify `data.tar.zst.001` -> `data.tar.zst` per SPEC.md §2.1
    if volumes.len() == 1 && volumes[0].chunks.len() == 1 {
        let old_rel = &volumes[0].chunks[0].path;
        let new_rel = "payload/data.tar.zst".to_owned();
        if old_rel != &new_rel {
            fs::rename(volumes[0].dir.join(old_rel), volumes[0].dir.join(&new_rel))
                .map_err(|e| cleanup_staging(e.into()))?;
            volumes[0].chunks[0].path = new_rel;
        }
    }

    // If loose single-volume drive output, flatten `vol_001/*` directly into `staging_root`
    if !options.emit_iso && volumes.len() == 1 {
        let single_dir = volumes[0].dir.clone();
        let target_payload = staging_root.join("payload");
        fs::rename(single_dir.join("payload"), &target_payload)
            .map_err(|e| cleanup_staging(e.into()))?;
        fs::remove_dir_all(&single_dir).map_err(|e| cleanup_staging(e.into()))?;
        volumes[0].dir = staging_root.clone();
    }

    let adapter = adapter_for(game.store);
    let store_manifest = adapter
        .prepare_snapshot(game)
        .map_err(&cleanup_staging)?;

    // Write `.coldshelf/checksums.b3`, `.coldshelf/volumes.b3`, and `store_snapshot/` on Volume 1
    let vol1_meta_dir = volumes[0].dir.join(".coldshelf");
    fs::create_dir_all(&vol1_meta_dir).map_err(|e| cleanup_staging(e.into()))?;

    let mut checksums_text = String::new();
    for (rel, digest) in &file_checksums {
        checksums_text.push_str(&format!("{digest}  {rel}\n"));
    }
    fs::write(vol1_meta_dir.join("checksums.b3"), checksums_text)
        .map_err(|e| cleanup_staging(e.into()))?;

    let mut volumes_b3_text = String::new();
    for vol in &volumes {
        for ch in &vol.chunks {
            volumes_b3_text.push_str(&format!("{}  {}\n", ch.blake3, ch.path));
        }
    }
    fs::write(vol1_meta_dir.join("volumes.b3"), volumes_b3_text)
        .map_err(|e| cleanup_staging(e.into()))?;

    copy_store_snapshot(
        game,
        &store_manifest.snapshot_files,
        &vol1_meta_dir.join("store_snapshot"),
    )
    .map_err(&cleanup_staging)?;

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

    if let Err(e) = check_cancel() {
        return Err(cleanup_staging(e));
    }
    if !options.extra_files.is_empty() || !save_paths.is_empty() {
        if let Some(cb) = progress {
            cb.on_progress("packing_extras", 0, 0, &game.title);
        }
    }
    let mut extra_entries =
        pack_extras(&volumes[0].dir, &options.extra_files, &options.extra_notes, cancel)
            .map_err(&cleanup_staging)?;
    let save_sets = pack_saves(&volumes[0].dir, save_paths, &mut extra_entries, cancel)
        .map_err(&cleanup_staging)?;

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
            vol_manifest.extensions.save_sets = save_sets.clone();
        }
        let toml_str = vol_manifest.to_toml_string().map_err(&cleanup_staging)?;
        if idx == 0 && !save_sets.is_empty() && toml_str.len() as u64 > crate::restore::saves::MAX_MANIFEST {
            return Err(cleanup_staging(ColdShelfError::InvalidPath("Save archive manifest is too large".into())));
        }
        fs::write(vol.dir.join("coldshelf.toml"), toml_str)
            .map_err(|e| cleanup_staging(e.into()))?;
        if first_manifest.is_none() {
            first_manifest = Some(vol_manifest);
        }
    }

    if let Some(pct) = options.parity_redundancy_pct.filter(|&p| p > 0) {
        for vol in &volumes {
            crate::parity::generate_volume_parity_with_known_chunks(
                &vol.dir,
                pct,
                &vol.chunks,
                progress,
                cancel,
            )
            .map_err(&cleanup_staging)?;
        }
    }

    let output_paths = if options.emit_iso {
        if let Err(e) = check_cancel() {
            return Err(cleanup_staging(e));
        }
        if let Some(cb) = progress {
            cb.on_progress(
                "building_iso",
                original_size_bytes,
                original_size_bytes,
                &game.title,
            );
        }
        let vol_dirs: Vec<PathBuf> = volumes.iter().map(|v| v.dir.clone()).collect();
        let isos =
            iso::build_split_isos_with_cancel(&vol_dirs, &options.output_dir, &game.title, cancel)
                .map_err(&cleanup_staging)?;
        let _ = fs::remove_dir_all(&staging_root);
        isos
    } else {
        volumes.iter().map(|v| v.dir.clone()).collect()
    };

    let total_secs = job_start.elapsed().as_secs_f64().max(0.001);
    let total_mib_s = (original_size_bytes as f64 / (1024.0 * 1024.0)) / total_secs;
    let ratio_pct = if original_size_bytes > 0 {
        (compressed_size_bytes as f64 / original_size_bytes as f64) * 100.0
    } else {
        100.0
    };
    crate::diag::log_info(
        "archive",
        format!(
            "Completed pack_archive title='{}' level={} volumes={} original_bytes={} compressed_bytes={} ratio_pct={ratio_pct:.2}% total_s={total_secs:.2} avg_mib_s={total_mib_s:.2}",
            game.title,
            level,
            total_volumes,
            original_size_bytes,
            compressed_size_bytes
        ),
    );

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
    fn save_sets_keep_relative_names_and_checksums() {
        let tmp = tempdir().unwrap();
        let root = tmp.path().join("saves");
        fs::create_dir_all(root.join("profile")).unwrap();
        fs::write(root.join("profile").join("slot.sav"), b"progress").unwrap();
        let mut extras = Vec::new();
        let sets = pack_saves(tmp.path(), &[root], &mut extras, None).unwrap();
        assert_eq!(sets[0].files[0].relative_path, "profile/slot.sav");
        assert_eq!(sets[0].files[0].extra_path, extras[0].relative_path);
        assert_eq!(extras[0].blake3, blake3::hash(b"progress").to_hex().to_string());
        assert_eq!(fs::read(tmp.path().join(&extras[0].relative_path)).unwrap(), b"progress");
    }

    #[test]
    fn empty_save_directory_is_an_error() {
        let tmp = tempdir().unwrap();
        let source = tmp.path().join("empty");
        fs::create_dir(&source).unwrap();
        assert!(pack_saves(tmp.path(), &[source], &mut Vec::new(), None).is_err());
    }

    #[test]
    fn save_restore_requires_unchanged_preview_and_preserves_existing_data() {
        let tmp = tempdir().unwrap();
        let game_dir = tmp.path().join("game");
        let saves = tmp.path().join("saves");
        let target = tmp.path().join("target");
        fs::create_dir_all(&game_dir).unwrap();
        fs::create_dir_all(saves.join("profile")).unwrap();
        fs::create_dir_all(target.join("profile")).unwrap();
        fs::write(game_dir.join("game.dat"), b"game").unwrap();
        fs::write(saves.join("profile").join("slot.sav"), b"archived").unwrap();
        fs::write(target.join("profile").join("slot.sav"), b"current").unwrap();
        let game = GameEntry {
            title: "Game".into(), store: StoreKind::Manual, store_app_id: "game".into(),
            build_version: "1".into(), install_path: game_dir.clone(), install_dir_name: "game".into(),
            executable_rel_path: None, size_bytes: 4, platform: Platform::current(),
        };
        let options = ArchiveJobOptions {
            source_dir: game_dir, output_dir: tmp.path().join("out"), media_preset: MediaPreset::SingleDrive,
            custom_volume_bytes: None, max_chunk_bytes: None, compression_level: 1, emit_iso: false,
            parity_redundancy_pct: None, extra_files: vec![], extra_notes: Default::default(),
        };
        let archive = pack_archive_with_saves(&game, &options, std::slice::from_ref(&saves), None, None).unwrap();
        let volume = &archive.output_paths[0];
        assert_eq!(crate::restore::saves::list_save_sets_for_archive(volume, Some(&archive.manifest.archive_id)).unwrap().len(), 1);
        assert!(crate::restore::saves::list_save_sets_for_archive(volume, Some("different-archive")).is_err());
        assert_eq!(crate::restore::saves::list_save_sets(volume).unwrap().len(), 1);
        fs::rename(&saves, tmp.path().join("old-saves")).unwrap();
        assert!(crate::restore::saves::create_original_save_directory(volume, 0, "different-archive").is_err());
        assert!(!saves.exists());
        let manifest_path = volume.join("coldshelf.toml");
        let original_manifest = fs::read(&manifest_path).unwrap();
        let mut invalid_manifest = archive.manifest.clone();
        invalid_manifest.extensions.save_sets[0].is_directory = false;
        fs::write(&manifest_path, invalid_manifest.to_toml_string().unwrap()).unwrap();
        assert!(crate::restore::saves::create_original_save_directory(volume, 0, &archive.manifest.archive_id).is_err());
        invalid_manifest.extensions.save_sets[0].is_directory = true;
        invalid_manifest.extensions.save_sets[0].source = tmp.path().join("other").join("..").join("saves").to_string_lossy().into_owned();
        fs::write(&manifest_path, invalid_manifest.to_toml_string().unwrap()).unwrap();
        assert!(crate::restore::saves::create_original_save_directory(volume, 0, &archive.manifest.archive_id).is_err());
        fs::write(&manifest_path, &original_manifest).unwrap();
        let restored_target = crate::restore::saves::create_original_save_directory(volume, 0, &archive.manifest.archive_id).unwrap();
        assert_eq!(restored_target, saves);
        assert_eq!(crate::restore::saves::create_original_save_directory(volume, 0, &archive.manifest.archive_id).unwrap(), saves);
        let original_preview = crate::restore::saves::preview_save_restore(volume, 0, &saves).unwrap();
        assert!(original_preview.conflicts.is_empty());
        crate::restore::saves::restore_save_set(volume, 0, &saves, &original_preview.token).unwrap();
        assert_eq!(fs::read(saves.join("profile").join("slot.sav")).unwrap(), b"archived");
        let steam_target = tmp.path().join("userdata").join("123").join("456").join("remote");
        fs::create_dir_all(&steam_target).unwrap();
        let mut steam_manifest = archive.manifest.clone();
        steam_manifest.game.store_app_id = "456".into();
        fs::write(&manifest_path, steam_manifest.to_toml_string().unwrap()).unwrap();
        assert!(!crate::restore::saves::preview_save_restore(volume, 0, &steam_target).unwrap().steam_cloud_path);
        steam_manifest.game.store = StoreKind::Steam;
        fs::write(&manifest_path, steam_manifest.to_toml_string().unwrap()).unwrap();
        assert!(crate::restore::saves::preview_save_restore(volume, 0, &steam_target).unwrap().steam_cloud_path);
        fs::write(&manifest_path, original_manifest).unwrap();
        let preview = crate::restore::saves::preview_save_restore(volume, 0, &target).unwrap();
        assert_eq!(preview.conflicts, vec!["profile/slot.sav"]);
        let iso_output = tmp.path().join("iso");
        fs::create_dir(&iso_output).unwrap();
        let images = crate::iso::build_split_isos(std::slice::from_ref(volume), &iso_output, "Game").unwrap();
        assert_eq!(crate::restore::saves::preview_save_restore(&images[0], 0, &target).unwrap().files, preview.files);
        fs::write(target.join("profile").join("slot.sav"), b"changed").unwrap();
        assert!(crate::restore::saves::restore_save_set(volume, 0, &target, &preview.token).is_err());
        let preview = crate::restore::saves::preview_save_restore(volume, 0, &target).unwrap();
        fs::rename(&target, tmp.path().join("old-target")).unwrap();
        fs::create_dir_all(target.join("profile")).unwrap();
        fs::write(target.join("profile").join("slot.sav"), b"changed").unwrap();
        assert!(crate::restore::saves::restore_save_set(volume, 0, &target, &preview.token).is_err());
        let preview = crate::restore::saves::preview_save_restore(volume, 0, &target).unwrap();
        let result = crate::restore::saves::restore_save_set(volume, 0, &target, &preview.token).unwrap();
        assert_eq!(fs::read(target.join("profile").join("slot.sav")).unwrap(), b"archived");
        assert_eq!(fs::read(result.safety_directory.unwrap().join("profile").join("slot.sav")).unwrap(), b"changed");
        let iso_target = tmp.path().join("iso-target");
        fs::create_dir(&iso_target).unwrap();
        let preview = crate::restore::saves::preview_save_restore(&images[0], 0, &iso_target).unwrap();
        crate::restore::saves::restore_save_set(&images[0], 0, &iso_target, &preview.token).unwrap();
        assert_eq!(fs::read(iso_target.join("profile").join("slot.sav")).unwrap(), b"archived");
        fs::write(volume.join(&archive.manifest.extensions.save_sets[0].files[0].extra_path), b"tampered").unwrap();
        assert!(crate::restore::saves::preview_save_restore(volume, 0, &target).is_err());
    }

    #[test]
    fn folder_notes_survive_flattening_and_empty_folders() {
        let tmp = tempdir().unwrap();
        let saves = tmp.path().join("saves");
        let empty = tmp.path().join("empty");
        fs::create_dir_all(&saves).unwrap();
        fs::create_dir_all(&empty).unwrap();
        fs::write(saves.join("slot.sav"), b"save").unwrap();
        let notes = [
            (saves.clone(), "Documents saves".to_owned()),
            (empty.clone(), "Empty configuration folder".to_owned()),
        ].into_iter().collect();
        let entries = pack_extras(tmp.path(), &[saves, empty], &notes, None).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].note.as_deref(), Some("Documents saves"));
        assert_eq!(entries[1].note.as_deref(), Some("Empty configuration folder"));
        assert!(tmp.path().join(&entries[1].relative_path).is_file());
    }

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
                    extra_notes: Default::default(),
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

    #[test]
    fn packs_extra_directories_and_reserves_parity_volume_budget() {
        let tmp = tempdir().unwrap();
        let game_dir = tmp.path().join("ExtraDirGame");
        fs::create_dir_all(&game_dir).unwrap();
        let mut seed: u64 = 0x5A17_C01D_58E1_F001;
        let mut pseudo = vec![0u8; 250 * 1024];
        for b in &mut pseudo {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            *b = (seed >> 56) as u8;
        }
        fs::write(game_dir.join("pak0.bin"), &pseudo).unwrap();

        let saves_dir = tmp.path().join("MySaves");
        fs::create_dir_all(saves_dir.join("slot1")).unwrap();
        fs::write(saves_dir.join("slot1").join("save.sav"), b"SAVE_DATA_1").unwrap();
        fs::write(saves_dir.join("notes.txt"), b"Boss guide").unwrap();

        let empty_dir = tmp.path().join("EmptyExtras");
        fs::create_dir_all(&empty_dir).unwrap();

        let game = GameEntry {
            title: "ExtraDirGame".to_owned(),
            store: StoreKind::Manual,
            store_app_id: "extradir".to_owned(),
            build_version: "1.0".to_owned(),
            install_path: game_dir.clone(),
            install_dir_name: "ExtraDirGame".to_owned(),
            executable_rel_path: None,
            size_bytes: pseudo.len() as u64,
            platform: Platform::current(),
        };

        let out = tmp.path().join("Out");
        let res = pack_archive(
            &game,
            &ArchiveJobOptions {
                source_dir: game_dir,
                output_dir: out,
                media_preset: MediaPreset::Custom,
                custom_volume_bytes: Some(256 * 1024),
                max_chunk_bytes: None,
                compression_level: 1,
                emit_iso: false,
                parity_redundancy_pct: Some(10),
                extra_files: vec![saves_dir, empty_dir],
                extra_notes: Default::default(),
            },
            None,
            None,
        )
        .unwrap();

        // Parity headroom shrinks the 256 KiB payload budget to ~227 KiB, splitting 250 KiB into 2 volumes.
        assert_eq!(res.volume_count, 2);
        assert_eq!(res.manifest.extensions.extras.len(), 2);
        let extra_names: Vec<&str> = res
            .manifest
            .extensions
            .extras
            .iter()
            .map(|e| e.file_name.as_str())
            .collect();
        assert!(extra_names.contains(&"MySaves__notes.txt"));
        assert!(extra_names.contains(&"MySaves__slot1__save.sav"));
    }

    #[test]
    fn cancels_mid_stream_without_hanging_and_cleans_staging_dir() {
        struct CancellingProgress<'a> {
            cancel: &'a AtomicBool,
        }
        impl ProgressReporter for CancellingProgress<'_> {
            fn on_progress(&self, phase: &str, bytes_processed: u64, _total: u64, _item: &str) {
                if phase == "archiving" && bytes_processed >= 1024 * 1024 {
                    self.cancel.store(true, Ordering::SeqCst);
                }
            }
        }

        let tmp = tempdir().unwrap();
        let game_dir = tmp.path().join("CancelGame");
        fs::create_dir_all(&game_dir).unwrap();
        // >8 MiB file so HashingReader fires mid-stream progress and hits cancel
        let mut data = vec![0u8; 9 * 1024 * 1024];
        let mut seed: u64 = 0x1234_5678_9ABC_DEF0;
        for b in &mut data {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            *b = (seed >> 56) as u8;
        }
        fs::write(game_dir.join("big.cak"), &data).unwrap();

        let game = GameEntry {
            title: "Cancel Game".to_owned(),
            store: StoreKind::Manual,
            store_app_id: "cancel-game".to_owned(),
            build_version: "1.0".to_owned(),
            install_path: game_dir.clone(),
            install_dir_name: "CancelGame".to_owned(),
            executable_rel_path: None,
            size_bytes: data.len() as u64,
            platform: Platform::current(),
        };

        let out = tmp.path().join("Out");
        let cancel = AtomicBool::new(false);
        let reporter = CancellingProgress { cancel: &cancel };
        let res = pack_archive(
            &game,
            &ArchiveJobOptions {
                source_dir: game_dir,
                output_dir: out.clone(),
                media_preset: MediaPreset::SingleDrive,
                custom_volume_bytes: None,
                max_chunk_bytes: None,
                compression_level: 6,
                emit_iso: false,
                parity_redundancy_pct: None,
                extra_files: Vec::new(),
                extra_notes: Default::default(),
            },
            Some(&reporter),
            Some(&cancel),
        );

        assert!(matches!(res, Err(ColdShelfError::Cancelled)));
        assert!(cancel.load(Ordering::SeqCst));
        assert!(
            !out.join("cancel-game").exists(),
            "cancelled archive staging dir should be removed cleanly"
        );
    }

    #[test]
    fn incompressible_cak_selects_negative_fast_level_and_round_trips() {
        let tmp = tempdir().unwrap();
        let game_dir = tmp.path().join("CakGame");
        fs::create_dir_all(&game_dir).unwrap();

        let mut data = vec![0u8; 1024 * 1024];
        let mut seed: u64 = 0xCAFE_BABE_DEAD_BEEF;
        for b in &mut data {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            *b = seed as u8;
        }
        fs::write(game_dir.join("bakedfile01.cak"), &data).unwrap();

        let game = GameEntry {
            title: "Cak Game".to_owned(),
            store: StoreKind::Manual,
            store_app_id: "cak-game".to_owned(),
            build_version: "1.0".to_owned(),
            install_path: game_dir.clone(),
            install_dir_name: "CakGame".to_owned(),
            executable_rel_path: None,
            size_bytes: data.len() as u64,
            platform: Platform::current(),
        };

        let out = tmp.path().join("Out");
        let pack_res = pack_archive(
            &game,
            &ArchiveJobOptions {
                source_dir: game_dir,
                output_dir: out.clone(),
                media_preset: MediaPreset::SingleDrive,
                custom_volume_bytes: None,
                max_chunk_bytes: None,
                compression_level: 6,
                emit_iso: false,
                parity_redundancy_pct: None,
                extra_files: Vec::new(),
                extra_notes: Default::default(),
            },
            None,
            None,
        )
        .unwrap();

        assert_eq!(pack_res.manifest.archive.compression_level, -3);

        let verify_res = crate::restore::verify_archive(
            &pack_res.output_paths[0],
            &crate::restore::SiblingOnlyVolumeProvider,
            None,
            None,
        )
        .unwrap();
        assert!(verify_res.stream_blake3_valid);
        assert_eq!(verify_res.verified_files, 1);

        let restore_dest = tmp.path().join("Restored");
        let restore_res = crate::restore::restore_archive(
            &crate::restore::RestoreJobOptions {
                volume_one_path: pack_res.output_paths[0].clone(),
                destination_dir: restore_dest.clone(),
                verify_extracted_files: true,
                register_with_store: false,
                recovery_strategy: crate::restore::RestoreRecoveryStrategy::BackupAndRollback,
            },
            &crate::restore::SiblingOnlyVolumeProvider,
            None,
            None,
        )
        .unwrap();
        assert_eq!(restore_res.restored_files, 1);
        assert_eq!(fs::read(restore_dest.join("bakedfile01.cak")).unwrap(), data);
    }

    #[test]
    fn async_writer_handles_multi_chunk_multi_volume_and_parity_round_trip() {
        let tmp = tempdir().unwrap();
        let game_dir = tmp.path().join("AsyncMultiVol");
        fs::create_dir_all(&game_dir).unwrap();

        // ~10 MiB incompressible data so 4 MiB async blocks and 3 MiB chunk/volume limits split cleanly.
        let mut data = vec![0u8; 10 * 1024 * 1024];
        let mut seed: u64 = 0x1357_9BDF_2468_ACE0;
        for b in &mut data {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            *b = seed as u8;
        }
        fs::write(game_dir.join("blob.bin"), &data).unwrap();

        let game = GameEntry {
            title: "Async MultiVol".to_owned(),
            store: StoreKind::Manual,
            store_app_id: "async-multivol".to_owned(),
            build_version: "1.0".to_owned(),
            install_path: game_dir.clone(),
            install_dir_name: "AsyncMultiVol".to_owned(),
            executable_rel_path: None,
            size_bytes: data.len() as u64,
            platform: Platform::current(),
        };

        let out = tmp.path().join("Out");
        let pack_res = pack_archive(
            &game,
            &ArchiveJobOptions {
                source_dir: game_dir,
                output_dir: out.clone(),
                media_preset: MediaPreset::Custom,
                custom_volume_bytes: Some(4 * 1024 * 1024),
                max_chunk_bytes: Some(2 * 1024 * 1024),
                compression_level: 1,
                emit_iso: false,
                parity_redundancy_pct: Some(10),
                extra_files: Vec::new(),
                extra_notes: Default::default(),
            },
            None,
            None,
        )
        .unwrap();

        assert!(pack_res.volume_count >= 2);
        for vol_dir in &pack_res.output_paths {
            let health = crate::parity::scan_shelf_health(vol_dir).unwrap();
            assert_eq!(health.status, crate::parity::ShelfHealthStatus::Healthy);
        }

        let restore_dest = tmp.path().join("Restored");
        let restore_res = crate::restore::restore_archive(
            &crate::restore::RestoreJobOptions {
                volume_one_path: pack_res.output_paths[0].clone(),
                destination_dir: restore_dest.clone(),
                verify_extracted_files: true,
                register_with_store: false,
                recovery_strategy: crate::restore::RestoreRecoveryStrategy::BackupAndRollback,
            },
            &crate::restore::SiblingOnlyVolumeProvider,
            None,
            None,
        )
        .unwrap();
        assert_eq!(restore_res.restored_files, 1);
        assert_eq!(fs::read(restore_dest.join("blob.bin")).unwrap(), data);
    }

    #[test]
    fn async_writer_propagates_writer_thread_io_errors() {
        let tmp = tempdir().unwrap();
        // Make base_dir/vol_001/payload a regular file? No, constructor creates vol_001/payload.
        // Instead place a file where vol_002/payload would be created when volume_budget is exceeded.
        let base_dir = tmp.path().join("WriterErr");
        fs::create_dir_all(&base_dir).unwrap();
        fs::write(base_dir.join("vol_002"), b"blocking-file").unwrap();

        let mut writer =
            ChunkedVolumeWriter::new(base_dir, 64 * 1024, 64 * 1024, None).unwrap();
        let payload = vec![0xABu8; 128 * 1024];
        let mut saw_err = writer.write_all(&payload).is_err();
        if !saw_err {
            saw_err = writer.finish().is_err();
        }
        assert!(saw_err, "writer thread directory/open error must surface");
    }

    #[test]
    fn pack_archive_avoids_double_nested_slug_when_output_dir_ends_in_slug() {
        let tmp = tempdir().unwrap();
        let src = tmp.path().join("GameSrc");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("data.bin"), b"0123456789").unwrap();

        let out = tmp.path().join("ColdShelf").join("nested-avoid-test");
        let game = GameEntry {
            title: "Nested Avoid Test".to_owned(),
            store: StoreKind::Manual,
            store_app_id: "na-1".to_owned(),
            build_version: "1.0".to_owned(),
            install_path: src.clone(),
            install_dir_name: "GameSrc".to_owned(),
            executable_rel_path: None,
            size_bytes: 10,
            platform: Platform::current(),
        };

        let res = pack_archive(
            &game,
            &ArchiveJobOptions {
                source_dir: src,
                output_dir: out.clone(),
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

        assert_eq!(res.output_paths, vec![out.clone()]);
        assert!(out.join("coldshelf.toml").is_file());
        assert!(!out.join("nested-avoid-test").exists());
    }

    #[test]
    fn pack_rejects_source_overlap_and_preserves_existing_destination() {
        let tmp = tempdir().unwrap();
        let source = tmp.path().join("game");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("game.bin"), b"game").unwrap();
        let game = GameEntry {
            title: "Test Game".to_owned(),
            store: StoreKind::Manual,
            store_app_id: "test".to_owned(),
            build_version: "1".to_owned(),
            install_path: source.clone(),
            install_dir_name: "game".to_owned(),
            executable_rel_path: None,
            size_bytes: 4,
            platform: Platform::current(),
        };
        let mut options = ArchiveJobOptions {
            source_dir: source.clone(),
            output_dir: source.join("archive"),
            media_preset: MediaPreset::SingleDrive,
            custom_volume_bytes: None,
            max_chunk_bytes: None,
            compression_level: 1,
            emit_iso: false,
            parity_redundancy_pct: None,
            extra_files: Vec::new(),
            extra_notes: Default::default(),
        };
        assert!(pack_archive(&game, &options, None, None).is_err());
        assert!(!options.output_dir.exists());

        options.output_dir = tmp.path().join("archives");
        let occupied = options.output_dir.join("test-game");
        fs::create_dir_all(&occupied).unwrap();
        fs::write(occupied.join("personal.txt"), b"keep").unwrap();
        assert!(pack_archive(&game, &options, None, None).is_err());
        assert_eq!(fs::read(occupied.join("personal.txt")).unwrap(), b"keep");
    }

    #[test]
    fn suggest_archive_output_dir_separates_stores_and_resolves_collisions() {
        let tmp = tempdir().unwrap();
        let mount = tmp.path().join("DriveE");
        fs::create_dir_all(&mount).unwrap();

        // Legacy store-less folder on disk must NOT block store-grouped paths.
        let legacy = mount.join("ColdShelf").join("10-second-ninja-x");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("coldshelf.toml"), b"legacy").unwrap();

        let steam_first = suggest_archive_output_dir(
            &mount,
            StoreKind::Steam,
            "10 Second Ninja X",
            "435790",
            true,
        );
        assert_eq!(
            steam_first,
            mount.join("ColdShelf").join("steam").join("10-second-ninja-x")
        );

        let amazon_first = suggest_archive_output_dir(
            &mount,
            StoreKind::Amazon,
            "10 Second Ninja X",
            "amzn1.adg.product.a8748d85-1234-5678-9abc-def012345678",
            true,
        );
        assert_eq!(
            amazon_first,
            mount.join("ColdShelf").join("amazon").join("10-second-ninja-x")
        );

        // Occupy Steam primary folder -> short numeric ID suffix is appended.
        fs::create_dir_all(&steam_first).unwrap();
        fs::write(steam_first.join("coldshelf.toml"), b"occupied").unwrap();
        let steam_second = suggest_archive_output_dir(
            &mount,
            StoreKind::Steam,
            "10 Second Ninja X",
            "435790",
            true,
        );
        assert_eq!(
            steam_second,
            mount
                .join("ColdShelf")
                .join("steam")
                .join("10-second-ninja-x-435790")
        );

        // Occupy Steam ID-suffixed folder too -> counter fallback -2 is appended.
        fs::create_dir_all(&steam_second).unwrap();
        fs::write(steam_second.join("coldshelf.toml"), b"occupied-2").unwrap();
        let steam_third = suggest_archive_output_dir(
            &mount,
            StoreKind::Steam,
            "10 Second Ninja X",
            "435790",
            true,
        );
        assert_eq!(
            steam_third,
            mount
                .join("ColdShelf")
                .join("steam")
                .join("10-second-ninja-x-435790-2")
        );

        // Occupy Amazon primary folder -> long Amazon ID is shortened to 8 hex chars.
        fs::create_dir_all(&amazon_first).unwrap();
        fs::write(amazon_first.join("coldshelf.toml"), b"occupied-amazon").unwrap();
        let amazon_second = suggest_archive_output_dir(
            &mount,
            StoreKind::Amazon,
            "10 Second Ninja X",
            "amzn1.adg.product.a8748d85-1234-5678-9abc-def012345678",
            true,
        );
        let amazon_name = amazon_second.file_name().unwrap().to_str().unwrap();
        let suffix = amazon_name.strip_prefix("10-second-ninja-x-").unwrap();
        assert_eq!(suffix.len(), 8);
        assert!(suffix.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));

        // Existing empty directory is safe to reuse directly.
        let gog_empty = mount.join("ColdShelf").join("gog").join("10-second-ninja-x");
        fs::create_dir_all(&gog_empty).unwrap();
        assert_eq!(
            suggest_archive_output_dir(&mount, StoreKind::Gog, "10 Second Ninja X", "12345", true),
            gog_empty
        );

        // Registered local folder mode places `<store>/<slug>` directly inside the folder.
        let local_folder = tmp.path().join("NextcloudGames");
        assert_eq!(
            suggest_archive_output_dir(
                &local_folder,
                StoreKind::Steam,
                "10 Second Ninja X",
                "435790",
                false
            ),
            local_folder.join("steam").join("10-second-ninja-x")
        );
    }

    #[test]
    fn pack_archive_avoids_double_nested_slug_when_output_dir_has_collision_suffix() {
        let tmp = tempdir().unwrap();
        let src = tmp.path().join("GameSrc");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("data.bin"), b"0123456789").unwrap();

        let out = tmp
            .path()
            .join("ColdShelf")
            .join("steam")
            .join("nested-avoid-test-435790");
        let game = GameEntry {
            title: "Nested Avoid Test".to_owned(),
            store: StoreKind::Steam,
            store_app_id: "435790".to_owned(),
            build_version: "1.0".to_owned(),
            install_path: src.clone(),
            install_dir_name: "GameSrc".to_owned(),
            executable_rel_path: None,
            size_bytes: 10,
            platform: Platform::current(),
        };

        let res = pack_archive(
            &game,
            &ArchiveJobOptions {
                source_dir: src,
                output_dir: out.clone(),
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

        assert_eq!(res.output_paths, vec![out.clone()]);
        assert!(out.join("coldshelf.toml").is_file());
        assert!(!out.join("nested-avoid-test").exists());
    }
}
