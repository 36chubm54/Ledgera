//! Sync through the cloud relay, for devices that are not on one network.
//!
//! The relay is one more way to the same group: changes are encrypted with
//! the group key exactly as on the local network (`p2p::transport`), the relay
//! keeps them until every device of the account has them, and each device
//! applies them with the same last-writer-wins rules. It runs next to the
//! local-network service and shares its group key and ledger lock
//! (`p2p::HostLink`), so the two never write to the ledger at once.
//!
//! How far the exchange has come, in both directions, is kept by [`position`].
//! Changes that arrived from the relay are not sent back to it.
//!
//! A new device gets the group key by pairing through the relay: the device
//! that has it shows a code, the new one sends a proof of the code, and the
//! key comes back wrapped with a key stretched from the code (Argon2id), as
//! on the local network. See `docs/sync-relay.md`.

pub mod client;
pub mod google;
pub(crate) mod position;
pub mod recovery;

use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::group;
use crate::intake::{self, Delivery, Page, Permit, Place};
use crate::p2p::crypto::{self, GroupKeys, key_fingerprint};
use crate::p2p::transport::{
    self, DbLock, PAGE_LIMIT, PUSH_BODY_BUDGET, PUSH_PAGE_LIMIT, WireChange,
};
use crate::p2p::loading::Track;
use crate::p2p::schema::{PAYLOAD_VERSION, said_to_read};
use crate::p2p::{Change, HostLink, P2pResult, SyncEngine, TableCounts};
use crate::{ErrorCode, SyncError};
pub use client::{Account, RelayClient, RelayDevice, SignIn};
pub use recovery::SavedLedger;
use client::{RelayChange, RelayMessage};

const PULLER: &str = "ledgera-relay-pull";
const PAIRER: &str = "ledgera-relay-pair";
const KEY_MARK: &str = "key:";
/// A device that restored the group with the recovery key, was away longer than
/// the relay keeps changes or signed in with a group key it already had, asks
/// the others, through the feed (which keeps it until all of them took it), to
/// send their whole ledger again.
const RESYNC_MARK: &str = "resync:";
/// Ends the request of a device that reads packed pages. It is signed with the
/// rest of the marker, and earlier builds do not mind it.
const RESYNC_PACKED: &str = ":packed";
/// A page of a whole ledger on its way to a device that has nothing yet:
/// compressed, then sealed as one (see [`PackedPage`]). To builds before it this
/// is a `key:` marker without a signature, which they skip, so it must bring
/// them nothing new: see [`position::send_all_packed`].
const PAGE_MARK: &str = "key:page:";
/// Changes in a packed page, about 100 KB; fewer if they do not fit.
const PACKED_PAGE_LIMIT: usize = 2000;
/// A load the sending device said nothing more of for this long is not waited
/// for any longer.
const LOAD_SILENCE: Duration = Duration::from_secs(60);
/// How long one request of a load the person looks at waits: "Cancel" is heard
/// after it.
const LOAD_POLL_S: u64 = 3;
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

/// Pairing threads of stopped services: each ends with its poll.
fn last_polls() -> &'static Mutex<Vec<JoinHandle<()>>> {
    static POLLS: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());
    &POLLS
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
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

/// The content of a [`PAGE_MARK`] change.
#[derive(Serialize, Deserialize)]
struct PackedPage<C> {
    /// How many changes come in the pages after this one.
    left: u64,
    changes: C,
}

fn packed_aad(entity: &str) -> Vec<u8> {
    format!("ledgera-cloud-page\u{1f}{entity}").into_bytes()
}

/// `changes` as one change of the feed.
fn pack(keys: &GroupKeys, changes: &[Change], left: u64) -> P2pResult<RelayChange> {
    let entity = format!("{PAGE_MARK}{}", crypto::b64e(&crypto::random_bytes::<16>()));
    let page = PackedPage { left, changes };
    Ok(RelayChange {
        seq: 0,
        author: String::new(),
        blob: transport::seal_packed(keys, &page, &packed_aad(&entity))?,
        entity,
        hlc: transport::now_s().to_string(),
        deleted: false,
    })
}

fn unpack(keys: &GroupKeys, item: &RelayChange) -> P2pResult<PackedPage<Vec<Change>>> {
    transport::open_packed(keys, &item.blob, &packed_aad(&item.entity))
}

/// Keeps, until the relay takes it, the marker of `new` signed with `old`:
/// the devices still on `old` believe it, and those already on `new` do not
/// need it. The old key itself is not kept.
pub(crate) fn note_key_move(engine: &SyncEngine, old: &[u8], new: &[u8]) -> P2pResult<()> {
    let mark = Mark::new(format!("{KEY_MARK}{}", key_fingerprint(new)), old)?;
    position::key_moved(
        engine,
        &format!("{} {} {}", mark.entity, mark.hlc, mark.signatures),
    )
}

/// The recovery copy of `old` restores a group nobody uses after a revoke.
pub(crate) fn note_dead_copy(engine: &SyncEngine, old: &[u8]) -> P2pResult<()> {
    position::copy_died(engine, &key_fingerprint(old))
}

/// Signs the devices the group revoked out of the account. A relay that does
/// not answer is asked again with the next push.
fn sign_out_revoked(link: &HostLink, engine: &SyncEngine, client: &RelayClient) -> P2pResult<()> {
    for device_id in link.with_db_lock(|| group::waiting_sign_outs(engine))? {
        match client.revoke_device(&device_id) {
            Ok(()) => {}
            // Never signed in, or signed out already.
            Err(error) if error.code == ErrorCode::NotFound => {}
            Err(error) => return Err(error),
        }
        link.with_db_lock(|| group::sign_out_done(engine, &device_id))?;
    }
    Ok(())
}

/// The marker a device leaves in the feed when it starts using a group key.
/// A device that sees another key's marker signed with its own key knows the
/// group moved on without it (a revoke elsewhere gave the group a new key).
fn announce_key(link: &HostLink, engine: &SyncEngine, client: &RelayClient) -> P2pResult<()> {
    // Together: a key change writes both under the same lock.
    let news = link.with_db_lock(|| -> P2pResult<_> {
        let Some(key) = link.group_key() else {
            return Ok(None);
        };
        let fingerprint = key_fingerprint(&key);
        Ok(position::key_news(engine, &fingerprint)?
            .map(|moves| (key, fingerprint, moves, link.ledger_number())))
    })?;
    let Some((key, fingerprint, moves, ledger)) = news else {
        return Ok(());
    };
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
    client.push(&ledger, &page)?;
    link.with_db_lock(|| {
        // The ledger may have got another number, whose feed knows nothing yet.
        if link.ledger_number() == ledger {
            position::key_announced(engine, &fingerprint, &moves)
        } else {
            Ok(())
        }
    })?;
    // Only the device that revoked another one drops the recovery copy: one
    // that merely went to another group leaves the copy to those who stayed.
    if let Some(dead) = link.with_db_lock(|| position::dead_copy(engine))? {
        if let Ok(Some(blob)) = client.key_backup(&ledger)
            && recovery::fingerprint(&blob).as_deref() == Some(dead.as_str())
        {
            let _ = client.delete_key_backup(&ledger);
        }
        link.with_db_lock(|| position::dead_copy_gone(engine))?;
    }
    Ok(())
}

/// Whether the feed does not know the key this device uses now. Call it under
/// the ledger lock.
fn key_unannounced(link: &HostLink, engine: &SyncEngine) -> P2pResult<bool> {
    let Some(key) = link.group_key() else {
        return Ok(false);
    };
    Ok(position::key_news(engine, &key_fingerprint(&key))?.is_some())
}

/// The request for everybody's ledger. The nonce keeps requests of two devices
/// apart: made in the same second, they would carry the same signature, and each
/// would take the other's for its own and not answer.
fn resync_mark(group_key: &[u8]) -> P2pResult<Mark> {
    let nonce = crypto::b64e(&crypto::random_bytes::<8>());
    Mark::new(
        format!(
            "{RESYNC_MARK}{}:{nonce}{RESYNC_PACKED}",
            key_fingerprint(group_key)
        ),
        group_key,
    )
}

/// Asks the other devices with this group key to send their whole ledger again.
fn ask_resync(
    link: &HostLink,
    engine: &SyncEngine,
    client: &RelayClient,
    ledger: &str,
    group_key: &[u8],
) -> P2pResult<()> {
    let mark = resync_mark(group_key)?;
    // This device's own request asks nothing of it, whoever sends it back.
    link.with_db_lock(|| position::note_requests(engine, std::slice::from_ref(&mark.signatures)))?;
    client.push(ledger, &[mark.into_change()]).map(|_| ())
}

/// Notes which account and registration the relay named: another one starts the
/// exchange over (see [`position::signed_in`]).
fn bind_account(
    link: &HostLink,
    engine: &SyncEngine,
    held: &group::Held<'_>,
    account: &Account,
) -> P2pResult<()> {
    let registered = account
        .devices
        .iter()
        .find(|device| device.current)
        .map(|device| device.created_at);
    if position::signed_in(engine, &account.account_id, registered)? {
        group::forget_account(engine)?;
        link.set_left_out(engine, held, false)?;
    }
    group::note_account(engine, has_others(account))
}

/// Totals of one exchange with the relay.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RelayExchange {
    pub sent: u64,
    pub received: u64,
}

/// Sends the next page of a ledger that goes up packed. `None`: another
/// exchange of this device is at it.
fn push_packed(
    link: &HostLink,
    engine: &SyncEngine,
    client: &RelayClient,
) -> P2pResult<Option<u64>> {
    let Ok(_sending) = link.loading().sending.try_lock() else {
        return Ok(None);
    };
    let page = link.with_db_lock(|| -> P2pResult<_> {
        let (Some(through), Some(key)) = (position::packed_through(engine)?, link.group_key())
        else {
            return Ok(None);
        };
        // The others hear of a new key first: see `push_pending`.
        if key_unannounced(link, engine)? {
            return Ok(None);
        }
        let cursor = position::sent_through(engine)?;
        let mut changes = engine.changes_since(cursor, PACKED_PAGE_LIMIT, None)?.0;
        changes.retain(|change| change.lseq <= through);
        let ledger = link.ledger_number();
        Ok(Some((changes, through, key, ledger, position::turn(engine)?)))
    })?;
    let Some((mut changes, through, key, ledger, turn)) = page else {
        return Ok(Some(0));
    };
    let keys = GroupKeys::from_group_key(&key)?;
    let (item, next, left) = loop {
        let end = changes.last().map_or(through, |last| last.lseq);
        let left = link.with_db_lock(|| engine.left_between(end, through))?;
        let item = pack(&keys, &changes, left)?;
        if item.blob.len() <= PUSH_BODY_BUDGET {
            break (item, if left == 0 { through } else { end }, left);
        }
        if changes.len() == 1 {
            return Err(ErrorCode::Quota.because("a change is too large to send to the cloud"));
        }
        changes.truncate(changes.len() / 2);
    };
    client.push(&ledger, &[item])?;
    link.with_db_lock(|| position::sent_packed(engine, turn, next, left == 0))?;
    Ok(Some(changes.len() as u64))
}

/// See [`SyncEngine::clock_is_right`]: here the relay is the witness.
fn right_the_clock(link: &HostLink, engine: &SyncEngine, client: &RelayClient) -> P2pResult<()> {
    if link.with_db_lock(|| engine.stamps_run_ahead())? && client.clock_agrees()? {
        link.with_db_lock(|| engine.clock_is_right())?;
    }
    Ok(())
}

/// Sends this device's changes the relay does not have yet. Nothing more goes
/// up once `cancelled` says so; the next push goes on from there.
pub fn push_pending(
    link: &HostLink,
    engine: &SyncEngine,
    client: &RelayClient,
    cancelled: &dyn Fn() -> bool,
) -> P2pResult<u64> {
    right_the_clock(link, engine, client)?;
    sign_out_revoked(link, engine, client)?;
    announce_key(link, engine, client)?;
    let ask = link.with_db_lock(|| -> P2pResult<_> {
        // The first upload of the only device of the account: nobody reads it
        // one by one, and whoever comes later gets the ledger anew.
        if link.group_key().is_some()
            && position::sent_through(engine)? == 0
            && position::packed_through(engine)?.is_none()
            && !group::account_shared(engine)?
        {
            position::send_all_packed(engine, true)?;
        }
        Ok(match link.group_key() {
            Some(key) if position::asks_for_all(engine)? => {
                Some((key, position::turn(engine)?, link.ledger_number()))
            }
            _ => None,
        })
    })?;
    if let Some((group_key, turn, ledger)) = ask {
        ask_resync(link, engine, client, &ledger, &group_key)?;
        link.with_db_lock(|| position::asked_for_all(engine, turn))?;
    }
    let mut sent = 0;
    while !cancelled() {
        // The key, the number and the turn belong to the page: if the group moves
        // to a new key or a newcomer needs everything meanwhile, it does not count.
        let (changes, cursor, group_key, ledger, turn, news, last) =
            link.with_db_lock(|| -> P2pResult<_> {
                engine.ingest()?;
                let cursor = position::sent_through(engine)?;
                let packed = position::packed_through(engine)?.is_some();
                Ok((
                    if packed {
                        None
                    } else {
                        Some(engine.changes_since(cursor, PUSH_PAGE_LIMIT, None)?.0)
                    },
                    cursor,
                    link.group_key(),
                    link.ledger_number(),
                    position::turn(engine)?,
                    key_unannounced(link, engine)?,
                    engine.last_lseq()?,
                ))
            })?;
        // A key that changed since the last look: the others hear of it before
        // anything sealed with it, or they would take this device for one that
        // was left behind.
        if news {
            announce_key(link, engine, client)?;
            continue;
        }
        let Some(group_key) = group_key else {
            return Ok(sent);
        };
        let Some(changes) = changes else {
            match push_packed(link, engine, client)? {
                Some(count) => sent += count,
                None => return Ok(sent),
            }
            continue;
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
                return Err(ErrorCode::Quota.because("a change is too large to send to the cloud"));
            }
            if size + item_size > PUSH_BODY_BUDGET {
                break;
            }
            size += item_size;
            next = change.lseq;
            page.push(item);
        }
        // The others may take this page before the next one is here: the last
        // change tells them how much follows it.
        let end = changes.iter().find(|change| change.lseq == next);
        if let (Some(change), Some(item)) = (end, page.last_mut()) {
            let left = link.with_db_lock(|| engine.left_between(next, last))?;
            if left > 0 {
                item.blob = transport::seal_change(&keys, change, Some(left))?.blob;
            }
        }
        client.push(&ledger, &page)?;
        sent += page.len() as u64;
        link.with_db_lock(|| position::sent(engine, turn, next))?;
    }
    Ok(sent)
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
    /// A whole ledger came, and it is in this one.
    pub loaded: bool,
    /// One began to come, and the device that sends it went silent.
    pub broken_off: bool,
}

/// A whole ledger on its way: its pages are kept until the last one is here.
struct Gathering<'a> {
    /// Where in the feed it began; the place moves when all of it is here.
    since: i64,
    /// Fingerprint of the key its pages are read with.
    key: String,
    /// The last page said that more come.
    open: bool,
    /// When the last page came.
    heard: Instant,
    /// Until this ends no other exchange takes the same load.
    _turn: MutexGuard<'a, ()>,
}

/// The relay's feed for this device.
struct RelayFeed<'a> {
    link: &'a HostLink,
    client: &'a RelayClient,
    cancelled: &'a dyn Fn() -> bool,
    /// How long the next request may wait for news.
    wait_s: u64,
    track: &'a Track<'a>,
    /// The person waits for this load on the screen that began it.
    watched: bool,
    gathering: Option<Gathering<'a>>,
    /// The last page ends a load.
    ends_load: bool,
    /// Fingerprint of the key the last page was read with.
    read_with: Option<String>,
    /// The number of the ledger whose feed the last page is from.
    ledger: String,
    asked: bool,
    /// What the markers of the last page say (see [`Mark`]).
    left_out: Option<bool>,
    requests: Vec<String>,
    /// Those of devices that read packed pages.
    packed_requests: Vec<String>,
    /// What the last page held, counted once it is taken: a page read with a
    /// key this device just gave up is read again.
    read: PullOutcome,
    outcome: PullOutcome,
}

impl Permit for RelayFeed<'_> {
    fn ledger(&self) -> &DbLock {
        self.link.ledger_lock()
    }

    fn check(&self) -> P2pResult<()> {
        if (self.cancelled)() {
            return Err(intake::stopped());
        }
        let now = self.link.group_key().map(|key| key_fingerprint(&key));
        if self.read_with.is_some()
            && (now != self.read_with || self.link.ledger_number() != self.ledger)
        {
            return Err(intake::group_changed());
        }
        Ok(())
    }
}

impl Place for RelayFeed<'_> {
    fn feed(&self) -> &str {
        "cloud"
    }

    fn through(&self, engine: &SyncEngine) -> P2pResult<i64> {
        position::read_through(engine)
    }

    fn quiet(&self, engine: &SyncEngine) -> P2pResult<bool> {
        position::all_sent(engine)
    }

    fn moved(
        &self,
        engine: &SyncEngine,
        held: &group::Held<'_>,
        through: i64,
        quiet: bool,
    ) -> P2pResult<()> {
        position::read(engine, through, quiet)?;
        if let Some(left_out) = self.left_out {
            self.link.set_left_out(engine, held, left_out)?;
        }
        if !(self.requests.is_empty() && self.packed_requests.is_empty()) {
            group::note_account(engine, true)?;
        }
        let packed = position::note_requests(engine, &self.packed_requests)?;
        let single = position::note_requests(engine, &self.requests)?;
        if self.watched {
            // Older than this device's place in the group: what it had of its own
            // went up when it entered, and the rest it has from the others.
        } else if single {
            position::send_all_again(engine)?;
        } else if packed {
            position::send_all_packed(engine, false)?;
        }
        Ok(())
    }
}

impl Delivery for RelayFeed<'_> {
    fn fetch(&mut self, engine: &SyncEngine, since: i64) -> P2pResult<Page> {
        let wait = std::mem::take(&mut self.wait_s);
        self.ledger = self.link.ledger_number();
        // The number may have changed after the place was read, and the place is
        // one in the feed of that number.
        let place = self.gathering.as_ref().map_or(since, |load| load.since);
        if position::read_through(engine)? != place {
            return Err(intake::group_changed());
        }
        let page = self.client.pull(&self.ledger, since, PAGE_LIMIT, wait)?;
        if self.link.ledger_number() != self.ledger {
            return Err(intake::group_changed());
        }
        // The long poll may have started before this device joined a group
        // (or a new key): read with the key it holds now, or the group's
        // fresh changes would be skipped as unreadable.
        let Some(group_key) = self.link.group_key().filter(|_| !(self.cancelled)()) else {
            return Err(intake::stopped());
        };
        let keys = GroupKeys::from_group_key(&group_key)?;
        let mine = key_fingerprint(&group_key);
        if self.gathering.as_ref().is_some_and(|load| load.key != mine) {
            return Err(intake::group_changed());
        }
        // Asked before the place moves on: if this fails, the next pull hears
        // of the missed changes again.
        if page.missed && !self.asked {
            ask_resync(self.link, engine, self.client, &self.ledger, &group_key)?;
            self.asked = true;
            // It may have missed such a request itself.
            self.link
                .with_db_lock(|| position::send_all_again(engine))?;
        }
        // A change sealed with another key comes from a device the group moved
        // away from (a revoked one, or one that missed the new key). It is
        // skipped so it never blocks the feed; the devices resend everything
        // when that device pairs again.
        let mut changes = Vec::with_capacity(page.changes.len());
        // What the pages of a load say counts once, when all of it is taken.
        let mut read = std::mem::take(&mut self.read);
        if self.gathering.is_none() {
            read = PullOutcome::default();
            self.requests.clear();
            self.packed_requests.clear();
            // The last key marker signed with this device's key says whether the
            // group moved to a key this device does not have.
            self.left_out = None;
        }
        let mut left = None;
        // What the author of the last change said follows it.
        let mut follows = None;
        let news = !page.changes.is_empty();
        for item in page.changes {
            if item.entity.starts_with(PAGE_MARK) {
                match unpack(&keys, &item) {
                    Ok(packed) => {
                        read.readable_authors.insert(item.author);
                        read.readable += packed.changes.len() as u64;
                        left = Some(packed.left);
                        changes.extend(packed.changes.into_iter().map(|change| Change {
                            lseq: item.seq,
                            ..change
                        }));
                    }
                    Err(_) => {
                        read.unreadable += 1;
                        read.stale_authors.insert(item.author);
                    }
                }
                continue;
            }
            if let Some(fingerprint) = item.entity.strip_prefix(KEY_MARK) {
                if Mark::signature(&item, &keys).is_some() {
                    self.left_out = Some(mine != fingerprint);
                }
                continue;
            }
            if item.entity.starts_with(RESYNC_MARK) {
                let requests = if item.entity.ends_with(RESYNC_PACKED) {
                    &mut self.packed_requests
                } else {
                    &mut self.requests
                };
                requests.extend(Mark::signature(&item, &keys).map(str::to_owned));
                continue;
            }
            let wire = WireChange {
                seq: item.seq,
                entity: item.entity,
                hlc: item.hlc,
                deleted: item.deleted,
                blob: item.blob,
            };
            match transport::open_change(&keys, &wire) {
                Ok((change, told)) => {
                    follows = told;
                    read.readable_authors.insert(item.author);
                    read.readable += 1;
                    changes.push(change);
                }
                Err(_) => {
                    read.unreadable += 1;
                    read.stale_authors.insert(item.author);
                }
            }
        }
        // Left out, it is this device that has the old key, not the authors:
        // blaming them would show up right after it pairs again.
        if self.left_out.unwrap_or_else(|| self.link.left_out()) {
            read.stale_authors.clear();
        }
        self.read = read;
        self.gather(since, &mine, left, news)?;
        self.read_with = Some(mine);
        Ok(Page {
            changes,
            next: page.next,
            more: page.more,
            // Compared when a device enters the group.
            base_currency: None,
            left: left.or(follows),
        })
    }

    fn loads(&self) -> bool {
        self.gathering.is_some()
    }

    fn gathers(&self) -> bool {
        self.gathering.as_ref().is_some_and(|load| load.open)
    }

    fn loaded(&self, percent: Option<u8>) -> P2pResult<()> {
        self.track.show(percent)
    }

    fn taken(&mut self, since: i64, page: &Page) -> P2pResult<()> {
        // The next page is read with the key of then.
        self.read_with = None;
        self.gathering = None;
        self.outcome.loaded |= std::mem::take(&mut self.ends_load);
        let read = std::mem::take(&mut self.read);
        self.outcome.readable += read.readable;
        self.outcome.unreadable += read.unreadable;
        self.outcome.stale_authors.extend(read.stale_authors);
        self.outcome.readable_authors.extend(read.readable_authors);
        if page.next > since {
            self.client.ack(&self.ledger, page.next)?;
        }
        Ok(())
    }
}

impl RelayFeed<'_> {
    /// Notes what a page after `since` says of a whole ledger on its way:
    /// `left` of it is still to come.
    fn gather(
        &mut self,
        since: i64,
        key: &str,
        left: Option<u64>,
        news: bool,
    ) -> P2pResult<()> {
        let open = left.is_some_and(|left| left > 0);
        self.ends_load = left == Some(0);
        if let Some(load) = &mut self.gathering {
            if let Some(left) = left {
                load.open = left > 0;
            }
            if news {
                load.heard = Instant::now();
            } else if load.open && load.heard.elapsed() >= LOAD_SILENCE {
                if self.watched {
                    self.outcome.broken_off = true;
                    return Err(intake::stopped());
                }
                // It would hold up what the other devices send. The rest
                // follows when that device is back.
                load.open = false;
            }
        } else if left.is_some() {
            let turn = loop {
                match self.link.loading().taking.try_lock() {
                    Ok(turn) => break turn,
                    // The background gives up with its next request.
                    Err(_) if self.watched && !(self.cancelled)() => {
                        self.track.show(None)?;
                        thread::sleep(Duration::from_millis(100));
                    }
                    Err(_) => return Err(intake::stopped()),
                }
            };
            self.gathering = Some(Gathering {
                since,
                key: key.to_owned(),
                open,
                heard: Instant::now(),
                _turn: turn,
            });
        }
        if self.gathers() {
            self.wait_s = if self.watched {
                LOAD_POLL_S
            } else {
                client::MAX_WAIT_S
            };
        }
        Ok(())
    }
}

/// Applies what other devices left on the relay. The first request may wait
/// up to `wait_s` for news (long poll); nothing is applied once `cancelled`
/// says so (the service stopped during the wait), nor a page read with a key
/// this device no longer has: the next pull reads it again.
pub fn pull_available(
    link: &HostLink,
    engine: &SyncEngine,
    client: &RelayClient,
    wait_s: u64,
    cancelled: &dyn Fn() -> bool,
) -> P2pResult<PullOutcome> {
    let track = link.loading().track(false);
    pull(link, engine, client, wait_s, cancelled, &track, false)
}

fn pull(
    link: &HostLink,
    engine: &SyncEngine,
    client: &RelayClient,
    wait_s: u64,
    cancelled: &dyn Fn() -> bool,
    track: &Track<'_>,
    watched: bool,
) -> P2pResult<PullOutcome> {
    let mut feed = RelayFeed {
        track,
        watched,
        gathering: None,
        ends_load: false,
        packed_requests: Vec::new(),
        link,
        client,
        cancelled,
        wait_s,
        read_with: None,
        ledger: String::new(),
        asked: false,
        left_out: None,
        requests: Vec::new(),
        read: PullOutcome::default(),
        outcome: PullOutcome::default(),
    };
    let mut received = TableCounts::new();
    match intake::take_all(engine, &mut feed, &mut received) {
        Err(error) if !matches!(error.code, ErrorCode::Stopped | ErrorCode::GroupChanged) => {
            Err(error)
        }
        _ => {
            feed.outcome.received = received.values().copied().map(u64::from).sum();
            Ok(feed.outcome)
        }
    }
}

/// Whether this device has changes the relay does not have yet.
fn has_pending(link: &HostLink, engine: &SyncEngine) -> P2pResult<bool> {
    let fingerprint = link.group_key().map(|key| key_fingerprint(&key));
    link.with_db_lock(|| -> P2pResult<bool> {
        engine.ingest()?;
        Ok(!group::waiting_sign_outs(engine)?.is_empty()
            || position::has_news(engine, fingerprint.as_deref())?)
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
    /// Another device erased this ledger from the cloud: the app turns the
    /// cloud off for it.
    pub erased: bool,
    /// This device has no group key yet: pair it first.
    pub needs_pairing: bool,
    pub syncing: bool,
    pub last_sync_s: i64,
    pub sent: u64,
    pub received: u64,
    pub pairing_open: bool,
    pub pairing_expires_in_s: u64,
    pub last_error: Option<SyncError>,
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
    /// Changes of the group's ledger that took effect here. 0 from a device
    /// with an earlier build: what it sends arrives by the background pull.
    pub received: u64,
    /// The ledger is not here yet: the line broke or the other device went
    /// away. The background pull takes it when it can.
    pub unfinished: bool,
}

/// A group key with what came along (see `group::Entry`).
struct GivenKey {
    key: Vec<u8>,
    base: Option<String>,
    past: Vec<String>,
    ledger: String,
    /// The host sends its ledger in packed pages right after the key.
    packed: bool,
}

struct Shared {
    link: HostLink,
    client: RelayClient,
    account_id: String,
    email: String,
    stop: AtomicBool,
    online: AtomicBool,
    signed_out: AtomicBool,
    erased: AtomicBool,
    syncing: AtomicBool,
    last_sync_s: AtomicI64,
    sent: AtomicU64,
    received: AtomicU64,
    /// Bumped by `sync_now` and pairing to wake the pusher at once.
    nudge: AtomicBool,
    /// Counts the calls of `sync_now`: each ends the puller's pause after failures.
    wakes: AtomicU64,
    last_error: Mutex<Option<SyncError>>,
    pairing: Mutex<Option<PairingWindow>>,
    /// Last broadcast message seen (pair requests go to every device).
    broadcast_seen: AtomicI64,
    /// Answers to this device's pair request. The pairing thread is the only
    /// reader of the message box (a read takes direct messages off the
    /// server), so it hands them over here.
    answers: Mutex<Vec<RelayMessage>>,
    /// A build that does not know the number of this ledger was refused. The
    /// notice stays until another pairing: an exchange a moment later would hide it.
    old_build_refused: AtomicBool,
    /// This device enters a group: only the join itself reads the feed and
    /// writes to it, or the background would pass over what is sealed with the
    /// new key already.
    joining: AtomicBool,
    /// Held while pair requests are answered.
    answering: Mutex<()>,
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

    /// The background leaves the feed alone.
    fn reads_nothing(&self) -> bool {
        self.stopped() || self.joining.load(Ordering::SeqCst)
    }

    /// The relay has nothing more for this device.
    fn refused(&self) -> bool {
        self.signed_out.load(Ordering::SeqCst) || self.erased.load(Ordering::SeqCst)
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
    fn standing_notice(&self) -> Option<SyncError> {
        if self.link.left_out() {
            Some(
                ErrorCode::OtherGroup
                    .because("a change in the cloud cannot be read with this group's key"),
            )
        } else if !lock(&self.stale_authors).is_empty() {
            Some(ErrorCode::StaleDevice.because(
                "changes from a device with an old group key were skipped: pair that device again",
            ))
        } else if self.old_build_refused.load(Ordering::SeqCst) {
            Some(
                ErrorCode::Insecure
                    .because("this ledger needs a newer Ledgera: update it on both devices"),
            )
        } else {
            None
        }
    }

    fn fail(&self, error: &SyncError) {
        match error.code {
            ErrorCode::SignedOut => self.signed_out.store(true, Ordering::SeqCst),
            ErrorCode::LedgerErased => self.erased.store(true, Ordering::SeqCst),
            ErrorCode::ServerUnreachable | ErrorCode::ServerCertificate => {
                self.online.store(false, Ordering::SeqCst);
            }
            _ => {}
        }
        *lock(&self.last_error) = Some(error.clone());
    }

    /// Sleeps up to `duration`, waking early when the service stops.
    fn pause(&self, duration: Duration) {
        let until = Instant::now() + duration;
        while Instant::now() < until && !self.stopped() {
            thread::sleep(Duration::from_millis(200).min(until - Instant::now()));
        }
    }

    /// Like `pause`, but `sync_now` ends it too; true when it did.
    fn pause_until_woken(&self, duration: Duration, wakes: u64) -> bool {
        let until = Instant::now() + duration;
        while Instant::now() < until && !self.stopped() {
            if self.wakes.load(Ordering::SeqCst) != wakes {
                return true;
            }
            self.pause(Duration::from_millis(200));
        }
        false
    }

    fn exchange(
        &self,
        engine: &SyncEngine,
        wait_s: u64,
    ) -> P2pResult<(RelayExchange, PullOutcome)> {
        if self.link.group_key().is_none() {
            return Err(ErrorCode::NotPaired.because("this device is not paired yet"));
        }
        self.syncing.store(true, Ordering::SeqCst);
        let result = (|| {
            let sent = push_pending(&self.link, engine, &self.client, &|| self.stopped())?;
            let pulled =
                pull_available(&self.link, engine, &self.client, wait_s, &|| self.reads_nothing())?;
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
        while !self.stopped() && !self.refused() {
            if self.link.group_key().is_none() || self.joining.load(Ordering::SeqCst) {
                self.pause(Duration::from_secs(1));
                continue;
            }
            let wakes = self.wakes.load(Ordering::SeqCst);
            let pulled = pull_available(
                &self.link,
                &engine,
                &self.client,
                client::MAX_WAIT_S,
                &|| self.reads_nothing(),
            )
            .and_then(|outcome| {
                // What gets new stamps is news for the pusher.
                right_the_clock(&self.link, &engine, &self.client)?;
                Ok(outcome)
            });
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
                let pause = BACKOFF[failures.min(BACKOFF.len() - 1)];
                if self.pause_until_woken(pause, wakes) {
                    failures = 0;
                } else {
                    failures += 1;
                }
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
        while !self.stopped() && !self.refused() {
            self.pause(Duration::from_millis(500));
            // The join sends what this device has. Before it is done, this
            // would ask the others for the ledger the host sends anyway.
            if self.joining.load(Ordering::SeqCst) {
                continue;
            }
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
            if self.joining.load(Ordering::SeqCst) {
                continue;
            }
            self.syncing.store(true, Ordering::SeqCst);
            let result = push_pending(&self.link, &engine, &self.client, &|| self.stopped())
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
        while !self.stopped() && !self.refused() {
            match self
                .client
                .messages(self.broadcast_seen.load(Ordering::SeqCst), PAIRING_POLL_S)
            {
                Ok(messages) => {
                    let _answering = lock(&self.answering);
                    if self.stopped() {
                        return;
                    }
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

    /// Whether the account has no device besides this one and `device_id`.
    fn only_other(&self, device_id: &str) -> bool {
        self.client.account().is_ok_and(|account| {
            account
                .devices
                .iter()
                .all(|device| device.current || device.id == device_id)
        })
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
        // A build from before profiles would sync this ledger as its first one.
        let ledger = self.link.ledger_number();
        if !ledger.is_empty() && body.get("ledgers") != Some(&Value::Bool(true)) {
            self.old_build_refused.store(true, Ordering::SeqCst);
            *lock(&self.last_error) = self.standing_notice();
            let _ = self
                .client
                .send_message(&message.sender, &json!({ "t": "pair-reject" }).to_string());
            return;
        }
        // The same for one that could not read all of it.
        if let Some(refusal) = self.link.too_new_for(said_to_read(body.get("reads"))) {
            self.old_build_refused.store(true, Ordering::SeqCst);
            *lock(&self.last_error) = self.standing_notice();
            let reject = json!({ "t": "pair-reject", "needs": refusal["needs"] });
            let _ = self.client.send_message(&message.sender, &reject.to_string());
            return;
        }
        let secret = json!({
            "key": crypto::b64e(&group_key),
            "base": self.link.base_currency(),
            "past": self.link.past_keys(),
            "ledger": ledger,
            "packed": true,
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
            self.old_build_refused.store(false, Ordering::SeqCst);
            self.link.close_lan_pairing();
            // The new device starts with an empty feed: send it the whole ledger.
            let packed = body.get("packed") == Some(&Value::Bool(true));
            let nobody_else = packed && self.only_other(&message.sender);
            let again = SyncEngine::attach(self.link.db_path()).and_then(|engine| {
                self.link.with_db_lock(|| {
                    group::note_account(&engine, true)?;
                    if packed {
                        position::send_all_packed(&engine, nobody_else)
                    } else {
                        position::send_all_again(&engine)
                    }
                })
            });
            if let Err(error) = again {
                self.fail(&error);
            }
            self.nudge.store(true, Ordering::SeqCst);
        }
    }
}

/// While it lives, the background does not read the feed.
struct Joining<'a>(&'a Shared);

impl<'a> Joining<'a> {
    fn begin(shared: &'a Shared) -> Self {
        shared.joining.store(true, Ordering::SeqCst);
        // A page being applied right now ends first.
        shared.link.with_db_lock(|| ());
        Self(shared)
    }
}

impl Drop for Joining<'_> {
    fn drop(&mut self) {
        self.0.joining.store(false, Ordering::SeqCst);
    }
}

pub struct RelayService {
    shared: Arc<Shared>,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

impl RelayService {
    /// Starts relay sync for the running local-network service.
    pub fn start(link: HostLink, server: &str, device_token: &str) -> P2pResult<Self> {
        Self::start_client(link, RelayClient::signed_in(server, device_token)?)
    }

    /// The same when a person has just turned the cloud on for this ledger: it
    /// comes back even if it was erased.
    pub fn resume(link: HostLink, server: &str, device_token: &str) -> P2pResult<Self> {
        let client = RelayClient::signed_in(server, device_token)?;
        if client.resume_ledger(&link.ledger_number())? {
            let engine = SyncEngine::attach(link.db_path())?;
            link.with_db_lock(|| position::feed_erased(&engine))?;
        }
        Self::start_client(link, client)
    }

    fn start_client(link: HostLink, client: RelayClient) -> P2pResult<Self> {
        let account = client.account()?;
        // What was sent before is not for this service: a request to pair waits
        // on the relay for minutes and would count against the next code.
        let seen = client.messages(0, 0)?.last().map_or(0, |last| last.id);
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
            erased: AtomicBool::new(false),
            syncing: AtomicBool::new(false),
            last_sync_s: AtomicI64::new(0),
            sent: AtomicU64::new(0),
            received: AtomicU64::new(0),
            nudge: AtomicBool::new(true),
            wakes: AtomicU64::new(0),
            last_error: Mutex::new(None),
            pairing: Mutex::new(None),
            broadcast_seen: AtomicI64::new(seen),
            answers: Mutex::new(Vec::new()),
            old_build_refused: AtomicBool::new(false),
            joining: AtomicBool::new(false),
            answering: Mutex::new(()),
            stale_authors: Mutex::new(BTreeSet::new()),
        });
        let mut threads = Vec::new();
        for (name, run) in [
            (PULLER, Shared::run_puller as fn(Arc<Shared>)),
            ("ledgera-relay-push", Shared::run_pusher),
            (PAIRER, Shared::run_pairing),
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

    /// Stops the background work. The puller and the pairing thread may still
    /// be in a long poll: they are not waited for, and do nothing with what it
    /// brings. A page being applied or a pair request being answered right now
    /// is waited for: the caller may copy the ledger next (see `docs/updater.md`).
    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        for handle in lock(&self.threads).drain(..) {
            match handle.thread().name() {
                Some(PULLER) => {}
                Some(PAIRER) => {
                    let mut polls = lock(last_polls());
                    polls.retain(|poll| !poll.is_finished());
                    polls.push(handle);
                }
                _ => {
                    let _ = handle.join();
                }
            }
        }
        drop(lock(&self.shared.answering));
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
            erased: shared.erased.load(Ordering::SeqCst),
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
                .filter(|error| error.code != ErrorCode::OtherGroup || shared.link.left_out()),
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

    /// Erases this ledger from the cloud, for every device of the account; the
    /// ledgers themselves stay.
    pub fn erase_ledger(&self) -> P2pResult<()> {
        let shared = &self.shared;
        shared.client.erase_ledger(&shared.link.ledger_number())?;
        self.stop();
        self.note_account(false)
    }

    /// Exchange with the relay now: send this device's changes, then apply
    /// what is waiting.
    pub fn sync_now(&self) -> P2pResult<RelayExchange> {
        self.shared.wakes.fetch_add(1, Ordering::SeqCst);
        self.shared.nudge.store(true, Ordering::SeqCst);
        let engine = SyncEngine::attach(self.shared.link.db_path())?;
        let result = self.shared.exchange(&engine, 0);
        let done = result.as_ref().map(|(done, _)| *done).map_err(Clone::clone);
        self.shared.record(&done);
        if let Ok((_, pulled)) = &result {
            self.shared.note_pull(pulled);
        }
        done
    }

    /// The app is in front of the person again: exchanges now, if there is a group. How it went is
    /// in the status, as for the exchanges of the background.
    pub fn wake(&self) {
        if self.shared.link.group_key().is_some() && !self.shared.refused() {
            let _ = self.sync_now();
        }
    }

    /// Shows a code another device of the account can join this group with.
    pub fn open_pairing(&self) -> P2pResult<RelayPairing> {
        if self.shared.link.group_key().is_none() {
            return Err(ErrorCode::NotPaired.because("this device is not paired yet"));
        }
        // Requests sent before this window were already answered as closed
        // by the pairing thread, so none counts against this code.
        let code = crypto::new_pairing_code();
        self.shared.old_build_refused.store(false, Ordering::SeqCst);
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
        self.shared.old_build_refused.store(false, Ordering::SeqCst);
        *lock(&self.shared.pairing) = None;
    }

    /// Joins the group of the device of this account that shows `code`.
    /// `replace` swaps this ledger's entries for the group's (a backup is
    /// saved first); otherwise they are merged into the group. Returns when the
    /// group's ledger is here; [`crate::p2p::loading`] tells how far it is, and
    /// [`crate::p2p::cancel_load`] stops it and leaves everything as it was.
    pub fn join(&self, code: &str, replace: bool) -> P2pResult<RelayJoin> {
        let shared = &self.shared;
        let _joining = Joining::begin(shared);
        let pair_key = crypto::pairing_key(
            code,
            &pairing_salt(&shared.account_id),
            shared.link.fast_kdf(),
        )?;
        let request = json!({
            "t": "pair-request",
            "proof": pairing_proof(&pair_key, shared.link.device_id(), &shared.account_id),
            "name": shared.link.device_name(),
            // This build understands the number of a ledger and packed pages.
            "ledgers": true,
            "packed": true,
            "reads": PAYLOAD_VERSION,
        });
        // The last poll of a service stopped just now would take the answer off the server.
        let polls = std::mem::take(&mut *lock(last_polls()));
        for poll in polls {
            let _ = poll.join();
        }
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
                return Err(ErrorCode::CloudStopped.because("sync is stopped"));
            }
            if shared.signed_out.load(Ordering::SeqCst) {
                return Err(client::signed_out());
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
                    Some("pair-reject")
                        if body.get("needs").and_then(Value::as_i64) > Some(PAYLOAD_VERSION) =>
                    {
                        return Err(ErrorCode::UpdateApp
                            .because("the other device runs a newer Ledgera: update the app here"));
                    }
                    Some("pair-reject") => return Err(ErrorCode::WrongCode.because("wrong code")),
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
                            .map_err(|_| ErrorCode::WrongCode.because("wrong code"))?;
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
                            packed: secret.get("packed") == Some(&Value::Bool(true)),
                            past: transport::text_list(secret.get("past")),
                            ledger: secret
                                .get("ledger")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned(),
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
            return Err(
                ErrorCode::CloudPairingClosed.because("no device has a pairing window open")
            );
        }
        Err(ErrorCode::NoAnswer.because("no device answered: check that the code is still shown"))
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
        let loading = shared.link.loading();
        loading.begin();
        let (entered, before) = shared.link.enter_group(
            &given.key,
            given.base.as_deref(),
            replace,
            &given.past,
            host.as_ref().map(|(id, _)| id.as_str()),
            &given.ledger,
        )?;
        let backup = entered.backup;
        *lock(&shared.last_error) = None;
        let engine = SyncEngine::attach(shared.link.db_path())?;
        shared.link.with_db_lock(|| {
            // The host sends everything after its answer, and nothing has read
            // the feed since the question (see `Shared::joining`).
            if host.is_some() {
                position::taken_in(&engine)
            } else {
                position::ask_for_all(&engine)
            }
        })?;
        let (mut received, mut unfinished) = (0, false);
        if given.packed {
            match self.first_load(&engine, &loading.track(true)) {
                Ok(done) => (received, unfinished) = done,
                Err(error) if error.code == ErrorCode::LoadCancelled => {
                    match before.map(|before| shared.link.go_back(before)) {
                        Some(Ok(true)) => return Err(error),
                        Some(Err(error)) => return Err(error),
                        // It stays in the group, and the ledger comes later.
                        Some(Ok(false)) | None => unfinished = true,
                    }
                }
                Err(error) => {
                    shared.fail(&error);
                    unfinished = true;
                }
            }
        }
        shared.nudge.store(true, Ordering::SeqCst);
        let (peer_device_id, peer_name) = host.unwrap_or_default();
        Ok(RelayJoin {
            group_key: crypto::b64e(&given.key),
            peer_device_id,
            peer_name,
            backup,
            received,
            unfinished,
        })
    }

    /// Takes the ledger the host sends after its answer. Returns the changes
    /// that took effect and whether the ledger is still missing.
    fn first_load(&self, engine: &SyncEngine, track: &Track<'_>) -> P2pResult<(u64, bool)> {
        let shared = &self.shared;
        let stopped = || shared.stopped();
        track.show(None)?;
        // First what this device has of its own: the ledger that comes would
        // go back up behind it (see `Place::quiet`).
        let sent = push_pending(&shared.link, engine, &shared.client, &stopped)?;
        let mut done = RelayExchange { sent, received: 0 };
        let began = Instant::now();
        let mut unfinished = true;
        while unfinished && !shared.stopped() && began.elapsed() < LOAD_SILENCE {
            track.show(None)?;
            let pulled = pull(
                &shared.link,
                engine,
                &shared.client,
                LOAD_POLL_S,
                &stopped,
                track,
                true,
            )?;
            done.received += pulled.received;
            shared.note_pull(&pulled);
            unfinished = !pulled.loaded;
            if pulled.broken_off {
                break;
            }
        }
        shared.record(&Ok(done));
        Ok((done.received, unfinished))
    }

    // ----- recovery key --------------------------------------------------------

    /// Whether the account keeps a recovery copy of this ledger, and whether it
    /// holds this device's group key.
    pub fn recovery_state(&self) -> P2pResult<RecoveryState> {
        let Some(blob) = self
            .shared
            .client
            .key_backup(&self.shared.link.ledger_number())?
        else {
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

    /// Enters the group of a copy the recovery key opened ([`saved_ledgers`])
    /// instead of pairing: no other device needs to be at hand. `replace` as in
    /// [`Self::join`].
    pub fn restore(&self, saved: &SavedLedger, replace: bool) -> P2pResult<RelayJoin> {
        let given = GivenKey {
            key: saved.group_key.clone(),
            base: saved.base.clone(),
            past: Vec::new(),
            ledger: saved.ledger.clone(),
            packed: false,
        };
        self.adopt(&given, replace, None)
    }
}

// ----- the recovery key of an account ------------------------------------------
//
// One key opens the copies of all ledgers. None of this needs a ledger to be
// open: the app keeps the group keys.

/// Keeps `ledgers` under `recovery_key`, in place of their earlier copies.
/// Returns how many other ledgers of the account stay under the key they had:
/// this installation has no group key of theirs. After a failure the earlier
/// copies are put back, as far as the relay still answers.
pub fn save_recovery_key(
    client: &RelayClient,
    recovery_key: &str,
    ledgers: &[SavedLedger],
    fast: bool,
) -> P2pResult<usize> {
    let mut opener = recovery::Opener::new(recovery_key, fast)?;
    let before = client.key_backups()?;
    let copies = opener.seal(ledgers, &before)?;
    for (done, (saved, copy)) in ledgers.iter().zip(&copies).enumerate() {
        if let Err(error) = client.set_key_backup(&saved.ledger, copy) {
            for saved in &ledgers[..done] {
                let earlier = before.iter().find(|(ledger, _)| *ledger == saved.ledger);
                let _ = match earlier {
                    Some((ledger, blob)) => client.set_key_backup(ledger, blob),
                    None => client.delete_key_backup(&saved.ledger),
                };
            }
            return Err(error);
        }
    }
    Ok(before
        .iter()
        .filter(|(ledger, _)| ledgers.iter().all(|saved| saved.ledger != *ledger))
        .count())
}

/// The ledgers of the account `recovery_key` opens. Fails when there are none,
/// saying whether the key is wrong or nothing is saved.
pub fn saved_ledgers(
    client: &RelayClient,
    recovery_key: &str,
    fast: bool,
) -> P2pResult<Vec<SavedLedger>> {
    // A typo is told apart before the request and the slow key stretching.
    let mut opener = recovery::Opener::new(recovery_key, fast)?;
    let mut failure = recovery::missing();
    let mut opened = Vec::new();
    for (ledger, blob) in client.key_backups()? {
        match opener.open(&ledger, &blob) {
            Ok(saved) => opened.push(saved),
            // One damaged copy, or one under an earlier key, hides no other.
            Err(error) => failure = error,
        }
    }
    if opened.is_empty() {
        return Err(failure);
    }
    Ok(opened)
}

/// Under which recovery key each ledger of the account is saved: its number and
/// [`recovery::key_id`]. Says what changed on other devices without the key.
pub fn recovery_key_ids(client: &RelayClient) -> P2pResult<Vec<(String, String)>> {
    Ok(client
        .key_backups()?
        .into_iter()
        .map(|(ledger, blob)| (ledger, recovery::key_id(&blob).unwrap_or_default()))
        .collect())
}

/// The key opens nothing any more, of any ledger.
pub fn delete_recovery_key(client: &RelayClient) -> P2pResult<()> {
    for (ledger, _) in client.key_backups()? {
        client.delete_key_backup(&ledger)?;
    }
    Ok(())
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
    let pending = lock(google_slot()).take().ok_or_else(google::given_up)?;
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
    let service = lock(slot())
        .clone()
        .ok_or_else(|| ErrorCode::CloudStopped.because("cloud sync is not running"))?;
    f(&service)
}

/// Starts (or restarts) cloud sync next to the running local-network sync.
/// `resume`: a person has just turned it on for this ledger.
pub fn start(server: &str, device_token: &str, resume: bool) -> P2pResult<RelayStatus> {
    let link = crate::p2p::host_link()?;
    stop();
    let service = if resume {
        RelayService::resume(link, server, device_token)?
    } else {
        RelayService::start(link, server, device_token)?
    };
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

/// The account of this device, whether or not the open ledger uses the cloud.
pub fn account(server: &str, device_token: &str) -> P2pResult<Account> {
    if status().is_some() {
        with_service(RelayService::account)
    } else {
        RelayClient::signed_in(server, device_token)?.account()
    }
}

/// Signs this device out, whether or not the open ledger uses the cloud.
pub fn sign_out(server: &str, device_token: &str) -> P2pResult<()> {
    match lock(slot()).take() {
        Some(service) => service.sign_out(),
        None => RelayClient::signed_in(server, device_token)?.sign_out(),
    }
}

/// Signs another device of the account out while the open ledger, where it was
/// revoked, does not use the cloud. One that is not in the account is fine.
pub fn sign_out_device(server: &str, device_token: &str, device_id: &str) -> P2pResult<()> {
    match RelayClient::signed_in(server, device_token)?.revoke_device(device_id) {
        Err(error) if error.code != ErrorCode::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The open ledger does not use the cloud: what another device of the account
/// has does not matter for its group.
pub fn unused() -> P2pResult<()> {
    let link = crate::p2p::host_link()?;
    let engine = SyncEngine::attach(link.db_path())?;
    link.with_db_lock(|| group::note_account(&engine, false))
}

pub fn erase_ledger() -> P2pResult<()> {
    with_service(RelayService::erase_ledger)?;
    stop();
    Ok(())
}

pub fn delete_account(server: &str, device_token: &str) -> P2pResult<()> {
    match lock(slot()).take() {
        Some(service) => service.delete_account(),
        None => RelayClient::signed_in(server, device_token)?.delete_account(),
    }
}

pub fn sync_now() -> P2pResult<RelayExchange> {
    with_service(RelayService::sync_now)
}

/// Does not wait for the exchange: without a network it takes long to fail.
pub fn wake() {
    let service = lock(slot()).clone();
    if let Some(service) = service {
        let _ = thread::Builder::new()
            .name("ledgera-relay-wake".into())
            .spawn(move || service.wake());
    }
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

pub fn recovery_state() -> P2pResult<RecoveryState> {
    with_service(RelayService::recovery_state)
}

pub fn restore(saved: &SavedLedger, replace: bool) -> P2pResult<RelayJoin> {
    with_service(|service| service.restore(saved, replace))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_of_two_devices_in_one_second_differ() {
        let key = [7; 32];
        let requests: BTreeSet<String> = (0..20)
            .map(|_| resync_mark(&key).unwrap().signatures)
            .collect();
        assert_eq!(requests.len(), 20);
    }

    #[test]
    fn pairing_salt_differs_between_accounts() {
        assert_ne!(pairing_salt("a"), pairing_salt("b"));
        assert_eq!(pairing_salt("a").len(), 16);
    }
}
