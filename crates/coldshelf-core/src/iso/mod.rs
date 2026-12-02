//! Pure-Rust ISO 9660 (+ Joliet) split optical image builder and reader.
//!
//! Emits burn-ready sequential `Disk1.iso`, `Disk2.iso`, ... files
//! without requiring a physical optical drive.

pub mod reader;
pub mod writer;

use crate::error::{ColdShelfError, Result};
use crate::model::MediaPreset;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Target optical disc layout parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsoBuildTarget {
    pub preset: MediaPreset,
    pub custom_capacity_bytes: Option<u64>,
}

/// Sanitizes a game title into a clean directory slug per `SPEC.md`.
pub fn sanitize_slug(title: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        "coldshelf-archive".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Builds sequential `Disk1.iso`, `Disk2.iso`, ... from staged volume directories.
pub fn build_split_isos(
    volume_dirs: &[PathBuf],
    output_dir: &Path,
    game_title: &str,
) -> Result<Vec<PathBuf>> {
    build_split_isos_with_cancel(volume_dirs, output_dir, game_title, None)
}

/// Builds sequential `Disk1.iso`, `Disk2.iso`, ... with cooperative cancellation.
pub fn build_split_isos_with_cancel(
    volume_dirs: &[PathBuf],
    output_dir: &Path,
    game_title: &str,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<PathBuf>> {
    let slug = sanitize_slug(game_title);
    let iso_folder = output_dir.join(slug);
    fs::create_dir_all(&iso_folder)?;

    let mut generated = Vec::with_capacity(volume_dirs.len());
    for (idx, vol_dir) in volume_dirs.iter().enumerate() {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            for p in &generated {
                let _ = fs::remove_file(p);
            }
            let _ = fs::remove_dir(&iso_folder);
            return Err(ColdShelfError::Cancelled);
        }
        let disk_num = idx + 1;
        let iso_path = iso_folder.join(format!("Disk{disk_num}.iso"));
        let volume_id = format!("COLDSHELF_D{disk_num:02}");
        writer::write_directory_to_iso(vol_dir, &iso_path, &volume_id)?;
        generated.push(iso_path);
    }
    Ok(generated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use reader::IsoImage;
    use tempfile::tempdir;

    #[test]
    fn round_trip_iso_9660_joliet_preserves_nested_and_dot_dirs() {
        let tmp = tempdir().unwrap();
        let src = tmp.path().join("vol1");
        fs::create_dir_all(src.join(".coldshelf/store_snapshot")).unwrap();
        fs::create_dir_all(src.join("payload")).unwrap();

        let toml_bytes = b"spec_version = \"1.0\"\narchive_id = \"test\"\n";
        let b3_bytes = b"0000  bin/game.exe\n";
        let payload_bytes = vec![0x5Au8; 10_000];

        fs::write(src.join("coldshelf.toml"), toml_bytes).unwrap();
        fs::write(src.join(".coldshelf/checksums.b3"), b3_bytes).unwrap();
        fs::write(
            src.join(".coldshelf/store_snapshot/appmanifest_620.acf"),
            b"\"AppState\" {}",
        )
        .unwrap();
        fs::write(src.join("payload/data.tar.zst.001"), &payload_bytes).unwrap();

        let out_dir = tmp.path().join("isos");
        let isos = build_split_isos(&[src], &out_dir, "Portal 2!").unwrap();
        assert_eq!(isos.len(), 1);
        assert!(isos[0].ends_with("portal-2/Disk1.iso"));

        let image = IsoImage::open(&isos[0]).unwrap();
        assert_eq!(image.read_file_to_vec("coldshelf.toml").unwrap(), toml_bytes);
        assert_eq!(
            image.read_file_to_vec(".coldshelf/checksums.b3").unwrap(),
            b3_bytes
        );
        assert_eq!(
            image
                .read_file_to_vec(".coldshelf/store_snapshot/appmanifest_620.acf")
                .unwrap(),
            b"\"AppState\" {}"
        );
        assert_eq!(
            image
                .read_file_to_vec("payload/data.tar.zst.001")
                .unwrap(),
            payload_bytes
        );
    }
}
