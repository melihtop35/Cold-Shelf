//! Pure-Rust, bounds-checked Windows PE32/PE32+ and Linux ELF binary inspection.
//!
//! Used by DRM-free game discovery to extract subsystem, imported DLLs, embedded
//! Godot PCK footers, and `VS_VERSION_INFO` metadata without executing binaries or
//! adding external dependencies.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const MAX_SECTIONS: usize = 96;
const MAX_IMPORT_DESCRIPTORS: usize = 128;
const MAX_DELAY_IMPORT_DESCRIPTORS: usize = 64;
const MAX_DLL_NAME_LEN: usize = 128;
const MAX_VERSION_RESOURCE_BYTES: usize = 64 * 1024;
const MAX_LFANEW: u32 = 0x10000;

/// Extracted structural and version metadata from a Windows PE executable.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PeInfo {
    pub is_64bit: bool,
    pub is_dll: bool,
    /// `2` = `IMAGE_SUBSYSTEM_WINDOWS_GUI`, `3` = `IMAGE_SUBSYSTEM_WINDOWS_CUI`.
    pub subsystem: u16,
    /// Deduplicated lowercase DLL names from Import and Delay-Import tables.
    pub imported_dlls: Vec<String>,
    pub product_name: Option<String>,
    pub file_description: Option<String>,
    pub company_name: Option<String>,
    pub file_version: Option<String>,
    /// True when the executable ends with Godot's `"GDPC"` embedded PCK magic.
    pub has_embedded_godot_pck: bool,
}

#[derive(Debug, Clone, Copy)]
struct SectionRange {
    virtual_address: u32,
    virtual_size: u32,
    size_of_raw_data: u32,
    pointer_to_raw_data: u32,
}

#[inline]
fn read_u16_le(buf: &[u8], offset: usize) -> Option<u16> {
    let bytes: [u8; 2] = buf.get(offset..offset + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(bytes))
}

#[inline]
fn read_u32_le(buf: &[u8], offset: usize) -> Option<u32> {
    let bytes: [u8; 4] = buf.get(offset..offset + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

fn read_exact_at(file: &mut File, file_len: u64, offset: u64, len: usize) -> Option<Vec<u8>> {
    if offset >= file_len || offset.saturating_add(len as u64) > file_len {
        return None;
    }
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut buf = vec![0u8; len];
    file.read_exact(&mut buf).ok()?;
    Some(buf)
}

fn read_up_to_at(file: &mut File, file_len: u64, offset: u64, max_len: usize) -> Option<Vec<u8>> {
    if offset >= file_len {
        return None;
    }
    let avail = (file_len - offset).min(max_len as u64) as usize;
    if avail == 0 {
        return None;
    }
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut buf = vec![0u8; avail];
    file.read_exact(&mut buf).ok()?;
    Some(buf)
}

fn rva_to_file_offset(sections: &[SectionRange], rva: u32) -> Option<u64> {
    if rva == 0 {
        return None;
    }
    for sec in sections {
        let span = sec.virtual_size.max(sec.size_of_raw_data);
        if span == 0 {
            continue;
        }
        let end = sec.virtual_address.saturating_add(span);
        if rva >= sec.virtual_address && rva < end {
            let delta = rva - sec.virtual_address;
            if delta < sec.size_of_raw_data && sec.pointer_to_raw_data > 0 {
                return Some(sec.pointer_to_raw_data as u64 + delta as u64);
            }
        }
    }
    None
}

fn read_ascii_cstr_at(
    file: &mut File,
    file_len: u64,
    offset: u64,
    max_len: usize,
) -> Option<String> {
    let bytes = read_up_to_at(file, file_len, offset, max_len)?;
    let nul_pos = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    if nul_pos == 0 {
        return None;
    }
    let slice = &bytes[..nul_pos];
    if !slice.iter().all(|&b| (0x20..=0x7E).contains(&b)) {
        return None;
    }
    std::str::from_utf8(slice)
        .ok()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
}

fn parse_import_directory(
    file: &mut File,
    file_len: u64,
    sections: &[SectionRange],
    import_rva: u32,
    dlls: &mut BTreeSet<String>,
) {
    let Some(base_offset) = rva_to_file_offset(sections, import_rva) else {
        return;
    };
    let table_len = MAX_IMPORT_DESCRIPTORS * 20;
    let Some(table) = read_up_to_at(file, file_len, base_offset, table_len) else {
        return;
    };

    for idx in 0..MAX_IMPORT_DESCRIPTORS {
        let pos = idx * 20;
        let Some(chunk) = table.get(pos..pos + 20) else {
            break;
        };
        let oft = read_u32_le(chunk, 0).unwrap_or(0);
        let name_rva = read_u32_le(chunk, 12).unwrap_or(0);
        let ft = read_u32_le(chunk, 16).unwrap_or(0);
        if oft == 0 && name_rva == 0 && ft == 0 {
            break;
        }
        if name_rva == 0 {
            continue;
        }
        if let Some(name_off) = rva_to_file_offset(sections, name_rva) {
            if let Some(name) = read_ascii_cstr_at(file, file_len, name_off, MAX_DLL_NAME_LEN) {
                dlls.insert(name);
            }
        }
    }
}

fn parse_delay_import_directory(
    file: &mut File,
    file_len: u64,
    sections: &[SectionRange],
    delay_rva: u32,
    dlls: &mut BTreeSet<String>,
) {
    let Some(base_offset) = rva_to_file_offset(sections, delay_rva) else {
        return;
    };
    let table_len = MAX_DELAY_IMPORT_DESCRIPTORS * 32;
    let Some(table) = read_up_to_at(file, file_len, base_offset, table_len) else {
        return;
    };

    for idx in 0..MAX_DELAY_IMPORT_DESCRIPTORS {
        let pos = idx * 32;
        let Some(chunk) = table.get(pos..pos + 32) else {
            break;
        };
        let attrs = read_u32_le(chunk, 0).unwrap_or(0);
        let dll_name_rva = read_u32_le(chunk, 4).unwrap_or(0);
        if attrs == 0 && dll_name_rva == 0 {
            break;
        }
        // Bit 0 indicates RVA-based descriptor (modern VC++ / Windows builds).
        if (attrs & 1) == 0 || dll_name_rva == 0 {
            continue;
        }
        if let Some(name_off) = rva_to_file_offset(sections, dll_name_rva) {
            if let Some(name) = read_ascii_cstr_at(file, file_len, name_off, MAX_DLL_NAME_LEN) {
                dlls.insert(name);
            }
        }
    }
}

type ResourceDirListing = (u16, u16, Vec<(u32, u32)>);

fn read_resource_dir_entries(
    file: &mut File,
    file_len: u64,
    dir_offset: u64,
) -> Option<ResourceDirListing> {
    let header = read_exact_at(file, file_len, dir_offset, 16)?;
    let named_count = read_u16_le(&header, 12)?;
    let id_count = read_u16_le(&header, 14)?;
    let total = (named_count as usize)
        .saturating_add(id_count as usize)
        .min(128);
    if total == 0 {
        return None;
    }
    let entries_raw = read_exact_at(file, file_len, dir_offset + 16, total * 8)?;
    let mut entries = Vec::with_capacity(total);
    for i in 0..total {
        let off = i * 8;
        let id = read_u32_le(&entries_raw, off)?;
        let data_or_subdir = read_u32_le(&entries_raw, off + 4)?;
        entries.push((id, data_or_subdir));
    }
    Some((named_count, id_count, entries))
}

fn extract_version_string(raw: &[u8], key: &str) -> Option<String> {
    let key_utf16: Vec<u16> = key.encode_utf16().chain(std::iter::once(0)).collect();
    let key_bytes_len = key_utf16.len() * 2;
    let mut i = 0usize;
    while i + 6 + key_bytes_len <= raw.len() {
        let w_len = read_u16_le(raw, i).unwrap_or(0) as usize;
        let w_val_len = read_u16_le(raw, i + 2).unwrap_or(0) as usize;
        let w_type = read_u16_le(raw, i + 4).unwrap_or(0);

        if w_type == 1 && w_val_len > 0 && w_len >= 6 + key_bytes_len && i + w_len <= raw.len() {
            let candidate_key_slice = &raw[i + 6..i + 6 + key_bytes_len];
            let mut matched = true;
            for (k_idx, &expected) in key_utf16.iter().enumerate() {
                if read_u16_le(candidate_key_slice, k_idx * 2) != Some(expected) {
                    matched = false;
                    break;
                }
            }
            if matched {
                let after_key = i + 6 + key_bytes_len;
                let val_start = (after_key + 3) & !3;
                let val_end = (val_start + w_val_len * 2).min(i + w_len).min(raw.len());
                if val_start < val_end {
                    let mut units = Vec::with_capacity(w_val_len);
                    let mut cur = val_start;
                    while cur + 2 <= val_end {
                        let code = read_u16_le(raw, cur).unwrap_or(0);
                        if code == 0 {
                            break;
                        }
                        units.push(code);
                        cur += 2;
                    }
                    if let Ok(decoded) = String::from_utf16(&units) {
                        let trimmed = decoded.trim();
                        if !trimmed.is_empty() {
                            return Some(trimmed.to_owned());
                        }
                    }
                }
            }
        }
        i += 2;
    }
    None
}

fn parse_version_resource(
    file: &mut File,
    file_len: u64,
    sections: &[SectionRange],
    res_rva: u32,
    info: &mut PeInfo,
) {
    const RT_VERSION: u32 = 16;
    const SUBDIR_BIT: u32 = 0x8000_0000;

    let Some(res_base) = rva_to_file_offset(sections, res_rva) else {
        return;
    };
    let Some((named_1, _, entries_1)) = read_resource_dir_entries(file, file_len, res_base) else {
        return;
    };
    let Some(&(_, type_off)) = entries_1
        .iter()
        .skip(named_1 as usize)
        .find(|&&(id, off)| id == RT_VERSION && (off & SUBDIR_BIT) != 0)
    else {
        return;
    };

    let lvl2_off = res_base + (type_off & !SUBDIR_BIT) as u64;
    let Some((_, _, entries_2)) = read_resource_dir_entries(file, file_len, lvl2_off) else {
        return;
    };
    let Some(&(_, name_off)) = entries_2.iter().find(|&&(_, off)| (off & SUBDIR_BIT) != 0) else {
        return;
    };

    let lvl3_off = res_base + (name_off & !SUBDIR_BIT) as u64;
    let Some((_, _, entries_3)) = read_resource_dir_entries(file, file_len, lvl3_off) else {
        return;
    };
    let Some(&(_, leaf_off)) = entries_3.iter().find(|&&(_, off)| (off & SUBDIR_BIT) == 0) else {
        return;
    };

    let data_entry_off = res_base + leaf_off as u64;
    let Some(data_entry) = read_exact_at(file, file_len, data_entry_off, 16) else {
        return;
    };
    let Some(data_rva) = read_u32_le(&data_entry, 0) else {
        return;
    };
    let Some(data_size) = read_u32_le(&data_entry, 4) else {
        return;
    };
    if data_rva == 0 || data_size == 0 {
        return;
    }
    let Some(data_file_off) = rva_to_file_offset(sections, data_rva) else {
        return;
    };
    let capped_size = (data_size as usize).min(MAX_VERSION_RESOURCE_BYTES);
    let Some(raw) = read_up_to_at(file, file_len, data_file_off, capped_size) else {
        return;
    };

    info.product_name = extract_version_string(&raw, "ProductName");
    info.file_description = extract_version_string(&raw, "FileDescription");
    info.company_name = extract_version_string(&raw, "CompanyName");
    info.file_version = extract_version_string(&raw, "FileVersion")
        .or_else(|| extract_version_string(&raw, "ProductVersion"));
}

/// Inspects a Windows PE32/PE32+ binary without executing it.
/// Returns `None` if the file is unreadable or not a valid PE image.
pub fn inspect_pe_executable(path: &Path) -> Option<PeInfo> {
    let mut file = File::open(path).ok()?;
    let file_len = file.metadata().ok()?.len();
    if file_len < 64 {
        return None;
    }

    let dos_header = read_exact_at(&mut file, file_len, 0, 64)?;
    if &dos_header[0..2] != b"MZ" {
        return None;
    }
    let e_lfanew = read_u32_le(&dos_header, 0x3C)?;
    if !(4..MAX_LFANEW).contains(&e_lfanew) || (e_lfanew as u64) + 24 > file_len {
        return None;
    }

    let pe_and_coff = read_exact_at(&mut file, file_len, e_lfanew as u64, 24)?;
    if &pe_and_coff[0..4] != b"PE\0\0" {
        return None;
    }

    let num_sections = read_u16_le(&pe_and_coff, 6)? as usize;
    let size_of_opt_header = read_u16_le(&pe_and_coff, 20)? as usize;
    let characteristics = read_u16_le(&pe_and_coff, 22)?;
    let is_dll = (characteristics & 0x2000) != 0;

    if size_of_opt_header < 96 {
        return None;
    }
    let opt_offset = e_lfanew as u64 + 24;
    let opt_header = read_exact_at(&mut file, file_len, opt_offset, size_of_opt_header)?;
    let magic = read_u16_le(&opt_header, 0)?;
    let is_64bit = match magic {
        0x10B => false, // PE32
        0x20B => true,  // PE32+
        _ => return None,
    };

    let subsystem = read_u16_le(&opt_header, 68).unwrap_or(0);
    let dd_base = if is_64bit { 112 } else { 96 };
    let num_dd_offset = if is_64bit { 108 } else { 92 };
    let num_rva_and_sizes = read_u32_le(&opt_header, num_dd_offset).unwrap_or(0).min(16) as usize;

    let read_dd_rva = |index: usize| -> Option<(u32, u32)> {
        if index >= num_rva_and_sizes {
            return None;
        }
        let off = dd_base + index * 8;
        let rva = read_u32_le(&opt_header, off)?;
        let size = read_u32_le(&opt_header, off + 4)?;
        if rva == 0 {
            None
        } else {
            Some((rva, size))
        }
    };

    let section_count = num_sections.min(MAX_SECTIONS);
    let sec_table_off = opt_offset + size_of_opt_header as u64;
    let mut sections = Vec::with_capacity(section_count);
    if section_count > 0 {
        if let Some(sec_bytes) = read_exact_at(&mut file, file_len, sec_table_off, section_count * 40)
        {
            for idx in 0..section_count {
                let s = &sec_bytes[idx * 40..(idx + 1) * 40];
                sections.push(SectionRange {
                    virtual_size: read_u32_le(s, 8).unwrap_or(0),
                    virtual_address: read_u32_le(s, 12).unwrap_or(0),
                    size_of_raw_data: read_u32_le(s, 16).unwrap_or(0),
                    pointer_to_raw_data: read_u32_le(s, 20).unwrap_or(0),
                });
            }
        }
    }

    let mut dlls = BTreeSet::new();
    if let Some((import_rva, _)) = read_dd_rva(1) {
        parse_import_directory(&mut file, file_len, &sections, import_rva, &mut dlls);
    }
    if let Some((delay_rva, _)) = read_dd_rva(13) {
        parse_delay_import_directory(&mut file, file_len, &sections, delay_rva, &mut dlls);
    }

    let has_embedded_godot_pck = read_exact_at(&mut file, file_len, file_len - 4, 4)
        .is_some_and(|tail| tail.as_slice() == b"GDPC");

    let mut info = PeInfo {
        is_64bit,
        is_dll,
        subsystem,
        imported_dlls: dlls.into_iter().collect(),
        product_name: None,
        file_description: None,
        company_name: None,
        file_version: None,
        has_embedded_godot_pck,
    };

    if let Some((res_rva, _)) = read_dd_rva(2) {
        parse_version_resource(&mut file, file_len, &sections, res_rva, &mut info);
    }

    Some(info)
}

/// Checks whether a file starts with a valid Linux ELF executable/PIE header.
pub fn is_elf_executable(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut header = [0u8; 18];
    if file.read_exact(&mut header).is_err() {
        return false;
    }
    if &header[0..4] != b"\x7fELF" {
        return false;
    }
    let e_type = u16::from_le_bytes([header[16], header[17]]);
    e_type == 2 || e_type == 3
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tempfile::tempdir;

    /// Builds a minimal valid synthetic PE32 or PE32+ executable with optional
    /// imported DLL names and optional trailing Godot `"GDPC"` magic.
    pub(crate) fn build_synthetic_pe(
        is_64bit: bool,
        subsystem: u16,
        imported_dlls: &[&str],
        append_godot_pck: bool,
    ) -> Vec<u8> {
        let e_lfanew: usize = 0x80;
        let opt_size: usize = if is_64bit { 240 } else { 224 };
        let sec_table_off = e_lfanew + 24 + opt_size;
        let sec_raw_off: usize = 0x400;
        let sec_rva: u32 = 0x1000;

        // Build .idata payload inside the single section starting at RVA 0x1000.
        let mut sec_data = Vec::new();
        let import_rva = if imported_dlls.is_empty() {
            0u32
        } else {
            let desc_table_size = (imported_dlls.len() + 1) * 20;
            sec_data.resize(desc_table_size, 0);
            for (idx, dll) in imported_dlls.iter().enumerate() {
                let name_rva = sec_rva + sec_data.len() as u32;
                sec_data.extend_from_slice(dll.as_bytes());
                sec_data.push(0);
                let desc_off = idx * 20;
                // Set OriginalFirstThunk = 1 so descriptor isn't confused if needed
                sec_data[desc_off..desc_off + 4].copy_from_slice(&1u32.to_le_bytes());
                sec_data[desc_off + 12..desc_off + 16].copy_from_slice(&name_rva.to_le_bytes());
            }
            sec_rva
        };

        if sec_data.len() < 64 {
            sec_data.resize(64, 0);
        }

        let mut buf = vec![0u8; sec_raw_off + sec_data.len()];
        // DOS header
        buf[0..2].copy_from_slice(b"MZ");
        buf[0x3C..0x40].copy_from_slice(&(e_lfanew as u32).to_le_bytes());

        // PE signature + COFF header
        buf[e_lfanew..e_lfanew + 4].copy_from_slice(b"PE\0\0");
        buf[e_lfanew + 6..e_lfanew + 8].copy_from_slice(&1u16.to_le_bytes()); // NumberOfSections
        buf[e_lfanew + 20..e_lfanew + 22].copy_from_slice(&(opt_size as u16).to_le_bytes());
        buf[e_lfanew + 22..e_lfanew + 24].copy_from_slice(&0x0002u16.to_le_bytes()); // Executable

        // Optional header
        let opt = e_lfanew + 24;
        let magic: u16 = if is_64bit { 0x20B } else { 0x10B };
        buf[opt..opt + 2].copy_from_slice(&magic.to_le_bytes());
        buf[opt + 68..opt + 70].copy_from_slice(&subsystem.to_le_bytes());
        let num_dd_off = if is_64bit { opt + 108 } else { opt + 92 };
        buf[num_dd_off..num_dd_off + 4].copy_from_slice(&16u32.to_le_bytes());

        if import_rva != 0 {
            let dd_base = if is_64bit { opt + 112 } else { opt + 96 };
            let imp_dd = dd_base + 8; // DataDirectory[1]
            buf[imp_dd..imp_dd + 4].copy_from_slice(&import_rva.to_le_bytes());
            buf[imp_dd + 4..imp_dd + 8]
                .copy_from_slice(&(((imported_dlls.len() + 1) * 20) as u32).to_le_bytes());
        }

        // Section header
        buf[sec_table_off..sec_table_off + 6].copy_from_slice(b".rdata");
        let vsize = sec_data.len() as u32;
        buf[sec_table_off + 8..sec_table_off + 12].copy_from_slice(&vsize.to_le_bytes());
        buf[sec_table_off + 12..sec_table_off + 16].copy_from_slice(&sec_rva.to_le_bytes());
        buf[sec_table_off + 16..sec_table_off + 20].copy_from_slice(&vsize.to_le_bytes());
        buf[sec_table_off + 20..sec_table_off + 24]
            .copy_from_slice(&(sec_raw_off as u32).to_le_bytes());

        buf[sec_raw_off..sec_raw_off + sec_data.len()].copy_from_slice(&sec_data);

        if append_godot_pck {
            buf.extend_from_slice(b"GDPC");
        }
        buf
    }

    #[test]
    fn parses_synthetic_pe32_and_pe64_imports_subsystem_and_godot_magic() {
        let dir = tempdir().unwrap();

        let pe64_path = dir.path().join("game64.exe");
        let pe64_bytes = build_synthetic_pe(
            true,
            2,
            &["KERNEL32.dll", "d3d11.dll", "XINPUT1_4.DLL"],
            true,
        );
        fs_write_test(&pe64_path, &pe64_bytes);

        let info64 = inspect_pe_executable(&pe64_path).expect("valid PE32+");
        assert!(info64.is_64bit);
        assert!(!info64.is_dll);
        assert_eq!(info64.subsystem, 2);
        assert!(info64.has_embedded_godot_pck);
        assert_eq!(
            info64.imported_dlls,
            vec!["d3d11.dll", "kernel32.dll", "xinput1_4.dll"]
        );

        let pe32_path = dir.path().join("tool32.exe");
        let pe32_bytes = build_synthetic_pe(false, 3, &["KERNEL32.dll"], false);
        fs_write_test(&pe32_path, &pe32_bytes);

        let info32 = inspect_pe_executable(&pe32_path).expect("valid PE32");
        assert!(!info32.is_64bit);
        assert_eq!(info32.subsystem, 3);
        assert!(!info32.has_embedded_godot_pck);
        assert_eq!(info32.imported_dlls, vec!["kernel32.dll"]);
    }

    #[test]
    fn rejects_non_pe_files_safely() {
        let dir = tempdir().unwrap();
        let fake = dir.path().join("fake.exe");
        fs_write_test(&fake, b"MZ-not-a-real-pe-executable-header-at-all");
        assert!(inspect_pe_executable(&fake).is_none());
    }

    fn fs_write_test(path: &Path, bytes: &[u8]) {
        std::fs::write(path, bytes).unwrap();
    }
}
