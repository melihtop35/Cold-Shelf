//! Serverless community sharing for Print Studio designs:
//! 1. Compact `CS1-...` share codes (sparse delta JSON + zstd + blake3 checksum + base64url).
//! 2. Portable `.csbox` packages (`CSBX\x01` + zstd-compressed tar with `manifest.json` + deduplicated local assets).

use super::model::{
    BoxArtDesign, BoxArtPalette, BoxArtTemplate, FrontCoverStyle, ImageSlotTransform,
    MediaHolderKind, PaletteMode, SpineAlignment, UsbCradleSpec,
};
use super::palette::preset_palette;
use crate::error::{ColdShelfError, Result};
use crate::metadata::{cache_remote_media_asset, lookup_cached_artwork_url};
use crate::model::{GameRichMetadata, MediaAssetKind, StoreKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

const SHARE_CODE_PREFIX: &str = "CS1-";
const CSBOX_MAGIC: &[u8; 5] = b"CSBX\x01";
const MAX_CSBOX_ASSET_BYTES: u64 = 20 * 1024 * 1024;
const MAX_CSBOX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;

pub const ALL_SHARE_SLOTS: [&str; 9] = [
    "cover",
    "logo",
    "hero",
    "back_bg",
    "spine",
    "disc",
    "screenshot_0",
    "screenshot_1",
    "screenshot_2",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ShareAssetRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blake3: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedded_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta_slot: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ShareCodeExportResult {
    pub code: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub code_length: usize,
    pub has_local_only_assets: bool,
    pub local_only_slots: Vec<String>,
    pub remote_asset_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CsboxExportResult {
    pub output_path: PathBuf,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub bytes_written: u64,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub embedded_asset_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ImportedDesignResult {
    pub design: BoxArtDesign,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub embedded_asset_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub downloaded_asset_count: usize,
    pub missing_slots: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SparseTransform {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    z: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    y: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    r: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fx: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fy: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    br: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    co: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sa: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    op: Option<f32>,
}

impl SparseTransform {
    fn from_transform(t: &ImageSlotTransform, default_fit: &str) -> Option<Self> {
        let s = Self {
            z: ((t.zoom - 1.0).abs() > 0.001).then_some(t.zoom),
            x: (t.offset_x.abs() > 0.001).then_some(t.offset_x),
            y: (t.offset_y.abs() > 0.001).then_some(t.offset_y),
            r: (t.rotation_deg.abs() > 0.001).then_some(t.rotation_deg),
            fx: t.flip_x.then_some(true),
            fy: t.flip_y.then_some(true),
            fit: (t.fit_mode != default_fit).then(|| t.fit_mode.clone()),
            br: ((t.brightness - 1.0).abs() > 0.001).then_some(t.brightness),
            co: ((t.contrast - 1.0).abs() > 0.001).then_some(t.contrast),
            sa: ((t.saturation - 1.0).abs() > 0.001).then_some(t.saturation),
            op: ((t.opacity - 1.0).abs() > 0.001).then_some(t.opacity),
        };
        if s.z.is_none()
            && s.x.is_none()
            && s.y.is_none()
            && s.r.is_none()
            && s.fx.is_none()
            && s.fy.is_none()
            && s.fit.is_none()
            && s.br.is_none()
            && s.co.is_none()
            && s.sa.is_none()
            && s.op.is_none()
        {
            None
        } else {
            Some(s)
        }
    }

    fn into_transform(self, default_fit: &str) -> ImageSlotTransform {
        ImageSlotTransform {
            zoom: self.z.unwrap_or(1.0),
            offset_x: self.x.unwrap_or(0.0),
            offset_y: self.y.unwrap_or(0.0),
            rotation_deg: self.r.unwrap_or(0.0),
            flip_x: self.fx.unwrap_or(false),
            flip_y: self.fy.unwrap_or(false),
            fit_mode: self.fit.unwrap_or_else(|| default_fit.to_owned()),
            brightness: self.br.unwrap_or(1.0),
            contrast: self.co.unwrap_or(1.0),
            saturation: self.sa.unwrap_or(1.0),
            opacity: self.op.unwrap_or(1.0),
        }
    }
}

fn is_true(v: &bool) -> bool {
    *v
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompactSharePayload {
    pub v: u8,
    pub gk: String,
    pub tpl: BoxArtTemplate,
    pub pm: PaletteMode,
    pub pal: BoxArtPalette,
    pub fs: FrontCoverStyle,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
    pub store: StoreKind,
    pub cat: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dev: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pub_: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yr: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gen: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bv: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ml: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vi: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tv: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sa: Option<SpineAlignment>,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub stb: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub scn: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub ssb: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub shs: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub sde: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub sst: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub sqr: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub sbc: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub sfg: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub scr: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub slo: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub sss: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ff: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fos: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foo: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub age: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ed: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ft: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bf: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mh: Option<MediaHolderKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb: Option<UsbCradleSpec>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub msd: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cst: Option<f32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tr: BTreeMap<String, SparseTransform>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub assets: BTreeMap<String, ShareAssetRef>,
}

fn default_case_plastic_color_for_template(template: BoxArtTemplate) -> &'static str {
    match template {
        BoxArtTemplate::BlurayCase => "#0b3d91",
        BoxArtTemplate::DvdCase => "#14161c",
        BoxArtTemplate::CdJewel => "#cbd5e1",
        BoxArtTemplate::GameCard
        | BoxArtTemplate::PapercraftInsert
        | BoxArtTemplate::StickerSheet => "#181b22",
    }
}

fn slot_path<'a>(design: &'a BoxArtDesign, slot: &str) -> Option<&'a PathBuf> {
    match slot {
        "cover" => design.cover_image_path.as_ref(),
        "logo" => design.logo_image_path.as_ref(),
        "hero" => design.hero_image_path.as_ref(),
        "back_bg" => design.back_bg_image_path.as_ref(),
        "spine" => design.spine_image_path.as_ref(),
        "disc" => design.disc_image_path.as_ref(),
        "screenshot_0" => design.screenshot_paths.first(),
        "screenshot_1" => design.screenshot_paths.get(1),
        "screenshot_2" => design.screenshot_paths.get(2),
        _ => None,
    }
}

fn set_slot_path(design: &mut BoxArtDesign, slot: &str, path: PathBuf) {
    match slot {
        "cover" => design.cover_image_path = Some(path),
        "logo" => design.logo_image_path = Some(path),
        "hero" => design.hero_image_path = Some(path),
        "back_bg" => design.back_bg_image_path = Some(path),
        "spine" => design.spine_image_path = Some(path),
        "disc" => design.disc_image_path = Some(path),
        "screenshot_0" | "screenshot_1" | "screenshot_2" => {
            let idx = match slot {
                "screenshot_0" => 0,
                "screenshot_1" => 1,
                _ => 2,
            };
            while design.screenshot_paths.len() <= idx {
                design.screenshot_paths.push(PathBuf::new());
            }
            design.screenshot_paths[idx] = path;
        }
        _ => {}
    }
}

fn slot_transform(design: &BoxArtDesign, slot: &str) -> ImageSlotTransform {
    match slot {
        "cover" => design.cover_transform.clone(),
        "logo" => design.logo_transform.clone(),
        "hero" => design.hero_transform.clone(),
        "back_bg" => design.back_bg_transform.clone(),
        "spine" => design.spine_transform.clone(),
        "disc" => design.disc_transform.clone(),
        "screenshot_0" => design.screenshot_transforms.first().cloned().unwrap_or_default(),
        "screenshot_1" => design.screenshot_transforms.get(1).cloned().unwrap_or_default(),
        "screenshot_2" => design.screenshot_transforms.get(2).cloned().unwrap_or_default(),
        _ => ImageSlotTransform::default(),
    }
}

fn build_compact_payload(
    design: &BoxArtDesign,
    assets: BTreeMap<String, ShareAssetRef>,
) -> CompactSharePayload {
    let mut tr = BTreeMap::new();
    for slot in ALL_SHARE_SLOTS {
        let default_fit = if slot == "logo" { "contain" } else { "cover" };
        if let Some(st) = SparseTransform::from_transform(&slot_transform(design, slot), default_fit) {
            tr.insert(slot.to_owned(), st);
        }
    }

    let default_plastic = default_case_plastic_color_for_template(design.template);
    let default_usb = UsbCradleSpec::default();
    let usb_differs = design.usb_cradle != default_usb;

    CompactSharePayload {
        v: 1,
        gk: design.game_key.clone(),
        tpl: design.template,
        pm: design.palette_mode,
        pal: design.palette.clone(),
        fs: design.front_style,
        title: design.title.clone(),
        sub: design.subtitle.clone(),
        store: design.store,
        cat: design.catalog_number.clone(),
        dev: design.developer.clone(),
        pub_: design.publisher.clone(),
        yr: design.release_year.clone(),
        gen: design.genres.clone(),
        desc: design.description.clone(),
        bv: (design.build_version != "1.0").then(|| design.build_version.clone()),
        ml: design.media_label.clone(),
        vi: (design.volume_index != 1).then_some(design.volume_index),
        tv: (design.total_volumes != 1).then_some(design.total_volumes),
        qr: (!design.qr_payload.is_empty()).then(|| design.qr_payload.clone()),
        sa: (design.spine_alignment != SpineAlignment::Center).then_some(design.spine_alignment),
        stb: design.spine_title_bold,
        scn: design.show_catalog_number,
        ssb: design.show_store_badge,
        shs: design.show_hero_strip,
        sde: design.show_description,
        sst: design.show_specs_table,
        sqr: design.show_qr_code,
        sbc: design.show_bleed_and_crop_marks,
        sfg: design.show_fold_guides,
        scr: design.show_calibration_ruler,
        slo: design.show_logo,
        sss: design.show_screenshots,
        ff: (design.font_family != "sans").then(|| design.font_family.clone()),
        fos: (design.front_overlay_style != "gradient").then(|| design.front_overlay_style.clone()),
        foo: ((design.front_overlay_opacity - 0.72).abs() > 0.001)
            .then_some(design.front_overlay_opacity),
        age: design.age_rating.clone(),
        ed: design.edition_badge.clone(),
        ft: design.feature_tags.clone(),
        cpc: (design.case_plastic_color != default_plastic).then(|| design.case_plastic_color.clone()),
        fin: (design.finish_style != "glossy").then(|| design.finish_style.clone()),
        bf: (design.border_frame != "none").then(|| design.border_frame.clone()),
        bp: (design.back_pattern != "none").then(|| design.back_pattern.clone()),
        mh: (design.media_holder != MediaHolderKind::OpticalDisc).then_some(design.media_holder),
        usb: usb_differs.then(|| design.usb_cradle.clone()),
        msd: design.micro_sd_backup_slot,
        cst: ((design.cardstock_thickness_mm - 0.45).abs() > 0.001)
            .then_some(design.cardstock_thickness_mm),
        tr,
        assets,
    }
}

impl CompactSharePayload {
    pub(crate) fn into_design(mut self, target_game_key: Option<&str>) -> BoxArtDesign {
        let cover_transform = self
            .tr
            .remove("cover")
            .map(|s| s.into_transform("cover"))
            .unwrap_or_default();
        let hero_transform = self
            .tr
            .remove("hero")
            .map(|s| s.into_transform("cover"))
            .unwrap_or_default();
        let logo_transform = self
            .tr
            .remove("logo")
            .map(|s| s.into_transform("contain"))
            .unwrap_or_else(|| ImageSlotTransform {
                fit_mode: "contain".to_owned(),
                ..ImageSlotTransform::default()
            });
        let back_bg_transform = self
            .tr
            .remove("back_bg")
            .map(|s| s.into_transform("cover"))
            .unwrap_or_default();
        let spine_transform = self
            .tr
            .remove("spine")
            .map(|s| s.into_transform("cover"))
            .unwrap_or_default();
        let disc_transform = self
            .tr
            .remove("disc")
            .map(|s| s.into_transform("cover"))
            .unwrap_or_default();

        let screenshot_transforms = ["screenshot_0", "screenshot_1", "screenshot_2"]
            .into_iter()
            .map(|k| {
                self.tr
                    .remove(k)
                    .map(|s| s.into_transform("cover"))
                    .unwrap_or_default()
            })
            .collect();

        let game_key = target_game_key
            .filter(|s| !s.trim().is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or(self.gk);

        BoxArtDesign {
            schema_version: 2,
            design_id: None,
            game_key: game_key.clone(),
            template: self.tpl,
            palette_mode: self.pm,
            palette: self.pal,
            front_style: self.fs,
            cover_image_path: None,
            hero_image_path: None,
            logo_image_path: None,
            cover_zoom: cover_transform.zoom,
            cover_offset_x: cover_transform.offset_x,
            cover_offset_y: cover_transform.offset_y,
            hero_zoom: hero_transform.zoom,
            hero_offset_x: hero_transform.offset_x,
            hero_offset_y: hero_transform.offset_y,
            spine_alignment: self.sa.unwrap_or(SpineAlignment::Center),
            spine_title_bold: self.stb,
            show_catalog_number: self.scn,
            show_store_badge: self.ssb,
            show_hero_strip: self.shs,
            show_description: self.sde,
            show_specs_table: self.sst,
            show_qr_code: self.sqr,
            show_bleed_and_crop_marks: self.sbc,
            show_fold_guides: self.sfg,
            show_calibration_ruler: self.scr,
            title: self.title,
            subtitle: self.sub,
            store: self.store,
            catalog_number: self.cat,
            developer: self.dev,
            publisher: self.pub_,
            release_year: self.yr,
            genres: self.gen,
            description: self.desc,
            build_version: self.bv.unwrap_or_else(|| "1.0".to_owned()),
            archive_id: None,
            media_label: self.ml,
            volume_index: self.vi.unwrap_or(1),
            total_volumes: self.tv.unwrap_or(1),
            original_size_bytes: 0,
            compressed_size_bytes: 0,
            qr_payload: self.qr.unwrap_or_else(|| format!("coldshelf://{game_key}")),
            cover_transform,
            hero_transform,
            logo_transform,
            show_logo: self.slo,
            back_bg_image_path: None,
            back_bg_transform,
            screenshot_paths: Vec::new(),
            screenshot_transforms,
            show_screenshots: self.sss,
            spine_image_path: None,
            spine_transform,
            disc_image_path: None,
            disc_transform,
            font_family: self.ff.unwrap_or_else(|| "sans".to_owned()),
            front_overlay_style: self.fos.unwrap_or_else(|| "gradient".to_owned()),
            front_overlay_opacity: self.foo.unwrap_or(0.72),
            age_rating: self.age,
            edition_badge: self.ed,
            feature_tags: self.ft,
            case_plastic_color: self
                .cpc
                .unwrap_or_else(|| default_case_plastic_color_for_template(self.tpl).to_owned()),
            finish_style: self.fin.unwrap_or_else(|| "glossy".to_owned()),
            border_frame: self.bf.unwrap_or_else(|| "none".to_owned()),
            back_pattern: self.bp.unwrap_or_else(|| "none".to_owned()),
            media_holder: self.mh.unwrap_or(MediaHolderKind::OpticalDisc),
            usb_cradle: self.usb.unwrap_or_default(),
            micro_sd_backup_slot: self.msd,
            cardstock_thickness_mm: self.cst.unwrap_or(0.45),
        }
    }
}

const BASE64URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn encode_base64url(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(BASE64URL_ALPHABET[((triple >> 18) & 0x3F) as usize] as char);
        out.push(BASE64URL_ALPHABET[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(BASE64URL_ALPHABET[((triple >> 6) & 0x3F) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(BASE64URL_ALPHABET[(triple & 0x3F) as usize] as char);
        }
    }
    out
}

fn decode_base64url(input: &str) -> Result<Vec<u8>> {
    let mut vals = Vec::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' => continue,
            _ => {
                return Err(ColdShelfError::InvalidPath(
                    "Invalid character in ColdShelf share code".to_owned(),
                ))
            }
        };
        vals.push(val);
    }

    let mut out = Vec::with_capacity((vals.len() * 3) / 4);
    for chunk in vals.chunks(4) {
        if chunk.len() < 2 {
            return Err(ColdShelfError::InvalidPath(
                "Truncated ColdShelf share code".to_owned(),
            ));
        }
        let b0 = chunk[0] as u32;
        let b1 = chunk[1] as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let b3 = chunk.get(3).copied().unwrap_or(0) as u32;
        let triple = (b0 << 18) | (b1 << 12) | (b2 << 6) | b3;
        out.push(((triple >> 16) & 0xFF) as u8);
        if chunk.len() > 2 {
            out.push(((triple >> 8) & 0xFF) as u8);
        }
        if chunk.len() > 3 {
            out.push((triple & 0xFF) as u8);
        }
    }
    Ok(out)
}

fn file_blake3_short(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let hex = blake3::hash(&bytes).to_hex().to_string();
    Some(hex[..16].to_owned())
}

fn sanitize_dir_segment(raw: &str) -> String {
    let out: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty() {
        "shared".to_owned()
    } else {
        out
    }
}

fn is_http_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.starts_with("http://") || trimmed.starts_with("https://")
}

fn normalized_paths_match(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    let sa = a.to_string_lossy().replace('\\', "/");
    let sb = b.to_string_lossy().replace('\\', "/");
    #[cfg(windows)]
    {
        sa.eq_ignore_ascii_case(&sb)
    }
    #[cfg(not(windows))]
    {
        sa == sb
    }
}

fn extract_12char_hash_suffix(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    let (_, suffix) = stem.rsplit_once('_')?;
    if suffix.len() == 12 && suffix.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(suffix.to_ascii_lowercase())
    } else {
        None
    }
}

fn kind_for_meta_slot(meta_slot: &str) -> Option<MediaAssetKind> {
    match meta_slot {
        "cover" => Some(MediaAssetKind::Cover),
        "hero" => Some(MediaAssetKind::Hero),
        "logo" => Some(MediaAssetKind::Logo),
        "icon" => Some(MediaAssetKind::Icon),
        _ => None,
    }
}

/// Resolves remote URLs and `meta_slot` references for all populated slots in `design`
/// across explicit caller URLs, `.source_urls.json`, `gallery_assets` hashes, primary
/// metadata paths, and Steam `librarycache` filenames.
pub fn resolve_slot_sources_from_metadata(
    design: &BoxArtDesign,
    meta: Option<&GameRichMetadata>,
    base_urls: &BTreeMap<String, String>,
) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let mut resolved_urls = BTreeMap::new();
    let mut resolved_meta_slots = BTreeMap::new();

    for slot in ALL_SHARE_SLOTS {
        if let Some(u) = base_urls
            .get(slot)
            .map(|s| s.trim().to_owned())
            .filter(|s| is_http_url(s))
        {
            resolved_urls.insert(slot.to_owned(), u);
        }

        let Some(path) = slot_path(design, slot).filter(|p| !p.as_os_str().is_empty()) else {
            continue;
        };

        let file_name_lower = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_user_upload = file_name_lower.starts_with("upload_");
        let path_lower = path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
        let is_in_artwork_cache = path_lower.contains("artwork_cache");

        // Layer 2: sidecar `.source_urls.json` next to cached artwork file
        if !resolved_urls.contains_key(slot) {
            if let Some(cached_url) = lookup_cached_artwork_url(path) {
                resolved_urls.insert(slot.to_owned(), cached_url);
            }
        }

        // Layer 3: match `gallery_assets` by `local_path` or `{slot}_{blake3(url)[..12]}.{ext}`
        if !resolved_urls.contains_key(slot) {
            if let Some(m) = meta {
                let hash_suffix = extract_12char_hash_suffix(path);
                let matched_gallery_url = m.gallery_assets.iter().find_map(|asset| {
                    let asset_url = asset.url.as_deref().map(str::trim).filter(|u| is_http_url(u))?;
                    if asset.local_path.as_deref().is_some_and(|lp| normalized_paths_match(lp, path)) {
                        return Some(asset_url.to_owned());
                    }
                    if let Some(ref suffix) = hash_suffix {
                        let url_hash = blake3::hash(asset_url.as_bytes()).to_hex().to_string();
                        if url_hash.starts_with(suffix) {
                            return Some(asset_url.to_owned());
                        }
                    }
                    None
                });
                if let Some(u) = matched_gallery_url {
                    resolved_urls.insert(slot.to_owned(), u);
                }
            }
        }

        // Layer 4: primary metadata slot / Steam librarycache fallback
        let skip_primary_fallback =
            is_user_upload || meta.is_some_and(|m| m.user_locked && !is_in_artwork_cache);
        if !skip_primary_fallback {
            let mut detected_meta_slot: Option<&'static str> = None;
            if let Some(m) = meta {
                if m.cover_path.as_ref().is_some_and(|p| normalized_paths_match(p, path)) {
                    detected_meta_slot = Some("cover");
                } else if m.hero_path.as_ref().is_some_and(|p| normalized_paths_match(p, path)) {
                    detected_meta_slot = Some("hero");
                } else if m.logo_path.as_ref().is_some_and(|p| normalized_paths_match(p, path)) {
                    detected_meta_slot = Some("logo");
                } else if m.icon_path.as_ref().is_some_and(|p| normalized_paths_match(p, path)) {
                    detected_meta_slot = Some("icon");
                }
            }

            if detected_meta_slot.is_none() && path_lower.contains("librarycache") {
                if file_name_lower.contains("library_hero") {
                    detected_meta_slot = Some("hero");
                } else if file_name_lower.contains("logo") {
                    detected_meta_slot = Some("logo");
                } else if file_name_lower.contains("library_600x900")
                    || file_name_lower.contains("header")
                {
                    detected_meta_slot = Some("cover");
                }
            }

            if let Some(ms) = detected_meta_slot {
                resolved_meta_slots.insert(slot.to_owned(), ms.to_owned());
                if !resolved_urls.contains_key(slot) {
                    if let (Some(m), Some(target_kind)) = (meta, kind_for_meta_slot(ms)) {
                        if let Some(url) = m.gallery_assets.iter().find_map(|asset| {
                            (asset.kind == target_kind)
                                .then(|| asset.url.as_deref().map(str::trim))
                                .flatten()
                                .filter(|u| is_http_url(u))
                                .map(ToOwned::to_owned)
                        }) {
                            resolved_urls.insert(slot.to_owned(), url);
                        }
                    }
                }
            }
        }
    }

    (resolved_urls, resolved_meta_slots)
}

/// Encodes a `BoxArtDesign` + known slot URLs into a compact, checksummed `CS1-...` share code.
pub fn encode_design_share_code(
    design: &BoxArtDesign,
    slot_urls: &BTreeMap<String, String>,
) -> Result<ShareCodeExportResult> {
    encode_design_share_code_with_meta(design, slot_urls, &BTreeMap::new())
}

/// Encodes a `BoxArtDesign` + known slot URLs and metadata slot fallbacks into a `CS1-...` code.
pub fn encode_design_share_code_with_meta(
    design: &BoxArtDesign,
    slot_urls: &BTreeMap<String, String>,
    slot_meta_refs: &BTreeMap<String, String>,
) -> Result<ShareCodeExportResult> {
    let mut assets = BTreeMap::new();
    let mut local_only_slots = Vec::new();
    let mut remote_asset_count = 0usize;

    for slot in ALL_SHARE_SLOTS {
        let has_local = slot_path(design, slot).is_some_and(|p| !p.as_os_str().is_empty());
        let remote_url = slot_urls
            .get(slot)
            .map(|u| u.trim().to_owned())
            .filter(|u| is_http_url(u));
        let meta_slot = slot_meta_refs
            .get(slot)
            .map(|s| s.trim().to_owned())
            .filter(|s| matches!(s.as_str(), "cover" | "hero" | "logo" | "icon"));

        if !has_local && remote_url.is_none() && meta_slot.is_none() {
            continue;
        }

        let hash = slot_path(design, slot)
            .filter(|p| p.is_file())
            .and_then(|p| file_blake3_short(p));

        if remote_url.is_some() || meta_slot.is_some() {
            remote_asset_count += 1;
            assets.insert(
                slot.to_owned(),
                ShareAssetRef {
                    url: remote_url,
                    blake3: hash,
                    embedded_name: None,
                    meta_slot,
                },
            );
        } else if has_local {
            local_only_slots.push(slot.to_owned());
            assets.insert(
                slot.to_owned(),
                ShareAssetRef {
                    url: None,
                    blake3: hash,
                    embedded_name: None,
                    meta_slot: None,
                },
            );
        }
    }

    let payload = build_compact_payload(design, assets);
    let json = serde_json::to_vec(&payload)?;
    let compressed = zstd::stream::encode_all(Cursor::new(&json), 19)?;
    let checksum = blake3::hash(&compressed);

    let mut framed = Vec::with_capacity(4 + compressed.len());
    framed.extend_from_slice(&checksum.as_bytes()[..4]);
    framed.extend_from_slice(&compressed);

    let code = format!("{SHARE_CODE_PREFIX}{}", encode_base64url(&framed));
    Ok(ShareCodeExportResult {
        code_length: code.len(),
        code,
        has_local_only_assets: !local_only_slots.is_empty(),
        local_only_slots,
        remote_asset_count,
    })
}

pub(crate) fn decode_design_share_code_payload(code: &str) -> Result<CompactSharePayload> {
    let trimmed = code.trim();
    let body = trimmed.strip_prefix(SHARE_CODE_PREFIX).ok_or_else(|| {
        ColdShelfError::InvalidPath(
            "Invalid share code format (must start with CS1-)".to_owned(),
        )
    })?;
    let framed = decode_base64url(body)?;
    if framed.len() < 5 {
        return Err(ColdShelfError::InvalidPath(
            "Share code payload is too short or corrupted".to_owned(),
        ));
    }
    let (sum_bytes, compressed) = framed.split_at(4);
    let expected = blake3::hash(compressed);
    if &expected.as_bytes()[..4] != sum_bytes {
        return Err(ColdShelfError::InvalidPath(
            "Share code checksum verification failed".to_owned(),
        ));
    }
    let decompressed = zstd::stream::decode_all(Cursor::new(compressed))?;
    let payload: CompactSharePayload = serde_json::from_slice(&decompressed)?;
    if payload.v != 1 {
        return Err(ColdShelfError::InvalidPath(format!(
            "Unsupported share payload version: {}",
            payload.v
        )));
    }
    Ok(payload)
}

/// Imports a `CS1-...` share code, downloading any referenced remote URLs into `cache_root`.
pub fn import_design_share_code(
    code: &str,
    cache_root: &Path,
    target_game_key: Option<&str>,
) -> Result<ImportedDesignResult> {
    import_design_share_code_with_metadata(code, cache_root, target_game_key, |_, _, _| None)
}

/// Imports a `CS1-...` share code with an optional metadata resolver fallback for `meta_slot` entries.
pub fn import_design_share_code_with_metadata(
    code: &str,
    cache_root: &Path,
    target_game_key: Option<&str>,
    resolve_meta: impl FnOnce(&str, &str, StoreKind) -> Option<GameRichMetadata>,
) -> Result<ImportedDesignResult> {
    let payload = decode_design_share_code_payload(code)?;
    let original_game_key = payload.gk.clone();
    let original_title = payload.title.clone();
    let original_store = payload.store;
    let asset_refs = payload.assets.clone();
    let mut design = payload.into_design(target_game_key);
    let game_key = design.game_key.clone();

    let mut downloaded_asset_count = 0usize;
    let mut missing_slots = Vec::new();
    let mut warnings = Vec::new();
    let mut resolver_opt = Some(resolve_meta);
    let mut cached_meta: Option<GameRichMetadata> = None;

    for (slot, asset_ref) in asset_refs {
        let mut download_err: Option<String> = None;
        if let Some(url) = asset_ref.url {
            match cache_remote_media_asset(&game_key, &url, &slot, cache_root) {
                Ok(local_path) => {
                    set_slot_path(&mut design, &slot, local_path);
                    downloaded_asset_count += 1;
                    continue;
                }
                Err(err) => {
                    download_err = Some(format!("{slot}: {err}"));
                }
            }
        }

        if let Some(ref ms) = asset_ref.meta_slot {
            if cached_meta.is_none() {
                if let Some(resolver) = resolver_opt.take() {
                    cached_meta = resolver(&original_game_key, &original_title, original_store);
                }
            }
            let fallback_path = cached_meta.as_ref().and_then(|meta| match ms.as_str() {
                "cover" => meta.cover_path.clone(),
                "hero" => meta.hero_path.clone(),
                "logo" => meta.logo_path.clone(),
                "icon" => meta.icon_path.clone(),
                _ => None,
            });
            if let Some(p) = fallback_path.filter(|p| p.is_file()) {
                set_slot_path(&mut design, &slot, p);
                downloaded_asset_count += 1;
                continue;
            }
        }

        missing_slots.push(slot);
        if let Some(err) = download_err {
            warnings.push(err);
        }
    }

    design.screenshot_paths.retain(|p| !p.as_os_str().is_empty());

    Ok(ImportedDesignResult {
        design,
        embedded_asset_count: 0,
        downloaded_asset_count,
        missing_slots,
        warnings,
    })
}

/// Exports a `BoxArtDesign` and all local image assets into a single compressed `.csbox` file.
pub fn export_design_csbox(
    design: &BoxArtDesign,
    slot_urls: &BTreeMap<String, String>,
    output_path: &Path,
) -> Result<CsboxExportResult> {
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut assets = BTreeMap::new();
    let mut embedded_blobs: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut hash_to_archive_name: HashMap<String, String> = HashMap::new();

    for slot in ALL_SHARE_SLOTS {
        let remote_url = slot_urls
            .get(slot)
            .map(|u| u.trim().to_owned())
            .filter(|u| u.starts_with("http://") || u.starts_with("https://"));

        if let Some(path) = slot_path(design, slot).filter(|p| p.is_file()) {
            let bytes = fs::read(path)?;
            if bytes.len() as u64 > MAX_CSBOX_ASSET_BYTES {
                return Err(ColdShelfError::InvalidPath(format!(
                    "Asset for slot '{slot}' exceeds 20 MiB package limit"
                )));
            }
            let hash_hex = blake3::hash(&bytes).to_hex().to_string();
            let short_hash = hash_hex[..16].to_owned();
            let archive_name = if let Some(existing) = hash_to_archive_name.get(&short_hash) {
                existing.clone()
            } else {
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .filter(|s| matches!(s.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif"))
                    .unwrap_or_else(|| "png".to_owned());
                let name = format!("assets/{short_hash}.{ext}");
                hash_to_archive_name.insert(short_hash.clone(), name.clone());
                embedded_blobs.insert(name.clone(), bytes);
                name
            };
            assets.insert(
                slot.to_owned(),
                ShareAssetRef {
                    url: remote_url,
                    blake3: Some(short_hash),
                    embedded_name: Some(archive_name),
                    meta_slot: None,
                },
            );
        } else if let Some(url) = remote_url {
            assets.insert(
                slot.to_owned(),
                ShareAssetRef {
                    url: Some(url),
                    blake3: None,
                    embedded_name: None,
                    meta_slot: None,
                },
            );
        }
    }

    let payload = build_compact_payload(design, assets);
    let manifest_bytes = serde_json::to_vec_pretty(&payload)?;

    let mut tar_buf = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar_buf);
        let mut header = tar::Header::new_gnu();
        header.set_size(manifest_bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, "manifest.json", Cursor::new(&manifest_bytes))?;

        for (name, data) in &embedded_blobs {
            let mut asset_header = tar::Header::new_gnu();
            asset_header.set_size(data.len() as u64);
            asset_header.set_mode(0o644);
            asset_header.set_cksum();
            builder.append_data(&mut asset_header, name, Cursor::new(data))?;
        }
        builder.finish()?;
    }

    let compressed = zstd::stream::encode_all(Cursor::new(&tar_buf), 9)?;
    let mut out_bytes = Vec::with_capacity(CSBOX_MAGIC.len() + compressed.len());
    out_bytes.extend_from_slice(CSBOX_MAGIC);
    out_bytes.extend_from_slice(&compressed);

    fs::write(output_path, &out_bytes)?;

    Ok(CsboxExportResult {
        output_path: output_path.to_path_buf(),
        bytes_written: out_bytes.len() as u64,
        embedded_asset_count: embedded_blobs.len(),
    })
}

/// Imports a `.csbox` package, extracting embedded assets into `cache_root` and re-wiring slot paths.
pub fn import_design_csbox(
    package_path: &Path,
    cache_root: &Path,
    target_game_key: Option<&str>,
) -> Result<ImportedDesignResult> {
    let raw = fs::read(package_path)?;
    if !raw.starts_with(CSBOX_MAGIC) {
        return Err(ColdShelfError::InvalidPath(
            "Invalid .csbox package header".to_owned(),
        ));
    }
    let tar_bytes = zstd::stream::decode_all(Cursor::new(&raw[CSBOX_MAGIC.len()..]))?;
    if tar_bytes.len() as u64 > MAX_CSBOX_TOTAL_BYTES {
        return Err(ColdShelfError::InvalidPath(
            ".csbox package exceeds maximum allowed uncompressed size".to_owned(),
        ));
    }

    let mut archive = tar::Archive::new(Cursor::new(&tar_bytes));
    let mut manifest_bytes: Option<Vec<u8>> = None;
    let mut extracted_files: HashMap<String, Vec<u8>> = HashMap::new();

    for entry in archive.entries()? {
        let entry = entry?;
        let rel = entry.path()?.to_path_buf();
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if rel.is_absolute() || rel_str.contains("..") {
            return Err(ColdShelfError::InvalidPath(format!(
                "Unsafe path inside .csbox package: {rel_str}"
            )));
        }
        let mut buf = Vec::new();
        entry.take(MAX_CSBOX_ASSET_BYTES + 1).read_to_end(&mut buf)?;
        if buf.len() as u64 > MAX_CSBOX_ASSET_BYTES {
            return Err(ColdShelfError::InvalidPath(format!(
                "Asset '{rel_str}' exceeds 20 MiB limit"
            )));
        }
        if rel_str == "manifest.json" {
            manifest_bytes = Some(buf);
        } else if rel_str.starts_with("assets/") {
            extracted_files.insert(rel_str, buf);
        }
    }

    let manifest_raw = manifest_bytes.ok_or_else(|| {
        ColdShelfError::InvalidPath("Missing manifest.json inside .csbox package".to_owned())
    })?;
    let payload: CompactSharePayload = serde_json::from_slice(&manifest_raw)?;
    if payload.v != 1 {
        return Err(ColdShelfError::InvalidPath(format!(
            "Unsupported .csbox manifest version: {}",
            payload.v
        )));
    }

    let asset_refs = payload.assets.clone();
    let mut design = payload.into_design(target_game_key);
    let game_key = design.game_key.clone();
    let asset_dir = cache_root
        .join("artwork_cache")
        .join(sanitize_dir_segment(&game_key));
    fs::create_dir_all(&asset_dir)?;

    let mut embedded_asset_count = 0usize;
    let mut downloaded_asset_count = 0usize;
    let mut missing_slots = Vec::new();
    let mut warnings = Vec::new();

    for (slot, asset_ref) in asset_refs {
        if let Some(emb_name) = asset_ref.embedded_name {
            if let Some(bytes) = extracted_files.get(&emb_name) {
                let actual_hash = blake3::hash(bytes).to_hex().to_string();
                let short_actual = &actual_hash[..16];
                if let Some(expected) = asset_ref.blake3.as_deref() {
                    if expected != short_actual {
                        missing_slots.push(slot.clone());
                        warnings.push(format!("{slot}: checksum mismatch in .csbox asset"));
                        continue;
                    }
                }
                let ext = Path::new(&emb_name)
                    .extension()
                    .and_then(|s| s.to_str())
                    .filter(|s| matches!(s.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif"))
                    .unwrap_or("png");
                let dest = asset_dir.join(format!("shared_{short_actual}.{ext}"));
                if !dest.is_file() {
                    fs::write(&dest, bytes)?;
                }
                set_slot_path(&mut design, &slot, dest);
                embedded_asset_count += 1;
                continue;
            }
        }

        if let Some(url) = asset_ref.url {
            match cache_remote_media_asset(&game_key, &url, &slot, cache_root) {
                Ok(local_path) => {
                    set_slot_path(&mut design, &slot, local_path);
                    downloaded_asset_count += 1;
                }
                Err(err) => {
                    missing_slots.push(slot.clone());
                    warnings.push(format!("{slot}: {err}"));
                }
            }
        } else {
            missing_slots.push(slot);
        }
    }

    design.screenshot_paths.retain(|p| !p.as_os_str().is_empty());

    Ok(ImportedDesignResult {
        design,
        embedded_asset_count,
        downloaded_asset_count,
        missing_slots,
        warnings,
    })
}

/// Ensures fallback palette exists if caller inspects palette helper.
#[allow(dead_code)]
fn _default_palette_keepalive() -> BoxArtPalette {
    preset_palette(PaletteMode::TactileObsidian, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};
    use tempfile::tempdir;

    fn sample_design() -> BoxArtDesign {
        BoxArtDesign {
            schema_version: 2,
            design_id: Some("orig-id".to_owned()),
            game_key: "steam:220".to_owned(),
            template: BoxArtTemplate::BlurayCase,
            palette_mode: PaletteMode::Custom,
            palette: BoxArtPalette {
                surface: "#101218".to_owned(),
                surface_alt: "#1A1E28".to_owned(),
                accent: "#F59E0B".to_owned(),
                text_primary: "#F8FAFC".to_owned(),
                text_muted: "#94A3B8".to_owned(),
                badge_bg: "#F59E0B".to_owned(),
                badge_text: "#090A0D".to_owned(),
            },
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
            title: "Half-Life 2".to_owned(),
            subtitle: Some("Collector Edition".to_owned()),
            store: StoreKind::Steam,
            catalog_number: "#007".to_owned(),
            developer: Some("Valve".to_owned()),
            publisher: Some("Valve".to_owned()),
            release_year: Some("2004".to_owned()),
            genres: vec!["Action".to_owned(), "FPS".to_owned()],
            description: Some("City 17 preservation box.".to_owned()),
            build_version: "1.0".to_owned(),
            archive_id: None,
            media_label: Some("USB-64GB".to_owned()),
            volume_index: 1,
            total_volumes: 1,
            original_size_bytes: 0,
            compressed_size_bytes: 0,
            qr_payload: "coldshelf://steam:220".to_owned(),
            cover_transform: ImageSlotTransform {
                zoom: 1.25,
                offset_x: 3.0,
                offset_y: -2.0,
                ..ImageSlotTransform::default()
            },
            hero_transform: ImageSlotTransform::default(),
            logo_transform: ImageSlotTransform {
                fit_mode: "contain".to_owned(),
                ..ImageSlotTransform::default()
            },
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
            age_rating: Some("PEGI 16".to_owned()),
            edition_badge: Some("COLLECTOR".to_owned()),
            feature_tags: vec!["BLAKE3".to_owned()],
            case_plastic_color: "#0b3d91".to_owned(),
            finish_style: "metallic".to_owned(),
            border_frame: "double".to_owned(),
            back_pattern: "scanlines".to_owned(),
            media_holder: MediaHolderKind::ModularUsb,
            usb_cradle: UsbCradleSpec::default(),
            micro_sd_backup_slot: false,
            cardstock_thickness_mm: 0.45,
        }
    }

    #[test]
    fn share_code_round_trip_is_compact_and_verifies_checksum() {
        let mut d = sample_design();
        d.cover_image_path = Some(PathBuf::from("C:\\nonexistent\\custom_cover.png"));
        let mut urls = BTreeMap::new();
        urls.insert(
            "cover".to_owned(),
            "https://cdn.example.com/hl2/cover.jpg".to_owned(),
        );

        let exported = encode_design_share_code(&d, &urls).unwrap();
        assert!(exported.code.starts_with("CS1-"));
        assert!(!exported.has_local_only_assets);
        assert_eq!(exported.remote_asset_count, 1);
        assert!(exported.code_length < 900);

        let decoded = decode_design_share_code_payload(&exported.code).unwrap();
        assert_eq!(
            decoded.assets.get("cover").and_then(|a| a.url.as_deref()),
            Some("https://cdn.example.com/hl2/cover.jpg")
        );
        let restored = decoded.into_design(None);
        assert_eq!(restored.title, "Half-Life 2");
        assert_eq!(restored.finish_style, "metallic");
        assert_eq!(restored.back_pattern, "scanlines");
        assert!((restored.cover_transform.zoom - 1.25).abs() < 0.001);
        assert_eq!(restored.design_id, None);

        // Tampering a character must fail checksum verification
        let mut tampered = exported.code.clone();
        let last = tampered.pop().unwrap();
        tampered.push(if last == 'A' { 'B' } else { 'A' });
        assert!(decode_design_share_code_payload(&tampered).is_err());
    }

    #[test]
    fn share_code_flags_local_only_custom_images() {
        let tmp = tempdir().unwrap();
        let local_bg = tmp.path().join("custom_bg.png");
        let img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_pixel(16, 16, Rgb([40, 80, 120]));
        img.save(&local_bg).unwrap();

        let mut d = sample_design();
        d.back_bg_image_path = Some(local_bg);

        let exported = encode_design_share_code(&d, &BTreeMap::new()).unwrap();
        assert!(exported.has_local_only_assets);
        assert_eq!(exported.local_only_slots, vec!["back_bg".to_owned()]);
    }

    #[test]
    fn csbox_round_trip_embeds_and_deduplicates_local_images_losslessly() {
        let tmp = tempdir().unwrap();
        let cover_file = tmp.path().join("cover.png");
        let bg_file = tmp.path().join("bg.png");
        let img_a: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_pixel(24, 32, Rgb([200, 40, 40]));
        let img_b: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_pixel(32, 24, Rgb([20, 60, 180]));
        img_a.save(&cover_file).unwrap();
        img_b.save(&bg_file).unwrap();

        let mut d = sample_design();
        d.cover_image_path = Some(cover_file.clone());
        // Reuse cover_file in hero slot to verify content deduplication
        d.hero_image_path = Some(cover_file.clone());
        d.back_bg_image_path = Some(bg_file.clone());

        let pkg_path = tmp.path().join("hl2_collector.csbox");
        let export_res = export_design_csbox(&d, &BTreeMap::new(), &pkg_path).unwrap();
        assert_eq!(export_res.embedded_asset_count, 2);
        assert!(pkg_path.is_file());

        let import_cache = tmp.path().join("receiver_cache");
        let imported = import_design_csbox(&pkg_path, &import_cache, Some("gog:220")).unwrap();
        assert_eq!(imported.embedded_asset_count, 3);
        assert!(imported.missing_slots.is_empty());
        assert_eq!(imported.design.game_key, "gog:220");
        assert_eq!(imported.design.title, "Half-Life 2");
        assert!(imported.design.cover_image_path.as_ref().unwrap().is_file());
        assert!(imported.design.hero_image_path.as_ref().unwrap().is_file());
        assert!(imported.design.back_bg_image_path.as_ref().unwrap().is_file());
        assert_eq!(
            fs::read(imported.design.cover_image_path.unwrap()).unwrap(),
            fs::read(&cover_file).unwrap()
        );
        assert_eq!(
            fs::read(imported.design.back_bg_image_path.unwrap()).unwrap(),
            fs::read(&bg_file).unwrap()
        );
    }

    #[test]
    fn records_and_looks_up_cached_artwork_source_url() {
        use crate::metadata::{lookup_cached_artwork_url, record_cached_artwork_url};

        let tmp = tempdir().unwrap();
        let file = tmp.path().join("cover.jpg");
        fs::write(&file, b"img").unwrap();
        let url = "https://cdn.example.com/game/cover.jpg";

        assert_eq!(lookup_cached_artwork_url(&file), None);
        record_cached_artwork_url(&file, url);
        assert_eq!(lookup_cached_artwork_url(&file).as_deref(), Some(url));
    }

    #[test]
    fn resolves_already_cached_gallery_hash_and_primary_metadata_slots_for_share_code() {
        use crate::model::{CoverAspect, MediaAssetOption};
        use chrono::Utc;

        let tmp = tempdir().unwrap();
        let asset_dir = tmp.path().join("artwork_cache").join("steam_220");
        fs::create_dir_all(&asset_dir).unwrap();

        let cover_file = asset_dir.join("cover.jpg");
        let hero_file = asset_dir.join("hero.jpg");
        let logo_file = asset_dir.join("logo.png");
        let bg_url = "https://cdn.example.com/steam/220/bg_raw.jpg";
        let bg_hash12 = &blake3::hash(bg_url.as_bytes()).to_hex().to_string()[..12];
        let bg_file = asset_dir.join(format!("back_bg_{bg_hash12}.jpg"));

        for p in [&cover_file, &hero_file, &logo_file, &bg_file] {
            fs::write(p, b"fake-image-bytes").unwrap();
        }

        let cover_url = "https://cdn.example.com/steam/220/library_600x900.jpg";
        let hero_url = "https://cdn.example.com/steam/220/library_hero.jpg";
        let logo_url = "https://cdn.example.com/steam/220/logo.png";

        let meta = GameRichMetadata {
            game_key: "steam:220".to_owned(),
            title: "Half-Life 2".to_owned(),
            description: None,
            developer: None,
            publisher: None,
            franchise: None,
            canonical_id: None,
            release_year: None,
            genres: Vec::new(),
            cover_path: Some(cover_file.clone()),
            cover_aspect: Some(CoverAspect::Portrait),
            cover_width: Some(600),
            cover_height: Some(900),
            hero_path: Some(hero_file.clone()),
            logo_path: Some(logo_file.clone()),
            icon_path: None,
            gallery_assets: vec![
                MediaAssetOption {
                    id: "c1".to_owned(),
                    kind: MediaAssetKind::Cover,
                    provider: "steam".to_owned(),
                    label: "Cover".to_owned(),
                    url: Some(cover_url.to_owned()),
                    local_path: None,
                    width: Some(600),
                    height: Some(900),
                },
                MediaAssetOption {
                    id: "h1".to_owned(),
                    kind: MediaAssetKind::Hero,
                    provider: "steam".to_owned(),
                    label: "Hero".to_owned(),
                    url: Some(hero_url.to_owned()),
                    local_path: None,
                    width: Some(1920),
                    height: Some(620),
                },
                MediaAssetOption {
                    id: "l1".to_owned(),
                    kind: MediaAssetKind::Logo,
                    provider: "steam".to_owned(),
                    label: "Logo".to_owned(),
                    url: Some(logo_url.to_owned()),
                    local_path: None,
                    width: Some(640),
                    height: Some(360),
                },
                MediaAssetOption {
                    id: "b1".to_owned(),
                    kind: MediaAssetKind::Background,
                    provider: "steam".to_owned(),
                    label: "BG".to_owned(),
                    url: Some(bg_url.to_owned()),
                    local_path: None,
                    width: Some(1920),
                    height: Some(1080),
                },
            ],
            source: "steam".to_owned(),
            match_confidence: Some(1.0),
            user_locked: false,
            schema_version: 2,
            updated_at: Utc::now(),
        };

        let mut d = sample_design();
        d.cover_image_path = Some(cover_file);
        d.hero_image_path = Some(hero_file);
        d.logo_image_path = Some(logo_file);
        d.back_bg_image_path = Some(bg_file);

        let (urls, meta_slots) = resolve_slot_sources_from_metadata(&d, Some(&meta), &BTreeMap::new());
        assert_eq!(urls.get("cover").map(String::as_str), Some(cover_url));
        assert_eq!(urls.get("hero").map(String::as_str), Some(hero_url));
        assert_eq!(urls.get("logo").map(String::as_str), Some(logo_url));
        assert_eq!(urls.get("back_bg").map(String::as_str), Some(bg_url));
        assert_eq!(meta_slots.get("cover").map(String::as_str), Some("cover"));
        assert_eq!(meta_slots.get("hero").map(String::as_str), Some("hero"));
        assert_eq!(meta_slots.get("logo").map(String::as_str), Some("logo"));

        let exported = encode_design_share_code_with_meta(&d, &urls, &meta_slots).unwrap();
        assert!(!exported.has_local_only_assets);
        assert!(exported.local_only_slots.is_empty());
        assert_eq!(exported.remote_asset_count, 4);
    }

    #[test]
    fn import_share_code_restores_meta_slot_artwork_via_resolver() {
        use chrono::Utc;

        let tmp = tempdir().unwrap();
        let src_cover = tmp.path().join("librarycache").join("220").join("library_600x900.jpg");
        let src_hero = tmp.path().join("librarycache").join("220").join("library_hero.jpg");
        fs::create_dir_all(src_cover.parent().unwrap()).unwrap();
        fs::write(&src_cover, b"steam-cover").unwrap();
        fs::write(&src_hero, b"steam-hero").unwrap();

        let mut d = sample_design();
        d.cover_image_path = Some(src_cover.clone());
        d.hero_image_path = Some(src_hero.clone());

        let (_urls, meta_slots) = resolve_slot_sources_from_metadata(&d, None, &BTreeMap::new());
        assert_eq!(meta_slots.get("cover").map(String::as_str), Some("cover"));
        assert_eq!(meta_slots.get("hero").map(String::as_str), Some("hero"));

        let exported = encode_design_share_code_with_meta(&d, &BTreeMap::new(), &meta_slots).unwrap();
        assert!(!exported.has_local_only_assets);
        assert_eq!(exported.remote_asset_count, 2);

        let receiver_cover = tmp.path().join("receiver").join("cover.jpg");
        let receiver_hero = tmp.path().join("receiver").join("hero.jpg");
        fs::create_dir_all(receiver_cover.parent().unwrap()).unwrap();
        fs::write(&receiver_cover, b"receiver-cover").unwrap();
        fs::write(&receiver_hero, b"receiver-hero").unwrap();

        let imported = import_design_share_code_with_metadata(
            &exported.code,
            tmp.path(),
            Some("steam:220"),
            |_gk, _title, _store| {
                Some(GameRichMetadata {
                    game_key: "steam:220".to_owned(),
                    title: "Half-Life 2".to_owned(),
                    description: None,
                    developer: None,
                    publisher: None,
                    franchise: None,
                    canonical_id: None,
                    release_year: None,
                    genres: Vec::new(),
                    cover_path: Some(receiver_cover.clone()),
                    cover_aspect: None,
                    cover_width: None,
                    cover_height: None,
                    hero_path: Some(receiver_hero.clone()),
                    logo_path: None,
                    icon_path: None,
                    gallery_assets: Vec::new(),
                    source: "test".to_owned(),
                    match_confidence: Some(1.0),
                    user_locked: false,
                    schema_version: 2,
                    updated_at: Utc::now(),
                })
            },
        )
        .unwrap();

        assert!(imported.missing_slots.is_empty());
        assert_eq!(imported.downloaded_asset_count, 2);
        assert_eq!(imported.design.cover_image_path.as_ref(), Some(&receiver_cover));
        assert_eq!(imported.design.hero_image_path.as_ref(), Some(&receiver_hero));
    }
}
