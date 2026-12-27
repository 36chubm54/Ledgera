//! Several ledgers on one computer: each has its own group, and devices
//! exchange only while both have the same ledger open.

use ledgera_engine_storage::{
    StandaloneRecordCreatePayload, create_standalone_record, describe_new_ledger, device_identity,
    initial_setup_pending, initialize_database, ledger_number,
};
use ledgera_engine_sync::{ErrorCode, OtherLedger};
use ledgera_engine_sync::p2p::{P2pConfig, P2pService, crypto, http, tls};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Duration;

/// One installation: a folder with ledgers and the id of the installation.
struct Computer {
    folder: PathBuf,
    name: &'static str,
}

impl Computer {
    fn new(test: &str, name: &'static str) -> Self {
        let folder = std::env::temp_dir().join(format!(
            "ledgera-p2p-ledgers-{test}-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Self { folder, name }
    }

    /// The ledger from before profiles.
    fn first(&self) -> String {
        let path = self.path("first.db");
        initialize_database(&path).unwrap();
        path
    }

    fn another(&self, first: &str) -> String {
        let path = self.path("another.db");
        initialize_database(&path).unwrap();
        let identity = device_identity(first, self.name).unwrap();
        describe_new_ledger(&path, "Another", &identity).unwrap();
        path
    }

    fn path(&self, file: &str) -> String {
        self.folder.join(file).to_str().unwrap().to_owned()
    }

    fn open(&self, ledger: &str, port: u16, key: Option<&str>) -> P2pService {
        P2pService::start(P2pConfig {
            port,
            discovery: false,
            fast_pairing_kdf: true,
            auto_exchange_interval_ms: 0,
            push_delay_ms: 0,
            install_id: Some(self.name.to_owned()),
            group_key: key.map(str::to_owned),
            ..P2pConfig::new(ledger, self.name)
        })
        .unwrap()
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn add_record(path: &str, category: &str) {
    create_standalone_record(
        path,
        &StandaloneRecordCreatePayload {
            record_type: "expense".to_owned(),
            date: "2026-12-01".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: category.to_owned(),
            note: String::new(),
            tags: Vec::new(),
        },
    )
    .unwrap();
}

fn categories(path: &str) -> Vec<String> {
    let conn = Connection::open(path).unwrap();
    let mut found = conn
        .prepare("SELECT category FROM records ORDER BY category")
        .unwrap();
    found
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn number(path: &str) -> String {
    ledger_number(&Connection::open(path).unwrap()).unwrap()
}

fn address(service: &P2pService) -> String {
    format!("127.0.0.1:{}", service.port())
}

#[test]
fn ledgers_in_one_currency_stay_apart_while_the_first_keeps_syncing() {
    let (home, laptop) = (
        Computer::new("apart", "home"),
        Computer::new("apart", "laptop"),
    );
    let (home_first, laptop_first) = (home.first(), laptop.first());
    let home_another = home.another(&home_first);
    add_record(&home_first, "Old life");
    add_record(&home_another, "New life");

    let host = home.open(&home_first, 0, None);
    let port = host.port();
    let guest = laptop.open(&laptop_first, 0, None);
    let pairing = host.open_pairing().unwrap();
    guest.join(&address(&host), &pairing.code).unwrap();
    assert_eq!(categories(&laptop_first), ["Old life"]);
    let first_device = host.device_id().to_owned();
    host.stop();
    drop(host);

    // The other ledger opens at the same address, as the same device.
    let host = home.open(&home_another, port, None);
    assert_eq!(host.device_id(), first_device);
    host.open_pairing().unwrap();
    add_record(&laptop_first, "Bread");
    let results = guest.sync_all().unwrap();
    let error = results[0].error.as_ref().unwrap();
    assert_eq!(error.code, ErrorCode::OtherLedger, "{error}");
    assert_eq!(categories(&home_another), ["New life"]);
    assert_eq!(categories(&laptop_first), ["Bread", "Old life"]);
    host.stop();
    drop(host);

    let _host = home.open(&home_first, port, Some(&pairing.group_key));
    let results = guest.sync_all().unwrap();
    assert_eq!(results[0].error, None);
    assert_eq!(categories(&home_first), ["Bread", "Old life"]);
    assert_eq!(number(&home_first), "");
    assert_eq!(number(&laptop_first), "");
}

#[test]
fn a_ledger_takes_the_number_of_the_group_it_joins() {
    let (home, laptop) = (
        Computer::new("number", "home"),
        Computer::new("number", "laptop"),
    );
    let home_another = home.another(&home.first());
    let laptop_first = laptop.first();
    let laptop_another = laptop.another(&laptop_first);
    add_record(&home_another, "New life");
    assert_ne!(number(&home_another), number(&laptop_another));

    let host = home.open(&home_another, 0, None);
    let guest = laptop.open(&laptop_another, 0, None);
    let code = host.open_pairing().unwrap().code;
    guest.join(&address(&host), &code).unwrap();
    assert_eq!(number(&laptop_another), number(&home_another));
    assert_eq!(categories(&laptop_another), ["New life"]);
    add_record(&laptop_another, "Bread");
    assert_eq!(guest.sync_all().unwrap()[0].error, None);
    assert_eq!(categories(&home_another), ["Bread", "New life"]);
    guest.stop();
    drop(guest);

    // From a ledger with no number to one with it, and back.
    let guest = laptop.open(&laptop_first, 0, None);
    let code = host.open_pairing().unwrap().code;
    guest.join(&address(&host), &code).unwrap();
    assert_eq!(number(&laptop_first), number(&home_another));
}

/// Even while the group has no entries yet and its currency is the default one.
#[test]
fn a_new_ledger_that_joined_a_group_has_nothing_to_ask() {
    let (home, laptop) = (
        Computer::new("setup", "home"),
        Computer::new("setup", "laptop"),
    );
    let (home_first, laptop_first) = (home.first(), laptop.first());
    let host = home.open(&home_first, 0, None);
    let guest = laptop.open(&laptop_first, 0, None);
    assert!(initial_setup_pending(&laptop_first).unwrap());
    let code = host.open_pairing().unwrap().code;
    guest.join(&address(&host), &code).unwrap();
    assert!(!initial_setup_pending(&laptop_first).unwrap());
    assert!(initial_setup_pending(&home_first).unwrap());
}

/// What a build from before profiles sends: no word about ledgers.
fn old_build_pairs(address: &str) -> (u16, Value) {
    let dial = tls::Dial::new(None);
    let body = json!({"device_id": "old", "name": "Old", "proof": "x", "cert": "y"});
    let response = http::send_tls(
        address,
        "POST",
        "/v1/pair",
        &[],
        body.to_string().as_bytes(),
        Duration::from_secs(5),
        &dial,
    )
    .unwrap();
    (
        response.status,
        serde_json::from_slice(&response.body).unwrap(),
    )
}

#[test]
fn an_old_build_joins_only_the_ledger_from_before_profiles() {
    let home = Computer::new("old", "home");
    let first = home.first();
    let another = home.another(&first);

    let host = home.open(&another, 0, None);
    let code = host.open_pairing().unwrap().code;
    // More often than a code may be guessed: a refusal spends no attempt.
    for _ in 0..8 {
        let (status, answer) = old_build_pairs(&address(&host));
        assert_eq!((status, &answer["code"]), (409, &json!("insecure")));
    }
    let laptop = Computer::new("old", "laptop");
    let guest = laptop.open(&laptop.first(), 0, None);
    guest.join(&address(&host), &code).unwrap();
    host.stop();
    drop(host);

    let host = home.open(&first, 0, None);
    host.open_pairing().unwrap();
    // As before profiles: only the made-up proof is wrong.
    let (status, answer) = old_build_pairs(&address(&host));
    assert_eq!((status, &answer["code"]), (403, &json!("wrong_code")));
}

/// Two ledgers of one installation in one group would take each other's
/// changes for their own.
#[test]
fn a_group_is_joined_by_one_ledger_of_an_installation() {
    let (home, laptop) = (
        Computer::new("elsewhere", "home"),
        Computer::new("elsewhere", "laptop"),
    );
    let host = home.open(&home.another(&home.first()), 0, None);
    let guest = laptop.open(&laptop.first(), 0, None);
    let code = host.open_pairing().unwrap().code;
    let key = guest.join(&address(&host), &code).unwrap().group_key;
    let guest_first = laptop.path("first.db");
    guest.stop();
    drop(guest);

    let guest = laptop.open(&laptop.another(&guest_first), 0, None);
    guest.know_others(vec![OtherLedger {
        id: "main".to_owned(),
        number: number(&guest_first),
        group_key: Some(crypto::b64d(&key).unwrap()),
    }]);
    let code = host.open_pairing().unwrap().code;
    let error = guest.join(&address(&host), &code).err().unwrap();
    assert_eq!(error.code, ErrorCode::LedgerElsewhere, "{error}");
    assert_eq!(guest.elsewhere().as_deref(), Some("main"));
    guest.stop();
    drop(guest);

    // The code was not spent, and the ledger in the group still gets in.
    assert!(host.status().pairing_open);
    let guest = laptop.open(&guest_first, 0, Some(&key));
    guest.join(&address(&host), "").unwrap();
}
