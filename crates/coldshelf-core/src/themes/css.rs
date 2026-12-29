//! Deterministic pure-Rust CSS sanitizer and selector scoper for `.cstheme` v2 packages.

use super::types::{
    ThemeAssetEntry, ThemeAssetKind, ThemePermissions, MAX_CSS_RULES, MAX_CSS_Z_INDEX,
    MAX_THEME_CSS_BYTES,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// Sanitized CSS output plus telemetry and non-fatal warnings shown in preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CssSanitizeReport {
    pub sanitized_css: String,
    pub rule_count: usize,
    pub keyframe_count: usize,
    pub asset_refs: Vec<String>,
    pub warnings: Vec<String>,
}

const FORBIDDEN_AT_RULES: &[&str] = &[
    "@import",
    "@namespace",
    "@layer",
    "@font-face",
    "@page",
    "@property",
    "@charset",
];

const FORBIDDEN_SELECTOR_TOKENS: &[&str] = &[
    "alertdialog",
    "data-coldshelf-protected",
    "quit-guard",
    "iframe",
    "script",
    "object",
    "embed",
    "style",
    "link",
    "meta",
    "head",
    "title",
    "base",
];

const FORBIDDEN_DECLARATION_PATTERNS: &[&str] = &[
    "expression(",
    "javascript:",
    "vbscript:",
    "-moz-binding",
    "-webkit-user-modify",
    "behavior:",
];

const SAFE_MEDIA_TOKENS: &[&str] = &[
    "screen",
    "all",
    "and",
    "not",
    "only",
    "or",
    "prefers-reduced-motion",
    "reduce",
    "no-preference",
    "min-width",
    "max-width",
    "min-height",
    "max-height",
    "width",
    "height",
    "hover",
    "none",
    "pointer",
    "fine",
    "coarse",
    "aspect-ratio",
    "min-aspect-ratio",
    "max-aspect-ratio",
    "orientation",
    "landscape",
    "portrait",
];

struct SanitizeState<'a> {
    scope_prefix: String,
    keyframe_prefix: String,
    declared_assets: &'a BTreeMap<String, ThemeAssetEntry>,
    permissions: &'a ThemePermissions,
    renamed_keyframes: BTreeMap<String, String>,
    asset_refs: BTreeSet<String>,
    warnings: Vec<String>,
    rule_count: usize,
    keyframe_count: usize,
    used_animation: bool,
}

fn strip_css_comments(input: &str) -> Result<String, String> {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            out.push(b as char);
            if b == b'\\' && i + 1 < bytes.len() {
                i += 1;
                out.push(bytes[i] as char);
            } else if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            out.push(b as char);
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            let mut closed = false;
            while i + 1 < bytes.len() {
                if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    i += 2;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                return Err("Theme CSS contains an unclosed comment.".to_owned());
            }
            out.push(' ');
            continue;
        }
        // Keep UTF-8 characters intact by copying slice.
        let ch = input[i..].chars().next().ok_or("Invalid UTF-8 in CSS.")?;
        out.push(ch);
        i += ch.len_utf8();
    }
    Ok(out)
}

fn find_matching_brace(src: &str, open_idx: usize) -> Result<usize, String> {
    let bytes = src.as_bytes();
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;
    let mut i = open_idx;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Ok(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    Err("Theme CSS contains an unclosed '{' block.".to_owned())
}

fn split_declarations(block: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let bytes = block.as_bytes();
    let mut start = 0usize;
    let mut paren = 0usize;
    let mut quote: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b';' if paren == 0 => {
                let slice = block[start..i].trim();
                if !slice.is_empty() {
                    parts.push(slice);
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let tail = block[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn split_selectors(prelude: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let bytes = prelude.as_bytes();
    let mut start = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut quote: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            b',' if paren == 0 && bracket == 0 => {
                let s = prelude[start..i].trim();
                if !s.is_empty() {
                    parts.push(s);
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let tail = prelude[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn is_forbidden_selector(sel: &str) -> Option<&'static str> {
    let lower = sel.to_ascii_lowercase();
    for token in FORBIDDEN_SELECTOR_TOKENS {
        if let Some(pos) = lower.find(token) {
            // Avoid false positives when matching substrings inside class names (e.g., `.style-card`).
            let before = if pos == 0 { None } else { lower.as_bytes().get(pos - 1).copied() };
            let after = lower.as_bytes().get(pos + token.len()).copied();
            let is_ident_boundary = |b: Option<u8>| {
                !b.is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == b'-' || ch == b'_')
            };
            let is_attr_or_safety = matches!(
                *token,
                "alertdialog" | "data-coldshelf-protected" | "quit-guard"
            );
            let is_tag_match = !matches!(before, Some(b'.' | b'#'))
                && is_ident_boundary(before)
                && is_ident_boundary(after);
            if is_attr_or_safety || is_tag_match {
                return Some(token);
            }
        }
    }
    None
}

fn is_global_selector(sel: &str) -> bool {
    matches!(sel.trim(), "*" | ":root" | "html" | "body")
}

fn scope_selector(sel: &str, scope_prefix: &str) -> String {
    let trimmed = sel.trim();
    if trimmed == ":root" || trimmed == "html" {
        return scope_prefix.to_owned();
    }
    if let Some(rest) = trimmed.strip_prefix(":root") {
        if rest.starts_with([' ', '>', '+', '~', '[', ':', '.']) {
            return format!("{scope_prefix}{rest}");
        }
    }
    if let Some(rest) = trimmed.strip_prefix("html") {
        if rest.starts_with([' ', '>', '+', '~', '[', ':', '.']) {
            return format!("{scope_prefix}{rest}");
        }
    }
    format!("{scope_prefix} {trimmed}")
}

fn is_safe_media_query(query: &str) -> bool {
    let lower = query.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    let mut word = String::new();
    let flush = |w: &str| -> bool {
        if w.is_empty() {
            return true;
        }
        if SAFE_MEDIA_TOKENS.contains(&w) {
            return true;
        }
        // Allow numeric lengths/ratios like 1280px, 60rem, 16, 9, 1.5
        if w.bytes().next().is_some_and(|b| b.is_ascii_digit()) {
            let trimmed_unit = w
                .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
            return matches!(
                trimmed_unit,
                "" | "px" | "rem" | "em" | "vw" | "vh" | "dpi" | "dppx"
            );
        }
        false
    };
    for ch in lower.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '.' {
            word.push(ch);
        } else {
            if !flush(&word) {
                return false;
            }
            word.clear();
            if !matches!(ch, ' ' | '\t' | '\n' | '\r' | '(' | ')' | ':' | '/' | ',' | '<' | '>' | '=') {
                return false;
            }
        }
    }
    flush(&word)
}

fn is_safe_ident(ident: &str) -> bool {
    !ident.is_empty()
        && ident.len() <= 64
        && ident
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn sanitize_urls(value: &str, state: &mut SanitizeState<'_>) -> Result<String, String> {
    let lower = value.to_ascii_lowercase();
    if lower.contains("image-set(") {
        return Err("image-set() is not supported in theme CSS.".to_owned());
    }
    let mut out = String::with_capacity(value.len());
    let mut cursor = 0usize;
    while let Some(rel_pos) = lower[cursor..].find("url(") {
        let abs_pos = cursor + rel_pos;
        out.push_str(&value[cursor..abs_pos]);
        let arg_start = abs_pos + 4;
        let Some(rel_end) = value[arg_start..].find(')') else {
            return Err("Theme CSS contains an unclosed url().".to_owned());
        };
        let raw_arg = value[arg_start..arg_start + rel_end].trim();
        let inner = raw_arg
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .or_else(|| raw_arg.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
            .unwrap_or(raw_arg)
            .trim();
        let inner_lower = inner.to_ascii_lowercase();
        let Some(asset_path) = inner.strip_prefix("theme-asset://") else {
            if inner_lower.starts_with("http:")
                || inner_lower.starts_with("https:")
                || inner_lower.starts_with("//")
                || inner_lower.starts_with("ftp:")
                || inner_lower.starts_with("ws:")
                || inner_lower.starts_with("wss:")
                || inner_lower.starts_with("file:")
                || inner_lower.starts_with("data:")
                || inner_lower.starts_with("blob:")
                || inner_lower.starts_with("asset:")
            {
                return Err(format!("External or disallowed URL '{inner}' in theme CSS."));
            }
            return Err(format!(
                "Theme CSS url('{inner}') must use 'theme-asset://<path>' referencing a declared asset."
            ));
        };
        if !state.permissions.custom_images {
            return Err(format!(
                "Theme CSS asset reference '{asset_path}' requires permissions.customImages = true."
            ));
        }
        let Some(asset) = state.declared_assets.get(asset_path) else {
            return Err(format!(
                "Theme CSS references undeclared asset '{asset_path}'."
            ));
        };
        if !matches!(asset.kind, ThemeAssetKind::Image | ThemeAssetKind::Icon) {
            return Err(format!(
                "Theme CSS url() asset '{asset_path}' must be an image or icon."
            ));
        }
        state.asset_refs.insert(asset_path.to_owned());
        out.push_str(&format!("url(\"theme-asset://{asset_path}\")"));
        cursor = arg_start + rel_end + 1;
    }
    out.push_str(&value[cursor..]);
    Ok(out)
}

fn rewrite_animation_value(value: &str, renamed: &BTreeMap<String, String>) -> String {
    if renamed.is_empty() {
        return value.to_owned();
    }
    let mut out = String::with_capacity(value.len());
    let mut word = String::new();
    let flush = |w: &str, dst: &mut String| {
        if let Some(prefixed) = renamed.get(w) {
            dst.push_str(prefixed);
        } else {
            dst.push_str(w);
        }
    };
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            word.push(ch);
        } else {
            flush(&word, &mut out);
            word.clear();
            out.push(ch);
        }
    }
    flush(&word, &mut out);
    out
}

fn sanitize_declaration(
    decl: &str,
    global_selector: bool,
    state: &mut SanitizeState<'_>,
) -> Result<Option<String>, String> {
    let Some((raw_prop, raw_val)) = decl.split_once(':') else {
        return Err(format!("Malformed CSS declaration '{decl}'."));
    };
    let raw_prop_trimmed = raw_prop.trim();
    let prop = if raw_prop_trimmed.starts_with("--") {
        raw_prop_trimmed.to_owned()
    } else {
        raw_prop_trimmed.to_ascii_lowercase()
    };
    let mut val = raw_val.trim().to_owned();
    if prop.is_empty() || val.is_empty() {
        return Ok(None);
    }

    let decl_lower = format!("{prop}: {}", val.to_ascii_lowercase());
    for pattern in FORBIDDEN_DECLARATION_PATTERNS {
        if decl_lower.contains(pattern) {
            return Err(format!("Forbidden CSS construct '{pattern}' in declaration '{prop}'."));
        }
    }
    if prop == "content" && val.to_ascii_lowercase().contains("url(") {
        return Err("CSS 'content' property may not use url().".to_owned());
    }

    val = sanitize_urls(&val, state)?;

    // Strip !important on layout-breaking properties targeting global selectors.
    let val_lower = val.to_ascii_lowercase();
    if global_selector
        && val_lower.contains("!important")
        && matches!(
            prop.as_str(),
            "display" | "visibility" | "opacity" | "pointer-events" | "z-index" | "position"
        )
    {
        if let Some(pos) = val_lower.rfind("!important") {
            val = val[..pos].trim().to_owned();
            state.warnings.push(format!(
                "Stripped '!important' from '{prop}' on global selector."
            ));
        }
    }

    // Clamp numeric z-index so themes cannot cover drawers/modals/quit guards.
    if prop == "z-index" {
        let cleaned = val.trim().to_ascii_lowercase();
        let has_important = cleaned.ends_with("!important");
        let num_part = cleaned.strip_suffix("!important").unwrap_or(&cleaned).trim();
        if let Ok(parsed) = num_part.parse::<i32>() {
            if parsed > MAX_CSS_Z_INDEX {
                val = if has_important {
                    format!("{MAX_CSS_Z_INDEX} !important")
                } else {
                    MAX_CSS_Z_INDEX.to_string()
                };
                state.warnings.push(format!(
                    "Clamped z-index {parsed} to {MAX_CSS_Z_INDEX} to keep safety dialogs accessible."
                ));
            } else if parsed < -10 {
                val = "-10".to_owned();
            }
        }
    }

    if prop == "animation" || prop == "animation-name" {
        state.used_animation = true;
        val = rewrite_animation_value(&val, &state.renamed_keyframes);
    }

    Ok(Some(format!("{prop}: {val};")))
}

fn collect_keyframe_names(src: &str, state: &mut SanitizeState<'_>) -> Result<(), String> {
    let mut i = 0;
    let bytes = src.as_bytes();
    while i < bytes.len() {
        let rest = &src[i..];
        let trimmed_offset = rest.len() - rest.trim_start().len();
        i += trimmed_offset;
        if i >= bytes.len() {
            break;
        }
        let slice = &src[i..];
        let Some(rel_brace) = slice.find('{') else {
            break;
        };
        let prelude = slice[..rel_brace].trim();
        let open_idx = i + rel_brace;
        let close_idx = find_matching_brace(src, open_idx)?;
        let lower = prelude.to_ascii_lowercase();
        if let Some(name_raw) = lower.strip_prefix("@keyframes") {
            let orig_name = prelude[prelude.len() - name_raw.len()..].trim();
            if !is_safe_ident(orig_name) {
                return Err(format!("Invalid @keyframes identifier '{orig_name}'."));
            }
            let prefixed = format!("{}-{orig_name}", state.keyframe_prefix);
            state
                .renamed_keyframes
                .insert(orig_name.to_owned(), prefixed);
        } else if lower.starts_with("@media")
            || lower.starts_with("@supports")
            || lower.starts_with("@container")
        {
            collect_keyframe_names(&src[open_idx + 1..close_idx], state)?;
        }
        i = close_idx + 1;
    }
    Ok(())
}

fn sanitize_rules(
    src: &str,
    depth: usize,
    in_keyframes: bool,
    state: &mut SanitizeState<'_>,
) -> Result<String, String> {
    if depth > 4 {
        return Err("Theme CSS exceeds maximum nesting depth of 4.".to_owned());
    }
    let mut out = String::new();
    let mut i = 0;
    let bytes = src.as_bytes();

    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let rest = &src[i..];

        // Detect top-level statement at-rules ending with ';' before '{'.
        let next_brace = rest.find('{');
        let next_semi = rest.find(';');
        if rest.starts_with('@')
            && next_semi.is_some_and(|s| next_brace.is_none_or(|b| s < b))
        {
            let stmt = rest[..next_semi.unwrap()].trim();
            let kw = stmt.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
            return Err(format!("CSS at-rule '{kw}' is not allowed in theme packages."));
        }

        let Some(rel_brace) = next_brace else {
            let tail = rest.trim();
            if !tail.is_empty() {
                return Err(format!("Unexpected trailing CSS content: '{tail}'."));
            }
            break;
        };
        let prelude = rest[..rel_brace].trim();
        let open_idx = i + rel_brace;
        let close_idx = find_matching_brace(src, open_idx)?;
        let body = &src[open_idx + 1..close_idx];
        i = close_idx + 1;

        if prelude.is_empty() {
            continue;
        }

        if prelude.starts_with('@') {
            let lower = prelude.to_ascii_lowercase();
            let kw = lower
                .split(|c: char| c.is_ascii_whitespace() || c == '(')
                .next()
                .unwrap_or("");
            if FORBIDDEN_AT_RULES.contains(&kw) {
                return Err(format!("CSS at-rule '{kw}' is not allowed in theme packages."));
            }
            match kw {
                "@keyframes" => {
                    let name = prelude["@keyframes".len()..].trim();
                    let prefixed = state
                        .renamed_keyframes
                        .get(name)
                        .cloned()
                        .ok_or_else(|| format!("Invalid @keyframes identifier '{name}'."))?;
                    let inner = sanitize_rules(body, depth + 1, true, state)?;
                    if !inner.is_empty() {
                        state.keyframe_count += 1;
                        out.push_str(&format!("@keyframes {prefixed} {{\n{inner}}}\n"));
                    }
                }
                "@media" => {
                    let query = prelude["@media".len()..].trim();
                    if !is_safe_media_query(query) {
                        return Err(format!(
                            "CSS @media query '{query}' is not permitted in theme packages."
                        ));
                    }
                    let inner = sanitize_rules(body, depth + 1, false, state)?;
                    if !inner.is_empty() {
                        out.push_str(&format!("@media {query} {{\n{inner}}}\n"));
                    }
                }
                "@supports" | "@container" => {
                    let inner = sanitize_rules(body, depth + 1, false, state)?;
                    if !inner.is_empty() {
                        out.push_str(&format!("{prelude} {{\n{inner}}}\n"));
                    }
                }
                _ => {
                    return Err(format!("Unsupported CSS at-rule '{kw}' in theme packages."));
                }
            }
            continue;
        }

        state.rule_count += 1;
        if state.rule_count > MAX_CSS_RULES {
            return Err(format!("Theme CSS exceeds maximum of {MAX_CSS_RULES} rules."));
        }

        if in_keyframes {
            let mut decls = Vec::new();
            for decl in split_declarations(body) {
                if let Some(clean) = sanitize_declaration(decl, false, state)? {
                    decls.push(clean);
                }
            }
            if !decls.is_empty() {
                out.push_str(&format!("  {prelude} {{ {} }}\n", decls.join(" ")));
            }
            continue;
        }

        let mut scoped_selectors = Vec::new();
        let mut any_global = false;
        for raw_sel in split_selectors(prelude) {
            if let Some(forbidden) = is_forbidden_selector(raw_sel) {
                return Err(format!(
                    "Theme CSS selector '{raw_sel}' targets protected element '{forbidden}'."
                ));
            }
            if is_global_selector(raw_sel) {
                any_global = true;
            }
            scoped_selectors.push(scope_selector(raw_sel, &state.scope_prefix));
        }
        if scoped_selectors.is_empty() {
            continue;
        }

        let mut decls = Vec::new();
        for decl in split_declarations(body) {
            if let Some(clean) = sanitize_declaration(decl, any_global, state)? {
                decls.push(clean);
            }
        }
        if !decls.is_empty() {
            out.push_str(&format!(
                "{} {{ {} }}\n",
                scoped_selectors.join(", "),
                decls.join(" ")
            ));
        }
    }

    Ok(out)
}

/// Sanitizes and scopes custom theme CSS to `:root[data-theme="<theme_id>"][data-code-theme="active"]`.
pub fn sanitize_and_scope_theme_css(
    raw_css: &str,
    theme_id: &str,
    declared_assets: &BTreeMap<String, ThemeAssetEntry>,
    permissions: &ThemePermissions,
) -> Result<CssSanitizeReport, String> {
    if raw_css.len() > MAX_THEME_CSS_BYTES {
        return Err(format!(
            "Theme CSS exceeds {} KiB limit.",
            MAX_THEME_CSS_BYTES / 1024
        ));
    }
    if raw_css.contains('\0') {
        return Err("Theme CSS contains NUL bytes.".to_owned());
    }
    let raw_lower = raw_css.to_ascii_lowercase();
    for forbidden in ["</style", "<!--", "-->"] {
        if raw_lower.contains(forbidden) {
            return Err(format!("Theme CSS contains forbidden token '{forbidden}'."));
        }
    }
    if !permissions.custom_css {
        return Err("Theme CSS requires permissions.customCss = true.".to_owned());
    }

    let stripped = strip_css_comments(raw_css)?;
    let hash = Sha256::digest(theme_id.as_bytes());
    let short_hash: String = hash[..4].iter().map(|b| format!("{b:02x}")).collect();
    let mut state = SanitizeState {
        scope_prefix: format!(":root[data-theme=\"{theme_id}\"][data-code-theme=\"active\"]"),
        keyframe_prefix: format!("cs-t-{short_hash}"),
        declared_assets,
        permissions,
        renamed_keyframes: BTreeMap::new(),
        asset_refs: BTreeSet::new(),
        warnings: Vec::new(),
        rule_count: 0,
        keyframe_count: 0,
        used_animation: false,
    };

    collect_keyframe_names(&stripped, &mut state)?;
    let mut sanitized_css = sanitize_rules(&stripped, 0, false, &mut state)?;

    if state.keyframe_count > 0 || state.used_animation {
        sanitized_css.push_str(&format!(
            ":root[data-motion=\"off\"] {} *, :root[data-motion=\"off\"] * {{ animation: none !important; transition: none !important; }}\n",
            state.scope_prefix
        ));
    }

    Ok(CssSanitizeReport {
        sanitized_css,
        rule_count: state.rule_count,
        keyframe_count: state.keyframe_count,
        asset_refs: state.asset_refs.into_iter().collect(),
        warnings: state.warnings,
    })
}
