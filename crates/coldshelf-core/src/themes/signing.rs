//! Ed25519 signing and publisher trust verification for `.cstheme` v2 packages.

use super::types::{ThemePackageSignature, ThemeTrustState, TrustedThemeKey};
use crate::restore::{decode_base64, encode_base64};
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const SIGNATURE_DOMAIN_PREFIX: &str = "coldshelf-theme-v2\n";

/// Newly generated Ed25519 keypair serialized as base64 for CLI tooling.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeSigningKeypair {
    pub public_key_b64: String,
    pub pkcs8_private_key_b64: String,
    pub key_id: String,
}

/// Computes the canonical 16-hex-character SHA-256 fingerprint of a 32-byte Ed25519 public key.
pub fn key_id_from_public_key_bytes(pub_bytes: &[u8]) -> String {
    let digest = Sha256::digest(pub_bytes);
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// Generates a fresh Ed25519 signing keypair using OS entropy.
pub fn generate_theme_signing_keypair() -> Result<ThemeSigningKeypair, String> {
    let rng = SystemRandom::new();
    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng)
        .map_err(|_| "Failed to generate Ed25519 signing keypair.".to_owned())?;
    let pair = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref())
        .map_err(|_| "Failed to parse generated Ed25519 keypair.".to_owned())?;
    let pub_bytes = pair.public_key().as_ref();
    Ok(ThemeSigningKeypair {
        public_key_b64: encode_base64(pub_bytes),
        pkcs8_private_key_b64: encode_base64(pkcs8.as_ref()),
        key_id: key_id_from_public_key_bytes(pub_bytes),
    })
}

/// Validates a base64-encoded 32-byte Ed25519 public key and returns `(raw_bytes, key_id)`.
pub fn validate_public_key_b64(b64: &str) -> Result<([u8; 32], String), String> {
    let trimmed = b64.trim();
    if trimmed.is_empty() {
        return Err("Public key must not be empty.".to_owned());
    }
    let decoded = decode_base64(trimmed)
        .map_err(|e| format!("Public key is not valid base64: {e}"))?;
    if decoded.len() != 32 {
        return Err(format!(
            "Ed25519 public key must be 32 bytes (got {}).",
            decoded.len()
        ));
    }
    let mut raw = [0u8; 32];
    raw.copy_from_slice(&decoded);
    let key_id = key_id_from_public_key_bytes(&raw);
    Ok((raw, key_id))
}

/// Validates a stored `TrustedThemeKey` record.
pub fn validate_trusted_theme_key(key: &TrustedThemeKey) -> Result<(), String> {
    super::validate_text_field("trusted key label", &key.label, 48)?;
    let (_, derived_id) = validate_public_key_b64(&key.public_key)?;
    if !key.key_id.eq_ignore_ascii_case(&derived_id) {
        return Err(format!(
            "Trusted key fingerprint '{}' does not match its public key ({derived_id}).",
            key.key_id
        ));
    }
    Ok(())
}

/// Signs a canonical package manifest digest with a base64 PKCS#8 Ed25519 private key.
pub fn sign_manifest_digest(
    pkcs8_b64: &str,
    manifest_digest: &str,
) -> Result<ThemePackageSignature, String> {
    let pkcs8 = decode_base64(pkcs8_b64.trim())
        .map_err(|e| format!("Signing key is not valid base64: {e}"))?;
    let pair = Ed25519KeyPair::from_pkcs8(&pkcs8)
        .map_err(|_| "Signing key is not a valid PKCS#8 Ed25519 private key.".to_owned())?;
    let message = format!("{SIGNATURE_DOMAIN_PREFIX}{manifest_digest}");
    let sig = pair.sign(message.as_bytes());
    let pub_bytes = pair.public_key().as_ref();
    Ok(ThemePackageSignature {
        algorithm: "ed25519".to_owned(),
        public_key: encode_base64(pub_bytes),
        key_id: key_id_from_public_key_bytes(pub_bytes),
        signature: encode_base64(sig.as_ref()),
    })
}

/// Verifies an Ed25519 package signature against a canonical manifest digest and trusted key list.
///
/// Invalid or mismatched signatures are hard errors; valid signatures from unrecognized keys
/// return `ThemeTrustState::SignedUntrustedKey`.
pub fn verify_manifest_signature(
    sig: &ThemePackageSignature,
    manifest_digest: &str,
    trusted_keys: &[TrustedThemeKey],
) -> Result<ThemeTrustState, String> {
    if sig.algorithm != "ed25519" {
        return Err(format!(
            "Unsupported theme signature algorithm '{}' (expected ed25519).",
            sig.algorithm
        ));
    }
    let (pub_bytes, derived_key_id) = validate_public_key_b64(&sig.public_key)?;
    if !sig.key_id.eq_ignore_ascii_case(&derived_key_id) {
        return Err(format!(
            "Theme signature keyId '{}' does not match public key fingerprint '{derived_key_id}'.",
            sig.key_id
        ));
    }
    let sig_bytes = decode_base64(sig.signature.trim())
        .map_err(|e| format!("Theme signature is not valid base64: {e}"))?;
    if sig_bytes.len() != 64 {
        return Err(format!(
            "Ed25519 signature must be 64 bytes (got {}).",
            sig_bytes.len()
        ));
    }
    let message = format!("{SIGNATURE_DOMAIN_PREFIX}{manifest_digest}");
    UnparsedPublicKey::new(&ED25519, &pub_bytes)
        .verify(message.as_bytes(), &sig_bytes)
        .map_err(|_| "Theme Ed25519 signature verification failed.".to_owned())?;

    let is_trusted = trusted_keys.iter().any(|k| {
        k.key_id.eq_ignore_ascii_case(&derived_key_id)
            && k.public_key.trim() == sig.public_key.trim()
    });
    Ok(if is_trusted {
        ThemeTrustState::SignedTrusted
    } else {
        ThemeTrustState::SignedUntrustedKey
    })
}
