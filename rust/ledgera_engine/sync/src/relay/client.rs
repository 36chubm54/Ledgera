//! HTTPS client of the cloud relay (`rust/ledgera_engine/relay`, see
//! `docs/sync-relay.md`). Blocking, like the rest of the sync layer.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use crate::p2p::P2pResult;
use crate::p2p::transport::MAX_CLOCK_SKEW_S;
use crate::{ErrorCode, SyncError};

/// Long polls wait up to this; requests get a little more on top.
pub const MAX_WAIT_S: u64 = 25;
/// Largest answer read. A relay ends a page near 4 MB; an older one did not,
/// and a page past ureq's own 10 MB limit stopped the feed for good.
const MAX_ANSWER_BYTES: u64 = 64 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(MAX_WAIT_S + 20);

/// Start of the error when the relay no longer knows this device (revoked,
/// signed out elsewhere, account deleted): the app signs out.
pub(super) fn signed_out() -> SyncError {
    ErrorCode::SignedOut.because("signed out of the cloud")
}

/// What signing in returns; the app keeps `device_token` in secure storage.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SignIn {
    pub account_id: String,
    pub email: String,
    pub device_id: String,
    pub device_token: String,
}

/// "Sign in with Google" as the relay offers it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct GoogleMethod {
    pub client_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct SignInMethods {
    #[serde(default)]
    pub google: Option<GoogleMethod>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RelayDevice {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub last_seen: i64,
    #[serde(default)]
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Account {
    pub account_id: String,
    pub email: String,
    pub devices: Vec<RelayDevice>,
    pub max_devices: i64,
    pub used_bytes: i64,
    pub quota_bytes: i64,
    pub has_key_backup: bool,
}

/// One encrypted change as the relay stores it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayChange {
    #[serde(default, skip_serializing)]
    pub seq: i64,
    #[serde(default, skip_serializing)]
    pub author: String,
    pub entity: String,
    pub hlc: String,
    pub deleted: bool,
    pub blob: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ChangesPage {
    pub changes: Vec<RelayChange>,
    pub next: i64,
    pub more: bool,
    /// The relay dropped changes by age before this device took them.
    #[serde(default)]
    pub missed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RelayMessage {
    pub id: i64,
    pub sender: String,
    pub body: String,
}

#[derive(Deserialize)]
struct Messages {
    messages: Vec<RelayMessage>,
}

#[derive(Deserialize)]
struct ErrorBody {
    error: String,
}

/// The relay's address as the app stores it: `https://host[:port]`, no
/// trailing slash. Plain `http://` is allowed only for this computer (a
/// relay run for development).
pub fn normalize_server(server: &str) -> P2pResult<String> {
    let trimmed = server.trim().trim_end_matches('/');
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    };
    let invalid = || ErrorCode::ServerAddress.because("the cloud server address is not valid");
    if !with_scheme.starts_with("https://") && !with_scheme.starts_with("http://") {
        return Err(
            ErrorCode::ServerAddress.because("the cloud server address must start with https://")
        );
    }
    // Parsed the way the requests parse it, so the host checked here is the
    // one the device token goes to. `http` keeps user info in the authority
    // and drops a fragment: neither belongs in this address.
    if with_scheme.contains(['@', '?', '#', '\\']) {
        return Err(invalid());
    }
    let uri: ureq::http::Uri = with_scheme.parse().map_err(|_| invalid())?;
    let authority = uri.authority().ok_or_else(invalid)?;
    let host = authority.host();
    let port = authority.as_str().strip_prefix(host).unwrap_or_default();
    if host.is_empty() || (!port.is_empty() && authority.port_u16().is_none()) {
        return Err(invalid());
    }
    let this_computer =
        host.eq_ignore_ascii_case("localhost") || matches!(host, "127.0.0.1" | "[::1]");
    if uri.scheme_str() == Some("http") && !this_computer {
        return Err(ErrorCode::ServerAddress.because("the cloud server must use https://"));
    }
    Ok(with_scheme)
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(TIMEOUT))
        .tls_config(ledgera_engine_storage::https::tls_config())
        .user_agent(concat!("Ledgera/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// Why the server could not be reached.
fn network_error(error: &ureq::Error) -> SyncError {
    let refused = || {
        ErrorCode::ServerCertificate
            .because("the cloud server is unreachable (certificate or secure connection failed)")
    };
    let detail = match error {
        ureq::Error::Tls(_) | ureq::Error::Rustls(_) => return refused(),
        // A refused certificate arrives as an I/O error of the handshake.
        ureq::Error::Io(io)
            if io
                .get_ref()
                .is_some_and(|inner| inner.is::<rustls::Error>()) =>
        {
            return refused();
        }
        ureq::Error::Timeout(_) => "timed out",
        _ => "no connection",
    };
    ErrorCode::ServerUnreachable.because(format!("the cloud server is unreachable ({detail})"))
}

pub struct RelayClient {
    server: String,
    agent: ureq::Agent,
    device_token: Option<String>,
    access_token: Mutex<Option<String>>,
    /// Whether the clocks of the relay and of this device agreed at its last
    /// answer; `None` before the first one that told the time.
    clock_agrees: Mutex<Option<bool>>,
}

impl RelayClient {
    /// A client for signing in (no device token yet).
    pub fn anonymous(server: &str) -> P2pResult<Self> {
        Ok(Self {
            server: normalize_server(server)?,
            agent: agent(),
            device_token: None,
            access_token: Mutex::new(None),
            clock_agrees: Mutex::new(None),
        })
    }

    /// A client of a signed-in device.
    pub fn signed_in(server: &str, device_token: &str) -> P2pResult<Self> {
        let token = device_token.trim();
        if token.is_empty() {
            return Err(signed_out());
        }
        Ok(Self {
            device_token: Some(token.to_owned()),
            ..Self::anonymous(server)?
        })
    }

    pub fn server(&self) -> &str {
        &self.server
    }

    /// Whether this device's clock shows the time of the relay, which is asked
    /// if it has not answered yet.
    pub(crate) fn clock_agrees(&self) -> P2pResult<bool> {
        let known = || *self.clock_agrees.lock().unwrap_or_else(|p| p.into_inner());
        if known().is_none() {
            self.refresh()?;
        }
        Ok(known() == Some(true))
    }

    fn note_time(&self, date: Option<&str>) {
        let Some(theirs) = date.and_then(|date| httpdate::parse_http_date(date).ok()) else {
            return;
        };
        let now = SystemTime::now();
        let apart = now
            .duration_since(theirs)
            .unwrap_or_else(|behind| behind.duration());
        *self.clock_agrees.lock().unwrap_or_else(|p| p.into_inner()) =
            Some(apart.as_secs() <= MAX_CLOCK_SKEW_S.unsigned_abs());
    }

    /// One request; `Ok((status, body))` for any HTTP answer.
    fn send(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<&Value>,
    ) -> P2pResult<(u16, Value)> {
        let url = format!("{}{path}", self.server);
        let auth = token.map(|token| format!("Bearer {token}"));
        let result = match (method, body) {
            ("GET", _) => {
                let mut request = self.agent.get(&url);
                if let Some(auth) = &auth {
                    request = request.header("authorization", auth);
                }
                request.call()
            }
            ("DELETE", _) => {
                let mut request = self.agent.delete(&url);
                if let Some(auth) = &auth {
                    request = request.header("authorization", auth);
                }
                request.call()
            }
            (_, body) => {
                let mut request = if method == "PUT" {
                    self.agent.put(&url)
                } else {
                    self.agent.post(&url)
                };
                if let Some(auth) = &auth {
                    request = request.header("authorization", auth);
                }
                request.send_json(body.cloned().unwrap_or_else(|| json!({})))
            }
        };
        let mut response = result.map_err(|error| network_error(&error))?;
        let status = response.status().as_u16();
        self.note_time(
            response
                .headers()
                .get("date")
                .and_then(|date| date.to_str().ok()),
        );
        let text = response
            .body_mut()
            .with_config()
            .limit(MAX_ANSWER_BYTES)
            .read_to_string()
            .map_err(|error| network_error(&error))?;
        let value = if text.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&text).unwrap_or(Value::Null)
        };
        Ok((status, value))
    }

    fn check(status: u16, body: Value) -> P2pResult<Value> {
        if (200..300).contains(&status) {
            return Ok(body);
        }
        let code = serde_json::from_value::<ErrorBody>(body)
            .map(|body| body.error)
            .unwrap_or_else(|_| format!("http {status}"));
        let reason = match code.as_str() {
            "signed_out" | "unauthorized" => return Err(signed_out()),
            "rate_limited" | "code_sent_recently" => ErrorCode::RateLimited,
            "email_not_allowed" => ErrorCode::EmailNotAllowed,
            "email_invalid" => ErrorCode::EmailInvalid,
            "mail_failed" => ErrorCode::MailFailed,
            "code_invalid" => ErrorCode::SignInCodeWrong,
            "code_expired" | "login_id_missing" => ErrorCode::SignInCodeExpired,
            "code_attempts_exceeded" => ErrorCode::SignInCodeAttempts,
            "device_limit" => ErrorCode::DeviceLimit,
            "quota_exceeded" => ErrorCode::Quota,
            "google_disabled" => ErrorCode::GoogleDisabled,
            "google_email_unverified" => ErrorCode::GoogleEmailUnverified,
            "google_refused" | "google_request_invalid" => ErrorCode::GoogleRefused,
            "google_unavailable" => ErrorCode::GoogleUnavailable,
            "not_found" => ErrorCode::NotFound,
            "ledger_erased" => ErrorCode::LedgerErased,
            _ => ErrorCode::Other,
        };
        Err(reason.because(format!("the cloud server refused: {code}")))
    }

    fn anonymous_call(&self, method: &str, path: &str, body: Value) -> P2pResult<Value> {
        let (status, value) = self.send(method, path, None, Some(&body))?;
        Self::check(status, value)
    }

    fn refresh(&self) -> P2pResult<String> {
        let device_token = self.device_token.as_deref().ok_or_else(signed_out)?;
        let body = self.anonymous_call(
            "POST",
            "/v1/auth/refresh",
            json!({ "device_token": device_token }),
        )?;
        let token = body
            .get("access_token")
            .and_then(Value::as_str)
            .ok_or("the cloud server sent no access token")?
            .to_owned();
        *self.access_token.lock().unwrap_or_else(|p| p.into_inner()) = Some(token.clone());
        Ok(token)
    }

    /// A request as this device: refreshes the access token when it expired.
    fn call(&self, method: &str, path: &str, body: Option<Value>) -> P2pResult<Value> {
        let (status, value) = self.answer(method, path, body)?;
        Self::check(status, value)
    }

    /// The same for a request an older relay does not know: `None` then.
    fn call_new(&self, method: &str, path: &str, body: Option<Value>) -> P2pResult<Option<Value>> {
        let (status, value) = self.answer(method, path, body)?;
        // Its own refusals have a body, an unknown path has none.
        if matches!(status, 404 | 405) && value.is_null() {
            return Ok(None);
        }
        Self::check(status, value).map(Some)
    }

    fn answer(&self, method: &str, path: &str, body: Option<Value>) -> P2pResult<(u16, Value)> {
        let cached = self
            .access_token
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let token = match cached {
            Some(token) => token,
            None => self.refresh()?,
        };
        let (status, value) = self.send(method, path, Some(&token), body.as_ref())?;
        if status == 401 {
            let token = self.refresh()?;
            return self.send(method, path, Some(&token), body.as_ref());
        }
        Ok((status, value))
    }

    // ----- sign-in ----------------------------------------------------------

    /// How the relay lets people sign in. An older relay without the list
    /// offers the email code only.
    pub fn sign_in_methods(&self) -> P2pResult<SignInMethods> {
        let (status, body) = self.send("GET", "/v1/auth/methods", None, None)?;
        if status == 404 {
            return Ok(SignInMethods::default());
        }
        serde_json::from_value(Self::check(status, body)?).map_err(|e| e.to_string().into())
    }

    /// Trades a Google authorization code (with its PKCE verifier and the
    /// loopback address it was sent to) for this device's token.
    pub fn google_sign_in(
        &self,
        code: &str,
        code_verifier: &str,
        redirect_uri: &str,
        device_id: &str,
        device_name: &str,
    ) -> P2pResult<SignIn> {
        let body = self.anonymous_call(
            "POST",
            "/v1/auth/google",
            json!({
                "code": code,
                "code_verifier": code_verifier,
                "redirect_uri": redirect_uri,
                "device_id": device_id,
                "device_name": device_name,
            }),
        )?;
        serde_json::from_value(body).map_err(|error| error.to_string().into())
    }

    /// Mails a 6-digit code to `email`; returns the id of this sign-in, which
    /// goes back with the code.
    pub fn request_code(&self, email: &str) -> P2pResult<String> {
        let body =
            self.anonymous_call("POST", "/v1/auth/email/start", json!({ "email": email }))?;
        // A relay before sign-in ids sends none and asks for none.
        Ok(body
            .get("login_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned())
    }

    pub fn sign_in(
        &self,
        email: &str,
        login_id: &str,
        code: &str,
        device_id: &str,
        device_name: &str,
    ) -> P2pResult<SignIn> {
        let body = self.anonymous_call(
            "POST",
            "/v1/auth/email/verify",
            json!({ "email": email, "login_id": login_id, "code": code, "device_id": device_id, "device_name": device_name }),
        )?;
        serde_json::from_value(body).map_err(|error| error.to_string().into())
    }

    pub fn account(&self) -> P2pResult<Account> {
        serde_json::from_value(self.call("GET", "/v1/account", None)?)
            .map_err(|error| error.to_string().into())
    }

    pub fn revoke_device(&self, device_id: &str) -> P2pResult<()> {
        self.call("DELETE", &format!("/v1/devices/{device_id}"), None)
            .map(|_| ())
    }

    pub fn sign_out(&self) -> P2pResult<()> {
        self.call("POST", "/v1/auth/logout", None).map(|_| ())
    }

    pub fn delete_account(&self) -> P2pResult<()> {
        self.call("DELETE", "/v1/account", None).map(|_| ())
    }

    // ----- ledgers ------------------------------------------------------------
    //
    // `ledger` is the number of a ledger: letters, digits, `-` and `_`, or
    // empty for the one from before profiles.

    /// The person wants `ledger` in the cloud. Returns whether it had been
    /// erased there: nothing this device sent is left then.
    pub fn resume_ledger(&self, ledger: &str) -> P2pResult<bool> {
        let body = Some(json!({ "ledger": ledger }));
        let answer = self.call_new("PUT", "/v1/account/ledger", body)?;
        Ok(answer.is_some_and(|answer| answer["erased"] == Value::Bool(true)))
    }

    /// Erases `ledger` for the whole account: the other devices are refused.
    pub fn erase_ledger(&self, ledger: &str) -> P2pResult<()> {
        let path = format!("/v1/account/ledger?ledger={ledger}");
        // 204 has no body either, but its status is not one of an unknown path.
        self.call_new("DELETE", &path, None)?
            .map(drop)
            .ok_or_else(|| ErrorCode::ServerOutdated.because("the server cannot erase one ledger"))
    }

    // ----- recovery key -----------------------------------------------------

    /// The wrapped group key the account keeps for `ledger`, if any.
    pub fn key_backup(&self, ledger: &str) -> P2pResult<Option<String>> {
        let path = format!("/v1/account/key-backup?ledger={ledger}");
        let body = self.call("GET", &path, None)?;
        Ok(body.get("blob").and_then(Value::as_str).map(str::to_owned))
    }

    /// Those of all ledgers: `(ledger, blob)`. An older relay tells only that
    /// of the ledger from before profiles.
    pub fn key_backups(&self) -> P2pResult<Vec<(String, String)>> {
        let Some(body) = self.call_new("GET", "/v1/account/key-backups", None)? else {
            let first = self.key_backup("")?;
            return Ok(first.map(|blob| (String::new(), blob)).into_iter().collect());
        };
        let text = |item: &Value, name: &str| {
            item.get(name)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Ok(body
            .get("backups")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|item| (text(item, "ledger"), text(item, "blob")))
            .collect())
    }

    pub fn set_key_backup(&self, ledger: &str, blob: &str) -> P2pResult<()> {
        self.call(
            "PUT",
            "/v1/account/key-backup",
            Some(json!({ "ledger": ledger, "blob": blob })),
        )
        .map(|_| ())
    }

    pub fn delete_key_backup(&self, ledger: &str) -> P2pResult<()> {
        let path = format!("/v1/account/key-backup?ledger={ledger}");
        self.call("DELETE", &path, None).map(|_| ())
    }

    // ----- change feed ------------------------------------------------------

    pub fn push(&self, ledger: &str, changes: &[RelayChange]) -> P2pResult<i64> {
        let body = self.call(
            "POST",
            "/v1/changes",
            Some(json!({ "ledger": ledger, "changes": changes })),
        )?;
        Ok(body.get("seq").and_then(Value::as_i64).unwrap_or_default())
    }

    pub fn pull(
        &self,
        ledger: &str,
        since: i64,
        limit: usize,
        wait_s: u64,
    ) -> P2pResult<ChangesPage> {
        let path = format!(
            "/v1/changes?ledger={ledger}&since={since}&limit={limit}&wait={}",
            wait_s.min(MAX_WAIT_S)
        );
        serde_json::from_value(self.call("GET", &path, None)?)
            .map_err(|error| error.to_string().into())
    }

    pub fn ack(&self, ledger: &str, seq: i64) -> P2pResult<()> {
        self.call(
            "POST",
            "/v1/changes/ack",
            Some(json!({ "ledger": ledger, "seq": seq })),
        )
        .map(|_| ())
    }

    // ----- messages ---------------------------------------------------------

    pub fn send_message(&self, to: &str, body: &str) -> P2pResult<()> {
        self.call(
            "POST",
            "/v1/messages",
            Some(json!({ "to": to, "body": body })),
        )
        .map(|_| ())
    }

    pub fn messages(&self, since: i64, wait_s: u64) -> P2pResult<Vec<RelayMessage>> {
        let path = format!("/v1/messages?since={since}&wait={}", wait_s.min(MAX_WAIT_S));
        let body: Messages =
            serde_json::from_value(self.call("GET", &path, None)?).map_err(|e| e.to_string())?;
        Ok(body.messages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusals_of_the_server_have_codes() {
        for (answer, code) in [
            ("signed_out", ErrorCode::SignedOut),
            ("unauthorized", ErrorCode::SignedOut),
            ("code_sent_recently", ErrorCode::RateLimited),
            ("login_id_missing", ErrorCode::SignInCodeExpired),
            ("mail_failed", ErrorCode::MailFailed),
            ("invented_later", ErrorCode::Other),
        ] {
            let error = RelayClient::check(400, json!({"error": answer})).unwrap_err();
            assert_eq!(error.code, code, "{answer}");
        }
        let error = RelayClient::check(502, Value::Null).unwrap_err();
        assert_eq!(error.code, ErrorCode::Other);
    }

    #[test]
    fn server_addresses() {
        assert_eq!(
            normalize_server("relay.example.com/").unwrap(),
            "https://relay.example.com"
        );
        assert_eq!(
            normalize_server("https://relay.example.com:8443").unwrap(),
            "https://relay.example.com:8443"
        );
        assert_eq!(
            normalize_server("http://127.0.0.1:8787").unwrap(),
            "http://127.0.0.1:8787"
        );
        assert!(normalize_server("http://relay.example.com").is_err());
        assert!(normalize_server("ftp://relay").is_err());
        assert!(normalize_server("  ").is_err());
        for local in ["http://localhost:8787", "http://[::1]:8787"] {
            assert_eq!(normalize_server(local).unwrap(), local);
        }
    }

    #[test]
    fn a_server_address_names_no_other_host() {
        for address in [
            "http://localhost:1@evil.example",
            "http://127.0.0.1@evil.example",
            "http://localhost@evil.example:80",
            "http://localhost\\@evil.example",
            "http://localhost.evil.example",
            "http://[::1].evil.example",
            "https://relay.example.com@evil.example",
            "https://relay.example.com?x=1",
            "https://relay.example.com#x",
            "https://relay.example.com:",
            "https://relay.example.com:99999",
            "https://relay example.com",
            "https://:8443",
        ] {
            assert!(normalize_server(address).is_err(), "{address}");
        }
    }
}
