//! Checks an update archive's signature the way the app's updater
//! (tauri-plugin-updater) does, before a release publishes it: against the
//! public key built into the app, and for the version the release announces.
//! An archive that fails here would be refused by every installed copy.
//!
//! Usage: verify-update <archive> <signature file> <public key> <version>
//!
//! The signature file and the public key are base64, as Tauri writes the one
//! and stores the other (`plugins.updater.pubkey` in tauri.conf.json).

use std::process::ExitCode;
use std::{env, fs};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use minisign_verify::{PublicKey, Signature};

const USAGE: &str = "usage: verify-update <archive> <signature file> <public key> <version>";

#[expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command-line tool reports to the terminal"
)]
fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match verify(&args) {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("verify-update: {message}");
            ExitCode::FAILURE
        }
    }
}

fn verify(args: &[String]) -> Result<String, String> {
    let [archive, signature_file, public_key, version] = args else {
        return Err(USAGE.to_string());
    };
    let data = fs::read(archive).map_err(|e| format!("{archive}: {e}"))?;
    let signature =
        fs::read_to_string(signature_file).map_err(|e| format!("{signature_file}: {e}"))?;

    let public_key =
        PublicKey::decode(&base64_text(public_key)?).map_err(|e| format!("the public key: {e}"))?;
    let signature = Signature::decode(&base64_text(&signature)?)
        .map_err(|e| format!("{signature_file}: {e}"))?;
    public_key
        .verify(&data, &signature, true)
        .map_err(|e| format!("{archive} does not match its signature: {e}"))?;

    // Only trusted once the signature has been checked: it covers this comment.
    match signed_version(signature.trusted_comment()) {
        Some(signed) if signed == version => Ok(format!(
            "{archive}: signed with the app's key, for version {version}"
        )),
        Some(signed) => Err(format!(
            "{archive} was signed for version {signed}, not {version}"
        )),
        None => Err(format!("the signature of {archive} names no version")),
    }
}

/// Base64 that decodes to text, as the updater reads keys and signatures.
fn base64_text(base64: &str) -> Result<String, String> {
    let bytes = STANDARD
        .decode(base64.trim())
        .map_err(|e| format!("not base64: {e}"))?;
    String::from_utf8(bytes).map_err(|_| "base64 of something that is not text".to_string())
}

/// The `version` field of a trusted comment, which the Tauri CLI writes as
/// tab-separated `key:value` pairs: `timestamp:…\tfile:…\tversion:1.2.3`.
fn signed_version(trusted_comment: &str) -> Option<&str> {
    trusted_comment
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_read_from_the_trusted_comment() {
        let comment = "timestamp:1798150446\tfile:Bydyk.app.tar.gz\tversion:0.1.0";
        assert_eq!(signed_version(comment), Some("0.1.0"));
        assert_eq!(
            signed_version("timestamp:1798150446\tfile:Bydyk.app.tar.gz"),
            None
        );
    }

    #[test]
    fn four_arguments_are_needed() {
        assert_eq!(verify(&["only-one".to_string()]), Err(USAGE.to_string()));
    }

    #[test]
    fn keys_and_signatures_must_be_base64_text() {
        assert_eq!(
            base64_text(&STANDARD.encode("key\n")),
            Ok("key\n".to_string())
        );
        assert!(base64_text("not base64!").is_err());
        assert!(base64_text(&STANDARD.encode([0xff, 0xfe])).is_err());
    }
}
