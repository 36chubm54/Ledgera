//! Standalone income/expense records: list, filter, create, update, delete.

use super::*;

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
                amount_original: money_value_from_sql_row(row, 6, 7)?,
                currency: row.get(8)?,
                rate_at_operation: rate_value_from_sql_row(row, 9, 10)?,
                amount_base: money_value_from_sql_row(row, 11, 12)?,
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
    let mut sql = String::from(RECORD_SELECT);
    let mut clauses: Vec<String> = Vec::new();
    let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

    if let Some(start_date) = filter
        .start_date
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        clauses.push("date >= ?".to_owned());
        params.push(Box::new(start_date.to_owned()));
    }
    if let Some(end_date) = filter.end_date.as_deref().filter(|value| !value.is_empty()) {
        clauses.push("date <= ?".to_owned());
        params.push(Box::new(end_date.to_owned()));
    }
    if let Some(wallet_id) = filter.wallet_id {
        clauses.push("wallet_id = ?".to_owned());
        params.push(Box::new(wallet_id));
    }
    if let Some(record_type) = filter
        .record_type
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        clauses.push("type = ?".to_owned());
        params.push(Box::new(record_type.to_owned()));
    }

    if !clauses.is_empty() {
        sql.push_str(" WHERE ");
        sql.push_str(&clauses.join(" AND "));
    }
    sql.push_str(" ORDER BY date DESC, id DESC");

    let param_refs: Vec<&dyn rusqlite::ToSql> = params
        .iter()
        .map(|param| param.as_ref() as &dyn rusqlite::ToSql)
        .collect();
    with_cached_read_connection(db_path, |conn| record_row_dicts(conn, &sql, &param_refs))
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
