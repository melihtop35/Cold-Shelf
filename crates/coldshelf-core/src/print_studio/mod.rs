use crate::error::{ColdShelfError, Result};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

/// Supported 300 DPI archival physical box art & sticker sheet templates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CaseTemplate {
    Ps4Ps5Bluray,
    StandardDvd,
    CdJewel,
    MediaStickerSheet,
}

impl CaseTemplate {
    /// Returns `(page_width_mm, page_height_mm)` in A4 orientation for this template.
    pub const fn page_dimensions_mm(self) -> (u32, u32) {
        match self {
            // Landscape A4 fits full 273mm front+spine+back wraps without shrinking.
            Self::Ps4Ps5Bluray | Self::StandardDvd => (297, 210),
            // Portrait A4 fits CD Jewel front+tray inserts and 2x3 sticker labels.
            Self::CdJewel | Self::MediaStickerSheet => (210, 297),
        }
    }
}

/// Request payload for generating a print-ready A4 case insert or media sticker sheet PDF.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PrintCaseRequest {
    pub template: CaseTemplate,
    pub title: String,
    pub store: String,
    pub build_version: String,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub archive_id: Option<String>,
    pub volume_index: u32,
    pub total_volumes: u32,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub cover_image_path: Option<PathBuf>,
    pub output_pdf_path: PathBuf,
}

/// Summary returned after writing a PDF to disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PrintCaseResult {
    pub output_pdf_path: PathBuf,
    pub template: CaseTemplate,
    pub page_width_mm: u32,
    pub page_height_mm: u32,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub bytes_written: u64,
    pub embedded_cover_image: bool,
}

struct JpegImageInfo<'a> {
    width: u32,
    height: u32,
    components: u8,
    bytes: &'a [u8],
}

fn mm_to_pt(mm: f64) -> f64 {
    mm * 72.0 / 25.4
}

fn escape_pdf_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let c = if ch.is_ascii() && !ch.is_ascii_control() {
            ch
        } else {
            // Map common Turkish Latin-extended letters cleanly into ASCII fallback
            // so built-in Helvetica WinAnsi PDF fonts never drop glyphs.
            match ch {
                'ç' => 'c',
                'Ç' => 'C',
                'ğ' => 'g',
                'Ğ' => 'G',
                'ı' => 'i',
                'İ' => 'I',
                'ö' => 'o',
                'Ö' => 'O',
                'ş' => 's',
                'Ş' => 'S',
                'ü' => 'u',
                'Ü' => 'U',
                _ => '?',
            }
        };
        match c {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            _ => out.push(c),
        }
    }
    out
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    let count = input.chars().count();
    if count <= max_chars {
        input.to_owned()
    } else {
        let mut s: String = input.chars().take(max_chars.saturating_sub(3)).collect();
        s.push_str("...");
        s
    }
}

fn parse_jpeg_header(bytes: &[u8]) -> Option<JpegImageInfo<'_>> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut i = 2usize;
    while i + 3 < bytes.len() {
        if bytes[i] != 0xFF {
            i += 1;
            continue;
        }
        while i < bytes.len() && bytes[i] == 0xFF {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let marker = bytes[i];
        i += 1;
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            continue;
        }
        if i + 1 >= bytes.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > bytes.len() {
            break;
        }
        if matches!(marker, 0xC0..=0xC2) && seg_len >= 8 {
            let height = u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]) as u32;
            let width = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
            let components = bytes[i + 7];
            if width > 0 && height > 0 && matches!(components, 1 | 3 | 4) {
                return Some(JpegImageInfo {
                    width,
                    height,
                    components,
                    bytes,
                });
            }
        }
        i += seg_len;
    }
    None
}

fn draw_rect(buf: &mut String, x_mm: f64, y_mm: f64, w_mm: f64, h_mm: f64) {
    let _ = writeln!(
        buf,
        "{:.2} {:.2} {:.2} {:.2} re",
        mm_to_pt(x_mm),
        mm_to_pt(y_mm),
        mm_to_pt(w_mm),
        mm_to_pt(h_mm)
    );
}

fn draw_crop_marks(buf: &mut String, x_mm: f64, y_mm: f64, w_mm: f64, h_mm: f64) {
    let tick = 4.0;
    let gap = 1.5;
    let corners = [
        (x_mm, y_mm, -1.0, -1.0),
        (x_mm + w_mm, y_mm, 1.0, -1.0),
        (x_mm, y_mm + h_mm, -1.0, 1.0),
        (x_mm + w_mm, y_mm + h_mm, 1.0, 1.0),
    ];
    let _ = writeln!(buf, "q 0.5 w 0.15 0.15 0.15 RG [] 0 d");
    for (cx, cy, dx, dy) in corners {
        let _ = writeln!(
            buf,
            "{:.2} {:.2} m {:.2} {:.2} l S",
            mm_to_pt(cx + dx * gap),
            mm_to_pt(cy),
            mm_to_pt(cx + dx * (gap + tick)),
            mm_to_pt(cy)
        );
        let _ = writeln!(
            buf,
            "{:.2} {:.2} m {:.2} {:.2} l S",
            mm_to_pt(cx),
            mm_to_pt(cy + dy * gap),
            mm_to_pt(cx),
            mm_to_pt(cy + dy * (gap + tick))
        );
    }
    let _ = writeln!(buf, "Q");
}

fn draw_text(
    buf: &mut String,
    font: &str,
    size_pt: f64,
    x_mm: f64,
    y_mm: f64,
    rgb: (f64, f64, f64),
    text: &str,
) {
    let escaped = escape_pdf_text(text);
    let _ = writeln!(
        buf,
        "BT /{font} {size_pt:.1} Tf {:.3} {:.3} {:.3} rg 1 0 0 1 {:.2} {:.2} Tm ({escaped}) Tj ET",
        rgb.0,
        rgb.1,
        rgb.2,
        mm_to_pt(x_mm),
        mm_to_pt(y_mm)
    );
}

fn draw_rotated_text(
    buf: &mut String,
    font: &str,
    size_pt: f64,
    x_mm: f64,
    y_mm: f64,
    rgb: (f64, f64, f64),
    text: &str,
) {
    let escaped = escape_pdf_text(text);
    // 90 degrees CCW for spine readability bottom-to-top.
    let _ = writeln!(
        buf,
        "BT /{font} {size_pt:.1} Tf {:.3} {:.3} {:.3} rg 0 1 -1 0 {:.2} {:.2} Tm ({escaped}) Tj ET",
        rgb.0,
        rgb.1,
        rgb.2,
        mm_to_pt(x_mm),
        mm_to_pt(y_mm)
    );
}

fn draw_cover_art_box(
    buf: &mut String,
    x_mm: f64,
    y_mm: f64,
    w_mm: f64,
    h_mm: f64,
    jpeg: Option<&JpegImageInfo<'_>>,
) -> bool {
    if let Some(img) = jpeg {
        let aspect_box = w_mm / h_mm;
        let aspect_img = img.width as f64 / img.height as f64;
        let (draw_w, draw_h) = if aspect_img > aspect_box {
            (w_mm, w_mm / aspect_img)
        } else {
            (h_mm * aspect_img, h_mm)
        };
        let draw_x = x_mm + (w_mm - draw_w) / 2.0;
        let draw_y = y_mm + (h_mm - draw_h) / 2.0;
        let _ = writeln!(
            buf,
            "q {:.2} 0 0 {:.2} {:.2} {:.2} cm /Im1 Do Q",
            mm_to_pt(draw_w),
            mm_to_pt(draw_h),
            mm_to_pt(draw_x),
            mm_to_pt(draw_y)
        );
        true
    } else {
        let _ = writeln!(buf, "q 0.08 0.13 0.21 rg");
        draw_rect(buf, x_mm, y_mm, w_mm, h_mm);
        let _ = writeln!(buf, "f Q");
        draw_text(
            buf,
            "F2",
            12.0,
            x_mm + 6.0,
            y_mm + h_mm / 2.0,
            (0.42, 0.72, 0.96),
            "COLDSHELF PHYSICAL PRESERVATION",
        );
        false
    }
}

fn render_full_wrap_case(
    buf: &mut String,
    request: &PrintCaseRequest,
    jpeg: Option<&JpegImageInfo<'_>>,
    height_mm: f64,
) -> bool {
    let (page_w, page_h) = request.template.page_dimensions_mm();
    let back_w = 129.0;
    let spine_w = 15.0;
    let front_w = 129.0;
    let total_w = back_w + spine_w + front_w;
    let origin_x = (page_w as f64 - total_w) / 2.0;
    let origin_y = (page_h as f64 - height_mm) / 2.0;

    // Dark archival base fill + white border trim frame
    let _ = writeln!(buf, "q 0.06 0.09 0.14 rg");
    draw_rect(buf, origin_x, origin_y, total_w, height_mm);
    let _ = writeln!(buf, "f Q");

    draw_crop_marks(buf, origin_x, origin_y, total_w, height_mm);

    // Outer frame & dashed spine fold guides
    let _ = writeln!(buf, "q 0.7 0.7 0.75 RG 0.6 w");
    draw_rect(buf, origin_x, origin_y, total_w, height_mm);
    let _ = writeln!(buf, "S [4 3] 0 d");
    for fold_x in [origin_x + back_w, origin_x + back_w + spine_w] {
        let _ = writeln!(
            buf,
            "{:.2} {:.2} m {:.2} {:.2} l S",
            mm_to_pt(fold_x),
            mm_to_pt(origin_y),
            mm_to_pt(fold_x),
            mm_to_pt(origin_y + height_mm)
        );
    }
    let _ = writeln!(buf, "Q");

    // Top banner stripe across full wrap
    let banner_h = 12.0;
    let _ = writeln!(buf, "q 0.09 0.36 0.56 rg");
    draw_rect(buf, origin_x, origin_y + height_mm - banner_h, total_w, banner_h);
    let _ = writeln!(buf, "f Q");

    let template_label = match request.template {
        CaseTemplate::Ps4Ps5Bluray => "COLDSHELF // BLU-RAY CASE EDITION",
        CaseTemplate::StandardDvd => "COLDSHELF // DVD CASE EDITION",
        _ => "COLDSHELF EDITION",
    };
    draw_text(
        buf,
        "F2",
        9.0,
        origin_x + back_w + spine_w + 6.0,
        origin_y + height_mm - 8.2,
        (0.95, 0.98, 1.0),
        template_label,
    );
    draw_text(
        buf,
        "F1",
        8.0,
        origin_x + 6.0,
        origin_y + height_mm - 8.2,
        (0.90, 0.95, 1.0),
        "READ-ONLY COLD STORAGE ARCHIVE // 300 DPI A4 PRINT",
    );

    // Front cover artwork area
    let front_x = origin_x + back_w + spine_w;
    let art_pad = 7.0;
    let art_h = height_mm - banner_h - 32.0;
    let embedded = draw_cover_art_box(
        buf,
        front_x + art_pad,
        origin_y + 25.0,
        front_w - art_pad * 2.0,
        art_h,
        jpeg,
    );

    draw_text(
        buf,
        "F2",
        13.0,
        front_x + art_pad,
        origin_y + 15.0,
        (0.96, 0.98, 1.0),
        &truncate_chars(&request.title, 30),
    );
    draw_text(
        buf,
        "F1",
        8.5,
        front_x + art_pad,
        origin_y + 8.5,
        (0.65, 0.78, 0.90),
        &format!(
            "{}  |  Build {}  |  Vol {}/{}",
            request.store.to_uppercase(),
            request.build_version,
            request.volume_index,
            request.total_volumes
        ),
    );

    // Spine text (rotated 90 degrees CCW)
    let spine_text = format!(
        "{}  [{} Vol {}/{}]",
        truncate_chars(&request.title, 28),
        request.store.to_uppercase(),
        request.volume_index,
        request.total_volumes
    );
    draw_rotated_text(
        buf,
        "F2",
        10.0,
        origin_x + back_w + 10.2,
        origin_y + 14.0,
        (0.95, 0.97, 1.0),
        &spine_text,
    );

    // Back cover archival provenance & recovery block
    draw_text(
        buf,
        "F2",
        12.0,
        origin_x + 8.0,
        origin_y + height_mm - 26.0,
        (0.95, 0.97, 1.0),
        &truncate_chars(&request.title, 30),
    );
    let archive_id_str = request
        .archive_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("UNASSIGNED");
    let lines = [
        format!("Source Store: {}", request.store.to_uppercase()),
        format!("Build / Version: {}", request.build_version),
        format!("Volume: {} of {}", request.volume_index, request.total_volumes),
        format!("Archive UUID: {}", truncate_chars(archive_id_str, 38)),
        "Format: Zstd + BLAKE3 + coldshelf.toml v1.0".to_owned(),
        "Recovery: coldshelf-cli restore <vol1> <dest>".to_owned(),
    ];
    for (idx, line) in lines.iter().enumerate() {
        draw_text(
            buf,
            "F1",
            8.5,
            origin_x + 8.0,
            origin_y + height_mm - 40.0 - (idx as f64 * 7.5),
            (0.78, 0.85, 0.93),
            line,
        );
    }
    draw_text(
        buf,
        "F1",
        7.5,
        origin_x + 8.0,
        origin_y + 8.5,
        (0.55, 0.65, 0.78),
        "Preserved with ColdShelf Digital Legacy Engine",
    );

    embedded
}

fn render_cd_jewel(
    buf: &mut String,
    request: &PrintCaseRequest,
    jpeg: Option<&JpegImageInfo<'_>>,
) -> bool {
    let origin_x = 30.0;
    // Upper panel: 120x120mm Front Booklet Insert
    let front_y = 152.0;
    let _ = writeln!(buf, "q 0.06 0.09 0.14 rg");
    draw_rect(buf, origin_x + 15.0, front_y, 120.0, 120.0);
    let _ = writeln!(buf, "f Q");
    draw_crop_marks(buf, origin_x + 15.0, front_y, 120.0, 120.0);

    let embedded = draw_cover_art_box(buf, origin_x + 22.0, front_y + 24.0, 106.0, 88.0, jpeg);
    draw_text(
        buf,
        "F2",
        11.0,
        origin_x + 22.0,
        front_y + 13.0,
        (0.96, 0.98, 1.0),
        &truncate_chars(&request.title, 26),
    );
    draw_text(
        buf,
        "F1",
        8.0,
        origin_x + 22.0,
        front_y + 6.5,
        (0.68, 0.80, 0.92),
        &format!(
            "COLDSHELF // {} // VOL {}/{}",
            request.store.to_uppercase(),
            request.volume_index,
            request.total_volumes
        ),
    );

    // Lower panel: 150x118mm Back Tray Card (6mm spine + 138mm tray + 6mm spine)
    let tray_y = 20.0;
    let _ = writeln!(buf, "q 0.07 0.11 0.17 rg");
    draw_rect(buf, origin_x, tray_y, 150.0, 118.0);
    let _ = writeln!(buf, "f 0.65 0.72 0.80 RG 0.5 w [4 3] 0 d");
    for fold_x in [origin_x + 6.0, origin_x + 144.0] {
        let _ = writeln!(
            buf,
            "{:.2} {:.2} m {:.2} {:.2} l S",
            mm_to_pt(fold_x),
            mm_to_pt(tray_y),
            mm_to_pt(fold_x),
            mm_to_pt(tray_y + 118.0)
        );
    }
    let _ = writeln!(buf, "Q");
    draw_crop_marks(buf, origin_x, tray_y, 150.0, 118.0);

    let spine_label = format!(
        "{} [Vol {}/{}]",
        truncate_chars(&request.title, 22),
        request.volume_index,
        request.total_volumes
    );
    draw_rotated_text(
        buf,
        "F2",
        7.5,
        origin_x + 4.3,
        tray_y + 10.0,
        (0.95, 0.97, 1.0),
        &spine_label,
    );
    draw_rotated_text(
        buf,
        "F2",
        7.5,
        origin_x + 148.3,
        tray_y + 10.0,
        (0.95, 0.97, 1.0),
        &spine_label,
    );

    draw_text(
        buf,
        "F2",
        11.0,
        origin_x + 14.0,
        tray_y + 98.0,
        (0.96, 0.98, 1.0),
        &truncate_chars(&request.title, 32),
    );
    draw_text(
        buf,
        "F1",
        8.5,
        origin_x + 14.0,
        tray_y + 84.0,
        (0.75, 0.84, 0.93),
        &format!(
            "Store: {}  |  Build: {}",
            request.store.to_uppercase(),
            request.build_version
        ),
    );
    draw_text(
        buf,
        "F1",
        8.0,
        origin_x + 14.0,
        tray_y + 72.0,
        (0.75, 0.84, 0.93),
        &format!(
            "Archive ID: {}",
            request
                .archive_id
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or("UNASSIGNED")
        ),
    );
    draw_text(
        buf,
        "F1",
        7.5,
        origin_x + 14.0,
        tray_y + 14.0,
        (0.55, 0.68, 0.82),
        "CD JEWEL TRAY INSERT // 300 DPI A4 // COLDSHELF PRESERVATION",
    );

    embedded
}

fn render_sticker_sheet(buf: &mut String, request: &PrintCaseRequest) {
    draw_text(
        buf,
        "F2",
        12.0,
        15.0,
        280.0,
        (0.10, 0.15, 0.22),
        "COLDSHELF // USB / MICROSD / OPTICAL SLEEVE STICKER SHEET (A4 300 DPI)",
    );

    let card_w = 85.0;
    let card_h = 74.0;
    let gap_x = 10.0;
    let gap_y = 10.0;
    let start_x = 15.0;
    let start_y = 24.0;

    let archive_id_short = request
        .archive_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(|s| truncate_chars(s, 24))
        .unwrap_or_else(|| "UNASSIGNED".to_owned());

    for row in 0..3 {
        for col in 0..2 {
            let slot = row * 2 + col + 1;
            let x = start_x + col as f64 * (card_w + gap_x);
            let y = start_y + (2 - row) as f64 * (card_h + gap_y);
            let _ = writeln!(buf, "q 0.06 0.10 0.16 rg");
            draw_rect(buf, x, y, card_w, card_h);
            let _ = writeln!(buf, "f 0.45 0.55 0.65 RG 0.5 w [3 2] 0 d");
            draw_rect(buf, x, y, card_w, card_h);
            let _ = writeln!(buf, "S Q");

            let _ = writeln!(buf, "q 0.09 0.36 0.56 rg");
            draw_rect(buf, x, y + card_h - 10.0, card_w, 10.0);
            let _ = writeln!(buf, "f Q");

            draw_text(
                buf,
                "F2",
                7.5,
                x + 4.0,
                y + card_h - 6.8,
                (0.95, 0.98, 1.0),
                &format!("COLDSHELF LABEL #{slot}"),
            );
            draw_text(
                buf,
                "F2",
                10.0,
                x + 4.0,
                y + card_h - 20.0,
                (0.96, 0.98, 1.0),
                &truncate_chars(&request.title, 22),
            );
            draw_text(
                buf,
                "F1",
                8.0,
                x + 4.0,
                y + card_h - 32.0,
                (0.75, 0.84, 0.94),
                &format!("Store: {}", request.store.to_uppercase()),
            );
            draw_text(
                buf,
                "F1",
                8.0,
                x + 4.0,
                y + card_h - 42.0,
                (0.75, 0.84, 0.94),
                &format!(
                    "Volume: {} / {}   Build: {}",
                    request.volume_index, request.total_volumes, request.build_version
                ),
            );
            draw_text(
                buf,
                "F1",
                7.0,
                x + 4.0,
                y + 12.0,
                (0.55, 0.68, 0.82),
                &format!("ID: {archive_id_short}"),
            );
        }
    }
}

fn assemble_pdf_bytes(
    page_w_pt: f64,
    page_h_pt: f64,
    content_stream: &[u8],
    jpeg: Option<&JpegImageInfo<'_>>,
) -> Vec<u8> {
    let mut pdf = Vec::with_capacity(content_stream.len() + 2048);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets = Vec::new();
    let push_obj = |out: &mut Vec<u8>, id: usize, body: &[u8], offsets: &mut Vec<usize>| {
        offsets.push(out.len());
        out.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        if !body.ends_with(b"\n") {
            out.push(b'\n');
        }
        out.extend_from_slice(b"endobj\n");
    };

    // 1: Catalog
    push_obj(
        &mut pdf,
        1,
        b"<< /Type /Catalog /Pages 2 0 R >>",
        &mut offsets,
    );
    // 2: Pages
    push_obj(
        &mut pdf,
        2,
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        &mut offsets,
    );

    let xobject_entry = if jpeg.is_some() {
        " /XObject << /Im1 7 0 R >>"
    } else {
        ""
    };
    let page_dict = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w_pt:.2} {page_h_pt:.2}] /Resources << /Font << /F1 4 0 R /F2 5 0 R >>{xobject_entry} >> /Contents 6 0 R >>"
    );
    // 3: Page
    push_obj(&mut pdf, 3, page_dict.as_bytes(), &mut offsets);
    // 4: Helvetica
    push_obj(
        &mut pdf,
        4,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        &mut offsets,
    );
    // 5: Helvetica-Bold
    push_obj(
        &mut pdf,
        5,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>",
        &mut offsets,
    );

    // 6: Content stream
    let mut obj6 = format!("<< /Length {} >>\nstream\n", content_stream.len()).into_bytes();
    obj6.extend_from_slice(content_stream);
    obj6.extend_from_slice(b"\nendstream");
    push_obj(&mut pdf, 6, &obj6, &mut offsets);

    // 7: Optional JPEG Image XObject
    if let Some(img) = jpeg {
        let cs = match img.components {
            1 => "/DeviceGray",
            4 => "/DeviceCMYK",
            _ => "/DeviceRGB",
        };
        let mut obj7 = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {cs} /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            img.width,
            img.height,
            img.bytes.len()
        )
        .into_bytes();
        obj7.extend_from_slice(img.bytes);
        obj7.extend_from_slice(b"\nendstream");
        push_obj(&mut pdf, 7, &obj7, &mut offsets);
    }

    let xref_offset = pdf.len();
    let total_objs = offsets.len() + 1;
    let _ = writeln!(String::new());
    pdf.extend_from_slice(format!("xref\n0 {total_objs}\n0000000000 65535 f \n").as_bytes());
    for off in offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size {total_objs} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n")
            .as_bytes(),
    );
    pdf
}

/// Generates a 300 DPI print-ready A4 physical case insert or media sticker sheet PDF.
pub fn generate_case_pdf(request: &PrintCaseRequest) -> Result<PrintCaseResult> {
    if request.title.trim().is_empty() {
        return Err(ColdShelfError::InvalidPath(
            "Title cannot be empty when generating PDF.".to_owned(),
        ));
    }

    if let Some(parent) = request.output_pdf_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let raw_cover = request
        .cover_image_path
        .as_deref()
        .filter(|p| p.is_file())
        .and_then(|p| fs::read(p).ok());
    let jpeg_info = raw_cover.as_deref().and_then(parse_jpeg_header);

    let (page_w_mm, page_h_mm) = request.template.page_dimensions_mm();
    let mut stream = String::with_capacity(4096);
    let embedded_cover_image = match request.template {
        CaseTemplate::Ps4Ps5Bluray => {
            render_full_wrap_case(&mut stream, request, jpeg_info.as_ref(), 161.0)
        }
        CaseTemplate::StandardDvd => {
            render_full_wrap_case(&mut stream, request, jpeg_info.as_ref(), 183.0)
        }
        CaseTemplate::CdJewel => render_cd_jewel(&mut stream, request, jpeg_info.as_ref()),
        CaseTemplate::MediaStickerSheet => {
            render_sticker_sheet(&mut stream, request);
            false
        }
    };

    let pdf_bytes = assemble_pdf_bytes(
        mm_to_pt(page_w_mm as f64),
        mm_to_pt(page_h_mm as f64),
        stream.as_bytes(),
        if embedded_cover_image {
            jpeg_info.as_ref()
        } else {
            None
        },
    );

    fs::write(&request.output_pdf_path, &pdf_bytes)?;

    Ok(PrintCaseResult {
        output_pdf_path: request.output_pdf_path.clone(),
        template: request.template,
        page_width_mm: page_w_mm,
        page_height_mm: page_h_mm,
        bytes_written: pdf_bytes.len() as u64,
        embedded_cover_image,
    })
}

/// Convenience helper for generating directly to a path without mutating caller options.
pub fn default_pdf_filename(title: &str, template: CaseTemplate) -> String {
    let slug: String = title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let suffix = match template {
        CaseTemplate::Ps4Ps5Bluray => "bluray",
        CaseTemplate::StandardDvd => "dvd",
        CaseTemplate::CdJewel => "cd-jewel",
        CaseTemplate::MediaStickerSheet => "stickers",
    };
    format!(
        "{}-{suffix}-a4.pdf",
        slug.trim_matches('-').replace("--", "-")
    )
}

#[allow(dead_code)]
fn _keep_path_import(_: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn generates_all_four_a4_pdf_templates_without_external_deps() {
        let tmp = tempdir().unwrap();
        let templates = [
            CaseTemplate::Ps4Ps5Bluray,
            CaseTemplate::StandardDvd,
            CaseTemplate::CdJewel,
            CaseTemplate::MediaStickerSheet,
        ];

        for template in templates {
            let out_pdf = tmp
                .path()
                .join(default_pdf_filename("Portal 2: Türkçe Sürüm", template));
            let res = generate_case_pdf(&PrintCaseRequest {
                template,
                title: "Portal 2: Türkçe Sürüm".to_owned(),
                store: "steam".to_owned(),
                build_version: "14289103".to_owned(),
                archive_id: Some("uuid-1234-5678".to_owned()),
                volume_index: 1,
                total_volumes: 2,
                cover_image_path: None,
                output_pdf_path: out_pdf.clone(),
            })
            .unwrap();

            assert!(res.bytes_written > 400);
            let bytes = fs::read(&out_pdf).unwrap();
            assert!(bytes.starts_with(b"%PDF-1.4"));
            assert!(bytes.ends_with(b"%%EOF\n"));
        }
    }

    #[test]
    fn embeds_valid_jpeg_xobject_into_bluray_case_pdf() {
        let tmp = tempdir().unwrap();
        // Minimal valid JPEG SOI + SOF0 (64x96 RGB) + EOI header for DCTDecode embedding test
        let fake_jpeg = [
            0xFF, 0xD8, // SOI
            0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x60, 0x00, 0x40, 0x03, // SOF0 96x64 RGB
            0x01, 0x11, 0x00, 0x02, 0x11, 0x00, 0x03, 0x11, 0x00, 0xFF, 0xD9, // EOI
        ];
        let cover_path = tmp.path().join("cover.jpg");
        fs::write(&cover_path, fake_jpeg).unwrap();

        let out_pdf = tmp.path().join("with-cover.pdf");
        let res = generate_case_pdf(&PrintCaseRequest {
            template: CaseTemplate::Ps4Ps5Bluray,
            title: "Astro Duel 2".to_owned(),
            store: "epic".to_owned(),
            build_version: "1.0.5".to_owned(),
            archive_id: Some("arch-001".to_owned()),
            volume_index: 1,
            total_volumes: 1,
            cover_image_path: Some(cover_path),
            output_pdf_path: out_pdf.clone(),
        })
        .unwrap();

        assert!(res.embedded_cover_image);
        let text = String::from_utf8_lossy(&fs::read(&out_pdf).unwrap()).into_owned();
        assert!(text.contains("/Filter /DCTDecode"));
        assert!(text.contains("/XObject << /Im1 7 0 R >>"));
    }
}
