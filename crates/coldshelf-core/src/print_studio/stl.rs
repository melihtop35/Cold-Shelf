//! Watertight 1:1 millimeter binary STL exporter for ColdShelf physical cases & modular media trays.
//!
//! Coordinates follow standard 3D-printing Z-up convention with `1.0 unit = 1.0 mm` and
//! `min_z == 0.0 mm` (flat bed alignment). Adapter meshes use Z-sliced heightfields;
//! full cases use separate CSG body and lid solids. Supports may be needed.

use super::model::{
    BoxArtDesign, MediaHolderKind, StlExportMode, StlExportResult, UsbConnectorKind,
};
use super::physical_specs::{media_holder_spec, physical_case_spec, PhysicalCaseSpec};
use crate::error::{ColdShelfError, Result};
use std::f32::consts::PI;
use std::fs;
use std::io::Write;
use std::path::Path;

const EPS: f32 = 1e-4;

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

    /// Emits a quad `(p00 -> p10 -> p11 -> p01)` split cleanly into 2 outward triangles.
    fn push_quad(&mut self, p00: [f32; 3], p10: [f32; 3], p11: [f32; 3], p01: [f32; 3]) {
        self.push_tri(p00, p10, p11);
        self.push_tri(p00, p11, p01);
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

fn dedup_sorted(values: &mut Vec<f32>) {
    values.retain(|v| v.is_finite());
    values.sort_by(|a, b| a.total_cmp(b));
    let mut out: Vec<f32> = Vec::with_capacity(values.len());
    for v in values.iter().copied() {
        if out.last().is_none_or(|prev| (v - *prev).abs() > EPS) {
            out.push(v);
        }
    }
    *values = out;
}

fn collect_z_levels_from_slice(heights: &[f32]) -> Vec<f32> {
    let mut zs = vec![0.0_f32];
    for &h in heights {
        if h > EPS {
            zs.push(h);
        }
    }
    dedup_sorted(&mut zs);
    zs
}

fn emit_vertical_wall_z_sliced(
    mesh: &mut MeshBuilder,
    p_start: [f32; 2],
    p_end: [f32; 2],
    z_lo: f32,
    z_hi: f32,
    z_levels: &[f32],
) {
    if z_hi <= z_lo + EPS {
        return;
    }
    let mut segs: Vec<f32> = Vec::with_capacity(z_levels.len() + 2);
    segs.push(z_lo);
    for &z in z_levels {
        if z > z_lo + EPS && z < z_hi - EPS {
            segs.push(z);
        }
    }
    segs.push(z_hi);

    for win in segs.windows(2) {
        let za = win[0];
        let zb = win[1];
        mesh.push_quad(
            [p_start[0], p_start[1], za],
            [p_end[0], p_end[1], za],
            [p_end[0], p_end[1], zb],
            [p_start[0], p_start[1], zb],
        );
    }
}

/// Rectilinear heightfield solid with `Z = 0.0` flat print bed and guaranteed 2-manifold topology.
struct HeightGridSolid {
    xs: Vec<f32>,
    ys: Vec<f32>,
    cells: Vec<f32>, // nx * ny, row-major [iy * nx + ix], strictly > 0.0
}

impl HeightGridSolid {
    fn from_rects(
        x0: f32,
        x1: f32,
        y0: f32,
        y1: f32,
        base_z: f32,
        regions: &[([f32; 4], f32)],
    ) -> Self {
        let mut xs = vec![x0, x1];
        let mut ys = vec![y0, y1];
        for (r, _) in regions {
            let rx0 = r[0].clamp(x0, x1);
            let rx1 = r[1].clamp(x0, x1);
            let ry0 = r[2].clamp(y0, y1);
            let ry1 = r[3].clamp(y0, y1);
            if rx1 > rx0 + EPS && ry1 > ry0 + EPS {
                xs.push(rx0);
                xs.push(rx1);
                ys.push(ry0);
                ys.push(ry1);
            }
        }
        dedup_sorted(&mut xs);
        dedup_sorted(&mut ys);

        let nx = xs.len().saturating_sub(1);
        let ny = ys.len().saturating_sub(1);
        let mut cells = vec![base_z.max(0.4); nx * ny];

        for iy in 0..ny {
            let cy = 0.5 * (ys[iy] + ys[iy + 1]);
            for ix in 0..nx {
                let cx = 0.5 * (xs[ix] + xs[ix + 1]);
                let mut h = base_z.max(0.4);
                for (r, rh) in regions {
                    if cx >= r[0] && cx <= r[1] && cy >= r[2] && cy <= r[3] {
                        h = (*rh).max(0.4);
                    }
                }
                cells[iy * nx + ix] = h;
            }
        }

        Self { xs, ys, cells }
    }

    fn emit(&self, mesh: &mut MeshBuilder) {
        let nx = self.xs.len().saturating_sub(1);
        let ny = self.ys.len().saturating_sub(1);
        if nx == 0 || ny == 0 {
            return;
        }
        let z_levels = collect_z_levels_from_slice(&self.cells);

        // Bottom & Top faces per cell
        for iy in 0..ny {
            let y0 = self.ys[iy];
            let y1 = self.ys[iy + 1];
            for ix in 0..nx {
                let x0 = self.xs[ix];
                let x1 = self.xs[ix + 1];
                let h = self.cells[iy * nx + ix];
                // Bottom (-Z normal)
                mesh.push_quad([x0, y0, 0.0], [x0, y1, 0.0], [x1, y1, 0.0], [x1, y0, 0.0]);
                // Top (+Z normal)
                mesh.push_quad([x0, y0, h], [x1, y0, h], [x1, y1, h], [x0, y1, h]);
            }
        }

        // X-constant vertical walls
        for ix in 0..=nx {
            let x = self.xs[ix];
            for iy in 0..ny {
                let y0 = self.ys[iy];
                let y1 = self.ys[iy + 1];
                let z_left = if ix == 0 {
                    0.0
                } else {
                    self.cells[iy * nx + (ix - 1)]
                };
                let z_right = if ix == nx {
                    0.0
                } else {
                    self.cells[iy * nx + ix]
                };
                if z_left > z_right + EPS {
                    // Normal +X: traverse +Y
                    emit_vertical_wall_z_sliced(mesh, [x, y0], [x, y1], z_right, z_left, &z_levels);
                } else if z_right > z_left + EPS {
                    // Normal -X: traverse -Y
                    emit_vertical_wall_z_sliced(mesh, [x, y1], [x, y0], z_left, z_right, &z_levels);
                }
            }
        }

        // Y-constant vertical walls
        for iy in 0..=ny {
            let y = self.ys[iy];
            for ix in 0..nx {
                let x0 = self.xs[ix];
                let x1 = self.xs[ix + 1];
                let z_bot = if iy == 0 {
                    0.0
                } else {
                    self.cells[(iy - 1) * nx + ix]
                };
                let z_top = if iy == ny {
                    0.0
                } else {
                    self.cells[iy * nx + ix]
                };
                if z_bot > z_top + EPS {
                    // Normal +Y: traverse -X
                    emit_vertical_wall_z_sliced(mesh, [x1, y], [x0, y], z_top, z_bot, &z_levels);
                } else if z_top > z_bot + EPS {
                    // Normal -Y: traverse +X
                    emit_vertical_wall_z_sliced(mesh, [x0, y], [x1, y], z_bot, z_top, &z_levels);
                }
            }
        }
    }
}

enum OuterBoundary {
    Rect { x0: f32, x1: f32, y0: f32, y1: f32 },
    Circle { radius: f32 },
}

/// Radial polar-grid solid for optical disc cavities & spring-flex rosette hubs.
struct PolarTraySolid {
    cx: f32,
    cy: f32,
    r_inner: f32,
    outer: OuterBoundary,
    thetas: Vec<f32>,      // sorted strictly increasing in [0, 2*PI)
    fixed_radii: Vec<f32>, // interior radii strictly between r_inner and outer boundary
    sector_heights: Vec<f32>, // (fixed_radii.len() + 1) * thetas.len()
}

impl PolarTraySolid {
    fn outer_radius_at(&self, theta: f32) -> f32 {
        match self.outer {
            OuterBoundary::Circle { radius } => radius,
            OuterBoundary::Rect { x0, x1, y0, y1 } => {
                let cos = theta.cos();
                let sin = theta.sin();
                let tx = if cos > 1e-6 {
                    (x1 - self.cx) / cos
                } else if cos < -1e-6 {
                    (x0 - self.cx) / cos
                } else {
                    f32::INFINITY
                };
                let ty = if sin > 1e-6 {
                    (y1 - self.cy) / sin
                } else if sin < -1e-6 {
                    (y0 - self.cy) / sin
                } else {
                    f32::INFINITY
                };
                tx.min(ty)
            }
        }
    }

    fn build_thetas(cx: f32, cy: f32, outer: &OuterBoundary, sectors: usize) -> Vec<f32> {
        let mut raw = Vec::with_capacity(sectors + 8);
        for i in 0..sectors {
            raw.push((i as f32 / sectors as f32) * 2.0 * PI);
        }
        if let OuterBoundary::Rect { x0, x1, y0, y1 } = *outer {
            for (px, py) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
                let mut a = (py - cy).atan2(px - cx);
                if a < 0.0 {
                    a += 2.0 * PI;
                }
                if a >= 2.0 * PI - 1e-5 {
                    a = 0.0;
                }
                raw.push(a);
            }
        }
        raw.sort_by(|a, b| a.total_cmp(b));
        let mut out: Vec<f32> = Vec::with_capacity(raw.len());
        for a in raw {
            if out.last().is_none_or(|prev| (a - *prev).abs() > 1e-3)
                && (2.0 * PI - a).abs() > 1e-3
            {
                out.push(a);
            }
        }
        out
    }

    fn vertex_xy(&self, ring_idx: usize, theta: f32) -> [f32; 2] {
        let r = if ring_idx == 0 {
            self.r_inner
        } else if ring_idx <= self.fixed_radii.len() {
            self.fixed_radii[ring_idx - 1]
        } else {
            self.outer_radius_at(theta)
        };
        [self.cx + r * theta.cos(), self.cy + r * theta.sin()]
    }

    fn emit(&self, mesh: &mut MeshBuilder) {
        let n_rings = self.fixed_radii.len() + 1;
        let n_sec = self.thetas.len();
        if n_rings == 0 || n_sec < 3 {
            return;
        }
        let z_levels = collect_z_levels_from_slice(&self.sector_heights);

        for s in 0..n_sec {
            let t0 = self.thetas[s];
            let t1 = self.thetas[(s + 1) % n_sec];
            for r in 0..n_rings {
                let h = self.sector_heights[r * n_sec + s];
                let p_in0 = self.vertex_xy(r, t0);
                let p_in1 = self.vertex_xy(r, t1);
                let p_out0 = self.vertex_xy(r + 1, t0);
                let p_out1 = self.vertex_xy(r + 1, t1);

                // Bottom (-Z)
                mesh.push_quad(
                    [p_in0[0], p_in0[1], 0.0],
                    [p_in1[0], p_in1[1], 0.0],
                    [p_out1[0], p_out1[1], 0.0],
                    [p_out0[0], p_out0[1], 0.0],
                );
                // Top (+Z)
                mesh.push_quad(
                    [p_in0[0], p_in0[1], h],
                    [p_out0[0], p_out0[1], h],
                    [p_out1[0], p_out1[1], h],
                    [p_in1[0], p_in1[1], h],
                );
            }
        }

        // Circumferential walls (constant ring index)
        for r in 0..=n_rings {
            for s in 0..n_sec {
                let t0 = self.thetas[s];
                let t1 = self.thetas[(s + 1) % n_sec];
                let p0 = self.vertex_xy(r, t0);
                let p1 = self.vertex_xy(r, t1);
                let z_in = if r == 0 {
                    0.0
                } else {
                    self.sector_heights[(r - 1) * n_sec + s]
                };
                let z_out = if r == n_rings {
                    0.0
                } else {
                    self.sector_heights[r * n_sec + s]
                };
                if z_in > z_out + EPS {
                    // Faces radially outward: p0 -> p1
                    emit_vertical_wall_z_sliced(mesh, p0, p1, z_out, z_in, &z_levels);
                } else if z_out > z_in + EPS {
                    // Faces radially inward: p1 -> p0
                    emit_vertical_wall_z_sliced(mesh, p1, p0, z_in, z_out, &z_levels);
                }
            }
        }

        // Radial walls (constant sector boundary theta_s)
        for s in 0..n_sec {
            let s_prev = (s + n_sec - 1) % n_sec;
            let theta = self.thetas[s];
            for r in 0..n_rings {
                let p_in = self.vertex_xy(r, theta);
                let p_out = self.vertex_xy(r + 1, theta);
                let z_prev = self.sector_heights[r * n_sec + s_prev];
                let z_next = self.sector_heights[r * n_sec + s];
                if z_prev > z_next + EPS {
                    // Faces +theta: p_out -> p_in
                    emit_vertical_wall_z_sliced(mesh, p_out, p_in, z_next, z_prev, &z_levels);
                } else if z_next > z_prev + EPS {
                    // Faces -theta: p_in -> p_out
                    emit_vertical_wall_z_sliced(mesh, p_in, p_out, z_prev, z_next, &z_levels);
                }
            }
        }
    }
}

fn build_optical_disc_polar_tray(
    cx: f32,
    cy: f32,
    outer: OuterBoundary,
    floor_z: f32,
    deck_z: f32,
    top_wall_z: f32,
    include_well: bool,
) -> PolarTraySolid {
    let mh = media_holder_spec();
    let r_inner = mh.hub_inner_bore_mm * 0.5; // 3.0 mm
    let r_hub = mh.hub_rosette_diameter_mm * 0.5; // 7.35 mm
    let r_groove = r_hub + 2.15; // 9.5 mm
    let max_half_extent = match outer {
        OuterBoundary::Circle { radius } => radius,
        OuterBoundary::Rect { x0, x1, y0, y1 } => {
            (x1 - cx).min(cx - x0).min(y1 - cy).min(cy - y0)
        }
    };
    let r_well = (mh.disc_cavity_diameter_mm * 0.5).min(max_half_extent - 1.7);
    let has_notch_ring = include_well && max_half_extent >= r_well + 5.0;
    let r_notch = r_well + 3.0;

    let thetas = PolarTraySolid::build_thetas(cx, cy, &outer, 72);
    let n_sec = thetas.len();
    let fixed_radii = if has_notch_ring {
        vec![r_hub, r_groove, r_well, r_notch]
    } else if include_well {
        vec![r_hub, r_groove, r_well]
    } else {
        vec![r_hub, r_groove]
    };
    let n_rings = fixed_radii.len() + 1;
    let mut sector_heights = vec![deck_z; n_rings * n_sec];

    let hub_z = (floor_z + mh.hub_height_mm).max(top_wall_z);

    for (s, &th) in thetas.iter().enumerate() {
        let th_next = thetas[(s + 1) % n_sec];
        let mut mid = 0.5 * (th + th_next);
        if th_next < th {
            mid = th + 0.5 * ((th_next + 2.0 * PI) - th);
            if mid >= 2.0 * PI {
                mid -= 2.0 * PI;
            }
        }

        // 6 radial spring-flex slits in the 14.7 mm rosette (every 60 deg)
        let mod60 = (mid * 180.0 / PI) % 60.0;
        let is_slit = !(8.0..=52.0).contains(&mod60);

        // Ring 0 (r_inner..r_hub): rosette petals or flex slits
        sector_heights[s] = if is_slit { floor_z } else { hub_z };
        // Ring 1 (r_hub..r_groove): clearance trench around rosette
        sector_heights[n_sec + s] = floor_z;

        if include_well {
            let deg = mid * 180.0 / PI;
            let is_thumb_notch =
                !((22.0..=158.0).contains(&deg) || (202.0..=338.0).contains(&deg));
            // Ring 2 (r_groove..r_well): recessed disc well
            sector_heights[2 * n_sec + s] = floor_z;
            if has_notch_ring {
                // Ring 3 (r_well..r_notch): left & right finger-lift thumb notches
                sector_heights[3 * n_sec + s] = if is_thumb_notch {
                    floor_z
                } else {
                    top_wall_z
                };
                // Ring 4 (r_notch..outer): outer tray rim / case perimeter wall
                sector_heights[4 * n_sec + s] = top_wall_z;
            } else {
                // Compact height (e.g. 125 mm CD jewel): dip thumb-scoop sectors slightly while keeping wall
                sector_heights[3 * n_sec + s] = if is_thumb_notch {
                    (top_wall_z - 1.2).max(floor_z)
                } else {
                    top_wall_z
                };
            }
        } else {
            // Mode A hub adapter flange
            sector_heights[2 * n_sec + s] = floor_z;
        }
    }

    PolarTraySolid {
        cx,
        cy,
        r_inner,
        outer,
        thetas,
        fixed_radii,
        sector_heights,
    }
}

fn push_media_holder_regions(
    design: &BoxArtDesign,
    cx: f32,
    cy: f32,
    floor_z: f32,
    deck_z: f32,
    regions: &mut Vec<([f32; 4], f32)>,
) {
    let mh = media_holder_spec();
    match design.media_holder {
        MediaHolderKind::MicroSd => {
            let slot_w = mh.micro_sd_pocket_w_mm;
            let slot_h = mh.micro_sd_pocket_h_mm;
            let pocket_z = (deck_z - mh.micro_sd_pocket_d_mm).max(floor_z);
            let notch_z = floor_z;

            let offsets: Vec<f32> = if design.micro_sd_backup_slot {
                vec![-9.5, 9.5]
            } else {
                vec![0.0]
            };
            for dx in offsets {
                let sx = cx + dx;
                regions.push((
                    [
                        sx - slot_w * 0.5,
                        sx + slot_w * 0.5,
                        cy - slot_h * 0.5,
                        cy + slot_h * 0.5,
                    ],
                    pocket_z,
                ));
                // Finger-lift thumb scoop at bottom of slot
                regions.push((
                    [
                        sx - mh.micro_sd_notch_w_mm * 0.5,
                        sx + mh.micro_sd_notch_w_mm * 0.5,
                        cy - slot_h * 0.5 - mh.micro_sd_notch_h_mm,
                        cy - slot_h * 0.5 + 1.5,
                    ],
                    notch_z,
                ));
            }
        }
        MediaHolderKind::FullSd => {
            let slot_w = mh.full_sd_pocket_w_mm;
            let slot_h = mh.full_sd_pocket_h_mm;
            let pocket_z = (deck_z - mh.full_sd_pocket_d_mm).max(floor_z);
            // Main SD card pocket (24.6 x 32.6 mm)
            regions.push((
                [
                    cx - slot_w * 0.5,
                    cx + slot_w * 0.5,
                    cy - slot_h * 0.5,
                    cy + slot_h * 0.5,
                ],
                pocket_z,
            ));
            // Stepped top-right orientation chamfer guide (3.5 x 3.5 mm raised key)
            regions.push((
                [
                    cx + slot_w * 0.5 - mh.full_sd_chamfer_mm,
                    cx + slot_w * 0.5,
                    cy + slot_h * 0.5 - mh.full_sd_chamfer_mm,
                    cy + slot_h * 0.5,
                ],
                deck_z,
            ));
            // Finger-pull cutout at bottom
            regions.push((
                [
                    cx - mh.full_sd_notch_w_mm * 0.5,
                    cx + mh.full_sd_notch_w_mm * 0.5,
                    cy - slot_h * 0.5 - mh.full_sd_notch_h_mm,
                    cy - slot_h * 0.5 + 2.0,
                ],
                floor_z,
            ));
        }
        MediaHolderKind::ModularUsb => {
            let usb = design.usb_cradle.clamped();
            let (sock_w, sock_t, sock_d) = match usb.connector {
                UsbConnectorKind::UsbA => (
                    mh.usb_a_socket_w_mm,
                    mh.usb_a_socket_t_mm,
                    mh.usb_a_socket_d_mm,
                ),
                UsbConnectorKind::UsbC => (
                    mh.usb_c_socket_w_mm,
                    mh.usb_c_socket_t_mm,
                    mh.usb_c_socket_d_mm,
                ),
            };
            let body_w = usb.body_width_mm + mh.usb_clearance_mm;
            let body_l = usb.body_length_mm + mh.usb_clearance_mm;
            let total_h = sock_d + body_l;
            let body_y0 = cy - total_h * 0.5;
            let body_y1 = body_y0 + body_l;
            let dock_y1 = body_y1 + sock_d;

            let body_pocket_z = (deck_z - (usb.body_thickness_mm * 0.65).max(2.6)).max(floor_z);
            let sock_pocket_z = (deck_z - (sock_t * 0.85).max(2.6)).max(floor_z);

            // Body cradle pocket
            regions.push((
                [cx - body_w * 0.5, cx + body_w * 0.5, body_y0, body_y1],
                body_pocket_z,
            ));
            // Compliant spring-grip side ribs pinching the drive body gently
            let rib_h = (body_l * 0.22).clamp(6.0, 12.0);
            let rib_y0 = body_y0 + (body_l - rib_h) * 0.5;
            let rib_y1 = rib_y0 + rib_h;
            let rib_w = mh.usb_rib_protrusion_mm;
            let rib_z = (body_pocket_z + 1.8).min(deck_z);
            regions.push((
                [cx - body_w * 0.5, cx - body_w * 0.5 + rib_w, rib_y0, rib_y1],
                rib_z,
            ));
            regions.push((
                [cx + body_w * 0.5 - rib_w, cx + body_w * 0.5, rib_y0, rib_y1],
                rib_z,
            ));

            // Connector dock socket at top
            regions.push((
                [cx - sock_w * 0.5, cx + sock_w * 0.5, body_y1 - 0.5, dock_y1],
                sock_pocket_z,
            ));

            // Bottom finger-lift cutout
            regions.push((
                [cx - 6.0, cx + 6.0, body_y0 - 7.5, body_y0 + 1.5],
                floor_z,
            ));
        }
        MediaHolderKind::OpticalDisc => {}
    }
}

fn build_snap_in_adapter(design: &BoxArtDesign) -> MeshBuilder {
    let mut mesh = MeshBuilder::default();
    let mh = media_holder_spec();
    let floor_z = mh.adapter_floor_mm; // 1.8 mm

    match design.media_holder {
        MediaHolderKind::OpticalDisc => {
            let solid = build_optical_disc_polar_tray(
                0.0,
                0.0,
                OuterBoundary::Circle { radius: 22.0 },
                floor_z,
                floor_z,
                floor_z,
                false,
            );
            solid.emit(&mut mesh);
        }
        MediaHolderKind::MicroSd => {
            let w = 52.0;
            let h = 62.0;
            let deck_z = floor_z + 2.8;
            let mut regions = Vec::new();
            // Snap-fit 15 mm hub alignment collar recess on lower half
            regions.push(([-7.5, 7.5, -24.0, -9.0], floor_z));
            push_media_holder_regions(design, 0.0, 9.0, floor_z, deck_z, &mut regions);
            let grid = HeightGridSolid::from_rects(-w * 0.5, w * 0.5, -h * 0.5, h * 0.5, deck_z, &regions);
            grid.emit(&mut mesh);
        }
        MediaHolderKind::FullSd => {
            let w = 58.0;
            let h = 68.0;
            let deck_z = floor_z + 3.6;
            let mut regions = Vec::new();
            regions.push(([-7.5, 7.5, -28.0, -16.0], floor_z));
            push_media_holder_regions(design, 0.0, 8.0, floor_z, deck_z, &mut regions);
            let grid = HeightGridSolid::from_rects(-w * 0.5, w * 0.5, -h * 0.5, h * 0.5, deck_z, &regions);
            grid.emit(&mut mesh);
        }
        MediaHolderKind::ModularUsb => {
            let usb = design.usb_cradle.clamped();
            let sock_d = match usb.connector {
                UsbConnectorKind::UsbA => mh.usb_a_socket_d_mm,
                UsbConnectorKind::UsbC => mh.usb_c_socket_d_mm,
            };
            let w = (usb.body_width_mm + 14.0).clamp(42.0, 96.0);
            let h = (usb.body_length_mm + sock_d + 22.0).clamp(64.0, 114.0);
            let deck_z = (floor_z + (usb.body_thickness_mm * 0.65).max(3.0)).min(14.0);
            let mut regions = Vec::new();
            push_media_holder_regions(design, 0.0, 2.0, floor_z, deck_z, &mut regions);
            let grid = HeightGridSolid::from_rects(-w * 0.5, w * 0.5, -h * 0.5, h * 0.5, deck_z, &regions);
            grid.emit(&mut mesh);
        }
    }

    mesh
}

fn build_full_printable_case(design: &BoxArtDesign, spec: PhysicalCaseSpec) -> MeshBuilder {
    let mut mesh = MeshBuilder::default();
    let mh = media_holder_spec();
    let w = spec.outer_width_mm;
    let h = spec.outer_height_mm;
    let wall = spec.wall_thickness_mm.max(mh.min_wall_mm);
    let floor_z = wall;

    // 1. Back Tray Half (X in [0, w], Y in [0, h], Z in [0, back_depth_mm])
    let tray_cx = w * 0.5;
    let tray_cy = h * 0.5;
    if design.media_holder == MediaHolderKind::OpticalDisc {
        let solid = build_optical_disc_polar_tray(
            tray_cx,
            tray_cy,
            OuterBoundary::Rect {
                x0: 0.0,
                x1: w,
                y0: 0.0,
                y1: h,
            },
            floor_z,
            spec.back_depth_mm - 1.4,
            spec.back_depth_mm,
            true,
        );
        solid.emit(&mut mesh);
    } else {
        let deck_z = match design.media_holder {
            MediaHolderKind::ModularUsb => {
                let usb = design.usb_cradle.clamped();
                (floor_z + usb.body_thickness_mm * 0.65).clamp(spec.back_depth_mm - 1.0, 12.5)
            }
            _ => (spec.back_depth_mm - 1.0).max(floor_z + 2.8),
        };
        let outer_wall_z = deck_z.max(spec.back_depth_mm);

        let mut regions = Vec::new();
        // Interior tray plateau
        regions.push(([wall, w - wall, wall, h - wall], deck_z));
        // Media holder pockets inside interior plateau
        push_media_holder_regions(design, tray_cx, tray_cy, floor_z, deck_z, &mut regions);
        // Right-edge thumb opening indent
        regions.push((
            [w - wall, w, h * 0.5 - 12.0, h * 0.5 + 12.0],
            floor_z,
        ));
        let back_grid = HeightGridSolid::from_rects(0.0, w, 0.0, h, outer_wall_z, &regions);
        back_grid.emit(&mut mesh);
    }

    // 2. Front Lid Half laid flat next to Back Tray (X in [w + gap, 2*w + gap])
    let lid_x0 = w + spec.flat_hinge_gap_mm;
    let lid_x1 = lid_x0 + w;
    let lid_wall_z = spec.front_depth_mm;
    let mut lid_regions = Vec::new();
    // Recessed interior face (leaves >= wall_thickness_mm perimeter rim)
    lid_regions.push(([lid_x0 + wall, lid_x1 - wall, wall, h - wall], floor_z));
    // Two interior manual retention clips
    for clip_y in [h * 0.25, h * 0.75] {
        lid_regions.push((
            [lid_x1 - wall - 14.0, lid_x1 - wall, clip_y - 3.0, clip_y + 3.0],
            lid_wall_z * 0.85,
        ));
    }
    let lid_grid = HeightGridSolid::from_rects(lid_x0, lid_x1, 0.0, h, lid_wall_z, &lid_regions);
    lid_grid.emit(&mut mesh);

    mesh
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
        let archive = super::case_3mf::serialize_3mf(&case.parts)?;
        let stem = output_stl_path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| {
                ColdShelfError::InvalidPath("STL output path must have a valid filename".to_owned())
            })?;
        let lid_path = output_stl_path.with_file_name(format!("{stem}_lid.stl"));
        let archive_path = output_stl_path.with_extension("3mf");
        if archive_path == output_stl_path
            || archive_path == lid_path
            || output_stl_path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("3mf"))
        {
            return Err(ColdShelfError::InvalidPath(
                "STL and 3MF output paths must be different".to_owned(),
            ));
        }
        let paths: Vec<_> = case.parts.iter().map(|part| match part.name.as_str() {
            "body" => output_stl_path.to_path_buf(),
            "lid" => lid_path.clone(),
            name => output_stl_path.with_file_name(format!("{stem}_{name}.stl")),
        }).collect();
        let mut first_mesh = None;
        let mut bytes_written = 0;
        for (part, path) in case.parts.iter().zip(&paths) {
            let mut mesh = MeshBuilder::default();
            for triangle in &part.triangles {
                mesh.push_tri(
                    part.vertices_mm[triangle[0] as usize],
                    part.vertices_mm[triangle[1] as usize],
                    part.vertices_mm[triangle[2] as usize],
                );
            }
            if mesh.triangles.len() != part.triangles.len() {
                return Err(ColdShelfError::InvalidPath(format!(
                    "Invalid triangle in printable {} mesh",
                    part.name
                )));
            }
            let part_bytes = write_binary_stl(path, &format!("ColdShelf {}", part.name), &mesh)?;
            if first_mesh.is_none() {
                bytes_written = part_bytes;
                first_mesh = Some(mesh);
            }
        }
        fs::write(&archive_path, &archive)?;
        let mesh = first_mesh
            .ok_or_else(|| ColdShelfError::InvalidPath("No printable case parts".to_owned()))?;
        let (bbox_width_mm, bbox_depth_mm, bbox_height_mm, min_z_mm) = mesh.bounds();
        return Ok(StlExportResult {
            output_stl_path: output_stl_path.to_path_buf(),
            output_stl_paths: paths,
            output_3mf_path: Some(archive_path),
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
    let mesh = match mode {
        StlExportMode::SnapInAdapter => build_snap_in_adapter(design),
        StlExportMode::FullPrintableCase => {
            let spec = physical_case_spec(design.template).ok_or_else(|| {
                ColdShelfError::InvalidPath(format!(
                    "Full printable case STL requires a physical case template (Bluray, DVD, or CD Jewel), got {:?}",
                    design.template
                ))
            })?;
            build_full_printable_case(design, spec)
        }
    };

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
        output_3mf_path: None,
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
mod tests {
    use super::*;
    use crate::model::StoreKind;
    use crate::print_studio::model::{
        BoxArtTemplate, FrontCoverStyle, ImageSlotTransform, PaletteMode, SpineAlignment,
        UsbCradleSpec,
    };
    use crate::print_studio::palette::preset_palette;
    use std::collections::HashMap;
    use tempfile::tempdir;

    fn sample_design(template: BoxArtTemplate, holder: MediaHolderKind) -> BoxArtDesign {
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

    fn assert_binary_stl_valid_and_watertight(path: &Path) {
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

    #[test]
    fn binary_stl_is_watertight_and_exact_millimeter_scale_across_all_modes_and_holders() {
        let dir = tempdir().unwrap();

        let cases = [
            (BoxArtTemplate::BlurayCase, 135.0_f32, 171.0_f32, 7.0_f32),
            (BoxArtTemplate::DvdCase, 135.0_f32, 190.0_f32, 7.0_f32),
            (BoxArtTemplate::CdJewel, 142.0_f32, 125.0_f32, 6.4_f32),
        ];
        let holders = [
            MediaHolderKind::OpticalDisc,
            MediaHolderKind::MicroSd,
            MediaHolderKind::FullSd,
            MediaHolderKind::ModularUsb,
        ];

        for (tpl, exp_w, exp_h, exp_d) in cases {
            for holder in holders {
                // Mode A: Snap-In Adapter
                let mut d_a = sample_design(tpl, holder);
                if holder == MediaHolderKind::ModularUsb {
                    d_a.usb_cradle = UsbCradleSpec {
                        connector: UsbConnectorKind::UsbC,
                        body_width_mm: 24.0,
                        body_thickness_mm: 10.0,
                        body_length_mm: 60.0,
                    };
                }
                let out_a = dir.path().join(format!("{tpl:?}_{holder:?}_adapter.stl"));
                let res_a = export_case_stl(&d_a, StlExportMode::SnapInAdapter, &out_a).unwrap();
                assert!((res_a.min_z_mm).abs() < 0.001);
                assert_binary_stl_valid_and_watertight(&out_a);
                if holder == MediaHolderKind::ModularUsb {
                    assert!(res_a.bbox_width_mm >= 24.0 + 14.0 - 0.1);
                    assert!(res_a.bbox_depth_mm >= 60.0 + 7.5 + 14.0);
                }

                if holder == MediaHolderKind::MicroSd && tpl == BoxArtTemplate::BlurayCase {
                    let mut d_dual = d_a.clone();
                    d_dual.micro_sd_backup_slot = true;
                    let out_dual = dir.path().join("BlurayCase_MicroSd_dual_adapter.stl");
                    export_case_stl(&d_dual, StlExportMode::SnapInAdapter, &out_dual).unwrap();
                    assert_binary_stl_valid_and_watertight(&out_dual);
                }

                // Mode B: Full Printable Case
                let out_b = dir.path().join(format!("{tpl:?}_{holder:?}_full.stl"));
                let res_b =
                    export_case_stl(&d_a, StlExportMode::FullPrintableCase, &out_b).unwrap();
                assert!((res_b.min_z_mm).abs() < 0.001);
                assert!(res_b.bbox_width_mm >= exp_w && res_b.bbox_width_mm < 220.0);
                assert!((res_b.bbox_depth_mm - exp_h).abs() < 0.05);
                assert!(res_b.bbox_height_mm >= exp_d - 0.05);
                for path in &res_b.output_stl_paths {
                    assert_binary_stl_valid_and_watertight(path);
                }
                assert!(res_b.output_3mf_path.as_ref().unwrap().exists());
            }
        }
    }

    #[test]
    fn printable_case_parts_are_connected_and_fit_print_volume() {
        use crate::print_studio::case_geometry::build_printable_case;
        for template in [
            BoxArtTemplate::BlurayCase,
            BoxArtTemplate::DvdCase,
            BoxArtTemplate::CdJewel,
        ] {
            for holder in [
                MediaHolderKind::OpticalDisc,
                MediaHolderKind::MicroSd,
                MediaHolderKind::FullSd,
                MediaHolderKind::ModularUsb,
            ] {
                let mut design = sample_design(template, holder);
                design.micro_sd_backup_slot = true;
                design.usb_cradle.body_thickness_mm = 15.0;
                let model = build_printable_case(&design).unwrap();
                assert_eq!(model.parts.len(), if template == BoxArtTemplate::CdJewel { 3 } else { 2 });
                let to_solid = |part: &crate::print_studio::case_geometry::PrintableCasePart| {
                    let vertices: Vec<f32> = part.vertices_mm.iter().flatten().copied().collect();
                    let triangles: Vec<u32> = part.triangles.iter().flatten().copied().collect();
                    manifold_csg::Manifold::from_mesh_f32(&vertices, 3, &triangles).unwrap()
                };
                let base = to_solid(&model.parts[0]);
                let spec = physical_case_spec(template).unwrap();
                let lid = to_solid(&model.parts[1]).rotate(0.0, 180.0, 0.0).translate(
                    spec.outer_width_mm as f64,
                    0.0,
                    model.outer_depth_mm as f64,
                );
                let tray = if template == BoxArtTemplate::CdJewel {
                    let part = &model.parts[2];
                    let t = part.assembly_transform;
                    let tray = to_solid(part).translate(t[12] as f64, t[13] as f64, t[14] as f64);
                    assert!(base.intersection(&tray).volume() < 0.01);
                    assert!(lid.intersection(&tray).volume() < 0.01);
                    Some(tray)
                } else { None };
                let collision = base.intersection(&lid).volume();
                assert!(
                    collision < 0.01,
                    "{template:?} {holder:?} closed collision: {collision} mm3"
                );
                let latch_regions: Vec<_> = [0.3, 0.7]
                    .into_iter()
                    .map(|fraction| {
                        manifold_csg::Manifold::cube(2.5, 5.0, 5.5, false).translate(
                            spec.outer_width_mm as f64 - 2.5,
                            spec.outer_height_mm as f64 * fraction - 2.5,
                            model.outer_depth_mm as f64 - spec.front_depth_mm as f64 - 4.5,
                        )
                    })
                    .collect();
                let latches = manifold_csg::Manifold::batch_union(&latch_regions);
                for step in 1..=120 {
                    let angle = f64::from(step);
                    let origin = model.hinge_origin_mm;
                    let moving_lid = lid
                        .translate(-(origin[0] as f64), 0.0, -(origin[2] as f64))
                        .rotate(0.0, -angle, 0.0)
                        .translate(origin[0] as f64, 0.0, origin[2] as f64);
                    let overlap = base.intersection(&moving_lid);
                    let collision = overlap.difference(&latches).volume();
                    assert!(
                        collision < 0.05,
                        "{template:?} {holder:?} collision outside latch at {angle} degrees: {collision} mm3, {:?}",
                        overlap.bounding_box()
                    );
                    assert!(
                        overlap.volume() < 1.0,
                        "{template:?} {holder:?} excessive latch interference at {angle} degrees"
                    );
                    if let Some(tray) = &tray {
                        assert!(tray.intersection(&moving_lid).volume() < 0.05,
                            "{template:?} {holder:?} tray/lid collision at {angle} degrees");
                    }
                }
                if holder == MediaHolderKind::ModularUsb {
                    assert!(model.outer_depth_mm > 15.0);
                }

                for part in model.parts {
                    assert!(!part.vertices_mm.is_empty());
                    assert!(!part.triangles.is_empty());
                }
            }
        }
    }

    #[test]
    fn cd_lid_retains_a_thin_standard_booklet() {
        let design = sample_design(BoxArtTemplate::CdJewel, MediaHolderKind::OpticalDisc);
        let model = crate::print_studio::case_geometry::build_printable_case(&design).unwrap();
        let lid = &model.parts[1];
        let vertices: Vec<f32> = lid.vertices_mm.iter().flatten().copied().collect();
        let triangles: Vec<u32> = lid.triangles.iter().flatten().copied().collect();
        let case_width = physical_case_spec(design.template).unwrap().outer_width_mm as f64;
        let lid = manifold_csg::Manifold::from_mesh_f32(&vertices, 3, &triangles)
            .unwrap()
            .rotate(0.0, 180.0, 0.0)
            .translate(case_width, 0.0, model.outer_depth_mm as f64);
        let booklet = manifold_csg::Manifold::cube(120.0, 120.0, 0.8, false).translate(
            (case_width - 120.0) / 2.0,
            (125.0 - 120.0) / 2.0,
            model.outer_depth_mm as f64 - 1.8 - 0.8,
        );
        assert!(lid.intersection(&booklet).volume() < 0.01);
        assert!(lid.intersection(&booklet.translate(0.0, 0.0, -0.3)).volume() > 0.5);
    }

    #[test]
    fn cd_rear_tray_card_and_folded_spines_fit_under_tray() {
        let design = sample_design(BoxArtTemplate::CdJewel, MediaHolderKind::OpticalDisc);
        let model = crate::print_studio::case_geometry::build_printable_case(&design).unwrap();
        let solid = |index: usize| {
            let p = &model.parts[index];
            let vertices: Vec<f32> = p.vertices_mm.iter().flatten().copied().collect();
            let triangles: Vec<u32> = p.triangles.iter().flatten().copied().collect();
            manifold_csg::Manifold::from_mesh_f32(&vertices, 3, &triangles).unwrap()
        };
        let body = solid(0);
        let lid = solid(1).rotate(0.0, 180.0, 0.0).translate(142.0, 0.0, model.outer_depth_mm as f64);
        let t = model.parts[2].assembly_transform;
        let tray = solid(2).translate(t[12] as f64, t[13] as f64, t[14] as f64);
        assert!(body.intersection(&tray.translate(0.0, 0.0, 0.2)).volume() > 0.1);
        let layout = crate::print_studio::physical_specs::cd_jewel_layout_spec();
        let spine = physical_case_spec(design.template).unwrap().spine_width_mm as f64;
        let width = layout.tray_width_mm as f64 - 2.0 * spine;
        let length = layout.tray_height_mm as f64;
        let x = (142.0 - width) / 2.0;
        let y = (125.0 - length) / 2.0;
        let sheet = manifold_csg::Manifold::cube(width, length, 0.2, false).translate(x, y, 1.8);
        let left = manifold_csg::Manifold::cube(0.2, length, spine, false).translate(x - 0.2, y, 1.8);
        let right = manifold_csg::Manifold::cube(0.2, length, spine, false).translate(x + width, y, 1.8);
        for paper in [sheet, left, right] {
            assert!(body.intersection(&paper).volume() < 0.01);
            assert!(lid.intersection(&paper).volume() < 0.01);
            assert!(tray.intersection(&paper).volume() < 0.01);
        }
    }

    #[test]
    fn case_3mf_preserves_parts_and_stl_triangles() {
        let design = sample_design(BoxArtTemplate::DvdCase, MediaHolderKind::OpticalDisc);
        let dir = tempdir().unwrap();
        let result = export_case_stl(
            &design,
            StlExportMode::FullPrintableCase,
            &dir.path().join("case.stl"),
        )
        .unwrap();
        let archive = std::fs::read(result.output_3mf_path.unwrap()).unwrap();
        let model = lib3mf::Model::from_reader(std::io::Cursor::new(archive)).unwrap();
        assert_eq!(model.unit, "millimeter");
        assert_eq!(model.resources.objects.len(), 2);
        assert_eq!(model.build.items.len(), 2);
        for (index, object) in model.resources.objects.iter().enumerate() {
            assert_eq!(object.name.as_deref(), Some(["body", "lid"][index]));
            assert_eq!(model.build.items[index].objectid, object.id);
            let mesh = object.mesh.as_ref().unwrap();
            let stl = std::fs::read(&result.output_stl_paths[index]).unwrap();
            assert_eq!(
                mesh.triangles.len(),
                u32::from_le_bytes(stl[80..84].try_into().unwrap()) as usize
            );
            for (i, triangle) in mesh.triangles.iter().enumerate() {
                for (j, vertex) in [triangle.v1, triangle.v2, triangle.v3].iter().enumerate() {
                    let point = &mesh.vertices[*vertex];
                    for (axis, coordinate) in [point.x, point.y, point.z].iter().enumerate() {
                        let offset = 84 + 50 * i + 12 + 12 * j + 4 * axis;
                        let stl_value =
                            f32::from_le_bytes(stl[offset..offset + 4].try_into().unwrap());
                        assert!((stl_value as f64 - coordinate).abs() < 0.0001);
                    }
                }
            }
        }
    }

    #[test]
    fn cd_3mf_includes_the_separate_tray() {
        let design = sample_design(BoxArtTemplate::CdJewel, MediaHolderKind::OpticalDisc);
        let dir = tempdir().unwrap();
        let result = export_case_stl(&design, StlExportMode::FullPrintableCase, &dir.path().join("case.stl")).unwrap();
        assert_eq!(result.output_stl_paths.len(), 3);
        assert!(result.output_stl_paths[2].ends_with("case_tray.stl"));
        let model = lib3mf::Model::from_reader(std::io::Cursor::new(fs::read(result.output_3mf_path.unwrap()).unwrap())).unwrap();
        assert_eq!(model.build.items.len(), 3);
        assert_eq!(model.resources.objects.iter().map(|o| o.name.as_deref().unwrap()).collect::<Vec<_>>(), ["body", "lid", "tray"]);
    }

    #[test]
    fn case_export_rejects_stl_path_that_aliases_3mf() {
        let design = sample_design(BoxArtTemplate::DvdCase, MediaHolderKind::OpticalDisc);
        let dir = tempdir().unwrap();
        let path = dir.path().join("case.3MF");
        assert!(export_case_stl(&design, StlExportMode::FullPrintableCase, &path).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn case_media_volumes_fit_at_supported_usb_extremes() {
        use crate::print_studio::case_geometry::build_printable_case;
        use manifold_csg::Manifold;
        for template in [
            BoxArtTemplate::BlurayCase,
            BoxArtTemplate::DvdCase,
            BoxArtTemplate::CdJewel,
        ] {
            let spec = physical_case_spec(template).unwrap();
            let (cx, cy) = (
                spec.outer_width_mm as f64 / 2.0,
                spec.outer_height_mm as f64 / 2.0,
            );
            for holder in [
                MediaHolderKind::OpticalDisc,
                MediaHolderKind::MicroSd,
                MediaHolderKind::FullSd,
                MediaHolderKind::ModularUsb,
            ] {
                for usb_thickness in [4.0, 15.0] {
                    for connector in [UsbConnectorKind::UsbA, UsbConnectorKind::UsbC] {
                        let mut design = sample_design(template, holder);
                        design.micro_sd_backup_slot = true;
                        design.usb_cradle = UsbCradleSpec {
                            connector,
                            body_width_mm: 30.0,
                            body_length_mm: 75.0,
                            body_thickness_mm: usb_thickness,
                        };
                        let case = build_printable_case(&design).unwrap();
                        let solid = |index: usize| {
                            let p = &case.parts[index];
                            Manifold::from_mesh_f32(
                                &p.vertices_mm.iter().flatten().copied().collect::<Vec<_>>(),
                                3,
                                &p.triangles.iter().flatten().copied().collect::<Vec<_>>(),
                            )
                            .unwrap()
                        };
                        let body = solid(0);
                        let lid = solid(1).rotate(0.0, 180.0, 0.0).translate(
                            spec.outer_width_mm as f64,
                            0.0,
                            case.outer_depth_mm as f64,
                        );
                        let tray = if template == BoxArtTemplate::CdJewel {
                            let t = case.parts[2].assembly_transform;
                            Some(solid(2).translate(t[12] as f64, t[13] as f64, t[14] as f64))
                        } else { None };
                        let floor = if tray.is_some() { 3.4 } else { 1.8 };
                        let media: Vec<Manifold> = match holder {
                            MediaHolderKind::OpticalDisc => {
                                vec![Manifold::cylinder(1.2, 60.0, 60.0, 96, false)
                                    .difference(
                                        &Manifold::cylinder(1.4, 7.5, 7.5, 96, false)
                                            .translate(0.0, 0.0, -0.1),
                                    )
                                    .translate(cx, cy, floor + 0.6)]
                            }
                            MediaHolderKind::MicroSd => [-9.5, 9.5]
                                .iter()
                                .map(|dx| {
                                    Manifold::cube(11.0, 15.0, 1.0, false).translate(
                                        cx + dx - 5.5,
                                        cy - 7.5,
                                        floor,
                                    )
                                })
                                .collect(),
                            MediaHolderKind::FullSd => vec![Manifold::cube(24.0, 32.0, 2.1, false)
                                .translate(cx - 12.0, cy - 16.0, floor)],
                            MediaHolderKind::ModularUsb => {
                                let (cw, ct, cl) = match connector {
                                    UsbConnectorKind::UsbA => (12.0, 4.5, 12.0),
                                    UsbConnectorKind::UsbC => (8.4, 2.6, 7.5),
                                };
                                let thickness = usb_thickness as f64;
                                let lift = ((ct - thickness) / 2.0_f64).max(0.0);
                                vec![
                                    Manifold::cube(30.0, 75.0, thickness, false).translate(
                                        cx - 15.0,
                                        cy - 37.5,
                                        floor + lift,
                                    ),
                                    Manifold::cube(cw, cl, ct, false).translate(
                                        cx - cw / 2.0,
                                        cy - 37.5 - cl,
                                        floor + lift + (thickness - ct) / 2.0,
                                    ),
                                ]
                            }
                        };
                        for item in media {
                            let body_overlap = body.intersection(&item).volume();
                            let lid_overlap = lid.intersection(&item).volume();
                            let tray_overlap = tray.as_ref().map_or(0.0, |tray| tray.intersection(&item).volume());
                            assert!(body_overlap < 0.01 && lid_overlap < 0.01 && tray_overlap < 0.01, "{template:?} {holder:?} {connector:?} {usb_thickness}: body={body_overlap}, lid={lid_overlap}, tray={tray_overlap}");
                        }
                    }
                }
            }
        }
    }
}
