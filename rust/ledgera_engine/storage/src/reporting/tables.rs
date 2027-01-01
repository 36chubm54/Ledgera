//! A report as a CSV or an XLSX file.

use super::*;

pub(super) fn atomic_replace(path: &Path, bytes: &[u8]) -> StorageResult<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| "Export path must include a file name".to_owned())?;
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos();
    let temp = parent.join(format!(".{file_name}.{unique}.tmp"));
    if let Err(error) = fs::write(&temp, bytes) {
        let _ = fs::remove_file(&temp);
        return Err(unsaved_file(error));
    }
    if let Err(error) = crate::replace_export_file(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    Ok(())
}

fn csv_transfer_section(
    writer: &mut csv::Writer<Vec<u8>>,
    report: &ReportResult,
    use_current: bool,
) -> StorageResult<()> {
    if report.transfers.is_empty() {
        return Ok(());
    }
    let language = report.filters.language.as_str();
    write_report_csv_row(writer, &["", &report_label(language, "Transfers")], 13)?;
    writer
        .write_record([
            report_label(language, "Date"),
            report_label(language, "Transfer ID"),
            report_label(language, "From wallet"),
            report_label(language, "Source amount"),
            report_label(language, "To wallet"),
            report_label(language, "Target amount"),
            report_label(language, "Historical rate"),
            report_label(language, "Commission"),
            report_label(language, "Base source"),
            report_label(language, "Base target"),
            report_label(language, "Status"),
            report_label(language, "Note"),
            report_label(language, "Tags"),
        ])
        .map_err(|err| err.to_string())?;
    for row in &report.transfers {
        let source_base = shown_amount(
            use_current,
            row.source_amount_base,
            row.source_amount_current,
            row.source_incomplete,
        );
        let target_base = shown_amount(
            use_current,
            row.target_amount_base,
            row.target_amount_current,
            row.target_incomplete,
        );
        let commission = if row.commission_amount > 0 {
            format!("{:.2} {}", money_value(row.commission_amount), row.commission_currency)
        } else {
            "-".to_owned()
        };
        let status = if row.integrity_status == "ok" {
            report_label(language, "OK")
        } else {
            row.integrity_status.clone()
        };
        let date = pdf_date(&row.date, &report.filters.region);
        writer
            .write_record([
                date.as_str(),
                &row.transfer_id.to_string(),
                &format!("{} (#{})", row.from_wallet_name, row.from_wallet_id),
                &format!("{:.2} {}", money_value(row.source_amount), row.source_currency),
                &format!("{} (#{})", row.to_wallet_name, row.to_wallet_id),
                &format!("{:.2} {}", money_value(row.target_amount), row.target_currency),
                row.historical_rate.as_str(),
                commission.as_str(),
                &plain_amount(source_base),
                &plain_amount(target_base),
                status.as_str(),
                row.note.as_str(),
                row.tags_text.as_str(),
            ])
            .map_err(|err| err.to_string())?;
    }
    Ok(())
}

fn write_report_csv_row(
    writer: &mut csv::Writer<Vec<u8>>,
    values: &[&str],
    width: usize,
) -> StorageResult<()> {
    let mut row = values.to_vec();
    row.resize(width, "");
    writer.write_record(row).map_err(|err| err.to_string())
}

pub fn report_export_csv(
    db_path: &str,
    filters: &ReportFilters,
    path: &str,
) -> StorageResult<ReportExportResult> {
    let report = report_generate(db_path, filters)?;
    let language = report.filters.language.as_str();
    let title = regional_report_title(&report.title, language, &report.filters.region);
    let use_current = report.filters.totals_mode.eq_ignore_ascii_case("current");
    if report.filters.group_by_category {
        let mut writer = csv::Writer::from_writer(Vec::new());
        let csv_width = if report.transfers.is_empty() { 3 } else { 13 };
        write_report_csv_row(&mut writer, &[title.as_str(), "", ""], csv_width)?;
        if let Some(note) = missing_rates_note(&report) {
            write_report_csv_row(&mut writer, &[note.as_str()], csv_width)?;
        }
        write_report_csv_row(
            &mut writer,
            &[
                &report_label(language, "Category"),
                &report_label(language, "Operations"),
                &format!("{} ({})", report_label(language, "Amount"), report.base_currency),
            ],
            csv_width,
        )?;
        write_report_csv_row(
            &mut writer,
            &["", "", &report_amounts_note(&report.filters.totals_mode, language)],
            csv_width,
        )?;
        // Every period record has one category, so the total is the records total (for
        // current amounts it is rounded once, not summed from rounded rows).
        let total = if use_current {
            report.summary.records_total_current
        } else {
            report.summary.records_total_fixed
        };
        for row in &report.categories {
            let amount = shown_amount(use_current, row.total_base, row.total_current, row.incomplete);
            write_report_csv_row(
                &mut writer,
                &[
                    &row_name(language, &category_name(language, &row.category), amount, use_current && row.incomplete),
                    &row.operations_count.to_string(),
                    &plain_amount(amount),
                ],
                csv_width,
            )?;
        }
        write_report_csv_row(
            &mut writer,
            &[&report_label(language, "Total"), "", &format!("{:.2}", money_value(total))],
            csv_width,
        )?;
        csv_transfer_section(&mut writer, &report, use_current)?;
        let bytes = writer.into_inner().map_err(|err| err.to_string())?;
        atomic_replace(Path::new(path), &bytes)?;
        return Ok(ReportExportResult {
            exported_rows: (report.categories.len() + report.transfers.len()) as i64,
            path: path.to_owned(),
        });
    }
    let mut writer = csv::Writer::from_writer(Vec::new());
    let csv_width = if report.transfers.is_empty() { 5 } else { 13 };
    write_report_csv_row(
        &mut writer,
        &[title.as_str(), "", "", "", ""],
        csv_width,
    )?;
    if let Some(note) = missing_rates_note(&report) {
        write_report_csv_row(&mut writer, &[note.as_str()], csv_width)?;
    }
    write_report_csv_row(
        &mut writer,
        &[
            &report_label(language, "Date"),
            &report_label(language, "Type"),
            &report_label(language, "Category"),
            &format!("{} ({})", report_label(language, "Amount"), report.base_currency),
            &report_label(language, "Tags"),
        ],
        csv_width,
    )?;
    write_report_csv_row(
        &mut writer,
        &[
            "",
            "",
            "",
            &report_amounts_note(&report.filters.totals_mode, language),
            "",
        ],
        csv_width,
    )?;
    write_report_csv_row(
        &mut writer,
        &[
            "",
            &report_label(language, &report.summary.balance_label),
            "",
            &format!("{:.2}", money_value(report.summary.initial_balance)),
            "",
        ],
        csv_width,
    )?;
    for row in &report.operations {
        let date = pdf_date(&row.date, &report.filters.region);
        write_report_csv_row(
            &mut writer,
            &[
                date.as_str(),
                &report_label(language, &row.type_label),
                &category_name(language, &row.category),
                &plain_amount(row.shown(use_current)),
                row.tags_text.as_str(),
            ],
            csv_width,
        )?;
    }
    write_report_csv_row(
        &mut writer,
        &[
            "",
            &report_label(language, "Subtotal"),
            "",
            &format!(
                "{:.2}",
                money_value(if use_current {
                    report.summary.records_total_current
                } else {
                    report.summary.records_total_fixed
                }),
            ),
            "",
        ],
        csv_width,
    )?;
    write_report_csv_row(
        &mut writer,
        &[
            "",
            &report_label(language, "Final balance"),
            "",
            &format!(
                "{:.2}",
                money_value(if use_current {
                    report.summary.final_balance_current
                } else {
                    report.summary.final_balance_fixed
                }),
            ),
            "",
        ],
        csv_width,
    )?;
    csv_transfer_section(&mut writer, &report, use_current)?;
    let bytes = writer.into_inner().map_err(|err| err.to_string())?;
    atomic_replace(Path::new(path), &bytes)?;
    Ok(ReportExportResult {
        exported_rows: (report.operations.len() + report.transfers.len()) as i64,
        path: path.to_owned(),
    })
}

pub fn report_export_xlsx(
    db_path: &str,
    filters: &ReportFilters,
    path: &str,
) -> StorageResult<ReportExportResult> {
    let report = report_generate(db_path, filters)?;
    let language = report.filters.language.as_str();
    let title_text = regional_report_title(&report.title, language, &report.filters.region);
    let use_current = report.filters.totals_mode.eq_ignore_ascii_case("current");
    if report.filters.group_by_category {
        return report_export_grouped_xlsx(&report, path, use_current);
    }
    let mut workbook = Workbook::new();
    let header = report_header_format();
    let data = report_data_format();
    let amount = report_amount_format();
    let subtotal = report_subtotal_format();
    let total = report_final_format();
    let subtotal_amount = report_subtotal_amount_format();
    let total_amount = report_final_amount_format();
    let worksheet = workbook
        .add_worksheet()
        .set_name(report_label(language, "Report"))
        .map_err(|err| err.to_string())?;
    worksheet
        .merge_range(0, 0, 0, 4, &title_text, &report_title_format())
        .map_err(|err| err.to_string())?;
    let header_row = write_missing_rates_row(worksheet, &report, 4)?;
    worksheet
        .set_row_height(0, 18.0)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_string_with_format(header_row, 0, report_label(language, "Date"), &header)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_string_with_format(header_row, 1, report_label(language, "Type"), &header)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_string_with_format(header_row, 2, report_label(language, "Category"), &header)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_string_with_format(header_row, 3, format!("{} ({})", report_label(language, "Amount"), report.base_currency), &header)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_string_with_format(header_row, 4, report_label(language, "Tags"), &header)
        .map_err(|err| err.to_string())?;
    worksheet
        .set_row_height(header_row, 20.0)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_string_with_format(
            header_row + 1,
            3,
            report_amounts_note(&report.filters.totals_mode, &report.filters.language),
            &report_note_format(),
        )
        .map_err(|err| err.to_string())?;
    worksheet
        .write_string_with_format(header_row + 2, 1, report_label(language, &report.summary.balance_label), &data)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_number_with_format(header_row + 2, 3, money_value(report.summary.initial_balance), &amount)
        .map_err(|err| err.to_string())?;
    for (index, row) in report.operations.iter().enumerate() {
        let line = header_row + 3 + index as u32;
        worksheet
            .write_string_with_format(line, 0, pdf_date(&row.date, &report.filters.region), &data)
            .map_err(|err| err.to_string())?;
        worksheet
            .write_string_with_format(line, 1, report_label(language, &row.type_label), &data)
            .map_err(|err| err.to_string())?;
        worksheet
            .write_string_with_format(line, 2, category_name(language, &row.category), &data)
            .map_err(|err| err.to_string())?;
        write_shown_amount(worksheet, line, 3, row.shown(use_current), &amount)?;
        worksheet
            .write_string_with_format(line, 4, &row.tags_text, &data)
            .map_err(|err| err.to_string())?;
    }
    let subtotal_row = header_row + 3 + report.operations.len() as u32;
    worksheet
        .write_string_with_format(subtotal_row, 1, report_label(language, "Subtotal"), &subtotal)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_number_with_format(
            subtotal_row,
            3,
            money_value(if use_current {
                report.summary.records_total_current
            } else {
                report.summary.records_total_fixed
            }),
            &subtotal_amount,
        )
        .map_err(|err| err.to_string())?;
    worksheet
        .write_blank(subtotal_row, 0, &subtotal)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_blank(subtotal_row, 2, &subtotal)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_blank(subtotal_row, 4, &subtotal)
        .map_err(|err| err.to_string())?;
    let final_row = subtotal_row + 1;
    worksheet
        .write_string_with_format(final_row, 1, report_label(language, "Final balance"), &total)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_blank(final_row, 0, &total)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_blank(final_row, 2, &total)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_blank(final_row, 4, &total)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_number_with_format(
            final_row,
            3,
            money_value(if use_current {
                report.summary.final_balance_current
            } else {
                report.summary.final_balance_fixed
            }),
            &total_amount,
        )
        .map_err(|err| err.to_string())?;
    worksheet
        .set_freeze_panes(header_row + 1, 0)
        .map_err(|err| err.to_string())?;
    worksheet
        .autofilter(header_row, 0, final_row, 4)
        .map_err(|err| err.to_string())?;
    set_report_column_widths(worksheet)?;
    write_report_transfer_sheet(&mut workbook, &report, &header, &data, use_current)?;

    if !report.categories.is_empty() {
        write_report_category_sheet(&mut workbook, &report, &header, &data, &amount)?;
    }
    if !report.tags.is_empty() {
        write_report_tag_sheet(&mut workbook, &report, &header, &data, &amount)?;
    }
    write_report_summary_sheet(&mut workbook, &report, &header, &data, &amount, &total)?;
    if !report.debts.is_empty() {
        write_report_debt_sheet(&mut workbook, &report, &header, &data, &amount)?;
    }
    let bytes = workbook.save_to_buffer().map_err(|err| err.to_string())?;
    atomic_replace(Path::new(path), &bytes)?;
    Ok(ReportExportResult {
        exported_rows: (report.operations.len() + report.transfers.len()) as i64,
        path: path.to_owned(),
    })
}

/// Under the title: what the report leaves out, when it does. Returns the row of the header.
fn write_missing_rates_row(
    worksheet: &mut Worksheet,
    report: &ReportResult,
    last_column: u16,
) -> StorageResult<u32> {
    let Some(note) = missing_rates_note(report) else {
        return Ok(1);
    };
    worksheet
        .merge_range(1, 0, 1, last_column, &note, &report_note_format().set_text_wrap())
        .map_err(|err| err.to_string())?;
    worksheet
        .set_row_height(1, 32.0)
        .map_err(|err| err.to_string())?;
    Ok(2)
}

fn report_title_format() -> Format {
    Format::new()
        .set_bold()
        .set_font_size(14.0)
        .set_background_color("#D9EAD3")
        .set_pattern(FormatPattern::Solid)
        .set_border(FormatBorder::Thin)
        .set_border_color("#D9D9D9")
        .set_align(FormatAlign::VerticalCenter)
}

fn report_header_format() -> Format {
    Format::new()
        .set_bold()
        .set_font_color("#FFFFFF")
        .set_background_color("#1F4E78")
        .set_pattern(FormatPattern::Solid)
        .set_border(FormatBorder::Thin)
        .set_border_color("#D9D9D9")
        .set_align(FormatAlign::Left)
        .set_align(FormatAlign::VerticalCenter)
}

fn report_data_format() -> Format {
    Format::new()
        .set_border(FormatBorder::Thin)
        .set_border_color("#D9D9D9")
        .set_align(FormatAlign::Left)
        .set_align(FormatAlign::VerticalCenter)
}

fn report_note_format() -> Format {
    report_data_format().set_italic().set_font_color("#666666")
}

/// The line an exported report opens with when it is not whole: the notice of the screen does
/// not travel with the file.
pub(super) fn missing_rates_note(report: &ReportResult) -> Option<String> {
    if report.missing_rates.is_empty() {
        return None;
    }
    let language = report.filters.language.as_str();
    Some(format!(
        "{}: {}. {}",
        report_label(language, "Incomplete, no rate"),
        report.missing_rates.join(", "),
        report_label(language, "These amounts are not in the totals.")
    ))
}

/// A figure of a report in the chosen mode: none when it has no rate at all.
pub(super) fn shown_amount(use_current: bool, fixed: i64, current: i64, incomplete: bool) -> Option<i64> {
    match (use_current, incomplete) {
        (false, _) => Some(fixed),
        (true, true) if current == 0 => None,
        (true, _) => Some(current),
    }
}

fn plain_amount(amount: Option<i64>) -> String {
    amount.map_or_else(|| "-".to_owned(), |minor| format!("{:.2}", money_value(minor)))
}

pub(super) fn pdf_shown_amount(amount: Option<i64>, currency: &str, signed: bool) -> String {
    amount.map_or_else(|| "—".to_owned(), |minor| pdf_money(money_value(minor), currency, signed))
}

/// The name of a row whose amount counts only a part of it says so.
pub(super) fn row_name(language: &str, name: &str, amount: Option<i64>, incomplete: bool) -> String {
    if incomplete && amount.is_some() {
        format!("{name} ({})", report_label(language, "incomplete"))
    } else {
        name.to_owned()
    }
}

fn write_shown_amount(
    worksheet: &mut Worksheet,
    line: u32,
    column: u16,
    value: Option<i64>,
    format: &Format,
) -> StorageResult<()> {
    match value {
        Some(minor) => worksheet.write_number_with_format(line, column, money_value(minor), format),
        None => worksheet.write_string_with_format(line, column, "-", format),
    }
    .map(|_| ())
    .map_err(|err| err.to_string())
}

pub(super) fn report_amounts_note(totals_mode: &str, language: &str) -> String {
    if totals_mode.eq_ignore_ascii_case("current") {
        report_label(language, "Current amounts using export-time rates")
    } else {
        report_label(language, "Fixed amounts using operation-time rates")
    }
}

fn report_amount_format() -> Format {
    report_data_format()
        .set_num_format("#,##0.00")
        .set_align(FormatAlign::Right)
}

fn report_subtotal_format() -> Format {
    report_data_format()
        .set_bold()
        .set_background_color("#E2F0D9")
        .set_pattern(FormatPattern::Solid)
}

fn report_final_format() -> Format {
    report_data_format()
        .set_bold()
        .set_background_color("#FFF2CC")
        .set_pattern(FormatPattern::Solid)
}

fn report_subtotal_amount_format() -> Format {
    report_subtotal_format()
        .set_num_format("#,##0.00")
        .set_align(FormatAlign::Right)
}

fn report_final_amount_format() -> Format {
    report_final_format()
        .set_num_format("#,##0.00")
        .set_align(FormatAlign::Right)
}

fn set_report_column_widths(worksheet: &mut Worksheet) -> StorageResult<()> {
    for (column, width) in [14.0, 22.0, 26.0, 18.0, 32.0].into_iter().enumerate() {
        worksheet
            .set_column_width(column as u16, width)
            .map_err(|err| err.to_string())?;
    }
    Ok(())
}

fn write_report_transfer_sheet(
    workbook: &mut Workbook,
    report: &ReportResult,
    header: &Format,
    data: &Format,
    use_current: bool,
) -> StorageResult<()> {
    if report.transfers.is_empty() {
        return Ok(());
    }
    let worksheet = workbook
        .add_worksheet()
        .set_name(report_label(&report.filters.language, "Transfers"))
        .map_err(|err| err.to_string())?;
    let columns = [
        report_label(&report.filters.language, "Date"),
        report_label(&report.filters.language, "Transfer ID"),
        report_label(&report.filters.language, "From wallet"),
        report_label(&report.filters.language, "Source amount"),
        report_label(&report.filters.language, "To wallet"),
        report_label(&report.filters.language, "Target amount"),
        report_label(&report.filters.language, "Historical rate"),
        report_label(&report.filters.language, "Commission"),
        report_label(&report.filters.language, "Base source"),
        report_label(&report.filters.language, "Base target"),
        report_label(&report.filters.language, "Status"),
        report_label(&report.filters.language, "Note"),
        report_label(&report.filters.language, "Tags"),
    ];
    for (column, title) in columns.iter().enumerate() {
        worksheet
            .write_string_with_format(0, column as u16, title.as_str(), header)
            .map_err(|err| err.to_string())?;
    }
    for (index, row) in report.transfers.iter().enumerate() {
        let line = (index + 1) as u32;
        let source_base = shown_amount(
            use_current,
            row.source_amount_base,
            row.source_amount_current,
            row.source_incomplete,
        );
        let target_base = shown_amount(
            use_current,
            row.target_amount_base,
            row.target_amount_current,
            row.target_incomplete,
        );
        let commission = if row.commission_amount > 0 {
            format!("{:.2} {}", money_value(row.commission_amount), row.commission_currency)
        } else {
            "-".to_owned()
        };
        let values = [
            pdf_date(&row.date, &report.filters.region),
            row.transfer_id.to_string(),
            format!("{} (#{})", row.from_wallet_name, row.from_wallet_id),
            format!("{:.2} {}", money_value(row.source_amount), row.source_currency),
            format!("{} (#{})", row.to_wallet_name, row.to_wallet_id),
            format!("{:.2} {}", money_value(row.target_amount), row.target_currency),
            row.historical_rate.clone(),
            commission,
            plain_amount(source_base),
            plain_amount(target_base),
            if row.integrity_status == "ok" {
                report_label(&report.filters.language, "OK")
            } else {
                format!("{}: {}", row.integrity_status, row.integrity_message)
            },
            row.note.clone(),
            row.tags_text.clone(),
        ];
        for (column, value) in values.into_iter().enumerate() {
            worksheet
                .write_string_with_format(line, column as u16, &value, data)
                .map_err(|err| err.to_string())?;
        }
    }
    worksheet
        .set_freeze_panes(1, 0)
        .map_err(|err| err.to_string())?;
    worksheet
        .autofilter(
            0,
            0,
            report.transfers.len() as u32,
            (columns.len() - 1) as u16,
        )
        .map_err(|err| err.to_string())?;
    for (column, width) in [
        14.0, 12.0, 28.0, 20.0, 28.0, 20.0, 18.0, 18.0, 16.0, 16.0, 28.0, 36.0, 28.0,
    ]
    .into_iter()
    .enumerate()
    {
        worksheet
            .set_column_width(column as u16, width)
            .map_err(|err| err.to_string())?;
    }
    Ok(())
}

fn report_export_grouped_xlsx(
    report: &ReportResult,
    path: &str,
    use_current: bool,
) -> StorageResult<ReportExportResult> {
    let mut workbook = Workbook::new();
    let language = report.filters.language.as_str();
    let report_title = regional_report_title(&report.title, language, &report.filters.region);
    let worksheet = workbook
        .add_worksheet()
        .set_name(report_label(language, "Report"))
        .map_err(|err| err.to_string())?;
    let title = report_title_format();
    let header = report_header_format();
    let data = report_data_format();
    let amount = report_amount_format();
    let total = report_final_amount_format();
    worksheet
        .merge_range(0, 0, 0, 2, &report_title, &title)
        .map_err(|err| err.to_string())?;
    let header_row = write_missing_rates_row(worksheet, report, 2)?;
    worksheet
        .write_string_with_format(header_row, 0, report_label(language, "Category"), &header)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_string_with_format(header_row, 1, report_label(language, "Operations"), &header)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_string_with_format(header_row, 2, format!("{} ({})", report_label(language, "Amount"), report.base_currency), &header)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_string_with_format(
            header_row + 1,
            2,
            report_amounts_note(&report.filters.totals_mode, &report.filters.language),
            &report_note_format(),
        )
        .map_err(|err| err.to_string())?;
    // Every period record has one category, so the total is the records total.
    let total_value = money_value(if use_current {
        report.summary.records_total_current
    } else {
        report.summary.records_total_fixed
    });
    for (index, row) in report.categories.iter().enumerate() {
        let line = header_row + 2 + index as u32;
        let amount_value = shown_amount(use_current, row.total_base, row.total_current, row.incomplete);
        worksheet
            .write_string_with_format(line, 0, row_name(language, &category_name(language, &row.category), amount_value, use_current && row.incomplete), &data)
            .map_err(|err| err.to_string())?;
        worksheet
            .write_number_with_format(line, 1, row.operations_count as f64, &data)
            .map_err(|err| err.to_string())?;
        write_shown_amount(worksheet, line, 2, amount_value, &amount)?;
    }
    let total_row = header_row + 2 + report.categories.len() as u32;
    worksheet
        .write_string_with_format(total_row, 0, report_label(language, "Total"), &total)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_number_with_format(total_row, 2, total_value, &total)
        .map_err(|err| err.to_string())?;
    worksheet
        .set_freeze_panes(header_row + 1, 0)
        .map_err(|err| err.to_string())?;
    worksheet
        .autofilter(header_row, 0, total_row, 2)
        .map_err(|err| err.to_string())?;
    for (column, width) in [30.0, 16.0, 18.0].into_iter().enumerate() {
        worksheet
            .set_column_width(column as u16, width)
            .map_err(|err| err.to_string())?;
    }
    write_report_transfer_sheet(&mut workbook, report, &header, &data, use_current)?;
    let bytes = workbook.save_to_buffer().map_err(|err| err.to_string())?;
    atomic_replace(Path::new(path), &bytes)?;
    Ok(ReportExportResult {
        exported_rows: (report.categories.len() + report.transfers.len()) as i64,
        path: path.to_owned(),
    })
}

fn write_report_summary_sheet(
    workbook: &mut Workbook,
    report: &ReportResult,
    header: &Format,
    data: &Format,
    amount: &Format,
    total: &Format,
) -> StorageResult<()> {
    let total_amount = report_final_amount_format();
    let use_current = report.filters.totals_mode.eq_ignore_ascii_case("current");
    let worksheet = workbook
        .add_worksheet()
        .set_name(report_label(&report.filters.language, "Yearly Report"))
        .map_err(|err| err.to_string())?;
    worksheet
        .write_string_with_format(0, 0, report_label(&report.filters.language, "Month"), header)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_string_with_format(0, 1, format!("{} ({})", report_label(&report.filters.language, "Income"), report.base_currency), header)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_string_with_format(
            0,
            2,
            format!("{} ({})", report_label(&report.filters.language, "Expenses"), report.base_currency),
            header,
        )
        .map_err(|err| err.to_string())?;
    worksheet
        .set_row_height(0, 20.0)
        .map_err(|err| err.to_string())?;
    for (index, row) in report.monthly.iter().enumerate() {
        let line = (index + 1) as u32;
        worksheet
            .write_string_with_format(line, 0, row.named(&report.filters.language, &row.month, use_current), data)
            .map_err(|err| err.to_string())?;
        write_shown_amount(worksheet, line, 1, row.shown_income(use_current), amount)?;
        write_shown_amount(worksheet, line, 2, row.shown_expenses(use_current), amount)?;
    }
    let total_row = (report.monthly.len() + 1) as u32;
    worksheet
        .write_string_with_format(total_row, 0, report_label(&report.filters.language, "Total"), total)
        .map_err(|err| err.to_string())?;
    worksheet
        .write_number_with_format(
            total_row,
            1,
            money_value(
                report
                    .monthly
                    .iter()
                    .map(|row| {
                        if use_current {
                            row.income_current
                        } else {
                            row.income
                        }
                    })
                    .sum::<i64>(),
            ),
            &total_amount,
        )
        .map_err(|err| err.to_string())?;
    worksheet
        .write_number_with_format(
            total_row,
            2,
            money_value(
                report
                    .monthly
                    .iter()
                    .map(|row| {
                        if use_current {
                            row.expenses_current
                        } else {
                            row.expenses
                        }
                    })
                    .sum::<i64>(),
            ),
            &total_amount,
        )
        .map_err(|err| err.to_string())?;
    worksheet
        .set_freeze_panes(1, 0)
        .map_err(|err| err.to_string())?;
    worksheet
        .autofilter(0, 0, total_row, 2)
        .map_err(|err| err.to_string())?;
    for (column, width) in [16.0, 18.0, 20.0].into_iter().enumerate() {
        worksheet
            .set_column_width(column as u16, width)
            .map_err(|err| err.to_string())?;
    }
    Ok(())
}

fn write_report_category_sheet(
    workbook: &mut Workbook,
    report: &ReportResult,
    header: &Format,
    data: &Format,
    amount: &Format,
) -> StorageResult<()> {
    let use_current = report.filters.totals_mode.eq_ignore_ascii_case("current");
    let worksheet = workbook
        .add_worksheet()
        .set_name(report_label(&report.filters.language, "By Category"))
        .map_err(|err| err.to_string())?;
    for (column, value) in ["Category", "Operations", "Amount"].into_iter().enumerate() {
        worksheet
            .write_string_with_format(0, column as u16, report_label(&report.filters.language, value), header)
            .map_err(|err| err.to_string())?;
    }
    for (index, row) in report.categories.iter().enumerate() {
        let line = (index + 1) as u32;
        let shown = shown_amount(use_current, row.total_base, row.total_current, row.incomplete);
        let name = row_name(&report.filters.language, &category_name(&report.filters.language, &row.category), shown, use_current && row.incomplete);
        worksheet
            .write_string_with_format(line, 0, name, data)
            .map_err(|err| err.to_string())?;
        worksheet
            .write_number_with_format(line, 1, row.operations_count as f64, data)
            .map_err(|err| err.to_string())?;
        write_shown_amount(worksheet, line, 2, shown, amount)?;
    }
    worksheet
        .set_freeze_panes(1, 0)
        .map_err(|err| err.to_string())?;
    worksheet
        .autofilter(0, 0, report.categories.len() as u32, 2)
        .map_err(|err| err.to_string())?;
    for (column, width) in [30.0, 16.0, 18.0].into_iter().enumerate() {
        worksheet
            .set_column_width(column as u16, width)
            .map_err(|err| err.to_string())?;
    }
    Ok(())
}

fn write_report_tag_sheet(
    workbook: &mut Workbook,
    report: &ReportResult,
    header: &Format,
    data: &Format,
    amount: &Format,
) -> StorageResult<()> {
    let use_current = report.filters.totals_mode.eq_ignore_ascii_case("current");
    let worksheet = workbook
        .add_worksheet()
        .set_name(report_label(&report.filters.language, "By Tag"))
        .map_err(|err| err.to_string())?;
    for (column, value) in ["Tag", "Operations", "Amount"].into_iter().enumerate() {
        worksheet
            .write_string_with_format(0, column as u16, report_label(&report.filters.language, value), header)
            .map_err(|err| err.to_string())?;
    }
    for (index, row) in report.tags.iter().enumerate() {
        let line = (index + 1) as u32;
        let shown = shown_amount(use_current, row.total_base, row.total_current, row.incomplete);
        let name = row_name(&report.filters.language, &row.tag, shown, use_current && row.incomplete);
        worksheet
            .write_string_with_format(line, 0, name, data)
            .map_err(|err| err.to_string())?;
        worksheet
            .write_number_with_format(line, 1, row.operations_count as f64, data)
            .map_err(|err| err.to_string())?;
        write_shown_amount(worksheet, line, 2, shown, amount)?;
    }
    worksheet
        .set_freeze_panes(1, 0)
        .map_err(|err| err.to_string())?;
    worksheet
        .autofilter(0, 0, report.tags.len() as u32, 2)
        .map_err(|err| err.to_string())?;
    for (column, width) in [30.0, 16.0, 18.0].into_iter().enumerate() {
        worksheet
            .set_column_width(column as u16, width)
            .map_err(|err| err.to_string())?;
    }
    Ok(())
}

fn write_report_debt_sheet(
    workbook: &mut Workbook,
    report: &ReportResult,
    header: &Format,
    data: &Format,
    amount: &Format,
) -> StorageResult<()> {
    let worksheet = workbook
        .add_worksheet()
        .set_name(report_label(&report.filters.language, "Debts"))
        .map_err(|err| err.to_string())?;
    let headers = [
        "Contact",
        "Type",
        "Status",
        "Created",
        "Closed",
        "Currency",
        "Total",
        "Remaining",
        "Settled",
        "Progress %",
    ];
    for (column, value) in headers.into_iter().enumerate() {
        worksheet
            .write_string_with_format(0, column as u16, report_label(&report.filters.language, value), header)
            .map_err(|err| err.to_string())?;
    }
    for (index, row) in report.debts.iter().enumerate() {
        let line = (index + 1) as u32;
        let region = report.filters.region.as_str();
        let created_at = pdf_date(&row.created_at, region);
        let closed_at = row
            .closed_at
            .as_deref()
            .map(|value| pdf_date(value, region))
            .unwrap_or_else(|| "-".to_owned());
        let values = [
            &row.contact_name,
            &report_label(&report.filters.language, &row.kind),
            &report_label(&report.filters.language, &row.status),
            &created_at,
            &closed_at,
            &row.currency,
        ];
        for (column, value) in values.into_iter().enumerate() {
            worksheet
                .write_string_with_format(line, column as u16, value, data)
                .map_err(|err| err.to_string())?;
        }
        for (column, value) in [
            (6, row.total_amount),
            (7, row.remaining_amount),
            (8, row.settled_amount),
        ] {
            worksheet
                .write_number_with_format(line, column, money_value(value), amount)
                .map_err(|err| err.to_string())?;
        }
        worksheet
            .write_number_with_format(line, 9, row.progress_percent, amount)
            .map_err(|err| err.to_string())?;
    }
    worksheet
        .set_freeze_panes(1, 0)
        .map_err(|err| err.to_string())?;
    worksheet
        .autofilter(0, 0, report.debts.len() as u32, 9)
        .map_err(|err| err.to_string())?;
    for (column, width) in [24.0, 14.0, 14.0, 14.0, 14.0, 12.0, 16.0, 16.0, 16.0, 14.0]
        .into_iter()
        .enumerate()
    {
        worksheet
            .set_column_width(column as u16, width)
            .map_err(|err| err.to_string())?;
    }
    Ok(())
}
