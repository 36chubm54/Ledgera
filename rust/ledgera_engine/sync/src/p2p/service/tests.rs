use super::*;
use crate::p2p::crypto::{b64e, new_group_key};

fn service(name: &str, group_key: Option<&[u8]>) -> P2pService {
    let dir = std::env::temp_dir().join(format!(
        "ledgera-service-unit-{name}-{}-{}",
        std::process::id(),
        now_ms()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ledger.db").to_string_lossy().into_owned();
    ledgera_engine_storage::initialize_database(&path).unwrap();
    P2pService::start(P2pConfig {
        port: 0,
        discovery: false,
        fast_pairing_kdf: true,
        auto_exchange_interval_ms: 0,
        push_delay_ms: 0,
        group_key: group_key.map(b64e),
        ..P2pConfig::new(&path, "Laptop")
    })
    .unwrap()
}

fn signed(keys: &GroupKeys, device: &str, ts: i64, nonce: &str) -> http::Request {
    let target = "/v1/push";
    let mut headers = HashMap::new();
    headers.insert("x-ledgera-device".to_owned(), device.to_owned());
    headers.insert("x-ledgera-ts".to_owned(), ts.to_string());
    headers.insert("x-ledgera-nonce".to_owned(), nonce.to_owned());
    headers.insert(
        "x-ledgera-sig".to_owned(),
        keys.sign_request(device, "GET", target, ts, nonce, b""),
    );
    http::Request {
        method: "GET".to_owned(),
        target: target.to_owned(),
        headers,
        body: Vec::new(),
        tls: true,
    }
}

#[test]
fn invented_devices_do_not_fill_the_nearby_list() {
    let key = new_group_key();
    let service = service("nearby", Some(&key));
    for n in 0..500 {
        let stranger = Announcement::new(&format!("stranger-{n}"), "X", 1, "", false);
        service
            .shared
            .on_announcement(stranger, "192.0.2.1".to_owned());
    }
    assert_eq!(service.nearby().len(), MAX_NEARBY_STRANGERS);
    // A device of the group still gets in.
    let keys = GroupKeys::from_group_key(&key).unwrap();
    let mut own = Announcement::new("own", "Phone", 1, &keys.group_hint(), false);
    own.ts = now_ms();
    own.sig = keys.sign_announcement(&own.signed_text());
    service.shared.auto.store(false, Ordering::SeqCst);
    service.shared.on_announcement(own, "192.0.2.2".to_owned());
    assert!(service.nearby().iter().any(|d| d.device_id == "own"));
}

#[test]
fn one_address_cannot_take_every_connection() {
    let service = service("slots", None);
    let one: IpAddr = "192.0.2.1".parse().unwrap();
    let held: Vec<_> = (0..MAX_CONNECTIONS_PER_ADDRESS)
        .map(|_| ConnectionSlot::take(&service.shared, one).unwrap())
        .collect();
    assert!(ConnectionSlot::take(&service.shared, one).is_none());
    let other = "192.0.2.2".parse().unwrap();
    assert!(ConnectionSlot::take(&service.shared, other).is_some());
    drop(held);
    assert!(ConnectionSlot::take(&service.shared, one).is_some());
    assert!(lock(&service.shared.connections).is_empty());
}

#[test]
fn failed_exchanges_back_off_step_by_step_up_to_the_longest_pause() {
    let service = service("backoff", None);
    let shared = &service.shared;
    let mut pauses = Vec::new();
    for _ in 0..6 {
        let before = Instant::now();
        shared.back_off("peer");
        let (_, until) = lock(&shared.backoff)["peer"];
        pauses.push((until - before).as_secs());
    }
    assert_eq!(pauses, vec![5, 30, 120, 300, 300, 300]);
    assert_eq!(service.failed_attempts("peer"), 6);
    assert_eq!(service.failed_attempts("other"), 0);
    service.wake();
    assert_eq!(service.failed_attempts("peer"), 0, "waking ends every pause");
}

#[test]
fn a_nonce_is_accepted_once() {
    let service = service("nonce", None);
    assert!(service.shared.remember_nonce("n1"));
    assert!(!service.shared.remember_nonce("n1"));
    assert!(service.shared.remember_nonce("n2"));
}

#[test]
fn requests_need_the_group_signature_a_fresh_clock_and_a_new_nonce() {
    let key = new_group_key();
    let keys = GroupKeys::from_group_key(&key).unwrap();
    let service = service("authorized", Some(&key));
    let shared = &service.shared;
    let now = transport::now_s();

    assert_eq!(
        shared
            .authorized(&signed(&keys, "peer", now, "a"))
            .map(|(peer, _)| peer),
        Ok("peer".to_owned())
    );
    // The same nonce again is a replay.
    assert_eq!(
        shared
            .authorized(&signed(&keys, "peer", now, "a"))
            .unwrap_err()
            .0,
        401
    );
    // Another device id than the one signed.
    let mut forged = signed(&keys, "peer", now, "b");
    forged
        .headers
        .insert("x-ledgera-device".to_owned(), "other".to_owned());
    assert_eq!(shared.authorized(&forged).unwrap_err().0, 401);
    // Another group's key.
    let stranger = GroupKeys::from_group_key(&new_group_key()).unwrap();
    assert_eq!(
        shared
            .authorized(&signed(&stranger, "peer", now, "c"))
            .unwrap_err()
            .0,
        401
    );
    // A correct signature from a device whose clock is off says so.
    let (status, body) = shared
        .authorized(&signed(&keys, "peer", now - 3_600, "d"))
        .unwrap_err();
    assert_eq!(status, 401);
    assert_eq!(body["code"], "clock_skew");
    // Without the device header or a nonce nothing is checked.
    let mut bare = signed(&keys, "peer", now, "e");
    bare.headers.remove("x-ledgera-nonce");
    assert_eq!(shared.authorized(&bare).unwrap_err().0, 401);
}

#[test]
fn an_unpaired_device_authorizes_nothing() {
    let service = service("unpaired", None);
    let keys = GroupKeys::from_group_key(&new_group_key()).unwrap();
    let request = signed(&keys, "peer", transport::now_s(), "a");
    assert_eq!(service.shared.authorized(&request).unwrap_err().0, 401);
}

#[test]
fn announcements_claiming_the_group_must_be_signed_fresh_and_newer() {
    let key = new_group_key();
    let keys = GroupKeys::from_group_key(&key).unwrap();
    let service = service("announce", Some(&key));
    let shared = &service.shared;
    let signed_at = |ts: i64| {
        let mut announcement =
            Announcement::new("peer", "Desktop", 53319, &keys.group_hint(), false);
        announcement.ts = ts;
        announcement.sig = keys.sign_announcement(&announcement.signed_text());
        announcement
    };
    let now = now_ms();

    let mut unsigned = Announcement::new("peer", "Desktop", 53319, &keys.group_hint(), false);
    unsigned.ts = now;
    assert!(!shared.trust_announcement(&unsigned, Some(&keys)));
    assert!(shared.trust_announcement(&signed_at(now), Some(&keys)));
    // Replayed, or older than the last one accepted.
    assert!(!shared.trust_announcement(&signed_at(now), Some(&keys)));
    assert!(!shared.trust_announcement(&signed_at(now - 1_000), Some(&keys)));
    // Far from this device's clock.
    assert!(!shared.trust_announcement(&signed_at(now + 3_600_000), Some(&keys)));
    // A changed field breaks the signature.
    let mut tampered = signed_at(now + 1_000);
    tampered.port = 1;
    assert!(!shared.trust_announcement(&tampered, Some(&keys)));
    assert!(shared.trust_announcement(&signed_at(now + 2_000), Some(&keys)));
    // Other people's devices and devices offering pairing carry nothing to check.
    let stranger = Announcement::new("someone", "Phone", 53319, "other-group", true);
    assert!(shared.trust_announcement(&stranger, Some(&keys)));
    assert!(shared.trust_announcement(&stranger, None));
}

#[test]
fn a_stored_group_key_must_have_the_right_length() {
    assert_eq!(decode_group_key(None), Ok(None));
    assert_eq!(decode_group_key(Some("  ")), Ok(None));
    let key = new_group_key();
    assert_eq!(decode_group_key(Some(&b64e(&key))), Ok(Some(key.to_vec())));
    assert!(decode_group_key(Some(&b64e(&key[..16]))).is_err());
    assert!(decode_group_key(Some("not base64!")).is_err());
}
