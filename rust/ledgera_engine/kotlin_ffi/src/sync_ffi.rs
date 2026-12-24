//! UniFFI surface of peer-to-peer sync (`ledgera_engine_sync::p2p`).
//!
//! Sync runs as one background service per process for the engine's ledger.
//! The group key never touches SQLite: Kotlin keeps it in secure storage,
//! passes it to `sync_start`, and stores the key returned by pairing.

use ledgera_engine_sync::{p2p, relay};

use crate::{LedgeraEngine, LedgeraEngineError};

#[derive(uniffi::Record)]
pub struct SyncStartRequest {
    pub device_name: String,
    /// 0 = default port (53319), falling back to a free one.
    pub port: i64,
    pub discovery: bool,
    pub group_key: Option<String>,
    /// Exchange on its own after edits and when a peer has news.
    pub auto_sync: bool,
    /// This installation's id from the app's settings: a ledger file copied
    /// from another computer then syncs as a new device. `None` skips the check.
    pub install_id: Option<String>,
}

#[derive(uniffi::Record)]
pub struct SyncStatusDto {
    pub running: bool,
    pub device_id: String,
    pub device_name: String,
    pub port: i64,
    pub paired: bool,
    pub pairing_open: bool,
    pub pairing_expires_in_s: i64,
    pub discovery_active: bool,
    pub last_error: Option<String>,
    pub changes_received: i64,
    /// Short TLS fingerprint of this device (`7F3A-91C2`), to compare by eye.
    pub fingerprint: String,
    pub auto_sync: bool,
    /// An exchange with a peer is running right now.
    pub syncing: bool,
    /// Unix time (s) of the last successful exchange; 0 = none yet.
    pub last_sync_s: i64,
    /// Received changes not applied yet.
    pub pending_changes: i64,
    /// Of those, held back because the sending device's clock is a day ahead.
    pub pending_clock_ahead: i64,
}

#[derive(uniffi::Record)]
pub struct SyncPairingDto {
    pub code: String,
    pub expires_in_s: i64,
    pub group_key: String,
    /// Short TLS fingerprint of this device (`7F3A-91C2`), shown next to the code.
    pub fingerprint: String,
}

#[derive(uniffi::Record)]
pub struct SyncJoinResultDto {
    pub group_key: String,
    pub peer_device_id: String,
    pub peer_name: String,
    pub received: i64,
    /// Short TLS fingerprint of the peer; must match the one it showed. Empty for an older build.
    pub peer_fingerprint: String,
    /// Backup of the entries the group's data replaced (`sync_join_replacing`).
    pub backup_path: Option<String>,
}

#[derive(uniffi::Record)]
pub struct SyncNearbyDeviceDto {
    pub device_id: String,
    pub name: String,
    pub address: String,
    pub same_group: bool,
    pub pairing_open: bool,
}

/// Changes of one table in an exchange (`records`, `wallets`, ...).
#[derive(uniffi::Record)]
pub struct SyncTableCountDto {
    pub table_name: String,
    pub count: i64,
}

#[derive(uniffi::Record)]
pub struct SyncPeerDto {
    pub device_id: String,
    pub name: String,
    pub address: String,
    pub last_sync_at: Option<String>,
    pub online: bool,
    /// `direct`, `inbound` (only the peer can connect: a guest behind NAT) or `offline`.
    pub reach: String,
    /// Changes of this ledger the peer does not have yet; `None` while unknown.
    pub pending: Option<i64>,
    pub last_exchange_at: Option<String>,
    pub last_received: i64,
    pub last_sent: i64,
    pub last_received_by_table: Vec<SyncTableCountDto>,
    pub last_sent_by_table: Vec<SyncTableCountDto>,
}

#[derive(uniffi::Record)]
pub struct SyncPeerResultDto {
    pub device_id: String,
    pub name: String,
    pub received: i64,
    pub sent: i64,
    pub received_by_table: Vec<SyncTableCountDto>,
    pub sent_by_table: Vec<SyncTableCountDto>,
    pub error: Option<String>,
    /// The peer cannot be reached from here but connects by itself: not an error.
    pub waits_for_peer: bool,
}

/// Outcome of "Restore all mine".
#[derive(uniffi::Record)]
pub struct SyncRestoreAllDto {
    pub restored: i64,
    /// Referring to entries deleted since: they stay in the list.
    pub failed: i64,
}

/// An edit of this device that a later version from a peer replaced.
#[derive(uniffi::Record)]
pub struct SyncConflictDto {
    pub id: i64,
    pub table_name: String,
    pub uuid: String,
    pub lost_hlc: String,
    pub won_hlc: String,
    pub recorded_at: String,
    /// Device id and name (empty when unknown) of the replacing version's author.
    pub won_by: String,
    pub won_by_name: String,
    pub lost_label: String,
    /// `None` when the entry was deleted.
    pub won_label: Option<String>,
}

fn count(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn table_counts(counts: p2p::TableCounts) -> Vec<SyncTableCountDto> {
    counts
        .into_iter()
        .map(|(table_name, count)| SyncTableCountDto {
            table_name,
            count: i64::from(count),
        })
        .collect()
}

fn join_result_dto(result: p2p::JoinResult) -> SyncJoinResultDto {
    SyncJoinResultDto {
        group_key: result.group_key,
        peer_device_id: result.peer_device_id,
        peer_name: result.peer_name,
        received: count(result.received),
        peer_fingerprint: result.peer_fingerprint,
        backup_path: result.backup,
    }
}

fn peer_result_dto(result: p2p::PeerSyncResult) -> SyncPeerResultDto {
    SyncPeerResultDto {
        device_id: result.device_id,
        name: result.name,
        received: count(result.received),
        sent: count(result.sent),
        received_by_table: table_counts(result.received_by_table),
        sent_by_table: table_counts(result.sent_by_table),
        error: result.error.as_deref().map(p2p::coded),
        waits_for_peer: result.waits_for_peer,
    }
}

fn status_dto(status: p2p::P2pStatus) -> SyncStatusDto {
    SyncStatusDto {
        running: status.running,
        device_id: status.device_id,
        device_name: status.device_name,
        port: i64::from(status.port),
        paired: status.paired,
        pairing_open: status.pairing_open,
        pairing_expires_in_s: count(status.pairing_expires_in_s),
        discovery_active: status.discovery_active,
        last_error: status.last_error.as_deref().map(p2p::coded),
        changes_received: count(status.changes_received),
        fingerprint: p2p::tls::short_fingerprint(&status.cert_fingerprint),
        auto_sync: status.auto_sync,
        syncing: status.syncing,
        last_sync_s: status.last_sync_s,
        pending_changes: count(status.pending_changes),
        pending_clock_ahead: count(status.pending_clock_ahead),
    }
}

#[uniffi::export]
impl LedgeraEngine {
    pub fn sync_start(
        &self,
        request: SyncStartRequest,
    ) -> Result<SyncStatusDto, LedgeraEngineError> {
        let name = request.device_name.trim();
        if name.is_empty() {
            return Err(crate::validation_error("Device name is required"));
        }
        let port = match request.port {
            0 => p2p::transport::DEFAULT_PORT,
            value => {
                u16::try_from(value).map_err(|_| crate::validation_error("Invalid sync port"))?
            }
        };
        p2p::start(p2p::P2pConfig {
            port,
            discovery: request.discovery,
            group_key: request.group_key,
            auto_sync: request.auto_sync,
            install_id: request.install_id,
            ..p2p::P2pConfig::new(&self.db_path, name)
        })
        .map(status_dto)
        .map_err(sync_error)
    }

    /// Turn automatic exchanges on or off without restarting sync.
    pub fn sync_set_auto(&self, enabled: bool) -> Result<(), LedgeraEngineError> {
        p2p::set_auto_sync(enabled).map_err(sync_error)
    }

    pub fn sync_stop(&self) {
        p2p::stop();
    }

    pub fn sync_status(&self) -> Option<SyncStatusDto> {
        p2p::status().map(status_dto)
    }

    pub fn sync_open_pairing(&self) -> Result<SyncPairingDto, LedgeraEngineError> {
        p2p::open_pairing()
            .map(|pairing| SyncPairingDto {
                code: pairing.code,
                expires_in_s: count(pairing.expires_in_s),
                group_key: pairing.group_key,
                fingerprint: pairing.fingerprint,
            })
            .map_err(sync_error)
    }

    pub fn sync_close_pairing(&self) -> Result<(), LedgeraEngineError> {
        p2p::close_pairing().map_err(sync_error)
    }

    pub fn sync_join(
        &self,
        address: String,
        code: String,
    ) -> Result<SyncJoinResultDto, LedgeraEngineError> {
        // An empty code connects to an already paired device at this address.
        if address.trim().is_empty() {
            return Err(sync_error("device address is required".to_owned()));
        }
        p2p::join(address.trim(), &code)
            .map(join_result_dto)
            .map_err(sync_error)
    }

    /// Joins the group of the device showing `code`, replacing this ledger's
    /// entries with the group's; a backup of them is saved first.
    pub fn sync_join_replacing(
        &self,
        address: String,
        code: String,
    ) -> Result<SyncJoinResultDto, LedgeraEngineError> {
        if address.trim().is_empty() {
            return Err(sync_error("device address is required".to_owned()));
        }
        p2p::join_replacing(address.trim(), &code)
            .map(join_result_dto)
            .map_err(sync_error)
    }

    /// Whether this ledger holds entries a person made: joining a group then
    /// asks whether to merge them with the group's or replace them.
    pub fn sync_ledger_has_entries(&self) -> Result<bool, LedgeraEngineError> {
        p2p::ledger_has_entries(&self.db_path).map_err(sync_error)
    }

    pub fn sync_now(&self) -> Result<Vec<SyncPeerResultDto>, LedgeraEngineError> {
        p2p::sync_all()
            .map(|results| results.into_iter().map(peer_result_dto).collect())
            .map_err(sync_error)
    }

    /// Exchange changes with one paired device now: receive its changes, then send ours.
    pub fn sync_with_peer(
        &self,
        device_id: String,
    ) -> Result<SyncPeerResultDto, LedgeraEngineError> {
        p2p::sync_peer(&device_id)
            .map(peer_result_dto)
            .map_err(sync_error)
    }

    pub fn sync_nearby_devices(&self) -> Result<Vec<SyncNearbyDeviceDto>, LedgeraEngineError> {
        p2p::nearby()
            .map(|devices| {
                devices
                    .into_iter()
                    .map(|device| SyncNearbyDeviceDto {
                        device_id: device.device_id,
                        name: device.name,
                        address: device.address,
                        same_group: device.same_group,
                        pairing_open: device.pairing_open,
                    })
                    .collect()
            })
            .map_err(sync_error)
    }

    pub fn sync_peers(&self) -> Result<Vec<SyncPeerDto>, LedgeraEngineError> {
        p2p::peers()
            .map(|peers| {
                peers
                    .into_iter()
                    .map(|peer| SyncPeerDto {
                        device_id: peer.device_id,
                        name: peer.name,
                        address: peer.address,
                        last_sync_at: peer.last_sync_at,
                        online: peer.online,
                        reach: peer.reach.as_str().to_owned(),
                        pending: peer.pending,
                        last_exchange_at: peer.last_exchange_at,
                        last_received: peer.last_received,
                        last_sent: peer.last_sent,
                        last_received_by_table: table_counts(peer.last_received_by_table),
                        last_sent_by_table: table_counts(peer.last_sent_by_table),
                    })
                    .collect()
            })
            .map_err(sync_error)
    }

    /// Starts a sync group of this device's own though the cloud account has
    /// other devices, and returns its key (base64) for secure storage.
    /// Without this choice `sync_open_pairing` answers `group_exists`.
    pub fn sync_start_group(&self) -> Result<String, LedgeraEngineError> {
        p2p::start_group().map_err(sync_error)
    }

    /// Leaves the sync group and the cloud account. The ledger stays, and
    /// nothing changes for the other devices. Kotlin then deletes the stored
    /// group key and device token.
    pub fn sync_leave_group(&self) -> Result<(), LedgeraEngineError> {
        // Without a connection the relay keeps listing this device until
        // another one revokes it; leaving does not wait for that.
        let _ = relay::sign_out();
        p2p::leave_group(&self.db_path).map_err(sync_error)
    }

    /// Revokes a device of the group: it is forgotten and signed out of the
    /// cloud, and this one moves to a new group key, which is returned
    /// (base64) for secure storage; `None` when this device is in no group.
    pub fn sync_revoke_device(
        &self,
        device_id: String,
    ) -> Result<Option<String>, LedgeraEngineError> {
        p2p::revoke_device(&device_id).map_err(sync_error)
    }

    pub fn sync_conflicts(&self) -> Result<Vec<SyncConflictDto>, LedgeraEngineError> {
        let rows = p2p::conflicts(&self.db_path).map_err(sync_error)?;
        let names = p2p::peer_names(&self.db_path).unwrap_or_default();
        Ok(rows
            .into_iter()
            .map(|row| SyncConflictDto {
                id: row.id,
                won_by_name: names.get(&row.won_by).cloned().unwrap_or_default(),
                won_by: row.won_by,
                table_name: row.table_name,
                uuid: row.uuid,
                lost_hlc: row.lost_hlc,
                won_hlc: row.won_hlc,
                recorded_at: row.recorded_at,
                lost_label: row.lost_label,
                won_label: row.won_label,
            })
            .collect())
    }

    /// Put back this device's replaced edit as a new edit; it reaches the
    /// other devices with the next exchange.
    pub fn sync_restore_conflict(&self, id: i64) -> Result<(), LedgeraEngineError> {
        p2p::restore_conflict(&self.db_path, id).map_err(sync_error)
    }

    /// Keep the version in the ledger: drop a replaced edit from the list.
    pub fn sync_dismiss_conflict(&self, id: i64) -> Result<(), LedgeraEngineError> {
        p2p::dismiss_conflict(&self.db_path, id).map_err(sync_error)
    }

    /// Replaced edits still listed; `sync_conflicts` returns the newest 100.
    pub fn sync_conflict_count(&self) -> Result<i64, LedgeraEngineError> {
        p2p::conflict_count(&self.db_path).map_err(sync_error)
    }

    /// "Keep all as is": every replaced edit leaves the list. Returns how many.
    pub fn sync_dismiss_all_conflicts(&self) -> Result<i64, LedgeraEngineError> {
        p2p::dismiss_all_conflicts(&self.db_path)
            .map(|count| i64::try_from(count).unwrap_or(i64::MAX))
            .map_err(sync_error)
    }

    /// "Restore all mine": the newest replaced version of every entry comes
    /// back as a new edit. Those referring to entries deleted since stay listed.
    pub fn sync_restore_all_conflicts(&self) -> Result<SyncRestoreAllDto, LedgeraEngineError> {
        p2p::restore_all_conflicts(&self.db_path)
            .map(|(restored, failed)| SyncRestoreAllDto {
                restored: i64::try_from(restored).unwrap_or(i64::MAX),
                failed: i64::try_from(failed).unwrap_or(i64::MAX),
            })
            .map_err(sync_error)
    }
}

/// Problems the user can fix (wrong code, closed pairing window, clocks, sync off)
/// reach Kotlin as `Validation`; everything else stays a `Storage` failure.
/// The message ends with its code (` [sync:wrong_code]`, see
/// [`p2p::error_code`]): the app shows its own words for the code.
fn sync_error(message: String) -> LedgeraEngineError {
    const USER_FIXABLE: [&str; 13] = [
        "group_exists",
        "address_required",
        "wrong_code",
        "needs_code",
        "self_address",
        "pairing_closed",
        "not_paired",
        "stopped",
        "clock_skew",
        "base_currency",
        "restore_deleted",
        "restore_expired",
        "unreachable",
    ];
    let code = p2p::error_code(&message);
    let message = p2p::coded(&message);
    if USER_FIXABLE.contains(&code) {
        LedgeraEngineError::Validation { message }
    } else {
        LedgeraEngineError::Storage { message }
    }
}

#[cfg(test)]
mod sync_error_tests {
    use super::*;

    #[test]
    fn user_fixable_sync_errors_are_validation_errors() {
        assert!(matches!(
            sync_error("POST /v1/pair -> 403: wrong code".to_owned()),
            LedgeraEngineError::Validation { .. }
        ));
        assert!(matches!(
            sync_error("database disk image is malformed".to_owned()),
            LedgeraEngineError::Storage { .. }
        ));
    }

    #[test]
    fn sync_errors_carry_a_code_whatever_the_system_said() {
        let message = |error: LedgeraEngineError| error.to_string();
        assert!(
            message(sync_error("POST /v1/pair -> 403: wrong code".to_owned()))
                .ends_with("[sync:wrong_code]")
        );
        // A Windows timeout in the user's language, wrapped by the transport.
        assert!(
            message(sync_error(
                "192.168.1.5:53319 is unreachable: the connection timed out".to_owned()
            ))
            .ends_with("[sync:unreachable]")
        );
        assert!(
            message(sync_error(
                "10.0.0.2:53319: no secure connection: received corrupt message".to_owned()
            ))
            .ends_with("[sync:insecure]")
        );
        assert!(
            message(sync_error(
                "the devices use different base currencies".to_owned()
            ))
            .ends_with("[sync:base_currency]")
        );
    }
}
