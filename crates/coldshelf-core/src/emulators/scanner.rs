use super::{
    emulator_preset, normalize_extension, DiscoveredEmulatorGame, EmulatorFolderScanStatus,
    EmulatorGameInfo, EmulatorPresetId, EmulatorProfile, EmulatorProfileScanPreview,
};
use crate::model::{GameEntry, Platform, StoreKind};
use crate::stores::calculate_dir_size;
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_SCAN_DEPTH: usize = 4;

fn is_skipped_support_dir(name_lower: &str) -> bool {
    matches!(
        name_lower,
        "bios"
            | "firmware"
            | "saves"
            | "savestates"
            | "states"
            | "shaders"
            | "shader_cache"
            | "cache"
            | "textures"
            | "cheats"
            | ".coldshelf"
            | ".git"
    )
}

fn has_bundled_emulator_binary(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        let is_emu_bin = lower == "xenia.exe"
            || lower.starts_with("xenia_")
            || lower.starts_with("xenia-")
            || lower == "rpcs3.exe"
            || lower == "rpcs3"
            || lower == "dolphin.exe"
            || lower == "dolphin-emu"
            || lower == "pcsx2.exe"
            || lower.starts_with("pcsx2-")
            || (lower.starts_with("ppssppwindows") && lower.ends_with(".exe"))
            || (lower.starts_with("duckstation") && lower.ends_with(".exe"))
            || lower == "xemu.exe"
            || lower == "cemu.exe"
            || matches!(
                lower.as_str(),
                "ryujinx.exe" | "yuzu.exe" | "sudachi.exe" | "eden.exe" | "citron.exe" | "suyu.exe"
            );
        if is_emu_bin {
            return true;
        }
    }
    false
}

fn read_magic(path: &Path, expected: &[u8]) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut buf = vec![0u8; expected.len()];
    file.read_exact(&mut buf).is_ok() && buf.as_slice() == expected
}

fn normalized_path_key(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    if cfg!(target_os = "windows") {
        raw.to_ascii_lowercase()
    } else {
        raw
    }
}

fn make_store_app_id(profile_id: &str, rom_path: &Path) -> String {
    let slug: String = profile_id
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let short_slug: String = slug.trim_matches('-').chars().take(12).collect();
    let short_slug = if short_slug.is_empty() {
        "emu"
    } else {
        short_slug.as_str()
    };

    let mut hasher = blake3::Hasher::new();
    hasher.update(profile_id.trim().to_ascii_lowercase().as_bytes());
    hasher.update(b"\0");
    hasher.update(normalized_path_key(rom_path).as_bytes());
    let hex = hasher.finalize().to_hex().to_string();
    format!("emu-{short_slug}-{}", &hex[..12])
}

fn is_region_or_dump_tag(inner_raw: &str) -> bool {
    let inner = inner_raw.trim();
    if inner.is_empty() {
        return false;
    }
    let lower = inner.to_ascii_lowercase();
    if lower.starts_with("rev ")
        || lower.starts_with("v1.")
        || lower.starts_with("v2.")
        || lower.starts_with("proto")
        || lower.starts_with("beta")
        || lower.starts_with("demo")
        || lower.starts_with("unl")
        || lower.starts_with("en,")
        || lower.starts_with("slus-")
        || lower.starts_with("scus-")
        || lower.starts_with("sles-")
        || lower.starts_with("slpm-")
        || lower == "!"
    {
        return true;
    }

    let parts: Vec<&str> = lower.split(',').map(str::trim).collect();
    !parts.is_empty()
        && parts.iter().all(|part| {
            matches!(
                *part,
                "usa"
                    | "u"
                    | "europe"
                    | "e"
                    | "eur"
                    | "japan"
                    | "j"
                    | "jpn"
                    | "world"
                    | "w"
                    | "pal"
                    | "ntsc"
                    | "ntsc-u"
                    | "ntsc-j"
                    | "en"
                    | "fr"
                    | "de"
                    | "es"
                    | "it"
                    | "ja"
                    | "pt"
                    | "zh"
                    | "ko"
                    | "nl"
                    | "sv"
                    | "no"
                    | "da"
                    | "fi"
                    | "pl"
                    | "ru"
                    | "tr"
                    | "australia"
                    | "canada"
                    | "korea"
                    | "asia"
                    | "brazil"
                    | "spain"
                    | "france"
                    | "germany"
                    | "italy"
                    | "uk"
                    | "unl"
                    | "pd"
            )
        })
}

fn strip_trailing_bracket_or_paren_tags(mut s: String) -> String {
    loop {
        let trimmed = s.trim_end();
        if trimmed.len() != s.len() {
            s = trimmed.to_owned();
        }
        let mut stripped = false;
        if s.ends_with(')') {
            if let Some(open) = s.rfind('(') {
                let inner = &s[open + 1..s.len() - 1];
                if is_region_or_dump_tag(inner) {
                    s.truncate(open);
                    stripped = true;
                }
            }
        } else if s.ends_with(']') {
            if let Some(open) = s.rfind('[') {
                let inner = &s[open + 1..s.len() - 1];
                if is_region_or_dump_tag(inner) || inner.chars().all(|c| c == '!' || c.is_ascii_alphanumeric() || c == '-') {
                    s.truncate(open);
                    stripped = true;
                }
            }
        }
        if !stripped {
            break;
        }
    }
    s
}

/// Produces a clean, human-readable game title from a ROM file stem or directory name.
pub fn clean_rom_title(raw: &str) -> String {
    let replaced = raw.replace('_', " ");
    let stripped = strip_trailing_bracket_or_paren_tags(replaced);
    let collapsed = stripped
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.is_empty() {
        raw.trim().to_owned()
    } else {
        collapsed
    }
}

fn detect_folder_game(dir: &Path, preset: EmulatorPresetId) -> Option<(PathBuf, String)> {
    match preset {
        EmulatorPresetId::Rpcs3 => {
            let eboot = dir.join("PS3_GAME").join("USRDIR").join("EBOOT.BIN");
            let param = dir.join("PS3_GAME").join("PARAM.SFO");
            if eboot.is_file()
                && (read_magic(&eboot, b"SCE\0")
                    || read_magic(&eboot, b"\x7fELF")
                    || param.is_file())
            {
                return Some((eboot, "PS3_GAME/USRDIR/EBOOT.BIN".to_owned()));
            }
            None
        }
        EmulatorPresetId::Cemu => {
            let code_dir = dir.join("code");
            if !code_dir.is_dir() {
                return None;
            }
            let has_sibling_layout = dir.join("content").is_dir() || dir.join("meta").is_dir();
            let Ok(entries) = fs::read_dir(&code_dir) else {
                return None;
            };
            let mut rpx_files: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("rpx"))
                })
                .collect();
            rpx_files.sort();
            if rpx_files.len() == 1 || (has_sibling_layout && !rpx_files.is_empty()) {
                let target = rpx_files.remove(0);
                let name = target.file_name()?.to_str()?;
                return Some((target.clone(), format!("code/{name}")));
            }
            None
        }
        EmulatorPresetId::Xenia => {
            let xex = dir.join("default.xex");
            if xex.is_file() && (read_magic(&xex, b"XEX2") || read_magic(&xex, b"XEX1")) {
                return Some((xex, "default.xex".to_owned()));
            }
            None
        }
        _ => None,
    }
}

fn resolve_m3u_targets(m3u_path: &Path, dir: &Path) -> Vec<PathBuf> {
    let Ok(raw) = fs::read_to_string(m3u_path) else {
        return Vec::new();
    };
    let mut targets = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let candidate = Path::new(trimmed);
        if candidate.is_absolute()
            || candidate
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            continue;
        }
        let resolved = dir.join(candidate);
        if resolved.is_file() {
            targets.push(resolved);
        }
    }
    targets
}

fn resolve_cue_targets(cue_path: &Path, dir: &Path) -> Vec<PathBuf> {
    let Ok(raw) = fs::read_to_string(cue_path) else {
        return Vec::new();
    };
    let mut targets = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if !lower.starts_with("file ") {
            continue;
        }
        let rest = trimmed[5..].trim_start();
        let file_part = if let Some(after_quote) = rest.strip_prefix('"') {
            after_quote.split('"').next().unwrap_or("")
        } else {
            rest.split_whitespace().next().unwrap_or("")
        };
        if file_part.is_empty() {
            continue;
        }
        let candidate = Path::new(file_part);
        if candidate.is_absolute()
            || candidate
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            continue;
        }
        let resolved = dir.join(candidate);
        if resolved.is_file() {
            targets.push(resolved);
        }
    }
    targets
}

struct DiscoveredEntryInput<'a> {
    profile: &'a EmulatorProfile,
    requires_user_firmware: bool,
    title_raw: &'a str,
    install_path: PathBuf,
    install_dir_name: String,
    executable_rel_path: Option<String>,
    rom_path: PathBuf,
    size_bytes: u64,
    is_single_file_rom: bool,
}

fn build_discovered_entry(input: DiscoveredEntryInput<'_>) -> DiscoveredEmulatorGame {
    let store_app_id = make_store_app_id(&input.profile.id, &input.rom_path);
    let entry = GameEntry {
        title: clean_rom_title(input.title_raw),
        store: StoreKind::Manual,
        store_app_id,
        build_version: input.profile.platform_label.trim().to_owned(),
        install_path: input.install_path,
        install_dir_name: input.install_dir_name,
        executable_rel_path: input.executable_rel_path,
        size_bytes: input.size_bytes,
        platform: Platform::current(),
    };
    let info = EmulatorGameInfo {
        profile_id: input.profile.id.clone(),
        profile_name: input.profile.name.clone(),
        preset: input.profile.preset,
        platform_label: input.profile.platform_label.clone(),
        rom_path: input.rom_path,
        is_single_file_rom: input.is_single_file_rom,
        requires_user_firmware: input.requires_user_firmware,
        has_custom_override: false,
    };
    DiscoveredEmulatorGame { entry, info }
}

fn scan_directory_tree(
    profile: &EmulatorProfile,
    requires_user_firmware: bool,
    extensions: &HashSet<String>,
    root: &Path,
    out: &mut Vec<DiscoveredEmulatorGame>,
) {
    if !root.is_dir() {
        return;
    }
    let max_depth = if profile.recursive_scan {
        MAX_SCAN_DEPTH
    } else {
        0
    };
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    let mut visited_dirs = HashSet::new();

    while let Some((dir, depth)) = stack.pop() {
        let dir_key = normalized_path_key(&dir);
        if !visited_dirs.insert(dir_key) {
            continue;
        }
        if depth > 0 && has_bundled_emulator_binary(&dir) {
            continue;
        }
        if depth > 0 && profile.preset.supports_folder_games() {
            if let Some((rom_path, rel_path)) = detect_folder_game(&dir, profile.preset) {
                let dir_name = dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Emulator Game")
                    .to_owned();
                let title_raw = dir_name.clone();
                let size_bytes = calculate_dir_size(&dir);
                out.push(build_discovered_entry(DiscoveredEntryInput {
                    profile,
                    requires_user_firmware,
                    title_raw: &title_raw,
                    install_path: dir.clone(),
                    install_dir_name: dir_name,
                    executable_rel_path: Some(rel_path),
                    rom_path,
                    size_bytes,
                    is_single_file_rom: false,
                }));
                continue;
            }
        }

        let Ok(read_dir) = fs::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = Vec::new();
        let mut subdirs: Vec<PathBuf> = Vec::new();

        for entry in read_dir.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let path = entry.path();
            if ft.is_dir() {
                if depth < max_depth {
                    let name_lower = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|s| s.to_ascii_lowercase())
                        .unwrap_or_default();
                    if !is_skipped_support_dir(&name_lower) {
                        subdirs.push(path);
                    }
                }
            } else if ft.is_file() {
                files.push(path);
            }
        }

        files.sort();
        subdirs.sort();

        // Multi-disc / multi-track suppression inside this directory.
        let mut suppressed: HashSet<String> = HashSet::new();
        let mut extra_sizes: BTreeMap<String, u64> = BTreeMap::new();

        if extensions.contains("m3u") {
            for f in &files {
                let is_m3u = f
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("m3u"));
                if is_m3u {
                    let targets = resolve_m3u_targets(f, &dir);
                    let mut sum = 0u64;
                    for target in targets {
                        let tkey = normalized_path_key(&target);
                        if suppressed.insert(tkey) {
                            sum = sum.saturating_add(fs::metadata(&target).map(|m| m.len()).unwrap_or(0));
                        }
                        if target
                            .extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("cue"))
                        {
                            for bin in resolve_cue_targets(&target, target.parent().unwrap_or(&dir)) {
                                let bkey = normalized_path_key(&bin);
                                if suppressed.insert(bkey) {
                                    sum = sum.saturating_add(
                                        fs::metadata(&bin).map(|m| m.len()).unwrap_or(0),
                                    );
                                }
                            }
                        }
                    }
                    extra_sizes.insert(normalized_path_key(f), sum);
                }
            }
        }

        if extensions.contains("cue") {
            for f in &files {
                let fkey = normalized_path_key(f);
                if suppressed.contains(&fkey) {
                    continue;
                }
                let is_cue = f
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("cue"));
                if is_cue {
                    let targets = resolve_cue_targets(f, &dir);
                    let mut sum = 0u64;
                    for target in targets {
                        let tkey = normalized_path_key(&target);
                        if suppressed.insert(tkey) {
                            sum = sum.saturating_add(fs::metadata(&target).map(|m| m.len()).unwrap_or(0));
                        }
                    }
                    extra_sizes.insert(fkey, sum);
                }
            }
        }

        for f in files {
            let fkey = normalized_path_key(&f);
            if suppressed.contains(&fkey) {
                continue;
            }
            let Some(ext) = f
                .extension()
                .and_then(|e| e.to_str())
                .and_then(normalize_extension)
            else {
                continue;
            };
            if !extensions.contains(&ext) {
                continue;
            }
            let stem = f
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("ROM")
                .to_owned();
            let dir_name = f
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .unwrap_or("ROMs")
                .to_owned();
            let base_len = fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
            let total_size = base_len.saturating_add(*extra_sizes.get(&fkey).unwrap_or(&0));
            out.push(build_discovered_entry(DiscoveredEntryInput {
                profile,
                requires_user_firmware,
                title_raw: &stem,
                install_path: f.clone(),
                install_dir_name: dir_name,
                executable_rel_path: None,
                rom_path: f,
                size_bytes: total_size,
                is_single_file_rom: true,
            }));
        }

        for sub in subdirs.into_iter().rev() {
            stack.push((sub, depth + 1));
        }
    }
}

/// Scans a single emulator profile's configured ROM folders.
pub fn scan_emulator_profile(profile: &EmulatorProfile) -> Vec<DiscoveredEmulatorGame> {
    if profile.validate().is_err() {
        return Vec::new();
    }
    let preset = emulator_preset(profile.preset);
    let extensions: HashSet<String> = profile
        .file_extensions
        .iter()
        .filter_map(|e| normalize_extension(e))
        .collect();
    let mut discovered = Vec::new();
    let mut seen_roms = HashSet::new();

    for folder in &profile.rom_folders {
        let mut folder_hits = Vec::new();
        scan_directory_tree(
            profile,
            preset.requires_user_firmware,
            &extensions,
            folder,
            &mut folder_hits,
        );
        for hit in folder_hits {
            if seen_roms.insert(normalized_path_key(&hit.info.rom_path)) {
                discovered.push(hit);
            }
        }
    }
    discovered.sort_by_key(|d| d.entry.title.to_lowercase());
    discovered
}

/// Scans all enabled emulator profiles, deduplicating overlapping ROM paths.
pub fn scan_emulator_profiles(profiles: &[EmulatorProfile]) -> Vec<DiscoveredEmulatorGame> {
    let mut all = Vec::new();
    let mut seen_ids = HashSet::new();
    for profile in profiles {
        if !profile.enabled {
            continue;
        }
        for item in scan_emulator_profile(profile) {
            if seen_ids.insert(item.entry.store_app_id.clone()) {
                all.push(item);
            }
        }
    }
    all.sort_by_key(|d| d.entry.title.to_lowercase());
    all
}

/// Performs a read-only diagnostic scan preview for a single profile without mutating settings.
pub fn preview_emulator_profile_scan(
    profile: &EmulatorProfile,
    host_platform: Platform,
) -> EmulatorProfileScanPreview {
    let preset = emulator_preset(profile.preset);
    let platform_supported = preset.supported_host_platforms.contains(&host_platform);
    let executable_exists = super::launch::is_valid_emulator_executable(&profile.executable_path);
    let core_required =
        preset.requires_core || profile.launch_args.iter().any(|arg| arg.contains("{core}"));
    let core_exists = profile
        .core_path
        .as_ref()
        .is_some_and(|p| p.is_file());

    let mut warnings = Vec::new();
    if let Err(err) = profile.validate() {
        warnings.push(err);
    }
    if !profile.enabled {
        warnings.push("Profile is disabled and will not appear in library scans.".to_owned());
    }
    if !platform_supported {
        warnings.push(format!(
            "{} preset is not supported on {}.",
            preset.name,
            match host_platform {
                Platform::Windows => "Windows",
                Platform::Linux => "Linux",
            }
        ));
    }
    if !executable_exists {
        warnings.push(format!(
            "Emulator executable was not found or is not executable: {}",
            profile.executable_path.display()
        ));
    }
    if core_required && !core_exists {
        warnings.push("Required emulator core file was not found.".to_owned());
    }
    if preset.requires_user_firmware {
        warnings.push(format!(
            "{} requires user-supplied console firmware / BIOS configured inside the emulator.",
            preset.name
        ));
    }

    let extensions: HashSet<String> = profile
        .file_extensions
        .iter()
        .filter_map(|e| normalize_extension(e))
        .collect();
    let mut folder_statuses = Vec::with_capacity(profile.rom_folders.len());
    let mut all_hits = Vec::new();
    let mut seen_roms = HashSet::new();

    for folder in &profile.rom_folders {
        let exists = folder.is_dir();
        if !exists {
            warnings.push(format!("ROM folder does not exist: {}", folder.display()));
            folder_statuses.push(EmulatorFolderScanStatus {
                folder_path: folder.clone(),
                exists: false,
                discovered_count: 0,
            });
            continue;
        }
        let mut hits = Vec::new();
        if profile.validate().is_ok() {
            scan_directory_tree(
                profile,
                preset.requires_user_firmware,
                &extensions,
                folder,
                &mut hits,
            );
        }
        let mut unique_count = 0usize;
        for hit in hits {
            if seen_roms.insert(normalized_path_key(&hit.info.rom_path)) {
                unique_count += 1;
                all_hits.push(hit);
            }
        }
        folder_statuses.push(EmulatorFolderScanStatus {
            folder_path: folder.clone(),
            exists: true,
            discovered_count: unique_count,
        });
    }

    all_hits.sort_by_key(|d| d.entry.title.to_lowercase());
    let discovered_count = all_hits.len();
    let sample_titles = all_hits
        .into_iter()
        .take(8)
        .map(|d| d.entry.title)
        .collect();

    EmulatorProfileScanPreview {
        profile_id: profile.id.clone(),
        executable_exists,
        core_required,
        core_exists,
        platform_supported,
        discovered_count,
        sample_titles,
        folder_statuses,
        warnings,
    }
}
