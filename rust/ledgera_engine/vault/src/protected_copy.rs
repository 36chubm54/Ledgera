//! A protected copy of a ledger (`.ledgera`): the content is locked with a
//! random key of its own, and that key lies in front of it under every lock
//! that may open it: a password, or the key of the ledger it was made from.
//! With the ledger's key comes its key file, so the recovery key of that time
//! opens the copy on any computer.
//!
//! `LEDGERA1`, the length of the header, the header (JSON), the sealed content.
//! The header is authenticated with the content.

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::key_file::KeyFile;
use crate::seal::{b64d, b64e, open_bytes, random_bytes, seal_bytes, stretch, unwrap, wrap};
use crate::{SecretKey, VaultError, VaultResult};

const MAGIC: &[u8; 8] = b"LEDGERA1";
const LENGTH_BYTES: usize = 4;
const MAX_HEADER: usize = 64 * 1024;
const SALT_BYTES: usize = 16;
const UNDER_PASSWORD: &[u8] = b"ledgera-copy-password/v1";
const UNDER_LEDGER: &[u8] = b"ledgera-copy-ledger/v1";
/// Shortest password a copy takes, in characters.
pub const MIN_PASSWORD: usize = 8;

#[derive(Default, Serialize, Deserialize)]
struct Header {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    password: Option<PasswordLock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ledger: Option<LedgerLock>,
}

#[derive(Serialize, Deserialize)]
struct PasswordLock {
    salt: String,
    wrapped: String,
}

#[derive(Serialize, Deserialize)]
struct LedgerLock {
    /// Missing when the ledger had lost its key file: only its key helps then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key_file: Option<KeyFile>,
    wrapped: String,
}

/// What will open a copy. At least one of them.
#[derive(Default, Clone, Copy)]
pub struct Locks<'a> {
    pub password: Option<&'a str>,
    pub ledger: Option<(&'a SecretKey, Option<&'a KeyFile>)>,
}

/// What a copy is opened with.
#[derive(Clone, Copy)]
pub enum Unlock<'a> {
    /// A password or a recovery key: the person need not say which.
    Typed(&'a str),
    Ledger(&'a SecretKey),
}

pub fn is_protected(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

/// `fast` is for tests.
pub fn seal(content: &[u8], locks: Locks<'_>, fast: bool) -> VaultResult<Vec<u8>> {
    let key = SecretKey::random();
    let password = locks
        .password
        .map(|password| {
            if password.chars().count() < MIN_PASSWORD {
                return Err(VaultError::Failed("the password is too short".to_owned()));
            }
            let salt = random_bytes::<SALT_BYTES>();
            let lock = Zeroizing::new(stretch(password, &salt, fast)?);
            Ok(PasswordLock {
                salt: b64e(&salt),
                wrapped: wrap(&lock, key.as_bytes(), UNDER_PASSWORD)?,
            })
        })
        .transpose()?;
    let ledger = locks
        .ledger
        .map(|(ledger, key_file)| {
            Ok::<_, VaultError>(LedgerLock {
                key_file: key_file.cloned(),
                wrapped: wrap(ledger.as_bytes(), key.as_bytes(), UNDER_LEDGER)?,
            })
        })
        .transpose()?;
    if password.is_none() && ledger.is_none() {
        return Err(VaultError::Failed("a copy needs a lock".to_owned()));
    }
    let header = serde_json::to_vec(&Header { password, ledger })
        .map_err(|error| VaultError::Failed(error.to_string()))?;
    let length = u32::try_from(header.len())
        .map_err(|_| VaultError::Failed("the header is too long".to_owned()))?;
    let mut copy = MAGIC.to_vec();
    copy.extend(length.to_le_bytes());
    copy.extend(header);
    let sealed = seal_bytes(key.as_bytes(), content, &copy)?;
    copy.extend(sealed);
    Ok(copy)
}

/// [`VaultError::CopyWrong`] when the lock does not fit, [`VaultError::Damaged`]
/// when it does and the copy still cannot be read.
pub fn open(copy: &[u8], unlock: Unlock<'_>, fast: bool) -> VaultResult<Zeroizing<Vec<u8>>> {
    let (start, sealed) = split(copy)?;
    let header: Header = serde_json::from_slice(&start[MAGIC.len() + LENGTH_BYTES..])
        .map_err(|_| VaultError::Damaged)?;
    let key = match unlock {
        Unlock::Typed(typed) => by_typed(&header, typed, fast)?,
        Unlock::Ledger(key) => header.ledger.as_ref().and_then(|lock| by_ledger(lock, key)),
    }
    .ok_or(VaultError::CopyWrong)?;
    open_bytes(key.as_bytes(), sealed, start)
        .map(Zeroizing::new)
        .ok_or(VaultError::Damaged)
}

/// Everything up to the content, and the content.
fn split(copy: &[u8]) -> VaultResult<(&[u8], &[u8])> {
    let rest = copy.strip_prefix(MAGIC).ok_or(VaultError::Damaged)?;
    let length: [u8; LENGTH_BYTES] = rest
        .get(..LENGTH_BYTES)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(VaultError::Damaged)?;
    let length = u32::from_le_bytes(length) as usize;
    let end = MAGIC.len() + LENGTH_BYTES + length;
    if length > MAX_HEADER || end > copy.len() {
        return Err(VaultError::Damaged);
    }
    Ok(copy.split_at(end))
}

fn by_typed(header: &Header, typed: &str, fast: bool) -> VaultResult<Option<SecretKey>> {
    if let Some(lock) = &header.password {
        let salt = b64d(&lock.salt).map_err(|_| VaultError::Damaged)?;
        let key = Zeroizing::new(stretch(typed, &salt, fast)?);
        if let Some(key) = unwrap(&key, &lock.wrapped, UNDER_PASSWORD).map(Zeroizing::new) {
            return SecretKey::from_bytes(&key).map(Some);
        }
    }
    let Some((lock, file)) = header
        .ledger
        .as_ref()
        .and_then(|lock| Some((lock, lock.key_file.as_ref()?)))
    else {
        return Ok(None);
    };
    for file in file.candidates() {
        match file.open(typed, fast) {
            Ok(opened) => {
                if let Some(key) = by_ledger(lock, &opened.ledger) {
                    return Ok(Some(key));
                }
            }
            Err(VaultError::RecoveryInvalid | VaultError::RecoveryWrong) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(None)
}

fn by_ledger(lock: &LedgerLock, ledger: &SecretKey) -> Option<SecretKey> {
    let key = Zeroizing::new(unwrap(ledger.as_bytes(), &lock.wrapped, UNDER_LEDGER)?);
    SecretKey::from_bytes(&key).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recovery;

    const CONTENT: &[u8] = b"{\"wallets\": [\"Savings\"]}";

    fn opened(copy: &[u8], unlock: Unlock<'_>) -> VaultResult<Vec<u8>> {
        open(copy, unlock, true).map(|content| content.to_vec())
    }

    #[test]
    fn every_lock_opens_the_copy_and_nothing_else_does() {
        let ledger = SecretKey::random();
        let recovery_key = recovery::generate();
        let (file, _) = KeyFile::first(&ledger, &recovery_key, true).unwrap();
        let locks = Locks {
            password: Some("correct horse"),
            ledger: Some((&ledger, Some(&file))),
        };
        let copy = seal(CONTENT, locks, true).unwrap();
        assert!(is_protected(&copy));
        assert!(!is_protected(CONTENT));
        assert!(!copy.windows(7).any(|part| part == b"Savings"));
        for unlock in [
            Unlock::Typed("correct horse"),
            Unlock::Typed(&recovery_key.to_lowercase()),
            Unlock::Ledger(&ledger),
        ] {
            assert_eq!(opened(&copy, unlock), Ok(CONTENT.to_vec()));
        }
        for unlock in [
            Unlock::Typed(""),
            Unlock::Typed("Correct horse"),
            Unlock::Typed(&recovery::generate()),
            Unlock::Ledger(&SecretKey::random()),
        ] {
            assert_eq!(opened(&copy, unlock), Err(VaultError::CopyWrong));
        }
    }

    #[test]
    fn a_password_alone_is_enough_and_a_short_one_is_refused() {
        let locks = |password| Locks {
            password: Some(password),
            ledger: None,
        };
        let copy = seal(CONTENT, locks("пароль12"), true).unwrap();
        assert_eq!(
            opened(&copy, Unlock::Typed("пароль12")),
            Ok(CONTENT.to_vec())
        );
        assert_eq!(
            opened(&copy, Unlock::Ledger(&SecretKey::random())),
            Err(VaultError::CopyWrong)
        );
        assert!(seal(CONTENT, locks("пароль1"), true).is_err());
        assert!(seal(CONTENT, Locks::default(), true).is_err());
    }

    #[test]
    fn a_changed_or_cut_copy_is_damaged() {
        let locks = Locks {
            password: Some("long enough"),
            ledger: None,
        };
        let copy = seal(CONTENT, locks, true).unwrap();
        let unlock = Unlock::Typed("long enough");
        let mut changed = copy.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert_eq!(opened(&changed, unlock), Err(VaultError::Damaged));
        for length in [8, 11, 40, copy.len() - 1] {
            assert_eq!(opened(&copy[..length], unlock), Err(VaultError::Damaged));
        }
        let mut long_header = copy;
        long_header[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(opened(&long_header, unlock), Err(VaultError::Damaged));
    }
}
