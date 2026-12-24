//! Where the session lives between runs.
//!
//! Desktop: the OS keychain via the `keyring` crate (Credential Manager on
//! Windows). Android: the `keyring` crate has no Android backend, so we fall
//! back to a file in the app's private data directory, which is sandboxed
//! per-app and encrypted at rest by the OS on API 29+.

use crate::{Error, Result, Session};

/// Keychain service + account names.
const SERVICE: &str = "heater-remote";
const ACCOUNT: &str = "vanward-session";

#[cfg(not(target_os = "android"))]
pub fn save(session: &Session) -> Result<()> {
    let entry = keyring::Entry::new(SERVICE, ACCOUNT).map_err(|e| Error::storage(e.to_string()))?;
    let json = serde_json::to_string(session).map_err(|e| Error::storage(e.to_string()))?;
    entry.set_password(&json).map_err(|e| Error::storage(e.to_string()))
}

#[cfg(not(target_os = "android"))]
pub fn load() -> Result<Option<Session>> {
    let entry = keyring::Entry::new(SERVICE, ACCOUNT).map_err(|e| Error::storage(e.to_string()))?;
    match entry.get_password() {
        Ok(json) => {
            let s = serde_json::from_str(&json).map_err(|e| Error::storage(e.to_string()))?;
            Ok(Some(s))
        }
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(Error::storage(e.to_string())),
    }
}

#[cfg(not(target_os = "android"))]
pub fn clear() -> Result<()> {
    let entry = keyring::Entry::new(SERVICE, ACCOUNT).map_err(|e| Error::storage(e.to_string()))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(Error::storage(e.to_string())),
    }
}

// ---- Android: file in app-private storage --------------------------------

#[cfg(target_os = "android")]
mod android_file {
    use super::*;
    use std::path::PathBuf;
    use std::sync::OnceLock;

    static DIR: OnceLock<PathBuf> = OnceLock::new();

    /// Must be called once at startup with the app's private files dir.
    pub fn set_data_dir(dir: PathBuf) {
        let _ = DIR.set(dir);
    }

    fn path() -> PathBuf {
        DIR.get()
            .expect("store::android_file::set_data_dir not called")
            .join("vanward-session.json")
    }

    pub fn save(session: &Session) -> Result<()> {
        let json = serde_json::to_string(session).map_err(|e| Error::storage(e.to_string()))?;
        std::fs::write(path(), json).map_err(|e| Error::storage(e.to_string()))
    }

    pub fn load() -> Result<Option<Session>> {
        match std::fs::read_to_string(path()) {
            Ok(json) => {
                let s = serde_json::from_str(&json).map_err(|e| Error::storage(e.to_string()))?;
                Ok(Some(s))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::storage(e.to_string())),
        }
    }

    pub fn clear() -> Result<()> {
        match std::fs::remove_file(path()) {
            Ok(()) | Err(_) => Ok(()),
        }
    }
}

#[cfg(target_os = "android")]
pub use android_file::{clear, load, save};

#[cfg(target_os = "android")]
pub fn set_data_dir(dir: std::path::PathBuf) {
    android_file::set_data_dir(dir)
}
