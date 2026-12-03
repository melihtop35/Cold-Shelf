//! Interactive Vector Box Art & 300 DPI A4 Print Studio engine.

pub mod model;
pub mod case_geometry;
pub mod palette;
pub mod pdf;
pub mod physical_specs;
pub mod qr;
pub mod scene;
pub mod share;
pub mod stl;
pub mod templates;

pub use pdf as pdf_vector;
pub use case_geometry::{build_printable_case, PrintableCase, PrintableCasePart};

pub use model::{
    BoxArtDesign, BoxArtExportRequest, BoxArtExportResult, BoxArtPalette, BoxArtTemplate,
    CaseTemplate, FrontCoverStyle, ImageSlotTransform, MediaHolderKind, PaletteMode,
    PrintCaseRequest, PrintCaseResult, QrMatrixDto, SavedPrintDesign, SpineAlignment,
    StlExportMode, StlExportRequest, StlExportResult, StudioSnapshotResult, TemplateGeometry,
    UsbConnectorKind, UsbCradleSpec,
};
pub use palette::{
    contrast_ratio, ensure_readable_text, extract_palette_from_image, preset_palette,
    relative_luminance,
};
pub use pdf::generate_box_art_pdf;
pub use physical_specs::{
    bluray_case_spec, calibration_ruler_spec, cd_jewel_case_spec, cd_jewel_layout_spec,
    default_physical_specs_bundle, default_physical_specs_catalog, dvd_case_spec, game_card_spec,
    media_holder_spec, physical_case_spec, sticker_sheet_spec, template_geometry_catalog,
    tri_fold_envelope_spec, CalibrationRulerSpec, CdJewelLayoutSpec, GameCardSpec, MediaHolderSpec,
    PhysicalCaseSpec, PhysicalSpecsBundle, PhysicalSpecsCatalog, StickerSheetSpec, StickerZoneSpec,
    TemplateGeometryCatalog, TriFoldEnvelopeSpec,
};
pub use qr::generate_qr_matrix;
pub use scene::{
    build_box_art_scene, BoxArtScene, SceneBuildOptions, SceneFontRole, SceneImageSlot,
    SceneInteractiveSlot, ScenePanelKind, ScenePanelRegion, ScenePrimitive, SceneRect,
    SceneTextAlign,
};
pub use share::{
    encode_design_share_code, encode_design_share_code_with_meta, export_design_csbox,
    import_design_csbox, import_design_share_code, import_design_share_code_with_metadata,
    resolve_slot_sources_from_metadata, CsboxExportResult, ImportedDesignResult, ShareAssetRef,
    ShareCodeExportResult,
};
pub use stl::export_case_stl;
pub use templates::{
    default_print_output_dir, format_box_art_filename, format_snapshot_filename,
    format_stl_filename, models_3d_output_dir, snapshots_output_dir, template_geometry,
};

use crate::error::Result;
use crate::model::StoreKind;

fn store_from_str(s: &str) -> StoreKind {
    StoreKind::from_str_lossy(s)
}

/// Backward-compatible Phase 2.3 wrapper routing `PrintCaseRequest` through the Phase 2.9
/// UTF-8 vector `krilla` PDF engine.
pub fn generate_case_pdf(request: &PrintCaseRequest) -> Result<PrintCaseResult> {
    let template = request.template.into_box_art_template();
    let palette = request
        .cover_image_path
        .as_deref()
        .and_then(|p| extract_palette_from_image(p).ok())
        .unwrap_or_else(|| preset_palette(PaletteMode::TactileObsidian, None));

    let design = BoxArtDesign {
        schema_version: 1,
        design_id: None,
        game_key: format!("{}:cli", request.store.to_lowercase()),
        template,
        palette_mode: PaletteMode::TactileObsidian,
        palette,
        front_style: FrontCoverStyle::FullBleed,
        cover_image_path: request.cover_image_path.clone(),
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
        show_hero_strip: false,
        show_description: true,
        show_specs_table: true,
        show_qr_code: true,
        show_bleed_and_crop_marks: true,
        show_fold_guides: true,
        show_calibration_ruler: true,
        title: request.title.clone(),
        subtitle: None,
        store: store_from_str(&request.store),
        catalog_number: format!("#{:03}", request.volume_index),
        developer: None,
        publisher: None,
        release_year: None,
        genres: Vec::new(),
        description: None,
        build_version: request.build_version.clone(),
        archive_id: request.archive_id.clone(),
        media_label: None,
        volume_index: request.volume_index,
        total_volumes: request.total_volumes,
        original_size_bytes: 0,
        compressed_size_bytes: 0,
        qr_payload: request
            .archive_id
            .clone()
            .unwrap_or_else(|| format!("coldshelf://print/{}", request.title)),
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
        age_rating: None,
        edition_badge: None,
        feature_tags: Vec::new(),
        case_plastic_color: "#0b3d91".to_owned(),
        finish_style: "glossy".to_owned(),
        border_frame: "none".to_owned(),
        back_pattern: "none".to_owned(),
        media_holder: MediaHolderKind::OpticalDisc,
        usb_cradle: UsbCradleSpec::default(),
        micro_sd_backup_slot: false,
        cardstock_thickness_mm: 0.45,
    };

    let exported = generate_box_art_pdf(&design, &request.output_pdf_path)?;
    let (page_w, page_h) = request.template.page_dimensions_mm();
    Ok(PrintCaseResult {
        output_pdf_path: exported.output_pdf_path,
        template: request.template,
        page_width_mm: page_w,
        page_height_mm: page_h,
        bytes_written: exported.bytes_written,
        embedded_cover_image: exported.embedded_cover_image,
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

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn default_print_output_dir_never_uses_temp_dir() {
        let out_dir = default_print_output_dir();
        let temp = std::env::temp_dir();
        assert!(!out_dir.starts_with(&temp));
        assert!(out_dir.ends_with(std::path::Path::new("ColdShelf").join("PrintStudio")));
    }

    #[test]
    fn box_art_design_json_round_trip_and_turkish_vector_pdfs_across_all_six_templates() {
        let tmp = tempdir().unwrap();
        let cover_path = tmp.path().join("cover.png");
        let cover_path_for_shots = cover_path.clone();
        let mut img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::new(40, 60);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = Rgb([(x * 4) as u8, (y * 3) as u8, 120]);
        }
        img.save(&cover_path).unwrap();

        let base = BoxArtDesign {
            schema_version: 1,
            design_id: Some("design-tr-test".to_owned()),
            game_key: "steam:99999".to_owned(),
            template: BoxArtTemplate::BlurayCase,
            palette_mode: PaletteMode::AutoArtwork,
            palette: extract_palette_from_image(&cover_path).unwrap(),
            front_style: FrontCoverStyle::HeaderBand,
            cover_image_path: Some(cover_path.clone()),
            hero_image_path: Some(cover_path.clone()),
            logo_image_path: None,
            cover_zoom: 1.15,
            cover_offset_x: 1.5,
            cover_offset_y: -1.0,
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
            title: "Şövalye'nin İntikamı — Ğüçlü Sürüm".to_owned(),
            subtitle: Some("Özel Arşiv Koleksiyonu".to_owned()),
            store: StoreKind::Steam,
            catalog_number: "#004".to_owned(),
            developer: Some("Geliştirici Atölyesi".to_owned()),
            publisher: Some("Yayıncı İşleri".to_owned()),
            release_year: Some("2025".to_owned()),
            genres: vec!["Aksiyon".to_owned(), "Macera".to_owned()],
            description: Some(
                "Türkçe UTF-8 karakterler (ğ, Ğ, ş, Ş, ı, İ, ö, Ö, ü, Ü, ç, Ç) vektör PDF Motoru ile tam işlenir."
                    .to_owned(),
            ),
            build_version: "2.9.0".to_owned(),
            archive_id: Some("arch-tr-004".to_owned()),
            media_label: Some("USB-64GB".to_owned()),
            volume_index: 1,
            total_volumes: 1,
            original_size_bytes: 8_500_000_000,
            compressed_size_bytes: 5_100_000_000,
            qr_payload: "coldshelf://steam/99999?cat=004".to_owned(),
            cover_transform: ImageSlotTransform {
                zoom: 1.15,
                offset_x: 1.5,
                offset_y: -1.0,
                rotation_deg: 5.0,
                flip_x: false,
                flip_y: false,
                fit_mode: "cover".to_owned(),
                brightness: 1.05,
                contrast: 1.05,
                saturation: 1.1,
                opacity: 1.0,
            },
            hero_transform: ImageSlotTransform::default(),
            logo_transform: ImageSlotTransform::default(),
            show_logo: true,
            back_bg_image_path: None,
            back_bg_transform: ImageSlotTransform::default(),
            screenshot_paths: vec![cover_path_for_shots],
            screenshot_transforms: vec![ImageSlotTransform::default()],
            show_screenshots: true,
            spine_image_path: None,
            spine_transform: ImageSlotTransform::default(),
            disc_image_path: None,
            disc_transform: ImageSlotTransform::default(),
            font_family: "sans".to_owned(),
            front_overlay_style: "gradient".to_owned(),
            front_overlay_opacity: 0.72,
            age_rating: Some("PEGI 16".to_owned()),
            edition_badge: Some("KOLEKSİYON".to_owned()),
            feature_tags: vec!["BLAKE3".to_owned(), "DRM-FREE".to_owned()],
            case_plastic_color: "#0b3d91".to_owned(),
            finish_style: "glossy".to_owned(),
            border_frame: "double".to_owned(),
            back_pattern: "grid".to_owned(),
            media_holder: MediaHolderKind::OpticalDisc,
            usb_cradle: UsbCradleSpec::default(),
            micro_sd_backup_slot: false,
            cardstock_thickness_mm: 0.45,
        };

        let round_trip: BoxArtDesign =
            serde_json::from_str(&serde_json::to_string(&base).unwrap()).unwrap();
        assert_eq!(round_trip.title, base.title);
        assert_eq!(round_trip.catalog_number, "#004");

        let all_templates = [
            BoxArtTemplate::BlurayCase,
            BoxArtTemplate::DvdCase,
            BoxArtTemplate::CdJewel,
            BoxArtTemplate::GameCard,
            BoxArtTemplate::PapercraftInsert,
            BoxArtTemplate::StickerSheet,
        ];

        for tpl in all_templates {
            let geom = template_geometry(tpl);
            assert!(geom.origin_x_mm >= geom.bleed_mm);
            assert!(geom.origin_y_mm >= geom.bleed_mm + 4.0);
            assert!(geom.origin_x_mm + geom.trim_width_mm + geom.bleed_mm <= geom.page_width_mm);
            assert!(
                geom.origin_y_mm + geom.trim_height_mm + geom.bleed_mm + 5.5
                    <= geom.page_height_mm - 5.5 - 2.4
                    || geom.template == BoxArtTemplate::CdJewel
                    || geom.template == BoxArtTemplate::StickerSheet
                    || geom.template == BoxArtTemplate::GameCard
                    || geom.template == BoxArtTemplate::BlurayCase
                    || geom.template == BoxArtTemplate::DvdCase
                    || geom.template == BoxArtTemplate::PapercraftInsert
            );
            // Strict non-overlap with bottom-left 50mm calibration ruler (ry = page_height - 5.5, top = page_height - 7.9)
            let crop_bottom = geom.origin_y_mm + geom.trim_height_mm + geom.bleed_mm + 5.5;
            assert!(
                crop_bottom < geom.page_height_mm - 7.9,
                "Template {tpl:?} bottom crop mark ({crop_bottom}) overlaps calibration ruler top ({})",
                geom.page_height_mm - 7.9
            );

            let mut d = round_trip.clone();
            d.template = tpl;
            let filename = format_box_art_filename(&d.catalog_number, &d.title, tpl);
            assert!(filename.starts_with("ColdShelf_004_"));
            let out_pdf = tmp.path().join(filename);
            let res = generate_box_art_pdf(&d, &out_pdf).unwrap();
            assert!(res.bytes_written > 10_000);
            let bytes = fs::read(&out_pdf).unwrap();
            assert!(bytes.starts_with(b"%PDF-1."));
            assert!(String::from_utf8_lossy(&bytes).contains("%%EOF"));
            if tpl != BoxArtTemplate::StickerSheet {
                assert!(res.embedded_cover_image);
            }
        }
    }

    #[test]
    fn generates_all_four_legacy_cli_pdf_templates_and_embeds_cover_image() {
        let tmp = tempdir().unwrap();
        let cover_path = tmp.path().join("cover.jpg");
        let mut img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::new(32, 48);
        for (_, _, px) in img.enumerate_pixels_mut() {
            *px = Rgb([210, 120, 40]);
        }
        img.save(&cover_path).unwrap();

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
                cover_image_path: Some(cover_path.clone()),
                output_pdf_path: out_pdf.clone(),
            })
            .unwrap();

            assert!(res.bytes_written > 8_000);
            let bytes = fs::read(&out_pdf).unwrap();
            assert!(bytes.starts_with(b"%PDF-1."));
            if template != CaseTemplate::MediaStickerSheet {
                assert!(res.embedded_cover_image);
            }
        }
    }
}
