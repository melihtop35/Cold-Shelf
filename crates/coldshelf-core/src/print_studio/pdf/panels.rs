//! Shared Front, Spine, and Back panel vector renderers used across box-art templates.

use super::fonts::{
    active_body_font, draw_text_centered, draw_text_line, draw_text_right, est_text_w_mm,
    format_bytes_human, store_display_name, truncate_chars, wrap_text,
};
use super::primitives::{
    draw_back_pattern, draw_border_frame, draw_image_slot_clipped, draw_qr_vector, draw_rect_fill,
    draw_rect_stroke, fill_solid,
};
use super::{
    effective_cover_transform, effective_hero_transform, mm, RectMm, RenderCtx, StrokeSpec,
    PT_PER_MM,
};
use crate::print_studio::model::{FrontCoverStyle, SpineAlignment};
use krilla::color::rgb;
use krilla::geom::{Point, Transform};
use krilla::image::Image;
use krilla::surface::Surface;
use krilla::text::TextDirection;

pub(crate) fn draw_front_panel(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>, r: RectMm) {
    let u = (r.w / 129.5).min(r.h / 161.0).clamp(0.48, 1.0);
    let pad = (5.0 * u).max(3.2);
    let header_h = if ctx.design.front_style == FrontCoverStyle::HeaderBand {
        (11.5 * u).max(7.0)
    } else {
        0.0
    };
    let header_font = (3.0 * u).max(1.85) * PT_PER_MM;
    let header_store_font = (2.4 * u).max(1.6) * PT_PER_MM;
    let header_compact = r.w < 85.0;

    if header_h > 0.0 {
        draw_rect_fill(
            surface,
            RectMm { h: header_h, ..r },
            ctx.pal.surface_alt,
            1.0,
        );
        draw_rect_fill(
            surface,
            RectMm {
                x: r.x,
                y: r.y + header_h - 0.7,
                w: r.w,
                h: 0.7,
            },
            ctx.pal.accent,
            1.0,
        );
        draw_text_line(
            surface,
            active_body_font(ctx, true),
            (r.x + pad, r.y + header_h * 0.66),
            header_font,
            ctx.pal.accent,
            if header_compact {
                "COLDSHELF"
            } else {
                "COLDSHELF PHYSICAL ARCHIVE"
            },
        );
        if ctx.design.show_store_badge {
            draw_text_right(
                surface,
                &ctx.fonts.mono,
                r.x + r.w - pad,
                r.y + header_h * 0.66,
                header_store_font,
                ctx.pal.text_primary,
                store_display_name(ctx.design.store),
            );
        }
    }

    let art = RectMm {
        x: r.x,
        y: r.y + header_h,
        w: r.w,
        h: (r.h - header_h).max(20.0),
    };
    draw_rect_fill(surface, art, ctx.pal.surface, 1.0);

    let has_sub = ctx
        .design
        .subtitle
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let title_font_mm = (3.8 * u).max(2.4);
    let sub_font_mm = (2.5 * u).max(1.7);
    let sub_step = if has_sub { (4.0 * u).max(2.9) } else { 0.0 };
    let title_step = (5.4 * u).max(3.6);
    let badge_font_mm = (2.2 * u).max(1.55);
    let badge_h = (5.4 * u).max(4.0);
    let has_left_badge_row = ctx.design.show_store_badge || ctx.design.show_catalog_number;

    let sub_y = r.y + r.h - pad * 0.55;
    let title_y = sub_y - sub_step;
    let badge_row_y = title_y
        - title_step
        - if has_left_badge_row {
            badge_h * 0.85
        } else {
            0.0
        };

    let store_name = store_display_name(ctx.design.store);
    let store_badge_w = (store_name.chars().count() as f32 * badge_font_mm * 0.68 + 3.2)
        .clamp(10.0 * u, r.w * 0.42);
    let cat_start_x = r.x + pad + if ctx.design.show_store_badge {
        store_badge_w + 2.0
    } else {
        0.0
    };
    let cat_est_w = if ctx.design.show_catalog_number {
        ctx.design.catalog_number.chars().count() as f32 * badge_font_mm * 0.68 + 2.0
    } else {
        0.0
    };

    let ed_badge_str = ctx
        .design
        .edition_badge
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let ed_font_mm = (2.1 * u).max(1.55);
    let ed_rect = ed_badge_str.map(|badge| {
        let bw = (badge.chars().count() as f32 * ed_font_mm * 0.72 + 4.8)
            .clamp(14.0 * u, r.w * 0.58);
        let bh = (5.6 * u).max(4.0);
        RectMm {
            x: r.x + r.w - pad - bw,
            y: art.y + pad,
            w: bw,
            h: bh,
        }
    });

    let age_rating_str = ctx
        .design
        .age_rating
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let age_font_mm = (2.0 * u).max(1.5);
    let age_rect = age_rating_str.map(|rating| {
        let rw = (rating.chars().count() as f32 * age_font_mm * 0.70 + 4.0)
            .clamp(10.5 * u, 24.0 * u);
        let rh = (5.8 * u).max(4.2);
        let left_end_x = cat_start_x + cat_est_w;
        let rx_bottom = r.x + r.w - pad - rw;
        let fits_bottom = !has_left_badge_row || left_end_x + 2.5 <= rx_bottom;
        if fits_bottom {
            RectMm {
                x: rx_bottom,
                y: if has_left_badge_row {
                    badge_row_y - (rh - badge_h) * 0.5
                } else {
                    title_y - title_step - rh
                },
                w: rw,
                h: rh,
            }
        } else {
            RectMm {
                x: r.x + pad,
                y: art.y + pad,
                w: rw,
                h: rh,
            }
        }
    });

    let mut footer_top = (title_y - title_step).min(if has_left_badge_row {
        badge_row_y
    } else {
        title_y - title_step
    });
    if let Some(ar) = age_rect {
        if ar.y > art.y + art.h * 0.4 {
            footer_top = footer_top.min(ar.y);
        }
    }
    let footer_h = (r.y + r.h - footer_top + pad * 0.8).clamp(11.0, r.h * 0.42);
    let top_reserve = pad
        + ed_rect
            .map(|e| e.h + 2.0)
            .unwrap_or(0.0)
            .max(
                age_rect
                    .filter(|a| a.y <= art.y + pad + 1.0)
                    .map(|a| a.h + 2.0)
                    .unwrap_or(0.0),
            );

    let max_title_chars = ((r.w - pad * 2.0) / (title_font_mm * 0.58)).floor().max(12.0) as usize;
    let max_sub_chars = ((r.w - pad * 2.0) / (sub_font_mm * 0.54)).floor().max(14.0) as usize;

    if let Some(img) = ctx.cover_img {
        let cover_t = effective_cover_transform(ctx.design);
        draw_image_slot_clipped(surface, img, art, &cover_t);

        let ov_alpha = ctx.design.front_overlay_opacity.clamp(0.0, 1.0);
        match ctx.design.front_overlay_style.as_str() {
            "none" => {}
            "minimal" => {
                let oh = footer_h * 0.85;
                draw_rect_fill(
                    surface,
                    RectMm {
                        x: r.x,
                        y: r.y + r.h - oh,
                        w: r.w,
                        h: oh,
                    },
                    rgb::Color::new(9, 10, 13),
                    ov_alpha * 0.72,
                );
            }
            "solid_bar" => {
                let oh = footer_h + 1.0;
                draw_rect_fill(
                    surface,
                    RectMm {
                        x: r.x,
                        y: r.y + r.h - oh,
                        w: r.w,
                        h: oh,
                    },
                    ctx.pal.surface_alt,
                    ov_alpha.max(0.88),
                );
                draw_rect_fill(
                    surface,
                    RectMm {
                        x: r.x,
                        y: r.y + r.h - oh - 0.5,
                        w: r.w,
                        h: 0.5,
                    },
                    ctx.pal.accent,
                    1.0,
                );
            }
            _ => {
                let oh = footer_h + 4.0;
                draw_rect_fill(
                    surface,
                    RectMm {
                        x: r.x,
                        y: r.y + r.h - oh,
                        w: r.w,
                        h: oh,
                    },
                    rgb::Color::new(9, 10, 13),
                    ov_alpha,
                );
            }
        }
    } else {
        let placeholder = RectMm {
            x: r.x + pad,
            y: art.y + top_reserve,
            w: (r.w - pad * 2.0).max(10.0),
            h: (art.h - top_reserve - footer_h - pad).max(10.0),
        };
        draw_rect_fill(surface, placeholder, ctx.pal.surface_alt, 1.0);
        draw_rect_stroke(
            surface,
            placeholder,
            StrokeSpec {
                color: ctx.pal.accent,
                width_mm: 0.35,
                alpha: 0.55,
                dashed: false,
            },
        );
        draw_rect_fill(
            surface,
            RectMm {
                w: (2.4 * u).max(1.5),
                ..placeholder
            },
            ctx.pal.accent,
            0.85,
        );
        draw_text_line(
            surface,
            active_body_font(ctx, true),
            (
                placeholder.x + pad + 1.5,
                placeholder.y + (placeholder.h * 0.35).min(18.0),
            ),
            (5.6 * u).max(3.2) * PT_PER_MM,
            ctx.pal.text_primary,
            &truncate_chars(&ctx.design.title, max_title_chars),
        );
        if let Some(ref dev) = ctx.design.developer {
            draw_text_line(
                surface,
                active_body_font(ctx, false),
                (
                    placeholder.x + pad + 1.5,
                    placeholder.y + (placeholder.h * 0.35 + 6.5 * u).min(25.0),
                ),
                (3.0 * u).max(2.0) * PT_PER_MM,
                ctx.pal.text_muted,
                &truncate_chars(dev, max_sub_chars),
            );
        }
    }

    if ctx.design.show_logo {
        if let Some(logo) = ctx.logo_img {
            let mut logo_t = ctx.design.logo_transform.clone();
            if logo_t.fit_mode == "cover" {
                logo_t.fit_mode = "contain".to_owned();
            }
            let logo_h = (art.h * 0.14).clamp(8.5, 18.0);
            let logo_w = (r.w - pad * 2.0).min(68.0 * u);
            let logo_y = (r.y + r.h - footer_h - logo_h - 2.0).max(art.y + top_reserve);
            let actual_logo_h = (r.y + r.h - footer_h - logo_y - 1.5).min(logo_h).max(6.0);
            draw_image_slot_clipped(
                surface,
                logo,
                RectMm {
                    x: r.x + pad,
                    y: logo_y,
                    w: logo_w,
                    h: actual_logo_h,
                },
                &logo_t,
            );
        }
    }

    if let (Some(badge), Some(er)) = (ed_badge_str, ed_rect) {
        draw_rect_fill(surface, er, ctx.pal.badge_bg, 0.95);
        draw_text_centered(
            surface,
            &ctx.fonts.bold,
            er.x + er.w * 0.5,
            er.y + er.h * 0.70,
            ed_font_mm * PT_PER_MM,
            ctx.pal.badge_text,
            &truncate_chars(&badge.to_uppercase(), 24),
        );
    }

    if let (Some(rating), Some(ar)) = (age_rating_str, age_rect) {
        draw_rect_fill(surface, ar, rgb::Color::new(15, 17, 22), 0.92);
        draw_rect_stroke(
            surface,
            ar,
            StrokeSpec {
                color: ctx.pal.accent,
                width_mm: 0.24,
                alpha: 0.9,
                dashed: false,
            },
        );
        draw_text_centered(
            surface,
            &ctx.fonts.mono,
            ar.x + ar.w * 0.5,
            ar.y + ar.h * 0.70,
            age_font_mm * PT_PER_MM,
            rgb::Color::new(245, 247, 250),
            &truncate_chars(rating, 10),
        );
    }

    if ctx.design.show_store_badge {
        let sb = RectMm {
            x: r.x + pad,
            y: badge_row_y,
            w: store_badge_w,
            h: badge_h,
        };
        draw_rect_fill(surface, sb, ctx.pal.badge_bg, 0.95);
        draw_text_centered(
            surface,
            &ctx.fonts.bold,
            sb.x + sb.w * 0.5,
            sb.y + sb.h * 0.72,
            badge_font_mm * PT_PER_MM,
            ctx.pal.badge_text,
            store_name,
        );
    }
    if ctx.design.show_catalog_number {
        draw_text_line(
            surface,
            &ctx.fonts.mono,
            (cat_start_x, badge_row_y + badge_h * 0.72),
            badge_font_mm * PT_PER_MM,
            ctx.pal.accent,
            &ctx.design.catalog_number,
        );
    }

    draw_text_line(
        surface,
        active_body_font(ctx, true),
        (r.x + pad, title_y),
        title_font_mm * PT_PER_MM,
        rgb::Color::new(245, 247, 250),
        &truncate_chars(&ctx.design.title, max_title_chars),
    );
    if let Some(sub) = ctx
        .design
        .subtitle
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        draw_text_line(
            surface,
            active_body_font(ctx, false),
            (r.x + pad, sub_y),
            sub_font_mm * PT_PER_MM,
            rgb::Color::new(209, 213, 219),
            &truncate_chars(sub, max_sub_chars),
        );
    }

    draw_border_frame(surface, &ctx.design.border_frame, ctx.pal.accent, r);
}

pub(crate) fn draw_spine_panel(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>, r: RectMm) {
    draw_rect_fill(surface, r, ctx.pal.surface_alt, 1.0);
    if let Some(spine_img) = ctx.spine_img {
        draw_image_slot_clipped(surface, spine_img, r, &ctx.design.spine_transform);
        draw_rect_fill(surface, r, ctx.pal.surface_alt, 0.45);
    }
    let is_narrow = r.w < 10.0;
    let center_x = r.x + r.w * 0.5;
    let top_accent_h = if is_narrow { 1.8 } else { 2.2 };
    draw_rect_fill(surface, RectMm { h: top_accent_h, ..r }, ctx.pal.accent, 1.0);

    let cs_font = if is_narrow { 1.55 } else { 2.1 } * PT_PER_MM;
    let cs_y = r.y + if is_narrow { 6.0 } else { 7.5 };
    draw_text_centered(surface, &ctx.fonts.mono, center_x, cs_y, cs_font, ctx.pal.accent, "CS");

    let catalog_y = if !is_narrow && ctx.design.show_catalog_number {
        let cy = r.y + 13.5;
        draw_text_centered(
            surface,
            &ctx.fonts.mono,
            center_x,
            cy,
            1.85 * PT_PER_MM,
            ctx.pal.text_muted,
            &truncate_chars(&ctx.design.catalog_number, 6),
        );
        Some(cy)
    } else {
        None
    };

    let volume_y = r.y + r.h - if is_narrow { 2.5 } else { 3.2 };
    let store_badge_y = volume_y - if is_narrow { 7.0 } else { 9.2 };
    let store_h = if is_narrow { 4.0 } else { 5.0 };

    if ctx.design.show_store_badge {
        let pad_x = if is_narrow { 1.0 } else { 2.2 };
        let sb = RectMm {
            x: r.x + pad_x,
            y: store_badge_y,
            w: (r.w - pad_x * 2.0).max(3.6),
            h: store_h,
        };
        draw_rect_fill(surface, sb, ctx.pal.badge_bg, 1.0);
        let store_font = if is_narrow { 1.25 } else { 1.7 } * PT_PER_MM;
        draw_text_centered(
            surface,
            &ctx.fonts.bold,
            center_x,
            sb.y + sb.h * 0.72,
            store_font,
            ctx.pal.badge_text,
            &truncate_chars(store_display_name(ctx.design.store), if is_narrow { 4 } else { 6 }),
        );
    }

    draw_text_centered(
        surface,
        &ctx.fonts.mono,
        center_x,
        volume_y,
        if is_narrow { 1.45 } else { 1.95 } * PT_PER_MM,
        ctx.pal.text_muted,
        &format!("{}/{}", ctx.design.volume_index, ctx.design.total_volumes),
    );

    let top_reserve = if is_narrow {
        cs_y + 3.0
    } else {
        catalog_y.unwrap_or(cs_y) + 5.0
    };
    let bottom_reserve = if ctx.design.show_store_badge {
        store_badge_y - 3.5
    } else {
        volume_y - 4.0
    };
    let title_font_mm = (r.w * 0.34).clamp(2.15, 3.15);
    let title_font_pt = title_font_mm * PT_PER_MM;
    let avail_h = (bottom_reserve - top_reserve).max(12.0);
    let max_title_chars = (avail_h / (title_font_mm * 0.58)).floor().max(8.0) as usize;
    let raw_title = if is_narrow && ctx.design.show_catalog_number {
        format!("{} · {}", ctx.design.catalog_number, ctx.design.title)
    } else {
        ctx.design.title.clone()
    };
    let spine_title = truncate_chars(&raw_title, max_title_chars);

    let spine_font = if ctx.design.spine_title_bold {
        &ctx.fonts.bold
    } else {
        &ctx.fonts.regular
    };
    let text_anchor_y = match ctx.design.spine_alignment {
        SpineAlignment::Top => top_reserve + 1.5,
        SpineAlignment::Center => {
            let half_len = est_text_w_mm(&spine_title, title_font_pt) * 0.5;
            ((top_reserve + bottom_reserve) * 0.5 - half_len).max(top_reserve + 1.0)
        }
    };
    let cx = mm(center_x - title_font_mm * 0.32);
    let cy = mm(text_anchor_y);
    surface.push_transform(&Transform::from_rotate_at(90.0, cx, cy));
    surface.set_fill(fill_solid(ctx.pal.text_primary, 1.0));
    surface.draw_text(
        Point::from_xy(cx, cy),
        spine_font.clone(),
        title_font_pt,
        &spine_title,
        false,
        TextDirection::Auto,
    );
    surface.pop();
}

pub(crate) fn draw_back_panel(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>, r: RectMm) {
    draw_rect_fill(surface, r, ctx.pal.surface, 1.0);
    if let Some(bg_img) = ctx.back_bg_img {
        draw_image_slot_clipped(surface, bg_img, r, &ctx.design.back_bg_transform);
        draw_rect_fill(surface, r, ctx.pal.surface, 0.72);
    }
    draw_back_pattern(surface, &ctx.design.back_pattern, ctx.pal.accent, r);

    let is_compact = r.w < 80.0 || r.h < 105.0;
    let is_medium = !is_compact && (r.w < 110.0 || r.h < 135.0);
    let pad = if is_compact {
        3.5
    } else if is_medium {
        5.0
    } else {
        6.5
    };
    let inner_w = (r.w - pad * 2.0).max(16.0);

    let qr_size = if !ctx.design.show_qr_code {
        0.0
    } else if is_compact {
        14.0
    } else if is_medium {
        18.5
    } else {
        23.0
    };
    let qr_gap = if ctx.design.show_qr_code {
        if is_compact {
            2.5
        } else if is_medium {
            3.0
        } else {
            4.0
        }
    } else {
        0.0
    };
    let table_w = if ctx.design.show_qr_code {
        (inner_w - qr_size - qr_gap).max(14.0)
    } else {
        inner_w
    };
    let spec_font_mm = if is_compact {
        1.48
    } else if is_medium {
        1.82
    } else {
        2.05
    };
    let row_step = if is_compact {
        3.2
    } else if is_medium {
        4.1
    } else {
        4.8
    };
    let max_rows = if is_compact {
        4
    } else if is_medium {
        5
    } else {
        6
    };
    let key_col_w = if is_compact {
        13.0
    } else if is_medium {
        17.5
    } else {
        21.0
    };
    let val_col_w = (table_w - key_col_w - 3.0).max(6.0);
    let max_val_chars = (val_col_w / (spec_font_mm * 0.62)).floor().max(5.0) as usize;

    let table_needed_h = if ctx.design.show_specs_table {
        max_rows as f32 * row_step + 3.6
    } else {
        0.0
    };
    let verify_font_mm = if is_compact { 1.3 } else { 1.7 };
    let qr_needed_h = if ctx.design.show_qr_code {
        qr_size + verify_font_mm + 1.8
    } else {
        0.0
    };
    let bottom_block_h = table_needed_h.max(qr_needed_h);
    let bottom_block_y = r.y + r.h - pad - bottom_block_h;
    let max_upper_y = bottom_block_y - if is_compact { 2.2 } else { 3.2 };

    let mut cursor_y = r.y + pad;

    if ctx.design.show_hero_strip {
        let hero_h = (r.h
            * if is_compact {
                0.18
            } else if is_medium {
                0.20
            } else {
                0.22
            })
        .clamp(
            if is_compact {
                12.5
            } else if is_medium {
                18.0
            } else {
                25.0
            },
            if is_compact {
                17.0
            } else if is_medium {
                26.0
            } else {
                36.0
            },
        );
        let hero_rect = RectMm {
            x: r.x + pad,
            y: cursor_y,
            w: inner_w,
            h: hero_h,
        };
        draw_rect_fill(surface, hero_rect, ctx.pal.surface_alt, 1.0);
        if let Some(hero) = ctx.hero_img {
            let hero_t = effective_hero_transform(ctx.design);
            draw_image_slot_clipped(surface, hero, hero_rect, &hero_t);
            let scrim_h = (hero_h * 0.42).min(9.0);
            draw_rect_fill(
                surface,
                RectMm {
                    x: hero_rect.x,
                    y: cursor_y + hero_h - scrim_h,
                    w: inner_w,
                    h: scrim_h,
                },
                ctx.pal.surface,
                0.80,
            );
        }
        draw_rect_stroke(
            surface,
            hero_rect,
            StrokeSpec {
                color: ctx.pal.accent,
                width_mm: 0.25,
                alpha: 0.55,
                dashed: false,
            },
        );
        let h_font_mm = if is_compact {
            2.3
        } else if is_medium {
            3.0
        } else {
            3.6
        };
        let h_max = ((inner_w - 4.0) / (h_font_mm * 0.58)).floor().max(12.0) as usize;
        draw_text_line(
            surface,
            &ctx.fonts.bold,
            (r.x + pad + 2.5, cursor_y + hero_h - 2.2),
            h_font_mm * PT_PER_MM,
            ctx.pal.text_primary,
            &truncate_chars(&ctx.design.title, h_max),
        );
        cursor_y += hero_h + if is_compact { 2.2 } else { 3.6 };
    } else {
        let t_font_mm = if is_compact {
            2.8
        } else if is_medium {
            3.5
        } else {
            4.1
        };
        let t_max = (inner_w / (t_font_mm * 0.58)).floor().max(12.0) as usize;
        draw_text_line(
            surface,
            &ctx.fonts.bold,
            (r.x + pad, cursor_y + t_font_mm + 1.2),
            t_font_mm * PT_PER_MM,
            ctx.pal.text_primary,
            &truncate_chars(&ctx.design.title, t_max),
        );
        cursor_y += t_font_mm + if is_compact { 3.2 } else { 5.0 };
    }

    let mut meta_parts = Vec::new();
    if let Some(ref year) = ctx.design.release_year {
        meta_parts.push(year.clone());
    }
    if let Some(ref dev) = ctx.design.developer {
        meta_parts.push(dev.clone());
    }
    if !ctx.design.genres.is_empty() {
        meta_parts.push(
            ctx.design
                .genres
                .iter()
                .take(2)
                .cloned()
                .collect::<Vec<_>>()
                .join(" / "),
        );
    }
    let meta_font_mm = if is_compact {
        1.55
    } else if is_medium {
        2.0
    } else {
        2.35
    };
    let meta_step = meta_font_mm + if is_compact { 1.8 } else { 2.6 };
    if !meta_parts.is_empty() && cursor_y + meta_step <= max_upper_y {
        let m_max = (inner_w / (meta_font_mm * 0.60)).floor().max(12.0) as usize;
        draw_text_line(
            surface,
            &ctx.fonts.mono,
            (r.x + pad, cursor_y + meta_font_mm + 0.4),
            meta_font_mm * PT_PER_MM,
            ctx.pal.accent,
            &truncate_chars(&meta_parts.join(" · "), m_max),
        );
        cursor_y += meta_step;
    }

    let avail_mid = (max_upper_y - cursor_y).max(0.0);
    let tag_h = if is_compact { 3.6 } else { 4.4 };
    let tag_font_mm = if is_compact { 1.35 } else { 1.75 };
    let want_tags = ctx
        .design
        .feature_tags
        .iter()
        .any(|t| !t.trim().is_empty());
    let tags_need = if want_tags { tag_h + 1.8 } else { 0.0 };

    let active_shots: Vec<(usize, &Image)> = ctx
        .screenshot_imgs
        .iter()
        .enumerate()
        .filter_map(|(i, img_opt)| img_opt.as_ref().map(|img| (i, img)))
        .take(3)
        .collect();
    let want_shots = ctx.design.show_screenshots && !active_shots.is_empty() && !is_compact;
    let shot_gap = 2.4_f32;
    let shot_w = if want_shots {
        (inner_w - shot_gap * (active_shots.len().saturating_sub(1) as f32))
            / active_shots.len() as f32
    } else {
        0.0
    };
    let desired_shot_h = if want_shots {
        (shot_w * 0.56).min(if is_medium { 14.0 } else { 19.0 })
    } else {
        0.0
    };
    let desc_need = if ctx.design.show_description { 10.0 } else { 2.0 };
    let shots_h = if want_shots && avail_mid >= desired_shot_h + tags_need + desc_need {
        desired_shot_h
    } else {
        0.0
    };

    if ctx.design.show_description {
        let desc_font_mm = if is_compact {
            1.7
        } else if is_medium {
            2.1
        } else {
            2.45
        };
        let desc_line_h = desc_font_mm * 1.42;
        let desc_avail = (max_upper_y
            - cursor_y
            - if shots_h > 0.0 { shots_h + 2.4 } else { 0.0 }
            - tags_need
            - 1.2)
            .max(0.0);
        let max_lines = ((desc_avail / desc_line_h).floor().max(0.0) as usize)
            .min(if is_compact { 4 } else { 6 });
        if max_lines >= 1 {
            let max_chars = (inner_w / (desc_font_mm * 0.54)).floor().max(16.0) as usize;
            let synopsis = ctx
                .design
                .description
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Offline self-contained ColdShelf preservation edition verified with BLAKE3 and Reed-Solomon parity.");
            let lines = wrap_text(synopsis, max_chars, max_lines);
            for (li, line) in lines.iter().enumerate() {
                draw_text_line(
                    surface,
                    active_body_font(ctx, false),
                    (r.x + pad, cursor_y + (li as f32 + 0.85) * desc_line_h),
                    desc_font_mm * PT_PER_MM,
                    ctx.pal.text_primary,
                    line,
                );
            }
            cursor_y += max_lines as f32 * desc_line_h + if is_compact { 2.4 } else { 3.2 };
        }
    }

    if shots_h > 0.0 && cursor_y + shots_h <= max_upper_y - tags_need {
        for (pos, (slot_idx, img)) in active_shots.into_iter().enumerate() {
            let sx = r.x + pad + pos as f32 * (shot_w + shot_gap);
            let s_rect = RectMm {
                x: sx,
                y: cursor_y,
                w: shot_w,
                h: shots_h,
            };
            let tr = ctx
                .design
                .screenshot_transforms
                .get(slot_idx)
                .cloned()
                .unwrap_or_default();
            draw_image_slot_clipped(surface, img, s_rect, &tr);
            draw_rect_stroke(
                surface,
                s_rect,
                StrokeSpec {
                    color: ctx.pal.accent,
                    width_mm: 0.2,
                    alpha: 0.6,
                    dashed: false,
                },
            );
        }
        cursor_y += shots_h + 2.6;
    }

    if want_tags && cursor_y + tag_h <= max_upper_y {
        let mut tx = r.x + pad;
        for tag in ctx.design.feature_tags.iter().take(4) {
            let clean_tag = truncate_chars(tag.trim(), 14);
            if clean_tag.is_empty() {
                continue;
            }
            let tw = (clean_tag.chars().count() as f32 * tag_font_mm * 0.82 + 3.2).clamp(11.0, 34.0);
            if tx + tw > r.x + r.w - pad {
                break;
            }
            let tr_rect = RectMm {
                x: tx,
                y: cursor_y,
                w: tw,
                h: tag_h,
            };
            draw_rect_fill(surface, tr_rect, ctx.pal.surface_alt, 0.95);
            draw_rect_stroke(
                surface,
                tr_rect,
                StrokeSpec {
                    color: ctx.pal.accent,
                    width_mm: 0.18,
                    alpha: 0.7,
                    dashed: false,
                },
            );
            draw_text_centered(
                surface,
                &ctx.fonts.mono,
                tx + tw * 0.5,
                cursor_y + tag_h * 0.70,
                tag_font_mm * PT_PER_MM,
                ctx.pal.accent,
                &clean_tag.to_uppercase(),
            );
            tx += tw + 1.8;
        }
    }

    if ctx.design.show_specs_table && bottom_block_h > 8.0 {
        let box_rect = RectMm {
            x: r.x + pad,
            y: bottom_block_y,
            w: table_w,
            h: bottom_block_h,
        };
        draw_rect_fill(surface, box_rect, ctx.pal.surface_alt, 0.95);
        draw_rect_stroke(
            surface,
            box_rect,
            StrokeSpec {
                color: ctx.pal.accent,
                width_mm: 0.2,
                alpha: 0.5,
                dashed: false,
            },
        );
        let volume_str = format!(
            "{}/{} ({})",
            ctx.design.volume_index,
            ctx.design.total_volumes,
            ctx.design
                .media_label
                .as_deref()
                .unwrap_or("ColdShelf Media")
        );
        let payload_str = format!(
            "{} -> {}",
            format_bytes_human(ctx.design.original_size_bytes),
            format_bytes_human(ctx.design.compressed_size_bytes)
        );
        let rows = [
            ("CATALOG", ctx.design.catalog_number.as_str()),
            ("STORE", store_display_name(ctx.design.store)),
            ("BUILD", ctx.design.build_version.as_str()),
            ("VOLUME", volume_str.as_str()),
            ("PAYLOAD", payload_str.as_str()),
            (
                "ARCHIVE ID",
                ctx.design
                    .archive_id
                    .as_deref()
                    .unwrap_or("pending-archive"),
            ),
        ];
        let val_col_x = r.x + pad + key_col_w;
        for (idx, (k, v)) in rows.into_iter().take(max_rows).enumerate() {
            let ry = bottom_block_y + 3.8 + idx as f32 * row_step;
            if ry > bottom_block_y + bottom_block_h - 1.4 {
                break;
            }
            draw_text_line(
                surface,
                &ctx.fonts.mono,
                (box_rect.x + 2.2, ry),
                spec_font_mm * PT_PER_MM,
                ctx.pal.accent,
                k,
            );
            draw_text_line(
                surface,
                &ctx.fonts.mono,
                (val_col_x, ry),
                spec_font_mm * PT_PER_MM,
                ctx.pal.text_primary,
                &truncate_chars(v, max_val_chars),
            );
        }
    }

    if ctx.design.show_qr_code {
        let qx = r.x + r.w - pad - qr_size;
        let qy = r.y + r.h - pad - qr_needed_h;
        draw_qr_vector(surface, &ctx.design.qr_payload, qx, qy, qr_size);
        let v_max = (qr_size / (verify_font_mm * 0.60)).floor().max(6.0) as usize;
        draw_text_line(
            surface,
            &ctx.fonts.mono,
            (qx, qy + qr_size + verify_font_mm + 1.0),
            verify_font_mm * PT_PER_MM,
            ctx.pal.text_muted,
            &truncate_chars("VERIFY / MANIFEST", v_max),
        );
    }
}
