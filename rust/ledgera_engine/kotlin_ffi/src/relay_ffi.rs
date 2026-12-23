//! UniFFI surface of cloud sync (`ledgera_engine_sync::relay`).
//!
//! Cloud sync runs next to local-network sync (`sync_start` first) and uses
//! its group key and device id. The device token from `relay_sign_in` is
//! kept by Kotlin in secure storage and passed to `relay_start`; Rust keeps
//! no secrets on disk.

use ledgera_engine_sync::relay;

use crate::{LedgeraEngine, LedgeraEngineError};

#[derive(uniffi::Record)]
pub struct RelaySignInDto {
    pub account_id: String,
    pub email: String,
    pub device_id: String,
    /// Long-lived token of this device: secure storage only.
    pub device_token: String,
}

#[derive(uniffi::Record)]
pub struct RelayDeviceDto {
    pub id: String,
    pub name: String,
    pub created_at_s: i64,
    pub last_seen_s: i64,
    /// This device.
    pub current: bool,
}

#[derive(uniffi::Record)]
pub struct RelayAccountDto {
    pub account_id: String,
    pub email: String,
    pub devices: Vec<RelayDeviceDto>,
    pub max_devices: i64,
    pub used_bytes: i64,
    pub quota_bytes: i64,
    pub has_key_backup: bool,
}

#[derive(uniffi::Record)]
pub struct RelayStatusDto {
    pub running: bool,
    pub server: String,
    pub email: String,
    pub online: bool,
    /// The relay no longer knows this device: forget its token, show sign-in.
    pub signed_out: bool,
    /// No group key yet: pair through the cloud first.
    pub needs_pairing: bool,
    pub syncing: bool,
    /// Unix time (s) of the last successful exchange; 0 = none yet.
    pub last_sync_s: i64,
    pub sent: i64,
    pub received: i64,
    pub pairing_open: bool,
    pub pairing_expires_in_s: i64,
    /// Ends with ` [relay:<code>]`.
    pub last_error: Option<String>,
}

#[derive(uniffi::Record)]
pub struct RelayPairingDto {
    pub code: String,
    pub expires_in_s: i64,
}

#[derive(uniffi::Record)]
pub struct RelayExchangeDto {
    pub sent: i64,
    pub received: i64,
}

fn count(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn status_dto(status: relay::RelayStatus) -> RelayStatusDto {
    RelayStatusDto {
        running: status.running,
        server: status.server,
        email: status.email,
        online: status.online,
        signed_out: status.signed_out,
        needs_pairing: status.needs_pairing,
        syncing: status.syncing,
        last_sync_s: status.last_sync_s,
        sent: count(status.sent),
        received: count(status.received),
        pairing_open: status.pairing_open,
        pairing_expires_in_s: count(status.pairing_expires_in_s),
        last_error: status.last_error.as_deref().map(relay::coded),
    }
}

fn account_dto(account: relay::Account) -> RelayAccountDto {
    RelayAccountDto {
        account_id: account.account_id,
        email: account.email,
        devices: account
            .devices
            .into_iter()
            .map(|device| RelayDeviceDto {
                id: device.id,
                name: device.name,
                created_at_s: device.created_at,
                last_seen_s: device.last_seen,
                current: device.current,
            })
            .collect(),
        max_devices: account.max_devices,
        used_bytes: account.used_bytes,
        quota_bytes: account.quota_bytes,
        has_key_backup: account.has_key_backup,
    }
}

#[uniffi::export]
impl LedgeraEngine {
    /// Mails a six-digit sign-in code to `email`.
    pub fn relay_request_code(
        &self,
        server: String,
        email: String,
    ) -> Result<(), LedgeraEngineError> {
        relay::request_code(&server, &email).map_err(relay_error)
    }

    /// Signs this device in with the mailed code (local-network sync must be
    /// running: its device id is the one the relay knows).
    pub fn relay_sign_in(
        &self,
        server: String,
        email: String,
        code: String,
    ) -> Result<RelaySignInDto, LedgeraEngineError> {
        relay::sign_in_this_device(&server, &email, code.trim())
            .map(|signed| RelaySignInDto {
                account_id: signed.account_id,
                email: signed.email,
                device_id: signed.device_id,
                device_token: signed.device_token,
            })
            .map_err(relay_error)
    }

    /// Starts "Sign in with Google": returns the consent page to open in the
    /// system browser. The relay must offer Google (`google_disabled` if not).
    pub fn relay_google_begin(&self, server: String) -> Result<String, LedgeraEngineError> {
        relay::google_begin(&server).map_err(relay_error)
    }

    /// Waits up to five minutes for the browser to come back from Google,
    /// then signs this device in (local-network sync must be running). The
    /// two texts are what the browser tab shows afterwards.
    pub fn relay_google_finish(
        &self,
        signed_in_text: String,
        failed_text: String,
    ) -> Result<RelaySignInDto, LedgeraEngineError> {
        let page = relay::google::ReturnPage {
            signed_in: signed_in_text,
            failed: failed_text,
        };
        relay::google_finish(&page)
            .map(|signed| RelaySignInDto {
                account_id: signed.account_id,
                email: signed.email,
                device_id: signed.device_id,
                device_token: signed.device_token,
            })
            .map_err(relay_error)
    }

    /// Stops waiting for the browser.
    pub fn relay_google_cancel(&self) {
        relay::google_cancel();
    }

    /// Starts cloud sync with the token from secure storage.
    pub fn relay_start(
        &self,
        server: String,
        device_token: String,
    ) -> Result<RelayStatusDto, LedgeraEngineError> {
        relay::start(&server, &device_token)
            .map(status_dto)
            .map_err(relay_error)
    }

    pub fn relay_stop(&self) {
        relay::stop();
    }

    pub fn relay_status(&self) -> Option<RelayStatusDto> {
        relay::status().map(status_dto)
    }

    pub fn relay_account(&self) -> Result<RelayAccountDto, LedgeraEngineError> {
        relay::account().map(account_dto).map_err(relay_error)
    }

    pub fn relay_revoke_device(&self, device_id: String) -> Result<(), LedgeraEngineError> {
        relay::revoke_device(&device_id).map_err(relay_error)
    }

    /// Signs this device out of the cloud; the ledger and local-network sync stay.
    pub fn relay_sign_out(&self) -> Result<(), LedgeraEngineError> {
        relay::sign_out().map_err(relay_error)
    }

    /// Deletes the account and everything the relay keeps for it.
    pub fn relay_delete_account(&self) -> Result<(), LedgeraEngineError> {
        relay::delete_account().map_err(relay_error)
    }

    pub fn relay_sync_now(&self) -> Result<RelayExchangeDto, LedgeraEngineError> {
        relay::sync_now()
            .map(|done| RelayExchangeDto {
                sent: count(done.sent),
                received: count(done.received),
            })
            .map_err(relay_error)
    }

    pub fn relay_open_pairing(&self) -> Result<RelayPairingDto, LedgeraEngineError> {
        relay::open_pairing()
            .map(|pairing| RelayPairingDto {
                code: pairing.code,
                expires_in_s: count(pairing.expires_in_s),
            })
            .map_err(relay_error)
    }

    pub fn relay_close_pairing(&self) -> Result<(), LedgeraEngineError> {
        relay::close_pairing().map_err(relay_error)
    }

    /// Joins the group of this account's device that shows `code`. With
    /// `replace` the ledger's entries give way to the group's (backup first).
    /// `received` stays 0: the data arrives by the background pull.
    pub fn relay_join(
        &self,
        code: String,
        replace: bool,
    ) -> Result<crate::sync_ffi::SyncJoinResultDto, LedgeraEngineError> {
        relay::join(code.trim(), replace)
            .map(|joined| crate::sync_ffi::SyncJoinResultDto {
                group_key: joined.group_key,
                peer_device_id: joined.peer_device_id,
                peer_name: joined.peer_name,
                received: 0,
                peer_fingerprint: String::new(),
                backup_path: joined.backup,
            })
            .map_err(relay_error)
    }

    /// Makes a new recovery key and keeps the group key wrapped with it on the
    /// server (replacing an earlier copy). Shown to the user once, kept nowhere.
    pub fn relay_create_recovery_key(&self) -> Result<String, LedgeraEngineError> {
        relay::create_recovery_key().map_err(relay_error)
    }

    pub fn relay_delete_recovery_key(&self) -> Result<(), LedgeraEngineError> {
        relay::delete_recovery_key().map_err(relay_error)
    }

    /// `none`, `saved`, or `stale` (the copy holds an older group key).
    pub fn relay_recovery_state(&self) -> Result<String, LedgeraEngineError> {
        relay::recovery_state()
            .map(|state| state.as_str().to_owned())
            .map_err(relay_error)
    }

    /// Joins the account's group with the recovery key instead of a pairing
    /// code. The other devices send the ledger when they next go online.
    pub fn relay_restore(
        &self,
        recovery_key: String,
        replace: bool,
    ) -> Result<crate::sync_ffi::SyncJoinResultDto, LedgeraEngineError> {
        relay::restore(&recovery_key, replace)
            .map(|joined| crate::sync_ffi::SyncJoinResultDto {
                group_key: joined.group_key,
                peer_device_id: joined.peer_device_id,
                peer_name: joined.peer_name,
                received: 0,
                peer_fingerprint: String::new(),
                backup_path: joined.backup,
            })
            .map_err(relay_error)
    }
}

/// Problems the user can fix reach Kotlin as `Validation`, the rest as
/// `Storage`; the message ends with ` [relay:<code>]` for the app's words.
fn relay_error(message: String) -> LedgeraEngineError {
    const USER_FIXABLE: [&str; 28] = [
        "signed_out",
        "recovery_wrong",
        "recovery_invalid",
        "recovery_missing",
        "email_not_allowed",
        "email_invalid",
        "google_disabled",
        "google_cancelled",
        "google_timeout",
        "google_refused",
        "google_email_unverified",
        "google_unavailable",
        "code_invalid",
        "code_expired",
        "code_attempts",
        "rate_limited",
        "device_limit",
        "quota",
        "server_address",
        "unreachable",
        "wrong_code",
        "no_answer",
        "pairing_closed",
        "not_paired",
        "stopped",
        "base_currency",
        "other_group",
        "stale_device",
    ];
    let code = relay::error_code(&message);
    let message = relay::coded(&message);
    if USER_FIXABLE.contains(&code) {
        LedgeraEngineError::Validation { message }
    } else {
        LedgeraEngineError::Storage { message }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_errors_the_user_can_fix_are_validation_errors() {
        let error = relay_error("the cloud server refused: email_not_allowed".to_owned());
        assert!(matches!(error, LedgeraEngineError::Validation { .. }));
        assert!(error.to_string().ends_with("[relay:email_not_allowed]"));
        assert!(matches!(
            relay_error("the cloud server refused: http 500".to_owned()),
            LedgeraEngineError::Storage { .. }
        ));
    }
}
