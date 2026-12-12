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
        let amount_base_minor = to_minor_units(&payload.amount_base)?;
        let amount_original = quantize_money_text(&payload.amount_original)?
            .parse::<f64>()
            .map_err(|_| "invalid mandatory amount_original".to_owned())?;
        let amount_base = quantize_money_text(&payload.amount_base)?
            .parse::<f64>()
            .map_err(|_| "invalid mandatory amount_base".to_owned())?;
        let rate_text = quantize_rate_text(&payload.rate_at_operation)?;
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
    let amount_original_minor = to_minor_units(&payload.amount_original)?;
    let amount_base_minor = to_minor_units(&payload.amount_base)?;
    if amount_original_minor <= 0 || amount_base_minor <= 0 {
        return Err("Mandatory amount must be positive".to_owned());
    }
    let rate_text = quantize_rate_text(&payload.rate_at_operation)?;
    let rate = rate_text
        .parse::<f64>()
        .map_err(|_| "invalid mandatory rate_at_operation".to_owned())?;
    if rate <= 0.0 {
        return Err("Mandatory rate_at_operation must be positive".to_owned());
    }
    Ok(())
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
