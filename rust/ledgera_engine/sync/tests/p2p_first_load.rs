//! The first load of a ledger into an empty device: all of it or nothing, with
//! a percent that counts changes.

use ledgera_engine_storage::initialize_database;
use ledgera_engine_sync::p2p::ask::Want;
use ledgera_engine_sync::p2p::crypto::{GroupKeys, b64d};
use ledgera_engine_sync::p2p::transport::{self, PeerClient, PushAnswer, PushPage};
use ledgera_engine_sync::ErrorCode;
use ledgera_engine_sync::p2p::{Reach, http, tls};
use ledgera_engine_sync::p2p::{AskProgress, P2pConfig, P2pService, SyncEngine};
use rusqlite::Connection;
use serde_json::json;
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
    /// Bytes both ways.
    carried: Arc<AtomicUsize>,
}

fn line(port: u16) -> Line {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let left = Arc::new(AtomicUsize::new(usize::MAX));
    let allowance = Arc::clone(&left);
    let carried = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&carried);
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
                let counted = Arc::clone(&counted);
                thread::spawn(move || {
                    let mut buffer = [0; 16 * 1024];
                    while let Ok(read) = from.read(&mut buffer) {
                        counted.fetch_add(read, Ordering::SeqCst);
                        if read == 0 || to.write_all(&buffer[..read]).is_err() {
                            break;
                        }
                    }
                    let _ = to.shutdown(Shutdown::Write);
                });
            }
        }
    });
    Line { address, left, carried }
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

/// Given, a ledger took ten times the bytes of one that is taken: minutes
/// over the access point of a phone.
#[test]
fn a_ledger_takes_as_few_bytes_given_as_taken() {
    let carried = |name: &str, want: Want| {
        let (full, empty) = (full_ledger(&format!("{name}-a")), ledger(&format!("{name}-b")));
        let (laptop, phone) = (service(&full, "Laptop"), service(&empty, "Phone"));
        let (asking, asked) = match want {
            Want::Give => (&laptop, &phone),
            _ => (&phone, &laptop),
        };
        let line = line(asked.port());
        allowed(asking, asked, &line.address, want);
        asking.ask_finish().unwrap();
        assert_eq!(count(&empty, "tags"), TAGS);
        line.carried.load(Ordering::SeqCst)
    };
    let (taken, given) = (carried("taken", Want::Take), carried("given", Want::Give));
    assert!(given < taken * 2, "{given} given, {taken} taken");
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
        packed: None,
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

fn texts(path: &str, sql: &str) -> Vec<String> {
    let conn = Connection::open(path).unwrap();
    let mut rows = conn.prepare(sql).unwrap();
    rows.query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// Everything a device knows of itself and its group.
fn whole(path: &str) -> Vec<String> {
    let mut all = Vec::new();
    for (table, key) in [
        ("tags", "uuid || name || updated_at"),
        ("records", "uuid || category || updated_at"),
        ("wallets", "uuid || name || updated_at"),
        // Without the numbers of the journal: they only grow.
        ("sync_entities", "uuid || hlc || deleted"),
        ("sync_peers", "device_id || cursor || cert"),
        (
            "(SELECT * FROM sync_state WHERE key NOT IN
                ('lseq', 'relay_turn', 'relay_push_lseq', 'relay_push_packed'))",
            "key || '=' || value",
        ),
        ("schema_meta", "key || '=' || value"),
    ] {
        all.push(table.to_owned());
        all.extend(texts(path, &format!("SELECT {key} FROM {table} ORDER BY 1")));
    }
    all
}

/// Presses "Cancel" as soon as `at` percent is on the screen.
fn stopped_at<T: Send>(service: &P2pService, at: u8, work: impl FnOnce() -> T + Send) -> T {
    thread::scope(|scope| {
        let running = scope.spawn(work);
        while service.loading().flatten().is_none_or(|percent| percent < at) {
            assert!(!running.is_finished(), "over before {at} %");
            thread::sleep(Duration::from_micros(200));
        }
        service.cancel_load();
        running.join().unwrap()
    })
}

#[test]
fn a_stopped_replacement_gives_the_old_ledger_back() {
    for at in [1, 60] {
        let (mine, theirs) = (
            ledger(&format!("stop-a{at}")),
            full_ledger(&format!("stop-b{at}")),
        );
        Connection::open(&mine)
            .unwrap()
            .execute_batch(
                "INSERT INTO tags (name, color) VALUES ('mine', '#112233');
                 INSERT INTO records (type, date, wallet_id, amount_original, currency,
                     rate_at_operation, amount_base, category)
                 VALUES ('income', '2026-12-01', 1, 10, 'KZT', 1, 10, 'Mine');",
            )
            .unwrap();
        let (phone, laptop) = (service(&mine, "Phone"), service(&theirs, "Laptop"));
        // In a group of its own before.
        let key = phone.open_pairing().unwrap().group_key;
        phone.close_pairing();
        let before = whole(&mine);
        let address = format!("127.0.0.1:{}", laptop.port());
        let code = laptop.open_pairing().unwrap().code;

        let error = stopped_at(&phone, at, || phone.join_replacing(&address, &code)).unwrap_err();
        assert_eq!(error.code, ErrorCode::LoadCancelled);
        assert_eq!(whole(&mine), before);
        assert_eq!(phone.group_key(), Some(key));
        assert_eq!(phone.loading(), None);
        assert_eq!(phone.status().last_error, None);
        assert!(!std::path::Path::new(&format!("{mine}.before-join")).exists());
        // The other device does not list one that never came.
        assert_eq!(laptop.peers().unwrap(), []);
        assert_eq!(laptop.status().last_error, None);

        // The next try is not stopped by the old press.
        let code = laptop.open_pairing().unwrap().code;
        let joined = phone.join_replacing(&address, &code).unwrap();
        assert!(!joined.unfinished);
        assert_eq!(count(&mine, "tags"), TAGS);
        assert_eq!(laptop.peers().unwrap().len(), 1);

        // It is in this group already: a stop takes back only the second try.
        let code = laptop.open_pairing().unwrap().code;
        Connection::open(&mine).unwrap().execute("UPDATE sync_peers SET cursor = 0", []).unwrap();
        let again = stopped_at(&phone, at, || phone.join_replacing(&address, &code)).unwrap_err();
        assert_eq!(again.code, ErrorCode::LoadCancelled);
        assert_eq!(laptop.peers().unwrap().len(), 1);
    }
}

/// The host heard the device in between and reads from it when it is stopped.
#[test]
fn a_host_that_reads_from_a_stopped_device_forgets_it_too() {
    let (mine, theirs) = (ledger("forget-a"), full_ledger("forget-b"));
    let (phone, laptop) = (service(&mine, "Phone"), service(&theirs, "Laptop"));
    phone.open_pairing().unwrap();
    phone.close_pairing();
    let address = format!("127.0.0.1:{}", laptop.port());
    let code = laptop.open_pairing().unwrap().code;
    let done = AtomicBool::new(false);
    let error = thread::scope(|scope| {
        let running = scope.spawn(|| phone.join_replacing(&address, &code));
        while phone.loading().flatten().is_none_or(|percent| percent < 1) {
            assert!(!running.is_finished());
            thread::sleep(Duration::from_micros(200));
        }
        scope.spawn(|| {
            while !done.load(Ordering::SeqCst) {
                laptop.hear(phone.announcement(), "127.0.0.1");
                thread::sleep(Duration::from_millis(3));
            }
        });
        thread::sleep(Duration::from_millis(30));
        phone.cancel_load();
        let result = running.join().unwrap();
        thread::sleep(Duration::from_millis(300));
        done.store(true, Ordering::SeqCst);
        result
    })
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::LoadCancelled);
    while laptop.status().syncing {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(laptop.background_exchanges() > 0);
    assert_eq!(laptop.peers().unwrap(), []);
    assert_eq!(laptop.status().last_error, None);
}

#[test]
fn a_stop_leaves_an_empty_device_in_no_group() {
    let (mine, theirs) = (ledger("stop-empty-a"), full_ledger("stop-empty-b"));
    let (phone, laptop) = (service(&mine, "Phone"), service(&theirs, "Laptop"));
    let address = format!("127.0.0.1:{}", laptop.port());
    allowed(&phone, &laptop, &address, Want::Take);
    let error = stopped_at(&phone, 1, || phone.ask_finish()).unwrap_err();
    assert_eq!(error.code, ErrorCode::LoadCancelled);
    assert_eq!(phone.group_key(), None);
    assert_eq!(count(&mine, "tags"), 0);
    assert_eq!(count(&mine, "sync_peers"), 0);
    allowed(&phone, &laptop, &address, Want::Take);
    assert!(!phone.ask_finish().unwrap().unfinished);
    assert_eq!(count(&mine, "tags"), TAGS);
}

#[test]
fn an_entry_made_during_the_load_survives_a_stop() {
    let (mine, theirs) = (ledger("stop-edit-a"), full_ledger("stop-edit-b"));
    let (phone, laptop) = (service(&mine, "Phone"), service(&theirs, "Laptop"));
    let address = format!("127.0.0.1:{}", laptop.port());
    let code = laptop.open_pairing().unwrap().code;
    let joined = thread::scope(|scope| {
        let running = scope.spawn(|| phone.join(&address, &code));
        while phone.loading().is_none() {
            thread::sleep(Duration::from_micros(200));
        }
        Connection::open(&mine)
            .unwrap()
            .execute("INSERT INTO tags (name, color) VALUES ('typed', '#112233')", [])
            .unwrap();
        phone.cancel_load();
        running.join().unwrap()
    })
    .unwrap();
    assert!(joined.unfinished);
    assert_eq!(texts(&mine, "SELECT name FROM tags"), ["typed"]);
    let peer = phone.sync_peer(&joined.peer_device_id).unwrap();
    assert_eq!(peer.error, None);
    assert_eq!(count(&mine, "tags"), TAGS + 1);
}

/// A commit waits for the disk several times, and there are many pages.
#[test]
fn serving_a_page_of_a_long_feed_writes_nothing() {
    let theirs = full_ledger("still-b");
    let laptop = service(&theirs, "Laptop");
    let mine = ledger("still-a");
    let phone = service(&mine, "Phone");
    let address = format!("127.0.0.1:{}", laptop.port());
    allowed(&phone, &laptop, &address, Want::Take);
    let joined = phone.ask_finish().unwrap();
    let keys = GroupKeys::from_group_key(&b64d(&joined.group_key).unwrap()).unwrap();
    let engine = SyncEngine::open(&mine).unwrap();
    let client = PeerClient::new(&address, engine.device_id(), Some(keys));
    let watch = Connection::open(&theirs).unwrap();
    let version = || -> i64 {
        watch
            .query_row("PRAGMA data_version", [], |row| row.get(0))
            .unwrap()
    };
    let before = version();
    assert!(client.changes(1, 100).unwrap().has_more);
    assert_eq!(version(), before);
}

#[test]
fn a_ledger_just_taken_is_not_sent_back_whoever_made_the_entries() {
    let (mine, theirs) = (ledger("echo-a"), full_ledger("echo-b"));
    // They came to the laptop from a device that is not here.
    drop(SyncEngine::open(&theirs).unwrap());
    Connection::open(&theirs)
        .unwrap()
        .execute_batch(
            "UPDATE sync_state SET value = '0' WHERE key = 'capture_changes';
             UPDATE tags SET updated_at = substr(updated_at, 1, length(updated_at) - 36)
                 || '11111111-2222-4333-8444-555555555555';
             UPDATE sync_state SET value = '1' WHERE key = 'capture_changes';",
        )
        .unwrap();
    // The phone has an entry of its own: that one does go to the laptop.
    Connection::open(&mine)
        .unwrap()
        .execute("INSERT INTO tags (name, color) VALUES ('mine', '#112233')", [])
        .unwrap();
    let (phone, laptop) = (service(&mine, "Phone"), service(&theirs, "Laptop"));
    let address = format!("127.0.0.1:{}", laptop.port());
    let code = laptop.open_pairing().unwrap().code;
    let joined = phone.join(&address, &code).unwrap();
    assert!(joined.received >= TAGS as u64);
    assert_eq!(count(&mine, "tags"), TAGS + 1);
    assert_eq!(count(&theirs, "tags"), TAGS + 1);
    let laptop_row = &phone.peers().unwrap()[0];
    assert!(laptop_row.last_sent < 10, "{} sent back", laptop_row.last_sent);
    assert_eq!(laptop_row.pending, Some(0));
}

/// The host's announcement comes while the group is being entered. It used to
/// begin the load in the background, and "Cancel" stopped only the other one.
#[test]
fn a_stop_works_when_the_host_is_heard_meanwhile() {
    let (mine, theirs) = (ledger("heard-a"), full_ledger("heard-b"));
    Connection::open(&mine)
        .unwrap()
        .execute("INSERT INTO tags (name, color) VALUES ('mine', '#112233')", [])
        .unwrap();
    let discovery_port = 40000 + (std::process::id() % 20000) as u16;
    let start = |path: &str, name: &str| {
        P2pService::start(P2pConfig {
            port: 0,
            discovery_port,
            fast_pairing_kdf: true,
            ..P2pConfig::new(path, name)
        })
        .unwrap()
    };
    let (laptop, phone) = (start(&theirs, "Laptop"), start(&mine, "Phone"));
    // In a group already, so its announcements are those of the group.
    laptop.open_pairing().unwrap();
    for _ in 0..50 {
        if !phone.nearby().is_empty() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    if phone.nearby().is_empty() {
        eprintln!("no multicast loopback on this machine; skipping");
        return;
    }
    let address = format!("127.0.0.1:{}", laptop.port());
    allowed(&phone, &laptop, &address, Want::Take);
    let done = AtomicBool::new(false);
    let result = thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::SeqCst) {
                laptop.look_around();
                thread::sleep(Duration::from_millis(3));
            }
        });
        let result = stopped_at(&phone, 1, || phone.ask_finish());
        done.store(true, Ordering::SeqCst);
        result
    });
    assert_eq!(result.unwrap_err().code, ErrorCode::LoadCancelled);
    thread::sleep(Duration::from_millis(500));
    assert_eq!(texts(&mine, "SELECT name FROM tags"), ["mine"]);
    assert_eq!(phone.group_key(), None);
}

/// While a device enters a group its host may already read from it. A "Cancel"
/// brings the journal back to what it was, and the host's place in it must not
/// hide what this device gives when it comes again.
#[test]
fn entries_arrive_after_a_stopped_load_the_host_read_from() {
    // On a busy machine the load may be over before it is stopped.
    assert!((0..5).any(entries_arrive_after_a_stop), "no load was stopped");
}

/// `false`: the load was over too soon.
fn entries_arrive_after_a_stop(attempt: usize) -> bool {
    let (mine, theirs) = (
        ledger(&format!("again-a{attempt}")),
        full_ledger(&format!("again-b{attempt}")),
    );
    let add = |name: &str| {
        Connection::open(&mine)
            .unwrap()
            .execute(
                "INSERT INTO records (type, date, wallet_id, amount_original, currency,
                     rate_at_operation, amount_base, category)
                 VALUES ('income', '2026-12-01', 2, 10, 'KZT', 1, 10, ?1)",
                [name],
            )
            .unwrap();
    };
    // Not in the main wallet: joining a group gives its entries new stamps.
    Connection::open(&mine)
        .unwrap()
        .execute(
            "INSERT INTO wallets (id, name, currency, system) VALUES (2, 'Card', 'KZT', 0)",
            [],
        )
        .unwrap();
    add("before 1");
    add("before 2");
    let (phone, laptop) = (service(&mine, "Phone"), service(&theirs, "Laptop"));
    // In a group of its own before, so these entries are in the journal.
    phone.open_pairing().unwrap();
    phone.close_pairing();
    SyncEngine::attach(&mine).unwrap().ingest().unwrap();
    let address = format!("127.0.0.1:{}", laptop.port());
    let own = format!("127.0.0.1:{}", phone.port());
    let code = laptop.open_pairing().unwrap().code;
    let joined = thread::scope(|scope| {
        let running = scope.spawn(|| phone.join_replacing(&address, &code));
        while phone.loading().flatten().is_none_or(|percent| percent < 1) {
            assert!(!running.is_finished());
            thread::sleep(Duration::from_micros(200));
        }
        scope.spawn(|| laptop.sync_with(phone.device_id(), &own));
        let watch = Connection::open(&theirs).unwrap();
        while !running.is_finished()
            && watch
                .query_row(
                    "SELECT cursor FROM sync_peers WHERE device_id = ?1",
                    [phone.device_id()],
                    |row| row.get::<_, i64>(0),
                )
                .is_ok_and(|cursor| cursor == 0)
        {
            thread::sleep(Duration::from_micros(200));
        }
        phone.cancel_load();
        running.join().unwrap()
    });
    let Err(error) = joined else {
        return false;
    };
    assert_eq!(error.code, ErrorCode::LoadCancelled);

    add("after");
    let code = laptop.open_pairing().unwrap().code;
    phone.join(&address, &code).unwrap();
    assert_eq!(
        texts(&theirs, "SELECT category FROM records WHERE category <> 'Food' ORDER BY category"),
        ["after", "before 1", "before 2"]
    );
    true
}

fn posted(address: &str, target: &str, body: &serde_json::Value) -> (u16, serde_json::Value) {
    let response = http::send_tls(
        address,
        "POST",
        target,
        &[],
        body.to_string().as_bytes(),
        Duration::from_secs(5),
        &tls::Dial::new(None),
    )
    .unwrap();
    (response.status, serde_json::from_slice(&response.body).unwrap())
}

/// It would load half of the ledger, find what it cannot read and say that
/// the connection broke.
#[test]
fn an_old_build_is_refused_before_the_load_of_a_ledger_it_cannot_read() {
    let (mine, theirs) = (ledger("format-a"), full_ledger("format-b"));
    let laptop = service(&theirs, "Laptop");
    let address = format!("127.0.0.1:{}", laptop.port());
    let code = laptop.open_pairing().unwrap().code;
    let pair = json!({"device_id": "old", "name": "Old", "proof": "x", "cert": "y", "ledgers": true});
    let side = json!({"device_id": "old", "name": "Old", "entries": false,
        "base_currency": null, "group": null, "key": null});
    let ask = |want: &str| json!({"from": side, "want": want, "cert": "y", "commit": "c"});

    // Nothing in the ledger that it does not know: only the proof is wrong.
    assert_eq!(posted(&address, "/v1/pair", &pair).0, 403);
    assert_eq!(posted(&address, "/v1/ask", &ask("take")).0, 200);

    Connection::open(&theirs)
        .unwrap()
        .execute_batch(
            "INSERT INTO goals (title, target_amount_minor, currency, created_at)
                 VALUES ('Car', 1000, 'KZT', '2026-12-01');
             INSERT INTO goal_sources (goal_id, wallet_id) SELECT id, 1 FROM goals;",
        )
        .unwrap();
    // More often than a code may be guessed: a refusal spends no attempt.
    for _ in 0..8 {
        let (status, answer) = posted(&address, "/v1/pair", &pair);
        assert_eq!((status, &answer["code"], &answer["needs"]), (409, &json!("insecure"), &json!(2)));
    }
    for want in ["take", "merge"] {
        let (status, answer) = posted(&address, "/v1/ask", &ask(want));
        assert_eq!((status, &answer["code"]), (409, &json!("insecure")));
    }
    assert!(laptop.asked().unwrap().is_none());
    assert!(laptop.peers().unwrap().is_empty());
    // Its own ledger it may still give.
    assert_eq!(posted(&address, "/v1/ask", &ask("give")).0, 200);

    let phone = service(&mine, "Phone");
    assert!(!phone.join(&address, &code).unwrap().unfinished);
    assert_eq!((count(&mine, "tags"), count(&mine, "goal_sources")), (TAGS, 1));
}

/// An exchange of minutes said "Syncing…" next to "Offline", and nothing of
/// how far it was.
#[test]
fn a_long_exchange_shows_its_device_online_and_what_is_left() {
    let (mine, theirs) = (ledger("long-a"), full_ledger("long-b"));
    let laptop = service(&theirs, "Laptop");
    let address = format!("127.0.0.1:{}", laptop.port());
    let phone = service(&mine, "Phone");
    let key = phone.join(&address, &laptop.open_pairing().unwrap().code).unwrap().group_key;
    phone.stop();
    drop(phone);
    Connection::open(&theirs).unwrap().execute_batch("UPDATE tags SET color = '#445566'").unwrap();

    // Started again, it has not heard of the other device yet.
    let phone = P2pService::start(P2pConfig {
        port: 0,
        discovery: false,
        group_key: Some(key),
        auto_sync: false,
        ..P2pConfig::new(&mine, "Phone")
    })
    .unwrap();
    assert_eq!(phone.peers().unwrap()[0].reach, Reach::Offline);
    let (left, reach) = thread::scope(|scope| {
        let work = scope.spawn(|| phone.sync_with(laptop.device_id(), &address).unwrap());
        let mut seen = (0, Reach::Offline);
        while !work.is_finished() {
            let left = phone.status().syncing_left;
            if left > seen.0 {
                seen = (left, phone.peers().unwrap()[0].reach);
            }
            thread::sleep(Duration::from_millis(1));
        }
        seen
    });
    assert!((1..TAGS as u64).contains(&left), "{left}");
    assert_eq!(reach, Reach::Direct);
    assert_eq!(phone.status().syncing_left, 0);
}
