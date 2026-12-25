//! TLS between devices, the way LocalSend does it: every device makes its
//! own self-signed certificate once, and peers trust it by its SHA-256
//! fingerprint instead of by a certificate authority.
//!
//! How a fingerprint becomes trusted (see `docs/sync-p2p.md`):
//!
//! * at pairing, the guest binds the fingerprint it saw into its proof of the
//!   pairing code, and sends its own; a machine in the middle breaks the proof;
//! * between paired devices, a device whose fingerprint is not yet known, or
//!   has changed (reinstall, restored database), must answer a signed
//!   `GET /v1/cert` with the fingerprint this connection saw. Only a member of
//!   the sync group can sign it, so a changed certificate is accepted without
//!   asking the user, and a forged one is refused.
//!
//! The key lives in the ledger's `sync_state`, next to the device id: it only
//! protects metadata (the changes themselves are encrypted with the group
//! key), and it must survive restarts on every platform.

use std::sync::{Arc, Mutex};

use rusqlite::{Connection, OptionalExtension};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, ServerConfig, SignatureScheme};
use sha2::{Digest, Sha256};

use super::P2pResult;
use super::crypto::{b64d, b64e};

/// The first byte of a TLS record carrying a handshake: how the server tells
/// TLS from plain HTTP on the same port.
pub const TLS_HANDSHAKE_BYTE: u8 = 0x16;
const SERVER_NAME: &str = "ledgera.local";
const CERT_KEY: &str = "tls_cert";
const PRIVATE_KEY_KEY: &str = "tls_key";

// rustls marks the ring provider deprecated only for its lack of hybrid
// post-quantum key exchange. aws-lc-rs would need cmake/NASM in every
// Windows build; the payloads are encrypted with the group key anyway.
#[allow(deprecated)]
fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Lower-case hex SHA-256 of a DER certificate.
pub fn fingerprint(cert_der: &[u8]) -> String {
    Sha256::digest(cert_der)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The fingerprint as people compare it by eye: its first 32 bits, `7F3A-91C2`.
/// The proof of the pairing code already binds the whole fingerprint; this
/// is the extra check the user asked for, like pairing Bluetooth devices.
pub fn short_fingerprint(fingerprint: &str) -> String {
    let head: String = fingerprint
        .chars()
        .take(8)
        .collect::<String>()
        .to_uppercase();
    if head.len() < 8 {
        return String::new();
    }
    format!("{}-{}", &head[..4], &head[4..])
}

/// This device's certificate and key.
#[derive(Clone)]
pub struct Identity {
    cert_der: Vec<u8>,
    key_der: Vec<u8>,
    fingerprint: String,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Identity")
            .field("fingerprint", &self.fingerprint)
            .finish_non_exhaustive()
    }
}

impl Identity {
    pub fn generate() -> P2pResult<Self> {
        let key = rcgen::KeyPair::generate().map_err(|error| error.to_string())?;
        let mut params = rcgen::CertificateParams::new(vec![SERVER_NAME.to_owned()])
            .map_err(|error| error.to_string())?;
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, "Ledgera sync");
        // Trust comes from the pinned fingerprint, not from dates: a long
        // validity keeps a device with a wrong clock working.
        params.not_before = rcgen::date_time_ymd(2025, 1, 1);
        params.not_after = rcgen::date_time_ymd(2125, 1, 1);
        let cert = params
            .self_signed(&key)
            .map_err(|error| error.to_string())?;
        let cert_der = cert.der().to_vec();
        Ok(Self {
            fingerprint: fingerprint(&cert_der),
            cert_der,
            key_der: key.serialize_der(),
        })
    }

    /// The certificate kept in the ledger, made on first use. A damaged one is
    /// replaced: peers accept the new one through the group signature.
    pub fn load_or_create(conn: &Connection) -> P2pResult<Self> {
        let read = |key: &str| -> P2pResult<Option<Vec<u8>>> {
            conn.query_row(
                "SELECT value FROM sync_state WHERE key = ?1",
                [key],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|error| error.to_string().into())
            .map(|value| value.and_then(|text| b64d(&text).ok()))
        };
        if let (Some(cert_der), Some(key_der)) = (read(CERT_KEY)?, read(PRIVATE_KEY_KEY)?) {
            let identity = Self {
                fingerprint: fingerprint(&cert_der),
                cert_der,
                key_der,
            };
            if identity.server_config().is_ok() {
                return Ok(identity);
            }
        }
        let identity = Self::generate()?;
        conn.execute(
            "INSERT OR REPLACE INTO sync_state (key, value) VALUES (?1, ?2), (?3, ?4)",
            (
                CERT_KEY,
                b64e(&identity.cert_der),
                PRIVATE_KEY_KEY,
                b64e(&identity.key_der),
            ),
        )
        .map_err(|error| error.to_string())?;
        Ok(identity)
    }

    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub fn server_config(&self) -> P2pResult<Arc<ServerConfig>> {
        let config = ServerConfig::builder_with_provider(provider())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|error| error.to_string())?
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(self.cert_der.clone())],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key_der.clone())),
            )
            .map_err(|error| format!("bad sync certificate: {error}"))?;
        Ok(Arc::new(config))
    }
}

/// One outgoing TLS connection: which fingerprint it must see (`None`
/// accepts any, to be checked afterwards) and which one it saw.
pub struct Dial {
    pub expected: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
}

impl Dial {
    pub fn new(expected: Option<String>) -> Self {
        Self {
            expected,
            seen: Arc::new(Mutex::new(None)),
        }
    }

    /// The fingerprint the peer presented, once the handshake got that far.
    pub fn seen(&self) -> Option<String> {
        self.seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// The peer presented a certificate other than the expected one.
    pub fn mismatched(&self) -> bool {
        match (&self.expected, self.seen()) {
            (Some(expected), Some(seen)) => *expected != seen,
            _ => false,
        }
    }

    pub fn connection(&self) -> P2pResult<rustls::ClientConnection> {
        let provider = provider();
        let verifier = Arc::new(PinVerifier {
            expected: self.expected.clone(),
            seen: Arc::clone(&self.seen),
            provider: Arc::clone(&provider),
        });
        let config = ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|error| error.to_string())?
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_no_client_auth();
        let name = ServerName::try_from(SERVER_NAME).map_err(|error| error.to_string())?;
        rustls::ClientConnection::new(Arc::new(config), name)
            .map_err(|error| error.to_string().into())
    }
}

/// Accepts the peer's self-signed certificate by fingerprint; the handshake
/// signature is still checked, so the peer must hold the certificate's key.
#[derive(Debug)]
struct PinVerifier {
    expected: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for PinVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let seen = fingerprint(end_entity);
        *self
            .seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(seen.clone());
        match &self.expected {
            Some(expected) if *expected != seen => Err(rustls::Error::General(
                "the device's certificate has changed".to_owned(),
            )),
            _ => Ok(ServerCertVerified::assertion()),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_is_kept_in_the_ledger() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE sync_state (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
            .unwrap();
        let first = Identity::load_or_create(&conn).unwrap();
        let again = Identity::load_or_create(&conn).unwrap();
        assert_eq!(first.fingerprint(), again.fingerprint());
        assert_eq!(first.fingerprint().len(), 64);
        let short = short_fingerprint(first.fingerprint());
        assert_eq!(short.len(), 9);
        assert_eq!(
            short.replace('-', ""),
            first.fingerprint()[..8].to_uppercase()
        );
        assert_eq!(short_fingerprint(""), "");
        conn.execute(
            "UPDATE sync_state SET value = 'broken' WHERE key = ?1",
            [PRIVATE_KEY_KEY],
        )
        .unwrap();
        let replaced = Identity::load_or_create(&conn).unwrap();
        assert_ne!(replaced.fingerprint(), first.fingerprint());
    }
}
