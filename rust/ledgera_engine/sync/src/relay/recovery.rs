//! Recovery key: a copy of the group key on the relay, wrapped with a key the
//! user keeps (written down or saved to a file).
//!
//! A new device of the account that has no other device at hand restores the
//! group with it instead of a pairing code. The key is 24 characters of the
//! pairing alphabet (120 bits), shown in groups of four; it is stretched with
//! Argon2id and a random salt, so the relay, which keeps only the wrapped copy,
//! cannot read the group key. The copy carries the key's fingerprint in the
//! clear (the relay already sees it in the key marker of the feed), so a device
//! can tell a copy of an older group key without the recovery key.

use serde_json::{Value, json};

use crate::p2p::P2pResult;
use crate::p2p::crypto::{self, PAIRING_ALPHABET};
use crate::{ErrorCode, SyncError};

/// Characters in a recovery key, without the dashes.
pub const LENGTH: usize = 24;
const GROUP: usize = 4;
const SALT_BYTES: usize = 16;
const VERSION: i64 = 1;

pub(super) fn missing() -> SyncError {
    ErrorCode::RecoveryMissing.because("no recovery key is saved for this account")
}

/// A new recovery key, as `ABCD-EFGH-…` (six groups of four).
pub fn generate() -> String {
    let bytes = crypto::random_bytes::<LENGTH>();
    let plain: String = bytes
        .iter()
        .map(|byte| PAIRING_ALPHABET[usize::from(*byte % 32)] as char)
        .collect();
    format(&plain)
}

/// `plain` in groups of four joined by dashes.
pub fn format(plain: &str) -> String {
    plain
        .as_bytes()
        .chunks(GROUP)
        .map(|chunk| String::from_utf8_lossy(chunk).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

/// The key as typed (any case, spaces or dashes, O for 0, I or L for 1),
/// reduced to its 24 characters.
pub fn normalize(typed: &str) -> P2pResult<String> {
    let plain = crypto::normalize_pairing_code(typed);
    if plain.len() != LENGTH || !plain.bytes().all(|byte| PAIRING_ALPHABET.contains(&byte)) {
        return Err(ErrorCode::RecoveryInvalid.because("the recovery key is not valid"));
    }
    Ok(plain)
}

/// What the relay keeps: the group key (and the base currency of the group)
/// wrapped with the stretched recovery key.
pub fn seal(
    recovery_key: &str,
    group_key: &[u8],
    base: Option<&str>,
    fingerprint: &str,
    fast: bool,
) -> P2pResult<String> {
    let plain = normalize(recovery_key)?;
    let salt = crypto::random_bytes::<SALT_BYTES>();
    let wrap_key = crypto::pairing_key(&plain, &salt, fast)?;
    let secret = json!({ "key": crypto::b64e(group_key), "base": base }).to_string();
    let wrapped = crypto::wrap_group_key(&wrap_key, secret.as_bytes())?;
    Ok(json!({
        "v": VERSION,
        "fp": fingerprint,
        "salt": crypto::b64e(&salt),
        "wrapped": wrapped,
    })
    .to_string())
}

/// What [`seal`] wrapped: the group key and the group's base currency.
pub struct Opened {
    pub group_key: Vec<u8>,
    pub base: Option<String>,
}

pub fn open(recovery_key: &str, blob: &str, fast: bool) -> P2pResult<Opened> {
    let plain = normalize(recovery_key)?;
    let blob: Value =
        serde_json::from_str(blob).map_err(|_| "the saved recovery copy is damaged".to_owned())?;
    let text = |name: &str| blob.get(name).and_then(Value::as_str).unwrap_or_default();
    let salt = crypto::b64d(text("salt"))?;
    let wrap_key = crypto::pairing_key(&plain, &salt, fast)?;
    let secret = crypto::unwrap_group_key(&wrap_key, text("wrapped"))
        .map_err(|_| ErrorCode::RecoveryWrong.because("wrong recovery key"))?;
    let secret: Value = serde_json::from_slice(&secret)
        .map_err(|_| "the saved recovery copy is damaged".to_owned())?;
    let group_key = crypto::b64d(
        secret
            .get("key")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    )?;
    if group_key.len() != crypto::KEY_BYTES {
        return Err("the saved recovery copy is damaged".into());
    }
    Ok(Opened {
        group_key,
        base: secret
            .get("base")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

/// The fingerprint of the group key a saved copy holds, readable without the
/// recovery key.
pub fn fingerprint(blob: &str) -> Option<String> {
    let blob: Value = serde_json::from_str(blob).ok()?;
    blob.get("fp").and_then(Value::as_str).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_key_has_six_groups_of_the_pairing_alphabet() {
        let key = generate();
        assert_eq!(key.len(), LENGTH + 5);
        assert_eq!(key.split('-').count(), 6);
        assert_eq!(normalize(&key).unwrap().len(), LENGTH);
        assert_ne!(generate(), key);
    }

    #[test]
    fn typing_mistakes_are_forgiven_but_the_length_is_not() {
        let key = "abcd efgh-jkmn-pqrs-tvwx-yz01";
        assert_eq!(normalize(key).unwrap(), "ABCDEFGHJKMNPQRSTVWXYZ01");
        assert_eq!(
            normalize("ABCD-EFGH-JKMN-PQRS-TVWX-YZOI").unwrap(),
            "ABCDEFGHJKMNPQRSTVWXYZ01"
        );
        assert_eq!(
            normalize("ABCD-EFGH").unwrap_err().code,
            ErrorCode::RecoveryInvalid
        );
        assert_eq!(
            normalize("ABCD-EFGH-JKMN-PQRS-TVWX-YZ0U").unwrap_err().code,
            ErrorCode::RecoveryInvalid
        );
    }

    #[test]
    fn the_right_key_opens_the_copy_and_another_does_not() {
        let group_key = [7_u8; crypto::KEY_BYTES];
        let key = generate();
        let blob = seal(&key, &group_key, Some("EUR"), "abcd", true).unwrap();
        assert_eq!(fingerprint(&blob).as_deref(), Some("abcd"));
        assert!(!blob.contains(&crypto::b64e(&group_key)));
        let opened = open(&key.to_lowercase(), &blob, true).unwrap();
        assert_eq!(opened.group_key, group_key);
        assert_eq!(opened.base.as_deref(), Some("EUR"));
        assert_eq!(
            open(&generate(), &blob, true).err().unwrap().code,
            ErrorCode::RecoveryWrong
        );
        assert_eq!(
            open("short", &blob, true).err().unwrap().code,
            ErrorCode::RecoveryInvalid
        );
    }
}
