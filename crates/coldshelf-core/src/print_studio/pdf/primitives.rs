//! Low-level `krilla` vector painting primitives driven directly by `BoxArtScene`.

use super::fonts::{draw_scene_text, FontBundle};
use super::{mm, RectMm, StrokeSpec};
use crate::print_studio::model::ImageSlotTransform;
use crate::print_studio::palette::parse_hex_rgb;
use crate::print_studio::scene::{SceneFontRole, SceneTextAlign};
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
        dash: if let Some((dash_mm, gap_mm)) = spec.dash {
            Some(StrokeDash {
                array: vec![mm(dash_mm), mm(gap_mm)],
                offset: 0.0,
            })
        } else {
            None
        },
    })
}

pub(crate) fn draw_rect_paint(
    surface: &mut Surface<'_>,
    r: RectMm,
    fill: Option<(rgb::Color, f32)>,
    stroke: Option<StrokeSpec>,
) {
    let Some(rect) = Rect::from_xywh(mm(r.x), mm(r.y), mm(r.w), mm(r.h)) else {
        return;
    };
    let mut pb = PathBuilder::new();
    pb.push_rect(rect);
    if let Some(path) = pb.finish() {
        surface.set_fill(fill.and_then(|(c, a)| fill_solid(c, a)));
        surface.set_stroke(stroke.and_then(stroke_solid));
        surface.draw_path(&path);
    }
}

pub(crate) fn draw_rounded_rect_paint(
    surface: &mut Surface<'_>,
    r: RectMm,
    rx_mm: f32,
    ry_mm: f32,
    fill: Option<(rgb::Color, f32)>,
    stroke: Option<StrokeSpec>,
) {
    if rx_mm <= 0.05 && ry_mm <= 0.05 {
        draw_rect_paint(surface, r, fill, stroke);
        return;
    }
    let rx = mm(rx_mm.min(r.w * 0.5));
    let ry = mm(ry_mm.min(r.h * 0.5));
    let x = mm(r.x);
    let y = mm(r.y);
    let w = mm(r.w);
    let h = mm(r.h);
    let k = 0.552_284_8_f32;
    let kx = rx * k;
    let ky = ry * k;

    let mut pb = PathBuilder::new();
    pb.move_to(x + rx, y);
    pb.line_to(x + w - rx, y);
    pb.cubic_to(x + w - rx + kx, y, x + w, y + ry - ky, x + w, y + ry);
    pb.line_to(x + w, y + h - ry);
    pb.cubic_to(
        x + w,
        y + h - ry + ky,
        x + w - rx + kx,
        y + h,
        x + w - rx,
        y + h,
    );
    pb.line_to(x + rx, y + h);
    pb.cubic_to(x + rx - kx, y + h, x, y + h - ry + ky, x, y + h - ry);
    pb.line_to(x, y + ry);
    pb.cubic_to(x, y + ry - ky, x + rx - kx, y, x + rx, y);
    pb.close();

    if let Some(path) = pb.finish() {
        surface.set_fill(fill.and_then(|(c, a)| fill_solid(c, a)));
        surface.set_stroke(stroke.and_then(stroke_solid));
        surface.draw_path(&path);
    }
}

pub(crate) fn draw_circle_paint(
    surface: &mut Surface<'_>,
    cx_mm: f32,
    cy_mm: f32,
    r_mm: f32,
    fill: Option<(rgb::Color, f32)>,
    stroke: Option<StrokeSpec>,
) {
    if r_mm <= 0.0 {
        return;
    }
    let cx = mm(cx_mm);
    let cy = mm(cy_mm);
    let r = mm(r_mm);
    let k = r * 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(cx + r, cy);
    pb.cubic_to(cx + r, cy + k, cx + k, cy + r, cx, cy + r);
    pb.cubic_to(cx - k, cy + r, cx - r, cy + k, cx - r, cy);
    pb.cubic_to(cx - r, cy - k, cx - k, cy - r, cx, cy - r);
    pb.cubic_to(cx + k, cy - r, cx + r, cy - k, cx + r, cy);
    pb.close();
    if let Some(path) = pb.finish() {
        surface.set_fill(fill.and_then(|(c, a)| fill_solid(c, a)));
        surface.set_stroke(stroke.and_then(stroke_solid));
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

pub(crate) fn draw_polygon_paint(
    surface: &mut Surface<'_>,
    pts: &[[f32; 2]],
    fill: Option<(rgb::Color, f32)>,
    stroke: Option<StrokeSpec>,
) {
    if pts.len() < 3 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(mm(pts[0][0]), mm(pts[0][1]));
    for p in &pts[1..] {
        pb.line_to(mm(p[0]), mm(p[1]));
    }
    pb.close();
    if let Some(path) = pb.finish() {
        surface.set_fill(fill.and_then(|(c, a)| fill_solid(c, a)));
        surface.set_stroke(stroke.and_then(stroke_solid));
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
    default_fit_contain: bool,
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
    let use_contain =
        t.fit_mode == "contain" || (default_fit_contain && t.fit_mode != "cover");

    let (draw_w, draw_h) = if use_contain {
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

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_qr_matrix(
    surface: &mut Surface<'_>,
    x_mm: f32,
    y_mm: f32,
    size_mm: f32,
    side: usize,
    modules: &[bool],
    bg: rgb::Color,
    fg: rgb::Color,
) {
    draw_rect_paint(
        surface,
        RectMm {
            x: x_mm,
            y: y_mm,
            w: size_mm,
            h: size_mm,
        },
        Some((bg, 1.0)),
        None,
    );
    if side == 0 {
        return;
    }
    let pad = 1.2_f32;
    let inner = (size_mm - pad * 2.0).max(2.0);
    let mod_size = inner / side as f32;

    for row in 0..side {
        for col in 0..side {
            if modules.get(row * side + col).copied().unwrap_or(false) {
                draw_rect_paint(
                    surface,
                    RectMm {
                        x: x_mm + pad + col as f32 * mod_size,
                        y: y_mm + pad + row as f32 * mod_size,
                        w: mod_size * 1.02,
                        h: mod_size * 1.02,
                    },
                    Some((fg, 1.0)),
                    None,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_calibration_ruler_primitive(
    surface: &mut Surface<'_>,
    fonts: &FontBundle,
    rx: f32,
    ry: f32,
    length_mm: f32,
    color: rgb::Color,
    label: &str,
    major_tick_mm: f32,
    minor_tick_mm: f32,
    label_offset_mm: f32,
) {
    let ruler_stroke = StrokeSpec {
        color,
        width_mm: 0.26,
        alpha: 0.85,
        dash: None,
    };
    draw_line(surface, (rx, ry), (rx + length_mm, ry), ruler_stroke);
    let step = 10;
    let end = length_mm.round() as i32;
    for tick in (0..=end).step_by(step) {
        let tx = rx + tick as f32;
        let th = if tick % 50 == 0 {
            major_tick_mm
        } else {
            minor_tick_mm
        };
        draw_line(surface, (tx, ry - th), (tx, ry), ruler_stroke);
        draw_scene_text(
            surface,
            fonts,
            tx - 1.2,
            ry + label_offset_mm,
            &format!("{tick}"),
            SceneFontRole::Mono,
            1.83,
            color,
            1.0,
            SceneTextAlign::Left,
            0.0,
        );
    }
    draw_scene_text(
        surface,
        fonts,
        rx + length_mm + 3.0,
        ry + 0.6,
        label,
        SceneFontRole::Mono,
        1.94,
        color,
        1.0,
        SceneTextAlign::Left,
        0.0,
    );
}
