//! A running service reads the database many times a minute (the 0.5 s tick,
//! announcements, status polls). Those reads reuse one connection instead of
//! attaching an engine each time. Its own test binary: the attach counter is
//! process-wide.

use ledgera_engine_storage::initialize_database;
use ledgera_engine_sync::p2p::engine::SyncEngine;
use ledgera_engine_sync::p2p::{P2pConfig, P2pService};
use std::time::Duration;

#[test]
fn an_idle_service_reuses_one_connection() {
    let dir = std::env::temp_dir().join(format!("ledgera-p2p-idle-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ledger.db").to_string_lossy().into_owned();
    initialize_database(&path).unwrap();
    let a = P2pService::start(P2pConfig {
        port: 0,
        discovery: false,
        fast_pairing_kdf: true,
        auto_exchange_interval_ms: 0,
        push_delay_ms: 300,
        ..P2pConfig::new(&path, "Laptop")
    })
    .unwrap();
    a.open_pairing().unwrap();
    std::thread::sleep(Duration::from_millis(600));
    let before = SyncEngine::attach_count();
    for _ in 0..10 {
        let _ = a.status();
        let _ = a.announcement();
        let _ = a.peers();
        std::thread::sleep(Duration::from_millis(300));
    }
    let attached = SyncEngine::attach_count() - before;
    assert!(attached <= 1, "{attached} engines attached while idle");
}
