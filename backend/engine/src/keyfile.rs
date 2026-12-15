//! Passphrase-protected key file: the fallback for systems with no keychain.
//!
//! The root key is encrypted with XChaCha20-Poly1305 under a key derived from
//! the passphrase with Argon2id. The file is JSON so it can be inspected, and
//! it records the Argon2 parameters used, so they can be raised later without
//! breaking existing files.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use crate::error::{Error, Result};
use crate::keys::{KEY_LEN, RootKey, from_hex, to_hex};

pub const MIN_PASSPHRASE_CHARS: usize = 8;

const FORMAT_VERSION: u32 = 1;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 24;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct KdfParams {
    /// Memory in KiB.
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self {
            memory_kib: 64 * 1024,
            iterations: 3,
            parallelism: 1,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Contents {
    version: u32,
    kdf: String,
    #[serde(flatten)]
    params: KdfParams,
    salt: String,
    nonce: String,
    ciphertext: String,
}

#[derive(Debug)]
pub struct KeyFile {
    path: PathBuf,
    params: KdfParams,
}

impl KeyFile {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            params: KdfParams::default(),
        }
    }

    /// Overrides the parameters used when writing. Reading always uses the
    /// parameters recorded in the file.
    #[must_use]
    pub fn with_params(mut self, params: KdfParams) -> Self {
        self.params = params;
        self
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn exists(&self) -> bool {
        self.path.is_file()
    }

    pub fn write(&self, key: &RootKey, passphrase: &str) -> Result<()> {
        check_passphrase(passphrase)?;

        let mut salt = [0u8; SALT_LEN];
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::fill(&mut salt).map_err(|e| Error::Random(e.to_string()))?;
        getrandom::fill(&mut nonce).map_err(|e| Error::Random(e.to_string()))?;

        let mut wrapping_key = derive(passphrase, &salt, self.params)?;
        let cipher = XChaCha20Poly1305::new_from_slice(&wrapping_key)
            .map_err(|e| Error::Internal(e.to_string()))?;
        wrapping_key.zeroize();
        let ciphertext = cipher
            .encrypt(&XNonce::from(nonce), key.as_bytes().as_slice())
            .map_err(|e| Error::Internal(format!("could not encrypt the key: {e}")))?;

        let contents = Contents {
            version: FORMAT_VERSION,
            kdf: "argon2id".into(),
            params: self.params,
            salt: to_hex(&salt),
            nonce: to_hex(&nonce),
            ciphertext: to_hex(&ciphertext),
        };
        let json =
            serde_json::to_string_pretty(&contents).map_err(|e| Error::Internal(e.to_string()))?;

        // Write beside the target and rename, so a crash cannot leave half a file.
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temporary = self.path.with_extension("tmp");
        {
            let mut file = fs::File::create(&temporary)?;
            file.write_all(json.as_bytes())?;
            file.sync_all()?;
        }
        fs::rename(&temporary, &self.path)?;
        Ok(())
    }

    pub fn read(&self, passphrase: &str) -> Result<RootKey> {
        let damaged = |reason: &str| Error::KeyFileDamaged {
            path: self.path.clone(),
            reason: reason.to_string(),
        };

        let text = fs::read_to_string(&self.path)?;
        let contents: Contents =
            serde_json::from_str(&text).map_err(|e| damaged(&e.to_string()))?;
        if contents.version != FORMAT_VERSION || contents.kdf != "argon2id" {
            return Err(damaged("unsupported format"));
        }
        let salt = from_hex(&contents.salt).ok_or_else(|| damaged("bad salt"))?;
        let nonce: [u8; NONCE_LEN] = from_hex(&contents.nonce)
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or_else(|| damaged("bad nonce"))?;
        let ciphertext = from_hex(&contents.ciphertext).ok_or_else(|| damaged("bad ciphertext"))?;

        let mut wrapping_key =
            derive(passphrase, &salt, contents.params).map_err(|e| damaged(&e.to_string()))?;
        let cipher = XChaCha20Poly1305::new_from_slice(&wrapping_key)
            .map_err(|e| Error::Internal(e.to_string()))?;
        wrapping_key.zeroize();

        // Authenticated decryption fails for a wrong passphrase and for a
        // modified file alike; the passphrase is by far the likelier cause.
        let mut plaintext = cipher
            .decrypt(&XNonce::from(nonce), ciphertext.as_slice())
            .map_err(|_| Error::WrongPassphrase)?;
        let key = RootKey::from_slice(&plaintext);
        plaintext.zeroize();
        key.ok_or_else(|| damaged("unexpected key length"))
    }

    pub fn remove(&self) -> Result<()> {
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

pub fn check_passphrase(passphrase: &str) -> Result<()> {
    if passphrase.chars().count() < MIN_PASSPHRASE_CHARS {
        return Err(Error::PassphraseTooShort {
            min: MIN_PASSPHRASE_CHARS,
        });
    }
    Ok(())
}

fn derive(passphrase: &str, salt: &[u8], params: KdfParams) -> Result<[u8; KEY_LEN]> {
    let params = Params::new(
        params.memory_kib,
        params.iterations,
        params.parallelism,
        Some(KEY_LEN),
    )
    .map_err(|e| Error::Internal(format!("bad key-derivation parameters: {e}")))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = [0u8; KEY_LEN];
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, &mut out)
        .map_err(|e| Error::Internal(format!("key derivation failed: {e}")))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Small parameters so the tests are quick. Real files use the defaults.
    fn quick() -> KdfParams {
        KdfParams {
            memory_kib: 64,
            iterations: 1,
            parallelism: 1,
        }
    }

    fn key_file(dir: &tempfile::TempDir) -> KeyFile {
        KeyFile::new(dir.path().join("key.json")).with_params(quick())
    }

    #[test]
    fn round_trips_with_the_right_passphrase() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = key_file(&dir);
        let key = RootKey::generate().expect("random");

        assert!(!file.exists());
        file.write(&key, "correct horse").expect("write");
        assert!(file.exists());
        assert_eq!(
            file.read("correct horse").expect("read").as_bytes(),
            key.as_bytes()
        );
    }

    #[test]
    fn rejects_the_wrong_passphrase() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = key_file(&dir);
        file.write(&RootKey::generate().expect("random"), "correct horse")
            .expect("write");
        assert!(matches!(
            file.read("wrong horse!"),
            Err(Error::WrongPassphrase)
        ));
    }

    #[test]
    fn rejects_short_passphrases() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = key_file(&dir);
        let key = RootKey::generate().expect("random");
        assert!(matches!(
            file.write(&key, "short"),
            Err(Error::PassphraseTooShort { .. })
        ));
        assert!(!file.exists());
    }

    #[test]
    fn the_file_does_not_contain_the_key() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = key_file(&dir);
        let key = RootKey::from_bytes([0xab; KEY_LEN]);
        file.write(&key, "correct horse").expect("write");
        let text = fs::read_to_string(file.path()).expect("read");
        assert!(!text.contains(&to_hex(key.as_bytes())));
    }

    #[test]
    fn reports_a_damaged_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = key_file(&dir);
        fs::write(file.path(), "not json").expect("write");
        assert!(matches!(
            file.read("correct horse"),
            Err(Error::KeyFileDamaged { .. })
        ));
    }

    #[test]
    fn default_parameters_work() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = KeyFile::new(dir.path().join("key.json"));
        let key = RootKey::generate().expect("random");
        file.write(&key, "correct horse").expect("write");
        assert_eq!(
            file.read("correct horse").expect("read").as_bytes(),
            key.as_bytes()
        );
    }
}
