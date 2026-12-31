//! How long a new device takes to load a ledger through the cloud, on made-up
//! data, with a relay in this process behind a line with a delay:
//! `cargo run --release -p ledgera_engine_sync --example first_cloud_sync -- 10000 [rtt ms] [Mbit/s]`.

use ledgera_engine_sync::p2p::{P2pConfig, P2pService};
use ledgera_engine_sync::relay::{self, RelayService};
use ledgera_relay::{Config, MailConfig};
use rusqlite::Connection;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const EMAIL: &str = "me@example.com";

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

/// One way of a connection: everything arrives `delay` later, no faster than
/// `rate` bytes a second.
fn carry(mut from: TcpStream, mut to: TcpStream, delay: Duration, rate: f64, moved: Arc<AtomicU64>) {
    let (sender, receiver) = mpsc::channel::<(Instant, Vec<u8>)>();
    std::thread::spawn(move || {
        for (due, bytes) in receiver {
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            if to.write_all(&bytes).is_err() {
                break;
            }
        }
        let _ = to.shutdown(Shutdown::Both);
    });
    let mut free = Instant::now();
    let mut buffer = [0_u8; 16 * 1024];
    while let Ok(count @ 1..) = from.read(&mut buffer) {
        moved.fetch_add(count as u64, Ordering::Relaxed);
        free = free.max(Instant::now()) + Duration::from_secs_f64(count as f64 / rate);
        if sender.send((free + delay, buffer[..count].to_vec())).is_err() {
            break;
        }
    }
}

/// The relay at `target` as seen from far away. Returns its address and the
/// bytes that went over the line.
fn far_away(target: String, rtt: Duration, rate: f64) -> (String, Arc<AtomicU64>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let moved = Arc::new(AtomicU64::new(0));
    let count = Arc::clone(&moved);
    std::thread::spawn(move || {
        for near in listener.incoming().flatten() {
            let far = TcpStream::connect(&target).unwrap();
            near.set_nodelay(true).unwrap();
            far.set_nodelay(true).unwrap();
            for (from, to) in [(&near, &far), (&far, &near)] {
                let (from, to) = (from.try_clone().unwrap(), to.try_clone().unwrap());
                let count = Arc::clone(&count);
                std::thread::spawn(move || carry(from, to, rtt / 2, rate, count));
            }
        }
    });
    (address, moved)
}

fn count(path: &str) -> i64 {
    Connection::open(path)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM records", [], |row| row.get(0))
        .unwrap()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let records = args.next().map_or(10_000, |text| text.parse().unwrap());
    let rtt = Duration::from_millis(args.next().map_or(60, |text| text.parse().unwrap()));
    let mbit: f64 = args.next().map_or(20.0, |text| text.parse().unwrap());
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let relay_dir = std::path::PathBuf::from(ledger("relay")).with_file_name("relay.db");
    let (state, app) = ledgera_relay::build(Config {
        db_path: relay_dir.to_string_lossy().into_owned(),
        mail: MailConfig::Memory,
        allowed_emails: vec![EMAIL.into()],
        code_resend_s: 0,
        ..Config::default()
    })
    .unwrap();
    let listener = runtime
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .unwrap();
    let target = listener.local_addr().unwrap().to_string();
    runtime.spawn(async move {
        let app = app.into_make_service_with_connect_info::<std::net::SocketAddr>();
        axum::serve(listener, app).await.unwrap();
    });
    let (url, moved) = far_away(target, rtt, mbit * 125_000.0);
    let cloud = |service: &P2pService| {
        relay::request_code(&url, EMAIL).unwrap();
        let code = state.mailer.sent().last().unwrap().1.clone();
        let link = service.host_link();
        let signed = relay::sign_in(&url, EMAIL, &code, link.device_id(), link.device_name());
        RelayService::start(link, &url, &signed.unwrap().device_token).unwrap()
    };

    let (full, empty) = (ledger("full"), ledger("empty"));
    seed(&full, records);
    let host = service(&full, "Laptop");
    host.start_group().unwrap();
    let started = Instant::now();
    let host_cloud = cloud(&host);
    while host_cloud.status().sent == 0 {
        std::thread::sleep(Duration::from_millis(20));
    }
    println!(
        "first upload of {records} operations: {:.2} s, {} KB",
        started.elapsed().as_secs_f64(),
        moved.swap(0, Ordering::Relaxed) / 1024
    );

    let guest = service(&empty, "Phone");
    let guest_cloud = cloud(&guest);
    let code = host_cloud.open_pairing().unwrap().code;
    moved.store(0, Ordering::Relaxed);
    let started = Instant::now();
    std::thread::scope(|scope| {
        let work = scope.spawn(|| guest_cloud.join(&code, false).unwrap());
        let mut shown = None;
        while !work.is_finished() {
            if let Some(percent) = guest.loading().flatten()
                && Some(percent) != shown
            {
                println!("  {:.2} s: {percent} %", started.elapsed().as_secs_f64());
                shown = Some(percent);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        work.join().unwrap()
    });
    let joined = started.elapsed().as_secs_f64();
    while count(&empty) < records {
        std::thread::sleep(Duration::from_millis(20));
    }
    println!(
        "{records} operations, {} ms, {mbit} Mbit/s: join returned after {joined:.2} s, all here after {:.2} s, {} KB",
        rtt.as_millis(),
        started.elapsed().as_secs_f64(),
        moved.load(Ordering::Relaxed) / 1024
    );
    assert_eq!(count(&full), count(&empty));
    guest_cloud.stop();
    host_cloud.stop();
    guest.stop();
    host.stop();
}
