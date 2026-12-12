use chrono::Utc;
use coldshelf_core::{
    group_library_entries, ColdShelfCatalog, ColdShelfError, DedupConfig, GameRichMetadata,
    OwnedCloudGame, Platform, ShelfArchiveRecord, StoreKind, CORE_VERSION,
    CURRENT_METADATA_SCHEMA_VERSION,
};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::time::Instant;
use sysinfo::{get_current_pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tempfile::tempdir;

const DEFAULT_SIZES: &[usize] = &[100, 500, 2500];
const MAX_BENCHMARK_GAMES: usize = 25_000;

const ALL_STORES: &[StoreKind] = &[
    StoreKind::Steam,
    StoreKind::Gog,
    StoreKind::Epic,
    StoreKind::Amazon,
    StoreKind::Ea,
    StoreKind::Ubisoft,
    StoreKind::Xbox,
    StoreKind::Playstation,
    StoreKind::Manual,
];

const EDITION_SUFFIXES: &[&str] = &[
    "Deluxe Edition",
    "Complete Edition",
    "Game of the Year Edition",
    "(2024)",
];

pub struct BenchmarkArgs {
    pub sizes: Vec<usize>,
    pub json: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkHostInfo {
    pub coldshelf_version: String,
    pub build_profile: String,
    pub os: String,
    pub arch: String,
    pub cpu_brand: String,
    pub logical_cores: usize,
    pub total_memory_bytes: u64,
    pub is_steam_os: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkSizeResult {
    pub games_requested: usize,
    pub copies_total: usize,
    pub groups_exact: usize,
    pub groups_fuzzy: usize,
    pub catalog_seed_ms: f64,
    pub cold_catalog_load_ms: f64,
    pub warm_catalog_load_ms: f64,
    pub dedup_exact_ms: f64,
    pub dedup_fuzzy_ms: f64,
    pub process_rss_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkReport {
    pub host: BenchmarkHostInfo,
    pub results: Vec<BenchmarkSizeResult>,
}

fn elapsed_ms(started: Instant) -> f64 {
    (started.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0
}

fn detect_steam_os() -> bool {
    #[cfg(target_os = "linux")]
    {
        if std::env::var("SteamDeck").ok().as_deref() == Some("1") {
            return true;
        }
        if let Ok(os_release) = std::fs::read_to_string("/etc/os-release") {
            return os_release
                .lines()
                .any(|line| line.trim().eq_ignore_ascii_case("ID=steamos"));
        }
        false
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

fn collect_host_info(sys: &System) -> BenchmarkHostInfo {
    let cpu_brand = sys
        .cpus()
        .first()
        .map(|cpu| cpu.brand().trim().to_owned())
        .filter(|brand| !brand.is_empty())
        .unwrap_or_else(|| "Unknown CPU".to_owned());

    BenchmarkHostInfo {
        coldshelf_version: CORE_VERSION.to_owned(),
        build_profile: if cfg!(debug_assertions) {
            "debug".to_owned()
        } else {
            "release".to_owned()
        },
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
        cpu_brand,
        logical_cores: sys.cpus().len(),
        total_memory_bytes: sys.total_memory(),
        is_steam_os: detect_steam_os(),
    }
}

fn current_process_rss_bytes(sys: &mut System) -> u64 {
    let Ok(pid) = get_current_pid() else {
        return 0;
    };
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_memory(),
    );
    sys.process(pid).map(|proc_info| proc_info.memory()).unwrap_or(0)
}

fn synthetic_title(idx: usize) -> (StoreKind, String) {
    // ~15% intentional cross-store duplicates (including edition/year suffixes)
    if idx > 0 && idx % 20 < 3 {
        let base_idx = idx.saturating_sub(1);
        let store = ALL_STORES[(idx + 2) % ALL_STORES.len()];
        let suffix = EDITION_SUFFIXES[idx % EDITION_SUFFIXES.len()];
        return (
            store,
            format!("Benchmark Odyssey #{base_idx:05} {suffix}"),
        );
    }
    let store = ALL_STORES[idx % ALL_STORES.len()];
    (store, format!("Benchmark Odyssey #{idx:05}"))
}

fn run_single_benchmark(
    games_requested: usize,
    sys: &mut System,
) -> coldshelf_core::Result<BenchmarkSizeResult> {
    let tmp = tempdir()?;
    let db_path = tmp.path().join("bench-catalog.sqlite");
    let now = Utc::now();

    let seed_started = Instant::now();
    {
        let mut catalog = ColdShelfCatalog::open(&db_path)?;
        let mut per_store: BTreeMap<usize, Vec<OwnedCloudGame>> = BTreeMap::new();
        let mut archives = Vec::new();
        let mut metadata_rows = Vec::new();

        for idx in 0..games_requested {
            let (store, title) = synthetic_title(idx);
            let store_idx = ALL_STORES
                .iter()
                .position(|&s| s == store)
                .unwrap_or(0);
            let app_id = format!("bench-{idx:05}");
            per_store.entry(store_idx).or_default().push(OwnedCloudGame {
                store,
                store_app_id: app_id.clone(),
                title: title.clone(),
                platform: Platform::current(),
            });

            if idx % 10 == 0 {
                archives.push(ShelfArchiveRecord {
                    archive_id: format!("bench-arch-{idx:05}"),
                    store,
                    store_app_id: app_id.clone(),
                    title: title.clone(),
                    build_version: "1.0.0".to_owned(),
                    media_label: format!("BenchMedia #{:02}", (idx / 10) % 12 + 1),
                    shelf_id: Some(format!("SHELF-{}", (idx / 50) + 1)),
                    volume_count: 1,
                    original_size_bytes: 2_000_000_000,
                    compressed_size_bytes: 1_250_000_000,
                    archive_path: tmp
                        .path()
                        .join(format!("arch_{idx:05}"))
                        .to_string_lossy()
                        .into_owned(),
                    archived_at: now,
                    vault_id: None,
                    vault_label: None,
                });

                metadata_rows.push(GameRichMetadata {
                    game_key: format!("{}:{app_id}", store.as_str()),
                    title,
                    description: Some("Synthetic benchmark entry for ColdShelf.".to_owned()),
                    developer: Some("Bench Studio".to_owned()),
                    publisher: Some("Bench Publishing".to_owned()),
                    franchise: None,
                    canonical_id: None,
                    release_year: Some("2025".to_owned()),
                    genres: vec!["Action".to_owned(), "RPG".to_owned()],
                    cover_path: None,
                    cover_aspect: None,
                    cover_width: None,
                    cover_height: None,
                    hero_path: None,
                    logo_path: None,
                    icon_path: None,
                    gallery_assets: Vec::new(),
                    source: "benchmark".to_owned(),
                    match_confidence: Some(1.0),
                    user_locked: false,
                    schema_version: CURRENT_METADATA_SCHEMA_VERSION,
                    updated_at: now,
                });
            }
        }

        for (store_idx, games) in per_store {
            catalog.replace_owned_games(ALL_STORES[store_idx], &games)?;
        }
        for arch in &archives {
            catalog.upsert_shelf_archive(arch)?;
        }
        for meta in &metadata_rows {
            catalog.upsert_game_metadata(meta)?;
        }
    }
    let catalog_seed_ms = elapsed_ms(seed_started);

    let cold_started = Instant::now();
    let catalog = ColdShelfCatalog::open(&db_path)?;
    let unified = catalog.build_unified_library_with_game_pass(&[], false)?;
    let cold_catalog_load_ms = elapsed_ms(cold_started);

    let warm_started = Instant::now();
    let warm_unified = catalog.build_unified_library_with_game_pass(&[], false)?;
    let warm_catalog_load_ms = elapsed_ms(warm_started);

    let empty_exclusions = HashSet::new();
    let exact_started = Instant::now();
    let groups_exact = group_library_entries(
        &warm_unified,
        &empty_exclusions,
        &DedupConfig {
            hide_duplicates: true,
            fuzzy_matching: false,
            ..Default::default()
        },
    );
    let dedup_exact_ms = elapsed_ms(exact_started);

    let fuzzy_started = Instant::now();
    let groups_fuzzy = group_library_entries(
        &unified,
        &empty_exclusions,
        &DedupConfig {
            hide_duplicates: true,
            fuzzy_matching: true,
            ..Default::default()
        },
    );
    let dedup_fuzzy_ms = elapsed_ms(fuzzy_started);

    let process_rss_bytes = current_process_rss_bytes(sys);

    Ok(BenchmarkSizeResult {
        games_requested,
        copies_total: unified.len(),
        groups_exact: groups_exact.len(),
        groups_fuzzy: groups_fuzzy.len(),
        catalog_seed_ms,
        cold_catalog_load_ms,
        warm_catalog_load_ms,
        dedup_exact_ms,
        dedup_fuzzy_ms,
        process_rss_bytes,
    })
}

pub fn handle_benchmark(args: BenchmarkArgs) -> coldshelf_core::Result<()> {
    let sizes = if args.sizes.is_empty() {
        DEFAULT_SIZES.to_vec()
    } else {
        args.sizes
    };
    for &size in &sizes {
        if !(1..=MAX_BENCHMARK_GAMES).contains(&size) {
            return Err(ColdShelfError::InvalidInput(format!(
                "benchmark size {size} out of supported range 1..={MAX_BENCHMARK_GAMES}"
            )));
        }
    }

    let mut sys = System::new();
    sys.refresh_cpu_list(sysinfo::CpuRefreshKind::everything());
    sys.refresh_memory();
    let host = collect_host_info(&sys);

    let mut results = Vec::with_capacity(sizes.len());
    for size in sizes {
        results.push(run_single_benchmark(size, &mut sys)?);
    }

    let report = BenchmarkReport { host, results };
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "ColdShelf v{} ({}) — {} / {} | {} ({} logical cores, {:.1} GiB RAM) | SteamOS: {}",
            report.host.coldshelf_version,
            report.host.build_profile,
            report.host.os,
            report.host.arch,
            report.host.cpu_brand,
            report.host.logical_cores,
            report.host.total_memory_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
            report.host.is_steam_os
        );
        println!(
            "{:<8} {:<8} {:<8} {:<8} {:<10} {:<10} {:<10} {:<10} {:<10} {:<10}",
            "Games",
            "Copies",
            "Exact",
            "Fuzzy",
            "Seed(ms)",
            "Cold(ms)",
            "Warm(ms)",
            "DedupE",
            "DedupF",
            "RSS(MiB)"
        );
        for row in &report.results {
            println!(
                "{:<8} {:<8} {:<8} {:<8} {:<10.2} {:<10.2} {:<10.2} {:<10.2} {:<10.2} {:<10.1}",
                row.games_requested,
                row.copies_total,
                row.groups_exact,
                row.groups_fuzzy,
                row.catalog_seed_ms,
                row.cold_catalog_load_ms,
                row.warm_catalog_load_ms,
                row.dedup_exact_ms,
                row.dedup_fuzzy_ms,
                row.process_rss_bytes as f64 / (1024.0 * 1024.0)
            );
        }
    }
    Ok(())
}
