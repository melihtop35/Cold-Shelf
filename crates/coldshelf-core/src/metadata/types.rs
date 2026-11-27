//! Shared DTOs, string normalization, and URL/text utilities for `coldshelf-core::metadata`.

use crate::model::{CoverAspect, MediaAssetOption, StoreKind};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const EDITION_SUFFIXES: &[&str] = &[
    "game of the year edition",
    "definitive edition",
    "complete edition",
    "ultimate edition",
    "enhanced edition",
    "extended edition",
    "standard edition",
    "deluxe edition",
    "collector's edition",
    "collectors edition",
    "director's cut",
    "directors cut",
    "anniversary edition",
    "special edition",
    "windows edition",
    "pc edition",
    "amazon prime",
    "prime gaming",
    "twitch prime",
    "remastered",
    "goty edition",
    "goty",
];

/// Input parameters required to resolve rich metadata and artwork for any game.
#[derive(Debug, Clone)]
pub struct MetadataResolveInput {
    pub title: String,
    pub store: StoreKind,
    pub store_app_id: String,
    pub install_path: Option<PathBuf>,
}

/// Parsed fields from Steam's public `store/api/appdetails` JSON endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamAppDetails {
    pub title: Option<String>,
    pub description: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub release_year: Option<String>,
    pub genres: Vec<String>,
    pub header_image: Option<String>,
    pub capsule_image: Option<String>,
    pub background_raw: Option<String>,
    pub background: Option<String>,
    pub screenshots: Vec<String>,
    pub movie_thumbnails: Vec<String>,
}

/// Parsed match from GOG's public `catalog.gog.com/v1/catalog` JSON endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GogCatalogMatch {
    pub id: String,
    pub title: String,
    pub cover_vertical: Option<String>,
    pub cover_horizontal: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub release_year: Option<String>,
    pub genres: Vec<String>,
}

/// Local artwork files fetched or resolved for a game title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ArtworkBundle {
    pub game_title: String,
    pub source: String,
    pub cover_path: Option<PathBuf>,
    pub grid_path: Option<PathBuf>,
    pub hero_path: Option<PathBuf>,
    pub logo_path: Option<PathBuf>,
    pub notes: Vec<String>,
}

/// Amazon Games local `ProductDetails.sqlite` extracted artwork & description metadata.
#[derive(Debug, Clone, Default)]
pub struct AmazonLocalMeta {
    pub title: Option<String>,
    pub description: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub cover_url: Option<String>,
    pub hero_url: Option<String>,
    pub icon_url: Option<String>,
    pub extra_assets: Vec<MediaAssetOption>,
}

pub(crate) struct DownloadedCoverCandidate {
    pub bytes: Vec<u8>,
    pub ext: &'static str,
    pub dims: Option<(u32, u32)>,
    pub aspect: Option<CoverAspect>,
}

impl DownloadedCoverCandidate {
    pub fn write_to(&self, dest_dir: &Path, base_name: &str) -> Option<PathBuf> {
        let dest = dest_dir.join(format!("{base_name}.{}", self.ext));
        fs::write(&dest, &self.bytes).ok()?;
        Some(dest)
    }
}

pub(crate) struct PluggableSteamGridAssets {
    pub cover_path: Option<PathBuf>,
    pub hero_path: Option<PathBuf>,
    pub logo_path: Option<PathBuf>,
}

/// Computes the canonical metadata key (`{store}:{store_app_id}`) matching `vault_planner::game_key`.
pub fn metadata_game_key(store: StoreKind, store_app_id: &str) -> String {
    format!("{}:{store_app_id}", store.as_str())
}

pub(crate) fn sanitize_cache_dir_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "game".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub(crate) fn percent_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(*byte as char);
        } else if *byte == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

fn strip_delimited_segments(input: &str, open: char, close: char) -> String {
    let mut out = String::with_capacity(input.len());
    let mut depth = 0usize;
    for ch in input.chars() {
        if ch == open {
            depth += 1;
        } else if ch == close && depth > 0 {
            depth -= 1;
        } else if depth == 0 {
            out.push(ch);
        }
    }
    out
}

/// Strips trademark symbols, parenthetical tags, and edition suffixes for accurate store search.
pub fn normalize_title_for_search(title: &str) -> String {
    let mut s = title.replace(['™', '®', '©'], " ");
    s = strip_delimited_segments(&s, '(', ')');
    s = strip_delimited_segments(&s, '[', ']');

    let mut cleaned = s.split_whitespace().collect::<Vec<_>>().join(" ");

    loop {
        let lower = cleaned.to_ascii_lowercase();
        let mut trimmed_any = false;
        for suffix in EDITION_SUFFIXES {
            if lower.ends_with(suffix) {
                let cut_at = cleaned.len().saturating_sub(suffix.len());
                cleaned = cleaned[..cut_at]
                    .trim_end_matches(|c: char| {
                        c.is_whitespace() || matches!(c, ':' | '-' | '–' | '—')
                    })
                    .to_owned();
                trimmed_any = true;
                break;
            }
        }
        if !trimmed_any {
            break;
        }
    }

    cleaned
        .trim_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '-' | '–' | '—'))
        .to_owned()
}

pub(crate) fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn extract_year_from_date(raw: &str) -> Option<String> {
    for win in raw.as_bytes().windows(4) {
        if win.iter().all(|b| b.is_ascii_digit()) {
            let year_str = std::str::from_utf8(win).ok()?;
            if let Ok(year) = year_str.parse::<u16>() {
                if (1970..=2099).contains(&year) {
                    return Some(year_str.to_owned());
                }
            }
        }
    }
    None
}

pub(crate) fn normalize_url(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    if t.starts_with("//") {
        Some(format!("https:{t}"))
    } else if t.starts_with("http://") || t.starts_with("https://") {
        Some(t.to_owned())
    } else {
        None
    }
}
