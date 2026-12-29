use super::*;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;

fn tokens() -> ThemeTokens {
    ThemeTokens {
        accent: "#f59e0b".to_owned(),
        surface_base: "#090a0d".to_owned(),
        surface_panel: "#111318".to_owned(),
        surface_plate: "#181b22".to_owned(),
        text_primary: "#fafafa".to_owned(),
        text_muted: "#a1a1aa".to_owned(),
        focus_ring: "#f59e0b".to_owned(),
        console_focus: "#fbbf24".to_owned(),
    }
}

fn custom(id: &str, name: &str) -> CustomTheme {
    CustomTheme {
        id: id.to_owned(),
        name: name.to_owned(),
        author: None,
        tokens: tokens(),
        package: None,
    }
}

fn sample_image_asset(path: &str) -> ThemeAssetEntry {
    ThemeAssetEntry {
        path: path.to_owned(),
        kind: ThemeAssetKind::Image,
        mime: "image/png".to_owned(),
        size_bytes: 68,
        sha256: "0".repeat(64),
    }
}

#[test]
fn export_then_parse_round_trips_with_integrity() {
    let json = export_theme_file("Night Owl", Some("Melih"), &tokens()).unwrap();
    let preview = parse_theme_file(json.as_bytes(), &[]).unwrap();
    assert_eq!(preview.theme.id, "custom-night-owl");
    assert_eq!(preview.theme.author.as_deref(), Some("Melih"));
    assert!(preview.theme.package.is_none());
    assert!(!preview.replaces_existing);
    assert!(preview.contrast.text_on_surface >= MIN_TEXT_CONTRAST);
}

#[test]
fn tampered_payload_fails_integrity() {
    let json = export_theme_file("Night Owl", None, &tokens()).unwrap();
    let tampered = json.replace("#f59e0b", "#f59e0c");
    let err = parse_theme_file(tampered.as_bytes(), &[]).unwrap_err();
    assert!(err.contains("integrity"), "{err}");
}

#[test]
fn rejects_unknown_fields_assets_and_code() {
    let json = export_theme_file("Night Owl", None, &tokens()).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value["tokens"]["backgroundImage"] = "https://example.com/a.png".into();
    let err = parse_theme_file(value.to_string().as_bytes(), &[]).unwrap_err();
    assert!(err.contains("format"), "{err}");

    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value["script"] = "alert(1)".into();
    assert!(parse_theme_file(value.to_string().as_bytes(), &[]).is_err());
}

#[test]
fn rejects_oversized_wrong_version_and_wrong_format() {
    let big = vec![b' '; MAX_THEME_FILE_BYTES + 1];
    assert!(parse_theme_file(&big, &[]).unwrap_err().contains("limit"));

    let json = export_theme_file("Night Owl", None, &tokens()).unwrap();
    let v2 = json.replace("\"formatVersion\": 1", "\"formatVersion\": 2");
    assert!(parse_theme_file(v2.as_bytes(), &[]).unwrap_err().contains("version"));

    let other = json.replace("coldshelf-theme", "playnite-theme");
    assert!(parse_theme_file(other.as_bytes(), &[]).unwrap_err().contains("not a ColdShelf"));

    assert!(parse_theme_file(b"\xff\xfe", &[]).unwrap_err().contains("UTF-8"));
}

#[test]
fn rejects_invalid_colors_low_contrast_and_light_surfaces() {
    let mut bad = tokens();
    bad.accent = "orange".to_owned();
    assert!(validate_theme_tokens(&bad).unwrap_err().contains("#RRGGBB"));

    let mut bad = tokens();
    bad.accent = "#fff".to_owned();
    assert!(validate_theme_tokens(&bad).is_err());

    let mut bad = tokens();
    bad.text_muted = "#3f3f46".to_owned();
    assert!(validate_theme_tokens(&bad).unwrap_err().contains("textMuted"));

    let mut bad = tokens();
    bad.focus_ring = "#1f2937".to_owned();
    assert!(validate_theme_tokens(&bad).unwrap_err().contains("focusRing"));

    let mut bad = tokens();
    bad.surface_panel = "#f4f4f5".to_owned();
    assert!(validate_theme_tokens(&bad).unwrap_err().contains("dark-only"));
}

#[test]
fn contrast_ratio_matches_wcag_reference_values() {
    assert!((contrast_ratio([0, 0, 0], [255, 255, 255]) - 21.0).abs() < 0.01);
    assert!((contrast_ratio([119, 119, 119], [255, 255, 255]) - 4.48).abs() < 0.01);
}

#[test]
fn rejects_bad_names_and_control_characters() {
    assert!(export_theme_file("", None, &tokens()).is_err());
    assert!(export_theme_file(" padded", None, &tokens()).is_err());
    assert!(export_theme_file("bad\u{7}name", None, &tokens()).is_err());
    assert!(export_theme_file(&"x".repeat(MAX_THEME_NAME_LEN + 1), None, &tokens()).is_err());
}

#[test]
fn assigns_unique_ids_and_detects_replacement() {
    let existing = vec![custom("custom-night-owl", "Night Owl")];
    assert_eq!(
        assign_custom_theme_id("Night Owl", &existing),
        ("custom-night-owl".to_owned(), true)
    );
    assert_eq!(
        assign_custom_theme_id("Night  owl!", &existing),
        ("custom-night-owl-2".to_owned(), false)
    );
    assert_eq!(assign_custom_theme_id("???", &[]).0, "custom-theme");
    assert_eq!(assign_custom_theme_id("Çay Ocağı", &[]).0, "custom-ay-oca");
}

#[test]
fn import_respects_custom_theme_limit() {
    let existing: Vec<_> = (0..MAX_CUSTOM_THEMES)
        .map(|i| custom(&format!("custom-t{i}"), &format!("T{i}")))
        .collect();
    let json = export_theme_file("Brand New", None, &tokens()).unwrap();
    assert!(parse_theme_file(json.as_bytes(), &existing).unwrap_err().contains("At most"));
    let json = export_theme_file("T3", None, &tokens()).unwrap();
    assert!(parse_theme_file(json.as_bytes(), &existing).unwrap().replaces_existing);
}

#[test]
fn validate_appearance_requires_existing_selection_and_unique_ids() {
    let mut settings = AppearanceSettings::default();
    assert!(validate_appearance_settings(&settings).is_ok());

    settings.desktop.theme_id = "custom-missing".to_owned();
    assert!(validate_appearance_settings(&settings).unwrap_err().contains("does not exist"));

    settings.custom_themes = vec![custom("custom-missing", "A"), custom("custom-missing", "B")];
    assert!(validate_appearance_settings(&settings).unwrap_err().contains("Duplicate"));

    settings.custom_themes.pop();
    assert!(validate_appearance_settings(&settings).is_ok());

    settings.custom_themes.push(custom("midnight", "Shadow"));
    assert!(validate_appearance_settings(&settings).unwrap_err().contains("custom-"));
}

#[test]
fn sanitize_drops_invalid_themes_keys_and_falls_back_to_default() {
    let mut broken = custom("custom-broken", "Broken");
    broken.tokens.text_primary = "#111111".to_owned();
    let kp = generate_theme_signing_keypair().unwrap();
    let settings = AppearanceSettings {
        desktop: ThemeSelection {
            theme_id: "custom-broken".to_owned(),
            ..ThemeSelection::default()
        },
        console_follows_desktop: false,
        console: ThemeSelection {
            theme_id: "custom-ok".to_owned(),
            ..ThemeSelection::default()
        },
        custom_themes: vec![broken, custom("custom-ok", "Ok"), custom("custom-ok", "Dup")],
        code_themes_enabled: true,
        theme_safe_mode: false,
        trusted_theme_keys: vec![
            TrustedThemeKey {
                key_id: kp.key_id.clone(),
                label: "Good Publisher".to_owned(),
                public_key: kp.public_key_b64.clone(),
            },
            TrustedThemeKey {
                key_id: "deadbeefdeadbeef".to_owned(),
                label: "Bad Key".to_owned(),
                public_key: kp.public_key_b64,
            },
        ],
    };
    let clean = sanitize_appearance_settings(settings);
    assert_eq!(clean.custom_themes.len(), 1);
    assert_eq!(clean.trusted_theme_keys.len(), 1);
    assert_eq!(clean.desktop.theme_id, DEFAULT_THEME_ID);
    assert_eq!(clean.console.theme_id, "custom-ok");
    assert!(validate_appearance_settings(&clean).is_ok());
}

#[test]
fn lenient_deserialize_never_fails_outer_document() {
    #[derive(Deserialize)]
    struct Outer {
        #[serde(default, deserialize_with = "deserialize_appearance_lenient")]
        appearance: AppearanceSettings,
        keep: u32,
    }
    let outer: Outer =
        serde_json::from_str(r#"{"appearance":{"desktop":{"motion":"warp"}},"keep":7}"#).unwrap();
    assert_eq!(outer.keep, 7);
    assert_eq!(outer.appearance, AppearanceSettings::default());

    let outer: Outer = serde_json::from_str(
        r#"{"appearance":{"desktop":{"themeId":"midnight","density":"compact"}},"keep":1}"#,
    )
    .unwrap();
    assert_eq!(outer.appearance.desktop.theme_id, "midnight");
    assert_eq!(outer.appearance.desktop.density, ThemeDensity::Compact);
    assert!(!outer.appearance.code_themes_enabled);
    assert!(!outer.appearance.theme_safe_mode);
    assert!(outer.appearance.trusted_theme_keys.is_empty());
}

// ============================================================================
// Phase 2.30 — CSS Sanitizer, Asset Validator, Ed25519 Signing, SDK & Package
// ============================================================================

#[test]
fn css_sanitizer_scopes_selectors_clamps_zindex_and_prefixes_keyframes() {
    let mut assets = BTreeMap::new();
    assets.insert(
        "assets/images/noise.png".to_owned(),
        sample_image_asset("assets/images/noise.png"),
    );
    let perms = ThemePermissions {
        custom_css: true,
        custom_images: true,
        ..ThemePermissions::default()
    };
    let raw = r#"
        /* comment */
        :root { --glow: #38bdf8; }
        * { display: block !important; }
        @keyframes glow {
            from { opacity: 0.4; }
            to { opacity: 1; }
        }
        .game-poster-card {
            z-index: 9999;
            background-image: url("theme-asset://assets/images/noise.png");
            animation: glow 2s ease infinite;
        }
        @media (prefers-reduced-motion: no-preference) and (min-width: 800px) {
            body { letter-spacing: 0.01em; }
        }
    "#;
    let report = sanitize_and_scope_theme_css(raw, "custom-neon", &assets, &perms).unwrap();
    assert!(report.sanitized_css.contains(":root[data-theme=\"custom-neon\"][data-code-theme=\"active\"]"));
    assert!(!report.sanitized_css.contains("9999"));
    assert!(report.sanitized_css.contains("z-index: 25;"));
    assert!(!report.sanitized_css.contains("display: block !important"));
    assert!(report.sanitized_css.contains("cs-t-"));
    assert!(report.sanitized_css.contains(":root[data-motion=\"off\"]"));
    assert_eq!(report.asset_refs, vec!["assets/images/noise.png"]);
    assert_eq!(report.keyframe_count, 1);
    assert!(report.warnings.len() >= 2);
}

#[test]
fn css_sanitizer_blocks_remote_urls_imports_and_protected_selectors() {
    let assets = BTreeMap::new();
    let perms = ThemePermissions {
        custom_css: true,
        custom_images: true,
        ..ThemePermissions::default()
    };
    for bad in [
        "@import url(\"https://evil.test/x.css\");",
        ".card { background: url(\"https://evil.test/bg.png\"); }",
        ".card { background: url(\"theme-asset://assets/images/missing.png\"); }",
        ".card { width: expression(alert(1)); }",
        ".card { background: url(\"javascript:alert(1)\"); }",
        "</style><script>alert(1)</script>",
        "[role=\"alertdialog\"] { display: none; }",
        "[data-coldshelf-protected=\"true\"] { opacity: 0; }",
        "@font-face { font-family: X; src: url(\"theme-asset://a.woff2\"); }",
        "@media (bogus-probe: 1) { .a { color: red; } }",
    ] {
        assert!(
            sanitize_and_scope_theme_css(bad, "custom-x", &assets, &perms).is_err(),
            "expected CSS rejection for: {bad}"
        );
    }
}

#[test]
fn asset_validation_checks_magic_bytes_permissions_and_static_svg() {
    let png = crate::restore::decode_base64(
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAusB9WlP6jAAAAAASUVORK5CYII=",
    )
    .unwrap();
    let img_perm = ThemePermissions {
        custom_images: true,
        ..ThemePermissions::default()
    };
    assert_eq!(
        validate_asset_file("assets/images/bg.png", ThemeAssetKind::Image, &png, &img_perm).unwrap(),
        "image/png"
    );
    assert!(
        validate_asset_file("assets/images/bg.png", ThemeAssetKind::Image, b"fake", &img_perm)
            .is_err()
    );
    assert!(
        validate_asset_file(
            "assets/images/bg.png",
            ThemeAssetKind::Image,
            &png,
            &ThemePermissions::default()
        )
        .is_err()
    );
    assert!(validate_package_rel_path("../escape.png").is_err());

    let safe_svg = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6"/></svg>"#;
    assert_eq!(
        validate_asset_file("assets/icons/ok.svg", ThemeAssetKind::Icon, safe_svg, &img_perm).unwrap(),
        "image/svg+xml"
    );
    for evil_svg in [
        br#"<svg><script>alert(1)</script></svg>"#.as_slice(),
        br#"<svg onload="alert(1)"></svg>"#.as_slice(),
        br#"<!DOCTYPE svg [<!ENTITY xxe "boom">]><svg></svg>"#.as_slice(),
        br#"<svg><foreignObject><div>hi</div></foreignObject></svg>"#.as_slice(),
        br#"<svg><image href="https://evil.test/x.png"/></svg>"#.as_slice(),
    ] {
        assert!(validate_static_svg(evil_svg).is_err());
    }

    let font_perm = ThemePermissions {
        custom_fonts: true,
        ..ThemePermissions::default()
    };
    assert_eq!(
        validate_asset_file("assets/fonts/ui.woff2", ThemeAssetKind::Font, b"wOF2\x00\x01", &font_perm).unwrap(),
        "font/woff2"
    );
    let vid_perm = ThemePermissions {
        custom_video: true,
        ..ThemePermissions::default()
    };
    assert_eq!(
        validate_asset_file(
            "assets/media/loop.webm",
            ThemeAssetKind::Video,
            &[0x1A, 0x45, 0xDF, 0xA3, 0x9F],
            &vid_perm
        )
        .unwrap(),
        "video/webm"
    );
    assert_eq!(
        validate_asset_file(
            "assets/media/loop.mp4",
            ThemeAssetKind::Video,
            b"\x00\x00\x00\x18ftypmp42",
            &vid_perm
        )
        .unwrap(),
        "video/mp4"
    );
}

#[test]
fn sdk_declarative_and_iframe_validation_enforces_scopes_and_csp() {
    let perms = ThemePermissions {
        sandbox_components: true,
        custom_images: true,
        ..ThemePermissions::default()
    };
    let assets = BTreeMap::new();
    let decl = ThemeComponentDecl {
        id: "banner".to_owned(),
        name: "Banner".to_owned(),
        slot: ThemeComponentSlot::LibraryHeader,
        mode: ThemeComponentMode::Declarative,
        entry: "components/banner.json".to_owned(),
        height_px: 64,
        sha256: "0".repeat(64),
        data_scopes: vec![ThemeSdkDataScope::ThemeTokens],
    };
    let valid_json = br#"{"sdkVersion":1,"root":{"kind":"text","value":"Theme: {{theme.name}}"}}"#;
    assert!(validate_declarative_component(valid_json, &decl, &assets, &perms).is_ok());

    let out_of_scope = br#"{"sdkVersion":1,"root":{"kind":"text","value":"Games: {{library.totalGames}}"}}"#;
    assert!(validate_declarative_component(out_of_scope, &decl, &assets, &perms).is_err());

    let unknown_tok = br#"{"sdkVersion":1,"root":{"kind":"text","value":"{{secret.token}}"}}"#;
    assert!(validate_declarative_component(unknown_tok, &decl, &assets, &perms).is_err());

    let iframe_decl = ThemeComponentDecl {
        id: "widget".to_owned(),
        mode: ThemeComponentMode::SandboxIframe,
        entry: "components/widget.html".to_owned(),
        ..decl
    };
    assert!(validate_sandbox_iframe_component(b"<div>Hello</div>", &iframe_decl).is_ok());
    for bad_html in [
        b"<script>window.__TAURI__.core.invoke('x')</script>".as_slice(),
        b"<img src=\"https://evil.test/p.png\">".as_slice(),
        b"<iframe src=\"data:text/html,hi\"></iframe>".as_slice(),
        b"<script>alert(document.cookie)</script>".as_slice(),
        b"<script>window.top.location='x'</script>".as_slice(),
    ] {
        assert!(validate_sandbox_iframe_component(bad_html, &iframe_decl).is_err());
    }
}

#[test]
fn package_scaffold_sign_pack_verify_extract_load_and_tamper_roundtrip() {
    let tmp = tempfile::tempdir().unwrap();
    let src_dir = tmp.path().join("starter");
    scaffold_theme_package_dir(&src_dir, "Neon Vault", Some("Melih"), true).unwrap();

    let kp = generate_theme_signing_keypair().unwrap();
    let pkg_path = tmp.path().join("neon-vault.cstheme");
    let report = pack_theme_directory(&src_dir, &pkg_path, Some(&kp.pkcs8_private_key_b64)).unwrap();
    assert_eq!(report.trust_state, ThemeTrustState::SignedUntrustedKey);
    assert_eq!(report.signer_key_id.as_deref(), Some(kp.key_id.as_str()));
    assert_eq!(report.asset_count, 1);
    assert_eq!(report.component_count, 1);

    let pkg_bytes = fs::read(&pkg_path).unwrap();
    // Without trusted key -> SignedUntrustedKey
    let parsed_untrusted = inspect_theme_package_bytes(&pkg_bytes, "neon-vault.cstheme", &[], &[]).unwrap();
    assert_eq!(parsed_untrusted.preview.trust_state, ThemeTrustState::SignedUntrustedKey);

    // With trusted key -> SignedTrusted
    let trusted = vec![TrustedThemeKey {
        key_id: kp.key_id.clone(),
        label: "Melih".to_owned(),
        public_key: kp.public_key_b64.clone(),
    }];
    let parsed_trusted = inspect_theme_package_bytes(&pkg_bytes, "neon-vault.cstheme", &[], &trusted).unwrap();
    assert_eq!(parsed_trusted.preview.trust_state, ThemeTrustState::SignedTrusted);

    // Extract and load verified runtime
    let themes_root = tmp.path().join("installed");
    let installed_dir = extract_verified_theme_package(&parsed_trusted, &themes_root).unwrap();
    let runtime = load_verified_installed_theme_runtime(&parsed_trusted.preview.theme.id, &themes_root).unwrap();
    assert_eq!(runtime.components.len(), 1);
    assert!(runtime.sanitized_css.contains("[data-code-theme=\"active\"]"));

    // Tamper on disk -> runtime load rejects
    fs::write(installed_dir.join("style.css"), "body { color: red; }").unwrap();
    assert!(load_verified_installed_theme_runtime(&parsed_trusted.preview.theme.id, &themes_root).is_err());

    // Unsigned package -> UnsignedIntegrityOnly
    let unsigned_path = tmp.path().join("unsigned.cstheme");
    let unsigned_report = pack_theme_directory(&src_dir, &unsigned_path, None).unwrap();
    assert_eq!(unsigned_report.trust_state, ThemeTrustState::UnsignedIntegrityOnly);
    let unsigned_bytes = fs::read(&unsigned_path).unwrap();
    let parsed_unsigned = inspect_theme_package_bytes(&unsigned_bytes, "unsigned.cstheme", &[], &trusted).unwrap();
    assert_eq!(parsed_unsigned.preview.trust_state, ThemeTrustState::UnsignedIntegrityOnly);
}

#[test]
fn package_rejects_extra_undeclared_files_and_symlinks() {
    let mut tar_buf = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar_buf);
        let mut h = tar::Header::new_gnu();
        let data = b"{}";
        h.set_size(data.len() as u64);
        h.set_mode(0o644);
        h.set_cksum();
        builder.append_data(&mut h, "theme.json", &data[..]).unwrap();

        let mut sym = tar::Header::new_gnu();
        sym.set_entry_type(tar::EntryType::Symlink);
        sym.set_size(0);
        sym.set_link_name("/etc/passwd").unwrap();
        sym.set_cksum();
        builder.append_data(&mut sym, "assets/evil", std::io::empty()).unwrap();
        builder.finish().unwrap();
    }
    let compressed = zstd::encode_all(std::io::Cursor::new(&tar_buf), 1).unwrap();
    let mut pkg = Vec::new();
    pkg.extend_from_slice(THEME_PACKAGE_MAGIC);
    pkg.extend_from_slice(&compressed);
    let err = inspect_theme_package_bytes(&pkg, "evil.cstheme", &[], &[]).unwrap_err();
    assert!(err.contains("non-regular"), "{err}");

    // Oversized decompressed bomb rejection (small zero-filled tar > 32 MiB compresses tiny).
    let mut encoder = zstd::stream::write::Encoder::new(Vec::new(), 1).unwrap();
    let chunk = vec![0u8; 1024 * 1024];
    for _ in 0..34 {
        encoder.write_all(&chunk).unwrap();
    }
    let bomb_compressed = encoder.finish().unwrap();
    let mut bomb = Vec::new();
    bomb.extend_from_slice(THEME_PACKAGE_MAGIC);
    bomb.extend_from_slice(&bomb_compressed);
    let err = inspect_theme_package_bytes(&bomb, "bomb.cstheme", &[], &[]).unwrap_err();
    assert!(err.contains("decompressed limit"), "{err}");
}
