//! OS-native credential storage backed by the `keyring` crate
//! (Windows Credential Manager / Linux Secret Service).

use crate::error::{ColdShelfError, Result};
use keyring::Entry;

const KEYRING_SERVICE: &str = "dev.coldshelf.studio";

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
