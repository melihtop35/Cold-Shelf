//! Volume sources (directory or ISO 9660), sibling discovery, path sanitization, and extras readers.

use crate::archive::detect_mime_type;
use crate::error::{ColdShelfError, Result};
use crate::iso::reader::IsoImage;
use crate::manifest::ArchiveManifest;
use crate::model::ExtraFileEntry;
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Component, Path, PathBuf};

const MAX_EXTRA_PREVIEW_BYTES: usize = 16 * 1024 * 1024;
const CHUNK_READ_BUFFER_BYTES: usize = 4 * 1024 * 1024;
const BASE64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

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
        let meta = match fs::metadata(path) {
            Ok(meta) => meta,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(ColdShelfError::VolumeNotFound(path.display().to_string()));
            }
            Err(err) => return Err(err.into()),
        };
        if meta.is_file() {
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
        if meta.is_dir() {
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

    pub fn open_reader(&self, rel_path: &str) -> Result<Box<dyn Read + Send>> {
        let normalized = sanitize_rel_str(rel_path)?;
        match self {
            Self::Directory(dir) => Ok(Box::new(BufReader::with_capacity(
                CHUNK_READ_BUFFER_BYTES,
                File::open(dir.join(&normalized))?,
            ))),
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

#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VolumeDiscoveryIssue {
    pub index: u32,
    pub path: PathBuf,
    pub message: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VolumeDiscoveryReport {
    pub archive_id: String,
    pub total: u32,
    pub not_discovered: Vec<u32>,
    pub issues: Vec<VolumeDiscoveryIssue>,
}

/// Checks conventional sibling locations only, without verifying archive data.
pub fn discover_sibling_volumes(path: &Path) -> Result<VolumeDiscoveryReport> {
    let first = inspect_volume(path)?;
    if first.volume.index != 1 || first.volume.total == 0 || first.volume.total > 10_000 {
        return Err(crate::error::ColdShelfError::InvalidInput(
            "Expected volume 1 with a valid volume count (maximum 10000)".into(),
        ));
    }
    let parent = path.parent().ok_or_else(|| crate::error::ColdShelfError::InvalidPath("Archive path has no parent".into()))?;
    let mut report = VolumeDiscoveryReport {
        archive_id: first.archive_id.clone(),
        total: first.volume.total,
        not_discovered: Vec::new(),
        issues: Vec::new(),
    };
    for index in 2..=first.volume.total {
        let mut found = false;
        for candidate in [
            parent.join(format!("Disk{index}.iso")),
            parent.join(format!("vol_{index:03}")),
            parent.join(format!("Volume{index}")),
        ] {
            match candidate.try_exists() {
                Ok(false) => continue,
                Err(error) => {
                    report.issues.push(VolumeDiscoveryIssue { index, path: candidate, message: error.to_string() });
                    continue;
                }
                Ok(true) => {}
            }
            match inspect_volume(&candidate) {
                Ok(manifest) if manifest.archive_id == first.archive_id
                    && manifest.volume.index == index && manifest.volume.total == first.volume.total => {
                    found = true;
                }
                Ok(_) => report.issues.push(VolumeDiscoveryIssue {
                    index, path: candidate, message: "Archive ID, volume index or volume count does not match".into(),
                }),
                Err(error) => report.issues.push(VolumeDiscoveryIssue { index, path: candidate, message: error.to_string() }),
            }
        }
        if !found { report.not_discovered.push(index); }
    }
    Ok(report)
}

pub(crate) fn sanitize_rel_str(rel: &str) -> Result<String> {
    let trimmed = rel.trim().trim_start_matches("./").trim_start_matches('/');
    let mut parts = Vec::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(s) => {
                let text = s.to_str().ok_or_else(|| {
                    ColdShelfError::InvalidPath("non-UTF8 relative path".to_owned())
                })?;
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

pub(crate) fn resolve_volume_source(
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

/// Decodes a standard base64 string (optionally stripping a `data:...;base64,` prefix).
pub fn decode_base64(input: &str) -> Result<Vec<u8>> {
    let raw = input
        .trim()
        .split_once(";base64,")
        .map(|(_, b)| b)
        .unwrap_or(input.trim());

    let mut clean = Vec::with_capacity(raw.len());
    for b in raw.bytes() {
        if !b.is_ascii_whitespace() {
            clean.push(b);
        }
    }
    if clean.len() % 4 != 0 {
        return Err(ColdShelfError::InvalidPath(
            "Invalid base64 payload length".to_owned(),
        ));
    }

    let val_of = |c: u8| -> Result<u8> {
        match c {
            b'A'..=b'Z' => Ok(c - b'A'),
            b'a'..=b'z' => Ok(c - b'a' + 26),
            b'0'..=b'9' => Ok(c - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(ColdShelfError::InvalidPath(
                "Invalid base64 character".to_owned(),
            )),
        }
    };

    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for quad in clean.as_chunks::<4>().0 {
        let a = val_of(quad[0])?;
        let b = val_of(quad[1])?;
        let c = if quad[2] == b'=' { 0 } else { val_of(quad[2])? };
        let d = if quad[3] == b'=' { 0 } else { val_of(quad[3])? };
        let triple =
            ((a as u32) << 18) | ((b as u32) << 12) | ((c as u32) << 6) | (d as u32);
        out.push(((triple >> 16) & 0xFF) as u8);
        if quad[2] != b'=' {
            out.push(((triple >> 8) & 0xFF) as u8);
        }
        if quad[3] != b'=' {
            out.push((triple & 0xFF) as u8);
        }
    }
    Ok(out)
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
                            note: None,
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
                        note: None,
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
pub fn read_archive_extra_bytes(
    volume_one_path: &Path,
    relative_path: &str,
) -> Result<(String, Vec<u8>)> {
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
