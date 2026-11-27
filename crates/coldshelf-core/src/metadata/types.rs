//! Shared DTOs, string normalization, and URL/text utilities for `coldshelf-core::metadata`.

use crate::model::{CoverAspect, MediaAssetOption, StoreKind};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const EDITION_SUFFIXES: &[&str] = &[
    "digital deluxe edition",
    "game of the year edition",
    "definitive edition",
    "legendary edition",
    "complete edition",
    "ultimate edition",
    "enhanced edition",
    "extended edition",
    "standard edition",
    "platinum edition",
    "premium edition",
    "reloaded edition",
    "deluxe edition",
    "digital edition",
    "collector's edition",
    "collectors edition",
    "director's cut",
    "directors cut",
    "anniversary edition",
    "special edition",
    "launch edition",
    "year one edition",
    "windows edition",
    "pc edition",
    "amazon prime",
    "prime gaming",
    "twitch prime",
    "complete pack",
    "remastered",
    "remaster",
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

/// Folds common Unicode Latin diacritics and smart punctuation into clean ASCII equivalents.
pub fn fold_unicode_to_ascii(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '™' | '®' | '©' => out.push(' '),
            '’' | '‘' | '‛' | '`' | '´' => out.push('\''),
            '“' | '”' | '„' => out.push('"'),
            '–' | '—' | '−' => out.push('-'),
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' | 'ă' | 'ą' => out.push('a'),
            'Á' | 'À' | 'Â' | 'Ä' | 'Ã' | 'Å' | 'Ā' | 'Ă' | 'Ą' => out.push('A'),
            'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => out.push('e'),
            'É' | 'È' | 'Ê' | 'Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => out.push('E'),
            'í' | 'ì' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => out.push('i'),
            'Í' | 'Ì' | 'Î' | 'Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' => out.push('I'),
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'ō' | 'ŏ' | 'ő' => out.push('o'),
            'Ó' | 'Ò' | 'Ô' | 'Ö' | 'Õ' | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' => out.push('O'),
            'ú' | 'ù' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => out.push('u'),
            'Ú' | 'Ù' | 'Û' | 'Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' => out.push('U'),
            'ñ' | 'ń' | 'ņ' | 'ň' => out.push('n'),
            'Ñ' | 'Ń' | 'Ņ' | 'Ň' => out.push('N'),
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => out.push('c'),
            'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' => out.push('C'),
            'ş' | 'ś' | 'ŝ' | 'š' => out.push('s'),
            'Ş' | 'Ś' | 'Ŝ' | 'Š' => out.push('S'),
            'ğ' | 'ĝ' | 'ġ' | 'ģ' => out.push('g'),
            'Ğ' | 'Ĝ' | 'Ġ' | 'Ģ' => out.push('G'),
            'ž' | 'ź' | 'ż' => out.push('z'),
            'Ž' | 'Ź' | 'Ż' => out.push('Z'),
            'ý' | 'ÿ' | 'ŷ' => out.push('y'),
            'Ý' | 'Ÿ' | 'Ŷ' => out.push('Y'),
            'æ' => out.push_str("ae"),
            'Æ' => out.push_str("AE"),
            'œ' => out.push_str("oe"),
            'Œ' => out.push_str("OE"),
            'ß' => out.push_str("ss"),
            other => out.push(other),
        }
    }
    out
}

/// Strips trademark symbols, parenthetical tags, and edition suffixes for accurate store search.
pub fn normalize_title_for_search(title: &str) -> String {
    let mut s = fold_unicode_to_ascii(title);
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

fn roman_token_to_arabic(tok: &str, idx: usize, len: usize, prev: Option<&str>) -> Option<&'static str> {
    match tok.to_ascii_lowercase().as_str() {
        "ii" => Some("2"),
        "iii" => Some("3"),
        "iv" => Some("4"),
        "v" => Some("5"),
        "vi" => Some("6"),
        "vii" => Some("7"),
        "viii" => Some("8"),
        "ix" => Some("9"),
        "x" => Some("10"),
        "xi" => Some("11"),
        "xii" => Some("12"),
        "xiii" => Some("13"),
        "xiv" => Some("14"),
        "xv" => Some("15"),
        "xvi" => Some("16"),
        "xvii" => Some("17"),
        "xviii" => Some("18"),
        "xix" => Some("19"),
        "xx" => Some("20"),
        "i" => {
            let is_trailing = idx > 0 && idx + 1 == len;
            let after_part = prev.is_some_and(|p| {
                matches!(
                    p.to_ascii_lowercase().as_str(),
                    "part" | "episode" | "chapter" | "act" | "vol" | "volume"
                )
            });
            if is_trailing || after_part {
                Some("1")
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Generates up to 3 generic, deduplicated search query variants (normalized, Roman->Arabic, base prefix).
pub fn generate_search_queries(raw_title: &str) -> Vec<String> {
    let mut queries: Vec<String> = Vec::new();
    let mut push_unique = |cand: String| {
        let trimmed = cand.trim();
        if trimmed.is_empty() {
            return;
        }
        let key = trimmed.to_ascii_lowercase();
        if !queries.iter().any(|q| q.to_ascii_lowercase() == key) {
            queries.push(trimmed.to_owned());
        }
    };

    let primary = normalize_title_for_search(raw_title);
    let base = if primary.is_empty() {
        fold_unicode_to_ascii(raw_title).trim().to_owned()
    } else {
        primary
    };
    if base.is_empty() {
        return queries;
    }
    push_unique(base.clone());

    // Variant 2: Replace standalone Roman numerals (II..XX) with Arabic digits
    let words: Vec<&str> = base.split_whitespace().collect();
    if !words.is_empty() {
        let mut changed = false;
        let mut converted = Vec::with_capacity(words.len());
        for (idx, w) in words.iter().enumerate() {
            let stripped = w.trim_end_matches(|c: char| matches!(c, ':' | ',' | '.' | '!'));
            let trailing = &w[stripped.len()..];
            let prev = idx.checked_sub(1).and_then(|p| words.get(p).copied());
            if let Some(num) = roman_token_to_arabic(stripped, idx, words.len(), prev) {
                converted.push(format!("{num}{trailing}"));
                changed = true;
            } else {
                converted.push((*w).to_owned());
            }
        }
        if changed {
            push_unique(converted.join(" "));
        }
    }

    // Variant 3: Base title before ':' or ' - ' when the prefix has >= 2 alphanumeric tokens
    for sep in [":", " - "] {
        if let Some((prefix, _)) = base.split_once(sep) {
            let p_clean = prefix.trim();
            let token_count = p_clean
                .split_whitespace()
                .filter(|t| t.chars().any(|c| c.is_ascii_alphanumeric()))
                .count();
            if token_count >= 2 {
                push_unique(p_clean.to_owned());
                break;
            }
        }
    }

    queries.truncate(3);
    queries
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
