//! Dynamic, read-only OS candidate directory seed collection.
//!
//! Reads Windows Uninstall registry, `GameConfigStore`, DirectX `UserGpuPreferences`,
//! and Desktop / Start Menu `.lnk` shortcuts (via a pure-Rust MS-SHLLINK parser)
//! without hardcoding any directory names or game titles.

use crate::stores::discovery::classifier::{
    is_protected_container_dir, normalize_binary_subdir_to_game_root,
};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Candidate game root path discovered from OS metadata, along with its hint source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateSeed {
    pub path: PathBuf,
    pub source: &'static str,
}

#[cfg(target_os = "windows")]
fn clean_exe_path_spec(raw: &str) -> Option<PathBuf> {
    let mut s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(stripped) = s.strip_prefix('"') {
        if let Some(end_q) = stripped.find('"') {
            s = &stripped[..end_q];
        } else {
            s = stripped;
        }
    } else if let Some((before_comma, after_comma)) = s.rsplit_once(',') {
        if after_comma.trim().trim_start_matches('-').chars().all(|c| c.is_ascii_digit()) {
            s = before_comma;
        }
    }
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let p = PathBuf::from(s);
    let lower = s.to_ascii_lowercase();
    if lower.contains("\\windows\\system32") || lower.contains("\\windows\\syswow64") {
        return None;
    }
    if p.is_file() {
        Some(p)
    } else {
        None
    }
}

fn push_seed_dir(
    raw_dir: &Path,
    source: &'static str,
    seen_norm: &mut BTreeSet<String>,
    out: &mut Vec<CandidateSeed>,
) {
    if !raw_dir.is_dir() {
        return;
    }
    let normalized_root = normalize_binary_subdir_to_game_root(raw_dir);
    if !normalized_root.is_dir() || is_protected_container_dir(&normalized_root) {
        return;
    }
    let key = normalized_root
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase();
    if seen_norm.insert(key) {
        out.push(CandidateSeed {
            path: normalized_root,
            source,
        });
    }
}

/// Parses a Windows `.lnk` (MS-SHLLINK) binary file to extract its local target file path.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn parse_lnk_target_bytes(bytes: &[u8]) -> Option<PathBuf> {
    if bytes.len() < 76 {
        return None;
    }
    let header_size = u32::from_le_bytes(bytes[0..4].try_into().ok()?);
    if header_size != 0x4C {
        return None;
    }
    let link_flags = u32::from_le_bytes(bytes[20..24].try_into().ok()?);
    let has_id_list = (link_flags & 0x0000_0001) != 0;
    let has_link_info = (link_flags & 0x0000_0002) != 0;
    if !has_link_info {
        return None;
    }

    let mut pos: usize = 76;
    if has_id_list {
        let id_list_size = u16::from_le_bytes(bytes.get(pos..pos + 2)?.try_into().ok()?) as usize;
        pos = pos.checked_add(2 + id_list_size)?;
    }

    let link_info = bytes.get(pos..)?;
    if link_info.len() < 28 {
        return None;
    }
    let link_info_size = u32::from_le_bytes(link_info.get(0..4)?.try_into().ok()?) as usize;
    let link_info_header_size = u32::from_le_bytes(link_info.get(4..8)?.try_into().ok()?) as usize;
    let link_info_flags = u32::from_le_bytes(link_info.get(8..12)?.try_into().ok()?);
    if (link_info_flags & 0x01) == 0 || link_info_size > link_info.len() {
        return None;
    }
    let info_slice = &link_info[..link_info_size];

    let read_cstr = |off: usize| -> Option<String> {
        let tail = info_slice.get(off..)?;
        let end = tail.iter().position(|&b| b == 0).unwrap_or(tail.len());
        if end == 0 {
            return None;
        }
        Some(String::from_utf8_lossy(&tail[..end]).into_owned())
    };

    let read_utf16_cstr = |off: usize| -> Option<String> {
        let tail = info_slice.get(off..)?;
        let mut units = Vec::new();
        let mut i = 0usize;
        while i + 2 <= tail.len() {
            let code = u16::from_le_bytes([tail[i], tail[i + 1]]);
            if code == 0 {
                break;
            }
            units.push(code);
            i += 2;
        }
        if units.is_empty() {
            return None;
        }
        String::from_utf16(&units).ok()
    };

    if link_info_header_size >= 0x24 {
        let base_u = u32::from_le_bytes(info_slice.get(28..32)?.try_into().ok()?) as usize;
        let suffix_u = u32::from_le_bytes(info_slice.get(32..36)?.try_into().ok()?) as usize;
        if base_u != 0 {
            if let Some(base) = read_utf16_cstr(base_u) {
                let mut p = PathBuf::from(base);
                if suffix_u != 0 {
                    if let Some(suf) = read_utf16_cstr(suffix_u) {
                        if !suf.is_empty() {
                            p = p.join(suf.trim_start_matches(['\\', '/']));
                        }
                    }
                }
                return Some(p);
            }
        }
    }

    let base_off = u32::from_le_bytes(info_slice.get(16..20)?.try_into().ok()?) as usize;
    let suffix_off = u32::from_le_bytes(info_slice.get(24..28)?.try_into().ok()?) as usize;
    if base_off != 0 {
        if let Some(base) = read_cstr(base_off) {
            let mut p = PathBuf::from(base);
            if suffix_off != 0 {
                if let Some(suf) = read_cstr(suffix_off) {
                    if !suf.is_empty() {
                        p = p.join(suf.trim_start_matches(['\\', '/']));
                    }
                }
            }
            return Some(p);
        }
    }

    None
}

#[cfg(target_os = "windows")]
fn collect_windows_registry_seeds(
    seen_norm: &mut BTreeSet<String>,
    out: &mut Vec<CandidateSeed>,
) {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);

    let uninstall_roots: [(&RegKey, &str); 3] = [
        (&hklm, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
        (
            &hklm,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (&hkcu, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    ];

    for (hive, key_path) in uninstall_roots {
        let Ok(uninstall_key) = hive.open_subkey(key_path) else {
            continue;
        };
        for sub_name in uninstall_key.enum_keys().flatten() {
            let Ok(app_key) = uninstall_key.open_subkey(&sub_name) else {
                continue;
            };
            if let Ok(install_loc) = app_key.get_value::<String, _>("InstallLocation") {
                let trimmed = install_loc.trim().trim_matches('"');
                if !trimmed.is_empty() {
                    push_seed_dir(Path::new(trimmed), "registry_uninstall", seen_norm, out);
                    continue;
                }
            }
            if let Ok(display_icon) = app_key.get_value::<String, _>("DisplayIcon") {
                if let Some(exe_path) = clean_exe_path_spec(&display_icon) {
                    if exe_path
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                    {
                        if let Some(parent) = exe_path.parent() {
                            push_seed_dir(parent, "registry_uninstall", seen_norm, out);
                        }
                    }
                }
            }
        }
    }

    if let Ok(gcs) = hkcu.open_subkey(r"System\GameConfigStore\Children") {
        for sub_name in gcs.enum_keys().flatten() {
            let Ok(child) = gcs.open_subkey(&sub_name) else {
                continue;
            };
            if let Ok(exe_str) = child.get_value::<String, _>("MatchedExeFullPath") {
                if let Some(exe_path) = clean_exe_path_spec(&exe_str) {
                    if let Some(parent) = exe_path.parent() {
                        push_seed_dir(parent, "game_config_store", seen_norm, out);
                    }
                }
            }
        }
    }

    if let Ok(gpu_prefs) = hkcu.open_subkey(r"Software\Microsoft\DirectX\UserGpuPreferences") {
        for (val_name, _) in gpu_prefs.enum_values().flatten() {
            if val_name.to_ascii_lowercase().ends_with(".exe") {
                if let Some(exe_path) = clean_exe_path_spec(&val_name) {
                    if let Some(parent) = exe_path.parent() {
                        push_seed_dir(parent, "directx_gpu_prefs", seen_norm, out);
                    }
                }
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn collect_windows_shortcut_seeds(
    seen_norm: &mut BTreeSet<String>,
    out: &mut Vec<CandidateSeed>,
) {
    let mut shortcut_roots = Vec::new();
    if let Some(desktop) = dirs::desktop_dir() {
        shortcut_roots.push(desktop);
    }
    if let Some(public) = std::env::var_os("PUBLIC") {
        shortcut_roots.push(PathBuf::from(public).join("Desktop"));
    }
    if let Some(roaming) = dirs::config_dir() {
        shortcut_roots.push(roaming.join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Some(program_data) = std::env::var_os("ProgramData") {
        shortcut_roots
            .push(PathBuf::from(program_data).join(r"Microsoft\Windows\Start Menu\Programs"));
    }

    let mut stack: Vec<(PathBuf, usize)> =
        shortcut_roots.into_iter().map(|p| (p, 0)).collect();
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() && depth < 3 {
                stack.push((path, depth + 1));
            } else if meta.is_file()
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
                && meta.len() <= 256 * 1024
            {
                if let Ok(bytes) = fs::read(&path) {
                    if let Some(target) = parse_lnk_target_bytes(&bytes) {
                        if target
                            .extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| {
                                e.eq_ignore_ascii_case("exe")
                                    || e.eq_ignore_ascii_case("bat")
                                    || e.eq_ignore_ascii_case("cmd")
                                    || e.eq_ignore_ascii_case("jar")
                            })
                            && target.is_file()
                        {
                            if let Some(parent) = target.parent() {
                                push_seed_dir(parent, "shortcut_lnk", seen_norm, out);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn collect_linux_desktop_seeds(
    seen_norm: &mut BTreeSet<String>,
    out: &mut Vec<CandidateSeed>,
) {
    let Some(home) = dirs::home_dir() else {
        return;
    };
    let apps_dir = home.join(".local/share/applications");
    let Ok(entries) = fs::read_dir(apps_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        for line in raw.lines() {
            if let Some(exec_val) = line.strip_prefix("Exec=") {
                let first = exec_val.trim().trim_matches('"').split_whitespace().next();
                if let Some(bin) = first {
                    let bin_path = Path::new(bin);
                    if bin_path.is_absolute() && bin_path.is_file() {
                        if let Some(parent) = bin_path.parent() {
                            push_seed_dir(parent, "desktop_entry", seen_norm, out);
                        }
                    }
                }
            } else if let Some(path_val) = line.strip_prefix("Path=") {
                push_seed_dir(Path::new(path_val.trim()), "desktop_entry", seen_norm, out);
            }
        }
    }
}

/// Collects dynamic candidate game installation directories from OS registries,
/// GPU/game tracking stores, and shortcut files.
pub fn collect_os_candidate_seeds() -> Vec<CandidateSeed> {
    let mut seen_norm = BTreeSet::new();
    let mut seeds = Vec::new();

    #[cfg(target_os = "windows")]
    {
        collect_windows_registry_seeds(&mut seen_norm, &mut seeds);
        collect_windows_shortcut_seeds(&mut seen_norm, &mut seeds);
    }

    #[cfg(not(target_os = "windows"))]
    {
        collect_linux_desktop_seeds(&mut seen_norm, &mut seeds);
    }

    seeds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synthetic_ms_shllink_local_base_path() {
        let target = r"C:\Portable\MyIndieGame\game.exe";
        let mut buf = vec![0u8; 76];
        buf[0..4].copy_from_slice(&0x4Cu32.to_le_bytes()); // HeaderSize
        buf[20..24].copy_from_slice(&0x02u32.to_le_bytes()); // HasLinkInfo only

        let mut link_info = vec![0u8; 28];
        let base_off = 28u32;
        link_info[4..8].copy_from_slice(&28u32.to_le_bytes()); // LinkInfoHeaderSize
        link_info[8..12].copy_from_slice(&0x01u32.to_le_bytes()); // VolumeIDAndLocalBasePath
        link_info[16..20].copy_from_slice(&base_off.to_le_bytes());
        link_info.extend_from_slice(target.as_bytes());
        link_info.push(0);
        let total_size = link_info.len() as u32;
        link_info[0..4].copy_from_slice(&total_size.to_le_bytes());
        buf.extend_from_slice(&link_info);

        let parsed = parse_lnk_target_bytes(&buf).expect("parsed lnk target");
        assert_eq!(parsed, PathBuf::from(target));
    }
}
