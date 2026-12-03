//! Multi-Layered Smart Bundle & Best-Fit Planner for Multi-Game ColdShelf Vaults.
//!
//! Strictly obeys the Zero-Hardcoding & General-Purpose Engineering Law:
//! generates deduplicated scenarios (`franchise`, `best_fit` 0/1 knapsack,
//! `max_count` compact multi-pack, and per-store `same_store` library vaults for
//! every store with `>= 2` fitting titles) using real cached metadata
//! (franchise/series, developers, publishers, genres) plus generic title normalization.

pub mod affinity;
pub mod knapsack;
pub mod scenarios;

use crate::model::GameEntry;
use serde::{Deserialize, Serialize};

pub use affinity::{
    extract_series_info, game_key, parity_overhead_bytes, prepare_sized_candidates,
    prepare_sized_candidates_with_parity, prepare_sized_candidates_with_progress,
};
pub use scenarios::{
    plan_vault_bundles, plan_vault_bundles_from_candidates, plan_vault_bundles_with_parity,
    plan_vault_bundles_with_progress,
};

/// Scenario family identifier emitted by the Smart Bundle Planner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PlannedGameItem {
    pub game: GameEntry,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub estimated_bytes: u64,
    pub is_anchor: bool,
    pub affinity_tag: Option<String>,
}

/// One ranked Multi-Game Vault packing scenario with utilization metrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct BundleScenario {
    pub id: String,
    pub kind: BundleScenarioKind,
    pub reason_badge: String,
    pub title: String,
    pub description: String,
    pub suggested_vault_label: String,
    pub games: Vec<PlannedGameItem>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_estimated_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub remaining_free_bytes: u64,
    pub utilization_pct: f64,
}

/// Full planning response returned for a target drive (Auto Best-Fit or Companion mode).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VaultBundlePlan {
    pub target_mount_path: String,
    pub target_label: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub available_free_bytes: u64,
    pub anchor_game_key: Option<String>,
    pub scenarios: Vec<BundleScenario>,
    pub all_fitting_candidates: Vec<PlannedGameItem>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Platform, StoreKind};
    use std::path::PathBuf;

    #[allow(clippy::too_many_arguments)]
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

    #[test]
    fn generates_same_store_library_vault_for_every_store_with_at_least_two_games() {
        let candidates = vec![
            cand_with_meta("Game S1", StoreKind::Steam, "s1", 1_000, &[], &[], &[], None),
            cand_with_meta("Game S2", StoreKind::Steam, "s2", 1_500, &[], &[], &[], None),
            cand_with_meta("Game E1", StoreKind::Epic, "e1", 900, &[], &[], &[], None),
            cand_with_meta("Game E2", StoreKind::Epic, "e2", 1_100, &[], &[], &[], None),
            cand_with_meta("Game G1", StoreKind::Gog, "g1", 800, &[], &[], &[], None),
            cand_with_meta("Game G2", StoreKind::Gog, "g2", 1_200, &[], &[], &[], None),
            cand_with_meta("Game A1", StoreKind::Amazon, "a1", 500, &[], &[], &[], None),
        ];

        let plan = plan_vault_bundles_from_candidates(
            "/mnt/usb32",
            "USB-32",
            32 * 1024 * 1024 * 1024,
            &candidates,
            None,
        );

        let same_store_vaults: Vec<&BundleScenario> = plan
            .scenarios
            .iter()
            .filter(|s| s.kind == BundleScenarioKind::SameStore)
            .collect();

        assert_eq!(same_store_vaults.len(), 3);
        let ids: Vec<&str> = same_store_vaults.iter().map(|s| s.id.as_str()).collect();
        let titles: Vec<&str> = same_store_vaults.iter().map(|s| s.title.as_str()).collect();
        assert!(ids.contains(&"auto-same-store-steam"));
        assert!(ids.contains(&"auto-same-store-epic"));
        assert!(ids.contains(&"auto-same-store-gog"));
        assert!(!ids.contains(&"auto-same-store-amazon"));
        assert!(titles.contains(&"Steam Library Vault"));
        assert!(titles.contains(&"Epic Games Library Vault"));
        assert!(titles.contains(&"GOG Library Vault"));
    }

    #[test]
    fn parity_overhead_scales_vault_candidate_budgets_accurately() {
        assert_eq!(parity_overhead_bytes(1_600, None), 0);
        assert_eq!(parity_overhead_bytes(1_600, Some(0)), 0);
        assert_eq!(parity_overhead_bytes(1_600, Some(10)), 200);
        assert_eq!(parity_overhead_bytes(1_600, Some(15)), 300);

        let tmp = tempfile::tempdir().unwrap();
        let game_dir = tmp.path().join("VaultParityGame");
        std::fs::create_dir_all(&game_dir).unwrap();
        std::fs::write(game_dir.join("data.bin"), vec![0xABu8; 1024 * 1024]).unwrap();

        let game = GameEntry {
            title: "Vault Parity Game".to_owned(),
            store: StoreKind::Manual,
            store_app_id: "vp1".to_owned(),
            build_version: "1.0".to_owned(),
            install_path: game_dir,
            install_dir_name: "VaultParityGame".to_owned(),
            executable_rel_path: None,
            size_bytes: 1024 * 1024,
            platform: Platform::current(),
        };

        let meta = std::collections::HashMap::new();
        let without_parity =
            prepare_sized_candidates_with_parity(std::slice::from_ref(&game), &meta, 6, None);
        let with_parity = prepare_sized_candidates_with_parity(&[game], &meta, 6, Some(10));

        assert_eq!(
            without_parity[0].estimated_compressed_bytes,
            with_parity[0].estimated_compressed_bytes
        );
        assert!(
            with_parity[0].required_bytes_with_margin
                > without_parity[0].required_bytes_with_margin
        );
    }
}
