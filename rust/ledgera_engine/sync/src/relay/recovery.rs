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
