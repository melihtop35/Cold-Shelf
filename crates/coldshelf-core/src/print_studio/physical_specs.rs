//! Single source of truth for 1:1 millimeter physical case geometry,
//! modular internal media holders, tolerances, and tri-fold papercraft specs.
//!
//! Exported to TypeScript (`PHYSICAL_SPECS` in `src/types/generated/ipc-types.ts`)
//! via `ts-rs` and `ipc_contract` so 2D SVG, 3D Three.js, A4 PDF, and 1:1 binary STL
//! share identical dimensions with zero drift.

use super::model::BoxArtTemplate;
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
    // Printable wall / floor guarantees
    pub min_wall_mm: f32,
    pub adapter_floor_mm: f32,
}

/// Complete parametric physical specification bundle shared between Rust and TypeScript.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PhysicalSpecsBundle {
    pub bluray: PhysicalCaseSpec,
    pub dvd: PhysicalCaseSpec,
    pub cd_jewel: PhysicalCaseSpec,
    pub tri_fold: TriFoldEnvelopeSpec,
    pub media_holder: MediaHolderSpec,
}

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
    }
}

pub const fn media_holder_spec() -> MediaHolderSpec {
    MediaHolderSpec {
        disc_diameter_mm: 120.0,
        disc_cavity_diameter_mm: 122.0,
        disc_hole_diameter_mm: 15.0,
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
    }
}

pub const fn default_physical_specs_bundle() -> PhysicalSpecsBundle {
    PhysicalSpecsBundle {
        bluray: bluray_case_spec(),
        dvd: dvd_case_spec(),
        cd_jewel: cd_jewel_case_spec(),
        tri_fold: tri_fold_envelope_spec(),
        media_holder: media_holder_spec(),
    }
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
        assert!((geom.trim_width_mm - tri.total_width_mm).abs() < 0.001);
        assert!((geom.trim_height_mm - tri.total_height_mm).abs() < 0.001);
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
        assert_eq!((bd.outer_width_mm, bd.outer_height_mm, bd.outer_depth_mm), (135.0, 171.0, 14.0));
        assert!((bd.back_depth_mm + bd.front_depth_mm - bd.outer_depth_mm).abs() < 0.001);
        assert!(bd.wall_thickness_mm >= 1.6);

        let dvd = dvd_case_spec();
        assert_eq!((dvd.outer_width_mm, dvd.outer_height_mm, dvd.outer_depth_mm), (135.0, 190.0, 14.0));
        assert!((dvd.back_depth_mm + dvd.front_depth_mm - dvd.outer_depth_mm).abs() < 0.001);

        let cd = cd_jewel_case_spec();
        assert_eq!((cd.outer_width_mm, cd.outer_height_mm, cd.outer_depth_mm), (142.0, 125.0, 10.4));
        assert!((cd.back_depth_mm + cd.front_depth_mm - cd.outer_depth_mm).abs() < 0.001);
    }
}
