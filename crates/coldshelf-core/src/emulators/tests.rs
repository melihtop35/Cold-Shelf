use super::*;
use crate::model::{Platform, StoreKind};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::tempdir;

fn write_dummy_emulator_exe(path: &Path) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, b"MZ-dummy-emulator").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms).unwrap();
    }
}

fn write_dummy_core(dir: &Path, stem: &str) -> PathBuf {
    let ext = if cfg!(target_os = "windows") {
        "dll"
    } else if cfg!(target_os = "macos") {
        "dylib"
    } else {
        "so"
    };
    let path = dir.join(format!("{stem}.{ext}"));
    fs::create_dir_all(dir).unwrap();
    fs::write(&path, b"CORE-DUMMY").unwrap();
    path
}

fn make_profile(id: &str, preset_id: EmulatorPresetId, exe: PathBuf, rom_folders: Vec<PathBuf>) -> EmulatorProfile {
    let preset = emulator_preset(preset_id);
    EmulatorProfile {
        id: id.to_owned(),
        name: preset.name.clone(),
        preset: preset_id,
        platform_label: preset.default_platform_label,
        executable_path: exe,
        core_path: None,
        working_dir: None,
        rom_folders,
        file_extensions: preset.default_extensions,
        launch_args: preset.default_args,
        recursive_scan: true,
        enabled: true,
    }
}

#[test]
fn all_presets_have_valid_defaults_and_xenia_is_windows_only() {
    let presets = list_emulator_presets();
    assert_eq!(presets.len(), 10);
    for preset in &presets {
        assert!(
            preset.default_args.iter().any(|a| a.contains("{rom}")),
            "preset {:?} missing {{rom}} placeholder",
            preset.id
        );
        assert!(!preset.default_extensions.is_empty());
        assert!(!preset.supported_host_platforms.is_empty());
    }
    let xenia = emulator_preset(EmulatorPresetId::Xenia);
    assert_eq!(xenia.supported_host_platforms, vec![Platform::Windows]);
    assert!(EmulatorPresetId::Xenia.supports_platform(Platform::Windows));
    assert!(!EmulatorPresetId::Xenia.supports_platform(Platform::Linux));
    assert!(EmulatorPresetId::Retroarch.requires_core());
    assert!(emulator_preset(EmulatorPresetId::Pcsx2).requires_user_firmware);
}

#[test]
fn profile_validation_rejects_invalid_ids_missing_rom_placeholder_and_retroarch_without_core() {
    let tmp = tempdir().unwrap();
    let exe = tmp.path().join(if cfg!(windows) { "dolphin.exe" } else { "dolphin" });
    write_dummy_emulator_exe(&exe);

    let mut bad_id = make_profile("bad id!", EmulatorPresetId::Dolphin, exe.clone(), vec![]);
    assert!(bad_id.validate().is_err());

    bad_id.id = "dolphin-1".to_owned();
    bad_id.launch_args = vec!["-b".to_owned()];
    assert!(bad_id.validate().is_err());

    let mut retro = make_profile("retro-1", EmulatorPresetId::Retroarch, exe.clone(), vec![]);
    assert!(retro.validate().is_err());
    retro.core_path = Some(write_dummy_core(tmp.path(), "snes9x_libretro"));
    assert!(retro.validate().is_ok());

    let dup = vec![retro.clone(), retro];
    assert!(validate_emulator_profiles(&dup).is_err());
}

#[test]
fn clean_rom_title_strips_region_and_dump_tags_preserving_disc_info() {
    assert_eq!(
        clean_rom_title("Metroid_Prime (USA) (Rev 2) [!]"),
        "Metroid Prime"
    );
    assert_eq!(
        clean_rom_title("Final Fantasy VII (USA) (Disc 1)"),
        "Final Fantasy VII (USA) (Disc 1)"
    );
    assert_eq!(
        clean_rom_title("Silent Hill (Europe) (En,Fr,De,Es,It)"),
        "Silent Hill"
    );
}

#[test]
fn scans_roms_respecting_recursion_skips_bios_and_dedups_m3u_and_cue_bin() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let roms = root.join("roms");
    fs::create_dir_all(roms.join("Action")).unwrap();
    fs::create_dir_all(roms.join("bios")).unwrap();
    fs::create_dir_all(roms.join("shader_cache")).unwrap();
    fs::create_dir_all(roms.join("MultiDisc")).unwrap();
    fs::create_dir_all(roms.join("CueGame")).unwrap();

    // Single-file ROM in root and nested subdir
    fs::write(roms.join("Gran Turismo 4 (USA).chd"), vec![1u8; 1024]).unwrap();
    fs::write(roms.join("Action/Shadow of the Colossus (Europe).iso"), vec![2u8; 2048]).unwrap();

    // Support directories that must be skipped
    fs::write(roms.join("bios/scph1001.bin"), vec![3u8; 512]).unwrap();
    fs::write(roms.join("shader_cache/temp.bin"), vec![4u8; 512]).unwrap();

    // Multi-disc M3U playlist suppressing individual discs
    fs::write(roms.join("MultiDisc/Metal Gear (Disc 1).chd"), vec![5u8; 300]).unwrap();
    fs::write(roms.join("MultiDisc/Metal Gear (Disc 2).chd"), vec![6u8; 400]).unwrap();
    fs::write(
        roms.join("MultiDisc/Metal Gear Solid.m3u"),
        "Metal Gear (Disc 1).chd\nMetal Gear (Disc 2).chd\n",
    )
    .unwrap();

    // CUE + BIN suppressing track .bin
    fs::write(roms.join("CueGame/Ridge Racer.bin"), vec![7u8; 1500]).unwrap();
    fs::write(
        roms.join("CueGame/Ridge Racer.cue"),
        "FILE \"Ridge Racer.bin\" BINARY\n  TRACK 01 MODE2/2352\n",
    )
    .unwrap();

    let exe = root.join(if cfg!(windows) { "duckstation.exe" } else { "duckstation" });
    write_dummy_emulator_exe(&exe);

    let mut profile = make_profile(
        "ps1-main",
        EmulatorPresetId::Duckstation,
        exe,
        vec![roms.clone()],
    );
    profile.file_extensions = vec![
        "chd".to_owned(),
        "iso".to_owned(),
        "bin".to_owned(),
        "cue".to_owned(),
        "m3u".to_owned(),
    ];

    let hits = scan_emulator_profile(&profile);
    let titles: Vec<&str> = hits.iter().map(|h| h.entry.title.as_str()).collect();
    assert_eq!(
        titles,
        vec![
            "Gran Turismo 4",
            "Metal Gear Solid",
            "Ridge Racer",
            "Shadow of the Colossus"
        ]
    );
    let mgs = hits.iter().find(|h| h.entry.title == "Metal Gear Solid").unwrap();
    assert!(mgs.entry.size_bytes >= 700);
    assert!(mgs.info.is_single_file_rom);
    assert!(!mgs.entry.is_archivable());
    assert_eq!(mgs.entry.store, StoreKind::Manual);
    assert!(mgs.entry.store_app_id.starts_with("emu-ps1-main-"));

    // Non-recursive mode skips nested Action/MultiDisc/CueGame folders
    profile.recursive_scan = false;
    let flat_hits = scan_emulator_profile(&profile);
    assert_eq!(flat_hits.len(), 1);
    assert_eq!(flat_hits[0].entry.title, "Gran Turismo 4");
}

#[test]
fn scans_folder_based_rpcs3_cemu_and_xenia_games_and_skips_bundled_emulator_dirs() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();

    // RPCS3 folder game
    let ps3_dir = root.join("ps3_roms").join("Demon Souls");
    fs::create_dir_all(ps3_dir.join("PS3_GAME/USRDIR")).unwrap();
    fs::write(ps3_dir.join("PS3_GAME/USRDIR/EBOOT.BIN"), b"SCE\0payload").unwrap();

    // Cemu folder game
    let wiiu_dir = root.join("wiiu_roms").join("BotW");
    fs::create_dir_all(wiiu_dir.join("code")).unwrap();
    fs::create_dir_all(wiiu_dir.join("content")).unwrap();
    fs::write(wiiu_dir.join("code/U-King.rpx"), b"RPX-DATA").unwrap();

    // Xenia folder game + bundled-emulator subdir that must be left to discovery::classifier
    let x360_dir = root.join("x360_roms").join("Lost Odyssey");
    fs::create_dir_all(&x360_dir).unwrap();
    fs::write(x360_dir.join("default.xex"), b"XEX2data").unwrap();

    let bundled_dir = root.join("x360_roms").join("BundledGame");
    fs::create_dir_all(&bundled_dir).unwrap();
    fs::write(bundled_dir.join("xenia_canary.exe"), b"MZ").unwrap();
    fs::write(bundled_dir.join("default.xex"), b"XEX2data").unwrap();

    let exe = root.join(if cfg!(windows) { "emu.exe" } else { "emu" });
    write_dummy_emulator_exe(&exe);

    let rpcs3 = make_profile("rpcs3", EmulatorPresetId::Rpcs3, exe.clone(), vec![root.join("ps3_roms")]);
    let rpcs3_hits = scan_emulator_profile(&rpcs3);
    assert_eq!(rpcs3_hits.len(), 1);
    assert_eq!(rpcs3_hits[0].entry.title, "Demon Souls");
    assert!(!rpcs3_hits[0].info.is_single_file_rom);
    assert_eq!(
        rpcs3_hits[0].entry.executable_rel_path.as_deref(),
        Some("PS3_GAME/USRDIR/EBOOT.BIN")
    );

    let cemu = make_profile("cemu", EmulatorPresetId::Cemu, exe.clone(), vec![root.join("wiiu_roms")]);
    let cemu_hits = scan_emulator_profile(&cemu);
    assert_eq!(cemu_hits.len(), 1);
    assert_eq!(cemu_hits[0].entry.title, "BotW");
    assert_eq!(cemu_hits[0].entry.executable_rel_path.as_deref(), Some("code/U-King.rpx"));

    let xenia = make_profile("xenia", EmulatorPresetId::Xenia, exe, vec![root.join("x360_roms")]);
    let xenia_hits = scan_emulator_profile(&xenia);
    assert_eq!(xenia_hits.len(), 1);
    assert_eq!(xenia_hits[0].entry.title, "Lost Odyssey");
}

#[test]
fn resolves_launch_args_for_presets_and_overrides_preserving_shell_metacharacters() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let emu_dir = root.join("emus");
    let exe_name = if cfg!(windows) { "retroarch.exe" } else { "retroarch" };
    let exe = emu_dir.join(exe_name);
    write_dummy_emulator_exe(&exe);
    let core = write_dummy_core(&emu_dir.join("cores"), "beetle_psx_hw_libretro");
    let alt_core = write_dummy_core(&emu_dir.join("cores"), "swanstation_libretro");
    let custom_wd = root.join("custom_wd");
    fs::create_dir_all(&custom_wd).unwrap();

    // ROM filename containing spaces and shell metacharacters
    let rom_dir = root.join("roms & tests");
    fs::create_dir_all(&rom_dir).unwrap();
    let rom = rom_dir.join("Game & Watch; $(echo hacked).chd");
    fs::write(&rom, b"ROM").unwrap();

    let mut retro = make_profile("retro-ps1", EmulatorPresetId::Retroarch, exe.clone(), vec![rom_dir]);
    retro.core_path = Some(core.clone());

    let resolved = resolve_emulator_launch(
        &[retro.clone()],
        "retro-ps1",
        &rom,
        None,
        Platform::current(),
    )
    .unwrap();
    assert_eq!(resolved.executable, exe);
    assert_eq!(resolved.working_dir, emu_dir);
    assert_eq!(
        resolved.args,
        vec![
            "-L".to_owned(),
            core.to_string_lossy().to_string(),
            rom.to_string_lossy().to_string(),
        ]
    );
    assert!(!resolved.uses_override);

    let cmd = build_emulator_command(&resolved);
    let argv: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().to_string())
        .collect();
    assert_eq!(argv, resolved.args);

    // Per-game override switches core, working dir, and args
    let override_cfg = EmulatorGameLaunchOverride {
        game_key: "manual:emu-retro-ps1-000000000000".to_owned(),
        profile_id: Some("retro-ps1".to_owned()),
        custom_args: Some(vec![
            "--fullscreen".to_owned(),
            "-L".to_owned(),
            "{core}".to_owned(),
            "{rom}".to_owned(),
        ]),
        core_path_override: Some(alt_core.clone()),
        working_dir_override: Some(custom_wd.clone()),
        rom_path_override: None,
    };
    let resolved_ov = resolve_emulator_launch(
        &[retro],
        "retro-ps1",
        &rom,
        Some(&override_cfg),
        Platform::current(),
    )
    .unwrap();
    assert!(resolved_ov.uses_override);
    assert_eq!(resolved_ov.working_dir, custom_wd);
    assert_eq!(
        resolved_ov.args,
        vec![
            "--fullscreen".to_owned(),
            "-L".to_owned(),
            alt_core.to_string_lossy().to_string(),
            rom.to_string_lossy().to_string(),
        ]
    );
}

#[test]
fn launch_resolution_blocks_xenia_on_linux_and_missing_files() {
    let tmp = tempdir().unwrap();
    let exe = tmp.path().join(if cfg!(windows) { "xenia.exe" } else { "xenia" });
    write_dummy_emulator_exe(&exe);
    let rom = tmp.path().join("halo.iso");
    fs::write(&rom, b"ISO").unwrap();

    let xenia = make_profile("xenia-1", EmulatorPresetId::Xenia, exe, vec![tmp.path().to_path_buf()]);
    let err = resolve_emulator_launch(
        std::slice::from_ref(&xenia),
        "xenia-1",
        &rom,
        None,
        Platform::Linux,
    )
    .unwrap_err();
    assert!(err.to_string().contains("not supported on Linux"));

    let ok = resolve_emulator_launch(&[xenia], "xenia-1", &rom, None, Platform::Windows);
    assert!(ok.is_ok());
}

#[test]
fn preview_emulator_profile_scan_reports_warnings_and_counts() {
    let tmp = tempdir().unwrap();
    let rom_dir = tmp.path().join("gc");
    fs::create_dir_all(&rom_dir).unwrap();
    fs::write(rom_dir.join("Wind Waker (USA).rvz"), b"RVZ").unwrap();

    let missing_exe = tmp.path().join(if cfg!(windows) { "missing.exe" } else { "missing" });
    let mut profile = make_profile(
        "dolphin-1",
        EmulatorPresetId::Dolphin,
        missing_exe,
        vec![rom_dir.clone(), tmp.path().join("nonexistent")],
    );
    profile.enabled = false;

    let preview = preview_emulator_profile_scan(&profile, Platform::current());
    assert!(!preview.executable_exists);
    assert_eq!(preview.discovered_count, 1);
    assert_eq!(preview.sample_titles, vec!["Wind Waker".to_owned()]);
    assert_eq!(preview.folder_statuses.len(), 2);
    assert!(preview.folder_statuses[0].exists);
    assert_eq!(preview.folder_statuses[0].discovered_count, 1);
    assert!(!preview.folder_statuses[1].exists);
    assert!(preview.warnings.len() >= 3);
}

#[cfg(unix)]
#[test]
fn unix_spawn_delivers_exact_literal_argv_without_shell_expansion() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempdir().unwrap();
    let out_file = tmp.path().join("argv.txt");
    let script = tmp.path().join("stub_emu.sh");
    fs::write(
        &script,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"{}\"\n",
            out_file.display()
        ),
    )
    .unwrap();
    let mut perms = fs::metadata(&script).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&script, perms).unwrap();

    let rom = tmp.path().join("Game & $(touch evil).iso");
    fs::write(&rom, b"ISO").unwrap();

    let mut profile = make_profile(
        "custom-sh",
        EmulatorPresetId::Custom,
        script,
        vec![tmp.path().to_path_buf()],
    );
    profile.launch_args = vec!["--flag".to_owned(), "{rom}".to_owned()];

    let resolved =
        resolve_emulator_launch(&[profile], "custom-sh", &rom, None, Platform::Linux).unwrap();
    let status = build_emulator_command(&resolved).status().unwrap();
    assert!(status.success());

    let logged = fs::read_to_string(&out_file).unwrap();
    let lines: Vec<&str> = logged.lines().collect();
    assert_eq!(lines, vec!["--flag", &rom.to_string_lossy()]);
}
