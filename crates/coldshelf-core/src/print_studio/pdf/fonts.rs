//! TrueType/DejaVu font loading and UTF-8 text rendering helpers for `krilla`.

use super::{mm, PT_PER_MM};
use crate::error::{ColdShelfError, Result};
use crate::print_studio::scene::{SceneFontRole, SceneTextAlign};
use krilla::color::rgb;
use krilla::geom::{Point, Transform};
use krilla::num::NormalizedF32;
use krilla::paint::{Fill, FillRule};
use krilla::surface::Surface;
use krilla::text::{Font, TextDirection};
use std::sync::OnceLock;

pub(crate) struct FontBundle {
    pub regular: Font,
    pub bold: Font,
    pub mono: Font,
}

pub(crate) fn load_fonts() -> Result<&'static FontBundle> {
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

pub(crate) fn font_for_role(fonts: &FontBundle, role: SceneFontRole) -> &Font {
    match role {
        SceneFontRole::BodyRegular | SceneFontRole::Serif => &fonts.regular,
        SceneFontRole::BodyBold | SceneFontRole::Display => &fonts.bold,
        SceneFontRole::Mono => &fonts.mono,
    }
}

pub(crate) fn est_text_w_mm(text: &str, size_pt: f32) -> f32 {
    text.chars().count() as f32 * (size_pt / PT_PER_MM) * 0.56
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_scene_text(
    surface: &mut Surface<'_>,
    fonts: &FontBundle,
    x_mm: f32,
    y_mm: f32,
    text: &str,
    font_role: SceneFontRole,
    size_mm: f32,
    color: rgb::Color,
    opacity: f32,
    align: SceneTextAlign,
    rotation_deg: f32,
) {
    if text.trim().is_empty() {
        return;
    }
    let font = font_for_role(fonts, font_role);
    let size_pt = size_mm * PT_PER_MM;
    let w_mm = est_text_w_mm(text, size_pt);
    let draw_x_mm = match align {
        SceneTextAlign::Left => x_mm,
        SceneTextAlign::Center => x_mm - w_mm * 0.5,
        SceneTextAlign::Right => x_mm - w_mm,
    };

    let has_rot = rotation_deg.abs() > 0.05;
    if has_rot {
        surface.push_transform(&Transform::from_rotate_at(rotation_deg, mm(x_mm), mm(y_mm)));
    }
    surface.set_fill(Some(Fill {
        paint: color.into(),
        opacity: NormalizedF32::new(opacity.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE),
        rule: FillRule::NonZero,
    }));
    surface.set_stroke(None);
    surface.draw_text(
        Point::from_xy(mm(draw_x_mm), mm(y_mm)),
        font.clone(),
        size_pt,
        text,
        false,
        TextDirection::Auto,
    );
    if has_rot {
        surface.pop();
    }
}
