use crate::model::Platform;
use serde::{Deserialize, Serialize};

/// Built-in emulator profile presets with explicit platform & firmware metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum EmulatorPresetId {
    Dolphin,
    Pcsx2,
    Duckstation,
    Ppsspp,
    Rpcs3,
    Cemu,
    Xenia,
    Xemu,
    Retroarch,
    Custom,
}

/// Support boundary classification for an emulator preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum EmulatorSupportTier {
    Supported,
    Experimental,
    Custom,
}

/// Authoritative specification for an emulator preset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorPreset {
    pub id: EmulatorPresetId,
    pub name: String,
    pub default_platform_label: String,
    pub console_platforms: Vec<String>,
    pub supported_host_platforms: Vec<Platform>,
    pub default_extensions: Vec<String>,
    pub default_args: Vec<String>,
    pub requires_core: bool,
    pub supports_folder_games: bool,
    pub requires_user_firmware: bool,
    pub support_tier: EmulatorSupportTier,
}

impl EmulatorPresetId {
    /// Returns whether this preset is supported on the given host OS.
    pub fn supports_platform(self, platform: Platform) -> bool {
        emulator_preset(self)
            .supported_host_platforms
            .contains(&platform)
    }

    /// Returns whether this preset requires an explicit core/library path (`{core}`).
    pub const fn requires_core(self) -> bool {
        matches!(self, Self::Retroarch)
    }

    /// Returns whether this preset supports unpacked directory-structured console dumps.
    pub const fn supports_folder_games(self) -> bool {
        matches!(self, Self::Rpcs3 | Self::Cemu | Self::Xenia)
    }

    /// Returns whether this emulator normally requires user-supplied console firmware / BIOS.
    pub const fn requires_user_firmware(self) -> bool {
        matches!(
            self,
            Self::Pcsx2 | Self::Duckstation | Self::Rpcs3 | Self::Xemu
        )
    }
}

fn svec(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

/// Returns the ordered list of all built-in emulator presets.
pub fn list_emulator_presets() -> Vec<EmulatorPreset> {
    vec![
        EmulatorPreset {
            id: EmulatorPresetId::Dolphin,
            name: "Dolphin".to_owned(),
            default_platform_label: "GameCube / Wii".to_owned(),
            console_platforms: svec(&["Nintendo GameCube", "Wii"]),
            supported_host_platforms: vec![Platform::Windows, Platform::Linux],
            default_extensions: svec(&["rvz", "iso", "gcm", "gcz", "wbfs", "ciso", "m3u"]),
            default_args: svec(&["-b", "-e", "{rom}"]),
            requires_core: false,
            supports_folder_games: false,
            requires_user_firmware: false,
            support_tier: EmulatorSupportTier::Supported,
        },
        EmulatorPreset {
            id: EmulatorPresetId::Pcsx2,
            name: "PCSX2".to_owned(),
            default_platform_label: "PlayStation 2".to_owned(),
            console_platforms: svec(&["PlayStation 2"]),
            supported_host_platforms: vec![Platform::Windows, Platform::Linux],
            default_extensions: svec(&["chd", "iso", "cso", "bin", "gz", "m3u"]),
            default_args: svec(&["-batch", "--", "{rom}"]),
            requires_core: false,
            supports_folder_games: false,
            requires_user_firmware: true,
            support_tier: EmulatorSupportTier::Supported,
        },
        EmulatorPreset {
            id: EmulatorPresetId::Duckstation,
            name: "DuckStation".to_owned(),
            default_platform_label: "PlayStation 1".to_owned(),
            console_platforms: svec(&["PlayStation 1"]),
            supported_host_platforms: vec![Platform::Windows, Platform::Linux],
            default_extensions: svec(&["chd", "cue", "pbp", "iso", "m3u"]),
            default_args: svec(&["-batch", "--", "{rom}"]),
            requires_core: false,
            supports_folder_games: false,
            requires_user_firmware: true,
            support_tier: EmulatorSupportTier::Supported,
        },
        EmulatorPreset {
            id: EmulatorPresetId::Ppsspp,
            name: "PPSSPP".to_owned(),
            default_platform_label: "PSP".to_owned(),
            console_platforms: svec(&["PlayStation Portable"]),
            supported_host_platforms: vec![Platform::Windows, Platform::Linux],
            default_extensions: svec(&["iso", "cso", "chd", "pbp"]),
            default_args: svec(&["{rom}"]),
            requires_core: false,
            supports_folder_games: false,
            requires_user_firmware: false,
            support_tier: EmulatorSupportTier::Supported,
        },
        EmulatorPreset {
            id: EmulatorPresetId::Rpcs3,
            name: "RPCS3".to_owned(),
            default_platform_label: "PlayStation 3".to_owned(),
            console_platforms: svec(&["PlayStation 3"]),
            supported_host_platforms: vec![Platform::Windows, Platform::Linux],
            default_extensions: svec(&["iso"]),
            default_args: svec(&["--no-gui", "{rom}"]),
            requires_core: false,
            supports_folder_games: true,
            requires_user_firmware: true,
            support_tier: EmulatorSupportTier::Supported,
        },
        EmulatorPreset {
            id: EmulatorPresetId::Cemu,
            name: "Cemu".to_owned(),
            default_platform_label: "Wii U".to_owned(),
            console_platforms: svec(&["Wii U"]),
            supported_host_platforms: vec![Platform::Windows, Platform::Linux],
            default_extensions: svec(&["wua", "wux", "wud", "rpx"]),
            default_args: svec(&["-g", "{rom}"]),
            requires_core: false,
            supports_folder_games: true,
            requires_user_firmware: false,
            support_tier: EmulatorSupportTier::Supported,
        },
        EmulatorPreset {
            id: EmulatorPresetId::Xenia,
            name: "Xenia".to_owned(),
            default_platform_label: "Xbox 360".to_owned(),
            console_platforms: svec(&["Xbox 360"]),
            supported_host_platforms: vec![Platform::Windows],
            default_extensions: svec(&["iso", "xiso", "xex"]),
            default_args: svec(&["{rom}"]),
            requires_core: false,
            supports_folder_games: true,
            requires_user_firmware: false,
            support_tier: EmulatorSupportTier::Experimental,
        },
        EmulatorPreset {
            id: EmulatorPresetId::Xemu,
            name: "xemu".to_owned(),
            default_platform_label: "Xbox".to_owned(),
            console_platforms: svec(&["Original Xbox"]),
            supported_host_platforms: vec![Platform::Windows, Platform::Linux],
            default_extensions: svec(&["xiso", "iso"]),
            default_args: svec(&["-dvd_path", "{rom}"]),
            requires_core: false,
            supports_folder_games: false,
            requires_user_firmware: true,
            support_tier: EmulatorSupportTier::Supported,
        },
        EmulatorPreset {
            id: EmulatorPresetId::Retroarch,
            name: "RetroArch".to_owned(),
            default_platform_label: "Multi-System (libretro)".to_owned(),
            console_platforms: svec(&["Multi-System (libretro core)"]),
            supported_host_platforms: vec![Platform::Windows, Platform::Linux],
            default_extensions: svec(&["zip", "7z", "chd", "cue", "iso", "nes", "sfc", "smc", "gba", "gbc", "gb", "n64", "z64", "nds", "md", "bin", "m3u"]),
            default_args: svec(&["-L", "{core}", "{rom}"]),
            requires_core: true,
            supports_folder_games: false,
            requires_user_firmware: false,
            support_tier: EmulatorSupportTier::Supported,
        },
        EmulatorPreset {
            id: EmulatorPresetId::Custom,
            name: "Custom Emulator".to_owned(),
            default_platform_label: "Custom Platform".to_owned(),
            console_platforms: svec(&["Custom"]),
            supported_host_platforms: vec![Platform::Windows, Platform::Linux],
            default_extensions: svec(&["iso", "chd", "cue", "zip"]),
            default_args: svec(&["{rom}"]),
            requires_core: false,
            supports_folder_games: false,
            requires_user_firmware: false,
            support_tier: EmulatorSupportTier::Custom,
        },
    ]
}

/// Returns the specification for a specific `EmulatorPresetId`.
pub fn emulator_preset(id: EmulatorPresetId) -> EmulatorPreset {
    list_emulator_presets()
        .into_iter()
        .find(|p| p.id == id)
        .expect("all EmulatorPresetId variants exist in list_emulator_presets")
}
