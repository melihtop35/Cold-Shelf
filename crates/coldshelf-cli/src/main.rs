mod commands;

use clap::{Parser, Subcommand};
use coldshelf_core::CORE_VERSION;
use commands::{
    archive::{handle_health, handle_pack, handle_sync_back, PackArgs, SyncBackArgs},
    benchmark::{handle_benchmark, BenchmarkArgs},
    media::{handle_export_stl, handle_print_case, ExportStlArgs, PrintCaseArgs},
    restore::{handle_restore, handle_verify},
    scan::{handle_advise, handle_info, handle_recommend, handle_scan, handle_storage, ScanArgs},
    theme::{handle_theme, ThemeCommand},
    vault::{handle_pack_vault, handle_plan_vault},
    HolderArg, PresetArg, StlModeArg, StlTemplateArg, StoreArg, TemplateArg, UsbConnectorArg,
};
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
        /// Output machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Scan installed Steam, GOG, Epic, Amazon, EA, Ubisoft, Xbox, and custom game directories.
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
        /// Additional EA Games install directory path(s) to scan.
        #[arg(long)]
        ea_path: Vec<PathBuf>,
        /// Additional Ubisoft Connect install directory path(s) to scan.
        #[arg(long)]
        ubisoft_path: Vec<PathBuf>,
        /// Skip dynamic DRM-free discovery and scan only store adapters.
        #[arg(long)]
        no_deep_scan: bool,
        /// Output only dynamically discovered standalone DRM-free games.
        #[arg(long)]
        drm_free_only: bool,
        /// Print heuristic score, confidence, engine, source, and signal breakdown for discovered DRM-free games.
        #[arg(long)]
        explain: bool,
    },
    /// Analyze a game directory and recommend optimal physical media.
    Advise {
        /// Path to the installed game folder.
        path: PathBuf,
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
    /// Export a 1:1 millimeter Z-up binary STL for 3D printing.
    ExportStl {
        /// Case template (bluray, dvd, cd_jewel).
        #[arg(long, value_enum, default_value_t = StlTemplateArg::Bluray)]
        template: StlTemplateArg,
        /// Internal modular media holder type.
        #[arg(long, value_enum, default_value_t = HolderArg::OpticalDisc)]
        holder: HolderArg,
        /// Export mode: snap-in media adapter or full case with a modular holder.
        #[arg(long, value_enum, default_value_t = StlModeArg::Adapter)]
        mode: StlModeArg,
        /// USB connector dock kind when `--holder modular_usb` is selected.
        #[arg(long, value_enum, default_value_t = UsbConnectorArg::UsbA)]
        usb_connector: UsbConnectorArg,
        /// Parametric USB body dimensions `<WxTxL>` in millimeters (e.g. `18x8x45`).
        #[arg(long, value_name = "WxTxL")]
        usb_dims: Option<String>,
        /// Include secondary backup MicroSD pocket when `--holder micro_sd` is selected.
        #[arg(long)]
        micro_sd_backup_slot: bool,
        /// Catalog tag used when deriving the default filename.
        #[arg(long, default_value = "#001")]
        catalog: String,
        /// Output STL path (defaults to Documents/ColdShelf/PrintStudio/Models3D/).
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Output machine-readable JSON telemetry.
        #[arg(long)]
        json: bool,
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
    /// Run isolated synthetic large-library catalog & deduplication benchmarks.
    Benchmark {
        /// Comma-separated dataset sizes (defaults to 100,500,2500).
        #[arg(long, value_delimiter = ',')]
        sizes: Vec<usize>,
        /// Output machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Theme Package (`.cstheme` v2) and Component SDK (v1) developer tools.
    Theme {
        #[command(subcommand)]
        subcommand: ThemeCommand,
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

fn run() -> coldshelf_core::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Info => handle_info(),
        Commands::Storage { json } => handle_storage(json)?,
        Commands::Recommend { path, json } => handle_recommend(path, 6, json)?,
        Commands::Scan {
            json,
            steam_path,
            gog_path,
            epic_path,
            amazon_path,
            ea_path,
            ubisoft_path,
            no_deep_scan,
            drm_free_only,
            explain,
        } => handle_scan(ScanArgs {
            json,
            steam_path,
            gog_path,
            epic_path,
            amazon_path,
            ea_path,
            ubisoft_path,
            no_deep_scan,
            drm_free_only,
            explain,
        })?,
        Commands::Advise { path, json } => handle_advise(path, 6, json)?,
        Commands::Pack {
            source,
            output,
            title,
            store,
            app_id,
            version_tag,
            preset,
            custom_mb,
            iso,
            parity,
            extra_files,
        } => handle_pack(PackArgs {
            source,
            output,
            title,
            store,
            app_id,
            version_tag,
            preset,
            custom_mb,
            level: 6,
            iso,
            parity,
            extra_files,
        })?,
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
        } => handle_print_case(PrintCaseArgs {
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
        })?,
        Commands::ExportStl {
            template,
            holder,
            mode,
            usb_connector,
            usb_dims,
            micro_sd_backup_slot,
            catalog,
            output,
            json,
        } => handle_export_stl(ExportStlArgs {
            template,
            holder,
            mode,
            usb_connector,
            usb_dims,
            micro_sd_backup_slot,
            catalog,
            output,
            json,
        })?,
        Commands::SyncBack {
            source,
            archive_vol1,
            title,
            store,
            version_tag,
            parity,
            dry_run,
            enforce_removable,
        } => handle_sync_back(SyncBackArgs {
            source,
            archive_vol1,
            title,
            store,
            version_tag,
            level: 6,
            parity,
            dry_run,
            enforce_removable,
        })?,
        Commands::Health {
            volume_dir,
            repair,
            json,
        } => handle_health(volume_dir, repair, json)?,
        Commands::PlanVault {
            drive,
            anchor,
            json,
        } => handle_plan_vault(drive, anchor, 6, json)?,
        Commands::PackVault {
            output,
            label,
            sources,
            parity,
            enforce_removable,
        } => handle_pack_vault(output, label, sources, 6, parity, enforce_removable)?,
        Commands::Benchmark { sizes, json } => handle_benchmark(BenchmarkArgs { sizes, json })?,
        Commands::Theme { subcommand } => handle_theme(subcommand)?,
        Commands::Verify { path } => handle_verify(path)?,
        Commands::Restore {
            source,
            target,
            no_register,
        } => handle_restore(source, target, no_register)?,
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
