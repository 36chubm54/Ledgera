//! UniFFI surface of cloud sync (`ledgera_engine_sync::relay`).
//!
//! Cloud sync runs next to local-network sync (`sync_start` first) and uses
//! its group key and device id. The device token from `relay_sign_in` is
//! kept by Kotlin in secure storage and passed to `relay_start`; Rust keeps
//! no secrets on disk.

use ledgera_engine_sync::p2p::crypto;
use ledgera_engine_sync::{ErrorCode as SyncErrorCode, SyncError, relay};

use crate::LedgeraEngine;
use crate::sync_ffi::SyncFailure;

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
    /// Another device erased this ledger from the cloud: turn the cloud off for it.
    pub erased: bool,
    /// No group key yet: pair through the cloud first.
    pub needs_pairing: bool,
    pub syncing: bool,
    /// Unix time (s) of the last successful exchange; 0 = none yet.
    pub last_sync_s: i64,
    pub sent: i64,
    pub received: i64,
    pub pairing_open: bool,
    pub pairing_expires_in_s: i64,
    pub last_error: Option<SyncErrorCode>,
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

/// A ledger as its recovery copy on the server keeps it.
#[derive(uniffi::Record)]
pub struct SavedLedgerDto {
    /// The number of the ledger, empty for one from before profiles.
    pub ledger: String,
    pub group_key: String,
    pub base_currency: Option<String>,
    /// The name of the profile.
    pub name: String,
}

/// Copies with the same `key_id` open with the same recovery key.
#[derive(uniffi::Record)]
pub struct RecoveryKeyIdDto {
    /// The number of the ledger, empty for one from before profiles.
    pub ledger: String,
    pub key_id: String,
}

impl TryFrom<SavedLedgerDto> for relay::SavedLedger {
    type Error = SyncError;

    fn try_from(saved: SavedLedgerDto) -> Result<Self, SyncError> {
        Ok(Self {
            group_key: crypto::b64d(&saved.group_key)?,
            ledger: saved.ledger,
            base: saved.base_currency,
            name: saved.name,
        })
    }
}

fn signed_in(server: &str, device_token: &str) -> Result<relay::RelayClient, SyncFailure> {
    relay::RelayClient::signed_in(server, device_token).map_err(SyncFailure::from)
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
        erased: status.erased,
        needs_pairing: status.needs_pairing,
        syncing: status.syncing,
        last_sync_s: status.last_sync_s,
        sent: count(status.sent),
        received: count(status.received),
        pairing_open: status.pairing_open,
        pairing_expires_in_s: count(status.pairing_expires_in_s),
        last_error: status.last_error.map(|error| error.code),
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
    pub fn relay_request_code(&self, server: String, email: String) -> Result<(), SyncFailure> {
        relay::request_code(&server, &email).map_err(SyncFailure::from)
    }

    /// Signs this device in with the mailed code (local-network sync must be
    /// running: its device id is the one the relay knows).
    pub fn relay_sign_in(
        &self,
        server: String,
        email: String,
        code: String,
    ) -> Result<RelaySignInDto, SyncFailure> {
        relay::sign_in_this_device(&server, &email, code.trim())
            .map(|signed| RelaySignInDto {
                account_id: signed.account_id,
                email: signed.email,
                device_id: signed.device_id,
                device_token: signed.device_token,
            })
            .map_err(SyncFailure::from)
    }

    /// Starts "Sign in with Google": returns the consent page to open in the
    /// system browser. The relay must offer Google (`google_disabled` if not).
    pub fn relay_google_begin(&self, server: String) -> Result<String, SyncFailure> {
        relay::google_begin(&server).map_err(SyncFailure::from)
    }

    /// Waits up to five minutes for the browser to come back from Google,
    /// then signs this device in (local-network sync must be running). The
    /// two texts are what the browser tab shows afterwards.
    pub fn relay_google_finish(
        &self,
        signed_in_text: String,
        failed_text: String,
    ) -> Result<RelaySignInDto, SyncFailure> {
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
            .map_err(SyncFailure::from)
    }

    /// Stops waiting for the browser.
    pub fn relay_google_cancel(&self) {
        relay::google_cancel();
    }

    /// Starts cloud sync with the token from secure storage. `resume`: the
    /// person has just turned it on, so a ledger erased from the cloud returns.
    pub fn relay_start(
        &self,
        server: String,
        device_token: String,
        resume: bool,
    ) -> Result<RelayStatusDto, SyncFailure> {
        relay::start(&server, &device_token, resume)
            .map(status_dto)
            .map_err(SyncFailure::from)
    }

    pub fn relay_stop(&self) {
        relay::stop();
    }

    /// The open profile does not use the cloud: its group is not one of the account.
    pub fn relay_unused(&self) -> Result<(), SyncFailure> {
        relay::unused().map_err(SyncFailure::from)
    }

    /// Erases the open ledger from the cloud for every device and stops cloud
    /// sync of it. The ledgers on the devices stay.
    pub fn relay_erase_ledger(&self) -> Result<(), SyncFailure> {
        relay::erase_ledger().map_err(SyncFailure::from)
    }

    pub fn relay_status(&self) -> Option<RelayStatusDto> {
        relay::status().map(status_dto)
    }

    /// The account of this device, whether or not the open profile uses the cloud.
    pub fn relay_account(
        &self,
        server: String,
        device_token: String,
    ) -> Result<RelayAccountDto, SyncFailure> {
        relay::account(&server, &device_token)
            .map(account_dto)
            .map_err(SyncFailure::from)
    }

    /// Signs this device out of the cloud with every profile; the ledgers and
    /// local-network sync stay.
    pub fn relay_sign_out(&self, server: String, device_token: String) -> Result<(), SyncFailure> {
        relay::sign_out(&server, &device_token).map_err(SyncFailure::from)
    }

    /// Signs another device of the account out; for a revoke in a ledger that
    /// does not use the cloud. The others do it by themselves.
    pub fn relay_sign_out_device(
        &self,
        server: String,
        device_token: String,
        device_id: String,
    ) -> Result<(), SyncFailure> {
        relay::sign_out_device(&server, &device_token, &device_id).map_err(SyncFailure::from)
    }

    /// Deletes the account and everything the relay keeps for it.
    pub fn relay_delete_account(
        &self,
        server: String,
        device_token: String,
    ) -> Result<(), SyncFailure> {
        relay::delete_account(&server, &device_token).map_err(SyncFailure::from)
    }

    pub fn relay_sync_now(&self) -> Result<RelayExchangeDto, SyncFailure> {
        relay::sync_now()
            .map(|done| RelayExchangeDto {
                sent: count(done.sent),
                received: count(done.received),
            })
            .map_err(SyncFailure::from)
    }

    /// The app is in front of the person again: exchange now. The status tells how it went.
    pub fn relay_wake(&self) {
        relay::wake();
    }

    pub fn relay_open_pairing(&self) -> Result<RelayPairingDto, SyncFailure> {
        relay::open_pairing()
            .map(|pairing| RelayPairingDto {
                code: pairing.code,
                expires_in_s: count(pairing.expires_in_s),
            })
            .map_err(SyncFailure::from)
    }

    pub fn relay_close_pairing(&self) -> Result<(), SyncFailure> {
        relay::close_pairing().map_err(SyncFailure::from)
    }

    /// Joins the group of this account's device that shows `code`. With
    /// `replace` the ledger's entries give way to the group's (backup first).
    /// Returns when the group's ledger is here (`sync_loading` tells how far it
    /// is, `sync_cancel_load` stops it). From a device with an earlier build
    /// `received` is 0 and the data arrives by the background pull; so it does
    /// when the load is `unfinished`.
    pub fn relay_join(
        &self,
        code: String,
        replace: bool,
    ) -> Result<crate::sync_ffi::SyncJoinResultDto, SyncFailure> {
        relay::join(code.trim(), replace)
            .map(|joined| crate::sync_ffi::SyncJoinResultDto {
                group_key: joined.group_key,
                peer_device_id: joined.peer_device_id,
                peer_name: joined.peer_name,
                received: count(joined.received),
                peer_fingerprint: String::new(),
                backup_path: joined.backup,
                unfinished: joined.unfinished,
            })
            .map_err(SyncFailure::from)
    }

    /// Keeps the group keys of `ledgers` on the server under `recovery_key`,
    /// in place of earlier copies. Returns how many other ledgers of the
    /// account stay under the key they had.
    pub fn relay_save_recovery_key(
        &self,
        server: String,
        device_token: String,
        recovery_key: String,
        ledgers: Vec<SavedLedgerDto>,
    ) -> Result<i64, SyncFailure> {
        let ledgers = ledgers
            .into_iter()
            .map(relay::SavedLedger::try_from)
            .collect::<Result<Vec<_>, _>>()?;
        let client = signed_in(&server, &device_token)?;
        relay::save_recovery_key(&client, &recovery_key, &ledgers, false)
            .map(|left| i64::try_from(left).unwrap_or(i64::MAX))
            .map_err(SyncFailure::from)
    }

    /// The ledgers of the account `recovery_key` opens; fails when there are none.
    pub fn relay_saved_ledgers(
        &self,
        server: String,
        device_token: String,
        recovery_key: String,
    ) -> Result<Vec<SavedLedgerDto>, SyncFailure> {
        let client = signed_in(&server, &device_token)?;
        let ledgers = relay::saved_ledgers(&client, &recovery_key, false)?;
        Ok(ledgers
            .into_iter()
            .map(|saved| SavedLedgerDto {
                ledger: saved.ledger,
                group_key: crypto::b64e(&saved.group_key),
                base_currency: saved.base,
                name: saved.name,
            })
            .collect())
    }

    /// Under which recovery key each ledger of the account is saved.
    pub fn relay_recovery_key_ids(
        &self,
        server: String,
        device_token: String,
    ) -> Result<Vec<RecoveryKeyIdDto>, SyncFailure> {
        let ids = relay::recovery_key_ids(&signed_in(&server, &device_token)?)?;
        Ok(ids
            .into_iter()
            .map(|(ledger, key_id)| RecoveryKeyIdDto { ledger, key_id })
            .collect())
    }

    /// The recovery key opens nothing on the server any more.
    pub fn relay_delete_recovery_key(
        &self,
        server: String,
        device_token: String,
    ) -> Result<(), SyncFailure> {
        relay::delete_recovery_key(&signed_in(&server, &device_token)?).map_err(SyncFailure::from)
    }

    /// `none`, `saved`, or `stale` (the copy holds an older group key).
    pub fn relay_recovery_state(&self) -> Result<String, SyncFailure> {
        relay::recovery_state()
            .map(|state| state.as_str().to_owned())
            .map_err(SyncFailure::from)
    }

    /// Joins the group of one of `relay_saved_ledgers` instead of pairing. The other devices send the ledger when they next go online.
    pub fn relay_restore(
        &self,
        saved: SavedLedgerDto,
        replace: bool,
    ) -> Result<crate::sync_ffi::SyncJoinResultDto, SyncFailure> {
        relay::restore(&saved.try_into()?, replace)
            .map(|joined| crate::sync_ffi::SyncJoinResultDto {
                group_key: joined.group_key,
                peer_device_id: joined.peer_device_id,
                peer_name: joined.peer_name,
                received: 0,
                peer_fingerprint: String::new(),
                backup_path: joined.backup,
                unfinished: false,
            })
            .map_err(SyncFailure::from)
    }
}
