use coldshelf_core::{Platform, CORE_VERSION, SPEC_VERSION};
use serde::Serialize;

/// Basic application and core engine metadata exposed to the frontend.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub core_version: &'static str,
    pub spec_version: &'static str,
    pub platform: Platform,
}

#[tauri::command]
fn get_app_info() -> AppInfo {
    AppInfo {
        name: "ColdShelf",
        version: env!("CARGO_PKG_VERSION"),
        core_version: CORE_VERSION,
        spec_version: SPEC_VERSION,
        platform: Platform::current(),
    }
}

/// Launches the Tauri v2 desktop application.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_app_info])
        .run(tauri::generate_context!())
        .expect("error while running ColdShelf Tauri application");
}
