use std::path::PathBuf;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("file error: {0}")]
    Io(#[from] std::io::Error),

    /// The key is well-formed but is not the key this database was created with.
    #[error("this key does not open the database")]
    WrongKey,

    /// The linked SQLite library has no encryption support. Daybook refuses to
    /// continue instead of writing a plain file.
    #[error("database encryption is not available in this build")]
    EncryptionUnavailable,

    #[error("the recovery code is not valid")]
    InvalidRecoveryCode,

    #[error("the passphrase is not correct")]
    WrongPassphrase,

    #[error("a passphrase is required because no system keychain is available")]
    PassphraseRequired,

    #[error("the passphrase must be at least {min} characters long")]
    PassphraseTooShort { min: usize },

    #[error("the key file at {path} is damaged: {reason}")]
    KeyFileDamaged { path: PathBuf, reason: String },

    #[error("system keychain error: {0}")]
    KeyStore(String),

    #[error("Daybook is locked")]
    Locked,

    #[error("Daybook is already set up")]
    AlreadySetUp,

    #[error(
        "this database was written by a newer version of Daybook (schema {found}, this version supports up to {supported})"
    )]
    DatabaseTooNew { found: u32, supported: u32 },

    #[error("could not get random bytes from the operating system: {0}")]
    Random(String),

    #[error("that {0} no longer exists")]
    NotFound(&'static str),

    /// The user's input cannot be accepted. The message says why and is fit to show.
    #[error("{0}")]
    Invalid(String),

    /// Something that should not happen: a bug or damaged data.
    #[error("{0}")]
    Internal(String),
}
