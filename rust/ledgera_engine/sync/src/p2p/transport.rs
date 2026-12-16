//! Wire format and HTTP client between devices on the local network.
//!
//! Endpoints (JSON):
//!
//! * `GET  /v1/info`                   public: device id, name, protocol version
//! * `GET  /v1/changes?since=&limit=`  signed: encrypted changes after a cursor
//! * `GET  /v1/push`                   signed: how far this device has the caller's feed
//! * `POST /v1/push`                   signed: the caller sends its own changes
//! * `POST /v1/notify`                 signed: "I have changes, pull from me"
//! * `GET  /v1/pair`                   public while pairing is open: Argon2 salt
//! * `POST /v1/pair`                   public while pairing is open: proof -> wrapped group key
//!
//! Requests between paired devices are signed with the group's auth key and
//! change payloads are encrypted end to end, so a device that is not paired
//! learns nothing but opaque ids and timestamps.
//!
//! An exchange is started by one device and runs both ways over its own
//! connections: it pulls the peer's changes, then pushes its own. The peer
//! never has to connect back, so a device behind NAT (a virtual machine, a
//! guest Wi-Fi) or a firewall still delivers its edits. `notify` remains
//! for peers of an older build that have no `/v1/push`.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

use super::P2pResult;
use super::crypto::{self, GroupKeys};
use super::engine::{Change, SyncEngine};
use super::http;

pub const PROTOCOL_VERSION: i64 = 1;
pub const DEFAULT_PORT: u16 = 53319;
pub const MAX_CLOCK_SKEW_S: i64 = 300;
pub const PAGE_LIMIT: usize = 500;
/// Changes per pushed page; the body is also kept under [`PUSH_BODY_BUDGET`].
pub const PUSH_PAGE_LIMIT: usize = 200;
/// Pushed pages stay well below the server's request limit (1 MiB).
pub const PUSH_BODY_BUDGET: usize = 768 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WireChange {
    pub seq: i64,
    pub entity: String,
    pub hlc: String,
    pub deleted: bool,
    pub blob: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangesPage {
    pub changes: Vec<WireChange>,
    pub has_more: bool,
    pub next: i64,
}

/// A page of the caller's own changes, sent with `POST /v1/push`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushPage {
    /// The cursor the page starts after; must not be ahead of the receiver's.
    pub since: i64,
    /// The cursor after this page.
    pub next: i64,
    pub changes: Vec<WireChange>,
}

/// What a receiver answers to a push: how far it now has the caller's feed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushAnswer {
    Accepted {
        cursor: i64,
    },
    /// The page starts after the receiver's cursor (it forgot this device or
    /// lost its data): send again from this cursor.
    Gap {
        cursor: i64,
    },
}

pub fn encrypt_change(keys: &GroupKeys, change: &Change) -> P2pResult<WireChange> {
    let entity = keys.entity_id(&change.table, &change.uuid);
    let payload = json!({"table": change.table, "uuid": change.uuid, "data": change.payload});
    Ok(WireChange {
        seq: change.lseq,
        blob: keys.seal(&entity, &change.hlc, change.deleted, &payload)?,
        entity,
        hlc: change.hlc.clone(),
        deleted: change.deleted,
    })
}

pub fn decrypt_change(keys: &GroupKeys, item: &WireChange) -> P2pResult<Change> {
    let payload = keys.open(&item.entity, &item.hlc, item.deleted, &item.blob)?;
    let table = payload
        .get("table")
        .and_then(Value::as_str)
        .ok_or("payload has no table")?;
    let uuid = payload
        .get("uuid")
        .and_then(Value::as_str)
        .ok_or("payload has no uuid")?;
    if keys.entity_id(table, uuid) != item.entity {
        return Err("entity id does not match the payload".to_owned());
    }
    Ok(Change {
        table: table.to_owned(),
        uuid: uuid.to_owned(),
        hlc: item.hlc.clone(),
        deleted: item.deleted,
        payload: payload.get("data").cloned().filter(|data| !data.is_null()),
        lseq: item.seq,
    })
}

pub fn now_s() -> i64 {
    super::hlc::wall_ms() / 1000
}

pub struct PeerClient {
    pub address: String,
    device_id: String,
    keys: Option<GroupKeys>,
}

#[derive(Debug, Clone)]
pub struct PairAnswer {
    pub group_key: Vec<u8>,
    pub device_id: String,
    pub name: String,
}

impl PeerClient {
    pub fn new(address: &str, device_id: &str, keys: Option<GroupKeys>) -> Self {
        Self {
            address: address.to_owned(),
            device_id: device_id.to_owned(),
            keys,
        }
    }

    fn request(
        &self,
        method: &str,
        target: &str,
        body: Option<&Value>,
        signed: bool,
    ) -> P2pResult<Value> {
        let (status, value) = self.request_status(method, target, body, signed)?;
        if status != 200 {
            let detail = value
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("request failed");
            return Err(format!("{method} {target} -> {status}: {detail}"));
        }
        Ok(value)
    }

    /// Like `request`, but a non-200 answer with a JSON body is returned with
    /// its status instead of as an error. Only 200 answers are signed, so the
    /// caller must not trust anything else in a non-200 body.
    fn request_status(
        &self,
        method: &str,
        target: &str,
        body: Option<&Value>,
        signed: bool,
    ) -> P2pResult<(u16, Value)> {
        let raw = body.map(Value::to_string).unwrap_or_default().into_bytes();
        let mut headers = Vec::new();
        let mut request_nonce = None;
        if signed {
            let keys = self.keys.as_ref().ok_or("this device is not paired")?;
            let ts = now_s();
            let nonce = crypto::b64e(&crypto::random_bytes::<16>());
            request_nonce = Some((keys, nonce.clone()));
            headers.push(("X-Ledgera-Device", self.device_id.clone()));
            headers.push(("X-Ledgera-Ts", ts.to_string()));
            headers.push((
                "X-Ledgera-Sig",
                keys.sign_request(method, target, ts, &nonce, &raw),
            ));
            headers.push(("X-Ledgera-Nonce", nonce));
        }
        let response = http::send(&self.address, method, target, &headers, &raw, TIMEOUT)?;
        if let Some((keys, nonce)) = request_nonce
            && response.status == 200
            && !keys.verify_response(
                &nonce,
                response.status,
                &response.body,
                response.header("x-ledgera-sig"),
            )
        {
            return Err(format!(
                "{method} {target}: the answer is not signed by this sync group"
            ));
        }
        let value: Value = serde_json::from_slice(&response.body)
            .map_err(|_| format!("{method} {target} -> {}: bad response", response.status))?;
        Ok((response.status, value))
    }

    pub fn info(&self) -> P2pResult<Value> {
        self.request("GET", "/v1/info", None, false)
    }

    pub fn changes(&self, since: i64, limit: usize) -> P2pResult<ChangesPage> {
        let value = self.request(
            "GET",
            &format!("/v1/changes?since={since}&limit={limit}"),
            None,
            true,
        )?;
        serde_json::from_value(value).map_err(|error| error.to_string())
    }

    /// How far the peer has this device's changes; `None` when the peer runs
    /// an older build without push (it then has to pull after a notify).
    pub fn push_cursor(&self) -> P2pResult<Option<i64>> {
        let (status, value) = self.request_status("GET", "/v1/push", None, true)?;
        match status {
            200 => value
                .get("cursor")
                .and_then(Value::as_i64)
                .map(Some)
                .ok_or_else(|| "GET /v1/push: answer has no cursor".to_owned()),
            404 if value.get("error").and_then(Value::as_str) == Some("not found") => Ok(None),
            _ => Err(format!(
                "GET /v1/push -> {status}: {}",
                value
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("request failed")
            )),
        }
    }

    pub fn push(&self, page: &PushPage) -> P2pResult<PushAnswer> {
        let body = serde_json::to_value(page).map_err(|error| error.to_string())?;
        let (status, value) = self.request_status("POST", "/v1/push", Some(&body), true)?;
        let cursor = value.get("cursor").and_then(Value::as_i64);
        match (status, cursor) {
            (200, Some(cursor)) => Ok(PushAnswer::Accepted { cursor }),
            // Unsigned, so only used as a hint to resend from an earlier point:
            // a forged gap can make this device resend, never skip changes.
            (409, Some(cursor)) if cursor >= 0 && cursor < page.since => {
                Ok(PushAnswer::Gap { cursor })
            }
            _ => Err(format!(
                "POST /v1/push -> {status}: {}",
                value
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("request failed")
            )),
        }
    }

    pub fn notify(&self, port: u16) -> P2pResult<()> {
        self.request("POST", "/v1/notify", Some(&json!({"port": port})), true)
            .map(|_| ())
    }

    /// Join the group of the device at this address using its pairing code.
    /// `fast` is this device's own setting (test builds only): a server cannot
    /// talk the client into the weak KDF and make the code cheaper to brute-force.
    pub fn pair(&self, code: &str, name: &str, fast: bool) -> P2pResult<PairAnswer> {
        let salt_info = self.request("GET", "/v1/pair", None, false)?;
        let salt = crypto::b64d(salt_info.get("salt").and_then(Value::as_str).unwrap_or(""))?;
        let key = crypto::pairing_key(code, &salt, fast)?;
        let answer = self.request(
            "POST",
            "/v1/pair",
            Some(&json!({
                "device_id": self.device_id,
                "name": name,
                "proof": crypto::pairing_proof(&key, &self.device_id),
            })),
            false,
        )?;
        let wrapped = answer
            .get("wrapped_key")
            .and_then(Value::as_str)
            .ok_or("pairing answer has no key")?;
        Ok(PairAnswer {
            group_key: crypto::unwrap_group_key(&key, wrapped)?,
            device_id: answer
                .get("device_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            name: answer
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        })
    }
}

/// Fetch and apply everything new on a peer. Returns the number of changes.
pub fn pull(
    engine: &SyncEngine,
    client: &PeerClient,
    peer_id: &str,
    keys: &GroupKeys,
) -> P2pResult<usize> {
    engine.ingest()?;
    let mut cursor = engine.peer_cursor(peer_id)?;
    let mut total = 0;
    loop {
        let page = client.changes(cursor, PAGE_LIMIT)?;
        let changes = page
            .changes
            .iter()
            .map(|item| decrypt_change(keys, item))
            .collect::<P2pResult<Vec<_>>>()?;
        if !changes.is_empty() {
            engine.apply(&changes)?;
            total += changes
                .iter()
                .filter(|change| !change.hlc.ends_with("-skip"))
                .count();
        }
        if page.has_more && page.next <= cursor {
            // The peer claims more but did not move the cursor: stop instead
            // of asking for the same page forever.
            return Err("a peer's change feed does not advance; try again later".to_owned());
        }
        cursor = page.next.max(cursor);
        engine.save_peer(peer_id, None, Some(cursor), None)?;
        if !page.has_more {
            return Ok(total);
        }
    }
}

/// Send everything the peer does not have yet from this device. Returns the
/// number of changes sent, or `None` when the peer has no push (older build).
pub fn push(
    engine: &SyncEngine,
    client: &PeerClient,
    keys: &GroupKeys,
) -> P2pResult<Option<usize>> {
    engine.ingest()?;
    let Some(mut cursor) = client.push_cursor()? else {
        return Ok(None);
    };
    let mut total = 0;
    let mut gaps = 0;
    loop {
        let (changes, _) = engine.changes_since(cursor, PUSH_PAGE_LIMIT)?;
        if changes.is_empty() {
            return Ok(Some(total));
        }
        let mut wire = Vec::with_capacity(changes.len());
        let mut size = 0;
        for change in &changes {
            let item = encrypt_change(keys, change)?;
            let item_size = serde_json::to_string(&item)
                .map_err(|error| error.to_string())?
                .len();
            if item_size > PUSH_BODY_BUDGET {
                return Err("a change is too large to send to a peer".to_owned());
            }
            if size + item_size > PUSH_BODY_BUDGET {
                break;
            }
            size += item_size;
            wire.push(item);
        }
        let next = wire.last().map_or(cursor, |item| item.seq);
        let sent = wire
            .iter()
            .filter(|item| !item.hlc.ends_with("-skip"))
            .count();
        let page = PushPage {
            since: cursor,
            next,
            changes: wire,
        };
        match client.push(&page)? {
            PushAnswer::Accepted { cursor: accepted } => {
                if accepted < next {
                    return Err(
                        "a peer does not accept this device's changes; try again later".to_owned(),
                    );
                }
                total += sent;
                cursor = accepted;
            }
            PushAnswer::Gap { cursor: from } => {
                gaps += 1;
                if gaps > 2 {
                    return Err(
                        "a peer keeps losing this device's changes; try again later".to_owned()
                    );
                }
                cursor = from;
            }
        }
    }
}
