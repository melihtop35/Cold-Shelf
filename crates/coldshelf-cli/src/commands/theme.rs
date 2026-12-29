use clap::Subcommand;
use coldshelf_core::themes::{
    MAX_THEME_PACKAGE_COMPRESSED_BYTES, THEME_PACKAGE_FORMAT_VERSION, THEME_SDK_VERSION,
};
use coldshelf_core::{
    generate_theme_signing_keypair, inspect_theme_package_bytes, pack_theme_directory,
    scaffold_theme_package_dir, ColdShelfError, Result, ThemeSigningKeypair,
};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Subcommand)]
pub enum ThemeCommand {
    /// Scaffold a valid `.cstheme` v2 SDK starter theme directory.
    Init {
        /// Destination directory for the starter theme project.
        dir: PathBuf,
        /// Display name of the starter theme.
        #[arg(long, default_value = "My ColdShelf Theme")]
        name: String,
        /// Optional author name.
        #[arg(long)]
        author: Option<String>,
        /// Include a sample declarative SDK banner component.
        #[arg(long)]
        with_component: bool,
    },
    /// Generate a new Ed25519 signing keypair for theme packages.
    Keygen {
        /// Destination JSON file for the generated keypair.
        #[arg(long)]
        out: PathBuf,
        /// Output machine-readable JSON summary (includes public key & fingerprint only).
        #[arg(long)]
        json: bool,
    },
    /// Validate and pack a theme source directory into a `.cstheme` v2 file.
    Pack {
        /// Source theme directory containing `theme.json`.
        source_dir: PathBuf,
        /// Destination `.cstheme` package path.
        #[arg(short, long)]
        output: PathBuf,
        /// Optional Ed25519 signing keypair JSON produced by `coldshelf theme keygen`.
        #[arg(long)]
        sign_key: Option<PathBuf>,
        /// Output machine-readable JSON verification report.
        #[arg(long)]
        json: bool,
    },
    /// Verify integrity, Ed25519 signature, CSS, assets, and SDK components in a `.cstheme` package.
    Verify {
        /// Path to the `.cstheme` package file.
        file: PathBuf,
        /// Output machine-readable JSON verification report.
        #[arg(long)]
        json: bool,
    },
    /// Print the ColdShelf Theme Package v2 & Component SDK v1 schema summary as JSON.
    SdkSchema,
}

fn core_err(msg: String) -> ColdShelfError {
    ColdShelfError::InvalidInput(msg)
}

fn read_signing_key(path: &Path) -> Result<String> {
    let raw = fs::read_to_string(path)?;
    let parsed: ThemeSigningKeypair =
        serde_json::from_str(&raw).map_err(|e| core_err(format!("Invalid signing key file: {e}")))?;
    Ok(parsed.pkcs8_private_key_b64)
}

fn read_package_bounded(path: &Path) -> Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() {
        return Err(core_err("Theme package path is not a regular file.".to_owned()));
    }
    let file = fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_THEME_PACKAGE_COMPRESSED_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub fn handle_theme(cmd: ThemeCommand) -> Result<()> {
    match cmd {
        ThemeCommand::Init {
            dir,
            name,
            author,
            with_component,
        } => {
            scaffold_theme_package_dir(&dir, &name, author.as_deref(), with_component)
                .map_err(core_err)?;
            println!("Scaffolded theme SDK starter at {}", dir.display());
            Ok(())
        }
        ThemeCommand::Keygen { out, json } => {
            let kp = generate_theme_signing_keypair().map_err(core_err)?;
            if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
                fs::create_dir_all(parent)?;
            }
            let content = serde_json::to_string_pretty(&kp)
                .map_err(|e| core_err(e.to_string()))?;
            fs::write(&out, format!("{content}\n"))?;
            if json {
                let summary = serde_json::json!({
                    "keyId": kp.key_id,
                    "publicKey": kp.public_key_b64,
                    "outputFile": out.display().to_string(),
                });
                println!("{}", serde_json::to_string_pretty(&summary).unwrap_or_default());
            } else {
                println!("Generated Ed25519 theme signing keypair:");
                println!("  File:       {}", out.display());
                println!("  Key ID:     {}", kp.key_id);
                println!("  Public Key: {}", kp.public_key_b64);
                println!("  Keep the private key file safe and never commit it.");
            }
            Ok(())
        }
        ThemeCommand::Pack {
            source_dir,
            output,
            sign_key,
            json,
        } => {
            let key_b64 = match sign_key.as_deref() {
                Some(path) => Some(read_signing_key(path)?),
                None => None,
            };
            let report = pack_theme_directory(&source_dir, &output, key_b64.as_deref())
                .map_err(core_err)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(|e| core_err(e.to_string()))?
                );
            } else {
                println!("Packed {} v{} -> {}", report.name, report.version, output.display());
                println!("  Trust:      {:?}", report.trust_state);
                if let Some(kid) = &report.signer_key_id {
                    println!("  Signer ID:  {kid}");
                }
                println!(
                    "  Contents:   {} CSS rule(s), {} keyframe(s), {} asset(s), {} component(s)",
                    report.css_rule_count,
                    report.css_keyframe_count,
                    report.asset_count,
                    report.component_count
                );
                println!("  Digest:     {}", report.manifest_digest);
                for warning in &report.css_warnings {
                    println!("  Warning:    {warning}");
                }
            }
            Ok(())
        }
        ThemeCommand::Verify { file, json } => {
            let bytes = read_package_bounded(&file)?;
            let parsed = inspect_theme_package_bytes(
                &bytes,
                &file.display().to_string(),
                &[],
                &[],
            )
            .map_err(core_err)?;
            let pkg = parsed.preview.theme.package.as_ref();
            let report = serde_json::json!({
                "name": parsed.preview.theme.name,
                "version": pkg.map(|p| p.version.as_str()).unwrap_or("0.0.0"),
                "author": parsed.preview.theme.author,
                "trustState": parsed.preview.trust_state,
                "signerKeyId": parsed.preview.signer_key_id,
                "permissions": pkg.map(|p| p.permissions),
                "contrast": parsed.preview.contrast,
                "cssRuleCount": parsed.preview.css_rule_count,
                "cssKeyframeCount": parsed.preview.css_keyframe_count,
                "cssWarnings": parsed.preview.css_warnings,
                "assetCount": parsed.preview.assets.len(),
                "componentCount": parsed.preview.components.len(),
                "totalSizeBytes": pkg.map(|p| p.total_size_bytes).unwrap_or(0),
                "manifestDigest": pkg.map(|p| p.package_digest.as_str()).unwrap_or(""),
            });
            if json {
                println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
            } else {
                println!("Verified {} ({})", parsed.preview.theme.name, file.display());
                println!("  Trust:      {:?}", parsed.preview.trust_state);
                if let Some(kid) = &parsed.preview.signer_key_id {
                    println!("  Signer ID:  {kid}");
                }
                println!(
                    "  CSS:        {} rule(s), {} keyframe(s)",
                    parsed.preview.css_rule_count, parsed.preview.css_keyframe_count
                );
                println!("  Assets:     {}", parsed.preview.assets.len());
                println!("  Components: {}", parsed.preview.components.len());
                for warning in &parsed.preview.css_warnings {
                    println!("  Warning:    {warning}");
                }
            }
            Ok(())
        }
        ThemeCommand::SdkSchema => {
            let schema = serde_json::json!({
                "format": "coldshelf-theme",
                "formatVersion": THEME_PACKAGE_FORMAT_VERSION,
                "sdkVersion": THEME_SDK_VERSION,
                "containerMagic": "CSTH\\x02 + zstd(tar)",
                "limits": {
                    "compressedBytes": MAX_THEME_PACKAGE_COMPRESSED_BYTES,
                    "uncompressedBytes": coldshelf_core::themes::MAX_THEME_PACKAGE_UNCOMPRESSED_BYTES,
                    "entries": coldshelf_core::themes::MAX_THEME_PACKAGE_ENTRIES,
                    "cssBytes": coldshelf_core::themes::MAX_THEME_CSS_BYTES,
                    "cssRules": coldshelf_core::themes::MAX_CSS_RULES,
                    "maxCssZIndex": coldshelf_core::themes::MAX_CSS_Z_INDEX,
                    "assets": coldshelf_core::themes::MAX_THEME_ASSETS,
                    "fontBytes": coldshelf_core::themes::MAX_THEME_FONT_BYTES,
                    "imageBytes": coldshelf_core::themes::MAX_THEME_IMAGE_BYTES,
                    "iconBytes": coldshelf_core::themes::MAX_THEME_ICON_BYTES,
                    "svgBytes": coldshelf_core::themes::MAX_THEME_SVG_BYTES,
                    "videoBytes": coldshelf_core::themes::MAX_THEME_VIDEO_BYTES,
                    "videos": coldshelf_core::themes::MAX_THEME_VIDEOS,
                    "components": coldshelf_core::themes::MAX_THEME_COMPONENTS,
                    "componentHeightPx": [
                        coldshelf_core::themes::MIN_COMPONENT_HEIGHT_PX,
                        coldshelf_core::themes::MAX_COMPONENT_HEIGHT_PX
                    ]
                },
                "permissions": [
                    "customCss",
                    "customFonts",
                    "customImages",
                    "customVideo",
                    "sandboxComponents"
                ],
                "componentSlots": [
                    "library_header",
                    "library_footer",
                    "shelf_header",
                    "console_banner"
                ],
                "semanticParts": [
                    "shell",
                    "main",
                    "section-banner",
                    "topbar",
                    "topbar-brand",
                    "topbar-nav",
                    "topbar-tab",
                    "topbar-status",
                    "hud-footer",
                    "sdk-slot",
                    "library-root",
                    "library-hero",
                    "library-stats",
                    "library-stat-card",
                    "library-filters",
                    "library-personal-filters",
                    "library-bulk-btn",
                    "library-cloud-banner",
                    "library-grid",
                    "game-card",
                    "console-shell",
                    "console-deck",
                    "console-main"
                ],
                "componentModes": ["declarative", "sandbox_iframe"],
                "dataScopes": {
                    "theme_tokens": ["theme.id", "theme.name", "theme.mode", "theme.accent"],
                    "library_summary": [
                        "library.totalGames",
                        "library.installedCount",
                        "library.archivedCount",
                        "library.cloudCount",
                        "library.filteredCount"
                    ],
                    "focused_game": [
                        "focused.title",
                        "focused.store",
                        "focused.releaseYear",
                        "focused.genres",
                        "focused.status"
                    ]
                },
                "declarativeNodes": [
                    "stack",
                    "row",
                    "text",
                    "badge",
                    "stat",
                    "progress",
                    "divider",
                    "spacer",
                    "image"
                ]
            });
            println!("{}", serde_json::to_string_pretty(&schema).unwrap_or_default());
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_theme_init_keygen_pack_verify_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let starter = dir.path().join("my-theme");
        let key_path = dir.path().join("publisher-key.json");
        let pkg_path = dir.path().join("my-theme.cstheme");

        handle_theme(ThemeCommand::Init {
            dir: starter.clone(),
            name: "CLI Test Theme".to_owned(),
            author: Some("Tester".to_owned()),
            with_component: true,
        })
        .unwrap();
        handle_theme(ThemeCommand::Keygen {
            out: key_path.clone(),
            json: true,
        })
        .unwrap();
        handle_theme(ThemeCommand::Pack {
            source_dir: starter,
            output: pkg_path.clone(),
            sign_key: Some(key_path),
            json: true,
        })
        .unwrap();
        handle_theme(ThemeCommand::Verify {
            file: pkg_path,
            json: true,
        })
        .unwrap();
        handle_theme(ThemeCommand::SdkSchema).unwrap();
    }
}
