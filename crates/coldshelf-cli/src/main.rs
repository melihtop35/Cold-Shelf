use clap::{Parser, Subcommand, ValueEnum};
use coldshelf_core::stores::adapter_for;
use coldshelf_core::{
    advise_media, pack_archive, restore_archive, scan_all_games, verify_archive,
    ArchiveJobOptions, ColdShelfError, GameEntry, MediaPreset, Platform, ProgressReporter,
    RestoreJobOptions, ScanConfig, StoreKind, VolumeProvider, CORE_VERSION, SPEC_VERSION,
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
    Manual,
}

impl From<StoreArg> for StoreKind {
    fn from(val: StoreArg) -> Self {
        match val {
            StoreArg::Steam => Self::Steam,
            StoreArg::Gog => Self::Gog,
            StoreArg::Epic => Self::Epic,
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

#[derive(Debug, Subcommand)]
enum Commands {
    /// Print ColdShelf core engine and archive specification versions.
    Info,
    /// Scan installed Steam, GOG, Epic, and custom game directories.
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
        Commands::Scan {
            json,
            steam_path,
            gog_path,
            epic_path,
        } => {
            let games = scan_all_games(&ScanConfig {
                steam_paths: steam_path,
                gog_paths: gog_path,
                epic_paths: epic_path,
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
            // Enrich if discovered by store adapter, preserving explicit CLI overrides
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
