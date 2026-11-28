//! Supplied case meshes and the interchangeable media-holder interface shared by preview/export.

use super::model::{BoxArtDesign, BoxArtTemplate, MediaHolderKind, UsbConnectorKind};
use super::physical_specs::media_holder_spec;
use crate::error::{ColdShelfError, Result};
use manifold_csg::Manifold;
use serde::Serialize;

const CASES: [CaseAsset; 3] = [
    CaseAsset {
        template: BoxArtTemplate::CdJewel,
        body: include_bytes!("../../../../assets/print-studio/cases/CD_Alt_Govde.stl"),
        lid: include_bytes!("../../../../assets/print-studio/cases/CD_Ust_Kapak.stl"),
        width_mm: 142.0,
        height_mm: 125.0,
        total_depth_mm: 10.0,
        hub_center_mm: [75.5, 62.5],
    },
    CaseAsset {
        template: BoxArtTemplate::DvdCase,
        body: include_bytes!("../../../../assets/print-studio/cases/DVD_Alt_Govde.stl"),
        lid: include_bytes!("../../../../assets/print-studio/cases/DVD_Ust_Kapak.stl"),
        width_mm: 135.0,
        height_mm: 190.0,
        total_depth_mm: 14.0,
        hub_center_mm: [68.5, 95.0],
    },
    CaseAsset {
        template: BoxArtTemplate::BlurayCase,
        body: include_bytes!("../../../../assets/print-studio/cases/BluRay_Alt_Govde.stl"),
        lid: include_bytes!("../../../../assets/print-studio/cases/BluRay_Ust_Kapak.stl"),
        width_mm: 135.0,
        height_mm: 170.0,
        total_depth_mm: 12.0,
        hub_center_mm: [68.5, 85.0],
    },
];

struct CaseAsset {
    template: BoxArtTemplate,
    body: &'static [u8],
    lid: &'static [u8],
    width_mm: f32,
    height_mm: f32,
    total_depth_mm: f32,
    hub_center_mm: [f32; 2],
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PrintableCasePart {
    pub name: String,
    pub vertices_mm: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub assembly_transform: [f32; 16],
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PrintableCase {
    pub parts: Vec<PrintableCasePart>,
    pub print_parts: Vec<PrintableCasePart>,
    pub outer_width_mm: f32,
    pub outer_height_mm: f32,
    pub outer_depth_mm: f32,
    pub hinge_origin_mm: [f32; 3],
}

fn identity() -> [f32; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn translated(x: f32, y: f32, z: f32) -> [f32; 16] {
    let mut matrix = identity();
    matrix[12] = x;
    matrix[13] = y;
    matrix[14] = z;
    matrix
}

fn assembled_lid(height: f32, total_depth: f32) -> [f32; 16] {
    [
        1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        -1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        -1.0,
        0.0,
        0.0,
        height,
        total_depth,
        1.0,
    ]
}

fn parse_stl(bytes: &[u8], name: &str) -> Result<Vec<[[f32; 3]; 3]>> {
    if bytes.len() < 84 {
        return Err(ColdShelfError::InvalidPath(format!(
            "Supplied {name} STL is truncated"
        )));
    }
    let count = u32::from_le_bytes(bytes[80..84].try_into().expect("four-byte STL count")) as usize;
    let expected = 84_usize
        .checked_add(count.checked_mul(50).ok_or_else(|| {
            ColdShelfError::InvalidPath(format!("Supplied {name} STL triangle count overflow"))
        })?)
        .ok_or_else(|| ColdShelfError::InvalidPath(format!("Supplied {name} STL size overflow")))?;
    if expected != bytes.len() {
        return Err(ColdShelfError::InvalidPath(format!(
            "Supplied {name} STL has an invalid binary length"
        )));
    }
    let mut facets = Vec::with_capacity(count);
    for triangle in 0..count {
        let start = 84 + triangle * 50 + 12;
        let mut points = [[0.0; 3]; 3];
        for (vertex_index, point) in points.iter_mut().enumerate() {
            for (axis, coordinate) in point.iter_mut().enumerate() {
                let offset = start + vertex_index * 12 + axis * 4;
                *coordinate = f32::from_le_bytes(
                    bytes[offset..offset + 4]
                        .try_into()
                        .expect("four-byte STL coordinate"),
                );
                if !coordinate.is_finite() {
                    return Err(ColdShelfError::InvalidPath(format!(
                        "Supplied {name} STL contains a non-finite vertex"
                    )));
                }
            }
        }
        facets.push(points);
    }
    Ok(facets)
}

fn facets_to_part(name: &str, facets: &[[[f32; 3]; 3]], transform: [f32; 16]) -> PrintableCasePart {
    let mut vertices_mm = Vec::with_capacity(facets.len() * 3);
    let mut triangles = Vec::with_capacity(facets.len());
    for facet in facets {
        let offset = vertices_mm.len() as u32;
        vertices_mm.extend_from_slice(facet);
        triangles.push([offset, offset + 1, offset + 2]);
    }
    PrintableCasePart {
        name: name.into(),
        vertices_mm,
        triangles,
        assembly_transform: transform,
    }
}

fn block(x: f64, y: f64, z: f64, dx: f64, dy: f64, dz: f64) -> Manifold {
    Manifold::cube(dx, dy, dz, false).translate(x, y, z)
}

fn cylinder_z(x: f64, y: f64, z: f64, radius: f64, height: f64) -> Manifold {
    Manifold::cylinder(height, radius, radius, 96, false).translate(x, y, z)
}

fn append_manifold(part: &mut PrintableCasePart, solid: &Manifold) -> Result<()> {
    solid.status().map_err(|error| {
        ColdShelfError::InvalidPath(format!("Invalid receiver geometry: {error}"))
    })?;
    let (vertices, stride, indices) = solid.to_mesh_f32();
    if stride != 3 || indices.is_empty() || indices.len() % 3 != 0 {
        return Err(ColdShelfError::InvalidPath(
            "Generated receiver mesh is invalid".into(),
        ));
    }
    let offset = part.vertices_mm.len() as u32;
    part.vertices_mm.extend(
        vertices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|point| [point[0], point[1], point[2]]),
    );
    part.triangles
        .extend(indices.as_chunks::<3>().0.iter().map(|triangle| {
            [
                triangle[0] + offset,
                triangle[1] + offset,
                triangle[2] + offset,
            ]
        }));
    Ok(())
}

fn convert_module(solid: &Manifold) -> Result<PrintableCasePart> {
    solid
        .status()
        .map_err(|error| ColdShelfError::InvalidPath(format!("Invalid media holder: {error}")))?;
    if solid.is_empty() || solid.volume() <= 0.0 || solid.decompose().len() != 1 {
        return Err(ColdShelfError::InvalidPath(
            "Media holder must be one connected solid".into(),
        ));
    }
    let (vertices, stride, indices) = solid.to_mesh_f32();
    if stride != 3 || indices.is_empty() || indices.len() % 3 != 0 {
        return Err(ColdShelfError::InvalidPath(
            "Generated media-holder mesh buffers are invalid".into(),
        ));
    }
    let vertices_mm: Vec<[f32; 3]> = vertices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|point| [point[0], point[1], point[2]])
        .collect();
    let triangles: Vec<[u32; 3]> = indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(|triangle| {
            let [a, b, c] =
                [triangle[0], triangle[1], triangle[2]].map(|index| vertices_mm[index as usize]);
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let cross = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let area_squared = cross.iter().map(|value| value * value).sum::<f32>();
            (area_squared > 1e-12).then_some([triangle[0], triangle[1], triangle[2]])
        })
        .collect();
    let min_z = vertices_mm
        .iter()
        .map(|point| point[2])
        .fold(f32::INFINITY, f32::min);
    let max = [0, 1, 2].map(|axis| {
        vertices_mm
            .iter()
            .map(|point| point[axis])
            .fold(f32::NEG_INFINITY, f32::max)
    });
    if min_z.abs() > 0.001 || max.iter().any(|value| !value.is_finite() || *value > 220.0) {
        return Err(ColdShelfError::InvalidPath(
            "Media holder does not fit the 220 mm print volume".into(),
        ));
    }
    Ok(PrintableCasePart {
        name: "holder".into(),
        vertices_mm,
        triangles,
        assembly_transform: identity(),
    })
}

fn snap_clip() -> Manifold {
    let parts = [
        block(-4.7, -8.3, 0.0, 1.0, 16.6, 2.9),
        block(3.7, -8.3, 0.0, 1.0, 16.6, 2.9),
        block(-12.0, -12.0, 2.7, 24.0, 24.0, 0.5),
    ];
    Manifold::batch_union(&parts)
}

fn add_receiver_channel(holder: Manifold) -> Manifold {
    let channel = block(-3.7, -8.3, -0.5, 7.4, 16.6, 3.2);
    Manifold::batch_union(&[
        holder.difference(&channel),
        block(-3.75, -8.3, 1.35, 0.75, 16.6, 0.4),
        block(3.0, -8.3, 1.35, 0.75, 16.6, 0.4),
    ])
}

fn optical_holder() -> Manifold {
    let base = snap_clip();
    let support =
        cylinder_z(0.0, 0.0, 3.0, 16.0, 0.8).difference(&cylinder_z(0.0, 0.0, 2.9, 7.4, 1.0));
    let hub_base = cylinder_z(0.0, 0.0, 3.0, 7.25, 1.0);
    let hub_tip = Manifold::cylinder(0.4, 7.25, 7.58, 96, false).translate(0.0, 0.0, 4.0);
    let hub_cap = Manifold::cylinder(0.25, 7.58, 7.2, 96, false).translate(0.0, 0.0, 4.4);
    let mut hub = Manifold::batch_union(&[hub_base, hub_tip, hub_cap])
        .difference(&cylinder_z(0.0, 0.0, 2.9, 2.4, 1.85));
    for angle in (0..6).map(|index| index as f64 * 60.0) {
        let slit = block(-4.0, -0.45, 2.9, 8.0, 0.9, 1.75).rotate(0.0, 0.0, angle);
        hub = hub.difference(&slit);
    }
    add_receiver_channel(Manifold::batch_union(&[base, support, hub]))
}

fn card_holder(width: f64, length: f64, thickness: f64, lift: f64) -> Manifold {
    let clearance = 0.6;
    let inside_w = width + clearance;
    let inside_l = length + clearance;
    let rail = 1.6;
    let top = 3.8 + lift + thickness + 0.6;
    let mut parts = vec![
        block(
            -width * 0.5 - 2.0,
            -length * 0.5 - 2.0,
            3.0,
            width + 4.0,
            length + 4.0,
            0.8,
        ),
        block(
            -inside_w * 0.5 - rail,
            -inside_l * 0.5,
            3.0,
            rail,
            inside_l + rail,
            top - 3.0,
        ),
        block(
            inside_w * 0.5,
            -inside_l * 0.5,
            3.0,
            rail,
            inside_l + rail,
            top - 3.0,
        ),
        block(
            -inside_w * 0.5 - rail + 0.1,
            inside_l * 0.5,
            3.0,
            inside_w + 2.0 * rail - 0.2,
            rail - 0.1,
            top - 3.01,
        ),
    ];
    let lip_z = 3.8 + lift + thickness + 0.2;
    parts.push(block(
        -inside_w * 0.5 - 0.2,
        -inside_l * 0.4,
        lip_z,
        0.8,
        inside_l * 0.7,
        0.4,
    ));
    parts.push(block(
        inside_w * 0.5 - 0.6,
        -inside_l * 0.4,
        lip_z,
        0.8,
        inside_l * 0.7,
        0.4,
    ));
    Manifold::batch_union(&parts)
}

fn usb_holder(width: f64, length: f64, thickness: f64, lift: f64) -> Manifold {
    let inside_w = width + 0.6;
    let inside_l = length + 0.6;
    let center_x = inside_w * 0.5 + 5.3;
    let left = center_x - inside_w * 0.5;
    let right = center_x + inside_w * 0.5;
    let top = thickness + lift + 0.4;
    Manifold::batch_union(&[
        snap_clip().difference(&block(
            left,
            -inside_l * 0.5,
            -0.5,
            inside_w,
            inside_l,
            20.0,
        )),
        block(left - 1.6, -inside_l * 0.5, 0.0, 1.6, inside_l + 1.6, top),
        block(right, -inside_l * 0.5, 0.0, 1.6, inside_l + 1.6, top),
        block(
            left - 1.5,
            inside_l * 0.5,
            0.0,
            inside_w + 3.0,
            1.5,
            top - 0.01,
        ),
        block(
            left - 0.2,
            -inside_l * 0.4,
            top - 0.4,
            0.8,
            inside_l * 0.7,
            0.39,
        ),
        block(
            right - 0.6,
            -inside_l * 0.4,
            top - 0.4,
            0.8,
            inside_l * 0.7,
            0.39,
        ),
    ])
}

fn make_holder(design: &BoxArtDesign) -> Manifold {
    let mh = media_holder_spec();
    let usb = design.usb_cradle.clamped();
    match design.media_holder {
        MediaHolderKind::OpticalDisc => optical_holder(),
        MediaHolderKind::MicroSd => {
            let offsets: &[f64] = if design.micro_sd_backup_slot {
                &[-9.5, 9.5]
            } else {
                &[0.0]
            };
            let holders: Vec<_> = offsets
                .iter()
                .map(|offset| {
                    card_holder(
                        mh.micro_sd_card_w_mm as f64,
                        mh.micro_sd_card_h_mm as f64,
                        mh.micro_sd_card_t_mm as f64,
                        0.0,
                    )
                    .translate(*offset, 0.0, 0.0)
                })
                .collect();
            let mut parts = vec![snap_clip()];
            parts.extend(holders);
            add_receiver_channel(Manifold::batch_union(&parts))
        }
        MediaHolderKind::FullSd => add_receiver_channel(Manifold::batch_union(&[
            snap_clip(),
            card_holder(
                mh.full_sd_card_w_mm as f64,
                mh.full_sd_card_h_mm as f64,
                mh.full_sd_card_t_mm as f64,
                0.0,
            ),
        ])),
        MediaHolderKind::ModularUsb => {
            let connector_thickness = match usb.connector {
                UsbConnectorKind::UsbA => mh.usb_a_socket_t_mm as f64 - 0.5,
                UsbConnectorKind::UsbC => mh.usb_c_socket_t_mm as f64 - 0.5,
            };
            let connector_length = match usb.connector {
                UsbConnectorKind::UsbA => mh.usb_a_socket_d_mm as f64,
                UsbConnectorKind::UsbC => mh.usb_c_socket_d_mm as f64,
            };
            let lift = ((connector_thickness - usb.body_thickness_mm as f64) * 0.5).max(0.0);
            add_receiver_channel(usb_holder(
                usb.body_width_mm as f64,
                usb.body_length_mm as f64 + connector_length,
                usb.body_thickness_mm as f64,
                lift,
            ))
        }
    }
}

const CASE_FLOOR_Z: f32 = 1.4;

fn case_asset(design: &BoxArtDesign) -> Result<&'static CaseAsset> {
    CASES
        .iter()
        .find(|asset| asset.template == design.template)
        .ok_or_else(|| {
            ColdShelfError::InvalidPath("Printable case requires CD, DVD or Blu-ray".into())
        })
}

fn validate_usb_clearance(design: &BoxArtDesign, asset: &CaseAsset) -> Result<()> {
    if design.media_holder == MediaHolderKind::ModularUsb {
        let mh = media_holder_spec();
        let usb = design.usb_cradle.clamped();
        let connector_thickness = match usb.connector {
            UsbConnectorKind::UsbA => mh.usb_a_socket_t_mm - 0.5,
            UsbConnectorKind::UsbC => mh.usb_c_socket_t_mm - 0.5,
        };
        let lift = ((connector_thickness - usb.body_thickness_mm) * 0.5).max(0.0);
        let total_depth = asset.total_depth_mm;
        let holder_top = CASE_FLOOR_Z + lift + usb.body_thickness_mm + 0.4;
        if holder_top > total_depth - CASE_FLOOR_Z + 0.0001 {
            return Err(ColdShelfError::InvalidPath(format!(
                "The {} mm USB body plus its modular holder exceeds this supplied case's usable depth; maximum USB body thickness is {:.1} mm (connector dimensions may require less)",
                usb.body_thickness_mm,
                total_depth - 2.0 * CASE_FLOOR_Z - 0.4,
            )));
        }
    }
    Ok(())
}

pub(crate) fn build_printable_holder(design: &BoxArtDesign) -> Result<PrintableCasePart> {
    validate_usb_clearance(design, case_asset(design)?)?;
    convert_module(&make_holder(design))
}

pub fn build_printable_case(design: &BoxArtDesign) -> Result<PrintableCase> {
    let asset = case_asset(design)?;
    validate_usb_clearance(design, asset)?;
    let center = asset.hub_center_mm;
    let body_facets = parse_stl(asset.body, "case body")?;
    let lid_facets = parse_stl(asset.lid, "case lid")?;
    let floor_z = CASE_FLOOR_Z;
    let rail_stem = block(
        (center[0] - 2.4) as f64,
        (center[1] - 8.0) as f64,
        (floor_z - 0.1) as f64,
        4.8,
        16.0,
        2.1,
    );
    let rail_cap = block(
        (center[0] - 3.4) as f64,
        (center[1] - 8.0) as f64,
        (floor_z + 1.8) as f64,
        6.8,
        16.0,
        0.6,
    );
    let mut body = facets_to_part("body", &body_facets, identity());
    append_manifold(&mut body, &Manifold::batch_union(&[rail_stem, rail_cap]))?;

    let total_depth = asset.total_depth_mm;
    let lid_print = facets_to_part("lid", &lid_facets, identity());
    let lid_assembly = PrintableCasePart {
        assembly_transform: assembled_lid(asset.height_mm, total_depth),
        ..lid_print.clone()
    };

    let module = make_holder(design);
    let mut holder_print = convert_module(&module)?;
    holder_print.name = "holder".into();
    let holder_assembly = PrintableCasePart {
        assembly_transform: translated(center[0], center[1], floor_z),
        ..holder_print.clone()
    };

    // Keep source STL triangle winding and local print-bed orientation unchanged.
    let print_parts = vec![body.clone(), lid_print, holder_print];
    Ok(PrintableCase {
        parts: vec![body, lid_assembly, holder_assembly],
        print_parts,
        outer_width_mm: asset.width_mm,
        outer_height_mm: asset.height_mm,
        outer_depth_mm: total_depth,
        hinge_origin_mm: [2.6, 0.0, total_depth - 2.2],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print_studio::stl::tests::sample_design;
    use std::collections::HashMap;

    #[test]
    fn all_holders_clear_the_common_receiver_including_double_micro_sd() {
        let stem = block(-2.4, -8.0, 0.0, 4.8, 16.0, 1.8);
        let cap = block(-3.4, -8.0, 1.8, 6.8, 16.0, 0.6);
        for kind in [
            MediaHolderKind::OpticalDisc,
            MediaHolderKind::FullSd,
            MediaHolderKind::MicroSd,
            MediaHolderKind::ModularUsb,
        ] {
            for backup in [false, true] {
                let mut design = sample_design(BoxArtTemplate::BlurayCase, kind);
                design.micro_sd_backup_slot = backup;
                let holder = make_holder(&design);
                assert_eq!(holder.decompose().len(), 1, "{kind:?}, backup={backup}");
                let bottom_channel = block(-3.7, -8.0, 0.0, 7.4, 16.0, 0.1);
                assert!(
                    holder.intersection(&bottom_channel).volume().abs() < 1e-5,
                    "{kind:?}: blocked bottom channel"
                );
                assert!(
                    holder.intersection(&stem).volume().abs() < 1e-5,
                    "{kind:?}: stem collision"
                );
                assert!(
                    holder.intersection(&cap).volume().abs() < 1e-5,
                    "{kind:?}: cap collision"
                );
                let clearance = block(3.4, -8.0, 1.8, 0.3, 16.0, 0.6);
                assert!(
                    holder.intersection(&clearance).volume().abs() < 1e-5,
                    "{kind:?}: side clearance"
                );
                let overhead = block(-3.4, -8.0, 2.4, 6.8, 16.0, 0.3);
                assert!(
                    holder.intersection(&overhead).volume().abs() < 1e-5,
                    "{kind:?}: top clearance"
                );
            }
        }
    }

    #[test]
    fn bluray_center_and_open_usb_footprint_are_separate_from_the_receiver() {
        let mut design = sample_design(BoxArtTemplate::BlurayCase, MediaHolderKind::ModularUsb);
        design.usb_cradle.body_width_mm = 18.0;
        design.usb_cradle.body_thickness_mm = 8.0;
        design.usb_cradle.body_length_mm = 45.0;
        let holder = make_holder(&design);
        let x = (18.0 + 0.6) / 2.0 + 5.3;
        let length = 45.0 + media_holder_spec().usb_a_socket_d_mm as f64;
        let footprint = block(x - 9.0, -length * 0.5, 0.0, 18.0, length, 8.0);
        assert!(holder.intersection(&footprint).volume().abs() < 1e-5);
        let case = build_printable_case(&design).unwrap();
        let assembly = case
            .parts
            .iter()
            .find(|part| part.name == "holder")
            .unwrap();
        assert_eq!(&assembly.assembly_transform[12..15], &[68.5, 85.0, 1.4]);
        let body = case.parts.iter().find(|part| part.name == "body").unwrap();
        let rail_vertices: Vec<_> = body
            .vertices_mm
            .iter()
            .filter(|v| {
                (v[2] - 3.8).abs() < 0.001
                    && (60.0..=77.0).contains(&v[0])
                    && (77.0..=93.0).contains(&v[1])
            })
            .collect();
        let min_x = rail_vertices
            .iter()
            .map(|v| v[0])
            .fold(f32::INFINITY, f32::min);
        let max_x = rail_vertices
            .iter()
            .map(|v| v[0])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!((min_x - 65.1).abs() < 0.001);
        assert!((max_x - 71.9).abs() < 0.001);
    }

    #[test]
    fn maximum_usb_frame_stays_within_the_disc_circle() {
        let mut design = sample_design(BoxArtTemplate::DvdCase, MediaHolderKind::ModularUsb);
        design.usb_cradle.body_width_mm = 30.0;
        design.usb_cradle.body_length_mm = 75.0;
        design.usb_cradle.body_thickness_mm = 10.8;
        let part = convert_module(&make_holder(&design)).unwrap();
        let max_radius = part
            .vertices_mm
            .iter()
            .map(|v| v[0].hypot(v[1]))
            .fold(0.0_f32, f32::max);
        assert!(max_radius <= 60.7, "USB frame radius {max_radius}");
    }

    fn source_solids(facets: &[[[f32; 3]; 3]]) -> Vec<Manifold> {
        fn component_root(parent: &mut [usize], mut index: usize) -> usize {
            while parent[index] != index {
                parent[index] = parent[parent[index]];
                index = parent[index];
            }
            index
        }

        let mut parents: Vec<_> = (0..facets.len()).collect();
        let mut seen = HashMap::new();
        for (i, face) in facets.iter().enumerate() {
            for point in face {
                let key = point.map(|v| (v * 100_000.0).round() as i64);
                if let Some(&j) = seen.get(&key) {
                    let a = component_root(&mut parents, i);
                    let b = component_root(&mut parents, j);
                    parents[b] = a;
                } else {
                    seen.insert(key, i);
                }
            }
        }
        let mut groups: HashMap<usize, Vec<[[f32; 3]; 3]>> = HashMap::new();
        for (i, face) in facets.iter().enumerate() {
            groups.entry(component_root(&mut parents, i)).or_default().push(*face);
        }
        groups
            .values()
            .map(|faces| {
                let mut ids = HashMap::new();
                let mut vertices = Vec::new();
                let mut indices = Vec::new();
                for face in faces {
                    for point in face {
                        let key = point.map(|v| (v * 100_000.0).round() as i64);
                        let index = *ids.entry(key).or_insert_with(|| {
                            let index = (vertices.len() / 3) as u32;
                            vertices.extend_from_slice(point);
                            index
                        });
                        indices.push(index);
                    }
                }
                Manifold::from_mesh_f32(&vertices, 3, &indices)
                    .expect("source component must be manifold")
            })
            .collect()
    }

    #[test]
    fn maximum_usb_frame_does_not_intersect_supplied_case_components() {
        for asset in &CASES {
            let mut design = sample_design(asset.template, MediaHolderKind::ModularUsb);
            design.usb_cradle.body_width_mm = 30.0;
            design.usb_cradle.body_length_mm = 75.0;
            design.usb_cradle.body_thickness_mm = match asset.template {
                BoxArtTemplate::CdJewel => 6.8,
                BoxArtTemplate::BlurayCase => 8.8,
                _ => 10.8,
            };
            let holder = make_holder(&design).translate(
                asset.hub_center_mm[0] as f64,
                asset.hub_center_mm[1] as f64,
                1.4,
            );
            let drive = block(
                asset.hub_center_mm[0] as f64 + (30.0 + 0.6) / 2.0 + 5.3 - 15.0,
                asset.hub_center_mm[1] as f64 - 87.0 / 2.0,
                1.4,
                30.0,
                87.0,
                design.usb_cradle.body_thickness_mm as f64,
            );
            assert!(holder.intersection(&drive).volume().abs() < 1e-4);
            let facets = parse_stl(asset.body, "case body").unwrap();
            for body_part in source_solids(&facets) {
                assert!(
                    body_part.volume().abs() > 1e-5,
                    "{:?}: empty body component",
                    asset.template
                );
                let overlap = holder.intersection(&body_part).volume().abs();
                assert!(
                    overlap < 1e-4,
                    "{:?}: body overlap {overlap} mm³",
                    asset.template
                );
                let overlap = drive.intersection(&body_part).volume().abs();
                assert!(
                    overlap < 1e-4,
                    "{:?}: USB-body overlap {overlap} mm³",
                    asset.template
                );
            }

            for lid_part in source_solids(&parse_stl(asset.lid, "case lid").unwrap()) {
                assert!(
                    lid_part.volume().abs() > 1e-5,
                    "{:?}: empty lid component",
                    asset.template
                );
                let lid = lid_part.rotate(180.0, 0.0, 0.0).translate(
                    0.0,
                    asset.height_mm as f64,
                    asset.total_depth_mm as f64,
                );
                let overlap = holder.intersection(&lid).volume().abs();
                assert!(
                    overlap < 1e-4,
                    "{:?}: lid overlap {overlap} mm³",
                    asset.template
                );
                let overlap = drive.intersection(&lid).volume().abs();
                assert!(
                    overlap < 1e-4,
                    "{:?}: USB-lid overlap {overlap} mm³",
                    asset.template
                );
            }
        }
    }

    #[test]
    fn supplied_bodies_are_hub_free_and_keep_floor_and_dimensions() {
        for asset in &CASES {
            let facets = parse_stl(asset.body, "case body").unwrap();
            let mut min = [f32::INFINITY; 3];
            let mut max = [f32::NEG_INFINITY; 3];
            for point in facets.iter().flatten() {
                for axis in 0..3 {
                    min[axis] = min[axis].min(point[axis]);
                    max[axis] = max[axis].max(point[axis]);
                }
            }
            let y_inset = match asset.template {
                BoxArtTemplate::CdJewel => 1.25,
                _ => 1.65,
            };
            assert!((min[0] - 0.0).abs() < 0.001);
            assert!((min[1] - y_inset).abs() < 0.001);
            assert!((min[2] - 0.0).abs() < 0.001);
            assert!((max[0] - asset.width_mm).abs() < 0.001);
            assert!((max[1] - (asset.height_mm - y_inset)).abs() < 0.001);
            assert!((max[2] - asset.total_depth_mm).abs() < 0.001);

            let solids = source_solids(&facets);
            let body = Manifold::batch_union(&solids);
            let floor = block(
                10.0,
                10.0,
                0.0,
                (asset.width_mm - 20.0) as f64,
                (asset.height_mm - 20.0) as f64,
                1.4,
            );
            assert!(
                floor.difference(&body).volume().abs() < 0.001,
                "{:?}: floor",
                asset.template
            );
            let hub_space = block(
                (asset.hub_center_mm[0] - 15.0) as f64,
                (asset.hub_center_mm[1] - 15.0) as f64,
                1.41,
                30.0,
                30.0,
                3.4,
            );
            assert!(
                body.intersection(&hub_space).volume().abs() < 0.0001,
                "{:?}: hub",
                asset.template
            );
            let case =
                build_printable_case(&sample_design(asset.template, MediaHolderKind::OpticalDisc))
                    .unwrap();
            assert_eq!(
                case.hinge_origin_mm,
                [2.6, 0.0, asset.total_depth_mm - 2.2]
            );
            assert_eq!(case.outer_depth_mm, asset.total_depth_mm);
            assert_eq!(case.print_parts[0].assembly_transform, identity());
            assert_eq!(case.print_parts[1].assembly_transform, identity());
            assert_eq!(
                case.parts[1].assembly_transform,
                assembled_lid(asset.height_mm, asset.total_depth_mm)
            );
            assert_eq!(
                &case.print_parts[0].vertices_mm[..facets.len() * 3],
                facets.concat()
            );
            let lid_facets = parse_stl(asset.lid, "case lid").unwrap();
            assert_eq!(case.print_parts[1].vertices_mm, lid_facets.concat());
            let mut lid_min = [f32::INFINITY; 3];
            let mut lid_max = [f32::NEG_INFINITY; 3];
            for point in lid_facets.iter().flatten() {
                for axis in 0..3 {
                    lid_min[axis] = lid_min[axis].min(point[axis]);
                    lid_max[axis] = lid_max[axis].max(point[axis]);
                }
            }
            assert_eq!(lid_min, [0.0, 0.0, 0.0]);
            assert_eq!(
                lid_max,
                [asset.width_mm, asset.height_mm, asset.total_depth_mm]
            );
        }
    }

    #[test]
    fn dvd_receiver_is_centered_at_68_5_mm() {
        let design = sample_design(BoxArtTemplate::DvdCase, MediaHolderKind::OpticalDisc);
        let case = build_printable_case(&design).unwrap();
        let holder = case
            .parts
            .iter()
            .find(|part| part.name == "holder")
            .unwrap();
        assert_eq!(&holder.assembly_transform[12..15], &[68.5, 95.0, 1.4]);
        let body = case.parts.iter().find(|part| part.name == "body").unwrap();
        let cap: Vec<_> = body
            .vertices_mm
            .iter()
            .filter(|v| {
                (v[2] - 3.8).abs() < 0.001
                    && (60.0..=77.0).contains(&v[0])
                    && (87.0..=103.0).contains(&v[1])
            })
            .collect();
        let min_x = cap.iter().map(|v| v[0]).fold(f32::INFINITY, f32::min);
        let max_x = cap.iter().map(|v| v[0]).fold(f32::NEG_INFINITY, f32::max);
        assert!((min_x - 65.1).abs() < 0.001);
        assert!((max_x - 71.9).abs() < 0.001);
    }

    #[test]
    fn card_cavities_do_not_intersect_inserted_media() {
        let mh = media_holder_spec();
        for (kind, backup, width, length, thickness, offsets) in [
            (
                MediaHolderKind::MicroSd,
                false,
                mh.micro_sd_card_w_mm,
                mh.micro_sd_card_h_mm,
                mh.micro_sd_card_t_mm,
                vec![0.0],
            ),
            (
                MediaHolderKind::MicroSd,
                true,
                mh.micro_sd_card_w_mm,
                mh.micro_sd_card_h_mm,
                mh.micro_sd_card_t_mm,
                vec![-9.5, 9.5],
            ),
            (
                MediaHolderKind::FullSd,
                false,
                mh.full_sd_card_w_mm,
                mh.full_sd_card_h_mm,
                mh.full_sd_card_t_mm,
                vec![0.0],
            ),
        ] {
            let mut design = sample_design(BoxArtTemplate::BlurayCase, kind);
            design.micro_sd_backup_slot = backup;
            let holder = make_holder(&design);
            for offset in offsets {
                let media = block(
                    offset - width as f64 / 2.0,
                    -length as f64 / 2.0,
                    3.8,
                    width as f64,
                    length as f64,
                    thickness as f64,
                );
                assert!(
                    holder.intersection(&media).volume().abs() < 1e-5,
                    "{kind:?}, backup={backup}"
                );
            }
        }
    }
}
