use crate::personal_artwork;
use crate::state::{AppSettings, AppState};
use coldshelf_core::model::ProgressReporter;
use coldshelf_core::ColdShelfCatalog;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};

const FORMAT_VERSION: u32 = 1;
const MAX_CATALOG: u64 = 512 * 1024 * 1024;
const MAX_ARTWORK: u64 = 10 * 1024 * 1024;
const MAX_TOTAL: u64 = 2 * 1024 * 1024 * 1024;
const MAX_MANIFEST: u64 = 1024 * 1024;
const MAX_SETTINGS: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FileRecord {
    size: u64,
    blake3: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BackupManifest {
    format_version: u32,
    files: BTreeMap<String, FileRecord>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct BackupPreview {
    pub file_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_bytes: u64,
    pub inaccessible_paths: Vec<PathBuf>,
    pub source_blake3: String,
}

#[tauri::command]
pub async fn pick_application_backup_cmd(save: bool) -> Result<Option<PathBuf>, String> {
    let dialog = rfd::AsyncFileDialog::new()
        .add_filter("ColdShelf backup", &["coldshelf-backup"])
        .set_file_name("ColdShelf.coldshelf-backup");
    let selected = if save {
        dialog.save_file().await
    } else {
        dialog.pick_file().await
    };
    Ok(selected.map(|file| file.path().to_path_buf()))
}

#[tauri::command]
pub async fn create_application_backup_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
) -> Result<(), String> {
    let settings = state.settings.lock().map_err(|e| e.to_string())?.clone();
    let base = state.base_dir();
    let catalog = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let reporter = crate::commands::TauriTaskProgressReporter::new(app, "app_backup");
        create_with_progress(&base, &catalog, &settings, &path, Some(&reporter))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn inspect_application_backup_cmd(
    app: AppHandle,
    path: PathBuf,
) -> Result<BackupPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let reporter = crate::commands::TauriTaskProgressReporter::new(app, "app_backup");
        inspect_with_progress(&path, Some(&reporter))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn record(bytes: &[u8]) -> FileRecord {
    FileRecord {
        size: bytes.len() as u64,
        blake3: blake3::hash(bytes).to_hex().to_string(),
    }
}

fn add_bytes<W: Write>(tar: &mut tar::Builder<W>, name: &str, bytes: &[u8]) -> Result<(), String> {
    let mut header = tar::Header::new_gnu();
    header.set_size(bytes.len() as u64);
    header.set_mode(0o600);
    header.set_cksum();
    tar.append_data(&mut header, name, bytes)
        .map_err(|e| e.to_string())
}

fn artwork_name(token: &str) -> Result<&str, String> {
    let name = token
        .strip_prefix("personal-artwork:")
        .ok_or("Invalid artwork reference")?;
    let (hash, extension) = name.split_once('.').ok_or("Invalid artwork reference")?;
    if hash.len() != 64
        || !hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || !matches!(extension, "png" | "jpg" | "webp")
    {
        return Err("Invalid artwork reference".into());
    }
    Ok(name)
}

fn check_artwork(name: &str, bytes: &[u8]) -> Result<(), String> {
    let (hash, extension) = name.split_once('.').ok_or("Invalid artwork name")?;
    let matches_type = match extension {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" => bytes.starts_with(b"\xff\xd8\xff"),
        "webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        _ => false,
    };
    if blake3::hash(bytes).to_hex().as_str() != hash
        || !matches_type
        || coldshelf_core::metadata::inspect_image_dimensions_bytes(bytes).is_none()
    {
        return Err(format!("Personal artwork is corrupt: {name}"));
    }
    Ok(())
}

/// Creates a new backup without overwriting an existing file.
pub fn create(
    base: &Path,
    catalog_path: &Path,
    settings: &AppSettings,
    destination: &Path,
) -> Result<(), String> {
    create_with_progress(base, catalog_path, settings, destination, None)
}

/// Creates a new backup without overwriting an existing file, reporting step progress.
pub fn create_with_progress(
    base: &Path,
    catalog_path: &Path,
    settings: &AppSettings,
    destination: &Path,
    progress: Option<&dyn ProgressReporter>,
) -> Result<(), String> {
    let parent = destination
        .parent()
        .ok_or("Backup destination has no parent")?;
    if !parent.is_dir() {
        return Err("Backup destination directory does not exist".into());
    }
    let stage = tempfile::tempdir().map_err(|e| e.to_string())?;
    let catalog_snapshot = stage.path().join("catalog.sqlite");
    let catalog = ColdShelfCatalog::open(catalog_path).map_err(|e| e.to_string())?;
    catalog
        .snapshot_to(&catalog_snapshot)
        .map_err(|e| e.to_string())?;
    let references = ColdShelfCatalog::snapshot_personal_artwork_references(&catalog_snapshot)
        .map_err(|e| e.to_string())?;
    let total_steps = (3 + references.len()) as u64;
    if let Some(reporter) = progress {
        reporter.on_progress("packing_app_backup", 0, total_steps, "catalog.sqlite");
    }
    let catalog_size = fs::metadata(&catalog_snapshot)
        .map_err(|e| e.to_string())?
        .len();
    if catalog_size > MAX_CATALOG {
        return Err("Catalog is too large for a backup".into());
    }
    let mut catalog_hasher = blake3::Hasher::new();
    catalog_hasher
        .update_reader(File::open(&catalog_snapshot).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let mut safe_settings = settings.clone();
    safe_settings.linked_accounts.clear();
    safe_settings.scheduled_backup_dir = None;
    let settings_bytes = serde_json::to_vec(&safe_settings).map_err(|e| e.to_string())?;
    if settings_bytes.len() as u64 > MAX_SETTINGS {
        return Err("Settings are too large for a backup".into());
    }
    let mut files = BTreeMap::new();
    files.insert(
        "catalog.sqlite".to_owned(),
        FileRecord {
            size: catalog_size,
            blake3: catalog_hasher.finalize().to_hex().to_string(),
        },
    );
    files.insert("settings.json".to_owned(), record(&settings_bytes));
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    {
        let encoder = zstd::Encoder::new(temporary.as_file_mut(), 3).map_err(|e| e.to_string())?;
        let mut tar = tar::Builder::new(encoder);
        let mut catalog_header = tar::Header::new_gnu();
        catalog_header.set_size(catalog_size);
        catalog_header.set_mode(0o600);
        catalog_header.set_cksum();
        tar.append_data(
            &mut catalog_header,
            "catalog.sqlite",
            File::open(&catalog_snapshot).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let mut completed_steps = 1u64;
        if let Some(reporter) = progress {
            reporter.on_progress("packing_app_backup", completed_steps, total_steps, "catalog.sqlite");
        }
        add_bytes(&mut tar, "settings.json", &settings_bytes)?;
        completed_steps += 1;
        if let Some(reporter) = progress {
            reporter.on_progress("packing_app_backup", completed_steps, total_steps, "settings.json");
        }
        let mut total = catalog_size + settings_bytes.len() as u64;
        for token in references {
            let name = artwork_name(&token)?;
            let path = personal_artwork::resolve(&base.join("personal_artwork"), &token)?;
            let bytes = fs::read(path).map_err(|e| e.to_string())?;
            if bytes.len() as u64 > MAX_ARTWORK {
                return Err("Personal artwork is too large".into());
            }
            check_artwork(name, &bytes)?;
            total = total
                .checked_add(bytes.len() as u64)
                .ok_or("Backup size overflow")?;
            if total > MAX_TOTAL {
                return Err("Backup is too large".into());
            }
            let entry = format!("personal_artwork/{name}");
            files.insert(entry.clone(), record(&bytes));
            add_bytes(&mut tar, &entry, &bytes)?;
            completed_steps += 1;
            if let Some(reporter) = progress {
                reporter.on_progress("packing_app_backup", completed_steps, total_steps, &entry);
            }
        }
        let manifest = serde_json::to_vec(&BackupManifest {
            format_version: FORMAT_VERSION,
            files,
        })
        .map_err(|e| e.to_string())?;
        if manifest.len() as u64 > MAX_MANIFEST {
            return Err("Backup manifest is too large".into());
        }
        add_bytes(&mut tar, "manifest.json", &manifest)?;
        let encoder = tar.into_inner().map_err(|e| e.to_string())?;
        encoder.finish().map_err(|e| e.to_string())?;
        if let Some(reporter) = progress {
            reporter.on_progress("packing_app_backup", total_steps, total_steps, "manifest.json");
        }
    }
    temporary.as_file().sync_all().map_err(|e| e.to_string())?;
    temporary
        .persist_noclobber(destination)
        .map_err(|e| e.error.to_string())?;
    Ok(())
}

fn entry_limit(name: &str) -> Result<u64, String> {
    match name {
        "catalog.sqlite" => Ok(MAX_CATALOG),
        "settings.json" => Ok(MAX_SETTINGS),
        "manifest.json" => Ok(MAX_MANIFEST),
        _ => {
            let artwork = name
                .strip_prefix("personal_artwork/")
                .ok_or("Unexpected backup entry")?;
            artwork_name(&format!("personal-artwork:{artwork}"))?;
            Ok(MAX_ARTWORK)
        }
    }
}

pub(crate) struct VerifiedBackup {
    pub(crate) preview: BackupPreview,
    pub(crate) stage: tempfile::TempDir,
    pub(crate) settings: AppSettings,
}

pub(crate) fn verify_and_stage(
    source: &Path,
    stage_parent: Option<&Path>,
) -> Result<VerifiedBackup, String> {
    verify_and_stage_with_progress(source, stage_parent, None)
}

pub(crate) fn verify_and_stage_with_progress(
    source: &Path,
    stage_parent: Option<&Path>,
    progress: Option<&dyn ProgressReporter>,
) -> Result<VerifiedBackup, String> {
    if let Some(reporter) = progress {
        reporter.on_progress("inspecting_app_backup", 0, 0, "source.backup");
    }
    let stage = match stage_parent {
        Some(parent) => tempfile::Builder::new()
            .prefix(".restore-stage-")
            .tempdir_in(parent),
        None => tempfile::tempdir(),
    }
    .map_err(|e| e.to_string())?;
    let catalog_path = stage.path().join("catalog.sqlite");
    let source_file = File::open(source).map_err(|e| e.to_string())?;
    let source_path = stage.path().join("source.backup");
    let mut copy = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&source_path)
        .map_err(|e| e.to_string())?;
    let mut input = source_file.take(MAX_TOTAL + 1);
    let copied = std::io::copy(&mut input, &mut copy).map_err(|e| e.to_string())?;
    if copied > MAX_TOTAL {
        return Err("Compressed backup is too large".into());
    }
    copy.sync_all().map_err(|e| e.to_string())?;
    drop(copy);
    let mut hasher = blake3::Hasher::new();
    hasher
        .update_reader(File::open(&source_path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let source_blake3 = hasher.finalize().to_hex().to_string();
    let file = File::open(&source_path).map_err(|e| e.to_string())?;
    let decoder = zstd::Decoder::new(file).map_err(|e| e.to_string())?;
    let mut tar = tar::Archive::new(decoder);
    let mut seen = BTreeSet::new();
    let mut files = BTreeMap::new();
    let mut manifest_bytes = None;
    let mut settings_bytes = None;
    let mut total = 0u64;
    for entry in tar.entries().map_err(|e| e.to_string())? {
        if seen.len() >= 10_000 {
            return Err("Too many backup entries".into());
        }
        let mut entry = entry.map_err(|e| e.to_string())?;
        if !entry.header().entry_type().is_file() {
            return Err("Backup contains a non-file entry".into());
        }
        let raw_name = entry.path_bytes();
        let name = std::str::from_utf8(&raw_name)
            .map_err(|e| e.to_string())?
            .to_owned();
        if let Some(reporter) = progress {
            reporter.on_progress("inspecting_app_backup", seen.len() as u64, 0, &name);
        }
        if name.contains('\\') || !seen.insert(name.clone()) {
            return Err("Duplicate or invalid backup path".into());
        }
        let size = entry.size();
        if size > entry_limit(&name)? {
            return Err(format!("Backup entry is too large: {name}"));
        }
        total = total.checked_add(size).ok_or("Backup size overflow")?;
        if total > MAX_TOTAL {
            return Err("Backup is too large".into());
        }
        if name == "catalog.sqlite" {
            let mut catalog_file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&catalog_path)
                .map_err(|e| e.to_string())?;
            let mut hasher = blake3::Hasher::new();
            let mut buf = [0u8; 64 * 1024];
            let mut count = 0u64;
            loop {
                let n = entry.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                catalog_file
                    .write_all(&buf[..n])
                    .map_err(|e| e.to_string())?;
                count += n as u64;
            }

            if count != size {
                return Err("Truncated catalog".into());
            }
            catalog_file.sync_all().map_err(|e| e.to_string())?;
            files.insert(
                name,
                FileRecord {
                    size,
                    blake3: hasher.finalize().to_hex().to_string(),
                },
            );
        } else {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            if bytes.len() as u64 != size {
                return Err("Truncated backup entry".into());
            }
            if name == "manifest.json" {
                manifest_bytes = Some(bytes);
            } else {
                if let Some(artwork) = name.strip_prefix("personal_artwork/") {
                    check_artwork(artwork, &bytes)?;
                    fs::create_dir_all(stage.path().join("personal_artwork"))
                        .map_err(|e| e.to_string())?;
                }
                let mut output = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(stage.path().join(&name))
                    .map_err(|e| e.to_string())?;
                output.write_all(&bytes).map_err(|e| e.to_string())?;
                output.sync_all().map_err(|e| e.to_string())?;
                files.insert(name.clone(), record(&bytes));
                if name == "settings.json" {
                    settings_bytes = Some(bytes);
                }
            }
        }
    }
    let manifest: BackupManifest =
        serde_json::from_slice(&manifest_bytes.ok_or("Missing backup manifest")?)
            .map_err(|e| e.to_string())?;
    if manifest.format_version != FORMAT_VERSION {
        return Err("Unsupported backup version".into());
    }
    if manifest.files != files
        || !files.contains_key("catalog.sqlite")
        || !files.contains_key("settings.json")
    {
        return Err("Backup content does not match its manifest".into());
    }
    let settings: AppSettings = serde_json::from_slice(&settings_bytes.ok_or("Missing settings")?)
        .map_err(|e| e.to_string())?;
    if !settings.linked_accounts.is_empty() {
        return Err("Backup contains linked account data".into());
    }
    let references = ColdShelfCatalog::snapshot_personal_artwork_references(&catalog_path)
        .map_err(|e| e.to_string())?;
    for token in references {
        let name = artwork_name(&token)?;
        if !files.contains_key(&format!("personal_artwork/{name}")) {
            return Err(format!("Missing personal artwork: {name}"));
        }
    }
    let mut paths = Vec::new();
    paths.extend(settings.steam_paths.iter().cloned());
    paths.extend(settings.gog_paths.iter().cloned());
    paths.extend(settings.epic_paths.iter().cloned());
    paths.extend(settings.amazon_paths.iter().cloned());
    paths.extend(settings.ea_paths.iter().cloned());
    paths.extend(settings.ubisoft_paths.iter().cloned());
    paths.extend(settings.archive_folders.iter().cloned());
    paths.push(settings.temp_dir.clone());
    paths.extend(settings.print_output_dir.iter().cloned());
    paths.extend(
        ColdShelfCatalog::snapshot_archive_paths(&catalog_path)
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(PathBuf::from),
    );
    paths.extend(
        settings
            .manual_games
            .iter()
            .map(|game| game.install_path.clone()),
    );
    paths.sort();
    paths.dedup();
    let preview = BackupPreview {
        file_count: files.len(),
        total_bytes: files.values().map(|item| item.size).sum(),
        inaccessible_paths: paths.into_iter().filter(|path| !path.exists()).collect(),
        source_blake3,
    };
    if let Some(reporter) = progress {
        reporter.on_progress("inspecting_app_backup", 1, 1, "manifest.json");
    }
    Ok(VerifiedBackup {
        preview,
        stage,
        settings,
    })
}

/// Validates the entire archive and discards the private staging files.
pub fn inspect(source: &Path) -> Result<BackupPreview, String> {
    inspect_with_progress(source, None)
}

/// Validates the entire archive and discards the private staging files, reporting progress.
pub fn inspect_with_progress(
    source: &Path,
    progress: Option<&dyn ProgressReporter>,
) -> Result<BackupPreview, String> {
    Ok(verify_and_stage_with_progress(source, None, progress)?.preview)
}

#[cfg(test)]
#[path = "application_backup_tests.rs"]
mod tests;
