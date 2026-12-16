//! UniFFI surface of peer-to-peer sync (`ledgera_engine_sync::p2p`).
//!
//! Sync runs as one background service per process for the engine's ledger.
//! The group key never touches SQLite: Kotlin keeps it in secure storage,
//! passes it to `sync_start`, and stores the key returned by pairing.

use ledgera_engine_sync::p2p;

use crate::{LedgeraEngine, LedgeraEngineError};

#[derive(uniffi::Record)]
pub struct SyncStartRequest {
    pub device_name: String,
    /// 0 = default port (53319), falling back to a free one.
    pub port: i64,
    pub discovery: bool,
    pub group_key: Option<String>,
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
}

#[derive(uniffi::Record)]
pub struct SyncNearbyDeviceDto {
    pub device_id: String,
    pub name: String,
    pub address: String,
    pub same_group: bool,
    pub pairing_open: bool,
}

#[derive(uniffi::Record)]
pub struct SyncPeerDto {
    pub device_id: String,
    pub name: String,
    pub address: String,
    pub last_sync_at: Option<String>,
    pub online: bool,
}

#[derive(uniffi::Record)]
pub struct SyncPeerResultDto {
    pub device_id: String,
    pub name: String,
    pub received: i64,
    pub error: Option<String>,
}

#[derive(uniffi::Record)]
pub struct SyncConflictDto {
    pub table_name: String,
    pub uuid: String,
    pub lost_hlc: String,
    pub won_hlc: String,
    pub recorded_at: String,
}

fn count(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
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
        last_error: status.last_error,
        changes_received: count(status.changes_received),
        fingerprint: p2p::tls::short_fingerprint(&status.cert_fingerprint),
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
            ..p2p::P2pConfig::new(&self.db_path, name)
        })
        .map(status_dto)
        .map_err(sync_error)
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
            return Err(crate::validation_error("Device address is required"));
        }
        p2p::join(address.trim(), &code)
            .map(|result| SyncJoinResultDto {
                group_key: result.group_key,
                peer_device_id: result.peer_device_id,
                peer_name: result.peer_name,
                received: count(result.received),
                peer_fingerprint: result.peer_fingerprint,
            })
            .map_err(sync_error)
    }

    pub fn sync_now(&self) -> Result<Vec<SyncPeerResultDto>, LedgeraEngineError> {
        p2p::sync_all()
            .map(|results| {
                results
                    .into_iter()
                    .map(|result| SyncPeerResultDto {
                        device_id: result.device_id,
                        name: result.name,
                        received: count(result.received),
                        error: result.error,
                    })
                    .collect()
            })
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
                    })
                    .collect()
            })
            .map_err(sync_error)
    }

    pub fn sync_forget_peer(&self, device_id: String) -> Result<(), LedgeraEngineError> {
        p2p::forget_peer(&device_id).map_err(sync_error)
    }

    pub fn sync_conflicts(&self) -> Result<Vec<SyncConflictDto>, LedgeraEngineError> {
        p2p::conflicts(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(|row| SyncConflictDto {
                        table_name: row.table_name,
                        uuid: row.uuid,
                        lost_hlc: row.lost_hlc,
                        won_hlc: row.won_hlc,
                        recorded_at: row.recorded_at,
                    })
                    .collect()
            })
            .map_err(sync_error)
    }
}

/// Problems the user can fix (wrong code, closed pairing window, clocks, sync off)
/// reach Kotlin as `Validation`; everything else stays a `Storage` failure.
fn sync_error(message: String) -> LedgeraEngineError {
    const USER_FIXABLE: [&str; 9] = [
        "wrong code",
        "enter the pairing code",
        "leads to this device itself",
        "pairing is not open",
        "not paired",
        "sync is not running",
        "sync is stopped",
        "device clocks differ",
        "device_id and proof are required",
    ];
    if USER_FIXABLE.iter().any(|needle| message.contains(needle)) {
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
}
