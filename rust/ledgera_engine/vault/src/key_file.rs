//! `ledgera.db.key`, next to an encrypted ledger.
//!
//! Two locks, one inside the other: the recovery key opens the **person key**,
//! the person key opens the key of this ledger. The person key is the same for
//! every ledger of one person and lies in the system's password store, so a
//! second ledger can be encrypted without asking for the recovery key, which
//! the app never keeps. Both copies are in every key file: any ledger can be
//! recovered with its own file alone.
//!
//! The file alone opens nothing. The ids are outside the ledger because an
//! encrypted ledger cannot tell them before the key is found: the password
//! store keeps the keys under them. The ledger id is local to this computer and
//! is not the id the cloud knows the ledger by.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::seal::{b64d, b64e, random_bytes, stretch, unwrap, wrap};
use crate::{SecretKey, VaultError, VaultResult, recovery};

const VERSION: u32 = 1;
const ID_BYTES: usize = 16;
const SALT_BYTES: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyFile {
    v: u32,
    person: Person,
    ledger: Ledger,
    /// While a ledger gets new keys: the file for the keys it had. The ledger and
    /// its key file cannot be replaced at one moment, and a crash in between must
    /// not leave a ledger without the file that opens it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    previous: Option<Box<KeyFile>>,
    /// Ids of the person keys this one took the place of. The other ledgers of
    /// the person that still have one of them are to get the new one: their
    /// files cannot all change at one moment either.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    replaced: Vec<String>,
    /// The person key is new, the key of the ledger is not: only an open ledger
    /// can be encrypted anew.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ledger_key_due: bool,
}

/// The person key behind the recovery key. Every ledger of a person has the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Person {
    id: String,
    salt: String,
    wrapped: String,
}

/// The key of this ledger behind the person key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Ledger {
    id: String,
    wrapped: String,
}

/// What a recovery key opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub person: SecretKey,
    pub ledger: SecretKey,
}

impl Person {
    fn new(key: &SecretKey, recovery_key: &str, fast: bool) -> VaultResult<Self> {
        let id = new_id();
        let salt = random_bytes::<SALT_BYTES>();
        let plain = Zeroizing::new(recovery::normalize(recovery_key)?);
        let wrap_key = Zeroizing::new(stretch(&plain, &salt, fast)?);
        Ok(Self {
            wrapped: wrap(&wrap_key, key.as_bytes(), &purpose("person", &id))?,
            salt: b64e(&salt),
            id,
        })
    }

    fn open(&self, recovery_key: &str, fast: bool) -> VaultResult<SecretKey> {
        let plain = Zeroizing::new(recovery::normalize(recovery_key)?);
        let salt = b64d(&self.salt).map_err(|_| VaultError::Damaged)?;
        let wrap_key = Zeroizing::new(stretch(&plain, &salt, fast)?);
        let key = unwrap(&wrap_key, &self.wrapped, &purpose("person", &self.id))
            .map(Zeroizing::new)
            .ok_or(VaultError::RecoveryWrong)?;
        SecretKey::from_bytes(&key)
    }
}

impl Ledger {
    fn new(key: &SecretKey, person: &SecretKey) -> VaultResult<Self> {
        let id = new_id();
        Ok(Self {
            wrapped: wrap(person.as_bytes(), key.as_bytes(), &purpose("ledger", &id))?,
            id,
        })
    }
}

impl KeyFile {
    /// For the first encrypted ledger of a person: makes their person key,
    /// which belongs into the password store. `fast` is for tests.
    pub fn first(
        ledger: &SecretKey,
        recovery_key: &str,
        fast: bool,
    ) -> VaultResult<(Self, SecretKey)> {
        let person = SecretKey::random();
        let file = Self {
            v: VERSION,
            person: Person::new(&person, recovery_key, fast)?,
            ledger: Ledger::new(ledger, &person)?,
            previous: None,
            replaced: Vec::new(),
            ledger_key_due: false,
        };
        Ok((file, person))
    }

    /// For another ledger of the person this key file belongs to; the same
    /// recovery key will open it.
    pub fn next(&self, ledger: &SecretKey, person: &SecretKey) -> VaultResult<Self> {
        // The wrong person key would make a file its recovery key cannot open.
        self.ledger_key(person)?;
        Ok(Self {
            v: VERSION,
            person: self.person.clone(),
            ledger: Ledger::new(ledger, person)?,
            previous: None,
            replaced: self.replaced.clone(),
            ledger_key_due: false,
        })
    }

    /// This file for a ledger that had the keys of `old`, noting the person key
    /// that is no longer in use when it is another one.
    pub fn in_place_of(&self, old: &Self) -> Self {
        let mut file = self.clone();
        if file.person.id != old.person.id {
            for id in old.replaced.iter().chain([&old.person.id]) {
                if !file.replaced.contains(id) {
                    file.replaced.push(id.clone());
                }
            }
        }
        file
    }

    /// Whether the person key of this file took the place of the one in `other`.
    pub fn succeeds(&self, other: &Self) -> bool {
        self.replaced.contains(&other.person.id)
    }

    /// This file with the person key of `newer` instead of its own: the ledger
    /// itself does not change and need not be open. `person` and `new_person`
    /// are the two keys.
    pub fn following(
        &self,
        newer: &Self,
        person: &SecretKey,
        new_person: &SecretKey,
    ) -> VaultResult<Self> {
        newer.ledger_key(new_person)?;
        let mut file = self.clone();
        // A change of the keys that did not end left more than one behind.
        let mut next = Some(&mut file);
        while let Some(file) = next {
            if file.person.id == self.person.id {
                let key = file.ledger_key(person)?;
                file.ledger.wrapped = wrap(
                    new_person.as_bytes(),
                    key.as_bytes(),
                    &purpose("ledger", &file.ledger.id),
                )?;
                file.person = newer.person.clone();
                file.replaced = newer.replaced.clone();
                file.ledger_key_due = true;
            }
            next = file.previous.as_deref_mut();
        }
        Ok(file)
    }

    /// The ledger is still encrypted with a key the old recovery key opened.
    pub fn ledger_key_due(&self) -> bool {
        self.ledger_key_due
    }

    /// This file with the one it is about to replace.
    pub fn replacing(&self, old: Option<Self>) -> Self {
        Self {
            previous: old.map(Box::new),
            ..self.clone()
        }
    }

    /// This file, then the ones it was to replace: usually there are none.
    pub fn candidates(&self) -> impl Iterator<Item = &Self> {
        std::iter::successors(Some(self), |file| file.previous.as_deref())
    }

    pub fn ledger_id(&self) -> &str {
        &self.ledger.id
    }

    pub fn person_id(&self) -> &str {
        &self.person.id
    }

    pub fn open(&self, recovery_key: &str, fast: bool) -> VaultResult<Opened> {
        let person = self.person.open(recovery_key, fast)?;
        let ledger = self.ledger_key(&person)?;
        Ok(Opened { person, ledger })
    }

    /// The key of this ledger, for a person key from the password store.
    pub fn ledger_key(&self, person: &SecretKey) -> VaultResult<SecretKey> {
        let purpose = purpose("ledger", &self.ledger.id);
        let key = unwrap(person.as_bytes(), &self.ledger.wrapped, &purpose)
            .map(Zeroizing::new)
            .ok_or(VaultError::Damaged)?;
        SecretKey::from_bytes(&key)
    }

    /// `None` when there is no key file.
    pub fn read(ledger: &Path) -> VaultResult<Option<Self>> {
        let text = match fs::read_to_string(path_for(ledger)) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                return Err(VaultError::Damaged);
            }
            Err(error) => return Err(failed("reading", &error)),
        };
        let file: Self = serde_json::from_str(&text).map_err(|_| VaultError::Damaged)?;
        // The ids name entries of the password store: nothing else may get in there.
        let good =
            |file: &Self| file.v == VERSION && is_id(&file.person.id) && is_id(&file.ledger.id);
        if !file.candidates().all(good) {
            return Err(VaultError::Damaged);
        }
        Ok(Some(file))
    }

    /// Written whole or not at all, and on the disk when this returns.
    pub fn write(&self, ledger: &Path) -> VaultResult<()> {
        let target = path_for(ledger);
        let partial = with_suffix(&target, ".new");
        let text = serde_json::to_string_pretty(self)
            .map_err(|error| VaultError::Failed(error.to_string()))?;
        let written = (|| {
            let mut file = fs::File::create(&partial)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&partial, &target)
        })();
        written.map_err(|error| {
            let _ = fs::remove_file(&partial);
            failed("writing", &error)
        })
    }
}

/// The key file of the ledger at `ledger`.
pub fn path_for(ledger: &Path) -> PathBuf {
    with_suffix(ledger, ".key")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn new_id() -> String {
    random_bytes::<ID_BYTES>()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn is_id(text: &str) -> bool {
    text.len() == 2 * ID_BYTES && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn purpose(kind: &str, id: &str) -> Vec<u8> {
    format!("ledgera-{kind}-key/v1|{id}").into_bytes()
}

/// Without the path: these texts may reach a log.
fn failed(doing: &str, error: &io::Error) -> VaultError {
    VaultError::Failed(format!("{doing} the key file failed: {}", error.kind()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("ledgera-key-file-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn only_the_recovery_key_opens_the_copy() {
        let folder = folder("open");
        let ledger = folder.join("ledgera.db");
        assert_eq!(KeyFile::read(&ledger), Ok(None));

        let key = SecretKey::random();
        let recovery_key = recovery::generate();
        let (file, person) = KeyFile::first(&key, &recovery_key, true).unwrap();
        file.write(&ledger).unwrap();
        let text = fs::read_to_string(folder.join("ledgera.db.key")).unwrap();
        for secret in [&key, &person] {
            assert!(!text.contains(secret.to_hex().as_str()));
            assert!(!text.contains(&b64e(secret.as_bytes())));
        }
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);

        let mut read = KeyFile::read(&ledger).unwrap().unwrap();
        assert_eq!(read, file);
        let opened = read.open(&recovery_key.to_lowercase(), true).unwrap();
        assert_eq!((opened.ledger, opened.person), (key, person));
        assert_eq!(
            read.open(&recovery::generate(), true),
            Err(VaultError::RecoveryWrong)
        );
        assert_eq!(read.open("ABCD", true), Err(VaultError::RecoveryInvalid));
        // The copy belongs to its ledger.
        read.ledger.id = new_id();
        assert_eq!(read.open(&recovery_key, true), Err(VaultError::Damaged));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn another_ledger_needs_no_recovery_key_and_opens_with_the_same_one() {
        let recovery_key = recovery::generate();
        let (first, person) = KeyFile::first(&SecretKey::random(), &recovery_key, true).unwrap();
        let key = SecretKey::random();
        let second = first.next(&key, &person).unwrap();
        assert_eq!(second.person_id(), first.person_id());
        assert_ne!(second.ledger_id(), first.ledger_id());
        assert_eq!(second.open(&recovery_key, true).unwrap().ledger, key);
        assert_eq!(second.ledger_key(&person), Ok(key.clone()));
        assert!(first.next(&key, &SecretKey::random()).is_err());
    }

    #[test]
    fn a_new_person_key_reaches_the_other_ledgers_without_opening_them() {
        let (old_recovery, recovery_key) = (recovery::generate(), recovery::generate());
        let (key, closed_key) = (SecretKey::random(), SecretKey::random());
        let (first, person) = KeyFile::first(&key, &old_recovery, true).unwrap();
        let closed = first.next(&closed_key, &person).unwrap();

        let (new, new_person) = KeyFile::first(&key, &recovery_key, true).unwrap();
        let new = new.in_place_of(&first);
        assert!(new.succeeds(&closed) && !closed.succeeds(&new));
        let follower = closed.following(&new, &person, &new_person).unwrap();
        assert_eq!(follower.ledger_id(), closed.ledger_id());
        assert_eq!(
            follower.open(&recovery_key, true).unwrap().ledger,
            closed_key
        );
        assert_eq!(
            follower.open(&old_recovery, true),
            Err(VaultError::RecoveryWrong)
        );
        assert!(follower.ledger_key_due() && !new.ledger_key_due());
        assert!(!new.succeeds(&follower));
        assert!(closed.following(&new, &new_person, &new_person).is_err());
        assert!(closed.following(&new, &person, &person).is_err());

        // One more change before a ledger that was left out is reached.
        let (newest, newest_person) = KeyFile::first(&key, &recovery_key, true).unwrap();
        let newest = newest.in_place_of(&new);
        assert!(newest.succeeds(&closed) && newest.succeeds(&follower));
        let late = closed.following(&newest, &person, &newest_person).unwrap();
        assert_eq!(late.ledger_key(&newest_person), Ok(closed_key));
        // The ledger's own new key ends it.
        let own = late.next(&SecretKey::random(), &newest_person).unwrap();
        assert!(!own.in_place_of(&late).ledger_key_due());
    }

    #[test]
    fn a_damaged_file_is_told_from_a_missing_one() {
        let folder = folder("damaged");
        let ledger = folder.join("ledgera.db");
        let (file, _) = KeyFile::first(&SecretKey::random(), &recovery::generate(), true).unwrap();
        let good = serde_json::to_value(file).unwrap();
        let mut newer = good.clone();
        newer["v"] = 2.into();
        let mut strange = good;
        strange["ledger"]["id"] = "../../other".into();
        for text in [
            String::new(),
            "{}".to_owned(),
            newer.to_string(),
            strange.to_string(),
        ] {
            fs::write(path_for(&ledger), text).unwrap();
            assert_eq!(KeyFile::read(&ledger), Err(VaultError::Damaged));
        }
        fs::write(path_for(&ledger), [0xff_u8, 0xfe]).unwrap();
        assert_eq!(KeyFile::read(&ledger), Err(VaultError::Damaged));
        fs::remove_dir_all(&folder).unwrap();
    }
}
