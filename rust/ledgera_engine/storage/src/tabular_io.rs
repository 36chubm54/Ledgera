//! CSV/XLSX import and export of operations and mandatory templates (legacy Python formats).

use crate::refusal::{unreadable_file, unsaved_file};
use crate::tkinter_backup::operations_at_rate_one;
use super::*;
use calamine::{Cell, Range, Xlsx, XlsxError, open_workbook};
use std::io;
use std::io::Read;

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
        let replaced_payments = ReplacedPayments::read(tx)?;
        let mut imported_payments = Vec::new();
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
                    let new_transfer_id = insert_import_transfer_in_tx(tx, transfer)?;
                    transfer_id_map.insert(transfer.logical_id, new_transfer_id);
                }
                ParsedOperationCsvRow::Record(record) => {
                    let record_id = insert_import_record_in_tx(tx, record, &record.note)?;
                    replace_record_tags_in_tx(tx, record_id, &record.tags, &preserved_tag_colors)?;
                    imported_records.push((record_id, record.note.clone()));
                    if record.record_type == "mandatory_expense" {
                        imported_payments.push(ImportedPayment {
                            record_id,
                            source_record_id: record.source_record_id,
                            looks: PaymentLooks {
                                date: record.date.clone(),
                                wallet_id: record.wallet_id,
                                amount_original_minor: record.amount_original_minor,
                                currency: record.currency.clone(),
                                category: record.category.clone(),
                                note: record.note.clone(),
                                period: record.period.clone().unwrap_or_default(),
                            },
                        });
                    }
                    if let Some(debt_id) = record.related_debt_id
                        && let Some(link) = &record.debt_link
                    {
                        debt_record_remaps.push(DebtRecordRemap {
                            old_record_id: link.replaced_record_id,
                            new_record_id: record_id,
                            debt_id,
                            kind: link.kind.clone(),
                            principal_paid_minor: debt_amount_of_record(
                                tx,
                                debt_id,
                                &record.currency,
                                record.amount_original_minor,
                                record.amount_base_minor,
                            )?,
                            payment_date: record.date.clone(),
                        });
                    }
                }
            }
        }

        replace_debt_linked_records_in_tx(tx, &debt_record_remaps)?;
        if let Some(replaced) = replaced_payments {
            replaced.link_imported(tx, imported_payments)?;
        }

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
    let conversion_rates = transfer_conversion_rates(conn)?;
    let received: HashMap<i64, &RecordRow> = records
        .iter()
        .filter(|record| record.record_type == "income")
        .filter_map(|record| Some((record.transfer_id?, record)))
        .collect();
    let mut exported_transfer_ids = HashSet::new();
    let mut rows = Vec::new();

    for record in &records {
        if let Some(transfer_id) = record.transfer_id {
            if exported_transfer_ids.insert(transfer_id)
                && let Some(transfer) = transfer_map.get(&transfer_id)
            {
                rows.push(operation_transfer_csv_row(
                    transfer,
                    received.get(&transfer_id).copied(),
                    conversion_rates.get(&transfer_id).map(String::as_str),
                ));
            }
            continue;
        }
        if record.record_type != "income"
            && record.record_type != "expense"
            && record.record_type != "mandatory_expense"
        {
            continue;
        }
        rows.push(operation_record_csv_row(record));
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
    .map_err(unsaved_file)?;
    for row in &rows {
        worksheet
            .append_row(row)
            .map_err(unsaved_file)?;
    }
    if let Err(error) = worksheet.save(path_text(&temp_path)?) {
        let _ = fs::remove_file(&temp_path);
        return Err(unsaved_file(error));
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
    .map_err(unsaved_file)?;
    for row in &rows {
        worksheet
            .append_row(row)
            .map_err(unsaved_file)?;
    }
    if let Err(error) = worksheet.save(path_text(&temp_path)?) {
        let _ = fs::remove_file(&temp_path);
        return Err(unsaved_file(error));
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

    write_unit::write_with(db_path, confirm_setup(), |tx| {
        tx.replaces_tables();
        tx.execute("DELETE FROM mandatory_expenses", [])
            .map_err(sqlite_err)?;
        reset_sqlite_sequence_to_max_id_in_tx(tx, "mandatory_expenses")?;
        for template in &plan.templates {
            insert_import_mandatory_template_in_tx(tx, template)?;
        }
        // The links went with the templates that were replaced.
        link_earlier_payments(tx)?;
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
                amount_original: money_minor_from_sql_row(row, 1, 2)?,
                currency: row.get(3)?,
                rate_at_operation: rate_value_from_sql_row(row, 4, 5)?,
                amount_base: money_minor_from_sql_row(row, 6, 7)?,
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
                format_money_export(minor_to_money_value(row.amount_original)),
                row.currency,
                format_rate_export(row.rate_at_operation),
                format_money_export(minor_to_money_value(row.amount_base)),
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

/// Excel keeps the workbook it shows open, and Windows then refuses to replace the file.
fn export_refusal(error: &std::io::Error) -> String {
    let in_use = cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33));
    if in_use || error.kind() == std::io::ErrorKind::PermissionDenied {
        "The file cannot be replaced: it is open in another program or protected".to_owned()
    } else {
        unsaved_file(error)
    }
}

#[cfg(not(windows))]
pub(crate) fn replace_export_file(temp_path: &Path, target_path: &Path) -> StorageResult<()> {
    fs::rename(temp_path, target_path).map_err(|error| export_refusal(&error))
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
        let error = export_refusal(&std::io::Error::last_os_error());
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

pub(crate) fn parse_operation_xlsx_import(
    conn: &Connection,
    path: &str,
) -> StorageResult<OperationCsvPlan> {
    let Some(rows) = read_xlsx_rows(path, MAX_OPERATION_CSV_FILE_SIZE, MAX_OPERATION_CSV_ROWS, "XLSX import")? else {
        return Ok(OperationCsvPlan::default());
    };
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
    let Some(rows) = read_xlsx_rows(path, MAX_MANDATORY_IMPORT_FILE_SIZE, MAX_MANDATORY_IMPORT_ROWS, "Mandatory XLSX import")? else {
        return Ok(empty_mandatory_import_plan());
    };
    parse_mandatory_tabular_import(conn, rows)
}

/// Gives a row the ledger's base currency at a rate of 1.
///
/// Changing the amount of a template in the Tkinter build sets `amount_base` and the rate but
/// leaves `amount_original`, and payments copy all three. That build counts and shows
/// `amount_base`, so it is the amount of such a row. Transfers never come from a template.
fn settle_edited_template_amounts(rows: &mut [(usize, HashMap<String, String>)], base_currency: &str) {
    let currency = |values: &HashMap<String, String>| csv_value(values, "currency").trim().to_uppercase();
    let rate = |values: &HashMap<String, String>| {
        parse_positive_rate(values, "rate_at_operation", "").ok().map(|(_, rate)| rate)
    };
    // The rate of 1 on the side of another currency means a file of a ledger with that base.
    // Such rows keep their rate, and the row parsers refuse them.
    let (base, other) = operations_at_rate_one(
        base_currency,
        rows.iter().filter_map(|(_, values)| Some((currency(values), rate(values)?))),
    );
    if other > 0 && other >= base {
        return;
    }
    for (_, values) in rows {
        if currency(values) == base_currency
            && csv_value(values, "type").trim().to_lowercase() != "transfer"
            && rate(values).is_some_and(|rate| rate != 1.0)
            && let Some(amount_base) = values.get("amount_base").cloned()
        {
            values.insert("amount_original".to_owned(), amount_base);
            values.insert("rate_at_operation".to_owned(), "1".to_owned());
        }
    }
}

fn require_base_rate_of_one(
    row_label: &str,
    base_currency: &str,
    currency: &str,
    rate: f64,
) -> StorageResult<()> {
    if currency == base_currency && rate != 1.0 {
        return Err(format!(
            "{row_label}: rate of {currency} is not 1, so this file is of a ledger with another base currency"
        ));
    }
    Ok(())
}

pub(crate) fn parse_mandatory_tabular_import(
    conn: &Connection,
    mut rows: Vec<(usize, HashMap<String, String>)>,
) -> StorageResult<MandatoryImportPlan> {
    let base_currency = base_currency_code_in_conn(conn)?;
    settle_edited_template_amounts(&mut rows, &base_currency);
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
    base_currency: &str,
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
    let note = note_csv_value(values);
    let period = csv_value(values, "period").trim().to_lowercase();
    validate_mandatory_period(&period)?;
    let currency = required_csv_value(values, "currency", row_label)?.to_uppercase();
    validate_currency_code(&currency)?;
    let (_amount_original_text, amount_original, amount_original_minor) =
        parse_abs_positive_money(values, "amount_original", row_label)?;
    let (_amount_base_text, amount_base, amount_base_minor) =
        parse_abs_positive_money(values, "amount_base", row_label)?;
    let (rate_text, rate) = parse_positive_rate(values, "rate_at_operation", row_label)?;
    require_base_rate_of_one(row_label, base_currency, &currency, rate)?;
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
    mut rows: Vec<(usize, HashMap<String, String>)>,
) -> StorageResult<OperationCsvPlan> {
    let base_currency = base_currency_code_in_conn(conn)?;
    settle_edited_template_amounts(&mut rows, &base_currency);
    // Operations of a deleted wallet stay in the journal and in its export.
    let wallet_ids = all_wallet_ids_in_conn(conn)?;
    let debt_ids = debt_ids_in_conn(conn)?;
    let aggregate_transfer_ids = valid_aggregate_transfer_ids(&rows, &base_currency, &wallet_ids);
    let mut plan = OperationCsvPlan::default();
    let mut logical_transfer_ids = HashSet::new();
    let mut debt_source_record_ids = HashSet::new();
    let mut debt_claims = DebtLinkClaims::default();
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
            &mut debt_claims,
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
    debt_claims: &mut DebtLinkClaims,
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
            .map_err(|error| format!("{row_label}: invalid period '{period_value}'\n{error}"))?;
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
    validate_ymd_date(&date)
        .map_err(|error| format!("{row_label}: invalid date '{date}'\n{error}"))?;
    let wallet_id = parse_required_positive_i64(values, "wallet_id", row_label)?;
    if !wallet_ids.contains(&wallet_id) {
        return Err(format!("{row_label}: wallet not found ({wallet_id})"));
    }
    let category = required_csv_value(values, "category", row_label)?;
    let note = note_csv_value(values);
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
    require_base_rate_of_one(row_label, base_currency, &currency, rate)?;
    let (related_debt_id, source_record_id) = if row_type != "mandatory_expense"
        && !values.contains_key("related_debt_id")
        && let Some((debt_id, record_id)) = debt_record_like_row(
            conn,
            debt_claims,
            &DebtRecordLooks {
                record_type: &row_type,
                date: &date,
                wallet_id,
                amount_original_minor,
                currency: &currency,
                category: &category,
                note: &note,
            },
        )? {
        (Some(debt_id), Some(record_id))
    } else {
        (related_debt_id, source_record_id)
    };
    let debt_link = match (related_debt_id, source_record_id) {
        (Some(debt_id), Some(record_id)) => Some(debt_link_of_import_row(
            conn,
            debt_claims,
            row_label,
            record_id,
            debt_id,
            &row_type,
            &date,
            debt_amount_of_record(
                conn,
                debt_id,
                &currency,
                amount_original_minor,
                amount_base_minor,
            )?,
        )?),
        _ => None,
    };
    Ok(ParsedOperationCsvRow::Record(ParsedOperationCsvRecord {
        source_record_id,
        related_debt_id,
        debt_link,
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

/// What a debt-linked record moves on its card, in the debt's currency: the original amount
/// when the record is in that currency, otherwise (a base-currency debt paid in another
/// currency) the base amount.
pub(crate) fn debt_amount_of_record(
    conn: &Connection,
    debt_id: i64,
    currency: &str,
    amount_original_minor: i64,
    amount_base_minor: i64,
) -> StorageResult<i64> {
    let debt_currency = conn
        .query_row("SELECT currency FROM debts WHERE id = ?1", [debt_id], |row| {
            row.get::<_, String>(0)
        })
        .optional()
        .map_err(sqlite_err)?;
    Ok(match debt_currency {
        Some(debt_currency) if debt_currency.trim().eq_ignore_ascii_case(currency.trim()) => {
            amount_original_minor
        }
        _ => amount_base_minor,
    })
}

/// Records and payments of the ledger that earlier rows of the file already stand for.
#[derive(Default)]
pub(crate) struct DebtLinkClaims {
    record_ids: HashSet<i64>,
    payment_ids: HashSet<i64>,
}

struct DebtRecordLooks<'a> {
    record_type: &'a str,
    date: &'a str,
    wallet_id: i64,
    amount_original_minor: i64,
    currency: &'a str,
    category: &'a str,
    note: &'a str,
}

/// The debt and the record of this ledger that a row repeats in everything it says. Only for
/// files without the column for debts, those of the Tkinter build: records of debts stay in
/// the ledger on import, so such a row used to be added beside its record, without the debt.
fn debt_record_like_row(
    conn: &Connection,
    claims: &DebtLinkClaims,
    row: &DebtRecordLooks<'_>,
) -> StorageResult<Option<(i64, i64)>> {
    let same: Vec<(i64, i64)> = conn
        .prepare_cached(
            "SELECT related_debt_id, id FROM records
             WHERE related_debt_id IS NOT NULL AND transfer_id IS NULL
               AND type = ?1 AND date = ?2 AND wallet_id = ?3 AND amount_original_minor = ?4
               AND UPPER(TRIM(currency)) = ?5 AND TRIM(category) = TRIM(?6)
               AND TRIM(COALESCE(note, '')) = TRIM(?7)
             ORDER BY id",
        )
        .map_err(sqlite_err)?
        .query_map(
            (
                row.record_type,
                row.date,
                row.wallet_id,
                row.amount_original_minor,
                row.currency,
                row.category,
                row.note,
            ),
            |found| Ok((found.get(0)?, found.get(1)?)),
        )
        .map_err(sqlite_err)?
        .collect::<Result<_, _>>()
        .map_err(sqlite_err)?;
    Ok(same.into_iter().find(|(_, id)| !claims.record_ids.contains(id)))
}

/// Finds what a debt-linked row stands for in this ledger.
///
/// A record of the same debt with the same type, date and amount is that row, whatever number it
/// has now; the row's `record_id` only decides between equal ones. A row without such a record is
/// a change or a deletion since the export, and [`validate_debt_linked_import_source_in_conn`]
/// decides on it.
#[allow(clippy::too_many_arguments)]
fn debt_link_of_import_row(
    conn: &Connection,
    claims: &mut DebtLinkClaims,
    row_label: &str,
    source_record_id: i64,
    debt_id: i64,
    record_type: &str,
    date: &str,
    amount_minor: i64,
) -> StorageResult<DebtLinkImport> {
    let validated = validate_debt_linked_import_source_in_conn(
        conn,
        row_label,
        source_record_id,
        debt_id,
        record_type,
        date,
        amount_minor,
    );
    let mut same = Vec::new();
    for (id, currency, original_minor, base_minor) in
        debt_records_for_import(conn, debt_id, record_type, date)?
    {
        if !claims.record_ids.contains(&id)
            && debt_amount_of_record(conn, debt_id, &currency, original_minor, base_minor)?
                == amount_minor
        {
            same.push(id);
        }
    }
    let replaced = same
        .iter()
        .copied()
        .find(|id| *id == source_record_id)
        .or_else(|| same.first().copied());
    let link = if let Some(record_id) = replaced {
        let kind = match debt_payment_rows_for_source_record(conn, debt_id, record_id)?.as_slice() {
            // A payment that lost its record takes this one; otherwise the record stays unlinked.
            [] => match validated {
                Ok(kind @ DebtLinkImportKind::RemapPayment { .. })
                    if record_id == source_record_id =>
                {
                    kind
                }
                _ => DebtLinkImportKind::Opening,
            },
            [payment] => DebtLinkImportKind::RemapPayment {
                payment_id: payment.0,
                previous_record_id: Some(record_id),
            },
            _ => validated?,
        };
        DebtLinkImport {
            kind,
            replaced_record_id: Some(record_id),
        }
    } else {
        DebtLinkImport {
            kind: validated?,
            replaced_record_id: debt_record_exists_for_import(conn, debt_id, source_record_id)?
                .then_some(source_record_id),
        }
    };
    let taken = link
        .replaced_record_id
        .is_some_and(|id| !claims.record_ids.insert(id))
        || matches!(&link.kind, DebtLinkImportKind::RemapPayment { payment_id, .. }
            if !claims.payment_ids.insert(*payment_id));
    if taken {
        return Err(format!(
            "{row_label}: duplicate debt-linked record_id {source_record_id}"
        ));
    }
    Ok(link)
}

/// Records of a debt with this type and date: id, currency, original and base amounts (minor).
fn debt_records_for_import(
    conn: &Connection,
    debt_id: i64,
    record_type: &str,
    date: &str,
) -> StorageResult<Vec<(i64, String, i64, i64)>> {
    conn.prepare(
        "SELECT id, currency, amount_original_minor, amount_base_minor
         FROM records
         WHERE related_debt_id = ?1 AND transfer_id IS NULL AND type = ?2 AND date = ?3
         ORDER BY id",
    )
    .map_err(sqlite_err)?
    .query_map((debt_id, record_type, date), |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    })
    .map_err(sqlite_err)?
    .collect::<Result<Vec<_>, _>>()
    .map_err(sqlite_err)
}

fn debt_record_exists_for_import(
    conn: &Connection,
    debt_id: i64,
    record_id: i64,
) -> StorageResult<bool> {
    conn.query_row(
        "SELECT 1 FROM records WHERE id = ?1 AND related_debt_id = ?2",
        (record_id, debt_id),
        |_row| Ok(()),
    )
    .optional()
    .map(|value| value.is_some())
    .map_err(sqlite_err)
}

pub(crate) fn validate_debt_linked_import_source_in_conn(
    conn: &Connection,
    row_label: &str,
    source_record_id: i64,
    debt_id: i64,
    imported_record_type: &str,
    imported_date: &str,
    imported_amount_minor: i64,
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
                    || imported_amount_minor != *principal_paid_minor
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
                && imported_amount_minor == total_amount_minor =>
            {
                Ok(DebtLinkImportKind::Opening)
            }
            [] if imported_record_type == expected_payment_type => {
                if let Some(payment) = matching_debt_payment_for_import(
                    conn,
                    debt_id,
                    expected_payment_operation,
                    imported_date,
                    imported_amount_minor,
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
                if imported_amount_minor > remaining_amount_minor {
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
                && imported_amount_minor == total_amount_minor
            {
                return Ok(DebtLinkImportKind::Opening);
            }
            if imported_record_type == expected_payment_type {
                if let Some(payment) = matching_debt_payment_for_import(
                    conn,
                    debt_id,
                    expected_payment_operation,
                    imported_date,
                    imported_amount_minor,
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
                || imported_amount_minor != *principal_paid_minor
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
    imported_amount_minor: i64,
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
                imported_amount_minor,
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

/// The note column is `description`, as in the Tkinter build; v3 files up to 3.0.0-beta.1 say `note`.
fn note_csv_value(values: &HashMap<String, String>) -> String {
    let description = csv_value(values, "description");
    if description.trim().is_empty() {
        csv_value(values, "note")
    } else {
        description
    }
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
    validate_ymd_date(&date)
        .map_err(|error| format!("{row_label}: invalid date '{date}'\n{error}"))?;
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
    let (_amount_text, amount, amount_minor) =
        parse_positive_money(values, "amount_original", row_label)?;
    let (_amount_base_text, _amount_base, amount_base_minor) =
        parse_positive_money(values, "amount_base", row_label)?;
    let (rate_text, rate) = parse_positive_rate(values, "rate_at_operation", row_label)?;
    validate_transfer_side(row_label, base_currency, &currency, amount_minor, amount_base_minor, rate)?;
    let target = parse_transfer_target(values, row_label, base_currency, rate)?;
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
        amount_base_minor,
        target,
        note: note_csv_value(values),
    })
}

/// One side of a transfer in the base currency is worth itself.
fn validate_transfer_side(
    row_label: &str,
    base_currency: &str,
    currency: &str,
    amount_minor: i64,
    amount_base_minor: i64,
    rate: f64,
) -> StorageResult<()> {
    if !currency.eq_ignore_ascii_case(base_currency) {
        return Ok(());
    }
    if amount_minor != amount_base_minor {
        return Err(format!(
            "{row_label}: base-currency transfer amount_base must equal amount_original"
        ));
    }
    if (rate - 1.0).abs() > f64::EPSILON {
        return Err(format!(
            "{row_label}: base-currency transfer rate must be 1"
        ));
    }
    Ok(())
}

/// The receiving side of a currency transfer, or `None` when the row does not carry one:
/// then both wallets move the same amount, as every transfer of the Tkinter build does.
fn parse_transfer_target(
    values: &HashMap<String, String>,
    row_label: &str,
    base_currency: &str,
    source_rate: f64,
) -> StorageResult<Option<ParsedTransferTarget>> {
    if ["target_amount", "target_currency", "target_rate", "target_amount_base"]
        .iter()
        .all(|key| csv_value(values, key).trim().is_empty())
    {
        return Ok(None);
    }
    let currency = required_csv_value(values, "target_currency", row_label)?.to_uppercase();
    validate_currency_code(&currency)?;
    let (_text, amount, amount_minor) = parse_positive_money(values, "target_amount", row_label)?;
    let (_text, _value, amount_base_minor) =
        parse_positive_money(values, "target_amount_base", row_label)?;
    let (rate_text, rate) = parse_positive_rate(values, "target_rate", row_label)?;
    validate_transfer_side(row_label, base_currency, &currency, amount_minor, amount_base_minor, rate)?;
    let conversion = csv_value(values, "conversion_rate");
    let conversion_rate_text = if conversion.trim().is_empty() {
        format_rate_text(source_rate / rate)
    } else {
        conversion
    };
    let conversion_rate_text = normalize_currency_rate_text(&conversion_rate_text)
        .map_err(|error| format!("{row_label}: invalid conversion_rate\n{error}"))?;
    Ok(Some(ParsedTransferTarget {
        amount,
        amount_minor,
        currency,
        rate_text,
        rate,
        amount_base_minor,
        conversion_rate_text,
    }))
}

/// Line number in the file and the values by header.
type SheetRows = Vec<(usize, HashMap<String, String>)>;

/// Cells of the used area, empty ones included: room for every row limit with columns to spare.
const MAX_XLSX_CELLS: u64 = 5_000_000;
/// All parts of the workbook unpacked: a small file can hold gigabytes of repeated text.
const MAX_XLSX_UNPACKED_BYTES: u64 = 256 * 1024 * 1024;

/// The first sheet as rows keyed by its header, `None` when it is empty. The limits are checked
/// before memory is taken: two cells in far corners make a huge table out of a tiny file.
fn read_xlsx_rows(
    path: &str,
    max_file_size: u64,
    max_rows: usize,
    label: &str,
) -> StorageResult<Option<SheetRows>> {
    let file_size = fs::metadata(path).map_err(unreadable_file)?.len();
    if file_size > max_file_size {
        return Err(format!("{label} file is too large: {file_size} bytes"));
    }
    check_xlsx_unpacked_size(path, MAX_XLSX_UNPACKED_BYTES, label)?;
    let mut workbook: Xlsx<_> = open_workbook(path).map_err(|error: XlsxError| unreadable_file(error))?;
    let Some(sheet_name) = workbook.sheet_names().first().cloned() else {
        return Ok(None);
    };
    let range = read_xlsx_range(&mut workbook, &sheet_name, max_rows, label)?;
    let mut rows = range.rows();
    let Some(header_row) = rows.next() else {
        return Ok(None);
    };
    let headers = header_row
        .iter()
        .map(xlsx_cell_to_string)
        .map(|value| normalize_tabular_key(&value))
        .collect::<Vec<_>>();
    Ok(Some(
        rows.enumerate()
            .map(|(index, row)| (index + 2, xlsx_row_values(&headers, row)))
            .collect(),
    ))
}

/// Unpacks every part once without keeping it: the sizes written in the file may lie.
fn check_xlsx_unpacked_size(path: &str, limit: u64, label: &str) -> StorageResult<()> {
    let file = fs::File::open(path).map_err(unreadable_file)?;
    let mut archive =
        zip::ZipArchive::new(io::BufReader::new(file)).map_err(unreadable_file)?;
    let mut left = limit;
    for index in 0..archive.len() {
        let part = archive.by_index(index).map_err(unreadable_file)?;
        let size = io::copy(&mut part.take(left + 1), &mut io::sink())
            .map_err(unreadable_file)?;
        left = left
            .checked_sub(size)
            .ok_or_else(|| format!("{label} file is too large when unpacked"))?;
    }
    Ok(())
}

fn read_xlsx_range<RS: io::Read + io::Seek>(
    workbook: &mut Xlsx<RS>,
    sheet_name: &str,
    max_rows: usize,
    label: &str,
) -> StorageResult<Range<Data>> {
    let mut reader = workbook
        .worksheet_cells_reader(sheet_name)
        .map_err(unreadable_file)?;
    let mut cells = Vec::new();
    let (mut first, mut last) = ((u32::MAX, u32::MAX), (0, 0));
    while let Some(cell) = reader.next_cell().map_err(unreadable_file)? {
        let value = Data::from(cell.get_value().clone());
        if value == Data::Empty {
            continue;
        }
        let (row, column) = cell.get_position();
        first = (first.0.min(row), first.1.min(column));
        last = (last.0.max(row), last.1.max(column));
        // The first row is the header.
        let rows = u64::from(last.0 - first.0);
        if rows > max_rows as u64 {
            return Err(format!("{label} exceeded row limit ({max_rows})"));
        }
        let area = (rows + 1) * (u64::from(last.1 - first.1) + 1);
        if area.max(cells.len() as u64 + 1) > MAX_XLSX_CELLS {
            return Err(format!("{label} exceeded cell limit ({MAX_XLSX_CELLS})"));
        }
        cells.push(Cell::new((row, column), value));
    }
    cells.sort_by_key(Cell::get_position);
    Range::from_sparse(cells).map_err(unreadable_file)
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
    let text = quantize_money_text(&raw).map_err(|error| format!("{row_label}: invalid {key}\n{error}"))?;
    let minor = to_minor_units(&text).map_err(|error| format!("{row_label}: invalid {key}\n{error}"))?;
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
    let text = quantize_money_text(&raw).map_err(|error| format!("{row_label}: invalid {key}\n{error}"))?;
    let minor = to_minor_units(&text).map_err(|error| format!("{row_label}: invalid {key}\n{error}"))?;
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
    let text = quantize_rate_text(&raw).map_err(|error| format!("{row_label}: invalid {key}\n{error}"))?;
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
    wallet_ids_of(conn, "SELECT id FROM wallets WHERE is_active = 1")
}

pub(crate) fn all_wallet_ids_in_conn(conn: &Connection) -> StorageResult<HashSet<i64>> {
    wallet_ids_of(conn, "SELECT id FROM wallets")
}

fn wallet_ids_of(conn: &Connection, query: &str) -> StorageResult<HashSet<i64>> {
    let mut stmt = conn.prepare(query).map_err(sqlite_err)?;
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

/// The transfer with its expense and income records.
fn insert_import_transfer_in_tx(
    tx: &rusqlite::Transaction<'_>,
    transfer: &ParsedOperationCsvTransfer,
) -> StorageResult<i64> {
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
            transfer.amount_base_minor as f64 / 100.0,
            transfer.amount_base_minor,
            transfer.note.as_str(),
        ),
    )
    .map_err(sqlite_err)?;
    let transfer_id = tx.last_insert_rowid();
    insert_transfer_record_in_tx(
        tx,
        "expense",
        &transfer.date,
        transfer.from_wallet_id,
        Some(transfer_id),
        transfer.amount,
        transfer.amount_minor,
        &transfer.currency,
        transfer.rate,
        &transfer.rate_text,
        transfer.amount_base_minor,
        "Transfer",
        &transfer.note,
    )?;
    let Some(target) = &transfer.target else {
        insert_transfer_record_in_tx(
            tx,
            "income",
            &transfer.date,
            transfer.to_wallet_id,
            Some(transfer_id),
            transfer.amount,
            transfer.amount_minor,
            &transfer.currency,
            transfer.rate,
            &transfer.rate_text,
            transfer.amount_base_minor,
            "Transfer",
            &transfer.note,
        )?;
        return Ok(transfer_id);
    };
    ensure_transfer_currency_columns(tx)?;
    tx.execute(
        "UPDATE transfers
         SET source_amount_original = amount_original,
             source_amount_original_minor = amount_original_minor,
             source_currency = currency,
             target_amount_original = ?1,
             target_amount_original_minor = ?2,
             target_currency = ?3,
             conversion_rate = ?4,
             conversion_rate_text = ?5
         WHERE id = ?6",
        (
            target.amount,
            target.amount_minor,
            target.currency.as_str(),
            rate_text_value(&target.conversion_rate_text)?,
            target.conversion_rate_text.as_str(),
            transfer_id,
        ),
    )
    .map_err(sqlite_err)?;
    insert_transfer_record_in_tx(
        tx,
        "income",
        &transfer.date,
        transfer.to_wallet_id,
        Some(transfer_id),
        target.amount,
        target.amount_minor,
        &target.currency,
        target.rate,
        &target.rate_text,
        target.amount_base_minor,
        "Transfer",
        &transfer.note,
    )?;
    Ok(transfer_id)
}

/// The conversion rate of each currency transfer. Ledgers without one may lack the column.
fn transfer_conversion_rates(conn: &Connection) -> StorageResult<HashMap<i64, String>> {
    if !table_columns_for_connection(conn, "transfers")?
        .iter()
        .any(|column| column == "conversion_rate_text")
    {
        return Ok(HashMap::new());
    }
    let mut stmt = conn
        .prepare("SELECT id, conversion_rate_text FROM transfers WHERE conversion_rate_text IS NOT NULL")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(sqlite_err)?;
    rows.collect::<Result<_, _>>().map_err(sqlite_err)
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
                amount_original: money_minor_from_sql_row(row, 4, 5)?,
                currency: row.get(6)?,
                rate_at_operation: rate_value_from_sql_row(row, 7, 8)?,
                amount_base: money_minor_from_sql_row(row, 9, 10)?,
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
        money_csv_text(minor_to_money_value(record.amount_original)),
        record.currency.clone(),
        rate_csv_text(record.rate_at_operation),
        money_csv_text(minor_to_money_value(record.amount_base)),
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
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
    ]
}

/// `received` is the income record of the transfer. Its columns stay empty when it repeats the
/// expense side, so a file without currency transfers reads the same as one of the Tkinter build.
pub(crate) fn operation_transfer_csv_row(
    transfer: &TransferRow,
    received: Option<&RecordRow>,
    conversion_rate: Option<&str>,
) -> Vec<String> {
    let target = received
        .filter(|record| {
            record.currency != transfer.currency
                || record.amount_original != transfer.amount_original
                || record.amount_base != transfer.amount_base
        })
        .map_or_else(
            || vec![String::new(); 5],
            |record| {
                vec![
                    money_csv_text(minor_to_money_value(record.amount_original)),
                    record.currency.clone(),
                    rate_csv_text(record.rate_at_operation),
                    money_csv_text(minor_to_money_value(record.amount_base)),
                    conversion_rate.unwrap_or_default().to_owned(),
                ]
            },
        );
    let mut row = vec![
        transfer.date.clone(),
        "transfer".to_owned(),
        String::new(),
        "Transfer".to_owned(),
        money_csv_text(minor_to_money_value(transfer.amount_original)),
        transfer.currency.clone(),
        rate_csv_text(transfer.rate_at_operation),
        money_csv_text(minor_to_money_value(transfer.amount_base)),
        transfer.note.clone(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        transfer.id.to_string(),
        transfer.from_wallet_id.to_string(),
        transfer.to_wallet_id.to_string(),
    ];
    row.extend(target);
    row
}

pub(crate) fn money_csv_text(value: f64) -> String {
    quantize_money_text(&value.to_string()).unwrap_or_else(|_| format!("{value:.2}"))
}

pub(crate) fn rate_csv_text(value: f64) -> String {
    quantize_rate_text(&value.to_string()).unwrap_or_else(|_| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;
    use rusqlite::Connection;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn import_export_mandatory_csv_replaces_templates_and_normalizes_ids() {
        let db_path = create_balance_test_db();
        let path = temp_test_path("ledgera_mandatory_import", "csv");
        fs::write(
            &path,
            "type,date,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,period\n\
mandatory_expense,2026-03-01,1,Rent,-100,KZT,1,100,,monthly\n\
mandatory_expense,,2,Phone,25,KZT,1,25,Mobile,weekly\n",
        )
        .unwrap();

        let preview = preview_import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(preview.imported, 2);
        assert!(preview.errors.is_empty());
        assert_eq!(mandatory_expense_rows(&db_path).unwrap().len(), 1);

        let result = import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(result.imported, 2);
        let templates = mandatory_expense_rows(&db_path).unwrap();
        assert_eq!(
            templates.iter().map(|row| row.id).collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert_eq!(templates[0].note, "Rent");
        assert!(templates[0].auto_pay);
        assert_eq!(templates[0].amount_base, 10000);
        assert!(!templates[1].auto_pay);

        let export_path = temp_test_path("ledgera_mandatory_export", "csv");
        let export = export_mandatory_csv(&db_path, export_path.to_str().unwrap()).unwrap();
        assert_eq!(export.exported_rows, 2);
        let exported = fs::read_to_string(&export_path).unwrap();
        assert!(exported.starts_with(
            "type,date,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,description,period"
        ));
        assert!(
            exported
                .contains("mandatory_expense,2026-03-01,1,Rent,100.00,KZT,1,100.00,Rent,monthly")
        );

        let _ = fs::remove_file(path);
        let _ = fs::remove_file(export_path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_export_mandatory_xlsx_uses_python_style_sheet() {
        let db_path = create_balance_test_db();
        let import_path = temp_test_path("ledgera_mandatory_import", "xlsx");
        write_mandatory_xlsx_fixture(
            &import_path,
            &[
                vec![
                    "mandatory_expense",
                    "2026-04-01",
                    "1",
                    "Utilities",
                    "50",
                    "KZT",
                    "1",
                    "50",
                    "Internet",
                    "monthly",
                ],
                vec![
                    "mandatory_expense",
                    "",
                    "2",
                    "Gym",
                    "30",
                    "KZT",
                    "1",
                    "30",
                    "Membership",
                    "yearly",
                ],
            ],
        );

        let preview =
            preview_import_mandatory_xlsx(&db_path, import_path.to_str().unwrap()).unwrap();
        assert_eq!(preview.imported, 2);
        import_mandatory_xlsx(&db_path, import_path.to_str().unwrap()).unwrap();
        let templates = mandatory_expense_rows(&db_path).unwrap();
        assert_eq!(templates.len(), 2);
        assert_eq!(templates[0].category, "Utilities");
        assert_eq!(templates[1].period, "yearly");

        let export_path = temp_test_path("ledgera_mandatory_export", "xlsx");
        let export = export_mandatory_xlsx(&db_path, export_path.to_str().unwrap()).unwrap();
        assert_eq!(export.exported_rows, 2);
        let sheet_xml = xlsx_entry_text(&export_path, "xl/worksheets/sheet1.xml");
        assert!(sheet_xml.contains("<sheetViews><sheetView"));
        assert!(sheet_xml.contains("<pane ySplit=\"1\" topLeftCell=\"A2\""));
        assert!(sheet_xml.contains("<autoFilter ref=\"A1:J3\""));
        let styles_xml = xlsx_entry_text(&export_path, "xl/styles.xml");
        assert!(styles_xml.contains("1F4E78"));
        assert!(styles_xml.contains("#,##0.00"));

        let _ = fs::remove_file(import_path);
        let _ = fs::remove_file(export_path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_mandatory_rejects_invalid_rows_without_replacing_existing_templates() {
        let db_path = create_balance_test_db();
        let path = temp_test_path("ledgera_mandatory_invalid", "csv");
        fs::write(
            &path,
            "type,date,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,period\n\
mandatory_expense,2026-02-30,1,Rent,100,KZT,1,100,Rent,monthly\n\
mandatory_expense,,99,Phone,25,KZT,1,25,Mobile,weekly\n\
expense,,1,Food,10,KZT,1,10,Wrong,monthly\n",
        )
        .unwrap();

        let preview = preview_import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 3);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("Date day"))
        );
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("wallet not found"))
        );
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("unsupported type"))
        );
        let before = mandatory_expense_rows(&db_path).unwrap();
        let error = import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("Mandatory import contains validation errors"));
        assert_eq!(mandatory_expense_rows(&db_path).unwrap(), before);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_mandatory_rejects_empty_files_without_replacing_existing_templates() {
        let db_path = create_balance_test_db();
        let path = temp_test_path("ledgera_mandatory_empty", "csv");
        fs::write(
            &path,
            "type,date,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,period\n",
        )
        .unwrap();

        let before = mandatory_expense_rows(&db_path).unwrap();
        let preview = preview_import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 0);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("Mandatory import contains no templates"))
        );

        let error = import_mandatory_csv(&db_path, path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("Mandatory import contains no templates"));
        assert_eq!(mandatory_expense_rows(&db_path).unwrap(), before);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_export_records_csv_writes_operations_owned_rows_and_aggregate_transfer() {
        let db_path = create_balance_test_db();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_export_{}.csv",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(&path, "stale export").unwrap();

        let result = export_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.exported_rows, 4);
        let contents = fs::read_to_string(&path).unwrap();
        assert!(!contents.contains("stale export"));
        assert!(contents.contains("date,type,wallet_id,category"));
        assert_eq!(contents.matches(",transfer,").count(), 1);
        assert!(contents.contains("Move to card"));
        assert!(contents.contains("mandatory_expense"));
        assert!(contents.contains("2026-01-03,mandatory_expense,2,Rent"));
        assert!(contents.contains("Monthly,,monthly,3"));

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_export_records_csv_round_trips_debt_linked_rows() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt opening");
        drop(conn);

        let path = temp_test_path("ledgera_ops_export_debt", "csv");
        export_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        let contents = fs::read_to_string(&path).unwrap();
        assert!(contents.contains("record_id,related_debt_id,transfer_id"));
        assert!(contents.contains("Debt opening"));
        assert!(contents.contains(",6,1,,,"));

        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.imported, 5);
        assert_eq!(result.skipped, 0);
        let records = record_list_rows(&db_path).unwrap();
        let debt_records: Vec<_> = records
            .iter()
            .filter(|record| record.related_debt_id == Some(1))
            .collect();
        assert_eq!(debt_records.len(), 1);
        assert_eq!(debt_records[0].note, "Debt opening");
        let payment_record_id: i64 = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT record_id FROM debt_payments WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(payment_record_id, debt_records[0].id);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_remaps_debt_payment_by_semantics_when_record_id_drifted() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, related_debt_id,
                amount_original, amount_original_minor, currency,
                rate_at_operation, rate_at_operation_text,
                amount_base, amount_base_minor, category, note
             )
             VALUES (
                8, 'expense', '2026-01-06', 1, 1,
                50.0, 5000, 'KZT', 1.0, '1.000000',
                50.0, 5000, 'Debt payment', 'Repay Alex'
             )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO debt_payments (
                id, debt_id, record_id, operation_type,
                principal_paid_minor, is_write_off, payment_date
             )
             VALUES (1, 1, 99, 'debt_repay', 5000, 0, '2026-01-06')",
            [],
        )
        .unwrap();
        drop(conn);
        let path = temp_test_path("ledgera_ops_import_drifted_debt_payment", "csv");
        fs::write(
            &path,
            concat!(
                "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,record_id,related_debt_id,transfer_id,from_wallet_id,to_wallet_id\n",
                "2026-01-06,expense,1,Debt payment,50,KZT,1,50,Repay Alex,,,8,1,,,\n"
            ),
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(preview.skipped, 0);
        assert!(!preview.blocking_errors);
        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.imported, 1);
        let conn = Connection::open(&db_path).unwrap();
        let payment_record_id: i64 = conn
            .query_row(
                "SELECT record_id FROM debt_payments WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let linked_record: (String, i64) = conn
            .query_row(
                "SELECT note, related_debt_id FROM records WHERE id = ?1",
                [payment_record_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(linked_record, ("Repay Alex".to_owned(), 1));

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_leaves_a_payment_on_its_own_record_beside_an_equal_one() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, related_debt_id,
                amount_original, amount_original_minor, currency,
                rate_at_operation, rate_at_operation_text,
                amount_base, amount_base_minor, category, note
             )
             VALUES (
                7, 'expense', '2026-01-06', 1, 1,
                50.0, 5000, 'KZT', 1.0, '1.000000',
                50.0, 5000, 'Debt payment', 'Existing repay'
             )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, related_debt_id,
                amount_original, amount_original_minor, currency,
                rate_at_operation, rate_at_operation_text,
                amount_base, amount_base_minor, category, note
             )
             VALUES (
                8, 'expense', '2026-01-06', 1, 1,
                50.0, 5000, 'KZT', 1.0, '1.000000',
                50.0, 5000, 'Debt payment', 'Imported repay'
             )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO debt_payments (
                id, debt_id, record_id, operation_type,
                principal_paid_minor, is_write_off, payment_date
             )
             VALUES (1, 1, 7, 'debt_repay', 5000, 0, '2026-01-06')",
            [],
        )
        .unwrap();
        drop(conn);
        let path = temp_test_path("ledgera_ops_import_existing_other_debt_payment", "csv");
        fs::write(
            &path,
            concat!(
                "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,record_id,related_debt_id,transfer_id,from_wallet_id,to_wallet_id\n",
                "2026-01-06,expense,1,Debt payment,50,KZT,1,50,Imported repay,,,8,1,,,\n"
            ),
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert!(!preview.blocking_errors);
        import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        let payment_note: String = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT note FROM records JOIN debt_payments ON record_id = records.id",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(payment_note, "Existing repay");

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_keeps_a_debt_record_without_a_payment_unlinked() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, related_debt_id,
                amount_original, amount_original_minor, currency,
                rate_at_operation, rate_at_operation_text,
                amount_base, amount_base_minor, category, note
             )
             VALUES (
                8, 'expense', '2026-01-06', 1, 1,
                50.0, 5000, 'KZT', 1.0, '1.000000',
                50.0, 5000, 'Debt payment', 'Orphan repay'
             )",
            [],
        )
        .unwrap();
        drop(conn);
        let path = temp_test_path("ledgera_ops_import_orphan_debt_payment", "csv");
        fs::write(
            &path,
            concat!(
                "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,record_id,related_debt_id,transfer_id,from_wallet_id,to_wallet_id\n",
                "2026-01-06,expense,1,Debt payment,50,KZT,1,50,Orphan repay,,,8,1,,,\n"
            ),
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert!(!preview.blocking_errors);
        import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        let payment_count: i64 = Connection::open(&db_path)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM debt_payments", [], |row| row.get(0))
            .unwrap();
        assert_eq!(payment_count, 0);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_export_records_csv_round_trips_debt_opening_rows_without_history() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_opening_record(&conn, 1, 6, "Debt opening");
        drop(conn);

        let path = temp_test_path("ledgera_ops_export_debt_opening", "csv");
        export_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        let contents = fs::read_to_string(&path).unwrap();
        assert!(contents.contains("Debt opening"));
        assert!(contents.contains(",6,1,,,"));

        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.imported, 5);
        assert_eq!(result.skipped, 0);
        let records = record_list_rows(&db_path).unwrap();
        let debt_records: Vec<_> = records
            .iter()
            .filter(|record| record.related_debt_id == Some(1))
            .collect();
        assert_eq!(debt_records.len(), 1);
        assert_eq!(debt_records[0].note, "Debt opening");
        let payment_count: i64 = Connection::open(&db_path)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM debt_payments", [], |row| row.get(0))
            .unwrap();
        assert_eq!(payment_count, 0);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    /// Every debt-linked record with its payment, by content.
    fn debt_links(db_path: &str) -> Vec<(String, String, String, Option<i64>)> {
        let conn = Connection::open(db_path).unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT r.type, r.date, r.note, p.id FROM records r
                 LEFT JOIN debt_payments p ON p.record_id = r.id
                 WHERE r.related_debt_id IS NOT NULL ORDER BY r.date, r.note",
            )
            .unwrap();
        stmt.query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
    }

    #[test]
    fn debt_rows_find_their_records_after_the_numbers_moved() {
        for moved in [1, -1] {
            let db_path = create_balance_test_db();
            let conn = Connection::open(&db_path).unwrap();
            insert_test_debt(&conn, 1, "Alex");
            conn.execute_batch(
                "UPDATE debts SET total_amount_minor = 30000, remaining_amount_minor = 20000,
                        created_at = '2026-01-05' WHERE id = 1;
                 INSERT INTO records (id, type, date, wallet_id, related_debt_id, amount_original,
                        amount_original_minor, currency, rate_at_operation, rate_at_operation_text,
                        amount_base, amount_base_minor, category, note)
                 VALUES (20, 'income', '2026-01-05', 1, 1, 300.0, 30000, 'KZT', 1.0, '1.000000', 300.0, 30000, 'Debt', 'Opening'),
                        (21, 'expense', '2026-01-06', 1, 1, 50.0, 5000, 'KZT', 1.0, '1.000000', 50.0, 5000, 'Debt payment', 'First'),
                        (22, 'expense', '2026-01-06', 1, 1, 50.0, 5000, 'KZT', 1.0, '1.000000', 50.0, 5000, 'Debt payment', 'Second');
                 INSERT INTO debt_payments (id, debt_id, record_id, operation_type, principal_paid_minor, is_write_off, payment_date)
                 VALUES (1, 1, 21, 'debt_repay', 5000, 0, '2026-01-06'),
                        (2, 1, 22, 'debt_repay', 5000, 0, '2026-01-06');",
            )
            .unwrap();
            let path = temp_test_path("ledgera_ops_import_moved", "csv");
            export_records_csv(&db_path, path.to_str().unwrap()).unwrap();
            let exported = debt_links(&db_path);
            // What renumbering by date does to the three records.
            conn.execute_batch(&format!(
                "PRAGMA foreign_keys = OFF;
                 UPDATE records SET id = id + 100 WHERE id >= 20;
                 UPDATE debt_payments SET record_id = record_id + 100;
                 UPDATE records SET id = id - 100 + ({moved}) WHERE id >= 120;
                 UPDATE debt_payments SET record_id = record_id - 100 + ({moved});"
            ))
            .unwrap();
            drop(conn);

            let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

            assert_eq!(result.errors, Vec::<String>::new());
            let content = |links: &[(String, String, String, Option<i64>)]| {
                links
                    .iter()
                    .map(|link| (link.0.clone(), link.1.clone(), link.2.clone(), link.3.is_some()))
                    .collect::<Vec<_>>()
            };
            let imported = debt_links(&db_path);
            assert_eq!(content(&imported), content(&exported), "moved by {moved}");
            let payments: HashSet<_> = imported.iter().filter_map(|link| link.3).collect();
            assert_eq!(payments, HashSet::from([1, 2]));

            let _ = fs::remove_file(path);
            remove_test_db(&db_path);
        }
    }

    #[test]
    fn operations_of_a_deleted_wallet_survive_a_round_trip() {
        let db_path = create_balance_test_db();
        let path = temp_test_path("ledgera_ops_import_deleted_wallet", "csv");
        let journal = |db_path: &str| {
            record_list_rows(db_path)
                .unwrap()
                .into_iter()
                .map(|record| (record.date, record.wallet_id, format!("{:.2}", record.amount_base)))
                .collect::<Vec<_>>()
        };
        Connection::open(&db_path)
            .unwrap()
            .execute("UPDATE wallets SET is_active = 0 WHERE id = 2", [])
            .unwrap();
        let mut before = journal(&db_path);
        assert!(before.iter().any(|record| record.1 == 2));
        export_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.skipped, 0);
        let mut after = journal(&db_path);
        before.sort();
        after.sort();
        assert_eq!(after, before);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_export_records_csv_round_trips_mandatory_expense_rows() {
        let db_path = create_balance_test_db();
        let path = temp_test_path("ledgera_ops_export_mandatory", "csv");
        export_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        let contents = fs::read_to_string(&path).unwrap();
        assert!(contents.contains("mandatory_expense"));
        assert!(contents.contains(",mandatory_expense,2,Rent"));
        assert!(contents.contains("Monthly,,monthly,3"));

        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.imported, 4);
        assert_eq!(result.skipped, 0);
        let records = record_list_rows(&db_path).unwrap();
        let mandatory_rows: Vec<_> = records
            .iter()
            .filter(|record| record.record_type == "mandatory_expense")
            .collect();
        assert_eq!(mandatory_rows.len(), 1);
        assert_eq!(mandatory_rows[0].period.as_deref(), Some("monthly"));
        assert_eq!(mandatory_rows[0].category, "Rent");

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_invalid_mandatory_expense_rows() {
        let db_path = create_balance_test_db();
        let path = temp_test_path("ledgera_ops_import_invalid_mandatory", "csv");
        write_csv_rows(
            path.to_str().unwrap(),
            &OPERATION_TABULAR_HEADERS[..16],
            &[
                vec![
                    "2026-01-05".to_owned(),
                    "mandatory_expense".to_owned(),
                    "1".to_owned(),
                    "Rent".to_owned(),
                    "100.00".to_owned(),
                    "KZT".to_owned(),
                    "1".to_owned(),
                    "100.00".to_owned(),
                    "Rent".to_owned(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                ],
                vec![
                    "2026-01-05".to_owned(),
                    "mandatory_expense".to_owned(),
                    "1".to_owned(),
                    "Rent".to_owned(),
                    "100.00".to_owned(),
                    "KZT".to_owned(),
                    "1".to_owned(),
                    "100.00".to_owned(),
                    "Rent".to_owned(),
                    String::new(),
                    "quarterly".to_owned(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                ],
                vec![
                    "2026-01-05".to_owned(),
                    "mandatory_expense".to_owned(),
                    "1".to_owned(),
                    "Rent".to_owned(),
                    "100.00".to_owned(),
                    "KZT".to_owned(),
                    "1".to_owned(),
                    "100.00".to_owned(),
                    "Rent".to_owned(),
                    String::new(),
                    "monthly".to_owned(),
                    String::new(),
                    "1".to_owned(),
                    String::new(),
                    String::new(),
                    String::new(),
                ],
                vec![
                    "2026-01-05".to_owned(),
                    "income".to_owned(),
                    "1".to_owned(),
                    "Salary".to_owned(),
                    "100.00".to_owned(),
                    "KZT".to_owned(),
                    "1".to_owned(),
                    "100.00".to_owned(),
                    "Salary".to_owned(),
                    String::new(),
                    "monthly".to_owned(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                ],
            ],
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 4);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("mandatory_expense requires period"))
        );
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("Invalid mandatory period"))
        );
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("mandatory_expense rows cannot be debt-linked"))
        );
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("period is only supported for mandatory_expense rows"))
        );
        let before = record_list_rows(&db_path).unwrap();
        let error = import_records_csv(&db_path, path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("Operations import contains validation errors"));
        assert_eq!(record_list_rows(&db_path).unwrap(), before);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_debt_linked_row_without_record_id() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_opening_record(&conn, 1, 6, "Debt opening");
        drop(conn);
        let path = temp_test_path("ledgera_ops_import_debt_missing_record", "csv");
        write_csv_rows(
            path.to_str().unwrap(),
            &OPERATION_TABULAR_HEADERS[..16],
            &[vec![
                "2026-01-05".to_owned(),
                "income".to_owned(),
                "1".to_owned(),
                "Debt".to_owned(),
                "100.00".to_owned(),
                "KZT".to_owned(),
                "1".to_owned(),
                "100.00".to_owned(),
                "Debt opening".to_owned(),
                String::new(),
                String::new(),
                String::new(),
                "1".to_owned(),
                String::new(),
                String::new(),
                String::new(),
            ]],
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 1);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("debt-linked rows require record_id"))
        );

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_debt_linked_row_for_missing_debt() {
        let db_path = create_balance_test_db();
        let path = temp_test_path("ledgera_ops_import_debt_missing_debt", "csv");
        write_csv_rows(
            path.to_str().unwrap(),
            &OPERATION_TABULAR_HEADERS[..16],
            &[vec![
                "2026-01-05".to_owned(),
                "income".to_owned(),
                "1".to_owned(),
                "Debt".to_owned(),
                "100.00".to_owned(),
                "KZT".to_owned(),
                "1".to_owned(),
                "100.00".to_owned(),
                "Missing debt".to_owned(),
                String::new(),
                String::new(),
                "6".to_owned(),
                "99".to_owned(),
                String::new(),
                String::new(),
                String::new(),
            ]],
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 1);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("debt not found"))
        );
        let error = import_records_csv(&db_path, path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("Operations import contains validation errors"));

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_duplicate_debt_linked_record_id() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_opening_record(&conn, 1, 6, "Debt opening");
        drop(conn);
        let path = temp_test_path("ledgera_ops_import_debt_duplicate_record", "csv");
        let row = vec![
            "2026-01-05".to_owned(),
            "income".to_owned(),
            "1".to_owned(),
            "Debt".to_owned(),
            "100.00".to_owned(),
            "KZT".to_owned(),
            "1".to_owned(),
            "100.00".to_owned(),
            "Debt opening".to_owned(),
            String::new(),
            String::new(),
            "6".to_owned(),
            "1".to_owned(),
            String::new(),
            String::new(),
            String::new(),
        ];
        write_csv_rows(
            path.to_str().unwrap(),
            &OPERATION_TABULAR_HEADERS[..16],
            &[row.clone(), row],
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 1);
        assert_eq!(preview.skipped, 1);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("duplicate debt-linked record_id 6"))
        );

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_debt_payment_remap_to_wrong_debt() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt(&conn, 2, "Blair");
        insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt opening");
        drop(conn);
        let path = temp_test_path("ledgera_ops_import_debt_wrong_remap", "csv");
        write_csv_rows(
            path.to_str().unwrap(),
            &OPERATION_TABULAR_HEADERS[..16],
            &[vec![
                "2026-01-05".to_owned(),
                "income".to_owned(),
                "1".to_owned(),
                "Debt".to_owned(),
                "100.00".to_owned(),
                "KZT".to_owned(),
                "1".to_owned(),
                "100.00".to_owned(),
                "Wrong debt".to_owned(),
                String::new(),
                String::new(),
                "6".to_owned(),
                "2".to_owned(),
                String::new(),
                String::new(),
                String::new(),
            ]],
        )
        .unwrap();

        let error = import_records_csv(&db_path, path.to_str().unwrap()).unwrap_err();

        assert!(error.contains("does not belong to debt 2"));
        let conn = Connection::open(&db_path).unwrap();
        let payment_record_id: i64 = conn
            .query_row(
                "SELECT record_id FROM debt_payments WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(payment_record_id, 6);
        let wrong_record_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM records WHERE note = 'Wrong debt'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(wrong_record_count, 0);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_debt_payment_history_mismatch() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt payment");
        drop(conn);
        let path = temp_test_path("ledgera_ops_import_debt_history_mismatch", "csv");
        write_csv_rows(
            path.to_str().unwrap(),
            &OPERATION_TABULAR_HEADERS[..16],
            &[vec![
                "2026-01-05".to_owned(),
                "income".to_owned(),
                "1".to_owned(),
                "Debt".to_owned(),
                "101.00".to_owned(),
                "KZT".to_owned(),
                "1".to_owned(),
                "101.00".to_owned(),
                "Changed payment".to_owned(),
                String::new(),
                String::new(),
                "6".to_owned(),
                "1".to_owned(),
                String::new(),
                String::new(),
                String::new(),
            ]],
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 1);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("does not match payment history"))
        );
        let error = import_records_csv(&db_path, path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("Operations import contains validation errors"));
        let unchanged_count: i64 = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM records WHERE note = 'Debt payment'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(unchanged_count, 1);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_multiple_debt_payment_backlinks() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt payment");
        conn.execute(
            "INSERT INTO debt_payments (
                id, debt_id, record_id, operation_type,
                principal_paid_minor, is_write_off, payment_date
             )
             VALUES (2, 1, 6, 'debt_repay', 10000, 0, '2026-01-05')",
            [],
        )
        .unwrap();
        drop(conn);
        let path = temp_test_path("ledgera_ops_import_debt_duplicate_payment", "csv");
        write_csv_rows(
            path.to_str().unwrap(),
            &OPERATION_TABULAR_HEADERS[..16],
            &[vec![
                "2026-01-05".to_owned(),
                "income".to_owned(),
                "1".to_owned(),
                "Debt".to_owned(),
                "100.00".to_owned(),
                "KZT".to_owned(),
                "1".to_owned(),
                "100.00".to_owned(),
                "Debt payment".to_owned(),
                String::new(),
                String::new(),
                "6".to_owned(),
                "1".to_owned(),
                String::new(),
                String::new(),
                String::new(),
            ]],
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 1);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("multiple matching debt payments"))
        );

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_export_records_xlsx_round_trips_debt_linked_rows() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        insert_test_debt(&conn, 1, "Alex");
        insert_test_debt_record_payment(&conn, 1, 6, 1, "Debt opening");
        drop(conn);

        let path = temp_test_path("ledgera_ops_export_debt", "xlsx");
        export_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();
        let mut workbook = open_workbook_auto(&path).unwrap();
        let range = workbook.worksheet_range("Data").unwrap();
        let rows: Vec<Vec<String>> = range
            .rows()
            .map(|row| row.iter().map(xlsx_cell_to_string).collect())
            .collect();
        assert_eq!(
            rows[0],
            OPERATION_TABULAR_HEADERS
                .iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>()
        );
        assert!(rows.iter().any(|row| {
            row.get(8).map(String::as_str) == Some("Debt opening")
                && row.get(11).map(String::as_str) == Some("6")
                && row.get(12).map(String::as_str) == Some("1")
        }));

        let result = import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.imported, 5);
        assert_eq!(result.skipped, 0);
        let records = record_list_rows(&db_path).unwrap();
        let debt_records: Vec<_> = records
            .iter()
            .filter(|record| record.related_debt_id == Some(1))
            .collect();
        assert_eq!(debt_records.len(), 1);
        assert_eq!(debt_records[0].note, "Debt opening");
        let payment_record_id: i64 = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT record_id FROM debt_payments WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(payment_record_id, debt_records[0].id);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    fn testdata(name: &str) -> String {
        format!("{}/testdata/{name}", env!("CARGO_MANIFEST_DIR"))
    }

    fn operation_rows(db_path: &str) -> Vec<String> {
        let conn = Connection::open(db_path).unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT type || '|' || date || '|' || wallet_id || '|' || COALESCE(transfer_id, '')
                        || '|' || amount_original_minor || '|' || currency || '|' || rate_at_operation
                        || '|' || amount_base_minor || '|' || category || '|' || note
                 FROM records ORDER BY id",
            )
            .unwrap();
        let rows = stmt.query_map([], |row| row.get(0)).unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }

    #[test]
    fn tkinter_operation_files_keep_notes_tags_and_foreign_transfers() {
        for file in ["tkinter_operations.csv", "tkinter_operations.xlsx"] {
            let db_path = wallet_series_test_db("tkinter_operations");
            insert_series_wallet(&db_path, 2, "USD", 0.0, true);
            insert_series_wallet(&db_path, 3, "KZT", 0.0, true);
            let path = testdata(file);
            let result = if file.ends_with("csv") {
                import_records_csv(&db_path, &path)
            } else {
                import_records_xlsx(&db_path, &path)
            }
            .unwrap();
            assert_eq!((result.imported, result.skipped), (8, 0), "{:?}", result.errors);
            let rows = operation_rows(&db_path);
            assert_eq!(rows.len(), 10);
            assert!(rows[0].ends_with("|Зарплата|Аванс \"январь\"\nвторая строка"), "{}", rows[0]);
            assert!(rows.contains(&"expense|2026-01-08|2|2|1000|USD|500.0|500000|Transfer|".to_owned()));
            assert!(rows.contains(&"income|2026-01-08|1|2|1000|USD|500.0|500000|Transfer|".to_owned()));
            let records = record_list_rows(&db_path).unwrap();
            assert!(records.iter().any(|record| record.tags.len() == 2));
            remove_test_db(&db_path);
        }

        let db_path = create_balance_test_db();
        let result = import_mandatory_csv(&db_path, &testdata("tkinter_mandatory.csv")).unwrap();
        assert_eq!((result.imported, result.skipped), (2, 0), "{:?}", result.errors);
        let notes: Vec<_> = mandatory_expense_rows(&db_path)
            .unwrap()
            .into_iter()
            .map(|row| row.note)
            .collect();
        assert_eq!(notes, ["Flat", "Mobile"]);
        remove_test_db(&db_path);
    }

    /// The same table as numbers and text in a workbook, as the Tkinter build writes it.
    fn csv_as_xlsx(csv_path: &str) -> String {
        let mut workbook = rust_xlsxwriter::Workbook::new();
        let worksheet = workbook.add_worksheet();
        let mut reader = ::csv::ReaderBuilder::new().has_headers(false).from_path(csv_path).unwrap();
        for (row, record) in reader.records().enumerate() {
            for (column, text) in record.unwrap().iter().enumerate() {
                let (row, column) = (row as u32, column as u16);
                match text.parse::<f64>() {
                    Ok(number) => worksheet.write_number(row, column, number).unwrap(),
                    Err(_) => worksheet.write_string(row, column, text).unwrap(),
                };
            }
        }
        let path = temp_test_path("ledgera_edited_template", "xlsx");
        workbook.save(&path).unwrap();
        path.to_string_lossy().into_owned()
    }

    /// A Tkinter file after the amount of the Rent template was changed from 100 to 150.
    fn edited_template_files(source: &str, edit: impl Fn(String) -> String) -> [String; 2] {
        let text = fs::read_to_string(testdata(source)).unwrap();
        let edited = text.replace(",Rent,100.0,KZT,1.0,100.0,", ",Rent,100.0,KZT,1.5,150.0,");
        assert_ne!(edited, text);
        let path = temp_test_path("ledgera_edited_template", "csv");
        fs::write(&path, edit(edited)).unwrap();
        let path = path.to_string_lossy().into_owned();
        let xlsx = csv_as_xlsx(&path);
        [path, xlsx]
    }

    #[test]
    fn tkinter_files_take_the_base_amount_of_an_edited_template_and_its_payments() {
        for path in edited_template_files("tkinter_operations.csv", |text| text) {
            let db_path = wallet_series_test_db("tkinter_edited_template");
            insert_series_wallet(&db_path, 2, "USD", 0.0, true);
            insert_series_wallet(&db_path, 3, "KZT", 0.0, true);
            let result = if path.ends_with("csv") {
                import_records_csv(&db_path, &path)
            } else {
                import_records_xlsx(&db_path, &path)
            }
            .unwrap();
            assert_eq!((result.imported, result.skipped), (8, 0), "{:?}", result.errors);
            let rows = operation_rows(&db_path);
            for expected in [
                "mandatory_expense|2026-01-05|1||15000|KZT|1.0|15000|Rent|Flat",
                "expense|2026-01-03|2||1234|USD|512.345678|632235|Food|Lunch \\ tab\there",
            ] {
                assert!(rows.contains(&expected.to_owned()), "{path}: {rows:?}");
            }
            fs::remove_file(&path).ok();
            remove_test_db(&db_path);
        }

        // The edited template alone, too: the ledger knows its base currency.
        let alone = |text: String| text.lines().take(2).collect::<Vec<_>>().join("\n");
        for path in edited_template_files("tkinter_mandatory.csv", |text| text)
            .into_iter()
            .chain(edited_template_files("tkinter_mandatory.csv", alone))
        {
            let db_path = create_balance_test_db();
            if path.ends_with("csv") {
                import_mandatory_csv(&db_path, &path)
            } else {
                import_mandatory_xlsx(&db_path, &path)
            }
            .unwrap();
            let template = mandatory_expense_rows(&db_path).unwrap().remove(0);
            assert_eq!(
                (template.amount_original, template.rate_at_operation, template.amount_base),
                (15000, 1.0, 15000),
                "{path}"
            );
            fs::remove_file(&path).ok();
            remove_test_db(&db_path);
        }
    }

    #[test]
    fn a_file_of_a_ledger_with_another_base_currency_is_not_read_as_edited_templates() {
        // Here USD has the rate of 1, so 1.5 is the price of KZT in another ledger.
        let other_base = |text: String| text.replace(",Phone,25.5,KZT,", ",Phone,25.5,USD,");
        let db_path = create_balance_test_db();
        for path in edited_template_files("tkinter_mandatory.csv", other_base) {
            let preview = if path.ends_with("csv") {
                preview_import_mandatory_csv(&db_path, &path)
            } else {
                preview_import_mandatory_xlsx(&db_path, &path)
            }
            .unwrap();
            assert_eq!((preview.imported, preview.skipped), (1, 1), "{path}");
            assert!(preview.errors[0].contains("rate of KZT is not 1"), "{:?}", preview.errors);
            fs::remove_file(&path).ok();
        }
        remove_test_db(&db_path);
    }

    #[test]
    fn currency_transfers_survive_export_and_import() {
        let (db_path, usd_wallet, _) = usd_wallets_test_db("1000");
        create_currency_transfer(
            &db_path,
            &CurrencyTransferCreatePayload {
                from_wallet_id: usd_wallet,
                to_wallet_id: 1,
                date: "2026-02-01".to_owned(),
                amount: "10".to_owned(),
                amount_currency: "USD".to_owned(),
                note: "Exchange".to_owned(),
                commission_amount: "1".to_owned(),
                commission_currency: "USD".to_owned(),
            },
        )
        .unwrap();
        let transfer = || {
            Connection::open(&db_path)
                .unwrap()
                .query_row(
                    "SELECT source_amount_original_minor || '|' || source_currency || '|'
                            || target_amount_original_minor || '|' || target_currency || '|'
                            || conversion_rate_text || '|' || amount_base_minor || '|' || note
                     FROM transfers",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .unwrap()
        };
        let before = (operation_rows(&db_path), transfer());
        assert_eq!(before.0.len(), 3, "{:?}", before.0);

        for extension in ["csv", "xlsx"] {
            let path = temp_test_path("ledgera_ops_currency_transfer", extension);
            let path = path.to_str().unwrap();
            let result = if extension == "csv" {
                export_records_csv(&db_path, path).unwrap();
                import_records_csv(&db_path, path)
            } else {
                export_records_xlsx(&db_path, path).unwrap();
                import_records_xlsx(&db_path, path)
            }
            .unwrap();
            assert_eq!((result.imported, result.skipped), (2, 0), "{:?}", result.errors);
            assert_eq!((operation_rows(&db_path), transfer()), before, "{extension}");
            let _ = fs::remove_file(path);
        }
        remove_test_db(&db_path);
    }

    #[test]
    fn a_transfer_with_half_a_target_is_rejected() {
        let (db_path, _, _) = usd_wallets_test_db("1000");
        let path = temp_test_path("ledgera_ops_half_target", "csv");
        fs::write(
            &path,
            "date,type,amount_original,currency,rate_at_operation,amount_base,transfer_id,from_wallet_id,to_wallet_id,target_amount\n\
2026-02-01,transfer,10,USD,500,5000,1,2,1,5000\n",
        )
        .unwrap();
        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!((preview.imported, preview.skipped), (0, 1));
        assert!(preview.errors[0].contains("target_currency"), "{:?}", preview.errors);
        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn foreign_debt_rows_survive_export_and_import() {
        let db_path = wallet_series_test_db("foreign_debt_round_trip");
        insert_series_wallet(&db_path, 2, "USD", 100.0, true);
        crate::upsert_currency_rate(
            &db_path,
            &crate::CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "500".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "manual".to_owned(),
            },
        )
        .unwrap();
        let debt = crate::debt_create(
            &db_path,
            &crate::DebtCreatePayload {
                kind: "debt".to_owned(),
                contact_name: "Alex".to_owned(),
                wallet_id: 2,
                amount: "50".to_owned(),
                currency: "USD".to_owned(),
                created_at: "2026-01-02".to_owned(),
                note: String::new(),
            },
        )
        .unwrap();
        crate::debt_register_payment_validated(
            &db_path,
            &crate::DebtPaymentRequestPayload {
                debt_id: debt.id,
                wallet_id: Some(2),
                amount: "20".to_owned(),
                payment_date: "2026-01-05".to_owned(),
                note: String::new(),
            },
        )
        .unwrap();
        let path = temp_test_path("ledgera_ops_foreign_debt", "csv");
        export_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        let state = || {
            let conn = Connection::open(&db_path).unwrap();
            conn.query_row(
                "SELECT d.remaining_amount_minor, p.principal_paid_minor, r.amount_base_minor
                 FROM debts d
                 JOIN debt_payments p ON p.debt_id = d.id
                 JOIN records r ON r.id = p.record_id",
                [],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?)),
            )
            .unwrap()
        };
        assert_eq!(state(), (3000, 2000, 1_000_000));

        // Over the same records, and again after they were deleted.
        for delete_first in [false, true] {
            if delete_first {
                delete_all_operations(&db_path).unwrap();
            }
            let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
            assert_eq!((result.imported, result.skipped), (2, 0), "{:?}", result.errors);
            assert_eq!(state(), (3000, 2000, 1_000_000));
        }

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_xlsx_recreates_debt_payment_after_delete_all() {
        let db_path = create_balance_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO debts (
                id, contact_name, kind, total_amount_minor, remaining_amount_minor,
                currency, interest_rate, status, created_at
             )
             VALUES (1, 'Alex', 'debt', 10000, 5000, 'KZT', 0.0, 'open', '2026-01-01')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO records (
                id, type, date, wallet_id, related_debt_id,
                amount_original, amount_original_minor, currency,
                rate_at_operation, rate_at_operation_text,
                amount_base, amount_base_minor, category, note
             )
             VALUES (
                6, 'expense', '2026-01-05', 1, 1,
                50.0, 5000, 'KZT', 1.0, '1.000000',
                50.0, 5000, 'Debt payment', 'Repay Alex'
             )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO debt_payments (
                id, debt_id, record_id, operation_type,
                principal_paid_minor, is_write_off, payment_date
             )
             VALUES (1, 1, 6, 'debt_repay', 5000, 0, '2026-01-05')",
            [],
        )
        .unwrap();
        drop(conn);
        let path = temp_test_path("ledgera_ops_reimport_debt_payment", "xlsx");
        export_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

        delete_all_operations(&db_path).unwrap();
        let conn = Connection::open(&db_path).unwrap();
        let payment_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM debt_payments", [], |row| row.get(0))
            .unwrap();
        let restored_remaining: i64 = conn
            .query_row(
                "SELECT remaining_amount_minor FROM debts WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(payment_count, 0);
        assert_eq!(restored_remaining, 10000);
        drop(conn);

        let preview = preview_import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(preview.skipped, 0);
        assert!(!preview.blocking_errors);
        let result = import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

        assert!(result.imported >= 1);
        let conn = Connection::open(&db_path).unwrap();
        let recreated_payment: (i64, i64, i64) = conn
            .query_row(
                "SELECT debt_id, record_id, principal_paid_minor FROM debt_payments",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(recreated_payment.0, 1);
        assert_eq!(recreated_payment.2, 5000);
        let linked_record_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM records WHERE id = ?1 AND related_debt_id = 1",
                [recreated_payment.1],
                |row| row.get(0),
            )
            .unwrap();
        let remaining: i64 = conn
            .query_row(
                "SELECT remaining_amount_minor FROM debts WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(linked_record_count, 1);
        assert_eq!(remaining, 5000);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_xlsx_rejects_debt_linked_row_for_missing_debt() {
        let db_path = create_balance_test_db();
        let path = temp_test_path("ledgera_ops_import_debt_missing_debt", "xlsx");
        write_operation_xlsx_fixture(
            &path,
            &[vec![
                "2026-01-05",
                "income",
                "1",
                "Debt",
                "100.00",
                "KZT",
                "1",
                "100.00",
                "Missing debt",
                "",
                "",
                "6",
                "99",
                "",
                "",
                "",
            ]],
        );

        let preview = preview_import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 1);
        assert!(preview.blocking_errors);
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("debt not found"))
        );
        let error = import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("Operations import contains validation errors"));

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn export_records_xlsx_writes_python_style_data_sheet() {
        let db_path = create_balance_test_db();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_export_{}.xlsx",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));

        let result = export_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(result.exported_rows, 4);
        let mut workbook = open_workbook_auto(&path).unwrap();
        assert_eq!(workbook.sheet_names()[0], "Data");
        let range = workbook.worksheet_range("Data").unwrap();
        let raw_rows: Vec<Vec<Data>> = range.rows().map(|row| row.to_vec()).collect();
        let rows: Vec<Vec<String>> = range
            .rows()
            .map(|row| row.iter().map(xlsx_cell_to_string).collect())
            .collect();
        assert_eq!(
            rows[0],
            OPERATION_TABULAR_HEADERS
                .iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>()
        );
        assert!(
            rows.iter()
                .any(|row| row.get(1).map(String::as_str) == Some("transfer"))
        );
        assert!(
            rows.iter()
                .any(|row| row.iter().any(|cell| cell == "Move to card"))
        );
        let mandatory_row = rows
            .iter()
            .find(|row| row.get(1).map(String::as_str) == Some("mandatory_expense"))
            .unwrap();
        assert_eq!(mandatory_row.get(10).map(String::as_str), Some("monthly"));
        let transfer_row = raw_rows
            .iter()
            .find(|row| row.get(1).map(xlsx_cell_to_string).as_deref() == Some("transfer"))
            .unwrap();
        assert!(matches!(
            transfer_row.get(13),
            Some(Data::Int(1)) | Some(Data::Float(1.0))
        ));
        assert!(matches!(
            transfer_row.get(14),
            Some(Data::Int(1)) | Some(Data::Float(1.0))
        ));
        assert!(matches!(
            transfer_row.get(15),
            Some(Data::Int(2)) | Some(Data::Float(2.0))
        ));
        let standalone_row = raw_rows
            .iter()
            .find(|row| row.iter().any(|cell| xlsx_cell_to_string(cell) == "Food"))
            .unwrap();
        assert!(matches!(
            standalone_row.get(2),
            Some(Data::Int(1)) | Some(Data::Float(1.0))
        ));

        let sheet_xml = xlsx_entry_text(&path, "xl/worksheets/sheet1.xml");
        assert!(sheet_xml.contains("<pane ySplit=\"1\" topLeftCell=\"A2\""));
        assert!(sheet_xml.contains("<autoFilter ref=\"A1:U5\""));
        assert!(sheet_xml.contains("<c r=\"C2\" s=\""));
        assert!(sheet_xml.contains("<c r=\"E2\" s=\""));
        assert!(sheet_xml.contains("<c r=\"N2\" s=\""));
        let styles_xml = xlsx_entry_text(&path, "xl/styles.xml");
        assert!(styles_xml.contains("<fgColor rgb=\"FF1F4E78\""));
        assert!(styles_xml.contains("<color rgb=\"FFFFFFFF\""));
        assert!(styles_xml.contains("formatCode=\"#,##0.00\""));

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_xlsx_preview_then_commit_replaces_operations_owned_rows() {
        let db_path = create_balance_test_db();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_import_{}.xlsx",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        write_operation_xlsx_fixture(
            &path,
            &[
                vec![
                    "2026-02-01",
                    "income",
                    "1",
                    "Salary",
                    "100.00",
                    "KZT",
                    "1",
                    "100.00",
                    "Imported salary",
                    "work, main",
                    "",
                    "",
                    "",
                    "",
                ],
                vec![
                    "2026-02-02",
                    "transfer",
                    "",
                    "Transfer",
                    "25.00",
                    "KZT",
                    "1",
                    "25.00",
                    "Imported transfer",
                    "",
                    "",
                    "7",
                    "1",
                    "2",
                ],
            ],
        );

        let preview = preview_import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(preview.imported, 2);
        assert!(preview.dry_run);
        assert_eq!(record_list_rows(&db_path).unwrap().len(), 5);

        let result = import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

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
        let transfer_rows: Vec<_> = records
            .iter()
            .filter(|record| record.transfer_id.is_some())
            .collect();
        assert_eq!(transfer_rows.len(), 2);
        assert!(
            transfer_rows
                .iter()
                .all(|record| record.transfer_id == Some(1))
        );

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_xlsx_preserves_file_order_for_journal_sorting() {
        let db_path = create_balance_test_db();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_import_order_{}.xlsx",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        write_operation_xlsx_fixture(
            &path,
            &[
                vec![
                    "2026-02-01",
                    "income",
                    "1",
                    "Salary",
                    "100.00",
                    "KZT",
                    "1",
                    "100.00",
                    "Oldest",
                    "",
                    "",
                    "",
                    "",
                    "",
                ],
                vec![
                    "2026-02-02",
                    "expense",
                    "1",
                    "Food",
                    "10.00",
                    "KZT",
                    "1",
                    "10.00",
                    "Same day first",
                    "",
                    "",
                    "",
                    "",
                    "",
                ],
                vec![
                    "2026-02-02",
                    "expense",
                    "1",
                    "Food",
                    "20.00",
                    "KZT",
                    "1",
                    "20.00",
                    "Same day second",
                    "",
                    "",
                    "",
                    "",
                    "",
                ],
                vec![
                    "2026-02-03",
                    "transfer",
                    "",
                    "Transfer",
                    "25.00",
                    "KZT",
                    "1",
                    "25.00",
                    "Newest transfer",
                    "",
                    "",
                    "9",
                    "1",
                    "2",
                ],
            ],
        );

        import_records_xlsx(&db_path, path.to_str().unwrap()).unwrap();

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
    fn import_records_csv_skips_invalid_rows_without_mutating_on_preview() {
        let db_path = create_balance_test_db();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_import_invalid_{}.csv",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(
            &path,
            "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,transfer_id,from_wallet_id,to_wallet_id\n\
             2999-01-01,income,1,Future,10.00,KZT,1,10.00,,,,,,\n\
             2026-02-02,transfer,,Transfer,25.00,KZT,1,25.00,Bad transfer,,,1,1,1\n",
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 2);
        assert!(preview.errors.iter().any(|error| error.contains("future")));
        assert!(
            preview
                .errors
                .iter()
                .any(|error| error.contains("different"))
        );
        assert_eq!(record_list_rows(&db_path).unwrap().len(), 5);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn import_records_csv_rejects_orphan_transfer_commission_marker() {
        let db_path = create_balance_test_db();
        let path = std::env::temp_dir().join(format!(
            "ledgera_ops_import_orphan_marker_{}.csv",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(
            &path,
            "date,type,wallet_id,category,amount_original,currency,rate_at_operation,amount_base,note,tags,period,transfer_id,from_wallet_id,to_wallet_id\n\
             2026-02-01,expense,1,Commission,5.00,KZT,1,5.00,[transfer:99],,,,,\n",
        )
        .unwrap();

        let preview = preview_import_records_csv(&db_path, path.to_str().unwrap()).unwrap();

        assert_eq!(preview.imported, 0);
        assert_eq!(preview.skipped, 1);
        assert!(preview.errors.iter().any(|error| {
            error.contains(
                "transfer commission marker [transfer:99] requires an aggregate transfer row",
            )
        }));
        assert_eq!(record_list_rows(&db_path).unwrap().len(), 5);

        let result = import_records_csv(&db_path, path.to_str().unwrap()).unwrap();
        assert_eq!(result.imported, 0);
        assert_eq!(record_list_rows(&db_path).unwrap().len(), 5);

        let _ = fs::remove_file(path);
        remove_test_db(&db_path);
    }

    #[test]
    fn parse_csv_tags_preserves_whitespace_separated_hash_tags() {
        assert_eq!(
            parse_csv_tags("#курсач #лабсапр"),
            vec!["#курсач".to_owned(), "#лабсапр".to_owned()]
        );
        assert_eq!(
            parse_csv_tags("#one, #two; #three"),
            vec!["#one".to_owned(), "#two".to_owned(), "#three".to_owned()]
        );
    }
}

#[cfg(test)]
mod xlsx_limit_tests {
    use super::*;
    use std::io::Write;

    fn sheet(name: &str, cells: &[(u32, u16, &str)]) -> String {
        let path = std::env::temp_dir().join(format!("ledgera-{name}-{}.xlsx", std::process::id()));
        let mut workbook = rust_xlsxwriter::Workbook::new();
        let sheet = workbook.add_worksheet();
        for (row, column, value) in cells {
            sheet.write_string(*row, *column, *value).unwrap();
        }
        workbook.save(&path).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn read(path: &str) -> StorageResult<Option<SheetRows>> {
        let result = read_xlsx_rows(path, 10_000_000, 1_000, "XLSX import");
        let _ = fs::remove_file(path);
        result
    }

    #[test]
    fn rows_keep_their_columns_and_numbers() {
        let path = sheet("xlsx-plain", &[(0, 0, "Date"), (0, 1, "Note"), (1, 1, "a"), (3, 0, "b")]);
        let rows = read(&path).unwrap().unwrap();
        assert_eq!(rows.iter().map(|row| row.0).collect::<Vec<_>>(), [2, 3, 4]);
        assert_eq!(rows[0].1["note"], "a");
        assert_eq!(rows[2].1["date"], "b");
    }

    #[test]
    fn far_corners_are_refused_before_the_table_is_built() {
        let wide = sheet("xlsx-wide", &[(0, 0, "date"), (600, 16_383, "x")]);
        assert!(read(&wide).unwrap_err().contains("cell limit"));
        let tall = sheet("xlsx-tall", &[(0, 0, "date"), (1_048_575, 0, "x")]);
        assert!(read(&tall).unwrap_err().contains("row limit (1000)"));
    }

    #[test]
    fn a_file_that_unpacks_too_large_is_refused() {
        let path = std::env::temp_dir().join(format!("ledgera-xlsx-bomb-{}.xlsx", std::process::id()));
        let mut archive = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for name in ["a.xml", "b.xml"] {
            archive.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            archive.write_all(&[b' '; 60_000]).unwrap();
        }
        archive.finish().unwrap();
        let path = path.to_string_lossy().into_owned();
        assert!(check_xlsx_unpacked_size(&path, 120_000, "XLSX import").is_ok());
        let error = check_xlsx_unpacked_size(&path, 119_999, "XLSX import").unwrap_err();
        assert!(error.contains("too large when unpacked"), "{error}");
        let _ = fs::remove_file(path);
    }
}
