//! Ledgera relay: a blind store-and-forward server for sync between devices
//! that are not on the same network.
//!
//! It knows accounts (email sign-in with one-time codes), their devices and a
//! feed of end-to-end encrypted changes. The group key never reaches it: entity
//! ids are HMACs and payloads are sealed by the devices, exactly as they travel
//! over the local network. See `docs/sync-relay.md`.

pub mod api;
pub mod config;
pub mod google;
pub mod limits;
pub mod mail;
pub mod store;

pub use api::{AppState, router};
pub use config::{Config, MailConfig};
pub use google::GoogleConfig;

/// Builds the app from a config: opens the database and the mailer.
pub fn build(config: Config) -> Result<(AppState, axum::Router), String> {
    let store = store::Store::open(&config.db_path)
        .map_err(|e| format!("database {}: {e:?}", config.db_path))?;
    let mailer = mail::Mailer::from_config(&config.mail)?;
    let state = AppState::new(config, store, mailer);
    let app = router(state.clone());
    Ok((state, app))
}
