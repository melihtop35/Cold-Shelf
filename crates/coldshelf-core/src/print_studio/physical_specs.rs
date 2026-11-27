//! Single source of truth for 1:1 millimeter physical case geometry,
//! modular internal media holders, tolerances, calibration marks, and template specs.
//!
//! Exported to TypeScript (`src/types/generated/ipc-types.ts` +
//! `src/types/generated/physical-specs.json`) via `ts-rs` and `ipc_contract`
//! so 2D SVG, 3D Three.js, A4 PDF, and 1:1 binary STL share identical
//! dimensions with zero drift.

use super::model::{BoxArtTemplate, TemplateGeometry};
use serde::{Deserialize, Serialize};

/// Exact outer and wall dimensions of a physical optical media case in millimeters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PhysicalCaseSpec {
    pub template: BoxArtTemplate,
    pub outer_width_mm: f32,
    pub outer_height_mm: f32,
    pub outer_depth_mm: f32,
    pub wall_thickness_mm: f32,
    pub back_depth_mm: f32,
    pub front_depth_mm: f32,
    pub flat_hinge_gap_mm: f32,
    pub wrap_width_mm: f32,
    pub wrap_height_mm: f32,
    pub spine_width_mm: f32,
}

/// CD Jewel booklet & tray layout specifications in millimeters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CdJewelLayoutSpec {
    pub booklet_size_mm: f32,
    pub tray_width_mm: f32,
    pub tray_height_mm: f32,
    pub back_inlay_width_mm: f32,
    pub tray_offset_y_mm: f32,
    pub disc_radius_mm: f32,
}

/// Folded collector Game Card physical specifications in millimeters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GameCardSpec {
    pub width_mm: f32,
    pub height_mm: f32,
    pub corner_radius_mm: f32,
    pub thickness_mm: f32,
    pub bevel_mm: f32,
}

/// Individual die-cut sticker zone bounds in A4 sheet millimeter coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StickerZoneSpec {
    pub id: String,
    pub label: String,
    pub x_mm: f32,
    pub y_mm: f32,
    pub w_mm: f32,
    pub h_mm: f32,
}

/// Complete A4 sticker sheet layout specifications in millimeters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StickerSheetSpec {
    pub page_width_mm: f32,
    pub page_height_mm: f32,
    pub origin_x_mm: f32,
    pub origin_y_mm: f32,
    pub trim_width_mm: f32,
    pub trim_height_mm: f32,
    pub bleed_mm: f32,
    pub accent_bar_width_mm: f32,
    pub cover_thumb_w_mm: f32,
    pub cover_thumb_h_mm: f32,
    pub tall_qr_mm: f32,
    pub short_qr_mm: f32,
    pub zones: Vec<StickerZoneSpec>,
}

/// Bottom-left 50mm 1:1 print scale calibration ruler specification in millimeters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CalibrationRulerSpec {
    pub x_mm: f32,
    pub length_mm: f32,
    pub bottom_offset_mm: f32,
    pub major_tick_mm: f32,
    pub minor_tick_mm: f32,
    pub label_offset_below_line_mm: f32,
}

/// Parametric 3-panel tri-fold envelope/sleeve dimensions with proper fold clearances.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TriFoldEnvelopeSpec {
    pub base_width_mm: f32,
    pub inner_width_mm: f32,
    pub outer_width_mm: f32,
    pub tuck_tab_width_mm: f32,
    pub tuck_tab_height_mm: f32,
    pub body_height_mm: f32,
    pub top_flap_height_mm: f32,
    pub bottom_flap_height_mm: f32,
    pub flap_taper_mm: f32,
    pub total_width_mm: f32,
    pub total_height_mm: f32,
    pub cardstock_thickness_mm: f32,
    pub tab_taper_mm: f32,
    pub disc_prop_radius_mm: f32,
    pub media_pocket_size_mm: f32,
}

/// Real-world physical media dimensions, 3D-printing clearances, and minimum printable wall rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MediaHolderSpec {
    // Optical Disc
    pub disc_diameter_mm: f32,
    pub disc_cavity_diameter_mm: f32,
    pub disc_hole_diameter_mm: f32,
    pub disc_thickness_mm: f32,
    pub hub_rosette_diameter_mm: f32,
    pub hub_inner_bore_mm: f32,
    pub hub_height_mm: f32,
    pub thumb_notch_radius_mm: f32,
    // MicroSD
    pub micro_sd_card_w_mm: f32,
    pub micro_sd_card_h_mm: f32,
    pub micro_sd_card_t_mm: f32,
    pub micro_sd_pocket_w_mm: f32,
    pub micro_sd_pocket_h_mm: f32,
    pub micro_sd_pocket_d_mm: f32,
    pub micro_sd_notch_w_mm: f32,
    pub micro_sd_notch_h_mm: f32,
    pub micro_sd_dual_offset_mm: f32,
    pub papercraft_micro_sd_dual_offset_mm: f32,
    // Full SD
    pub full_sd_card_w_mm: f32,
    pub full_sd_card_h_mm: f32,
    pub full_sd_card_t_mm: f32,
    pub full_sd_pocket_w_mm: f32,
    pub full_sd_pocket_h_mm: f32,
    pub full_sd_pocket_d_mm: f32,
    pub full_sd_chamfer_mm: f32,
    pub full_sd_notch_w_mm: f32,
    pub full_sd_notch_h_mm: f32,
    // Modular USB
    pub usb_a_socket_w_mm: f32,
    pub usb_a_socket_t_mm: f32,
    pub usb_a_socket_d_mm: f32,
    pub usb_c_socket_w_mm: f32,
    pub usb_c_socket_t_mm: f32,
    pub usb_c_socket_d_mm: f32,
    pub usb_clearance_mm: f32,
    pub usb_rib_protrusion_mm: f32,
    pub usb_width_min_mm: f32,
    pub usb_width_max_mm: f32,
    pub usb_thickness_min_mm: f32,
    pub usb_thickness_max_mm: f32,
    pub usb_length_min_mm: f32,
    pub usb_length_max_mm: f32,
    pub usb_default_width_mm: f32,
    pub usb_default_thickness_mm: f32,
    pub usb_default_length_mm: f32,
    // Printable wall / floor guarantees & case features
    pub min_wall_mm: f32,
    pub adapter_floor_mm: f32,
    pub bluray_banner_lip_h_mm: f32,
}

/// Precomputed A4 page & fold geometry for all 6 Print Studio templates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TemplateGeometryCatalog {
    pub bluray_case: TemplateGeometry,
    pub dvd_case: TemplateGeometry,
    pub cd_jewel: TemplateGeometry,
    pub game_card: TemplateGeometry,
    pub papercraft_insert: TemplateGeometry,
    pub sticker_sheet: TemplateGeometry,
}

impl TemplateGeometryCatalog {
    pub fn get(&self, template: BoxArtTemplate) -> TemplateGeometry {
        match template {
            BoxArtTemplate::BlurayCase => self.bluray_case.clone(),
            BoxArtTemplate::DvdCase => self.dvd_case.clone(),
            BoxArtTemplate::CdJewel => self.cd_jewel.clone(),
            BoxArtTemplate::GameCard => self.game_card.clone(),
            BoxArtTemplate::PapercraftInsert => self.papercraft_insert.clone(),
            BoxArtTemplate::StickerSheet => self.sticker_sheet.clone(),
        }
    }
}

/// Complete parametric physical specification catalog shared between Rust and TypeScript.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PhysicalSpecsCatalog {
    pub bluray: PhysicalCaseSpec,
    pub dvd: PhysicalCaseSpec,
    pub cd_jewel: PhysicalCaseSpec,
    pub cd_jewel_layout: CdJewelLayoutSpec,
    pub game_card: GameCardSpec,
    pub tri_fold: TriFoldEnvelopeSpec,
    pub sticker_sheet: StickerSheetSpec,
    pub media_holder: MediaHolderSpec,
    pub calibration_ruler: CalibrationRulerSpec,
    pub templates: TemplateGeometryCatalog,
}

/// Backward-compatible alias for `PhysicalSpecsCatalog`.
pub type PhysicalSpecsBundle = PhysicalSpecsCatalog;

pub const fn bluray_case_spec() -> PhysicalCaseSpec {
    PhysicalCaseSpec {
        template: BoxArtTemplate::BlurayCase,
        outer_width_mm: 135.0,
        outer_height_mm: 171.0,
        outer_depth_mm: 14.0,
        wall_thickness_mm: 1.8,
        back_depth_mm: 7.0,
        front_depth_mm: 7.0,
        flat_hinge_gap_mm: 4.0,
        wrap_width_mm: 273.0,
        wrap_height_mm: 161.0,
        spine_width_mm: 14.0,
    }
}

pub const fn dvd_case_spec() -> PhysicalCaseSpec {
    PhysicalCaseSpec {
        template: BoxArtTemplate::DvdCase,
        outer_width_mm: 135.0,
        outer_height_mm: 190.0,
        outer_depth_mm: 14.0,
        wall_thickness_mm: 1.8,
        back_depth_mm: 7.0,
        front_depth_mm: 7.0,
        flat_hinge_gap_mm: 4.0,
        wrap_width_mm: 273.0,
        wrap_height_mm: 183.0,
        spine_width_mm: 14.0,
    }
}

pub const fn cd_jewel_case_spec() -> PhysicalCaseSpec {
    PhysicalCaseSpec {
        template: BoxArtTemplate::CdJewel,
        outer_width_mm: 142.0,
        outer_height_mm: 125.0,
        outer_depth_mm: 10.4,
        wall_thickness_mm: 1.6,
        back_depth_mm: 6.4,
        front_depth_mm: 4.0,
        flat_hinge_gap_mm: 4.0,
        wrap_width_mm: 150.0,
        wrap_height_mm: 118.0,
        spine_width_mm: 6.5,
    }
}

pub const fn cd_jewel_layout_spec() -> CdJewelLayoutSpec {
    CdJewelLayoutSpec {
        booklet_size_mm: 120.0,
        tray_width_mm: 150.0,
        tray_height_mm: 118.0,
        back_inlay_width_mm: 137.0,
        tray_offset_y_mm: 134.0,
        disc_radius_mm: 60.0,
    }
}

pub const fn game_card_spec() -> GameCardSpec {
    GameCardSpec {
        width_mm: 63.0,
        height_mm: 88.0,
        corner_radius_mm: 4.0,
        thickness_mm: 1.3,
        bevel_mm: 0.25,
    }
}

pub const fn calibration_ruler_spec() -> CalibrationRulerSpec {
    CalibrationRulerSpec {
        x_mm: 12.0,
        length_mm: 50.0,
        bottom_offset_mm: 5.5,
        major_tick_mm: 2.4,
        minor_tick_mm: 1.5,
        label_offset_below_line_mm: 2.7,
    }
}

pub fn sticker_sheet_spec() -> StickerSheetSpec {
    let x0 = 17.0_f32;
    let y0 = 24.0_f32;
    StickerSheetSpec {
        page_width_mm: 210.0,
        page_height_mm: 297.0,
        origin_x_mm: x0,
        origin_y_mm: y0,
        trim_width_mm: 176.0,
        trim_height_mm: 238.0,
        bleed_mm: 2.0,
        accent_bar_width_mm: 3.0,
        cover_thumb_w_mm: 36.0,
        cover_thumb_h_mm: 56.0,
        tall_qr_mm: 28.0,
        short_qr_mm: 22.0,
        zones: vec![
            StickerZoneSpec {
                id: "usb_spine_a".to_owned(),
                label: "USB SPINE LABEL A".to_owned(),
                x_mm: x0,
                y_mm: y0,
                w_mm: 84.0,
                h_mm: 38.0,
            },
            StickerZoneSpec {
                id: "usb_spine_b".to_owned(),
                label: "USB SPINE LABEL B".to_owned(),
                x_mm: x0 + 92.0,
                y_mm: y0,
                w_mm: 84.0,
                h_mm: 38.0,
            },
            StickerZoneSpec {
                id: "microsd_a".to_owned(),
                label: "MICROSD ADAPTER A".to_owned(),
                x_mm: x0,
                y_mm: y0 + 46.0,
                w_mm: 84.0,
                h_mm: 38.0,
            },
            StickerZoneSpec {
                id: "microsd_b".to_owned(),
                label: "MICROSD ADAPTER B".to_owned(),
                x_mm: x0 + 92.0,
                y_mm: y0 + 46.0,
                w_mm: 84.0,
                h_mm: 38.0,
            },
            StickerZoneSpec {
                id: "disc_seal_a".to_owned(),
                label: "DISC / CASE SEAL A".to_owned(),
                x_mm: x0,
                y_mm: y0 + 92.0,
                w_mm: 176.0,
                h_mm: 68.0,
            },
            StickerZoneSpec {
                id: "disc_seal_b".to_owned(),
                label: "DISC / CASE SEAL B".to_owned(),
                x_mm: x0,
                y_mm: y0 + 168.0,
                w_mm: 176.0,
                h_mm: 68.0,
            },
        ],
    }
}

pub const fn physical_case_spec(template: BoxArtTemplate) -> Option<PhysicalCaseSpec> {
    match template {
        BoxArtTemplate::BlurayCase => Some(bluray_case_spec()),
        BoxArtTemplate::DvdCase => Some(dvd_case_spec()),
        BoxArtTemplate::CdJewel => Some(cd_jewel_case_spec()),
        BoxArtTemplate::GameCard
        | BoxArtTemplate::PapercraftInsert
        | BoxArtTemplate::StickerSheet => None,
    }
}

pub const fn tri_fold_envelope_spec() -> TriFoldEnvelopeSpec {
    let base_width_mm = 78.0_f32;
    let inner_width_mm = base_width_mm - 2.0; // 76.0 mm folding clearance
    let outer_width_mm = base_width_mm + 1.5; // 79.5 mm outer cover wrap clearance
    let tuck_tab_width_mm = 12.0_f32;
    let body_height_mm = 124.0_f32;
    let top_flap_height_mm = 16.0_f32;
    let bottom_flap_height_mm = 16.0_f32;
    TriFoldEnvelopeSpec {
        base_width_mm,
        inner_width_mm,
        outer_width_mm,
        tuck_tab_width_mm,
        tuck_tab_height_mm: 36.0,
        body_height_mm,
        top_flap_height_mm,
        bottom_flap_height_mm,
        flap_taper_mm: 6.0,
        total_width_mm: inner_width_mm + base_width_mm + outer_width_mm + tuck_tab_width_mm,
        total_height_mm: top_flap_height_mm + body_height_mm + bottom_flap_height_mm,
        cardstock_thickness_mm: 0.45,
        tab_taper_mm: 4.5,
        disc_prop_radius_mm: 26.0,
        media_pocket_size_mm: 64.0,
    }
}

pub const fn media_holder_spec() -> MediaHolderSpec {
    MediaHolderSpec {
        disc_diameter_mm: 120.0,
        disc_cavity_diameter_mm: 122.0,
        disc_hole_diameter_mm: 15.0,
        disc_thickness_mm: 1.2,
        hub_rosette_diameter_mm: 14.7,
        hub_inner_bore_mm: 6.0,
        hub_height_mm: 4.2,
        thumb_notch_radius_mm: 9.0,
        micro_sd_card_w_mm: 11.0,
        micro_sd_card_h_mm: 15.0,
        micro_sd_card_t_mm: 1.0,
        micro_sd_pocket_w_mm: 11.5,
        micro_sd_pocket_h_mm: 15.4,
        micro_sd_pocket_d_mm: 1.5,
        micro_sd_notch_w_mm: 9.0,
        micro_sd_notch_h_mm: 7.0,
        micro_sd_dual_offset_mm: 9.5,
        papercraft_micro_sd_dual_offset_mm: 10.0,
        full_sd_card_w_mm: 24.0,
        full_sd_card_h_mm: 32.0,
        full_sd_card_t_mm: 2.1,
        full_sd_pocket_w_mm: 24.6,
        full_sd_pocket_h_mm: 32.6,
        full_sd_pocket_d_mm: 2.6,
        full_sd_chamfer_mm: 3.5,
        full_sd_notch_w_mm: 14.0,
        full_sd_notch_h_mm: 9.0,
        usb_a_socket_w_mm: 12.5,
        usb_a_socket_t_mm: 5.0,
        usb_a_socket_d_mm: 12.0,
        usb_c_socket_w_mm: 8.9,
        usb_c_socket_t_mm: 3.1,
        usb_c_socket_d_mm: 7.5,
        usb_clearance_mm: 0.4,
        usb_rib_protrusion_mm: 0.35,
        usb_width_min_mm: 12.0,
        usb_width_max_mm: 30.0,
        usb_thickness_min_mm: 4.0,
        usb_thickness_max_mm: 15.0,
        usb_length_min_mm: 18.0,
        usb_length_max_mm: 75.0,
        usb_default_width_mm: 18.0,
        usb_default_thickness_mm: 8.0,
        usb_default_length_mm: 45.0,
        min_wall_mm: 1.6,
        adapter_floor_mm: 1.8,
        bluray_banner_lip_h_mm: 10.0,
    }
}

pub fn template_geometry_catalog() -> TemplateGeometryCatalog {
    let bd = bluray_case_spec();
    let bd_half = (bd.wrap_width_mm - bd.spine_width_mm) * 0.5;
    let dvd = dvd_case_spec();
    let dvd_half = (dvd.wrap_width_mm - dvd.spine_width_mm) * 0.5;
    let cd = cd_jewel_case_spec();
    let cd_lay = cd_jewel_layout_spec();
    let card = game_card_spec();
    let tri = tri_fold_envelope_spec();
    let paper_spine = media_holder_spec().disc_thickness_mm + 2.0 * tri.cardstock_thickness_mm + 1.0;
    let paper_width = 126.0 * 2.0 + paper_spine * 2.0 - tri.cardstock_thickness_mm + 8.0;
    let paper_height = 126.0 + 2.0 * (paper_spine - tri.cardstock_thickness_mm + 12.0);
    let stk = sticker_sheet_spec();

    let a4_land_w = 297.0_f32;
    let a4_land_h = 210.0_f32;
    let a4_port_w = 210.0_f32;
    let a4_port_h = 297.0_f32;

    let cd_trim_h = cd_lay.tray_offset_y_mm + cd_lay.tray_height_mm; // 252.0 mm

    TemplateGeometryCatalog {
        bluray_case: TemplateGeometry {
            template: BoxArtTemplate::BlurayCase,
            page_width_mm: a4_land_w,
            page_height_mm: a4_land_h,
            trim_width_mm: bd.wrap_width_mm,
            trim_height_mm: bd.wrap_height_mm,
            bleed_mm: 3.0,
            spine_width_mm: bd.spine_width_mm,
            front_width_mm: bd_half,
            back_width_mm: bd_half,
            origin_x_mm: (a4_land_w - bd.wrap_width_mm) * 0.5,
            origin_y_mm: 20.0,
            landscape: true,
        },
        dvd_case: TemplateGeometry {
            template: BoxArtTemplate::DvdCase,
            page_width_mm: a4_land_w,
            page_height_mm: a4_land_h,
            trim_width_mm: dvd.wrap_width_mm,
            trim_height_mm: dvd.wrap_height_mm,
            bleed_mm: 3.0,
            spine_width_mm: dvd.spine_width_mm,
            front_width_mm: dvd_half,
            back_width_mm: dvd_half,
            origin_x_mm: (a4_land_w - dvd.wrap_width_mm) * 0.5,
            origin_y_mm: 9.0,
            landscape: true,
        },
        cd_jewel: TemplateGeometry {
            template: BoxArtTemplate::CdJewel,
            page_width_mm: a4_port_w,
            page_height_mm: a4_port_h,
            trim_width_mm: cd.wrap_width_mm,
            trim_height_mm: cd_trim_h,
            bleed_mm: 3.0,
            spine_width_mm: cd.spine_width_mm,
            front_width_mm: cd_lay.booklet_size_mm,
            back_width_mm: cd_lay.back_inlay_width_mm,
            origin_x_mm: (a4_port_w - cd.wrap_width_mm) * 0.5,
            origin_y_mm: 18.0,
            landscape: false,
        },
        game_card: TemplateGeometry {
            template: BoxArtTemplate::GameCard,
            page_width_mm: a4_port_w,
            page_height_mm: a4_port_h,
            trim_width_mm: card.width_mm * 2.0,
            trim_height_mm: card.height_mm,
            bleed_mm: 3.0,
            spine_width_mm: 0.0,
            front_width_mm: card.width_mm,
            back_width_mm: card.width_mm,
            origin_x_mm: (a4_port_w - card.width_mm * 2.0) * 0.5,
            origin_y_mm: (a4_port_h - card.height_mm) * 0.5,
            landscape: false,
        },
        papercraft_insert: TemplateGeometry {
            template: BoxArtTemplate::PapercraftInsert,
            page_width_mm: a4_land_w,
            page_height_mm: a4_land_h,
            trim_width_mm: paper_width,
            trim_height_mm: paper_height,
            bleed_mm: 0.0,
            spine_width_mm: paper_spine,
            front_width_mm: 126.0,
            back_width_mm: 126.0,
            origin_x_mm: (a4_land_w - paper_width) * 0.5,
            origin_y_mm: (a4_land_h - paper_height) * 0.5,
            landscape: true,
        },
        sticker_sheet: TemplateGeometry {
            template: BoxArtTemplate::StickerSheet,
            page_width_mm: stk.page_width_mm,
            page_height_mm: stk.page_height_mm,
            trim_width_mm: stk.trim_width_mm,
            trim_height_mm: stk.trim_height_mm,
            bleed_mm: stk.bleed_mm,
            spine_width_mm: 0.0,
            front_width_mm: 84.0,
            back_width_mm: 84.0,
            origin_x_mm: stk.origin_x_mm,
            origin_y_mm: stk.origin_y_mm,
            landscape: false,
        },
    }
}

pub fn default_physical_specs_catalog() -> PhysicalSpecsCatalog {
    PhysicalSpecsCatalog {
        bluray: bluray_case_spec(),
        dvd: dvd_case_spec(),
        cd_jewel: cd_jewel_case_spec(),
        cd_jewel_layout: cd_jewel_layout_spec(),
        game_card: game_card_spec(),
        tri_fold: tri_fold_envelope_spec(),
        sticker_sheet: sticker_sheet_spec(),
        media_holder: media_holder_spec(),
        calibration_ruler: calibration_ruler_spec(),
        templates: template_geometry_catalog(),
    }
}

pub fn default_physical_specs_bundle() -> PhysicalSpecsCatalog {
    default_physical_specs_catalog()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print_studio::templates::template_geometry;

    #[test]
    fn tri_fold_envelope_math_has_valid_clearances_and_fits_a4_landscape() {
        let tri = tri_fold_envelope_spec();
        assert!(
            tri.inner_width_mm < tri.base_width_mm,
            "Inner tuck panel must be narrower than base for flat stacking"
        );
        assert!(
            tri.base_width_mm < tri.outer_width_mm,
            "Outer cover flap must be wider than base to wrap cleanly"
        );
        assert!((tri.base_width_mm - tri.inner_width_mm - 2.0).abs() < 0.001);
        assert!((tri.outer_width_mm - tri.base_width_mm - 1.5).abs() < 0.001);

        let geom = template_geometry(BoxArtTemplate::PapercraftInsert);
        assert_eq!(geom.page_width_mm, 297.0);
        assert_eq!(geom.page_height_mm, 210.0);
        assert_eq!(geom.front_width_mm, 126.0);
        assert_eq!(geom.back_width_mm, 126.0);
        assert!(geom.origin_x_mm >= geom.bleed_mm);
        assert!(geom.origin_x_mm + geom.trim_width_mm + geom.bleed_mm <= geom.page_width_mm);
        let crop_bottom = geom.origin_y_mm + geom.trim_height_mm + geom.bleed_mm + 5.5;
        assert!(
            crop_bottom < geom.page_height_mm - 7.9,
            "Papercraft crop marks must stay clear of 50mm calibration ruler"
        );
    }

    #[test]
    fn physical_case_specs_match_real_world_millimeter_standards() {
        let bd = bluray_case_spec();
        assert_eq!(
            (bd.outer_width_mm, bd.outer_height_mm, bd.outer_depth_mm),
            (135.0, 171.0, 14.0)
        );
        assert!((bd.back_depth_mm + bd.front_depth_mm - bd.outer_depth_mm).abs() < 0.001);
        assert!(bd.wall_thickness_mm >= 1.6);

        let dvd = dvd_case_spec();
        assert_eq!(
            (dvd.outer_width_mm, dvd.outer_height_mm, dvd.outer_depth_mm),
            (135.0, 190.0, 14.0)
        );
        assert!((dvd.back_depth_mm + dvd.front_depth_mm - dvd.outer_depth_mm).abs() < 0.001);

        let cd = cd_jewel_case_spec();
        assert_eq!(
            (cd.outer_width_mm, cd.outer_height_mm, cd.outer_depth_mm),
            (142.0, 125.0, 10.4)
        );
        assert!((cd.back_depth_mm + cd.front_depth_mm - cd.outer_depth_mm).abs() < 0.001);
    }

    #[test]
    fn catalog_covers_all_six_templates_and_sticker_zones() {
        let cat = default_physical_specs_catalog();
        assert_eq!(cat.sticker_sheet.zones.len(), 6);
        assert_eq!(
            cat.templates.get(BoxArtTemplate::BlurayCase),
            template_geometry(BoxArtTemplate::BlurayCase)
        );
        assert_eq!(
            cat.templates.get(BoxArtTemplate::StickerSheet).trim_width_mm,
            cat.sticker_sheet.trim_width_mm
        );
    }
}
