//! The relay's certificate is checked by the operating system: a relay under a
//! private CA works once the computer trusts that CA. Alone in its file: the
//! CA is named through the environment of the whole process.
#![cfg(target_os = "linux")]

use ledgera_engine_sync::relay::RelayClient;
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;

/// An HTTPS server on 127.0.0.1 with a certificate for `localhost` issued by
/// `ca`; answers every request like a relay without Google.
#[allow(deprecated)] // as in `p2p::tls::provider`
fn serve(ca: &Issuer<'_, KeyPair>) -> String {
    let key = KeyPair::generate().unwrap();
    let cert = CertificateParams::new(vec!["localhost".to_owned()])
        .unwrap()
        .signed_by(&key, ca)
        .unwrap();
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![cert.der().clone()],
        rustls::pki_types::PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
    )
    .unwrap();
    let config = Arc::new(config);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let connection = rustls::ServerConnection::new(Arc::clone(&config)).unwrap();
            let mut tls = rustls::StreamOwned::new(connection, stream);
            if tls.read(&mut [0; 4096]).is_ok() {
                let body = r#"{"email":true,"google":null}"#;
                let _ = write!(
                    tls,
                    "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        }
    });
    format!("https://localhost:{port}")
}

fn authority() -> (Issuer<'static, KeyPair>, String) {
    let key = KeyPair::generate().unwrap();
    let mut params = CertificateParams::new(Vec::new()).unwrap();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    use base64::Engine as _;
    let der = params.self_signed(&key).unwrap().der().to_vec();
    let pem = format!(
        "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n",
        base64::engine::general_purpose::STANDARD.encode(der)
    );
    (Issuer::new(params, key), pem)
}

#[test]
fn a_private_authority_the_computer_trusts_is_enough() {
    let (trusted, pem) = authority();
    let (unknown, _) = authority();
    let file = std::env::temp_dir().join(format!("ledgera-relay-ca-{}.pem", std::process::id()));
    std::fs::write(&file, pem).unwrap();
    // SAFETY: the only test of this process, before it starts any thread.
    unsafe {
        std::env::set_var("SSL_CERT_FILE", &file);
        std::env::remove_var("SSL_CERT_DIR");
    }
    let methods = |server: String| RelayClient::anonymous(&server).unwrap().sign_in_methods();
    assert_eq!(methods(serve(&trusted)).unwrap().google, None);
    let error = methods(serve(&unknown)).unwrap_err();
    assert_eq!(
        error.code,
        ledgera_engine_sync::ErrorCode::ServerCertificate,
        "{error}"
    );
    let _ = std::fs::remove_file(&file);
}
