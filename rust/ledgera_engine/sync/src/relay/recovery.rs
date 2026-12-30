//! Recovery key: a copy of the group key of each ledger on the relay, wrapped with a key the
//! user keeps (written down or saved to a file).
//!
//! A new device of the account that has no other device at hand restores the
//! group with it instead of a pairing code. The key is 24 characters of the
//! pairing alphabet (120 bits), shown in groups of four; it is stretched with
//! Argon2id and a random salt, so the relay, which keeps only the wrapped copy,
//! cannot read the group key. The copy carries the key's fingerprint in the
//! clear (the relay already sees it in the key marker of the feed), so a device
//! can tell a copy of an older group key without the recovery key.

pub use ledgera_engine_vault::recovery::generate;
use ledgera_engine_vault::recovery::normalize;
use serde_json::{Value, json};

use crate::p2p::P2pResult;
use crate::p2p::crypto;
use crate::{ErrorCode, SyncError};

const SALT_BYTES: usize = 16;
const VERSION: i64 = 1;

pub(super) fn missing() -> SyncError {
    ErrorCode::RecoveryMissing.because("no recovery key is saved for this account")
}

/// A ledger as its copy on the relay keeps it: the group key and what a new
/// device needs to begin with. Only the number and the fingerprint of the key
/// lie in the clear.
#[derive(Clone, PartialEq, Eq)]
pub struct SavedLedger {
    /// The number of the ledger, empty for one from before profiles.
    pub ledger: String,
    pub group_key: Vec<u8>,
    pub base: Option<String>,
    /// The name of the profile, empty when the person gave none.
    pub name: String,
}

/// Opens and makes copies with one recovery key. Those under one key share a
/// salt, so the key is stretched once for them.
pub struct Opener {
    plain: String,
    fast: bool,
    stretched: Vec<(String, [u8; crypto::KEY_BYTES])>,
}

impl Opener {
    pub fn new(recovery_key: &str, fast: bool) -> P2pResult<Self> {
        Ok(Self {
            plain: normalize(recovery_key)?,
            fast,
            stretched: Vec::new(),
        })
    }

    fn wrap_key(&mut self, salt: &str) -> P2pResult<[u8; crypto::KEY_BYTES]> {
        if let Some((_, key)) = self.stretched.iter().find(|(known, _)| known == salt) {
            return Ok(*key);
        }
        let key = crypto::pairing_key(&self.plain, &crypto::b64d(salt)?, self.fast)?;
        self.stretched.push((salt.to_owned(), key));
        Ok(key)
    }

    /// The copies of `ledgers`, in their order. The salt is that of a copy in
    /// `saved` this key opens already: a salt then stands for one key
    /// ([`key_id`]), however often the copies are saved anew.
    pub fn seal(
        &mut self,
        ledgers: &[SavedLedger],
        saved: &[(String, String)],
    ) -> P2pResult<Vec<String>> {
        let salt = saved
            .iter()
            .find_map(|(ledger, blob)| self.open(ledger, blob).ok().and(key_id(blob)))
            .unwrap_or_else(|| crypto::b64e(&crypto::random_bytes::<SALT_BYTES>()));
        let wrap_key = self.wrap_key(&salt)?;
        ledgers
            .iter()
            .map(|saved| {
                let secret = json!({
                    "key": crypto::b64e(&saved.group_key),
                    "base": saved.base,
                    "ledger": saved.ledger,
                    "name": saved.name,
                });
                let wrapped = crypto::wrap_group_key(&wrap_key, secret.to_string().as_bytes())?;
                Ok(json!({
                    "v": VERSION,
                    "fp": crypto::key_fingerprint(&saved.group_key),
                    "salt": salt,
                    "wrapped": wrapped,
                })
                .to_string())
            })
            .collect()
    }

    /// `blob` is what the relay keeps for the ledger numbered `ledger`.
    pub fn open(&mut self, ledger: &str, blob: &str) -> P2pResult<SavedLedger> {
        let blob: Value = serde_json::from_str(blob).map_err(|_| damaged())?;
        let field = |name: &str| blob.get(name).and_then(Value::as_str).unwrap_or_default();
        let wrap_key = self.wrap_key(field("salt"))?;
        let secret = crypto::unwrap_group_key(&wrap_key, field("wrapped"))
            .map_err(|_| ErrorCode::RecoveryWrong.because("wrong recovery key"))?;
        let secret: Value = serde_json::from_slice(&secret).map_err(|_| damaged())?;
        let text = |name: &str| secret.get(name).and_then(Value::as_str);
        // A build from before profiles names no ledger: it knew only the first.
        // Another number means that the relay mixed the copies up.
        if text("ledger").unwrap_or_default() != ledger {
            return Err(damaged());
        }
        let group_key = crypto::b64d(text("key").unwrap_or_default())?;
        if group_key.len() != crypto::KEY_BYTES {
            return Err(damaged());
        }
        Ok(SavedLedger {
            ledger: ledger.to_owned(),
            group_key,
            base: text("base").map(str::to_owned),
            name: text("name").unwrap_or_default().to_owned(),
        })
    }
}

fn damaged() -> SyncError {
    "the saved recovery copy is damaged".into()
}

/// The fingerprint of the group key a saved copy holds, readable without the
/// recovery key.
pub fn fingerprint(blob: &str) -> Option<String> {
    in_the_clear(blob, "fp")
}

/// Tells under which recovery key a copy was saved, without saying anything of
/// the key: its salt. Builds before 3.0.0-beta.2 took a new salt each time.
pub fn key_id(blob: &str) -> Option<String> {
    in_the_clear(blob, "salt")
}

fn in_the_clear(blob: &str, name: &str) -> Option<String> {
    let blob: Value = serde_json::from_str(blob).ok()?;
    blob.get(name).and_then(Value::as_str).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ledger(number: &str, key: u8) -> SavedLedger {
        SavedLedger {
            ledger: number.to_owned(),
            group_key: vec![key; crypto::KEY_BYTES],
            base: Some("EUR".to_owned()),
            name: "España".to_owned(),
        }
    }

    #[test]
    fn one_key_opens_all_copies_and_another_opens_none() {
        let (first, second) = (ledger("", 7), ledger("n-1", 8));
        let key = generate();
        let blobs = Opener::new(&key, true)
            .unwrap()
            .seal(&[first.clone(), second.clone()], &[])
            .unwrap();
        assert_eq!(
            fingerprint(&blobs[0]),
            Some(crypto::key_fingerprint(&first.group_key))
        );
        // The relay reads neither the key nor the name and the currency.
        for secret in [crypto::b64e(&first.group_key), "Espa".into(), "EUR".into()] {
            assert!(!blobs[0].contains(&secret));
        }
        let mut opener = Opener::new(&key.to_lowercase(), true).unwrap();
        assert!(opener.open("", &blobs[0]).unwrap() == first);
        assert!(opener.open("n-1", &blobs[1]).unwrap() == second);
        assert_eq!(opener.stretched.len(), 1);
        // The relay handed out the copy of another ledger.
        assert!(opener.open("n-1", &blobs[0]).is_err());
        let mut other = Opener::new(&generate(), true).unwrap();
        let wrong = other.open("", &blobs[0]).err().unwrap();
        assert_eq!(wrong.code, ErrorCode::RecoveryWrong);
        let short = Opener::new("short", true).err().unwrap();
        assert_eq!(short.code, ErrorCode::RecoveryInvalid);
    }
    #[test]
    fn a_copy_names_its_key_and_keeps_the_name_when_saved_anew() {
        let first = ledger("", 7);
        let mut opener = Opener::new(&generate(), true).unwrap();
        let blob = opener.seal(std::slice::from_ref(&first), &[]).unwrap().remove(0);
        let saved = [(String::new(), blob.clone())];
        let mut again = opener.seal(&[ledger("", 9)], &saved).unwrap();
        assert_eq!(key_id(&again[0]), key_id(&blob));
        assert_ne!(again[0], blob);
        again = Opener::new(&generate(), true)
            .unwrap()
            .seal(&[first], &saved)
            .unwrap();
        assert_ne!(key_id(&again[0]), key_id(&blob));
    }
}
