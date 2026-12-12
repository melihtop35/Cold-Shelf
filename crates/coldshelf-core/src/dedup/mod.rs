//! Built-In Duplicate Hider: algorithmic multi-tier cross-store game grouping (Phase 2.12).
//!
//! Strictly Zero-Hardcoding: never hardcodes game titles, franchises, or store combinations.
//! Non-destructive presentation/aggregation layer leaving SQLite keys `(store, store_app_id)` intact.

use crate::model::{
    GroupedGameEntry, StoreBadgeInfo, StoreCopyStatus, StoreKind, UnifiedGameEntry,
};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};

const GENERIC_EDITION_PHRASES: &[&str] = &[
    "digital deluxe edition",
    "game of the year edition",
    "anniversary edition",
    "collector s edition",
    "collectors edition",
    "definitive edition",
    "legendary edition",
    "complete edition",
    "enhanced edition",
    "extended edition",
    "standard edition",
    "ultimate edition",
    "platinum edition",
    "game of the year",
    "special edition",
    "digital edition",
    "premium edition",
    "director s cut",
    "directors cut",
    "windows edition",
    "deluxe edition",
    "amazon prime",
    "prime gaming",
    "twitch prime",
    "humble bundle",
    "gog edition",
    "steam edition",
    "epic edition",
    "goty edition",
    "gold edition",
    "pc edition",
    "hd remaster",
    "remastered",
    "remaster",
    "classic",
    "original",
    "deluxe",
    "goty",
];

const MINOR_CONNECTORS: &[&str] = &["the", "of", "a", "an", "and"];

/// Returns the default store tie-break priority order (DRM-free -> major storefronts -> manual).
pub fn default_store_priority_order() -> Vec<StoreKind> {
    vec![
        StoreKind::Gog,
        StoreKind::Steam,
        StoreKind::Epic,
        StoreKind::Amazon,
        StoreKind::Ea,
        StoreKind::Ubisoft,
        StoreKind::Xbox,
        StoreKind::Playstation,
        StoreKind::Manual,
    ]
}

/// Deduplicates `order` and appends any missing `StoreKind` variants in default priority order.
pub fn normalize_store_priority_order(order: &[StoreKind]) -> Vec<StoreKind> {
    let mut normalized = Vec::with_capacity(9);
    for &store in order {
        if !normalized.contains(&store) {
            normalized.push(store);
        }
    }
    for store in default_store_priority_order() {
        if !normalized.contains(&store) {
            normalized.push(store);
        }
    }
    normalized
}

/// Configuration controlling Built-In Duplicate Hider behavior.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DedupConfig {
    pub hide_duplicates: bool,
    pub fuzzy_matching: bool,
    pub store_priority_order: Vec<StoreKind>,
}

impl Default for DedupConfig {
    fn default() -> Self {
        Self {
            hide_duplicates: true,
            fuzzy_matching: true,
            store_priority_order: default_store_priority_order(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TitleSignature {
    base_tokens: Vec<String>,
    base_key: String,
    numerals: Vec<u32>,
    variants: BTreeSet<&'static str>,
}

fn strip_trademarks(s: &str) -> String {
    s.replace(['™', '®', '©'], "")
}

/// Removes trailing parenthesized release years like `(2020)` (only when inside parentheses).
fn strip_trailing_parenthesized_year(raw: &str) -> String {
    let trimmed = raw.trim_end();
    if let Some(open_idx) = trimmed.rfind('(') {
        if trimmed.ends_with(')') {
            let inner = trimmed[open_idx + 1..trimmed.len() - 1].trim();
            if inner.len() == 4 && inner.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(year) = inner.parse::<u32>() {
                    if (1970..=2035).contains(&year) {
                        return trimmed[..open_idx].trim_end().to_owned();
                    }
                }
            }
        }
    }
    trimmed.to_owned()
}

fn tokenize_cleaned(raw: &str) -> Vec<String> {
    let pre = strip_trademarks(&strip_trailing_parenthesized_year(raw))
        .replace('&', " and ")
        .to_ascii_lowercase();
    let mut out = String::with_capacity(pre.len());
    let mut last_space = true;
    for ch in pre.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.split_whitespace().map(ToOwned::to_owned).collect()
}

fn parse_roman_numeral(tok: &str, idx: usize, len: usize, prev: Option<&str>) -> Option<u32> {
    match tok {
        "ii" => Some(2),
        "iii" => Some(3),
        "iv" => Some(4),
        "v" => Some(5),
        "vi" => Some(6),
        "vii" => Some(7),
        "viii" => Some(8),
        "ix" => Some(9),
        "x" => Some(10),
        "xi" => Some(11),
        "xii" => Some(12),
        "xiii" => Some(13),
        "xiv" => Some(14),
        "xv" => Some(15),
        "xvi" => Some(16),
        "xvii" => Some(17),
        "xviii" => Some(18),
        "xix" => Some(19),
        "xx" => Some(20),
        "i" => {
            let is_trailing = idx > 0 && idx + 1 == len;
            let after_part = matches!(
                prev,
                Some("part" | "episode" | "chapter" | "act" | "vol" | "volume")
            );
            if is_trailing || after_part {
                Some(1)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn push_arabic_runs(tok: &str, numerals: &mut Vec<u32>) {
    let mut cur = String::new();
    for ch in tok.chars() {
        if ch.is_ascii_digit() {
            cur.push(ch);
        } else if !cur.is_empty() {
            if let Ok(n) = cur.parse::<u32>() {
                numerals.push(n);
            }
            cur.clear();
        }
    }
    if !cur.is_empty() {
        if let Ok(n) = cur.parse::<u32>() {
            numerals.push(n);
        }
    }
}

fn extract_signature(title: &str) -> TitleSignature {
    let raw_tokens = tokenize_cleaned(title);
    let mut numerals = Vec::new();
    let mut variants = BTreeSet::new();
    let mut normalized_tokens = Vec::with_capacity(raw_tokens.len());

    let len = raw_tokens.len();
    for (idx, tok) in raw_tokens.iter().enumerate() {
        let prev = idx.checked_sub(1).and_then(|p| raw_tokens.get(p).map(String::as_str));
        let next = raw_tokens.get(idx + 1).map(String::as_str);

        match tok.as_str() {
            "demo" | "trial" | "teaser" | "prologue" => {
                variants.insert("demo");
            }
            "soundtrack" | "ost" => {
                variants.insert("soundtrack");
            }
            "artbook" => {
                variants.insert("artbook");
            }
            "vr" => {
                variants.insert("vr");
            }
            "remake" => {
                variants.insert("remake");
            }
            "playtest" | "pts" | "ptr" => {
                variants.insert("beta");
            }
            "beta" | "alpha" => {
                let is_trailing = idx > 0 && idx + 1 == len;
                let after_qualifier = matches!(
                    prev,
                    Some("open" | "closed" | "public" | "private" | "online" | "multiplayer" | "technical")
                );
                let before_qualifier = idx > 0 && matches!(next, Some("test" | "build" | "weekend"));
                if is_trailing || after_qualifier || before_qualifier {
                    variants.insert("beta");
                }
            }
            "sdk" | "editor" | "modkit" | "benchmark" => {
                variants.insert("tool");
            }
            "upgrade" | "dlc" | "expansion" => {
                variants.insert("dlc");
            }
            "season" if next == Some("pass") => {
                variants.insert("dlc");
            }
            "dedicated" if next == Some("server") => {
                variants.insert("server");
            }
            _ => {}
        }

        if tok.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = tok.parse::<u32>() {
                numerals.push(n);
            }
            normalized_tokens.push(tok.clone());
        } else if let Some(roman) = parse_roman_numeral(tok, idx, len, prev) {
            numerals.push(roman);
            normalized_tokens.push(roman.to_string());
        } else {
            if tok.chars().any(|c| c.is_ascii_digit()) {
                push_arabic_runs(tok, &mut numerals);
            }
            normalized_tokens.push(tok.clone());
        }
    }

    // Iteratively strip trailing generic edition phrases while leaving at least 1 core token.
    loop {
        let mut stripped = false;
        for phrase in GENERIC_EDITION_PHRASES {
            let p_tokens: Vec<&str> = phrase.split_whitespace().collect();
            if normalized_tokens.len() > p_tokens.len() {
                let tail_start = normalized_tokens.len() - p_tokens.len();
                let matches_tail = normalized_tokens[tail_start..]
                    .iter()
                    .zip(p_tokens.iter())
                    .all(|(a, b)| a == b);
                if matches_tail {
                    normalized_tokens.truncate(tail_start);
                    stripped = true;
                    break;
                }
            }
        }
        if !stripped {
            break;
        }
    }

    if normalized_tokens.len() >= 2 && normalized_tokens.first().map(String::as_str) == Some("the") {
        normalized_tokens.remove(0);
    }

    let base_key = normalized_tokens.join(" ");
    TitleSignature {
        base_tokens: normalized_tokens,
        base_key,
        numerals,
        variants,
    }
}

fn game_key(entry: &UnifiedGameEntry) -> String {
    format!("{}:{}", entry.store.as_str(), entry.store_app_id)
}

fn effective_canonical_id(entry: &UnifiedGameEntry) -> Option<String> {
    if let Some(id) = entry
        .metadata
        .as_ref()
        .and_then(|m| m.canonical_id.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(id.to_ascii_lowercase());
    }
    let trimmed_id = entry.store_app_id.trim();
    if trimmed_id.is_empty() {
        return None;
    }
    if entry.store == StoreKind::Steam && trimmed_id.chars().all(|c| c.is_ascii_digit()) {
        return Some(format!("steam:{trimmed_id}"));
    }
    if entry.store == StoreKind::Gog && trimmed_id.chars().all(|c| c.is_ascii_digit()) {
        return Some(format!("gog:{trimmed_id}"));
    }
    None
}

fn parse_release_year(entry: &UnifiedGameEntry) -> Option<i32> {
    let raw = entry.metadata.as_ref()?.release_year.as_deref()?;
    let trimmed = raw.trim();
    if trimmed.len() >= 4 {
        let head = &trimmed[..4];
        if head.chars().all(|c| c.is_ascii_digit()) {
            return head.parse::<i32>().ok();
        }
    }
    None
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
    let jaro = (m / ac.len() as f64 + m / bc.len() as f64 + (m - transpositions as f64 / 2.0) / m)
        / 3.0;
    let prefix = ac
        .iter()
        .zip(bc.iter())
        .take(4)
        .take_while(|(x, y)| x == y)
        .count() as f64;
    (jaro + prefix * 0.1 * (1.0 - jaro)).min(1.0)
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

fn guarded_token_jaccard(a_tokens: &[String], b_tokens: &[String]) -> f64 {
    let strip_connectors = a_tokens.len() >= 3 && b_tokens.len() >= 3;
    let filt_a: Vec<&str> = a_tokens
        .iter()
        .map(String::as_str)
        .filter(|t| !strip_connectors || !MINOR_CONNECTORS.contains(t))
        .collect();
    let filt_b: Vec<&str> = b_tokens
        .iter()
        .map(String::as_str)
        .filter(|t| !strip_connectors || !MINOR_CONNECTORS.contains(t))
        .collect();

    if filt_a.is_empty() || filt_b.is_empty() {
        return 0.0;
    }

    let set_a: HashSet<&str> = filt_a.iter().copied().collect();
    let set_b: HashSet<&str> = filt_b.iter().copied().collect();
    let exact_inter = set_a.intersection(&set_b).count();
    let mut inter = exact_inter;
    let mut fuzzy_matched = 0usize;

    if filt_a.len() >= 2 && filt_b.len() >= 2 && exact_inter >= 1 {
        let mut unmatched_b: Vec<&str> = set_b.difference(&set_a).copied().collect();
        for tok_a in set_a.difference(&set_b) {
            if tok_a.len() < 7 {
                continue;
            }
            if let Some(pos) = unmatched_b
                .iter()
                .position(|tok_b| tok_b.len() >= 7 && edit_distance_at_most_one(tok_a, tok_b))
            {
                inter += 1;
                fuzzy_matched += 1;
                unmatched_b.remove(pos);
            }
        }
    }

    let union = set_a.union(&set_b).count().saturating_sub(fuzzy_matched);
    if union == 0 {
        0.0
    } else {
        inter as f64 / union as f64
    }
}

fn are_entries_duplicate(
    a: &UnifiedGameEntry,
    b: &UnifiedGameEntry,
    sig_a: &TitleSignature,
    sig_b: &TitleSignature,
    fuzzy_enabled: bool,
) -> bool {
    // Critical Sequel & Variant Guard across ALL tiers: different numerals or variant markers never merge.
    if sig_a.numerals != sig_b.numerals || sig_a.variants != sig_b.variants {
        return false;
    }

    // Tier 1: Canonical Cross-Store Identity Match (also consolidates same-store SKU aliases)
    if let (Some(ca), Some(cb)) = (effective_canonical_id(a), effective_canonical_id(b)) {
        if ca == cb {
            return true;
        }
    }
    if let (Some(ma), Some(mb)) = (a.metadata.as_ref(), b.metadata.as_ref()) {
        let confident_a = ma.user_locked || ma.match_confidence.unwrap_or(0.0) >= 0.85;
        let confident_b = mb.user_locked || mb.match_confidence.unwrap_or(0.0) >= 0.85;
        if confident_a && confident_b {
            let sig_ma = extract_signature(&ma.title);
            let sig_mb = extract_signature(&mb.title);
            if !sig_ma.base_key.is_empty()
                && sig_ma.base_key == sig_mb.base_key
                && sig_ma.numerals == sig_mb.numerals
                && sig_ma.variants == sig_mb.variants
            {
                if let (Some(ya), Some(yb)) = (parse_release_year(a), parse_release_year(b)) {
                    if ya == yb {
                        return true;
                    }
                }
            }
        }
    }

    // Tier 2: Strict Normalized Title Match (works across stores AND same-store SKU/promo duplicates)
    if !sig_a.base_key.is_empty() && sig_a.base_key == sig_b.base_key {
        return true;
    }

    // Tier 3: Guarded Fuzzy Match (strictly cross-store to avoid fuzzy collisions within one catalog)
    if a.store == b.store || !fuzzy_enabled || sig_a.base_key.len() < 4 || sig_b.base_key.len() < 4
    {
        return false;
    }
    if let (Some(ya), Some(yb)) = (parse_release_year(a), parse_release_year(b)) {
        if (ya - yb).abs() > 2 {
            return false;
        }
    }

    let jaccard = guarded_token_jaccard(&sig_a.base_tokens, &sig_b.base_tokens);
    // Both scores must be at least 0.8 for their mean to reach the 0.9 match threshold.
    if jaccard < 0.8 {
        return false;
    }
    let jw = jaro_winkler(&sig_a.base_key, &sig_b.base_key);
    let combined = 0.5 * jw + 0.5 * jaccard;
    combined >= 0.90
}

fn copy_status(entry: &UnifiedGameEntry) -> StoreCopyStatus {
    if entry.status.installed {
        StoreCopyStatus::Installed
    } else if entry.status.archived_on_shelf {
        StoreCopyStatus::ArchivedOnShelf
    } else if entry.game_pass_catalog.unwrap_or(false) && !entry.status.owned_cloud_only {
        StoreCopyStatus::GamePassCatalog
    } else {
        StoreCopyStatus::OwnedCloudOnly
    }
}

fn copy_sort_rank(entry: &UnifiedGameEntry, priority_order: &[StoreKind]) -> (u8, usize, Reverse<u64>, String) {
    let status_tier = if entry.status.installed {
        if entry.archival_blocked_reason.is_none() && entry.store.is_archivable() {
            0
        } else {
            1
        }
    } else if entry.status.archived_on_shelf {
        2
    } else if entry.game_pass_catalog.unwrap_or(false) && !entry.status.owned_cloud_only {
        4
    } else {
        3
    };
    let store_rank = priority_order
        .iter()
        .position(|&s| s == entry.store)
        .unwrap_or(priority_order.len());
    (
        status_tier,
        store_rank,
        Reverse(entry.size_bytes),
        game_key(entry),
    )
}

fn build_grouped_entry(
    mut copies: Vec<UnifiedGameEntry>,
    priority_order: &[StoreKind],
) -> GroupedGameEntry {
    copies.sort_by_key(|c| copy_sort_rank(c, priority_order));

    let has_installed_copy = copies.iter().any(|c| c.status.installed);
    let has_archived_copy = copies.iter().any(|c| c.status.archived_on_shelf);

    let mut seen_stores = HashSet::new();
    let mut store_badges = Vec::new();
    for (idx, copy) in copies.iter().enumerate() {
        if seen_stores.insert(copy.store) {
            store_badges.push(StoreBadgeInfo {
                store: copy.store,
                game_key: game_key(copy),
                status: copy_status(copy),
                is_primary: idx == 0,
            });
        }
    }

    let primary = copies
        .first()
        .cloned()
        .unwrap_or_else(|| unreachable!("group always has at least one copy"));
    let group_id = game_key(&primary);

    GroupedGameEntry {
        group_id,
        primary,
        copies,
        store_badges,
        has_installed_copy,
        has_archived_copy,
        personal: None,
    }
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(len: usize) -> Self {
        Self {
            parent: (0..len).collect(),
        }
    }

    fn find(&mut self, x: usize) -> usize {
        if self.parent[x] != x {
            self.parent[x] = self.find(self.parent[x]);
        }
        self.parent[x]
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}

fn union_bucket(uf: &mut UnionFind, indices: &[usize]) {
    let Some((&first, remaining)) = indices.split_first() else {
        return;
    };
    for &index in remaining {
        uf.union(first, index);
    }
}

/// Groups cross-store and same-store SKU/promo duplicate entries non-destructively.
pub fn group_library_entries(
    entries: &[UnifiedGameEntry],
    exclusions: &HashSet<String>,
    config: &DedupConfig,
) -> Vec<GroupedGameEntry> {
    let priority_order = normalize_store_priority_order(&config.store_priority_order);

    if !config.hide_duplicates {
        let mut singles: Vec<GroupedGameEntry> = entries
            .iter()
            .cloned()
            .map(|entry| build_grouped_entry(vec![entry], &priority_order))
            .collect();
        singles.sort_by_key(|g| (g.primary.title.to_lowercase(), g.group_id.clone()));
        return singles;
    }

    let signatures: Vec<TitleSignature> = entries
        .iter()
        .map(|e| extract_signature(&e.title))
        .collect();
    let excluded_flags: Vec<bool> = entries
        .iter()
        .map(|e| exclusions.contains(&game_key(e)))
        .collect();

    let mut uf = UnionFind::new(entries.len());
    let mut guard_buckets = HashMap::<(Vec<u32>, Vec<&'static str>), Vec<usize>>::new();
    for (index, signature) in signatures.iter().enumerate() {
        if excluded_flags[index] {
            continue;
        }
        guard_buckets
            .entry((
                signature.numerals.clone(),
                signature.variants.iter().copied().collect(),
            ))
            .or_default()
            .push(index);
    }

    for indices in guard_buckets.values() {
        let mut canonical_groups = HashMap::<String, Vec<usize>>::new();
        let mut title_groups = HashMap::<&str, Vec<usize>>::new();
        let mut metadata_groups =
            HashMap::<(String, Vec<u32>, Vec<&'static str>, i32), Vec<usize>>::new();

        for &index in indices {
            if let Some(canonical_id) = effective_canonical_id(&entries[index]) {
                canonical_groups
                    .entry(canonical_id)
                    .or_default()
                    .push(index);
            }

            let signature = &signatures[index];
            if !signature.base_key.is_empty() {
                title_groups
                    .entry(signature.base_key.as_str())
                    .or_default()
                    .push(index);
            }

            if let Some(metadata) = entries[index].metadata.as_ref() {
                let confident =
                    metadata.user_locked || metadata.match_confidence.unwrap_or(0.0) >= 0.85;
                if confident {
                    if let Some(year) = parse_release_year(&entries[index]) {
                        let metadata_signature = extract_signature(&metadata.title);
                        if !metadata_signature.base_key.is_empty() {
                            metadata_groups
                                .entry((
                                    metadata_signature.base_key,
                                    metadata_signature.numerals,
                                    metadata_signature.variants.iter().copied().collect(),
                                    year,
                                ))
                                .or_default()
                                .push(index);
                        }
                    }
                }
            }
        }

        for group in canonical_groups.values() {
            union_bucket(&mut uf, group);
        }
        for group in title_groups.values() {
            union_bucket(&mut uf, group);
        }
        for group in metadata_groups.values() {
            union_bucket(&mut uf, group);
        }

        if !config.fuzzy_matching {
            continue;
        }

        let mut token_index = HashMap::<&str, Vec<usize>>::new();
        for &index in indices {
            let signature = &signatures[index];
            if signature.base_key.len() < 4 {
                continue;
            }
            let mut seen_tokens = HashSet::new();
            for token in &signature.base_tokens {
                if seen_tokens.insert(token.as_str()) {
                    token_index.entry(token).or_default().push(index);
                }
            }
        }

        for &i in indices {
            let sig_i = &signatures[i];
            if sig_i.base_key.len() < 4 {
                continue;
            }
            let mut candidates = HashSet::new();
            for token in &sig_i.base_tokens {
                let Some(shared_token_entries) = token_index.get(token.as_str()) else {
                    continue;
                };
                for &j in shared_token_entries {
                    if i >= j || entries[i].store == entries[j].store || !candidates.insert(j) {
                        continue;
                    }
                    if are_entries_duplicate(
                        &entries[i],
                        &entries[j],
                        sig_i,
                        &signatures[j],
                        config.fuzzy_matching,
                    ) {
                        uf.union(i, j);
                    }
                }
            }
        }
    }

    let mut root_buckets: Vec<Vec<UnifiedGameEntry>> = vec![Vec::new(); entries.len()];
    let mut active_roots = Vec::new();
    for (idx, entry) in entries.iter().enumerate() {
        let root = uf.find(idx);
        if root_buckets[root].is_empty() {
            active_roots.push(root);
        }
        root_buckets[root].push(entry.clone());
    }

    let mut groups: Vec<GroupedGameEntry> = active_roots
        .into_iter()
        .map(|root| {
            let bucket = std::mem::take(&mut root_buckets[root]);
            build_grouped_entry(bucket, &priority_order)
        })
        .collect();

    groups.sort_by_key(|g| (g.primary.title.to_lowercase(), g.group_id.clone()));
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{GameEntry, GameLibraryStatus, GameRichMetadata, Platform};
    use chrono::Utc;
    use std::path::PathBuf;

    fn make_entry(
        title: &str,
        store: StoreKind,
        app_id: &str,
        installed: bool,
        archived: bool,
    ) -> UnifiedGameEntry {
        UnifiedGameEntry {
            title: title.to_owned(),
            store,
            store_app_id: app_id.to_owned(),
            build_version: if installed { "1.0".to_owned() } else { "cloud".to_owned() },
            install_path: installed.then(|| PathBuf::from(format!("/games/{app_id}"))),
            install_dir_name: installed.then(|| title.to_owned()),
            executable_rel_path: None,
            size_bytes: if installed { 4_000_000_000 } else { 0 },
            platform: Platform::Windows,
            status: GameLibraryStatus {
                installed,
                archived_on_shelf: archived,
                owned_cloud_only: !installed && !archived,
            },
            game_pass_catalog: None,
            shelf_archives: vec![],
            installed_game: installed.then(|| GameEntry {
                title: title.to_owned(),
                store,
                store_app_id: app_id.to_owned(),
                build_version: "1.0".to_owned(),
                install_path: PathBuf::from(format!("/games/{app_id}")),
                install_dir_name: title.to_owned(),
                executable_rel_path: None,
                size_bytes: 4_000_000_000,
                platform: Platform::Windows,
            }),
            metadata: None,
            archival_blocked_reason: None,
            emulator_game: None,
        }
    }

    fn pairwise_reference_groups(
        entries: &[UnifiedGameEntry],
        exclusions: &HashSet<String>,
        config: &DedupConfig,
    ) -> Vec<GroupedGameEntry> {
        if !config.hide_duplicates {
            return entries
                .iter()
                .cloned()
                .map(|entry| build_grouped_entry(vec![entry], &config.store_priority_order))
                .collect();
        }

        let signatures: Vec<TitleSignature> = entries
            .iter()
            .map(|entry| extract_signature(&entry.title))
            .collect();
        let excluded: Vec<bool> = entries
            .iter()
            .map(|entry| exclusions.contains(&game_key(entry)))
            .collect();
        let mut union_find = UnionFind::new(entries.len());
        for i in 0..entries.len() {
            if excluded[i] {
                continue;
            }
            for j in (i + 1)..entries.len() {
                if !excluded[j]
                    && are_entries_duplicate(
                        &entries[i],
                        &entries[j],
                        &signatures[i],
                        &signatures[j],
                        config.fuzzy_matching,
                    )
                {
                    union_find.union(i, j);
                }
            }
        }

        let mut buckets: Vec<Vec<UnifiedGameEntry>> = vec![Vec::new(); entries.len()];
        let mut roots = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            let root = union_find.find(index);
            if buckets[root].is_empty() {
                roots.push(root);
            }
            buckets[root].push(entry.clone());
        }

        let mut groups: Vec<GroupedGameEntry> = roots
            .into_iter()
            .map(|root| {
                build_grouped_entry(
                    std::mem::take(&mut buckets[root]),
                    &config.store_priority_order,
                )
            })
            .collect();
        groups.sort_by_key(|group| (group.primary.title.to_lowercase(), group.group_id.clone()));
        groups
    }

    fn group_memberships(groups: &[GroupedGameEntry]) -> Vec<Vec<String>> {
        let mut memberships: Vec<Vec<String>> = groups
            .iter()
            .map(|group| {
                let mut keys: Vec<String> = group.copies.iter().map(game_key).collect();
                keys.sort();
                keys
            })
            .collect();
        memberships.sort();
        memberships
    }

    fn set_confident_metadata(entry: &mut UnifiedGameEntry, title: &str) {
        entry.metadata = Some(GameRichMetadata {
            game_key: game_key(entry),
            title: title.to_owned(),
            description: None,
            developer: None,
            publisher: None,
            franchise: None,
            canonical_id: None,
            release_year: Some("2020".to_owned()),
            genres: vec![],
            cover_path: None,
            cover_aspect: None,
            cover_width: None,
            cover_height: None,
            hero_path: None,
            logo_path: None,
            icon_path: None,
            gallery_assets: vec![],
            source: "test".to_owned(),
            match_confidence: Some(1.0),
            user_locked: false,
            schema_version: 3,
            updated_at: Utc::now(),
        });
    }

    #[test]
    fn catalog_copy_is_labeled_and_does_not_override_an_owned_copy() {
        let owned = make_entry("Alpha Odyssey", StoreKind::Xbox, "owned", false, false);
        let mut catalog = make_entry("Alpha Odyssey", StoreKind::Xbox, "catalog", false, false);
        catalog.status.owned_cloud_only = false;
        catalog.game_pass_catalog = Some(true);
        let groups = group_library_entries(&[catalog, owned], &HashSet::new(), &DedupConfig::default());
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].primary.store_app_id, "owned");
        let catalog_copy = groups[0].copies.iter().find(|c| c.game_pass_catalog == Some(true)).unwrap();
        assert_eq!(copy_status(catalog_copy), StoreCopyStatus::GamePassCatalog);
    }

    #[test]
    fn indexed_grouping_matches_pairwise_reference() {
        let mut entries = vec![
            make_entry(
                "Chronicles of Aethel II",
                StoreKind::Gog,
                "600",
                false,
                true,
            ),
            make_entry(
                "Chronicles of Aethel 2",
                StoreKind::Ea,
                "ea-600",
                false,
                false,
            ),
            make_entry(
                "Delta Horizon™: Definitive Edition",
                StoreKind::Steam,
                "500",
                true,
                false,
            ),
            make_entry("Delta Horizon", StoreKind::Epic, "ep-delta", false, false),
            make_entry(
                "Nebula Adventure Squad",
                StoreKind::Steam,
                "700",
                false,
                false,
            ),
            make_entry(
                "Nebula Adventur Squad",
                StoreKind::Epic,
                "ep-700",
                false,
                false,
            ),
            make_entry("Echo Base", StoreKind::Gog, "echo-gog", false, false),
            make_entry(
                "Echo Base - Amazon Prime",
                StoreKind::Amazon,
                "echo-amz",
                false,
                false,
            ),
            make_entry(
                "Echo Base Remastered",
                StoreKind::Steam,
                "echo-remaster",
                false,
                false,
            ),
            make_entry("Echo Base", StoreKind::Epic, "echo-excluded", false, false),
        ];
        let mut metadata_alias_a =
            make_entry("Store Alpha Alias", StoreKind::Steam, "meta-a", false, false);
        let mut metadata_alias_b =
            make_entry("Store Beta Alias", StoreKind::Epic, "meta-b", false, false);
        set_confident_metadata(&mut metadata_alias_a, "Shared Metadata Title");
        set_confident_metadata(&mut metadata_alias_b, "Shared Metadata Title");
        entries.extend([metadata_alias_a, metadata_alias_b]);
        let mut exclusions = HashSet::new();
        exclusions.insert("epic:echo-excluded".to_owned());

        for config in [
            DedupConfig::default(),
            DedupConfig {
                hide_duplicates: true,
                fuzzy_matching: false,
                store_priority_order: default_store_priority_order(),
            },
        ] {
            let actual = group_library_entries(&entries, &exclusions, &config);
            let expected = pairwise_reference_groups(&entries, &exclusions, &config);
            assert_eq!(group_memberships(&actual), group_memberships(&expected));
        }
    }

    #[test]
    fn groups_exact_multi_store_title_and_prefers_installed_then_store_priority() {
        let entries = vec![
            make_entry("Alpha Odyssey", StoreKind::Epic, "ep-1", false, false),
            make_entry("Alpha Odyssey", StoreKind::Steam, "101", true, false),
            make_entry("Alpha Odyssey", StoreKind::Gog, "9090", false, false),
        ];

        let groups = group_library_entries(&entries, &HashSet::new(), &DedupConfig::default());
        assert_eq!(groups.len(), 1);
        let g = &groups[0];
        assert_eq!(g.copies.len(), 3);
        assert_eq!(g.store_badges.len(), 3);
        assert!(g.has_installed_copy);
        assert!(!g.has_archived_copy);
        // Installed Steam copy beats cloud GOG copy regardless of store priority order.
        assert_eq!(g.primary.store, StoreKind::Steam);
        assert!(g.store_badges[0].is_primary);
        assert_eq!(g.store_badges[0].status, StoreCopyStatus::Installed);
        // Next badge follows default store priority (GOG before Epic).
        assert_eq!(g.store_badges[1].store, StoreKind::Gog);
        assert_eq!(g.store_badges[2].store, StoreKind::Epic);

        // When all are cloud-only, custom store_priority_order picks primary deterministically.
        let cloud_entries = vec![
            make_entry("Alpha Odyssey", StoreKind::Steam, "101", false, false),
            make_entry("Alpha Odyssey", StoreKind::Epic, "ep-1", false, false),
        ];
        let custom_cfg = DedupConfig {
            hide_duplicates: true,
            fuzzy_matching: true,
            store_priority_order: vec![StoreKind::Epic, StoreKind::Steam],
        };
        let custom_groups = group_library_entries(&cloud_entries, &HashSet::new(), &custom_cfg);
        assert_eq!(custom_groups[0].primary.store, StoreKind::Epic);
    }

    #[test]
    fn sequel_and_variant_guard_prevents_false_merges() {
        let entries = vec![
            make_entry("Alpha Quest", StoreKind::Steam, "10", true, false),
            make_entry("Alpha Quest 2", StoreKind::Gog, "20", false, false),
            make_entry("Beta Chronicles II", StoreKind::Steam, "30", true, false),
            make_entry("Beta Chronicles III", StoreKind::Epic, "31", false, false),
            make_entry("Gamma Zero", StoreKind::Steam, "40", true, false),
            make_entry("Gamma Zero Demo", StoreKind::Gog, "41", false, false),
            make_entry("Gamma Zero Soundtrack", StoreKind::Epic, "42", false, false),
            make_entry("Portal", StoreKind::Steam, "400", true, false),
            make_entry("Postal", StoreKind::Gog, "401", false, false),
        ];

        let groups = group_library_entries(&entries, &HashSet::new(), &DedupConfig::default());
        assert_eq!(
            groups.len(),
            entries.len(),
            "none of these distinct sequels, demos, soundtracks, or single-letter different words may merge"
        );
    }

    #[test]
    fn merges_editions_roman_numerals_and_respects_fuzzy_toggle() {
        let entries = vec![
            make_entry(
                "Delta Horizon™: Definitive Edition",
                StoreKind::Steam,
                "500",
                true,
                false,
            ),
            make_entry("Delta Horizon", StoreKind::Epic, "ep-delta", false, false),
            make_entry("Chronicles of Aethel II", StoreKind::Gog, "600", false, true),
            make_entry("Chronicles of Aethel 2", StoreKind::Ea, "ea-600", false, false),
        ];

        let groups = group_library_entries(&entries, &HashSet::new(), &DedupConfig::default());
        assert_eq!(groups.len(), 2);
        let delta = groups
            .iter()
            .find(|g| g.primary.title.contains("Delta Horizon"))
            .unwrap();
        assert_eq!(delta.copies.len(), 2);
        let aethel = groups
            .iter()
            .find(|g| g.primary.title.contains("Aethel"))
            .unwrap();
        assert_eq!(aethel.copies.len(), 2);
        assert!(aethel.has_archived_copy);

        // Fuzzy minor typo drift merges only when fuzzy_matching is enabled.
        let fuzzy_entries = vec![
            make_entry("Nebula Adventure Squad", StoreKind::Steam, "700", false, false),
            make_entry("Nebula Adventur Squad", StoreKind::Epic, "ep-700", false, false),
        ];
        let fuzzy_on = group_library_entries(
            &fuzzy_entries,
            &HashSet::new(),
            &DedupConfig {
                hide_duplicates: true,
                fuzzy_matching: true,
                store_priority_order: default_store_priority_order(),
            },
        );
        assert_eq!(fuzzy_on.len(), 1);

        let fuzzy_off = group_library_entries(
            &fuzzy_entries,
            &HashSet::new(),
            &DedupConfig {
                hide_duplicates: true,
                fuzzy_matching: false,
                store_priority_order: default_store_priority_order(),
            },
        );
        assert_eq!(fuzzy_off.len(), 2);
    }

    #[test]
    fn merges_via_canonical_id_and_blocks_year_mismatched_fuzzy_remakes() {
        let mut steam_copy = make_entry("Starlight", StoreKind::Steam, "999", true, false);
        steam_copy.metadata = Some(GameRichMetadata {
            game_key: "steam:999".to_owned(),
            title: "Starlight".to_owned(),
            description: None,
            developer: None,
            publisher: None,
            franchise: None,
            canonical_id: Some("steam:999".to_owned()),
            release_year: Some("2020".to_owned()),
            genres: vec![],
            cover_path: None,
            cover_aspect: None,
            cover_width: None,
            cover_height: None,
            hero_path: None,
            logo_path: None,
            icon_path: None,
            gallery_assets: vec![],
            source: "steam_exact_id".to_owned(),
            match_confidence: Some(1.0),
            user_locked: false,
            schema_version: 3,
            updated_at: Utc::now(),
        });

        let mut epic_alias = make_entry("SL: Director Cut", StoreKind::Epic, "ep-sl", false, false);
        epic_alias.metadata = Some(GameRichMetadata {
            game_key: "epic:ep-sl".to_owned(),
            title: "Starlight".to_owned(),
            description: None,
            developer: None,
            publisher: None,
            franchise: None,
            canonical_id: Some("steam:999".to_owned()),
            release_year: Some("2020".to_owned()),
            genres: vec![],
            cover_path: None,
            cover_aspect: None,
            cover_width: None,
            cover_height: None,
            hero_path: None,
            logo_path: None,
            icon_path: None,
            gallery_assets: vec![],
            source: "pcgamingwiki".to_owned(),
            match_confidence: Some(1.0),
            user_locked: false,
            schema_version: 3,
            updated_at: Utc::now(),
        });

        let groups = group_library_entries(
            &[steam_copy, epic_alias],
            &HashSet::new(),
            &DedupConfig::default(),
        );
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].copies.len(), 2);

        // Exclusions prevent merging
        let mut exclusions = HashSet::new();
        exclusions.insert("epic:ep-sl".to_owned());
        let split_groups = group_library_entries(
            &[
                make_entry("Horizon Shift", StoreKind::Steam, "1", true, false),
                make_entry("Horizon Shift", StoreKind::Epic, "ep-sl", false, false),
            ],
            &exclusions,
            &DedupConfig::default(),
        );
        assert_eq!(split_groups.len(), 2);

        // Release year gap > 2 blocks Tier 3 fuzzy merge
        let mut old_game = make_entry("Shadow Realm Classic", StoreKind::Gog, "11", false, false);
        old_game.metadata = Some(GameRichMetadata {
            game_key: "gog:11".to_owned(),
            title: "Shadow Realm Classic".to_owned(),
            description: None,
            developer: None,
            publisher: None,
            franchise: None,
            canonical_id: None,
            release_year: Some("2001".to_owned()),
            genres: vec![],
            cover_path: None,
            cover_aspect: None,
            cover_width: None,
            cover_height: None,
            hero_path: None,
            logo_path: None,
            icon_path: None,
            gallery_assets: vec![],
            source: "gog".to_owned(),
            match_confidence: Some(1.0),
            user_locked: false,
            schema_version: 3,
            updated_at: Utc::now(),
        });
        let mut new_game = make_entry("Shadow Realm Reborn", StoreKind::Steam, "12", false, false);
        new_game.metadata = Some(GameRichMetadata {
            game_key: "steam:12".to_owned(),
            title: "Shadow Realm Reborn".to_owned(),
            description: None,
            developer: None,
            publisher: None,
            franchise: None,
            canonical_id: None,
            release_year: Some("2024".to_owned()),
            genres: vec![],
            cover_path: None,
            cover_aspect: None,
            cover_width: None,
            cover_height: None,
            hero_path: None,
            logo_path: None,
            icon_path: None,
            gallery_assets: vec![],
            source: "steam".to_owned(),
            match_confidence: Some(1.0),
            user_locked: false,
            schema_version: 3,
            updated_at: Utc::now(),
        });
        let remake_groups =
            group_library_entries(&[old_game, new_game], &HashSet::new(), &DedupConfig::default());
        assert_eq!(remake_groups.len(), 2);
    }

    #[test]
    fn same_store_sku_and_promo_variants_merge_and_rejects_upgrades_and_same_store_fuzzy() {
        let entries = vec![
            make_entry("Echo Base", StoreKind::Gog, "100001", false, false),
            make_entry("Echo Base", StoreKind::Gog, "100002", true, false),
            make_entry("Echo Base - Amazon Prime", StoreKind::Gog, "100003", false, false),
            make_entry("Echo Base (Classic)", StoreKind::Gog, "100004", false, false),
            make_entry("Echo Base Remastered", StoreKind::Gog, "100005", false, false),
            make_entry(
                "Echo Base - Game of the Year Edition Deluxe",
                StoreKind::Gog,
                "100006",
                false,
                false,
            ),
            make_entry("Echo Base Deluxe Upgrade", StoreKind::Gog, "100007", false, false),
            make_entry("Echo Base DLC", StoreKind::Gog, "100008", false, false),
        ];

        let groups = group_library_entries(&entries, &HashSet::new(), &DedupConfig::default());
        // All 6 base/SKU/promo/edition copies merge into 1 group, while Deluxe Upgrade and DLC stay separate.
        assert_eq!(groups.len(), 3);
        let main = groups
            .iter()
            .find(|g| g.copies.len() == 6)
            .expect("all 6 base/promo/classic/edition copies should group together");
        assert_eq!(main.primary.store_app_id, "100002");
        assert!(main.has_installed_copy);
        assert_eq!(main.store_badges.len(), 1);
        assert_eq!(main.store_badges[0].store, StoreKind::Gog);
        assert_eq!(main.store_badges[0].status, StoreCopyStatus::Installed);

        // Same-store near-typo titles must NOT merge via Tier 3 fuzzy matching.
        let same_store_typos = vec![
            make_entry("Nebula Adventure Squad", StoreKind::Gog, "201", false, false),
            make_entry("Nebula Adventur Squad", StoreKind::Gog, "202", false, false),
        ];
        let split_groups = group_library_entries(
            &same_store_typos,
            &HashSet::new(),
            &DedupConfig::default(),
        );
        assert_eq!(split_groups.len(), 2);
    }
}
