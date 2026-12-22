use ledgera_relay::{Config, MailConfig, api};
use std::net::SocketAddr;
use std::time::Duration;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    // `ledgera-relay --health`: the container's health check, without curl in the image.
    if std::env::args().nth(1).as_deref() == Some("--health") {
        std::process::exit(if health_check() { 0 } else { 1 });
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
    if let Err(error) = run().await {
        tracing::error!("{error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let config = Config::from_env()?;
    if config.mail == MailConfig::Log {
        tracing::warn!(
            "LEDGERA_RELAY_MAIL=log: login codes go to this log, not to mailboxes (development only)"
        );
    }
    if config.allowed_emails.is_empty() && !config.open_registration {
        tracing::warn!("nobody can sign in: set LEDGERA_RELAY_ALLOWED_EMAILS");
    }
    let bind = config.bind;
    let (state, app) = ledgera_relay::build(config)?;

    // Hourly housekeeping: changes past retention, dead codes, tokens and messages.
    let housekeeping = state.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60 * 60));
        loop {
            tick.tick().await;
            let config = &housekeeping.config;
            if let Err(error) = housekeeping.store.purge_expired(
                api::now(),
                config.retention_days,
                config.message_ttl_s,
            ) {
                tracing::error!("housekeeping: {error:?}");
            }
        }
    });

    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .map_err(|e| format!("bind {bind}: {e}"))?;
    tracing::info!(
        "ledgera-relay {} listening on {bind}",
        env!("CARGO_PKG_VERSION")
    );
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await
    .map_err(|e| e.to_string())
}

/// Asks the running relay for `/v1/health` on its own port.
fn health_check() -> bool {
    use std::io::{Read, Write};
    let Ok(config) = Config::from_env() else {
        return false;
    };
    let address = SocketAddr::from(([127, 0, 0, 1], config.bind.port()));
    let Ok(mut stream) = std::net::TcpStream::connect_timeout(&address, Duration::from_secs(3))
    else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    if stream
        .write_all(b"GET /v1/health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .is_err()
    {
        return false;
    }
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    response.starts_with("HTTP/1.1 200")
}
