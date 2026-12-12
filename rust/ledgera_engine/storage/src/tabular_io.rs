//! CSV/XLSX import and export of operations and mandatory templates (legacy Python formats).

use super::*;

pub fn preview_import_records_csv(
    db_path: &str,
    path: &str,
) -> StorageResult<OperationImportResult> {
    let conn = open_sqlite_connection(db_path)?;
    let plan = parse_operation_csv_import(&conn, path)?;
    Ok(OperationImportResult {
        imported: plan.imported,
        skipped: plan.skipped,
        errors: plan.errors,
        dry_run: true,
        blocking_errors: plan.has_blocking_errors,
    })
}

pub fn preview_import_records_xlsx(
    db_path: &str,
    path: &str,
) -> StorageResult<OperationImportResult> {
    let conn = open_sqlite_connection(db_path)?;
    let plan = parse_operation_xlsx_import(&conn, path)?;
    Ok(OperationImportResult {
        imported: plan.imported,
        skipped: plan.skipped,
        errors: plan.errors,
        dry_run: true,
        blocking_errors: plan.has_blocking_errors,
    })
}

pub fn import_records_csv(db_path: &str, path: &str) -> StorageResult<OperationImportResult> {
    let conn = open_sqlite_connection(db_path)?;
    conn.pragma_update(None, "foreign_keys", "ON")
        .map_err(sqlite_err)?;
    let plan = parse_operation_csv_import(&conn, path)?;
    drop(conn);
    import_operation_plan(db_path, plan)
}

pub fn import_records_xlsx(db_path: &str, path: &str) -> StorageResult<OperationImportResult> {
    let conn = open_sqlite_connection(db_path)?;
    conn.pragma_update(None, "foreign_keys", "ON")
        .map_err(sqlite_err)?;
    let plan = parse_operation_xlsx_import(&conn, path)?;
    drop(conn);
    import_operation_plan(db_path, plan)
}

pub(crate) fn import_operation_plan(
    db_path: &str,
    plan: OperationCsvPlan,
) -> StorageResult<OperationImportResult> {
    if plan.imported == 0 {
        if plan.has_blocking_errors {
            let message = plan
                .errors
                .first()
                .cloned()
                .unwrap_or_else(|| "Operations import contains validation errors".to_owned());
            return Err(format!(
                "Operations import contains validation errors: {message}"
            ));
        }
        return Ok(OperationImportResult {
            imported: 0,
            skipped: plan.skipped,
            errors: plan.errors,
            dry_run: false,
            blocking_errors: plan.has_blocking_errors,
        });
    }
    if plan.has_blocking_errors {
        let message = plan
            .errors
            .first()
            .cloned()
            .unwrap_or_else(|| "Operations import contains validation errors".to_owned());
        return Err(format!(
            "Operations import contains validation errors: {message}"
        ));
    }

    write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {
        normalize_tag_colors_in_tx(tx)?;
        let preserved_tag_colors = tag_color_assignments_in_tx(tx)?;
        let existing_transfer_ids = all_transfer_ids_in_tx(tx)?;
        let existing_record_ids = import_replace_record_ids_in_tx(tx, &existing_transfer_ids)?;
        let skipped_existing = skipped_operation_record_count_in_tx(tx, &existing_transfer_ids)?;
        delete_operations_in_tx(
            tx,
            &existing_record_ids,
            &[],
            &existing_transfer_ids,
            skipped_existing,
        )?;

        let mut transfer_id_map: HashMap<i64, i64> = HashMap::new();
        let mut imported_records: Vec<(i64, String)> = Vec::new();
        let mut debt_record_remaps = Vec::new();
        for row in &plan.rows {
            match row {
                ParsedOperationCsvRow::Transfer(transfer) => {
                    let transfer_base_minor = convert_minor_units_by_rate_ratio(
                        transfer.amount_minor,
                        &transfer.rate_text,
                        "1",
                    )?;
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
                            transfer.from_wallet_id,
                            transfer.to_wallet_id,
                            transfer.date.as_str(),
                            transfer.amount,
                            transfer.amount_minor,
                            transfer.currency.as_str(),
                            transfer.rate,
                            transfer.rate_text.as_str(),
                            transfer_base_minor as f64 / 100.0,
                            transfer_base_minor,
                            transfer.note.as_str(),
                        ),
                    )
                    .map_err(sqlite_err)?;
                    let new_transfer_id = tx.last_insert_rowid();
                    transfer_id_map.insert(transfer.logical_id, new_transfer_id);
                    insert_transfer_record_in_tx(
                        tx,
                        "expense",
                        &transfer.date,
                        transfer.from_wallet_id,
                        Some(new_transfer_id),
                        transfer.amount,
                        transfer.amount_minor,
                        &transfer.currency,
                        transfer.rate,
                        &transfer.rate_text,
                        transfer_base_minor,
                        "Transfer",
                        &transfer.note,
                    )?;
                    insert_transfer_record_in_tx(
                        tx,
                        "income",
                        &transfer.date,
                        transfer.to_wallet_id,
                        Some(new_transfer_id),
                        transfer.amount,
                        transfer.amount_minor,
                        &transfer.currency,
                        transfer.rate,
                        &transfer.rate_text,
                        transfer_base_minor,
                        "Transfer",
                        &transfer.note,
                    )?;
                }
                ParsedOperationCsvRow::Record(record) => {
                    let record_id = insert_import_record_in_tx(tx, record, &record.note)?;
                    replace_record_tags_in_tx(tx, record_id, &record.tags, &preserved_tag_colors)?;
                    imported_records.push((record_id, record.note.clone()));
                    if let Some(debt_id) = record.related_debt_id
                        && let Some(source_record_id) = record.source_record_id
                        && record.debt_link_kind.is_some()
                    {
                        debt_record_remaps.push(DebtRecordRemap {
                            old_record_id: Some(source_record_id),
                            new_record_id: record_id,
                            debt_id,
                            kind: record
                                .debt_link_kind
                                .clone()
                                .unwrap_or(DebtLinkImportKind::Opening),
                            principal_paid_minor: record.amount_base_minor,
                            payment_date: record.date.clone(),
                        });
                    }
                }
            }
        }

        replace_debt_linked_records_in_tx(tx, &debt_record_remaps)?;

        if !transfer_id_map.is_empty() {
            let normalized_ids = tx.renumber_now(IdSequence::Transfers)?;
            for mapped_transfer_id in transfer_id_map.values_mut() {
                if let Some(normalized_transfer_id) = normalized_ids.get(mapped_transfer_id) {
                    *mapped_transfer_id = *normalized_transfer_id;
                }
            }
            for (record_id, original_note) in &imported_records {
                let note =
                    remap_transfer_marker_note(original_note, &transfer_id_map);
                if note != *original_note {
                    tx.execute(
                        "UPDATE records SET note = ?1 WHERE id = ?2",
                        (note.as_str(), record_id),
                    )
                    .map_err(sqlite_err)?;
                }
            }
        }
        tx.renumber_now(IdSequence::Records)?;
        refresh_tag_metrics_in_tx(tx)?;
        prune_orphan_tags_in_tx(tx)?;
        tx.renumber_on_commit(IdSequence::Records);
        Ok(())
    })?;

    Ok(OperationImportResult {
        imported: plan.imported,
        skipped: plan.skipped,
        errors: plan.errors,
        dry_run: false,
        blocking_errors: plan.has_blocking_errors,
    })
}

pub fn export_records_csv(db_path: &str, path: &str) -> StorageResult<OperationExportResult> {
    let conn = open_sqlite_connection(db_path)?;
    let rows = operation_export_rows(&conn)?;
    let temp_path = export_temp_path(path)?;
    let exported_rows =
        match write_csv_rows(path_text(&temp_path)?, &OPERATION_TABULAR_HEADERS, &rows) {
            Ok(exported_rows) => exported_rows,
            Err(error) => {
                let _ = fs::remove_file(&temp_path);
                return Err(error);
            }
        };
    replace_export_file(&temp_path, Path::new(path))?;
    Ok(OperationExportResult {
        exported_rows,
        path: path.to_owned(),
    })
}

pub(crate) fn operation_export_rows(conn: &Connection) -> StorageResult<Vec<Vec<String>>> {
    let records = record_row_dicts(conn, &format!("{RECORD_SELECT} ORDER BY id"), &[])?;
    let transfers = transfer_list_rows_from_conn(conn)?;
    let transfer_map: HashMap<i64, TransferRow> = transfers
        .into_iter()
        .map(|transfer| (transfer.id, transfer))
        .collect();
    let mut exported_transfer_ids = HashSet::new();
    let mut rows = Vec::new();

    for record in records {
        if let Some(transfer_id) = record.transfer_id {
            if exported_transfer_ids.insert(transfer_id)
                && let Some(transfer) = transfer_map.get(&transfer_id)
            {
                rows.push(operation_transfer_csv_row(transfer));
            }
            continue;
        }
        if record.record_type != "income"
            && record.record_type != "expense"
            && record.record_type != "mandatory_expense"
        {
            continue;
        }
        rows.push(operation_record_csv_row(&record));
    }
    Ok(rows)
}

pub fn export_records_xlsx(db_path: &str, path: &str) -> StorageResult<OperationExportResult> {
    let conn = open_sqlite_connection(db_path)?;
    let rows = operation_export_rows(&conn)?;
    let temp_path = export_temp_path(path)?;
    let mut worksheet = StyledWorksheet::new_records_sheet(
        "Data",
        &OPERATION_TABULAR_HEADERS,
        &OPERATION_XLSX_AMOUNT_COLUMNS,
        &OPERATION_XLSX_INTEGER_COLUMNS,
    )
    .map_err(|error| error.to_string())?;
    for row in &rows {
        worksheet
            .append_row(row)
            .map_err(|error| error.to_string())?;
    }
    if let Err(error) = worksheet.save(path_text(&temp_path)?) {
        let _ = fs::remove_file(&temp_path);
        return Err(error.to_string());
    }
    replace_export_file(&temp_path, Path::new(path))?;
    Ok(OperationExportResult {
        exported_rows: i64::try_from(rows.len()).unwrap_or(i64::MAX),
        path: path.to_owned(),
    })
}

pub fn preview_import_mandatory_csv(
    db_path: &str,
    path: &str,
) -> StorageResult<MandatoryImportResult> {
    let conn = open_sqlite_connection(db_path)?;
    let plan = parse_mandatory_csv_import(&conn, path)?;
    Ok(MandatoryImportResult {
        imported: plan.imported,
        skipped: plan.skipped,
        errors: plan.errors,
        dry_run: true,
        blocking_errors: plan.has_blocking_errors,
    })
}

pub fn preview_import_mandatory_xlsx(
    db_path: &str,
    path: &str,
) -> StorageResult<MandatoryImportResult> {
    let conn = open_sqlite_connection(db_path)?;
    let plan = parse_mandatory_xlsx_import(&conn, path)?;
    Ok(MandatoryImportResult {
        imported: plan.imported,
        skipped: plan.skipped,
        errors: plan.errors,
        dry_run: true,
        blocking_errors: plan.has_blocking_errors,
    })
}

pub fn import_mandatory_csv(db_path: &str, path: &str) -> StorageResult<MandatoryImportResult> {
    let conn = open_sqlite_connection(db_path)?;
    conn.pragma_update(None, "foreign_keys", "ON")
        .map_err(sqlite_err)?;
    let plan = parse_mandatory_csv_import(&conn, path)?;
    drop(conn);
    import_mandatory_plan(db_path, plan)
}

pub fn import_mandatory_xlsx(db_path: &str, path: &str) -> StorageResult<MandatoryImportResult> {
    let conn = open_sqlite_connection(db_path)?;
    conn.pragma_update(None, "foreign_keys", "ON")
        .map_err(sqlite_err)?;
    let plan = parse_mandatory_xlsx_import(&conn, path)?;
    drop(conn);
    import_mandatory_plan(db_path, plan)
}

pub fn export_mandatory_csv(db_path: &str, path: &str) -> StorageResult<MandatoryExportResult> {
    let conn = open_sqlite_connection(db_path)?;
    let rows = mandatory_export_rows(&conn)?;
    let temp_path = export_temp_path(path)?;
    let exported_rows =
        match write_csv_rows(path_text(&temp_path)?, &MANDATORY_TABULAR_HEADERS, &rows) {
            Ok(exported_rows) => exported_rows,
            Err(error) => {
                let _ = fs::remove_file(&temp_path);
                return Err(error);
            }
        };
    replace_export_file(&temp_path, Path::new(path))?;
    Ok(MandatoryExportResult {
        exported_rows,
        path: path.to_owned(),
    })
}

pub fn export_mandatory_xlsx(db_path: &str, path: &str) -> StorageResult<MandatoryExportResult> {
    let conn = open_sqlite_connection(db_path)?;
    let rows = mandatory_export_rows(&conn)?;
    let temp_path = export_temp_path(path)?;
    let mut worksheet = StyledWorksheet::new_records_sheet(
        "Mandatory",
        &MANDATORY_TABULAR_HEADERS,
        &MANDATORY_XLSX_AMOUNT_COLUMNS,
        &MANDATORY_XLSX_INTEGER_COLUMNS,
    )
    .map_err(|error| error.to_string())?;
    for row in &rows {
        worksheet
            .append_row(row)
            .map_err(|error| error.to_string())?;
    }
    if let Err(error) = worksheet.save(path_text(&temp_path)?) {
        let _ = fs::remove_file(&temp_path);
        return Err(error.to_string());
    }
    replace_export_file(&temp_path, Path::new(path))?;
    Ok(MandatoryExportResult {
        exported_rows: i64::try_from(rows.len()).unwrap_or(i64::MAX),
        path: path.to_owned(),
    })
}

pub(crate) fn import_mandatory_plan(
    db_path: &str,
    plan: MandatoryImportPlan,
) -> StorageResult<MandatoryImportResult> {
    if plan.has_blocking_errors {
        let message = plan
            .errors
            .first()
            .cloned()
            .unwrap_or_else(|| "Mandatory import contains validation errors".to_owned());
        return Err(format!(
            "Mandatory import contains validation errors: {message}"
        ));
    }
    if plan.templates.is_empty() {
        return Err("Mandatory import contains no templates".to_owned());
    }

    write_unit::write_with(db_path, Setup::new().foreign_keys(), |tx| {
        tx.execute("DELETE FROM mandatory_expenses", [])
            .map_err(sqlite_err)?;
        reset_sqlite_sequence_to_max_id_in_tx(tx, "mandatory_expenses")?;
        for template in &plan.templates {
            insert_import_mandatory_template_in_tx(tx, template)?;
        }
        tx.renumber_on_commit(IdSequence::MandatoryTemplates);
        Ok(())
    })?;

    Ok(MandatoryImportResult {
        imported: plan.imported,
        skipped: plan.skipped,
        errors: plan.errors,
        dry_run: false,
        blocking_errors: false,
    })
}

pub(crate) fn mandatory_export_rows(conn: &Connection) -> StorageResult<Vec<Vec<String>>> {
    let mut stmt = conn
        .prepare(
            "SELECT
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
                COALESCE(date, '')
             FROM mandatory_expenses
             ORDER BY id",
        )
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok(MandatoryExpenseRow {
                id: 0,
                wallet_id: row.get(0)?,
                amount_original: money_value_from_sql_row(row, 1, 2)?,
                currency: row.get(3)?,
                rate_at_operation: rate_value_from_sql_row(row, 4, 5)?,
                amount_base: money_value_from_sql_row(row, 6, 7)?,
                category: row.get(8)?,
                note: row.get(9)?,
                period: row.get(10)?,
                date: row.get::<_, Option<String>>(11)?.unwrap_or_default(),
                auto_pay: false,
            })
        })
        .map_err(sqlite_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(sqlite_err)?;
    Ok(rows
        .into_iter()
        .map(|row| {
            vec![
                "mandatory_expense".to_owned(),
                row.date,
                row.wallet_id.to_string(),
                row.category,
                format_money_export(row.amount_original),
                row.currency,
                format_rate_export(row.rate_at_operation),
                format_money_export(row.amount_base),
                row.note,
                row.period,
            ]
        })
        .collect())
}

pub(crate) fn export_temp_path(path: &str) -> StorageResult<PathBuf> {
    let target = Path::new(path);
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let file_name = target
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| "Export path must include a file name".to_owned())?;
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos();
    Ok(parent.join(format!(".{file_name}.{unique}.tmp")))
}

pub(crate) fn path_text(path: &Path) -> StorageResult<&str> {
    path.to_str()
        .ok_or_else(|| "Export path must be valid UTF-8".to_owned())
}

#[cfg(not(windows))]
pub(crate) fn replace_export_file(temp_path: &Path, target_path: &Path) -> StorageResult<()> {
    fs::rename(temp_path, target_path).map_err(|error| error.to_string())
}

#[cfg(windows)]
pub(crate) fn replace_export_file(temp_path: &Path, target_path: &Path) -> StorageResult<()> {
    use std::os::windows::ffi::OsStrExt;

    let temp_wide = temp_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let target_wide = target_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let result = unsafe {
        MoveFileExW(
            temp_wide.as_ptr(),
            target_wide.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        let error = std::io::Error::last_os_error().to_string();
        let _ = fs::remove_file(temp_path);
        return Err(error);
    }
    Ok(())
}

pub(crate) fn parse_operation_csv_import(conn: &Connection, path: &str) -> StorageResult<OperationCsvPlan> {
    let rows = read_csv_rows(
        path,
        MAX_OPERATION_CSV_FILE_SIZE,
        MAX_OPERATION_CSV_ROWS,
        "CSV import",
    )?;
    parse_operation_tabular_import(conn, rows)
}

pub(crate) fn parse_operation_xlsx_import(conn: &Connection, path: &str) -> StorageResult<OperationCsvPlan> {
    let metadata = fs::metadata(path).map_err(|error| error.to_string())?;
    if metadata.len() > MAX_OPERATION_CSV_FILE_SIZE {
        return Err(format!(
            "XLSX import file is too large: {} bytes",
            metadata.len()
        ));
    }
    let mut workbook = open_workbook_auto(path).map_err(|error| error.to_string())?;
    let Some(sheet_name) = workbook.sheet_names().first().cloned() else {
        return Ok(OperationCsvPlan::default());
    };
    let range = workbook
        .worksheet_range(&sheet_name)
        .map_err(|error| error.to_string())?;
    let mut rows_iter = range.rows();
    let Some(header_row) = rows_iter.next() else {
        return Ok(OperationCsvPlan::default());
    };
    let headers = header_row
        .iter()
        .map(xlsx_cell_to_string)
        .map(|value| normalize_tabular_key(&value))
        .collect::<Vec<_>>();
    let mut rows = Vec::new();
    for (index, row) in rows_iter.enumerate() {
        if index >= MAX_OPERATION_CSV_ROWS {
            return Err(format!(
                "XLSX import exceeded row limit ({MAX_OPERATION_CSV_ROWS})"
            ));
        }
        rows.push((index + 2, xlsx_row_values(&headers, row)));
    }
    parse_operation_tabular_import(conn, rows)
}

pub(crate) fn parse_mandatory_csv_import(conn: &Connection, path: &str) -> StorageResult<MandatoryImportPlan> {
    let rows = read_csv_rows(
        path,
        MAX_MANDATORY_IMPORT_FILE_SIZE,
        MAX_MANDATORY_IMPORT_ROWS,
        "Mandatory CSV import",
    )?;
    parse_mandatory_tabular_import(conn, rows)
}

pub(crate) fn parse_mandatory_xlsx_import(
    conn: &Connection,
    path: &str,
) -> StorageResult<MandatoryImportPlan> {
    let metadata = fs::metadata(path).map_err(|error| error.to_string())?;
    if metadata.len() > MAX_MANDATORY_IMPORT_FILE_SIZE {
        return Err(format!(
            "Mandatory XLSX import file is too large: {} bytes",
            metadata.len()
        ));
    }
    let mut workbook = open_workbook_auto(path).map_err(|error| error.to_string())?;
    let Some(sheet_name) = workbook.sheet_names().first().cloned() else {
        return Ok(empty_mandatory_import_plan());
    };
    let range = workbook
        .worksheet_range(&sheet_name)
        .map_err(|error| error.to_string())?;
    let mut rows_iter = range.rows();
    let Some(header_row) = rows_iter.next() else {
        return Ok(empty_mandatory_import_plan());
    };
    let headers = header_row
        .iter()
        .map(xlsx_cell_to_string)
        .map(|value| normalize_tabular_key(&value))
        .collect::<Vec<_>>();
    let mut rows = Vec::new();
    for (index, row) in rows_iter.enumerate() {
        if index >= MAX_MANDATORY_IMPORT_ROWS {
            return Err(format!(
                "Mandatory XLSX import exceeded row limit ({MAX_MANDATORY_IMPORT_ROWS})"
            ));
        }
        rows.push((index + 2, xlsx_row_values(&headers, row)));
    }
    parse_mandatory_tabular_import(conn, rows)
}

pub(crate) fn parse_mandatory_tabular_import(
    conn: &Connection,
    rows: Vec<(usize, HashMap<String, String>)>,
) -> StorageResult<MandatoryImportPlan> {
    let base_currency = base_currency_code_in_conn(conn)?;
    let wallet_ids = active_wallet_ids_in_conn(conn)?;
    let mut plan = MandatoryImportPlan::default();
    for (row_number, values) in rows {
        let row_label = format!("row {row_number}");
        if values.values().all(|value| value.trim().is_empty()) {
            continue;
        }
        match parse_mandatory_template_row(&values, &row_label, &base_currency, &wallet_ids) {
            Ok(template) => {
                plan.templates.push(template);
                plan.imported += 1;
            }
            Err(error) => {
                plan.skipped += 1;
                plan.errors.push(error);
                plan.has_blocking_errors = true;
            }
        }
    }
    if plan.imported == 0 && plan.skipped == 0 {
        plan = empty_mandatory_import_plan();
    }
    Ok(plan)
}

pub(crate) fn empty_mandatory_import_plan() -> MandatoryImportPlan {
    MandatoryImportPlan {
        has_blocking_errors: true,
        errors: vec!["Mandatory import contains no templates".to_owned()],
        ..MandatoryImportPlan::default()
    }
}

pub(crate) fn parse_mandatory_template_row(
    values: &HashMap<String, String>,
    row_label: &str,
    _base_currency: &str,
    wallet_ids: &HashSet<i64>,
) -> StorageResult<ParsedMandatoryTemplate> {
    let row_type = required_csv_value(values, "type", row_label)?
        .trim()
        .to_lowercase();
    if row_type != "mandatory_expense" {
        return Err(format!("{row_label}: unsupported type '{row_type}'"));
    }
    let date = csv_value(values, "date").trim().to_owned();
    if !date.is_empty() {
        validate_ymd_syntax(&date)?;
    }
    let wallet_id = parse_required_positive_i64(values, "wallet_id", row_label)?;
    if !wallet_ids.contains(&wallet_id) {
        return Err(format!("{row_label}: wallet not found ({wallet_id})"));
    }
    let category = required_csv_value(values, "category", row_label)?;
    let note = csv_value(values, "note");
    let period = csv_value(values, "period").trim().to_lowercase();
    validate_mandatory_period(&period)?;
    let currency = required_csv_value(values, "currency", row_label)?.to_uppercase();
    validate_currency_code(&currency)?;
    let (_amount_original_text, amount_original, amount_original_minor) =
        parse_abs_positive_money(values, "amount_original", row_label)?;
    let (_amount_base_text, amount_base, amount_base_minor) =
        parse_abs_positive_money(values, "amount_base", row_label)?;
    let (rate_text, rate) = parse_positive_rate(values, "rate_at_operation", row_label)?;
    Ok(ParsedMandatoryTemplate {
        wallet_id,
        amount_original,
        amount_original_minor,
        currency,
        rate_text,
        rate,
        amount_base,
        amount_base_minor,
        note: normalize_mandatory_note(&note, &category),
        category,
        period,
        date,
    })
}

pub(crate) fn parse_operation_tabular_import(
    conn: &Connection,
    rows: Vec<(usize, HashMap<String, String>)>,
) -> StorageResult<OperationCsvPlan> {
    let base_currency = base_currency_code_in_conn(conn)?;
    let wallet_ids = active_wallet_ids_in_conn(conn)?;
    let debt_ids = debt_ids_in_conn(conn)?;
    let aggregate_transfer_ids = valid_aggregate_transfer_ids(&rows, &base_currency, &wallet_ids);
    let mut plan = OperationCsvPlan::default();
    let mut logical_transfer_ids = HashSet::new();
    let mut debt_source_record_ids = HashSet::new();
    let mut next_implicit_transfer_id = -1_i64;
    for (row_number, values) in rows {
        let row_label = format!("row {row_number}");
        if values.values().all(|value| value.trim().is_empty()) {
            continue;
        }
        let debt_linked_row = !csv_value(&values, "related_debt_id").trim().is_empty();
        let row = parse_operation_csv_row(
            conn,
            &values,
            &row_label,
            &base_currency,
            &wallet_ids,
            &debt_ids,
            &mut logical_transfer_ids,
            &mut next_implicit_transfer_id,
            &aggregate_transfer_ids,
        );
        match row {
            Ok(row) => {
                if let ParsedOperationCsvRow::Record(record) = &row
                    && record.related_debt_id.is_some()
                    && let Some(source_record_id) = record.source_record_id
                    && !debt_source_record_ids.insert(source_record_id)
                {
                    plan.skipped += 1;
                    plan.errors.push(format!(
                        "{row_label}: duplicate debt-linked record_id {source_record_id}"
                    ));
                    plan.has_blocking_errors = true;
                    continue;
                }
                plan.rows.push(row);
                plan.imported += 1;
            }
            Err(error) => {
                if debt_linked_row {
                    plan.has_blocking_errors = true;
                }
                plan.skipped += 1;
                plan.errors.push(error);
            }
        }
    }
    Ok(plan)
}

pub(crate) fn valid_aggregate_transfer_ids(
    rows: &[(usize, HashMap<String, String>)],
    base_currency: &str,
    wallet_ids: &HashSet<i64>,
) -> HashSet<i64> {
    let mut transfer_ids = HashSet::new();
    let mut next_implicit_transfer_id = -1_i64;
    for (_, values) in rows {
        if csv_value(values, "type").trim().to_lowercase() != "transfer" {
            continue;
        }
        if let Ok(transfer) = parse_operation_csv_transfer(
            values,
            "aggregate transfer",
            base_currency,
            wallet_ids,
            &mut next_implicit_transfer_id,
        ) {
            transfer_ids.insert(transfer.logical_id);
        }
    }
    transfer_ids
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn parse_operation_csv_row(
    conn: &Connection,
    values: &HashMap<String, String>,
    row_label: &str,
    base_currency: &str,
    wallet_ids: &HashSet<i64>,
    debt_ids: &HashSet<i64>,
    logical_transfer_ids: &mut HashSet<i64>,
    next_implicit_transfer_id: &mut i64,
    aggregate_transfer_ids: &HashSet<i64>,
) -> StorageResult<ParsedOperationCsvRow> {
    let row_type = csv_value(values, "type").trim().to_lowercase();
    if row_type == "transfer" {
        return parse_operation_csv_transfer(
            values,
            row_label,
            base_currency,
            wallet_ids,
            next_implicit_transfer_id,
        )
        .and_then(|transfer| {
            if !logical_transfer_ids.insert(transfer.logical_id) {
                return Err(format!(
                    "{row_label}: duplicate transfer_id {}",
                    transfer.logical_id
                ));
            }
            Ok(ParsedOperationCsvRow::Transfer(transfer))
        });
    }
    if row_type != "income" && row_type != "expense" && row_type != "mandatory_expense" {
        return Err(format!("{row_label}: unsupported type '{row_type}'"));
    }
    let transfer_id = csv_value(values, "transfer_id");
    if !transfer_id.trim().is_empty() {
        return Err(format!(
            "{row_label}: transfer-linked child rows are not supported; use aggregate transfer rows"
        ));
    }
    let period_value = csv_value(values, "period").trim().to_lowercase();
    let period = if row_type == "mandatory_expense" {
        if period_value.is_empty() {
            return Err(format!("{row_label}: mandatory_expense requires period"));
        }
        validate_mandatory_period(&period_value)
            .map_err(|error| format!("{row_label}: {error}"))?;
        Some(period_value)
    } else if !period_value.is_empty() {
        return Err(format!(
            "{row_label}: period is only supported for mandatory_expense rows"
        ));
    } else {
        None
    };
    if row_type == "mandatory_expense"
        && (!csv_value(values, "from_wallet_id").trim().is_empty()
            || !csv_value(values, "to_wallet_id").trim().is_empty())
    {
        return Err(format!(
            "{row_label}: mandatory_expense rows cannot include transfer wallet fields"
        ));
    }
    let source_record_id = parse_optional_positive_i64(values, "record_id", row_label)?;
    let related_debt_id = parse_optional_positive_i64(values, "related_debt_id", row_label)?;
    if row_type == "mandatory_expense" && related_debt_id.is_some() {
        return Err(format!(
            "{row_label}: mandatory_expense rows cannot be debt-linked"
        ));
    }
    if let Some(debt_id) = related_debt_id
        && !debt_ids.contains(&debt_id)
    {
        return Err(format!("{row_label}: debt not found ({debt_id})"));
    }
    if related_debt_id.is_some() && source_record_id.is_none() {
        return Err(format!(
            "{row_label}: debt-linked rows require record_id for payment remap"
        ));
    }
    let date = required_csv_value(values, "date", row_label)?;
    validate_ymd_date(&date)?;
    let wallet_id = parse_required_positive_i64(values, "wallet_id", row_label)?;
    if !wallet_ids.contains(&wallet_id) {
        return Err(format!("{row_label}: wallet not found ({wallet_id})"));
    }
    let category = required_csv_value(values, "category", row_label)?;
    let note = csv_value(values, "note");
    if let Some(marker_transfer_id) = transfer_marker_id(&note)
        && !aggregate_transfer_ids.contains(&marker_transfer_id)
    {
        return Err(format!(
            "{row_label}: transfer commission marker [transfer:{marker_transfer_id}] requires an aggregate transfer row"
        ));
    }
    let currency = required_csv_value(values, "currency", row_label)?.to_uppercase();
    validate_currency_code(&currency)?;
    let (_amount_original_text, amount_original, amount_original_minor) =
        parse_positive_money(values, "amount_original", row_label)?;
    let (_amount_base_text, amount_base, amount_base_minor) =
        parse_positive_money(values, "amount_base", row_label)?;
    let (rate_text, rate) = parse_positive_rate(values, "rate_at_operation", row_label)?;
    let debt_link_kind = match (related_debt_id, source_record_id) {
        (Some(debt_id), Some(record_id)) => Some(validate_debt_linked_import_source_in_conn(
            conn,
            row_label,
            record_id,
            debt_id,
            &row_type,
            &date,
            amount_base_minor,
        )?),
        _ => None,
    };
    Ok(ParsedOperationCsvRow::Record(ParsedOperationCsvRecord {
        source_record_id,
        related_debt_id,
        debt_link_kind,
        record_type: row_type,
        date,
        wallet_id,
        amount_original,
        amount_original_minor,
        currency,
        rate_text,
        rate,
        amount_base,
        amount_base_minor,
        category,
        note,
        period,
        tags: parse_csv_tags(&csv_value(values, "tags")),
    }))
}

pub(crate) fn validate_debt_linked_import_source_in_conn(
    conn: &Connection,
    row_label: &str,
    source_record_id: i64,
    debt_id: i64,
    imported_record_type: &str,
    imported_date: &str,
    imported_amount_base_minor: i64,
) -> StorageResult<DebtLinkImportKind> {
    let debt = conn
        .query_row(
            "SELECT kind, total_amount_minor, remaining_amount_minor, created_at
             FROM debts
             WHERE id = ?1",
            [debt_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
        .optional()
        .map_err(sqlite_err)?
        .ok_or_else(|| format!("{row_label}: debt not found ({debt_id})"))?;
    let old_record = conn
        .query_row(
            "SELECT type, transfer_id, related_debt_id
             FROM records
             WHERE id = ?1",
            [source_record_id],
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
    let (kind, total_amount_minor, remaining_amount_minor, created_at) = debt;
    let expected_opening_type = debt_opening_record_type(&kind)?;
    let expected_payment_type = debt_payment_record_type_for_kind(&kind)?;
    let expected_payment_operation = debt_payment_operation_type_for_kind(&kind)?;
    let Some((source_record_type, transfer_id, related_debt_id)) = old_record else {
        let payments = debt_payment_rows_for_source_record(conn, debt_id, source_record_id)?;
        return match payments.as_slice() {
            [(payment_id, operation_type, principal_paid_minor, is_write_off, payment_date)] => {
                if *is_write_off != 0 {
                    return Err(format!(
                        "{row_label}: write-off payments cannot be imported as debt-linked operation rows"
                    ));
                }
                if imported_record_type
                    != debt_payment_record_type(operation_type).unwrap_or(expected_payment_type)
                    || imported_date != payment_date
                    || imported_amount_base_minor != *principal_paid_minor
                {
                    return Err(format!(
                        "{row_label}: debt-linked payment record does not match payment history for debt {debt_id}"
                    ));
                }
                Ok(DebtLinkImportKind::RemapPayment {
                    payment_id: *payment_id,
                    previous_record_id: Some(source_record_id),
                })
            }
            [] if imported_record_type == expected_opening_type
                && imported_date == created_at
                && imported_amount_base_minor == total_amount_minor =>
            {
                Ok(DebtLinkImportKind::Opening)
            }
            [] if imported_record_type == expected_payment_type => {
                if let Some(payment) = matching_debt_payment_for_import(
                    conn,
                    debt_id,
                    expected_payment_operation,
                    imported_date,
                    imported_amount_base_minor,
                    row_label,
                )? {
                    return validate_semantic_debt_payment_match(
                        conn,
                        row_label,
                        debt_id,
                        source_record_id,
                        payment,
                    );
                }
                if imported_amount_base_minor > remaining_amount_minor {
                    return Err(format!(
                        "{row_label}: debt-linked payment exceeds remaining amount for debt {debt_id}"
                    ));
                }
                Ok(DebtLinkImportKind::RecreateDeletedPayment {
                    operation_type: expected_payment_operation.to_owned(),
                })
            }
            [] => Err(format!(
                "{row_label}: debt-linked source record not found ({source_record_id})"
            )),
            _ => Err(format!(
                "{row_label}: debt-linked source record {source_record_id} has multiple matching debt payments"
            )),
        };
    };
    if transfer_id.is_some()
        || related_debt_id != Some(debt_id)
        || (source_record_type != "income" && source_record_type != "expense")
    {
        return Err(format!(
            "{row_label}: debt-linked source record {source_record_id} does not belong to debt {debt_id}"
        ));
    }

    let payments = debt_payment_rows_for_source_record(conn, debt_id, source_record_id)?;
    match payments.as_slice() {
        [] => {
            if imported_record_type == expected_opening_type
                && imported_date == created_at
                && imported_amount_base_minor == total_amount_minor
            {
                return Ok(DebtLinkImportKind::Opening);
            }
            if imported_record_type == expected_payment_type {
                if let Some(payment) = matching_debt_payment_for_import(
                    conn,
                    debt_id,
                    expected_payment_operation,
                    imported_date,
                    imported_amount_base_minor,
                    row_label,
                )? {
                    return validate_semantic_debt_payment_match(
                        conn,
                        row_label,
                        debt_id,
                        source_record_id,
                        payment,
                    );
                }
                return Err(format!(
                    "{row_label}: debt-linked source record {source_record_id} is not linked to payment history for debt {debt_id}"
                ));
            }
            Err(format!(
                "{row_label}: debt-linked opening record does not match debt {debt_id}"
            ))
        }
        [(payment_id, operation_type, principal_paid_minor, is_write_off, payment_date)] => {
            if *is_write_off != 0 {
                return Err(format!(
                    "{row_label}: write-off payments cannot be imported as debt-linked operation rows"
                ));
            }
            let expected_type =
                debt_payment_record_type(operation_type).unwrap_or(source_record_type.as_str());
            if imported_record_type != expected_type
                || imported_date != payment_date
                || imported_amount_base_minor != *principal_paid_minor
            {
                return Err(format!(
                    "{row_label}: debt-linked payment record does not match payment history for debt {debt_id}"
                ));
            }
            Ok(DebtLinkImportKind::RemapPayment {
                payment_id: *payment_id,
                previous_record_id: Some(source_record_id),
            })
        }
        _ => Err(format!(
            "{row_label}: debt-linked source record {source_record_id} has multiple matching debt payments"
        )),
    }
}

pub(crate) fn debt_opening_record_type(kind: &str) -> StorageResult<&'static str> {
    match kind {
        "debt" => Ok("income"),
        "loan" => Ok("expense"),
        _ => Err(format!("Unsupported debt kind: {kind}")),
    }
}

pub(crate) fn debt_payment_record_type(operation_type: &str) -> Option<&'static str> {
    match operation_type {
        "debt_repay" => Some("expense"),
        "loan_collect" => Some("income"),
        _ => None,
    }
}

pub(crate) fn debt_payment_record_type_for_kind(kind: &str) -> StorageResult<&'static str> {
    match kind {
        "debt" => Ok("expense"),
        "loan" => Ok("income"),
        _ => Err(format!("Unsupported debt kind: {kind}")),
    }
}

pub(crate) fn debt_payment_operation_type_for_kind(kind: &str) -> StorageResult<&'static str> {
    match kind {
        "debt" => Ok("debt_repay"),
        "loan" => Ok("loan_collect"),
        _ => Err(format!("Unsupported debt kind: {kind}")),
    }
}

pub(crate) fn debt_payment_rows_for_source_record(
    conn: &Connection,
    debt_id: i64,
    source_record_id: i64,
) -> StorageResult<Vec<DebtPaymentRow>> {
    let mut stmt = conn
        .prepare(
            "SELECT id, operation_type, principal_paid_minor, is_write_off, payment_date
             FROM debt_payments
             WHERE debt_id = ?1 AND record_id = ?2
             ORDER BY id",
        )
        .map_err(sqlite_err)?;
    stmt.query_map((debt_id, source_record_id), |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, String>(4)?,
        ))
    })
    .map_err(sqlite_err)?
    .collect::<Result<Vec<_>, _>>()
    .map_err(sqlite_err)
}

pub(crate) fn matching_debt_payment_for_import(
    conn: &Connection,
    debt_id: i64,
    expected_operation_type: &str,
    imported_date: &str,
    imported_amount_base_minor: i64,
    row_label: &str,
) -> StorageResult<Option<DebtPaymentImportMatch>> {
    let mut stmt = conn
        .prepare(
            "SELECT id, record_id
             FROM debt_payments
             WHERE debt_id = ?1
               AND operation_type = ?2
               AND principal_paid_minor = ?3
               AND is_write_off = 0
               AND payment_date = ?4
             ORDER BY id",
        )
        .map_err(sqlite_err)?;
    let matches = stmt
        .query_map(
            (
                debt_id,
                expected_operation_type,
                imported_amount_base_minor,
                imported_date,
            ),
            |row| {
                Ok(DebtPaymentImportMatch {
                    payment_id: row.get(0)?,
                    previous_record_id: row.get(1)?,
                })
            },
        )
        .map_err(sqlite_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(sqlite_err)?;
    match matches.as_slice() {
        [] => Ok(None),
        [payment] => Ok(Some(*payment)),
        _ => Err(format!(
            "{row_label}: debt-linked payment row matches multiple debt history entries for debt {debt_id}"
        )),
    }
}

pub(crate) fn record_exists_for_import(conn: &Connection, record_id: i64) -> StorageResult<bool> {
    conn.query_row("SELECT 1 FROM records WHERE id = ?1", [record_id], |_row| {
        Ok(())
    })
    .optional()
    .map(|value| value.is_some())
    .map_err(sqlite_err)
}

pub(crate) fn validate_semantic_debt_payment_match(
    conn: &Connection,
    row_label: &str,
    debt_id: i64,
    source_record_id: i64,
    payment: DebtPaymentImportMatch,
) -> StorageResult<DebtLinkImportKind> {
    if let Some(previous_record_id) = payment.previous_record_id
        && previous_record_id != source_record_id
        && record_exists_for_import(conn, previous_record_id)?
    {
        return Err(format!(
            "{row_label}: debt payment {} is already linked to existing record {} for debt {}",
            payment.payment_id, previous_record_id, debt_id
        ));
    }
    Ok(DebtLinkImportKind::RemapPayment {
        payment_id: payment.payment_id,
        previous_record_id: payment.previous_record_id,
    })
}

pub(crate) fn parse_operation_csv_transfer(
    values: &HashMap<String, String>,
    row_label: &str,
    base_currency: &str,
    wallet_ids: &HashSet<i64>,
    next_implicit_transfer_id: &mut i64,
) -> StorageResult<ParsedOperationCsvTransfer> {
    if !csv_value(values, "record_id").trim().is_empty()
        || !csv_value(values, "related_debt_id").trim().is_empty()
    {
        return Err(format!(
            "{row_label}: transfer aggregate rows cannot include record_id or related_debt_id"
        ));
    }
    let date = required_csv_value(values, "date", row_label)?;
    validate_ymd_date(&date)?;
    let from_wallet_id = parse_required_positive_i64(values, "from_wallet_id", row_label)?;
    let to_wallet_id = parse_required_positive_i64(values, "to_wallet_id", row_label)?;
    if from_wallet_id == to_wallet_id {
        return Err(format!("{row_label}: transfer wallets must be different"));
    }
    if !wallet_ids.contains(&from_wallet_id) {
        return Err(format!("{row_label}: wallet not found ({from_wallet_id})"));
    }
    if !wallet_ids.contains(&to_wallet_id) {
        return Err(format!("{row_label}: wallet not found ({to_wallet_id})"));
    }
    let logical_id = match parse_optional_positive_i64(values, "transfer_id", row_label)? {
        Some(value) => value,
        None => {
            let value = *next_implicit_transfer_id;
            *next_implicit_transfer_id -= 1;
            value
        }
    };
    let currency = required_csv_value(values, "currency", row_label)?.to_uppercase();
    validate_currency_code(&currency)?;
    validate_transfer_base_currency_only(&currency, base_currency)?;
    let (_amount_text, amount, amount_minor) =
        parse_positive_money(values, "amount_original", row_label)?;
    let (_amount_base_text, _amount_base, amount_base_minor) =
        parse_positive_money(values, "amount_base", row_label)?;
    if amount_minor != amount_base_minor {
        return Err(format!(
            "{row_label}: base-currency transfer amount_base must equal amount_original"
        ));
    }
    let (rate_text, rate) = parse_positive_rate(values, "rate_at_operation", row_label)?;
    if rate_text != "1.000000" && (rate - 1.0).abs() > f64::EPSILON {
        return Err(format!(
            "{row_label}: base-currency transfer rate must be 1"
        ));
    }
    Ok(ParsedOperationCsvTransfer {
        logical_id,
        from_wallet_id,
        to_wallet_id,
        date,
        amount,
        amount_minor,
        currency,
        rate_text,
        rate,
        note: csv_value(values, "note"),
    })
}

pub(crate) fn xlsx_row_values(headers: &[String], row: &[Data]) -> HashMap<String, String> {
    let mut values = HashMap::new();
    for (index, header) in headers.iter().enumerate() {
        let value = row.get(index).map(xlsx_cell_to_string).unwrap_or_default();
        values.insert(header.clone(), value.trim().to_owned());
    }
    values
}

pub(crate) fn xlsx_cell_to_string(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(value) => value.trim().to_owned(),
        Data::Float(value) => decimal_text(*value),
        Data::Int(value) => value.to_string(),
        Data::Bool(value) => value.to_string(),
        Data::DateTime(value) => excel_serial_to_date_text(value.as_f64()),
        Data::DateTimeIso(value) => value
            .split(['T', ' '])
            .next()
            .unwrap_or(value)
            .trim()
            .to_owned(),
        Data::DurationIso(value) => value.trim().to_owned(),
        Data::Error(error) => format!("ERROR:{error:?}"),
    }
}

pub(crate) fn decimal_text(value: f64) -> String {
    if value.fract().abs() < f64::EPSILON {
        return format!("{value:.0}");
    }
    let text = format!("{value:.15}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

pub(crate) fn format_money_export(value: f64) -> String {
    format!("{value:.2}")
}

pub(crate) fn format_rate_export(value: f64) -> String {
    let text = format!("{value:.6}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

pub(crate) fn excel_serial_to_date_text(serial: f64) -> String {
    let days = serial.floor() as i64;
    let (year, month, day) = civil_from_days(days - 25_569);
    format!("{year:04}-{month:02}-{day:02}")
}

pub(crate) fn csv_value(values: &HashMap<String, String>, key: &str) -> String {
    values.get(key).cloned().unwrap_or_default()
}

pub(crate) fn required_csv_value(
    values: &HashMap<String, String>,
    key: &str,
    row_label: &str,
) -> StorageResult<String> {
    let value = csv_value(values, key);
    if value.trim().is_empty() {
        Err(format!("{row_label}: missing required field '{key}'"))
    } else {
        Ok(value.trim().to_owned())
    }
}

pub(crate) fn parse_required_positive_i64(
    values: &HashMap<String, String>,
    key: &str,
    row_label: &str,
) -> StorageResult<i64> {
    parse_optional_positive_i64(values, key, row_label)?
        .ok_or_else(|| format!("{row_label}: missing required field '{key}'"))
}

pub(crate) fn parse_optional_positive_i64(
    values: &HashMap<String, String>,
    key: &str,
    row_label: &str,
) -> StorageResult<Option<i64>> {
    let value = csv_value(values, key);
    if value.trim().is_empty() {
        return Ok(None);
    }
    let parsed = value
        .trim()
        .parse::<i64>()
        .map_err(|_| format!("{row_label}: invalid {key} '{value}'"))?;
    if parsed <= 0 {
        return Err(format!("{row_label}: invalid {key} '{value}'"));
    }
    Ok(Some(parsed))
}

pub(crate) fn parse_positive_money(
    values: &HashMap<String, String>,
    key: &str,
    row_label: &str,
) -> StorageResult<(String, f64, i64)> {
    let raw = required_csv_value(values, key, row_label)?;
    let text = quantize_money_text(&raw).map_err(|error| format!("{row_label}: {key}: {error}"))?;
    let minor = to_minor_units(&text).map_err(|error| format!("{row_label}: {key}: {error}"))?;
    if minor <= 0 {
        return Err(format!("{row_label}: {key} must be positive"));
    }
    let value = text
        .parse::<f64>()
        .map_err(|_| format!("{row_label}: invalid {key}"))?;
    Ok((text, value, minor))
}

pub(crate) fn parse_abs_positive_money(
    values: &HashMap<String, String>,
    key: &str,
    row_label: &str,
) -> StorageResult<(String, f64, i64)> {
    let raw = required_csv_value(values, key, row_label)?;
    let text = quantize_money_text(&raw).map_err(|error| format!("{row_label}: {key}: {error}"))?;
    let minor = to_minor_units(&text).map_err(|error| format!("{row_label}: {key}: {error}"))?;
    let abs_minor = minor.abs();
    if abs_minor <= 0 {
        return Err(format!("{row_label}: {key} must be positive"));
    }
    let value = minor_to_money_value(abs_minor);
    Ok((format_money_export(value), value, abs_minor))
}

pub(crate) fn parse_positive_rate(
    values: &HashMap<String, String>,
    key: &str,
    row_label: &str,
) -> StorageResult<(String, f64)> {
    let raw = required_csv_value(values, key, row_label)?;
    let text = quantize_rate_text(&raw).map_err(|error| format!("{row_label}: {key}: {error}"))?;
    let value = text
        .parse::<f64>()
        .map_err(|_| format!("{row_label}: invalid {key}"))?;
    if value <= 0.0 {
        return Err(format!("{row_label}: {key} must be positive"));
    }
    Ok((text, value))
}

pub(crate) fn parse_csv_tags(value: &str) -> Vec<String> {
    value
        .split([',', ';'])
        .flat_map(|part| {
            let tokens = part.split_whitespace().collect::<Vec<_>>();
            if tokens.len() > 1 && tokens.iter().all(|token| token.starts_with('#')) {
                tokens
            } else {
                vec![part.trim()]
            }
        })
        .filter(|tag| !tag.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

pub(crate) fn active_wallet_ids_in_conn(conn: &Connection) -> StorageResult<HashSet<i64>> {
    let mut stmt = conn
        .prepare("SELECT id FROM wallets WHERE is_active = 1 ORDER BY id")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, i64>(0))
        .map_err(sqlite_err)?;
    rows.collect::<Result<HashSet<_>, _>>().map_err(sqlite_err)
}

pub(crate) fn debt_ids_in_conn(conn: &Connection) -> StorageResult<HashSet<i64>> {
    let has_debts = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'debts'",
            [],
            |_| Ok(()),
        )
        .optional()
        .map_err(sqlite_err)?
        .is_some();
    if !has_debts {
        return Ok(HashSet::new());
    }
    let mut stmt = conn
        .prepare("SELECT id FROM debts ORDER BY id")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, i64>(0))
        .map_err(sqlite_err)?;
    rows.collect::<Result<HashSet<_>, _>>().map_err(sqlite_err)
}

pub(crate) fn remap_transfer_marker_note(
    note: &str,
    transfer_id_map: &HashMap<i64, i64>,
) -> String {
    let Some(old_transfer_id) = transfer_marker_id(note) else {
        return note.to_owned();
    };
    match transfer_id_map.get(&old_transfer_id) {
        Some(new_transfer_id) => format!("[transfer:{new_transfer_id}]"),
        None => note.to_owned(),
    }
}

pub(crate) fn replace_debt_linked_records_in_tx(
    tx: &rusqlite::Transaction<'_>,
    record_id_map: &[DebtRecordRemap],
) -> StorageResult<()> {
    for remap in record_id_map {
        if remap.old_record_id == Some(remap.new_record_id)
            && matches!(remap.kind, DebtLinkImportKind::Opening)
        {
            continue;
        }
        if remap.old_record_id != Some(remap.new_record_id)
            && let Some(old_record_id) = remap.old_record_id
        {
            let old_record = tx
                .query_row(
                    "SELECT type, transfer_id, related_debt_id
                     FROM records
                     WHERE id = ?1",
                    [old_record_id],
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
            if let Some((record_type, transfer_id, related_debt_id)) = old_record {
                if transfer_id.is_some()
                    || related_debt_id != Some(remap.debt_id)
                    || (record_type != "income" && record_type != "expense")
                {
                    return Err(format!(
                        "Debt-linked source record {old_record_id} does not belong to debt {}",
                        remap.debt_id
                    ));
                }
                tx.execute(
                    "DELETE FROM record_tags WHERE record_id = ?1",
                    [old_record_id],
                )
                .map_err(sqlite_err)?;
                let deleted = tx
                    .execute(
                        "DELETE FROM records
                         WHERE id = ?1
                           AND transfer_id IS NULL
                           AND related_debt_id = ?2
                           AND type IN ('income', 'expense')",
                        (old_record_id, remap.debt_id),
                    )
                    .map_err(sqlite_err)?;
                if deleted != 1 {
                    return Err(format!(
                        "Debt-linked source record delete failed: {old_record_id}"
                    ));
                }
            }
        }
        match &remap.kind {
            DebtLinkImportKind::Opening => {}
            DebtLinkImportKind::RemapPayment { payment_id, .. } => {
                let updated = tx
                    .execute(
                        "UPDATE debt_payments
                         SET record_id = ?1
                         WHERE id = ?2 AND debt_id = ?3",
                        (remap.new_record_id, payment_id, remap.debt_id),
                    )
                    .map_err(sqlite_err)?;
                if updated != 1 {
                    return Err(format!(
                        "Debt payment remap failed for payment {payment_id}"
                    ));
                }
            }
            DebtLinkImportKind::RecreateDeletedPayment { operation_type } => {
                recreate_debt_payment_for_import_in_tx(tx, remap, operation_type)?;
            }
        }
    }
    Ok(())
}

pub(crate) fn recreate_debt_payment_for_import_in_tx(
    tx: &rusqlite::Transaction<'_>,
    remap: &DebtRecordRemap,
    operation_type: &str,
) -> StorageResult<()> {
    let (total_amount_minor, remaining_amount_minor) = tx
        .query_row(
            "SELECT total_amount_minor, remaining_amount_minor
             FROM debts
             WHERE id = ?1",
            [remap.debt_id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
        )
        .optional()
        .map_err(sqlite_err)?
        .ok_or_else(|| format!("Debt not found: {}", remap.debt_id))?;
    if remap.principal_paid_minor <= 0 || remap.principal_paid_minor > remaining_amount_minor {
        return Err(format!(
            "Debt-linked payment exceeds remaining amount for debt {}",
            remap.debt_id
        ));
    }
    tx.execute(
        "INSERT INTO debt_payments (
            debt_id, record_id, operation_type,
            principal_paid_minor, is_write_off, payment_date
         )
         VALUES (?1, ?2, ?3, ?4, 0, ?5)",
        (
            remap.debt_id,
            remap.new_record_id,
            operation_type,
            remap.principal_paid_minor,
            remap.payment_date.as_str(),
        ),
    )
    .map_err(sqlite_err)?;
    let restored_remaining = remaining_amount_minor - remap.principal_paid_minor;
    let closed_at = if restored_remaining == 0 {
        Some(remap.payment_date.as_str())
    } else {
        None
    };
    tx.execute(
        "UPDATE debts
         SET remaining_amount_minor = ?1,
             status = ?2,
             closed_at = ?3
         WHERE id = ?4",
        (
            restored_remaining.max(0).min(total_amount_minor),
            if restored_remaining == 0 {
                "closed"
            } else {
                "open"
            },
            closed_at,
            remap.debt_id,
        ),
    )
    .map_err(sqlite_err)?;
    Ok(())
}

pub(crate) fn insert_import_record_in_tx(
    tx: &rusqlite::Transaction<'_>,
    record: &ParsedOperationCsvRecord,
    note: &str,
) -> StorageResult<i64> {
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
        VALUES (?1, ?2, ?3, NULL, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        (
            record.record_type.as_str(),
            record.date.as_str(),
            record.wallet_id,
            record.related_debt_id,
            record.amount_original,
            record.amount_original_minor,
            record.currency.as_str(),
            record.rate,
            record.rate_text.as_str(),
            record.amount_base,
            record.amount_base_minor,
            record.category.as_str(),
            note,
            record.period.as_deref(),
        ),
    )
    .map_err(sqlite_err)?;
    Ok(tx.last_insert_rowid())
}

pub(crate) fn transfer_list_rows_from_conn(conn: &Connection) -> StorageResult<Vec<TransferRow>> {
    let mut stmt = conn
        .prepare(
            "SELECT id, from_wallet_id, to_wallet_id, date,
                    amount_original, amount_original_minor, currency,
                    rate_at_operation, rate_at_operation_text,
                    amount_base, amount_base_minor, note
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
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

pub(crate) fn operation_record_csv_row(record: &RecordRow) -> Vec<String> {
    vec![
        record.date.clone(),
        record.record_type.clone(),
        record.wallet_id.to_string(),
        record.category.clone(),
        money_csv_text(record.amount_original),
        record.currency.clone(),
        rate_csv_text(record.rate_at_operation),
        money_csv_text(record.amount_base),
        record.note.clone(),
        record.tags.join(", "),
        if record.record_type == "mandatory_expense" {
            record
                .period
                .clone()
                .filter(|period| !period.trim().is_empty())
                .unwrap_or_else(|| "monthly".to_owned())
        } else {
            String::new()
        },
        record.id.to_string(),
        record
            .related_debt_id
            .map(|value| value.to_string())
            .unwrap_or_default(),
        String::new(),
        String::new(),
        String::new(),
    ]
}

pub(crate) fn operation_transfer_csv_row(transfer: &TransferRow) -> Vec<String> {
    vec![
        transfer.date.clone(),
        "transfer".to_owned(),
        String::new(),
        "Transfer".to_owned(),
        money_csv_text(transfer.amount_original),
        transfer.currency.clone(),
        rate_csv_text(transfer.rate_at_operation),
        money_csv_text(transfer.amount_base),
        transfer.note.clone(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        transfer.id.to_string(),
        transfer.from_wallet_id.to_string(),
        transfer.to_wallet_id.to_string(),
    ]
}

pub(crate) fn money_csv_text(value: f64) -> String {
    quantize_money_text(&value.to_string()).unwrap_or_else(|_| format!("{value:.2}"))
}

pub(crate) fn rate_csv_text(value: f64) -> String {
    quantize_rate_text(&value.to_string()).unwrap_or_else(|_| value.to_string())
}
