//! Peer-to-peer sync over the local network (protocol v1, beta).
//!
//! Devices of one person find each other with UDP multicast, pair once with a
//! one-time code, and exchange end-to-end encrypted changes over HTTPS with
//! pinned self-signed certificates (plain HTTP for older builds), the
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
    Exchanged, JoinResult, NearbyDevice, P2pConfig, P2pService, P2pStatus, PairingInfo, PeerInfo,
    PeerSyncResult, Reach,
};

pub type P2pResult<T> = Result<T, String>;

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

pub fn open_pairing() -> P2pResult<PairingInfo> {
    with_service(P2pService::open_pairing)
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

pub fn forget_peer(device_id: &str) -> P2pResult<()> {
    with_service(|service| service.forget_peer(device_id))
}

/// Overwritten local versions kept for 30 days (works with sync stopped;
/// empty for a ledger that never synced, without enabling sync on it).
pub fn conflicts(db_path: &str) -> P2pResult<Vec<ConflictRow>> {
    let conn = rusqlite::Connection::open(db_path).map_err(|error| error.to_string())?;
    let has_journal = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'sync_conflicts'",
            [],
            |_| Ok(()),
        )
        .is_ok();
    drop(conn);
    if !has_journal {
        return Ok(Vec::new());
    }
    SyncEngine::attach(db_path)?.conflicts()
}
