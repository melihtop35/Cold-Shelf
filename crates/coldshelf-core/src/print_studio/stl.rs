//! 1:1 millimeter binary STL exporter for ColdShelf physical cases and media adapters.
//!
//! Coordinates follow standard 3D-printing Z-up convention with `1.0 unit = 1.0 mm` and
//! `min_z == 0.0 mm` (flat bed alignment). Both export modes use the same generated
//! modular media holder; full cases also include the supplied case meshes.

use super::case_geometry::PrintableCasePart;
use super::model::{BoxArtDesign, StlExportMode, StlExportResult};
use crate::error::{ColdShelfError, Result};
use std::fs;
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone, Copy)]
struct Triangle {
    normal: [f32; 3],
    v0: [f32; 3],
    v1: [f32; 3],
    v2: [f32; 3],
}

#[derive(Default)]
struct MeshBuilder {
    triangles: Vec<Triangle>,
}

impl MeshBuilder {
    fn push_tri(&mut self, v0: [f32; 3], v1: [f32; 3], v2: [f32; 3]) {
        for p in [v0, v1, v2] {
            if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
                return;
            }
        }
        let ux = v1[0] - v0[0];
        let uy = v1[1] - v0[1];
        let uz = v1[2] - v0[2];
        let vx = v2[0] - v0[0];
        let vy = v2[1] - v0[1];
        let vz = v2[2] - v0[2];

        let nx = uy * vz - uz * vy;
        let ny = uz * vx - ux * vz;
        let nz = ux * vy - uy * vx;
        let len = (nx * nx + ny * ny + nz * nz).sqrt();
        if len < 1e-8 || !len.is_finite() {
            return;
        }
        self.triangles.push(Triangle {
            normal: [nx / len, ny / len, nz / len],
            v0,
            v1,
            v2,
        });
    }

    fn bounds(&self) -> (f32, f32, f32, f32) {
        if self.triangles.is_empty() {
            return (0.0, 0.0, 0.0, 0.0);
        }
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut min_z = f32::INFINITY;
        let mut max_z = f32::NEG_INFINITY;

        for tri in &self.triangles {
            for v in [tri.v0, tri.v1, tri.v2] {
                min_x = min_x.min(v[0]);
                max_x = max_x.max(v[0]);
                min_y = min_y.min(v[1]);
                max_y = max_y.max(v[1]);
                min_z = min_z.min(v[2]);
                max_z = max_z.max(v[2]);
            }
        }
        (
            (max_x - min_x).max(0.0),
            (max_y - min_y).max(0.0),
            (max_z - min_z).max(0.0),
            min_z,
        )
    }
}

fn part_to_mesh(part: &PrintableCasePart) -> Result<MeshBuilder> {
    let mut mesh = MeshBuilder::default();
    for triangle in &part.triangles {
        let before = mesh.triangles.len();
        mesh.push_tri(
            part.vertices_mm[triangle[0] as usize],
            part.vertices_mm[triangle[1] as usize],
            part.vertices_mm[triangle[2] as usize],
        );
        if mesh.triangles.len() == before {
            return Err(ColdShelfError::InvalidPath(format!(
                "Invalid triangle in printable {} mesh: {:?}",
                part.name,
                triangle.map(|index| part.vertices_mm[index as usize])
            )));
        }
    }
    Ok(mesh)
}

fn write_binary_stl(path: &Path, header_label: &str, mesh: &MeshBuilder) -> Result<u64> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let mut header = [b' '; 80];
    let bytes = header_label.as_bytes();
    let copy_len = bytes.len().min(80);
    header[..copy_len].copy_from_slice(&bytes[..copy_len]);

    let tri_count = u32::try_from(mesh.triangles.len())
        .map_err(|_| ColdShelfError::InvalidPath("STL triangle count overflow".to_owned()))?;

    let mut file = fs::File::create(path)?;
    file.write_all(&header)?;
    file.write_all(&tri_count.to_le_bytes())?;

    for tri in &mesh.triangles {
        for f in tri.normal {
            file.write_all(&f.to_le_bytes())?;
        }
        for v in [tri.v0, tri.v1, tri.v2] {
            for f in v {
                file.write_all(&f.to_le_bytes())?;
            }
        }
        file.write_all(&0_u16.to_le_bytes())?;
    }
    file.flush()?;

    Ok(84 + (mesh.triangles.len() as u64) * 50)
}

/// Generates a 1:1 millimeter, Z-up, bed-aligned binary STL file for the selected design and mode.
pub fn export_case_stl(
    design: &BoxArtDesign,
    mode: StlExportMode,
    output_stl_path: &Path,
) -> Result<StlExportResult> {
    if mode == StlExportMode::FullPrintableCase {
        let case = super::case_geometry::build_printable_case(design)?;
        if !output_stl_path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("stl"))
        {
            return Err(ColdShelfError::InvalidPath(
                "Full printable case output path must use the .stl extension".to_owned(),
            ));
        }
        let stem = output_stl_path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| {
                ColdShelfError::InvalidPath("STL output path must have a valid filename".to_owned())
            })?;
        let paths: Vec<_> = case
            .print_parts
            .iter()
            .map(|part| match part.name.as_str() {
                "body" => output_stl_path.to_path_buf(),
                name => output_stl_path.with_file_name(format!("{stem}_{name}.stl")),
            })
            .collect();
        let mut first_mesh = None;
        let mut bytes_written = 0;
        for (part, path) in case.print_parts.iter().zip(&paths) {
            let mesh = part_to_mesh(part)?;
            let part_bytes = write_binary_stl(path, &format!("ColdShelf {}", part.name), &mesh)?;
            if first_mesh.is_none() {
                bytes_written = part_bytes;
                first_mesh = Some(mesh);
            }
        }
        let mesh = first_mesh
            .ok_or_else(|| ColdShelfError::InvalidPath("No printable case parts".to_owned()))?;
        let (bbox_width_mm, bbox_depth_mm, bbox_height_mm, min_z_mm) = mesh.bounds();
        return Ok(StlExportResult {
            output_stl_path: output_stl_path.to_path_buf(),
            output_stl_paths: paths,
            outer_depth_mm: Some(case.outer_depth_mm),
            template: design.template,
            mode,
            media_holder: design.media_holder,
            triangle_count: mesh.triangles.len() as u32,
            bytes_written,
            bbox_width_mm,
            bbox_depth_mm,
            bbox_height_mm,
            min_z_mm,
        });
    }
    let mesh = part_to_mesh(&super::case_geometry::build_printable_holder(design)?)?;

    if mesh.triangles.is_empty() {
        return Err(ColdShelfError::InvalidPath(
            "Generated STL mesh is empty".to_owned(),
        ));
    }

    let (bbox_w, bbox_d, bbox_h, min_z) = mesh.bounds();
    let header_label = format!(
        "ColdShelf 1:1mm STL | {:?} | {:?} | {:?}",
        design.template, mode, design.media_holder
    );
    let bytes_written = write_binary_stl(output_stl_path, &header_label, &mesh)?;

    Ok(StlExportResult {
        output_stl_path: output_stl_path.to_path_buf(),
        output_stl_paths: vec![output_stl_path.to_path_buf()],
        outer_depth_mm: None,
        template: design.template,
        mode,
        media_holder: design.media_holder,
        triangle_count: mesh.triangles.len() as u32,
        bytes_written,
        bbox_width_mm: bbox_w,
        bbox_depth_mm: bbox_d,
        bbox_height_mm: bbox_h,
        min_z_mm: min_z,
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::model::StoreKind;
    use crate::print_studio::model::{
        BoxArtTemplate, FrontCoverStyle, ImageSlotTransform, MediaHolderKind, PaletteMode,
        SpineAlignment, UsbConnectorKind, UsbCradleSpec,
    };
    use crate::print_studio::palette::preset_palette;
    use std::collections::HashMap;
    use tempfile::tempdir;

    pub(in crate::print_studio) fn sample_design(template: BoxArtTemplate, holder: MediaHolderKind) -> BoxArtDesign {
        BoxArtDesign {
            schema_version: 2,
            design_id: None,
            game_key: "steam:220".to_owned(),
            template,
            palette_mode: PaletteMode::TactileObsidian,
            palette: preset_palette(PaletteMode::TactileObsidian, None),
            front_style: FrontCoverStyle::FullBleed,
            cover_image_path: None,
            hero_image_path: None,
            logo_image_path: None,
            cover_zoom: 1.0,
            cover_offset_x: 0.0,
            cover_offset_y: 0.0,
            hero_zoom: 1.0,
            hero_offset_x: 0.0,
            hero_offset_y: 0.0,
            spine_alignment: SpineAlignment::Center,
            spine_title_bold: true,
            show_catalog_number: true,
            show_store_badge: true,
            show_hero_strip: true,
            show_description: true,
            show_specs_table: true,
            show_qr_code: true,
            show_bleed_and_crop_marks: true,
            show_fold_guides: true,
            show_calibration_ruler: true,
            title: "Half-Life 2".to_owned(),
            subtitle: None,
            store: StoreKind::Steam,
            catalog_number: "#004".to_owned(),
            developer: None,
            publisher: None,
            release_year: None,
            genres: vec![],
            description: None,
            build_version: "1.0".to_owned(),
            archive_id: None,
            media_label: None,
            volume_index: 1,
            total_volumes: 1,
            original_size_bytes: 0,
            compressed_size_bytes: 0,
            qr_payload: "coldshelf://steam/220".to_owned(),
            cover_transform: ImageSlotTransform::default(),
            hero_transform: ImageSlotTransform::default(),
            logo_transform: ImageSlotTransform::default(),
            show_logo: true,
            back_bg_image_path: None,
            back_bg_transform: ImageSlotTransform::default(),
            screenshot_paths: vec![],
            screenshot_transforms: vec![],
            show_screenshots: true,
            spine_image_path: None,
            spine_transform: ImageSlotTransform::default(),
            disc_image_path: None,
            disc_transform: ImageSlotTransform::default(),
            font_family: "sans".to_owned(),
            front_overlay_style: "gradient".to_owned(),
            front_overlay_opacity: 0.72,
            age_rating: None,
            edition_badge: None,
            feature_tags: vec![],
            case_plastic_color: "#0b3d91".to_owned(),
            finish_style: "glossy".to_owned(),
            border_frame: "none".to_owned(),
            back_pattern: "none".to_owned(),
            media_holder: holder,
            usb_cradle: UsbCradleSpec::default(),
            micro_sd_backup_slot: false,
            cardstock_thickness_mm: 0.45,
        }
    }

    type QuantizedVertex = (i64, i64, i64);
    type DirectedEdge = (QuantizedVertex, QuantizedVertex);

    fn qkey(v: [f32; 3]) -> QuantizedVertex {
        (
            (v[0] * 1000.0).round() as i64,
            (v[1] * 1000.0).round() as i64,
            (v[2] * 1000.0).round() as i64,
        )
    }

    pub(in crate::print_studio) fn assert_binary_stl_valid_and_watertight(path: &Path) {
        let bytes = fs::read(path).unwrap();
        assert!(bytes.len() >= 84);
        let tri_count = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
        assert_eq!(bytes.len(), 84 + 50 * tri_count);
        assert!(tri_count > 0);

        let mut directed_edges: HashMap<DirectedEdge, usize> =
            HashMap::with_capacity(tri_count * 3);

        for i in 0..tri_count {
            let off = 84 + i * 50;
            let mut floats = [0.0_f32; 12];
            for (k, val) in floats.iter_mut().enumerate() {
                let s = off + k * 4;
                *val = f32::from_le_bytes(bytes[s..s + 4].try_into().unwrap());
                assert!(val.is_finite(), "Non-finite coordinate/normal in STL");
            }
            let n = [floats[0], floats[1], floats[2]];
            let v0 = [floats[3], floats[4], floats[5]];
            let v1 = [floats[6], floats[7], floats[8]];
            let v2 = [floats[9], floats[10], floats[11]];

            let n_len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            assert!((n_len - 1.0).abs() < 1e-3, "STL normal must be unit length");

            let ux = v1[0] - v0[0];
            let uy = v1[1] - v0[1];
            let uz = v1[2] - v0[2];
            let vx = v2[0] - v0[0];
            let vy = v2[1] - v0[1];
            let vz = v2[2] - v0[2];
            let area2 = ((uy * vz - uz * vy).powi(2)
                + (uz * vx - ux * vz).powi(2)
                + (ux * vy - uy * vx).powi(2))
            .sqrt();
            assert!(area2 > 1e-7, "Degenerate triangle found in STL");

            let k0 = qkey(v0);
            let k1 = qkey(v1);
            let k2 = qkey(v2);
            *directed_edges.entry((k0, k1)).or_insert(0) += 1;
            *directed_edges.entry((k1, k2)).or_insert(0) += 1;
            *directed_edges.entry((k2, k0)).or_insert(0) += 1;
        }

        for (&(u, v), &count) in &directed_edges {
            assert_eq!(count, 1, "Duplicate directed edge in {} ({u:?} -> {v:?})", path.display());
            let rev_count = directed_edges.get(&(v, u)).copied().unwrap_or(0);
            assert_eq!(
                rev_count, 1,
                "Open or non-manifold edge ({u:?} -> {v:?}), rev_count={rev_count}"
            );
        }
    }

    fn binary_stl_bounds(path: &Path) -> (usize, [f32; 3], [f32; 3]) {
        let bytes = fs::read(path).unwrap();
        assert!(bytes.len() >= 84);
        let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
        assert!(count > 0);
        assert_eq!(bytes.len(), 84 + 50 * count);
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for triangle in 0..count {
            let start = 84 + triangle * 50 + 12;
            for vertex in 0..3 {
                for axis in 0..3 {
                    let offset = start + vertex * 12 + axis * 4;
                    let value = f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
                    assert!(value.is_finite());
                    min[axis] = min[axis].min(value);
                    max[axis] = max[axis].max(value);
                }
            }
        }
        (count, min, max)
    }

    fn horizontal_face_covers(bytes: &[u8], x: f32, y: f32, z: Option<f32>) -> bool {
        let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
        (0..count).any(|triangle| {
            let start = 84 + triangle * 50 + 12;
            let vertices: [[f32; 3]; 3] = std::array::from_fn(|vertex| {
                std::array::from_fn(|axis| {
                    let offset = start + vertex * 12 + axis * 4;
                    f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
                })
            });
            if vertices.iter().any(|v| (v[2] - vertices[0][2]).abs() > 0.0001)
                || z.is_some_and(|z| (vertices[0][2] - z).abs() > 0.0001)
            {
                return false;
            }
            let cross = |a: [f32; 3], b: [f32; 3]| {
                (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
            };
            let c = [cross(vertices[0], vertices[1]), cross(vertices[1], vertices[2]), cross(vertices[2], vertices[0])];
            c.iter().all(|v| *v >= -1e-5) || c.iter().all(|v| *v <= 1e-5)
        })
    }

    fn bottom_face_covers(bytes: &[u8], x: f32, y: f32) -> bool {
        horizontal_face_covers(bytes, x, y, Some(0.0))
    }

    #[test]
    fn full_case_exports_three_source_based_stl_parts_for_each_holder() {
        let dir = tempdir().unwrap();
        let cases = [
            (BoxArtTemplate::CdJewel, 142.0_f32, 125.0_f32, 10.0_f32, 1.25_f32),
            (BoxArtTemplate::DvdCase, 135.0_f32, 190.0_f32, 14.0_f32, 1.65_f32),
            (BoxArtTemplate::BlurayCase, 135.0_f32, 170.0_f32, 14.0_f32, 1.65_f32),
        ];
        let holders = [
            MediaHolderKind::OpticalDisc,
            MediaHolderKind::MicroSd,
            MediaHolderKind::FullSd,
            MediaHolderKind::ModularUsb,
        ];
        for (template, expected_width, expected_height, expected_depth, y_inset) in cases {
            for holder in holders {
                let mut design = sample_design(template, holder);
                design.micro_sd_backup_slot = holder == MediaHolderKind::MicroSd;
                design.usb_cradle = UsbCradleSpec {
                    connector: UsbConnectorKind::UsbC,
                    body_width_mm: 24.0,
                    body_thickness_mm: 4.0,
                    body_length_mm: 60.0,
                };
                let result = export_case_stl(
                    &design,
                    StlExportMode::FullPrintableCase,
                    &dir.path().join(format!("{template:?}_{holder:?}.stl")),
                )
                .unwrap();
                assert_eq!(result.output_stl_paths.len(), 3);
                assert!(result.output_stl_paths[0].ends_with(format!("{template:?}_{holder:?}.stl")));
                assert!(result.output_stl_paths[1].ends_with(format!("{template:?}_{holder:?}_lid.stl")));
                assert!(result.output_stl_paths[2].ends_with(format!("{template:?}_{holder:?}_holder.stl")));
                assert_eq!(result.outer_depth_mm, Some(expected_depth));
                assert!((result.bbox_width_mm - expected_width).abs() < 0.01);
                assert!((result.bbox_depth_mm - (expected_height - 2.0 * y_inset)).abs() < 0.01);
                assert!((result.bbox_height_mm - expected_depth).abs() < 0.01);
                for path in &result.output_stl_paths {
                    let (_, min, _) = binary_stl_bounds(path);
                    assert!(min[2].abs() < 0.001, "{} must rest on the print bed", path.display());
                }
                assert_binary_stl_valid_and_watertight(&result.output_stl_paths[2]);
                let holder_bytes = fs::read(&result.output_stl_paths[2]).unwrap();
                let adapter_path = dir.path().join(format!("{template:?}_{holder:?}_adapter.stl"));
                export_case_stl(&design, StlExportMode::SnapInAdapter, &adapter_path).unwrap();
                let adapter_bytes = fs::read(adapter_path).unwrap();
                assert_eq!(
                    &adapter_bytes[80..],
                    &holder_bytes[80..],
                    "{template:?} {holder:?}"
                );
                for x in [-2.55, 0.0, 2.55] {
                    for y in [-7.5, 0.0, 7.5] {
                        assert!(!bottom_face_covers(&holder_bytes, x, y), "{template:?} {holder:?}: blocked channel at ({x}, {y})");
                    }
                }
                for x in [-5.5, 5.5] {
                    for y in [-7.5, 0.0, 7.5] {
                        assert!(bottom_face_covers(&holder_bytes, x, y), "{template:?} {holder:?}: expected grounded dovetail wall at ({x}, {y})");
                    }
                }
                let (_, lid_min, lid_max) = binary_stl_bounds(&result.output_stl_paths[1]);
                assert!((lid_max[0] - lid_min[0] - expected_width).abs() < 0.01);
                assert!((lid_max[1] - lid_min[1] - expected_height).abs() < 0.01);
                assert!((lid_max[2] - lid_min[2] - expected_depth).abs() < 0.01);
                let case = super::super::case_geometry::build_printable_case(&design).unwrap();
                for (part, path) in case.print_parts.iter().zip(&result.output_stl_paths) {
                    let bytes = fs::read(path).unwrap();
                    assert_eq!(
                        u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize,
                        part.triangles.len()
                    );
                    for (i, triangle) in part.triangles.iter().enumerate() {
                        for (vertex, index) in triangle.iter().enumerate() {
                            for (axis, expected_coordinate) in
                                part.vertices_mm[*index as usize].iter().enumerate()
                            {
                                let offset = 84 + i * 50 + 12 + vertex * 12 + axis * 4;
                                let coordinate = f32::from_le_bytes(
                                    bytes[offset..offset + 4].try_into().unwrap(),
                                );
                                assert_eq!(coordinate, *expected_coordinate);
                            }
                        }
                    }
                }
                assert!(!result.output_stl_path.with_extension("3mf").exists());
            }
        }
    }

    #[test]
    fn usb_holder_stl_uses_the_requested_dimensions() {
        let dir = tempdir().unwrap();
        let mut design = sample_design(BoxArtTemplate::DvdCase, MediaHolderKind::ModularUsb);
        design.usb_cradle = UsbCradleSpec {
            connector: UsbConnectorKind::UsbA,
            body_width_mm: 18.0,
            body_thickness_mm: 7.0,
            body_length_mm: 40.0,
        };
        let first = export_case_stl(
            &design,
            StlExportMode::FullPrintableCase,
            &dir.path().join("usb-small.stl"),
        )
        .unwrap();
        design.usb_cradle.body_width_mm = 30.0;
        design.usb_cradle.body_thickness_mm = 8.5;
        design.usb_cradle.body_length_mm = 70.0;
        let second = export_case_stl(
            &design,
            StlExportMode::FullPrintableCase,
            &dir.path().join("usb-large.stl"),
        )
        .unwrap();
        let small = fs::read(&first.output_stl_paths[2]).unwrap();
        let large = fs::read(&second.output_stl_paths[2]).unwrap();
        assert_ne!(small, large);
        let (_, small_min, small_max) = binary_stl_bounds(&first.output_stl_paths[2]);
        let (_, large_min, large_max) = binary_stl_bounds(&second.output_stl_paths[2]);
        assert!(large_max[1] - large_min[1] > small_max[1] - small_min[1]);
    }

    #[test]
    fn full_case_export_requires_an_stl_output_path() {
        let design = sample_design(BoxArtTemplate::DvdCase, MediaHolderKind::OpticalDisc);
        let dir = tempdir().unwrap();
        let path = dir.path().join("case.3MF");
        assert!(export_case_stl(&design, StlExportMode::FullPrintableCase, &path).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn usb_holder_rejects_dimensions_that_exceed_the_supplied_case_depth() {
        let mut design = sample_design(BoxArtTemplate::CdJewel, MediaHolderKind::ModularUsb);
        design.usb_cradle.body_thickness_mm = 8.0;
        let dir = tempdir().unwrap();
        let path = dir.path().join("too-thick-usb.stl");
        let error = export_case_stl(&design, StlExportMode::FullPrintableCase, &path).unwrap_err();
        assert!(error.to_string().contains("exceeds this supplied case's usable depth"));
        assert!(!path.exists());
    }

    #[test]
    fn bluray_accepts_eight_mm_usb_on_case_floor() {
        let mut design = sample_design(BoxArtTemplate::BlurayCase, MediaHolderKind::ModularUsb);
        design.usb_cradle.body_width_mm = 18.0;
        design.usb_cradle.body_thickness_mm = 8.0;
        design.usb_cradle.body_length_mm = 45.0;
        let dir = tempdir().unwrap();
        let result = export_case_stl(
            &design,
            StlExportMode::FullPrintableCase,
            &dir.path().join("bluray-usb.stl"),
        ).unwrap();
        assert_eq!(result.output_stl_paths.len(), 3);
        let (_, min, max) = binary_stl_bounds(&result.output_stl_paths[2]);
        assert_binary_stl_valid_and_watertight(&result.output_stl_paths[2]);
        assert_eq!(min[2], 0.0);
        assert!((max[2] - 9.1).abs() < 0.001);
    }

    #[test]
    fn full_case_usb_thickness_limits_include_sliding_rails() {
        let dir = tempdir().unwrap();
        for (template, limit) in [
            (BoxArtTemplate::CdJewel, 6.1),
            (BoxArtTemplate::BlurayCase, 10.1),
            (BoxArtTemplate::DvdCase, 10.1),
        ] {
            for connector in [UsbConnectorKind::UsbA, UsbConnectorKind::UsbC] {
                let mut design = sample_design(template, MediaHolderKind::ModularUsb);
                design.usb_cradle = UsbCradleSpec {
                    connector, body_width_mm: 30.0, body_length_mm: 75.0,
                    body_thickness_mm: limit,
                };
                for mode in [StlExportMode::FullPrintableCase, StlExportMode::SnapInAdapter] {
                    let path = dir
                        .path()
                        .join(format!("{template:?}_{connector:?}_{mode:?}.stl"));
                    design.usb_cradle.body_thickness_mm = limit;
                    let result = export_case_stl(&design, mode, &path).unwrap();
                    let holder_path = result.output_stl_paths.last().unwrap();
                    assert_binary_stl_valid_and_watertight(holder_path);
                    let (_, _, max) = binary_stl_bounds(holder_path);
                    assert!((max[2] - (limit + 1.1)).abs() < 0.001);
                    let bytes = fs::read(holder_path).unwrap();
                    let slot_center_x = 7.8 + (design.usb_cradle.body_width_mm + 0.4) * 0.5;
                    assert!(horizontal_face_covers(&bytes, 5.5, 0.0, None));
                    for x in [9.4, slot_center_x, 7.8 + design.usb_cradle.body_width_mm - 1.2] {
                        for y in [-15.0, 0.0, 15.0] {
                            assert!(
                                !horizontal_face_covers(&bytes, x, y, None),
                                "{template:?} {connector:?} {mode:?}: USB slot has a floor at ({x}, {y})"
                            );
                        }
                    }
                    design.usb_cradle.body_thickness_mm = limit + 0.1;
                    let rejected = dir.path().join(format!(
                        "rejected_{template:?}_{connector:?}_{mode:?}.stl"
                    ));
                    let error = export_case_stl(&design, mode, &rejected).unwrap_err();
                    assert!(error.to_string().contains("exceeds this supplied case's usable depth"));
                    assert!(!rejected.exists());
                }
            }
        }
    }

    #[test]
    fn snap_in_adapter_remains_a_watertight_stl() {
        let dir = tempdir().unwrap();
        for holder in [
            MediaHolderKind::OpticalDisc,
            MediaHolderKind::FullSd,
            MediaHolderKind::MicroSd,
            MediaHolderKind::ModularUsb,
        ] {
            for backup in [false, true] {
                if backup && holder != MediaHolderKind::MicroSd {
                    continue;
                }
                let mut design = sample_design(BoxArtTemplate::BlurayCase, holder);
                design.micro_sd_backup_slot = backup;
                let path = dir.path().join(format!("{holder:?}_{backup}.stl"));
                let result = export_case_stl(&design, StlExportMode::SnapInAdapter, &path).unwrap();
                assert!(result.min_z_mm.abs() < 0.001);
                assert_binary_stl_valid_and_watertight(&path);
                let bytes = fs::read(&path).unwrap();
                for x in [-2.55, 0.0, 2.55] {
                    for y in [-7.5, 0.0, 7.5] {
                        assert!(
                            !bottom_face_covers(&bytes, x, y),
                            "{holder:?}: blocked channel at ({x}, {y})"
                        );
                    }
                }
                for x in [-5.5, 5.5] {
                    for y in [-7.5, 0.0, 7.5] {
                        assert!(
                            bottom_face_covers(&bytes, x, y),
                            "{holder:?}: expected grounded dovetail wall at ({x}, {y})"
                        );
                    }
                }
                if holder == MediaHolderKind::ModularUsb {
                    let slot_center_x =
                        7.8 + (design.usb_cradle.clamped().body_width_mm + 0.4) * 0.5;
                    assert!(
                        !horizontal_face_covers(&bytes, slot_center_x, 0.0, None),
                        "USB slot has a floor"
                    );
                }
            }
        }
    }

}
