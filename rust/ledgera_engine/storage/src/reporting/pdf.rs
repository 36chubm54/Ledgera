//! A report as a PDF file.

use super::*;

#[derive(Debug, Clone)]
pub(super) struct PdfLayoutRow {
    cells: Vec<String>,
    widths: Vec<f32>,
    style: PdfRowStyle,
    merged: bool,
}

const PDF_PAGE_WIDTH_PT: f32 = 841.89;
const PDF_PAGE_HEIGHT_PT: f32 = 595.28;
const PDF_MARGIN_PT: f32 = 34.0;
const PDF_CONTENT_TOP_PT: f32 = 540.0;
const PDF_CONTENT_BOTTOM_PT: f32 = 42.0;
pub(super) const PDF_CONTENT_WIDTH_PT: f32 = PDF_PAGE_WIDTH_PT - (PDF_MARGIN_PT * 2.0);

pub(super) fn pdf_layout_row(
    cells: Vec<String>,
    widths: &[f32],
    style: PdfRowStyle,
    merged: bool,
) -> PdfLayoutRow {
    PdfLayoutRow {
        cells,
        widths: widths.to_vec(),
        style,
        merged,
    }
}

pub(super) fn pdf_date(value: &str, region: &str) -> String {
    let parts = value.split('-').collect::<Vec<_>>();
    if parts.len() == 3
        && parts
            .iter()
            .all(|part| part.chars().all(|c| c.is_ascii_digit()))
    {
        // Keep in step with RegionFormatRuntime.datePattern in the Kotlin UI.
        match region.to_ascii_uppercase().as_str() {
            "US" | "PH" => format!("{}/{}/{}", parts[1], parts[2], parts[0]),
            "JP" | "CN" | "KR" | "TW" => format!("{}-{}-{}", parts[0], parts[1], parts[2]),
            "AU" | "GB" | "IE" | "IN" | "NZ" | "ZA" => {
                format!("{}/{}/{}", parts[2], parts[1], parts[0])
            }
            _ => format!("{}.{}.{}", parts[2], parts[1], parts[0]),
        }
    } else {
        value.to_owned()
    }
}

fn is_month_first_region(region: &str) -> bool {
    matches!(region.to_ascii_uppercase().as_str(), "US" | "PH")
}

/// `YYYY-MM` month in the region's order, matching `DateValidation.formatYearMonthForDisplay`.
pub(super) fn pdf_month(value: &str, region: &str) -> String {
    let parts = value.split('-').collect::<Vec<_>>();
    if parts.len() == 2
        && parts
            .iter()
            .all(|part| part.chars().all(|c| c.is_ascii_digit()))
    {
        if is_month_first_region(region) {
            format!("{}/{}", parts[1], parts[0])
        } else {
            format!("{}-{}", parts[0], parts[1])
        }
    } else {
        value.to_owned()
    }
}

pub(super) fn pdf_money(value: f64, currency: &str, signed: bool) -> String {
    let absolute = format!("{:.2}", value.abs());
    let mut parts = absolute.split('.');
    let integer = parts.next().unwrap_or("0");
    let decimal = parts.next().unwrap_or("00");
    let grouped = integer
        .chars()
        .rev()
        .enumerate()
        .fold(String::new(), |mut output, (index, character)| {
            if index > 0 && index % 3 == 0 {
                output.push('\u{202f}');
            }
            output.push(character);
            output
        })
        .chars()
        .rev()
        .collect::<String>();
    let sign = if value < 0.0 {
        "\u{2212}"
    } else if signed && value > 0.0 {
        "+"
    } else {
        ""
    };
    format!("{sign}{grouped}.{decimal}\u{00a0}{currency}")
}

fn pdf_transfer_amount(value: f64, currency: &str, include_currency: bool) -> String {
    if include_currency {
        pdf_money(value, currency, false)
    } else {
        pdf_money(value, "", false)
            .trim_end_matches('\u{00a0}')
            .to_owned()
    }
}

fn pdf_amount(value: f64, currency: &str) -> String {
    pdf_money(value, currency, true)
}

/// The note of a transfer's commission only names its transfer, for the program to find it by.
/// A page for people goes without it; the XLSX and CSV files keep it.
pub(super) fn pdf_note(note: &str) -> &str {
    let number = note
        .trim()
        .strip_prefix("[transfer:")
        .and_then(|rest| rest.strip_suffix(']'));
    match number {
        Some(number) if number.parse::<i64>().is_ok() => "",
        _ => note,
    }
}

fn pdf_rate(value: &str) -> String {
    let Ok(parsed) = value.parse::<f64>() else {
        return value.to_owned();
    };
    let rounded = format!("{parsed:.6}");
    rounded
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

fn nice_axis_step(span: f64) -> f64 {
    let raw = (span / 6.0).max(1.0);
    let exponent = raw.log10().floor();
    let base = 10_f64.powf(exponent);
    let normalized = raw / base;
    let multiplier = if normalized <= 1.0 {
        1.0
    } else if normalized <= 2.0 {
        2.0
    } else if normalized <= 5.0 {
        5.0
    } else {
        10.0
    };
    multiplier * base
}

/// Debt kinds and statuses are stored lowercase ("debt", "open"); labels are keyed capitalized.
fn capitalized(value: &str) -> String {
    let mut characters = value.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}

/// Axis tick with the same thin-space thousands grouping and minus sign as [`pdf_money`].
pub(super) fn axis_tick_label(value: f64) -> String {
    if value.abs() < 0.000_001 {
        return "0".to_owned();
    }
    let text = if value.fract().abs() < 0.000_001 {
        format!("{:.0}", value.abs())
    } else {
        format!("{:.2}", value.abs())
    };
    let (integer, decimal) = match text.split_once('.') {
        Some((integer, decimal)) => (integer, Some(decimal)),
        None => (text.as_str(), None),
    };
    let mut grouped = String::new();
    for (index, character) in integer.chars().enumerate() {
        if index > 0 && (integer.len() - index) % 3 == 0 {
            grouped.push('\u{202f}');
        }
        grouped.push(character);
    }
    if let Some(decimal) = decimal {
        grouped.push('.');
        grouped.push_str(decimal);
    }
    if value < 0.0 {
        format!("\u{2212}{grouped}")
    } else {
        grouped
    }
}

pub(super) fn build_pdf_presentation_data(
    report: &ReportResult,
    use_current: bool,
    tag_colors: &HashMap<String, String>,
) -> PdfPresentationData {
    let language = report.filters.language.as_str();
    let amount = |fixed: i64, current: i64| if use_current { current } else { fixed };
    let income = report
        .operations
        .iter()
        .filter(|operation| operation.kind == "income")
        .map(|operation| amount(operation.amount_base, operation.amount_current).abs())
        .sum::<i64>();
    let expenses = report
        .operations
        .iter()
        .filter(|operation| operation.kind != "income")
        .map(|operation| amount(operation.amount_base, operation.amount_current).abs())
        .sum::<i64>();
    let opening_balance = report.summary.initial_balance;
    let final_balance = amount(
        report.summary.final_balance_fixed,
        report.summary.final_balance_current,
    );
    let balance_delta = final_balance - opening_balance;
    let mut capital_dynamics = Vec::with_capacity(report.monthly.len() + 1);
    capital_dynamics.push(PdfPresentationCapitalPoint {
        month: report_label(language, "Opening"),
        value: money_value(opening_balance),
        x: 0.0,
        position: 0.0,
        label: pdf_money(money_value(opening_balance), &report.base_currency, false),
    });
    let mut capital = opening_balance;
    let mut capital_changes = BTreeMap::<String, i64>::new();
    for month in &report.monthly {
        *capital_changes.entry(month.month.clone()).or_default() +=
            amount(month.income, month.income_current) - amount(month.expenses, month.expenses_current);
    }
    // For one wallet a transfer is money in or out, though the monthly totals leave it out.
    for transfer in report.transfers.iter().filter(|row| row.integrity_status == "ok") {
        let change = if report.filters.wallet_id == Some(transfer.from_wallet_id) {
            -amount(transfer.source_amount_base, transfer.source_amount_current)
        } else if report.filters.wallet_id == Some(transfer.to_wallet_id) {
            amount(transfer.target_amount_base, transfer.target_amount_current)
        } else {
            continue;
        };
        if let Some(month) = month_key(&transfer.date) {
            *capital_changes.entry(month).or_default() += change;
        }
    }
    for (month, change) in &capital_changes {
        capital += change;
        capital_dynamics.push(PdfPresentationCapitalPoint {
            month: pdf_month(month, &report.filters.region),
            value: money_value(capital),
            x: 0.0,
            position: 0.0,
            label: pdf_money(money_value(capital), &report.base_currency, false),
        });
    }
    let mut capital_axis_ticks = Vec::new();
    if let (Some(minimum), Some(maximum)) = (
        capital_dynamics
            .iter()
            .map(|point| point.value)
            .reduce(f64::min),
        capital_dynamics
            .iter()
            .map(|point| point.value)
            .reduce(f64::max),
    ) {
        let initial_step = nice_axis_step(maximum - minimum);
        let initial_axis_min = if minimum < 0.0 {
            (minimum / initial_step).floor() * initial_step
        } else {
            0.0
        };
        let initial_axis_max = if maximum > 0.0 {
            (maximum / initial_step).ceil() * initial_step
        } else {
            0.0
        };
        let step = nice_axis_step(initial_axis_max - initial_axis_min);
        let axis_min = if minimum < 0.0 {
            (minimum / step).floor() * step
        } else {
            0.0
        };
        let axis_max = if maximum > 0.0 {
            (maximum / step).ceil() * step
        } else {
            0.0
        };
        let axis_span = (axis_max - axis_min).max(step);
        let tick_count = ((axis_span / step).round() as usize).clamp(1, 6);
        capital_axis_ticks = (0..=tick_count)
            .map(|index| {
                let value = axis_min + index as f64 * step;
                PdfPresentationAxisTick {
                    label: axis_tick_label(value),
                    position: (value - axis_min) / axis_span,
                }
            })
            .collect();
        let last_index = capital_dynamics.len().saturating_sub(1);
        for (index, point) in capital_dynamics.iter_mut().enumerate() {
            point.x = if last_index == 0 {
                372.0
            } else {
                24.0 + index as f64 * 696.0 / last_index as f64
            };
            point.position = (point.value - axis_min) / axis_span;
        }
    }

    let mut labels = [
            ("capital_dynamics", "Capital dynamics"),
            ("monthly_closing_capital", "Monthly closing capital"),
            ("opening_balance", "Opening balance"),
            ("income", "Income"),
            ("expenses", "Expenses"),
            ("all_income", "all income"),
            ("all_expenses", "all expenses"),
            ("final_balance", "Final balance"),
            ("by_month", "By month"),
            ("month", "Month"),
            ("net", "Net"),
            ("tags", "Tags"),
            ("tag", "Tag"),
            ("operations", "Operations"),
            ("amount", "Amount"),
            ("debts", "Debts"),
            ("contact", "Contact"),
            ("kind", "Kind"),
            ("status", "Status"),
            ("currency", "Currency"),
            ("total", "Total"),
            ("remaining", "Remaining"),
            ("progress", "Progress"),
            ("categories", "Categories"),
            ("category", "Category"),
            ("no_operations", "No operations in the selected period"),
            ("date", "Date"),
            ("type", "Type"),
            ("tags_note", "Tags / note"),
            ("transfers", "Transfers"),
            ("id", "ID"),
            ("from", "From"),
            ("sent", "Sent"),
            ("to", "To"),
            ("received", "Received"),
            ("rate", "Rate"),
            ("commission", "Commission"),
            ("note", "Note"),
            ("generated", "Generated in Ledgera"),
            ("generated_at", "Generated"),
            ("page", "Page"),
            ("operations_count", "Operations:"),
            ("current", "Current"),
            ("fixed", "Fixed"),
            ("sum", "Sum"),
        ]
        .into_iter()
        .map(|(key, source)| (key.to_owned(), report_label(language, source)))
        .collect::<HashMap<_, _>>();
    labels.insert(
        "month_axis".to_owned(),
        if is_month_first_region(&report.filters.region) {
            "MM/YYYY".to_owned()
        } else {
            "YYYY-MM".to_owned()
        },
    );

    PdfPresentationData {
        missing_note: missing_rates_note(report).unwrap_or_default(),
        labels,
        title: localized_report_title(&report.title, language),
        heading: report_label(
            language,
            report
                .title
                .split_once(" (")
                .map_or(report.title.as_str(), |(heading, _)| heading),
        ),
        period: match (&report.filters.period_start, &report.filters.period_end) {
            (Some(start), Some(end)) if start == end => pdf_date(start, &report.filters.region),
            (Some(start), Some(end)) => format!("{} - {}", pdf_date(start, &report.filters.region), pdf_date(end, &report.filters.region)),
            (Some(start), None) => pdf_date(start, &report.filters.region),
            (None, Some(end)) => pdf_date(end, &report.filters.region),
            (None, None) => report_label(language, "All dates"),
        },
        period_start: report.filters.period_start.clone(),
        period_end: report.filters.period_end.clone(),
        generated_at: current_local_timestamp_text(),
        base_currency: report.base_currency.clone(),
        mode: report_label(language, if use_current { "Current" } else { "Fixed" }),
        rates_label: report_label(
            language,
            if use_current {
                "Rates: export date"
            } else {
                "Rates: operation date"
            },
        ),
        grouped: report.filters.group_by_category,
        theme: ReportPdfTheme::default(),
        kpis: PdfPresentationKpis {
            opening_balance: pdf_money(money_value(opening_balance), &report.base_currency, true),
            income: pdf_money(money_value(income), &report.base_currency, true),
            expenses: pdf_money(money_value(-expenses), &report.base_currency, true),
            final_balance: pdf_money(money_value(final_balance), &report.base_currency, true),
            balance_delta: pdf_money(money_value(balance_delta), &report.base_currency, true),
            balance_delta_positive: balance_delta >= 0,
            income_count: report
                .operations
                .iter()
                .filter(|operation| operation.kind == "income")
                .count(),
            expense_count: report
                .operations
                .iter()
                .filter(|operation| operation.kind != "income")
                .count(),
        },
        capital_dynamics,
        capital_axis_ticks,
        operations: report
            .operations
            .iter()
            .map(|operation| PdfPresentationOperation {
                date: pdf_date(&operation.date, &report.filters.region),
                type_label: report_label(language, &operation.type_label),
                kind: operation.kind.clone(),
                category: category_name(language, &operation.category),
                tags: operation
                    .tags_text
                    .split_whitespace()
                    .map(|tag| {
                        let label = tag.trim_start_matches('#').to_owned();
                        let color = tag_colors
                            .get(&label.to_lowercase())
                            .cloned()
                            .unwrap_or_else(|| "#00695C".to_owned());
                        PdfPresentationTagChip { label, color }
                    })
                    .collect(),
                note: pdf_note(&operation.note).to_owned(),
                amount: pdf_layout_row_value(operation, use_current, &report.base_currency),
                amount_current: pdf_amount(
                    money_value(operation.amount_current),
                    &report.base_currency,
                ),
            })
            .collect(),
        transfers: report
            .transfers
            .iter()
            .map(|transfer| {
                let source_base = shown_amount(
                    use_current,
                    transfer.source_amount_base,
                    transfer.source_amount_current,
                    transfer.source_incomplete,
                );
                let target_base = shown_amount(
                    use_current,
                    transfer.target_amount_base,
                    transfer.target_amount_current,
                    transfer.target_incomplete,
                );
                let status = if transfer.integrity_status == "ok" {
                    report_label(language, "OK")
                } else {
                    format!("{}: {}", transfer.integrity_status, transfer.integrity_message)
                };
                let include_transfer_currency = transfer.source_currency != transfer.target_currency
                    || !transfer
                        .source_currency
                        .eq_ignore_ascii_case(&report.base_currency);
                PdfPresentationTransfer {
                    transfer_id: transfer.transfer_id,
                    date: pdf_date(&transfer.date, &report.filters.region),
                    from_wallet: format!(
                        "{} (#{})",
                        transfer.from_wallet_name, transfer.from_wallet_id
                    ),
                    to_wallet: format!(
                        "{} (#{})",
                        transfer.to_wallet_name, transfer.to_wallet_id
                    ),
                    source_amount: pdf_transfer_amount(
                        money_value(transfer.source_amount),
                        &transfer.source_currency,
                        include_transfer_currency,
                    ),
                    target_amount: pdf_transfer_amount(
                        money_value(transfer.target_amount),
                        &transfer.target_currency,
                        include_transfer_currency,
                    ),
                    source_base_amount: pdf_shown_amount(source_base, &report.base_currency, false),
                    target_base_amount: pdf_shown_amount(target_base, &report.base_currency, false),
                    historical_rate: pdf_rate(&transfer.historical_rate),
                    commission: if transfer.commission_amount > 0 {
                        pdf_money(
                            money_value(transfer.commission_amount),
                            &transfer.commission_currency,
                            false,
                        )
                    } else {
                        "—".to_owned()
                    },
                    status,
                    note: [transfer.note.as_str(), transfer.tags_text.as_str()]
                        .into_iter()
                        .filter(|value| !value.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · "),
                }
            })
            .collect(),
        monthly: report
            .monthly
            .iter()
            .map(|month| {
                let income = amount(month.income, month.income_current);
                let expenses = amount(month.expenses, month.expenses_current);
                PdfPresentationMonthly {
                    month: month.named(
                        language,
                        &pdf_month(&month.month, &report.filters.region),
                        use_current,
                    ),
                    income: pdf_shown_amount(month.shown_income(use_current), &report.base_currency, true),
                    expenses: pdf_shown_amount(
                        month.shown_expenses(use_current).map(|minor| -minor),
                        &report.base_currency,
                        true,
                    ),
                    net: pdf_money(money_value(income - expenses), &report.base_currency, true),
                    net_positive: income >= expenses,
                }
            })
            .collect(),
        categories: report
            .categories
            .iter()
            .map(|category| {
                let shown =
                    shown_amount(use_current, category.total_base, category.total_current, category.incomplete);
                PdfPresentationCategory {
                    category: row_name(language, &category_name(language, &category.category), shown, use_current && category.incomplete),
                    operations_count: category.operations_count,
                    amount: pdf_shown_amount(shown, &report.base_currency, true),
                }
            })
            .collect(),
        tags: report
            .tags
            .iter()
            .map(|tag| {
                let shown =
                    shown_amount(use_current, tag.total_base, tag.total_current, tag.incomplete);
                PdfPresentationTag {
                    tag: row_name(language, &tag.tag, shown, use_current && tag.incomplete),
                    operations_count: tag.operations_count,
                    amount: pdf_shown_amount(shown, &report.base_currency, true),
                }
            })
            .collect(),
        debts: report
            .debts
            .iter()
            .map(|debt| PdfPresentationDebt {
                contact: debt.contact_name.clone(),
                kind: report_label(language, &capitalized(&debt.kind)),
                status: report_label(language, &capitalized(&debt.status)),
                currency: debt.currency.clone(),
                total: pdf_money(money_value(debt.total_amount), &debt.currency, false),
                remaining: pdf_money(money_value(debt.remaining_amount), &debt.currency, false),
                settled: pdf_money(money_value(debt.settled_amount), &debt.currency, false),
                progress_percent: debt.progress_percent,
                progress_label: format!("{:.0}% {}", debt.progress_percent, report_label(language, "paid")),
            })
            .collect(),
    }
}

fn pdf_layout_row_value(row: &ReportOperationRow, use_current: bool, base: &str) -> String {
    pdf_shown_amount(row.shown(use_current), base, true)
}

fn pdf_layout_section(rows: &mut Vec<PdfLayoutRow>, title: &str, widths: &[f32]) {
    rows.push(pdf_layout_row(
        vec![title.to_owned()],
        widths,
        PdfRowStyle::Section,
        true,
    ));
}

fn build_pdf_statement_sections(report: &ReportResult, use_current: bool) -> Vec<PdfLayoutRow> {
    let presentation = build_pdf_presentation_data(report, use_current, &HashMap::new());
    let language = report.filters.language.as_str();
    let overview_widths = [PDF_CONTENT_WIDTH_PT / 4.0; 4];
    let table_widths = [85.0, 92.0, 226.0, 190.0, 181.0];
    let transfer_widths = [52.0, 70.0, 130.0, 130.0, 145.0, 78.0, 78.0, 91.0];
    let monthly_widths = [155.0, 205.0, 205.0, 201.0];
    let compact_widths = [360.0, 120.0, 294.0];
    let mut rows = Vec::new();
    rows.push(pdf_layout_row(
        vec![presentation.title.clone()],
        &overview_widths,
        PdfRowStyle::Title,
        true,
    ));
    if let Some(note) = missing_rates_note(report) {
        rows.push(pdf_layout_row(vec![note], &overview_widths, PdfRowStyle::Note, true));
    }
    rows.push(pdf_layout_row(
        vec![format!(
            "{} · {}",
            report_label(language, if use_current { "Current" } else { "Fixed" }),
            report_amounts_note(&report.filters.totals_mode, &report.filters.language)
        )],
        &overview_widths,
        PdfRowStyle::Note,
        true,
    ));

    let final_balance = if use_current {
        report.summary.final_balance_current
    } else {
        report.summary.final_balance_fixed
    };
    rows.push(pdf_layout_row(
        vec![
            report_label(language, "Opening balance"),
            report_label(language, "Income"),
            report_label(language, "Expenses"),
            report_label(language, "Net worth"),
        ],
        &overview_widths,
        PdfRowStyle::Header,
        false,
    ));
    rows.push(pdf_layout_row(
        vec![
            presentation.kpis.opening_balance.clone(),
            presentation.kpis.income.clone(),
            presentation.kpis.expenses.clone(),
            presentation.kpis.final_balance.clone(),
        ],
        &overview_widths,
        PdfRowStyle::Balance,
        false,
    ));
    rows.push(pdf_layout_row(
        vec![format!(
            "{}: {} · {}: {} · {}: {}",
            report_label(language, "Operations"), report.summary.records_count,
            report_label(language, "Transfers"), report.summary.transfers_count,
            report_label(language, "Currency"), report.base_currency
        )],
        &overview_widths,
        PdfRowStyle::Note,
        true,
    ));

    pdf_layout_section(&mut rows, &report_label(language, "Operations"), &table_widths);
    rows.push(pdf_layout_row(
        ["Date", "Type", "Category", "Tags", "Amount"]
            .map(|label| report_label(language, label))
            .to_vec(),
        &table_widths,
        PdfRowStyle::Header,
        false,
    ));
    if report.operations.is_empty() {
        rows.push(pdf_layout_row(
            vec![report_label(language, "No operations in the selected period")],
            &table_widths,
            PdfRowStyle::Note,
            true,
        ));
    } else {
        for operation in &presentation.operations {
            rows.push(pdf_layout_row(
                vec![
                    operation.date.clone(),
                    operation.type_label.clone(),
                    operation.category.clone(),
                    operation
                        .tags
                        .iter()
                        .map(|tag| format!("#{}", tag.label))
                        .collect::<Vec<_>>()
                        .join(" "),
                    operation.amount.clone(),
                ],
                &table_widths,
                PdfRowStyle::Data,
                false,
            ));
        }
    }
    rows.push(pdf_layout_row(
        vec![
            report_label(language, "Subtotal"),
            String::new(),
            String::new(),
            String::new(),
            pdf_money(
                if use_current {
                    money_value(report.summary.records_total_current)
                } else {
                    money_value(report.summary.records_total_fixed)
                },
                &report.base_currency,
                true,
            ),
        ],
        &table_widths,
        PdfRowStyle::Subtotal,
        false,
    ));
    rows.push(pdf_layout_row(
        vec![
            report_label(language, "Final balance"),
            String::new(),
            String::new(),
            String::new(),
            pdf_money(money_value(final_balance), &report.base_currency, true),
        ],
        &table_widths,
        PdfRowStyle::Final,
        false,
    ));

    if !report.transfers.is_empty() {
        pdf_layout_section(&mut rows, &report_label(language, "Transfers"), &transfer_widths);
        rows.push(pdf_layout_row(
            [
                "#",
                "Date",
                "From",
                "To",
                "Amounts",
                "Rate",
                "Commission",
                "Status",
            ]
            .map(|label| report_label(language, label))
            .to_vec(),
            &transfer_widths,
            PdfRowStyle::Header,
            false,
        ));
        for transfer in &report.transfers {
            let source_base = shown_amount(
            use_current,
            transfer.source_amount_base,
            transfer.source_amount_current,
            transfer.source_incomplete,
        );
            let target_base = shown_amount(
            use_current,
            transfer.target_amount_base,
            transfer.target_amount_current,
            transfer.target_incomplete,
        );
            let commission = if transfer.commission_amount > 0 {
                pdf_money(
                    money_value(transfer.commission_amount),
                    &transfer.commission_currency,
                    false,
                )
            } else {
                "—".to_owned()
            };
            let status = if transfer.integrity_status == "ok" {
                report_label(language, "OK")
            } else {
                format!("Error\n{}", transfer.integrity_message)
            };
            rows.push(pdf_layout_row(
                vec![
                    format!("#{}", transfer.transfer_id),
                    pdf_date(&transfer.date, &report.filters.region),
                    format!(
                        "{} (#{})",
                        transfer.from_wallet_name, transfer.from_wallet_id
                    ),
                    format!("{} (#{})", transfer.to_wallet_name, transfer.to_wallet_id),
                    format!(
                        "{}: {}\n{}: {}\n{}: {} / {}",
                        report_label(language, "Source amount"),
                        pdf_money(money_value(transfer.source_amount), &transfer.source_currency, false),
                        report_label(language, "Target amount"),
                        pdf_money(money_value(transfer.target_amount), &transfer.target_currency, false),
                        report_label(language, "Amount"),
                        pdf_shown_amount(source_base, &report.base_currency, false),
                        pdf_shown_amount(target_base, &report.base_currency, false),
                    ),
                    transfer.historical_rate.clone(),
                    commission,
                    status,
                ],
                &transfer_widths,
                PdfRowStyle::Data,
                false,
            ));
            if !transfer.note.is_empty() || !transfer.tags_text.is_empty() {
                rows.push(pdf_layout_row(
                    vec![format!(
                        "{}{}",
                        transfer.note,
                        if transfer.tags_text.is_empty() {
                            String::new()
                        } else {
                            format!(" · {}", transfer.tags_text)
                        }
                    )],
                    &transfer_widths,
                    PdfRowStyle::Note,
                    true,
                ));
            }
        }
    }

    pdf_layout_section(&mut rows, &report_label(language, "Monthly"), &monthly_widths);
    rows.push(pdf_layout_row(
        ["Month", "Income", "Expenses", "Net"]
            .map(|label| report_label(language, label))
            .to_vec(),
        &monthly_widths,
        PdfRowStyle::Header,
        false,
    ));
    if report.monthly.is_empty() {
        rows.push(pdf_layout_row(
            vec![report_label(language, "No monthly data in the selected period")],
            &monthly_widths,
            PdfRowStyle::Note,
            true,
        ));
    } else {
        for month in &report.monthly {
            let income = if use_current {
                month.income_current
            } else {
                month.income
            };
            let expenses = if use_current {
                month.expenses_current
            } else {
                month.expenses
            };
            rows.push(pdf_layout_row(
                vec![
                    month.named(language, &month.month, use_current),
                    pdf_shown_amount(month.shown_income(use_current), &report.base_currency, true),
                    pdf_shown_amount(
                        month.shown_expenses(use_current).map(|minor| -minor),
                        &report.base_currency,
                        true,
                    ),
                    pdf_money(money_value(income - expenses), &report.base_currency, true),
                ],
                &monthly_widths,
                PdfRowStyle::Data,
                false,
            ));
        }
    }

    if !report.categories.is_empty() {
        pdf_layout_section(&mut rows, &report_label(language, "Categories"), &compact_widths);
        rows.push(pdf_layout_row(
            ["Category", "Operations", "Amount"]
                .map(|label| report_label(language, label))
                .to_vec(),
            &compact_widths,
            PdfRowStyle::Header,
            false,
        ));
        for category in &report.categories {
            let amount = shown_amount(use_current, category.total_base, category.total_current, category.incomplete);
            rows.push(pdf_layout_row(
                vec![
                    row_name(language, &category.category, amount, use_current && category.incomplete),
                    category.operations_count.to_string(),
                    pdf_shown_amount(amount, &report.base_currency, true),
                ],
                &compact_widths,
                PdfRowStyle::Data,
                false,
            ));
        }
    }
    if !report.tags.is_empty() {
        pdf_layout_section(&mut rows, &report_label(language, "Tags"), &compact_widths);
        rows.push(pdf_layout_row(
            ["Tag", "Operations", "Amount"]
                .map(|label| report_label(language, label))
                .to_vec(),
            &compact_widths,
            PdfRowStyle::Header,
            false,
        ));
        for tag in &report.tags {
            let amount = shown_amount(use_current, tag.total_base, tag.total_current, tag.incomplete);
            rows.push(pdf_layout_row(
                vec![
                    row_name(language, &format!("#{}", tag.tag), amount, use_current && tag.incomplete),
                    tag.operations_count.to_string(),
                    pdf_shown_amount(amount, &report.base_currency, true),
                ],
                &compact_widths,
                PdfRowStyle::Data,
                false,
            ));
        }
    }
    if !report.debts.is_empty() {
        pdf_layout_section(&mut rows, &report_label(language, "Debts"), &monthly_widths);
        rows.push(pdf_layout_row(
            ["Contact", "Status", "Total", "Remaining"]
                .map(|label| report_label(language, label))
                .to_vec(),
            &monthly_widths,
            PdfRowStyle::Header,
            false,
        ));
        for debt in &report.debts {
            rows.push(pdf_layout_row(
                vec![
                    format!("{} · {}", debt.contact_name, report_label(language, &debt.kind)),
                    report_label(language, &debt.status),
                    pdf_money(money_value(debt.total_amount), &debt.currency, false),
                    pdf_money(money_value(debt.remaining_amount), &debt.currency, false),
                ],
                &monthly_widths,
                PdfRowStyle::Data,
                false,
            ));
        }
    }
    rows
}

fn build_pdf_grouped_sections(report: &ReportResult, use_current: bool) -> Vec<PdfLayoutRow> {
    let widths = [460.0, 120.0, 194.0];
    let language = report.filters.language.as_str();
    let mut rows = vec![pdf_layout_row(
        vec![localized_report_title(&report.title, language)],
        &widths,
        PdfRowStyle::Title,
        true,
    )];
    if let Some(note) = missing_rates_note(report) {
        rows.push(pdf_layout_row(vec![note], &widths, PdfRowStyle::Note, true));
    }
    rows.push(pdf_layout_row(
        vec![report_amounts_note(&report.filters.totals_mode, &report.filters.language)],
        &widths,
        PdfRowStyle::Note,
        true,
    ));
    pdf_layout_section(&mut rows, &report_label(language, "Categories"), &widths);
    rows.push(pdf_layout_row(
        ["Category", "Operations", "Amount"]
            .map(|label| report_label(language, label))
            .to_vec(),
        &widths,
        PdfRowStyle::Header,
        false,
    ));
    // Every period record has one category, so the total is the records total.
    let total = if use_current {
        report.summary.records_total_current
    } else {
        report.summary.records_total_fixed
    };
    for category in &report.categories {
        let amount = shown_amount(use_current, category.total_base, category.total_current, category.incomplete);
        rows.push(pdf_layout_row(
            vec![
                row_name(language, &category.category, amount, use_current && category.incomplete),
                category.operations_count.to_string(),
                pdf_shown_amount(amount, &report.base_currency, true),
            ],
            &widths,
            PdfRowStyle::Data,
            false,
        ));
    }
    rows.push(pdf_layout_row(
        vec![
            report_label(language, "Total"),
            String::new(),
            pdf_money(money_value(total), &report.base_currency, true),
        ],
        &widths,
        PdfRowStyle::Final,
        false,
    ));
    if !report.transfers.is_empty() {
        let statement = build_pdf_statement_sections(report, use_current);
        rows.extend(statement.into_iter().filter(|row| {
            row.cells.first().is_some_and(|value| value == &report_label(language, "Transfers"))
                || row.widths == [52.0, 70.0, 130.0, 130.0, 145.0, 78.0, 78.0, 91.0]
        }));
    }
    rows
}

pub(super) fn render_pdf_document(title: &str, rows: &[PdfLayoutRow]) -> StorageResult<Vec<u8>> {
    let font_bytes = load_report_font()?;
    let font = ParsedFont::from_bytes(&font_bytes, 0, &mut Vec::new())
        .ok_or_else(|| "unable to parse report font".to_owned())?;
    let mut document = PdfDocument::new(title);
    let _page_height = PDF_PAGE_HEIGHT_PT;
    document.metadata.info.author = "Ledgera".to_owned();
    document.metadata.info.creator = "Ledgera Rust report exporter".to_owned();
    document.metadata.info.subject = "Financial statement".to_owned();
    document.metadata.info.keywords = vec!["Ledgera".to_owned(), "statement".to_owned()];
    let font_id = document.add_font(&font);
    let page_rows = paginate_pdf_layout_rows(rows);
    let total_pages = page_rows.len().max(1);
    let pages = page_rows
        .iter()
        .enumerate()
        .map(|(index, page_rows)| {
            let mut ops = Vec::new();
            append_pdf_page_chrome(&mut ops, title, index + 1, total_pages, &font_id);
            let mut y = PDF_CONTENT_TOP_PT;
            for row in page_rows {
                append_pdf_layout_row(&mut ops, row, PDF_MARGIN_PT, y, &font_id);
                y -= pdf_layout_row_height(row);
            }
            PdfPage::new(Mm(297.0), Mm(210.0), ops)
        })
        .collect::<Vec<_>>();
    Ok(document
        .with_pages(pages)
        .save(&PdfSaveOptions::default(), &mut Vec::new()))
}

fn paginate_pdf_layout_rows(rows: &[PdfLayoutRow]) -> Vec<Vec<&PdfLayoutRow>> {
    let mut pages = Vec::new();
    let mut current = Vec::new();
    let mut y = PDF_CONTENT_TOP_PT;
    let mut repeat_header: Option<&PdfLayoutRow> = None;
    for row in rows {
        let height = pdf_layout_row_height(row);
        if y - height < PDF_CONTENT_BOTTOM_PT && !current.is_empty() {
            pages.push(current);
            current = Vec::new();
            y = PDF_CONTENT_TOP_PT;
            if !matches!(
                row.style,
                PdfRowStyle::Header | PdfRowStyle::Title | PdfRowStyle::Section
            )
                && let Some(header) = repeat_header {
                    let header_height = pdf_layout_row_height(header);
                    current.push(header);
                    y -= header_height;
                }
        }
        current.push(row);
        y -= height;
        if matches!(row.style, PdfRowStyle::Header) {
            repeat_header = Some(row);
        }
    }
    if !current.is_empty() {
        pages.push(current);
    }
    pages
}

fn pdf_layout_row_height(row: &PdfLayoutRow) -> f32 {
    let base = match row.style {
        PdfRowStyle::Title => 28.0,
        PdfRowStyle::Section => 22.0,
        PdfRowStyle::Header | PdfRowStyle::Note => 20.0,
        _ => 18.0,
    };
    if row.merged {
        return base;
    }
    let lines = row
        .cells
        .iter()
        .zip(row.widths.iter())
        .map(|(cell, width)| wrap_pdf_lines(cell, ((*width / 4.4) as usize).max(8)).len())
        .max()
        .unwrap_or(1);
    base.max(lines as f32 * 10.0 + 8.0)
}

fn append_pdf_page_chrome(
    ops: &mut Vec<Op>,
    title: &str,
    page: usize,
    total_pages: usize,
    font_id: &printpdf::FontId,
) {
    ops.push(Op::SetFillColor {
        col: Color::Rgb(Rgb::new(0.12, 0.28, 0.24, None)),
    });
    ops.push(Op::SetFont {
        font: PdfFontHandle::External(font_id.clone()),
        size: Pt(9.5),
    });
    ops.push(Op::StartTextSection);
    ops.push(Op::SetTextCursor {
        pos: Point::new(Pt(PDF_MARGIN_PT).into(), Pt(571.0).into()),
    });
    ops.push(Op::ShowText {
        items: vec![TextItem::Text(title.to_owned())],
    });
    ops.push(Op::SetTextCursor {
        pos: Point::new(
            Pt(PDF_PAGE_WIDTH_PT - PDF_MARGIN_PT - 55.0).into(),
            Pt(571.0).into(),
        ),
    });
    ops.push(Op::ShowText {
        items: vec![TextItem::Text(format!("{page} / {total_pages}"))],
    });
    ops.push(Op::SetTextCursor {
        pos: Point::new(Pt(PDF_MARGIN_PT).into(), Pt(22.0).into()),
    });
    ops.push(Op::ShowText {
        items: vec![TextItem::Text("Ledgera · Financial statement".to_owned())],
    });
    ops.push(Op::EndTextSection);
}

fn append_pdf_layout_row(
    ops: &mut Vec<Op>,
    row: &PdfLayoutRow,
    left: f32,
    top: f32,
    font_id: &printpdf::FontId,
) {
    let height = pdf_layout_row_height(row);
    let fill = match row.style {
        PdfRowStyle::Title => (232.0, 225.0, 239.0),
        PdfRowStyle::Header => (221.0, 217.0, 227.0),
        PdfRowStyle::Note => (246.0, 244.0, 247.0),
        PdfRowStyle::Balance => (239.0, 246.0, 243.0),
        PdfRowStyle::Subtotal => (231.0, 242.0, 235.0),
        PdfRowStyle::Final => (218.0, 239.0, 232.0),
        PdfRowStyle::Section => (207.0, 226.0, 218.0),
        PdfRowStyle::Data => (255.0, 255.0, 255.0),
    };
    let text_color = if matches!(row.style, PdfRowStyle::Header | PdfRowStyle::Section) {
        (31.0, 31.0, 31.0)
    } else {
        (48.0, 48.0, 48.0)
    };
    let widths = if row.merged {
        vec![row.widths.iter().sum()]
    } else {
        row.widths.clone()
    };
    let cell_count = if row.merged { 1 } else { row.cells.len() };
    let mut x = left;
    for cell_index in 0..cell_count {
        let width = widths.get(cell_index).copied().unwrap_or(0.0);
        ops.push(Op::SetFillColor {
            col: Color::Rgb(Rgb::new(
                fill.0 / 255.0,
                fill.1 / 255.0,
                fill.2 / 255.0,
                None,
            )),
        });
        ops.push(Op::SetOutlineColor {
            col: Color::Rgb(Rgb::new(0.74, 0.72, 0.76, None)),
        });
        ops.push(Op::SetOutlineThickness { pt: Pt(0.35) });
        ops.push(Op::DrawRectangle {
            rectangle: Rect {
                x: Pt(x),
                y: Pt(top - height),
                width: Pt(width),
                height: Pt(height),
                mode: Some(PaintMode::FillStroke),
                winding_order: None,
            },
        });
        let value = row.cells.get(cell_index).cloned().unwrap_or_default();
        let lines = wrap_pdf_lines(&value, ((width / 4.4) as usize).max(8));
        let font_size = match row.style {
            PdfRowStyle::Title => 13.0,
            PdfRowStyle::Header => 8.8,
            PdfRowStyle::Section => 10.0,
            PdfRowStyle::Note => 7.8,
            _ => 8.0,
        };
        ops.push(Op::SetFillColor {
            col: Color::Rgb(Rgb::new(
                text_color.0 / 255.0,
                text_color.1 / 255.0,
                text_color.2 / 255.0,
                None,
            )),
        });
        ops.push(Op::SetFont {
            font: PdfFontHandle::External(font_id.clone()),
            size: Pt(font_size),
        });
        ops.push(Op::StartTextSection);
        for (line_index, line) in lines.iter().enumerate() {
            let centered =
                row.merged || matches!(row.style, PdfRowStyle::Header | PdfRowStyle::Section);
            let right = !centered && cell_index + 1 == cell_count;
            let text_width = line.chars().count() as f32 * font_size * 0.48;
            let text_x = if row.merged {
                left + (width - text_width).max(0.0) / 2.0
            } else if centered {
                x + (width - text_width).max(0.0) / 2.0
            } else if right {
                x + width - 4.0 - text_width
            } else {
                x + 5.0
            };
            let text_y = if centered {
                top - height / 2.0 - font_size / 2.0 - line_index as f32 * 9.0
            } else {
                top - 11.0 - line_index as f32 * 9.0
            };
            ops.push(Op::SetTextCursor {
                pos: Point::new(Pt(text_x).into(), Pt(text_y).into()),
            });
            ops.push(Op::ShowText {
                items: vec![TextItem::Text(line.clone())],
            });
        }
        ops.push(Op::EndTextSection);
        x += width;
    }
}

pub(super) fn wrap_pdf_lines(value: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for source_line in value.lines() {
        let mut current = String::new();
        for word in source_line.split_whitespace() {
            let separator = usize::from(!current.is_empty());
            if current.chars().count() + separator + word.chars().count() > max_chars
                && !current.is_empty()
            {
                lines.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
        if !current.is_empty() || source_line.is_empty() {
            lines.push(std::mem::take(&mut current));
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    if lines.len() > 2 {
        lines.truncate(2);
        let last = lines.last_mut().expect("two lines exist");
        let mut chars = last.chars().collect::<Vec<_>>();
        if chars.len() >= max_chars.max(2) {
            chars.truncate(max_chars.max(2) - 1);
        }
        *last = chars.into_iter().collect::<String>().trim_end().to_owned() + "…";
    }
    lines
}

pub fn report_export_pdf(
    db_path: &str,
    filters: &ReportFilters,
    path: &str,
) -> StorageResult<ReportExportResult> {
    report_export_pdf_themed(db_path, filters, path, &ReportPdfTheme::default())
}

/// Same as [`report_export_pdf`], drawn in the given theme colors (Typst renderer only).
#[allow(unreachable_code)]
pub fn report_export_pdf_themed(
    db_path: &str,
    filters: &ReportFilters,
    path: &str,
    theme: &ReportPdfTheme,
) -> StorageResult<ReportExportResult> {
    #[cfg(not(feature = "typst-pdf"))]
    let _ = theme;
    let report = report_generate(db_path, filters)?;
    let use_current = report.filters.totals_mode.eq_ignore_ascii_case("current");
    #[cfg(not(feature = "typst-pdf"))]
    let sections = if report.filters.group_by_category {
        build_pdf_grouped_sections(&report, use_current)
    } else {
        build_pdf_statement_sections(&report, use_current)
    };
    #[cfg(feature = "typst-pdf")]
    let tag_colors = load_report_tag_colors(db_path)?;
    #[cfg(feature = "typst-pdf")]
    let pdf = typst_renderer::render(&report, use_current, &tag_colors, theme).map_err(unbuilt_report)?;
    #[cfg(not(feature = "typst-pdf"))]
    let pdf = render_pdf_document(&report.title, &sections).map_err(unbuilt_report)?;
    atomic_replace(Path::new(path), &pdf)?;
    return Ok(ReportExportResult {
        // As in the other formats: the rows of the main table, not those of the summaries.
        exported_rows: (report.transfers.len()
            + if report.filters.group_by_category { report.categories.len() } else { report.operations.len() })
            as i64,
        path: path.to_owned(),
    });
    if report.filters.group_by_category {
        return report_export_grouped_pdf(&report, path, use_current);
    }
    let mut rows = vec![
        PdfReportRow::merged(report.title.clone(), PdfRowStyle::Title),
        PdfReportRow::new(
            ["Date", "Type", "Category", "Amount", "Tags"],
            PdfRowStyle::Header,
        ),
        PdfReportRow::merged(
            report_amounts_note(&report.filters.totals_mode, &report.filters.language),
            PdfRowStyle::Note,
        ),
    ];
    rows.push(PdfReportRow::new(
        [
            String::new(),
            report.summary.balance_label.clone(),
            String::new(),
            format!("{:.2}", money_value(report.summary.initial_balance)),
            String::new(),
        ],
        PdfRowStyle::Balance,
    ));
    for row in &report.operations {
        rows.push(PdfReportRow::new(
            [
                row.date.clone(),
                row.type_label.clone(),
                row.category.clone(),
                format!(
                    "{:.2}",
                    money_value(if use_current {
                        row.amount_current
                    } else {
                        row.amount_base
                    }),
                ),
                row.tags_text.clone(),
            ],
            PdfRowStyle::Data,
        ));
    }
    rows.push(PdfReportRow::new(
        [
            String::new(),
            "Subtotal".to_owned(),
            String::new(),
            format!(
                "{:.2}",
                money_value(if use_current {
                    report.summary.records_total_current
                } else {
                    report.summary.records_total_fixed
                }),
            ),
            String::new(),
        ],
        PdfRowStyle::Subtotal,
    ));
    rows.push(PdfReportRow::new(
        [
            String::new(),
            "Final balance".to_owned(),
            String::new(),
            format!(
                "{:.2}",
                money_value(if use_current {
                    report.summary.final_balance_current
                } else {
                    report.summary.final_balance_fixed
                }),
            ),
            String::new(),
        ],
        PdfRowStyle::Final,
    ));
    append_pdf_transfer_section(&mut rows, &report, use_current);
    rows.push(PdfReportRow::merged(
        "Monthly summary".to_owned(),
        PdfRowStyle::Section,
    ));
    rows.push(PdfReportRow::new(
        ["Month", "Income", "Expenses", "", ""],
        PdfRowStyle::Header,
    ));
    for row in &report.monthly {
        rows.push(PdfReportRow::new(
            [
                row.month.clone(),
                format!(
                    "{:.2}",
                    money_value(if use_current {
                        row.income_current
                    } else {
                        row.income
                    }),
                ),
                format!(
                    "{:.2}",
                    money_value(if use_current {
                        row.expenses_current
                    } else {
                        row.expenses
                    }),
                ),
                String::new(),
                String::new(),
            ],
            PdfRowStyle::Data,
        ));
    }
    if !report.categories.is_empty() {
        rows.push(PdfReportRow::merged(
            "Category summary".to_owned(),
            PdfRowStyle::Section,
        ));
        rows.push(PdfReportRow::new(
            ["Category", "Operations", "Amount", "", ""],
            PdfRowStyle::Header,
        ));
        for row in &report.categories {
            rows.push(PdfReportRow::new(
                [
                    row.category.clone(),
                    row.operations_count.to_string(),
                    format!(
                        "{:.2}",
                        money_value(if use_current {
                            row.total_current
                        } else {
                            row.total_base
                        }),
                    ),
                    String::new(),
                    String::new(),
                ],
                PdfRowStyle::Data,
            ));
        }
    }
    if !report.tags.is_empty() {
        rows.push(PdfReportRow::merged(
            "Tag summary".to_owned(),
            PdfRowStyle::Section,
        ));
        rows.push(PdfReportRow::new(
            ["Tag", "Operations", "Amount", "", ""],
            PdfRowStyle::Header,
        ));
        for row in &report.tags {
            rows.push(PdfReportRow::new(
                [
                    row.tag.clone(),
                    row.operations_count.to_string(),
                    format!(
                        "{:.2}",
                        money_value(if use_current {
                            row.total_current
                        } else {
                            row.total_base
                        }),
                    ),
                    String::new(),
                    String::new(),
                ],
                PdfRowStyle::Data,
            ));
        }
    }
    if !report.debts.is_empty() {
        rows.push(PdfReportRow::merged(
            "Debts".to_owned(),
            PdfRowStyle::Section,
        ));
        rows.push(PdfReportRow::new(
            ["Contact", "Type", "Status", "Total", "Remaining"],
            PdfRowStyle::Header,
        ));
        for row in &report.debts {
            rows.push(PdfReportRow::new(
                [
                    row.contact_name.clone(),
                    row.kind.clone(),
                    row.status.clone(),
                    format!("{:.2} {}", money_value(row.total_amount), row.currency),
                    format!("{:.2} {}", money_value(row.remaining_amount), row.currency),
                ],
                PdfRowStyle::Data,
            ));
        }
    }
    let font_bytes = load_report_font()?;
    let font = ParsedFont::from_bytes(&font_bytes, 0, &mut Vec::new())
        .ok_or_else(|| "unable to parse report font".to_owned())?;
    let mut document = PdfDocument::new(&report.title);
    let font_id = document.add_font(&font);
    let pages = render_pdf_report_pages(&rows, &font_id);
    let pages = if pages.is_empty() {
        vec![PdfPage::new(Mm(210.0), Mm(297.0), vec![])]
    } else {
        pages
    };
    let pdf = document
        .with_pages(pages)
        .save(&PdfSaveOptions::default(), &mut Vec::new());
    atomic_replace(Path::new(path), &pdf)?;
    Ok(ReportExportResult {
        exported_rows: (report.operations.len() + report.transfers.len()) as i64,
        path: path.to_owned(),
    })
}

fn append_pdf_transfer_section(
    rows: &mut Vec<PdfReportRow>,
    report: &ReportResult,
    use_current: bool,
) {
    if report.transfers.is_empty() {
        return;
    }
    rows.push(PdfReportRow::merged(
        "Transfers".to_owned(),
        PdfRowStyle::Section,
    ));
    rows.push(PdfReportRow::new(
        [
            "Date",
            "Transfer",
            "Source -> Target",
            "Rate / Commission",
            "Status",
        ],
        PdfRowStyle::Header,
    ));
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
            "OK".to_owned()
        } else {
            format!("{}: {}", row.integrity_status, row.integrity_message)
        };
        rows.push(PdfReportRow::new(
            [
                row.date.clone(),
                format!("#{}", row.transfer_id),
                format!(
                    "{}: {:.2} {} -> {}: {:.2} {} (base {:.2} / {:.2})",
                    row.from_wallet_name,
                    money_value(row.source_amount),
                    row.source_currency,
                    row.to_wallet_name,
                    money_value(row.target_amount),
                    row.target_currency,
                    money_value(source_base.unwrap_or_default()),
                    money_value(target_base.unwrap_or_default())),
                format!("{} / commission {}", row.historical_rate, commission),
                status,
            ],
            PdfRowStyle::Data,
        ));
        if !row.note.is_empty() || !row.tags_text.is_empty() {
            rows.push(PdfReportRow::merged(
                format!("  {} {}", row.note, row.tags_text),
                PdfRowStyle::Note,
            ));
        }
    }
}

fn report_export_grouped_pdf(
    report: &ReportResult,
    path: &str,
    use_current: bool,
) -> StorageResult<ReportExportResult> {
    let mut rows = vec![
        PdfReportRow::merged(report.title.clone(), PdfRowStyle::Title),
        PdfReportRow::new(
            ["Category", "Operations", "Amount", "", ""],
            PdfRowStyle::Header,
        ),
        PdfReportRow::merged(
            report_amounts_note(&report.filters.totals_mode, &report.filters.language),
            PdfRowStyle::Note,
        ),
    ];
    // Every period record has one category, so the total is the records total.
    let total = if use_current {
        report.summary.records_total_current
    } else {
        report.summary.records_total_fixed
    };
    for row in &report.categories {
        let amount = shown_amount(use_current, row.total_base, row.total_current, row.incomplete);
        rows.push(PdfReportRow::new(
            [
                row.category.clone(),
                row.operations_count.to_string(),
                format!("{:.2}", money_value(amount.unwrap_or_default())),
                String::new(),
                String::new(),
            ],
            PdfRowStyle::Data,
        ));
    }
    rows.push(PdfReportRow::new(
        [
            "Total".to_owned(),
            String::new(),
            format!("{:.2}", money_value(total)),
            String::new(),
            String::new(),
        ],
        PdfRowStyle::Final,
    ));
    append_pdf_transfer_section(&mut rows, report, use_current);
    let font_bytes = load_report_font()?;
    let font = ParsedFont::from_bytes(&font_bytes, 0, &mut Vec::new())
        .ok_or_else(|| "unable to parse report font".to_owned())?;
    let mut document = PdfDocument::new(&report.title);
    let font_id = document.add_font(&font);
    let pages = render_pdf_report_pages(&rows, &font_id);
    let pdf = document
        .with_pages(pages)
        .save(&PdfSaveOptions::default(), &mut Vec::new());
    atomic_replace(Path::new(path), &pdf)?;
    Ok(ReportExportResult {
        exported_rows: (report.categories.len() + report.transfers.len()) as i64,
        path: path.to_owned(),
    })
}

#[derive(Debug, Clone, Copy)]
pub(super) enum PdfRowStyle {
    Title,
    Header,
    Note,
    Data,
    Balance,
    Subtotal,
    Final,
    Section,
}

#[derive(Debug, Clone)]
struct PdfReportRow {
    cells: Vec<String>,
    style: PdfRowStyle,
    merged: bool,
}

impl PdfReportRow {
    fn new<const N: usize>(cells: [impl Into<String>; N], style: PdfRowStyle) -> Self {
        Self {
            cells: cells.into_iter().map(Into::into).collect(),
            style,
            merged: false,
        }
    }

    fn merged(value: String, style: PdfRowStyle) -> Self {
        Self {
            cells: vec![value],
            style,
            merged: true,
        }
    }
}

fn render_pdf_report_pages(rows: &[PdfReportRow], font_id: &printpdf::FontId) -> Vec<PdfPage> {
    const LEFT: f32 = 36.0;
    const TOP: f32 = 806.0;
    const BOTTOM: f32 = 36.0;
    const WIDTHS: [f32; 5] = [84.0, 94.0, 147.0, 105.0, 93.0];
    const TOTAL_WIDTH: f32 = 523.0;

    let mut pages = Vec::new();
    let mut current = Vec::new();
    let mut y = TOP;
    let mut row_index = 0usize;
    let mut repeat_header: Option<&PdfReportRow> = None;
    while row_index < rows.len() {
        let row = &rows[row_index];
        let height = pdf_row_height(row, &WIDTHS);
        if y - height < BOTTOM && !current.is_empty() {
            pages.push(PdfPage::new(Mm(210.0), Mm(297.0), current));
            current = Vec::new();
            y = TOP;
            if !matches!(
                row.style,
                PdfRowStyle::Header | PdfRowStyle::Title | PdfRowStyle::Section
            )
                && let Some(header) = repeat_header {
                    append_pdf_row(&mut current, header, LEFT, y, &WIDTHS, TOTAL_WIDTH, font_id);
                    y -= pdf_row_height(header, &WIDTHS);
                }
        }
        append_pdf_row(&mut current, row, LEFT, y, &WIDTHS, TOTAL_WIDTH, font_id);
        y -= height;
        if matches!(row.style, PdfRowStyle::Header) {
            repeat_header = Some(row);
        }
        row_index += 1;
    }
    if !current.is_empty() {
        pages.push(PdfPage::new(Mm(210.0), Mm(297.0), current));
    }
    if pages.is_empty() {
        pages.push(PdfPage::new(Mm(210.0), Mm(297.0), vec![]));
    }
    pages
}

fn pdf_row_height(row: &PdfReportRow, widths: &[f32; 5]) -> f32 {
    let base = match row.style {
        PdfRowStyle::Title => 24.0,
        PdfRowStyle::Section => 20.0,
        PdfRowStyle::Header | PdfRowStyle::Note => 18.0,
        _ => 17.0,
    };
    if row.merged {
        return base;
    }
    row.cells
        .iter()
        .zip(widths.iter())
        .map(|(cell, width)| wrap_pdf_line(cell, ((*width / 4.4) as usize).max(8)).len())
        .max()
        .unwrap_or(1)
        .max(1) as f32
        * 10.0
        + 7.0
}

fn append_pdf_row(
    ops: &mut Vec<Op>,
    row: &PdfReportRow,
    left: f32,
    top: f32,
    widths: &[f32; 5],
    total_width: f32,
    font_id: &printpdf::FontId,
) {
    let height = pdf_row_height(row, widths);
    let fill = match row.style {
        PdfRowStyle::Title => (217.0, 234.0, 211.0),
        PdfRowStyle::Header => (211.0, 211.0, 211.0),
        PdfRowStyle::Note => (255.0, 255.0, 255.0),
        PdfRowStyle::Balance => (242.0, 242.0, 242.0),
        PdfRowStyle::Subtotal => (226.0, 240.0, 217.0),
        PdfRowStyle::Final => (255.0, 242.0, 204.0),
        PdfRowStyle::Section => (217.0, 234.0, 247.0),
        PdfRowStyle::Data => (255.0, 255.0, 255.0),
    };
    let text_color = if matches!(row.style, PdfRowStyle::Header) {
        (31.0, 31.0, 31.0)
    } else {
        (0.0, 0.0, 0.0)
    };
    let cell_count = if row.merged { 1 } else { 5 };
    let cell_widths = if row.merged {
        vec![total_width]
    } else {
        widths.to_vec()
    };
    let mut x = left;
    for (cell_index, &width) in cell_widths.iter().enumerate().take(cell_count) {
        ops.push(Op::SetFillColor {
            col: Color::Rgb(Rgb::new(
                fill.0 / 255.0,
                fill.1 / 255.0,
                fill.2 / 255.0,
                None,
            )),
        });
        ops.push(Op::SetOutlineColor {
            col: Color::Rgb(Rgb::new(0.55, 0.55, 0.55, None)),
        });
        ops.push(Op::SetOutlineThickness { pt: Pt(0.45) });
        ops.push(Op::DrawRectangle {
            rectangle: Rect {
                x: Pt(x),
                y: Pt(top - height),
                width: Pt(width),
                height: Pt(height),
                mode: Some(PaintMode::FillStroke),
                winding_order: None,
            },
        });
        let value = row.cells.get(cell_index).cloned().unwrap_or_default();
        let max_chars = ((width / 4.4) as usize).max(8);
        let lines = wrap_pdf_line(&value, max_chars);
        ops.push(Op::SetFillColor {
            col: Color::Rgb(Rgb::new(
                text_color.0 / 255.0,
                text_color.1 / 255.0,
                text_color.2 / 255.0,
                None,
            )),
        });
        let font_size = match row.style {
            PdfRowStyle::Title => 12.0,
            PdfRowStyle::Header => 8.5,
            PdfRowStyle::Section => 9.5,
            _ => 7.5,
        };
        ops.push(Op::SetFont {
            font: PdfFontHandle::External(font_id.clone()),
            size: Pt(font_size),
        });
        ops.push(Op::StartTextSection);
        for (line_index, line) in lines.iter().enumerate() {
            let align_center = row.merged || matches!(row.style, PdfRowStyle::Header);
            let align_right = !align_center && !row.merged && cell_index >= 3;
            let text_width = line.chars().count() as f32 * font_size * 0.48;
            let text_x = if row.merged {
                left + (total_width - text_width).max(0.0) / 2.0
            } else if align_center {
                x + (width - text_width).max(0.0) / 2.0
            } else if align_right {
                x + width - 4.0 - text_width
            } else {
                x + 4.0
            };
            let text_y = if align_center {
                top - height / 2.0 - font_size / 2.0 - line_index as f32 * 9.0
            } else {
                top - 11.0 - line_index as f32 * 9.0
            };
            ops.push(Op::SetTextCursor {
                pos: Point::new(Pt(text_x).into(), Pt(text_y).into()),
            });
            ops.push(Op::ShowText {
                items: vec![TextItem::Text(line.clone())],
            });
        }
        ops.push(Op::EndTextSection);
        x += width;
    }
}

pub(super) fn load_report_font() -> StorageResult<Vec<u8>> {
    const BUNDLED_FONT: &[u8] = include_bytes!("../../assets/DejaVuSans.ttf");
    if !BUNDLED_FONT.is_empty() {
        return Ok(BUNDLED_FONT.to_vec());
    }
    let mut candidates = Vec::new();
    if let Ok(path) = std::env::var("LEDGER_REPORT_FONT") {
        candidates.push(path);
    }
    candidates.extend([
        "C:/Windows/Fonts/arial.ttf".to_owned(),
        "C:/Windows/Fonts/segoeui.ttf".to_owned(),
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".to_owned(),
        "/usr/share/fonts/dejavu/DejaVuSans.ttf".to_owned(),
    ]);
    for path in candidates {
        if let Ok(bytes) = fs::read(path) {
            return Ok(bytes);
        }
    }
    Err("no Unicode report font found; set LEDGER_REPORT_FONT".to_owned())
}

fn wrap_pdf_line(value: &str, max_chars: usize) -> Vec<String> {
    if value.chars().count() <= max_chars {
        return vec![value.to_owned()];
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in value.split_whitespace() {
        let separator = if current.is_empty() { 0 } else { 1 };
        if current.chars().count() + separator + word.chars().count() > max_chars
            && !current.is_empty()
        {
            lines.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        vec![String::new()]
    } else {
        lines
    }
}
