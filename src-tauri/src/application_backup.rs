use crate::personal_artwork;
use crate::state::{AppSettings, AppState, ScheduledBackupRetentionPolicy};
use coldshelf_core::model::ProgressReporter;
use coldshelf_core::ColdShelfCatalog;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};

const FORMAT_VERSION: u32 = 1;
const MAX_CATALOG: u64 = 512 * 1024 * 1024;
const MAX_ARTWORK: u64 = 10 * 1024 * 1024;
const MAX_TOTAL: u64 = 2 * 1024 * 1024 * 1024;
const MAX_MANIFEST: u64 = 1024 * 1024;
const MAX_SETTINGS: u64 = 4 * 1024 * 1024;
pub const LOW_SPACE_WARNING_BYTES: u64 = 1024 * 1024 * 1024;
pub const BACKUP_SPACE_HEADROOM_BYTES: u64 = 16 * 1024 * 1024;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum BackupEncryptionState {
    #[default]
    Unencrypted,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct BackupPreview {
    pub format_version: u32,
    pub encryption_state: BackupEncryptionState,
    pub file_count: usize,
    pub personal_artwork_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_bytes: u64,
    pub inaccessible_paths: Vec<PathBuf>,
    pub source_blake3: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct BackupRecoveryRehearsal {
    pub preview: BackupPreview,
    pub sqlite_integrity_ok: bool,
    pub catalog_schema_compatible: bool,
    pub catalog_game_count: usize,
    pub shelf_archive_count: usize,
    pub personal_game_count: usize,
    pub verified_save_location_count: usize,
    pub print_design_count: usize,
    pub personal_artwork_verified_count: usize,
    pub settings_valid: bool,
    pub accounts_excluded: bool,
    pub scheduling_disabled_after_restore: bool,
    pub live_data_untouched: bool,
    pub rehearsal_output_dir: Option<PathBuf>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub live_data_free_bytes: Option<u64>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub estimated_restore_required_bytes: u64,
    pub sufficient_space_for_restore: Option<bool>,
    pub warnings: Vec<String>,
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

#[tauri::command]
pub async fn rehearse_application_backup_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
    output_dir: Option<PathBuf>,
) -> Result<BackupRecoveryRehearsal, String> {
    let base = state.base_dir();
    let catalog = state.catalog_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let reporter = crate::commands::TauriTaskProgressReporter::new(app, "app_backup");
        rehearse_recovery(
            &path,
            Some(&base),
            Some(&catalog),
            output_dir.as_deref(),
            Some(&reporter),
        )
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

fn regular_file_size(path: &Path) -> u64 {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_file() => meta.len(),
        _ => 0,
    }
}

/// Estimates uncompressed bytes of application data (catalog, WAL, settings, and personal artwork).
pub fn estimate_application_data_bytes(base: &Path, catalog_path: &Path) -> u64 {
    let mut total = regular_file_size(catalog_path);
    if let Some(file_name) = catalog_path.file_name().and_then(|name| name.to_str()) {
        let wal = catalog_path.with_file_name(format!("{file_name}-wal"));
        total = total.saturating_add(regular_file_size(&wal));
    }
    total = total.saturating_add(regular_file_size(&base.join("settings.json")));
    let artwork_dir = base.join("personal_artwork");
    if let Ok(entries) = fs::read_dir(&artwork_dir) {
        for entry in entries.flatten() {
            if let Ok(ft) = entry.file_type() {
                if ft.is_file() {
                    if let Ok(meta) = entry.metadata() {
                        total = total.saturating_add(meta.len());
                    }
                }
            }
        }
    }
    total
}

/// Returns the estimated backup output size plus safety headroom.
pub fn required_backup_space_bytes(estimated_bytes: u64) -> u64 {
    estimated_bytes.saturating_add(BACKUP_SPACE_HEADROOM_BYTES)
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
    create_with_progress_and_space_check(
        base,
        catalog_path,
        settings,
        destination,
        progress,
        coldshelf_core::try_free_bytes_for_path,
    )
}

pub(crate) fn create_with_progress_and_space_check<F>(
    base: &Path,
    catalog_path: &Path,
    settings: &AppSettings,
    destination: &Path,
    progress: Option<&dyn ProgressReporter>,
    free_space_fn: F,
) -> Result<(), String>
where
    F: FnOnce(&Path) -> Option<u64>,
{
    let parent = destination
        .parent()
        .ok_or("Backup destination has no parent")?;
    if !parent.is_dir() {
        return Err("Backup destination directory does not exist".into());
    }
    let estimated_bytes = estimate_application_data_bytes(base, catalog_path);
    let required_bytes = required_backup_space_bytes(estimated_bytes);
    if let Some(available_bytes) = free_space_fn(parent) {
        if available_bytes < required_bytes {
            return Err(format!(
                "Insufficient free space in backup destination: need at least {required_bytes} bytes, only {available_bytes} bytes available."
            ));
        }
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
    safe_settings.scheduled_backup_retention = ScheduledBackupRetentionPolicy::default();
    safe_settings.periodic_verification.enabled = false;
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
    let personal_artwork_count = files
        .keys()
        .filter(|name| name.starts_with("personal_artwork/"))
        .count();
    let preview = BackupPreview {
        format_version: manifest.format_version,
        encryption_state: BackupEncryptionState::Unencrypted,
        file_count: files.len(),
        personal_artwork_count,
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

fn ensure_safe_empty_rehearsal_dir(
    output_dir: &Path,
    live_base: Option<&Path>,
) -> Result<PathBuf, String> {
    let meta = fs::symlink_metadata(output_dir)
        .map_err(|e| format!("Rehearsal output folder is unavailable: {e}"))?;
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        return Err("Rehearsal output path must be an existing regular directory".to_owned());
    }
    let canonical_output = fs::canonicalize(output_dir)
        .map_err(|e| format!("Cannot resolve rehearsal output folder: {e}"))?;
    if let Some(base) = live_base {
        if base.exists() {
            let canonical_base = fs::canonicalize(base)
                .map_err(|e| format!("Cannot resolve live application folder: {e}"))?;
            if canonical_output.starts_with(&canonical_base)
                || canonical_base.starts_with(&canonical_output)
            {
                return Err(
                    "Rehearsal output folder must be separate from the live ColdShelf data folder."
                        .to_owned(),
                );
            }
        }
    }
    let mut entries = fs::read_dir(&canonical_output)
        .map_err(|e| format!("Cannot inspect rehearsal output folder: {e}"))?;
    if entries.next().is_some() {
        return Err(
            "Rehearsal output folder must be empty so existing files are never overwritten."
                .to_owned(),
        );
    }
    Ok(canonical_output)
}

/// Rehearses restoring an application backup in an isolated sandbox (and optionally writes to an empty disposable folder)
/// without modifying live application data.
pub fn rehearse_recovery(
    source: &Path,
    live_base: Option<&Path>,
    live_catalog: Option<&Path>,
    rehearsal_output_dir: Option<&Path>,
    progress: Option<&dyn ProgressReporter>,
) -> Result<BackupRecoveryRehearsal, String> {
    rehearse_recovery_with_space_check(
        source,
        live_base,
        live_catalog,
        rehearsal_output_dir,
        progress,
        coldshelf_core::try_free_bytes_for_path,
    )
}

pub(crate) fn rehearse_recovery_with_space_check<F>(
    source: &Path,
    live_base: Option<&Path>,
    live_catalog: Option<&Path>,
    rehearsal_output_dir: Option<&Path>,
    progress: Option<&dyn ProgressReporter>,
    free_space_fn: F,
) -> Result<BackupRecoveryRehearsal, String>
where
    F: FnOnce(&Path) -> Option<u64>,
{
    if let Some(reporter) = progress {
        reporter.on_progress("rehearsing_app_backup", 0, 4, "verify");
    }
    let verified = verify_and_stage_with_progress(source, None, progress)?;
    let stage_path = verified.stage.path();
    let staged_catalog = stage_path.join("catalog.sqlite");
    if let Some(reporter) = progress {
        reporter.on_progress("rehearsing_app_backup", 1, 4, "catalog.sqlite");
    }
    let summary = ColdShelfCatalog::rehearse_snapshot(&staged_catalog).map_err(|e| e.to_string())?;

    let sandbox_dir = stage_path.join("rehearsal-sandbox");
    fs::create_dir_all(&sandbox_dir).map_err(|e| e.to_string())?;
    let sandbox_catalog = sandbox_dir.join("catalog.sqlite");
    fs::copy(&staged_catalog, &sandbox_catalog).map_err(|e| e.to_string())?;
    {
        let opened = ColdShelfCatalog::open(&sandbox_catalog).map_err(|e| e.to_string())?;
        opened.checkpoint_for_restore().map_err(|e| e.to_string())?;
    }

    if let Some(reporter) = progress {
        reporter.on_progress("rehearsing_app_backup", 2, 4, "personal_artwork");
    }
    let mut artwork_verified = 0usize;
    let staged_artwork = stage_path.join("personal_artwork");
    if staged_artwork.exists() {
        let sandbox_artwork = sandbox_dir.join("personal_artwork");
        for item in fs::read_dir(&staged_artwork).map_err(|e| e.to_string())? {
            let item = item.map_err(|e| e.to_string())?;
            if !item.file_type().map_err(|e| e.to_string())?.is_file() {
                return Err("Invalid staged artwork entry during rehearsal".to_owned());
            }
            let bytes = fs::read(item.path()).map_err(|e| e.to_string())?;
            let token = personal_artwork::store(&sandbox_artwork, &bytes)?;
            if token.strip_prefix("personal-artwork:") != item.file_name().to_str() {
                return Err("Staged artwork hash does not match filename".to_owned());
            }
            artwork_verified += 1;
        }
    }

    let mut clean_settings = verified.settings.clone();
    clean_settings.scheduled_backup_dir = None;
    clean_settings.scheduled_backup_retention = ScheduledBackupRetentionPolicy::default();
    clean_settings.periodic_verification.enabled = false;
    let clean_settings_bytes =
        serde_json::to_vec_pretty(&clean_settings).map_err(|e| e.to_string())?;
    let _: AppSettings = serde_json::from_slice(&clean_settings_bytes).map_err(|e| e.to_string())?;

    let validated_output_dir = match rehearsal_output_dir {
        Some(dir) => {
            let target = ensure_safe_empty_rehearsal_dir(dir, live_base)?;
            if let Some(reporter) = progress {
                reporter.on_progress("rehearsing_app_backup", 3, 4, "export");
            }
            fs::copy(&staged_catalog, target.join("catalog.sqlite")).map_err(|e| e.to_string())?;
            fs::write(target.join("settings.json"), &clean_settings_bytes)
                .map_err(|e| e.to_string())?;
            if staged_artwork.exists() {
                let out_artwork = target.join("personal_artwork");
                fs::create_dir_all(&out_artwork).map_err(|e| e.to_string())?;
                for item in fs::read_dir(&staged_artwork).map_err(|e| e.to_string())? {
                    let item = item.map_err(|e| e.to_string())?;
                    fs::copy(item.path(), out_artwork.join(item.file_name()))
                        .map_err(|e| e.to_string())?;
                }
            }
            let summary_json = serde_json::json!({
                "source": source.display().to_string(),
                "sourceBlake3": verified.preview.source_blake3,
                "formatVersion": verified.preview.format_version,
                "encryptionState": verified.preview.encryption_state,
                "sqliteIntegrityOk": summary.integrity_ok,
                "catalogGameCount": summary.owned_game_count,
                "shelfArchiveCount": summary.shelf_archive_count,
                "personalGameCount": summary.personal_game_count,
                "verifiedSaveLocationCount": summary.verified_save_location_count,
                "printDesignCount": summary.print_design_count,
                "personalArtworkVerifiedCount": artwork_verified,
                "accountsExcluded": verified.settings.linked_accounts.is_empty(),
                "schedulingDisabledAfterRestore": clean_settings.scheduled_backup_dir.is_none()
                    && !clean_settings.scheduled_backup_retention.enabled,
            });
            fs::write(
                target.join("rehearsal-summary.json"),
                serde_json::to_vec_pretty(&summary_json).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            Some(target)
        }
        None => None,
    };

    let live_data_bytes = match (live_base, live_catalog) {
        (Some(base), Some(catalog)) => estimate_application_data_bytes(base, catalog),
        (Some(base), None) => estimate_application_data_bytes(base, &base.join("catalog.sqlite")),
        _ => 0,
    };
    let archive_file_bytes = match fs::metadata(source) {
        Ok(meta) => meta.len(),
        Err(err) if err.kind() == ErrorKind::NotFound => 0,
        Err(_) => 0,
    };
    let estimated_restore_required_bytes = live_data_bytes
        .saturating_add(verified.preview.total_bytes)
        .saturating_add(archive_file_bytes)
        .saturating_add(BACKUP_SPACE_HEADROOM_BYTES);
    let live_data_free_bytes = live_base.and_then(free_space_fn);
    let sufficient_space_for_restore =
        live_data_free_bytes.map(|free| free >= estimated_restore_required_bytes);

    let mut warnings = Vec::new();
    if sufficient_space_for_restore == Some(false) {
        warnings.push(format!(
            "Live application data drive has {} bytes available, below the estimated {} bytes needed for a safe restore with safety backup.",
            live_data_free_bytes.unwrap_or(0),
            estimated_restore_required_bytes
        ));
    }
    if !verified.preview.inaccessible_paths.is_empty() {
        warnings.push(format!(
            "{} configured game or archive folder path(s) do not exist on this computer.",
            verified.preview.inaccessible_paths.len()
        ));
    }

    if let Some(reporter) = progress {
        reporter.on_progress("rehearsing_app_backup", 4, 4, "done");
    }

    Ok(BackupRecoveryRehearsal {
        preview: verified.preview,
        sqlite_integrity_ok: summary.integrity_ok,
        catalog_schema_compatible: true,
        catalog_game_count: summary.owned_game_count,
        shelf_archive_count: summary.shelf_archive_count,
        personal_game_count: summary.personal_game_count,
        verified_save_location_count: summary.verified_save_location_count,
        print_design_count: summary.print_design_count,
        personal_artwork_verified_count: artwork_verified,
        settings_valid: true,
        accounts_excluded: verified.settings.linked_accounts.is_empty(),
        scheduling_disabled_after_restore: clean_settings.scheduled_backup_dir.is_none()
            && !clean_settings.scheduled_backup_retention.enabled,
        live_data_untouched: true,
        rehearsal_output_dir: validated_output_dir,
        live_data_free_bytes,
        estimated_restore_required_bytes,
        sufficient_space_for_restore,
        warnings,
    })
}

#[cfg(test)]
#[path = "application_backup_tests.rs"]
mod tests;
