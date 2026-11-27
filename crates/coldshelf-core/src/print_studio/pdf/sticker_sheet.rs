//! USB / MicroSD / Disc-Seal sticker sheet vector PDF renderer.

use super::fonts::{draw_text_line, store_display_name, truncate_chars};
use super::primitives::{
    draw_image_slot_clipped, draw_qr_vector, draw_rect_fill, draw_rect_stroke,
};
use super::{effective_cover_transform, RectMm, RenderCtx, StrokeSpec, PT_PER_MM};
use krilla::color::rgb;
use krilla::surface::Surface;

pub(crate) fn render_sticker_sheet_pdf(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>) {
    let x0 = ctx.geom.origin_x_mm;
    let y0 = ctx.geom.origin_y_mm;
    draw_text_line(
        surface,
        &ctx.fonts.bold,
        (x0, y0 - 7.0),
        3.4 * PT_PER_MM,
        rgb::Color::new(24, 27, 34),
        &format!(
            "ColdShelf Label Sheet — {} ({})",
            truncate_chars(&ctx.design.title, 38),
            ctx.design.catalog_number
        ),
    );

    let labels = [
        ("USB SPINE LABEL A", x0, y0, 84.0, 38.0),
        ("USB SPINE LABEL B", x0 + 92.0, y0, 84.0, 38.0),
        ("MICROSD ADAPTER A", x0, y0 + 46.0, 84.0, 38.0),
        ("MICROSD ADAPTER B", x0 + 92.0, y0 + 46.0, 84.0, 38.0),
        ("DISC / CASE SEAL A", x0, y0 + 92.0, 176.0, 68.0),
        ("DISC / CASE SEAL B", x0, y0 + 168.0, 176.0, 68.0),
    ];

    let label_border = StrokeSpec {
        color: ctx.pal.accent,
        width_mm: 0.3,
        alpha: 0.85,
        dashed: false,
    };
    let cover_t = effective_cover_transform(ctx.design);

    for (kind, lx, ly, lw, lh) in labels {
        let box_rect = RectMm {
            x: lx,
            y: ly,
            w: lw,
            h: lh,
        };
        draw_rect_fill(surface, box_rect, ctx.pal.surface, 1.0);
        draw_rect_fill(surface, RectMm { w: 3.0, ..box_rect }, ctx.pal.accent, 1.0);
        draw_rect_stroke(surface, box_rect, label_border);

        let is_tall = lh >= 55.0;
        let cover_rect = if is_tall && ctx.cover_img.is_some() {
            let cr = RectMm {
                x: lx + 6.5,
                y: ly + 6.0,
                w: 36.0,
                h: 56.0,
            };
            if let Some(cov) = ctx.cover_img {
                draw_rect_fill(surface, cr, ctx.pal.surface_alt, 1.0);
                draw_image_slot_clipped(surface, cov, cr, &cover_t);
                draw_rect_stroke(
                    surface,
                    cr,
                    StrokeSpec {
                        color: ctx.pal.accent,
                        width_mm: 0.2,
                        alpha: 0.8,
                        dashed: false,
                    },
                );
            }
            Some(cr)
        } else {
            None
        };

        let qr_size = if ctx.design.show_qr_code {
            if is_tall { 28.0 } else { 22.0 }
        } else {
            0.0
        };
        let qr_x = lx + lw - qr_size - 4.0;
        if qr_size > 0.0 {
            draw_qr_vector(
                surface,
                &ctx.design.qr_payload,
                qr_x,
                ly + (lh - qr_size) * 0.5,
                qr_size,
            );
        }

        let text_start_x = cover_rect.map(|c| c.x + c.w + 4.5).unwrap_or(lx + 7.0);
        let text_end_x = if qr_size > 0.0 {
            qr_x - 3.5
        } else {
            lx + lw - 4.0
        };
        let text_max_w = (text_end_x - text_start_x).max(16.0);

        let kind_font_mm = if is_tall { 2.3 } else { 1.85 };
        let title_font_mm = if is_tall { 4.0 } else { 2.9 };
        let meta_font_mm = if is_tall { 2.4 } else { 1.95 };

        let max_kind = (text_max_w / (kind_font_mm * 0.62)).floor().max(8.0) as usize;
        let max_title = (text_max_w / (title_font_mm * 0.58)).floor().max(8.0) as usize;
        let max_meta = (text_max_w / (meta_font_mm * 0.60)).floor().max(10.0) as usize;

        draw_text_line(
            surface,
            &ctx.fonts.mono,
            (text_start_x, ly + if is_tall { 12.0 } else { 8.5 }),
            kind_font_mm * PT_PER_MM,
            ctx.pal.accent,
            &truncate_chars(kind, max_kind),
        );
        draw_text_line(
            surface,
            &ctx.fonts.bold,
            (text_start_x, ly + if is_tall { 23.0 } else { 16.5 }),
            title_font_mm * PT_PER_MM,
            ctx.pal.text_primary,
            &truncate_chars(&ctx.design.title, max_title),
        );
        draw_text_line(
            surface,
            &ctx.fonts.mono,
            (text_start_x, ly + if is_tall { 32.0 } else { 24.0 }),
            meta_font_mm * PT_PER_MM,
            ctx.pal.text_muted,
            &truncate_chars(
                &format!(
                    "{} · {} · v{}",
                    ctx.design.catalog_number,
                    store_display_name(ctx.design.store),
                    ctx.design.build_version
                ),
                max_meta,
            ),
        );
        if is_tall {
            if let Some(ref dev) = ctx.design.developer {
                draw_text_line(
                    surface,
                    &ctx.fonts.mono,
                    (text_start_x, ly + 40.0),
                    meta_font_mm * PT_PER_MM,
                    ctx.pal.text_muted,
                    &truncate_chars(dev, max_meta),
                );
            }
        }
    }
}
