//! Algorithmic anti-mismatch title scoring for multi-source metadata resolution.
//!
//! Zero-Hardcoding compliant: never encodes specific game titles or acronyms.
//! Combines token Dice/Jaccard overlap, generic algorithmic acronym/initialism
//! alignment, Jaro-Winkler similarity, ordered character bigram Dice, and
//! auxiliary non-game penalties (`demo`, `soundtrack`, `dlc`, `beta`, etc.).

use crate::metadata::providers::normalize_title_for_search;
use crate::metadata::types::fold_unicode_to_ascii;
use std::collections::HashSet;

/// Minimum confidence score required before accepting a cross-store metadata match.
pub const MIN_MATCH_CONFIDENCE: f64 = 0.65;

const AUXILIARY_PENALTY_TOKENS: &[&str] = &[
    "demo",
    "soundtrack",
    "soundtracks",
    "ost",
    "dlc",
    "artbook",
    "beta",
    "playtest",
    "trial",
    "server",
    "dedicated",
    "editor",
    "sdk",
    "modkit",
    "teaser",
    "benchmark",
    "wallpaper",
    "pack",
    "skin",
    "upgrade",
    "season",
    "pass",
    "trailer",
    "prologue",
    "points",
    "currency",
    "coins",
    "credits",
    "lite",
    "companion",
    "bundle",
    "starter",
    "addon",
    "expansion",
    "cosmetic",
    "costume",
    "weapon",
    "voucher",
    "token",
    "membership",
    "subscription",
    "bonus",
];

fn parse_roman_token(
    tok: &str,
    idx: usize,
    len: usize,
    prev: Option<&str>,
) -> Option<&'static str> {
    match tok {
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
            let after_part = matches!(
                prev,
                Some("part" | "episode" | "chapter" | "act" | "vol" | "volume")
            );
            if is_trailing || after_part {
                Some("1")
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Normalizes a game title into a clean lowercase alphanumeric space-delimited string.
pub fn normalize_for_matching(title: &str) -> String {
    let stripped = fold_unicode_to_ascii(&normalize_title_for_search(title))
        .replace('&', " and ")
        .to_ascii_lowercase();
    let mut out = String::with_capacity(stripped.len());
    let mut last_space = true;
    for ch in stripped.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            last_space = false;
        } else if ch == '\'' {
            // Collapse apostrophes inside words (e.g. "Baldur's" -> "baldurs", "Assassin's" -> "assassins")
            // so possessive titles align cleanly with both unpunctuated queries and acronyms.
            continue;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_owned()
}

/// Splits a normalized title into lowercase alphanumeric tokens, normalizing Roman numerals to Arabic.
pub fn tokenize_title(title: &str) -> Vec<String> {
    let raw: Vec<String> = normalize_for_matching(title)
        .split_whitespace()
        .map(ToOwned::to_owned)
        .collect();
    let len = raw.len();
    let mut out = Vec::with_capacity(len);
    for (idx, tok) in raw.iter().enumerate() {
        let prev = idx
            .checked_sub(1)
            .and_then(|p| raw.get(p).map(String::as_str));
        if let Some(arabic) = parse_roman_token(tok, idx, len, prev) {
            out.push(arabic.to_owned());
        } else {
            out.push(tok.clone());
        }
    }
    out
}

fn edit_distance_at_most_one(a: &str, b: &str) -> bool {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    if ac.len().abs_diff(bc.len()) > 1 {
        return false;
    }
    if ac == bc {
        return true;
    }
    let mut i = 0usize;
    let mut j = 0usize;
    let mut edits = 0usize;
    while i < ac.len() && j < bc.len() {
        if ac[i] == bc[j] {
            i += 1;
            j += 1;
        } else {
            edits += 1;
            if edits > 1 {
                return false;
            }
            if ac.len() > bc.len() {
                i += 1;
            } else if bc.len() > ac.len() {
                j += 1;
            } else {
                i += 1;
                j += 1;
            }
        }
    }
    if i < ac.len() || j < bc.len() {
        edits += 1;
    }
    edits <= 1
}

fn token_dice_and_jaccard(q: &[String], c: &[String]) -> (f64, f64, usize) {
    if q.is_empty() || c.is_empty() {
        return (0.0, 0.0, 0);
    }
    let q_set: HashSet<&str> = q.iter().map(String::as_str).collect();
    let c_set: HashSet<&str> = c.iter().map(String::as_str).collect();
    let exact_inter = q_set.intersection(&c_set).count();
    let mut inter = exact_inter;
    let mut fuzzy_matched = 0usize;

    // Guarded 1-edit fuzzy token matching only for alphabetic tokens of length >= 5 (never digits).
    let mut unmatched_c: Vec<&str> = c_set
        .difference(&q_set)
        .copied()
        .filter(|t| t.len() >= 5 && t.chars().all(|ch| ch.is_ascii_alphabetic()))
        .collect();
    for qt in q_set.difference(&c_set) {
        if qt.len() < 5 || !qt.chars().all(|ch| ch.is_ascii_alphabetic()) {
            continue;
        }
        if let Some(pos) = unmatched_c
            .iter()
            .position(|ct| edit_distance_at_most_one(qt, ct))
        {
            inter += 1;
            fuzzy_matched += 1;
            unmatched_c.remove(pos);
        }
    }

    let union = q_set.union(&c_set).count().saturating_sub(fuzzy_matched);
    let dice = (2.0 * inter as f64) / (q_set.len() + c_set.len()) as f64;
    let jaccard = if union > 0 {
        inter as f64 / union as f64
    } else {
        0.0
    };
    (dice, jaccard, inter)
}

fn is_minor_connector(tok: &str) -> bool {
    matches!(tok, "the" | "of" | "a" | "an" | "and" | "in" | "on")
}

/// Matches a single acronym token (2..=6 ASCII letters) against initials of a contiguous
/// slice of target tokens (optionally skipping minor connector words).
fn match_acronym_window(acronym: &str, target_tokens: &[String]) -> Option<(usize, usize)> {
    let letters: Vec<char> = acronym.chars().collect();
    if letters.len() < 2 || letters.len() > 6 || !letters.iter().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }

    for start in 0..target_tokens.len() {
        // Mode A: strict contiguous initials (including connector words like "TWD" -> "The Walking Dead")
        if start + letters.len() <= target_tokens.len() {
            let strict_ok = letters.iter().enumerate().all(|(offset, ch)| {
                target_tokens[start + offset]
                    .chars()
                    .next()
                    .is_some_and(|first| first == *ch)
            });
            if strict_ok {
                return Some((start, start + letters.len()));
            }
        }

        // Mode B: initials skipping minor connector words (e.g. "SOTC" -> "Shadow of the Colossus")
        let mut li = 0usize;
        let mut idx = start;
        let mut matched_end = start;
        while idx < target_tokens.len() && li < letters.len() {
            let tok = &target_tokens[idx];
            if tok.chars().next().is_some_and(|first| first == letters[li]) {
                li += 1;
                matched_end = idx + 1;
            } else if idx > start && is_minor_connector(tok) {
                // Skip connector inside phrase
            } else {
                break;
            }
            idx += 1;
        }
        if li == letters.len() {
            return Some((start, matched_end));
        }
    }

    None
}

fn split_acronym_and_digits(tok: &str) -> Option<(&str, &str)> {
    let split_at = tok.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = tok.split_at(split_at);
    if (2..=6).contains(&letters.len())
        && letters.chars().all(|c| c.is_ascii_alphabetic())
        && !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
    {
        Some((letters, digits))
    } else {
        None
    }
}

fn acronym_window_adds_real_coverage(
    start: usize,
    end: usize,
    full_side: &[String],
    covered_full: &[bool],
) -> bool {
    let mut newly_covered = 0usize;
    let mut meaningful_tokens = 0usize;
    for idx in start..end {
        if !is_minor_connector(&full_side[idx]) {
            meaningful_tokens += 1;
        }
        if !covered_full[idx] {
            newly_covered += 1;
        }
    }
    newly_covered > 0 && meaningful_tokens >= 2
}

fn acronym_directional_coverage(abbrev_side: &[String], full_side: &[String]) -> Option<f64> {
    if abbrev_side.is_empty() || full_side.is_empty() {
        return None;
    }
    let full_set: HashSet<&str> = full_side.iter().map(String::as_str).collect();
    let mut covered_full = vec![false; full_side.len()];
    let mut matched_abbrev = 0usize;
    let mut used_acronym = false;
    let mut unmatched_tokens: Vec<&str> = Vec::new();

    // Pass 1: Lock exact token matches first so spurious 2-letter acronyms cannot
    // claim credit for already-matched words.
    for tok in abbrev_side {
        if full_set.contains(tok.as_str()) {
            matched_abbrev += 1;
            for (idx, f_tok) in full_side.iter().enumerate() {
                if f_tok == tok {
                    covered_full[idx] = true;
                }
            }
        } else {
            unmatched_tokens.push(tok.as_str());
        }
    }

    // Pass 2: Align remaining acronym tokens (and compact acronym+number tokens like "bg3")
    // against uncovered initial sequences on the full side.
    for tok in unmatched_tokens {
        if let Some((s, e)) = match_acronym_window(tok, full_side) {
            if acronym_window_adds_real_coverage(s, e, full_side, &covered_full) {
                matched_abbrev += 1;
                used_acronym = true;
                for flag in &mut covered_full[s..e] {
                    *flag = true;
                }
            }
        } else if let Some((letters, digits)) = split_acronym_and_digits(tok) {
            if full_set.contains(digits) {
                if let Some((s, e)) = match_acronym_window(letters, full_side) {
                    if acronym_window_adds_real_coverage(s, e, full_side, &covered_full) {
                        matched_abbrev += 1;
                        used_acronym = true;
                        for flag in &mut covered_full[s..e] {
                            *flag = true;
                        }
                        for (idx, f_tok) in full_side.iter().enumerate() {
                            if f_tok == digits {
                                covered_full[idx] = true;
                            }
                        }
                    }
                }
            }
        }
    }

    if !used_acronym {
        return None;
    }

    let matched_full = covered_full.iter().filter(|&&b| b).count();
    let abbrev_cov = matched_abbrev as f64 / abbrev_side.len() as f64;
    let full_cov = matched_full as f64 / full_side.len() as f64;
    Some(0.5 * (abbrev_cov + full_cov) * 0.93)
}

fn ordered_bigram_dice(a: &str, b: &str) -> f64 {
    let a_bytes = a.as_bytes();
    let b_bytes = b.as_bytes();
    if a_bytes.len() < 2 || b_bytes.len() < 2 {
        return if a == b && !a.is_empty() { 1.0 } else { 0.0 };
    }
    let a_bg: HashSet<[u8; 2]> = a_bytes.windows(2).map(|w| [w[0], w[1]]).collect();
    let b_bg: HashSet<[u8; 2]> = b_bytes.windows(2).map(|w| [w[0], w[1]]).collect();
    if a_bg.is_empty() || b_bg.is_empty() {
        return 0.0;
    }
    let inter = a_bg.intersection(&b_bg).count() as f64;
    (2.0 * inter) / (a_bg.len() + b_bg.len()) as f64
}

fn jaro_winkler(a: &str, b: &str) -> f64 {
    if a == b {
        return if a.is_empty() { 0.0 } else { 1.0 };
    }
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    if ac.is_empty() || bc.is_empty() {
        return 0.0;
    }
    let max_dist = (ac.len().max(bc.len()) / 2).saturating_sub(1);
    let mut a_matches = vec![false; ac.len()];
    let mut b_matches = vec![false; bc.len()];
    let mut matches = 0usize;

    for (i, &ch_a) in ac.iter().enumerate() {
        let start = i.saturating_sub(max_dist);
        let end = (i + max_dist + 1).min(bc.len());
        for j in start..end {
            if !b_matches[j] && ch_a == bc[j] {
                a_matches[i] = true;
                b_matches[j] = true;
                matches += 1;
                break;
            }
        }
    }

    if matches == 0 {
        return 0.0;
    }

    let mut transpositions = 0usize;
    let mut k = 0usize;
    for (i, &matched) in a_matches.iter().enumerate() {
        if !matched {
            continue;
        }
        while !b_matches[k] {
            k += 1;
        }
        if ac[i] != bc[k] {
            transpositions += 1;
        }
        k += 1;
    }

    let m = matches as f64;
    let jaro =
        (m / ac.len() as f64 + m / bc.len() as f64 + (m - transpositions as f64 / 2.0) / m) / 3.0;

    let prefix = ac
        .iter()
        .zip(bc.iter())
        .take(4)
        .take_while(|(x, y)| x == y)
        .count() as f64;
    (jaro + prefix * 0.1 * (1.0 - jaro)).min(1.0)
}

fn auxiliary_penalty(q_tokens: &[String], c_tokens: &[String]) -> f64 {
    let q_set: HashSet<&str> = q_tokens.iter().map(String::as_str).collect();
    let has_extra_aux = c_tokens.iter().enumerate().any(|(idx, tok)| {
        if q_set.contains(tok.as_str()) {
            return false;
        }
        if tok == "beta" {
            let is_trailing = idx + 1 == c_tokens.len();
            let is_open_closed = idx > 0 && matches!(c_tokens[idx - 1].as_str(), "open" | "closed");
            return is_trailing || is_open_closed;
        }
        AUXILIARY_PENALTY_TOKENS.contains(&tok.as_str())
    });
    if has_extra_aux {
        0.35
    } else {
        0.0
    }
}

fn multiword_prefix_coverage(q_tokens: &[String], c_tokens: &[String]) -> f64 {
    if q_tokens.len() >= 2 && c_tokens.len() > q_tokens.len() && c_tokens.starts_with(q_tokens) {
        let ratio = q_tokens.len() as f64 / c_tokens.len() as f64;
        return 0.98 * (0.65 + 0.35 * ratio);
    }
    if c_tokens.len() >= 2 && q_tokens.len() > c_tokens.len() && q_tokens.starts_with(c_tokens) {
        let ratio = c_tokens.len() as f64 / q_tokens.len() as f64;
        return 0.98 * (0.65 + 0.35 * ratio);
    }
    0.0
}

fn is_ordered_subsequence(shorter: &[String], longer: &[String]) -> bool {
    let mut s_idx = 0usize;
    for tok in longer {
        if tok == &shorter[s_idx] {
            s_idx += 1;
            if s_idx == shorter.len() {
                return true;
            }
        }
    }
    false
}

/// Scores abbreviated titles where all tokens of the shorter title appear in order inside the longer title
/// (e.g., skipping an optional middle brand word). Strictly gated by numeral conflict checks in `score_candidate`.
fn ordered_subsequence_coverage(q_tokens: &[String], c_tokens: &[String]) -> f64 {
    if q_tokens.len() < 2 || c_tokens.len() < 2 {
        return 0.0;
    }
    if q_tokens.len() < c_tokens.len() && is_ordered_subsequence(q_tokens, c_tokens) {
        let ratio = q_tokens.len() as f64 / c_tokens.len() as f64;
        return 0.94 * (0.55 + 0.45 * ratio);
    }
    if c_tokens.len() < q_tokens.len() && is_ordered_subsequence(c_tokens, q_tokens) {
        let ratio = c_tokens.len() as f64 / q_tokens.len() as f64;
        return 0.94 * (0.55 + 0.45 * ratio);
    }
    0.0
}

fn extract_numerals(tokens: &[String]) -> Vec<u32> {
    let mut nums = Vec::new();
    for tok in tokens {
        let mut cur = String::new();
        for ch in tok.chars() {
            if ch.is_ascii_digit() {
                cur.push(ch);
            } else if !cur.is_empty() {
                if let Ok(n) = cur.parse::<u32>() {
                    nums.push(n);
                }
                cur.clear();
            }
        }
        if !cur.is_empty() {
            if let Ok(n) = cur.parse::<u32>() {
                nums.push(n);
            }
        }
    }
    nums
}

fn numeral_conflict_penalty(q_tokens: &[String], c_tokens: &[String]) -> f64 {
    let q_nums = extract_numerals(q_tokens);
    let c_nums = extract_numerals(c_tokens);
    if q_nums.is_empty() && c_nums.is_empty() {
        return 0.0;
    }
    if !q_nums.is_empty() && !c_nums.is_empty() {
        return if q_nums != c_nums { 0.45 } else { 0.0 };
    }
    // One side has numerals and the other has none. Allow pure release-year tags (1970..=2099)
    // when all non-numeric tokens match identically.
    let extra = if q_nums.is_empty() { &c_nums } else { &q_nums };
    if extra.len() == 1 && (1970..=2099).contains(&extra[0]) {
        let q_words: Vec<&str> = q_tokens
            .iter()
            .map(String::as_str)
            .filter(|t| !t.chars().all(|c| c.is_ascii_digit()))
            .collect();
        let c_words: Vec<&str> = c_tokens
            .iter()
            .map(String::as_str)
            .filter(|t| !t.chars().all(|c| c.is_ascii_digit()))
            .collect();
        if !q_words.is_empty() && q_words == c_words {
            return 0.0;
        }
    }
    0.28
}

/// Computes a strict anti-mismatch confidence score in `[0.0, 1.0]` between `query` and `candidate`.
pub fn score_candidate(query: &str, candidate: &str) -> f64 {
    let q_tokens = tokenize_title(query);
    let c_tokens = tokenize_title(candidate);
    if q_tokens.is_empty() || c_tokens.is_empty() {
        return 0.0;
    }
    let q_norm = q_tokens.join(" ");
    let c_norm = c_tokens.join(" ");
    if q_norm == c_norm {
        return 1.0;
    }

    let (token_dice, token_jaccard, inter_count) = token_dice_and_jaccard(&q_tokens, &c_tokens);

    let acronym_cov = acronym_directional_coverage(&q_tokens, &c_tokens)
        .into_iter()
        .chain(acronym_directional_coverage(&c_tokens, &q_tokens))
        .fold(0.0_f64, f64::max);

    let prefix_cov = multiword_prefix_coverage(&q_tokens, &c_tokens);
    let subseq_cov = ordered_subsequence_coverage(&q_tokens, &c_tokens);
    let token_best = token_dice.max(acronym_cov).max(prefix_cov).max(subseq_cov);
    let effective_jaccard = token_jaccard
        .max(acronym_cov * 0.85)
        .max(prefix_cov * 0.85)
        .max(subseq_cov * 0.85);
    let jw = jaro_winkler(&q_norm, &c_norm);
    let bigram = ordered_bigram_dice(&q_norm, &c_norm);

    let mut score = 0.55 * token_best + 0.15 * effective_jaccard + 0.15 * jw + 0.15 * bigram;

    // Hard anti-drift cap when zero tokens AND zero acronyms overlap.
    if inter_count == 0 && acronym_cov <= 0.0 {
        score = score.min(0.40);
    }

    score -= auxiliary_penalty(&q_tokens, &c_tokens);
    score -= numeral_conflict_penalty(&q_tokens, &c_tokens);
    score.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_exact_and_edition_variants_with_high_confidence() {
        assert_eq!(score_candidate("Portal 2", "Portal 2"), 1.0);
        assert!(score_candidate("Hollow Knight", "Hollow Knight: Voidheart Edition") >= 0.75);
        assert_eq!(score_candidate("Dead Space", "Dead Space (2023)"), 1.0);
        assert_eq!(score_candidate("Dungeon Quest II", "Dungeon Quest 2"), 1.0);
        assert_eq!(score_candidate("Café Racer™", "Cafe Racer"), 1.0);
    }

    #[test]
    fn rejects_sequel_and_numeral_conflicts_without_hardcoding() {
        let s1 = score_candidate("Alpha League 27", "Alpha League 26");
        assert!(
            s1 < MIN_MATCH_CONFIDENCE,
            "Sequel 27 vs 26 must be rejected: {s1}"
        );

        let s2 = score_candidate("Orbital 2", "Orbital 3");
        assert!(
            s2 < MIN_MATCH_CONFIDENCE,
            "Sequel 2 vs 3 must be rejected: {s2}"
        );

        let s3 = score_candidate("Orbital 2", "Orbital");
        assert!(
            s3 < MIN_MATCH_CONFIDENCE,
            "Sequel vs base must be rejected: {s3}"
        );

        let s4 = score_candidate("Orbital", "Orbital 2");
        assert!(
            s4 < MIN_MATCH_CONFIDENCE,
            "Base vs sequel must be rejected: {s4}"
        );

        let year_variant = score_candidate("Horizon Grid", "Horizon Grid 2023");
        assert!(
            year_variant >= MIN_MATCH_CONFIDENCE,
            "Year suffix on identical base title should pass: {year_variant}"
        );
    }

    #[test]
    fn matches_ordered_subsequence_and_penalizes_store_currency_or_lite_addons() {
        let abbr = score_candidate("AB CD 27", "AB Sports CD 27");
        assert!(
            abbr >= MIN_MATCH_CONFIDENCE,
            "Ordered subsequence should pass: {abbr}"
        );

        let wrong_num = score_candidate("AB CD 27", "AB Sports CD 26");
        assert!(
            wrong_num < MIN_MATCH_CONFIDENCE,
            "Numeral mismatch must block subsequence: {wrong_num}"
        );

        let lite = score_candidate("AB Sports CD 27", "AB Sports CD 27 Lite");
        assert!(
            lite < MIN_MATCH_CONFIDENCE,
            "Lite variant should be penalized: {lite}"
        );

        let points = score_candidate("AB Sports CD 27", "AB Sports CD 27 - Points");
        assert!(
            points < MIN_MATCH_CONFIDENCE,
            "Points pack should be penalized: {points}"
        );
    }

    #[test]
    fn rejects_unrelated_titles_and_penalizes_demos_soundtracks_dlcs() {
        let unrelated = score_candidate("Nebula Drift", "Solar Farm Simulator");
        assert!(
            unrelated < MIN_MATCH_CONFIDENCE,
            "Unrelated score too high: {unrelated}"
        );

        let soundtrack = score_candidate("Portal 2", "Portal 2 Soundtrack");
        assert!(
            soundtrack < MIN_MATCH_CONFIDENCE,
            "Soundtrack should be rejected: {soundtrack}"
        );

        let demo = score_candidate("Crystal Valley", "Crystal Valley Demo");
        assert!(
            demo < MIN_MATCH_CONFIDENCE,
            "Demo should be rejected: {demo}"
        );

        let dlc = score_candidate("Starlight Odyssey", "Starlight Odyssey - Cosmetic Pack DLC");
        assert!(dlc < MIN_MATCH_CONFIDENCE, "DLC should be rejected: {dlc}");
    }

    #[test]
    fn matches_generic_acronyms_algorithmically_without_hardcoding() {
        let score = score_candidate("ABC Chronicles", "Alpha Beta Charlie: Chronicles");
        assert!(
            score >= MIN_MATCH_CONFIDENCE,
            "Generic acronym alignment should pass threshold: {score}"
        );

        let symmetric = score_candidate("Shadow of the Colossus", "SOTC");
        assert!(
            symmetric >= MIN_MATCH_CONFIDENCE,
            "Connector-skipping acronym alignment should pass: {symmetric}"
        );

        let mismatch = score_candidate("XYZ Chronicles", "Alpha Beta Charlie: Chronicles");
        assert!(
            mismatch < MIN_MATCH_CONFIDENCE,
            "Non-matching acronym must be rejected: {mismatch}"
        );
    }

    #[test]
    fn matches_acronym_prefix_with_original_title_and_compact_sequel_number() {
        let abbreviation = score_candidate(
            "TWD The Telltale Definitive Series",
            "The Walking Dead: The Telltale Definitive Series",
        );
        assert!(
            abbreviation >= MIN_MATCH_CONFIDENCE,
            "Acronym plus subtitle should match: {abbreviation}"
        );

        let compact_number = score_candidate("BG3", "Baldur's Gate 3");
        assert!(
            compact_number >= MIN_MATCH_CONFIDENCE,
            "Acronym and matching sequel number should match: {compact_number}"
        );

        let wrong_number = score_candidate("BG2", "Baldur's Gate 3");
        assert!(
            wrong_number < MIN_MATCH_CONFIDENCE,
            "Acronym with conflicting sequel number should be rejected: {wrong_number}"
        );
    }

    #[test]
    fn acronym_alignment_must_cover_new_meaningful_tokens() {
        let target = tokenize_title("The Walking Dead");
        assert!(acronym_window_adds_real_coverage(
            0,
            target.len(),
            &target,
            &[true, false, false]
        ));
        assert!(!acronym_window_adds_real_coverage(
            0,
            target.len(),
            &target,
            &[true, true, true]
        ));
    }
}
