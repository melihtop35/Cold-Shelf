//! Component SDK (v1) validation for declarative JSON trees and sandboxed iframe widgets.

use super::types::{
    SdkComponentDocument, SdkComponentNode, ThemeAssetEntry, ThemeAssetKind, ThemeComponentDecl,
    ThemeComponentMode, ThemePermissions, ThemeSdkDataScope, MAX_COMPONENT_HEIGHT_PX,
    MAX_COMPONENT_HTML_BYTES, MAX_COMPONENT_JSON_BYTES, MIN_COMPONENT_HEIGHT_PX, THEME_SDK_VERSION,
};
use std::collections::BTreeMap;

const MAX_DECL_NODES: usize = 64;
const MAX_DECL_DEPTH: usize = 6;
const MAX_DECL_STRING_LEN: usize = 240;

/// Frozen read-only `window.ColdShelfSDK` bootstrap script served to sandboxed iframe widgets.
pub const SDK_BRIDGE_JS: &str = r#"(function () {
  "use strict";
  var currentContext = null;
  var listeners = [];
  var MIN_H = 32;
  var MAX_H = 180;
  function clone(val) {
    try { return JSON.parse(JSON.stringify(val)); } catch (_) { return null; }
  }
  window.addEventListener("message", function (ev) {
    if (!ev || !ev.data || ev.data.type !== "coldshelf:sdk:context") return;
    currentContext = clone(ev.data.payload);
    for (var i = 0; i < listeners.length; i++) {
      try { listeners[i](clone(currentContext)); } catch (_) {}
    }
  });
  var sdk = Object.freeze({
    version: 1,
    getContext: function () { return clone(currentContext); },
    onContext: function (cb) {
      if (typeof cb !== "function") return function () {};
      listeners.push(cb);
      if (currentContext !== null) {
        try { cb(clone(currentContext)); } catch (_) {}
      }
      return function () {
        var idx = listeners.indexOf(cb);
        if (idx >= 0) listeners.splice(idx, 1);
      };
    },
    reportHeight: function (px) {
      var n = Number(px);
      if (!isFinite(n)) return;
      var clamped = Math.max(MIN_H, Math.min(MAX_H, Math.round(n)));
      var cid = document.documentElement.getAttribute("data-cs-component-id") || "";
      try {
        window.parent.postMessage({ type: "coldshelf:sdk:resize", componentId: cid, height: clamped }, "*");
      } catch (_) {}
    }
  });
  Object.defineProperty(window, "ColdShelfSDK", {
    value: sdk,
    writable: false,
    configurable: false,
    enumerable: true
  });
})();
"#;

/// Strict HTTP/meta Content-Security-Policy applied to sandboxed SDK iframe documents.
/// Note: `sandbox="allow-scripts"` without `allow-same-origin` gives an opaque `null` origin
/// where `'self'` matches nothing, so the frozen `ColdShelfSDK` bridge is inlined synchronously.
pub const SDK_IFRAME_CSP_HTTP: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:; connect-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'";
pub const SDK_IFRAME_CSP_SRCDOC: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:; connect-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'";

fn is_token_allowed(token: &str, scopes: &[ThemeSdkDataScope]) -> bool {
    match token {
        "theme.id" | "theme.name" | "theme.mode" | "theme.accent" => {
            scopes.contains(&ThemeSdkDataScope::ThemeTokens)
        }
        "library.totalGames"
        | "library.installedCount"
        | "library.archivedCount"
        | "library.cloudCount"
        | "library.filteredCount" => scopes.contains(&ThemeSdkDataScope::LibrarySummary),
        "focused.title"
        | "focused.store"
        | "focused.releaseYear"
        | "focused.genres"
        | "focused.status" => scopes.contains(&ThemeSdkDataScope::FocusedGame),
        _ => false,
    }
}

fn validate_template_str(
    label: &str,
    value: &str,
    scopes: &[ThemeSdkDataScope],
) -> Result<(), String> {
    if value.chars().count() > MAX_DECL_STRING_LEN {
        return Err(format!(
            "Declarative SDK field '{label}' exceeds {MAX_DECL_STRING_LEN} characters."
        ));
    }
    if value.chars().any(char::is_control) {
        return Err(format!(
            "Declarative SDK field '{label}' contains control characters."
        ));
    }
    let mut rest = value;
    while let Some(open) = rest.find("{{") {
        let after = &rest[open + 2..];
        let Some(close) = after.find("}}") else {
            return Err(format!(
                "Declarative SDK field '{label}' has an unclosed '{{{{' placeholder."
            ));
        };
        let token = after[..close].trim();
        if !is_token_allowed(token, scopes) {
            return Err(format!(
                "Declarative SDK placeholder '{{{{{token}}}}}' is unknown or not permitted by declared dataScopes."
            ));
        }
        rest = &after[close + 2..];
    }
    Ok(())
}

fn validate_align_token(label: &str, value: &Option<String>) -> Result<(), String> {
    if let Some(v) = value {
        if !matches!(
            v.as_str(),
            "start" | "center" | "end" | "stretch" | "between" | "around" | "baseline"
        ) {
            return Err(format!("Invalid layout token '{v}' for '{label}'."));
        }
    }
    Ok(())
}

fn validate_node(
    node: &SdkComponentNode,
    depth: usize,
    node_count: &mut usize,
    decl: &ThemeComponentDecl,
    declared_assets: &BTreeMap<String, ThemeAssetEntry>,
    permissions: &ThemePermissions,
) -> Result<(), String> {
    if depth > MAX_DECL_DEPTH {
        return Err(format!(
            "Declarative component '{}' exceeds max nesting depth of {MAX_DECL_DEPTH}.",
            decl.id
        ));
    }
    *node_count += 1;
    if *node_count > MAX_DECL_NODES {
        return Err(format!(
            "Declarative component '{}' exceeds max node count of {MAX_DECL_NODES}.",
            decl.id
        ));
    }
    match node {
        SdkComponentNode::Stack {
            gap_px,
            align,
            padding_px,
            children,
        } => {
            if gap_px.is_some_and(|g| g > 64) || padding_px.is_some_and(|p| p > 48) {
                return Err("Stack gapPx/paddingPx out of bounds.".to_owned());
            }
            validate_align_token("align", align)?;
            for child in children {
                validate_node(child, depth + 1, node_count, decl, declared_assets, permissions)?;
            }
        }
        SdkComponentNode::Row {
            gap_px,
            align,
            justify,
            padding_px,
            children,
            ..
        } => {
            if gap_px.is_some_and(|g| g > 64) || padding_px.is_some_and(|p| p > 48) {
                return Err("Row gapPx/paddingPx out of bounds.".to_owned());
            }
            validate_align_token("align", align)?;
            validate_align_token("justify", justify)?;
            for child in children {
                validate_node(child, depth + 1, node_count, decl, declared_assets, permissions)?;
            }
        }
        SdkComponentNode::Text { value, .. } => {
            validate_template_str("text.value", value, &decl.data_scopes)?;
        }
        SdkComponentNode::Badge { label, .. } => {
            validate_template_str("badge.label", label, &decl.data_scopes)?;
        }
        SdkComponentNode::Stat { label, value, .. } => {
            validate_template_str("stat.label", label, &decl.data_scopes)?;
            validate_template_str("stat.value", value, &decl.data_scopes)?;
        }
        SdkComponentNode::Progress {
            label,
            value_expr,
            max_expr,
        } => {
            if let Some(l) = label {
                validate_template_str("progress.label", l, &decl.data_scopes)?;
            }
            validate_template_str("progress.valueExpr", value_expr, &decl.data_scopes)?;
            validate_template_str("progress.maxExpr", max_expr, &decl.data_scopes)?;
        }
        SdkComponentNode::Divider => {}
        SdkComponentNode::Spacer { size_px, .. } => {
            if size_px.is_some_and(|s| s > 160) {
                return Err("Spacer sizePx must be <= 160.".to_owned());
            }
        }
        SdkComponentNode::Image {
            asset_path,
            alt,
            width_px,
            height_px,
            ..
        } => {
            if !permissions.custom_images {
                return Err(format!(
                    "Component '{}' image node requires permissions.customImages = true.",
                    decl.id
                ));
            }
            let asset = declared_assets.get(asset_path).ok_or_else(|| {
                format!(
                    "Component '{}' references undeclared image asset '{asset_path}'.",
                    decl.id
                )
            })?;
            if !matches!(asset.kind, ThemeAssetKind::Image | ThemeAssetKind::Icon) {
                return Err(format!(
                    "Component '{}' image node must reference an image or icon asset.",
                    decl.id
                ));
            }
            validate_template_str("image.alt", alt, &decl.data_scopes)?;
            if width_px.is_some_and(|w| w > 512) || height_px.is_some_and(|h| h > 180) {
                return Err("Component image dimensions exceed slot limits.".to_owned());
            }
        }
    }
    Ok(())
}

/// Validates component metadata shared across declarative and sandboxed modes.
pub fn validate_component_decl(
    decl: &ThemeComponentDecl,
    permissions: &ThemePermissions,
) -> Result<(), String> {
    if !permissions.sandbox_components {
        return Err(format!(
            "Component '{}' requires permissions.sandboxComponents = true.",
            decl.id
        ));
    }
    if decl.id.is_empty()
        || decl.id.len() > 48
        || !decl
            .id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(format!(
            "Component id '{}' must use lowercase letters, digits, or hyphens (1..48 chars).",
            decl.id
        ));
    }
    super::validate_text_field("component name", &decl.name, 48)?;
    if !(MIN_COMPONENT_HEIGHT_PX..=MAX_COMPONENT_HEIGHT_PX).contains(&decl.height_px) {
        return Err(format!(
            "Component '{}' heightPx must be between {MIN_COMPONENT_HEIGHT_PX} and {MAX_COMPONENT_HEIGHT_PX}.",
            decl.id
        ));
    }
    super::assets::validate_package_rel_path(&decl.entry)?;
    if !decl.entry.starts_with("components/") {
        return Err(format!(
            "Component '{}' entry '{}' must reside under 'components/'.",
            decl.id, decl.entry
        ));
    }
    match decl.mode {
        ThemeComponentMode::Declarative if !decl.entry.ends_with(".json") => {
            return Err(format!(
                "Declarative component '{}' entry must end with '.json'.",
                decl.id
            ));
        }
        ThemeComponentMode::SandboxIframe if !decl.entry.ends_with(".html") => {
            return Err(format!(
                "Sandboxed iframe component '{}' entry must end with '.html'.",
                decl.id
            ));
        }
        _ => {}
    }
    Ok(())
}

/// Parses and validates a declarative JSON SDK component.
pub fn validate_declarative_component(
    bytes: &[u8],
    decl: &ThemeComponentDecl,
    declared_assets: &BTreeMap<String, ThemeAssetEntry>,
    permissions: &ThemePermissions,
) -> Result<SdkComponentDocument, String> {
    if bytes.is_empty() || bytes.len() > MAX_COMPONENT_JSON_BYTES {
        return Err(format!(
            "Declarative component '{}' must be non-empty and at most {} KiB.",
            decl.id,
            MAX_COMPONENT_JSON_BYTES / 1024
        ));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| format!("Declarative component '{}' is not valid UTF-8.", decl.id))?;
    let doc: SdkComponentDocument = serde_json::from_str(text).map_err(|e| {
        format!("Declarative component '{}' does not match SDK schema: {e}", decl.id)
    })?;
    if doc.sdk_version != THEME_SDK_VERSION {
        return Err(format!(
            "Component '{}' targets unsupported sdkVersion {} (expected {THEME_SDK_VERSION}).",
            decl.id, doc.sdk_version
        ));
    }
    let mut node_count = 0usize;
    validate_node(&doc.root, 0, &mut node_count, decl, declared_assets, permissions)?;
    Ok(doc)
}

/// Validates a sandboxed iframe HTML component against privilege-escalation and network patterns.
pub fn validate_sandbox_iframe_component(
    bytes: &[u8],
    decl: &ThemeComponentDecl,
) -> Result<String, String> {
    if bytes.is_empty() || bytes.len() > MAX_COMPONENT_HTML_BYTES {
        return Err(format!(
            "Sandboxed component '{}' HTML must be non-empty and at most {} KiB.",
            decl.id,
            MAX_COMPONENT_HTML_BYTES / 1024
        ));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| format!("Sandboxed component '{}' HTML is not valid UTF-8.", decl.id))?;
    if text.contains('\0') {
        return Err(format!(
            "Sandboxed component '{}' HTML contains NUL bytes.",
            decl.id
        ));
    }
    let lower = text.to_ascii_lowercase();
    const FORBIDDEN_PATTERNS: &[&str] = &[
        "__tauri",
        "ipc.localhost",
        "tauri.localhost",
        "http://",
        "https://",
        "ws://",
        "wss://",
        "file://",
        "<iframe",
        "<object",
        "<embed",
        "<applet",
        "<form",
        "<base",
        "http-equiv=\"refresh\"",
        "http-equiv='refresh'",
        "window.top",
        "top.location",
        "parent.location",
        "document.cookie",
        "window.open(",
        "navigator.sendbeacon",
    ];
    for needle in FORBIDDEN_PATTERNS {
        if lower.contains(needle) {
            return Err(format!(
                "Sandboxed component '{}' HTML contains forbidden pattern '{needle}'.",
                decl.id
            ));
        }
    }
    Ok(text.to_owned())
}

fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Wraps verified author HTML inside a minimal CSP-isolated document that exposes `window.ColdShelfSDK`.
pub fn build_sandbox_component_document(
    theme_id: &str,
    component_id: &str,
    author_html: &str,
    use_inline_bridge: bool,
) -> String {
    let safe_cid = escape_attr(component_id);
    let bridge_tag = if use_inline_bridge {
        format!(
            "<meta http-equiv=\"Content-Security-Policy\" content=\"{SDK_IFRAME_CSP_SRCDOC}\">\n<script>{SDK_BRIDGE_JS}</script>"
        )
    } else {
        let safe_tid = escape_attr(theme_id);
        format!("<script src=\"/{safe_tid}/sdk-bridge.js\"></script>")
    };
    format!(
        "<!doctype html>\n<html lang=\"en\" data-cs-component-id=\"{safe_cid}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"referrer\" content=\"no-referrer\">\n{bridge_tag}\n<style>html,body{{margin:0;padding:0;background:transparent;color:#e6e8ee;overflow:hidden;font-family:system-ui,-apple-system,sans-serif;}}</style>\n</head>\n<body>\n{author_html}\n</body>\n</html>\n"
    )
}
