//! Multi-layered Vault bundle scenario builder and planner entrypoints.

use super::affinity::{
    affinity_match, best_auto_cluster, game_key, prepare_sized_candidates_with_progress,
};
use super::knapsack::{greedy_max_count, knapsack_maximize_bytes};
use super::{
    BundleScenario, BundleScenarioKind, PlannedGameItem, SizedGameCandidate, VaultBundlePlan,
};
use crate::model::{GameEntry, GameRichMetadata, ProgressReporter, StoreKind};
use crate::storage::ClassifiedStorageVolume;
use std::collections::{BTreeMap, HashMap, HashSet};

struct ScenarioHeader {
    id: String,
    kind: BundleScenarioKind,
    title: String,
    description: String,
    suggested_vault_label: String,
    total_free_bytes: u64,
}

fn build_scenario(
    header: ScenarioHeader,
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
        id: header.id,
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
            .filter(|c| c.game.is_archivable())
            .find(|c| game_key(&c.game).eq_ignore_ascii_case(key))
    });

    let remaining_budget = if let Some(anc) = anchor {
        available_free_bytes.saturating_sub(anc.required_bytes_with_margin)
    } else {
        available_free_bytes
    };

    let pool: Vec<&SizedGameCandidate> = candidates
        .iter()
        .filter(|c| c.game.is_archivable())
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
                .filter_map(|&c| affinity_match(anc, c).map(|(tier, tag)| (c, tier, tag)))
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
                        id: "companion-franchise".to_owned(),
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
                        id: "companion-best-fit".to_owned(),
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
                        id: "companion-max-count".to_owned(),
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
                    .map(|c| (c, Some(c.game.store.as_str().to_owned())))
                    .collect();
            if !same_store_picks.is_empty() {
                let store_name = anc.game.store.display_name();
                if let Some(s) = build_scenario(
                    ScenarioHeader {
                        id: "companion-same-store".to_owned(),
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
        if let Some((cluster_label, chosen)) = best_auto_cluster(&pool, available_free_bytes) {
            let picked: Vec<(&SizedGameCandidate, Option<String>)> = chosen
                .into_iter()
                .map(|c| (c, Some(cluster_label.clone())))
                .collect();
            if let Some(s) = build_scenario(
                ScenarioHeader {
                    id: "auto-franchise".to_owned(),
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

        let best_fit: Vec<(&SizedGameCandidate, Option<String>)> =
            knapsack_maximize_bytes(&pool, available_free_bytes)
                .into_iter()
                .map(|c| (c, Some("best_fit".to_owned())))
                .collect();
        if !best_fit.is_empty() {
            if let Some(s) = build_scenario(
                ScenarioHeader {
                    id: "auto-best-fit".to_owned(),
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

        let max_count: Vec<(&SizedGameCandidate, Option<String>)> =
            greedy_max_count(&pool, available_free_bytes)
                .into_iter()
                .map(|c| (c, Some("compact_pack".to_owned())))
                .collect();
        if !max_count.is_empty() {
            let cnt = max_count.len();
            if let Some(s) = build_scenario(
                ScenarioHeader {
                    id: "auto-max-count".to_owned(),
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

        let mut by_store: BTreeMap<&'static str, (StoreKind, Vec<&SizedGameCandidate>)> =
            BTreeMap::new();
        for &c in &pool {
            by_store
                .entry(c.game.store.as_str())
                .or_insert_with(|| (c.game.store, Vec::new()))
                .1
                .push(c);
        }

        let mut store_vaults: Vec<(u64, usize, StoreKind, Vec<&SizedGameCandidate>)> = by_store
            .into_values()
            .filter(|(_, items)| items.len() >= 2)
            .filter_map(|(store, store_items)| {
                let chosen = knapsack_maximize_bytes(&store_items, available_free_bytes);
                if chosen.len() >= 2 {
                    let packed_bytes: u64 = chosen
                        .iter()
                        .map(|c| c.required_bytes_with_margin)
                        .sum();
                    Some((packed_bytes, chosen.len(), store, chosen))
                } else {
                    None
                }
            })
            .collect();

        store_vaults.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| a.2.as_str().cmp(b.2.as_str()))
        });

        for (_, _, store, chosen) in store_vaults {
            let store_display = store.display_name();
            let store_slug = store.as_str();
            let count = chosen.len();
            let picked: Vec<(&SizedGameCandidate, Option<String>)> = chosen
                .into_iter()
                .map(|c| (c, Some(store_slug.to_owned())))
                .collect();
            if let Some(s) = build_scenario(
                ScenarioHeader {
                    id: format!("auto-same-store-{store_slug}"),
                    kind: BundleScenarioKind::SameStore,
                    title: format!("{store_display} Library Vault"),
                    description: format!(
                        "Packs {count} installed {store_display} titles together cleanly."
                    ),
                    suggested_vault_label: format!("Vault - {store_display}"),
                    total_free_bytes: available_free_bytes,
                },
                None,
                picked,
            ) {
                raw_scenarios.push(s);
            }
        }
    }

    // Deduplicate identical game sets, preserving priority ordering across core + per-store vaults
    let mut seen_sets: HashSet<Vec<String>> = HashSet::new();
    let mut scenarios = Vec::new();
    for s in raw_scenarios {
        let mut keys: Vec<String> = s.games.iter().map(|g| game_key(&g.game)).collect();
        keys.sort();
        if seen_sets.insert(keys) {
            scenarios.push(s);
        }
        if scenarios.len() >= 12 {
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
    plan_vault_bundles_with_parity(
        target_volume,
        installed_games,
        metadata_map,
        anchor_game_key,
        compression_level,
        None,
    )
}

/// High-level planner entrypoint that includes optional Reed-Solomon parity overhead for every
/// game in the vault bundle calculations.
pub fn plan_vault_bundles_with_parity(
    target_volume: &ClassifiedStorageVolume,
    installed_games: &[GameEntry],
    metadata_map: &HashMap<String, GameRichMetadata>,
    anchor_game_key: Option<&str>,
    compression_level: i32,
    parity_redundancy_pct: Option<u8>,
) -> VaultBundlePlan {
    plan_vault_bundles_with_progress(
        target_volume,
        installed_games,
        metadata_map,
        anchor_game_key,
        compression_level,
        parity_redundancy_pct,
        None,
    )
}

/// High-level planner entrypoint with optional Reed-Solomon parity and live progress reporting.
pub fn plan_vault_bundles_with_progress(
    target_volume: &ClassifiedStorageVolume,
    installed_games: &[GameEntry],
    metadata_map: &HashMap<String, GameRichMetadata>,
    anchor_game_key: Option<&str>,
    compression_level: i32,
    parity_redundancy_pct: Option<u8>,
    progress: Option<&dyn ProgressReporter>,
) -> VaultBundlePlan {
    let archivable: Vec<GameEntry> = installed_games
        .iter()
        .filter(|g| g.is_archivable())
        .cloned()
        .collect();
    let total = archivable.len() as u64;
    let sized = prepare_sized_candidates_with_progress(
        &archivable,
        metadata_map,
        compression_level,
        parity_redundancy_pct,
        progress,
    );
    if let Some(cb) = progress {
        cb.on_progress("building_scenarios", total, total, "");
    }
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

    #[test]
    fn excludes_xbox_and_playstation_from_vault_bundle_candidates() {
        let candidates = vec![
            SizedGameCandidate {
                game: GameEntry {
                    title: "Allowed Steam".to_owned(),
                    store: StoreKind::Steam,
                    store_app_id: "1".to_owned(),
                    build_version: "1.0".to_owned(),
                    install_path: PathBuf::from("games/steam"),
                    install_dir_name: "steam".to_owned(),
                    executable_rel_path: None,
                    size_bytes: 100 * 1024 * 1024,
                    platform: Platform::current(),
                },
                estimated_compressed_bytes: 80 * 1024 * 1024,
                required_bytes_with_margin: 90 * 1024 * 1024,
                series_key: "allowed".to_owned(),
                series_label: "Allowed".to_owned(),
                developers: Vec::new(),
                publishers: Vec::new(),
                genres: Vec::new(),
            },
            SizedGameCandidate {
                game: GameEntry {
                    title: "Blocked Xbox".to_owned(),
                    store: StoreKind::Xbox,
                    store_app_id: "2".to_owned(),
                    build_version: "1.0".to_owned(),
                    install_path: PathBuf::from("C:/Program Files/WindowsApps/Blocked.Xbox_1.0"),
                    install_dir_name: "xbox".to_owned(),
                    executable_rel_path: None,
                    size_bytes: 50 * 1024 * 1024,
                    platform: Platform::current(),
                },
                estimated_compressed_bytes: 40 * 1024 * 1024,
                required_bytes_with_margin: 45 * 1024 * 1024,
                series_key: "xbox".to_owned(),
                series_label: "Xbox".to_owned(),
                developers: Vec::new(),
                publishers: Vec::new(),
                genres: Vec::new(),
            },
            SizedGameCandidate {
                game: GameEntry {
                    title: "Blocked PSN".to_owned(),
                    store: StoreKind::Playstation,
                    store_app_id: "3".to_owned(),
                    build_version: "1.0".to_owned(),
                    install_path: PathBuf::from("games/psn"),
                    install_dir_name: "psn".to_owned(),
                    executable_rel_path: None,
                    size_bytes: 50 * 1024 * 1024,
                    platform: Platform::current(),
                },
                estimated_compressed_bytes: 40 * 1024 * 1024,
                required_bytes_with_margin: 45 * 1024 * 1024,
                series_key: "psn".to_owned(),
                series_label: "PSN".to_owned(),
                developers: Vec::new(),
                publishers: Vec::new(),
                genres: Vec::new(),
            },
        ];

        let plan = plan_vault_bundles_from_candidates(
            "E:\\",
            "USB",
            1024 * 1024 * 1024,
            &candidates,
            None,
        );
        assert_eq!(plan.all_fitting_candidates.len(), 1);
        assert_eq!(plan.all_fitting_candidates[0].game.store, StoreKind::Steam);
    }
}
