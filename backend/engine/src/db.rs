//! Opening the encrypted database.
//!
//! Every database Daybook opens is encrypted with SQLCipher. There is no
//! unencrypted mode and no fallback: if encryption is not available in the
//! linked SQLite, or the key is wrong, opening fails.

use std::path::Path;

use rusqlite::{Connection, ErrorCode};
use zeroize::Zeroize;

use crate::error::{Error, Result};
use crate::keys::{DerivedKey, to_hex};

/// Opens the database at `path`, creating it if it does not exist.
pub fn open(path: &Path, key: &DerivedKey) -> Result<Connection> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let conn = Connection::open(path)?;
    unlock(&conn, key)?;
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA busy_timeout = 5000;",
    )?;
    Ok(conn)
}

fn unlock(conn: &Connection, key: &DerivedKey) -> Result<()> {
    // A raw key (x'..') skips SQLCipher's own passphrase stretching; ours is
    // already a full-strength 256-bit key.
    let mut pragma = format!("PRAGMA key = \"x'{}'\";", to_hex(key.as_bytes()));
    let keyed = conn.execute_batch(&pragma);
    pragma.zeroize();
    keyed?;

    // Plain SQLite silently ignores `PRAGMA key`. `cipher_version` only answers
    // when SQLCipher is really there, so this is what guarantees encryption.
    let cipher_version: Option<String> = conn
        .query_row("PRAGMA cipher_version", [], |row| row.get(0))
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(other),
        })?;
    if cipher_version.is_none_or(|v| v.is_empty()) {
        return Err(Error::EncryptionUnavailable);
    }

    // The key is only checked when the first page is read.
    match conn.query_row("SELECT count(*) FROM sqlite_master", [], |row| {
        row.get::<_, i64>(0)
    }) {
        Ok(_) => Ok(()),
        Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == ErrorCode::NotADatabase => {
            Err(Error::WrongKey)
        }
        Err(e) => Err(e.into()),
    }
}

/// True if the file starts with the plain SQLite header, meaning it is not encrypted.
pub fn is_plain_sqlite(path: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    let mut header = [0u8; 16];
    let mut file = std::fs::File::open(path)?;
    match file.read_exact(&mut header) {
        Ok(()) => Ok(&header == b"SQLite format 3\0"),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{KEY_LEN, RootKey};

    fn key(seed: u8) -> DerivedKey {
        RootKey::from_bytes([seed; KEY_LEN]).database_key()
    }

    #[test]
    fn the_file_on_disk_is_encrypted() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("daybook.db");
        {
            let conn = open(&path, &key(1)).expect("open");
            conn.execute_batch(
                "CREATE TABLE notes (body TEXT);
                 INSERT INTO notes VALUES ('a very recognisable sentence');
                 PRAGMA wal_checkpoint(TRUNCATE);",
            )
            .expect("write");
        }

        assert!(!is_plain_sqlite(&path).expect("read header"));
        let bytes = std::fs::read(&path).expect("read file");
        let needle = b"a very recognisable sentence";
        assert!(!bytes.windows(needle.len()).any(|window| window == needle));
    }

    #[test]
    fn reopens_with_the_same_key() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("daybook.db");
        {
            let conn = open(&path, &key(1)).expect("open");
            conn.execute_batch("CREATE TABLE notes (body TEXT); INSERT INTO notes VALUES ('hi');")
                .expect("write");
        }
        let conn = open(&path, &key(1)).expect("reopen");
        let body: String = conn
            .query_row("SELECT body FROM notes", [], |row| row.get(0))
            .expect("read");
        assert_eq!(body, "hi");
    }

    #[test]
    fn refuses_the_wrong_key() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("daybook.db");
        {
            let conn = open(&path, &key(1)).expect("open");
            conn.execute_batch("CREATE TABLE notes (body TEXT);")
                .expect("write");
        }
        assert!(matches!(open(&path, &key(2)), Err(Error::WrongKey)));
    }

    #[test]
    fn refuses_a_plain_sqlite_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("plain.db");
        {
            let conn = Connection::open(&path).expect("open plain");
            conn.execute_batch("CREATE TABLE notes (body TEXT);")
                .expect("write");
        }
        assert!(is_plain_sqlite(&path).expect("read header"));
        assert!(matches!(open(&path, &key(1)), Err(Error::WrongKey)));
    }
}
