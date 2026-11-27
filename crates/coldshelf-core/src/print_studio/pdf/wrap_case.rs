//! Full wrap case (Blu-ray & DVD) vector PDF renderer.

use super::panels::{draw_back_panel, draw_front_panel, draw_spine_panel};
use super::primitives::{draw_line, draw_rect_fill, draw_rect_stroke};
use super::{fold_guide, trim_border, RectMm, RenderCtx};
use krilla::surface::Surface;

pub(crate) fn render_full_wrap_pdf(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>) {
    let x0 = ctx.geom.origin_x_mm;
    let y0 = ctx.geom.origin_y_mm;
    let b = ctx.geom.bleed_mm;
    draw_rect_fill(
        surface,
        RectMm {
            x: x0 - b,
            y: y0 - b,
            w: ctx.geom.trim_width_mm + b * 2.0,
            h: ctx.geom.trim_height_mm + b * 2.0,
        },
        ctx.pal.surface,
        1.0,
    );

    let spine_x = x0 + ctx.geom.back_width_mm;
    let front_x = spine_x + ctx.geom.spine_width_mm;

    draw_back_panel(
        surface,
        ctx,
        RectMm {
            x: x0,
            y: y0,
            w: ctx.geom.back_width_mm,
            h: ctx.geom.trim_height_mm,
        },
    );
    draw_spine_panel(
        surface,
        ctx,
        RectMm {
            x: spine_x,
            y: y0,
            w: ctx.geom.spine_width_mm,
            h: ctx.geom.trim_height_mm,
        },
    );
    draw_front_panel(
        surface,
        ctx,
        RectMm {
            x: front_x,
            y: y0,
            w: ctx.geom.front_width_mm,
            h: ctx.geom.trim_height_mm,
        },
    );

    if ctx.design.show_fold_guides {
        draw_line(
            surface,
            (spine_x, y0),
            (spine_x, y0 + ctx.geom.trim_height_mm),
            fold_guide(),
        );
        draw_line(
            surface,
            (front_x, y0),
            (front_x, y0 + ctx.geom.trim_height_mm),
            fold_guide(),
        );
    }
    draw_rect_stroke(
        surface,
        RectMm {
            x: x0,
            y: y0,
            w: ctx.geom.trim_width_mm,
            h: ctx.geom.trim_height_mm,
        },
        trim_border(),
    );
}
