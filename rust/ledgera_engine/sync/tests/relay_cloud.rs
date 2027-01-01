//! Cloud sync end to end against an in-process relay on 127.0.0.1: sign-in
//! by mailed code, pairing a new device through the relay, and changes going
//! both ways with no local-network connection between the devices.

use ledgera_engine_storage::{
    StandaloneRecordCreatePayload, asset_create, asset_delete, create_standalone_record,
    describe_new_ledger, device_identity, initialize_database,
};
use ledgera_engine_sync::ErrorCode;
use ledgera_engine_sync::p2p::{P2pConfig, P2pResult, P2pService, SyncEngine, crypto, follow_revokes};
use ledgera_engine_sync::relay::{
    self, RecoveryState, RelayClient, RelayJoin, RelayService, SavedLedger,
};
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

    /// A device of the account that has no ledger, for what the app does with
    /// recovery copies beside its ledgers.
    fn aside(&self) -> RelayClient {
        relay::request_code(&self.url, EMAIL).unwrap();
        let code = self.state.mailer.sent().last().unwrap().1.clone();
        let signed = relay::sign_in(&self.url, EMAIL, &code, "dev-aside", "Aside").unwrap();
        RelayClient::signed_in(&self.url, &signed.device_token).unwrap()
    }
}

fn saved(service: &P2pService) -> SavedLedger {
    let link = service.host_link();
    SavedLedger {
        ledger: link.ledger_number(),
        group_key: link.group_key().unwrap(),
        base: link.base_currency(),
        name: String::new(),
    }
}

/// Makes a recovery key for the ledgers of `services`.
fn keep(client: &RelayClient, services: &[&P2pService]) -> String {
    let key = relay::recovery::generate();
    let ledgers: Vec<_> = services.iter().map(|service| saved(service)).collect();
    relay::save_recovery_key(client, &key, &ledgers, true).unwrap();
    key
}

/// Enters the group of the only ledger `key` opens.
fn restore(client: &RelayClient, cloud: &RelayService, key: &str) -> P2pResult<RelayJoin> {
    let ledgers = relay::saved_ledgers(client, key, true)?;
    assert_eq!(ledgers.len(), 1);
    cloud.restore(&ledgers[0], false)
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

/// The relay tells the time: a device whose clock ran ahead gives its edits new
/// stamps before they go up.
#[test]
fn edits_made_with_a_clock_that_ran_ahead_go_up_with_the_right_time() {
    let (_relay, [path_a, path_b], _services, [cloud_a, _cloud_b]) = synced("clock-ahead");
    let ahead = ledgera_engine_sync::p2p::hlc::wall_ms() + 365 * 86_400_000;
    Connection::open(&path_a)
        .unwrap()
        .execute(
            "UPDATE sync_state SET value = ?1 WHERE key = 'hlc_ms'",
            [ahead.to_string()],
        )
        .unwrap();
    add_record(&path_a, "Taxi");
    cloud_a.sync_now().unwrap();
    wait_for("the record on B", || {
        categories(&path_b) == ["Groceries", "Taxi"]
    });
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

/// The ledger it was revoked in does not use the cloud: nothing would tell the
/// relay by itself.
#[test]
fn a_device_revoked_outside_the_cloud_is_signed_out_at_once() {
    let relay = Relay::start();
    let (_, a, _, b) = grouped_and_new("revoke-outside");
    let token = relay.sign_in(&a);
    let phone = relay::RelayClient::signed_in(&relay.url, &relay.sign_in(&b)).unwrap();
    relay::sign_out_device(&relay.url, &token, b.device_id()).unwrap();
    assert_eq!(phone.account().unwrap_err().code, ErrorCode::SignedOut);
    // Not in the account any more: nothing left to do.
    relay::sign_out_device(&relay.url, &token, b.device_id()).unwrap();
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
    let before = cloud_b.pull("", 0, 100, 0).unwrap().next;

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

    let sent = cloud_b.pull("", before, 100, 0).unwrap().changes;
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

/// The device has a group of its own, as after a pairing on the network or in a
/// new profile: the code moves it to the other group, merged or replaced.
#[test]
fn a_device_with_a_group_of_its_own_joins_another_by_code() {
    for (name, numbered, replace) in [
        ("other-merge", false, false),
        ("other-replace", false, true),
        ("other-numbered", true, false),
    ] {
        let relay = Relay::start();
        let (path_a, path_b) = (ledger(&format!("{name}-a")), ledger(&format!("{name}-b")));
        if numbered {
            Connection::open(&path_b)
                .unwrap()
                .execute(
                    "INSERT OR REPLACE INTO schema_meta (key, value) VALUES ('ledger_id', 'aaaabbbbccccdddd')",
                    [],
                )
                .unwrap();
        }
        add_record(&path_a, "Groceries");
        add_record(&path_b, "Own");
        let (a, b) = (service(&path_a, "Laptop"), service(&path_b, "Phone"));
        for device in [&a, &b] {
            device.open_pairing().unwrap();
            device.close_pairing();
        }
        let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
        let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
        assert!(!cloud_b.status().needs_pairing);

        let code = cloud_a.open_pairing().unwrap().code;
        let joined = cloud_b.join(&code, replace).unwrap();
        assert_eq!(joined.backup.is_some(), replace);
        assert_eq!(b.host_link().group_key(), a.host_link().group_key());
        let both: &[&str] = if replace {
            &["Groceries"]
        } else {
            &["Groceries", "Own"]
        };
        wait_for("the same ledger on both", || {
            categories(&path_a) == both && categories(&path_b) == both
        });
        cloud_a.stop();
        cloud_b.stop();
    }
}

/// The devices met only through the cloud are in no list of paired devices,
/// and a restore replaces their data as well.
#[test]
fn a_restore_preview_can_tell_the_ledger_syncs_through_the_cloud() {
    use ledgera_engine_storage::sync_metadata::paired_device_count;
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("restore-count");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    // Signed in, but in no group yet: nobody else has this ledger.
    assert_eq!(paired_device_count(&path_b).unwrap(), 0);

    let pairing = cloud_a.open_pairing().unwrap();
    cloud_b.join(&pairing.code, false).unwrap();
    for path in [&path_a, &path_b] {
        wait_for("the group in the cloud", || {
            paired_device_count(path).unwrap() == 1
        });
    }

    b.leave_group().unwrap();
    assert_eq!(paired_device_count(&path_b).unwrap(), 0);
    cloud_a.stop();
    cloud_b.stop();
}

#[test]
fn leaving_changes_nothing_for_those_who_stay() {
    let (relay, _, [a, b], [cloud_a, cloud_b]) = synced("leave");
    keep(&relay.aside(), &[&a]);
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
    // The mark comes a moment before the notice.
    wait_for("B to see it is left out", || {
        let status = cloud_b.status();
        status.needs_pairing && status.last_error.is_some()
    });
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
    let recovery = keep(&outside, &[&a]);
    restore(&outside, &cloud_b, &recovery).unwrap();
    wait_for("B's request", || {
        let feed = outside.pull("", 0, 500, 0).unwrap().changes;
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
    let feed = outside.pull("", 0, 500, 0).unwrap().changes;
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
        .push("", &[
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
    let after = outside.pull("", 0, 500, 0).unwrap().changes;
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
    let aside = relay.aside();
    let replaced = keep(&aside, &[&a]);
    assert_eq!(replaced.len(), 29);
    // A new key takes its place, and only that one opens the copy.
    let recovery_key = keep(&aside, &[&a]);
    let old = relay::saved_ledgers(&aside, &replaced, true).err().unwrap();
    assert_eq!(old.code, ErrorCode::RecoveryWrong, "{old}");
    assert_eq!(cloud_a.recovery_state().unwrap(), RecoveryState::Saved);
    assert!(cloud_a.account().unwrap().has_key_backup);

    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    assert!(cloud_b.status().needs_pairing);
    assert_eq!(cloud_b.recovery_state().unwrap(), RecoveryState::Saved);
    let typo = restore(&aside, &cloud_b, "ABCD-EFGH").err().unwrap();
    assert_eq!(typo.code, ErrorCode::RecoveryInvalid, "{typo}");
    let wrong = restore(&aside, &cloud_b, &relay::recovery::generate())
        .err()
        .unwrap();
    assert_eq!(wrong.code, ErrorCode::RecoveryWrong, "{wrong}");
    assert!(b.host_link().group_key().is_none());

    // Typed by hand, in lower case and without dashes.
    let typed = recovery_key.replace('-', " ").to_lowercase();
    restore(&aside, &cloud_b, &typed).unwrap();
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
fn an_updated_device_asks_the_cloud_for_the_days_of_assets() {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("asset-days");
    let asset = asset_create(&path_a, "Broker", "bank", "KZT", "1000", "2026-01-01", "").unwrap();
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let token_b = relay.sign_in(&b);
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &token_b).unwrap();
    let pairing = cloud_a.open_pairing().unwrap();
    cloud_b.join(&pairing.code, false).unwrap();
    let day_on_b = || -> Option<Option<String>> {
        Connection::open(&path_b)
            .unwrap()
            .query_row("SELECT deleted_on FROM assets", [], |row| row.get(0))
            .ok()
    };
    wait_for("the asset on B", || day_on_b() == Some(None));
    asset_delete(&path_a, asset.id, "2026-03-15").unwrap();
    let day = Some(Some("2026-03-15".to_owned()));
    wait_for("the deletion on B", || day_on_b() == day);
    // Every device has it, so the relay keeps it no longer.
    wait_for("the empty feed", || {
        cloud_a.sync_now().unwrap();
        cloud_b.sync_now().unwrap();
        cloud_a.account().unwrap().used_bytes == 0
    });
    cloud_b.stop();

    // B as a build without the column left it, updated since.
    Connection::open(&path_b)
        .unwrap()
        .execute_batch(
            "UPDATE sync_state SET value = '0' WHERE key = 'capture_changes';
             UPDATE assets SET deleted_on = NULL;
             UPDATE sync_state SET value = '1' WHERE key = 'capture_changes';
             DELETE FROM sync_state WHERE key = 'asset_dates_read';",
        )
        .unwrap();
    assert_eq!(day_on_b(), Some(None));
    drop(SyncEngine::open(&path_b).unwrap());
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &token_b).unwrap();
    wait_for("the day on B", || day_on_b() == day);

    // It asked once: after settling, nothing moves any more.
    std::thread::sleep(Duration::from_secs(3));
    for cloud in [&cloud_a, &cloud_b] {
        let quiet = cloud.sync_now().unwrap();
        assert_eq!((quiet.sent, quiet.received), (0, 0), "{quiet:?}");
    }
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
    let aside = relay.aside();
    let recovery = keep(&aside, &[&a]);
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
    let joined = restore(&aside, &cloud_b, &recovery).unwrap();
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
    let aside = relay.aside();
    let missing = restore(&aside, &cloud_b, &relay::recovery::generate())
        .err()
        .unwrap();
    assert_eq!(missing.code, ErrorCode::RecoveryMissing, "{missing}");

    let recovery_key = keep(&aside, &[&a]);
    wait_for("A's key marker", || cloud_a.status().last_sync_s > 0);
    a.revoke_device("lost-device").unwrap();
    wait_for("the old copy to go", || {
        cloud_a.recovery_state().unwrap() == RecoveryState::None
    });
    let gone = restore(&aside, &cloud_b, &recovery_key).err().unwrap();
    assert_eq!(gone.code, ErrorCode::RecoveryMissing, "{gone}");

    // A new key can be made for the new group key.
    keep(&aside, &[&a]);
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

/// A phone comes back to the app: the pause after failures without a network ends at once.
#[test]
fn a_woken_device_does_not_wait_out_its_failures() {
    use std::net::{TcpListener, TcpStream};
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("woken");
    let target = relay.url.strip_prefix("http://").unwrap().to_owned();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let down = Arc::new(AtomicBool::new(false));
    let refused = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (network, failures) = (Arc::clone(&down), Arc::clone(&refused));
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            if network.load(SeqCst) {
                failures.fetch_add(1, SeqCst);
                continue;
            }
            let server = TcpStream::connect(&target).unwrap();
            for (mut from, mut to) in [
                (client.try_clone().unwrap(), server.try_clone().unwrap()),
                (server, client),
            ] {
                let network = Arc::clone(&network);
                std::thread::spawn(move || {
                    use std::io::{Read, Write};
                    let mut bytes = [0; 65536];
                    while let Ok(count @ 1..) = from.read(&mut bytes) {
                        if network.load(SeqCst) || to.write_all(&bytes[..count]).is_err() {
                            break;
                        }
                    }
                    let _ = to.shutdown(std::net::Shutdown::Both);
                    let _ = from.shutdown(std::net::Shutdown::Both);
                });
            }
        }
    });
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let cloud_b = RelayService::start(b.host_link(), &url, &relay.sign_in(&b)).unwrap();
    let pairing = cloud_a.open_pairing().unwrap();
    cloud_b.join(&pairing.code, false).unwrap();
    wait_for("the first ledger", || categories(&path_b) == categories(&path_a));

    down.store(true, SeqCst);
    // Something to pull ends the poll that is under way.
    add_record(&path_a, "Taxi");
    wait_for("the network to be missed", || !cloud_b.status().online);
    std::thread::sleep(Duration::from_secs(6));
    down.store(false, SeqCst);
    cloud_b.wake();
    let woken = Instant::now();
    add_record(&path_a, "Books");
    wait_for("the edit after waking", || categories(&path_b) == categories(&path_a));
    assert!(woken.elapsed() < Duration::from_secs(20), "{:?}", woken.elapsed());
    assert!(refused.load(SeqCst) > 0);
    cloud_a.stop();
    cloud_b.stop();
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

#[test]
fn stopping_does_not_wait_for_the_poll_of_the_pairing() {
    let (relay, [path_a, _], [a, _b], [cloud_a, cloud_b]) = synced("stop-at-once");
    let (url, gate) = gated(&relay, "GET /v1/messages");
    cloud_a.stop();
    let token = relay.sign_in(&a);
    let cloud_a = RelayService::start(a.host_link(), &url, &token).unwrap();
    // From here on every answer to a poll stays on its way.
    gate.held.store(true, SeqCst);
    let code = cloud_a.open_pairing().unwrap().code;
    let newcomer_path = ledger("stop-at-once-newcomer");
    let newcomer = service(&newcomer_path, "Newcomer");
    let cloud_n =
        RelayService::start(newcomer.host_link(), &relay.url, &relay.sign_in(&newcomer)).unwrap();
    std::thread::scope(|scope| {
        let joining = scope.spawn(|| cloud_n.join(&code, false));
        wait_for("the request to reach A", || gate.waiting.load(SeqCst));
        let began = Instant::now();
        cloud_a.stop();
        assert!(began.elapsed() < Duration::from_secs(2), "{:?}", began.elapsed());
        // The request arrives after the stop: the group key does not go out.
        gate.held.store(false, SeqCst);
        assert!(joining.join().unwrap().is_err());
    });
    assert!(newcomer.host_link().group_key().is_none());
    assert_eq!(categories(&path_a), ["Groceries"]);
    cloud_b.stop();
    cloud_n.stop();
}

#[test]
fn a_device_that_joins_right_after_a_restart_gets_its_answer() {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("join-after-restart");
    add_record(&path_a, "Groceries");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let token_b = relay.sign_in(&b);
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &token_b).unwrap();
    // B's first poll waits at the relay when the service stops.
    std::thread::sleep(Duration::from_millis(500));
    cloud_b.stop();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &token_b).unwrap();
    let code = cloud_a.open_pairing().unwrap().code;
    cloud_b.join(&code, false).unwrap();
    wait_for("A's record on B", || categories(&path_b) == ["Groceries"]);
    cloud_a.stop();
    cloud_b.stop();
}

// ----- several ledgers of one installation -----------------------------------

/// The sync of a ledger of the installation `install`.
fn service_of(path: &str, install: &str) -> P2pService {
    P2pService::start(P2pConfig {
        port: 0,
        discovery: false,
        fast_pairing_kdf: true,
        auto_exchange_interval_ms: 0,
        push_delay_ms: 0,
        install_id: Some(install.to_owned()),
        ..P2pConfig::new(path, install)
    })
    .unwrap()
}

/// A new ledger next to `first`, with a number of its own.
fn beside(first: &str, install: &str) -> String {
    let path = ledger(&format!("{install}-another"));
    let identity = device_identity(first, install).unwrap();
    describe_new_ledger(&path, "Another", &identity).unwrap();
    path
}

/// Closes ledgers of several devices at once: a stop waits for the poll of the
/// message box.
fn close<const N: usize>(open: [(P2pService, RelayService); N]) {
    std::thread::scope(|scope| {
        for (_service, cloud) in &open {
            scope.spawn(|| cloud.stop());
        }
    });
}

/// Both ledgers of two devices in the cloud, in one currency: those from
/// before profiles, then those made later. Nothing runs any more.
struct TwoLedgers {
    relay: Relay,
    first: [String; 2],
    another: [String; 2],
    keys: [Vec<u8>; 2],
    tokens: [String; 2],
}

const INSTALLS: [&str; 2] = ["laptop", "phone"];

impl TwoLedgers {
    fn new(name: &str) -> Self {
        let relay = Relay::start();
        let first = INSTALLS.map(|install| ledger(&format!("{name}-{install}")));
        let another = [0, 1].map(|at| beside(&first[at], INSTALLS[at]));
        let tokens = [0, 1].map(|at| relay.sign_in(&service_of(&first[at], INSTALLS[at])));
        let mut two = Self {
            relay,
            first,
            another,
            keys: [Vec::new(), Vec::new()],
            tokens,
        };
        let entries = ["Old life", "New life"];
        for (at, paths) in [two.first.clone(), two.another.clone()].iter().enumerate() {
            add_record(&paths[0], entries[at]);
            let (host, guest) = (two.open(&paths[0], 0), two.open(&paths[1], 1));
            let code = host.1.open_pairing().unwrap().code;
            guest.1.join(&code, false).unwrap();
            wait_for("the ledger", || categories(&paths[1]) == [entries[at]]);
            two.keys[at] = host.0.host_link().group_key().unwrap();
            close([host, guest]);
        }
        two
    }

    /// Opens a ledger of device `at`, without the key of its group; the first
    /// device starts one.
    fn open(&self, path: &str, at: usize) -> (P2pService, RelayService) {
        let service = service_of(path, INSTALLS[at]);
        if at == 0 {
            service.open_pairing().unwrap();
        }
        let cloud =
            RelayService::start(service.host_link(), &self.relay.url, &self.tokens[at]).unwrap();
        (service, cloud)
    }

    /// Opens one with its key.
    fn reopen(&self, path: &str, at: usize, key: &[u8]) -> (P2pService, RelayService) {
        let service = P2pService::start(P2pConfig {
            port: 0,
            discovery: false,
            fast_pairing_kdf: true,
            auto_exchange_interval_ms: 0,
            push_delay_ms: 0,
            install_id: Some(INSTALLS[at].to_owned()),
            group_key: Some(crypto::b64e(key)),
            ..P2pConfig::new(path, INSTALLS[at])
        })
        .unwrap();
        let cloud =
            RelayService::start(service.host_link(), &self.relay.url, &self.tokens[at]).unwrap();
        (service, cloud)
    }
}

#[test]
fn ledgers_in_one_currency_never_mix_in_the_cloud() {
    let two = TwoLedgers::new("apart");
    // One device has the first ledger open, the other the later one.
    let laptop = two.reopen(&two.first[0], 0, &two.keys[0]);
    let phone = two.reopen(&two.another[1], 1, &two.keys[1]);
    add_record(&two.first[0], "Bread");
    add_record(&two.another[1], "Taxi");
    wait_for("both to send", || {
        laptop.1.sync_now().unwrap().sent == 0 && phone.1.sync_now().unwrap().sent == 0
    });
    assert_eq!(categories(&two.first[0]), ["Bread", "Old life"]);
    assert_eq!(categories(&two.another[1]), ["New life", "Taxi"]);
    close([laptop, phone]);

    let laptop = two.reopen(&two.another[0], 0, &two.keys[1]);
    let phone = two.reopen(&two.first[1], 1, &two.keys[0]);
    wait_for("the edits made meanwhile", || {
        categories(&two.another[0]) == ["New life", "Taxi"]
            && categories(&two.first[1]) == ["Bread", "Old life"]
    });
    close([laptop, phone]);
}

/// What a build from before profiles sends: it would keep the ledger as its
/// first one.
#[test]
fn an_old_build_pairs_only_with_the_ledger_from_before_profiles() {
    use sha2::{Digest, Sha256};
    let two = TwoLedgers::new("old-build");
    let old = two.relay.aside();
    let account = old.account().unwrap().account_id;
    let salt = &Sha256::digest(format!("ledgera-relay-pair\0{account}").as_bytes())[..16];
    let is_answered = |cloud: &RelayService, with: &str| {
        let code = cloud.open_pairing().unwrap().code;
        let key = crypto::pairing_key(&code, salt, true).unwrap();
        let request = serde_json::json!({
            "t": "pair-request",
            "name": "Old",
            "proof": crypto::pairing_proof_tls(&key, "dev-aside", "ledgera-relay", &account),
        });
        old.send_message("*", &request.to_string()).unwrap();
        wait_for(with, || {
            let messages = old.messages(0, 0).unwrap();
            assert!(with != "pair-reject" || messages.iter().all(|m| !m.body.contains("accept")));
            messages.iter().any(|message| message.body.contains(with))
        });
    };
    let (_another, cloud) = two.reopen(&two.another[0], 0, &two.keys[1]);
    is_answered(&cloud, "pair-reject");
    // The notice is not gone with the next exchange.
    cloud.sync_now().unwrap();
    let error = cloud.status().last_error.unwrap();
    assert_eq!(error.code, ErrorCode::Insecure, "{error}");
    cloud.stop();
    let (_first, cloud) = two.reopen(&two.first[0], 0, &two.keys[0]);
    is_answered(&cloud, "pair-accept");
}

#[test]
fn a_revoked_device_loses_the_other_ledger_when_it_is_opened_next() {
    let two = TwoLedgers::new("revoke-both");
    let (first, cloud) = two.reopen(&two.first[0], 0, &two.keys[0]);
    let phone = first.host_link();
    let phone_id = cloud
        .account()
        .unwrap()
        .devices
        .iter()
        .find(|device| !device.current)
        .unwrap()
        .id
        .clone();
    first.revoke_device(&phone_id).unwrap();
    wait_for("the phone to be signed out", || {
        cloud.account().unwrap().devices.len() == 1
    });
    drop((phone, first, cloud));

    // The phone is let in again, into the first ledger only.
    let token = two.relay.sign_in(&service_of(&two.first[1], INSTALLS[1]));
    let old = crypto::b64e(&two.keys[1]);
    let new = follow_revokes(&two.another[0], &old, &[phone_id])
        .unwrap()
        .unwrap();
    assert_ne!(new, old);
    let (_laptop, cloud) =
        two.reopen(&two.another[0], 0, &crypto::b64d(&new).unwrap());
    add_record(&two.another[0], "Secret");
    wait_for("the edit in the cloud", || {
        cloud.sync_now().unwrap().sent == 0
    });
    // It was not signed out once more.
    assert_eq!(cloud.account().unwrap().devices.len(), 2);

    let service = P2pService::start(P2pConfig {
        port: 0,
        discovery: false,
        install_id: Some(INSTALLS[1].to_owned()),
        group_key: Some(old),
        ..P2pConfig::new(&two.another[1], INSTALLS[1])
    })
    .unwrap();
    let phone = RelayService::start(service.host_link(), &two.relay.url, &token).unwrap();
    wait_for("the phone to find itself left out", || {
        phone.status().needs_pairing
    });
    assert_eq!(categories(&two.another[1]), ["New life"]);
}

#[test]
fn an_erased_ledger_stops_everywhere_and_comes_back_by_hand() {
    let two = TwoLedgers::new("erase");
    let laptop = two.reopen(&two.another[0], 0, &two.keys[1]);
    let phone = two.reopen(&two.another[1], 1, &two.keys[1]);
    laptop.1.erase_ledger().unwrap();
    wait_for("the phone to hear", || phone.1.status().erased);
    assert!(!phone.1.status().signed_out);
    assert_eq!(categories(&two.another[1]), ["New life"]);
    close([phone]);
    // The other ledger does not notice.
    let first = two.reopen(&two.first[1], 1, &two.keys[0]);
    first.1.sync_now().unwrap();
    drop(first);

    // Both sides go on alone, then turn the cloud on again.
    add_record(&two.another[0], "Bread");
    let phone = service_of(&two.another[1], INSTALLS[1]);
    add_record(&two.another[1], "Taxi");
    drop(phone);
    drop(laptop.1);
    let resume = |at: usize| {
        let service = P2pService::start(P2pConfig {
            port: 0,
            discovery: false,
            install_id: Some(INSTALLS[at].to_owned()),
            group_key: Some(crypto::b64e(&two.keys[1])),
            ..P2pConfig::new(&two.another[at], INSTALLS[at])
        })
        .unwrap();
        let cloud =
            RelayService::resume(service.host_link(), &two.relay.url, &two.tokens[at]).unwrap();
        (service, cloud)
    };
    drop(laptop.0);
    let services = [resume(0), resume(1)];
    wait_for("the ledgers to meet", || {
        let all = ["Bread", "New life", "Taxi"];
        categories(&two.another[0]) == all && categories(&two.another[1]) == all
    });
    close(services);
}

/// The ledger of a new device and that of the account are different ones: the
/// new one gets a number, and its neighbours on the network take it as well.
#[test]
fn a_second_ledger_from_before_profiles_gets_a_number() {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("second-first");
    add_record(&path_a, "Mine");
    add_record(&path_b, "Theirs");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    wait_for("A in the cloud", || cloud_a.sync_now().unwrap().sent == 0);

    // B already has a neighbour that never saw the cloud.
    let path_c = ledger("second-first-c");
    let c = service(&path_c, "Tablet");
    let code = b.open_pairing().unwrap().code;
    c.join(&format!("127.0.0.1:{}", b.port()), &code).unwrap();
    let key = b.host_link().group_key();

    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    // The relay gives a new device only what is sent from now on.
    add_record(&path_a, "Milk");
    wait_for("B to find another group", || {
        cloud_b
            .status()
            .last_error
            .is_some_and(|error| error.code == ErrorCode::StaleDevice)
    });
    b.start_group().unwrap();
    let number = b.host_link().ledger_number();
    assert!(!number.is_empty());
    wait_for("B's own feed", || cloud_b.sync_now().is_ok());
    assert_eq!(categories(&path_a), ["Milk", "Mine"]);
    assert_eq!(categories(&path_b), ["Theirs"]);

    assert_eq!(c.host_link().ledger_number(), "");
    add_record(&path_c, "Bread");
    let results = c.sync_all().unwrap();
    assert!(results[0].error.is_none(), "{:?}", results[0].error);
    assert_eq!(c.host_link().ledger_number(), number);
    assert_eq!(b.host_link().group_key(), key);
    assert_eq!(categories(&path_b), ["Bread", "Theirs"]);
}

#[test]
fn one_recovery_key_brings_back_every_ledger() {
    let two = TwoLedgers::new("recover-all");
    let aside = two.relay.aside();
    let laptop = [
        two.reopen(&two.first[0], 0, &two.keys[0]),
        two.reopen(&two.another[0], 0, &two.keys[1]),
    ];
    let key = keep(&aside, &[&laptop[0].0, &laptop[1].0]);
    let ledgers = relay::saved_ledgers(&aside, &key, true).unwrap();
    assert_eq!(ledgers.len(), 2);

    // Another device sees whether the key is the same without knowing it.
    let ids = relay::recovery_key_ids(&aside).unwrap();
    assert_eq!(ids[0].1, ids[1].1);
    relay::save_recovery_key(&aside, &key, &[saved(&laptop[0].0)], true).unwrap();
    assert_eq!(relay::recovery_key_ids(&aside).unwrap(), ids);

    // A new key made where one of them is not known leaves that copy alone.
    let other = relay::recovery::generate();
    let only_first = [saved(&laptop[0].0)];
    assert_eq!(
        relay::save_recovery_key(&aside, &other, &only_first, true).unwrap(),
        1
    );
    let changed = relay::recovery_key_ids(&aside).unwrap();
    assert_eq!(changed.iter().filter(|id| ids.contains(id)).count(), 1);
    assert_eq!(relay::saved_ledgers(&aside, &key, true).unwrap().len(), 1);
    assert_eq!(relay::saved_ledgers(&aside, &other, true).unwrap().len(), 1);

    // The new computer takes the later ledger into a new file.
    let path = ledger("recover-all-new");
    let new = service(&path, "New");
    let later = ledgers.iter().find(|saved| !saved.ledger.is_empty()).unwrap();
    new.enter_saved(later).unwrap();
    assert_eq!(new.host_link().ledger_number(), later.ledger);
    let cloud = RelayService::start(new.host_link(), &two.relay.url, &two.relay.sign_in(&new));
    let _cloud = cloud.unwrap();
    wait_for("the entries", || categories(&path) == ["New life"]);

    relay::delete_recovery_key(&aside).unwrap();
    let gone = relay::saved_ledgers(&aside, &key, true).err().unwrap();
    assert_eq!(gone.code, ErrorCode::RecoveryMissing, "{gone}");
}

/// A server of version 0.1.1 has no requests for one ledger of an account.
#[test]
fn an_older_server_keeps_working() {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            // The whole request: closing with a part of it unread resets the connection.
            let mut reader = BufReader::new(&stream);
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") && reader.read_until(b'\n', &mut head).unwrap() > 0 {}
            let head = String::from_utf8(head).unwrap();
            let length = head
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .map_or(0, |(_, length)| length.trim().parse().unwrap());
            reader.read_exact(&mut vec![0_u8; length]).unwrap();
            let asks = |what: &str| head.starts_with(what);
            let (status, body) = if asks("GET /v1/account/key-backup?") {
                ("200 OK", r#"{"blob":"copy"}"#)
            } else if asks("POST /v1/auth/refresh ") {
                ("200 OK", r#"{"access_token":"access"}"#)
            } else {
                ("404 Not Found", "")
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let client = RelayClient::signed_in(&url, "token").unwrap();
    assert!(!client.resume_ledger("n-1").unwrap());
    assert_eq!(
        client.key_backups().unwrap(),
        [(String::new(), "copy".to_owned())]
    );
    let error = client.erase_ledger("n-1").unwrap_err();
    assert_eq!(error.code, ErrorCode::ServerOutdated, "{error}");
}

/// What the devices of the account sent, as `client` sees the feed.
fn entities(client: &RelayClient, since: i64) -> (Vec<String>, i64) {
    let page = client.pull("", since, 500, 0).unwrap();
    assert!(!page.more);
    let entities = page.changes.into_iter().map(|item| item.entity).collect();
    (entities, page.next)
}

fn packed(entities: &[String]) -> usize {
    entities
        .iter()
        .filter(|entity| entity.starts_with("key:page:"))
        .count()
}

fn single(entities: &[String]) -> usize {
    entities
        .iter()
        .filter(|entity| !entity.starts_with("key:") && !entity.starts_with("resync:"))
        .count()
}

fn add_many(path: &str, count: usize) {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(&format!(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {count})
         INSERT INTO tags (name, color) SELECT 'many ' || i, '#112233' FROM n;"
    ))
    .unwrap();
}

fn many(path: &str) -> usize {
    Connection::open(path)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM tags WHERE name LIKE 'many %'", [], |r| r.get::<_, i64>(0))
        .unwrap()
        .try_into()
        .unwrap()
}

#[test]
fn a_join_brings_the_whole_ledger_at_once_and_says_how_far_it_is() {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("whole");
    add_many(&path_a, 2500);
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    let code = cloud_a.open_pairing().unwrap().code;
    let mut shown = Vec::new();
    let joined = std::thread::scope(|scope| {
        let join = scope.spawn(|| cloud_b.join(&code, false).unwrap());
        while !join.is_finished() {
            if let Some(Some(percent)) = b.loading() {
                shown.push(percent);
                // Nothing of it is in the ledger before all of it is.
                assert!([0, 2500].contains(&many(&path_b)));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        join.join().unwrap()
    });
    assert_eq!((many(&path_b), joined.unfinished), (2500, false));
    assert!(joined.received >= 2500);
    assert_eq!(b.loading(), None);
    assert!(shown.is_sorted() && shown.first() < shown.last(), "{shown:?}");
    // What came is not sent back.
    assert!(cloud_b.sync_now().unwrap().sent < 50);
    // And later edits go both ways as before.
    add_record(&path_a, "Groceries");
    add_record(&path_b, "Taxi");
    wait_for("later edits", || {
        categories(&path_a) == ["Groceries", "Taxi"] && categories(&path_b) == ["Groceries", "Taxi"]
    });
}

/// A device of an earlier build skips packed pages, so none may bring it
/// something new.
#[test]
fn a_third_device_gets_everything_one_by_one() {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("third");
    let third = relay.aside();
    add_record(&path_a, "Before");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    wait_for("the first upload", || cloud_a.status().sent > 0);
    let (first, place) = entities(&third, 0);
    assert_eq!(packed(&first), 0);
    assert!(single(&first) > 0);

    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    let code = cloud_a.open_pairing().unwrap().code;
    assert!(!cloud_b.join(&code, false).unwrap().unfinished);
    assert_eq!(categories(&path_b), ["Before"]);
    add_record(&path_a, "After");
    wait_for("the edit on B", || categories(&path_b) == ["After", "Before"]);
    // From A: the ledger for B in one page, and the new record by itself.
    let from_a: Vec<String> = third
        .pull("", place, 500, 0)
        .unwrap()
        .changes
        .into_iter()
        .filter(|item| item.author == a.device_id())
        .map(|item| item.entity)
        .collect();
    assert_eq!((packed(&from_a), single(&from_a)), (1, 1), "{from_a:?}");
}

/// A newcomer of an earlier build does not say that it reads packed pages.
#[test]
fn an_earlier_build_joins_and_gets_single_changes() {
    use sha2::{Digest, Sha256};
    let relay = Relay::start();
    let (path_a, a, _, _b) = grouped_and_new("earlier");
    add_record(&path_a, "Groceries");
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    // Alone in the account, A sends its first upload packed.
    wait_for("the first upload", || cloud_a.status().sent > 0);
    let old = relay.aside();
    let account = old.account().unwrap().account_id;
    let salt = &Sha256::digest(format!("ledgera-relay-pair\0{account}").as_bytes())[..16];
    let key = crypto::pairing_key(&cloud_a.open_pairing().unwrap().code, salt, true).unwrap();
    let request = serde_json::json!({
        "t": "pair-request",
        "name": "Old",
        "ledgers": true,
        "proof": crypto::pairing_proof_tls(&key, "dev-aside", "ledgera-relay", &account),
    });
    let (before, place) = entities(&old, 0);
    assert_eq!(single(&before), 0, "{before:?}");
    old.send_message("*", &request.to_string()).unwrap();
    wait_for("the ledger", || single(&entities(&old, place).0) > 0);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(packed(&entities(&old, place).0), 0);
}

#[test]
fn an_earlier_build_does_not_join_a_ledger_it_cannot_read() {
    use sha2::{Digest, Sha256};
    let relay = Relay::start();
    let (path_a, a, _, _b) = grouped_and_new("format");
    Connection::open(&path_a)
        .unwrap()
        .execute_batch(
            "INSERT INTO goals (title, target_amount_minor, currency, created_at)
                 VALUES ('Car', 1000, 'KZT', '2026-12-01');
             INSERT INTO goal_sources (goal_id, wallet_id) SELECT id, 1 FROM goals;",
        )
        .unwrap();
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let old = relay.aside();
    let account = old.account().unwrap().account_id;
    let salt = &Sha256::digest(format!("ledgera-relay-pair\0{account}").as_bytes())[..16];
    let key = crypto::pairing_key(&cloud_a.open_pairing().unwrap().code, salt, true).unwrap();
    let request = serde_json::json!({
        "t": "pair-request",
        "name": "Old",
        "ledgers": true,
        "packed": true,
        "proof": crypto::pairing_proof_tls(&key, "dev-aside", "ledgera-relay", &account),
    });
    old.send_message("*", &request.to_string()).unwrap();
    wait_for("the refusal", || {
        cloud_a.status().last_error.is_some_and(|error| error.code == ErrorCode::Insecure)
    });
}

#[test]
fn a_cancelled_load_leaves_everything_as_it_was() {
    for replace in [false, true] {
        let relay = Relay::start();
        let (path_a, a, path_b, b) = grouped_and_new(&format!("cancel-{replace}"));
        add_many(&path_a, 2500);
        add_record(&path_b, "Own");
        let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
        let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
        let code = cloud_a.open_pairing().unwrap().code;
        let error = std::thread::scope(|scope| {
            let join = scope.spawn(|| cloud_b.join(&code, replace).unwrap_err());
            while !join.is_finished() && b.loading().is_none() {
                std::thread::sleep(Duration::from_millis(1));
            }
            b.cancel_load();
            join.join().unwrap()
        });
        assert_eq!(error.code, ErrorCode::LoadCancelled, "{error}");
        assert_eq!((many(&path_b), categories(&path_b)), (0, vec!["Own".to_owned()]));
        assert!(b.host_link().group_key().is_none() && cloud_b.status().needs_pairing);

        // The person changes their mind.
        let code = cloud_a.open_pairing().unwrap().code;
        assert!(!cloud_b.join(&code, replace).unwrap().unfinished);
        wait_for("the ledger", || many(&path_b) == 2500);
        assert_eq!(categories(&path_b).len(), usize::from(!replace));
    }
}

/// All packed pages may wait on the relay already and come in one answer: that
/// is a load like any other, with its percent.
#[test]
fn a_load_that_comes_in_one_answer_shows_its_percent() {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("one-answer");
    add_many(&path_a, 2500);
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    wait_for("the first upload", || cloud_a.status().sent > 2500);
    let (gate_url, gate) = gated(&relay, "POST /v1/messages ");
    // B begins to read only when all of it is there.
    gate.held.store(true, SeqCst);
    let cloud_b = RelayService::start(b.host_link(), &gate_url, &relay.sign_in(&b)).unwrap();
    let code = cloud_a.open_pairing().unwrap().code;
    let before = cloud_a.status().sent;
    let mut percents = std::collections::BTreeSet::new();
    std::thread::scope(|scope| {
        let join = scope.spawn(|| cloud_b.join(&code, false).unwrap());
        wait_for("the second upload", || cloud_a.status().sent >= before + 2500);
        gate.held.store(false, SeqCst);
        while !join.is_finished() {
            percents.extend(b.loading().flatten());
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!join.join().unwrap().unfinished);
    });
    assert_eq!(many(&path_b), 2500);
    assert!(percents.len() > 5, "{percents:?}");
}

/// The host goes away in the middle: nothing half-loaded stays on the screen,
/// and the ledger arrives when the host is back.
#[test]
fn a_load_that_breaks_off_goes_on_by_itself() {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("breaks");
    add_many(&path_a, 2500);
    let (gate_url, gate) = gated(&relay, "POST /v1/changes ");
    let token_a = relay.sign_in(&a);
    let cloud_a = RelayService::start(a.host_link(), &gate_url, &token_a).unwrap();
    wait_for("the first upload", || cloud_a.status().sent > 2500);
    let token_b = relay.sign_in(&b);
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &token_b).unwrap();
    let code = cloud_a.open_pairing().unwrap().code;
    gate.held.store(true, SeqCst);
    std::thread::scope(|scope| {
        let join = scope.spawn(|| cloud_b.join(&code, false).unwrap());
        // The relay has the first page, and A does not hear of it.
        wait_for("the first page on B", || {
            b.loading().flatten().is_some_and(|percent| percent > 0)
        });
        assert_eq!(many(&path_b), 0);
        // B's service ends, as when the app is closed.
        cloud_b.stop();
        assert!(join.join().unwrap().unfinished);
    });
    assert_eq!(many(&path_b), 0);
    let _again = RelayService::start(b.host_link(), &relay.url, &token_b).unwrap();
    gate.held.store(false, SeqCst);
    wait_for("the rest", || many(&path_b) == 2500);
}

/// 30 of the 100 deletions end the first page the cloud hands on, 70 are on the next.
#[test]
fn the_copy_before_a_mass_deletion_through_the_cloud_has_every_operation() {
    let relay = Relay::start();
    let (path_a, a, path_b, b) = grouped_and_new("mass");
    for _ in 0..100 {
        add_record(&path_a, "Old");
    }
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &relay.sign_in(&a)).unwrap();
    let cloud_b = RelayService::start(b.host_link(), &relay.url, &relay.sign_in(&b)).unwrap();
    let pairing = cloud_a.open_pairing().unwrap();
    cloud_b.join(&pairing.code, false).unwrap();
    wait_for("the ledger on B", || categories(&path_b).len() == 100);
    let token = relay.sign_in(&a);
    cloud_a.stop();
    for _ in 0..170 {
        add_record(&path_a, "New");
    }
    let conn = Connection::open(&path_a).unwrap();
    conn.pragma_update(None, "foreign_keys", "ON").unwrap();
    conn.execute("DELETE FROM records WHERE category = 'Old'", [])
        .unwrap();
    let cloud_a = RelayService::start(a.host_link(), &relay.url, &token).unwrap();
    wait_for("the deletion on B", || {
        let there = categories(&path_b);
        there.len() == 170 && !there.contains(&"Old".to_owned())
    });
    let folder = std::path::Path::new(&path_b)
        .parent()
        .unwrap()
        .join("backups");
    let old: Vec<usize> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| {
            let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            let copy: serde_json::Value = serde_json::from_str(&text).unwrap();
            let records = copy["records"]
                .as_array()
                .or(copy["data"]["records"].as_array());
            let records = records.unwrap();
            records
                .iter()
                .filter(|record| record["category"] == "Old")
                .count()
        })
        .collect();
    cloud_a.stop();
    cloud_b.stop();
    assert!(old.contains(&100), "{old:?}");
}
