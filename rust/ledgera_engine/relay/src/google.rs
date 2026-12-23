//! "Sign in with Google" for the desktop app.
//!
//! The app opens Google's consent page in the system browser with PKCE and a
//! loopback redirect (`http://127.0.0.1:<port>`), receives the authorization
//! code there and hands it to the relay with its PKCE verifier. The relay
//! trades the code for tokens itself, so the OAuth client secret stays on the
//! server, and takes the person's verified email from the ID token. That token
//! comes straight from Google's token endpoint over TLS, so its signature need
//! not be checked again (OpenID Connect Core 1.0, 3.1.3.7, item 6).

use base64::Engine as _;
use serde::Deserialize;
use std::sync::Arc;
use std::time::Duration;

pub const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const ISSUERS: [&str; 2] = ["https://accounts.google.com", "accounts.google.com"];
/// Clocks of Google and of this server may differ a little.
const CLOCK_SKEW_S: i64 = 300;

/// The OAuth client of a Google Cloud project, of type "Desktop app".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoogleConfig {
    pub client_id: String,
    pub client_secret: String,
    /// Google's token endpoint; tests point it at a stand-in.
    pub token_url: String,
}

/// Why a Google sign-in failed, as the API reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoogleError {
    /// Google refused the code (expired, used twice, wrong verifier or redirect).
    Refused,
    /// Google could not be reached or answered something unexpected.
    Unavailable,
    /// The ID token is not for this client, is expired or carries no email.
    BadToken,
    /// The Google account's email address is not verified.
    EmailUnverified,
}

#[derive(Deserialize)]
struct TokenResponse {
    id_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Claims {
    iss: String,
    aud: String,
    exp: i64,
    email: Option<String>,
    #[serde(default)]
    email_verified: EmailVerified,
}

/// Google sends `true`; older tokens had `"true"`.
#[derive(Debug, Default, Deserialize)]
#[serde(untagged)]
enum EmailVerified {
    Flag(bool),
    Text(String),
    #[default]
    Missing,
}

impl EmailVerified {
    fn yes(&self) -> bool {
        match self {
            Self::Flag(flag) => *flag,
            Self::Text(text) => text == "true",
            Self::Missing => false,
        }
    }
}

/// The verified email in an ID token issued to `client_id`.
pub fn email_from_id_token(
    id_token: &str,
    client_id: &str,
    now: i64,
) -> Result<String, GoogleError> {
    let payload = id_token.split('.').nth(1).ok_or(GoogleError::BadToken)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .map_err(|_| GoogleError::BadToken)?;
    let claims: Claims = serde_json::from_slice(&bytes).map_err(|_| GoogleError::BadToken)?;
    if !ISSUERS.contains(&claims.iss.as_str())
        || claims.aud != client_id
        || claims.exp + CLOCK_SKEW_S < now
    {
        return Err(GoogleError::BadToken);
    }
    let email = claims
        .email
        .filter(|e| !e.is_empty())
        .ok_or(GoogleError::BadToken)?;
    if !claims.email_verified.yes() {
        return Err(GoogleError::EmailUnverified);
    }
    Ok(email)
}

#[derive(Clone)]
pub struct Google {
    config: Arc<GoogleConfig>,
    agent: ureq::Agent,
}

impl Google {
    pub fn new(config: GoogleConfig) -> Self {
        Self {
            config: Arc::new(config),
            agent: agent(),
        }
    }

    pub fn client_id(&self) -> &str {
        &self.config.client_id
    }

    /// Trades an authorization code for the person's verified email.
    pub async fn exchange(
        &self,
        code: &str,
        verifier: &str,
        redirect_uri: &str,
        now: i64,
    ) -> Result<String, GoogleError> {
        let this = self.clone();
        let form = [
            ("grant_type", "authorization_code".to_owned()),
            ("code", code.to_owned()),
            ("code_verifier", verifier.to_owned()),
            ("redirect_uri", redirect_uri.to_owned()),
            ("client_id", self.config.client_id.clone()),
            ("client_secret", self.config.client_secret.clone()),
        ];
        let id_token = tokio::task::spawn_blocking(move || this.post_token(&form))
            .await
            .map_err(|_| GoogleError::Unavailable)??;
        email_from_id_token(&id_token, &self.config.client_id, now)
    }

    fn post_token(&self, form: &[(&str, String)]) -> Result<String, GoogleError> {
        let response = self
            .agent
            .post(&self.config.token_url)
            .send_form(form.iter().map(|(k, v)| (*k, v.as_str())))
            .map_err(|error| {
                tracing::warn!("Google token endpoint unreachable: {error}");
                GoogleError::Unavailable
            })?;
        let status = response.status().as_u16();
        let mut body = response.into_body();
        if (400..500).contains(&status) {
            return Err(GoogleError::Refused);
        }
        if status != 200 {
            tracing::warn!("Google token endpoint answered {status}");
            return Err(GoogleError::Unavailable);
        }
        let tokens: TokenResponse = body.read_json().map_err(|_| GoogleError::Unavailable)?;
        tokens.id_token.ok_or(GoogleError::Unavailable)
    }
}

// ring builds everywhere without cmake/NASM; the same choice as the app's client.
#[allow(deprecated)]
fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .tls_config(tls)
        .user_agent(concat!("ledgera-relay/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn token(claims: serde_json::Value) -> String {
        let b64 = |v: &serde_json::Value| {
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v.to_string())
        };
        format!("{}.{}.sig", b64(&json!({"alg": "RS256"})), b64(&claims))
    }

    #[test]
    fn reads_the_verified_email_of_this_client() {
        let good = json!({
            "iss": "https://accounts.google.com", "aud": "client", "exp": 1000,
            "email": "Me@Gmail.com", "email_verified": true,
        });
        assert_eq!(
            email_from_id_token(&token(good.clone()), "client", 900).unwrap(),
            "Me@Gmail.com"
        );
        let mut old_style = good.clone();
        old_style["email_verified"] = json!("true");
        old_style["iss"] = json!("accounts.google.com");
        assert!(email_from_id_token(&token(old_style), "client", 900).is_ok());

        assert_eq!(
            email_from_id_token(&token(good.clone()), "other", 900),
            Err(GoogleError::BadToken)
        );
        assert_eq!(
            email_from_id_token(&token(good.clone()), "client", 2000),
            Err(GoogleError::BadToken)
        );
        let mut evil = good.clone();
        evil["iss"] = json!("https://evil.example");
        assert_eq!(
            email_from_id_token(&token(evil), "client", 900),
            Err(GoogleError::BadToken)
        );
        let mut unverified = good.clone();
        unverified["email_verified"] = json!(false);
        assert_eq!(
            email_from_id_token(&token(unverified), "client", 900),
            Err(GoogleError::EmailUnverified)
        );
        let mut no_email = good;
        no_email.as_object_mut().unwrap().remove("email");
        assert_eq!(
            email_from_id_token(&token(no_email), "client", 900),
            Err(GoogleError::BadToken)
        );
        assert_eq!(
            email_from_id_token("garbage", "client", 900),
            Err(GoogleError::BadToken)
        );
    }
}
