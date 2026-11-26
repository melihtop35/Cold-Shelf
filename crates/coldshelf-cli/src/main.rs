use clap::{Parser, Subcommand, ValueEnum};
use coldshelf_core::stores::adapter_for;
use coldshelf_core::{
    advise_media, apply_sync_back, compute_sync_diff, fetch_game_artwork, generate_case_pdf,
    list_classified_storage_volumes, pack_archive, recommend_best_fit_device, repair_shelf_volume,
    restore_archive, scan_all_games, scan_shelf_health, verify_archive, ArchiveJobOptions,
    CaseTemplate, ColdShelfError, GameEntry, MediaPreset, Platform, PrintCaseRequest,
    ProgressReporter, RestoreJobOptions, ScanConfig, ShelfHealthStatus, StorageEligibility,
    StoreKind, VolumeProvider, CORE_VERSION, SPEC_VERSION,
};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, Parser)]
#[command(
    name = "coldshelf",
    version = CORE_VERSION,
    about = "ColdShelf CLI — Digital-to-Physical Game Preservation & Cold Storage"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum StoreArg {
    Steam,
    Gog,
    Epic,
    Amazon,
    Manual,
}

impl From<StoreArg> for StoreKind {
    fn from(val: StoreArg) -> Self {
        match val {
            StoreArg::Steam => Self::Steam,
            StoreArg::Gog => Self::Gog,
            StoreArg::Epic => Self::Epic,
            StoreArg::Amazon => Self::Amazon,
            StoreArg::Manual => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum PresetArg {
    SingleDrive,
    Cd700,
    Dvd5,
    Dvd9,
    Bd25,
    Bd50,
    Custom,
}

impl From<PresetArg> for MediaPreset {
    fn from(val: PresetArg) -> Self {
        match val {
            PresetArg::SingleDrive => Self::SingleDrive,
            PresetArg::Cd700 => Self::Cd700,
            PresetArg::Dvd5 => Self::Dvd5,
            PresetArg::Dvd9 => Self::Dvd9,
            PresetArg::Bd25 => Self::Bd25,
            PresetArg::Bd50 => Self::Bd50,
            PresetArg::Custom => Self::Custom,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum TemplateArg {
    Bluray,
    Dvd,
    CdJewel,
    Stickers,
}

impl From<TemplateArg> for CaseTemplate {
    fn from(val: TemplateArg) -> Self {
        match val {
            TemplateArg::Bluray => Self::Ps4Ps5Bluray,
            TemplateArg::Dvd => Self::StandardDvd,
            TemplateArg::CdJewel => Self::CdJewel,
            TemplateArg::Stickers => Self::MediaStickerSheet,
        }
    }
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Print ColdShelf core engine and archive specification versions.
    Info,
    /// Dynamically enumerate and classify all storage volumes (100% read-only).
    Storage {
        /// Output machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Dry-run Best-Fit physical media recommendation against connected removable drives.
    Recommend {
        /// Path to the installed game folder.
        path: PathBuf,
        /// Target Zstd compression level (1-19).
        #[arg(long, default_value_t = 6)]
        level: i32,
        /// Output machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Scan installed Steam, GOG, Epic, Amazon, and custom game directories.
    Scan {
        /// Output machine-readable JSON instead of a summary table.
        #[arg(long)]
        json: bool,
        /// Additional Steam library path(s) to scan.
        #[arg(long)]
        steam_path: Vec<PathBuf>,
        /// Additional GOG library path(s) to scan.
        #[arg(long)]
        gog_path: Vec<PathBuf>,
        /// Additional Epic manifest/install path(s) to scan.
        #[arg(long)]
        epic_path: Vec<PathBuf>,
        /// Additional Amazon Games SQL directory path(s) to scan.
        #[arg(long)]
        amazon_path: Vec<PathBuf>,
    },
    /// Analyze a game directory and recommend optimal physical media.
    Advise {
        /// Path to the installed game folder.
        path: PathBuf,
        /// Target Zstd compression level (1-19).
        #[arg(long, default_value_t = 6)]
        level: i32,
        /// Output machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Pack an installed game into a ColdShelf archive or split ISO set.
    Pack {
        /// Path to the installed game folder.
        source: PathBuf,
        /// Destination directory or drive root for ColdShelf output.
        #[arg(short, long)]
        output: PathBuf,
        /// Game title (defaults to source folder name).
        #[arg(long)]
        title: Option<String>,
        /// Store type metadata.
        #[arg(long, value_enum, default_value_t = StoreArg::Manual)]
        store: StoreArg,
        /// Store AppID (optional for manual folders).
        #[arg(long)]
        app_id: Option<String>,
        /// Build/version string.
        #[arg(long)]
        version_tag: Option<String>,
        /// Target media preset.
        #[arg(long, value_enum, default_value_t = PresetArg::SingleDrive)]
        preset: PresetArg,
        /// Custom volume payload limit in MiB when using `--preset custom`.
        #[arg(long)]
        custom_mb: Option<u64>,
        /// Zstd compression level (1-19).
        #[arg(long, default_value_t = 6)]
        level: i32,
        /// Emit split burn-ready DiskN.iso files instead of loose files.
        #[arg(long)]
        iso: bool,
        /// Optional Reed-Solomon GF(2^8) bit-rot parity percentage (e.g. 10, 20).
        #[arg(long)]
        parity: Option<u8>,
        /// Optional manual/map/screenshot/save files to bundle into `.coldshelf/extras/`.
        #[arg(long = "extra")]
        extra_files: Vec<PathBuf>,
    },
    /// Generate a 300 DPI print-ready A4 case insert or media sticker sheet PDF.
    PrintCase {
        /// Case or sticker sheet template.
        #[arg(long, value_enum, default_value_t = TemplateArg::Bluray)]
        template: TemplateArg,
        /// Game title printed on front, spine, and back.
        #[arg(long)]
        title: String,
        /// Store label (steam, gog, epic, amazon, manual).
        #[arg(long, value_enum, default_value_t = StoreArg::Manual)]
        store: StoreArg,
        /// Store AppID (used when `--fetch-art` downloads CDN art).
        #[arg(long)]
        app_id: Option<String>,
        /// Build/version string.
        #[arg(long, default_value = "1.0")]
        version_tag: String,
        /// Optional ColdShelf Archive UUID.
        #[arg(long)]
        archive_id: Option<String>,
        /// Volume index (e.g. 1).
        #[arg(long, default_value_t = 1)]
        volume: u32,
        /// Total volume count.
        #[arg(long, default_value_t = 1)]
        total_volumes: u32,
        /// Optional JPEG cover image path.
        #[arg(long)]
        cover: Option<PathBuf>,
        /// Fetch cover artwork via SteamGridDB (if key saved) or Steam CDN.
        #[arg(long)]
        fetch_art: bool,
        /// Output PDF path.
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Update a writable removable-media ColdShelf archive with live install changes.
    SyncBack {
        /// Installed live game folder.
        source: PathBuf,
        /// Writable Volume 1 directory on removable storage.
        archive_vol1: PathBuf,
        /// Game title override.
        #[arg(long)]
        title: Option<String>,
        /// Store type metadata.
        #[arg(long, value_enum, default_value_t = StoreArg::Manual)]
        store: StoreArg,
        /// Updated build/version tag.
        #[arg(long, default_value = "1.0")]
        version_tag: String,
        /// Zstd compression level (1-19).
        #[arg(long, default_value_t = 6)]
        level: i32,
        /// Optional parity percentage to generate/refresh after syncing.
        #[arg(long)]
        parity: Option<u8>,
        /// Preview added/modified/deleted files without modifying the archive.
        #[arg(long)]
        dry_run: bool,
        /// Enforce OS-level removable target policy.
        #[arg(long)]
        enforce_removable: bool,
    },
    /// Scan Reed-Solomon GF(2^8) parity health and optionally repair bit-rot.
    Health {
        /// Volume directory containing `.coldshelf/parity`.
        volume_dir: PathBuf,
        /// Repair damaged payload chunks or parity shards in-place if recoverable.
        #[arg(long)]
        repair: bool,
        /// Output machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Read-only Smart Bundle dry-run planner for Multi-Game Vaults on a removable drive.
    PlanVault {
        /// Target removable drive mount path (e.g. a mounted USB/SD root).
        #[arg(long)]
        drive: PathBuf,
        /// Optional anchor game title or `<store>:<app_id>` key for Companion Mode.
        #[arg(long)]
        anchor: Option<String>,
        /// Zstd compression level (1-19).
        #[arg(long, default_value_t = 6)]
        level: i32,
        /// Output machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Pack multiple installed game directories into a Multi-Game Vault (`coldshelf-vault.toml`).
    PackVault {
        /// Destination Vault root folder (e.g. `ColdShelfVault` on an eligible removable drive).
        #[arg(short, long)]
        output: PathBuf,
        /// Human-readable Vault label (e.g. `Vault #01 - Collection`).
        #[arg(long, default_value = "ColdShelf Vault")]
        label: String,
        /// One or more installed game source folders.
        #[arg(short, long = "source", required = true)]
        sources: Vec<PathBuf>,
        /// Zstd compression level (1-19).
        #[arg(long, default_value_t = 6)]
        level: i32,
        /// Optional Reed-Solomon GF(2^8) bit-rot parity percentage.
        #[arg(long)]
        parity: Option<u8>,
        /// Enforce OS-level removable target policy.
        #[arg(long)]
        enforce_removable: bool,
    },
    /// Verify a ColdShelf volume or full archive against BLAKE3 manifests.
    Verify {
        /// Path to Volume 1 root directory or Disk1.iso.
        path: PathBuf,
    },
    /// Restore and verify a ColdShelf archive back to a target SSD folder.
    Restore {
        /// Path to Volume 1 root directory or Disk1.iso.
        source: PathBuf,
        /// Destination SSD directory for restoration.
        #[arg(short, long)]
        target: PathBuf,
        /// Skip post-restore store registration (e.g. Steam .acf generation).
        #[arg(long)]
        no_register: bool,
    },
}

struct CliProgress;

impl ProgressReporter for CliProgress {
    fn on_progress(&self, phase: &str, bytes_processed: u64, total_bytes: u64, current_item: &str) {
        let pct = if total_bytes > 0 {
            (bytes_processed as f64 / total_bytes as f64 * 100.0).min(100.0)
        } else {
            100.0
        };
        eprint!("\r[{phase}] {pct:5.1}% ({bytes_processed}/{total_bytes} B) {current_item}   ");
        let _ = io::stderr().flush();
    }
}

struct StdinVolumeProvider;

impl VolumeProvider for StdinVolumeProvider {
    fn request_volume(
        &self,
        archive_id: &str,
        game_title: &str,
        volume_index: u32,
        total_volumes: u32,
    ) -> coldshelf_core::Result<PathBuf> {
        eprintln!(
            "\nVolume {volume_index}/{total_volumes} required for '{game_title}' (archive {archive_id})."
        );
        eprint!("Enter path to Volume {volume_index} directory or Disk{volume_index}.iso: ");
        io::stderr().flush()?;
        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return Err(ColdShelfError::VolumeNotFound(format!(
                "no path provided for volume {volume_index}"
            )));
        }
        Ok(PathBuf::from(trimmed))
    }
}

fn format_bytes(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    if (bytes as f64) >= GIB {
        format!("{:.2} GiB", (bytes as f64) / GIB)
    } else if (bytes as f64) >= MIB {
        format!("{:.2} MiB", (bytes as f64) / MIB)
    } else {
        format!("{bytes} B")
    }
}

fn run() -> coldshelf_core::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Info => {
            println!("ColdShelf CLI v{CORE_VERSION} (Archive Spec v{SPEC_VERSION})");
        }
        Commands::Storage { json } => {
            let volumes = list_classified_storage_volumes();
            if json {
                println!("{}", serde_json::to_string_pretty(&volumes)?);
            } else {
                for v in volumes {
                    println!(
                        "{} | Label: {} | FS: {} | Bus: {:?} | Removable: {} | Part: {:?} | Free: {} / {} | Eligibility: {:?} ({})",
                        v.mount_path,
                        v.label,
                        v.file_system,
                        v.bus_type,
                        v.is_removable_media,
                        v.partition_class,
                        format_bytes(v.free_bytes),
                        format_bytes(v.total_bytes),
                        v.eligibility,
                        v.eligibility_reason
                    );
                }
            }
        }
        Commands::Recommend { path, level, json } => {
            let advisor = advise_media(&path, level)?;
            let volumes = list_classified_storage_volumes();
            let rec = recommend_best_fit_device(advisor, &volumes);
            if json {
                println!("{}", serde_json::to_string_pretty(&rec)?);
            } else {
                println!(
                    "Game: {} | Original: {} | Est. Compressed (zstd -{level}): {} ({:.1}%) | Required w/ margin: {}",
                    path.display(),
                    format_bytes(rec.advisor.original_bytes),
                    format_bytes(rec.advisor.estimated_compressed_bytes),
                    rec.advisor.estimated_ratio * 100.0,
                    format_bytes(rec.required_bytes_with_margin)
                );
                if let (Some(mount), Some(label)) = (&rec.recommended_mount_path, &rec.recommended_label) {
                    println!("  BEST-FIT RECOMMENDED: {mount} ({label})");
                } else if let Some(reason) = &rec.fallback_reason {
                    println!("  NO SINGLE-MEDIUM FIT: {reason}");
                }
                for cand in rec.candidates {
                    let tag = if cand.is_recommended_best_fit {
                        "RECOMMENDED"
                    } else if cand.volume.eligibility != StorageEligibility::EligibleRemovable {
                        "LOCKED"
                    } else if cand.fits_single_medium {
                        "FITS"
                    } else {
                        "TOO SMALL"
                    };
                    println!(
                        "    [{tag}] {} ({}) — free {} — {}",
                        cand.volume.mount_path,
                        cand.volume.label,
                        format_bytes(cand.volume.free_bytes),
                        cand.volume.eligibility_reason
                    );
                }
            }
        }
        Commands::Scan {
            json,
            steam_path,
            gog_path,
            epic_path,
            amazon_path,
        } => {
            let games = scan_all_games(&ScanConfig {
                steam_paths: steam_path,
                gog_paths: gog_path,
                epic_paths: epic_path,
                amazon_paths: amazon_path,
                manual_games: Vec::new(),
            });
            if json {
                println!("{}", serde_json::to_string_pretty(&games)?);
            } else if games.is_empty() {
                println!("No installed games detected.");
            } else {
                for g in games {
                    println!(
                        "[{:?}] {} (ID: {}, Build: {}, Size: {}) -> {}",
                        g.store,
                        g.title,
                        g.store_app_id,
                        g.build_version,
                        format_bytes(g.size_bytes),
                        g.install_path.display()
                    );
                }
            }
        }
        Commands::Advise { path, level, json } => {
            let report = advise_media(&path, level)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Original: {} ({} files) | Estimated Compressed (zstd -{level}): {} ({:.1}%)",
                    format_bytes(report.original_bytes),
                    report.file_count,
                    format_bytes(report.estimated_compressed_bytes),
                    report.estimated_ratio * 100.0
                );
                for rec in report.recommendations {
                    println!(
                        "  - {} x {} [{}]",
                        rec.units_required,
                        rec.label,
                        if rec.fits_comfortably {
                            "Recommended"
                        } else {
                            "Multi-Disc"
                        }
                    );
                }
            }
        }
        Commands::Pack {
            source,
            output,
            title,
            store,
            app_id,
            version_tag,
            preset,
            custom_mb,
            level,
            iso,
            parity,
            extra_files,
        } => {
            let store_kind: StoreKind = store.into();
            let dir_name = source
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Game")
                .to_owned();
            let resolved_title = title.clone().unwrap_or_else(|| dir_name.clone());
            let mut game = GameEntry {
                title: resolved_title,
                store: store_kind,
                store_app_id: app_id.clone().unwrap_or_else(|| dir_name.clone()),
                build_version: version_tag.clone().unwrap_or_else(|| "1.0".to_owned()),
                install_path: source.clone(),
                install_dir_name: dir_name,
                executable_rel_path: None,
                size_bytes: 0,
                platform: Platform::current(),
            };
            if let Ok(found) = adapter_for(store_kind).scan_games(std::slice::from_ref(&source)) {
                if let Some(mut matched) = found.into_iter().find(|g| g.install_path == source) {
                    if let Some(t) = title {
                        matched.title = t;
                    }
                    if let Some(id) = app_id {
                        matched.store_app_id = id;
                    }
                    if let Some(v) = version_tag {
                        matched.build_version = v;
                    }
                    game = matched;
                }
            }

            let progress = CliProgress;
            let res = pack_archive(
                &game,
                &ArchiveJobOptions {
                    source_dir: source,
                    output_dir: output,
                    media_preset: preset.into(),
                    custom_volume_bytes: custom_mb.map(|mb| mb * 1024 * 1024),
                    max_chunk_bytes: None,
                    compression_level: level,
                    emit_iso: iso,
                    parity_redundancy_pct: parity,
                    extra_files,
                },
                Some(&progress),
                None,
            )?;
            eprintln!();
            println!(
                "Archived '{}' ({} volume(s), {} -> {}, stream BLAKE3: {})",
                res.manifest.game.title,
                res.volume_count,
                format_bytes(res.original_size_bytes),
                format_bytes(res.compressed_size_bytes),
                res.stream_blake3
            );
            for p in res.output_paths {
                println!("  -> {}", p.display());
            }
        }
        Commands::PrintCase {
            template,
            title,
            store,
            app_id,
            version_tag,
            archive_id,
            volume,
            total_volumes,
            cover,
            fetch_art,
            output,
        } => {
            let store_kind: StoreKind = store.into();
            let mut cover_path = cover;
            if cover_path.is_none() && fetch_art {
                let cache_root = std::env::temp_dir().join("coldshelf_art_cache");
                let bundle = fetch_game_artwork(
                    &title,
                    store_kind,
                    app_id.as_deref().unwrap_or(""),
                    &cache_root,
                )?;
                cover_path = bundle.cover_path;
            }
            let res = generate_case_pdf(&PrintCaseRequest {
                template: template.into(),
                title,
                store: format!("{store_kind:?}").to_lowercase(),
                build_version: version_tag,
                archive_id,
                volume_index: volume,
                total_volumes,
                cover_image_path: cover_path,
                output_pdf_path: output,
            })?;
            println!(
                "PDF OK ({}x{} mm, {} bytes, cover={}): {}",
                res.page_width_mm,
                res.page_height_mm,
                res.bytes_written,
                res.embedded_cover_image,
                res.output_pdf_path.display()
            );
        }
        Commands::SyncBack {
            source,
            archive_vol1,
            title,
            store,
            version_tag,
            level,
            parity,
            dry_run,
            enforce_removable,
        } => {
            if dry_run {
                let diff = compute_sync_diff(&source, &archive_vol1, Some(&version_tag))?;
                println!(
                    "SYNC DIFF '{}' [{}]: +{} added, ~{} modified, -{} deleted, {} unchanged",
                    diff.game_title,
                    diff.archive_id,
                    diff.added_files.len(),
                    diff.modified_files.len(),
                    diff.deleted_files.len(),
                    diff.unchanged_count
                );
            } else {
                let dir_name = source
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Game")
                    .to_owned();
                let store_kind: StoreKind = store.into();
                let game = GameEntry {
                    title: title.unwrap_or_else(|| dir_name.clone()),
                    store: store_kind,
                    store_app_id: dir_name.clone(),
                    build_version: version_tag,
                    install_path: source,
                    install_dir_name: dir_name,
                    executable_rel_path: None,
                    size_bytes: 0,
                    platform: Platform::current(),
                };
                let progress = CliProgress;
                let res = apply_sync_back(
                    &game,
                    &archive_vol1,
                    level,
                    parity,
                    enforce_removable,
                    Some(&progress),
                    None,
                )?;
                eprintln!();
                println!(
                    "SYNC-BACK OK [{}]: +{} added, ~{} modified, -{} deleted (new size {}, parity_regenerated={})",
                    res.archive_id,
                    res.added_count,
                    res.modified_count,
                    res.deleted_count,
                    format_bytes(res.new_compressed_size_bytes),
                    res.parity_regenerated
                );
            }
        }
        Commands::Health {
            volume_dir,
            repair,
            json,
        } => {
            if repair {
                let res = repair_shelf_volume(&volume_dir)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&res)?);
                } else {
                    println!(
                        "REPAIR ({:?}): repaired={} data_shards={} parity_shards={} — {}",
                        res.final_status,
                        res.repaired,
                        res.repaired_data_shards,
                        res.repaired_parity_shards,
                        res.message
                    );
                }
            } else {
                let report = scan_shelf_health(&volume_dir)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&report)?);
                } else {
                    println!(
                        "HEALTH [{:?}] ({}% parity: {} data / {} parity): {}",
                        report.status,
                        report.redundancy_pct,
                        report.total_data_shards,
                        report.total_parity_shards,
                        report.message
                    );
                }
                if report.status == ShelfHealthStatus::DamagedUnrepairable {
                    return Err(ColdShelfError::IsoFormat(report.message));
                }
            }
        }
        Commands::PlanVault {
            drive,
            anchor,
            level,
            json,
        } => {
            let volumes = list_classified_storage_volumes();
            let target_norm = drive
                .to_string_lossy()
                .replace('\\', "/")
                .trim_end_matches('/')
                .to_ascii_lowercase();
            let target_vol = volumes
                .iter()
                .find(|v| {
                    v.mount_path
                        .replace('\\', "/")
                        .trim_end_matches('/')
                        .to_ascii_lowercase()
                        == target_norm
                })
                .ok_or_else(|| {
                    ColdShelfError::InvalidPath(format!(
                        "Drive '{}' not found among mounted volumes.",
                        drive.display()
                    ))
                })?;

            let installed = scan_all_games(&ScanConfig::default());
            let metadata_map = coldshelf_core::ColdShelfCatalog::default_catalog_path()
                .filter(|p| p.is_file())
                .and_then(|p| coldshelf_core::ColdShelfCatalog::open(&p).ok())
                .and_then(|c| c.list_all_game_metadata().ok())
                .unwrap_or_default();

            let resolved_anchor = anchor.as_deref().and_then(|q| {
                let ql = q.to_ascii_lowercase();
                installed
                    .iter()
                    .find(|g| {
                        coldshelf_core::game_key(g) == ql
                            || g.store_app_id.to_ascii_lowercase() == ql
                            || g.title.to_ascii_lowercase().contains(&ql)
                    })
                    .map(coldshelf_core::game_key)
            });

            let plan = coldshelf_core::plan_vault_bundles(
                target_vol,
                &installed,
                &metadata_map,
                resolved_anchor.as_deref(),
                level,
            );

            if json {
                println!("{}", serde_json::to_string_pretty(&plan)?);
            } else {
                println!(
                    "Vault Dry-Run Plan -> {} ({}) | Free: {} | Anchor: {}",
                    plan.target_mount_path,
                    plan.target_label,
                    format_bytes(plan.available_free_bytes),
                    plan.anchor_game_key.as_deref().unwrap_or("Auto Best-Fit")
                );
                if plan.scenarios.is_empty() {
                    println!("  No fitting bundle scenarios found for available free space.");
                }
                for s in &plan.scenarios {
                    println!(
                        "  [{}] {} — {} game(s) | {} / {} ({:.1}% used, {} free left)",
                        s.reason_badge.to_uppercase(),
                        s.title,
                        s.games.len(),
                        format_bytes(s.total_estimated_bytes),
                        format_bytes(plan.available_free_bytes),
                        s.utilization_pct,
                        format_bytes(s.remaining_free_bytes)
                    );
                    for g in &s.games {
                        println!(
                            "      * {} ({:?}, ~{}){}",
                            g.game.title,
                            g.game.store,
                            format_bytes(g.estimated_bytes),
                            if g.is_anchor { " [ANCHOR]" } else { "" }
                        );
                    }
                }
            }
        }
        Commands::PackVault {
            output,
            label,
            sources,
            level,
            parity,
            enforce_removable,
        } => {
            let discovered = scan_all_games(&ScanConfig::default());
            let mut games = Vec::with_capacity(sources.len());
            for src in sources {
                if let Some(matched) = discovered.iter().find(|g| g.install_path == src) {
                    games.push(matched.clone());
                } else {
                    let dir_name = src
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("Game")
                        .to_owned();
                    games.push(GameEntry {
                        title: dir_name.clone(),
                        store: StoreKind::Manual,
                        store_app_id: dir_name.clone(),
                        build_version: "1.0".to_owned(),
                        install_path: src,
                        install_dir_name: dir_name,
                        executable_rel_path: None,
                        size_bytes: 0,
                        platform: Platform::current(),
                    });
                }
            }
            let progress = CliProgress;
            let res = coldshelf_core::pack_games_into_vault(
                &coldshelf_core::VaultPackOptions {
                    vault_root: output,
                    vault_label: label,
                    games,
                    compression_level: level,
                    parity_redundancy_pct: parity,
                    enforce_removable_policy: enforce_removable,
                },
                Some(&progress),
                None,
            )?;
            eprintln!();
            println!(
                "VAULT OK '{}' [{}] -> {} ({} game(s), {} -> {})",
                res.vault_label,
                res.vault_id,
                res.vault_root.display(),
                res.total_games_in_vault,
                format_bytes(res.total_original_bytes),
                format_bytes(res.total_compressed_bytes)
            );
        }
        Commands::Verify { path } => {
            let progress = CliProgress;
            let report = verify_archive(&path, &StdinVolumeProvider, Some(&progress), None)?;
            eprintln!();
            println!(
                "VERIFIED OK: '{}' [{}] ({} volume(s), {} chunks, {} files)",
                report.game_title,
                report.archive_id,
                report.volume_count,
                report.verified_chunks,
                report.verified_files
            );
        }
        Commands::Restore {
            source,
            target,
            no_register,
        } => {
            let progress = CliProgress;
            let res = restore_archive(
                &RestoreJobOptions {
                    volume_one_path: source,
                    destination_dir: target,
                    verify_extracted_files: true,
                    register_with_store: !no_register,
                },
                &StdinVolumeProvider,
                Some(&progress),
                None,
            )?;
            eprintln!();
            println!(
                "RESTORED OK: '{}' ({} files) -> {}",
                res.game_title,
                res.restored_files,
                res.destination_dir.display()
            );
            if let Some(action) = res.post_action {
                println!("Store Note: {}", action.message);
                if let Some(uri) = action.launch_uri {
                    println!("Validation URI: {uri}");
                }
            }
        }
    }

    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("\nError: {err}");
            ExitCode::FAILURE
        }
    }
}
