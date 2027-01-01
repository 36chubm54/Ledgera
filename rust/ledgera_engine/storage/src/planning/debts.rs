//! Debts and loans with their payments.

use super::*;

pub fn debt_rows(db_path: &str) -> StorageResult<Vec<DebtPayload>> {
    with_cached_read_connection(db_path, |conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, contact_name, kind, total_amount_minor, remaining_amount_minor,
                        currency, interest_rate, status, created_at, closed_at
                 FROM debts
                 ORDER BY id",
            )
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(DebtPayload {
                    id: row.get(0)?,
                    contact_name: row.get(1)?,
                    kind: row.get(2)?,
                    total_amount_minor: row.get(3)?,
                    remaining_amount_minor: row.get(4)?,
                    currency: row.get(5)?,
                    interest_rate: row.get(6)?,
                    status: row.get(7)?,
                    created_at: row.get(8)?,
                    closed_at: row.get(9)?,
                })
            })
            .map_err(sqlite_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
    })
}

/// Debts whose payments add up to more than the debt (by id, the excess in
/// minor units). The app never records such a payment itself, but two
/// devices can each pay the rest of a debt while apart; sync then keeps both
/// payments and the debt shows as closed, so the Debts tab marks it.
pub fn debt_overpaid_minor(db_path: &str) -> StorageResult<std::collections::HashMap<i64, i64>> {
    with_cached_read_connection(db_path, |conn| {
        let mut stmt = conn
            .prepare(
                "SELECT d.id, SUM(p.principal_paid_minor) - d.total_amount_minor
                 FROM debts d JOIN debt_payments p ON p.debt_id = d.id
                 WHERE p.operation_type NOT IN ('debt_take', 'loan_give')
                 GROUP BY d.id
                 HAVING SUM(p.principal_paid_minor) > d.total_amount_minor",
            )
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(sqlite_err)?;
        rows.collect::<Result<_, _>>().map_err(sqlite_err)
    })
}

pub fn debt_payment_rows(
    db_path: &str,
    debt_id: Option<i64>,
) -> StorageResult<Vec<DebtPaymentPayload>> {
    with_cached_read_connection(db_path, |conn| {
        let sql = if debt_id.is_some() {
            "SELECT id, debt_id, record_id, operation_type, principal_paid_minor,
                    is_write_off, payment_date
             FROM debt_payments
             WHERE debt_id = ?
             ORDER BY id"
        } else {
            "SELECT id, debt_id, record_id, operation_type, principal_paid_minor,
                    is_write_off, payment_date
             FROM debt_payments
             ORDER BY id"
        };
        let mut stmt = conn.prepare(sql).map_err(sqlite_err)?;
        let rows = if let Some(id) = debt_id {
            stmt.query_map([id], |row| {
                Ok(DebtPaymentPayload {
                    id: row.get(0)?,
                    debt_id: row.get(1)?,
                    record_id: row.get(2)?,
                    operation_type: row.get(3)?,
                    principal_paid_minor: row.get(4)?,
                    is_write_off: row.get(5)?,
                    payment_date: row.get(6)?,
                })
            })
            .map_err(sqlite_err)?
            .collect::<Result<Vec<_>, _>>()
        } else {
            stmt.query_map([], |row| {
                Ok(DebtPaymentPayload {
                    id: row.get(0)?,
                    debt_id: row.get(1)?,
                    record_id: row.get(2)?,
                    operation_type: row.get(3)?,
                    principal_paid_minor: row.get(4)?,
                    is_write_off: row.get(5)?,
                    payment_date: row.get(6)?,
                })
            })
            .map_err(sqlite_err)?
            .collect::<Result<Vec<_>, _>>()
        };
        rows.map_err(sqlite_err)
    })
}

pub fn debt_create_obligation(
    db_path: &str,
    debt: &DebtPayload,
    open_record: &DebtRecordPayload,
) -> StorageResult<DebtPayload> {
    let committed = write_unit::write(db_path, |tx| {
        let debt_id = insert_debt_row(tx, debt, false)?;
        insert_debt_record_row(tx, open_record, debt_id)?;
        tx.renumber_on_commit(IdSequence::Debts);
        tx.renumber_on_commit(IdSequence::Records);
        Ok(debt_id)
    })?;
    let normalized_debt_id = committed.ids.resolve(IdSequence::Debts, committed.value);
    let conn = open_sqlite_connection(db_path)?;
    debt_from_conn(&conn, normalized_debt_id)
}

pub fn debt_create(db_path: &str, payload: &DebtCreatePayload) -> StorageResult<DebtPayload> {
    let kind = payload.kind.trim().to_lowercase();
    if kind != "debt" && kind != "loan" {
        return Err("Debt kind must be debt or loan".to_owned());
    }
    let contact_name = payload.contact_name.trim();
    if contact_name.is_empty() {
        return Err("Contact name is required".to_owned());
    }
    if payload.wallet_id <= 0 {
        return Err("Wallet is required".to_owned());
    }
    let created_at = payload.created_at.trim();
    validate_debt_date(created_at)?;
    let amount_minor = to_minor_units(&payload.amount)?;
    if amount_minor <= 0 {
        return Err("Amount must be positive".to_owned());
    }

    let committed = write_unit::write(db_path, |tx| {
        let base_currency = base_currency_code_for_debt_in_tx(tx)?;
        let currency = normalize_currency_code(&payload.currency, &base_currency);
        ensure_active_debt_wallet_in_tx(tx, payload.wallet_id)?;

        let base = debt_amount_base_in_tx(tx, amount_minor, &currency, created_at)?;
        let debt = DebtPayload {
            id: 0,
            contact_name: contact_name.to_owned(),
            kind: kind.clone(),
            total_amount_minor: amount_minor,
            remaining_amount_minor: amount_minor,
            currency: currency.clone(),
            interest_rate: 0.0,
            status: "open".to_owned(),
            created_at: created_at.to_owned(),
            closed_at: None,
        };
        let debt_id = insert_debt_row(tx, &debt, false)?;
        let note = payload.note.trim();
        let record = DebtRecordPayload {
            record_type: if kind == "debt" {
                "income".to_owned()
            } else {
                "expense".to_owned()
            },
            date: created_at.to_owned(),
            wallet_id: payload.wallet_id,
            amount_original: minor_to_money_value(amount_minor),
            amount_original_minor: amount_minor,
            currency,
            rate_at_operation: base.rate,
            rate_at_operation_text: base.rate_text,
            amount_base: minor_to_money_value(base.amount_minor),
            amount_base_minor: base.amount_minor,
            category: if kind == "debt" {
                "Debt".to_owned()
            } else {
                "Loan".to_owned()
            },
            note: if note.is_empty() {
                contact_name.to_owned()
            } else {
                note.to_owned()
            },
            period: None,
        };
        let record_id = insert_debt_record_row(tx, &record, debt_id)?;
        ensure_funded(tx, &WalletMoney::none(), &WalletMoney::of_record(tx, record_id)?)?;
        tx.renumber_on_commit(IdSequence::Debts);
        tx.renumber_on_commit(IdSequence::Records);
        Ok(debt_id)
    })?;
    let normalized_debt_id = committed.ids.resolve(IdSequence::Debts, committed.value);
    let conn = open_sqlite_connection(db_path)?;
    debt_from_conn(&conn, normalized_debt_id)
}

/// Edits a debt/loan card: contact name, opening date and total amount.
///
/// The opening operation record (the income/expense that created the
/// obligation) follows the card in the same transaction: its date, amount and,
/// when it still carries the old contact name, its note. The remaining balance
/// moves by the total's delta, so payments already made stay intact. A closed
/// card keeps its amount; an open one must keep a positive remaining balance.
pub fn debt_update(db_path: &str, payload: &DebtUpdatePayload) -> StorageResult<DebtPayload> {
    let contact_name = payload.contact_name.trim();
    if contact_name.is_empty() {
        return Err("Contact name is required".to_owned());
    }
    let created_at = payload.created_at.trim();
    validate_debt_date(created_at)?;
    let new_total_minor = to_minor_units(&payload.amount)?;
    if new_total_minor <= 0 {
        return Err("Amount must be positive".to_owned());
    }

    let committed = write_unit::write(db_path, |tx| {
        let debt = debt_from_conn(tx, payload.debt_id)?;
        let delta_minor = new_total_minor - debt.total_amount_minor;
        if delta_minor != 0 && debt.status == "closed" {
            return Err("Cannot change the amount of a closed debt".to_owned());
        }
        let new_remaining_minor = debt.remaining_amount_minor + delta_minor;
        if debt.status != "closed" && new_remaining_minor <= 0 {
            return Err("Amount must be greater than the amount already paid".to_owned());
        }
        let first_payment_date = tx
            .query_row(
                "SELECT MIN(payment_date) FROM debt_payments WHERE debt_id = ?1",
                [debt.id],
                |row| row.get::<_, Option<String>>(0),
            )
            .map_err(sqlite_err)?;
        if first_payment_date
            .as_deref()
            .is_some_and(|first| created_at > first)
        {
            return Err("Date cannot be later than the first payment".to_owned());
        }

        let opening_type = if debt.kind == "loan" { "expense" } else { "income" };
        let opening = tx
            .query_row(
                "SELECT id, currency, amount_original_minor, amount_base_minor, note,
                        rate_at_operation
                 FROM records
                 WHERE related_debt_id = ?1
                   AND transfer_id IS NULL
                   AND type = ?2
                   AND id NOT IN (
                       SELECT record_id FROM debt_payments WHERE record_id IS NOT NULL
                   )
                 ORDER BY id
                 LIMIT 1",
                params![debt.id, opening_type],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<i64>>(2)?,
                        row.get::<_, Option<i64>>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, f64>(5)?,
                    ))
                },
            )
            .optional()
            .map_err(sqlite_err)?;

        if let Some((
            record_id,
            record_currency,
            original_minor,
            base_minor,
            note,
            rate,
        )) = opening
        {
            let money_before = WalletMoney::of_record(tx, record_id)?;
            let old_base_minor = base_minor.unwrap_or(debt.total_amount_minor);
            let same_currency = record_currency.eq_ignore_ascii_case(&debt.currency);
            // The record keeps the rate it was made at, so its base amount follows the new
            // total and does not move when only the name or the date changes.
            let new_base_minor = if !same_currency {
                new_total_minor
            } else if delta_minor == 0 {
                old_base_minor
            } else {
                CurrentAmount::at_rate(new_total_minor, rate).minor()
            };
            if new_base_minor <= 0 {
                return Err("Base amount must be positive".to_owned());
            }
            let new_original_minor = if same_currency || old_base_minor == 0 {
                new_total_minor
            } else {
                let old_original = i128::from(original_minor.unwrap_or(old_base_minor));
                let scaled = (old_original * i128::from(new_total_minor)
                    + i128::from(old_base_minor) / 2)
                    / i128::from(old_base_minor);
                i64::try_from(scaled).map_err(|_| "Amount is too large".to_owned())?
            };
            let new_note = if note.trim() == debt.contact_name.trim() {
                contact_name.to_owned()
            } else {
                note
            };
            tx.execute(
                "UPDATE records
                 SET date = ?1,
                     amount_original = ?2, amount_original_minor = ?3,
                     amount_base = ?4, amount_base_minor = ?5,
                     note = ?6
                 WHERE id = ?7",
                params![
                    created_at,
                    minor_to_money_value(new_original_minor),
                    new_original_minor,
                    minor_to_money_value(new_base_minor),
                    new_base_minor,
                    new_note,
                    record_id
                ],
            )
            .map_err(sqlite_err)?;
            // Lowering a debt or raising a loan takes money out of the wallet.
            ensure_funded(tx, &money_before, &WalletMoney::of_record(tx, record_id)?)?;
        }

        tx.execute(
            "UPDATE debts
             SET contact_name = ?1, created_at = ?2,
                 total_amount_minor = ?3, remaining_amount_minor = ?4
             WHERE id = ?5",
            params![
                contact_name,
                created_at,
                new_total_minor,
                if debt.status == "closed" {
                    debt.remaining_amount_minor
                } else {
                    new_remaining_minor
                },
                debt.id
            ],
        )
        .map_err(sqlite_err)?;
        if created_at != debt.created_at {
            tx.renumber_on_commit(IdSequence::Debts);
            tx.renumber_on_commit(IdSequence::Records);
        }
        Ok(debt.id)
    })?;
    let normalized_debt_id = committed.ids.resolve(IdSequence::Debts, committed.value);
    let conn = open_sqlite_connection(db_path)?;
    debt_from_conn(&conn, normalized_debt_id)
}

pub fn debt_register_payment_validated(
    db_path: &str,
    payload: &DebtPaymentRequestPayload,
) -> StorageResult<DebtPaymentPayload> {
    let amount_minor = to_minor_units(&payload.amount)?;
    let payment_id = write_unit::write(db_path, |tx| {
        let payment_date = payload.payment_date.trim();
        validate_debt_date(payment_date)?;
        let wallet_id = payload
            .wallet_id
            .filter(|wallet_id| *wallet_id > 0)
            .ok_or_else(|| "Wallet is required".to_owned())?;

        let debt = debt_from_conn(tx, payload.debt_id)?;
        if debt.status == "closed" || debt.remaining_amount_minor <= 0 {
            return Err("Debt is already closed".to_owned());
        }
        let payment_amount_minor =
            debt_validate_payment_amount(debt.remaining_amount_minor, amount_minor)?;
        ensure_active_debt_wallet_in_tx(tx, wallet_id)?;

        let base = debt_amount_base_in_tx(tx, payment_amount_minor, &debt.currency, payment_date)?;
        let payment = DebtPaymentPayload {
            id: 0,
            debt_id: debt.id,
            record_id: None,
            operation_type: if debt.kind == "loan" {
                "loan_collect".to_owned()
            } else {
                "debt_repay".to_owned()
            },
            principal_paid_minor: payment_amount_minor,
            is_write_off: false,
            payment_date: payment_date.to_owned(),
        };
        let record = DebtRecordPayload {
            record_type: if debt.kind == "loan" {
                "income".to_owned()
            } else {
                "expense".to_owned()
            },
            date: payment_date.to_owned(),
            wallet_id,
            amount_original: minor_to_money_value(payment_amount_minor),
            amount_original_minor: payment_amount_minor,
            currency: debt.currency.clone(),
            rate_at_operation: base.rate,
            rate_at_operation_text: base.rate_text,
            amount_base: minor_to_money_value(base.amount_minor),
            amount_base_minor: base.amount_minor,
            category: if debt.kind == "loan" {
                "Loan payment".to_owned()
            } else {
                "Debt payment".to_owned()
            },
            note: if payload.note.trim().is_empty() {
                debt.contact_name
            } else {
                payload.note.trim().to_owned()
            },
            period: None,
        };
        let payment_id = debt_register_payment_in_tx(tx, debt.id, &payment, Some(&record))?;
        ensure_funded(tx, &WalletMoney::none(), &payment_money_in_tx(tx, payment_id)?)?;
        tx.renumber_on_commit(IdSequence::Records);
        Ok(payment_id)
    })?.value;
    let conn = open_sqlite_connection(db_path)?;
    debt_payment_from_conn(&conn, payment_id)
}

pub fn debt_register_write_off_validated(
    db_path: &str,
    payload: &DebtPaymentRequestPayload,
) -> StorageResult<DebtPaymentPayload> {
    let amount_minor = to_minor_units(&payload.amount)?;
    let payment_id = write_unit::write(db_path, |tx| {
        let payment_date = payload.payment_date.trim();
        validate_debt_date(payment_date)?;
        let debt = debt_from_conn(tx, payload.debt_id)?;
        if debt.status == "closed" || debt.remaining_amount_minor <= 0 {
            return Err("Debt is already closed".to_owned());
        }
        let payment_amount_minor =
            debt_validate_payment_amount(debt.remaining_amount_minor, amount_minor)?;
        let payment = DebtPaymentPayload {
            id: 0,
            debt_id: debt.id,
            record_id: None,
            operation_type: "debt_forgive".to_owned(),
            principal_paid_minor: payment_amount_minor,
            is_write_off: true,
            payment_date: payment_date.to_owned(),
        };
        let payment_id = debt_register_payment_in_tx(tx, debt.id, &payment, None)?;
        Ok(payment_id)
    })?.value;
    let conn = open_sqlite_connection(db_path)?;
    debt_payment_from_conn(&conn, payment_id)
}

pub fn debt_close_validated(
    db_path: &str,
    payload: &DebtPaymentRequestPayload,
) -> StorageResult<DebtPayload> {
    let already_closed = write_unit::write(db_path, |tx| {
        let payment_date = payload.payment_date.trim();
        validate_debt_date(payment_date)?;
        let debt = debt_from_conn(tx, payload.debt_id)?;
        if debt.status == "closed" || debt.remaining_amount_minor <= 0 {
            return Ok(Some(debt));
        }
        let wallet_id = payload
            .wallet_id
            .filter(|wallet_id| *wallet_id > 0)
            .ok_or_else(|| "Wallet is required".to_owned())?;
        ensure_active_debt_wallet_in_tx(tx, wallet_id)?;
        let base =
            debt_amount_base_in_tx(tx, debt.remaining_amount_minor, &debt.currency, payment_date)?;
        let payment = DebtPaymentPayload {
            id: 0,
            debt_id: debt.id,
            record_id: None,
            operation_type: if debt.kind == "loan" {
                "loan_collect".to_owned()
            } else {
                "debt_repay".to_owned()
            },
            principal_paid_minor: debt.remaining_amount_minor,
            is_write_off: false,
            payment_date: payment_date.to_owned(),
        };
        let record = DebtRecordPayload {
            record_type: if debt.kind == "loan" {
                "income".to_owned()
            } else {
                "expense".to_owned()
            },
            date: payment_date.to_owned(),
            wallet_id,
            amount_original: minor_to_money_value(debt.remaining_amount_minor),
            amount_original_minor: debt.remaining_amount_minor,
            currency: debt.currency.clone(),
            rate_at_operation: base.rate,
            rate_at_operation_text: base.rate_text,
            amount_base: minor_to_money_value(base.amount_minor),
            amount_base_minor: base.amount_minor,
            category: if debt.kind == "loan" {
                "Loan payment".to_owned()
            } else {
                "Debt payment".to_owned()
            },
            note: if payload.note.trim().is_empty() {
                debt.contact_name
            } else {
                payload.note.trim().to_owned()
            },
            period: None,
        };
        let payment_id = debt_register_payment_in_tx(tx, debt.id, &payment, Some(&record))?;
        ensure_funded(tx, &WalletMoney::none(), &payment_money_in_tx(tx, payment_id)?)?;
        tx.renumber_on_commit(IdSequence::Records);
        Ok(None)
    })?
    .value;
    if let Some(debt) = already_closed {
        return Ok(debt);
    }
    let conn = open_sqlite_connection(db_path)?;
    debt_from_conn(&conn, payload.debt_id)
}

pub fn debt_delete(db_path: &str, debt_id: i64) -> StorageResult<()> {
    write_unit::write(db_path, |tx| {
        debt_from_conn(tx, debt_id)?;
        tx.execute(
            "UPDATE records SET related_debt_id = NULL WHERE related_debt_id = ?",
            [debt_id],
        )
        .map_err(sqlite_err)?;
        tx.execute("DELETE FROM debt_payments WHERE debt_id = ?", [debt_id])
            .map_err(sqlite_err)?;
        tx.execute("DELETE FROM debts WHERE id = ?", [debt_id])
            .map_err(sqlite_err)?;
        tx.renumber_on_commit(IdSequence::Debts);
        Ok(())
    })?;
    Ok(())
}

pub fn debt_register_payment(
    db_path: &str,
    debt_id: i64,
    payment: &DebtPaymentPayload,
    payment_record: Option<&DebtRecordPayload>,
) -> StorageResult<DebtPaymentPayload> {
    let payment_id = write_unit::write(db_path, |tx| {
        let payment_id = debt_register_payment_in_tx(tx, debt_id, payment, payment_record)?;
        if payment_record.is_some() {
            tx.renumber_on_commit(IdSequence::Records);
        }
        Ok(payment_id)
    })?.value;
    let conn = open_sqlite_connection(db_path)?;
    debt_payment_from_conn(&conn, payment_id)
}

fn debt_register_payment_in_tx(
    tx: &rusqlite::Transaction<'_>,
    debt_id: i64,
    payment: &DebtPaymentPayload,
    payment_record: Option<&DebtRecordPayload>,
) -> StorageResult<i64> {
    if payment.debt_id != debt_id {
        return Err("Payment debt id does not match target debt".to_owned());
    }
    let debt = debt_from_conn(tx, debt_id)?;
    if debt.status == "closed" || debt.remaining_amount_minor <= 0 {
        return Err("Debt is already closed".to_owned());
    }
    let payment_amount_minor =
        debt_validate_payment_amount(debt.remaining_amount_minor, payment.principal_paid_minor)?;
    validate_debt_date(payment.payment_date.as_str())?;
    let record_id = if let Some(record) = payment_record {
        Some(insert_debt_record_row(tx, record, debt_id)?)
    } else {
        None
    };
    let payment_id = insert_debt_payment_row(tx, payment, debt_id, record_id, false)?;
    let remaining_amount_minor = debt.remaining_amount_minor - payment_amount_minor;
    let is_closed = remaining_amount_minor == 0;
    tx.execute(
        "UPDATE debts
         SET remaining_amount_minor = ?, status = ?, closed_at = ?
         WHERE id = ?",
        params![
            remaining_amount_minor,
            if is_closed { "closed" } else { "open" },
            if is_closed {
                Some(payment.payment_date.as_str())
            } else {
                None
            },
            debt_id
        ],
    )
    .map_err(sqlite_err)?;
    Ok(payment_id)
}

pub fn debt_delete_payment(
    db_path: &str,
    payment_id: i64,
    delete_linked_record: bool,
) -> StorageResult<DebtPayload> {
    let payment = write_unit::write(db_path, |tx| {
        let payment = debt_payment_from_conn(tx, payment_id)?;
        let debt = debt_from_conn(tx, payment.debt_id)?;
        if delete_linked_record
            && let Some(record_id) = payment.record_id {
                let linked_record = tx
                    .query_row(
                        "SELECT type, transfer_id, related_debt_id
                         FROM records
                         WHERE id = ?",
                        [record_id],
                        |row| {
                            Ok((
                                row.get::<_, String>(0)?,
                                row.get::<_, Option<i64>>(1)?,
                                row.get::<_, Option<i64>>(2)?,
                            ))
                        },
                    )
                    .optional()
                    .map_err(sqlite_err)?;
                let Some((record_type, transfer_id, related_debt_id)) = linked_record else {
                    return Err(format!(
                        "Debt payment #{payment_id} linked record not found: {record_id}"
                    ));
                };
                if transfer_id.is_some()
                    || related_debt_id != Some(payment.debt_id)
                    || (record_type != "income" && record_type != "expense")
                {
                    return Err(format!(
                        "Debt payment #{payment_id} linked record {record_id} does not belong to debt {}",
                        payment.debt_id
                    ));
                }
                tx.execute("DELETE FROM record_tags WHERE record_id = ?", [record_id])
                    .map_err(sqlite_err)?;
                let deleted = tx
                    .execute(
                        "DELETE FROM records
                         WHERE id = ?
                           AND related_debt_id = ?
                           AND transfer_id IS NULL
                           AND type IN ('income', 'expense')",
                        (record_id, payment.debt_id),
                    )
                    .map_err(sqlite_err)?;
                if deleted != 1 {
                    return Err(format!(
                        "Debt payment #{payment_id} linked record delete failed: {record_id}"
                    ));
                }
                refresh_tag_metrics_in_tx(tx)?;
                crate::prune_orphan_tags_in_tx(tx)?;
                tx.renumber_now(IdSequence::Records)?;
            }
        tx.execute("DELETE FROM debt_payments WHERE id = ?", [payment_id])
            .map_err(sqlite_err)?;
        let restored_remaining = crate::operations::remaining_without_payment_in_tx(
            tx,
            debt.id,
            debt.total_amount_minor,
            debt.remaining_amount_minor + payment.principal_paid_minor,
        )?;
        tx.execute(
            "UPDATE debts
             SET remaining_amount_minor = ?, status = ?, closed_at = ?
             WHERE id = ?",
            params![
                restored_remaining,
                if restored_remaining > 0 {
                    "open"
                } else {
                    debt.status.as_str()
                },
                if restored_remaining > 0 {
                    None::<&str>
                } else {
                    debt.closed_at.as_deref()
                },
                payment.debt_id
            ],
        )
        .map_err(sqlite_err)?;
        Ok(payment)
    })?.value;
    let conn = open_sqlite_connection(db_path)?;
    debt_from_conn(&conn, payment.debt_id)
}

/// Local id renumbering is technical: peers address rows by uuid, so the
/// rewrite runs with sync change capture paused.
pub(crate) fn normalize_debt_ids_in_tx(
    tx: &rusqlite::Transaction<'_>,
) -> StorageResult<std::collections::HashMap<i64, i64>> {
    let pause = crate::sync_metadata::pause_capture_in_tx(tx)?;
    let result = normalize_debt_ids_in_tx_unpaused(tx);
    crate::sync_metadata::resume_capture_in_tx(tx, pause)?;
    result
}

fn normalize_debt_ids_in_tx_unpaused(
    tx: &rusqlite::Transaction<'_>,
) -> StorageResult<std::collections::HashMap<i64, i64>> {
    let mut stmt = tx
        .prepare("SELECT id FROM debts ORDER BY created_at, id")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, i64>(0))
        .map_err(sqlite_err)?;
    let ordered_ids = rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)?;
    let debt_id_map: std::collections::HashMap<i64, i64> = ordered_ids
        .iter()
        .enumerate()
        .map(|(index, old_id)| (*old_id, i64::try_from(index + 1).unwrap_or(i64::MAX)))
        .collect();
    if debt_id_map.iter().all(|(old_id, new_id)| old_id == new_id) {
        return Ok(debt_id_map);
    }

    {
        let mut update_debt = tx
            .prepare_cached("UPDATE debts SET id = ?1 WHERE id = ?2")
            .map_err(sqlite_err)?;
        let mut update_records = tx
            .prepare_cached("UPDATE records SET related_debt_id = ?1 WHERE related_debt_id = ?2")
            .map_err(sqlite_err)?;
        let mut update_payments = tx
            .prepare_cached("UPDATE debt_payments SET debt_id = ?1 WHERE debt_id = ?2")
            .map_err(sqlite_err)?;
        for (from, to) in two_phase_remap_steps(&debt_id_map) {
            update_debt.execute((to, from)).map_err(sqlite_err)?;
            update_records.execute((to, from)).map_err(sqlite_err)?;
            update_payments.execute((to, from)).map_err(sqlite_err)?;
        }
    }

    reset_debt_sqlite_sequence_to_max_id_in_tx(tx, "debts")?;
    Ok(debt_id_map)
}

fn reset_debt_sqlite_sequence_to_max_id_in_tx(
    tx: &rusqlite::Transaction<'_>,
    table: &str,
) -> StorageResult<()> {
    let has_sequence = tx
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'sqlite_sequence'",
            [],
            |_row| Ok(()),
        )
        .optional()
        .map_err(sqlite_err)?
        .is_some();
    if !has_sequence {
        return Ok(());
    }
    let max_id_sql = format!("SELECT COALESCE(MAX(id), 0) FROM {table}");
    let max_id = tx
        .query_row(&max_id_sql, [], |row| row.get::<_, i64>(0))
        .map_err(sqlite_err)?;
    tx.execute("DELETE FROM sqlite_sequence WHERE name = ?", [table])
        .map_err(sqlite_err)?;
    if max_id > 0 {
        tx.execute(
            "INSERT INTO sqlite_sequence(name, seq) VALUES(?, ?)",
            (table, max_id),
        )
        .map_err(sqlite_err)?;
    }
    Ok(())
}

fn refresh_tag_metrics_in_tx(tx: &rusqlite::Transaction<'_>) -> StorageResult<()> {
    tx.execute(
        "UPDATE tags
         SET usage_count = (
             SELECT COUNT(*) FROM record_tags WHERE record_tags.tag_id = tags.id
         ),
         last_used_at = COALESCE((
             SELECT MAX(records.date)
             FROM record_tags
             JOIN records ON records.id = record_tags.record_id
             WHERE record_tags.tag_id = tags.id
         ), '')",
        [],
    )
    .map_err(sqlite_err)?;
    Ok(())
}

pub fn debt_replace_rows(
    db_path: &str,
    debts: &[DebtPayload],
    payments: &[DebtPaymentPayload],
) -> StorageResult<()> {
    write_unit::write(db_path, |tx| {
        tx.replaces_tables();
        tx.execute("DELETE FROM debt_payments", [])
            .map_err(sqlite_err)?;
        tx.execute("DELETE FROM debts", []).map_err(sqlite_err)?;
        tx.execute(
            "DELETE FROM sqlite_sequence WHERE name IN ('debts', 'debt_payments')",
            [],
        )
        .map_err(sqlite_err)?;

        let mut sorted_debts = debts.to_vec();
        sorted_debts.sort_by_key(|debt| debt.id);
        for debt in &sorted_debts {
            insert_debt_row(tx, debt, true)?;
        }

        let mut sorted_payments = payments.to_vec();
        sorted_payments.sort_by_key(|payment| payment.id);
        for payment in &sorted_payments {
            if !sorted_debts.iter().any(|debt| debt.id == payment.debt_id) {
                return Err(format!(
                    "Debt payment #{} references missing debt {}",
                    payment.id, payment.debt_id
                ));
            }
            if let Some(record_id) = payment.record_id {
                let exists = tx
                    .query_row(
                        "SELECT 1 FROM records WHERE id = ?",
                        [record_id],
                        |_| Ok(()),
                    )
                    .optional()
                    .map_err(sqlite_err)?
                    .is_some();
                if !exists {
                    return Err(format!(
                        "Debt payment #{} references missing record {}",
                        payment.id, record_id
                    ));
                }
            }
            insert_debt_payment_row(tx, payment, payment.debt_id, payment.record_id, true)?;
        }

        if let Some(max_id) = debts.iter().map(|debt| debt.id).max() {
            tx.execute(
                "INSERT INTO sqlite_sequence(name, seq) VALUES('debts', ?)",
                [max_id],
            )
            .map_err(sqlite_err)?;
        }
        if let Some(max_id) = payments.iter().map(|payment| payment.id).max() {
            tx.execute(
                "INSERT INTO sqlite_sequence(name, seq) VALUES('debt_payments', ?)",
                [max_id],
            )
            .map_err(sqlite_err)?;
        }
        Ok(())
    })?;
    Ok(())
}

pub fn debt_payment_total_minor(db_path: &str, debt_id: i64) -> StorageResult<i64> {
    with_cached_read_connection(db_path, |conn| {
        conn.query_row(
            "SELECT COALESCE(SUM(principal_paid_minor), 0)
             FROM debt_payments
             WHERE debt_id = ?",
            [debt_id],
            |row| row.get::<_, i64>(0),
        )
        .map_err(sqlite_err)
    })
}

pub fn debt_recalculate_payload(
    db_path: &str,
    debt_id: i64,
) -> StorageResult<DebtRecalculatePayload> {
    with_cached_read_connection(db_path, |conn| {
        let total_amount_minor = conn
            .query_row(
                "SELECT total_amount_minor FROM debts WHERE id = ?",
                [debt_id],
                |row| row.get::<_, i64>(0),
            )
            .map_err(sqlite_err)?;
        let (paid_minor, latest_payment_date) = conn
            .query_row(
                "SELECT COALESCE(SUM(principal_paid_minor), 0), MAX(payment_date)
                 FROM debt_payments
                 WHERE debt_id = ?",
                [debt_id],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Option<String>>(1)?)),
            )
            .map_err(sqlite_err)?;
        let remaining_amount_minor = (total_amount_minor - paid_minor).max(0);
        let is_closed = remaining_amount_minor == 0;
        Ok(DebtRecalculatePayload {
            remaining_amount_minor,
            status: if is_closed { "closed" } else { "open" }.to_owned(),
            closed_at: if is_closed { latest_payment_date } else { None },
        })
    })
}

pub fn debt_validate_payment_amount(
    remaining_amount_minor: i64,
    payment_amount_minor: i64,
) -> StorageResult<i64> {
    if payment_amount_minor <= 0 {
        return Err("Payment amount must be positive".to_owned());
    }
    if payment_amount_minor > remaining_amount_minor {
        return Err("Payment amount exceeds remaining debt".to_owned());
    }
    Ok(payment_amount_minor)
}
