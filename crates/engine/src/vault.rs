//! Refresh tokens in the platform's credential store: the Secret Service on Linux (`KWallet`
//! on Plasma, through D-Bus), the login keychain on macOS, and Credential Manager on Windows.
//! One entry per account, keyed by Google's stable `sub`; nothing touches our own files.

use std::fmt;
use std::sync::Arc;

use keyring_core::{CredentialStore, Entry};

#[cfg(target_os = "macos")]
use apple_native_keyring_store::keychain::Store;
#[cfg(target_os = "windows")]
use windows_native_keyring_store::Store;
#[cfg(target_os = "linux")]
use zbus_secret_service_keyring_store::Store;

/// The service name every entry is stored under.
const SERVICE: &str = "io.github.maman.Layang";

#[derive(Debug)]
pub enum VaultError {
    /// No credential store answered, such as a Linux session without a Secret Service.
    Unavailable(String),
    /// The store refused or failed the request.
    Store(String),
}

impl fmt::Display for VaultError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VaultError::Unavailable(e) => write!(f, "no credential store: {e}"),
            VaultError::Store(e) => write!(f, "credential store: {e}"),
        }
    }
}

impl std::error::Error for VaultError {}

/// The platform credential store, opened once.
pub struct Vault {
    store: Arc<CredentialStore>,
}

impl fmt::Debug for Vault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Vault")
    }
}

impl Vault {
    pub fn open() -> Result<Vault, VaultError> {
        let store = Store::new().map_err(|e| VaultError::Unavailable(e.to_string()))?;
        Ok(Vault { store })
    }

    fn entry(&self, sub: &str) -> Result<Entry, VaultError> {
        self.store.build(SERVICE, sub, None).map_err(|e| VaultError::Store(e.to_string()))
    }

    /// Stores or replaces an account's refresh token.
    pub fn save(&self, sub: &str, refresh_token: &str) -> Result<(), VaultError> {
        self.entry(sub)?.set_password(refresh_token).map_err(|e| VaultError::Store(e.to_string()))
    }

    /// An account's refresh token, or `None` if it has none stored.
    pub fn load(&self, sub: &str) -> Result<Option<String>, VaultError> {
        match self.entry(sub)?.get_password() {
            Ok(token) => Ok(Some(token)),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(VaultError::Store(e.to_string())),
        }
    }

    /// Removes an account's token, as Remove Account does.
    pub fn delete(&self, sub: &str) -> Result<(), VaultError> {
        match self.entry(sub)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(VaultError::Store(e.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run with `cargo test -p engine vault -- --ignored` in a session with a credential store.
    #[test]
    #[ignore = "needs the platform credential store"]
    fn tokens_round_trip_replace_and_delete_in_the_platform_store() {
        let vault = Vault::open().unwrap();
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let sub = format!("layang-test-{}-{nanos}", std::process::id());
        assert_eq!(vault.load(&sub).unwrap(), None);
        vault.save(&sub, "1//first").unwrap();
        assert_eq!(vault.load(&sub).unwrap().as_deref(), Some("1//first"));
        vault.save(&sub, "1//second").unwrap();
        assert_eq!(vault.load(&sub).unwrap().as_deref(), Some("1//second"), "save replaces the entry");
        vault.delete(&sub).unwrap();
        assert_eq!(vault.load(&sub).unwrap(), None);
        vault.delete(&sub).unwrap();
    }
}
