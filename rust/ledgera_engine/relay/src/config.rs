//! Relay settings, read from `LEDGERA_RELAY_*` environment variables.

use crate::google::{self, GoogleConfig};
use std::net::SocketAddr;

/// How login codes reach people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailConfig {
    /// Development: the code is printed to the server log instead of being mailed.
    Log,
    /// Codes are kept in memory for tests to read.
    Memory,
    Smtp {
        host: String,
        port: u16,
        username: String,
        password: String,
        from: String,
        /// `true`: STARTTLS on a plain port (587); `false`: TLS from the start (465).
        starttls: bool,
    },
}

#[derive(Debug, Clone)]
pub struct Config {
    pub bind: SocketAddr,
    /// SQLite file; `:memory:` for tests.
    pub db_path: String,
    /// Emails that may sign in (lowercase). Empty with `open_registration` off lets nobody in.
    pub allowed_emails: Vec<String>,
    /// Anyone may create an account (a public server). Off for a private one.
    pub open_registration: bool,
    pub mail: MailConfig,
    /// Take the client address from `X-Forwarded-For` (set when behind a reverse proxy).
    pub trust_forwarded_for: bool,
    pub quota_bytes: i64,
    pub max_devices: i64,
    /// Changes not yet confirmed by every device are dropped after this many days.
    pub retention_days: i64,
    pub code_ttl_s: i64,
    pub code_attempts: i64,
    pub code_resend_s: i64,
    pub access_ttl_s: i64,
    /// Device-to-device messages (pairing through the relay) live this long.
    pub message_ttl_s: i64,
    /// "Sign in with Google": off unless an OAuth client is configured.
    pub google: Option<GoogleConfig>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bind: SocketAddr::from(([0, 0, 0, 0], 8787)),
            db_path: "relay.db".to_owned(),
            allowed_emails: Vec::new(),
            open_registration: false,
            mail: MailConfig::Log,
            trust_forwarded_for: false,
            quota_bytes: 100 * 1024 * 1024,
            max_devices: 5,
            retention_days: 90,
            code_ttl_s: 10 * 60,
            code_attempts: 5,
            code_resend_s: 60,
            access_ttl_s: 60 * 60,
            message_ttl_s: 10 * 60,
            google: None,
        }
    }
}

impl Config {
    /// Reads the environment; unset variables keep the defaults above.
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let mut config = Self::default();
        let var = |name: &str| {
            get(name)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        if let Some(bind) = var("LEDGERA_RELAY_BIND") {
            config.bind = bind
                .parse()
                .map_err(|_| format!("LEDGERA_RELAY_BIND: not an address: {bind}"))?;
        }
        if let Some(path) = var("LEDGERA_RELAY_DB") {
            config.db_path = path;
        }
        if let Some(list) = var("LEDGERA_RELAY_ALLOWED_EMAILS") {
            config.allowed_emails = list
                .split([',', ';', ' '])
                .map(normalize_email)
                .filter(|e| !e.is_empty())
                .collect();
        }
        config.open_registration = flag(var("LEDGERA_RELAY_OPEN_REGISTRATION"))?;
        config.trust_forwarded_for = flag(var("LEDGERA_RELAY_TRUST_FORWARDED_FOR"))?;
        let number = |name: &str, default: i64| -> Result<i64, String> {
            match var(name) {
                None => Ok(default),
                Some(v) => v
                    .parse::<i64>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| format!("{name}: expected a positive number, got {v}")),
            }
        };
        config.quota_bytes = number("LEDGERA_RELAY_QUOTA_MB", 100)? * 1024 * 1024;
        config.max_devices = number("LEDGERA_RELAY_MAX_DEVICES", config.max_devices)?;
        config.retention_days = number("LEDGERA_RELAY_RETENTION_DAYS", config.retention_days)?;
        config.mail = match var("LEDGERA_RELAY_MAIL").as_deref().unwrap_or("log") {
            "log" => MailConfig::Log,
            "smtp" => {
                let required = |name: &str| {
                    var(name).ok_or_else(|| format!("{name} is required for smtp mail"))
                };
                MailConfig::Smtp {
                    host: required("LEDGERA_RELAY_SMTP_HOST")?,
                    port: number("LEDGERA_RELAY_SMTP_PORT", 587)?
                        .try_into()
                        .map_err(|_| "LEDGERA_RELAY_SMTP_PORT: out of range".to_owned())?,
                    username: var("LEDGERA_RELAY_SMTP_USER").unwrap_or_default(),
                    password: var("LEDGERA_RELAY_SMTP_PASSWORD").unwrap_or_default(),
                    from: required("LEDGERA_RELAY_MAIL_FROM")?,
                    starttls: var("LEDGERA_RELAY_SMTP_TLS").as_deref() != Some("implicit"),
                }
            }
            other => {
                return Err(format!(
                    "LEDGERA_RELAY_MAIL: expected log or smtp, got {other}"
                ));
            }
        };
        config.google = match (
            var("LEDGERA_RELAY_GOOGLE_CLIENT_ID"),
            var("LEDGERA_RELAY_GOOGLE_CLIENT_SECRET"),
        ) {
            (None, None) => None,
            (Some(client_id), Some(client_secret)) => Some(GoogleConfig {
                client_id,
                client_secret,
                token_url: var("LEDGERA_RELAY_GOOGLE_TOKEN_URL")
                    .unwrap_or_else(|| google::TOKEN_URL.to_owned()),
            }),
            _ => {
                return Err(
                    "LEDGERA_RELAY_GOOGLE_CLIENT_ID and LEDGERA_RELAY_GOOGLE_CLIENT_SECRET go together"
                        .to_owned(),
                );
            }
        };
        Ok(config)
    }

    pub fn email_allowed(&self, email: &str) -> bool {
        self.open_registration || self.allowed_emails.iter().any(|e| e == email)
    }
}

fn flag(value: Option<String>) -> Result<bool, String> {
    match value.as_deref() {
        None | Some("0" | "false" | "no" | "off") => Ok(false),
        Some("1" | "true" | "yes" | "on") => Ok(true),
        Some(other) => Err(format!("expected true or false, got {other}")),
    }
}

/// Lowercase and trimmed, so `Me@Mail.com ` and `me@mail.com` are one account.
pub fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_environment() {
        let env = [
            ("LEDGERA_RELAY_BIND", "127.0.0.1:9000"),
            (
                "LEDGERA_RELAY_ALLOWED_EMAILS",
                "Me@Example.com, wife@example.com",
            ),
            ("LEDGERA_RELAY_QUOTA_MB", "5"),
            ("LEDGERA_RELAY_MAIL", "smtp"),
            ("LEDGERA_RELAY_SMTP_HOST", "smtp.example.com"),
            ("LEDGERA_RELAY_MAIL_FROM", "Ledgera <no-reply@example.com>"),
        ];
        let config = Config::from_lookup(|name| {
            env.iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| (*v).to_owned())
        })
        .unwrap();
        assert_eq!(config.bind.port(), 9000);
        assert_eq!(
            config.allowed_emails,
            ["me@example.com", "wife@example.com"]
        );
        assert!(config.email_allowed("me@example.com"));
        assert!(!config.email_allowed("someone@example.com"));
        assert_eq!(config.quota_bytes, 5 * 1024 * 1024);
        assert!(matches!(
            config.mail,
            MailConfig::Smtp {
                port: 587,
                starttls: true,
                ..
            }
        ));
        assert_eq!(config.google, None);
    }

    #[test]
    fn google_sign_in_needs_the_client_id_and_secret() {
        let google = |pairs: &'static [(&'static str, &'static str)]| {
            Config::from_lookup(move |name| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| (*v).to_owned())
            })
        };
        let config = google(&[
            (
                "LEDGERA_RELAY_GOOGLE_CLIENT_ID",
                "id.apps.googleusercontent.com",
            ),
            ("LEDGERA_RELAY_GOOGLE_CLIENT_SECRET", "secret"),
        ])
        .unwrap()
        .google
        .unwrap();
        assert_eq!(config.client_id, "id.apps.googleusercontent.com");
        assert_eq!(config.token_url, google::TOKEN_URL);
        assert!(google(&[("LEDGERA_RELAY_GOOGLE_CLIENT_ID", "id")]).is_err());
    }

    #[test]
    fn rejects_bad_values() {
        assert!(
            Config::from_lookup(|n| (n == "LEDGERA_RELAY_MAIL").then(|| "fax".to_owned())).is_err()
        );
        assert!(
            Config::from_lookup(|n| (n == "LEDGERA_RELAY_MAX_DEVICES").then(|| "0".to_owned()))
                .is_err()
        );
    }
}
