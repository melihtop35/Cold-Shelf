use coldshelf_core::themes::{
    extract_verified_theme_package, generate_theme_signing_keypair, inspect_theme_package_bytes,
    load_verified_installed_theme_runtime, load_verified_sandbox_component_html,
    pack_theme_directory, TrustedThemeKey,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn generate_orbital_chart_png(out_path: &std::path::Path) {
    let width = 1280u32;
    let height = 720u32;
    let mut img = image::RgbaImage::new(width, height);

    let cx = width as f32 * 0.72;
    let cy = height as f32 * 0.36;

    for y in 0..height {
        for x in 0..width {
            let nx = x as f32 / width as f32;
            let ny = y as f32 / height as f32;

            // Deep cosmic indigo-obsidian backdrop
            let mut r = 6.0 + ny * 10.0;
            let mut g = 4.0 + (1.0 - ny) * 8.0;
            let mut b = 18.0 + (1.0 - nx) * 20.0;

            // Violet nebula bloom (top-right)
            let dx1 = (nx - 0.74) * 1.3;
            let dy1 = ny - 0.28;
            let g1 = (-((dx1 * dx1) + (dy1 * dy1)) * 5.2).exp();
            r += g1 * 96.0;
            g += g1 * 28.0;
            b += g1 * 145.0;

            // Solar gold/peach warm core bloom
            let dx2 = (nx - 0.72) * 1.6;
            let dy2 = ny - 0.36;
            let g2 = (-((dx2 * dx2) + (dy2 * dy2)) * 22.0).exp();
            r += g2 * 165.0;
            g += g2 * 96.0;
            b += g2 * 34.0;

            // Cyan orbital rim bloom (bottom-left)
            let dx3 = (nx - 0.20) * 1.4;
            let dy3 = ny - 0.78;
            let g3 = (-((dx3 * dx3) + (dy3 * dy3)) * 5.8).exp();
            r += g3 * 16.0;
            g += g3 * 88.0;
            b += g3 * 124.0;

            // Concentric orbital rings & telemetry crosshairs
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let angle = dy.atan2(dx);

            for &(ring_r, thick, dashed, cr, cg, cb) in &[
                (145.0f32, 1.4f32, false, 255.0, 170.0, 0.0),
                (235.0f32, 1.2f32, true, 199.0, 125.0, 255.0),
                (340.0f32, 1.5f32, false, 72.0, 202.0, 228.0),
                (470.0f32, 1.1f32, true, 255.0, 123.0, 84.0),
                (620.0f32, 1.0f32, false, 199.0, 125.0, 255.0),
            ] {
                let d = (dist - ring_r).abs();
                if d < thick {
                    let dash_ok = !dashed || ((angle * 18.0).sin() > 0.0);
                    if dash_ok {
                        let a = (1.0 - d / thick) * 0.42;
                        r += cr * a;
                        g += cg * a;
                        b += cb * a;
                    }
                }
            }

            // Fine crosshairs centered on orbital origin
            if (dx.abs() < 0.8 || dy.abs() < 0.8) && dist < 520.0 {
                r += 24.0;
                g += 46.0;
                b += 64.0;
            }

            // Deterministic crisp starfield
            let h = x
                .wrapping_mul(374_761_393)
                .wrapping_add(y.wrapping_mul(668_265_263));
            let h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
            let h = h ^ (h >> 16);
            if h % 1850 == 0 {
                let bright = 140.0 + ((h % 115) as f32);
                r = r.max(bright);
                g = g.max(bright * 0.96);
                b = b.max(bright);
            } else if h % 5200 == 1 {
                // Warm gold/cyan beacon star
                r += 160.0;
                g += 120.0;
                b += 70.0;
            }

            img.put_pixel(
                x,
                y,
                image::Rgba([
                    r.clamp(0.0, 255.0) as u8,
                    g.clamp(0.0, 255.0) as u8,
                    b.clamp(0.0, 255.0) as u8,
                    255,
                ]),
            );
        }
    }

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    img.save(out_path).unwrap();
}

#[test]
#[ignore = "Regenerates examples/themes/stardeck-2401 binary assets, signed .cstheme package, and dev preview JSON"]
fn build_stardeck_showcase_package_and_preview() {
    let root = repo_root();
    let src_dir = root.join("examples").join("themes").join("stardeck-2401");

    // 1. Dual TrueType fonts from embedded open-source DejaVu crate (zero downloads)
    let display_font = src_dir.join("assets").join("fonts").join("orbital-display.ttf");
    let mono_font = src_dir.join("assets").join("fonts").join("orbital-mono.ttf");
    fs::create_dir_all(display_font.parent().unwrap()).unwrap();
    fs::write(&display_font, dejavu::sans::bold()).unwrap();
    fs::write(&mono_font, dejavu::sans_mono::regular()).unwrap();

    // 2. Procedural 1280x720 deep-space orbital chart PNG backdrop
    let bg_path = src_dir.join("assets").join("images").join("orbital-chart.png");
    generate_orbital_chart_png(&bg_path);

    // 3. Sign & pack with disposable key in temp memory (never commits private key!)
    let kp = generate_theme_signing_keypair().unwrap();
    let pkg_path = root.join("examples").join("themes").join("stardeck-2401.cstheme");
    let report =
        pack_theme_directory(&src_dir, &pkg_path, Some(&kp.pkcs8_private_key_b64)).unwrap();
    println!(
        "PACKED_SHOWCASE={}",
        serde_json::to_string_pretty(&report).unwrap()
    );

    // 4. Verify & load runtime payload to emit dev-only preview snapshot
    let bytes = fs::read(&pkg_path).unwrap();
    let trusted = vec![TrustedThemeKey {
        key_id: kp.key_id.clone(),
        label: "Stardeck Showcase Key".to_owned(),
        public_key: kp.public_key_b64.clone(),
    }];
    let parsed = inspect_theme_package_bytes(&bytes, "stardeck-2401.cstheme", &[], &trusted).unwrap();
    assert_eq!(parsed.preview.trust_state, coldshelf_core::themes::ThemeTrustState::SignedTrusted);

    let tmp = tempfile::tempdir().unwrap();
    extract_verified_theme_package(&parsed, tmp.path()).unwrap();
    let mut runtime =
        load_verified_installed_theme_runtime(&parsed.preview.theme.id, tmp.path()).unwrap();

    // Replace absolute disk paths with data: URIs strictly for dev-only browser preview JSON
    let mut data_map = BTreeMap::new();
    for (rel, disk_path) in &runtime.asset_file_paths {
        let raw = fs::read(disk_path).unwrap();
        let mime = if rel.ends_with(".ttf") {
            "font/ttf"
        } else if rel.ends_with(".png") {
            "image/png"
        } else if rel.ends_with(".svg") {
            "image/svg+xml"
        } else {
            "application/octet-stream"
        };
        let uri = format!("data:{mime};base64,{}", coldshelf_core::encode_base64(&raw));
        data_map.insert(rel.clone(), uri);
    }
    runtime.asset_file_paths = data_map.clone();
    for face in &mut runtime.font_faces {
        if let Some(uri) = data_map.get(&face.asset_path) {
            face.file_path = uri.clone();
        }
    }
    if let Some(bg) = runtime.background.as_mut() {
        if let Some(uri) = data_map.get(&bg.asset_path) {
            bg.file_path = uri.clone();
        }
    }

    let preview_bundle = serde_json::json!({
        "theme": parsed.preview.theme,
        "runtime": runtime,
        "trustedKey": trusted[0],
        "report": report,
    });
    let out_json = root.join("src").join("test").join("stardeckPreviewPayload.json");
    fs::write(&out_json, serde_json::to_string(&preview_bundle).unwrap()).unwrap();
}

#[test]
fn stardeck_showcase_package_verifies_and_serves_sandbox_widgets() {
    let root = repo_root();
    let pkg_path = root.join("examples").join("themes").join("stardeck-2401.cstheme");
    if !pkg_path.is_file() {
        return;
    }
    let bytes = fs::read(&pkg_path).unwrap();
    let parsed = inspect_theme_package_bytes(&bytes, "stardeck-2401.cstheme", &[], &[]).unwrap();
    assert_eq!(parsed.preview.theme.name, "Stardeck 2401");
    assert_eq!(parsed.preview.assets.len(), 5);
    assert_eq!(parsed.preview.components.len(), 3);
    assert!(parsed.preview.css_rule_count >= 25);
    assert!(parsed.preview.css_keyframe_count >= 2);
    assert!(
        parsed.preview.css_warnings.is_empty(),
        "unexpected CSS warnings: {:?}",
        parsed.preview.css_warnings
    );

    let tmp = tempfile::tempdir().unwrap();
    extract_verified_theme_package(&parsed, tmp.path()).unwrap();
    let tid = &parsed.preview.theme.id;
    let runtime = load_verified_installed_theme_runtime(tid, tmp.path()).unwrap();
    assert!(runtime.background.is_some());
    assert_eq!(runtime.font_faces.len(), 2);
    assert!(runtime.sanitized_css.contains("Orbital Display"));
    assert!(runtime.sanitized_css.contains("Orbital Mono"));
    assert!(runtime.sanitized_css.contains("--sd-gold"));
    assert!(runtime.sanitized_css.contains("data-cs-part"));

    let bridge_html = load_verified_sandbox_component_html(tid, "orbital-bridge", tmp.path()).unwrap();
    assert!(bridge_html.contains("ColdShelfSDK"));
    assert!(bridge_html.contains("STARDECK 2401"));
    assert!(bridge_html.contains("OPAQUE ORIGIN"));
    assert!(!bridge_html.contains("/sdk-bridge.js"));

    let hud_html = load_verified_sandbox_component_html(tid, "stardeck-console", tmp.path()).unwrap();
    assert!(hud_html.contains("ColdShelfSDK"));
    assert!(hud_html.contains("STARDECK 2401 HUD"));
}
