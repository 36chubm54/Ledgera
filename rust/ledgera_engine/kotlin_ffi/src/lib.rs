use ledgera_engine_core::{minor_to_money_value, to_minor_units};
use ledgera_engine_storage::{
    AnalyticsBreakdownRow, AnalyticsFilters, AnalyticsSnapshot, AssetPayload,
    AssetSnapshotUpdatePayload, AuditFindingRow, BudgetCreatePayload, BudgetPayload,
    BudgetResultPayload, CurrencyProviderDefinitionPayload, CurrencyProviderDefinitionRow,
    CurrencyProviderSettingPayload, CurrencyProviderSettingRow, CurrencyProviderTestResultRow,
    CurrencyRatePayload, CurrencyRateRow, CurrencyRateSnapshotRow, CurrencyRefreshRequestPayload,
    CurrencyRefreshResultRow, CurrencyRefreshStatusRow, CurrencyTransferCreatePayload,
    CurrencyTransferQuoteRow, CurrencyTransferRow, DashboardPayload, DebtCreatePayload,
    DebtPayload, DebtPaymentPayload, DebtPaymentRequestPayload, DebtUpdatePayload, DistributionItemPayload,
    DistributionMonthlyPayload, DistributionSubitemPayload, FrozenDistributionPayload, GoalPayload,
    MandatoryAddToRecordsPayload, MandatoryConfirmPayload, MandatoryConfirmRow,
    MandatoryConfirmState, MandatoryExpenseRow, MandatoryPendingRow, MandatorySkipPayload,
    MandatoryExportResult, MandatoryImportResult, MandatoryTemplateCreatePayload,
    MandatoryTemplateQuotePayload, MandatoryTemplateUpdatePayload, OperationDeleteResult,
    OperationExportResult, OperationImportResult, RecordFilterPayload, RecordRow,
    ReportCategoryRow, ReportDebtRow, ReportExportResult, ReportFilters, ReportMonthlyRow, ReportPdfTheme,
    ReportOperationRow, ReportResult, ReportTagRow, ReportTransferRow,
    SUPPORTED_CURRENCY_PROVIDER_NAMES, StandaloneRecordCreatePayload,
    StandaloneRecordUpdatePayload, TagColorAssignment as StorageTagColorAssignment,
    TransferCreatePayload, TransferRow, TransferUpdatePayload, WalletBalanceRow,
    WalletBalanceSeriesRow, WalletCreatePayload, WalletProfileUpdatePayload, WalletRow,
    analytics_generate, analytics_list_categories, analytics_list_months, analytics_list_tags,
    analytics_list_years, asset_add_snapshot, asset_add_snapshots_bulk, asset_activate, asset_create,
    asset_deactivate, asset_delete, asset_erase, asset_rows, asset_update, audit_run_for_date, base_currency_code, budget_create,
    budget_delete, budget_results, budget_rows, budget_update_limit, create_currency_transfer,
    create_standalone_record_with_tag_colors, create_transfer, create_wallet,
    create_wallet_with_profile, currency_provider_definition_problems,
    currency_provider_definition_rows, currency_provider_setting_rows, currency_rate_rows,
    currency_rate_snapshot_rows, currency_transfer_quote, current_local_date, dashboard_payload,
    debt_close_validated, debt_create, debt_delete, debt_delete_payment, debt_payment_rows,
    debt_overpaid_minor, debt_register_payment_validated, debt_register_write_off_validated, debt_rows,
    debt_update,
    delete_all_operations_keeping_copy, delete_currency_provider_definition, delete_currency_rate,
    delete_operations_selection, overdrafts_after_delete, delete_standalone_record, delete_transfer, delete_wallet,
    distinct_record_categories, distinct_record_notes, distribution_available_months,
    distribution_create_item, distribution_create_subitem, distribution_delete_item,
    distribution_delete_subitem, distribution_freeze_closed_months, distribution_frozen_rows,
    distribution_history_months, distribution_is_month_auto_fixed, distribution_is_month_fixed,
    distribution_item_rows, distribution_monthly_payload, distribution_subitem_rows,
    distribution_unfreeze_month, distribution_update_item, distribution_update_item_name,
    distribution_update_item_order, distribution_update_item_pct, distribution_update_subitem,
    distribution_update_subitem_name, distribution_update_subitem_order,
    distribution_update_subitem_pct, distribution_validate_structure,
    distribution_write_frozen_row, export_mandatory_csv,
    export_mandatory_xlsx, export_records_csv, export_records_xlsx, filtered_record_list_rows, debt_payment_record_keys, debt_keys, record_links, template_name,
    template_payment_filters, template_keys,
    record_filter_categories, record_totals,
    GoalDraft, GoalMoney, goal_add, goal_amount, goal_update, goal_delete, goal_rows, goal_set_completed,
    import_mandatory_csv, import_mandatory_xlsx, import_records_csv, import_records_xlsx,
    KeyedRow, current_row_key, initialize_database, latest_currency_refresh_status, ledger_revision, mandatory_add_to_records,
    mandatory_confirm_payments, mandatory_confirm_preview, mandatory_mark_reminded,
    mandatory_pending_payments, mandatory_skip_payments, mandatory_expense_row, mandatory_expense_rows,
    mandatory_template_create, mandatory_template_delete, mandatory_template_delete_all,
    mandatory_template_quote, mandatory_template_update, normalize_tag_colors,
    operation_suggestions, preview_import_mandatory_csv,
    preview_import_mandatory_xlsx, preview_import_records_csv, preview_import_records_xlsx,
    refresh_currency_rates, report_export_csv, report_export_pdf_themed, report_export_xlsx,
    report_generate, set_base_currency, set_system_wallet_details,
    complete_initial_setup, initial_setup_pending,
    set_system_wallet_initial_balance, standalone_record_get_row,
    LedgerCompatibility, ledger_compatibility, lock_ledger, storage_set_connection_pooling,
    view_ledger,
    supported_currencies,
    tag_color_palette, tag_color_rows, tag_names, test_currency_provider_definition,
    transfer_get_row, update_standalone_record_with_tag_colors, update_transfer,
    update_wallet_profile, upsert_currency_provider_definition, upsert_currency_provider_setting,
    upsert_currency_rate, wallet_balance_row, wallet_color_palette,
    WalletCurrentBalanceRow, wallet_current_balance_rows, wallet_current_balance_series, wallet_icon_catalog,
    wallet_list_rows,
};
use std::fmt;
use std::path::Path;

mod backup_ffi;
mod convert;
mod dto;
mod https_ffi;
mod ledger_lock_ffi;
mod profiles_ffi;
mod relay_ffi;
mod sync_ffi;
mod updater_ffi;
use convert::*;
pub use dto::*;
pub use updater_ffi::*;
pub use sync_ffi::{
    SyncConflictDto, SyncFailure, SyncJoinResultDto, SyncNearbyDeviceDto, SyncPairingDto,
    SyncPeerDto, SyncPeerResultDto, SyncStartRequest, SyncStatusDto,
};

uniffi::setup_scaffolding!("ledgera_engine");

#[derive(Debug, uniffi::Error)]
#[uniffi(flat_error)]
pub enum LedgeraEngineError {
    Validation { message: String },
    Storage { message: String },
}

impl fmt::Display for LedgeraEngineError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Validation { message } | Self::Storage { message } => {
                formatter.write_str(message)
            }
        }
    }
}

impl std::error::Error for LedgeraEngineError {}

#[derive(uniffi::Object)]
pub struct LedgeraEngine {
    db_path: String,
}

impl LedgeraEngine {
    /// The listed records with their links.
    fn records_to_dto(
        &self,
        rows: Vec<RecordRow>,
        filter: &RecordFilterPayload,
        base: &str,
    ) -> Result<Vec<RecordDto>, LedgeraEngineError> {
        let mut links = record_links(&self.db_path, filter).map_err(storage_error)?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let links = links.remove(&row.id);
                let (key, debt_key, template_key) = links
                    .map(|links| (Some(links.key), links.debt_key, links.template_key))
                    .unwrap_or_default();
                RecordDto { key, debt_key, template_key, ..record_to_dto(row, base) }
            })
            .collect())
    }
}

#[uniffi::export]
impl LedgeraEngine {
    /// Fails when the ledger cannot be opened: it is locked, damaged or newer than this build.
    #[uniffi::constructor(name = "new")]
    pub fn open(db_path: String) -> Result<Self, LedgeraEngineError> {
        // The desktop app makes many short storage calls; reusing connections spares each one
        // a fresh schema parse, which the sync triggers make several milliseconds long.
        storage_set_connection_pooling(true);
        if let Err(reason) = initialize_database(&db_path) {
            // A ledger that reads but could not be brought up to date (an old layout, a
            // read-only disk) opens as before: the screens that can work still do.
            let readable = Path::new(&db_path).exists()
                && ledger_compatibility(&db_path) == Ok(LedgerCompatibility::Supported);
            if !readable {
                return Err(storage_error(reason));
            }
        }
        Ok(Self { db_path })
    }

    /// A ledger of the archive: it can be read and exported, and every change is
    /// refused until it is released. An old one is brought up to date first,
    /// after a copy of it was made next to it.
    #[uniffi::constructor]
    pub fn open_for_viewing(db_path: String) -> Result<Self, LedgeraEngineError> {
        storage_set_connection_pooling(true);
        view_ledger(&db_path).map_err(storage_error)?;
        Ok(Self { db_path })
    }

    /// Lets go of the ledger file when the app closes this ledger. Sync has to
    /// be stopped before; a later call simply opens the file again, unless it is
    /// encrypted: then it has to be unlocked first.
    pub fn release_file(&self) {
        lock_ledger(&self.db_path);
    }

    /// Grows with every change to this ledger's data in this process, whether
    /// made here or received from another device. Reads no database.
    pub fn ledger_revision(&self) -> i64 {
        ledger_revision(&self.db_path)
    }

    /// The key that a row listed at `since_revision` has now, `None` when it is gone or can no
    /// longer be told. Reads no file.
    pub fn current_row_key(&self, row: KeyedRowDto, key: String, since_revision: i64) -> Option<String> {
        current_row_key(&self.db_path, row.into(), &key, since_revision)
    }

    pub fn engine_status(&self) -> EngineStatusDto {
        let ok = Path::new(&self.db_path).exists();
        EngineStatusDto {
            ok,
            db_path: self.db_path.clone(),
            message: if ok {
                "ready".to_owned()
            } else {
                "database file does not exist".to_owned()
            },
        }
    }

    pub fn generate_report(
        &self,
        filters: ReportFiltersDto,
    ) -> Result<ReportResultDto, LedgeraEngineError> {
        report_generate(
            &self.db_path,
            &ReportFilters {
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
            },
        )
        .map(report_to_dto)
        .map_err(storage_error)
    }

    pub fn generate_analytics_snapshot(
        &self,
        filters: AnalyticsFiltersDto,
    ) -> Result<AnalyticsSnapshotDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        analytics_generate(
            &self.db_path,
            &AnalyticsFilters {
                period_start: filters.period_start,
                period_end: filters.period_end,
                wallet_id: filters.wallet_id,
                category: filters.category,
                tag: filters.tag,
                tag_mode: filters.tag_mode,
                totals_mode: filters.totals_mode,
                group_by_category: filters.group_by_category,
                breakdown_mode: filters.breakdown_mode,
                pie_period: filters.pie_period,
                daily_month: filters.daily_month,
                monthly_year: filters.monthly_year,
            },
        )
        .map(|result| analytics_to_dto(result, &base))
        .map_err(storage_error)
    }

    pub fn operations_snapshot(
        &self,
        filter: RecordFilterDto,
        sparkline_days: i64,
    ) -> Result<OperationsSnapshotDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        let filter = record_filter_from_dto(filter);
        let rows = filtered_record_list_rows(&self.db_path, &filter).map_err(storage_error)?;
        let totals = record_totals(&rows).map_err(storage_error)?;
        Ok(OperationsSnapshotDto {
            base_currency: self.base_currency()?,
            totals: RecordTotalsDto {
                count: totals.count,
                income_base: minor_money(totals.income_base, &base),
                expense_base: minor_money(totals.expense_base, &base),
                net_base: minor_money(totals.income_base - totals.expense_base, &base),
            },
            records: self.records_to_dto(rows, &filter, &base)?,
            filter_template_name: filter
                .template_decision_id
                .and_then(|id| template_name(&self.db_path, id).ok().flatten()),
            filter_categories: record_filter_categories(&self.db_path).ok().map(|categories| {
                RecordFilterCategoriesDto {
                    income: categories.income,
                    expense: categories.expense,
                }
            }),
            wallets: self.list_wallets()?,
            wallet_balances: self.wallet_current_balances()?,
            wallet_series: self
                .wallet_balance_series(sparkline_days)
                .unwrap_or_default(),
            suggestions: self.operation_suggestions().ok(),
            tag_colors: self.list_tag_colors().ok(),
            tag_palette: self.tag_color_palette(),
        })
    }

    pub fn settings_snapshot(&self) -> Result<SettingsSnapshotDto, LedgeraEngineError> {
        Ok(SettingsSnapshotDto {
            base_currency: self.base_currency()?,
            wallets: self.list_wallets()?,
            wallet_balances: self.wallet_current_balances().ok(),
            wallet_color_palette: self.wallet_color_palette(),
            wallet_icon_catalog: self.wallet_icon_catalog(),
            supported_currencies: self.supported_currencies()?,
            currency_rates: self.currency_rates()?,
            currency_refresh_status: self.currency_refresh_status().ok(),
            currency_provider_statuses: self.currency_provider_statuses().unwrap_or_default(),
            currency_provider_definitions: self.currency_provider_definitions().unwrap_or_default(),
            currency_provider_settings: self.currency_provider_settings().unwrap_or_default(),
        })
    }

    pub fn dashboard_snapshot(&self) -> Result<DashboardDto, LedgeraEngineError> {
        dashboard_payload(&self.db_path)
            .and_then(|mut row| {
                let wallets = current_balances_to_dto(&self.db_path, std::mem::take(&mut row.wallets))?;
                Ok(dashboard_to_dto(row, wallets))
            })
            .map_err(storage_error)
    }

    pub fn dashboard_assets(&self, active_only: bool) -> Result<Vec<AssetDto>, LedgeraEngineError> {
        asset_rows(&self.db_path, active_only)
            .map(|rows| rows.into_iter().map(asset_to_dto).collect())
            .map_err(storage_error)
    }

    pub fn dashboard_create_asset(
        &self,
        name: String,
        category: String,
        currency: String,
        value: String,
        snapshot_date: String,
        note: String,
    ) -> Result<AssetDto, LedgeraEngineError> {
        asset_create(
            &self.db_path,
            &name,
            &category,
            &currency,
            &value,
            &snapshot_date,
            &note,
        )
        .map(asset_to_dto)
        .map_err(storage_error)
    }

    // Signature mirrors the UniFFI UDL method, so it cannot take a request struct.
    #[allow(clippy::too_many_arguments)]
    pub fn dashboard_update_asset(
        &self,
        asset_id: i64,
        name: String,
        category: String,
        currency: String,
        value: String,
        snapshot_date: String,
        note: String,
    ) -> Result<AssetDto, LedgeraEngineError> {
        asset_update(
            &self.db_path,
            asset_id,
            &name,
            &category,
            &currency,
            &value,
            &snapshot_date,
            &note,
        )
        .map(asset_to_dto)
        .map_err(storage_error)
    }

    pub fn dashboard_add_asset_snapshot(
        &self,
        asset_id: i64,
        value: String,
        snapshot_date: String,
        note: String,
    ) -> Result<AssetDto, LedgeraEngineError> {
        asset_add_snapshot(&self.db_path, asset_id, &value, &snapshot_date, &note)
            .map(asset_to_dto)
            .map_err(storage_error)
    }

    pub fn dashboard_add_asset_snapshots(
        &self,
        updates: Vec<DashboardAssetSnapshotUpdate>,
        snapshot_date: String,
    ) -> Result<Vec<AssetDto>, LedgeraEngineError> {
        let payloads = updates
            .into_iter()
            .map(|update| AssetSnapshotUpdatePayload {
                asset_id: update.asset_id,
                value: update.value,
                note: update.note,
            })
            .collect::<Vec<_>>();
        asset_add_snapshots_bulk(&self.db_path, &payloads, &snapshot_date)
            .map(|rows| rows.into_iter().map(asset_to_dto).collect())
            .map_err(storage_error)
    }

    pub fn dashboard_activate_asset(&self, asset_id: i64) -> Result<AssetDto, LedgeraEngineError> {
        asset_activate(&self.db_path, asset_id)
            .map(asset_to_dto)
            .map_err(storage_error)
    }

    /// The asset counts only in the months before that of `day` (YYYY-MM-DD).
    pub fn dashboard_deactivate_asset(
        &self,
        asset_id: i64,
        day: String,
    ) -> Result<AssetDto, LedgeraEngineError> {
        asset_deactivate(&self.db_path, asset_id, &day)
            .map(asset_to_dto)
            .map_err(storage_error)
    }

    /// The asset leaves the lists and totals; its snapshots stay in the capital of the months
    /// before that of `day` (YYYY-MM-DD).
    pub fn dashboard_delete_asset(
        &self,
        asset_id: i64,
        day: String,
    ) -> Result<(), LedgeraEngineError> {
        asset_delete(&self.db_path, asset_id, &day).map_err(storage_error)
    }

    /// Removes the asset with its snapshots, from the past months too.
    pub fn dashboard_erase_asset(&self, asset_id: i64) -> Result<(), LedgeraEngineError> {
        asset_erase(&self.db_path, asset_id).map_err(storage_error)
    }

    pub fn dashboard_goals(&self) -> Result<Vec<GoalDto>, LedgeraEngineError> {
        goal_rows(&self.db_path)
            .map(|rows| rows.into_iter().map(goal_to_dto).collect())
            .map_err(storage_error)
    }

    pub fn dashboard_create_goal(
        &self,
        request: GoalRequestDto,
    ) -> Result<GoalDto, LedgeraEngineError> {
        let created_at = current_local_date();
        let created_at = format!(
            "{:04}-{:02}-{:02}",
            created_at.0, created_at.1, created_at.2
        );
        let money = request.money.clone().map(goal_money);
        goal_add(&self.db_path, &goal_draft(&request, money.as_ref()), &created_at)
            .map(goal_to_dto)
            .map_err(storage_error)
    }

    pub fn dashboard_update_goal(
        &self,
        goal_id: i64,
        request: GoalRequestDto,
    ) -> Result<GoalDto, LedgeraEngineError> {
        let money = request.money.clone().map(goal_money);
        goal_update(&self.db_path, goal_id, &goal_draft(&request, money.as_ref()))
            .map(goal_to_dto)
            .map_err(storage_error)
    }

    /// What a goal in `currency` would count now with this money chosen.
    pub fn dashboard_goal_amount(
        &self,
        currency: String,
        money: Option<GoalMoneyDto>,
    ) -> Result<GoalAmountDto, LedgeraEngineError> {
        let currency = currency.trim().to_uppercase();
        goal_amount(&self.db_path, &currency, money.map(goal_money).as_ref())
            .map(|counted| GoalAmountDto {
                amount: minor_money(counted.amount_minor, &currency),
                missing_rates: counted.missing_rates,
            })
            .map_err(storage_error)
    }

    pub fn dashboard_set_goal_completed(
        &self,
        goal_id: i64,
        completed: bool,
    ) -> Result<(), LedgeraEngineError> {
        goal_set_completed(&self.db_path, goal_id, completed).map_err(storage_error)
    }

    pub fn dashboard_delete_goal(&self, goal_id: i64) -> Result<(), LedgeraEngineError> {
        goal_delete(&self.db_path, goal_id).map_err(storage_error)
    }

    pub fn list_analytics_categories(
        &self,
        period_start: String,
        period_end: String,
    ) -> Result<Vec<String>, LedgeraEngineError> {
        analytics_list_categories(&self.db_path, &period_start, &period_end).map_err(storage_error)
    }

    pub fn list_analytics_tags(
        &self,
        period_start: String,
        period_end: String,
    ) -> Result<Vec<String>, LedgeraEngineError> {
        analytics_list_tags(&self.db_path, &period_start, &period_end).map_err(storage_error)
    }

    pub fn list_analytics_months(&self) -> Result<Vec<String>, LedgeraEngineError> {
        analytics_list_months(&self.db_path).map_err(storage_error)
    }

    pub fn list_analytics_years(&self) -> Result<Vec<String>, LedgeraEngineError> {
        analytics_list_years(&self.db_path).map_err(storage_error)
    }

    pub fn export_report_csv(
        &self,
        filters: ReportFiltersDto,
        path: String,
    ) -> Result<ReportExportResultDto, LedgeraEngineError> {
        report_export_csv(&self.db_path, &report_filters_from_dto(filters), &path)
            .map(report_export_to_dto)
            .map_err(storage_error)
    }

    pub fn export_report_xlsx(
        &self,
        filters: ReportFiltersDto,
        path: String,
    ) -> Result<ReportExportResultDto, LedgeraEngineError> {
        report_export_xlsx(&self.db_path, &report_filters_from_dto(filters), &path)
            .map(report_export_to_dto)
            .map_err(storage_error)
    }

    /// `theme` is the light palette of the app's active theme; `None` keeps the default colors.
    #[uniffi::method(default(theme = None))]
    pub fn export_report_pdf(
        &self,
        filters: ReportFiltersDto,
        path: String,
        theme: Option<ReportPdfThemeDto>,
    ) -> Result<ReportExportResultDto, LedgeraEngineError> {
        let theme = theme.map(report_pdf_theme_from_dto).unwrap_or_default();
        report_export_pdf_themed(
            &self.db_path,
            &report_filters_from_dto(filters),
            &path,
            &theme,
        )
            .map(report_export_to_dto)
            .map_err(storage_error)
    }

    pub fn base_currency(&self) -> Result<String, LedgeraEngineError> {
        base_currency_code(&self.db_path).map_err(storage_error)
    }

    pub fn set_base_currency(&self, currency: String) -> Result<String, LedgeraEngineError> {
        set_base_currency(&self.db_path, &currency).map_err(storage_error)
    }

    pub fn supported_currencies(&self) -> Result<Vec<String>, LedgeraEngineError> {
        supported_currencies(&self.db_path).map_err(storage_error)
    }

    pub fn currency_rates(&self) -> Result<Vec<CurrencyRateDto>, LedgeraEngineError> {
        currency_rate_rows(&self.db_path)
            .map(|rows| rows.into_iter().map(currency_rate_to_dto).collect())
            .map_err(storage_error)
    }

    pub fn upsert_currency_rate(
        &self,
        request: CurrencyRateRequest,
    ) -> Result<CurrencyRateDto, LedgeraEngineError> {
        upsert_currency_rate(
            &self.db_path,
            &CurrencyRatePayload {
                base_currency: request.base_currency,
                currency: request.currency,
                rate: request.rate,
                effective_date: request.effective_date,
                source: request.source,
            },
        )
        .map(currency_rate_to_dto)
        .map_err(storage_error)
    }

    pub fn delete_currency_rate(&self, rate_id: i64) -> Result<bool, LedgeraEngineError> {
        delete_currency_rate(&self.db_path, rate_id).map_err(storage_error)
    }

    pub fn refresh_currency_rates(
        &self,
        request: CurrencyRefreshRequest,
    ) -> Result<CurrencyRefreshResultDto, LedgeraEngineError> {
        let refresh_id = if request.refresh_id.trim().is_empty() {
            format!("{}-{}", request.effective_date, request.fetched_at)
        } else {
            request.refresh_id.clone()
        };
        refresh_currency_rates(
            &self.db_path,
            &CurrencyRefreshRequestPayload {
                refresh_id,
                backend: request.backend,
                base_currency: request.base_currency,
                primary_provider: request.primary_provider,
                fallback_provider: request.fallback_provider,
                effective_date: request.effective_date,
                fetched_at: request.fetched_at,
                provider_payload: request.provider_payload,
                payload_format: request.payload_format,
                api_key: request.api_key,
                fallback_api_key: request.fallback_api_key,
                credential_ref: request.credential_ref,
                timeout_seconds: request.timeout_seconds,
                dry_run: request.dry_run,
            },
        )
        .map(currency_refresh_result_to_dto)
        .map_err(storage_error)
    }

    pub fn currency_refresh_status(&self) -> Result<CurrencyRefreshStatusDto, LedgeraEngineError> {
        latest_currency_refresh_status(&self.db_path)
            .map(currency_refresh_status_to_dto)
            .map_err(storage_error)
    }

    pub fn currency_rate_snapshots(
        &self,
    ) -> Result<Vec<CurrencyRateSnapshotDto>, LedgeraEngineError> {
        currency_rate_snapshot_rows(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(currency_rate_snapshot_to_dto)
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn currency_provider_statuses(
        &self,
    ) -> Result<Vec<CurrencyProviderStatusDto>, LedgeraEngineError> {
        let run = latest_currency_refresh_status(&self.db_path).ok();
        let provider_settings =
            currency_provider_setting_rows(&self.db_path).map_err(storage_error)?;
        // What a refresh asks first while nobody has chosen a provider.
        let chosen = provider_settings.iter().any(|setting| {
            setting.primary_enabled
                || setting.mode == "primary"
                || SUPPORTED_CURRENCY_PROVIDER_NAMES.contains(&setting.provider_id.as_str())
        });
        let asked_first = run
            .as_ref()
            .map(|run| run.requested_provider.as_str())
            .filter(|name| !["", "static", "cache"].contains(name))
            .unwrap_or("nbk");
        let selected = if chosen { "" } else { asked_first };
        let mut result: Vec<CurrencyProviderStatusDto> = SUPPORTED_CURRENCY_PROVIDER_NAMES
            .iter()
            .copied()
            .map(|name| {
                let configured_setting = provider_settings
                    .iter()
                    .find(|setting| setting.provider_id == name);
                let (last_status, diagnostic) = answer_of_provider(run.as_ref(), name);
                CurrencyProviderStatusDto {
                    name: name.to_owned(),
                    configured: true,
                    selected: configured_setting
                        .map(|setting| setting.primary_enabled || setting.mode == "primary")
                        .unwrap_or(selected == name),
                    last_status: if configured_setting
                        .map(|setting| setting.mode == "manual-only")
                        .unwrap_or(false)
                    {
                        "manual-only".to_owned()
                    } else {
                        last_status
                    },
                    diagnostic,
                }
            })
            .collect();
        for definition in currency_provider_definition_rows(&self.db_path).map_err(storage_error)? {
            let provider_id = definition.provider_id;
            let configured_setting = provider_settings
                .iter()
                .find(|setting| setting.provider_id == provider_id);
            let (last_status, diagnostic) = answer_of_provider(run.as_ref(), &provider_id);
            result.push(CurrencyProviderStatusDto {
                name: provider_id.clone(),
                configured: definition.active,
                selected: configured_setting
                    .map(|setting| setting.primary_enabled || setting.mode == "primary")
                    .unwrap_or(selected == provider_id),
                last_status: if definition.active {
                    last_status
                } else {
                    "manual-only".to_owned()
                },
                diagnostic,
            });
        }
        Ok(result)
    }

    pub fn currency_provider_definitions(
        &self,
    ) -> Result<Vec<CurrencyProviderDefinitionDto>, LedgeraEngineError> {
        currency_provider_definition_rows(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(currency_provider_definition_to_dto)
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn currency_provider_settings(
        &self,
    ) -> Result<Vec<CurrencyProviderSettingDto>, LedgeraEngineError> {
        currency_provider_setting_rows(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(currency_provider_setting_to_dto)
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn upsert_currency_provider_setting(
        &self,
        request: CurrencyProviderSettingRequest,
    ) -> Result<CurrencyProviderSettingDto, LedgeraEngineError> {
        upsert_currency_provider_setting(
            &self.db_path,
            &CurrencyProviderSettingPayload {
                provider_id: request.provider_id,
                mode: request.mode,
                primary_enabled: request.primary_enabled,
                fallback_enabled: request.fallback_enabled,
                credential_status: request.credential_status,
            },
        )
        .map(currency_provider_setting_to_dto)
        .map_err(storage_error)
    }

    pub fn upsert_currency_provider_definition(
        &self,
        request: CurrencyProviderDefinitionRequest,
    ) -> Result<CurrencyProviderDefinitionDto, LedgeraEngineError> {
        let now = current_local_date_text();
        upsert_currency_provider_definition(
            &self.db_path,
            &provider_definition_payload(request),
            &now,
        )
        .map(currency_provider_definition_to_dto)
        .map_err(storage_error)
    }

    /// Every problem the form for a custom provider should show; empty means it can be saved.
    pub fn check_currency_provider_definition(
        &self,
        request: CurrencyProviderDefinitionRequest,
    ) -> Vec<String> {
        currency_provider_definition_problems(&provider_definition_payload(request))
    }

    pub fn delete_currency_provider_definition(
        &self,
        provider_id: String,
    ) -> Result<bool, LedgeraEngineError> {
        delete_currency_provider_definition(&self.db_path, &provider_id).map_err(storage_error)
    }

    pub fn test_currency_provider(
        &self,
        request: CurrencyProviderTestRequest,
    ) -> Result<CurrencyProviderTestResultDto, LedgeraEngineError> {
        test_currency_provider_definition(
            &self.db_path,
            &request.provider_id,
            &request.base_currency,
            &request.effective_date,
            &request.tested_at,
            &request.provider_payload,
            &request.api_key,
        )
        .map(currency_provider_test_result_to_dto)
        .map_err(storage_error)
    }

    pub fn list_records(
        &self,
        filter: RecordFilterDto,
    ) -> Result<Vec<RecordDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        let filter = record_filter_from_dto(filter);
        let rows = filtered_record_list_rows(&self.db_path, &filter).map_err(storage_error)?;
        self.records_to_dto(rows, &filter, &base)
    }

    pub fn get_record(&self, record_id: i64) -> Result<Option<RecordDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        standalone_record_get_row(&self.db_path, record_id)
            .map(|row| row.map(|row| record_to_dto(row, &base)))
            .map_err(storage_error)
    }

    pub fn create_record(
        &self,
        request: CreateRecordRequest,
    ) -> Result<RecordDto, LedgeraEngineError> {
        self.create_record_with_tag_colors(request, Vec::new())
    }

    pub fn create_record_with_tag_colors(
        &self,
        request: CreateRecordRequest,
        tag_colors: Vec<TagColorAssignment>,
    ) -> Result<RecordDto, LedgeraEngineError> {
        validate_create_request(&request)?;
        let payload = StandaloneRecordCreatePayload {
            record_type: request.record_type,
            date: request.date,
            wallet_id: request.wallet_id,
            amount_original: request.amount_original,
            currency: request.currency,
            rate_at_operation: request.rate_at_operation,
            amount_base: request.amount_base,
            category: request.category,
            note: request.note,
            tags: request.tags,
        };
        let assignments = tag_colors
            .into_iter()
            .map(|assignment| StorageTagColorAssignment {
                name: assignment.name,
                color: assignment.color,
            })
            .collect::<Vec<_>>();
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        create_standalone_record_with_tag_colors(&self.db_path, &payload, &assignments)
            .map(|row| record_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn update_record(
        &self,
        record_id: i64,
        request: UpdateRecordRequest,
    ) -> Result<RecordDto, LedgeraEngineError> {
        self.update_record_with_tag_colors(record_id, request, Vec::new())
    }

    pub fn update_record_with_tag_colors(
        &self,
        record_id: i64,
        request: UpdateRecordRequest,
        tag_colors: Vec<TagColorAssignment>,
    ) -> Result<RecordDto, LedgeraEngineError> {
        validate_update_request(&request)?;
        let payload = StandaloneRecordUpdatePayload {
            record_type: request.record_type,
            date: request.date,
            wallet_id: request.wallet_id,
            amount_original: request.amount_original,
            currency: request.currency,
            rate_at_operation: request.rate_at_operation,
            amount_base: request.amount_base,
            category: request.category,
            note: request.note,
            tags: request.tags,
        };
        let assignments = tag_colors
            .into_iter()
            .map(|assignment| StorageTagColorAssignment {
                name: assignment.name,
                color: assignment.color,
            })
            .collect::<Vec<_>>();
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        update_standalone_record_with_tag_colors(&self.db_path, record_id, &payload, &assignments)
            .map(|row| record_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn delete_record(&self, record_id: i64) -> Result<bool, LedgeraEngineError> {
        delete_standalone_record(&self.db_path, record_id).map_err(storage_error)
    }

    pub fn create_transfer(
        &self,
        request: CreateTransferRequest,
    ) -> Result<CreateTransferResult, LedgeraEngineError> {
        let payload = TransferCreatePayload {
            from_wallet_id: request.from_wallet_id,
            to_wallet_id: request.to_wallet_id,
            date: request.date,
            amount: request.amount,
            currency: request.currency,
            note: request.note,
            commission_amount: request.commission_amount,
            commission_currency: request.commission_currency,
        };
        create_transfer(&self.db_path, &payload)
            .map(|row| CreateTransferResult {
                transfer_id: row.id,
            })
            .map_err(storage_error)
    }

    pub fn create_currency_transfer(
        &self,
        request: CurrencyTransferRequest,
    ) -> Result<CurrencyTransferDto, LedgeraEngineError> {
        create_currency_transfer(
            &self.db_path,
            &CurrencyTransferCreatePayload {
                from_wallet_id: request.from_wallet_id,
                to_wallet_id: request.to_wallet_id,
                date: request.date,
                amount: request.amount,
                amount_currency: request.amount_currency,
                note: request.note,
                commission_amount: request.commission_amount,
                commission_currency: request.commission_currency,
            },
        )
        .map(currency_transfer_to_dto)
        .map_err(storage_error)
    }

    pub fn quote_currency_transfer(
        &self,
        request: CurrencyTransferRequest,
    ) -> Result<CurrencyTransferQuoteDto, LedgeraEngineError> {
        currency_transfer_quote(
            &self.db_path,
            &CurrencyTransferCreatePayload {
                from_wallet_id: request.from_wallet_id,
                to_wallet_id: request.to_wallet_id,
                date: request.date,
                amount: request.amount,
                amount_currency: request.amount_currency,
                note: request.note,
                commission_amount: request.commission_amount,
                commission_currency: request.commission_currency,
            },
        )
        .map(currency_transfer_quote_to_dto)
        .map_err(storage_error)
    }

    pub fn get_transfer(
        &self,
        transfer_id: i64,
    ) -> Result<Option<TransferDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        transfer_get_row(&self.db_path, transfer_id)
            .map(|row| row.map(|row| transfer_to_dto(row, &base)))
            .map_err(storage_error)
    }

    pub fn update_transfer(
        &self,
        transfer_id: i64,
        request: UpdateTransferRequest,
    ) -> Result<UpdateTransferResult, LedgeraEngineError> {
        let payload = TransferUpdatePayload {
            from_wallet_id: request.from_wallet_id,
            to_wallet_id: request.to_wallet_id,
            date: request.date,
            amount: request.amount,
            currency: request.currency,
            note: request.note,
        };
        update_transfer(&self.db_path, transfer_id, &payload)
            .map(|row| UpdateTransferResult {
                transfer_id: row.id,
            })
            .map_err(storage_error)
    }

    pub fn delete_transfer(&self, transfer_id: i64) -> Result<bool, LedgeraEngineError> {
        delete_transfer(&self.db_path, transfer_id).map_err(storage_error)
    }

    pub fn delete_all_operations(&self) -> Result<OperationDeleteResultDto, LedgeraEngineError> {
        delete_all_operations_keeping_copy(&self.db_path)
            .map(operation_delete_to_dto)
            .map_err(storage_error)
    }

    /// What to warn about before these operations are deleted.
    pub fn overdrafts_after_delete(
        &self,
        record_ids: Vec<i64>,
        transfer_ids: Vec<i64>,
    ) -> Result<Vec<WalletOverdraftDto>, LedgeraEngineError> {
        let rows = overdrafts_after_delete(&self.db_path, &record_ids, &transfer_ids)
            .map_err(storage_error)?;
        Ok(rows
            .into_iter()
            .map(|row| WalletOverdraftDto {
                balance_after: minor_money(row.balance_after_minor, &row.currency),
                wallet_name: row.wallet_name,
            })
            .collect())
    }

    pub fn delete_operations_selection(
        &self,
        record_ids: Vec<i64>,
        transfer_ids: Vec<i64>,
    ) -> Result<OperationDeleteResultDto, LedgeraEngineError> {
        delete_operations_selection(&self.db_path, &record_ids, &transfer_ids)
            .map(operation_delete_to_dto)
            .map_err(storage_error)
    }

    pub fn preview_import_records_csv(
        &self,
        path: String,
    ) -> Result<OperationImportResultDto, LedgeraEngineError> {
        preview_import_records_csv(&self.db_path, &path)
            .map(operation_import_to_dto)
            .map_err(storage_error)
    }

    pub fn import_records_csv(
        &self,
        path: String,
    ) -> Result<OperationImportResultDto, LedgeraEngineError> {
        import_records_csv(&self.db_path, &path)
            .map(operation_import_to_dto)
            .map_err(storage_error)
    }

    pub fn export_records_csv(
        &self,
        path: String,
    ) -> Result<OperationExportResultDto, LedgeraEngineError> {
        export_records_csv(&self.db_path, &path)
            .map(operation_export_to_dto)
            .map_err(storage_error)
    }

    pub fn preview_import_records_xlsx(
        &self,
        path: String,
    ) -> Result<OperationImportResultDto, LedgeraEngineError> {
        preview_import_records_xlsx(&self.db_path, &path)
            .map(operation_import_to_dto)
            .map_err(storage_error)
    }

    pub fn import_records_xlsx(
        &self,
        path: String,
    ) -> Result<OperationImportResultDto, LedgeraEngineError> {
        import_records_xlsx(&self.db_path, &path)
            .map(operation_import_to_dto)
            .map_err(storage_error)
    }

    pub fn export_records_xlsx(
        &self,
        path: String,
    ) -> Result<OperationExportResultDto, LedgeraEngineError> {
        export_records_xlsx(&self.db_path, &path)
            .map(operation_export_to_dto)
            .map_err(storage_error)
    }

    pub fn list_tags(&self) -> Result<Vec<String>, LedgeraEngineError> {
        tag_names(&self.db_path).map_err(storage_error)
    }

    pub fn list_categories(&self, record_type: String) -> Result<Vec<String>, LedgeraEngineError> {
        distinct_record_categories(&self.db_path, &record_type).map_err(storage_error)
    }

    pub fn list_record_notes(
        &self,
        record_type: Option<String>,
    ) -> Result<Vec<String>, LedgeraEngineError> {
        distinct_record_notes(&self.db_path, record_type.as_deref()).map_err(storage_error)
    }

    pub fn operation_suggestions(&self) -> Result<OperationSuggestionsDto, LedgeraEngineError> {
        operation_suggestions(&self.db_path)
            .map(|suggestions| OperationSuggestionsDto {
                tags: suggestions.tags,
                income_categories: suggestions.income_categories,
                expense_categories: suggestions.expense_categories,
                notes: suggestions.notes,
                income_notes: suggestions.income_notes,
                expense_notes: suggestions.expense_notes,
            })
            .map_err(storage_error)
    }

    pub fn list_tag_colors(&self) -> Result<Vec<TagColorDto>, LedgeraEngineError> {
        tag_color_rows(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(|row| TagColorDto {
                        name: row.name,
                        color: row.color,
                    })
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn tag_color_palette(&self) -> Vec<String> {
        tag_color_palette()
    }

    pub fn normalize_tag_colors(&self) -> Result<(), LedgeraEngineError> {
        normalize_tag_colors(&self.db_path).map_err(storage_error)
    }

    pub fn list_wallets(&self) -> Result<Vec<WalletDto>, LedgeraEngineError> {
        wallet_list_rows(&self.db_path)
            .map(|rows| rows.into_iter().map(wallet_to_dto).collect())
            .map_err(storage_error)
    }

    pub fn set_system_wallet_initial_balance(
        &self,
        initial_balance: String,
    ) -> Result<WalletDto, LedgeraEngineError> {
        set_system_wallet_initial_balance(&self.db_path, &initial_balance)
            .map(wallet_to_dto)
            .map_err(storage_error)
    }

    /// True on the first launch of a ledger this engine just created: the UI must ask for the
    /// base currency before anything is recorded.
    pub fn initial_setup_pending(&self) -> Result<bool, LedgeraEngineError> {
        initial_setup_pending(&self.db_path).map_err(storage_error)
    }

    pub fn complete_initial_setup(
        &self,
        base_currency: String,
        wallet_name: String,
        initial_balance: String,
    ) -> Result<WalletDto, LedgeraEngineError> {
        complete_initial_setup(&self.db_path, &base_currency, &wallet_name, &initial_balance)
            .map(wallet_to_dto)
            .map_err(storage_error)
    }

    pub fn set_system_wallet_details(
        &self,
        name: String,
        initial_balance: String,
    ) -> Result<WalletDto, LedgeraEngineError> {
        set_system_wallet_details(&self.db_path, &name, &initial_balance)
            .map(wallet_to_dto)
            .map_err(storage_error)
    }

    pub fn create_wallet(
        &self,
        request: CreateWalletRequest,
    ) -> Result<WalletDto, LedgeraEngineError> {
        let payload = WalletCreatePayload {
            name: request.name,
            currency: request.currency,
            initial_balance: request.initial_balance,
            allow_negative: request.allow_negative,
        };
        create_wallet(&self.db_path, &payload)
            .map(wallet_to_dto)
            .map_err(storage_error)
    }

    pub fn create_wallet_with_profile(
        &self,
        request: CreateWalletProfileRequest,
    ) -> Result<WalletDto, LedgeraEngineError> {
        let payload = WalletCreatePayload {
            name: request.name,
            currency: request.currency,
            initial_balance: request.initial_balance,
            allow_negative: request.allow_negative,
        };
        create_wallet_with_profile(&self.db_path, &payload, &request.color, &request.icon)
            .map(wallet_to_dto)
            .map_err(storage_error)
    }

    pub fn update_wallet_profile(
        &self,
        request: WalletProfileRequest,
    ) -> Result<WalletDto, LedgeraEngineError> {
        update_wallet_profile(
            &self.db_path,
            &WalletProfileUpdatePayload {
                wallet_id: request.wallet_id,
                name: request.name,
                color: request.color,
                icon: request.icon,
                allow_negative: request.allow_negative,
            },
        )
        .map(wallet_to_dto)
        .map_err(storage_error)
    }

    pub fn wallet_color_palette(&self) -> Vec<String> {
        wallet_color_palette()
    }

    pub fn wallet_icon_catalog(&self) -> Vec<String> {
        wallet_icon_catalog()
    }

    pub fn delete_wallet(
        &self,
        wallet_id: i64,
    ) -> Result<WalletDeleteResultDto, LedgeraEngineError> {
        delete_wallet(&self.db_path, wallet_id)
            .map(|result| WalletDeleteResultDto {
                wallet_id: result.wallet_id,
                action: result.action,
            })
            .map_err(storage_error)
    }

    pub fn list_budgets(&self) -> Result<Vec<BudgetDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        budget_rows(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(|row| budget_to_dto(row, &base))
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn list_budget_results(
        &self,
        today: Option<String>,
    ) -> Result<Vec<BudgetResultDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        budget_results(&self.db_path, today.as_deref())
            .map(|rows| {
                rows.into_iter()
                    .map(|row| budget_result_to_dto(row, &base))
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn create_budget(
        &self,
        request: CreateBudgetRequest,
    ) -> Result<BudgetDto, LedgeraEngineError> {
        let (limit_value, limit_base_minor) = budget_limit_values(&request.limit_base)?;
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        budget_create(
            &self.db_path,
            BudgetCreatePayload {
                category: &request.category,
                scope_type: &request.scope_type,
                scope_value: &request.scope_value,
                start_date: &request.start_date,
                end_date: &request.end_date,
                limit_base: limit_value,
                limit_base_minor,
                include_mandatory: request.include_mandatory,
            },
        )
        .map(|row| budget_to_dto(row, &base))
        .map_err(storage_error)
    }

    pub fn update_budget_limit(
        &self,
        budget_id: i64,
        limit_base: String,
    ) -> Result<BudgetDto, LedgeraEngineError> {
        let (limit_value, limit_base_minor) = budget_limit_values(&limit_base)?;
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        budget_update_limit(&self.db_path, budget_id, limit_value, limit_base_minor)
            .map(|row| budget_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn delete_budget(&self, budget_id: i64) -> Result<bool, LedgeraEngineError> {
        budget_delete(&self.db_path, budget_id)
            .map(|_| true)
            .map_err(storage_error)
    }

    pub fn distribution_items(
        &self,
        active_only: bool,
    ) -> Result<Vec<DistributionItemDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_item_rows(&self.db_path, active_only)
            .map(|rows| {
                rows.into_iter()
                    .map(|row| distribution_item_to_dto(row, &base))
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn distribution_subitems(
        &self,
        item_id: i64,
        active_only: bool,
    ) -> Result<Vec<DistributionSubitemDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_subitem_rows(&self.db_path, item_id, active_only)
            .map(|rows| {
                rows.into_iter()
                    .map(|row| distribution_subitem_to_dto(row, &base))
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn distribution_create_item(
        &self,
        request: CreateDistributionItemRequest,
    ) -> Result<DistributionItemDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        let pct_minor = (request.pct * 100.0).round() as i64;
        distribution_create_item(
            &self.db_path,
            &request.name,
            &request.group_name,
            request.sort_order,
            request.pct,
            pct_minor,
        )
        .map(|row| distribution_item_to_dto(row, &base))
        .map_err(storage_error)
    }

    pub fn distribution_create_subitem(
        &self,
        request: CreateDistributionSubitemRequest,
    ) -> Result<DistributionSubitemDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        let pct_minor = (request.pct * 100.0).round() as i64;
        distribution_create_subitem(
            &self.db_path,
            request.item_id,
            &request.name,
            request.sort_order,
            request.pct,
            pct_minor,
        )
        .map(|row| distribution_subitem_to_dto(row, &base))
        .map_err(storage_error)
    }

    pub fn distribution_update_item_pct(
        &self,
        item_id: i64,
        pct: f64,
    ) -> Result<DistributionItemDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_update_item_pct(&self.db_path, item_id, pct, (pct * 100.0).round() as i64)
            .map(|row| distribution_item_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn distribution_update_subitem_pct(
        &self,
        subitem_id: i64,
        pct: f64,
    ) -> Result<DistributionSubitemDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_update_subitem_pct(
            &self.db_path,
            subitem_id,
            pct,
            (pct * 100.0).round() as i64,
        )
        .map(|row| distribution_subitem_to_dto(row, &base))
        .map_err(storage_error)
    }

    pub fn distribution_update_item(
        &self,
        item_id: i64,
        name: String,
        pct: f64,
    ) -> Result<DistributionItemDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_update_item(
            &self.db_path,
            item_id,
            &name,
            pct,
            (pct * 100.0).round() as i64,
        )
        .map(|row| distribution_item_to_dto(row, &base))
        .map_err(storage_error)
    }

    pub fn distribution_update_item_name(
        &self,
        item_id: i64,
        name: String,
    ) -> Result<DistributionItemDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_update_item_name(&self.db_path, item_id, &name)
            .map(|row| distribution_item_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn distribution_update_subitem(
        &self,
        subitem_id: i64,
        name: String,
        pct: f64,
    ) -> Result<DistributionSubitemDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_update_subitem(
            &self.db_path,
            subitem_id,
            &name,
            pct,
            (pct * 100.0).round() as i64,
        )
        .map(|row| distribution_subitem_to_dto(row, &base))
        .map_err(storage_error)
    }

    pub fn distribution_update_subitem_name(
        &self,
        subitem_id: i64,
        name: String,
    ) -> Result<DistributionSubitemDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_update_subitem_name(&self.db_path, subitem_id, &name)
            .map(|row| distribution_subitem_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn distribution_update_item_order(
        &self,
        item_id: i64,
        sort_order: i64,
    ) -> Result<(), LedgeraEngineError> {
        distribution_update_item_order(&self.db_path, item_id, sort_order).map_err(storage_error)
    }

    pub fn distribution_update_subitem_order(
        &self,
        subitem_id: i64,
        sort_order: i64,
    ) -> Result<(), LedgeraEngineError> {
        distribution_update_subitem_order(&self.db_path, subitem_id, sort_order)
            .map_err(storage_error)
    }

    pub fn distribution_delete_item(&self, item_id: i64) -> Result<(), LedgeraEngineError> {
        distribution_delete_item(&self.db_path, item_id).map_err(storage_error)
    }

    pub fn distribution_delete_subitem(&self, subitem_id: i64) -> Result<(), LedgeraEngineError> {
        distribution_delete_subitem(&self.db_path, subitem_id).map_err(storage_error)
    }

    pub fn distribution_validate(
        &self,
    ) -> Result<Vec<DistributionValidationDto>, LedgeraEngineError> {
        distribution_validate_structure(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(|row| DistributionValidationDto {
                        level: row.level,
                        message: row.message,
                    })
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn distribution_monthly(
        &self,
        month: String,
    ) -> Result<DistributionMonthlyDto, LedgeraEngineError> {
        let (start, end) = distribution_month_bounds(&month)?;
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        distribution_monthly_payload(&self.db_path, &month, &start, &end)
            .map(|row| distribution_monthly_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn distribution_history(
        &self,
        start_month: String,
        end_month: String,
    ) -> Result<Vec<DistributionMonthlyDto>, LedgeraEngineError> {
        distribution_history_months(&self.db_path, &start_month, &end_month)
            .map_err(storage_error)?
            .into_iter()
            .map(|month| self.distribution_monthly(month))
            .collect()
    }

    pub fn distribution_available_months(&self) -> Result<Vec<String>, LedgeraEngineError> {
        distribution_available_months(&self.db_path).map_err(storage_error)
    }

    pub fn distribution_freeze_closed_months(
        &self,
        cutoff_month: String,
    ) -> Result<Vec<String>, LedgeraEngineError> {
        distribution_freeze_closed_months(&self.db_path, &cutoff_month).map_err(storage_error)
    }

    pub fn distribution_is_month_fixed(&self, month: String) -> Result<bool, LedgeraEngineError> {
        distribution_is_month_fixed(&self.db_path, &month).map_err(storage_error)
    }

    pub fn distribution_is_month_auto_fixed(
        &self,
        month: String,
    ) -> Result<bool, LedgeraEngineError> {
        distribution_is_month_auto_fixed(&self.db_path, &month).map_err(storage_error)
    }

    pub fn distribution_freeze_month(
        &self,
        month: String,
        auto_fixed: bool,
    ) -> Result<DistributionFrozenRowDto, LedgeraEngineError> {
        let distribution = self.distribution_monthly(month.clone())?;
        let mut columns = vec![
            DistributionColumnDto {
                key: "month".to_owned(),
                label: "Month".to_owned(),
                value: month.clone(),
            },
            DistributionColumnDto {
                key: "fixed".to_owned(),
                label: "Fixed".to_owned(),
                value: "Yes".to_owned(),
            },
            DistributionColumnDto {
                key: "net_income".to_owned(),
                label: "Net income".to_owned(),
                value: format_money_minor(distribution.net_income_base.minor),
            },
        ];
        for item in &distribution.items {
            columns.push(DistributionColumnDto {
                key: format!("item_{}", item.id),
                label: item.name.clone(),
                value: format_money_minor(item.amount_base.minor),
            });
            for subitem in &item.subitems {
                columns.push(DistributionColumnDto {
                    key: format!("sub_{}", subitem.id),
                    label: subitem.name.clone(),
                    value: format_money_minor(subitem.amount_base.minor),
                });
            }
        }
        let row = DistributionFrozenRowDto {
            month,
            columns,
            is_negative: distribution.is_negative,
            auto_fixed,
        };
        let headings: Vec<(String, String)> = row
            .columns
            .iter()
            .map(|column| (column.key.clone(), column.label.clone()))
            .collect();
        let values: Vec<(String, String)> = row
            .columns
            .iter()
            .map(|column| (column.key.clone(), column.value.clone()))
            .collect();
        let payload = FrozenDistributionPayload {
            month: row.month.clone(),
            column_order: row
                .columns
                .iter()
                .map(|column| column.key.clone())
                .collect(),
            headings_by_column: headings,
            values_by_column: values,
            is_negative: row.is_negative,
            auto_fixed: row.auto_fixed,
        };
        distribution_write_frozen_row(&self.db_path, &payload).map_err(storage_error)?;
        Ok(row)
    }

    pub fn distribution_unfreeze_month(&self, month: String) -> Result<(), LedgeraEngineError> {
        distribution_unfreeze_month(&self.db_path, &month).map_err(storage_error)
    }

    pub fn distribution_frozen_rows(
        &self,
        start_month: Option<String>,
        end_month: Option<String>,
    ) -> Result<Vec<DistributionFrozenRowDto>, LedgeraEngineError> {
        distribution_frozen_rows(&self.db_path, start_month.as_deref(), end_month.as_deref())
            .map(|rows| rows.into_iter().map(distribution_frozen_to_dto).collect())
            .map_err(storage_error)
    }

    pub fn list_debts(&self) -> Result<Vec<DebtDto>, LedgeraEngineError> {
        let overpaid = debt_overpaid_minor(&self.db_path).map_err(storage_error)?;
        let keys = debt_keys(&self.db_path).map_err(storage_error)?;
        debt_rows(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(|row| {
                        let excess = overpaid
                            .get(&row.id)
                            .map(|minor| minor_money(*minor, &row.currency));
                        DebtDto {
                            overpaid_amount: excess,
                            key: keys.get(&row.id).cloned(),
                            ..debt_to_dto(row)
                        }
                    })
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn list_debt_payments(
        &self,
        debt_id: i64,
    ) -> Result<Vec<DebtPaymentDto>, LedgeraEngineError> {
        let currency = debt_currency(&self.db_path, debt_id)?;
        let records = debt_payment_record_keys(&self.db_path).map_err(storage_error)?;
        debt_payment_rows(&self.db_path, Some(debt_id))
            .map(|rows| {
                rows.into_iter()
                    .map(|row| DebtPaymentDto {
                        record_key: records.get(&row.id).cloned(),
                        ..debt_payment_to_dto(row, &currency)
                    })
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn create_debt(&self, request: CreateDebtRequest) -> Result<DebtDto, LedgeraEngineError> {
        let payload = DebtCreatePayload {
            kind: request.kind,
            contact_name: request.contact_name,
            wallet_id: request.wallet_id,
            amount: request.amount,
            currency: request.currency,
            created_at: request.created_at,
            note: request.note,
        };
        debt_create(&self.db_path, &payload)
            .map(debt_to_dto)
            .map_err(storage_error)
    }

    pub fn update_debt(&self, request: UpdateDebtRequest) -> Result<DebtDto, LedgeraEngineError> {
        let payload = DebtUpdatePayload {
            debt_id: request.debt_id,
            contact_name: request.contact_name,
            amount: request.amount,
            created_at: request.created_at,
        };
        let row = debt_update(&self.db_path, &payload).map_err(storage_error)?;
        let overpaid = debt_overpaid_minor(&self.db_path).map_err(storage_error)?;
        let excess = overpaid
            .get(&row.id)
            .map(|minor| minor_money(*minor, &row.currency));
        Ok(DebtDto {
            overpaid_amount: excess,
            ..debt_to_dto(row)
        })
    }

    pub fn register_debt_payment(
        &self,
        request: RegisterDebtPaymentRequest,
    ) -> Result<DebtPaymentDto, LedgeraEngineError> {
        let currency = debt_currency(&self.db_path, request.debt_id)?;
        debt_register_payment_validated(&self.db_path, &debt_payment_request_payload(request))
            .map(|row| debt_payment_to_dto(row, &currency))
            .map_err(storage_error)
    }

    pub fn register_debt_write_off(
        &self,
        request: RegisterDebtPaymentRequest,
    ) -> Result<DebtPaymentDto, LedgeraEngineError> {
        let currency = debt_currency(&self.db_path, request.debt_id)?;
        debt_register_write_off_validated(&self.db_path, &debt_payment_request_payload(request))
            .map(|row| debt_payment_to_dto(row, &currency))
            .map_err(storage_error)
    }

    pub fn close_debt(
        &self,
        request: RegisterDebtPaymentRequest,
    ) -> Result<DebtDto, LedgeraEngineError> {
        debt_close_validated(&self.db_path, &debt_payment_request_payload(request))
            .map(debt_to_dto)
            .map_err(storage_error)
    }

    pub fn delete_debt(&self, debt_id: i64) -> Result<bool, LedgeraEngineError> {
        debt_delete(&self.db_path, debt_id)
            .map(|_| true)
            .map_err(storage_error)
    }

    pub fn delete_debt_payment(
        &self,
        payment_id: i64,
        delete_linked_record: bool,
    ) -> Result<DebtDto, LedgeraEngineError> {
        debt_delete_payment(&self.db_path, payment_id, delete_linked_record)
            .map(debt_to_dto)
            .map_err(storage_error)
    }

    pub fn list_mandatory_templates(
        &self,
    ) -> Result<Vec<MandatoryTemplateDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        let keys = template_keys(&self.db_path).map_err(storage_error)?;
        let mut payments = template_payment_filters(&self.db_path).map_err(storage_error)?;
        mandatory_expense_rows(&self.db_path)
            .map(|rows| {
                rows.into_iter()
                    .map(|row| MandatoryTemplateDto {
                        key: keys.get(&row.id).cloned(),
                        payments_filter: payments.remove(&row.id).map(record_filter_to_dto),
                        ..mandatory_template_to_dto(row, &base)
                    })
                    .collect()
            })
            .map_err(storage_error)
    }

    pub fn get_mandatory_template(
        &self,
        template_id: i64,
    ) -> Result<Option<MandatoryTemplateDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        mandatory_expense_row(&self.db_path, template_id)
            .map(|row| row.map(|row| mandatory_template_to_dto(row, &base)))
            .map_err(storage_error)
    }

    pub fn create_mandatory_template(
        &self,
        request: CreateMandatoryTemplateRequest,
    ) -> Result<MandatoryTemplateDto, LedgeraEngineError> {
        let payload = MandatoryTemplateCreatePayload {
            wallet_id: request.wallet_id,
            amount_original: request.amount_original,
            currency: request.currency,
            category: request.category,
            note: request.note,
            period: request.period,
            date: request.date,
        };
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        mandatory_template_create(&self.db_path, &payload)
            .map(|row| mandatory_template_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn quote_mandatory_template(
        &self,
        request: MandatoryTemplateQuoteRequest,
    ) -> Result<MandatoryTemplateQuoteDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        mandatory_template_quote(
            &self.db_path,
            &MandatoryTemplateQuotePayload {
                amount_original: request.amount_original,
                currency: request.currency,
                date: request.date,
                rate: request.rate,
            },
        )
        .map(|quote| MandatoryTemplateQuoteDto {
            rate_at_operation: quote.rate_at_operation,
            amount_base: minor_money(quote.amount_base_minor, &base),
        })
        .map_err(storage_error)
    }

    pub fn update_mandatory_template(
        &self,
        template_id: i64,
        request: UpdateMandatoryTemplateRequest,
    ) -> Result<MandatoryTemplateDto, LedgeraEngineError> {
        let payload = MandatoryTemplateUpdatePayload {
            wallet_id: request.wallet_id,
            amount_original: request.amount_original,
            amount_base: request.amount_base,
            period: request.period,
            date: request.date,
        };
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        mandatory_template_update(&self.db_path, template_id, &payload)
            .map(|row| mandatory_template_to_dto(row, &base))
            .map_err(storage_error)
    }

    pub fn delete_mandatory_template(&self, template_id: i64) -> Result<bool, LedgeraEngineError> {
        mandatory_template_delete(&self.db_path, template_id).map_err(storage_error)
    }

    pub fn delete_all_mandatory_templates(&self) -> Result<i64, LedgeraEngineError> {
        mandatory_template_delete_all(&self.db_path).map_err(storage_error)
    }

    pub fn add_mandatory_to_records(
        &self,
        request: AddMandatoryToRecordsRequest,
    ) -> Result<RecordDto, LedgeraEngineError> {
        let payload = MandatoryAddToRecordsPayload {
            template_id: request.template_id,
            date: request.date,
            wallet_id: request.wallet_id,
        };
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        mandatory_add_to_records(&self.db_path, &payload)
            .map(|row| record_to_dto(row, &base))
            .map_err(storage_error)
    }

    /// Planned auto-payments up to `today` that are neither booked nor skipped.
    pub fn pending_mandatory_payments(
        &self,
        today: String,
    ) -> Result<MandatoryPendingListDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        let list = mandatory_pending_payments(&self.db_path, &today).map_err(storage_error)?;
        Ok(MandatoryPendingListDto {
            payments: list
                .payments
                .into_iter()
                .map(|row| mandatory_pending_to_dto(row, &base))
                .collect(),
            reminded_on: list.reminded_on,
        })
    }

    /// What booking the payments would do: nothing is written.
    pub fn preview_mandatory_payments(
        &self,
        payments: Vec<ConfirmMandatoryPaymentRequest>,
    ) -> Result<Vec<MandatoryConfirmRowDto>, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        let rows = mandatory_confirm_preview(&self.db_path, &confirm_payloads(payments))
            .map_err(storage_error)?;
        Ok(rows
            .into_iter()
            .map(|row| mandatory_confirm_row_to_dto(row, &base))
            .collect())
    }

    /// Books the payments that can be booked; the others keep waiting.
    pub fn confirm_mandatory_payments(
        &self,
        payments: Vec<ConfirmMandatoryPaymentRequest>,
    ) -> Result<MandatoryConfirmResultDto, LedgeraEngineError> {
        let base = base_currency_code(&self.db_path).map_err(storage_error)?;
        let result = mandatory_confirm_payments(&self.db_path, &confirm_payloads(payments))
            .map_err(storage_error)?;
        Ok(MandatoryConfirmResultDto {
            payments: result
                .payments
                .into_iter()
                .map(|row| mandatory_confirm_row_to_dto(row, &base))
                .collect(),
            created_records: result
                .created_records
                .into_iter()
                .map(|row| record_to_dto(row, &base))
                .collect(),
        })
    }

    /// Never offers these dates again, on any device. Returns how many were skipped.
    pub fn skip_mandatory_payments(
        &self,
        payments: Vec<SkipMandatoryPaymentRequest>,
    ) -> Result<i64, LedgeraEngineError> {
        let items: Vec<MandatorySkipPayload> = payments
            .into_iter()
            .map(|item| MandatorySkipPayload {
                template_id: item.template_id,
                planned_date: item.planned_date,
            })
            .collect();
        mandatory_skip_payments(&self.db_path, &items).map_err(storage_error)
    }

    /// Remembers that the list was shown on `date`: it opens by itself once a day.
    pub fn mark_mandatory_reminded(&self, date: String) -> Result<(), LedgeraEngineError> {
        mandatory_mark_reminded(&self.db_path, &date).map_err(storage_error)
    }

    pub fn preview_import_mandatory_csv(
        &self,
        path: String,
    ) -> Result<MandatoryImportResultDto, LedgeraEngineError> {
        preview_import_mandatory_csv(&self.db_path, &path)
            .map(mandatory_import_to_dto)
            .map_err(storage_error)
    }

    pub fn import_mandatory_csv(
        &self,
        path: String,
    ) -> Result<MandatoryImportResultDto, LedgeraEngineError> {
        import_mandatory_csv(&self.db_path, &path)
            .map(mandatory_import_to_dto)
            .map_err(storage_error)
    }

    pub fn export_mandatory_csv(
        &self,
        path: String,
    ) -> Result<MandatoryExportResultDto, LedgeraEngineError> {
        export_mandatory_csv(&self.db_path, &path)
            .map(mandatory_export_to_dto)
            .map_err(storage_error)
    }

    pub fn preview_import_mandatory_xlsx(
        &self,
        path: String,
    ) -> Result<MandatoryImportResultDto, LedgeraEngineError> {
        preview_import_mandatory_xlsx(&self.db_path, &path)
            .map(mandatory_import_to_dto)
            .map_err(storage_error)
    }

    pub fn import_mandatory_xlsx(
        &self,
        path: String,
    ) -> Result<MandatoryImportResultDto, LedgeraEngineError> {
        import_mandatory_xlsx(&self.db_path, &path)
            .map(mandatory_import_to_dto)
            .map_err(storage_error)
    }

    pub fn export_mandatory_xlsx(
        &self,
        path: String,
    ) -> Result<MandatoryExportResultDto, LedgeraEngineError> {
        export_mandatory_xlsx(&self.db_path, &path)
            .map(mandatory_export_to_dto)
            .map_err(storage_error)
    }

    pub fn audit_run(&self) -> Result<Vec<AuditFindingDto>, LedgeraEngineError> {
        audit_run_for_date(&self.db_path, &current_local_date_text())
            .map(|findings| findings.into_iter().map(audit_finding_to_dto).collect())
            .map_err(storage_error)
    }

    pub fn wallet_current_balances(&self) -> Result<Vec<WalletBalanceDto>, LedgeraEngineError> {
        wallet_current_balance_rows(&self.db_path)
            .and_then(|rows| current_balances_to_dto(&self.db_path, rows))
            .map_err(storage_error)
    }

    pub fn wallet_balance(
        &self,
        wallet_id: i64,
    ) -> Result<Option<WalletBalanceDto>, LedgeraEngineError> {
        let styles = wallet_list_rows(&self.db_path)
            .map_err(storage_error)?
            .into_iter()
            .map(|wallet| (wallet.id, (wallet.color, wallet.icon)))
            .collect::<std::collections::HashMap<_, _>>();
        wallet_balance_row(&self.db_path, wallet_id)
            .map(|row| row.map(|value| wallet_balance_to_dto(value, &styles)))
            .map_err(storage_error)
    }

    pub fn wallet_balance_series(
        &self,
        days: i64,
    ) -> Result<Vec<WalletBalanceSeriesDto>, LedgeraEngineError> {
        if !(1..=366).contains(&days) {
            return Err(validation_error(
                "Wallet balance series length must be 1..=366 days",
            ));
        }
        wallet_current_balance_series(&self.db_path, current_local_date(), days as u32)
            .map(|rows| rows.into_iter().map(wallet_balance_series_to_dto).collect())
            .map_err(storage_error)
    }
}

/// What the last refresh heard from one provider: its status and its own part of the diagnostic.
fn answer_of_provider(run: Option<&CurrencyRefreshStatusRow>, name: &str) -> (String, String) {
    let never = || ("never".to_owned(), String::new());
    let Some(run) = run else { return never() };
    if run.selected_provider == name {
        return (run.status.clone(), String::new());
    }
    // Those behind the one that answered were not asked.
    let asked = run
        .fallback_chain
        .split(',')
        .take_while(|provider| *provider != run.selected_provider)
        .any(|provider| provider == name);
    if !asked {
        return never();
    }
    let own = format!("{name}: ");
    let diagnostic = run
        .diagnostic
        .split("; ")
        .find_map(|part| part.strip_prefix(&own))
        .unwrap_or_default();
    ("error".to_owned(), diagnostic.to_owned())
}

fn provider_definition_payload(
    request: CurrencyProviderDefinitionRequest,
) -> CurrencyProviderDefinitionPayload {
    CurrencyProviderDefinitionPayload {
        provider_id: request.provider_id,
        display_name: request.display_name,
        endpoint: request.endpoint,
        http_method: request.http_method,
        response_format: request.response_format,
        currency_path: request.currency_path,
        rate_path: request.rate_path,
        effective_date_path: request.effective_date_path,
        aliases_json: request.aliases_json,
        response_base_currency: request.response_base_currency,
        rate_semantics: request.rate_semantics,
        auth_mode: request.auth_mode,
        credential_ref: request.credential_ref,
        request_body: request.request_body,
        timeout_seconds: request.timeout_seconds,
        retry_count: request.retry_count,
        redirect_limit: request.redirect_limit,
    }
}

fn validate_create_request(request: &CreateRecordRequest) -> Result<(), LedgeraEngineError> {
    let record_type = request.record_type.trim().to_lowercase();
    if record_type != "income" && record_type != "expense" {
        return Err(validation_error(
            "Only income and expense records are supported in alpha.4 Operations",
        ));
    }
    if request.date.trim().is_empty() {
        return Err(validation_error("Record date is required"));
    }
    validate_ymd_date(request.date.trim())?;
    if request.wallet_id <= 0 {
        return Err(validation_error("wallet_id must be positive"));
    }
    validate_currency_code(&request.currency)?;
    if request.category.trim().is_empty() {
        return Err(validation_error("Category is required"));
    }
    Ok(())
}

fn validate_update_request(request: &UpdateRecordRequest) -> Result<(), LedgeraEngineError> {
    let record_type = request.record_type.trim().to_lowercase();
    if record_type != "income" && record_type != "expense" {
        return Err(validation_error(
            "Only income and expense records are supported in beta.1 Operations",
        ));
    }
    if request.date.trim().is_empty() {
        return Err(validation_error("Record date is required"));
    }
    validate_ymd_date(request.date.trim())?;
    if request.wallet_id <= 0 {
        return Err(validation_error("wallet_id must be positive"));
    }
    validate_currency_code(&request.currency)?;
    if request.category.trim().is_empty() {
        return Err(validation_error("Category is required"));
    }
    Ok(())
}

fn validate_ymd_date(value: &str) -> Result<(), LedgeraEngineError> {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(validation_error("Date must use YYYY-MM-DD format"));
    }
    let year = parse_date_part(value, 0, 4, "year")?;
    let month = parse_date_part(value, 5, 7, "month")?;
    let day = parse_date_part(value, 8, 10, "day")?;
    if !(1..=12).contains(&month) {
        return Err(validation_error("Date month must be between 01 and 12"));
    }
    let max_day = days_in_month(year, month);
    if day < 1 || day > max_day {
        return Err(validation_error(&format!(
            "Date day must be between 01 and {max_day:02}"
        )));
    }
    if (year, month, day) < (1970, 1, 1) {
        return Err(validation_error("Date cannot be earlier than 1970-01-01"));
    }
    if (year, month, day) > current_local_date() {
        return Err(validation_error("Date cannot be in the future"));
    }
    Ok(())
}

fn parse_date_part(
    value: &str,
    start: usize,
    end: usize,
    name: &str,
) -> Result<i32, LedgeraEngineError> {
    let part = &value[start..end];
    if !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(validation_error(&format!(
            "Date {name} must contain digits only"
        )));
    }
    part.parse::<i32>()
        .map_err(|_| validation_error(&format!("Date {name} is invalid")))
}

fn days_in_month(year: i32, month: i32) -> i32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn validate_currency_code(value: &str) -> Result<(), LedgeraEngineError> {
    let currency = value.trim();
    if currency.len() != 3 || !currency.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return Err(validation_error("Currency code must contain 3 letters"));
    }
    Ok(())
}

fn storage_error(message: String) -> LedgeraEngineError {
    LedgeraEngineError::Storage { message }
}

fn validation_error(message: &str) -> LedgeraEngineError {
    LedgeraEngineError::Validation {
        message: message.to_owned(),
    }
}

#[cfg(test)]
mod tests;
