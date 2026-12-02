//! Reads the Ubisoft Connect client's local, DPAPI-protected product and ownership caches.
//!
//! The format is private and may change with client updates, so every failure degrades to an
//! empty result instead of an error.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedUbisoftGame {
    pub uplay_id: u32,
    pub name: String,
}

struct Field {
    number: u64,
    varint: u64,
    range: std::ops::Range<usize>,
}

fn read_varint(data: &[u8], pos: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    let mut shift = 0;
    while *pos < data.len() && shift < 64 {
        let b = data[*pos];
        *pos += 1;
        value |= u64::from(b & 0x7f) << shift;
        if b & 0x80 == 0 {
            return Some(value);
        }
        shift += 7;
    }
    None
}

/// Returns the fields of one protobuf message; length-delimited fields carry their byte range.
fn read_fields(data: &[u8]) -> Option<Vec<Field>> {
    let mut fields = Vec::new();
    let mut pos = 0;
    while pos < data.len() {
        let tag = read_varint(data, &mut pos)?;
        let number = tag >> 3;
        if number == 0 {
            return None;
        }
        let mut field = Field {
            number,
            varint: 0,
            range: pos..pos,
        };
        match tag & 7 {
            0 => field.varint = read_varint(data, &mut pos)?,
            1 => {
                field.range = pos..pos.checked_add(8)?;
                pos += 8;
            }
            2 => {
                let len = usize::try_from(read_varint(data, &mut pos)?).ok()?;
                field.range = pos..pos.checked_add(len)?;
                pos += len;
            }
            5 => {
                field.range = pos..pos.checked_add(4)?;
                pos += 4;
            }
            _ => return None,
        }
        if pos > data.len() {
            return None;
        }
        fields.push(field);
    }
    Some(fields)
}

#[cfg(windows)]
fn dpapi_unprotect(data: &[u8]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};

    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(data.len()).ok()?,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: `input` points at a live buffer for the call; the output buffer is copied and freed with LocalFree.
    unsafe {
        let ok = CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            &mut output,
        );
        if ok == 0 || output.pbData.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData as _);
        Some(bytes)
    }
}

#[cfg(not(windows))]
fn dpapi_unprotect(_data: &[u8]) -> Option<Vec<u8>> {
    None
}

fn decrypt_vdat(launcher_dir: &Path, file: &[u8]) -> Option<Vec<u8>> {
    use aes_gcm::aead::{Aead, KeyInit, Payload};
    use aes_gcm::{Aes256Gcm, Nonce};

    let outer = read_fields(file)?;
    let envelope = &file[outer.iter().find(|f| f.number == 1)?.range.clone()];
    let parts = read_fields(envelope)?;
    let header = &envelope[parts.iter().find(|f| f.number == 1)?.range.clone()];
    let ciphertext = &envelope[parts.iter().find(|f| f.number == 2)?.range.clone()];
    let header_fields = read_fields(header)?;
    if header_fields.iter().find(|f| f.number == 1)?.varint != 1 {
        return None;
    }
    let crypto = &header[header_fields.iter().find(|f| f.number == 2)?.range.clone()];
    let c = read_fields(crypto)?;
    let get = |n: u64| {
        c.iter()
            .find(|f| f.number == n)
            .map(|f| &crypto[f.range.clone()])
    };
    if c.iter().find(|f| f.number == 1)?.varint != 1 {
        return None;
    }
    let key_id = std::str::from_utf8(get(2)?).ok()?;
    if key_id.len() != 32 || !key_id.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    let (nonce, tag) = (get(3)?, get(4)?);
    if nonce.len() != 12 || tag.len() != 16 {
        return None;
    }
    let key_file = std::fs::read(launcher_dir.join("store").join(format!("{key_id}.bin"))).ok()?;
    let key = dpapi_unprotect(&key_file)?;
    let cipher = Aes256Gcm::new_from_slice(&key).ok()?;
    let mut msg = ciphertext.to_vec();
    msg.extend_from_slice(tag);
    cipher
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: &msg,
                aad: &[],
            },
        )
        .ok()
}

const CP1252_HIGH: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

fn decode_text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => bytes
            .iter()
            .map(|&b| match b {
                0x80..=0x9f => CP1252_HIGH[usize::from(b - 0x80)],
                _ => char::from(b),
            })
            .collect(),
    }
}

fn clean_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !matches!(c, '™' | '®' | '©'))
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn unquote(value: &str) -> &str {
    let v = value.trim();
    for q in ['"', '\''] {
        if v.len() >= 2 && v.starts_with(q) && v.ends_with(q) {
            return &v[1..v.len() - 1];
        }
    }
    v
}

struct ProductInfo {
    name: Option<String>,
    is_ulc: bool,
    third_party: bool,
    has_start_game: bool,
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Extracts only the few keys needed from Ubisoft's per-product YAML.
fn parse_product_yaml(yaml: &str) -> ProductInfo {
    let mut info = ProductInfo {
        name: None,
        is_ulc: false,
        third_party: false,
        has_start_game: false,
    };
    let mut localized: std::collections::BTreeMap<String, String> = Default::default();
    let mut section = "";
    let mut in_default = false;
    for line in yaml.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let indent = indent_of(line);
        let trimmed = line.trim();
        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };
        let (key, value) = (unquote(key), value.trim());
        if indent == 0 {
            section = match key {
                "root" => "root",
                "localizations" => "loc",
                _ => "",
            };
            in_default = false;
        } else if section == "root" && indent == 2 {
            match key {
                "name" => info.name = Some(unquote(value).to_owned()),
                "is_ulc" => info.is_ulc = value.eq_ignore_ascii_case("true"),
                "third_party_platform" => info.third_party = !matches!(value, "null" | "~"),
                "start_game" => info.has_start_game = true,
                _ => {}
            }
        } else if section == "loc" {
            if indent == 2 {
                in_default = key == "default";
            } else if in_default && indent == 4 {
                localized.insert(key.to_owned(), unquote(value).to_owned());
            }
        }
    }
    if let Some(name) = info.name.take() {
        info.name = Some(localized.remove(&name).unwrap_or(name));
    }
    info
}

fn read_ids(data: &[u8], inner_field: u64) -> Vec<(u32, Vec<Field>, std::ops::Range<usize>)> {
    let mut out = Vec::new();
    for f in read_fields(data).unwrap_or_default() {
        if f.number != 1 {
            continue;
        }
        let Some(inner) = read_fields(&data[f.range.clone()]) else {
            continue;
        };
        let Some(id) = inner
            .iter()
            .find(|i| i.number == inner_field)
            .and_then(|i| u32::try_from(i.varint).ok())
        else {
            continue;
        };
        out.push((id, inner, f.range));
    }
    out
}

/// Owned, playable (non-DLC, non-third-party) games from a decrypted catalog and ownership cache.
fn owned_games(catalog: &[u8], owned_ids: &BTreeSet<u32>) -> Vec<CachedUbisoftGame> {
    let mut games = Vec::new();
    for (id, inner, range) in read_ids(catalog, 1) {
        if !owned_ids.contains(&id) {
            continue;
        }
        let base = &catalog[range];
        let Some(info) = inner.iter().find(|i| i.number == 3) else {
            continue;
        };
        let parsed = parse_product_yaml(&decode_text(&base[info.range.clone()]));
        if parsed.is_ulc || parsed.third_party || !parsed.has_start_game {
            continue;
        }
        let name = clean_name(&parsed.name.unwrap_or_default());
        if name.is_empty() {
            continue;
        }
        games.push(CachedUbisoftGame { uplay_id: id, name });
    }
    games
}

fn launcher_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("Ubisoft Game Launcher"))
}

/// Reads the owned games recorded by the locally installed Ubisoft Connect client.
pub fn read_cached_owned_games() -> Vec<CachedUbisoftGame> {
    let Some(dir) = launcher_dir() else {
        return Vec::new();
    };
    let read = |p: PathBuf| std::fs::read(p).ok().and_then(|f| decrypt_vdat(&dir, &f));
    let Some(catalog) = read(
        dir.join("cache")
            .join("configuration")
            .join("configurations.vdat"),
    ) else {
        return Vec::new();
    };
    let mut owned_ids = BTreeSet::new();
    let Ok(files) = std::fs::read_dir(dir.join("cache").join("ownership")) else {
        return Vec::new();
    };
    for entry in files.flatten() {
        if let Some(own) = read(entry.path()) {
            owned_ids.extend(read_ids(&own, 1).into_iter().map(|(id, _, _)| id));
        }
    }
    let mut games = owned_games(&catalog, &owned_ids);
    games.sort_by_key(|g| g.name.to_lowercase());
    games.dedup_by_key(|g| g.uplay_id);
    games
}

#[cfg(test)]
mod tests {
    use super::*;

    fn varint(mut v: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let b = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(b);
                return out;
            }
            out.push(b | 0x80);
        }
    }

    fn message(id: u64, info: &str) -> Vec<u8> {
        let mut inner = vec![0x08];
        inner.extend(varint(id));
        inner.push(0x10);
        inner.extend(varint(id));
        inner.push(0x1a);
        inner.extend(varint(info.len() as u64));
        inner.extend_from_slice(info.as_bytes());
        let mut out = vec![0x0a];
        out.extend(varint(inner.len() as u64));
        out.extend(inner);
        out
    }

    #[test]
    fn keeps_only_owned_playable_games_with_localized_names() {
        let mut catalog = message(
            609,
            "root:\n  name: GAME_NAME\n  start_game:\n    online: {}\nlocalizations:\n  default:\n    GAME_NAME: Child of Light\u{2122}\n",
        );
        catalog.extend(message(
            762,
            "root:\n  name: DLC\n  is_ulc: true\n  start_game:\n    x: 1\n",
        ));
        catalog.extend(message(
            700,
            "root:\n  name: Unowned\n  start_game:\n    x: 1\n",
        ));
        catalog.extend(message(900, "root:\n  name: Steam\n  third_party_platform:\n    name: steam\n  start_game:\n    x: 1\n"));
        let owned: BTreeSet<u32> = [609, 762, 900].into_iter().collect();
        let games = owned_games(&catalog, &owned);
        assert_eq!(
            games,
            vec![CachedUbisoftGame {
                uplay_id: 609,
                name: "Child of Light".to_owned()
            }]
        );
    }

    #[test]
    fn decodes_windows_1252_names() {
        assert_eq!(
            clean_name(&decode_text(b"Assassin\x92s Creed\xae")),
            "Assassin’s Creed"
        );
    }
}
