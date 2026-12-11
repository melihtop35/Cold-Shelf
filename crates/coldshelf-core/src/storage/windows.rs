use super::{
    classify_volume_policy, probe_all_coldshelf_manifest_summaries, probe_coldshelf_vault,
    ClassifiedStorageVolume, OsDriveType, PartitionClass, StorageBusType,
};
use std::ffi::OsString;
use std::fs::OpenOptions;
use std::mem::size_of;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDriveStringsW, GetVolumeInformationW,
    FILE_SHARE_READ, FILE_SHARE_WRITE,
};
use windows_sys::Win32::System::Ioctl::{
    PropertyStandardQuery, StorageDeviceProperty, IOCTL_DISK_GET_PARTITION_INFO_EX,
    IOCTL_STORAGE_QUERY_PROPERTY, PARTITION_INFORMATION_EX, PARTITION_STYLE_GPT,
    PARTITION_STYLE_MBR, STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_QUERY,
};
use windows_sys::Win32::System::IO::DeviceIoControl;

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_CDROM: u32 = 5;
const DRIVE_RAMDISK: u32 = 6;

const GUID_EFI_SYSTEM: GUID = GUID {
    data1: 0xc12a7328,
    data2: 0xf81f,
    data3: 0x11d2,
    data4: [0xba, 0x4b, 0x00, 0xa0, 0xc9, 0x3e, 0xc9, 0x3b],
};
const GUID_MSR: GUID = GUID {
    data1: 0xe3c9e316,
    data2: 0x0b5c,
    data3: 0x4db8,
    data4: [0x81, 0x7d, 0xf9, 0x2d, 0xf0, 0x02, 0x15, 0xae],
};
const GUID_WIN_RECOVERY: GUID = GUID {
    data1: 0xde94bba4,
    data2: 0x06d1,
    data3: 0x4d40,
    data4: [0xa1, 0x6a, 0xbf, 0xd5, 0x01, 0x79, 0xd6, 0xac],
};

fn guid_eq(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

fn to_wide_null(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn from_wide_null(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..end])
        .to_string_lossy()
        .into_owned()
}

fn map_bus_type(raw_bus: i32) -> StorageBusType {
    match raw_bus {
        1 => StorageBusType::Scsi,
        2 | 3 => StorageBusType::Ata,
        4 => StorageBusType::FireWire1394,
        7 => StorageBusType::Usb,
        8 => StorageBusType::Raid,
        10 => StorageBusType::Sas,
        11 => StorageBusType::Sata,
        12 => StorageBusType::Sd,
        13 => StorageBusType::Mmc,
        14 => StorageBusType::Virtual,
        15 => StorageBusType::FileBackedVirtual,
        16 => StorageBusType::Spaces,
        17 => StorageBusType::Nvme,
        _ => StorageBusType::Unknown,
    }
}

fn map_os_drive_type(raw: u32) -> OsDriveType {
    match raw {
        DRIVE_REMOVABLE => OsDriveType::Removable,
        DRIVE_FIXED => OsDriveType::Fixed,
        DRIVE_REMOTE => OsDriveType::Remote,
        DRIVE_CDROM => OsDriveType::CdRom,
        DRIVE_RAMDISK => OsDriveType::RamDisk,
        _ => OsDriveType::Unknown,
    }
}

fn query_volume_hardware(volume_device_path: &str) -> (StorageBusType, bool, PartitionClass) {
    let Ok(file) = OpenOptions::new()
        .access_mode(0)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(volume_device_path)
    else {
        return (StorageBusType::Unknown, false, PartitionClass::Unknown);
    };
    let handle = file.as_raw_handle() as HANDLE;

    // 1. Query STORAGE_DEVICE_DESCRIPTOR via IOCTL_STORAGE_QUERY_PROPERTY
    let mut query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        AdditionalParameters: [0],
    };
    let mut desc_buf = [0u8; 1024];
    let mut returned: u32 = 0;
    let ok_prop = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&mut query as *mut STORAGE_PROPERTY_QUERY).cast(),
            size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            desc_buf.as_mut_ptr().cast(),
            desc_buf.len() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };

    let (bus_type, removable_media) = if ok_prop != 0
        && (returned as usize) >= size_of::<STORAGE_DEVICE_DESCRIPTOR>()
    {
        let desc = unsafe { &*(desc_buf.as_ptr() as *const STORAGE_DEVICE_DESCRIPTOR) };
        (map_bus_type(desc.BusType), desc.RemovableMedia != 0)
    } else {
        (StorageBusType::Unknown, false)
    };

    // 2. Query PARTITION_INFORMATION_EX via IOCTL_DISK_GET_PARTITION_INFO_EX
    let mut part_info: PARTITION_INFORMATION_EX = unsafe { std::mem::zeroed() };
    let mut part_ret: u32 = 0;
    let ok_part = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_DISK_GET_PARTITION_INFO_EX,
            std::ptr::null(),
            0,
            (&mut part_info as *mut PARTITION_INFORMATION_EX).cast(),
            size_of::<PARTITION_INFORMATION_EX>() as u32,
            &mut part_ret,
            std::ptr::null_mut(),
        )
    };

    let partition_class = if ok_part != 0 {
        match part_info.PartitionStyle {
            PARTITION_STYLE_MBR => {
                let ptype = unsafe { part_info.Anonymous.Mbr.PartitionType };
                match ptype {
                    0xEF => PartitionClass::EfiSystemPartition,
                    0x27 => PartitionClass::WindowsRecovery,
                    _ => PartitionClass::StandardData,
                }
            }
            PARTITION_STYLE_GPT => {
                let ptype = unsafe { part_info.Anonymous.Gpt.PartitionType };
                if guid_eq(&ptype, &GUID_EFI_SYSTEM) {
                    PartitionClass::EfiSystemPartition
                } else if guid_eq(&ptype, &GUID_MSR) {
                    PartitionClass::MicrosoftReserved
                } else if guid_eq(&ptype, &GUID_WIN_RECOVERY) {
                    PartitionClass::WindowsRecovery
                } else {
                    PartitionClass::StandardData
                }
            }
            _ => PartitionClass::Unknown,
        }
    } else {
        PartitionClass::Unknown
    };

    (bus_type, removable_media, partition_class)
}

pub fn enumerate_volumes() -> Vec<ClassifiedStorageVolume> {
    let mut buf = vec![0u16; 512];
    let len = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) } as usize;
    if len == 0 {
        return Vec::new();
    }
    if len > buf.len() {
        buf.resize(len + 1, 0);
        let _ = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) };
    }

    let mut volumes = Vec::new();
    let mut start = 0usize;
    while start < len {
        let Some(rel_nul) = buf[start..].iter().position(|&c| c == 0) else {
            break;
        };
        if rel_nul == 0 {
            break;
        }
        let mount_path = OsString::from_wide(&buf[start..start + rel_nul])
            .to_string_lossy()
            .into_owned();
        start += rel_nul + 1;

        let wide_root = to_wide_null(&mount_path);
        let raw_drive_type = unsafe { GetDriveTypeW(wide_root.as_ptr()) };
        let os_drive_type = map_os_drive_type(raw_drive_type);

        let mut free_avail: u64 = 0;
        let mut total_bytes: u64 = 0;
        let _ = unsafe {
            GetDiskFreeSpaceExW(
                wide_root.as_ptr(),
                &mut free_avail,
                &mut total_bytes,
                std::ptr::null_mut(),
            )
        };

        let mut vol_name_buf = [0u16; 260];
        let mut fs_name_buf = [0u16; 64];
        let ok_vol = unsafe {
            GetVolumeInformationW(
                wide_root.as_ptr(),
                vol_name_buf.as_mut_ptr(),
                vol_name_buf.len() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs_name_buf.as_mut_ptr(),
                fs_name_buf.len() as u32,
            )
        };
        let (label_raw, file_system) = if ok_vol != 0 {
            (
                from_wide_null(&vol_name_buf),
                from_wide_null(&fs_name_buf),
            )
        } else {
            (String::new(), String::new())
        };

        let device_target = format!(r"\\.\{}", mount_path.trim_end_matches('\\'));
        let (bus_type, hw_removable, partition_class) = if os_drive_type == OsDriveType::Remote {
            (StorageBusType::Unknown, false, PartitionClass::Unknown)
        } else {
            query_volume_hardware(&device_target)
        };

        let is_removable_media = hw_removable || os_drive_type == OsDriveType::Removable;
        let (eligibility, eligibility_reason) = classify_volume_policy(
            bus_type,
            is_removable_media,
            os_drive_type,
            partition_class,
            total_bytes,
        );

        let label = if label_raw.is_empty() {
            mount_path.clone()
        } else {
            label_raw
        };
        let manifests = if total_bytes > 0 && os_drive_type != OsDriveType::Remote {
            probe_all_coldshelf_manifest_summaries(Path::new(&mount_path))
        } else {
            Vec::new()
        };
        let manifest = manifests.first().cloned();
        let vault = if total_bytes > 0 && os_drive_type != OsDriveType::Remote {
            probe_coldshelf_vault(Path::new(&mount_path))
        } else {
            None
        };

        volumes.push(ClassifiedStorageVolume {
            mount_path,
            label,
            file_system,
            bus_type,
            os_drive_type,
            is_removable_media,
            partition_class,
            free_bytes: free_avail,
            total_bytes,
            eligibility,
            eligibility_reason,
            manifest,
            manifests,
            vault,
        });
    }

    volumes
}
