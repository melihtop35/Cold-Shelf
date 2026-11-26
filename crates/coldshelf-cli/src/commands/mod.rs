pub mod archive;
pub mod media;
pub mod restore;
pub mod scan;
pub mod vault;

use clap::ValueEnum;
use coldshelf_core::{
    CaseTemplate, ColdShelfError, MediaPreset, ProgressReporter, StoreKind, VolumeProvider,
};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum StoreArg {
    Steam,
    Gog,
    Epic,
    Amazon,
    Ea,
    Ubisoft,
    Xbox,
    Playstation,
    Manual,
}

impl From<StoreArg> for StoreKind {
    fn from(val: StoreArg) -> Self {
        match val {
            StoreArg::Steam => Self::Steam,
            StoreArg::Gog => Self::Gog,
            StoreArg::Epic => Self::Epic,
            StoreArg::Amazon => Self::Amazon,
            StoreArg::Ea => Self::Ea,
            StoreArg::Ubisoft => Self::Ubisoft,
            StoreArg::Xbox => Self::Xbox,
            StoreArg::Playstation => Self::Playstation,
            StoreArg::Manual => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum PresetArg {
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
pub enum TemplateArg {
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

pub struct CliProgress {
    last_emit: Mutex<Instant>,
}

impl CliProgress {
    pub fn new() -> Self {
        Self {
            last_emit: Mutex::new(Instant::now() - Duration::from_secs(1)),
        }
    }
}

impl Default for CliProgress {
    fn default() -> Self {
        Self::new()
    }
}

impl ProgressReporter for CliProgress {
    fn on_progress(&self, phase: &str, bytes_processed: u64, total_bytes: u64, current_item: &str) {
        let should_emit = if let Ok(mut last) = self.last_emit.lock() {
            if last.elapsed() >= Duration::from_millis(150) || bytes_processed >= total_bytes {
                *last = Instant::now();
                true
            } else {
                false
            }
        } else {
            true
        };
        if !should_emit {
            return;
        }
        let pct = if total_bytes > 0 {
            (bytes_processed as f64 / total_bytes as f64 * 100.0).min(100.0)
        } else {
            100.0
        };
        eprint!("\r[{phase}] {pct:5.1}% ({bytes_processed}/{total_bytes} B) {current_item}   ");
        let _ = io::stderr().flush();
    }
}

pub struct StdinVolumeProvider;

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

pub fn format_bytes(bytes: u64) -> String {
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
