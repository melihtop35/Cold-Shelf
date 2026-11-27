//! Papercraft USB/MicroSD physical holder insert vector PDF renderer.

use super::fonts::{draw_text_centered, wrap_text};
use super::panels::{draw_back_panel, draw_front_panel};
use super::primitives::{draw_line, draw_rect_fill, draw_rect_stroke};
use super::{fold_guide, trim_border, RectMm, RenderCtx, StrokeSpec, PT_PER_MM};
use krilla::surface::Surface;

pub(crate) fn render_papercraft_insert_pdf(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>) {
    let x0 = ctx.geom.origin_x_mm;
    let y0 = ctx.geom.origin_y_mm;
    let left_w = ctx.geom.front_width_mm;
    let center_w = ctx.geom.spine_width_mm;
    let right_w = ctx.geom.back_width_mm;
    let h = ctx.geom.trim_height_mm;
    let b = ctx.geom.bleed_mm;

    draw_rect_fill(
        surface,
        RectMm {
            x: x0 - b,
            y: y0 - b,
            w: ctx.geom.trim_width_mm + b * 2.0,
            h: h + b * 2.0,
        },
        ctx.pal.surface,
        1.0,
    );
    draw_front_panel(
        surface,
        ctx,
        RectMm {
            x: x0,
            y: y0,
            w: left_w,
            h,
        },
    );

    let cx = x0 + left_w;
    let center_mid = cx + center_w * 0.5;
    draw_rect_fill(
        surface,
        RectMm {
            x: cx,
            y: y0,
            w: center_w,
            h,
        },
        ctx.pal.surface_alt,
        1.0,
    );
    draw_text_centered(
        surface,
        &ctx.fonts.bold,
        center_mid,
        y0 + 11.0,
        2.6 * PT_PER_MM,
        ctx.pal.accent,
        "PHYSICAL HOLDER TRAY",
    );
    for (i, line) in wrap_text("Cut along dashed slots for USB/MicroSD", 26, 2)
        .iter()
        .enumerate()
    {
        draw_text_centered(
            surface,
            &ctx.fonts.mono,
            center_mid,
            y0 + 16.5 + i as f32 * 3.2,
            1.8 * PT_PER_MM,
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
    let sd_x = center_mid - 12.0;
    let sd_y = y0 + 28.0;
    draw_rect_stroke(
        surface,
        RectMm {
            x: sd_x,
            y: sd_y,
            w: 24.0,
            h: 24.0,
        },
        slot_stroke,
    );
    draw_text_centered(
        surface,
        &ctx.fonts.mono,
        center_mid,
        sd_y + 12.5,
        2.2 * PT_PER_MM,
        ctx.pal.text_primary,
        "MICROSD",
    );

    let usb_x = center_mid - 11.0;
    let usb_y = y0 + 62.0;
    draw_rect_stroke(
        surface,
        RectMm {
            x: usb_x,
            y: usb_y,
            w: 22.0,
            h: 58.0,
        },
        slot_stroke,
    );
    draw_text_centered(
        surface,
        &ctx.fonts.mono,
        center_mid,
        usb_y + 29.5,
        2.2 * PT_PER_MM,
        ctx.pal.text_primary,
        "USB VAULT",
    );

    draw_text_centered(
        surface,
        &ctx.fonts.mono,
        center_mid,
        y0 + h - 6.0,
        1.9 * PT_PER_MM,
        ctx.pal.text_muted,
        &format!(
            "{} · VOL {}/{}",
            ctx.design.catalog_number, ctx.design.volume_index, ctx.design.total_volumes
        ),
    );

    draw_back_panel(
        surface,
        ctx,
        RectMm {
            x: cx + center_w,
            y: y0,
            w: right_w,
            h,
        },
    );

    if ctx.design.show_fold_guides {
        draw_line(surface, (cx, y0), (cx, y0 + h), fold_guide());
        draw_line(
            surface,
            (cx + center_w, y0),
            (cx + center_w, y0 + h),
            fold_guide(),
        );
    }
    draw_rect_stroke(
        surface,
        RectMm {
            x: x0,
            y: y0,
            w: ctx.geom.trim_width_mm,
            h,
        },
        trim_border(),
    );
}
