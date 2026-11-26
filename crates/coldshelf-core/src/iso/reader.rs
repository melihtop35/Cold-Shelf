//! Pure-Rust ISO 9660 + Joliet image reader.
//!
//! Allows ColdShelf to inspect, verify, and stream-extract `DiskN.iso` images
//! directly without requiring OS-level mounting or root privileges.

use crate::error::{ColdShelfError, Result};
use crate::iso::writer::SECTOR_SIZE;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
struct IsoEntry {
    extent_lba: u32,
    size_bytes: u32,
    is_dir: bool,
}

/// Opened ISO 9660 / Joliet image with indexed file lookup.
#[derive(Debug)]
pub struct IsoImage {
    iso_path: PathBuf,
    files: BTreeMap<String, IsoEntry>,
}

/// Bounded streaming reader for a single file extent inside an `.iso` image.
pub struct IsoFileReader {
    file: File,
    remaining: u64,
}

impl Read for IsoFileReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.remaining == 0 || buf.is_empty() {
            return Ok(0);
        }
        let max_len = (buf.len() as u64).min(self.remaining) as usize;
        let n = self.file.read(&mut buf[..max_len])?;
        self.remaining -= n as u64;
        Ok(n)
    }
}

fn read_sector(file: &mut File, lba: u32) -> Result<[u8; SECTOR_SIZE]> {
    file.seek(SeekFrom::Start((lba as u64) * (SECTOR_SIZE as u64)))?;
    let mut sec = [0u8; SECTOR_SIZE];
    file.read_exact(&mut sec)?;
    Ok(sec)
}

fn decode_joliet_name(raw: &[u8]) -> String {
    let mut units = Vec::with_capacity(raw.len() / 2);
    for &[hi, lo] in raw.as_chunks::<2>().0 {
        units.push(u16::from_be_bytes([hi, lo]));
    }
    String::from_utf16_lossy(&units)
}

fn decode_iso_name(raw: &[u8], joliet: bool) -> String {
    if joliet {
        decode_joliet_name(raw)
    } else {
        let s = String::from_utf8_lossy(raw);
        s.split(';').next().unwrap_or(&s).to_owned()
    }
}

fn read_dir_entries(
    file: &mut File,
    lba: u32,
    byte_len: u32,
    joliet: bool,
) -> Result<Vec<(String, IsoEntry)>> {
    let mut data = vec![0u8; byte_len as usize];
    file.seek(SeekFrom::Start((lba as u64) * (SECTOR_SIZE as u64)))?;
    file.read_exact(&mut data)?;

    let mut out = Vec::new();
    let mut offset = 0usize;

    while offset < data.len() {
        let rec_len = data[offset] as usize;
        if rec_len == 0 {
            // Advance to next 2048-byte sector boundary
            let next_sector = ((offset / SECTOR_SIZE) + 1) * SECTOR_SIZE;
            offset = next_sector;
            continue;
        }
        if offset + rec_len > data.len() || rec_len < 34 {
            return Err(ColdShelfError::IsoFormat(
                "truncated ISO 9660 directory record".to_owned(),
            ));
        }

        let rec = &data[offset..offset + rec_len];
        let extent_lba = u32::from_le_bytes([rec[2], rec[3], rec[4], rec[5]]);
        let size_bytes = u32::from_le_bytes([rec[10], rec[11], rec[12], rec[13]]);
        let flags = rec[25];
        let is_dir = (flags & 0x02) != 0;
        let ident_len = rec[32] as usize;
        if 33 + ident_len > rec_len {
            return Err(ColdShelfError::IsoFormat(
                "invalid identifier length in ISO directory record".to_owned(),
            ));
        }

        let ident = &rec[33..33 + ident_len];
        // Skip '.' (0x00) and '..' (0x01)
        if !(ident.len() == 1 && (ident[0] == 0x00 || ident[0] == 0x01)) {
            let name = decode_iso_name(ident, joliet);
            if !name.is_empty() {
                out.push((
                    name,
                    IsoEntry {
                        extent_lba,
                        size_bytes,
                        is_dir,
                    },
                ));
            }
        }

        offset += rec_len;
    }

    Ok(out)
}

impl IsoImage {
    /// Opens an ISO 9660 / Joliet image and indexes all files.
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let mut pvd_root: Option<(u32, u32)> = None;
        let mut joliet_root: Option<(u32, u32)> = None;

        for sector in 16u32..32u32 {
            let vd = read_sector(&mut file, sector)?;
            if &vd[1..6] != b"CD001" {
                return Err(ColdShelfError::IsoFormat(
                    "missing CD001 ISO 9660 signature".to_owned(),
                ));
            }
            let vd_type = vd[0];
            if vd_type == 255 {
                break;
            }
            let root_lba = u32::from_le_bytes([vd[158], vd[159], vd[160], vd[161]]);
            let root_len = u32::from_le_bytes([vd[166], vd[167], vd[168], vd[169]]);
            if vd_type == 1 && pvd_root.is_none() {
                pvd_root = Some((root_lba, root_len));
            } else if vd_type == 2
                && vd[88] == 0x25
                && vd[89] == 0x2F
                && matches!(vd[90], 0x40 | 0x43 | 0x45)
            {
                joliet_root = Some((root_lba, root_len));
            }
        }

        let (use_joliet, root_lba, root_len) = match (joliet_root, pvd_root) {
            (Some((lba, len)), _) => (true, lba, len),
            (None, Some((lba, len))) => (false, lba, len),
            (None, None) => {
                return Err(ColdShelfError::IsoFormat(
                    "no primary or Joliet volume descriptor found".to_owned(),
                ));
            }
        };

        let mut files = BTreeMap::new();
        let mut stack = vec![(String::new(), root_lba, root_len)];
        while let Some((prefix, lba, len)) = stack.pop() {
            for (name, entry) in read_dir_entries(&mut file, lba, len, use_joliet)? {
                let rel = if prefix.is_empty() {
                    name
                } else {
                    format!("{prefix}/{name}")
                };
                if entry.is_dir {
                    stack.push((rel, entry.extent_lba, entry.size_bytes));
                } else {
                    files.insert(rel, entry);
                }
            }
        }

        Ok(Self {
            iso_path: path.to_path_buf(),
            files,
        })
    }

    /// Lists all indexed POSIX relative file paths inside the ISO.
    pub fn list_files(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }

    /// Opens a streaming reader for `rel_path` inside the ISO.
    pub fn open_file_reader(&self, rel_path: &str) -> Result<IsoFileReader> {
        let normalized = rel_path.trim_start_matches("./").trim_start_matches('/');
        let entry = self.files.get(normalized).ok_or_else(|| {
            ColdShelfError::IsoFormat(format!(
                "file '{normalized}' not found in ISO '{}'",
                self.iso_path.display()
            ))
        })?;
        let mut file = File::open(&self.iso_path)?;
        file.seek(SeekFrom::Start(
            (entry.extent_lba as u64) * (SECTOR_SIZE as u64),
        ))?;
        Ok(IsoFileReader {
            file,
            remaining: entry.size_bytes as u64,
        })
    }

    /// Reads an entire small file (such as `coldshelf.toml` or `checksums.b3`) from the ISO.
    pub fn read_file_to_vec(&self, rel_path: &str) -> Result<Vec<u8>> {
        let mut reader = self.open_file_reader(rel_path)?;
        let mut out = Vec::new();
        reader.read_to_end(&mut out)?;
        Ok(out)
    }
}
