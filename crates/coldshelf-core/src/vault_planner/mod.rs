//! Multi-Layered Smart Bundle & Best-Fit Planner for Multi-Game ColdShelf Vaults.
//!
//! Generates up to 4 distinct, deduplicated scenarios (`franchise`, `best_fit` 0/1 knapsack,
//! `max_count` indie multi-pack, and `same_store`) in both Auto Best-Fit and Anchor Companion modes.

use crate::advisor::{advise_media, MIN_OVERHEAD_MARGIN_BYTES};
use crate::model::GameEntry;
use crate::storage::ClassifiedStorageVolume;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

const KNAPSACK_BUCKETS: usize = 2000;

/// Scenario family identifier emitted by the Smart Bundle Planner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundleScenarioKind {
    Franchise,
    BestFit,
    MaxCount,
    SameStore,
}

/// Game installation annotated with calibrated compressed budget & franchise affinity keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SizedGameCandidate {
    pub game: GameEntry,
    pub estimated_compressed_bytes: u64,
    pub required_bytes_with_margin: u64,
    pub franchise_key: String,
    pub franchise_label: String,
    pub universe_key: Option<String>,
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

/// Normalizes a game title into `(franchise_key, display_label, optional_universe_key)`.
pub fn extract_franchise_info(title: &str) -> (String, String, Option<String>) {
    let cleaned = title
        .replace(['™', '®', '©'], "")
        .replace('—', ":")
        .replace(" - ", ":");
    let primary = cleaned.split(':').next().unwrap_or(&cleaned).trim();

    let stop_tokens: HashSet<&str> = [
        "remastered",
        "definitive",
        "edition",
        "goty",
        "recut",
        "enhanced",
        "complete",
        "anniversary",
        "hd",
        "special",
        "genesis",
        "warmastered",
        "episode",
        "source",
        "alyx",
        "opposing",
        "force",
        "blue",
        "shift",
        "cut",
        "directors",
        "director",
        "year",
        "i",
        "ii",
        "iii",
        "iv",
        "v",
        "vi",
        "vii",
        "viii",
    ]
    .into_iter()
    .collect();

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
        if stop_tokens.contains(lower.as_str()) || lower.chars().all(|c| c.is_ascii_digit()) {
            break;
        }
        words.push(alnum);
    }

    if words.is_empty() {
        let fallback_key = title
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || c.is_ascii_whitespace())
            .collect::<String>()
            .trim()
            .to_owned();
        let key = if fallback_key.is_empty() {
            "collection".to_owned()
        } else {
            fallback_key
        };
        return (key, title.trim().to_owned(), None);
    }

    let word_refs: Vec<&str> = words.iter().map(String::as_str).collect();
    let display_label = title_case_words(&word_refs);
    let franchise_key = words
        .iter()
        .map(|w| w.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join(" ");

    let universe_key = if matches!(
        franchise_key.as_str(),
        "half-life"
            | "half life"
            | "portal"
            | "counter-strike"
            | "counter strike"
            | "team fortress"
            | "left 4 dead"
            | "day of defeat"
    ) {
        Some("valve".to_owned())
    } else if franchise_key.starts_with("darksiders") {
        Some("darksiders".to_owned())
    } else if franchise_key.contains("witcher") {
        Some("witcher".to_owned())
    } else if franchise_key.starts_with("metro") {
        Some("metro".to_owned())
    } else {
        None
    };

    (franchise_key, display_label, universe_key)
}

/// Computes calibrated compressed + overhead budget estimates for candidate installed games.
pub fn prepare_sized_candidates(
    games: &[GameEntry],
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
            let (franchise_key, franchise_label, universe_key) =
                extract_franchise_info(&game.title);

            SizedGameCandidate {
                game: game.clone(),
                estimated_compressed_bytes,
                required_bytes_with_margin,
                franchise_key,
                franchise_label,
                universe_key,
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

#[allow(clippy::too_many_arguments)]
fn build_scenario(
    id: &str,
    kind: BundleScenarioKind,
    title: String,
    description: String,
    suggested_vault_label: String,
    anchor: Option<&SizedGameCandidate>,
    companions: Vec<(&SizedGameCandidate, Option<String>)>,
    total_free_bytes: u64,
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

    if items.is_empty() || total_estimated > total_free_bytes {
        return None;
    }

    let remaining_free_bytes = total_free_bytes.saturating_sub(total_estimated);
    let utilization_pct = if total_free_bytes > 0 {
        ((total_estimated as f64 / total_free_bytes as f64) * 1000.0).round() / 10.0
    } else {
        0.0
    };

    let reason_badge = match kind {
        BundleScenarioKind::Franchise => "franchise",
        BundleScenarioKind::BestFit => "best_fit",
        BundleScenarioKind::MaxCount => "max_count",
        BundleScenarioKind::SameStore => "same_store",
    }
    .to_owned();

    Some(BundleScenario {
        id: id.to_owned(),
        kind,
        reason_badge,
        title,
        description,
        suggested_vault_label,
        games: items,
        total_estimated_bytes: total_estimated,
        remaining_free_bytes,
        utilization_pct,
    })
}

/// Core multi-layered bundle planning engine operating over pre-sized candidates.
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
            affinity_tag: Some(c.franchise_label.clone()),
        })
        .collect();

    let mut raw_scenarios: Vec<BundleScenario> = Vec::new();

    if let Some(anc) = anchor {
        if anc.required_bytes_with_margin <= available_free_bytes && !pool.is_empty() {
            // 1. Franchise / Universe / Store affinity companion scenario
            let mut related: Vec<(&SizedGameCandidate, u8, String)> = pool
                .iter()
                .filter_map(|&c| {
                    if c.franchise_key == anc.franchise_key {
                        Some((c, 0, c.franchise_label.clone()))
                    } else if anc.universe_key.is_some() && c.universe_key == anc.universe_key {
                        Some((
                            c,
                            1,
                            anc.universe_key
                                .as_deref()
                                .unwrap_or("collection")
                                .to_ascii_uppercase(),
                        ))
                    } else {
                        None
                    }
                })
                .collect();
            related.sort_by_key(|(c, tier, _)| (*tier, c.required_bytes_with_margin));

            let mut used = 0u64;
            let mut picked_rel = Vec::new();
            for (c, _, tag) in related {
                if used.saturating_add(c.required_bytes_with_margin) <= remaining_budget {
                    used = used.saturating_add(c.required_bytes_with_margin);
                    picked_rel.push((c, Some(tag)));
                }
            }
            if !picked_rel.is_empty() {
                if let Some(s) = build_scenario(
                    "companion-franchise",
                    BundleScenarioKind::Franchise,
                    format!("{} Collection Bundle", anc.franchise_label),
                    format!(
                        "Bundles {} with {} related franchise/universe title(s) into remaining drive space.",
                        anc.game.title,
                        picked_rel.len()
                    ),
                    format!("Vault - {} Collection", anc.franchise_label),
                    Some(anc),
                    picked_rel,
                    available_free_bytes,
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
                    "companion-best-fit",
                    BundleScenarioKind::BestFit,
                    "Space Maximizer Companion Pack".to_owned(),
                    "Maximizes remaining physical storage utilization using 0/1 best-fit packing."
                        .to_owned(),
                    format!("Vault - {} + Max Fit", anc.franchise_label),
                    Some(anc),
                    best_fit_picks,
                    available_free_bytes,
                ) {
                    raw_scenarios.push(s);
                }
            }

            // 3. Max Game Count (Indie Multi-Pack)
            let max_count_picks: Vec<(&SizedGameCandidate, Option<String>)> =
                greedy_max_count(&pool, remaining_budget)
                    .into_iter()
                    .map(|c| (c, Some("indie_pack".to_owned())))
                    .collect();
            if !max_count_picks.is_empty() {
                let cnt = max_count_picks.len() + 1;
                if let Some(s) = build_scenario(
                    "companion-max-count",
                    BundleScenarioKind::MaxCount,
                    format!("Multi-Pack ({cnt} Games Total)"),
                    "Fits the highest number of compact/indie titles alongside your selected game."
                        .to_owned(),
                    format!("Vault - {} & Indies", anc.franchise_label),
                    Some(anc),
                    max_count_picks,
                    available_free_bytes,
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
                    "companion-same-store",
                    BundleScenarioKind::SameStore,
                    format!("{store_name} Store Bundle"),
                    format!("Groups installed {store_name} titles onto one physical drive."),
                    format!("Vault - {store_name} Pack"),
                    Some(anc),
                    same_store_picks,
                    available_free_bytes,
                ) {
                    raw_scenarios.push(s);
                }
            }
        }
    } else if !pool.is_empty() {
        // Auto Best-Fit Mode (fill selected removable drive with installed games)
        // 1. Franchise / Universe multi-game cluster
        let mut groups: BTreeMap<String, Vec<&SizedGameCandidate>> = BTreeMap::new();
        for &c in &pool {
            let group_id = c
                .universe_key
                .as_ref()
                .map(|u| format!("universe:{u}"))
                .unwrap_or_else(|| format!("series:{}", c.franchise_key));
            groups.entry(group_id).or_default().push(c);
        }
        if let Some((group_id, mut group_items)) = groups
            .into_iter()
            .filter(|(_, v)| v.len() >= 2)
            .max_by_key(|(_, v)| {
                let sum: u64 = v.iter().map(|c| c.required_bytes_with_margin).sum();
                (v.len(), sum.min(available_free_bytes))
            })
        {
            group_items.sort_by_key(|c| c.required_bytes_with_margin);
            let chosen = knapsack_maximize_bytes(&group_items, available_free_bytes);
            if chosen.len() >= 2 {
                let label = group_id
                    .split(':')
                    .nth(1)
                    .unwrap_or("Collection")
                    .to_ascii_uppercase();
                let picked: Vec<(&SizedGameCandidate, Option<String>)> = chosen
                    .into_iter()
                    .map(|c| (c, Some(c.franchise_label.clone())))
                    .collect();
                if let Some(s) = build_scenario(
                    "auto-franchise",
                    BundleScenarioKind::Franchise,
                    format!("{label} Franchise Vault"),
                    "Keeps related series & universe titles preserved together on one drive."
                        .to_owned(),
                    format!("Vault - {label}"),
                    None,
                    picked,
                    available_free_bytes,
                ) {
                    raw_scenarios.push(s);
                }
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
                "auto-best-fit",
                BundleScenarioKind::BestFit,
                "Space Maximizer (Optimal Fit)".to_owned(),
                "Uses 0/1 knapsack optimization to maximize physical drive space utilization."
                    .to_owned(),
                format!("Vault - {target_label} Max Fit"),
                None,
                best_fit,
                available_free_bytes,
            ) {
                raw_scenarios.push(s);
            }
        }

        // 3. Max Game Count (Indie Multi-Pack)
        let max_count: Vec<(&SizedGameCandidate, Option<String>)> =
            greedy_max_count(&pool, available_free_bytes)
                .into_iter()
                .map(|c| (c, Some("indie_pack".to_owned())))
                .collect();
        if !max_count.is_empty() {
            let cnt = max_count.len();
            if let Some(s) = build_scenario(
                "auto-max-count",
                BundleScenarioKind::MaxCount,
                format!("Max Game Count ({cnt} Titles)"),
                "Archives the highest number of smaller & indie games onto this medium."
                    .to_owned(),
                format!("Vault - {cnt} Games"),
                None,
                max_count,
                available_free_bytes,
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
                    "auto-same-store",
                    BundleScenarioKind::SameStore,
                    format!("{store_name} Library Vault"),
                    format!("Packs installed {store_name} titles together cleanly."),
                    format!("Vault - {store_name}"),
                    None,
                    picked,
                    available_free_bytes,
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
    anchor_game_key: Option<&str>,
    compression_level: i32,
) -> VaultBundlePlan {
    let sized = prepare_sized_candidates(installed_games, compression_level);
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

    fn cand(title: &str, store: StoreKind, app_id: &str, mib: u64) -> SizedGameCandidate {
        let (fk, fl, uk) = extract_franchise_info(title);
        let bytes = mib * 1024 * 1024;
        SizedGameCandidate {
            game: GameEntry {
                title: title.to_owned(),
                store,
                store_app_id: app_id.to_owned(),
                build_version: "1.0".to_owned(),
                install_path: PathBuf::from(format!("C:/Games/{app_id}")),
                install_dir_name: app_id.to_owned(),
                executable_rel_path: None,
                size_bytes: bytes,
                platform: Platform::current(),
            },
            estimated_compressed_bytes: bytes,
            required_bytes_with_margin: bytes,
            franchise_key: fk,
            franchise_label: fl,
            universe_key: uk,
        }
    }

    #[test]
    fn clusters_franchise_and_valve_universe_titles_first_in_companion_mode() {
        let candidates = vec![
            cand("Half-Life", StoreKind::Steam, "70", 500),
            cand("Half-Life 2: Episode One", StoreKind::Steam, "380", 1_800),
            cand("Portal 2", StoreKind::Steam, "620", 3_500),
            cand("Unrelated Giant RPG", StoreKind::Gog, "901", 8_000),
            cand("Tiny Puzzle", StoreKind::Epic, "902", 200),
        ];

        // 16 GiB free, anchored on Half-Life (500 MiB) -> Franchise Bundle pulls Half-Life 2 & Portal 2
        let plan = plan_vault_bundles_from_candidates(
            "E:\\",
            "USB-16",
            16 * 1024 * 1024 * 1024,
            &candidates,
            Some("steam:70"),
        );

        assert!(!plan.scenarios.is_empty());
        let first = &plan.scenarios[0];
        assert_eq!(first.kind, BundleScenarioKind::Franchise);
        let titles: Vec<&str> = first.games.iter().map(|g| g.game.title.as_str()).collect();
        assert!(titles.contains(&"Half-Life"));
        assert!(titles.contains(&"Half-Life 2: Episode One"));
        assert!(titles.contains(&"Portal 2"));
        assert!(!titles.contains(&"Unrelated Giant RPG"));
    }

    #[test]
    fn generates_diverse_space_maximizer_and_max_count_scenarios() {
        let candidates = vec![
            cand("AAA Adventure", StoreKind::Steam, "aaa1", 6_500),
            cand("AAA Shooter", StoreKind::Gog, "aaa2", 3_200),
            cand("Indie One", StoreKind::Manual, "i1", 300),
            cand("Indie Two", StoreKind::Manual, "i2", 400),
            cand("Indie Three", StoreKind::Manual, "i3", 500),
            cand("Indie Four", StoreKind::Manual, "i4", 600),
        ];

        // 10 GiB (10,240 MiB) free budget:
        // Space Maximizer prefers AAA Adventure (6500) + AAA Shooter (3200) + Indie One (300) = 10000 MiB!
        // Max Count packs all 4 Indies (1800 MiB) + AAA Shooter (3200 MiB) = 5 games!
        let plan = plan_vault_bundles_from_candidates(
            "E:\\",
            "USB-10",
            10_240 * 1024 * 1024,
            &candidates,
            None,
        );

        let best_fit = plan
            .scenarios
            .iter()
            .find(|s| s.kind == BundleScenarioKind::BestFit)
            .expect("BestFit scenario");
        let max_count = plan
            .scenarios
            .iter()
            .find(|s| s.kind == BundleScenarioKind::MaxCount)
            .expect("MaxCount scenario");

        assert!(best_fit.total_estimated_bytes >= max_count.total_estimated_bytes);
        assert!(max_count.games.len() >= 5);
        assert!(best_fit.utilization_pct > 90.0);
    }
}
