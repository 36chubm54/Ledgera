//! The first load of a ledger into an empty device: all of it or nothing, with
//! a percent that counts changes.

use ledgera_engine_storage::initialize_database;
use ledgera_engine_sync::p2p::ask::Want;
use ledgera_engine_sync::p2p::crypto::{GroupKeys, b64d};
use ledgera_engine_sync::p2p::transport::{self, PeerClient, PushAnswer, PushPage};
use ledgera_engine_sync::p2p::{AskProgress, P2pConfig, P2pService, SyncEngine};
use rusqlite::Connection;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

/// More than two pages.
const TAGS: i64 = 1_200;

fn ledger(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("ledgera-load-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ledger.db").to_string_lossy().into_owned();
    initialize_database(&path).unwrap();
    path
}

fn full_ledger(name: &str) -> String {
    let path = ledger(name);
    Connection::open(&path)
        .unwrap()
        .execute_batch(&format!(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {TAGS})
             INSERT INTO tags (name, color) SELECT 'tag ' || i, '#112233' FROM n;
             INSERT INTO records (type, date, wallet_id, amount_original, currency,
                 rate_at_operation, amount_base, category)
             VALUES ('income', '2026-12-01', 1, 10, 'KZT', 1, 10, 'Food');"
        ))
        .unwrap();
    path
}

fn count(path: &str, table: &str) -> i64 {
    Connection::open(path)
        .unwrap()
        .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0))
        .unwrap()
}

fn service(path: &str, name: &str) -> P2pService {
    P2pService::start(P2pConfig {
        port: 0,
        discovery: false,
        fast_pairing_kdf: true,
        auto_exchange_interval_ms: 0,
        push_delay_ms: 0,
        ..P2pConfig::new(path, name)
    })
    .unwrap()
}

fn allowed(asking: &P2pService, asked: &P2pService, address: &str, want: Want) {
    asking.ask_look(address).unwrap();
    asking.ask_start(want).unwrap();
    let question = asked.asked().unwrap().unwrap();
    asked.answer_asked(&question.id, true).unwrap();
    assert_eq!(asking.ask_progress().unwrap(), AskProgress::Allowed);
}

/// Passes connections on until told to let through only so many more.
struct Line {
    address: String,
    left: Arc<AtomicUsize>,
}

fn line(port: u16) -> Line {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let left = Arc::new(AtomicUsize::new(usize::MAX));
    let allowance = Arc::clone(&left);
    thread::spawn(move || {
        for near in listener.incoming().flatten() {
            let through = allowance
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| left.checked_sub(1))
                .is_ok();
            if !through {
                continue;
            }
            let far = TcpStream::connect(("127.0.0.1", port)).unwrap();
            for (mut from, mut to) in [
                (near.try_clone().unwrap(), far.try_clone().unwrap()),
                (far, near),
            ] {
                thread::spawn(move || {
                    let mut buffer = [0; 16 * 1024];
                    while let Ok(read) = from.read(&mut buffer) {
                        if read == 0 || to.write_all(&buffer[..read]).is_err() {
                            break;
                        }
                    }
                    let _ = to.shutdown(Shutdown::Write);
                });
            }
        }
    });
    Line { address, left }
}

/// What the screen of a device shows while `work` runs.
fn watched<T>(service: &P2pService, work: impl FnOnce() -> T) -> (T, Vec<u8>) {
    let done = AtomicBool::new(false);
    thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            let mut seen = Vec::new();
            while !done.load(Ordering::SeqCst) {
                if let Some(Some(percent)) = service.loading()
                    && seen.last() != Some(&percent)
                {
                    seen.push(percent);
                }
                thread::sleep(Duration::from_millis(1));
            }
            seen
        });
        let result = work();
        done.store(true, Ordering::SeqCst);
        (result, watcher.join().unwrap())
    })
}

fn assert_real_progress(seen: &[u8]) {
    assert!(seen.is_sorted(), "{seen:?}");
    assert!(
        seen.iter().any(|percent| (1..100).contains(percent)),
        "{seen:?}"
    );
}

#[test]
fn taking_a_ledger_shows_how_far_it_is() {
    let (mine, theirs) = (ledger("take-a"), full_ledger("take-b"));
    let (phone, laptop) = (service(&mine, "Phone"), service(&theirs, "Laptop"));
    let address = format!("127.0.0.1:{}", laptop.port());
    allowed(&phone, &laptop, &address, Want::Take);
    assert_eq!(phone.loading(), None);
    let (joined, seen) = watched(&phone, || phone.ask_finish().unwrap());
    assert!(joined.received > 1_200);
    assert_real_progress(&seen);
    assert_eq!(phone.loading(), None);
    assert_eq!(count(&mine, "tags"), TAGS);
    // Nothing of it went back, and the next exchange has nothing to do.
    assert_eq!(laptop.status().changes_received, 0);
    assert_eq!(phone.peers().unwrap()[0].pending, Some(0));
    assert_eq!(laptop.peers().unwrap()[0].pending, Some(0));
}

#[test]
fn a_line_cut_in_the_middle_leaves_nothing_behind() {
    let (mine, theirs) = (ledger("cut-a"), full_ledger("cut-b"));
    let (phone, laptop) = (service(&mine, "Phone"), service(&theirs, "Laptop"));
    let line = line(laptop.port());
    allowed(&phone, &laptop, &line.address, Want::Take);
    // Two of the three pages.
    line.left.store(2, Ordering::SeqCst);
    let (joined, key) = thread::scope(|scope| {
        let work = scope.spawn(|| phone.ask_finish().unwrap());
        while phone.loading().is_none() && !work.is_finished() {
            thread::sleep(Duration::from_millis(1));
        }
        // In the group already: an app closed now must not lose the key.
        let key = phone.group_key();
        (work.join().unwrap(), key)
    });
    assert_eq!(key.as_ref(), Some(&joined.group_key));
    assert_eq!((joined.received, joined.unfinished), (0, true));
    assert!(phone.status().paired);
    assert!(phone.status().last_error.is_some());
    assert_eq!(phone.loading(), None);
    assert_eq!((count(&mine, "tags"), count(&mine, "records")), (0, 0));
    line.left.store(usize::MAX, Ordering::SeqCst);
    phone.sync_all().unwrap();
    assert_eq!((count(&mine, "tags"), count(&mine, "records")), (TAGS, 1));
}

#[test]
fn a_given_ledger_is_followed_on_both_screens() {
    let (mine, theirs) = (full_ledger("give-a"), ledger("give-b"));
    let (laptop, phone) = (service(&mine, "Laptop"), service(&theirs, "Phone"));
    let address = format!("127.0.0.1:{}", phone.port());
    allowed(&laptop, &phone, &address, Want::Give);
    let ((_, here), there) = watched(&phone, || {
        watched(&laptop, || laptop.ask_finish().unwrap())
    });
    assert_real_progress(&here);
    assert_real_progress(&there);
    assert_eq!((laptop.loading(), phone.loading()), (None, None));
    assert_eq!((count(&theirs, "tags"), count(&theirs, "records")), (TAGS, 1));
}

#[test]
fn a_ledger_pushed_in_part_waits_for_the_rest() {
    let (mine, theirs) = (full_ledger("part-a"), ledger("part-b"));
    let sender = service(&mine, "Laptop");
    let receiver = service(&theirs, "Phone");
    let key = receiver.open_pairing().unwrap().group_key;
    let keys = GroupKeys::from_group_key(&b64d(&key).unwrap()).unwrap();
    let client = PeerClient::new(
        &format!("127.0.0.1:{}", receiver.port()),
        sender.device_id(),
        Some(keys.clone()),
    );
    let engine = SyncEngine::attach(&mine).unwrap();
    engine.ingest().unwrap();
    let (changes, _) = engine.changes_since(0, 200, None).unwrap();
    let mut page = PushPage {
        since: 0,
        next: changes.last().unwrap().lseq,
        changes: changes
            .iter()
            .map(|change| transport::encrypt_change(&keys, change).unwrap())
            .collect(),
        base_currency: None,
        left: Some(1_000),
    };
    let accepted = PushAnswer::Accepted { cursor: page.next };
    assert_eq!(client.push(&page).unwrap(), accepted);
    assert_eq!(count(&theirs, "tags"), 0);
    // The sender starts over after a break: the feed was not taken.
    assert_eq!(client.push_cursor().unwrap(), Some(0));
    assert!(transport::push(&engine, &client, &keys).unwrap().unwrap() > 1_200);
    assert_eq!(count(&theirs, "tags"), TAGS);

    // An older build does not say how much is left: its pages are applied as
    // they come.
    let old = ledger("part-old");
    let receiver = service(&old, "Phone");
    let key = receiver.open_pairing().unwrap().group_key;
    let keys = GroupKeys::from_group_key(&b64d(&key).unwrap()).unwrap();
    let client = PeerClient::new(
        &format!("127.0.0.1:{}", receiver.port()),
        sender.device_id(),
        Some(keys.clone()),
    );
    page.left = None;
    page.changes = changes
        .iter()
        .map(|change| transport::encrypt_change(&keys, change).unwrap())
        .collect();
    assert_eq!(client.push(&page).unwrap(), accepted);
    assert!(count(&old, "tags") > 100);
}
