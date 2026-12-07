use std::path::PathBuf;

pub const STARTUP_ARGUMENT: &str = "--coldshelf-autostart";

pub fn should_start_hidden(
    tray_ready: bool,
    args: impl Iterator<Item = std::ffi::OsString>,
) -> bool {
    tray_ready && args.into_iter().any(|arg| arg == STARTUP_ARGUMENT)
}

fn executable_path() -> Result<PathBuf, String> {
    #[cfg(target_os = "linux")]
    if let Some(path) = std::env::var_os("APPIMAGE") {
        let path = PathBuf::from(path);
        if !path.is_absolute() || !path.is_file() {
            return Err("The AppImage path is not a valid installed application.".into());
        }
        return Ok(path);
    }
    std::env::current_exe().map_err(|error| format!("Cannot locate ColdShelf: {error}"))
}

#[cfg(target_os = "windows")]
fn command_line(path: &std::path::Path) -> Result<String, String> {
    let path = path
        .to_str()
        .ok_or("The ColdShelf executable path is not valid Unicode.")?;
    if path.contains('"') {
        return Err("The ColdShelf executable path contains an invalid quote.".into());
    }
    Ok(format!("\"{path}\" {STARTUP_ARGUMENT}"))
}

#[cfg(target_os = "windows")]
fn registry_key(write: bool, create: bool) -> Result<Option<winreg::RegKey>, String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    let root = winreg::RegKey::predef(HKEY_CURRENT_USER);
    let flags = KEY_READ | if write { KEY_WRITE } else { 0 };
    let path = r"Software\Microsoft\Windows\CurrentVersion\Run";
    match root.open_subkey_with_flags(path, flags) {
        Ok(key) => Ok(Some(key)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && create => root
            .create_subkey(path)
            .map(|(key, _)| Some(key))
            .map_err(|error| format!("Cannot create the Windows startup registry: {error}")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!(
            "Cannot access the Windows startup registry: {error}"
        )),
    }
}

#[cfg(target_os = "linux")]
fn desktop_path() -> Result<PathBuf, String> {
    dirs::config_dir()
        .map(|path| path.join("autostart").join("coldshelf.desktop"))
        .ok_or_else(|| "Cannot locate the autostart configuration directory.".into())
}

#[cfg(any(target_os = "linux", test))]
fn desktop_content(path: &std::path::Path) -> Result<String, String> {
    let path = path
        .to_str()
        .ok_or("The ColdShelf executable path is not valid Unicode.")?;
    if path.contains(['\n', '\r']) {
        return Err("The ColdShelf executable path contains a newline.".into());
    }
    let escaped = path
        .replace('\\', "\\\\\\\\")
        .replace('"', "\\\\\"")
        .replace('$', "\\\\$")
        .replace('`', "\\\\`")
        .replace('%', "%%");
    Ok(format!(
        "[Desktop Entry]\nType=Application\nName=ColdShelf\nExec=\"{escaped}\" {STARTUP_ARGUMENT}\nX-ColdShelf-Autostart=true\n"
    ))
}

#[cfg(target_os = "linux")]
fn linux_set(
    path: &std::path::Path,
    executable: &std::path::Path,
    enabled: bool,
) -> Result<(), String> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => {
            if !metadata.file_type().is_file() {
                return Err("The ColdShelf startup entry is not a regular file.".into());
            }
            let existing = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
            if !existing
                .lines()
                .any(|line| line == "X-ColdShelf-Autostart=true")
            {
                return Err("A different startup entry already uses the ColdShelf name.".into());
            }
            if !enabled {
                return std::fs::remove_file(path).map_err(|error| error.to_string());
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if !enabled {
                return Ok(());
            }
        }
        Err(error) => return Err(error.to_string()),
    }
    let content = desktop_content(executable)?;
    let parent = path
        .parent()
        .ok_or("The startup entry has no parent directory.")?;
    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    std::fs::write(path, content).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_autostart_cmd() -> Result<bool, String> {
    #[cfg(target_os = "windows")]
    {
        let Some(key) = registry_key(false, false)? else {
            return Ok(false);
        };
        return match key.get_value::<String, _>("ColdShelf") {
            Ok(value) => Ok(value == command_line(&executable_path()?)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(format!("Cannot read the startup entry: {error}")),
        };
    }
    #[cfg(target_os = "linux")]
    {
        let path = desktop_path()?;
        return match std::fs::read_to_string(&path) {
            Ok(content) => Ok(content == desktop_content(&executable_path()?)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(format!("Cannot read the startup entry: {error}")),
        };
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    Err("Automatic startup is not supported on this platform.".into())
}

#[tauri::command]
pub fn set_autostart_cmd(enabled: bool) -> Result<bool, String> {
    #[cfg(target_os = "windows")]
    {
        let Some(key) = registry_key(true, enabled)? else {
            return Ok(false);
        };
        let current = match key.get_value::<String, _>("ColdShelf") {
            Ok(value) => Some(value),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(format!("Cannot read the startup entry: {error}")),
        };
        if current
            .as_ref()
            .is_some_and(|value| !value.ends_with(&format!("\" {STARTUP_ARGUMENT}")))
        {
            return Err("A different startup entry already uses the ColdShelf name.".into());
        }
        if enabled {
            key.set_value("ColdShelf", &command_line(&executable_path()?)?)
                .map_err(|error| format!("Cannot enable automatic startup: {error}"))?;
        } else if current.is_some() {
            key.delete_value("ColdShelf")
                .map_err(|error| format!("Cannot disable automatic startup: {error}"))?;
        }
        return Ok(enabled);
    }
    #[cfg(target_os = "linux")]
    {
        linux_set(&desktop_path()?, &executable_path()?, enabled)?;
        return Ok(enabled);
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = enabled;
        Err("Automatic startup is not supported on this platform.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_only_for_automatic_startup_with_a_working_tray() {
        let args = || {
            [
                std::ffi::OsString::from("ColdShelf"),
                std::ffi::OsString::from(STARTUP_ARGUMENT),
            ]
            .into_iter()
        };
        assert!(should_start_hidden(true, args()));
        assert!(!should_start_hidden(false, args()));
        assert!(!should_start_hidden(
            true,
            [std::ffi::OsString::from("ColdShelf")].into_iter()
        ));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_startup_command_quotes_paths_with_spaces() {
        let command = command_line(std::path::Path::new(
            r"C:\Program Files\ColdShelf\ColdShelf.exe",
        ))
        .unwrap();
        assert_eq!(
            command,
            r#""C:\Program Files\ColdShelf\ColdShelf.exe" --coldshelf-autostart"#
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_entry_is_reversible_and_does_not_replace_foreign_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("autostart").join("coldshelf.desktop");
        let exe = std::path::Path::new("/opt/Cold Shelf/ColdShelf%test");
        linux_set(&path, exe, true).unwrap();
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("Exec=\"/opt/Cold Shelf/ColdShelf%%test\" --coldshelf-autostart"));
        linux_set(&path, exe, false).unwrap();
        assert!(!path.exists());
        std::fs::write(&path, "foreign entry").unwrap();
        assert!(linux_set(&path, exe, true).is_err());
        assert!(linux_set(&path, exe, false).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "foreign entry");
    }

    #[test]
    fn linux_desktop_entry_escapes_exec_path() {
        let escaped = desktop_content(std::path::Path::new("/opt/Cold $helf/`x`\\\"%")).unwrap();
        assert!(
            escaped.contains(r#"Exec="/opt/Cold \\$helf/\\`x\\`\\\\\\"%%" --coldshelf-autostart"#)
        );
    }
}
