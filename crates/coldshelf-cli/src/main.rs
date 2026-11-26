use clap::{Parser, Subcommand};
use coldshelf_core::{CORE_VERSION, SPEC_VERSION};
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
    /// Scan installed Steam, GOG, Epic, and configured manual games (Phase 1).
    Scan {
        /// Output machine-readable JSON instead of a summary table.
        #[arg(long)]
        json: bool,
    },
    /// Analyze a game directory and recommend optimal physical media (Phase 1).
    Advise {
        /// Path to the installed game folder.
        path: PathBuf,
        /// Target Zstd compression level (1-19).
        #[arg(long, default_value_t = 6)]
        level: i32,
    },
    /// Pack an installed game into a ColdShelf archive or split ISO set (Phase 1).
    Pack {
        /// Path to the installed game folder.
        source: PathBuf,
        /// Destination directory or drive root for ColdShelf output.
        #[arg(short, long)]
        output: PathBuf,
        /// Emit split burn-ready DiskN.iso files instead of loose files.
        #[arg(long)]
        iso: bool,
    },
    /// Verify a ColdShelf volume or full archive against BLAKE3 manifests (Phase 1).
    Verify {
        /// Path to the ColdShelf archive root or mounted volume.
        path: PathBuf,
    },
    /// Restore and verify a ColdShelf archive back to a target SSD folder (Phase 1).
    Restore {
        /// Path to Volume 1 of the ColdShelf archive.
        source: PathBuf,
        /// Destination SSD directory for restoration.
        #[arg(short, long)]
        target: PathBuf,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    match cli.command {
        Commands::Info => {
            println!("ColdShelf CLI v{CORE_VERSION} (Archive Spec v{SPEC_VERSION})");
            ExitCode::SUCCESS
        }
        Commands::Scan { .. }
        | Commands::Advise { .. }
        | Commands::Pack { .. }
        | Commands::Verify { .. }
        | Commands::Restore { .. } => {
            eprintln!(
                "ColdShelf Phase 0 scaffold: this subcommand will be implemented in Phase 1."
            );
            ExitCode::from(2)
        }
    }
}
