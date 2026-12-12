//! Per-game alternative launch actions with structured argv vectors and validated working
//! directories (Phase 2.25).
//!
//! All launches use direct `std::process::Command` execution with explicit `argv` elements and
//! never invoke a system shell (`cmd.exe`, `sh`, etc.).

#[cfg(test)]
mod tests;

use crate::error::{ColdShelfError, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

pub const MAX_GAME_LAUNCH_ACTIONS: usize = 16;
pub const MAX_ACTION_ID_LEN: usize = 64;
pub const MAX_ACTION_LABEL_LEN: usize = 120;
pub const MAX_ACTION_ARGS: usize = 32;
pub const MAX_ACTION_ARG_LEN: usize = 1024;

fn contains_control_chars(value: &str) -> bool {
    value.bytes().any(|b| b == 0 || b == b'\r' || b == b'\n')
}

fn has_parent_dir(path: &Path) -> bool {
    path.components()
        .any(|component| matches!(component, Component::ParentDir))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GameLaunchAction {
    pub id: String,
    pub game_key: String,
    pub label: String,
    pub executable_path: PathBuf,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub working_dir: Option<PathBuf>,
    #[serde(default)]
    pub sort_order: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ResolvedGameLaunchAction {
    pub action_id: String,
    pub label: String,
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub working_dir: PathBuf,
    pub command_preview: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GameActionLaunchResult {
    pub action_id: String,
    pub label: String,
    pub executable: PathBuf,
    pub working_dir: PathBuf,
    pub pid: u32,
}

/// Validates structural invariants of a `GameLaunchAction` without touching the filesystem.
pub fn validate_game_launch_action(action: &GameLaunchAction) -> Result<()> {
    let id = action.id.trim();
    if id.is_empty()
        || id.len() > MAX_ACTION_ID_LEN
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(ColdShelfError::InvalidInput(
            "Launch action ID must be 1-64 ASCII letters, numbers, '-' or '_'.".to_owned(),
        ));
    }

    let game_key = action.game_key.trim();
    if game_key.is_empty() || game_key.len() > 256 || contains_control_chars(game_key) {
        return Err(ColdShelfError::InvalidInput(
            "Launch action game key is invalid.".to_owned(),
        ));
    }

    let label = action.label.trim();
    if label.is_empty()
        || label.chars().count() > MAX_ACTION_LABEL_LEN
        || contains_control_chars(label)
    {
        return Err(ColdShelfError::InvalidInput(
            "Launch action label must be 1-120 valid characters.".to_owned(),
        ));
    }

    let exe_raw = action.executable_path.to_string_lossy();
    if exe_raw.trim().is_empty() || contains_control_chars(&exe_raw) {
        return Err(ColdShelfError::InvalidInput(
            "Launch action executable path is invalid or empty.".to_owned(),
        ));
    }
    if !action.executable_path.is_absolute() && has_parent_dir(&action.executable_path) {
        return Err(ColdShelfError::InvalidPath(
            "Relative launch executable path cannot contain '..'.".to_owned(),
        ));
    }

    if action.args.len() > MAX_ACTION_ARGS {
        return Err(ColdShelfError::InvalidInput(format!(
            "Launch action cannot exceed {MAX_ACTION_ARGS} arguments."
        )));
    }
    for arg in &action.args {
        if contains_control_chars(arg) {
            return Err(ColdShelfError::InvalidInput(
                "Launch action arguments cannot contain NUL or newline characters.".to_owned(),
            ));
        }
        if arg.len() > MAX_ACTION_ARG_LEN {
            return Err(ColdShelfError::InvalidInput(format!(
                "Launch action argument exceeds {MAX_ACTION_ARG_LEN} bytes."
            )));
        }
    }

    if let Some(wd) = &action.working_dir {
        let wd_raw = wd.to_string_lossy();
        if wd_raw.trim().is_empty() || contains_control_chars(&wd_raw) {
            return Err(ColdShelfError::InvalidInput(
                "Launch action working directory is invalid or empty.".to_owned(),
            ));
        }
        if !wd.is_absolute() && has_parent_dir(wd) {
            return Err(ColdShelfError::InvalidPath(
                "Relative launch working directory cannot contain '..'.".to_owned(),
            ));
        }
    }

    Ok(())
}

fn verify_direct_executable_safety(canonical_exe: &Path) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        let ext = canonical_exe
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !matches!(ext.as_str(), "exe" | "com") {
            return Err(ColdShelfError::InvalidPath(format!(
                "Only direct '.exe' or '.com' executables can be launched safely without a shell (got '{}').",
                canonical_exe.display()
            )));
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(canonical_exe)?.permissions().mode();
        if mode & 0o111 == 0 {
            return Err(ColdShelfError::InvalidPath(format!(
                "Launch executable does not have execute permission: {}",
                canonical_exe.display()
            )));
        }
    }
    Ok(())
}

fn format_command_preview(executable: &Path, args: &[String]) -> String {
    let mut parts = Vec::with_capacity(args.len() + 1);
    parts.push(format_preview_token(&executable.to_string_lossy()));
    for arg in args {
        parts.push(format_preview_token(arg));
    }
    parts.join(" ")
}

fn format_preview_token(token: &str) -> String {
    if token.is_empty()
        || token
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '&' | '|' | ';'))
    {
        let escaped = token.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{escaped}\"")
    } else {
        token.to_owned()
    }
}

/// Validates and resolves an alternative launch action against an optional `install_path`.
pub fn resolve_game_launch_action(
    action: &GameLaunchAction,
    install_path: Option<&Path>,
) -> Result<ResolvedGameLaunchAction> {
    validate_game_launch_action(action)?;

    let raw_exe = if action.executable_path.is_absolute() {
        action.executable_path.clone()
    } else {
        let root = install_path.ok_or_else(|| {
            ColdShelfError::InvalidInput(format!(
                "Launch action '{}' uses a relative executable path and requires an installed game folder.",
                action.label.trim()
            ))
        })?;
        root.join(&action.executable_path)
    };

    let canonical_exe = fs::canonicalize(&raw_exe).map_err(|e| {
        ColdShelfError::InvalidPath(format!(
            "Launch action '{}' executable was not found at '{}': {e}",
            action.label.trim(),
            raw_exe.display()
        ))
    })?;
    if !canonical_exe.is_file() {
        return Err(ColdShelfError::InvalidPath(format!(
            "Launch action '{}' executable path is not a file: {}",
            action.label.trim(),
            canonical_exe.display()
        )));
    }
    verify_direct_executable_safety(&canonical_exe)?;

    let canonical_install_dir = install_path.and_then(|root| fs::canonicalize(root).ok());

    let resolved_working_dir = if let Some(wd) = &action.working_dir {
        let raw_wd = if wd.is_absolute() {
            wd.clone()
        } else {
            let root = install_path.ok_or_else(|| {
                ColdShelfError::InvalidInput(format!(
                    "Launch action '{}' uses a relative working directory and requires an installed game folder.",
                    action.label.trim()
                ))
            })?;
            root.join(wd)
        };
        let canonical_wd = fs::canonicalize(&raw_wd).map_err(|e| {
            ColdShelfError::InvalidPath(format!(
                "Launch action '{}' working directory was not found at '{}': {e}",
                action.label.trim(),
                raw_wd.display()
            ))
        })?;
        if !canonical_wd.is_dir() {
            return Err(ColdShelfError::InvalidPath(format!(
                "Launch action '{}' working directory is not a folder: {}",
                action.label.trim(),
                canonical_wd.display()
            )));
        }
        canonical_wd
    } else if let Some(dir) = canonical_install_dir.as_ref().filter(|p| p.is_dir()) {
        dir.clone()
    } else {
        canonical_exe
            .parent()
            .filter(|p| p.is_dir())
            .map(Path::to_path_buf)
            .ok_or_else(|| {
                ColdShelfError::InvalidPath(format!(
                    "Could not determine a valid working directory for launch action '{}'.",
                    action.label.trim()
                ))
            })?
    };

    let mut resolved_args = Vec::with_capacity(action.args.len());
    for arg in &action.args {
        if arg.contains("{install_dir}") {
            let root = canonical_install_dir
                .as_deref()
                .or(install_path)
                .ok_or_else(|| {
                    ColdShelfError::InvalidInput(format!(
                        "Launch action '{}' uses '{{install_dir}}' but the game has no install folder.",
                        action.label.trim()
                    ))
                })?;
            resolved_args.push(arg.replace("{install_dir}", &root.to_string_lossy()));
        } else {
            resolved_args.push(arg.clone());
        }
    }

    let command_preview = format_command_preview(&canonical_exe, &resolved_args);
    Ok(ResolvedGameLaunchAction {
        action_id: action.id.trim().to_owned(),
        label: action.label.trim().to_owned(),
        executable: canonical_exe,
        args: resolved_args,
        working_dir: resolved_working_dir,
        command_preview,
    })
}

/// Builds a shell-free `std::process::Command` with exact argv preservation and working directory.
pub fn build_game_action_command(resolved: &ResolvedGameLaunchAction) -> Command {
    let mut cmd = Command::new(&resolved.executable);
    cmd.args(&resolved.args).current_dir(&resolved.working_dir);
    cmd
}

/// Spawns the resolved alternative launch action directly without invoking a shell.
pub fn spawn_game_launch_action(
    resolved: &ResolvedGameLaunchAction,
) -> Result<GameActionLaunchResult> {
    let child = build_game_action_command(resolved).spawn().map_err(|e| {
        ColdShelfError::InvalidPath(format!(
            "Could not launch '{}' ({}): {e}",
            resolved.label,
            resolved.executable.display()
        ))
    })?;
    Ok(GameActionLaunchResult {
        action_id: resolved.action_id.clone(),
        label: resolved.label.clone(),
        executable: resolved.executable.clone(),
        working_dir: resolved.working_dir.clone(),
        pid: child.id(),
    })
}
