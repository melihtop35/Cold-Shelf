//! CD Jewel front booklet & tray card vector PDF renderer.

use super::panels::{draw_back_panel, draw_front_panel, draw_spine_panel};
use super::primitives::{draw_line, draw_rect_fill, draw_rect_stroke};
use super::{fold_guide, trim_border, RectMm, RenderCtx};
use krilla::surface::Surface;

pub(crate) fn render_cd_jewel_pdf(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>) {
    let front_size = 120.0_f32;
    let front_x = (ctx.geom.page_width_mm - front_size) * 0.5;
    let front_y = ctx.geom.origin_y_mm;
    let b = ctx.geom.bleed_mm;
    draw_rect_fill(
        surface,
        RectMm {
            x: front_x - b,
            y: front_y - b,
            w: front_size + b * 2.0,
            h: front_size + b * 2.0,
        },
        ctx.pal.surface,
        1.0,
    );
    let front_rect = RectMm {
        x: front_x,
        y: front_y,
        w: front_size,
        h: front_size,
    };
    draw_front_panel(surface, ctx, front_rect);
    draw_rect_stroke(surface, front_rect, trim_border());

    let tray_w = 150.0_f32;
    let tray_h = 118.0_f32;
    let tray_x = (ctx.geom.page_width_mm - tray_w) * 0.5;
    let tray_y = ctx.geom.origin_y_mm + 134.0;
    let spine = 6.5_f32;
    draw_rect_fill(
        surface,
        RectMm {
            x: tray_x - b,
            y: tray_y - b,
            w: tray_w + b * 2.0,
            h: tray_h + b * 2.0,
        },
        ctx.pal.surface,
        1.0,
    );
    draw_spine_panel(
        surface,
        ctx,
        RectMm {
            x: tray_x,
            y: tray_y,
            w: spine,
            h: tray_h,
        },
    );
    draw_back_panel(
        surface,
        ctx,
        RectMm {
            x: tray_x + spine,
            y: tray_y,
            w: tray_w - spine * 2.0,
            h: tray_h,
        },
    );
    draw_spine_panel(
        surface,
        ctx,
        RectMm {
            x: tray_x + tray_w - spine,
            y: tray_y,
            w: spine,
            h: tray_h,
        },
    );
    if ctx.design.show_fold_guides {
        draw_line(
            surface,
            (tray_x + spine, tray_y),
            (tray_x + spine, tray_y + tray_h),
            fold_guide(),
        );
        draw_line(
            surface,
            (tray_x + tray_w - spine, tray_y),
            (tray_x + tray_w - spine, tray_y + tray_h),
            fold_guide(),
        );
    }
    draw_rect_stroke(
        surface,
        RectMm {
            x: tray_x,
            y: tray_y,
            w: tray_w,
            h: tray_h,
        },
        trim_border(),
    );
}
