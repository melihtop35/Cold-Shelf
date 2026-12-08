use super::recovery::{
    probe_filesystem_recovery_with_override, write_operation_plan, BeginRestoreOperation,
    OperationPlan, PendingRestoreOperation, PlannedRestoreFile, RecoveryProbeOverride,
    RestoreFaultHook, RestoreHookPoint, RestoreOperationStage, RestoreRecoveryPreflight,
    RestoreRecoveryStrategy,
};
use super::VolumeSource;
use crate::cloud_conflict::{detect_cloud_conflicts, CloudConflictContext, CloudConflictReport};
use crate::error::{ColdShelfError, Result};
use crate::manifest::{ArchiveManifest, SaveSet};
use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub(crate) const MAX_MANIFEST: u64 = 4 * 1024 * 1024;
pub(crate) const MAX_FILE: u64 = 10 * 1024 * 1024 * 1024;
pub(crate) const MAX_FILES: usize = 10_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SaveSetSummary {
    pub source: String,
    pub is_directory: bool,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub file_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SaveRestorePreview {
    pub source: String,
    pub target: PathBuf,
    pub files: Vec<String>,
    pub conflicts: Vec<String>,
    pub steam_cloud_path: bool,
    pub token: String,
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub cloud_report: Option<CloudConflictReport>,
    pub recovery: RestoreRecoveryPreflight,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SaveRestoreResult {
    pub safety_directory: Option<PathBuf>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub restored_files: usize,
}

fn invalid(message: impl Into<String>) -> ColdShelfError {
    ColdShelfError::InvalidPath(message.into())
}

pub(crate) fn matches_steam_cloud_path(target: &Path, app_id: &str) -> bool {
    if app_id.is_empty() || !app_id.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    target.ancestors().any(|remote| {
        if !remote.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.eq_ignore_ascii_case("remote")) {
            return false;
        }
        let Some(app) = remote.parent() else { return false };
        let Some(account) = app.parent() else { return false };
        let Some(userdata) = account.parent() else { return false };
        app.file_name().and_then(|name| name.to_str()) == Some(app_id)
            && account.file_name().and_then(|name| name.to_str())
                .is_some_and(|name| !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_digit()))
            && userdata.file_name().and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case("userdata"))
    })
}

fn read_manifest(source: &VolumeSource) -> Result<(ArchiveManifest, Vec<u8>)> {
    let mut bytes = Vec::new();
    let reader: Box<dyn Read + Send> = match source {
        VolumeSource::Directory(root) => {
            let dir = Dir::open_ambient_dir(root, ambient_authority())?;
            Box::new(open_nofollow(&dir, "coldshelf.toml")?.ok_or_else(|| invalid("Archive manifest is missing"))?)
        }
        VolumeSource::Iso(_) => source.open_reader("coldshelf.toml")?,
    };
    reader.take(MAX_MANIFEST + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_MANIFEST {
        return Err(invalid("Save archive manifest is too large"));
    }
    let text = std::str::from_utf8(&bytes).map_err(|e| invalid(e.to_string()))?;
    let manifest = ArchiveManifest::from_toml_str(text)?;
    if manifest.volume.index != 1 {
        return Err(invalid("Save files are only stored in volume 1"));
    }
    Ok((manifest, bytes))
}

pub fn list_save_sets(volume: &Path) -> Result<Vec<SaveSetSummary>> {
    list_save_sets_for_archive(volume, None)
}

pub fn list_save_sets_for_archive(volume: &Path, expected_archive_id: Option<&str>) -> Result<Vec<SaveSetSummary>> {
    let source = VolumeSource::open_path(volume)?;
    let (manifest, _) = read_manifest(&source)?;
    if expected_archive_id.is_some_and(|expected| manifest.archive_id != expected) {
        return Err(invalid("Archive changed; inspect it again"));
    }
    if manifest.extensions.save_sets.len() > MAX_FILES {
        return Err(invalid("Too many save sets"));
    }
    Ok(manifest.extensions.save_sets.iter().map(|set| SaveSetSummary {
        source: set.source.clone(),
        is_directory: set.is_directory,
        file_count: set.files.len(),
    }).collect())
}

pub(crate) fn create_original_directory_from_set(
    set_source: &str,
    is_directory: bool,
) -> Result<PathBuf> {
    if !is_directory {
        return Err(invalid("The original save location is not a directory"));
    }
    let path = PathBuf::from(set_source);
    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err(invalid(
            "The original save directory must be an absolute path without parent traversal",
        ));
    }
    let parent = path
        .parent()
        .ok_or_else(|| invalid("Save target must not be a filesystem root"))?;
    let name = path
        .file_name()
        .ok_or_else(|| invalid("Invalid save target"))?;
    let parent = Dir::open_ambient_dir(parent, ambient_authority())?;
    match parent.create_dir(name) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.into()),
    }
    parent.open_dir_nofollow(name)?;
    Ok(path)
}

pub fn create_original_save_directory(volume: &Path, index: usize, expected_archive_id: &str) -> Result<PathBuf> {
    let source = VolumeSource::open_path(volume)?;
    let (manifest, _) = read_manifest(&source)?;
    if manifest.archive_id != expected_archive_id {
        return Err(invalid("Archive changed; inspect it again"));
    }
    let set = manifest.extensions.save_sets.get(index).ok_or_else(|| invalid("Save set not found"))?;
    create_original_directory_from_set(&set.source, set.is_directory)
}

pub(crate) fn path_parts(path: &str) -> Result<Vec<&str>> {
    if path.is_empty() || path.len() > 4096 || path.contains('\\') {
        return Err(invalid("Invalid saved file path"));
    }
    let parts: Vec<_> = path.split('/').collect();
    if parts.iter().any(|part| {
        let stem = part.split('.').next().unwrap_or("").trim_end_matches(' ').to_uppercase();
        let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
            || ["COM", "LPT"].iter().any(|prefix| {
                stem.strip_prefix(prefix).is_some_and(|suffix| matches!(suffix, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"))
            });
        part.is_empty() || *part == "." || *part == ".." || part.ends_with('.') || part.ends_with(' ')
            || part.chars().any(|c| c <= '\u{1f}' || matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
            || reserved
    }) {
        return Err(invalid(format!("Unsafe saved file path: {path}")));
    }
    Ok(parts)
}

pub(crate) fn open_parent(root: &Dir, parts: &[&str], create: bool) -> Result<Option<Dir>> {
    let mut dir = root.try_clone()?;
    for part in &parts[..parts.len() - 1] {
        if create {
            match dir.create_dir(part) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        }
        match dir.open_dir_nofollow(part) {
            Ok(next) => dir = next,
            Err(e) if !create && e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(Some(dir))
}

pub(crate) fn open_nofollow(dir: &Dir, name: &str) -> Result<Option<cap_std::fs::File>> {
    let mut options = OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    match dir.open_with(name, &options) {
        Ok(file) => {
            if !file.metadata()?.is_file() {
                return Err(invalid(format!("Not a regular save file: {name}")));
            }
            Ok(Some(file))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub(crate) fn target_dir(path: &Path) -> Result<Dir> {
    let absolute = std::path::absolute(path)?;
    let parent = absolute.parent().ok_or_else(|| invalid("Save target must not be a filesystem root"))?;
    let name = absolute.file_name().ok_or_else(|| invalid("Invalid save target"))?;
    Ok(Dir::open_ambient_dir(parent, ambient_authority())?.open_dir_nofollow(name)?)
}

fn source_reader(source: &VolumeSource, path: &str) -> Result<Box<dyn Read + Send>> {
    let name = path.strip_prefix(".coldshelf/extras/").ok_or_else(|| invalid("Invalid save extra path"))?;
    if !name.starts_with("save-") || !name.ends_with(".bin") || name.contains('/') || name.contains('\\') {
        return Err(invalid("Invalid save extra name"));
    }
    match source {
        VolumeSource::Directory(root) => {
            let dir = Dir::open_ambient_dir(root, ambient_authority())?
                .open_dir_nofollow(".coldshelf")?.open_dir_nofollow("extras")?;
            Ok(Box::new(open_nofollow(&dir, name)?.ok_or_else(|| invalid("Save extra is missing"))?))
        }
        VolumeSource::Iso(_) => source.open_reader(path),
    }
}

struct Prepared {
    stage: tempfile::TempDir,
    target: Dir,
    preview: SaveRestorePreview,
    originals: Vec<Option<blake3::Hash>>,
    file_blake3s: Vec<String>,
    archive_id: String,
}

#[cfg(unix)]
pub(crate) fn hash_directory_identity(dir: &Dir, hash: &mut blake3::Hasher) -> Result<()> {
    use cap_std::fs::MetadataExt;
    let metadata = dir.dir_metadata()?;
    hash.update(&metadata.dev().to_le_bytes());
    hash.update(&metadata.ino().to_le_bytes());
    Ok(())
}

#[cfg(windows)]
pub(crate) fn hash_directory_identity(dir: &Dir, hash: &mut blake3::Hasher) -> Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(dir.as_raw_handle() as _, &mut info) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    hash.update(&info.dwVolumeSerialNumber.to_le_bytes());
    hash.update(&info.nFileIndexHigh.to_le_bytes());
    hash.update(&info.nFileIndexLow.to_le_bytes());
    Ok(())
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn hash_directory_identity(_dir: &Dir, _hash: &mut blake3::Hasher) -> Result<()> {
    Err(invalid("Save restoration is unsupported on this platform"))
}

pub(crate) fn target_hash_and_len(root: &Dir, parts: &[&str]) -> Result<Option<(blake3::Hash, u64)>> {
    let Some(parent) = open_parent(root, parts, false)? else { return Ok(None) };
    let Some(file) = open_nofollow(&parent, parts[parts.len() - 1])? else { return Ok(None) };
    let len = file.metadata()?.len();
    if len > MAX_FILE { return Err(invalid("Existing save exceeds size limit")); }
    let mut reader = file.take(MAX_FILE + 1);
    let mut hash = blake3::Hasher::new();
    let mut bytes = 0u64;
    let mut buffer = [0u8; 65536];
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 { break; }
        bytes += count as u64;
        if bytes > MAX_FILE { return Err(invalid("Existing save exceeds size limit")); }
        hash.update(&buffer[..count]);
    }
    Ok(Some((hash.finalize(), len)))
}

pub(crate) fn target_hash(root: &Dir, parts: &[&str]) -> Result<Option<blake3::Hash>> {
    Ok(target_hash_and_len(root, parts)?.map(|(hash, _)| hash))
}

pub(crate) fn install_new_file(parent: &Dir, temporary: &str, name: &str) -> Result<()> {
    parent.hard_link(temporary, parent, name)?;
    parent.remove_file(temporary)?;
    Ok(())
}

pub(crate) fn displace_existing(parent: &Dir, name: &str, safety: &Dir, displaced_name: &str, expected: blake3::Hash) -> Result<()> {
    parent.rename(name, safety, displaced_name)?;
    if target_hash(safety, &[displaced_name])? != Some(expected) {
        return Err(invalid("Existing save changed during restore; the displaced file was retained in the safety directory"));
    }
    Ok(())
}

fn prepare_with_override(
    volume: &Path,
    index: usize,
    target: &Path,
    cloud_ctx: Option<&CloudConflictContext>,
    probe_override: Option<&RecoveryProbeOverride>,
) -> Result<Prepared> {
    let source = VolumeSource::open_path(volume)?;
    let (manifest, manifest_bytes) = read_manifest(&source)?;
    let set: &SaveSet = manifest.extensions.save_sets.get(index).ok_or_else(|| invalid("Save set not found"))?;
    if set.files.is_empty() || set.files.len() > MAX_FILES || (!set.is_directory && set.files.len() != 1) {
        return Err(invalid("Invalid save set file count"));
    }
    let mut extras = HashMap::new();
    for extra in &manifest.extensions.extras {
        if extras.insert(extra.relative_path.as_str(), extra).is_some() {
            return Err(invalid("Duplicate archive extra"));
        }
    }
    let target_handle = target_dir(target)?;
    let stage = tempfile::tempdir()?;
    let mut hasher = blake3::Hasher::new();
    hasher.update(&manifest_bytes);
    hasher.update(&index.to_le_bytes());
    hasher.update(target.to_string_lossy().as_bytes());
    hash_directory_identity(&target_handle, &mut hasher)?;
    let mut files = Vec::new();
    let mut file_blake3s = Vec::new();
    let mut conflicts = Vec::new();
    let mut originals = Vec::new();
    let mut names = HashSet::new();
    let mut used_extras = HashSet::new();
    let mut total_size = 0u64;
    let mut conflict_bytes = 0u64;
    for (number, file) in set.files.iter().enumerate() {
        let parts = path_parts(&file.relative_path)?;
        let name_key = if cfg!(windows) { file.relative_path.to_lowercase() } else { file.relative_path.clone() };
        if !names.insert(name_key) || !used_extras.insert(&file.extra_path) {
            return Err(invalid("Duplicate saved file or archive extra"));
        }
        let entry = extras.get(file.extra_path.as_str()).ok_or_else(|| invalid("Save extra metadata is missing"))?;
        if entry.size_bytes > MAX_FILE {
            return Err(invalid("Save file exceeds size limit"));
        }
        total_size = total_size.checked_add(entry.size_bytes).ok_or_else(|| invalid("Save set is too large"))?;
        if total_size > MAX_FILE { return Err(invalid("Save set exceeds size limit")); }
        let mut reader = source_reader(&source, &file.extra_path)?.take(entry.size_bytes + 1);
        let mut output = std::fs::File::create(stage.path().join(number.to_string()))?;
        let mut digest = blake3::Hasher::new();
        let mut buffer = [0u8; 65536];
        let mut total = 0u64;
        loop {
            let n = reader.read(&mut buffer)?;
            if n == 0 { break; }
            total += n as u64;
            digest.update(&buffer[..n]);
            output.write_all(&buffer[..n])?;
        }
        let actual_hex = digest.finalize().to_hex().to_string();
        if total != entry.size_bytes || actual_hex != entry.blake3 {
            return Err(invalid(format!("Save checksum mismatch: {}", file.relative_path)));
        }
        output.sync_all()?;
        hasher.update(&(file.relative_path.len() as u64).to_le_bytes());
        hasher.update(file.relative_path.as_bytes());
        let original_info = target_hash_and_len(&target_handle, &parts)?;
        let original = original_info.map(|(h, _)| h);
        if let Some((hash, len)) = original_info {
            conflicts.push(file.relative_path.clone());
            conflict_bytes = conflict_bytes.saturating_add(len);
            hasher.update(b"existing");
            hasher.update(hash.as_bytes());
        } else { hasher.update(b"missing"); }
        originals.push(original);
        file_blake3s.push(actual_hex);
        files.push(file.relative_path.clone());
    }
    let mut sorted: Vec<_> = if cfg!(windows) { files.iter().map(|path| path.to_lowercase()).collect() } else { files.clone() };
    sorted.sort();
    if sorted.windows(2).any(|pair| pair[1].starts_with(&(pair[0].clone() + "/"))) {
        return Err(invalid("A saved file overlaps another file's directory"));
    }
    let steam_cloud_path = manifest.game.store == crate::model::StoreKind::Steam
        && matches_steam_cloud_path(target, &manifest.game.store_app_id);
    let cloud_report = cloud_ctx.map(|base_ctx| {
        let mut ctx = base_ctx.clone();
        ctx.title = manifest.game.title.clone();
        ctx.store = manifest.game.store;
        ctx.store_app_id = manifest.game.store_app_id.clone();
        ctx.install_dir_name = Path::new(&manifest.game.original_install_dir)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_owned();
        if ctx.original_install_dir.is_none() {
            ctx.original_install_dir = Some(PathBuf::from(&manifest.game.original_install_dir));
        }
        ctx.target = target.to_path_buf();
        ctx.restore_files = files.clone();
        ctx.steam_cloud_path = steam_cloud_path;
        detect_cloud_conflicts(&ctx)
    });
    let recovery = probe_filesystem_recovery_with_override(
        target,
        total_size.saturating_add(conflict_bytes),
        conflict_bytes,
        true,
        probe_override,
    );
    Ok(Prepared { stage, target: target_handle, preview: SaveRestorePreview {
        source: set.source.clone(), target: target.to_path_buf(), files, conflicts,
        steam_cloud_path,
        token: hasher.finalize().to_hex().to_string(),
        cloud_report,
        recovery,
    }, originals, file_blake3s, archive_id: manifest.archive_id })
}

pub fn preview_save_restore(volume: &Path, index: usize, target: &Path) -> Result<SaveRestorePreview> {
    preview_save_restore_with_context(volume, index, target, &CloudConflictContext::default())
}

pub fn preview_save_restore_with_context(
    volume: &Path,
    index: usize,
    target: &Path,
    context: &CloudConflictContext,
) -> Result<SaveRestorePreview> {
    Ok(prepare_with_override(volume, index, target, Some(context), None)?.preview)
}

pub fn preview_save_restore_with_override(
    volume: &Path,
    index: usize,
    target: &Path,
    probe_override: Option<&RecoveryProbeOverride>,
) -> Result<SaveRestorePreview> {
    Ok(prepare_with_override(volume, index, target, None, probe_override)?.preview)
}

pub(crate) struct CommitSaveArgs<'a> {
    pub root: &'a Dir,
    pub target: &'a Path,
    pub stage: &'a Path,
    pub files: &'a [String],
    pub file_blake3s: &'a [String],
    pub conflicts: &'a [String],
    pub originals: &'a [Option<blake3::Hash>],
    pub recovery: &'a RestoreRecoveryPreflight,
    pub source: &'a Path,
    pub archive_id: Option<&'a str>,
    pub save_set_index: usize,
    pub save_source_kind: &'a str,
    pub journal_base: Option<&'a Path>,
    pub hook: Option<&'a dyn RestoreFaultHook>,
}

pub(crate) fn commit_staged_save_restore_with_recovery(
    args: CommitSaveArgs<'_>,
) -> Result<SaveRestoreResult> {
    let CommitSaveArgs {
        root,
        target,
        stage,
        files,
        file_blake3s,
        conflicts,
        originals,
        recovery,
        source,
        archive_id,
        save_set_index,
        save_source_kind,
        journal_base,
        hook,
    } = args;

    if recovery.has_sufficient_space == Some(false) {
        return Err(ColdShelfError::InsufficientSpace {
            target_path: target.display().to_string(),
            required_bytes: recovery.required_bytes,
            available_bytes: recovery.available_bytes.unwrap_or(0),
            estimated_payload_bytes: recovery.required_bytes,
            estimated_parity_bytes: 0,
            metadata_margin_bytes: 0,
        });
    }
    if !recovery.supports_rollback || !recovery.supports_hard_links {
        return Err(ColdShelfError::UnsupportedRecovery {
            reason: recovery
                .unsupported_reason
                .clone()
                .unwrap_or_else(|| "Target filesystem does not support safe save restore".to_owned()),
        });
    }

    let op_id = Uuid::new_v4().to_string();
    let ws_name = format!(".coldshelf-op-{op_id}");
    let workspace = target.join(&ws_name);
    let op_stage_dir = workspace.join("stage");
    fs::create_dir_all(&op_stage_dir)?;

    let mut planned_files = Vec::with_capacity(files.len());
    for (number, rel_path) in files.iter().enumerate() {
        let dst_stage = op_stage_dir.join(rel_path);
        if let Some(parent) = dst_stage.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut src_file = fs::File::open(stage.join(number.to_string()))?;
        let mut out_file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dst_stage)?;
        std::io::copy(&mut src_file, &mut out_file)?;
        out_file.sync_all()?;

        planned_files.push(PlannedRestoreFile {
            rel_path: rel_path.clone(),
            expected_blake3: file_blake3s
                .get(number)
                .cloned()
                .unwrap_or_default(),
            existed_before: originals[number].is_some(),
            original_blake3: originals[number].map(|h| h.to_hex().to_string()),
            original_size_bytes: None,
        });
    }

    let created_dirs = super::recovery::collect_missing_dirs_deepest_first(
        target,
        files.iter().map(String::as_str),
    );
    let plan = OperationPlan {
        version: 1,
        operation_id: op_id.clone(),
        kind: "save".to_owned(),
        archive_id: archive_id.map(str::to_owned),
        destination: std::path::absolute(target).unwrap_or_else(|_| target.to_path_buf()),
        destination_existed_before: true,
        created_dirs,
        files: planned_files,
        store_files: Vec::new(),
    };
    write_operation_plan(&workspace, &plan)?;

    let safety_name = format!(".coldshelf-save-safety-{}", Uuid::new_v4());
    let safety_path = if conflicts.is_empty() {
        None
    } else {
        Some(target.join(&safety_name))
    };

    let mut pending = if let Some(base) = journal_base {
        let mut p = PendingRestoreOperation::begin(
            base,
            BeginRestoreOperation {
                id: op_id.clone(),
                kind: "save".to_owned(),
                source: source.to_path_buf(),
                target: target.to_path_buf(),
                strategy: RestoreRecoveryStrategy::BackupAndRollback,
                archive_id: archive_id.map(str::to_owned),
                save_set_index: Some(save_set_index),
                save_source_kind: Some(save_source_kind.to_owned()),
                workspace_dir: Some(workspace.clone()),
                safety_dir: safety_path.clone(),
                destination_existed_before: true,
                verify_extracted_files: true,
                register_with_store: false,
                filesystem_type: recovery.filesystem_type.clone(),
                recovery_supported: true,
                unsupported_reason: None,
            },
        )?;
        let count = files.len();
        p.update(|rec| {
            rec.stage = RestoreOperationStage::StagedVerified;
            rec.total_files = count;
            rec.staged_files = count;
        })?;
        Some(p)
    } else {
        None
    };

    if let Some(h) = hook {
        if let Err(err) = h.on_point(&RestoreHookPoint::AfterStagedVerified) {
            if let Some(mut p) = pending {
                let _ = p.record_failure(&err.to_string());
            } else {
                let _ = fs::remove_dir_all(&workspace);
            }
            return Err(err);
        }
    }

    let safety = if conflicts.is_empty() {
        None
    } else {
        root.create_dir(&safety_name)?;
        Some(root.open_dir_nofollow(&safety_name)?)
    };

    if let Some(ref mut p) = pending {
        let _ = p.update(|rec| {
            rec.stage = RestoreOperationStage::Installing;
        });
    }

    let backup_root = workspace.join("backup");
    let install = (|| -> Result<()> {
        for (number, path) in files.iter().enumerate() {
            if originals[number].is_none() {
                continue;
            }
            let parts = path_parts(path)?;
            let parent = open_parent(root, &parts, false)?
                .ok_or_else(|| invalid("Existing save disappeared"))?;
            let old = open_nofollow(&parent, parts[parts.len() - 1])?
                .ok_or_else(|| invalid("Existing save disappeared"))?;
            let safety_dir = safety
                .as_ref()
                .ok_or_else(|| invalid("Safety directory is missing"))?;
            let backup_parent = open_parent(safety_dir, &parts, true)?
                .ok_or_else(|| invalid("Safety parent directory is missing"))?;
            let mut backup = backup_parent.open_with(
                parts[parts.len() - 1],
                OpenOptions::new().write(true).create_new(true),
            )?;
            if io::copy(&mut old.take(MAX_FILE + 1), &mut backup)? > MAX_FILE {
                return Err(invalid("Existing save exceeds size limit"));
            }
            backup.sync_all()?;
            drop(backup);
            if target_hash(safety_dir, &parts)? != originals[number]
                || target_hash(root, &parts)? != originals[number]
            {
                return Err(invalid("Existing save changed"));
            }
        }
        let displaced_name_dir = format!(".coldshelf-displaced-{}", Uuid::new_v4());
        let displaced = if let Some(safety) = &safety {
            safety.create_dir(&displaced_name_dir)?;
            Some(safety.open_dir_nofollow(&displaced_name_dir)?)
        } else {
            None
        };
        for (number, path) in files.iter().enumerate() {
            if let Some(h) = hook {
                h.on_point(&RestoreHookPoint::BeforeBackupFile {
                    rel_path: path.clone(),
                    file_index: number,
                })?;
            }
            let parts = path_parts(path)?;
            if target_hash(root, &parts)? != originals[number] {
                return Err(invalid("Target changed after preview"));
            }
            let parent = open_parent(root, &parts, true)?
                .ok_or_else(|| invalid("Target parent directory is missing"))?;
            let name = parts[parts.len() - 1];
            let temp_name = format!(".coldshelf-save-{}", Uuid::new_v4());
            let staged_src = op_stage_dir.join(path);
            let write = (|| -> Result<()> {
                let mut temp = parent.open_with(
                    &temp_name,
                    OpenOptions::new().write(true).create_new(true),
                )?;
                let mut input = std::fs::File::open(&staged_src)?;
                io::copy(&mut input, &mut temp)?;
                temp.sync_all()?;
                drop(temp);
                if let Some(expected) = originals[number] {
                    let displaced = displaced
                        .as_ref()
                        .ok_or_else(|| invalid("Displaced directory is missing"))?;
                    let displaced_name = number.to_string();
                    displace_existing(&parent, name, displaced, &displaced_name, expected)?;
                    // Link displaced original into recovery workspace/backup/<rel_path>
                    let ws_bkp = backup_root.join(path);
                    if let Some(bkp_parent) = ws_bkp.parent() {
                        fs::create_dir_all(bkp_parent)?;
                    }
                    let displaced_disk = target
                        .join(&safety_name)
                        .join(&displaced_name_dir)
                        .join(&displaced_name);
                    if fs::hard_link(&displaced_disk, &ws_bkp).is_err() {
                        fs::copy(&displaced_disk, &ws_bkp)?;
                    }
                    if let Some(ref mut p) = pending {
                        let _ = p.update(|rec| {
                            rec.backed_up_files += 1;
                        });
                    }
                }
                if let Some(h) = hook {
                    h.on_point(&RestoreHookPoint::AfterBackupBeforeInstall {
                        rel_path: path.clone(),
                        file_index: number,
                    })?;
                }
                install_new_file(&parent, &temp_name, name)?;
                let _ = fs::remove_file(&staged_src);
                Ok(())
            })();
            if let Err(error) = write {
                match parent.remove_file(&temp_name) {
                    Ok(()) => {}
                    Err(cleanup) if cleanup.kind() == io::ErrorKind::NotFound => {}
                    Err(cleanup) => {
                        return Err(invalid(format!(
                            "{error}; temporary file cleanup failed: {cleanup}"
                        )))
                    }
                }
                return Err(error);
            }
            if let Some(ref mut p) = pending {
                let _ = p.update(|rec| {
                    rec.installed_files = number + 1;
                });
            }
            if let Some(h) = hook {
                h.on_point(&RestoreHookPoint::AfterInstallFile {
                    rel_path: path.clone(),
                    file_index: number,
                })?;
            }
        }
        Ok(())
    })();

    if let Err(error) = install {
        let message = format!(
            "Save restore may be partial; safety copy: {}. Error: {error}",
            if safety.is_some() {
                target.join(&safety_name).display().to_string()
            } else {
                "none (no existing files)".into()
            }
        );
        if let Some(mut p) = pending {
            let _ = p.record_failure(&message);
        } else {
            let _ = fs::remove_dir_all(&workspace);
        }
        return Err(invalid(message));
    }

    let _ = fs::remove_dir_all(&workspace);
    if let Some(p) = pending {
        p.complete()?;
    }
    Ok(SaveRestoreResult {
        safety_directory: safety.map(|_| target.join(safety_name)),
        restored_files: files.len(),
    })
}

pub fn restore_save_set(volume: &Path, index: usize, target: &Path, expected_token: &str) -> Result<SaveRestoreResult> {
    restore_save_set_with_recovery(volume, index, target, expected_token, None, None, None)
}

pub fn restore_save_set_with_journal(
    volume: &Path,
    index: usize,
    target: &Path,
    expected_token: &str,
    journal_base: &Path,
) -> Result<SaveRestoreResult> {
    restore_save_set_with_recovery(
        volume,
        index,
        target,
        expected_token,
        Some(journal_base),
        None,
        None,
    )
}

pub fn restore_save_set_with_recovery(
    volume: &Path,
    index: usize,
    target: &Path,
    expected_token: &str,
    journal_base: Option<&Path>,
    hook: Option<&dyn RestoreFaultHook>,
    probe_override: Option<&RecoveryProbeOverride>,
) -> Result<SaveRestoreResult> {
    let prepared = prepare_with_override(volume, index, target, None, probe_override)?;
    if prepared.preview.token != expected_token {
        return Err(invalid("Save archive or target changed after preview; inspect again"));
    }
    commit_staged_save_restore_with_recovery(CommitSaveArgs {
        root: &prepared.target,
        target,
        stage: prepared.stage.path(),
        files: &prepared.preview.files,
        file_blake3s: &prepared.file_blake3s,
        conflicts: &prepared.preview.conflicts,
        originals: &prepared.originals,
        recovery: &prepared.preview.recovery,
        source: volume,
        archive_id: Some(&prepared.archive_id),
        save_set_index: index,
        save_source_kind: "archive",
        journal_base,
        hook,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_only_matching_steam_userdata_remote_layout() {
        let target = PathBuf::from("steam").join("userdata").join("123").join("456").join("remote");
        assert!(matches_steam_cloud_path(&target, "456"));
        assert!(matches_steam_cloud_path(&target.join("profiles"), "456"));
        assert!(!matches_steam_cloud_path(&target, "789"));
        assert!(!matches_steam_cloud_path(&target, "../456"));
        assert!(!matches_steam_cloud_path(&PathBuf::from("userdata").join("not-account").join("456").join("remote"), "456"));
        assert!(!matches_steam_cloud_path(&target.parent().unwrap().join("local"), "456"));
    }

    #[test]
    fn refuses_unsafe_relative_paths() {
        for path in ["", "../save", "folder/../../save", "/absolute", "C:/save", "folder\\save", "folder//save", "folder./save", "CON.txt", "aux /slot", "lpt¹.sav", "file?.sav", "bad\u{1}name"] {
            assert!(path_parts(path).is_err(), "{path}");
        }
        assert!(path_parts("profile/slot.sav").is_ok());
    }

    #[test]
    fn refuses_to_replace_file_created_after_check() {
        let temp = tempfile::tempdir().unwrap();
        let root = Dir::open_ambient_dir(temp.path(), ambient_authority()).unwrap();
        std::fs::write(temp.path().join("staged"), b"archived").unwrap();
        std::fs::write(temp.path().join("save"), b"new progress").unwrap();
        assert!(install_new_file(&root, "staged", "save").is_err());
        assert_eq!(std::fs::read(temp.path().join("save")).unwrap(), b"new progress");
    }

    #[test]
    fn retains_file_changed_immediately_before_displacement() {
        let temp = tempfile::tempdir().unwrap();
        let root = Dir::open_ambient_dir(temp.path(), ambient_authority()).unwrap();
        root.create_dir("safety").unwrap();
        let safety = root.open_dir_nofollow("safety").unwrap();
        std::fs::write(temp.path().join("save"), b"new progress").unwrap();
        assert!(displace_existing(&root, "save", &safety, "displaced", blake3::hash(b"old progress")).is_err());
        assert_eq!(std::fs::read(temp.path().join("safety").join("displaced")).unwrap(), b"new progress");
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlinks_in_target() {
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("target");
        let elsewhere = temp.path().join("elsewhere");
        std::fs::create_dir(&target).unwrap();
        std::fs::create_dir(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, target.join("profile")).unwrap();
        let root = target_dir(&target).unwrap();
        assert!(open_parent(&root, &["profile", "slot.sav"], false).is_err());
        std::fs::write(elsewhere.join("slot.sav"), b"outside").unwrap();
        std::os::unix::fs::symlink(elsewhere.join("slot.sav"), target.join("slot.sav")).unwrap();
        assert!(open_nofollow(&root, "slot.sav").is_err());
    }
}
