//! Title normalization, series/franchise clustering, and metadata-driven affinity matching.

use super::SizedGameCandidate;
use crate::advisor::{advise_media, MIN_OVERHEAD_MARGIN_BYTES};
use crate::model::{GameEntry, GameRichMetadata, ProgressReporter};
use std::collections::{BTreeMap, HashMap};

/// Purely generic release/edition words stripped when inferring title series prefixes.
const GENERIC_EDITION_TOKENS: &[&str] = &[
    "edition",
    "remastered",
    "definitive",
    "complete",
    "ultimate",
    "enhanced",
    "deluxe",
    "special",
    "anniversary",
    "collectors",
    "collector",
    "directors",
    "director",
    "cut",
    "goty",
    "hd",
    "year",
    "collection",
];

/// Standard sequel Roman numerals stripped cleanly at series boundaries.
const ROMAN_NUMERALS: &[&str] = &[
    "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x",
];

pub fn game_key(game: &GameEntry) -> String {
    format!("{:?}:{}", game.store, game.store_app_id).to_lowercase()
}

fn title_case_words(words: &[&str]) -> String {
    words
        .iter()
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => format!(
                    "{}{}",
                    first.to_ascii_uppercase(),
                    chars.as_str().to_ascii_lowercase()
                ),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn strip_delimited(input: &str, open: char, close: char) -> String {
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

/// Extracts generic `(series_key, display_label)` from optional store metadata or pure title structure.
pub fn extract_series_info(title: &str, metadata_franchise: Option<&str>) -> (String, String) {
    if let Some(franchise) = metadata_franchise {
        let trimmed = franchise.trim();
        if trimmed.len() >= 2 {
            return (trimmed.to_ascii_lowercase(), trimmed.to_owned());
        }
    }

    let without_marks = title.replace(['™', '®', '©'], "");
    let without_parens = strip_delimited(&without_marks, '(', ')');
    let without_brackets = strip_delimited(&without_parens, '[', ']');
    let normalized_seps = without_brackets
        .replace(['—', '–'], ":")
        .replace(" - ", ":");
    let primary = normalized_seps
        .split(':')
        .next()
        .unwrap_or(&normalized_seps)
        .trim();

    let mut words: Vec<String> = Vec::new();
    for raw_tok in primary.split_whitespace() {
        let alnum: String = raw_tok
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        let lower = alnum.to_ascii_lowercase();
        if lower.is_empty() {
            continue;
        }
        if GENERIC_EDITION_TOKENS.contains(&lower.as_str())
            || ROMAN_NUMERALS.contains(&lower.as_str())
            || lower.chars().all(|c| c.is_ascii_digit())
        {
            break;
        }
        words.push(alnum);
    }

    if words.is_empty() {
        let fallback_key: String = title
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || c.is_ascii_whitespace())
            .collect();
        let trimmed_key = fallback_key.split_whitespace().collect::<Vec<_>>().join(" ");
        let key = if trimmed_key.is_empty() {
            "collection".to_owned()
        } else {
            trimmed_key
        };
        return (key, title.trim().to_owned());
    }

    let word_refs: Vec<&str> = words.iter().map(String::as_str).collect();
    let display_label = title_case_words(&word_refs);
    let series_key = words
        .iter()
        .map(|w| w.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join(" ");

    (series_key, display_label)
}

fn find_shared_ci(a: &[String], b: &[String]) -> Option<String> {
    for lhs in a {
        let lhs_trim = lhs.trim();
        if lhs_trim.is_empty() {
            continue;
        }
        if b.iter()
            .any(|rhs| rhs.trim().eq_ignore_ascii_case(lhs_trim))
        {
            return Some(lhs_trim.to_owned());
        }
    }
    None
}

/// 3-Tier Data-Driven Affinity:
/// - Tier 0: Shared franchise / generic normalized series prefix
/// - Tier 1: Shared real metadata Developer or Publisher
/// - Tier 2: Shared primary Genre
pub(crate) fn affinity_match(
    anchor: &SizedGameCandidate,
    other: &SizedGameCandidate,
) -> Option<(u8, String)> {
    if anchor.series_key.len() >= 3 && other.series_key == anchor.series_key {
        return Some((0, anchor.series_label.clone()));
    }
    if let Some(dev) = find_shared_ci(&anchor.developers, &other.developers) {
        return Some((1, dev));
    }
    if let Some(pub_name) = find_shared_ci(&anchor.publishers, &other.publishers) {
        return Some((1, pub_name));
    }
    if let Some(genre) = find_shared_ci(&anchor.genres, &other.genres) {
        return Some((2, genre));
    }
    None
}

/// Computes the Reed-Solomon `GF(2^8)` parity storage overhead in bytes for a given
/// compressed payload size and requested redundancy percentage (matching `parity/mod.rs`).
pub fn parity_overhead_bytes(compressed_bytes: u64, parity_redundancy_pct: Option<u8>) -> u64 {
    let Some(pct) = parity_redundancy_pct.filter(|&p| p > 0) else {
        return 0;
    };
    if compressed_bytes == 0 {
        return 0;
    }
    let k = 16u64;
    let clamped = pct.clamp(5, 100) as usize;
    let m = ((16 * clamped).div_ceil(100)).clamp(2, 64) as u64;
    compressed_bytes.saturating_mul(m).div_ceil(k)
}

/// Computes calibrated compressed + overhead budget estimates and metadata tags for candidate games.
pub fn prepare_sized_candidates(
    games: &[GameEntry],
    metadata_map: &HashMap<String, GameRichMetadata>,
    compression_level: i32,
) -> Vec<SizedGameCandidate> {
    prepare_sized_candidates_with_parity(games, metadata_map, compression_level, None)
}

/// Computes calibrated compressed + optional Reed-Solomon parity + overhead budget estimates
/// and metadata tags for candidate games.
pub fn prepare_sized_candidates_with_parity(
    games: &[GameEntry],
    metadata_map: &HashMap<String, GameRichMetadata>,
    compression_level: i32,
    parity_redundancy_pct: Option<u8>,
) -> Vec<SizedGameCandidate> {
    prepare_sized_candidates_with_progress(
        games,
        metadata_map,
        compression_level,
        parity_redundancy_pct,
        None,
    )
}

/// Computes calibrated compressed + optional Reed-Solomon parity + overhead budget estimates
/// with optional live progress reporting.
pub fn prepare_sized_candidates_with_progress(
    games: &[GameEntry],
    metadata_map: &HashMap<String, GameRichMetadata>,
    compression_level: i32,
    parity_redundancy_pct: Option<u8>,
    progress: Option<&dyn ProgressReporter>,
) -> Vec<SizedGameCandidate> {
    let total = games.len() as u64;
    games
        .iter()
        .enumerate()
        .map(|(idx, game)| {
            if let Some(cb) = progress {
                cb.on_progress("sizing_games", idx as u64, total, &game.title);
            }
            let estimated_compressed_bytes = advise_media(&game.install_path, compression_level)
                .map(|rep| rep.estimated_compressed_bytes)
                .unwrap_or_else(|_| ((game.size_bytes as f64) * 0.85).ceil().max(1.0) as u64);
            let parity_bytes =
                parity_overhead_bytes(estimated_compressed_bytes, parity_redundancy_pct);
            let total_with_parity = estimated_compressed_bytes.saturating_add(parity_bytes);
            let margin = (total_with_parity / 50).max(MIN_OVERHEAD_MARGIN_BYTES);
            let required_bytes_with_margin = total_with_parity.saturating_add(margin);

            let key = game_key(game);
            let meta = metadata_map.get(&key);
            let (series_key, series_label) = extract_series_info(
                &game.title,
                meta.and_then(|m| m.franchise.as_deref()),
            );
            let developers = meta
                .and_then(|m| m.developer.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| vec![s.to_owned()])
                .unwrap_or_default();
            let publishers = meta
                .and_then(|m| m.publisher.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| vec![s.to_owned()])
                .unwrap_or_default();
            let genres = meta.map(|m| m.genres.clone()).unwrap_or_default();

            let cand = SizedGameCandidate {
                game: game.clone(),
                estimated_compressed_bytes,
                required_bytes_with_margin,
                series_key,
                series_label,
                developers,
                publishers,
                genres,
            };
            if let Some(cb) = progress {
                cb.on_progress("sizing_games", (idx + 1) as u64, total, &game.title);
            }
            cand
        })
        .collect()
}

pub(crate) fn best_auto_cluster<'a>(
    pool: &[&'a SizedGameCandidate],
    budget: u64,
) -> Option<(String, Vec<&'a SizedGameCandidate>)> {
    type BucketMap<'b> = BTreeMap<(u8, String), (String, Vec<&'b SizedGameCandidate>)>;
    let mut buckets: BucketMap<'a> = BTreeMap::new();

    for &cand in pool {
        if cand.series_key.len() >= 3 {
            buckets
                .entry((0, format!("series:{}", cand.series_key)))
                .or_insert_with(|| (cand.series_label.clone(), Vec::new()))
                .1
                .push(cand);
        }
        for dev in &cand.developers {
            let trimmed = dev.trim();
            if !trimmed.is_empty() {
                buckets
                    .entry((1, format!("dev:{}", trimmed.to_ascii_lowercase())))
                    .or_insert_with(|| (trimmed.to_owned(), Vec::new()))
                    .1
                    .push(cand);
            }
        }
        for pub_name in &cand.publishers {
            let trimmed = pub_name.trim();
            if !trimmed.is_empty() {
                buckets
                    .entry((1, format!("pub:{}", trimmed.to_ascii_lowercase())))
                    .or_insert_with(|| (trimmed.to_owned(), Vec::new()))
                    .1
                    .push(cand);
            }
        }
        for genre in cand.genres.iter().take(1) {
            let trimmed = genre.trim();
            if !trimmed.is_empty() {
                buckets
                    .entry((2, format!("genre:{}", trimmed.to_ascii_lowercase())))
                    .or_insert_with(|| (trimmed.to_owned(), Vec::new()))
                    .1
                    .push(cand);
            }
        }
    }

    let mut ranked: Vec<(u8, String, Vec<&'a SizedGameCandidate>)> = buckets
        .into_iter()
        .filter(|(_, (_, v))| v.len() >= 2)
        .map(|((tier, _), (label, items))| {
            let chosen = super::knapsack::knapsack_maximize_bytes(&items, budget);
            (tier, label, chosen)
        })
        .filter(|(_, _, chosen)| chosen.len() >= 2)
        .collect();

    ranked.sort_by_key(|(tier, _, chosen)| {
        let bytes: u64 = chosen.iter().map(|c| c.required_bytes_with_margin).sum();
        (*tier, std::cmp::Reverse(chosen.len()), std::cmp::Reverse(bytes))
    });

    ranked
        .into_iter()
        .next()
        .map(|(_, label, chosen)| (label, chosen))
}
