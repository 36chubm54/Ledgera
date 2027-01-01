//! Spending limits of a category or a tag over a period.

use super::*;

pub fn budget_rows(db_path: &str) -> StorageResult<Vec<BudgetPayload>> {
    with_cached_read_connection(db_path, |conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, category, start_date, end_date,
                        limit_base, limit_base_minor, include_mandatory, scope_type, scope_value
                 FROM budgets
                 ORDER BY start_date DESC, category ASC, id DESC",
            )
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(BudgetPayload {
                    id: row.get(0)?,
                    category: row.get(1)?,
                    start_date: row.get(2)?,
                    end_date: row.get(3)?,
                    limit_base: row.get(4)?,
                    limit_base_minor: row.get(5)?,
                    include_mandatory: row.get(6)?,
                    scope_type: row.get(7)?,
                    scope_value: row.get(8)?,
                })
            })
            .map_err(sqlite_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
    })
}

pub fn budget_create(
    db_path: &str,
    payload: BudgetCreatePayload<'_>,
) -> StorageResult<BudgetPayload> {
    validate_budget_payload(
        payload.category,
        payload.scope_type,
        payload.scope_value,
        payload.start_date,
        payload.end_date,
        payload.limit_base,
        payload.limit_base_minor,
    )?;
    let (category, scope_type, scope_value) = normalize_budget_fields(
        payload.category,
        payload.scope_type,
        payload.scope_value,
        payload.limit_base,
        payload.limit_base_minor,
    )?;
    if budget_overlap_exists(
        db_path,
        &scope_type,
        &scope_value,
        payload.start_date,
        payload.end_date,
        None,
    )? {
        return Err(format!(
            "Budget for '{}' already exists for overlapping period",
            payload.scope_value
        ));
    }
    let budget_id = write_unit::write(db_path, |tx| {
        tx.execute(
            "INSERT INTO budgets (
                category, scope_type, scope_value,
                start_date, end_date, limit_base, limit_base_minor, include_mandatory
             )
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                category,
                scope_type,
                scope_value,
                payload.start_date,
                payload.end_date,
                payload.limit_base,
                payload.limit_base_minor,
                payload.include_mandatory
            ],
        )
        .map_err(sqlite_err)?;
        let budget_id = tx.last_insert_rowid();
        Ok(budget_id)
    })?.value;
    let conn = open_sqlite_connection(db_path)?;
    budget_from_conn(&conn, budget_id)
}

pub fn budget_delete(db_path: &str, budget_id: i64) -> StorageResult<()> {
    write_unit::write(db_path, |tx| {
        if !budget_exists(tx, budget_id)? {
            return Err(format!("Budget not found: {budget_id}"));
        }
        tx.execute("DELETE FROM budgets WHERE id = ?", [budget_id])
            .map_err(sqlite_err)?;
        Ok(())
    })?;
    Ok(())
}

pub fn budget_update_limit(
    db_path: &str,
    budget_id: i64,
    limit_base: f64,
    limit_base_minor: i64,
) -> StorageResult<BudgetPayload> {
    if !limit_base.is_finite() || limit_base_minor <= 0 {
        return Err("Budget limit must be positive".to_owned());
    }
    write_unit::write(db_path, |tx| {
        if !budget_exists(tx, budget_id)? {
            return Err(format!("Budget not found: {budget_id}"));
        }
        tx.execute(
            "UPDATE budgets SET limit_base = ?, limit_base_minor = ? WHERE id = ?",
            params![limit_base, limit_base_minor, budget_id],
        )
        .map_err(sqlite_err)?;
        Ok(())
    })?;
    let conn = open_sqlite_connection(db_path)?;
    budget_from_conn(&conn, budget_id)
}

pub fn budget_replace_rows(db_path: &str, budgets: &[BudgetPayload]) -> StorageResult<()> {
    for budget in budgets {
        validate_budget_payload(
            &budget.category,
            &budget.scope_type,
            &budget.scope_value,
            &budget.start_date,
            &budget.end_date,
            budget.limit_base,
            budget.limit_base_minor,
        )?;
    }
    write_unit::write(db_path, |tx| {
        tx.replaces_tables();
        tx.execute("DELETE FROM budgets", []).map_err(sqlite_err)?;
        let mut sorted = budgets.to_vec();
        sorted.sort_by_key(|budget| budget.id);
        for budget in &sorted {
            let (category, scope_type, scope_value) = normalize_budget_fields(
                &budget.category,
                &budget.scope_type,
                &budget.scope_value,
                budget.limit_base,
                budget.limit_base_minor,
            )?;
            tx.execute(
                "INSERT INTO budgets (
                    id, category, start_date, end_date,
                    limit_base, limit_base_minor, include_mandatory, scope_type, scope_value
                 )
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    budget.id,
                    category,
                    budget.start_date,
                    budget.end_date,
                    budget.limit_base,
                    budget.limit_base_minor,
                    budget.include_mandatory,
                    scope_type,
                    scope_value,
                ],
            )
            .map_err(sqlite_err)?;
        }
        tx.execute("DELETE FROM sqlite_sequence WHERE name = ?", ["budgets"])
            .map_err(sqlite_err)?;
        if let Some(max_id) = budgets.iter().map(|budget| budget.id).max() {
            tx.execute(
                "INSERT INTO sqlite_sequence(name, seq) VALUES('budgets', ?)",
                [max_id],
            )
            .map_err(sqlite_err)?;
        }
        Ok(())
    })?;
    Ok(())
}

pub fn budget_spent_minor(
    db_path: &str,
    scope_type: &str,
    scope_value: &str,
    start_date: &str,
    end_date: &str,
    include_mandatory: bool,
) -> StorageResult<i64> {
    let filter = budget_record_filter(scope_type, scope_value, start_date, end_date, include_mandatory);
    // Neither a category nor a tag can be empty; an empty condition would match everything.
    if scope_value.is_empty() {
        return Ok(0);
    }
    with_cached_read_connection(db_path, |conn| {
        let (predicate, params) = filter.predicate("");
        conn.query_row(
            &format!(
                "SELECT COALESCE(SUM({}), 0) FROM records WHERE {predicate}",
                minor_amount_expr("amount_base")
            ),
            rusqlite::params_from_iter(params.iter()),
            |row| row.get::<_, i64>(0),
        )
        .map_err(sqlite_err)
    })
}

/// The records a budget counts as spent.
fn budget_record_filter(
    scope_type: &str,
    scope_value: &str,
    start_date: &str,
    end_date: &str,
    include_mandatory: bool,
) -> RecordFilterPayload {
    let by_tag = scope_type == "tag";
    let scope = Some(scope_value.to_owned());
    RecordFilterPayload {
        start_date: Some(start_date.to_owned()),
        end_date: Some(end_date.to_owned()),
        record_type: Some("expense".to_owned()),
        category: scope.clone().filter(|_| !by_tag),
        tag: scope.filter(|_| by_tag),
        tag_any_case: by_tag,
        without_transfers: true,
        without_mandatory: !include_mandatory,
        ..RecordFilterPayload::default()
    }
}

pub fn budget_batch_spent_minor(
    db_path: &str,
    budgets: &[(i64, String, String, String, String, bool)],
) -> StorageResult<Vec<(i64, i64)>> {
    budgets
        .iter()
        .map(
            |(id, scope_type, scope_value, start_date, end_date, include_mandatory)| {
                budget_spent_minor(
                    db_path,
                    scope_type,
                    scope_value,
                    start_date,
                    end_date,
                    *include_mandatory,
                )
                .map(|spent| (*id, spent))
            },
        )
        .collect()
}

pub fn budget_results(
    db_path: &str,
    today: Option<&str>,
) -> StorageResult<Vec<BudgetResultPayload>> {
    let today = today.map(str::to_owned).unwrap_or_else(|| {
        let (year, month, day) = crate::current_local_date();
        format!("{year:04}-{month:02}-{day:02}")
    });
    budget_date_parts(&today)?;
    let budgets = budget_rows(db_path)?;
    budgets
        .into_iter()
        .map(|budget| {
            let spent_minor = budget_spent_minor(
                db_path,
                &budget.scope_type,
                &budget.scope_value,
                &budget.start_date,
                &budget.end_date,
                budget.include_mandatory,
            )?;
            let limit_minor = budget.limit_base_minor;
            let usage_pct = if limit_minor > 0 {
                // Rounded before it is compared, as Python does: 60.04% against 50% is on track.
                (spent_minor as f64 / limit_minor as f64 * 100.0 * 10.0).round() / 10.0
            } else {
                0.0
            };
            let start = budget_date_parts(&budget.start_date)?;
            let end = budget_date_parts(&budget.end_date)?;
            let current = budget_date_parts(&today)?;
            let total_days = (budget_day_number(end.0, end.1, end.2)
                - budget_day_number(start.0, start.1, start.2)
                + 1)
            .max(1);
            let elapsed_days = if current < start {
                0
            } else if current > end {
                total_days
            } else {
                budget_day_number(current.0, current.1, current.2)
                    - budget_day_number(start.0, start.1, start.2)
                    + 1
            };
            let time_pct = (elapsed_days as f64 / total_days as f64 * 100.0 * 10.0).round() / 10.0;
            let status = budget_status(&budget.start_date, &budget.end_date, &today)?;
            let pace_status = if limit_minor > 0 && spent_minor >= limit_minor {
                "overspent"
            } else if usage_pct > time_pct + 10.0 {
                "overpace"
            } else {
                "on_track"
            };
            let (
                forecast_remaining_base,
                forecast_delta_base,
                forecast_days_left,
                forecast_status_key,
                forecast_status_params,
            ) = budget_forecast(&budget, spent_minor, &today)?;
            Ok(BudgetResultPayload {
                remaining_base: limit_minor - spent_minor,
                spent_filter: (spent_minor != 0).then(|| {
                    budget_record_filter(
                        &budget.scope_type,
                        &budget.scope_value,
                        &budget.start_date,
                        &budget.end_date,
                        budget.include_mandatory,
                    )
                }),
                budget,
                spent_minor,
                usage_pct,
                time_pct,
                status: status.to_owned(),
                pace_status: pace_status.to_owned(),
                forecast_remaining_base,
                forecast_delta_base,
                forecast_days_left,
                forecast_status_key,
                forecast_status_params,
            })
        })
        .collect()
}

pub fn budget_overlap_exists(
    db_path: &str,
    scope_type: &str,
    scope_value: &str,
    start_date: &str,
    end_date: &str,
    exclude_id: Option<i64>,
) -> StorageResult<bool> {
    with_cached_read_connection(db_path, |conn| {
        let exclude_clause = if exclude_id.is_some() {
            "AND id != ?"
        } else {
            ""
        };
        let sql = format!(
            "SELECT 1
             FROM budgets
             WHERE scope_type = ?
               AND scope_value = ?
               AND start_date <= ?
               AND end_date >= ?
               {exclude_clause}
             LIMIT 1"
        );
        let exists = if let Some(id) = exclude_id {
            conn.query_row(
                &sql,
                (scope_type, scope_value, end_date, start_date, id),
                |_| Ok(()),
            )
            .optional()
        } else {
            conn.query_row(
                &sql,
                (scope_type, scope_value, end_date, start_date),
                |_| Ok(()),
            )
            .optional()
        }
        .map_err(sqlite_err)?
        .is_some();
        Ok(exists)
    })
}
