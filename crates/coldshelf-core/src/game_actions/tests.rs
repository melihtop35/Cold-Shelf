use super::*;
use std::fs;
use tempfile::tempdir;

fn dummy_executable_file(path: &Path) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, b"binary-placeholder").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms).unwrap();
    }
}

fn exe_name(stem: &str) -> String {
    if cfg!(windows) {
        format!("{stem}.exe")
    } else {
        stem.to_owned()
    }
}

fn base_action(exe: &Path) -> GameLaunchAction {
    GameLaunchAction {
        id: "dx12-mode".to_owned(),
        game_key: "steam:42".to_owned(),
        label: "Launch DirectX 12".to_owned(),
        executable_path: exe.to_path_buf(),
        args: vec![
            "-dx12".to_owned(),
            "--profile=C:\\Games\\My Mod;Profile & Test | $(echo nope)".to_owned(),
            "{install_dir}/mods/pack".to_owned(),
        ],
        working_dir: None,
        sort_order: 1,
    }
}

#[test]
fn resolve_and_build_command_preserves_exact_argv_and_install_dir_placeholder() {
    let dir = tempdir().unwrap();
    let install_dir = dir.path().join("My Game (GOTY)");
    let mod_dir = install_dir.join("mod_bin");
    fs::create_dir_all(&mod_dir).unwrap();
    let exe_rel = PathBuf::from("bin").join(exe_name("game"));
    dummy_executable_file(&install_dir.join(&exe_rel));

    let mut action = base_action(&exe_rel);
    action.working_dir = Some(PathBuf::from("mod_bin"));

    let resolved = resolve_game_launch_action(&action, Some(&install_dir)).unwrap();
    let canonical_install = fs::canonicalize(&install_dir).unwrap();
    assert_eq!(resolved.working_dir, fs::canonicalize(&mod_dir).unwrap());
    assert_eq!(
        resolved.args,
        vec![
            "-dx12".to_owned(),
            "--profile=C:\\Games\\My Mod;Profile & Test | $(echo nope)".to_owned(),
            format!("{}/mods/pack", canonical_install.display()),
        ]
    );

    let cmd = build_game_action_command(&resolved);
    assert_eq!(cmd.get_program(), resolved.executable.as_os_str());
    let argv: Vec<String> = cmd
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert_eq!(argv, resolved.args);
    assert_eq!(
        cmd.get_current_dir(),
        Some(resolved.working_dir.as_path())
    );
}

#[test]
fn rejects_invalid_actions_traversal_control_chars_and_missing_paths() {
    let dir = tempdir().unwrap();
    let install_dir = dir.path().join("game");
    fs::create_dir_all(&install_dir).unwrap();
    let exe_abs = install_dir.join(exe_name("game"));
    dummy_executable_file(&exe_abs);

    // Relative executable traversal
    let mut bad_rel = base_action(Path::new("../outside.exe"));
    assert!(validate_game_launch_action(&bad_rel).is_err());

    // Relative working directory traversal
    bad_rel.executable_path = PathBuf::from(exe_name("game"));
    bad_rel.working_dir = Some(PathBuf::from("../outside"));
    assert!(validate_game_launch_action(&bad_rel).is_err());

    // Control character in args
    let mut bad_ctrl = base_action(&exe_abs);
    bad_ctrl.args = vec!["--flag\nwhoami".to_owned()];
    assert!(validate_game_launch_action(&bad_ctrl).is_err());

    // Too many args
    let mut too_many = base_action(&exe_abs);
    too_many.args = vec!["-x".to_owned(); MAX_ACTION_ARGS + 1];
    assert!(validate_game_launch_action(&too_many).is_err());

    // Relative executable without install dir
    let rel_only = base_action(Path::new(&exe_name("game")));
    assert!(resolve_game_launch_action(&rel_only, None).is_err());

    // Missing executable file on disk
    let missing_exe = base_action(&install_dir.join(exe_name("missing")));
    assert!(resolve_game_launch_action(&missing_exe, Some(&install_dir)).is_err());

    // Missing working directory
    let mut missing_wd = base_action(&exe_abs);
    missing_wd.working_dir = Some(install_dir.join("does-not-exist"));
    assert!(resolve_game_launch_action(&missing_wd, Some(&install_dir)).is_err());

    // Working directory pointing to a file instead of a directory
    let mut file_wd = base_action(&exe_abs);
    file_wd.working_dir = Some(exe_abs.clone());
    assert!(resolve_game_launch_action(&file_wd, Some(&install_dir)).is_err());

    // Missing {install_dir} when no install path is available
    let abs_without_install = base_action(&exe_abs);
    assert!(resolve_game_launch_action(&abs_without_install, None).is_err());
}

#[cfg(target_os = "windows")]
#[test]
fn windows_rejects_shell_script_extensions_and_spawn_reports_failure() {
    let dir = tempdir().unwrap();
    let bat_path = dir.path().join("launch.bat");
    fs::write(&bat_path, b"@echo off\r\n").unwrap();
    let bat_action = GameLaunchAction {
        id: "bat-test".to_owned(),
        game_key: "manual:1".to_owned(),
        label: "Batch Test".to_owned(),
        executable_path: bat_path,
        args: vec![],
        working_dir: None,
        sort_order: 0,
    };
    assert!(resolve_game_launch_action(&bat_action, Some(dir.path())).is_err());

    // Non-PE .exe triggers real Windows CreateProcess spawn failure
    let fake_exe = dir.path().join("broken.exe");
    fs::write(&fake_exe, b"not-a-valid-pe").unwrap();
    let resolved = resolve_game_launch_action(
        &GameLaunchAction {
            id: "broken-exe".to_owned(),
            game_key: "manual:1".to_owned(),
            label: "Broken Exe".to_owned(),
            executable_path: fake_exe,
            args: vec!["--flag with spaces".to_owned()],
            working_dir: None,
            sort_order: 0,
        },
        Some(dir.path()),
    )
    .unwrap();
    let spawn_err = spawn_game_launch_action(&resolved).unwrap_err();
    assert!(spawn_err.to_string().contains("Broken Exe"));
}

#[cfg(unix)]
#[test]
fn unix_executes_real_binary_with_metacharacter_args_and_rejects_non_executable() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempdir().unwrap();
    let install_dir = dir.path().join("Game Root");
    let custom_wd = install_dir.join("work dir");
    fs::create_dir_all(&custom_wd).unwrap();

    // Non-executable file must be rejected.
    let non_exec = install_dir.join("data_only");
    fs::write(&non_exec, b"#!/bin/sh\necho hi\n").unwrap();
    fs::set_permissions(&non_exec, fs::Permissions::from_mode(0o644)).unwrap();
    let non_exec_action = GameLaunchAction {
        id: "non-exec".to_owned(),
        game_key: "manual:1".to_owned(),
        label: "Non Exec".to_owned(),
        executable_path: non_exec,
        args: vec![],
        working_dir: None,
        sort_order: 0,
    };
    assert!(resolve_game_launch_action(&non_exec_action, Some(&install_dir)).is_err());

    // Real executable script that writes cwd, arg count, and verbatim args into a marker file.
    let output_file = dir.path().join("captured_args.txt");
    let poisoned_marker = dir.path().join("shell_injected.txt");
    let script_path = install_dir.join("runner");
    let script = format!(
        "#!/bin/sh\n{{\n  pwd\n  printf '%s\\n' \"$#\"\n  for a in \"$@\"; do\n    printf 'ARG:%s\\n' \"$a\"\n  done\n}} > '{}'\n",
        output_file.display()
    );
    fs::write(&script_path, script).unwrap();
    fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755)).unwrap();

    let metachar_arg = format!(
        "hello world; touch '{}' && echo $HOME $(uname) | cat \"quoted\"",
        poisoned_marker.display()
    );
    let action = GameLaunchAction {
        id: "safe-run".to_owned(),
        game_key: "manual:1".to_owned(),
        label: "Safe Run".to_owned(),
        executable_path: PathBuf::from("runner"),
        args: vec![
            "--spaced value".to_owned(),
            metachar_arg.clone(),
            "{install_dir}/mods".to_owned(),
        ],
        working_dir: Some(PathBuf::from("work dir")),
        sort_order: 0,
    };

    let resolved = resolve_game_launch_action(&action, Some(&install_dir)).unwrap();
    let launched = spawn_game_launch_action(&resolved).unwrap();
    assert!(launched.pid > 0);

    // Wait briefly for the spawned script process to finish writing its output file.
    for _ in 0..50 {
        if output_file.exists() {
            let content = fs::read_to_string(&output_file).unwrap_or_default();
            if content.lines().count() >= 5 {
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    assert!(!poisoned_marker.exists(), "shell metacharacters must never execute");
    let captured = fs::read_to_string(&output_file).unwrap();
    let lines: Vec<&str> = captured.lines().collect();
    assert_eq!(lines[0], fs::canonicalize(&custom_wd).unwrap().to_string_lossy());
    assert_eq!(lines[1], "3");
    assert_eq!(lines[2], "ARG:--spaced value");
    assert_eq!(lines[3], format!("ARG:{metachar_arg}"));
    assert_eq!(
        lines[4],
        format!("ARG:{}/mods", fs::canonicalize(&install_dir).unwrap().display())
    );
}
