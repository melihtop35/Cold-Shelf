//! Folded collector Game Card vector PDF renderer.

use super::panels::{draw_back_panel, draw_front_panel};
use super::primitives::{draw_line, draw_rect_fill, draw_rect_stroke};
use super::{fold_guide, trim_border, RectMm, RenderCtx};
use krilla::surface::Surface;

pub(crate) fn render_game_card_pdf(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>) {
    let x0 = ctx.geom.origin_x_mm;
    let y0 = ctx.geom.origin_y_mm;
    let w_each = ctx.geom.front_width_mm;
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
            w: w_each,
            h,
        },
    );
    draw_back_panel(
        surface,
        ctx,
        RectMm {
            x: x0 + w_each,
            y: y0,
            w: w_each,
            h,
        },
    );
    if ctx.design.show_fold_guides {
        draw_line(surface, (x0 + w_each, y0), (x0 + w_each, y0 + h), fold_guide());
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
