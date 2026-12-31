//! Standalone income/expense records: list, filter, create, update, delete.

use super::*;
use crate::wallet_funds::{WalletMoney, ensure_funded};

pub(crate) fn record_row_dicts(
    conn: &Connection,
    sql: &str,
    params: &[&dyn rusqlite::ToSql],
) -> StorageResult<Vec<RecordRow>> {
    // Load tags only for the records the main query selects: a single-record
    // lookup or a filtered page must not scan every record_tags row in the DB.
    let mut tags_by_record: HashMap<i64, Vec<String>> = HashMap::new();
    let tag_sql = format!(
        "SELECT rt.record_id, t.name
         FROM record_tags AS rt
         JOIN tags AS t ON t.id = rt.tag_id
         WHERE rt.record_id IN (SELECT id FROM ({sql}))
         ORDER BY rt.record_id, t.name COLLATE NOCASE, t.name"
    );
    let mut tag_stmt = conn.prepare(&tag_sql).map_err(sqlite_err)?;
    let tag_rows = tag_stmt
        .query_map(params, |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(sqlite_err)?;
    for row in tag_rows {
        let (record_id, tag_name) = row.map_err(sqlite_err)?;
        tags_by_record.entry(record_id).or_default().push(tag_name);
    }

    let mut stmt = conn.prepare(sql).map_err(sqlite_err)?;
    let rows = stmt
        .query_map(params, |row| {
            let record_id: i64 = row.get(0)?;
            Ok(RecordRow {
                id: record_id,
                record_type: row.get(1)?,
                date: row.get(2)?,
                wallet_id: row.get(3)?,
                transfer_id: row.get(4)?,
                related_debt_id: row.get(5)?,
                amount_original: money_minor_from_sql_row(row, 6, 7)?,
                currency: row.get(8)?,
                rate_at_operation: rate_value_from_sql_row(row, 9, 10)?,
                amount_base: money_minor_from_sql_row(row, 11, 12)?,
                category: row.get(13)?,
                note: row.get(14)?,
                period: row.get(15)?,
                tags: tags_by_record.remove(&record_id).unwrap_or_default(),
            })
        })
        .map_err(sqlite_err)?;

    let mut result = Vec::new();
    for row in rows {
        result.push(row.map_err(sqlite_err)?);
    }
    Ok(result)
}

pub fn record_list_rows(db_path: &str) -> StorageResult<Vec<RecordRow>> {
    with_cached_read_connection(db_path, |conn| {
        record_row_dicts(conn, &format!("{RECORD_SELECT} ORDER BY id"), &[])
    })
}

pub fn filtered_record_list_rows(
    db_path: &str,
    filter: &RecordFilterPayload,
) -> StorageResult<Vec<RecordRow>> {
    let (predicate, params) = filter.predicate("");
    let sql = format!("{RECORD_SELECT} WHERE {predicate} ORDER BY date DESC, id DESC");
    let param_refs: Vec<&dyn rusqlite::ToSql> = params
        .iter()
        .map(|param| param as &dyn rusqlite::ToSql)
        .collect();
    with_cached_read_connection(db_path, |conn| record_row_dicts(conn, &sql, &param_refs))
}

/// Adds up `rows`, normally what [`filtered_record_list_rows`] returned, so the sums
/// always describe the very rows the journal shows.
pub fn record_totals(rows: &[RecordRow]) -> StorageResult<RecordTotals> {
    let mut totals = RecordTotals::default();
    let mut transfers = HashSet::new();
    for row in rows {
        if let Some(transfer_id) = row.transfer_id {
            if transfers.insert(transfer_id) {
                totals.count += 1;
            }
            continue;
        }
        totals.count += 1;
        let sum = if row.record_type == "income" {
            &mut totals.income_base
        } else {
            &mut totals.expense_base
        };
        *sum = sum
            .checked_add(row.amount_base)
            .ok_or_else(|| "The total of the operations is too large".to_owned())?;
    }
    Ok(totals)
}

/// Every category of the journal exactly as stored, debts and mandatory payments
/// included. Suggestions for a new operation leave those out.
pub fn record_filter_categories(db_path: &str) -> StorageResult<RecordFilterCategories> {
    with_cached_read_connection(db_path, |conn| {
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT type = 'income', category
                 FROM records
                 WHERE transfer_id IS NULL AND TRIM(category) <> ''
                 ORDER BY category COLLATE NOCASE, category",
            )
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map([], |row| Ok((row.get::<_, bool>(0)?, row.get::<_, String>(1)?)))
            .map_err(sqlite_err)?;
        let mut categories = RecordFilterCategories::default();
        for row in rows {
            let (income, category) = row.map_err(sqlite_err)?;
            if income {
                categories.income.push(category);
            } else {
                categories.expense.push(category);
            }
        }
        Ok(categories)
    })
}

pub fn record_get_row(db_path: &str, record_id: i64) -> StorageResult<Option<RecordRow>> {
    let mut rows = with_cached_read_connection(db_path, |conn| {
        record_row_dicts(
            conn,
            &format!("{RECORD_SELECT} WHERE id = ?1"),
            &[&record_id],
        )
    })?;
    Ok(rows.pop())
}

pub fn standalone_record_get_row(
    db_path: &str,
    record_id: i64,
) -> StorageResult<Option<RecordRow>> {
    let row = record_get_row(db_path, record_id)?;
    match row {
        Some(record) if record.transfer_id.is_none() && record.related_debt_id.is_none() => {
            Ok(Some(record))
        }
        Some(_) => Err("Only standalone records can be edited from Kotlin Operations".to_owned()),
        None => Ok(None),
    }
}

pub fn record_rows_by_tag(db_path: &str, tag_name: &str) -> StorageResult<Vec<RecordRow>> {
    with_cached_read_connection(db_path, |conn| record_rows_by_tag_from_conn(conn, tag_name))
}

pub(crate) fn record_rows_by_tag_from_conn(
    conn: &Connection,
    tag_name: &str,
) -> StorageResult<Vec<RecordRow>> {
    record_row_dicts(
        conn,
        &format!(
            "{RECORD_SELECT}
         WHERE EXISTS (
            SELECT 1
            FROM record_tags AS rt
            JOIN tags AS t ON t.id = rt.tag_id
            WHERE rt.record_id = records.id
              AND lower(t.name) = lower(?1)
         )
         ORDER BY id"
        ),
        &[&tag_name],
    )
}

pub fn create_standalone_record(
    db_path: &str,
    payload: &StandaloneRecordCreatePayload,
) -> StorageResult<RecordRow> {
    create_standalone_record_with_tag_colors(db_path, payload, &[])
}

pub fn create_standalone_record_with_tag_colors(
    db_path: &str,
    payload: &StandaloneRecordCreatePayload,
    tag_colors: &[TagColorAssignment],
) -> StorageResult<RecordRow> {
    let committed = write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {
        normalize_tag_colors_in_tx(tx)?;

        let record_type = payload.record_type.trim().to_lowercase();
        if record_type != "income" && record_type != "expense" {
            return Err("Unsupported record type for Kotlin Operations MVP".to_owned());
        }
        if payload.date.trim().is_empty() {
            return Err("Record date is required".to_owned());
        }
        validate_ymd_date(payload.date.trim())?;
        if payload.wallet_id <= 0 {
            return Err("wallet_id must be positive".to_owned());
        }
        let category = payload.category.trim();
        if category.is_empty() {
            return Err("Category is required".to_owned());
        }
        let currency = payload.currency.trim().to_uppercase();
        validate_currency_code(&currency)?;
        let base_currency = base_currency_code_in_tx(tx)?;

        ensure_record_wallet_usable_in_tx(tx, payload.wallet_id, None)?;
        reject_transfer_marker_note(&payload.note)?;

        let amount_original_minor = to_minor_units(&payload.amount_original)?;
        if amount_original_minor <= 0 {
            return Err("Record amount must be positive".to_owned());
        }
        let requested_amount_original = quantize_money_text(&payload.amount_original)?
            .parse::<f64>()
            .map_err(|_| "invalid amount_original".to_owned())?;
        let supplied_rate_text = quantize_rate_text(&payload.rate_at_operation)?;
        let supplied_rate = supplied_rate_text
            .parse::<f64>()
            .map_err(|_| "invalid rate_at_operation".to_owned())?;
        let rate_at_operation_text = if currency != base_currency && supplied_rate == 1.0 {
            resolve_currency_rate_in_tx(tx, &base_currency, &currency, payload.date.trim())?
        } else {
            supplied_rate_text
        };
        let rate_at_operation = rate_at_operation_text
            .parse::<f64>()
            .map_err(|_| "invalid rate_at_operation".to_owned())?;
        if rate_at_operation <= 0.0 {
            return Err("rate_at_operation must be positive".to_owned());
        }
        let amount_base_minor =
            ((requested_amount_original * rate_at_operation) * 100.0).round() as i64;
        if amount_base_minor <= 0 {
            return Err("Base amount must be positive".to_owned());
        }
        let amount_base = amount_base_minor as f64 / 100.0;
        let amount_original = requested_amount_original;

        let cursor = tx
            .execute(
                "INSERT INTO records (
                    type,
                    date,
                    wallet_id,
                    transfer_id,
                    related_debt_id,
                    amount_original,
                    amount_original_minor,
                    currency,
                    rate_at_operation,
                    rate_at_operation_text,
                    amount_base,
                    amount_base_minor,
                    category,
                    note,
                    period
                )
                VALUES (?1, ?2, ?3, NULL, NULL, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, NULL)",
                (
                    record_type.as_str(),
                    payload.date.trim(),
                    payload.wallet_id,
                    amount_original,
                    amount_original_minor,
                    currency.as_str(),
                    rate_at_operation,
                    rate_at_operation_text.as_str(),
                    amount_base,
                    amount_base_minor,
                    category,
                    payload.note.as_str(),
                ),
            )
            .map_err(sqlite_err)?;
        if cursor != 1 {
            return Err("Failed to insert record".to_owned());
        }
        let record_id = tx.last_insert_rowid();
        ensure_funded(tx, &WalletMoney::none(), &WalletMoney::of_record(tx, record_id)?)?;
        replace_record_tags_in_tx(tx, record_id, &payload.tags, tag_colors)?;
        tx.renumber_on_commit(IdSequence::Records);
        Ok(record_id)
    })?;
    let normalized_record_id = committed.ids.resolve(IdSequence::Records, committed.value);
    record_get_row(db_path, normalized_record_id)?
        .ok_or_else(|| format!("Record not found: {normalized_record_id}"))
}

pub fn update_standalone_record(
    db_path: &str,
    record_id: i64,
    payload: &StandaloneRecordUpdatePayload,
) -> StorageResult<RecordRow> {
    update_standalone_record_with_tag_colors(db_path, record_id, payload, &[])
}

pub fn update_standalone_record_with_tag_colors(
    db_path: &str,
    record_id: i64,
    payload: &StandaloneRecordUpdatePayload,
    tag_colors: &[TagColorAssignment],
) -> StorageResult<RecordRow> {
    let committed = write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {
        normalize_tag_colors_in_tx(tx)?;
        ensure_standalone_record_exists_in_tx(tx, record_id)?;
        let commission_marker = transfer_commission_marker_in_tx(tx, record_id)?;
        let is_commission_marker = commission_marker.is_some();
        if let Some(marker) = commission_marker {
            validate_transfer_commission_update(&marker, payload)?;
        }

        let record_type = payload.record_type.trim().to_lowercase();
        if record_type != "income" && record_type != "expense" {
            return Err("Unsupported record type for Kotlin Operations".to_owned());
        }
        if payload.date.trim().is_empty() {
            return Err("Record date is required".to_owned());
        }
        validate_ymd_date(payload.date.trim())?;
        if payload.wallet_id <= 0 {
            return Err("wallet_id must be positive".to_owned());
        }
        let category = payload.category.trim();
        if category.is_empty() {
            return Err("Category is required".to_owned());
        }
        let currency = payload.currency.trim().to_uppercase();
        validate_currency_code(&currency)?;
        let base_currency = base_currency_code_in_tx(tx)?;
        ensure_record_wallet_usable_in_tx(tx, payload.wallet_id, Some(record_id))?;
        if !is_commission_marker {
            reject_transfer_marker_note(&payload.note)?;
        }

        let amount_original_minor = to_minor_units(&payload.amount_original)?;
        if amount_original_minor <= 0 {
            return Err("Record amount must be positive".to_owned());
        }
        let requested_amount_original = quantize_money_text(&payload.amount_original)?
            .parse::<f64>()
            .map_err(|_| "invalid amount_original".to_owned())?;
        let supplied_rate_text = quantize_rate_text(&payload.rate_at_operation)?;
        let supplied_rate = supplied_rate_text
            .parse::<f64>()
            .map_err(|_| "invalid rate_at_operation".to_owned())?;
        let rate_at_operation_text = if currency != base_currency && supplied_rate == 1.0 {
            resolve_currency_rate_in_tx(tx, &base_currency, &currency, payload.date.trim())?
        } else {
            supplied_rate_text
        };
        let rate_at_operation = rate_at_operation_text
            .parse::<f64>()
            .map_err(|_| "invalid rate_at_operation".to_owned())?;
        if rate_at_operation <= 0.0 {
            return Err("rate_at_operation must be positive".to_owned());
        }
        let amount_base_minor =
            ((requested_amount_original * rate_at_operation) * 100.0).round() as i64;
        if amount_base_minor <= 0 {
            return Err("Base amount must be positive".to_owned());
        }
        let amount_base = amount_base_minor as f64 / 100.0;
        let amount_original = requested_amount_original;
        let money_before = WalletMoney::of_record(tx, record_id)?;

        let updated = tx
            .execute(
                "UPDATE records
                 SET type = ?1,
                     date = ?2,
                     wallet_id = ?3,
                     amount_original = ?4,
                     amount_original_minor = ?5,
                     currency = ?6,
                     rate_at_operation = ?7,
                     rate_at_operation_text = ?8,
                     amount_base = ?9,
                     amount_base_minor = ?10,
                     category = ?11,
                     note = ?12
                 WHERE id = ?13
                   AND transfer_id IS NULL
                   AND related_debt_id IS NULL",
                (
                    record_type.as_str(),
                    payload.date.trim(),
                    payload.wallet_id,
                    amount_original,
                    amount_original_minor,
                    currency.as_str(),
                    rate_at_operation,
                    rate_at_operation_text.as_str(),
                    amount_base,
                    amount_base_minor,
                    category,
                    payload.note.as_str(),
                    record_id,
                ),
            )
            .map_err(sqlite_err)?;
        if updated != 1 {
            return Err(format!("Record not found: {record_id}"));
        }
        ensure_funded(tx, &money_before, &WalletMoney::of_record(tx, record_id)?)?;
        replace_record_tags_in_tx(tx, record_id, &payload.tags, tag_colors)?;
        // A date change moves the record in the (date, id) order, so ids are renumbered
        // the same way as after a create.
        tx.renumber_on_commit(IdSequence::Records);
        Ok(record_id)
    })?;
    let normalized_record_id = committed.ids.resolve(IdSequence::Records, committed.value);
    record_get_row(db_path, normalized_record_id)?
        .ok_or_else(|| format!("Record not found: {normalized_record_id}"))
}

pub fn delete_standalone_record(db_path: &str, record_id: i64) -> StorageResult<bool> {
    let deleted = write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {
        let deleted = delete_operation_record_in_tx(tx, record_id)?;
        refresh_tag_metrics_in_tx(tx)?;
        prune_orphan_tags_in_tx(tx)?;
        tx.renumber_on_commit(IdSequence::Records);
        Ok(deleted)
    })?.value;
    Ok(deleted > 0)
}

pub(crate) fn ensure_standalone_record_exists_in_tx(
    tx: &rusqlite::Transaction<'_>,
    record_id: i64,
) -> StorageResult<()> {
    let row = tx
        .query_row(
            "SELECT transfer_id, related_debt_id FROM records WHERE id = ?1",
            [record_id],
            |row| Ok((row.get::<_, Option<i64>>(0)?, row.get::<_, Option<i64>>(1)?)),
        )
        .optional()
        .map_err(sqlite_err)?;
    match row {
        Some((None, None)) => Ok(()),
        Some(_) => Err("Only standalone records can be edited from Kotlin Operations".to_owned()),
        None => Err(format!("Record not found: {record_id}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;
    use rusqlite::Connection;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn standalone_record_create_and_update_reject_invalid_dates() {
        let db_path = create_balance_test_db();
        let create_error = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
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
            },
        )
        .unwrap_err();
        assert!(create_error.contains("Date month must be between 01 and 12"));

        let update_error = update_standalone_record(
            &db_path,
            2,
            &StandaloneRecordUpdatePayload {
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
        assert!(update_error.contains("Date day must be between 01 and 28"));
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_note_cannot_forge_a_transfer_commission_marker() {
        let db_path = create_balance_test_db();
        let create_error =
            create_standalone_record(&db_path, &standalone_create_payload("2026-01-05", 1, "[transfer:1]"))
                .unwrap_err();
        assert!(create_error.contains("transfer commission marker"));
        let update_error =
            update_standalone_record(&db_path, 2, &standalone_payload("2026-01-02", 1, " [transfer:1] "))
                .unwrap_err();
        assert!(update_error.contains("transfer commission marker"));
        // Text that merely mentions a transfer stays allowed.
        let created = create_standalone_record(
            &db_path,
            &standalone_create_payload("2026-01-05", 1, "fee for [transfer:1] to mom"),
        )
        .unwrap();
        assert_eq!(created.note, "fee for [transfer:1] to mom");
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_cannot_be_added_or_moved_to_an_archived_wallet() {
        let db_path = create_balance_test_db();
        let create_error =
            create_standalone_record(&db_path, &standalone_create_payload("2026-01-05", 3, ""))
                .unwrap_err();
        assert!(create_error.contains("Wallet is archived: 3"));
        let move_error =
            update_standalone_record(&db_path, 2, &standalone_payload("2026-01-02", 3, ""))
                .unwrap_err();
        assert!(move_error.contains("Wallet is archived: 3"));

        // A record that already lives in an archived wallet can still be edited.
        let conn = Connection::open(&db_path).unwrap();
        conn.execute("UPDATE wallets SET is_active = 0 WHERE id = 1", [])
            .unwrap();
        drop(conn);
        let edited =
            update_standalone_record(&db_path, 2, &standalone_payload("2026-01-02", 1, "kept"))
                .unwrap();
        assert_eq!(edited.note, "kept");
        let mut overspent = standalone_payload("2026-01-02", 1, "kept");
        overspent.amount_original = "100000".to_owned();
        assert_eq!(
            update_standalone_record(&db_path, 2, &overspent).unwrap_err(),
            "Insufficient funds in wallet \"Cash\""
        );
        remove_test_db(&db_path);
    }

    /// A wallet that holds 100.00 KZT of income and must not go below zero, and the id
    /// of that income.
    fn wallet_with_income(db_path: &str, name: &str) -> (i64, i64) {
        let wallet = create_wallet(
            db_path,
            &WalletCreatePayload {
                name: name.to_owned(),
                currency: "KZT".to_owned(),
                initial_balance: "0".to_owned(),
                allow_negative: false,
            },
        )
        .unwrap();
        let mut income = standalone_create_payload("2026-02-01", wallet.id, name);
        income.record_type = "income".to_owned();
        income.amount_original = "100".to_owned();
        let record = create_standalone_record(db_path, &income).unwrap();
        (wallet.id, record.id)
    }

    fn edit(wallet_id: i64, record_type: &str, amount: &str) -> StandaloneRecordUpdatePayload {
        let mut payload = standalone_payload("2026-02-01", wallet_id, "edited");
        payload.record_type = record_type.to_owned();
        payload.amount_original = amount.to_owned();
        payload
    }

    fn balance(db_path: &str, wallet_id: i64) -> i64 {
        let conn = Connection::open(db_path).unwrap();
        crate::wallets::wallet_native_balance_minor_in_tx(&conn, wallet_id).unwrap()
    }

    #[test]
    fn income_turned_into_expense_cannot_overdraw_the_wallet() {
        let db_path = create_balance_test_db();
        let (wallet_id, record_id) = wallet_with_income(&db_path, "Strict");

        let error = update_standalone_record(&db_path, record_id, &edit(wallet_id, "expense", "100"))
            .unwrap_err();
        assert_eq!(error, "Insufficient funds in wallet \"Strict\"");
        assert_eq!(balance(&db_path, wallet_id), 10_000);
        let kept = record_get_row(&db_path, record_id).unwrap().unwrap();
        assert_eq!(kept.record_type, "income");

        // The money left without this income is enough for the expense, to the last unit.
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "UPDATE wallets SET initial_balance = 100.0, initial_balance_minor = 10000 WHERE id = ?1",
            [wallet_id],
        )
        .unwrap();
        drop(conn);
        update_standalone_record(&db_path, record_id, &edit(wallet_id, "expense", "100.01"))
            .unwrap_err();
        update_standalone_record(&db_path, record_id, &edit(wallet_id, "expense", "100")).unwrap();
        assert_eq!(balance(&db_path, wallet_id), 0);
        remove_test_db(&db_path);
    }

    #[test]
    fn record_edit_cannot_overdraw_by_amount_or_wallet() {
        let db_path = create_balance_test_db();
        let (first, _) = wallet_with_income(&db_path, "First");
        let mut spent = standalone_create_payload("2026-02-02", first, "spent");
        spent.amount_original = "80".to_owned();
        create_standalone_record(&db_path, &spent).unwrap();
        let (second, _) = wallet_with_income(&db_path, "Second");
        // Ids follow the dates, so they are looked up once all records are there.
        let find = |note: &str| {
            record_list_rows(&db_path)
                .unwrap()
                .into_iter()
                .find(|row| row.note == note)
                .unwrap()
                .id
        };
        let (income, expense) = (find("First"), find("spent"));

        for (record, payload, wallet) in [
            (expense, edit(first, "expense", "100.01"), "First"),
            (expense, edit(second, "expense", "100.01"), "Second"),
            (income, edit(first, "income", "79.99"), "First"),
            (income, edit(second, "income", "100"), "First"),
        ] {
            assert_eq!(
                update_standalone_record(&db_path, record, &payload).unwrap_err(),
                format!("Insufficient funds in wallet \"{wallet}\"")
            );
        }
        assert_eq!((balance(&db_path, first), balance(&db_path, second)), (2_000, 10_000));
        update_standalone_record(&db_path, income, &edit(first, "income", "80")).unwrap();
        assert_eq!(balance(&db_path, first), 0);
        remove_test_db(&db_path);
    }

    #[test]
    fn record_edit_in_another_currency_counts_at_the_rate_of_today() {
        let db_path = create_balance_test_db();
        let (wallet_id, record_id) = wallet_with_income(&db_path, "Mixed");
        upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "500".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "manual".to_owned(),
            },
        )
        .unwrap();
        let mut dollars = edit(wallet_id, "expense", "1");
        dollars.currency = "USD".to_owned();
        assert_eq!(
            update_standalone_record(&db_path, record_id, &dollars).unwrap_err(),
            "Insufficient funds in wallet \"Mixed\""
        );
        dollars.record_type = "income".to_owned();
        update_standalone_record(&db_path, record_id, &dollars).unwrap();
        assert_eq!(balance(&db_path, wallet_id), 50_000);
        remove_test_db(&db_path);
    }

    #[test]
    fn new_expense_cannot_overdraw_the_wallet() {
        let db_path = create_balance_test_db();
        let (wallet_id, _) = wallet_with_income(&db_path, "Strict");
        let mut payload = standalone_create_payload("2026-02-02", wallet_id, "");
        payload.amount_original = "100.01".to_owned();
        assert_eq!(
            create_standalone_record(&db_path, &payload).unwrap_err(),
            "Insufficient funds in wallet \"Strict\""
        );
        payload.amount_original = "100".to_owned();
        create_standalone_record(&db_path, &payload).unwrap();
        assert_eq!(balance(&db_path, wallet_id), 0);

        // Card allows a negative balance.
        payload.wallet_id = 2;
        payload.amount_original = "100000".to_owned();
        create_standalone_record(&db_path, &payload).unwrap();
        remove_test_db(&db_path);
    }

    #[test]
    fn overdrawn_wallet_still_takes_edits_that_do_not_spend() {
        let db_path = create_balance_test_db();
        let (wallet_id, record_id) = wallet_with_income(&db_path, "Overdrawn");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "UPDATE wallets SET initial_balance = -500.0, initial_balance_minor = -50000 WHERE id = ?1",
            [wallet_id],
        )
        .unwrap();
        drop(conn);
        // The same money, so only the text changes; then more income.
        update_standalone_record(&db_path, record_id, &edit(wallet_id, "income", "100")).unwrap();
        update_standalone_record(&db_path, record_id, &edit(wallet_id, "income", "150")).unwrap();
        assert_eq!(
            update_standalone_record(&db_path, record_id, &edit(wallet_id, "income", "149"))
                .unwrap_err(),
            "Insufficient funds in wallet \"Overdrawn\""
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_date_change_renumbers_ids_in_date_order() {
        let db_path = create_balance_test_db();
        // Record 1 (2026-01-01) moves after the transfer rows dated 2026-01-04.
        let moved =
            update_standalone_record(&db_path, 1, &standalone_payload("2026-01-10", 1, "moved"))
                .unwrap();
        let records = filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
        let mut ordered = records.clone();
        ordered.sort_by(|a, b| (a.date.as_str(), a.id).cmp(&(b.date.as_str(), b.id)));
        let ids: Vec<i64> = ordered.iter().map(|record| record.id).collect();
        let expected: Vec<i64> = (1..=i64::try_from(ids.len()).unwrap()).collect();
        assert_eq!(ids, expected);
        assert_eq!(moved.id, ordered.last().unwrap().id);
        assert_eq!(moved.note, "moved");
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_create_and_update_reject_future_dates() {
        let db_path = create_balance_test_db();
        let create_error = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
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
            },
        )
        .unwrap_err();
        assert!(create_error.contains("Date cannot be in the future"));

        let update_error = update_standalone_record(
            &db_path,
            2,
            &StandaloneRecordUpdatePayload {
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
        assert!(update_error.contains("Date cannot be in the future"));
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_create_and_update_reject_invalid_currency() {
        let db_path = create_balance_test_db();
        let create_error = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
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
            },
        )
        .unwrap_err();
        assert!(create_error.contains("Currency code must contain 3 letters"));

        let update_error = update_standalone_record(
            &db_path,
            2,
            &StandaloneRecordUpdatePayload {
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
        assert!(update_error.contains("Currency code must contain 3 letters"));
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_create_and_update_reject_unsupported_currency() {
        let db_path = create_balance_test_db();
        let create_error = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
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
            },
        )
        .unwrap_err();
        assert!(create_error.contains("3 letters"));

        let update_error = update_standalone_record(
            &db_path,
            2,
            &StandaloneRecordUpdatePayload {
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
        assert!(update_error.contains("3 letters"));
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_create_and_update_support_non_base_currency() {
        let db_path = create_balance_test_db();
        upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "500.123456".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "test".to_owned(),
            },
        )
        .unwrap();
        let created = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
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
        .unwrap();
        assert_eq!(created.currency, "USD");
        assert_eq!(created.rate_at_operation, 500.123456);
        assert_eq!(created.amount_base, 500123);

        let updated = update_standalone_record(
            &db_path,
            2,
            &StandaloneRecordUpdatePayload {
                record_type: "expense".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "1".to_owned(),
                currency: "USD".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "1".to_owned(),
                category: "Food".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            },
        )
        .unwrap();
        assert_eq!(updated.currency, "USD");
        assert_eq!(updated.amount_base, 50012);
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_create_and_update_reject_non_positive_amounts() {
        let db_path = create_balance_test_db();
        let create_error = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
                record_type: "income".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "0".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "0".to_owned(),
                category: "Salary".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            },
        )
        .unwrap_err();
        assert!(create_error.contains("Record amount must be positive"));

        let update_error = update_standalone_record(
            &db_path,
            2,
            &StandaloneRecordUpdatePayload {
                record_type: "expense".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "-1".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "-1".to_owned(),
                category: "Food".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            },
        )
        .unwrap_err();
        assert!(update_error.contains("Record amount must be positive"));
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_record_delete_removes_tags_and_rejects_linked_rows() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, related_debt_id, amount_original,
                amount_original_minor, amount_base, amount_base_minor, category
             ) VALUES (6, 'expense', '2026-01-05', 1, 10, 20.0, 2000, 20.0, 2000, 'Debt')",
            [],
        )
        .unwrap();
        drop(conn);

        assert!(
            update_standalone_record(
                &db_path,
                4,
                &StandaloneRecordUpdatePayload {
                    record_type: "expense".to_owned(),
                    date: "2026-01-10".to_owned(),
                    wallet_id: 1,
                    amount_original: "10".to_owned(),
                    currency: "KZT".to_owned(),
                    rate_at_operation: "1".to_owned(),
                    amount_base: "10".to_owned(),
                    category: "Blocked".to_owned(),
                    note: "".to_owned(),
                    tags: vec![],
                },
            )
            .unwrap_err()
            .contains("Only standalone records")
        );
        let before = record_list_rows(&db_path).unwrap();
        let deleted = before.iter().find(|row| row.id == 2).unwrap();
        assert!(delete_standalone_record(&db_path, 2).unwrap());
        // The next record takes the id, so look for the deleted row by its contents.
        let after = record_list_rows(&db_path).unwrap();
        assert_eq!(after.len(), before.len() - 1);
        assert!(!after.iter().any(|row| {
            (&row.date, &row.category, &row.note, row.amount_base)
                == (&deleted.date, &deleted.category, &deleted.note, deleted.amount_base)
        }));
        assert!(tag_names(&db_path).unwrap().is_empty());
        remove_test_db(&db_path);
    }

    #[test]
    fn deleting_a_record_closes_the_gap_in_ids_and_keeps_links() {
        let db_path = create_balance_test_db();
        // Dense ids first, as any create leaves them.
        write_unit::write(&db_path, |tx| {
            tx.renumber_on_commit(IdSequence::Records);
            Ok(())
        })
        .unwrap();
        let ids = || -> Vec<i64> {
            let mut ids: Vec<i64> =
                record_list_rows(&db_path).unwrap().iter().map(|row| row.id).collect();
            ids.sort_unstable();
            ids
        };
        let count = ids().len() as i64;
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_record_payment(&conn, 1, count + 1, 1, "Debt payment");
        let first: i64 = conn
            .query_row(
                "SELECT MIN(id) FROM records WHERE transfer_id IS NULL AND related_debt_id IS NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        drop(conn);

        assert!(delete_standalone_record(&db_path, first).unwrap());

        assert_eq!(ids(), (1..=count).collect::<Vec<_>>());
        let note: String = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT r.note FROM debt_payments p JOIN records r ON r.id = p.record_id",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(note, "Debt payment");
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_debt_linked_record_removes_payment_and_restores_debt() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt payment");
        drop(conn);

        assert!(delete_standalone_record(&db_path, 6).unwrap());

        let conn = Connection::open(&db_path).unwrap();
        let record_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM records WHERE id = 6", [], |row| {
                row.get(0)
            })
            .unwrap();
        let payment_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM debt_payments WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let debt_state: (i64, String, Option<String>) = conn
            .query_row(
                "SELECT remaining_amount_minor, status, closed_at FROM debts WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(record_count, 0);
        assert_eq!(payment_count, 0);
        assert_eq!(debt_state, (10000, "open".to_owned(), None));
        remove_test_db(&db_path);
    }

    #[test]
    fn transfer_commission_marker_survives_standalone_amount_edit_and_transfer_delete() {
        let db_path = create_balance_test_db();
        let created = create_transfer(
            &db_path,
            &TransferCreatePayload {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-02-01".to_owned(),
                amount: "100".to_owned(),
                currency: "KZT".to_owned(),
                note: "Move funds".to_owned(),
                commission_amount: "3.5".to_owned(),
                commission_currency: "KZT".to_owned(),
            },
        )
        .unwrap();
        let marker = format!("[transfer:{}]", created.id);
        let commission = filtered_record_list_rows(&db_path, &RecordFilterPayload::default())
            .unwrap()
            .into_iter()
            .find(|record| record.transfer_id.is_none() && record.note == marker)
            .unwrap();

        let updated = update_standalone_record(
            &db_path,
            commission.id,
            &StandaloneRecordUpdatePayload {
                record_type: "expense".to_owned(),
                date: commission.date,
                wallet_id: commission.wallet_id,
                amount_original: "7.25".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "7.25".to_owned(),
                category: "Commission".to_owned(),
                note: marker.clone(),
                tags: vec![],
            },
        )
        .unwrap();
        assert_eq!(updated.amount_base, 725);
        assert_eq!(updated.note, marker);

        assert!(delete_transfer(&db_path, created.id).unwrap());
        let rows = filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
        assert!(!rows.iter().any(|record| record.note == marker));
        remove_test_db(&db_path);
    }

    #[test]
    fn standalone_crud_rejects_transfer_commission_marker_detach() {
        let db_path = create_balance_test_db();
        let created = create_transfer(
            &db_path,
            &TransferCreatePayload {
                from_wallet_id: 1,
                to_wallet_id: 2,
                date: "2026-02-01".to_owned(),
                amount: "100".to_owned(),
                currency: "KZT".to_owned(),
                note: "Move funds".to_owned(),
                commission_amount: "3.5".to_owned(),
                commission_currency: "KZT".to_owned(),
            },
        )
        .unwrap();
        let marker = format!("[transfer:{}]", created.id);
        let commission = filtered_record_list_rows(&db_path, &RecordFilterPayload::default())
            .unwrap()
            .into_iter()
            .find(|record| record.transfer_id.is_none() && record.note == marker)
            .unwrap();

        let update_error = update_standalone_record(
            &db_path,
            commission.id,
            &StandaloneRecordUpdatePayload {
                record_type: "expense".to_owned(),
                date: commission.date,
                wallet_id: commission.wallet_id,
                amount_original: "7.25".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "7.25".to_owned(),
                category: "Fee".to_owned(),
                note: "edited".to_owned(),
                tags: vec![],
            },
        )
        .unwrap_err();
        assert!(update_error.contains("controlled by the transfer"));

        let delete_error = delete_standalone_record(&db_path, commission.id).unwrap_err();
        assert!(delete_error.contains("deleted with its transfer"));
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_operations_selection_removes_selected_records_and_transfers_only() {
        let db_path = create_balance_test_db();

        let result = delete_operations_selection(&db_path, &[2], &[1]).unwrap();

        assert_eq!(
            result,
            OperationDeleteResult {
                deleted_records: 1,
                deleted_transfers: 1,
                deleted_debt_linked_records: 0,
                skipped_records: 0,
            }
        );
        let rows = filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
        let mut ids: Vec<i64> = rows.iter().map(|record| record.id).collect();
        ids.sort_unstable();
        assert_eq!(ids, vec![1, 2]);
        let created = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
                record_type: "income".to_owned(),
                date: "2026-02-10".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Next".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            },
        )
        .unwrap();
        assert_eq!(created.id, 3);
        assert!(transfer_get_row(&db_path, 1).unwrap().is_none());
        remove_test_db(&db_path);
    }

    #[test]
    fn delete_operations_selection_removes_mandatory_expense_record() {
        let db_path = create_balance_test_db();

        let result = delete_operations_selection(&db_path, &[3], &[]).unwrap();

        assert_eq!(
            result,
            OperationDeleteResult {
                deleted_records: 1,
                deleted_transfers: 0,
                deleted_debt_linked_records: 0,
                skipped_records: 0,
            }
        );
        let rows = filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
        assert!(
            !rows
                .iter()
                .any(|record| record.record_type == "mandatory_expense")
        );
        let created = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
                record_type: "income".to_owned(),
                date: "2026-02-10".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Next".to_owned(),
                note: "".to_owned(),
                tags: vec![],
            },
        )
        .unwrap();
        assert_eq!(created.id, 5);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_preview_then_commit_replaces_operations_owned_rows() {
        let db_path = create_balance_test_db();
        create_standalone_record_with_tag_colors(
            &db_path,
            &StandaloneRecordCreatePayload {
                record_type: "expense".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: 1,
                amount_original: "1".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "1".to_owned(),
                category: "Existing".to_owned(),
                note: "Existing tag owner".to_owned(),
                tags: vec!["work".to_owned()],
            },
            &[TagColorAssignment {
                name: "work".to_owned(),
                color: TAG_PALETTE[10].to_owned(),
            }],
        )
        .unwrap();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_import_{}.csv",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(
            &path,
            "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,transfer_id,from_wallet_id,to_wallet_id\n\
             2026-02-01,income,1,Salary,100.00,KZT,1,100.00,Imported salary,\"work, main\",,,,,\n\
             2026-02-02,transfer,,Transfer,25.00,KZT,1,25.00,Imported transfer,,,7,1,2\n",
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(preview.imported, 2);
        assert!(preview.dry_run);
        assert_eq!(record_list_rows(&db_path).unwrap().len(), 6);

        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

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
        let imported_tag_colors = tag_color_rows(&db_path).unwrap();
        assert_eq!(
            imported_tag_colors
                .iter()
                .find(|row| row.name == "work")
                .unwrap()
                .color,
            TAG_PALETTE[10]
        );
        let transfer_rows: Vec<_> = records
            .iter()
            .filter(|record| record.transfer_id.is_some())
            .collect();
        assert_eq!(transfer_rows.len(), 2);
        let transfers = transfer_list_rows(&db_path).unwrap();
        assert_eq!(transfers.len(), 1);
        assert_eq!(transfers[0].id, 1);
        assert!(
            transfer_rows
                .iter()
                .all(|record| record.transfer_id == Some(1))
        );

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_preserves_file_order_for_journal_sorting() {
        let db_path = create_balance_test_db();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_import_order_{}.csv",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(
            &path,
            "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,transfer_id,from_wallet_id,to_wallet_id\n\
             2026-02-01,income,1,Salary,100.00,KZT,1,100.00,Oldest,,,,,\n\
             2026-02-02,expense,1,Food,10.00,KZT,1,10.00,Same day first,,,,,\n\
             2026-02-02,expense,1,Food,20.00,KZT,1,20.00,Same day second,,,,,\n\
             2026-02-03,transfer,,Transfer,25.00,KZT,1,25.00,Newest transfer,,,9,1,2\n",
        )
        .unwrap();

        import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        let imported_rows: Vec<_> = record_list_rows(&db_path)
            .unwrap()
            .into_iter()
            .filter(|record| {
                record.note == "Oldest"
                    || record.note == "Same day first"
                    || record.note == "Same day second"
                    || record.note == "Newest transfer"
            })
            .collect();
        let oldest_id = imported_rows
            .iter()
            .find(|record| record.note == "Oldest")
            .unwrap()
            .id;
        let same_day_first_id = imported_rows
            .iter()
            .find(|record| record.note == "Same day first")
            .unwrap()
            .id;
        let same_day_second_id = imported_rows
            .iter()
            .find(|record| record.note == "Same day second")
            .unwrap()
            .id;
        assert!(oldest_id < same_day_first_id);
        assert!(same_day_first_id < same_day_second_id);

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
    fn import_records_csv_accepts_commission_marker_before_aggregate_transfer() {
        let db_path = create_balance_test_db();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_import_commission_{}.csv",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(
            &path,
            "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,record_id,related_debt_id,transfer_id,from_wallet_id,to_wallet_id\n\
             2026-02-01,expense,1,Commission,3.50,KZT,1,3.50,[transfer:42],,,,,,,\n\
             2026-02-01,transfer,,Transfer,100.00,KZT,1,100.00,Move funds,,,,,42,1,2\n",
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(preview.imported, 2);
        assert_eq!(preview.skipped, 0);
        assert!(preview.errors.is_empty());

        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(result.imported, 2);
        assert_eq!(result.skipped, 0);

        let transfer = transfer_list_rows(&db_path)
            .unwrap()
            .into_iter()
            .find(|transfer| transfer.note == "Move funds")
            .unwrap();
        let marker = format!("[transfer:{}]", transfer.id);
        let commission = record_list_rows(&db_path)
            .unwrap()
            .into_iter()
            .find(|record| record.note == marker)
            .unwrap();
        assert!(delete_standalone_record(&db_path, commission.id).is_err());

        assert!(delete_transfer(&db_path, transfer.id).unwrap());
        let rows = record_list_rows(&db_path).unwrap();
        assert!(!rows.iter().any(|record| record.note == marker));

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn record_reads_attach_tags_only_for_selected_rows() {
        let db_path = create_balance_test_db();
        assert_eq!(record_get_row(&db_path, 2).unwrap().unwrap().tags, ["food"]);
        assert!(
            record_get_row(&db_path, 1)
                .unwrap()
                .unwrap()
                .tags
                .is_empty()
        );

        let filter = RecordFilterPayload {
            wallet_id: Some(1),
            record_type: Some("expense".to_owned()),
            ..RecordFilterPayload::default()
        };
        let rows = filtered_record_list_rows(&db_path, &filter).unwrap();
        let tagged = rows.iter().find(|row| row.id == 2).unwrap();
        assert_eq!(tagged.tags, ["food"]);
        assert!(
            rows.iter()
                .filter(|row| row.id != 2)
                .all(|row| row.tags.is_empty())
        );
        storage_clear_read_connection_cache();
        remove_test_db(&db_path);
    }

    /// Income, expense, mandatory payment, debt operation, a transfer with a commission
    /// and a second currency, on one ledger.
    fn create_filter_test_db() -> String {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch("DELETE FROM record_tags; DELETE FROM records; DELETE FROM tags;")
            .unwrap();
        type Row = (i64, &'static str, &'static str, Option<i64>, Option<i64>, i64, &'static str, &'static str);
        let rows: [Row; 9] = [
            (1, "income", "2026-01-05", None, None, 100_000, "Salary", ""),
            (2, "expense", "2026-01-10", None, None, 1_250, "Food", ""),
            (3, "expense", "2026-02-10", None, None, 2_001, "Food", ""),
            (4, "mandatory_expense", "2026-01-15", None, None, 30_000, "Rent", ""),
            (5, "income", "2026-01-16", None, Some(1), 5_000, "Debt", ""),
            (6, "expense", "2026-01-20", Some(7), None, 9_000, "Transfer", ""),
            (7, "income", "2026-01-20", Some(7), None, 9_000, "Transfer", ""),
            (8, "expense", "2026-01-20", None, None, 99, "Commission", "[transfer:7]"),
            (9, "mandatory_expense", "2026-01-25", None, None, 700, "Food", ""),
        ];
        for (id, kind, date, transfer_id, debt_id, minor, category, note) in rows {
            conn.execute(
                "INSERT INTO records
                    (id, type, date, wallet_id, transfer_id, related_debt_id, amount_original,
                     amount_original_minor, currency, rate_at_operation, rate_at_operation_text,
                     amount_base, amount_base_minor, category, note)
                 VALUES (?1, ?2, ?3, 1, ?4, ?5, ?6, ?7, 'KZT', 1, '1', ?6, ?7, ?8, ?9)",
                rusqlite::params![
                    id,
                    kind,
                    date,
                    transfer_id,
                    debt_id,
                    minor as f64 / 100.0,
                    minor,
                    category,
                    note
                ],
            )
            .unwrap();
        }
        conn.execute_batch(
            "INSERT INTO tags (id, name) VALUES (1, 'дом'), (2, 'отпуск');
             INSERT INTO record_tags (record_id, tag_id) VALUES (2, 1), (2, 2), (4, 1), (1, 2);",
        )
        .unwrap();
        db_path
    }

    fn filtered(db_path: &str, filter: RecordFilterPayload) -> (Vec<i64>, RecordTotals) {
        let rows = filtered_record_list_rows(db_path, &filter).unwrap();
        let mut ids: Vec<i64> = rows.iter().map(|row| row.id).collect();
        ids.sort_unstable();
        (ids, record_totals(&rows).unwrap())
    }

    #[test]
    fn expense_filter_includes_mandatory_payments() {
        let db_path = create_filter_test_db();
        let (ids, totals) = filtered(
            &db_path,
            RecordFilterPayload {
                record_type: Some("expense".to_owned()),
                ..RecordFilterPayload::default()
            },
        );
        assert_eq!(ids, [2, 3, 4, 6, 8, 9]);
        // The transfer is counted as an operation, but its amount is not an expense.
        assert_eq!(
            totals,
            RecordTotals {
                count: 6,
                income_base: 0,
                expense_base: 1_250 + 2_001 + 30_000 + 99 + 700,
            }
        );
        storage_clear_read_connection_cache();
        remove_test_db(&db_path);
    }

    #[test]
    fn category_and_tag_filters_combine_with_the_other_conditions() {
        let db_path = create_filter_test_db();
        let food = RecordFilterPayload {
            category: Some("Food".to_owned()),
            ..RecordFilterPayload::default()
        };
        assert_eq!(filtered(&db_path, food.clone()).0, [2, 3, 9]);
        let january_food = RecordFilterPayload {
            start_date: Some("2026-01-01".to_owned()),
            end_date: Some("2026-01-31".to_owned()),
            ..food.clone()
        };
        let (ids, totals) = filtered(&db_path, january_food);
        assert_eq!(ids, [2, 9]);
        assert_eq!((totals.count, totals.expense_base), (2, 1_950));

        let home = RecordFilterPayload {
            tag: Some("дом".to_owned()),
            ..RecordFilterPayload::default()
        };
        // A record with several tags is listed and added up once.
        let (ids, totals) = filtered(&db_path, home.clone());
        assert_eq!(ids, [2, 4]);
        assert_eq!((totals.count, totals.expense_base), (2, 31_250));
        let rows = filtered_record_list_rows(&db_path, &home).unwrap();
        let both = rows.iter().find(|row| row.id == 2).unwrap();
        assert_eq!(both.tags, ["дом", "отпуск"]);

        let home_food = RecordFilterPayload {
            tag: Some("дом".to_owned()),
            ..food
        };
        assert_eq!(filtered(&db_path, home_food).0, [2]);
        storage_clear_read_connection_cache();
        remove_test_db(&db_path);
    }

    #[test]
    fn totals_count_a_transfer_once_and_leave_its_amount_out() {
        let db_path = create_filter_test_db();
        let (ids, totals) = filtered(&db_path, RecordFilterPayload::default());
        assert_eq!(ids.len(), 9);
        assert_eq!(
            totals,
            RecordTotals {
                count: 8,
                income_base: 105_000,
                expense_base: 34_050,
            }
        );
        let nothing = RecordFilterPayload {
            category: Some("No such category".to_owned()),
            ..RecordFilterPayload::default()
        };
        assert_eq!(filtered(&db_path, nothing), (vec![], RecordTotals::default()));
        storage_clear_read_connection_cache();
        remove_test_db(&db_path);
    }

    #[test]
    fn filter_categories_include_debts_and_mandatory_payments_but_not_transfers() {
        let db_path = create_filter_test_db();
        assert_eq!(
            record_filter_categories(&db_path).unwrap(),
            RecordFilterCategories {
                income: vec!["Debt".to_owned(), "Salary".to_owned()],
                expense: vec!["Commission".to_owned(), "Food".to_owned(), "Rent".to_owned()],
            }
        );
        storage_clear_read_connection_cache();
        remove_test_db(&db_path);
    }

    #[test]
    fn tag_palette_assigns_first_free_color_and_allows_manual_reassignment() {
        let db_path = create_balance_test_db();
        assert_eq!(TAG_PALETTE.len(), 32);
        assert!(TAG_PALETTE.iter().all(|color| is_valid_tag_color(color)));

        let first = create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
                record_type: "expense".to_owned(),
                date: "2026-02-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "First".to_owned(),
                tags: vec!["alpha".to_owned()],
            },
        )
        .unwrap();
        create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
                record_type: "expense".to_owned(),
                date: "2026-02-02".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "Second".to_owned(),
                tags: vec!["beta".to_owned()],
            },
        )
        .unwrap();
        let initial = tag_color_rows(&db_path).unwrap();
        let alpha_color = initial
            .iter()
            .find(|row| row.name == "alpha")
            .unwrap()
            .color
            .clone();
        let beta_color = initial
            .iter()
            .find(|row| row.name == "beta")
            .unwrap()
            .color
            .clone();
        assert!(!alpha_color.is_empty());
        assert_ne!(alpha_color, beta_color);

        update_standalone_record_with_tag_colors(
            &db_path,
            first.id,
            &StandaloneRecordUpdatePayload {
                record_type: "expense".to_owned(),
                date: "2026-02-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: "First".to_owned(),
                tags: vec!["alpha".to_owned()],
            },
            &[TagColorAssignment {
                name: "alpha".to_owned(),
                color: TAG_PALETTE[10].to_owned(),
            }],
        )
        .unwrap();
        assert_eq!(
            tag_color_rows(&db_path)
                .unwrap()
                .into_iter()
                .find(|row| row.name == "alpha")
                .unwrap()
                .color,
            TAG_PALETTE[10]
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn tags_share_a_chosen_color_and_invalid_values_are_rejected() {
        let db_path = create_balance_test_db();
        let payload = StandaloneRecordCreatePayload {
            record_type: "expense".to_owned(),
            date: "2026-02-01".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Food".to_owned(),
            note: "Tagged".to_owned(),
            tags: vec!["alpha".to_owned()],
        };
        create_standalone_record_with_tag_colors(
            &db_path,
            &payload,
            &[TagColorAssignment {
                name: "alpha".to_owned(),
                color: TAG_PALETTE[0].to_owned(),
            }],
        )
        .unwrap();
        let beta_payload = StandaloneRecordCreatePayload {
            tags: vec!["beta".to_owned()],
            ..payload.clone()
        };
        create_standalone_record_with_tag_colors(
            &db_path,
            &beta_payload,
            &[color_of("beta", TAG_PALETTE[0])],
        )
        .unwrap();
        assert_eq!(tag_colors(&db_path)["alpha"], TAG_PALETTE[0]);
        assert_eq!(tag_colors(&db_path)["beta"], TAG_PALETTE[0]);
        let invalid = create_standalone_record_with_tag_colors(
            &db_path,
            &payload,
            &[TagColorAssignment {
                name: "alpha".to_owned(),
                color: "#ffffff".to_owned(),
            }],
        )
        .unwrap_err();
        assert!(invalid.contains("Unsupported tag color"));
        remove_test_db(&db_path);
    }

    fn color_of(name: &str, color: &str) -> TagColorAssignment {
        TagColorAssignment {
            name: name.to_owned(),
            color: color.to_owned(),
        }
    }

    fn tag_colors(db_path: &str) -> HashMap<String, String> {
        tag_color_rows(db_path)
            .unwrap()
            .into_iter()
            .map(|row| (row.name, row.color))
            .collect()
    }

    #[test]
    fn a_chosen_tag_color_is_not_given_to_another_new_tag_of_the_record() {
        let db_path = create_balance_test_db();
        let payload = StandaloneRecordCreatePayload {
            record_type: "expense".to_owned(),
            date: "2026-02-01".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Food".to_owned(),
            note: "Tagged".to_owned(),
            tags: vec!["alpha".to_owned(), "beta".to_owned()],
        };
        let colors = || tag_colors(&db_path);
        // The first free color is chosen for the second tag, the first one takes what is left.
        create_standalone_record_with_tag_colors(
            &db_path,
            &payload,
            &[color_of("beta", TAG_PALETTE[0])],
        )
        .unwrap();
        assert_eq!(colors()["beta"], TAG_PALETTE[0]);
        assert_eq!(colors()["alpha"], TAG_PALETTE[1]);

        // Two tags of the record change places.
        create_standalone_record_with_tag_colors(
            &db_path,
            &payload,
            &[
                color_of("alpha", TAG_PALETTE[0]),
                color_of("beta", TAG_PALETTE[1]),
            ],
        )
        .unwrap();
        assert_eq!(colors()["alpha"], TAG_PALETTE[0]);
        assert_eq!(colors()["beta"], TAG_PALETTE[1]);
        remove_test_db(&db_path);
    }

    #[test]
    fn a_shared_tag_color_stays_until_a_person_changes_it() {
        let db_path = create_balance_test_db();
        let tagged = |tags: &[&str]| StandaloneRecordCreatePayload {
            record_type: "expense".to_owned(),
            date: "2026-02-01".to_owned(),
            wallet_id: 1,
            amount_original: "10".to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: "10".to_owned(),
            category: "Food".to_owned(),
            note: String::new(),
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        };
        // Two new tags of one record get the same color.
        let first = create_standalone_record_with_tag_colors(
            &db_path,
            &tagged(&["alpha", "beta"]),
            &[
                color_of("alpha", TAG_PALETTE[4]),
                color_of("beta", TAG_PALETTE[4]),
            ],
        )
        .unwrap();
        // Another record, and the ledger opened again: a tag nobody colored takes the first free color.
        create_standalone_record(&db_path, &tagged(&["gamma"])).unwrap();
        normalize_tag_colors(&db_path).unwrap();
        let colors = tag_colors(&db_path);
        assert_eq!(colors["alpha"], TAG_PALETTE[4]);
        assert_eq!(colors["beta"], TAG_PALETTE[4]);
        assert_eq!(colors["gamma"], TAG_PALETTE[0]);

        // Editing the record moves one tag to the color of a third one.
        update_standalone_record_with_tag_colors(
            &db_path,
            first.id,
            &StandaloneRecordUpdatePayload {
                record_type: "expense".to_owned(),
                date: "2026-02-01".to_owned(),
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "10".to_owned(),
                category: "Food".to_owned(),
                note: String::new(),
                tags: vec!["alpha".to_owned(), "beta".to_owned()],
            },
            &[color_of("beta", TAG_PALETTE[0])],
        )
        .unwrap();
        let colors = tag_colors(&db_path);
        assert_eq!(colors["alpha"], TAG_PALETTE[4]);
        assert_eq!(colors["beta"], TAG_PALETTE[0]);
        assert_eq!(colors["gamma"], TAG_PALETTE[0]);

        // An import replaces the records and leaves the colors of their tags.
        let table = format!("{db_path}.csv");
        export_records_csv(&db_path, &table).unwrap();
        import_records_csv(&db_path, &table).unwrap();
        assert_eq!(tag_colors(&db_path), colors);
        fs::remove_file(&table).unwrap();
        remove_test_db(&db_path);
    }

    #[test]
    fn a_color_outside_the_palette_becomes_the_first_free_one() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO tags (name, color) VALUES ('alpha', '#123456'), ('beta', '{0}'), ('gamma', '{0}');",
            TAG_PALETTE[0]
        ))
        .unwrap();
        normalize_tag_colors(&db_path).unwrap();
        let colors = tag_colors(&db_path);
        assert_eq!(colors["alpha"], TAG_PALETTE[1]);
        assert_eq!(colors["beta"], TAG_PALETTE[0]);
        assert_eq!(colors["gamma"], TAG_PALETTE[0]);
        remove_test_db(&db_path);
    }
}
