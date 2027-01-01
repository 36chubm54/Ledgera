use super::*;
use crate::test_support::*;
use rusqlite::Connection;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn import_export_mandatory_csv_replaces_templates_and_normalizes_ids() {
    let db_path = create_balance_test_db();
    let path = temp_test_path("ledgera_mandatory_import", "csv");
    fs::write(
        &path,
        "type,date,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,period\n\
mandatory_expense,2026-03-01,1,Rent,-100,KZT,1,100,,monthly\n\
mandatory_expense,,2,Phone,25,KZT,1,25,Mobile,weekly\n",
    )
    .unwrap();

    let preview = preview_import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap();
    assert_eq!(preview.imported, 2);
    assert!(preview.errors.is_empty());
    assert_eq!(mandatory_expense_rows(&db_path).unwrap().len(), 1);

    let result = import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap();
    assert_eq!(result.imported, 2);
    let templates = mandatory_expense_rows(&db_path).unwrap();
    assert_eq!(
        templates.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(templates[0].note, "Rent");
    assert!(templates[0].auto_pay);
    assert_eq!(templates[0].amount_base, 10000);
    assert!(!templates[1].auto_pay);

    let export_path = temp_test_path("ledgera_mandatory_export", "csv");
    let export = export_mandatory_csv(&db_path, export_path.to_str().unwrap()).unwrap();
    assert_eq!(export.exported_rows, 2);
    let exported = fs::read_to_string(&export_path).unwrap();
    assert!(exported.starts_with(
        "type,date,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,description,period"
    ));
    assert!(
        exported
            .contains("mandatory_expense,2026-03-01,1,Rent,100.00,KZT,1,100.00,Rent,monthly")
    );

    let _ = fs::remove_file(path);
    let _ = fs::remove_file(export_path);
    remove_test_db(&db_path);
}

#[test]
fn import_export_mandatory_xlsx_uses_python_style_sheet() {
    let db_path = create_balance_test_db();
    let import_path = temp_test_path("ledgera_mandatory_import", "xlsx");
    write_mandatory_xlsx_fixture(
        &import_path,
        &[
            vec![
                "mandatory_expense",
                "2026-04-01",
                "1",
                "Utilities",
                "50",
                "KZT",
                "1",
                "50",
                "Internet",
                "monthly",
            ],
            vec![
                "mandatory_expense",
                "",
                "2",
                "Gym",
                "30",
                "KZT",
                "1",
                "30",
                "Membership",
                "yearly",
            ],
        ],
    );

    let preview =
        preview_import_mandatory_xlsx(&db_path, import_path.to_str().unwrap()).unwrap();
    assert_eq!(preview.imported, 2);
    import_mandatory_xlsx(&db_path, import_path.to_str().unwrap()).unwrap();
    let templates = mandatory_expense_rows(&db_path).unwrap();
    assert_eq!(templates.len(), 2);
    assert_eq!(templates[0].category, "Utilities");
    assert_eq!(templates[1].period, "yearly");

    let export_path = temp_test_path("ledgera_mandatory_export", "xlsx");
    let export = export_mandatory_xlsx(&db_path, export_path.to_str().unwrap()).unwrap();
    assert_eq!(export.exported_rows, 2);
    let sheet_xml = xlsx_entry_text(&export_path, "xl/worksheets/sheet1.xml");
    assert!(sheet_xml.contains("<sheetViews><sheetView"));
    assert!(sheet_xml.contains("<pane ySplit=\"1\" topLeftCell=\"A2\""));
    assert!(sheet_xml.contains("<autoFilter ref=\"A1:J3\""));
    let styles_xml = xlsx_entry_text(&export_path, "xl/styles.xml");
    assert!(styles_xml.contains("1F4E78"));
    assert!(styles_xml.contains("#,##0.00"));

    let _ = fs::remove_file(import_path);
    let _ = fs::remove_file(export_path);
    remove_test_db(&db_path);
}

#[test]
fn import_mandatory_rejects_invalid_rows_without_replacing_existing_templates() {
    let db_path = create_balance_test_db();
    let path = temp_test_path("ledgera_mandatory_invalid", "csv");
    fs::write(
        &path,
        "type,date,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,period\n\
mandatory_expense,2026-02-30,1,Rent,100,KZT,1,100,Rent,monthly\n\
mandatory_expense,,99,Phone,25,KZT,1,25,Mobile,weekly\n\
expense,,1,Food,10,KZT,1,10,Wrong,monthly\n",
    )
    .unwrap();

    let preview = preview_import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap();
    assert_eq!(preview.imported, 0);
    assert_eq!(preview.skipped, 3);
    assert!(preview.blocking_errors);
    assert!(
        preview
            .errors
            .iter()
            .any(|error| error.contains("Date day"))
    );
    assert!(
        preview
            .errors
            .iter()
            .any(|error| error.contains("wallet not found"))
    );
    assert!(
        preview
            .errors
            .iter()
            .any(|error| error.contains("unsupported type"))
    );
    let before = mandatory_expense_rows(&db_path).unwrap();
    let error = import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap_err();
    assert!(error.contains("Mandatory import contains validation errors"));
    assert_eq!(mandatory_expense_rows(&db_path).unwrap(), before);

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_mandatory_rejects_empty_files_without_replacing_existing_templates() {
    let db_path = create_balance_test_db();
    let path = temp_test_path("ledgera_mandatory_empty", "csv");
    fs::write(
        &path,
        "type,date,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,period\n",
    )
    .unwrap();

    let before = mandatory_expense_rows(&db_path).unwrap();
    let preview = preview_import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap();
    assert_eq!(preview.imported, 0);
    assert_eq!(preview.skipped, 0);
    assert!(preview.blocking_errors);
    assert!(
        preview
            .errors
            .iter()
            .any(|error| error.contains("Mandatory import contains no templates"))
    );

    let error = import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap_err();
    assert!(error.contains("Mandatory import contains no templates"));
    assert_eq!(mandatory_expense_rows(&db_path).unwrap(), before);

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_export_records_csv_writes_operations_owned_rows_and_aggregate_transfer() {
    let db_path = create_balance_test_db();
    let path = std::env::temp_dir().join(format!(
        "ledgera_ops_export_{}.csv",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::write(&path, "stale export").unwrap();

    let result = export_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(result.exported_rows, 4);
    let contents = fs::read_to_string(&path).unwrap();
    assert!(!contents.contains("stale export"));
    assert!(contents.contains("date,type,wallet_id,category"));
    assert_eq!(contents.matches(",transfer,").count(), 1);
    assert!(contents.contains("Move to card"));
    assert!(contents.contains("mandatory_expense"));
    assert!(contents.contains("2026-01-03,mandatory_expense,2,Rent"));
    assert!(contents.contains("Monthly,,monthly,3"));

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_export_records_csv_round_trips_debt_linked_rows() {
    let db_path = create_balance_test_db();
    let conn = Connection::open(&db_path).unwrap();
    insert_test_debt(&conn, 1, "Alex");
    insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt opening");
    drop(conn);

    let path = temp_test_path("ledgera_ops_export_debt", "csv");
    export_records_csv(&db_path, path.to_str().unwrap()).unwrap();
    let contents = fs::read_to_string(&path).unwrap();
    assert!(contents.contains("record_id,related_debt_id,transfer_id"));
    assert!(contents.contains("Debt opening"));
    assert!(contents.contains(",6,1,,,"));

    let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(result.imported, 5);
    assert_eq!(result.skipped, 0);
    let records = record_list_rows(&db_path).unwrap();
    let debt_records: Vec<_> = records
        .iter()
        .filter(|record| record.related_debt_id == Some(1))
        .collect();
    assert_eq!(debt_records.len(), 1);
    assert_eq!(debt_records[0].note, "Debt opening");
    let payment_record_id: i64 = Connection::open(&db_path)
        .unwrap()
        .query_row(
            "SELECT record_id FROM debt_payments WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(payment_record_id, debt_records[0].id);

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_records_csv_remaps_debt_payment_by_semantics_when_record_id_drifted() {
    let db_path = create_balance_test_db();
    let conn = Connection::open(&db_path).unwrap();
    insert_test_debt(&conn, 1, "Alex");
    conn.execute(
        "INSERT INTO records (
            id, type, date, wallet_id, related_debt_id,
            amount_original, amount_original_minor, currency,
            rate_at_operation, rate_at_operation_text,
            amount_base, amount_base_minor, category, note
         )
         VALUES (
            8, 'expense', '2026-01-06', 1, 1,
            50.0, 5000, 'KZT', 1.0, '1.000000',
            50.0, 5000, 'Debt payment', 'Repay Alex'
         )",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO debt_payments (
            id, debt_id, record_id, operation_type,
            principal_paid_minor, is_write_off, payment_date
         )
         VALUES (1, 1, 99, 'debt_repay', 5000, 0, '2026-01-06')",
        [],
    )
    .unwrap();
    drop(conn);
    let path = temp_test_path("ledgera_ops_import_drifted_debt_payment", "csv");
    fs::write(
        &path,
        concat!(
            "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,record_id,related_debt_id,transfer_id,from_wallet_id,to_wallet_id\n",
            "2026-01-06,expense,1,Debt payment,50,KZT,1,50,Repay Alex,,,8,1,,,\n"
        ),
    )
    .unwrap();

    let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
    assert_eq!(preview.skipped, 0);
    assert!(!preview.blocking_errors);
    let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(result.imported, 1);
    let conn = Connection::open(&db_path).unwrap();
    let payment_record_id: i64 = conn
        .query_row(
            "SELECT record_id FROM debt_payments WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let linked_record: (String, i64) = conn
        .query_row(
            "SELECT note, related_debt_id FROM records WHERE id = ?1",
            [payment_record_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(linked_record, ("Repay Alex".to_owned(), 1));

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_records_csv_leaves_a_payment_on_its_own_record_beside_an_equal_one() {
    let db_path = create_balance_test_db();
    let conn = Connection::open(&db_path).unwrap();
    insert_test_debt(&conn, 1, "Alex");
    conn.execute(
        "INSERT INTO records (
            id, type, date, wallet_id, related_debt_id,
            amount_original, amount_original_minor, currency,
            rate_at_operation, rate_at_operation_text,
            amount_base, amount_base_minor, category, note
         )
         VALUES (
            7, 'expense', '2026-01-06', 1, 1,
            50.0, 5000, 'KZT', 1.0, '1.000000',
            50.0, 5000, 'Debt payment', 'Existing repay'
         )",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO records (
            id, type, date, wallet_id, related_debt_id,
            amount_original, amount_original_minor, currency,
            rate_at_operation, rate_at_operation_text,
            amount_base, amount_base_minor, category, note
         )
         VALUES (
            8, 'expense', '2026-01-06', 1, 1,
            50.0, 5000, 'KZT', 1.0, '1.000000',
            50.0, 5000, 'Debt payment', 'Imported repay'
         )",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO debt_payments (
            id, debt_id, record_id, operation_type,
            principal_paid_minor, is_write_off, payment_date
         )
         VALUES (1, 1, 7, 'debt_repay', 5000, 0, '2026-01-06')",
        [],
    )
    .unwrap();
    drop(conn);
    let path = temp_test_path("ledgera_ops_import_existing_other_debt_payment", "csv");
    fs::write(
        &path,
        concat!(
            "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,record_id,related_debt_id,transfer_id,from_wallet_id,to_wallet_id\n",
            "2026-01-06,expense,1,Debt payment,50,KZT,1,50,Imported repay,,,8,1,,,\n"
        ),
    )
    .unwrap();

    let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    assert!(!preview.blocking_errors);
    import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
    let payment_note: String = Connection::open(&db_path)
        .unwrap()
        .query_row(
            "SELECT note FROM records JOIN debt_payments ON record_id = records.id",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(payment_note, "Existing repay");

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_records_csv_keeps_a_debt_record_without_a_payment_unlinked() {
    let db_path = create_balance_test_db();
    let conn = Connection::open(&db_path).unwrap();
    insert_test_debt(&conn, 1, "Alex");
    conn.execute(
        "INSERT INTO records (
            id, type, date, wallet_id, related_debt_id,
            amount_original, amount_original_minor, currency,
            rate_at_operation, rate_at_operation_text,
            amount_base, amount_base_minor, category, note
         )
         VALUES (
            8, 'expense', '2026-01-06', 1, 1,
            50.0, 5000, 'KZT', 1.0, '1.000000',
            50.0, 5000, 'Debt payment', 'Orphan repay'
         )",
        [],
    )
    .unwrap();
    drop(conn);
    let path = temp_test_path("ledgera_ops_import_orphan_debt_payment", "csv");
    fs::write(
        &path,
        concat!(
            "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,record_id,related_debt_id,transfer_id,from_wallet_id,to_wallet_id\n",
            "2026-01-06,expense,1,Debt payment,50,KZT,1,50,Orphan repay,,,8,1,,,\n"
        ),
    )
    .unwrap();

    let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    assert!(!preview.blocking_errors);
    import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
    let payment_count: i64 = Connection::open(&db_path)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM debt_payments", [], |row| row.get(0))
        .unwrap();
    assert_eq!(payment_count, 0);

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_export_records_csv_round_trips_debt_opening_rows_without_history() {
    let db_path = create_balance_test_db();
    let conn = Connection::open(&db_path).unwrap();
    insert_test_debt(&conn, 1, "Alex");
    insert_test_debt_opening_record(&conn, 1, 6, "Debt opening");
    drop(conn);

    let path = temp_test_path("ledgera_ops_export_debt_opening", "csv");
    export_records_csv(&db_path, path.to_str().unwrap()).unwrap();
    let contents = fs::read_to_string(&path).unwrap();
    assert!(contents.contains("Debt opening"));
    assert!(contents.contains(",6,1,,,"));

    let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(result.imported, 5);
    assert_eq!(result.skipped, 0);
    let records = record_list_rows(&db_path).unwrap();
    let debt_records: Vec<_> = records
        .iter()
        .filter(|record| record.related_debt_id == Some(1))
        .collect();
    assert_eq!(debt_records.len(), 1);
    assert_eq!(debt_records[0].note, "Debt opening");
    let payment_count: i64 = Connection::open(&db_path)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM debt_payments", [], |row| row.get(0))
        .unwrap();
    assert_eq!(payment_count, 0);

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

/// Every debt-linked record with its payment, by content.
fn debt_links(db_path: &str) -> Vec<(String, String, String, Option<i64>)> {
    let conn = Connection::open(db_path).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT r.type, r.date, r.note, p.id FROM records r
             LEFT JOIN debt_payments p ON p.record_id = r.id
             WHERE r.related_debt_id IS NOT NULL ORDER BY r.date, r.note",
        )
        .unwrap();
    stmt.query_map([], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    })
    .unwrap()
    .collect::<Result<Vec<_>, _>>()
    .unwrap()
}

#[test]
fn debt_rows_find_their_records_after_the_numbers_moved() {
    for moved in [1, -1] {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        conn.execute_batch(
            "UPDATE debts SET total_amount_minor = 30000, remaining_amount_minor = 20000,
                    created_at = '2026-01-05' WHERE id = 1;
             INSERT INTO records (id, type, date, wallet_id, related_debt_id, amount_original,
                    amount_original_minor, currency, rate_at_operation, rate_at_operation_text,
                    amount_base, amount_base_minor, category, note)
             VALUES (20, 'income', '2026-01-05', 1, 1, 300.0, 30000, 'KZT', 1.0, '1.000000', 300.0, 30000, 'Debt', 'Opening'),
                    (21, 'expense', '2026-01-06', 1, 1, 50.0, 5000, 'KZT', 1.0, '1.000000', 50.0, 5000, 'Debt payment', 'First'),
                    (22, 'expense', '2026-01-06', 1, 1, 50.0, 5000, 'KZT', 1.0, '1.000000', 50.0, 5000, 'Debt payment', 'Second');
             INSERT INTO debt_payments (id, debt_id, record_id, operation_type, principal_paid_minor, is_write_off, payment_date)
             VALUES (1, 1, 21, 'debt_repay', 5000, 0, '2026-01-06'),
                    (2, 1, 22, 'debt_repay', 5000, 0, '2026-01-06');",
        )
        .unwrap();
        let path = temp_test_path("ledgera_ops_import_moved", "csv");
        export_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        let exported = debt_links(&db_path);
        // What renumbering by date does to the three records.
        conn.execute_batch(&format!(
            "PRAGMA foreign_keys = OFF;
             UPDATE records SET id = id + 100 WHERE id >= 20;
             UPDATE debt_payments SET record_id = record_id + 100;
             UPDATE records SET id = id - 100 + ({moved}) WHERE id >= 120;
             UPDATE debt_payments SET record_id = record_id - 100 + ({moved});"
        ))
        .unwrap();
        drop(conn);

        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.errors, Vec::<String>::new());
        let content = |links: &[(String, String, String, Option<i64>)]| {
            links
                .iter()
                .map(|link| (link.0.clone(), link.1.clone(), link.2.clone(), link.3.is_some()))
                .collect::<Vec<_>>()
        };
        let imported = debt_links(&db_path);
        assert_eq!(content(&imported), content(&exported), "moved by {moved}");
        let payments: HashSet<_> = imported.iter().filter_map(|link| link.3).collect();
        assert_eq!(payments, HashSet::from([1, 2]));

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }
}

#[test]
fn operations_of_a_deleted_wallet_survive_a_round_trip() {
    let db_path = create_balance_test_db();
    let path = temp_test_path("ledgera_ops_import_deleted_wallet", "csv");
    let journal = |db_path: &str| {
        record_list_rows(db_path)
            .unwrap()
            .into_iter()
            .map(|record| (record.date, record.wallet_id, format!("{:.2}", record.amount_base)))
            .collect::<Vec<_>>()
    };
    Connection::open(&db_path)
        .unwrap()
        .execute("UPDATE wallets SET is_active = 0 WHERE id = 2", [])
        .unwrap();
    let mut before = journal(&db_path);
    assert!(before.iter().any(|record| record.1 == 2));
    export_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(result.skipped, 0);
    let mut after = journal(&db_path);
    before.sort();
    after.sort();
    assert_eq!(after, before);

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_export_records_csv_round_trips_mandatory_expense_rows() {
    let db_path = create_balance_test_db();
    let path = temp_test_path("ledgera_ops_export_mandatory", "csv");
    export_records_csv(&db_path, path.to_str().unwrap()).unwrap();
    let contents = fs::read_to_string(&path).unwrap();
    assert!(contents.contains("mandatory_expense"));
    assert!(contents.contains(",mandatory_expense,2,Rent"));
    assert!(contents.contains("Monthly,,monthly,3"));

    let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(result.imported, 4);
    assert_eq!(result.skipped, 0);
    let records = record_list_rows(&db_path).unwrap();
    let mandatory_rows: Vec<_> = records
        .iter()
        .filter(|record| record.record_type == "mandatory_expense")
        .collect();
    assert_eq!(mandatory_rows.len(), 1);
    assert_eq!(mandatory_rows[0].period.as_deref(), Some("monthly"));
    assert_eq!(mandatory_rows[0].category, "Rent");

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_records_csv_rejects_invalid_mandatory_expense_rows() {
    let db_path = create_balance_test_db();
    let path = temp_test_path("ledgera_ops_import_invalid_mandatory", "csv");
    write_csv_rows(
        path.to_str().unwrap(),
        &OPERATION_TABULAR_HEADERS[..16],
        &[
            vec![
                "2026-01-05".to_owned(),
                "mandatory_expense".to_owned(),
                "1".to_owned(),
                "Rent".to_owned(),
                "100.00".to_owned(),
                "KZT".to_owned(),
                "1".to_owned(),
                "100.00".to_owned(),
                "Rent".to_owned(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ],
            vec![
                "2026-01-05".to_owned(),
                "mandatory_expense".to_owned(),
                "1".to_owned(),
                "Rent".to_owned(),
                "100.00".to_owned(),
                "KZT".to_owned(),
                "1".to_owned(),
                "100.00".to_owned(),
                "Rent".to_owned(),
                String::new(),
                "quarterly".to_owned(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ],
            vec![
                "2026-01-05".to_owned(),
                "mandatory_expense".to_owned(),
                "1".to_owned(),
                "Rent".to_owned(),
                "100.00".to_owned(),
                "KZT".to_owned(),
                "1".to_owned(),
                "100.00".to_owned(),
                "Rent".to_owned(),
                String::new(),
                "monthly".to_owned(),
                String::new(),
                "1".to_owned(),
                String::new(),
                String::new(),
                String::new(),
            ],
            vec![
                "2026-01-05".to_owned(),
                "income".to_owned(),
                "1".to_owned(),
                "Salary".to_owned(),
                "100.00".to_owned(),
                "KZT".to_owned(),
                "1".to_owned(),
                "100.00".to_owned(),
                "Salary".to_owned(),
                String::new(),
                "monthly".to_owned(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ],
        ],
    )
    .unwrap();

    let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(preview.imported, 0);
    assert_eq!(preview.skipped, 4);
    assert!(preview.blocking_errors);
    assert!(
        preview
            .errors
            .iter()
            .any(|error| error.contains("mandatory_expense requires period"))
    );
    assert!(
        preview
            .errors
            .iter()
            .any(|error| error.contains("Invalid mandatory period"))
    );
    assert!(
        preview
            .errors
            .iter()
            .any(|error| error.contains("mandatory_expense rows cannot be debt-linked"))
    );
    assert!(
        preview
            .errors
            .iter()
            .any(|error| error.contains("period is only supported for mandatory_expense rows"))
    );
    let before = record_list_rows(&db_path).unwrap();
    let error = import_records_csv(&db_path, path.to_str().unwrap()).unwrap_err();
    assert!(error.contains("Operations import contains validation errors"));
    assert_eq!(record_list_rows(&db_path).unwrap(), before);

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_records_csv_rejects_debt_linked_row_without_record_id() {
    let db_path = create_balance_test_db();
    let conn = Connection::open(&db_path).unwrap();
    insert_test_debt(&conn, 1, "Alex");
    insert_test_debt_opening_record(&conn, 1, 6, "Debt opening");
    drop(conn);
    let path = temp_test_path("ledgera_ops_import_debt_missing_record", "csv");
    write_csv_rows(
        path.to_str().unwrap(),
        &OPERATION_TABULAR_HEADERS[..16],
        &[vec![
            "2026-01-05".to_owned(),
            "income".to_owned(),
            "1".to_owned(),
            "Debt".to_owned(),
            "100.00".to_owned(),
            "KZT".to_owned(),
            "1".to_owned(),
            "100.00".to_owned(),
            "Debt opening".to_owned(),
            String::new(),
            String::new(),
            String::new(),
            "1".to_owned(),
            String::new(),
            String::new(),
            String::new(),
        ]],
    )
    .unwrap();

    let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(preview.imported, 0);
    assert_eq!(preview.skipped, 1);
    assert!(preview.blocking_errors);
    assert!(
        preview
            .errors
            .iter()
            .any(|error| error.contains("debt-linked rows require record_id"))
    );

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_records_csv_rejects_debt_linked_row_for_missing_debt() {
    let db_path = create_balance_test_db();
    let path = temp_test_path("ledgera_ops_import_debt_missing_debt", "csv");
    write_csv_rows(
        path.to_str().unwrap(),
        &OPERATION_TABULAR_HEADERS[..16],
        &[vec![
            "2026-01-05".to_owned(),
            "income".to_owned(),
            "1".to_owned(),
            "Debt".to_owned(),
            "100.00".to_owned(),
            "KZT".to_owned(),
            "1".to_owned(),
            "100.00".to_owned(),
            "Missing debt".to_owned(),
            String::new(),
            String::new(),
            "6".to_owned(),
            "99".to_owned(),
            String::new(),
            String::new(),
            String::new(),
        ]],
    )
    .unwrap();

    let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(preview.imported, 0);
    assert_eq!(preview.skipped, 1);
    assert!(preview.blocking_errors);
    assert!(
        preview
            .errors
            .iter()
            .any(|error| error.contains("debt not found"))
    );
    let error = import_records_csv(&db_path, path.to_str().unwrap()).unwrap_err();
    assert!(error.contains("Operations import contains validation errors"));

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_records_csv_rejects_duplicate_debt_linked_record_id() {
    let db_path = create_balance_test_db();
    let conn = Connection::open(&db_path).unwrap();
    insert_test_debt(&conn, 1, "Alex");
    insert_test_debt_opening_record(&conn, 1, 6, "Debt opening");
    drop(conn);
    let path = temp_test_path("ledgera_ops_import_debt_duplicate_record", "csv");
    let row = vec![
        "2026-01-05".to_owned(),
        "income".to_owned(),
        "1".to_owned(),
        "Debt".to_owned(),
        "100.00".to_owned(),
        "KZT".to_owned(),
        "1".to_owned(),
        "100.00".to_owned(),
        "Debt opening".to_owned(),
        String::new(),
        String::new(),
        "6".to_owned(),
        "1".to_owned(),
        String::new(),
        String::new(),
        String::new(),
    ];
    write_csv_rows(
        path.to_str().unwrap(),
        &OPERATION_TABULAR_HEADERS[..16],
        &[row.clone(), row],
    )
    .unwrap();

    let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(preview.imported, 1);
    assert_eq!(preview.skipped, 1);
    assert!(preview.blocking_errors);
    assert!(
        preview
            .errors
            .iter()
            .any(|error| error.contains("duplicate debt-linked record_id 6"))
    );

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_records_csv_rejects_debt_payment_remap_to_wrong_debt() {
    let db_path = create_balance_test_db();
    let conn = Connection::open(&db_path).unwrap();
    insert_test_debt(&conn, 1, "Alex");
    insert_test_debt(&conn, 2, "Blair");
    insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt opening");
    drop(conn);
    let path = temp_test_path("ledgera_ops_import_debt_wrong_remap", "csv");
    write_csv_rows(
        path.to_str().unwrap(),
        &OPERATION_TABULAR_HEADERS[..16],
        &[vec![
            "2026-01-05".to_owned(),
            "income".to_owned(),
            "1".to_owned(),
            "Debt".to_owned(),
            "100.00".to_owned(),
            "KZT".to_owned(),
            "1".to_owned(),
            "100.00".to_owned(),
            "Wrong debt".to_owned(),
            String::new(),
            String::new(),
            "6".to_owned(),
            "2".to_owned(),
            String::new(),
            String::new(),
            String::new(),
        ]],
    )
    .unwrap();

    let error = import_records_csv(&db_path, path.to_str().unwrap()).unwrap_err();

    assert!(error.contains("does not belong to debt 2"));
    let conn = Connection::open(&db_path).unwrap();
    let payment_record_id: i64 = conn
        .query_row(
            "SELECT record_id FROM debt_payments WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(payment_record_id, 6);
    let wrong_record_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM records WHERE note = 'Wrong debt'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(wrong_record_count, 0);

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_records_csv_rejects_debt_payment_history_mismatch() {
    let db_path = create_balance_test_db();
    let conn = Connection::open(&db_path).unwrap();
    insert_test_debt(&conn, 1, "Alex");
    insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt payment");
    drop(conn);
    let path = temp_test_path("ledgera_ops_import_debt_history_mismatch", "csv");
    write_csv_rows(
        path.to_str().unwrap(),
        &OPERATION_TABULAR_HEADERS[..16],
        &[vec![
            "2026-01-05".to_owned(),
            "income".to_owned(),
            "1".to_owned(),
            "Debt".to_owned(),
            "101.00".to_owned(),
            "KZT".to_owned(),
            "1".to_owned(),
            "101.00".to_owned(),
            "Changed payment".to_owned(),
            String::new(),
            String::new(),
            "6".to_owned(),
            "1".to_owned(),
            String::new(),
            String::new(),
            String::new(),
        ]],
    )
    .unwrap();

    let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(preview.imported, 0);
    assert_eq!(preview.skipped, 1);
    assert!(preview.blocking_errors);
    assert!(
        preview
            .errors
            .iter()
            .any(|error| error.contains("does not match payment history"))
    );
    let error = import_records_csv(&db_path, path.to_str().unwrap()).unwrap_err();
    assert!(error.contains("Operations import contains validation errors"));
    let unchanged_count: i64 = Connection::open(&db_path)
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM records WHERE note = 'Debt payment'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(unchanged_count, 1);

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_records_csv_rejects_multiple_debt_payment_backlinks() {
    let db_path = create_balance_test_db();
    let conn = Connection::open(&db_path).unwrap();
    insert_test_debt(&conn, 1, "Alex");
    insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt payment");
    conn.execute(
        "INSERT INTO debt_payments (
            id, debt_id, record_id, operation_type,
            principal_paid_minor, is_write_off, payment_date
         )
         VALUES (2, 1, 6, 'debt_repay', 10000, 0, '2026-01-05')",
        [],
    )
    .unwrap();
    drop(conn);
    let path = temp_test_path("ledgera_ops_import_debt_duplicate_payment", "csv");
    write_csv_rows(
        path.to_str().unwrap(),
        &OPERATION_TABULAR_HEADERS[..16],
        &[vec![
            "2026-01-05".to_owned(),
            "income".to_owned(),
            "1".to_owned(),
            "Debt".to_owned(),
            "100.00".to_owned(),
            "KZT".to_owned(),
            "1".to_owned(),
            "100.00".to_owned(),
            "Debt payment".to_owned(),
            String::new(),
            String::new(),
            "6".to_owned(),
            "1".to_owned(),
            String::new(),
            String::new(),
            String::new(),
        ]],
    )
    .unwrap();

    let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(preview.imported, 0);
    assert_eq!(preview.skipped, 1);
    assert!(preview.blocking_errors);
    assert!(
        preview
            .errors
            .iter()
            .any(|error| error.contains("multiple matching debt payments"))
    );

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_export_records_xlsx_round_trips_debt_linked_rows() {
    let db_path = create_balance_test_db();
    let conn = Connection::open(&db_path).unwrap();
    insert_test_debt(&conn, 1, "Alex");
    insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt opening");
    drop(conn);

    let path = temp_test_path("ledgera_ops_export_debt", "xlsx");
    export_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();
    let mut workbook = open_workbook_auto(&path).unwrap();
    let range = workbook.worksheet_range("Data").unwrap();
    let rows: Vec<Vec<String>> = range
        .rows()
        .map(|row| row.iter().map(xlsx_cell_to_string).collect())
        .collect();
    assert_eq!(
        rows[0],
        OPERATION_TABULAR_HEADERS
            .iter()
            .map(|value| value.to_string())
            .collect::<Vec<_>>()
    );
    assert!(rows.iter().any(|row| {
        row.get(8).map(String::as_str) == Some("Debt opening")
            && row.get(11).map(String::as_str) == Some("6")
            && row.get(12).map(String::as_str) == Some("1")
    }));

    let result = import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(result.imported, 5);
    assert_eq!(result.skipped, 0);
    let records = record_list_rows(&db_path).unwrap();
    let debt_records: Vec<_> = records
        .iter()
        .filter(|record| record.related_debt_id == Some(1))
        .collect();
    assert_eq!(debt_records.len(), 1);
    assert_eq!(debt_records[0].note, "Debt opening");
    let payment_record_id: i64 = Connection::open(&db_path)
        .unwrap()
        .query_row(
            "SELECT record_id FROM debt_payments WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(payment_record_id, debt_records[0].id);

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

fn testdata(name: &str) -> String {
    format!("{}/testdata/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn operation_rows(db_path: &str) -> Vec<String> {
    let conn = Connection::open(db_path).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT type || '|' || date || '|' || wallet_id || '|' || COALESCE(transfer_id, '')
                    || '|' || amount_original_minor || '|' || currency || '|' || rate_at_operation
                    || '|' || amount_base_minor || '|' || category || '|' || note
             FROM records ORDER BY id",
        )
        .unwrap();
    let rows = stmt.query_map([], |row| row.get(0)).unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}

#[test]
fn tkinter_operation_files_keep_notes_tags_and_foreign_transfers() {
    for file in ["tkinter_operations.csv", "tkinter_operations.xlsx"] {
        let db_path = wallet_series_test_db("tkinter_operations");
        insert_series_wallet(&db_path, 2, "USD", 0.0, true);
        insert_series_wallet(&db_path, 3, "KZT", 0.0, true);
        let path = testdata(file);
        let result = if file.ends_with("csv") {
            import_records_csv(&db_path, &path)
        } else {
            import_records_xlsx(&db_path, &path)
        }
        .unwrap();
        assert_eq!((result.imported, result.skipped), (8, 0), "{:?}", result.errors);
        let rows = operation_rows(&db_path);
        assert_eq!(rows.len(), 10);
        assert!(rows[0].ends_with("|Зарплата|Аванс \"январь\"\nвторая строка"), "{}", rows[0]);
        assert!(rows.contains(&"expense|2026-01-08|2|2|1000|USD|500.0|500000|Transfer|".to_owned()));
        assert!(rows.contains(&"income|2026-01-08|1|2|1000|USD|500.0|500000|Transfer|".to_owned()));
        let records = record_list_rows(&db_path).unwrap();
        assert!(records.iter().any(|record| record.tags.len() == 2));
        remove_test_db(&db_path);
    }

    let db_path = create_balance_test_db();
    let result = import_mandatory_csv(&db_path, &testdata("tkinter_mandatory.csv")).unwrap();
    assert_eq!((result.imported, result.skipped), (2, 0), "{:?}", result.errors);
    let notes: Vec<_> = mandatory_expense_rows(&db_path)
        .unwrap()
        .into_iter()
        .map(|row| row.note)
        .collect();
    assert_eq!(notes, ["Flat", "Mobile"]);
    remove_test_db(&db_path);
}

/// The same table as numbers and text in a workbook, as the Tkinter build writes it.
fn csv_as_xlsx(csv_path: &str) -> String {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let worksheet = workbook.add_worksheet();
    let mut reader = ::csv::ReaderBuilder::new().has_headers(false).from_path(csv_path).unwrap();
    for (row, record) in reader.records().enumerate() {
        for (column, text) in record.unwrap().iter().enumerate() {
            let (row, column) = (row as u32, column as u16);
            match text.parse::<f64>() {
                Ok(number) => worksheet.write_number(row, column, number).unwrap(),
                Err(_) => worksheet.write_string(row, column, text).unwrap(),
            };
        }
    }
    let path = temp_test_path("ledgera_edited_template", "xlsx");
    workbook.save(&path).unwrap();
    path.to_string_lossy().into_owned()
}

/// A Tkinter file after the amount of the Rent template was changed from 100 to 150.
fn edited_template_files(source: &str, edit: impl Fn(String) -> String) -> [String; 2] {
    let text = fs::read_to_string(testdata(source)).unwrap();
    let edited = text.replace(",Rent,100.0,KZT,1.0,100.0,", ",Rent,100.0,KZT,1.5,150.0,");
    assert_ne!(edited, text);
    let path = temp_test_path("ledgera_edited_template", "csv");
    fs::write(&path, edit(edited)).unwrap();
    let path = path.to_string_lossy().into_owned();
    let xlsx = csv_as_xlsx(&path);
    [path, xlsx]
}

#[test]
fn tkinter_files_take_the_base_amount_of_an_edited_template_and_its_payments() {
    for path in edited_template_files("tkinter_operations.csv", |text| text) {
        let db_path = wallet_series_test_db("tkinter_edited_template");
        insert_series_wallet(&db_path, 2, "USD", 0.0, true);
        insert_series_wallet(&db_path, 3, "KZT", 0.0, true);
        let result = if path.ends_with("csv") {
            import_records_csv(&db_path, &path)
        } else {
            import_records_xlsx(&db_path, &path)
        }
        .unwrap();
        assert_eq!((result.imported, result.skipped), (8, 0), "{:?}", result.errors);
        let rows = operation_rows(&db_path);
        for expected in [
            "mandatory_expense|2026-01-05|1||15000|KZT|1.0|15000|Rent|Flat",
            "expense|2026-01-03|2||1234|USD|512.345678|632235|Food|Lunch \\ tab\there",
        ] {
            assert!(rows.contains(&expected.to_owned()), "{path}: {rows:?}");
        }
        fs::remove_file(&path).ok();
        remove_test_db(&db_path);
    }

    // The edited template alone, too: the ledger knows its base currency.
    let alone = |text: String| text.lines().take(2).collect::<Vec<_>>().join("\n");
    for path in edited_template_files("tkinter_mandatory.csv", |text| text)
        .into_iter()
        .chain(edited_template_files("tkinter_mandatory.csv", alone))
    {
        let db_path = create_balance_test_db();
        if path.ends_with("csv") {
            import_mandatory_csv(&db_path, &path)
        } else {
            import_mandatory_xlsx(&db_path, &path)
        }
        .unwrap();
        let template = mandatory_expense_rows(&db_path).unwrap().remove(0);
        assert_eq!(
            (template.amount_original, template.rate_at_operation, template.amount_base),
            (15000, 1.0, 15000),
            "{path}"
        );
        fs::remove_file(&path).ok();
        remove_test_db(&db_path);
    }
}

#[test]
fn a_file_of_a_ledger_with_another_base_currency_is_not_read_as_edited_templates() {
    // Here USD has the rate of 1, so 1.5 is the price of KZT in another ledger.
    let other_base = |text: String| text.replace(",Phone,25.5,KZT,", ",Phone,25.5,USD,");
    let db_path = create_balance_test_db();
    for path in edited_template_files("tkinter_mandatory.csv", other_base) {
        let preview = if path.ends_with("csv") {
            preview_import_mandatory_csv(&db_path, &path)
        } else {
            preview_import_mandatory_xlsx(&db_path, &path)
        }
        .unwrap();
        assert_eq!((preview.imported, preview.skipped), (1, 1), "{path}");
        assert!(preview.errors[0].contains("rate of KZT is not 1"), "{:?}", preview.errors);
        fs::remove_file(&path).ok();
    }
    remove_test_db(&db_path);
}

#[test]
fn currency_transfers_survive_export_and_import() {
    let (db_path, usd_wallet, _) = usd_wallets_test_db("1000");
    create_currency_transfer(
        &db_path,
        &CurrencyTransferCreatePayload {
            from_wallet_id: usd_wallet,
            to_wallet_id: 1,
            date: "2026-02-01".to_owned(),
            amount: "10".to_owned(),
            amount_currency: "USD".to_owned(),
            note: "Exchange".to_owned(),
            commission_amount: "1".to_owned(),
            commission_currency: "USD".to_owned(),
        },
    )
    .unwrap();
    let transfer = || {
        Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT source_amount_original_minor || '|' || source_currency || '|'
                        || target_amount_original_minor || '|' || target_currency || '|'
                        || conversion_rate_text || '|' || amount_base_minor || '|' || note
                 FROM transfers",
                [],
                |row| row.get::<_, String>(0),
            )
            .unwrap()
    };
    let before = (operation_rows(&db_path), transfer());
    assert_eq!(before.0.len(), 3, "{:?}", before.0);

    for extension in ["csv", "xlsx"] {
        let path = temp_test_path("ledgera_ops_currency_transfer", extension);
        let path = path.to_str().unwrap();
        let result = if extension == "csv" {
            export_records_csv(&db_path, path).unwrap();
            import_records_csv(&db_path, path)
        } else {
            export_records_xlsx(&db_path, path).unwrap();
            import_records_xlsx(&db_path, path)
        }
        .unwrap();
        assert_eq!((result.imported, result.skipped), (2, 0), "{:?}", result.errors);
        assert_eq!((operation_rows(&db_path), transfer()), before, "{extension}");
        let _ = fs::remove_file(path);
    }
    remove_test_db(&db_path);
}

#[test]
fn a_transfer_with_half_a_target_is_rejected() {
    let (db_path, _, _) = usd_wallets_test_db("1000");
    let path = temp_test_path("ledgera_ops_half_target", "csv");
    fs::write(
        &path,
        "date,type,amount_original,currency,rate_at_operation,amount_base,transfer_id,from_wallet_id,to_wallet_id,target_amount\n\
2026-02-01,transfer,10,USD,500,5000,1,2,1,5000\n",
    )
    .unwrap();
    let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
    assert_eq!((preview.imported, preview.skipped), (0, 1));
    assert!(preview.errors[0].contains("target_currency"), "{:?}", preview.errors);
    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn foreign_debt_rows_survive_export_and_import() {
    let db_path = wallet_series_test_db("foreign_debt_round_trip");
    insert_series_wallet(&db_path, 2, "USD", 100.0, true);
    crate::upsert_currency_rate(
        &db_path,
        &crate::CurrencyRatePayload {
            base_currency: "KZT".to_owned(),
            currency: "USD".to_owned(),
            rate: "500".to_owned(),
            effective_date: "2026-01-01".to_owned(),
            source: "manual".to_owned(),
        },
    )
    .unwrap();
    let debt = crate::debt_create(
        &db_path,
        &crate::DebtCreatePayload {
            kind: "debt".to_owned(),
            contact_name: "Alex".to_owned(),
            wallet_id: 2,
            amount: "50".to_owned(),
            currency: "USD".to_owned(),
            created_at: "2026-01-02".to_owned(),
            note: String::new(),
        },
    )
    .unwrap();
    crate::debt_register_payment_validated(
        &db_path,
        &crate::DebtPaymentRequestPayload {
            debt_id: debt.id,
            wallet_id: Some(2),
            amount: "20".to_owned(),
            payment_date: "2026-01-05".to_owned(),
            note: String::new(),
        },
    )
    .unwrap();
    let path = temp_test_path("ledgera_ops_foreign_debt", "csv");
    export_records_csv(&db_path, path.to_str().unwrap()).unwrap();
    let state = || {
        let conn = Connection::open(&db_path).unwrap();
        conn.query_row(
            "SELECT d.remaining_amount_minor, p.principal_paid_minor, r.amount_base_minor
             FROM debts d
             JOIN debt_payments p ON p.debt_id = d.id
             JOIN records r ON r.id = p.record_id",
            [],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?)),
        )
        .unwrap()
    };
    assert_eq!(state(), (3000, 2000, 1_000_000));

    // Over the same records, and again after they were deleted.
    for delete_first in [false, true] {
        if delete_first {
            delete_all_operations(&db_path).unwrap();
        }
        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!((result.imported, result.skipped), (2, 0), "{:?}", result.errors);
        assert_eq!(state(), (3000, 2000, 1_000_000));
    }

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_records_xlsx_recreates_debt_payment_after_delete_all() {
    let db_path = create_balance_test_db();
    let conn = Connection::open(&db_path).unwrap();
    conn.execute(
        "INSERT INTO debts (
            id, contact_name, kind, total_amount_minor, remaining_amount_minor,
            currency, interest_rate, status, created_at
         )
         VALUES (1, 'Alex', 'debt', 10000, 5000, 'KZT', 0.0, 'open', '2026-01-01')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO records (
            id, type, date, wallet_id, related_debt_id,
            amount_original, amount_original_minor, currency,
            rate_at_operation, rate_at_operation_text,
            amount_base, amount_base_minor, category, note
         )
         VALUES (
            6, 'expense', '2026-01-05', 1, 1,
            50.0, 5000, 'KZT', 1.0, '1.000000',
            50.0, 5000, 'Debt payment', 'Repay Alex'
         )",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO debt_payments (
            id, debt_id, record_id, operation_type,
            principal_paid_minor, is_write_off, payment_date
         )
         VALUES (1, 1, 6, 'debt_repay', 5000, 0, '2026-01-05')",
        [],
    )
    .unwrap();
    drop(conn);
    let path = temp_test_path("ledgera_ops_reimport_debt_payment", "xlsx");
    export_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

    delete_all_operations(&db_path).unwrap();
    let conn = Connection::open(&db_path).unwrap();
    let payment_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM debt_payments", [], |row| row.get(0))
        .unwrap();
    let restored_remaining: i64 = conn
        .query_row(
            "SELECT remaining_amount_minor FROM debts WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(payment_count, 0);
    assert_eq!(restored_remaining, 10000);
    drop(conn);

    let preview = preview_import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();
    assert_eq!(preview.skipped, 0);
    assert!(!preview.blocking_errors);
    let result = import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

    assert!(result.imported >= 1);
    let conn = Connection::open(&db_path).unwrap();
    let recreated_payment: (i64, i64, i64) = conn
        .query_row(
            "SELECT debt_id, record_id, principal_paid_minor FROM debt_payments",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(recreated_payment.0, 1);
    assert_eq!(recreated_payment.2, 5000);
    let linked_record_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM records WHERE id = ?1 AND related_debt_id = 1",
            [recreated_payment.1],
            |row| row.get(0),
        )
        .unwrap();
    let remaining: i64 = conn
        .query_row(
            "SELECT remaining_amount_minor FROM debts WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(linked_record_count, 1);
    assert_eq!(remaining, 5000);

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_records_xlsx_rejects_debt_linked_row_for_missing_debt() {
    let db_path = create_balance_test_db();
    let path = temp_test_path("ledgera_ops_import_debt_missing_debt", "xlsx");
    write_operation_xlsx_fixture(
        &path,
        &[vec![
            "2026-01-05",
            "income",
            "1",
            "Debt",
            "100.00",
            "KZT",
            "1",
            "100.00",
            "Missing debt",
            "",
            "",
            "6",
            "99",
            "",
            "",
            "",
        ]],
    );

    let preview = preview_import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(preview.imported, 0);
    assert_eq!(preview.skipped, 1);
    assert!(preview.blocking_errors);
    assert!(
        preview
            .errors
            .iter()
            .any(|error| error.contains("debt not found"))
    );
    let error = import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap_err();
    assert!(error.contains("Operations import contains validation errors"));

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn export_records_xlsx_writes_python_style_data_sheet() {
    let db_path = create_balance_test_db();
    let path = std::env::temp_dir().join(format!(
        "ledgera_ops_export_{}.xlsx",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));

    let result = export_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(result.exported_rows, 4);
    let mut workbook = open_workbook_auto(&path).unwrap();
    assert_eq!(workbook.sheet_names()[0], "Data");
    let range = workbook.worksheet_range("Data").unwrap();
    let raw_rows: Vec<Vec<Data>> = range.rows().map(|row| row.to_vec()).collect();
    let rows: Vec<Vec<String>> = range
        .rows()
        .map(|row| row.iter().map(xlsx_cell_to_string).collect())
        .collect();
    assert_eq!(
        rows[0],
        OPERATION_TABULAR_HEADERS
            .iter()
            .map(|value| value.to_string())
            .collect::<Vec<_>>()
    );
    assert!(
        rows.iter()
            .any(|row| row.get(1).map(String::as_str) == Some("transfer"))
    );
    assert!(
        rows.iter()
            .any(|row| row.iter().any(|cell| cell == "Move to card"))
    );
    let mandatory_row = rows
        .iter()
        .find(|row| row.get(1).map(String::as_str) == Some("mandatory_expense"))
        .unwrap();
    assert_eq!(mandatory_row.get(10).map(String::as_str), Some("monthly"));
    let transfer_row = raw_rows
        .iter()
        .find(|row| row.get(1).map(xlsx_cell_to_string).as_deref() == Some("transfer"))
        .unwrap();
    assert!(matches!(
        transfer_row.get(13),
        Some(Data::Int(1)) | Some(Data::Float(1.0))
    ));
    assert!(matches!(
        transfer_row.get(14),
        Some(Data::Int(1)) | Some(Data::Float(1.0))
    ));
    assert!(matches!(
        transfer_row.get(15),
        Some(Data::Int(2)) | Some(Data::Float(2.0))
    ));
    let standalone_row = raw_rows
        .iter()
        .find(|row| row.iter().any(|cell| xlsx_cell_to_string(cell) == "Food"))
        .unwrap();
    assert!(matches!(
        standalone_row.get(2),
        Some(Data::Int(1)) | Some(Data::Float(1.0))
    ));

    let sheet_xml = xlsx_entry_text(&path, "xl/worksheets/sheet1.xml");
    assert!(sheet_xml.contains("<pane ySplit=\"1\" topLeftCell=\"A2\""));
    assert!(sheet_xml.contains("<autoFilter ref=\"A1:U5\""));
    assert!(sheet_xml.contains("<c r=\"C2\" s=\""));
    assert!(sheet_xml.contains("<c r=\"E2\" s=\""));
    assert!(sheet_xml.contains("<c r=\"N2\" s=\""));
    let styles_xml = xlsx_entry_text(&path, "xl/styles.xml");
    assert!(styles_xml.contains("<fgColor rgb=\"FF1F4E78\""));
    assert!(styles_xml.contains("<color rgb=\"FFFFFFFF\""));
    assert!(styles_xml.contains("formatCode=\"#,##0.00\""));

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_records_xlsx_preview_then_commit_replaces_operations_owned_rows() {
    let db_path = create_balance_test_db();
    let path = std::env::temp_dir().join(format!(
        "ledgera_ops_import_{}.xlsx",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    write_operation_xlsx_fixture(
        &path,
        &[
            vec![
                "2026-02-01",
                "income",
                "1",
                "Salary",
                "100.00",
                "KZT",
                "1",
                "100.00",
                "Imported salary",
                "work, main",
                "",
                "",
                "",
                "",
            ],
            vec![
                "2026-02-02",
                "transfer",
                "",
                "Transfer",
                "25.00",
                "KZT",
                "1",
                "25.00",
                "Imported transfer",
                "",
                "",
                "7",
                "1",
                "2",
            ],
        ],
    );

    let preview = preview_import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();
    assert_eq!(preview.imported, 2);
    assert!(preview.dry_run);
    assert_eq!(record_list_rows(&db_path).unwrap().len(), 5);

    let result = import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(result.imported, 2);
    assert!(!result.dry_run);
    let records = record_list_rows(&db_path).unwrap();
    assert!(
        !records
            .iter()
            .any(|record| record.record_type == "mandatory_expense")
    );
    assert!(records.iter().any(|record| {
        record.transfer_id.is_none()
            && record.record_type == "income"
            && record.category == "Salary"
            && record.tags == vec!["main".to_owned(), "work".to_owned()]
    }));
    let transfer_rows: Vec<_> = records
        .iter()
        .filter(|record| record.transfer_id.is_some())
        .collect();
    assert_eq!(transfer_rows.len(), 2);
    assert!(
        transfer_rows
            .iter()
            .all(|record| record.transfer_id == Some(1))
    );

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_records_xlsx_preserves_file_order_for_journal_sorting() {
    let db_path = create_balance_test_db();
    let path = std::env::temp_dir().join(format!(
        "ledgera_ops_import_order_{}.xlsx",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    write_operation_xlsx_fixture(
        &path,
        &[
            vec![
                "2026-02-01",
                "income",
                "1",
                "Salary",
                "100.00",
                "KZT",
                "1",
                "100.00",
                "Oldest",
                "",
                "",
                "",
                "",
                "",
            ],
            vec![
                "2026-02-02",
                "expense",
                "1",
                "Food",
                "10.00",
                "KZT",
                "1",
                "10.00",
                "Same day first",
                "",
                "",
                "",
                "",
                "",
            ],
            vec![
                "2026-02-02",
                "expense",
                "1",
                "Food",
                "20.00",
                "KZT",
                "1",
                "20.00",
                "Same day second",
                "",
                "",
                "",
                "",
                "",
            ],
            vec![
                "2026-02-03",
                "transfer",
                "",
                "Transfer",
                "25.00",
                "KZT",
                "1",
                "25.00",
                "Newest transfer",
                "",
                "",
                "9",
                "1",
                "2",
            ],
        ],
    );

    import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

    let journal_rows =
        filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
    let notes: Vec<_> = journal_rows
        .iter()
        .map(|record| record.note.as_str())
        .collect();
    let newest_transfer_position = notes
        .iter()
        .position(|note| *note == "Newest transfer")
        .unwrap();
    let same_day_second_position = notes
        .iter()
        .position(|note| *note == "Same day second")
        .unwrap();
    let same_day_first_position = notes
        .iter()
        .position(|note| *note == "Same day first")
        .unwrap();
    let oldest_position = notes
        .iter()
        .position(|note| *note == "Oldest")
        .unwrap();
    assert!(newest_transfer_position < same_day_second_position);
    assert!(same_day_second_position < same_day_first_position);
    assert!(same_day_first_position < oldest_position);

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_records_csv_skips_invalid_rows_without_mutating_on_preview() {
    let db_path = create_balance_test_db();
    let path = std::env::temp_dir().join(format!(
        "ledgera_ops_import_invalid_{}.csv",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::write(
        &path,
        "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,transfer_id,from_wallet_id,to_wallet_id\n\
         2999-01-01,income,1,Future,10.00,KZT,1,10.00,,,,,,\n\
         2026-02-02,transfer,,Transfer,25.00,KZT,1,25.00,Bad transfer,,,1,1,1\n",
    )
    .unwrap();

    let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(preview.imported, 0);
    assert_eq!(preview.skipped, 2);
    assert!(preview.errors.iter().any(|error| error.contains("future")));
    assert!(
        preview
            .errors
            .iter()
            .any(|error| error.contains("different"))
    );
    assert_eq!(record_list_rows(&db_path).unwrap().len(), 5);

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn import_records_csv_rejects_orphan_transfer_commission_marker() {
    let db_path = create_balance_test_db();
    let path = std::env::temp_dir().join(format!(
        "ledgera_ops_import_orphan_marker_{}.csv",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::write(
        &path,
        "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,transfer_id,from_wallet_id,to_wallet_id\n\
         2026-02-01,expense,1,Commission,5.00,KZT,1,5.00,[transfer:99],,,,,\n",
    )
    .unwrap();

    let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

    assert_eq!(preview.imported, 0);
    assert_eq!(preview.skipped, 1);
    assert!(preview.errors.iter().any(|error| {
        error.contains(
            "transfer commission marker [transfer:99] requires an aggregate transfer row",
        )
    }));
    assert_eq!(record_list_rows(&db_path).unwrap().len(), 5);

    let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
    assert_eq!(result.imported, 0);
    assert_eq!(record_list_rows(&db_path).unwrap().len(), 5);

    let _ = fs::remove_file(path);
    remove_test_db(&db_path);
}

#[test]
fn parse_csv_tags_preserves_whitespace_separated_hash_tags() {
    assert_eq!(
        parse_csv_tags("#курсач #лабсапр"),
        vec!["#курсач".to_owned(), "#лабсапр".to_owned()]
    );
    assert_eq!(
        parse_csv_tags("#one, #two; #three"),
        vec!["#one".to_owned(), "#two".to_owned(), "#three".to_owned()]
    );
}
