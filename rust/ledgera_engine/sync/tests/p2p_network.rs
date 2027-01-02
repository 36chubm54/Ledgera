//! End-to-end tests over real sockets on 127.0.0.1: pairing, signed requests,
//! encrypted payloads and both-way sync.

use ledgera_engine_storage::{
    StandaloneRecordCreatePayload, create_standalone_record, initialize_database,
};
use ledgera_engine_sync::ErrorCode;
use ledgera_engine_sync::p2p::discovery::Announcement;
use ledgera_engine_sync::p2p::http;
use ledgera_engine_sync::p2p::{P2pConfig, P2pService};
use rusqlite::Connection;
use std::time::{Duration, Instant};

fn ledger(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!(
        "ledgera-p2p-net-{name}-{}-{}",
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

/// One request over TLS, as devices talk; the certificate is not checked.
fn send_tls(
    address: &str,
    method: &str,
    target: &str,
    headers: &[(&str, String)],
    body: &[u8],
) -> http::Response {
    let dial = ledgera_engine_sync::p2p::tls::Dial::new(None);
    http::send_tls(
        address,
        method,
        target,
        headers,
        body,
        Duration::from_secs(5),
        &dial,
    )
    .unwrap()
}

fn add_record(path: &str, category: &str) {
    create_standalone_record(
        path,
        &StandaloneRecordCreatePayload {
            record_type: "income".to_owned(),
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

fn address(service: &P2pService) -> String {
    format!("127.0.0.1:{}", service.port())
}

#[test]
fn pair_and_sync_both_ways() {
    let (path_a, path_b) = (ledger("a"), ledger("b"));
    add_record(&path_a, "Groceries");
    let a = service(&path_a, "Laptop");
    let b = service(&path_b, "Desktop");
    let pairing = a.open_pairing().unwrap();
    assert_eq!(pairing.code.len(), 10);
    let joined = b.join(&address(&a), &pairing.code).unwrap();
    assert_eq!(joined.group_key, pairing.group_key);
    assert_eq!(joined.peer_device_id, a.device_id());
    assert!(joined.received > 0);
    assert_eq!(categories(&path_b), vec!["Groceries"]);
    assert_eq!(b.status().changes_received, joined.received);
    let a_before = a.status().changes_received;

    // B's change reaches A within B's own exchange: B pushes it after pulling.
    add_record(&path_b, "Taxi");
    let results = b.sync_all().unwrap();
    assert!(
        results.iter().all(|result| result.error.is_none()),
        "{results:?}"
    );
    assert_eq!(categories(&path_a), vec!["Groceries", "Taxi"]);
    // The pushed change is counted, so the UI knows to reload.
    assert!(a.status().changes_received > a_before);
    assert!(a.status().paired && b.status().paired);
    assert_eq!(a.peers().unwrap().len(), 1);
}

#[test]
fn wrong_pairing_code_is_rejected_and_window_closes() {
    let a = service(&ledger("wrong-a"), "A");
    let b = service(&ledger("wrong-b"), "B");
    let pairing = a.open_pairing().unwrap();
    let wrong = if pairing.code.starts_with('0') {
        "1"
    } else {
        "0"
    }
    .repeat(10);
    for _ in 0..5 {
        let error = b.join(&address(&a), &wrong).unwrap_err();
        assert!(
            matches!(error.code, ErrorCode::WrongCode | ErrorCode::PairingClosed),
            "{error}"
        );
    }
    // Five attempts used up: even the right code no longer works.
    let error = b.join(&address(&a), &pairing.code).unwrap_err();
    assert_eq!(error.code, ErrorCode::PairingClosed, "{error}");
    assert!(!b.status().paired);
}

/// A forwarded port of a virtual machine can lead back to the same device.
#[test]
fn joining_by_the_devices_own_address_says_so() {
    let a = service(&ledger("own-address"), "A");
    for open in [false, true] {
        if open {
            a.open_pairing().unwrap();
        }
        let error = a.join(&address(&a), "ABCDE12345").unwrap_err();
        assert_eq!(error.code, ErrorCode::SelfAddress, "{error}");
    }
}

#[test]
fn unsigned_and_foreign_requests_get_nothing() {
    let path_a = ledger("unsigned");
    add_record(&path_a, "Secret");
    let a = service(&path_a, "A");
    a.open_pairing().unwrap();
    let response = send_tls(&address(&a), "GET", "/v1/changes?since=0", &[], b"");
    assert_eq!(response.status, 401);

    // A device of another group signs with the wrong key.
    let stranger = service(&ledger("stranger"), "S");
    stranger.open_pairing().unwrap();
    let result = stranger.sync_with(a.device_id(), &address(&a));
    assert_eq!(result.unwrap_err().code, ErrorCode::KeyChanged);
}

#[test]
fn payloads_are_encrypted_on_the_wire() {
    let (path_a, path_b) = (ledger("wire-a"), ledger("wire-b"));
    add_record(&path_a, "VerySecretCategory");
    let a = service(&path_a, "A");
    let b = service(&path_b, "B");
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    // Replay of a properly signed request is refused (nonce), and nothing in
    // a response body is readable without the key.
    let keys = ledgera_engine_sync::p2p::crypto::GroupKeys::from_group_key(
        &ledgera_engine_sync::p2p::crypto::b64d(&pairing.group_key).unwrap(),
    )
    .unwrap();
    let ts = ledgera_engine_sync::p2p::transport::now_s();
    let target = "/v1/changes?since=0&limit=500";
    let sig = keys.sign_request("tester", "GET", target, ts, "nonce-1", b"");
    let headers = [
        ("X-Ledgera-Device", "tester".to_owned()),
        ("X-Ledgera-Ts", ts.to_string()),
        ("X-Ledgera-Nonce", "nonce-1".to_owned()),
        ("X-Ledgera-Sig", sig),
    ];
    let response = send_tls(&address(&a), "GET", target, &headers, b"");
    assert_eq!(response.status, 200);
    let body = String::from_utf8_lossy(&response.body);
    assert!(body.contains("\"blob\""));
    assert!(!body.contains("VerySecretCategory"));
    assert!(!body.contains("records"));
    let replay = send_tls(&address(&a), "GET", target, &headers, b"");
    assert_eq!(replay.status, 401);
}

#[test]
fn announcements_round_trip_and_ignore_other_apps() {
    let me = Announcement::new("dev", "Laptop", 53319, "abcdefgh", true);
    let raw = serde_json::to_vec(&me).unwrap();
    assert_eq!(Announcement::decode(&raw), Some(me));
    assert_eq!(Announcement::decode(br#"{"app":"other","v":1}"#), None);
    assert_eq!(Announcement::decode(b"not json"), None);
}

/// Multicast needs a network interface that loops packets back; machines
/// without one (some CI sandboxes) skip the check instead of failing.
#[test]
fn discovery_finds_a_device_of_the_same_group() {
    let port = 40000 + (std::process::id() % 20000) as u16;
    let start = |path: &str, name: &str| {
        P2pService::start(P2pConfig {
            port: 0,
            discovery: true,
            discovery_port: port,
            fast_pairing_kdf: true,
            auto_exchange_interval_ms: 0,
            push_delay_ms: 0,
            ..P2pConfig::new(path, name)
        })
        .unwrap()
    };
    let a = start(&ledger("disc-a"), "A");
    if !a.status().discovery_active {
        eprintln!("multicast unavailable: {:?}", a.status().last_error);
        return;
    }
    let pairing = a.open_pairing().unwrap();
    let b = start(&ledger("disc-b"), "B");
    let mut seen = Vec::new();
    for _ in 0..50 {
        seen = b.nearby();
        if !seen.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if seen.is_empty() {
        eprintln!("no multicast loopback on this machine; skipping");
        return;
    }
    assert_eq!(seen[0].device_id, a.device_id());
    assert!(seen[0].pairing_open && !seen[0].same_group);
    // Join through the discovered address, as the UI would.
    b.join(&seen[0].address, &pairing.code).unwrap();
    assert!(b.nearby().iter().any(|device| device.same_group) || b.status().paired);
}

/// Someone on the network imitates a paired peer and answers with a cursor
/// far ahead. Without this group's signature the answer is refused, so the
/// real peer's changes are not skipped and its address is not replaced.
#[test]
fn forged_change_feed_is_refused() {
    use std::io::{Read, Write};
    let (path_a, path_b) = (ledger("forge-a"), ledger("forge-b"));
    let a = service(&path_a, "Laptop");
    let b = service(&path_b, "Desktop");
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();

    let fake = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let fake_address = fake.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for stream in fake.incoming().take(1) {
            let mut stream = stream.unwrap();
            let mut buffer = [0_u8; 4096];
            let _ = stream.read(&mut buffer);
            let body = br#"{"changes":[],"has_more":false,"next":9223372036854775807}"#;
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
        }
    });

    // A's certificate is pinned since pairing, so B does not even fall back
    // to plain HTTP for the imitator.
    let error = b.sync_with(a.device_id(), &fake_address).unwrap_err();
    assert!(
        error.code == ErrorCode::Insecure || error.detail.contains("not signed"),
        "unexpected error: {error}"
    );
    let peer = b
        .peers()
        .unwrap()
        .into_iter()
        .find(|peer| peer.device_id == a.device_id())
        .unwrap();
    assert_eq!(peer.address, address(&a));
    let cursor: i64 = Connection::open(&path_b)
        .unwrap()
        .query_row(
            "SELECT cursor FROM sync_peers WHERE device_id = ?1",
            [a.device_id()],
            |row| row.get(0),
        )
        .unwrap();
    assert_ne!(cursor, i64::MAX);
}

#[test]
fn stopped_service_refuses_new_exchanges_from_other_threads() {
    let (path_a, path_b) = (ledger("stop-a"), ledger("stop-b"));
    let a = service(&path_a, "Laptop");
    let b = std::sync::Arc::new(service(&path_b, "Desktop"));
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();

    // Another thread still holds the service when it is stopped.
    let other = std::sync::Arc::clone(&b);
    b.stop();
    let error = std::thread::spawn(move || other.sync_with(a.device_id(), &address(&a)))
        .join()
        .unwrap()
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::Stopped);
    assert!(!b.status().running);
}

#[test]
fn empty_pairing_requests_do_not_close_the_window_or_mark_paired() {
    let a = service(&ledger("empty-pair-a"), "A");
    let b = service(&ledger("empty-pair-b"), "B");
    let pairing = a.open_pairing().unwrap();
    // Showing a code alone does not make a device paired.
    assert!(!a.status().paired);
    for _ in 0..10 {
        let response = send_tls(&address(&a), "POST", "/v1/pair", &[], b"{}");
        assert_eq!(response.status, 400);
    }
    // The window is still open for the real device.
    b.join(&address(&a), &pairing.code).unwrap();
    assert!(a.status().paired && b.status().paired);
}

/// The joining device sits behind NAT (a virtual machine): the host cannot
/// connect to it at all. Its edits still arrive, because the guest pushes
/// them over its own connection; the host never has to connect back.
#[test]
fn guest_behind_nat_pushes_its_changes_to_the_host() {
    use ledgera_engine_sync::p2p::SyncEngine;
    use ledgera_engine_sync::p2p::crypto::{GroupKeys, b64d};
    use ledgera_engine_sync::p2p::transport::{self, PeerClient};

    let (path_host, path_guest) = (ledger("nat-host"), ledger("nat-guest"));
    add_record(&path_host, "Groceries");
    let host = service(&path_host, "Windows");
    let guest = service(&path_guest, "Linux VM");
    let pairing = host.open_pairing().unwrap();
    let joined = guest.join(&address(&host), &pairing.code).unwrap();
    let guest_id = guest.device_id().to_owned();
    // The guest's server goes away: nothing can reach it any more.
    guest.stop();
    let host_before = host.status().changes_received;

    add_record(&path_guest, "Taxi");
    add_record(&path_host, "Rent");
    let keys = GroupKeys::from_group_key(&b64d(&joined.group_key).unwrap()).unwrap();
    let engine = SyncEngine::attach(&path_guest).unwrap();
    let client = PeerClient::new(&address(&host), &guest_id, Some(keys.clone()));
    let received = transport::pull(&engine, &client, host.device_id(), &keys).unwrap();
    assert!(received >= 1);
    let sent = transport::push(&engine, &client, &keys).unwrap().unwrap();
    assert!(sent >= 1);

    assert_eq!(categories(&path_host), vec!["Groceries", "Rent", "Taxi"]);
    assert_eq!(categories(&path_guest), vec!["Groceries", "Rent", "Taxi"]);
    assert!(host.status().changes_received > host_before);
    assert!(host.status().last_error.is_none());
    // Nothing new: a second push sends nothing and the host keeps its cursor.
    assert_eq!(transport::push(&engine, &client, &keys).unwrap(), Some(0));
}

/// A push that starts after the host's cursor (the host forgot this device)
/// is refused with the host's cursor, and the guest resends from there.
#[test]
fn push_resends_from_the_hosts_cursor_after_a_gap() {
    use ledgera_engine_sync::p2p::SyncEngine;
    use ledgera_engine_sync::p2p::crypto::{GroupKeys, b64d};
    use ledgera_engine_sync::p2p::transport::{self, PeerClient, PushAnswer, PushPage};

    let (path_host, path_guest) = (ledger("gap-host"), ledger("gap-guest"));
    let host = service(&path_host, "Windows");
    let guest = service(&path_guest, "Linux VM");
    let pairing = host.open_pairing().unwrap();
    let joined = guest.join(&address(&host), &pairing.code).unwrap();
    let guest_id = guest.device_id().to_owned();
    guest.stop();
    add_record(&path_guest, "Taxi");

    let keys = GroupKeys::from_group_key(&b64d(&joined.group_key).unwrap()).unwrap();
    let client = PeerClient::new(&address(&host), &guest_id, Some(keys.clone()));
    let cursor = client.push_cursor().unwrap().unwrap();
    let answer = client
        .push(&PushPage {
            since: cursor + 1_000,
            next: cursor + 1_000,
            changes: Vec::new(),
            packed: None,
        base_currency: None,
            left: None,
        })
        .unwrap();
    assert_eq!(answer, PushAnswer::Gap { cursor });

    SyncEngine::attach(&path_host)
        .unwrap()
        .forget_peer(&guest_id)
        .unwrap();
    let engine = SyncEngine::attach(&path_guest).unwrap();
    assert!(transport::push(&engine, &client, &keys).unwrap().unwrap() >= 1);
    assert!(categories(&path_host).contains(&"Taxi".to_owned()));
}

#[test]
fn unsigned_push_is_refused() {
    let path = ledger("push-unsigned");
    let a = service(&path, "A");
    a.open_pairing().unwrap();
    let response = send_tls(
        &address(&a),
        "POST",
        "/v1/push",
        &[],
        br#"{"since":0,"next":1,"changes":[]}"#,
    );
    assert_eq!(response.status, 401);
}

/// The host learns where a guest is only when the user types its address
/// (a VM behind NAT with a forwarded port): joining without a code connects
/// to the already paired device, remembers the address and syncs.
#[test]
fn joining_a_paired_device_without_a_code_remembers_its_address() {
    let (path_host, path_guest, path_other) = (
        ledger("addr-host"),
        ledger("addr-guest"),
        ledger("addr-other"),
    );
    let host = service(&path_host, "Windows");
    let guest = service(&path_guest, "Linux VM");
    let pairing = host.open_pairing().unwrap();
    guest.join(&address(&host), &pairing.code).unwrap();
    add_record(&path_guest, "Taxi");

    let connected = host.join(&address(&guest), "").unwrap();
    assert_eq!(connected.peer_device_id, guest.device_id());
    assert_eq!(connected.group_key, pairing.group_key);
    assert!(categories(&path_host).contains(&"Taxi".to_owned()));
    let peer = host
        .peers()
        .unwrap()
        .into_iter()
        .find(|peer| peer.device_id == guest.device_id())
        .unwrap();
    assert_eq!(peer.address, address(&guest));

    // "Sync now" on the host now reaches the guest by that address.
    add_record(&path_guest, "Cinema");
    let results = host.sync_all().unwrap();
    assert!(
        results.iter().all(|result| result.error.is_none()),
        "{results:?}"
    );
    assert!(categories(&path_host).contains(&"Cinema".to_owned()));

    // A device outside the group still needs its code.
    let other = service(&path_other, "Stranger");
    let error = host.join(&address(&other), "").unwrap_err();
    assert_eq!(error.code, ErrorCode::NeedsCode, "{error}");
    let error = host.join(&address(&host), "").unwrap_err();
    assert_eq!(error.code, ErrorCode::SelfAddress, "{error}");
}

fn pinned_cert(path: &str, device_id: &str) -> String {
    Connection::open(path)
        .unwrap()
        .query_row(
            "SELECT cert FROM sync_peers WHERE device_id = ?1",
            [device_id],
            |row| row.get(0),
        )
        .unwrap()
}

/// Pairing pins each device's certificate on the other, bound into the proof
/// of the code, and the exchange afterwards runs over TLS.
#[test]
fn pairing_pins_both_certificates() {
    let (path_a, path_b) = (ledger("pin-a"), ledger("pin-b"));
    add_record(&path_a, "Groceries");
    let a = service(&path_a, "Laptop");
    let b = service(&path_b, "Desktop");
    let pairing = a.open_pairing().unwrap();
    let joined = b.join(&address(&a), &pairing.code).unwrap();
    assert_eq!(
        pinned_cert(&path_b, a.device_id()),
        a.status().cert_fingerprint
    );
    assert_eq!(
        pinned_cert(&path_a, b.device_id()),
        b.status().cert_fingerprint
    );
    // The user compares these by eye: the code screen and the join result.
    assert_eq!(joined.peer_fingerprint, pairing.fingerprint);
    assert_eq!(pairing.fingerprint.len(), 9);
    assert!(a.peers().unwrap().iter().all(|peer| peer.secure));
    assert!(b.peers().unwrap().iter().all(|peer| peer.secure));
    assert_eq!(categories(&path_b), vec!["Groceries"]);
}

/// Another device (not in the group) answers at a paired peer's address:
/// its certificate differs, it cannot sign `/v1/cert`, so nothing is sent
/// to it and the pin stays.
#[test]
fn a_stranger_with_another_certificate_is_refused() {
    let (path_a, path_b) = (ledger("mitm-a"), ledger("mitm-b"));
    let a = service(&path_a, "Laptop");
    let b = service(&path_b, "Desktop");
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    let stranger = service(&ledger("mitm-c"), "Stranger");
    let pin = pinned_cert(&path_b, a.device_id());

    let error = b.sync_with(a.device_id(), &address(&stranger)).unwrap_err();
    assert!(
        error.detail.contains("/v1/cert"),
        "unexpected error: {error}"
    );
    assert_eq!(pinned_cert(&path_b, a.device_id()), pin);
    let peer = b
        .peers()
        .unwrap()
        .into_iter()
        .find(|peer| peer.device_id == a.device_id())
        .unwrap();
    assert_eq!(peer.address, address(&a));
}

/// A device that lost its certificate (reinstall, restored ledger) gets a new
/// one; its peers accept it because the group signature vouches for it.
#[test]
fn a_new_certificate_vouched_for_by_the_group_is_accepted() {
    let (path_a, path_b) = (ledger("renew-a"), ledger("renew-b"));
    let a = service(&path_a, "Laptop");
    let b = service(&path_b, "Desktop");
    let pairing = a.open_pairing().unwrap();
    let joined = b.join(&address(&a), &pairing.code).unwrap();
    let old_pin = pinned_cert(&path_b, a.device_id());
    a.stop();
    drop(a);
    Connection::open(&path_a)
        .unwrap()
        .execute(
            "DELETE FROM sync_state WHERE key IN ('tls_cert', 'tls_key')",
            [],
        )
        .unwrap();
    let a = P2pService::start(P2pConfig {
        port: 0,
        discovery: false,
        fast_pairing_kdf: true,
        auto_exchange_interval_ms: 0,
        push_delay_ms: 0,
        group_key: Some(joined.group_key.clone()),
        ..P2pConfig::new(&path_a, "Laptop")
    })
    .unwrap();
    assert_ne!(a.status().cert_fingerprint, old_pin);

    add_record(&path_a, "Taxi");
    b.sync_with(a.device_id(), &address(&a)).unwrap();
    assert_eq!(categories(&path_b), vec!["Taxi"]);
    assert_eq!(
        pinned_cert(&path_b, a.device_id()),
        a.status().cert_fingerprint
    );
}

/// Builds before TLS keep working: they sign requests in plain HTTP on the
/// same port. A peer whose certificate is pinned may not, though.
#[test]
fn sync_runs_over_tls_only_and_the_device_header_is_signed() {
    use ledgera_engine_sync::p2p::crypto::{GroupKeys, b64d, b64e, random_bytes};
    use ledgera_engine_sync::p2p::transport::now_s;

    let (path_a, path_b) = (ledger("tls-only-a"), ledger("tls-only-b"));
    let a = service(&path_a, "Laptop");
    let b = service(&path_b, "Desktop");
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    let keys = GroupKeys::from_group_key(&b64d(&pairing.group_key).unwrap()).unwrap();
    let headers = |signer: &str, claimed: &str| {
        let ts = now_s();
        let nonce = b64e(&random_bytes::<16>());
        vec![
            ("X-Ledgera-Device", claimed.to_owned()),
            ("X-Ledgera-Ts", ts.to_string()),
            ("X-Ledgera-Nonce", nonce.clone()),
            (
                "X-Ledgera-Sig",
                keys.sign_request(signer, "GET", "/v1/push", ts, &nonce, b""),
            ),
        ]
    };
    // A properly signed request over TLS is served.
    let ok = send_tls(
        &address(&a),
        "GET",
        "/v1/push",
        &headers("tester", "tester"),
        b"",
    );
    assert_eq!(ok.status, 200);
    // The same request in another device's name does not match its signature.
    let forged = send_tls(
        &address(&a),
        "GET",
        "/v1/push",
        &headers("tester", b.device_id()),
        b"",
    );
    assert_eq!(forged.status, 401);
    // Plain HTTP gets nothing but the public info, even correctly signed.
    let plain = http::send(
        &address(&a),
        "GET",
        "/v1/push",
        &headers("tester", "tester"),
        b"",
        Duration::from_secs(5),
    )
    .unwrap();
    assert_eq!(plain.status, 426);
    assert!(String::from_utf8_lossy(&plain.body).contains("over TLS"));
    let info = http::send(
        &address(&a),
        "GET",
        "/v1/info",
        &[],
        b"",
        Duration::from_secs(5),
    )
    .unwrap();
    assert_eq!(info.status, 200);
    assert!(String::from_utf8_lossy(&info.body).contains("\"tls\":true"));
}

/// Devices paired before TLS have no pins: the first exchange after the
/// update pins the peer's certificate once the group has vouched for it.
#[test]
fn peers_paired_before_tls_get_pinned_on_the_next_exchange() {
    let (path_a, path_b) = (ledger("upgrade-a"), ledger("upgrade-b"));
    let a = service(&path_a, "Laptop");
    let b = service(&path_b, "Desktop");
    let pairing = a.open_pairing().unwrap();
    let joined = b.join(&address(&a), &pairing.code).unwrap();
    b.stop();
    drop(b);
    Connection::open(&path_b)
        .unwrap()
        .execute("UPDATE sync_peers SET cert = ''", [])
        .unwrap();
    let b = P2pService::start(P2pConfig {
        port: 0,
        discovery: false,
        fast_pairing_kdf: true,
        auto_exchange_interval_ms: 0,
        push_delay_ms: 0,
        group_key: Some(joined.group_key),
        ..P2pConfig::new(&path_b, "Desktop")
    })
    .unwrap();
    assert!(b.peers().unwrap().iter().all(|peer| !peer.secure));
    add_record(&path_a, "Rent");
    b.sync_with(a.device_id(), &address(&a)).unwrap();
    assert_eq!(categories(&path_b), vec!["Rent"]);
    assert_eq!(
        pinned_cert(&path_b, a.device_id()),
        a.status().cert_fingerprint
    );
}

fn paired(prefix: &str) -> (String, String, P2pService, P2pService) {
    let (path_a, path_b) = (
        ledger(&format!("{prefix}-a")),
        ledger(&format!("{prefix}-b")),
    );
    let a = service(&path_a, "Laptop");
    let b = service(&path_b, "Desktop");
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    (path_a, path_b, a, b)
}

#[test]
fn an_exchange_reports_both_directions_on_both_devices() {
    let (path_a, path_b, a, b) = paired("both-ways");
    add_record(&path_a, "Groceries");
    add_record(&path_b, "Taxi");
    add_record(&path_b, "Cinema");
    let pending = b
        .peers()
        .unwrap()
        .into_iter()
        .find(|peer| peer.device_id == a.device_id())
        .unwrap()
        .pending;
    assert!(pending.is_some_and(|count| count >= 2), "{pending:?}");

    let result = b.sync_peer(a.device_id()).unwrap();
    assert!(result.error.is_none(), "{result:?}");
    assert!(!result.waits_for_peer);
    assert_eq!(result.received_by_table.get("records"), Some(&1));
    assert_eq!(result.sent_by_table.get("records"), Some(&2));
    assert_eq!(
        result.received,
        result
            .received_by_table
            .values()
            .map(|n| u64::from(*n))
            .sum::<u64>()
    );

    let on_b = b.peers().unwrap().into_iter().next().unwrap();
    assert_eq!(on_b.pending, Some(0));
    assert!(on_b.last_exchange_at.is_some());
    assert_eq!(on_b.last_sent_by_table.get("records"), Some(&2));
    assert_eq!(on_b.reach, ledgera_engine_sync::p2p::Reach::Direct);
    // The other side saw the same exchange with the directions swapped.
    let on_a = a.peers().unwrap().into_iter().next().unwrap();
    assert_eq!(on_a.last_received_by_table.get("records"), Some(&2));
    assert_eq!(on_a.last_sent_by_table.get("records"), Some(&1));
    assert_eq!(on_a.reach, ledgera_engine_sync::p2p::Reach::Inbound);

    // Nothing new: nothing either way, and its own versions do not come back as news.
    let again = b.sync_peer(a.device_id()).unwrap();
    assert_eq!((again.received, again.sent), (0, 0), "{again:?}");
}

/// Serving the last page is not delivering it: the counter of changes to
/// send drops only when the peer acknowledges what it applied.
#[test]
fn the_last_page_counts_as_sent_only_once_the_peer_acknowledges_it() {
    use ledgera_engine_sync::p2p::crypto::{GroupKeys, b64d};
    use ledgera_engine_sync::p2p::transport::PeerClient;

    let path_a = ledger("ack-a");
    let a = service(&path_a, "Laptop");
    let b = service(&ledger("ack-b"), "Desktop");
    let pairing = a.open_pairing().unwrap();
    let joined = b.join(&address(&a), &pairing.code).unwrap();
    let b_id = b.device_id().to_owned();
    b.stop();
    add_record(&path_a, "Groceries");
    let pending_on_a = || {
        a.peers()
            .unwrap()
            .into_iter()
            .find(|peer| peer.device_id == b_id)
            .unwrap()
            .pending
    };
    let before = pending_on_a().unwrap();
    assert!(before >= 1, "{before}");

    let keys = GroupKeys::from_group_key(&b64d(&joined.group_key).unwrap()).unwrap();
    let client = PeerClient::new(&address(&a), &b_id, Some(keys));
    // From 0: everything A has, the new record included.
    let page = client.changes(0, 500).unwrap();
    assert!(!page.has_more);
    assert!(!page.changes.is_empty());
    // Served, but B may still fail to apply it.
    assert_eq!(pending_on_a(), Some(before));
    client.ack(page.next).unwrap();
    assert_eq!(pending_on_a(), Some(0));
    // An acknowledgement past the end of A's journal claims nothing more.
    client.ack(page.next + 1_000).unwrap();
    add_record(&path_a, "Rent");
    assert!(pending_on_a().is_some_and(|count| count >= 1));
}

/// The host cannot connect to a guest behind NAT, but the guest connects to
/// the host: the host's "Exchange" is not an error then.
#[test]
fn host_waits_for_a_guest_it_cannot_reach() {
    let (path_host, _path_guest, host, guest) = paired("waits");
    guest.sync_peer(host.device_id()).unwrap();
    Connection::open(&path_host)
        .unwrap()
        .execute("UPDATE sync_peers SET address = '127.0.0.1:1'", [])
        .unwrap();
    let result = host.sync_peer(guest.device_id()).unwrap();
    assert!(result.waits_for_peer, "{result:?}");
    assert!(result.error.is_none());
    assert!(host.status().last_error.is_none());
    let peer = host.peers().unwrap().into_iter().next().unwrap();
    assert_eq!(peer.reach, ledgera_engine_sync::p2p::Reach::Inbound);
    assert!(peer.online);
}

fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    for _ in 0..100 {
        if ready() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("timed out waiting for {what}");
}

/// Without announcements (a VM behind NAT) the guest visits the host at its
/// remembered address by itself, and a local edit goes out shortly after.
#[test]
fn guest_exchanges_by_itself_and_sends_edits_soon() {
    let (path_host, path_guest) = (ledger("auto-host"), ledger("auto-guest"));
    let host = service(&path_host, "Windows");
    let guest = P2pService::start(P2pConfig {
        port: 0,
        discovery: false,
        fast_pairing_kdf: true,
        auto_exchange_interval_ms: 500,
        push_delay_ms: 300,
        ..P2pConfig::new(&path_guest, "Linux VM")
    })
    .unwrap();
    let pairing = host.open_pairing().unwrap();
    guest.join(&address(&host), &pairing.code).unwrap();

    add_record(&path_host, "Rent");
    wait_for("the host's edit on the guest", || {
        categories(&path_guest).contains(&"Rent".to_owned())
    });
    add_record(&path_guest, "Taxi");
    wait_for("the guest's edit on the host", || {
        categories(&path_host).contains(&"Taxi".to_owned())
    });
    assert!(guest.status().last_error.is_none(), "{:?}", guest.status());
}

/// A service that exchanges on its own, as the app runs it.
fn auto_service(path: &str, name: &str) -> P2pService {
    P2pService::start(P2pConfig {
        port: 0,
        discovery: false,
        fast_pairing_kdf: true,
        auto_exchange_interval_ms: 0,
        push_delay_ms: 300,
        ..P2pConfig::new(path, name)
    })
    .unwrap()
}

#[test]
fn announcement_without_news_starts_no_exchange() {
    let (path_a, path_b) = (ledger("head-a"), ledger("head-b"));
    add_record(&path_a, "Groceries");
    let a = service(&path_a, "Laptop");
    let b = service(&path_b, "Desktop");
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    let heard = a.announcement();
    assert!(heard.head > 0);

    b.hear(heard.clone(), "127.0.0.1");
    let first = b.background_exchanges();
    assert_eq!(first, 1, "heard for the first time: exchange");
    wait_for("the first exchange", || {
        b.status().last_sync_s > 0 && !b.status().syncing
    });
    std::thread::sleep(Duration::from_millis(5_300));
    b.hear(a.sign(heard.clone()), "127.0.0.1");
    assert_eq!(b.background_exchanges(), first, "same head: no exchange");

    add_record(&path_a, "Taxi");
    // Into A's journal, as A's push timer or a peer's pull would do.
    ledgera_engine_sync::p2p::engine::SyncEngine::attach(&path_a)
        .unwrap()
        .ingest()
        .unwrap();
    let grown = a.announcement();
    assert!(grown.head > heard.head);
    b.hear(grown, "127.0.0.1");
    assert_eq!(b.background_exchanges(), first + 1, "head grew: exchange");
    wait_for("Taxi on B", || {
        categories(&path_b).contains(&"Taxi".to_owned())
    });
}

/// Anyone on the network can send an announcement. One that speaks for a
/// paired device must carry the group's signature and be newer than the last
/// one heard; otherwise it neither moves the device's address nor starts an
/// exchange (which would fail and make the real device wait out a backoff).
#[test]
fn forged_or_replayed_announcements_are_ignored() {
    let (path_a, path_b) = (ledger("sig-a"), ledger("sig-b"));
    let a = service(&path_a, "Laptop");
    let b = service(&path_b, "Desktop");
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    let address_of_a = |b: &P2pService| {
        b.nearby()
            .into_iter()
            .find(|device| device.device_id == a.device_id())
            .map(|device| device.address)
    };

    let mut unsigned = a.announcement();
    unsigned.sig.clear();
    b.hear(unsigned, "10.9.9.9");
    let mut tampered = a.announcement();
    tampered.port = 1;
    b.hear(tampered, "10.9.9.9");
    // Signed, but stamped an hour ahead: outside the allowed clock skew.
    let mut ahead = a.announcement();
    ahead.ts += 3_600_000;
    b.hear(a.sign(ahead), "10.9.9.9");
    assert_eq!(address_of_a(&b), None);
    assert_eq!(b.background_exchanges(), 0);

    let genuine = a.announcement();
    b.hear(genuine.clone(), "127.0.0.1");
    assert_eq!(b.background_exchanges(), 1);
    let expected = Some(format!("127.0.0.1:{}", genuine.port));
    assert_eq!(address_of_a(&b), expected);
    // The same announcement sent again from elsewhere.
    b.hear(genuine, "10.9.9.9");
    assert_eq!(address_of_a(&b), expected);
    assert_eq!(b.background_exchanges(), 1);
}

#[test]
fn automatic_sync_can_be_turned_off() {
    let (path_a, path_b) = (ledger("off-a"), ledger("off-b"));
    let a = service(&path_a, "Laptop");
    let b = auto_service(&path_b, "Desktop");
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    b.set_auto_sync(false);
    assert!(!b.status().auto_sync);

    add_record(&path_b, "Taxi");
    std::thread::sleep(Duration::from_millis(1_500));
    assert!(
        categories(&path_a).is_empty(),
        "no automatic push while off"
    );
    let mut heard = a.announcement();
    heard.head += 100;
    let before = b.background_exchanges();
    b.hear(a.sign(heard), "127.0.0.1");
    assert_eq!(b.background_exchanges(), before);

    b.set_auto_sync(true);
    wait_for("Taxi on A after turning auto back on", || {
        categories(&path_a).contains(&"Taxi".to_owned())
    });
}

#[test]
fn unreachable_peer_backs_off() {
    let (path_a, path_b) = (ledger("backoff-a"), ledger("backoff-b"));
    let a = service(&path_a, "Laptop");
    let b = service(&path_b, "Desktop");
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let mut ghost = a.announcement();
    ghost.device_id = "ghost-device".to_owned();
    ghost.port = port;

    // A refused connection fails at once on Linux but takes seconds on
    // Windows: the pause counts from the failure, so wait for it.
    let failures = |count: usize| {
        let deadline = Instant::now() + Duration::from_secs(30);
        while b.failed_attempts("ghost-device") < count {
            assert!(Instant::now() < deadline, "attempt {count} never failed");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    b.hear(a.sign(ghost.clone()), "127.0.0.1");
    assert_eq!(b.background_exchanges(), 1);
    failures(1);
    // After the 5 s backoff (and the 5 s throttle), one retry.
    std::thread::sleep(Duration::from_millis(5_500));
    ghost.head += 1;
    ghost = a.sign(ghost);
    b.hear(ghost.clone(), "127.0.0.1");
    assert_eq!(b.background_exchanges(), 2);
    failures(2);
    // Second failure: 30 s backoff, so news 5.5 s later waits.
    std::thread::sleep(Duration::from_millis(5_500));
    ghost.head += 1;
    b.hear(a.sign(ghost), "127.0.0.1");
    assert_eq!(b.background_exchanges(), 2);
}

#[test]
fn two_devices_exchanging_at_once_do_not_wait_for_each_other() {
    let (path_a, path_b) = (ledger("both-a"), ledger("both-b"));
    let a = service(&path_a, "A");
    let b = service(&path_b, "B");
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    // A learns B's address too, so both can start an exchange.
    a.join(&address(&b), "").unwrap();
    for index in 0..200 {
        add_record(&path_a, &format!("a{index}"));
        add_record(&path_b, &format!("b{index}"));
    }
    let started = Instant::now();
    let (from_a, from_b) = std::thread::scope(|scope| {
        let left = scope.spawn(|| a.sync_all().unwrap());
        let right = scope.spawn(|| b.sync_all().unwrap());
        (left.join().unwrap(), right.join().unwrap())
    });
    // Before, each device held its sync lock while pushing to the other and
    // both waited for the 15 s read timeout, then failed.
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "took {:?}",
        started.elapsed()
    );
    assert!(
        from_a
            .iter()
            .chain(&from_b)
            .all(|result| result.error.is_none()),
        "{from_a:?} {from_b:?}"
    );
    assert_eq!(categories(&path_a).len(), 400);
    assert_eq!(categories(&path_b).len(), 400);
}

fn base_currency(path: &str) -> String {
    Connection::open(path)
        .unwrap()
        .query_row(
            "SELECT value FROM schema_meta WHERE key = 'base_currency'",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

#[test]
fn an_empty_ledger_takes_the_groups_base_currency_when_joining() {
    let (path_a, path_b) = (ledger("base-a"), ledger("base-b"));
    add_record(&path_a, "Groceries");
    ledgera_engine_storage::set_base_currency(&path_b, "USD").unwrap();
    let a = service(&path_a, "A");
    let b = service(&path_b, "B");
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    assert_eq!(base_currency(&path_b), "KZT");
    let system_wallet: String = Connection::open(&path_b)
        .unwrap()
        .query_row("SELECT currency FROM wallets WHERE system = 1", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(system_wallet, "KZT");
    assert_eq!(categories(&path_b), vec!["Groceries"]);
}

#[test]
fn a_ledger_with_entries_in_another_base_currency_cannot_join() {
    let (path_a, path_b) = (ledger("base-busy-a"), ledger("base-busy-b"));
    add_record(&path_a, "Groceries");
    ledgera_engine_storage::set_base_currency(&path_b, "USD").unwrap();
    create_standalone_record(
        &path_b,
        &StandaloneRecordCreatePayload {
            record_type: "income".to_owned(),
            date: "2026-12-01".to_owned(),
            wallet_id: 1,
            amount_original: "5".to_owned(),
            currency: "USD".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "5".to_owned(),
            category: "Coffee".to_owned(),
            note: String::new(),
            tags: Vec::new(),
        },
    )
    .unwrap();
    let a = service(&path_a, "A");
    let b = service(&path_b, "B");
    let pairing = a.open_pairing().unwrap();
    let error = b.join(&address(&a), &pairing.code).unwrap_err();
    assert_eq!(error.code, ErrorCode::BaseCurrency, "{error}");
    // Refused before the code was tried: the window stays open, nothing moved.
    assert!(a.status().pairing_open);
    assert_eq!(base_currency(&path_b), "USD");
    assert_eq!(categories(&path_b), vec!["Coffee"]);
    assert!(!b.status().paired);
}

#[test]
fn paired_ledgers_stop_exchanging_when_a_base_currency_changes() {
    let (path_a, path_b) = (ledger("base-later-a"), ledger("base-later-b"));
    let a = service(&path_a, "A");
    let b = service(&path_b, "B");
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    add_record(&path_a, "Taxi");
    // As a restored backup from another ledger would do.
    Connection::open(&path_a)
        .unwrap()
        .execute(
            "UPDATE schema_meta SET value = 'EUR' WHERE key = 'base_currency'",
            [],
        )
        .unwrap();
    add_record(&path_b, "Lunch");
    let results = b.sync_all().unwrap();
    let error = results[0].error.as_ref().map(|error| error.code);
    assert_eq!(error, Some(ErrorCode::BaseCurrency), "{results:?}");
    assert_eq!(categories(&path_b), vec!["Lunch"]);
    assert!(
        categories(&path_a)
            .iter()
            .all(|category| category != "Lunch")
    );
}

#[test]
fn a_restore_preview_can_tell_the_ledger_syncs() {
    use ledgera_engine_storage::sync_metadata::paired_device_count;
    let (path_a, path_b) = (ledger("restore-a"), ledger("restore-b"));
    assert_eq!(paired_device_count(&path_a).unwrap(), 0);
    let a = service(&path_a, "A");
    let b = service(&path_b, "B");
    assert_eq!(paired_device_count(&path_a).unwrap(), 0);
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    assert_eq!(paired_device_count(&path_a).unwrap(), 1);
    assert_eq!(paired_device_count(&path_b).unwrap(), 1);
}

/// A flood of idle connections is cut off past a fixed number instead of
/// holding a thread each; once they close the device answers again.
#[test]
fn idle_connections_past_the_limit_are_dropped() {
    use std::io::Read;
    let a = service(&ledger("flood-a"), "Laptop");
    let target = address(&a);
    let held: Vec<_> = (0..32)
        .map(|_| std::net::TcpStream::connect(&target).unwrap())
        .collect();
    std::thread::sleep(Duration::from_millis(300));
    let mut extra = std::net::TcpStream::connect(&target).unwrap();
    extra
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut buffer = [0_u8; 1];
    assert!(
        match extra.read(&mut buffer) {
            Ok(read) => read == 0,
            Err(error) => !matches!(
                error.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ),
        },
        "the connection past the limit is closed"
    );
    drop(held);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let info = http::send(&target, "GET", "/v1/info", &[], b"", Duration::from_secs(2));
        if info.is_ok_and(|response| response.status == 200) {
            break;
        }
        assert!(Instant::now() < deadline, "the device never answered again");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The ledger file copied to another computer (a different installation id)
/// syncs as a new device instead of under the original's id, and is not
/// paired with anyone; the original keeps its identity and its peers.
#[test]
fn a_copied_ledger_becomes_a_new_device() {
    let (path_a, path_b) = (ledger("copy-a"), ledger("copy-b"));
    let with_install = |path: &str, install: &str| {
        P2pService::start(P2pConfig {
            port: 0,
            discovery: false,
            fast_pairing_kdf: true,
            auto_exchange_interval_ms: 0,
            push_delay_ms: 0,
            install_id: Some(install.to_owned()),
            ..P2pConfig::new(path, "Laptop")
        })
        .unwrap()
    };
    let a = with_install(&path_a, "install-laptop");
    let b = service(&path_b, "Desktop");
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    let (original_id, original_fingerprint) =
        (a.device_id().to_owned(), a.status().cert_fingerprint);
    a.stop();
    drop(a);

    // The same installation opens it again: nothing changes.
    let again = with_install(&path_a, "install-laptop");
    assert_eq!(again.device_id(), original_id);
    assert_eq!(again.peers().unwrap().len(), 1);
    again.stop();
    drop(again);

    let copy = std::env::temp_dir().join(format!("ledgera-p2p-copy-{}.db", std::process::id()));
    std::fs::copy(&path_a, &copy).unwrap();
    let copy = copy.to_string_lossy().into_owned();
    if std::path::Path::new(&format!("{path_a}-wal")).exists() {
        std::fs::copy(format!("{path_a}-wal"), format!("{copy}-wal")).unwrap();
    }
    let copied = with_install(&copy, "install-other-pc");
    assert_ne!(copied.device_id(), original_id);
    assert_ne!(copied.status().cert_fingerprint, original_fingerprint);
    assert!(copied.peers().unwrap().is_empty());
    // Edits on the copy carry the new id in their stamps.
    add_record(&copy, "Taxi");
    let stamp: String = Connection::open(&copy)
        .unwrap()
        .query_row(
            "SELECT updated_at FROM records ORDER BY id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(stamp.ends_with(copied.device_id()), "{stamp}");

    let original = with_install(&path_a, "install-laptop");
    assert_eq!(original.device_id(), original_id);
    assert_eq!(original.peers().unwrap().len(), 1);
}

/// A device that accepts the connection and then stays silent is the network
/// failing, not a device without TLS: the error says unreachable, whatever
/// words the operating system used for the timeout.
#[test]
fn a_silent_device_is_unreachable_not_insecure() {
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let target = silent.local_addr().unwrap().to_string();
    let hold = std::thread::spawn(move || {
        let (stream, _) = silent.accept().unwrap();
        std::thread::sleep(Duration::from_secs(3));
        drop(stream);
    });
    let dial = ledgera_engine_sync::p2p::tls::Dial::new(None);
    let error = http::send_tls(
        &target,
        "GET",
        "/v1/info",
        &[],
        b"",
        Duration::from_millis(500),
        &dial,
    )
    .unwrap_err();
    assert!(
        error
            .detail
            .ends_with("is unreachable: the connection timed out"),
        "{error}"
    );
    assert_eq!(error.code, ErrorCode::Unreachable);
    hold.join().unwrap();
}

/// Joining with entries of its own, the user may replace them with the
/// group's data: they are saved to a backup first, removed without sending
/// deletions anywhere, and the group's entries arrive. Even a ledger in
/// another base currency can join this way.
#[test]
fn a_ledger_with_entries_can_be_replaced_by_the_groups() {
    let (path_a, path_b) = (ledger("replace-a"), ledger("replace-b"));
    add_record(&path_a, "Groceries");
    ledgera_engine_storage::set_base_currency(&path_b, "USD").unwrap();
    create_standalone_record(
        &path_b,
        &StandaloneRecordCreatePayload {
            record_type: "income".to_owned(),
            date: "2026-12-01".to_owned(),
            wallet_id: 1,
            amount_original: "5".to_owned(),
            currency: "USD".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "5".to_owned(),
            category: "Coffee".to_owned(),
            note: String::new(),
            tags: Vec::new(),
        },
    )
    .unwrap();
    assert!(ledgera_engine_sync::p2p::ledger_has_entries(&path_b).unwrap());
    let a = service(&path_a, "A");
    let b = service(&path_b, "B");
    let pairing = a.open_pairing().unwrap();
    let joined = b.join_replacing(&address(&a), &pairing.code).unwrap();

    assert_eq!(categories(&path_b), vec!["Groceries"]);
    assert_eq!(base_currency(&path_b), "KZT");
    let backup = joined.backup.expect("a backup before replacing");
    let saved = std::fs::read_to_string(&backup).unwrap();
    assert!(
        saved.contains("Coffee"),
        "the backup holds the replaced entries"
    );
    // Nothing of the replaced ledger reaches the group, as entry or deletion.
    b.sync_all().unwrap();
    assert_eq!(categories(&path_a), vec!["Groceries"]);
    assert!(b.status().paired);
}

#[test]
fn a_wrong_code_replaces_nothing() {
    let (path_a, path_b) = (ledger("replace-wrong-a"), ledger("replace-wrong-b"));
    add_record(&path_a, "Groceries");
    add_record(&path_b, "Coffee");
    let a = service(&path_a, "A");
    let b = service(&path_b, "B");
    a.open_pairing().unwrap();
    assert!(b.join_replacing(&address(&a), "AAAAAAAAAA").is_err());
    assert_eq!(categories(&path_b), vec!["Coffee"]);
}

/// A lost device is revoked: the group moves to a new key it never gets.
/// The other devices join again with a code and keep their ledgers.
#[test]
fn a_revoked_device_gets_nothing_and_the_others_join_again_with_a_code() {
    let (path_a, path_b, path_c) = (ledger("revoke-a"), ledger("revoke-b"), ledger("revoke-c"));
    add_record(&path_a, "Groceries");
    let a = service(&path_a, "Laptop");
    let b = service(&path_b, "Desktop");
    let c = service(&path_c, "Lost laptop");
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    let pairing = a.open_pairing().unwrap();
    c.join(&address(&a), &pairing.code).unwrap();
    assert_eq!(categories(&path_c), vec!["Groceries"]);

    let old_key = a.open_pairing().unwrap().group_key;
    a.close_pairing();
    let new_key = a.revoke_device(c.device_id()).unwrap().unwrap();
    assert_ne!(new_key, old_key);
    assert!(
        a.peers()
            .unwrap()
            .iter()
            .all(|peer| peer.device_id != c.device_id())
    );
    add_record(&path_a, "Rent");

    // The revoked device holds only the old key: it gets nothing new.
    let lost = c.sync_with(a.device_id(), &address(&a));
    let error = lost.unwrap_err();
    assert_eq!(error.code, ErrorCode::KeyChanged, "{error}");
    assert_eq!(categories(&path_c), vec!["Groceries"]);

    // The other device is told what happened and joins again with a code.
    let told = b.sync_peer(a.device_id()).unwrap();
    let error = told.error.unwrap();
    assert_eq!(error.code, ErrorCode::KeyChanged, "{error}");
    add_record(&path_b, "Taxi");
    let pairing = a.open_pairing().unwrap();
    let joined = b.join(&address(&a), &pairing.code).unwrap();
    assert_eq!(joined.group_key, new_key);
    let results = b.sync_all().unwrap();
    assert!(
        results.iter().all(|result| result.error.is_none()),
        "{results:?}"
    );
    assert_eq!(categories(&path_a), vec!["Groceries", "Rent", "Taxi"]);
    assert_eq!(categories(&path_b), vec!["Groceries", "Rent", "Taxi"]);
    assert!(c.sync_with(a.device_id(), &address(&a)).is_err());
}

/// Leaving forgets the group on this device only, whether sync runs or not.
#[test]
fn a_device_leaves_its_group_and_can_join_it_again() {
    let (path_a, path_b, a, b) = paired("leave");
    b.leave_group().unwrap();
    assert!(b.peers().unwrap().is_empty());
    assert!(!b.status().paired);
    assert!(b.host_link().group_key().is_none());
    add_record(&path_a, "Rent");
    assert!(b.sync_with(a.device_id(), &address(&a)).is_err());
    assert!(categories(&path_b).is_empty());

    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    assert_eq!(categories(&path_b), vec!["Rent"]);

    b.stop();
    drop(b);
    ledgera_engine_sync::p2p::leave_group(&path_b).unwrap();
    let b = service(&path_b, "Desktop");
    assert!(b.peers().unwrap().is_empty());
}

#[test]
fn a_device_cannot_revoke_itself() {
    let (_, _, a, _b) = paired("revoke-self");
    let key = a.host_link().group_key();
    assert!(a.revoke_device(a.device_id()).is_err());
    assert_eq!(a.host_link().group_key(), key);
}

/// Two paired devices, A with far more new entries than one page holds. Gives
/// B's ledger, A, B and the group key.
fn pair_with_many(name: &str) -> (String, P2pService, P2pService, String) {
    let (path_a, path_b) = (ledger(&format!("{name}-a")), ledger(&format!("{name}-b")));
    let (a, b) = (service(&path_a, "A"), service(&path_b, "B"));
    let pairing = a.open_pairing().unwrap();
    let joined = b.join(&address(&a), &pairing.code).unwrap();
    add_record(&path_a, "Bulk");
    let conn = Connection::open(&path_a).unwrap();
    let columns = conn
        .prepare("PRAGMA table_info(records)")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(1))
        .unwrap()
        .map(Result::unwrap)
        .filter(|column| !["id", "uuid", "updated_at", "updated_by"].contains(&column.as_str()))
        .collect::<Vec<_>>()
        .join(",");
    conn.execute(
        &format!(
            "WITH RECURSIVE k(x) AS (SELECT 2 UNION ALL SELECT x + 1 FROM k WHERE x < {MANY})
             INSERT INTO records (id, {columns})
             SELECT x, {columns} FROM records, k WHERE records.id = 1"
        ),
        [],
    )
    .unwrap();
    (path_b, a, b, joined.group_key)
}

const MANY: i64 = 4000;

fn record_count(path: &str) -> i64 {
    Connection::open(path)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM records", [], |row| row.get(0))
        .unwrap()
}

/// Waits for the first page and returns with the exchange still running.
fn first_page(path: &str) {
    let started = Instant::now();
    while record_count(path) == 0 {
        assert!(started.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn stopping_ends_an_exchange_after_the_page_being_written() {
    let (path_b, a, b, key) = pair_with_many("stop-midway");
    let at_stop = std::thread::scope(|scope| {
        let exchange = scope.spawn(|| b.sync_all());
        first_page(&path_b);
        b.stop();
        let at_stop = record_count(&path_b);
        let _ = exchange.join().unwrap();
        at_stop
    });
    assert!(at_stop < MANY, "the exchange was over before the stop");
    assert_eq!(record_count(&path_b), at_stop);

    // The rest comes with the next exchange, from the same place.
    drop(b);
    let b = P2pService::start(P2pConfig {
        port: 0,
        discovery: false,
        fast_pairing_kdf: true,
        auto_exchange_interval_ms: 0,
        push_delay_ms: 0,
        group_key: Some(key),
        ..P2pConfig::new(&path_b, "B")
    })
    .unwrap();
    b.sync_with(a.device_id(), &address(&a)).unwrap();
    assert_eq!(record_count(&path_b), MANY);
}

#[test]
fn a_device_revoked_midway_gets_no_more_and_stays_out() {
    let (path_b, a, b, _) = pair_with_many("revoke-midway");
    let revoked = b.device_id().to_owned();
    let to = address(&b);
    let at_revoke = std::thread::scope(|scope| {
        let exchange = scope.spawn(|| a.join(&to, ""));
        first_page(&path_b);
        a.revoke_device(&revoked).unwrap();
        let at_revoke = record_count(&path_b);
        let _ = exchange.join().unwrap();
        at_revoke
    });
    // The page that was on its way may still arrive.
    assert!(record_count(&path_b) <= at_revoke + 200);
    assert!(record_count(&path_b) < MANY);
    assert!(a.peers().unwrap().is_empty());
    assert_eq!(a.status().last_error, None);
}

#[test]
fn leaving_midway_takes_nothing_more_and_lists_nobody() {
    let (path_b, _a, b, _) = pair_with_many("leave-midway");
    let (at_leave, results) = std::thread::scope(|scope| {
        let exchange = scope.spawn(|| b.sync_all());
        first_page(&path_b);
        b.leave_group().unwrap();
        let at_leave = record_count(&path_b);
        (at_leave, exchange.join().unwrap().unwrap())
    });
    assert!(at_leave < MANY, "the exchange was over before leaving");
    assert_eq!(record_count(&path_b), at_leave);
    assert!(b.peers().unwrap().is_empty());
    // The person left; that the exchange ended is no error.
    assert_eq!(results[0].error, None);
}

#[test]
fn a_device_that_left_the_group_is_named_as_such() {
    let (path_a, path_b) = (ledger("left-a"), ledger("left-b"));
    let (a, b) = (service(&path_a, "A"), service(&path_b, "B"));
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    a.sync_with(b.device_id(), &address(&b)).unwrap();
    b.leave_group().unwrap();
    let error = a.sync_with(b.device_id(), &address(&b)).unwrap_err();
    assert_eq!(error.code, ErrorCode::PeerLeft, "{error}");
}

/// An address that leads to one device now and to another later: a network
/// that gives a freed address away, or a port that was forwarded elsewhere.
struct SharedAddress {
    address: String,
    target: std::sync::Arc<std::sync::Mutex<String>>,
}

impl SharedAddress {
    fn new(target: &P2pService) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let own = listener.local_addr().unwrap().to_string();
        let target = std::sync::Arc::new(std::sync::Mutex::new(address(target)));
        let current = std::sync::Arc::clone(&target);
        std::thread::spawn(move || {
            for near in listener.incoming().flatten() {
                let far = std::net::TcpStream::connect(current.lock().unwrap().as_str()).unwrap();
                for (mut from, mut to) in [
                    (near.try_clone().unwrap(), far.try_clone().unwrap()),
                    (far, near),
                ] {
                    std::thread::spawn(move || {
                        let _ = std::io::copy(&mut from, &mut to);
                        let _ = to.shutdown(std::net::Shutdown::Write);
                    });
                }
            }
        });
        Self {
            address: own,
            target,
        }
    }

    fn leads_to(&self, service: &P2pService) {
        *self.target.lock().unwrap() = address(service);
    }
}

/// Three devices of one group; the first one knows both others.
fn group_of_three(name: &str) -> ([String; 3], [P2pService; 3]) {
    let paths = ["f", "g", "h"].map(|device| ledger(&format!("{name}-{device}")));
    let [f, g, h] = [0, 1, 2].map(|at| service(&paths[at], ["F", "G", "H"][at]));
    for other in [&g, &h] {
        let code = f.open_pairing().unwrap().code;
        other.join(&address(&f), &code).unwrap();
    }
    for other in [&g, &h] {
        f.sync_with(other.device_id(), &address(other)).unwrap();
    }
    (paths, [f, g, h])
}

#[test]
fn another_device_at_a_remembered_address_does_not_make_entries_vanish() {
    let ([path_f, path_g, path_h], [f, g, h]) = group_of_three("shared");
    let shared = SharedAddress::new(&g);
    f.sync_with(g.device_id(), &shared.address).unwrap();

    shared.leads_to(&h);
    for entry in ["h1", "h2", "h3"] {
        add_record(&path_h, entry);
    }
    let places = || {
        ledgera_engine_sync::p2p::SyncEngine::open(&path_f).unwrap().peers().unwrap()
    };
    let before = places();
    let error = f.sync_with(g.device_id(), &shared.address).unwrap_err();
    assert_eq!(error.code, ErrorCode::Unreachable, "{error}");
    // Nothing of what H answered was written down for G, its certificate included.
    assert_eq!(places(), before);
    // The one that does live there is reached as itself.
    f.sync_with(h.device_id(), &shared.address).unwrap();
    assert_eq!(categories(&path_f), ["h1", "h2", "h3"]);

    shared.leads_to(&g);
    add_record(&path_g, "g1");
    f.sync_with(g.device_id(), &shared.address).unwrap();
    assert_eq!(categories(&path_f), ["g1", "h1", "h2", "h3"]);
    assert_eq!(categories(&path_g), ["g1", "h1", "h2", "h3"]);
}

#[test]
fn a_device_does_not_exchange_with_itself() {
    let ([path_f, path_g, _], [f, g, _h]) = group_of_three("self");
    let shared = SharedAddress::new(&f);
    for entry in ["f1", "f2", "f3"] {
        add_record(&path_f, entry);
    }
    let error = f.sync_with(g.device_id(), &shared.address).unwrap_err();
    assert_eq!(error.code, ErrorCode::SelfAddress, "{error}");
    add_record(&path_g, "g1");
    f.sync_with(g.device_id(), &address(&g)).unwrap();
    assert_eq!(categories(&path_f), ["f1", "f2", "f3", "g1"]);
}

/// A guest behind NAT on the same computer (an emulator, a virtual machine)
/// is heard from the computer's own address, so that address leads back here.
#[test]
fn a_guest_heard_from_the_hosts_own_address_loses_nothing() {
    let (path_host, path_guest, host, guest) = paired("own-address");
    // As an earlier build left it: the host has read its own feed as the guest's.
    for entry in ["host 1", "host 2", "host 3"] {
        add_record(&path_host, entry);
    }
    let here = address(&host);
    Connection::open(&path_host)
        .unwrap()
        .execute_batch(&format!(
            "UPDATE sync_peers SET address = '{here}', cursor = 1000000;
             DELETE FROM sync_state WHERE key = 'peer_feeds_read';"
        ))
        .unwrap();
    // The first start of this build.
    drop(ledgera_engine_sync::p2p::SyncEngine::open(&path_host).unwrap());
    let saved = || host.peers().unwrap()[0].clone();
    add_record(&path_guest, "guest 1");

    let result = host.sync_peer(guest.device_id()).unwrap();
    assert!(result.waits_for_peer, "{result:?}");
    assert_eq!(result.error, None);
    assert_eq!(saved().address, "");
    guest.sync_peer(host.device_id()).unwrap();
    let all = ["guest 1", "host 1", "host 2", "host 3"];
    assert_eq!(categories(&path_host), all);
    assert_eq!(categories(&path_guest), all);

    // Heard from there once more: no error on the screen, nothing remembered.
    let mut heard = guest.announcement();
    heard.port = host.port();
    host.hear(guest.sign(heard), "127.0.0.1");
    assert_eq!(host.background_exchanges(), 1);
    std::thread::sleep(Duration::from_millis(200));
    wait_for("the background exchange", || !host.status().syncing);
    assert_eq!(host.status().last_error, None);
    let kept: String = Connection::open(&path_host)
        .unwrap()
        .query_row("SELECT address FROM sync_peers", [], |row| row.get(0))
        .unwrap();
    assert_eq!(kept, "");
    add_record(&path_guest, "guest 2");
    guest.sync_peer(host.device_id()).unwrap();
    assert!(categories(&path_host).contains(&"guest 2".to_owned()));
}

/// The places an earlier build got wrong: what was lost comes back once, and
/// reading everything again changes nothing else.
#[test]
fn entries_lost_before_come_back_and_nothing_else_changes() {
    let ([path_f, path_g, path_h], [f, g, h]) = group_of_three("healed");
    let run = |path: &str, sql: &str| Connection::open(path).unwrap().execute_batch(sql).unwrap();
    let all = |path: &str| -> Vec<String> {
        let conn = Connection::open(path).unwrap();
        [
            ("records", "uuid || category || amount_base || updated_at"),
            ("tags", "uuid || name || updated_at"),
            ("wallets", "uuid || name || updated_at"),
            ("sync_entities", "uuid || hlc || deleted"),
            ("sync_conflicts", "id || lost_hlc || won_hlc"),
        ]
        .iter()
        .flat_map(|(table, what)| {
            let mut stmt = conn
                .prepare(&format!("SELECT '{table} ' || {what} FROM {table} ORDER BY 1"))
                .unwrap();
            stmt.query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<Vec<String>, _>>()
                .unwrap()
        })
        .collect()
    };
    let meet = |other: &P2pService| f.sync_with(other.device_id(), &address(other)).unwrap();
    for entry in ["edited here", "deleted here", "deleted there", "changed on both"] {
        add_record(&path_g, entry);
    }
    meet(&g);
    meet(&h);
    run(&path_f, "UPDATE records SET category = 'edited' WHERE category = 'edited here'");
    run(&path_f, "DELETE FROM records WHERE category = 'deleted here'");
    run(&path_h, "DELETE FROM records WHERE category = 'deleted there'");
    run(&path_g, "UPDATE records SET category = 'from g' WHERE category = 'changed on both'");
    std::thread::sleep(Duration::from_millis(5));
    run(&path_f, "UPDATE records SET category = 'from f' WHERE category = 'changed on both'");
    for _ in 0..2 {
        meet(&g);
        meet(&h);
    }
    assert_eq!(categories(&path_f), ["edited", "from f"]);

    // What an earlier build did: the places of other devices, too far ahead.
    let ids = [&f, &g, &h].map(|device| device.device_id().to_owned());
    let settled = [&path_f, &path_g, &path_h].map(|path| all(path));
    add_record(&path_g, "lost");
    let key = f.group_key().unwrap();
    drop((f, g, h));
    for path in [&path_f, &path_g, &path_h] {
        run(
            path,
            "UPDATE sync_peers SET cursor = 1000000, sent_lseq = 1000000;
             DELETE FROM sync_state WHERE key = 'peer_feeds_read';",
        );
    }

    let [f, g, h] = [(&path_f, "F"), (&path_g, "G"), (&path_h, "H")].map(|(path, name)| {
        P2pService::start(P2pConfig {
            port: 0,
            discovery: false,
            fast_pairing_kdf: true,
            auto_exchange_interval_ms: 0,
            push_delay_ms: 0,
            group_key: Some(key.clone()),
            ..P2pConfig::new(path, name)
        })
        .unwrap()
    });
    assert_eq!(ids, [&f, &g, &h].map(|device| device.device_id().to_owned()));
    let received = f.sync_with(g.device_id(), &address(&g)).unwrap();
    assert_eq!(received, 1);
    f.sync_with(h.device_id(), &address(&h)).unwrap();
    for (path, before) in [&path_f, &path_g, &path_h].into_iter().zip(settled) {
        assert_eq!(categories(path), ["edited", "from f", "lost"]);
        let mut now = all(path);
        now.retain(|row| before.contains(row));
        assert_eq!(now, before);
        assert_eq!(all(path).len(), before.len() + 2, "only the lost entry is new");
    }
    // Once: the next start goes on from where it was.
    drop(f);
    let f = ledgera_engine_sync::p2p::SyncEngine::open(&path_f).unwrap();
    assert!(f.peer_cursor(g.device_id()).unwrap() > 0);
}

/// The ledger file is put in place of the present one by hand, from a copy
/// made earlier: what is entered then must still reach the others.
#[test]
fn entries_made_in_an_older_copy_of_the_file_reach_the_others() {
    let (path_a, path_b) = (ledger("old-a"), ledger("old-b"));
    let (a, b) = (service(&path_a, "A"), service(&path_b, "B"));
    let code = a.open_pairing().unwrap().code;
    b.join(&address(&a), &code).unwrap();
    add_record(&path_a, "early");
    b.sync_with(a.device_id(), &address(&a)).unwrap();
    let copy = format!("{path_a}.copy");
    std::fs::copy(&path_a, &copy).unwrap();
    for entry in ["late1", "late2", "late3"] {
        add_record(&path_a, entry);
    }
    b.sync_with(a.device_id(), &address(&a)).unwrap();
    let key = a.group_key();
    drop(a);
    std::fs::copy(&copy, &path_a).unwrap();
    add_record(&path_a, "new");
    let a = P2pService::start(P2pConfig {
        port: 0,
        discovery: false,
        auto_exchange_interval_ms: 0,
        push_delay_ms: 0,
        group_key: key,
        ..P2pConfig::new(&path_a, "A")
    })
    .unwrap();
    for _ in 0..2 {
        a.sync_with(b.device_id(), &address(&b)).unwrap();
        b.sync_with(a.device_id(), &address(&a)).unwrap();
    }
    assert_eq!(categories(&path_b), ["early", "late1", "late2", "late3", "new"]);
}

/// What the device itself entered after the copy was made comes back to it,
/// whoever begins the exchange, and also when an earlier build passed it by.
#[test]
fn entries_made_after_an_older_copy_of_the_file_come_back() {
    for (name, how) in [("back-pull", 0), ("back-serve", 1), ("back-code", 2), ("back-typed", 3)] {
        let (path_a, path_b) = (ledger(&format!("{name}-a")), ledger(&format!("{name}-b")));
        let (a, b) = (service(&path_a, "A"), service(&path_b, "B"));
        let code = a.open_pairing().unwrap().code;
        b.join(&address(&a), &code).unwrap();
        for entry in ["early", "goes"] {
            add_record(&path_a, entry);
        }
        a.sync_with(b.device_id(), &address(&b)).unwrap();
        b.sync_with(a.device_id(), &address(&a)).unwrap();
        let copy = format!("{path_a}.copy");
        std::fs::copy(&path_a, &copy).unwrap();
        for entry in ["late1", "late2", "late3"] {
            add_record(&path_a, entry);
        }
        Connection::open(&path_a)
            .unwrap()
            .execute("DELETE FROM records WHERE category = 'goes'", [])
            .unwrap();
        b.sync_with(a.device_id(), &address(&a)).unwrap();
        let key = a.group_key();
        drop(a);
        std::fs::copy(&copy, &path_a).unwrap();
        let mut expected = vec!["early", "late1", "late2", "late3"];
        if how == 3 {
            add_record(&path_a, "new");
            expected.push("new");
        }
        if how == 2 {
            // As an earlier build left it: read to the end, nothing taken.
            let end = ledgera_engine_sync::p2p::SyncEngine::open(&path_b).unwrap().last_lseq().unwrap();
            Connection::open(&path_a)
                .unwrap()
                .execute("UPDATE sync_peers SET cursor = ?1", [end])
                .unwrap();
        }
        let a = P2pService::start(P2pConfig {
            port: 0,
            discovery: false,
            fast_pairing_kdf: true,
            auto_exchange_interval_ms: 0,
            push_delay_ms: 0,
            group_key: key,
            ..P2pConfig::new(&path_a, "A")
        })
        .unwrap();
        match how {
            1 => {
                b.sync_with(a.device_id(), &address(&a)).unwrap();
            }
            2 => {
                let code = b.open_pairing().unwrap().code;
                a.join(&address(&b), &code).unwrap();
            }
            _ => {
                a.sync_with(b.device_id(), &address(&b)).unwrap();
            }
        }
        assert_eq!(categories(&path_a), expected, "{name}");
        assert_eq!(categories(&path_b), expected, "{name}");
        // Read from the start once, not at every exchange.
        let place = || {
            ledgera_engine_sync::p2p::SyncEngine::open(&path_a)
                .unwrap()
                .peer_cursor(b.device_id())
                .unwrap()
        };
        assert!(place() > 0, "{name}");
        assert_eq!(b.sync_with(a.device_id(), &address(&a)).unwrap(), 0, "{name}");
        assert!(place() > 0, "{name}");
    }
}

/// The same with a ledger of several pages: what this device entered is not
/// only on the first one.
#[test]
fn a_long_feed_read_from_the_start_brings_all_own_entries_back() {
    for (name, guest_begins) in [("pages-pull", true), ("pages-push", false)] {
        let (path_a, path_b) = (ledger(&format!("{name}-a")), ledger(&format!("{name}-b")));
        let add = |path: &str, tag: &str, count: i64| {
            let mut conn = Connection::open(path).unwrap();
            let tx = conn.transaction().unwrap();
            tx.execute("INSERT INTO tags (name, color) VALUES (?1, '#112233')", [tag]).unwrap();
            let tag_id = tx.last_insert_rowid();
            for entry in 0..count {
                tx.execute(
                    "INSERT INTO records (type, date, wallet_id, amount_original, currency,
                         rate_at_operation, amount_base, category)
                     VALUES ('expense', '2026-12-01', 1, 10, 'KZT', 1, 10, ?1)",
                    [format!("{tag} {entry}")],
                )
                .unwrap();
                let record = tx.last_insert_rowid();
                tx.execute("INSERT INTO record_tags (record_id, tag_id) VALUES (?1, ?2)", (record, tag_id))
                    .unwrap();
            }
            tx.commit().unwrap();
        };
        add(&path_b, "host", 700);
        add(&path_a, "mine", 600);
        let copy = format!("{path_a}.copy");
        let (a, b) = (service(&path_a, "A"), service(&path_b, "B"));
        a.open_pairing().unwrap();
        a.close_pairing();
        std::fs::copy(&path_a, &copy).unwrap();
        let code = b.open_pairing().unwrap().code;
        a.join(&address(&b), &code).unwrap();
        add(&path_a, "later", 30);
        a.sync_with(b.device_id(), &address(&b)).unwrap();
        let expected = categories(&path_b);
        assert_eq!(expected.len(), 1330);

        drop(a);
        std::fs::copy(&copy, &path_a).unwrap();
        let a = service(&path_a, "A");
        if guest_begins {
            let code = b.open_pairing().unwrap().code;
            a.join(&address(&b), &code).unwrap();
        } else {
            drop(a);
            let a = P2pService::start(P2pConfig {
                port: 0,
                discovery: false,
                fast_pairing_kdf: true,
                auto_exchange_interval_ms: 0,
                push_delay_ms: 0,
                group_key: b.group_key(),
                ..P2pConfig::new(&path_a, "A")
            })
            .unwrap();
            b.sync_with(a.device_id(), &address(&a)).unwrap();
        }
        let waiting: i64 = Connection::open(&path_a)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM sync_pending", [], |row| row.get(0))
            .unwrap();
        assert_eq!(waiting, 0, "{name}");
        assert_eq!(categories(&path_a), expected, "{name}");
        assert_eq!(categories(&path_b), expected, "{name}");
    }
}

/// "Restore" in the app writes the entries of a backup into the same ledger.
#[test]
fn a_backup_restored_in_the_app_reaches_the_others() {
    let (path_a, path_b) = (ledger("json-a"), ledger("json-b"));
    let (a, b) = (service(&path_a, "A"), service(&path_b, "B"));
    let code = a.open_pairing().unwrap().code;
    b.join(&address(&a), &code).unwrap();
    add_record(&path_a, "early");
    let copy = format!("{path_a}.json");
    ledgera_engine_storage::export_full_backup_json(&path_a, &copy).unwrap();
    for entry in ["late1", "late2", "late3"] {
        add_record(&path_a, entry);
    }
    b.sync_with(a.device_id(), &address(&a)).unwrap();
    ledgera_engine_storage::import_full_backup_json(&path_a, &copy).unwrap();
    add_record(&path_a, "new");
    b.sync_with(a.device_id(), &address(&a)).unwrap();
    assert_eq!(categories(&path_a), ["early", "new"]);
    assert_eq!(categories(&path_b), categories(&path_a));
}

fn copies(path: &str) -> Vec<ledgera_engine_storage::AutomaticBackup> {
    ledgera_engine_storage::automatic_backups(path).unwrap()
}

/// A restore on one device deletes nearly everything on the other: what was
/// there is kept in a copy made before the first deletion.
#[test]
fn a_ledger_emptied_by_another_device_is_kept_in_a_copy() {
    for (name, pushed) in [("pulled", false), ("pushed", true)] {
        let (path_a, path_b) = (ledger(&format!("{name}-a")), ledger(&format!("{name}-b")));
        let (a, b) = (service(&path_a, "A"), service(&path_b, "B"));
        let code = a.open_pairing().unwrap().code;
        b.join(&address(&a), &code).unwrap();
        let exchange = || {
            if pushed {
                a.sync_with(b.device_id(), &address(&b)).unwrap();
            } else {
                b.sync_with(a.device_id(), &address(&a)).unwrap();
            }
        };
        add_record(&path_a, "early");
        let copy = format!("{path_a}.json");
        ledgera_engine_storage::export_full_backup_json(&path_a, &copy).unwrap();
        for entry in 0..700 {
            add_record(&path_a, &format!("late {entry}"));
        }
        exchange();
        for entry in 0..4 {
            Connection::open(&path_a)
                .unwrap()
                .execute("DELETE FROM records WHERE category = ?1", [format!("late {entry}")])
                .unwrap();
        }
        exchange();
        assert_eq!(copies(&path_b), [], "a few deletions make no copy");
        assert_eq!(categories(&path_b).len(), 697);

        ledgera_engine_storage::import_full_backup_json(&path_a, &copy).unwrap();
        exchange();
        assert_eq!(categories(&path_b), ["early"]);
        let kept = copies(&path_b);
        assert_eq!(kept.len(), 1, "one for all pages");
        assert_eq!(copies(&path_a), []);

        // It holds all of them, and they reach the others when it is restored.
        ledgera_engine_storage::import_full_backup_json(&path_b, &kept[0].path).unwrap();
        b.sync_with(a.device_id(), &address(&a)).unwrap();
        assert_eq!(categories(&path_a).len(), 697);
        assert_eq!(categories(&path_b), categories(&path_a));
    }
}

/// `many` at once: one by one they take longer than the exchange.
fn add_records(path: &str, many: i64, category: &str) {
    Connection::open(path)
        .unwrap()
        .execute(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?1)
             INSERT INTO records (type, date, wallet_id, amount_original, currency,
                 rate_at_operation, amount_base, category)
             SELECT 'income', '2026-12-01', 1, 10, 'KZT', 1, 10, ?2 || ' ' || i FROM n",
            (many, category),
        )
        .unwrap();
}

/// The second deletion came within minutes of the first and had no copy.
#[test]
fn entries_added_between_two_deletions_are_kept_in_a_copy_too() {
    for (name, pushed) in [("again-pulled", false), ("again-pushed", true)] {
        let (path_a, path_b) = (ledger(&format!("{name}-a")), ledger(&format!("{name}-b")));
        let (a, b) = (service(&path_a, "A"), service(&path_b, "B"));
        let code = a.open_pairing().unwrap().code;
        b.join(&address(&a), &code).unwrap();
        let exchange = || {
            if pushed {
                a.sync_with(b.device_id(), &address(&b)).unwrap();
            } else {
                b.sync_with(a.device_id(), &address(&a)).unwrap();
            }
        };
        let empty_out = || {
            Connection::open(&path_a)
                .unwrap()
                .execute("DELETE FROM records", [])
                .unwrap();
            exchange();
            assert_eq!(record_count(&path_b), 0);
        };
        add_records(&path_a, 700, "early");
        exchange();
        empty_out();
        assert_eq!(copies(&path_b).len(), 1);

        // The last of them is on the last page, with too few to call for a copy.
        add_records(&path_b, 1_005, "late");
        b.sync_with(a.device_id(), &address(&a)).unwrap();
        empty_out();
        let kept = copies(&path_b);
        assert_eq!(kept.len(), 2, "{name}: one more for all pages");
        ledgera_engine_storage::import_full_backup_json(&path_b, &kept[0].path).unwrap();
        assert_eq!(record_count(&path_b), 1_005);
    }
}

/// The host asked a device that had just cancelled its load, and went on
/// saying that it is in the group no longer.
#[test]
fn an_error_about_a_device_leaves_with_it() {
    use ledgera_engine_sync::p2p::crypto::{GroupKeys, b64d, b64e, random_bytes};
    use ledgera_engine_sync::p2p::transport::now_s;

    let (path_a, path_b) = (ledger("blame-a"), ledger("blame-b"));
    let (a, b) = (service(&path_a, "Laptop"), service(&path_b, "Phone"));
    let pairing = a.open_pairing().unwrap();
    b.join(&address(&a), &pairing.code).unwrap();
    b.leave_group().unwrap();
    a.sync_with(b.device_id(), &address(&b)).unwrap_err();
    assert_eq!(a.status().last_error.unwrap().code, ErrorCode::PeerLeft);

    let keys = GroupKeys::from_group_key(&b64d(&pairing.group_key).unwrap()).unwrap();
    let (ts, nonce) = (now_s(), b64e(&random_bytes::<16>()));
    let sign = keys.sign_request(b.device_id(), "POST", "/v1/left", ts, &nonce, b"{}");
    let headers = [
        ("X-Ledgera-Device", b.device_id().to_owned()),
        ("X-Ledgera-Ts", ts.to_string()),
        ("X-Ledgera-Nonce", nonce),
        ("X-Ledgera-Sig", sign),
    ];
    assert_eq!(send_tls(&address(&a), "POST", "/v1/left", &headers, b"{}").status, 200);
    assert!(a.peers().unwrap().is_empty());
    assert_eq!(a.status().last_error, None);
    // An exchange that began before it ends after it.
    a.sync_with(b.device_id(), &address(&b)).unwrap_err();
    assert_eq!(a.status().last_error, None);
}

/// Whoever began it, both devices say that they exchange and what is left.
#[test]
fn a_long_exchange_is_followed_on_both_devices() {
    let (path_a, path_b) = (ledger("both-a"), ledger("both-b"));
    let (a, b) = (service(&path_a, "A"), service(&path_b, "B"));
    b.join(&address(&a), &a.open_pairing().unwrap().code).unwrap();
    for pushed in [true, false] {
        add_records(&path_a, 1_200, &pushed.to_string());
        let (mut pending, mut left, mut both) = (Vec::new(), Vec::new(), false);
        std::thread::scope(|scope| {
            let work = scope.spawn(|| {
                if pushed {
                    a.sync_with(b.device_id(), &address(&b)).unwrap()
                } else {
                    b.sync_with(a.device_id(), &address(&a)).unwrap()
                }
            });
            while !work.is_finished() {
                pending.push(a.peers().unwrap()[0].pending.unwrap());
                let here = b.status();
                left.push(here.syncing_left);
                both |= here.syncing && a.status().syncing && here.syncing_left > 0;
                std::thread::sleep(Duration::from_millis(2));
            }
        });
        assert!(both, "pushed: {pushed}");
        assert!(pending.iter().any(|count| (1..1_200).contains(count)), "{pushed} {pending:?}");
        assert!(left.iter().any(|count| (1..1_200).contains(count)), "{pushed} {left:?}");
        assert_eq!(a.peers().unwrap()[0].pending, Some(0));
        assert!(!a.status().syncing && !b.status().syncing);
    }
}
