//! `.cstheme` v2 package packing, verification, extraction, runtime loading, and SDK scaffolding.

use super::assets::{
    validate_asset_file, validate_background_spec, validate_font_face_decl,
    validate_package_rel_path,
};
use super::css::sanitize_and_scope_theme_css;
use super::sdk::{
    validate_component_decl, validate_declarative_component, validate_sandbox_iframe_component,
};
use super::signing::{sign_manifest_digest, verify_manifest_signature};
use super::types::{
    ThemeAssetEntry, ThemeAssetKind, ThemeComponentDecl, ThemeComponentMode, ThemePackageIntegrity,
    ThemePackageImportPreview, ThemePackageManifest, ThemePackageMeta, ThemePackageRuntimePayload,
    ThemePackageVerifyReport, ThemePermissions, ThemeRuntimeBackground, ThemeRuntimeComponent,
    ThemeRuntimeFontFace, ThemeStyleSpec, ThemeSurfaceTarget, ThemeTrustState, TrustedThemeKey,
    MAX_THEME_ASSETS, MAX_THEME_COMPONENTS, MAX_THEME_FONT_FACES,
    MAX_THEME_PACKAGE_COMPRESSED_BYTES, MAX_THEME_PACKAGE_ENTRIES,
    MAX_THEME_PACKAGE_UNCOMPRESSED_BYTES, MAX_THEME_VIDEOS, THEME_PACKAGE_FORMAT_VERSION,
    THEME_PACKAGE_MAGIC,
};
use super::{
    assign_custom_theme_id, validate_custom_theme, validate_text_field, validate_theme_tokens,
    CustomTheme, MAX_CUSTOM_THEMES, MAX_THEME_AUTHOR_LEN, MAX_THEME_NAME_LEN, THEME_FILE_FORMAT,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Fully verified `.cstheme` v2 package held in memory prior to atomic extraction.
#[derive(Debug, Clone)]
pub struct ParsedThemePackage {
    pub preview: ThemePackageImportPreview,
    pub manifest: ThemePackageManifest,
    pub files: BTreeMap<String, Vec<u8>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CanonicalPackagePayload<'a> {
    format: &'a str,
    format_version: u32,
    name: &'a str,
    version: &'a str,
    author: Option<&'a str>,
    description: Option<&'a str>,
    license: Option<&'a str>,
    min_app_version: Option<&'a str>,
    surfaces: &'a [ThemeSurfaceTarget],
    tokens: &'a super::ThemeTokens,
    permissions: &'a ThemePermissions,
    style: Option<&'a ThemeStyleSpec>,
    assets: &'a [ThemeAssetEntry],
    components: &'a [ThemeComponentDecl],
    file_hashes: BTreeMap<&'a str, &'a str>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn compute_manifest_digest(
    manifest: &ThemePackageManifest,
    file_hashes: &BTreeMap<String, String>,
) -> Result<String, String> {
    let borrowed: BTreeMap<&str, &str> = file_hashes
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let payload = CanonicalPackagePayload {
        format: &manifest.format,
        format_version: manifest.format_version,
        name: &manifest.name,
        version: &manifest.version,
        author: manifest.author.as_deref(),
        description: manifest.description.as_deref(),
        license: manifest.license.as_deref(),
        min_app_version: manifest.min_app_version.as_deref(),
        surfaces: &manifest.surfaces,
        tokens: &manifest.tokens,
        permissions: &manifest.permissions,
        style: manifest.style.as_ref(),
        assets: &manifest.assets,
        components: &manifest.components,
        file_hashes: borrowed,
    };
    let bytes = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    Ok(sha256_hex(&bytes))
}

fn validate_semver_like(label: &str, value: &str) -> Result<(), String> {
    validate_text_field(label, value, 32)?;
    if !value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
    {
        return Err(format!("Theme {label} '{value}' contains invalid characters."));
    }
    Ok(())
}

struct ValidatedBundleDetails {
    contrast: super::ThemeContrastReport,
    sanitized_css: String,
    css_rule_count: usize,
    css_keyframe_count: usize,
    css_warnings: Vec<String>,
    runtime_components: Vec<ThemeRuntimeComponent>,
    total_size_bytes: u64,
    file_hashes: BTreeMap<String, String>,
}

fn validate_manifest_and_files(
    manifest: &ThemePackageManifest,
    files: &BTreeMap<String, Vec<u8>>,
    theme_id: &str,
) -> Result<ValidatedBundleDetails, String> {
    if manifest.format != THEME_FILE_FORMAT {
        return Err("Package manifest format must be 'coldshelf-theme'.".to_owned());
    }
    if manifest.format_version != THEME_PACKAGE_FORMAT_VERSION {
        return Err(format!(
            "Unsupported theme package version {} (expected {THEME_PACKAGE_FORMAT_VERSION}).",
            manifest.format_version
        ));
    }
    validate_text_field("name", &manifest.name, MAX_THEME_NAME_LEN)?;
    validate_semver_like("version", &manifest.version)?;
    if let Some(author) = &manifest.author {
        validate_text_field("author", author, MAX_THEME_AUTHOR_LEN)?;
    }
    if let Some(desc) = &manifest.description {
        validate_text_field("description", desc, 240)?;
    }
    if let Some(license) = &manifest.license {
        validate_text_field("license", license, 48)?;
    }
    if let Some(min_ver) = &manifest.min_app_version {
        validate_semver_like("minAppVersion", min_ver)?;
    }
    if manifest.surfaces.is_empty() {
        return Err("Theme package must declare at least one surface (desktop or console).".to_owned());
    }
    let contrast = validate_theme_tokens(&manifest.tokens)?;

    if manifest.assets.len() > MAX_THEME_ASSETS {
        return Err(format!("Theme package exceeds maximum of {MAX_THEME_ASSETS} assets."));
    }
    if manifest.components.len() > MAX_THEME_COMPONENTS {
        return Err(format!(
            "Theme package exceeds maximum of {MAX_THEME_COMPONENTS} components."
        ));
    }

    let mut expected_paths = BTreeSet::new();
    expected_paths.insert("theme.json".to_owned());

    let mut file_hashes = BTreeMap::new();
    let mut total_size_bytes = 0u64;

    // Validate assets.
    let mut declared_assets = BTreeMap::new();
    let mut video_count = 0usize;
    for asset in &manifest.assets {
        validate_package_rel_path(&asset.path)?;
        if !expected_paths.insert(asset.path.clone()) {
            return Err(format!("Duplicate asset path '{}' in manifest.", asset.path));
        }
        let bytes = files
            .get(&asset.path)
            .ok_or_else(|| format!("Declared asset '{}' is missing from package.", asset.path))?;
        let canonical_mime = validate_asset_file(&asset.path, asset.kind, bytes, &manifest.permissions)?;
        if asset.kind == ThemeAssetKind::Video {
            video_count += 1;
            if video_count > MAX_THEME_VIDEOS {
                return Err(format!(
                    "Theme package exceeds maximum of {MAX_THEME_VIDEOS} video assets."
                ));
            }
        }
        if asset.mime != canonical_mime {
            return Err(format!(
                "Asset '{}' declared mime '{}' does not match detected '{canonical_mime}'.",
                asset.path, asset.mime
            ));
        }
        if asset.size_bytes != bytes.len() as u64 {
            return Err(format!(
                "Asset '{}' declared sizeBytes ({}) does not match actual ({}).",
                asset.path,
                asset.size_bytes,
                bytes.len()
            ));
        }
        let digest = sha256_hex(bytes);
        if !asset.sha256.eq_ignore_ascii_case(&digest) {
            return Err(format!(
                "Asset '{}' SHA-256 mismatch; file may be modified or corrupted.",
                asset.path
            ));
        }
        total_size_bytes = total_size_bytes.saturating_add(bytes.len() as u64);
        file_hashes.insert(asset.path.clone(), digest);
        declared_assets.insert(asset.path.clone(), asset.clone());
    }

    // Validate optional style.css, font faces, and background.
    let mut sanitized_css = String::new();
    let mut css_rule_count = 0usize;
    let mut css_keyframe_count = 0usize;
    let mut css_warnings = Vec::new();
    if let Some(style) = &manifest.style {
        if style.entry != "style.css" {
            return Err("Theme style.entry must be 'style.css'.".to_owned());
        }
        if !manifest.permissions.custom_css {
            return Err("style block requires permissions.customCss = true.".to_owned());
        }
        if !expected_paths.insert(style.entry.clone()) {
            return Err("Duplicate 'style.css' declaration.".to_owned());
        }
        let css_bytes = files
            .get(&style.entry)
            .ok_or_else(|| "Declared 'style.css' is missing from package.".to_owned())?;
        let css_text = std::str::from_utf8(css_bytes)
            .map_err(|_| "'style.css' is not valid UTF-8.".to_owned())?;
        let report =
            sanitize_and_scope_theme_css(css_text, theme_id, &declared_assets, &manifest.permissions)?;
        sanitized_css = report.sanitized_css;
        css_rule_count = report.rule_count;
        css_keyframe_count = report.keyframe_count;
        css_warnings = report.warnings;
        total_size_bytes = total_size_bytes.saturating_add(css_bytes.len() as u64);
        file_hashes.insert(style.entry.clone(), sha256_hex(css_bytes));

        if style.font_faces.len() > MAX_THEME_FONT_FACES {
            return Err(format!(
                "Theme package exceeds maximum of {MAX_THEME_FONT_FACES} fontFaces."
            ));
        }
        for face in &style.font_faces {
            if !manifest.permissions.custom_fonts {
                return Err("style.fontFaces requires permissions.customFonts = true.".to_owned());
            }
            validate_font_face_decl(face, &declared_assets)?;
        }
        if let Some(bg) = &style.background {
            validate_background_spec(bg, &declared_assets, &manifest.permissions)?;
        }
    }

    // Validate SDK components.
    let mut seen_component_ids = BTreeSet::new();
    let mut runtime_components = Vec::with_capacity(manifest.components.len());
    for decl in &manifest.components {
        validate_component_decl(decl, &manifest.permissions)?;
        if !seen_component_ids.insert(decl.id.as_str()) {
            return Err(format!("Duplicate component id '{}' in manifest.", decl.id));
        }
        if !expected_paths.insert(decl.entry.clone()) {
            return Err(format!("Duplicate component entry path '{}'.", decl.entry));
        }
        let comp_bytes = files
            .get(&decl.entry)
            .ok_or_else(|| format!("Component entry '{}' is missing from package.", decl.entry))?;
        let digest = sha256_hex(comp_bytes);
        if !decl.sha256.eq_ignore_ascii_case(&digest) {
            return Err(format!(
                "Component '{}' SHA-256 mismatch; file may be modified or corrupted.",
                decl.id
            ));
        }
        let (declarative_tree, sandbox_html) = match decl.mode {
            ThemeComponentMode::Declarative => (
                Some(validate_declarative_component(
                    comp_bytes,
                    decl,
                    &declared_assets,
                    &manifest.permissions,
                )?),
                None,
            ),
            ThemeComponentMode::SandboxIframe => {
                let html = validate_sandbox_iframe_component(comp_bytes, decl)?;
                let doc = super::sdk::build_sandbox_component_document(
                    theme_id,
                    &decl.id,
                    &html,
                    true,
                );
                (None, Some(doc))
            }
        };
        total_size_bytes = total_size_bytes.saturating_add(comp_bytes.len() as u64);
        file_hashes.insert(decl.entry.clone(), digest);
        runtime_components.push(ThemeRuntimeComponent {
            id: decl.id.clone(),
            name: decl.name.clone(),
            slot: decl.slot,
            mode: decl.mode,
            height_px: decl.height_px,
            data_scopes: decl.data_scopes.clone(),
            declarative_tree,
            sandbox_html,
            entry_path: decl.entry.clone(),
        });
    }

    // Ensure zero undeclared files exist in the package.
    for present in files.keys() {
        if !expected_paths.contains(present) {
            return Err(format!(
                "Package contains undeclared file '{present}'; only manifest-listed files are permitted."
            ));
        }
    }

    Ok(ValidatedBundleDetails {
        contrast,
        sanitized_css,
        css_rule_count,
        css_keyframe_count,
        css_warnings,
        runtime_components,
        total_size_bytes,
        file_hashes,
    })
}

/// Strictly inspects and verifies `.cstheme` v2 package bytes without writing to disk.
pub fn inspect_theme_package_bytes(
    bytes: &[u8],
    source_path: &str,
    existing: &[CustomTheme],
    trusted_keys: &[TrustedThemeKey],
) -> Result<ParsedThemePackage, String> {
    if bytes.len() > MAX_THEME_PACKAGE_COMPRESSED_BYTES {
        return Err(format!(
            "Theme package exceeds {} MiB compressed limit.",
            MAX_THEME_PACKAGE_COMPRESSED_BYTES / (1024 * 1024)
        ));
    }
    let Some(compressed) = bytes.strip_prefix(THEME_PACKAGE_MAGIC) else {
        return Err("File is not a ColdShelf v2 theme package (.cstheme).".to_owned());
    };

    // Bounded Zstd decompression to defeat compression bombs.
    let decoder = zstd::stream::read::Decoder::new(compressed)
        .map_err(|e| format!("Failed to decode theme package compression: {e}"))?;
    let mut tar_bytes = Vec::new();
    decoder
        .take(MAX_THEME_PACKAGE_UNCOMPRESSED_BYTES + 1)
        .read_to_end(&mut tar_bytes)
        .map_err(|e| format!("Failed to decompress theme package: {e}"))?;
    if tar_bytes.len() as u64 > MAX_THEME_PACKAGE_UNCOMPRESSED_BYTES {
        return Err(format!(
            "Theme package exceeds {} MiB decompressed limit.",
            MAX_THEME_PACKAGE_UNCOMPRESSED_BYTES / (1024 * 1024)
        ));
    }

    let mut archive = tar::Archive::new(std::io::Cursor::new(&tar_bytes));
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for entry_res in archive
        .entries()
        .map_err(|e| format!("Invalid theme package tar stream: {e}"))?
    {
        if files.len() >= MAX_THEME_PACKAGE_ENTRIES {
            return Err(format!(
                "Theme package exceeds maximum of {MAX_THEME_PACKAGE_ENTRIES} entries."
            ));
        }
        let mut entry = entry_res.map_err(|e| format!("Corrupt tar entry in package: {e}"))?;
        let entry_type = entry.header().entry_type();
        if !entry_type.is_file() {
            return Err(
                "Theme package contains a non-regular entry (symlink, directory, or device)."
                    .to_owned(),
            );
        }
        let raw_path = entry
            .path()
            .map_err(|e| format!("Invalid entry path in theme package: {e}"))?
            .to_string_lossy()
            .into_owned();
        let rel = validate_package_rel_path(&raw_path)?;
        if files.contains_key(&rel) {
            return Err(format!("Duplicate entry '{rel}' in theme package."));
        }
        let mut content = Vec::new();
        entry
            .read_to_end(&mut content)
            .map_err(|e| format!("Failed reading '{rel}' from theme package: {e}"))?;
        files.insert(rel, content);
    }

    let manifest_bytes = files
        .get("theme.json")
        .ok_or_else(|| "Theme package is missing 'theme.json'.".to_owned())?;
    let manifest_text = std::str::from_utf8(manifest_bytes)
        .map_err(|_| "Package 'theme.json' is not valid UTF-8.".to_owned())?;
    let manifest: ThemePackageManifest = serde_json::from_str(manifest_text)
        .map_err(|e| format!("Package 'theme.json' does not match v2 schema: {e}"))?;

    if manifest.integrity.algorithm != "sha256" {
        return Err("Package integrity algorithm must be 'sha256'.".to_owned());
    }

    let (theme_id, replaces_existing) = assign_custom_theme_id(&manifest.name, existing);
    if !replaces_existing && existing.len() >= MAX_CUSTOM_THEMES {
        return Err(format!("At most {MAX_CUSTOM_THEMES} custom themes can be saved."));
    }

    let details = validate_manifest_and_files(&manifest, &files, &theme_id)?;
    let computed_digest = compute_manifest_digest(&manifest, &details.file_hashes)?;
    if !manifest
        .integrity
        .manifest_digest
        .eq_ignore_ascii_case(&computed_digest)
    {
        return Err("Theme package integrity digest mismatch; package was modified or damaged.".to_owned());
    }

    let (trust_state, signer_key_id, signer_public_key) = match &manifest.integrity.signature {
        Some(sig) => {
            let trust = verify_manifest_signature(sig, &computed_digest, trusted_keys)?;
            (trust, Some(sig.key_id.clone()), Some(sig.public_key.clone()))
        }
        None => (ThemeTrustState::UnsignedIntegrityOnly, None, None),
    };

    let package_meta = ThemePackageMeta {
        format_version: THEME_PACKAGE_FORMAT_VERSION,
        version: manifest.version.clone(),
        description: manifest.description.clone(),
        license: manifest.license.clone(),
        surfaces: manifest.surfaces.clone(),
        permissions: manifest.permissions,
        trust_state,
        signer_key_id: signer_key_id.clone(),
        signer_public_key: signer_public_key.clone(),
        has_custom_css: manifest.style.is_some(),
        asset_count: manifest.assets.len(),
        component_count: manifest.components.len(),
        total_size_bytes: details.total_size_bytes,
        package_digest: computed_digest,
    };
    let theme = CustomTheme {
        id: theme_id,
        name: manifest.name.clone(),
        author: manifest.author.clone(),
        tokens: manifest.tokens.clone(),
        package: Some(package_meta),
    };
    validate_custom_theme(&theme)?;

    Ok(ParsedThemePackage {
        preview: ThemePackageImportPreview {
            source_path: source_path.to_owned(),
            theme,
            contrast: details.contrast,
            replaces_existing,
            css_rule_count: details.css_rule_count,
            css_keyframe_count: details.css_keyframe_count,
            css_warnings: details.css_warnings,
            assets: manifest.assets.clone(),
            components: manifest.components.clone(),
            trust_state,
            signer_key_id,
            signer_public_key,
        },
        manifest,
        files,
    })
}

/// Validates and packs a theme source directory into a signed or unsigned `.cstheme` v2 file.
pub fn pack_theme_directory(
    source_dir: &Path,
    output_file: &Path,
    signing_key_pkcs8_b64: Option<&str>,
) -> Result<ThemePackageVerifyReport, String> {
    if !source_dir.is_dir() {
        return Err(format!("Source directory '{}' does not exist.", source_dir.display()));
    }
    let manifest_path = source_dir.join("theme.json");
    let raw_manifest = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("Failed reading '{}': {e}", manifest_path.display()))?;
    let mut manifest: ThemePackageManifest = serde_json::from_str(&raw_manifest)
        .map_err(|e| format!("Invalid theme.json: {e}"))?;

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut declared_paths: Vec<String> = Vec::new();

    if let Some(style) = &manifest.style {
        declared_paths.push(style.entry.clone());
    }
    for asset in &manifest.assets {
        declared_paths.push(asset.path.clone());
    }
    for comp in &manifest.components {
        declared_paths.push(comp.entry.clone());
    }

    for rel in declared_paths {
        validate_package_rel_path(&rel)?;
        let disk_path = source_dir.join(&rel);
        let meta = fs::symlink_metadata(&disk_path)
            .map_err(|e| format!("Missing declared file '{rel}': {e}"))?;
        if !meta.file_type().is_file() {
            return Err(format!("Declared file '{rel}' is not a regular file."));
        }
        let data = fs::read(&disk_path)
            .map_err(|e| format!("Failed reading declared file '{rel}': {e}"))?;
        files.insert(rel, data);
    }

    // Populate computed asset MIME/sizes/hashes and component hashes before final validation.
    for asset in &mut manifest.assets {
        let data = files
            .get(&asset.path)
            .ok_or_else(|| format!("Asset '{}' missing.", asset.path))?;
        asset.mime = validate_asset_file(&asset.path, asset.kind, data, &manifest.permissions)?;
        asset.size_bytes = data.len() as u64;
        asset.sha256 = sha256_hex(data);
    }
    for comp in &mut manifest.components {
        let data = files
            .get(&comp.entry)
            .ok_or_else(|| format!("Component '{}' missing.", comp.entry))?;
        comp.sha256 = sha256_hex(data);
    }

    let temp_id = assign_custom_theme_id(&manifest.name, &[]).0;
    let dummy_manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    files.insert("theme.json".to_owned(), dummy_manifest_bytes);
    let details = validate_manifest_and_files(&manifest, &files, &temp_id)?;
    let digest = compute_manifest_digest(&manifest, &details.file_hashes)?;
    let signature = match signing_key_pkcs8_b64 {
        Some(key) => Some(sign_manifest_digest(key, &digest)?),
        None => None,
    };
    let trust_state = if signature.is_some() {
        ThemeTrustState::SignedUntrustedKey
    } else {
        ThemeTrustState::UnsignedIntegrityOnly
    };
    let signer_key_id = signature.as_ref().map(|s| s.key_id.clone());

    manifest.integrity = ThemePackageIntegrity {
        algorithm: "sha256".to_owned(),
        manifest_digest: digest.clone(),
        signature,
    };
    let final_manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    files.insert("theme.json".to_owned(), final_manifest_bytes);

    // Build deterministic GNU tar inside Zstd stream.
    let mut tar_buf = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar_buf);
        for (rel, data) in &files {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_mtime(0);
            header.set_cksum();
            builder
                .append_data(&mut header, rel, data.as_slice())
                .map_err(|e| format!("Failed writing '{rel}' into package: {e}"))?;
        }
        builder.finish().map_err(|e| e.to_string())?;
    }
    let compressed =
        zstd::encode_all(std::io::Cursor::new(&tar_buf), 6).map_err(|e| e.to_string())?;
    if compressed.len() + THEME_PACKAGE_MAGIC.len() > MAX_THEME_PACKAGE_COMPRESSED_BYTES {
        return Err(format!(
            "Packed theme exceeds {} MiB compressed limit.",
            MAX_THEME_PACKAGE_COMPRESSED_BYTES / (1024 * 1024)
        ));
    }

    if let Some(parent) = output_file.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut temp = tempfile::NamedTempFile::new_in(
        output_file
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new(".")),
    )
    .map_err(|e| e.to_string())?;
    temp.write_all(THEME_PACKAGE_MAGIC).map_err(|e| e.to_string())?;
    temp.write_all(&compressed).map_err(|e| e.to_string())?;
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    temp.persist(output_file)
        .map_err(|e| format!("Failed writing '{}': {}", output_file.display(), e.error))?;

    Ok(ThemePackageVerifyReport {
        name: manifest.name,
        version: manifest.version,
        author: manifest.author,
        trust_state,
        signer_key_id,
        permissions: manifest.permissions,
        contrast: details.contrast,
        css_rule_count: details.css_rule_count,
        css_keyframe_count: details.css_keyframe_count,
        css_warnings: details.css_warnings,
        asset_count: manifest.assets.len(),
        component_count: manifest.components.len(),
        total_size_bytes: details.total_size_bytes,
        manifest_digest: digest,
    })
}

/// Atomically extracts a previously verified package into `<themes_root>/<theme_id>/`.
pub fn extract_verified_theme_package(
    parsed: &ParsedThemePackage,
    themes_root: &Path,
) -> Result<PathBuf, String> {
    let theme_id = &parsed.preview.theme.id;
    fs::create_dir_all(themes_root).map_err(|e| e.to_string())?;
    let staging = tempfile::TempDir::new_in(themes_root).map_err(|e| e.to_string())?;
    for (rel, data) in &parsed.files {
        validate_package_rel_path(rel)?;
        let dst = staging.path().join(rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&dst, data).map_err(|e| e.to_string())?;
    }

    let final_dir = themes_root.join(theme_id);
    if final_dir.exists() {
        let backup = themes_root.join(format!(".replace-bak-{}-{}", theme_id, uuid::Uuid::new_v4()));
        fs::rename(&final_dir, &backup).map_err(|e| e.to_string())?;
        let stage_path = staging.keep();
        if let Err(err) = fs::rename(&stage_path, &final_dir) {
            let _ = fs::rename(&backup, &final_dir);
            let _ = fs::remove_dir_all(&stage_path);
            return Err(format!("Failed installing theme package: {err}"));
        }
        let _ = fs::remove_dir_all(&backup);
    } else {
        let stage_path = staging.keep();
        if let Err(err) = fs::rename(&stage_path, &final_dir) {
            let _ = fs::remove_dir_all(&stage_path);
            return Err(format!("Failed installing theme package: {err}"));
        }
    }
    Ok(final_dir)
}

fn read_installed_theme_files(
    theme_dir: &Path,
) -> Result<(ThemePackageManifest, BTreeMap<String, Vec<u8>>), String> {
    let meta = fs::symlink_metadata(theme_dir)
        .map_err(|e| format!("Installed theme directory missing: {e}"))?;
    if !meta.file_type().is_dir() {
        return Err("Installed theme path is not a directory.".to_owned());
    }
    let manifest_path = theme_dir.join("theme.json");
    let manifest_meta = fs::symlink_metadata(&manifest_path)
        .map_err(|e| format!("Installed theme.json missing: {e}"))?;
    if !manifest_meta.file_type().is_file() {
        return Err("Installed theme.json is not a regular file.".to_owned());
    }
    let manifest_bytes = fs::read(&manifest_path).map_err(|e| e.to_string())?;
    let manifest_text =
        std::str::from_utf8(&manifest_bytes).map_err(|_| "Installed theme.json is not UTF-8.".to_owned())?;
    let manifest: ThemePackageManifest =
        serde_json::from_str(manifest_text).map_err(|e| format!("Invalid installed theme.json: {e}"))?;

    let mut files = BTreeMap::new();
    files.insert("theme.json".to_owned(), manifest_bytes);

    for entry in walkdir::WalkDir::new(theme_dir).follow_links(false) {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.path() == theme_dir {
            continue;
        }
        let ft = entry.file_type();
        if ft.is_symlink() {
            return Err("Installed theme directory contains a forbidden symlink.".to_owned());
        }
        if ft.is_dir() {
            continue;
        }
        if !ft.is_file() {
            return Err("Installed theme directory contains a non-regular entry.".to_owned());
        }
        let rel = entry
            .path()
            .strip_prefix(theme_dir)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        if rel == "theme.json" {
            continue;
        }
        validate_package_rel_path(&rel)?;
        let bytes = fs::read(entry.path()).map_err(|e| e.to_string())?;
        files.insert(rel, bytes);
    }
    Ok((manifest, files))
}

/// Re-verifies every file on disk for an installed `.cstheme` package and returns its runtime payload.
pub fn load_verified_installed_theme_runtime(
    theme_id: &str,
    themes_root: &Path,
) -> Result<ThemePackageRuntimePayload, String> {
    if !super::is_valid_custom_id(theme_id) {
        return Err(format!("Invalid theme id '{theme_id}'."));
    }
    let theme_dir = themes_root.join(theme_id);
    let (manifest, files) = read_installed_theme_files(&theme_dir)?;
    let details = validate_manifest_and_files(&manifest, &files, theme_id)?;
    let computed_digest = compute_manifest_digest(&manifest, &details.file_hashes)?;
    if !manifest
        .integrity
        .manifest_digest
        .eq_ignore_ascii_case(&computed_digest)
    {
        return Err("Installed theme integrity digest mismatch; package files were modified.".to_owned());
    }
    if let Some(sig) = &manifest.integrity.signature {
        // Re-verify signature math on load (trust classification isn't required to reject tampered bytes).
        verify_manifest_signature(sig, &computed_digest, &[])?;
    }

    let mut asset_file_paths = BTreeMap::new();
    for asset in &manifest.assets {
        let abs = theme_dir.join(&asset.path);
        asset_file_paths.insert(asset.path.clone(), abs.to_string_lossy().into_owned());
    }

    let mut font_faces = Vec::new();
    let mut background = None;
    if let Some(style) = &manifest.style {
        for decl in &style.font_faces {
            if let Some(asset) = manifest.assets.iter().find(|a| a.path == decl.asset_path) {
                let abs = theme_dir.join(&asset.path);
                font_faces.push(ThemeRuntimeFontFace {
                    family: decl.family.clone(),
                    asset_path: decl.asset_path.clone(),
                    file_path: abs.to_string_lossy().into_owned(),
                    mime: asset.mime.clone(),
                    weight: decl.weight.clone().unwrap_or_else(|| "400".to_owned()),
                    style: decl.style.clone().unwrap_or_else(|| "normal".to_owned()),
                });
            }
        }
        if let Some(bg) = &style.background {
            if let Some(asset) = manifest.assets.iter().find(|a| a.path == bg.asset_path) {
                let abs = theme_dir.join(&asset.path);
                background = Some(ThemeRuntimeBackground {
                    kind: bg.kind,
                    asset_path: bg.asset_path.clone(),
                    file_path: abs.to_string_lossy().into_owned(),
                    mime: asset.mime.clone(),
                    opacity: bg.opacity,
                    blur_px: bg.blur_px,
                    surfaces: bg.surfaces.clone(),
                });
            }
        }
    }

    Ok(ThemePackageRuntimePayload {
        theme_id: theme_id.to_owned(),
        sanitized_css: details.sanitized_css,
        asset_file_paths,
        font_faces,
        background,
        components: details.runtime_components,
        warnings: details.css_warnings,
    })
}

/// Reads and re-verifies a single sandboxed HTML component from disk for the `coldshelf-sdk://` protocol.
pub fn load_verified_sandbox_component_html(
    theme_id: &str,
    component_id: &str,
    themes_root: &Path,
) -> Result<String, String> {
    if !super::is_valid_custom_id(theme_id) {
        return Err("Invalid theme id.".to_owned());
    }
    let theme_dir = themes_root.join(theme_id);
    let (manifest, files) = read_installed_theme_files(&theme_dir)?;
    let details = validate_manifest_and_files(&manifest, &files, theme_id)?;
    let computed_digest = compute_manifest_digest(&manifest, &details.file_hashes)?;
    if !manifest
        .integrity
        .manifest_digest
        .eq_ignore_ascii_case(&computed_digest)
    {
        return Err("Installed theme integrity digest mismatch.".to_owned());
    }
    if let Some(sig) = &manifest.integrity.signature {
        verify_manifest_signature(sig, &computed_digest, &[])?;
    }
    let decl = manifest
        .components
        .iter()
        .find(|c| c.id == component_id && c.mode == ThemeComponentMode::SandboxIframe)
        .ok_or_else(|| "Sandboxed component not found.".to_owned())?;
    let raw_bytes = files
        .get(&decl.entry)
        .ok_or_else(|| "Component HTML file missing.".to_owned())?;
    let html = validate_sandbox_iframe_component(raw_bytes, decl)?;
    Ok(super::sdk::build_sandbox_component_document(
        theme_id,
        &decl.id,
        &html,
        true,
    ))
}

/// Scaffolds a valid, ready-to-pack `.cstheme` v2 SDK starter directory.
pub fn scaffold_theme_package_dir(
    dest_dir: &Path,
    name: &str,
    author: Option<&str>,
    with_component: bool,
) -> Result<(), String> {
    validate_text_field("name", name, MAX_THEME_NAME_LEN)?;
    if let Some(a) = author {
        validate_text_field("author", a, MAX_THEME_AUTHOR_LEN)?;
    }
    fs::create_dir_all(dest_dir.join("assets/icons")).map_err(|e| e.to_string())?;
    if with_component {
        fs::create_dir_all(dest_dir.join("components")).map_err(|e| e.to_string())?;
    }

    let emblem_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#38bdf8" stroke-width="2">
  <rect x="3" y="3" width="18" height="18" rx="3"/>
  <path d="M8 12h8M12 8v8"/>
</svg>
"##;
    let svg_path = dest_dir.join("assets/icons/emblem.svg");
    fs::write(&svg_path, emblem_svg).map_err(|e| e.to_string())?;

    let css = r#":root {
  --cs-starter-glow: rgba(56, 189, 248, 0.25);
}

.cold-ambient-wash {
  background: radial-gradient(800px 280px at 50% 0%, var(--cs-starter-glow), transparent 74%);
}

@keyframes pulse-border {
  0%, 100% { border-color: rgba(56, 189, 248, 0.25); }
  50% { border-color: rgba(56, 189, 248, 0.55); }
}

.game-poster-card[data-focused="true"] {
  animation: pulse-border 3.2s ease-in-out infinite;
}
"#;
    fs::write(dest_dir.join("style.css"), css).map_err(|e| e.to_string())?;

    let mut assets = vec![ThemeAssetEntry {
        path: "assets/icons/emblem.svg".to_owned(),
        kind: ThemeAssetKind::Icon,
        mime: "image/svg+xml".to_owned(),
        size_bytes: emblem_svg.len() as u64,
        sha256: sha256_hex(emblem_svg.as_bytes()),
    }];
    let _ = &mut assets;

    let mut components = Vec::new();
    if with_component {
        let banner_json = serde_json::to_string_pretty(&serde_json::json!({
            "sdkVersion": 1,
            "root": {
                "kind": "row",
                "gapPx": 10,
                "align": "center",
                "paddingPx": 8,
                "children": [
                    { "kind": "image", "assetPath": "assets/icons/emblem.svg", "alt": "Theme Emblem", "widthPx": 20, "heightPx": 20 },
                    { "kind": "badge", "label": "{{theme.name}}", "tone": "accent" },
                    { "kind": "text", "value": "{{library.totalGames}} games in library", "tone": "muted", "size": "xs" },
                    { "kind": "spacer", "flex": true },
                    { "kind": "text", "value": "{{focused.title}}", "size": "xs", "weight": "semibold", "mono": true }
                ]
            }
        }))
        .map_err(|e| e.to_string())?;
        fs::write(dest_dir.join("components/vault-banner.json"), &banner_json)
            .map_err(|e| e.to_string())?;
        components.push(ThemeComponentDecl {
            id: "vault-banner".to_owned(),
            name: "Vault Status Banner".to_owned(),
            slot: super::types::ThemeComponentSlot::LibraryHeader,
            mode: ThemeComponentMode::Declarative,
            entry: "components/vault-banner.json".to_owned(),
            height_px: 48,
            sha256: sha256_hex(banner_json.as_bytes()),
            data_scopes: vec![
                super::types::ThemeSdkDataScope::ThemeTokens,
                super::types::ThemeSdkDataScope::LibrarySummary,
                super::types::ThemeSdkDataScope::FocusedGame,
            ],
        });
    }

    let manifest = ThemePackageManifest {
        format: THEME_FILE_FORMAT.to_owned(),
        format_version: THEME_PACKAGE_FORMAT_VERSION,
        name: name.to_owned(),
        version: "1.0.0".to_owned(),
        author: author.map(str::to_owned),
        description: Some("Starter code-based theme package for ColdShelf.".to_owned()),
        license: Some("MIT".to_owned()),
        min_app_version: None,
        surfaces: vec![ThemeSurfaceTarget::Desktop, ThemeSurfaceTarget::Console],
        tokens: super::ThemeTokens {
            accent: "#38bdf8".to_owned(),
            surface_base: "#070b14".to_owned(),
            surface_panel: "#0d1424".to_owned(),
            surface_plate: "#141d30".to_owned(),
            text_primary: "#e2e8f0".to_owned(),
            text_muted: "#94a3b8".to_owned(),
            focus_ring: "#38bdf8".to_owned(),
            console_focus: "#7dd3fc".to_owned(),
        },
        permissions: ThemePermissions {
            custom_css: true,
            custom_fonts: false,
            custom_images: true,
            custom_video: false,
            sandbox_components: with_component,
        },
        style: Some(ThemeStyleSpec {
            entry: "style.css".to_owned(),
            font_faces: Vec::new(),
            background: None,
        }),
        assets,
        components,
        integrity: ThemePackageIntegrity {
            algorithm: "sha256".to_owned(),
            manifest_digest: String::new(),
            signature: None,
        },
    };
    let manifest_json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    fs::write(dest_dir.join("theme.json"), format!("{manifest_json}\n"))
        .map_err(|e| e.to_string())?;

    let readme = format!(
        "# {name}\n\nColdShelf `.cstheme` v2 SDK starter package.\n\n## Commands\n\n- Generate a signing key: `coldshelf theme keygen --out theme-key.json`\n- Pack signed package: `coldshelf theme pack . --output theme.cstheme --sign-key theme-key.json`\n- Verify package: `coldshelf theme verify theme.cstheme`\n- Inspect SDK schema: `coldshelf theme sdk-schema`\n"
    );
    fs::write(dest_dir.join("README.md"), readme).map_err(|e| e.to_string())?;
    Ok(())
}
