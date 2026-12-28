//! UniFFI surface of an encrypted ledger, used before `LedgeraEngine` exists.
//!
//! The app asks what the file is, takes the key from the system's password
//! store and unlocks the ledger; from then on the engine opens it by its path
//! alone. Nothing here logs, and no error holds a key or a path.

use std::fmt;
use std::path::Path;

use ledgera_engine_storage::{
    BackupError, LedgerFileState, change_ledger_key, decrypt_ledger, encrypt_ledger,
    ledger_file_state, protect_automatic_backups, remove_unfinished_copies, replace_locked_ledger,
    unlock_ledger,
};
use ledgera_engine_vault::{KeyFile, SecretKey, VaultError, recovery};

use crate::backup_ffi::BackupFailure;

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
    /// Empty when there is no readable key file, and then no recovery key helps.
    /// More than one after a change of the keys that did not end: try them all.
    pub names: Vec<LedgerKeyNamesDto>,
    /// The recovery key was replaced while this ledger was closed: once it is
    /// unlocked, it is to be encrypted anew.
    pub ledger_key_due: bool,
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
    Failed {
        detail: String,
    },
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
            VaultError::CopyWrong | VaultError::Failed(_) => Self::Failed {
                detail: error.to_string(),
            },
        }
    }
}

fn failed(detail: String) -> LedgerLockError {
    LedgerLockError::Failed { detail }
}

/// `None` when there is no key file or it cannot be made out.
fn key_file_of(db_path: &str) -> Result<Option<KeyFile>, LedgerLockError> {
    match KeyFile::read(Path::new(db_path)) {
        Err(VaultError::Damaged) => Ok(None),
        read => Ok(read?),
    }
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
    let file = if kind == LedgerFileKind::Encrypted {
        key_file_of(&db_path)?
    } else {
        None
    };
    Ok(LedgerLockDto {
        kind,
        names: file
            .iter()
            .flat_map(KeyFile::candidates)
            .map(names)
            .collect(),
        ledger_key_due: file.is_some_and(|file| file.ledger_key_due()),
    })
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
/// Returns the keys of the ledger, or `None` when the person key does not fit.
#[uniffi::export]
pub fn ledger_unlock_as_person(
    db_path: String,
    person_key: String,
) -> Result<Option<LedgerKeysDto>, LedgerLockError> {
    let file = KeyFile::read(Path::new(&db_path))?.ok_or(LedgerLockError::NoKeyFile)?;
    let Ok(person) = SecretKey::from_hex(&person_key) else {
        return Ok(None);
    };
    for file in file.candidates() {
        let Ok(ledger) = file.ledger_key(&person) else {
            continue;
        };
        if unlock_ledger(&db_path, &ledger).map_err(failed)? {
            return Ok(Some(keys_dto(file, &ledger, &person)));
        }
    }
    Ok(None)
}

/// Unlock with the recovery key, or check it when the ledger is open already.
/// Returns the keys for the password store. Takes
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
    let mut reason = LedgerLockError::RecoveryWrong;
    for file in file.candidates() {
        match file.open(recovery_key, fast) {
            Err(VaultError::RecoveryWrong) => {}
            Err(error) => return Err(error.into()),
            Ok(opened) => {
                if unlock_ledger(db_path, &opened.ledger).map_err(failed)? {
                    return Ok(keys_dto(file, &opened.ledger, &opened.person));
                }
                reason = LedgerLockError::NoKeyFile;
            }
        }
    }
    Err(reason)
}

fn keys_dto(file: &KeyFile, ledger: &SecretKey, person: &SecretKey) -> LedgerKeysDto {
    LedgerKeysDto {
        names: names(file),
        ledger_key: ledger.to_hex().as_str().to_owned(),
        person_key: person.to_hex().as_str().to_owned(),
    }
}

/// Put the locked ledger aside, next to where it was, for a new one or for the
/// one in `backup`. A backup that cannot be read changes nothing. `secret` is
/// the password or the recovery key of a protected one.
#[uniffi::export]
pub fn ledger_replace_locked(
    db_path: String,
    backup: Option<String>,
    secret: Option<String>,
) -> Result<(), BackupFailure> {
    replace_locked_ledger(&db_path, backup.as_deref(), secret.as_deref())
        .map(|_| ())
        .map_err(|error: BackupError| error.into())
}

/// Before a ledger is opened: delete the copy, perhaps a readable one, that a
/// change of its protection left beside it when the program ended half way, or
/// finish putting a restored ledger in the place of a locked one.
#[uniffi::export]
pub fn ledger_remove_unfinished(db_path: String) -> Result<(), LedgerLockError> {
    remove_unfinished_copies(&db_path).map_err(failed)
}

/// A new recovery key, for the person to write down before anything depends on it.
#[uniffi::export]
pub fn ledger_new_recovery_key() -> String {
    recovery::generate()
}

/// New keys for a ledger, behind a recovery key. They go to the password store
/// before the ledger is touched: an encrypted ledger whose key is nowhere is lost.
#[derive(uniffi::Object)]
pub struct LedgerNewKeys {
    ledger: SecretKey,
    person: SecretKey,
    file: KeyFile,
}

impl LedgerNewKeys {
    fn make(recovery_key: &str, fast: bool) -> Result<Self, LedgerLockError> {
        let ledger = SecretKey::random();
        let (file, person) = KeyFile::first(&ledger, recovery_key, fast)?;
        Ok(Self {
            ledger,
            person,
            file,
        })
    }
}

#[uniffi::export]
impl LedgerNewKeys {
    #[uniffi::constructor]
    pub fn new(recovery_key: String) -> Result<Self, LedgerLockError> {
        Self::make(&recovery_key, false)
    }

    /// For another ledger of the same person: `known` is an encrypted one of
    /// theirs, and `person_key` its key from the password store. The recovery
    /// key stays the same and is not needed.
    #[uniffi::constructor]
    pub fn of_person(known: String, person_key: String) -> Result<Self, LedgerLockError> {
        let known = KeyFile::read(Path::new(&known))?.ok_or(LedgerLockError::NoKeyFile)?;
        let person = SecretKey::from_hex(&person_key)?;
        let ledger = SecretKey::random();
        Ok(Self {
            file: known.next(&ledger, &person)?,
            ledger,
            person,
        })
    }

    pub fn keys(&self) -> LedgerKeysDto {
        keys_dto(&self.file, &self.ledger, &self.person)
    }

    /// Encrypt a plain ledger that nothing holds open. A failure leaves it plain.
    pub fn encrypt(&self, db_path: String) -> Result<(), LedgerLockError> {
        encrypt_ledger(&db_path, &self.ledger, &self.file).map_err(failed)
    }

    /// Give an unlocked encrypted ledger these keys. A failure leaves the old ones.
    pub fn change(&self, db_path: String) -> Result<(), LedgerLockError> {
        let file = match key_file_of(&db_path)? {
            Some(old) => self.file.in_place_of(&old),
            None => self.file.clone(),
        };
        change_ledger_key(&db_path, &self.ledger, &file).map_err(failed)
    }
}

/// A ledger whose recovery key was replaced through another one, `newer`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LedgerFollowerDto {
    pub ledger: String,
    pub newer: String,
    pub person_id: String,
    pub new_person_id: String,
}

/// Which of the person's ledgers the new recovery key does not open yet. Reads
/// the key files only, so it does not matter which ledger is open.
#[uniffi::export]
pub fn ledger_followers(ledgers: Vec<String>) -> Vec<LedgerFollowerDto> {
    let files: Vec<_> = ledgers
        .into_iter()
        .filter_map(|ledger| Some((key_file_of(&ledger).ok()??, ledger)))
        .collect();
    files
        .iter()
        .filter_map(|(file, ledger)| {
            // The key may have been replaced more than once: the last one succeeds them all.
            let (newer, newer_ledger) = files
                .iter()
                .filter(|(newer, _)| newer.succeeds(file))
                .reduce(|one, other| if other.0.succeeds(&one.0) { other } else { one })?;
            Some(LedgerFollowerDto {
                ledger: ledger.clone(),
                newer: newer_ledger.clone(),
                person_id: file.person_id().to_owned(),
                new_person_id: newer.person_id().to_owned(),
            })
        })
        .collect()
}

/// Put the ledger of `follower` behind the new recovery key. The ledger is not
/// opened and keeps its own key until it is.
#[uniffi::export]
pub fn ledger_follow(
    follower: LedgerFollowerDto,
    person_key: String,
    new_person_key: String,
) -> Result<(), LedgerLockError> {
    let read = |ledger: &str| KeyFile::read(Path::new(ledger))?.ok_or(LedgerLockError::NoKeyFile);
    let person = SecretKey::from_hex(&person_key)?;
    let new_person = SecretKey::from_hex(&new_person_key)?;
    read(&follower.ledger)?
        .following(&read(&follower.newer)?, &person, &new_person)?
        .write(Path::new(&follower.ledger))?;
    Ok(())
}

/// Make an unlocked encrypted ledger plain. A failure leaves it encrypted.
#[uniffi::export]
pub fn ledger_decrypt(db_path: String) -> Result<(), LedgerLockError> {
    decrypt_ledger(&db_path).map_err(failed)
}

/// After encrypting: protect the plain copies the app made next to the ledger.
/// Returns how many are still plain.
#[uniffi::export]
pub fn ledger_protect_backups(db_path: String) -> Result<u32, LedgerLockError> {
    protect_automatic_backups(&db_path)
        .map(|left| u32::try_from(left).unwrap_or(u32::MAX))
        .map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LedgeraEngine;
    use ledgera_engine_storage::{initialize_database, storage_release_ledger};
    use ledgera_engine_vault::key_file;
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
        assert_eq!(state().names, [names(&file)]);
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
        assert_eq!(as_person(&keys.person_key), Ok(Some(keys.clone())));
        engine.release_file();
        assert_eq!(ledger_unlock(path.clone(), keys.ledger_key), Ok(true));

        fs::write(key_name(&path), "{}").unwrap();
        assert_eq!(state().names, []);
        assert_eq!(
            recover(&path, &recovery_key, true),
            Err(LedgerLockError::NoKeyFile)
        );
        storage_release_ledger(&path);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_ledger_gets_keys_other_keys_and_none() {
        let folder = std::env::temp_dir().join(format!("ledgera-new-keys-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("ledgera.db").to_str().unwrap().to_owned();
        initialize_database(&path).unwrap();
        let lock = || LedgeraEngine::open(path.clone()).unwrap().release_file();
        assert!(LedgerNewKeys::new("ABCD".to_owned()).is_err());

        let first_recovery = ledger_new_recovery_key();
        let first = LedgerNewKeys::make(&first_recovery, true).unwrap();
        assert!(first.change(path.clone()).is_err());
        first.encrypt(path.clone()).unwrap();
        assert!(first.encrypt(path.clone()).is_err());
        assert_eq!(ledger_protect_backups(path.clone()), Ok(0));
        lock();
        assert_eq!(
            ledger_unlock(path.clone(), first.keys().ledger_key),
            Ok(true)
        );

        let second_recovery = ledger_new_recovery_key();
        let second = LedgerNewKeys::make(&second_recovery, true).unwrap();
        second.change(path.clone()).unwrap();
        lock();
        assert_eq!(
            ledger_unlock(path.clone(), first.keys().ledger_key),
            Ok(false)
        );
        assert_eq!(
            recover(&path, &first_recovery, true),
            Err(LedgerLockError::RecoveryWrong)
        );
        // As left by a change that ended half way: either key is found.
        first
            .file
            .replacing(Some(second.file.clone()))
            .write(Path::new(&path))
            .unwrap();
        let state = ledger_lock_state(path.clone()).unwrap();
        assert_eq!(state.names, [first.keys().names, second.keys().names]);
        assert_eq!(recover(&path, &second_recovery, true), Ok(second.keys()));
        lock();
        assert_eq!(
            ledger_unlock_as_person(path.clone(), second.keys().person_key),
            Ok(Some(second.keys()))
        );

        ledger_decrypt(path.clone()).unwrap();
        lock();
        let state = ledger_lock_state(path.clone()).unwrap();
        assert_eq!(state.kind, LedgerFileKind::Plain);
        assert!(LedgeraEngine::open(path.clone()).is_ok());
        storage_release_ledger(&path);
        fs::remove_dir_all(&folder).unwrap();
    }
}
