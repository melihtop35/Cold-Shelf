//! Multi-signal structural, middleware, PE-import, and asset heuristic classifier
//! for discovering DRM-free games without hardcoded paths or game names.

use crate::stores::discovery::pe::{inspect_pe_executable, is_elf_executable, PeInfo};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const MAX_ROOT_ENTRIES: usize = 4000;
const MAX_ENTRIES_PER_DIR: usize = 400;
const MAX_CANDIDATE_EXES_TO_INSPECT: usize = 4;
const MAX_JARS_TO_INSPECT: usize = 5;
const MIN_GAME_BYTES_WITH_FINGERPRINT: u64 = 256 * 1024;
const MIN_GAME_BYTES_GENERIC: u64 = 5 * 1024 * 1024;
const MIN_GAME_BYTES_STRONG_PE: u64 = 512 * 1024;

/// Confidence tier assigned to a dynamically discovered DRM-free game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscoveryConfidence {
    High,
    Medium,
}

/// Output of classifying a single candidate directory as a DRM-free game root.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassificationResult {
    pub install_path: PathBuf,
    pub title: String,
    pub build_version: String,
    pub executable_rel_path: String,
    pub score: i32,
    pub confidence: DiscoveryConfidence,
    pub detected_engine: Option<String>,
    pub signals: Vec<String>,
}

#[derive(Debug, Clone)]
struct CandidateExe {
    abs_path: PathBuf,
    rel_path: String,
    file_name_lower: String,
    stem_lower: String,
    size_bytes: u64,
    is_root_level: bool,
    pe: Option<PeInfo>,
}

#[derive(Debug, Default)]
struct DirSurvey {
    root_files_lower: BTreeSet<String>,
    root_dirs_lower: BTreeSet<String>,
    all_rel_files_lower: BTreeSet<String>,
    all_rel_dirs_lower: BTreeSet<String>,
    all_file_names_lower: BTreeSet<String>,
    all_extensions_lower: BTreeSet<String>,
    non_chromium_extensions_lower: BTreeSet<String>,
    candidate_exes: Vec<CandidateExe>,
    gog_info_path: Option<PathBuf>,
    rpg_system_json_path: Option<PathBuf>,
    dosbox_conf_paths: Vec<PathBuf>,
    scummvm_ini_paths: Vec<PathBuf>,
    pck_paths: Vec<PathBuf>,
    data_win_paths: Vec<PathBuf>,
    jar_paths: Vec<PathBuf>,
    xex_paths: Vec<PathBuf>,
    eboot_bin_paths: Vec<PathBuf>,
    console_payload_exts: BTreeSet<String>,
    emulator_payload_subdir: Option<String>,
    script_launchers: Vec<String>,
    unity_data_dirs_lower: BTreeSet<String>,
    observed_bytes: u64,
    has_disqualifier_file: bool,
    has_package_json: bool,
    has_non_game_editor_marker: bool,
    has_chromium_runtime: bool,
    has_html5_game_marker: bool,
    has_index_html: bool,
    has_wasm: bool,
    has_unity_webgl_loader: bool,
    has_swf: bool,
    has_java_versioned_layout: bool,
    java_version_launch_rel: Option<String>,
}

/// Returns `true` if `dir` is an OS root, user profile container, or standard library
/// container that must never itself be classified as a single game installation.
pub fn is_protected_container_dir(dir: &Path) -> bool {
    if dir.parent().is_none() {
        return true;
    }

    let components: Vec<String> = dir
        .components()
        .filter_map(|c| c.as_os_str().to_str())
        .map(|s| s.trim_end_matches(['\\', '/']).to_ascii_lowercase())
        .filter(|s| !s.is_empty() && !s.ends_with(':'))
        .collect();

    if components.is_empty() {
        return true;
    }

    // `C:\Users\<username>`
    if components.len() == 2 && components[0] == "users" {
        return true;
    }
    // `/home/<username>` or `/Users/<username>`
    if components.len() == 2 && (components[0] == "home" || components[0] == "users") {
        return true;
    }

    let Some(last) = components.last() else {
        return true;
    };
    let parent_comp = components
        .len()
        .checked_sub(2)
        .and_then(|idx| components.get(idx))
        .map(|s| s.as_str());

    if matches!(last.as_str(), "local" | "roaming" | "locallow") && parent_comp == Some("appdata") {
        return true;
    }
    if last == "public" && parent_comp == Some("users") {
        return true;
    }

    if matches!(
        last.as_str(),
        "users"
            | "desktop"
            | "documents"
            | "my documents"
            | "downloads"
            | "pictures"
            | "videos"
            | "music"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "appdata"
            | "windows"
            | "system32"
            | "syswow64"
            | "windowsapps"
            | "temp"
            | "tmp"
            | "home"
            | "opt"
            | "usr"
            | "var"
            | "etc"
            | "mnt"
            | "media"
            | "games"
            | "gog games"
            | "steamapps"
            | "common"
    ) {
        return true;
    }

    false
}

/// Walks upward from nested binary directories (such as `Binaries/Win64`, `bin/x64`,
/// `x64`, or `Bin`) to recover the logical game installation root.
pub fn normalize_binary_subdir_to_game_root(dir: &Path) -> PathBuf {
    let mut current = dir.to_path_buf();

    for _ in 0..3 {
        let Some(name) = current.file_name().and_then(|n| n.to_str()) else {
            break;
        };
        let lower = name.to_ascii_lowercase();
        let is_bin_leaf = matches!(
            lower.as_str(),
            "win64"
                | "win32"
                | "x64"
                | "x86"
                | "x86_64"
                | "amd64"
                | "bin"
                | "bin32"
                | "bin64"
                | "binaries"
                | "system"
                | "system64"
                | "shipping"
                | "release"
        );
        if !is_bin_leaf {
            break;
        }
        let Some(parent) = current.parent() else {
            break;
        };
        if is_protected_container_dir(parent) {
            break;
        }
        current = parent.to_path_buf();
    }

    // Unreal Engine layout: `<GameRoot>/<ProjectName>/Binaries/Win64` -> `<GameRoot>/Engine`
    if let Some(parent) = current.parent() {
        if !is_protected_container_dir(parent)
            && parent.join("Engine").is_dir()
            && (current.join("Content").is_dir() || current.join("Binaries").is_dir())
        {
            return parent.to_path_buf();
        }
    }

    current
}

fn is_reparse_point(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

fn is_helper_or_installer_exe(lower: &str) -> bool {
    let stem = lower.strip_suffix(".exe").unwrap_or(lower);
    let prefixes = [
        "unins",
        "uninstall",
        "setup",
        "install",
        "redist",
        "vcredist",
        "vc_redist",
        "dxsetup",
        "dxwebsetup",
        "prereq",
        "ue4prereq",
        "ueprereq",
        "crashhandler",
        "crashreport",
        "crashsender",
        "crashdump",
        "crashpad",
        "bugreport",
        "errorreport",
        "updater",
        "patcher",
        "unitycrashhandler",
        "cefprocess",
        "easyanticheat",
        "battleye",
        "beclient",
        "beservice",
        "dotnetfx",
        "dotnet-",
        "dotnet_",
        "oalinst",
        "physx",
        "directx",
        "webhelper",
        "crashhelper",
        "cefhelper",
        "steamhelper",
        "elevation",
        "dedicated",
        "server",
        "modtool",
        "createdump",
        "squirrel",
    ];
    if prefixes.iter().any(|p| stem.starts_with(p)) {
        return true;
    }
    stem.contains("crashhandler")
        || stem.contains("crashreport")
        || stem.contains("uninstall")
        || stem.contains("vcredist")
        || stem.contains("redist")
        || stem.contains("webhelper")
        || stem.contains("crashsender")
        || stem.contains("overlayrenderer")
        || stem.contains("gameoverlay")
        || stem.ends_with("redistservice")
        || stem.ends_with("updateservice")
        || stem.contains("gameinput")
        || stem.contains("rawinputproxy")
        || stem.ends_with("ipcproxy")
        || stem == "dotnet"
        || stem == "fossilize-replay"
}

fn is_known_non_game_exe(lower: &str, dir: &Path) -> bool {
    if matches!(
        lower,
        "steam.exe"
            | "steamwebhelper.exe"
            | "epicgameslauncher.exe"
            | "epicwebhelper.exe"
            | "galaxyclient.exe"
            | "eadesktop.exe"
            | "origin.exe"
            | "ubisoftconnect.exe"
            | "upc.exe"
            | "battle.net.exe"
            | "playnite.desktopapp.exe"
            | "playnite.fullscreenapp.exe"
            | "heroic.exe"
            | "coldshelf.exe"
            | "coldshelf-app.exe"
            | "ue4editor.exe"
            | "unrealeditor.exe"
            | "blender.exe"
            | "obs64.exe"
            | "obs32.exe"
            | "vlc.exe"
            | "chrome.exe"
            | "msedge.exe"
            | "firefox.exe"
            | "brave.exe"
            | "opera.exe"
            | "code.exe"
            | "cursor.exe"
            | "discord.exe"
            | "spotify.exe"
            | "slack.exe"
            | "teams.exe"
            | "ms-teams.exe"
            | "obsidian.exe"
            | "devenv.exe"
            | "ffmpeg.exe"
            | "handbrake.exe"
            | "krita.exe"
            | "audacity.exe"
            | "7zfm.exe"
            | "winrar.exe"
            | "notepad++.exe"
            | "mpc-hc.exe"
            | "mpc-hc64.exe"
            | "mpc-be.exe"
            | "mpc-be64.exe"
            | "potplayermini.exe"
            | "potplayermini64.exe"
            | "kmplayer.exe"
            | "foobar2000.exe"
            | "mpv.exe"
            | "wmplayer.exe"
    ) {
        return true;
    }
    if lower.starts_with("gimp") && lower.ends_with(".exe") {
        return true;
    }
    if lower == "unity.exe" && dir.join("Data").join("Tools").is_dir() {
        return true;
    }
    false
}

fn is_inspected_subdir_name(lower: &str) -> bool {
    matches!(
        lower,
        "bin"
            | "bin32"
            | "bin64"
            | "binaries"
            | "x64"
            | "x86"
            | "x86_64"
            | "amd64"
            | "win64"
            | "win32"
            | "win-x64"
            | "win-x86"
            | "system"
            | "system64"
            | "engine"
            | "data"
            | "content"
            | "paks"
            | "www"
            | "renpy"
            | "dosbox"
            | "scummvm"
            | "assets"
            | "resources"
            | "js"
            | "managed"
            | "il2cpp_data"
            | "tyrano"
            | "runtimes"
            | "native"
            | "_internal"
            | "lib"
            | "libs"
            | "natives"
            | "jre"
            | "runtime"
            | "release"
            | "retail"
            | "shipping"
            | "client"
            | "windows"
            | "win"
            | "pc"
            | "app"
            | "exe"
            | "program"
            | "build"
            | "chars"
            | "stages"
            | "meta-inf"
            | "air"
            | "adobe air"
            | "ps3_game"
            | "usrdir"
            | "dev_hdd0"
            | "roms"
            | "isos"
    ) || lower.ends_with("_data")
}

fn is_classic_game_asset_subdir(lower: &str) -> bool {
    matches!(
        lower,
        "data"
            | "assets"
            | "content"
            | "sound"
            | "sounds"
            | "audio"
            | "sfx"
            | "music"
            | "bgm"
            | "textures"
            | "sprites"
            | "gfx"
            | "levels"
            | "maps"
            | "movies"
            | "videos"
            | "shaders"
            | "localization"
            | "lang"
            | "mods"
    )
}

fn is_chromium_pak_filename(lower: &str) -> bool {
    matches!(
        lower,
        "resources.pak"
            | "chrome_100_percent.pak"
            | "chrome_200_percent.pak"
            | "nw_100_percent.pak"
            | "nw_200_percent.pak"
            | "headless_lib_data.pak"
            | "headless_lib_strings.pak"
    ) || (lower.len() <= 10 && lower.ends_with(".pak") && lower.contains('-'))
}

fn read_magic(path: &Path, expected: &[u8]) -> bool {
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let mut buf = vec![0u8; expected.len()];
    f.read_exact(&mut buf).is_ok() && buf.as_slice() == expected
}

fn is_java_library_jar(lower: &str) -> bool {
    lower.starts_with("lwjgl")
        || lower.starts_with("gdx-backend")
        || lower.starts_with("jinput")
        || lower.starts_with("slf4j")
        || lower.starts_with("guava")
        || lower.starts_with("netty")
        || lower.starts_with("gson")
        || lower.starts_with("log4j")
        || lower.contains("-natives-")
        || lower.contains("-sources.")
        || lower.contains("-javadoc.")
        || lower.contains("-srg.")
        || lower.contains("-api.")
}

fn detect_java_versioned_layout(
    root: &Path,
    root_dirs_lower: &BTreeSet<String>,
    root_files_lower: &BTreeSet<String>,
) -> Option<String> {
    if !(root_dirs_lower.contains("libraries")
        && root_dirs_lower.contains("versions")
        && (root_dirs_lower.contains("assets")
            || root_dirs_lower.contains("runtime")
            || root_files_lower.contains("launcher_profiles.json")))
    {
        return None;
    }

    let has_known_libs = root.join("libraries").join("net").join("minecraft").is_dir()
        || root.join("libraries").join("org").join("lwjgl").is_dir();
    let has_launcher_profiles = root_files_lower.contains("launcher_profiles.json");

    let mut found_version_jar: Option<String> = None;
    if let Ok(entries) = fs::read_dir(root.join("versions")) {
        for entry in entries.flatten().take(20) {
            let vdir = entry.path();
            if !vdir.is_dir() {
                continue;
            }
            let Some(vname) = vdir.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let jar_path = vdir.join(format!("{vname}.jar"));
            if jar_path.is_file() && found_version_jar.is_none() {
                found_version_jar = Some(format!("versions/{vname}/{vname}.jar"));
                break;
            }
        }
    }

    if has_known_libs || has_launcher_profiles {
        let launch_rel = found_version_jar.unwrap_or_else(|| {
            if has_launcher_profiles {
                "launcher_profiles.json".to_owned()
            } else {
                "versions".to_owned()
            }
        });
        Some(launch_rel)
    } else {
        None
    }
}

fn record_console_payload(
    survey: &mut DirSurvey,
    path: &Path,
    lower: &str,
    ext_l: &str,
    size_bytes: u64,
    immediate_subdir: Option<&str>,
) {
    let mut matched_payload = false;
    if ext_l == "xex" && survey.xex_paths.len() < 4 {
        survey.xex_paths.push(path.to_path_buf());
        matched_payload = true;
    } else if lower == "eboot.bin" && survey.eboot_bin_paths.len() < 4 {
        survey.eboot_bin_paths.push(path.to_path_buf());
        matched_payload = true;
    } else if matches!(
        ext_l,
        "rpx" | "wua" | "wux" | "rvz" | "wbfs" | "gcm" | "gcz" | "chd" | "cso" | "pbp" | "xiso"
    ) || (matches!(ext_l, "nsp" | "xci") && size_bytes >= 10 * 1024 * 1024)
        || (ext_l == "iso" && size_bytes >= 50 * 1024 * 1024)
    {
        survey.console_payload_exts.insert(ext_l.to_owned());
        matched_payload = true;
    }

    if matched_payload && survey.emulator_payload_subdir.is_none() {
        if let Some(sub) = immediate_subdir {
            let sub_l = sub.to_ascii_lowercase();
            if !sub_l.starts_with("cache")
                && !matches!(
                    sub_l.as_str(),
                    "content" | "dev_hdd0" | "ps3_game" | "usrdir"
                )
            {
                survey.emulator_payload_subdir = Some(sub.to_owned());
            }
        }
    }
}

fn detect_emulator_kind(exes: &[CandidateExe]) -> Option<(&'static str, &'static str)> {
    for exe in exes {
        let name = exe.file_name_lower.as_str();
        if name == "xenia.exe" || name.starts_with("xenia_") || name.starts_with("xenia-") {
            return Some(("Xbox 360 Emulator (Xenia)", "xenia"));
        }
        if name == "rpcs3.exe" {
            return Some(("PS3 Emulator (RPCS3)", "rpcs3"));
        }
        if matches!(
            name,
            "ryujinx.exe" | "yuzu.exe" | "sudachi.exe" | "eden.exe" | "citron.exe" | "suyu.exe"
        ) {
            return Some(("Switch Emulator", "switch"));
        }
        if name == "cemu.exe" {
            return Some(("Wii U Emulator (Cemu)", "cemu"));
        }
        if name == "dolphin.exe" {
            return Some(("GameCube/Wii Emulator (Dolphin)", "dolphin"));
        }
        if name == "pcsx2.exe" || name.starts_with("pcsx2-") {
            return Some(("PS2 Emulator (PCSX2)", "pcsx2"));
        }
        if name.starts_with("ppssppwindows") && name.ends_with(".exe") {
            return Some(("PSP Emulator (PPSSPP)", "ppsspp"));
        }
        if name.starts_with("duckstation") && name.ends_with(".exe") {
            return Some(("PS1 Emulator (DuckStation)", "duckstation"));
        }
        if name == "xemu.exe" {
            return Some(("Xbox Emulator (xemu)", "xemu"));
        }
    }
    None
}

fn is_emulator_dir_name(lower: &str) -> bool {
    lower.starts_with("xenia")
        || lower.starts_with("rpcs3")
        || lower.starts_with("dolphin")
        || lower.starts_with("pcsx2")
        || lower.starts_with("cemu")
        || lower.starts_with("ryujinx")
        || lower.starts_with("yuzu")
        || lower.starts_with("sudachi")
        || lower.starts_with("ppsspp")
        || lower.starts_with("duckstation")
        || lower.starts_with("xemu")
}

fn jar_has_game_engine_marker(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let Ok(meta) = file.metadata() else {
        return false;
    };
    let len = meta.len();
    if len < 22 {
        return false;
    }
    let tail_start = len.saturating_sub(256 * 1024);
    let read_len = (len - tail_start) as usize;
    if file.seek(SeekFrom::Start(tail_start)).is_err() {
        return false;
    }
    let mut buf = vec![0u8; read_len];
    if file.read_exact(&mut buf).is_err() {
        return false;
    }
    const MARKERS: [&[u8]; 5] = [
        b"org/lwjgl/",
        b"com/badlogic/gdx/",
        b"net/minecraft/",
        b"org/newdawn/slick/",
        b"com/jme3/",
    ];
    MARKERS
        .iter()
        .any(|m| buf.windows(m.len()).any(|w| w == *m))
}

fn collect_survey(root: &Path) -> Option<DirSurvey> {
    let mut survey = DirSurvey::default();
    let root_entries = fs::read_dir(root).ok()?;

    let mut root_subdirs_to_visit: Vec<(PathBuf, String)> = Vec::new();
    let mut root_has_direct_exe = false;
    let mut has_renpy_dir = false;
    let mut has_engine_dir = false;
    let mut has_asset_sibling_dir = false;
    let mut has_bin_like_subdir = false;
    let mut has_retro_wrapper_subdir = false;
    let mut has_gog_info = false;

    let mut root_count = 0usize;
    for entry in root_entries.flatten() {
        root_count += 1;
        if root_count > MAX_ROOT_ENTRIES {
            break;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if is_reparse_point(&meta) {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();

        if meta.is_dir() {
            if matches!(
                lower.as_str(),
                ".git" | ".hg" | ".svn" | "node_modules" | ".vs" | ".cargo" | ".egstore"
            ) {
                survey.has_disqualifier_file = true;
                return Some(survey);
            }
            if lower == "renpy" {
                has_renpy_dir = true;
            }
            if lower == "engine" {
                has_engine_dir = true;
            }
            if matches!(lower.as_str(), "dosbox" | "scummvm") {
                has_retro_wrapper_subdir = true;
            }
            if matches!(
                lower.as_str(),
                "bin"
                    | "bin32"
                    | "bin64"
                    | "binaries"
                    | "x64"
                    | "x86"
                    | "x86_64"
                    | "amd64"
                    | "win64"
                    | "win32"
                    | "system"
                    | "system64"
                    | "dosbox"
                    | "scummvm"
                    | "client"
                    | "release"
                    | "retail"
                    | "shipping"
                    | "windows"
                    | "win"
                    | "pc"
                    | "app"
                    | "program"
                    | "runtimes"
                    | "jre"
                    | "runtime"
                    | "_internal"
                    | "lib"
                    | "libs"
                    | "build"
            ) {
                has_bin_like_subdir = true;
            }
            if is_classic_game_asset_subdir(&lower) || lower.ends_with("_data") {
                has_asset_sibling_dir = true;
            }
            if lower.ends_with("_data") {
                survey.unity_data_dirs_lower.insert(lower.clone());
            }
            survey.root_dirs_lower.insert(lower.clone());
            survey.all_rel_dirs_lower.insert(lower.clone());
            root_subdirs_to_visit.push((path, lower));
        } else if meta.is_file() {
            survey.observed_bytes = survey.observed_bytes.saturating_add(meta.len());
            survey.root_files_lower.insert(lower.clone());
            survey.all_rel_files_lower.insert(lower.clone());
            survey.all_file_names_lower.insert(lower.clone());

            if matches!(
                lower.as_str(),
                "coldshelf.toml"
                    | "coldshelf-vault.toml"
                    | "cargo.toml"
                    | "cmakelists.txt"
                    | "makefile"
                    | "pyproject.toml"
                    | "go.mod"
                    | "pom.xml"
                    | "build.gradle"
            ) || lower.ends_with(".sln")
                || lower.ends_with(".csproj")
                || lower.ends_with(".vcxproj")
            {
                survey.has_disqualifier_file = true;
                return Some(survey);
            }
            if lower == "package.json" {
                survey.has_package_json = true;
            }
            if lower == "index.html" {
                survey.has_index_html = true;
            }
            if lower.ends_with(".loader.js") {
                survey.has_unity_webgl_loader = true;
            }
            if matches!(
                lower.as_str(),
                "chrome_100_percent.pak"
                    | "resources.pak"
                    | "icudtl.dat"
                    | "v8_context_snapshot.bin"
                    | "libcef.dll"
                    | "nw_100_percent.pak"
            ) {
                survey.has_chromium_runtime = true;
            }
            if matches!(lower.as_str(), "c2runtime.js" | "c3runtime.js" | "package.nw") {
                survey.has_html5_game_marker = true;
            }
            if lower.starts_with("goggame-") && lower.ends_with(".info") {
                has_gog_info = true;
                if survey.gog_info_path.is_none() {
                    survey.gog_info_path = Some(path.clone());
                }
            }
            if lower.starts_with("dosbox") && lower.ends_with(".conf") {
                survey.dosbox_conf_paths.push(path.clone());
            }
            if lower.starts_with("scummvm") && lower.ends_with(".ini") {
                survey.scummvm_ini_paths.push(path.clone());
            }
            if lower == "data.win" {
                survey.data_win_paths.push(path.clone());
            }
            if (lower.ends_with(".bat") || lower.ends_with(".cmd"))
                && !is_helper_or_installer_exe(&lower)
            {
                survey.script_launchers.push(name.to_owned());
            }
            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                let ext_l = ext.to_ascii_lowercase();
                if ext_l == "pck" {
                    survey.pck_paths.push(path.clone());
                } else if ext_l == "jar"
                    && !is_java_library_jar(&lower)
                    && survey.jar_paths.len() < MAX_JARS_TO_INSPECT
                {
                    survey.jar_paths.push(path.clone());
                } else if ext_l == "wasm" {
                    survey.has_wasm = true;
                } else if ext_l == "swf" {
                    survey.has_swf = true;
                }
                record_console_payload(&mut survey, &path, &lower, &ext_l, meta.len(), None);
                survey.all_extensions_lower.insert(ext_l.clone());
                if !(ext_l == "pak" && is_chromium_pak_filename(&lower)) {
                    survey.non_chromium_extensions_lower.insert(ext_l);
                }
            }

            if is_known_non_game_exe(&lower, root) {
                survey.has_non_game_editor_marker = true;
            }

            let is_win_exe = lower.ends_with(".exe");
            let is_unix_exe = cfg!(not(target_os = "windows"))
                && (lower.ends_with(".x86_64") || lower.ends_with(".x86") || is_elf_executable(&path));

            if is_win_exe || is_unix_exe {
                root_has_direct_exe = true;
                if !is_helper_or_installer_exe(&lower) {
                    let stem_lower = lower.strip_suffix(".exe").unwrap_or(&lower).to_owned();
                    let rel_path = name.to_owned();
                    survey.candidate_exes.push(CandidateExe {
                        abs_path: path,
                        rel_path,
                        file_name_lower: lower,
                        stem_lower,
                        size_bytes: meta.len(),
                        is_root_level: true,
                        pe: None,
                    });
                }
            }
        }
    }

    if let Some(launch_rel) =
        detect_java_versioned_layout(root, &survey.root_dirs_lower, &survey.root_files_lower)
    {
        survey.has_java_versioned_layout = true;
        survey.java_version_launch_rel = Some(launch_rel);
    }

    // Fast bail-out: if there are no root-level executables, jars, webgl index, java versioned layout,
    // or nested-exe engine layout, no game launch target can exist, so skip descending into subdirs.
    if !root_has_direct_exe
        && !has_engine_dir
        && !has_renpy_dir
        && !has_gog_info
        && !has_retro_wrapper_subdir
        && !has_bin_like_subdir
        && survey.jar_paths.is_empty()
        && !survey.has_index_html
        && !survey.has_java_versioned_layout
    {
        return Some(survey);
    }

    // Visit bounded engine/binary/asset subdirs up to depth 3 (4 for runtimes/resources/meta-inf).
    let mut queue: Vec<(PathBuf, String, usize)> = Vec::new();
    for (sub_path, sub_lower) in root_subdirs_to_visit {
        if sub_lower.starts_with("cache") || sub_lower.starts_with("shader") {
            continue;
        }
        let should_enter = is_inspected_subdir_name(&sub_lower)
            || is_classic_game_asset_subdir(&sub_lower)
            || (sub_lower == "game" && (has_renpy_dir || root_has_direct_exe))
            || (has_engine_dir && sub_lower != "engine")
            || (root_has_direct_exe && sub_lower.len() <= 32);

        if !should_enter {
            continue;
        }
        // Without a root-level exe, only enter `bin*`/`x64`/`system*` if the folder also shows
        // game/sibling structure so a parent container folder never absorbs an unrelated child app.
        if !root_has_direct_exe
            && matches!(
                sub_lower.as_str(),
                "bin"
                    | "bin32"
                    | "bin64"
                    | "binaries"
                    | "x64"
                    | "x86"
                    | "x86_64"
                    | "amd64"
                    | "win64"
                    | "win32"
                    | "system"
                    | "system64"
                    | "client"
                    | "release"
                    | "retail"
                    | "shipping"
                    | "windows"
                    | "win"
                    | "pc"
                    | "app"
                    | "program"
            )
            && !has_asset_sibling_dir
            && !has_engine_dir
            && !has_gog_info
            && survey.root_dirs_lower.len() < 2
            && survey.root_files_lower.len() < 3
        {
            continue;
        }
        queue.push((sub_path, sub_lower, 1));
    }

    while let Some((dir_path, rel_prefix_lower, depth)) = queue.pop() {
        let Ok(entries) = fs::read_dir(&dir_path) else {
            continue;
        };
        let mut count = 0usize;
        for entry in entries.flatten() {
            count += 1;
            if count > MAX_ENTRIES_PER_DIR {
                break;
            }
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if is_reparse_point(&meta) {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            let rel_lower = format!("{rel_prefix_lower}/{lower}");

            if meta.is_dir() {
                if lower.starts_with("cache") || lower.starts_with("shader") {
                    continue;
                }
                survey.all_rel_dirs_lower.insert(rel_lower.clone());
                let max_sub_depth = if rel_prefix_lower.starts_with("runtimes")
                    || rel_prefix_lower.starts_with("resources")
                    || rel_prefix_lower.starts_with("meta-inf")
                    || rel_prefix_lower.starts_with("dev_hdd0")
                {
                    4
                } else {
                    3
                };
                if depth < max_sub_depth
                    && (is_inspected_subdir_name(&lower)
                        || is_classic_game_asset_subdir(&lower)
                        || rel_prefix_lower.ends_with("/content")
                        || rel_prefix_lower.ends_with("/binaries")
                        || rel_prefix_lower.ends_with("/runtimes")
                        || rel_prefix_lower.ends_with("/resources")
                        || rel_prefix_lower.ends_with("/ps3_game")
                        || rel_prefix_lower == "content"
                        || rel_prefix_lower == "binaries"
                        || rel_prefix_lower == "runtimes"
                        || rel_prefix_lower == "resources"
                        || rel_prefix_lower == "meta-inf"
                        || rel_prefix_lower == "ps3_game"
                        || rel_prefix_lower == "dev_hdd0"
                        || rel_prefix_lower == "www"
                        || rel_prefix_lower == "data"
                        || has_engine_dir)
                {
                    queue.push((path, rel_lower, depth + 1));
                }
            } else if meta.is_file() {
                survey.observed_bytes = survey.observed_bytes.saturating_add(meta.len());
                survey.all_rel_files_lower.insert(rel_lower.clone());
                survey.all_file_names_lower.insert(lower.clone());

                if matches!(
                    lower.as_str(),
                    "chrome_100_percent.pak"
                        | "resources.pak"
                        | "icudtl.dat"
                        | "v8_context_snapshot.bin"
                        | "libcef.dll"
                        | "nw_100_percent.pak"
                ) {
                    survey.has_chromium_runtime = true;
                }
                if rel_lower == "www/js/rpg_core.js"
                    || rel_lower == "js/rmmz_core.js"
                    || rel_lower == "data/system.json"
                    || rel_lower == "www/data/system.json"
                    || rel_lower.ends_with("/www/js/rpg_core.js")
                    || rel_lower.ends_with("/js/rmmz_core.js")
                    || rel_lower.ends_with("/data/system.json")
                    || matches!(lower.as_str(), "c2runtime.js" | "c3runtime.js" | "package.nw")
                {
                    survey.has_html5_game_marker = true;
                }
                if lower.ends_with(".loader.js") {
                    survey.has_unity_webgl_loader = true;
                }
                if (rel_lower == "www/data/system.json"
                    || rel_lower == "data/system.json"
                    || rel_lower == "resources/app/www/data/system.json"
                    || rel_lower == "resources/app/data/system.json")
                    && survey.rpg_system_json_path.is_none()
                {
                    survey.rpg_system_json_path = Some(path.clone());
                }
                if lower.starts_with("dosbox") && lower.ends_with(".conf") {
                    survey.dosbox_conf_paths.push(path.clone());
                }
                if lower.starts_with("scummvm") && lower.ends_with(".ini") {
                    survey.scummvm_ini_paths.push(path.clone());
                }
                if lower == "data.win" {
                    survey.data_win_paths.push(path.clone());
                }
                if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    let ext_l = ext.to_ascii_lowercase();
                    if ext_l == "pck" {
                        survey.pck_paths.push(path.clone());
                    } else if ext_l == "jar"
                        && !is_java_library_jar(&lower)
                        && survey.jar_paths.len() < MAX_JARS_TO_INSPECT
                    {
                        survey.jar_paths.push(path.clone());
                    } else if ext_l == "wasm" {
                        survey.has_wasm = true;
                    } else if ext_l == "swf" {
                        survey.has_swf = true;
                    }
                    let immediate_sub = rel_lower.split('/').next();
                    record_console_payload(
                        &mut survey,
                        &path,
                        &lower,
                        &ext_l,
                        meta.len(),
                        immediate_sub,
                    );
                    survey.all_extensions_lower.insert(ext_l.clone());
                    if !(ext_l == "pak" && is_chromium_pak_filename(&lower)) {
                        survey.non_chromium_extensions_lower.insert(ext_l);
                    }
                }

                if is_known_non_game_exe(&lower, root) {
                    survey.has_non_game_editor_marker = true;
                }

                // Collect nested candidate exes only from standard executable subdirs (or Unreal Shipping).
                let rel_path_actual = path
                    .strip_prefix(root)
                    .ok()
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|| rel_lower.clone());

                let in_exe_subdir = rel_prefix_lower
                    .split('/')
                    .any(|seg| {
                        matches!(
                            seg,
                            "bin"
                                | "bin32"
                                | "bin64"
                                | "binaries"
                                | "x64"
                                | "x86"
                                | "x86_64"
                                | "amd64"
                                | "win64"
                                | "win32"
                                | "system"
                                | "system64"
                                | "dosbox"
                                | "scummvm"
                                | "_internal"
                                | "client"
                                | "release"
                                | "retail"
                                | "shipping"
                                | "windows"
                                | "win"
                                | "pc"
                                | "app"
                                | "program"
                                | "jre"
                                | "runtime"
                                | "runtimes"
                        )
                    })
                    || lower.ends_with("-win64-shipping.exe")
                    || lower.ends_with("-win32-shipping.exe");

                let allow_nested_exe = in_exe_subdir
                    && (root_has_direct_exe
                        || has_engine_dir
                        || has_asset_sibling_dir
                        || has_gog_info
                        || survey.root_dirs_lower.len() >= 2
                        || survey.root_files_lower.len() >= 3
                        || !survey.dosbox_conf_paths.is_empty()
                        || !survey.scummvm_ini_paths.is_empty());

                let is_win_exe = lower.ends_with(".exe");
                let is_unix_exe = cfg!(not(target_os = "windows"))
                    && (lower.ends_with(".x86_64")
                        || lower.ends_with(".x86")
                        || is_elf_executable(&path));

                if allow_nested_exe && (is_win_exe || is_unix_exe) && !is_helper_or_installer_exe(&lower) {
                    let stem_lower = lower.strip_suffix(".exe").unwrap_or(&lower).to_owned();
                    survey.candidate_exes.push(CandidateExe {
                        abs_path: path,
                        rel_path: rel_path_actual,
                        file_name_lower: lower,
                        stem_lower,
                        size_bytes: meta.len(),
                        is_root_level: false,
                        pe: None,
                    });
                }
            }
        }
    }

    Some(survey)
}

fn check_minimum_dir_bytes(root: &Path, observed_bytes: u64, min_required: u64) -> bool {
    if observed_bytes >= min_required {
        return true;
    }
    let mut total = 0u64;
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    let mut visited = 0usize;
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > 2500 {
                return total >= min_required;
            }
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if is_reparse_point(&meta) {
                continue;
            }
            if meta.is_file() {
                total = total.saturating_add(meta.len());
                if total >= min_required {
                    return true;
                }
            } else if meta.is_dir() && depth < 5 {
                stack.push((path, depth + 1));
            }
        }
    }
    total >= min_required
}

fn matches_pattern(name: &str, pattern: &str) -> bool {
    if let Some(prefix) = pattern.strip_suffix('*') {
        name.starts_with(prefix)
    } else if let Some((left, right)) = pattern.split_once('*') {
        name.starts_with(left) && name.ends_with(right) && name.len() >= left.len() + right.len()
    } else {
        name == pattern
    }
}

fn has_any_file(survey: &DirSurvey, patterns: &[&str]) -> bool {
    survey
        .all_file_names_lower
        .iter()
        .any(|f| patterns.iter().any(|p| matches_pattern(f, p)))
}

fn is_non_game_vendor_pe(pe: &PeInfo) -> bool {
    let company = pe.company_name.as_deref().unwrap_or("").to_ascii_lowercase();
    let product = pe.product_name.as_deref().unwrap_or("").to_ascii_lowercase();
    let desc = pe.file_description.as_deref().unwrap_or("").to_ascii_lowercase();

    let strict_non_game_vendors = [
        "google llc",
        "google inc",
        "mozilla",
        "jetbrains",
        "adobe",
        "nvidia corporation",
        "intel corporation",
        "advanced micro devices",
        "realtek",
        "logitech",
        "razer",
        "corsair",
        "docker",
        "vmware",
        "python software foundation",
        "videolan",
        "blender foundation",
        "obs project",
        "discord",
        "spotify",
        "slack technologies",
        "zoom video",
        "canonical",
        "github",
        "asus",
        "asustek",
        "gigabyte",
        "micro-star",
        "msi",
        "acer",
        "dell",
        "hp inc",
        "hewlett-packard",
        "lenovo",
        "steelseries",
        "hyperx",
        "elgato",
        "nzxt",
        "lian li",
        "cooler master",
        "thermaltake",
        "kingston",
        "crucial",
        "western digital",
        "seagate",
        "samsung electronics",
    ];
    if strict_non_game_vendors.iter().any(|v| company.contains(v)) {
        return true;
    }
    if company.contains("valve") && product.contains("steam") {
        return true;
    }
    if product.contains("microsoft® windows®")
        || product.contains("microsoft windows")
        || product.contains("online services")
        || product.contains("gameinput")
        || desc.contains("redistributable")
        || desc.contains("media player")
        || product.contains("mpc-hc")
        || product.contains("mpc-be")
    {
        return true;
    }
    if company.contains("microsoft") {
        let non_game_ms_keywords = [
            "windows",
            "office",
            "edge",
            "visual studio",
            ".net",
            "sdk",
            "onedrive",
            "teams",
            "powershell",
            "sysinternals",
            "driver",
            "runtime",
            "terminal",
            "winget",
            "defender",
            "sql server",
        ];
        if non_game_ms_keywords
            .iter()
            .any(|kw| product.contains(kw) || desc.contains(kw))
        {
            return true;
        }
    }
    false
}

fn score_pe_imports(
    pe: &PeInfo,
    suppress_graphics: bool,
    has_dosbox_or_engine: bool,
    signals: &mut Vec<String>,
) -> (i32, bool) {
    if pe.is_dll {
        return (0, false);
    }
    let mut score = 0i32;
    if pe.subsystem == 2 {
        score += 5;
        signals.push("pe:gui_subsystem".to_owned());
    } else if pe.subsystem == 3 && !has_dosbox_or_engine {
        score -= 10;
        signals.push("pe:cui_subsystem_penalty".to_owned());
    }

    let has_gfx = !suppress_graphics
        && pe.imported_dlls.iter().any(|d| {
            matches!(
                d.as_str(),
                "d3d12.dll"
                    | "d3d11.dll"
                    | "d3d10.dll"
                    | "d3d10_1.dll"
                    | "d3d9.dll"
                    | "d3d8.dll"
                    | "ddraw.dll"
                    | "dxgi.dll"
                    | "vulkan-1.dll"
                    | "opengl32.dll"
            )
        });
    let has_input = pe.imported_dlls.iter().any(|d| {
        d.starts_with("xinput") || d == "dinput8.dll" || d == "dinput.dll"
    });
    let has_audio = pe.imported_dlls.iter().any(|d| {
        d == "dsound.dll"
            || d.starts_with("xaudio2")
            || d == "openal32.dll"
            || d.starts_with("fmod")
            || d == "mss32.dll"
    });
    let has_winmm = pe.imported_dlls.iter().any(|d| d == "winmm.dll");
    let has_direct_mw = pe.imported_dlls.iter().any(|d| {
        d.starts_with("bink")
            || d.starts_with("physx")
            || d.starts_with("steam_api")
            || d.starts_with("galaxy")
            || d == "sdl2.dll"
            || d == "sdl3.dll"
            || d.starts_with("d3dx9_")
            || d == "unityplayer.dll"
    });

    if has_gfx {
        score += 20;
        signals.push("pe:graphics_api".to_owned());
    }
    if has_input {
        score += 20;
        signals.push("pe:game_input_api".to_owned());
    }
    if has_audio {
        score += 15;
        signals.push("pe:game_audio_api".to_owned());
    } else if has_gfx && has_winmm {
        score += 10;
        signals.push("pe:winmm_multimedia".to_owned());
    }
    if has_direct_mw {
        score += 25;
        signals.push("pe:middleware_import".to_owned());
    }
    if pe.subsystem == 2 && has_gfx && (has_input || has_audio) {
        score += 15;
        signals.push("pe:gui_gfx_input_or_audio_combo".to_owned());
    }
    let has_winmm_gfx_combo = pe.subsystem == 2 && has_gfx && !has_audio && !has_input && has_winmm;
    (score.clamp(-10, 55), has_winmm_gfx_combo)
}

fn clean_directory_title_segment(raw: &str) -> String {
    let stripped_dot = raw.strip_prefix('.').unwrap_or(raw);
    let mut s = stripped_dot.replace('_', " ");

    // Strip trailing release/tag brackets like `[GOG]`, `(Portable)`, `(v1.2)`.
    loop {
        let trimmed = s.trim_end();
        if let Some(idx) = trimmed.rfind('[') {
            if trimmed.ends_with(']') && idx > 0 {
                s = trimmed[..idx].trim_end().to_owned();
                continue;
            }
        }
        if let Some(idx) = trimmed.rfind('(') {
            if trimmed.ends_with(')') && idx > 0 {
                let inner = trimmed[idx + 1..trimmed.len() - 1].to_ascii_lowercase();
                if inner.contains("gog")
                    || inner.contains("portable")
                    || inner.contains("drm-free")
                    || inner.contains("drm free")
                    || inner.starts_with('v')
                    || inner.chars().all(|c| c.is_ascii_digit() || c == '.')
                {
                    s = trimmed[..idx].trim_end().to_owned();
                    continue;
                }
            }
        }
        break;
    }

    // Strip trailing ` v1.2.3` suffix if preceded by whitespace.
    let trimmed = s.trim_end();
    if let Some((head, tail)) = trimmed.rsplit_once(' ') {
        let t = tail.strip_prefix('v').or_else(|| tail.strip_prefix('V')).unwrap_or(tail);
        if !head.is_empty()
            && !t.is_empty()
            && t.chars().next().is_some_and(|c| c.is_ascii_digit())
            && t.chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            s = head.to_owned();
        }
    }

    let final_title = s.trim();
    let out = if final_title.is_empty() {
        raw.to_owned()
    } else {
        final_title.to_owned()
    };
    // Title-case single all-lowercase ASCII words (e.g. `.minecraft` -> `Minecraft`).
    if !out.is_empty()
        && !out.contains(' ')
        && out.chars().all(|c| c.is_ascii_lowercase())
    {
        let mut chars = out.chars();
        if let Some(first) = chars.next() {
            return format!("{}{}", first.to_ascii_uppercase(), chars.as_str());
        }
    }
    out
}

fn clean_directory_title(dir: &Path) -> String {
    let raw = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Unknown Game");
    let cleaned = clean_directory_title_segment(raw);
    let lower = cleaned.to_ascii_lowercase();
    let is_generic_leaf = matches!(
        lower.as_str(),
        "install"
            | "game"
            | "live"
            | "client"
            | "bin"
            | "release"
            | "retail"
            | "shipping"
            | "runtime"
            | "app"
    );
    if is_generic_leaf {
        if let Some(parent) = dir.parent().filter(|p| !is_protected_container_dir(p)) {
            if let Some(parent_raw) = parent.file_name().and_then(|n| n.to_str()) {
                return clean_directory_title_segment(parent_raw);
            }
        }
    }
    cleaned
}

fn is_generic_pe_product_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() || lower.len() <= 2 {
        return true;
    }
    matches!(
        lower.as_str(),
        "game"
            | "application"
            | "executable"
            | "launcher"
            | "client"
            | "unrealengine"
            | "unreal engine"
            | "unity"
            | "unityplayer"
            | "godot engine"
            | "nwjs"
            | "nw.js"
            | "electron"
            | "dosbox"
            | "scummvm"
            | "xenia"
            | "xenia canary"
            | "rpcs3"
            | "dolphin"
            | "pcsx2"
            | "cemu"
            | "ryujinx"
            | "yuzu"
            | "sudachi"
            | "eden"
            | "ppsspp"
            | "duckstation"
            | "xemu"
            | "todo: <product name>"
            | "my product"
    )
}

fn read_gog_info_metadata(path: &Path) -> Option<(Option<String>, Option<String>, Option<String>)> {
    let raw = fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let name = val
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let build = val
        .get("buildId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| match val.get("version") {
            Some(serde_json::Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_owned()),
            Some(serde_json::Value::Number(n)) => Some(n.to_string()),
            _ => None,
        });
    let primary_exe = val
        .get("playTasks")
        .and_then(|v| v.as_array())
        .and_then(|tasks| {
            tasks
                .iter()
                .find(|t| t.get("isPrimary").and_then(|b| b.as_bool()) == Some(true))
                .or_else(|| tasks.first())
        })
        .and_then(|t| t.get("path"))
        .and_then(|v| v.as_str())
        .map(|s| s.replace('\\', "/"));
    Some((name, build, primary_exe))
}

fn read_rpg_maker_title(path: &Path) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    val.get("gameTitle")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn dosbox_conf_looks_bundled_game(survey: &DirSurvey) -> bool {
    if !survey.all_file_names_lower.contains("dosbox.exe") || survey.dosbox_conf_paths.is_empty() {
        return false;
    }
    for conf_path in &survey.dosbox_conf_paths {
        if let Ok(raw) = fs::read_to_string(conf_path) {
            let lower = raw.to_ascii_lowercase();
            if lower.contains("[autoexec]") && (lower.contains("mount ") || lower.contains(".exe") || lower.contains(".com") || lower.contains(".bat")) {
                return true;
            }
        }
    }
    // Or non-trivial sibling game files/subfolders beside dosbox.exe + conf.
    survey.all_file_names_lower.len() >= 8 || !survey.root_dirs_lower.is_empty()
}

/// Evaluates `dir` with multi-signal structural, middleware, PE import, and asset heuristics.
/// Returns `Some(ClassificationResult)` when `dir` exceeds `min_score` and passes safety gates.
pub fn classify_directory(dir: &Path, min_score: i32) -> Option<ClassificationResult> {
    if !dir.is_dir() || is_protected_container_dir(dir) {
        return None;
    }

    let mut survey = collect_survey(dir)?;
    if survey.has_disqualifier_file || survey.has_non_game_editor_marker {
        return None;
    }
    if survey.has_package_json
        && !survey.has_html5_game_marker
        && !survey.all_file_names_lower.contains("unityplayer.dll")
        && !survey.has_wasm
    {
        return None;
    }
    let has_alt_launch_target = !survey.jar_paths.is_empty()
        || survey.has_index_html
        || survey.has_java_versioned_layout
        || survey.all_rel_files_lower.contains("meta-inf/air/application.xml");
    if survey.candidate_exes.is_empty() && !has_alt_launch_target {
        return None;
    }

    let dir_name_lower = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let gog_meta = survey
        .gog_info_path
        .as_deref()
        .and_then(read_gog_info_metadata);
    let gog_primary_rel_lower = gog_meta
        .as_ref()
        .and_then(|m| m.2.as_ref())
        .map(|s| s.to_ascii_lowercase());

    // Pre-sort candidate exes so we inspect the highest-signal executables first (max 4).
    survey.candidate_exes.sort_by_key(|exe| {
        let mut priority = 0i32;
        if gog_primary_rel_lower
            .as_ref()
            .is_some_and(|g| g == &exe.rel_path.to_ascii_lowercase())
        {
            priority -= 1000;
        }
        if exe.file_name_lower.ends_with("-win64-shipping.exe")
            || exe.file_name_lower.ends_with("-win32-shipping.exe")
        {
            priority -= 500;
        }
        if survey
            .unity_data_dirs_lower
            .contains(&format!("{}_data", exe.stem_lower))
        {
            priority -= 400;
        }
        if survey
            .pck_paths
            .iter()
            .any(|p| p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case(&exe.stem_lower)))
        {
            priority -= 350;
        }
        if !dir_name_lower.is_empty()
            && (exe.stem_lower == dir_name_lower
                || dir_name_lower.contains(&exe.stem_lower)
                || exe.stem_lower.contains(&dir_name_lower))
        {
            priority -= 200;
        }
        if exe.is_root_level {
            priority -= 100;
        }
        if exe.file_name_lower.contains("launcher") {
            priority += 50;
        }
        (priority, std::cmp::Reverse(exe.size_bytes))
    });

    for exe in survey
        .candidate_exes
        .iter_mut()
        .take(MAX_CANDIDATE_EXES_TO_INSPECT)
    {
        if exe.file_name_lower.ends_with(".exe") {
            exe.pe = inspect_pe_executable(&exe.abs_path);
        }
    }

    // Category 1: Engine & DRM-free Game Fingerprints (cap +95)
    let mut cat1 = 0i32;
    let mut detected_engine: Option<String> = None;
    let mut signals: Vec<String> = Vec::new();
    let mut set_engine = |name: &str, pts: i32, sig: &str| {
        if pts > cat1 {
            cat1 = pts;
        }
        if detected_engine.is_none() {
            detected_engine = Some(name.to_owned());
        }
        signals.push(sig.to_owned());
    };

    // Unity
    let has_unity_data_files = !survey.unity_data_dirs_lower.is_empty()
        && survey.all_rel_files_lower.iter().any(|f| {
            f.ends_with("/globalgamemanagers")
                || f.ends_with("/resources.assets")
                || f.ends_with("/sharedassets0.assets")
                || f.ends_with("/data.unity3d")
                || f.ends_with("/maindata")
                || f.ends_with("/managed/assembly-csharp.dll")
                || f.contains("/il2cpp_data/")
        });
    if survey.all_file_names_lower.contains("unityplayer.dll")
        || has_unity_data_files
        || (survey.all_file_names_lower.contains("gameassembly.dll")
            && !survey.unity_data_dirs_lower.is_empty())
    {
        set_engine("Unity", 90, "engine:unity");
    }

    // Unreal
    let has_unreal_root = survey.root_dirs_lower.contains("engine")
        && (survey
            .all_rel_files_lower
            .iter()
            .any(|f| f.contains("/content/paks/") && f.ends_with(".pak"))
            || survey.candidate_exes.iter().any(|e| {
                e.file_name_lower.ends_with("-win64-shipping.exe")
                    || e.file_name_lower.ends_with("-win32-shipping.exe")
            }));
    let has_unreal_legacy = (survey.all_rel_dirs_lower.contains("binaries/win64")
        || survey.all_rel_dirs_lower.contains("binaries/win32"))
        && (survey.non_chromium_extensions_lower.contains("upk")
            || survey.all_rel_dirs_lower.iter().any(|d| d.contains("cookedpcconsole")));
    if has_unreal_root || has_unreal_legacy {
        set_engine("Unreal Engine", 90, "engine:unreal");
    }

    // Godot
    let has_godot_embedded = survey
        .candidate_exes
        .iter()
        .any(|e| e.pe.as_ref().is_some_and(|p| p.has_embedded_godot_pck));
    let has_godot_pck = survey.pck_paths.iter().any(|p| read_magic(p, b"GDPC"));
    if has_godot_embedded || has_godot_pck {
        set_engine("Godot", 90, "engine:godot");
    } else if !survey.candidate_exes.is_empty()
        && survey
            .candidate_exes
            .iter()
            .all(|e| e.file_name_lower.starts_with("godot_v"))
    {
        // Bare Godot editor binary without `.pck` or embedded `GDPC`
        return None;
    }

    // GameMaker
    let has_gamemaker = survey.data_win_paths.iter().any(|p| read_magic(p, b"FORM"));
    if has_gamemaker {
        set_engine("GameMaker", 90, "engine:gamemaker");
    }

    // RPG Maker
    let has_rgss = has_any_file(&survey, &["rgss*.dll"])
        && (has_any_file(&survey, &["game.rgss*", "game.ini"])
            || survey.all_rel_files_lower.iter().any(|f| f.starts_with("data/mapinfos")));
    let has_rm_mv_mz = survey.all_rel_files_lower.contains("www/js/rpg_core.js")
        || survey.all_rel_files_lower.contains("js/rmmz_core.js")
        || survey.all_rel_files_lower.contains("resources/app/www/js/rpg_core.js")
        || survey.all_rel_files_lower.contains("resources/app/js/rmmz_core.js")
        || ((survey.all_rel_files_lower.contains("data/system.json")
            || survey.all_rel_files_lower.contains("www/data/system.json"))
            && (survey.all_file_names_lower.contains("nw.dll")
                || survey.all_file_names_lower.contains("game.exe")));
    let has_rm_2k_2k3 = survey.all_file_names_lower.contains("rpg_rt.exe")
        && (survey.all_file_names_lower.contains("rpg_rt.ldb")
            || survey.all_file_names_lower.contains("rpg_rt.lmt")
            || survey.non_chromium_extensions_lower.contains("lmu"));
    if has_rgss || has_rm_mv_mz || has_rm_2k_2k3 {
        set_engine("RPG Maker", 90, "engine:rpg_maker");
    }

    // Ren'Py
    if survey.root_dirs_lower.contains("renpy")
        && survey.root_dirs_lower.contains("game")
        && survey
            .all_rel_files_lower
            .iter()
            .any(|f| f.starts_with("game/") && (f.ends_with(".rpa") || f.ends_with(".rpyc") || f.ends_with(".rpy")))
    {
        set_engine("Ren'Py", 90, "engine:renpy");
    }

    // MonoGame / XNA / FNA / Unity managed .NET
    if has_any_file(
        &survey,
        &[
            "monogame.framework.dll",
            "fna.dll",
            "microsoft.xna.framework*.dll",
            "assembly-csharp.dll",
            "unityengine.dll",
        ],
    ) {
        set_engine("MonoGame/XNA/FNA/.NET", 80, "engine:monogame_xna_fna");
    }

    // Love2D
    if survey.all_file_names_lower.contains("love.dll") {
        set_engine("LÖVE (Love2D)", 80, "engine:love2d");
    }

    // Construct / Tyrano / NW.js HTML5 Game / Standalone WebGL (Unity/Godot/etc.)
    if has_any_file(&survey, &["c2runtime.js", "c3runtime.js"])
        || survey.root_dirs_lower.contains("tyrano")
        || (survey.has_index_html
            && ((survey.has_unity_webgl_loader && survey.has_wasm)
                || (!survey.pck_paths.is_empty() && survey.has_wasm)
                || survey.has_html5_game_marker))
    {
        set_engine("HTML5 / WebGL Game", 80, "engine:html5_game");
    }

    // Java / Minecraft versioned layout OR standalone `.jar` game
    let asset_dir_count = survey
        .root_dirs_lower
        .iter()
        .filter(|d| is_classic_game_asset_subdir(d))
        .count();
    let has_standalone_java_runtime_context = !survey.candidate_exes.is_empty()
        || !survey.script_launchers.is_empty()
        || asset_dir_count >= 1
        || survey.root_dirs_lower.iter().any(|d| {
            matches!(
                d.as_str(),
                "jre" | "runtime" | "lib" | "libs" | "natives"
            )
        });
    let has_java_jar_game = !survey.jar_paths.is_empty()
        && has_standalone_java_runtime_context
        && (has_any_file(&survey, &["lwjgl*.dll", "gdx*.dll", "jinput*.dll"])
            || survey.jar_paths.iter().any(|p| jar_has_game_engine_marker(p)));
    if survey.has_java_versioned_layout {
        set_engine("Java / Minecraft", 90, "engine:java_minecraft_layout");
    } else if has_java_jar_game {
        set_engine("Java / LWJGL / LibGDX", 80, "engine:java_game");
    }

    // MUGEN / OpenBOR
    if survey.all_file_names_lower.contains("mugen.exe")
        && (survey.root_dirs_lower.contains("chars")
            || survey.root_dirs_lower.contains("stages")
            || survey.all_rel_files_lower.contains("data/mugen.cfg"))
    {
        set_engine("M.U.G.E.N", 85, "engine:mugen");
    } else if survey.all_file_names_lower.contains("openbor.exe")
        && survey.non_chromium_extensions_lower.contains("pak")
    {
        set_engine("OpenBOR", 85, "engine:openbor");
    }

    // Flash / Ruffle / Adobe AIR
    let has_non_browser_gui_exe = survey
        .candidate_exes
        .iter()
        .any(|e| e.pe.as_ref().is_some_and(|p| !p.is_dll && p.subsystem == 2));
    if (survey.has_swf && has_non_browser_gui_exe)
        || (survey.all_rel_dirs_lower.contains("adobe air")
            && survey.all_rel_files_lower.contains("meta-inf/air/application.xml"))
    {
        set_engine("Flash / Adobe AIR", 75, "engine:flash_air");
    }

    // Console Emulator-Bundled Game (requires BOTH emulator binary AND verified console game payload)
    let mut is_emulator_bundle = false;
    let mut has_bare_emulator = false;
    if let Some((emu_label, emu_tag)) = detect_emulator_kind(&survey.candidate_exes) {
        let has_payload = match emu_tag {
            "xenia" => {
                survey
                    .xex_paths
                    .iter()
                    .any(|p| read_magic(p, b"XEX2") || read_magic(p, b"XEX1"))
                    || survey.console_payload_exts.contains("iso")
                    || survey.console_payload_exts.contains("xiso")
            }
            "rpcs3" => survey
                .eboot_bin_paths
                .iter()
                .any(|p| read_magic(p, b"SCE\0") || read_magic(p, b"\x7fELF")),
            "switch" => {
                survey.console_payload_exts.contains("nsp")
                    || survey.console_payload_exts.contains("xci")
            }
            "cemu" => {
                survey.console_payload_exts.contains("rpx")
                    || survey.console_payload_exts.contains("wua")
                    || survey.console_payload_exts.contains("wux")
            }
            "dolphin" => {
                survey.console_payload_exts.contains("rvz")
                    || survey.console_payload_exts.contains("wbfs")
                    || survey.console_payload_exts.contains("gcm")
                    || survey.console_payload_exts.contains("gcz")
                    || survey.console_payload_exts.contains("iso")
            }
            "pcsx2" | "ppsspp" | "duckstation" | "xemu" => {
                survey.console_payload_exts.contains("chd")
                    || survey.console_payload_exts.contains("cso")
                    || survey.console_payload_exts.contains("pbp")
                    || survey.console_payload_exts.contains("xiso")
                    || survey.console_payload_exts.contains("iso")
            }
            _ => false,
        };
        if has_payload {
            is_emulator_bundle = true;
            set_engine(emu_label, 90, &format!("engine:emulator_bundled_{emu_tag}"));
        } else {
            has_bare_emulator = true;
        }
    }

    // AGS
    if survey.all_file_names_lower.contains("acsetup.cfg")
        && (survey.non_chromium_extensions_lower.contains("ags")
            || survey.all_file_names_lower.contains("ac2game.dta"))
    {
        set_engine("Adventure Game Studio", 80, "engine:ags");
    }

    // Wolf RPG
    if survey.all_file_names_lower.contains("data.wolf") {
        set_engine("WOLF RPG Editor", 80, "engine:wolf_rpg");
    }

    // KiriKiri
    if survey.non_chromium_extensions_lower.contains("xp3") {
        set_engine("KiriKiri", 80, "engine:kirikiri");
    }

    // DOSBox / ScummVM bundled retro game
    let is_dosbox_game = dosbox_conf_looks_bundled_game(&survey);
    let is_scummvm_game = survey.all_file_names_lower.contains("scummvm.exe")
        && !survey.scummvm_ini_paths.is_empty()
        && (survey.all_file_names_lower.len() >= 6 || !survey.root_dirs_lower.is_empty());
    if is_dosbox_game {
        set_engine("DOSBox Bundled", 80, "engine:dosbox_bundled");
    } else if is_scummvm_game {
        set_engine("ScummVM Bundled", 80, "engine:scummvm_bundled");
    }

    // CryEngine / Source / Creation / RE / Frostbite / REDengine / RAGE / Anvil / idTech
    if has_any_file(&survey, &["crysystem.dll", "cryrender*.dll"]) {
        set_engine("CryEngine", 85, "engine:cryengine");
    } else if survey.all_file_names_lower.contains("tier0.dll")
        && survey.all_file_names_lower.contains("vstdlib.dll")
        && (survey.non_chromium_extensions_lower.contains("vpk")
            || survey.non_chromium_extensions_lower.contains("bsp"))
    {
        set_engine("Source Engine", 85, "engine:source");
    } else if survey.non_chromium_extensions_lower.contains("esm")
        && (survey.non_chromium_extensions_lower.contains("bsa")
            || survey.non_chromium_extensions_lower.contains("ba2"))
    {
        set_engine("Creation Engine", 85, "engine:creation");
    } else if survey.all_file_names_lower.contains("re_chunk_000.pak") {
        set_engine("RE Engine", 85, "engine:re_engine");
    } else if survey.non_chromium_extensions_lower.contains("cas")
        && survey.non_chromium_extensions_lower.contains("toc")
    {
        set_engine("Frostbite", 85, "engine:frostbite");
    } else if survey.non_chromium_extensions_lower.contains("rpf") {
        set_engine("RAGE", 85, "engine:rage");
    } else if survey.non_chromium_extensions_lower.contains("forge") {
        set_engine("Anvil", 85, "engine:anvil");
    } else if survey.non_chromium_extensions_lower.contains("archive")
        && (survey.all_rel_dirs_lower.contains("bin/x64")
            || survey.all_rel_dirs_lower.contains("bin"))
    {
        set_engine("REDengine", 85, "engine:redengine");
    } else if survey.non_chromium_extensions_lower.contains("wad")
        || survey.non_chromium_extensions_lower.contains("pk3")
        || survey.non_chromium_extensions_lower.contains("pk4")
    {
        set_engine("idTech / WAD", 85, "engine:idtech");
    }

    // GOG Offline metadata
    if survey.gog_info_path.is_some() || has_any_file(&survey, &["goggame-*.dll"]) {
        cat1 = cat1.max(90);
        signals.push("fingerprint:gog_offline".to_owned());
    }

    // Standalone Game SDK DLLs (+45)
    if has_any_file(
        &survey,
        &[
            "steam_api.dll",
            "steam_api64.dll",
            "galaxy.dll",
            "galaxy64.dll",
            "eossdk-win64-shipping.dll",
            "eossdk-win32-shipping.dll",
            "discord_game_sdk.dll",
            "uplay_r1_loader*.dll",
            "uplay_r2_loader*.dll",
            "steam_emu.ini",
            "steam_appid.txt",
        ],
    ) {
        cat1 = (cat1 + 45).min(95);
        signals.push("fingerprint:game_sdk_dll".to_owned());
    }
    cat1 = cat1.min(95);
    if has_bare_emulator && cat1 == 0 {
        // Reject bare standalone emulators without an accompanying game payload.
        return None;
    }

    // Category 2: Game Middleware DLLs (cap +65), deduplicated per family.
    // DirectX helper DLLs (`d3dx9_*`, `xinput*`, `xaudio2_*`) are scored as Tier 3 (+10)
    // so media players or system redist folders cannot clear the game anchor gate alone.
    let tier1_families: [(&str, &[&str]); 17] = [
        ("fmod", &["fmod*.dll"]),
        ("wwise", &["aksoundengine*.dll"]),
        ("miles", &["mss32.dll", "mss64.dll"]),
        ("criware", &["cri_ware_*.dll"]),
        ("xact", &["xactengine*.dll"]),
        ("bink", &["binkw32.dll", "binkw64.dll", "bink2w32.dll", "bink2w64.dll", "smackw32.dll"]),
        ("physx", &["physx*.dll", "pxfoundation*.dll", "apexframework*.dll", "nvcloth*.dll"]),
        ("havok", &["havok*.dll"]),
        ("granny", &["granny2.dll"]),
        ("speedtree", &["speedtree*.dll"]),
        ("scaleform", &["scaleform*.dll"]),
        ("upscaler", &["nvngx_dlss*.dll", "libxess.dll", "amd_fidelityfx_*.dll", "ffx_fsr*.dll", "sl.interposer.dll"]),
        ("nvidiagameworks", &["gfsdk_*.dll"]),
        ("oodle", &["oo2core_*.dll", "dstorage.dll", "dstoragecore.dll"]),
        ("vortice", &["vortice.direct3d*.dll"]),
        ("veldrid", &["veldrid.dll"]),
        ("silk_net", &["silk.net.opengl.dll", "silk.net.vulkan.dll", "silk.net.sdl.dll"]),
    ];
    let tier2_families: [(&str, &[&str]); 12] = [
        ("sdl", &["sdl.dll", "sdl2.dll", "sdl3.dll", "sdl2_mixer.dll", "sdl2_image.dll", "sdl2_ttf.dll", "sdl2-cs.dll"]),
        ("sfml", &["sfml-graphics*.dll", "sfml-audio*.dll", "sfml.graphics.dll"]),
        ("allegro", &["allegro*.dll"]),
        ("openal", &["openal32.dll", "soft_oal.dll", "wrap_oal.dll"]),
        ("lwjgl", &["lwjgl*.dll"]),
        ("glfw", &["glfw3.dll"]),
        ("bass", &["bass.dll"]),
        ("sharpdx", &["sharpdx.direct3d*.dll", "sharpdx.xinput.dll", "sharpdx.xaudio2.dll"]),
        ("opentk", &["opentk*.dll"]),
        ("steamworks_net", &["steamworks.net.dll", "facepunch.steamworks*.dll"]),
        ("gdx", &["gdx*.dll"]),
        ("jinput", &["jinput*.dll"]),
    ];
    let tier3_dx_families: [(&str, &[&str]); 5] = [
        ("d3dx", &["d3dx9_*.dll", "d3dx10_*.dll", "d3dx11_*.dll"]),
        ("xinput", &["xinput1_*.dll", "xinput9_1_0.dll"]),
        ("xaudio", &["xaudio2_*.dll", "x3daudio*.dll"]),
        ("amd_ags", &["amd_ags_x64.dll"]),
        ("nvapi", &["nvapi64.dll"]),
    ];

    let mut cat2 = 0i32;
    let mut mw_families = BTreeSet::new();
    for fname in &survey.all_file_names_lower {
        if let Some((fam, _)) = tier1_families
            .iter()
            .find(|(_, pats)| pats.iter().any(|p| matches_pattern(fname, p)))
        {
            if mw_families.insert(*fam) {
                cat2 += 35;
                signals.push(format!("middleware:{fname}"));
            }
        } else if let Some((fam, _)) = tier2_families
            .iter()
            .find(|(_, pats)| pats.iter().any(|p| matches_pattern(fname, p)))
        {
            if mw_families.insert(*fam) {
                cat2 += 20;
                signals.push(format!("middleware:{fname}"));
            }
        } else if let Some((fam, _)) = tier3_dx_families
            .iter()
            .find(|(_, pats)| pats.iter().any(|p| matches_pattern(fname, p)))
        {
            if mw_families.insert(*fam) {
                cat2 += 10;
                signals.push(format!("middleware_dx:{fname}"));
            }
        }
        if cat2 >= 65 {
            break;
        }
    }
    cat2 = cat2.min(65);

    if survey.candidate_exes.is_empty() && cat1 < 75 {
        return None;
    }

    // Choose best primary executable and compute Category 3 (PE Binary Imports & Subsystem)
    let suppress_graphics = survey.has_chromium_runtime && !survey.has_html5_game_marker;
    let has_dosbox_or_engine = is_dosbox_game || is_scummvm_game || cat1 >= 45;

    let mut best_exe_idx: Option<usize> = None;
    let mut best_exe_score = i32::MIN;
    let mut best_exe_signals = Vec::new();
    let mut best_pe_score = 0i32;
    let mut best_winmm_gfx_combo = false;

    for (idx, exe) in survey.candidate_exes.iter().enumerate() {
        let mut local_sigs = Vec::new();
        let (pe_pts, winmm_combo) = if let Some(pe) = exe.pe.as_ref() {
            let (mut s, winmm_c) =
                score_pe_imports(pe, suppress_graphics, has_dosbox_or_engine, &mut local_sigs);
            if cat1 == 0 && is_non_game_vendor_pe(pe) {
                s -= 80;
                local_sigs.push("pe:non_game_vendor_penalty".to_owned());
            }
            (s, winmm_c)
        } else {
            (0, false)
        };

        let mut rank = pe_pts * 10;
        if gog_primary_rel_lower
            .as_ref()
            .is_some_and(|g| g == &exe.rel_path.to_ascii_lowercase())
        {
            rank += 5000;
        }
        if exe.file_name_lower.ends_with("-win64-shipping.exe")
            || exe.file_name_lower.ends_with("-win32-shipping.exe")
        {
            rank += 1000;
        }
        if survey
            .unity_data_dirs_lower
            .contains(&format!("{}_data", exe.stem_lower))
        {
            rank += 800;
        }
        if !dir_name_lower.is_empty()
            && (exe.stem_lower == dir_name_lower
                || dir_name_lower.contains(&exe.stem_lower)
                || exe.stem_lower.contains(&dir_name_lower))
        {
            rank += 300;
        }
        if exe.is_root_level {
            rank += 100;
        }
        if exe.file_name_lower.contains("launcher") {
            rank -= 120;
        }

        if rank > best_exe_score {
            best_exe_score = rank;
            best_exe_idx = Some(idx);
            best_pe_score = pe_pts;
            best_exe_signals = local_sigs;
            best_winmm_gfx_combo = winmm_combo;
        }
    }

    // Also reject when the chosen executable belongs to a known non-game vendor or runtime overlay/service
    // even if Unreal/Engine directories happened to be bundled (e.g. Epic Online Services Overlay).
    let chosen_pe = best_exe_idx.and_then(|idx| survey.candidate_exes[idx].pe.as_ref());
    if chosen_pe.is_some_and(is_non_game_vendor_pe) {
        return None;
    }

    let mut cat3 = best_pe_score.clamp(-80, 55);
    signals.extend(best_exe_signals);

    // Category 4: Game Asset / Archive / Payload Structure (cap +40)
    let distinctive_asset_exts: HashSet<&'static str> = [
        "pak", "pck", "vpk", "bsa", "ba2", "esm", "esp", "rpf", "forge", "upk", "uasset", "umap",
        "ucas", "utoc", "assets", "unity3d", "wad", "pk3", "pk4", "big", "bf", "cpk", "bnk",
        "wem", "fsb", "bank", "xnb", "rpa", "rpyc", "rgssad", "rgss2a", "rgss3a", "xp3", "bik",
        "bk2", "usm", "dds", "bsp", "mdl", "nif", "gr2", "cas", "mpq", "sga", "vpp_pc", "pbo",
        "scs", "hpk", "ags", "wolf", "love", "lmu", "ldb", "lmt", "swf", "bar", "mix", "grp",
        "hog", "gob", "tre", "crf", "pod", "vol", "dz", "fbrb", "str2_pc",
    ]
    .into_iter()
    .collect();

    let mut cat4 = 0i32;
    let has_asset_archives = survey
        .non_chromium_extensions_lower
        .iter()
        .any(|ext| distinctive_asset_exts.contains(ext.as_str()));
    if has_asset_archives {
        cat4 += 25;
        signals.push("assets:game_archive_formats".to_owned());
    }

    if best_winmm_gfx_combo && cat4 >= 15 {
        cat3 = (cat3 + 10).min(55);
        signals.push("pe:gui_gfx_winmm_combo".to_owned());
    }

    if (cat1 > 0 || cat2 > 0 || cat3 > 0) && asset_dir_count >= 2 {
        cat4 += 10;
        signals.push("assets:classic_asset_subdirs".to_owned());
    }

    // Minimum Anchor Gate (before size check to avoid unnecessary size walks on clear non-games)
    let preliminary_max_cat4 = (cat4 + 10).min(40);
    let max_possible_score = cat1 + cat2 + cat3 + preliminary_max_cat4;
    let anchor_ok = cat1 >= 45 || cat2 >= 20 || (cat3 >= 35 && cat4 >= 15) || cat3 >= 45;
    if max_possible_score < min_score || !anchor_ok {
        return None;
    }

    let min_size = if cat1 == 0 && cat2 == 0 {
        if cat3 >= 45 {
            MIN_GAME_BYTES_STRONG_PE
        } else {
            MIN_GAME_BYTES_GENERIC
        }
    } else {
        MIN_GAME_BYTES_WITH_FINGERPRINT
    };
    if !check_minimum_dir_bytes(dir, survey.observed_bytes, min_size) {
        return None;
    }

    if (cat1 > 0 || cat2 > 0 || cat3 > 0) && check_minimum_dir_bytes(dir, survey.observed_bytes, 5 * 1024 * 1024) {
        cat4 += 10;
        signals.push("assets:payload_ge_5mib".to_owned());
    }
    cat4 = cat4.min(40);

    let total_score = cat1 + cat2 + cat3 + cat4;
    if total_score < min_score {
        return None;
    }

    let executable_rel_path = if let Some(idx) = best_exe_idx {
        survey.candidate_exes[idx].rel_path.clone()
    } else if survey.has_java_versioned_layout {
        survey
            .java_version_launch_rel
            .clone()
            .unwrap_or_else(|| "versions".to_owned())
    } else if has_java_jar_game {
        if let Some(script) = survey.script_launchers.first() {
            script.clone()
        } else {
            survey
                .jar_paths
                .iter()
                .max_by_key(|p| {
                    let name_match = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| s.eq_ignore_ascii_case(&dir_name_lower));
                    let len = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                    (name_match, len)
                })
                .and_then(|p| p.strip_prefix(dir).ok())
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|| "game.jar".to_owned())
        }
    } else if survey.has_index_html {
        "index.html".to_owned()
    } else {
        "META-INF/AIR/application.xml".to_owned()
    };

    let emulator_title_override = if is_emulator_bundle {
        if is_emulator_dir_name(&dir_name_lower) {
            dir.parent()
                .filter(|p| !is_protected_container_dir(p))
                .and_then(|p| p.file_name().and_then(|n| n.to_str()))
                .filter(|name| {
                    let l = name.to_ascii_lowercase();
                    l != "emulators" && l != "emulator" && l != "emu"
                })
                .map(clean_directory_title_segment)
                .or_else(|| {
                    survey
                        .emulator_payload_subdir
                        .as_deref()
                        .map(clean_directory_title_segment)
                })
        } else {
            None
        }
    } else {
        None
    };

    let title = emulator_title_override
        .or_else(|| gog_meta.as_ref().and_then(|m| m.0.clone()))
        .or_else(|| {
            survey
                .rpg_system_json_path
                .as_deref()
                .and_then(read_rpg_maker_title)
        })
        .or_else(|| {
            if is_emulator_bundle {
                None
            } else {
                chosen_pe
                    .and_then(|p| p.product_name.as_ref())
                    .filter(|n| !is_generic_pe_product_name(n))
                    .cloned()
            }
        })
        .unwrap_or_else(|| clean_directory_title(dir));

    let build_version = gog_meta
        .as_ref()
        .and_then(|m| m.1.clone())
        .or_else(|| {
            chosen_pe
                .and_then(|p| p.file_version.clone())
                .filter(|v| !v.is_empty())
        })
        .unwrap_or_else(|| "1.0".to_owned());

    let confidence = if total_score >= 85 {
        DiscoveryConfidence::High
    } else {
        DiscoveryConfidence::Medium
    };

    Some(ClassificationResult {
        install_path: dir.to_path_buf(),
        title,
        build_version,
        executable_rel_path,
        score: total_score,
        confidence,
        detected_engine,
        signals,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stores::discovery::pe::tests::build_synthetic_pe;
    use tempfile::tempdir;

    #[test]
    fn disqualifies_directory_containing_egstore_metadata() {
        let tmp = tempdir().unwrap();
        let game_dir = tmp.path().join("EpicManagedGame");
        fs::create_dir_all(game_dir.join(".egstore")).unwrap();
        let mut pe = build_synthetic_pe(true, 2, &["d3d11.dll"], false);
        pe.resize(300 * 1024, 0);
        fs::write(game_dir.join("Game.exe"), &pe).unwrap();
        fs::write(game_dir.join("UnityPlayer.dll"), b"MZ").unwrap();

        assert!(classify_directory(&game_dir, 60).is_none());
    }
}
