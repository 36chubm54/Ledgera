//! Peer-to-peer sync over the local network (protocol v1, beta).
//!
//! Devices of one person find each other with UDP multicast, pair once with a
//! one-time code, and exchange end-to-end encrypted changes over HTTPS with
//! pinned self-signed certificates (TLS only), the
//! way LocalSend moves files, but for ledger rows: every row has a UUID and a
//! hybrid-logical-clock stamp (`ledgera_engine_storage::sync_metadata`), the
//! newest stamp wins per row, and deletions travel as tombstones from the
//! deletion journal. See `docs/sync-p2p.md`.
//!
//! The older additive alpha MVP (the crate root) stays as it is for the
//! Python bridge; Kotlin uses this module.

pub mod crypto;
pub mod discovery;
pub mod engine;
pub mod hlc;
pub mod http;
pub mod schema;
pub mod service;
pub mod tls;
pub mod transport;

use std::sync::{Arc, Mutex, OnceLock};

pub use engine::{ApplyReport, Change, ConflictRow, SyncEngine, TableCounts};
pub use service::{
    Exchanged, HostLink, JoinResult, NearbyDevice, P2pConfig, P2pService, P2pStatus, PairingInfo,
    PeerInfo, PeerSyncResult, Reach,
};

pub type P2pResult<T> = Result<T, String>;

/// A stable code for a sync error message, for the app to show its own
/// words in the user's language. Messages are this module's own English
/// (network failures carry `is unreachable`, whatever the system said), so
/// the app never matches the text itself.
pub fn error_code(message: &str) -> &'static str {
    let text = message.to_lowercase();
    let has = |needle: &str| text.contains(needle);
    if has("address is required") {
        "address_required"
    } else if has(crate::group::GROUP_EXISTS) {
        "group_exists"
    } else if has("wrong code") {
        "wrong_code"
    } else if has("leads to this device itself") {
        "self_address"
    } else if has("enter the pairing code") && has("at this address") {
        "needs_code"
    } else if has("pairing is not open") {
        "pairing_closed"
    } else if has("runs a newer ledgera") {
        "update_app"
    } else if has(transport::KEY_CHANGED) {
        "key_changed"
    } else if has("clocks differ") {
        "clock_skew"
    } else if has(transport::BASE_CURRENCY_MISMATCH) {
        "base_currency"
    } else if has("certificate") {
        "certificate"
    } else if has("is unreachable") || has("cannot resolve") {
        "unreachable"
    } else if has("no secure connection") || has("over tls") {
        "insecure"
    } else if has("not paired") {
        "not_paired"
    } else if has("cannot be restored") {
        "restore_deleted"
    } else if has("no longer kept") {
        "restore_expired"
    } else if has("cannot start the sync server") || has("is busy") {
        "port_busy"
    } else if has("sync is stopped") || has("sync is not running") {
        "stopped"
    } else {
        "other"
    }
}

/// `message` with its code appended as ` [sync:<code>]`: how the app learns
/// the code of an error, a status or a peer result without a new field.
pub fn coded(message: &str) -> String {
    format!("{message} [sync:{}]", error_code(message))
}

fn slot() -> &'static Mutex<Option<Arc<P2pService>>> {
    static SERVICE: OnceLock<Mutex<Option<Arc<P2pService>>>> = OnceLock::new();
    SERVICE.get_or_init(|| Mutex::new(None))
}

/// Run `f` on the current service without holding the process-wide lock, so
/// a slow pull or pairing never blocks `status`, `stop` or another call.
fn with_service<T>(f: impl FnOnce(&P2pService) -> P2pResult<T>) -> P2pResult<T> {
    let service = slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
        .ok_or("sync is not running")?;
    f(&service)
}

/// Start (or restart with a new configuration) the process-wide sync service.
pub fn start(config: P2pConfig) -> P2pResult<P2pStatus> {
    let mut guard = slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(previous) = guard.take() {
        previous.stop();
    }
    let service = P2pService::start(config)?;
    let status = service.status();
    *guard = Some(Arc::new(service));
    Ok(status)
}

pub fn stop() {
    let service = slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    if let Some(service) = service {
        service.stop();
    }
}

/// Status of the running service, or `None` when sync is off.
pub fn status() -> Option<P2pStatus> {
    slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
        .map(|service| service.status())
}

/// The running service's link for the cloud relay (`crate::relay`).
pub fn host_link() -> P2pResult<HostLink> {
    with_service(|service| Ok(service.host_link()))
}

pub fn open_pairing() -> P2pResult<PairingInfo> {
    with_service(P2pService::open_pairing)
}

/// Starts a group of this device's own; see [`P2pService::start_group`].
pub fn start_group() -> P2pResult<String> {
    with_service(P2pService::start_group)
}

/// Leaves the sync group (works with sync stopped too).
pub fn leave_group(db_path: &str) -> P2pResult<()> {
    let running = slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    match running {
        Some(service) => service.leave_group(),
        None => crate::group::leave_stored(&SyncEngine::attach(db_path)?),
    }
}

pub fn close_pairing() -> P2pResult<()> {
    with_service(|service| {
        service.close_pairing();
        Ok(())
    })
}

pub fn join(address: &str, code: &str) -> P2pResult<JoinResult> {
    with_service(|service| service.join(address, code))
}

/// Joins a group whose data replaces this ledger's entries (after a backup).
pub fn join_replacing(address: &str, code: &str) -> P2pResult<JoinResult> {
    with_service(|service| service.join_replacing(address, code))
}

/// Whether the ledger holds entries a person made: then joining a group asks
/// whether to merge them or replace them with the group's.
pub fn ledger_has_entries(db_path: &str) -> P2pResult<bool> {
    ledgera_engine_storage::ledger_has_user_data(db_path)
}

pub fn set_auto_sync(enabled: bool) -> P2pResult<()> {
    with_service(|service| {
        service.set_auto_sync(enabled);
        Ok(())
    })
}

pub fn sync_all() -> P2pResult<Vec<PeerSyncResult>> {
    with_service(P2pService::sync_all)
}

pub fn sync_peer(device_id: &str) -> P2pResult<PeerSyncResult> {
    with_service(|service| service.sync_peer(device_id))
}

/// Put back a replaced edit of this device as a new edit (works with sync
/// stopped too: it then goes out with the next exchange).
pub fn restore_conflict(db_path: &str, id: i64) -> P2pResult<()> {
    let running = slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    match running {
        Some(service) => service.restore_conflict(id),
        None => SyncEngine::attach(db_path)?.restore_conflict(id),
    }
}

/// "Restore all mine": `(restored, failed)`, see [`SyncEngine::restore_all_conflicts`].
pub fn restore_all_conflicts(db_path: &str) -> P2pResult<(usize, usize)> {
    let running = slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    match running {
        Some(service) => service.restore_all_conflicts(),
        None => SyncEngine::attach(db_path)?.restore_all_conflicts(),
    }
}

/// "Keep all as is": every replaced edit leaves the list. Returns how many.
pub fn dismiss_all_conflicts(db_path: &str) -> P2pResult<usize> {
    if !has_conflict_table(db_path)? {
        return Ok(0);
    }
    SyncEngine::attach(db_path)?.dismiss_all_conflicts()
}

/// Replaced edits still listed; `conflicts` returns the newest 100 of them.
pub fn conflict_count(db_path: &str) -> P2pResult<i64> {
    if !has_conflict_table(db_path)? {
        return Ok(0);
    }
    SyncEngine::attach(db_path)?.conflict_count()
}

fn has_conflict_table(db_path: &str) -> P2pResult<bool> {
    let conn = rusqlite::Connection::open(db_path).map_err(|error| error.to_string())?;
    Ok(conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'sync_conflicts'",
            [],
            |_| Ok(()),
        )
        .is_ok())
}

/// Names of the paired devices by device id (for the list of replaced edits).
pub fn peer_names(db_path: &str) -> P2pResult<std::collections::HashMap<String, String>> {
    Ok(SyncEngine::attach(db_path)?
        .peers()?
        .into_iter()
        .map(|peer| (peer.device_id, peer.name))
        .collect())
}

/// Keep the version in the ledger and drop a replaced edit from the list.
pub fn dismiss_conflict(db_path: &str, id: i64) -> P2pResult<()> {
    SyncEngine::attach(db_path)?.dismiss_conflict(id)
}

pub fn nearby() -> P2pResult<Vec<NearbyDevice>> {
    with_service(|service| Ok(service.nearby()))
}

pub fn peers() -> P2pResult<Vec<PeerInfo>> {
    with_service(P2pService::peers)
}

/// See [`P2pService::revoke_device`]: returns the new group key (base64).
pub fn revoke_device(device_id: &str) -> P2pResult<Option<String>> {
    with_service(|service| service.revoke_device(device_id))
}

/// Overwritten local versions kept for 30 days (works with sync stopped;
/// empty for a ledger that never synced, without enabling sync on it).
pub fn conflicts(db_path: &str) -> P2pResult<Vec<ConflictRow>> {
    if !has_conflict_table(db_path)? {
        return Ok(Vec::new());
    }
    SyncEngine::attach(db_path)?.conflicts()
}
