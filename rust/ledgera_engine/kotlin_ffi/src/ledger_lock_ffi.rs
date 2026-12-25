//! UniFFI surface of an encrypted ledger, used before `LedgeraEngine` exists.
//!
//! The app asks what the file is, takes the key from the system's password
//! store and unlocks the ledger; from then on the engine opens it by its path
//! alone. Nothing here logs, and no error holds a key or a path.

use std::fmt;
use std::path::Path;

use ledgera_engine_storage::{
    LedgerFileState, ledger_file_state, replace_locked_ledger, unlock_ledger,
};
use ledgera_engine_vault::{KeyFile, SecretKey, VaultError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LedgerFileKind {
    /// Opening creates a new ledger.
    Missing,
    Plain,
    Encrypted,
    /// Not a ledger any more; no key helps.
    Damaged,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LedgerLockDto {
    pub kind: LedgerFileKind,
    /// `None` when there is no readable key file, and then no recovery key helps.
    pub names: Option<LedgerKeyNamesDto>,
}

/// From the key file: what the keys are called in the password store.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LedgerKeyNamesDto {
    pub ledger_id: String,
    pub person_id: String,
}

/// For the password store.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct LedgerKeysDto {
    pub names: LedgerKeyNamesDto,
    pub ledger_key: String,
    pub person_key: String,
}

impl fmt::Debug for LedgerKeysDto {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "LedgerKeysDto({:?})", self.names)
    }
}

fn names(file: &KeyFile) -> LedgerKeyNamesDto {
    LedgerKeyNamesDto {
        ledger_id: file.ledger_id().to_owned(),
        person_id: file.person_id().to_owned(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Error)]
pub enum LedgerLockError {
    /// Not 24 characters of the alphabet: a typing mistake.
    RecoveryInvalid,
    RecoveryWrong,
    /// The key file is missing, unreadable or belongs to another ledger.
    NoKeyFile,
    Failed { detail: String },
}

impl fmt::Display for LedgerLockError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::RecoveryInvalid => "the recovery key is not valid",
            Self::RecoveryWrong => "wrong recovery key",
            Self::NoKeyFile => "there is no key file for this ledger",
            Self::Failed { detail } => detail,
        })
    }
}

impl std::error::Error for LedgerLockError {}

impl From<VaultError> for LedgerLockError {
    fn from(error: VaultError) -> Self {
        match error {
            VaultError::RecoveryInvalid => Self::RecoveryInvalid,
            VaultError::RecoveryWrong => Self::RecoveryWrong,
            VaultError::Damaged => Self::NoKeyFile,
            VaultError::Failed(detail) => Self::Failed { detail },
        }
    }
}

fn failed(detail: String) -> LedgerLockError {
    LedgerLockError::Failed { detail }
}

/// What the file is. Reads its first bytes only and changes nothing.
#[uniffi::export]
pub fn ledger_lock_state(db_path: String) -> Result<LedgerLockDto, LedgerLockError> {
    let kind = match ledger_file_state(&db_path).map_err(failed)? {
        LedgerFileState::Missing => LedgerFileKind::Missing,
        LedgerFileState::Plain => LedgerFileKind::Plain,
        LedgerFileState::Encrypted => LedgerFileKind::Encrypted,
        LedgerFileState::Damaged => LedgerFileKind::Damaged,
    };
    let names = if kind == LedgerFileKind::Encrypted {
        match KeyFile::read(Path::new(&db_path)) {
            Ok(file) => file.as_ref().map(names),
            Err(VaultError::Damaged) => None,
            Err(error) => return Err(error.into()),
        }
    } else {
        None
    };
    Ok(LedgerLockDto { kind, names })
}

/// Unlock with the key from the password store; false when it does not fit.
#[uniffi::export]
pub fn ledger_unlock(db_path: String, key: String) -> Result<bool, LedgerLockError> {
    let Ok(key) = SecretKey::from_hex(&key) else {
        return Ok(false);
    };
    unlock_ledger(&db_path, &key).map_err(failed)
}

/// Unlock with the person key, when the password store has only that one.
/// Returns the key of the ledger, or `None` when the person key does not fit.
#[uniffi::export]
pub fn ledger_unlock_as_person(
    db_path: String,
    person_key: String,
) -> Result<Option<String>, LedgerLockError> {
    let file = KeyFile::read(Path::new(&db_path))?.ok_or(LedgerLockError::NoKeyFile)?;
    let Ok(key) = SecretKey::from_hex(&person_key).and_then(|person| file.ledger_key(&person))
    else {
        return Ok(None);
    };
    let unlocked = unlock_ledger(&db_path, &key).map_err(failed)?;
    Ok(unlocked.then(|| key.to_hex().as_str().to_owned()))
}

/// Unlock with the recovery key. Returns the keys for the password store. Takes
/// a moment on purpose: guessing has to be slow.
#[uniffi::export]
pub fn ledger_recover(
    db_path: String,
    recovery_key: String,
) -> Result<LedgerKeysDto, LedgerLockError> {
    recover(&db_path, &recovery_key, false)
}

fn recover(
    db_path: &str,
    recovery_key: &str,
    fast: bool,
) -> Result<LedgerKeysDto, LedgerLockError> {
    let file = KeyFile::read(Path::new(db_path))?.ok_or(LedgerLockError::NoKeyFile)?;
    let opened = file.open(recovery_key, fast)?;
    if !unlock_ledger(db_path, &opened.ledger).map_err(failed)? {
        return Err(LedgerLockError::NoKeyFile);
    }
    Ok(LedgerKeysDto {
        names: names(&file),
        ledger_key: opened.ledger.to_hex().as_str().to_owned(),
        person_key: opened.person.to_hex().as_str().to_owned(),
    })
}

/// Put the locked ledger aside, next to where it was, for a new one or for the
/// one in `backup`. A backup that cannot be read changes nothing.
#[uniffi::export]
pub fn ledger_replace_locked(
    db_path: String,
    backup: Option<String>,
) -> Result<(), LedgerLockError> {
    replace_locked_ledger(&db_path, backup.as_deref())
        .map(|_| ())
        .map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LedgeraEngine;
    use ledgera_engine_storage::{encrypt_ledger, initialize_database, storage_release_ledger};
    use ledgera_engine_vault::{key_file, recovery};
    use std::fs;

    #[test]
    fn a_ledger_stays_locked_until_a_key_fits() {
        let folder = std::env::temp_dir().join(format!("ledgera-lock-ffi-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        // Encrypted under one name and moved to another: this process has not unlocked that one.
        let made = folder.join("made.db").to_str().unwrap().to_owned();
        let path = folder.join("ledgera.db").to_str().unwrap().to_owned();
        let state = || ledger_lock_state(path.clone()).unwrap();
        assert_eq!(state().kind, LedgerFileKind::Missing);
        initialize_database(&made).unwrap();
        let key = SecretKey::random();
        let recovery_key = recovery::generate();
        let (file, person) = KeyFile::first(&key, &recovery_key, true).unwrap();
        encrypt_ledger(&made, &key, &file).unwrap();
        storage_release_ledger(&made);
        let key_name = |ledger: &str| key_file::path_for(Path::new(ledger));
        fs::rename(&made, &path).unwrap();
        fs::rename(key_name(&made), key_name(&path)).unwrap();

        assert_eq!(state().kind, LedgerFileKind::Encrypted);
        assert_eq!(state().names, Some(names(&file)));
        let raw = fs::read(&path).unwrap();
        assert!(LedgeraEngine::open(path.clone()).is_err());
        for wrong in ["", "not a key", &SecretKey::random().to_hex()] {
            assert_eq!(ledger_unlock(path.clone(), wrong.to_owned()), Ok(false));
        }
        assert_eq!(
            recover(&path, "ABCD", true),
            Err(LedgerLockError::RecoveryInvalid)
        );
        assert_eq!(
            recover(&path, &recovery::generate(), true),
            Err(LedgerLockError::RecoveryWrong)
        );
        assert_eq!(fs::read(&path).unwrap(), raw);

        let keys = recover(&path, &recovery_key, true).unwrap();
        assert_eq!(keys.ledger_key, *key.to_hex());
        assert_eq!(keys.person_key, *person.to_hex());
        assert!(!format!("{keys:?}").contains(&keys.ledger_key));
        let engine = LedgeraEngine::open(path.clone()).unwrap();
        assert!(engine.initial_setup_pending().unwrap());
        // Closing the ledger locks it again.
        engine.release_file();
        assert!(LedgeraEngine::open(path.clone()).is_err());
        let as_person = |key: &str| ledger_unlock_as_person(path.clone(), key.to_owned());
        assert_eq!(as_person(&keys.ledger_key), Ok(None));
        assert_eq!(as_person(&keys.person_key), Ok(Some(keys.ledger_key.clone())));
        engine.release_file();
        assert_eq!(ledger_unlock(path.clone(), keys.ledger_key), Ok(true));

        fs::write(key_name(&path), "{}").unwrap();
        assert_eq!(state().names, None);
        assert_eq!(
            recover(&path, &recovery_key, true),
            Err(LedgerLockError::NoKeyFile)
        );
        storage_release_ledger(&path);
        fs::remove_dir_all(&folder).unwrap();
    }
}
