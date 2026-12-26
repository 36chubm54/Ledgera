//! Keys a person's data is locked with, and the copies of them that a
//! recovery key opens.
//!
//! Used by `storage` for the ledger file and by `sync` for the group key, so it
//! depends on neither. Nothing here logs, and errors never hold a key.

pub mod key_file;
pub mod protected_copy;
pub mod recovery;
pub mod seal;
mod secret_key;

pub use key_file::KeyFile;
pub use secret_key::SecretKey;

use std::fmt;

/// Bytes in every symmetric key.
pub const KEY_BYTES: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultError {
    /// Not 24 characters of the alphabet: a typing mistake.
    RecoveryInvalid,
    /// A well-formed recovery key of something else.
    RecoveryWrong,
    /// Neither the password nor a recovery key of this protected copy.
    CopyWrong,
    /// The key file or a wrapped copy cannot be read.
    Damaged,
    Failed(String),
}

impl fmt::Display for VaultError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::RecoveryInvalid => "the recovery key is not valid",
            Self::RecoveryWrong => "wrong recovery key",
            Self::CopyWrong => "wrong password or recovery key",
            Self::Damaged => "the saved copy of the key is damaged",
            Self::Failed(detail) => detail,
        })
    }
}

impl std::error::Error for VaultError {}

pub type VaultResult<T> = Result<T, VaultError>;
