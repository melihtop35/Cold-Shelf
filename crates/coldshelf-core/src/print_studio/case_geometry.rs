//! Printable case geometry shared by preview and export.

use super::model::{BoxArtDesign, BoxArtTemplate, MediaHolderKind, UsbConnectorKind};
use super::physical_specs::{media_holder_spec, physical_case_spec};
use crate::error::{ColdShelfError, Result};
use manifold_csg::Manifold;
use serde::Serialize;

const WALL: f64 = 1.8;
const SEAM: f64 = 0.25;
const PIN_RADIUS: f64 = 1.25;
const SOCKET_RADIUS: f64 = 1.55;
const SOCKET_OUTER_RADIUS: f64 = 3.25;
const AXIS_X: f64 = -3.45;
const CD_TRAY_BOTTOM: f64 = WALL + 0.6;
const CD_TRAY_THICKNESS: f64 = 1.0;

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
    pub outer_depth_mm: f32,
    pub hinge_origin_mm: [f32; 3],
}

fn block(x: f64, y: f64, z: f64, dx: f64, dy: f64, dz: f64) -> Manifold {
    Manifold::cube(dx, dy, dz, false).translate(x, y, z)
}

fn cylinder_z(x: f64, y: f64, z: f64, radius: f64, height: f64) -> Manifold {
    Manifold::cylinder(height, radius, radius, 96, false).translate(x, y, z)
}

fn cylinder_y(x: f64, y: f64, z: f64, radius: f64, length: f64) -> Manifold {
    Manifold::cylinder(length, radius, radius, 48, false)
        .rotate(-90.0, 0.0, 0.0)
        .translate(x, y, z)
}

fn convert(name: &str, solid: &Manifold, transform: [f32; 16]) -> Result<PrintableCasePart> {
    solid.status().map_err(|error| {
        ColdShelfError::InvalidPath(format!("Invalid {name} geometry: {error}"))
    })?;
    if solid.is_empty() || solid.volume() <= 0.0 || solid.decompose().len() != 1 {
        return Err(ColdShelfError::InvalidPath(format!(
            "{name} must be a single nonempty solid"
        )));
    }
    let (vertices, stride, indices) = solid.to_mesh_f32();
    if stride != 3 || indices.len() % 3 != 0 {
        return Err(ColdShelfError::InvalidPath(format!(
            "Invalid {name} mesh buffers"
        )));
    }
    let vertices_mm: Vec<[f32; 3]> = vertices
        .chunks_exact(3)
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    let triangles = indices
        .chunks_exact(3)
        .map(|t| [t[0], t[1], t[2]])
        .collect();
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for vertex in &vertices_mm {
        for i in 0..3 {
            min[i] = min[i].min(vertex[i]);
            max[i] = max[i].max(vertex[i]);
        }
    }
    if min.iter().chain(max.iter()).any(|n| !n.is_finite())
        || min[2].abs() > 0.001
        || (0..3).any(|i| max[i] - min[i] > 220.0)
    {
        return Err(ColdShelfError::InvalidPath(format!(
            "{name} does not fit the 220 mm print volume"
        )));
    }
    Ok(PrintableCasePart {
        name: name.into(),
        vertices_mm,
        triangles,
        assembly_transform: transform,
    })
}

fn add_optical_hub(mut body: Manifold, cx: f64, cy: f64, floor: f64) -> Manifold {
    let support = cylinder_z(cx, cy, floor - 0.1, 16.0, 0.7).difference(&cylinder_z(
        cx,
        cy,
        floor - 0.2,
        7.6,
        0.9,
    ));
    body = body.union(&support);
    let base = cylinder_z(cx, cy, floor - 0.1, 7.25, 2.2);
    let tip = Manifold::cylinder(0.9, 7.25, 7.58, 96, false).translate(cx, cy, floor + 2.1);
    let cap = Manifold::cylinder(0.6, 7.58, 7.2, 96, false).translate(cx, cy, floor + 3.0);
    let mut hub = Manifold::batch_union(&[base, tip, cap]);
    hub = hub.difference(&cylinder_z(cx, cy, floor - 0.2, 2.4, 4.1));
    for angle in (0..6).map(|i| i as f64 * 60.0) {
        let slit = block(0.0, -0.45, floor - 0.2, 8.0, 0.9, 4.1)
            .rotate(0.0, 0.0, angle)
            .translate(cx, cy, 0.0);
        hub = hub.difference(&slit);
    }
    body.union(&hub)
}

fn add_card_holder(
    mut body: Manifold,
    cx: f64,
    cy: f64,
    width: f64,
    length: f64,
    thickness: f64,
    lift: f64,
    floor: f64,
) -> Manifold {
    let clearance = 0.6;
    let inside_w = width + clearance;
    let inside_l = length + clearance;
    let rail = 1.6;
    let height = lift + thickness + 0.7;
    if lift > 0.0 {
        body = body.union(&block(
            cx - width * 0.5,
            cy - length * 0.5,
            floor - 0.1,
            width,
            length,
            lift + 0.1,
        ));
    }
    let left = block(
        cx - inside_w * 0.5 - rail,
        cy - inside_l * 0.5,
        floor - 0.1,
        rail,
        inside_l,
        height + 0.1,
    );
    let right = block(
        cx + inside_w * 0.5,
        cy - inside_l * 0.5,
        floor - 0.1,
        rail,
        inside_l,
        height + 0.1,
    );
    let stop = block(
        cx - inside_w * 0.5 - rail,
        cy + inside_l * 0.5,
        floor - 0.1,
        inside_w + 2.0 * rail,
        rail,
        height + 0.1,
    );
    let lip_l = block(
        cx - inside_w * 0.5 - 0.2,
        cy - inside_l * 0.4,
        floor + lift + thickness + 0.3,
        0.8,
        inside_l * 0.7,
        0.4,
    );
    let lip_r = block(
        cx + inside_w * 0.5 - 0.6,
        cy - inside_l * 0.4,
        floor + lift + thickness + 0.3,
        0.8,
        inside_l * 0.7,
        0.4,
    );
    Manifold::batch_union(&[body, left, right, stop, lip_l, lip_r])
}

pub fn build_printable_case(design: &BoxArtDesign) -> Result<PrintableCase> {
    let spec = physical_case_spec(design.template).ok_or_else(|| {
        ColdShelfError::InvalidPath("Printable case requires CD, DVD or Blu-ray".into())
    })?;
    let mh = media_holder_spec();
    let (w, h) = (spec.outer_width_mm as f64, spec.outer_height_mm as f64);
    let usb = design.usb_cradle.clamped();
    let media_depth = match design.media_holder {
        MediaHolderKind::OpticalDisc => mh.disc_thickness_mm as f64,
        MediaHolderKind::MicroSd => mh.micro_sd_card_t_mm as f64,
        MediaHolderKind::FullSd => mh.full_sd_card_t_mm as f64,
        MediaHolderKind::ModularUsb => usb.body_thickness_mm as f64,
    };
    let connector_depth = match usb.connector {
        UsbConnectorKind::UsbA => mh.usb_a_socket_t_mm as f64 - 0.5,
        UsbConnectorKind::UsbC => mh.usb_c_socket_t_mm as f64 - 0.5,
    };
    let lift = if design.media_holder == MediaHolderKind::ModularUsb {
        ((connector_depth - media_depth) * 0.5).max(0.0)
    } else {
        0.0
    };
    let has_tray = design.template == BoxArtTemplate::CdJewel;
    let tray_extra = if has_tray {
        CD_TRAY_BOTTOM + CD_TRAY_THICKNESS - WALL
    } else {
        0.0
    };
    let depth =
        (spec.outer_depth_mm as f64).max(media_depth + lift + 2.0 * WALL + 1.3 + tray_extra);
    let front_depth = spec.front_depth_mm as f64;
    let split = depth - front_depth;
    let axis_z = split - 2.0;
    let mut body = block(0.0, 0.0, 0.0, w, h, split).difference(&block(
        WALL,
        WALL,
        WALL,
        w - 2.0 * WALL,
        h - 2.0 * WALL,
        split,
    ));

    let tray_width = 136.6;
    let tray_height = 119.0;
    let tray_x = (w - tray_width) * 0.5;
    let tray_y = (h - tray_height) * 0.5;
    let (mut holder, cx, cy, holder_floor) = if has_tray {
        (
            block(0.0, 0.0, 0.0, tray_width, tray_height, CD_TRAY_THICKNESS),
            tray_width * 0.5,
            tray_height * 0.5,
            CD_TRAY_THICKNESS,
        )
    } else {
        (body.clone(), w * 0.5, h * 0.5, WALL)
    };
    match design.media_holder {
        MediaHolderKind::OpticalDisc => holder = add_optical_hub(holder, cx, cy, holder_floor),
        MediaHolderKind::MicroSd => {
            let offsets: &[f64] = if design.micro_sd_backup_slot {
                &[-9.5, 9.5]
            } else {
                &[0.0]
            };
            for dx in offsets {
                holder = add_card_holder(
                    holder,
                    cx + dx,
                    cy,
                    mh.micro_sd_card_w_mm as f64,
                    mh.micro_sd_card_h_mm as f64,
                    media_depth,
                    0.0,
                    holder_floor,
                );
            }
        }
        MediaHolderKind::FullSd => {
            holder = add_card_holder(
                holder,
                cx,
                cy,
                mh.full_sd_card_w_mm as f64,
                mh.full_sd_card_h_mm as f64,
                media_depth,
                0.0,
                holder_floor,
            );
        }
        MediaHolderKind::ModularUsb => {
            holder = add_card_holder(
                holder,
                cx,
                cy,
                usb.body_width_mm as f64,
                usb.body_length_mm as f64,
                media_depth,
                lift,
                holder_floor,
            );
        }
    }
    if !has_tray {
        body = holder.clone();
    } else {
        for x in [w * 0.25, w * 0.75] {
            for y in [WALL - 0.1, h - 3.2] {
                body = body.union(&block(
                    x - 5.0,
                    y,
                    CD_TRAY_BOTTOM + CD_TRAY_THICKNESS + 0.05,
                    10.0,
                    1.5,
                    0.5,
                ));
            }
        }
    }

    let mut lid = block(0.0, 0.0, split + SEAM, w, h, depth - split - SEAM).difference(&block(
        WALL,
        WALL,
        split - 1.0,
        w - 2.0 * WALL,
        h - 2.0 * WALL,
        depth - WALL - split + 1.0,
    ));

    if design.template == BoxArtTemplate::CdJewel {
        let left = (w - 120.0) * 0.5;
        let right = (w + 120.0) * 0.5;
        let ceiling = depth - WALL;
        for y in [h * 0.5 - 45.0, h * 0.5 + 35.0] {
            let rails = [
                block(left - 1.3, y, ceiling - 1.5, 1.0, 10.0, 1.6),
                block(left - 1.3, y, ceiling - 1.5, 1.9, 10.0, 0.5),
                block(right + 0.3, y, ceiling - 1.5, 1.0, 10.0, 1.6),
                block(right - 0.6, y, ceiling - 1.5, 1.9, 10.0, 0.5),
            ];
            lid = lid.union(&Manifold::batch_union(&rails));
        }
    }

    for y in [h * 0.2, h * 0.8 - 14.0] {
        let axle = cylinder_y(AXIS_X, y, axis_z, PIN_RADIUS, 14.0);
        let anchor_a = block(
            AXIS_X - 0.1,
            y,
            axis_z - PIN_RADIUS,
            -AXIS_X + WALL + 0.1,
            2.0,
            2.0 * PIN_RADIUS,
        );
        let anchor_b = block(
            AXIS_X - 0.1,
            y + 12.0,
            axis_z - PIN_RADIUS,
            -AXIS_X + WALL + 0.1,
            2.0,
            2.0 * PIN_RADIUS,
        );
        body = Manifold::batch_union(&[body, axle, anchor_a, anchor_b]);

        let socket = cylinder_y(AXIS_X, y + 3.0, axis_z, SOCKET_OUTER_RADIUS, 8.0)
            .difference(&cylinder_y(AXIS_X, y + 2.9, axis_z, SOCKET_RADIUS, 8.2))
            .difference(&block(
                AXIS_X - 1.1,
                y + 2.9,
                axis_z - SOCKET_OUTER_RADIUS - 0.1,
                2.2,
                8.2,
                SOCKET_OUTER_RADIUS + 0.2,
            ));
        let bridge = block(AXIS_X, y + 3.0, split + SEAM, -AXIS_X + 0.5, 8.0, 1.0);
        lid = Manifold::batch_union(&[lid, socket, bridge]);
    }

    for y in [h * 0.3, h * 0.7] {
        let entry = block(w - 1.6, y - 2.8, split - 3.1, 1.05, 5.6, 3.2);
        let recess = block(w - 1.95, y - 2.8, split - 4.3, 1.4, 5.6, 1.3);
        body = body.difference(&Manifold::batch_union(&[entry, recess]));
        let tongue = block(w - 1.4, y - 2.0, split - 3.8, 0.6, 4.0, 4.3);
        let hook = block(w - 1.75, y - 2.0, split - 3.8, 0.95, 4.0, 0.5);
        lid = Manifold::batch_union(&[lid, tongue, hook]);
    }

    // Lid is printed outside-face down; this transform returns it to its closed pose.
    let lid_print = lid.rotate(0.0, 180.0, 0.0).translate(w, 0.0, depth);
    let identity = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let lid_transform = [
        -1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        -1.0,
        0.0,
        w as f32,
        0.0,
        depth as f32,
        1.0,
    ];
    let mut parts = vec![
        convert("body", &body, identity)?,
        convert("lid", &lid_print, lid_transform)?,
    ];
    if has_tray {
        let tray_transform = [
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            tray_x as f32,
            tray_y as f32,
            CD_TRAY_BOTTOM as f32,
            1.0,
        ];
        parts.push(convert("tray", &holder, tray_transform)?);
    }
    Ok(PrintableCase {
        parts,
        outer_depth_mm: depth as f32,
        hinge_origin_mm: [AXIS_X as f32, 0.0, axis_z as f32],
    })
}
