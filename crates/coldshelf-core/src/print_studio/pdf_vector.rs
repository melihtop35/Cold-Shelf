use super::model::{
    BoxArtDesign, BoxArtExportResult, BoxArtPalette, BoxArtTemplate, FrontCoverStyle,
    ImageSlotTransform, SpineAlignment, TemplateGeometry,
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
    back_bg_img: Option<&'a Image>,
    spine_img: Option<&'a Image>,
    screenshot_imgs: Vec<Option<Image>>,
}

fn active_body_font<'a>(ctx: &'a RenderCtx<'a>, bold: bool) -> &'a Font {
    if ctx.design.font_family == "mono" {
        &ctx.fonts.mono
    } else if bold {
        &ctx.fonts.bold
    } else {
        &ctx.fonts.regular
    }
}

fn effective_cover_transform(design: &BoxArtDesign) -> ImageSlotTransform {
    let mut t = design.cover_transform.clone();
    if (t.zoom - 1.0).abs() < 0.001
        && t.offset_x.abs() < 0.001
        && t.offset_y.abs() < 0.001
        && ((design.cover_zoom - 1.0).abs() > 0.001
            || design.cover_offset_x.abs() > 0.001
            || design.cover_offset_y.abs() > 0.001)
    {
        t.zoom = design.cover_zoom;
        t.offset_x = design.cover_offset_x;
        t.offset_y = design.cover_offset_y;
    }
    t
}

fn effective_hero_transform(design: &BoxArtDesign) -> ImageSlotTransform {
    let mut t = design.hero_transform.clone();
    if (t.zoom - 1.0).abs() < 0.001
        && t.offset_x.abs() < 0.001
        && t.offset_y.abs() < 0.001
        && ((design.hero_zoom - 1.0).abs() > 0.001
            || design.hero_offset_x.abs() > 0.001
            || design.hero_offset_y.abs() > 0.001)
    {
        t.zoom = design.hero_zoom;
        t.offset_x = design.hero_offset_x;
        t.offset_y = design.hero_offset_y;
    }
    t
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

fn est_text_w_mm(text: &str, size_pt: f32) -> f32 {
    text.chars().count() as f32 * (size_pt / PT_PER_MM) * 0.56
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

fn draw_text_centered(
    surface: &mut Surface<'_>,
    font: &Font,
    center_x_mm: f32,
    baseline_y_mm: f32,
    size_pt: f32,
    color: rgb::Color,
    text: &str,
) {
    let x = center_x_mm - est_text_w_mm(text, size_pt) * 0.5;
    draw_text_line(surface, font, (x, baseline_y_mm), size_pt, color, text);
}

fn draw_text_right(
    surface: &mut Surface<'_>,
    font: &Font,
    right_x_mm: f32,
    baseline_y_mm: f32,
    size_pt: f32,
    color: rgb::Color,
    text: &str,
) {
    let x = right_x_mm - est_text_w_mm(text, size_pt);
    draw_text_line(surface, font, (x, baseline_y_mm), size_pt, color, text);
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

fn load_krilla_image_adjusted(path: &Path, t: &ImageSlotTransform) -> Option<Image> {
    let needs_pixel_fx = t.flip_x
        || t.flip_y
        || (t.brightness - 1.0).abs() > 0.02
        || (t.contrast - 1.0).abs() > 0.02
        || (t.saturation - 1.0).abs() > 0.02
        || (t.opacity - 1.0).abs() > 0.02;

    if !needs_pixel_fx {
        return load_krilla_image(path);
    }
    if !path.is_file() {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let mut dyn_img = image::load_from_memory(&bytes).ok()?;
    if t.flip_x {
        dyn_img = dyn_img.fliph();
    }
    if t.flip_y {
        dyn_img = dyn_img.flipv();
    }
    let mut rgba = dyn_img.to_rgba8();
    let bright = t.brightness.clamp(0.2, 2.5);
    let contrast = t.contrast.clamp(0.2, 2.5);
    let sat = t.saturation.clamp(0.0, 2.5);
    let alpha_mul = t.opacity.clamp(0.0, 1.0);

    for px in rgba.pixels_mut() {
        let mut r = px[0] as f32 / 255.0;
        let mut g = px[1] as f32 / 255.0;
        let mut b = px[2] as f32 / 255.0;
        // Brightness
        r *= bright;
        g *= bright;
        b *= bright;
        // Contrast around 0.5
        r = (r - 0.5) * contrast + 0.5;
        g = (g - 0.5) * contrast + 0.5;
        b = (b - 0.5) * contrast + 0.5;
        // Saturation
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        r = luma + (r - luma) * sat;
        g = luma + (g - luma) * sat;
        b = luma + (b - luma) * sat;

        px[0] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
        px[1] = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
        px[2] = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
        px[3] = ((px[3] as f32) * alpha_mul).round().clamp(0.0, 255.0) as u8;
    }
    let (w, h) = rgba.dimensions();
    Some(Image::from_rgba8(rgba.into_raw(), w, h))
}

fn draw_image_slot_clipped(
    surface: &mut Surface<'_>,
    image: &Image,
    r: RectMm,
    t: &ImageSlotTransform,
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
    let zoom_clamped = t.zoom.clamp(0.35, 3.5);

    let (draw_w, draw_h) = if t.fit_mode == "contain" {
        if img_aspect > box_aspect {
            let w = box_w_pt * zoom_clamped;
            (w, w / img_aspect)
        } else {
            let h = box_h_pt * zoom_clamped;
            (h * img_aspect, h)
        }
    } else if img_aspect > box_aspect {
        let h = box_h_pt * zoom_clamped;
        (h * img_aspect, h)
    } else {
        let w = box_w_pt * zoom_clamped;
        (w, w / img_aspect)
    };

    let center_x = mm(r.x) + box_w_pt * 0.5 + mm(t.offset_x);
    let center_y = mm(r.y) + box_h_pt * 0.5 + mm(t.offset_y);
    let origin_x = center_x - draw_w * 0.5;
    let origin_y = center_y - draw_h * 0.5;

    surface.push_clip_path(&clip_path, &FillRule::NonZero);
    if t.rotation_deg.abs() > 0.05 {
        surface.push_transform(&Transform::from_rotate_at(t.rotation_deg, center_x, center_y));
    }
    surface.push_transform(&Transform::from_translate(origin_x, origin_y));
    if let Some(size) = Size::from_wh(draw_w, draw_h) {
        surface.draw_image(image.clone(), size);
    }
    surface.pop();
    if t.rotation_deg.abs() > 0.05 {
        surface.pop();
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

fn crop_mark_boxes(geom: &TemplateGeometry) -> Vec<RectMm> {
    if geom.template == BoxArtTemplate::CdJewel {
        let front_x = (geom.page_width_mm - 120.0) * 0.5;
        let tray_x = (geom.page_width_mm - 150.0) * 0.5;
        vec![
            RectMm {
                x: front_x,
                y: geom.origin_y_mm,
                w: 120.0,
                h: 120.0,
            },
            RectMm {
                x: tray_x,
                y: geom.origin_y_mm + 134.0,
                w: 150.0,
                h: 118.0,
            },
        ]
    } else {
        vec![RectMm {
            x: geom.origin_x_mm,
            y: geom.origin_y_mm,
            w: geom.trim_width_mm,
            h: geom.trim_height_mm,
        }]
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
        let b = ctx.geom.bleed_mm;
        let len = 4.5_f32;
        for box_r in crop_mark_boxes(ctx.geom) {
            for (cx, sx) in [(box_r.x, -1.0_f32), (box_r.x + box_r.w, 1.0_f32)] {
                for (cy, sy) in [(box_r.y, -1.0_f32), (box_r.y + box_r.h, 1.0_f32)] {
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
    }

    if ctx.design.show_calibration_ruler {
        let rx = 12.0_f32;
        let ry = ctx.geom.page_height_mm - 5.5;
        let ruler_stroke = StrokeSpec {
            color: mark_color,
            width_mm: 0.26,
            alpha: 0.85,
            dashed: false,
        };
        draw_line(surface, (rx, ry), (rx + 50.0, ry), ruler_stroke);
        for tick in (0..=50).step_by(10) {
            let tx = rx + tick as f32;
            let th = if tick % 50 == 0 { 2.4 } else { 1.5 };
            draw_line(surface, (tx, ry - th), (tx, ry), ruler_stroke);
            draw_text_line(
                surface,
                &ctx.fonts.mono,
                (tx - 1.2, ry + 2.7),
                5.2,
                mark_color,
                &format!("{tick}"),
            );
        }
        draw_text_line(
            surface,
            &ctx.fonts.mono,
            (rx + 53.0, ry + 0.6),
            5.5,
            mark_color,
            &format!(
                "mm · 100% Scale Calibration · ColdShelf Studio ({})",
                ctx.design.catalog_number
            ),
        );
    }
}

fn draw_border_frame(surface: &mut Surface<'_>, frame: &str, accent: rgb::Color, r: RectMm) {
    match frame {
        "thin" => {
            draw_rect_stroke(
                surface,
                RectMm {
                    x: r.x + 2.5,
                    y: r.y + 2.5,
                    w: (r.w - 5.0).max(2.0),
                    h: (r.h - 5.0).max(2.0),
                },
                StrokeSpec {
                    color: accent,
                    width_mm: 0.35,
                    alpha: 0.85,
                    dashed: false,
                },
            );
        }
        "double" => {
            draw_rect_stroke(
                surface,
                RectMm {
                    x: r.x + 2.2,
                    y: r.y + 2.2,
                    w: (r.w - 4.4).max(2.0),
                    h: (r.h - 4.4).max(2.0),
                },
                StrokeSpec {
                    color: accent,
                    width_mm: 0.4,
                    alpha: 0.85,
                    dashed: false,
                },
            );
            draw_rect_stroke(
                surface,
                RectMm {
                    x: r.x + 3.8,
                    y: r.y + 3.8,
                    w: (r.w - 7.6).max(2.0),
                    h: (r.h - 7.6).max(2.0),
                },
                StrokeSpec {
                    color: accent,
                    width_mm: 0.2,
                    alpha: 0.55,
                    dashed: false,
                },
            );
        }
        "retro_corner" => {
            let m = 2.6_f32;
            let l = 8.0_f32;
            let spec = StrokeSpec {
                color: accent,
                width_mm: 0.55,
                alpha: 0.95,
                dashed: false,
            };
            for (cx, sx) in [(r.x + m, 1.0_f32), (r.x + r.w - m, -1.0_f32)] {
                for (cy, sy) in [(r.y + m, 1.0_f32), (r.y + r.h - m, -1.0_f32)] {
                    draw_line(surface, (cx, cy), (cx + sx * l, cy), spec);
                    draw_line(surface, (cx, cy), (cx, cy + sy * l), spec);
                }
            }
        }
        _ => {}
    }
}

fn draw_front_panel(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>, r: RectMm) {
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

fn draw_spine_panel(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>, r: RectMm) {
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

fn draw_back_pattern(surface: &mut Surface<'_>, pattern: &str, accent: rgb::Color, r: RectMm) {
    match pattern {
        "grid" => {
            let spec = StrokeSpec {
                color: accent,
                width_mm: 0.14,
                alpha: 0.14,
                dashed: false,
            };
            let mut x = r.x + 8.0;
            while x < r.x + r.w - 2.0 {
                draw_line(surface, (x, r.y), (x, r.y + r.h), spec);
                x += 8.0;
            }
            let mut y = r.y + 8.0;
            while y < r.y + r.h - 2.0 {
                draw_line(surface, (r.x, y), (r.x + r.w, y), spec);
                y += 8.0;
            }
        }
        "scanlines" => {
            let spec = StrokeSpec {
                color: accent,
                width_mm: 0.15,
                alpha: 0.12,
                dashed: false,
            };
            let mut y = r.y + 3.0;
            while y < r.y + r.h - 2.0 {
                draw_line(surface, (r.x, y), (r.x + r.w, y), spec);
                y += 3.0;
            }
        }
        "dots" => {
            let mut y = r.y + 6.0;
            while y < r.y + r.h - 4.0 {
                let mut x = r.x + 6.0;
                while x < r.x + r.w - 4.0 {
                    draw_rect_fill(
                        surface,
                        RectMm {
                            x,
                            y,
                            w: 0.5,
                            h: 0.5,
                        },
                        accent,
                        0.18,
                    );
                    x += 7.0;
                }
                y += 7.0;
            }
        }
        _ => {}
    }
}

fn draw_back_panel(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>, r: RectMm) {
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

    // Reserve Bottom Block First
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

fn render_sticker_sheet_pdf(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>) {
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

    let cover_t = effective_cover_transform(design);
    let hero_t = effective_hero_transform(design);
    let cover_img = design
        .cover_image_path
        .as_deref()
        .and_then(|p| load_krilla_image_adjusted(p, &cover_t));
    let hero_img = design
        .hero_image_path
        .as_deref()
        .and_then(|p| load_krilla_image_adjusted(p, &hero_t));
    let logo_img = design
        .logo_image_path
        .as_deref()
        .and_then(|p| load_krilla_image_adjusted(p, &design.logo_transform));
    let back_bg_img = design
        .back_bg_image_path
        .as_deref()
        .and_then(|p| load_krilla_image_adjusted(p, &design.back_bg_transform));
    let spine_img = design
        .spine_image_path
        .as_deref()
        .and_then(|p| load_krilla_image_adjusted(p, &design.spine_transform));
    let screenshot_imgs: Vec<Option<Image>> = design
        .screenshot_paths
        .iter()
        .take(3)
        .enumerate()
        .map(|(i, p)| {
            let tr = design
                .screenshot_transforms
                .get(i)
                .cloned()
                .unwrap_or_default();
            load_krilla_image_adjusted(p, &tr)
        })
        .collect();

    let ctx = RenderCtx {
        fonts,
        design,
        geom: &geom,
        pal: &pal,
        cover_img: cover_img.as_ref(),
        hero_img: hero_img.as_ref(),
        logo_img: logo_img.as_ref(),
        back_bg_img: back_bg_img.as_ref(),
        spine_img: spine_img.as_ref(),
        screenshot_imgs,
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
