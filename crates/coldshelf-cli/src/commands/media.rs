use super::{HolderArg, StlModeArg, StlTemplateArg, StoreArg, TemplateArg, UsbConnectorArg};
use coldshelf_core::{
    default_print_output_dir, export_case_stl, fetch_game_artwork, format_stl_filename,
    generate_case_pdf, media_holder_spec, models_3d_output_dir, preset_palette, BoxArtDesign,
    BoxArtTemplate, ColdShelfError, FrontCoverStyle, ImageSlotTransform, MediaHolderKind,
    PaletteMode, PrintCaseRequest, SpineAlignment, StlExportMode, StoreKind, UsbConnectorKind,
    UsbCradleSpec,
};
use std::path::PathBuf;

pub struct PrintCaseArgs {
    pub template: TemplateArg,
    pub title: String,
    pub store: StoreArg,
    pub app_id: Option<String>,
    pub version_tag: String,
    pub archive_id: Option<String>,
    pub volume: u32,
    pub total_volumes: u32,
    pub cover: Option<PathBuf>,
    pub fetch_art: bool,
    pub output: PathBuf,
}

pub struct ExportStlArgs {
    pub template: StlTemplateArg,
    pub holder: HolderArg,
    pub mode: StlModeArg,
    pub usb_connector: UsbConnectorArg,
    pub usb_dims: Option<String>,
    pub micro_sd_backup_slot: bool,
    pub catalog: String,
    pub output: Option<PathBuf>,
    pub json: bool,
}

fn parse_usb_dims(raw: &str, connector: UsbConnectorKind) -> coldshelf_core::Result<UsbCradleSpec> {
    let parts: Vec<&str> = raw
        .trim()
        .split(['x', 'X'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() != 3 {
        return Err(ColdShelfError::InvalidPath(format!(
            "Invalid --usb-dims '{raw}'. Expected <WxTxL> in mm, e.g. 18x8x45."
        )));
    }
    let parse_dim = |s: &str, axis: &str| -> coldshelf_core::Result<f32> {
        let v: f32 = s.parse().map_err(|_| {
            ColdShelfError::InvalidPath(format!("Invalid USB {axis} dimension '{s}' in '{raw}'."))
        })?;
        if !v.is_finite() || v <= 0.0 {
            return Err(ColdShelfError::InvalidPath(format!(
                "USB {axis} dimension must be positive, got '{s}'."
            )));
        }
        Ok(v)
    };
    let w = parse_dim(parts[0], "width")?;
    let t = parse_dim(parts[1], "thickness")?;
    let l = parse_dim(parts[2], "length")?;
    Ok(UsbCradleSpec {
        connector,
        body_width_mm: w,
        body_thickness_mm: t,
        body_length_mm: l,
    }
    .clamped())
}

pub fn handle_print_case(args: PrintCaseArgs) -> coldshelf_core::Result<()> {
    let store_kind: StoreKind = args.store.into();
    let mut cover_path = args.cover;
    if cover_path.is_none() && args.fetch_art {
        let cache_root = std::env::temp_dir().join("coldshelf_art_cache");
        let bundle = fetch_game_artwork(
            &args.title,
            store_kind,
            args.app_id.as_deref().unwrap_or(""),
            &cache_root,
        )?;
        cover_path = bundle.cover_path;
    }
    let res = generate_case_pdf(&PrintCaseRequest {
        template: args.template.into(),
        title: args.title,
        store: format!("{store_kind:?}").to_lowercase(),
        build_version: args.version_tag,
        archive_id: args.archive_id,
        volume_index: args.volume,
        total_volumes: args.total_volumes,
        cover_image_path: cover_path,
        output_pdf_path: args.output,
    })?;
    println!(
        "PDF OK ({}x{} mm, {} bytes, cover={}): {}",
        res.page_width_mm,
        res.page_height_mm,
        res.bytes_written,
        res.embedded_cover_image,
        res.output_pdf_path.display()
    );
    Ok(())
}

pub fn handle_export_stl(args: ExportStlArgs) -> coldshelf_core::Result<()> {
    let template: BoxArtTemplate = args.template.into();
    let holder: MediaHolderKind = args.holder.into();
    let mode: StlExportMode = args.mode.into();
    let connector: UsbConnectorKind = args.usb_connector.into();

    let usb_cradle = match args.usb_dims.as_deref() {
        Some(raw) => parse_usb_dims(raw, connector)?,
        None => {
            let mh = media_holder_spec();
            UsbCradleSpec {
                connector,
                body_width_mm: mh.usb_default_width_mm,
                body_thickness_mm: mh.usb_default_thickness_mm,
                body_length_mm: mh.usb_default_length_mm,
            }
        }
    };

    let out_path = match args.output {
        Some(p) => p,
        None => models_3d_output_dir(&default_print_output_dir()).join(format_stl_filename(
            &args.catalog,
            template,
            mode,
            holder,
            &usb_cradle,
        )),
    };

    let design = BoxArtDesign {
        schema_version: 2,
        design_id: None,
        game_key: "cli:stl".to_owned(),
        template,
        palette_mode: PaletteMode::TactileObsidian,
        palette: preset_palette(PaletteMode::TactileObsidian, None),
        front_style: FrontCoverStyle::FullBleed,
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
        show_hero_strip: false,
        show_description: false,
        show_specs_table: false,
        show_qr_code: false,
        show_bleed_and_crop_marks: false,
        show_fold_guides: false,
        show_calibration_ruler: false,
        title: "ColdShelf 3D Hardware Case".to_owned(),
        subtitle: None,
        store: StoreKind::Manual,
        catalog_number: args.catalog,
        developer: None,
        publisher: None,
        release_year: None,
        genres: Vec::new(),
        description: None,
        build_version: "1.0".to_owned(),
        archive_id: None,
        media_label: None,
        volume_index: 1,
        total_volumes: 1,
        original_size_bytes: 0,
        compressed_size_bytes: 0,
        qr_payload: "coldshelf://stl".to_owned(),
        cover_transform: ImageSlotTransform::default(),
        hero_transform: ImageSlotTransform::default(),
        logo_transform: ImageSlotTransform::default(),
        show_logo: false,
        back_bg_image_path: None,
        back_bg_transform: ImageSlotTransform::default(),
        screenshot_paths: Vec::new(),
        screenshot_transforms: Vec::new(),
        show_screenshots: false,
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
        media_holder: holder,
        usb_cradle,
        micro_sd_backup_slot: args.micro_sd_backup_slot,
        cardstock_thickness_mm: 0.45,
    };

    let res = export_case_stl(&design, mode, &out_path)?;
    if args.json {
        println!("{}", serde_json::to_string_pretty(&res)?);
    } else {
        println!(
            "STL OK ({:.1} x {:.1} x {:.1} mm, min_z={:.1} mm, {} triangles, {} bytes): {}",
            res.bbox_width_mm,
            res.bbox_depth_mm,
            res.bbox_height_mm,
            res.min_z_mm,
            res.triangle_count,
            res.bytes_written,
            res.output_stl_path.display()
        );
        if res.output_stl_paths.len() > 1 {
            for part in res.output_stl_paths.iter().skip(1) {
                println!("STL part: {}", part.display());
            }
            if let Some(depth) = res.outer_depth_mm {
                println!("Closed case depth: {depth:.1} mm");
            }
            println!("Assemble the modular holder into the case receiver; test fit before use.");
        }
    }
    Ok(())
}
