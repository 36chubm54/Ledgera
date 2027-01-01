//! Income of a month laid out over the items of its distribution.

use super::*;

pub fn distribution_net_income_for_period(
    db_path: &str,
    start_date: &str,
    end_date: &str,
) -> StorageResult<(f64, i64)> {
    with_cached_read_connection(db_path, |conn| {
        let expr = signed_minor_amount_expr("amount_base", "type");
        let net_minor = conn
            .query_row(
                &format!(
                    "SELECT COALESCE(SUM({expr}), 0)
                     FROM records
                     WHERE transfer_id IS NULL
                       AND date >= ?
                       AND date <= ?"
                ),
                (start_date, end_date),
                |row| row.get::<_, i64>(0),
            )
            .map_err(sqlite_err)?;
        let rounded_net_minor = round_money_minor_to_whole(net_minor);
        Ok((minor_to_money_value(rounded_net_minor), rounded_net_minor))
    })
}

pub fn distribution_available_months(db_path: &str) -> StorageResult<Vec<String>> {
    with_cached_read_connection(db_path, |conn| {
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT substr(date, 1, 7) AS month
                 FROM records
                 WHERE transfer_id IS NULL
                 ORDER BY month ASC",
            )
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(sqlite_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
    })
}

pub fn distribution_history_months(
    db_path: &str,
    start_month: &str,
    end_month: &str,
) -> StorageResult<Vec<String>> {
    with_cached_read_connection(db_path, |conn| {
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT substr(date, 1, 7) AS month
                 FROM records
                 WHERE transfer_id IS NULL
                   AND substr(date, 1, 7) >= ?
                   AND substr(date, 1, 7) <= ?
                 ORDER BY month ASC",
            )
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map((start_month, end_month), |row| row.get::<_, String>(0))
            .map_err(sqlite_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
    })
}

pub fn distribution_freeze_closed_months(
    db_path: &str,
    cutoff_month: &str,
) -> StorageResult<Vec<String>> {
    let months = distribution_available_months(db_path)?;
    let mut frozen = Vec::new();
    for month in months.into_iter().filter(|value| value.as_str() < cutoff_month) {
        if distribution_is_month_fixed(db_path, &month)? {
            continue;
        }
        let parts: Vec<_> = month.split('-').collect();
        if parts.len() != 2 {
            return Err(format!("Invalid distribution month: {month}"));
        }
        let year = parts[0].parse::<i32>().map_err(|_| format!("Invalid distribution month: {month}"))?;
        let month_number = parts[1].parse::<u32>().map_err(|_| format!("Invalid distribution month: {month}"))?;
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        if !(1..=12).contains(&month_number) {
            return Err(format!("Invalid distribution month: {month}"));
        }
        let start = format!("{year:04}-{month_number:02}-01");
        let end = format!("{year:04}-{month_number:02}-{:02}", days[(month_number - 1) as usize]);
        let distribution = distribution_monthly_payload(db_path, &month, &start, &end)?;
        let mut column_order = vec!["month".to_owned(), "fixed".to_owned(), "net_income".to_owned()];
        let mut headings = vec![("month".to_owned(), "Month".to_owned()), ("fixed".to_owned(), "Fixed".to_owned()), ("net_income".to_owned(), "Net income".to_owned())];
        let mut values = vec![("month".to_owned(), month.clone()), ("fixed".to_owned(), "Yes".to_owned()), ("net_income".to_owned(), format!("{:.2}", distribution.net_income_base))];
        for item in distribution.items {
            let key = format!("item_{}", item.id);
            column_order.push(key.clone());
            headings.push((key.clone(), item.name));
            values.push((key, format!("{:.2}", item.amount_base)));
            for subitem in item.subitems {
                let key = format!("sub_{}", subitem.id);
                column_order.push(key.clone());
                headings.push((key.clone(), subitem.name));
                values.push((key, format!("{:.2}", subitem.amount_base)));
            }
        }
        distribution_write_frozen_row(db_path, &FrozenDistributionPayload { month: month.clone(), column_order, headings_by_column: headings, values_by_column: values, is_negative: distribution.is_negative, auto_fixed: true })?;
        frozen.push(month);
    }
    Ok(frozen)
}

pub fn distribution_validate_structure(
    db_path: &str,
) -> StorageResult<Vec<DistributionValidationRow>> {
    with_cached_read_connection(db_path, |conn| {
        let mut errors = Vec::new();
        let total_pct_minor = conn
            .query_row(
                "SELECT COALESCE(SUM(pct_minor), 0)
                 FROM distribution_items
                 WHERE is_active = 1",
                [],
                |row| row.get::<_, i64>(0),
            )
            .map_err(sqlite_err)?;
        if total_pct_minor != FULL_PCT_MINOR {
            errors.push(DistributionValidationRow {
                level: "error".to_owned(),
                message: format!(
                    "Sum of top-level item percentages is {:.2}% (must be 100.00%)",
                    minor_to_money_value(total_pct_minor)
                ),
            });
        }

        let mut stmt = conn
            .prepare(
                "SELECT id, name
                 FROM distribution_items
                 WHERE is_active = 1
                 ORDER BY sort_order ASC, name COLLATE NOCASE ASC, id ASC",
            )
            .map_err(sqlite_err)?;
        let items = stmt
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(sqlite_err)?;
        for item in items {
            let (item_id, item_name) = item.map_err(sqlite_err)?;
            let (sub_total_minor, sub_count) = conn
                .query_row(
                    "SELECT COALESCE(SUM(pct_minor), 0), COUNT(*)
                     FROM distribution_subitems
                     WHERE item_id = ? AND is_active = 1",
                    [item_id],
                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
                )
                .map_err(sqlite_err)?;
            if sub_count > 0 && sub_total_minor != FULL_PCT_MINOR {
                errors.push(DistributionValidationRow {
                    level: "error".to_owned(),
                    message: format!(
                        "Sum of subitem percentages for '{}' is {:.2}% (must be 100.00%)",
                        item_name,
                        minor_to_money_value(sub_total_minor)
                    ),
                });
            }
        }
        Ok(errors)
    })
}

pub fn distribution_monthly_payload(
    db_path: &str,
    month: &str,
    start_date: &str,
    end_date: &str,
) -> StorageResult<DistributionMonthlyPayload> {
    let (net_income_base, net_income_minor) =
        distribution_net_income_for_period(db_path, start_date, end_date)?;
    with_cached_read_connection(db_path, |conn| {
        let mut item_stmt = conn
            .prepare(
                "SELECT id, name, group_name, sort_order, pct, pct_minor, is_active
                 FROM distribution_items
                 WHERE is_active = 1
                 ORDER BY sort_order ASC, name COLLATE NOCASE ASC, id ASC",
            )
            .map_err(sqlite_err)?;
        let item_rows = item_stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, f64>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, bool>(6)?,
                ))
            })
            .map_err(sqlite_err)?;
        let mut items = Vec::new();
        for item_row in item_rows {
            let (id, name, group_name, sort_order, pct, pct_minor, is_active) =
                item_row.map_err(sqlite_err)?;
            let item_minor = apply_pct(net_income_minor, pct_minor);
            let mut sub_stmt = conn
                .prepare(
                    "SELECT id, item_id, name, sort_order, pct, pct_minor, is_active
                     FROM distribution_subitems
                     WHERE item_id = ? AND is_active = 1
                     ORDER BY sort_order ASC, name COLLATE NOCASE ASC, id ASC",
                )
                .map_err(sqlite_err)?;
            let sub_rows = sub_stmt
                .query_map([id], |row| {
                    Ok(DistributionSubitemPayload {
                        id: row.get(0)?,
                        item_id: row.get(1)?,
                        name: row.get(2)?,
                        sort_order: row.get(3)?,
                        pct: row.get(4)?,
                        pct_minor: row.get(5)?,
                        is_active: row.get(6)?,
                        amount_base: 0.0,
                        amount_minor: 0,
                    })
                })
                .map_err(sqlite_err)?;
            let mut subitems = Vec::new();
            for sub_row in sub_rows {
                let mut subitem = sub_row.map_err(sqlite_err)?;
                subitem.amount_minor = apply_pct(item_minor, subitem.pct_minor);
                subitem.amount_base = minor_to_money_value(subitem.amount_minor);
                subitems.push(subitem);
            }
            if subitems.iter().map(|subitem| subitem.pct_minor).sum::<i64>() == FULL_PCT_MINOR
                && !subitems.is_empty()
            {
                let allocated: i64 = subitems.iter().map(|subitem| subitem.amount_minor).sum();
                if let Some(last) = subitems.last_mut() {
                    last.amount_minor += item_minor - allocated;
                    last.amount_base = minor_to_money_value(last.amount_minor);
                }
            }
            items.push(DistributionItemPayload {
                id,
                name,
                group_name,
                sort_order,
                pct,
                pct_minor,
                is_active,
                amount_base: minor_to_money_value(item_minor),
                amount_minor: item_minor,
                subitems,
            });
        }
        if items.iter().map(|item| item.pct_minor).sum::<i64>() == FULL_PCT_MINOR
            && !items.is_empty()
        {
            let allocated: i64 = items.iter().map(|item| item.amount_minor).sum();
            if let Some(last) = items.last_mut() {
                last.amount_minor += net_income_minor - allocated;
                last.amount_base = minor_to_money_value(last.amount_minor);
                if last.subitems.iter().map(|subitem| subitem.pct_minor).sum::<i64>()
                    == FULL_PCT_MINOR
                    && !last.subitems.is_empty()
                {
                    for subitem in &mut last.subitems {
                        subitem.amount_minor = apply_pct(last.amount_minor, subitem.pct_minor);
                        subitem.amount_base = minor_to_money_value(subitem.amount_minor);
                    }
                    let sub_allocated: i64 = last
                        .subitems
                        .iter()
                        .map(|subitem| subitem.amount_minor)
                        .sum();
                    if let Some(last_subitem) = last.subitems.last_mut() {
                        last_subitem.amount_minor += last.amount_minor - sub_allocated;
                        last_subitem.amount_base = minor_to_money_value(last_subitem.amount_minor);
                    }
                }
            }
        }
        Ok(DistributionMonthlyPayload {
            month: month.to_owned(),
            net_income_base,
            net_income_minor,
            is_negative: net_income_minor < 0,
            items,
        })
    })
}

pub fn distribution_item_rows(
    db_path: &str,
    active_only: bool,
) -> StorageResult<Vec<DistributionItemPayload>> {
    with_cached_read_connection(db_path, |conn| {
        let where_clause = if active_only {
            "WHERE is_active = 1"
        } else {
            ""
        };
        let subitem_active_clause = if active_only { "AND is_active = 1" } else { "" };
        let mut stmt = conn
            .prepare(&format!(
                "SELECT id, name, group_name, sort_order, pct, pct_minor, is_active
                 FROM distribution_items
                 {where_clause}
                 ORDER BY sort_order ASC, name COLLATE NOCASE ASC, id ASC"
            ))
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(DistributionItemPayload {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    group_name: row.get(2)?,
                    sort_order: row.get(3)?,
                    pct: row.get(4)?,
                    pct_minor: row.get(5)?,
                    is_active: row.get(6)?,
                    amount_base: 0.0,
                    amount_minor: 0,
                    subitems: Vec::new(),
                })
            })
            .map_err(sqlite_err)?;
        let mut items = rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)?;
        for item in &mut items {
            let mut sub_stmt = conn
                .prepare(&format!(
                    "SELECT id, item_id, name, sort_order, pct, pct_minor, is_active
                     FROM distribution_subitems
                     WHERE item_id = ? {subitem_active_clause}
                     ORDER BY sort_order ASC, name COLLATE NOCASE ASC, id ASC"
                ))
                .map_err(sqlite_err)?;
            let sub_rows = sub_stmt
                .query_map([item.id], |row| {
                    Ok(DistributionSubitemPayload {
                        id: row.get(0)?,
                        item_id: row.get(1)?,
                        name: row.get(2)?,
                        sort_order: row.get(3)?,
                        pct: row.get(4)?,
                        pct_minor: row.get(5)?,
                        is_active: row.get(6)?,
                        amount_base: 0.0,
                        amount_minor: 0,
                    })
                })
                .map_err(sqlite_err)?;
            item.subitems = sub_rows
                .collect::<Result<Vec<_>, _>>()
                .map_err(sqlite_err)?;
        }
        Ok(items)
    })
}

pub fn distribution_subitem_rows(
    db_path: &str,
    item_id: i64,
    active_only: bool,
) -> StorageResult<Vec<DistributionSubitemPayload>> {
    with_cached_read_connection(db_path, |conn| {
        if !distribution_item_exists(conn, item_id)? {
            return Err(format!("Distribution item not found: {item_id}"));
        }
        let active_clause = if active_only { "AND is_active = 1" } else { "" };
        let mut stmt = conn
            .prepare(&format!(
                "SELECT id, item_id, name, sort_order, pct, pct_minor, is_active
                 FROM distribution_subitems
                 WHERE item_id = ? {active_clause}
                 ORDER BY sort_order ASC, name COLLATE NOCASE ASC, id ASC"
            ))
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map([item_id], |row| {
                Ok(DistributionSubitemPayload {
                    id: row.get(0)?,
                    item_id: row.get(1)?,
                    name: row.get(2)?,
                    sort_order: row.get(3)?,
                    pct: row.get(4)?,
                    pct_minor: row.get(5)?,
                    is_active: row.get(6)?,
                    amount_base: 0.0,
                    amount_minor: 0,
                })
            })
            .map_err(sqlite_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
    })
}

pub fn distribution_create_item(
    db_path: &str,
    name: &str,
    group_name: &str,
    sort_order: i64,
    pct: f64,
    pct_minor: i64,
) -> StorageResult<DistributionItemPayload> {
    validate_distribution_pct(pct, pct_minor)?;
    let item_id = write_unit::write(db_path, |tx| {
        tx.execute(
            "INSERT INTO distribution_items (name, group_name, sort_order, pct, pct_minor)
             VALUES (?, ?, ?, ?, ?)",
            params![name, group_name, sort_order, pct, pct_minor],
        )
        .map_err(|err| map_distribution_integrity_error(err, name, None))?;
        let item_id = tx.last_insert_rowid();
        Ok(item_id)
    })?.value;
    let conn = open_sqlite_connection(db_path)?;
    distribution_item_from_conn(&conn, item_id)
}

pub fn distribution_update_item_pct(
    db_path: &str,
    item_id: i64,
    pct: f64,
    pct_minor: i64,
) -> StorageResult<DistributionItemPayload> {
    validate_distribution_pct(pct, pct_minor)?;
    write_unit::write(db_path, |tx| {
        if !distribution_item_exists(tx, item_id)? {
            return Err(format!("Distribution item not found: {item_id}"));
        }
        tx.execute(
            "UPDATE distribution_items SET pct = ?, pct_minor = ? WHERE id = ?",
            params![pct, pct_minor, item_id],
        )
        .map_err(sqlite_err)?;
        Ok(())
    })?;
    let conn = open_sqlite_connection(db_path)?;
    distribution_item_from_conn(&conn, item_id)
}

pub fn distribution_update_item(
    db_path: &str,
    item_id: i64,
    name: &str,
    pct: f64,
    pct_minor: i64,
) -> StorageResult<DistributionItemPayload> {
    validate_distribution_pct(pct, pct_minor)?;
    write_unit::write(db_path, |tx| {
        if !distribution_item_exists(tx, item_id)? {
            return Err(format!("Distribution item not found: {item_id}"));
        }
        tx.execute(
            "UPDATE distribution_items SET name = ?, pct = ?, pct_minor = ? WHERE id = ?",
            params![name, pct, pct_minor, item_id],
        )
        .map_err(|err| map_distribution_integrity_error(err, name, None))?;
        Ok(())
    })?;
    let conn = open_sqlite_connection(db_path)?;
    distribution_item_from_conn(&conn, item_id)
}

pub fn distribution_update_item_name(
    db_path: &str,
    item_id: i64,
    name: &str,
) -> StorageResult<DistributionItemPayload> {
    write_unit::write(db_path, |tx| {
        if !distribution_item_exists(tx, item_id)? {
            return Err(format!("Distribution item not found: {item_id}"));
        }
        tx.execute(
            "UPDATE distribution_items SET name = ? WHERE id = ?",
            params![name, item_id],
        )
        .map_err(|err| map_distribution_integrity_error(err, name, None))?;
        Ok(())
    })?;
    let conn = open_sqlite_connection(db_path)?;
    distribution_item_from_conn(&conn, item_id)
}

pub fn distribution_update_item_order(
    db_path: &str,
    item_id: i64,
    sort_order: i64,
) -> StorageResult<()> {
    write_unit::write(db_path, |tx| {
        if !distribution_item_exists(tx, item_id)? {
            return Err(format!("Distribution item not found: {item_id}"));
        }
        tx.execute(
            "UPDATE distribution_items SET sort_order = ? WHERE id = ?",
            params![sort_order, item_id],
        )
        .map_err(sqlite_err)?;
        Ok(())
    })?;
    Ok(())
}

pub fn distribution_delete_item(db_path: &str, item_id: i64) -> StorageResult<()> {
    write_unit::write(db_path, |tx| {
        if !distribution_item_exists(tx, item_id)? {
            return Err(format!("Distribution item not found: {item_id}"));
        }
        tx.execute("DELETE FROM distribution_items WHERE id = ?", [item_id])
            .map_err(sqlite_err)?;
        Ok(())
    })?;
    Ok(())
}

pub fn distribution_create_subitem(
    db_path: &str,
    item_id: i64,
    name: &str,
    sort_order: i64,
    pct: f64,
    pct_minor: i64,
) -> StorageResult<DistributionSubitemPayload> {
    validate_distribution_pct(pct, pct_minor)?;
    let subitem_id = write_unit::write(db_path, |tx| {
        if !distribution_item_exists(tx, item_id)? {
            return Err(format!("Distribution item not found: {item_id}"));
        }
        tx.execute(
            "INSERT INTO distribution_subitems (item_id, name, sort_order, pct, pct_minor)
             VALUES (?, ?, ?, ?, ?)",
            params![item_id, name, sort_order, pct, pct_minor],
        )
        .map_err(|err| map_distribution_integrity_error(err, name, Some(item_id)))?;
        let subitem_id = tx.last_insert_rowid();
        Ok(subitem_id)
    })?.value;
    let conn = open_sqlite_connection(db_path)?;
    distribution_subitem_from_conn(&conn, subitem_id)
}

pub fn distribution_update_subitem_pct(
    db_path: &str,
    subitem_id: i64,
    pct: f64,
    pct_minor: i64,
) -> StorageResult<DistributionSubitemPayload> {
    validate_distribution_pct(pct, pct_minor)?;
    write_unit::write(db_path, |tx| {
        distribution_subitem_from_conn(tx, subitem_id)?;
        tx.execute(
            "UPDATE distribution_subitems SET pct = ?, pct_minor = ? WHERE id = ?",
            params![pct, pct_minor, subitem_id],
        )
        .map_err(sqlite_err)?;
        Ok(())
    })?;
    let conn = open_sqlite_connection(db_path)?;
    distribution_subitem_from_conn(&conn, subitem_id)
}

pub fn distribution_update_subitem(
    db_path: &str,
    subitem_id: i64,
    name: &str,
    pct: f64,
    pct_minor: i64,
) -> StorageResult<DistributionSubitemPayload> {
    validate_distribution_pct(pct, pct_minor)?;
    write_unit::write(db_path, |tx| {
        let existing = distribution_subitem_from_conn(tx, subitem_id)?;
        tx.execute(
            "UPDATE distribution_subitems SET name = ?, pct = ?, pct_minor = ? WHERE id = ?",
            params![name, pct, pct_minor, subitem_id],
        )
        .map_err(|err| map_distribution_integrity_error(err, name, Some(existing.item_id)))?;
        Ok(())
    })?;
    let conn = open_sqlite_connection(db_path)?;
    distribution_subitem_from_conn(&conn, subitem_id)
}

pub fn distribution_update_subitem_name(
    db_path: &str,
    subitem_id: i64,
    name: &str,
) -> StorageResult<DistributionSubitemPayload> {
    write_unit::write(db_path, |tx| {
        let existing = distribution_subitem_from_conn(tx, subitem_id)?;
        tx.execute(
            "UPDATE distribution_subitems SET name = ? WHERE id = ?",
            params![name, subitem_id],
        )
        .map_err(|err| map_distribution_integrity_error(err, name, Some(existing.item_id)))?;
        Ok(())
    })?;
    let conn = open_sqlite_connection(db_path)?;
    distribution_subitem_from_conn(&conn, subitem_id)
}

pub fn distribution_update_subitem_order(
    db_path: &str,
    subitem_id: i64,
    sort_order: i64,
) -> StorageResult<()> {
    write_unit::write(db_path, |tx| {
        distribution_subitem_from_conn(tx, subitem_id)?;
        tx.execute(
            "UPDATE distribution_subitems SET sort_order = ? WHERE id = ?",
            params![sort_order, subitem_id],
        )
        .map_err(sqlite_err)?;
        Ok(())
    })?;
    Ok(())
}

pub fn distribution_delete_subitem(db_path: &str, subitem_id: i64) -> StorageResult<()> {
    write_unit::write(db_path, |tx| {
        distribution_subitem_from_conn(tx, subitem_id)?;
        tx.execute(
            "DELETE FROM distribution_subitems WHERE id = ?",
            [subitem_id],
        )
        .map_err(sqlite_err)?;
        Ok(())
    })?;
    Ok(())
}

pub fn distribution_replace_structure(
    db_path: &str,
    items: &[DistributionItemPayload],
    subitems: &[DistributionSubitemPayload],
) -> StorageResult<()> {
    for item in items {
        validate_distribution_pct(item.pct, item.pct_minor)?;
    }
    for subitem in subitems {
        validate_distribution_pct(subitem.pct, subitem.pct_minor)?;
    }
    write_unit::write(db_path, |tx| {
        tx.execute("DELETE FROM distribution_subitems", [])
            .map_err(sqlite_err)?;
        tx.execute("DELETE FROM distribution_items", [])
            .map_err(sqlite_err)?;

        let mut sorted_items = items.to_vec();
        sorted_items.sort_by(|left, right| {
            left.sort_order
                .cmp(&right.sort_order)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
                .then_with(|| left.id.cmp(&right.id))
        });
        for item in &sorted_items {
            tx.execute(
                "INSERT INTO distribution_items (
                    id, name, group_name, sort_order, pct, pct_minor, is_active
                 )
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
                params![
                    item.id,
                    item.name,
                    item.group_name,
                    item.sort_order,
                    item.pct,
                    item.pct_minor,
                    item.is_active
                ],
            )
            .map_err(|err| map_distribution_integrity_error(err, &item.name, None))?;
        }

        let mut sorted_subitems = subitems.to_vec();
        sorted_subitems.sort_by(|left, right| {
            left.sort_order
                .cmp(&right.sort_order)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
                .then_with(|| left.id.cmp(&right.id))
        });
        for subitem in &sorted_subitems {
            tx.execute(
                "INSERT INTO distribution_subitems (
                    id, item_id, name, sort_order, pct, pct_minor, is_active
                 )
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
                params![
                    subitem.id,
                    subitem.item_id,
                    subitem.name,
                    subitem.sort_order,
                    subitem.pct,
                    subitem.pct_minor,
                    subitem.is_active
                ],
            )
            .map_err(|err| {
                map_distribution_integrity_error(err, &subitem.name, Some(subitem.item_id))
            })?;
        }

        tx.execute(
            "DELETE FROM sqlite_sequence WHERE name IN ('distribution_items', 'distribution_subitems')",
            [],
        )
        .map_err(sqlite_err)?;
        if let Some(max_id) = items.iter().map(|item| item.id).max() {
            tx.execute(
                "INSERT INTO sqlite_sequence(name, seq) VALUES('distribution_items', ?)",
                [max_id],
            )
            .map_err(sqlite_err)?;
        }
        if let Some(max_id) = subitems.iter().map(|subitem| subitem.id).max() {
            tx.execute(
                "INSERT INTO sqlite_sequence(name, seq) VALUES('distribution_subitems', ?)",
                [max_id],
            )
            .map_err(sqlite_err)?;
        }
        Ok(())
    })?;
    Ok(())
}

pub fn distribution_is_month_fixed(db_path: &str, month: &str) -> StorageResult<bool> {
    with_cached_read_connection(db_path, |conn| {
        conn.query_row(
            "SELECT 1 FROM distribution_snapshots WHERE month = ?",
            [month],
            |_| Ok(()),
        )
        .optional()
        .map_err(sqlite_err)
        .map(|row| row.is_some())
    })
}

pub fn distribution_is_month_auto_fixed(db_path: &str, month: &str) -> StorageResult<bool> {
    with_cached_read_connection(db_path, |conn| {
        Ok(conn
            .query_row(
                "SELECT auto_fixed FROM distribution_snapshots WHERE month = ?",
                [month],
                |row| row.get::<_, bool>(0),
            )
            .optional()
            .map_err(sqlite_err)?
            .unwrap_or(false))
    })
}

pub fn distribution_write_frozen_row(
    db_path: &str,
    row: &FrozenDistributionPayload,
) -> StorageResult<()> {
    write_unit::write(db_path, |tx| {
        tx.execute(
            "INSERT OR REPLACE INTO distribution_snapshots (month, is_negative, auto_fixed)
             VALUES (?, ?, ?)",
            params![row.month, row.is_negative, row.auto_fixed],
        )
        .map_err(sqlite_err)?;
        tx.execute(
            "DELETE FROM distribution_snapshot_values WHERE snapshot_month = ?",
            [row.month.as_str()],
        )
        .map_err(sqlite_err)?;
        for (index, column_id) in row.column_order.iter().enumerate() {
            let label = row
                .headings_by_column
                .iter()
                .find(|(key, _)| key == column_id)
                .map(|(_, value)| value.as_str())
                .unwrap_or(column_id);
            let value = row
                .values_by_column
                .iter()
                .find(|(key, _)| key == column_id)
                .map(|(_, value)| value.as_str())
                .unwrap_or("-");
            tx.execute(
                "INSERT INTO distribution_snapshot_values (
                    snapshot_month, column_key, column_label, column_order, value_text
                 )
                 VALUES (?, ?, ?, ?, ?)",
                params![row.month, column_id, label, index as i64, value],
            )
            .map_err(sqlite_err)?;
        }
        Ok(())
    })?;
    Ok(())
}

pub fn distribution_unfreeze_month(db_path: &str, month: &str) -> StorageResult<()> {
    write_unit::write(db_path, |tx| {
        let auto_fixed = tx
            .query_row(
                "SELECT auto_fixed FROM distribution_snapshots WHERE month = ?",
                [month],
                |row| row.get::<_, bool>(0),
            )
            .optional()
            .map_err(sqlite_err)?
            .unwrap_or(false);
        if auto_fixed {
            return Err(format!("Month {month} is auto-fixed and cannot be unfixed"));
        }
        tx.execute(
            "DELETE FROM distribution_snapshots WHERE month = ?",
            [month],
        )
        .map_err(sqlite_err)?;
        Ok(())
    })?;
    Ok(())
}

pub fn distribution_frozen_rows(
    db_path: &str,
    start_month: Option<&str>,
    end_month: Option<&str>,
) -> StorageResult<Vec<FrozenDistributionPayload>> {
    with_cached_read_connection(db_path, |conn| {
        let mut clauses = Vec::new();
        if start_month.is_some() {
            clauses.push("month >= ?");
        }
        if end_month.is_some() {
            clauses.push("month <= ?");
        }
        let where_clause = if clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", clauses.join(" AND "))
        };
        let mut params_vec: Vec<String> = Vec::new();
        if let Some(start) = start_month {
            params_vec.push(start.to_owned());
        }
        if let Some(end) = end_month {
            params_vec.push(end.to_owned());
        }
        let mut stmt = conn
            .prepare(&format!(
                "SELECT month, is_negative, auto_fixed
                 FROM distribution_snapshots
                 {where_clause}
                 ORDER BY month ASC"
            ))
            .map_err(sqlite_err)?;
        let snapshot_rows = stmt
            .query_map(params_from_iter(params_vec.iter()), |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, bool>(1)?,
                    row.get::<_, bool>(2)?,
                ))
            })
            .map_err(sqlite_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(sqlite_err)?;

        let mut rows = Vec::new();
        for (month, is_negative, auto_fixed) in snapshot_rows {
            let mut values_stmt = conn
                .prepare(
                    "SELECT column_key, column_label, value_text
                     FROM distribution_snapshot_values
                     WHERE snapshot_month = ?
                     ORDER BY column_order ASC",
                )
                .map_err(sqlite_err)?;
            let values = values_stmt
                .query_map([month.as_str()], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })
                .map_err(sqlite_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(sqlite_err)?;
            rows.push(FrozenDistributionPayload {
                month,
                column_order: values.iter().map(|(key, _, _)| key.clone()).collect(),
                headings_by_column: values
                    .iter()
                    .map(|(key, label, _)| (key.clone(), label.clone()))
                    .collect(),
                values_by_column: values
                    .into_iter()
                    .map(|(key, _, value)| (key, value))
                    .collect(),
                is_negative,
                auto_fixed,
            });
        }
        Ok(rows)
    })
}

pub fn distribution_replace_frozen_rows(
    db_path: &str,
    rows: &[FrozenDistributionPayload],
) -> StorageResult<()> {
    write_unit::write(db_path, |tx| {
        tx.execute("DELETE FROM distribution_snapshot_values", [])
            .map_err(sqlite_err)?;
        tx.execute("DELETE FROM distribution_snapshots", [])
            .map_err(sqlite_err)?;
        let mut sorted_rows = rows.to_vec();
        sorted_rows.sort_by(|left, right| left.month.cmp(&right.month));
        for row in &sorted_rows {
            tx.execute(
                "INSERT INTO distribution_snapshots (month, is_negative, auto_fixed)
                 VALUES (?, ?, ?)",
                params![row.month, row.is_negative, row.auto_fixed],
            )
            .map_err(sqlite_err)?;
            for (index, column_id) in row.column_order.iter().enumerate() {
                let label = row
                    .headings_by_column
                    .iter()
                    .find(|(key, _)| key == column_id)
                    .map(|(_, value)| value.as_str())
                    .unwrap_or(column_id);
                let value = row
                    .values_by_column
                    .iter()
                    .find(|(key, _)| key == column_id)
                    .map(|(_, value)| value.as_str())
                    .unwrap_or("-");
                tx.execute(
                    "INSERT INTO distribution_snapshot_values (
                        snapshot_month, column_key, column_label, column_order, value_text
                     )
                     VALUES (?, ?, ?, ?, ?)",
                    params![row.month, column_id, label, index as i64, value],
                )
                .map_err(sqlite_err)?;
            }
        }
        Ok(())
    })?;
    Ok(())
}
