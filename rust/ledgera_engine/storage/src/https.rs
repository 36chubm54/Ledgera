//! HTTPS requests of the engine, checked against the certificates this device trusts.

use std::fmt;
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
#[cfg(target_os = "android")]
use std::sync::OnceLock;
use std::time::Duration;

use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

#[cfg(target_os = "android")]
static TRUSTED_ROOTS: OnceLock<RootCerts> = OnceLock::new();

/// Android gives its certificates to apps only through Java, so the app hands them over (DER)
/// before the first request. Without them every connection is refused.
#[cfg(target_os = "android")]
pub fn trust_roots(certificates: &[Vec<u8>]) {
    let roots: Vec<_> = certificates
        .iter()
        .map(|der| ureq::tls::Certificate::from_der(der).to_owned())
        .collect();
    TRUSTED_ROOTS.get_or_init(|| RootCerts::new_with_certs(&roots));
}

#[cfg(target_os = "android")]
fn roots() -> RootCerts {
    TRUSTED_ROOTS
        .get()
        .cloned()
        .unwrap_or_else(|| RootCerts::new_with_certs(&[]))
}

/// The operating system checks them: it works behind an antivirus that re-signs HTTPS traffic
/// and with a private authority the computer trusts.
#[cfg(not(target_os = "android"))]
fn roots() -> RootCerts {
    RootCerts::PlatformVerifier
}

/// Ring builds on Windows without cmake and NASM.
pub fn tls_config() -> TlsConfig {
    tls_config_with(roots())
}

#[allow(deprecated)]
fn tls_config_with(roots: RootCerts) -> TlsConfig {
    TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(roots)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build()
}

pub(crate) struct Request<'a> {
    pub url: &'a str,
    /// The only address `host` may be reached at: a second lookup must not land elsewhere.
    pub pinned: Option<Pinned>,
    /// Redirects followed here; with 0 the answer carries the `location`.
    pub redirects: u32,
    pub timeout: Duration,
    pub headers: &'a [(&'static str, String)],
    /// A POST with this body, sent as typed.
    pub post: Option<&'a str>,
    pub max_bytes: usize,
}

pub(crate) struct Answer {
    pub status: u16,
    pub location: String,
    pub body: String,
}

/// Never holds the address: a key may be part of it.
#[derive(Debug)]
pub(crate) struct Failure {
    /// The network failed, so another try may help.
    pub retryable: bool,
    pub message: String,
}

impl Failure {
    pub fn refused(message: impl Into<String>) -> Self {
        Self {
            retryable: false,
            message: message.into(),
        }
    }
}

pub(crate) struct Pinned {
    pub host: String,
    pub address: SocketAddr,
}

struct PinnedResolver {
    pinned: Option<Pinned>,
    system: DefaultResolver,
}

impl fmt::Debug for PinnedResolver {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PinnedResolver")
    }
}

impl Resolver for PinnedResolver {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let host = uri.host().unwrap_or_default().trim_matches(['[', ']']);
        match &self.pinned {
            Some(pinned) if host.eq_ignore_ascii_case(&pinned.host) => {
                let mut addresses = self.empty();
                addresses.push(pinned.address);
                Ok(addresses)
            }
            // The proxy of the system.
            _ => self.system.resolve(uri, config, timeout),
        }
    }
}

pub(crate) fn send(request: Request<'_>) -> Result<Answer, Failure> {
    send_with(request, true)
}

/// `https_only` is off only in tests, which answer from this computer.
fn send_with(request: Request<'_>, https_only: bool) -> Result<Answer, Failure> {
    let mut config = ureq::Agent::config_builder();
    if !https_only {
        // A proxy of the developer's computer would take the call away from the test.
        config = config.proxy(None);
    }
    let config = config
        .https_only(https_only)
        .http_status_as_error(false)
        .max_redirects(request.redirects)
        .timeout_global(Some(request.timeout))
        .tls_config(tls_config())
        .user_agent("Ledgera currency refresh")
        .build();
    let resolver = PinnedResolver {
        pinned: request.pinned,
        system: DefaultResolver::default(),
    };
    let agent = ureq::Agent::with_parts(config, DefaultConnector::default(), resolver);
    let answer = match request.post {
        Some(body) => {
            let mut call = agent.post(request.url);
            for (name, value) in request.headers {
                call = call.header(*name, value);
            }
            if body.trim().is_empty() {
                call.send_empty()
            } else {
                call.content_type("application/x-www-form-urlencoded").send(body)
            }
        }
        None => {
            let mut call = agent.get(request.url);
            for (name, value) in request.headers {
                call = call.header(*name, value);
            }
            call.call()
        }
    };
    let mut answer = answer.map_err(|error| failure(&error))?;
    let status = answer.status().as_u16();
    if status >= 400 {
        return Err(Failure::refused(format!("the server answered HTTP {status}")));
    }
    let location = answer
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let bytes = answer
        .body_mut()
        .with_config()
        .limit(request.max_bytes as u64)
        .read_to_vec()
        .map_err(|error| failure(&error))?;
    let body = String::from_utf8(bytes)
        .map_err(|_| Failure::refused("the answer is not valid UTF-8"))?;
    Ok(Answer {
        status,
        location,
        body,
    })
}

fn failure(error: &ureq::Error) -> Failure {
    let certificate = "the secure connection failed (certificate)";
    let (retryable, message) = match error {
        ureq::Error::Timeout(_) => (true, "the server did not answer in time"),
        ureq::Error::HostNotFound => (true, "the server was not found"),
        ureq::Error::ConnectionFailed => (true, "no connection to the server"),
        ureq::Error::Tls(_) | ureq::Error::Rustls(_) => (false, certificate),
        // A refused certificate arrives as an I/O error of the handshake.
        ureq::Error::Io(io) if io.get_ref().is_some_and(|inner| inner.is::<rustls::Error>()) => {
            (false, certificate)
        }
        ureq::Error::Io(io) if io.kind() == io::ErrorKind::InvalidInput => {
            (false, "the address is not valid")
        }
        ureq::Error::Io(_) => (true, "no connection to the server"),
        ureq::Error::BodyExceedsLimit(_) => (false, "the answer is too large"),
        ureq::Error::RequireHttpsOnly(_) => (false, "the server redirected to an address without HTTPS"),
        ureq::Error::TooManyRedirects | ureq::Error::RedirectFailed => {
            (false, "the server redirected too many times")
        }
        _ => (false, "the request failed"),
    };
    Failure {
        retryable,
        message: message.to_owned(),
    }
}

/// Where a `Location` leads from `url`: it may name only a path.
pub(crate) fn join(url: &str, location: &str) -> String {
    let location = location.trim();
    if location.contains("://") && !location.starts_with(['/', '?']) {
        return location.to_owned();
    }
    if location.starts_with("//") {
        return format!("https:{location}");
    }
    let start = url.find("://").map_or(0, |index| index + 3);
    let path_start = url[start..]
        .find(['/', '?', '#'])
        .map_or(url.len(), |index| start + index);
    let origin = &url[..path_start];
    let path = url[path_start..].split(['?', '#']).next().unwrap_or_default();
    if location.starts_with('/') {
        format!("{origin}{location}")
    } else if location.starts_with('?') {
        format!("{origin}{path}{location}")
    } else {
        let folder = path.rfind('/').map_or("/", |index| &path[..=index]);
        format!("{origin}{folder}{location}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    /// Answers one request with `answer` and returns what was asked.
    fn server(answer: &'static str) -> (SocketAddr, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let asked = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut asked = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let read = stream.read(&mut buffer).unwrap();
                asked.extend_from_slice(&buffer[..read]);
                let text = String::from_utf8_lossy(&asked).to_ascii_lowercase();
                let length = text
                    .split("content-length: ")
                    .nth(1)
                    .and_then(|rest| rest.split("\r\n").next())
                    .map_or(0, |value| value.parse::<usize>().unwrap());
                if read == 0 || text.split_once("\r\n\r\n").is_some_and(|(_, body)| body.len() >= length) {
                    break;
                }
            }
            stream.write_all(answer.as_bytes()).unwrap();
            String::from_utf8(asked).unwrap()
        });
        (address, asked)
    }

    fn request<'a>(url: &'a str, address: SocketAddr, headers: &'a [(&'static str, String)]) -> Request<'a> {
        Request {
            url,
            pinned: Some(Pinned { host: "rates.example.com".to_owned(), address }),
            redirects: 0,
            timeout: Duration::from_secs(10),
            headers,
            post: None,
            max_bytes: 16,
        }
    }

    #[test]
    fn asks_the_pinned_address_and_sends_a_body_as_typed() {
        let (address, asked) = server("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
        let url = format!("http://rates.example.com:{}/v1", address.port());
        let headers = [("X-API-Key", "secret".to_owned())];
        let answer = send_with(
            Request { post: Some("@C:/Users/me/finance.db"), ..request(&url, address, &headers) },
            false,
        )
        .unwrap();
        assert_eq!((answer.status, answer.body.as_str()), (200, "ok"));
        let asked = asked.join().unwrap();
        assert!(asked.starts_with("POST /v1 HTTP/1.1\r\n"), "{asked}");
        assert!(asked.to_ascii_lowercase().contains("x-api-key: secret\r\n"), "{asked}");
        assert!(asked.ends_with("\r\n\r\n@C:/Users/me/finance.db"), "{asked}");
    }

    #[test]
    fn a_redirect_is_returned_not_followed() {
        let (address, asked) =
            server("HTTP/1.1 302 Found\r\nLocation: /next\r\nContent-Length: 0\r\n\r\n");
        let url = format!("http://rates.example.com:{}/v1", address.port());
        let answer = send_with(request(&url, address, &[]), false).unwrap();
        asked.join().unwrap();
        assert_eq!((answer.status, answer.location.as_str()), (302, "/next"));
    }

    #[test]
    fn refusals_are_not_retried_and_a_lost_connection_is() {
        for (answer, message) in [
            ("HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n", "the server answered HTTP 401"),
            ("HTTP/1.1 200 OK\r\nContent-Length: 17\r\n\r\n12345678901234567", "the answer is too large"),
        ] {
            let (address, asked) = server(answer);
            let url = format!("http://rates.example.com:{}/", address.port());
            let failure = send_with(request(&url, address, &[]), false).err().unwrap();
            asked.join().unwrap();
            assert_eq!((failure.retryable, failure.message.as_str()), (false, message));
        }
        let address = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let url = format!("http://rates.example.com:{}/", address.port());
        assert!(send_with(request(&url, address, &[]), false).err().unwrap().retryable);
    }

    #[test]
    fn plain_http_is_refused() {
        let address = "127.0.0.1:9".parse().unwrap();
        let failure = send(request("http://rates.example.com/?key=secret", address, &[])).err().unwrap();
        assert!(!failure.retryable);
        assert!(!failure.message.contains("secret"));
    }

    /// What Android does: the engine knows only the certificates it was given.
    #[test]
    #[allow(deprecated)]
    fn only_the_given_roots_are_trusted() {
        let key = rcgen::KeyPair::generate().unwrap();
        let mut params = rcgen::CertificateParams::new(vec!["localhost".to_owned()]).unwrap();
        params.is_ca = rcgen::IsCa::NoCa;
        let certificate = params.self_signed(&key).unwrap();
        let der = certificate.der().clone();
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let server = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![der.clone()], key.serialize_der().try_into().unwrap())
            .unwrap();
        let server = Arc::new(server);

        for trusted in [true, false] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("https://localhost:{}/", listener.local_addr().unwrap().port());
            let server = server.clone();
            let answering = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut connection = rustls::ServerConnection::new(server).unwrap();
                let mut tls = rustls::Stream::new(&mut connection, &mut stream);
                let mut buffer = [0; 4096];
                if tls.read(&mut buffer).is_ok() {
                    let _ = tls.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                }
            });
            let roots: Vec<_> = trusted
                .then(|| ureq::tls::Certificate::from_der(&der).to_owned())
                .into_iter()
                .collect();
            let config = ureq::Agent::config_builder()
                .proxy(None)
                .timeout_global(Some(Duration::from_secs(10)))
                .tls_config(tls_config_with(RootCerts::new_with_certs(&roots)))
                .build();
            let answer = ureq::Agent::new_with_config(config).get(&url).call();
            answering.join().unwrap();
            match answer {
                Ok(answer) => assert!(trusted && answer.status() == 200),
                Err(error) => {
                    let failure = failure(&error);
                    assert!(!trusted && !failure.retryable, "{error}");
                    assert_eq!(failure.message, "the secure connection failed (certificate)");
                }
            }
        }
    }

    #[test]
    fn a_location_may_name_only_a_path() {
        let url = "https://a.example:8443/v1/rates?x=1";
        assert_eq!(join(url, "https://b.example/r"), "https://b.example/r");
        assert_eq!(join(url, "//b.example/r"), "https://b.example/r");
        assert_eq!(join(url, "/r?u=http://c"), "https://a.example:8443/r?u=http://c");
        assert_eq!(join(url, "latest"), "https://a.example:8443/v1/latest");
        assert_eq!(join(url, "?y=2"), "https://a.example:8443/v1/rates?y=2");
        assert_eq!(join("https://a.example", "r"), "https://a.example/r");
    }
}
