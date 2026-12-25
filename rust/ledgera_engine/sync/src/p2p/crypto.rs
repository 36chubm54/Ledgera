//! Cryptography for peer-to-peer sync.
//!
//! All devices of one person share a random 32-byte *group key*. It never
//! leaves a device except during pairing, wrapped with a key derived from a
//! short one-time pairing code. From the group key we derive (HKDF-SHA256):
//!
//! * `data`  XChaCha20-Poly1305 key for change payloads;
//! * `index` HMAC key that turns `(table, uuid)` into an opaque entity id;
//! * `auth`  HMAC key that signs every request between devices.

use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chacha20poly1305::aead::{Aead, KeyInit, OsRng, Payload, rand_core::RngCore};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::P2pResult;
use crate::ErrorCode;

type HmacSha256 = Hmac<Sha256>;

pub const KEY_BYTES: usize = 32;
const NONCE_BYTES: usize = 24;
/// Crockford base32 without I, L, O, U: easy to read aloud and type.
pub const PAIRING_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// 10 characters = 50 bits, stretched with Argon2id and limited to 5 attempts.
pub const PAIRING_CODE_LENGTH: usize = 10;

pub fn b64e(data: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(data)
}

pub fn b64d(text: &str) -> P2pResult<Vec<u8>> {
    URL_SAFE_NO_PAD
        .decode(text.trim_end_matches('='))
        .map_err(|_| "invalid base64".into())
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0_u8; N];
    OsRng.fill_bytes(&mut bytes);
    bytes
}

fn hmac(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut mac = <HmacSha256 as Mac>::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(message);
    mac.finalize().into_bytes().into()
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .fold(0_u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

#[derive(Clone)]
pub struct GroupKeys {
    data: [u8; KEY_BYTES],
    index: [u8; KEY_BYTES],
    auth: [u8; KEY_BYTES],
}

impl std::fmt::Debug for GroupKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GroupKeys(..)")
    }
}

impl GroupKeys {
    pub fn from_group_key(group_key: &[u8]) -> P2pResult<Self> {
        if group_key.len() != KEY_BYTES {
            return Err("group key must be 32 bytes".into());
        }
        let hkdf = Hkdf::<Sha256>::new(None, group_key);
        let derive = |info: &str| {
            let mut out = [0_u8; KEY_BYTES];
            hkdf.expand(info.as_bytes(), &mut out)
                .expect("32 bytes is a valid HKDF output length");
            out
        };
        Ok(Self {
            data: derive("ledgera-sync/data/v1"),
            index: derive("ledgera-sync/index/v1"),
            auth: derive("ledgera-sync/auth/v1"),
        })
    }

    /// Opaque id of an entity: peers and the network see this, not the uuid.
    pub fn entity_id(&self, table: &str, uuid: &str) -> String {
        b64e(&hmac(&self.index, format!("{table}\0{uuid}").as_bytes()))
    }

    /// 8 characters that let devices of one group recognise each other.
    pub fn group_hint(&self) -> String {
        b64e(&hmac(&self.auth, b"group-hint"))[..8].to_owned()
    }

    pub fn seal(
        &self,
        entity: &str,
        hlc: &str,
        deleted: bool,
        payload: &Value,
    ) -> P2pResult<String> {
        let cipher = XChaCha20Poly1305::new((&self.data).into());
        let nonce = random_bytes::<NONCE_BYTES>();
        let plaintext = serde_json::to_vec(payload).map_err(|error| error.to_string())?;
        let aad = aad(entity, hlc, deleted);
        let sealed = cipher
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: &plaintext,
                    aad: &aad,
                },
            )
            .map_err(|_| "encryption failed".to_owned())?;
        let mut blob = nonce.to_vec();
        blob.extend(sealed);
        Ok(b64e(&blob))
    }

    pub fn open(&self, entity: &str, hlc: &str, deleted: bool, blob: &str) -> P2pResult<Value> {
        let raw = b64d(blob)?;
        if raw.len() < NONCE_BYTES {
            return Err("payload is too short".into());
        }
        let cipher = XChaCha20Poly1305::new((&self.data).into());
        let aad = aad(entity, hlc, deleted);
        let plaintext = cipher
            .decrypt(
                XNonce::from_slice(&raw[..NONCE_BYTES]),
                Payload {
                    msg: &raw[NONCE_BYTES..],
                    aad: &aad,
                },
            )
            .map_err(|_| "payload does not decrypt with this group key".to_owned())?;
        serde_json::from_slice(&plaintext).map_err(|error| error.to_string().into())
    }

    /// Signature of a request from `device` (its `X-Ledgera-Device`). The
    /// device id is signed too, so nobody on the way can pass a request off
    /// as another device's and move that device's cursor.
    pub fn sign_request(
        &self,
        device: &str,
        method: &str,
        path: &str,
        ts: i64,
        nonce: &str,
        body: &[u8],
    ) -> String {
        let digest: String = Sha256::digest(body)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let message = format!(
            "{}\n{path}\n{ts}\n{nonce}\n{digest}\n{device}",
            method.to_uppercase()
        );
        b64e(&hmac(&self.auth, message.as_bytes()))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn verify_request(
        &self,
        device: &str,
        method: &str,
        path: &str,
        ts: i64,
        nonce: &str,
        body: &[u8],
        signature: &str,
    ) -> bool {
        constant_time_eq(
            self.sign_request(device, method, path, ts, nonce, body)
                .as_bytes(),
            signature.as_bytes(),
        )
    }

    /// Signature of a response to the signed request carrying `nonce`. Binding
    /// the request's nonce stops a reply from being replayed or forged by a
    /// device outside the group (for example a fake `next` cursor).
    pub fn sign_response(&self, nonce: &str, status: u16, body: &[u8]) -> String {
        let digest: String = Sha256::digest(body)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let message = format!("RESPONSE\n{nonce}\n{status}\n{digest}");
        b64e(&hmac(&self.auth, message.as_bytes()))
    }

    pub fn verify_response(&self, nonce: &str, status: u16, body: &[u8], signature: &str) -> bool {
        constant_time_eq(
            self.sign_response(nonce, status, body).as_bytes(),
            signature.as_bytes(),
        )
    }

    /// Signature of a discovery announcement (its canonical text). Without it
    /// anyone on the network could claim a paired device's id and send this
    /// device's exchanges to a wrong address.
    pub fn sign_announcement(&self, text: &str) -> String {
        let message = format!("ANNOUNCE\n{text}");
        b64e(&hmac(&self.auth, message.as_bytes()))
    }

    pub fn verify_announcement(&self, text: &str, signature: &str) -> bool {
        constant_time_eq(
            self.sign_announcement(text).as_bytes(),
            signature.as_bytes(),
        )
    }

    /// Signature of a marker in the relay's feed (`relay::Mark`): the relay
    /// and devices without this group key cannot make one.
    pub fn sign_mark(&self, entity: &str, hlc: &str) -> String {
        let message = format!("RELAY-MARK\n{entity}\n{hlc}");
        b64e(&hmac(&self.auth, message.as_bytes()))
    }

    pub fn verify_mark(&self, entity: &str, hlc: &str, signature: &str) -> bool {
        constant_time_eq(self.sign_mark(entity, hlc).as_bytes(), signature.as_bytes())
    }
}

fn aad(entity: &str, hlc: &str, deleted: bool) -> Vec<u8> {
    format!("{entity}|{hlc}|{}", u8::from(deleted)).into_bytes()
}

pub fn new_group_key() -> [u8; KEY_BYTES] {
    random_bytes::<KEY_BYTES>()
}

// --- pairing -----------------------------------------------------------------

pub fn new_pairing_code() -> String {
    // 256 is a multiple of 32, so `byte % 32` is unbiased.
    random_bytes::<PAIRING_CODE_LENGTH>()
        .iter()
        .map(|byte| PAIRING_ALPHABET[usize::from(*byte % 32)] as char)
        .collect()
}

/// Uppercase, drop separators, and read look-alike letters as digits.
pub fn normalize_pairing_code(code: &str) -> String {
    code.trim()
        .to_uppercase()
        .chars()
        .filter(|ch| !matches!(ch, '-' | ' '))
        .map(|ch| match ch {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        })
        .collect()
}

/// Stretch a short pairing code into a key (Argon2id). `fast` is for tests.
pub fn pairing_key(code: &str, salt: &[u8], fast: bool) -> P2pResult<[u8; KEY_BYTES]> {
    // Interactive: 64 MiB, 2 passes (libsodium INTERACTIVE). Fast: test only.
    let params = if fast {
        Params::new(8, 1, 1, Some(KEY_BYTES))
    } else {
        Params::new(64 * 1024, 2, 1, Some(KEY_BYTES))
    }
    .map_err(|error| error.to_string())?;
    let mut out = [0_u8; KEY_BYTES];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(normalize_pairing_code(code).as_bytes(), salt, &mut out)
        .map_err(|error| error.to_string())?;
    Ok(out)
}

/// Proof of the pairing code that also binds both devices' TLS certificates:
/// the host's as the guest saw it, and the guest's own. A machine in the
/// middle presents its own certificate, so the host computes a different
/// proof and refuses (spending one of the code's attempts).
pub fn pairing_proof_tls(
    pair_key: &[u8],
    device_id: &str,
    host_cert: &str,
    guest_cert: &str,
) -> String {
    b64e(&hmac(
        pair_key,
        format!("pair-request-tls\0{device_id}\0{host_cert}\0{guest_cert}").as_bytes(),
    ))
}

pub fn verify_pairing_proof_tls(
    pair_key: &[u8],
    device_id: &str,
    host_cert: &str,
    guest_cert: &str,
    proof: &str,
) -> bool {
    constant_time_eq(
        pairing_proof_tls(pair_key, device_id, host_cert, guest_cert).as_bytes(),
        proof.as_bytes(),
    )
}

pub fn wrap_group_key(pair_key: &[u8; KEY_BYTES], group_key: &[u8]) -> P2pResult<String> {
    let cipher = XChaCha20Poly1305::new(pair_key.into());
    let nonce = random_bytes::<NONCE_BYTES>();
    let sealed = cipher
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: group_key,
                aad: b"ledgera-pair/v1",
            },
        )
        .map_err(|_| "encryption failed".to_owned())?;
    let mut blob = nonce.to_vec();
    blob.extend(sealed);
    Ok(b64e(&blob))
}

pub fn unwrap_group_key(pair_key: &[u8; KEY_BYTES], wrapped: &str) -> P2pResult<Vec<u8>> {
    let raw = b64d(wrapped)?;
    if raw.len() < NONCE_BYTES {
        return Err(ErrorCode::WrongCode.because("wrong pairing code"));
    }
    let cipher = XChaCha20Poly1305::new(pair_key.into());
    cipher
        .decrypt(
            XNonce::from_slice(&raw[..NONCE_BYTES]),
            Payload {
                msg: &raw[NONCE_BYTES..],
                aad: b"ledgera-pair/v1",
            },
        )
        .map_err(|_| ErrorCode::WrongCode.because("wrong pairing code"))
}

/// Short public id of a group key, for the key marker in the feed. It tells
/// devices apart by key without revealing anything about the key.
pub fn key_fingerprint(key: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest([b"ledgera-relay-key\0".as_slice(), key].concat());
    digest[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn response_signature_binds_nonce_status_and_body() {
        let keys = GroupKeys::from_group_key(&[7_u8; KEY_BYTES]).unwrap();
        let other = GroupKeys::from_group_key(&[8_u8; KEY_BYTES]).unwrap();
        let signature = keys.sign_response("nonce-1", 200, b"{\"next\":5}");
        assert!(keys.verify_response("nonce-1", 200, b"{\"next\":5}", &signature));
        assert!(!keys.verify_response("nonce-2", 200, b"{\"next\":5}", &signature));
        assert!(!keys.verify_response("nonce-1", 200, b"{\"next\":6}", &signature));
        assert!(!keys.verify_response("nonce-1", 500, b"{\"next\":5}", &signature));
        assert!(!other.verify_response("nonce-1", 200, b"{\"next\":5}", &signature));
    }

    #[test]
    fn payload_round_trip_and_tamper_detection() {
        let keys = GroupKeys::from_group_key(&new_group_key()).unwrap();
        let entity = keys.entity_id("records", "u-1");
        let blob = keys.seal(&entity, "h1", false, &json!({"a": 1})).unwrap();
        assert_eq!(
            keys.open(&entity, "h1", false, &blob).unwrap(),
            json!({"a": 1})
        );
        // Metadata is bound to the ciphertext.
        assert!(keys.open(&entity, "h2", false, &blob).is_err());
        assert!(keys.open(&entity, "h1", true, &blob).is_err());
        let other = GroupKeys::from_group_key(&new_group_key()).unwrap();
        assert!(other.open(&entity, "h1", false, &blob).is_err());
    }

    #[test]
    fn request_signatures_cover_body_and_path() {
        let keys = GroupKeys::from_group_key(&new_group_key()).unwrap();
        let sig = keys.sign_request("d", "GET", "/v1/changes?since=0", 10, "n", b"");
        assert!(keys.verify_request("d", "GET", "/v1/changes?since=0", 10, "n", b"", &sig));
        assert!(!keys.verify_request("d", "GET", "/v1/changes?since=1", 10, "n", b"", &sig));
        assert!(!keys.verify_request("d", "GET", "/v1/changes?since=0", 10, "n", b"x", &sig));
        // Another device's id in the header does not match the signature.
        assert!(!keys.verify_request("e", "GET", "/v1/changes?since=0", 10, "n", b"", &sig));
    }

    #[test]
    fn pairing_wraps_the_group_key() {
        let code = new_pairing_code();
        assert_eq!(code.len(), PAIRING_CODE_LENGTH);
        let salt = random_bytes::<16>();
        let key = pairing_key(&code, &salt, true).unwrap();
        let typed = pairing_key(&code.to_lowercase(), &salt, true).unwrap();
        assert_eq!(key, typed);
        let group = new_group_key();
        let wrapped = wrap_group_key(&key, &group).unwrap();
        assert_eq!(unwrap_group_key(&typed, &wrapped).unwrap(), group.to_vec());
        let wrong = pairing_key("0000000000", &salt, true).unwrap();
        assert!(unwrap_group_key(&wrong, &wrapped).is_err());
        let proof = pairing_proof_tls(&key, "dev", "host", "guest");
        assert!(verify_pairing_proof_tls(
            &key, "dev", "host", "guest", &proof
        ));
        assert!(!verify_pairing_proof_tls(
            &wrong, "dev", "host", "guest", &proof
        ));
        assert!(!verify_pairing_proof_tls(
            &key, "dev", "other", "guest", &proof
        ));
        assert_eq!(normalize_pairing_code("ab-cd o1l "), "ABCD011");
    }
}
