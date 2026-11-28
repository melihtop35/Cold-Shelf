//! OS-native credential storage backed by the `keyring` crate
//! (Windows Credential Manager / Linux Secret Service).

use crate::error::{ColdShelfError, Result};
use keyring::Entry;
use std::sync::Mutex;

const KEYRING_SERVICE: &str = "dev.coldshelf.studio";
const CHUNK_PREFIX: &str = "coldshelf:chunks:v1:";
const CHUNK_UTF16_LIMIT: usize = 1000;
const MAX_CHUNKS: usize = 128;
static LARGE_SECRET_LOCK: Mutex<()> = Mutex::new(());

pub fn store_secret(account_key: &str, secret: &str) -> Result<()> {
    let entry = Entry::new(KEYRING_SERVICE, account_key)
        .map_err(|e| ColdShelfError::AccountError(format!("keyring init failed: {e}")))?;
    entry
        .set_password(secret)
        .map_err(|e| ColdShelfError::AccountError(format!("keyring save failed: {e}")))?;
    Ok(())
}

pub fn load_secret(account_key: &str) -> Result<Option<String>> {
    let entry = Entry::new(KEYRING_SERVICE, account_key)
        .map_err(|e| ColdShelfError::AccountError(format!("keyring init failed: {e}")))?;
    match entry.get_password() {
        Ok(val) => Ok(Some(val)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(ColdShelfError::AccountError(format!(
            "keyring read failed: {e}"
        ))),
    }
}

pub fn delete_secret(account_key: &str) -> Result<()> {
    let entry = Entry::new(KEYRING_SERVICE, account_key)
        .map_err(|e| ColdShelfError::AccountError(format!("keyring init failed: {e}")))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(ColdShelfError::AccountError(format!(
            "keyring delete failed: {e}"
        ))),
    }
}

/// Deletes multiple OS keyring secrets, ignoring entries that are not stored.
pub fn delete_secrets(account_keys: &[&str]) -> Result<()> {
    for key in account_keys {
        delete_secret(key)?;
    }
    Ok(())
}

trait SecretBackend {
    fn store(&self, key: &str, value: &str) -> Result<()>;
    fn load(&self, key: &str) -> Result<Option<String>>;
    fn delete(&self, key: &str) -> Result<()>;
}

struct NativeBackend;

impl SecretBackend for NativeBackend {
    fn store(&self, key: &str, value: &str) -> Result<()> {
        store_secret(key, value)
    }
    fn load(&self, key: &str) -> Result<Option<String>> {
        load_secret(key)
    }
    fn delete(&self, key: &str) -> Result<()> {
        delete_secret(key)
    }
}

struct ChunkManifest {
    generation: uuid::Uuid,
    count: usize,
    previous: Option<(uuid::Uuid, usize)>,
}

impl ChunkManifest {
    fn parse(value: &str) -> Result<Option<Self>> {
        let Some(rest) = value.strip_prefix(CHUNK_PREFIX) else {
            return Ok(None);
        };
        let invalid = || ColdShelfError::AccountError("Invalid keyring chunk manifest".to_owned());
        let parts: Vec<_> = rest.split(':').collect();
        let parse_pair = |generation: &str, count: &str| -> Result<_> {
            let generation = uuid::Uuid::parse_str(generation).map_err(|_| invalid())?;
            let count = count.parse::<usize>().map_err(|_| invalid())?;
            if !(1..=MAX_CHUNKS).contains(&count) {
                return Err(invalid());
            }
            Ok((generation, count))
        };
        let (generation, count, previous) = match parts.as_slice() {
            [generation, count] => {
                let (generation, count) = parse_pair(generation, count)?;
                (generation, count, None)
            }
            [generation, count, old_generation, old_count] => {
                let (generation, count) = parse_pair(generation, count)?;
                (
                    generation,
                    count,
                    Some(parse_pair(old_generation, old_count)?),
                )
            }
            _ => return Err(invalid()),
        };
        Ok(Some(Self {
            generation,
            count,
            previous,
        }))
    }

    fn key(&self, base: &str, index: usize) -> String {
        format!("{base}:chunk:{}:{index}", self.generation)
    }

    fn encode(&self) -> String {
        let mut value = format!("{CHUNK_PREFIX}{}:{}", self.generation, self.count);
        if let Some((generation, count)) = self.previous {
            value.push_str(&format!(":{generation}:{count}"));
        }
        value
    }
}

fn split_secret(secret: &str) -> Vec<&str> {
    let mut chunks = Vec::new();
    let mut start = 0;
    let mut units = 0;
    for (index, ch) in secret.char_indices() {
        let size = ch.len_utf16();
        if units + size > CHUNK_UTF16_LIMIT {
            chunks.push(&secret[start..index]);
            start = index;
            units = 0;
        }
        units += size;
    }
    chunks.push(&secret[start..]);
    chunks
}

fn delete_chunks(backend: &impl SecretBackend, key: &str, manifest: &ChunkManifest) -> Result<()> {
    if let Some((generation, count)) = manifest.previous {
        let previous = ChunkManifest {
            generation,
            count,
            previous: None,
        };
        delete_chunks(backend, key, &previous)?;
    }
    for index in 0..manifest.count {
        backend.delete(&manifest.key(key, index))?;
    }
    Ok(())
}

fn store_large(backend: &impl SecretBackend, key: &str, secret: &str) -> Result<()> {
    let old = backend.load(key)?;
    let old_manifest = old
        .as_deref()
        .map(ChunkManifest::parse)
        .transpose()?
        .flatten();
    let chunks = split_secret(secret);
    if chunks.len() > MAX_CHUNKS {
        return Err(ColdShelfError::AccountError(
            "Keyring secret is too large".to_owned(),
        ));
    }
    if chunks.len() == 1 && !secret.starts_with(CHUNK_PREFIX) && old_manifest.is_none() {
        backend.store(key, secret)?;
    } else {
        if let Some(old) = &old_manifest {
            if let Some((generation, count)) = old.previous {
                delete_chunks(
                    backend,
                    key,
                    &ChunkManifest {
                        generation,
                        count,
                        previous: None,
                    },
                )?;
            }
        }
        let mut manifest = ChunkManifest {
            generation: uuid::Uuid::new_v4(),
            count: chunks.len(),
            previous: old_manifest.as_ref().map(|old| (old.generation, old.count)),
        };
        let mut written = 0;
        let write_result = (|| {
            for (index, chunk) in chunks.iter().enumerate() {
                backend.store(&manifest.key(key, index), chunk)?;
                written += 1;
            }
            backend.store(key, &manifest.encode())
        })();
        if let Err(err) = write_result {
            for index in 0..written {
                if let Err(cleanup_err) = backend.delete(&manifest.key(key, index)) {
                    return Err(ColdShelfError::AccountError(format!(
                        "{err}; keyring cleanup failed: {cleanup_err}"
                    )));
                }
            }
            return Err(err);
        }
        if let Some(old) = old_manifest {
            delete_chunks(backend, key, &old)?;
            manifest.previous = None;
            backend.store(key, &manifest.encode())?;
        }
    }
    Ok(())
}

fn load_large(backend: &impl SecretBackend, key: &str) -> Result<Option<String>> {
    let Some(value) = backend.load(key)? else {
        return Ok(None);
    };
    let Some(manifest) = ChunkManifest::parse(&value)? else {
        return Ok(Some(value));
    };
    let mut secret = String::new();
    for index in 0..manifest.count {
        let part = backend.load(&manifest.key(key, index))?.ok_or_else(|| {
            ColdShelfError::AccountError("Keyring secret is incomplete; sign in again".to_owned())
        })?;
        secret.push_str(&part);
    }
    Ok(Some(secret))
}

fn delete_large(backend: &impl SecretBackend, key: &str) -> Result<()> {
    if let Some(value) = backend.load(key)? {
        if let Some(manifest) = ChunkManifest::parse(&value)? {
            delete_chunks(backend, key, &manifest)?;
        }
    }
    backend.delete(key)
}

pub fn store_large_secret(key: &str, secret: &str) -> Result<()> {
    let _guard = LARGE_SECRET_LOCK
        .lock()
        .map_err(|_| ColdShelfError::AccountError("Keyring lock failed".to_owned()))?;
    store_large(&NativeBackend, key, secret)
}

pub fn load_large_secret(key: &str) -> Result<Option<String>> {
    let _guard = LARGE_SECRET_LOCK
        .lock()
        .map_err(|_| ColdShelfError::AccountError("Keyring lock failed".to_owned()))?;
    load_large(&NativeBackend, key)
}

pub fn delete_large_secret(key: &str) -> Result<()> {
    let _guard = LARGE_SECRET_LOCK
        .lock()
        .map_err(|_| ColdShelfError::AccountError("Keyring lock failed".to_owned()))?;
    delete_large(&NativeBackend, key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct MemoryBackend {
        entries: RefCell<HashMap<String, String>>,
        fail_key: RefCell<Option<String>>,
        fail_delete: RefCell<Option<String>>,
    }

    impl SecretBackend for MemoryBackend {
        fn store(&self, key: &str, value: &str) -> Result<()> {
            if self.fail_key.borrow().as_deref() == Some(key) {
                return Err(ColdShelfError::AccountError("injected failure".to_owned()));
            }
            if value.encode_utf16().count() > 1280 {
                return Err(ColdShelfError::AccountError(
                    "credential too large".to_owned(),
                ));
            }
            self.entries
                .borrow_mut()
                .insert(key.to_owned(), value.to_owned());
            Ok(())
        }
        fn load(&self, key: &str) -> Result<Option<String>> {
            Ok(self.entries.borrow().get(key).cloned())
        }
        fn delete(&self, key: &str) -> Result<()> {
            if self.fail_delete.borrow().as_deref() == Some(key) {
                return Err(ColdShelfError::AccountError(
                    "injected delete failure".to_owned(),
                ));
            }
            self.entries.borrow_mut().remove(key);
            Ok(())
        }
    }

    #[test]
    fn long_secret_round_trips_replaces_and_deletes_all_chunks() {
        let backend = MemoryBackend::default();
        let secret = format!("{}{}", "a".repeat(999), "🎮".repeat(1001));
        store_large(&backend, "ubisoft", &secret).unwrap();
        assert_eq!(
            load_large(&backend, "ubisoft").unwrap().as_deref(),
            Some(secret.as_str())
        );
        assert!(backend.entries.borrow().len() > 2);

        store_large(&backend, "ubisoft", "replacement").unwrap();
        assert_eq!(
            load_large(&backend, "ubisoft").unwrap().as_deref(),
            Some("replacement")
        );
        assert_eq!(backend.entries.borrow().len(), 2);
        delete_large(&backend, "ubisoft").unwrap();
        assert!(backend.entries.borrow().is_empty());
    }

    #[test]
    fn failed_manifest_write_preserves_old_secret_and_cleans_new_chunks() {
        let backend = MemoryBackend::default();
        store_large(&backend, "ubisoft", "old").unwrap();
        *backend.fail_key.borrow_mut() = Some("ubisoft".to_owned());
        assert!(store_large(&backend, "ubisoft", &"x".repeat(3000)).is_err());
        assert_eq!(
            load_large(&backend, "ubisoft").unwrap().as_deref(),
            Some("old")
        );
        assert_eq!(backend.entries.borrow().len(), 1);
    }

    #[test]
    fn missing_chunk_is_an_error_and_legacy_secret_remains_readable() {
        let backend = MemoryBackend::default();
        backend.store("ubisoft", "legacy-ticket").unwrap();
        assert_eq!(
            load_large(&backend, "ubisoft").unwrap().as_deref(),
            Some("legacy-ticket")
        );
        store_large(&backend, "ubisoft", &"x".repeat(3000)).unwrap();
        let value = backend.load("ubisoft").unwrap().unwrap();
        let manifest = ChunkManifest::parse(&value).unwrap().unwrap();
        backend.delete(&manifest.key("ubisoft", 1)).unwrap();
        assert!(load_large(&backend, "ubisoft").is_err());
        delete_large(&backend, "ubisoft").unwrap();
        assert!(backend.entries.borrow().is_empty());
    }

    #[test]
    fn interrupted_old_chunk_cleanup_can_be_retried_on_unlink() {
        let backend = MemoryBackend::default();
        store_large(&backend, "ubisoft", &"a".repeat(3000)).unwrap();
        let old = ChunkManifest::parse(&backend.load("ubisoft").unwrap().unwrap())
            .unwrap()
            .unwrap();
        *backend.fail_delete.borrow_mut() = Some(old.key("ubisoft", 1));
        assert!(store_large(&backend, "ubisoft", "replacement").is_err());
        assert_eq!(
            load_large(&backend, "ubisoft").unwrap().as_deref(),
            Some("replacement")
        );
        *backend.fail_delete.borrow_mut() = None;
        delete_large(&backend, "ubisoft").unwrap();
        assert!(backend.entries.borrow().is_empty());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "uses temporary Windows Credential Manager entries"]
    fn windows_credential_manager_accepts_long_secret() {
        let key = format!("coldshelf_test_{}", uuid::Uuid::new_v4());
        let secret = "x".repeat(6000);
        let result = (|| {
            store_large_secret(&key, &secret)?;
            if load_large_secret(&key)?.as_deref() != Some(secret.as_str()) {
                return Err(ColdShelfError::AccountError(
                    "Credential round trip failed".to_owned(),
                ));
            }
            Ok::<_, ColdShelfError>(())
        })();
        let cleanup = delete_large_secret(&key);
        result.unwrap();
        cleanup.unwrap();
    }
}
