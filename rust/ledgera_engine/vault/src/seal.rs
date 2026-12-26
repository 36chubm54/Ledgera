//! The primitives: random bytes, base64, Argon2id and XChaCha20-Poly1305.

use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chacha20poly1305::aead::{Aead, KeyInit, OsRng, Payload, rand_core::RngCore};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};

use crate::{KEY_BYTES, VaultError, VaultResult};

const NONCE_BYTES: usize = 24;

pub fn b64e(data: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(data)
}

pub fn b64d(text: &str) -> VaultResult<Vec<u8>> {
    URL_SAFE_NO_PAD
        .decode(text.trim_end_matches('='))
        .map_err(|_| VaultError::Failed("invalid base64".to_owned()))
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0_u8; N];
    OsRng.fill_bytes(&mut bytes);
    bytes
}

/// Stretch what a person types into a key (Argon2id). `fast` is for tests.
pub fn stretch(secret: &str, salt: &[u8], fast: bool) -> VaultResult<[u8; KEY_BYTES]> {
    let failed = |error: argon2::Error| VaultError::Failed(error.to_string());
    // Interactive: 64 MiB, 2 passes (libsodium INTERACTIVE). Fast: test only.
    let params = if fast {
        Params::new(8, 1, 1, Some(KEY_BYTES))
    } else {
        Params::new(64 * 1024, 2, 1, Some(KEY_BYTES))
    }
    .map_err(failed)?;
    let mut out = [0_u8; KEY_BYTES];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(secret.as_bytes(), salt, &mut out)
        .map_err(failed)?;
    Ok(out)
}

/// Encrypt `secret`; the nonce travels in front of it. `purpose` must be the
/// same to open it, so a copy made for one thing cannot stand in for another.
pub fn wrap(key: &[u8; KEY_BYTES], secret: &[u8], purpose: &[u8]) -> VaultResult<String> {
    seal_bytes(key, secret, purpose).map(|blob| b64e(&blob))
}

/// [`wrap`] for content that goes into a file as it is.
pub fn seal_bytes(key: &[u8; KEY_BYTES], secret: &[u8], purpose: &[u8]) -> VaultResult<Vec<u8>> {
    let nonce = random_bytes::<NONCE_BYTES>();
    let sealed = XChaCha20Poly1305::new(key.into())
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: secret,
                aad: purpose,
            },
        )
        .map_err(|_| VaultError::Failed("encryption failed".to_owned()))?;
    let mut blob = nonce.to_vec();
    blob.extend(sealed);
    Ok(blob)
}

/// `None` when the key, the purpose or the blob is not the right one.
pub fn unwrap(key: &[u8; KEY_BYTES], blob: &str, purpose: &[u8]) -> Option<Vec<u8>> {
    open_bytes(key, &b64d(blob).ok()?, purpose)
}

pub fn open_bytes(key: &[u8; KEY_BYTES], raw: &[u8], purpose: &[u8]) -> Option<Vec<u8>> {
    if raw.len() < NONCE_BYTES {
        return None;
    }
    XChaCha20Poly1305::new(key.into())
        .decrypt(
            XNonce::from_slice(&raw[..NONCE_BYTES]),
            Payload {
                msg: &raw[NONCE_BYTES..],
                aad: purpose,
            },
        )
        .ok()
}
