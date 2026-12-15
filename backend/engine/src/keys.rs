//! Key material.
//!
//! There is one secret per user: the 32-byte [`RootKey`]. It lives in the OS
//! keychain and is what the recovery code encodes. Nothing is ever encrypted
//! with it directly; purpose-specific keys are derived from it, so one recovery
//! code covers both the local database and, later, synced content.

use std::fmt::{self, Write as _};

use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroize;

use crate::error::{Error, Result};

pub const KEY_LEN: usize = 32;

// These labels are part of the on-disk format. Changing one makes every
// existing database (or synced record) unreadable.
const HKDF_SALT: &[u8] = b"daybook/v1";
const INFO_DATABASE: &[u8] = b"daybook/v1/database";
const INFO_SYNC: &[u8] = b"daybook/v1/sync";

pub struct RootKey([u8; KEY_LEN]);

impl RootKey {
    pub fn generate() -> Result<Self> {
        let mut bytes = [0u8; KEY_LEN];
        getrandom::fill(&mut bytes).map_err(|e| Error::Random(e.to_string()))?;
        Ok(Self(bytes))
    }

    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }

    pub fn from_slice(bytes: &[u8]) -> Option<Self> {
        <[u8; KEY_LEN]>::try_from(bytes).ok().map(Self)
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    /// The key SQLCipher encrypts the local database with.
    pub fn database_key(&self) -> DerivedKey {
        self.derive(INFO_DATABASE)
    }

    /// The key content will be encrypted with before it is uploaded for sync.
    pub fn sync_key(&self) -> DerivedKey {
        self.derive(INFO_SYNC)
    }

    fn derive(&self, info: &[u8]) -> DerivedKey {
        let hkdf = Hkdf::<Sha256>::new(Some(HKDF_SALT), &self.0);
        let mut out = [0u8; KEY_LEN];
        #[expect(
            clippy::expect_used,
            reason = "HKDF-SHA256 only fails for outputs over 8160 bytes; this one is always 32"
        )]
        hkdf.expand(info, &mut out)
            .expect("32 bytes is a valid HKDF-SHA256 output length");
        DerivedKey(out)
    }
}

impl Clone for RootKey {
    fn clone(&self) -> Self {
        Self(self.0)
    }
}

impl Drop for RootKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for RootKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RootKey(..)")
    }
}

pub struct DerivedKey([u8; KEY_LEN]);

impl DerivedKey {
    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

impl Drop for DerivedKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for DerivedKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DerivedKey(..)")
    }
}

pub(crate) fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing to a `String` cannot fail.
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub(crate) fn from_hex(text: &str) -> Option<Vec<u8>> {
    let (pairs, leftover) = text.as_bytes().as_chunks::<2>();
    if !leftover.is_empty() {
        return None;
    }
    pairs
        .iter()
        .map(|[high, low]| Some((hex_value(*high)? << 4) | hex_value(*low)?))
        .collect()
}

fn hex_value(digit: u8) -> Option<u8> {
    char::from(digit)
        .to_digit(16)
        .and_then(|value| u8::try_from(value).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derived_keys_are_stable_and_distinct() {
        let root = RootKey::from_bytes([7u8; KEY_LEN]);
        let db = root.database_key();
        let sync = root.sync_key();

        assert_eq!(db.as_bytes(), root.database_key().as_bytes());
        assert_ne!(db.as_bytes(), sync.as_bytes());
        assert_ne!(db.as_bytes(), root.as_bytes());
    }

    /// Pins the derivation. If this fails, existing databases would no longer open.
    #[test]
    fn database_key_derivation_is_pinned() {
        let root = RootKey::from_bytes([0u8; KEY_LEN]);
        assert_eq!(
            to_hex(root.database_key().as_bytes()),
            "20207d46615aa00216006e0e93dcde4dee60c97da995ab09a425370e6f413921"
        );
        assert_eq!(
            to_hex(root.sync_key().as_bytes()),
            "b189b7d3dd7671635bd4acb79057ba97dd290c3d8a474243eb8b5bff74af86e4"
        );
    }

    #[test]
    fn generated_keys_differ() {
        let a = RootKey::generate().expect("random");
        let b = RootKey::generate().expect("random");
        assert_ne!(a.as_bytes(), b.as_bytes());
    }

    #[test]
    fn hex_round_trip() {
        let bytes = [0x00, 0x0f, 0xa5, 0xff];
        assert_eq!(to_hex(&bytes), "000fa5ff");
        assert_eq!(from_hex("000fa5ff"), Some(bytes.to_vec()));
        assert_eq!(from_hex("abc"), None);
        assert_eq!(from_hex("zz"), None);
    }

    #[test]
    fn debug_output_hides_the_key() {
        let root = RootKey::from_bytes([0xab; KEY_LEN]);
        assert_eq!(format!("{root:?}"), "RootKey(..)");
    }
}
