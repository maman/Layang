// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! Refresh tokens in the platform's credential store. On Linux, oo7: inside a Flatpak it keeps
//! an encrypted keyring file whose key comes from the Secret portal (`KWallet`'s `ksecretd` on
//! Plasma), and outside a sandbox it talks to the Secret Service over D-Bus. On macOS the login
//! keychain and on Windows Credential Manager, through keyring-core. One entry per account,
//! keyed by Google's stable `sub`.

use std::fmt;
use zeroize::Zeroizing;

/// The service name every entry is stored under.
const SERVICE: &str = "io.github.maman.Layang";

#[derive(Debug)]
pub enum VaultError {
    PortalMissing,
    /// No credential store answered, such as a Linux session without a Secret Service.
    Unavailable(String),
    /// The store refused or failed the request.
    Store(String),
}

impl fmt::Display for VaultError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VaultError::PortalMissing => f.write_str("the Secret portal is unavailable"),
            VaultError::Unavailable(e) => write!(f, "no credential store: {e}"),
            VaultError::Store(e) => write!(f, "credential store: {e}"),
        }
    }
}

impl std::error::Error for VaultError {}

fn store_error(e: impl fmt::Display) -> VaultError {
    VaultError::Store(e.to_string())
}

/// Each operation consumes its handle so the unlocked keyring cannot outlive the call.
pub struct Vault {
    #[cfg(target_os = "linux")]
    keyring: oo7::Keyring,
    #[cfg(target_os = "linux")]
    rt: &'static tokio::runtime::Runtime,
    #[cfg(not(target_os = "linux"))]
    store: std::sync::Arc<keyring_core::CredentialStore>,
}

impl fmt::Debug for Vault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Vault")
    }
}

#[cfg(target_os = "linux")]
impl Vault {
    pub fn open() -> Result<Vault, VaultError> {
        // ashpd caches its D-Bus connection process-wide. Its I/O driver must outlive
        // each operation, but the keyring and its secret must not.
        static RUNTIME: std::sync::OnceLock<std::io::Result<tokio::runtime::Runtime>> = std::sync::OnceLock::new();
        let unavailable = |e: &dyn fmt::Display| VaultError::Unavailable(e.to_string());
        let rt = RUNTIME
            .get_or_init(|| tokio::runtime::Builder::new_current_thread().enable_all().build())
            .as_ref()
            .map_err(|e| unavailable(e))?;
        let keyring = rt
            .block_on(async {
                tokio::time::timeout(std::time::Duration::from_secs(120), async {
                    if oo7::ashpd::is_sandboxed() {
                        return oo7::Keyring::sandboxed().await;
                    }
                    let keyring = oo7::Keyring::host().await?;
                    keyring.unlock().await?;
                    Ok(keyring)
                })
                .await
            })
            .map_err(|e| unavailable(&e))?
            .map_err(|e| match &e {
                oo7::Error::File(err)
                    if matches!(**err, oo7::file::Error::Portal(oo7::ashpd::Error::PortalNotFound(_))) =>
                {
                    VaultError::PortalMissing
                }
                _ => unavailable(&e),
            })?;
        Ok(Vault { keyring, rt })
    }

    /// The same attributes keyring-core's Secret Service store wrote, so earlier entries match.
    fn attributes(sub: &str) -> [(&'static str, &str); 2] {
        [("service", SERVICE), ("username", sub)]
    }

    /// Stores or replaces an account's refresh token.
    pub fn save(self, sub: &str, refresh_token: &str) -> Result<(), VaultError> {
        let label = format!("Layang refresh token for {sub}");
        self.rt
            .block_on(self.keyring.create_item(&label, &Self::attributes(sub), refresh_token, true))
            .map_err(store_error)
    }

    /// An account's refresh token, or `None` if it has none stored.
    pub fn load(self, sub: &str) -> Result<Option<Zeroizing<String>>, VaultError> {
        self.rt.block_on(async {
            let Some(item) =
                self.keyring.search_items(&Self::attributes(sub)).await.map_err(store_error)?.into_iter().next()
            else {
                return Ok(None);
            };
            item.unlock().await.map_err(store_error)?;
            let secret = item.secret().await.map_err(store_error)?;
            let token = secret.as_str().ok_or_else(|| VaultError::Store("token is not text".into()))?;
            Ok(Some(Zeroizing::new(token.to_owned())))
        })
    }

    /// Removes an account's token, as Remove Account does.
    pub fn delete(self, sub: &str) -> Result<(), VaultError> {
        self.rt.block_on(self.keyring.delete(&Self::attributes(sub))).map_err(store_error)
    }
}

#[cfg(not(target_os = "linux"))]
impl Vault {
    pub fn open() -> Result<Vault, VaultError> {
        #[cfg(target_os = "macos")]
        use apple_native_keyring_store::keychain::Store;
        #[cfg(target_os = "windows")]
        use windows_native_keyring_store::Store;

        let store = Store::new().map_err(|e| VaultError::Unavailable(e.to_string()))?;
        Ok(Vault { store })
    }

    fn entry(&self, sub: &str) -> Result<keyring_core::Entry, VaultError> {
        self.store.build(SERVICE, sub, None).map_err(store_error)
    }

    /// Stores or replaces an account's refresh token.
    pub fn save(self, sub: &str, refresh_token: &str) -> Result<(), VaultError> {
        self.entry(sub)?.set_password(refresh_token).map_err(store_error)
    }

    /// An account's refresh token, or `None` if it has none stored.
    pub fn load(self, sub: &str) -> Result<Option<Zeroizing<String>>, VaultError> {
        match self.entry(sub)?.get_password() {
            Ok(token) => Ok(Some(Zeroizing::new(token))),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(store_error(e)),
        }
    }

    /// Removes an account's token, as Remove Account does.
    pub fn delete(self, sub: &str) -> Result<(), VaultError> {
        match self.entry(sub)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(store_error(e)),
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
        let vault = || Vault::open().unwrap();
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let sub = format!("layang-test-{}-{nanos}", std::process::id());
        assert_eq!(vault().load(&sub).unwrap(), None);
        vault().save(&sub, "1//first").unwrap();
        assert_eq!(vault().load(&sub).unwrap().unwrap().as_str(), "1//first");
        vault().save(&sub, "1//second").unwrap();
        assert_eq!(vault().load(&sub).unwrap().unwrap().as_str(), "1//second");
        vault().delete(&sub).unwrap();
        assert_eq!(vault().load(&sub).unwrap(), None);
        vault().delete(&sub).unwrap();
    }
}
