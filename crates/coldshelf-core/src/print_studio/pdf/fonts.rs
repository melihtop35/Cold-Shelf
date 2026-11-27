//! TrueType/DejaVu font loading, UTF-8 text wrapping, measurement, and formatting helpers.

use super::{mm, RenderCtx, PT_PER_MM};
use crate::error::{ColdShelfError, Result};
use crate::model::StoreKind;
use krilla::color::rgb;
use krilla::geom::Point;
use krilla::paint::Fill;
use krilla::paint::FillRule;
use krilla::num::NormalizedF32;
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

pub(crate) fn active_body_font<'a>(ctx: &'a RenderCtx<'a>, bold: bool) -> &'a Font {
    if ctx.design.font_family == "mono" {
        &ctx.fonts.mono
    } else if bold {
        &ctx.fonts.bold
    } else {
        &ctx.fonts.regular
    }
}

pub(crate) fn est_text_w_mm(text: &str, size_pt: f32) -> f32 {
    text.chars().count() as f32 * (size_pt / PT_PER_MM) * 0.56
}

pub(crate) fn draw_text_line(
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
    surface.set_fill(Some(Fill {
        paint: color.into(),
        opacity: NormalizedF32::ONE,
        rule: FillRule::NonZero,
    }));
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

pub(crate) fn draw_text_centered(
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

pub(crate) fn draw_text_right(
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

pub(crate) fn store_display_name(store: StoreKind) -> &'static str {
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

pub(crate) fn format_bytes_human(bytes: u64) -> String {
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

pub(crate) fn truncate_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        text.to_owned()
    } else {
        let mut s: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

pub(crate) fn wrap_text(text: &str, max_chars_per_line: usize, max_lines: usize) -> Vec<String> {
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
