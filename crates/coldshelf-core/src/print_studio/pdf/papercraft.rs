//! True 3-panel tri-fold envelope/sleeve papercraft vector PDF renderer.
//!
//! Panel widths obey `inner (W - 2.0 mm) < base (W) < outer (W + 1.5 mm)` so the
//! envelope folds flat without buckling or overhang, with top/bottom tapered glue/tuck
//! flaps and an interlocking right-edge tuck tab.

use super::fonts::{draw_text_centered, wrap_text};
use super::panels::{draw_back_panel, draw_front_panel};
use super::primitives::{
    draw_line, draw_polygon_fill, draw_polygon_stroke, draw_rect_fill, draw_rect_stroke,
};
use super::{fold_guide, trim_border, RectMm, RenderCtx, StrokeSpec, PT_PER_MM};
use crate::print_studio::model::{MediaHolderKind, UsbConnectorKind};
use crate::print_studio::physical_specs::{media_holder_spec, tri_fold_envelope_spec};
use krilla::surface::Surface;

pub(crate) fn render_papercraft_insert_pdf(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>) {
    let tri = tri_fold_envelope_spec();
    let mh = media_holder_spec();

    let x0 = ctx.geom.origin_x_mm;
    let y0 = ctx.geom.origin_y_mm;
    let b = ctx.geom.bleed_mm;

    let inner_w = tri.inner_width_mm; // 76.0 mm (Left Inner Back Panel)
    let base_w = tri.base_width_mm;   // 78.0 mm (Center Base Media Pocket)
    let outer_w = tri.outer_width_mm; // 79.5 mm (Right Outer Front Cover)
    let tab_w = tri.tuck_tab_width_mm;
    let tab_h = tri.tuck_tab_height_mm;

    let top_h = tri.top_flap_height_mm;
    let body_h = tri.body_height_mm;
    let bot_h = tri.bottom_flap_height_mm;
    let taper = tri.flap_taper_mm;

    let body_y = y0 + top_h;
    let center_x = x0 + inner_w;
    let outer_x = center_x + base_w;
    let tab_x = outer_x + outer_w;
    let center_mid = center_x + base_w * 0.5;

    // Bleed backing over full sheet bounds
    draw_rect_fill(
        surface,
        RectMm {
            x: x0 - b,
            y: y0 - b,
            w: ctx.geom.trim_width_mm + b * 2.0,
            h: ctx.geom.trim_height_mm + b * 2.0,
        },
        ctx.pal.surface,
        0.14,
    );

    // 1. Left Inner Tuck Panel (Back Cover)
    draw_back_panel(
        surface,
        ctx,
        RectMm {
            x: x0,
            y: body_y,
            w: inner_w,
            h: body_h,
        },
    );

    // 2. Center Base Panel (Media Holder Pocket)
    draw_rect_fill(
        surface,
        RectMm {
            x: center_x,
            y: body_y,
            w: base_w,
            h: body_h,
        },
        ctx.pal.surface_alt,
        1.0,
    );

    // Top & Bottom tapered envelope flaps attached to Center Base
    let top_flap_pts = [
        (center_x, body_y),
        (center_x + taper, y0),
        (center_x + base_w - taper, y0),
        (center_x + base_w, body_y),
    ];
    let bot_flap_pts = [
        (center_x, body_y + body_h),
        (center_x + base_w, body_y + body_h),
        (center_x + base_w - taper, body_y + body_h + bot_h),
        (center_x + taper, body_y + body_h + bot_h),
    ];
    draw_polygon_fill(surface, &top_flap_pts, ctx.pal.surface_alt, 1.0);
    draw_polygon_fill(surface, &bot_flap_pts, ctx.pal.surface_alt, 1.0);
    draw_polygon_stroke(surface, &top_flap_pts, trim_border());
    draw_polygon_stroke(surface, &bot_flap_pts, trim_border());

    draw_text_centered(
        surface,
        &ctx.fonts.mono,
        center_mid,
        y0 + top_h * 0.6,
        1.7 * PT_PER_MM,
        ctx.pal.text_muted,
        "FOLD / TUCK FLAP",
    );
    draw_text_centered(
        surface,
        &ctx.fonts.mono,
        center_mid,
        body_y + body_h + bot_h * 0.55,
        1.7 * PT_PER_MM,
        ctx.pal.text_muted,
        "FOLD / GLUE LIP",
    );

    // Center Base Title & Selected Media Cutout Guide
    draw_text_centered(
        surface,
        &ctx.fonts.bold,
        center_mid,
        body_y + 10.0,
        2.5 * PT_PER_MM,
        ctx.pal.accent,
        "TRI-FOLD MEDIA POCKET",
    );
    for (i, line) in wrap_text(
        &format!(
            "Panels: {:.1} / {:.1} / {:.1} mm",
            inner_w, base_w, outer_w
        ),
        28,
        2,
    )
    .iter()
    .enumerate()
    {
        draw_text_centered(
            surface,
            &ctx.fonts.mono,
            center_mid,
            body_y + 15.0 + i as f32 * 3.1,
            1.7 * PT_PER_MM,
            ctx.pal.text_muted,
            line,
        );
    }

    let slot_stroke = StrokeSpec {
        color: ctx.pal.accent,
        width_mm: 0.35,
        alpha: 0.9,
        dashed: true,
    };

    match ctx.design.media_holder {
        MediaHolderKind::MicroSd => {
            let sw = mh.micro_sd_pocket_w_mm;
            let sh = mh.micro_sd_pocket_h_mm;
            let cy = body_y + body_h * 0.48;
            let offsets: Vec<f32> = if ctx.design.micro_sd_backup_slot {
                vec![-10.0, 10.0]
            } else {
                vec![0.0]
            };
            for dx in offsets {
                draw_rect_stroke(
                    surface,
                    RectMm {
                        x: center_mid + dx - sw * 0.5,
                        y: cy - sh * 0.5,
                        w: sw,
                        h: sh,
                    },
                    slot_stroke,
                );
            }
            draw_text_centered(
                surface,
                &ctx.fonts.mono,
                center_mid,
                cy + sh * 0.5 + 7.0,
                1.9 * PT_PER_MM,
                ctx.pal.text_primary,
                &format!("MICROSD ({sw:.1}x{sh:.1} mm)"),
            );
        }
        MediaHolderKind::FullSd => {
            let sw = mh.full_sd_pocket_w_mm;
            let sh = mh.full_sd_pocket_h_mm;
            let cy = body_y + body_h * 0.48;
            draw_rect_stroke(
                surface,
                RectMm {
                    x: center_mid - sw * 0.5,
                    y: cy - sh * 0.5,
                    w: sw,
                    h: sh,
                },
                slot_stroke,
            );
            draw_text_centered(
                surface,
                &ctx.fonts.mono,
                center_mid,
                cy + sh * 0.5 + 7.0,
                1.9 * PT_PER_MM,
                ctx.pal.text_primary,
                &format!("FULL SD ({sw:.1}x{sh:.1} mm)"),
            );
        }
        MediaHolderKind::ModularUsb => {
            let usb = ctx.design.usb_cradle.clamped();
            let bw = usb.body_width_mm + mh.usb_clearance_mm;
            let bl = usb.body_length_mm + mh.usb_clearance_mm;
            let dock_w = match usb.connector {
                UsbConnectorKind::UsbA => mh.usb_a_socket_w_mm,
                UsbConnectorKind::UsbC => mh.usb_c_socket_w_mm,
            };
            let dock_d = match usb.connector {
                UsbConnectorKind::UsbA => mh.usb_a_socket_d_mm,
                UsbConnectorKind::UsbC => mh.usb_c_socket_d_mm,
            };
            let total_h = bl + dock_d;
            let top_y = body_y + (body_h - total_h) * 0.5;
            draw_rect_stroke(
                surface,
                RectMm {
                    x: center_mid - dock_w * 0.5,
                    y: top_y,
                    w: dock_w,
                    h: dock_d,
                },
                slot_stroke,
            );
            draw_rect_stroke(
                surface,
                RectMm {
                    x: center_mid - bw * 0.5,
                    y: top_y + dock_d,
                    w: bw,
                    h: bl,
                },
                slot_stroke,
            );
            draw_text_centered(
                surface,
                &ctx.fonts.mono,
                center_mid,
                top_y + dock_d + bl * 0.5,
                1.8 * PT_PER_MM,
                ctx.pal.text_primary,
                &format!(
                    "USB {:.0}x{:.0}x{:.0}mm",
                    usb.body_width_mm, usb.body_thickness_mm, usb.body_length_mm
                ),
            );
        }
        MediaHolderKind::OpticalDisc => {
            let sleeve_w = 64.0_f32;
            let sleeve_h = 64.0_f32;
            let sy = body_y + (body_h - sleeve_h) * 0.5;
            draw_rect_stroke(
                surface,
                RectMm {
                    x: center_mid - sleeve_w * 0.5,
                    y: sy,
                    w: sleeve_w,
                    h: sleeve_h,
                },
                slot_stroke,
            );
            draw_text_centered(
                surface,
                &ctx.fonts.mono,
                center_mid,
                sy + sleeve_h * 0.5,
                1.9 * PT_PER_MM,
                ctx.pal.text_primary,
                "MEDIA POCKET",
            );
        }
    }

    draw_text_centered(
        surface,
        &ctx.fonts.mono,
        center_mid,
        body_y + body_h - 6.0,
        1.85 * PT_PER_MM,
        ctx.pal.text_muted,
        &format!(
            "{} · VOL {}/{}",
            ctx.design.catalog_number, ctx.design.volume_index, ctx.design.total_volumes
        ),
    );

    // 3. Right Outer Cover Flap (Front Cover)
    draw_front_panel(
        surface,
        ctx,
        RectMm {
            x: outer_x,
            y: body_y,
            w: outer_w,
            h: body_h,
        },
    );

    // 4. Interlocking Tuck Tab on far right of Outer Cover Flap
    let tab_y0 = body_y + (body_h - tab_h) * 0.5;
    let tab_y1 = tab_y0 + tab_h;
    let tab_pts = [
        (tab_x, tab_y0),
        (tab_x + tab_w, tab_y0 + 4.5),
        (tab_x + tab_w, tab_y1 - 4.5),
        (tab_x, tab_y1),
    ];
    draw_polygon_fill(surface, &tab_pts, ctx.pal.surface_alt, 1.0);
    draw_polygon_stroke(surface, &tab_pts, trim_border());

    // Tuck Slit cut line on left inner panel
    let slit_x = x0 + 5.0;
    draw_line(surface, (slit_x, tab_y0), (slit_x, tab_y1), slot_stroke);

    // Solid trim border around the 3 main panels
    draw_rect_stroke(
        surface,
        RectMm {
            x: x0,
            y: body_y,
            w: inner_w + base_w + outer_w,
            h: body_h,
        },
        trim_border(),
    );

    // Dashed crease fold lines
    if ctx.design.show_fold_guides {
        let fg = fold_guide();
        draw_line(surface, (center_x, body_y), (center_x, body_y + body_h), fg);
        draw_line(surface, (outer_x, body_y), (outer_x, body_y + body_h), fg);
        draw_line(surface, (tab_x, tab_y0), (tab_x, tab_y1), fg);
        draw_line(surface, (center_x, body_y), (center_x + base_w, body_y), fg);
        draw_line(
            surface,
            (center_x, body_y + body_h),
            (center_x + base_w, body_y + body_h),
            fg,
        );
    }
}
