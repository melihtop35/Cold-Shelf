use super::*;

/// Flat pattern for a book-style sleeve. All dimensions are millimetres.
pub(super) fn build(design: &BoxArtDesign, options: &SceneBuildOptions) -> BoxArtScene {
    let specs = default_physical_specs_catalog();
    let flags = SlotFlags::from_design(design, options);
    let mh = &specs.media_holder;
    let thickness = design.cardstock_thickness_mm;
    let media_depth = match design.media_holder {
        MediaHolderKind::OpticalDisc => mh.disc_thickness_mm,
        MediaHolderKind::MicroSd => mh.micro_sd_card_t_mm,
        MediaHolderKind::FullSd => mh.full_sd_card_t_mm,
        MediaHolderKind::ModularUsb => design.usb_cradle.clamped().body_thickness_mm,
    };
    let panel_w = if design.media_holder == MediaHolderKind::OpticalDisc {
        126.0
    } else {
        100.0
    };
    let panel_h = if design.media_holder == MediaHolderKind::OpticalDisc {
        126.0
    } else {
        112.0
    };
    let spine = media_depth + 2.0 * thickness + 1.0;
    let flap_spine = spine - thickness;
    let flap = 12.0;
    let tab = 8.0;
    let tab_h = 32.0;
    let total_w = panel_w * 2.0 + spine + flap_spine + tab;
    let total_h = panel_h + (flap_spine + flap) * 2.0;
    let x = (297.0 - total_w) * 0.5;
    let y = (210.0 - total_h) * 0.5;
    let body_y = y + flap_spine + flap;
    let spine_x = x + panel_w;
    let front_x = spine_x + spine;
    let return_x = front_x + panel_w;
    let tab_x = return_x + flap_spine;
    let tab_y = body_y + (panel_h - tab_h) * 0.5;

    let mut primitives = Vec::new();
    let mut interactive_slots = Vec::new();
    if options.include_print_marks {
        push_fill_rect(
            &mut primitives,
            SceneRect {
                x: 0.0,
                y: 0.0,
                w: 297.0,
                h: 210.0,
            },
            "#FCFCFA",
            1.0,
        );
    }
    let back = SceneRect {
        x,
        y: body_y,
        w: panel_w,
        h: panel_h,
    };
    let front = SceneRect {
        x: front_x,
        y: body_y,
        w: panel_w,
        h: panel_h,
    };
    let spine_rect = SceneRect {
        x: spine_x,
        y: body_y,
        w: spine,
        h: panel_h,
    };
    let panels = vec![
        ScenePanelRegion {
            id: "back".to_owned(),
            kind: ScenePanelKind::Back,
            rect: back,
        },
        ScenePanelRegion {
            id: "front".to_owned(),
            kind: ScenePanelKind::Front,
            rect: front,
        },
        ScenePanelRegion {
            id: "spine".to_owned(),
            kind: ScenePanelKind::Spine,
            rect: spine_rect,
        },
        ScenePanelRegion {
            id: "tray".to_owned(),
            kind: ScenePanelKind::Tray,
            rect: back,
        },
    ];
    emit_back_panel(
        &mut primitives,
        &mut interactive_slots,
        design,
        &flags,
        back,
        "book-back",
    );
    push_fill_rect(
        &mut primitives,
        spine_rect,
        &design.palette.surface_alt,
        1.0,
    );
    emit_front_panel(
        &mut primitives,
        &mut interactive_slots,
        design,
        &flags,
        front,
        "book-front",
    );

    if options.include_print_marks {
        let edge = "#323844";
        let fold = "#C46A00";
        push_text(
            &mut primitives,
            10.0,
            7.0,
            "1. KES / CUT    2. KAT YERLERINI IZLE / SCORE".to_owned(),
            SceneFontRole::Mono,
            1.8,
            edge,
            SceneTextAlign::Left,
        );
        push_text(
            &mut primitives,
            10.0,
            10.0,
            "3. KULAKLARI VE KAPAGI KATLA / FOLD    4. DILI YARIGA SOK / TUCK".to_owned(),
            SceneFontRole::Mono,
            1.8,
            edge,
            SceneTextAlign::Left,
        );
        let line = |p: &mut Vec<ScenePrimitive>, a: (f32, f32), b: (f32, f32), dashed: bool| {
            push_line(p, a, b, if dashed { fold } else { edge }, 0.25, 1.0, dashed);
        };
        let lower = body_y + panel_h;
        // One continuous cut outline around both panels, flaps and the closure.
        let outline = [
            ((x, body_y), (x, y)),
            ((x, y), (x + panel_w, y)),
            ((x + panel_w, y), (x + panel_w, body_y)),
            ((x + panel_w, body_y), (return_x, body_y)),
            ((return_x, body_y), (return_x, tab_y)),
            ((return_x, tab_y), (tab_x, tab_y)),
            ((tab_x, tab_y), (tab_x + tab, tab_y + 2.0)),
            (
                (tab_x + tab, tab_y + 2.0),
                (tab_x + tab, tab_y + tab_h - 2.0),
            ),
            ((tab_x + tab, tab_y + tab_h - 2.0), (tab_x, tab_y + tab_h)),
            ((tab_x, tab_y + tab_h), (return_x, tab_y + tab_h)),
            ((return_x, tab_y + tab_h), (return_x, lower)),
            ((return_x, lower), (x + panel_w, lower)),
            ((x + panel_w, lower), (x + panel_w, y + total_h)),
            ((x + panel_w, y + total_h), (x, y + total_h)),
            ((x, y + total_h), (x, lower)),
            ((x, lower), (x, body_y)),
        ];
        for (a, b) in outline {
            line(&mut primitives, a, b, false);
        }
        for fx in [spine_x, front_x] {
            line(&mut primitives, (fx, body_y), (fx, lower), true);
        }
        for fx in [return_x, tab_x] {
            line(&mut primitives, (fx, tab_y), (fx, tab_y + tab_h), true);
        }
        for fy in [body_y - flap_spine, body_y, lower, lower + flap_spine] {
            line(&mut primitives, (x, fy), (x + panel_w, fy), true);
        }
        // The narrow slit is a cut, not a fold.
        line(
            &mut primitives,
            (x + 5.0, tab_y + 1.0),
            (x + 5.0, tab_y + tab_h - 1.0),
            false,
        );
        if design.media_holder != MediaHolderKind::OpticalDisc {
            let media_width = match design.media_holder {
                MediaHolderKind::MicroSd if design.micro_sd_backup_slot => {
                    mh.micro_sd_card_w_mm + 2.0 * mh.papercraft_micro_sd_dual_offset_mm
                }
                MediaHolderKind::MicroSd => mh.micro_sd_card_w_mm,
                MediaHolderKind::FullSd => mh.full_sd_card_w_mm,
                MediaHolderKind::ModularUsb => design.usb_cradle.clamped().body_width_mm,
                MediaHolderKind::OpticalDisc => unreachable!(),
            };
            let span = media_width + 1.0;
            let side = media_depth + thickness;
            let length = span + side * 2.0 + 12.0;
            let band_y = body_y - 10.0;
            push_stroke_rect(
                &mut primitives,
                SceneRect {
                    x: front_x,
                    y: band_y,
                    w: length,
                    h: 8.0,
                },
                edge,
                0.25,
                1.0,
            );
            for offset in [6.0, 6.0 + side, 6.0 + side + span, 6.0 + side * 2.0 + span] {
                line(
                    &mut primitives,
                    (front_x + offset, band_y),
                    (front_x + offset, band_y + 8.0),
                    true,
                );
            }
            push_text(
                &mut primitives,
                front_x + length * 0.5,
                band_y + 5.0,
                "MEDIA BAND / MEDYA BANDI".to_owned(),
                SceneFontRole::Mono,
                1.4,
                edge,
                SceneTextAlign::Center,
            );
        }
        if design.show_calibration_ruler {
            let cal = &specs.calibration_ruler;
            primitives.push(ScenePrimitive::CalibrationRuler {
                x: cal.x_mm,
                y: 210.0 - cal.bottom_offset_mm,
                length_mm: cal.length_mm,
                color: edge.to_owned(),
                label: "mm · 100%".to_owned(),
                major_tick_mm: cal.major_tick_mm,
                minor_tick_mm: cal.minor_tick_mm,
                label_offset_mm: cal.label_offset_below_line_mm,
            });
        }
        push_text(
            &mut primitives,
            285.0,
            205.0,
            "ColdShelf • meganss.com.tr".to_owned(),
            SceneFontRole::Mono,
            1.8,
            "#64748B",
            SceneTextAlign::Right,
        );
    }

    BoxArtScene {
        template: design.template,
        width_mm: 297.0,
        height_mm: 210.0,
        bleed_mm: 0.0,
        include_print_marks: options.include_print_marks,
        panels,
        interactive_slots,
        primitives,
    }
}
