//! The recovery code: the root key written out so a person can keep it.
//!
//! Format: the 32 key bytes followed by a 3-byte checksum, encoded in Crockford
//! base32 (no I, L, O or U) as 56 characters, shown as 14 groups of 4:
//!
//! ```text
//! 0A1B-2C3D-....-....
//! ```
//!
//! Reading is forgiving: case, spaces and dashes are ignored, and the letters
//! Crockford leaves out are mapped to the digits they resemble (I and L to 1,
//! O to 0). The checksum catches typing mistakes before the key is tried.

use std::fs;
use std::io::Write;
use std::path::Path;

use sha2::{Digest, Sha256};
use zeroize::Zeroize;

use crate::error::{Error, Result};
use crate::keys::{KEY_LEN, RootKey};

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CHECKSUM_LEN: usize = 3;
const PAYLOAD_LEN: usize = KEY_LEN + CHECKSUM_LEN; // 35 bytes = 280 bits = 56 symbols exactly
const CODE_LEN: usize = PAYLOAD_LEN * 8 / 5;
const GROUP_LEN: usize = 4;
const CHECKSUM_DOMAIN: &[u8] = b"daybook/v1/recovery-code";

pub fn encode(key: &RootKey) -> String {
    let mut payload = [0u8; PAYLOAD_LEN];
    payload[..KEY_LEN].copy_from_slice(key.as_bytes());
    payload[KEY_LEN..].copy_from_slice(&checksum(key.as_bytes()));

    let mut out = String::with_capacity(CODE_LEN + CODE_LEN / GROUP_LEN);
    let mut buffer: u32 = 0;
    let mut bits = 0;
    let mut written = 0;
    for byte in payload {
        buffer = (buffer << 8) | u32::from(byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            let index = (buffer >> bits) & 0x1f;
            if written > 0 && written % GROUP_LEN == 0 {
                out.push('-');
            }
            out.push(symbol(index));
            written += 1;
        }
        buffer &= (1 << bits) - 1;
    }
    payload.zeroize();
    out
}

pub fn decode(code: &str) -> Result<RootKey> {
    let mut payload = [0u8; PAYLOAD_LEN];
    let mut buffer: u32 = 0;
    let mut bits = 0;
    let mut symbols = 0;
    let mut filled = 0;

    for ch in code.chars() {
        if ch.is_whitespace() || ch == '-' {
            continue;
        }
        let value = symbol_value(ch).ok_or(Error::InvalidRecoveryCode)?;
        symbols += 1;
        if symbols > CODE_LEN {
            return Err(Error::InvalidRecoveryCode);
        }
        buffer = (buffer << 5) | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            // The low byte of the shifted buffer is the next payload byte.
            let [.., byte] = (buffer >> bits).to_be_bytes();
            *payload.get_mut(filled).ok_or(Error::InvalidRecoveryCode)? = byte;
            filled += 1;
            buffer &= (1 << bits) - 1;
        }
    }

    if symbols != CODE_LEN {
        payload.zeroize();
        return Err(Error::InvalidRecoveryCode);
    }

    let mut key_bytes = [0u8; KEY_LEN];
    key_bytes.copy_from_slice(&payload[..KEY_LEN]);
    let checksum_ok = checksum(&key_bytes) == payload[KEY_LEN..];
    payload.zeroize();

    if !checksum_ok {
        key_bytes.zeroize();
        return Err(Error::InvalidRecoveryCode);
    }
    Ok(RootKey::from_bytes(key_bytes))
}

/// The suggested name for a saved recovery code.
pub const FILE_NAME: &str = "daybook-recovery-code.txt";

/// The text of a recovery-code file: the code and what it is for.
pub fn document(code: &str) -> String {
    format!(
        "Daybook recovery code\n\
         \n\
         {code}\n\
         \n\
         This code unlocks your Daybook data. You need it if this computer's key is\n\
         ever lost, and once on each new device. Daybook cannot recover it for you.\n\
         \n\
         Anyone who has this code can read your data, so keep this file somewhere\n\
         only you can reach, such as a password manager or an encrypted drive.\n"
    )
}

/// Writes the recovery-code file, replacing any file already at `path`.
/// On Unix the file is readable and writable by its owner only.
pub fn save(path: &Path, code: &str) -> Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    // `mode` only applies when the file is created; tighten one that existed.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(document(code).as_bytes())?;
    file.sync_all()?;
    Ok(())
}

fn checksum(key: &[u8; KEY_LEN]) -> [u8; CHECKSUM_LEN] {
    let digest = Sha256::new()
        .chain_update(CHECKSUM_DOMAIN)
        .chain_update(key)
        .finalize();
    let mut out = [0u8; CHECKSUM_LEN];
    for (target, source) in out.iter_mut().zip(digest.iter()) {
        *target = *source;
    }
    out
}

/// The alphabet symbol for a five-bit value.
fn symbol(value: u32) -> char {
    #[expect(
        clippy::indexing_slicing,
        reason = "the index is masked to five bits and the alphabet has 32 symbols"
    )]
    char::from(ALPHABET[(value & 0x1f) as usize])
}

fn symbol_value(ch: char) -> Option<u32> {
    let upper = ch.to_ascii_uppercase();
    let normalised = match upper {
        'I' | 'L' => '1',
        'O' => '0',
        other => other,
    };
    ALPHABET
        .iter()
        .position(|&symbol| char::from(symbol) == normalised)
        .and_then(|index| u32::try_from(index).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> RootKey {
        let mut bytes = [0u8; KEY_LEN];
        for (i, byte) in (0u8..).zip(bytes.iter_mut()) {
            *byte = i * 7 + 3;
        }
        RootKey::from_bytes(bytes)
    }

    #[test]
    fn round_trips() {
        let key = sample();
        let code = encode(&key);
        assert_eq!(decode(&code).expect("valid").as_bytes(), key.as_bytes());
    }

    #[test]
    fn has_the_documented_shape() {
        let code = encode(&sample());
        let groups: Vec<&str> = code.split('-').collect();
        assert_eq!(groups.len(), 14);
        assert!(groups.iter().all(|group| group.len() == 4));
        assert!(
            code.chars()
                .all(|ch| ch == '-' || ALPHABET.contains(&(ch as u8)))
        );
    }

    /// Pins the format. If this fails, codes people have written down stop working.
    #[test]
    fn encoding_is_pinned() {
        let key = RootKey::from_bytes([0u8; KEY_LEN]);
        assert_eq!(
            encode(&key),
            "0000-0000-0000-0000-0000-0000-0000-0000-0000-0000-0000-0000-0000-19DR"
        );
    }

    #[test]
    fn reading_is_forgiving() {
        let key = sample();
        let code = encode(&key);
        let messy = format!("  {}  ", code.to_lowercase().replace('-', " "));
        assert_eq!(decode(&messy).expect("valid").as_bytes(), key.as_bytes());

        let lookalikes: String = code
            .chars()
            .map(|ch| match ch {
                '1' => 'l',
                '0' => 'O',
                other => other,
            })
            .collect();
        assert_eq!(
            decode(&lookalikes).expect("valid").as_bytes(),
            key.as_bytes()
        );
    }

    #[test]
    fn rejects_a_single_wrong_character() {
        let code = encode(&sample());
        for position in [0, 10, code.len() - 1] {
            let mut chars: Vec<char> = code.chars().collect();
            if chars[position] == '-' {
                continue;
            }
            chars[position] = if chars[position] == 'Z' { 'Y' } else { 'Z' };
            let tampered: String = chars.into_iter().collect();
            assert!(matches!(decode(&tampered), Err(Error::InvalidRecoveryCode)));
        }
    }

    #[test]
    fn a_saved_file_holds_the_code_and_reads_back() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(FILE_NAME);
        let key = sample();
        let code = encode(&key);

        // Saving over an existing, loosely protected file replaces and tightens it.
        fs::write(
            &path,
            "something else entirely, and longer than the new text ".repeat(20),
        )
        .expect("existing file");
        save(&path, &code).expect("save");

        let text = fs::read_to_string(&path).expect("read");
        assert_eq!(text, document(&code));
        let line = text
            .lines()
            .find(|line| line.contains('-') && !line.contains(' '))
            .expect("the code is on a line of its own");
        assert_eq!(decode(line).expect("valid").as_bytes(), key.as_bytes());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).expect("metadata").permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "only the owner can read the file");
        }
    }

    #[test]
    fn rejects_wrong_length_and_bad_symbols() {
        let code = encode(&sample());
        assert!(decode("").is_err());
        let mut one_short = code.clone();
        one_short.pop();
        assert!(decode(&one_short).is_err());
        assert!(decode(&format!("{code}0")).is_err());
        assert!(decode(&code.replacen(|c: char| c != '-', "U", 1)).is_err());
        assert!(decode(&code.replacen(|c: char| c != '-', "!", 1)).is_err());
    }
}
