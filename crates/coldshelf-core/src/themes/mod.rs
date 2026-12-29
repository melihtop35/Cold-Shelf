//! Native ColdShelf theme contract (v1 data-only palettes & v2 `.cstheme` code-based SDK packages).
//!
//! v1 themes are data-only color tokens (`*.coldshelf-theme.json`).
//! v2 theme packages (`*.cstheme`) add scoped/sanitized CSS, validated bundled assets
//! (fonts, images, static SVGs, videos), optional Ed25519 publisher signatures, and
//! CSP-sandboxed / declarative UI components behind explicit opt-in and Safe Mode.

pub mod assets;
pub mod css;
pub mod package;
pub mod sdk;
pub mod signing;
pub mod types;

#[cfg(test)]
mod tests;

pub use assets::{
    validate_asset_file, validate_background_spec, validate_font_face_decl,
    validate_package_rel_path, validate_static_svg,
};
pub use css::{sanitize_and_scope_theme_css, CssSanitizeReport};
pub use package::{
    extract_verified_theme_package, inspect_theme_package_bytes,
    load_verified_installed_theme_runtime, load_verified_sandbox_component_html,
    pack_theme_directory, scaffold_theme_package_dir, ParsedThemePackage,
};
pub use sdk::{
    build_sandbox_component_document, validate_component_decl, validate_declarative_component,
    validate_sandbox_iframe_component, SDK_BRIDGE_JS, SDK_IFRAME_CSP_HTTP, SDK_IFRAME_CSP_SRCDOC,
};
pub use signing::{
    generate_theme_signing_keypair, key_id_from_public_key_bytes, sign_manifest_digest,
    validate_public_key_b64, validate_trusted_theme_key, verify_manifest_signature,
    ThemeSigningKeypair,
};
pub use types::*;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// File format discriminator for exported/imported theme files.
pub const THEME_FILE_FORMAT: &str = "coldshelf-theme";
/// Current (and only supported) v1 JSON theme file format version.
pub const THEME_FORMAT_VERSION: u32 = 1;
/// Hard upper bound for v1 JSON theme files read from disk.
pub const MAX_THEME_FILE_BYTES: usize = 64 * 1024;
/// Maximum number of custom themes kept in settings.
pub const MAX_CUSTOM_THEMES: usize = 16;
/// Maximum theme display-name length in characters.
pub const MAX_THEME_NAME_LEN: usize = 48;
/// Maximum theme author length in characters.
pub const MAX_THEME_AUTHOR_LEN: usize = 64;
/// Maximum theme identifier length in bytes.
pub const MAX_THEME_ID_LEN: usize = 64;
/// Prefix reserved for user-imported themes so they never shadow built-ins.
pub const CUSTOM_THEME_ID_PREFIX: &str = "custom-";
/// Built-in preset used when nothing (valid) is selected.
pub const DEFAULT_THEME_ID: &str = "obsidian";
/// First-party preset identifiers. Their palettes live in the frontend.
pub const BUILTIN_THEME_IDS: [&str; 5] =
    ["obsidian", "midnight", "emerald", "crimson", "high-contrast"];

/// Minimum contrast for body text against every surface (WCAG AA).
pub const MIN_TEXT_CONTRAST: f64 = 4.5;
/// Minimum contrast for focus indicators and accent UI (WCAG 2.2 non-text).
pub const MIN_NON_TEXT_CONTRAST: f64 = 3.0;
/// ColdShelf ships dark-only layouts; surfaces brighter than this are rejected.
pub const MAX_SURFACE_LUMINANCE: f64 = 0.08;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ThemeDensity {
    Compact,
    #[default]
    Normal,
    Comfortable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ThemeRadius {
    Sharp,
    #[default]
    Normal,
    Round,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ThemeUiScale {
    Small,
    #[default]
    Default,
    Large,
    ExtraLarge,
}

/// Text-only size multiplier using the system font stack; spacing and layout keep their size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ThemeTextScale {
    Small,
    #[default]
    Default,
    Large,
    ExtraLarge,
}

/// Motion level. The OS `prefers-reduced-motion` preference always wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ThemeMotion {
    #[default]
    Full,
    Reduced,
    Off,
}

/// Curated accent palette; `ThemeDefault` keeps the theme's own accent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ThemeAccent {
    #[default]
    ThemeDefault,
    Amber,
    Orange,
    Rose,
    Violet,
    Sky,
    Teal,
    Emerald,
    Lime,
}

/// One surface's (desktop or console) theme choice and layout preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", default)]
pub struct ThemeSelection {
    pub theme_id: String,
    pub accent: ThemeAccent,
    pub density: ThemeDensity,
    pub radius: ThemeRadius,
    pub ui_scale: ThemeUiScale,
    pub text_scale: ThemeTextScale,
    pub motion: ThemeMotion,
}

impl Default for ThemeSelection {
    fn default() -> Self {
        Self {
            theme_id: DEFAULT_THEME_ID.to_owned(),
            accent: ThemeAccent::ThemeDefault,
            density: ThemeDensity::Normal,
            radius: ThemeRadius::Normal,
            ui_scale: ThemeUiScale::Default,
            text_scale: ThemeTextScale::Default,
            motion: ThemeMotion::Full,
        }
    }
}

/// Bounded color tokens of a theme. Every value must be `#RRGGBB`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemeTokens {
    /// Base accent (500 step); lighter/darker steps are derived.
    pub accent: String,
    pub surface_base: String,
    pub surface_panel: String,
    pub surface_plate: String,
    /// Primary text (neutral 50 step).
    pub text_primary: String,
    /// Secondary/hint text (neutral 400 step).
    pub text_muted: String,
    /// Keyboard and gamepad focus indicator.
    pub focus_ring: String,
    /// Console-mode focused card highlight.
    pub console_focus: String,
}

/// A validated user theme stored in settings (v1 token-only or v2 `.cstheme` package).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CustomTheme {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub author: Option<String>,
    pub tokens: ThemeTokens,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub package: Option<ThemePackageMeta>,
}

/// Persisted appearance preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", default)]
pub struct AppearanceSettings {
    pub desktop: ThemeSelection,
    pub console_follows_desktop: bool,
    pub console: ThemeSelection,
    pub custom_themes: Vec<CustomTheme>,
    /// Explicit opt-in switch required before v2 custom CSS, bundled assets, or SDK components run.
    pub code_themes_enabled: bool,
    /// Instant kill-switch disabling all v2 custom CSS, backgrounds, and SDK components while keeping tokens.
    pub theme_safe_mode: bool,
    /// User-pinned Ed25519 publisher signing keys.
    pub trusted_theme_keys: Vec<TrustedThemeKey>,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            desktop: ThemeSelection::default(),
            console_follows_desktop: true,
            console: ThemeSelection::default(),
            custom_themes: Vec::new(),
            code_themes_enabled: false,
            theme_safe_mode: false,
            trusted_theme_keys: Vec::new(),
        }
    }
}

/// Integrity block of a v1 theme file. Detects corruption/tampering of the
/// payload; it is not an authenticity signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemeFileIntegrity {
    pub algorithm: String,
    pub digest: String,
}

/// On-disk v1 theme file (`*.coldshelf-theme.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemeFile {
    pub format: String,
    pub format_version: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    pub tokens: ThemeTokens,
    pub integrity: ThemeFileIntegrity,
}

/// Canonical payload hashed for integrity; field order is fixed by the struct.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CanonicalThemePayload<'a> {
    format: &'a str,
    format_version: u32,
    name: &'a str,
    author: Option<&'a str>,
    tokens: &'a ThemeTokens,
}

/// Measured contrast ratios of a validated theme.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ThemeContrastReport {
    pub text_on_surface: f64,
    pub muted_on_surface: f64,
    pub focus_on_surface: f64,
    pub console_focus_on_surface: f64,
    pub accent_on_surface: f64,
}

/// Validated, not-yet-saved v1 import result shown to the user for confirmation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ThemeImportPreview {
    pub theme: CustomTheme,
    pub contrast: ThemeContrastReport,
    pub replaces_existing: bool,
}

fn parse_hex_color(value: &str) -> Option<[u8; 3]> {
    let hex = value.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

fn relative_luminance(rgb: [u8; 3]) -> f64 {
    let linear = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2])
}

/// WCAG 2.x contrast ratio between two colors.
pub fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// Validates color syntax, dark-surface bounds and WCAG contrast of tokens.
pub fn validate_theme_tokens(tokens: &ThemeTokens) -> Result<ThemeContrastReport, String> {
    let fields = [
        ("accent", &tokens.accent),
        ("surfaceBase", &tokens.surface_base),
        ("surfacePanel", &tokens.surface_panel),
        ("surfacePlate", &tokens.surface_plate),
        ("textPrimary", &tokens.text_primary),
        ("textMuted", &tokens.text_muted),
        ("focusRing", &tokens.focus_ring),
        ("consoleFocus", &tokens.console_focus),
    ];
    let mut parsed = std::collections::HashMap::new();
    for (name, value) in fields {
        let rgb = parse_hex_color(value)
            .ok_or_else(|| format!("Theme color '{name}' must be a #RRGGBB hex value."))?;
        parsed.insert(name, rgb);
    }
    let surfaces = [
        ("surfaceBase", parsed["surfaceBase"]),
        ("surfacePanel", parsed["surfacePanel"]),
        ("surfacePlate", parsed["surfacePlate"]),
    ];
    for (name, rgb) in surfaces {
        if relative_luminance(rgb) > MAX_SURFACE_LUMINANCE {
            return Err(format!(
                "Theme surface '{name}' is too bright; ColdShelf layouts are dark-only."
            ));
        }
    }
    let worst = |color: [u8; 3]| {
        surfaces
            .iter()
            .map(|(_, surface)| contrast_ratio(color, *surface))
            .fold(f64::INFINITY, f64::min)
    };
    let report = ThemeContrastReport {
        text_on_surface: round2(worst(parsed["textPrimary"])),
        muted_on_surface: round2(worst(parsed["textMuted"])),
        focus_on_surface: round2(contrast_ratio(parsed["focusRing"], parsed["surfaceBase"])),
        console_focus_on_surface: round2(contrast_ratio(
            parsed["consoleFocus"],
            parsed["surfaceBase"],
        )),
        accent_on_surface: round2(contrast_ratio(parsed["accent"], parsed["surfaceBase"])),
    };
    let checks = [
        ("textPrimary", report.text_on_surface, MIN_TEXT_CONTRAST),
        ("textMuted", report.muted_on_surface, MIN_TEXT_CONTRAST),
        ("focusRing", report.focus_on_surface, MIN_NON_TEXT_CONTRAST),
        ("consoleFocus", report.console_focus_on_surface, MIN_NON_TEXT_CONTRAST),
        ("accent", report.accent_on_surface, MIN_NON_TEXT_CONTRAST),
    ];
    for (name, ratio, min) in checks {
        if ratio < min {
            return Err(format!(
                "Theme color '{name}' contrast {ratio:.2}:1 is below the required {min:.1}:1."
            ));
        }
    }
    Ok(report)
}

pub(crate) fn validate_text_field(label: &str, value: &str, max_chars: usize) -> Result<(), String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(format!("Theme {label} must not be empty."));
    }
    if trimmed.len() != value.len() {
        return Err(format!("Theme {label} must not start or end with whitespace."));
    }
    if value.chars().count() > max_chars {
        return Err(format!("Theme {label} must be at most {max_chars} characters."));
    }
    if value.chars().any(char::is_control) {
        return Err(format!("Theme {label} must not contain control characters."));
    }
    Ok(())
}

pub(crate) fn is_valid_custom_id(id: &str) -> bool {
    let Some(slug) = id.strip_prefix(CUSTOM_THEME_ID_PREFIX) else {
        return false;
    };
    id.len() <= MAX_THEME_ID_LEN
        && !slug.is_empty()
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Validates one stored custom theme.
pub fn validate_custom_theme(theme: &CustomTheme) -> Result<ThemeContrastReport, String> {
    if !is_valid_custom_id(&theme.id) {
        return Err(format!(
            "Custom theme id '{}' must be '{CUSTOM_THEME_ID_PREFIX}' followed by lowercase letters, digits or hyphens.",
            theme.id
        ));
    }
    validate_text_field("name", &theme.name, MAX_THEME_NAME_LEN)?;
    if let Some(author) = &theme.author {
        validate_text_field("author", author, MAX_THEME_AUTHOR_LEN)?;
    }
    if let Some(pkg) = &theme.package {
        if pkg.format_version != THEME_PACKAGE_FORMAT_VERSION {
            return Err(format!(
                "Custom theme '{}' package format version {} is unsupported.",
                theme.id, pkg.format_version
            ));
        }
        validate_text_field("package version", &pkg.version, 32)?;
        if let Some(desc) = &pkg.description {
            validate_text_field("description", desc, 240)?;
        }
        if let Some(license) = &pkg.license {
            validate_text_field("license", license, 48)?;
        }
    }
    validate_theme_tokens(&theme.tokens)
}

/// Returns `true` when `id` names a built-in preset.
pub fn is_builtin_theme_id(id: &str) -> bool {
    BUILTIN_THEME_IDS.contains(&id)
}

/// Strict validation used before persisting settings.
pub fn validate_appearance_settings(settings: &AppearanceSettings) -> Result<(), String> {
    if settings.custom_themes.len() > MAX_CUSTOM_THEMES {
        return Err(format!("At most {MAX_CUSTOM_THEMES} custom themes can be saved."));
    }
    if settings.trusted_theme_keys.len() > MAX_TRUSTED_THEME_KEYS {
        return Err(format!(
            "At most {MAX_TRUSTED_THEME_KEYS} trusted theme signing keys can be saved."
        ));
    }
    let mut seen_keys = std::collections::HashSet::new();
    for key in &settings.trusted_theme_keys {
        validate_trusted_theme_key(key)?;
        if !seen_keys.insert(key.key_id.to_ascii_lowercase()) {
            return Err(format!("Duplicate trusted theme key '{}'.", key.key_id));
        }
    }
    let mut seen = std::collections::HashSet::new();
    for theme in &settings.custom_themes {
        validate_custom_theme(theme)?;
        if !seen.insert(theme.id.as_str()) {
            return Err(format!("Duplicate custom theme id '{}'.", theme.id));
        }
    }
    for (label, selection) in [("desktop", &settings.desktop), ("console", &settings.console)] {
        let id = selection.theme_id.as_str();
        if !is_builtin_theme_id(id) && !seen.contains(id) {
            return Err(format!("Selected {label} theme '{id}' does not exist."));
        }
    }
    Ok(())
}

/// Lenient repair used when loading settings from disk: drops invalid or
/// duplicate custom themes/keys and falls back to the default preset, so a damaged
/// appearance block never resets unrelated settings.
pub fn sanitize_appearance_settings(mut settings: AppearanceSettings) -> AppearanceSettings {
    let mut seen_keys = std::collections::HashSet::new();
    settings.trusted_theme_keys.retain(|key| {
        validate_trusted_theme_key(key).is_ok() && seen_keys.insert(key.key_id.to_ascii_lowercase())
    });
    settings.trusted_theme_keys.truncate(MAX_TRUSTED_THEME_KEYS);

    let mut seen = std::collections::HashSet::new();
    settings.custom_themes.retain(|theme| {
        validate_custom_theme(theme).is_ok() && seen.insert(theme.id.clone())
    });
    settings.custom_themes.truncate(MAX_CUSTOM_THEMES);
    let known = |id: &str| {
        is_builtin_theme_id(id) || settings.custom_themes.iter().any(|theme| theme.id == id)
    };
    if !known(&settings.desktop.theme_id) {
        settings.desktop.theme_id = DEFAULT_THEME_ID.to_owned();
    }
    if !known(&settings.console.theme_id) {
        settings.console.theme_id = DEFAULT_THEME_ID.to_owned();
    }
    settings
}

/// Serde helper: never fail the outer settings document because of appearance.
pub fn deserialize_appearance_lenient<'de, D>(deserializer: D) -> Result<AppearanceSettings, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    let parsed = serde_json::from_value::<AppearanceSettings>(value).unwrap_or_default();
    Ok(sanitize_appearance_settings(parsed))
}

fn slugify(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let max_slug = MAX_THEME_ID_LEN - CUSTOM_THEME_ID_PREFIX.len() - 4;
    slug.truncate(max_slug);
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "theme".to_owned()
    } else {
        slug.to_owned()
    }
}

/// Picks a stable custom id for an imported theme. A theme with the same name
/// reuses its existing id (replacement); otherwise a unique suffix is added.
pub fn assign_custom_theme_id(name: &str, existing: &[CustomTheme]) -> (String, bool) {
    if let Some(same) = existing.iter().find(|theme| theme.name == name) {
        return (same.id.clone(), true);
    }
    let base = format!("{CUSTOM_THEME_ID_PREFIX}{}", slugify(name));
    if !existing.iter().any(|theme| theme.id == base) {
        return (base, false);
    }
    for n in 2..=(MAX_CUSTOM_THEMES + 1) {
        let candidate = format!("{base}-{n}");
        if !existing.iter().any(|theme| theme.id == candidate) {
            return (candidate, false);
        }
    }
    (format!("{base}-{}", existing.len() + 2), false)
}

fn payload_digest(name: &str, author: Option<&str>, tokens: &ThemeTokens) -> String {
    let payload = CanonicalThemePayload {
        format: THEME_FILE_FORMAT,
        format_version: THEME_FORMAT_VERSION,
        name,
        author,
        tokens,
    };
    let bytes = serde_json::to_vec(&payload).unwrap_or_default();
    Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Serializes a validated theme into a portable, integrity-checked v1 JSON file.
pub fn export_theme_file(name: &str, author: Option<&str>, tokens: &ThemeTokens) -> Result<String, String> {
    validate_text_field("name", name, MAX_THEME_NAME_LEN)?;
    if let Some(author) = author {
        validate_text_field("author", author, MAX_THEME_AUTHOR_LEN)?;
    }
    validate_theme_tokens(tokens)?;
    let file = ThemeFile {
        format: THEME_FILE_FORMAT.to_owned(),
        format_version: THEME_FORMAT_VERSION,
        name: name.to_owned(),
        author: author.map(str::to_owned),
        tokens: tokens.clone(),
        integrity: ThemeFileIntegrity {
            algorithm: "sha256".to_owned(),
            digest: payload_digest(name, author, tokens),
        },
    };
    let mut json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    json.push('\n');
    Ok(json)
}

/// Strictly parses and validates v1 theme file bytes without saving anything.
pub fn parse_theme_file(bytes: &[u8], existing: &[CustomTheme]) -> Result<ThemeImportPreview, String> {
    if bytes.len() > MAX_THEME_FILE_BYTES {
        return Err(format!(
            "Theme file is larger than the {} KiB limit.",
            MAX_THEME_FILE_BYTES / 1024
        ));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "Theme file is not valid UTF-8.".to_owned())?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let file: ThemeFile = serde_json::from_str(text)
        .map_err(|e| format!("Theme file does not match the ColdShelf theme format: {e}"))?;
    if file.format != THEME_FILE_FORMAT {
        return Err("Theme file is not a ColdShelf theme.".to_owned());
    }
    if file.format_version != THEME_FORMAT_VERSION {
        return Err(format!(
            "Theme format version {} is not supported (expected {THEME_FORMAT_VERSION}).",
            file.format_version
        ));
    }
    if file.integrity.algorithm != "sha256" {
        return Err("Theme integrity algorithm must be sha256.".to_owned());
    }
    let expected = payload_digest(&file.name, file.author.as_deref(), &file.tokens);
    if !file.integrity.digest.eq_ignore_ascii_case(&expected) {
        return Err("Theme integrity check failed; the file was modified or damaged.".to_owned());
    }
    let (id, replaces_existing) = assign_custom_theme_id(&file.name, existing);
    if !replaces_existing && existing.len() >= MAX_CUSTOM_THEMES {
        return Err(format!("At most {MAX_CUSTOM_THEMES} custom themes can be saved."));
    }
    let theme = CustomTheme {
        id,
        name: file.name,
        author: file.author,
        tokens: file.tokens,
        package: None,
    };
    let contrast = validate_custom_theme(&theme)?;
    Ok(ThemeImportPreview {
        theme,
        contrast,
        replaces_existing,
    })
}
