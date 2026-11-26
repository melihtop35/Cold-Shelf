//! Multi-Layered Smart Bundle & Best-Fit Planner for Multi-Game ColdShelf Vaults.
//!
//! Strictly obeys the Zero-Hardcoding & General-Purpose Engineering Law:
//! generates up to 4 deduplicated scenarios (`franchise`, `best_fit` 0/1 knapsack,
//! `max_count` compact multi-pack, and `same_store`) using real cached metadata
//! (franchise/series, developers, publishers, genres) plus generic title normalization.

use crate::advisor::{advise_media, MIN_OVERHEAD_MARGIN_BYTES};
use crate::model::{GameEntry, GameRichMetadata};
use crate::storage::ClassifiedStorageVolume;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

const KNAPSACK_BUCKETS: usize = 2000;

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

/// Scenario family identifier emitted by the Smart Bundle Planner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundleScenarioKind {
    Franchise,
    BestFit,
    MaxCount,
    SameStore,
}

/// Game installation annotated with calibrated compressed budget and real metadata affinity keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SizedGameCandidate {
    pub game: GameEntry,
    pub estimated_compressed_bytes: u64,
    pub required_bytes_with_margin: u64,
    pub series_key: String,
    pub series_label: String,
    #[serde(default)]
    pub developers: Vec<String>,
    #[serde(default)]
    pub publishers: Vec<String>,
    #[serde(default)]
    pub genres: Vec<String>,
}

/// Single game item placed inside a proposed bundle scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedGameItem {
    pub game: GameEntry,
    pub estimated_bytes: u64,
    pub is_anchor: bool,
    pub affinity_tag: Option<String>,
}

/// One ranked Multi-Game Vault packing scenario with utilization metrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleScenario {
    pub id: String,
    pub kind: BundleScenarioKind,
    pub reason_badge: String,
    pub title: String,
    pub description: String,
    pub suggested_vault_label: String,
    pub games: Vec<PlannedGameItem>,
    pub total_estimated_bytes: u64,
    pub remaining_free_bytes: u64,
    pub utilization_pct: f64,
}

/// Full planning response returned for a target drive (Auto Best-Fit or Companion mode).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultBundlePlan {
    pub target_mount_path: String,
    pub target_label: String,
    pub available_free_bytes: u64,
    pub anchor_game_key: Option<String>,
    pub scenarios: Vec<BundleScenario>,
    pub all_fitting_candidates: Vec<PlannedGameItem>,
}

struct ScenarioHeader<'a> {
    id: &'a str,
    kind: BundleScenarioKind,
    title: String,
    description: String,
    suggested_vault_label: String,
    total_free_bytes: u64,
}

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
fn affinity_match(anchor: &SizedGameCandidate, other: &SizedGameCandidate) -> Option<(u8, String)> {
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

/// Computes calibrated compressed + overhead budget estimates and metadata tags for candidate games.
pub fn prepare_sized_candidates(
    games: &[GameEntry],
    metadata_map: &HashMap<String, GameRichMetadata>,
    compression_level: i32,
) -> Vec<SizedGameCandidate> {
    games
        .iter()
        .map(|game| {
            let estimated_compressed_bytes = advise_media(&game.install_path, compression_level)
                .map(|rep| rep.estimated_compressed_bytes)
                .unwrap_or_else(|_| ((game.size_bytes as f64) * 0.85).ceil().max(1.0) as u64);
            let margin = (estimated_compressed_bytes / 50).max(MIN_OVERHEAD_MARGIN_BYTES);
            let required_bytes_with_margin = estimated_compressed_bytes.saturating_add(margin);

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
            let genres = meta
                .map(|m| m.genres.clone())
                .unwrap_or_default();

            SizedGameCandidate {
                game: game.clone(),
                estimated_compressed_bytes,
                required_bytes_with_margin,
                series_key,
                series_label,
                developers,
                publishers,
                genres,
            }
        })
        .collect()
}

/// Quantized 0/1 Knapsack selecting items maximizing utilized bytes without exceeding `budget`.
fn knapsack_maximize_bytes<'a>(
    items: &[&'a SizedGameCandidate],
    budget: u64,
) -> Vec<&'a SizedGameCandidate> {
    let eligible: Vec<&SizedGameCandidate> = items
        .iter()
        .copied()
        .filter(|c| c.required_bytes_with_margin <= budget && c.required_bytes_with_margin > 0)
        .collect();
    if eligible.is_empty() || budget == 0 {
        return Vec::new();
    }

    let unit = (budget / KNAPSACK_BUCKETS as u64).max(1);
    let max_cap = (budget / unit).min(KNAPSACK_BUCKETS as u64) as usize;
    if max_cap == 0 {
        return Vec::new();
    }

    let n = eligible.len();
    let weights: Vec<usize> = eligible
        .iter()
        .map(|c| {
            c.required_bytes_with_margin
                .div_ceil(unit)
                .clamp(1, max_cap as u64) as usize
        })
        .collect();

    let mut dp = vec![0u64; max_cap + 1];
    let mut keep = vec![vec![false; max_cap + 1]; n];

    for (i, item) in eligible.iter().enumerate() {
        let w = weights[i];
        let val = item.required_bytes_with_margin;
        for cap in (w..=max_cap).rev() {
            let cand_val = dp[cap - w].saturating_add(val);
            if cand_val > dp[cap] {
                dp[cap] = cand_val;
                keep[i][cap] = true;
            }
        }
    }

    let mut chosen = Vec::new();
    let mut cap = max_cap;
    let mut running_bytes = 0u64;
    for i in (0..n).rev() {
        if keep[i][cap] {
            let candidate = eligible[i];
            if running_bytes.saturating_add(candidate.required_bytes_with_margin) <= budget {
                running_bytes = running_bytes.saturating_add(candidate.required_bytes_with_margin);
                chosen.push(candidate);
                cap = cap.saturating_sub(weights[i]);
            }
        }
    }
    chosen.reverse();
    chosen
}

fn greedy_max_count<'a>(
    items: &[&'a SizedGameCandidate],
    budget: u64,
) -> Vec<&'a SizedGameCandidate> {
    let mut sorted: Vec<&SizedGameCandidate> = items
        .iter()
        .copied()
        .filter(|c| c.required_bytes_with_margin <= budget)
        .collect();
    sorted.sort_by_key(|c| (c.required_bytes_with_margin, c.game.title.to_lowercase()));

    let mut chosen = Vec::new();
    let mut used = 0u64;
    for item in sorted {
        if used.saturating_add(item.required_bytes_with_margin) <= budget {
            used = used.saturating_add(item.required_bytes_with_margin);
            chosen.push(item);
        }
    }
    chosen
}

fn build_scenario(
    header: ScenarioHeader<'_>,
    anchor: Option<&SizedGameCandidate>,
    companions: Vec<(&SizedGameCandidate, Option<String>)>,
) -> Option<BundleScenario> {
    let mut items = Vec::new();
    let mut total_estimated = 0u64;

    if let Some(anc) = anchor {
        total_estimated = total_estimated.saturating_add(anc.required_bytes_with_margin);
        items.push(PlannedGameItem {
            game: anc.game.clone(),
            estimated_bytes: anc.required_bytes_with_margin,
            is_anchor: true,
            affinity_tag: Some("anchor".to_owned()),
        });
    }

    for (cand, tag) in companions {
        total_estimated = total_estimated.saturating_add(cand.required_bytes_with_margin);
        items.push(PlannedGameItem {
            game: cand.game.clone(),
            estimated_bytes: cand.required_bytes_with_margin,
            is_anchor: false,
            affinity_tag: tag,
        });
    }

    if items.is_empty() || total_estimated > header.total_free_bytes {
        return None;
    }

    let remaining_free_bytes = header.total_free_bytes.saturating_sub(total_estimated);
    let utilization_pct = if header.total_free_bytes > 0 {
        ((total_estimated as f64 / header.total_free_bytes as f64) * 1000.0).round() / 10.0
    } else {
        0.0
    };

    let reason_badge = match header.kind {
        BundleScenarioKind::Franchise => "franchise",
        BundleScenarioKind::BestFit => "best_fit",
        BundleScenarioKind::MaxCount => "max_count",
        BundleScenarioKind::SameStore => "same_store",
    }
    .to_owned();

    Some(BundleScenario {
        id: header.id.to_owned(),
        kind: header.kind,
        reason_badge,
        title: header.title,
        description: header.description,
        suggested_vault_label: header.suggested_vault_label,
        games: items,
        total_estimated_bytes: total_estimated,
        remaining_free_bytes,
        utilization_pct,
    })
}

fn best_auto_cluster<'a>(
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
            let chosen = knapsack_maximize_bytes(&items, budget);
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

/// Core multi-layered bundle planning engine operating over pre-sized candidates & cached metadata.
pub fn plan_vault_bundles_from_candidates(
    target_mount_path: &str,
    target_label: &str,
    available_free_bytes: u64,
    candidates: &[SizedGameCandidate],
    anchor_game_key: Option<&str>,
) -> VaultBundlePlan {
    let anchor = anchor_game_key.and_then(|key| {
        candidates
            .iter()
            .find(|c| game_key(&c.game).eq_ignore_ascii_case(key))
    });

    let remaining_budget = if let Some(anc) = anchor {
        available_free_bytes.saturating_sub(anc.required_bytes_with_margin)
    } else {
        available_free_bytes
    };

    let pool: Vec<&SizedGameCandidate> = candidates
        .iter()
        .filter(|c| anchor.is_none_or(|a| game_key(&c.game) != game_key(&a.game)))
        .filter(|c| c.required_bytes_with_margin <= remaining_budget)
        .collect();

    let all_fitting_candidates = pool
        .iter()
        .map(|c| PlannedGameItem {
            game: c.game.clone(),
            estimated_bytes: c.required_bytes_with_margin,
            is_anchor: false,
            affinity_tag: Some(c.series_label.clone()),
        })
        .collect();

    let mut raw_scenarios: Vec<BundleScenario> = Vec::new();

    if let Some(anc) = anchor {
        if anc.required_bytes_with_margin <= available_free_bytes && !pool.is_empty() {
            // 1. Metadata-Driven Series / Studio / Genre Companion Scenario
            let mut related: Vec<(&SizedGameCandidate, u8, String)> = pool
                .iter()
                .filter_map(|&c| {
                    affinity_match(anc, c).map(|(tier, tag)| (c, tier, tag))
                })
                .collect();
            related.sort_by_key(|(c, tier, _)| (*tier, c.required_bytes_with_margin));

            let mut used = 0u64;
            let mut picked_rel = Vec::new();
            let mut primary_tag: Option<String> = None;
            for (c, _, tag) in related {
                if used.saturating_add(c.required_bytes_with_margin) <= remaining_budget {
                    if primary_tag.is_none() {
                        primary_tag = Some(tag.clone());
                    }
                    used = used.saturating_add(c.required_bytes_with_margin);
                    picked_rel.push((c, Some(tag)));
                }
            }
            if !picked_rel.is_empty() {
                let cluster_label = primary_tag.unwrap_or_else(|| anc.series_label.clone());
                if let Some(s) = build_scenario(
                    ScenarioHeader {
                        id: "companion-franchise",
                        kind: BundleScenarioKind::Franchise,
                        title: format!("{cluster_label} Collection Bundle"),
                        description: format!(
                            "Bundles {} with {} related series, studio, or genre title(s) into remaining drive space.",
                            anc.game.title,
                            picked_rel.len()
                        ),
                        suggested_vault_label: format!("Vault - {cluster_label} Collection"),
                        total_free_bytes: available_free_bytes,
                    },
                    Some(anc),
                    picked_rel,
                ) {
                    raw_scenarios.push(s);
                }
            }

            // 2. Space Maximizer (0/1 Knapsack over remaining space)
            let best_fit_picks: Vec<(&SizedGameCandidate, Option<String>)> =
                knapsack_maximize_bytes(&pool, remaining_budget)
                    .into_iter()
                    .map(|c| (c, Some("best_fit".to_owned())))
                    .collect();
            if !best_fit_picks.is_empty() {
                if let Some(s) = build_scenario(
                    ScenarioHeader {
                        id: "companion-best-fit",
                        kind: BundleScenarioKind::BestFit,
                        title: "Space Maximizer Companion Pack".to_owned(),
                        description:
                            "Maximizes remaining physical storage utilization using 0/1 best-fit packing."
                                .to_owned(),
                        suggested_vault_label: format!("Vault - {} + Max Fit", anc.series_label),
                        total_free_bytes: available_free_bytes,
                    },
                    Some(anc),
                    best_fit_picks,
                ) {
                    raw_scenarios.push(s);
                }
            }

            // 3. Max Game Count (Compact Multi-Pack)
            let max_count_picks: Vec<(&SizedGameCandidate, Option<String>)> =
                greedy_max_count(&pool, remaining_budget)
                    .into_iter()
                    .map(|c| (c, Some("compact_pack".to_owned())))
                    .collect();
            if !max_count_picks.is_empty() {
                let cnt = max_count_picks.len() + 1;
                if let Some(s) = build_scenario(
                    ScenarioHeader {
                        id: "companion-max-count",
                        kind: BundleScenarioKind::MaxCount,
                        title: format!("Multi-Pack ({cnt} Games Total)"),
                        description:
                            "Fits the highest number of compact titles alongside your selected game."
                                .to_owned(),
                        suggested_vault_label: format!("Vault - {} + {cnt} Pack", anc.series_label),
                        total_free_bytes: available_free_bytes,
                    },
                    Some(anc),
                    max_count_picks,
                ) {
                    raw_scenarios.push(s);
                }
            }

            // 4. Same-Store Collection
            let same_store_pool: Vec<&SizedGameCandidate> = pool
                .iter()
                .copied()
                .filter(|c| c.game.store == anc.game.store)
                .collect();
            let same_store_picks: Vec<(&SizedGameCandidate, Option<String>)> =
                knapsack_maximize_bytes(&same_store_pool, remaining_budget)
                    .into_iter()
                    .map(|c| (c, Some(format!("{:?}", c.game.store).to_lowercase())))
                    .collect();
            if !same_store_picks.is_empty() {
                let store_name = format!("{:?}", anc.game.store);
                if let Some(s) = build_scenario(
                    ScenarioHeader {
                        id: "companion-same-store",
                        kind: BundleScenarioKind::SameStore,
                        title: format!("{store_name} Store Bundle"),
                        description: format!(
                            "Groups installed {store_name} titles onto one physical drive."
                        ),
                        suggested_vault_label: format!("Vault - {store_name} Pack"),
                        total_free_bytes: available_free_bytes,
                    },
                    Some(anc),
                    same_store_picks,
                ) {
                    raw_scenarios.push(s);
                }
            }
        }
    } else if !pool.is_empty() {
        // Auto Best-Fit Mode
        // 1. Series / Developer / Publisher / Genre multi-game cluster
        if let Some((cluster_label, chosen)) = best_auto_cluster(&pool, available_free_bytes) {
            let picked: Vec<(&SizedGameCandidate, Option<String>)> = chosen
                .into_iter()
                .map(|c| (c, Some(cluster_label.clone())))
                .collect();
            if let Some(s) = build_scenario(
                ScenarioHeader {
                    id: "auto-franchise",
                    kind: BundleScenarioKind::Franchise,
                    title: format!("{cluster_label} Vault"),
                    description:
                        "Keeps related series, studio, or genre titles preserved together on one drive."
                            .to_owned(),
                    suggested_vault_label: format!("Vault - {cluster_label}"),
                    total_free_bytes: available_free_bytes,
                },
                None,
                picked,
            ) {
                raw_scenarios.push(s);
            }
        }

        // 2. Space Maximizer (0/1 Knapsack)
        let best_fit: Vec<(&SizedGameCandidate, Option<String>)> =
            knapsack_maximize_bytes(&pool, available_free_bytes)
                .into_iter()
                .map(|c| (c, Some("best_fit".to_owned())))
                .collect();
        if !best_fit.is_empty() {
            if let Some(s) = build_scenario(
                ScenarioHeader {
                    id: "auto-best-fit",
                    kind: BundleScenarioKind::BestFit,
                    title: "Space Maximizer (Optimal Fit)".to_owned(),
                    description:
                        "Uses 0/1 knapsack optimization to maximize physical drive space utilization."
                            .to_owned(),
                    suggested_vault_label: format!("Vault - {target_label} Max Fit"),
                    total_free_bytes: available_free_bytes,
                },
                None,
                best_fit,
            ) {
                raw_scenarios.push(s);
            }
        }

        // 3. Max Game Count (Compact Multi-Pack)
        let max_count: Vec<(&SizedGameCandidate, Option<String>)> =
            greedy_max_count(&pool, available_free_bytes)
                .into_iter()
                .map(|c| (c, Some("compact_pack".to_owned())))
                .collect();
        if !max_count.is_empty() {
            let cnt = max_count.len();
            if let Some(s) = build_scenario(
                ScenarioHeader {
                    id: "auto-max-count",
                    kind: BundleScenarioKind::MaxCount,
                    title: format!("Max Game Count ({cnt} Titles)"),
                    description:
                        "Archives the highest number of smaller & compact games onto this medium."
                            .to_owned(),
                    suggested_vault_label: format!("Vault - {cnt} Games"),
                    total_free_bytes: available_free_bytes,
                },
                None,
                max_count,
            ) {
                raw_scenarios.push(s);
            }
        }

        // 4. Same-Store Dominant Collection
        let mut by_store: BTreeMap<String, Vec<&SizedGameCandidate>> = BTreeMap::new();
        for &c in &pool {
            by_store
                .entry(format!("{:?}", c.game.store))
                .or_default()
                .push(c);
        }
        if let Some((store_name, store_items)) = by_store
            .into_iter()
            .filter(|(_, items)| items.len() >= 2)
            .max_by_key(|(_, items)| {
                let packed = knapsack_maximize_bytes(items, available_free_bytes);
                packed.iter().map(|c| c.required_bytes_with_margin).sum::<u64>()
            })
        {
            let chosen = knapsack_maximize_bytes(&store_items, available_free_bytes);
            if chosen.len() >= 2 {
                let picked: Vec<(&SizedGameCandidate, Option<String>)> = chosen
                    .into_iter()
                    .map(|c| (c, Some(store_name.to_lowercase())))
                    .collect();
                if let Some(s) = build_scenario(
                    ScenarioHeader {
                        id: "auto-same-store",
                        kind: BundleScenarioKind::SameStore,
                        title: format!("{store_name} Library Vault"),
                        description: format!("Packs installed {store_name} titles together cleanly."),
                        suggested_vault_label: format!("Vault - {store_name}"),
                        total_free_bytes: available_free_bytes,
                    },
                    None,
                    picked,
                ) {
                    raw_scenarios.push(s);
                }
            }
        }
    }

    // Deduplicate identical game sets, preserving priority ordering & up to 4 scenarios
    let mut seen_sets: HashSet<Vec<String>> = HashSet::new();
    let mut scenarios = Vec::new();
    for s in raw_scenarios {
        let mut keys: Vec<String> = s.games.iter().map(|g| game_key(&g.game)).collect();
        keys.sort();
        if seen_sets.insert(keys) {
            scenarios.push(s);
        }
        if scenarios.len() >= 4 {
            break;
        }
    }

    VaultBundlePlan {
        target_mount_path: target_mount_path.to_owned(),
        target_label: target_label.to_owned(),
        available_free_bytes,
        anchor_game_key: anchor.map(|a| game_key(&a.game)),
        scenarios,
        all_fitting_candidates,
    }
}

/// High-level planner entrypoint: sizes installed games against `target_volume` cleanly (read-only).
pub fn plan_vault_bundles(
    target_volume: &ClassifiedStorageVolume,
    installed_games: &[GameEntry],
    metadata_map: &HashMap<String, GameRichMetadata>,
    anchor_game_key: Option<&str>,
    compression_level: i32,
) -> VaultBundlePlan {
    let sized = prepare_sized_candidates(installed_games, metadata_map, compression_level);
    plan_vault_bundles_from_candidates(
        &target_volume.mount_path,
        &target_volume.label,
        target_volume.free_bytes,
        &sized,
        anchor_game_key,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Platform, StoreKind};
    use std::path::PathBuf;

    fn cand_with_meta(
        title: &str,
        store: StoreKind,
        app_id: &str,
        mib: u64,
        developers: &[&str],
        publishers: &[&str],
        genres: &[&str],
        franchise: Option<&str>,
    ) -> SizedGameCandidate {
        let (sk, sl) = extract_series_info(title, franchise);
        let bytes = mib * 1024 * 1024;
        SizedGameCandidate {
            game: GameEntry {
                title: title.to_owned(),
                store,
                store_app_id: app_id.to_owned(),
                build_version: "1.0".to_owned(),
                install_path: PathBuf::from(format!("games/{app_id}")),
                install_dir_name: app_id.to_owned(),
                executable_rel_path: None,
                size_bytes: bytes,
                platform: Platform::current(),
            },
            estimated_compressed_bytes: bytes,
            required_bytes_with_margin: bytes,
            series_key: sk,
            series_label: sl,
            developers: developers.iter().map(|s| (*s).to_owned()).collect(),
            publishers: publishers.iter().map(|s| (*s).to_owned()).collect(),
            genres: genres.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn clusters_generic_series_by_normalized_prefix_without_hardcoding() {
        let candidates = vec![
            cand_with_meta("Alpha Quest 1", StoreKind::Steam, "aq1", 500, &[], &[], &[], None),
            cand_with_meta(
                "Alpha Quest 2: Northern Winds",
                StoreKind::Steam,
                "aq2",
                1_800,
                &[],
                &[],
                &[],
                None,
            ),
            cand_with_meta("Alpha Quest III", StoreKind::Steam, "aq3", 2_200, &[], &[], &[], None),
            cand_with_meta("Nebula Racer", StoreKind::Gog, "nr1", 6_000, &[], &[], &[], None),
            cand_with_meta("Puzzle Sphere", StoreKind::Epic, "ps1", 200, &[], &[], &[], None),
        ];

        let plan = plan_vault_bundles_from_candidates(
            "/mnt/usb16",
            "USB-16",
            16 * 1024 * 1024 * 1024,
            &candidates,
            Some("steam:aq1"),
        );

        assert!(!plan.scenarios.is_empty());
        let first = &plan.scenarios[0];
        assert_eq!(first.kind, BundleScenarioKind::Franchise);
        let titles: Vec<&str> = first.games.iter().map(|g| g.game.title.as_str()).collect();
        assert!(titles.contains(&"Alpha Quest 1"));
        assert!(titles.contains(&"Alpha Quest 2: Northern Winds"));
        assert!(titles.contains(&"Alpha Quest III"));
        assert!(!titles.contains(&"Nebula Racer"));
        assert!(!titles.contains(&"Puzzle Sphere"));
    }

    #[test]
    fn clusters_arbitrary_studio_games_via_developer_and_publisher_metadata() {
        let candidates = vec![
            cand_with_meta(
                "Orbital Drift",
                StoreKind::Steam,
                "od1",
                1_200,
                &["Studio X"],
                &["Publisher Y"],
                &["Strategy"],
                None,
            ),
            cand_with_meta(
                "Solar Forge",
                StoreKind::Epic,
                "sf1",
                1_600,
                &["Studio X"],
                &["Indies Collective"],
                &["Simulation"],
                None,
            ),
            cand_with_meta(
                "Void Runner",
                StoreKind::Gog,
                "vr1",
                900,
                &["Studio Z"],
                &["Publisher Y"],
                &["Racing"],
                None,
            ),
            cand_with_meta(
                "Completely Unrelated",
                StoreKind::Manual,
                "cu1",
                4_000,
                &["Other Dev"],
                &["Other Pub"],
                &["RPG"],
                None,
            ),
        ];

        // Companion mode anchored on Orbital Drift -> pulls Solar Forge (same developer "Studio X")
        // AND Void Runner (same publisher "Publisher Y"), across completely different storefronts!
        let plan = plan_vault_bundles_from_candidates(
            "/mnt/usb16",
            "USB-16",
            16 * 1024 * 1024 * 1024,
            &candidates,
            Some("steam:od1"),
        );
        let first = &plan.scenarios[0];
        assert_eq!(first.kind, BundleScenarioKind::Franchise);
        let titles: Vec<&str> = first.games.iter().map(|g| g.game.title.as_str()).collect();
        assert!(titles.contains(&"Orbital Drift"));
        assert!(titles.contains(&"Solar Forge"));
        assert!(titles.contains(&"Void Runner"));
        assert!(!titles.contains(&"Completely Unrelated"));

        // Auto mode (no anchor) -> detects Studio X cluster automatically
        let auto_plan = plan_vault_bundles_from_candidates(
            "/mnt/usb16",
            "USB-16",
            16 * 1024 * 1024 * 1024,
            &candidates,
            None,
        );
        let auto_cluster = auto_plan
            .scenarios
            .iter()
            .find(|s| s.kind == BundleScenarioKind::Franchise)
            .unwrap();
        assert!(auto_cluster.title.contains("Studio X"));
    }

    #[test]
    fn falls_back_to_shared_genre_when_no_series_or_studio_matches() {
        let candidates = vec![
            cand_with_meta(
                "Amber Bastion",
                StoreKind::Steam,
                "ab1",
                1_000,
                &["Dev A"],
                &["Pub A"],
                &["Tactical RPG"],
                None,
            ),
            cand_with_meta(
                "Iron Citadel",
                StoreKind::Gog,
                "ic1",
                1_400,
                &["Dev B"],
                &["Pub B"],
                &["Tactical RPG"],
                None,
            ),
            cand_with_meta(
                "Pixel Hop",
                StoreKind::Epic,
                "ph1",
                500,
                &["Dev C"],
                &["Pub C"],
                &["Platformer"],
                None,
            ),
        ];

        let plan = plan_vault_bundles_from_candidates(
            "/mnt/usb8",
            "USB-8",
            8 * 1024 * 1024 * 1024,
            &candidates,
            Some("steam:ab1"),
        );
        let first = &plan.scenarios[0];
        assert_eq!(first.kind, BundleScenarioKind::Franchise);
        let titles: Vec<&str> = first.games.iter().map(|g| g.game.title.as_str()).collect();
        assert!(titles.contains(&"Amber Bastion"));
        assert!(titles.contains(&"Iron Citadel"));
        assert!(!titles.contains(&"Pixel Hop"));
    }

    #[test]
    fn generates_diverse_space_maximizer_and_max_count_scenarios() {
        let candidates = vec![
            cand_with_meta("Title A", StoreKind::Steam, "a1", 6_500, &[], &[], &[], None),
            cand_with_meta("Title B", StoreKind::Gog, "b1", 3_200, &[], &[], &[], None),
            cand_with_meta("Compact 1", StoreKind::Manual, "c1", 300, &[], &[], &[], None),
            cand_with_meta("Compact 2", StoreKind::Manual, "c2", 400, &[], &[], &[], None),
            cand_with_meta("Compact 3", StoreKind::Manual, "c3", 500, &[], &[], &[], None),
            cand_with_meta("Compact 4", StoreKind::Manual, "c4", 600, &[], &[], &[], None),
        ];

        let plan = plan_vault_bundles_from_candidates(
            "/mnt/usb10",
            "USB-10",
            10_240 * 1024 * 1024,
            &candidates,
            None,
        );

        let best_fit = plan
            .scenarios
            .iter()
            .find(|s| s.kind == BundleScenarioKind::BestFit)
            .unwrap();
        let max_count = plan
            .scenarios
            .iter()
            .find(|s| s.kind == BundleScenarioKind::MaxCount)
            .unwrap();

        assert!(best_fit.total_estimated_bytes >= 9_900 * 1024 * 1024);
        assert_eq!(max_count.games.len(), 5);
        assert!(max_count.utilization_pct < best_fit.utilization_pct);
    }
}
