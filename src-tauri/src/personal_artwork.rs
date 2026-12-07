use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

const PREFIX: &str = "personal-artwork:";
const MAX_BYTES: usize = 10 * 1024 * 1024;

pub fn resolve(root: &Path, token: &str) -> Result<PathBuf, String> {
    if !fs::symlink_metadata(root)
        .map_err(|e| e.to_string())?
        .file_type()
        .is_dir()
    {
        return Err("Personal artwork directory is not a directory".into());
    }
    let name = token
        .strip_prefix(PREFIX)
        .ok_or("Invalid personal artwork reference")?;
    let (hash, extension) = name
        .split_once('.')
        .ok_or("Invalid personal artwork reference")?;
    if hash.len() != 64
        || !hash
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        || !matches!(extension, "png" | "jpg" | "webp")
    {
        return Err("Invalid personal artwork reference".into());
    }
    let path = root.join(name);
    let metadata = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
    if !metadata.file_type().is_file() || metadata.len() > MAX_BYTES as u64 {
        return Err("Personal artwork is not a valid managed file".into());
    }
    Ok(path)
}

pub fn store(root: &Path, bytes: &[u8]) -> Result<String, String> {
    if bytes.is_empty()
        || bytes.len() > MAX_BYTES
        || coldshelf_core::metadata::inspect_image_dimensions_bytes(bytes).is_none()
    {
        return Err("Personal artwork must be a valid PNG, JPEG or WebP image up to 10 MiB".into());
    }
    let extension = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "jpg"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "webp"
    } else {
        return Err("Personal artwork must be a PNG, JPEG or WebP image".into());
    };
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    if !fs::symlink_metadata(root)
        .map_err(|e| e.to_string())?
        .file_type()
        .is_dir()
    {
        return Err("Personal artwork directory is not a directory".into());
    }
    let token = format!("{PREFIX}{}.{extension}", blake3::hash(bytes).to_hex());
    let destination = root.join(token.strip_prefix(PREFIX).expect("known prefix"));
    let temporary = root.join(format!(".upload-{}", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|e| e.to_string())?;
        file.write_all(bytes).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        match fs::hard_link(&temporary, &destination) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                let existing = resolve(root, &token)?;
                let current = fs::read(existing).map_err(|e| e.to_string())?;
                if current != bytes {
                    return Err("Existing personal artwork does not match its content hash".into());
                }
            }
            Err(error) => return Err(error.to_string()),
        }
        Ok(token)
    })();
    if temporary.exists() {
        fs::remove_file(&temporary)
            .map_err(|e| format!("Could not remove temporary artwork: {e}"))?;
    }
    result
}

pub fn is_reference(value: &str) -> bool {
    value.starts_with(PREFIX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_images_are_content_addressed_and_not_part_of_metadata_cache() {
        let root =
            std::env::temp_dir().join(format!("coldshelf-personal-art-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let image = coldshelf_core::decode_base64("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAusB9WlP6jAAAAAASUVORK5CYII=").unwrap();
        let managed = root.join("personal_artwork");
        let token = store(&managed, &image).unwrap();
        assert_eq!(store(&managed, &image).unwrap(), token);
        assert_eq!(fs::read(resolve(&managed, &token).unwrap()).unwrap(), image);
        assert!(resolve(&managed, "personal-artwork:../../test.png").is_err());
        assert!(store(&managed, b"not an image").is_err());
        let cache = root.join("cache").join("artwork_cache");
        fs::create_dir_all(&cache).unwrap();
        fs::remove_dir_all(&cache).unwrap();
        assert!(resolve(&managed, &token).is_ok());
        fs::remove_dir_all(&root).unwrap();
    }
}
