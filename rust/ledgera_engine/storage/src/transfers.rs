//! Transfers between wallets, in the base currency and across currencies, with commission records.

use super::*;

pub fn transfer_list_rows(db_path: &str) -> StorageResult<Vec<TransferRow>> {
    let conn = open_sqlite_connection(db_path)?;
    let mut stmt = conn
        .prepare(
            "SELECT
                id,
                from_wallet_id,
                to_wallet_id,
                date,
                amount_original,
                amount_original_minor,
                currency,
                rate_at_operation,
                rate_at_operation_text,
                amount_base,
                amount_base_minor,
                note
             FROM transfers
             ORDER BY id",
        )
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok(TransferRow {
                id: row.get(0)?,
                from_wallet_id: row.get(1)?,
                to_wallet_id: row.get(2)?,
                date: row.get(3)?,
                amount_original: money_value_from_sql_row(row, 4, 5)?,
                currency: row.get(6)?,
                rate_at_operation: rate_value_from_sql_row(row, 7, 8)?,
                amount_base: money_value_from_sql_row(row, 9, 10)?,
                note: row.get(11)?,
            })
        })
        .map_err(sqlite_err)?;

    let mut result = Vec::new();
    for row in rows {
        result.push(row.map_err(sqlite_err)?);
    }
    Ok(result)
}

pub fn transfer_get_row(db_path: &str, transfer_id: i64) -> StorageResult<Option<TransferRow>> {
    if transfer_id <= 0 {
        return Ok(None);
    }
    Ok(transfer_list_rows(db_path)?
        .into_iter()
        .find(|row| row.id == transfer_id))
}

pub fn transfer_id_by_record_index(db_path: &str, index: i64) -> StorageResult<Option<i64>> {
    if index < 0 {
        return Ok(None);
    }
    let conn = open_sqlite_connection(db_path)?;
    conn.query_row(
        "SELECT transfer_id
         FROM records
         ORDER BY id
         LIMIT 1 OFFSET ?1",
        [index],
        |row| row.get::<_, Option<i64>>(0),
    )
    .optional()
    .map_err(sqlite_err)
    .map(|value| value.flatten())
}

pub fn create_transfer(
    db_path: &str,
    payload: &TransferCreatePayload,
) -> StorageResult<TransferRow> {
    let transfer_id = write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {

        if payload.from_wallet_id <= 0 || payload.to_wallet_id <= 0 {
            return Err("Transfer wallets are required".to_owned());
        }
        if payload.from_wallet_id == payload.to_wallet_id {
            return Err("Transfer wallets must be different".to_owned());
        }
        if payload.date.trim().is_empty() {
            return Err("Transfer date is required".to_owned());
        }
        validate_ymd_date(payload.date.trim())?;

        let from_wallet = active_wallet_in_tx(tx, payload.from_wallet_id, "source")?;
        active_wallet_in_tx(tx, payload.to_wallet_id, "target")?;
        let source_wallet_currency = wallet_currency_in_tx(tx, from_wallet.id)?;
        let target_wallet_currency = wallet_currency_in_tx(tx, payload.to_wallet_id)?;
        if source_wallet_currency != target_wallet_currency {
            return Err("Wallet currencies differ; use a currency transfer".to_owned());
        }

        let currency = payload.currency.trim().to_uppercase();
        validate_currency_code(&currency)?;
        if currency != source_wallet_currency {
            return Err("Transfer currency must match both wallet currencies".to_owned());
        }
        let commission_currency = if payload.commission_currency.trim().is_empty() {
            source_wallet_currency.clone()
        } else {
            payload.commission_currency.trim().to_uppercase()
        };
        validate_currency_code(&commission_currency)?;
        if commission_currency != source_wallet_currency {
            return Err("Commission currency must match the wallet currency".to_owned());
        }

        let amount_minor = to_minor_units(&payload.amount)?;
        if amount_minor <= 0 {
            return Err("Transfer amount must be positive".to_owned());
        }
        let commission_text = payload.commission_amount.trim();
        let commission_minor = if commission_text.is_empty() {
            0
        } else {
            to_minor_units(commission_text)?
        };
        if commission_minor < 0 {
            return Err("Commission amount must be non-negative".to_owned());
        }
        if !from_wallet.allow_negative {
            let balance_minor = wallet_native_balance_minor_in_tx(tx, payload.from_wallet_id)?;
            if balance_minor - amount_minor - commission_minor < 0 {
                return Err("Insufficient funds in source wallet".to_owned());
            }
        }

        let amount_text = quantize_money_text(&payload.amount)?;
        let amount_value = amount_text
            .parse::<f64>()
            .map_err(|_| "invalid transfer amount".to_owned())?;
        let commission_value = if commission_minor > 0 {
            quantize_money_text(commission_text)?
                .parse::<f64>()
                .map_err(|_| "invalid commission amount".to_owned())?
        } else {
            0.0
        };
        let base_currency = base_currency_code_in_tx(tx)?;
        let rate_text = quantize_rate_text(&resolve_currency_rate_in_tx(
            tx,
            &base_currency,
            &currency,
            payload.date.trim(),
        )?)?;
        let rate_value = rate_text
            .parse::<f64>()
            .map_err(|_| "invalid transfer rate".to_owned())?;
        let amount_base_minor = convert_minor_units_by_rate_ratio(amount_minor, &rate_text, "1")?;
        let commission_base_minor =
            convert_minor_units_by_rate_ratio(commission_minor, &rate_text, "1")?;
        let note = payload.note.trim();

        tx.execute(
            "INSERT INTO transfers (
                from_wallet_id,
                to_wallet_id,
                date,
                amount_original,
                amount_original_minor,
                currency,
                rate_at_operation,
                rate_at_operation_text,
                amount_base,
                amount_base_minor,
                note
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            (
                payload.from_wallet_id,
                payload.to_wallet_id,
                payload.date.trim(),
                amount_value,
                amount_minor,
                currency.as_str(),
                rate_value,
                rate_text.as_str(),
                amount_base_minor as f64 / 100.0,
                amount_base_minor,
                note,
            ),
        )
        .map_err(sqlite_err)?;
        let transfer_id = tx.last_insert_rowid();

        insert_transfer_record_in_tx(
            tx,
            "expense",
            payload.date.trim(),
            payload.from_wallet_id,
            Some(transfer_id),
            amount_value,
            amount_minor,
            currency.as_str(),
            rate_value,
            rate_text.as_str(),
            amount_base_minor,
            "Transfer",
            note,
        )?;
        insert_transfer_record_in_tx(
            tx,
            "income",
            payload.date.trim(),
            payload.to_wallet_id,
            Some(transfer_id),
            amount_value,
            amount_minor,
            currency.as_str(),
            rate_value,
            rate_text.as_str(),
            amount_base_minor,
            "Transfer",
            note,
        )?;
        if commission_minor > 0 {
            insert_transfer_record_in_tx(
                tx,
                "expense",
                payload.date.trim(),
                payload.from_wallet_id,
                None,
                commission_value,
                commission_minor,
                commission_currency.as_str(),
                rate_value,
                rate_text.as_str(),
                commission_base_minor,
                "Commission",
                &format!("[transfer:{transfer_id}]"),
            )?;
        }
        tx.renumber_on_commit(IdSequence::Records);
        Ok(transfer_id)
    })?.value;
    transfer_list_rows(db_path)?
        .into_iter()
        .find(|row| row.id == transfer_id)
        .ok_or_else(|| format!("Transfer not found: {transfer_id}"))
}

pub fn update_transfer(
    db_path: &str,
    transfer_id: i64,
    payload: &TransferUpdatePayload,
) -> StorageResult<TransferRow> {
    if transfer_id <= 0 {
        return Err("Transfer id is required".to_owned());
    }
    write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {

        if payload.from_wallet_id <= 0 || payload.to_wallet_id <= 0 {
            return Err("Transfer wallets are required".to_owned());
        }
        if payload.from_wallet_id == payload.to_wallet_id {
            return Err("Transfer wallets must be different".to_owned());
        }
        if payload.date.trim().is_empty() {
            return Err("Transfer date is required".to_owned());
        }
        validate_ymd_date(payload.date.trim())?;

        let from_wallet = active_wallet_in_tx(tx, payload.from_wallet_id, "source")?;
        active_wallet_in_tx(tx, payload.to_wallet_id, "target")?;
        let source_wallet_currency = wallet_currency_in_tx(tx, from_wallet.id)?;
        let target_wallet_currency = wallet_currency_in_tx(tx, payload.to_wallet_id)?;
        if source_wallet_currency != target_wallet_currency {
            return Err("Wallet currencies differ; use a currency transfer".to_owned());
        }

        let currency = payload.currency.trim().to_uppercase();
        validate_currency_code(&currency)?;
        if currency != source_wallet_currency {
            return Err("Transfer currency must match both wallet currencies".to_owned());
        }

        let amount_minor = to_minor_units(&payload.amount)?;
        if amount_minor <= 0 {
            return Err("Transfer amount must be positive".to_owned());
        }
        let amount_text = quantize_money_text(&payload.amount)?;
        let amount_value = amount_text
            .parse::<f64>()
            .map_err(|_| "invalid transfer amount".to_owned())?;
        let base_currency = base_currency_code_in_tx(tx)?;
        let rate_text = quantize_rate_text(&resolve_currency_rate_in_tx(
            tx,
            &base_currency,
            &currency,
            payload.date.trim(),
        )?)?;
        let rate_value = rate_text
            .parse::<f64>()
            .map_err(|_| "invalid transfer rate".to_owned())?;
        let amount_base_minor = convert_minor_units_by_rate_ratio(amount_minor, &rate_text, "1")?;
        let note = payload.note.trim();

        let existing = tx
            .query_row(
                "SELECT id FROM transfers WHERE id = ?1",
                [transfer_id],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .map_err(sqlite_err)?;
        if existing.is_none() {
            return Err(format!("Transfer not found: {transfer_id}"));
        }

        let linked = transfer_linked_record_ids_in_tx(tx, transfer_id)?;
        let commission_marker = format!("[transfer:{transfer_id}]");
        let commission_minor = tx
            .query_row(
                "SELECT COALESCE(SUM(COALESCE(amount_original_minor, CAST(ROUND(amount_original * 100.0) AS INTEGER))), 0)
                 FROM records
                 WHERE transfer_id IS NULL
                   AND note = ?1",
                [commission_marker.as_str()],
                |row| row.get::<_, i64>(0),
            )
            .map_err(sqlite_err)?;

        if !from_wallet.allow_negative {
            let balance_minor = wallet_native_balance_minor_excluding_transfer_in_tx(
                tx,
                payload.from_wallet_id,
                transfer_id,
            )?;
            if balance_minor - amount_minor - commission_minor < 0 {
                return Err("Insufficient funds in source wallet".to_owned());
            }
        }

        tx.execute(
            "UPDATE transfers
             SET from_wallet_id = ?1,
                 to_wallet_id = ?2,
                 date = ?3,
                 amount_original = ?4,
                 amount_original_minor = ?5,
                 currency = ?6,
                 rate_at_operation = ?7,
                 rate_at_operation_text = ?8,
                 amount_base = ?9,
                 amount_base_minor = ?10,
                 note = ?11
             WHERE id = ?12",
            (
                payload.from_wallet_id,
                payload.to_wallet_id,
                payload.date.trim(),
                amount_value,
                amount_minor,
                currency.as_str(),
                rate_value,
                rate_text.as_str(),
                amount_base_minor as f64 / 100.0,
                amount_base_minor,
                note,
                transfer_id,
            ),
        )
        .map_err(sqlite_err)?;

        tx.execute(
            "UPDATE records
             SET date = ?1,
                 wallet_id = ?2,
                 amount_original = ?3,
                 amount_original_minor = ?4,
                 currency = ?5,
                 rate_at_operation = ?6,
                 rate_at_operation_text = ?7,
                 amount_base = ?8,
                 amount_base_minor = ?9,
                 category = 'Transfer',
                 note = ?10
             WHERE id = ?11",
            (
                payload.date.trim(),
                payload.from_wallet_id,
                amount_value,
                amount_minor,
                currency.as_str(),
                rate_value,
                rate_text.as_str(),
                amount_base_minor as f64 / 100.0,
                amount_base_minor,
                note,
                linked.expense_record_id,
            ),
        )
        .map_err(sqlite_err)?;

        tx.execute(
            "UPDATE records
             SET date = ?1,
                 wallet_id = ?2,
                 amount_original = ?3,
                 amount_original_minor = ?4,
                 currency = ?5,
                 rate_at_operation = ?6,
                 rate_at_operation_text = ?7,
                 amount_base = ?8,
                 amount_base_minor = ?9,
                 category = 'Transfer',
                 note = ?10
             WHERE id = ?11",
            (
                payload.date.trim(),
                payload.to_wallet_id,
                amount_value,
                amount_minor,
                currency.as_str(),
                rate_value,
                rate_text.as_str(),
                amount_base_minor as f64 / 100.0,
                amount_base_minor,
                note,
                linked.income_record_id,
            ),
        )
        .map_err(sqlite_err)?;

        tx.execute(
            "UPDATE records
             SET date = ?1,
                 wallet_id = ?2
             WHERE transfer_id IS NULL
               AND note = ?3",
            (
                payload.date.trim(),
                payload.from_wallet_id,
                commission_marker.as_str(),
            ),
        )
        .map_err(sqlite_err)?;

        // The commission keeps its amount; its base amount follows the new date's rate.
        let commission_rows = {
            let mut stmt = tx
                .prepare(
                    "SELECT id, COALESCE(amount_original_minor, CAST(ROUND(amount_original * 100.0) AS INTEGER))
                     FROM records
                     WHERE transfer_id IS NULL AND note = ?1",
                )
                .map_err(sqlite_err)?;
            stmt.query_map([commission_marker.as_str()], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(sqlite_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(sqlite_err)?
        };
        for (record_id, original_minor) in commission_rows {
            let base_minor = convert_minor_units_by_rate_ratio(original_minor, &rate_text, "1")?;
            tx.execute(
                "UPDATE records
                 SET rate_at_operation = ?1,
                     rate_at_operation_text = ?2,
                     amount_base = ?3,
                     amount_base_minor = ?4
                 WHERE id = ?5",
                (
                    rate_value,
                    rate_text.as_str(),
                    base_minor as f64 / 100.0,
                    base_minor,
                    record_id,
                ),
            )
            .map_err(sqlite_err)?;
        }

        // A transfer first made as a currency transfer keeps its own source/target
        // columns; both wallets now share one currency, so they mirror the amount.
        if table_has_column(tx, "transfers", "source_currency")? {
            tx.execute(
                "UPDATE transfers
             SET source_amount_original = amount_original,
                 source_amount_original_minor = amount_original_minor,
                 source_currency = currency,
                 target_amount_original = amount_original,
                 target_amount_original_minor = amount_original_minor,
                 target_currency = currency,
                 conversion_rate = 1.0,
                 conversion_rate_text = ?1
             WHERE id = ?2
               AND (source_currency IS NOT NULL OR target_currency IS NOT NULL)",
                (quantize_rate_text("1")?.as_str(), transfer_id),
            )
            .map_err(sqlite_err)?;
        }
        tx.renumber_on_commit(IdSequence::Records);
        Ok(())
    })?;
    transfer_get_row(db_path, transfer_id)?
        .ok_or_else(|| format!("Transfer not found: {transfer_id}"))
}

pub fn delete_transfer(db_path: &str, transfer_id: i64) -> StorageResult<bool> {
    if transfer_id <= 0 {
        return Err("Transfer id is required".to_owned());
    }
    write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {

        let existing = tx
            .query_row(
                "SELECT id FROM transfers WHERE id = ?1",
                [transfer_id],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .map_err(sqlite_err)?;
        if existing.is_none() {
            return Err(format!("Transfer not found: {transfer_id}"));
        }
        delete_operations_in_tx(tx, &[], &[], &[transfer_id], 0)?;
        reset_sqlite_sequence_to_max_id_in_tx(tx, "transfers")?;
        tx.renumber_on_commit(IdSequence::Records);
        Ok(())
    })?;
    Ok(true)
}

pub(crate) fn ensure_transfer_currency_columns_on_conn(conn: &Connection) -> StorageResult<()> {
    let columns = table_columns_for_connection(conn, "transfers")?;
    for (name, definition) in [
        ("source_amount_original", "REAL"),
        ("source_amount_original_minor", "INTEGER"),
        ("source_currency", "TEXT"),
        ("target_amount_original", "REAL"),
        ("target_amount_original_minor", "INTEGER"),
        ("target_currency", "TEXT"),
        ("conversion_rate", "REAL"),
        ("conversion_rate_text", "TEXT"),
    ] {
        if !columns.iter().any(|column| column == name) {
            conn.execute(
                &format!("ALTER TABLE transfers ADD COLUMN {name} {definition}"),
                [],
            )
            .map_err(sqlite_err)?;
        }
    }
    Ok(())
}

pub(crate) fn table_columns_for_connection(conn: &Connection, table: &str) -> StorageResult<Vec<String>> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(sqlite_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

pub(crate) fn ensure_transfer_currency_columns(tx: &rusqlite::Transaction<'_>) -> StorageResult<()> {
    let columns = table_columns_for_connection(tx, "transfers")?;
    for (name, definition) in [
        ("source_amount_original", "REAL"),
        ("source_amount_original_minor", "INTEGER"),
        ("source_currency", "TEXT"),
        ("target_amount_original", "REAL"),
        ("target_amount_original_minor", "INTEGER"),
        ("target_currency", "TEXT"),
        ("conversion_rate", "REAL"),
        ("conversion_rate_text", "TEXT"),
    ] {
        if !columns.iter().any(|column| column == name) {
            tx.execute(
                &format!("ALTER TABLE transfers ADD COLUMN {name} {definition}"),
                [],
            )
            .map_err(sqlite_err)?;
        }
    }
    Ok(())
}

/// A stored rate text as f64 for the legacy REAL column, without panicking on bad text.
pub(crate) fn rate_text_value(text: &str) -> StorageResult<f64> {
    text.parse::<f64>()
        .map_err(|_| format!("Invalid currency rate: {text}"))
}

pub fn create_currency_transfer(
    db_path: &str,
    payload: &CurrencyTransferCreatePayload,
) -> StorageResult<CurrencyTransferRow> {
    let transfer_id = write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {
        ensure_transfer_currency_columns(tx)?;
        if payload.from_wallet_id <= 0
            || payload.to_wallet_id <= 0
            || payload.from_wallet_id == payload.to_wallet_id
        {
            return Err("Transfer wallets must be different".to_owned());
        }
        validate_ymd_date(payload.date.trim())?;
        let from_wallet = active_wallet_in_tx(tx, payload.from_wallet_id, "source")?;
        let to_wallet = active_wallet_in_tx(tx, payload.to_wallet_id, "target")?;
        let resolved = resolve_currency_transfer_in_tx(tx, payload, &from_wallet, &to_wallet)?;
        let source_currency = resolved.source_currency.clone();
        let target_currency = resolved.target_currency.clone();
        let source_rate_text = resolved.source_rate.clone();
        let target_rate_text = resolved.target_rate.clone();
        let conversion_rate_text = resolved.conversion_rate.clone();
        let base_currency = base_currency_code_in_tx(tx)?;
        let source_minor = resolved.source_amount_minor;
        let target_minor = resolved.target_amount_minor;
        let conversion_rate = conversion_rate_text
            .parse::<f64>()
            .map_err(|_| "Invalid conversion rate".to_owned())?;
        if source_minor <= 0 || target_minor <= 0 {
            return Err("Calculated transfer amounts must be positive".to_owned());
        }
        let source_base_minor =
            convert_minor_units_by_rate_ratio(source_minor, &source_rate_text, "1")?;
        let target_base_minor =
            convert_minor_units_by_rate_ratio(target_minor, &target_rate_text, "1")?;
        let validation = validate_currency_transfer_in_tx(tx, payload, &resolved, &from_wallet)?;
        let commission_minor = validation.commission_minor;
        let commission_currency = validation.commission_currency;
        let commission_base_minor = validation.commission_base_minor;
        let source_value = source_minor as f64 / 100.0;
        let target_value = target_minor as f64 / 100.0;
        tx.execute(
            "INSERT INTO transfers (from_wallet_id, to_wallet_id, date, amount_original, amount_original_minor, currency, rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor, source_amount_original, source_amount_original_minor, source_currency, target_amount_original, target_amount_original_minor, target_currency, conversion_rate, conversion_rate_text, note)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?4, ?5, ?6, ?11, ?12, ?13, ?14, ?15, ?16)",
            rusqlite::params![payload.from_wallet_id, payload.to_wallet_id, payload.date.trim(), source_value, source_minor, source_currency, rate_text_value(&source_rate_text)?, source_rate_text, source_base_minor as f64 / 100.0, source_base_minor, target_value, target_minor, target_currency, conversion_rate, conversion_rate_text, payload.note.trim()],
        ).map_err(sqlite_err)?;
        let transfer_id = tx.last_insert_rowid();
        insert_transfer_record_in_tx(
            tx,
            "expense",
            payload.date.trim(),
            payload.from_wallet_id,
            Some(transfer_id),
            source_value,
            source_minor,
            &source_currency,
            rate_text_value(&source_rate_text)?,
            &source_rate_text,
            source_base_minor,
            "Transfer",
            payload.note.trim(),
        )?;
        insert_transfer_record_in_tx(
            tx,
            "income",
            payload.date.trim(),
            payload.to_wallet_id,
            Some(transfer_id),
            target_value,
            target_minor,
            &target_currency,
            rate_text_value(&target_rate_text)?,
            &target_rate_text,
            target_base_minor,
            "Transfer",
            payload.note.trim(),
        )?;
        if commission_minor > 0 {
            let commission_rate = resolve_currency_rate_in_tx(
                tx,
                &base_currency,
                &commission_currency,
                payload.date.trim(),
            )?;
            insert_transfer_record_in_tx(
                tx,
                "expense",
                payload.date.trim(),
                payload.from_wallet_id,
                None,
                commission_minor as f64 / 100.0,
                commission_minor,
                &commission_currency,
                rate_text_value(&commission_rate)?,
                &commission_rate,
                commission_base_minor,
                "Commission",
                &format!("[transfer:{transfer_id}]"),
            )?;
        }
        tx.renumber_on_commit(IdSequence::Records);
        Ok(transfer_id)
    })?.value;
    let conn = open_sqlite_connection(db_path)?;
    conn.query_row("SELECT id, from_wallet_id, to_wallet_id, date, source_amount_original, source_currency, target_amount_original, target_currency, conversion_rate_text, note FROM transfers WHERE id = ?1", [transfer_id], |row| Ok(CurrencyTransferRow { id: row.get(0)?, from_wallet_id: row.get(1)?, to_wallet_id: row.get(2)?, date: row.get(3)?, source_amount: row.get(4)?, source_currency: row.get(5)?, target_amount: row.get(6)?, target_currency: row.get(7)?, conversion_rate: row.get(8)?, note: row.get(9)? })).map_err(sqlite_err)
}

pub(crate) fn validate_currency_transfer_in_tx(
    tx: &rusqlite::Transaction<'_>,
    payload: &CurrencyTransferCreatePayload,
    resolved: &ResolvedCurrencyTransfer,
    from_wallet: &TransferWallet,
) -> StorageResult<CurrencyTransferValidation> {
    let base_currency = base_currency_code_in_tx(tx)?;
    let commission_minor = if payload.commission_amount.trim().is_empty() {
        0
    } else {
        to_minor_units(&payload.commission_amount)?
    };
    if commission_minor < 0 {
        return Err("Commission amount must be non-negative".to_owned());
    }
    let commission_currency = if payload.commission_currency.trim().is_empty() {
        resolved.source_currency.clone()
    } else {
        payload.commission_currency.trim().to_uppercase()
    };
    validate_currency_code(&commission_currency)?;
    if commission_currency != resolved.source_currency {
        return Err("Commission currency must match the source wallet currency".to_owned());
    }
    let commission_base_minor = if commission_minor == 0 {
        0
    } else {
        let rate = resolve_currency_rate_in_tx(
            tx,
            &base_currency,
            &commission_currency,
            payload.date.trim(),
        )?;
        convert_minor_units_by_rate_ratio(commission_minor, &rate, "1")?
    };
    // Both amounts are in the source wallet's own currency, as is its balance.
    if !from_wallet.allow_negative
        && wallet_native_balance_minor_in_tx(tx, from_wallet.id)?
            < resolved.source_amount_minor + commission_minor
    {
        return Err("Insufficient funds in source wallet".to_owned());
    }
    Ok(CurrencyTransferValidation {
        commission_minor,
        commission_currency,
        commission_base_minor,
    })
}

pub(crate) fn resolve_currency_transfer_in_tx(
    tx: &rusqlite::Transaction<'_>,
    payload: &CurrencyTransferCreatePayload,
    from_wallet: &TransferWallet,
    to_wallet: &TransferWallet,
) -> StorageResult<ResolvedCurrencyTransfer> {
    let source_currency = wallet_currency_in_tx(tx, from_wallet.id)?
        .trim()
        .to_uppercase();
    let target_currency = wallet_currency_in_tx(tx, to_wallet.id)?
        .trim()
        .to_uppercase();
    let amount_currency = payload.amount_currency.trim().to_uppercase();
    validate_currency_code(&source_currency)?;
    validate_currency_code(&target_currency)?;
    validate_currency_code(&amount_currency)?;
    if amount_currency != source_currency && amount_currency != target_currency {
        return Err("Amount currency must match one of the selected wallets".to_owned());
    }
    let base_currency = base_currency_code_in_tx(tx)?;
    let source_rate =
        resolve_currency_rate_in_tx(tx, &base_currency, &source_currency, payload.date.trim())?;
    let target_rate =
        resolve_currency_rate_in_tx(tx, &base_currency, &target_currency, payload.date.trim())?;
    let source_rate_value = source_rate
        .parse::<f64>()
        .map_err(|_| "Invalid source currency rate".to_owned())?;
    let target_rate_value = target_rate
        .parse::<f64>()
        .map_err(|_| "Invalid target currency rate".to_owned())?;
    let entered_minor = to_minor_units(&payload.amount)?;
    if entered_minor <= 0 {
        return Err("Transfer amount must be positive".to_owned());
    }
    let conversion_rate = source_rate_value / target_rate_value;
    let conversion_rate = normalize_currency_rate_text(&format_rate_text(conversion_rate))?;
    let (source_amount_minor, target_amount_minor) = if source_currency == target_currency {
        (entered_minor, entered_minor)
    } else if amount_currency == source_currency {
        (
            entered_minor,
            convert_minor_units_by_rate_ratio(entered_minor, &source_rate, &target_rate)?,
        )
    } else {
        (
            convert_minor_units_by_rate_ratio(entered_minor, &target_rate, &source_rate)?,
            entered_minor,
        )
    };
    if source_amount_minor <= 0 || target_amount_minor <= 0 {
        return Err("Calculated transfer amounts must be positive".to_owned());
    }
    Ok(ResolvedCurrencyTransfer {
        source_amount_minor,
        target_amount_minor,
        source_currency,
        target_currency,
        source_rate,
        target_rate,
        conversion_rate,
    })
}

pub fn currency_transfer_quote(
    db_path: &str,
    payload: &CurrencyTransferCreatePayload,
) -> StorageResult<CurrencyTransferQuoteRow> {
    let conn = open_sqlite_connection(db_path)?;
    let tx = conn.unchecked_transaction().map_err(sqlite_err)?;
    if payload.from_wallet_id <= 0
        || payload.to_wallet_id <= 0
        || payload.from_wallet_id == payload.to_wallet_id
    {
        return Err("Transfer wallets must be different".to_owned());
    }
    validate_ymd_date(payload.date.trim())?;
    let from_wallet = active_wallet_in_tx(&tx, payload.from_wallet_id, "source")?;
    let to_wallet = active_wallet_in_tx(&tx, payload.to_wallet_id, "target")?;
    let resolved = resolve_currency_transfer_in_tx(&tx, payload, &from_wallet, &to_wallet)?;
    validate_currency_transfer_in_tx(&tx, payload, &resolved, &from_wallet)?;
    Ok(CurrencyTransferQuoteRow {
        source_amount: resolved.source_amount_minor as f64 / 100.0,
        source_currency: resolved.source_currency,
        target_amount: resolved.target_amount_minor as f64 / 100.0,
        target_currency: resolved.target_currency,
        conversion_rate: resolved.conversion_rate,
        source_rate: resolved.source_rate,
        target_rate: resolved.target_rate,
    })
}

pub(crate) fn transfer_linked_record_ids_in_tx(
    tx: &rusqlite::Transaction<'_>,
    transfer_id: i64,
) -> StorageResult<TransferLinkedRecordIds> {
    let mut stmt = tx
        .prepare("SELECT id, type FROM records WHERE transfer_id = ?1 ORDER BY id")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([transfer_id], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(sqlite_err)?;
    let mut linked = Vec::new();
    for row in rows {
        linked.push(row.map_err(sqlite_err)?);
    }
    if linked.len() != 2 {
        return Err(format!(
            "Transfer integrity violated for #{transfer_id}: expected 2 linked records, got {}",
            linked.len()
        ));
    }
    let expense_record_id = linked
        .iter()
        .find_map(|(id, record_type)| (record_type == "expense").then_some(*id))
        .ok_or_else(|| {
            format!("Transfer integrity violated for #{transfer_id}: requires one expense and one income")
        })?;
    let income_record_id = linked
        .iter()
        .find_map(|(id, record_type)| (record_type == "income").then_some(*id))
        .ok_or_else(|| {
            format!("Transfer integrity violated for #{transfer_id}: requires one expense and one income")
        })?;
    Ok(TransferLinkedRecordIds {
        expense_record_id,
        income_record_id,
    })
}

pub(crate) fn ensure_transfer_exists_in_tx(
    tx: &rusqlite::Transaction<'_>,
    transfer_id: i64,
) -> StorageResult<()> {
    let exists = tx
        .query_row(
            "SELECT 1 FROM transfers WHERE id = ?1",
            [transfer_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(sqlite_err)?;
    if exists.is_some() {
        Ok(())
    } else {
        Err(format!("Transfer not found: {transfer_id}"))
    }
}

pub(crate) fn normalize_positive_ids(ids: &[i64], label: &str) -> StorageResult<Vec<i64>> {
    let mut unique = HashSet::new();
    let mut normalized = Vec::new();
    for id in ids {
        if *id <= 0 {
            return Err(format!("{label} id is required"));
        }
        if unique.insert(*id) {
            normalized.push(*id);
        }
    }
    normalized.sort_unstable();
    Ok(normalized)
}

pub(crate) fn all_transfer_ids_in_tx(tx: &rusqlite::Transaction<'_>) -> StorageResult<Vec<i64>> {
    let mut stmt = tx
        .prepare("SELECT id FROM transfers ORDER BY id")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, i64>(0))
        .map_err(sqlite_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

pub(crate) fn transfer_commission_marker_in_tx(
    tx: &rusqlite::Transaction<'_>,
    record_id: i64,
) -> StorageResult<Option<TransferCommissionMarker>> {
    let row = tx
        .query_row(
            "SELECT type, date, wallet_id, category, note
             FROM records
             WHERE id = ?1
               AND transfer_id IS NULL
               AND related_debt_id IS NULL",
            [record_id],
            |row| {
                Ok(TransferCommissionMarker {
                    record_type: row.get(0)?,
                    date: row.get(1)?,
                    wallet_id: row.get(2)?,
                    category: row.get(3)?,
                    note: row.get(4)?,
                })
            },
        )
        .optional()
        .map_err(sqlite_err)?;
    Ok(row.filter(|row| transfer_marker_id(&row.note).is_some()))
}

pub(crate) fn ensure_record_wallet_usable_in_tx(
    tx: &rusqlite::Transaction<'_>,
    wallet_id: i64,
    existing_record_id: Option<i64>,
) -> StorageResult<()> {
    let is_active = tx
        .query_row(
            "SELECT is_active FROM wallets WHERE id = ?1",
            [wallet_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(sqlite_err)?
        .ok_or_else(|| format!("Wallet not found: {wallet_id}"))?;
    if is_active != 0 {
        return Ok(());
    }
    // Editing a record that already sits in an archived wallet keeps working;
    // moving or adding a record into an archived wallet does not.
    if let Some(record_id) = existing_record_id {
        let current_wallet = tx
            .query_row(
                "SELECT wallet_id FROM records WHERE id = ?1",
                [record_id],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .map_err(sqlite_err)?;
        if current_wallet == Some(wallet_id) {
            return Ok(());
        }
    }
    Err(format!("Wallet is archived: {wallet_id}"))
}

pub(crate) fn reject_transfer_marker_note(note: &str) -> StorageResult<()> {
    if transfer_marker_id(note).is_some() {
        return Err(
            "Note cannot be a transfer commission marker; commissions are created with the transfer"
                .to_owned(),
        );
    }
    Ok(())
}

pub(crate) fn transfer_marker_id(note: &str) -> Option<i64> {
    let marker = note.trim();
    let id_text = marker
        .strip_prefix("[transfer:")
        .and_then(|value| value.strip_suffix(']'))?;
    let id = id_text.parse::<i64>().ok()?;
    (id > 0).then_some(id)
}

pub(crate) fn validate_transfer_commission_update(
    marker: &TransferCommissionMarker,
    payload: &StandaloneRecordUpdatePayload,
) -> StorageResult<()> {
    if payload.record_type.trim().to_lowercase() != marker.record_type
        || payload.date.trim() != marker.date
        || payload.wallet_id != marker.wallet_id
        || payload.category.trim() != marker.category
        || payload.note.trim() != marker.note
    {
        return Err(
            "Transfer commission date, wallet, type, category, and marker note are controlled by the transfer"
                .to_owned(),
        );
    }
    Ok(())
}

pub(crate) fn wallet_native_balance_minor_excluding_transfer_in_tx(
    tx: &rusqlite::Transaction<'_>,
    wallet_id: i64,
    transfer_id: i64,
) -> StorageResult<i64> {
    wallet_native_balance_minor_filtered_in_tx(tx, wallet_id, Some(transfer_id))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn insert_transfer_record_in_tx(
    tx: &rusqlite::Transaction<'_>,
    record_type: &str,
    date: &str,
    wallet_id: i64,
    transfer_id: Option<i64>,
    amount_value: f64,
    amount_minor: i64,
    currency: &str,
    rate_value: f64,
    rate_text: &str,
    amount_base_minor: i64,
    category: &str,
    note: &str,
) -> StorageResult<()> {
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
        VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, NULL)",
        (
            record_type,
            date,
            wallet_id,
            transfer_id,
            amount_value,
            amount_minor,
            currency,
            rate_value,
            rate_text,
            amount_base_minor as f64 / 100.0,
            amount_base_minor,
            category,
            note,
        ),
    )
    .map_err(sqlite_err)?;
    Ok(())
}
