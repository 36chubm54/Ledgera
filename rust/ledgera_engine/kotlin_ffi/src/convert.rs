//! Rows of the storage turned into what crosses to Kotlin.

use super::*;

pub(super) fn report_to_dto(result: ReportResult) -> ReportResultDto {
    // Report amounts are in the base currency: "fixed" at the operation's rate,
    // "current" revalued at today's rate.
    let base = result.base_currency.clone();
    let base = base.as_str();
    ReportResultDto {
        title: result.title,
        missing_rates: result.missing_rates,
        base_currency: result.base_currency,
        display_currency: result.display_currency,
        filters: ReportFiltersDto {
            wallet_id: result.filters.wallet_id,
            period_start: result.filters.period_start.clone(),
            period_end: result.filters.period_end.clone(),
            category: result.filters.category.clone(),
            tag: result.filters.tag.clone(),
            tag_mode: result.filters.tag_mode.clone(),
            totals_mode: result.filters.totals_mode.clone(),
            group_by_category: result.filters.group_by_category,
            language: result.filters.language.clone(),
            region: result.filters.region.clone(),
        },
        summary: ReportSummaryDto {
            net_worth_fixed: minor_money(result.summary.net_worth_fixed, base),
            net_worth_current: minor_money(result.summary.net_worth_current, base),
            initial_balance: minor_money(result.summary.initial_balance, base),
            records_total_fixed: minor_money(result.summary.records_total_fixed, base),
            records_total_current: minor_money(result.summary.records_total_current, base),
            final_balance_fixed: minor_money(result.summary.final_balance_fixed, base),
            final_balance_current: minor_money(result.summary.final_balance_current, base),
            fx_difference: minor_money(result.summary.fx_difference, base),
            records_count: result.summary.records_count,
            transfers_count: result.summary.transfers_count,
            transfer_net_fixed: minor_money(result.summary.transfer_net_fixed, base),
            transfer_net_current: minor_money(result.summary.transfer_net_current, base),
            balance_label: result.summary.balance_label,
            active_tag: result.summary.active_tag,
        },
        operations: result
            .operations
            .into_iter()
            .map(|row| report_operation_to_dto(row, base))
            .collect(),
        transfers: result
            .transfers
            .into_iter()
            .map(|row| report_transfer_to_dto(row, base))
            .collect(),
        monthly: result
            .monthly
            .into_iter()
            .map(|row| report_monthly_to_dto(row, base))
            .collect(),
        categories: result
            .categories
            .into_iter()
            .map(|row| report_category_to_dto(row, base))
            .collect(),
        tags: result
            .tags
            .into_iter()
            .map(|row| report_tag_to_dto(row, base))
            .collect(),
        debts: result.debts.into_iter().map(report_debt_to_dto).collect(),
    }
}

pub(super) fn record_filter_from_dto(filter: RecordFilterDto) -> RecordFilterPayload {
    RecordFilterPayload {
        start_date: filter.start_date,
        end_date: filter.end_date,
        wallet_id: filter.wallet_id,
        record_type: filter.record_type,
        category: filter.category,
        tag: filter.tag,
        tag_any_case: filter.tag_any_case,
        without_transfers: filter.without_transfers,
        without_transfer_category: filter.without_transfer_category,
        without_mandatory: filter.without_mandatory,
        template_decision_id: filter.template_decision_id,
    }
}

pub(super) fn record_filter_to_dto(filter: RecordFilterPayload) -> RecordFilterDto {
    RecordFilterDto {
        start_date: filter.start_date,
        end_date: filter.end_date,
        wallet_id: filter.wallet_id,
        record_type: filter.record_type,
        category: filter.category,
        tag: filter.tag,
        tag_any_case: filter.tag_any_case,
        without_transfers: filter.without_transfers,
        without_transfer_category: filter.without_transfer_category,
        without_mandatory: filter.without_mandatory,
        template_decision_id: filter.template_decision_id,
    }
}

/// Analytics amounts are all in the base currency.
pub(super) fn analytics_to_dto(result: AnalyticsSnapshot, base: &str) -> AnalyticsSnapshotDto {
    AnalyticsSnapshotDto {
        missing_rates: result.missing_rates,
        capital_missing_rates: result.capital_missing_rates,
        summary: AnalyticsSummaryDto {
            net_worth_base: minor_money(result.summary.net_worth_base, base),
            savings_rate: result.summary.savings_rate,
            burn_rate: minor_money(result.summary.burn_rate, base),
            average_monthly_income: minor_money(result.summary.average_monthly_income, base),
            average_monthly_expenses: minor_money(result.summary.average_monthly_expenses, base),
            year_income: minor_money(result.summary.year_income, base),
            year_expense: minor_money(result.summary.year_expense, base),
        },
        capital: result
            .capital
            .into_iter()
            .map(|row| AnalyticsCapitalPointDto {
                month: row.month,
                balance_base: minor_money(row.balance_base, base),
            })
            .collect(),
        categories: result
            .categories
            .into_iter()
            .map(|row| analytics_breakdown_to_dto(row, base))
            .collect(),
        grouped_categories: result
            .grouped_categories
            .into_iter()
            .map(|row| analytics_breakdown_to_dto(row, base))
            .collect(),
        tags: result
            .tags
            .into_iter()
            .map(|row| analytics_breakdown_to_dto(row, base))
            .collect(),
        infographic_categories: result
            .infographic_categories
            .into_iter()
            .map(|row| analytics_breakdown_to_dto(row, base))
            .collect(),
        monthly: result
            .monthly
            .into_iter()
            .map(|row| analytics_monthly_to_dto(row, base))
            .collect(),
        daily: result
            .daily
            .into_iter()
            .map(|row| analytics_daily_to_dto(row, base))
            .collect(),
        infographic_monthly: result
            .infographic_monthly
            .into_iter()
            .map(|row| analytics_monthly_to_dto(row, base))
            .collect(),
        infographic_daily: result
            .infographic_daily
            .into_iter()
            .map(|row| analytics_daily_to_dto(row, base))
            .collect(),
        suggested_categories: result.suggested_categories,
        suggested_tags: result.suggested_tags,
        infographic_months: result.infographic_months,
        infographic_years: result.infographic_years,
    }
}

fn analytics_breakdown_to_dto(row: AnalyticsBreakdownRow, base: &str) -> AnalyticsBreakdownRowDto {
    AnalyticsBreakdownRowDto {
        label: row.label,
        amount_base: minor_money(row.amount_base, base),
        record_count: row.record_count,
        filter: row.filter.map(record_filter_to_dto),
        color: row.color,
        is_other: row.is_other,
        incomplete: row.incomplete,
        details: row
            .details
            .into_iter()
            .map(|detail| AnalyticsBreakdownDetailDto {
                label: detail.label,
                amount_base: minor_money(detail.amount_base, base),
                record_count: detail.record_count,
                filter: detail.filter.map(record_filter_to_dto),
            })
            .collect(),
    }
}

fn analytics_daily_to_dto(
    row: ledgera_engine_storage::AnalyticsDailyRow,
    base: &str,
) -> AnalyticsDailyRowDto {
    AnalyticsDailyRowDto {
        day: row.day,
        income_base: minor_money(row.income_base, base),
        expenses_base: minor_money(row.expenses_base, base),
        income_filter: row.income_filter.map(record_filter_to_dto),
        expenses_filter: row.expenses_filter.map(record_filter_to_dto),
    }
}

fn analytics_monthly_to_dto(
    row: ledgera_engine_storage::AnalyticsMonthlyRow,
    base: &str,
) -> AnalyticsMonthlyRowDto {
    AnalyticsMonthlyRowDto {
        month: row.month,
        income_base: minor_money(row.income_base, base),
        expenses_base: minor_money(row.expenses_base, base),
        cashflow_base: minor_money(row.cashflow_base, base),
        savings_rate: row.savings_rate,
        income_filter: row.income_filter.map(record_filter_to_dto),
        expenses_filter: row.expenses_filter.map(record_filter_to_dto),
        cashflow_filter: row.cashflow_filter.map(record_filter_to_dto),
    }
}

pub(super) fn report_pdf_theme_from_dto(theme: ReportPdfThemeDto) -> ReportPdfTheme {
    ReportPdfTheme {
        primary: theme.primary,
        on_primary: theme.on_primary,
        primary_container: theme.primary_container,
        on_primary_container: theme.on_primary_container,
        surface: theme.surface,
        surface_variant: theme.surface_variant,
        on_surface: theme.on_surface,
        on_surface_variant: theme.on_surface_variant,
        outline: theme.outline,
        outline_variant: theme.outline_variant,
        income: theme.income,
        expense: theme.expense,
    }
}

pub(super) fn report_filters_from_dto(filters: ReportFiltersDto) -> ReportFilters {
    ReportFilters {
        wallet_id: filters.wallet_id,
        period_start: filters.period_start,
        period_end: filters.period_end,
        category: filters.category,
        tag: filters.tag,
        tag_mode: filters.tag_mode,
        totals_mode: filters.totals_mode,
        group_by_category: filters.group_by_category,
        language: filters.language,
        region: filters.region,
    }
}

pub(super) fn report_export_to_dto(result: ReportExportResult) -> ReportExportResultDto {
    ReportExportResultDto {
        exported_rows: result.exported_rows,
        path: result.path,
    }
}

fn report_operation_to_dto(row: ReportOperationRow, base: &str) -> ReportOperationRowDto {
    ReportOperationRowDto {
        date: row.date,
        type_label: row.type_label,
        kind: row.kind,
        category: row.category,
        tags_text: row.tags_text,
        amount_base: minor_money(row.amount_base, base),
        amount_current: minor_money(row.amount_current, base),
        note: row.note,
        incomplete: row.incomplete,
    }
}

fn report_transfer_to_dto(row: ReportTransferRow, base: &str) -> ReportTransferRowDto {
    ReportTransferRowDto {
        transfer_id: row.transfer_id,
        date: row.date,
        from_wallet_id: row.from_wallet_id,
        from_wallet_name: row.from_wallet_name,
        to_wallet_id: row.to_wallet_id,
        to_wallet_name: row.to_wallet_name,
        source_amount: minor_money(row.source_amount, &row.source_currency),
        source_currency: row.source_currency,
        target_amount: minor_money(row.target_amount, &row.target_currency),
        target_currency: row.target_currency,
        historical_rate: row.historical_rate,
        source_amount_base: minor_money(row.source_amount_base, base),
        target_amount_base: minor_money(row.target_amount_base, base),
        source_amount_current: minor_money(row.source_amount_current, base),
        target_amount_current: minor_money(row.target_amount_current, base),
        commission_amount: minor_money(row.commission_amount, &row.commission_currency),
        commission_currency: row.commission_currency,
        commission_amount_base: minor_money(row.commission_amount_base, base),
        commission_amount_current: minor_money(row.commission_amount_current, base),
        tags_text: row.tags_text,
        note: row.note,
        integrity_status: row.integrity_status,
        integrity_message: row.integrity_message,
        source_incomplete: row.source_incomplete,
        target_incomplete: row.target_incomplete,
    }
}

fn report_monthly_to_dto(row: ReportMonthlyRow, base: &str) -> ReportMonthlyRowDto {
    ReportMonthlyRowDto {
        month: row.month,
        income: minor_money(row.income, base),
        expenses: minor_money(row.expenses, base),
        income_current: minor_money(row.income_current, base),
        expenses_current: minor_money(row.expenses_current, base),
        income_incomplete: row.income_incomplete,
        expenses_incomplete: row.expenses_incomplete,
    }
}

fn report_category_to_dto(row: ReportCategoryRow, base: &str) -> ReportCategoryRowDto {
    ReportCategoryRowDto {
        category: row.category,
        operations_count: row.operations_count,
        total_base: minor_money(row.total_base, base),
        total_current: minor_money(row.total_current, base),
        incomplete: row.incomplete,
    }
}

fn report_tag_to_dto(row: ReportTagRow, base: &str) -> ReportTagRowDto {
    ReportTagRowDto {
        tag: row.tag,
        operations_count: row.operations_count,
        total_base: minor_money(row.total_base, base),
        total_current: minor_money(row.total_current, base),
        incomplete: row.incomplete,
    }
}

fn report_debt_to_dto(row: ReportDebtRow) -> ReportDebtRowDto {
    ReportDebtRowDto {
        contact_name: row.contact_name,
        kind: row.kind,
        status: row.status,
        created_at: row.created_at,
        closed_at: row.closed_at,
        total_amount: minor_money(row.total_amount, &row.currency),
        remaining_amount: minor_money(row.remaining_amount, &row.currency),
        settled_amount: minor_money(row.settled_amount, &row.currency),
        currency: row.currency,
        progress_percent: row.progress_percent,
    }
}

pub(super) fn record_to_dto(row: RecordRow, base: &str) -> RecordDto {
    RecordDto {
        id: row.id,
        record_type: row.record_type,
        date: row.date,
        wallet_id: row.wallet_id,
        transfer_id: row.transfer_id,
        related_debt_id: row.related_debt_id,
        amount_original: minor_money(row.amount_original, &row.currency),
        rate_at_operation: format_rate(row.rate_at_operation),
        amount_base: minor_money(row.amount_base, base),
        currency: row.currency,
        category: row.category,
        note: row.note,
        tags: row.tags,
        key: None,
        debt_key: None,
        template_key: None,
    }
}

pub(super) fn wallet_to_dto(row: WalletRow) -> WalletDto {
    WalletDto {
        id: row.id,
        name: row.name,
        initial_balance: minor_money(row.initial_balance, &row.currency),
        currency: row.currency,
        system: row.system,
        allow_negative: row.allow_negative,
        is_active: row.is_active,
        color: row.color,
        icon: row.icon,
    }
}

pub(super) fn currency_rate_to_dto(row: CurrencyRateRow) -> CurrencyRateDto {
    CurrencyRateDto {
        id: row.id,
        base_currency: row.base_currency,
        currency: row.currency,
        rate: row.rate_text,
        effective_date: row.effective_date,
        source: row.source,
        created_at: row.created_at,
    }
}

pub(super) fn currency_refresh_result_to_dto(row: CurrencyRefreshResultRow) -> CurrencyRefreshResultDto {
    CurrencyRefreshResultDto {
        refresh_id: row.refresh_id,
        status: row.status,
        selected_provider: row.selected_provider,
        rates_count: row.rates_count,
        effective_date: row.effective_date,
        fetched_at: row.fetched_at,
        fallback_chain: row.fallback_chain,
        diagnostic: row.diagnostic,
        stale: row.stale,
    }
}

pub(super) fn currency_refresh_status_to_dto(row: CurrencyRefreshStatusRow) -> CurrencyRefreshStatusDto {
    CurrencyRefreshStatusDto {
        refresh_id: row.refresh_id,
        backend: row.backend,
        requested_provider: row.requested_provider,
        selected_provider: row.selected_provider,
        status: row.status,
        effective_date: row.effective_date,
        fetched_at: row.fetched_at,
        fallback_chain: row.fallback_chain,
        diagnostic: row.diagnostic,
    }
}

pub(super) fn currency_rate_snapshot_to_dto(row: CurrencyRateSnapshotRow) -> CurrencyRateSnapshotDto {
    CurrencyRateSnapshotDto {
        id: row.id,
        refresh_id: row.refresh_id,
        provider: row.provider,
        base_currency: row.base_currency,
        currency: row.currency,
        rate: row.rate_text,
        effective_date: row.effective_date,
        fetched_at: row.fetched_at,
        status: row.status,
        diagnostic: row.diagnostic,
    }
}

pub(super) fn currency_provider_definition_to_dto(
    row: CurrencyProviderDefinitionRow,
) -> CurrencyProviderDefinitionDto {
    CurrencyProviderDefinitionDto {
        provider_id: row.provider_id,
        display_name: row.display_name,
        endpoint: row.endpoint,
        http_method: row.http_method,
        response_format: row.response_format,
        currency_path: row.currency_path,
        rate_path: row.rate_path,
        effective_date_path: row.effective_date_path,
        aliases_json: row.aliases_json,
        response_base_currency: row.response_base_currency,
        rate_semantics: row.rate_semantics,
        auth_mode: row.auth_mode,
        credential_ref: row.credential_ref,
        request_body: row.request_body,
        timeout_seconds: row.timeout_seconds,
        retry_count: row.retry_count,
        redirect_limit: row.redirect_limit,
        schema_version: row.schema_version,
        active: row.active,
        tested_at: row.tested_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

pub(super) fn currency_provider_setting_to_dto(row: CurrencyProviderSettingRow) -> CurrencyProviderSettingDto {
    CurrencyProviderSettingDto {
        provider_id: row.provider_id,
        mode: row.mode,
        primary_enabled: row.primary_enabled,
        fallback_enabled: row.fallback_enabled,
        credential_status: row.credential_status,
        last_status: row.last_status,
        last_diagnostic: row.last_diagnostic,
        last_checked_at: row.last_checked_at,
    }
}

pub(super) fn currency_provider_test_result_to_dto(
    row: CurrencyProviderTestResultRow,
) -> CurrencyProviderTestResultDto {
    CurrencyProviderTestResultDto {
        provider_id: row.provider_id,
        status: row.status,
        rates_count: row.rates_count,
        effective_date: row.effective_date,
        diagnostic: row.diagnostic,
        activated: row.activated,
    }
}

pub(super) fn currency_transfer_to_dto(row: CurrencyTransferRow) -> CurrencyTransferDto {
    CurrencyTransferDto {
        id: row.id,
        from_wallet_id: row.from_wallet_id,
        to_wallet_id: row.to_wallet_id,
        date: row.date,
        source_amount: minor_money(row.source_amount, &row.source_currency),
        source_currency: row.source_currency,
        target_amount: minor_money(row.target_amount, &row.target_currency),
        target_currency: row.target_currency,
        conversion_rate: row.conversion_rate,
        note: row.note,
    }
}

pub(super) fn currency_transfer_quote_to_dto(row: CurrencyTransferQuoteRow) -> CurrencyTransferQuoteDto {
    CurrencyTransferQuoteDto {
        source_amount: minor_money(row.source_amount, &row.source_currency),
        source_currency: row.source_currency,
        target_amount: minor_money(row.target_amount, &row.target_currency),
        target_currency: row.target_currency,
        conversion_rate: row.conversion_rate,
        source_rate: row.source_rate,
        target_rate: row.target_rate,
    }
}

pub(super) fn wallet_balance_series_to_dto(row: WalletBalanceSeriesRow) -> WalletBalanceSeriesDto {
    let start_date = row
        .points
        .first()
        .map(|point| point.0.clone())
        .unwrap_or_default();
    let end_date = row
        .points
        .last()
        .map(|point| point.0.clone())
        .unwrap_or_default();
    let change = match (row.points.first(), row.points.last()) {
        (Some(first), Some(last)) => Some(MoneyDto {
            minor: last.1 - first.1,
            currency: row.currency.clone(),
        }),
        _ => None,
    };
    WalletBalanceSeriesDto {
        wallet_id: row.wallet_id,
        currency: row.currency,
        start_date,
        end_date,
        // Chart coordinates, not displayed amounts.
        balances: row
            .points
            .into_iter()
            .map(|point| minor_to_money_value(point.1))
            .collect(),
        change,
    }
}

pub(super) fn wallet_balance_to_dto(
    row: WalletBalanceRow,
    styles: &std::collections::HashMap<i64, (String, String)>,
) -> WalletBalanceDto {
    let (color, icon) = styles
        .get(&row.0)
        .cloned()
        .unwrap_or_else(|| ("#2acbb9".to_owned(), "wallet".to_owned()));
    WalletBalanceDto {
        wallet_id: row.0,
        name: row.1,
        balance: minor_money(row.3 + row.4, &row.2),
        currency: row.2,
        missing_rates: Vec::new(),
        own_balance: None,
        color,
        icon,
    }
}

pub(super) fn operation_delete_to_dto(result: OperationDeleteResult) -> OperationDeleteResultDto {
    OperationDeleteResultDto {
        deleted_records: result.deleted_records,
        deleted_transfers: result.deleted_transfers,
        deleted_debt_linked_records: result.deleted_debt_linked_records,
        skipped_records: result.skipped_records,
    }
}

pub(super) fn operation_import_to_dto(result: OperationImportResult) -> OperationImportResultDto {
    OperationImportResultDto {
        imported: result.imported,
        skipped: result.skipped,
        errors: result.errors,
        dry_run: result.dry_run,
        blocking_errors: result.blocking_errors,
    }
}

pub(super) fn operation_export_to_dto(result: OperationExportResult) -> OperationExportResultDto {
    OperationExportResultDto {
        exported_rows: result.exported_rows,
        path: result.path,
    }
}

pub(super) fn mandatory_import_to_dto(result: MandatoryImportResult) -> MandatoryImportResultDto {
    MandatoryImportResultDto {
        imported: result.imported,
        skipped: result.skipped,
        errors: result.errors,
        dry_run: result.dry_run,
        blocking_errors: result.blocking_errors,
    }
}

pub(super) fn mandatory_export_to_dto(result: MandatoryExportResult) -> MandatoryExportResultDto {
    MandatoryExportResultDto {
        exported_rows: result.exported_rows,
        path: result.path,
    }
}

pub(super) fn audit_finding_to_dto(row: AuditFindingRow) -> AuditFindingDto {
    AuditFindingDto {
        check: row.check,
        severity: row.severity,
        message: row.message,
        entity: row.detail,
    }
}

pub(super) fn mandatory_template_to_dto(row: MandatoryExpenseRow, base: &str) -> MandatoryTemplateDto {
    MandatoryTemplateDto {
        id: row.id,
        wallet_id: row.wallet_id,
        amount_original: minor_money(row.amount_original, &row.currency),
        rate_at_operation: format_rate(row.rate_at_operation),
        amount_base: minor_money(row.amount_base, base),
        currency: row.currency,
        category: row.category,
        note: row.note,
        period: row.period,
        date: row.date,
        auto_pay: row.auto_pay,
        key: None,
        payments_filter: None,
    }
}

pub(super) fn mandatory_pending_to_dto(row: MandatoryPendingRow, base: &str) -> MandatoryPendingDto {
    MandatoryPendingDto {
        template_id: row.template_id,
        planned_date: row.planned_date,
        wallet_id: row.wallet_id,
        amount_original: minor_money(row.amount_original, &row.currency),
        amount_base: minor_money(row.amount_base, base),
        category: row.category,
        note: row.note,
        period: row.period,
        similar_record: row.similar_record.map(|record| SimilarRecordDto {
            id: record.id,
            date: record.date,
            category: record.category,
        }),
    }
}

pub(super) fn confirm_payloads(
    payments: Vec<ConfirmMandatoryPaymentRequest>,
) -> Vec<MandatoryConfirmPayload> {
    payments
        .into_iter()
        .map(|item| MandatoryConfirmPayload {
            template_id: item.template_id,
            planned_date: item.planned_date,
            date: item.date,
            wallet_id: item.wallet_id,
            amount_original: item.amount_original,
        })
        .collect()
}

pub(super) fn mandatory_confirm_row_to_dto(row: MandatoryConfirmRow, base: &str) -> MandatoryConfirmRowDto {
    MandatoryConfirmRowDto {
        template_id: row.template_id,
        planned_date: row.planned_date,
        state: match row.state {
            MandatoryConfirmState::Ready => MandatoryConfirmStateDto::Ready,
            MandatoryConfirmState::InsufficientFunds => MandatoryConfirmStateDto::InsufficientFunds,
            MandatoryConfirmState::WalletUnavailable => MandatoryConfirmStateDto::WalletUnavailable,
            MandatoryConfirmState::InvalidDate => MandatoryConfirmStateDto::InvalidDate,
            MandatoryConfirmState::InvalidAmount => MandatoryConfirmStateDto::InvalidAmount,
            MandatoryConfirmState::NoRate => MandatoryConfirmStateDto::NoRate,
            MandatoryConfirmState::AlreadyDecided => MandatoryConfirmStateDto::AlreadyDecided,
        },
        amount_base: minor_money(row.amount_base, base),
        balance_after: row
            .balance_after
            .map(|balance| minor_money(balance, &row.wallet_currency)),
    }
}

pub(super) fn transfer_to_dto(row: TransferRow, base: &str) -> TransferDto {
    TransferDto {
        id: row.id,
        from_wallet_id: row.from_wallet_id,
        to_wallet_id: row.to_wallet_id,
        date: row.date,
        amount_original: minor_money(row.amount_original, &row.currency),
        rate_at_operation: format_rate(row.rate_at_operation),
        amount_base: minor_money(row.amount_base, base),
        currency: row.currency,
        note: row.note,
    }
}

pub(super) fn budget_to_dto(row: BudgetPayload, base: &str) -> BudgetDto {
    BudgetDto {
        id: row.id,
        category: row.category,
        scope_type: row.scope_type,
        scope_value: row.scope_value,
        start_date: row.start_date,
        end_date: row.end_date,
        limit_base: minor_money(row.limit_base_minor, base),
        include_mandatory: row.include_mandatory,
    }
}

pub(super) fn budget_result_to_dto(row: BudgetResultPayload, base: &str) -> BudgetResultDto {
    BudgetResultDto {
        budget: budget_to_dto(row.budget, base),
        spent_base: minor_money(row.spent_minor, base),
        spent_filter: row.spent_filter.map(record_filter_to_dto),
        remaining_base: minor_money(row.remaining_base, base),
        usage_pct: row.usage_pct,
        time_pct: row.time_pct,
        status: row.status,
        pace_status: row.pace_status,
        forecast_remaining_base: row
            .forecast_remaining_base
            .map(|value| minor_money(value, base)),
        forecast_delta_base: row
            .forecast_delta_base
            .map(|value| minor_money(value, base)),
        forecast_days_left: row.forecast_days_left,
        forecast_status_key: row.forecast_status_key,
        forecast_status_params: row.forecast_status_params,
    }
}

pub(super) fn full_backup_result_to_dto(row: ledgera_engine_storage::FullBackupResult) -> FullBackupResultDto {
    FullBackupResultDto {
        path: row.path,
        imported_rows: row.imported_rows,
        record_rows: row.record_rows,
        budget_rows: row.budget_rows,
        distribution_rows: row.distribution_rows,
        asset_rows: row.asset_rows,
        asset_snapshot_rows: row.asset_snapshot_rows,
        goal_rows: row.goal_rows,
        currency_rate_rows: row.currency_rate_rows,
        checksum: row.checksum,
        synced_devices: 0,
    }
}

pub(super) fn asset_to_dto(row: AssetPayload) -> AssetDto {
    AssetDto {
        id: row.id,
        name: row.name,
        category: row.category,
        current_value: minor_money(row.current_value_minor, &row.currency),
        currency: row.currency,
        is_active: row.is_active,
        created_at: row.created_at,
        note: row.note,
        current_snapshot_date: row.current_snapshot_date,
    }
}

pub(super) fn goal_money(money: GoalMoneyDto) -> GoalMoney {
    GoalMoney {
        wallet_ids: money.wallet_ids,
        asset_ids: money.asset_ids,
    }
}

pub(super) fn goal_draft<'a>(request: &'a GoalRequestDto, money: Option<&'a GoalMoney>) -> GoalDraft<'a> {
    GoalDraft {
        title: &request.title,
        target_amount: &request.target_amount,
        currency: &request.currency,
        target_date: request.target_date.as_deref(),
        note: &request.note,
        money,
    }
}

pub(super) fn goal_to_dto(row: GoalPayload) -> GoalDto {
    GoalDto {
        money: row.money.map(|money| GoalMoneyDto {
            wallet_ids: money.wallet_ids,
            asset_ids: money.asset_ids,
        }),
        id: row.id,
        title: row.title,
        target_amount: minor_money(row.target_amount_minor, &row.currency),
        current_amount: minor_money(row.current_amount_minor, &row.currency),
        asset_ids: row.asset_ids,
        currency: row.currency,
        target_date: row.target_date,
        is_completed: row.is_completed,
        created_at: row.created_at,
        note: row.note,
    }
}

pub(super) fn current_balances_to_dto(
    db_path: &str,
    rows: Vec<WalletCurrentBalanceRow>,
) -> Result<Vec<WalletBalanceDto>, String> {
    let styles = wallet_list_rows(db_path)?
        .into_iter()
        .map(|wallet| (wallet.id, (wallet.color, wallet.icon)))
        .collect::<std::collections::HashMap<_, _>>();
    Ok(rows
        .into_iter()
        .map(|row| WalletBalanceDto {
            missing_rates: row.missing_rates,
            own_balance: row
                .own_balance
                .map(|(currency, minor)| minor_money(minor, &currency)),
            ..wallet_balance_to_dto(
                (row.wallet_id, row.name, row.currency, row.balance, 0),
                &styles,
            )
        })
        .collect())
}

pub(super) fn dashboard_to_dto(row: DashboardPayload, wallets: Vec<WalletBalanceDto>) -> DashboardDto {
    DashboardDto {
        wallets,
        missing_rates: row.missing_rates,
        net_worth: minor_money(row.net_worth_base, &row.base_currency),
        total_assets: minor_money(row.total_assets_base, &row.base_currency),
        active_asset_count: row.active_asset_count,
        total_asset_count: row.total_asset_count,
        completed_goal_count: row.completed_goal_count,
        total_goal_count: row.total_goal_count,
        capital: row
            .capital
            .into_iter()
            .map(|point| CapitalPointDto {
                month: point.month,
                balance_base: minor_money(point.balance_base, &row.base_currency),
            })
            .collect(),
        asset_breakdown: row
            .asset_breakdown
            .into_iter()
            .map(|item| AssetBreakdownDto {
                label: item.label,
                amount_base: minor_money(item.amount_base, &row.base_currency),
                asset_count: item.asset_count,
                color: item.color,
            })
            .collect(),
        assets: row.assets.into_iter().map(asset_to_dto).collect(),
        goals: row.goals.into_iter().map(goal_to_dto).collect(),
        base_currency: row.base_currency,
    }
}

pub(super) fn distribution_month_bounds(month: &str) -> Result<(String, String), LedgeraEngineError> {
    let parts: Vec<&str> = month.split('-').collect();
    if parts.len() != 2 || parts[0].len() != 4 || parts[1].len() != 2 {
        return Err(validation_error("Distribution month must use YYYY-MM"));
    }
    let year = parts[0]
        .parse::<i32>()
        .map_err(|_| validation_error("Distribution month must use YYYY-MM"))?;
    let month_number = parts[1]
        .parse::<u32>()
        .map_err(|_| validation_error("Distribution month must use YYYY-MM"))?;
    if !(1..=12).contains(&month_number) {
        return Err(validation_error("Distribution month must use YYYY-MM"));
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    Ok((
        format!("{year:04}-{month_number:02}-01"),
        format!(
            "{year:04}-{month_number:02}-{:02}",
            days[(month_number - 1) as usize]
        ),
    ))
}

pub(super) fn distribution_subitem_to_dto(
    row: DistributionSubitemPayload,
    base: &str,
) -> DistributionSubitemDto {
    DistributionSubitemDto {
        id: row.id,
        item_id: row.item_id,
        name: row.name,
        sort_order: row.sort_order,
        pct: row.pct,
        pct_minor: row.pct_minor,
        is_active: row.is_active,
        amount_base: minor_money(row.amount_minor, base),
    }
}

pub(super) fn distribution_item_to_dto(row: DistributionItemPayload, base: &str) -> DistributionItemDto {
    DistributionItemDto {
        id: row.id,
        name: row.name,
        group_name: row.group_name,
        sort_order: row.sort_order,
        pct: row.pct,
        pct_minor: row.pct_minor,
        is_active: row.is_active,
        amount_base: minor_money(row.amount_minor, base),
        subitems: row
            .subitems
            .into_iter()
            .map(|subitem| distribution_subitem_to_dto(subitem, base))
            .collect(),
    }
}

pub(super) fn distribution_monthly_to_dto(
    row: DistributionMonthlyPayload,
    base: &str,
) -> DistributionMonthlyDto {
    DistributionMonthlyDto {
        month: row.month,
        net_income_base: minor_money(row.net_income_minor, base),
        is_negative: row.is_negative,
        items: row
            .items
            .into_iter()
            .map(|item| distribution_item_to_dto(item, base))
            .collect(),
    }
}

pub(super) fn distribution_frozen_to_dto(row: FrozenDistributionPayload) -> DistributionFrozenRowDto {
    let labels = row
        .headings_by_column
        .into_iter()
        .collect::<std::collections::HashMap<_, _>>();
    let values = row
        .values_by_column
        .into_iter()
        .collect::<std::collections::HashMap<_, _>>();
    DistributionFrozenRowDto {
        month: row.month,
        columns: row
            .column_order
            .into_iter()
            .map(|key| DistributionColumnDto {
                label: labels.get(&key).cloned().unwrap_or_else(|| key.clone()),
                value: values.get(&key).cloned().unwrap_or_else(|| "-".to_owned()),
                key,
            })
            .collect(),
        is_negative: row.is_negative,
        auto_fixed: row.auto_fixed,
    }
}

pub(super) fn debt_to_dto(row: DebtPayload) -> DebtDto {
    DebtDto {
        id: row.id,
        contact_name: row.contact_name,
        kind: row.kind,
        total_amount: minor_money(row.total_amount_minor, &row.currency),
        remaining_amount: minor_money(row.remaining_amount_minor, &row.currency),
        currency: row.currency,
        interest_rate: format_rate(row.interest_rate),
        status: row.status,
        created_at: row.created_at,
        closed_at: row.closed_at,
        overpaid_amount: None,
        key: None,
    }
}

/// A debt's payments are in the debt's currency; an unknown debt has no payments to label.
pub(super) fn debt_currency(db_path: &str, debt_id: i64) -> Result<String, LedgeraEngineError> {
    Ok(debt_rows(db_path)
        .map_err(storage_error)?
        .into_iter()
        .find(|debt| debt.id == debt_id)
        .map(|debt| debt.currency)
        .unwrap_or_default())
}

pub(super) fn debt_payment_to_dto(row: DebtPaymentPayload, currency: &str) -> DebtPaymentDto {
    DebtPaymentDto {
        id: row.id,
        debt_id: row.debt_id,
        record_id: row.record_id,
        operation_type: row.operation_type,
        principal_paid: minor_money(row.principal_paid_minor, currency),
        is_write_off: row.is_write_off,
        payment_date: row.payment_date,
        record_key: None,
    }
}

pub(super) fn debt_payment_request_payload(request: RegisterDebtPaymentRequest) -> DebtPaymentRequestPayload {
    DebtPaymentRequestPayload {
        debt_id: request.debt_id,
        wallet_id: request.wallet_id,
        amount: request.amount,
        payment_date: request.payment_date,
        note: request.note,
    }
}

pub(super) fn budget_limit_values(text: &str) -> Result<(f64, i64), LedgeraEngineError> {
    let minor = to_minor_units(text).map_err(|error| validation_error(&error))?;
    Ok((minor_to_money_value(minor), minor))
}

pub(super) fn format_money_minor(value: i64) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let abs = value.abs();
    format!("{sign}{}.{:02}", abs / 100, abs % 100)
}

/// Money for the bridge from a storage amount in minor units.
pub(super) fn minor_money(minor: i64, currency: &str) -> MoneyDto {
    MoneyDto {
        minor,
        currency: currency.to_owned(),
    }
}

fn format_rate(value: f64) -> String {
    format!("{value:.6}")
}

pub(super) fn current_local_date_text() -> String {
    let (year, month, day) = current_local_date();
    format!("{year:04}-{month:02}-{day:02}")
}
