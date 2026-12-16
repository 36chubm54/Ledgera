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
//! The group key is not stored here: the caller keeps it in the platform's
//! secure storage and passes it in on start; pairing returns the key to store.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::P2pResult;
use super::crypto::{self, GroupKeys, KEY_BYTES};
use super::discovery::{Announcement, Describe, Discovery, MULTICAST_PORT, OnPeer};
use super::engine::SyncEngine;
use super::http;
use super::transport::{
    self, DEFAULT_PORT, MAX_CLOCK_SKEW_S, PAGE_LIMIT, PROTOCOL_VERSION, PeerClient, PushPage,
    decrypt_change, encrypt_change,
};

pub const PAIRING_TTL: Duration = Duration::from_secs(120);
pub const PAIRING_MAX_ATTEMPTS: u32 = 5;
/// Discovery hears a peer every 30 s; don't pull from the same peer more often than this.
const BACKGROUND_PULL_INTERVAL: Duration = Duration::from_secs(5);
const NEARBY_TTL: Duration = Duration::from_secs(120);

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
    pub last_error: Option<String>,
    /// Changes received from peers since this service started, including
    /// background pulls. The UI reloads its screens when this grows.
    pub changes_received: u64,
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerInfo {
    pub device_id: String,
    pub name: String,
    pub address: String,
    pub last_sync_at: Option<String>,
    pub online: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingInfo {
    pub code: String,
    pub expires_in_s: u64,
    /// The group key to keep in secure storage (new when this device was alone).
    pub group_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinResult {
    pub group_key: String,
    pub peer_device_id: String,
    pub peer_name: String,
    pub received: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerSyncResult {
    pub device_id: String,
    pub name: String,
    pub received: u64,
    pub error: Option<String>,
}

/// What one exchange with a peer does after pulling its changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Exchange {
    /// The peer asked us to pull (it has just pushed or notified): pull only.
    Pull,
    /// Background exchange on an announcement: pull, then push our changes.
    Background,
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
}

struct Shared {
    db_path: String,
    device_id: String,
    name: String,
    port: AtomicU16,
    fast_kdf: bool,
    group_key: Mutex<Option<Vec<u8>>>,
    pairing: Mutex<Option<PairingWindow>>,
    nonces: Mutex<HashMap<String, i64>>,
    nearby: Mutex<HashMap<String, Seen>>,
    last_pull: Mutex<HashMap<String, Instant>>,
    last_error: Mutex<Option<String>>,
    changes_received: AtomicU64,
    sync_lock: Mutex<()>,
    stop: AtomicBool,
    /// Background pulls started by announcements; joined on shutdown.
    workers: Mutex<Vec<JoinHandle<()>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Shared {
    fn keys(&self) -> Option<GroupKeys> {
        lock(&self.group_key)
            .as_deref()
            .and_then(|key| GroupKeys::from_group_key(key).ok())
    }

    fn announcement(&self) -> Announcement {
        let group = self
            .keys()
            .map(|keys| keys.group_hint())
            .unwrap_or_default();
        let pairing = lock(&self.pairing)
            .as_ref()
            .is_some_and(PairingWindow::is_open);
        Announcement::new(
            &self.device_id,
            &self.name,
            self.port.load(Ordering::SeqCst),
            &group,
            pairing,
        )
    }

    fn remember_nonce(&self, nonce: &str) -> bool {
        let now = transport::now_s();
        let mut nonces = lock(&self.nonces);
        nonces.retain(|_, seen| now - *seen <= 2 * MAX_CLOCK_SKEW_S);
        nonces.insert(nonce.to_owned(), now).is_none()
    }

    fn set_error(&self, error: Option<String>) {
        *lock(&self.last_error) = error;
    }

    /// The signing device, if the request is signed with this group's key;
    /// otherwise the 401 answer. A correctly signed request from a device whose
    /// clock is off says so, because "unauthorized" alone gives no hint.
    fn authorized(&self, request: &http::Request) -> Result<String, (u16, Value)> {
        let unauthorized = || (401, json!({"error": "unauthorized"}));
        let keys = self.keys().ok_or_else(unauthorized)?;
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
            return Err((401, json!({"error": CLOCK_SKEW_ERROR})));
        }
        if !self.remember_nonce(nonce) {
            return Err(unauthorized());
        }
        Ok(peer.to_owned())
    }

    fn handle(self: &Arc<Self>, request: &http::Request, peer_ip: &str) -> (u16, Value) {
        match (request.method.as_str(), request.path()) {
            ("GET", "/v1/info") => (
                200,
                json!({"protocol": PROTOCOL_VERSION, "device_id": self.device_id, "name": self.name}),
            ),
            ("GET", "/v1/pair") => match lock(&self.pairing)
                .as_ref()
                .filter(|window| window.is_open())
            {
                Some(window) => (200, json!({"salt": crypto::b64e(&window.salt)})),
                None => (404, json!({"error": "pairing is not open"})),
            },
            ("POST", "/v1/pair") => self.pair(request),
            ("GET", "/v1/changes") => {
                if let Err(answer) = self.authorized(request) {
                    return answer;
                }
                let since = request
                    .query("since")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(0);
                let limit = request
                    .query("limit")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(PAGE_LIMIT)
                    .clamp(1, PAGE_LIMIT);
                match self.serve_changes(since, limit) {
                    Ok(page) => (200, page),
                    Err(error) => (500, json!({"error": error})),
                }
            }
            ("POST", "/v1/notify") => {
                let peer = match self.authorized(request) {
                    Ok(peer) => peer,
                    Err(answer) => return answer,
                };
                let port = serde_json::from_slice::<Value>(&request.body)
                    .ok()
                    .and_then(|body| body.get("port").and_then(Value::as_u64))
                    .and_then(|port| u16::try_from(port).ok())
                    .unwrap_or(DEFAULT_PORT);
                // A signed notify means the peer has new changes: never drop it,
                // or an edit made within the throttle window would wait for
                // the next announcement.
                self.background_pull(
                    peer,
                    format!("{peer_ip}:{port}"),
                    None,
                    true,
                    Exchange::Pull,
                );
                (200, json!({"ok": true}))
            }
            ("GET", "/v1/push") => {
                let peer = match self.authorized(request) {
                    Ok(peer) => peer,
                    Err(answer) => return answer,
                };
                match SyncEngine::attach(&self.db_path).and_then(|engine| engine.peer_cursor(&peer))
                {
                    Ok(cursor) => (200, json!({"cursor": cursor})),
                    Err(error) => (500, json!({"error": error})),
                }
            }
            ("POST", "/v1/push") => {
                let peer = match self.authorized(request) {
                    Ok(peer) => peer,
                    Err(answer) => return answer,
                };
                self.receive_push(&peer, &request.body)
            }
            _ => (404, json!({"error": "not found"})),
        }
    }

    fn serve_changes(&self, since: i64, limit: usize) -> P2pResult<Value> {
        let keys = self.keys().ok_or("this device is not paired")?;
        let engine = SyncEngine::attach(&self.db_path)?;
        engine.ingest()?;
        let (changes, has_more) = engine.changes_since(since, limit)?;
        let next = changes.last().map_or(since, |change| change.lseq);
        let wire = changes
            .iter()
            .map(|change| encrypt_change(&keys, change))
            .collect::<P2pResult<Vec<_>>>()?;
        Ok(json!({"changes": wire, "has_more": has_more, "next": next}))
    }

    /// Apply a page of changes a peer pushed from its own feed. The peer's
    /// cursor is the same one pulls use, so pushing and pulling never resend
    /// or skip anything between them.
    fn receive_push(&self, peer: &str, body: &[u8]) -> (u16, Value) {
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
        let Some(keys) = self.keys() else {
            return (401, json!({"error": "unauthorized"}));
        };
        let changes = match page
            .changes
            .iter()
            .map(|item| decrypt_change(&keys, item))
            .collect::<P2pResult<Vec<_>>>()
        {
            Ok(changes) => changes,
            Err(error) => return (400, json!({"error": error})),
        };
        let _guard = lock(&self.sync_lock);
        if self.stopping() {
            return (503, json!({"error": SYNC_STOPPED}));
        }
        let result = (|| -> P2pResult<(u16, Value)> {
            let engine = SyncEngine::attach(&self.db_path)?;
            let cursor = engine.peer_cursor(peer)?;
            if page.since > cursor {
                return Ok((
                    409,
                    json!({"error": "push starts after the cursor", "cursor": cursor}),
                ));
            }
            engine.ingest()?;
            if !changes.is_empty() {
                engine.apply(&changes)?;
            }
            let received = changes
                .iter()
                .filter(|change| !change.hlc.ends_with("-skip"))
                .count();
            self.changes_received.fetch_add(
                u64::try_from(received).unwrap_or(u64::MAX),
                Ordering::SeqCst,
            );
            let cursor = cursor.max(page.next);
            engine.save_peer(peer, None, Some(cursor), None)?;
            Ok((200, json!({"cursor": cursor})))
        })();
        result.unwrap_or_else(|error| (500, json!({"error": error})))
    }

    fn pair(&self, request: &http::Request) -> (u16, Value) {
        let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
        let mut pairing = lock(&self.pairing);
        let Some(window) = pairing.as_mut().filter(|window| window.is_open()) else {
            return (404, json!({"error": "pairing is not open"}));
        };
        let Some(group_key) = lock(&self.group_key).clone() else {
            return (404, json!({"error": "pairing is not open"}));
        };
        let peer_id = body.get("device_id").and_then(Value::as_str).unwrap_or("");
        let proof = body.get("proof").and_then(Value::as_str).unwrap_or("");
        // Only a real guess (a device id and a proof) spends one of the attempts:
        // empty or malformed requests must not close the window for everyone.
        if peer_id.is_empty() || proof.is_empty() {
            return (400, json!({"error": "device_id and proof are required"}));
        }
        window.attempts += 1;
        let Ok(key) = crypto::pairing_key(&window.code, &window.salt, self.fast_kdf) else {
            return (500, json!({"error": "pairing failed"}));
        };
        if !crypto::verify_pairing_proof(&key, peer_id, proof) {
            return (
                403,
                json!({"error": "wrong code", "attempts_left": PAIRING_MAX_ATTEMPTS.saturating_sub(window.attempts)}),
            );
        }
        let Ok(wrapped) = crypto::wrap_group_key(&key, &group_key) else {
            return (500, json!({"error": "pairing failed"}));
        };
        *pairing = None; // one device per code
        drop(pairing);
        let name = body.get("name").and_then(Value::as_str).unwrap_or("");
        if let Ok(engine) = SyncEngine::attach(&self.db_path) {
            let _ = engine.save_peer(peer_id, Some(name), None, None);
        }
        (
            200,
            json!({"wrapped_key": wrapped, "device_id": self.device_id, "name": self.name}),
        )
    }

    fn on_announcement(self: &Arc<Self>, announcement: Announcement, ip: String) {
        let address = format!("{ip}:{}", announcement.port);
        let same_group = self.keys().is_some_and(|keys| {
            !announcement.group.is_empty() && keys.group_hint() == announcement.group
        });
        let device_id = announcement.device_id.clone();
        let name = announcement.name.clone();
        lock(&self.nearby).insert(
            device_id.clone(),
            Seen {
                announcement,
                address: address.clone(),
                at: Instant::now(),
            },
        );
        if same_group {
            self.background_pull(device_id, address, Some(name), false, Exchange::Background);
        }
    }

    /// Exchanges with a peer on a worker thread. Multicast announcements are
    /// throttled per peer; `force` (a signed notify) skips the throttle.
    fn background_pull(
        self: &Arc<Self>,
        device_id: String,
        address: String,
        name: Option<String>,
        force: bool,
        exchange: Exchange,
    ) {
        {
            let mut last = lock(&self.last_pull);
            if !force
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
        let shared = Arc::clone(self);
        let spawned = thread::Builder::new()
            .name("ledgera-sync-pull".into())
            .spawn(move || {
                let result = shared.sync_with(&device_id, &address, name.as_deref(), exchange);
                if !shared.stopping() {
                    shared.set_error(result.err());
                }
            });
        if let Ok(handle) = spawned {
            let mut workers = lock(&self.workers);
            workers.retain(|worker| !worker.is_finished());
            workers.push(handle);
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
    ) -> P2pResult<u64> {
        if self.stopping() {
            return Err(SYNC_STOPPED.to_owned());
        }
        let keys = self.keys().ok_or("this device is not paired yet")?;
        let client = PeerClient::new(address, &self.device_id, Some(keys.clone()));
        let received = {
            let _guard = lock(&self.sync_lock);
            if self.stopping() {
                return Err(SYNC_STOPPED.to_owned());
            }
            let engine = SyncEngine::attach(&self.db_path)?;
            let received = transport::pull(&engine, &client, device_id, &keys)?;
            self.changes_received.fetch_add(
                u64::try_from(received).unwrap_or(u64::MAX),
                Ordering::SeqCst,
            );
            // Only an address that answered with this group's signature is
            // remembered: a forged announcement cannot redirect a peer.
            engine.save_peer(device_id, name, None, Some(address))?;
            received
        };
        if exchange == Exchange::Pull || self.stopping() {
            return Ok(u64::try_from(received).unwrap_or(u64::MAX));
        }
        let pushed = {
            let _guard = lock(&self.sync_lock);
            if self.stopping() {
                return Err(SYNC_STOPPED.to_owned());
            }
            let engine = SyncEngine::attach(&self.db_path)?;
            transport::push(&engine, &client, &keys)?
        };
        if pushed.is_none() && exchange == Exchange::Manual {
            client.notify(self.port.load(Ordering::SeqCst))?;
        }
        Ok(u64::try_from(received).unwrap_or(u64::MAX))
    }
}

const SYNC_STOPPED: &str = "sync is stopped";
/// Sent with a 401 when the signature is valid but the device clocks differ.
pub const CLOCK_SKEW_ERROR: &str =
    "device clocks differ by more than 5 minutes; set the correct time on both devices";

pub struct P2pService {
    shared: Arc<Shared>,
    server: Mutex<Option<JoinHandle<()>>>,
    discovery: Mutex<Option<Discovery>>,
}

fn decode_group_key(value: Option<&str>) -> P2pResult<Option<Vec<u8>>> {
    match value.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(None),
        Some(text) => {
            let key = crypto::b64d(text)?;
            if key.len() != KEY_BYTES {
                return Err("stored sync key is damaged".to_owned());
            }
            Ok(Some(key))
        }
    }
}

impl P2pService {
    pub fn start(config: P2pConfig) -> P2pResult<Self> {
        let group_key = decode_group_key(config.group_key.as_deref())?;
        let device_id = SyncEngine::open(&config.db_path)?.device_id().to_owned();
        let listener = TcpListener::bind(("0.0.0.0", config.port))
            .or_else(|_| TcpListener::bind(("0.0.0.0", 0)))
            .map_err(|error| format!("cannot start the sync server: {error}"))?;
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
            port: AtomicU16::new(port),
            fast_kdf: config.fast_pairing_kdf,
            group_key: Mutex::new(group_key),
            pairing: Mutex::new(None),
            nonces: Mutex::new(HashMap::new()),
            nearby: Mutex::new(HashMap::new()),
            last_pull: Mutex::new(HashMap::new()),
            last_error: Mutex::new(None),
            changes_received: AtomicU64::new(0),
            sync_lock: Mutex::new(()),
            stop: AtomicBool::new(false),
            workers: Mutex::new(Vec::new()),
        });
        let server_shared = Arc::clone(&shared);
        let server = thread::Builder::new()
            .name("ledgera-sync-server".into())
            .spawn(move || serve(listener, server_shared))
            .map_err(|error| error.to_string())?;
        let service = Self {
            shared,
            server: Mutex::new(Some(server)),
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
        let workers = std::mem::take(&mut *lock(&self.shared.workers));
        for worker in workers {
            let _ = worker.join();
        }
    }

    pub fn port(&self) -> u16 {
        self.shared.port.load(Ordering::SeqCst)
    }

    pub fn device_id(&self) -> &str {
        &self.shared.device_id
    }

    fn has_peers(&self) -> bool {
        SyncEngine::attach(&self.shared.db_path)
            .and_then(|engine| engine.peers())
            .is_ok_and(|peers| !peers.is_empty())
    }

    pub fn status(&self) -> P2pStatus {
        let pairing = lock(&self.shared.pairing).clone();
        let open = pairing.as_ref().filter(|window| window.is_open());
        P2pStatus {
            running: lock(&self.server).is_some(),
            device_id: self.shared.device_id.clone(),
            device_name: self.shared.name.clone(),
            port: self.port(),
            // Showing a code creates the group key; the device counts as paired
            // only once another device has actually joined or been joined.
            paired: lock(&self.shared.group_key).is_some() && self.has_peers(),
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
        }
    }

    /// On the device that already syncs: start accepting one new device.
    /// Show the returned code on screen; store the returned key.
    pub fn open_pairing(&self) -> P2pResult<PairingInfo> {
        let group_key = {
            let mut key = lock(&self.shared.group_key);
            key.get_or_insert_with(|| crypto::new_group_key().to_vec())
                .clone()
        };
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
        })
    }

    pub fn close_pairing(&self) {
        *lock(&self.shared.pairing) = None;
    }

    /// On the new device: join the group of the device at `address`.
    ///
    /// An empty code means the device at `address` is already paired: its
    /// address is checked and remembered, and the two exchange changes. This
    /// is how a device reaches a peer that cannot be found by discovery, such
    /// as a virtual machine behind NAT with a forwarded port (`127.0.0.1:53320`).
    pub fn join(&self, address: &str, code: &str) -> P2pResult<JoinResult> {
        if code.trim().is_empty() {
            return self.connect_paired(address);
        }
        let client = PeerClient::new(address, &self.shared.device_id, None);
        let answer = client.pair(code, &self.shared.name, self.shared.fast_kdf)?;
        *lock(&self.shared.group_key) = Some(answer.group_key.clone());
        {
            let _guard = lock(&self.shared.sync_lock);
            let engine = SyncEngine::attach(&self.shared.db_path)?;
            engine.join_existing_group()?;
            engine.save_peer(&answer.device_id, Some(&answer.name), None, Some(address))?;
        }
        if let Some(discovery) = lock(&self.discovery).as_ref() {
            discovery.announce();
        }
        // Pairing has succeeded: the peer has spent its code and saved this
        // device. A failed first exchange must not lose the group key, so it
        // is reported through the status and retried by the next sync.
        let received = match self.shared.sync_with(
            &answer.device_id,
            address,
            Some(&answer.name),
            Exchange::Manual,
        ) {
            Ok(received) => received,
            Err(error) => {
                self.shared
                    .set_error(Some(format!("paired, but the first sync failed: {error}")));
                0
            }
        };
        Ok(JoinResult {
            group_key: crypto::b64e(&answer.group_key),
            peer_device_id: answer.device_id,
            peer_name: answer.name,
            received,
        })
    }

    fn connect_paired(&self, address: &str) -> P2pResult<JoinResult> {
        let group_key = lock(&self.shared.group_key)
            .clone()
            .ok_or("this device is not paired yet: enter the pairing code")?;
        let info = PeerClient::new(address, &self.shared.device_id, None).info()?;
        let device_id = info
            .get("device_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        if device_id == self.shared.device_id {
            return Err("this address leads to this device itself".to_owned());
        }
        let peer = SyncEngine::attach(&self.shared.db_path)?
            .peers()?
            .into_iter()
            .find(|peer| peer.device_id == device_id)
            .ok_or("the device at this address is not paired yet: enter the pairing code")?;
        // The address is saved only after the device answers with this
        // group's signature (inside the exchange), like a discovered one.
        let result = self
            .shared
            .sync_with(&device_id, address, None, Exchange::Manual);
        self.shared.set_error(result.as_ref().err().cloned());
        Ok(JoinResult {
            group_key: crypto::b64e(&group_key),
            peer_device_id: device_id,
            peer_name: peer.name,
            received: result?,
        })
    }

    /// Exchange changes with one peer now: pull its changes, then push ours.
    pub fn sync_with(&self, device_id: &str, address: &str) -> P2pResult<u64> {
        let result = self
            .shared
            .sync_with(device_id, address, None, Exchange::Manual);
        self.shared.set_error(result.as_ref().err().cloned());
        result
    }

    /// Exchange changes with every known peer, at its latest heard address.
    pub fn sync_all(&self) -> P2pResult<Vec<PeerSyncResult>> {
        let peers = SyncEngine::attach(&self.shared.db_path)?.peers()?;
        let nearby = lock(&self.shared.nearby).clone();
        let mut results = Vec::new();
        for peer in peers {
            if self.shared.stopping() {
                return Err(SYNC_STOPPED.to_owned());
            }
            let address = nearby
                .get(&peer.device_id)
                .map(|seen| seen.address.clone())
                .unwrap_or(peer.address.clone());
            if address.is_empty() {
                continue;
            }
            let outcome = self
                .shared
                .sync_with(&peer.device_id, &address, None, Exchange::Manual);
            results.push(PeerSyncResult {
                device_id: peer.device_id,
                name: peer.name,
                received: *outcome.as_ref().unwrap_or(&0),
                error: outcome.err(),
            });
        }
        let error = results.iter().find_map(|result| result.error.clone());
        self.shared.set_error(error);
        Ok(results)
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
            })
            .collect();
        devices.sort_by(|left, right| left.name.cmp(&right.name));
        devices
    }

    pub fn peers(&self) -> P2pResult<Vec<PeerInfo>> {
        let nearby = lock(&self.shared.nearby).clone();
        Ok(SyncEngine::attach(&self.shared.db_path)?
            .peers()?
            .into_iter()
            .map(|peer| {
                let seen = nearby
                    .get(&peer.device_id)
                    .filter(|seen| seen.at.elapsed() < NEARBY_TTL);
                PeerInfo {
                    online: seen.is_some(),
                    address: seen.map_or(peer.address, |seen| seen.address.clone()),
                    device_id: peer.device_id,
                    name: peer.name,
                    last_sync_at: peer.last_sync_at,
                }
            })
            .collect())
    }

    pub fn forget_peer(&self, device_id: &str) -> P2pResult<()> {
        SyncEngine::attach(&self.shared.db_path)?.forget_peer(device_id)
    }
}

impl Drop for P2pService {
    fn drop(&mut self) {
        self.stop();
    }
}

fn serve(listener: TcpListener, shared: Arc<Shared>) {
    while !shared.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, peer)) => {
                let shared = Arc::clone(&shared);
                let _ = thread::Builder::new()
                    .name("ledgera-sync-conn".into())
                    .spawn(move || handle_connection(&stream, &peer.ip().to_string(), &shared));
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => thread::sleep(Duration::from_millis(200)),
        }
    }
}

fn handle_connection(stream: &TcpStream, peer_ip: &str, shared: &Arc<Shared>) {
    let timeout = Some(Duration::from_secs(15));
    if stream.set_nonblocking(false).is_err()
        || stream.set_read_timeout(timeout).is_err()
        || stream.set_write_timeout(timeout).is_err()
    {
        return;
    }
    let (status, body, nonce) = match http::read_request(stream) {
        Ok(request) => {
            let (status, body) = shared.handle(&request, peer_ip);
            (status, body, request.header("x-ledgera-nonce").to_owned())
        }
        Err(error) => (400, json!({"error": error}), String::new()),
    };
    let body = body.to_string().into_bytes();
    let mut headers = Vec::new();
    if !nonce.is_empty()
        && let Some(keys) = shared.keys()
    {
        headers.push(("X-Ledgera-Sig", keys.sign_response(&nonce, status, &body)));
    }
    let _ = http::write_response(stream, status, &headers, &body);
}
