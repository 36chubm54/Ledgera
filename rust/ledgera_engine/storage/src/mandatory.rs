//! Mandatory expense templates and the records they generate.

use super::*;
use crate::wallet_funds::{WalletMoney, ensure_funded};

pub(crate) fn mandatory_expense_select_sql(conn: &Connection, filter_by_id: bool) -> StorageResult<String> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(mandatory_expenses)")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(sqlite_err)?;
    let mut has_date = false;
    let mut has_auto_pay = false;
    for row in rows {
        let name = row.map_err(sqlite_err)?;
        if name == "date" {
            has_date = true;
        } else if name == "auto_pay" {
            has_auto_pay = true;
        }
    }

    let mut sql = String::from(
        "SELECT
            id,
            wallet_id,
            amount_original,
            amount_original_minor,
            currency,
            rate_at_operation,
            rate_at_operation_text,
            amount_base,
            amount_base_minor,
            category,
            note,
            period",
    );
    if has_date {
        sql.push_str(",\n            date");
    } else {
        sql.push_str(",\n            NULL AS date");
    }
    if has_auto_pay {
        sql.push_str(",\n            auto_pay");
    } else {
        sql.push_str(",\n            0 AS auto_pay");
    }
    sql.push_str("\n         FROM mandatory_expenses");
    if filter_by_id {
        sql.push_str("\n         WHERE id = ?1");
    }
    sql.push_str("\n         ORDER BY id");
    Ok(sql)
}

pub(crate) fn mandatory_expense_row_dicts(
    conn: &Connection,
    sql: &str,
    params: &[&dyn rusqlite::ToSql],
) -> StorageResult<Vec<MandatoryExpenseRow>> {
    let mut stmt = conn.prepare(sql).map_err(sqlite_err)?;
    let rows = stmt
        .query_map(params, |row| {
            Ok(MandatoryExpenseRow {
                id: row.get(0)?,
                wallet_id: row.get(1)?,
                amount_original: money_minor_from_sql_row(row, 2, 3)?,
                currency: row.get(4)?,
                rate_at_operation: rate_value_from_sql_row(row, 5, 6)?,
                amount_base: money_minor_from_sql_row(row, 7, 8)?,
                category: row.get(9)?,
                note: row.get(10)?,
                period: row.get(11)?,
                date: row.get::<_, Option<String>>(12)?.unwrap_or_default(),
                auto_pay: row.get::<_, i64>(13)? != 0,
            })
        })
        .map_err(sqlite_err)?;

    let mut result = Vec::new();
    for row in rows {
        result.push(row.map_err(sqlite_err)?);
    }
    Ok(result)
}

pub fn mandatory_expense_rows(db_path: &str) -> StorageResult<Vec<MandatoryExpenseRow>> {
    let conn = open_sqlite_connection(db_path)?;
    let sql = mandatory_expense_select_sql(&conn, false)?;
    mandatory_expense_row_dicts(&conn, &sql, &[])
}

pub fn mandatory_expense_row(
    db_path: &str,
    expense_id: i64,
) -> StorageResult<Option<MandatoryExpenseRow>> {
    let conn = open_sqlite_connection(db_path)?;
    let sql = mandatory_expense_select_sql(&conn, true)?;
    let mut rows = mandatory_expense_row_dicts(&conn, &sql, &[&expense_id])?;
    Ok(rows.pop())
}

/// Writes that touch a template's schedule keep its `confirm_from` in step.
pub(crate) fn confirm_setup() -> Setup {
    Setup::new()
        .foreign_keys()
        .prepare(ensure_mandatory_confirm_schema)
}

pub fn mandatory_template_create(
    db_path: &str,
    payload: &MandatoryTemplateCreatePayload,
) -> StorageResult<MandatoryExpenseRow> {
    let template_id = write_unit::write_with(db_path, confirm_setup(), |tx| {
        validate_mandatory_template_create_payload_in_tx(tx, payload)?;
        let currency = payload.currency.trim().to_uppercase();
        let amount_original_minor = to_minor_units(&payload.amount_original)?;
        let amount_original = quantize_money_text(&payload.amount_original)?
            .parse::<f64>()
            .map_err(|_| "invalid mandatory amount_original".to_owned())?;
        // The base amount is the engine's to compute, like a record's: the UI only
        // shows the quote and never sends its own rate or base amount.
        let quote = mandatory_template_quote_in_conn(
            tx,
            &MandatoryTemplateQuotePayload {
                amount_original: payload.amount_original.clone(),
                currency: currency.clone(),
                date: payload.date.clone(),
                rate: None,
            },
        )?;
        let amount_base_minor = quote.amount_base_minor;
        let amount_base = minor_to_money_value(amount_base_minor);
        let rate_text = quote.rate_at_operation;
        let rate_value = rate_text
            .parse::<f64>()
            .map_err(|_| "invalid mandatory rate_at_operation".to_owned())?;
        let normalized_date = payload.date.trim();
        let auto_pay = !normalized_date.is_empty();
        let category = payload.category.trim();
        let note = payload.note.trim();
        let period = payload.period.trim().to_lowercase();

        tx.execute(
            "INSERT INTO mandatory_expenses (
                wallet_id,
                amount_original,
                amount_original_minor,
                currency,
                rate_at_operation,
                rate_at_operation_text,
                amount_base,
                amount_base_minor,
                category,
                note,
                period,
                date,
                auto_pay
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            (
                payload.wallet_id,
                amount_original,
                amount_original_minor,
                currency.as_str(),
                rate_value,
                rate_text.as_str(),
                amount_base,
                amount_base_minor,
                category,
                note,
                period.as_str(),
                normalized_date,
                i64::from(auto_pay),
            ),
        )
        .map_err(sqlite_err)?;
        let template_id = tx.last_insert_rowid();
        update_confirm_from_in_tx(tx, template_id, period.as_str(), normalized_date, None)?;
        reset_sqlite_sequence_to_max_id_in_tx(tx, "mandatory_expenses")?;
        Ok(template_id)
    })?.value;
    mandatory_expense_row(db_path, template_id)?
        .ok_or_else(|| format!("Mandatory template not found: {template_id}"))
}

pub fn mandatory_template_update(
    db_path: &str,
    template_id: i64,
    payload: &MandatoryTemplateUpdatePayload,
) -> StorageResult<MandatoryExpenseRow> {
    if template_id <= 0 {
        return Err("Mandatory template id is required".to_owned());
    }
    write_unit::write_with(db_path, confirm_setup(), |tx| {
        let previous = mandatory_template_in_tx(tx, template_id)?;
        adopt_booked_dates(tx, &previous)?;
        let waiting = earliest_waiting_date(tx, &previous)?;
        validate_mandatory_template_update_payload_in_tx(tx, payload)?;
        let amount_base_minor = to_minor_units(&payload.amount_base)?;
        let amount_base = quantize_money_text(&payload.amount_base)?
            .parse::<f64>()
            .map_err(|_| "invalid mandatory amount_base".to_owned())?;
        let base_currency = base_currency_code_in_tx(tx)?;
        let (currency, existing_amount_original, existing_amount_original_minor): (String, f64, i64) = tx
            .query_row(
                "SELECT currency, amount_original, COALESCE(amount_original_minor, CAST(ROUND(amount_original * 100.0) AS INTEGER)) FROM mandatory_expenses WHERE id = ?1",
                [template_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(sqlite_err)?;
        let (amount_original, amount_original_minor) = if currency == base_currency {
            (amount_base, amount_base_minor)
        } else if let Some(amount) = &payload.amount_original {
            let value = quantize_money_text(amount)?
                .parse::<f64>()
                .map_err(|_| "invalid mandatory amount_original".to_owned())?;
            (value, to_minor_units(amount)?)
        } else {
            (existing_amount_original, existing_amount_original_minor)
        };
        let normalized_date = payload.date.trim();
        let auto_pay = !normalized_date.is_empty();
        let period = payload.period.trim().to_lowercase();

        tx.execute(
            "UPDATE mandatory_expenses
             SET wallet_id = ?1,
                 amount_original = ?2,
                 amount_original_minor = ?3,
                 amount_base = ?4,
                 amount_base_minor = ?5,
                 period = ?6,
                 date = ?7,
                 auto_pay = ?8
             WHERE id = ?9",
            (
                payload.wallet_id,
                amount_original,
                amount_original_minor,
                amount_base,
                amount_base_minor,
                period.as_str(),
                normalized_date,
                i64::from(auto_pay),
                template_id,
            ),
        )
        .map_err(sqlite_err)?;
        update_confirm_from_in_tx(
            tx,
            template_id,
            period.as_str(),
            normalized_date,
            Some((&previous, waiting)),
        )
    })?;
    mandatory_expense_row(db_path, template_id)?
        .ok_or_else(|| format!("Mandatory template not found: {template_id}"))
}

pub fn mandatory_template_delete(db_path: &str, template_id: i64) -> StorageResult<bool> {
    if template_id <= 0 {
        return Err("Mandatory template id is required".to_owned());
    }
    write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {
        ensure_mandatory_template_exists_in_tx(tx, template_id)?;
        let deleted = tx
            .execute(
                "DELETE FROM mandatory_expenses WHERE id = ?1",
                [template_id],
            )
            .map_err(sqlite_err)?;
        if deleted != 1 {
            return Err(format!(
                "Failed to delete mandatory template: {template_id}"
            ));
        }
        tx.renumber_on_commit(IdSequence::MandatoryTemplates);
        Ok(())
    })?;
    Ok(true)
}

pub fn mandatory_template_delete_all(db_path: &str) -> StorageResult<i64> {
    let deleted = write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {
        tx.replaces_tables();
        let deleted = tx
            .execute("DELETE FROM mandatory_expenses", [])
            .map_err(sqlite_err)?;
        reset_sqlite_sequence_to_max_id_in_tx(tx, "mandatory_expenses")?;
        Ok(deleted)
    })?.value;
    Ok(i64::try_from(deleted).unwrap_or(i64::MAX))
}

/// Counts a template in another currency at the rate of the payment's date, as a confirmed
/// auto-payment is: the rate the template was set up with may be years old.
fn price_at_date_in_tx(
    tx: &Connection,
    template: &mut MandatoryExpenseRow,
    date: &str,
) -> StorageResult<()> {
    validate_ymd_date(date)?;
    let base = base_currency_code_in_tx(tx)?;
    let currency = template.currency.trim().to_uppercase();
    if currency == base {
        return Ok(());
    }
    let rate = resolve_currency_rate_in_tx(tx, &base, &currency, date)?;
    template.amount_base = convert_minor_units_by_rate_ratio(template.amount_original, &rate, "1")?;
    template.rate_at_operation = rate
        .parse::<f64>()
        .map_err(|_| "invalid mandatory rate_at_operation".to_owned())?;
    Ok(())
}

pub fn mandatory_add_to_records(
    db_path: &str,
    payload: &MandatoryAddToRecordsPayload,
) -> StorageResult<RecordRow> {
    let committed = write_unit::write_with(db_path, confirm_setup(), |tx| {
        if payload.template_id <= 0 {
            return Err("Mandatory template id is required".to_owned());
        }
        let mut template = mandatory_template_in_tx(tx, payload.template_id)?;
        price_at_date_in_tx(tx, &mut template, payload.date.trim())?;
        insert_mandatory_record_from_template_in_tx(
            tx,
            &template,
            payload.date.trim(),
            payload.wallet_id,
        )?;
        let record_id = tx.last_insert_rowid();
        ensure_funded(tx, &WalletMoney::none(), &WalletMoney::of_record(tx, record_id)?)?;
        link_manual_record(tx, template.id, record_id)?;
        tx.renumber_on_commit(IdSequence::Records);
        Ok(record_id)
    })?;
    let normalized_record_id = committed.ids.resolve(IdSequence::Records, committed.value);
    record_get_row(db_path, normalized_record_id)?
        .ok_or_else(|| format!("Record not found: {normalized_record_id}"))
}

pub(crate) fn validate_mandatory_template_create_payload_in_tx(
    tx: &rusqlite::Transaction<'_>,
    payload: &MandatoryTemplateCreatePayload,
) -> StorageResult<()> {
    validate_active_wallet_for_mandatory_in_tx(tx, payload.wallet_id)?;
    let category = payload.category.trim();
    if category.is_empty() {
        return Err("Mandatory category is required".to_owned());
    }
    let note = payload.note.trim();
    if note.is_empty() {
        return Err("Mandatory note is required".to_owned());
    }
    validate_mandatory_period(&payload.period)?;
    let date = payload.date.trim();
    if !date.is_empty() {
        validate_ymd_syntax(date)?;
    }
    let currency = payload.currency.trim().to_uppercase();
    validate_currency_code(&currency)?;
    if to_minor_units(&payload.amount_original)? <= 0 {
        return Err("Mandatory amount must be positive".to_owned());
    }
    Ok(())
}

/// The rate and base amount a new template would get, without writing anything.
pub fn mandatory_template_quote(
    db_path: &str,
    payload: &MandatoryTemplateQuotePayload,
) -> StorageResult<MandatoryTemplateQuoteRow> {
    let conn = open_sqlite_connection(db_path)?;
    mandatory_template_quote_in_conn(&conn, payload)
}

/// Rate on the template's date (today when it has none) and the base amount at that
/// rate, rounded to minor units the same way record creation rounds it.
pub(crate) fn mandatory_template_quote_in_conn(
    conn: &Connection,
    payload: &MandatoryTemplateQuotePayload,
) -> StorageResult<MandatoryTemplateQuoteRow> {
    let currency = payload.currency.trim().to_uppercase();
    validate_currency_code(&currency)?;
    if to_minor_units(&payload.amount_original)? <= 0 {
        return Err("Mandatory amount must be positive".to_owned());
    }
    let amount_original = quantize_money_text(&payload.amount_original)?
        .parse::<f64>()
        .map_err(|_| "invalid mandatory amount_original".to_owned())?;
    let date = payload.date.trim();
    let date = if date.is_empty() {
        let (year, month, day) = current_local_date();
        format!("{year:04}-{month:02}-{day:02}")
    } else {
        validate_ymd_syntax(date)?;
        date.to_owned()
    };
    let base_currency = base_currency_code_in_tx(conn)?;
    let rate_text = match &payload.rate {
        Some(rate) => quantize_rate_text(rate)?,
        None => resolve_currency_rate_in_tx(conn, &base_currency, &currency, &date)?,
    };
    let rate = rate_text
        .parse::<f64>()
        .map_err(|_| "invalid mandatory rate_at_operation".to_owned())?;
    if rate <= 0.0 {
        return Err("Mandatory rate_at_operation must be positive".to_owned());
    }
    let amount_base_minor = ((amount_original * rate) * 100.0).round() as i64;
    if amount_base_minor <= 0 {
        return Err("Mandatory amount must be positive".to_owned());
    }
    Ok(MandatoryTemplateQuoteRow {
        rate_at_operation: rate_text,
        amount_base: format!("{}.{:02}", amount_base_minor / 100, amount_base_minor % 100),
        amount_base_minor,
    })
}

pub(crate) fn validate_mandatory_template_update_payload_in_tx(
    tx: &rusqlite::Transaction<'_>,
    payload: &MandatoryTemplateUpdatePayload,
) -> StorageResult<()> {
    validate_active_wallet_for_mandatory_in_tx(tx, payload.wallet_id)?;
    validate_mandatory_period(&payload.period)?;
    let date = payload.date.trim();
    if !date.is_empty() {
        validate_ymd_syntax(date)?;
    }
    for amount in [Some(&payload.amount_base), payload.amount_original.as_ref()] {
        if amount.is_some_and(|amount| to_minor_units(amount).is_ok_and(|minor| minor <= 0)) {
            return Err("Mandatory amount must be positive".to_owned());
        }
    }
    Ok(())
}

pub(crate) fn insert_import_mandatory_template_in_tx(
    tx: &rusqlite::Transaction<'_>,
    template: &ParsedMandatoryTemplate,
) -> StorageResult<()> {
    tx.execute(
        "INSERT INTO mandatory_expenses (
            wallet_id,
            amount_original,
            amount_original_minor,
            currency,
            rate_at_operation,
            rate_at_operation_text,
            amount_base,
            amount_base_minor,
            category,
            note,
            period,
            date,
            auto_pay
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        (
            template.wallet_id,
            template.amount_original,
            template.amount_original_minor,
            template.currency.as_str(),
            template.rate,
            template.rate_text.as_str(),
            template.amount_base,
            template.amount_base_minor,
            template.category.as_str(),
            template.note.as_str(),
            template.period.as_str(),
            template.date.as_str(),
            i64::from(!template.date.trim().is_empty()),
        ),
    )
    .map_err(sqlite_err)?;
    update_confirm_from_in_tx(
        tx,
        tx.last_insert_rowid(),
        template.period.as_str(),
        template.date.as_str(),
        None,
    )
}

pub(crate) fn normalize_mandatory_note(note: &str, category: &str) -> String {
    let trimmed = note.trim();
    if trimmed.is_empty() {
        category.to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub(crate) fn validate_active_wallet_for_mandatory_in_tx(
    tx: &rusqlite::Transaction<'_>,
    wallet_id: i64,
) -> StorageResult<()> {
    if wallet_id <= 0 {
        return Err("Mandatory wallet is required".to_owned());
    }
    match wallet_is_active_in_tx(tx, wallet_id)? {
        None => Err(format!("Mandatory wallet not found: {wallet_id}")),
        Some(false) => Err("Mandatory wallet is inactive".to_owned()),
        Some(true) => Ok(()),
    }
}

pub(crate) fn validate_mandatory_period(value: &str) -> StorageResult<()> {
    match value.trim().to_lowercase().as_str() {
        "daily" | "weekly" | "monthly" | "yearly" => Ok(()),
        _ => Err("Invalid mandatory period".to_owned()),
    }
}

pub(crate) fn mandatory_template_in_tx(
    tx: &rusqlite::Transaction<'_>,
    template_id: i64,
) -> StorageResult<MandatoryExpenseRow> {
    tx.query_row(
        "SELECT
            id,
            wallet_id,
            amount_original,
            amount_original_minor,
            currency,
            rate_at_operation,
            rate_at_operation_text,
            amount_base,
            amount_base_minor,
            category,
            note,
            period,
            COALESCE(date, ''),
            auto_pay
         FROM mandatory_expenses
         WHERE id = ?1",
        [template_id],
        |row| {
            Ok(MandatoryExpenseRow {
                id: row.get(0)?,
                wallet_id: row.get(1)?,
                amount_original: money_minor_from_sql_row(row, 2, 3)?,
                currency: row.get(4)?,
                rate_at_operation: rate_value_from_sql_row(row, 5, 6)?,
                amount_base: money_minor_from_sql_row(row, 7, 8)?,
                category: row.get(9)?,
                note: row.get(10)?,
                period: row.get(11)?,
                date: row.get::<_, Option<String>>(12)?.unwrap_or_default(),
                auto_pay: row.get::<_, i64>(13)? != 0,
            })
        },
    )
    .optional()
    .map_err(sqlite_err)?
    .ok_or_else(|| format!("Mandatory template not found: {template_id}"))
}

pub(crate) fn mandatory_templates_in_tx(
    tx: &Connection,
) -> StorageResult<Vec<MandatoryExpenseRow>> {
    let mut stmt = tx
        .prepare(
            "SELECT
                id,
                wallet_id,
                amount_original,
                amount_original_minor,
                currency,
                rate_at_operation,
                rate_at_operation_text,
                amount_base,
                amount_base_minor,
                category,
                note,
                period,
                COALESCE(date, ''),
                auto_pay
             FROM mandatory_expenses
             ORDER BY id",
        )
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok(MandatoryExpenseRow {
                id: row.get(0)?,
                wallet_id: row.get(1)?,
                amount_original: money_minor_from_sql_row(row, 2, 3)?,
                currency: row.get(4)?,
                rate_at_operation: rate_value_from_sql_row(row, 5, 6)?,
                amount_base: money_minor_from_sql_row(row, 7, 8)?,
                category: row.get(9)?,
                note: row.get(10)?,
                period: row.get(11)?,
                date: row.get::<_, Option<String>>(12)?.unwrap_or_default(),
                auto_pay: row.get::<_, i64>(13)? != 0,
            })
        })
        .map_err(sqlite_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

pub(crate) fn ensure_mandatory_template_exists_in_tx(
    tx: &rusqlite::Transaction<'_>,
    template_id: i64,
) -> StorageResult<()> {
    mandatory_template_in_tx(tx, template_id).map(|_| ())
}

pub(crate) fn insert_mandatory_record_from_template_in_tx(
    tx: &rusqlite::Transaction<'_>,
    template: &MandatoryExpenseRow,
    date: &str,
    wallet_id: i64,
) -> StorageResult<()> {
    let date = date.trim();
    if date.is_empty() {
        return Err("Mandatory record date is required".to_owned());
    }
    validate_ymd_date(date)?;
    validate_active_wallet_for_mandatory_in_tx(tx, wallet_id)?;
    let amount_minor = template.amount_base;
    if amount_minor <= 0 {
        return Err("Mandatory amount must be positive".to_owned());
    }
    let amount_original_minor = template.amount_original;
    let rate_text = quantize_rate_text(&template.rate_at_operation.to_string())?;
    let rate_value = rate_text
        .parse::<f64>()
        .map_err(|_| "invalid mandatory rate_at_operation".to_owned())?;
    tx.execute(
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
        VALUES ('mandatory_expense', ?1, ?2, NULL, NULL, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        (
            date,
            wallet_id,
            minor_to_money_value(amount_original_minor),
            amount_original_minor,
            template.currency.as_str(),
            rate_value,
            rate_text.as_str(),
            minor_to_money_value(amount_minor),
            amount_minor,
            template.category.as_str(),
            template.note.as_str(),
            template.period.as_str(),
        ),
    )
    .map_err(sqlite_err)?;
    Ok(())
}

/// The record that stands for `template` on `date` without a decision: added by hand from the
/// template, or booked by a version without confirmation.
///
/// A record does not name its template, and two templates may share the wallet, category, note
/// and period. So each record stands for one template only: first by the same amount, then, when
/// its amount was edited, for a template due that day that is still without a record. Records
/// and templates that already have a decision take no part.
pub(crate) fn mandatory_generated_record_id(
    tx: &Connection,
    template: &MandatoryExpenseRow,
    date: &str,
) -> StorageResult<Option<i64>> {
    let mut records: Vec<(i64, String, i64)> = {
        let mut stmt = tx
            .prepare_cached(&format!(
                "SELECT id, UPPER(TRIM(currency)),
                        COALESCE(amount_original_minor,
                                 CAST(ROUND(amount_original * 100.0) AS INTEGER))
                 FROM records
                 WHERE type = 'mandatory_expense'
                   AND wallet_id = ?1
                   AND category = ?2
                   AND note = ?3
                   AND period = ?4
                   AND date = ?5
                   AND id NOT IN ({DECIDING_RECORDS_SQL})
                 ORDER BY id"
            ))
            .map_err(sqlite_err)?;
        stmt.query_map(
            (
                template.wallet_id,
                template.category.as_str(),
                template.note.as_str(),
                template.period.as_str(),
                date,
            ),
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(sqlite_err)?
        .collect::<Result<_, _>>()
        .map_err(sqlite_err)?
    };
    if records.is_empty() {
        return Ok(None);
    }

    let decided: HashSet<i64> = {
        let mut stmt = tx
            .prepare_cached("SELECT template_id FROM mandatory_decisions WHERE planned_date = ?1")
            .map_err(sqlite_err)?;
        stmt.query_map([date], |row| row.get(0))
            .map_err(sqlite_err)?
            .collect::<Result<_, _>>()
            .map_err(sqlite_err)?
    };
    // Due that day first, then the others, whose records were added by hand.
    let mut rivals: Vec<(bool, MandatoryExpenseRow)> = mandatory_templates_in_tx(tx)?
        .into_iter()
        .filter(|other| {
            other.wallet_id == template.wallet_id
                && other.category == template.category
                && other.note == template.note
                && other.period == template.period
                && !decided.contains(&other.id)
        })
        .map(|other| (is_due_on(&other, date), other))
        .collect();
    rivals.sort_by_key(|(due, other)| (!due, other.id));

    let mut without_record = Vec::new();
    for (due, other) in rivals {
        let same_amount = records.iter().position(|(_, currency, amount)| {
            *amount == other.amount_original && other.currency.trim().eq_ignore_ascii_case(currency)
        });
        match same_amount {
            Some(index) => {
                let (id, _, _) = records.remove(index);
                if other.id == template.id {
                    return Ok(Some(id));
                }
            }
            None if due => without_record.push(other.id),
            None => {}
        }
    }
    Ok(without_record
        .into_iter()
        .zip(records)
        .find(|(template_id, _)| *template_id == template.id)
        .map(|(_, (record_id, _, _))| record_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    #[test]
    fn mandatory_template_crud_add_to_records_and_id_normalization() {
        let db_path = create_balance_test_db();
        let created = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 1,
                amount_original: "25.255".to_owned(),
                currency: "kzt".to_owned(),
                category: "Utilities".to_owned(),
                note: "Internet".to_owned(),
                period: "monthly".to_owned(),
                date: "2026-02-01".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(created.id, 2);
        assert_eq!(created.amount_base, 2526);
        assert_eq!(created.currency, "KZT");
        assert!(created.auto_pay);

        let updated = mandatory_template_update(
            &db_path,
            created.id,
            &MandatoryTemplateUpdatePayload {
                wallet_id: 2,
                amount_original: None,
                amount_base: "30".to_owned(),
                period: "weekly".to_owned(),
                date: "".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(updated.wallet_id, 2);
        assert_eq!(updated.amount_base, 3000);
        assert_eq!(updated.period, "weekly");
        assert!(!updated.auto_pay);

        let record = mandatory_add_to_records(
            &db_path,
            &MandatoryAddToRecordsPayload {
                template_id: updated.id,
                date: "2026-02-10".to_owned(),
                wallet_id: 2,
            },
        )
        .unwrap();
        assert_eq!(record.record_type, "mandatory_expense");
        assert_eq!(record.category, "Utilities");
        assert_eq!(record.wallet_id, 2);

        assert!(mandatory_template_delete(&db_path, 1).unwrap());
        let templates = mandatory_expense_rows(&db_path).unwrap();
        assert_eq!(templates.len(), 1);
        assert_eq!(templates[0].id, 1);

        let recreated = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                category: "Mandatory".to_owned(),
                note: "Recreated".to_owned(),
                period: "daily".to_owned(),
                date: "".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(recreated.id, 2);
        assert_eq!(mandatory_template_delete_all(&db_path).unwrap(), 2);
        assert!(mandatory_expense_rows(&db_path).unwrap().is_empty());
        remove_test_db(&db_path);
    }

    #[test]
    fn a_payment_added_by_hand_counts_at_the_rate_of_its_date() {
        let db_path = create_balance_test_db();
        let rate = |value: &str, date: &str| {
            upsert_currency_rate(
                &db_path,
                &CurrencyRatePayload {
                    base_currency: "KZT".to_owned(),
                    currency: "USD".to_owned(),
                    rate: value.to_owned(),
                    effective_date: date.to_owned(),
                    source: "test".to_owned(),
                },
            )
            .unwrap();
        };
        Connection::open(&db_path)
            .unwrap()
            .execute("UPDATE wallets SET allow_negative = 1", [])
            .unwrap();
        rate("400", "2025-01-01");
        let template = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 1,
                amount_original: "10".to_owned(),
                currency: "USD".to_owned(),
                category: "Hosting".to_owned(),
                note: "Site".to_owned(),
                period: "monthly".to_owned(),
                date: "2025-01-10".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(template.amount_base, 400_000);
        rate("500", "2026-02-01");
        let record = mandatory_add_to_records(
            &db_path,
            &MandatoryAddToRecordsPayload {
                template_id: template.id,
                date: "2026-02-10".to_owned(),
                wallet_id: 1,
            },
        )
        .unwrap();
        assert_eq!((record.amount_original, record.amount_base), (1_000, 500_000));
        remove_test_db(&db_path);
    }

    #[test]
    fn mandatory_template_rejects_invalid_inputs() {
        let db_path = create_balance_test_db();
        let request = MandatoryTemplateCreatePayload {
            wallet_id: 1,
            amount_original: "25".to_owned(),
            currency: "KZT".to_owned(),
            category: "Mandatory".to_owned(),
            note: "Template".to_owned(),
            period: "monthly".to_owned(),
            date: "".to_owned(),
        };
        assert!(
            mandatory_template_create(
                &db_path,
                &MandatoryTemplateCreatePayload {
                    wallet_id: 3,
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("inactive")
        );
        assert!(
            mandatory_template_create(
                &db_path,
                &MandatoryTemplateCreatePayload {
                    amount_original: "0".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("positive")
        );
        let usd = MandatoryTemplateCreatePayload {
            currency: "USD".to_owned(),
            date: "2026-02-01".to_owned(),
            ..request.clone()
        };
        assert!(
            mandatory_template_create(&db_path, &usd)
                .unwrap_err()
                .contains("No currency rate for USD on 2026-02-01")
        );
        let base = base_currency_code(&db_path).unwrap();
        for (rate, effective_date) in [("500", "2026-01-15"), ("510.5", "2026-03-01")] {
            upsert_currency_rate(
                &db_path,
                &CurrencyRatePayload {
                    base_currency: base.clone(),
                    currency: "USD".to_owned(),
                    rate: rate.to_owned(),
                    effective_date: effective_date.to_owned(),
                    source: "manual".to_owned(),
                },
            )
            .unwrap();
        }
        // The rate in force on the template's date, not the latest one.
        let quote = mandatory_template_quote(
            &db_path,
            &MandatoryTemplateQuotePayload {
                amount_original: "25.255".to_owned(),
                currency: "usd".to_owned(),
                date: "2026-02-01".to_owned(),
                rate: None,
            },
        )
        .unwrap();
        assert_eq!(quote.rate_at_operation, "500");
        assert_eq!(quote.amount_base, "12630.00");
        assert_eq!(quote.amount_base_minor, 1_263_000);
        let foreign_template = mandatory_template_create(&db_path, &usd).unwrap();
        assert_eq!(foreign_template.currency, "USD");
        assert_eq!(foreign_template.amount_base, 1250000);
        assert!(
            mandatory_template_create(
                &db_path,
                &MandatoryTemplateCreatePayload {
                    period: "quarterly".to_owned(),
                    ..request.clone()
                }
            )
            .unwrap_err()
            .contains("period")
        );
        assert!(
            mandatory_template_create(
                &db_path,
                &MandatoryTemplateCreatePayload {
                    date: "2026-02-30".to_owned(),
                    ..request
                }
            )
            .unwrap_err()
            .contains("Date day")
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn mandatory_add_to_records_rejects_future_date_and_insufficient_funds() {
        let db_path = create_balance_test_db();
        let template = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 1,
                amount_original: "2000".to_owned(),
                currency: "KZT".to_owned(),
                category: "Rent".to_owned(),
                note: "Too much".to_owned(),
                period: "monthly".to_owned(),
                date: "".to_owned(),
            },
        )
        .unwrap();
        assert!(
            mandatory_add_to_records(
                &db_path,
                &MandatoryAddToRecordsPayload {
                    template_id: template.id,
                    date: "2999-01-01".to_owned(),
                    wallet_id: 1,
                }
            )
            .unwrap_err()
            .contains("future")
        );
        assert!(
            mandatory_add_to_records(
                &db_path,
                &MandatoryAddToRecordsPayload {
                    template_id: template.id,
                    date: "2026-02-01".to_owned(),
                    wallet_id: 1,
                }
            )
            .unwrap_err()
            .contains("Insufficient funds")
        );
        remove_test_db(&db_path);
    }
}
