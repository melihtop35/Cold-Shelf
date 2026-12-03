//! Artwork HTTP downloading, image dimension/aspect inspection, disk caching, and archive embedding.

use super::types::{sanitize_cache_dir_name, ArtworkBundle, DownloadedCoverCandidate};
use crate::error::{ColdShelfError, Result};
use crate::model::{CoverAspect, GameRichMetadata, MediaAssetOption};
use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(crate) fn existing_valid_path(path: Option<&PathBuf>) -> Option<PathBuf> {
    path.filter(|p| p.is_file()).cloned()
}

pub(crate) fn build_http_client(timeout_secs: u64) -> Option<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(format!("ColdShelf/{}", crate::CORE_VERSION))
        .build()
        .ok()
}

fn extension_from_url(url: &str, default_ext: &str) -> &'static str {
    let path_part = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    if path_part.ends_with(".jpg") || path_part.ends_with(".jpeg") {
        "jpg"
    } else if path_part.ends_with(".png") {
        "png"
    } else if path_part.ends_with(".webp") {
        "webp"
    } else if default_ext == "png" {
        "png"
    } else {
        "jpg"
    }
}

/// Lightweight header-only image dimension decoding from memory bytes.
pub fn inspect_image_dimensions_bytes(bytes: &[u8]) -> Option<(u32, u32)> {
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let (w, h) = reader.into_dimensions().ok()?;
    if w > 0 && h > 0 {
        Some((w, h))
    } else {
        None
    }
}

/// Lightweight header-only image dimension decoding from a cached file path.
pub fn inspect_image_dimensions_path(path: &Path) -> Option<(u32, u32)> {
    let reader = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let (w, h) = reader.into_dimensions().ok()?;
    if w > 0 && h > 0 {
        Some((w, h))
    } else {
        None
    }
}

/// Classifies an image's dimensions into `Portrait`, `Square`, or `Landscape`.
pub fn classify_cover_aspect(width: u32, height: u32) -> CoverAspect {
    if width == 0 || height == 0 {
        return CoverAspect::Portrait;
    }
    let ratio = (width as f64) / (height as f64);
    if height > width && ratio <= 0.88 {
        CoverAspect::Portrait
    } else if ratio <= 1.15 {
        if height > width {
            CoverAspect::Portrait
        } else {
            CoverAspect::Square
        }
    } else {
        CoverAspect::Landscape
    }
}

/// Returns `true` when dimensions represent a genuine vertical box-art poster (`height > width`, `0.50..=0.88`).
pub fn is_preferred_portrait(width: u32, height: u32) -> bool {
    if width == 0 || height == 0 || height <= width {
        return false;
    }
    let ratio = (width as f64) / (height as f64);
    (0.50..=0.88).contains(&ratio)
}

pub(crate) fn fetch_cover_candidate(
    client: &reqwest::blocking::Client,
    url: &str,
    default_ext: &str,
) -> Option<DownloadedCoverCandidate> {
    let resp = client.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().ok()?;
    if bytes.len() < 512 {
        return None;
    }
    let dims = inspect_image_dimensions_bytes(&bytes);
    let aspect = dims.map(|(w, h)| classify_cover_aspect(w, h));
    let ext = extension_from_url(url, default_ext);
    Some(DownloadedCoverCandidate {
        bytes: bytes.to_vec(),
        ext,
        dims,
        aspect,
        source_url: Some(trimmed_url(url)),
    })
}

fn trimmed_url(url: &str) -> String {
    url.trim().to_owned()
}

/// Persists the originating remote HTTP(S) URL for a cached artwork file in `<dir>/.source_urls.json`.
pub fn record_cached_artwork_url(saved_path: &Path, url: &str) {
    let trimmed = url.trim();
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return;
    }
    let Some(parent) = saved_path.parent() else {
        return;
    };
    let Some(file_name) = saved_path.file_name().and_then(|s| s.to_str()) else {
        return;
    };
    let index_path = parent.join(".source_urls.json");
    let mut map: BTreeMap<String, String> = fs::read_to_string(&index_path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    if map.get(file_name).map(String::as_str) == Some(trimmed) {
        return;
    }
    map.insert(file_name.to_owned(), trimmed.to_owned());
    if let Ok(json) = serde_json::to_string_pretty(&map) {
        let _ = fs::write(&index_path, json);
    }
}

/// Looks up the originating remote HTTP(S) URL recorded for a cached artwork file.
pub fn lookup_cached_artwork_url(path: &Path) -> Option<String> {
    let parent = path.parent()?;
    let file_name = path.file_name()?.to_str()?;
    let index_path = parent.join(".source_urls.json");
    let raw = fs::read_to_string(index_path).ok()?;
    let map: BTreeMap<String, String> = serde_json::from_str(&raw).ok()?;
    let url = map.get(file_name)?.trim().to_owned();
    (url.starts_with("http://") || url.starts_with("https://")).then_some(url)
}

pub(crate) fn download_image_if_valid(
    client: &reqwest::blocking::Client,
    url: &str,
    dest_dir: &Path,
    base_name: &str,
    default_ext: &str,
) -> Option<PathBuf> {
    let cand = fetch_cover_candidate(client, url, default_ext)?;
    cand.write_to(dest_dir, base_name)
}

pub(crate) fn update_cover_aspect_from_path(meta: &mut GameRichMetadata) {
    if let Some(ref p) = meta.cover_path {
        if let Some((w, h)) = inspect_image_dimensions_path(p) {
            meta.cover_width = Some(w);
            meta.cover_height = Some(h);
            meta.cover_aspect = Some(classify_cover_aspect(w, h));
        }
    }
}

pub(crate) fn try_set_cover_from_candidate(
    meta: &mut GameRichMetadata,
    cand: DownloadedCoverCandidate,
    asset_dir: &Path,
    banner_fallback: &mut Option<DownloadedCoverCandidate>,
    overwrite_portrait: bool,
) -> bool {
    let is_portrait = cand
        .dims
        .map(|(w, h)| is_preferred_portrait(w, h))
        .unwrap_or(cand.aspect == Some(CoverAspect::Portrait));

    if is_portrait {
        if overwrite_portrait || meta.cover_aspect != Some(CoverAspect::Portrait) {
            if let Some(p) = cand.write_to(asset_dir, "cover") {
                meta.cover_path = Some(p);
                meta.cover_aspect = Some(CoverAspect::Portrait);
                meta.cover_width = cand.dims.map(|(w, _)| w);
                meta.cover_height = cand.dims.map(|(_, h)| h);
                return true;
            }
        }
    } else if banner_fallback.is_none() {
        *banner_fallback = Some(cand);
    }
    false
}

pub(crate) fn try_download_cover_urls(
    client: &reqwest::blocking::Client,
    urls: &[String],
    meta: &mut GameRichMetadata,
    asset_dir: &Path,
    banner_fallback: &mut Option<DownloadedCoverCandidate>,
    overwrite_portrait: bool,
) -> bool {
    for url in urls {
        if let Some(cand) = fetch_cover_candidate(client, url, "jpg") {
            if try_set_cover_from_candidate(
                meta,
                cand,
                asset_dir,
                banner_fallback,
                overwrite_portrait,
            ) {
                return true;
            }
        }
    }
    false
}

pub(crate) fn commit_banner_fallback_if_needed(
    meta: &mut GameRichMetadata,
    banner_fallback: Option<DownloadedCoverCandidate>,
    asset_dir: &Path,
) {
    if meta.cover_path.is_none() {
        if let Some(fb) = banner_fallback {
            if let Some(p) = fb.write_to(asset_dir, "cover") {
                meta.cover_path = Some(p);
                meta.cover_aspect = fb.aspect.or(Some(CoverAspect::Landscape));
                meta.cover_width = fb.dims.map(|(w, _)| w);
                meta.cover_height = fb.dims.map(|(_, h)| h);
            }
        }
    }
}

pub(crate) fn merge_gallery_asset(gallery: &mut Vec<MediaAssetOption>, asset: MediaAssetOption) {
    if gallery.len() >= 48 {
        return;
    }
    merge_gallery_asset_unlimited(gallery, asset);
}

pub(crate) fn merge_gallery_asset_unlimited(
    gallery: &mut Vec<MediaAssetOption>,
    asset: MediaAssetOption,
) {
    let norm_url = asset
        .url
        .as_deref()
        .map(|s| s.trim().trim_end_matches('/').to_ascii_lowercase());
    let norm_path = asset
        .local_path
        .as_ref()
        .map(|p| p.to_string_lossy().replace('\\', "/").to_ascii_lowercase());

    if norm_url.is_none() && norm_path.is_none() {
        return;
    }

    let dup = gallery.iter().any(|existing| {
        if let (Some(u1), Some(u2)) = (
            norm_url.as_deref(),
            existing
                .url
                .as_deref()
                .map(|s| s.trim().trim_end_matches('/').to_ascii_lowercase())
                .as_deref(),
        ) {
            if u1 == u2 {
                return true;
            }
        }
        if let (Some(p1), Some(p2)) = (
            norm_path.as_deref(),
            existing
                .local_path
                .as_ref()
                .map(|p| p.to_string_lossy().replace('\\', "/").to_ascii_lowercase())
                .as_deref(),
        ) {
            if p1 == p2 {
                return true;
            }
        }
        false
    });

    if !dup {
        gallery.push(asset);
    }
}

/// Downloads and validates a remote image URL into `<cache_root>/artwork_cache/<game_key>/`.
pub fn cache_remote_media_asset(
    game_key: &str,
    url: &str,
    slot_hint: &str,
    cache_root: &Path,
) -> Result<PathBuf> {
    let trimmed = url.trim();
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err(ColdShelfError::InvalidPath(
            "Remote artwork URL must start with http:// or https://".to_owned(),
        ));
    }
    let asset_dir = cache_root
        .join("artwork_cache")
        .join(sanitize_cache_dir_name(game_key));
    fs::create_dir_all(&asset_dir)?;

    let hash_hex = blake3::hash(trimmed.as_bytes()).to_hex().to_string();
    let short_hash = &hash_hex[..12];
    let safe_slot = sanitize_cache_dir_name(slot_hint);

    for ext in ["jpg", "png", "webp"] {
        let existing = asset_dir.join(format!("{safe_slot}_{short_hash}.{ext}"));
        if existing.is_file() {
            record_cached_artwork_url(&existing, trimmed);
            return Ok(existing);
        }
    }

    let client = build_http_client(20).ok_or_else(|| {
        ColdShelfError::InvalidPath("Failed to initialize HTTP client".to_owned())
    })?;
    let cand = fetch_cover_candidate(&client, trimmed, "jpg").ok_or_else(|| {
        ColdShelfError::InvalidPath(format!("Failed to download valid image from {trimmed}"))
    })?;
    if cand.dims.is_none() {
        return Err(ColdShelfError::InvalidPath(
            "Downloaded payload is not a supported image".to_owned(),
        ));
    }
    let stem = format!("{safe_slot}_{short_hash}");
    cand.write_to(&asset_dir, &stem).ok_or_else(|| {
        ColdShelfError::InvalidPath("Failed to write cached remote artwork".to_owned())
    })
}

/// Validates and saves a user-uploaded image buffer into `<cache_root>/artwork_cache/<game_key>/`.
pub fn save_uploaded_media_asset(
    game_key: &str,
    file_name: &str,
    bytes: &[u8],
    cache_root: &Path,
) -> Result<PathBuf> {
    const MAX_UPLOAD_BYTES: usize = 15 * 1024 * 1024;
    if bytes.is_empty() || bytes.len() > MAX_UPLOAD_BYTES {
        return Err(ColdShelfError::InvalidPath(
            "Uploaded image must be between 1 byte and 15 MiB".to_owned(),
        ));
    }
    if inspect_image_dimensions_bytes(bytes).is_none() {
        return Err(ColdShelfError::InvalidPath(
            "Uploaded file is not a valid PNG/JPG/WebP image".to_owned(),
        ));
    }
    let asset_dir = cache_root
        .join("artwork_cache")
        .join(sanitize_cache_dir_name(game_key));
    fs::create_dir_all(&asset_dir)?;

    let ext = Path::new(file_name)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif"))
        .map(|s| if s == "jpeg" { "jpg".to_owned() } else { s })
        .unwrap_or_else(|| {
            if bytes.starts_with(b"\x89PNG") {
                "png".to_owned()
            } else if bytes.starts_with(b"RIFF") {
                "webp".to_owned()
            } else {
                "jpg".to_owned()
            }
        });
    let hash_hex = blake3::hash(bytes).to_hex().to_string();
    let dest = asset_dir.join(format!("upload_{}.{ext}", &hash_hex[..12]));
    fs::write(&dest, bytes)?;
    Ok(dest)
}

/// Copies cached artwork assets into `<vol1_dir>/.coldshelf/artwork/` alongside `artwork.json`.
pub fn embed_artwork_into_archive(vol1_dir: &Path, bundle: &ArtworkBundle) -> Result<Vec<PathBuf>> {
    let artwork_dir = vol1_dir.join(".coldshelf").join("artwork");
    fs::create_dir_all(&artwork_dir)?;

    let mut copied = Vec::new();
    let candidates = [
        ("cover", &bundle.cover_path),
        ("grid", &bundle.grid_path),
        ("hero", &bundle.hero_path),
        ("logo", &bundle.logo_path),
    ];

    for (name, maybe_path) in candidates {
        if let Some(src) = maybe_path {
            if src.is_file() {
                let ext = src
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("bin");
                let dest = artwork_dir.join(format!("{name}.{ext}"));
                fs::copy(src, &dest)?;
                copied.push(dest);
            }
        }
    }

    let meta_path = artwork_dir.join("artwork.json");
    let meta_json = serde_json::to_string_pretty(bundle)?;
    fs::write(&meta_path, meta_json)?;
    copied.push(meta_path);

    Ok(copied)
}
