//! Validation for bundled theme assets (fonts, images, static SVGs, videos) and paths.

use super::types::{
    ThemeAssetEntry, ThemeAssetKind, ThemeBackgroundKind, ThemeBackgroundSpec, ThemeFontFaceDecl,
    ThemePermissions, MAX_PACKAGE_REL_PATH_LEN, MAX_THEME_FONT_BYTES, MAX_THEME_ICON_BYTES,
    MAX_THEME_IMAGE_BYTES, MAX_THEME_SVG_BYTES, MAX_THEME_VIDEO_BYTES,
};
use std::collections::BTreeMap;

/// Validates a safe POSIX relative path inside a `.cstheme` package.
pub fn validate_package_rel_path(path: &str) -> Result<String, String> {
    if path.is_empty() || path.len() > MAX_PACKAGE_REL_PATH_LEN {
        return Err(format!(
            "Package path must be between 1 and {MAX_PACKAGE_REL_PATH_LEN} characters."
        ));
    }
    if path.starts_with('/') || path.ends_with('/') || path.contains('\\') || path.contains('\0') {
        return Err(format!("Package path '{path}' is not a safe relative POSIX path."));
    }
    if path.chars().any(char::is_control) {
        return Err(format!("Package path '{path}' contains control characters."));
    }
    if !path
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'/' | b'-'))
    {
        return Err(format!(
            "Package path '{path}' may contain only lowercase ASCII letters, digits, '.', '_', '-', and '/'."
        ));
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(format!("Package path '{path}' contains an invalid segment."));
        }
    }
    Ok(path.to_owned())
}

fn extension_of(path: &str) -> &str {
    path.rsplit_once('.').map(|(_, ext)| ext).unwrap_or("")
}

/// Validates a static SVG icon, rejecting scripts, external URLs, handlers, animation, and XML entities.
pub fn validate_static_svg(bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() || bytes.len() > MAX_THEME_SVG_BYTES {
        return Err(format!(
            "SVG icon must be non-empty and at most {} KiB.",
            MAX_THEME_SVG_BYTES / 1024
        ));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "SVG icon is not valid UTF-8.".to_owned())?;
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    let lower = trimmed.to_ascii_lowercase();
    let starts_as_svg = lower.starts_with("<svg")
        || (lower.starts_with("<?xml") && lower.contains("<svg"));
    if !starts_as_svg || !lower.contains("</svg>") {
        return Err("SVG icon must contain a root <svg>...</svg> element.".to_owned());
    }

    // Permit only the standard W3C SVG/XLink namespace URIs before checking for external URLs.
    let lower_no_ns = lower
        .replace("xmlns=\"http://www.w3.org/2000/svg\"", "")
        .replace("xmlns='http://www.w3.org/2000/svg'", "")
        .replace("xmlns:xlink=\"http://www.w3.org/1999/xlink\"", "")
        .replace("xmlns:xlink='http://www.w3.org/1999/xlink'", "");

    const FORBIDDEN_SUBSTRINGS: &[&str] = &[
        "<script",
        "<!doctype",
        "<!entity",
        "<foreignobject",
        "<iframe",
        "<object",
        "<embed",
        "<link",
        "<meta",
        "<animate",
        "<set",
        "javascript:",
        "vbscript:",
        "data:text/html",
        "http://",
        "https://",
        "expression(",
        "xlink:href=\"//",
        "xlink:href='//",
        "href=\"//",
        "href='//",
    ];
    for needle in FORBIDDEN_SUBSTRINGS {
        if lower_no_ns.contains(needle) {
            return Err(format!("SVG icon contains forbidden construct '{needle}'."));
        }
    }
    // Check for inline event handlers like onclick=, onload=, onerror=.
    let bytes_l = lower.as_bytes();
    for i in 0..bytes_l.len().saturating_sub(4) {
        let prev_is_boundary = i == 0
            || matches!(
                bytes_l[i - 1],
                b' ' | b'\t' | b'\r' | b'\n' | b'/' | b'<'
            );
        if prev_is_boundary && bytes_l[i] == b'o' && bytes_l[i + 1] == b'n' {
            let mut j = i + 2;
            while j < bytes_l.len() && bytes_l[j].is_ascii_lowercase() {
                j += 1;
            }
            if j > i + 2 {
                let mut k = j;
                while k < bytes_l.len() && matches!(bytes_l[k], b' ' | b'\t' | b'\r' | b'\n') {
                    k += 1;
                }
                if k < bytes_l.len() && bytes_l[k] == b'=' {
                    let attr = &lower[i..j];
                    return Err(format!("SVG icon contains forbidden event handler '{attr}='."));
                }
            }
        }
    }
    // Reject protocol-relative url(//...) references.
    if lower.contains("url(//") || lower.contains("url(\"//") || lower.contains("url('//") {
        return Err("SVG icon contains forbidden external url() reference.".to_owned());
    }
    Ok(())
}

/// Validates a bundled asset's path prefix, declared permission, size cap, and magic bytes.
/// Returns the canonical MIME type.
pub fn validate_asset_file(
    rel_path: &str,
    kind: ThemeAssetKind,
    bytes: &[u8],
    permissions: &ThemePermissions,
) -> Result<String, String> {
    validate_package_rel_path(rel_path)?;
    if bytes.is_empty() {
        return Err(format!("Asset '{rel_path}' is empty."));
    }
    let ext = extension_of(rel_path);

    match kind {
        ThemeAssetKind::Font => {
            if !permissions.custom_fonts {
                return Err(format!(
                    "Asset '{rel_path}' requires permissions.customFonts = true."
                ));
            }
            if !rel_path.starts_with("assets/fonts/") {
                return Err(format!(
                    "Font asset '{rel_path}' must reside under 'assets/fonts/'."
                ));
            }
            if bytes.len() > MAX_THEME_FONT_BYTES {
                return Err(format!(
                    "Font asset '{rel_path}' exceeds {} MiB limit.",
                    MAX_THEME_FONT_BYTES / (1024 * 1024)
                ));
            }
            match ext {
                "woff2" if bytes.starts_with(b"wOF2") => Ok("font/woff2".to_owned()),
                "woff" if bytes.starts_with(b"wOFF") => Ok("font/woff".to_owned()),
                "ttf"
                    if bytes.starts_with(b"\x00\x01\x00\x00")
                        || bytes.starts_with(b"true") =>
                {
                    Ok("font/ttf".to_owned())
                }
                "otf" if bytes.starts_with(b"OTTO") => Ok("font/otf".to_owned()),
                _ => Err(format!(
                    "Font asset '{rel_path}' does not have valid .woff2/.woff/.ttf/.otf magic bytes."
                )),
            }
        }
        ThemeAssetKind::Image => {
            if !permissions.custom_images {
                return Err(format!(
                    "Asset '{rel_path}' requires permissions.customImages = true."
                ));
            }
            if !rel_path.starts_with("assets/images/") {
                return Err(format!(
                    "Image asset '{rel_path}' must reside under 'assets/images/'."
                ));
            }
            if bytes.len() > MAX_THEME_IMAGE_BYTES {
                return Err(format!(
                    "Image asset '{rel_path}' exceeds {} MiB limit.",
                    MAX_THEME_IMAGE_BYTES / (1024 * 1024)
                ));
            }
            let mime = match ext {
                "png" if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => "image/png",
                "jpg" | "jpeg" if bytes.starts_with(b"\xff\xd8\xff") => "image/jpeg",
                "webp" if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") => {
                    "image/webp"
                }
                _ => {
                    return Err(format!(
                        "Image asset '{rel_path}' does not have valid PNG/JPEG/WebP magic bytes."
                    ));
                }
            };
            let (w, h) = crate::metadata::inspect_image_dimensions_bytes(bytes)
                .ok_or_else(|| format!("Image asset '{rel_path}' has invalid or unreadable headers."))?;
            if w == 0 || h == 0 || w > 4096 || h > 4096 {
                return Err(format!(
                    "Image asset '{rel_path}' dimensions ({w}x{h}) exceed 4096x4096 limit."
                ));
            }
            Ok(mime.to_owned())
        }
        ThemeAssetKind::Icon => {
            if !permissions.custom_images {
                return Err(format!(
                    "Icon asset '{rel_path}' requires permissions.customImages = true."
                ));
            }
            if !rel_path.starts_with("assets/icons/") {
                return Err(format!(
                    "Icon asset '{rel_path}' must reside under 'assets/icons/'."
                ));
            }
            if ext == "svg" {
                validate_static_svg(bytes)?;
                return Ok("image/svg+xml".to_owned());
            }
            if bytes.len() > MAX_THEME_ICON_BYTES {
                return Err(format!(
                    "Raster icon '{rel_path}' exceeds {} KiB limit.",
                    MAX_THEME_ICON_BYTES / 1024
                ));
            }
            let mime = match ext {
                "png" if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => "image/png",
                "webp" if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") => {
                    "image/webp"
                }
                _ => {
                    return Err(format!(
                        "Icon asset '{rel_path}' must be a valid .svg, .png, or .webp file."
                    ));
                }
            };
            let (w, h) = crate::metadata::inspect_image_dimensions_bytes(bytes)
                .ok_or_else(|| format!("Icon asset '{rel_path}' has invalid image headers."))?;
            if w == 0 || h == 0 || w > 512 || h > 512 {
                return Err(format!(
                    "Icon asset '{rel_path}' dimensions ({w}x{h}) exceed 512x512 limit."
                ));
            }
            Ok(mime.to_owned())
        }
        ThemeAssetKind::Video => {
            if !permissions.custom_video {
                return Err(format!(
                    "Video asset '{rel_path}' requires permissions.customVideo = true."
                ));
            }
            if !rel_path.starts_with("assets/media/") {
                return Err(format!(
                    "Video asset '{rel_path}' must reside under 'assets/media/'."
                ));
            }
            if bytes.len() > MAX_THEME_VIDEO_BYTES {
                return Err(format!(
                    "Video asset '{rel_path}' exceeds {} MiB limit.",
                    MAX_THEME_VIDEO_BYTES / (1024 * 1024)
                ));
            }
            match ext {
                "webm" if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) => {
                    Ok("video/webm".to_owned())
                }
                "mp4" if bytes.get(4..8) == Some(b"ftyp") => Ok("video/mp4".to_owned()),
                _ => Err(format!(
                    "Video asset '{rel_path}' does not have valid .webm/.mp4 magic bytes."
                )),
            }
        }
    }
}

/// Validates a `@font-face` declaration against manifest assets.
pub fn validate_font_face_decl(
    decl: &ThemeFontFaceDecl,
    declared_assets: &BTreeMap<String, ThemeAssetEntry>,
) -> Result<(), String> {
    let family = decl.family.trim();
    if family.is_empty()
        || family.len() > 48
        || !family
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'_' | b'-'))
    {
        return Err(format!(
            "Font family '{family}' must be 1..48 ASCII letters, digits, spaces, '_' or '-'."
        ));
    }
    let asset = declared_assets
        .get(&decl.asset_path)
        .ok_or_else(|| format!("Font face '{family}' references undeclared asset '{}'.", decl.asset_path))?;
    if asset.kind != ThemeAssetKind::Font {
        return Err(format!(
            "Font face '{family}' asset '{}' must have kind 'font'.",
            decl.asset_path
        ));
    }
    if let Some(weight) = &decl.weight {
        let w = weight.trim();
        let valid = matches!(w, "normal" | "bold" | "100" | "200" | "300" | "400" | "500" | "600" | "700" | "800" | "900")
            || w.split_once(' ').is_some_and(|(a, b)| {
                a.parse::<u32>().is_ok_and(|n| (100..=900).contains(&n))
                    && b.parse::<u32>().is_ok_and(|n| (100..=900).contains(&n))
            });
        if !valid {
            return Err(format!("Font weight '{weight}' is not valid."));
        }
    }
    if let Some(style) = &decl.style {
        if !matches!(style.trim(), "normal" | "italic") {
            return Err(format!("Font style '{style}' must be 'normal' or 'italic'."));
        }
    }
    Ok(())
}

/// Validates a theme background layer spec against manifest assets and permissions.
pub fn validate_background_spec(
    spec: &ThemeBackgroundSpec,
    declared_assets: &BTreeMap<String, ThemeAssetEntry>,
    permissions: &ThemePermissions,
) -> Result<(), String> {
    if !spec.opacity.is_finite() || !(0.05..=0.85).contains(&spec.opacity) {
        return Err("Background opacity must be between 0.05 and 0.85.".to_owned());
    }
    if spec.blur_px > 48 {
        return Err("Background blurPx must be between 0 and 48.".to_owned());
    }
    if spec.surfaces.is_empty() {
        return Err("Background surfaces list must not be empty.".to_owned());
    }
    let asset = declared_assets
        .get(&spec.asset_path)
        .ok_or_else(|| format!("Background references undeclared asset '{}'.", spec.asset_path))?;
    match spec.kind {
        ThemeBackgroundKind::Image => {
            if !permissions.custom_images {
                return Err("Image background requires permissions.customImages = true.".to_owned());
            }
            if asset.kind != ThemeAssetKind::Image {
                return Err("Image background asset must have kind 'image'.".to_owned());
            }
        }
        ThemeBackgroundKind::Video => {
            if !permissions.custom_video {
                return Err("Video background requires permissions.customVideo = true.".to_owned());
            }
            if asset.kind != ThemeAssetKind::Video {
                return Err("Video background asset must have kind 'video'.".to_owned());
            }
        }
    }
    Ok(())
}
