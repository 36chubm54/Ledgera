//! Delivery of login codes.

use crate::config::MailConfig;
use lettre::message::header::ContentType;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub enum Mailer {
    Log,
    Memory(Arc<Mutex<Vec<(String, String)>>>),
    Smtp {
        transport: AsyncSmtpTransport<Tokio1Executor>,
        from: String,
    },
}

impl Mailer {
    pub fn from_config(config: &MailConfig) -> Result<Self, String> {
        Ok(match config {
            MailConfig::Log => Self::Log,
            MailConfig::Memory => Self::Memory(Arc::default()),
            MailConfig::Smtp {
                host,
                port,
                username,
                password,
                from,
                starttls,
            } => {
                let builder = if *starttls {
                    AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host)
                } else {
                    AsyncSmtpTransport::<Tokio1Executor>::relay(host)
                }
                .map_err(|e| format!("smtp: {e}"))?
                .port(*port);
                let builder = if username.is_empty() {
                    builder
                } else {
                    builder.credentials(Credentials::new(username.clone(), password.clone()))
                };
                from.parse::<lettre::message::Mailbox>()
                    .map_err(|e| format!("mail from: {e}"))?;
                Self::Smtp {
                    transport: builder.build(),
                    from: from.clone(),
                }
            }
        })
    }

    /// Codes sent so far (the memory mailer of tests).
    pub fn sent(&self) -> Vec<(String, String)> {
        match self {
            Self::Memory(sent) => sent.lock().map(|s| s.clone()).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    pub async fn send_code(&self, email: &str, code: &str, ttl_minutes: i64) -> Result<(), String> {
        match self {
            Self::Log => {
                // Development only: there is no mail server, so the operator reads the code here.
                tracing::warn!("login code for {email}: {code} (LEDGERA_RELAY_MAIL=log)");
                Ok(())
            }
            Self::Memory(sent) => {
                sent.lock()
                    .map_err(|_| "mailbox poisoned".to_owned())?
                    .push((email.to_owned(), code.to_owned()));
                Ok(())
            }
            Self::Smtp { transport, from } => {
                let message = Message::builder()
                    .from(from.parse().map_err(|e| format!("mail from: {e}"))?)
                    .to(email.parse().map_err(|_| "bad recipient".to_owned())?)
                    .subject(format!("Ledgera: {code}"))
                    .header(ContentType::TEXT_PLAIN)
                    .body(code_text(code, ttl_minutes))
                    .map_err(|e| format!("mail: {e}"))?;
                transport
                    .send(message)
                    .await
                    .map(|_| ())
                    .map_err(|e| format!("smtp: {e}"))
            }
        }
    }
}

/// The mail body, in Russian and English: the app's language is not known here.
fn code_text(code: &str, ttl_minutes: i64) -> String {
    format!(
        "Ваш код входа в Ledgera: {code}\n\
         Он действует {ttl_minutes} мин. Если вы не входили в Ledgera, просто удалите это письмо.\n\n\
         Your Ledgera sign-in code: {code}\n\
         It is valid for {ttl_minutes} min. If you did not try to sign in, ignore this mail.\n"
    )
}
