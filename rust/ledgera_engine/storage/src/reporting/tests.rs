use super::*;
use crate::{
    create_currency_transfer, create_transfer, create_wallet, initialize_database,
    upsert_currency_rate, CurrencyRatePayload, CurrencyTransferCreatePayload,
    TransferCreatePayload, WalletCreatePayload,
};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn current_totals_round_the_sum_not_each_row() {
    let db_path = crate::test_support::wallet_series_test_db("report_current_rounding");
    crate::test_support::insert_series_wallet(&db_path, 2, "USD", 0.0, true);
    upsert_currency_rate(
        &db_path,
        &CurrencyRatePayload {
            base_currency: "KZT".to_owned(),
            currency: "USD".to_owned(),
            rate: "0.4".to_owned(),
            effective_date: "2026-01-01".to_owned(),
            source: "manual".to_owned(),
        },
    )
    .expect("save USD rate");
    for day in ["2026-01-02", "2026-01-03", "2026-01-04"] {
        crate::test_support::insert_series_record(&db_path, 2, "income", day, 0.01, "USD");
    }

    let report = report_generate(
        &db_path,
        &ReportFilters {
            wallet_id: Some(2),
            totals_mode: "current".to_owned(),
            group_by_category: true,
            ..ReportFilters::default()
        },
    )
    .expect("report");

    // Each row is 0.004 KZT and shows 0.00; the total is 0.012 and shows 0.01, as the
    // Python contract (sum, then round) gives.
    assert!(report.operations.iter().all(|row| row.amount_current == 0));
    assert_eq!(report.summary.records_total_current, 1);
    assert_eq!(report.summary.final_balance_current, 1);
    assert_eq!(report.categories[0].total_current, 1);
    assert_eq!(report.summary.records_total_fixed, 3);
    assert_eq!(report.summary.fx_difference, -2);

    crate::test_support::remove_test_db(&db_path);
}

#[test]
fn report_exposes_one_logical_transfer_without_double_counting() {
    let path = std::env::temp_dir().join(format!(
        "ledgera_report_transfer_{}.db",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let db_path = path.to_string_lossy().to_string();
    initialize_database(&db_path).expect("initialize database");
    let source = create_wallet(
        &db_path,
        &WalletCreatePayload {
            name: "Source".to_owned(),
            currency: "KZT".to_owned(),
            initial_balance: "100".to_owned(),
            allow_negative: false,
        },
    )
    .expect("create source");
    let target = create_wallet(
        &db_path,
        &WalletCreatePayload {
            name: "Target".to_owned(),
            currency: "KZT".to_owned(),
            initial_balance: "0".to_owned(),
            allow_negative: false,
        },
    )
    .expect("create target");
    create_transfer(
        &db_path,
        &TransferCreatePayload {
            from_wallet_id: source.id,
            to_wallet_id: target.id,
            date: "2026-01-02".to_owned(),
            amount: "25".to_owned(),
            currency: "KZT".to_owned(),
            note: "Move to target".to_owned(),
            commission_amount: "0".to_owned(),
            commission_currency: "KZT".to_owned(),
        },
    )
    .expect("create transfer");

    let all_wallets = report_generate(&db_path, &ReportFilters::default()).expect("report");
    assert_eq!(all_wallets.operations.len(), 0);
    assert_eq!(all_wallets.transfers.len(), 1);
    assert_eq!(all_wallets.summary.records_total_fixed, 0);
    assert_eq!(all_wallets.summary.transfer_net_fixed, 0);
    assert_eq!(all_wallets.summary.final_balance_fixed, 10000);
    assert_eq!(all_wallets.transfers[0].historical_rate, "1");
    assert_eq!(all_wallets.transfers[0].source_amount, 2500);
    assert_eq!(all_wallets.transfers[0].target_amount, 2500);

    let source_report = report_generate(
        &db_path,
        &ReportFilters {
            wallet_id: Some(source.id),
            ..ReportFilters::default()
        },
    )
    .expect("source report");
    assert_eq!(source_report.summary.transfer_net_fixed, -2500);
    assert_eq!(source_report.summary.final_balance_fixed, 7500);

    std::fs::remove_file(path).ok();
}

/// One wallet in tenge and one in dollars, which this device has no rate for.
fn report_db_without_a_rate(name: &str) -> String {
    let db_path = crate::test_support::wallet_series_test_db(name);
    crate::test_support::insert_series_wallet(&db_path, 2, "USD", 0.0, true);
    crate::test_support::insert_series_wallet(&db_path, 3, "KZT", 0.0, true);
    let add = crate::test_support::insert_series_record;
    add(&db_path, 2, "income", "2026-01-02", 10.0, "USD");
    add(&db_path, 3, "income", "2026-01-03", 700.0, "KZT");
    add(&db_path, 2, "expense", "2026-02-03", 4.0, "USD");
    rusqlite::Connection::open(&db_path)
        .unwrap()
        .execute("UPDATE records SET category = 'Trip' WHERE type = 'expense'", [])
        .unwrap();
    db_path
}

fn current(wallet_id: Option<i64>, group_by_category: bool) -> ReportFilters {
    ReportFilters {
        wallet_id,
        group_by_category,
        totals_mode: "current".to_owned(),
        ..ReportFilters::default()
    }
}

#[test]
fn a_missing_rate_leaves_its_amounts_out_and_is_named() {
    let db_path = report_db_without_a_rate("report_missing_rate");
    let report = report_generate(&db_path, &current(None, true)).expect("report");
    assert_eq!(report.missing_rates, ["USD"]);
    assert_eq!(report.summary.records_total_current, 70_000);
    // What has no rate is not worth nothing, so it makes no exchange difference either.
    assert_eq!(report.summary.fx_difference, 0);
    let rows = |row: &ReportOperationRow| (row.amount_current, row.incomplete);
    assert_eq!(report.operations.iter().map(rows).collect::<Vec<_>>(), [(0, true), (70_000, false), (0, true)]);
    let categories = |row: &ReportCategoryRow| (row.category.clone(), row.total_current, row.incomplete);
    assert_eq!(
        report.categories.iter().map(categories).collect::<Vec<_>>(),
        [("Test".to_owned(), 70_000, true), ("Trip".to_owned(), 0, true)]
    );
    let months = |row: &ReportMonthlyRow| (row.income_incomplete, row.expenses_incomplete);
    assert_eq!(report.monthly.iter().map(months).collect::<Vec<_>>(), [(true, false), (false, true)]);

    // A filter that does not reach the dollars has nothing to warn about.
    let tenge = report_generate(&db_path, &current(Some(3), false)).expect("report");
    assert!(tenge.missing_rates.is_empty());
    // At the operation's rate nothing is missing.
    let fixed = report_generate(&db_path, &ReportFilters::default()).expect("report");
    assert!(fixed.missing_rates.is_empty());
    assert_eq!(fixed.summary.records_total_fixed, 70_600);
    crate::test_support::remove_test_db(&db_path);
}

#[test]
fn a_report_file_names_the_categories_of_the_engine_in_its_language() {
    assert_eq!(category_name("ru", "Debt payment"), "Платёж по долгу");
    assert_eq!(category_name("kk-KZ", "Loan"), "Несие");
    assert_eq!(category_name("en", "Debt"), "Debt");
    assert_eq!(category_name("ru", "Trip"), "Trip");

    let db_path = report_db_without_a_rate("report_category_names");
    rusqlite::Connection::open(&db_path)
        .unwrap()
        .execute("UPDATE records SET category = 'Debt payment' WHERE type = 'expense'", [])
        .unwrap();
    crate::storage_clear_read_connection_cache();
    for grouped in [false, true] {
        let filters = ReportFilters { language: "ru".to_owned(), ..current(None, grouped) };
        let csv = crate::test_support::temp_test_path("ledgera_report_names", "csv");
        report_export_csv(&db_path, &filters, csv.to_str().unwrap()).expect("export csv");
        let xlsx = crate::test_support::temp_test_path("ledgera_report_names", "xlsx");
        let exported = report_export_xlsx(&db_path, &filters, xlsx.to_str().unwrap()).expect("export xlsx");
        let pdf = crate::test_support::temp_test_path("ledgera_report_names", "pdf");
        let printed = report_export_pdf(&db_path, &filters, pdf.to_str().unwrap()).expect("export pdf");
        std::fs::remove_file(&pdf).ok();
        assert_eq!(printed.exported_rows, exported.exported_rows);
        let report = report_generate(&db_path, &filters).expect("report");
        let presentation = build_pdf_presentation_data(&report, true, &HashMap::new());
        let texts = [
            std::fs::read_to_string(&csv).expect("read csv"),
            crate::test_support::xlsx_entry_text(&xlsx, "xl/sharedStrings.xml"),
            if grouped { presentation.categories.iter().map(|row| row.category.as_str()).collect() }
            else { presentation.operations.iter().map(|row| row.category.as_str()).collect::<String>() },
        ];
        for text in texts {
            assert!(text.contains("Платёж по долгу") && !text.contains("Debt payment"), "{text}");
        }
        for file in [csv, xlsx] {
            std::fs::remove_file(file).ok();
        }
    }
    crate::test_support::remove_test_db(&db_path);
}

#[test]
fn an_exported_report_says_what_it_leaves_out() {
    let db_path = report_db_without_a_rate("report_missing_export");
    for grouped in [false, true] {
        let filters = ReportFilters { language: "ru".to_owned(), ..current(None, grouped) };
        let note = "Отчёт неполный, нет курса: USD. Эти суммы не входят в итоги.";

        let csv = crate::test_support::temp_test_path("ledgera_report_missing", "csv");
        report_export_csv(&db_path, &filters, csv.to_str().unwrap()).expect("export csv");
        let text = std::fs::read_to_string(&csv).expect("read csv");
        assert!(text.lines().nth(1).unwrap().contains(note), "{text}");
        if grouped {
            assert!(text.contains("Test (неполно),2,700.00"), "{text}");
            assert!(text.contains("Trip,1,-\n"), "{text}");
        } else {
            assert!(text.contains(",Test,700.00,") && text.contains(",Trip,-,"), "{text}");
        }

        let xlsx = crate::test_support::temp_test_path("ledgera_report_missing", "xlsx");
        report_export_xlsx(&db_path, &filters, xlsx.to_str().unwrap()).expect("export xlsx");
        let strings = crate::test_support::xlsx_entry_text(&xlsx, "xl/sharedStrings.xml");
        assert!(strings.contains(note));
        let sheet = crate::test_support::xlsx_entry_text(&xlsx, "xl/worksheets/sheet1.xml");
        assert!(sheet.contains(if grouped { "autoFilter ref=\"A3:C7\"" } else { "autoFilter ref=\"A3:E10\"" }), "{sheet}");

        let report = report_generate(&db_path, &filters).expect("report");
        let presentation = build_pdf_presentation_data(&report, true, &HashMap::new());
        assert_eq!(presentation.missing_note, note);
        assert_eq!(presentation.operations[0].amount, "—");
        let pdf = crate::test_support::temp_test_path("ledgera_report_missing", "pdf");
        report_export_pdf(&db_path, &filters, pdf.to_str().unwrap()).expect("export pdf");
        for file in [csv, xlsx, pdf] {
            std::fs::remove_file(file).ok();
        }
    }
    crate::test_support::remove_test_db(&db_path);
}

#[test]
fn opening_balance_converts_foreign_wallets_or_names_the_missing_rate() {
    let db_path = crate::test_support::wallet_series_test_db("report_foreign_opening");
    let before = report_generate(&db_path, &ReportFilters::default()).expect("report");
    crate::test_support::insert_series_wallet(&db_path, 2, "USD", 0.0, true);
    crate::test_support::insert_series_wallet(&db_path, 3, "USD", 100.0, true);
    crate::storage_clear_read_connection_cache();
    let partial = report_generate(&db_path, &ReportFilters::default()).expect("no USD rate");
    assert_eq!(partial.missing_rates, ["USD"]);
    assert_eq!(partial.summary.initial_balance, before.summary.initial_balance);
    // A wallet with nothing on it needs no rate.
    let empty = ReportFilters {
        wallet_id: Some(2),
        ..ReportFilters::default()
    };
    let empty = report_generate(&db_path, &empty).expect("empty");
    assert_eq!((empty.summary.initial_balance, empty.missing_rates.len()), (0, 0));

    upsert_currency_rate(
        &db_path,
        &CurrencyRatePayload {
            base_currency: "KZT".to_owned(),
            currency: "USD".to_owned(),
            rate: "500".to_owned(),
            effective_date: "2026-01-01".to_owned(),
            source: "manual".to_owned(),
        },
    )
    .expect("save USD rate");
    for totals_mode in ["fixed", "current"] {
        let filters = ReportFilters {
            totals_mode: totals_mode.to_owned(),
            ..ReportFilters::default()
        };
        let all = report_generate(&db_path, &filters).expect("report").summary;
        assert_eq!(all.initial_balance, before.summary.initial_balance + 5_000_000);
        assert_eq!(all.final_balance_fixed, before.summary.final_balance_fixed + 5_000_000);
        let one = report_generate(
            &db_path,
            &ReportFilters {
                wallet_id: Some(3),
                ..filters
            },
        )
        .expect("wallet report")
        .summary;
        assert_eq!((one.initial_balance, one.final_balance_current), (5_000_000, 5_000_000));
    }
    crate::test_support::remove_test_db(&db_path);
}

#[test]
fn report_keeps_both_sides_of_a_foreign_currency_transfer() {
    let path = std::env::temp_dir().join(format!(
        "ledgera_report_fx_transfer_{}.db",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let db_path = path.to_string_lossy().to_string();
    initialize_database(&db_path).expect("initialize database");
    let source = create_wallet(
        &db_path,
        &WalletCreatePayload {
            name: "KZT source".to_owned(),
            currency: "KZT".to_owned(),
            initial_balance: "100000".to_owned(),
            allow_negative: false,
        },
    )
    .expect("create source");
    let target = create_wallet(
        &db_path,
        &WalletCreatePayload {
            name: "USD target".to_owned(),
            currency: "USD".to_owned(),
            initial_balance: "0".to_owned(),
            allow_negative: false,
        },
    )
    .expect("create target");
    upsert_currency_rate(
        &db_path,
        &CurrencyRatePayload {
            base_currency: "KZT".to_owned(),
            currency: "USD".to_owned(),
            rate: "500".to_owned(),
            effective_date: "2026-01-01".to_owned(),
            source: "manual".to_owned(),
        },
    )
    .expect("save USD rate");
    create_currency_transfer(
        &db_path,
        &CurrencyTransferCreatePayload {
            from_wallet_id: source.id,
            to_wallet_id: target.id,
            date: "2026-01-02".to_owned(),
            amount: "1000".to_owned(),
            amount_currency: "KZT".to_owned(),
            note: "Foreign transfer".to_owned(),
            commission_amount: "0".to_owned(),
            commission_currency: "KZT".to_owned(),
        },
    )
    .expect("create foreign transfer");

    let report = report_generate(&db_path, &ReportFilters::default()).expect("report");
    let row = report.transfers.first().expect("transfer row");
    let presentation = build_pdf_presentation_data(&report, false, &HashMap::new());
    let presentation_json = serde_json::to_string(&presentation).expect("presentation json");
    assert_eq!(report.transfers.len(), 1);
    assert_eq!(row.source_currency, "KZT");
    assert_eq!(row.target_currency, "USD");
    assert_eq!(row.source_amount, 100000);
    assert_eq!(row.target_amount, 200);
    assert_eq!(row.source_amount_base, 100000);
    assert_eq!(row.target_amount_base, 100000);
    assert_eq!(row.integrity_status, "ok");
    assert_eq!(report.summary.records_total_fixed, 0);
    assert_eq!(report.summary.transfer_net_fixed, 0);
    assert!(presentation_json.contains("\"mode\":\"Fixed\""));
    assert!(presentation_json.contains("\"source_amount\":\"1\u{202f}000.00\u{a0}KZT\""));
    assert!(presentation_json.contains("\"target_amount\":\"2.00\u{a0}USD\""));

    std::fs::remove_file(path).ok();
}

#[test]
fn pdf_dates_and_months_follow_the_ui_region_formats() {
    assert_eq!(pdf_date("2026-12-06", "KZ"), "06.12.2026");
    assert_eq!(pdf_date("2026-12-06", "us"), "12/06/2026");
    assert_eq!(pdf_date("2026-12-06", "GB"), "06/12/2026");
    assert_eq!(pdf_date("2026-12-06", "JP"), "2026-12-06");
    assert_eq!(pdf_date("not a date", "KZ"), "not a date");
    assert_eq!(pdf_month("2026-12", "KZ"), "2026-12");
    assert_eq!(pdf_month("2026-12", "US"), "12/2026");
    assert_eq!(report_label("ru", "Opening"), "Начало");
}

#[test]
fn export_title_uses_the_region_date_format() {
    let title = "Transaction statement (2026-01-01 - 2026-12-31)";
    assert_eq!(
        regional_report_title(title, "ru", "KZ"),
        "Выписка по операциям (01.01.2026 - 31.12.2026)"
    );
    assert_eq!(
        regional_report_title(title, "en", "US"),
        "Transaction statement (01/01/2026 - 12/31/2026)"
    );
    assert_eq!(
        regional_report_title("Transaction statement", "ru", "KZ"),
        "Выписка по операциям"
    );
}

#[test]
fn xlsx_and_csv_exports_show_title_and_debt_dates_in_the_region_format() {
    let db_path = crate::test_support::create_balance_test_db();
    {
        let conn = rusqlite::Connection::open(&db_path).expect("open test db");
        crate::test_support::insert_test_debt(&conn, 1, "Contact");
        conn.execute("UPDATE debts SET closed_at = '2026-01-20' WHERE id = 1", [])
            .expect("close debt");
    }
    let filters = ReportFilters {
        period_start: Some("2026-01-01".to_owned()),
        period_end: Some("2026-01-31".to_owned()),
        language: "ru".to_owned(),
        region: "KZ".to_owned(),
        ..ReportFilters::default()
    };

    let xlsx = crate::test_support::temp_test_path("ledgera_report_dates", "xlsx");
    report_export_xlsx(&db_path, &filters, xlsx.to_str().unwrap()).expect("export xlsx");
    let strings = crate::test_support::xlsx_entry_text(&xlsx, "xl/sharedStrings.xml");
    assert!(strings.contains("Выписка по операциям (01.01.2026 - 31.01.2026)"));
    assert!(strings.contains("05.01.2026"));
    assert!(strings.contains("20.01.2026"));
    assert!(!strings.contains("2026-01-05"));
    assert!(!strings.contains("2026-01-20"));

    let csv = crate::test_support::temp_test_path("ledgera_report_dates", "csv");
    report_export_csv(&db_path, &filters, csv.to_str().unwrap()).expect("export csv");
    let text = std::fs::read_to_string(&csv).expect("read csv");
    assert!(text.contains("Выписка по операциям (01.01.2026 - 31.01.2026)"));

    std::fs::remove_file(xlsx).ok();
    std::fs::remove_file(csv).ok();
    crate::test_support::remove_test_db(&db_path);
}

#[test]
fn pdf_theme_normalizes_colors_and_falls_back_per_field() {
    let theme = ReportPdfTheme {
        primary: " 5e4b8b ".to_owned(),
        surface: "#FFF".to_owned(),
        income: "#12345G".to_owned(),
        ..ReportPdfTheme::default()
    }
    .sanitized();
    let default = ReportPdfTheme::default();
    assert_eq!(theme.primary, "#5E4B8B");
    assert_eq!(theme.surface, default.surface);
    assert_eq!(theme.income, default.income);
    assert_eq!(theme.expense, default.expense);
}

#[test]
fn pdf_axis_ticks_group_thousands() {
    assert_eq!(axis_tick_label(0.0), "0");
    assert_eq!(axis_tick_label(250000.0), "250\u{202f}000");
    assert_eq!(axis_tick_label(-1500.5), "\u{2212}1\u{202f}500.50");
    assert_eq!(axis_tick_label(500.0), "500");
}

#[test]
fn pdf_presentation_shows_the_period_once_and_names_the_rate_mode() {
    let db_path = crate::test_support::create_balance_test_db();
    let filters = ReportFilters {
        period_start: Some("2026-01-01".to_owned()),
        period_end: Some("2026-01-04".to_owned()),
        language: "ru".to_owned(),
        ..ReportFilters::default()
    };
    let report = report_generate(&db_path, &filters).expect("report");
    let presentation = build_pdf_presentation_data(&report, false, &HashMap::new());
    assert_eq!(presentation.heading, "Выписка по операциям");
    assert_eq!(presentation.rates_label, "Курс: на дату операции");
    assert_eq!(presentation.theme, ReportPdfTheme::default());
    assert!(presentation.kpis.income_count > 0);
    assert!(
        presentation
            .monthly
            .iter()
            .all(|month| month.net_positive == !month.net.starts_with('\u{2212}'))
    );
    crate::test_support::remove_test_db(&db_path);
}

#[test]
fn pdf_leaves_out_the_mark_of_a_commission_and_keeps_notes() {
    assert_eq!(super::pdf::pdf_note(" [transfer:12] "), "");
    for note in ["", "Lunch", "fee for [transfer:1]", "[transfer:x]"] {
        assert_eq!(super::pdf::pdf_note(note), note);
    }
}

#[test]
fn pdf_money_uses_grouping_and_explicit_signs() {
    assert_eq!(
        pdf_money(1234567.8, "KZT", true),
        "+1\u{202f}234\u{202f}567.80\u{a0}KZT"
    );
    assert_eq!(
        pdf_money(-1234.5, "KZT", true),
        "\u{2212}1\u{202f}234.50\u{a0}KZT"
    );
    assert_eq!(pdf_money(0.0, "KZT", true), "0.00\u{a0}KZT");
}

#[test]
fn pdf_wrap_is_bounded_and_marks_truncation() {
    let lines = wrap_pdf_lines("one two three four five six seven", 10);
    assert_eq!(lines.len(), 2);
    assert!(lines.last().expect("last line").ends_with('…'));
}

#[test]
fn pdf_document_contains_landscape_metadata_and_selectable_text() {
    let widths = [PDF_CONTENT_WIDTH_PT];
    let rows = vec![pdf_layout_row(
        vec!["Выписка · 1\u{202f}234,50 ₸".to_owned()],
        &widths,
        PdfRowStyle::Title,
        true,
    )];
    let pdf = render_pdf_document("Transaction statement", &rows).expect("render pdf");
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/Author"));
    assert!(text.contains("/Title"));
    assert!(text.contains("/MediaBox"));
}

#[test]
fn a_category_or_tag_report_starts_from_zero() {
    let db_path = crate::test_support::wallet_series_test_db("report_slice_opening");
    crate::test_support::insert_series_wallet(&db_path, 2, "KZT", 1000.0, true);
    let add = crate::test_support::insert_series_record;
    add(&db_path, 2, "income", "2026-01-02", 500.0, "KZT");
    add(&db_path, 2, "expense", "2026-02-03", 30.0, "KZT");
    rusqlite::Connection::open(&db_path)
        .unwrap()
        .execute_batch(
            "UPDATE records SET category = 'Trip' WHERE type = 'expense';
             INSERT INTO tags (id, name, color) VALUES (901, 'sea', '#112233');
             INSERT INTO record_tags (record_id, tag_id)
             SELECT id, 901 FROM records WHERE type = 'expense';",
        )
        .unwrap();
    let period = ReportFilters {
        period_start: Some("2026-02-01".to_owned()),
        period_end: Some("2026-02-28".to_owned()),
        ..ReportFilters::default()
    };
    let whole = report_generate(&db_path, &period).expect("report").summary;
    assert_eq!((whole.initial_balance, whole.final_balance_fixed), (150_000, 147_000));
    for sliced in [
        ReportFilters { category: "Trip".to_owned(), ..period.clone() },
        ReportFilters { tag: "sea".to_owned(), ..period.clone() },
        ReportFilters { tag: "sea".to_owned(), ..ReportFilters::default() },
    ] {
        let summary = report_generate(&db_path, &sliced).expect("report").summary;
        assert_eq!(summary.records_total_fixed, -3_000);
        assert_eq!((summary.initial_balance, summary.final_balance_fixed), (0, -3_000));
    }
    crate::test_support::remove_test_db(&db_path);
}

#[test]
fn the_capital_chart_of_a_wallet_ends_at_its_final_balance() {
    let db_path = crate::test_support::wallet_series_test_db("report_wallet_chart");
    crate::test_support::insert_series_wallet(&db_path, 2, "KZT", 1000.0, true);
    crate::test_support::insert_series_wallet(&db_path, 3, "KZT", 0.0, true);
    crate::test_support::insert_series_record(&db_path, 2, "income", "2026-01-02", 500.0, "KZT");
    create_transfer(
        &db_path,
        &TransferCreatePayload {
            from_wallet_id: 2,
            to_wallet_id: 3,
            date: "2026-02-03".to_owned(),
            amount: "400".to_owned(),
            currency: "KZT".to_owned(),
            note: String::new(),
            commission_amount: "0".to_owned(),
            commission_currency: "KZT".to_owned(),
        },
    )
    .expect("create transfer");
    for totals_mode in ["fixed", "current"] {
        for (wallet_id, values) in [
            (Some(2), vec![1000.0, 1500.0, 1100.0]),
            (Some(3), vec![0.0, 400.0]),
            (None, vec![1000.0, 1500.0]),
        ] {
            let filters = ReportFilters {
                wallet_id,
                totals_mode: totals_mode.to_owned(),
                ..ReportFilters::default()
            };
            let report = report_generate(&db_path, &filters).expect("report");
            let chart = build_pdf_presentation_data(&report, totals_mode == "current", &HashMap::new())
                .capital_dynamics;
            assert_eq!(chart.iter().map(|point| point.value).collect::<Vec<_>>(), values);
            assert_eq!(
                money_value(report.summary.final_balance_fixed),
                *values.last().unwrap()
            );
        }
    }
    crate::test_support::remove_test_db(&db_path);
}

/// A wallet emptied and then deleted keeps its records, so its opening balance has to stay
/// as well: 1000 at the start, 400 spent, 600 moved to the other wallet.
#[test]
fn a_deactivated_wallet_keeps_its_opening_balance_in_the_totals() {
    let db_path = crate::test_support::wallet_series_test_db("report_deactivated_wallet");
    crate::test_support::insert_series_wallet(&db_path, 2, "KZT", 1000.0, true);
    crate::test_support::insert_series_wallet(&db_path, 3, "KZT", 0.0, true);
    crate::test_support::insert_series_record(&db_path, 2, "expense", "2026-01-02", 400.0, "KZT");
    create_transfer(
        &db_path,
        &TransferCreatePayload {
            from_wallet_id: 2,
            to_wallet_id: 3,
            date: "2026-02-03".to_owned(),
            amount: "600".to_owned(),
            currency: "KZT".to_owned(),
            note: String::new(),
            commission_amount: "0".to_owned(),
            commission_currency: "KZT".to_owned(),
        },
    )
    .expect("create transfer");
    let figures = || {
        let report = report_generate(&db_path, &ReportFilters::default()).expect("report");
        let analytics = crate::analytics::analytics_generate(
            &db_path,
            &crate::AnalyticsFilters {
                period_start: "2026-01-01".to_owned(),
                period_end: "2026-02-28".to_owned(),
                wallet_id: None,
                category: String::new(),
                tag: String::new(),
                tag_mode: "or".to_owned(),
                totals_mode: "fixed".to_owned(),
                group_by_category: false,
                breakdown_mode: "category".to_owned(),
                pie_period: "all_time".to_owned(),
                daily_month: "2026-01".to_owned(),
                monthly_year: "2026".to_owned(),
            },
        )
        .expect("analytics");
        let dashboard = crate::dashboard::dashboard_payload(&db_path).expect("dashboard");
        (
            report.summary.final_balance_fixed,
            analytics.summary.net_worth_base,
            dashboard.net_worth_base,
        )
    };
    let before = figures();
    assert_eq!((before.0, before.1, before.2), (60_000, 60_000, 60_000));
    crate::delete_wallet(&db_path, 2).expect("deactivate the empty wallet");
    assert_eq!(figures(), before);
    crate::test_support::remove_test_db(&db_path);
}
