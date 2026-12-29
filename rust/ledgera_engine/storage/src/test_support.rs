//! Shared fixtures for storage unit tests.

use super::*;
use std::io::Read;
use rusqlite::Connection;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// A number no other test of this run gets. The clock alone is not enough: on
/// Windows two tests that start together read the same time.
pub(crate) fn unique_number() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{nanos}_{next}")
}

pub(crate) fn create_balance_test_db() -> String {
    let unique = unique_number();
    let path = std::env::temp_dir().join(format!("ledgera_storage_test_{unique}.db"));
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "
        CREATE TABLE wallets (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            currency TEXT NOT NULL,
            initial_balance REAL NOT NULL DEFAULT 0,
            initial_balance_minor INTEGER DEFAULT NULL,
            system INTEGER NOT NULL DEFAULT 0,
            allow_negative INTEGER NOT NULL DEFAULT 0,
            is_active INTEGER NOT NULL DEFAULT 1
        );
        CREATE TABLE transfers (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            from_wallet_id INTEGER NOT NULL,
            to_wallet_id INTEGER NOT NULL,
            date TEXT NOT NULL,
            amount_original REAL NOT NULL,
            amount_original_minor INTEGER DEFAULT NULL,
            currency TEXT NOT NULL,
            rate_at_operation REAL NOT NULL,
            rate_at_operation_text TEXT DEFAULT NULL,
            amount_base REAL NOT NULL,
            amount_base_minor INTEGER DEFAULT NULL,
            note TEXT NOT NULL DEFAULT ''
        );
        CREATE TABLE mandatory_expenses (
            id INTEGER PRIMARY KEY,
            wallet_id INTEGER NOT NULL,
            amount_original REAL NOT NULL,
            amount_original_minor INTEGER DEFAULT NULL,
            currency TEXT NOT NULL,
            rate_at_operation REAL NOT NULL,
            rate_at_operation_text TEXT DEFAULT NULL,
            amount_base REAL NOT NULL,
            amount_base_minor INTEGER DEFAULT NULL,
            category TEXT NOT NULL,
            note TEXT NOT NULL DEFAULT '',
            period TEXT DEFAULT NULL,
            date TEXT DEFAULT NULL,
            auto_pay INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE records (
            id INTEGER PRIMARY KEY,
            type TEXT NOT NULL,
            date TEXT NOT NULL,
            wallet_id INTEGER NOT NULL,
            transfer_id INTEGER DEFAULT NULL,
            related_debt_id INTEGER DEFAULT NULL,
            amount_original REAL NOT NULL DEFAULT 0,
            amount_original_minor INTEGER DEFAULT NULL,
            currency TEXT NOT NULL DEFAULT 'KZT',
            rate_at_operation REAL NOT NULL DEFAULT 1,
            rate_at_operation_text TEXT DEFAULT NULL,
            amount_base REAL NOT NULL,
            amount_base_minor INTEGER DEFAULT NULL,
            category TEXT NOT NULL DEFAULT '',
            note TEXT NOT NULL DEFAULT '',
            period TEXT DEFAULT NULL
        );
        CREATE TABLE tags (
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            color TEXT NOT NULL DEFAULT '',
            usage_count INTEGER NOT NULL DEFAULT 0,
            last_used_at TEXT DEFAULT NULL
        );
        CREATE TABLE record_tags (
            record_id INTEGER NOT NULL,
            tag_id INTEGER NOT NULL
        );
        CREATE TABLE debts (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            contact_name TEXT NOT NULL,
            kind TEXT NOT NULL,
            total_amount_minor INTEGER NOT NULL,
            remaining_amount_minor INTEGER NOT NULL,
            currency TEXT NOT NULL,
            interest_rate REAL NOT NULL DEFAULT 0,
            status TEXT NOT NULL,
            created_at TEXT NOT NULL,
            closed_at TEXT
        );
        CREATE TABLE debt_payments (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            debt_id INTEGER NOT NULL,
            record_id INTEGER,
            operation_type TEXT NOT NULL,
            principal_paid_minor INTEGER NOT NULL,
            is_write_off INTEGER NOT NULL DEFAULT 0,
            payment_date TEXT NOT NULL
        );
        CREATE TABLE budgets (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            category TEXT NOT NULL,
            start_date TEXT NOT NULL,
            end_date TEXT NOT NULL,
            limit_base REAL NOT NULL,
            limit_base_minor INTEGER NOT NULL,
            include_mandatory INTEGER NOT NULL DEFAULT 0,
            scope_type TEXT NOT NULL DEFAULT 'category',
            scope_value TEXT NOT NULL DEFAULT ''
        );
        CREATE TABLE currency_rates (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            base_currency TEXT NOT NULL,
            currency TEXT NOT NULL,
            rate REAL NOT NULL,
            rate_text TEXT NOT NULL,
            effective_date TEXT NOT NULL,
            source TEXT NOT NULL DEFAULT 'manual',
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(base_currency, currency, effective_date)
        );
        ",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO wallets (
            id, name, currency, initial_balance, initial_balance_minor, system, allow_negative, is_active
         ) VALUES (1, 'Cash', 'KZT', 1000.0, 100000, 1, 0, 1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO wallets (
            id, name, currency, initial_balance, initial_balance_minor, system, allow_negative, is_active
         ) VALUES (2, 'Card', 'KZT', 500.0, 50000, 0, 1, 1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO wallets (
            id, name, currency, initial_balance, initial_balance_minor, system, allow_negative, is_active
         ) VALUES (3, 'Inactive', 'KZT', 999.0, 99900, 0, 0, 0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO transfers (
            id, from_wallet_id, to_wallet_id, date, amount_original, amount_original_minor,
            currency, rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor, note
         ) VALUES (
            1, 1, 2, '2026-01-04', 300.0, 30000,
            'KZT', 1.0, '1.000000', 300.0, 30000, 'Move to card'
         )",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO mandatory_expenses (
            id, wallet_id, amount_original, amount_original_minor, currency,
            rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor,
            category, note, period, date, auto_pay
         ) VALUES (
            1, 1, 40.0, 4000, 'KZT',
            1.0, '1.000000', 40.0, 4000,
            'Rent', 'Monthly rent', 'monthly', '2026-01-15', 1
         )",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO records (id, type, date, wallet_id, transfer_id, amount_original, amount_original_minor, amount_base, amount_base_minor, category, note)
         VALUES (1, 'income', '2026-01-01', 1, NULL, 200.0, 20000, 200.0, 20000, 'Salary', 'January')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO records (id, type, date, wallet_id, transfer_id, amount_original, amount_original_minor, amount_base, amount_base_minor, category, note)
         VALUES (2, 'expense', '2026-01-02', 1, NULL, 50.0, 5000, 50.0, 5000, 'Food', 'Groceries')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO records (id, type, date, wallet_id, transfer_id, amount_original, amount_original_minor, amount_base, amount_base_minor, category, note)
         VALUES (3, 'mandatory_expense', '2026-01-03', 2, NULL, 25.0, 2500, 25.0, 2500, 'Rent', 'Monthly')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO records (id, type, date, wallet_id, transfer_id, amount_original, amount_original_minor, amount_base, amount_base_minor)
         VALUES (4, 'expense', '2026-01-04', 1, 1, 300.0, 30000, 300.0, 30000)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO records (id, type, date, wallet_id, transfer_id, amount_original, amount_original_minor, amount_base, amount_base_minor)
         VALUES (5, 'income', '2026-01-04', 2, 1, 300.0, 30000, 300.0, 30000)",
        [],
    )
    .unwrap();
    conn.execute("INSERT INTO tags (id, name) VALUES (1, 'food')", [])
        .unwrap();
    conn.execute(
        "INSERT INTO record_tags (record_id, tag_id) VALUES (2, 1)",
        [],
    )
    .unwrap();
    path.to_string_lossy().into_owned()
}

pub(crate) fn temp_test_path(prefix: &str, extension: &str) -> PathBuf {
    let unique = unique_number();
    std::env::temp_dir().join(format!("{prefix}_{unique}.{extension}"))
}

pub(crate) fn insert_test_debt(conn: &Connection, debt_id: i64, contact_name: &str) {
    conn.execute(
        "INSERT INTO debts (
            id, contact_name, kind, total_amount_minor, remaining_amount_minor,
            currency, interest_rate, status, created_at
         )
         VALUES (?1, ?2, 'debt', 10000, 5000, 'KZT', 0.0, 'open', '2026-01-05')",
        (debt_id, contact_name),
    )
    .unwrap();
}

pub(crate) fn insert_test_debt_record_payment(
    conn: &Connection,
    debt_id: i64,
    record_id: i64,
    payment_id: i64,
    note: &str,
) {
    conn.execute(
        "INSERT INTO records (
            id, type, date, wallet_id, related_debt_id,
            amount_original, amount_original_minor, currency,
            rate_at_operation, rate_at_operation_text,
            amount_base, amount_base_minor, category, note
         )
         VALUES (
            ?1, 'income', '2026-01-05', 1, ?2,
            100.0, 10000, 'KZT', 1.0, '1.000000',
            100.0, 10000, 'Debt', ?3
         )",
        (record_id, debt_id, note),
    )
    .unwrap();
    conn.execute(
        "INSERT INTO debt_payments (
            id, debt_id, record_id, operation_type,
            principal_paid_minor, is_write_off, payment_date
         )
         VALUES (?1, ?2, ?3, 'create', 10000, 0, '2026-01-05')",
        (payment_id, debt_id, record_id),
    )
    .unwrap();
}

pub(crate) fn insert_test_debt_opening_record(
    conn: &Connection,
    debt_id: i64,
    record_id: i64,
    note: &str,
) {
    conn.execute(
        "INSERT INTO records (
            id, type, date, wallet_id, related_debt_id,
            amount_original, amount_original_minor, currency,
            rate_at_operation, rate_at_operation_text,
            amount_base, amount_base_minor, category, note
         )
         VALUES (
            ?1, 'income', '2026-01-05', 1, ?2,
            100.0, 10000, 'KZT', 1.0, '1.000000',
            100.0, 10000, 'Debt', ?3
         )",
        (record_id, debt_id, note),
    )
    .unwrap();
}

pub(crate) fn remove_test_db(path: &str) {
    let _ = fs::remove_file(PathBuf::from(path));
}

pub(crate) fn write_operation_xlsx_fixture(path: &std::path::Path, rows: &[Vec<&str>]) {
    let mut worksheet = StyledWorksheet::new_records_sheet(
        "Data",
        &OPERATION_TABULAR_HEADERS,
        &OPERATION_XLSX_AMOUNT_COLUMNS,
        &OPERATION_XLSX_INTEGER_COLUMNS,
    )
    .unwrap();
    for row in rows {
        let mut values = row
            .iter()
            .map(|value| value.to_string())
            .collect::<Vec<_>>();
        if values.len() == 14 {
            values.insert(11, String::new());
            values.insert(12, String::new());
        }
        worksheet.append_row(&values).unwrap();
    }
    worksheet.save(path.to_str().unwrap()).unwrap();
}

pub(crate) fn write_mandatory_xlsx_fixture(path: &std::path::Path, rows: &[Vec<&str>]) {
    let mut worksheet = StyledWorksheet::new_records_sheet(
        "Mandatory",
        &MANDATORY_TABULAR_HEADERS,
        &MANDATORY_XLSX_AMOUNT_COLUMNS,
        &MANDATORY_XLSX_INTEGER_COLUMNS,
    )
    .unwrap();
    for row in rows {
        worksheet
            .append_row(
                &row.iter()
                    .map(|value| value.to_string())
                    .collect::<Vec<_>>(),
            )
            .unwrap();
    }
    worksheet.save(path.to_str().unwrap()).unwrap();
}

pub(crate) fn xlsx_entry_text(path: &std::path::Path, entry_name: &str) -> String {
    let file = fs::File::open(path).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let mut entry = archive.by_name(entry_name).unwrap();
    let mut text = String::new();
    entry.read_to_string(&mut text).unwrap();
    text
}

pub(crate) fn standalone_payload(date: &str, wallet_id: i64, note: &str) -> StandaloneRecordUpdatePayload {
    StandaloneRecordUpdatePayload {
        record_type: "expense".to_owned(),
        date: date.to_owned(),
        wallet_id,
        amount_original: "10".to_owned(),
        currency: "KZT".to_owned(),
        rate_at_operation: "1".to_owned(),
        amount_base: "10".to_owned(),
        category: "Food".to_owned(),
        note: note.to_owned(),
        tags: vec![],
    }
}

pub(crate) fn standalone_create_payload(
    date: &str,
    wallet_id: i64,
    note: &str,
) -> StandaloneRecordCreatePayload {
    let update = standalone_payload(date, wallet_id, note);
    StandaloneRecordCreatePayload {
        record_type: update.record_type,
        date: update.date,
        wallet_id: update.wallet_id,
        amount_original: update.amount_original,
        currency: update.currency,
        rate_at_operation: update.rate_at_operation,
        amount_base: update.amount_base,
        category: update.category,
        note: update.note,
        tags: update.tags,
    }
}

pub(crate) fn wallet_series_test_db(name: &str) -> String {
    let unique = unique_number();
    let path = std::env::temp_dir().join(format!("ledgera_wallet_series_{name}_{unique}.db"));
    let db_path = path.to_string_lossy().into_owned();
    initialize_database(&db_path).unwrap();
    db_path
}

pub(crate) fn insert_series_wallet(db_path: &str, id: i64, currency: &str, initial: f64, active: bool) {
    Connection::open(db_path)
        .unwrap()
        .execute(
            "INSERT INTO wallets (id, name, currency, initial_balance, initial_balance_minor, is_active)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            (
                id,
                format!("Series wallet {id}"),
                currency,
                initial,
                (initial * 100.0).round() as i64,
                i64::from(active),
            ),
        )
        .unwrap();
}

pub(crate) fn insert_series_record(
    db_path: &str,
    wallet_id: i64,
    record_type: &str,
    date: &str,
    amount: f64,
    currency: &str,
) {
    Connection::open(db_path)
        .unwrap()
        .execute(
            "INSERT INTO records (
                type, date, wallet_id, amount_original, amount_original_minor, currency,
                rate_at_operation, amount_base, amount_base_minor, category
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?4, ?5, 'Test')",
            (
                record_type,
                date,
                wallet_id,
                amount,
                (amount * 100.0).round() as i64,
                currency,
            ),
        )
        .unwrap();
}

pub(crate) fn series_for(rows: &[WalletBalanceSeriesRow], wallet_id: i64) -> &WalletBalanceSeriesRow {
    rows.iter()
        .find(|row| row.wallet_id == wallet_id)
        .expect("wallet series row")
}

pub(crate) fn usd_wallets_test_db(initial_usd: &str) -> (String, i64, i64) {
    let unique = unique_number();
    let path = std::env::temp_dir().join(format!("ledgera_usd_wallets_test_{unique}.db"));
    let db_path = path.to_string_lossy().into_owned();
    initialize_database(&db_path).unwrap();
    upsert_currency_rate(
        &db_path,
        &CurrencyRatePayload {
            base_currency: "KZT".to_owned(),
            currency: "USD".to_owned(),
            rate: "500".to_owned(),
            effective_date: "2026-01-01".to_owned(),
            source: "test".to_owned(),
        },
    )
    .unwrap();
    let mut ids = Vec::new();
    for name in ["USD one", "USD two"] {
        let wallet = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: name.to_owned(),
                currency: "USD".to_owned(),
                initial_balance: initial_usd.to_owned(),
                allow_negative: false,
            },
        )
        .unwrap();
        ids.push(wallet.id);
    }
    (db_path, ids[0], ids[1])
}

pub(crate) fn transfer_record_base_minors(db_path: &str, transfer_id: i64) -> Vec<(String, i64, String)> {
    let conn = Connection::open(db_path).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT type, amount_base_minor, rate_at_operation_text
             FROM records WHERE transfer_id = ?1 ORDER BY type",
        )
        .unwrap();
    stmt.query_map([transfer_id], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?))
    })
    .unwrap()
    .collect::<Result<Vec<_>, _>>()
    .unwrap()
}
