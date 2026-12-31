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

pub mod ask;
pub mod crypto;
pub mod discovery;
pub mod engine;
pub mod hlc;
pub mod http;
pub(crate) mod loading;
pub mod schema;
pub mod service;
pub mod tls;
pub mod transport;

use std::sync::{Arc, Mutex, OnceLock};

pub use engine::{ApplyReport, Change, ConflictRow, SyncEngine, TableCounts};
pub use service::{
    AskLook, AskProgress, AskStarted, AskedInfo, Exchanged, HostLink, JoinResult, NearbyDevice, P2pConfig, P2pService, P2pStatus, PairingInfo,
    PeerInfo, PeerSyncResult, Reach,
};

use crate::group::{Group, OtherLedger};
use crate::{ErrorCode, SyncError};

pub type P2pResult<T> = Result<T, SyncError>;

fn slot() -> &'static Mutex<Option<Arc<P2pService>>> {
    static SERVICE: OnceLock<Mutex<Option<Arc<P2pService>>>> = OnceLock::new();
    SERVICE.get_or_init(|| Mutex::new(None))
}

/// The service, with the process-wide lock released again.
fn current() -> Option<Arc<P2pService>> {
    slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Run `f` on the current service without holding the process-wide lock, so
/// a slow pull or pairing never blocks `status`, `stop` or another call.
fn with_service<T>(f: impl FnOnce(&P2pService) -> P2pResult<T>) -> P2pResult<T> {
    let service =
        current().ok_or_else(|| ErrorCode::Stopped.because("sync is not running"))?;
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

pub fn wake() {
    let service = slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    if let Some(service) = service {
        service.wake();
    }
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
    current().map(|service| service.status())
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
        None => crate::group::leave_stored(&SyncEngine::attach(db_path)?).map(drop),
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
    Ok(ledgera_engine_storage::ledger_has_user_data(db_path)?)
}

/// Pairing by one tap; see [`P2pService::ask_look`] and the steps after it.
pub fn ask_look(address: &str) -> P2pResult<AskLook> {
    with_service(|service| service.ask_look(address))
}

pub fn ask_start(want: ask::Want) -> P2pResult<AskStarted> {
    with_service(|service| service.ask_start(want))
}

pub fn ask_progress() -> P2pResult<AskProgress> {
    with_service(P2pService::ask_progress)
}

pub fn ask_finish() -> P2pResult<JoinResult> {
    with_service(P2pService::ask_finish)
}

/// See [`P2pService::group_key`].
pub fn group_key() -> Option<String> {
    current().and_then(|service| service.group_key())
}

/// See [`P2pService::loading`]; `None` with sync stopped, too.
pub fn loading() -> Option<Option<u8>> {
    current().and_then(|service| service.loading())
}

/// "Cancel" during the first load; does nothing when there is none.
pub fn cancel_load() {
    if let Some(service) = current() {
        service.cancel_load();
    }
}

pub fn ask_cancel() -> P2pResult<()> {
    with_service(|service| {
        service.ask_cancel();
        Ok(())
    })
}

pub fn asked() -> P2pResult<Option<AskedInfo>> {
    with_service(P2pService::asked)
}

pub fn answer_asked(id: &str, allow: bool) -> P2pResult<Option<String>> {
    with_service(|service| service.answer_asked(id, allow))
}

pub fn take_given() -> P2pResult<Option<JoinResult>> {
    with_service(P2pService::take_given)
}

pub fn look_around() -> P2pResult<()> {
    with_service(|service| {
        service.look_around();
        Ok(())
    })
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
    let conn = ledgera_engine_storage::open_ledger(db_path).map_err(|error| error.to_string())?;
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

/// See [`P2pService::know_others`].
pub fn know_others(others: Vec<OtherLedger>) -> P2pResult<()> {
    with_service(|service| {
        service.know_others(others);
        Ok(())
    })
}

/// Gives a ledger whose sync has not started yet a new group key (base64),
/// because `device_ids` were revoked while another ledger was open: they never
/// find it with the old key. `None` when it is in no group.
pub fn follow_revokes(
    db_path: &str,
    group_key: &str,
    device_ids: &[String],
) -> P2pResult<Option<String>> {
    let engine = SyncEngine::open(db_path)?;
    let group = Group::open(db_path, &engine, Some(crypto::b64d(group_key)?))?;
    let lock = Mutex::new(());
    let held = lock.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let key = group.follow_revokes(&held, device_ids)?;
    Ok(key.as_deref().map(crypto::b64e))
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
