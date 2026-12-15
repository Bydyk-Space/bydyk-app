//! Root key storage for the desktop shell.

#[cfg(debug_assertions)]
use std::path::PathBuf;

use engine::keys::RootKey;
use engine::keystore::KeyStore;
use engine::{Error, Result};
use keyring::Entry;
use zeroize::Zeroize;

const ACCOUNT: &str = "root-key";

/// The operating system's keychain: Keychain Services on macOS, Credential
/// Manager on Windows, the Secret Service on Linux.
#[derive(Debug)]
pub(crate) struct OsKeyStore {
    service: String,
}

impl OsKeyStore {
    pub(crate) fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self) -> Result<Entry> {
        Entry::new(&self.service, ACCOUNT).map_err(|e| keychain_error(&e))
    }
}

impl KeyStore for OsKeyStore {
    fn is_available(&self) -> bool {
        match Entry::store_status() {
            Ok(()) => true,
            Err(e) => {
                log::warn!("no system keychain: {e}");
                false
            }
        }
    }

    fn load(&self) -> Result<Option<RootKey>> {
        match self.entry()?.get_secret() {
            Ok(mut bytes) => {
                let key = RootKey::from_slice(&bytes);
                bytes.zeroize();
                key.map(Some).ok_or_else(|| {
                    Error::KeyStore("the stored key has an unexpected length".into())
                })
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(keychain_error(&e)),
        }
    }

    fn store(&self, key: &RootKey) -> Result<()> {
        self.entry()?
            .set_secret(key.as_bytes())
            .map_err(|e| keychain_error(&e))
    }

    fn delete(&self) -> Result<()> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(keychain_error(&e)),
        }
    }
}

fn keychain_error(error: &keyring::Error) -> Error {
    Error::KeyStore(error.to_string())
}

/// Development only: keeps the key in a plain file next to the dev database.
///
/// macOS ties a keychain entry to the exact binary that created it, so every
/// rebuild of an unsigned debug binary triggers a keychain password prompt.
/// Debug builds use this store unless `DAYBOOK_KEYSTORE=os` is set. It is
/// compiled out of release builds.
#[cfg(debug_assertions)]
#[derive(Debug)]
pub(crate) struct DevFileKeyStore {
    path: PathBuf,
}

#[cfg(debug_assertions)]
impl DevFileKeyStore {
    pub(crate) fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
}

#[cfg(debug_assertions)]
impl KeyStore for DevFileKeyStore {
    fn is_available(&self) -> bool {
        true
    }

    fn load(&self) -> Result<Option<RootKey>> {
        match std::fs::read(&self.path) {
            Ok(bytes) => RootKey::from_slice(&bytes)
                .map(Some)
                .ok_or_else(|| Error::KeyStore("the dev key file has an unexpected length".into())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn store(&self, key: &RootKey) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Ok(std::fs::write(&self.path, key.as_bytes())?)
    }

    fn delete(&self) -> Result<()> {
        match std::fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Talks to the real system keychain, so it is not part of the normal run:
    /// `cargo test -p app -- --ignored os_keychain`
    #[test]
    #[ignore = "uses the real system keychain"]
    fn os_keychain_round_trip() {
        let store = OsKeyStore::new("app.daybook.test");
        assert!(store.is_available());
        store.delete().expect("clean start");
        assert!(store.load().expect("load").is_none());

        let key = RootKey::generate().expect("random");
        store.store(&key).expect("store");
        assert_eq!(
            store.load().expect("load").expect("present").as_bytes(),
            key.as_bytes()
        );

        store.delete().expect("delete");
        assert!(store.load().expect("load").is_none());
        store.delete().expect("deleting a missing entry is fine");
    }

    #[cfg(debug_assertions)]
    #[test]
    fn dev_file_store_round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = DevFileKeyStore::new(dir.path().join("nested").join("dev-root.key"));
        assert!(store.load().expect("load").is_none());

        let key = RootKey::generate().expect("random");
        store.store(&key).expect("store");
        assert_eq!(
            store.load().expect("load").expect("present").as_bytes(),
            key.as_bytes()
        );
        store.delete().expect("delete");
        assert!(store.load().expect("load").is_none());
    }
}
