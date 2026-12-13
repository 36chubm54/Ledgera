//! Mandatory expense templates and the records they generate.

use super::*;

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
                amount_original: money_value_from_sql_row(row, 2, 3)?,
                currency: row.get(4)?,
                rate_at_operation: rate_value_from_sql_row(row, 5, 6)?,
                amount_base: money_value_from_sql_row(row, 7, 8)?,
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

pub fn mandatory_template_create(
    db_path: &str,
    payload: &MandatoryTemplateCreatePayload,
) -> StorageResult<MandatoryExpenseRow> {
    let template_id = write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {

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
    write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {

        ensure_mandatory_template_exists_in_tx(tx, template_id)?;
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
        Ok(())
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
        let deleted = tx
            .execute("DELETE FROM mandatory_expenses", [])
            .map_err(sqlite_err)?;
        reset_sqlite_sequence_to_max_id_in_tx(tx, "mandatory_expenses")?;
        Ok(deleted)
    })?.value;
    Ok(i64::try_from(deleted).unwrap_or(i64::MAX))
}

pub fn mandatory_add_to_records(
    db_path: &str,
    payload: &MandatoryAddToRecordsPayload,
) -> StorageResult<RecordRow> {
    let committed = write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {

        if payload.template_id <= 0 {
            return Err("Mandatory template id is required".to_owned());
        }
        let template = mandatory_template_in_tx(tx, payload.template_id)?;
        insert_mandatory_record_from_template_in_tx(
            tx,
            &template,
            payload.date.trim(),
            payload.wallet_id,
            true,
        )?;
        let record_id = tx.last_insert_rowid();
        tx.renumber_on_commit(IdSequence::Records);
        Ok(record_id)
    })?;
    let normalized_record_id = committed.ids.resolve(IdSequence::Records, committed.value);
    record_get_row(db_path, normalized_record_id)?
        .ok_or_else(|| format!("Record not found: {normalized_record_id}"))
}

pub fn mandatory_apply_auto_payments(
    db_path: &str,
    today: &str,
) -> StorageResult<MandatoryAutoPayResult> {
    validate_ymd_syntax(today)
        .map_err(|error| format!("auto-pay service date is invalid ({today}): {error}"))?;
    let committed = write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {
        let today_parts = parse_ymd_parts(today)?;
        let templates = mandatory_templates_in_tx(tx)?;
        let mut inserted_record_ids = Vec::new();

        for template in templates {
            if !template.auto_pay {
                continue;
            }
            let anchor_raw = template.date.trim();
            if anchor_raw.is_empty() {
                continue;
            }
            let anchor = parse_ymd_parts(anchor_raw).map_err(|error| {
                format!(
                    "auto-pay template {} has invalid anchor date ({}): {}",
                    template.id, anchor_raw, error
                )
            })?;
            if today_parts < anchor {
                continue;
            }
            let Some(target_date) =
                mandatory_auto_pay_target_date(&template.period, anchor, today_parts)
            else {
                continue;
            };
            if target_date < anchor {
                continue;
            }
            if target_date > today_parts {
                continue;
            }
            let target_date_text = ymd_text(target_date);
            if mandatory_generated_record_exists_in_tx(tx, &template, &target_date_text)? {
                continue;
            }
            insert_mandatory_record_from_template_in_tx(
                tx,
                &template,
                &target_date_text,
                template.wallet_id,
                false,
            )
            .map_err(|error| {
                format!(
                    "auto-pay failed for template {} anchor={} target={} today={}: {}",
                    template.id, anchor_raw, target_date_text, today, error
                )
            })?;
            inserted_record_ids.push(tx.last_insert_rowid());
        }
        tx.renumber_on_commit(IdSequence::Records);
        Ok(inserted_record_ids)
    })?;
    let normalized_ids: Vec<i64> = committed
        .value
        .into_iter()
        .map(|id| committed.ids.resolve(IdSequence::Records, id))
        .collect();

    let mut created_records = Vec::new();
    for record_id in normalized_ids {
        if let Some(row) = record_get_row(db_path, record_id)? {
            created_records.push(row);
        }
    }
    Ok(MandatoryAutoPayResult { created_records })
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
    let rate_text = resolve_currency_rate_in_tx(conn, &base_currency, &currency, &date)?;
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
    let amount_base_minor = to_minor_units(&payload.amount_base)?;
    if amount_base_minor <= 0 {
        return Err("Mandatory amount must be positive".to_owned());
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
    Ok(())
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
) -> StorageResult<TransferWallet> {
    if wallet_id <= 0 {
        return Err("Mandatory wallet is required".to_owned());
    }
    let wallet = tx
        .query_row(
            "SELECT id, allow_negative, is_active FROM wallets WHERE id = ?1",
            [wallet_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)? != 0,
                    row.get::<_, i64>(2)? != 0,
                ))
            },
        )
        .optional()
        .map_err(sqlite_err)?;
    let Some((id, allow_negative, is_active)) = wallet else {
        return Err(format!("Mandatory wallet not found: {wallet_id}"));
    };
    if !is_active {
        return Err("Mandatory wallet is inactive".to_owned());
    }
    Ok(TransferWallet { id, allow_negative })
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
                amount_original: money_value_from_sql_row(row, 2, 3)?,
                currency: row.get(4)?,
                rate_at_operation: rate_value_from_sql_row(row, 5, 6)?,
                amount_base: money_value_from_sql_row(row, 7, 8)?,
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
    tx: &rusqlite::Transaction<'_>,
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
                amount_original: money_value_from_sql_row(row, 2, 3)?,
                currency: row.get(4)?,
                rate_at_operation: rate_value_from_sql_row(row, 5, 6)?,
                amount_base: money_value_from_sql_row(row, 7, 8)?,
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
    enforce_balance: bool,
) -> StorageResult<()> {
    let date = date.trim();
    if date.is_empty() {
        return Err("Mandatory record date is required".to_owned());
    }
    validate_ymd_date(date)?;
    let wallet = validate_active_wallet_for_mandatory_in_tx(tx, wallet_id)?;
    let amount_minor = to_minor_units(&template.amount_base.to_string())?;
    if amount_minor <= 0 {
        return Err("Mandatory amount must be positive".to_owned());
    }
    let amount_original_minor = to_minor_units(&template.amount_original.to_string())?;
    if enforce_balance && !wallet.allow_negative {
        // Compare in the wallet's own currency, as the wallet balance is kept.
        let balance_minor = wallet_native_balance_minor_in_tx(tx, wallet.id)?;
        if balance_minor - amount_original_minor < 0 {
            return Err("Insufficient funds in wallet".to_owned());
        }
    }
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
            template.amount_original,
            amount_original_minor,
            template.currency.as_str(),
            rate_value,
            rate_text.as_str(),
            template.amount_base,
            amount_minor,
            template.category.as_str(),
            template.note.as_str(),
            template.period.as_str(),
        ),
    )
    .map_err(sqlite_err)?;
    Ok(())
}

pub(crate) fn mandatory_generated_record_exists_in_tx(
    tx: &rusqlite::Transaction<'_>,
    template: &MandatoryExpenseRow,
    date: &str,
) -> StorageResult<bool> {
    tx.query_row(
        "SELECT 1
         FROM records
         WHERE type = 'mandatory_expense'
           AND wallet_id = ?1
           AND category = ?2
           AND note = ?3
           AND period = ?4
           AND date = ?5
         LIMIT 1",
        (
            template.wallet_id,
            template.category.as_str(),
            template.note.as_str(),
            template.period.as_str(),
            date,
        ),
        |_| Ok(()),
    )
    .optional()
    .map(|row| row.is_some())
    .map_err(sqlite_err)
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
        assert_eq!(created.amount_base, 25.26);
        assert_eq!(created.currency, "KZT");
        assert!(created.auto_pay);

        let updated = mandatory_template_update(
            &db_path,
            created.id,
            &MandatoryTemplateUpdatePayload {
                wallet_id: 2,
                amount_base: "30".to_owned(),
                period: "weekly".to_owned(),
                date: "".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(updated.wallet_id, 2);
        assert_eq!(updated.amount_base, 30.0);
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
            },
        )
        .unwrap();
        assert_eq!(quote.rate_at_operation, "500");
        assert_eq!(quote.amount_base, "12630.00");
        assert_eq!(quote.amount_base_minor, 1_263_000);
        let foreign_template = mandatory_template_create(&db_path, &usd).unwrap();
        assert_eq!(foreign_template.currency, "USD");
        assert_eq!(foreign_template.amount_base, 12500.0);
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

    #[test]
    fn mandatory_auto_pay_creates_due_records_and_skips_duplicates() {
        let db_path = create_balance_test_db();
        let daily = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 2,
                amount_original: "5".to_owned(),
                currency: "KZT".to_owned(),
                category: "Daily".to_owned(),
                note: "Coffee".to_owned(),
                period: "daily".to_owned(),
                date: "2026-02-01".to_owned(),
            },
        )
        .unwrap();
        let monthly = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 2,
                amount_original: "7".to_owned(),
                currency: "KZT".to_owned(),
                category: "Monthly".to_owned(),
                note: "Month end".to_owned(),
                period: "monthly".to_owned(),
                date: "2026-01-31".to_owned(),
            },
        )
        .unwrap();
        let result = mandatory_apply_auto_payments(&db_path, "2026-02-28").unwrap();
        assert_eq!(result.created_records.len(), 3);
        assert!(
            result
                .created_records
                .iter()
                .any(|record| record.category == daily.category && record.date == "2026-02-28")
        );
        assert!(
            result.created_records.iter().any(|record| {
                record.category == monthly.category && record.date == "2026-02-28"
            })
        );

        let duplicate = mandatory_apply_auto_payments(&db_path, "2026-02-28").unwrap();
        assert!(duplicate.created_records.is_empty());

        let future = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 2,
                amount_original: "9".to_owned(),
                currency: "KZT".to_owned(),
                category: "Future".to_owned(),
                note: "Not yet".to_owned(),
                period: "daily".to_owned(),
                date: "2026-03-01".to_owned(),
            },
        )
        .unwrap();
        let skipped = mandatory_apply_auto_payments(&db_path, "2026-02-28").unwrap();
        assert!(
            skipped
                .created_records
                .iter()
                .all(|record| record.category != future.category)
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn mandatory_auto_pay_skips_future_anchors_without_error() {
        let db_path = create_balance_test_db();
        let future = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 2,
                amount_original: "9".to_owned(),
                currency: "KZT".to_owned(),
                category: "Future".to_owned(),
                note: "Not yet".to_owned(),
                period: "daily".to_owned(),
                date: "2099-02-28".to_owned(),
            },
        )
        .unwrap();

        let result = mandatory_apply_auto_payments(&db_path, "2026-06-21").unwrap();

        assert!(
            result
                .created_records
                .iter()
                .all(|record| record.category != future.category)
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn mandatory_auto_pay_monthly_waits_until_anchor_day_each_month() {
        let db_path = create_balance_test_db();
        let monthly = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 2,
                amount_original: "11".to_owned(),
                currency: "KZT".to_owned(),
                category: "Monthly".to_owned(),
                note: "Due on 13th".to_owned(),
                period: "monthly".to_owned(),
                date: "2026-03-13".to_owned(),
            },
        )
        .unwrap();

        let before_due = mandatory_apply_auto_payments(&db_path, "2026-06-12").unwrap();
        assert!(before_due.created_records.is_empty());

        let on_due = mandatory_apply_auto_payments(&db_path, "2026-06-13").unwrap();
        assert!(
            on_due
                .created_records
                .iter()
                .any(|record| record.category == monthly.category && record.date == "2026-06-13")
        );

        let duplicate = mandatory_apply_auto_payments(&db_path, "2026-06-21").unwrap();
        assert!(
            !duplicate.created_records.iter().any(|record| {
                record.category == monthly.category && record.date == "2026-06-13"
            })
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn mandatory_auto_pay_daily_runs_each_day_after_anchor() {
        let db_path = create_balance_test_db();
        let daily = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 2,
                amount_original: "4".to_owned(),
                currency: "KZT".to_owned(),
                category: "Daily anchor".to_owned(),
                note: "Every day after anchor".to_owned(),
                period: "daily".to_owned(),
                date: "2026-06-20".to_owned(),
            },
        )
        .unwrap();

        let before_anchor = mandatory_apply_auto_payments(&db_path, "2026-06-19").unwrap();
        assert!(
            !before_anchor
                .created_records
                .iter()
                .any(|record| record.category == daily.category)
        );

        let on_anchor = mandatory_apply_auto_payments(&db_path, "2026-06-20").unwrap();
        assert!(
            on_anchor
                .created_records
                .iter()
                .any(|record| record.category == daily.category && record.date == "2026-06-20")
        );

        let next_day = mandatory_apply_auto_payments(&db_path, "2026-06-21").unwrap();
        assert!(
            next_day
                .created_records
                .iter()
                .any(|record| record.category == daily.category && record.date == "2026-06-21")
        );

        let duplicate = mandatory_apply_auto_payments(&db_path, "2026-06-21").unwrap();
        assert!(
            !duplicate
                .created_records
                .iter()
                .any(|record| record.category == daily.category && record.date == "2026-06-21")
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn mandatory_auto_pay_weekly_runs_on_anchor_weekday_each_week() {
        let db_path = create_balance_test_db();
        let weekly = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 2,
                amount_original: "6".to_owned(),
                currency: "KZT".to_owned(),
                category: "Weekly anchor".to_owned(),
                note: "Every Monday".to_owned(),
                period: "weekly".to_owned(),
                date: "2026-06-15".to_owned(),
            },
        )
        .unwrap();

        let before_anchor = mandatory_apply_auto_payments(&db_path, "2026-06-14").unwrap();
        assert!(
            !before_anchor
                .created_records
                .iter()
                .any(|record| record.category == weekly.category)
        );

        let on_anchor = mandatory_apply_auto_payments(&db_path, "2026-06-15").unwrap();
        assert!(
            on_anchor
                .created_records
                .iter()
                .any(|record| record.category == weekly.category && record.date == "2026-06-15")
        );

        let later_same_week = mandatory_apply_auto_payments(&db_path, "2026-06-18").unwrap();
        assert!(
            !later_same_week
                .created_records
                .iter()
                .any(|record| record.category == weekly.category && record.date == "2026-06-15")
        );

        let next_week = mandatory_apply_auto_payments(&db_path, "2026-06-22").unwrap();
        assert!(
            next_week
                .created_records
                .iter()
                .any(|record| record.category == weekly.category && record.date == "2026-06-22")
        );
        remove_test_db(&db_path);
    }

    #[test]
    fn mandatory_auto_pay_matches_legacy_balance_behavior() {
        let db_path = create_balance_test_db();
        mandatory_template_delete_all(&db_path).unwrap();
        let template = mandatory_template_create(
            &db_path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 1,
                amount_original: "5000".to_owned(),
                currency: "KZT".to_owned(),
                category: "Large autopay".to_owned(),
                note: "Legacy batch behavior".to_owned(),
                period: "daily".to_owned(),
                date: "2026-06-01".to_owned(),
            },
        )
        .unwrap();

        let manual = mandatory_add_to_records(
            &db_path,
            &MandatoryAddToRecordsPayload {
                template_id: template.id,
                date: "2026-06-02".to_owned(),
                wallet_id: 1,
            },
        )
        .unwrap_err();
        assert!(manual.contains("Insufficient funds in wallet"));

        let result = mandatory_apply_auto_payments(&db_path, "2026-06-02").unwrap();
        assert!(
            result.created_records.iter().any(|record| {
                record.category == "Large autopay" && record.date == "2026-06-02"
            })
        );
        remove_test_db(&db_path);
    }
}
