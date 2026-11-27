//! Thin `krilla` vector PDF painter driven 1:1 by `scene::build_box_art_scene`.

mod fonts;
mod primitives;

use super::model::{BoxArtDesign, BoxArtExportResult};
use super::scene::{
    build_box_art_scene, effective_cover_transform, effective_hero_transform, SceneBuildOptions,
    SceneFontRole, SceneImageSlot, ScenePrimitive, SceneTextAlign,
};
use crate::error::{ColdShelfError, Result};
use fonts::{draw_scene_text, load_fonts};
use krilla::color::rgb;
use krilla::image::Image;
use krilla::page::PageSettings;
use krilla::Document;
use primitives::{
    color_from_hex, draw_calibration_ruler_primitive, draw_circle_paint, draw_image_slot_clipped,
    draw_line, draw_polygon_paint, draw_qr_matrix, draw_rect_paint, draw_rounded_rect_paint,
    load_krilla_image_adjusted,
};
use std::fs;
use std::path::Path;
use uuid::Uuid;

pub(crate) const PT_PER_MM: f32 = 72.0 / 25.4;

pub(crate) fn mm(v: f32) -> f32 {
    v * PT_PER_MM
}

#[derive(Clone, Copy)]
pub(crate) struct RectMm {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct StrokeSpec {
    pub color: rgb::Color,
    pub width_mm: f32,
    pub alpha: f32,
    pub dash: Option<(f32, f32)>,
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
    let disc_img = design
        .disc_image_path
        .as_deref()
        .and_then(|p| load_krilla_image_adjusted(p, &design.disc_transform));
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

    let scene = build_box_art_scene(
        design,
        &SceneBuildOptions {
            include_print_marks: true,
            target_disc_only: false,
            has_cover_image: Some(cover_img.is_some()),
            has_hero_image: Some(hero_img.is_some()),
            has_logo_image: Some(logo_img.is_some()),
            has_back_bg_image: Some(back_bg_img.is_some()),
            has_spine_image: Some(spine_img.is_some()),
            has_disc_image: Some(disc_img.is_some()),
            screenshot_presence: screenshot_imgs.iter().map(Option::is_some).collect(),
        },
    );

    let mut document = Document::new();
    let page_settings = PageSettings::from_wh(mm(scene.width_mm), mm(scene.height_mm))
        .ok_or_else(|| ColdShelfError::InvalidPath("Invalid A4 PDF dimensions".to_owned()))?;
    let mut page = document.start_page_with(page_settings);
    let mut surface = page.surface();

    let resolve_slot_img = |slot: SceneImageSlot| -> Option<&Image> {
        match slot {
            SceneImageSlot::Cover => cover_img.as_ref(),
            SceneImageSlot::Hero => hero_img.as_ref(),
            SceneImageSlot::Logo => logo_img.as_ref(),
            SceneImageSlot::BackBg => back_bg_img.as_ref(),
            SceneImageSlot::Spine => spine_img.as_ref(),
            SceneImageSlot::Disc => disc_img.as_ref(),
            SceneImageSlot::Screenshot0 => screenshot_imgs.first().and_then(|o| o.as_ref()),
            SceneImageSlot::Screenshot1 => screenshot_imgs.get(1).and_then(|o| o.as_ref()),
            SceneImageSlot::Screenshot2 => screenshot_imgs.get(2).and_then(|o| o.as_ref()),
        }
    };

    for prim in &scene.primitives {
        match prim {
            ScenePrimitive::Rect {
                x,
                y,
                w,
                h,
                fill,
                fill_opacity,
                stroke,
                stroke_width,
                stroke_opacity,
            } => {
                draw_rect_paint(
                    &mut surface,
                    RectMm {
                        x: *x,
                        y: *y,
                        w: *w,
                        h: *h,
                    },
                    fill.as_deref()
                        .map(|hex| (color_from_hex(hex, (9, 10, 13)), *fill_opacity)),
                    stroke.as_deref().map(|hex| StrokeSpec {
                        color: color_from_hex(hex, (90, 98, 112)),
                        width_mm: *stroke_width,
                        alpha: *stroke_opacity,
                        dash: None,
                    }),
                );
            }
            ScenePrimitive::RoundedRect {
                x,
                y,
                w,
                h,
                rx,
                ry,
                fill,
                fill_opacity,
                stroke,
                stroke_width,
                stroke_opacity,
            } => {
                draw_rounded_rect_paint(
                    &mut surface,
                    RectMm {
                        x: *x,
                        y: *y,
                        w: *w,
                        h: *h,
                    },
                    *rx,
                    *ry,
                    fill.as_deref()
                        .map(|hex| (color_from_hex(hex, (9, 10, 13)), *fill_opacity)),
                    stroke.as_deref().map(|hex| StrokeSpec {
                        color: color_from_hex(hex, (90, 98, 112)),
                        width_mm: *stroke_width,
                        alpha: *stroke_opacity,
                        dash: None,
                    }),
                );
            }
            ScenePrimitive::Circle {
                cx,
                cy,
                r,
                fill,
                fill_opacity,
                stroke,
                stroke_width,
                stroke_opacity,
            } => {
                draw_circle_paint(
                    &mut surface,
                    *cx,
                    *cy,
                    *r,
                    fill.as_deref()
                        .map(|hex| (color_from_hex(hex, (9, 10, 13)), *fill_opacity)),
                    stroke.as_deref().map(|hex| StrokeSpec {
                        color: color_from_hex(hex, (245, 158, 11)),
                        width_mm: *stroke_width,
                        alpha: *stroke_opacity,
                        dash: None,
                    }),
                );
            }
            ScenePrimitive::Line {
                x1,
                y1,
                x2,
                y2,
                stroke,
                stroke_width,
                opacity,
            } => {
                draw_line(
                    &mut surface,
                    (*x1, *y1),
                    (*x2, *y2),
                    StrokeSpec {
                        color: color_from_hex(stroke, (90, 98, 112)),
                        width_mm: *stroke_width,
                        alpha: *opacity,
                        dash: None,
                    },
                );
            }
            ScenePrimitive::DashedLine {
                x1,
                y1,
                x2,
                y2,
                stroke,
                stroke_width,
                opacity,
                dash_mm,
                gap_mm,
            } => {
                draw_line(
                    &mut surface,
                    (*x1, *y1),
                    (*x2, *y2),
                    StrokeSpec {
                        color: color_from_hex(stroke, (245, 158, 11)),
                        width_mm: *stroke_width,
                        alpha: *opacity,
                        dash: Some((*dash_mm, *gap_mm)),
                    },
                );
            }
            ScenePrimitive::Polygon {
                points,
                fill,
                fill_opacity,
                stroke,
                stroke_width,
                stroke_opacity,
            } => {
                draw_polygon_paint(
                    &mut surface,
                    points,
                    fill.as_deref()
                        .map(|hex| (color_from_hex(hex, (18, 21, 28)), *fill_opacity)),
                    stroke.as_deref().map(|hex| StrokeSpec {
                        color: color_from_hex(hex, (90, 98, 112)),
                        width_mm: *stroke_width,
                        alpha: *stroke_opacity,
                        dash: None,
                    }),
                );
            }
            ScenePrimitive::ClippedImage {
                slot,
                x,
                y,
                w,
                h,
                transform,
                default_fit_contain,
                ..
            } => {
                if let Some(img) = resolve_slot_img(*slot) {
                    draw_image_slot_clipped(
                        &mut surface,
                        img,
                        RectMm {
                            x: *x,
                            y: *y,
                            w: *w,
                            h: *h,
                        },
                        transform,
                        *default_fit_contain,
                    );
                }
            }
            ScenePrimitive::TextLine {
                x,
                y,
                text,
                font_role,
                size_mm,
                color,
                opacity,
                align,
                rotation_deg,
            } => {
                draw_scene_text(
                    &mut surface,
                    fonts,
                    *x,
                    *y,
                    text,
                    *font_role,
                    *size_mm,
                    color_from_hex(color, (243, 245, 248)),
                    *opacity,
                    *align,
                    *rotation_deg,
                );
            }
            ScenePrimitive::QrMatrix {
                x,
                y,
                size,
                side,
                modules,
                bg_color,
                fg_color,
            } => {
                draw_qr_matrix(
                    &mut surface,
                    *x,
                    *y,
                    *size,
                    *side,
                    modules,
                    color_from_hex(bg_color, (248, 250, 252)),
                    color_from_hex(fg_color, (9, 10, 13)),
                );
            }
            ScenePrimitive::StoreBadge {
                x,
                y,
                w,
                h,
                label,
                bg_color,
                text_color,
                font_size_mm,
            } => {
                draw_rect_paint(
                    &mut surface,
                    RectMm {
                        x: *x,
                        y: *y,
                        w: *w,
                        h: *h,
                    },
                    Some((color_from_hex(bg_color, (245, 158, 11)), 0.96)),
                    None,
                );
                draw_scene_text(
                    &mut surface,
                    fonts,
                    *x + *w * 0.5,
                    *y + *h * 0.72,
                    label,
                    SceneFontRole::BodyBold,
                    *font_size_mm,
                    color_from_hex(text_color, (9, 10, 13)),
                    1.0,
                    SceneTextAlign::Center,
                    0.0,
                );
            }
            ScenePrimitive::CalibrationRuler {
                x,
                y,
                length_mm,
                color,
                label,
                major_tick_mm,
                minor_tick_mm,
                label_offset_mm,
            } => {
                draw_calibration_ruler_primitive(
                    &mut surface,
                    fonts,
                    *x,
                    *y,
                    *length_mm,
                    color_from_hex(color, (50, 56, 68)),
                    label,
                    *major_tick_mm,
                    *minor_tick_mm,
                    *label_offset_mm,
                );
            }
            ScenePrimitive::CropMark {
                x,
                y,
                bleed_mm,
                arm_len_mm,
                sx,
                sy,
                color,
                stroke_width,
            } => {
                let mark_stroke = StrokeSpec {
                    color: color_from_hex(color, (50, 56, 68)),
                    width_mm: *stroke_width,
                    alpha: 0.9,
                    dash: None,
                };
                draw_line(
                    &mut surface,
                    (*x + *sx * (*bleed_mm + 1.0), *y),
                    (*x + *sx * (*bleed_mm + 1.0 + *arm_len_mm), *y),
                    mark_stroke,
                );
                draw_line(
                    &mut surface,
                    (*x, *y + *sy * (*bleed_mm + 1.0)),
                    (*x, *y + *sy * (*bleed_mm + 1.0 + *arm_len_mm)),
                    mark_stroke,
                );
            }
        }
    }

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
        page_width_mm: scene.width_mm,
        page_height_mm: scene.height_mm,
        bytes_written: pdf_bytes.len() as u64,
        embedded_cover_image: cover_img.is_some(),
        embedded_hero_image: hero_img.is_some(),
        embedded_logo_image: logo_img.is_some(),
    })
}
