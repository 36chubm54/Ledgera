//! "Sign in with Google" on this device: the consent page opens in the
//! system browser with PKCE (RFC 7636), Google sends the browser back to a
//! one-time listener on `127.0.0.1` (RFC 8252, loopback redirect), and the
//! authorization code goes to the relay, which trades it at Google and signs
//! this device in. The OAuth client secret never reaches the app.

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use super::client::{RelayClient, SignIn};
use crate::p2p::P2pResult;
use crate::p2p::crypto;
use crate::{ErrorCode, SyncError};

/// Google's consent page. Fixed here: a relay that named another one could
/// send the person to a page that only looks like Google's.
const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
fn disabled() -> SyncError {
    ErrorCode::GoogleDisabled.because("google sign-in is not available on this server")
}

pub(super) fn given_up() -> SyncError {
    ErrorCode::GoogleCancelled.because("google sign-in was cancelled")
}
/// How long the browser has to come back.
pub const WAIT: Duration = Duration::from_secs(5 * 60);
const MAX_REQUEST_BYTES: usize = 16 * 1024;

/// The words of the page the browser shows when it comes back (the app's
/// language; the page itself has no other text).
#[derive(Debug, Clone, Default)]
pub struct ReturnPage {
    pub signed_in: String,
    pub failed: String,
}

/// A sign-in under way: the browser has the consent page, this waits for it.
pub struct GoogleSignIn {
    client: RelayClient,
    listener: TcpListener,
    verifier: String,
    state: String,
    redirect_uri: String,
    auth_url: String,
}

impl GoogleSignIn {
    /// Asks the relay for its Google client and opens the loopback listener.
    pub fn begin(server: &str) -> P2pResult<Self> {
        let client = RelayClient::anonymous(server)?;
        let google = client.sign_in_methods()?.google.ok_or_else(disabled)?;
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let redirect_uri = format!("http://127.0.0.1:{port}");
        // 32 random bytes are 43 characters of base64url: the shortest verifier allowed.
        let verifier = b64url(&crypto::random_bytes::<32>());
        let challenge = b64url(&Sha256::digest(verifier.as_bytes()));
        let state = b64url(&crypto::random_bytes::<16>());
        let auth_url = format!(
            "{AUTH_URL}?{}",
            query(&[
                ("client_id", google.client_id.as_str()),
                ("redirect_uri", &redirect_uri),
                ("response_type", "code"),
                ("scope", "openid email"),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
                ("state", &state),
                ("prompt", "select_account"),
            ])
        );
        Ok(Self {
            client,
            listener,
            verifier,
            state,
            redirect_uri,
            auth_url,
        })
    }

    /// The page to open in the system browser.
    pub fn auth_url(&self) -> &str {
        &self.auth_url
    }

    /// Waits for the browser, then signs this device in through the relay.
    pub fn finish(
        self,
        device_id: &str,
        device_name: &str,
        page: &ReturnPage,
        wait: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> P2pResult<SignIn> {
        let deadline = Instant::now() + wait;
        loop {
            if cancelled() {
                return Err(given_up());
            }
            if Instant::now() >= deadline {
                return Err(ErrorCode::GoogleTimeout
                    .because("google sign-in got no answer from the browser"));
            }
            let stream = match self.listener.accept() {
                Ok((stream, _)) => stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                }
                Err(error) => return Err(error.to_string().into()),
            };
            match self.answer(stream, page) {
                Answer::Ignore => continue,
                Answer::Refused => return Err(given_up()),
                Answer::Code(code) => {
                    return self.client.google_sign_in(
                        &code,
                        &self.verifier,
                        &self.redirect_uri,
                        device_id,
                        device_name,
                    );
                }
            }
        }
    }

    /// Reads one request of the browser and answers it.
    fn answer(&self, mut stream: TcpStream, page: &ReturnPage) -> Answer {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let Some(target) = read_target(&mut stream) else {
            return Answer::Ignore;
        };
        let Some(params) = target.strip_prefix("/?").map(parse_query) else {
            // The browser also asks for /favicon.ico and the like.
            respond(&mut stream, "404 Not Found", "");
            return Answer::Ignore;
        };
        let param = |name: &str| {
            params
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        // Not this sign-in's answer (an old tab, or another page posting here).
        if param("state").as_deref() != Some(self.state.as_str()) {
            respond(&mut stream, "400 Bad Request", "");
            return Answer::Ignore;
        }
        match param("code").filter(|code| !code.is_empty()) {
            Some(code) => {
                respond(&mut stream, "200 OK", &page.signed_in);
                Answer::Code(code)
            }
            None => {
                respond(&mut stream, "200 OK", &page.failed);
                Answer::Refused
            }
        }
    }
}

enum Answer {
    Ignore,
    Refused,
    Code(String),
}

/// The path and query of an HTTP request (`GET /?code=… HTTP/1.1`).
fn read_target(stream: &mut TcpStream) -> Option<String> {
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 1024];
    while !buffer.windows(4).any(|w| w == b"\r\n\r\n") {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if buffer.len() > MAX_REQUEST_BYTES {
            return None;
        }
    }
    let text = String::from_utf8_lossy(&buffer);
    let mut parts = text.lines().next()?.split(' ');
    match (parts.next(), parts.next()) {
        (Some("GET"), Some(target)) => Some(target.to_owned()),
        _ => None,
    }
}

fn respond(stream: &mut TcpStream, status: &str, text: &str) {
    let body = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>Ledgera</title></head>\
         <body style=\"font-family:system-ui,sans-serif;margin:3em auto;max-width:32em;text-align:center\">\
         <h2>Ledgera</h2><p>{}</p></body></html>",
        escape_html(text)
    );
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.flush();
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn b64url(data: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(data)
}

fn query(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Percent-encoding of everything but the unreserved characters (RFC 3986).
fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decode(key), decode(value))
        })
        .collect()
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            byte => out.push(byte),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_strings_round_trip() {
        let pairs = [("code", "4/0Ab-x_y.z~"), ("scope", "openid email")];
        let text = query(&pairs);
        assert_eq!(text, "code=4%2F0Ab-x_y.z~&scope=openid%20email");
        assert_eq!(
            parse_query(&text),
            [
                ("code".to_owned(), "4/0Ab-x_y.z~".to_owned()),
                ("scope".to_owned(), "openid email".to_owned())
            ]
        );
        assert_eq!(decode("a+b%2"), "a b%2");
        assert_eq!(decode("%D0%9C"), "М");
        assert_eq!(
            escape_html("<b>\"x\" & 'y'</b>"),
            "&lt;b&gt;&quot;x&quot; &amp; &#39;y&#39;&lt;/b&gt;"
        );
    }

    #[test]
    fn the_verifier_and_challenge_follow_rfc_7636() {
        // RFC 7636, appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            b64url(&Sha256::digest(verifier.as_bytes())),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(b64url(&[0_u8; 32]).len(), 43);
    }
}
