//! Where the root key is kept between launches.
//!
//! The core only defines the interface. The desktop shell supplies the
//! implementation backed by the OS keychain; mobile shells will supply theirs.

use std::sync::Mutex;

use crate::error::{Error, Result};
use crate::keys::RootKey;

pub trait KeyStore: Send {
    /// Whether a secure store exists on this system at all. When it does not
    /// (for example a Linux session with no keyring service), Daybook falls
    /// back to a passphrase-protected key file.
    fn is_available(&self) -> bool;

    /// The stored key, or `None` if there is no entry.
    fn load(&self) -> Result<Option<RootKey>>;

    fn store(&self, key: &RootKey) -> Result<()>;

    /// Removes the entry. Succeeds if there was none.
    fn delete(&self) -> Result<()>;
}

/// A key store that lives in memory. For tests.
#[derive(Debug, Default)]
pub struct MemoryKeyStore {
    state: Mutex<MemoryState>,
}

#[derive(Debug, Default)]
struct MemoryState {
    key: Option<RootKey>,
    unavailable: bool,
}

impl MemoryKeyStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// A store that reports no secure storage, like a system without a keyring.
    pub fn unavailable() -> Self {
        Self {
            state: Mutex::new(MemoryState {
                key: None,
                unavailable: true,
            }),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, MemoryState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl KeyStore for MemoryKeyStore {
    fn is_available(&self) -> bool {
        !self.state().unavailable
    }

    fn load(&self) -> Result<Option<RootKey>> {
        let state = self.state();
        if state.unavailable {
            return Err(Error::KeyStore("no secure storage".into()));
        }
        Ok(state.key.clone())
    }

    fn store(&self, key: &RootKey) -> Result<()> {
        let mut state = self.state();
        if state.unavailable {
            return Err(Error::KeyStore("no secure storage".into()));
        }
        state.key = Some(key.clone());
        Ok(())
    }

    fn delete(&self) -> Result<()> {
        self.state().key = None;
        Ok(())
    }
}

impl<T: KeyStore + Sync> KeyStore for std::sync::Arc<T> {
    fn is_available(&self) -> bool {
        (**self).is_available()
    }

    fn load(&self) -> Result<Option<RootKey>> {
        (**self).load()
    }

    fn store(&self, key: &RootKey) -> Result<()> {
        (**self).store(key)
    }

    fn delete(&self) -> Result<()> {
        (**self).delete()
    }
}

impl KeyStore for Box<dyn KeyStore> {
    fn is_available(&self) -> bool {
        (**self).is_available()
    }

    fn load(&self) -> Result<Option<RootKey>> {
        (**self).load()
    }

    fn store(&self, key: &RootKey) -> Result<()> {
        (**self).store(key)
    }

    fn delete(&self) -> Result<()> {
        (**self).delete()
    }
}
