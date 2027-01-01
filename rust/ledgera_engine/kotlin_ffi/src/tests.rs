use super::*;

impl LedgeraEngine {
    fn new(db_path: String) -> Self {
        Self::open(db_path).unwrap()
    }
}
use rusqlite::Connection;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

/// A number no other test of this run gets. The clock alone is not enough: on
/// Windows two tests that start together read the same time.
fn unique_number() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{nanos}_{next}")
}

fn money_text(value: &MoneyDto) -> String {
    format_money_minor(value.minor)
}

fn money_of(minor: i64, currency: &str) -> MoneyDto {
    MoneyDto {
        minor,
        currency: currency.to_owned(),
    }
}

fn fixture_db() -> String {
    let unique = unique_number();
    let path = std::env::temp_dir().join(format!("ledgera_kotlin_ffi_{unique}.db"));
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
        CREATE TABLE records (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            type TEXT NOT NULL,
            date TEXT NOT NULL,
            wallet_id INTEGER NOT NULL,
            transfer_id INTEGER,
            related_debt_id INTEGER DEFAULT NULL,
            amount_original REAL NOT NULL,
            amount_original_minor INTEGER DEFAULT NULL,
            currency TEXT NOT NULL,
            rate_at_operation REAL NOT NULL,
            rate_at_operation_text TEXT DEFAULT NULL,
            amount_base REAL NOT NULL,
            amount_base_minor INTEGER DEFAULT NULL,
            category TEXT NOT NULL,
            note TEXT NOT NULL DEFAULT '',
            period TEXT,
            FOREIGN KEY(wallet_id) REFERENCES wallets(id)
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
            id INTEGER PRIMARY KEY AUTOINCREMENT,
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
        CREATE TABLE tags (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE,
            color TEXT NOT NULL DEFAULT '',
            usage_count INTEGER NOT NULL DEFAULT 0,
            last_used_at TEXT NOT NULL DEFAULT ''
        );
        CREATE TABLE record_tags (
            record_id INTEGER NOT NULL,
            tag_id INTEGER NOT NULL,
            PRIMARY KEY(record_id, tag_id)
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
        INSERT INTO wallets (id, name, currency, initial_balance, initial_balance_minor, is_active)
        VALUES (1, 'Main', 'KZT', 100.0, 10000, 1);
        INSERT INTO wallets (id, name, currency, initial_balance, initial_balance_minor, is_active)
        VALUES (2, 'Savings', 'KZT', 0.0, 0, 1);
        ",
    )
    .unwrap();
    path.to_string_lossy().to_string()
}

fn audit_fixture_db() -> String {
    let unique = unique_number();
    let path = std::env::temp_dir().join(format!("ledgera_kotlin_ffi_audit_{unique}.db"));
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "
        CREATE TABLE wallets (id INTEGER PRIMARY KEY, system INTEGER NOT NULL, is_active INTEGER NOT NULL DEFAULT 1);
        CREATE TABLE transfers (
            id INTEGER PRIMARY KEY, from_wallet_id INTEGER, to_wallet_id INTEGER, date TEXT,
            amount_original REAL, currency TEXT, rate_at_operation REAL, amount_base REAL
        );
        CREATE TABLE records (
            id INTEGER PRIMARY KEY, type TEXT, date TEXT, wallet_id INTEGER, transfer_id INTEGER,
            related_debt_id INTEGER, amount_original REAL, currency TEXT,
            rate_at_operation REAL, amount_base REAL, category TEXT
        );
        CREATE TABLE mandatory_expenses (
            id INTEGER PRIMARY KEY, amount_original REAL, amount_base REAL, date TEXT, auto_pay INTEGER
        );
        CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT, usage_count INTEGER);
        CREATE TABLE record_tags (record_id INTEGER, tag_id INTEGER);
        CREATE TABLE debts (
            id INTEGER PRIMARY KEY, total_amount_minor INTEGER, remaining_amount_minor INTEGER, status TEXT
        );
        CREATE TABLE debt_payments (
            id INTEGER PRIMARY KEY, debt_id INTEGER, record_id INTEGER, operation_type TEXT,
            principal_paid_minor INTEGER, is_write_off INTEGER
        );
        CREATE TABLE assets (
            id INTEGER PRIMARY KEY, name TEXT, category TEXT, currency TEXT, is_active INTEGER, created_at TEXT
        );
        CREATE TABLE asset_snapshots (
            id INTEGER PRIMARY KEY, asset_id INTEGER, snapshot_date TEXT, value_minor INTEGER, currency TEXT
        );
        CREATE TABLE goals (
            id INTEGER PRIMARY KEY, title TEXT, target_amount_minor INTEGER, currency TEXT,
            target_date TEXT, is_completed INTEGER, created_at TEXT
        );
        INSERT INTO wallets (id, system) VALUES (1, 1), (2, 0);
        INSERT INTO transfers VALUES (1, 1, 2, '2026-03-04', 100.0, 'KZT', 1.0, 100.0);
        INSERT INTO records VALUES
            (1, 'income', '2026-03-02', 1, NULL, NULL, 200.0, 'KZT', 1.0, 200.0, 'Salary'),
            (2, 'expense', '2026-03-03', 1, NULL, NULL, 50.0, 'KZT', 1.0, 50.0, 'Food'),
            (3, 'expense', '2026-03-04', 1, 1, NULL, 100.0, 'KZT', 1.0, 100.0, 'Transfer'),
            (4, 'income', '2026-03-04', 2, 1, NULL, 100.0, 'KZT', 1.0, 100.0, 'Transfer');
        INSERT INTO mandatory_expenses VALUES (1, 75.0, 75.0, NULL, 0);
        INSERT INTO assets VALUES (1, 'Broker', 'bank', 'KZT', 1, '2026-03-01');
        INSERT INTO asset_snapshots VALUES (1, 1, '2026-03-05', 150000, 'KZT');
        INSERT INTO goals VALUES (1, 'Emergency Fund', 500000, 'KZT', '2026-12-31', 0, '2026-03-02');
        ",
    )
    .unwrap();
    path.to_string_lossy().to_string()
}

#[test]
fn engine_creates_missing_database_with_system_wallet() {
    let unique = unique_number();
    let path = std::env::temp_dir().join(format!("ledgera_kotlin_ffi_missing_{unique}.db"));
    let db_path = path.to_string_lossy().into_owned();
    fs::remove_file(&path).ok();

    let engine = LedgeraEngine::new(db_path.clone());
    let status = engine.engine_status();
    assert!(status.ok);
    assert_eq!(engine.list_wallets().unwrap().len(), 1);
    assert_eq!(engine.list_wallets().unwrap()[0].name, "Main Wallet");
    assert_eq!(
        engine
            .set_system_wallet_details("Personal wallet".to_owned(), "123.45".to_owned())
            .unwrap()
            .name,
        "Personal wallet"
    );
    assert!(
        engine
            .set_system_wallet_details("x".repeat(101), "123.45".to_owned())
            .is_err()
    );
    assert_eq!(
        engine
            .set_system_wallet_initial_balance("123.45".to_owned())
            .unwrap()
            .initial_balance,
        money_of(12345, "KZT")
    );

    fs::remove_file(path).ok();
}

#[test]
fn wallet_balance_series_change_is_last_minus_first() {
    let row = |first: i64, last: i64| ledgera_engine_storage::WalletBalanceSeriesRow {
        wallet_id: 1,
        currency: "KZT".to_owned(),
        points: vec![
            ("2026-01-01".to_owned(), first),
            ("2026-01-31".to_owned(), last),
        ],
    };
    assert_eq!(
        wallet_balance_series_to_dto(row(30, 30)).change,
        Some(money_of(0, "KZT"))
    );
    assert_eq!(
        wallet_balance_series_to_dto(row(1000, 995)).change,
        Some(money_of(-5, "KZT"))
    );
    let dto = wallet_balance_series_to_dto(row(110, 220));
    assert_eq!(dto.change, Some(money_of(110, "KZT")));
    assert_eq!(dto.balances, vec![1.1, 2.2]);
}

/// As a sync brings it to a device that never had the currency.
#[test]
fn a_wallet_without_a_rate_does_not_stop_the_screens() {
    let path = std::env::temp_dir()
        .join(format!("ledgera_kotlin_ffi_no_rate_{}.db", unique_number()));
    let db_path = path.to_string_lossy().into_owned();
    let engine = LedgeraEngine::new(db_path.clone());
    engine.list_wallets().unwrap();
    ledgera_engine_storage::open_ledger(&db_path)
        .unwrap()
        .execute(
            "INSERT INTO wallets (name, currency, initial_balance, initial_balance_minor)
             VALUES ('Travel', 'USD', 50, 5000)",
            [],
        )
        .unwrap();
    ledgera_engine_storage::open_ledger(&db_path)
        .unwrap()
        .execute(
            "INSERT INTO wallets (name, currency, initial_balance, initial_balance_minor)
             VALUES ('Empty', 'EUR', 0, 0)",
            [],
        )
        .unwrap();
    let missing = |balances: &[WalletBalanceDto]| {
        balances.iter().map(|row| row.missing_rates.join(",")).collect::<Vec<_>>()
    };
    let operations = engine
        .operations_snapshot(RecordFilterDto::default(), 30)
        .unwrap();
    assert_eq!(missing(&operations.wallet_balances), ["", "USD", ""]);
    assert_eq!(operations.wallet_balances[1].balance.minor, 0);
    let drawn = |id| operations.wallet_series.iter().any(|row| row.wallet_id == id && !row.balances.is_empty());
    assert_eq!([1, 2, 3].map(drawn), [true, false, true]);
    let settings = engine.settings_snapshot().unwrap();
    assert_eq!(missing(&settings.wallet_balances.unwrap()), ["", "USD", ""]);
    assert_eq!(engine.dashboard_snapshot().unwrap().missing_rates, ["USD"]);
    fs::remove_file(&path).ok();
}

#[test]
fn screen_snapshots_match_the_single_calls() {
    let unique = unique_number();
    let path = std::env::temp_dir().join(format!("ledgera_kotlin_ffi_snapshot_{unique}.db"));
    let db_path = path.to_string_lossy().into_owned();
    fs::remove_file(&path).ok();

    let engine = LedgeraEngine::new(db_path);
    engine
        .set_system_wallet_initial_balance("150.25".to_owned())
        .unwrap();

    let filter = RecordFilterDto::default();
    let operations = engine.operations_snapshot(filter.clone(), 30).unwrap();
    assert_eq!(operations.base_currency, engine.base_currency().unwrap());
    assert_eq!(operations.records, engine.list_records(filter).unwrap());
    assert_eq!(operations.wallets, engine.list_wallets().unwrap());
    assert_eq!(
        operations.wallet_balances,
        engine.wallet_current_balances().unwrap()
    );
    assert_eq!(
        operations.wallet_series,
        engine.wallet_balance_series(30).unwrap()
    );
    assert_eq!(
        operations.suggestions,
        Some(engine.operation_suggestions().unwrap())
    );
    assert_eq!(
        operations.tag_colors,
        Some(engine.list_tag_colors().unwrap())
    );
    assert_eq!(operations.tag_palette, engine.tag_color_palette());
    // A bad sparkline length only drops the sparklines, not the screen.
    assert!(
        engine
            .operations_snapshot(RecordFilterDto::default(), 0)
            .unwrap()
            .wallet_series
            .is_empty()
    );

    let settings = engine.settings_snapshot().unwrap();
    assert_eq!(settings.base_currency, engine.base_currency().unwrap());
    assert_eq!(settings.wallets, engine.list_wallets().unwrap());
    assert_eq!(
        settings.wallet_balances,
        Some(engine.wallet_current_balances().unwrap())
    );
    assert_eq!(
        settings.supported_currencies,
        engine.supported_currencies().unwrap()
    );
    assert_eq!(settings.currency_rates, engine.currency_rates().unwrap());
    assert_eq!(
        settings.currency_provider_definitions,
        engine.currency_provider_definitions().unwrap()
    );
    assert_eq!(
        settings.currency_provider_settings,
        engine.currency_provider_settings().unwrap()
    );
    assert_eq!(settings.wallet_color_palette, engine.wallet_color_palette());
    assert_eq!(settings.wallet_icon_catalog, engine.wallet_icon_catalog());

    fs::remove_file(path).ok();
}

/// The app reloads a screen when the revision moves, so a read that moved
/// it would reload that screen forever.
#[test]
fn reading_the_screens_leaves_the_ledger_revision_alone() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    let read_every_screen = || {
        engine
            .operations_snapshot(RecordFilterDto::default(), 30)
            .unwrap();
        engine.settings_snapshot().unwrap();
        engine.dashboard_snapshot().unwrap();
        engine.list_debts().unwrap();
        engine.list_mandatory_templates().unwrap();
        engine
            .pending_mandatory_payments("2026-06-15".to_owned())
            .unwrap();
        engine.list_budgets().unwrap();
        engine.list_budget_results(None).unwrap();
        engine
            .distribution_freeze_closed_months("2026-02".to_owned())
            .unwrap();
        engine.distribution_items(true).unwrap();
        engine
            .distribution_history("2026-01".to_owned(), "2026-06".to_owned())
            .unwrap();
        engine.distribution_frozen_rows(None, None).unwrap();
        engine.distribution_validate().unwrap();
        engine
            .generate_report(ReportFiltersDto {
                wallet_id: None,
                period_start: None,
                period_end: None,
                category: String::new(),
                tag: String::new(),
                tag_mode: "or".to_owned(),
                totals_mode: "fixed".to_owned(),
                group_by_category: false,
                language: "en".to_owned(),
                region: "KZ".to_owned(),
            })
            .unwrap();
        engine
            .generate_analytics_snapshot(AnalyticsFiltersDto {
                period_start: "2026-01-01".to_owned(),
                period_end: "2026-06-15".to_owned(),
                wallet_id: None,
                category: String::new(),
                tag: String::new(),
                tag_mode: "or".to_owned(),
                totals_mode: "fixed".to_owned(),
                group_by_category: false,
                breakdown_mode: "category".to_owned(),
                pie_period: "all_time".to_owned(),
                daily_month: "2026-06".to_owned(),
                monthly_year: "2026".to_owned(),
            })
            .unwrap();
    };
    // The first pass may still upgrade the schema or freeze closed months.
    read_every_screen();
    let settled = engine.ledger_revision();
    read_every_screen();
    assert_eq!(engine.ledger_revision(), settled);

    engine.create_wallet(CreateWalletRequest {
        name: "Card".to_owned(),
        currency: "KZT".to_owned(),
        initial_balance: "0".to_owned(),
        allow_negative: false,
    }).unwrap();
    assert!(engine.ledger_revision() > settled);
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_returns_wallet_balance_series_matching_current_balance() {
    let unique = unique_number();
    let path = std::env::temp_dir().join(format!("ledgera_kotlin_ffi_series_{unique}.db"));
    let db_path = path.to_string_lossy().into_owned();
    fs::remove_file(&path).ok();

    let engine = LedgeraEngine::new(db_path.clone());
    engine
        .set_system_wallet_initial_balance("150.25".to_owned())
        .unwrap();
    let series = engine.wallet_balance_series(30).unwrap();
    assert_eq!(series.len(), 1);
    let wallet = &series[0];
    assert_eq!(wallet.balances.len(), 30);
    assert_eq!(wallet.end_date, current_local_date_text());
    assert_eq!(wallet.change.as_ref().map(|change| change.minor), Some(0));
    let current = engine.wallet_current_balances().unwrap();
    assert_eq!(*wallet.balances.last().unwrap(), 150.25);
    assert_eq!(money_text(&current[0].balance), "150.25");
    assert_eq!(wallet.currency, current[0].currency);
    assert!(engine.wallet_balance_series(0).is_err());
    assert!(engine.wallet_balance_series(367).is_err());

    fs::remove_file(path).ok();
}

#[test]
fn engine_audit_run_returns_ok_findings_for_clean_fixture() {
    let db_path = audit_fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());

    let findings = engine.audit_run().unwrap();

    assert_eq!(findings.len(), 15);
    assert!(findings.iter().all(|finding| finding.severity == "ok"));
    assert!(findings.iter().any(|finding| {
        finding.check == "transfer_pair_integrity"
            && finding.message == "All transfer pairs valid."
    }));
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_audit_run_maps_error_finding_fields() {
    let db_path = audit_fixture_db();
    let conn = Connection::open(&db_path).unwrap();
    conn.execute(
        "INSERT INTO records VALUES (5, 'income', '2999-01-01', 1, NULL, NULL, 1.0, 'KZT', 1.0, 1.0, 'Future')",
        [],
    )
    .unwrap();
    let engine = LedgeraEngine::new(db_path.clone());

    let findings = engine.audit_run().unwrap();

    assert!(findings.iter().any(|finding| {
        finding.check == "date_validity"
            && finding.severity == "error"
            && finding.message == "Record id=5 has invalid date."
            && finding.entity == "2999-01-01: Date cannot be in the future"
    }));
    fs::remove_file(db_path).ok();
}

#[test]
fn current_local_date_text_uses_storage_local_date() {
    let (year, month, day) = current_local_date();

    assert_eq!(
        current_local_date_text(),
        format!("{year:04}-{month:02}-{day:02}")
    );
}

#[test]
fn engine_creates_and_lists_standalone_record() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    assert_eq!(
        money_text(&engine.wallet_current_balances().unwrap()[0].balance),
        "100.00"
    );

    let created = engine
        .create_record(CreateRecordRequest {
            record_type: "income".to_owned(),
            date: "2026-01-01".to_owned(),
            wallet_id: 1,
            amount_original: "10.005".to_owned(),
            currency: "kzt".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10.005".to_owned(),
            category: "Salary".to_owned(),
            note: "Alpha".to_owned(),
            tags: vec!["Work".to_owned(), "123tag".to_owned()],
        })
        .unwrap();
    assert_eq!(money_text(&created.amount_base), "10.01");
    assert_eq!(created.tags, vec!["123tag", "work"]);

    let rows = engine
        .list_records(RecordFilterDto {
            start_date: None,
            end_date: None,
            wallet_id: Some(1),
            record_type: Some("income".to_owned()),
            category: Some("Salary".to_owned()),
            tag: Some("work".to_owned()),
            ..RecordFilterDto::default()
        })
        .unwrap();
    assert_eq!(rows[0].key.as_deref(), Some("#1"), "no uuid before syncing");
    let listed = RecordDto {
        key: rows[0].key.clone(),
        ..created
    };
    assert_eq!(rows, vec![listed]);
    let snapshot = engine
        .operations_snapshot(RecordFilterDto::default(), 30)
        .unwrap();
    assert_eq!(snapshot.records.len() as i64, snapshot.totals.count);
    assert_eq!(money_text(&snapshot.totals.income_base), "10.01");
    assert_eq!(money_text(&snapshot.totals.net_base), "10.01");
    assert_eq!(
        snapshot.filter_categories.unwrap().income,
        vec!["Salary".to_owned()]
    );
    assert_eq!(
        money_text(&engine.wallet_balance(1).unwrap().unwrap().balance),
        "110.01"
    );
    assert!(engine.wallet_balance(3).unwrap().is_none());
    assert!(engine.wallet_balance(99).unwrap().is_none());
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_manages_budget_results() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    let created = engine
        .create_budget(CreateBudgetRequest {
            category: " Food ".to_owned(),
            scope_type: "CATEGORY".to_owned(),
            scope_value: " Food ".to_owned(),
            start_date: "2026-01-01".to_owned(),
            end_date: "2026-01-31".to_owned(),
            limit_base: "50".to_owned(),
            include_mandatory: false,
        })
        .unwrap();
    assert_eq!(created.scope_type, "category");
    assert_eq!(created.scope_value, "Food");

    engine
        .create_record(CreateRecordRequest {
            record_type: "expense".to_owned(),
            date: "2026-01-02".to_owned(),
            wallet_id: 1,
            amount_original: "20".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "20".to_owned(),
            category: "Food".to_owned(),
            note: "Lunch".to_owned(),
            tags: Vec::new(),
        })
        .unwrap();
    let results = engine
        .list_budget_results(Some("2026-01-05".to_owned()))
        .unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(money_text(&results[0].spent_base), "20.00");
    assert_eq!(results[0].status, "active");
    assert_eq!(results[0].pace_status, "overpace");

    let backup_path = std::env::temp_dir().join(format!(
        "ledgera_kotlin_budget_backup_{}.json",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let backup_path = backup_path.to_string_lossy().into_owned();
    let exported = engine.export_backup(backup_path.clone(), false, None).unwrap();
    assert_eq!(exported.budget_rows, 1);
    assert_eq!(
        engine
            .preview_backup(backup_path.clone(), None)
            .unwrap()
            .budget_rows,
        1
    );

    let updated = engine
        .update_budget_limit(created.id, "100".to_owned())
        .unwrap();
    assert_eq!(money_text(&updated.limit_base), "100.00");
    let precise = engine
        .update_budget_limit(created.id, "100000000000000.01".to_owned())
        .unwrap();
    assert_eq!(precise.limit_base.minor, 10_000_000_000_000_001_i64);
    assert!(engine.delete_budget(created.id).unwrap());
    assert!(engine.list_budgets().unwrap().is_empty());
    std::fs::remove_file(backup_path).ok();
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_updates_and_deletes_standalone_record() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    let created = engine
        .create_record(CreateRecordRequest {
            record_type: "expense".to_owned(),
            date: "2026-01-01".to_owned(),
            wallet_id: 1,
            amount_original: "25".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "25".to_owned(),
            category: "Food".to_owned(),
            note: "Lunch".to_owned(),
            tags: vec!["food".to_owned()],
        })
        .unwrap();

    let updated = engine
        .update_record(
            created.id,
            UpdateRecordRequest {
                record_type: "income".to_owned(),
                date: "2026-01-02".to_owned(),
                wallet_id: 1,
                amount_original: "30.125".to_owned(),
                currency: "kzt".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "30.125".to_owned(),
                category: "Bonus".to_owned(),
                note: "Updated".to_owned(),
                tags: vec!["Work".to_owned(), "food".to_owned()],
            },
        )
        .unwrap();
    assert_eq!(money_text(&updated.amount_base), "30.13");
    assert_eq!(money_text(&updated.amount_original), "30.13");
    assert_eq!(updated.category, "Bonus");
    assert_eq!(updated.tags, vec!["food", "work"]);
    assert_eq!(engine.get_record(created.id).unwrap(), Some(updated));
    assert_eq!(engine.list_tags().unwrap(), vec!["food", "work"]);
    assert_eq!(
        engine.list_categories("income".to_owned()).unwrap(),
        vec!["Bonus"]
    );
    assert_eq!(engine.list_record_notes(None).unwrap(), vec!["Updated"]);
    assert_eq!(
        engine.list_record_notes(Some("income".to_owned())).unwrap(),
        vec!["Updated"]
    );
    assert!(
        engine
            .list_record_notes(Some("transfer".to_owned()))
            .is_err()
    );
    let suggestions = engine.operation_suggestions().unwrap();
    assert_eq!(suggestions.tags, vec!["food", "work"]);
    assert_eq!(suggestions.income_categories, vec!["Bonus"]);
    assert_eq!(suggestions.notes, vec!["Updated"]);
    assert_eq!(suggestions.income_notes, vec!["Updated"]);
    assert!(suggestions.expense_categories.is_empty());
    assert!(suggestions.expense_notes.is_empty());

    assert!(engine.delete_record(created.id).unwrap());
    assert_eq!(engine.get_record(created.id).unwrap(), None);
    assert!(
        engine
            .list_records(RecordFilterDto::default())
            .unwrap()
            .is_empty()
    );
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_maps_tag_palette_and_assignments() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    let created = engine
        .create_record_with_tag_colors(
            CreateRecordRequest {
                record_type: "expense".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "Colored".to_owned(),
                tags: vec!["colored".to_owned()],
            },
            vec![TagColorAssignment {
                name: "colored".to_owned(),
                color: "#ea3b5a".to_owned(),
            }],
        )
        .unwrap();
    assert_eq!(created.tags, vec!["colored"]);
    assert_eq!(engine.tag_color_palette().len(), 32);
    assert_eq!(
        engine
            .list_tag_colors()
            .unwrap()
            .into_iter()
            .find(|tag| tag.name == "colored")
            .unwrap()
            .color,
        "#ea3b5a"
    );
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_rejects_invalid_record_dates() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());

    let create_error = engine
        .create_record(CreateRecordRequest {
            record_type: "income".to_owned(),
            date: "2026-13-32".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Salary".to_owned(),
            note: "".to_owned(),
            tags: vec![],
        })
        .unwrap_err();
    assert!(
        create_error
            .to_string()
            .contains("Date month must be between 01 and 12")
    );

    let created = engine
        .create_record(CreateRecordRequest {
            record_type: "expense".to_owned(),
            date: "2026-01-01".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Food".to_owned(),
            note: "".to_owned(),
            tags: vec![],
        })
        .unwrap();
    let update_error = engine
        .update_record(
            created.id,
            UpdateRecordRequest {
                record_type: "expense".to_owned(),
                date: "2026-02-30".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            },
        )
        .unwrap_err();
    assert!(
        update_error
            .to_string()
            .contains("Date day must be between 01 and 28")
    );
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_rejects_future_record_dates() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());

    let create_error = engine
        .create_record(CreateRecordRequest {
            record_type: "income".to_owned(),
            date: "2999-01-01".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Salary".to_owned(),
            note: "".to_owned(),
            tags: vec![],
        })
        .unwrap_err();
    assert!(
        create_error
            .to_string()
            .contains("Date cannot be in the future")
    );

    let created = engine
        .create_record(CreateRecordRequest {
            record_type: "expense".to_owned(),
            date: "2026-01-01".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Food".to_owned(),
            note: "".to_owned(),
            tags: vec![],
        })
        .unwrap();
    let update_error = engine
        .update_record(
            created.id,
            UpdateRecordRequest {
                record_type: "expense".to_owned(),
                date: "2999-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            },
        )
        .unwrap_err();
    assert!(
        update_error
            .to_string()
            .contains("Date cannot be in the future")
    );
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_rejects_invalid_currency_codes() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());

    let create_error = engine
        .create_record(CreateRecordRequest {
            record_type: "income".to_owned(),
            date: "2026-01-01".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "K1T".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Salary".to_owned(),
            note: "".to_owned(),
            tags: vec![],
        })
        .unwrap_err();
    assert!(
        create_error
            .to_string()
            .contains("Currency code must contain 3 letters")
    );

    let created = engine
        .create_record(CreateRecordRequest {
            record_type: "expense".to_owned(),
            date: "2026-01-01".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Food".to_owned(),
            note: "".to_owned(),
            tags: vec![],
        })
        .unwrap();
    let update_error = engine
        .update_record(
            created.id,
            UpdateRecordRequest {
                record_type: "expense".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "US1".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            },
        )
        .unwrap_err();
    assert!(
        update_error
            .to_string()
            .contains("Currency code must contain 3 letters")
    );
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_creates_base_currency_transfer() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());

    let result = engine
        .create_transfer(CreateTransferRequest {
            from_wallet_id: 1,
            to_wallet_id: 2,
            date: "2026-01-01".to_owned(),
            amount: "20".to_owned(),
            currency: "KZT".to_owned(),
            note: "Move".to_owned(),
            commission_amount: "0".to_owned(),
            commission_currency: "KZT".to_owned(),
        })
        .unwrap();

    assert_eq!(result.transfer_id, 1);
    assert_eq!(
        money_text(&engine.wallet_balance(1).unwrap().unwrap().balance),
        "80.00"
    );
    let records = engine.list_records(RecordFilterDto::default()).unwrap();
    assert_eq!(records.len(), 2);
    assert!(records.iter().any(|record| {
        record.record_type == "expense" && record.transfer_id == Some(result.transfer_id)
    }));
    assert!(records.iter().any(|record| {
        record.record_type == "income" && record.transfer_id == Some(result.transfer_id)
    }));
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_gets_and_updates_transfer() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    let result = engine
        .create_transfer(CreateTransferRequest {
            from_wallet_id: 1,
            to_wallet_id: 2,
            date: "2026-01-01".to_owned(),
            amount: "20".to_owned(),
            currency: "KZT".to_owned(),
            note: "Move".to_owned(),
            commission_amount: "0".to_owned(),
            commission_currency: "KZT".to_owned(),
        })
        .unwrap();

    let transfer = engine.get_transfer(result.transfer_id).unwrap().unwrap();
    assert_eq!(transfer.from_wallet_id, 1);
    assert_eq!(transfer.to_wallet_id, 2);
    assert_eq!(money_text(&transfer.amount_original), "20.00");

    let updated = engine
        .update_transfer(
            result.transfer_id,
            UpdateTransferRequest {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-01-02".to_owned(),
                amount: "5.25".to_owned(),
                currency: "KZT".to_owned(),
                note: "Return".to_owned(),
            },
        )
        .unwrap();
    assert_eq!(updated.transfer_id, result.transfer_id);

    let transfer = engine.get_transfer(result.transfer_id).unwrap().unwrap();
    assert_eq!(transfer.from_wallet_id, 1);
    assert_eq!(transfer.to_wallet_id, 2);
    assert_eq!(money_text(&transfer.amount_original), "5.25");
    assert_eq!(transfer.note, "Return");
    let records = engine.list_records(RecordFilterDto::default()).unwrap();
    assert!(records.iter().any(|record| {
        record.record_type == "expense"
            && record.transfer_id == Some(result.transfer_id)
            && record.wallet_id == 1
    }));
    assert!(records.iter().any(|record| {
        record.record_type == "income"
            && record.transfer_id == Some(result.transfer_id)
            && record.wallet_id == 2
    }));

    let error = engine
        .update_transfer(
            result.transfer_id,
            UpdateTransferRequest {
                from_wallet_id: 1,
                to_wallet_id: 1,
                date: "2026-01-02".to_owned(),
                amount: "5.25".to_owned(),
                currency: "KZT".to_owned(),
                note: "Invalid".to_owned(),
            },
        )
        .unwrap_err();
    assert!(error.to_string().contains("must be different"));
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_deletes_transfer() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    let result = engine
        .create_transfer(CreateTransferRequest {
            from_wallet_id: 1,
            to_wallet_id: 2,
            date: "2026-01-01".to_owned(),
            amount: "20".to_owned(),
            currency: "KZT".to_owned(),
            note: "Move".to_owned(),
            commission_amount: "0".to_owned(),
            commission_currency: "KZT".to_owned(),
        })
        .unwrap();

    assert!(engine.delete_transfer(result.transfer_id).unwrap());
    assert!(engine.get_transfer(result.transfer_id).unwrap().is_none());
    assert!(
        engine
            .list_records(RecordFilterDto::default())
            .unwrap()
            .iter()
            .all(|record| record.transfer_id != Some(result.transfer_id))
    );

    let error = engine.delete_transfer(result.transfer_id).unwrap_err();
    assert!(error.to_string().contains("Transfer not found"));
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_bulk_deletes_operations() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    let record = engine
        .create_record(CreateRecordRequest {
            record_type: "expense".to_owned(),
            date: "2026-01-01".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Food".to_owned(),
            note: "Lunch".to_owned(),
            tags: vec!["food".to_owned()],
        })
        .unwrap();
    let transfer = engine
        .create_transfer(CreateTransferRequest {
            from_wallet_id: 1,
            to_wallet_id: 2,
            date: "2026-01-02".to_owned(),
            amount: "20".to_owned(),
            currency: "KZT".to_owned(),
            note: "Move".to_owned(),
            commission_amount: "0".to_owned(),
            commission_currency: "KZT".to_owned(),
        })
        .unwrap();

    let selected = engine
        .delete_operations_selection(vec![record.id], vec![transfer.transfer_id])
        .unwrap();

    assert_eq!(
        selected,
        OperationDeleteResultDto {
            deleted_records: 1,
            deleted_transfers: 1,
            deleted_debt_linked_records: 0,
            skipped_records: 0,
        }
    );
    assert!(
        engine
            .list_records(RecordFilterDto::default())
            .unwrap()
            .is_empty()
    );

    engine
        .create_record(CreateRecordRequest {
            record_type: "income".to_owned(),
            date: "2026-01-03".to_owned(),
            wallet_id: 1,
            amount_original: "5".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "5".to_owned(),
            category: "Bonus".to_owned(),
            note: "".to_owned(),
            tags: vec![],
        })
        .unwrap();
    let all = engine.delete_all_operations().unwrap();
    assert_eq!(
        all,
        OperationDeleteResultDto {
            deleted_records: 1,
            deleted_transfers: 0,
            deleted_debt_linked_records: 0,
            skipped_records: 0,
        }
    );
    assert!(
        engine
            .list_records(RecordFilterDto::default())
            .unwrap()
            .is_empty()
    );
    for copy in engine.automatic_backups().unwrap() {
        fs::remove_file(copy.path).unwrap();
    }
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_imports_and_exports_operations_csv() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    let import_path = std::env::temp_dir().join(format!(
        "ledgera_kotlin_ffi_import_{}.csv",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let export_path = std::env::temp_dir().join(format!(
        "ledgera_kotlin_ffi_export_{}.csv",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::write(
        &import_path,
        "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,transfer_id,from_wallet_id,to_wallet_id\n\
         2026-01-01,income,1,Salary,10.00,KZT,1,10.00,Pay,work,,,,,\n\
         2026-01-02,transfer,,Transfer,5.00,KZT,1,5.00,Move,,,1,1,2\n",
    )
    .unwrap();

    let preview = engine
        .preview_import_records_csv(import_path.to_string_lossy().to_string())
        .unwrap();
    assert_eq!(preview.imported, 2);
    assert!(preview.dry_run);

    let imported = engine
        .import_records_csv(import_path.to_string_lossy().to_string())
        .unwrap();
    assert_eq!(imported.imported, 2);
    assert!(!imported.dry_run);

    let exported = engine
        .export_records_csv(export_path.to_string_lossy().to_string())
        .unwrap();
    assert_eq!(exported.exported_rows, 2);
    let csv = fs::read_to_string(&export_path).unwrap();
    assert!(csv.contains(",transfer,"));
    assert!(csv.contains("Salary"));

    fs::remove_file(import_path).ok();
    fs::remove_file(export_path).ok();
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_imports_and_exports_operations_xlsx() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    let import_path = std::env::temp_dir().join(format!(
        "ledgera_kotlin_ffi_import_{}.xlsx",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let export_path = std::env::temp_dir().join(format!(
        "ledgera_kotlin_ffi_export_{}.xlsx",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    engine
        .create_record(CreateRecordRequest {
            record_type: "income".to_owned(),
            date: "2026-01-01".to_owned(),
            wallet_id: 1,
            amount_original: "10.00".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10.00".to_owned(),
            category: "Salary".to_owned(),
            note: "Pay".to_owned(),
            tags: vec!["work".to_owned()],
        })
        .unwrap();
    engine
        .create_transfer(CreateTransferRequest {
            from_wallet_id: 1,
            to_wallet_id: 2,
            date: "2026-01-02".to_owned(),
            amount: "5.00".to_owned(),
            currency: "KZT".to_owned(),
            note: "Move".to_owned(),
            commission_amount: "0".to_owned(),
            commission_currency: "KZT".to_owned(),
        })
        .unwrap();
    export_records_xlsx(&db_path, import_path.to_str().unwrap()).unwrap();

    let preview = engine
        .preview_import_records_xlsx(import_path.to_string_lossy().to_string())
        .unwrap();
    assert_eq!(preview.imported, 2);
    assert!(preview.dry_run);

    let imported = engine
        .import_records_xlsx(import_path.to_string_lossy().to_string())
        .unwrap();
    assert_eq!(imported.imported, 2);
    assert!(!imported.dry_run);

    let exported = engine
        .export_records_xlsx(export_path.to_string_lossy().to_string())
        .unwrap();
    assert_eq!(exported.exported_rows, 2);
    assert!(export_path.exists());

    fs::remove_file(import_path).ok();
    fs::remove_file(export_path).ok();
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_creates_wallet() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());

    let wallet = engine
        .create_wallet(CreateWalletRequest {
            name: "Emergency".to_owned(),
            currency: "kzt".to_owned(),
            initial_balance: "12.345".to_owned(),
            allow_negative: true,
        })
        .unwrap();

    assert_eq!(wallet.id, 3);
    assert_eq!(wallet.name, "Emergency");
    assert_eq!(wallet.currency, "KZT");
    assert_eq!(money_text(&wallet.initial_balance), "12.35");
    assert!(!wallet.system);
    assert!(wallet.allow_negative);
    assert!(wallet.is_active);
    assert_eq!(engine.list_wallets().unwrap().len(), 3);
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_creates_and_lists_debts() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());

    let debt = engine
        .create_debt(CreateDebtRequest {
            kind: "debt".to_owned(),
            contact_name: "Alice".to_owned(),
            wallet_id: 1,
            amount: "25.50".to_owned(),
            currency: "KZT".to_owned(),
            created_at: "2026-03-01".to_owned(),
            note: "".to_owned(),
        })
        .expect("create debt");
    assert_eq!(debt.id, 1);
    assert_eq!(debt.contact_name, "Alice");
    assert_eq!(debt.kind, "debt");
    assert_eq!(money_text(&debt.total_amount), "25.50");
    assert_eq!(money_text(&debt.remaining_amount), "25.50");
    assert_eq!(debt.status, "open");

    let debts = engine.list_debts().expect("list debts");
    let listed = DebtDto {
        key: debts[0].key.clone(),
        ..debt.clone()
    };
    assert_eq!(debts, vec![listed]);
    let records = engine.list_records(RecordFilterDto::default()).unwrap();
    let linked_record = records
        .iter()
        .find(|record| record.related_debt_id == Some(debt.id))
        .expect("debt-linked record is visible to Operations");
    assert_eq!(linked_record.record_type, "income");
    assert_eq!(linked_record.category, "Debt");
    assert_eq!(linked_record.debt_key, debts[0].key);
    let linked_record_id = linked_record.id;
    let conn = Connection::open(&db_path).expect("open");
    let linked_type: String = conn
        .query_row(
            "SELECT type FROM records WHERE related_debt_id = ?1",
            [debt.id],
            |row| row.get(0),
        )
        .expect("linked debt record");
    assert_eq!(linked_type, "income");
    drop(conn);

    assert!(
        engine
            .delete_record(linked_record_id)
            .expect("delete debt-linked record")
    );
    assert!(engine.get_record(linked_record_id).unwrap().is_none());
    assert!(
        engine
            .list_debt_payments(debt.id)
            .expect("list debt payments")
            .is_empty()
    );
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_creates_loan_and_rejects_invalid_debt_requests() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());

    let loan = engine
        .create_debt(CreateDebtRequest {
            kind: "loan".to_owned(),
            contact_name: "Bob".to_owned(),
            wallet_id: 1,
            amount: "10.00".to_owned(),
            currency: "KZT".to_owned(),
            created_at: "2026-03-01".to_owned(),
            note: "Loan to Bob".to_owned(),
        })
        .expect("create loan");
    assert_eq!(loan.kind, "loan");
    let conn = Connection::open(&db_path).expect("open");
    let linked_type: String = conn
        .query_row(
            "SELECT type FROM records WHERE related_debt_id = ?1",
            [loan.id],
            |row| row.get(0),
        )
        .expect("linked loan record");
    assert_eq!(linked_type, "expense");
    drop(conn);

    let error = engine
        .create_debt(CreateDebtRequest {
            kind: "loan".to_owned(),
            contact_name: "Too much".to_owned(),
            wallet_id: 1,
            amount: "999.00".to_owned(),
            currency: "KZT".to_owned(),
            created_at: "2026-03-01".to_owned(),
            note: "".to_owned(),
        })
        .expect_err("insufficient funds");
    assert!(error.to_string().contains("Insufficient funds"));

    let foreign = || {
        engine.create_debt(CreateDebtRequest {
            kind: "debt".to_owned(),
            contact_name: "USD".to_owned(),
            wallet_id: 1,
            amount: "1.00".to_owned(),
            currency: "USD".to_owned(),
            created_at: "2026-03-01".to_owned(),
            note: "".to_owned(),
        })
    };
    assert!(
        foreign()
            .expect_err("no USD rate")
            .to_string()
            .contains("No currency rate for USD")
    );
    engine
        .upsert_currency_rate(CurrencyRateRequest {
            base_currency: "KZT".to_owned(),
            currency: "USD".to_owned(),
            rate: "500".to_owned(),
            effective_date: "2026-03-01".to_owned(),
            source: "manual".to_owned(),
        })
        .expect("USD rate");
    let foreign_debt = foreign().expect("foreign-currency debt");
    assert_eq!(foreign_debt.currency, "USD");
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_registers_debt_actions() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    let debt = engine
        .create_debt(CreateDebtRequest {
            kind: "debt".to_owned(),
            contact_name: "Alice".to_owned(),
            wallet_id: 1,
            amount: "50.00".to_owned(),
            currency: "KZT".to_owned(),
            created_at: "2026-03-01".to_owned(),
            note: "".to_owned(),
        })
        .expect("create debt");

    let payment = engine
        .register_debt_payment(RegisterDebtPaymentRequest {
            debt_id: debt.id,
            wallet_id: Some(1),
            amount: "20.00".to_owned(),
            payment_date: "2026-03-05".to_owned(),
            note: "cash".to_owned(),
        })
        .expect("payment");
    assert_eq!(payment.debt_id, debt.id);
    assert_eq!(payment.operation_type, "debt_repay");
    assert_eq!(money_text(&payment.principal_paid), "20.00");
    assert!(payment.record_id.is_some());
    assert!(
        engine
            .register_debt_payment(RegisterDebtPaymentRequest {
                debt_id: debt.id,
                wallet_id: Some(1),
                amount: "40.00".to_owned(),
                payment_date: "2026-03-06".to_owned(),
                note: "too much".to_owned(),
            })
            .expect_err("overpayment")
            .to_string()
            .contains("exceeds")
    );

    let write_off = engine
        .register_debt_write_off(RegisterDebtPaymentRequest {
            debt_id: debt.id,
            wallet_id: None,
            amount: "30.00".to_owned(),
            payment_date: "2026-03-06".to_owned(),
            note: "".to_owned(),
        })
        .expect("write off");
    assert_eq!(write_off.operation_type, "debt_forgive");
    assert!(write_off.is_write_off);
    assert!(write_off.record_id.is_none());
    let updated = engine.list_debts().expect("debts").remove(0);
    assert_eq!(updated.status, "closed");
    assert_eq!(updated.closed_at.as_deref(), Some("2026-03-06"));

    let loan = engine
        .create_debt(CreateDebtRequest {
            kind: "loan".to_owned(),
            contact_name: "Bob".to_owned(),
            wallet_id: 1,
            amount: "10.00".to_owned(),
            currency: "KZT".to_owned(),
            created_at: "2026-03-01".to_owned(),
            note: "".to_owned(),
        })
        .expect("create loan");
    let closed_loan = engine
        .close_debt(RegisterDebtPaymentRequest {
            debt_id: loan.id,
            wallet_id: Some(1),
            amount: "0.01".to_owned(),
            payment_date: "2026-03-07".to_owned(),
            note: "close".to_owned(),
        })
        .expect("close loan");
    assert_eq!(closed_loan.status, "closed");
    assert_eq!(
        engine
            .list_debt_payments(loan.id)
            .expect("loan history")
            .first()
            .expect("loan payment")
            .operation_type,
        "loan_collect"
    );

    fs::remove_file(db_path).ok();
}

#[test]
fn engine_deletes_debt_and_debt_payments() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    let debt = engine
        .create_debt(CreateDebtRequest {
            kind: "debt".to_owned(),
            contact_name: "Alice".to_owned(),
            wallet_id: 1,
            amount: "50.00".to_owned(),
            currency: "KZT".to_owned(),
            created_at: "2026-03-01".to_owned(),
            note: "".to_owned(),
        })
        .expect("create debt");
    let payment = engine
        .register_debt_payment(RegisterDebtPaymentRequest {
            debt_id: debt.id,
            wallet_id: Some(1),
            amount: "20.00".to_owned(),
            payment_date: "2026-03-05".to_owned(),
            note: "cash".to_owned(),
        })
        .expect("payment");
    let record_id = payment.record_id.expect("linked payment record");

    let reopened = engine
        .delete_debt_payment(payment.id, true)
        .expect("delete payment");
    assert_eq!(reopened.id, debt.id);
    assert_eq!(reopened.status, "open");
    assert_eq!(money_text(&reopened.remaining_amount), "50.00");
    let conn = Connection::open(&db_path).expect("open");
    let linked_record_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM records WHERE id = ?",
            [record_id],
            |row| row.get(0),
        )
        .expect("record count");
    assert_eq!(linked_record_count, 0);
    drop(conn);

    assert!(engine.delete_debt(debt.id).expect("delete debt"));
    assert!(engine.list_debts().expect("debts").is_empty());
    let conn = Connection::open(&db_path).expect("open");
    let preserved_records: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM records WHERE related_debt_id IS NULL",
            [],
            |row| row.get(0),
        )
        .expect("preserved records");
    assert!(preserved_records > 0);
    let missing = engine
        .delete_debt(999)
        .expect_err("missing debt should fail");
    assert!(missing.to_string().contains("Debt not found: 999"));

    fs::remove_file(db_path).ok();
}

#[test]
fn engine_lists_debt_payment_history() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    let conn = Connection::open(&db_path).expect("open");
    conn.execute(
        "INSERT INTO debts (
            id, contact_name, kind, total_amount_minor, remaining_amount_minor,
            currency, interest_rate, status, created_at, closed_at
         ) VALUES (1, 'Alice', 'debt', 5000, 3000, 'KZT', 0, 'open', '2026-03-01', NULL)",
        [],
    )
    .expect("debt");
    conn.execute(
        "INSERT INTO debt_payments (
            id, debt_id, record_id, operation_type, principal_paid_minor, is_write_off, payment_date
         ) VALUES (1, 1, NULL, 'debt_repay', 2000, 0, '2026-03-05')",
        [],
    )
    .expect("payment");
    drop(conn);

    let payments = engine.list_debt_payments(1).expect("payments");
    assert_eq!(payments.len(), 1);
    assert_eq!(payments[0].debt_id, 1);
    assert_eq!(money_text(&payments[0].principal_paid), "20.00");
    assert_eq!(payments[0].operation_type, "debt_repay");
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_manages_mandatory_templates_and_records() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());

    let created = engine
        .create_mandatory_template(CreateMandatoryTemplateRequest {
            wallet_id: 1,
            amount_original: "25.25".to_owned(),
            currency: "KZT".to_owned(),
            category: "Rent".to_owned(),
            note: "Monthly rent".to_owned(),
            period: "monthly".to_owned(),
            date: "2026-02-01".to_owned(),
        })
        .unwrap();
    assert_eq!(created.id, 1);
    assert!(created.auto_pay);
    assert_eq!(engine.list_mandatory_templates().unwrap().len(), 1);

    let updated = engine
        .update_mandatory_template(
            created.id,
            UpdateMandatoryTemplateRequest {
                wallet_id: 1,
                amount_original: None,
                amount_base: "20".to_owned(),
                period: "weekly".to_owned(),
                date: "".to_owned(),
            },
        )
        .unwrap();
    assert_eq!(updated.wallet_id, 1);
    assert_eq!(updated.period, "weekly");
    assert!(!updated.auto_pay);
    assert_eq!(money_text(&updated.amount_original), "20.00");
    assert_eq!(money_text(&updated.amount_base), "20.00");

    let record = engine
        .add_mandatory_to_records(AddMandatoryToRecordsRequest {
            template_id: updated.id,
            date: "2026-02-03".to_owned(),
            wallet_id: 1,
        })
        .unwrap();
    assert_eq!(record.record_type, "mandatory_expense");
    assert_eq!(record.category, "Rent");

    assert!(engine.delete_mandatory_template(updated.id).unwrap());
    assert!(engine.list_mandatory_templates().unwrap().is_empty());
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_imports_and_exports_mandatory_templates() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    let unique = unique_number();
    let import_path = std::env::temp_dir().join(format!("ledgera_mandatory_{unique}.csv"));
    let export_path = std::env::temp_dir().join(format!("ledgera_mandatory_{unique}.xlsx"));
    fs::write(
        &import_path,
        "type,date,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,period\n\
mandatory_expense,2026-03-01,1,Rent,100,KZT,1,100,Rent,monthly\n\
mandatory_expense,,2,Phone,25,KZT,1,25,Mobile,weekly\n",
    )
    .unwrap();

    let preview = engine
        .preview_import_mandatory_csv(import_path.to_string_lossy().to_string())
        .unwrap();
    assert_eq!(preview.imported, 2);
    assert!(preview.dry_run);
    assert!(preview.errors.is_empty());

    let imported = engine
        .import_mandatory_csv(import_path.to_string_lossy().to_string())
        .unwrap();
    assert_eq!(imported.imported, 2);
    assert_eq!(engine.list_mandatory_templates().unwrap().len(), 2);

    let export = engine
        .export_mandatory_xlsx(export_path.to_string_lossy().to_string())
        .unwrap();
    assert_eq!(export.exported_rows, 2);
    assert_eq!(export.path, export_path.to_string_lossy());

    fs::write(
        &import_path,
        "type,date,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,period\n\
expense,,1,Wrong,10,KZT,1,10,Wrong,monthly\n",
    )
    .unwrap();
    let invalid_preview = engine
        .preview_import_mandatory_csv(import_path.to_string_lossy().to_string())
        .unwrap();
    assert!(invalid_preview.blocking_errors);
    assert!(
        engine
            .import_mandatory_csv(import_path.to_string_lossy().to_string())
            .unwrap_err()
            .to_string()
            .contains("Mandatory import contains validation errors")
    );

    fs::remove_file(import_path).ok();
    fs::remove_file(export_path).ok();
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_books_auto_payments_only_when_confirmed() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    let (year, month, day) = ledgera_engine_storage::current_local_date();
    let today = format!("{year:04}-{month:02}-{day:02}");
    let template = engine
        .create_mandatory_template(CreateMandatoryTemplateRequest {
            wallet_id: 1,
            amount_original: "5".to_owned(),
            currency: "KZT".to_owned(),
            category: "Daily".to_owned(),
            note: "Coffee".to_owned(),
            period: "daily".to_owned(),
            date: "2026-02-01".to_owned(),
        })
        .unwrap();
    let waiting = || engine.pending_mandatory_payments(today.clone()).unwrap();
    let list = waiting();
    assert_eq!(list.payments.len(), 1);
    assert_eq!(list.payments[0].planned_date, today);
    assert_eq!(list.reminded_on, "");
    engine.mark_mandatory_reminded(today.clone()).unwrap();
    assert_eq!(waiting().reminded_on, today);

    let request = ConfirmMandatoryPaymentRequest {
        template_id: template.id,
        planned_date: today.clone(),
        date: today.clone(),
        wallet_id: 1,
        amount_original: "6".to_owned(),
    };
    let preview = engine
        .preview_mandatory_payments(vec![request.clone()])
        .unwrap();
    assert_eq!(preview[0].state, MandatoryConfirmStateDto::Ready);
    assert_eq!(preview[0].amount_base.minor, 600);
    assert_eq!(waiting().payments.len(), 1);

    let result = engine.confirm_mandatory_payments(vec![request]).unwrap();
    assert_eq!(result.created_records.len(), 1);
    assert_eq!(result.created_records[0].date, today);
    assert_eq!(result.created_records[0].record_type, "mandatory_expense");
    assert!(waiting().payments.is_empty());
    let skipped = engine
        .skip_mandatory_payments(vec![SkipMandatoryPaymentRequest {
            template_id: template.id,
            planned_date: today.clone(),
        }])
        .unwrap();
    assert_eq!(skipped, 0, "a booked payment is not skipped");
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_rejects_duplicate_wallet_names() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());

    engine
        .create_wallet(CreateWalletRequest {
            name: "Emergency".to_owned(),
            currency: "KZT".to_owned(),
            initial_balance: "0".to_owned(),
            allow_negative: false,
        })
        .unwrap();
    let error = engine
        .create_wallet(CreateWalletRequest {
            name: " emergency ".to_owned(),
            currency: "KZT".to_owned(),
            initial_balance: "0".to_owned(),
            allow_negative: false,
        })
        .unwrap_err();

    assert!(matches!(error, LedgeraEngineError::Storage { .. }));
    assert!(
        error
            .to_string()
            .contains("Wallet name already exists: emergency")
    );
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_marks_first_created_wallet_as_system() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    let conn = Connection::open(&db_path).unwrap();
    conn.execute("DELETE FROM wallets", []).unwrap();
    conn.execute("DELETE FROM sqlite_sequence WHERE name = 'wallets'", [])
        .unwrap();
    drop(conn);

    let first = engine
        .create_wallet(CreateWalletRequest {
            name: "Main".to_owned(),
            currency: "KZT".to_owned(),
            initial_balance: "0".to_owned(),
            allow_negative: false,
        })
        .unwrap();
    let second = engine
        .create_wallet(CreateWalletRequest {
            name: "Savings".to_owned(),
            currency: "KZT".to_owned(),
            initial_balance: "0".to_owned(),
            allow_negative: false,
        })
        .unwrap();

    assert_eq!(first.id, 1);
    assert!(first.system);
    assert_eq!(second.id, 2);
    assert!(!second.system);
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_deletes_wallet_with_hard_and_soft_actions() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    let empty_wallet = engine
        .create_wallet(CreateWalletRequest {
            name: "Empty".to_owned(),
            currency: "KZT".to_owned(),
            initial_balance: "0".to_owned(),
            allow_negative: false,
        })
        .unwrap();
    let result = engine.delete_wallet(empty_wallet.id).unwrap();
    assert_eq!(result.wallet_id, empty_wallet.id);
    assert_eq!(result.action, "hard_deleted");
    assert!(
        engine
            .list_wallets()
            .unwrap()
            .iter()
            .all(|wallet| wallet.id != empty_wallet.id)
    );
    let replacement = engine
        .create_wallet(CreateWalletRequest {
            name: "Replacement".to_owned(),
            currency: "KZT".to_owned(),
            initial_balance: "0".to_owned(),
            allow_negative: false,
        })
        .unwrap();
    assert_eq!(replacement.id, empty_wallet.id);
    assert!(engine.delete_wallet(replacement.id).is_ok());

    let archived_wallet = engine
        .create_wallet(CreateWalletRequest {
            name: "Archive".to_owned(),
            currency: "KZT".to_owned(),
            initial_balance: "0".to_owned(),
            allow_negative: false,
        })
        .unwrap();
    let conn = Connection::open(&db_path).unwrap();
    conn.execute(
        "INSERT INTO records (type, date, wallet_id, amount_original, amount_original_minor, currency, rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor, category, note)
         VALUES ('income', '2026-01-01', ?1, 1.0, 100, 'KZT', 1.0, '1.000000', 1.0, 100, 'Test', 'In')",
        [archived_wallet.id],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO records (type, date, wallet_id, amount_original, amount_original_minor, currency, rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor, category, note)
         VALUES ('expense', '2026-01-01', ?1, 1.0, 100, 'KZT', 1.0, '1.000000', 1.0, 100, 'Test', 'Out')",
        [archived_wallet.id],
    )
    .unwrap();
    drop(conn);

    let result = engine.delete_wallet(archived_wallet.id).unwrap();
    assert_eq!(result.action, "soft_deleted");
    assert!(
        !engine
            .list_wallets()
            .unwrap()
            .into_iter()
            .find(|wallet| wallet.id == archived_wallet.id)
            .unwrap()
            .is_active
    );
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_surfaces_wallet_storage_errors() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());

    let error = engine
        .create_wallet(CreateWalletRequest {
            name: " ".to_owned(),
            currency: "KZT".to_owned(),
            initial_balance: "0".to_owned(),
            allow_negative: false,
        })
        .unwrap_err();

    assert!(error.to_string().contains("Wallet name is required"));
    let conn = Connection::open(&db_path).unwrap();
    conn.execute("UPDATE wallets SET system = 1 WHERE id = 1", [])
        .unwrap();
    drop(conn);
    let error = engine.delete_wallet(1).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("System wallet cannot be deleted")
    );
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_surfaces_transfer_storage_errors() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());

    let error = engine
        .create_transfer(CreateTransferRequest {
            from_wallet_id: 1,
            to_wallet_id: 1,
            date: "2026-01-01".to_owned(),
            amount: "20".to_owned(),
            currency: "KZT".to_owned(),
            note: "Move".to_owned(),
            commission_amount: "0".to_owned(),
            commission_currency: "KZT".to_owned(),
        })
        .unwrap_err();

    assert!(error.to_string().contains("must be different"));
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_rejects_unsupported_currency_codes() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());

    let create_error = engine
        .create_record(CreateRecordRequest {
            record_type: "income".to_owned(),
            date: "2026-01-01".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "US".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Salary".to_owned(),
            note: "".to_owned(),
            tags: vec![],
        })
        .unwrap_err();
    assert!(create_error.to_string().contains("3 letters"));

    let created = engine
        .create_record(CreateRecordRequest {
            record_type: "expense".to_owned(),
            date: "2026-01-01".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Food".to_owned(),
            note: "".to_owned(),
            tags: vec![],
        })
        .unwrap();
    let update_error = engine
        .update_record(
            created.id,
            UpdateRecordRequest {
                record_type: "expense".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "US".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            },
        )
        .unwrap_err();
    assert!(update_error.to_string().contains("3 letters"));
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_rejects_non_base_currency_records() {
    let db_path = fixture_db();
    let engine = LedgeraEngine::new(db_path.clone());
    assert_eq!(engine.base_currency().unwrap(), "KZT");

    let create_error = engine
        .create_record(CreateRecordRequest {
            record_type: "income".to_owned(),
            date: "2026-01-01".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "USD".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Salary".to_owned(),
            note: "".to_owned(),
            tags: vec![],
        })
        .expect_err("missing foreign-currency rate");
    assert!(
        create_error
            .to_string()
            .contains("No currency rate for USD")
    );

    let created = engine
        .create_record(CreateRecordRequest {
            record_type: "income".to_owned(),
            date: "2026-01-01".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Salary".to_owned(),
            note: "".to_owned(),
            tags: vec![],
        })
        .unwrap();
    let update_error = engine
        .update_record(
            created.id,
            UpdateRecordRequest {
                record_type: "income".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "USD".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Salary".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            },
        )
        .unwrap_err();
    assert!(
        update_error
            .to_string()
            .contains("No currency rate for USD")
    );
    fs::remove_file(db_path).ok();
}

/// Windows refuses to move or delete a file that is still open somewhere.
#[cfg(target_os = "linux")]
#[test]
fn a_released_ledger_is_open_nowhere() {
    let db_path = fixture_db();
    let open_files = || {
        fs::read_dir("/proc/self/fd")
            .unwrap()
            .filter_map(|entry| fs::read_link(entry.unwrap().path()).ok())
            .filter(|file| file.to_string_lossy().starts_with(&db_path))
            .count()
    };
    let engine = LedgeraEngine::new(db_path.clone());
    let (done, finished) = std::sync::mpsc::channel();
    let (leave, wait) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|scope| {
        let engine = &engine;
        // The app calls from threads that outlive the ledger.
        scope.spawn(move || {
            engine.dashboard_snapshot().unwrap();
            engine.settings_snapshot().unwrap();
            done.send(()).unwrap();
            wait.recv().ok();
        });
        finished.recv().unwrap();
        // Tests running beside this one can push its connection out of the small pool.
        let kept = (0..100).any(|_| engine.settings_snapshot().is_ok() && open_files() > 0);
        assert!(kept, "the ledger stays open between calls");
        engine.release_file();
        assert_eq!(open_files(), 0);
        drop(leave);
    });
    assert!(engine.settings_snapshot().is_ok(), "a later call opens it again");
    fs::remove_file(db_path).ok();
}

#[test]
fn engine_rejects_linked_record_update_and_delete() {
    let db_path = fixture_db();
    let conn = Connection::open(&db_path).unwrap();
    conn.execute(
        "INSERT INTO transfers (
            id, from_wallet_id, to_wallet_id, date, amount_original, amount_original_minor,
            currency, rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor, note
         ) VALUES (1, 1, 1, '2026-01-01', 10.0, 1000, 'KZT', 1.0, '1.000000', 10.0, 1000, '')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO records (
            id, type, date, wallet_id, transfer_id, amount_original, amount_original_minor,
            currency, rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor,
            category, note
         ) VALUES (1, 'expense', '2026-01-01', 1, 1, 10.0, 1000, 'KZT', 1.0, '1.000000', 10.0, 1000, 'Transfer', '')",
        [],
    )
    .unwrap();
    let engine = LedgeraEngine::new(db_path.clone());
    let request = UpdateRecordRequest {
        record_type: "expense".to_owned(),
        date: "2026-01-01".to_owned(),
        wallet_id: 1,
        amount_original: "10".to_owned(),
        currency: "KZT".to_owned(),
        rate_at_operation: "1".to_owned(),
        amount_base: "10".to_owned(),
        category: "Transfer".to_owned(),
        note: "".to_owned(),
        tags: vec![],
    };

    assert!(engine.update_record(1, request).is_err());
    assert!(engine.delete_record(1).is_err());
    assert!(engine.get_record(1).is_err());
    fs::remove_file(db_path).ok();
}

#[test]
fn every_provider_has_its_own_answer() {
    let run = |selected: &str, status: &str, diagnostic: &str| CurrencyRefreshStatusRow {
        refresh_id: "1".to_owned(),
        backend: "rust".to_owned(),
        requested_provider: "nbk".to_owned(),
        selected_provider: selected.to_owned(),
        status: status.to_owned(),
        effective_date: "2026-12-30".to_owned(),
        fetched_at: String::new(),
        fallback_chain: "nbk,exchange_rate".to_owned(),
        diagnostic: diagnostic.to_owned(),
    };
    let answer = |run: &CurrencyRefreshStatusRow, name| answer_of_provider(Some(run), name).0;
    let failed = run("", "error", "nbk: timed out; exchange_rate: a key is required");
    assert_eq!(
        answer_of_provider(Some(&failed), "exchange_rate"),
        ("error".to_owned(), "a key is required".to_owned())
    );
    assert_eq!(answer(&failed, "nbk"), "error");
    assert_eq!(answer(&failed, "cbr"), "never");
    let first = run("nbk", "success", "");
    assert_eq!(answer(&first, "nbk"), "success");
    assert_eq!(answer(&first, "exchange_rate"), "never");
    let spare = run("exchange_rate", "success", "");
    assert_eq!(answer(&spare, "nbk"), "error");
    assert_eq!(answer_of_provider(None, "nbk").0, "never");
}
