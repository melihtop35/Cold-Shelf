use coldshelf_core::StlExportResult;
use std::collections::HashMap;
use std::fs;
use std::process::Command;
use tempfile::tempdir;

#[derive(Hash, PartialEq, Eq)]
struct QPoint([i32; 3]);

fn q(v: f32) -> i32 {
    (v * 1000.0).round() as i32
}

fn assert_watertight_binary_stl(bytes: &[u8]) {
    assert!(bytes.len() >= 84, "STL shorter than 84-byte header");
    let tri_count = u32::from_le_bytes(bytes[80..84].try_into().unwrap());
    assert!(tri_count > 0);
    assert_eq!(bytes.len(), 84 + 50 * tri_count as usize);

    let mut directed_edges: HashMap<(QPoint, QPoint), i32> = HashMap::new();
    for i in 0..tri_count as usize {
        let base = 84 + i * 50;
        let read_vec = |offset: usize| -> QPoint {
            let x = f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
            let y = f32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
            let z = f32::from_le_bytes(bytes[offset + 8..offset + 12].try_into().unwrap());
            QPoint([q(x), q(y), q(z)])
        };
        let v0 = read_vec(base + 12);
        let v1 = read_vec(base + 24);
        let v2 = read_vec(base + 36);
        for (a, b) in [
            (QPoint(v0.0), QPoint(v1.0)),
            (QPoint(v1.0), QPoint(v2.0)),
            (QPoint(v2.0), QPoint(v0.0)),
        ] {
            *directed_edges.entry((a, b)).or_insert(0) += 1;
        }
    }

    for ((a, b), count) in &directed_edges {
        let rev = directed_edges
            .get(&(QPoint(b.0), QPoint(a.0)))
            .copied()
            .unwrap_or(0);
        assert_eq!(
            *count, rev,
            "Open or non-manifold edge detected in CLI STL export ({} != {})",
            count, rev
        );
    }
}

#[test]
fn cli_export_stl_writes_watertight_binary_stl_in_tempdir() {
    let dir = tempdir().unwrap();
    let out_stl = dir.path().join("bluray_usb_full.stl");

    let output = Command::new(env!("CARGO_BIN_EXE_coldshelf"))
        .args([
            "export-stl",
            "--template",
            "bluray",
            "--holder",
            "modular_usb",
            "--mode",
            "full_case",
            "--usb-connector",
            "usb_c",
            "--usb-dims",
            "22x9x50",
            "--output",
            out_stl.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("execute coldshelf export-stl");

    assert!(
        output.status.success(),
        "coldshelf export-stl failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let parsed: StlExportResult =
        serde_json::from_slice(&output.stdout).expect("parse StlExportResult JSON");
    assert_eq!(parsed.output_stl_path, out_stl);
    assert_eq!(parsed.min_z_mm, 0.0);
    assert!(parsed.triangle_count > 100);
    assert_eq!(parsed.bytes_written, 84 + 50 * u64::from(parsed.triangle_count));

    let bytes = fs::read(&out_stl).unwrap();
    assert_eq!(bytes.len() as u64, parsed.bytes_written);
    assert_watertight_binary_stl(&bytes);
    assert_eq!(parsed.output_stl_paths.len(), 2);
    let lid = fs::read(&parsed.output_stl_paths[1]).unwrap();
    assert_watertight_binary_stl(&lid);
    assert!(parsed.output_3mf_path.unwrap().exists());
    assert!(parsed.outer_depth_mm.unwrap() > 9.0);
}
