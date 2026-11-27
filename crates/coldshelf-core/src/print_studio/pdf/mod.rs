//! Pure-Rust UTF-8/Turkish vector A4 PDF renderer (`krilla` + embedded `dejavu` TrueType fonts).

mod cd_jewel;
mod fonts;
mod game_card;
mod panels;
mod papercraft;
mod primitives;
mod sticker_sheet;
mod wrap_case;

use super::model::{
    BoxArtDesign, BoxArtExportResult, BoxArtPalette, BoxArtTemplate, ImageSlotTransform,
    PaletteMode, TemplateGeometry,
};
use super::palette::{parse_hex_rgb, preset_palette};
use super::templates::template_geometry;
use crate::error::{ColdShelfError, Result};
use cd_jewel::render_cd_jewel_pdf;
use fonts::{load_fonts, FontBundle};
use game_card::render_game_card_pdf;
use krilla::color::rgb;
use krilla::image::Image;
use krilla::page::PageSettings;
use krilla::Document;
use papercraft::render_papercraft_insert_pdf;
use primitives::{
    color_from_hex, draw_crop_marks_and_ruler, draw_rect_fill, load_krilla_image_adjusted,
};
use std::fs;
use std::path::Path;
use sticker_sheet::render_sticker_sheet_pdf;
use uuid::Uuid;
use wrap_case::render_full_wrap_pdf;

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
    pub dashed: bool,
}

pub(crate) struct RenderCtx<'a> {
    pub fonts: &'a FontBundle,
    pub design: &'a BoxArtDesign,
    pub geom: &'a TemplateGeometry,
    pub pal: &'a PaletteColors,
    pub cover_img: Option<&'a Image>,
    pub hero_img: Option<&'a Image>,
    pub logo_img: Option<&'a Image>,
    pub back_bg_img: Option<&'a Image>,
    pub spine_img: Option<&'a Image>,
    pub screenshot_imgs: Vec<Option<Image>>,
}

pub(crate) struct PaletteColors {
    pub surface: rgb::Color,
    pub surface_alt: rgb::Color,
    pub accent: rgb::Color,
    pub text_primary: rgb::Color,
    pub text_muted: rgb::Color,
    pub badge_bg: rgb::Color,
    pub badge_text: rgb::Color,
}

impl From<&BoxArtPalette> for PaletteColors {
    fn from(p: &BoxArtPalette) -> Self {
        let fb = preset_palette(PaletteMode::TactileObsidian, None);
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

pub(crate) fn effective_cover_transform(design: &BoxArtDesign) -> ImageSlotTransform {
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

pub(crate) fn effective_hero_transform(design: &BoxArtDesign) -> ImageSlotTransform {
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

pub(crate) fn trim_border() -> StrokeSpec {
    StrokeSpec {
        color: rgb::Color::new(90, 98, 112),
        width_mm: 0.24,
        alpha: 0.85,
        dashed: false,
    }
}

pub(crate) fn fold_guide() -> StrokeSpec {
    StrokeSpec {
        color: rgb::Color::new(245, 158, 11),
        width_mm: 0.25,
        alpha: 0.85,
        dashed: true,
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
