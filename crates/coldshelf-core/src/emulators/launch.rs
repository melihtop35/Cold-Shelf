use super::{
    contains_control_chars, validate_absolute_path, validate_launch_args,
    EmulatorGameLaunchOverride, EmulatorProfile, ResolvedEmulatorLaunch,
};
use crate::error::{ColdShelfError, Result};
use crate::model::Platform;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Checks whether `path` is a valid, launchable emulator binary on the host OS.
pub fn is_valid_emulator_executable(path: &Path) -> bool {
    if !path.is_absolute() || !path.is_file() {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let is_executable = path
            .metadata()
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false);
        is_executable
            || path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| {
                    e.eq_ignore_ascii_case("appimage") || e.eq_ignore_ascii_case("sh")
                })
    }
    #[cfg(not(any(target_os = "windows", unix)))]
    {
        true
    }
}

fn is_valid_core_file(path: &Path) -> bool {
    if !path.is_absolute() || !path.is_file() {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("dll"))
    }
    #[cfg(target_os = "macos")]
    {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("dylib"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("so"))
    }
}

/// Resolves an emulator executable, working directory, ROM path, optional core, and argv list
/// without invoking a system shell.
pub fn resolve_emulator_launch(
    profiles: &[EmulatorProfile],
    default_profile_id: &str,
    discovered_rom_path: &Path,
    game_override: Option<&EmulatorGameLaunchOverride>,
    host_platform: Platform,
) -> Result<ResolvedEmulatorLaunch> {
    if let Some(ov) = game_override {
        ov.validate().map_err(ColdShelfError::InvalidInput)?;
    }

    let selected_profile_id = game_override
        .and_then(|ov| ov.profile_id.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_profile_id);

    let profile = profiles
        .iter()
        .find(|p| p.id == selected_profile_id)
        .ok_or_else(|| {
            ColdShelfError::InvalidInput(format!(
                "Emulator profile '{selected_profile_id}' was not found."
            ))
        })?;

    profile.validate().map_err(ColdShelfError::InvalidInput)?;

    if !profile.enabled {
        return Err(ColdShelfError::InvalidInput(format!(
            "Emulator profile '{}' is disabled.",
            profile.name
        )));
    }

    if !profile.preset.supports_platform(host_platform) {
        return Err(ColdShelfError::InvalidInput(format!(
            "Emulator preset '{}' is not supported on {}.",
            super::emulator_preset(profile.preset).name,
            match host_platform {
                Platform::Windows => "Windows",
                Platform::Linux => "Linux",
            }
        )));
    }

    if !is_valid_emulator_executable(&profile.executable_path) {
        return Err(ColdShelfError::InvalidPath(format!(
            "Emulator executable does not exist or is not launchable: {}",
            profile.executable_path.display()
        )));
    }

    let rom_path = game_override
        .and_then(|ov| ov.rom_path_override.as_ref())
        .cloned()
        .unwrap_or_else(|| discovered_rom_path.to_path_buf());
    validate_absolute_path(&rom_path, "ROM path").map_err(ColdShelfError::InvalidPath)?;
    if !rom_path.is_file() {
        return Err(ColdShelfError::InvalidPath(format!(
            "ROM or game entry file does not exist: {}",
            rom_path.display()
        )));
    }

    let args_template = game_override
        .and_then(|ov| ov.custom_args.as_ref())
        .unwrap_or(&profile.launch_args);
    validate_launch_args(args_template, "Emulator launch arguments")
        .map_err(ColdShelfError::InvalidInput)?;

    let uses_core_placeholder = args_template.iter().any(|arg| arg.contains("{core}"));
    let core_path = game_override
        .and_then(|ov| ov.core_path_override.as_ref())
        .or(profile.core_path.as_ref())
        .cloned();

    if profile.preset.requires_core() || uses_core_placeholder {
        let core = core_path.as_ref().ok_or_else(|| {
            ColdShelfError::InvalidInput("Emulator core path is required for launch.".to_owned())
        })?;
        validate_absolute_path(core, "Emulator core path").map_err(ColdShelfError::InvalidPath)?;
        if !is_valid_core_file(core) {
            return Err(ColdShelfError::InvalidPath(format!(
                "Emulator core library does not exist or has an invalid extension: {}",
                core.display()
            )));
        }
    }

    let working_dir = game_override
        .and_then(|ov| ov.working_dir_override.as_ref())
        .or(profile.working_dir.as_ref())
        .cloned()
        .or_else(|| profile.executable_path.parent().map(PathBuf::from))
        .ok_or_else(|| {
            ColdShelfError::InvalidPath("Cannot determine emulator working directory.".to_owned())
        })?;
    validate_absolute_path(&working_dir, "Emulator working directory")
        .map_err(ColdShelfError::InvalidPath)?;
    if !working_dir.is_dir() {
        return Err(ColdShelfError::InvalidPath(format!(
            "Emulator working directory does not exist: {}",
            working_dir.display()
        )));
    }

    let rom_str = rom_path.to_str().ok_or_else(|| {
        ColdShelfError::InvalidPath("ROM path is not valid UTF-8.".to_owned())
    })?;
    let rom_dir_str = rom_path
        .parent()
        .and_then(|p| p.to_str())
        .unwrap_or("");
    let rom_name_str = rom_path
        .file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let core_str = core_path
        .as_ref()
        .and_then(|p| p.to_str())
        .unwrap_or("");

    let mut args = Vec::with_capacity(args_template.len());
    for token in args_template {
        let replaced = token
            .replace("{rom}", rom_str)
            .replace("{core}", core_str)
            .replace("{rom_dir}", rom_dir_str)
            .replace("{rom_name}", rom_name_str);
        if contains_control_chars(&replaced) {
            return Err(ColdShelfError::InvalidInput(
                "Resolved launch argument contains disallowed control characters.".to_owned(),
            ));
        }
        args.push(replaced);
    }

    let uses_override = game_override.is_some_and(|ov| {
        ov.profile_id.is_some()
            || ov.custom_args.is_some()
            || ov.core_path_override.is_some()
            || ov.working_dir_override.is_some()
            || ov.rom_path_override.is_some()
    });

    Ok(ResolvedEmulatorLaunch {
        profile_id: profile.id.clone(),
        profile_name: profile.name.clone(),
        preset: profile.preset,
        executable: profile.executable_path.clone(),
        args,
        working_dir,
        rom_path,
        core_path,
        uses_override,
    })
}

/// Builds a direct `std::process::Command` with exact argument vector and working directory.
pub fn build_emulator_command(resolved: &ResolvedEmulatorLaunch) -> Command {
    let mut cmd = Command::new(&resolved.executable);
    cmd.args(&resolved.args).current_dir(&resolved.working_dir);
    cmd
}

/// Spawns the configured emulator process directly without shell interpolation.
pub fn spawn_emulator_launch(resolved: &ResolvedEmulatorLaunch) -> Result<()> {
    build_emulator_command(resolved)
        .spawn()
        .map(|_| ())
        .map_err(|err| {
            ColdShelfError::Io(std::io::Error::new(
                err.kind(),
                format!(
                    "Could not launch emulator '{}': {err}",
                    resolved.profile_name
                ),
            ))
        })
}
