//! Cloud sync end to end against an in-process relay on 127.0.0.1: sign-in
//! by mailed code, pairing a new device through the relay, and changes going
//! both ways with no local-network connection between the devices.

use ledgera_engine_storage::{
    StandaloneRecordCreatePayload, create_standalone_record, initialize_database,
};
use ledgera_engine_sync::p2p::{P2pConfig, P2pService};
use ledgera_engine_sync::relay::{self, RelayService};
use ledgera_relay::{AppState, Config, MailConfig};
use rusqlite::Connection;
use std::time::{Duration, Instant};

const EMAIL: &str = "me@example.com";

struct Relay {
    state: AppState,
    url: String,
    _runtime: tokio::runtime::Runtime,
}

impl Relay {
    fn start() -> Self {
        let (state, app) = ledgera_relay::build(Config {
            db_path: ":memory:".into(),
            mail: MailConfig::Memory,
            allowed_emails: vec![EMAIL.into()],
            ..Config::default()
        })
        .unwrap();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let listener = runtime
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        runtime.spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await
            .unwrap();
        });
        Self {
            state,
            url,
            _runtime: runtime,
        }
    }

    /// Signs the device of `service` in and returns its device token.
    fn sign_in(&self, service: &P2pService) -> String {
        // A code can be asked for once a minute; tests sign in back to back.
        self.state.store.cancel_login(EMAIL).unwrap();
        relay::request_code(&self.url, EMAIL).unwrap();
        let code = self.state.mailer.sent().last().unwrap().1.clone();
        let signed = relay::sign_in(
            &self.url,
            EMAIL,
            &code,
            service.device_id(),
            service.host_link().device_name(),
        )
        .unwrap();
        assert_eq!(signed.email, EMAIL);
        signed.device_token
    }
}

fn ledger(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!(
        "ledgera-relay-cloud-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ledger.db").to_string_lossy().into_owned();
    initialize_database(&path).unwrap();
    path
}

/// A local-network service that never meets the other one: no discovery,
/// no visits. Only the relay connects them.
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

fn add_record(path: &str, category: &str) {
    create_standalone_record(
        path,
        &StandaloneRecordCreatePayload {
            record_type: "expense".to_owned(),
            date: "2026-12-01".to_owned(),
            wallet_id: 1,
            amount_original: "1234".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "1234".to_owned(),
            category: category.to_owned(),
            note: String::new(),
            tags: Vec::new(),
        },
    )
    .unwrap();
}

fn categories(path: &str) -> Vec<String> {
    let conn = Connection::open(path).unwrap();
    let mut stmt = conn
        .prepare("SELECT category FROM records ORDER BY category")
        .unwrap();
    stmt.query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(30);
    while Instant::now() < until {
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("timed out waiting for {what}");
}

/// A device with a group (paired once on the network) and a new one.
fn grouped_and_new(name: &str) -> (String, P2pService, String, P2pService) {
    let (path_a, path_b) = (ledger(&format!("{name}-a")), ledger(&format!("{name}-b")));
    let a = service(&path_a, "Laptop");
    // Opening a pairing window creates the group key.
    a.open_pairing().unwrap();
    a.close_pairing();
    assert!(a.host_link().group_key().is_some());
    let b = service(&path_b, "Phone");
    (path_a, a, path_b, b)
}

#[test]
fn a_new_device_pairs_through_the_cloud_and_syncs_both_ways() {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("pair");
    add_record(&path_a, "Groceries");

    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    assert!(!cloud_a.status().needs_pairing);
    assert!(cloud_b.status().needs_pairing);
    assert_eq!(cloud_a.account().unwrap().devices.len(), 2);

    let pairing = cloud_a.open_pairing().unwrap();
    assert_eq!(pairing.code.len(), 10);
    assert!(cloud_a.status().pairing_open);
    let joined = cloud_b.join(&pairing.code, false).unwrap();
    assert_eq!(joined.peer_device_id, a.device_id());
    assert_eq!(joined.peer_name, "Laptop");
    assert_eq!(b.host_link().group_key(), a.host_link().group_key());
    wait_for("the window to close", || !cloud_a.status().pairing_open);

    // The ledger of A goes up again for the newcomer and comes down to B.
    wait_for("A's record on B", || categories(&path_b) == ["Groceries"]);

    // Local edits travel by themselves, both ways.
    add_record(&path_b, "Taxi");
    wait_for("B's record on A", || {
        categories(&path_a) == ["Groceries", "Taxi"]
    });
    add_record(&path_a, "Books");
    wait_for("A's second record on B", || {
        categories(&path_b) == ["Books", "Groceries", "Taxi"]
    });
    assert!(cloud_b.status().received > 0);
    assert!(b.status().changes_received > 0, "the UI learns to reload");

    // Nothing echoes back: after settling, a manual exchange moves nothing.
    std::thread::sleep(Duration::from_secs(3));
    let quiet = cloud_a.sync_now().unwrap();
    assert_eq!(quiet.received, 0, "{quiet:?}");
    assert_eq!(quiet.sent, 0, "{quiet:?}");
    assert_eq!(categories(&path_a), ["Books", "Groceries", "Taxi"]);

    cloud_a.stop();
    cloud_b.stop();
}

#[test]
fn a_wrong_code_is_refused_and_five_close_the_window() {
    let relay = Relay::start();
    let (_, a, _, b) = grouped_and_new("wrong");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    let pairing = cloud_a.open_pairing().unwrap();
    let wrong = if pairing.code.starts_with('A') {
        "B"
    } else {
        "A"
    }
    .repeat(10);
    for _ in 0..5 {
        let error = cloud_b.join(&wrong, false).unwrap_err();
        assert_eq!(error, "wrong code");
    }
    wait_for("the window to close", || !cloud_a.status().pairing_open);
    assert!(b.host_link().group_key().is_none());
    assert!(cloud_b.status().needs_pairing);
}

#[test]
fn the_local_network_code_also_pairs_through_the_cloud() {
    let relay = Relay::start();
    let (_, a, _, b) = grouped_and_new("lan-code");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    // The code of the "Sync" card, not of the "Account" card.
    let lan = a.open_pairing().unwrap();
    assert!(!cloud_a.status().pairing_open);
    let joined = cloud_b.join(&lan.code, false).unwrap();
    assert_eq!(joined.peer_device_id, a.device_id());
    assert_eq!(b.host_link().group_key(), a.host_link().group_key());
    assert!(
        a.host_link().lan_pairing_code().is_none(),
        "a used code closes"
    );
}

#[test]
fn a_closed_window_is_told_at_once() {
    let relay = Relay::start();
    let (_, a, _, b) = grouped_and_new("closed");
    let _cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    let started = Instant::now();
    let error = cloud_b.join("ABCDEFGHJK", false).unwrap_err();
    assert_eq!(relay::error_code(&error), "pairing_closed", "{error}");
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_revoked_device_is_signed_out() {
    let relay = Relay::start();
    let (_, a, _, b) = grouped_and_new("revoke");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    cloud_a.revoke_device(b.device_id()).unwrap();
    assert_eq!(cloud_a.account().unwrap().devices.len(), 1);
    let error = cloud_b.account().unwrap_err();
    assert!(error.starts_with(relay::SIGNED_OUT), "{error}");
}

#[test]
fn after_a_new_group_key_the_left_out_device_pairs_again_and_nothing_blocks() {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("rotate");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    let code = cloud_a.open_pairing().unwrap().code;
    cloud_b.join(&code, false).unwrap();
    add_record(&path_a, "Groceries");
    wait_for("the first record on B", || {
        categories(&path_b) == ["Groceries"]
    });

    // A revokes some lost device: the group moves to a new key B does not have.
    a.revoke_device("lost-device").unwrap();
    assert_ne!(a.host_link().group_key(), b.host_link().group_key());
    add_record(&path_a, "Taxi");
    add_record(&path_b, "Books");
    wait_for("B to see it is left out", || cloud_b.status().needs_pairing);
    let error = cloud_b.status().last_error.unwrap_or_default();
    assert_eq!(relay::error_code(&error), "other_group", "{error}");
    // A skips B's old-key change instead of stopping at it.
    wait_for("A to skip the old-key change", || {
        cloud_a
            .status()
            .last_error
            .is_some_and(|e| relay::error_code(&e) == "stale_device")
    });
    add_record(&path_a, "Rent");

    // B pairs again and gets everything, and its own edit reaches A.
    let code = cloud_a.open_pairing().unwrap().code;
    cloud_b.join(&code, false).unwrap();
    assert!(!cloud_b.status().needs_pairing);
    wait_for("A's records on B", || {
        categories(&path_b) == ["Books", "Groceries", "Rent", "Taxi"]
    });
    wait_for("B's record on A", || {
        categories(&path_a) == ["Books", "Groceries", "Rent", "Taxi"]
    });
}
