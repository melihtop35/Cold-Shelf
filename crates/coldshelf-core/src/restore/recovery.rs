//! Durable restore operation journaling, filesystem capability preflight,
//! and safe rollback / resume recovery for game and save restores.

use super::extract::resume_game_operation;
use super::saves::{
    displace_existing, install_new_file, open_nofollow, open_parent, path_parts, target_dir,
};
use super::source::VolumeProvider;
use super::target_resolver::try_free_bytes_for_path;
use crate::error::{ColdShelfError, Result};
use crate::model::ProgressReporter;
use cap_fs_ext::DirExt;
use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::AtomicBool;
use uuid::Uuid;

const DIR: &str = "restore-operations";
const LOCK: &str = "restore-operations.lock";
const PLAN_FILE: &str = "plan.json";
const MAX_RECORD: u64 = 256 * 1024;
const MAX_PLAN_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum RestoreRecoveryStrategy {
    #[default]
    BackupAndRollback,
    DirectReplaceNoRollback,
}

fn default_legacy_strategy() -> RestoreRecoveryStrategy {
    RestoreRecoveryStrategy::DirectReplaceNoRollback
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum RestoreOperationStage {
    #[default]
    Preparing,
    Staging,
    StagedVerified,
    Installing,
    Registering,
    RollingBack,
    Completed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RestoreRecoveryPreflight {
    pub destination: PathBuf,
    pub destination_exists: bool,
    pub filesystem_type: Option<String>,
    pub same_filesystem_staging: bool,
    pub supports_rollback: bool,
    pub supports_resume: bool,
    pub supports_hard_links: bool,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub required_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub available_bytes: Option<u64>,
    pub has_sufficient_space: Option<bool>,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub conflict_bytes: u64,
    pub recommended_strategy: RestoreRecoveryStrategy,
    pub unsupported_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RestoreOperation {
    pub id: String,
    pub kind: String,
    pub source: PathBuf,
    pub target: PathBuf,
    pub started_at: String,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub stage: RestoreOperationStage,
    #[serde(default = "default_legacy_strategy")]
    pub strategy: RestoreRecoveryStrategy,
    #[serde(default)]
    pub archive_id: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(type = "number | null"))]
    pub save_set_index: Option<usize>,
    #[serde(default)]
    pub save_source_kind: Option<String>,
    #[serde(default)]
    pub workspace_dir: Option<PathBuf>,
    #[serde(default)]
    pub safety_dir: Option<PathBuf>,
    #[serde(default)]
    pub destination_existed_before: bool,
    #[serde(default)]
    pub verify_extracted_files: bool,
    #[serde(default)]
    pub register_with_store: bool,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_files: usize,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub staged_files: usize,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub installed_files: usize,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub backed_up_files: usize,
    #[serde(default)]
    pub filesystem_type: Option<String>,
    #[serde(default)]
    pub recovery_supported: bool,
    #[serde(default)]
    pub unsupported_reason: Option<String>,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub can_rollback: bool,
    #[serde(default)]
    pub rollback_reason: Option<String>,
    #[serde(default)]
    pub can_resume: bool,
    #[serde(default)]
    pub resume_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RestoreRecoveryOutcome {
    pub operation_id: String,
    pub action: String,
    pub kind: String,
    pub destination: PathBuf,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub restored_original_files: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub removed_new_files: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub installed_files: usize,
    pub cleaned_workspace: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlannedRestoreFile {
    pub rel_path: String,
    pub expected_blake3: String,
    pub existed_before: bool,
    pub original_blake3: Option<String>,
    pub original_size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlannedStoreFile {
    pub path: PathBuf,
    pub existed_before: bool,
    pub backup_name: String,
    pub original_blake3: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OperationPlan {
    pub version: u32,
    pub operation_id: String,
    pub kind: String,
    pub archive_id: Option<String>,
    pub destination: PathBuf,
    pub destination_existed_before: bool,
    pub created_dirs: Vec<String>,
    pub files: Vec<PlannedRestoreFile>,
    #[serde(default)]
    pub store_files: Vec<PlannedStoreFile>,
}

#[derive(Debug, Clone)]
pub enum RestoreHookPoint {
    AfterPreparing,
    DuringStaging { file_index: usize },
    AfterStagedVerified,
    BeforeBackupFile { rel_path: String, file_index: usize },
    AfterBackupBeforeInstall { rel_path: String, file_index: usize },
    AfterInstallFile { rel_path: String, file_index: usize },
    BeforeStoreRegister,
    DuringRollback { rel_path: String, file_index: usize },
}

pub trait RestoreFaultHook: Send + Sync {
    fn on_point(&self, point: &RestoreHookPoint) -> Result<()>;
}

#[derive(Debug, Clone, Default)]
pub struct RecoveryProbeOverride {
    pub filesystem_type: Option<String>,
    pub read_only: Option<bool>,
    pub supports_hard_links: Option<bool>,
    pub same_filesystem_staging: Option<bool>,
    pub available_bytes: Option<Option<u64>>,
}

#[derive(Debug, Clone)]
struct FsCapabilities {
    filesystem_type: Option<String>,
    read_only: bool,
    supports_hard_links: bool,
    same_filesystem_staging: bool,
    network_or_virtual: bool,
}

fn is_network_or_virtual_fs(fs_name: &str) -> bool {
    let lower = fs_name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "cifs"
            | "smb"
            | "smb2"
            | "smb3"
            | "nfs"
            | "nfs4"
            | "sshfs"
            | "fuse.sshfs"
            | "webdav"
            | "davfs"
            | "rclone"
            | "fuse.rclone"
            | "9p"
            | "virtiofs"
    )
}

fn nearest_existing_ancestor(path: &Path) -> Option<PathBuf> {
    let abs = std::path::absolute(path).ok()?;
    let mut probe = Some(abs.as_path());
    while let Some(cur) = probe {
        if cur.exists() {
            return Some(cur.to_path_buf());
        }
        probe = cur.parent();
    }
    None
}

#[cfg(target_os = "windows")]
fn query_os_fs_capabilities(existing: &Path) -> FsCapabilities {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{GetVolumeInformationW, GetVolumePathNameW};

    const FILE_READ_ONLY_VOLUME: u32 = 0x0008_0000;
    const FILE_SUPPORTS_HARD_LINKS: u32 = 0x0040_0000;

    let wide_path: Vec<u16> = existing
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut vol_root = vec![0u16; 512];
    let has_vol = unsafe {
        GetVolumePathNameW(
            wide_path.as_ptr(),
            vol_root.as_mut_ptr(),
            vol_root.len() as u32,
        )
    };
    let root_ptr = if has_vol != 0 {
        vol_root.as_ptr()
    } else {
        wide_path.as_ptr()
    };

    let mut fs_name_buf = [0u16; 128];
    let mut fs_flags: u32 = 0;
    let ok = unsafe {
        GetVolumeInformationW(
            root_ptr,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut fs_flags,
            fs_name_buf.as_mut_ptr(),
            fs_name_buf.len() as u32,
        )
    };
    if ok == 0 {
        return FsCapabilities {
            filesystem_type: None,
            read_only: false,
            supports_hard_links: true,
            same_filesystem_staging: true,
            network_or_virtual: false,
        };
    }

    let len = fs_name_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(fs_name_buf.len());
    let fs_name = String::from_utf16_lossy(&fs_name_buf[..len]);
    let lower = fs_name.to_ascii_lowercase();
    let supports_hard_links = (fs_flags & FILE_SUPPORTS_HARD_LINKS) != 0
        || matches!(lower.as_str(), "ntfs" | "refs");
    let read_only = (fs_flags & FILE_READ_ONLY_VOLUME) != 0;
    let network_or_virtual = is_network_or_virtual_fs(&fs_name);
    FsCapabilities {
        filesystem_type: (!fs_name.is_empty()).then_some(fs_name),
        read_only,
        supports_hard_links,
        same_filesystem_staging: true,
        network_or_virtual,
    }
}

#[cfg(not(target_os = "windows"))]
fn query_os_fs_capabilities(existing: &Path) -> FsCapabilities {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use sysinfo::Disks;

    let canon = fs::canonicalize(existing).unwrap_or_else(|_| existing.to_path_buf());
    let disks = Disks::new_with_refreshed_list();
    let mut best: Option<(usize, String)> = None;
    for disk in disks.list() {
        let mp = disk.mount_point();
        if canon.starts_with(mp) {
            let len = mp.as_os_str().len();
            if best.as_ref().is_none_or(|(best_len, _)| len > *best_len) {
                let fs_name = disk.file_system().to_string_lossy().into_owned();
                best = Some((len, fs_name));
            }
        }
    }
    let filesystem_type = best.map(|(_, fs)| fs).filter(|s| !s.is_empty());

    let read_only = CString::new(canon.as_os_str().as_bytes())
        .ok()
        .is_some_and(|cstr| unsafe {
            let mut stat: libc::statvfs = std::mem::zeroed();
            libc::statvfs(cstr.as_ptr(), &mut stat) == 0 && (stat.f_flag & libc::ST_RDONLY) != 0
        });

    let lower = filesystem_type
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    let no_hard_links = matches!(
        lower.as_str(),
        "vfat" | "fat" | "fat32" | "msdos" | "exfat"
    );
    let network_or_virtual = is_network_or_virtual_fs(&lower);

    FsCapabilities {
        filesystem_type,
        read_only,
        supports_hard_links: !no_hard_links,
        same_filesystem_staging: true,
        network_or_virtual,
    }
}

/// Strictly read-only preflight probe for target filesystem recovery support and free space.
pub fn probe_filesystem_recovery(
    destination: &Path,
    required_bytes: u64,
    conflict_bytes: u64,
    requires_hard_links: bool,
) -> RestoreRecoveryPreflight {
    probe_filesystem_recovery_with_override(
        destination,
        required_bytes,
        conflict_bytes,
        requires_hard_links,
        None,
    )
}

pub fn probe_filesystem_recovery_with_override(
    destination: &Path,
    required_bytes: u64,
    conflict_bytes: u64,
    requires_hard_links: bool,
    probe_override: Option<&RecoveryProbeOverride>,
) -> RestoreRecoveryPreflight {
    let abs_dest = std::path::absolute(destination).unwrap_or_else(|_| destination.to_path_buf());
    let destination_exists = abs_dest.exists();

    let mut caps = nearest_existing_ancestor(&abs_dest)
        .map(|anc| query_os_fs_capabilities(&anc))
        .unwrap_or(FsCapabilities {
            filesystem_type: None,
            read_only: false,
            supports_hard_links: true,
            same_filesystem_staging: true,
            network_or_virtual: false,
        });

    if let Some(ov) = probe_override {
        if let Some(ref fs_name) = ov.filesystem_type {
            caps.filesystem_type = Some(fs_name.clone());
            caps.network_or_virtual = is_network_or_virtual_fs(fs_name);
        }
        if let Some(ro) = ov.read_only {
            caps.read_only = ro;
        }
        if let Some(hl) = ov.supports_hard_links {
            caps.supports_hard_links = hl;
        }
        if let Some(same_fs) = ov.same_filesystem_staging {
            caps.same_filesystem_staging = same_fs;
        }
    }

    let available_bytes = match probe_override.and_then(|ov| ov.available_bytes) {
        Some(overridden) => overridden,
        None => try_free_bytes_for_path(&abs_dest),
    };
    let has_sufficient_space = if required_bytes == 0 {
        Some(true)
    } else {
        available_bytes.map(|avail| avail >= required_bytes)
    };

    let mut unsupported_reasons = Vec::new();
    if caps.read_only {
        unsupported_reasons.push("Destination filesystem is mounted read-only.".to_owned());
    }
    if caps.network_or_virtual {
        unsupported_reasons.push(format!(
            "Network or virtual filesystem ({}) does not guarantee atomic rename rollback.",
            caps.filesystem_type.as_deref().unwrap_or("unknown")
        ));
    }
    if !caps.same_filesystem_staging {
        unsupported_reasons.push(
            "Staging workspace and destination reside on different filesystems; atomic rename rollback is unsupported."
                .to_owned(),
        );
    }
    if requires_hard_links && !caps.supports_hard_links {
        unsupported_reasons.push(format!(
            "Target filesystem ({}) does not support hard links required for safe save replacement.",
            caps.filesystem_type.as_deref().unwrap_or("unknown")
        ));
    }

    let unsupported_reason = if unsupported_reasons.is_empty() {
        None
    } else {
        Some(unsupported_reasons.join(" "))
    };
    let supports_rollback = unsupported_reason.is_none();
    let supports_resume = supports_rollback;
    let recommended_strategy = if supports_rollback {
        RestoreRecoveryStrategy::BackupAndRollback
    } else {
        RestoreRecoveryStrategy::DirectReplaceNoRollback
    };

    RestoreRecoveryPreflight {
        destination: abs_dest,
        destination_exists,
        filesystem_type: caps.filesystem_type,
        same_filesystem_staging: caps.same_filesystem_staging,
        supports_rollback,
        supports_resume,
        supports_hard_links: caps.supports_hard_links,
        required_bytes,
        available_bytes,
        has_sufficient_space,
        conflict_bytes,
        recommended_strategy,
        unsupported_reason,
    }
}

/// Checks whether two existing paths live on the same underlying filesystem/volume.
pub fn are_on_same_filesystem(a: &Path, b: &Path) -> Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(fs::metadata(a)?.dev() == fs::metadata(b)?.dev())
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        };

        fn volume_serial(path: &Path) -> Result<u32> {
            let dir = Dir::open_ambient_dir(path, ambient_authority())?;
            let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
            if unsafe { GetFileInformationByHandle(dir.as_raw_handle() as _, &mut info) } == 0 {
                return Err(io::Error::last_os_error().into());
            }
            Ok(info.dwVolumeSerialNumber)
        }

        Ok(volume_serial(a)? == volume_serial(b)?)
    }
}

pub(crate) fn is_reparse_or_symlink(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_type().is_symlink() || (meta.file_attributes() & 0x400) != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

pub(crate) fn is_reparse_or_symlink_cap(meta: &cap_std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use cap_std::fs::MetadataExt;
        meta.file_type().is_symlink() || (meta.file_attributes() & 0x400) != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

pub(crate) fn clear_readonly_if_needed_path(target: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(target)?;
    if is_reparse_or_symlink(&meta) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("refusing to alter permissions on link '{}'", target.display()),
        ));
    }
    let mut perms = meta.permissions();
    if perms.readonly() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            perms.set_mode(perms.mode() | 0o200);
        }
        #[cfg(windows)]
        {
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
        }
        fs::set_permissions(target, perms)?;
    }
    Ok(())
}

pub(crate) fn hash_file_blake3(path: &Path) -> Result<String> {
    let meta = fs::symlink_metadata(path)?;
    if is_reparse_or_symlink(&meta) || !meta.is_file() {
        return Err(ColdShelfError::InvalidPath(format!(
            "not a regular file: '{}'",
            path.display()
        )));
    }
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

pub(crate) fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        match File::open(dir) {
            Ok(handle) => match handle.sync_all() {
                Ok(()) => Ok(()),
                Err(err)
                    if matches!(
                        err.raw_os_error(),
                        Some(libc::EINVAL | libc::EBADF | libc::EROFS | libc::ENOTSUP)
                    ) =>
                {
                    Ok(())
                }
                Err(err) => Err(err),
            },
            Err(err) => Err(err),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Ok(())
    }
}

pub(crate) fn atomic_write_json<T: Serialize>(dir: &Path, filename: &str, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(value)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(&bytes)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;
    tmp.persist(dir.join(filename))
        .map_err(|err| ColdShelfError::Io(err.error))?;
    sync_dir(dir)?;
    Ok(())
}

fn lock_base(base: &Path) -> Result<File> {
    fs::create_dir_all(base)?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(base.join(LOCK))?;
    file.lock()?;
    Ok(file)
}

fn operation_path(base: &Path, id: &str) -> Result<PathBuf> {
    let uuid = Uuid::parse_str(id)
        .map_err(|_| ColdShelfError::InvalidInput("Invalid restore operation ID".to_owned()))?;
    if uuid.to_string() != id {
        return Err(ColdShelfError::InvalidInput(
            "Invalid restore operation ID".to_owned(),
        ));
    }
    Ok(base.join(DIR).join(format!("{id}.json")))
}

fn read_operation_record(base: &Path, id: &str) -> Result<RestoreOperation> {
    let path = operation_path(base, id)?;
    let mut file = File::open(&path)?;
    let mut bytes = Vec::new();
    (&mut file).take(MAX_RECORD + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_RECORD {
        return Err(ColdShelfError::InvalidInput(
            "Restore operation record is too large".to_owned(),
        ));
    }
    let record: RestoreOperation = serde_json::from_slice(&bytes)?;
    if record.id != id || !matches!(record.kind.as_str(), "game" | "save") {
        return Err(ColdShelfError::InvalidInput(
            "Invalid restore operation record".to_owned(),
        ));
    }
    Ok(record)
}

fn write_operation_record(base: &Path, record: &RestoreOperation) -> Result<()> {
    let bytes = serde_json::to_vec(record)?;
    if bytes.len() as u64 > MAX_RECORD {
        return Err(ColdShelfError::InvalidInput(
            "Restore operation record is too large".to_owned(),
        ));
    }
    let op_dir = base.join(DIR);
    fs::create_dir_all(&op_dir)?;
    let path = operation_path(base, &record.id)?;
    let mut tmp = tempfile::NamedTempFile::new_in(&op_dir)?;
    tmp.write_all(&bytes)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;
    tmp.persist(&path)
        .map_err(|err| ColdShelfError::Io(err.error))?;
    sync_dir(&op_dir)?;
    Ok(())
}

pub struct PendingRestoreOperation {
    base: PathBuf,
    file: File,
    record: RestoreOperation,
}

pub struct BeginRestoreOperation {
    pub id: String,
    pub kind: String,
    pub source: PathBuf,
    pub target: PathBuf,
    pub strategy: RestoreRecoveryStrategy,
    pub archive_id: Option<String>,
    pub save_set_index: Option<usize>,
    pub save_source_kind: Option<String>,
    pub workspace_dir: Option<PathBuf>,
    pub safety_dir: Option<PathBuf>,
    pub destination_existed_before: bool,
    pub verify_extracted_files: bool,
    pub register_with_store: bool,
    pub filesystem_type: Option<String>,
    pub recovery_supported: bool,
    pub unsupported_reason: Option<String>,
}

impl PendingRestoreOperation {
    pub fn begin(base: &Path, params: BeginRestoreOperation) -> Result<Self> {
        let source = std::path::absolute(&params.source)?;
        let target = std::path::absolute(&params.target)?;
        let _lock = lock_base(base)?;
        let op_dir = base.join(DIR);
        fs::create_dir_all(&op_dir)?;
        let path = operation_path(base, &params.id)?;
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(path.with_extension("lock"))?;
        file.lock()?;
        let now = Utc::now().to_rfc3339();
        let record = RestoreOperation {
            id: params.id,
            kind: params.kind,
            source,
            target,
            started_at: now.clone(),
            active: false,
            updated_at: Some(now),
            stage: RestoreOperationStage::Preparing,
            strategy: params.strategy,
            archive_id: params.archive_id,
            save_set_index: params.save_set_index,
            save_source_kind: params.save_source_kind,
            workspace_dir: params.workspace_dir,
            safety_dir: params.safety_dir,
            destination_existed_before: params.destination_existed_before,
            verify_extracted_files: params.verify_extracted_files,
            register_with_store: params.register_with_store,
            total_files: 0,
            staged_files: 0,
            installed_files: 0,
            backed_up_files: 0,
            filesystem_type: params.filesystem_type,
            recovery_supported: params.recovery_supported,
            unsupported_reason: params.unsupported_reason,
            last_error: None,
            can_rollback: false,
            rollback_reason: None,
            can_resume: false,
            resume_reason: None,
        };
        write_operation_record(base, &record)?;
        Ok(Self {
            base: base.to_path_buf(),
            file,
            record,
        })
    }

    pub fn id(&self) -> &str {
        &self.record.id
    }

    pub fn update<F>(&mut self, mutate: F) -> Result<()>
    where
        F: FnOnce(&mut RestoreOperation),
    {
        let _lock = lock_base(&self.base)?;
        mutate(&mut self.record);
        self.record.updated_at = Some(Utc::now().to_rfc3339());
        write_operation_record(&self.base, &self.record)
    }

    pub fn record_failure(&mut self, error: &str) -> Result<()> {
        self.update(|rec| {
            rec.stage = RestoreOperationStage::Failed;
            rec.last_error = Some(error.to_owned());
        })
    }

    pub fn complete(self) -> Result<()> {
        let _lock = lock_base(&self.base)?;
        let path = operation_path(&self.base, &self.record.id)?;
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err.into()),
        }
        drop(self.file);
        match fs::remove_file(path.with_extension("lock")) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err.into()),
        }
        sync_dir(&self.base.join(DIR))?;
        Ok(())
    }
}

fn validate_workspace_dir(ws: &Path) -> Result<()> {
    let name = ws
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| ColdShelfError::RecoveryFailed {
            detail: "Invalid recovery workspace directory name".to_owned(),
        })?;
    if !name.starts_with(".coldshelf-op-") {
        return Err(ColdShelfError::RecoveryFailed {
            detail: format!("Unexpected recovery workspace path '{}'", ws.display()),
        });
    }
    let meta = fs::symlink_metadata(ws).map_err(|err| ColdShelfError::RecoveryFailed {
        detail: format!("Recovery workspace unavailable '{}': {err}", ws.display()),
    })?;
    if is_reparse_or_symlink(&meta) || !meta.is_dir() {
        return Err(ColdShelfError::RecoveryFailed {
            detail: format!("Recovery workspace is not a regular directory '{}'", ws.display()),
        });
    }
    Ok(())
}

pub(crate) fn read_operation_plan(workspace: &Path) -> Result<OperationPlan> {
    validate_workspace_dir(workspace)?;
    let ws_dir = Dir::open_ambient_dir(workspace, ambient_authority())?;
    let file = open_nofollow(&ws_dir, PLAN_FILE)?.ok_or_else(|| ColdShelfError::RecoveryFailed {
        detail: "Recovery plan (plan.json) is missing".to_owned(),
    })?;
    let mut bytes = Vec::new();
    file.take(MAX_PLAN_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_PLAN_BYTES {
        return Err(ColdShelfError::RecoveryFailed {
            detail: "Recovery plan exceeds maximum allowed size".to_owned(),
        });
    }
    let plan: OperationPlan =
        serde_json::from_slice(&bytes).map_err(|err| ColdShelfError::RecoveryFailed {
            detail: format!("Corrupted recovery plan: {err}"),
        })?;
    if plan.version != 1 {
        return Err(ColdShelfError::RecoveryFailed {
            detail: format!("Unsupported recovery plan version {}", plan.version),
        });
    }
    Ok(plan)
}

pub(crate) fn write_operation_plan(workspace: &Path, plan: &OperationPlan) -> Result<()> {
    validate_workspace_dir(workspace)?;
    atomic_write_json(workspace, PLAN_FILE, plan)
}

fn populate_recovery_capabilities(record: &mut RestoreOperation) {
    if record.active {
        record.can_rollback = false;
        record.rollback_reason = Some("Operation is currently running.".to_owned());
        record.can_resume = false;
        record.resume_reason = Some("Operation is currently running.".to_owned());
        return;
    }

    if !record.recovery_supported || record.strategy == RestoreRecoveryStrategy::DirectReplaceNoRollback
    {
        let reason = record.unsupported_reason.clone().unwrap_or_else(|| {
            "Restore used direct replacement without rollback backups.".to_owned()
        });
        record.can_rollback = false;
        record.rollback_reason = Some(reason.clone());
        record.can_resume = false;
        record.resume_reason = Some(reason);
        return;
    }

    let Some(ws) = record.workspace_dir.as_ref() else {
        let reason = "No durable recovery workspace is recorded for this operation.".to_owned();
        record.can_rollback = false;
        record.rollback_reason = Some(reason.clone());
        record.can_resume = false;
        record.resume_reason = Some(reason);
        return;
    };

    let plan = if ws.join(PLAN_FILE).is_file() {
        read_operation_plan(ws).ok()
    } else {
        None
    };

    if record.stage == RestoreOperationStage::RollingBack {
        record.can_resume = false;
        record.resume_reason = Some(
            "Rollback has already started; finish rolling back instead of resuming.".to_owned(),
        );
        if ws.exists() && plan.is_some() {
            record.can_rollback = true;
            record.rollback_reason = None;
        } else if !ws.exists() {
            record.can_rollback = false;
            record.rollback_reason =
                Some("Recovery workspace is missing and cannot finish rollback.".to_owned());
        } else {
            record.can_rollback = true;
            record.rollback_reason = None;
        }
        return;
    }

    // Before plan.json exists (Preparing / Staging / Failed before StagedVerified)
    if plan.is_none() {
        if record.stage == RestoreOperationStage::Installing
            || record.stage == RestoreOperationStage::Registering
        {
            let reason =
                "Recovery plan is missing even though installation had started.".to_owned();
            record.can_rollback = false;
            record.rollback_reason = Some(reason.clone());
            record.can_resume = false;
            record.resume_reason = Some(reason);
            return;
        }

        record.can_rollback = true;
        record.rollback_reason = None;
        if record.kind == "game" {
            if record.source.exists() {
                record.can_resume = true;
                record.resume_reason = None;
            } else {
                record.can_resume = false;
                record.resume_reason = Some(
                    "Archive source is currently unavailable for re-staging.".to_owned(),
                );
            }
        } else {
            record.can_resume = false;
            record.resume_reason = Some(
                "Save restore was interrupted before verified staging completed; roll back and preview again."
                    .to_owned(),
            );
        }
        return;
    }

    // plan.json exists: destination files may have been backed up/replaced
    record.can_rollback = true;
    record.rollback_reason = None;
    record.can_resume = true;
    record.resume_reason = None;
}

pub fn list_restore_operations(base: &Path) -> Result<Vec<RestoreOperation>> {
    let _lock = lock_base(base)?;
    let directory = base.join(DIR);
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut records = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| ColdShelfError::InvalidInput("Invalid restore operation filename".into()))?;
        if !name.ends_with(".json") {
            continue;
        }
        let id = name
            .strip_suffix(".json")
            .ok_or_else(|| ColdShelfError::InvalidInput("Invalid restore operation filename".into()))?;
        let path = operation_path(base, id)?;
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))?;
        let active = match lock.try_lock() {
            Ok(()) => false,
            Err(std::fs::TryLockError::WouldBlock) => true,
            Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
        };
        let mut record = read_operation_record(base, id)?;
        record.active = active;
        populate_recovery_capabilities(&mut record);
        records.push(record);
    }
    records.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    Ok(records)
}

pub fn acknowledge_restore_operation(base: &Path, id: &str) -> Result<()> {
    let _lock = lock_base(base)?;
    let path = operation_path(base, id)?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path.with_extension("lock"))?;
    file.try_lock().map_err(|e| {
        ColdShelfError::InvalidInput(format!(
            "Restore operation is active or cannot be locked: {e}"
        ))
    })?;
    fs::remove_file(&path)?;
    drop(file);
    fs::remove_file(path.with_extension("lock"))?;
    sync_dir(&base.join(DIR))?;
    Ok(())
}

fn acquire_inactive_operation(base: &Path, id: &str) -> Result<(File, RestoreOperation)> {
    let _lock = lock_base(base)?;
    let path = operation_path(base, id)?;
    let lock_file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path.with_extension("lock"))?;
    lock_file.try_lock().map_err(|e| {
        ColdShelfError::RecoveryFailed {
            detail: format!("Restore operation is currently active or locked: {e}"),
        }
    })?;
    let mut record = read_operation_record(base, id)?;
    record.active = false;
    populate_recovery_capabilities(&mut record);
    Ok((lock_file, record))
}

fn check_rel_path_components(rel_path: &str) -> Result<Vec<String>> {
    let parts = path_parts(rel_path)?;
    Ok(parts.into_iter().map(str::to_owned).collect())
}

fn ensure_no_symlinks_to_rel(root_path: &Path, parts: &[String]) -> Result<()> {
    let mut current = root_path.to_path_buf();
    let root_meta = fs::symlink_metadata(&current)?;
    if is_reparse_or_symlink(&root_meta) {
        return Err(ColdShelfError::RecoveryFailed {
            detail: format!(
                "Refusing to traverse symbolic link or junction '{}'",
                current.display()
            ),
        });
    }
    for (idx, part) in parts.iter().enumerate() {
        current.push(part);
        match fs::symlink_metadata(&current) {
            Ok(meta) => {
                if is_reparse_or_symlink(&meta) {
                    return Err(ColdShelfError::RecoveryFailed {
                        detail: format!(
                            "Refusing to modify symbolic link or junction '{}'",
                            current.display()
                        ),
                    });
                }
                if idx + 1 < parts.len() && !meta.is_dir() {
                    return Err(ColdShelfError::RecoveryFailed {
                        detail: format!(
                            "Expected directory along restore path '{}'",
                            current.display()
                        ),
                    });
                }
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => break,
            Err(err) => return Err(err.into()),
        }
    }
    Ok(())
}

fn ensure_parent_dirs_regular(root_path: &Path, parts: &[String]) -> Result<Dir> {
    let root = Dir::open_ambient_dir(root_path, ambient_authority())?;
    let str_parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let Some(dir) = open_parent(&root, &str_parts, true)? else {
        return Err(ColdShelfError::RecoveryFailed {
            detail: "Failed to open parent directory".to_owned(),
        });
    };
    Ok(dir)
}

fn remove_empty_dir_chain(root: &Path, rel_dirs_deepest_first: &[String]) {
    for rel in rel_dirs_deepest_first {
        let Ok(parts) = check_rel_path_components(rel) else {
            continue;
        };
        let mut target = root.to_path_buf();
        for part in parts {
            target.push(part);
        }
        if let Ok(meta) = fs::symlink_metadata(&target) {
            if !is_reparse_or_symlink(&meta) && meta.is_dir() {
                let _ = fs::remove_dir(&target);
            }
        }
    }
}

fn move_regular_file_replace(src: &Path, dst: &Path) -> Result<()> {
    let src_meta = fs::symlink_metadata(src)?;
    if is_reparse_or_symlink(&src_meta) || !src_meta.is_file() {
        return Err(ColdShelfError::RecoveryFailed {
            detail: format!("Source is not a regular file '{}'", src.display()),
        });
    }
    match fs::symlink_metadata(dst) {
        Ok(dst_meta) => {
            if is_reparse_or_symlink(&dst_meta) || dst_meta.is_dir() {
                return Err(ColdShelfError::RecoveryFailed {
                    detail: format!(
                        "Destination obstruction at '{}' prevents safe replacement",
                        dst.display()
                    ),
                });
            }
            let _ = clear_readonly_if_needed_path(dst);
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
            let _ = clear_readonly_if_needed_path(dst);
            fs::rename(src, dst).map_err(|e| ColdShelfError::RecoveryFailed {
                detail: format!("Failed to restore '{}' from backup: {e}", dst.display()),
            })
        }
        Err(err) => Err(ColdShelfError::RecoveryFailed {
            detail: format!("Failed to restore '{}' from backup: {err}", dst.display()),
        }),
    }
}

pub fn rollback_restore_operation(base: &Path, id: &str) -> Result<RestoreRecoveryOutcome> {
    rollback_restore_operation_with_progress(base, id, None, None)
}

pub fn rollback_restore_operation_with_hook(
    base: &Path,
    id: &str,
    hook: Option<&dyn RestoreFaultHook>,
) -> Result<RestoreRecoveryOutcome> {
    rollback_restore_operation_with_progress(base, id, None, hook)
}

pub fn rollback_restore_operation_with_progress(
    base: &Path,
    id: &str,
    progress: Option<&dyn ProgressReporter>,
    hook: Option<&dyn RestoreFaultHook>,
) -> Result<RestoreRecoveryOutcome> {
    let (lock_file, mut record) = acquire_inactive_operation(base, id)?;
    if !record.can_rollback {
        return Err(ColdShelfError::UnsupportedRecovery {
            reason: record
                .rollback_reason
                .unwrap_or_else(|| "Rollback is unsupported for this operation".to_owned()),
        });
    }

    let workspace = record
        .workspace_dir
        .clone()
        .ok_or_else(|| ColdShelfError::RecoveryFailed {
            detail: "Recovery workspace path is missing".to_owned(),
        })?;

    record.stage = RestoreOperationStage::RollingBack;
    record.updated_at = Some(Utc::now().to_rfc3339());
    write_operation_record(base, &record)?;

    let plan_exists = workspace.join(PLAN_FILE).is_file();
    if !plan_exists {
        let mut cleaned_workspace = false;
        if workspace.exists() {
            validate_workspace_dir(&workspace)?;
            remove_workspace_with_progress(&workspace, progress).map_err(|err| {
                ColdShelfError::RecoveryFailed {
                    detail: format!("Failed to remove staging workspace: {err}"),
                }
            })?;
            cleaned_workspace = true;
        }
        if !record.destination_existed_before && record.target.is_dir() {
            let _ = fs::remove_dir(&record.target);
        }
        let op_path = operation_path(base, id)?;
        fs::remove_file(&op_path)?;
        drop(lock_file);
        fs::remove_file(op_path.with_extension("lock"))?;
        sync_dir(&base.join(DIR))?;
        return Ok(RestoreRecoveryOutcome {
            operation_id: id.to_owned(),
            action: "rollback".to_owned(),
            kind: record.kind,
            destination: record.target,
            restored_original_files: 0,
            removed_new_files: 0,
            installed_files: 0,
            cleaned_workspace,
            detail: "Cleaned pre-install staging workspace; destination files were unchanged."
                .to_owned(),
        });
    }

    let outcome = (|| -> Result<RestoreRecoveryOutcome> {
        let plan = read_operation_plan(&workspace)?;
        let backup_root = workspace.join("backup");
        let store_backup_root = workspace.join("store_backup");
        let mut restored_original_files = 0usize;
        let mut removed_new_files = 0usize;

        for store_file in &plan.store_files {
            if let Ok(meta) = fs::symlink_metadata(&store_file.path) {
                if is_reparse_or_symlink(&meta) {
                    return Err(ColdShelfError::RecoveryFailed {
                        detail: format!(
                            "Refusing to roll back symlinked store file '{}'",
                            store_file.path.display()
                        ),
                    });
                }
            }
            if store_file.existed_before {
                let bkp = store_backup_root.join(&store_file.backup_name);
                if bkp.is_file() {
                    if let Some(parent) = store_file.path.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    move_regular_file_replace(&bkp, &store_file.path)?;
                    if let Some(ref expected) = store_file.original_blake3 {
                        let actual = hash_file_blake3(&store_file.path)?;
                        if &actual != expected {
                            return Err(ColdShelfError::RecoveryFailed {
                                detail: format!(
                                    "Restored store metadata '{}' failed integrity check",
                                    store_file.path.display()
                                ),
                            });
                        }
                    }
                    restored_original_files += 1;
                } else if store_file.path.is_file() {
                    if let Some(ref expected) = store_file.original_blake3 {
                        let actual = hash_file_blake3(&store_file.path)?;
                        if &actual != expected {
                            return Err(ColdShelfError::RecoveryFailed {
                                detail: format!(
                                    "Store metadata backup missing for '{}'",
                                    store_file.path.display()
                                ),
                            });
                        }
                    }
                } else {
                    return Err(ColdShelfError::RecoveryFailed {
                        detail: format!(
                            "Original store file '{}' missing from backup and destination",
                            store_file.path.display()
                        ),
                    });
                }
            } else if store_file.path.is_file() {
                let _ = clear_readonly_if_needed_path(&store_file.path);
                fs::remove_file(&store_file.path).map_err(|err| ColdShelfError::RecoveryFailed {
                    detail: format!(
                        "Failed to remove newly written store file '{}': {err}",
                        store_file.path.display()
                    ),
                })?;
                removed_new_files += 1;
            }
        }

        if plan.destination.exists() {
            let dest_meta = fs::symlink_metadata(&plan.destination)?;
            if is_reparse_or_symlink(&dest_meta) || !dest_meta.is_dir() {
                return Err(ColdShelfError::RecoveryFailed {
                    detail: format!(
                        "Destination '{}' is not a regular directory",
                        plan.destination.display()
                    ),
                });
            }
        }

        let total_files = plan.files.len() as u64;
        if let Some(reporter) = progress {
            reporter.on_progress("rolling_back", 0, total_files, "");
        }

        for (file_index, file) in plan.files.iter().enumerate() {
            if let Some(hook) = hook {
                hook.on_point(&RestoreHookPoint::DuringRollback {
                    rel_path: file.rel_path.clone(),
                    file_index,
                })?;
            }
            let parts = check_rel_path_components(&file.rel_path)?;
            if plan.destination.exists() {
                ensure_no_symlinks_to_rel(&plan.destination, &parts)?;
            }

            let mut dst_path = plan.destination.clone();
            let mut bkp_path = backup_root.clone();
            for part in &parts {
                dst_path.push(part);
                bkp_path.push(part);
            }

            if file.existed_before {
                if bkp_path.exists() {
                    let _ = ensure_parent_dirs_regular(&plan.destination, &parts)?;
                    move_regular_file_replace(&bkp_path, &dst_path)?;
                    if let Some(ref expected) = file.original_blake3 {
                        let actual = hash_file_blake3(&dst_path)?;
                        if &actual != expected {
                            return Err(ColdShelfError::RecoveryFailed {
                                detail: format!(
                                    "Restored file '{}' failed original checksum check",
                                    file.rel_path
                                ),
                            });
                        }
                    }
                    restored_original_files += 1;
                } else if dst_path.exists() {
                    let meta = fs::symlink_metadata(&dst_path)?;
                    if is_reparse_or_symlink(&meta) || !meta.is_file() {
                        return Err(ColdShelfError::RecoveryFailed {
                            detail: format!(
                                "Destination path '{}' is obstructed and backup is missing",
                                file.rel_path
                            ),
                        });
                    }
                    if let Some(ref expected) = file.original_blake3 {
                        let actual = hash_file_blake3(&dst_path)?;
                        if &actual != expected {
                            return Err(ColdShelfError::RecoveryFailed {
                                detail: format!(
                                    "Original backup for '{}' is missing and destination differs",
                                    file.rel_path
                                ),
                            });
                        }
                    }
                } else {
                    return Err(ColdShelfError::RecoveryFailed {
                        detail: format!(
                            "Original file '{}' is missing from both backup and destination",
                            file.rel_path
                        ),
                    });
                }
            } else if dst_path.exists() {
                let meta = fs::symlink_metadata(&dst_path)?;
                if is_reparse_or_symlink(&meta) || !meta.is_file() {
                    return Err(ColdShelfError::RecoveryFailed {
                        detail: format!(
                            "Refusing to remove non-regular destination path '{}'",
                            file.rel_path
                        ),
                    });
                }
                let _ = clear_readonly_if_needed_path(&dst_path);
                fs::remove_file(&dst_path).map_err(|err| ColdShelfError::RecoveryFailed {
                    detail: format!("Failed to remove newly restored '{}': {err}", file.rel_path),
                })?;
                removed_new_files += 1;
            }
            if let Some(reporter) = progress {
                let done = (file_index + 1) as u64;
                if done == 1 || done.is_multiple_of(16) || done == total_files {
                    reporter.on_progress("rolling_back", done, total_files, &file.rel_path);
                }
            }
        }

        if plan.destination.exists() {
            remove_empty_dir_chain(&plan.destination, &plan.created_dirs);
        }

        // Remove workspace & safety directory only after all originals succeeded
        if let Some(ref safety) = record.safety_dir {
            if safety.exists() {
                let meta = fs::symlink_metadata(safety)?;
                if !is_reparse_or_symlink(&meta) && meta.is_dir() {
                    fs::remove_dir_all(safety).map_err(|err| ColdShelfError::RecoveryFailed {
                        detail: format!("Failed to clean safety directory after rollback: {err}"),
                    })?;
                }
            }
        }
        validate_workspace_dir(&workspace)?;
        remove_workspace_with_progress(&workspace, progress).map_err(|err| {
            ColdShelfError::RecoveryFailed {
                detail: format!("Failed to clean recovery workspace after rollback: {err}"),
            }
        })?;
        if !plan.destination_existed_before && plan.destination.is_dir() {
            let _ = fs::remove_dir(&plan.destination);
        }

        Ok(RestoreRecoveryOutcome {
            operation_id: id.to_owned(),
            action: "rollback".to_owned(),
            kind: record.kind.clone(),
            destination: plan.destination,
            restored_original_files,
            removed_new_files,
            installed_files: 0,
            cleaned_workspace: true,
            detail: format!(
                "Rolled back destination: restored {restored_original_files} original file(s) and removed {removed_new_files} newly added file(s)."
            ),
        })
    })();

    match outcome {
        Ok(res) => {
            let op_path = operation_path(base, id)?;
            fs::remove_file(&op_path)?;
            drop(lock_file);
            fs::remove_file(op_path.with_extension("lock"))?;
            sync_dir(&base.join(DIR))?;
            Ok(res)
        }
        Err(err) => {
            record.last_error = Some(err.to_string());
            record.updated_at = Some(Utc::now().to_rfc3339());
            let _ = write_operation_record(base, &record);
            Err(match err {
                e @ ColdShelfError::RecoveryFailed { .. } => e,
                other => ColdShelfError::RecoveryFailed {
                    detail: other.to_string(),
                },
            })
        }
    }
}

pub fn resume_restore_operation(
    base: &Path,
    id: &str,
    volume_provider: &dyn VolumeProvider,
    progress: Option<&dyn ProgressReporter>,
    cancel: Option<&AtomicBool>,
) -> Result<RestoreRecoveryOutcome> {
    resume_restore_operation_with_hook(base, id, volume_provider, progress, cancel, None)
}

pub fn resume_restore_operation_with_hook(
    base: &Path,
    id: &str,
    volume_provider: &dyn VolumeProvider,
    progress: Option<&dyn ProgressReporter>,
    cancel: Option<&AtomicBool>,
    hook: Option<&dyn RestoreFaultHook>,
) -> Result<RestoreRecoveryOutcome> {
    let (lock_file, mut record) = acquire_inactive_operation(base, id)?;
    if !record.can_resume {
        return Err(ColdShelfError::UnsupportedRecovery {
            reason: record
                .resume_reason
                .unwrap_or_else(|| "Resume is unsupported for this operation".to_owned()),
        });
    }

    let workspace = record
        .workspace_dir
        .clone()
        .ok_or_else(|| ColdShelfError::RecoveryFailed {
            detail: "Recovery workspace path is missing".to_owned(),
        })?;
    let plan_exists = workspace.join(PLAN_FILE).is_file();

    if !plan_exists {
        if record.kind != "game" {
            return Err(ColdShelfError::UnsupportedRecovery {
                reason: "Save restore cannot resume before staged verification completes.".to_owned(),
            });
        }
        // Clean partial staging workspace and re-run full verified game restore under a fresh op.
        if workspace.exists() {
            validate_workspace_dir(&workspace)?;
            remove_workspace_with_progress(&workspace, progress)?;
        }
        let op_path = operation_path(base, id)?;
        fs::remove_file(&op_path)?;
        drop(lock_file);
        fs::remove_file(op_path.with_extension("lock"))?;
        sync_dir(&base.join(DIR))?;

        let opts = super::RestoreJobOptions {
            volume_one_path: record.source.clone(),
            destination_dir: record.target.clone(),
            verify_extracted_files: record.verify_extracted_files,
            register_with_store: record.register_with_store,
            recovery_strategy: record.strategy,
        };
        let res = super::extract::restore_archive_with_recovery(
            &opts,
            Some(base),
            volume_provider,
            progress,
            cancel,
            hook,
            None,
        )?;
        return Ok(RestoreRecoveryOutcome {
            operation_id: id.to_owned(),
            action: "resume".to_owned(),
            kind: "game".to_owned(),
            destination: res.destination_dir,
            restored_original_files: 0,
            removed_new_files: 0,
            installed_files: res.restored_files,
            cleaned_workspace: true,
            detail: format!("Resumed game restore from archive ({} files).", res.restored_files),
        });
    }

    let plan = read_operation_plan(&workspace)?;
    let stage_root = workspace.join("stage");
    let backup_root = workspace.join("backup");

    // Pre-verify every staged or already-installed file before touching destination!
    let total_files = plan.files.len() as u64;
    if let Some(reporter) = progress {
        reporter.on_progress("verifying_staged", 0, total_files, "");
    }
    let verify_res = (|| -> Result<()> {
        for (idx, file) in plan.files.iter().enumerate() {
            let parts = check_rel_path_components(&file.rel_path)?;
            let mut staged_path = stage_root.clone();
            let mut dst_path = plan.destination.clone();
            for part in &parts {
                staged_path.push(part);
                dst_path.push(part);
            }
            if staged_path.exists() {
                let actual = hash_file_blake3(&staged_path)?;
                if actual != file.expected_blake3 {
                    return Err(ColdShelfError::RecoveryFailed {
                        detail: format!(
                            "Staged file '{}' failed BLAKE3 verification during resume",
                            file.rel_path
                        ),
                    });
                }
            } else if dst_path.exists() {
                let actual = hash_file_blake3(&dst_path)?;
                if actual != file.expected_blake3 {
                    return Err(ColdShelfError::RecoveryFailed {
                        detail: format!(
                            "Partially installed file '{}' failed BLAKE3 verification during resume",
                            file.rel_path
                        ),
                    });
                }
            } else {
                return Err(ColdShelfError::RecoveryFailed {
                    detail: format!(
                        "Staged file '{}' is missing and not yet installed",
                        file.rel_path
                    ),
                });
            }
            if let Some(reporter) = progress {
                let done = (idx + 1) as u64;
                if done == 1 || done.is_multiple_of(16) || done == total_files {
                    reporter.on_progress("verifying_staged", done, total_files, &file.rel_path);
                }
            }
        }
        Ok(())
    })();

    if let Err(err) = verify_res {
        record.last_error = Some(err.to_string());
        record.updated_at = Some(Utc::now().to_rfc3339());
        let _ = write_operation_record(base, &record);
        return Err(err);
    }

    let outcome = (|| -> Result<RestoreRecoveryOutcome> {
        if record.kind == "game" {
            let installed_count = resume_game_operation(
                base,
                &lock_file,
                &mut record,
                &workspace,
                &plan,
                progress,
                hook,
            )?;
            return Ok(RestoreRecoveryOutcome {
                operation_id: id.to_owned(),
                action: "resume".to_owned(),
                kind: "game".to_owned(),
                destination: plan.destination,
                restored_original_files: 0,
                removed_new_files: 0,
                installed_files: installed_count,
                cleaned_workspace: true,
                detail: format!("Resumed game restore from verified stage ({installed_count} files)."),
            });
        }

        // Save resume from verified stage
        record.stage = RestoreOperationStage::Installing;
        record.updated_at = Some(Utc::now().to_rfc3339());
        write_operation_record(base, &record)?;

        let _dest_dir = target_dir(&plan.destination)?;
        let safety_dir = if let Some(ref safety_path) = record.safety_dir {
            if safety_path.exists() {
                Some(Dir::open_ambient_dir(safety_path, ambient_authority())?)
            } else {
                None
            }
        } else {
            None
        };
        let displaced_dir = if let Some(ref safety) = safety_dir {
            let displaced_name_dir = format!(".coldshelf-displaced-{}", Uuid::new_v4());
            safety.create_dir(&displaced_name_dir)?;
            Some(safety.open_dir_nofollow(&displaced_name_dir)?)
        } else {
            None
        };

        let mut installed_files = 0usize;
        if let Some(reporter) = progress {
            reporter.on_progress("backing_up_and_installing", 0, total_files, "");
        }
        for (file_index, file) in plan.files.iter().enumerate() {
            let parts = check_rel_path_components(&file.rel_path)?;
            let mut staged_path = stage_root.clone();
            let mut dst_path = plan.destination.clone();
            let mut bkp_path = backup_root.clone();
            for part in &parts {
                staged_path.push(part);
                dst_path.push(part);
                bkp_path.push(part);
            }
            if !staged_path.exists() {
                installed_files += 1;
                continue;
            }
            ensure_no_symlinks_to_rel(&plan.destination, &parts)?;
            let parent = ensure_parent_dirs_regular(&plan.destination, &parts)?;
            let str_parts: Vec<&str> = parts.iter().map(String::as_str).collect();
            let name = str_parts[str_parts.len() - 1];

            if let Some(hook) = hook {
                hook.on_point(&RestoreHookPoint::BeforeBackupFile {
                    rel_path: file.rel_path.clone(),
                    file_index,
                })?;
            }

            let temp_name = format!(".coldshelf-save-{}", Uuid::new_v4());
            let mut temp = parent.open_with(
                &temp_name,
                OpenOptions::new().write(true).create_new(true),
            )?;
            let mut inp = File::open(&staged_path)?;
            io::copy(&mut inp, &mut temp)?;
            temp.sync_all()?;
            drop(temp);

            let install_step = (|| -> Result<()> {
                if file.existed_before && !bkp_path.exists() && dst_path.exists() {
                    let expected_orig = file
                        .original_blake3
                        .as_deref()
                        .and_then(|hex| blake3::Hash::from_hex(hex).ok());
                    if let Some(expected_hash) = expected_orig {
                        if let Some(ref safety) = safety_dir {
                            let safety_parent = open_parent(safety, &str_parts, true)?.ok_or_else(|| {
                                ColdShelfError::RecoveryFailed {
                                    detail: "Failed to open safety copy parent".to_owned(),
                                }
                            })?;
                            if open_nofollow(&safety_parent, name)?.is_none() {
                                let mut out = safety_parent.open_with(
                                    name,
                                    OpenOptions::new().write(true).create_new(true),
                                )?;
                                let mut orig_inp = File::open(&dst_path)?;
                                io::copy(&mut orig_inp, &mut out)?;
                                out.sync_all()?;
                            }
                        }
                        if let Some(ref displaced) = displaced_dir {
                            displace_existing(
                                &parent,
                                name,
                                displaced,
                                &file_index.to_string(),
                                expected_hash,
                            )?;
                            if let Some(ref safety_path) = record.safety_dir {
                                if let Ok(entries) = fs::read_dir(safety_path) {
                                    if let Some(disp_entry) = entries.flatten().find(|e| {
                                        e.file_name()
                                            .to_string_lossy()
                                            .starts_with(".coldshelf-displaced-")
                                    }) {
                                        let disp_file = disp_entry.path().join(file_index.to_string());
                                        if disp_file.is_file() {
                                            if let Some(bkp_parent) = bkp_path.parent() {
                                                fs::create_dir_all(bkp_parent)?;
                                            }
                                            if fs::hard_link(&disp_file, &bkp_path).is_err() {
                                                fs::copy(&disp_file, &bkp_path)?;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    record.backed_up_files += 1;
                    write_operation_record(base, &record)?;
                } else if !file.existed_before && dst_path.exists() {
                    return Err(ColdShelfError::RecoveryFailed {
                        detail: format!(
                            "Unexpected file '{}' created at save destination before resume",
                            file.rel_path
                        ),
                    });
                }

                if let Some(hook) = hook {
                    hook.on_point(&RestoreHookPoint::AfterBackupBeforeInstall {
                        rel_path: file.rel_path.clone(),
                        file_index,
                    })?;
                }

                install_new_file(&parent, &temp_name, name)?;
                Ok(())
            })();

            if let Err(err) = install_step {
                let _ = parent.remove_file(&temp_name);
                return Err(err);
            }
            fs::remove_file(&staged_path)?;

            installed_files += 1;
            record.installed_files = installed_files;
            write_operation_record(base, &record)?;
            if let Some(reporter) = progress {
                let done = installed_files as u64;
                if done == 1 || done.is_multiple_of(16) || done == total_files {
                    reporter.on_progress("backing_up_and_installing", done, total_files, &file.rel_path);
                }
            }

            if let Some(hook) = hook {
                hook.on_point(&RestoreHookPoint::AfterInstallFile {
                    rel_path: file.rel_path.clone(),
                    file_index,
                })?;
            }
        }

        validate_workspace_dir(&workspace)?;
        remove_workspace_with_progress(&workspace, progress)?;

        Ok(RestoreRecoveryOutcome {
            operation_id: id.to_owned(),
            action: "resume".to_owned(),
            kind: "save".to_owned(),
            destination: plan.destination,
            restored_original_files: 0,
            removed_new_files: 0,
            installed_files,
            cleaned_workspace: true,
            detail: format!("Resumed save restore from verified stage ({installed_files} files)."),
        })
    })();

    match outcome {
        Ok(res) => {
            let op_path = operation_path(base, id)?;
            fs::remove_file(&op_path)?;
            drop(lock_file);
            fs::remove_file(op_path.with_extension("lock"))?;
            sync_dir(&base.join(DIR))?;
            Ok(res)
        }
        Err(err) => {
            record.stage = RestoreOperationStage::Failed;
            record.last_error = Some(err.to_string());
            record.updated_at = Some(Utc::now().to_rfc3339());
            let _ = write_operation_record(base, &record);
            Err(match err {
                e @ ColdShelfError::RecoveryFailed { .. } => e,
                other => ColdShelfError::RecoveryFailed {
                    detail: other.to_string(),
                },
            })
        }
    }
}

/// Computes which relative subdirectories under `destination` do not yet exist,
/// ordered deepest-first so empty directories can be cleaned safely on rollback.
pub(crate) fn collect_missing_dirs_deepest_first<'a, I>(
    destination: &Path,
    rel_files: I,
) -> Vec<String>
where
    I: IntoIterator<Item = &'a str>,
{
    let mut missing = BTreeMap::<(usize, String), ()>::new();
    for rel in rel_files {
        let mut cur = PathBuf::new();
        let parts: Vec<_> = Path::new(rel).components().collect();
        for comp in &parts[..parts.len().saturating_sub(1)] {
            if let Component::Normal(seg) = comp {
                cur.push(seg);
                let posix = cur.to_string_lossy().replace('\\', "/");
                if !destination.join(&cur).exists() {
                    let depth = cur.components().count();
                    missing.insert((depth, posix), ());
                }
            }
        }
    }
    let mut list: Vec<(usize, String)> = missing.into_keys().collect();
    list.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    list.into_iter().map(|(_, p)| p).collect()
}

pub(crate) fn write_record_raw(base: &Path, record: &RestoreOperation) -> Result<()> {
    write_operation_record(base, record)
}

pub(crate) fn remove_workspace_with_progress(
    workspace: &Path,
    progress: Option<&dyn ProgressReporter>,
) -> io::Result<()> {
    if !workspace.exists() {
        return Ok(());
    }
    if let Some(reporter) = progress {
        let entries: Vec<_> = walkdir::WalkDir::new(workspace)
            .contents_first(true)
            .into_iter()
            .filter_map(|e| e.ok())
            .collect();
        let total = entries.len() as u64;
        reporter.on_progress("cleaning_workspace", 0, total, "");
        let mut removed = 0u64;
        for entry in entries {
            let path = entry.path();
            if entry.file_type().is_dir() {
                let _ = fs::remove_dir(path);
            } else {
                let _ = clear_readonly_if_needed_path(path);
                let _ = fs::remove_file(path);
            }
            removed += 1;
            if removed == 1 || removed.is_multiple_of(32) || removed == total {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("");
                reporter.on_progress("cleaning_workspace", removed, total, name);
            }
        }
    }
    if workspace.exists() {
        fs::remove_dir_all(workspace)?;
    }
    Ok(())
}
