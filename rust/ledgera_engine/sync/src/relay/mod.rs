//! Sync through the cloud relay, for devices that are not on one network.
//!
//! The relay is one more way to the same group: changes are encrypted with
//! the group key exactly as on the local network (`p2p::transport`), the relay
//! keeps them until every device of the account has them, and each device
//! applies them with the same last-writer-wins rules. It runs next to the
//! local-network service and shares its group key and ledger lock
//! (`p2p::HostLink`), so the two never write to the ledger at once.
//!
//! Two cursors live in `sync_state`: `relay_pull_seq` (how far into the
//! relay's feed this device has applied) and `relay_push_lseq` (how far into
//! this device's journal the relay has). Changes that arrived from the relay
//! are not sent back to it.
//!
//! A new device gets the group key by pairing through the relay: the device
//! that has it shows a code, the new one sends a proof of the code, and the
//! key comes back wrapped with a key stretched from the code (Argon2id), as
//! on the local network. See `docs/sync-relay.md`.

pub mod client;
pub mod google;
pub mod recovery;

use rusqlite::OptionalExtension;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::group;
use crate::p2p::crypto::{self, GroupKeys, key_fingerprint};
use crate::p2p::transport::{self, PAGE_LIMIT, PUSH_BODY_BUDGET, PUSH_PAGE_LIMIT, WireChange};
use crate::p2p::{HostLink, P2pResult, SyncEngine};
pub use client::{Account, RelayClient, RelayDevice, SIGNED_OUT, SignIn};
use client::{RelayChange, RelayMessage};

const OTHER_GROUP: &str = "a change in the cloud cannot be read with this group's key";
const STALE_DEVICE: &str =
    "changes from a device with an old group key were skipped: pair that device again";
const PULLER: &str = "ledgera-relay-pull";
const KEY_FP_KEY: &str = "relay_key_fp";
const KEY_MARK: &str = "key:";
/// A device that restored the group with the recovery key, was away longer than
/// the relay keeps changes or signed in with a group key it already had, asks
/// the others, through the feed (which keeps it until all of them took it), to
/// send their whole ledger again.
const RESYNC_MARK: &str = "resync:";
/// Markers of new keys signed with the keys they replaced, one a line, not
/// sent yet (see [`note_key_move`]).
const KEY_MOVES_KEY: &str = "relay_key_moves";
/// Signatures of the last `resync:` markers this device answered.
const RESYNC_SEEN_KEY: &str = "relay_resync_seen";
const RESYNC_SEEN_LIMIT: usize = 50;
/// Fingerprint of the key a revoke replaced: the recovery copy of it goes.
const DEAD_COPY_KEY: &str = "relay_dead_copy";
const PULL_KEY: &str = "relay_pull_seq";
const PUSH_KEY: &str = "relay_push_lseq";
const ACCOUNT_KEY: &str = "relay_account";
/// When the relay registered this device. Another time means that it was signed
/// out in between and the relay kept nothing for it.
const JOINED_KEY: &str = "relay_joined";
/// "1" until this device has asked the others for their whole ledger.
const ASK_KEY: &str = "relay_ask_resync";
/// A local edit goes to the relay this long after it was made (as on the network).
const PUSH_DELAY: Duration = Duration::from_secs(2);
const PAIRING_TTL: Duration = Duration::from_secs(120);
/// How long the pairing thread waits for a message before it looks again.
const PAIRING_POLL_S: u64 = 5;
/// After a device says its window is closed, how long to wait for another
/// device of the account that has one open.
const CLOSED_GRACE: Duration = Duration::from_secs(6);
const PAIRING_ATTEMPTS: u32 = 5;
const JOIN_TIMEOUT: Duration = Duration::from_secs(60);
const BACKOFF: [Duration; 4] = [
    Duration::from_secs(5),
    Duration::from_secs(30),
    Duration::from_secs(120),
    Duration::from_secs(300),
];

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A failed read is an error, not 0: a busy ledger must not look like one that
/// was never synced, or this device would send or fetch everything again.
fn state_int(engine: &SyncEngine, key: &str) -> P2pResult<i64> {
    Ok(state_str(engine, key)?
        .and_then(|value| value.parse().ok())
        .unwrap_or(0))
}

fn state_str(engine: &SyncEngine, key: &str) -> P2pResult<Option<String>> {
    engine
        .connection()
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())
}

/// A marker in the feed: a change without content whose blob holds its
/// signatures, one per group key that vouches for it. Markers without a
/// signature of this device's own key are ignored: the relay, or a revoked
/// device that is still signed in, could have made them.
struct Mark {
    entity: String,
    hlc: String,
    signatures: String,
}

impl Mark {
    fn new(entity: String, key: &[u8]) -> P2pResult<Self> {
        let hlc = transport::now_s().to_string();
        let signatures = GroupKeys::from_group_key(key)?.sign_mark(&entity, &hlc);
        Ok(Self {
            entity,
            hlc,
            signatures,
        })
    }

    fn into_change(self) -> RelayChange {
        RelayChange {
            seq: 0,
            author: String::new(),
            entity: self.entity,
            hlc: self.hlc,
            deleted: false,
            blob: self.signatures,
        }
    }

    /// The signature of `change` made with `keys`, if it has one.
    fn signature<'a>(change: &'a RelayChange, keys: &GroupKeys) -> Option<&'a str> {
        change
            .blob
            .split(' ')
            .find(|signature| keys.verify_mark(&change.entity, &change.hlc, signature))
    }
}

/// Keeps, until the relay takes it, the marker of `new` signed with `old`:
/// the devices still on `old` believe it, and those already on `new` do not
/// need it. The old key itself is not kept.
pub(crate) fn note_key_move(engine: &SyncEngine, old: &[u8], new: &[u8]) -> P2pResult<()> {
    let mark = Mark::new(format!("{KEY_MARK}{}", key_fingerprint(new)), old)?;
    let mut moves = state_str(engine, KEY_MOVES_KEY)?.unwrap_or_default();
    moves.push_str(&format!(
        "{} {} {}\n",
        mark.entity, mark.hlc, mark.signatures
    ));
    set_state(engine, KEY_MOVES_KEY, &moves)
}

/// Drops the markers not sent yet: this device went to another group.
pub(crate) fn drop_key_moves(engine: &SyncEngine) -> P2pResult<()> {
    set_state(engine, KEY_MOVES_KEY, "")
}

/// The recovery copy of `old` restores a group nobody uses after a revoke.
pub(crate) fn note_dead_copy(engine: &SyncEngine, old: &[u8]) -> P2pResult<()> {
    set_state(engine, DEAD_COPY_KEY, &key_fingerprint(old))
}

/// Everything of this ledger goes up again, sealed with the current key.
pub(crate) fn send_all_again(engine: &SyncEngine) -> P2pResult<()> {
    set_state(engine, PUSH_KEY, "0")
}

/// This device left its group: what it had to say about its keys is void.
pub(crate) fn forget_group(engine: &SyncEngine) -> P2pResult<()> {
    for key in [KEY_FP_KEY, KEY_MOVES_KEY, DEAD_COPY_KEY] {
        set_state(engine, key, "")?;
    }
    set_state(engine, ASK_KEY, "0")?;
    send_all_again(engine)
}

/// Signs the devices the group revoked out of the account. A relay that does
/// not answer is asked again with the next push.
fn sign_out_revoked(link: &HostLink, engine: &SyncEngine, client: &RelayClient) -> P2pResult<()> {
    for device_id in link.with_db_lock(|| group::waiting_sign_outs(engine))? {
        match client.revoke_device(&device_id) {
            Ok(()) => {}
            // Never signed in, or signed out already.
            Err(error) if error.contains("not_found") => {}
            Err(error) => return Err(error),
        }
        link.with_db_lock(|| group::sign_out_done(engine, &device_id))?;
    }
    Ok(())
}

/// The marker a device leaves in the feed when it starts using a group key.
/// A device that sees another key's marker signed with its own key knows the
/// group moved on without it (a revoke elsewhere gave the group a new key).
fn announce_key(link: &HostLink, engine: &SyncEngine, client: &RelayClient) -> P2pResult<bool> {
    // Together: a key change writes both under the same lock.
    let (key, previous, moves) = link.with_db_lock(|| -> P2pResult<_> {
        Ok((
            link.group_key(),
            state_str(engine, KEY_FP_KEY)?,
            state_str(engine, KEY_MOVES_KEY)?.unwrap_or_default(),
        ))
    })?;
    let Some(key) = key else {
        return Ok(false);
    };
    let fingerprint = key_fingerprint(&key);
    if previous.as_deref() == Some(fingerprint.as_str()) {
        return Ok(false);
    }
    let mut marks: Vec<Mark> = moves
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, ' ').map(str::to_owned);
            Some(Mark {
                entity: parts.next()?,
                hlc: parts.next()?,
                signatures: parts.next()?,
            })
        })
        .collect();
    // Last, so that it also stands for the devices on this key.
    marks.push(Mark::new(format!("{KEY_MARK}{fingerprint}"), &key)?);
    let page: Vec<RelayChange> = marks.into_iter().map(Mark::into_change).collect();
    client.push(&page)?;
    link.with_db_lock(|| -> P2pResult<()> {
        set_state(engine, KEY_FP_KEY, &fingerprint)?;
        // The key may have changed again meanwhile: that move stays.
        let now = state_str(engine, KEY_MOVES_KEY)?.unwrap_or_default();
        set_state(
            engine,
            KEY_MOVES_KEY,
            now.strip_prefix(moves.as_str()).unwrap_or(&now),
        )
    })?;
    // Only the device that revoked another one drops the recovery copy: one
    // that merely went to another group leaves the copy to those who stayed.
    let dead = link
        .with_db_lock(|| state_str(engine, DEAD_COPY_KEY))?
        .unwrap_or_default();
    if !dead.is_empty() {
        if let Ok(Some(blob)) = client.key_backup()
            && recovery::fingerprint(&blob).as_deref() == Some(dead.as_str())
        {
            let _ = client.delete_key_backup();
        }
        link.with_db_lock(|| set_state(engine, DEAD_COPY_KEY, ""))?;
    }
    Ok(true)
}

/// Asks the other devices with this group key to send their whole ledger again.
fn ask_resync(
    link: &HostLink,
    engine: &SyncEngine,
    client: &RelayClient,
    group_key: &[u8],
) -> P2pResult<()> {
    let mark = Mark::new(
        format!("{RESYNC_MARK}{}", key_fingerprint(group_key)),
        group_key,
    )?;
    // This device's own request asks nothing of it, whoever sends it back.
    link.with_db_lock(|| note_resync_requests(engine, std::slice::from_ref(&mark.signatures)))?;
    client.push(&[mark.into_change()]).map(|_| ())
}

/// Whether one of `requests` (signatures of `resync:` markers) was not
/// answered yet, remembering them: the same marker sent again asks for nothing.
fn note_resync_requests(engine: &SyncEngine, requests: &[String]) -> P2pResult<bool> {
    let seen = state_str(engine, RESYNC_SEEN_KEY)?.unwrap_or_default();
    let mut seen: Vec<&str> = seen.lines().collect();
    let before = seen.len();
    for request in requests {
        if !seen.contains(&request.as_str()) {
            seen.push(request);
        }
    }
    if seen.len() == before {
        return Ok(false);
    }
    let kept = &seen[seen.len().saturating_sub(RESYNC_SEEN_LIMIT)..];
    set_state(engine, RESYNC_SEEN_KEY, &kept.join("\n"))?;
    Ok(true)
}

fn set_state(engine: &SyncEngine, key: &str, value: &str) -> P2pResult<()> {
    engine
        .connection()
        .execute(
            "INSERT OR REPLACE INTO sync_state (key, value) VALUES (?1, ?2)",
            (key, value),
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Forgets both cursors when this ledger meets the relay through another
/// account (or for the first time): everything goes up again from the start.
/// A device the relay registered anew starts at the end of the feed, so it also
/// asks the others for what it missed, unless it pairs, which brings everything.
fn bind_account(
    link: &HostLink,
    engine: &SyncEngine,
    held: &group::Held<'_>,
    account: &Account,
) -> P2pResult<()> {
    let account_id = account.account_id.as_str();
    let current = state_str(engine, ACCOUNT_KEY)?;
    if current.as_deref() != Some(account_id) {
        set_state(engine, ACCOUNT_KEY, account_id)?;
        set_state(engine, PULL_KEY, "0")?;
        set_state(engine, PUSH_KEY, "0")?;
        set_state(engine, KEY_FP_KEY, "")?;
        group::forget_account(engine)?;
        link.set_left_out(engine, held, false)?;
    }
    if let Some(device) = account.devices.iter().find(|device| device.current) {
        let joined = device.created_at.to_string();
        if state_str(engine, JOINED_KEY)?.as_deref() != Some(joined.as_str()) {
            set_state(engine, PUSH_KEY, "0")?;
            set_state(engine, ASK_KEY, "1")?;
            set_state(engine, JOINED_KEY, &joined)?;
        }
    }
    group::note_account(engine, has_others(account))
}

/// Totals of one exchange with the relay.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RelayExchange {
    pub sent: u64,
    pub received: u64,
}

/// Sends this device's changes the relay does not have yet.
pub fn push_pending(link: &HostLink, engine: &SyncEngine, client: &RelayClient) -> P2pResult<u64> {
    sign_out_revoked(link, engine, client)?;
    announce_key(link, engine, client)?;
    if link.with_db_lock(|| state_int(engine, ASK_KEY))? == 1
        && let Some(group_key) = link.group_key()
    {
        ask_resync(link, engine, client, &group_key)?;
        link.with_db_lock(|| set_state(engine, ASK_KEY, "0"))?;
    }
    let mut sent = 0;
    loop {
        // The key belongs to the page: a device that enters a group meanwhile
        // starts from the beginning with the new one.
        let (changes, cursor, group_key) = link.with_db_lock(|| -> P2pResult<_> {
            engine.ingest()?;
            let cursor = state_int(engine, PUSH_KEY)?;
            Ok((
                engine.changes_since(cursor, PUSH_PAGE_LIMIT, None)?.0,
                cursor,
                link.group_key(),
            ))
        })?;
        let Some(group_key) = group_key else {
            return Ok(sent);
        };
        let keys = GroupKeys::from_group_key(&group_key)?;
        if changes.is_empty() {
            return Ok(sent);
        }
        let mut page = Vec::with_capacity(changes.len());
        let mut size = 0;
        let mut next = cursor;
        for change in &changes {
            let wire = transport::encrypt_change(&keys, change)?;
            let item = RelayChange {
                seq: 0,
                author: String::new(),
                entity: wire.entity,
                hlc: wire.hlc,
                deleted: wire.deleted,
                blob: wire.blob,
            };
            let item_size = item.entity.len() + item.hlc.len() + item.blob.len() + 64;
            if item_size > PUSH_BODY_BUDGET {
                return Err("a change is too large to send to the cloud".to_owned());
            }
            if size + item_size > PUSH_BODY_BUDGET {
                break;
            }
            size += item_size;
            next = change.lseq;
            page.push(item);
        }
        client.push(&page)?;
        sent += page.len() as u64;
        link.with_db_lock(|| {
            if link.group_key().as_ref() != Some(&group_key) {
                return Ok(());
            }
            set_state(engine, PUSH_KEY, &next.to_string())
        })?;
    }
}

/// What one pull brought.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PullOutcome {
    /// Changes that took effect in the ledger.
    pub received: u64,
    /// Changes this device could read.
    pub readable: u64,
    /// Changes sealed with another group key, skipped.
    pub unreadable: u64,
    /// The devices whose changes were skipped as unreadable.
    pub stale_authors: BTreeSet<String>,
    /// The devices whose changes this device could read.
    pub readable_authors: BTreeSet<String>,
    /// This device sends its whole ledger again: another one of the group asked
    /// for it, or this one missed changes and may have missed such a request.
    pub resync: bool,
}

/// Applies what other devices left on the relay. The first request may wait
/// up to `wait_s` for news (long poll); nothing is applied once `cancelled`
/// says so (the service stopped during the wait).
pub fn pull_available(
    link: &HostLink,
    engine: &SyncEngine,
    client: &RelayClient,
    keys: &GroupKeys,
    wait_s: u64,
    cancelled: &dyn Fn() -> bool,
) -> P2pResult<PullOutcome> {
    let mut outcome = PullOutcome::default();
    let mut wait = wait_s;
    let mut asked = false;
    loop {
        let since = link.with_db_lock(|| state_int(engine, PULL_KEY))?;
        let page = client.pull(since, PAGE_LIMIT, wait)?;
        wait = 0;
        if cancelled() {
            return Ok(outcome);
        }
        // The long poll may have started before this device joined a group
        // (or a new key): read with the key it holds now, or the group's
        // fresh changes would be skipped as unreadable.
        let current = link
            .group_key()
            .and_then(|key| GroupKeys::from_group_key(&key).ok());
        let keys = current.as_ref().unwrap_or(keys);
        // Asked before the cursor moves on: if this fails, the next pull hears
        // of the missed changes again.
        if page.missed && !asked {
            let Some(group_key) = link.group_key() else {
                return Ok(outcome);
            };
            ask_resync(link, engine, client, &group_key)?;
            asked = true;
            outcome.resync = true;
        }
        // A change sealed with another key comes from a device the group moved
        // away from (a revoked one, or one that missed the new key). It is
        // skipped so it never blocks the feed; the devices resend everything
        // when that device pairs again.
        let mut changes = Vec::with_capacity(page.changes.len());
        let mut requests = Vec::new();
        // The last key marker signed with this device's key says whether the
        // group moved to a key this device does not have.
        let mine = link.group_key().map(|key| key_fingerprint(&key));
        let mut left_out = None;
        for item in &page.changes {
            if let Some(fingerprint) = item.entity.strip_prefix(KEY_MARK) {
                if Mark::signature(item, keys).is_some() {
                    left_out = Some(mine.as_deref() != Some(fingerprint));
                }
                continue;
            }
            if item.entity.starts_with(RESYNC_MARK) {
                requests.extend(Mark::signature(item, keys).map(str::to_owned));
                continue;
            }
            let wire = WireChange {
                seq: item.seq,
                entity: item.entity.clone(),
                hlc: item.hlc.clone(),
                deleted: item.deleted,
                blob: item.blob.clone(),
            };
            match transport::decrypt_change(keys, &wire) {
                Ok(change) => {
                    outcome.readable_authors.insert(item.author.clone());
                    changes.push(change);
                }
                Err(_) => {
                    outcome.unreadable += 1;
                    outcome.stale_authors.insert(item.author.clone());
                }
            }
        }
        outcome.readable += changes.len() as u64;
        if page.more && page.next <= since {
            return Err("the cloud's change feed does not advance; try again later".to_owned());
        }
        let applied = link.with_held_lock(|held| -> P2pResult<Option<u64>> {
            // Asked again under the lock: `RelayService::stop` waits for it,
            // so nothing is written once the service has stopped.
            if cancelled() {
                return Ok(None);
            }
            engine.ingest()?;
            // Nothing of this device's own is waiting: what is applied now
            // came from the relay and must not go back up to it.
            let caught_up = state_int(engine, PUSH_KEY)? >= engine.last_lseq()?;
            let received = if changes.is_empty() {
                0
            } else {
                u64::from(engine.apply(&changes)?.received())
            };
            set_state(engine, PULL_KEY, &page.next.max(since).to_string())?;
            // A device that took a new key while the page was read is not out.
            if let Some(left_out) = left_out
                && link.group_key().map(|key| key_fingerprint(&key)) == mine
            {
                link.set_left_out(engine, held, left_out)?;
            }
            outcome.resync |= note_resync_requests(engine, &requests)?;
            if outcome.resync {
                set_state(engine, PUSH_KEY, "0")?;
            } else if caught_up {
                set_state(engine, PUSH_KEY, &engine.last_lseq()?.to_string())?;
            }
            Ok(Some(received))
        })?;
        let Some(applied) = applied else {
            return Ok(outcome);
        };
        if page.next > since {
            client.ack(page.next)?;
        }
        outcome.received += applied;
        if !page.more {
            return Ok(outcome);
        }
    }
}

/// Whether this device has changes the relay does not have yet.
fn has_pending(link: &HostLink, engine: &SyncEngine) -> P2pResult<bool> {
    let fingerprint = link.group_key().map(|key| key_fingerprint(&key));
    link.with_db_lock(|| -> P2pResult<bool> {
        engine.ingest()?;
        Ok(!group::waiting_sign_outs(engine)?.is_empty()
            || engine.last_lseq()? > state_int(engine, PUSH_KEY)?
            || (fingerprint.is_some()
                && (state_str(engine, KEY_FP_KEY)? != fingerprint
                    || state_int(engine, ASK_KEY)? == 1)))
    })
}

// ----- pairing through the relay ---------------------------------------------

/// Argon2 salt of pairing codes in one account (the code itself is random
/// and lives two minutes; the salt only keeps accounts apart).
fn pairing_salt(account_id: &str) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    Sha256::digest(format!("ledgera-relay-pair\0{account_id}").as_bytes())[..16].to_vec()
}

/// An answer to a pair request, as opposed to a request.
fn is_pair_answer(message: &RelayMessage) -> bool {
    serde_json::from_str::<Value>(&message.body).is_ok_and(|body| {
        matches!(
            body.get("t").and_then(Value::as_str),
            Some("pair-accept" | "pair-reject" | "pair-closed")
        )
    })
}

fn pairing_proof(pair_key: &[u8], device_id: &str, account_id: &str) -> String {
    crypto::pairing_proof_tls(pair_key, device_id, "ledgera-relay", account_id)
}

struct PairingWindow {
    code: String,
    until: Instant,
    attempts: u32,
}

fn has_others(account: &Account) -> bool {
    account.devices.iter().any(|device| !device.current)
}

// ----- the service ------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelayStatus {
    pub running: bool,
    pub server: String,
    pub email: String,
    /// The last request reached the relay.
    pub online: bool,
    /// The relay no longer knows this device: the app signs out.
    pub signed_out: bool,
    /// This device has no group key yet: pair it first.
    pub needs_pairing: bool,
    pub syncing: bool,
    pub last_sync_s: i64,
    pub sent: u64,
    pub received: u64,
    pub pairing_open: bool,
    pub pairing_expires_in_s: u64,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayPairing {
    pub code: String,
    pub expires_in_s: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayJoin {
    /// The group key (base64), for the app's secure storage.
    pub group_key: String,
    pub peer_device_id: String,
    pub peer_name: String,
    /// Where this ledger's entries were saved before they were replaced.
    pub backup: Option<String>,
}

/// A group key with what came along (see `group::Entry`).
struct GivenKey {
    key: Vec<u8>,
    base: Option<String>,
    past: Vec<String>,
}

struct Shared {
    link: HostLink,
    client: RelayClient,
    account_id: String,
    email: String,
    stop: AtomicBool,
    online: AtomicBool,
    signed_out: AtomicBool,
    syncing: AtomicBool,
    last_sync_s: AtomicI64,
    sent: AtomicU64,
    received: AtomicU64,
    /// Bumped by `sync_now` and pairing to wake the pusher at once.
    nudge: AtomicBool,
    last_error: Mutex<Option<String>>,
    pairing: Mutex<Option<PairingWindow>>,
    /// Last broadcast message seen (pair requests go to every device).
    broadcast_seen: AtomicI64,
    /// Answers to this device's pair request. The pairing thread is the only
    /// reader of the message box (a read takes direct messages off the
    /// server), so it hands them over here.
    answers: Mutex<Vec<RelayMessage>>,
    /// Devices whose changes were skipped because they are sealed with a key
    /// the group left. The notice stays until each sends something readable
    /// (it paired again), not only until the next exchange, which may come
    /// before anyone saw it.
    stale_authors: Mutex<BTreeSet<String>>,
}

impl Shared {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst) || self.link.stopped()
    }

    fn keys(&self) -> Option<GroupKeys> {
        self.link
            .group_key()
            .and_then(|key| GroupKeys::from_group_key(&key).ok())
    }

    fn record(&self, result: &P2pResult<RelayExchange>) {
        match result {
            Ok(done) => {
                self.online.store(true, Ordering::SeqCst);
                self.sent.fetch_add(done.sent, Ordering::SeqCst);
                self.received.fetch_add(done.received, Ordering::SeqCst);
                self.last_sync_s.store(transport::now_s(), Ordering::SeqCst);
                self.link.note_received(done.received);
                // Being left out of the group stays the news until this device
                // pairs again, and a device left out until it does.
                *lock(&self.last_error) = self.standing_notice();
            }
            Err(error) => self.fail(error),
        }
    }

    /// Keeps track of key markers and changes sealed with another key.
    fn note_pull(&self, outcome: &PullOutcome) {
        {
            let mut stale = lock(&self.stale_authors);
            for author in &outcome.readable_authors {
                stale.remove(author);
            }
            // A device with both in one pull paired again in between (it
            // sends everything anew after pairing): readable wins.
            for author in &outcome.stale_authors {
                if !outcome.readable_authors.contains(author) {
                    stale.insert(author.clone());
                }
            }
        }
        if let Some(notice) = self.standing_notice() {
            *lock(&self.last_error) = Some(notice);
        }
    }

    /// What stays shown after a successful exchange.
    fn standing_notice(&self) -> Option<String> {
        if self.link.left_out() {
            Some(OTHER_GROUP.to_owned())
        } else if !lock(&self.stale_authors).is_empty() {
            Some(STALE_DEVICE.to_owned())
        } else {
            None
        }
    }

    fn fail(&self, error: &str) {
        if error.starts_with(SIGNED_OUT) {
            self.signed_out.store(true, Ordering::SeqCst);
        }
        if error.contains("unreachable") {
            self.online.store(false, Ordering::SeqCst);
        }
        *lock(&self.last_error) = Some(error.to_owned());
    }

    /// Sleeps up to `duration`, waking early when the service stops.
    fn pause(&self, duration: Duration) {
        let until = Instant::now() + duration;
        while Instant::now() < until && !self.stopped() {
            thread::sleep(Duration::from_millis(200).min(until - Instant::now()));
        }
    }

    fn exchange(
        &self,
        engine: &SyncEngine,
        wait_s: u64,
    ) -> P2pResult<(RelayExchange, PullOutcome)> {
        let keys = self.keys().ok_or("this device is not paired yet")?;
        self.syncing.store(true, Ordering::SeqCst);
        let result = (|| {
            let sent = push_pending(&self.link, engine, &self.client)?;
            let pulled = pull_available(&self.link, engine, &self.client, &keys, wait_s, &|| {
                self.stopped()
            })?;
            Ok((
                RelayExchange {
                    sent,
                    received: pulled.received,
                },
                pulled,
            ))
        })();
        self.syncing.store(false, Ordering::SeqCst);
        result
    }

    /// Pulls with long polls; a pause after failures.
    fn run_puller(self: Arc<Self>) {
        let engine = match SyncEngine::attach(self.link.db_path()) {
            Ok(engine) => engine,
            Err(error) => return self.fail(&error),
        };
        let mut failures = 0;
        while !self.stopped() && !self.signed_out.load(Ordering::SeqCst) {
            let Some(keys) = self.keys() else {
                self.pause(Duration::from_secs(1));
                continue;
            };
            let pulled = pull_available(
                &self.link,
                &engine,
                &self.client,
                &keys,
                client::MAX_WAIT_S,
                &|| self.stopped(),
            );
            let result = pulled
                .as_ref()
                .map(|outcome| RelayExchange {
                    sent: 0,
                    received: outcome.received,
                })
                .map_err(Clone::clone);
            self.record(&result);
            if let Ok(outcome) = &pulled {
                self.note_pull(outcome);
            }
            if result.is_err() {
                self.pause(BACKOFF[failures.min(BACKOFF.len() - 1)]);
                failures += 1;
            } else {
                failures = 0;
            }
        }
    }

    /// Sends local edits [`PUSH_DELAY`] after they were made.
    fn run_pusher(self: Arc<Self>) {
        let engine = match SyncEngine::attach(self.link.db_path()) {
            Ok(engine) => engine,
            Err(error) => return self.fail(&error),
        };
        let mut failures = 0;
        let mut retry_at: Option<Instant> = None;
        while !self.stopped() && !self.signed_out.load(Ordering::SeqCst) {
            self.pause(Duration::from_millis(500));
            let nudged = self.nudge.swap(false, Ordering::SeqCst);
            if retry_at.is_some_and(|at| Instant::now() < at) && !nudged {
                continue;
            }
            if self.link.group_key().is_none() {
                continue;
            }
            match has_pending(&self.link, &engine) {
                Ok(true) => {}
                Ok(false) => continue,
                Err(error) => {
                    self.fail(&error);
                    continue;
                }
            }
            if !nudged {
                self.pause(PUSH_DELAY);
            }
            self.syncing.store(true, Ordering::SeqCst);
            let result = push_pending(&self.link, &engine, &self.client)
                .map(|sent| RelayExchange { sent, received: 0 });
            self.syncing.store(false, Ordering::SeqCst);
            self.record(&result);
            if result.is_err() {
                retry_at = Some(Instant::now() + BACKOFF[failures.min(BACKOFF.len() - 1)]);
                failures += 1;
            } else {
                retry_at = None;
                failures = 0;
            }
        }
    }

    /// Answers pair requests: with the group key while a pairing window is
    /// open (this one's or the local-network one's), otherwise with a word
    /// that it is closed, so the new device need not wait for nothing.
    fn run_pairing(self: Arc<Self>) {
        while !self.stopped() && !self.signed_out.load(Ordering::SeqCst) {
            match self
                .client
                .messages(self.broadcast_seen.load(Ordering::SeqCst), PAIRING_POLL_S)
            {
                Ok(messages) => {
                    for message in messages {
                        self.broadcast_seen.fetch_max(message.id, Ordering::SeqCst);
                        if is_pair_answer(&message) {
                            lock(&self.answers).push(message);
                        } else {
                            self.answer_pair_request(&message);
                        }
                    }
                }
                Err(error) => {
                    self.fail(&error);
                    self.pause(Duration::from_secs(5));
                }
            }
        }
    }

    /// The codes a pair request may bring now: the relay window's and the
    /// local-network window's.
    fn open_codes(&self) -> Vec<String> {
        let mut codes = Vec::new();
        {
            let mut window = lock(&self.pairing);
            if window.as_ref().is_some_and(|w| Instant::now() >= w.until) {
                *window = None;
            }
            if let Some(open) = window.as_ref() {
                codes.push(open.code.clone());
            }
        }
        if let Some(code) = self.link.lan_pairing_code()
            && !codes.contains(&code)
        {
            codes.push(code);
        }
        codes
    }

    fn answer_pair_request(&self, message: &RelayMessage) {
        let Ok(body) = serde_json::from_str::<Value>(&message.body) else {
            return;
        };
        if body.get("t").and_then(Value::as_str) != Some("pair-request") {
            return;
        }
        let proof = body
            .get("proof")
            .and_then(Value::as_str)
            .unwrap_or_default();
        // A device outside the group has nothing to give and says nothing.
        let Some(group_key) = self.link.group_key() else {
            return;
        };
        let codes = self.open_codes();
        if codes.is_empty() {
            let _ = self
                .client
                .send_message(&message.sender, &json!({ "t": "pair-closed" }).to_string());
            return;
        }
        let salt = pairing_salt(&self.account_id);
        let pair_key = codes.iter().find_map(|code| {
            let key = crypto::pairing_key(code, &salt, self.link.fast_kdf()).ok()?;
            crypto::verify_pairing_proof_tls(
                &key,
                &message.sender,
                "ledgera-relay",
                &self.account_id,
                proof,
            )
            .then_some(key)
        });
        let Some(pair_key) = pair_key else {
            {
                let mut window = lock(&self.pairing);
                if let Some(open) = window.as_mut() {
                    open.attempts += 1;
                    if open.attempts >= PAIRING_ATTEMPTS {
                        *window = None;
                    }
                }
            }
            self.link.note_lan_pairing_failure();
            let _ = self
                .client
                .send_message(&message.sender, &json!({ "t": "pair-reject" }).to_string());
            return;
        };
        let secret = json!({
            "key": crypto::b64e(&group_key),
            "base": self.link.base_currency(),
            "past": self.link.past_keys(),
        })
        .to_string();
        let Ok(wrapped) = crypto::wrap_group_key(&pair_key, secret.as_bytes()) else {
            return;
        };
        let answer = json!({
            "t": "pair-accept",
            "wrapped": wrapped,
            "name": self.link.device_name(),
        });
        if self
            .client
            .send_message(&message.sender, &answer.to_string())
            .is_ok()
        {
            *lock(&self.pairing) = None;
            self.link.close_lan_pairing();
            // The new device starts with an empty feed: send it the whole ledger.
            if let Ok(engine) = SyncEngine::attach(self.link.db_path()) {
                let _ = self.link.with_db_lock(|| set_state(&engine, PUSH_KEY, "0"));
            }
            self.nudge.store(true, Ordering::SeqCst);
        }
    }
}

pub struct RelayService {
    shared: Arc<Shared>,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

impl RelayService {
    /// Starts relay sync for the running local-network service.
    pub fn start(link: HostLink, server: &str, device_token: &str) -> P2pResult<Self> {
        let client = RelayClient::signed_in(server, device_token)?;
        let account = client.account()?;
        let engine = SyncEngine::attach(link.db_path())?;
        link.with_held_lock(|held| bind_account(&link, &engine, held, &account))?;
        drop(engine);
        let shared = Arc::new(Shared {
            link,
            client,
            account_id: account.account_id,
            email: account.email,
            stop: AtomicBool::new(false),
            online: AtomicBool::new(true),
            signed_out: AtomicBool::new(false),
            syncing: AtomicBool::new(false),
            last_sync_s: AtomicI64::new(0),
            sent: AtomicU64::new(0),
            received: AtomicU64::new(0),
            nudge: AtomicBool::new(true),
            last_error: Mutex::new(None),
            pairing: Mutex::new(None),
            broadcast_seen: AtomicI64::new(0),
            answers: Mutex::new(Vec::new()),
            stale_authors: Mutex::new(BTreeSet::new()),
        });
        let mut threads = Vec::new();
        for (name, run) in [
            (PULLER, Shared::run_puller as fn(Arc<Shared>)),
            ("ledgera-relay-push", Shared::run_pusher),
            ("ledgera-relay-pair", Shared::run_pairing),
        ] {
            let shared = Arc::clone(&shared);
            threads.push(
                thread::Builder::new()
                    .name(name.into())
                    .spawn(move || run(shared))
                    .map_err(|error| error.to_string())?,
            );
        }
        Ok(Self {
            shared,
            threads: Mutex::new(threads),
        })
    }

    /// Stops the background work. The puller may still be in a long poll:
    /// it is not waited for, and applies nothing when the poll returns. A
    /// page being applied right now is waited for: the caller may copy the
    /// ledger next (see `docs/updater.md`).
    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        for handle in lock(&self.threads).drain(..) {
            if handle.thread().name() != Some(PULLER) {
                let _ = handle.join();
            }
        }
        self.shared.link.with_db_lock(|| ());
    }

    pub fn status(&self) -> RelayStatus {
        let shared = &self.shared;
        let pairing = lock(&shared.pairing)
            .as_ref()
            .map(|w| w.until.saturating_duration_since(Instant::now()).as_secs());
        RelayStatus {
            running: !shared.stopped(),
            server: shared.client.server().to_owned(),
            email: shared.email.clone(),
            online: shared.online.load(Ordering::SeqCst),
            signed_out: shared.signed_out.load(Ordering::SeqCst),
            needs_pairing: shared.link.group_key().is_none() || shared.link.left_out(),
            syncing: shared.syncing.load(Ordering::SeqCst),
            last_sync_s: shared.last_sync_s.load(Ordering::SeqCst),
            sent: shared.sent.load(Ordering::SeqCst),
            received: shared.received.load(Ordering::SeqCst),
            pairing_open: pairing.is_some(),
            pairing_expires_in_s: pairing.unwrap_or(0),
            // Said by the last exchange; the device may have entered since,
            // over the local network too.
            last_error: lock(&shared.last_error)
                .clone()
                .filter(|error| error != OTHER_GROUP || shared.link.left_out()),
        }
    }

    pub fn account(&self) -> P2pResult<Account> {
        let account = self.shared.client.account()?;
        self.note_account(has_others(&account))?;
        Ok(account)
    }

    /// Whether the account has other devices: then "add a device" does not
    /// quietly start a second group in it.
    fn note_account(&self, shared: bool) -> P2pResult<()> {
        let link = &self.shared.link;
        let engine = SyncEngine::attach(link.db_path())?;
        link.with_db_lock(|| group::note_account(&engine, shared))
    }

    /// Signs this device out of the relay; local-network sync goes on.
    pub fn sign_out(&self) -> P2pResult<()> {
        let result = self.shared.client.sign_out();
        self.stop();
        self.note_account(false)?;
        result
    }

    pub fn delete_account(&self) -> P2pResult<()> {
        let result = self.shared.client.delete_account();
        self.stop();
        self.note_account(false)?;
        result
    }

    /// Exchange with the relay now: send this device's changes, then apply
    /// what is waiting.
    pub fn sync_now(&self) -> P2pResult<RelayExchange> {
        let engine = SyncEngine::attach(self.shared.link.db_path())?;
        let result = self.shared.exchange(&engine, 0);
        let done = result.as_ref().map(|(done, _)| *done).map_err(Clone::clone);
        self.shared.record(&done);
        if let Ok((_, pulled)) = &result {
            self.shared.note_pull(pulled);
        }
        done
    }

    /// Shows a code another device of the account can join this group with.
    pub fn open_pairing(&self) -> P2pResult<RelayPairing> {
        if self.shared.link.group_key().is_none() {
            return Err("this device is not paired yet".to_owned());
        }
        // Requests sent before this window were already answered as closed
        // by the pairing thread, so none counts against this code.
        let code = crypto::new_pairing_code();
        *lock(&self.shared.pairing) = Some(PairingWindow {
            code: code.clone(),
            until: Instant::now() + PAIRING_TTL,
            attempts: 0,
        });
        Ok(RelayPairing {
            code,
            expires_in_s: PAIRING_TTL.as_secs(),
        })
    }

    pub fn close_pairing(&self) {
        *lock(&self.shared.pairing) = None;
    }

    /// Joins the group of the device of this account that shows `code`.
    /// `replace` swaps this ledger's entries for the group's (a backup is
    /// saved first); otherwise they are merged into the group.
    pub fn join(&self, code: &str, replace: bool) -> P2pResult<RelayJoin> {
        let shared = &self.shared;
        let pair_key = crypto::pairing_key(
            code,
            &pairing_salt(&shared.account_id),
            shared.link.fast_kdf(),
        )?;
        let request = json!({
            "t": "pair-request",
            "proof": pairing_proof(&pair_key, shared.link.device_id(), &shared.account_id),
            "name": shared.link.device_name(),
        });
        // Answers to an earlier attempt must not be taken for this one.
        lock(&shared.answers).clear();
        shared.client.send_message("*", &request.to_string())?;
        let mut deadline = Instant::now() + JOIN_TIMEOUT;
        let mut closed = false;
        loop {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            if shared.stopped() {
                return Err("sync is stopped".to_owned());
            }
            if shared.signed_out.load(Ordering::SeqCst) {
                return Err(SIGNED_OUT.to_owned());
            }
            let answers = std::mem::take(&mut *lock(&shared.answers));
            if answers.is_empty() {
                thread::sleep(Duration::from_millis(100));
            }
            for message in answers {
                let Ok(body) = serde_json::from_str::<Value>(&message.body) else {
                    continue;
                };
                match body.get("t").and_then(Value::as_str) {
                    Some("pair-reject") => return Err("wrong code".to_owned()),
                    // Another device of the account may still have its
                    // window open: give it a moment, not the whole minute.
                    Some("pair-closed") => {
                        closed = true;
                        deadline = deadline.min(Instant::now() + CLOSED_GRACE);
                    }
                    Some("pair-accept") => {
                        let wrapped = body
                            .get("wrapped")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        let secret = crypto::unwrap_group_key(&pair_key, wrapped)
                            .map_err(|_| "wrong code".to_owned())?;
                        let secret: Value = serde_json::from_slice(&secret)
                            .map_err(|_| "the pairing answer is damaged".to_owned())?;
                        let key_text = secret
                            .get("key")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        let given = GivenKey {
                            key: crypto::b64d(key_text)?,
                            base: secret
                                .get("base")
                                .and_then(Value::as_str)
                                .map(str::to_owned),
                            past: transport::text_list(secret.get("past")),
                        };
                        let peer_name = body
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned();
                        return self.adopt(&given, replace, Some((message.sender, peer_name)));
                    }
                    _ => {}
                }
            }
        }
        if closed {
            return Err("no device has a pairing window open".to_owned());
        }
        Err("no device answered: check that the code is still shown".to_owned())
    }

    /// Takes the group key a device of the account (`host`: its id and name) or
    /// the recovery key gave. Without a host nobody handed the ledger over, so
    /// the pusher asks the others for their whole ledger and repeats that until
    /// it gets through: a lost connection must not fail here, when this device
    /// already uses the key.
    fn adopt(
        &self,
        given: &GivenKey,
        replace: bool,
        host: Option<(String, String)>,
    ) -> P2pResult<RelayJoin> {
        let shared = &self.shared;
        let backup = shared
            .link
            .enter_group(
                &given.key,
                given.base.as_deref(),
                replace,
                &given.past,
                host.as_ref().map(|(id, _)| id.as_str()),
            )?
            .backup;
        *lock(&shared.last_error) = None;
        let engine = SyncEngine::attach(shared.link.db_path())?;
        let ask = if host.is_none() { "1" } else { "0" };
        shared
            .link
            .with_db_lock(|| set_state(&engine, ASK_KEY, ask))?;
        shared.nudge.store(true, Ordering::SeqCst);
        let (peer_device_id, peer_name) = host.unwrap_or_default();
        Ok(RelayJoin {
            group_key: crypto::b64e(&given.key),
            peer_device_id,
            peer_name,
            backup,
        })
    }

    // ----- recovery key --------------------------------------------------------

    /// Makes a new recovery key and keeps the group key wrapped with it on
    /// the relay, in place of an earlier copy. The key itself is returned
    /// once and kept nowhere.
    pub fn create_recovery_key(&self) -> P2pResult<String> {
        let shared = &self.shared;
        let group_key = shared
            .link
            .group_key()
            .ok_or("this device is not paired yet")?;
        let recovery_key = recovery::generate();
        let blob = recovery::seal(
            &recovery_key,
            &group_key,
            shared.link.base_currency().as_deref(),
            &key_fingerprint(&group_key),
            shared.link.fast_kdf(),
        )?;
        shared.client.set_key_backup(&blob)?;
        Ok(recovery_key)
    }

    pub fn delete_recovery_key(&self) -> P2pResult<()> {
        self.shared.client.delete_key_backup()
    }

    /// Whether the account keeps a recovery copy, and whether it holds this
    /// device's group key.
    pub fn recovery_state(&self) -> P2pResult<RecoveryState> {
        let Some(blob) = self.shared.client.key_backup()? else {
            return Ok(RecoveryState::None);
        };
        let Some(group_key) = self.shared.link.group_key() else {
            return Ok(RecoveryState::Saved);
        };
        Ok(
            if recovery::fingerprint(&blob).as_deref() == Some(key_fingerprint(&group_key).as_str())
            {
                RecoveryState::Saved
            } else {
                RecoveryState::Stale
            },
        )
    }

    /// Joins the account's group with the recovery key instead of a pairing
    /// code: no other device needs to be at hand. `replace` as in [`Self::join`].
    pub fn restore(&self, recovery_key: &str, replace: bool) -> P2pResult<RelayJoin> {
        // A typo is told apart before the slow key stretching and the request.
        recovery::normalize(recovery_key)?;
        let blob = self.shared.client.key_backup()?.ok_or(recovery::MISSING)?;
        let opened = recovery::open(recovery_key, &blob, self.shared.link.fast_kdf())?;
        let given = GivenKey {
            key: opened.group_key,
            base: opened.base,
            past: Vec::new(),
        };
        self.adopt(&given, replace, None)
    }
}

/// The account's recovery copy as this device sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryState {
    /// None is saved.
    None,
    /// One is saved for the group key this device has (or, on a device that
    /// has none yet, one is saved at all).
    Saved,
    /// The saved one holds an older group key: it would not restore the group.
    Stale,
}

impl RecoveryState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Saved => "saved",
            Self::Stale => "stale",
        }
    }
}

impl Drop for RelayService {
    fn drop(&mut self) {
        self.stop();
    }
}

// ----- sign-in, before the service runs --------------------------------------

/// The sign-ins whose code was mailed, by server and email. The relay counts
/// wrong codes against the sign-in they name, so nobody else's guesses can
/// spend the attempts of this one.
fn mailed_logins() -> &'static Mutex<BTreeMap<(String, String), String>> {
    static LOGINS: OnceLock<Mutex<BTreeMap<(String, String), String>>> = OnceLock::new();
    LOGINS.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn login_key(client: &RelayClient, email: &str) -> (String, String) {
    (client.server().to_owned(), email.trim().to_lowercase())
}

/// Mails a sign-in code.
pub fn request_code(server: &str, email: &str) -> P2pResult<()> {
    let client = RelayClient::anonymous(server)?;
    let login_id = client.request_code(email)?;
    lock(mailed_logins()).insert(login_key(&client, email), login_id);
    Ok(())
}

/// Trades the mailed code for a token of the device running local-network
/// sync (its id and name are the ones the relay knows it by).
pub fn sign_in_this_device(server: &str, email: &str, code: &str) -> P2pResult<SignIn> {
    let link = crate::p2p::host_link()?;
    sign_in(server, email, code, link.device_id(), link.device_name())
}

// ----- Google sign-in, one at a time per process ------------------------------

struct PendingGoogle {
    flow: google::GoogleSignIn,
    generation: u64,
}

fn google_slot() -> &'static Mutex<Option<PendingGoogle>> {
    static PENDING: OnceLock<Mutex<Option<PendingGoogle>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(None))
}

/// Bumped by every begin and cancel: a wait of an older sign-in stops.
static GOOGLE_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Starts "Sign in with Google": returns the page to open in the browser.
/// A sign-in still waiting for its browser is dropped.
pub fn google_begin(server: &str) -> P2pResult<String> {
    let generation = GOOGLE_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let flow = google::GoogleSignIn::begin(server)?;
    let url = flow.auth_url().to_owned();
    *lock(google_slot()) = Some(PendingGoogle { flow, generation });
    Ok(url)
}

/// Waits (up to five minutes) for the browser of [`google_begin`] and signs
/// the device running local-network sync in.
pub fn google_finish(page: &google::ReturnPage) -> P2pResult<SignIn> {
    let pending = lock(google_slot()).take().ok_or(google::CANCELLED)?;
    let link = crate::p2p::host_link()?;
    let generation = pending.generation;
    pending.flow.finish(
        link.device_id(),
        link.device_name(),
        page,
        google::WAIT,
        &|| GOOGLE_GENERATION.load(Ordering::SeqCst) != generation,
    )
}

/// Stops waiting for the browser (the person closed the dialog).
pub fn google_cancel() {
    GOOGLE_GENERATION.fetch_add(1, Ordering::SeqCst);
    *lock(google_slot()) = None;
}

/// Trades the mailed code for this device's token.
pub fn sign_in(
    server: &str,
    email: &str,
    code: &str,
    device_id: &str,
    device_name: &str,
) -> P2pResult<SignIn> {
    let client = RelayClient::anonymous(server)?;
    let key = login_key(&client, email);
    let login_id = lock(mailed_logins()).get(&key).cloned().unwrap_or_default();
    let signed = client.sign_in(email, &login_id, code, device_id, device_name)?;
    lock(mailed_logins()).remove(&key);
    Ok(signed)
}

// ----- one relay service per process ------------------------------------------

fn slot() -> &'static Mutex<Option<Arc<RelayService>>> {
    static SERVICE: OnceLock<Mutex<Option<Arc<RelayService>>>> = OnceLock::new();
    SERVICE.get_or_init(|| Mutex::new(None))
}

fn with_service<T>(f: impl FnOnce(&RelayService) -> P2pResult<T>) -> P2pResult<T> {
    let service = lock(slot()).clone().ok_or("cloud sync is not running")?;
    f(&service)
}

/// Starts (or restarts) cloud sync next to the running local-network sync.
pub fn start(server: &str, device_token: &str) -> P2pResult<RelayStatus> {
    let link = crate::p2p::host_link()?;
    stop();
    let service = RelayService::start(link, server, device_token)?;
    let status = service.status();
    *lock(slot()) = Some(Arc::new(service));
    Ok(status)
}

pub fn stop() {
    if let Some(service) = lock(slot()).take() {
        service.stop();
    }
}

pub fn status() -> Option<RelayStatus> {
    lock(slot()).clone().map(|service| service.status())
}

pub fn account() -> P2pResult<Account> {
    with_service(RelayService::account)
}

pub fn sign_out() -> P2pResult<()> {
    let service = lock(slot()).take().ok_or("cloud sync is not running")?;
    service.sign_out()
}

pub fn delete_account() -> P2pResult<()> {
    let service = lock(slot()).take().ok_or("cloud sync is not running")?;
    service.delete_account()
}

pub fn sync_now() -> P2pResult<RelayExchange> {
    with_service(RelayService::sync_now)
}

pub fn open_pairing() -> P2pResult<RelayPairing> {
    with_service(RelayService::open_pairing)
}

pub fn close_pairing() -> P2pResult<()> {
    with_service(|service| {
        service.close_pairing();
        Ok(())
    })
}

pub fn join(code: &str, replace: bool) -> P2pResult<RelayJoin> {
    with_service(|service| service.join(code, replace))
}

pub fn create_recovery_key() -> P2pResult<String> {
    with_service(RelayService::create_recovery_key)
}

pub fn delete_recovery_key() -> P2pResult<()> {
    with_service(RelayService::delete_recovery_key)
}

pub fn recovery_state() -> P2pResult<RecoveryState> {
    with_service(RelayService::recovery_state)
}

pub fn restore(recovery_key: &str, replace: bool) -> P2pResult<RelayJoin> {
    with_service(|service| service.restore(recovery_key, replace))
}

// ----- error codes for the app ---------------------------------------------------

/// Stable code of a cloud error, for the app's own words (as
/// [`crate::p2p::error_code`] for the local network).
pub fn error_code(message: &str) -> &'static str {
    let text = message.to_lowercase();
    let has = |needle: &str| text.contains(needle);
    if message.starts_with(SIGNED_OUT) {
        "signed_out"
    } else if has(group::GROUP_EXISTS) {
        "group_exists"
    } else if has("email_not_allowed") {
        "email_not_allowed"
    } else if has("email_invalid") {
        "email_invalid"
    } else if has("google_disabled") || has(google::DISABLED) {
        "google_disabled"
    } else if has(google::CANCELLED) {
        "google_cancelled"
    } else if has(google::TIMED_OUT) {
        "google_timeout"
    } else if has("google_email_unverified") {
        "google_email_unverified"
    } else if has("google_refused") || has("google_request_invalid") {
        "google_refused"
    } else if has("google_unavailable") {
        "google_unavailable"
    } else if has("code_invalid") {
        "code_invalid"
    } else if has("code_expired") || has("login_id_missing") {
        "code_expired"
    } else if has("code_attempts_exceeded") {
        "code_attempts"
    } else if has("asks to wait") {
        "rate_limited"
    } else if has("device_limit") {
        "device_limit"
    } else if has("quota_exceeded") || has("too large to send") {
        "quota"
    } else if has("must use https") || has("must start with https") || has("address is not valid") {
        "server_address"
    } else if has("is unreachable") {
        "unreachable"
    } else if has(recovery::WRONG) {
        "recovery_wrong"
    } else if has(recovery::INVALID) {
        "recovery_invalid"
    } else if has(recovery::MISSING) {
        "recovery_missing"
    } else if has("wrong code") {
        "wrong_code"
    } else if has("no device answered") {
        "no_answer"
    } else if has("no device has a pairing window open") {
        "pairing_closed"
    } else if has("not paired yet") {
        "not_paired"
    } else if has("cannot be read with this group") {
        "other_group"
    } else if has("old group key") {
        "stale_device"
    } else if has("cloud sync is not running") || has("sync is stopped") {
        "stopped"
    } else {
        crate::p2p::error_code(message)
    }
}

/// `message` with its code appended as ` [relay:<code>]`.
pub fn coded(message: &str) -> String {
    format!("{message} [relay:{}]", error_code(message))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_that_cannot_be_read_is_not_taken_for_none() {
        let path = std::env::temp_dir().join(format!("ledgera-relay-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        let db = path.join("ledger.db").to_string_lossy().into_owned();
        ledgera_engine_storage::initialize_database(&db).unwrap();
        let engine = SyncEngine::attach(&db).unwrap();
        assert_eq!(state_int(&engine, PULL_KEY), Ok(0));
        set_state(&engine, PULL_KEY, "7").unwrap();
        assert_eq!(state_int(&engine, PULL_KEY), Ok(7));
        engine
            .connection()
            .execute_batch("ALTER TABLE sync_state RENAME TO sync_state_gone")
            .unwrap();
        assert!(state_int(&engine, PULL_KEY).is_err());
        assert!(state_str(&engine, KEY_FP_KEY).is_err());
    }

    #[test]
    fn cloud_errors_have_codes() {
        assert_eq!(error_code(SIGNED_OUT), "signed_out");
        assert_eq!(
            error_code("the cloud server refused: email_not_allowed"),
            "email_not_allowed"
        );
        assert_eq!(
            error_code("the cloud server asks to wait before trying again (code_sent_recently)"),
            "rate_limited"
        );
        assert_eq!(
            error_code("the cloud server is unreachable (connection refused)"),
            "unreachable"
        );
        assert_eq!(
            error_code("the cloud server refused: email_invalid"),
            "email_invalid"
        );
        assert_eq!(error_code("wrong code"), "wrong_code");
        let currency = crate::p2p::transport::BASE_CURRENCY_MISMATCH;
        assert_eq!(error_code(currency), "base_currency");
        assert_eq!(
            error_code("a peer runs a newer Ledgera: update the app before syncing"),
            "update_app"
        );
        assert!(coded("wrong code").ends_with(" [relay:wrong_code]"));
    }

    #[test]
    fn pairing_salt_differs_between_accounts() {
        assert_ne!(pairing_salt("a"), pairing_salt("b"));
        assert_eq!(pairing_salt("a").len(), 16);
    }
}
