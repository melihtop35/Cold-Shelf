//! Single-Source Vector Scene IR Engine for ColdShelf Print Studio.
//!
//! Computes all millimeter geometry, text wrapping, badges, QR matrices,
//! framing transforms, print marks, and panel clip regions ONCE in Rust so
//! 2D SVG preview, 3D WebGL folded-case textures, and 300 DPI Vector PDF
//! render 1:1 from the exact same `BoxArtScene` output.

use super::model::{
    BoxArtDesign, BoxArtTemplate, FrontCoverStyle, ImageSlotTransform, MediaHolderKind,
    SpineAlignment, TemplateGeometry, UsbConnectorKind,
};
use super::physical_specs::{default_physical_specs_catalog, PhysicalSpecsCatalog};
use super::qr::generate_qr_matrix;
use crate::model::StoreKind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SceneRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ScenePanelKind {
    Front,
    Back,
    Spine,
    Tray,
    StickerSheet,
    Disc,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ScenePanelRegion {
    pub id: String,
    pub kind: ScenePanelKind,
    pub rect: SceneRect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SceneImageSlot {
    Cover,
    Hero,
    Logo,
    BackBg,
    Spine,
    Disc,
    #[serde(rename = "screenshot_0")]
    Screenshot0,
    #[serde(rename = "screenshot_1")]
    Screenshot1,
    #[serde(rename = "screenshot_2")]
    Screenshot2,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SceneInteractiveSlot {
    pub id: String,
    pub slot: SceneImageSlot,
    pub rect: SceneRect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SceneFontRole {
    BodyRegular,
    BodyBold,
    Mono,
    Display,
    Serif,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SceneTextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScenePrimitive {
    #[serde(rename_all = "camelCase")]
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        fill: Option<String>,
        fill_opacity: f32,
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        stroke: Option<String>,
        stroke_width: f32,
        stroke_opacity: f32,
    },
    #[serde(rename_all = "camelCase")]
    RoundedRect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rx: f32,
        ry: f32,
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        fill: Option<String>,
        fill_opacity: f32,
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        stroke: Option<String>,
        stroke_width: f32,
        stroke_opacity: f32,
    },
    #[serde(rename_all = "camelCase")]
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        fill: Option<String>,
        fill_opacity: f32,
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        stroke: Option<String>,
        stroke_width: f32,
        stroke_opacity: f32,
    },
    #[serde(rename_all = "camelCase")]
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        stroke: String,
        stroke_width: f32,
        opacity: f32,
    },
    #[serde(rename_all = "camelCase")]
    DashedLine {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        stroke: String,
        stroke_width: f32,
        opacity: f32,
        dash_mm: f32,
        gap_mm: f32,
    },
    #[serde(rename_all = "camelCase")]
    Polygon {
        points: Vec<[f32; 2]>,
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        fill: Option<String>,
        fill_opacity: f32,
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        stroke: Option<String>,
        stroke_width: f32,
        stroke_opacity: f32,
    },
    #[serde(rename_all = "camelCase")]
    ClippedImage {
        clip_id: String,
        slot: SceneImageSlot,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        transform: ImageSlotTransform,
        default_fit_contain: bool,
    },
    #[serde(rename_all = "camelCase")]
    TextLine {
        x: f32,
        y: f32,
        text: String,
        font_role: SceneFontRole,
        size_mm: f32,
        color: String,
        opacity: f32,
        align: SceneTextAlign,
        rotation_deg: f32,
    },
    #[serde(rename_all = "camelCase")]
    QrMatrix {
        x: f32,
        y: f32,
        size: f32,
        #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
        side: usize,
        modules: Vec<bool>,
        bg_color: String,
        fg_color: String,
    },
    #[serde(rename_all = "camelCase")]
    StoreBadge {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: String,
        bg_color: String,
        text_color: String,
        font_size_mm: f32,
    },
    #[serde(rename_all = "camelCase")]
    CalibrationRuler {
        x: f32,
        y: f32,
        length_mm: f32,
        color: String,
        label: String,
        major_tick_mm: f32,
        minor_tick_mm: f32,
        label_offset_mm: f32,
    },
    #[serde(rename_all = "camelCase")]
    CropMark {
        x: f32,
        y: f32,
        bleed_mm: f32,
        arm_len_mm: f32,
        sx: f32,
        sy: f32,
        color: String,
        stroke_width: f32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", default)]
pub struct SceneBuildOptions {
    pub include_print_marks: bool,
    pub target_disc_only: bool,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub has_cover_image: Option<bool>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub has_hero_image: Option<bool>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub has_logo_image: Option<bool>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub has_back_bg_image: Option<bool>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub has_spine_image: Option<bool>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub has_disc_image: Option<bool>,
    pub screenshot_presence: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct BoxArtScene {
    pub template: BoxArtTemplate,
    pub width_mm: f32,
    pub height_mm: f32,
    pub bleed_mm: f32,
    pub include_print_marks: bool,
    pub panels: Vec<ScenePanelRegion>,
    pub interactive_slots: Vec<SceneInteractiveSlot>,
    pub primitives: Vec<ScenePrimitive>,
}

struct SlotFlags {
    cover: bool,
    hero: bool,
    logo: bool,
    back_bg: bool,
    spine: bool,
    disc: bool,
    screenshots: [bool; 3],
}

impl SlotFlags {
    fn from_design(design: &BoxArtDesign, opts: &SceneBuildOptions) -> Self {
        let has_path = |p: &Option<std::path::PathBuf>| {
            p.as_ref().is_some_and(|path| !path.as_os_str().is_empty())
        };
        let cover = opts.has_cover_image.unwrap_or_else(|| has_path(&design.cover_image_path));
        let hero = opts.has_hero_image.unwrap_or_else(|| has_path(&design.hero_image_path));
        let logo = opts.has_logo_image.unwrap_or_else(|| has_path(&design.logo_image_path));
        let back_bg = opts
            .has_back_bg_image
            .unwrap_or_else(|| has_path(&design.back_bg_image_path));
        let spine = opts.has_spine_image.unwrap_or_else(|| has_path(&design.spine_image_path));
        let disc = opts.has_disc_image.unwrap_or_else(|| has_path(&design.disc_image_path));
        let mut screenshots = [false; 3];
        for (i, slot) in screenshots.iter_mut().enumerate() {
            *slot = opts
                .screenshot_presence
                .get(i)
                .copied()
                .unwrap_or_else(|| {
                    design
                        .screenshot_paths
                        .get(i)
                        .is_some_and(|p| !p.as_os_str().is_empty())
                });
        }
        Self {
            cover,
            hero,
            logo,
            back_bg,
            spine,
            disc,
            screenshots,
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

pub fn store_display_name(store: StoreKind) -> &'static str {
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

pub fn format_bytes_human(bytes: u64) -> String {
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

pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        text.to_owned()
    } else {
        let mut s: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

pub fn wrap_text(text: &str, max_chars_per_line: usize, max_lines: usize) -> Vec<String> {
    if max_lines == 0 || max_chars_per_line <= 2 {
        return Vec::new();
    }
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

fn body_font_role(design: &BoxArtDesign, bold: bool) -> SceneFontRole {
    match design.font_family.as_str() {
        "mono" => SceneFontRole::Mono,
        "serif" => SceneFontRole::Serif,
        "display" => {
            if bold {
                SceneFontRole::Display
            } else {
                SceneFontRole::BodyRegular
            }
        }
        _ => {
            if bold {
                SceneFontRole::BodyBold
            } else {
                SceneFontRole::BodyRegular
            }
        }
    }
}

fn est_text_w_mm(text: &str, size_mm: f32) -> f32 {
    text.chars().count() as f32 * size_mm * 0.56
}

fn push_fill_rect(primitives: &mut Vec<ScenePrimitive>, r: SceneRect, fill: &str, opacity: f32) {
    primitives.push(ScenePrimitive::Rect {
        x: r.x,
        y: r.y,
        w: r.w,
        h: r.h,
        fill: Some(fill.to_owned()),
        fill_opacity: opacity,
        stroke: None,
        stroke_width: 0.0,
        stroke_opacity: 0.0,
    });
}

fn push_stroke_rect(
    primitives: &mut Vec<ScenePrimitive>,
    r: SceneRect,
    stroke: &str,
    stroke_width: f32,
    stroke_opacity: f32,
) {
    primitives.push(ScenePrimitive::Rect {
        x: r.x,
        y: r.y,
        w: r.w,
        h: r.h,
        fill: None,
        fill_opacity: 0.0,
        stroke: Some(stroke.to_owned()),
        stroke_width,
        stroke_opacity,
    });
}

fn push_line(
    primitives: &mut Vec<ScenePrimitive>,
    p1: (f32, f32),
    p2: (f32, f32),
    stroke: &str,
    stroke_width: f32,
    opacity: f32,
    dashed: bool,
) {
    if dashed {
        primitives.push(ScenePrimitive::DashedLine {
            x1: p1.0,
            y1: p1.1,
            x2: p2.0,
            y2: p2.1,
            stroke: stroke.to_owned(),
            stroke_width,
            opacity,
            dash_mm: 1.5,
            gap_mm: 1.2,
        });
    } else {
        primitives.push(ScenePrimitive::Line {
            x1: p1.0,
            y1: p1.1,
            x2: p2.0,
            y2: p2.1,
            stroke: stroke.to_owned(),
            stroke_width,
            opacity,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn push_text(
    primitives: &mut Vec<ScenePrimitive>,
    x: f32,
    y: f32,
    text: String,
    font_role: SceneFontRole,
    size_mm: f32,
    color: &str,
    align: SceneTextAlign,
) {
    if text.trim().is_empty() {
        return;
    }
    primitives.push(ScenePrimitive::TextLine {
        x,
        y,
        text,
        font_role,
        size_mm,
        color: color.to_owned(),
        opacity: 1.0,
        align,
        rotation_deg: 0.0,
    });
}

fn push_qr(primitives: &mut Vec<ScenePrimitive>, payload: &str, x: f32, y: f32, size: f32) {
    if let Ok(qr) = generate_qr_matrix(payload) {
        primitives.push(ScenePrimitive::QrMatrix {
            x,
            y,
            size,
            side: qr.side,
            modules: qr.modules,
            bg_color: "#F8FAFC".to_owned(),
            fg_color: "#090A0D".to_owned(),
        });
    }
}

fn push_border_frame(
    primitives: &mut Vec<ScenePrimitive>,
    frame: &str,
    accent: &str,
    r: SceneRect,
) {
    match frame {
        "thin" => {
            push_stroke_rect(
                primitives,
                SceneRect {
                    x: r.x + 2.5,
                    y: r.y + 2.5,
                    w: (r.w - 5.0).max(2.0),
                    h: (r.h - 5.0).max(2.0),
                },
                accent,
                0.35,
                0.85,
            );
        }
        "double" => {
            push_stroke_rect(
                primitives,
                SceneRect {
                    x: r.x + 2.2,
                    y: r.y + 2.2,
                    w: (r.w - 4.4).max(2.0),
                    h: (r.h - 4.4).max(2.0),
                },
                accent,
                0.4,
                0.85,
            );
            push_stroke_rect(
                primitives,
                SceneRect {
                    x: r.x + 3.8,
                    y: r.y + 3.8,
                    w: (r.w - 7.6).max(2.0),
                    h: (r.h - 7.6).max(2.0),
                },
                accent,
                0.2,
                0.55,
            );
        }
        "retro_corner" => {
            let m = 2.6_f32;
            let l = 8.0_f32;
            for (cx, sx) in [(r.x + m, 1.0_f32), (r.x + r.w - m, -1.0_f32)] {
                for (cy, sy) in [(r.y + m, 1.0_f32), (r.y + r.h - m, -1.0_f32)] {
                    push_line(primitives, (cx, cy), (cx + sx * l, cy), accent, 0.55, 0.95, false);
                    push_line(primitives, (cx, cy), (cx, cy + sy * l), accent, 0.55, 0.95, false);
                }
            }
        }
        _ => {}
    }
}

fn push_back_pattern(
    primitives: &mut Vec<ScenePrimitive>,
    pattern: &str,
    accent: &str,
    r: SceneRect,
) {
    match pattern {
        "grid" => {
            let mut x = r.x + 8.0;
            while x < r.x + r.w - 2.0 {
                push_line(primitives, (x, r.y), (x, r.y + r.h), accent, 0.14, 0.14, false);
                x += 8.0;
            }
            let mut y = r.y + 8.0;
            while y < r.y + r.h - 2.0 {
                push_line(primitives, (r.x, y), (r.x + r.w, y), accent, 0.14, 0.14, false);
                y += 8.0;
            }
        }
        "scanlines" => {
            let mut y = r.y + 3.0;
            while y < r.y + r.h - 2.0 {
                push_line(primitives, (r.x, y), (r.x + r.w, y), accent, 0.15, 0.12, false);
                y += 3.0;
            }
        }
        "dots" => {
            let mut y = r.y + 6.0;
            while y < r.y + r.h - 4.0 {
                let mut x = r.x + 6.0;
                while x < r.x + r.w - 4.0 {
                    push_fill_rect(
                        primitives,
                        SceneRect {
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

fn emit_front_panel(
    primitives: &mut Vec<ScenePrimitive>,
    interactive_slots: &mut Vec<SceneInteractiveSlot>,
    design: &BoxArtDesign,
    flags: &SlotFlags,
    r: SceneRect,
    clip_prefix: &str,
) {
    let pal = &design.palette;
    let u = (r.w / 129.5).min(r.h / 161.0).clamp(0.48, 1.0);
    let pad = (5.0 * u).max(3.2);
    let header_h = if design.front_style == FrontCoverStyle::HeaderBand {
        (11.5 * u).max(7.0)
    } else {
        0.0
    };
    let header_font = (3.0 * u).max(1.85);
    let header_store_font = (2.4 * u).max(1.6);
    let header_compact = r.w < 85.0;

    if header_h > 0.0 {
        push_fill_rect(primitives, SceneRect { h: header_h, ..r }, &pal.surface_alt, 1.0);
        push_fill_rect(
            primitives,
            SceneRect {
                x: r.x,
                y: r.y + header_h - 0.7,
                w: r.w,
                h: 0.7,
            },
            &pal.accent,
            1.0,
        );
        push_text(
            primitives,
            r.x + pad,
            r.y + header_h * 0.66,
            if header_compact {
                "COLDSHELF".to_owned()
            } else {
                "COLDSHELF PHYSICAL ARCHIVE".to_owned()
            },
            body_font_role(design, true),
            header_font,
            &pal.accent,
            SceneTextAlign::Left,
        );
        if design.show_store_badge {
            push_text(
                primitives,
                r.x + r.w - pad,
                r.y + header_h * 0.66,
                store_display_name(design.store).to_owned(),
                SceneFontRole::Mono,
                header_store_font,
                &pal.text_primary,
                SceneTextAlign::Right,
            );
        }
    }

    let art = SceneRect {
        x: r.x,
        y: r.y + header_h,
        w: r.w,
        h: (r.h - header_h).max(20.0),
    };
    push_fill_rect(primitives, art, &pal.surface, 1.0);

    let has_sub = design
        .subtitle
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let title_font_mm = (3.8 * u).max(2.4);
    let sub_font_mm = (2.5 * u).max(1.7);
    let sub_step = if has_sub { (4.0 * u).max(2.9) } else { 0.0 };
    let title_step = (5.4 * u).max(3.6);
    let badge_font_mm = (2.2 * u).max(1.55);
    let badge_h = (5.4 * u).max(4.0);
    let has_left_badge_row = design.show_store_badge || design.show_catalog_number;

    let sub_y = r.y + r.h - pad * 0.55;
    let title_y = sub_y - sub_step;
    let badge_row_y = title_y
        - title_step
        - if has_left_badge_row {
            badge_h * 0.85
        } else {
            0.0
        };

    let store_name = store_display_name(design.store);
    let store_badge_w = (store_name.chars().count() as f32 * badge_font_mm * 0.68 + 3.2)
        .clamp(10.0 * u, r.w * 0.42);
    let cat_start_x = r.x + pad + if design.show_store_badge {
        store_badge_w + 2.0
    } else {
        0.0
    };
    let cat_est_w = if design.show_catalog_number {
        design.catalog_number.chars().count() as f32 * badge_font_mm * 0.68 + 2.0
    } else {
        0.0
    };

    let ed_badge_str = design
        .edition_badge
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let ed_font_mm = (2.1 * u).max(1.55);
    let ed_rect = ed_badge_str.map(|badge| {
        let bw = (badge.chars().count() as f32 * ed_font_mm * 0.72 + 4.8)
            .clamp(14.0 * u, r.w * 0.58);
        let bh = (5.6 * u).max(4.0);
        SceneRect {
            x: r.x + r.w - pad - bw,
            y: art.y + pad,
            w: bw,
            h: bh,
        }
    });

    let age_rating_str = design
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
            SceneRect {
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
            SceneRect {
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

    if flags.cover {
        primitives.push(ScenePrimitive::ClippedImage {
            clip_id: format!("{clip_prefix}-cover"),
            slot: SceneImageSlot::Cover,
            x: art.x,
            y: art.y,
            w: art.w,
            h: art.h,
            transform: effective_cover_transform(design),
            default_fit_contain: false,
        });

        let ov_alpha = design.front_overlay_opacity.clamp(0.0, 1.0);
        match design.front_overlay_style.as_str() {
            "none" => {}
            "minimal" => {
                let oh = footer_h * 0.85;
                push_fill_rect(
                    primitives,
                    SceneRect {
                        x: r.x,
                        y: r.y + r.h - oh,
                        w: r.w,
                        h: oh,
                    },
                    "#090A0D",
                    ov_alpha * 0.72,
                );
            }
            "solid_bar" => {
                let oh = footer_h + 1.0;
                push_fill_rect(
                    primitives,
                    SceneRect {
                        x: r.x,
                        y: r.y + r.h - oh,
                        w: r.w,
                        h: oh,
                    },
                    &pal.surface_alt,
                    ov_alpha.max(0.88),
                );
                push_fill_rect(
                    primitives,
                    SceneRect {
                        x: r.x,
                        y: r.y + r.h - oh - 0.5,
                        w: r.w,
                        h: 0.5,
                    },
                    &pal.accent,
                    1.0,
                );
            }
            _ => {
                let oh = footer_h + 4.0;
                push_fill_rect(
                    primitives,
                    SceneRect {
                        x: r.x,
                        y: r.y + r.h - oh,
                        w: r.w,
                        h: oh,
                    },
                    "#090A0D",
                    ov_alpha,
                );
            }
        }
    } else {
        let placeholder = SceneRect {
            x: r.x + pad,
            y: art.y + top_reserve,
            w: (r.w - pad * 2.0).max(10.0),
            h: (art.h - top_reserve - footer_h - pad).max(10.0),
        };
        primitives.push(ScenePrimitive::Rect {
            x: placeholder.x,
            y: placeholder.y,
            w: placeholder.w,
            h: placeholder.h,
            fill: Some(pal.surface_alt.clone()),
            fill_opacity: 1.0,
            stroke: Some(pal.accent.clone()),
            stroke_width: 0.35,
            stroke_opacity: 0.55,
        });
        push_fill_rect(
            primitives,
            SceneRect {
                w: (2.4 * u).max(1.5),
                ..placeholder
            },
            &pal.accent,
            0.85,
        );
        push_text(
            primitives,
            placeholder.x + pad + 1.5,
            placeholder.y + (placeholder.h * 0.35).min(18.0),
            truncate_chars(&design.title, max_title_chars),
            body_font_role(design, true),
            (5.6 * u).max(3.2),
            &pal.text_primary,
            SceneTextAlign::Left,
        );
        if let Some(ref dev) = design.developer {
            push_text(
                primitives,
                placeholder.x + pad + 1.5,
                placeholder.y + (placeholder.h * 0.35 + 6.5 * u).min(25.0),
                truncate_chars(dev, max_sub_chars),
                body_font_role(design, false),
                (3.0 * u).max(2.0),
                &pal.text_muted,
                SceneTextAlign::Left,
            );
        }
    }

    interactive_slots.push(SceneInteractiveSlot {
        id: format!("{clip_prefix}-cover-slot"),
        slot: SceneImageSlot::Cover,
        rect: art,
    });

    let logo_h = (art.h * 0.14).clamp(8.5, 18.0);
    let logo_w = (r.w - pad * 2.0).min(68.0 * u);
    let logo_y = (r.y + r.h - footer_h - logo_h - 2.0).max(art.y + top_reserve);
    let actual_logo_h = (r.y + r.h - footer_h - logo_y - 1.5).min(logo_h).max(6.0);
    let logo_rect = SceneRect {
        x: r.x + pad,
        y: logo_y,
        w: logo_w,
        h: actual_logo_h,
    };

    if design.show_logo && flags.logo {
        let mut logo_t = design.logo_transform.clone();
        if logo_t.fit_mode == "cover" {
            logo_t.fit_mode = "contain".to_owned();
        }
        primitives.push(ScenePrimitive::ClippedImage {
            clip_id: format!("{clip_prefix}-logo"),
            slot: SceneImageSlot::Logo,
            x: logo_rect.x,
            y: logo_rect.y,
            w: logo_rect.w,
            h: logo_rect.h,
            transform: logo_t,
            default_fit_contain: true,
        });
    }
    if design.show_logo {
        interactive_slots.push(SceneInteractiveSlot {
            id: format!("{clip_prefix}-logo-slot"),
            slot: SceneImageSlot::Logo,
            rect: logo_rect,
        });
    }

    if let (Some(badge), Some(er)) = (ed_badge_str, ed_rect) {
        push_fill_rect(primitives, er, &pal.badge_bg, 0.95);
        push_text(
            primitives,
            er.x + er.w * 0.5,
            er.y + er.h * 0.70,
            truncate_chars(&badge.to_uppercase(), 24),
            SceneFontRole::BodyBold,
            ed_font_mm,
            &pal.badge_text,
            SceneTextAlign::Center,
        );
    }

    if let (Some(rating), Some(ar)) = (age_rating_str, age_rect) {
        primitives.push(ScenePrimitive::Rect {
            x: ar.x,
            y: ar.y,
            w: ar.w,
            h: ar.h,
            fill: Some("#0F1116".to_owned()),
            fill_opacity: 0.92,
            stroke: Some(pal.accent.clone()),
            stroke_width: 0.24,
            stroke_opacity: 0.9,
        });
        push_text(
            primitives,
            ar.x + ar.w * 0.5,
            ar.y + ar.h * 0.70,
            truncate_chars(rating, 10),
            SceneFontRole::Mono,
            age_font_mm,
            "#F5F7FA",
            SceneTextAlign::Center,
        );
    }

    if design.show_store_badge {
        primitives.push(ScenePrimitive::StoreBadge {
            x: r.x + pad,
            y: badge_row_y,
            w: store_badge_w,
            h: badge_h,
            label: store_name.to_owned(),
            bg_color: pal.badge_bg.clone(),
            text_color: pal.badge_text.clone(),
            font_size_mm: badge_font_mm,
        });
    }
    if design.show_catalog_number {
        push_text(
            primitives,
            cat_start_x,
            badge_row_y + badge_h * 0.72,
            design.catalog_number.clone(),
            SceneFontRole::Mono,
            badge_font_mm,
            &pal.accent,
            SceneTextAlign::Left,
        );
    }

    push_text(
        primitives,
        r.x + pad,
        title_y,
        truncate_chars(&design.title, max_title_chars),
        body_font_role(design, true),
        title_font_mm,
        "#F5F7FA",
        SceneTextAlign::Left,
    );
    if let Some(sub) = design
        .subtitle
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        push_text(
            primitives,
            r.x + pad,
            sub_y,
            truncate_chars(sub, max_sub_chars),
            body_font_role(design, false),
            sub_font_mm,
            "#D1D5DB",
            SceneTextAlign::Left,
        );
    }

    push_border_frame(primitives, &design.border_frame, &pal.accent, r);
}

fn emit_spine_panel(
    primitives: &mut Vec<ScenePrimitive>,
    interactive_slots: &mut Vec<SceneInteractiveSlot>,
    design: &BoxArtDesign,
    flags: &SlotFlags,
    r: SceneRect,
    clip_prefix: &str,
) {
    let pal = &design.palette;
    push_fill_rect(primitives, r, &pal.surface_alt, 1.0);
    if flags.spine {
        primitives.push(ScenePrimitive::ClippedImage {
            clip_id: format!("{clip_prefix}-spine"),
            slot: SceneImageSlot::Spine,
            x: r.x,
            y: r.y,
            w: r.w,
            h: r.h,
            transform: design.spine_transform.clone(),
            default_fit_contain: false,
        });
        push_fill_rect(primitives, r, &pal.surface_alt, 0.45);
    }
    interactive_slots.push(SceneInteractiveSlot {
        id: format!("{clip_prefix}-spine-slot"),
        slot: SceneImageSlot::Spine,
        rect: r,
    });

    let is_narrow = r.w < 10.0;
    let center_x = r.x + r.w * 0.5;
    let top_accent_h = if is_narrow { 1.8 } else { 2.2 };
    push_fill_rect(
        primitives,
        SceneRect {
            h: top_accent_h,
            ..r
        },
        &pal.accent,
        1.0,
    );

    let cs_font = if is_narrow { 1.55 } else { 2.1 };
    let cs_y = r.y + if is_narrow { 6.0 } else { 7.5 };
    push_text(
        primitives,
        center_x,
        cs_y,
        "CS".to_owned(),
        SceneFontRole::Mono,
        cs_font,
        &pal.accent,
        SceneTextAlign::Center,
    );

    let catalog_y = if !is_narrow && design.show_catalog_number {
        let cy = r.y + 13.5;
        push_text(
            primitives,
            center_x,
            cy,
            truncate_chars(&design.catalog_number, 6),
            SceneFontRole::Mono,
            1.85,
            &pal.text_muted,
            SceneTextAlign::Center,
        );
        Some(cy)
    } else {
        None
    };

    let volume_y = r.y + r.h - if is_narrow { 2.5 } else { 3.2 };
    let store_badge_y = volume_y - if is_narrow { 7.0 } else { 9.2 };
    let store_h = if is_narrow { 4.0 } else { 5.0 };

    if design.show_store_badge {
        let pad_x = if is_narrow { 1.0 } else { 2.2 };
        let sb_w = (r.w - pad_x * 2.0).max(3.6);
        let store_font = if is_narrow { 1.25 } else { 1.7 };
        primitives.push(ScenePrimitive::StoreBadge {
            x: r.x + pad_x,
            y: store_badge_y,
            w: sb_w,
            h: store_h,
            label: truncate_chars(
                store_display_name(design.store),
                if is_narrow { 4 } else { 6 },
            ),
            bg_color: pal.badge_bg.clone(),
            text_color: pal.badge_text.clone(),
            font_size_mm: store_font,
        });
    }

    push_text(
        primitives,
        center_x,
        volume_y,
        format!("{}/{}", design.volume_index, design.total_volumes),
        SceneFontRole::Mono,
        if is_narrow { 1.45 } else { 1.95 },
        &pal.text_muted,
        SceneTextAlign::Center,
    );

    let top_reserve = if is_narrow {
        cs_y + 3.0
    } else {
        catalog_y.unwrap_or(cs_y) + 5.0
    };
    let bottom_reserve = if design.show_store_badge {
        store_badge_y - 3.5
    } else {
        volume_y - 4.0
    };
    let title_font_mm = (r.w * 0.34).clamp(2.15, 3.15);
    let avail_h = (bottom_reserve - top_reserve).max(12.0);
    let max_title_chars = (avail_h / (title_font_mm * 0.58)).floor().max(8.0) as usize;
    let raw_title = if is_narrow && design.show_catalog_number {
        format!("{} · {}", design.catalog_number, design.title)
    } else {
        design.title.clone()
    };
    let spine_title = truncate_chars(&raw_title, max_title_chars);

    let text_anchor_y = match design.spine_alignment {
        SpineAlignment::Top => top_reserve + 1.5,
        SpineAlignment::Center => {
            let half_len = est_text_w_mm(&spine_title, title_font_mm) * 0.5;
            ((top_reserve + bottom_reserve) * 0.5 - half_len).max(top_reserve + 1.0)
        }
    };
    let cx = center_x - title_font_mm * 0.32;
    let cy = text_anchor_y;
    primitives.push(ScenePrimitive::TextLine {
        x: cx,
        y: cy,
        text: spine_title,
        font_role: if design.spine_title_bold {
            SceneFontRole::BodyBold
        } else {
            SceneFontRole::BodyRegular
        },
        size_mm: title_font_mm,
        color: pal.text_primary.clone(),
        opacity: 1.0,
        align: SceneTextAlign::Left,
        rotation_deg: 90.0,
    });
}

fn emit_back_panel(
    primitives: &mut Vec<ScenePrimitive>,
    interactive_slots: &mut Vec<SceneInteractiveSlot>,
    design: &BoxArtDesign,
    flags: &SlotFlags,
    r: SceneRect,
    clip_prefix: &str,
) {
    let pal = &design.palette;
    push_fill_rect(primitives, r, &pal.surface, 1.0);
    if flags.back_bg {
        primitives.push(ScenePrimitive::ClippedImage {
            clip_id: format!("{clip_prefix}-back-bg"),
            slot: SceneImageSlot::BackBg,
            x: r.x,
            y: r.y,
            w: r.w,
            h: r.h,
            transform: design.back_bg_transform.clone(),
            default_fit_contain: false,
        });
        push_fill_rect(primitives, r, &pal.surface, 0.72);
    }
    interactive_slots.push(SceneInteractiveSlot {
        id: format!("{clip_prefix}-back-bg-slot"),
        slot: SceneImageSlot::BackBg,
        rect: r,
    });
    push_back_pattern(primitives, &design.back_pattern, &pal.accent, r);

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

    let qr_size = if !design.show_qr_code {
        0.0
    } else if is_compact {
        14.0
    } else if is_medium {
        18.5
    } else {
        23.0
    };
    let qr_gap = if design.show_qr_code {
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
    let table_w = if design.show_qr_code {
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

    let table_needed_h = if design.show_specs_table {
        max_rows as f32 * row_step + 3.6
    } else {
        0.0
    };
    let verify_font_mm = if is_compact { 1.3 } else { 1.7 };
    let qr_needed_h = if design.show_qr_code {
        qr_size + verify_font_mm + 1.8
    } else {
        0.0
    };
    let bottom_block_h = table_needed_h.max(qr_needed_h);
    let bottom_block_y = r.y + r.h - pad - bottom_block_h;
    let max_upper_y = bottom_block_y - if is_compact { 2.2 } else { 3.2 };

    let mut cursor_y = r.y + pad;

    if design.show_hero_strip {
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
        let hero_rect = SceneRect {
            x: r.x + pad,
            y: cursor_y,
            w: inner_w,
            h: hero_h,
        };
        push_fill_rect(primitives, hero_rect, &pal.surface_alt, 1.0);
        if flags.hero {
            primitives.push(ScenePrimitive::ClippedImage {
                clip_id: format!("{clip_prefix}-hero"),
                slot: SceneImageSlot::Hero,
                x: hero_rect.x,
                y: hero_rect.y,
                w: hero_rect.w,
                h: hero_rect.h,
                transform: effective_hero_transform(design),
                default_fit_contain: false,
            });
            let scrim_h = (hero_h * 0.42).min(9.0);
            push_fill_rect(
                primitives,
                SceneRect {
                    x: hero_rect.x,
                    y: cursor_y + hero_h - scrim_h,
                    w: inner_w,
                    h: scrim_h,
                },
                &pal.surface,
                0.80,
            );
        }
        push_stroke_rect(primitives, hero_rect, &pal.accent, 0.25, 0.55);
        interactive_slots.push(SceneInteractiveSlot {
            id: format!("{clip_prefix}-hero-slot"),
            slot: SceneImageSlot::Hero,
            rect: hero_rect,
        });
        let h_font_mm = if is_compact {
            2.3
        } else if is_medium {
            3.0
        } else {
            3.6
        };
        let h_max = ((inner_w - 4.0) / (h_font_mm * 0.58)).floor().max(12.0) as usize;
        push_text(
            primitives,
            r.x + pad + 2.5,
            cursor_y + hero_h - 2.2,
            truncate_chars(&design.title, h_max),
            SceneFontRole::BodyBold,
            h_font_mm,
            &pal.text_primary,
            SceneTextAlign::Left,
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
        push_text(
            primitives,
            r.x + pad,
            cursor_y + t_font_mm + 1.2,
            truncate_chars(&design.title, t_max),
            SceneFontRole::BodyBold,
            t_font_mm,
            &pal.text_primary,
            SceneTextAlign::Left,
        );
        cursor_y += t_font_mm + if is_compact { 3.2 } else { 5.0 };
    }

    let mut meta_parts = Vec::new();
    if let Some(ref year) = design.release_year {
        meta_parts.push(year.clone());
    }
    if let Some(ref dev) = design.developer {
        meta_parts.push(dev.clone());
    }
    if !design.genres.is_empty() {
        meta_parts.push(
            design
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
        push_text(
            primitives,
            r.x + pad,
            cursor_y + meta_font_mm + 0.4,
            truncate_chars(&meta_parts.join(" · "), m_max),
            SceneFontRole::Mono,
            meta_font_mm,
            &pal.accent,
            SceneTextAlign::Left,
        );
        cursor_y += meta_step;
    }

    let avail_mid = (max_upper_y - cursor_y).max(0.0);
    let tag_h = if is_compact { 3.6 } else { 4.4 };
    let tag_font_mm = if is_compact { 1.35 } else { 1.75 };
    let want_tags = design.feature_tags.iter().any(|t| !t.trim().is_empty());
    let tags_need = if want_tags { tag_h + 1.8 } else { 0.0 };

    let active_shots: Vec<usize> = flags
        .screenshots
        .iter()
        .enumerate()
        .filter_map(|(i, present)| if *present { Some(i) } else { None })
        .take(3)
        .collect();
    let want_shots = design.show_screenshots && !active_shots.is_empty() && !is_compact;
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
    let desc_need = if design.show_description { 10.0 } else { 2.0 };
    let shots_h = if want_shots && avail_mid >= desired_shot_h + tags_need + desc_need {
        desired_shot_h
    } else {
        0.0
    };

    if design.show_description {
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
            let synopsis = design
                .description
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Offline self-contained ColdShelf preservation edition verified with BLAKE3 and Reed-Solomon parity.");
            let lines = wrap_text(synopsis, max_chars, max_lines);
            for (li, line) in lines.iter().enumerate() {
                push_text(
                    primitives,
                    r.x + pad,
                    cursor_y + (li as f32 + 0.85) * desc_line_h,
                    line.clone(),
                    body_font_role(design, false),
                    desc_font_mm,
                    &pal.text_primary,
                    SceneTextAlign::Left,
                );
            }
            cursor_y += max_lines as f32 * desc_line_h + if is_compact { 2.4 } else { 3.2 };
        }
    }

    if shots_h > 0.0 && cursor_y + shots_h <= max_upper_y - tags_need {
        for (pos, slot_idx) in active_shots.into_iter().enumerate() {
            let sx = r.x + pad + pos as f32 * (shot_w + shot_gap);
            let s_rect = SceneRect {
                x: sx,
                y: cursor_y,
                w: shot_w,
                h: shots_h,
            };
            let tr = design
                .screenshot_transforms
                .get(slot_idx)
                .cloned()
                .unwrap_or_default();
            let slot_enum = match slot_idx {
                0 => SceneImageSlot::Screenshot0,
                1 => SceneImageSlot::Screenshot1,
                _ => SceneImageSlot::Screenshot2,
            };
            primitives.push(ScenePrimitive::ClippedImage {
                clip_id: format!("{clip_prefix}-shot-{slot_idx}"),
                slot: slot_enum,
                x: s_rect.x,
                y: s_rect.y,
                w: s_rect.w,
                h: s_rect.h,
                transform: tr,
                default_fit_contain: false,
            });
            push_stroke_rect(primitives, s_rect, &pal.accent, 0.2, 0.6);
            interactive_slots.push(SceneInteractiveSlot {
                id: format!("{clip_prefix}-shot-{slot_idx}-slot"),
                slot: slot_enum,
                rect: s_rect,
            });
        }
        cursor_y += shots_h + 2.6;
    }

    if want_tags && cursor_y + tag_h <= max_upper_y {
        let mut tx = r.x + pad;
        for tag in design.feature_tags.iter().take(4) {
            let clean_tag = truncate_chars(tag.trim(), 14);
            if clean_tag.is_empty() {
                continue;
            }
            let tw =
                (clean_tag.chars().count() as f32 * tag_font_mm * 0.82 + 3.2).clamp(11.0, 34.0);
            if tx + tw > r.x + r.w - pad {
                break;
            }
            primitives.push(ScenePrimitive::Rect {
                x: tx,
                y: cursor_y,
                w: tw,
                h: tag_h,
                fill: Some(pal.surface_alt.clone()),
                fill_opacity: 0.95,
                stroke: Some(pal.accent.clone()),
                stroke_width: 0.18,
                stroke_opacity: 0.7,
            });
            push_text(
                primitives,
                tx + tw * 0.5,
                cursor_y + tag_h * 0.70,
                clean_tag.to_uppercase(),
                SceneFontRole::Mono,
                tag_font_mm,
                &pal.accent,
                SceneTextAlign::Center,
            );
            tx += tw + 1.8;
        }
    }

    if design.show_specs_table && bottom_block_h > 8.0 {
        let box_rect = SceneRect {
            x: r.x + pad,
            y: bottom_block_y,
            w: table_w,
            h: bottom_block_h,
        };
        primitives.push(ScenePrimitive::Rect {
            x: box_rect.x,
            y: box_rect.y,
            w: box_rect.w,
            h: box_rect.h,
            fill: Some(pal.surface_alt.clone()),
            fill_opacity: 0.95,
            stroke: Some(pal.accent.clone()),
            stroke_width: 0.2,
            stroke_opacity: 0.5,
        });
        let volume_str = format!(
            "{}/{} ({})",
            design.volume_index,
            design.total_volumes,
            design.media_label.as_deref().unwrap_or("ColdShelf Media")
        );
        let payload_str = format!(
            "{} -> {}",
            format_bytes_human(design.original_size_bytes),
            format_bytes_human(design.compressed_size_bytes)
        );
        let rows = [
            ("CATALOG", design.catalog_number.as_str()),
            ("STORE", store_display_name(design.store)),
            ("BUILD", design.build_version.as_str()),
            ("VOLUME", volume_str.as_str()),
            ("PAYLOAD", payload_str.as_str()),
            (
                "ARCHIVE ID",
                design.archive_id.as_deref().unwrap_or("pending-archive"),
            ),
        ];
        let val_col_x = r.x + pad + key_col_w;
        for (idx, (k, v)) in rows.into_iter().take(max_rows).enumerate() {
            let ry = bottom_block_y + 3.8 + idx as f32 * row_step;
            if ry > bottom_block_y + bottom_block_h - 1.4 {
                break;
            }
            push_text(
                primitives,
                box_rect.x + 2.2,
                ry,
                k.to_owned(),
                SceneFontRole::Mono,
                spec_font_mm,
                &pal.accent,
                SceneTextAlign::Left,
            );
            push_text(
                primitives,
                val_col_x,
                ry,
                truncate_chars(v, max_val_chars),
                SceneFontRole::Mono,
                spec_font_mm,
                &pal.text_primary,
                SceneTextAlign::Left,
            );
        }
    }

    if design.show_qr_code {
        let qx = r.x + r.w - pad - qr_size;
        let qy = r.y + r.h - pad - qr_needed_h;
        push_qr(primitives, &design.qr_payload, qx, qy, qr_size);
        let v_max = (qr_size / (verify_font_mm * 0.60)).floor().max(6.0) as usize;
        push_text(
            primitives,
            qx,
            qy + qr_size + verify_font_mm + 1.0,
            truncate_chars("VERIFY / MANIFEST", v_max),
            SceneFontRole::Mono,
            verify_font_mm,
            &pal.text_muted,
            SceneTextAlign::Left,
        );
    }
}

fn emit_disc_scene(
    design: &BoxArtDesign,
    flags: &SlotFlags,
    specs: &PhysicalSpecsCatalog,
) -> BoxArtScene {
    let size = specs.media_holder.disc_diameter_mm; // 120.0 mm
    let pal = &design.palette;
    let cx = size * 0.5;
    let cy = size * 0.5;
    let mut primitives = Vec::new();

    push_fill_rect(
        &mut primitives,
        SceneRect {
            x: 0.0,
            y: 0.0,
            w: size,
            h: size,
        },
        &pal.surface,
        1.0,
    );

    if flags.disc || flags.cover || flags.hero {
        let (slot, transform) = if flags.disc {
            (SceneImageSlot::Disc, design.disc_transform.clone())
        } else if flags.cover {
            (SceneImageSlot::Cover, effective_cover_transform(design))
        } else {
            (SceneImageSlot::Hero, effective_hero_transform(design))
        };
        primitives.push(ScenePrimitive::ClippedImage {
            clip_id: "disc-art".to_owned(),
            slot,
            x: 0.0,
            y: 0.0,
            w: size,
            h: size,
            transform,
            default_fit_contain: false,
        });
        push_fill_rect(
            &mut primitives,
            SceneRect {
                x: 0.0,
                y: 0.0,
                w: size,
                h: size,
            },
            "#090A0D",
            0.45,
        );
    } else {
        primitives.push(ScenePrimitive::Circle {
            cx,
            cy,
            r: size * 0.48,
            fill: Some(pal.surface_alt.clone()),
            fill_opacity: 1.0,
            stroke: None,
            stroke_width: 0.0,
            stroke_opacity: 0.0,
        });
    }

    primitives.push(ScenePrimitive::Circle {
        cx,
        cy,
        r: size * 0.46,
        fill: None,
        fill_opacity: 0.0,
        stroke: Some(pal.accent.clone()),
        stroke_width: 1.65,
        stroke_opacity: 1.0,
    });

    push_text(
        &mut primitives,
        cx,
        size * 0.24,
        truncate_chars(&design.title, 26),
        body_font_role(design, true),
        5.1,
        "#F8FAFC",
        SceneTextAlign::Center,
    );
    push_text(
        &mut primitives,
        cx,
        size * 0.78,
        format!("{} · {}", design.catalog_number, store_display_name(design.store)),
        SceneFontRole::Mono,
        2.8,
        &pal.accent,
        SceneTextAlign::Center,
    );
    push_text(
        &mut primitives,
        cx,
        size * 0.84,
        format!(
            "COLDSHELF ARCHIVE · VOL {}/{}",
            design.volume_index, design.total_volumes
        ),
        SceneFontRole::Mono,
        2.3,
        "#D1D5DB",
        SceneTextAlign::Center,
    );

    // Center hub ring + bore
    primitives.push(ScenePrimitive::Circle {
        cx,
        cy,
        r: size * 0.14,
        fill: Some("#E2E8F0".to_owned()),
        fill_opacity: 0.88,
        stroke: None,
        stroke_width: 0.0,
        stroke_opacity: 0.0,
    });
    primitives.push(ScenePrimitive::Circle {
        cx,
        cy,
        r: specs.media_holder.disc_hole_diameter_mm * 0.5,
        fill: Some("#0F172A".to_owned()),
        fill_opacity: 1.0,
        stroke: None,
        stroke_width: 0.0,
        stroke_opacity: 0.0,
    });

    BoxArtScene {
        template: design.template,
        width_mm: size,
        height_mm: size,
        bleed_mm: 0.0,
        include_print_marks: false,
        panels: vec![ScenePanelRegion {
            id: "disc".to_owned(),
            kind: ScenePanelKind::Disc,
            rect: SceneRect {
                x: 0.0,
                y: 0.0,
                w: size,
                h: size,
            },
        }],
        interactive_slots: vec![SceneInteractiveSlot {
            id: "disc-slot".to_owned(),
            slot: SceneImageSlot::Disc,
            rect: SceneRect {
                x: 0.0,
                y: 0.0,
                w: size,
                h: size,
            },
        }],
        primitives,
    }
}

fn emit_print_marks(
    primitives: &mut Vec<ScenePrimitive>,
    design: &BoxArtDesign,
    geom: &TemplateGeometry,
    specs: &PhysicalSpecsCatalog,
) {
    let mark_color = "#323844";
    if design.show_bleed_and_crop_marks {
        let b = geom.bleed_mm;
        let arm_len = 4.5_f32;
        let boxes = if geom.template == BoxArtTemplate::CdJewel {
            let cd_lay = &specs.cd_jewel_layout;
            let front_x = (geom.page_width_mm - cd_lay.booklet_size_mm) * 0.5;
            let tray_x = (geom.page_width_mm - cd_lay.tray_width_mm) * 0.5;
            vec![
                SceneRect {
                    x: front_x,
                    y: geom.origin_y_mm,
                    w: cd_lay.booklet_size_mm,
                    h: cd_lay.booklet_size_mm,
                },
                SceneRect {
                    x: tray_x,
                    y: geom.origin_y_mm + cd_lay.tray_offset_y_mm,
                    w: cd_lay.tray_width_mm,
                    h: cd_lay.tray_height_mm,
                },
            ]
        } else {
            vec![SceneRect {
                x: geom.origin_x_mm,
                y: geom.origin_y_mm,
                w: geom.trim_width_mm,
                h: geom.trim_height_mm,
            }]
        };

        for box_r in boxes {
            for (cx, sx) in [(box_r.x, -1.0_f32), (box_r.x + box_r.w, 1.0_f32)] {
                for (cy, sy) in [(box_r.y, -1.0_f32), (box_r.y + box_r.h, 1.0_f32)] {
                    primitives.push(ScenePrimitive::CropMark {
                        x: cx,
                        y: cy,
                        bleed_mm: b,
                        arm_len_mm: arm_len,
                        sx,
                        sy,
                        color: mark_color.to_owned(),
                        stroke_width: 0.22,
                    });
                }
            }
        }
    }

    if design.show_calibration_ruler {
        let cal = &specs.calibration_ruler;
        primitives.push(ScenePrimitive::CalibrationRuler {
            x: cal.x_mm,
            y: geom.page_height_mm - cal.bottom_offset_mm,
            length_mm: cal.length_mm,
            color: mark_color.to_owned(),
            label: format!(
                "mm · 100% Scale Calibration · ColdShelf Studio ({})",
                design.catalog_number
            ),
            major_tick_mm: cal.major_tick_mm,
            minor_tick_mm: cal.minor_tick_mm,
            label_offset_mm: cal.label_offset_below_line_mm,
        });
    }

    // Subtle non-intrusive attribution strictly in the outer A4 margin (never touching artwork)
    primitives.push(ScenePrimitive::TextLine {
        x: geom.page_width_mm - 12.0,
        y: geom.page_height_mm - 5.0,
        text: "ColdShelf • meganss.com.tr".to_owned(),
        font_role: SceneFontRole::Mono,
        size_mm: 1.8,
        color: "#64748B".to_owned(),
        opacity: 0.78,
        align: SceneTextAlign::Right,
        rotation_deg: 0.0,
    });
}

/// Builds the complete Single-Source Vector Scene IR from a `BoxArtDesign`.
pub fn build_box_art_scene(design: &BoxArtDesign, options: &SceneBuildOptions) -> BoxArtScene {
    let specs = default_physical_specs_catalog();
    let flags = SlotFlags::from_design(design, options);

    if options.target_disc_only {
        return emit_disc_scene(design, &flags, &specs);
    }

    let geom = specs.templates.get(design.template);
    let pal = &design.palette;
    let print_marks = options.include_print_marks;
    let mut primitives = Vec::new();
    let mut panels = Vec::new();
    let mut interactive_slots = Vec::new();

    if print_marks {
        push_fill_rect(
            &mut primitives,
            SceneRect {
                x: 0.0,
                y: 0.0,
                w: geom.page_width_mm,
                h: geom.page_height_mm,
            },
            "#FCFCFA",
            1.0,
        );
    }

    let x0 = geom.origin_x_mm;
    let y0 = geom.origin_y_mm;
    let b = geom.bleed_mm;

    match design.template {
        BoxArtTemplate::BlurayCase | BoxArtTemplate::DvdCase => {
            if print_marks {
                push_fill_rect(
                    &mut primitives,
                    SceneRect {
                        x: x0 - b,
                        y: y0 - b,
                        w: geom.trim_width_mm + b * 2.0,
                        h: geom.trim_height_mm + b * 2.0,
                    },
                    &pal.surface,
                    1.0,
                );
            }

            let spine_x = x0 + geom.back_width_mm;
            let front_x = spine_x + geom.spine_width_mm;

            let back_r = SceneRect {
                x: x0,
                y: y0,
                w: geom.back_width_mm,
                h: geom.trim_height_mm,
            };
            let spine_r = SceneRect {
                x: spine_x,
                y: y0,
                w: geom.spine_width_mm,
                h: geom.trim_height_mm,
            };
            let front_r = SceneRect {
                x: front_x,
                y: y0,
                w: geom.front_width_mm,
                h: geom.trim_height_mm,
            };

            panels.push(ScenePanelRegion {
                id: "back".to_owned(),
                kind: ScenePanelKind::Back,
                rect: back_r,
            });
            panels.push(ScenePanelRegion {
                id: "spine".to_owned(),
                kind: ScenePanelKind::Spine,
                rect: spine_r,
            });
            panels.push(ScenePanelRegion {
                id: "front".to_owned(),
                kind: ScenePanelKind::Front,
                rect: front_r,
            });

            emit_back_panel(&mut primitives, &mut interactive_slots, design, &flags, back_r, "wrap-back");
            emit_spine_panel(&mut primitives, &mut interactive_slots, design, &flags, spine_r, "wrap-spine");
            emit_front_panel(&mut primitives, &mut interactive_slots, design, &flags, front_r, "wrap-front");

            if print_marks {
                if design.show_fold_guides {
                    push_line(
                        &mut primitives,
                        (spine_x, y0),
                        (spine_x, y0 + geom.trim_height_mm),
                        "#F59E0B",
                        0.28,
                        0.85,
                        true,
                    );
                    push_line(
                        &mut primitives,
                        (front_x, y0),
                        (front_x, y0 + geom.trim_height_mm),
                        "#F59E0B",
                        0.28,
                        0.85,
                        true,
                    );
                }
                push_stroke_rect(
                    &mut primitives,
                    SceneRect {
                        x: x0,
                        y: y0,
                        w: geom.trim_width_mm,
                        h: geom.trim_height_mm,
                    },
                    "#5A6270",
                    0.24,
                    0.85,
                );
            }
        }
        BoxArtTemplate::CdJewel => {
            let cd_lay = &specs.cd_jewel_layout;
            let front_size = cd_lay.booklet_size_mm;
            let front_x = (geom.page_width_mm - front_size) * 0.5;
            let front_y = y0;
            if print_marks {
                push_fill_rect(
                    &mut primitives,
                    SceneRect {
                        x: front_x - b,
                        y: front_y - b,
                        w: front_size + b * 2.0,
                        h: front_size + b * 2.0,
                    },
                    &pal.surface,
                    1.0,
                );
            }
            let front_r = SceneRect {
                x: front_x,
                y: front_y,
                w: front_size,
                h: front_size,
            };
            panels.push(ScenePanelRegion {
                id: "front".to_owned(),
                kind: ScenePanelKind::Front,
                rect: front_r,
            });
            emit_front_panel(&mut primitives, &mut interactive_slots, design, &flags, front_r, "cd-front");
            if print_marks {
                push_stroke_rect(&mut primitives, front_r, "#5A6270", 0.24, 0.85);
            }

            let tray_w = cd_lay.tray_width_mm;
            let tray_h = cd_lay.tray_height_mm;
            let tray_x = (geom.page_width_mm - tray_w) * 0.5;
            let tray_y = y0 + cd_lay.tray_offset_y_mm;
            let spine = specs.cd_jewel.spine_width_mm;
            if print_marks {
                push_fill_rect(
                    &mut primitives,
                    SceneRect {
                        x: tray_x - b,
                        y: tray_y - b,
                        w: tray_w + b * 2.0,
                        h: tray_h + b * 2.0,
                    },
                    &pal.surface,
                    1.0,
                );
            }
            let spine_l = SceneRect {
                x: tray_x,
                y: tray_y,
                w: spine,
                h: tray_h,
            };
            let back_r = SceneRect {
                x: tray_x + spine,
                y: tray_y,
                w: tray_w - spine * 2.0,
                h: tray_h,
            };
            let spine_r = SceneRect {
                x: tray_x + tray_w - spine,
                y: tray_y,
                w: spine,
                h: tray_h,
            };
            panels.push(ScenePanelRegion {
                id: "spine".to_owned(),
                kind: ScenePanelKind::Spine,
                rect: spine_l,
            });
            panels.push(ScenePanelRegion {
                id: "back".to_owned(),
                kind: ScenePanelKind::Back,
                rect: back_r,
            });
            panels.push(ScenePanelRegion {
                id: "spine_right".to_owned(),
                kind: ScenePanelKind::Spine,
                rect: spine_r,
            });

            emit_spine_panel(&mut primitives, &mut interactive_slots, design, &flags, spine_l, "cd-spine-l");
            emit_back_panel(&mut primitives, &mut interactive_slots, design, &flags, back_r, "cd-back");
            emit_spine_panel(&mut primitives, &mut interactive_slots, design, &flags, spine_r, "cd-spine-r");

            if print_marks {
                if design.show_fold_guides {
                    push_line(
                        &mut primitives,
                        (tray_x + spine, tray_y),
                        (tray_x + spine, tray_y + tray_h),
                        "#F59E0B",
                        0.28,
                        0.85,
                        true,
                    );
                    push_line(
                        &mut primitives,
                        (tray_x + tray_w - spine, tray_y),
                        (tray_x + tray_w - spine, tray_y + tray_h),
                        "#F59E0B",
                        0.28,
                        0.85,
                        true,
                    );
                }
                push_stroke_rect(
                    &mut primitives,
                    SceneRect {
                        x: tray_x,
                        y: tray_y,
                        w: tray_w,
                        h: tray_h,
                    },
                    "#5A6270",
                    0.24,
                    0.85,
                );
            }
        }
        BoxArtTemplate::GameCard => {
            let w_each = geom.front_width_mm;
            let h = geom.trim_height_mm;
            if print_marks {
                push_fill_rect(
                    &mut primitives,
                    SceneRect {
                        x: x0 - b,
                        y: y0 - b,
                        w: geom.trim_width_mm + b * 2.0,
                        h: h + b * 2.0,
                    },
                    &pal.surface,
                    1.0,
                );
            }
            let front_r = SceneRect {
                x: x0,
                y: y0,
                w: w_each,
                h,
            };
            let back_r = SceneRect {
                x: x0 + w_each,
                y: y0,
                w: geom.back_width_mm,
                h,
            };
            panels.push(ScenePanelRegion {
                id: "front".to_owned(),
                kind: ScenePanelKind::Front,
                rect: front_r,
            });
            panels.push(ScenePanelRegion {
                id: "back".to_owned(),
                kind: ScenePanelKind::Back,
                rect: back_r,
            });
            emit_front_panel(&mut primitives, &mut interactive_slots, design, &flags, front_r, "card-front");
            emit_back_panel(&mut primitives, &mut interactive_slots, design, &flags, back_r, "card-back");

            if print_marks {
                if design.show_fold_guides {
                    push_line(
                        &mut primitives,
                        (x0 + w_each, y0),
                        (x0 + w_each, y0 + h),
                        "#F59E0B",
                        0.28,
                        0.85,
                        true,
                    );
                }
                push_stroke_rect(
                    &mut primitives,
                    SceneRect {
                        x: x0,
                        y: y0,
                        w: geom.trim_width_mm,
                        h,
                    },
                    "#5A6270",
                    0.24,
                    0.85,
                );
            }
        }
        BoxArtTemplate::PapercraftInsert => {
            let tri = &specs.tri_fold;
            let mh = &specs.media_holder;
            let inner_w = tri.inner_width_mm;
            let base_w = tri.base_width_mm;
            let outer_w = tri.outer_width_mm;
            let tab_w = tri.tuck_tab_width_mm;
            let tab_h = tri.tuck_tab_height_mm;
            let top_h = tri.top_flap_height_mm;
            let body_h = tri.body_height_mm;
            let bot_h = tri.bottom_flap_height_mm;
            let taper = tri.flap_taper_mm;

            let body_y = y0 + top_h;
            let center_x = x0 + inner_w;
            let outer_x = center_x + base_w;
            let tab_x = outer_x + outer_w;
            let center_mid = center_x + base_w * 0.5;

            if print_marks {
                push_fill_rect(
                    &mut primitives,
                    SceneRect {
                        x: x0 - b,
                        y: y0 - b,
                        w: geom.trim_width_mm + b * 2.0,
                        h: geom.trim_height_mm + b * 2.0,
                    },
                    &pal.surface,
                    0.14,
                );
            }

            let back_r = SceneRect {
                x: x0,
                y: body_y,
                w: inner_w,
                h: body_h,
            };
            let tray_r = SceneRect {
                x: center_x,
                y: body_y,
                w: base_w,
                h: body_h,
            };
            let front_r = SceneRect {
                x: outer_x,
                y: body_y,
                w: outer_w,
                h: body_h,
            };

            panels.push(ScenePanelRegion {
                id: "back".to_owned(),
                kind: ScenePanelKind::Back,
                rect: back_r,
            });
            panels.push(ScenePanelRegion {
                id: "tray".to_owned(),
                kind: ScenePanelKind::Tray,
                rect: tray_r,
            });
            panels.push(ScenePanelRegion {
                id: "front".to_owned(),
                kind: ScenePanelKind::Front,
                rect: front_r,
            });

            emit_back_panel(&mut primitives, &mut interactive_slots, design, &flags, back_r, "pc-back");
            push_fill_rect(&mut primitives, tray_r, &pal.surface_alt, 1.0);

            if print_marks {
                let top_flap_pts = vec![
                    [center_x, body_y],
                    [center_x + taper, y0],
                    [center_x + base_w - taper, y0],
                    [center_x + base_w, body_y],
                ];
                let bot_flap_pts = vec![
                    [center_x, body_y + body_h],
                    [center_x + base_w, body_y + body_h],
                    [center_x + base_w - taper, body_y + body_h + bot_h],
                    [center_x + taper, body_y + body_h + bot_h],
                ];
                primitives.push(ScenePrimitive::Polygon {
                    points: top_flap_pts,
                    fill: Some(pal.surface_alt.clone()),
                    fill_opacity: 1.0,
                    stroke: Some("#5A6270".to_owned()),
                    stroke_width: 0.24,
                    stroke_opacity: 0.85,
                });
                primitives.push(ScenePrimitive::Polygon {
                    points: bot_flap_pts,
                    fill: Some(pal.surface_alt.clone()),
                    fill_opacity: 1.0,
                    stroke: Some("#5A6270".to_owned()),
                    stroke_width: 0.24,
                    stroke_opacity: 0.85,
                });
                push_text(
                    &mut primitives,
                    center_mid,
                    y0 + top_h * 0.6,
                    "FOLD / TUCK FLAP".to_owned(),
                    SceneFontRole::Mono,
                    1.7,
                    &pal.text_muted,
                    SceneTextAlign::Center,
                );
                push_text(
                    &mut primitives,
                    center_mid,
                    body_y + body_h + bot_h * 0.55,
                    "FOLD / GLUE LIP".to_owned(),
                    SceneFontRole::Mono,
                    1.7,
                    &pal.text_muted,
                    SceneTextAlign::Center,
                );
            }

            push_text(
                &mut primitives,
                center_mid,
                body_y + 10.0,
                "TRI-FOLD MEDIA POCKET".to_owned(),
                SceneFontRole::BodyBold,
                2.5,
                &pal.accent,
                SceneTextAlign::Center,
            );
            for (i, line) in wrap_text(
                &format!("Panels: {:.1} / {:.1} / {:.1} mm", inner_w, base_w, outer_w),
                28,
                2,
            )
            .into_iter()
            .enumerate()
            {
                push_text(
                    &mut primitives,
                    center_mid,
                    body_y + 15.0 + i as f32 * 3.1,
                    line,
                    SceneFontRole::Mono,
                    1.7,
                    &pal.text_muted,
                    SceneTextAlign::Center,
                );
            }

            // Media pocket cutout guide
            let emit_dashed_rect = |prims: &mut Vec<ScenePrimitive>, r: SceneRect| {
                push_line(prims, (r.x, r.y), (r.x + r.w, r.y), &pal.accent, 0.35, 0.9, true);
                push_line(prims, (r.x + r.w, r.y), (r.x + r.w, r.y + r.h), &pal.accent, 0.35, 0.9, true);
                push_line(prims, (r.x + r.w, r.y + r.h), (r.x, r.y + r.h), &pal.accent, 0.35, 0.9, true);
                push_line(prims, (r.x, r.y + r.h), (r.x, r.y), &pal.accent, 0.35, 0.9, true);
            };

            match design.media_holder {
                MediaHolderKind::MicroSd => {
                    let sw = mh.micro_sd_pocket_w_mm;
                    let sh = mh.micro_sd_pocket_h_mm;
                    let cy = body_y + body_h * 0.48;
                    let offsets: Vec<f32> = if design.micro_sd_backup_slot {
                        vec![-mh.papercraft_micro_sd_dual_offset_mm, mh.papercraft_micro_sd_dual_offset_mm]
                    } else {
                        vec![0.0]
                    };
                    for dx in offsets {
                        emit_dashed_rect(
                            &mut primitives,
                            SceneRect {
                                x: center_mid + dx - sw * 0.5,
                                y: cy - sh * 0.5,
                                w: sw,
                                h: sh,
                            },
                        );
                    }
                    push_text(
                        &mut primitives,
                        center_mid,
                        cy + sh * 0.5 + 7.0,
                        format!("MICROSD ({sw:.1}x{sh:.1} mm)"),
                        SceneFontRole::Mono,
                        1.9,
                        &pal.text_primary,
                        SceneTextAlign::Center,
                    );
                }
                MediaHolderKind::FullSd => {
                    let sw = mh.full_sd_pocket_w_mm;
                    let sh = mh.full_sd_pocket_h_mm;
                    let cy = body_y + body_h * 0.48;
                    emit_dashed_rect(
                        &mut primitives,
                        SceneRect {
                            x: center_mid - sw * 0.5,
                            y: cy - sh * 0.5,
                            w: sw,
                            h: sh,
                        },
                    );
                    push_text(
                        &mut primitives,
                        center_mid,
                        cy + sh * 0.5 + 7.0,
                        format!("FULL SD ({sw:.1}x{sh:.1} mm)"),
                        SceneFontRole::Mono,
                        1.9,
                        &pal.text_primary,
                        SceneTextAlign::Center,
                    );
                }
                MediaHolderKind::ModularUsb => {
                    let usb = design.usb_cradle.clamped();
                    let bw = usb.body_width_mm + mh.usb_clearance_mm;
                    let bl = usb.body_length_mm + mh.usb_clearance_mm;
                    let dock_w = match usb.connector {
                        UsbConnectorKind::UsbA => mh.usb_a_socket_w_mm,
                        UsbConnectorKind::UsbC => mh.usb_c_socket_w_mm,
                    };
                    let dock_d = match usb.connector {
                        UsbConnectorKind::UsbA => mh.usb_a_socket_d_mm,
                        UsbConnectorKind::UsbC => mh.usb_c_socket_d_mm,
                    };
                    let total_h = bl + dock_d;
                    let top_y = body_y + (body_h - total_h) * 0.5;
                    emit_dashed_rect(
                        &mut primitives,
                        SceneRect {
                            x: center_mid - dock_w * 0.5,
                            y: top_y,
                            w: dock_w,
                            h: dock_d,
                        },
                    );
                    emit_dashed_rect(
                        &mut primitives,
                        SceneRect {
                            x: center_mid - bw * 0.5,
                            y: top_y + dock_d,
                            w: bw,
                            h: bl,
                        },
                    );
                    push_text(
                        &mut primitives,
                        center_mid,
                        top_y + dock_d + bl * 0.5,
                        format!(
                            "USB {:.0}x{:.0}x{:.0}mm",
                            usb.body_width_mm, usb.body_thickness_mm, usb.body_length_mm
                        ),
                        SceneFontRole::Mono,
                        1.8,
                        &pal.text_primary,
                        SceneTextAlign::Center,
                    );
                }
                MediaHolderKind::OpticalDisc => {
                    let pocket = tri.media_pocket_size_mm;
                    let sy = body_y + (body_h - pocket) * 0.5;
                    emit_dashed_rect(
                        &mut primitives,
                        SceneRect {
                            x: center_mid - pocket * 0.5,
                            y: sy,
                            w: pocket,
                            h: pocket,
                        },
                    );
                    push_text(
                        &mut primitives,
                        center_mid,
                        sy + pocket * 0.5,
                        "MEDIA POCKET".to_owned(),
                        SceneFontRole::Mono,
                        1.9,
                        &pal.text_primary,
                        SceneTextAlign::Center,
                    );
                }
            }

            push_text(
                &mut primitives,
                center_mid,
                body_y + body_h - 6.0,
                format!(
                    "{} · VOL {}/{}",
                    design.catalog_number, design.volume_index, design.total_volumes
                ),
                SceneFontRole::Mono,
                1.85,
                &pal.text_muted,
                SceneTextAlign::Center,
            );

            emit_front_panel(&mut primitives, &mut interactive_slots, design, &flags, front_r, "pc-front");

            let tab_y0 = body_y + (body_h - tab_h) * 0.5;
            let tab_y1 = tab_y0 + tab_h;
            if print_marks {
                let tab_pts = vec![
                    [tab_x, tab_y0],
                    [tab_x + tab_w, tab_y0 + tri.tab_taper_mm],
                    [tab_x + tab_w, tab_y1 - tri.tab_taper_mm],
                    [tab_x, tab_y1],
                ];
                primitives.push(ScenePrimitive::Polygon {
                    points: tab_pts,
                    fill: Some(pal.surface_alt.clone()),
                    fill_opacity: 1.0,
                    stroke: Some("#5A6270".to_owned()),
                    stroke_width: 0.24,
                    stroke_opacity: 0.85,
                });

                let slit_x = x0 + 5.0;
                push_line(
                    &mut primitives,
                    (slit_x, tab_y0),
                    (slit_x, tab_y1),
                    &pal.accent,
                    0.35,
                    0.9,
                    true,
                );

                push_stroke_rect(
                    &mut primitives,
                    SceneRect {
                        x: x0,
                        y: body_y,
                        w: inner_w + base_w + outer_w,
                        h: body_h,
                    },
                    "#5A6270",
                    0.24,
                    0.85,
                );

                if design.show_fold_guides {
                    push_line(
                        &mut primitives,
                        (center_x, body_y),
                        (center_x, body_y + body_h),
                        "#F59E0B",
                        0.25,
                        0.85,
                        true,
                    );
                    push_line(
                        &mut primitives,
                        (outer_x, body_y),
                        (outer_x, body_y + body_h),
                        "#F59E0B",
                        0.25,
                        0.85,
                        true,
                    );
                    push_line(
                        &mut primitives,
                        (tab_x, tab_y0),
                        (tab_x, tab_y1),
                        "#F59E0B",
                        0.25,
                        0.85,
                        true,
                    );
                    push_line(
                        &mut primitives,
                        (center_x, body_y),
                        (center_x + base_w, body_y),
                        "#F59E0B",
                        0.25,
                        0.85,
                        true,
                    );
                    push_line(
                        &mut primitives,
                        (center_x, body_y + body_h),
                        (center_x + base_w, body_y + body_h),
                        "#F59E0B",
                        0.25,
                        0.85,
                        true,
                    );
                }
            }
        }
        BoxArtTemplate::StickerSheet => {
            let stk = &specs.sticker_sheet;
            if !print_marks {
                push_fill_rect(
                    &mut primitives,
                    SceneRect {
                        x: 0.0,
                        y: 0.0,
                        w: geom.page_width_mm,
                        h: geom.page_height_mm,
                    },
                    "#FCFCFA",
                    1.0,
                );
            }
            panels.push(ScenePanelRegion {
                id: "sticker_sheet".to_owned(),
                kind: ScenePanelKind::StickerSheet,
                rect: SceneRect {
                    x: 0.0,
                    y: 0.0,
                    w: geom.page_width_mm,
                    h: geom.page_height_mm,
                },
            });

            push_text(
                &mut primitives,
                x0,
                y0 - 7.0,
                format!(
                    "ColdShelf Label Sheet — {} ({})",
                    truncate_chars(&design.title, 38),
                    design.catalog_number
                ),
                SceneFontRole::BodyBold,
                3.4,
                "#181B22",
                SceneTextAlign::Left,
            );

            let cover_t = effective_cover_transform(design);
            for zone in &stk.zones {
                let lx = zone.x_mm;
                let ly = zone.y_mm;
                let lw = zone.w_mm;
                let lh = zone.h_mm;
                let box_rect = SceneRect {
                    x: lx,
                    y: ly,
                    w: lw,
                    h: lh,
                };
                push_fill_rect(&mut primitives, box_rect, &pal.surface, 1.0);
                push_fill_rect(
                    &mut primitives,
                    SceneRect {
                        w: stk.accent_bar_width_mm,
                        ..box_rect
                    },
                    &pal.accent,
                    1.0,
                );
                push_stroke_rect(&mut primitives, box_rect, &pal.accent, 0.3, 0.85);

                let is_tall = lh >= 55.0;
                let cover_rect = if is_tall && flags.cover {
                    let cr = SceneRect {
                        x: lx + 6.5,
                        y: ly + 6.0,
                        w: stk.cover_thumb_w_mm,
                        h: stk.cover_thumb_h_mm,
                    };
                    push_fill_rect(&mut primitives, cr, &pal.surface_alt, 1.0);
                    primitives.push(ScenePrimitive::ClippedImage {
                        clip_id: format!("stk-cov-{}", zone.id),
                        slot: SceneImageSlot::Cover,
                        x: cr.x,
                        y: cr.y,
                        w: cr.w,
                        h: cr.h,
                        transform: cover_t.clone(),
                        default_fit_contain: false,
                    });
                    push_stroke_rect(&mut primitives, cr, &pal.accent, 0.2, 0.8);
                    Some(cr)
                } else {
                    None
                };

                let qr_size = if design.show_qr_code {
                    if is_tall {
                        stk.tall_qr_mm
                    } else {
                        stk.short_qr_mm
                    }
                } else {
                    0.0
                };
                let qr_x = lx + lw - qr_size - 4.0;
                if qr_size > 0.0 {
                    push_qr(
                        &mut primitives,
                        &design.qr_payload,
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

                push_text(
                    &mut primitives,
                    text_start_x,
                    ly + if is_tall { 12.0 } else { 8.5 },
                    truncate_chars(&zone.label, max_kind),
                    SceneFontRole::Mono,
                    kind_font_mm,
                    &pal.accent,
                    SceneTextAlign::Left,
                );
                push_text(
                    &mut primitives,
                    text_start_x,
                    ly + if is_tall { 23.0 } else { 16.5 },
                    truncate_chars(&design.title, max_title),
                    body_font_role(design, true),
                    title_font_mm,
                    &pal.text_primary,
                    SceneTextAlign::Left,
                );
                push_text(
                    &mut primitives,
                    text_start_x,
                    ly + if is_tall { 32.0 } else { 24.0 },
                    truncate_chars(
                        &format!(
                            "{} · {} · v{}",
                            design.catalog_number,
                            store_display_name(design.store),
                            design.build_version
                        ),
                        max_meta,
                    ),
                    SceneFontRole::Mono,
                    meta_font_mm,
                    &pal.text_muted,
                    SceneTextAlign::Left,
                );
                if is_tall {
                    if let Some(ref dev) = design.developer {
                        push_text(
                            &mut primitives,
                            text_start_x,
                            ly + 40.0,
                            truncate_chars(dev, max_meta),
                            SceneFontRole::Mono,
                            meta_font_mm,
                            &pal.text_muted,
                            SceneTextAlign::Left,
                        );
                    }
                }
            }
        }
    }

    if print_marks {
        emit_print_marks(&mut primitives, design, &geom, &specs);
    }

    BoxArtScene {
        template: design.template,
        width_mm: geom.page_width_mm,
        height_mm: geom.page_height_mm,
        bleed_mm: geom.bleed_mm,
        include_print_marks: print_marks,
        panels,
        interactive_slots,
        primitives,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print_studio::palette::preset_palette;
    use crate::print_studio::templates::template_geometry;
    use crate::print_studio::PaletteMode;
    use crate::print_studio::UsbCradleSpec;

    fn sample_design(template: BoxArtTemplate) -> BoxArtDesign {
        BoxArtDesign {
            schema_version: 2,
            design_id: None,
            game_key: "steam:620".to_owned(),
            template,
            palette_mode: PaletteMode::TactileObsidian,
            palette: preset_palette(PaletteMode::TactileObsidian, None),
            front_style: FrontCoverStyle::HeaderBand,
            cover_image_path: None,
            hero_image_path: None,
            logo_image_path: None,
            cover_zoom: 1.0,
            cover_offset_x: 0.0,
            cover_offset_y: 0.0,
            hero_zoom: 1.0,
            hero_offset_x: 0.0,
            hero_offset_y: 0.0,
            spine_alignment: SpineAlignment::Center,
            spine_title_bold: true,
            show_catalog_number: true,
            show_store_badge: true,
            show_hero_strip: true,
            show_description: true,
            show_specs_table: true,
            show_qr_code: true,
            show_bleed_and_crop_marks: true,
            show_fold_guides: true,
            show_calibration_ruler: true,
            title: "Portal 2".to_owned(),
            subtitle: Some("Co-Op Preservation Edition".to_owned()),
            store: StoreKind::Steam,
            catalog_number: "#007".to_owned(),
            developer: Some("Valve".to_owned()),
            publisher: Some("Valve".to_owned()),
            release_year: Some("2011".to_owned()),
            genres: vec!["Puzzle".to_owned()],
            description: Some("Test description for single-source scene engine.".to_owned()),
            build_version: "14289103".to_owned(),
            archive_id: Some("arch-620".to_owned()),
            media_label: Some("USB-64GB".to_owned()),
            volume_index: 1,
            total_volumes: 1,
            original_size_bytes: 10_000_000_000,
            compressed_size_bytes: 5_000_000_000,
            qr_payload: "coldshelf://steam/620".to_owned(),
            cover_transform: ImageSlotTransform::default(),
            hero_transform: ImageSlotTransform::default(),
            logo_transform: ImageSlotTransform::default(),
            show_logo: true,
            back_bg_image_path: None,
            back_bg_transform: ImageSlotTransform::default(),
            screenshot_paths: Vec::new(),
            screenshot_transforms: Vec::new(),
            show_screenshots: true,
            spine_image_path: None,
            spine_transform: ImageSlotTransform::default(),
            disc_image_path: None,
            disc_transform: ImageSlotTransform::default(),
            font_family: "sans".to_owned(),
            front_overlay_style: "gradient".to_owned(),
            front_overlay_opacity: 0.72,
            age_rating: Some("PEGI 12".to_owned()),
            edition_badge: Some("COLLECTOR".to_owned()),
            feature_tags: vec!["BLAKE3".to_owned()],
            case_plastic_color: "#0b3d91".to_owned(),
            finish_style: "glossy".to_owned(),
            border_frame: "thin".to_owned(),
            back_pattern: "grid".to_owned(),
            media_holder: MediaHolderKind::ModularUsb,
            usb_cradle: UsbCradleSpec::default(),
            micro_sd_backup_slot: false,
        }
    }

    #[test]
    fn scene_ir_builds_all_six_templates_with_and_without_print_marks() {
        let templates = [
            BoxArtTemplate::BlurayCase,
            BoxArtTemplate::DvdCase,
            BoxArtTemplate::CdJewel,
            BoxArtTemplate::GameCard,
            BoxArtTemplate::PapercraftInsert,
            BoxArtTemplate::StickerSheet,
        ];

        for tpl in templates {
            let design = sample_design(tpl);
            let geom = template_geometry(tpl);

            let sheet = build_box_art_scene(
                &design,
                &SceneBuildOptions {
                    include_print_marks: true,
                    ..Default::default()
                },
            );
            assert_eq!(sheet.width_mm, geom.page_width_mm);
            assert_eq!(sheet.height_mm, geom.page_height_mm);
            assert!(sheet.include_print_marks);
            assert!(!sheet.panels.is_empty());
            assert!(sheet
                .primitives
                .iter()
                .any(|p| matches!(p, ScenePrimitive::CropMark { .. })));
            assert!(sheet
                .primitives
                .iter()
                .any(|p| matches!(p, ScenePrimitive::CalibrationRuler { .. })));

            let has_margin_credit = sheet.primitives.iter().any(|p| match p {
                ScenePrimitive::TextLine { text, x, y, .. } => {
                    text == "ColdShelf • meganss.com.tr"
                        && *x > geom.page_width_mm - 20.0
                        && *y > geom.page_height_mm - 7.5
                }
                _ => false,
            });
            assert!(
                has_margin_credit,
                "Print sheet for {tpl:?} must include non-intrusive meganss.com.tr margin credit"
            );

            let clean_3d = build_box_art_scene(
                &design,
                &SceneBuildOptions {
                    include_print_marks: false,
                    ..Default::default()
                },
            );
            assert!(!clean_3d.include_print_marks);
            assert!(!clean_3d
                .primitives
                .iter()
                .any(|p| matches!(p, ScenePrimitive::CropMark { .. })));
            assert!(!clean_3d
                .primitives
                .iter()
                .any(|p| matches!(p, ScenePrimitive::CalibrationRuler { .. })));
            assert!(!clean_3d.primitives.iter().any(|p| match p {
                ScenePrimitive::TextLine { text, .. } => text == "ColdShelf • meganss.com.tr",
                _ => false,
            }));
        }

        let disc_scene = build_box_art_scene(
            &sample_design(BoxArtTemplate::BlurayCase),
            &SceneBuildOptions {
                include_print_marks: false,
                target_disc_only: true,
                ..Default::default()
            },
        );
        assert_eq!(disc_scene.width_mm, 120.0);
        assert_eq!(disc_scene.height_mm, 120.0);
        assert_eq!(disc_scene.panels[0].kind, ScenePanelKind::Disc);
    }
}
