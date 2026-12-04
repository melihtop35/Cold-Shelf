//! Supplied case meshes and the interchangeable media-holder interface shared by preview/export.

use super::model::{BoxArtDesign, BoxArtTemplate, MediaHolderKind, UsbConnectorKind};
use super::physical_specs::media_holder_spec;
use crate::error::{ColdShelfError, Result};
use manifold_csg::{CrossSection, Manifold};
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
        total_depth_mm: 14.0,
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

fn extrude_xz_polygon_along_y(polygon_xz: &[[f64; 2]], y_min: f64, y_max: f64) -> Manifold {
    let section = CrossSection::from_simple_polygon(polygon_xz);
    Manifold::extrude(&section, y_max - y_min)
        .rotate(90.0, 0.0, 0.0)
        .translate(0.0, y_max, 0.0)
}

fn male_dovetail_rail(center_x: f64, center_y: f64, floor_z: f64) -> Manifold {
    // Strictly convex CCW trapezoid in XZ extruded along Y ∈ [center_y - 8.0, center_y + 8.0]:
    // 5.0 mm wide (X = ±2.5) at Z = floor_z, flaring at 45° to 9.0 mm (X = ±4.5) at Z = floor_z + 2.0,
    // anchored 0.1 mm into the floor (Z = floor_z - 0.1, X = ±2.4).
    let profile = [
        [center_x - 2.4, floor_z - 0.1],
        [center_x + 2.4, floor_z - 0.1],
        [center_x + 4.5, floor_z + 2.0],
        [center_x - 4.5, floor_z + 2.0],
    ];
    extrude_xz_polygon_along_y(&profile, center_y - 8.0, center_y + 8.0)
}

fn dovetail_base() -> Manifold {
    block(-7.2, -12.0, 0.0, 14.4, 24.0, 3.2)
}

fn cut_dovetail_channel(holder: Manifold) -> Manifold {
    // Female 45° dovetail channel open through -Y and closed by a solid rear stop wall at +Y = +8.3 mm.
    // Strictly convex CCW profile crossing Z = 0.0 cleanly at X = ±2.70 (5.40 mm base, 0.20 mm horizontal /
    // 0.14 mm normal clearance), flaring at 45° to X = ±4.70 (9.40 mm width) across Z = 2.0..2.20 (0.20 mm
    // ceiling clearance), leaving a 1.00 mm solid roof (Z = 2.20..3.20) and >= 2.50 mm thick side walls,
    // with a 0.15 mm front-entry retention strip descending from the ceiling at Z = 2.05..2.21.
    let profile = [
        [-2.2, -0.5],
        [2.2, -0.5],
        [4.7, 2.0],
        [4.7, 2.2],
        [-4.7, 2.2],
        [-4.7, 2.0],
    ];
    let cutter = extrude_xz_polygon_along_y(&profile, -40.0, 8.3);
    let retention_strip = block(-3.0, -7.5, 2.05, 6.0, 1.0, 0.16);
    Manifold::batch_union(&[holder.difference(&cutter), retention_strip])
}

fn optical_holder() -> Manifold {
    let base_and_support = cylinder_z(0.0, 0.0, 0.0, 16.0, 4.4)
        .difference(&cylinder_z(0.0, 0.0, 3.2, 7.6, 1.3));
    let neck = cylinder_z(0.0, 0.0, 3.2, 7.35, 2.6);
    let barb = Manifold::cylinder(0.25, 7.35, 7.62, 96, false).translate(0.0, 0.0, 5.8);
    let lead_in = Manifold::cylinder(0.5, 7.62, 6.8, 96, false).translate(0.0, 0.0, 6.05);
    let bore = Manifold::batch_union(&[
        cylinder_z(0.0, 0.0, 3.2, 6.0, 2.6),
        cylinder_z(0.0, 0.0, 5.8, 6.35, 0.8),
    ]);
    let mut hub = Manifold::batch_union(&[neck, barb, lead_in]).difference(&bore);
    // Three full-diameter cuts produce six leaves without cutting the common bridge.
    for angle in (0..3).map(|index| index as f64 * 60.0) {
        let slit = block(-9.0, -0.6, 3.2, 18.0, 1.2, 3.5).rotate(0.0, 0.0, angle);
        hub = hub.difference(&slit);
    }
    Manifold::batch_union(&[cut_dovetail_channel(base_and_support), hub])
}

fn card_holder(width: f64, length: f64, thickness: f64, lip: f64) -> Manifold {
    let inside_w = width + 0.35;
    let inside_l = length + 0.4;
    let wall = 1.6;
    let left = -inside_w * 0.5;
    let front = -inside_l * 0.5;
    let lip_z = 3.2 + thickness + 0.3;
    let top = lip_z + 0.8;
    let shell = block(left - wall, front, 0.0, inside_w + 2.0 * wall, inside_l + wall, top)
        .difference(&block(left, front - 0.1, 3.2, inside_w, inside_l + 0.1, lip_z - 3.2))
        .difference(&block(left + lip, front - 0.1, lip_z, inside_w - 2.0 * lip, inside_l + 0.1, 0.8))
        .difference(&cylinder_z(0.0, front - 2.0, 2.9, 3.0, 0.4));
    Manifold::batch_union(&[
        shell,
        block(left - 0.1, front + 2.0, 3.19, inside_w + 0.2, 0.6, 0.21),
    ])
}

fn full_sd_holder(width: f64, length: f64, thickness: f64) -> Manifold {
    let inside_w = width + 0.65;
    let inside_l = length + 0.4;
    let wall = 1.6;
    let left = -inside_w * 0.5;
    let front = -inside_l * 0.5;
    let lip = 1.65;
    let lip_z = 3.2 + thickness + 0.5;
    let shell = block(left - wall, front, 0.0, inside_w + 2.0 * wall, inside_l + wall, lip_z + 0.7)
        .difference(&block(left, front - 0.1, 3.2, inside_w, inside_l + 0.1, lip_z - 3.2))
        .difference(&block(left + lip, front - 0.1, lip_z, inside_w - 2.0 * lip, inside_l + 0.1, 0.7))
        .difference(&block(left, front - 0.1, lip_z, inside_w, 3.6, 0.7));
    let holder = Manifold::batch_union(&[
        shell,
        block(-3.0, front + 7.0, 3.19, 6.0, 0.6, 0.16),
    ]);
    cut_dovetail_channel(holder.difference(&cylinder_z(0.0, front, 2.6, 6.5, 0.7)))
}

fn usb_holder(
    width: f64,
    length: f64,
    thickness: f64,
    lift: f64,
    connector_width: f64,
    connector_thickness: f64,
) -> Manifold {
    let inside_w = width.max(connector_width) + 0.4;
    let inside_l = length + 0.4;
    let left = 7.8;
    let right = left + inside_w;
    let front = -inside_l * 0.5;
    let lip_z = (thickness + lift).max(connector_thickness) + 0.3;
    let top = lip_z + 0.8;
    Manifold::batch_union(&[
        cut_dovetail_channel(dovetail_base()),
        block(left - 1.6, front, 0.0, 1.6, inside_l + 1.6, top),
        block(right, front, 0.0, 1.6, inside_l + 1.6, top),
        block(left - 1.6, inside_l * 0.5, 0.0, inside_w + 3.2, 1.6, top),
        block(left - 0.1, front, lip_z, 1.5, inside_l, 0.8),
        block(right - 1.4, front, lip_z, 1.5, inside_l, 0.8),
        block(left - 0.1, front + 2.0, 0.0, inside_w + 0.2, 0.6, 0.2),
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
                        1.3,
                    )
                    .translate(*offset, -5.3, 0.0)
                })
                .collect();
            let mut parts = vec![dovetail_base()];
            parts.extend(holders);
            cut_dovetail_channel(Manifold::batch_union(&parts))
        }
        MediaHolderKind::FullSd => full_sd_holder(
            mh.full_sd_card_w_mm as f64,
            mh.full_sd_card_h_mm as f64,
            mh.full_sd_card_t_mm as f64,
        ),
        MediaHolderKind::ModularUsb => {
            let (connector_width, connector_thickness) = match usb.connector {
                UsbConnectorKind::UsbA => (mh.usb_a_socket_w_mm as f64, mh.usb_a_socket_t_mm as f64),
                UsbConnectorKind::UsbC => (mh.usb_c_socket_w_mm as f64, mh.usb_c_socket_t_mm as f64),
            };
            let connector_length = match usb.connector {
                UsbConnectorKind::UsbA => mh.usb_a_socket_d_mm as f64,
                UsbConnectorKind::UsbC => mh.usb_c_socket_d_mm as f64,
            };
            let lift = ((connector_thickness - usb.body_thickness_mm as f64) * 0.5).max(0.0);
            usb_holder(
                usb.body_width_mm as f64,
                usb.body_length_mm as f64 + connector_length,
                usb.body_thickness_mm as f64,
                lift,
                connector_width,
                connector_thickness,
            )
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
            UsbConnectorKind::UsbA => mh.usb_a_socket_t_mm,
            UsbConnectorKind::UsbC => mh.usb_c_socket_t_mm,
        };
        let lift = ((connector_thickness - usb.body_thickness_mm) * 0.5).max(0.0);
        let total_depth = asset.total_depth_mm;
        let holder_top = CASE_FLOOR_Z + (lift + usb.body_thickness_mm).max(connector_thickness) + 1.1;
        if holder_top > total_depth - CASE_FLOOR_Z + 0.0001 {
            return Err(ColdShelfError::InvalidPath(format!(
                "The {} mm USB body plus its modular holder exceeds this supplied case's usable depth; maximum USB body thickness is {:.1} mm (connector dimensions may require less)",
                usb.body_thickness_mm,
                total_depth - 2.0 * CASE_FLOOR_Z - 1.1,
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
    let dovetail_rail = male_dovetail_rail(center[0] as f64, center[1] as f64, floor_z as f64);
    let mut body = facets_to_part("body", &body_facets, identity());
    append_manifold(&mut body, &dovetail_rail)?;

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

    fn local_male_dovetail_rail() -> Manifold {
        let profile = [[-2.5, 0.0], [2.5, 0.0], [4.5, 2.0], [-4.5, 2.0]];
        extrude_xz_polygon_along_y(&profile, -8.0, 8.0)
    }

    #[test]
    fn all_holders_clear_the_common_receiver_including_double_micro_sd() {
        let male_rail = local_male_dovetail_rail();
        let cutter_profile = [
            [-2.2, -0.5],
            [2.2, -0.5],
            [4.7, 2.0],
            [4.7, 2.2],
            [-4.7, 2.2],
            [-4.7, 2.0],
        ];
        let retention_strip = block(-3.0, -7.5, 2.05, 6.0, 1.0, 0.15);
        let strip_gap = block(-3.0, -7.5, 2.0, 6.0, 1.0, 0.05);
        let female_channel_clearance =
            extrude_xz_polygon_along_y(&cutter_profile, -40.0, 8.3).difference(&retention_strip);
        let solid_roof = block(-7.2, -8.0, 2.2, 14.4, 20.0, 1.0);
        let rear_stop = block(-4.7, 8.3, 0.0, 9.4, 3.7, 3.2);
        let side_walls = [
            block(-7.2, -12.0, 0.0, 2.5, 24.0, 2.5),
            block(4.7, -12.0, 0.0, 2.5, 24.0, 2.5),
            block(-7.2, -8.0, 0.0, 2.5, 20.0, 3.2),
            block(4.7, -8.0, 0.0, 2.5, 20.0, 3.2),
        ];
        let tightened_base_walls = [
            block(-2.85, -8.0, 0.0, 0.09, 16.0, 0.05),
            block(2.76, -8.0, 0.0, 0.09, 16.0, 0.05),
        ];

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
                assert!(
                    solid_roof.difference(&holder).volume().abs() < 1e-5,
                    "{kind:?}, backup={backup}: missing 1.00 mm dovetail roof"
                );
                assert!(
                    rear_stop.difference(&holder).volume().abs() < 1e-5,
                    "{kind:?}, backup={backup}: missing +Y rear stop wall"
                );
                for wall in &side_walls {
                    assert!(
                        wall.difference(&holder).volume().abs() < 1e-5,
                        "{kind:?}, backup={backup}: missing >= 2.50 mm dovetail side wall"
                    );
                }
                for wall in &tightened_base_walls {
                    assert!(
                        wall.difference(&holder).volume().abs() < 1e-5,
                        "{kind:?}, backup={backup}: missing tightened 5.40 mm dovetail base flank"
                    );
                }
                assert!(
                    retention_strip.difference(&holder).volume().abs() < 1e-5,
                    "{kind:?}, backup={backup}: missing 0.15 mm front retention strip"
                );
                assert!(
                    holder.intersection(&strip_gap).volume().abs() < 1e-5,
                    "{kind:?}, backup={backup}: obstructed 0.05 mm gap below front retention strip"
                );
                assert!(
                    holder.intersection(&male_rail).volume().abs() < 1e-5,
                    "{kind:?}, backup={backup}: collision with male 45-degree dovetail rail"
                );
                assert!(
                    holder.intersection(&female_channel_clearance).volume().abs() < 1e-5,
                    "{kind:?}, backup={backup}: obstructed female dovetail clearance"
                );
            }
        }
    }

    #[test]
    fn optical_hub_has_six_separate_leaves_and_clears_a_real_disc() {
        let holder = optical_holder();
        let slice = cylinder_z(0.0, 0.0, 6.0, 7.7, 0.01)
            .difference(&cylinder_z(0.0, 0.0, 6.0, 7.5, 0.01));
        let leaves = holder.intersection(&slice);
        assert_eq!(leaves.decompose().len(), 6);
        let disc = cylinder_z(0.0, 0.0, 4.4, 60.0, 1.2)
            .difference(&cylinder_z(0.0, 0.0, 4.4, 7.5, 1.2));
        assert!(holder.intersection(&disc).volume().abs() < 1e-5);
        let base = cut_dovetail_channel(cylinder_z(0.0, 0.0, 0.0, 16.0, 3.2));
        assert!(base.difference(&holder).volume().abs() < 1e-5);
        assert!(
            holder
                .difference(&cylinder_z(0.0, 0.0, -0.5, 16.001, 10.0))
                .volume()
                .abs()
                < 1e-5
        );
    }

    #[test]
    fn bluray_center_and_open_usb_footprint_are_separate_from_the_receiver() {
        let mut design = sample_design(BoxArtTemplate::BlurayCase, MediaHolderKind::ModularUsb);
        design.usb_cradle.body_width_mm = 18.0;
        design.usb_cradle.body_thickness_mm = 8.0;
        design.usb_cradle.body_length_mm = 45.0;
        let holder = make_holder(&design);
        let x = 7.8 + (18.0 + 0.4) / 2.0;
        let length = 45.0 + media_holder_spec().usb_a_socket_d_mm as f64;
        let footprint = block(x - 9.0, -length * 0.5, 0.2, 18.0, length, 8.0);
        assert!(holder.intersection(&footprint).volume().abs() < 1e-5);
        let usb_dovetail_fusion = block(6.2, -12.0, 0.0, 1.0, 24.0, 3.2);
        assert!(
            (holder.intersection(&usb_dovetail_fusion).volume() - usb_dovetail_fusion.volume())
                .abs()
                < 1e-5,
            "USB outer wall must fuse solidly with dovetail base across Z = 0..3.2 mm"
        );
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
                (v[2] - 3.4).abs() < 0.001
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
        assert!((min_x - 64.0).abs() < 0.001);
        assert!((max_x - 73.0).abs() < 0.001);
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
        assert!(max_radius <= 60.5, "USB frame radius {max_radius}");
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
    fn optical_disc_and_holder_clear_the_closed_case_lids() {
        let disc = cylinder_z(0.0, 0.0, 4.4, 60.0, 1.2)
            .difference(&cylinder_z(0.0, 0.0, 4.4, 7.5, 1.2));
        for asset in &CASES {
            let place = |solid: &Manifold| solid.translate(
                asset.hub_center_mm[0] as f64,
                asset.hub_center_mm[1] as f64,
                CASE_FLOOR_Z as f64,
            );
            let holder = place(&optical_holder());
            let disc = place(&disc);
            for lid in source_solids(&parse_stl(asset.lid, "case lid").unwrap()) {
                let lid = lid.rotate(180.0, 0.0, 0.0).translate(
                    0.0, asset.height_mm as f64, asset.total_depth_mm as f64,
                );
                assert!(holder.intersection(&lid).volume().abs() < 1e-4, "{:?}: holder", asset.template);
                assert!(disc.intersection(&lid).volume().abs() < 1e-4, "{:?}: disc", asset.template);
            }
        }
    }

    #[test]
    fn maximum_usb_frame_does_not_intersect_supplied_case_components() {
        for asset in &CASES {
            let mut design = sample_design(asset.template, MediaHolderKind::ModularUsb);
            design.usb_cradle.body_width_mm = 30.0;
            design.usb_cradle.body_length_mm = 75.0;
            design.usb_cradle.body_thickness_mm = match asset.template {
                BoxArtTemplate::CdJewel => 6.1,
                _ => 10.1,
            };
            let holder = make_holder(&design).translate(
                asset.hub_center_mm[0] as f64,
                asset.hub_center_mm[1] as f64,
                1.4,
            );
            let drive = block(
                asset.hub_center_mm[0] as f64 + 8.0,
                asset.hub_center_mm[1] as f64 - 87.0 / 2.0,
                1.6,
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
                (v[2] - 3.4).abs() < 0.001
                    && (60.0..=77.0).contains(&v[0])
                    && (87.0..=103.0).contains(&v[1])
            })
            .collect();
        let min_x = cap.iter().map(|v| v[0]).fold(f32::INFINITY, f32::min);
        let max_x = cap.iter().map(|v| v[0]).fold(f32::NEG_INFINITY, f32::max);
        assert!((min_x - 64.0).abs() < 0.001);
        assert!((max_x - 73.0).abs() < 0.001);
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
                    -length as f64 / 2.0 - if kind == MediaHolderKind::MicroSd { 5.3 } else { 0.0 },
                    3.4,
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

    #[test]
    fn sliding_rails_retain_media_at_both_sides() {
        {
            let (width, length, thickness, lip) = (11.0, 15.0, 1.0, 1.3);
            let holder = card_holder(width, length, thickness, lip);
            let gap = width + 0.35 - 2.0 * lip;
            assert!(width - gap >= 1.8);
            let opening = block(-gap / 2.0, -length / 2.0, 3.2 + thickness + 0.4, gap, length, 0.5);
            assert!(holder.intersection(&opening).volume().abs() < 1e-5);
            for x in [-width / 2.0 + 0.1, width / 2.0 - 0.2] {
                let probe = block(x, -length / 2.0 + 1.0, 3.2 + thickness + 0.4, 0.1, length - 2.0, 0.5);
                assert!((holder.intersection(&probe).volume() - probe.volume()).abs() < 1e-5);
            }
            for shift in [-0.175, 0.175] {
                let projected_media = block(shift - width / 2.0, -length / 2.0, 3.2 + thickness + 0.4, width, length, 0.5);
                let overlap_width = holder.intersection(&projected_media).volume() / (length * 0.5);
                assert!((overlap_width - (width - gap)).abs() < 1e-4);
                assert!(lip - 0.35 >= 0.9);
            }
        }
        let width = 30.0;
        let gap = width + 0.4 - 2.0 * 1.4;
        assert!(width - gap >= 1.8);
        let holder = usb_holder(width, 87.0, 6.1, 0.0, 12.5, 5.0);
        let opening = block(7.8 + 1.4, -43.0, 6.5, gap, 86.0, 0.5);
        assert!(holder.intersection(&opening).volume().abs() < 1e-5);
        for x in [7.8 + 0.3, 7.8 + 0.4 + width - 0.4] {
            let probe = block(x, -40.0, 6.5, 0.1, 80.0, 0.5);
            assert!((holder.intersection(&probe).volume() - probe.volume()).abs() < 1e-5);
        }
        for shift in [-0.2, 0.2] {
            let media = block(8.0 + shift, -43.0, 6.5, width, 86.0, 0.5);
            let overlap_width = holder.intersection(&media).volume() / (86.0 * 0.5);
            assert!((overlap_width - (width - gap)).abs() < 1e-4);
        }
    }

    #[test]
    fn full_sd_pocket_clearance_retention_and_finger_access() {
        let holder = make_holder(&sample_design(BoxArtTemplate::CdJewel, MediaHolderKind::FullSd));
        let front = -16.2;
        let empty = |probe: &Manifold| assert!(holder.intersection(probe).volume().abs() < 1e-5);
        let filled = |probe: &Manifold| {
            assert!((holder.intersection(probe).volume() - probe.volume()).abs() < 1e-5);
        };

        // The narrow raised stop is the only obstruction inside the nominal pocket.
        let pocket = block(-12.325, front, 3.2, 24.65, 32.4, 2.6)
            .difference(&block(-3.0, front + 7.0, 3.2, 6.0, 0.6, 0.15));
        empty(&pocket);
        for x in [-12.425, 12.325] {
            filled(&block(x, 0.0, 3.3, 0.1, 1.0, 2.4));
        }
        filled(&block(-3.0, front + 7.0, 3.2, 6.0, 0.6, 0.15));
        empty(&block(-4.0, front + 7.0, 3.2, 1.0, 0.6, 0.15));
        empty(&block(3.0, front + 7.0, 3.2, 1.0, 0.6, 0.15));
        empty(&block(-3.0, front + 7.0, 3.35, 6.0, 0.6, 0.1));

        empty(&cylinder_z(0.0, front, 2.7, 6.5, 0.6));
        filled(&block(-0.2, front + 6.6, 3.0, 0.4, 0.2, 0.2));
        for x in [-12.325, 10.675] {
            empty(&block(x, front, 5.8, 1.65, 3.5, 0.7));
            filled(&block(x, front + 3.5, 5.8, 1.65, 28.9, 0.7));
        }
        empty(&block(-10.675, front, 5.8, 21.35, 32.4, 0.7));
        for shift in [-0.325, 0.325] {
            let media = block(shift - 12.0, front + 3.5, 5.8, 24.0, 28.9, 0.7);
            let overlap = holder.intersection(&media).volume() / (28.9 * 0.7);
            assert!((overlap - 2.65).abs() < 1e-4);
            let opposite_edge = if shift < 0.0 { 10.675 } else { shift - 12.0 };
            filled(&block(opposite_edge, front + 3.5, 5.8, 1.0, 28.9, 0.7));
        }
        empty(&block(-20.0, -20.0, 6.5, 40.0, 40.0, 0.1));
        assert!((10.0 - 2.0 * CASE_FLOOR_Z as f64 - 6.5 - 0.7).abs() < 1e-5);
    }

    #[test]
    fn narrow_usb_body_and_full_size_connector_fit() {
        let mut design = sample_design(BoxArtTemplate::BlurayCase, MediaHolderKind::ModularUsb);
        design.usb_cradle.body_width_mm = 12.0;
        design.usb_cradle.body_thickness_mm = 4.0;
        design.usb_cradle.body_length_mm = 30.0;
        let holder = make_holder(&design);
        let x = 7.8 + (12.5 + 0.4) / 2.0;
        let body = block(x - 6.0, -21.0, 0.7, 12.0, 30.0, 4.0);
        let connector = block(x - 6.25, 9.0, 0.2, 12.5, 12.0, 5.0);
        assert!(holder.intersection(&body).volume().abs() < 1e-5);
        assert!(holder.intersection(&connector).volume().abs() < 1e-5);
    }

    #[test]
    fn card_entry_notch_remains_open_after_attaching_the_clip() {
        for (kind, backup, offsets) in [
            (MediaHolderKind::MicroSd, false, vec![0.0]),
            (MediaHolderKind::MicroSd, true, vec![-9.5, 9.5]),
            (MediaHolderKind::FullSd, false, vec![0.0]),
        ] {
            let mut design = sample_design(BoxArtTemplate::BlurayCase, kind);
            design.micro_sd_backup_slot = backup;
            let front = if kind == MediaHolderKind::MicroSd { -13.0 } else { -16.2 };
            for offset in offsets {
                let notch = block(offset - 0.2, front, 3.05, 0.4, 0.8, 0.1);
                assert!(make_holder(&design).intersection(&notch).volume().abs() < 1e-5, "{kind:?}");
            }
        }
    }

    #[test]
    fn all_four_holders_rest_flat_on_z_zero_with_grounded_outer_skirts() {
        let filled = |holder: &Manifold, probe: &Manifold, label: &str| {
            assert!(
                (holder.intersection(probe).volume() - probe.volume()).abs() < 1e-5,
                "{label}: expected solid skirt down to Z = 0"
            );
        };

        for (kind, backup) in [
            (MediaHolderKind::OpticalDisc, false),
            (MediaHolderKind::MicroSd, false),
            (MediaHolderKind::MicroSd, true),
            (MediaHolderKind::FullSd, false),
            (MediaHolderKind::ModularUsb, false),
        ] {
            let mut design = sample_design(BoxArtTemplate::BlurayCase, kind);
            design.micro_sd_backup_slot = backup;
            let holder = make_holder(&design);
            assert_eq!(holder.decompose().len(), 1, "{kind:?}, backup={backup}");
            let part = convert_module(&holder).unwrap();
            let min_z = part
                .vertices_mm
                .iter()
                .map(|point| point[2])
                .fold(f32::INFINITY, f32::min);
            assert!(min_z.abs() < 1e-5, "{kind:?}, backup={backup}: min_z={min_z}");

            match kind {
                MediaHolderKind::OpticalDisc => {
                    for probe in [
                        block(-13.5, -1.0, 0.0, 7.0, 2.0, 2.7),
                        block(6.5, -1.0, 0.0, 7.0, 2.0, 2.7),
                        block(-1.0, 9.0, 0.0, 2.0, 5.0, 2.7),
                    ] {
                        filled(&holder, &probe, "OpticalDisc");
                    }
                }
                MediaHolderKind::FullSd => {
                    for probe in [
                        block(-13.8, -15.0, 0.0, 7.0, 30.0, 2.7),
                        block(6.8, -15.0, 0.0, 7.0, 30.0, 2.7),
                        block(-6.0, 9.0, 0.0, 12.0, 8.5, 2.7),
                        block(-12.0, -16.0, 0.0, 5.0, 7.0, 2.6),
                    ] {
                        filled(&holder, &probe, "FullSd");
                    }
                }
                MediaHolderKind::MicroSd => {
                    for probe in [
                        block(-7.1, -11.8, 0.0, 2.2, 23.6, 2.7),
                        block(4.9, -11.8, 0.0, 2.2, 23.6, 2.7),
                        block(-5.5, 8.5, 0.0, 11.0, 3.3, 2.7),
                    ] {
                        filled(&holder, &probe, "MicroSd");
                    }
                    if backup {
                        for probe in [
                            block(-16.5, -12.8, 0.0, 4.0, 16.5, 2.7),
                            block(12.5, -12.8, 0.0, 4.0, 16.5, 2.7),
                        ] {
                            filled(&holder, &probe, "MicroSd dual wing");
                        }
                    }
                }
                MediaHolderKind::ModularUsb => {
                    for probe in [
                        block(-7.1, -11.8, 0.0, 2.2, 23.6, 2.7),
                        block(4.9, -11.8, 0.0, 2.8, 23.6, 3.2),
                        block(-5.5, 8.5, 0.0, 11.0, 3.3, 2.7),
                    ] {
                        filled(&holder, &probe, "ModularUsb");
                    }
                    let usb_floor_cut = block(7.8, -20.0, 0.2, 18.4, 40.0, 2.5);
                    assert!(
                        holder.intersection(&usb_floor_cut).volume().abs() < 1e-5,
                        "ModularUsb: cavity at X >= 7.8 must stay open"
                    );
                }
            }
        }
    }

    #[test]
    fn all_four_holders_have_zero_intersection_with_supplied_case_bodies() {
        for asset in &CASES {
            let center = asset.hub_center_mm;
            let body_parts = source_solids(&parse_stl(asset.body, "case body").unwrap());
            let lid_parts = source_solids(&parse_stl(asset.lid, "case lid").unwrap());
            let dovetail_rail = male_dovetail_rail(
                center[0] as f64,
                center[1] as f64,
                CASE_FLOOR_Z as f64,
            );
            for (kind, backup) in [
                (MediaHolderKind::OpticalDisc, false),
                (MediaHolderKind::MicroSd, false),
                (MediaHolderKind::MicroSd, true),
                (MediaHolderKind::FullSd, false),
                (MediaHolderKind::ModularUsb, false),
            ] {
                let mut design = sample_design(asset.template, kind);
                design.micro_sd_backup_slot = backup;
                if kind == MediaHolderKind::ModularUsb {
                    design.usb_cradle.body_thickness_mm = 5.0;
                }
                let holder = make_holder(&design).translate(
                    center[0] as f64,
                    center[1] as f64,
                    CASE_FLOOR_Z as f64,
                );
                for body_part in &body_parts {
                    let overlap = holder.intersection(body_part).volume().abs();
                    assert!(
                        overlap < 1e-4,
                        "{:?}, {kind:?}, backup={backup}: body overlap {overlap} mm³",
                        asset.template
                    );
                }
                for lid_part in &lid_parts {
                    let lid = lid_part.rotate(180.0, 0.0, 0.0).translate(
                        0.0,
                        asset.height_mm as f64,
                        asset.total_depth_mm as f64,
                    );
                    let overlap = holder.intersection(&lid).volume().abs();
                    assert!(
                        overlap < 1e-4,
                        "{:?}, {kind:?}, backup={backup}: closed lid overlap {overlap} mm³",
                        asset.template
                    );
                }
                assert!(
                    holder.intersection(&dovetail_rail).volume().abs() < 1e-5,
                    "{:?}, {kind:?}, backup={backup}: male dovetail rail overlap",
                    asset.template
                );
            }
        }
    }

    #[test]
    fn bluray_14mm_hinge_and_ten_mm_usb_fit_closed_lid() {
        let asset = CASES
            .iter()
            .find(|case| case.template == BoxArtTemplate::BlurayCase)
            .unwrap();
        let mh = media_holder_spec();
        let body_parts = source_solids(&parse_stl(asset.body, "case body").unwrap());
        let lid_parts = source_solids(&parse_stl(asset.lid, "case lid").unwrap());

        for connector in [UsbConnectorKind::UsbA, UsbConnectorKind::UsbC] {
            let mut design = sample_design(BoxArtTemplate::BlurayCase, MediaHolderKind::ModularUsb);
            design.usb_cradle.connector = connector;
            design.usb_cradle.body_width_mm = 20.0;
            design.usb_cradle.body_thickness_mm = 10.0;
            design.usb_cradle.body_length_mm = 54.5;

            let case = build_printable_case(&design).unwrap();
            assert_eq!(case.outer_depth_mm, 14.0);
            assert_eq!(case.hinge_origin_mm, [2.6, 0.0, 11.8]);

            let holder = make_holder(&design).translate(
                asset.hub_center_mm[0] as f64,
                asset.hub_center_mm[1] as f64,
                CASE_FLOOR_Z as f64,
            );
            let connector_length = match connector {
                UsbConnectorKind::UsbA => mh.usb_a_socket_d_mm as f64,
                UsbConnectorKind::UsbC => mh.usb_c_socket_d_mm as f64,
            };
            let total_length = 54.5 + connector_length;
            let drive = block(
                asset.hub_center_mm[0] as f64 + 8.0,
                asset.hub_center_mm[1] as f64 - total_length * 0.5,
                CASE_FLOOR_Z as f64 + 0.2,
                20.0,
                total_length,
                10.0,
            );
            assert!(
                holder.intersection(&drive).volume().abs() < 1e-4,
                "{connector:?}: holder intersects 20x10x54.5 mm USB drive"
            );
            for body_part in &body_parts {
                assert!(
                    holder.intersection(body_part).volume().abs() < 1e-4,
                    "{connector:?}: holder intersects BluRay_Alt_Govde"
                );
                assert!(
                    drive.intersection(body_part).volume().abs() < 1e-4,
                    "{connector:?}: drive intersects BluRay_Alt_Govde"
                );
            }
            for lid_part in &lid_parts {
                let lid = lid_part.rotate(180.0, 0.0, 0.0).translate(
                    0.0,
                    asset.height_mm as f64,
                    asset.total_depth_mm as f64,
                );
                assert!(
                    holder.intersection(&lid).volume().abs() < 1e-4,
                    "{connector:?}: holder intersects closed BluRay_Ust_Kapak"
                );
                assert!(
                    drive.intersection(&lid).volume().abs() < 1e-4,
                    "{connector:?}: 10 mm USB drive intersects closed BluRay_Ust_Kapak"
                );
            }
        }
    }

    #[test]
    fn all_four_holders_slide_on_dovetail_stop_at_rear_and_lock_vertically() {
        let male_rail = local_male_dovetail_rail();
        let swept_male_rail = extrude_xz_polygon_along_y(
            &[[-2.5, 0.0], [2.5, 0.0], [4.5, 2.0], [-4.5, 2.0]],
            -40.0,
            8.0,
        );

        for (kind, backup) in [
            (MediaHolderKind::OpticalDisc, false),
            (MediaHolderKind::MicroSd, false),
            (MediaHolderKind::MicroSd, true),
            (MediaHolderKind::FullSd, false),
            (MediaHolderKind::ModularUsb, false),
        ] {
            let mut design = sample_design(BoxArtTemplate::BlurayCase, kind);
            design.micro_sd_backup_slot = backup;
            let holder = make_holder(&design);
            assert_eq!(holder.decompose().len(), 1, "{kind:?}, backup={backup}");
            assert!(
                holder.intersection(&swept_male_rail).volume().abs() < 1e-5,
                "{kind:?}, backup={backup}: swept male dovetail from -Y collides with holder"
            );
            for y in [18.0, 15.0, 12.0, 9.0, 6.0, 3.0, 0.0] {
                let slid = holder.translate(0.0, y, 0.0);
                assert!(
                    slid.intersection(&male_rail).volume().abs() < 1e-5,
                    "{kind:?}, backup={backup}: collision while sliding at Y={y}"
                );
            }
            let past_stop = holder.translate(0.0, -2.0, 0.0);
            assert!(
                past_stop.intersection(&male_rail).volume() > 5.0,
                "{kind:?}, backup={backup}: failed to hit +Y rear stop wall at Y=-2.0"
            );
            let pressed_rail = male_rail.translate(0.0, 0.0, 0.10);
            assert!(
                (holder.intersection(&pressed_rail).volume() - 0.30).abs() < 1e-4,
                "{kind:?}, backup={backup}: front retention strip did not engage +Z=0.10 lift"
            );
            let lifted_half = holder.translate(0.0, 0.0, 0.5);
            assert!(
                lifted_half.intersection(&male_rail).volume() > 0.1,
                "{kind:?}, backup={backup}: dovetail flanks did not catch on +Z=0.5 lift"
            );
            let lifted_one = holder.translate(0.0, 0.0, 1.0);
            assert!(
                lifted_one.intersection(&male_rail).volume() > 5.0,
                "{kind:?}, backup={backup}: dovetail flanks did not lock on +Z=1.0 lift"
            );
        }
    }
}
