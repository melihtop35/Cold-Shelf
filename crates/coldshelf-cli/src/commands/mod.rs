pub mod archive;
pub mod benchmark;
pub mod media;
pub mod restore;
pub mod scan;
pub mod theme;
pub mod vault;

use clap::ValueEnum;
use coldshelf_core::{
    BoxArtTemplate, CaseTemplate, ColdShelfError, MediaHolderKind, MediaPreset, ProgressReporter,
    StlExportMode, StoreKind, UsbConnectorKind, VolumeProvider,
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

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum StlTemplateArg {
    Bluray,
    Dvd,
    #[value(name = "cd_jewel", alias = "cd-jewel")]
    CdJewel,
}

impl From<StlTemplateArg> for BoxArtTemplate {
    fn from(val: StlTemplateArg) -> Self {
        match val {
            StlTemplateArg::Bluray => Self::BlurayCase,
            StlTemplateArg::Dvd => Self::DvdCase,
            StlTemplateArg::CdJewel => Self::CdJewel,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum HolderArg {
    #[value(name = "optical_disc", alias = "optical-disc")]
    OpticalDisc,
    #[value(name = "micro_sd", alias = "micro-sd")]
    MicroSd,
    #[value(name = "full_sd", alias = "full-sd")]
    FullSd,
    #[value(name = "modular_usb", alias = "modular-usb")]
    ModularUsb,
}

impl From<HolderArg> for MediaHolderKind {
    fn from(val: HolderArg) -> Self {
        match val {
            HolderArg::OpticalDisc => Self::OpticalDisc,
            HolderArg::MicroSd => Self::MicroSd,
            HolderArg::FullSd => Self::FullSd,
            HolderArg::ModularUsb => Self::ModularUsb,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum StlModeArg {
    #[value(name = "adapter", alias = "snap_in_adapter")]
    Adapter,
    #[value(name = "full_case", alias = "full_printable_case")]
    FullCase,
}

impl From<StlModeArg> for StlExportMode {
    fn from(val: StlModeArg) -> Self {
        match val {
            StlModeArg::Adapter => Self::SnapInAdapter,
            StlModeArg::FullCase => Self::FullPrintableCase,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum UsbConnectorArg {
    #[value(name = "usb_a", alias = "usb-a")]
    UsbA,
    #[value(name = "usb_c", alias = "usb-c")]
    UsbC,
}

impl From<UsbConnectorArg> for UsbConnectorKind {
    fn from(val: UsbConnectorArg) -> Self {
        match val {
            UsbConnectorArg::UsbA => Self::UsbA,
            UsbConnectorArg::UsbC => Self::UsbC,
        }
    }
}

pub struct CliProgress {
    state: Mutex<(Instant, String)>,
}

impl CliProgress {
    pub fn new() -> Self {
        Self {
            state: Mutex::new((Instant::now() - Duration::from_secs(1), String::new())),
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
        let (should_emit, phase_changed) = if let Ok(mut guard) = self.state.lock() {
            let phase_changed = !guard.1.is_empty() && guard.1 != phase;
            let first_phase = guard.1.is_empty();
            let at_end = total_bytes > 0 && bytes_processed >= total_bytes;
            if phase_changed || first_phase || at_end || guard.0.elapsed() >= Duration::from_millis(150)
            {
                guard.0 = Instant::now();
                guard.1 = phase.to_owned();
                (true, phase_changed)
            } else {
                (false, false)
            }
        } else {
            (true, false)
        };
        if !should_emit {
            return;
        }
        let pct = if total_bytes > 0 {
            (bytes_processed as f64 / total_bytes as f64 * 100.0).min(100.0)
        } else {
            100.0
        };
        if phase_changed {
            eprintln!();
        }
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
