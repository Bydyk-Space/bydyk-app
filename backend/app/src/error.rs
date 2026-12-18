//! The error shape commands return to the frontend.

use engine::Error;
use serde::Serialize;

/// A stable code the UI can branch on, plus a message it can show as is.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommandError {
    pub(crate) code: ErrorCode,
    pub(crate) message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ErrorCode {
    Locked,
    AlreadySetUp,
    InvalidRecoveryCode,
    /// A valid recovery code or key, but for a different database.
    WrongKey,
    WrongPassphrase,
    PassphraseRequired,
    PassphraseTooShort,
    Keychain,
    DatabaseTooNew,
    /// The item was deleted or never existed; the view is probably stale.
    NotFound,
    /// The input was not accepted. The message says why and can be shown as is.
    Invalid,
    /// The app could not start; the message says why.
    Startup,
    Internal,
}

impl CommandError {
    pub(crate) fn startup(message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::Startup,
            message: message.into(),
        }
    }
}

impl CommandError {
    /// Something outside the engine went wrong; logged like the engine's own.
    pub(crate) fn internal(message: impl Into<String>) -> Self {
        let message = message.into();
        log::error!("command failed: {message}");
        Self {
            code: ErrorCode::Internal,
            message,
        }
    }
}

impl From<Error> for CommandError {
    fn from(error: Error) -> Self {
        let code = match &error {
            Error::Locked => ErrorCode::Locked,
            Error::AlreadySetUp => ErrorCode::AlreadySetUp,
            Error::InvalidRecoveryCode => ErrorCode::InvalidRecoveryCode,
            Error::WrongKey => ErrorCode::WrongKey,
            Error::WrongPassphrase => ErrorCode::WrongPassphrase,
            Error::PassphraseRequired => ErrorCode::PassphraseRequired,
            Error::PassphraseTooShort { .. } => ErrorCode::PassphraseTooShort,
            Error::KeyStore(_) => ErrorCode::Keychain,
            Error::DatabaseTooNew { .. } => ErrorCode::DatabaseTooNew,
            Error::NotFound(_) => ErrorCode::NotFound,
            Error::Invalid(_) => ErrorCode::Invalid,
            Error::Database(_)
            | Error::Io(_)
            | Error::EncryptionUnavailable
            | Error::KeyFileDamaged { .. }
            | Error::Random(_)
            | Error::Internal(_) => ErrorCode::Internal,
        };
        if code == ErrorCode::Internal {
            log::error!("command failed: {error}");
        }
        Self {
            code,
            message: error.to_string(),
        }
    }
}
