use super::physical_specs::media_holder_spec;
use crate::model::StoreKind;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Legacy Phase 2.3 templates kept for backward compatibility with `coldshelf-cli print-case`.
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
            Self::Ps4Ps5Bluray | Self::StandardDvd => (297, 210),
            Self::CdJewel | Self::MediaStickerSheet => (210, 297),
        }
    }

    pub const fn into_box_art_template(self) -> BoxArtTemplate {
        match self {
            Self::Ps4Ps5Bluray => BoxArtTemplate::BlurayCase,
            Self::StandardDvd => BoxArtTemplate::DvdCase,
            Self::CdJewel => BoxArtTemplate::CdJewel,
            Self::MediaStickerSheet => BoxArtTemplate::StickerSheet,
        }
    }
}

/// Legacy Phase 2.3 request payload kept for `coldshelf-cli print-case`.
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

/// Legacy Phase 2.3 PDF result summary.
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

/// All 6 physical Print Studio templates rendered identically in live SVG and 300 DPI vector PDF.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum BoxArtTemplate {
    BlurayCase,
    DvdCase,
    CdJewel,
    GameCard,
    PapercraftInsert,
    StickerSheet,
}

impl BoxArtTemplate {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BlurayCase => "bluray_case",
            Self::DvdCase => "dvd_case",
            Self::CdJewel => "cd_jewel",
            Self::GameCard => "game_card",
            Self::PapercraftInsert => "papercraft_insert",
            Self::StickerSheet => "sticker_sheet",
        }
    }

    pub fn from_str_slug(s: &str) -> Self {
        match s {
            "dvd_case" => Self::DvdCase,
            "cd_jewel" => Self::CdJewel,
            "game_card" => Self::GameCard,
            "papercraft_insert" => Self::PapercraftInsert,
            "sticker_sheet" => Self::StickerSheet,
            _ => Self::BlurayCase,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum PaletteMode {
    AutoArtwork,
    TactileObsidian,
    ArchivalPaper,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum FrontCoverStyle {
    FullBleed,
    HeaderBand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SpineAlignment {
    Top,
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum MediaHolderKind {
    #[default]
    OpticalDisc,
    MicroSd,
    FullSd,
    ModularUsb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum UsbConnectorKind {
    #[default]
    UsbA,
    UsbC,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", default)]
pub struct UsbCradleSpec {
    pub connector: UsbConnectorKind,
    pub body_width_mm: f32,
    pub body_thickness_mm: f32,
    pub body_length_mm: f32,
}

impl Default for UsbCradleSpec {
    fn default() -> Self {
        let mh = media_holder_spec();
        Self {
            connector: UsbConnectorKind::UsbA,
            body_width_mm: mh.usb_default_width_mm,
            body_thickness_mm: mh.usb_default_thickness_mm,
            body_length_mm: mh.usb_default_length_mm,
        }
    }
}

impl UsbCradleSpec {
    /// Returns a clamped copy guaranteed to stay within printable physical bounds.
    pub fn clamped(&self) -> Self {
        let mh = media_holder_spec();
        Self {
            connector: self.connector,
            body_width_mm: self
                .body_width_mm
                .clamp(mh.usb_width_min_mm, mh.usb_width_max_mm),
            body_thickness_mm: self
                .body_thickness_mm
                .clamp(mh.usb_thickness_min_mm, mh.usb_thickness_max_mm),
            body_length_mm: self
                .body_length_mm
                .clamp(mh.usb_length_min_mm, mh.usb_length_max_mm),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum StlExportMode {
    #[default]
    SnapInAdapter,
    FullPrintableCase,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StlExportRequest {
    pub design: BoxArtDesign,
    pub mode: StlExportMode,
    pub output_stl_path: Option<PathBuf>,
    pub output_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StlExportResult {
    pub output_stl_path: PathBuf,
    #[serde(default)]
    pub output_stl_paths: Vec<PathBuf>,
    #[serde(default)]
    pub output_3mf_path: Option<PathBuf>,
    #[serde(default)]
    pub outer_depth_mm: Option<f32>,
    pub template: BoxArtTemplate,
    pub mode: StlExportMode,
    pub media_holder: MediaHolderKind,
    pub triangle_count: u32,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub bytes_written: u64,
    pub bbox_width_mm: f32,
    pub bbox_depth_mm: f32,
    pub bbox_height_mm: f32,
    pub min_z_mm: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StudioSnapshotResult {
    pub output_png_path: PathBuf,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub bytes_written: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct BoxArtPalette {
    pub surface: String,
    pub surface_alt: String,
    pub accent: String,
    pub text_primary: String,
    pub text_muted: String,
    pub badge_bg: String,
    pub badge_text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TemplateGeometry {
    pub template: BoxArtTemplate,
    pub page_width_mm: f32,
    pub page_height_mm: f32,
    pub trim_width_mm: f32,
    pub trim_height_mm: f32,
    pub bleed_mm: f32,
    pub spine_width_mm: f32,
    pub front_width_mm: f32,
    pub back_width_mm: f32,
    pub origin_x_mm: f32,
    pub origin_y_mm: f32,
    pub landscape: bool,
}

/// Per-slot interactive transform & color adjustment parameters shared across 2D SVG, 3D WebGL, and PDF.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", default)]
pub struct ImageSlotTransform {
    pub zoom: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub rotation_deg: f32,
    pub flip_x: bool,
    pub flip_y: bool,
    pub fit_mode: String,
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub opacity: f32,
}

impl Default for ImageSlotTransform {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            rotation_deg: 0.0,
            flip_x: false,
            flip_y: false,
            fit_mode: "cover".to_owned(),
            brightness: 1.0,
            contrast: 1.0,
            saturation: 1.0,
            opacity: 1.0,
        }
    }
}

fn default_true() -> bool {
    true
}
fn default_font_family() -> String {
    "sans".to_owned()
}
fn default_front_overlay_style() -> String {
    "gradient".to_owned()
}
fn default_front_overlay_opacity() -> f32 {
    0.72
}
fn default_case_plastic_color() -> String {
    "#0b3d91".to_owned()
}
fn default_finish_style() -> String {
    "glossy".to_owned()
}
fn default_none_str() -> String {
    "none".to_owned()
}

fn default_cardstock_thickness_mm() -> f32 {
    super::physical_specs::tri_fold_envelope_spec().cardstock_thickness_mm
}

fn deserialize_cardstock_thickness<'de, D>(deserializer: D) -> std::result::Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = f32::deserialize(deserializer)?;
    if !value.is_finite() || !(0.1..=1.0).contains(&value) {
        return Err(serde::de::Error::custom("cardstock thickness must be between 0.1 and 1.0 mm"));
    }
    Ok(value)
}

/// Parametric vector print design model shared 1:1 between React SVG preview and Rust `krilla` PDF.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct BoxArtDesign {
    pub schema_version: u32,
    pub design_id: Option<String>,
    pub game_key: String,
    pub template: BoxArtTemplate,
    pub palette_mode: PaletteMode,
    pub palette: BoxArtPalette,
    pub front_style: FrontCoverStyle,
    pub cover_image_path: Option<PathBuf>,
    pub hero_image_path: Option<PathBuf>,
    pub logo_image_path: Option<PathBuf>,
    pub cover_zoom: f32,
    pub cover_offset_x: f32,
    pub cover_offset_y: f32,
    pub hero_zoom: f32,
    pub hero_offset_x: f32,
    pub hero_offset_y: f32,
    pub spine_alignment: SpineAlignment,
    pub spine_title_bold: bool,
    pub show_catalog_number: bool,
    pub show_store_badge: bool,
    pub show_hero_strip: bool,
    pub show_description: bool,
    pub show_specs_table: bool,
    pub show_qr_code: bool,
    pub show_bleed_and_crop_marks: bool,
    pub show_fold_guides: bool,
    pub show_calibration_ruler: bool,
    pub title: String,
    pub subtitle: Option<String>,
    pub store: StoreKind,
    pub catalog_number: String,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub release_year: Option<String>,
    pub genres: Vec<String>,
    pub description: Option<String>,
    pub build_version: String,
    pub archive_id: Option<String>,
    pub media_label: Option<String>,
    pub volume_index: u32,
    pub total_volumes: u32,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub original_size_bytes: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub compressed_size_bytes: u64,
    pub qr_payload: String,

    // Interactive slot transforms & extended media/style options (backward-compatible serde defaults)
    #[serde(default)]
    pub cover_transform: ImageSlotTransform,
    #[serde(default)]
    pub hero_transform: ImageSlotTransform,
    #[serde(default)]
    pub logo_transform: ImageSlotTransform,
    #[serde(default = "default_true")]
    pub show_logo: bool,
    #[serde(default)]
    pub back_bg_image_path: Option<PathBuf>,
    #[serde(default)]
    pub back_bg_transform: ImageSlotTransform,
    #[serde(default)]
    pub screenshot_paths: Vec<PathBuf>,
    #[serde(default)]
    pub screenshot_transforms: Vec<ImageSlotTransform>,
    #[serde(default = "default_true")]
    pub show_screenshots: bool,
    #[serde(default)]
    pub spine_image_path: Option<PathBuf>,
    #[serde(default)]
    pub spine_transform: ImageSlotTransform,
    #[serde(default)]
    pub disc_image_path: Option<PathBuf>,
    #[serde(default)]
    pub disc_transform: ImageSlotTransform,
    #[serde(default = "default_font_family")]
    pub font_family: String,
    #[serde(default = "default_front_overlay_style")]
    pub front_overlay_style: String,
    #[serde(default = "default_front_overlay_opacity")]
    pub front_overlay_opacity: f32,
    #[serde(default)]
    pub age_rating: Option<String>,
    #[serde(default)]
    pub edition_badge: Option<String>,
    #[serde(default)]
    pub feature_tags: Vec<String>,
    #[serde(default = "default_case_plastic_color")]
    pub case_plastic_color: String,
    #[serde(default = "default_finish_style")]
    pub finish_style: String,
    #[serde(default = "default_none_str")]
    pub border_frame: String,
    #[serde(default = "default_none_str")]
    pub back_pattern: String,
    #[serde(default)]
    pub media_holder: MediaHolderKind,
    #[serde(default)]
    pub usb_cradle: UsbCradleSpec,
    #[serde(default)]
    pub micro_sd_backup_slot: bool,
    #[serde(default = "default_cardstock_thickness_mm", deserialize_with = "deserialize_cardstock_thickness")]
    pub cardstock_thickness_mm: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct BoxArtExportRequest {
    pub design: BoxArtDesign,
    pub output_pdf_path: Option<PathBuf>,
    pub output_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct BoxArtExportResult {
    pub design_id: String,
    pub output_pdf_path: PathBuf,
    pub template: BoxArtTemplate,
    pub page_width_mm: f32,
    pub page_height_mm: f32,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub bytes_written: u64,
    pub embedded_cover_image: bool,
    pub embedded_hero_image: bool,
    pub embedded_logo_image: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SavedPrintDesign {
    pub design_id: String,
    pub game_key: String,
    pub game_title: String,
    pub template_kind: BoxArtTemplate,
    pub design_json: String,
    pub pdf_path: Option<PathBuf>,
    pub preview_thumb_path: Option<PathBuf>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct QrMatrixDto {
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub side: usize,
    pub modules: Vec<bool>,
}
