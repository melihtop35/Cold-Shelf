//! Type definitions and limits for ColdShelf Theme Packages (format v2) and Component SDK (v1).

use super::{ThemeContrastReport, ThemeTokens};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Binary magic header for compressed `.cstheme` v2 packages (`CSTH\x02`).
pub const THEME_PACKAGE_MAGIC: &[u8; 5] = b"CSTH\x02";
/// Supported theme package manifest format version.
pub const THEME_PACKAGE_FORMAT_VERSION: u32 = 2;
/// Supported Component SDK contract version.
pub const THEME_SDK_VERSION: u32 = 1;
/// Hard cap on compressed `.cstheme` package size read from disk (24 MiB).
pub const MAX_THEME_PACKAGE_COMPRESSED_BYTES: usize = 24 * 1024 * 1024;
/// Hard cap on decompressed `.cstheme` tar stream (32 MiB, anti-zip-bomb guard).
pub const MAX_THEME_PACKAGE_UNCOMPRESSED_BYTES: u64 = 32 * 1024 * 1024;
/// Hard cap on total entries in a `.cstheme` tar archive.
pub const MAX_THEME_PACKAGE_ENTRIES: usize = 64;
/// Hard cap on `style.css` size in bytes (128 KiB).
pub const MAX_THEME_CSS_BYTES: usize = 128 * 1024;
/// Hard cap on CSS style rules accepted by the sanitizer.
pub const MAX_CSS_RULES: usize = 500;
/// Hard cap on bundled asset files in a single package.
pub const MAX_THEME_ASSETS: usize = 48;
/// Hard cap per font asset (4 MiB).
pub const MAX_THEME_FONT_BYTES: usize = 4 * 1024 * 1024;
/// Hard cap per image asset (6 MiB).
pub const MAX_THEME_IMAGE_BYTES: usize = 6 * 1024 * 1024;
/// Hard cap per raster icon asset (512 KiB).
pub const MAX_THEME_ICON_BYTES: usize = 512 * 1024;
/// Hard cap per SVG icon asset (128 KiB).
pub const MAX_THEME_SVG_BYTES: usize = 128 * 1024;
/// Hard cap per background video asset (16 MiB).
pub const MAX_THEME_VIDEO_BYTES: usize = 16 * 1024 * 1024;
/// Maximum number of background video assets allowed per package.
pub const MAX_THEME_VIDEOS: usize = 2;
/// Maximum number of `@font-face` declarations per package.
pub const MAX_THEME_FONT_FACES: usize = 8;
/// Maximum number of SDK UI components per package.
pub const MAX_THEME_COMPONENTS: usize = 6;
/// Hard cap per sandboxed iframe component HTML file (64 KiB).
pub const MAX_COMPONENT_HTML_BYTES: usize = 64 * 1024;
/// Hard cap per declarative component JSON file (32 KiB).
pub const MAX_COMPONENT_JSON_BYTES: usize = 32 * 1024;
/// Minimum allowed height for an SDK component slot in pixels.
pub const MIN_COMPONENT_HEIGHT_PX: u32 = 32;
/// Maximum allowed height for an SDK component slot in pixels.
pub const MAX_COMPONENT_HEIGHT_PX: u32 = 180;
/// Maximum allowed CSS `z-index` so themes can never cover safety dialogs or drawers.
pub const MAX_CSS_Z_INDEX: i32 = 25;
/// Maximum number of pinned trusted theme signing keys.
pub const MAX_TRUSTED_THEME_KEYS: usize = 32;
/// Maximum relative asset/component path length in bytes.
pub const MAX_PACKAGE_REL_PATH_LEN: usize = 128;

/// Target UI surface where a theme package or background applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ThemeSurfaceTarget {
    Desktop,
    Console,
}

/// Explicit capability permissions declared by a `.cstheme` package.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct ThemePermissions {
    pub custom_css: bool,
    pub custom_fonts: bool,
    pub custom_images: bool,
    pub custom_video: bool,
    pub sandbox_components: bool,
}

/// Classification of a bundled theme asset file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ThemeAssetKind {
    Font,
    Icon,
    Image,
    Video,
}

/// Manifest entry describing a bundled asset file inside a `.cstheme` package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemeAssetEntry {
    pub path: String,
    pub kind: ThemeAssetKind,
    pub mime: String,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub size_bytes: u64,
    pub sha256: String,
}

/// Font-face declaration referencing a bundled font asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemeFontFaceDecl {
    pub family: String,
    pub asset_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub weight: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub style: Option<String>,
}

/// Background media type supported by theme packages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ThemeBackgroundKind {
    Image,
    Video,
}

/// Optional ambient background layer bundled with a theme package.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemeBackgroundSpec {
    pub kind: ThemeBackgroundKind,
    pub asset_path: String,
    pub opacity: f32,
    pub blur_px: u32,
    pub surfaces: Vec<ThemeSurfaceTarget>,
}

/// Style section of a `.cstheme` v2 manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemeStyleSpec {
    pub entry: String,
    #[serde(default)]
    pub font_faces: Vec<ThemeFontFaceDecl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub background: Option<ThemeBackgroundSpec>,
}

/// Fixed UI slots where theme SDK components may render.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ThemeComponentSlot {
    LibraryHeader,
    LibraryFooter,
    ShelfHeader,
    ConsoleBanner,
}

/// Execution/rendering mode for a theme SDK component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ThemeComponentMode {
    Declarative,
    SandboxIframe,
}

/// Read-only data scopes a component may request from ColdShelf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ThemeSdkDataScope {
    ThemeTokens,
    LibrarySummary,
    FocusedGame,
}

/// Declaration of a single SDK component inside `theme.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemeComponentDecl {
    pub id: String,
    pub name: String,
    pub slot: ThemeComponentSlot,
    pub mode: ThemeComponentMode,
    pub entry: String,
    pub height_px: u32,
    pub sha256: String,
    #[serde(default)]
    pub data_scopes: Vec<ThemeSdkDataScope>,
}

/// Optional Ed25519 signature over a theme package manifest digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemePackageSignature {
    pub algorithm: String,
    pub public_key: String,
    pub key_id: String,
    pub signature: String,
}

/// Integrity and optional signature block of a `.cstheme` v2 manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemePackageIntegrity {
    pub algorithm: String,
    pub manifest_digest: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub signature: Option<ThemePackageSignature>,
}

/// Cryptographic trust classification shown during preview and installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ThemeTrustState {
    SignedTrusted,
    SignedUntrustedKey,
    UnsignedIntegrityOnly,
}

/// User-pinned Ed25519 public key for publisher signature trust.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrustedThemeKey {
    pub key_id: String,
    pub label: String,
    pub public_key: String,
}

/// On-disk manifest (`theme.json`) inside a `.cstheme` v2 package.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemePackageManifest {
    pub format: String,
    pub format_version: u32,
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_app_version: Option<String>,
    #[serde(default)]
    pub surfaces: Vec<ThemeSurfaceTarget>,
    pub tokens: ThemeTokens,
    #[serde(default)]
    pub permissions: ThemePermissions,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<ThemeStyleSpec>,
    #[serde(default)]
    pub assets: Vec<ThemeAssetEntry>,
    #[serde(default)]
    pub components: Vec<ThemeComponentDecl>,
    pub integrity: ThemePackageIntegrity,
}

/// Compact metadata stored on `CustomTheme.package` in `settings.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ThemePackageMeta {
    pub format_version: u32,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub license: Option<String>,
    #[serde(default)]
    pub surfaces: Vec<ThemeSurfaceTarget>,
    pub permissions: ThemePermissions,
    pub trust_state: ThemeTrustState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub signer_key_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub signer_public_key: Option<String>,
    pub has_custom_css: bool,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub asset_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub component_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub total_size_bytes: u64,
    pub package_digest: String,
}

/// Validated, not-yet-installed `.cstheme` package preview.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ThemePackageImportPreview {
    pub source_path: String,
    pub theme: super::CustomTheme,
    pub contrast: ThemeContrastReport,
    pub replaces_existing: bool,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub css_rule_count: usize,
    #[cfg_attr(feature = "ts-bindings", ts(type = "number"))]
    pub css_keyframe_count: usize,
    pub css_warnings: Vec<String>,
    pub assets: Vec<ThemeAssetEntry>,
    pub components: Vec<ThemeComponentDecl>,
    pub trust_state: ThemeTrustState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub signer_key_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub signer_public_key: Option<String>,
}

/// Semantic tone for declarative SDK UI nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SdkTone {
    Default,
    Muted,
    Accent,
    Success,
    Warning,
    Danger,
}

/// Text size presets for declarative SDK UI nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SdkTextSize {
    Xs,
    Sm,
    Base,
    Lg,
}

/// Font weight presets for declarative SDK UI nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SdkTextWeight {
    Normal,
    Medium,
    Semibold,
    Bold,
}

/// Restricted declarative AST node rendered natively by React without executing scripts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
#[serde(deny_unknown_fields)]
pub enum SdkComponentNode {
    #[serde(rename_all = "camelCase")]
    Stack {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        gap_px: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        align: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        padding_px: Option<u32>,
        #[serde(default)]
        children: Vec<SdkComponentNode>,
    },
    #[serde(rename_all = "camelCase")]
    Row {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        gap_px: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        align: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        justify: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        wrap: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        padding_px: Option<u32>,
        #[serde(default)]
        children: Vec<SdkComponentNode>,
    },
    #[serde(rename_all = "camelCase")]
    Text {
        value: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        tone: Option<SdkTone>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        size: Option<SdkTextSize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        weight: Option<SdkTextWeight>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        mono: Option<bool>,
    },
    #[serde(rename_all = "camelCase")]
    Badge {
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        tone: Option<SdkTone>,
    },
    #[serde(rename_all = "camelCase")]
    Stat {
        label: String,
        value: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        tone: Option<SdkTone>,
    },
    #[serde(rename_all = "camelCase")]
    Progress {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        label: Option<String>,
        value_expr: String,
        max_expr: String,
    },
    Divider,
    #[serde(rename_all = "camelCase")]
    Spacer {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        flex: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        size_px: Option<u32>,
    },
    #[serde(rename_all = "camelCase")]
    Image {
        asset_path: String,
        alt: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        width_px: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        height_px: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
        rounded: Option<bool>,
    },
}

/// Top-level JSON document for declarative SDK components.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SdkComponentDocument {
    pub sdk_version: u32,
    pub root: SdkComponentNode,
}

/// Runtime-resolved `@font-face` descriptor with absolute on-disk path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ThemeRuntimeFontFace {
    pub family: String,
    pub asset_path: String,
    pub file_path: String,
    pub mime: String,
    pub weight: String,
    pub style: String,
}

/// Runtime-resolved ambient background layer descriptor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ThemeRuntimeBackground {
    pub kind: ThemeBackgroundKind,
    pub asset_path: String,
    pub file_path: String,
    pub mime: String,
    pub opacity: f32,
    pub blur_px: u32,
    pub surfaces: Vec<ThemeSurfaceTarget>,
}

/// Runtime-resolved SDK component descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ThemeRuntimeComponent {
    pub id: String,
    pub name: String,
    pub slot: ThemeComponentSlot,
    pub mode: ThemeComponentMode,
    pub height_px: u32,
    pub data_scopes: Vec<ThemeSdkDataScope>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub declarative_tree: Option<SdkComponentDocument>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub sandbox_html: Option<String>,
    pub entry_path: String,
}

/// Fully verified runtime payload returned to the frontend when activating a v2 theme package.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ThemePackageRuntimePayload {
    pub theme_id: String,
    pub sanitized_css: String,
    pub asset_file_paths: BTreeMap<String, String>,
    pub font_faces: Vec<ThemeRuntimeFontFace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub background: Option<ThemeRuntimeBackground>,
    pub components: Vec<ThemeRuntimeComponent>,
    pub warnings: Vec<String>,
}

/// Verification summary returned by `coldshelf theme pack` and `coldshelf theme verify`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemePackageVerifyReport {
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    pub trust_state: ThemeTrustState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signer_key_id: Option<String>,
    pub permissions: ThemePermissions,
    pub contrast: ThemeContrastReport,
    pub css_rule_count: usize,
    pub css_keyframe_count: usize,
    pub css_warnings: Vec<String>,
    pub asset_count: usize,
    pub component_count: usize,
    pub total_size_bytes: u64,
    pub manifest_digest: String,
}
