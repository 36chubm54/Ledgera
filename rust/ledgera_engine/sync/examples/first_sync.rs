//! How long an empty device takes to load a ledger, on made-up data:
//! `cargo run --release -p ledgera_engine_sync --example first_sync -- 10000 [edited]`.
//! `edited`: the wallets and debts were edited after the operations, so they
//! come last in the journal.

use ledgera_engine_sync::p2p::ask::Want;
use ledgera_engine_sync::p2p::{AskProgress, P2pConfig, P2pService, SyncEngine};
use rusqlite::Connection;
use std::time::Instant;

fn ledger(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("ledgera-first-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ledger.db").to_string_lossy().into_owned();
    ledgera_engine_storage::initialize_database(&path).unwrap();
    path
}

fn seed(path: &str, records: i64) {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch("BEGIN").unwrap();
    for index in 0..6 {
        conn.execute(
            "INSERT INTO wallets (name, currency) VALUES (?1, 'KZT')",
            [format!("Wallet {index}")],
        )
        .unwrap();
    }
    for index in 0..40 {
        conn.execute(
            "INSERT INTO tags (name, color) VALUES (?1, '#112233')",
            [format!("tag {index}")],
        )
        .unwrap();
    }
    for index in 0..20 {
        conn.execute(
            "INSERT INTO debts (contact_name, kind, total_amount_minor, remaining_amount_minor,
                currency, status, created_at)
             VALUES (?1, 'debt', 10000000, 10000000, 'KZT', 'open', '2024-01-01')",
            [format!("Person {index}")],
        )
        .unwrap();
    }
    for index in 0..records {
        let date = format!("20{:02}-{:02}-{:02}", 20 + index * 6 / records, index % 12 + 1, index % 28 + 1);
        conn.execute(
            "INSERT INTO records (type, date, wallet_id, amount_original, amount_original_minor,
                currency, rate_at_operation, rate_at_operation_text, amount_base,
                amount_base_minor, category, note)
             VALUES (?1, ?2, ?3, 1250.5, 125050, 'KZT', 1, '1', 1250.5, 125050, ?4, ?5)",
            (
                if index % 5 == 0 { "income" } else { "expense" },
                &date,
                index % 6 + 2,
                format!("Category {}", index % 25),
                format!("Purchase number {index}"),
            ),
        )
        .unwrap();
        let id = conn.last_insert_rowid();
        if index % 2 == 0 {
            conn.execute(
                "INSERT INTO record_tags (record_id, tag_id) VALUES (?1, ?2)",
                (id, index % 40 + 1),
            )
            .unwrap();
        }
        if index % 50 == 0 {
            conn.execute(
                "INSERT INTO debt_payments (debt_id, record_id, operation_type,
                    principal_paid_minor, payment_date)
                 VALUES (?1, ?2, 'debt_repay', 1000, ?3)",
                (index % 20 + 1, id, &date),
            )
            .unwrap();
        }
    }
    conn.execute_batch("COMMIT").unwrap();
}

fn service(path: &str, name: &str) -> P2pService {
    P2pService::start(P2pConfig {
        port: 0,
        discovery: false,
        auto_exchange_interval_ms: 0,
        push_delay_ms: 0,
        ..P2pConfig::new(path, name)
    })
    .unwrap()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let records = args.next().map_or(10_000, |text| text.parse().unwrap());
    let edited = args.next().is_some();
    let (full, empty) = (ledger("full"), ledger("empty"));
    seed(&full, records);
    if edited {
        let engine = SyncEngine::open(&full).unwrap();
        engine.ingest().unwrap();
        engine
            .connection()
            .execute_batch("UPDATE wallets SET color = '#000001'; UPDATE debts SET interest_rate = 1")
            .unwrap();
    }
    let (host, guest) = (service(&full, "Laptop"), service(&empty, "Phone"));
    guest.ask_look(&format!("127.0.0.1:{}", host.port())).unwrap();
    guest.ask_start(Want::Take).unwrap();
    let asked = host.asked().unwrap().unwrap();
    host.answer_asked(&asked.id, true).unwrap();
    assert_eq!(guest.ask_progress().unwrap(), AskProgress::Allowed);
    let started = Instant::now();
    let mut halfway = 0.0;
    let joined = std::thread::scope(|scope| {
        let work = scope.spawn(|| guest.ask_finish().unwrap());
        while !work.is_finished() {
            if halfway == 0.0 && guest.loading().flatten().is_some_and(|percent| percent >= 50) {
                halfway = started.elapsed().as_secs_f64();
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        work.join().unwrap()
    });
    println!(
        "{records} operations{}: {} changes in {:.2} s, of it {halfway:.2} s to 50 %",
        if edited { ", wallets edited last" } else { "" },
        joined.received,
        started.elapsed().as_secs_f64()
    );
    let count = |path: &str| -> i64 {
        Connection::open(path)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM records", [], |row| row.get(0))
            .unwrap()
    };
    assert_eq!(count(&full), count(&empty));
    guest.stop();
    host.stop();
}
