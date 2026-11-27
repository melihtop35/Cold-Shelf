use super::model::{
    BoxArtTemplate, MediaHolderKind, StlExportMode, TemplateGeometry, UsbCradleSpec,
};
use super::physical_specs::tri_fold_envelope_spec;
use std::path::{Path, PathBuf};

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
                origin_y_mm: 20.0,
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
                origin_y_mm: 9.0,
                landscape: true,
            }
        }
        BoxArtTemplate::CdJewel => {
            let page_width_mm = 210.0;
            let page_height_mm = 297.0;
            let trim_width_mm = 150.0;
            let trim_height_mm = 252.0;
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
                origin_y_mm: 18.0,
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
            let tri = tri_fold_envelope_spec();
            TemplateGeometry {
                template,
                page_width_mm,
                page_height_mm,
                trim_width_mm: tri.total_width_mm,
                trim_height_mm: tri.total_height_mm,
                bleed_mm: 3.0,
                spine_width_mm: tri.base_width_mm,
                front_width_mm: tri.outer_width_mm,
                back_width_mm: tri.inner_width_mm,
                origin_x_mm: (page_width_mm - tri.total_width_mm) / 2.0,
                origin_y_mm: 20.0,
                landscape: true,
            }
        }
        BoxArtTemplate::StickerSheet => {
            let page_width_mm = 210.0;
            let page_height_mm = 297.0;
            let trim_width_mm = 176.0;
            let trim_height_mm = 238.0;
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
                origin_y_mm: 24.0,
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

/// Persistent subfolder for 3D viewer PNG snapshots (`<base>/Snapshots`).
pub fn snapshots_output_dir(base_print_dir: &Path) -> PathBuf {
    base_print_dir.join("Snapshots")
}

/// Persistent subfolder for 1:1 millimeter 3D-printable STL models (`<base>/Models3D`).
pub fn models_3d_output_dir(base_print_dir: &Path) -> PathBuf {
    base_print_dir.join("Models3D")
}

fn sanitize_ascii_slug(input: &str, max_len: usize, fallback: &str) -> String {
    let mut clean = String::with_capacity(input.len());
    let mut prev_underscore = false;
    for ch in input.chars() {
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
            if !prev_underscore && !clean.is_empty() {
                clean.push('_');
            }
            prev_underscore = true;
        } else {
            clean.push(mapped);
            prev_underscore = false;
        }
    }
    let trimmed = clean.trim_matches('_');
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed.chars().take(max_len).collect()
    }
}

fn catalog_digits(catalog_number: &str) -> String {
    let digits: String = catalog_number
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        "000".to_owned()
    } else {
        digits
    }
}

fn template_label(template: BoxArtTemplate) -> &'static str {
    match template {
        BoxArtTemplate::BlurayCase => "Bluray",
        BoxArtTemplate::DvdCase => "Dvd",
        BoxArtTemplate::CdJewel => "CdJewel",
        BoxArtTemplate::GameCard => "GameCard",
        BoxArtTemplate::PapercraftInsert => "Papercraft",
        BoxArtTemplate::StickerSheet => "Stickers",
    }
}

/// Generates a clean, readable PDF filename such as `ColdShelf_004_Portal_2_Bluray_A4.pdf`.
pub fn format_box_art_filename(
    catalog_number: &str,
    title: &str,
    template: BoxArtTemplate,
) -> String {
    let num_tag = catalog_digits(catalog_number);
    let title_part = sanitize_ascii_slug(title, 48, "Untitled");
    let tpl_label = template_label(template);
    format!("ColdShelf_{num_tag}_{title_part}_{tpl_label}_A4.pdf")
}

/// Generates a clean 3D snapshot filename such as `ColdShelf_004_Portal_2_Bluray_3D.png`.
pub fn format_snapshot_filename(
    catalog_number: &str,
    title: &str,
    template: BoxArtTemplate,
) -> String {
    let num_tag = catalog_digits(catalog_number);
    let title_part = sanitize_ascii_slug(title, 40, "Untitled");
    let tpl_label = template_label(template);
    format!("ColdShelf_{num_tag}_{title_part}_{tpl_label}_3D.png")
}

/// Generates a descriptive 1:1 STL filename such as `ColdShelf_004_Bluray_ModularUSB_18x8x45mm.stl`.
pub fn format_stl_filename(
    catalog_number: &str,
    template: BoxArtTemplate,
    mode: StlExportMode,
    holder: MediaHolderKind,
    usb: &UsbCradleSpec,
) -> String {
    let num_tag = catalog_digits(catalog_number);
    let tpl_label = template_label(template);
    let mode_tag = match mode {
        StlExportMode::SnapInAdapter => "Adapter_",
        StlExportMode::FullPrintableCase => "",
    };
    let holder_tag = match holder {
        MediaHolderKind::OpticalDisc => "OpticalDisc".to_owned(),
        MediaHolderKind::MicroSd => "MicroSD".to_owned(),
        MediaHolderKind::FullSd => "FullSD".to_owned(),
        MediaHolderKind::ModularUsb => {
            let clamped = usb.clamped();
            format!(
                "ModularUSB_{}x{}x{}mm",
                clamped.body_width_mm.round() as u32,
                clamped.body_thickness_mm.round() as u32,
                clamped.body_length_mm.round() as u32
            )
        }
    };
    format!("ColdShelf_{num_tag}_{tpl_label}_{mode_tag}{holder_tag}.stl")
}
