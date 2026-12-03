use coldshelf_core::StlExportResult;
use std::fs;
use std::process::Command;
use tempfile::tempdir;

fn assert_binary_stl(bytes: &[u8]) {
    assert!(bytes.len() >= 84, "STL shorter than 84-byte header");
    let tri_count = u32::from_le_bytes(bytes[80..84].try_into().unwrap());
    assert!(tri_count > 0);
    assert_eq!(bytes.len(), 84 + 50 * tri_count as usize);
    for i in 0..tri_count as usize {
        let start = 84 + i * 50;
        for offset in (start..start + 48).step_by(4) {
            assert!(f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()).is_finite());
        }
    }
}

#[test]
fn cli_export_stl_writes_three_binary_parts_in_tempdir() {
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
            "22x4x50",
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
    assert_eq!(
        parsed.bytes_written,
        84 + 50 * u64::from(parsed.triangle_count)
    );

    let bytes = fs::read(&out_stl).unwrap();
    assert_eq!(bytes.len() as u64, parsed.bytes_written);
    assert_binary_stl(&bytes);
    assert_eq!(parsed.output_stl_paths.len(), 3);
    assert!(parsed.output_stl_paths[1].ends_with("bluray_usb_full_lid.stl"));
    assert!(parsed.output_stl_paths[2].ends_with("bluray_usb_full_holder.stl"));
    for path in parsed.output_stl_paths.iter().skip(1) {
        assert!(path.exists());
        assert_binary_stl(&fs::read(path).unwrap());
    }
    assert!(!out_stl.with_extension("3mf").exists());
    assert_eq!(parsed.outer_depth_mm, Some(14.0));
}
