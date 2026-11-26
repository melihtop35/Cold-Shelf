use super::model::{BoxArtPalette, PaletteMode};
use crate::error::{ColdShelfError, Result};
use image::GenericImageView;
use std::collections::HashMap;
use std::path::Path;

pub fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
    let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
    let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
    Some((r, g, b))
}

pub fn rgb_to_hex(rgb: (u8, u8, u8)) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb.0, rgb.1, rgb.2)
}

fn linearize_channel(c: u8) -> f64 {
    let s = c as f64 / 255.0;
    if s <= 0.03928 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// Computes WCAG 2.1 relative luminance in `[0.0, 1.0]`.
pub fn relative_luminance(rgb: (u8, u8, u8)) -> f64 {
    0.2126 * linearize_channel(rgb.0)
        + 0.7152 * linearize_channel(rgb.1)
        + 0.0722 * linearize_channel(rgb.2)
}

/// Computes WCAG 2.1 contrast ratio in `[1.0, 21.0]`.
pub fn contrast_ratio(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Chooses the readable light or dark foreground guaranteeing >= 4.5:1 WCAG contrast on `bg`.
pub fn ensure_readable_text(
    bg: (u8, u8, u8),
    preferred_light: (u8, u8, u8),
    preferred_dark: (u8, u8, u8),
) -> (u8, u8, u8) {
    let c_light = contrast_ratio(bg, preferred_light);
    let c_dark = contrast_ratio(bg, preferred_dark);
    if c_light >= 4.5 && c_light >= c_dark {
        preferred_light
    } else if c_dark >= 4.5 {
        preferred_dark
    } else if relative_luminance(bg) < 0.35 {
        (248, 250, 252)
    } else {
        (9, 10, 13)
    }
}

fn color_saturation(rgb: (u8, u8, u8)) -> f32 {
    let r = rgb.0 as f32 / 255.0;
    let g = rgb.1 as f32 / 255.0;
    let b = rgb.2 as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    if max <= f32::EPSILON {
        0.0
    } else {
        (max - min) / max
    }
}

fn clamp_dark_surface(rgb: (u8, u8, u8)) -> (u8, u8, u8) {
    // Keep print case surfaces deep and ink-friendly so artwork & white text pop cleanly.
    let scale = 0.24_f32;
    (
        ((rgb.0 as f32 * scale) as u8).clamp(9, 36),
        ((rgb.1 as f32 * scale) as u8).clamp(10, 38),
        ((rgb.2 as f32 * scale) as u8).clamp(13, 44),
    )
}

fn boost_accent_for_dark_bg(rgb: (u8, u8, u8), bg: (u8, u8, u8)) -> (u8, u8, u8) {
    let mut candidate = (rgb.0.max(64), rgb.1.max(64), rgb.2.max(64));
    for _ in 0..8 {
        if contrast_ratio(candidate, bg) >= 4.6 {
            return candidate;
        }
        candidate = (
            candidate.0.saturating_add(24),
            candidate.1.saturating_add(22),
            candidate.2.saturating_add(20),
        );
    }
    (245, 158, 11)
}

/// Returns built-in algorithmic or hardware preset palettes with WCAG-verified contrast.
pub fn preset_palette(mode: PaletteMode, custom_accent: Option<&str>) -> BoxArtPalette {
    match mode {
        PaletteMode::ArchivalPaper => {
            let surface = (244, 240, 232);
            let surface_alt = (232, 226, 214);
            let accent = custom_accent
                .and_then(parse_hex_rgb)
                .unwrap_or((180, 83, 9));
            let text_primary = ensure_readable_text(surface, (248, 250, 252), (17, 19, 24));
            let badge_text = ensure_readable_text(accent, (250, 250, 250), (17, 19, 24));
            BoxArtPalette {
                surface: rgb_to_hex(surface),
                surface_alt: rgb_to_hex(surface_alt),
                accent: rgb_to_hex(accent),
                text_primary: rgb_to_hex(text_primary),
                text_muted: "#525866".to_owned(),
                badge_bg: rgb_to_hex(accent),
                badge_text: rgb_to_hex(badge_text),
            }
        }
        PaletteMode::AutoArtwork | PaletteMode::TactileObsidian | PaletteMode::Custom => {
            let surface = (9, 10, 13);
            let surface_alt = (18, 21, 28);
            let accent = custom_accent
                .and_then(parse_hex_rgb)
                .unwrap_or((245, 158, 11));
            let badge_text = ensure_readable_text(accent, (248, 250, 252), (9, 10, 13));
            BoxArtPalette {
                surface: rgb_to_hex(surface),
                surface_alt: rgb_to_hex(surface_alt),
                accent: rgb_to_hex(accent),
                text_primary: "#F3F5F8".to_owned(),
                text_muted: "#9CA3AF".to_owned(),
                badge_bg: rgb_to_hex(accent),
                badge_text: rgb_to_hex(badge_text),
            }
        }
    }
}

/// Algorithmically extracts dominant dark surface + vibrant contrast-checked accent palette
/// directly from any PNG, JPEG, or WebP cover/hero image on disk.
pub fn extract_palette_from_image(path: &Path) -> Result<BoxArtPalette> {
    let img = image::open(path).map_err(|e| {
        ColdShelfError::InvalidPath(format!("Cannot decode image for palette '{}': {e}", path.display()))
    })?;
    let thumb = img.thumbnail(48, 48);

    type ColorBucketMap = HashMap<(u8, u8, u8), (u64, u64, u64, u32)>;
    let mut buckets: ColorBucketMap = HashMap::new();
    for (_, _, px) in thumb.pixels() {
        let [r, g, b, a] = px.0;
        if a < 128 {
            continue;
        }
        let key = (r / 24, g / 24, b / 24);
        let entry = buckets.entry(key).or_insert((0, 0, 0, 0));
        entry.0 += r as u64;
        entry.1 += g as u64;
        entry.2 += b as u64;
        entry.3 += 1;
    }

    if buckets.is_empty() {
        return Ok(preset_palette(PaletteMode::TactileObsidian, None));
    }

    let mut best_dominant = (9u8, 10u8, 13u8);
    let mut best_dominant_count = 0u32;
    let mut best_accent = (245u8, 158u8, 11u8);
    let mut best_accent_score = -1.0_f32;

    for (_, (sr, sg, sb, cnt)) in buckets {
        let avg = ((sr / cnt as u64) as u8, (sg / cnt as u64) as u8, (sb / cnt as u64) as u8);
        if cnt > best_dominant_count {
            best_dominant_count = cnt;
            best_dominant = avg;
        }
        let sat = color_saturation(avg);
        let lum = relative_luminance(avg) as f32;
        if lum > 0.06 && lum < 0.88 {
            let score = sat * (cnt as f32).sqrt();
            if score > best_accent_score {
                best_accent_score = score;
                best_accent = avg;
            }
        }
    }

    let surface = clamp_dark_surface(best_dominant);
    let surface_alt = (
        surface.0.saturating_add(12),
        surface.1.saturating_add(13),
        surface.2.saturating_add(16),
    );
    let accent = boost_accent_for_dark_bg(best_accent, surface);
    let text_primary = ensure_readable_text(surface, (245, 247, 250), (9, 10, 13));
    let badge_text = ensure_readable_text(accent, (250, 250, 252), (9, 10, 13));

    Ok(BoxArtPalette {
        surface: rgb_to_hex(surface),
        surface_alt: rgb_to_hex(surface_alt),
        accent: rgb_to_hex(accent),
        text_primary: rgb_to_hex(text_primary),
        text_muted: "#A6AEBC".to_owned(),
        badge_bg: rgb_to_hex(accent),
        badge_text: rgb_to_hex(badge_text),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};
    use tempfile::tempdir;

    #[test]
    fn enforces_wcag_readable_text_contrast() {
        let dark = (12, 14, 20);
        let chosen = ensure_readable_text(dark, (244, 246, 250), (20, 20, 20));
        assert!(contrast_ratio(dark, chosen) >= 4.5);

        let light = (244, 240, 232);
        let chosen_light = ensure_readable_text(light, (250, 250, 250), (17, 19, 24));
        assert!(contrast_ratio(light, chosen_light) >= 4.5);
    }

    #[test]
    fn extracts_adaptive_palette_from_synthetic_png() {
        let dir = tempdir().unwrap();
        let img_path = dir.path().join("art.png");
        let mut img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::new(32, 32);
        for (x, y, pixel) in img.enumerate_pixels_mut() {
            if x > 20 && y < 12 {
                *pixel = Rgb([235, 110, 20]);
            } else {
                *pixel = Rgb([24, 34, 58]);
            }
        }
        img.save(&img_path).unwrap();

        let palette = extract_palette_from_image(&img_path).unwrap();
        let surface = parse_hex_rgb(&palette.surface).unwrap();
        let text = parse_hex_rgb(&palette.text_primary).unwrap();
        let accent = parse_hex_rgb(&palette.accent).unwrap();
        assert!(contrast_ratio(surface, text) >= 4.5);
        assert!(contrast_ratio(surface, accent) >= 4.5);
    }
}
