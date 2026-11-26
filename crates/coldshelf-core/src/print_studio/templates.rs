use super::model::{BoxArtTemplate, TemplateGeometry};
use std::path::PathBuf;

/// Returns millimeter coordinates & fold dimensions on A4 for each physical Print Studio template.
pub fn template_geometry(template: BoxArtTemplate) -> TemplateGeometry {
    match template {
        BoxArtTemplate::BlurayCase => {
            let page_width_mm = 297.0;
            let page_height_mm = 210.0;
            let trim_width_mm = 273.0;
            let trim_height_mm = 161.0;
            let spine_width_mm = 14.0;
            let half = (trim_width_mm - spine_width_mm) / 2.0;
            TemplateGeometry {
                template,
                page_width_mm,
                page_height_mm,
                trim_width_mm,
                trim_height_mm,
                bleed_mm: 3.0,
                spine_width_mm,
                front_width_mm: half,
                back_width_mm: half,
                origin_x_mm: (page_width_mm - trim_width_mm) / 2.0,
                origin_y_mm: (page_height_mm - trim_height_mm) / 2.0,
                landscape: true,
            }
        }
        BoxArtTemplate::DvdCase => {
            let page_width_mm = 297.0;
            let page_height_mm = 210.0;
            let trim_width_mm = 273.0;
            let trim_height_mm = 183.0;
            let spine_width_mm = 14.0;
            let half = (trim_width_mm - spine_width_mm) / 2.0;
            TemplateGeometry {
                template,
                page_width_mm,
                page_height_mm,
                trim_width_mm,
                trim_height_mm,
                bleed_mm: 3.0,
                spine_width_mm,
                front_width_mm: half,
                back_width_mm: half,
                origin_x_mm: (page_width_mm - trim_width_mm) / 2.0,
                origin_y_mm: (page_height_mm - trim_height_mm) / 2.0,
                landscape: true,
            }
        }
        BoxArtTemplate::CdJewel => {
            let page_width_mm = 210.0;
            let page_height_mm = 297.0;
            let trim_width_mm = 150.0;
            let trim_height_mm = 250.0;
            TemplateGeometry {
                template,
                page_width_mm,
                page_height_mm,
                trim_width_mm,
                trim_height_mm,
                bleed_mm: 3.0,
                spine_width_mm: 6.5,
                front_width_mm: 120.0,
                back_width_mm: 137.0,
                origin_x_mm: (page_width_mm - trim_width_mm) / 2.0,
                origin_y_mm: 20.0,
                landscape: false,
            }
        }
        BoxArtTemplate::GameCard => {
            let page_width_mm = 210.0;
            let page_height_mm = 297.0;
            let trim_width_mm = 126.0;
            let trim_height_mm = 88.0;
            TemplateGeometry {
                template,
                page_width_mm,
                page_height_mm,
                trim_width_mm,
                trim_height_mm,
                bleed_mm: 3.0,
                spine_width_mm: 0.0,
                front_width_mm: 63.0,
                back_width_mm: 63.0,
                origin_x_mm: (page_width_mm - trim_width_mm) / 2.0,
                origin_y_mm: (page_height_mm - trim_height_mm) / 2.0,
                landscape: false,
            }
        }
        BoxArtTemplate::PapercraftInsert => {
            let page_width_mm = 297.0;
            let page_height_mm = 210.0;
            let trim_width_mm = 240.0;
            let trim_height_mm = 150.0;
            TemplateGeometry {
                template,
                page_width_mm,
                page_height_mm,
                trim_width_mm,
                trim_height_mm,
                bleed_mm: 3.0,
                spine_width_mm: 60.0,
                front_width_mm: 90.0,
                back_width_mm: 90.0,
                origin_x_mm: (page_width_mm - trim_width_mm) / 2.0,
                origin_y_mm: (page_height_mm - trim_height_mm) / 2.0,
                landscape: true,
            }
        }
        BoxArtTemplate::StickerSheet => {
            let page_width_mm = 210.0;
            let page_height_mm = 297.0;
            let trim_width_mm = 176.0;
            let trim_height_mm = 246.0;
            TemplateGeometry {
                template,
                page_width_mm,
                page_height_mm,
                trim_width_mm,
                trim_height_mm,
                bleed_mm: 2.0,
                spine_width_mm: 0.0,
                front_width_mm: 84.0,
                back_width_mm: 84.0,
                origin_x_mm: (page_width_mm - trim_width_mm) / 2.0,
                origin_y_mm: 22.0,
                landscape: false,
            }
        }
    }
}

/// Persistent user-accessible default Print Studio export directory (`Documents/ColdShelf/PrintStudio`).
/// Never resolves inside OS temp directories.
pub fn default_print_output_dir() -> PathBuf {
    dirs::document_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Documents")))
        .unwrap_or_else(|| PathBuf::from("ColdShelfDocs"))
        .join("ColdShelf")
        .join("PrintStudio")
}

/// Generates a clean, readable PDF filename such as `ColdShelf_004_Portal_2_Bluray_A4.pdf`.
pub fn format_box_art_filename(
    catalog_number: &str,
    title: &str,
    template: BoxArtTemplate,
) -> String {
    let digits: String = catalog_number
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    let num_tag = if digits.is_empty() {
        "000".to_owned()
    } else {
        digits
    };

    let mut clean_title = String::with_capacity(title.len());
    let mut prev_underscore = false;
    for ch in title.chars() {
        let mapped = match ch {
            'ç' | 'Ç' => 'c',
            'ğ' | 'Ğ' => 'g',
            'ı' | 'İ' => 'I',
            'ö' | 'Ö' => 'o',
            'ş' | 'Ş' => 's',
            'ü' | 'Ü' => 'u',
            c if c.is_ascii_alphanumeric() => c,
            _ => '_',
        };
        if mapped == '_' {
            if !prev_underscore && !clean_title.is_empty() {
                clean_title.push('_');
            }
            prev_underscore = true;
        } else {
            clean_title.push(mapped);
            prev_underscore = false;
        }
    }
    let trimmed_title = clean_title.trim_matches('_');
    let title_part = if trimmed_title.is_empty() {
        "Untitled".to_owned()
    } else {
        trimmed_title.chars().take(48).collect()
    };

    let tpl_label = match template {
        BoxArtTemplate::BlurayCase => "Bluray",
        BoxArtTemplate::DvdCase => "Dvd",
        BoxArtTemplate::CdJewel => "CdJewel",
        BoxArtTemplate::GameCard => "GameCard",
        BoxArtTemplate::PapercraftInsert => "Papercraft",
        BoxArtTemplate::StickerSheet => "Stickers",
    };

    format!("ColdShelf_{num_tag}_{title_part}_{tpl_label}_A4.pdf")
}
