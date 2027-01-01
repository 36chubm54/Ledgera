//! Pairing by one tap between two services on 127.0.0.1.

use ledgera_engine_storage::{
    StandaloneRecordCreatePayload, create_standalone_record, initialize_database,
};
use ledgera_engine_sync::ErrorCode;
use ledgera_engine_sync::p2p::ask::Want;
use ledgera_engine_sync::p2p::{AskProgress, JoinResult, P2pConfig, P2pService};
use rusqlite::Connection;

fn ledger(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("ledgera-ask-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ledger.db").to_string_lossy().into_owned();
    initialize_database(&path).unwrap();
    path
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

fn address(service: &P2pService) -> String {
    format!("127.0.0.1:{}", service.port())
}

fn add_record(path: &str, category: &str) {
    create_standalone_record(
        path,
        &StandaloneRecordCreatePayload {
            record_type: "income".to_owned(),
            date: "2026-12-01".to_owned(),
            wallet_id: 1,
            amount_original: "1000".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "1000".to_owned(),
            category: category.to_owned(),
            note: String::new(),
            tags: Vec::new(),
        },
    )
    .unwrap();
}

fn sql(path: &str, sql: &str) {
    Connection::open(path).unwrap().execute_batch(sql).unwrap();
}

fn texts(path: &str, sql: &str) -> Vec<String> {
    let conn = Connection::open(path).unwrap();
    let mut stmt = conn.prepare(sql).unwrap();
    stmt.query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn categories(path: &str) -> Vec<String> {
    texts(path, "SELECT category FROM records ORDER BY category")
}

/// "Wallet: starting balance, categories of its records".
fn wallets(path: &str) -> Vec<String> {
    texts(
        path,
        "SELECT w.name || ': ' || CAST(w.initial_balance AS INTEGER) || ' ' || COALESCE(
            (SELECT group_concat(category) FROM
                (SELECT category FROM records r WHERE r.wallet_id = w.id ORDER BY category)), '-')
         FROM wallets w ORDER BY w.name",
    )
}

/// The person taps on `other`, and allows it there with the same number seen.
fn connect(own: &P2pService, other: &P2pService, want: Want) -> JoinResult {
    own.ask_look(&address(other)).unwrap();
    let started = own.ask_start(want).unwrap();
    let asked = other.asked().unwrap().unwrap();
    assert_eq!(asked.number, started.number);
    assert_eq!(asked.want, want);
    assert!(matches!(
        own.ask_progress().unwrap(),
        AskProgress::Waiting { .. }
    ));
    let key = other.answer_asked(&asked.id, true).unwrap();
    assert_eq!(own.ask_progress().unwrap(), AskProgress::Allowed);
    let joined = own.ask_finish().unwrap();
    if want == Want::Give {
        assert_eq!(key, None);
        let given = other.take_given().unwrap().unwrap();
        assert_eq!(given.group_key, joined.group_key);
        assert!(other.take_given().unwrap().is_none());
    } else {
        assert_eq!(key.as_deref(), Some(joined.group_key.as_str()));
    }
    assert!(own.status().paired && other.status().paired);
    assert_eq!(own.status().last_error, None);
    joined
}

#[test]
fn an_empty_device_takes_the_ledger_whoever_taps() {
    for tap_on_full in [true, false] {
        let (full, empty) = (
            ledger(&format!("full-{tap_on_full}")),
            ledger(&format!("empty-{tap_on_full}")),
        );
        add_record(&full, "Food");
        let (a, b) = (service(&full, "Laptop"), service(&empty, "Phone"));
        let (own, other) = if tap_on_full { (&b, &a) } else { (&a, &b) };
        let look = own.ask_look(&address(other)).unwrap();
        let want = look.want.unwrap();
        assert_eq!(want, if tap_on_full { Want::Take } else { Want::Give });
        assert!(look.leaves.is_empty() && !look.key_only);
        connect(own, other, want);
        assert_eq!(categories(&empty), ["Food"]);
        // Both go on exchanging.
        add_record(&empty, "Taxi");
        assert!(b.sync_all().unwrap().iter().all(|r| r.error.is_none()));
        assert_eq!(categories(&full), ["Food", "Taxi"]);
    }
}

#[test]
fn giving_replaces_the_entries_over_there_after_a_backup() {
    let (mine, theirs) = (ledger("give-a"), ledger("give-b"));
    add_record(&mine, "Mine");
    add_record(&theirs, "Theirs");
    let (a, b) = (service(&mine, "Laptop"), service(&theirs, "Phone"));
    assert_eq!(a.ask_look(&address(&b)).unwrap().want, None);
    a.ask_start(Want::Give).unwrap();
    let asked = b.asked().unwrap().unwrap();
    assert!(asked.replaces);
    b.answer_asked(&asked.id, true).unwrap();
    a.ask_progress().unwrap();
    a.ask_finish().unwrap();
    let backup = b.take_given().unwrap().unwrap().backup.unwrap();
    assert!(std::path::Path::new(&backup).exists());
    assert_eq!(categories(&mine), ["Mine"]);
    assert_eq!(categories(&theirs), ["Mine"]);
}

#[test]
fn merging_keeps_both_main_wallets() {
    let (mine, theirs) = (ledger("merge-a"), ledger("merge-b"));
    add_record(&mine, "Mine");
    add_record(&theirs, "Theirs");
    sql(
        &mine,
        "UPDATE wallets SET initial_balance = 250, initial_balance_minor = 25000",
    );
    sql(
        &theirs,
        "UPDATE wallets SET initial_balance = 700, initial_balance_minor = 70000",
    );
    let (a, b) = (service(&mine, "Phone"), service(&theirs, "Laptop"));
    connect(&a, &b, Want::Merge);
    b.sync_all().unwrap();
    let expected = ["Main Wallet (Phone): 250 Mine", "Main Wallet: 700 Theirs"];
    let sorted = |path: &str| {
        let mut found = wallets(path);
        found.sort();
        found
    };
    assert_eq!(sorted(&mine), expected);
    assert_eq!(sorted(&theirs), expected);
}

#[test]
fn an_untouched_main_wallet_merges_silently() {
    let (mine, theirs) = (ledger("quiet-a"), ledger("quiet-b"));
    sql(
        &mine,
        "INSERT INTO wallets (name, currency) VALUES ('Cash', 'KZT')",
    );
    add_record(&theirs, "Theirs");
    let (a, b) = (service(&mine, "Phone"), service(&theirs, "Laptop"));
    connect(&a, &b, Want::Merge);
    assert_eq!(wallets(&mine), ["Cash: 0 -", "Main Wallet: 0 Theirs"]);
}

/// Who comes back to a group shares its rows already: nothing is set aside.
#[test]
fn coming_back_to_a_group_moves_no_operations() {
    let (mine, theirs) = (ledger("back-a"), ledger("back-b"));
    add_record(&theirs, "Theirs");
    let (a, b) = (service(&mine, "Phone"), service(&theirs, "Laptop"));
    connect(&a, &b, Want::Take);
    a.leave_group().unwrap();
    assert!(!a.status().paired);
    connect(&a, &b, Want::Merge);
    assert_eq!(wallets(&mine), ["Main Wallet: 0 Theirs"]);
    b.sync_all().unwrap();
    assert_eq!(wallets(&theirs), ["Main Wallet: 0 Theirs"]);
}

/// Two devices of one group move to another one: their common wallet stays one.
#[test]
fn devices_of_one_group_set_the_same_wallet_aside() {
    let paths = [ledger("two-a"), ledger("two-b"), ledger("two-c")];
    add_record(&paths[0], "Shared");
    add_record(&paths[2], "Other");
    sql(
        &paths[0],
        "UPDATE wallets SET initial_balance = 250, initial_balance_minor = 25000",
    );
    let a = service(&paths[0], "A");
    let b = service(&paths[1], "B");
    let c = service(&paths[2], "C");
    connect(&b, &a, Want::Take);
    let look = a.ask_look(&address(&c)).unwrap();
    assert_eq!(look.leaves, ["B"]);
    connect(&a, &c, Want::Merge);
    assert_eq!(
        a.peers().unwrap().iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
        ["C"]
    );
    connect(&b, &c, Want::Merge);
    a.sync_all().unwrap();
    b.sync_all().unwrap();
    a.sync_all().unwrap();
    for path in &paths {
        let found = texts(path, "SELECT name FROM wallets WHERE initial_balance = 250");
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(categories(path), ["Other", "Shared"]);
    }
}

#[test]
fn a_no_holds_until_the_person_looks_for_devices() {
    let (a, b) = (
        service(&ledger("no-a"), "Phone"),
        service(&ledger("no-b"), "Laptop"),
    );
    a.ask_look(&address(&b)).unwrap();
    a.ask_start(Want::Take).unwrap();
    let asked = b.asked().unwrap().unwrap();
    b.answer_asked(&asked.id, false).unwrap();
    assert!(b.asked().unwrap().is_none());
    assert_eq!(a.ask_progress().unwrap(), AskProgress::Declined);
    a.ask_look(&address(&b)).unwrap();
    let error = a.ask_start(Want::Take).unwrap_err();
    assert_eq!(error.code, ErrorCode::AskDeclined, "{error}");
    b.look_around();
    a.ask_start(Want::Take).unwrap();
    a.ask_cancel();
    assert!(b.asked().unwrap().is_none());
    assert!(!a.status().paired && !b.status().paired);
}

#[test]
fn ledgers_in_different_currencies_replace_but_do_not_merge() {
    let (mine, theirs) = (ledger("cur-a"), ledger("cur-b"));
    add_record(&mine, "Mine");
    add_record(&theirs, "Theirs");
    sql(
        &theirs,
        "UPDATE wallets SET currency = 'USD';
         INSERT INTO schema_meta (key, value) VALUES ('base_currency', 'USD')
         ON CONFLICT(key) DO UPDATE SET value = 'USD'",
    );
    let (a, b) = (service(&mine, "Phone"), service(&theirs, "Laptop"));
    assert!(!a.ask_look(&address(&b)).unwrap().can_merge);
    let error = a.ask_start(Want::Merge).unwrap_err();
    assert_eq!(error.code, ErrorCode::BaseCurrency, "{error}");
    let joined = connect(&a, &b, Want::Take);
    assert!(joined.backup.is_some());
    assert_eq!(a.status().base_currency.as_deref(), Some("USD"));
    assert_eq!(categories(&mine), ["Theirs"]);
}

/// The group moved to a new key while a device was away: one tap brings it
/// back with everything it has.
#[test]
fn a_device_left_behind_gets_only_the_key() {
    let paths = [ledger("left-a"), ledger("left-b"), ledger("left-c")];
    add_record(&paths[0], "Food");
    let a = service(&paths[0], "A");
    let b = service(&paths[1], "B");
    let c = service(&paths[2], "C");
    connect(&b, &a, Want::Take);
    connect(&c, &a, Want::Take);
    a.revoke_device(c.device_id()).unwrap();
    add_record(&paths[1], "Taxi");
    let look = b.ask_look(&address(&a)).unwrap();
    assert_eq!((look.want, look.key_only), (Some(Want::Take), true));
    let joined = connect(&b, &a, Want::Take);
    assert_eq!(joined.backup, None);
    assert_eq!(categories(&paths[0]), ["Food", "Taxi"]);
    assert_eq!(wallets(&paths[1]), ["Main Wallet: 0 Food,Taxi"]);
}

/// Entering the group fails after the old entries were cleared, as on a full disk.
#[test]
fn entries_stay_when_replacing_them_fails_half_way() {
    // A folder for each turn: Windows does not delete one whose files are open.
    for (want, name) in [(Want::Take, "half-way-take"), (Want::Give, "half-way-give")] {
        let (mine, theirs) = (ledger(&format!("{name}-a")), ledger(&format!("{name}-b")));
        add_record(&mine, "Mine");
        add_record(&theirs, "Theirs");
        let (a, b) = (service(&mine, "Laptop"), service(&theirs, "Phone"));
        sql(
            &theirs,
            "CREATE TRIGGER full_disk BEFORE INSERT ON sync_state WHEN NEW.key = 'group_current_key'
             BEGIN SELECT RAISE(ABORT, 'database or disk is full'); END;",
        );
        let (own, other) = if want == Want::Give {
            (&a, &b)
        } else {
            (&b, &a)
        };
        own.ask_look(&address(other)).unwrap();
        own.ask_start(want).unwrap();
        let asked = other.asked().unwrap().unwrap();
        other.answer_asked(&asked.id, true).unwrap();
        own.ask_progress().unwrap();
        assert!(own.ask_finish().is_err());
        assert_eq!(categories(&theirs), ["Theirs"]);
        assert!(!b.status().paired);
    }
}

/// Whoever asks: the peer checks the time of a request, so both clocks are right.
#[test]
fn edits_made_with_a_clock_that_ran_ahead_reach_a_peer() {
    for own_asks in [true, false] {
        let (path_a, path_b) = (
            ledger(&format!("ahead-a-{own_asks}")),
            ledger(&format!("ahead-b-{own_asks}")),
        );
        add_record(&path_a, "Food");
        let (a, b) = (service(&path_a, "Laptop"), service(&path_b, "Phone"));
        connect(&b, &a, Want::Take);
        let ahead = ledgera_engine_sync::p2p::hlc::wall_ms() + 365 * 86_400_000;
        sql(
            &path_a,
            &format!("UPDATE sync_state SET value = '{ahead}' WHERE key = 'hlc_ms'"),
        );
        add_record(&path_a, "Taxi");
        let (own, other) = if own_asks { (&a, &b) } else { (&b, &a) };
        own.sync_with(other.device_id(), &address(other)).unwrap();
        assert_eq!(categories(&path_b), ["Food", "Taxi"]);
    }
}
