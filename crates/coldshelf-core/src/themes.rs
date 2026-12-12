//! Native ColdShelf theme contract (format v1).
//!
//! Themes are data-only: a bounded set of color tokens plus user layout
//! preferences. They never carry code, CSS, URLs, fonts or image assets and
//! never receive IPC, filesystem, process, metadata or archive privileges.
//! Imported theme files are parsed deterministically with strict size, schema,
//! integrity and WCAG contrast validation before they can be saved.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// File format discriminator for exported/imported theme files.
pub const THEME_FILE_FORMAT: &str = "coldshelf-theme";
/// Current (and only supported) theme file format version.
pub const THEME_FORMAT_VERSION: u32 = 1;
/// Hard upper bound for theme files read from disk.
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

/// A validated user theme stored in settings.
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
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            desktop: ThemeSelection::default(),
            console_follows_desktop: true,
            console: ThemeSelection::default(),
            custom_themes: Vec::new(),
        }
    }
}

/// Integrity block of a theme file. Detects corruption/tampering of the
/// payload; it is not an authenticity signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemeFileIntegrity {
    pub algorithm: String,
    pub digest: String,
}

/// On-disk theme file (`*.coldshelf-theme.json`).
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

/// Validated, not-yet-saved import result shown to the user for confirmation.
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

fn validate_text_field(label: &str, value: &str, max_chars: usize) -> Result<(), String> {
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

fn is_valid_custom_id(id: &str) -> bool {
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
/// duplicate custom themes and falls back to the default preset, so a damaged
/// appearance block never resets unrelated settings.
pub fn sanitize_appearance_settings(mut settings: AppearanceSettings) -> AppearanceSettings {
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

/// Serializes a validated theme into a portable, integrity-checked JSON file.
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

/// Strictly parses and validates theme file bytes without saving anything.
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
    };
    let contrast = validate_custom_theme(&theme)?;
    Ok(ThemeImportPreview {
        theme,
        contrast,
        replaces_existing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
        }
    }

    #[test]
    fn export_then_parse_round_trips_with_integrity() {
        let json = export_theme_file("Night Owl", Some("Melih"), &tokens()).unwrap();
        let preview = parse_theme_file(json.as_bytes(), &[]).unwrap();
        assert_eq!(preview.theme.id, "custom-night-owl");
        assert_eq!(preview.theme.author.as_deref(), Some("Melih"));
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
    fn sanitize_drops_invalid_themes_and_falls_back_to_default() {
        let mut broken = custom("custom-broken", "Broken");
        broken.tokens.text_primary = "#111111".to_owned();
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
        };
        let clean = sanitize_appearance_settings(settings);
        assert_eq!(clean.custom_themes.len(), 1);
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
        assert_eq!(outer.appearance.desktop.motion, ThemeMotion::Full);
        assert_eq!(outer.appearance.desktop.text_scale, ThemeTextScale::Default);
        assert!(outer.appearance.console_follows_desktop);

        let outer: Outer = serde_json::from_str(
            r#"{"appearance":{"console":{"textScale":"extra_large"},"consoleFollowsDesktop":false},"keep":2}"#,
        )
        .unwrap();
        assert_eq!(outer.appearance.console.text_scale, ThemeTextScale::ExtraLarge);
        assert_eq!(outer.appearance.desktop.text_scale, ThemeTextScale::Default);

        let outer: Outer =
            serde_json::from_str(r#"{"appearance":{"desktop":{"textScale":"huge"}},"keep":3}"#).unwrap();
        assert_eq!(outer.appearance, AppearanceSettings::default());
    }
}
