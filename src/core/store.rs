//! Where the session lives between runs: the OS keychain via the `keyring`
//! crate (Credential Manager on Windows). The password itself never touches
//! disk — only the session the server hands back after login.

use super::{Error, Result, Session};

/// Keychain service + account names.
const SERVICE: &str = "heater-remote";
const ACCOUNT: &str = "vanward-session";

pub fn save(session: &Session) -> Result<()> {
    let entry = keyring::Entry::new(SERVICE, ACCOUNT).map_err(|e| Error::storage(e.to_string()))?;
    let json = serde_json::to_string(session).map_err(|e| Error::storage(e.to_string()))?;
    entry.set_password(&json).map_err(|e| Error::storage(e.to_string()))
}

/// `Ok(None)` when nothing is stored yet (first run, or after logout).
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

pub fn clear() -> Result<()> {
    let entry = keyring::Entry::new(SERVICE, ACCOUNT).map_err(|e| Error::storage(e.to_string()))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(Error::storage(e.to_string())),
    }
}
