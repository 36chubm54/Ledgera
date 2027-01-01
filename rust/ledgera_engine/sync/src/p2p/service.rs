//! Ties the pieces together for the app: server, discovery, pairing, sync.
//!
//! Every device is both a server and a client: there is no central node. A
//! device pulls a peer's changes, then pushes its own (`/v1/push`) over the
//! same direction of connection, so it works even when the peer cannot reach
//! this device (NAT of a virtual machine, a firewall). Peers of an older
//! build get a `/v1/notify` instead and pull. Discovery hearing a device of
//! the same group triggers the same exchange in the background, so devices
//! on one Wi-Fi converge on their own.
//!
//! Sync runs over TLS only. A plain HTTP request on the same port (the first
//! byte of a TLS handshake tells them apart) gets the public `/v1/info` and a
//! 426 for everything else, so a build before TLS says "update" instead of
//! timing out.
//!
//! The group key is not stored here: the caller keeps it in the platform's
//! secure storage and passes it in on start; pairing returns the key to store.

use ledgera_engine_storage::{LedgerBefore, forget_ledger_before, hold_ledger_writes};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::net::{IpAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU16, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::group::{Entered, Entry, Group, Held, OtherLedger};
use crate::intake::{self, Page, Permit};
use crate::relay::recovery::SavedLedger;
use crate::error::needs_newer_build;
use crate::{ErrorCode, SyncError};

mod asking;

pub use asking::{AskLook, AskProgress, AskStarted, AskedInfo};

use super::P2pResult;
use super::ask::Desk;
use super::crypto::{self, GroupKeys, KEY_BYTES};
use super::discovery::{Announcement, Describe, Discovery, MULTICAST_PORT, OnPeer};
use super::engine::{Load, SyncEngine, TableCounts, made_by};
use super::http;
use super::loading::{self, Loading};
use super::schema::{PAYLOAD_VERSION, said_to_read};
use super::tls::{self, Identity};
use super::transport::{
    self, DEFAULT_PORT, DbLock, MAX_CLOCK_SKEW_S, PAGE_LIMIT, PROTOCOL_VERSION, PeerClient,
    PeerPlace, PushPage, decrypt_change, encrypt_change,
};

pub const PAIRING_TTL: Duration = Duration::from_secs(120);
pub const PAIRING_MAX_ATTEMPTS: u32 = 5;
fn pairing_closed() -> SyncError {
    ErrorCode::PairingClosed.because("pairing is not open")
}

/// A forwarded port, NAT on this computer or a wrong address brought the
/// request back here.
fn own_address() -> SyncError {
    ErrorCode::SelfAddress.because("this address leads to this device itself")
}
/// Discovery hears a peer every 30 s; don't pull from the same peer more often than this.
const BACKGROUND_PULL_INTERVAL: Duration = Duration::from_secs(5);
const NEARBY_TTL: Duration = Duration::from_secs(120);
/// "Cancel" does not wait longer than this for the host to hear of it.
const LEFT_PATIENCE: Duration = Duration::from_secs(3);
/// Devices of strangers kept in the list of nearby ones: their announcements
/// are not signed, so anyone on the network can invent any number of them.
const MAX_NEARBY_STRANGERS: usize = 64;
/// A peer heard in announcements this recently exchanges on its own; others
/// with a remembered address are visited by the periodic exchange.
const HEARD_RECENTLY: Duration = Duration::from_secs(60);
/// A peer that connected to this device this recently counts as reachable
/// from its side (a guest behind NAT), and an exchange is one "session".
const INBOUND_WINDOW: Duration = Duration::from_secs(120);
/// Requests of one peer this close together form one exchange in the stats.
const INBOUND_SESSION: Duration = Duration::from_secs(20);
/// A peer that stopped in the middle of sending its ledger: it is asked for it.
const STAGE_SILENCE: Duration = Duration::from_secs(20);
/// While requests keep coming, the next one is looked for this often. Each
/// page of a feed is a connection of its own.
const ACCEPT_PAUSE_BUSY: Duration = Duration::from_millis(5);
const ACCEPT_PAUSE: Duration = Duration::from_millis(50);
/// How long a periodic exchange waits for a remembered address to answer.
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
pub const AUTO_EXCHANGE_INTERVAL_MS: u64 = 30_000;
pub const PUSH_DELAY_MS: u64 = 2_000;
/// A peer not heard for this long counts as back when it announces again:
/// exchange with it at once, whatever its journal head says.
const PEER_RETURN_SILENCE: Duration = Duration::from_secs(90);
/// Pauses after failed background exchanges with one peer, in order.
const BACKOFF_STEPS: [Duration; 4] = [
    Duration::from_secs(5),
    Duration::from_secs(30),
    Duration::from_secs(120),
    Duration::from_secs(300),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P2pConfig {
    pub db_path: String,
    pub device_name: String,
    /// TCP port of the sync server; 0 picks a free one. Falls back to a free
    /// port when the default is busy (discovery announces the real one).
    pub port: u16,
    pub discovery: bool,
    pub discovery_port: u16,
    /// Base64 group key from secure storage, `None` until paired.
    pub group_key: Option<String>,
    /// Weak Argon2 parameters, for tests only.
    pub fast_pairing_kdf: bool,
    /// How often peers that are not heard in announcements (a host behind
    /// NAT, another subnet) are visited at their remembered address; 0 = never.
    pub auto_exchange_interval_ms: u64,
    /// Local edits go to the peers this long after the last one; 0 = only
    /// with the next exchange.
    pub push_delay_ms: u64,
    /// Exchange on its own (announcements, local edits, periodic visits,
    /// notifies). Off: only "Sync now" here, and peers pushing, move changes.
    pub auto_sync: bool,
    /// Id of this installation, kept by the app outside the ledger file; a
    /// file copied from another computer then syncs as a new device (see
    /// [`SyncEngine::claim_install`]). `None` skips the check.
    pub install_id: Option<String>,
}

impl P2pConfig {
    pub fn new(db_path: &str, device_name: &str) -> Self {
        Self {
            db_path: db_path.to_owned(),
            device_name: device_name.to_owned(),
            port: DEFAULT_PORT,
            discovery: true,
            discovery_port: MULTICAST_PORT,
            group_key: None,
            fast_pairing_kdf: false,
            auto_exchange_interval_ms: AUTO_EXCHANGE_INTERVAL_MS,
            push_delay_ms: PUSH_DELAY_MS,
            auto_sync: true,
            install_id: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P2pStatus {
    pub running: bool,
    pub device_id: String,
    pub device_name: String,
    pub port: u16,
    pub paired: bool,
    pub pairing_open: bool,
    pub pairing_expires_in_s: u64,
    pub discovery_active: bool,
    pub last_error: Option<SyncError>,
    /// Changes received from peers since this service started, including
    /// background pulls. The UI reloads its screens when this grows.
    pub changes_received: u64,
    /// SHA-256 of this device's TLS certificate (lower-case hex).
    pub cert_fingerprint: String,
    /// The number of the ledger, empty for one from before profiles.
    pub ledger: String,
    pub base_currency: Option<String>,
    pub auto_sync: bool,
    /// An exchange with a peer is running right now.
    pub syncing: bool,
    /// Changes a peer still has for this device in that exchange; 0 = unknown.
    pub syncing_left: u64,
    /// Unix time (s) of the last exchange that succeeded; 0 = none yet.
    pub last_sync_s: i64,
    /// Received changes not applied yet (they wait in `sync_pending`).
    pub pending_changes: u64,
    /// Of those, the ones held back because the sending device's clock is
    /// more than a day ahead.
    pub pending_clock_ahead: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NearbyDevice {
    pub device_id: String,
    pub name: String,
    pub address: String,
    /// Same sync group: changes flow automatically.
    pub same_group: bool,
    /// Shows a pairing code right now: a new device can join it.
    pub pairing_open: bool,
    /// Can be asked to connect by one tap (not a build from before that).
    pub asks: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerInfo {
    pub device_id: String,
    pub name: String,
    pub address: String,
    pub last_sync_at: Option<String>,
    /// `reach` is not `Offline`.
    pub online: bool,
    pub reach: Reach,
    /// Changes of this ledger the peer does not have yet; `None` until the
    /// first exchange with this build.
    pub pending: Option<i64>,
    /// The last exchange in either direction and what it carried.
    pub last_exchange_at: Option<String>,
    pub last_received: i64,
    pub last_sent: i64,
    pub last_received_by_table: TableCounts,
    pub last_sent_by_table: TableCounts,
    /// Its TLS certificate is pinned: exchanges with it are encrypted in
    /// transit as well. False until the first exchange with it.
    pub secure: bool,
}

/// How this device reaches a peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reach {
    /// Heard on the network or answered this device recently.
    Direct,
    /// This device cannot connect to it, but it connects here by itself (a
    /// guest behind NAT): changes flow when it does.
    Inbound,
    Offline,
}

impl Reach {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Inbound => "inbound",
            Self::Offline => "offline",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingInfo {
    pub code: String,
    pub expires_in_s: u64,
    /// The group key to keep in secure storage (new when this device was alone).
    pub group_key: String,
    /// This device's short TLS fingerprint, shown next to the code: the
    /// joining device shows the same one after pairing.
    pub fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinResult {
    pub group_key: String,
    pub peer_device_id: String,
    pub peer_name: String,
    pub received: u64,
    /// The peer's short TLS fingerprint as this device pinned it.
    pub peer_fingerprint: String,
    /// Where this ledger's entries were saved before the group's replaced them.
    pub backup: Option<String>,
    /// The first exchange broke off: the devices are paired, the entries come
    /// with a later one.
    pub unfinished: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerSyncResult {
    pub device_id: String,
    pub name: String,
    pub received: u64,
    pub sent: u64,
    pub received_by_table: TableCounts,
    pub sent_by_table: TableCounts,
    pub error: Option<SyncError>,
    /// This device cannot reach the peer, but the peer connects here by itself:
    /// not an error, the changes go when it does.
    pub waits_for_peer: bool,
}

/// What one exchange with a peer carried, by table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Exchanged {
    pub received: TableCounts,
    pub sent: TableCounts,
}

fn total(counts: &TableCounts) -> u64 {
    counts.values().map(|count| u64::from(*count)).sum()
}

impl Exchanged {
    pub fn received_total(&self) -> u64 {
        total(&self.received)
    }

    pub fn sent_total(&self) -> u64 {
        total(&self.sent)
    }
}

/// Requests one peer made to this device within one exchange.
#[derive(Debug, Clone)]
struct InboundSession {
    at: Instant,
    counts: Exchanged,
}

/// What one exchange with a peer does after pulling its changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Exchange {
    /// The peer asked us to pull (it has just pushed or notified): pull only.
    Pull,
    /// Background exchange on an announcement: pull, then push our changes.
    Background,
    /// This device gives its ledger: like [`Self::Manual`], and the screen
    /// follows what goes out, not the few rows an empty device has.
    Give,
    /// Exchange the user started: pull, push, and notify a peer without push.
    Manual,
}

#[derive(Debug, Clone)]
struct PairingWindow {
    code: String,
    salt: [u8; 16],
    expires_at: Instant,
    attempts: u32,
}

impl PairingWindow {
    fn is_open(&self) -> bool {
        Instant::now() < self.expires_at && self.attempts < PAIRING_MAX_ATTEMPTS
    }
}

#[derive(Debug, Clone)]
struct Seen {
    announcement: Announcement,
    address: String,
    at: Instant,
    /// Of this group or paired: its announcement was signed.
    known: bool,
}

/// Why a background exchange starts; decides throttling and backoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trigger {
    /// A multicast announcement with news: at most once per 5 s per peer,
    /// and not during the peer's backoff. Carries the announced journal
    /// head, remembered once the exchange has caught up with it.
    Announcement(i64),
    /// The peer is heard again after a silence: clears its backoff.
    PeerReturned(i64),
    /// The peer asked us to pull: it is reachable, so no throttle or backoff.
    Notify,
    /// This device has new local edits: no throttle, respects backoff.
    LocalChange,
    /// The periodic visit of a peer announcements do not bring.
    Visit,
}

/// The pages of a whole ledger a peer has sent so far.
struct Stage {
    load: Load,
    next: i64,
    fetched: u64,
    at: Instant,
    owner: u64,
}

impl Stage {
    fn new(owner: u64) -> Self {
        Self {
            load: Load::default(),
            next: 0,
            fetched: 0,
            at: Instant::now(),
            owner,
        }
    }
}

struct Shared {
    db_path: String,
    device_id: String,
    name: String,
    identity: Identity,
    tls: Arc<rustls::ServerConfig>,
    /// Pinned TLS fingerprints by device id, mirrored from `sync_peers.cert`.
    pins: Mutex<HashMap<String, String>>,
    port: AtomicU16,
    fast_kdf: bool,
    group: Group,
    pairing: Mutex<Option<PairingWindow>>,
    /// Requests of other devices to connect by one tap.
    desk: Mutex<Desk>,
    /// The request this device makes.
    asking: Mutex<Option<asking::Asking>>,
    /// The group another device handed over, until the app has stored its key.
    given: Mutex<Option<P2pResult<JoinResult>>>,
    nonces: Mutex<HashMap<String, i64>>,
    nearby: Mutex<HashMap<String, Seen>>,
    /// The newest signed announcement time accepted from each device (replay guard).
    announce_ts: Mutex<HashMap<String, i64>>,
    /// Incoming connections being served now, by address (see [`MAX_CONNECTIONS`]).
    connections: Mutex<HashMap<IpAddr, usize>>,
    last_pull: Mutex<HashMap<String, Instant>>,
    /// Peers that connected to this device, and what they carried.
    inbound: Mutex<HashMap<String, InboundSession>>,
    /// The last exchange this device started with each peer, and whether it worked.
    outbound: Mutex<HashMap<String, (Instant, bool)>>,
    last_error: Mutex<Option<SyncError>>,
    /// The device `last_error` is about: the error leaves with it.
    blamed: Mutex<Option<String>>,
    /// Devices that now send their changes or take those of this one in
    /// requests of their own, and how many are still to come here.
    visiting: Mutex<HashMap<String, (Instant, u64)>>,
    changes_received: AtomicU64,
    auto: AtomicBool,
    /// The last journal head of each peer that an exchange has caught up with.
    seen_heads: Mutex<HashMap<String, i64>>,
    /// Failed background exchanges per peer: count and when to try again.
    backoff: Mutex<HashMap<String, (usize, Instant)>>,
    /// Exchanges running now.
    active: AtomicUsize,
    /// Devices an exchange runs with that have answered: a long one says
    /// nothing else of them until it ends (see `Shared::reach`).
    talking: Mutex<HashSet<String>>,
    last_sync_s: AtomicI64,
    /// Background exchanges started (for tests).
    exchanges: AtomicU64,
    sync_lock: Mutex<()>,
    /// One connection kept open for the small reads done many times a
    /// minute (tick, announcements, status polls); see [`Shared::read`].
    reader: Mutex<Option<SyncEngine>>,
    /// One exchange per peer at a time (see `sync_with`).
    peer_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    /// Whole ledgers peers are sending here, page by page.
    stages: Mutex<HashMap<String, Stage>>,
    loading: Loading,
    stop: AtomicBool,
    /// Background pulls started by announcements; joined on shutdown.
    workers: Mutex<Vec<JoinHandle<()>>>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// An exchange of this service, for as long as the group key is the one it
/// began with.
struct Pass<'a> {
    shared: &'a Shared,
    keys: &'a GroupKeys,
}

impl Permit for Pass<'_> {
    fn ledger(&self) -> &DbLock {
        &self.shared.sync_lock
    }

    fn check(&self) -> P2pResult<()> {
        if self.shared.stopping() {
            return Err(intake::stopped());
        }
        let now = self.shared.keys().map(|keys| keys.group_hint());
        if now.as_deref() != Some(self.keys.group_hint().as_str()) {
            return Err(intake::group_changed());
        }
        Ok(())
    }
}

impl Shared {
    /// Runs a small read on the kept connection. Attaching costs a new
    /// connection, parsing the whole schema with its sync triggers and reading
    /// every table's columns, which the 0.5 s tick and every announcement
    /// heard used to pay each time. A failed read drops the connection, so
    /// the next one opens afresh. Writes keep their own connection.
    fn read<T>(&self, query: impl FnOnce(&SyncEngine) -> P2pResult<T>) -> P2pResult<T> {
        let mut reader = lock(&self.reader);
        let engine = match reader.take() {
            Some(engine) => engine,
            None => SyncEngine::attach(&self.db_path)?,
        };
        let result = query(&engine);
        if result.is_ok() {
            *reader = Some(engine);
        }
        result
    }

    fn keys(&self) -> Option<GroupKeys> {
        self.group.keys()
    }

    fn announcement(&self) -> Announcement {
        let keys = self.keys();
        let group = keys.as_ref().map(GroupKeys::group_hint).unwrap_or_default();
        let pairing = lock(&self.pairing)
            .as_ref()
            .is_some_and(PairingWindow::is_open);
        // Head of the journal: peers exchange on an announcement only when
        // it grew. Local edits not yet in the journal go with the push timer.
        let head = self.read(SyncEngine::last_lseq).unwrap_or(0);
        let mut announcement = Announcement::new(
            &self.device_id,
            &self.name,
            self.port.load(Ordering::SeqCst),
            &group,
            pairing,
        )
        .with_head(head);
        announcement.ts = now_ms();
        if let Some(keys) = keys {
            announcement.sig = keys.sign_announcement(&announcement.signed_text());
        }
        announcement
    }

    /// Whether an announcement may speak for its device. One that claims this
    /// group or a paired device must carry a fresh group signature, newer than
    /// the last one accepted from that device; others (unpaired devices
    /// offering pairing, other people's devices) carry nothing to check.
    fn trust_announcement(&self, announcement: &Announcement, keys: Option<&GroupKeys>) -> bool {
        let claims_group = keys.is_some_and(|keys| {
            !announcement.group.is_empty() && keys.group_hint() == announcement.group
        });
        let paired = lock(&self.pins).contains_key(&announcement.device_id);
        if !claims_group && !paired {
            return true;
        }
        let Some(keys) = keys else {
            return false;
        };
        if announcement.sig.is_empty()
            || (now_ms() - announcement.ts).abs() > MAX_CLOCK_SKEW_S * 1000
            || !keys.verify_announcement(&announcement.signed_text(), &announcement.sig)
        {
            return false;
        }
        let mut accepted = lock(&self.announce_ts);
        if accepted
            .get(&announcement.device_id)
            .is_some_and(|last| announcement.ts <= *last)
        {
            return false;
        }
        accepted.insert(announcement.device_id.clone(), announcement.ts);
        true
    }

    /// This ledger's base currency, read fresh (a restored backup may change it).
    fn base_currency(&self) -> Option<String> {
        self.read(SyncEngine::base_currency).ok().flatten()
    }

    /// The answer to a device that is to take this ledger and reads payloads
    /// up to `reads` only; `None` when it can have all of it.
    fn too_new_for(&self, reads: i64) -> Option<Value> {
        let needs = self.read(SyncEngine::needs_version).unwrap_or(1);
        (needs > reads).then(|| needs_newer_build(needs))
    }

    fn remember_nonce(&self, nonce: &str) -> bool {
        let now = transport::now_s();
        let mut nonces = lock(&self.nonces);
        nonces.retain(|_, seen| now - *seen <= 2 * MAX_CLOCK_SKEW_S);
        nonces.insert(nonce.to_owned(), now).is_none()
    }

    /// The same for an exchange with `peer`, which may have left meanwhile
    /// (see `forget_left`): then there is nobody to speak of.
    fn set_error_of(&self, peer: &str, error: Option<SyncError>) {
        let failed = error.is_some();
        self.set_error(error);
        if failed {
            *lock(&self.blamed) = Some(peer.to_owned());
            if self
                .read(|engine| engine.knows_peer(peer))
                .is_ok_and(|known| !known)
            {
                self.drop_error_of(peer);
            }
        }
    }

    fn drop_error_of(&self, peer: &str) {
        let mut blamed = lock(&self.blamed);
        if blamed.as_deref() == Some(peer) {
            *blamed = None;
            *lock(&self.last_error) = None;
        }
    }

    /// `left` more changes come from `peer`; `None`: its exchange is over.
    fn note_visit(&self, peer: &str, left: Option<u64>) {
        let mut visiting = lock(&self.visiting);
        match left {
            Some(left) => visiting.insert(peer.to_owned(), (Instant::now(), left)),
            None => visiting.remove(peer),
        };
    }

    /// The most changes a visiting device still has; `None`: there is none.
    fn visited(&self) -> Option<u64> {
        lock(&self.visiting)
            .values()
            .filter(|(at, _)| at.elapsed() < INBOUND_SESSION)
            .map(|(_, left)| *left)
            .max()
    }

    fn set_error(&self, error: Option<SyncError>) {
        *lock(&self.blamed) = None;
        // The person changed the group or stopped the load: no news to them.
        *lock(&self.last_error) = error.filter(|error| {
            !matches!(
                error.code,
                ErrorCode::GroupChanged | ErrorCode::LoadCancelled
            )
        });
    }

    fn pin(&self, device_id: &str) -> Option<String> {
        lock(&self.pins).get(device_id).cloned()
    }

    /// Remember a peer's fingerprint, in memory and in the ledger.
    fn save_pin(&self, engine: &SyncEngine, device_id: &str, cert: &str) -> P2pResult<()> {
        if self.pin(device_id).as_deref() == Some(cert) {
            return Ok(());
        }
        engine.save_peer_cert(device_id, cert)?;
        lock(&self.pins).insert(device_id.to_owned(), cert.to_owned());
        Ok(())
    }

    /// The signing device and the key it signed with, if that is this group's;
    /// otherwise the 401 answer. A correctly signed request from a device whose
    /// clock is off says so, because "unauthorized" alone gives no hint.
    fn authorized(&self, request: &http::Request) -> Result<(String, GroupKeys), (u16, Value)> {
        // Asked about another ledger of this installation: the group there has
        // not changed, so the group hint below would mislead the peer.
        let asked = request.header(transport::LEDGER_HEADER);
        let ledger = self.group.ledger();
        let keys = self.keys();
        // The group's ledger got a number that this device did not hear of.
        let renumbered = ledger.is_empty()
            && keys
                .as_ref()
                .is_some_and(|keys| asked == keys.ledger_number());
        if asked != ledger && !renumbered {
            let tag = (asked.is_empty() && self.group.renumbered())
                .then(|| keys.as_ref().map(GroupKeys::renumbered_tag))
                .flatten();
            return Err((503, crate::error::other_ledger_open(tag)));
        }
        // The group hint is in every announcement anyway. A paired device
        // whose requests fail here learns from it that this device changed
        // the group's key (it revoked a device), not merely that it refuses.
        let hint = keys.as_ref().map(GroupKeys::group_hint);
        let unauthorized = || (401, json!({"error": "unauthorized", "group": hint}));
        let keys = keys.ok_or_else(unauthorized)?;
        let ts: i64 = request
            .header("x-ledgera-ts")
            .parse()
            .map_err(|_| unauthorized())?;
        let nonce = request.header("x-ledgera-nonce");
        let peer = request.header("x-ledgera-device");
        if nonce.is_empty() || peer.is_empty() {
            return Err(unauthorized());
        }
        let signature = request.header("x-ledgera-sig");
        if !keys.verify_request(
            peer,
            &request.method,
            &request.target,
            ts,
            nonce,
            &request.body,
            signature,
        ) {
            return Err(unauthorized());
        }
        if (transport::now_s() - ts).abs() > MAX_CLOCK_SKEW_S {
            return Err((401, clock_skew().body()));
        }
        if !self.remember_nonce(nonce) {
            return Err(unauthorized());
        }
        if renumbered && let Err(error) = self.group.renumber(&lock(&self.sync_lock)) {
            return Err(self.refusal(error));
        }
        Ok((peer.to_owned(), keys))
    }

    /// The answer to a signed request whose work on the ledger failed.
    fn refusal(&self, error: SyncError) -> (u16, Value) {
        let status = match error.code {
            ErrorCode::Stopped => 503,
            ErrorCode::BaseCurrency => 409,
            ErrorCode::GroupChanged => {
                // As if the request had come after the change (see `authorized`).
                let hint = self.keys().map(|keys| keys.group_hint());
                return (401, json!({"error": "unauthorized", "group": hint}));
            }
            _ => 500,
        };
        (status, error.body())
    }

    fn handle(self: &Arc<Self>, request: &http::Request, peer_ip: &str) -> (u16, Value) {
        // Sync runs over TLS only. Plain HTTP gets the public info, so a build
        // before TLS can see who answers, and nothing else.
        if !request.tls && request.path() != "/v1/info" {
            return (
                426,
                ErrorCode::Insecure
                    .because("this device must connect over TLS: update Ledgera on both devices")
                    .body(),
            );
        }
        if request.path().starts_with("/v1/ask") {
            return self.answer_ask(request, peer_ip);
        }
        match (request.method.as_str(), request.path()) {
            ("GET", "/v1/info") => (
                200,
                json!({
                    "protocol": PROTOCOL_VERSION,
                    "device_id": self.device_id,
                    "name": self.name,
                    "tls": true,
                }),
            ),
            // Signed, so a peer can tell its own connection's certificate is
            // this device's and not an interceptor's (see `tls.rs`).
            ("GET", "/v1/cert") => match self.authorized(request) {
                Ok(_) => (200, json!({"cert": self.identity.fingerprint()})),
                Err(answer) => answer,
            },
            ("GET", "/v1/pair") => match lock(&self.pairing)
                .as_ref()
                .filter(|window| window.is_open())
            {
                Some(window) => (
                    200,
                    json!({
                        "salt": crypto::b64e(&window.salt),
                        "base_currency": self.base_currency(),
                        "group": self.keys().map(|keys| keys.group_hint()),
                        "reads": PAYLOAD_VERSION,
                    }),
                ),
                None => (404, pairing_closed().body()),
            },
            ("POST", "/v1/pair") => self.pair(request),
            ("GET", "/v1/changes") => {
                let (peer, keys) = match self.authorized(request) {
                    Ok(signed) => signed,
                    Err(answer) => return answer,
                };
                let since = request
                    .query("since")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(0);
                let limit = request
                    .query("limit")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(PAGE_LIMIT)
                    .clamp(1, PAGE_LIMIT);
                let packed = request.query("packed").is_some();
                // From 0 the peer starts over (it joined, replaced its ledger or
                // lost a part of it): it gets its own versions back too, on the
                // pages after the first as well.
                let whole = since == 0 || request.query("whole").is_some();
                match self.serve_changes(&peer, &keys, since, limit, packed, whole) {
                    Ok(page) => (200, page),
                    Err(error) => self.refusal(error),
                }
            }
            ("POST", "/v1/ack") => {
                let (peer, keys) = match self.authorized(request) {
                    Ok(signed) => signed,
                    Err(answer) => return answer,
                };
                let Some(cursor) = serde_json::from_slice::<Value>(&request.body)
                    .ok()
                    .and_then(|body| body.get("cursor").and_then(Value::as_i64))
                else {
                    return (400, json!({"error": "bad ack"}));
                };
                let pass = Pass {
                    shared: self,
                    keys: &keys,
                };
                let marked = pass.step(|_| {
                    self.read(|engine| {
                        let cursor = cursor.min(engine.last_lseq()?);
                        engine.mark_sent(&peer, cursor)
                    })
                });
                match marked {
                    Ok(()) => (200, json!({"ok": true})),
                    Err(error) => self.refusal(error),
                }
            }
            ("POST", "/v1/notify") => {
                let (peer, _) = match self.authorized(request) {
                    Ok(signed) => signed,
                    Err(answer) => return answer,
                };
                let port = serde_json::from_slice::<Value>(&request.body)
                    .ok()
                    .and_then(|body| body.get("port").and_then(Value::as_u64))
                    .and_then(|port| u16::try_from(port).ok())
                    .unwrap_or(DEFAULT_PORT);
                // A signed notify means the peer has new changes: never drop it,
                // or an edit made within the throttle window would wait for
                // the next announcement. With automatic sync off the user
                // pulls with "Sync now".
                if self.auto.load(Ordering::SeqCst) {
                    self.background_pull(
                        peer,
                        format!("{peer_ip}:{port}"),
                        None,
                        Trigger::Notify,
                        Exchange::Pull,
                        false,
                    );
                }
                (200, json!({"ok": true}))
            }
            ("POST", "/v1/left") => match self.authorized(request) {
                Ok((peer, _)) => match self.forget_left(&peer) {
                    Ok(()) => (200, json!({"ok": true})),
                    Err(error) => self.refusal(error),
                },
                Err(answer) => answer,
            },
            ("GET", "/v1/push") => {
                let (peer, _) = match self.authorized(request) {
                    Ok(signed) => signed,
                    Err(answer) => return answer,
                };
                match self.read(|engine| engine.peer_cursor(&peer)) {
                    Ok(cursor) => (200, json!({"cursor": cursor})),
                    Err(error) => (500, error.body()),
                }
            }
            ("POST", "/v1/push") => {
                let (peer, keys) = match self.authorized(request) {
                    Ok(signed) => signed,
                    Err(answer) => return answer,
                };
                self.receive_push(&peer, &keys, &request.body)
            }
            _ => (404, json!({"error": "not found"})),
        }
    }

    /// The peer stopped its first load and is out of the group again. It says
    /// so only for itself, and only a device of the group can say it.
    fn forget_left(&self, peer: &str) -> P2pResult<()> {
        // An exchange with it that still runs would write it down once more.
        let peer_lock = self.peer_lock(peer);
        let _peer = lock(&peer_lock);
        {
            let _guard = lock(&self.sync_lock);
            SyncEngine::attach(&self.db_path)?.forget_peer(peer)?;
        }
        lock(&self.pins).remove(peer);
        lock(&self.seen_heads).remove(peer);
        lock(&self.backoff).remove(peer);
        lock(&self.outbound).remove(peer);
        lock(&self.inbound).remove(peer);
        self.drop_stage(peer);
        self.note_visit(peer, None);
        self.loading.forget_reached(peer);
        // Asked in between, it answered as a device of no group or its old one.
        self.drop_error_of(peer);
        Ok(())
    }

    /// Takes a join back: the ledger and its group are what they were.
    fn go_back(&self, held: &Held<'_>, copy: LedgerBefore, key: Option<Vec<u8>>) -> P2pResult<()> {
        // It must not read the ledger in the middle, nor keep what it knew.
        let mut reader = lock(&self.reader);
        *reader = None;
        let through = SyncEngine::attach(&self.db_path)?.last_lseq()?;
        copy.put_back()?;
        SyncEngine::attach(&self.db_path)?.renumber_after(through)?;
        self.group.go_back(held, key)?;
        drop(reader);
        self.forget_old_group();
        let pins = saved_pins(&SyncEngine::attach(&self.db_path)?)?;
        *lock(&self.pins) = pins;
        Ok(())
    }

    fn serve_changes(
        &self,
        peer: &str,
        keys: &GroupKeys,
        since: i64,
        limit: usize,
        packed: bool,
        whole: bool,
    ) -> P2pResult<Value> {
        let pass = Pass { shared: self, keys };
        pass.step(|_| {
            let engine = SyncEngine::attach(&self.db_path)?;
            engine.notice_older_copy(peer, since)?;
            engine.ingest()?;
            // The time of the request was checked (`authorized`).
            engine.clock_is_right()?;
            let echo_of = (!whole).then_some(peer);
            let (changes, has_more) = engine.changes_since(since, limit, echo_of)?;
            let next = changes.last().map_or(since, |change| change.lseq);
            // Asking from `since` means the peer holds everything before it.
            // The page itself counts as delivered only once the peer has
            // applied it: it asks for the next page, or acknowledges the last
            // one. Only the end of the feed is written down: a commit for
            // every page would make the peer wait for this device's disk.
            if has_more {
                self.loading.note_reached(peer, since);
            } else {
                engine.mark_sent(peer, since)?;
                self.loading.forget_reached(peer);
            }
            self.note_visit(peer, has_more.then_some(0));
            let mut sent = TableCounts::new();
            for change in &changes {
                if !change.hlc.ends_with("-skip") && !made_by(&change.hlc, peer) {
                    *sent.entry(change.table.clone()).or_default() += 1;
                }
            }
            self.note_inbound(&engine, peer, &TableCounts::new(), &sent, !has_more)?;
            let mut whole = None;
            let mut wire = Vec::new();
            if packed {
                whole = Some(transport::pack(keys, since, next, &changes)?);
            } else {
                wire = changes
                    .iter()
                    .map(|change| encrypt_change(keys, change))
                    .collect::<P2pResult<Vec<_>>>()?;
            }
            Ok(json!({
                "changes": wire,
                "packed": whole,
                "has_more": has_more,
                "next": next,
                "base_currency": engine.base_currency()?,
                "left": engine.left_after(next)?,
            }))
        })
    }

    /// Apply a page of changes a peer pushed from its own feed. The peer's
    /// cursor is the same one pulls use, so pushing and pulling never resend
    /// or skip anything between them.
    fn receive_push(&self, peer: &str, keys: &GroupKeys, body: &[u8]) -> (u16, Value) {
        let Ok(page) = serde_json::from_slice::<PushPage>(body) else {
            return (400, json!({"error": "bad push page"}));
        };
        if page.next < page.since
            || page
                .changes
                .iter()
                .any(|item| item.seq <= page.since || item.seq > page.next)
        {
            return (400, json!({"error": "bad push page"}));
        }
        let changes = match page
            .changes
            .iter()
            .map(|item| decrypt_change(keys, item))
            .collect::<P2pResult<Vec<_>>>()
        {
            Ok(changes) => changes,
            Err(error) => return (400, error.body()),
        };
        let since = page.since;
        let pushed_left = page.left;
        let page = Page {
            changes,
            next: page.next,
            // A build that does not say how much is left may send another.
            more: pushed_left != Some(0),
            base_currency: page.base_currency,
            // Such a build sends a push of its own for every few edits.
            left: Some(pushed_left.unwrap_or(0)),
        };
        self.note_visit(peer, pushed_left.filter(|left| *left > 0));
        let pass = Pass { shared: self, keys };
        let result = pass.step(|held| {
            let engine = SyncEngine::attach(&self.db_path)?;
            let cursor = engine.peer_cursor(peer)?;
            if cursor == 0
                && let Some(left) = pushed_left
            {
                return self.stage_push(&engine, held, peer, since, page, left);
            }
            // A build that does not say how much is left: nothing to wait for.
            self.drop_stage(peer);
            if since > cursor {
                return Ok((
                    409,
                    json!({"error": "push starts after the cursor", "cursor": cursor}),
                ));
            }
            let received = intake::accept(&engine, held, &PeerPlace(peer), &page)?;
            self.changes_received
                .fetch_add(total(&received), Ordering::SeqCst);
            self.note_inbound(&engine, peer, &received, &TableCounts::new(), true)?;
            Ok((200, json!({"cursor": engine.peer_cursor(peer)?})))
        });
        result.unwrap_or_else(|error| self.refusal(error))
    }

    /// A page of a feed this device takes from its start. The pages wait in
    /// memory for the last one and go into the ledger together; the cursor
    /// answered is that of the pages here, while the saved one stays at 0, so a
    /// peer that starts again after a break sends all of them again.
    fn stage_push(
        &self,
        engine: &SyncEngine,
        held: &Held<'_>,
        peer: &str,
        since: i64,
        page: Page,
        left: u64,
    ) -> P2pResult<(u16, Value)> {
        transport::check_base_currency(
            engine.base_currency()?.as_deref(),
            page.base_currency.as_deref(),
        )?;
        let next = page.next;
        let mut stage = match lock(&self.stages).remove(peer) {
            Some(stage) if since > 0 || stage.next == 0 => stage,
            given_up => {
                if let Some(stage) = given_up {
                    self.loading.end(stage.owner);
                }
                Stage::new(self.loading.owner())
            }
        };
        if stage.next != since {
            // Lost with a restart, or a page sent twice: from the start again.
            return Ok((
                409,
                json!({"error": "push starts after the cursor", "cursor": 0}),
            ));
        }
        stage.fetched += page.changes.len() as u64;
        stage.load.add(page.changes)?;
        stage.next = next;
        stage.at = Instant::now();
        self.loading
            .show(stage.owner, loading::fetched(stage.fetched, Some(left)));
        if left > 0 {
            lock(&self.stages).insert(peer.to_owned(), stage);
            return Ok((200, json!({"cursor": next})));
        }
        let received = intake::accept_load(
            engine,
            held,
            &PeerPlace(peer),
            &stage.load,
            stage.next,
            &|percent| {
                self.loading.show(stage.owner, percent);
                Ok(())
            },
        );
        self.loading.end(stage.owner);
        let received = received?;
        self.changes_received
            .fetch_add(total(&received), Ordering::SeqCst);
        self.note_inbound(engine, peer, &received, &TableCounts::new(), true)?;
        Ok((200, json!({"cursor": engine.peer_cursor(peer)?})))
    }

    fn expect_load(&self, peer: &str) {
        let stage = Stage::new(self.loading.owner());
        self.loading.show(stage.owner, None);
        lock(&self.stages).insert(peer.to_owned(), stage);
    }

    fn drop_stage(&self, peer: &str) {
        if let Some(stage) = lock(&self.stages).remove(peer) {
            self.loading.end(stage.owner);
        }
    }

    fn receives_load(&self, peer: &str) -> bool {
        let Some(silent) = lock(&self.stages)
            .get(peer)
            .map(|stage| stage.at.elapsed() >= STAGE_SILENCE)
        else {
            return false;
        };
        if silent {
            self.drop_stage(peer);
        }
        !silent
    }

    /// A paired peer connected to this device: remember when, and add what
    /// it carried to its current exchange. `save`: the pages so far go into the
    /// ledger, not only into memory.
    fn note_inbound(
        &self,
        engine: &SyncEngine,
        peer: &str,
        received: &TableCounts,
        sent: &TableCounts,
        save: bool,
    ) -> P2pResult<()> {
        let counts = {
            let mut inbound = lock(&self.inbound);
            let session = inbound
                .entry(peer.to_owned())
                .or_insert_with(|| InboundSession {
                    at: Instant::now(),
                    counts: Exchanged::default(),
                });
            if session.at.elapsed() > INBOUND_SESSION {
                session.counts = Exchanged::default();
            }
            session.at = Instant::now();
            for (table, count) in received {
                *session.counts.received.entry(table.clone()).or_default() += count;
            }
            for (table, count) in sent {
                *session.counts.sent.entry(table.clone()).or_default() += count;
            }
            session.counts.clone()
        };
        if save {
            engine.save_exchange(peer, &counts.received, &counts.sent)?;
        }
        Ok(())
    }

    fn reach(&self, device_id: &str) -> Reach {
        let heard = lock(&self.nearby)
            .get(device_id)
            .is_some_and(|seen| seen.at.elapsed() < NEARBY_TTL);
        let answered = lock(&self.outbound)
            .get(device_id)
            .is_some_and(|(at, ok)| *ok && at.elapsed() < INBOUND_WINDOW);
        if heard || answered || lock(&self.talking).contains(device_id) {
            return Reach::Direct;
        }
        let came = lock(&self.inbound)
            .get(device_id)
            .is_some_and(|session| session.at.elapsed() < INBOUND_WINDOW);
        if came { Reach::Inbound } else { Reach::Offline }
    }

    fn pair(&self, request: &http::Request) -> (u16, Value) {
        let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
        let mut pairing = lock(&self.pairing);
        let Some(window) = pairing.as_mut().filter(|window| window.is_open()) else {
            return (404, pairing_closed().body());
        };
        let Some(group_key) = self.group.key() else {
            return (404, pairing_closed().body());
        };
        let peer_id = body.get("device_id").and_then(Value::as_str).unwrap_or("");
        let proof = body.get("proof").and_then(Value::as_str).unwrap_or("");
        // Only a real guess (a device id and a proof) spends one of the attempts:
        // empty or malformed requests must not close the window for everyone.
        if peer_id.is_empty() || proof.is_empty() {
            return (400, json!({"error": "device_id and proof are required"}));
        }
        // The proof binds both certificates: this device's as the guest saw
        // it, and the guest's own, which is pinned on success.
        let guest_cert = body.get("cert").and_then(Value::as_str).unwrap_or("");
        if guest_cert.is_empty() {
            return (400, json!({"error": "cert is required"}));
        }
        // A build from before profiles would exchange this ledger as its first
        // one. The words it knows for this ask to update both devices.
        let ledger = self.group.ledger();
        if !ledger.is_empty() && body.get("ledgers") != Some(&Value::Bool(true)) {
            return (
                409,
                ErrorCode::Insecure
                    .because("this ledger needs a newer Ledgera: update it on both devices")
                    .body(),
            );
        }
        if let Some(refusal) = self.too_new_for(said_to_read(body.get("reads"))) {
            return (409, refusal);
        }
        // A ledger in another base currency cannot join: its amounts would be
        // read in this one. Refused before the guess spends an attempt.
        let guest_base = body.get("base_currency").and_then(Value::as_str);
        if let Err(error) =
            transport::check_base_currency(self.base_currency().as_deref(), guest_base)
        {
            return (409, error.body());
        }
        window.attempts += 1;
        let Ok(key) = crypto::pairing_key(&window.code, &window.salt, self.fast_kdf) else {
            return (500, json!({"error": "pairing failed"}));
        };
        let valid = crypto::verify_pairing_proof_tls(
            &key,
            peer_id,
            self.identity.fingerprint(),
            guest_cert,
            proof,
        );
        if !valid {
            return (
                403,
                json!({"error": "wrong code", "code": ErrorCode::WrongCode, "attempts_left": PAIRING_MAX_ATTEMPTS.saturating_sub(window.attempts)}),
            );
        }
        let Ok(wrapped) = crypto::wrap_group_key(&key, &group_key) else {
            return (500, json!({"error": "pairing failed"}));
        };
        let wrapped_ledger = if ledger.is_empty() {
            None
        } else if let Ok(wrapped) = crypto::wrap_ledger_number(&key, &ledger) {
            Some(wrapped)
        } else {
            return (500, json!({"error": "pairing failed"}));
        };
        *pairing = None; // one device per code
        drop(pairing);
        let name = body.get("name").and_then(Value::as_str).unwrap_or("");
        if let Ok(engine) = SyncEngine::attach(&self.db_path) {
            let _ = engine.save_peer(peer_id, Some(name), None, None);
            let _ = self.save_pin(&engine, peer_id, guest_cert);
        }
        (
            200,
            json!({"wrapped_key": wrapped, "wrapped_ledger": wrapped_ledger,
                "device_id": self.device_id, "name": self.name,
                "past": self.group.past_keys()}),
        )
    }

    fn on_announcement(self: &Arc<Self>, announcement: Announcement, ip: String) {
        let keys = self.keys();
        if !self.trust_announcement(&announcement, keys.as_ref()) {
            return;
        }
        let address = format!("{ip}:{}", announcement.port);
        let same_group = keys.is_some_and(|keys| {
            !announcement.group.is_empty() && keys.group_hint() == announcement.group
        });
        let device_id = announcement.device_id.clone();
        let name = announcement.name.clone();
        let head = announcement.head;
        let known = same_group || lock(&self.pins).contains_key(&device_id);
        let previous = {
            let mut nearby = lock(&self.nearby);
            if !known && !nearby.contains_key(&device_id) {
                nearby.retain(|_, seen| seen.known || seen.at.elapsed() < NEARBY_TTL);
                if nearby.values().filter(|seen| !seen.known).count() >= MAX_NEARBY_STRANGERS {
                    return;
                }
            }
            nearby.insert(
                device_id.clone(),
                Seen {
                    announcement,
                    address: address.clone(),
                    at: Instant::now(),
                    known,
                },
            )
        };
        if !same_group || !self.auto.load(Ordering::SeqCst) {
            return;
        }
        let returned = previous.is_none_or(|seen| seen.at.elapsed() >= PEER_RETURN_SILENCE);
        // A build without `head` sends 0: exchange on every announcement, as before.
        let news = head == 0
            || lock(&self.seen_heads)
                .get(&device_id)
                .is_none_or(|seen| head > *seen);
        let trigger = if returned {
            Trigger::PeerReturned(head)
        } else if news {
            Trigger::Announcement(head)
        } else {
            return;
        };
        self.background_pull(
            device_id,
            address,
            Some(name),
            trigger,
            Exchange::Background,
            false,
        );
    }

    /// Exchanges with a peer on a worker thread. Announcements and visits are
    /// throttled per peer, and a peer whose last exchanges failed waits out
    /// its backoff (see [`Trigger`]).
    /// `probe` (a remembered address nobody announced): connect briefly first
    /// and stay quiet when it does not answer, since it may be away or reach
    /// this device only from its side.
    fn background_pull(
        self: &Arc<Self>,
        device_id: String,
        address: String,
        name: Option<String>,
        trigger: Trigger,
        exchange: Exchange,
        probe: bool,
    ) {
        let head = match trigger {
            Trigger::Announcement(head) | Trigger::PeerReturned(head) => Some(head),
            _ => None,
        };
        match trigger {
            Trigger::PeerReturned(_) => {
                lock(&self.backoff).remove(&device_id);
            }
            Trigger::Announcement(_) | Trigger::LocalChange | Trigger::Visit => {
                let waiting = lock(&self.backoff)
                    .get(&device_id)
                    .is_some_and(|(_, until)| Instant::now() < *until);
                if waiting {
                    return;
                }
            }
            Trigger::Notify => {}
        }
        {
            let mut last = lock(&self.last_pull);
            if matches!(trigger, Trigger::Announcement(_) | Trigger::Visit)
                && last
                    .get(&device_id)
                    .is_some_and(|at| at.elapsed() < BACKGROUND_PULL_INTERVAL)
            {
                return;
            }
            last.insert(device_id.clone(), Instant::now());
        }
        if self.stopping() {
            return;
        }
        self.exchanges.fetch_add(1, Ordering::SeqCst);
        let shared = Arc::clone(self);
        let spawned = thread::Builder::new()
            .name("ledgera-sync-pull".into())
            .spawn(move || {
                if probe && !answers(&address) {
                    shared.note_outbound(&device_id, false);
                    shared.back_off(&device_id);
                    return;
                }
                let result = shared.sync_with(&device_id, &address, name.as_deref(), exchange);
                if shared.stopping()
                    || result
                        .as_ref()
                        .is_err_and(|error| error.code == ErrorCode::PeerBusy)
                {
                    return;
                }
                if result.is_ok() {
                    lock(&shared.backoff).remove(&device_id);
                    if let Some(head) = head {
                        lock(&shared.seen_heads).insert(device_id.clone(), head);
                    }
                } else {
                    shared.back_off(&device_id);
                }
                let leads_here = result
                    .as_ref()
                    .is_err_and(|error| error.code == ErrorCode::SelfAddress);
                if !(leads_here || probe && result.is_err()) {
                    shared.set_error_of(&device_id, result.err());
                }
            });
        if let Ok(handle) = spawned {
            let mut workers = lock(&self.workers);
            workers.retain(|worker| !worker.is_finished());
            workers.push(handle);
        }
    }

    /// One more failed background exchange: wait the next step before trying again.
    fn back_off(&self, device_id: &str) {
        let mut backoff = lock(&self.backoff);
        let failures = backoff.get(device_id).map_or(0, |(count, _)| *count);
        let pause = BACKOFF_STEPS[failures.min(BACKOFF_STEPS.len() - 1)];
        backoff.insert(device_id.to_owned(), (failures + 1, Instant::now() + pause));
    }

    fn note_outbound(&self, device_id: &str, ok: bool) {
        lock(&self.outbound).insert(device_id.to_owned(), (Instant::now(), ok));
    }

    /// Exchange in the background with every paired peer. `all`: also the
    /// ones heard in announcements (after a local edit); otherwise only the
    /// peers announcements do not bring (the periodic visit).
    fn exchange_with_peers(self: &Arc<Self>, all: bool) {
        if self.keys().is_none() {
            return;
        }
        let Ok(peers) = self.read(SyncEngine::peers) else {
            return;
        };
        let heard: HashMap<String, String> = lock(&self.nearby)
            .iter()
            .filter(|(_, seen)| seen.at.elapsed() < HEARD_RECENTLY)
            .map(|(id, seen)| (id.clone(), seen.address.clone()))
            .collect();
        for peer in peers {
            match heard.get(&peer.device_id) {
                Some(address) if all => self.background_pull(
                    peer.device_id,
                    address.clone(),
                    None,
                    Trigger::LocalChange,
                    Exchange::Background,
                    false,
                ),
                Some(_) => {}
                None if !peer.address.is_empty() => self.background_pull(
                    peer.device_id,
                    peer.address,
                    None,
                    if all {
                        Trigger::LocalChange
                    } else {
                        Trigger::Visit
                    },
                    Exchange::Background,
                    true,
                ),
                None => {}
            }
        }
    }

    /// Runs until stop: sends local edits shortly after they are made, and
    /// visits peers that announcements do not bring.
    fn tick(self: &Arc<Self>, auto_interval: Option<Duration>, push_delay: Option<Duration>) {
        let mut last_visit = Instant::now();
        let mut edits_since: Option<Instant> = None;
        let mut last_check = Instant::now();
        while !self.stopping() {
            thread::sleep(Duration::from_millis(100));
            if last_check.elapsed() < Duration::from_millis(500) {
                continue;
            }
            last_check = Instant::now();
            if !self.auto.load(Ordering::SeqCst) {
                // Edits made while off wait for "Sync now" or for turning it on.
                edits_since = None;
                last_visit = Instant::now();
                continue;
            }
            if let Some(delay) = push_delay {
                let edits = self.read(SyncEngine::unsent_edits).unwrap_or(0);
                if edits == 0 {
                    edits_since = None;
                } else if edits_since.is_none() {
                    edits_since = Some(Instant::now());
                } else if edits_since.is_some_and(|since| since.elapsed() >= delay) {
                    edits_since = None;
                    let ingested = {
                        let _guard = lock(&self.sync_lock);
                        SyncEngine::attach(&self.db_path).and_then(|engine| engine.ingest())
                    };
                    if ingested.is_ok() {
                        self.exchange_with_peers(true);
                        last_visit = Instant::now();
                    }
                }
            }
            if let Some(interval) = auto_interval
                && last_visit.elapsed() >= interval
            {
                last_visit = Instant::now();
                self.exchange_with_peers(false);
            }
        }
    }

    fn stopping(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn sync_with(
        &self,
        device_id: &str,
        address: &str,
        name: Option<&str>,
        exchange: Exchange,
    ) -> P2pResult<Exchanged> {
        // One exchange per peer at a time. The user's and a notify's wait for
        // a running one (a notify carries news it may have missed); a
        // background one is simply not needed while another runs.
        let peer_lock = self.peer_lock(device_id);
        let _peer = match exchange {
            Exchange::Manual | Exchange::Give | Exchange::Pull => lock(&peer_lock),
            // The peer is sending its whole ledger here: the same one is not
            // fetched a second time.
            Exchange::Background if self.receives_load(device_id) => return Err(peer_busy()),
            Exchange::Background => match peer_lock.try_lock() {
                Ok(guard) => guard,
                Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => return Err(peer_busy()),
            },
        };
        self.sync_locked(device_id, address, name, exchange)
    }

    fn peer_lock(&self, device_id: &str) -> Arc<Mutex<()>> {
        Arc::clone(
            lock(&self.peer_locks)
                .entry(device_id.to_owned())
                .or_default(),
        )
    }

    /// [`Shared::sync_with`] for a caller that holds the lock of this peer.
    fn sync_locked(
        &self,
        device_id: &str,
        address: &str,
        name: Option<&str>,
        exchange: Exchange,
    ) -> P2pResult<Exchanged> {
        self.active.fetch_add(1, Ordering::SeqCst);
        let result = self.exchange(device_id, address, name, exchange);
        self.active.fetch_sub(1, Ordering::SeqCst);
        lock(&self.talking).remove(device_id);
        self.loading.forget_reached(device_id);
        if result.is_ok() {
            self.last_sync_s.store(transport::now_s(), Ordering::SeqCst);
        }
        if !self.stopping() {
            self.note_outbound(device_id, result.is_ok());
        }
        result
    }

    fn exchange(
        &self,
        device_id: &str,
        address: &str,
        name: Option<&str>,
        exchange: Exchange,
    ) -> P2pResult<Exchanged> {
        let mut renumbered = false;
        let first = self.exchange_as(device_id, address, name, exchange, &mut renumbered);
        if first.is_err() && renumbered && self.group.ledger().is_empty() {
            self.group.renumber(&lock(&self.sync_lock))?;
            return self.exchange_as(device_id, address, name, exchange, &mut renumbered);
        }
        first
    }

    /// `renumbered`: the peer has the group's ledger under a number.
    fn exchange_as(
        &self,
        device_id: &str,
        address: &str,
        name: Option<&str>,
        exchange: Exchange,
        renumbered: &mut bool,
    ) -> P2pResult<Exchanged> {
        if self.stopping() {
            return Err(intake::stopped());
        }
        let keys = self
            .keys()
            .ok_or_else(|| ErrorCode::NotPaired.because("this device is not paired yet"))?;
        let client = PeerClient::new(address, &self.device_id, Some(keys.clone()))
            .for_ledger(self.group.ledger())
            .with_cert(self.pin(device_id));
        // The sync lock covers only work on this ledger, never a request to
        // the peer: two devices exchanging with each other at the same time
        // (an edit on both, an announcement and its reply) would otherwise
        // each hold its own lock while waiting for the other's, until the
        // 15 s timeout.
        let engine = SyncEngine::attach(&self.db_path)?;
        let pass = Pass {
            shared: self,
            keys: &keys,
        };
        let mut done = Exchanged::default();
        let expected = client.expect_device(device_id);
        *renumbered = client.told_renumbered();
        if expected.is_err() && client.cert().as_deref() == Some(self.identity.fingerprint()) {
            // A guest behind NAT on this computer is heard from its address.
            // Only the guest can begin an exchange then.
            pass.step(|_| engine.forget_address(device_id, address))?;
            return Err(own_address());
        }
        expected?;
        lock(&self.talking).insert(device_id.to_owned());
        let track = self.loading.track(exchange == Exchange::Manual);
        let pulled = transport::pull_counted(
            &engine,
            &client,
            device_id,
            &keys,
            &pass,
            (exchange != Exchange::Give).then_some(&track),
            &mut done.received,
        );
        drop(track);
        self.changes_received
            .fetch_add(total(&done.received), Ordering::SeqCst);
        *renumbered = client.told_renumbered();
        let brought = pulled?;
        pass.step(|_| {
            // Only an address that answered with this group's signature is
            // remembered: a forged announcement cannot redirect a peer. The
            // same goes for its certificate, vouched for by the group.
            engine.save_peer(device_id, name, None, Some(address))?;
            if let Some(cert) = client.cert() {
                self.save_pin(&engine, device_id, &cert)?;
            }
            if exchange == Exchange::Pull {
                engine.save_exchange(device_id, &done.received, &done.sent)?;
            }
            Ok(())
        })?;
        if exchange == Exchange::Pull {
            return Ok(done);
        }
        let track = self.loading.track(false);
        let pushed = transport::push_counted(
            &engine,
            &client,
            &keys,
            Some(device_id),
            &brought,
            &pass,
            Some(&track),
        )?;
        let cursor = match pushed {
            Some(report) => {
                done.sent = report.sent;
                Some(report.cursor)
            }
            None => {
                if exchange != Exchange::Background {
                    client.notify(self.port.load(Ordering::SeqCst))?;
                }
                None
            }
        };
        pass.step(|_| {
            if let Some(cursor) = cursor {
                engine.mark_sent(device_id, cursor)?;
            }
            engine.save_exchange(device_id, &done.received, &done.sent)
        })?;
        Ok(done)
    }
}

fn saved_pins(engine: &SyncEngine) -> P2pResult<HashMap<String, String>> {
    Ok(engine
        .peers()?
        .into_iter()
        .filter(|peer| !peer.cert.is_empty())
        .map(|peer| (peer.device_id, peer.cert))
        .collect())
}

/// Whether something accepts connections at this address, within a short time.
fn answers(address: &str) -> bool {
    address
        .to_socket_addrs()
        .ok()
        .and_then(|mut addresses| addresses.next())
        .is_some_and(|socket| TcpStream::connect_timeout(&socket, PROBE_TIMEOUT).is_ok())
}

/// A background exchange found another exchange with the same peer running.
fn peer_busy() -> SyncError {
    ErrorCode::PeerBusy.because("an exchange with this device is already running")
}

/// The other device is to take the ledger of this one, which needs `needs`.
fn check_peer_reads(reads: i64, needs: i64) -> P2pResult<()> {
    if reads < needs {
        return Err(ErrorCode::PeerOutdated
            .because("the other device runs an older Ledgera: update it there"));
    }
    Ok(())
}

/// Sent with a 401 when the signature is valid but the device clocks differ.
fn clock_skew() -> SyncError {
    ErrorCode::ClockSkew.because(
        "device clocks differ by more than 5 minutes; set the correct time on both devices",
    )
}

pub struct P2pService {
    shared: Arc<Shared>,
    server: Mutex<Option<JoinHandle<()>>>,
    ticker: Mutex<Option<JoinHandle<()>>>,
    discovery: Mutex<Option<Discovery>>,
}

fn decode_group_key(value: Option<&str>) -> P2pResult<Option<Vec<u8>>> {
    match value.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(None),
        Some(text) => {
            let key = crypto::b64d(text)?;
            if key.len() != KEY_BYTES {
                return Err("stored sync key is damaged".into());
            }
            Ok(Some(key))
        }
    }
}

impl P2pService {
    pub fn start(config: P2pConfig) -> P2pResult<Self> {
        let group_key = decode_group_key(config.group_key.as_deref())?;
        forget_ledger_before(&config.db_path);
        let mut engine = SyncEngine::open(&config.db_path)?;
        if let Some(install_id) = config.install_id.as_deref()
            && engine.claim_install(install_id)?
        {
            // The device id is read when the engine opens.
            engine = SyncEngine::open(&config.db_path)?;
        }
        let device_id = engine.device_id().to_owned();
        let identity = Identity::load_or_create(engine.connection())?;
        let tls = identity.server_config()?;
        let pins = saved_pins(&engine)?;
        let group = Group::open(&config.db_path, &engine, group_key)?;
        drop(engine);
        let listener = TcpListener::bind(("0.0.0.0", config.port))
            .or_else(|_| TcpListener::bind(("0.0.0.0", 0)))
            .map_err(|error| {
                ErrorCode::PortBusy.because(format!("cannot start the sync server: {error}"))
            })?;
        listener
            .set_nonblocking(true)
            .map_err(|error| error.to_string())?;
        let port = listener
            .local_addr()
            .map_err(|error| error.to_string())?
            .port();
        let shared = Arc::new(Shared {
            db_path: config.db_path,
            device_id,
            name: config.device_name,
            identity,
            tls,
            pins: Mutex::new(pins),
            port: AtomicU16::new(port),
            fast_kdf: config.fast_pairing_kdf,
            group,
            pairing: Mutex::new(None),
            desk: Mutex::new(Desk::default()),
            asking: Mutex::new(None),
            given: Mutex::new(None),
            nonces: Mutex::new(HashMap::new()),
            nearby: Mutex::new(HashMap::new()),
            announce_ts: Mutex::new(HashMap::new()),
            connections: Mutex::new(HashMap::new()),
            last_pull: Mutex::new(HashMap::new()),
            inbound: Mutex::new(HashMap::new()),
            outbound: Mutex::new(HashMap::new()),
            last_error: Mutex::new(None),
            blamed: Mutex::new(None),
            visiting: Mutex::new(HashMap::new()),
            changes_received: AtomicU64::new(0),
            auto: AtomicBool::new(config.auto_sync),
            seen_heads: Mutex::new(HashMap::new()),
            backoff: Mutex::new(HashMap::new()),
            active: AtomicUsize::new(0),
            talking: Mutex::new(HashSet::new()),
            last_sync_s: AtomicI64::new(0),
            exchanges: AtomicU64::new(0),
            sync_lock: Mutex::new(()),
            peer_locks: Mutex::new(HashMap::new()),
            reader: Mutex::new(None),
            stages: Mutex::new(HashMap::new()),
            loading: Loading::default(),
            stop: AtomicBool::new(false),
            workers: Mutex::new(Vec::new()),
        });
        let server_shared = Arc::clone(&shared);
        let server = thread::Builder::new()
            .name("ledgera-sync-server".into())
            .spawn(move || serve(listener, server_shared))
            .map_err(|error| error.to_string())?;
        let ticker_shared = Arc::clone(&shared);
        let auto_interval = (config.auto_exchange_interval_ms > 0)
            .then(|| Duration::from_millis(config.auto_exchange_interval_ms));
        let push_delay =
            (config.push_delay_ms > 0).then(|| Duration::from_millis(config.push_delay_ms));
        let ticker = if auto_interval.is_some() || push_delay.is_some() {
            Some(
                thread::Builder::new()
                    .name("ledgera-sync-tick".into())
                    .spawn(move || ticker_shared.tick(auto_interval, push_delay))
                    .map_err(|error| error.to_string())?,
            )
        } else {
            None
        };
        let service = Self {
            shared,
            server: Mutex::new(Some(server)),
            ticker: Mutex::new(ticker),
            discovery: Mutex::new(None),
        };
        if config.discovery {
            let describe_shared = Arc::clone(&service.shared);
            let describe: Describe = Arc::new(move || describe_shared.announcement());
            let peer_shared = Arc::clone(&service.shared);
            let on_peer: OnPeer =
                Arc::new(move |announcement, ip| peer_shared.on_announcement(announcement, ip));
            match Discovery::start(config.discovery_port, describe, on_peer) {
                Ok(discovery) => *lock(&service.discovery) = Some(discovery),
                // No multicast on this network: syncing by address still works.
                Err(error) => service.shared.set_error(Some(error)),
            }
        }
        Ok(service)
    }

    /// The app is in front of the person again, after the system may have paused it or changed its
    /// network: finds the peers and exchanges now, not after the pauses of earlier failures.
    pub fn wake(&self) {
        lock(&self.shared.backoff).clear();
        if let Some(discovery) = lock(&self.discovery).as_ref() {
            discovery.wake();
        }
        if self.shared.auto.load(Ordering::SeqCst) {
            self.shared.exchange_with_peers(true);
        }
    }

    /// Stop the server, discovery and background pulls, and wait for them.
    /// Calls already running on other threads end with "sync is stopped" at
    /// their next step; the service cannot be started again.
    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(discovery) = lock(&self.discovery).take() {
            discovery.stop();
        }
        if let Some(server) = lock(&self.server).take() {
            let _ = server.join();
        }
        if let Some(ticker) = lock(&self.ticker).take() {
            let _ = ticker.join();
        }
        let workers = std::mem::take(&mut *lock(&self.shared.workers));
        for worker in workers {
            let _ = worker.join();
        }
        // An exchange the person started runs on another thread: its current
        // page is waited for, and it writes no other.
        drop(lock(&self.shared.sync_lock));
        // Close the kept connection with the service (status reads after
        // this open it again).
        *lock(&self.shared.reader) = None;
    }

    pub fn port(&self) -> u16 {
        self.shared.port.load(Ordering::SeqCst)
    }

    pub fn device_id(&self) -> &str {
        &self.shared.device_id
    }

    fn has_peers(&self) -> bool {
        self.shared
            .read(SyncEngine::peers)
            .is_ok_and(|peers| !peers.is_empty())
    }

    pub fn status(&self) -> P2pStatus {
        let pairing = lock(&self.shared.pairing).clone();
        let open = pairing.as_ref().filter(|window| window.is_open());
        let (pending, clock_ahead) = self
            .shared
            .read(SyncEngine::pending_summary)
            .unwrap_or((0, 0));
        let visited = self.shared.visited();
        P2pStatus {
            running: lock(&self.server).is_some(),
            device_id: self.shared.device_id.clone(),
            device_name: self.shared.name.clone(),
            port: self.port(),
            // Showing a code creates the group key; the device counts as paired
            // only once another device has actually joined or been joined.
            paired: self.shared.group.key().is_some() && self.has_peers(),
            pairing_open: open.is_some(),
            pairing_expires_in_s: open.map_or(0, |window| {
                window
                    .expires_at
                    .saturating_duration_since(Instant::now())
                    .as_secs()
            }),
            discovery_active: lock(&self.discovery).is_some(),
            last_error: lock(&self.shared.last_error).clone(),
            changes_received: self.shared.changes_received.load(Ordering::SeqCst),
            cert_fingerprint: self.shared.identity.fingerprint().to_owned(),
            ledger: self.shared.group.ledger(),
            base_currency: self.shared.base_currency(),
            auto_sync: self.shared.auto.load(Ordering::SeqCst),
            syncing: self.shared.active.load(Ordering::SeqCst) > 0 || visited.is_some(),
            syncing_left: self.shared.loading.left().max(visited.unwrap_or(0)),
            last_sync_s: self.shared.last_sync_s.load(Ordering::SeqCst),
            pending_changes: u64::try_from(pending).unwrap_or(0),
            pending_clock_ahead: u64::try_from(clock_ahead).unwrap_or(0),
        }
    }

    /// Turn automatic exchanges on or off while running.
    pub fn set_auto_sync(&self, enabled: bool) {
        self.shared.auto.store(enabled, Ordering::SeqCst);
    }

    /// Feeds an announcement as if heard on the network (tests without multicast).
    #[doc(hidden)]
    pub fn hear(&self, announcement: Announcement, ip: &str) {
        self.shared.on_announcement(announcement, ip.to_owned());
    }

    /// Background exchanges started so far (tests).
    #[doc(hidden)]
    pub fn background_exchanges(&self) -> u64 {
        self.shared.exchanges.load(Ordering::SeqCst)
    }

    /// Failed automatic attempts in a row with a peer (tests).
    #[doc(hidden)]
    pub fn failed_attempts(&self, device_id: &str) -> usize {
        lock(&self.shared.backoff)
            .get(device_id)
            .map_or(0, |(count, _)| *count)
    }

    /// This device's announcement as it would go out now.
    pub fn announcement(&self) -> Announcement {
        self.shared.announcement()
    }

    /// Signs an edited announcement with this device's group key, stamped
    /// later than the one it was made from (tests of announcement handling).
    #[doc(hidden)]
    pub fn sign(&self, mut announcement: Announcement) -> Announcement {
        announcement.ts = now_ms().max(announcement.ts + 1);
        announcement.sig = self
            .shared
            .keys()
            .map(|keys| keys.sign_announcement(&announcement.signed_text()))
            .unwrap_or_default();
        announcement
    }

    /// On the device that already syncs: start accepting one new device.
    /// Show the returned code on screen; store the returned key.
    pub fn open_pairing(&self) -> P2pResult<PairingInfo> {
        let group_key = self.shared.group.start()?;
        let code = crypto::new_pairing_code();
        *lock(&self.shared.pairing) = Some(PairingWindow {
            code: code.clone(),
            salt: crypto::random_bytes::<16>(),
            expires_at: Instant::now() + PAIRING_TTL,
            attempts: 0,
        });
        if let Some(discovery) = lock(&self.discovery).as_ref() {
            discovery.announce();
        }
        Ok(PairingInfo {
            code,
            expires_in_s: PAIRING_TTL.as_secs(),
            group_key: crypto::b64e(&group_key),
            fingerprint: tls::short_fingerprint(self.shared.identity.fingerprint()),
        })
    }

    /// Starts a group of this device's own, though the cloud account may have
    /// other devices (they are lost, or this is its first one). Returns the
    /// group key (base64); in a group already, that group's.
    pub fn start_group(&self) -> P2pResult<String> {
        let held = lock(&self.shared.sync_lock);
        let key = self.shared.group.start_anew(&held)?;
        Ok(crypto::b64e(&key))
    }

    pub fn close_pairing(&self) {
        *lock(&self.shared.pairing) = None;
    }

    /// The other ledgers of this installation: joining a group one of them is
    /// in fails with [`ErrorCode::LedgerElsewhere`].
    pub fn know_others(&self, others: Vec<OtherLedger>) {
        self.shared.group.know_others(others);
    }

    /// The id of the ledger that was in the way of the last join.
    pub fn elsewhere(&self) -> Option<String> {
        self.shared.group.elsewhere()
    }

    /// Enters the group of a copy the recovery key opened. The others are
    /// asked for the ledger once it is in the cloud.
    pub fn enter_saved(&self, saved: &SavedLedger) -> P2pResult<()> {
        self.host_link()
            .enter_group(&saved.group_key, saved.base.as_deref(), false, &[], None, &saved.ledger)?;
        let engine = SyncEngine::attach(&self.shared.db_path)?;
        let _held = lock(&self.shared.sync_lock);
        crate::relay::position::ask_for_all(&engine)
    }

    /// On the new device: join the group of the device at `address`.
    ///
    /// An empty code means the device at `address` is already paired: its
    /// address is checked and remembered, and the two exchange changes. This
    /// is how a device reaches a peer that cannot be found by discovery, such
    /// as a virtual machine behind NAT with a forwarded port (`127.0.0.1:53320`).
    pub fn join(&self, address: &str, code: &str) -> P2pResult<JoinResult> {
        self.join_group(address, code, false)
    }

    /// Joins the group, replacing this ledger's entries with the group's: a
    /// JSON backup of them is saved first next to the ledger, in `backups/`
    /// (its path is in the result). Only after the code was accepted.
    pub fn join_replacing(&self, address: &str, code: &str) -> P2pResult<JoinResult> {
        if code.trim().is_empty() {
            return Err("enter the pairing code to replace this ledger with a group's".into());
        }
        self.join_group(address, code, true)
    }

    fn join_group(&self, address: &str, code: &str, replace: bool) -> P2pResult<JoinResult> {
        if code.trim().is_empty() {
            return self.connect_paired(address);
        }
        let client = PeerClient::new(address, &self.shared.device_id, None);
        // Amounts are stored in the ledger's base currency, so the group's
        // must be this device's too. An empty ledger takes the group's; one
        // with entries in another currency cannot join (checked before the
        // code is tried, so no attempt is spent).
        let opening = client.pairing_opening();
        // Checked before the answer: this device shows no code of its own, so
        // the error would blame the other device for that.
        if client.cert().as_deref() == Some(self.shared.identity.fingerprint()) {
            return Err(own_address());
        }
        let opening = opening?;
        if let Some(hint) = &opening.group {
            self.shared.group.check_hint(hint)?;
        }
        // Its own entries go to the host, unless the group's replace them.
        if !replace && let Some(reads) = opening.reads {
            check_peer_reads(reads, self.shared.read(SyncEngine::needs_version)?)?;
        }
        let local_base = self.shared.base_currency();
        let adopt = self.shared.group.check_base(
            local_base.as_deref(),
            opening.base_currency.as_deref(),
            replace,
        )?;
        let answer = client.pair_with(
            &opening,
            code,
            &self.shared.name,
            self.shared.identity.fingerprint(),
            self.shared.fast_kdf,
            // An empty ledger about to take the group's currency must not be
            // refused by the host for its current one.
            adopt.as_deref().or(local_base.as_deref()),
        )?;
        self.settle(answer, adopt.as_deref(), replace, address)
    }

    /// Enters the group of a device that gave its key, and exchanges with it.
    fn settle(
        &self,
        answer: transport::PairAnswer,
        adopt: Option<&str>,
        replace: bool,
        address: &str,
    ) -> P2pResult<JoinResult> {
        // From before the group is entered until the load is over or taken back:
        // an announcement of the host heard in between would otherwise begin
        // the load as a background one, which "Cancel" is not about.
        let peer_lock = self.shared.peer_lock(&answer.device_id);
        let _peer = lock(&peer_lock);
        self.shared.loading.begin();
        let entered;
        let before;
        {
            let held = lock(&self.shared.sync_lock);
            // What is saved after the copy was made is not in it.
            let _writes = hold_ledger_writes();
            let key = self.shared.group.key();
            // Without room for a copy the device joins all the same.
            let copy = LedgerBefore::keep(&self.shared.db_path).ok();
            entered = match self.shared.group.enter(
                &held,
                &Entry {
                    key: &answer.group_key,
                    base: adopt,
                    replace,
                    past: &answer.past,
                    host: Some(&answer.device_id),
                    ledger: &answer.ledger,
                    own_name: &self.shared.name,
                },
            ) {
                Ok(entered) => entered,
                Err(error) => {
                    // The old entries may be cleared already.
                    if let Some(copy) = copy {
                        self.shared.go_back(&held, copy, key)?;
                    }
                    return Err(error);
                }
            };
            if entered.moved {
                self.shared.forget_old_group();
            }
            let engine = SyncEngine::attach(&self.shared.db_path)?;
            // From the start, also in the same group: a code is entered again when
            // something is missing here.
            engine.read_peer_again(&answer.device_id)?;
            engine.save_peer(&answer.device_id, Some(&answer.name), None, Some(address))?;
            if let Some(cert) = &answer.cert {
                self.shared.save_pin(&engine, &answer.device_id, cert)?;
            }
            before = copy.map(|copy| (copy, key, engine.last_edit()));
        }
        if let Some(discovery) = lock(&self.discovery).as_ref() {
            discovery.announce();
        }
        let received =
            self.first_exchange(&answer.device_id, address, &answer.name, Exchange::Manual);
        if let Err(error) = &received
            && error.code == ErrorCode::LoadCancelled
            && let Some((copy, key, edits)) = before
        {
            let held = lock(&self.shared.sync_lock);
            // An entry typed in meanwhile would be lost: the device stays in
            // the group then, with its load unfinished. One typed from here on
            // waits and goes into the old ledger.
            let writes = hold_ledger_writes();
            if SyncEngine::attach(&self.shared.db_path)?.last_edit() == edits {
                // The host goes on listing a device that was in its group before.
                let joined = (key.as_ref() != Some(&answer.group_key)).then(|| {
                    PeerClient::new(address, &self.shared.device_id, self.shared.keys())
                        .for_ledger(self.shared.group.ledger())
                        .with_cert(self.shared.pin(&answer.device_id))
                        .with_patience(LEFT_PATIENCE)
                });
                self.shared.go_back(&held, copy, key)?;
                drop(writes);
                drop(held);
                if let Some(joined) = joined {
                    // Out of reach, the host keeps it in the list.
                    let _ = joined.left();
                }
                self.group_changed();
                return Err(loading::cancelled());
            }
        }
        Ok(JoinResult {
            group_key: crypto::b64e(&answer.group_key),
            peer_fingerprint: answer
                .cert
                .as_deref()
                .map(tls::short_fingerprint)
                .unwrap_or_default(),
            peer_device_id: answer.device_id,
            peer_name: answer.name,
            unfinished: received.is_err(),
            received: received.unwrap_or(0),
            backup: entered.backup,
        })
    }

    /// Stops the first load the person began on this device.
    pub fn cancel_load(&self) {
        self.shared.loading.cancel();
    }

    /// Pairing has succeeded: the peer has spent its code and saved this
    /// device. A failed first exchange must not lose the group key, so it
    /// is reported through the status and retried by the next sync.
    /// The caller holds the lock of this peer.
    fn first_exchange(
        &self,
        device_id: &str,
        address: &str,
        name: &str,
        how: Exchange,
    ) -> P2pResult<u64> {
        self.shared
            .sync_locked(device_id, address, Some(name), how)
            .map(|done| done.received_total())
            .inspect_err(|error| {
                self.shared.set_error(Some(
                    error
                        .code
                        .because(format!("paired, but the first sync failed: {error}")),
                ));
            })
    }

    fn connect_paired(&self, address: &str) -> P2pResult<JoinResult> {
        let group_key = self.shared.group.key().ok_or_else(|| {
            ErrorCode::NotPaired.because("this device is not paired yet: enter the pairing code")
        })?;
        let info = PeerClient::new(address, &self.shared.device_id, None).info()?;
        let device_id = info
            .get("device_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        if device_id == self.shared.device_id {
            return Err(own_address());
        }
        let peer = self
            .shared
            .read(SyncEngine::peers)?
            .into_iter()
            .find(|peer| peer.device_id == device_id)
            .ok_or_else(|| {
                ErrorCode::NeedsCode
                    .because("the device at this address is not paired yet: enter the pairing code")
            })?;
        // The address is saved only after the device answers with this
        // group's signature (inside the exchange), like a discovered one.
        let result = self
            .shared
            .sync_with(&device_id, address, None, Exchange::Manual);
        self.shared.set_error(result.as_ref().err().cloned());
        let received = result?.received_total();
        Ok(JoinResult {
            group_key: crypto::b64e(&group_key),
            peer_fingerprint: self
                .shared
                .pin(&device_id)
                .as_deref()
                .map(tls::short_fingerprint)
                .unwrap_or_default(),
            peer_device_id: device_id,
            peer_name: peer.name,
            received,
            backup: None,
            unfinished: false,
        })
    }

    /// Exchange changes with one peer now: pull its changes, then push ours.
    /// Returns how many changes took effect here.
    pub fn sync_with(&self, device_id: &str, address: &str) -> P2pResult<u64> {
        let result = self
            .shared
            .sync_with(device_id, address, None, Exchange::Manual);
        self.shared
            .set_error_of(device_id, result.as_ref().err().cloned());
        result.map(|done| done.received_total())
    }

    /// Exchange changes with every known peer, at its latest heard address.
    pub fn sync_all(&self) -> P2pResult<Vec<PeerSyncResult>> {
        self.shared.loading.begin();
        let peers = self.shared.read(SyncEngine::peers)?;
        let mut results = Vec::new();
        for peer in peers {
            if self.shared.stopping() {
                return Err(intake::stopped());
            }
            if let Some(result) = self.exchange_peer(&peer.device_id, &peer.name, &peer.address) {
                results.push(result);
            }
        }
        let failed = results.iter().find(|result| result.error.is_some());
        match failed {
            Some(result) => self
                .shared
                .set_error_of(&result.device_id, result.error.clone()),
            None => self.shared.set_error(None),
        }
        Ok(results)
    }

    /// Exchange changes with one paired device now, the user's "Exchange".
    pub fn sync_peer(&self, device_id: &str) -> P2pResult<PeerSyncResult> {
        self.shared.loading.begin();
        let peer = self
            .shared
            .read(SyncEngine::peers)?
            .into_iter()
            .find(|peer| peer.device_id == device_id)
            .ok_or_else(|| ErrorCode::NotPaired.because("this device is not paired"))?;
        let result = self
            .exchange_peer(&peer.device_id, &peer.name, &peer.address)
            .unwrap_or(PeerSyncResult {
                device_id: peer.device_id,
                name: peer.name,
                received: 0,
                sent: 0,
                received_by_table: TableCounts::new(),
                sent_by_table: TableCounts::new(),
                error: None,
                waits_for_peer: true,
            });
        self.shared.set_error_of(device_id, result.error.clone());
        Ok(result)
    }

    /// One manual exchange; `None` when the peer has no known address.
    fn exchange_peer(&self, device_id: &str, name: &str, saved: &str) -> Option<PeerSyncResult> {
        let address = lock(&self.shared.nearby)
            .get(device_id)
            .map(|seen| seen.address.clone())
            .unwrap_or_else(|| saved.to_owned());
        if address.is_empty() {
            return None;
        }
        let reach_before = self.shared.reach(device_id);
        let outcome = self
            .shared
            .sync_with(device_id, &address, None, Exchange::Manual);
        // A guest behind NAT that keeps connecting here is not an error:
        // the exchange happens from its side.
        let waits_for_peer = outcome.as_ref().is_err_and(|error| {
            error.code == ErrorCode::SelfAddress
                || (reach_before == Reach::Inbound
                    && self.shared.reach(device_id) == Reach::Inbound)
        });
        let done = outcome.as_ref().ok().cloned().unwrap_or_default();
        Some(PeerSyncResult {
            device_id: device_id.to_owned(),
            name: name.to_owned(),
            received: done.received_total(),
            sent: done.sent_total(),
            received_by_table: done.received,
            sent_by_table: done.sent,
            error: outcome
                .err()
                .filter(|error| !waits_for_peer && error.code != ErrorCode::GroupChanged),
            waits_for_peer,
        })
    }

    /// Put back an edit of this device that a peer's later version replaced.
    pub fn restore_conflict(&self, id: i64) -> P2pResult<()> {
        let _guard = lock(&self.shared.sync_lock);
        SyncEngine::attach(&self.shared.db_path)?.restore_conflict(id)
    }

    /// "Restore all mine" under the sync lock, like one restore.
    pub fn restore_all_conflicts(&self) -> P2pResult<(usize, usize)> {
        let _guard = lock(&self.shared.sync_lock);
        SyncEngine::attach(&self.shared.db_path)?.restore_all_conflicts()
    }

    pub fn nearby(&self) -> Vec<NearbyDevice> {
        let keys = self.shared.keys();
        let mut nearby = lock(&self.shared.nearby);
        nearby.retain(|_, seen| seen.at.elapsed() < NEARBY_TTL);
        let mut devices: Vec<NearbyDevice> = nearby
            .values()
            .map(|seen| NearbyDevice {
                device_id: seen.announcement.device_id.clone(),
                name: seen.announcement.name.clone(),
                address: seen.address.clone(),
                same_group: keys.as_ref().is_some_and(|keys| {
                    !seen.announcement.group.is_empty()
                        && keys.group_hint() == seen.announcement.group
                }),
                pairing_open: seen.announcement.pairing,
                asks: seen.announcement.asks,
            })
            .collect();
        devices.sort_by(|left, right| left.name.cmp(&right.name));
        devices
    }

    pub fn peers(&self) -> P2pResult<Vec<PeerInfo>> {
        let nearby = lock(&self.shared.nearby).clone();
        let rows = self.shared.read(|engine| {
            engine
                .peers()?
                .into_iter()
                .map(|peer| {
                    let reached = self.shared.loading.reached(&peer.device_id);
                    Ok((engine.pending_after(&peer.device_id, reached)?, peer))
                })
                .collect::<P2pResult<Vec<_>>>()
        })?;
        rows.into_iter()
            .map(|(pending, peer)| {
                let seen = nearby
                    .get(&peer.device_id)
                    .filter(|seen| seen.at.elapsed() < NEARBY_TTL);
                let reach = self.shared.reach(&peer.device_id);
                let breakdown: Value =
                    serde_json::from_str(&peer.last_breakdown).unwrap_or(Value::Null);
                let counts = |key: &str| -> TableCounts {
                    breakdown
                        .get(key)
                        .cloned()
                        .and_then(|value| serde_json::from_value(value).ok())
                        .unwrap_or_default()
                };
                Ok(PeerInfo {
                    secure: !peer.cert.is_empty(),
                    online: reach != Reach::Offline,
                    reach,
                    pending,
                    last_exchange_at: peer.last_exchange_at,
                    last_received: peer.last_received,
                    last_sent: peer.last_sent,
                    last_received_by_table: counts("received"),
                    last_sent_by_table: counts("sent"),
                    address: seen.map_or(peer.address, |seen| seen.address.clone()),
                    device_id: peer.device_id,
                    name: peer.name,
                    last_sync_at: peer.last_sync_at,
                })
            })
            .collect()
    }

    /// Revoke a device (lost or given away): forget it, move this device to a
    /// new group key the revoked one never gets, and have the relay sign it
    /// out. Returns the new key (base64) for the app to keep in secure
    /// storage, or `None` when this device is in no group.
    ///
    /// The other paired devices keep the old key until they join again with a
    /// pairing code from this one; their requests meanwhile get the new
    /// group hint back and say so. Handing them the key without a code would
    /// need a way to tell this device from the revoked one, which holds the
    /// same old key.
    pub fn revoke_device(&self, device_id: &str) -> P2pResult<Option<String>> {
        let key = {
            let held = lock(&self.shared.sync_lock);
            self.shared.group.revoke(&held, device_id)?
        };
        lock(&self.shared.pins).remove(device_id);
        self.group_changed();
        Ok(key.as_deref().map(crypto::b64e))
    }

    /// Leaves the group. Sync keeps running, ready to join another one.
    pub fn leave_group(&self) -> P2pResult<()> {
        {
            let held = lock(&self.shared.sync_lock);
            self.shared.group.leave(&held)?;
        }
        lock(&self.shared.pins).clear();
        self.shared.set_error(None);
        self.group_changed();
        Ok(())
    }

    /// What was heard under the old key no longer counts.
    fn group_changed(&self) {
        lock(&self.shared.announce_ts).clear();
        lock(&self.shared.seen_heads).clear();
        self.close_pairing();
        if let Some(discovery) = lock(&self.discovery).as_ref() {
            discovery.announce();
        }
    }
}

impl Drop for P2pService {
    fn drop(&mut self) {
        self.stop();
    }
}

impl P2pService {
    /// What the cloud relay needs from the running sync service: the ledger,
    /// this device, the group key and the lock that serialises writes to the
    /// ledger, so relay and local-network exchanges never interleave.
    pub fn host_link(&self) -> HostLink {
        HostLink(Arc::clone(&self.shared))
    }
}

/// See [`P2pService::host_link`].
#[derive(Clone)]
pub struct HostLink(Arc<Shared>);

impl HostLink {
    pub fn db_path(&self) -> &str {
        &self.0.db_path
    }

    pub fn device_id(&self) -> &str {
        &self.0.device_id
    }

    pub fn device_name(&self) -> &str {
        &self.0.name
    }

    pub fn fast_kdf(&self) -> bool {
        self.0.fast_kdf
    }

    pub fn group_key(&self) -> Option<Vec<u8>> {
        self.0.group.key()
    }

    pub fn ledger_number(&self) -> String {
        self.0.group.ledger()
    }

    pub(crate) fn too_new_for(&self, reads: i64) -> Option<Value> {
        self.0.too_new_for(reads)
    }

    /// The code of this device's open local-network pairing window: a device
    /// of the same account may bring it to the relay instead.
    pub fn lan_pairing_code(&self) -> Option<String> {
        let mut window = lock(&self.0.pairing);
        if window
            .as_ref()
            .is_some_and(|w| Instant::now() >= w.expires_at)
        {
            *window = None;
        }
        window.as_ref().map(|w| w.code.clone())
    }

    /// A wrong code for the local-network window came through the relay: it
    /// spends one of the window's attempts there as well.
    pub fn note_lan_pairing_failure(&self) {
        let mut window = lock(&self.0.pairing);
        if let Some(open) = window.as_mut() {
            open.attempts += 1;
            if open.attempts >= PAIRING_MAX_ATTEMPTS {
                *window = None;
            }
        }
    }

    /// The local-network window's code was used through the relay.
    pub fn close_lan_pairing(&self) {
        *lock(&self.0.pairing) = None;
    }

    /// Whether the service was stopped (the relay stops with it).
    pub fn stopped(&self) -> bool {
        self.0.stop.load(Ordering::SeqCst)
    }

    /// Runs `f` while holding the ledger's sync lock.
    pub fn with_db_lock<T>(&self, f: impl FnOnce() -> T) -> T {
        let _guard = lock(&self.0.sync_lock);
        f()
    }

    /// Counts changes that arrived another way (the relay), so the app
    /// reloads its screens as after a local-network exchange.
    pub fn note_received(&self, count: u64) {
        if count > 0 {
            self.0.changes_received.fetch_add(count, Ordering::SeqCst);
        }
        self.0
            .last_sync_s
            .store(transport::now_s(), Ordering::SeqCst);
    }

    pub fn base_currency(&self) -> Option<String> {
        self.0.base_currency()
    }

    pub(crate) fn ledger_lock(&self) -> &DbLock {
        &self.0.sync_lock
    }

    /// [`HostLink::with_db_lock`] for work on the group.
    pub(crate) fn with_held_lock<T>(&self, f: impl FnOnce(&Held<'_>) -> T) -> T {
        f(&lock(&self.0.sync_lock))
    }

    pub(crate) fn left_out(&self) -> bool {
        self.0.group.left_out()
    }

    pub(crate) fn past_keys(&self) -> Vec<String> {
        self.0.group.past_keys()
    }

    pub(crate) fn set_left_out(
        &self,
        engine: &SyncEngine,
        held: &Held<'_>,
        left_out: bool,
    ) -> P2pResult<()> {
        self.0.group.set_left_out(engine, held, left_out)
    }

    /// Enters the group whose key came by another way (pairing through the
    /// relay, the recovery key), as [`P2pService::join`] does after a code.
    pub(crate) fn enter_group(
        &self,
        key: &[u8],
        group_base: Option<&str>,
        replace: bool,
        past: &[String],
        host: Option<&str>,
        ledger: &str,
    ) -> P2pResult<(Entered, Option<BeforeEntry>)> {
        let shared = &self.0;
        let base = shared
            .group
            .check_base(shared.base_currency().as_deref(), group_base, replace)?;
        self.with_held_lock(|held| {
            let _writes = hold_ledger_writes();
            let old_key = shared.group.key();
            // Without room for a copy the device joins all the same.
            let copy = LedgerBefore::keep(&shared.db_path).ok();
            let entered = shared.group.enter(
                held,
                &Entry {
                    key,
                    base: base.as_deref(),
                    replace,
                    past,
                    host,
                    ledger,
                    own_name: &shared.name,
                },
            );
            match (entered, copy) {
                (Ok(entered), copy) => {
                    let edits = SyncEngine::attach(&shared.db_path)?.last_edit();
                    let before = copy.map(|copy| BeforeEntry {
                        copy,
                        key: old_key,
                        edits,
                    });
                    Ok((entered, before))
                }
                (Err(error), copy) => {
                    // The old entries may be cleared already.
                    if let Some(copy) = copy {
                        shared.go_back(held, copy, old_key)?;
                    }
                    Err(error)
                }
            }
        })
    }

    /// Takes [`Self::enter_group`] back. `false`: the person has made an entry
    /// since, which would be lost, so the device stays in the group.
    pub(crate) fn go_back(&self, before: BeforeEntry) -> P2pResult<bool> {
        self.with_held_lock(|held| {
            let _writes = hold_ledger_writes();
            if SyncEngine::attach(&self.0.db_path)?.last_edit() != before.edits {
                return Ok(false);
            }
            self.0.go_back(held, before.copy, before.key)?;
            Ok(true)
        })
    }

    /// How far a whole ledger on its way here is, whichever way it comes.
    pub(crate) fn loading(&self) -> &Loading {
        &self.0.loading
    }
}

/// This device before it entered a group: see [`HostLink::go_back`].
pub(crate) struct BeforeEntry {
    copy: LedgerBefore,
    key: Option<Vec<u8>>,
    /// See [`SyncEngine::last_edit`].
    edits: Option<i64>,
}

/// Incoming connections served at once. A device talks to a handful of
/// peers; past this a flood of connections is dropped instead of starting a
/// thread for each.
const MAX_CONNECTIONS: usize = 32;
/// The part of [`MAX_CONNECTIONS`] one address may hold, so that a single
/// computer cannot take every place.
const MAX_CONNECTIONS_PER_ADDRESS: usize = 8;
/// How long a peer may take to send its whole request (at most 1 MB).
const REQUEST_TIME: Duration = Duration::from_secs(60);
/// How long it may take to read the answer (a page of changes).
const ANSWER_TIME: Duration = Duration::from_secs(180);

/// Counts a served connection until it ends.
struct ConnectionSlot {
    shared: Arc<Shared>,
    address: IpAddr,
}

impl ConnectionSlot {
    /// `None` when all places, or those of this address, are taken.
    fn take(shared: &Arc<Shared>, address: IpAddr) -> Option<Self> {
        let mut connections = lock(&shared.connections);
        let own = connections.get(&address).copied().unwrap_or(0);
        if own >= MAX_CONNECTIONS_PER_ADDRESS
            || connections.values().sum::<usize>() >= MAX_CONNECTIONS
        {
            return None;
        }
        connections.insert(address, own + 1);
        Some(Self {
            shared: Arc::clone(shared),
            address,
        })
    }
}

impl Drop for ConnectionSlot {
    fn drop(&mut self) {
        let mut connections = lock(&self.shared.connections);
        if let Some(own) = connections.get_mut(&self.address) {
            *own -= 1;
            if *own == 0 {
                connections.remove(&self.address);
            }
        }
    }
}

fn serve(listener: TcpListener, shared: Arc<Shared>) {
    let mut served: Option<Instant> = None;
    while !shared.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, peer)) => {
                served = Some(Instant::now());
                let Some(slot) = ConnectionSlot::take(&shared, peer.ip()) else {
                    drop(stream);
                    continue;
                };
                let spawned = thread::Builder::new()
                    .name("ledgera-sync-conn".into())
                    .spawn(move || {
                        let slot = slot;
                        handle_connection(stream, &peer.ip().to_string(), &slot.shared);
                    });
                // A thread that failed to start dropped its slot with the closure.
                let _ = spawned;
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                let busy = served.is_some_and(|at| at.elapsed() < Duration::from_secs(1));
                thread::sleep(if busy { ACCEPT_PAUSE_BUSY } else { ACCEPT_PAUSE });
            }
            Err(_) => thread::sleep(Duration::from_millis(200)),
        }
    }
}

fn handle_connection(stream: TcpStream, peer_ip: &str, shared: &Arc<Shared>) {
    let timeout = Some(Duration::from_secs(15));
    if stream.set_nonblocking(false).is_err()
        || stream.set_read_timeout(timeout).is_err()
        || stream.set_write_timeout(timeout).is_err()
    {
        return;
    }
    // Plain HTTP on the same port only learns that TLS is required.
    let mut first = [0_u8; 1];
    if !matches!(stream.peek(&mut first), Ok(1)) {
        return;
    }
    let until = http::Deadline::after(REQUEST_TIME);
    let mut stream = http::Timed::new(stream, until.clone());
    if first[0] == tls::TLS_HANDSHAKE_BYTE {
        let Ok(connection) = rustls::ServerConnection::new(Arc::clone(&shared.tls)) else {
            return;
        };
        let mut stream = rustls::StreamOwned::new(connection, stream);
        respond(&mut stream, &until, true, peer_ip, shared);
        stream.conn.send_close_notify();
        let _ = stream.flush();
    } else {
        respond(&mut stream, &until, false, peer_ip, shared);
    }
}

fn respond(
    stream: &mut (impl std::io::Read + Write),
    until: &http::Deadline,
    tls: bool,
    peer_ip: &str,
    shared: &Arc<Shared>,
) {
    let (status, body, nonce) = match http::read_request(stream) {
        Ok(mut request) => {
            request.tls = tls;
            let (status, body) = shared.handle(&request, peer_ip);
            (status, body, request.header("x-ledgera-nonce").to_owned())
        }
        // A failed TLS handshake (wrong certificate on the other side) ends
        // here too; there is nobody to answer.
        Err(error) => (400, error.body(), String::new()),
    };
    let body = body.to_string().into_bytes();
    let mut headers = Vec::new();
    if !nonce.is_empty()
        && let Some(keys) = shared.keys()
    {
        headers.push(("X-Ledgera-Sig", keys.sign_response(&nonce, status, &body)));
    }
    until.set(ANSWER_TIME);
    let _ = http::write_response(stream, status, &headers, &body);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::p2p::crypto::{b64e, new_group_key};

    fn service(name: &str, group_key: Option<&[u8]>) -> P2pService {
        let dir = std::env::temp_dir().join(format!(
            "ledgera-service-unit-{name}-{}-{}",
            std::process::id(),
            now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ledger.db").to_string_lossy().into_owned();
        ledgera_engine_storage::initialize_database(&path).unwrap();
        P2pService::start(P2pConfig {
            port: 0,
            discovery: false,
            fast_pairing_kdf: true,
            auto_exchange_interval_ms: 0,
            push_delay_ms: 0,
            group_key: group_key.map(b64e),
            ..P2pConfig::new(&path, "Laptop")
        })
        .unwrap()
    }

    fn signed(keys: &GroupKeys, device: &str, ts: i64, nonce: &str) -> http::Request {
        let target = "/v1/push";
        let mut headers = HashMap::new();
        headers.insert("x-ledgera-device".to_owned(), device.to_owned());
        headers.insert("x-ledgera-ts".to_owned(), ts.to_string());
        headers.insert("x-ledgera-nonce".to_owned(), nonce.to_owned());
        headers.insert(
            "x-ledgera-sig".to_owned(),
            keys.sign_request(device, "GET", target, ts, nonce, b""),
        );
        http::Request {
            method: "GET".to_owned(),
            target: target.to_owned(),
            headers,
            body: Vec::new(),
            tls: true,
        }
    }

    #[test]
    fn invented_devices_do_not_fill_the_nearby_list() {
        let key = new_group_key();
        let service = service("nearby", Some(&key));
        for n in 0..500 {
            let stranger = Announcement::new(&format!("stranger-{n}"), "X", 1, "", false);
            service
                .shared
                .on_announcement(stranger, "192.0.2.1".to_owned());
        }
        assert_eq!(service.nearby().len(), MAX_NEARBY_STRANGERS);
        // A device of the group still gets in.
        let keys = GroupKeys::from_group_key(&key).unwrap();
        let mut own = Announcement::new("own", "Phone", 1, &keys.group_hint(), false);
        own.ts = now_ms();
        own.sig = keys.sign_announcement(&own.signed_text());
        service.shared.auto.store(false, Ordering::SeqCst);
        service.shared.on_announcement(own, "192.0.2.2".to_owned());
        assert!(service.nearby().iter().any(|d| d.device_id == "own"));
    }

    #[test]
    fn one_address_cannot_take_every_connection() {
        let service = service("slots", None);
        let one: IpAddr = "192.0.2.1".parse().unwrap();
        let held: Vec<_> = (0..MAX_CONNECTIONS_PER_ADDRESS)
            .map(|_| ConnectionSlot::take(&service.shared, one).unwrap())
            .collect();
        assert!(ConnectionSlot::take(&service.shared, one).is_none());
        let other = "192.0.2.2".parse().unwrap();
        assert!(ConnectionSlot::take(&service.shared, other).is_some());
        drop(held);
        assert!(ConnectionSlot::take(&service.shared, one).is_some());
        assert!(lock(&service.shared.connections).is_empty());
    }

    #[test]
    fn failed_exchanges_back_off_step_by_step_up_to_the_longest_pause() {
        let service = service("backoff", None);
        let shared = &service.shared;
        let mut pauses = Vec::new();
        for _ in 0..6 {
            let before = Instant::now();
            shared.back_off("peer");
            let (_, until) = lock(&shared.backoff)["peer"];
            pauses.push((until - before).as_secs());
        }
        assert_eq!(pauses, vec![5, 30, 120, 300, 300, 300]);
        assert_eq!(service.failed_attempts("peer"), 6);
        assert_eq!(service.failed_attempts("other"), 0);
        service.wake();
        assert_eq!(service.failed_attempts("peer"), 0, "waking ends every pause");
    }

    #[test]
    fn a_nonce_is_accepted_once() {
        let service = service("nonce", None);
        assert!(service.shared.remember_nonce("n1"));
        assert!(!service.shared.remember_nonce("n1"));
        assert!(service.shared.remember_nonce("n2"));
    }

    #[test]
    fn requests_need_the_group_signature_a_fresh_clock_and_a_new_nonce() {
        let key = new_group_key();
        let keys = GroupKeys::from_group_key(&key).unwrap();
        let service = service("authorized", Some(&key));
        let shared = &service.shared;
        let now = transport::now_s();

        assert_eq!(
            shared
                .authorized(&signed(&keys, "peer", now, "a"))
                .map(|(peer, _)| peer),
            Ok("peer".to_owned())
        );
        // The same nonce again is a replay.
        assert_eq!(
            shared
                .authorized(&signed(&keys, "peer", now, "a"))
                .unwrap_err()
                .0,
            401
        );
        // Another device id than the one signed.
        let mut forged = signed(&keys, "peer", now, "b");
        forged
            .headers
            .insert("x-ledgera-device".to_owned(), "other".to_owned());
        assert_eq!(shared.authorized(&forged).unwrap_err().0, 401);
        // Another group's key.
        let stranger = GroupKeys::from_group_key(&new_group_key()).unwrap();
        assert_eq!(
            shared
                .authorized(&signed(&stranger, "peer", now, "c"))
                .unwrap_err()
                .0,
            401
        );
        // A correct signature from a device whose clock is off says so.
        let (status, body) = shared
            .authorized(&signed(&keys, "peer", now - 3_600, "d"))
            .unwrap_err();
        assert_eq!(status, 401);
        assert_eq!(body["code"], "clock_skew");
        // Without the device header or a nonce nothing is checked.
        let mut bare = signed(&keys, "peer", now, "e");
        bare.headers.remove("x-ledgera-nonce");
        assert_eq!(shared.authorized(&bare).unwrap_err().0, 401);
    }

    #[test]
    fn an_unpaired_device_authorizes_nothing() {
        let service = service("unpaired", None);
        let keys = GroupKeys::from_group_key(&new_group_key()).unwrap();
        let request = signed(&keys, "peer", transport::now_s(), "a");
        assert_eq!(service.shared.authorized(&request).unwrap_err().0, 401);
    }

    #[test]
    fn announcements_claiming_the_group_must_be_signed_fresh_and_newer() {
        let key = new_group_key();
        let keys = GroupKeys::from_group_key(&key).unwrap();
        let service = service("announce", Some(&key));
        let shared = &service.shared;
        let signed_at = |ts: i64| {
            let mut announcement =
                Announcement::new("peer", "Desktop", 53319, &keys.group_hint(), false);
            announcement.ts = ts;
            announcement.sig = keys.sign_announcement(&announcement.signed_text());
            announcement
        };
        let now = now_ms();

        let mut unsigned = Announcement::new("peer", "Desktop", 53319, &keys.group_hint(), false);
        unsigned.ts = now;
        assert!(!shared.trust_announcement(&unsigned, Some(&keys)));
        assert!(shared.trust_announcement(&signed_at(now), Some(&keys)));
        // Replayed, or older than the last one accepted.
        assert!(!shared.trust_announcement(&signed_at(now), Some(&keys)));
        assert!(!shared.trust_announcement(&signed_at(now - 1_000), Some(&keys)));
        // Far from this device's clock.
        assert!(!shared.trust_announcement(&signed_at(now + 3_600_000), Some(&keys)));
        // A changed field breaks the signature.
        let mut tampered = signed_at(now + 1_000);
        tampered.port = 1;
        assert!(!shared.trust_announcement(&tampered, Some(&keys)));
        assert!(shared.trust_announcement(&signed_at(now + 2_000), Some(&keys)));
        // Other people's devices and devices offering pairing carry nothing to check.
        let stranger = Announcement::new("someone", "Phone", 53319, "other-group", true);
        assert!(shared.trust_announcement(&stranger, Some(&keys)));
        assert!(shared.trust_announcement(&stranger, None));
    }

    #[test]
    fn a_stored_group_key_must_have_the_right_length() {
        assert_eq!(decode_group_key(None), Ok(None));
        assert_eq!(decode_group_key(Some("  ")), Ok(None));
        let key = new_group_key();
        assert_eq!(decode_group_key(Some(&b64e(&key))), Ok(Some(key.to_vec())));
        assert!(decode_group_key(Some(&b64e(&key[..16]))).is_err());
        assert!(decode_group_key(Some("not base64!")).is_err());
    }
}
