use super::model::{
    BoxArtDesign, BoxArtExportResult, BoxArtPalette, BoxArtTemplate, FrontCoverStyle,
    SpineAlignment, TemplateGeometry,
};
use super::palette::{parse_hex_rgb, preset_palette};
use super::qr::generate_qr_matrix;
use super::templates::template_geometry;
use crate::error::{ColdShelfError, Result};
use crate::model::StoreKind;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke, StrokeDash};
use krilla::surface::Surface;
use krilla::text::{Font, TextDirection};
use krilla::Document;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;
use uuid::Uuid;

const PT_PER_MM: f32 = 72.0 / 25.4;

fn mm(v: f32) -> f32 {
    v * PT_PER_MM
}

struct FontBundle {
    regular: Font,
    bold: Font,
    mono: Font,
}

fn load_fonts() -> Result<&'static FontBundle> {
    static FONTS: OnceLock<std::result::Result<FontBundle, String>> = OnceLock::new();
    let res = FONTS.get_or_init(|| {
        let regular = Font::new(dejavu::sans::regular().to_vec().into(), 0)
            .ok_or_else(|| "Failed to load embedded DejaVu Sans Regular TTF".to_owned())?;
        let bold = Font::new(dejavu::sans::bold().to_vec().into(), 0)
            .ok_or_else(|| "Failed to load embedded DejaVu Sans Bold TTF".to_owned())?;
        let mono = Font::new(dejavu::sans_mono::regular().to_vec().into(), 0)
            .ok_or_else(|| "Failed to load embedded DejaVu Sans Mono TTF".to_owned())?;
        Ok(FontBundle {
            regular,
            bold,
            mono,
        })
    });
    res.as_ref()
        .map_err(|msg| ColdShelfError::InvalidPath(msg.clone()))
}

#[derive(Clone, Copy)]
struct RectMm {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

#[derive(Clone, Copy)]
struct StrokeSpec {
    color: rgb::Color,
    width_mm: f32,
    alpha: f32,
    dashed: bool,
}

struct RenderCtx<'a> {
    fonts: &'a FontBundle,
    design: &'a BoxArtDesign,
    geom: &'a TemplateGeometry,
    pal: &'a PaletteColors,
    cover_img: Option<&'a Image>,
    hero_img: Option<&'a Image>,
    logo_img: Option<&'a Image>,
}

fn color_from_hex(hex: &str, fallback: (u8, u8, u8)) -> rgb::Color {
    let (r, g, b) = parse_hex_rgb(hex).unwrap_or(fallback);
    rgb::Color::new(r, g, b)
}

fn fill_solid(color: rgb::Color, alpha: f32) -> Option<Fill> {
    Some(Fill {
        paint: color.into(),
        opacity: NormalizedF32::new(alpha.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE),
        rule: FillRule::NonZero,
    })
}

fn stroke_solid(spec: StrokeSpec) -> Option<Stroke> {
    Some(Stroke {
        paint: spec.color.into(),
        width: mm(spec.width_mm),
        miter_limit: 4.0,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        opacity: NormalizedF32::new(spec.alpha.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE),
        dash: if spec.dashed {
            Some(StrokeDash {
                array: vec![mm(1.5), mm(1.2)],
                offset: 0.0,
            })
        } else {
            None
        },
    })
}

fn draw_rect_fill(surface: &mut Surface<'_>, r: RectMm, color: rgb::Color, alpha: f32) {
    let Some(rect) = Rect::from_xywh(mm(r.x), mm(r.y), mm(r.w), mm(r.h)) else {
        return;
    };
    let mut pb = PathBuilder::new();
    pb.push_rect(rect);
    if let Some(path) = pb.finish() {
        surface.set_fill(fill_solid(color, alpha));
        surface.set_stroke(None);
        surface.draw_path(&path);
    }
}

fn draw_rect_stroke(surface: &mut Surface<'_>, r: RectMm, spec: StrokeSpec) {
    let Some(rect) = Rect::from_xywh(mm(r.x), mm(r.y), mm(r.w), mm(r.h)) else {
        return;
    };
    let mut pb = PathBuilder::new();
    pb.push_rect(rect);
    if let Some(path) = pb.finish() {
        surface.set_fill(None);
        surface.set_stroke(stroke_solid(spec));
        surface.draw_path(&path);
    }
}

fn draw_line(
    surface: &mut Surface<'_>,
    p1: (f32, f32),
    p2: (f32, f32),
    spec: StrokeSpec,
) {
    let mut pb = PathBuilder::new();
    pb.move_to(mm(p1.0), mm(p1.1));
    pb.line_to(mm(p2.0), mm(p2.1));
    if let Some(path) = pb.finish() {
        surface.set_fill(None);
        surface.set_stroke(stroke_solid(spec));
        surface.draw_path(&path);
    }
}

fn draw_text_line(
    surface: &mut Surface<'_>,
    font: &Font,
    pos_mm: (f32, f32),
    size_pt: f32,
    color: rgb::Color,
    text: &str,
) {
    if text.trim().is_empty() {
        return;
    }
    surface.set_fill(fill_solid(color, 1.0));
    surface.set_stroke(None);
    surface.draw_text(
        Point::from_xy(mm(pos_mm.0), mm(pos_mm.1)),
        font.clone(),
        size_pt,
        text,
        false,
        TextDirection::Auto,
    );
}

fn store_display_name(store: StoreKind) -> &'static str {
    match store {
        StoreKind::Steam => "STEAM",
        StoreKind::Gog => "GOG.COM",
        StoreKind::Epic => "EPIC GAMES",
        StoreKind::Amazon => "AMAZON GAMES",
        StoreKind::Ea => "EA GAMES",
        StoreKind::Ubisoft => "UBISOFT",
        StoreKind::Xbox => "XBOX",
        StoreKind::Playstation => "PLAYSTATION",
        StoreKind::Manual => "DRM-FREE",
    }
}

fn format_bytes_human(bytes: u64) -> String {
    if bytes == 0 {
        return "—".to_owned();
    }
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx + 1 < UNITS.len() {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.2} {}", UNITS[idx])
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        text.to_owned()
    } else {
        let mut s: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

fn wrap_text(text: &str, max_chars_per_line: usize, max_lines: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let wlen = word.chars().count();
        let clen = current.chars().count();
        if !current.is_empty() && clen + 1 + wlen > max_chars_per_line {
            lines.push(current);
            current = String::new();
            if lines.len() >= max_lines {
                break;
            }
        }
        if !current.is_empty() {
            current.push(' ');
        }
        if wlen > max_chars_per_line {
            current.push_str(&truncate_chars(word, max_chars_per_line));
        } else {
            current.push_str(word);
        }
    }
    if !current.is_empty() && lines.len() < max_lines {
        lines.push(current);
    }
    if lines.len() == max_lines {
        if let Some(last) = lines.last_mut() {
            if last.chars().count() > max_chars_per_line.saturating_sub(1) {
                *last = truncate_chars(last, max_chars_per_line);
            }
        }
    }
    lines
}

fn load_krilla_image(path: &Path) -> Option<Image> {
    if !path.is_file() {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        if let Ok(img) = Image::from_png(bytes.clone().into(), true) {
            return Some(img);
        }
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        if let Ok(img) = Image::from_jpeg(bytes.clone().into(), true) {
            return Some(img);
        }
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        if let Ok(img) = Image::from_webp(bytes.clone().into(), true) {
            return Some(img);
        }
    }
    let dyn_img = image::load_from_memory(&bytes).ok()?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some(Image::from_rgba8(rgba.into_raw(), w, h))
}

fn draw_image_cover_clipped(
    surface: &mut Surface<'_>,
    image: &Image,
    r: RectMm,
    zoom: f32,
    offset_mm: (f32, f32),
) {
    let Some(clip_rect) = Rect::from_xywh(mm(r.x), mm(r.y), mm(r.w), mm(r.h)) else {
        return;
    };
    let mut pb = PathBuilder::new();
    pb.push_rect(clip_rect);
    let Some(clip_path) = pb.finish() else {
        return;
    };
    let (iw, ih) = image.size();
    if iw == 0 || ih == 0 {
        return;
    }
    let box_w_pt = mm(r.w);
    let box_h_pt = mm(r.h);
    let img_aspect = iw as f32 / ih as f32;
    let box_aspect = box_w_pt / box_h_pt;
    let zoom_clamped = zoom.clamp(0.5, 3.0);

    let (draw_w, draw_h) = if img_aspect > box_aspect {
        let h = box_h_pt * zoom_clamped;
        (h * img_aspect, h)
    } else {
        let w = box_w_pt * zoom_clamped;
        (w, w / img_aspect)
    };

    let origin_x = mm(r.x) + (box_w_pt - draw_w) * 0.5 + mm(offset_mm.0);
    let origin_y = mm(r.y) + (box_h_pt - draw_h) * 0.5 + mm(offset_mm.1);

    surface.push_clip_path(&clip_path, &FillRule::NonZero);
    surface.push_transform(&Transform::from_translate(origin_x, origin_y));
    if let Some(size) = Size::from_wh(draw_w, draw_h) {
        surface.draw_image(image.clone(), size);
    }
    surface.pop();
    surface.pop();
}

fn draw_image_contain(surface: &mut Surface<'_>, image: &Image, r: RectMm) {
    let (iw, ih) = image.size();
    if iw == 0 || ih == 0 {
        return;
    }
    let scale = (mm(r.w) / iw as f32).min(mm(r.h) / ih as f32);
    let draw_w = iw as f32 * scale;
    let draw_h = ih as f32 * scale;
    let tx = mm(r.x);
    let ty = mm(r.y) + (mm(r.h) - draw_h) * 0.5;
    surface.push_transform(&Transform::from_translate(tx, ty));
    if let Some(size) = Size::from_wh(draw_w, draw_h) {
        surface.draw_image(image.clone(), size);
    }
    surface.pop();
}

fn draw_qr_vector(surface: &mut Surface<'_>, payload: &str, x_mm: f32, y_mm: f32, size_mm: f32) {
    let Ok(qr) = generate_qr_matrix(payload) else {
        return;
    };
    draw_rect_fill(
        surface,
        RectMm {
            x: x_mm,
            y: y_mm,
            w: size_mm,
            h: size_mm,
        },
        rgb::Color::new(248, 250, 252),
        1.0,
    );
    let pad = 1.2_f32;
    let inner = (size_mm - pad * 2.0).max(2.0);
    let mod_size = inner / qr.side as f32;
    let dark = rgb::Color::new(9, 10, 13);

    for row in 0..qr.side {
        for col in 0..qr.side {
            if qr.modules[row * qr.side + col] {
                draw_rect_fill(
                    surface,
                    RectMm {
                        x: x_mm + pad + col as f32 * mod_size,
                        y: y_mm + pad + row as f32 * mod_size,
                        w: mod_size * 1.02,
                        h: mod_size * 1.02,
                    },
                    dark,
                    1.0,
                );
            }
        }
    }
}

struct PaletteColors {
    surface: rgb::Color,
    surface_alt: rgb::Color,
    accent: rgb::Color,
    text_primary: rgb::Color,
    text_muted: rgb::Color,
    badge_bg: rgb::Color,
    badge_text: rgb::Color,
}

impl From<&BoxArtPalette> for PaletteColors {
    fn from(p: &BoxArtPalette) -> Self {
        let fb = preset_palette(super::model::PaletteMode::TactileObsidian, None);
        Self {
            surface: color_from_hex(&p.surface, parse_hex_rgb(&fb.surface).unwrap_or((9, 10, 13))),
            surface_alt: color_from_hex(
                &p.surface_alt,
                parse_hex_rgb(&fb.surface_alt).unwrap_or((17, 19, 24)),
            ),
            accent: color_from_hex(&p.accent, parse_hex_rgb(&fb.accent).unwrap_or((245, 158, 11))),
            text_primary: color_from_hex(
                &p.text_primary,
                parse_hex_rgb(&fb.text_primary).unwrap_or((243, 245, 248)),
            ),
            text_muted: color_from_hex(
                &p.text_muted,
                parse_hex_rgb(&fb.text_muted).unwrap_or((156, 163, 175)),
            ),
            badge_bg: color_from_hex(
                &p.badge_bg,
                parse_hex_rgb(&fb.badge_bg).unwrap_or((245, 158, 11)),
            ),
            badge_text: color_from_hex(
                &p.badge_text,
                parse_hex_rgb(&fb.badge_text).unwrap_or((9, 10, 13)),
            ),
        }
    }
}

fn draw_crop_marks_and_ruler(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>) {
    let mark_color = rgb::Color::new(50, 56, 68);
    let mark_stroke = StrokeSpec {
        color: mark_color,
        width_mm: 0.22,
        alpha: 0.9,
        dashed: false,
    };

    if ctx.design.show_bleed_and_crop_marks {
        let x0 = ctx.geom.origin_x_mm;
        let y0 = ctx.geom.origin_y_mm;
        let x1 = x0 + ctx.geom.trim_width_mm;
        let y1 = y0 + ctx.geom.trim_height_mm;
        let b = ctx.geom.bleed_mm;
        let len = 4.5_f32;
        for (cx, sx) in [(x0, -1.0_f32), (x1, 1.0_f32)] {
            for (cy, sy) in [(y0, -1.0_f32), (y1, 1.0_f32)] {
                draw_line(
                    surface,
                    (cx + sx * (b + 1.0), cy),
                    (cx + sx * (b + 1.0 + len), cy),
                    mark_stroke,
                );
                draw_line(
                    surface,
                    (cx, cy + sy * (b + 1.0)),
                    (cx, cy + sy * (b + 1.0 + len)),
                    mark_stroke,
                );
            }
        }
    }

    if ctx.design.show_calibration_ruler {
        let rx = 12.0_f32;
        let ry = ctx.geom.page_height_mm - 9.0;
        let ruler_stroke = StrokeSpec {
            color: mark_color,
            width_mm: 0.26,
            alpha: 0.85,
            dashed: false,
        };
        draw_line(surface, (rx, ry), (rx + 50.0, ry), ruler_stroke);
        for tick in (0..=50).step_by(10) {
            let tx = rx + tick as f32;
            let th = if tick % 50 == 0 { 2.8 } else { 1.8 };
            draw_line(surface, (tx, ry - th), (tx, ry), ruler_stroke);
            draw_text_line(
                surface,
                &ctx.fonts.mono,
                (tx - 1.5, ry + 3.2),
                5.5,
                mark_color,
                &format!("{tick}"),
            );
        }
        draw_text_line(
            surface,
            &ctx.fonts.mono,
            (rx + 53.0, ry + 0.8),
            6.0,
            mark_color,
            &format!(
                "mm · 100% Scale Calibration · ColdShelf Studio ({})",
                ctx.design.catalog_number
            ),
        );
    }
}

fn draw_front_panel(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>, r: RectMm) {
    let header_h = if ctx.design.front_style == FrontCoverStyle::HeaderBand {
        11.5_f32
    } else {
        0.0
    };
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
                y: r.y + header_h - 0.8,
                w: r.w,
                h: 0.8,
            },
            ctx.pal.accent,
            1.0,
        );
        draw_text_line(
            surface,
            &ctx.fonts.bold,
            (r.x + 5.0, r.y + 7.4),
            8.0,
            ctx.pal.accent,
            "COLDSHELF PHYSICAL ARCHIVE",
        );
        if ctx.design.show_store_badge {
            draw_text_line(
                surface,
                &ctx.fonts.mono,
                (r.x + r.w - 28.0, r.y + 7.4),
                7.0,
                ctx.pal.text_primary,
                store_display_name(ctx.design.store),
            );
        }
    }

    let art = RectMm {
        x: r.x,
        y: r.y + header_h,
        w: r.w,
        h: r.h - header_h,
    };
    draw_rect_fill(surface, art, ctx.pal.surface, 1.0);

    if let Some(img) = ctx.cover_img {
        draw_image_cover_clipped(
            surface,
            img,
            art,
            ctx.design.cover_zoom,
            (ctx.design.cover_offset_x, ctx.design.cover_offset_y),
        );
        draw_rect_fill(
            surface,
            RectMm {
                x: r.x,
                y: r.y + r.h - 22.0,
                w: r.w,
                h: 22.0,
            },
            rgb::Color::new(9, 10, 13),
            0.72,
        );
    } else {
        let placeholder = RectMm {
            x: r.x + 6.0,
            y: art.y + 8.0,
            w: r.w - 12.0,
            h: art.h - 32.0,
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
                w: 2.5,
                ..placeholder
            },
            ctx.pal.accent,
            0.85,
        );
        draw_text_line(
            surface,
            &ctx.fonts.bold,
            (r.x + 12.0, art.y + 26.0),
            17.0,
            ctx.pal.text_primary,
            &truncate_chars(&ctx.design.title, 22),
        );
        if let Some(ref dev) = ctx.design.developer {
            draw_text_line(
                surface,
                &ctx.fonts.regular,
                (r.x + 12.0, art.y + 34.0),
                9.0,
                ctx.pal.text_muted,
                &truncate_chars(dev, 34),
            );
        }
    }

    if let Some(logo) = ctx.logo_img {
        draw_image_contain(
            surface,
            logo,
            RectMm {
                x: r.x + 6.0,
                y: r.y + r.h - 38.0,
                w: (r.w - 14.0).min(68.0),
                h: 18.0,
            },
        );
    }

    let badge_w = 24.0_f32;
    let footer_y = r.y + r.h - 18.0;
    if ctx.design.show_store_badge {
        draw_rect_fill(
            surface,
            RectMm {
                x: r.x + 5.0,
                y: footer_y + 2.0,
                w: badge_w,
                h: 5.5,
            },
            ctx.pal.badge_bg,
            0.95,
        );
        draw_text_line(
            surface,
            &ctx.fonts.bold,
            (r.x + 6.8, footer_y + 5.8),
            6.5,
            ctx.pal.badge_text,
            store_display_name(ctx.design.store),
        );
    }
    if ctx.design.show_catalog_number {
        draw_text_line(
            surface,
            &ctx.fonts.mono,
            (r.x + r.w - 22.0, footer_y + 6.0),
            7.5,
            ctx.pal.accent,
            &ctx.design.catalog_number,
        );
    }

    draw_text_line(
        surface,
        &ctx.fonts.bold,
        (r.x + 5.0, r.y + r.h - 6.5),
        10.5,
        rgb::Color::new(245, 247, 250),
        &truncate_chars(&ctx.design.title, 30),
    );
    if let Some(sub) = ctx
        .design
        .subtitle
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        draw_text_line(
            surface,
            &ctx.fonts.regular,
            (r.x + 5.0, r.y + r.h - 2.6),
            6.8,
            rgb::Color::new(209, 213, 219),
            &truncate_chars(sub, 44),
        );
    }
}

fn draw_spine_panel(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>, r: RectMm) {
    draw_rect_fill(surface, r, ctx.pal.surface_alt, 1.0);
    draw_rect_fill(
        surface,
        RectMm { h: 2.2, ..r },
        ctx.pal.accent,
        1.0,
    );

    draw_text_line(
        surface,
        &ctx.fonts.mono,
        (r.x + 2.2, r.y + 8.5),
        5.5,
        ctx.pal.accent,
        "CS",
    );

    if ctx.design.show_catalog_number {
        draw_text_line(
            surface,
            &ctx.fonts.mono,
            (r.x + 1.8, r.y + 15.0),
            5.2,
            ctx.pal.text_muted,
            &truncate_chars(&ctx.design.catalog_number, 6),
        );
    }

    let spine_font = if ctx.design.spine_title_bold {
        &ctx.fonts.bold
    } else {
        &ctx.fonts.regular
    };
    let text_anchor_y = match ctx.design.spine_alignment {
        SpineAlignment::Top => r.y + 24.0,
        SpineAlignment::Center => r.y + r.h * 0.27,
    };
    let cx = mm(r.x + r.w * 0.5 - 1.2);
    let cy = mm(text_anchor_y);
    surface.push_transform(&Transform::from_rotate_at(90.0, cx, cy));
    surface.set_fill(fill_solid(ctx.pal.text_primary, 1.0));
    surface.draw_text(
        Point::from_xy(cx, cy),
        spine_font.clone(),
        8.5,
        &truncate_chars(&ctx.design.title, 38),
        false,
        TextDirection::Auto,
    );
    surface.pop();

    if ctx.design.show_store_badge {
        draw_rect_fill(
            surface,
            RectMm {
                x: r.x + 2.0,
                y: r.y + r.h - 14.0,
                w: r.w - 4.0,
                h: 5.0,
            },
            ctx.pal.badge_bg,
            1.0,
        );
        draw_text_line(
            surface,
            &ctx.fonts.bold,
            (r.x + 2.6, r.y + r.h - 10.4),
            4.8,
            ctx.pal.badge_text,
            &truncate_chars(store_display_name(ctx.design.store), 6),
        );
    }
    draw_text_line(
        surface,
        &ctx.fonts.mono,
        (r.x + 2.2, r.y + r.h - 3.5),
        5.5,
        ctx.pal.text_muted,
        &format!("{}/{}", ctx.design.volume_index, ctx.design.total_volumes),
    );
}

fn draw_back_panel(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>, r: RectMm) {
    draw_rect_fill(surface, r, ctx.pal.surface, 1.0);
    let pad = 7.0_f32;
    let inner_w = r.w - pad * 2.0;
    let mut cursor_y = r.y + pad;

    if ctx.design.show_hero_strip {
        let hero_h = (r.h * 0.25).clamp(24.0, 44.0);
        let hero_rect = RectMm {
            x: r.x + pad,
            y: cursor_y,
            w: inner_w,
            h: hero_h,
        };
        draw_rect_fill(surface, hero_rect, ctx.pal.surface_alt, 1.0);
        if let Some(hero) = ctx.hero_img {
            draw_image_cover_clipped(
                surface,
                hero,
                hero_rect,
                ctx.design.hero_zoom,
                (ctx.design.hero_offset_x, ctx.design.hero_offset_y),
            );
            draw_rect_fill(
                surface,
                RectMm {
                    x: hero_rect.x,
                    y: cursor_y + hero_h - 10.0,
                    w: inner_w,
                    h: 10.0,
                },
                ctx.pal.surface,
                0.78,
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
        draw_text_line(
            surface,
            &ctx.fonts.bold,
            (r.x + pad + 3.0, cursor_y + hero_h - 3.0),
            10.0,
            ctx.pal.text_primary,
            &truncate_chars(&ctx.design.title, 34),
        );
        cursor_y += hero_h + 5.0;
    } else {
        draw_text_line(
            surface,
            &ctx.fonts.bold,
            (r.x + pad, cursor_y + 8.0),
            12.0,
            ctx.pal.text_primary,
            &truncate_chars(&ctx.design.title, 32),
        );
        cursor_y += 12.0;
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
    if !meta_parts.is_empty() {
        draw_text_line(
            surface,
            &ctx.fonts.mono,
            (r.x + pad, cursor_y + 3.5),
            6.8,
            ctx.pal.accent,
            &truncate_chars(&meta_parts.join(" · "), 56),
        );
        cursor_y += 7.5;
    }

    if ctx.design.show_description {
        let synopsis = ctx
            .design
            .description
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Offline self-contained ColdShelf preservation edition verified with BLAKE3 and Reed-Solomon parity.");
        let lines = wrap_text(synopsis, 56, 6);
        for line in lines {
            draw_text_line(
                surface,
                &ctx.fonts.regular,
                (r.x + pad, cursor_y + 3.5),
                7.2,
                ctx.pal.text_primary,
                &line,
            );
            cursor_y += 4.3;
        }
        cursor_y += 4.0;
    }

    let bottom_block_y = r.y + r.h - pad - 42.0;
    let table_y = cursor_y.max(bottom_block_y - 16.0).min(bottom_block_y);
    let qr_size = if ctx.design.show_qr_code { 24.0 } else { 0.0 };
    let table_w = if ctx.design.show_qr_code {
        inner_w - qr_size - 4.0
    } else {
        inner_w
    };

    if ctx.design.show_specs_table {
        let box_rect = RectMm {
            x: r.x + pad,
            y: table_y,
            w: table_w,
            h: (r.y + r.h - pad) - table_y,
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
        let mut ry = table_y + 6.0;
        for (k, v) in rows {
            if ry > r.y + r.h - pad - 2.0 {
                break;
            }
            draw_text_line(
                surface,
                &ctx.fonts.mono,
                (r.x + pad + 3.0, ry),
                5.8,
                ctx.pal.accent,
                k,
            );
            draw_text_line(
                surface,
                &ctx.fonts.mono,
                (r.x + pad + 24.0, ry),
                5.8,
                ctx.pal.text_primary,
                &truncate_chars(v, 32),
            );
            ry += 5.2;
        }
    }

    if ctx.design.show_qr_code {
        let qx = r.x + inner_w + pad - qr_size;
        let qy = r.y + r.h - pad - qr_size - 4.0;
        draw_qr_vector(surface, &ctx.design.qr_payload, qx, qy, qr_size);
        draw_text_line(
            surface,
            &ctx.fonts.mono,
            (qx, qy + qr_size + 3.4),
            5.0,
            ctx.pal.text_muted,
            "VERIFY / MANIFEST",
        );
    }
}

fn trim_border() -> StrokeSpec {
    StrokeSpec {
        color: rgb::Color::new(90, 98, 112),
        width_mm: 0.24,
        alpha: 0.85,
        dashed: false,
    }
}

fn fold_guide() -> StrokeSpec {
    StrokeSpec {
        color: rgb::Color::new(245, 158, 11),
        width_mm: 0.25,
        alpha: 0.85,
        dashed: true,
    }
}

fn render_full_wrap_pdf(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>) {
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

fn render_cd_jewel_pdf(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>) {
    let front_size = 120.0_f32;
    let front_x = (ctx.geom.page_width_mm - front_size) * 0.5;
    let front_y = 18.0_f32;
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
    let tray_y = 150.0_f32;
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

fn render_game_card_pdf(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>) {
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

fn render_papercraft_insert_pdf(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>) {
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
    draw_text_line(
        surface,
        &ctx.fonts.bold,
        (cx + 6.0, y0 + 12.0),
        8.0,
        ctx.pal.accent,
        "PHYSICAL HOLDER TRAY",
    );
    draw_text_line(
        surface,
        &ctx.fonts.mono,
        (cx + 6.0, y0 + 18.0),
        6.0,
        ctx.pal.text_muted,
        "Cut along dashed slots for USB/MicroSD",
    );

    let slot_stroke = StrokeSpec {
        color: ctx.pal.accent,
        width_mm: 0.35,
        alpha: 0.9,
        dashed: true,
    };
    let sd_x = cx + (center_w - 22.0) * 0.5;
    let sd_y = y0 + 28.0;
    draw_rect_stroke(
        surface,
        RectMm {
            x: sd_x,
            y: sd_y,
            w: 22.0,
            h: 22.0,
        },
        slot_stroke,
    );
    draw_text_line(
        surface,
        &ctx.fonts.mono,
        (sd_x + 3.0, sd_y + 12.0),
        6.0,
        ctx.pal.text_primary,
        "MICROSD",
    );

    let usb_x = cx + (center_w - 20.0) * 0.5;
    let usb_y = y0 + 62.0;
    draw_rect_stroke(
        surface,
        RectMm {
            x: usb_x,
            y: usb_y,
            w: 20.0,
            h: 56.0,
        },
        slot_stroke,
    );
    draw_text_line(
        surface,
        &ctx.fonts.mono,
        (usb_x + 2.5, usb_y + 29.0),
        6.0,
        ctx.pal.text_primary,
        "USB VAULT",
    );

    draw_text_line(
        surface,
        &ctx.fonts.mono,
        (cx + 8.0, y0 + h - 8.0),
        6.0,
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

fn render_sticker_sheet_pdf(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>) {
    let x0 = ctx.geom.origin_x_mm;
    let y0 = ctx.geom.origin_y_mm;
    draw_text_line(
        surface,
        &ctx.fonts.bold,
        (x0, y0 - 4.0),
        10.0,
        rgb::Color::new(24, 27, 34),
        &format!(
            "ColdShelf Label Sheet — {} ({})",
            ctx.design.title, ctx.design.catalog_number
        ),
    );

    let labels = [
        ("USB SPINE LABEL A", x0, y0 + 4.0, 82.0, 34.0),
        ("USB SPINE LABEL B", x0 + 92.0, y0 + 4.0, 82.0, 34.0),
        ("MICROSD ADAPTER A", x0, y0 + 48.0, 52.0, 34.0),
        ("MICROSD ADAPTER B", x0 + 60.0, y0 + 48.0, 52.0, 34.0),
        ("DISC / CASE SEAL A", x0, y0 + 92.0, 174.0, 60.0),
        ("DISC / CASE SEAL B", x0, y0 + 162.0, 174.0, 60.0),
    ];

    let label_border = StrokeSpec {
        color: ctx.pal.accent,
        width_mm: 0.3,
        alpha: 0.85,
        dashed: false,
    };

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
        draw_text_line(
            surface,
            &ctx.fonts.mono,
            (lx + 6.0, ly + 8.0),
            5.8,
            ctx.pal.accent,
            kind,
        );
        draw_text_line(
            surface,
            &ctx.fonts.bold,
            (lx + 6.0, ly + 15.5),
            9.0,
            ctx.pal.text_primary,
            &truncate_chars(&ctx.design.title, if lw < 70.0 { 16 } else { 32 }),
        );
        draw_text_line(
            surface,
            &ctx.fonts.mono,
            (lx + 6.0, ly + 22.0),
            6.2,
            ctx.pal.text_muted,
            &format!(
                "{} · {} · v{} · Vol {}/{}",
                ctx.design.catalog_number,
                store_display_name(ctx.design.store),
                truncate_chars(&ctx.design.build_version, 10),
                ctx.design.volume_index,
                ctx.design.total_volumes
            ),
        );
        if lw >= 80.0 && ctx.design.show_qr_code {
            let qs = (lh - 8.0).min(24.0);
            draw_qr_vector(surface, &ctx.design.qr_payload, lx + lw - qs - 4.0, ly + 4.0, qs);
        }
    }
}

/// Renders a complete parametric `BoxArtDesign` into a 300 DPI UTF-8 vector A4 PDF using `krilla`.
pub fn generate_box_art_pdf(
    design: &BoxArtDesign,
    output_pdf_path: &Path,
) -> Result<BoxArtExportResult> {
    if design.title.trim().is_empty() {
        return Err(ColdShelfError::InvalidPath(
            "Title cannot be empty when generating PDF.".to_owned(),
        ));
    }

    if let Some(parent) = output_pdf_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let geom = template_geometry(design.template);
    let pal = PaletteColors::from(&design.palette);
    let fonts = load_fonts()?;

    let cover_img = design.cover_image_path.as_deref().and_then(load_krilla_image);
    let hero_img = design.hero_image_path.as_deref().and_then(load_krilla_image);
    let logo_img = design.logo_image_path.as_deref().and_then(load_krilla_image);

    let ctx = RenderCtx {
        fonts,
        design,
        geom: &geom,
        pal: &pal,
        cover_img: cover_img.as_ref(),
        hero_img: hero_img.as_ref(),
        logo_img: logo_img.as_ref(),
    };

    let mut document = Document::new();
    let page_settings = PageSettings::from_wh(mm(geom.page_width_mm), mm(geom.page_height_mm))
        .ok_or_else(|| ColdShelfError::InvalidPath("Invalid A4 PDF dimensions".to_owned()))?;
    let mut page = document.start_page_with(page_settings);
    let mut surface = page.surface();

    draw_rect_fill(
        &mut surface,
        RectMm {
            x: 0.0,
            y: 0.0,
            w: geom.page_width_mm,
            h: geom.page_height_mm,
        },
        rgb::Color::new(252, 252, 250),
        1.0,
    );

    match design.template {
        BoxArtTemplate::BlurayCase | BoxArtTemplate::DvdCase => render_full_wrap_pdf(&mut surface, &ctx),
        BoxArtTemplate::CdJewel => render_cd_jewel_pdf(&mut surface, &ctx),
        BoxArtTemplate::GameCard => render_game_card_pdf(&mut surface, &ctx),
        BoxArtTemplate::PapercraftInsert => render_papercraft_insert_pdf(&mut surface, &ctx),
        BoxArtTemplate::StickerSheet => render_sticker_sheet_pdf(&mut surface, &ctx),
    }

    draw_crop_marks_and_ruler(&mut surface, &ctx);

    surface.finish();
    page.finish();

    let pdf_bytes = document
        .finish()
        .map_err(|e| ColdShelfError::InvalidPath(format!("PDF serialization failed: {e:?}")))?;
    fs::write(output_pdf_path, &pdf_bytes)?;

    Ok(BoxArtExportResult {
        design_id: design
            .design_id
            .clone()
            .unwrap_or_else(|| Uuid::new_v4().to_string()),
        output_pdf_path: output_pdf_path.to_path_buf(),
        template: design.template,
        page_width_mm: geom.page_width_mm,
        page_height_mm: geom.page_height_mm,
        bytes_written: pdf_bytes.len() as u64,
        embedded_cover_image: cover_img.is_some(),
        embedded_hero_image: hero_img.is_some(),
        embedded_logo_image: logo_img.is_some(),
    })
}
