use coldshelf_core::StoreKind;

#[derive(Debug, PartialEq, Eq)]
enum Target {
    Uri(String),
    Client(StoreKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-bindings", ts(rename_all = "camelCase"))]
#[serde(rename_all = "camelCase")]
pub enum StoreHandoff {
    Requested,
    EpicInstall,
    EpicLibrary,
    XboxApp,
    XboxProduct,
    GogGame,
    GogInstall,
    EaClient,
    AmazonInstall,
    UbisoftClient,
    UbisoftLaunch,
    UbisoftInstall,
    ManualLaunch,
    EmulatorLaunch,
    StoreWebFallback,
}

#[cfg(any(target_os = "windows", test))]
fn ea_launch_uri(xml: &str, selected: &str) -> Result<String, String> {
    use quick_xml::{events::Event, Reader};
    let mut reader = Reader::from_str(xml);
    let mut stack: Vec<String> = Vec::new();
    let mut ids = Vec::new();
    let mut groups = 0;
    loop {
        match reader.read_event().map_err(|error| format!("Invalid EA game manifest: {error}"))? {
            Event::Start(ref event) => {
                let local = event.local_name();
                let name = local.as_ref();
                if stack.as_slice() == ["DiPManifest"] && name == "contentIDs" {
                    groups += 1;
                }
                if stack.as_slice() == ["DiPManifest", "contentIDs"] && name == "contentID" {
                    let value = reader.read_text(event.name())
                        .map_err(|error| format!("Invalid EA game manifest: {error}"))?;
                    let id = value.trim();
                    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':')) {
                        return Err("Invalid EA content ID in game manifest".into());
                    }
                    ids.push(id.to_owned());
                } else {
                    stack.push(name.to_owned());
                }
            }
            Event::Empty(ref event) if stack.as_slice() == ["DiPManifest", "contentIDs"] && event.local_name().as_ref() == "contentID" => {
                return Err("Invalid EA content ID in game manifest".into());
            }
            Event::End(_) => { stack.pop(); }
            Event::Eof if stack.is_empty() => break,
            Event::Eof => return Err("Invalid EA game manifest: unclosed element".into()),
            _ => {}
        }
    }
    if groups != 1 || ids.is_empty() || ids[0] != selected {
        return Err("EA installation does not match the selected game; refresh the library".into());
    }
    Ok(format!("origin2://game/launch/?offerIds={}", ids.join(",")))
}

#[cfg(target_os = "windows")]
fn ea_installed_target(app_id: &str, path: &std::path::Path) -> Result<String, String> {
    if !path.is_absolute() || !path.is_dir() {
        return Err("EA game installation directory is unavailable; refresh the library".into());
    }
    let manifests = [path.join("__Installer").join("installerdata.xml"), path.join("installerdata.xml")];
    let existing: Vec<_> = manifests.iter().filter(|p| p.is_file()).collect();
    if existing.len() != 1 {
        return Err("EA game manifest is missing or ambiguous; refresh the library".into());
    }
    let xml = std::fs::read_to_string(existing[0]).map_err(|e| format!("Cannot read EA game manifest: {e}"))?;
    ea_launch_uri(&xml, app_id)
}

fn xbox_product_uri(id: &str) -> Result<String, String> {
    if id.len() != 12 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("Invalid Xbox Store product ID".into());
    }
    Ok(format!("msxbox://game/?productId={id}"))
}

#[cfg(any(target_os = "windows", test))]
fn gog_game_view_uri(id: &str) -> Result<String, String> {
    if !valid_gog_game_id(id) {
        return Err("Invalid GOG game ID".into());
    }
    Ok(format!("goggalaxy://openGameView/{id}"))
}

fn valid_gog_game_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|byte| byte.is_ascii_digit())
        && id.parse::<u64>().is_ok()
}

#[cfg(any(target_os = "windows", test))]
fn gog_install_arguments(id: &str) -> Result<[String; 2], String> {
    if !valid_gog_game_id(id) {
        return Err("Invalid GOG game ID".into());
    }
    Ok([format!("/gameId={id}"), "/command=installGame".into()])
}

fn is_allowed_executable_file(path: &std::path::Path, require_windows_exe: bool) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        if require_windows_exe {
            return path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
        }
        path.extension().is_some_and(|extension| {
            extension.eq_ignore_ascii_case("exe")
                || extension.eq_ignore_ascii_case("bat")
                || extension.eq_ignore_ascii_case("cmd")
        })
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = require_windows_exe;
        let is_executable = path
            .metadata()
            .map(|meta| meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false);
        is_executable
            || path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("sh"))
    }
    #[cfg(not(any(target_os = "windows", unix)))]
    {
        let _ = require_windows_exe;
        true
    }
}

fn resolve_contained_executable(
    install_path: &std::path::Path,
    relative: &str,
    require_windows_exe: bool,
    context_label: &str,
) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    use std::path::Component;

    if !install_path.is_absolute() || !install_path.is_dir() {
        return Err(format!(
            "{context_label} installation directory is unavailable; refresh the library"
        ));
    }
    let install_dir = install_path
        .canonicalize()
        .map_err(|error| format!("Cannot resolve {context_label} installation directory: {error}"))?;
    let relative_path = std::path::Path::new(relative);
    if relative_path.as_os_str().is_empty()
        || !relative_path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
    {
        return Err(format!("Invalid {context_label} launch executable path"));
    }
    let executable = install_dir
        .join(relative_path)
        .canonicalize()
        .map_err(|error| format!("Cannot resolve {context_label} launch executable: {error}"))?;
    if !executable.starts_with(&install_dir)
        || !is_allowed_executable_file(&executable, require_windows_exe)
    {
        return Err(format!(
            "{context_label} launch executable is invalid or outside the installation directory"
        ));
    }
    Ok((executable, install_dir))
}

fn gog_installed_executable(
    app_id: &str,
    install_path: &std::path::Path,
) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    if !valid_gog_game_id(app_id) || !install_path.is_absolute() || !install_path.is_dir() {
        return Err("GOG game installation is unavailable; refresh the library".into());
    }
    let install_dir = install_path
        .canonicalize()
        .map_err(|error| format!("Cannot resolve GOG installation directory: {error}"))?;
    let manifests: Vec<_> = std::fs::read_dir(&install_dir)
        .map_err(|error| format!("Cannot read GOG installation directory: {error}"))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("goggame-") && name.ends_with(".info"))
        })
        .collect();
    if manifests.len() != 1 {
        return Err("GOG game manifest is missing or ambiguous; refresh the library".into());
    }
    let manifest = std::fs::read(&manifests[0])
        .map_err(|error| format!("Cannot read GOG game manifest: {error}"))?;
    let manifest: serde_json::Value = serde_json::from_slice(&manifest)
        .map_err(|error| format!("Invalid GOG game manifest: {error}"))?;
    if manifest.get("gameId").and_then(serde_json::Value::as_str) != Some(app_id) {
        return Err("GOG installation does not match the selected game; refresh the library".into());
    }
    let tasks = manifest
        .get("playTasks")
        .and_then(serde_json::Value::as_array)
        .ok_or("GOG game manifest does not specify a launch executable")?;
    let task = tasks
        .iter()
        .find(|task| task.get("isPrimary").and_then(serde_json::Value::as_bool) == Some(true))
        .or_else(|| tasks.first())
        .ok_or("GOG game manifest does not specify a launch executable")?;
    let relative = task
        .get("path")
        .and_then(serde_json::Value::as_str)
        .ok_or("GOG game manifest does not specify a launch executable")?;
    #[cfg(not(target_os = "windows"))]
    if let Ok(found) = resolve_contained_executable(&install_dir, relative, false, "GOG") {
        return Ok(found);
    }
    #[cfg(not(target_os = "windows"))]
    if install_dir.join("start.sh").is_file() {
        return resolve_contained_executable(&install_dir, "start.sh", false, "GOG");
    }
    resolve_contained_executable(&install_dir, relative, true, "GOG")
}

fn manual_installed_executable(
    install_path: &std::path::Path,
    executable_rel_path: Option<&str>,
) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    if !install_path.is_absolute() || !install_path.is_dir() {
        return Err("Manual game installation directory is unavailable; refresh the library".into());
    }
    let candidate = executable_rel_path
        .map(str::trim)
        .filter(|rel| !rel.is_empty())
        .map(str::to_owned)
        .or_else(|| coldshelf_core::stores::find_candidate_executable(install_path))
        .ok_or_else(|| {
            "No launchable executable was found in the manual game folder".to_owned()
        })?;
    resolve_contained_executable(install_path, &candidate, false, "Manual")
}

#[cfg(any(target_os = "windows", test))]
fn validate_epic_launch_target(
    target: &coldshelf_core::accounts::epic::EpicLaunchTarget,
) -> Result<(), String> {
    let valid = |value: &str| {
        !value.is_empty()
            && value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
    };
    if !valid(&target.namespace) || !valid(&target.catalog_item_id) || !valid(&target.artifact_id) {
        return Err("Invalid Epic launcher identifiers".to_owned());
    }
    Ok(())
}

#[cfg(any(target_os = "windows", test))]
fn epic_app_action_uri(
    target: &coldshelf_core::accounts::epic::EpicLaunchTarget,
    action_query: &str,
) -> Result<String, String> {
    validate_epic_launch_target(target)?;
    Ok(format!(
        "com.epicgames.launcher://apps/{}%3A{}%3A{}?{}",
        target.namespace, target.catalog_item_id, target.artifact_id, action_query
    ))
}

#[cfg(any(target_os = "windows", test))]
fn epic_install_uri(target: &coldshelf_core::accounts::epic::EpicLaunchTarget) -> Result<String, String> {
    epic_app_action_uri(target, "action=install")
}

#[cfg(any(target_os = "windows", test))]
fn epic_launch_uri_for_target(
    target: &coldshelf_core::accounts::epic::EpicLaunchTarget,
) -> Result<String, String> {
    epic_app_action_uri(target, "action=launch&silent=true")
}

#[cfg(any(target_os = "windows", test))]
fn epic_install_target(
    target: Option<&coldshelf_core::accounts::epic::EpicLaunchTarget>,
) -> Result<(String, StoreHandoff), String> {
    match target {
        Some(target) => Ok((epic_install_uri(target)?, StoreHandoff::EpicInstall)),
        None => Ok((
            "com.epicgames.launcher://store/library".to_owned(),
            StoreHandoff::EpicLibrary,
        )),
    }
}

#[cfg(any(target_os = "windows", test))]
fn extract_command_executable(command: &str) -> Option<std::path::PathBuf> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return None;
    }
    let raw_path = if let Some(rest) = trimmed.strip_prefix('"') {
        let end = rest.find('"')?;
        rest[..end].trim()
    } else {
        let lower = trimmed.to_ascii_lowercase();
        let mut split_at = None;
        let mut search_from = 0usize;
        while let Some(rel) = lower[search_from..].find(".exe") {
            let end = search_from + rel + 4;
            let next = trimmed[end..].chars().next();
            if next.is_none_or(char::is_whitespace) {
                split_at = Some(end);
                break;
            }
            search_from = end;
        }
        match split_at {
            Some(end) => trimmed[..end].trim(),
            None => trimmed.split_whitespace().next()?.trim(),
        }
    };
    if raw_path.is_empty() || !raw_path.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    let bytes = raw_path.as_bytes();
    let is_windows_abs = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    let is_unc = raw_path.starts_with(r"\\");
    if !is_windows_abs && !is_unc && !std::path::Path::new(raw_path).is_absolute() {
        return None;
    }
    Some(std::path::PathBuf::from(raw_path))
}

#[cfg(any(target_os = "windows", test))]
fn epic_launch_uri(path: &std::path::Path) -> Result<String, String> {
    if !path.is_absolute() || !path.is_dir() {
        return Err("Epic game installation directory is unavailable; refresh the library".to_owned());
    }
    let path = path.to_str().ok_or("Epic installation path is not valid Unicode")?.replace('\\', "/");
    let encoded = path.bytes().map(|byte| {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            (byte as char).to_string()
        } else {
            format!("%{byte:02X}")
        }
    }).collect::<String>();
    Ok(format!("com.epicgames.launcher://apps/{encoded}?action=launch"))
}

#[cfg(any(target_os = "windows", test))]
fn xbox_manifest_ids(xml: &str) -> Result<(String, String), String> {
    use quick_xml::{events::Event, Reader};
    let mut reader = Reader::from_str(xml);
    let mut identity = None;
    let mut applications = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    loop {
        match reader.read_event().map_err(|e| format!("Invalid Xbox package manifest: {e}"))? {
            event @ (Event::Start(_) | Event::Empty(_)) => {
                let element = match &event {
                    Event::Start(element) | Event::Empty(element) => element,
                    _ => unreachable!(),
                };
                let name = element.local_name();
                let field = match (stack.as_slice(), name.as_ref()) {
                    ([package], "Identity") if package == "Package" => Some("Name"),
                    ([package, parent], "Application") if package == "Package" && parent == "Applications" => Some("Id"),
                    _ => None,
                };
                if let Some(field) = field {
                    let mut found = false;
                    for attribute in element.attributes() {
                        let attribute = attribute.map_err(|e| format!("Invalid Xbox package manifest: {e}"))?;
                        if attribute.key.as_ref() == field {
                            found = true;
                            let value = attribute.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                .map_err(|e| format!("Invalid Xbox package manifest: {e}"))?.into_owned();
                            if field == "Name" {
                                if identity.replace(value).is_some() {
                                    return Err("Xbox package identity is ambiguous".into());
                                }
                            } else {
                                applications.push(value);
                            }
                        }
                    }
                    if !found {
                        return Err(format!("Xbox package manifest is missing {field}"));
                    }
                }
                if matches!(event, Event::Start(_)) {
                    stack.push(name.as_ref().to_owned());
                }
            }
            Event::End(_) => { stack.pop(); }
            Event::Eof => break,
            _ => {}
        }
    }
    if applications.len() != 1 {
        return Err("Xbox package does not have exactly one launchable application".into());
    }
    let identity = identity.filter(|s| !s.is_empty()).ok_or("Xbox package identity is missing")?;
    let application = applications.remove(0);
    if application.is_empty() || !application.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')) {
        return Err("Xbox application ID is invalid".into());
    }
    Ok((identity, application))
}

#[cfg(any(target_os = "windows", test))]
fn xbox_store_id(xml: &str) -> Result<Option<String>, String> {
    use quick_xml::{events::Event, Reader};
    let mut reader = Reader::from_str(xml);
    let mut store_id = None;
    loop {
        match reader.read_event().map_err(|e| format!("Invalid Xbox game configuration: {e}"))? {
            Event::Start(ref event) if event.local_name().as_ref() == "StoreId" => {
                let value = reader.read_text(event.name())
                    .map_err(|e| format!("Invalid Xbox game configuration: {e}"))?.trim().to_owned();
                if store_id.replace(value).is_some() {
                    return Err("Xbox Store ID is ambiguous".into());
                }
            }
            Event::Eof => return Ok(store_id),
            _ => {}
        }
    }
}

#[cfg(any(target_os = "windows", test))]
fn xbox_matches_selected_game(identity: &str, store_id: Option<&str>, selected: &str) -> bool {
    identity.eq_ignore_ascii_case(selected)
        || store_id.is_some_and(|id| id.eq_ignore_ascii_case(selected))
}

fn amazon_game_uri(app_id: &str, installed: bool) -> Result<String, String> {
    if app_id.is_empty()
        || app_id.len() > 256
        || matches!(app_id, "." | "..")
        || !app_id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err("Invalid Amazon Games product ID".into());
    }
    let action = if installed { "play" } else { "install" };
    Ok(format!("amazon-games://{action}/{app_id}"))
}

/// Builds an undocumented Ubisoft Connect URI only when the supplied game ID is numeric.
fn ubisoft_game_uri(action: &str, app_id: &str) -> Option<String> {
    if app_id.is_empty() || !app_id.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let game_id = app_id.parse::<u32>().ok()?;
    if game_id == 0 {
        return None;
    }
    Some(format!("uplay://{action}/{game_id}"))
}

fn ubisoft_install_uri(app_id: &str) -> Option<String> {
    ubisoft_game_uri("install", app_id)
}

fn ubisoft_launch_uri(app_id: &str) -> Option<String> {
    ubisoft_game_uri("launch", app_id)
}

fn target_for_game(store: StoreKind, app_id: &str, installed: bool) -> Result<Target, String> {
    match store {
        StoreKind::Steam => {
            if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
                return Err("Invalid Steam application ID".to_owned());
            }
            let action = if installed { "run" } else { "install" };
            Ok(Target::Uri(format!("steam://{action}/{app_id}")))
        }
        StoreKind::Xbox => Ok(Target::Uri(
            r"shell:AppsFolder\Microsoft.GamingApp_8wekyb3d8bbwe!Microsoft.Xbox.App".to_owned(),
        )),
        StoreKind::Epic => Err("Epic requests must be resolved from the library".to_owned()),
        StoreKind::Amazon => Ok(Target::Uri(amazon_game_uri(app_id, installed)?)),
        StoreKind::Ubisoft if installed => Ok(ubisoft_launch_uri(app_id)
            .map(Target::Uri)
            .unwrap_or(Target::Client(store))),
        StoreKind::Ubisoft if !installed => Ok(ubisoft_install_uri(app_id)
            .map(Target::Uri)
            .unwrap_or(Target::Client(store))),
        StoreKind::Gog
        | StoreKind::Ea
        | StoreKind::Ubisoft => Ok(Target::Client(store)),
        StoreKind::Manual | StoreKind::Playstation => {
            Err("No PC store client is available for this entry".to_owned())
        }
    }
}

pub(crate) fn open_target_safely(target: &std::ffi::OsStr) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows::open(target)
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(target)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("macOS could not open the target: {error}"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(target)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Linux could not open the target via xdg-open: {error}"))
    }
}

fn launch_local_game(
    executable: &std::path::Path,
    install_dir: &std::path::Path,
) -> Result<(), String> {
    std::process::Command::new(executable)
        .current_dir(install_dir)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not launch local game executable: {error}"))
}

fn store_web_fallback_url(store: StoreKind, app_id: &str) -> Option<String> {
    match store {
        StoreKind::Steam => {
            if !app_id.is_empty() && app_id.bytes().all(|b| b.is_ascii_digit()) {
                Some(format!("https://store.steampowered.com/app/{app_id}"))
            } else {
                Some("https://store.steampowered.com/".to_owned())
            }
        }
        StoreKind::Gog => Some("https://www.gog.com/en/games".to_owned()),
        StoreKind::Epic => Some("https://store.epicgames.com/".to_owned()),
        StoreKind::Ea => Some("https://www.ea.com/games".to_owned()),
        StoreKind::Ubisoft => Some("https://store.ubisoft.com/".to_owned()),
        StoreKind::Amazon => Some("https://gaming.amazon.com/home".to_owned()),
        StoreKind::Xbox => {
            if app_id.len() == 12 && app_id.bytes().all(|b| b.is_ascii_alphanumeric()) {
                Some(format!("https://www.xbox.com/games/store/-/{app_id}"))
            } else {
                Some("https://www.xbox.com/games".to_owned())
            }
        }
        StoreKind::Playstation => Some("https://store.playstation.com/".to_owned()),
        StoreKind::Manual => None,
    }
}

fn open_web_fallback(store: StoreKind, app_id: &str) -> Result<StoreHandoff, String> {
    let url = store_web_fallback_url(store, app_id).ok_or_else(|| {
        format!(
            "{} does not have an online store page.",
            store.display_name()
        )
    })?;
    open_target_safely(std::ffi::OsStr::new(&url))?;
    Ok(StoreHandoff::StoreWebFallback)
}

fn validate_restore_launch_uri(uri: &str) -> Result<String, String> {
    if uri.bytes().any(|b| b < 0x20 || b == 0x7F) {
        return Err("Unsupported or invalid store launch URI".to_owned());
    }
    let trimmed = uri.trim();
    if trimmed.is_empty()
        || trimmed
            .bytes()
            .any(|b| b <= 0x20 || b == 0x7F)
    {
        return Err("Unsupported or invalid store launch URI".to_owned());
    }

    if let Some(app_id) = trimmed.strip_prefix("steam://validate/") {
        if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
            return Err("Unsupported or invalid store launch URI".to_owned());
        }
        let parsed = app_id
            .parse::<u64>()
            .map_err(|_| "Unsupported or invalid store launch URI".to_owned())?;
        if parsed == 0 {
            return Err("Unsupported or invalid store launch URI".to_owned());
        }
        return Ok(format!("steam://validate/{app_id}"));
    }

    if let Some(rest) = trimmed.strip_prefix("uplay://launch/") {
        let parts: Vec<&str> = rest.split('/').collect();
        let (app_id, launch_suffix) = match parts.as_slice() {
            [id] => (*id, None),
            [id, "0"] => (*id, Some("0")),
            _ => return Err("Unsupported or invalid store launch URI".to_owned()),
        };
        if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
            return Err("Unsupported or invalid store launch URI".to_owned());
        }
        let parsed = app_id
            .parse::<u32>()
            .map_err(|_| "Unsupported or invalid store launch URI".to_owned())?;
        if parsed == 0 {
            return Err("Unsupported or invalid store launch URI".to_owned());
        }
        return Ok(match launch_suffix {
            Some(suffix) => format!("uplay://launch/{parsed}/{suffix}"),
            None => format!("uplay://launch/{parsed}"),
        });
    }

    if trimmed == "com.epicgames.launcher://store/library" {
        return Ok(trimmed.to_owned());
    }

    if let Some(rest) = trimmed.strip_prefix("com.epicgames.launcher://apps/") {
        if let Some(triple) = rest.strip_suffix("?action=launch&silent=true") {
            let parts: Vec<&str> = triple.split("%3A").collect();
            let valid_part = |s: &str| {
                !s.is_empty()
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
            };
            if let [ns, item, art] = parts.as_slice() {
                if valid_part(ns) && valid_part(item) && valid_part(art) {
                    return Ok(format!(
                        "com.epicgames.launcher://apps/{ns}%3A{item}%3A{art}?action=launch&silent=true"
                    ));
                }
            }
        }
        return Err("Unsupported or invalid store launch URI".to_owned());
    }

    if let Some(game_id) = trimmed.strip_prefix("goggalaxy://openGameView/") {
        if valid_gog_game_id(game_id) && game_id.parse::<u64>().is_ok_and(|n| n > 0) {
            return Ok(format!("goggalaxy://openGameView/{game_id}"));
        }
        return Err("Unsupported or invalid store launch URI".to_owned());
    }

    if let Some(app_id) = trimmed.strip_prefix("amazon-games://play/") {
        if let Ok(uri) = amazon_game_uri(app_id, true) {
            return Ok(uri);
        }
        return Err("Unsupported or invalid store launch URI".to_owned());
    }

    if let Some(offer_ids) = trimmed.strip_prefix("origin2://game/launch/?offerIds=") {
        let ids: Vec<&str> = offer_ids.split(',').collect();
        let valid_id = |id: &str| {
            !id.is_empty()
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':'))
        };
        if !ids.is_empty() && ids.iter().all(|id| valid_id(id)) {
            return Ok(format!("origin2://game/launch/?offerIds={offer_ids}"));
        }
        return Err("Unsupported or invalid store launch URI".to_owned());
    }

    if let Some(product_id) = trimmed.strip_prefix("msxbox://game/?productId=") {
        if let Ok(uri) = xbox_product_uri(product_id) {
            return Ok(uri);
        }
        return Err("Unsupported or invalid store launch URI".to_owned());
    }

    Err("Unsupported or invalid store launch URI".to_owned())
}

#[tauri::command]
pub async fn open_restore_launch_uri_cmd(uri: String) -> Result<(), String> {
    let validated = validate_restore_launch_uri(&uri)?;
    tauri::async_runtime::spawn_blocking(move || {
        open_target_safely(std::ffi::OsStr::new(&validated))
    })
    .await
    .map_err(|error| error.to_string())?
}

struct LaunchContext<'a> {
    epic_paths: &'a [std::path::PathBuf],
    emulator_profiles: &'a [coldshelf_core::EmulatorProfile],
    catalog_path: &'a std::path::Path,
}

#[tauri::command]
pub async fn open_game_in_store_cmd(
    state: tauri::State<'_, crate::state::AppState>,
    store: StoreKind,
    app_id: String,
    installed: bool,
    install_path: Option<String>,
    executable_rel_path: Option<String>,
) -> Result<StoreHandoff, String> {
    let (epic_paths, emulator_profiles) = {
        let guard = state.settings.lock().map_err(|e| e.to_string())?;
        (guard.epic_paths.clone(), guard.emulator_profiles.clone())
    };
    let catalog_path = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = LaunchContext {
            epic_paths: &epic_paths,
            emulator_profiles: &emulator_profiles,
            catalog_path: &catalog_path,
        };
        #[cfg(target_os = "windows")]
        {
            open_game_in_store(
                store,
                &app_id,
                installed,
                install_path.as_deref(),
                executable_rel_path.as_deref(),
                &ctx,
            )
        }
        #[cfg(not(target_os = "windows"))]
        {
            open_game_in_store_unix(
                store,
                &app_id,
                installed,
                install_path.as_deref(),
                executable_rel_path.as_deref(),
                &ctx,
            )
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

fn try_launch_emulator_manual_game(
    app_id: &str,
    install_path: Option<&str>,
    emulator_profiles: &[coldshelf_core::EmulatorProfile],
    catalog_path: &std::path::Path,
) -> Result<Option<StoreHandoff>, String> {
    let game_key = format!("manual:{app_id}");
    let saved_override = if !catalog_path.as_os_str().is_empty() && catalog_path.is_file() {
        coldshelf_core::ColdShelfCatalog::open(catalog_path)
            .map_err(|e| e.to_string())?
            .get_emulator_game_config(&game_key)
            .map_err(|e| e.to_string())?
    } else {
        None
    };

    if !app_id.starts_with("emu-") && saved_override.is_none() {
        return Ok(None);
    }

    let discovered = coldshelf_core::scan_emulator_profiles(emulator_profiles);
    let hit = discovered
        .into_iter()
        .find(|d| d.entry.store_app_id == app_id);
    if hit.is_none() && saved_override.is_none() {
        return Err("Emulator game entry could not be matched to an active emulator profile; refresh the library.".to_owned());
    }

    let default_profile_id = hit
        .as_ref()
        .map(|h| h.info.profile_id.clone())
        .or_else(|| saved_override.as_ref().and_then(|ov| ov.profile_id.clone()))
        .ok_or_else(|| "No emulator profile is assigned to this game.".to_owned())?;
    let rom_path = hit
        .as_ref()
        .map(|h| h.info.rom_path.clone())
        .or_else(|| install_path.map(std::path::PathBuf::from))
        .ok_or_else(|| "ROM or game file path is unavailable; refresh the library.".to_owned())?;

    let resolved = coldshelf_core::resolve_emulator_launch(
        emulator_profiles,
        &default_profile_id,
        &rom_path,
        saved_override.as_ref(),
        coldshelf_core::Platform::current(),
    )
    .map_err(|e| e.to_string())?;
    coldshelf_core::spawn_emulator_launch(&resolved).map_err(|e| e.to_string())?;
    Ok(Some(StoreHandoff::EmulatorLaunch))
}

#[cfg(not(target_os = "windows"))]
fn is_linux_steam_installed() -> bool {
    use coldshelf_core::stores::{steam::SteamAdapter, StoreAdapter};
    !SteamAdapter.detect_libraries().is_empty()
        || std::env::var_os("PATH").is_some_and(|path_var| {
            std::env::split_paths(&path_var).any(|dir| dir.join("steam").is_file())
        })
}

#[cfg(not(target_os = "windows"))]
fn open_game_in_store_unix(
    store: StoreKind,
    app_id: &str,
    installed: bool,
    install_path: Option<&str>,
    executable_rel_path: Option<&str>,
    ctx: &LaunchContext<'_>,
) -> Result<StoreHandoff, String> {
    let _ = ctx.epic_paths;
    match store {
        StoreKind::Manual => {
            if !installed {
                return Err("Manual game is not installed locally.".to_owned());
            }
            if let Some(handoff) = try_launch_emulator_manual_game(
                app_id,
                install_path,
                ctx.emulator_profiles,
                ctx.catalog_path,
            )? {
                return Ok(handoff);
            }
            let path = install_path.ok_or("Manual game installation path is unavailable; refresh the library")?;
            let (executable, install_dir) =
                manual_installed_executable(std::path::Path::new(path), executable_rel_path)?;
            launch_local_game(&executable, &install_dir)?;
            Ok(StoreHandoff::ManualLaunch)
        }
        StoreKind::Gog if installed => {
            let path = install_path.ok_or("GOG installation path is unavailable; refresh the library")?;
            let (executable, install_dir) = gog_installed_executable(app_id, std::path::Path::new(path))?;
            launch_local_game(&executable, &install_dir)?;
            Ok(StoreHandoff::GogGame)
        }
        StoreKind::Steam => {
            if is_linux_steam_installed() {
                if let Ok(Target::Uri(uri)) = target_for_game(StoreKind::Steam, app_id, installed) {
                    if open_target_safely(std::ffi::OsStr::new(&uri)).is_ok() {
                        return Ok(StoreHandoff::Requested);
                    }
                }
            }
            open_web_fallback(store, app_id)
        }
        _ => open_web_fallback(store, app_id),
    }
}

#[cfg(target_os = "windows")]
fn open_game_in_store(
    store: StoreKind,
    app_id: &str,
    installed: bool,
    install_path: Option<&str>,
    executable_rel_path: Option<&str>,
    ctx: &LaunchContext<'_>,
) -> Result<StoreHandoff, String> {
    let epic_paths = ctx.epic_paths;
    let catalog_path = ctx.catalog_path;
    if store == StoreKind::Manual {
        if !installed {
            return Err("Manual game is not installed locally.".to_owned());
        }
        if let Some(handoff) = try_launch_emulator_manual_game(
            app_id,
            install_path,
            ctx.emulator_profiles,
            catalog_path,
        )? {
            return Ok(handoff);
        }
        let path = install_path
            .ok_or("Manual game installation path is unavailable; refresh the library")?;
        let (executable, install_dir) =
            manual_installed_executable(std::path::Path::new(path), executable_rel_path)?;
        launch_local_game(&executable, &install_dir)?;
        return Ok(StoreHandoff::ManualLaunch);
    }
    if store == StoreKind::Playstation {
        return open_web_fallback(store, app_id);
    }

    let (target, outcome): (std::path::PathBuf, StoreHandoff) = if store == StoreKind::Epic {
        if windows::find_client(StoreKind::Epic).is_err() {
            return open_web_fallback(store, app_id);
        }
        use coldshelf_core::stores::{epic::EpicAdapter, StoreAdapter};
        if installed {
            let games = EpicAdapter.scan_games(epic_paths).map_err(|e| e.to_string())?;
            let game = games
                .iter()
                .find(|game| game.store_app_id == app_id)
                .ok_or("Epic installation not found; refresh the library and try again")?;
            let resolved_target = EpicAdapter
                .resolve_installed_launch_target(app_id, Some(&game.install_path), epic_paths)
                .or_else(|| {
                    coldshelf_core::ColdShelfCatalog::open(catalog_path)
                        .ok()
                        .and_then(|catalog| catalog.get_epic_launch_target(app_id).ok().flatten())
                })
                .or_else(|| EpicAdapter::read_v2_library_cache_target(app_id));
            let uri = match resolved_target {
                Some(ref target) => epic_launch_uri_for_target(target)?,
                None => epic_launch_uri(&game.install_path)?,
            };
            (uri.into(), StoreHandoff::Requested)
        } else {
            let catalog = coldshelf_core::ColdShelfCatalog::open(catalog_path)
                .map_err(|e| e.to_string())?;
            let target = catalog
                .get_epic_launch_target(app_id)
                .map_err(|e| e.to_string())?
                .or_else(|| EpicAdapter::read_v2_library_cache_target(app_id));
            let (uri, outcome) = epic_install_target(target.as_ref())?;
            (uri.into(), outcome)
        }
    } else if store == StoreKind::Xbox && installed {
        let path = install_path.ok_or("Xbox installation path is unavailable; refresh the library")?;
        (windows::xbox_launch_target(app_id, std::path::Path::new(path))?.into(), StoreHandoff::Requested)
    } else if store == StoreKind::Xbox {
        let catalog = coldshelf_core::ColdShelfCatalog::open(catalog_path).map_err(|e| e.to_string())?;
        let product_id = if let Some((title, pfn)) = catalog.get_xbox_package_identity(app_id).map_err(|e| e.to_string())? {
            coldshelf_core::accounts::xbox::resolve_store_product_for_package(&title, &pfn)
                .map_err(|e| e.to_string())?
        } else {
            catalog.xbox_catalog_product_id(app_id).map_err(|e| e.to_string())?
        };
        match product_id {
            Some(id) => (xbox_product_uri(&id)?.into(), StoreHandoff::XboxProduct),
            None => {
                let Target::Uri(uri) = target_for_game(store, app_id, installed)? else {
                    return Err("Xbox application target is unavailable".into());
                };
                (uri.into(), StoreHandoff::XboxApp)
            }
        }
    } else if store == StoreKind::Amazon {
        if windows::find_client(StoreKind::Amazon).is_err() {
            return open_web_fallback(store, app_id);
        }
        let target = target_for_game(store, app_id, installed)?;
        windows::ensure_amazon_ready()?;
        let Target::Uri(uri) = target else {
            return Err("Amazon Games target is unavailable".into());
        };
        (uri.into(), if installed { StoreHandoff::Requested } else { StoreHandoff::AmazonInstall })
    } else if store == StoreKind::Ea && installed {
        if windows::find_client(StoreKind::Ea).is_err() {
            return open_web_fallback(store, app_id);
        }
        let path = install_path.ok_or("EA installation path is unavailable; refresh the library")?;
        (ea_installed_target(app_id, std::path::Path::new(path))?.into(), StoreHandoff::Requested)
    } else if store == StoreKind::Ea {
        let Ok(client) = windows::find_client(StoreKind::Ea) else {
            return open_web_fallback(store, app_id);
        };
        (client, StoreHandoff::EaClient)
    } else if store == StoreKind::Gog && installed {
        let path = install_path.ok_or("GOG installation path is unavailable; refresh the library")?;
        let (executable, install_dir) = gog_installed_executable(app_id, std::path::Path::new(path))?;
        launch_local_game(&executable, &install_dir)?;
        return Ok(StoreHandoff::GogGame);
    } else if store == StoreKind::Gog {
        let Ok(client) = windows::find_client(StoreKind::Gog) else {
            return open_web_fallback(store, app_id);
        };
        windows::launch_gog_install(&client, app_id)?;
        std::thread::sleep(std::time::Duration::from_millis(2500));
        windows::open(std::ffi::OsStr::new(&gog_game_view_uri(app_id)?))
            .map_err(|error| format!("GOG install was requested, but its game page could not be opened: {error}"))?;
        return Ok(StoreHandoff::GogInstall);
    } else if store == StoreKind::Ubisoft {
        let Ok(client_exe) = windows::find_client(StoreKind::Ubisoft) else {
            return open_web_fallback(store, app_id);
        };
        match target_for_game(store, app_id, installed)? {
            Target::Uri(uri) => (
                uri.into(),
                if installed {
                    StoreHandoff::UbisoftLaunch
                } else {
                    StoreHandoff::UbisoftInstall
                },
            ),
            Target::Client(_) => (client_exe, StoreHandoff::UbisoftClient),
        }
    } else {
        let target = match target_for_game(store, app_id, installed)? {
            Target::Uri(uri) => uri.into(),
            Target::Client(client) => match windows::find_client(client) {
                Ok(exe) => exe,
                Err(_) => return open_web_fallback(store, app_id),
            },
        };
        (target, StoreHandoff::Requested)
    };
    match windows::open(target.as_os_str()) {
        Ok(()) => Ok(outcome),
        Err(error) => {
            if matches!(store, StoreKind::Steam | StoreKind::Xbox) {
                if let Ok(fallback) = open_web_fallback(store, app_id) {
                    return Ok(fallback);
                }
            }
            Err(error)
        }
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    use windows_sys::Win32::Foundation::ERROR_INVALID_PARAMETER;
    use windows_sys::Win32::Storage::Packaging::Appx::PackageFamilyNameFromFullName;
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SHELLEXECUTEINFOW, SEE_MASK_NOASYNC};
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    pub(super) fn xbox_launch_target(app_id: &str, install_path: &Path) -> Result<String, String> {
        let manifest_roots = [install_path.to_path_buf(), install_path.join("Content")];
        let roots: Vec<_> = manifest_roots.into_iter()
            .filter(|root| root.join("AppxManifest.xml").is_file())
            .collect();
        if roots.len() != 1 {
            return Err("Xbox package manifest is missing or ambiguous; refresh the library".into());
        }
        let root = &roots[0];
        let xml = std::fs::read_to_string(root.join("AppxManifest.xml"))
            .map_err(|e| format!("Cannot read Xbox package manifest: {e}"))?;
        let (identity, application) = xbox_manifest_ids(&xml)?;
        if !xbox_matches_selected_game(&identity, None, app_id) {
            let config = [root.join("MicrosoftGame.config"), install_path.join("MicrosoftGame.config")]
                .into_iter().find(|p| p.is_file()).ok_or("Xbox game configuration is unavailable")?;
            let xml = std::fs::read_to_string(&config)
                .map_err(|e| format!("Cannot verify Xbox Store ID: {e}"))?;
            if !xbox_matches_selected_game(&identity, xbox_store_id(&xml)?.as_deref(), app_id) {
                return Err("Xbox installation does not match the selected game".into());
            }
        }
        let canonical = std::fs::canonicalize(root)
            .map_err(|e| format!("Cannot resolve Xbox installation path: {e}"))?;
        let packages = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages")
            .map_err(|e| format!("Cannot read registered Xbox packages: {e}"))?;
        let mut matches = Vec::new();
        for name in packages.enum_keys() {
            let name = name.map_err(|e| format!("Cannot enumerate Xbox packages: {e}"))?;
            if !name.split('_').next().is_some_and(|part| part.eq_ignore_ascii_case(&identity)) {
                continue;
            }
            let package = packages.open_subkey(&name)
                .map_err(|e| format!("Cannot read Xbox package registration: {e}"))?;
            let registered: String = package.get_value("PackageRootFolder")
                .map_err(|e| format!("Cannot read Xbox package location: {e}"))?;
            let registered = std::fs::canonicalize(registered)
                .map_err(|e| format!("Cannot resolve registered Xbox package: {e}"))?;
            if canonical.to_string_lossy().eq_ignore_ascii_case(&registered.to_string_lossy()) {
                matches.push(name);
            }
        }
        if matches.len() != 1 {
            return Err("Xbox package registration is missing or ambiguous".into());
        }
        let full: Vec<u16> = OsStr::new(&matches[0]).encode_wide().chain(std::iter::once(0)).collect();
        let mut len = 0u32;
        let status = unsafe { PackageFamilyNameFromFullName(full.as_ptr(), &mut len, std::ptr::null_mut()) };
        if status != 122 || len == 0 {
            return Err(format!("Cannot resolve Xbox package family (Windows error {status})"));
        }
        let mut family = vec![0u16; len as usize];
        let status = unsafe { PackageFamilyNameFromFullName(full.as_ptr(), &mut len, family.as_mut_ptr()) };
        if status != 0 {
            return Err(format!("Cannot resolve Xbox package family (Windows error {status})"));
        }
        let family = String::from_utf16(&family[..(len as usize).saturating_sub(1)])
            .map_err(|e| format!("Invalid Xbox package family: {e}"))?;
        if family.is_empty() || !family.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')) {
            return Err("Xbox package family is invalid".into());
        }
        Ok(format!(r"shell:AppsFolder\{family}!{application}"))
    }

    fn client_info(store: StoreKind) -> (&'static [&'static str], &'static [&'static str]) {
        match store {
            StoreKind::Epic => (
                &["Epic Games Launcher", "Epic Games Launcher Preview"],
                &[
                    r"EpicGamesLauncher.exe",
                    r"Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe",
                    r"Launcher\Engine\Binaries\Win64\EpicGamesLauncher.exe",
                ],
            ),
            StoreKind::Gog => (&["GOG GALAXY", "GOG Galaxy"], &[r"GalaxyClient.exe"]),
            StoreKind::Ea => (
                &["EA app"],
                &[r"EADesktop.exe", r"EA Desktop\EADesktop.exe"],
            ),
            StoreKind::Ubisoft => (&["Ubisoft Connect"], &[r"UbisoftConnect.exe"]),
            StoreKind::Amazon => (
                &["Amazon Games"],
                &[r"Amazon Games.exe", r"AmazonGames.exe"],
            ),
            _ => (&[], &[]),
        }
    }

    fn executable_in(root: &Path, candidates: &[&str]) -> Option<PathBuf> {
        candidates
            .iter()
            .map(|name| root.join(name))
            .find(|path| path.is_file())
    }

    pub(super) fn find_client(store: StoreKind) -> Result<PathBuf, String> {
        let (names, executables) = client_info(store);
        for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            let registry = RegKey::predef(hive);
            for subkey in [
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
                r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
            ] {
                if let Ok(uninstall) = registry.open_subkey(subkey) {
                    for key in uninstall.enum_keys().flatten() {
                        if let Ok(entry) = uninstall.open_subkey(key) {
                            let name: String = entry.get_value("DisplayName").unwrap_or_default();
                            if names
                                .iter()
                                .any(|expected| name.eq_ignore_ascii_case(expected))
                            {
                                if let Ok(location) =
                                    entry.get_value::<String, _>("InstallLocation")
                                {
                                    let root = Path::new(&location);
                                    if root.is_absolute() {
                                        if let Some(path) = executable_in(root, executables) {
                                            return Ok(path);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let roots: &[(&str, &[&str])] = match store {
            StoreKind::Epic => &[
                ("LOCALAPPDATA", &[r"Epic Games\Launcher"]),
                ("ProgramFiles", &[r"Epic Games", r"Epic Games\Launcher"]),
                (
                    "ProgramFiles(x86)",
                    &[r"Epic Games", r"Epic Games\Launcher"],
                ),
            ],
            StoreKind::Gog => &[
                ("ProgramFiles(x86)", &[r"GOG Galaxy"]),
                ("ProgramFiles", &[r"GOG Galaxy"]),
            ],
            StoreKind::Ea => &[(
                "ProgramFiles",
                &[
                    r"Electronic Arts\EA Desktop",
                    r"Electronic Arts\EA Desktop\EA Desktop",
                ],
            )],
            StoreKind::Ubisoft => &[
                ("ProgramFiles(x86)", &[r"Ubisoft\Ubisoft Game Launcher"]),
                ("ProgramFiles", &[r"Ubisoft\Ubisoft Game Launcher"]),
            ],
            StoreKind::Amazon => &[
                ("LOCALAPPDATA", &[r"Amazon Games\App"]),
                ("ProgramFiles", &[r"Amazon Games\App"]),
            ],
            _ => &[],
        };
        for (variable, directories) in roots {
            if let Some(base) = std::env::var_os(variable) {
                for directory in *directories {
                    if let Some(path) =
                        executable_in(&PathBuf::from(&base).join(directory), executables)
                    {
                        return Ok(path);
                    }
                }
            }
        }
        if store == StoreKind::Epic {
            for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
                if let Ok(key) = RegKey::predef(hive)
                    .open_subkey(r"Software\Classes\com.epicgames.launcher\shell\open\command")
                {
                    if let Ok(command) = key.get_value::<String, _>("") {
                        if let Some(exe) = extract_command_executable(&command) {
                            if exe.is_file() {
                                return Ok(exe);
                            }
                        }
                    }
                }
            }
        }
        Err(format!(
            "{} client was not found. Install it or open it manually.",
            store.display_name()
        ))
    }

    fn amazon_process_counts(system: &mut System, session: u32) -> Result<(usize, usize), String> {
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
        let mut counts = (0, 0);
        for (pid, process) in system.processes() {
            let name = process.name().to_string_lossy();
            let index = if name.eq_ignore_ascii_case("Amazon Games Services.exe") {
                0
            } else if name.eq_ignore_ascii_case("Amazon Games UI.exe") {
                1
            } else {
                continue;
            };
            let mut process_session = 0;
            if unsafe { ProcessIdToSessionId(pid.as_u32(), &mut process_session) } == 0 {
                let error = std::io::Error::last_os_error();
                if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
                    continue;
                }
                return Err(format!("Cannot inspect Amazon Games process session: {error}"));
            }
            if process_session == session {
                match index {
                    0 => counts.0 += 1,
                    _ => counts.1 += 1,
                }
            }
        }
        Ok(counts)
    }

    pub(super) fn ensure_amazon_ready() -> Result<(), String> {
        let client = find_client(StoreKind::Amazon)?;
        let mut session = 0;
        if unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) } == 0 {
            return Err(format!("Cannot determine the current Windows session: {}", std::io::Error::last_os_error()));
        }
        let mut system = System::new();
        let (_, ui_count) = amazon_process_counts(&mut system, session)?;
        if ui_count == 0 {
            open(client.as_os_str())?;
        }

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(25);
        let mut ready_samples = 0;
        loop {
            let (services, ui) = amazon_process_counts(&mut system, session)?;
            if services > 0 && ui >= 1 {
                ready_samples += 1;
                if ready_samples >= 2 {
                    return Ok(());
                }
            } else {
                ready_samples = 0;
            }
            if std::time::Instant::now() >= deadline {
                return Err("Amazon Games did not become ready. Open it, complete sign-in, and try again.".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }

    pub(super) fn launch_gog_install(client: &Path, app_id: &str) -> Result<(), String> {
        let arguments = gog_install_arguments(app_id)?;
        std::process::Command::new(client)
            .args(arguments)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Windows could not request GOG Galaxy installation: {error}"))
    }

    pub(super) fn open(target: &OsStr) -> Result<(), String> {
        let wide: Vec<u16> = target.encode_wide().chain(std::iter::once(0)).collect();
        if wide[..wide.len() - 1].contains(&0) {
            return Err("The target contains an invalid null character".to_owned());
        }
        let initialized = unsafe {
            CoInitializeEx(
                std::ptr::null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            )
        };
        if initialized < 0 {
            return Err(format!("Windows could not initialize the store handoff (HRESULT 0x{:08X})", initialized as u32));
        }
        let open: Vec<u16> = OsStr::new("open").encode_wide().chain(std::iter::once(0)).collect();
        // The blocking worker has no message loop; wait for the shell handoff before
        // uninitializing COM so protocol handlers can finish starting.
        let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOASYNC;
        info.lpVerb = open.as_ptr();
        info.lpFile = wide.as_ptr();
        info.nShow = 1;
        let result = unsafe { ShellExecuteExW(&mut info) };
        let error = if result == 0 { Some(std::io::Error::last_os_error()) } else { None };
        unsafe { CoUninitialize() };
        if let Some(error) = error {
            return Err(format!("Windows could not open the store client: {error}"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ea_launch_requires_matching_explicit_manifest_identifiers() {
        let manifest = r#"<DiPManifest><contentIDs><contentID>123</contentID><contentID>abc_1</contentID></contentIDs><other><contentID>ignored</contentID></other></DiPManifest>"#;
        assert_eq!(ea_launch_uri(manifest, "123").unwrap(), "origin2://game/launch/?offerIds=123,abc_1");
        assert!(ea_launch_uri(manifest, "abc_1").is_err());
        assert!(ea_launch_uri(r#"<DiPManifest><contentIDs><contentID>123?x=1</contentID></contentIDs></DiPManifest>"#, "123?x=1").is_err());
        assert!(ea_launch_uri(r#"<DiPManifest><contentIDs><contentID>123</contentID></contentIDs><contentIDs><contentID>456</contentID></contentIDs></DiPManifest>"#, "123").is_err());
        assert!(ea_launch_uri(r#"<DiPManifest><contentIDs><contentID>123</contentID></contentIDs>"#, "123").is_err());
        assert!(ea_launch_uri(r#"<DiPManifest><contentIDs><contentID>123</contentID><contentID/></contentIDs></DiPManifest>"#, "123").is_err());
        assert!(ea_launch_uri(r#"<DiPManifest><contentIDs><contentID>123</contentID><contentID> </contentID></contentIDs></DiPManifest>"#, "123").is_err());
        assert!(ea_launch_uri(r#"<DiPManifest><contentIDs><contentID>123</contentID></wrong></DiPManifest>"#, "123").is_err());
    }

    #[test]
    fn xbox_product_uri_accepts_only_product_ids() {
        assert_eq!(xbox_product_uri("9AAAA1111BBB").unwrap(), "msxbox://game/?productId=9AAAA1111BBB");
        assert!(xbox_product_uri("9AAAA1111BB&").is_err());
        assert!(xbox_product_uri("123").is_err());
    }

    #[test]
    fn gog_game_view_uri_accepts_only_numeric_ids() {
        assert_eq!(
            gog_game_view_uri("1854689188").unwrap(),
            "goggalaxy://openGameView/1854689188"
        );
        assert!(gog_game_view_uri("1854689188?command=installGame").is_err());
        assert!(gog_game_view_uri("").is_err());
    }

    #[test]
    fn gog_install_arguments_are_bound_to_a_numeric_game_id() {
        assert_eq!(
            gog_install_arguments("1854689188").unwrap(),
            [
                "/gameId=1854689188".to_owned(),
                "/command=installGame".to_owned()
            ]
        );
        assert!(gog_install_arguments("1854689188 /command=runGame").is_err());
    }

    #[test]
    fn gog_installed_executable_requires_a_matching_manifest_and_contained_exe() {
        let root = std::env::temp_dir().join(format!("coldshelf-gog-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let manifest = root.join("goggame-1163487128.info");
        let executable = root.join("TheComaRecut.exe");
        std::fs::write(
            &manifest,
            r#"{"gameId":"1163487128","name":"The Coma: Recut","playTasks":[{"isPrimary":true,"path":"TheComaRecut.exe"}]}"#,
        )
        .unwrap();
        std::fs::write(&executable, b"MZ").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&executable).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&executable, perms).unwrap();
        }

        assert_eq!(
            gog_installed_executable("1163487128", &root).unwrap(),
            (executable.canonicalize().unwrap(), root.canonicalize().unwrap())
        );
        assert!(gog_installed_executable("1854689188", &root).is_err());
        std::fs::write(
            &manifest,
            r#"{"gameId":"1163487128","playTasks":[{"isPrimary":true,"path":"..\\outside.exe"}]}"#,
        )
        .unwrap();
        assert!(gog_installed_executable("1163487128", &root).is_err());
        std::fs::write(
            &manifest,
            r#"{"gameId":"1163487128","playTasks":[{"isPrimary":true,"path":"../outside.exe"}]}"#,
        )
        .unwrap();
        assert!(gog_installed_executable("1163487128", &root).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn xbox_manifest_requires_a_single_valid_application_and_matching_identity() {
        let xml = r#"<Package><Identity Name="Studio.Game"/><Applications><Application Id="Game.App"/></Applications></Package>"#;
        assert_eq!(xbox_manifest_ids(xml).unwrap(), ("Studio.Game".into(), "Game.App".into()));
        assert!(xbox_manifest_ids(r#"<Package><Identity Name="Studio.Game"/><Applications><Application Id="A"/><Application Id="B"/></Applications></Package>"#).is_err());
        assert!(xbox_manifest_ids(r#"<Package><Identity Name="Studio.Game"/><Applications><Application Id="A!other"/></Applications></Package>"#).is_err());
        assert!(xbox_manifest_ids(r#"<Package><Other><Identity Name="Studio.Game"/></Other><Applications><Application Id="A"/></Applications></Package>"#).is_err());
        assert!(xbox_manifest_ids(r#"<Package><Identity Name="Studio.Game"/><Other><Application Id="A"/></Other></Package>"#).is_err());
        assert!(xbox_manifest_ids(r#"<Package><Identity Name="Studio.Game"/><Applications><Application Id="A"/><Application/></Applications></Package>"#).is_err());
        let config = "<Game><StoreId>9ABC1234DEF5</StoreId></Game>";
        let store_id = xbox_store_id(config).unwrap();
        assert!(xbox_matches_selected_game("Studio.Game", store_id.as_deref(), "9abc1234def5"));
        assert!(xbox_matches_selected_game("Studio.Game", None, "studio.game"));
        assert!(!xbox_matches_selected_game("Studio.Game", store_id.as_deref(), "9ABC1234DEF6"));
        assert!(xbox_store_id("<Game><StoreId>a</StoreId><StoreId>b</StoreId></Game>").is_err());
    }

    #[test]
    fn epic_installer_requires_safe_explicit_identifiers() {
        use coldshelf_core::accounts::epic::EpicLaunchTarget;
        let mut target = EpicLaunchTarget {
            store_app_id: "app".into(),
            namespace: "ns".into(),
            catalog_item_id: "item".into(),
            artifact_id: "artifact".into(),
        };
        assert_eq!(epic_install_uri(&target).unwrap(), "com.epicgames.launcher://apps/ns%3Aitem%3Aartifact?action=install");
        target.artifact_id = "bad?other=1".into();
        assert!(epic_install_uri(&target).is_err());
        assert!(epic_install_target(Some(&target)).is_err());
    }

    #[test]
    fn epic_installer_falls_back_to_the_library_only_for_missing_identifiers() {
        assert_eq!(
            epic_install_target(None).unwrap(),
            ("com.epicgames.launcher://store/library".into(), StoreHandoff::EpicLibrary)
        );
        let target = coldshelf_core::accounts::epic::EpicLaunchTarget {
            store_app_id: "app".into(),
            namespace: "ns".into(),
            catalog_item_id: "item".into(),
            artifact_id: "artifact".into(),
        };
        assert_eq!(
            epic_install_target(Some(&target)).unwrap(),
            ("com.epicgames.launcher://apps/ns%3Aitem%3Aartifact?action=install".into(), StoreHandoff::EpicInstall)
        );
    }

    #[test]
    fn epic_launch_target_uses_encoded_triple_and_silent_flag() {
        let mut target = coldshelf_core::accounts::epic::EpicLaunchTarget {
            store_app_id: "Quail".into(),
            namespace: "4c7117cadb714722950338f02850fd8d".into(),
            catalog_item_id: "017e3132e017486bbb3a9a641c984b3a".into(),
            artifact_id: "Quail".into(),
        };
        assert_eq!(
            epic_launch_uri_for_target(&target).unwrap(),
            "com.epicgames.launcher://apps/4c7117cadb714722950338f02850fd8d%3A017e3132e017486bbb3a9a641c984b3a%3AQuail?action=launch&silent=true"
        );
        target.namespace = "ns/bad".into();
        assert!(epic_launch_uri_for_target(&target).is_err());
    }

    #[test]
    fn extract_command_executable_parses_quoted_and_unquoted_paths() {
        assert_eq!(
            extract_command_executable(
                r#""C:\Users\Melih\AppData\Local\Epic Games\Launcher\EpicGamesLauncher.exe" "%1""#
            ),
            Some(std::path::PathBuf::from(
                r"C:\Users\Melih\AppData\Local\Epic Games\Launcher\EpicGamesLauncher.exe"
            ))
        );
        assert_eq!(
            extract_command_executable(
                r"C:\Program Files\Epic Games\Launcher\EpicGamesLauncher.exe %1"
            ),
            Some(std::path::PathBuf::from(
                r"C:\Program Files\Epic Games\Launcher\EpicGamesLauncher.exe"
            ))
        );
        assert_eq!(extract_command_executable(""), None);
        assert_eq!(extract_command_executable(r"relative\EpicGamesLauncher.exe"), None);
        assert_eq!(extract_command_executable(r#""C:\Temp\not_exe.bat" "%1""#), None);
    }

    #[test]
    fn epic_launch_path_is_encoded_and_must_exist() {
        let path = std::env::current_dir().unwrap();
        let uri = epic_launch_uri(&path).unwrap();
        assert!(uri.starts_with("com.epicgames.launcher://apps/"));
        assert!(uri.contains("%2F"));
        #[cfg(target_os = "windows")]
        assert!(uri.contains("%3A%2F"));
        assert!(uri.ends_with("?action=launch"));
        assert!(epic_launch_uri(std::path::Path::new("not-an-absolute-path")).is_err());
    }

    #[test]
    fn steam_targets_are_validated_and_follow_install_status() {
        assert_eq!(
            target_for_game(StoreKind::Steam, "620", true).unwrap(),
            Target::Uri("steam://run/620".into())
        );
        assert_eq!(
            target_for_game(StoreKind::Steam, "620", false).unwrap(),
            Target::Uri("steam://install/620".into())
        );
        assert!(target_for_game(StoreKind::Steam, "620?x=1", false).is_err());
        assert!(target_for_game(StoreKind::Steam, "", false).is_err());
    }

    #[cfg(target_os = "windows")]
    #[test]
    #[ignore = "opens a real Steam game or installation dialog"]
    fn steam_real_client_handoff() {
        let app_id = std::env::var("COLDSHELF_TEST_STEAM_APP_ID")
            .expect("Set COLDSHELF_TEST_STEAM_APP_ID to the explicitly selected game");
        let installed = match std::env::var("COLDSHELF_TEST_STEAM_ACTION").as_deref() {
            Ok("play") => true,
            Ok("install") => false,
            _ => panic!("Set COLDSHELF_TEST_STEAM_ACTION to play or install"),
        };
        open_game_in_store(
            StoreKind::Steam,
            &app_id,
            installed,
            None,
            None,
            &LaunchContext {
                epic_paths: &[],
                emulator_profiles: &[],
                catalog_path: std::path::Path::new(""),
            },
        )
        .expect("Windows rejected the Steam handoff");
    }

    #[test]
    fn xbox_does_not_assume_unverified_ids_are_product_ids() {
        assert_eq!(
            target_for_game(StoreKind::Xbox, "9ABC1234DEF5", false).unwrap(),
            Target::Uri(r"shell:AppsFolder\Microsoft.GamingApp_8wekyb3d8bbwe!Microsoft.Xbox.App".into())
        );
        assert_eq!(
            target_for_game(StoreKind::Xbox, "title-id", true).unwrap(),
            Target::Uri(r"shell:AppsFolder\Microsoft.GamingApp_8wekyb3d8bbwe!Microsoft.Xbox.App".into())
        );
    }

    #[test]
    fn other_pc_stores_open_client_and_catalog_only_entries_are_rejected() {
        for store in [
            StoreKind::Gog,
            StoreKind::Ea,
            StoreKind::Ubisoft,
        ] {
            assert_eq!(
                target_for_game(store, "anything", false).unwrap(),
                Target::Client(store)
            );
        }
        assert_eq!(
            target_for_game(StoreKind::Ubisoft, "local-id", true).unwrap(),
            Target::Client(StoreKind::Ubisoft)
        );
        assert_eq!(
            target_for_game(StoreKind::Ubisoft, "609", true).unwrap(),
            Target::Uri("uplay://launch/609".into())
        );
        assert!(target_for_game(StoreKind::Manual, "", true).is_err());
        assert!(target_for_game(StoreKind::Playstation, "", false).is_err());
    }

    #[test]
    fn ubisoft_install_uses_numeric_game_ids_and_falls_back_for_unknown_ids() {
        assert_eq!(
            ubisoft_install_uri("609").as_deref(),
            Some("uplay://install/609")
        );
        assert_eq!(
            ubisoft_launch_uri("609").as_deref(),
            Some("uplay://launch/609")
        );
        assert_eq!(
            target_for_game(StoreKind::Ubisoft, "609", false).unwrap(),
            Target::Uri("uplay://install/609".into())
        );
        assert_eq!(
            target_for_game(StoreKind::Ubisoft, "609", true).unwrap(),
            Target::Uri("uplay://launch/609".into())
        );
        for invalid in ["", "0", "Child of Light", "space-id", "12/3", "4294967296"] {
            assert!(ubisoft_install_uri(invalid).is_none());
            assert!(ubisoft_launch_uri(invalid).is_none());
            assert_eq!(
                target_for_game(StoreKind::Ubisoft, invalid, false).unwrap(),
                Target::Client(StoreKind::Ubisoft)
            );
            assert_eq!(
                target_for_game(StoreKind::Ubisoft, invalid, true).unwrap(),
                Target::Client(StoreKind::Ubisoft)
            );
        }
    }

    #[test]
    fn amazon_targets_are_game_specific_and_reject_invalid_ids() {
        assert_eq!(
            amazon_game_uri("13a0d6e1-fce9-4b6c-9f3a-582a0f04b6b7", true).unwrap(),
            "amazon-games://play/13a0d6e1-fce9-4b6c-9f3a-582a0f04b6b7"
        );
        assert_eq!(
            amazon_game_uri("amzn1.adg.product.1d092246-e48f-40f6-83fd-924af905ca9b", false).unwrap(),
            "amazon-games://install/amzn1.adg.product.1d092246-e48f-40f6-83fd-924af905ca9b"
        );
        for invalid in ["", ".", "..", "id/path", "id?x=1", "id#other", "id with spaces"] {
            assert!(amazon_game_uri(invalid, false).is_err());
        }
    }

    #[test]
    fn store_web_fallback_urls_cover_digital_storefronts_safely() {
        assert_eq!(
            store_web_fallback_url(StoreKind::Steam, "620").as_deref(),
            Some("https://store.steampowered.com/app/620")
        );
        assert_eq!(
            store_web_fallback_url(StoreKind::Steam, "bad?x=1").as_deref(),
            Some("https://store.steampowered.com/")
        );
        assert_eq!(
            store_web_fallback_url(StoreKind::Xbox, "9ABC1234DEF5").as_deref(),
            Some("https://www.xbox.com/games/store/-/9ABC1234DEF5")
        );
        assert_eq!(
            store_web_fallback_url(StoreKind::Xbox, "title-id").as_deref(),
            Some("https://www.xbox.com/games")
        );
        for store in [
            StoreKind::Gog,
            StoreKind::Epic,
            StoreKind::Ea,
            StoreKind::Ubisoft,
            StoreKind::Amazon,
            StoreKind::Playstation,
        ] {
            let url = store_web_fallback_url(store, "any-id").unwrap();
            assert!(url.starts_with("https://"), "expected https url for {store:?}, got {url}");
        }
        assert_eq!(store_web_fallback_url(StoreKind::Manual, "manual-id"), None);
    }

    #[test]
    fn manual_installed_executable_validates_containment_and_autodetects() {
        let root = std::env::temp_dir().join(format!("coldshelf-manual-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("bin")).unwrap();
        #[cfg(target_os = "windows")]
        let rel = "bin/MyGame.exe";
        #[cfg(not(target_os = "windows"))]
        let rel = "bin/start.sh";
        let exe = root.join(rel);
        std::fs::write(&exe, b"#!/bin/sh\necho ok\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&exe).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&exe, perms).unwrap();
        }

        let (resolved, dir) = manual_installed_executable(&root, Some(rel)).unwrap();
        assert_eq!(resolved, exe.canonicalize().unwrap());
        assert_eq!(dir, root.canonicalize().unwrap());

        assert!(manual_installed_executable(&root, Some("../outside.exe")).is_err());
        assert!(manual_installed_executable(&root, Some("missing.exe")).is_err());

        #[cfg(target_os = "windows")]
        {
            let root_exe = root.join("PlayGame.exe");
            std::fs::write(&root_exe, b"MZ").unwrap();
            let (auto_exe, _) = manual_installed_executable(&root, None).unwrap();
            assert_eq!(auto_exe, root_exe.canonicalize().unwrap());
        }

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn store_handoff_serializes_new_variants_camel_case() {
        assert_eq!(
            serde_json::to_string(&StoreHandoff::EpicInstall).unwrap(),
            r#""epicInstall""#
        );
        assert_eq!(
            serde_json::to_string(&StoreHandoff::ManualLaunch).unwrap(),
            r#""manualLaunch""#
        );
        assert_eq!(
            serde_json::to_string(&StoreHandoff::EmulatorLaunch).unwrap(),
            r#""emulatorLaunch""#
        );
        assert_eq!(
            serde_json::to_string(&StoreHandoff::StoreWebFallback).unwrap(),
            r#""storeWebFallback""#
        );
    }

    #[test]
    fn non_emulator_manual_games_and_missing_emu_profiles_route_safely() {
        let tmp = std::env::temp_dir().join(format!("coldshelf-emu-launch-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let cat_path = tmp.join("catalog.sqlite");
        let _ = coldshelf_core::ColdShelfCatalog::open(&cat_path).unwrap();

        // Non-emulator manual app_id returns Ok(None) so bundled/manual game launch proceeds unchanged
        assert_eq!(
            try_launch_emulator_manual_game("manual-bundled-ps3", None, &[], &cat_path).unwrap(),
            None
        );

        // Emulator app_id with missing profile returns an explicit error instead of falling through
        assert!(try_launch_emulator_manual_game("emu-dolphin-1234567890ab", None, &[], &cat_path).is_err());

        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[cfg(target_os = "windows")]
    #[test]
    #[ignore = "opens a real Amazon Games launch or installation dialog"]
    fn amazon_real_client_handoff() {
        let app_id = std::env::var("COLDSHELF_TEST_AMAZON_APP_ID")
            .expect("Set COLDSHELF_TEST_AMAZON_APP_ID to the explicitly selected game");
        let installed = match std::env::var("COLDSHELF_TEST_AMAZON_ACTION").as_deref() {
            Ok("play") => true,
            Ok("install") => false,
            _ => panic!("Set COLDSHELF_TEST_AMAZON_ACTION to play or install"),
        };
        let result = open_game_in_store(
            StoreKind::Amazon,
            &app_id,
            installed,
            None,
            None,
            &LaunchContext {
                epic_paths: &[],
                emulator_profiles: &[],
                catalog_path: std::path::Path::new(""),
            },
        )
        .expect("Amazon Games handoff failed");
        assert_eq!(result, if installed { StoreHandoff::Requested } else { StoreHandoff::AmazonInstall });
    }

    #[test]
    fn restore_launch_uri_allows_only_validated_store_schemes() {
        for valid in [
            "steam://validate/620",
            "  steam://validate/1091500  ",
            "uplay://launch/609/0",
            "uplay://launch/609",
            "com.epicgames.launcher://apps/4c7117cadb714722950338f02850fd8d%3A017e3132e017486bbb3a9a641c984b3a%3AQuail?action=launch&silent=true",
            "com.epicgames.launcher://store/library",
            "goggalaxy://openGameView/1163487128",
            "amazon-games://play/13a0d6e1-fce9-4b6c-9f3a-582a0f04b6b7",
            "origin2://game/launch/?offerIds=16425884",
            "origin2://game/launch/?offerIds=101,102",
            "msxbox://game/?productId=9ABC1234DEF5",
        ] {
            assert_eq!(
                validate_restore_launch_uri(valid).unwrap(),
                valid.trim()
            );
        }

        for invalid in [
            "",
            "   ",
            "https://example.com",
            "http://evil.test",
            "file:///C:/Windows/System32/cmd.exe",
            "javascript:alert(1)",
            "cmd:/c calc",
            "steam://run/620",
            "steam://validate/",
            "steam://validate/0",
            "steam://validate/abc",
            "steam://validate/620?extra=1",
            "steam://validate/620#frag",
            "steam://validate/620/extra",
            "steam://validate/620\n",
            "steam://validate/620\0",
            "uplay://install/609",
            "uplay://launch/",
            "uplay://launch/0/0",
            "uplay://launch/609/1",
            "uplay://launch/609/0/extra",
            "uplay://launch/609/0?x=1",
            "uplay://launch/abc/0",
            "com.epicgames.launcher://apps/ns%3Aitem?action=launch&silent=true",
            "com.epicgames.launcher://apps/ns%3Aitem%3Aart?action=install",
            "com.epicgames.launcher://apps/ns%3A%3Aart?action=launch&silent=true",
            "com.epicgames.launcher://apps/ns%3Aitem%3Aart?action=launch&silent=true&evil=1",
            "goggalaxy://openGameView/0",
            "goggalaxy://openGameView/abc",
            "amazon-games://install/123",
            "amazon-games://play/..",
            "amazon-games://play/foo/bar",
            "origin2://game/launch/?offerIds=",
            "origin2://game/launch/?offerIds=123,",
            "origin2://game/launch/?offerIds=123&extra=1",
            "msxbox://game/?productId=SHORT",
            "msxbox://game/?productId=9ABC1234DEF!",
        ] {
            assert!(
                validate_restore_launch_uri(invalid).is_err(),
                "expected URI '{invalid}' to be rejected"
            );
        }
    }
}
