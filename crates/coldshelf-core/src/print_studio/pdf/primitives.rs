//! Vector primitives, clipped image embedding, QR matrix drawing, crop marks, calibration ruler,
//! border frames, and background patterns.

use super::fonts::draw_text_line;
use super::{mm, RectMm, RenderCtx, StrokeSpec};
use crate::print_studio::model::{BoxArtTemplate, ImageSlotTransform, TemplateGeometry};
use crate::print_studio::palette::parse_hex_rgb;
use crate::print_studio::qr::generate_qr_matrix;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Rect, Size, Transform};
use krilla::image::Image;
use krilla::num::NormalizedF32;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke, StrokeDash};
use krilla::surface::Surface;
use std::fs;
use std::path::Path;

pub(crate) fn color_from_hex(hex: &str, fallback: (u8, u8, u8)) -> rgb::Color {
    let (r, g, b) = parse_hex_rgb(hex).unwrap_or(fallback);
    rgb::Color::new(r, g, b)
}

pub(crate) fn fill_solid(color: rgb::Color, alpha: f32) -> Option<Fill> {
    Some(Fill {
        paint: color.into(),
        opacity: NormalizedF32::new(alpha.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE),
        rule: FillRule::NonZero,
    })
}

pub(crate) fn stroke_solid(spec: StrokeSpec) -> Option<Stroke> {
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

pub(crate) fn draw_rect_fill(surface: &mut Surface<'_>, r: RectMm, color: rgb::Color, alpha: f32) {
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

pub(crate) fn draw_rect_stroke(surface: &mut Surface<'_>, r: RectMm, spec: StrokeSpec) {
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

pub(crate) fn draw_line(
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

pub(crate) fn draw_polygon_fill(
    surface: &mut Surface<'_>,
    pts: &[(f32, f32)],
    color: rgb::Color,
    alpha: f32,
) {
    if pts.len() < 3 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(mm(pts[0].0), mm(pts[0].1));
    for &(x, y) in &pts[1..] {
        pb.line_to(mm(x), mm(y));
    }
    pb.close();
    if let Some(path) = pb.finish() {
        surface.set_fill(fill_solid(color, alpha));
        surface.set_stroke(None);
        surface.draw_path(&path);
    }
}

pub(crate) fn draw_polygon_stroke(
    surface: &mut Surface<'_>,
    pts: &[(f32, f32)],
    spec: StrokeSpec,
) {
    if pts.len() < 3 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(mm(pts[0].0), mm(pts[0].1));
    for &(x, y) in &pts[1..] {
        pb.line_to(mm(x), mm(y));
    }
    pb.close();
    if let Some(path) = pb.finish() {
        surface.set_fill(None);
        surface.set_stroke(stroke_solid(spec));
        surface.draw_path(&path);
    }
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

pub(crate) fn load_krilla_image_adjusted(path: &Path, t: &ImageSlotTransform) -> Option<Image> {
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
        r *= bright;
        g *= bright;
        b *= bright;
        r = (r - 0.5) * contrast + 0.5;
        g = (g - 0.5) * contrast + 0.5;
        b = (b - 0.5) * contrast + 0.5;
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

pub(crate) fn draw_image_slot_clipped(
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

pub(crate) fn draw_qr_vector(
    surface: &mut Surface<'_>,
    payload: &str,
    x_mm: f32,
    y_mm: f32,
    size_mm: f32,
) {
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

pub(crate) fn draw_crop_marks_and_ruler(surface: &mut Surface<'_>, ctx: &RenderCtx<'_>) {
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

pub(crate) fn draw_border_frame(
    surface: &mut Surface<'_>,
    frame: &str,
    accent: rgb::Color,
    r: RectMm,
) {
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

pub(crate) fn draw_back_pattern(
    surface: &mut Surface<'_>,
    pattern: &str,
    accent: rgb::Color,
    r: RectMm,
) {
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
