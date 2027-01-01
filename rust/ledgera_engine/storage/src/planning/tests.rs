use super::*;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn distribution_rounds_to_whole_money_units_half_up() {
    assert_eq!(apply_pct(10_100, 5000), 5_100);
    assert_eq!(apply_pct(-10_100, 5000), -5_100);
    assert_eq!(apply_pct(10_049, 5000), 5_000);
    assert_eq!(round_money_minor_to_whole(12_695_250), 12_695_300);
    assert_eq!(round_money_minor_to_whole(-12_695_250), -12_695_300);
}

fn test_db_path(name: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    std::env::temp_dir()
        .join(format!("ledgera_{name}_{nanos}.db"))
        .to_string_lossy()
        .into_owned()
}

fn init_distribution_schema(db_path: &str) {
    let conn = Connection::open(db_path).expect("open test db");
    conn.execute_batch(
        "
        CREATE TABLE budgets (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            category TEXT NOT NULL,
            scope_type TEXT NOT NULL DEFAULT 'category',
            scope_value TEXT NOT NULL DEFAULT '',
            start_date TEXT NOT NULL,
            end_date TEXT NOT NULL,
            limit_base REAL NOT NULL,
            limit_base_minor INTEGER NOT NULL DEFAULT 0,
            include_mandatory INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE records (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            type TEXT NOT NULL,
            date TEXT NOT NULL,
            wallet_id INTEGER NOT NULL,
            transfer_id INTEGER,
            related_debt_id INTEGER,
            amount_original REAL NOT NULL,
            amount_original_minor INTEGER,
            currency TEXT NOT NULL,
            rate_at_operation REAL NOT NULL,
            rate_at_operation_text TEXT NOT NULL,
            amount_base REAL NOT NULL,
            amount_base_minor INTEGER,
            category TEXT NOT NULL,
            note TEXT NOT NULL DEFAULT '',
            period TEXT
        );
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
        CREATE TABLE schema_meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE tags (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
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
        CREATE TABLE distribution_items (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE,
            group_name TEXT NOT NULL DEFAULT '',
            sort_order INTEGER NOT NULL DEFAULT 0,
            pct REAL NOT NULL DEFAULT 0.0,
            pct_minor INTEGER NOT NULL DEFAULT 0,
            is_active INTEGER NOT NULL DEFAULT 1
        );
        CREATE TABLE distribution_subitems (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            item_id INTEGER NOT NULL,
            name TEXT NOT NULL,
            sort_order INTEGER NOT NULL DEFAULT 0,
            pct REAL NOT NULL DEFAULT 0.0,
            pct_minor INTEGER NOT NULL DEFAULT 0,
            is_active INTEGER NOT NULL DEFAULT 1,
            FOREIGN KEY(item_id) REFERENCES distribution_items(id) ON DELETE CASCADE,
            UNIQUE(item_id, name)
        );
        CREATE TABLE distribution_snapshots (
            month TEXT PRIMARY KEY,
            is_negative INTEGER NOT NULL DEFAULT 0,
            auto_fixed INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        CREATE TABLE distribution_snapshot_values (
            snapshot_month TEXT NOT NULL,
            column_key TEXT NOT NULL,
            column_label TEXT NOT NULL,
            column_order INTEGER NOT NULL,
            value_text TEXT NOT NULL,
            PRIMARY KEY(snapshot_month, column_key),
            FOREIGN KEY(snapshot_month) REFERENCES distribution_snapshots(month) ON DELETE CASCADE
        );
        ",
    )
    .expect("schema");
    conn.execute(
        "INSERT INTO schema_meta (key, value) VALUES ('base_currency', 'KZT')",
        [],
    )
    .expect("base currency");
    conn.execute(
        "INSERT INTO wallets (
            id, name, currency, initial_balance, initial_balance_minor, system, allow_negative, is_active
         ) VALUES (1, 'Cash', 'KZT', 1000.0, 100000, 1, 0, 1)",
        [],
    )
    .expect("wallet 1");
    conn.execute(
        "INSERT INTO wallets (
            id, name, currency, initial_balance, initial_balance_minor, system, allow_negative, is_active
         ) VALUES (2, 'Negative', 'KZT', 0.0, 0, 0, 1, 1)",
        [],
    )
    .expect("wallet 2");
    conn.execute(
        "INSERT INTO wallets (
            id, name, currency, initial_balance, initial_balance_minor, system, allow_negative, is_active
         ) VALUES (3, 'Inactive', 'KZT', 0.0, 0, 0, 0, 0)",
        [],
    )
    .expect("wallet 3");
}

fn test_debt(contact_name: &str, amount_minor: i64) -> DebtPayload {
    DebtPayload {
        id: 1,
        contact_name: contact_name.to_owned(),
        kind: "debt".to_owned(),
        total_amount_minor: amount_minor,
        remaining_amount_minor: amount_minor,
        currency: "KZT".to_owned(),
        interest_rate: 0.0,
        status: "open".to_owned(),
        created_at: "2026-03-01".to_owned(),
        closed_at: None,
    }
}

fn test_debt_record(record_type: &str, amount_minor: i64) -> DebtRecordPayload {
    DebtRecordPayload {
        record_type: record_type.to_owned(),
        date: "2026-03-01".to_owned(),
        wallet_id: 1,
        amount_original: minor_to_money_value(amount_minor),
        amount_original_minor: amount_minor,
        currency: "KZT".to_owned(),
        rate_at_operation: 1.0,
        rate_at_operation_text: "1.000000".to_owned(),
        amount_base: minor_to_money_value(amount_minor),
        amount_base_minor: amount_minor,
        category: "Debt".to_owned(),
        note: "Alice".to_owned(),
        period: None,
    }
}

fn test_payment(debt_id: i64, amount_minor: i64, write_off: bool) -> DebtPaymentPayload {
    DebtPaymentPayload {
        id: 1,
        debt_id,
        record_id: None,
        operation_type: if write_off {
            "debt_forgive"
        } else {
            "debt_repay"
        }
        .to_owned(),
        principal_paid_minor: amount_minor,
        is_write_off: write_off,
        payment_date: "2026-03-05".to_owned(),
    }
}

#[test]
fn distribution_crud_and_replace_structure_preserve_sequences() {
    let db_path = test_db_path("distribution_crud");
    init_distribution_schema(&db_path);
    let item =
        distribution_create_item(&db_path, "Needs", "", 0, 100.0, 10000).expect("create item");
    assert!(distribution_create_item(&db_path, "Invalid", "", 1, 100.01, 10001)
        .expect_err("percentage over 100")
        .contains("between 0.00 and 100.00"));
    assert!(distribution_update_item_pct(&db_path, item.id, -1.0, -100)
        .expect_err("negative percentage")
        .contains("between 0.00 and 100.00"));
    assert_eq!(item.id, 1);
    let subitem = distribution_create_subitem(&db_path, item.id, "Rent", 0, 100.0, 10000)
        .expect("create subitem");
    assert_eq!(subitem.id, 1);
    assert!(
        distribution_create_item(&db_path, "Needs", "", 1, 0.0, 0)
            .expect_err("duplicate")
            .contains("already exists")
    );
    let updated = distribution_update_item_name(&db_path, item.id, "Core").expect("rename");
    assert_eq!(updated.name, "Core");
    distribution_delete_subitem(&db_path, subitem.id).expect("delete subitem");
    assert!(
        distribution_subitem_rows(&db_path, item.id, false)
            .expect("subitems")
            .is_empty()
    );

    let replacement_item = DistributionItemPayload {
        id: 7,
        name: "Replacement".to_owned(),
        group_name: "".to_owned(),
        sort_order: 0,
        pct: 100.0,
        pct_minor: 10000,
        is_active: true,
        amount_base: 0.0,
        amount_minor: 0,
        subitems: Vec::new(),
    };
    let replacement_subitem = DistributionSubitemPayload {
        id: 9,
        item_id: 7,
        name: "Child".to_owned(),
        sort_order: 0,
        pct: 100.0,
        pct_minor: 10000,
        is_active: true,
        amount_base: 0.0,
        amount_minor: 0,
    };
    distribution_replace_structure(&db_path, &[replacement_item], &[replacement_subitem])
        .expect("replace");
    let created = distribution_create_item(&db_path, "Next", "", 1, 0.0, 0)
        .expect("create after replace");
    assert_eq!(created.id, 8);
    fs::remove_file(db_path).ok();
}

#[test]
fn distribution_frozen_rows_round_trip_and_auto_unfreeze_guard() {
    let db_path = test_db_path("distribution_snapshots");
    init_distribution_schema(&db_path);
    let row = FrozenDistributionPayload {
        month: "2026-03".to_owned(),
        column_order: vec!["month".to_owned(), "net_income".to_owned()],
        headings_by_column: vec![
            ("month".to_owned(), "Month".to_owned()),
            ("net_income".to_owned(), "Net income".to_owned()),
        ],
        values_by_column: vec![
            ("month".to_owned(), "2026-03".to_owned()),
            ("net_income".to_owned(), "1,000".to_owned()),
        ],
        is_negative: false,
        auto_fixed: true,
    };
    distribution_write_frozen_row(&db_path, &row).expect("write frozen");
    assert!(distribution_is_month_fixed(&db_path, "2026-03").expect("fixed"));
    assert!(distribution_is_month_auto_fixed(&db_path, "2026-03").expect("auto"));
    assert!(
        distribution_unfreeze_month(&db_path, "2026-03")
            .expect_err("auto-fixed")
            .contains("auto-fixed")
    );
    let rows = distribution_frozen_rows(&db_path, None, None).expect("frozen rows");
    assert_eq!(rows, vec![row]);
    fs::remove_file(db_path).ok();
}

#[test]
fn budget_crud_and_replace_rows_preserve_sequences() {
    let db_path = test_db_path("budget_crud");
    init_distribution_schema(&db_path);
    let budget = budget_create(
        &db_path,
        BudgetCreatePayload {
            category: "Food",
            scope_type: "category",
            scope_value: "Food",
            start_date: "2026-03-01",
            end_date: "2026-03-31",
            limit_base: 1000.0,
            limit_base_minor: 100000,
            include_mandatory: true,
        },
    )
    .expect("create budget");
    assert_eq!(budget.id, 1);
    assert_eq!(budget.limit_base_minor, 100000);
    let updated =
        budget_update_limit(&db_path, budget.id, 1250.0, 125000).expect("update limit");
    assert_eq!(updated.limit_base, 1250.0);
    assert_eq!(updated.limit_base_minor, 125000);
    assert!(
        budget_update_limit(&db_path, 999, 1.0, 100)
            .expect_err("missing update")
            .contains("Budget not found: 999")
    );
    budget_delete(&db_path, budget.id).expect("delete");
    assert!(budget_rows(&db_path).expect("rows").is_empty());
    assert!(
        budget_delete(&db_path, budget.id)
            .expect_err("missing delete")
            .contains("Budget not found: 1")
    );

    let replacement = BudgetPayload {
        id: 7,
        category: "Travel".to_owned(),
        start_date: "2026-04-01".to_owned(),
        end_date: "2026-04-30".to_owned(),
        limit_base: 500.0,
        limit_base_minor: 50000,
        include_mandatory: false,
        scope_type: "category".to_owned(),
        scope_value: "Travel".to_owned(),
    };
    budget_replace_rows(&db_path, &[replacement]).expect("replace");
    let created = budget_create(
        &db_path,
        BudgetCreatePayload {
            category: "Next",
            scope_type: "category",
            scope_value: "Next",
            start_date: "2026-05-01",
            end_date: "2026-05-31",
            limit_base: 100.0,
            limit_base_minor: 10000,
            include_mandatory: false,
        },
    )
    .expect("create after replace");
    assert_eq!(created.id, 8);
    let results = budget_results(&db_path, Some("2026-04-15")).expect("results");
    assert_eq!(results.len(), 2);
    let travel = results
        .iter()
        .find(|item| item.budget.id == 7)
        .expect("travel result");
    assert_eq!(travel.status, "active");
    assert_eq!(travel.pace_status, "on_track");
    assert_eq!(travel.spent_minor, 0);
    fs::remove_file(db_path).ok();
}

/// The boundaries of `domain/budget.py`: the share is rounded before it is compared,
/// and a budget without a limit is never overspent.
#[test]
fn budget_pace_matches_python_at_the_boundaries() {
    let db_path = test_db_path("budget_pace");
    init_distribution_schema(&db_path);
    let budget = |id: i64, category: &str, limit_base_minor: i64| BudgetPayload {
        id,
        category: category.to_owned(),
        start_date: "2026-04-01".to_owned(),
        end_date: "2026-04-30".to_owned(),
        limit_base: limit_base_minor as f64 / 100.0,
        limit_base_minor,
        include_mandatory: false,
        scope_type: "category".to_owned(),
        scope_value: category.to_owned(),
    };
    budget_replace_rows(
        &db_path,
        &[budget(1, "Food", 100_000), budget(2, "Travel", 1)],
    )
    .expect("replace");
    let conn = Connection::open(&db_path).expect("open");
    // The engine refuses such a limit, but an older ledger may hold one.
    conn.execute("UPDATE budgets SET limit_base = 0, limit_base_minor = 0 WHERE id = 2", [])
        .expect("no limit");
    let pace = |spent: f64| {
        conn.execute("DELETE FROM records", []).expect("clear");
        for category in ["Food", "Travel"] {
            conn.execute(
                "INSERT INTO records (type, date, wallet_id, amount_original, currency,
                                      rate_at_operation, rate_at_operation_text,
                                      amount_base, category)
                 VALUES ('expense', '2026-04-02', 1, ?1, 'KZT', 1.0, '1', ?1, ?2)",
                (spent, category),
            )
            .expect("spend");
        }
        crate::storage_clear_read_connection_cache();
        // Half of the month is gone.
        budget_results(&db_path, Some("2026-04-15"))
            .expect("results")
            .into_iter()
            .map(|result| (result.budget.id, result.usage_pct, result.pace_status))
            .collect::<Vec<_>>()
    };
    let empty = (2, 0.0, "on_track".to_owned());
    assert_eq!(pace(600.4), [(1, 60.0, "on_track".to_owned()), empty.clone()]);
    assert_eq!(pace(601.0), [(1, 60.1, "overpace".to_owned()), empty.clone()]);
    assert_eq!(pace(1000.0), [(1, 100.0, "overspent".to_owned()), empty]);
    drop(conn);
    fs::remove_file(db_path).ok();
}

#[test]
fn budget_overlap_helper_matches_period_contract() {
    let db_path = test_db_path("budget_overlap");
    init_distribution_schema(&db_path);
    budget_create(
        &db_path,
        BudgetCreatePayload {
            category: "Food",
            scope_type: "category",
            scope_value: "Food",
            start_date: "2026-03-01",
            end_date: "2026-03-31",
            limit_base: 1000.0,
            limit_base_minor: 100000,
            include_mandatory: false,
        },
    )
    .expect("create budget");
    assert!(
        budget_overlap_exists(
            &db_path,
            "category",
            "Food",
            "2026-03-15",
            "2026-04-15",
            None,
        )
        .expect("overlap")
    );
    assert!(
        !budget_overlap_exists(
            &db_path,
            "category",
            "Food",
            "2026-04-01",
            "2026-04-30",
            None,
        )
        .expect("adjacent")
    );
    fs::remove_file(db_path).ok();
}

#[test]
fn debt_create_payment_delete_and_replace_preserve_contracts() {
    let db_path = test_db_path("debt_write");
    init_distribution_schema(&db_path);
    let debt = debt_create_obligation(
        &db_path,
        &test_debt("Alice", 50_000),
        &test_debt_record("income", 50_000),
    )
    .expect("create debt");
    assert_eq!(debt.id, 1);
    assert_eq!(debt.remaining_amount_minor, 50_000);

    let payment = debt_register_payment(
        &db_path,
        debt.id,
        &test_payment(debt.id, 20_000, false),
        Some(&test_debt_record("expense", 20_000)),
    )
    .expect("register payment");
    assert_eq!(payment.id, 1);
    assert!(payment.record_id.is_some());
    let conn = Connection::open(&db_path).expect("open");
    assert_eq!(
        debt_from_conn(&conn, debt.id)
            .expect("debt")
            .remaining_amount_minor,
        30_000
    );
    let record_id = payment.record_id.expect("linked record");
    conn.execute(
        "INSERT INTO tags (id, name, color, usage_count, last_used_at)
         VALUES (1, 'debt-payment', '#5B8DEF', 1, '2026-03-05')",
        [],
    )
    .expect("tag");
    conn.execute(
        "INSERT INTO record_tags (record_id, tag_id) VALUES (?, 1)",
        [record_id],
    )
    .expect("record tag");
    drop(conn);

    let reopened = debt_delete_payment(&db_path, payment.id, true).expect("delete payment");
    assert_eq!(reopened.remaining_amount_minor, 50_000);
    assert!(
        debt_payment_rows(&db_path, Some(debt.id))
            .expect("payments")
            .is_empty()
    );
    let conn = Connection::open(&db_path).expect("open");
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM record_tags", [], |row| row
            .get::<_, i64>(0))
            .expect("record_tags"),
        0
    );
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM tags", [], |row| row.get::<_, i64>(0))
            .expect("tags"),
        0
    );
    drop(conn);

    let write_off = debt_register_payment(
        &db_path,
        debt.id,
        &test_payment(debt.id, 50_000, true),
        None,
    )
    .expect("write off");
    assert!(write_off.record_id.is_none());
    let conn = Connection::open(&db_path).expect("open");
    assert_eq!(
        debt_from_conn(&conn, debt.id).expect("debt").status,
        "closed"
    );

    let replacement_debt = DebtPayload {
        id: 7,
        contact_name: "Bob".to_owned(),
        kind: "loan".to_owned(),
        total_amount_minor: 10_000,
        remaining_amount_minor: 10_000,
        currency: "KZT".to_owned(),
        interest_rate: 0.0,
        status: "open".to_owned(),
        created_at: "2026-04-01".to_owned(),
        closed_at: None,
    };
    debt_replace_rows(&db_path, std::slice::from_ref(&replacement_debt), &[])
        .expect("replace debts");
    let next = debt_create_obligation(
        &db_path,
        &test_debt("Next", 10_000),
        &test_debt_record("income", 10_000),
    )
    .expect("create after replace");
    assert_eq!(next.id, 1);
    let conn = Connection::open(&db_path).unwrap();
    let debt_ids: Vec<i64> = {
        let mut stmt = conn.prepare("SELECT id FROM debts ORDER BY id").unwrap();
        stmt.query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    assert_eq!(debt_ids, vec![1, 2]);
    drop(conn);
    assert!(
        debt_delete(&db_path, 999)
            .expect_err("missing delete")
            .contains("Debt not found: 999")
    );
    fs::remove_file(db_path).ok();
}

#[test]
fn debt_delete_payment_rejects_linked_record_owned_by_another_contract() {
    let db_path = test_db_path("debt_delete_payment_corrupt_link");
    init_distribution_schema(&db_path);
    let debt = debt_create_obligation(
        &db_path,
        &test_debt("Alice", 50_000),
        &test_debt_record("income", 50_000),
    )
    .expect("create debt");
    let payment = debt_register_payment(
        &db_path,
        debt.id,
        &test_payment(debt.id, 20_000, false),
        Some(&test_debt_record("expense", 20_000)),
    )
    .expect("register payment");
    let conn = Connection::open(&db_path).expect("open");
    conn.execute(
        "INSERT INTO records (
            id, type, date, wallet_id, transfer_id, related_debt_id,
            amount_original, amount_original_minor, currency,
            rate_at_operation, rate_at_operation_text,
            amount_base, amount_base_minor, category, note
         )
         VALUES (
            99, 'income', '2026-03-05', 1, NULL, NULL,
            10.0, 1000, 'KZT', 1.0, '1',
            10.0, 1000, 'Other', 'Standalone'
         )",
        [],
    )
    .expect("standalone record");
    conn.execute(
        "UPDATE debt_payments SET record_id = 99 WHERE id = ?",
        [payment.id],
    )
    .expect("corrupt backlink");
    drop(conn);

    let error = debt_delete_payment(&db_path, payment.id, true).expect_err("reject");

    assert!(error.contains("does not belong to debt"));
    let conn = Connection::open(&db_path).expect("open");
    let standalone_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM records WHERE id = 99", [], |row| {
            row.get(0)
        })
        .expect("standalone survives");
    let payment_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM debt_payments WHERE id = ?",
            [payment.id],
            |row| row.get(0),
        )
        .expect("payment survives");
    let remaining: i64 = conn
        .query_row(
            "SELECT remaining_amount_minor FROM debts WHERE id = ?",
            [debt.id],
            |row| row.get(0),
        )
        .expect("remaining");
    assert_eq!(standalone_count, 1);
    assert_eq!(payment_count, 1);
    assert_eq!(remaining, 30_000);
    fs::remove_file(db_path).ok();
}

#[test]
fn debt_create_validates_and_links_open_records() {
    let db_path = test_db_path("debt_create_validated");
    init_distribution_schema(&db_path);

    let debt = debt_create(
        &db_path,
        &DebtCreatePayload {
            kind: "debt".to_owned(),
            contact_name: "Alice".to_owned(),
            wallet_id: 1,
            amount: "500.00".to_owned(),
            currency: "KZT".to_owned(),
            created_at: "2026-03-01".to_owned(),
            note: "".to_owned(),
        },
    )
    .expect("create debt");
    assert_eq!(debt.kind, "debt");
    assert_eq!(debt.total_amount_minor, 50_000);

    let conn = Connection::open(&db_path).expect("open");
    let linked: (String, i64, i64, String) = conn
        .query_row(
            "SELECT type, wallet_id, related_debt_id, category FROM records WHERE related_debt_id = ?",
            [debt.id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .expect("linked record");
    assert_eq!(linked, ("income".to_owned(), 1, debt.id, "Debt".to_owned()));
    drop(conn);

    let loan = debt_create(
        &db_path,
        &DebtCreatePayload {
            kind: "loan".to_owned(),
            contact_name: "Bob".to_owned(),
            wallet_id: 1,
            amount: "100.00".to_owned(),
            currency: "KZT".to_owned(),
            created_at: "2026-03-02".to_owned(),
            note: "Loan to Bob".to_owned(),
        },
    )
    .expect("create loan");
    let conn = Connection::open(&db_path).expect("open");
    let linked_type: String = conn
        .query_row(
            "SELECT type FROM records WHERE related_debt_id = ?",
            [loan.id],
            |row| row.get(0),
        )
        .expect("loan record");
    assert_eq!(linked_type, "expense");
    fs::remove_file(db_path).ok();
}

fn create_test_debt(db_path: &str, kind: &str, name: &str, amount: &str, date: &str) -> DebtPayload {
    debt_create(
        db_path,
        &DebtCreatePayload {
            kind: kind.to_owned(),
            contact_name: name.to_owned(),
            wallet_id: 1,
            amount: amount.to_owned(),
            currency: "KZT".to_owned(),
            created_at: date.to_owned(),
            note: "".to_owned(),
        },
    )
    .expect("create debt")
}

fn debt_update_request(debt_id: i64, name: &str, amount: &str, date: &str) -> DebtUpdatePayload {
    DebtUpdatePayload {
        debt_id,
        contact_name: name.to_owned(),
        amount: amount.to_owned(),
        created_at: date.to_owned(),
    }
}

#[test]
fn debt_update_edits_card_and_opening_record() {
    let db_path = test_db_path("debt_update_card");
    init_distribution_schema(&db_path);
    let debt = create_test_debt(&db_path, "debt", "Alice", "500.00", "2026-03-01");
    let payment = debt_register_payment_validated(
        &db_path,
        &DebtPaymentRequestPayload {
            debt_id: debt.id,
            wallet_id: Some(1),
            amount: "200.00".to_owned(),
            payment_date: "2026-03-05".to_owned(),
            note: "cash".to_owned(),
        },
    )
    .expect("payment");

    let updated = debt_update(
        &db_path,
        &debt_update_request(debt.id, "  Alice Smith ", "600", "2026-03-02"),
    )
    .expect("update debt");
    assert_eq!(updated.contact_name, "Alice Smith");
    assert_eq!(updated.created_at, "2026-03-02");
    assert_eq!(updated.total_amount_minor, 60_000);
    assert_eq!(updated.remaining_amount_minor, 40_000);
    assert_eq!(updated.status, "open");

    let conn = Connection::open(&db_path).expect("open");
    let opening: (String, i64, i64, String) = conn
        .query_row(
            "SELECT date, amount_base_minor, amount_original_minor, note
             FROM records WHERE related_debt_id = ?1 AND type = 'income'",
            [updated.id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .expect("opening record");
    assert_eq!(
        opening,
        ("2026-03-02".to_owned(), 60_000, 60_000, "Alice Smith".to_owned())
    );
    let payment_note: String = conn
        .query_row(
            "SELECT r.note FROM records r JOIN debt_payments p ON p.record_id = r.id
             WHERE p.id = ?1",
            [payment.id],
            |row| row.get(0),
        )
        .expect("payment record");
    assert_eq!(payment_note, "cash");
    drop(conn);
    fs::remove_file(db_path).ok();
}

#[test]
fn debt_update_keeps_custom_opening_note_and_renumbers_by_date() {
    let db_path = test_db_path("debt_update_renumber");
    init_distribution_schema(&db_path);
    create_test_debt(&db_path, "debt", "Alice", "100", "2026-03-01");
    let later = debt_create(
        &db_path,
        &DebtCreatePayload {
            kind: "loan".to_owned(),
            contact_name: "Bob".to_owned(),
            wallet_id: 1,
            amount: "50".to_owned(),
            currency: "KZT".to_owned(),
            created_at: "2026-03-10".to_owned(),
            note: "Lunch money".to_owned(),
        },
    )
    .expect("create loan");
    assert_eq!(later.id, 2);

    let moved = debt_update(&db_path, &debt_update_request(later.id, "Bobby", "50", "2026-02-01"))
        .expect("move loan earlier");
    assert_eq!(moved.id, 1);
    assert_eq!(moved.contact_name, "Bobby");
    let conn = Connection::open(&db_path).expect("open");
    let (note, date): (String, String) = conn
        .query_row(
            "SELECT note, date FROM records WHERE related_debt_id = ?1 AND type = 'expense'",
            [moved.id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("loan opening record");
    assert_eq!(note, "Lunch money");
    assert_eq!(date, "2026-02-01");
    let first_record_debt: i64 = conn
        .query_row("SELECT related_debt_id FROM records WHERE id = 1", [], |row| row.get(0))
        .expect("first record");
    assert_eq!(first_record_debt, moved.id);
    drop(conn);
    fs::remove_file(db_path).ok();
}

#[test]
fn debt_update_rejects_invalid_edits() {
    let db_path = test_db_path("debt_update_rejects");
    init_distribution_schema(&db_path);
    let debt = create_test_debt(&db_path, "debt", "Alice", "500", "2026-03-01");
    debt_register_payment_validated(
        &db_path,
        &DebtPaymentRequestPayload {
            debt_id: debt.id,
            wallet_id: Some(1),
            amount: "200".to_owned(),
            payment_date: "2026-03-05".to_owned(),
            note: "".to_owned(),
        },
    )
    .expect("payment");

    let error = |request: DebtUpdatePayload| debt_update(&db_path, &request).unwrap_err();
    assert_eq!(
        error(debt_update_request(debt.id, "  ", "500", "2026-03-01")),
        "Contact name is required"
    );
    assert_eq!(
        error(debt_update_request(debt.id, "Alice", "0", "2026-03-01")),
        "Amount must be positive"
    );
    assert_eq!(
        error(debt_update_request(debt.id, "Alice", "200", "2026-03-01")),
        "Amount must be greater than the amount already paid"
    );
    assert_eq!(
        error(debt_update_request(debt.id, "Alice", "500", "2026-03-06")),
        "Date cannot be later than the first payment"
    );
    assert!(error(debt_update_request(debt.id, "Alice", "500", "2026-13-01")).contains("month"));
    assert!(error(debt_update_request(99, "Alice", "500", "2026-03-01")).contains("not found"));

    // Wallet 1 holds 1000 + 500 - 200 = 1300; a 1400 loan would overdraw it.
    let loan = create_test_debt(&db_path, "loan", "Bob", "100", "2026-03-02");
    assert_eq!(
        error(debt_update_request(loan.id, "Bob", "1500", "2026-03-02")),
        "Insufficient funds in wallet \"Cash\""
    );

    let closed = debt_close_validated(
        &db_path,
        &DebtPaymentRequestPayload {
            debt_id: debt.id,
            wallet_id: Some(1),
            amount: "".to_owned(),
            payment_date: "2026-03-07".to_owned(),
            note: "".to_owned(),
        },
    )
    .expect("close");
    assert_eq!(closed.status, "closed");
    assert_eq!(
        error(debt_update_request(closed.id, "Alice", "600", "2026-03-01")),
        "Cannot change the amount of a closed debt"
    );
    let renamed = debt_update(&db_path, &debt_update_request(closed.id, "Alice B", "500", "2026-03-01"))
        .expect("rename closed debt");
    assert_eq!(renamed.contact_name, "Alice B");
    assert_eq!(renamed.status, "closed");
    assert_eq!(renamed.remaining_amount_minor, 0);
    fs::remove_file(db_path).ok();
}

#[test]
fn debt_payment_facade_validates_and_links_rows() {
    let db_path = test_db_path("debt_payment_validated");
    init_distribution_schema(&db_path);
    let debt = debt_create(
        &db_path,
        &DebtCreatePayload {
            kind: "debt".to_owned(),
            contact_name: "Alice".to_owned(),
            wallet_id: 1,
            amount: "500.00".to_owned(),
            currency: "KZT".to_owned(),
            created_at: "2026-03-01".to_owned(),
            note: "".to_owned(),
        },
    )
    .expect("create debt");

    let payment = debt_register_payment_validated(
        &db_path,
        &DebtPaymentRequestPayload {
            debt_id: debt.id,
            wallet_id: Some(1),
            amount: "200.00".to_owned(),
            payment_date: "2026-03-05".to_owned(),
            note: "cash".to_owned(),
        },
    )
    .expect("payment");
    assert_eq!(payment.operation_type, "debt_repay");
    assert!(!payment.is_write_off);
    assert!(payment.record_id.is_some());
    let conn = Connection::open(&db_path).expect("open");
    assert_eq!(
        conn.query_row(
            "SELECT type, wallet_id, related_debt_id, category FROM records WHERE id = ?",
            [payment.record_id.expect("record")],
            |row| Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
            )),
        )
        .expect("linked record"),
        ("expense".to_owned(), 1, debt.id, "Debt payment".to_owned())
    );
    drop(conn);
    assert_eq!(
        debt_from_conn(&Connection::open(&db_path).expect("open"), debt.id)
            .expect("debt")
            .remaining_amount_minor,
        30_000
    );

    let write_off = debt_register_write_off_validated(
        &db_path,
        &DebtPaymentRequestPayload {
            debt_id: debt.id,
            wallet_id: None,
            amount: "300.00".to_owned(),
            payment_date: "2026-03-06".to_owned(),
            note: "".to_owned(),
        },
    )
    .expect("write off");
    assert_eq!(write_off.operation_type, "debt_forgive");
    assert!(write_off.is_write_off);
    assert!(write_off.record_id.is_none());
    let closed = debt_from_conn(&Connection::open(&db_path).expect("open"), debt.id)
        .expect("closed debt");
    assert_eq!(closed.status, "closed");
    assert_eq!(closed.closed_at.as_deref(), Some("2026-03-06"));

    let loan = debt_create(
        &db_path,
        &DebtCreatePayload {
            kind: "loan".to_owned(),
            contact_name: "Bob".to_owned(),
            wallet_id: 1,
            amount: "100.00".to_owned(),
            currency: "KZT".to_owned(),
            created_at: "2026-03-01".to_owned(),
            note: "".to_owned(),
        },
    )
    .expect("create loan");
    let closed_loan = debt_close_validated(
        &db_path,
        &DebtPaymentRequestPayload {
            debt_id: loan.id,
            wallet_id: Some(1),
            amount: "1.00".to_owned(),
            payment_date: "2026-03-07".to_owned(),
            note: "close".to_owned(),
        },
    )
    .expect("close loan");
    assert_eq!(closed_loan.status, "closed");
    let loan_payment = debt_payment_rows(&db_path, Some(loan.id))
        .expect("loan payments")
        .into_iter()
        .next()
        .expect("loan payment");
    assert_eq!(loan_payment.operation_type, "loan_collect");

    fs::remove_file(db_path).ok();
}

#[test]
fn debt_payment_facade_rejects_invalid_inputs() {
    let db_path = test_db_path("debt_payment_invalid");
    init_distribution_schema(&db_path);
    let debt = debt_create(
        &db_path,
        &DebtCreatePayload {
            kind: "debt".to_owned(),
            contact_name: "Alice".to_owned(),
            wallet_id: 1,
            amount: "200.00".to_owned(),
            currency: "KZT".to_owned(),
            created_at: "2026-03-01".to_owned(),
            note: "".to_owned(),
        },
    )
    .expect("create debt");
    let request =
        |amount: &str, wallet_id: Option<i64>, date: &str| DebtPaymentRequestPayload {
            debt_id: debt.id,
            wallet_id,
            amount: amount.to_owned(),
            payment_date: date.to_owned(),
            note: "".to_owned(),
        };
    assert!(
        debt_register_payment_validated(&db_path, &request("0", Some(1), "2026-03-05"))
            .expect_err("zero")
            .contains("positive")
    );
    assert!(
        debt_register_payment_validated(&db_path, &request("300.00", Some(1), "2026-03-05"))
            .expect_err("too much")
            .contains("exceeds")
    );
    assert!(
        debt_register_payment(
            &db_path,
            debt.id,
            &test_payment(debt.id, 30_000, false),
            None
        )
        .expect_err("raw too much")
        .contains("exceeds")
    );
    assert!(
        debt_register_payment(
            &db_path,
            debt.id,
            &test_payment(debt.id + 1, 1_000, false),
            None
        )
        .expect_err("raw mismatch")
        .contains("does not match")
    );
    assert!(
        debt_register_payment_validated(&db_path, &request("1.00", Some(1), "2999-01-01"))
            .expect_err("future")
            .contains("future")
    );
    assert!(
        debt_register_payment_validated(&db_path, &request("1.00", None, "2026-03-05"))
            .expect_err("wallet required")
            .contains("Wallet is required")
    );
    assert!(
        debt_register_payment_validated(&db_path, &request("1.00", Some(3), "2026-03-05"))
            .expect_err("inactive")
            .contains("inactive")
    );
    let conn = Connection::open(&db_path).expect("open");
    conn.execute(
        "INSERT INTO records (
            type, date, wallet_id, amount_original, amount_original_minor,
            currency, rate_at_operation, rate_at_operation_text,
            amount_base, amount_base_minor, category
         ) VALUES ('expense', '2026-03-02', 1, 1199.0, 119900, 'KZT', 1.0, '1', 1199.0, 119900, 'Drain')",
        [],
    )
    .expect("drain");
    drop(conn);
    assert!(
        debt_register_payment_validated(&db_path, &request("2.00", Some(1), "2026-03-05"))
            .expect_err("insufficient")
            .contains("Insufficient funds")
    );
    debt_register_write_off_validated(
        &db_path,
        &DebtPaymentRequestPayload {
            debt_id: debt.id,
            wallet_id: None,
            amount: "200.00".to_owned(),
            payment_date: "2026-03-06".to_owned(),
            note: "".to_owned(),
        },
    )
    .expect("close");
    assert!(
        debt_register_write_off_validated(
            &db_path,
            &DebtPaymentRequestPayload {
                debt_id: debt.id,
                wallet_id: None,
                amount: "1.00".to_owned(),
                payment_date: "2026-03-07".to_owned(),
                note: "".to_owned(),
            },
        )
        .expect_err("closed")
        .contains("already closed")
    );

    fs::remove_file(db_path).ok();
}

#[test]
fn debt_create_rejects_invalid_inputs() {
    let db_path = test_db_path("debt_create_invalid");
    init_distribution_schema(&db_path);
    let request = |kind: &str,
                   contact_name: &str,
                   wallet_id: i64,
                   amount: &str,
                   currency: &str,
                   created_at: &str| {
        DebtCreatePayload {
            kind: kind.to_owned(),
            contact_name: contact_name.to_owned(),
            wallet_id,
            amount: amount.to_owned(),
            currency: currency.to_owned(),
            created_at: created_at.to_owned(),
            note: "".to_owned(),
        }
    };
    assert!(
        debt_create(&db_path, &request("debt", "", 1, "10", "KZT", "2026-03-01"))
            .expect_err("blank contact")
            .contains("Contact name")
    );
    assert!(
        debt_create(&db_path, &request("debt", "A", 1, "0", "KZT", "2026-03-01"))
            .expect_err("zero amount")
            .contains("positive")
    );
    assert!(
        debt_create(
            &db_path,
            &request("debt", "A", 3, "10", "KZT", "2026-03-01")
        )
        .expect_err("inactive")
        .contains("inactive")
    );
    assert!(
        debt_create(
            &db_path,
            &request("loan", "A", 1, "2000", "KZT", "2026-03-01")
        )
        .expect_err("insufficient")
        .contains("Insufficient funds")
    );
    assert!(
        debt_create(
            &db_path,
            &request("debt", "A", 1, "10", "KZT", "9999-01-01")
        )
        .expect_err("future")
        .contains("future")
    );
    fs::remove_file(db_path).ok();
}

/// Wallet 4 holds 100 USD in a KZT ledger; 1 USD is 500 KZT from March 1 and 520 from March 10.
fn foreign_debt_db(name: &str) -> String {
    let db_path = crate::test_support::wallet_series_test_db(name);
    open_sqlite_connection(&db_path)
        .expect("open")
        .execute_batch(
            "UPDATE wallets SET initial_balance = 1000, initial_balance_minor = 100000
             WHERE id = 1;
             INSERT INTO wallets
                 (id, name, currency, initial_balance, initial_balance_minor, allow_negative)
             VALUES (2, 'Negative', 'KZT', 0, 0, 1), (4, 'Dollars', 'USD', 100, 10000, 0);",
        )
        .expect("wallets");
    for (date, rate) in [("2026-03-01", "500"), ("2026-03-10", "520")] {
        crate::upsert_currency_rate(
            &db_path,
            &crate::CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: rate.to_owned(),
                effective_date: date.to_owned(),
                source: "manual".to_owned(),
            },
        )
        .expect("rate");
    }
    db_path
}

fn foreign_debt_request(kind: &str, wallet_id: i64, amount: &str, currency: &str) -> DebtCreatePayload {
    DebtCreatePayload {
        kind: kind.to_owned(),
        contact_name: "Alice".to_owned(),
        wallet_id,
        amount: amount.to_owned(),
        currency: currency.to_owned(),
        created_at: "2026-03-02".to_owned(),
        note: String::new(),
    }
}

fn payment_request(debt_id: i64, wallet_id: i64, amount: &str) -> DebtPaymentRequestPayload {
    DebtPaymentRequestPayload {
        debt_id,
        wallet_id: Some(wallet_id),
        amount: amount.to_owned(),
        payment_date: "2026-03-11".to_owned(),
        note: String::new(),
    }
}

/// (original minor, currency, rate, base minor) of each record, in id order.
fn record_amounts(db_path: &str) -> Vec<(i64, String, f64, i64)> {
    let conn = open_sqlite_connection(db_path).expect("open");
    let mut stmt = conn
        .prepare(
            "SELECT amount_original_minor, currency, rate_at_operation, amount_base_minor
             FROM records ORDER BY id",
        )
        .expect("prepare");
    stmt.query_map([], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    })
    .expect("query")
    .collect::<Result<Vec<_>, _>>()
    .expect("rows")
}

#[test]
fn foreign_debt_records_use_the_rate_of_their_date() {
    let db_path = foreign_debt_db("foreign_debt_rates");
    let debt = debt_create(&db_path, &foreign_debt_request("debt", 4, "50", "USD")).expect("debt");
    assert_eq!((debt.total_amount_minor, debt.currency.as_str()), (5000, "USD"));

    debt_register_payment_validated(&db_path, &payment_request(debt.id, 4, "20")).expect("pay");
    let edited = debt_update(
        &db_path,
        &debt_update_request(debt.id, "Alice", "60", "2026-03-02"),
    )
    .expect("edit");
    assert_eq!((edited.total_amount_minor, edited.remaining_amount_minor), (6000, 4000));
    let closed =
        debt_close_validated(&db_path, &payment_request(debt.id, 4, "40")).expect("close");
    assert_eq!(closed.status, "closed");

    assert_eq!(
        record_amounts(&db_path),
        vec![
            (6000, "USD".to_owned(), 500.0, 3_000_000),
            (2000, "USD".to_owned(), 520.0, 1_040_000),
            (4000, "USD".to_owned(), 520.0, 2_080_000),
        ]
    );
    crate::test_support::remove_test_db(&db_path);
}

#[test]
fn debt_funds_are_checked_in_the_wallet_currency() {
    let db_path = foreign_debt_db("foreign_debt_funds");
    // 100 USD are 52 000 KZT at the current rate; on the day of the debts a dollar was 500.
    let refused = |request: DebtCreatePayload, wallet: &str| {
        assert_eq!(
            debt_create(&db_path, &request).expect_err("too much"),
            format!("Insufficient funds in wallet \"{wallet}\"")
        );
    };
    refused(foreign_debt_request("loan", 4, "100.01", "USD"), "Dollars");
    refused(foreign_debt_request("loan", 4, "52010", "KZT"), "Dollars");
    refused(foreign_debt_request("loan", 1, "2.01", "USD"), "Main Wallet");
    assert!(record_amounts(&db_path).is_empty());

    // 200 KZT leave a dollar wallet 99.62 USD, not -100 as the raw numbers would say.
    debt_create(&db_path, &foreign_debt_request("loan", 4, "200", "KZT")).expect("KZT loan");
    let loan =
        debt_create(&db_path, &foreign_debt_request("loan", 4, "90", "USD")).expect("USD loan");
    assert_eq!(
        debt_update(&db_path, &debt_update_request(loan.id, "Alice", "100", "2026-03-02"))
            .expect_err("raise"),
        "Insufficient funds in wallet \"Dollars\""
    );
    let debt = debt_create(&db_path, &foreign_debt_request("debt", 2, "10", "USD")).expect("debt");
    for error in [
        debt_register_payment_validated(&db_path, &payment_request(debt.id, 4, "10"))
            .map(|_| ())
            .expect_err("pay"),
        debt_close_validated(&db_path, &payment_request(debt.id, 4, "10"))
            .map(|_| ())
            .expect_err("close"),
    ] {
        assert_eq!(error, "Insufficient funds in wallet \"Dollars\"");
    }
    crate::test_support::remove_test_db(&db_path);
}

#[test]
fn foreign_debt_without_a_rate_is_refused_and_leaves_nothing() {
    let db_path = foreign_debt_db("foreign_debt_no_rate");
    let error = debt_create(&db_path, &foreign_debt_request("debt", 1, "10", "EUR"))
        .expect_err("no EUR rate");
    assert!(error.contains("No currency rate for EUR on 2026-03-02"), "{error}");
    assert!(debt_rows(&db_path).expect("debts").is_empty());
    assert!(record_amounts(&db_path).is_empty());
    crate::test_support::remove_test_db(&db_path);
}
