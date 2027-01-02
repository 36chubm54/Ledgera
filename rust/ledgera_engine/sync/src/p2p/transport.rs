//! Wire format and HTTP client between devices on the local network.
//!
//! Endpoints (JSON):
//!
//! * `GET  /v1/info`                   public: device id, name, protocol version, `tls`
//! * `GET  /v1/cert`                   signed: the fingerprint of this device's TLS certificate
//! * `GET  /v1/changes?since=&limit=`  signed: encrypted changes after a cursor
//! * `GET  /v1/push`                   signed: how far this device has the caller's feed
//! * `POST /v1/push`                   signed: the caller sends its own changes
//! * `POST /v1/ack`                    signed: "I applied your feed up to `cursor`"
//! * `POST /v1/notify`                 signed: "I have changes, pull from me"
//! * `GET  /v1/pair`                   public while pairing is open: Argon2 salt
//! * `POST /v1/pair`                   public while pairing is open: proof -> wrapped group key
//!
//! Requests between paired devices are signed with the group's auth key and
//! change payloads are encrypted end to end, so a device that is not paired
//! learns nothing but opaque ids and timestamps.
//!
//! All of it runs over TLS 1.3 to the peer's pinned self-signed certificate
//! (`tls.rs`). There is no plain HTTP fallback: an unsigned `/v1/info` that
//! hid the `tls` flag must not be able to talk a device out of TLS.
//!
//! An exchange is started by one device and runs both ways over its own
//! connections: it pulls the peer's changes, then pushes its own. The peer
//! never has to connect back, so a device behind NAT (a virtual machine, a
//! guest Wi-Fi) or a firewall still delivers its edits. `notify` remains
//! for peers of an older build that have no `/v1/push`.

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use super::P2pResult;
use super::crypto::{self, GroupKeys};
use super::engine::{Change, Load, SKIP, SyncEngine, TableCounts, Versions, made_by};
use super::http;
use super::loading::{self, Track};
use super::schema::PAYLOAD_VERSION;
use super::tls;
use crate::group::Held;
use crate::intake::{self, Delivery, Page, Permit, Place};
use crate::{ErrorCode, SyncError};

pub const PROTOCOL_VERSION: i64 = 1;
pub const DEFAULT_PORT: u16 = 53319;
pub const MAX_CLOCK_SKEW_S: i64 = 300;
pub const PAGE_LIMIT: usize = 500;
/// Changes per pushed page; the body is also kept under [`PUSH_BODY_BUDGET`].
pub const PUSH_PAGE_LIMIT: usize = 200;
/// Pushed pages stay well below the server's request limit (1 MiB).
pub const PUSH_BODY_BUDGET: usize = 768 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);
/// A peer writes a whole ledger before it answers the last pushed page.
const LOAD_TIME: Duration = Duration::from_secs(150);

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
    /// The changes in one piece ([`pack`]), for a peer that asked for that;
    /// `changes` is empty then.
    #[serde(default)]
    pub packed: Option<String>,
    pub has_more: bool,
    pub next: i64,
    /// The serving ledger's base currency: amounts are stored in it, so
    /// ledgers with different ones must not exchange. Absent from older builds.
    #[serde(default)]
    pub base_currency: Option<String>,
    /// How many changes come after this page. Absent from builds before it.
    #[serde(default)]
    pub left: Option<u64>,
}

/// A page of the caller's own changes, sent with `POST /v1/push`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushPage {
    /// The cursor the page starts after; must not be ahead of the receiver's.
    pub since: i64,
    /// The cursor after this page.
    pub next: i64,
    pub changes: Vec<WireChange>,
    /// The changes in one piece ([`pack`]), for a receiver that says it reads
    /// that; `changes` is empty then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub packed: Option<String>,
    /// The sender's base currency (see [`ChangesPage::base_currency`]).
    #[serde(default)]
    pub base_currency: Option<String>,
    /// How many changes come after this page. A receiver that takes the feed
    /// from its start waits for the last page and applies all of them at
    /// once. Without it (older builds) every page is applied as it comes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<u64>,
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
    seal_change(keys, change, None)
}

/// `left`: how many more changes the author sends after this one, for a feed
/// whose pages do not say it themselves. Older builds pass over it.
pub(crate) fn seal_change(
    keys: &GroupKeys,
    change: &Change,
    left: Option<u64>,
) -> P2pResult<WireChange> {
    let entity = keys.entity_id(&change.table, &change.uuid);
    let mut payload = json!({"table": change.table, "uuid": change.uuid, "data": change.payload});
    // Inside the sealed payload: the base stamp names a version too.
    if let Some(base) = &change.base {
        payload["base"] = Value::String(base.clone());
    }
    if let Some(changed) = &change.changed {
        payload["changed"] = json!(changed);
    }
    if let Some(left) = left {
        payload["left"] = json!(left);
    }
    Ok(WireChange {
        seq: change.lseq,
        blob: keys.seal(&entity, &change.hlc, change.deleted, &payload)?,
        entity,
        hlc: change.hlc.clone(),
        deleted: change.deleted,
    })
}

/// A packed page may not grow beyond what a page of single changes may be.
const MAX_UNPACKED: u64 = super::http::MAX_RESPONSE_BODY as u64;

fn page_aad(since: i64, next: i64) -> Vec<u8> {
    format!("ledgera-page\u{1f}{since}\u{1f}{next}").into_bytes()
}

/// A page of the feed compressed and sealed as a whole. Sealed one by one the
/// changes do not compress, and a whole ledger is about ten times as large.
pub(crate) fn pack(
    keys: &GroupKeys,
    since: i64,
    next: i64,
    changes: &[Change],
) -> P2pResult<String> {
    let numbered: Vec<(i64, &Change)> = changes
        .iter()
        .map(|change| (change.lseq, change))
        .collect();
    seal_packed(keys, &numbered, &page_aad(since, next))
}

/// Compressed first and then sealed; `aad` as in [`GroupKeys::seal_bytes`].
pub(crate) fn seal_packed(
    keys: &GroupKeys,
    content: &impl Serialize,
    aad: &[u8],
) -> P2pResult<String> {
    let failed = |error: std::io::Error| error.to_string();
    let mut deflated = DeflateEncoder::new(Vec::new(), Compression::fast());
    let text = serde_json::to_vec(content).map_err(|error| error.to_string())?;
    deflated.write_all(&text).map_err(failed)?;
    keys.seal_bytes(&deflated.finish().map_err(failed)?, aad)
}

/// What [`seal_packed`] sealed.
pub(crate) fn open_packed<T: serde::de::DeserializeOwned>(
    keys: &GroupKeys,
    packed: &str,
    aad: &[u8],
) -> P2pResult<T> {
    let deflated = keys.open_bytes(packed, aad)?;
    let mut text = Vec::new();
    DeflateDecoder::new(deflated.as_slice())
        .take(MAX_UNPACKED)
        .read_to_end(&mut text)
        .map_err(|error| error.to_string())?;
    serde_json::from_slice(&text).map_err(|error| error.to_string().into())
}

pub(crate) fn unpack(
    keys: &GroupKeys,
    since: i64,
    next: i64,
    packed: &str,
) -> P2pResult<Vec<Change>> {
    let numbered: Vec<(i64, Change)> = open_packed(keys, packed, &page_aad(since, next))?;
    Ok(numbered
        .into_iter()
        .map(|(lseq, change)| Change { lseq, ..change })
        .collect())
}

pub fn decrypt_change(keys: &GroupKeys, item: &WireChange) -> P2pResult<Change> {
    Ok(open_change(keys, item)?.0)
}

/// The change and what [`seal_change`] was told is left after it.
pub(crate) fn open_change(keys: &GroupKeys, item: &WireChange) -> P2pResult<(Change, Option<u64>)> {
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
        return Err("entity id does not match the payload".into());
    }
    let left = payload.get("left").and_then(Value::as_u64);
    let change = Change {
        table: table.to_owned(),
        uuid: uuid.to_owned(),
        hlc: item.hlc.clone(),
        deleted: item.deleted,
        payload: payload.get("data").cloned().filter(|data| !data.is_null()),
        lseq: item.seq,
        base: payload
            .get("base")
            .and_then(Value::as_str)
            .map(str::to_owned),
        changed: payload
            .get("changed")
            .and_then(|changed| serde_json::from_value(changed.clone()).ok()),
    };
    Ok((change, left))
}

/// A paired device answers with another group's hint: it changed the group
/// key (it revoked a device) and this one has to join it again with a code.
pub(crate) fn key_changed() -> SyncError {
    ErrorCode::KeyChanged
        .because("the other device changed the sync key: join its group again with a pairing code")
}

/// Refuse to exchange when both ledgers name a base currency and they differ.
pub fn check_base_currency(local: Option<&str>, remote: Option<&str>) -> P2pResult<()> {
    match (local, remote) {
        (Some(local), Some(remote)) if !local.eq_ignore_ascii_case(remote.trim()) => {
            Err(ErrorCode::BaseCurrency.because(format!(
                "the devices use different base currencies ({local} here, {} on the other device)",
                remote.trim().to_uppercase()
            )))
        }
        _ => Ok(()),
    }
}

pub fn now_s() -> i64 {
    super::hlc::wall_ms() / 1000
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Not signed: it only picks the words of a refusal.
pub(crate) const LEDGER_HEADER: &str = "X-Ledgera-Ledger";

pub struct PeerClient {
    pub address: String,
    device_id: String,
    /// The number of this device's ledger, empty for one from before profiles.
    ledger: String,
    keys: Option<GroupKeys>,
    /// The fingerprint the peer must present: pinned earlier, vouched for by
    /// the group in this session, or (pairing only) the first one seen.
    cert: Mutex<Option<String>>,
    /// `cert` is confirmed for this session, so a mismatch is not a hint to
    /// ask the group again but a different machine.
    vouched: AtomicBool,
    /// The peer refused because the group's ledger has a number now.
    renumbered: AtomicBool,
    patience: Mutex<Duration>,
}

/// What `GET /v1/pair` says while a device shows a pairing code.
#[derive(Debug, Clone)]
pub struct PairingOpening {
    pub salt: Vec<u8>,
    /// The host's base currency; `None` from a build that does not send it.
    pub base_currency: Option<String>,
    /// The hint of the host's group, as in its announcements; `None` likewise.
    pub group: Option<String>,
    /// The payload version the host reads; `None` likewise.
    pub reads: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct PairAnswer {
    pub group_key: Vec<u8>,
    pub device_id: String,
    pub name: String,
    /// The host's TLS fingerprint, bound into the proof.
    pub cert: Option<String>,
    /// Fingerprints of the group's earlier keys (none from an older build).
    pub past: Vec<String>,
    /// The number of the group's ledger; empty for one from before profiles.
    pub ledger: String,
}

/// The strings of a JSON list; anything else counts as an empty one.
pub(crate) fn text_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

impl PeerClient {
    pub fn new(address: &str, device_id: &str, keys: Option<GroupKeys>) -> Self {
        Self {
            address: address.to_owned(),
            device_id: device_id.to_owned(),
            ledger: String::new(),
            keys,
            cert: Mutex::new(None),
            vouched: AtomicBool::new(false),
            renumbered: AtomicBool::new(false),
            patience: Mutex::new(TIMEOUT),
        }
    }

    /// How long an answer may take.
    #[must_use]
    pub(crate) fn with_patience(self, patience: Duration) -> Self {
        self.set_patience(patience);
        self
    }

    fn set_patience(&self, patience: Duration) {
        *lock(&self.patience) = patience;
    }

    /// A step of pairing by one tap (`super::ask`). A build from before it
    /// does not know the address.
    pub(crate) fn ask(&self, method: &str, target: &str, body: Option<&Value>) -> P2pResult<Value> {
        let (status, answer) = self.request_status(method, target, body, false)?;
        match status {
            200 => Ok(answer),
            404 => Err(ErrorCode::PeerOutdated.because("the device cannot be asked to connect")),
            _ => Err(self.refused(&format!("{method} {target}"), status, &answer)),
        }
    }

    /// Say which ledger the requests are about: the peer may have another one
    /// open. Without it they are about the one from before profiles.
    #[must_use]
    pub fn for_ledger(mut self, number: String) -> Self {
        self.ledger = number;
        self
    }

    pub(crate) fn told_renumbered(&self) -> bool {
        self.renumbered.load(Ordering::SeqCst)
    }

    /// Talk to a peer whose fingerprint is pinned: TLS only. `None` keeps the
    /// client as it is (the peer has not shown a certificate yet).
    #[must_use]
    pub fn with_cert(mut self, cert: Option<String>) -> Self {
        if let Some(cert) = cert.filter(|cert| !cert.is_empty()) {
            self.cert = Mutex::new(Some(cert));
        }
        self
    }

    /// The peer's fingerprint to pin after a successful exchange; `None`
    /// before the first TLS connection.
    pub fn cert(&self) -> Option<String> {
        lock(&self.cert).clone()
    }

    fn signed_headers(
        &self,
        keys: &GroupKeys,
        method: &str,
        target: &str,
        raw: &[u8],
    ) -> (Vec<(&'static str, String)>, String) {
        let ts = now_s();
        let nonce = crypto::b64e(&crypto::random_bytes::<16>());
        let mut headers = vec![
            ("X-Ledgera-Device", self.device_id.clone()),
            ("X-Ledgera-Ts", ts.to_string()),
            (
                "X-Ledgera-Sig",
                keys.sign_request(&self.device_id, method, target, ts, &nonce, raw),
            ),
            ("X-Ledgera-Nonce", nonce.clone()),
        ];
        if !self.ledger.is_empty() {
            headers.push((LEDGER_HEADER, self.ledger.clone()));
        }
        (headers, nonce)
    }

    /// Ask the peer to confirm, with the group's signature, the certificate
    /// this very connection saw. Only a member of the group can sign the
    /// answer, so a changed certificate (reinstall, restored ledger) is
    /// accepted and an intercepted connection is refused.
    fn vouch(&self) -> P2pResult<()> {
        let keys = self
            .keys
            .as_ref()
            .ok_or_else(|| ErrorCode::NotPaired.because("this device is not paired"))?;
        let (headers, nonce) = self.signed_headers(keys, "GET", "/v1/cert", b"");
        let dial = tls::Dial::new(None);
        let response = http::send_tls(
            &self.address,
            "GET",
            "/v1/cert",
            &headers,
            b"",
            TIMEOUT,
            &dial,
        )?;
        if response.status != 200 {
            let answer = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
            return Err(self.refused("GET /v1/cert", response.status, &answer));
        }
        if !keys.verify_response(
            &nonce,
            200,
            &response.body,
            response.header("x-ledgera-sig"),
        ) {
            return Err(ErrorCode::Certificate.because(format!(
                "{}: the device's certificate is not confirmed by this sync group",
                self.address
            )));
        }
        let claimed = serde_json::from_slice::<Value>(&response.body)
            .ok()
            .and_then(|value| value.get("cert").and_then(Value::as_str).map(str::to_owned));
        let seen = dial.seen();
        if claimed.is_none() || claimed != seen {
            return Err(ErrorCode::Certificate.because(format!(
                "{}: the certificate does not belong to the device; the connection may be intercepted",
                self.address
            )));
        }
        *lock(&self.cert) = seen;
        self.vouched.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn send_tls(
        &self,
        method: &str,
        target: &str,
        headers: &[(&str, String)],
        raw: &[u8],
    ) -> P2pResult<http::Response> {
        let paired = self.keys.is_some();
        if paired && lock(&self.cert).is_none() {
            // First TLS contact inside the group: confirm the certificate
            // before sending anything else over it.
            self.vouch()?;
        }
        let patience = *lock(&self.patience);
        let dial = tls::Dial::new(lock(&self.cert).clone());
        match http::send_tls(&self.address, method, target, headers, raw, patience, &dial) {
            Ok(response) => {
                if dial.expected.is_none() {
                    // Pairing: keep the first certificate for the rest of it;
                    // the proof of the code binds it.
                    *lock(&self.cert) = dial.seen();
                }
                Ok(response)
            }
            Err(_) if paired && dial.mismatched() && !self.vouched.load(Ordering::SeqCst) => {
                // The pinned certificate changed: accept the new one only if
                // the group vouches for it, then send the request again.
                self.vouch()?;
                let dial = tls::Dial::new(lock(&self.cert).clone());
                http::send_tls(&self.address, method, target, headers, raw, patience, &dial)
            }
            Err(error) => Err(error),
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
            return Err(self.refused(&format!("{method} {target}"), status, &value));
        }
        Ok(value)
    }

    /// The error of a non-200 answer. Another group's hint means that the
    /// other device changed the key.
    fn refused(&self, request: &str, status: u16, answer: &Value) -> SyncError {
        if let (Some(keys), Some(tag)) =
            (&self.keys, answer.get("renumbered").and_then(Value::as_str))
            && tag == keys.renumbered_tag()
        {
            self.renumbered.store(true, Ordering::SeqCst);
        }
        if status == 401
            && let (Some(keys), Some(theirs)) =
                (&self.keys, answer.get("group").and_then(Value::as_str))
            && !theirs.is_empty()
            && theirs != keys.group_hint()
        {
            return key_changed();
        }
        SyncError::from_peer(request, status, answer)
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
            let keys = self
                .keys
                .as_ref()
                .ok_or_else(|| ErrorCode::NotPaired.because("this device is not paired"))?;
            let (signed_headers, nonce) = self.signed_headers(keys, method, target, &raw);
            headers = signed_headers;
            request_nonce = Some((keys, nonce));
        }
        let response = self.send_tls(method, target, &headers, &raw)?;
        if let Some((keys, nonce)) = request_nonce
            && response.status == 200
            && !keys.verify_response(
                &nonce,
                response.status,
                &response.body,
                response.header("x-ledgera-sig"),
            )
        {
            return Err(
                format!("{method} {target}: the answer is not signed by this sync group").into(),
            );
        }
        let value: Value = serde_json::from_slice(&response.body)
            .map_err(|_| format!("{method} {target} -> {}: bad response", response.status))?;
        Ok((response.status, value))
    }

    pub fn info(&self) -> P2pResult<Value> {
        self.request("GET", "/v1/info", None, false)
    }

    /// Makes sure that `device_id` answers here, and not another device of the
    /// group that has taken its address, or this one: the group's signature is
    /// the same for all of them, while the places in the feeds are not.
    ///
    /// `/v1/info` is not signed, but it comes over the connection whose
    /// certificate the group vouches for. From here on only that certificate
    /// will do, so nobody else can take over in the middle of an exchange.
    pub(crate) fn expect_device(&self, device_id: &str) -> P2pResult<()> {
        let info = self.info()?;
        if info.get("device_id").and_then(Value::as_str) == Some(device_id) {
            self.vouched.store(true, Ordering::SeqCst);
            return Ok(());
        }
        // Another ledger open over there has an id of its own, and a device out
        // of the group has a reason to give: a signed request tells.
        self.request("GET", "/v1/cert", None, true)?;
        Err(ErrorCode::Unreachable.because(format!(
            "{}: another device of the group answers at this address",
            self.address
        )))
    }

    pub fn changes(&self, since: i64, limit: usize) -> P2pResult<ChangesPage> {
        self.changes_as(since, limit, "")
    }

    /// The page packed, if the peer can: an older build sends single changes.
    pub fn packed_changes(&self, since: i64, limit: usize) -> P2pResult<ChangesPage> {
        self.changes_as(since, limit, "&packed=1")
    }

    /// The same for a feed read from its start: later pages, too, bring this
    /// device its own versions. An older build sends placeholders for them.
    pub(crate) fn whole_changes(&self, since: i64, limit: usize) -> P2pResult<ChangesPage> {
        self.changes_as(since, limit, "&packed=1&whole=1")
    }

    fn changes_as(&self, since: i64, limit: usize, how: &str) -> P2pResult<ChangesPage> {
        let value = self.request(
            "GET",
            &format!("/v1/changes?since={since}&limit={limit}{how}"),
            None,
            true,
        )?;
        serde_json::from_value(value).map_err(|error| error.to_string().into())
    }

    /// How far the peer has this device's changes; `None` when the peer runs
    /// an older build without push (it then has to pull after a notify).
    pub fn push_cursor(&self) -> P2pResult<Option<i64>> {
        Ok(self.push_start()?.map(|(cursor, _)| cursor))
    }

    /// The same, and whether the peer reads packed pages.
    fn push_start(&self) -> P2pResult<Option<(i64, bool)>> {
        let (status, value) = self.request_status("GET", "/v1/push", None, true)?;
        match status {
            200 => value
                .get("cursor")
                .and_then(Value::as_i64)
                .map(|cursor| Some((cursor, value.get("packed") == Some(&Value::Bool(true)))))
                .ok_or_else(|| "GET /v1/push: answer has no cursor".into()),
            404 if value.get("error").and_then(Value::as_str) == Some("not found") => Ok(None),
            _ => Err(self.refused("GET /v1/push", status, &value)),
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
            _ => Err(self.refused("POST /v1/push", status, &value)),
        }
    }

    /// Tell the peer this device applied its feed up to `cursor`, so its
    /// count of changes still to send drops to what is really left. A peer
    /// of an older build has no such endpoint; that is not an error.
    pub fn ack(&self, cursor: i64) -> P2pResult<()> {
        let (status, value) =
            self.request_status("POST", "/v1/ack", Some(&json!({"cursor": cursor})), true)?;
        match status {
            200 => Ok(()),
            404 if value.get("error").and_then(Value::as_str) == Some("not found") => Ok(()),
            _ => Err(self.refused("POST /v1/ack", status, &value)),
        }
    }

    pub fn notify(&self, port: u16) -> P2pResult<()> {
        self.request("POST", "/v1/notify", Some(&json!({"port": port})), true)
            .map(|_| ())
    }

    /// This device has taken its joining back: the peer need not list it. A
    /// build that does not know the request goes on listing it.
    pub(crate) fn left(&self) -> P2pResult<()> {
        self.request("POST", "/v1/left", None, true).map(|_| ())
    }

    /// Join the group of the device at this address using its pairing code.
    /// `fast` is this device's own setting (test builds only): a server cannot
    /// talk the client into the weak KDF and make the code cheaper to brute-force.
    /// `own_cert` is this device's TLS fingerprint, sent so the host pins it.
    pub fn pair(
        &self,
        code: &str,
        name: &str,
        own_cert: &str,
        fast: bool,
    ) -> P2pResult<PairAnswer> {
        let opening = self.pairing_opening()?;
        self.pair_with(&opening, code, name, own_cert, fast, None)
    }

    /// Step one of pairing (`GET /v1/pair`): the code's salt and the host's
    /// base currency, checked before a guess spends one of the attempts.
    pub fn pairing_opening(&self) -> P2pResult<PairingOpening> {
        let salt_info = self.request("GET", "/v1/pair", None, false)?;
        Ok(PairingOpening {
            salt: crypto::b64d(salt_info.get("salt").and_then(Value::as_str).unwrap_or(""))?,
            base_currency: salt_info
                .get("base_currency")
                .and_then(Value::as_str)
                .map(|code| code.trim().to_uppercase()),
            group: salt_info
                .get("group")
                .and_then(Value::as_str)
                .map(str::to_owned),
            reads: salt_info.get("reads").and_then(Value::as_i64),
        })
    }

    /// Step two of pairing: prove the code and receive the group key.
    /// `base_currency` is this device's, sent so the host can refuse a ledger
    /// in another currency as well.
    pub fn pair_with(
        &self,
        opening: &PairingOpening,
        code: &str,
        name: &str,
        own_cert: &str,
        fast: bool,
        base_currency: Option<&str>,
    ) -> P2pResult<PairAnswer> {
        let salt = &opening.salt;
        let key = crypto::pairing_key(code, salt, fast)?;
        // `GET /v1/pair` ran over TLS, so the host's certificate is known.
        let host_cert = self
            .cert()
            .ok_or_else(|| ErrorCode::Insecure.because("no secure connection to the device"))?;
        let mut request = json!({
            "device_id": self.device_id,
            "name": name,
            "cert": own_cert,
            "proof": crypto::pairing_proof_tls(&key, &self.device_id, &host_cert, own_cert),
            // This build understands the number of a ledger.
            "ledgers": true,
            "reads": PAYLOAD_VERSION,
        });
        if let (Some(base), Some(object)) = (base_currency, request.as_object_mut()) {
            object.insert("base_currency".to_owned(), Value::String(base.to_owned()));
        }
        let answer = self.request("POST", "/v1/pair", Some(&request), false)?;
        let wrapped = answer
            .get("wrapped_key")
            .and_then(Value::as_str)
            .ok_or("pairing answer has no key")?;
        let ledger = match answer.get("wrapped_ledger").and_then(Value::as_str) {
            Some(wrapped) => crypto::unwrap_ledger_number(&key, wrapped)?,
            None => String::new(),
        };
        Ok(PairAnswer {
            ledger,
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
            cert: Some(host_cert),
            past: text_list(answer.get("past")),
        })
    }
}

/// Serialises this device's writes to its own ledger during sync. Network
/// requests run without it, so two devices exchanging with each other at the
/// same time never wait on each other's lock (only on short database work).
pub type DbLock = std::sync::Mutex<()>;

/// The feed of one peer, asked page by page.
struct PeerFeed<'a, P: Permit> {
    client: &'a PeerClient,
    peer: PeerPlace<'a>,
    keys: &'a GroupKeys,
    permit: &'a P,
    start: Option<i64>,
    /// Read from its start to its end.
    whole: bool,
    /// What a whole load brought.
    versions: Versions,
    track: Option<&'a Track<'a>>,
}

/// The cursor of a peer's feed. Pushing and pulling share it, so they never
/// resend or skip anything between them.
pub(crate) struct PeerPlace<'a>(pub &'a str);

impl Place for PeerPlace<'_> {
    fn feed(&self) -> &str {
        self.0
    }

    fn through(&self, engine: &SyncEngine) -> P2pResult<i64> {
        engine.peer_cursor(self.0)
    }

    fn moved(
        &self,
        engine: &SyncEngine,
        _held: &Held<'_>,
        through: i64,
        _quiet: bool,
    ) -> P2pResult<()> {
        engine.save_peer(self.0, None, Some(through), None)
    }

    fn read_again(&self, engine: &SyncEngine) -> P2pResult<()> {
        engine.read_peer_again(self.0)
    }
}

impl<P: Permit> Permit for PeerFeed<'_, P> {
    fn ledger(&self) -> &DbLock {
        self.permit.ledger()
    }

    fn check(&self) -> P2pResult<()> {
        self.permit.check()
    }
}

impl<P: Permit> Place for PeerFeed<'_, P> {
    fn feed(&self) -> &str {
        self.peer.feed()
    }

    fn through(&self, engine: &SyncEngine) -> P2pResult<i64> {
        self.peer.through(engine)
    }

    fn moved(
        &self,
        engine: &SyncEngine,
        held: &Held<'_>,
        through: i64,
        quiet: bool,
    ) -> P2pResult<()> {
        self.peer.moved(engine, held, through, quiet)
    }

    fn read_again(&self, engine: &SyncEngine) -> P2pResult<()> {
        self.peer.read_again(engine)
    }
}

impl<P: Permit> Delivery for PeerFeed<'_, P> {
    fn fetch(&mut self, _engine: &SyncEngine, since: i64) -> P2pResult<Page> {
        self.start.get_or_insert(since);
        self.whole |= since == 0;
        let page = if self.whole {
            self.client.whole_changes(since, PAGE_LIMIT)?
        } else {
            self.client.packed_changes(since, PAGE_LIMIT)?
        };
        if let Some(track) = self.track {
            track.note_left(page.left.unwrap_or(0));
        }
        Ok(Page {
            // Both devices hold the same key: a change that does not open is
            // damaged, and the page is refused as a whole.
            changes: match &page.packed {
                Some(packed) => unpack(self.keys, since, page.next, packed)?,
                None => page
                    .changes
                    .iter()
                    .map(|item| decrypt_change(self.keys, item))
                    .collect::<P2pResult<_>>()?,
            },
            next: page.next,
            more: page.has_more,
            base_currency: page.base_currency,
            left: page.left,
        })
    }

    fn whole(&self) -> bool {
        true
    }

    fn whole_taken(&mut self, load: &Load) {
        self.versions = load.versions();
    }

    fn loaded(&self, percent: Option<u8>) -> P2pResult<()> {
        self.track.map_or(Ok(()), |track| track.show(percent))
    }

    fn taken(&mut self, _since: i64, page: &Page) -> P2pResult<()> {
        if !page.more && self.start.is_some_and(|start| page.next > start) {
            // Only the peer's count of changes to send depends on it: what
            // was applied here stays applied if this fails.
            let _ = self.client.ack(page.next);
        }
        Ok(())
    }
}

/// Exchanges on a ledger nothing else works with.
struct Alone(DbLock);

impl Permit for Alone {
    fn ledger(&self) -> &DbLock {
        &self.0
    }

    fn check(&self) -> P2pResult<()> {
        Ok(())
    }
}

/// Fetch and apply everything new on a peer, adding to `received` the changes
/// that took effect here, by table (versions this device already held do not
/// count).
pub(crate) fn pull_counted(
    engine: &SyncEngine,
    client: &PeerClient,
    peer_id: &str,
    keys: &GroupKeys,
    permit: &impl Permit,
    track: Option<&Track<'_>>,
    received: &mut TableCounts,
) -> P2pResult<Versions> {
    let mut feed = PeerFeed {
        client,
        peer: PeerPlace(peer_id),
        keys,
        permit,
        start: None,
        whole: false,
        versions: Versions::new(),
        track,
    };
    intake::take_all(engine, &mut feed, received)?;
    Ok(feed.versions)
}

pub fn pull(
    engine: &SyncEngine,
    client: &PeerClient,
    peer_id: &str,
    keys: &GroupKeys,
) -> P2pResult<usize> {
    let mut counts = TableCounts::new();
    let alone = Alone(DbLock::default());
    pull_counted(engine, client, peer_id, keys, &alone, None, &mut counts)?;
    Ok(counts.values().map(|count| *count as usize).sum())
}

/// What a push delivered: the changes the peer did not have, by table, and
/// how far into this device's journal the peer now holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PushReport {
    pub sent: TableCounts,
    pub cursor: i64,
}

/// Send everything the peer does not have yet from this device. Returns the
/// number of changes sent, or `None` when the peer has no push (older build).
pub fn push(
    engine: &SyncEngine,
    client: &PeerClient,
    keys: &GroupKeys,
) -> P2pResult<Option<usize>> {
    Ok(
        push_counted(engine, client, keys, None, &Versions::new(), &Alone(DbLock::default()), None)?
            .map(|report| report.sent.values().map(|count| *count as usize).sum()),
    )
}

/// [`push`] with the changes counted by table. Versions that came from
/// `peer_id` itself, or that it has just `brought`, go back only as placeholders
/// and are not counted: a ledger may hold years of entries made on a third
/// device. The
/// permit is asked before every page: a revoked device gets no other.
pub(crate) fn push_counted(
    engine: &SyncEngine,
    client: &PeerClient,
    keys: &GroupKeys,
    peer_id: Option<&str>,
    brought: &Versions,
    permit: &impl Permit,
    track: Option<&Track<'_>>,
) -> P2pResult<Option<PushReport>> {
    let base = permit.step(|_| {
        engine.ingest()?;
        engine.base_currency()
    })?;
    let Some((mut cursor, packs)) = client.push_start()? else {
        return Ok(None);
    };
    // The peer checks the time of a signed request.
    permit.step(|_| engine.clock_is_right())?;
    // Sealed one by one, a ledger is ten times as large: minutes on a phone's
    // own access point.
    let limit = if packs { PAGE_LIMIT } else { PUSH_PAGE_LIMIT };
    let mut total = TableCounts::new();
    let mut gaps = 0;
    // The peer has nothing yet: it writes all of it down at the last page.
    let mut whole = cursor == 0;
    let mut delivered = 0;
    loop {
        // Versions the peer wrote itself and other placeholders only move its
        // cursor, and `next` does that alone: a device that has just taken a
        // whole ledger does not send it back entry by entry.
        let mut wire = Vec::new();
        let mut whole_page = Vec::new();
        let mut size = 0;
        let mut sent = TableCounts::new();
        let mut next = cursor;
        let mut more = true;
        // From the start the peer gets its own versions too: it may have lost
        // them (see `Place::read_again`).
        let known = |uuid: &str, stamp: &str| {
            (!whole && peer_id.is_some_and(|peer| made_by(stamp, peer)))
                || brought.get(uuid).is_some_and(|had| had == stamp)
        };
        while more {
            let (changes, rest) =
                permit.step(|_| engine.changes_unknown_to(next, limit, &known))?;
            more = rest;
            for change in changes {
                if change.hlc.ends_with(SKIP) {
                    next = change.lseq;
                    continue;
                }
                let item = if packs {
                    None
                } else {
                    Some(encrypt_change(keys, &change)?)
                };
                let item_size = match &item {
                    Some(item) => serde_json::to_string(item),
                    None => serde_json::to_string(&change),
                }
                .map_err(|error| error.to_string())?
                .len();
                if item_size > PUSH_BODY_BUDGET {
                    return Err("a change is too large to send to a peer".into());
                }
                if size + item_size > PUSH_BODY_BUDGET || wire.len() + whole_page.len() == limit {
                    more = false;
                    break;
                }
                next = change.lseq;
                size += item_size;
                if peer_id.is_none_or(|peer| !made_by(&change.hlc, peer)) {
                    *sent.entry(change.table.clone()).or_default() += 1;
                }
                match item {
                    Some(item) => wire.push(item),
                    None => whole_page.push(change),
                }
            }
        }
        if next == cursor {
            return Ok(Some(PushReport {
                sent: total,
                cursor,
            }));
        }
        let left = permit.step(|_| engine.left_after(next))?;
        if whole && left == 0 {
            // The answer comes after the peer has written the whole ledger.
            client.set_patience(LOAD_TIME);
        }
        delivered += (wire.len() + whole_page.len()) as u64;
        let page = PushPage {
            since: cursor,
            next,
            changes: wire,
            packed: packs
                .then(|| pack(keys, cursor, next, &whole_page))
                .transpose()?,
            base_currency: base.clone(),
            left: Some(left),
        };
        match client.push(&page)? {
            PushAnswer::Accepted { cursor: accepted } => {
                if accepted < next {
                    return Err(
                        "a peer does not accept this device's changes; try again later".into(),
                    );
                }
                for (table, count) in sent {
                    *total.entry(table).or_default() += count;
                }
                cursor = accepted;
                if let (Some(track), Some(peer)) = (track, peer_id) {
                    track.note_reached(peer, cursor);
                }
                if let Some(track) = track.filter(|_| whole) {
                    track.show(loading::sent(delivered, left))?;
                }
            }
            PushAnswer::Gap { cursor: from } => {
                gaps += 1;
                if gaps > 2 {
                    return Err("a peer keeps losing this device's changes; try again later".into());
                }
                cursor = from;
                whole = from == 0;
                delivered = 0;
            }
        }
    }
}

#[cfg(test)]
mod pack_tests {
    use super::*;

    fn change(seq: i64) -> Change {
        Change {
            table: "records".into(),
            uuid: format!("5a1c0f4e-0000-4000-8000-{seq:012}"),
            hlc: format!("{seq:015}-0000-device"),
            deleted: seq % 7 == 0,
            payload: (seq % 7 != 0).then(|| json!({"v": 1, "fields": {"category": "Food", "note": seq}})),
            lseq: seq,
            base: (seq % 2 == 0).then(|| "base".into()),
            changed: (seq % 2 == 0).then(|| vec!["note".into()]),
        }
    }

    #[test]
    fn a_packed_page_is_the_same_changes_in_a_fraction_of_the_bytes() {
        let keys = GroupKeys::from_group_key(&[7; 32]).unwrap();
        let changes: Vec<_> = (11..=510).map(change).collect();
        let packed = pack(&keys, 10, 510, &changes).unwrap();
        assert_eq!(unpack(&keys, 10, 510, &packed).unwrap(), changes);
        let single: Vec<_> = changes
            .iter()
            .map(|change| encrypt_change(&keys, change).unwrap())
            .collect();
        assert!(packed.len() * 5 < serde_json::to_string(&single).unwrap().len());

        // Neither another place in the feed nor another group's key opens it.
        assert!(unpack(&keys, 0, 510, &packed).is_err());
        assert!(unpack(&keys, 10, 511, &packed).is_err());
        let others = GroupKeys::from_group_key(&[8; 32]).unwrap();
        assert!(unpack(&others, 10, 510, &packed).is_err());
    }
}
