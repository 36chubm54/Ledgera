//! UniFFI surface of the certificates the engine trusts.

/// Android only, once, before the first request: the certificates (DER) the system trusts.
/// Other systems check certificates themselves, and this does nothing there.
#[uniffi::export]
pub fn trust_root_certificates(certificates: Vec<Vec<u8>>) {
    #[cfg(target_os = "android")]
    ledgera_engine_storage::https::trust_roots(&certificates);
    #[cfg(not(target_os = "android"))]
    drop(certificates);
}
