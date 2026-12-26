//! Cloud sync end to end against an in-process relay on 127.0.0.1: sign-in
//! by mailed code, pairing a new device through the relay, and changes going
//! both ways with no local-network connection between the devices.

use ledgera_engine_storage::{
    StandaloneRecordCreatePayload, create_standalone_record, initialize_database,
};
use ledgera_engine_sync::ErrorCode;
use ledgera_engine_sync::p2p::{P2pConfig, P2pService, SyncEngine};
use ledgera_engine_sync::relay::{self, RecoveryState, RelayService};
use ledgera_relay::{AppState, Config, MailConfig};
use rusqlite::Connection;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};

const EMAIL: &str = "me@example.com";
const QUOTA: i64 = 2_000_000;
const GOOGLE_CLIENT: &str = "client.apps.googleusercontent.com";

/// Google's token endpoint as far as the relay can tell: code "me" is this
/// test's person, anything else is refused.
fn fake_google(runtime: &tokio::runtime::Runtime) -> String {
    use base64::Engine as _;
    async fn token(body: String) -> (axum::http::StatusCode, axum::Json<serde_json::Value>) {
        let has = |pair: &str| body.split('&').any(|p| p == pair);
        if !has("code=me") || !has("client_secret=secret") {
            return (
                axum::http::StatusCode::BAD_REQUEST,
                axum::Json(serde_json::json!({ "error": "invalid_grant" })),
            );
        }
        let b64 = |v: serde_json::Value| {
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v.to_string())
        };
        let claims = serde_json::json!({
            "iss": "https://accounts.google.com",
            "aud": GOOGLE_CLIENT,
            "exp": ledgera_relay::api::now() + 3600,
            "email": "Me@Example.com",
            "email_verified": true,
        });
        let id_token = format!("{}.{}.sig", b64(serde_json::json!({})), b64(claims));
        (
            axum::http::StatusCode::OK,
            axum::Json(serde_json::json!({ "id_token": id_token })),
        )
    }
    let listener = runtime
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .unwrap();
    let url = format!("http://{}/token", listener.local_addr().unwrap());
    let app = axum::Router::new().route("/token", axum::routing::post(token));
    runtime.spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

/// What the browser does after the consent page: goes to the loopback
/// address with `code` and the page's `state`. Returns the page it got.
fn browser_returns(auth_url: &str, code: &str) -> String {
    use std::io::{Read, Write};
    let param = |name: &str| {
        auth_url
            .split(['?', '&'])
            .find_map(|pair| pair.strip_prefix(&format!("{name}=")))
            .unwrap()
            .to_owned()
    };
    let port = param("redirect_uri")
        .rsplit("%3A")
        .next()
        .unwrap()
        .to_owned();
    let mut stream =
        std::net::TcpStream::connect(("127.0.0.1", port.parse::<u16>().unwrap())).unwrap();
    write!(
        stream,
        "GET /?state={}&code={code}&scope=email HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        param("state")
    )
    .unwrap();
    let mut page = String::new();
    stream.read_to_string(&mut page).unwrap();
    page
}

struct Relay {
    state: AppState,
    url: String,
    _runtime: tokio::runtime::Runtime,
}

impl Relay {
    fn start() -> Self {
        Self::start_with(None)
    }

    /// A relay that also offers "Sign in with Google", with a stand-in for
    /// Google's token endpoint (see [`fake_google`]).
    fn with_google() -> Self {
        Self::start_with(Some(fake_google))
    }

    fn start_with(google: Option<fn(&tokio::runtime::Runtime) -> String>) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let google = google.map(|start| ledgera_relay::GoogleConfig {
            client_id: GOOGLE_CLIENT.into(),
            client_secret: "secret".into(),
            token_url: start(&runtime),
        });
        let (state, app) = ledgera_relay::build(Config {
            db_path: ":memory:".into(),
            mail: MailConfig::Memory,
            allowed_emails: vec![EMAIL.into()],
            google,
            // Tests sign in back to back.
            code_resend_s: 0,
            quota_bytes: QUOTA,
            ..Config::default()
        })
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
        assert_eq!(error.code, ErrorCode::WrongCode);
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
    assert_eq!(error.code, ErrorCode::CloudPairingClosed, "{error}");
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn google_sign_in_goes_through_the_browser_and_the_relay() {
    use ledgera_engine_sync::relay::google::{GoogleSignIn, ReturnPage};
    let page = ReturnPage {
        signed_in: "Signed in <ok>".into(),
        failed: "Not signed in".into(),
    };
    // A relay without Google says so before the browser opens.
    let plain = Relay::start();
    let error = GoogleSignIn::begin(&plain.url).err().unwrap();
    assert_eq!(error.code, ErrorCode::GoogleDisabled);

    let relay = Relay::with_google();
    let flow = GoogleSignIn::begin(&relay.url).unwrap();
    let url = flow.auth_url().to_owned();
    assert!(
        url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"),
        "{url}"
    );
    for part in [
        "code_challenge_method=S256",
        "scope=openid%20email",
        "redirect_uri=http%3A%2F%2F127.0.0.1%3A",
    ] {
        assert!(url.contains(part), "{part} in {url}");
    }
    let browser = std::thread::spawn(move || browser_returns(&url, "me"));
    let signed = flow
        .finish(
            "dev-google",
            "Phone",
            &page,
            Duration::from_secs(10),
            &|| false,
        )
        .unwrap();
    assert_eq!(signed.email, EMAIL);
    assert_eq!(signed.device_id, "dev-google");
    assert!(browser.join().unwrap().contains("Signed in &lt;ok&gt;"));

    // A refused code is the relay's error; a closed dialog stops the wait.
    let flow = GoogleSignIn::begin(&relay.url).unwrap();
    let url = flow.auth_url().to_owned();
    let browser = std::thread::spawn(move || browser_returns(&url, "stolen"));
    let error = flow
        .finish(
            "dev-other",
            "Tablet",
            &page,
            Duration::from_secs(10),
            &|| false,
        )
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::GoogleRefused, "{error}");
    browser.join().unwrap();
    let flow = GoogleSignIn::begin(&relay.url).unwrap();
    let error = flow
        .finish(
            "dev-other",
            "Tablet",
            &page,
            Duration::from_secs(10),
            &|| true,
        )
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::GoogleCancelled);
}

/// Two devices of one account in one group, with a record on both.
fn synced(name: &str) -> (Relay, [String; 2], [P2pService; 2], [RelayService; 2]) {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new(name);
    add_record(&path_a, "Groceries");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    let code = cloud_a.open_pairing().unwrap().code;
    cloud_b.join(&code, false).unwrap();
    wait_for("the first record on B", || {
        categories(&path_b) == ["Groceries"]
    });
    (relay, [path_a, path_b], [a, b], [cloud_a, cloud_b])
}

#[test]
fn a_revoked_device_is_signed_out() {
    let (_relay, _, [a, b], [cloud_a, cloud_b]) = synced("revoke");
    let old = a.host_link().group_key();
    assert!(a.revoke_device(b.device_id()).unwrap().is_some());
    assert_ne!(a.host_link().group_key(), old);
    wait_for("the relay to sign B out", || {
        cloud_a.account().unwrap().devices.len() == 1
    });
    let error = cloud_b.account().unwrap_err();
    assert_eq!(error.code, ErrorCode::SignedOut, "{error}");
}

/// The key changes at once; the relay hears of it when it can be reached.
#[test]
fn a_device_revoked_offline_is_signed_out_later() {
    let relay = Relay::start();
    let (_, a, _, b) = grouped_and_new("revoke-offline");
    let token = relay.sign_in(&a);
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &token).unwrap();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    let code = cloud_a.open_pairing().unwrap().code;
    cloud_b.join(&code, false).unwrap();
    cloud_a.stop();
    drop(cloud_a);
    let old = a.host_link().group_key();
    a.revoke_device(b.device_id()).unwrap();
    assert_ne!(a.host_link().group_key(), old);
    assert!(cloud_b.account().is_ok());

    let cloud_a = RelayService::start(a.host_link(), &relay.url, &token).unwrap();
    wait_for("the relay to sign B out", || {
        cloud_a.account().unwrap().devices.len() == 1
    });
}

/// The others must hear of a new key before anything sealed with it: otherwise
/// they take the device that moved on for one that was left behind.
#[test]
fn a_key_changed_during_a_push_is_announced_before_its_changes() {
    let relay = Relay::start();
    let (path_a, a, _, b) = grouped_and_new("key-first");
    let client = |service: &P2pService| {
        relay::RelayClient::signed_in(&relay.url, &relay.sign_in(service)).unwrap()
    };
    let (cloud_a, cloud_b) = (client(&a), client(&b));
    let (link, engine) = (a.host_link(), SyncEngine::attach(&path_a).unwrap());
    relay::push_pending(&link, &engine, &cloud_a, &|| false).unwrap();
    let before = cloud_b.pull(0, 100, 0).unwrap().next;

    // Asked before each page: the key moves once the push is under way.
    let moved = AtomicBool::new(false);
    relay::push_pending(&link, &engine, &cloud_a, &|| {
        if !moved.swap(true, SeqCst) {
            a.revoke_device("lost-device").unwrap();
            add_record(&path_a, "Taxi");
        }
        false
    })
    .unwrap();

    let sent = cloud_b.pull(before, 100, 0).unwrap().changes;
    let is_mark = |entity: &str| entity.starts_with("key:");
    let marks = sent.iter().take_while(|item| is_mark(&item.entity)).count();
    assert_eq!(marks, 2, "{sent:?}");
    assert!(sent.len() > marks, "the record went up as well");
    assert!(sent[marks..].iter().all(|item| !is_mark(&item.entity)));
}

#[test]
fn a_left_out_device_that_joins_over_the_network_is_back_in_the_cloud() {
    let (relay, [path_a, path_b], [a, b], [_cloud_a, cloud_b]) = synced("lan-again");
    a.revoke_device("lost-device").unwrap();
    add_record(&path_a, "Taxi");
    wait_for("B to see it is left out", || cloud_b.status().needs_pairing);

    let code = a.open_pairing().unwrap().code;
    b.join(&format!("127.0.0.1:{}", a.port()), &code).unwrap();
    // The exchanges after pairing must not blame A for the time B was left out.
    std::thread::sleep(Duration::from_secs(3));
    let status = cloud_b.status();
    assert!(!status.needs_pairing);
    assert_eq!(status.last_error, None);
    // What B enters now reaches A through the cloud again.
    add_record(&path_b, "Books");
    cloud_b.sync_now().unwrap();
    wait_for("B's record on A", || {
        categories(&path_a) == ["Books", "Groceries", "Taxi"]
    });
    cloud_b.sync_now().unwrap();
    assert!(!cloud_b.status().needs_pairing);
    cloud_b.stop();
    drop(cloud_b);
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    cloud_b.sync_now().unwrap();
    assert!(!cloud_b.status().needs_pairing);
}

/// Pairing again after the key changed is no merge of two ledgers: an edit
/// made meanwhile to a row every device has (the system wallet) stays.
#[test]
fn joining_the_own_group_again_keeps_later_edits() {
    let (_relay, [path_a, path_b], [a, _b], [cloud_a, cloud_b]) = synced("own-again");
    a.revoke_device("lost-device").unwrap();
    add_record(&path_a, "Taxi");
    wait_for("B to see it is left out", || cloud_b.status().needs_pairing);
    let wallet = |path: &str| -> String {
        Connection::open(path)
            .unwrap()
            .query_row("SELECT name FROM wallets WHERE system = 1", [], |row| {
                row.get(0)
            })
            .unwrap()
    };
    Connection::open(&path_b)
        .unwrap()
        .execute("UPDATE wallets SET name = 'My cash' WHERE system = 1", [])
        .unwrap();
    let code = cloud_a.open_pairing().unwrap().code;
    cloud_b.join(&code, false).unwrap();
    wait_for("B's edit on A", || wallet(&path_a) == "My cash");
    wait_for("A's record on B", || {
        categories(&path_b) == ["Groceries", "Taxi"]
    });
    assert_eq!(wallet(&path_b), "My cash");
}

/// A new device of an account that already syncs is asked for a code; a group
/// of its own is a separate choice.
#[test]
fn a_second_group_in_the_account_does_not_start_by_itself() {
    let relay = Relay::start();
    let (_, a, _, b) = grouped_and_new("second-group");
    let _cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    let error = b.open_pairing().err().unwrap();
    assert_eq!(error.code, ErrorCode::GroupExists, "{error}");
    assert!(b.host_link().group_key().is_none());
    b.start_group().unwrap();
    assert!(b.open_pairing().is_ok());
    assert!(!cloud_b.status().needs_pairing);
    b.leave_group().unwrap();
    // Signed out, the device is on its own.
    cloud_b.sign_out().unwrap();
    assert!(b.open_pairing().is_ok());
}

#[test]
fn leaving_changes_nothing_for_those_who_stay() {
    let (_relay, _, [a, b], [cloud_a, cloud_b]) = synced("leave");
    cloud_a.create_recovery_key().unwrap();
    b.leave_group().unwrap();
    assert!(cloud_b.status().needs_pairing);

    b.start_group().unwrap();
    cloud_b.sync_now().unwrap();
    assert_ne!(b.host_link().group_key(), a.host_link().group_key());
    assert_eq!(cloud_a.recovery_state().unwrap(), RecoveryState::Saved);
    cloud_a.sync_now().unwrap();
    assert!(!cloud_a.status().needs_pairing);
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
    let error = cloud_b.status().last_error.unwrap();
    assert_eq!(error.code, ErrorCode::OtherGroup, "{error}");
    // A skips B's old-key change instead of stopping at it.
    wait_for("A to skip the old-key change", || {
        cloud_a
            .status()
            .last_error
            .is_some_and(|e| e.code == ErrorCode::StaleDevice)
    });
    // The notice outlives the next exchange, so the person sees it.
    add_record(&path_a, "Rent");
    cloud_a.sync_now().unwrap();
    let error = cloud_a.status().last_error.unwrap();
    assert_eq!(error.code, ErrorCode::StaleDevice, "{error}");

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
    // B is readable again: the notice goes with the next exchange.
    cloud_a.sync_now().unwrap();
    assert_eq!(cloud_a.status().last_error, None);
}

#[test]
fn markers_from_outside_the_group_are_ignored() {
    use ledgera_engine_sync::relay::{RelayClient, client::RelayChange};
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("forged");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    // Signed in to the account, but never given the group key.
    relay::request_code(&relay.url, EMAIL).unwrap();
    let code = relay.state.mailer.sent().last().unwrap().1.clone();
    let token = relay::sign_in(&relay.url, EMAIL, &code, "dev-outside", "Old phone")
        .unwrap()
        .device_token;
    let outside = RelayClient::signed_in(&relay.url, &token).unwrap();

    let code = cloud_a.open_pairing().unwrap().code;
    cloud_b.join(&code, false).unwrap();
    add_record(&path_a, "Groceries");
    wait_for("the record on B", || categories(&path_b) == ["Groceries"]);
    // A real request, answered once by A.
    let recovery = cloud_a.create_recovery_key().unwrap();
    cloud_b.restore(&recovery, false).unwrap();
    wait_for("B's request", || {
        let feed = outside.pull(0, 500, 0).unwrap().changes;
        feed.iter().any(|item| item.entity.starts_with("resync:"))
    });
    // How long the answer takes depends on the computer. An exchange may only
    // take the request in and leave the answer to the next one: two still
    // rounds in a row mean that nothing is on its way.
    let mut still = 0;
    wait_for("the answer to go up", || {
        let moved = [&cloud_a, &cloud_b].iter().any(|cloud| {
            let done = cloud.sync_now().unwrap();
            (done.sent, done.received) != (0, 0)
        });
        still = if moved { 0 } else { still + 1 };
        still == 2
    });
    let quiet = |cloud: &RelayService| {
        let done = cloud.sync_now().unwrap();
        assert_eq!((done.sent, done.received), (0, 0), "{done:?}");
        assert!(!cloud.status().needs_pairing);
    };
    quiet(&cloud_a);
    quiet(&cloud_b);

    // It can read the feed: it sends a made-up key marker, the real request
    // without its signature, and that request again as it was.
    let feed = outside.pull(0, 500, 0).unwrap().changes;
    let real = feed
        .iter()
        .find(|change| change.entity.starts_with("resync:"))
        .unwrap();
    let forged = |entity: &str, blob: &str| RelayChange {
        seq: 0,
        author: String::new(),
        entity: entity.to_owned(),
        hlc: real.hlc.clone(),
        deleted: false,
        blob: blob.to_owned(),
    };
    outside
        .push(&[
            forged("key:0123456789abcdef", ""),
            forged("key:0123456789abcdef", &real.blob),
            forged(&real.entity, ""),
            forged(&real.entity, &real.blob),
        ])
        .unwrap();
    std::thread::sleep(Duration::from_secs(4));
    for cloud in [&cloud_a, &cloud_b] {
        let account = cloud.account().unwrap();
        quiet(cloud);
        assert_eq!(cloud.status().last_error, None, "{account:?}");
    }
    let after = outside.pull(0, 500, 0).unwrap().changes;
    assert_eq!(after.len(), feed.len(), "nobody sent the ledger again");

    // A real new key still tells the device left behind.
    a.revoke_device("lost-device").unwrap();
    wait_for("B to see it is left out", || cloud_b.status().needs_pairing);
    assert!(!cloud_a.status().needs_pairing);
    cloud_a.stop();
    cloud_b.stop();
}

#[test]
fn a_new_device_restores_the_group_with_the_recovery_key() {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("recovery");
    add_record(&path_a, "Groceries");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    wait_for("A's ledger in the cloud", || {
        cloud_a.status().last_sync_s > 0
    });
    assert_eq!(cloud_a.recovery_state().unwrap(), RecoveryState::None);
    let recovery_key = cloud_a.create_recovery_key().unwrap();
    assert_eq!(recovery_key.len(), 29);
    // The key of an encrypted ledger takes its place, and only that one opens the copy.
    let replaced = recovery_key;
    let recovery_key = relay::recovery::generate();
    cloud_a.save_recovery_key(&recovery_key).unwrap();
    cloud_a.check_recovery_key(&recovery_key).unwrap();
    let old = cloud_a.check_recovery_key(&replaced).unwrap_err();
    assert_eq!(old.code, ErrorCode::RecoveryWrong, "{old}");
    assert_eq!(cloud_a.recovery_state().unwrap(), RecoveryState::Saved);
    assert!(cloud_a.account().unwrap().has_key_backup);

    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    assert!(cloud_b.status().needs_pairing);
    assert_eq!(cloud_b.recovery_state().unwrap(), RecoveryState::Saved);
    let typo = cloud_b.restore("ABCD-EFGH", false).err().unwrap();
    assert_eq!(typo.code, ErrorCode::RecoveryInvalid, "{typo}");
    let wrong = cloud_b
        .restore(&relay::recovery::generate(), false)
        .err()
        .unwrap();
    assert_eq!(wrong.code, ErrorCode::RecoveryWrong, "{wrong}");
    assert!(b.host_link().group_key().is_none());

    // Typed by hand, in lower case and without dashes.
    let typed = recovery_key.replace('-', " ").to_lowercase();
    cloud_b.restore(&typed, false).unwrap();
    assert_eq!(b.host_link().group_key(), a.host_link().group_key());
    assert!(!cloud_b.status().needs_pairing);
    // Nobody handed the ledger over: A sends it again when it sees the request.
    wait_for("A's record on B", || categories(&path_b) == ["Groceries"]);
    add_record(&path_b, "Taxi");
    wait_for("B's record on A", || {
        categories(&path_a) == ["Groceries", "Taxi"]
    });
    cloud_a.stop();
    cloud_b.stop();
}

#[test]
fn a_device_away_longer_than_the_relay_keeps_changes_catches_up() {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("away");
    add_record(&path_a, "Groceries");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let token_b = relay.sign_in(&b);
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &token_b).unwrap();
    let pairing = cloud_a.open_pairing().unwrap();
    cloud_b.join(&pairing.code, false).unwrap();
    wait_for("A's record on B", || categories(&path_b) == ["Groceries"]);
    cloud_b.stop();

    // B is away; what A sends meanwhile expires on the relay.
    add_record(&path_a, "Books");
    wait_for("A's edit in the cloud", || {
        let account = cloud_a.account().unwrap();
        cloud_a.sync_now().unwrap().sent == 0 && account.used_bytes > 0
    });
    let later = ledgera_relay::api::now() + 91 * 86_400;
    relay.state.store.purge_expired(later, 90, 600).unwrap();
    assert_eq!(cloud_a.account().unwrap().used_bytes, 0);

    // B comes back with an edit of its own: both sides end up with everything.
    add_record(&path_b, "Taxi");
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &token_b).unwrap();
    let all = ["Books", "Groceries", "Taxi"];
    wait_for("the expired edit on B", || categories(&path_b) == all);
    wait_for("B's edit on A", || categories(&path_a) == all);

    // It asked once: after settling, nothing moves any more.
    std::thread::sleep(Duration::from_secs(3));
    let quiet = cloud_b.sync_now().unwrap();
    assert_eq!((quiet.sent, quiet.received), (0, 0), "{quiet:?}");
    let quiet = cloud_a.sync_now().unwrap();
    assert_eq!((quiet.sent, quiet.received), (0, 0), "{quiet:?}");
    cloud_a.stop();
    cloud_b.stop();
}

#[test]
fn a_stopped_service_writes_nothing_more() {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("stopped");
    add_record(&path_a, "Groceries");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let token_b = relay.sign_in(&b);
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &token_b).unwrap();
    let pairing = cloud_a.open_pairing().unwrap();
    cloud_b.join(&pairing.code, false).unwrap();
    wait_for("A's record on B", || categories(&path_b) == ["Groceries"]);
    // B's puller is back in its long poll.
    std::thread::sleep(Duration::from_secs(1));

    // The page with A's edit reaches B while its ledger is busy; the service
    // is stopped before the page gets its turn.
    std::thread::scope(|scope| {
        let stopping = b.host_link().with_db_lock(|| {
            add_record(&path_a, "Books");
            cloud_a.sync_now().unwrap();
            std::thread::sleep(Duration::from_secs(1));
            let stopping = scope.spawn(|| cloud_b.stop());
            std::thread::sleep(Duration::from_millis(500));
            assert!(!stopping.is_finished(), "stop waits for the ledger");
            stopping
        });
        stopping.join().unwrap();
    });
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(categories(&path_b), ["Groceries"]);

    // Nothing is lost: the edit was not confirmed to the relay.
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &token_b).unwrap();
    wait_for("A's edit on B after a restart", || {
        categories(&path_b) == ["Books", "Groceries"]
    });
    cloud_a.stop();
    cloud_b.stop();
}

#[test]
fn a_device_that_signed_out_catches_up_when_it_signs_in_again() {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("again");
    add_record(&path_a, "Groceries");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    let pairing = cloud_a.open_pairing().unwrap();
    cloud_b.join(&pairing.code, false).unwrap();
    wait_for("A's record on B", || categories(&path_b) == ["Groceries"]);
    // The relay forgets the device, so it keeps nothing for it.
    cloud_b.sign_out().unwrap();
    add_record(&path_a, "Books");
    wait_for("A's edit to leave A", || {
        cloud_a.sync_now().unwrap().sent == 0 && cloud_a.account().unwrap().used_bytes == 0
    });
    // A new registration is told apart by its time, in seconds.
    std::thread::sleep(Duration::from_millis(1100));

    add_record(&path_b, "Taxi");
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    let all = ["Books", "Groceries", "Taxi"];
    wait_for("B's edit on A", || categories(&path_a) == all);
    wait_for("the missed edit on B", || categories(&path_b) == all);

    std::thread::sleep(Duration::from_secs(3));
    for cloud in [&cloud_a, &cloud_b] {
        let quiet = cloud.sync_now().unwrap();
        assert_eq!((quiet.sent, quiet.received), (0, 0), "{quiet:?}");
    }
    cloud_a.stop();
    cloud_b.stop();
}

#[test]
fn a_restore_holds_when_the_relay_does_not_take_the_request() {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("restore-broken");
    add_record(&path_a, "Groceries");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let recovery = cloud_a.create_recovery_key().unwrap();
    wait_for("A's record in the cloud", || {
        cloud_a.sync_now().unwrap().sent == 0
    });
    let account = cloud_a.account().unwrap();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();

    // The account is full: the relay takes nothing more.
    let filler = ledgera_relay::store::NewChange {
        entity: "filler".into(),
        hlc: "1".into(),
        deleted: false,
        blob: "x".repeat((QUOTA - account.used_bytes - 20) as usize),
    };
    let now = ledgera_relay::api::now();
    relay
        .state
        .store
        .push_changes(
            &account.account_id,
            a.device_id(),
            "",
            &[filler],
            now,
            QUOTA,
        )
        .unwrap();
    let joined = cloud_b.restore(&recovery, false).unwrap();
    assert!(!joined.group_key.is_empty());
    assert_eq!(a.host_link().group_key(), b.host_link().group_key());

    // Once there is room, the request goes out by itself.
    relay
        .state
        .store
        .purge_expired(now + 91 * 86_400, 90, 600)
        .unwrap();
    wait_for("the ledger on B", || categories(&path_b) == ["Groceries"]);
    cloud_a.stop();
    cloud_b.stop();
}

#[test]
fn guesses_of_others_do_not_spend_this_sign_in() {
    let relay = Relay::start();
    relay::request_code(&relay.url, EMAIL).unwrap();
    let code = relay.state.mailer.sent().last().unwrap().1.clone();
    // Somebody who knows only the email asks for a code too and guesses.
    let other = relay::RelayClient::anonymous(&relay.url).unwrap();
    let login_id = other.request_code(EMAIL).unwrap();
    for id in [login_id.as_str(), "made-up"] {
        for _ in 0..7 {
            assert!(other.sign_in(EMAIL, id, "000000", "dev-x", "X").is_err());
        }
    }
    let signed = relay::sign_in(&relay.url, EMAIL, &code, "dev-owner", "Laptop").unwrap();
    assert_eq!(signed.email, EMAIL);
}

#[test]
fn a_new_group_key_drops_the_recovery_copy_of_the_old_one() {
    let relay = Relay::start();
    let (_, a, _, b) = grouped_and_new("recovery-rotate");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    let missing = cloud_b
        .restore(&relay::recovery::generate(), false)
        .err()
        .unwrap();
    assert_eq!(missing.code, ErrorCode::RecoveryMissing, "{missing}");

    let recovery_key = cloud_a.create_recovery_key().unwrap();
    wait_for("A's key marker", || cloud_a.status().last_sync_s > 0);
    a.revoke_device("lost-device").unwrap();
    wait_for("the old copy to go", || {
        cloud_a.recovery_state().unwrap() == RecoveryState::None
    });
    let gone = cloud_b.restore(&recovery_key, false).err().unwrap();
    assert_eq!(gone.code, ErrorCode::RecoveryMissing, "{gone}");

    // A new key can be made for the new group key.
    cloud_a.create_recovery_key().unwrap();
    assert_eq!(cloud_a.recovery_state().unwrap(), RecoveryState::Saved);
    cloud_a.stop();
    cloud_b.stop();
}

/// A way to the relay on which answers to requests that start with `what` wait
/// while the gate is held.
struct Gate {
    held: AtomicBool,
    /// An answer has reached the closed gate.
    waiting: AtomicBool,
}

fn gated(relay: &Relay, what: &'static str) -> (String, Arc<Gate>) {
    use std::io::{Read, Write};
    use std::net::{Shutdown, TcpListener, TcpStream};
    let target = relay.url.strip_prefix("http://").unwrap().to_owned();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let gate = Arc::new(Gate {
        held: AtomicBool::new(false),
        waiting: AtomicBool::new(false),
    });
    let shared = Arc::clone(&gate);
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let Ok(server) = TcpStream::connect(&target) else {
                return;
            };
            let gate = Arc::clone(&shared);
            let concerned = Arc::new(AtomicBool::new(false));
            let asked = Arc::clone(&concerned);
            let (mut from, mut to) = (client.try_clone().unwrap(), server.try_clone().unwrap());
            std::thread::spawn(move || {
                let mut bytes = [0; 65536];
                while let Ok(count @ 1..) = from.read(&mut bytes) {
                    let text = String::from_utf8_lossy(&bytes[..count]);
                    if text.contains(" HTTP/1.1\r\n") {
                        asked.store(text.starts_with(what), SeqCst);
                    }
                    if to.write_all(&bytes[..count]).is_err() {
                        break;
                    }
                }
                let _ = to.shutdown(Shutdown::Both);
            });
            let (mut from, mut to) = (server, client);
            std::thread::spawn(move || {
                let mut bytes = [0; 65536];
                while let Ok(count @ 1..) = from.read(&mut bytes) {
                    while concerned.load(SeqCst) && gate.held.load(SeqCst) {
                        gate.waiting.store(true, SeqCst);
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    if to.write_all(&bytes[..count]).is_err() {
                        break;
                    }
                }
                let _ = to.shutdown(Shutdown::Both);
            });
        }
    });
    (url, gate)
}

#[test]
fn a_newcomer_gets_everything_although_a_push_is_on_its_way() {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("slow-push");
    add_record(&path_a, "Old");
    let (url, gate) = gated(&relay, "POST /v1/changes ");
    let cloud_a = RelayService::start(a.host_link(), &url, &relay.sign_in(&a)).unwrap();
    wait_for("the first push", || cloud_a.status().sent > 0);
    // The feed of B starts after the old record.
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    gate.held.store(true, SeqCst);
    add_record(&path_a, "New");
    wait_for("the push of the new record", || gate.waiting.load(SeqCst));
    let code = cloud_a.open_pairing().unwrap().code;
    cloud_b.join(&code, false).unwrap();
    wait_for("the window to close", || !cloud_a.status().pairing_open);
    gate.held.store(false, SeqCst);
    wait_for("both records on B", || {
        categories(&path_b) == ["New", "Old"]
    });
    cloud_a.stop();
    cloud_b.stop();
}

#[test]
fn a_device_that_gets_the_new_key_late_misses_nothing() {
    let (relay, [path_a, path_b], [a, b], [cloud_a, cloud_b]) = synced("late-key");
    cloud_b.stop();
    let (url, gate) = gated(&relay, "GET /v1/messages");
    let cloud_b = RelayService::start(b.host_link(), &url, &relay.sign_in(&b)).unwrap();
    a.revoke_device("lost-phone").unwrap();
    add_record(&path_a, "After");
    wait_for("B to be left out", || cloud_b.status().needs_pairing);
    let code = cloud_a.open_pairing().unwrap().code;
    let sent = cloud_a.status().sent;
    gate.held.store(true, SeqCst);
    std::thread::scope(|scope| {
        let joining = scope.spawn(|| cloud_b.join(&code, false));
        // A already sends everything with the new key, and B reads the feed
        // with the old one.
        wait_for("A to send its ledger", || cloud_a.status().sent > sent);
        std::thread::sleep(Duration::from_secs(1));
        gate.held.store(false, SeqCst);
        joining.join().unwrap().unwrap();
    });
    wait_for("both records on B", || {
        categories(&path_b) == ["After", "Groceries"]
    });
    cloud_a.stop();
    cloud_b.stop();
}

#[test]
fn a_page_on_its_way_while_the_device_leaves_is_not_taken() {
    let (relay, [path_a, path_b], [_a, b], [cloud_a, cloud_b]) = synced("leave-midway");
    cloud_b.stop();
    let (url, gate) = gated(&relay, "GET /v1/changes");
    gate.held.store(true, SeqCst);
    let cloud_b = RelayService::start(b.host_link(), &url, &relay.sign_in(&b)).unwrap();
    add_record(&path_a, "After");
    wait_for("the page to reach B", || gate.waiting.load(SeqCst));
    b.leave_group().unwrap();
    gate.held.store(false, SeqCst);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(categories(&path_b), ["Groceries"]);
    cloud_a.stop();
    cloud_b.stop();
}
