//! Pure-Rust ISO 9660 + Joliet image writer.
//!
//! Writes compliant 2048-byte sector images with Primary Volume Descriptor (ISO 9660)
//! and Supplementary Volume Descriptor (Joliet UCS-2 Level 3, UTF-16BE filenames)
//! so long filenames, lowercase letters, and dot-directories like `.coldshelf`
//! are preserved identically on Windows and Linux / Steam Deck.

use crate::error::{ColdShelfError, Result};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};

pub const SECTOR_SIZE: usize = 2048;

#[derive(Debug, Clone)]
struct DirNode {
    dos_name: String,
    files: Vec<FileNode>,
    subdirs: BTreeMap<String, DirNode>,
}

#[derive(Debug, Clone)]
struct FileNode {
    name: String,
    dos_name: String,
    source_path: PathBuf,
    size_bytes: u64,
    extent_lba: u32,
}

#[derive(Debug, Clone)]
struct FlatDir {
    path_parts: Vec<String>,
    name: String,
    dos_name: String,
    parent_idx_1based: u16,
    pvd_lba: u32,
    pvd_len: u32,
    svd_lba: u32,
    svd_len: u32,
    children_indices: Vec<usize>,
    files: Vec<FileNode>,
}

fn sanitize_dos_char(c: char) -> char {
    let up = c.to_ascii_uppercase();
    if up.is_ascii_alphanumeric() || up == '_' {
        up
    } else {
        '_'
    }
}

fn make_dos_dir_name(name: &str, used: &mut std::collections::HashSet<String>) -> String {
    let cleaned: String = name.chars().map(sanitize_dos_char).take(8).collect();
    let base = if cleaned.is_empty() {
        "DIR".to_owned()
    } else {
        cleaned
    };
    let mut candidate = base.clone();
    let mut idx = 1usize;
    while used.contains(&candidate) {
        let suffix = format!("_{idx}");
        let keep = 8usize.saturating_sub(suffix.len());
        candidate = format!("{}{}", &base[..base.len().min(keep)], suffix);
        idx += 1;
    }
    used.insert(candidate.clone());
    candidate
}

fn make_dos_file_name(name: &str, used: &mut std::collections::HashSet<String>) -> String {
    let (stem_raw, ext_raw) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, e),
        _ => (name, ""),
    };
    let stem: String = stem_raw.chars().map(sanitize_dos_char).take(8).collect();
    let ext: String = ext_raw.chars().map(sanitize_dos_char).take(3).collect();
    let stem = if stem.is_empty() { "FILE".to_owned() } else { stem };

    let mut idx = 0usize;
    loop {
        let s = if idx == 0 {
            stem.clone()
        } else {
            let suffix = format!("_{idx}");
            let keep = 8usize.saturating_sub(suffix.len());
            format!("{}{}", &stem[..stem.len().min(keep)], suffix)
        };
        let candidate = if ext.is_empty() {
            format!("{s}.;1")
        } else {
            format!("{s}.{ext};1")
        };
        if used.insert(candidate.clone()) {
            return candidate;
        }
        idx += 1;
    }
}

fn collect_tree(root: &Path) -> Result<DirNode> {
    if !root.is_dir() {
        return Err(ColdShelfError::InvalidPath(format!(
            "ISO source directory does not exist: {}",
            root.display()
        )));
    }
    collect_dir_recursive(root, String::new())
}

fn collect_dir_recursive(path: &Path, dos_name: String) -> Result<DirNode> {
    let mut raw_entries: Vec<(String, PathBuf, bool)> = Vec::new();
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let fname = entry.file_name().to_string_lossy().into_owned();
        if file_type.is_dir() {
            raw_entries.push((fname, entry.path(), true));
        } else if file_type.is_file() {
            raw_entries.push((fname, entry.path(), false));
        }
    }
    raw_entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut used_dos = std::collections::HashSet::new();
    let mut subdirs = BTreeMap::new();
    let mut files = Vec::new();

    for (fname, fpath, is_dir) in raw_entries {
        if is_dir {
            let dname = make_dos_dir_name(&fname, &mut used_dos);
            let child = collect_dir_recursive(&fpath, dname)?;
            subdirs.insert(fname, child);
        } else {
            let meta = fs::metadata(&fpath)?;
            let size_bytes = meta.len();
            if size_bytes >= 4 * 1024 * 1024 * 1024 {
                return Err(ColdShelfError::IsoFormat(format!(
                    "file '{}' exceeds ISO 9660 4 GiB limit",
                    fpath.display()
                )));
            }
            let dname = make_dos_file_name(&fname, &mut used_dos);
            files.push(FileNode {
                name: fname,
                dos_name: dname,
                source_path: fpath,
                size_bytes,
                extent_lba: 0,
            });
        }
    }

    Ok(DirNode {
        dos_name,
        files,
        subdirs,
    })
}

fn flatten_tree(root: DirNode) -> Vec<FlatDir> {
    let mut flat = Vec::new();
    let mut queue = std::collections::VecDeque::new();
    flat.push(FlatDir {
        path_parts: Vec::new(),
        name: String::new(),
        dos_name: String::new(),
        parent_idx_1based: 1,
        pvd_lba: 0,
        pvd_len: 0,
        svd_lba: 0,
        svd_len: 0,
        children_indices: Vec::new(),
        files: root.files,
    });
    queue.push_back((0usize, root.subdirs));

    while let Some((parent_idx, subdirs)) = queue.pop_front() {
        for (name, sub) in subdirs {
            let child_idx = flat.len();
            let mut parts = flat[parent_idx].path_parts.clone();
            parts.push(name.clone());
            flat.push(FlatDir {
                path_parts: parts,
                name,
                dos_name: sub.dos_name,
                parent_idx_1based: (parent_idx + 1) as u16,
                pvd_lba: 0,
                pvd_len: 0,
                svd_lba: 0,
                svd_len: 0,
                children_indices: Vec::new(),
                files: sub.files,
            });
            flat[parent_idx].children_indices.push(child_idx);
            queue.push_back((child_idx, sub.subdirs));
        }
    }

    flat
}

fn write_both_u16(buf: &mut [u8], val: u16) {
    buf[0..2].copy_from_slice(&val.to_le_bytes());
    buf[2..4].copy_from_slice(&val.to_be_bytes());
}

fn write_both_u32(buf: &mut [u8], val: u32) {
    buf[0..4].copy_from_slice(&val.to_le_bytes());
    buf[4..8].copy_from_slice(&val.to_be_bytes());
}

fn encode_utf16be(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * 2);
    for unit in s.encode_utf16() {
        out.extend_from_slice(&unit.to_be_bytes());
    }
    out
}

fn pad_ascii(s: &str, len: usize) -> Vec<u8> {
    let mut out = vec![b' '; len];
    let bytes = s.as_bytes();
    let n = bytes.len().min(len);
    out[..n].copy_from_slice(&bytes[..n]);
    out
}

fn pad_utf16be(s: &str, byte_len: usize) -> Vec<u8> {
    let mut out = vec![0u8; byte_len];
    let encoded = encode_utf16be(s);
    let n = encoded.len().min(byte_len - (byte_len % 2));
    out[..n].copy_from_slice(&encoded[..n]);
    // Pad remaining UCS-2 code units with spaces (0x0020)
    let mut i = n;
    while i + 1 < byte_len {
        out[i] = 0x00;
        out[i + 1] = 0x20;
        i += 2;
    }
    out
}

fn build_dir_record(extent_lba: u32, data_len: u32, is_dir: bool, ident: &[u8]) -> Vec<u8> {
    let mut rec_len = 33 + ident.len();
    if rec_len % 2 == 1 {
        rec_len += 1;
    }
    let mut rec = vec![0u8; rec_len];
    rec[0] = rec_len as u8;
    rec[1] = 0; // extended attribute length
    write_both_u32(&mut rec[2..10], extent_lba);
    write_both_u32(&mut rec[10..18], data_len);
    // Recording date/time (2026-11-26 12:00:00 UTC)
    rec[18] = 126; // years since 1900
    rec[19] = 11;
    rec[20] = 26;
    rec[21] = 12;
    rec[22] = 0;
    rec[23] = 0;
    rec[24] = 0; // UTC offset
    rec[25] = if is_dir { 0x02 } else { 0x00 };
    write_both_u16(&mut rec[28..32], 1); // volume sequence number
    rec[32] = ident.len() as u8;
    rec[33..33 + ident.len()].copy_from_slice(ident);
    rec
}

fn pack_dir_sectors(records: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut sector_used = 0usize;

    for rec in records {
        if sector_used + rec.len() > SECTOR_SIZE {
            out.resize(out.len() + (SECTOR_SIZE - sector_used), 0);
            sector_used = 0;
        }
        out.extend_from_slice(rec);
        sector_used += rec.len();
    }

    if sector_used > 0 || out.is_empty() {
        out.resize(out.len() + (SECTOR_SIZE - sector_used), 0);
    }

    out
}

fn compute_dir_bytes_len(records: &[Vec<u8>]) -> u32 {
    pack_dir_sectors(records).len() as u32
}

fn build_dir_records_for(flat: &[FlatDir], idx: usize, joliet: bool) -> Vec<Vec<u8>> {
    let dir = &flat[idx];
    let parent_idx = (dir.parent_idx_1based as usize).saturating_sub(1);
    let self_lba = if joliet { dir.svd_lba } else { dir.pvd_lba };
    let self_len = if joliet { dir.svd_len } else { dir.pvd_len };
    let parent_lba = if joliet {
        flat[parent_idx].svd_lba
    } else {
        flat[parent_idx].pvd_lba
    };
    let parent_len = if joliet {
        flat[parent_idx].svd_len
    } else {
        flat[parent_idx].pvd_len
    };

    let mut recs = Vec::new();
    recs.push(build_dir_record(self_lba, self_len, true, &[0x00]));
    recs.push(build_dir_record(parent_lba, parent_len, true, &[0x01]));

    // Interleave subdirs & files sorted by identifier name
    enum ChildRef<'a> {
        Dir(usize),
        File(&'a FileNode),
    }
    let mut children: Vec<(String, ChildRef<'_>)> = Vec::new();
    for &cidx in &dir.children_indices {
        let key = if joliet {
            flat[cidx].name.clone()
        } else {
            flat[cidx].dos_name.clone()
        };
        children.push((key, ChildRef::Dir(cidx)));
    }
    for f in &dir.files {
        let key = if joliet {
            f.name.clone()
        } else {
            f.dos_name.clone()
        };
        children.push((key, ChildRef::File(f)));
    }
    children.sort_by(|a, b| a.0.cmp(&b.0));

    for (name, item) in children {
        let ident = if joliet {
            encode_utf16be(&name)
        } else {
            name.into_bytes()
        };
        match item {
            ChildRef::Dir(cidx) => {
                let lba = if joliet {
                    flat[cidx].svd_lba
                } else {
                    flat[cidx].pvd_lba
                };
                let len = if joliet {
                    flat[cidx].svd_len
                } else {
                    flat[cidx].pvd_len
                };
                recs.push(build_dir_record(lba, len, true, &ident));
            }
            ChildRef::File(f) => {
                recs.push(build_dir_record(f.extent_lba, f.size_bytes as u32, false, &ident));
            }
        }
    }

    recs
}

fn build_path_table(flat: &[FlatDir], joliet: bool, big_endian: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for (idx, dir) in flat.iter().enumerate() {
        let ident = if idx == 0 {
            vec![0x00]
        } else if joliet {
            encode_utf16be(&dir.name)
        } else {
            dir.dos_name.as_bytes().to_vec()
        };
        out.push(ident.len() as u8);
        out.push(0); // extended attribute length
        let lba = if joliet { dir.svd_lba } else { dir.pvd_lba };
        if big_endian {
            out.extend_from_slice(&lba.to_be_bytes());
            out.extend_from_slice(&dir.parent_idx_1based.to_be_bytes());
        } else {
            out.extend_from_slice(&lba.to_le_bytes());
            out.extend_from_slice(&dir.parent_idx_1based.to_le_bytes());
        }
        out.extend_from_slice(&ident);
        if ident.len() % 2 == 1 {
            out.push(0);
        }
    }
    out
}

fn sectors_for_bytes(len: u64) -> u32 {
    len.div_ceil(SECTOR_SIZE as u64).max(1) as u32
}

#[allow(clippy::too_many_arguments)]
fn build_volume_descriptor(
    vol_type: u8,
    volume_id: &str,
    total_sectors: u32,
    path_table_size: u32,
    l_path_lba: u32,
    m_path_lba: u32,
    root_record: &[u8],
    joliet: bool,
) -> [u8; SECTOR_SIZE] {
    let mut vd = [0u8; SECTOR_SIZE];
    vd[0] = vol_type;
    vd[1..6].copy_from_slice(b"CD001");
    vd[6] = 1; // version

    if joliet {
        vd[8..40].copy_from_slice(&pad_utf16be("COLDSHELF", 32));
        vd[40..72].copy_from_slice(&pad_utf16be(volume_id, 32));
        // Joliet UCS-2 Level 3 escape sequence
        vd[88] = 0x25;
        vd[89] = 0x2F;
        vd[90] = 0x45;
    } else {
        vd[8..40].copy_from_slice(&pad_ascii("COLDSHELF", 32));
        vd[40..72].copy_from_slice(&pad_ascii(volume_id, 32));
    }

    write_both_u32(&mut vd[80..88], total_sectors);
    write_both_u16(&mut vd[120..124], 1); // volume set size
    write_both_u16(&mut vd[124..128], 1); // volume seq number
    write_both_u16(&mut vd[128..132], SECTOR_SIZE as u16);
    write_both_u32(&mut vd[132..140], path_table_size);
    vd[140..144].copy_from_slice(&l_path_lba.to_le_bytes());
    vd[148..152].copy_from_slice(&m_path_lba.to_be_bytes());
    vd[156..190].copy_from_slice(&root_record[..34]);

    let pub_id = if joliet {
        pad_utf16be("COLDSHELF PRESERVATION STUDIO", 128)
    } else {
        pad_ascii("COLDSHELF PRESERVATION STUDIO", 128)
    };
    vd[318..446].copy_from_slice(&pub_id);
    let app_id = if joliet {
        pad_utf16be("COLDSHELF-CORE", 128)
    } else {
        pad_ascii("COLDSHELF-CORE", 128)
    };
    vd[574..702].copy_from_slice(&app_id);

    vd[813..830].copy_from_slice(b"2026112612000000\0");
    vd[830..847].copy_from_slice(b"2026112612000000\0");
    vd[847..864].copy_from_slice(b"0000000000000000\0");
    vd[864..881].copy_from_slice(b"0000000000000000\0");
    vd[881] = 1; // file structure version

    vd
}

/// Writes an entire directory tree to an ISO 9660 + Joliet image file at `iso_path`.
pub fn write_directory_to_iso(source_dir: &Path, iso_path: &Path, volume_id: &str) -> Result<()> {
    let root = collect_tree(source_dir)?;
    let mut flat = flatten_tree(root);

    // 1. Compute directory byte sizes first (independent of LBAs)
    for idx in 0..flat.len() {
        let pvd_recs = build_dir_records_for(&flat, idx, false);
        flat[idx].pvd_len = compute_dir_bytes_len(&pvd_recs);
        let svd_recs = build_dir_records_for(&flat, idx, true);
        flat[idx].svd_len = compute_dir_bytes_len(&svd_recs);
    }

    // 2. Measure path tables (byte size is independent of LBAs)
    let pvd_pt_bytes = build_path_table(&flat, false, false).len() as u32;
    let pvd_pt_sectors = sectors_for_bytes(pvd_pt_bytes as u64);
    let svd_pt_bytes = build_path_table(&flat, true, false).len() as u32;
    let svd_pt_sectors = sectors_for_bytes(svd_pt_bytes as u64);

    // Sectors 0..15: system area, 16: PVD, 17: SVD, 18: Terminator
    let mut cursor_lba = 19u32;
    let pvd_l_pt_lba = cursor_lba;
    cursor_lba += pvd_pt_sectors;
    let pvd_m_pt_lba = cursor_lba;
    cursor_lba += pvd_pt_sectors;
    let svd_l_pt_lba = cursor_lba;
    cursor_lba += svd_pt_sectors;
    let svd_m_pt_lba = cursor_lba;
    cursor_lba += svd_pt_sectors;

    // Assign directory LBAs (PVD tree then SVD tree)
    for dir in &mut flat {
        dir.pvd_lba = cursor_lba;
        cursor_lba += sectors_for_bytes(dir.pvd_len as u64);
    }
    for dir in &mut flat {
        dir.svd_lba = cursor_lba;
        cursor_lba += sectors_for_bytes(dir.svd_len as u64);
    }

    // Assign file extent LBAs (note: empty files point to valid sector `cursor_lba`)
    for dir in &mut flat {
        for file in &mut dir.files {
            file.extent_lba = cursor_lba;
            if file.size_bytes > 0 {
                cursor_lba += file.size_bytes.div_ceil(SECTOR_SIZE as u64) as u32;
            }
        }
    }
    // Add 1 trailing empty sector if zero-byte files only
    let total_sectors = cursor_lba.max(20) + 1;

    // 3. Build path tables and volume descriptors now that LBAs are finalized
    let mut pvd_l_pt = build_path_table(&flat, false, false);
    pvd_l_pt.resize((pvd_pt_sectors as usize) * SECTOR_SIZE, 0);
    let mut pvd_m_pt = build_path_table(&flat, false, true);
    pvd_m_pt.resize((pvd_pt_sectors as usize) * SECTOR_SIZE, 0);

    let mut svd_l_pt = build_path_table(&flat, true, false);
    svd_l_pt.resize((svd_pt_sectors as usize) * SECTOR_SIZE, 0);
    let mut svd_m_pt = build_path_table(&flat, true, true);
    svd_m_pt.resize((svd_pt_sectors as usize) * SECTOR_SIZE, 0);

    let pvd_root_rec = build_dir_record(flat[0].pvd_lba, flat[0].pvd_len, true, &[0x00]);
    let svd_root_rec = build_dir_record(flat[0].svd_lba, flat[0].svd_len, true, &[0x00]);

    let clean_vol_id: String = volume_id
        .chars()
        .map(sanitize_dos_char)
        .take(32)
        .collect();
    let pvd = build_volume_descriptor(
        1,
        &clean_vol_id,
        total_sectors,
        pvd_pt_bytes,
        pvd_l_pt_lba,
        pvd_m_pt_lba,
        &pvd_root_rec,
        false,
    );
    let svd = build_volume_descriptor(
        2,
        &clean_vol_id,
        total_sectors,
        svd_pt_bytes,
        svd_l_pt_lba,
        svd_m_pt_lba,
        &svd_root_rec,
        true,
    );
    let mut term = [0u8; SECTOR_SIZE];
    term[0] = 255;
    term[1..6].copy_from_slice(b"CD001");
    term[6] = 1;

    if let Some(parent) = iso_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let out_file = File::create(iso_path)?;
    let mut writer = BufWriter::with_capacity(256 * 1024, out_file);

    // Sectors 0..15: System area
    let zero_sector = [0u8; SECTOR_SIZE];
    for _ in 0..16 {
        writer.write_all(&zero_sector)?;
    }
    writer.write_all(&pvd)?;
    writer.write_all(&svd)?;
    writer.write_all(&term)?;

    writer.write_all(&pvd_l_pt)?;
    writer.write_all(&pvd_m_pt)?;
    writer.write_all(&svd_l_pt)?;
    writer.write_all(&svd_m_pt)?;

    for idx in 0..flat.len() {
        let recs = build_dir_records_for(&flat, idx, false);
        writer.write_all(&pack_dir_sectors(&recs))?;
    }
    for idx in 0..flat.len() {
        let recs = build_dir_records_for(&flat, idx, true);
        writer.write_all(&pack_dir_sectors(&recs))?;
    }

    // Stream file extents
    let mut copy_buf = vec![0u8; 64 * 1024];
    for dir in &flat {
        for fnode in &dir.files {
            if fnode.size_bytes == 0 {
                continue;
            }
            let mut src = File::open(&fnode.source_path)?;
            let mut written = 0u64;
            loop {
                let n = src.read(&mut copy_buf)?;
                if n == 0 {
                    break;
                }
                writer.write_all(&copy_buf[..n])?;
                written += n as u64;
            }
            let rem = (written as usize) % SECTOR_SIZE;
            if rem != 0 {
                writer.write_all(&zero_sector[..(SECTOR_SIZE - rem)])?;
            }
        }
    }

    // Final trailing padding sector
    writer.write_all(&zero_sector)?;
    writer.flush()?;
    Ok(())
}
