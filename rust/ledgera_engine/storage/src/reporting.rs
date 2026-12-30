#![cfg_attr(feature = "typst-pdf", allow(dead_code))]

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use ledgera_engine_core::minor_to_money_value;

use crate::refusal::{unbuilt_report, unsaved_file};
use crate::current_rates::{CurrentRates, CurrentTotal, MissingRates};
use crate::money::to_minor;

/// A report amount in minor units as the `f64` that export writers take.
fn money_value(minor: i64) -> f64 {
    minor_to_money_value(minor)
}
use printpdf::{
    Color, Mm, Op, PaintMode, ParsedFont, PdfDocument, PdfFontHandle, PdfPage, PdfSaveOptions,
    Point, Pt, Rect, Rgb, TextItem,
};
use rusqlite::Connection;
use rust_xlsxwriter::{Format, FormatAlign, FormatBorder, FormatPattern, Workbook, Worksheet};
use serde::Serialize;

fn report_label(language: &str, source: &str) -> String {
    let (ru, kk) = match source {
        "Transaction statement" => ("Выписка по операциям", "Операциялар көшірмесі"),
        "Income" => ("Доход", "Кіріс"),
        "Expense" => ("Расход", "Шығыс"),
        "Mandatory Expense" => ("Обязательный расход", "Міндетті шығыс"),
        "Opening balance" => ("Входящий остаток", "Бастапқы қалдық"),
        "Initial balance" => ("Начальный остаток", "Бастапқы қалдық"),
        "Current amounts using export-time rates" => ("Суммы по курсам на момент экспорта", "Экспорт кезіндегі бағамдар бойынша сомалар"),
        "Fixed amounts using operation-time rates" => ("Суммы по курсам на момент операции", "Операция кезіндегі бағамдар бойынша сомалар"),
        "Date" => ("Дата", "Күні"),
        "Type" => ("Тип", "Түрі"),
        "Category" => ("Категория", "Санат"),
        "Amount" => ("Сумма", "Сома"),
        "Tags" => ("Метки", "Тегтер"),
        "Tag" => ("Метка", "Тег"),
        "Net worth" => ("Капитал", "Таза капитал"),
        "Categories" => ("Категории", "Санаттар"),
        "From" => ("Откуда", "Қайдан"),
        "To" => ("Куда", "Қайда"),
        "Amounts" => ("Суммы", "Сомалар"),
        "Rate" => ("Курс", "Бағам"),
        "Progress %" => ("Прогресс %", "Орындалуы %"),
        "Progress" => ("Прогресс", "Орындалуы"),
        "Sum" => ("Сумма", "Сома"),
        "No operations in the selected period" => ("За выбранный период операций нет", "Таңдалған кезеңде операциялар жоқ"),
        "Monthly" => ("По месяцам", "Айлар бойынша"),
        "No monthly data in the selected period" => ("За выбранный период данных по месяцам нет", "Таңдалған кезеңде айлық деректер жоқ"),
        "Capital dynamics" => ("Динамика капитала", "Капитал динамикасы"),
        "Monthly closing capital" => ("Капитал на конец месяца", "Ай соңындағы капитал"),
        "all income" => ("весь доход", "барлық кіріс"),
        "all expenses" => ("все расходы", "барлық шығыс"),
        "By month" => ("По месяцам", "Ай бойынша"),
        "Net" => ("Сальдо", "Таза сома"),
        "Kind" => ("Вид", "Түрі"),
        "Tags / note" => ("Метки / примечание", "Тегтер / ескертпе"),
        "ID" => ("ID", "ID"),
        "Sent" => ("Отправлено", "Жіберілді"),
        "Received" => ("Получено", "Қабылданды"),
        "Generated in Ledgera" => ("Сформировано в Ledgera", "Ledgera жүйесінде жасалды"),
        "paid" => ("погашено", "өтелді"),
        "Subtotal" => ("Промежуточный итог", "Аралық қорытынды"),
        "Final balance" => ("Итоговый остаток", "Соңғы қалдық"),
        "Total" => ("Итого", "Барлығы"),
        "Transfers" => ("Переводы", "Аударымдар"),
        "Transfer ID" => ("ID перевода", "Аударым ID"),
        "From wallet" => ("Из кошелька", "Әмияннан"),
        "Source amount" => ("Сумма списания", "Шығыс сомасы"),
        "To wallet" => ("В кошелёк", "Әмиянға"),
        "Target amount" => ("Сумма зачисления", "Кіріс сомасы"),
        "Historical rate" => ("Исторический курс", "Тарихи бағам"),
        "Commission" => ("Комиссия", "Комиссия"),
        "Base source" => ("Списание в базовой валюте", "Базалық валютадағы шығыс"),
        "Base target" => ("Зачисление в базовой валюте", "Базалық валютадағы кіріс"),
        "Status" => ("Статус", "Күйі"),
        "Note" => ("Примечание", "Ескертпе"),
        "OK" => ("ОК", "Жарайды"),
        "Operations" => ("Операции", "Операциялар"),
        "Month" => ("Месяц", "Ай"),
        "Expenses" => ("Расходы", "Шығыстар"),
        "Report" => ("Отчёт", "Есеп"),
        "Yearly Report" => ("Годовой отчёт", "Жылдық есеп"),
        "By Category" => ("По категориям", "Санат бойынша"),
        "By Tag" => ("По меткам", "Тег бойынша"),
        "Debts" => ("Долги", "Берешектер"),
        "Contact" => ("Контакт", "Байланыс"),
        "Created" => ("Создан", "Жасалды"),
        "Currency" => ("Валюта", "Валюта"),
        "Remaining" => ("Остаток", "Қалдығы"),
        "Settled" => ("Погашено", "Өтелді"),
        "All dates" => ("Все даты", "Барлық күн"),
        "Current" => ("Текущий", "Ағымдағы"),
        "Fixed" => ("Фиксированный", "Бекітілген"),
        "Transfer" => ("Перевод", "Аударым"),
        "Debt" => ("Долг", "Берешек"),
        "Loan" => ("Заём", "Қарыз"),
        "Open" => ("Открыт", "Ашық"),
        "Closed" => ("Закрыт", "Жабық"),
        "Opening" => ("Начало", "Басы"),
        "Generated" => ("Сформировано", "Жасалды"),
        "Page" => ("Стр.", "Бет"),
        "Operations:" => ("Операций:", "Операциялар:"),
        "Rates: operation date" => ("Курс: на дату операции", "Бағам: операция күні"),
        "Incomplete, no rate" => ("Отчёт неполный, нет курса", "Есеп толық емес, бағам жоқ"),
        "These amounts are not in the totals." => ("Эти суммы не входят в итоги.", "Бұл сомалар қорытындыға кірмейді."),
        "incomplete" => ("неполно", "толық емес"),
        "Rates: export date" => ("Курс: на дату экспорта", "Бағам: экспорт күні"),
        _ => return source.to_owned(),
    };
    match language.split('-').next().unwrap_or(language).to_ascii_lowercase().as_str() {
        "ru" => ru.to_owned(),
        "kk" => kk.to_owned(),
        _ => source.to_owned(),
    }
}

/// A category as a report file shows it. The names the engine itself gives to operations are
/// translated with the words the app uses for them; the person's own names stay as they are.
fn category_name(language: &str, category: &str) -> String {
    let (ru, kk) = match category {
        "Debt" => ("Долг", "Қарыз"),
        "Debt payment" => ("Платёж по долгу", "Қарыз бойынша төлем"),
        "Loan" => ("Заём", "Несие"),
        "Loan payment" => ("Платёж по займу", "Заём бойынша төлем"),
        "Commission" => ("Комиссия", "Комиссия"),
        _ => return category.to_owned(),
    };
    match language.split('-').next().unwrap_or(language).to_ascii_lowercase().as_str() {
        "ru" => ru.to_owned(),
        "kk" => kk.to_owned(),
        _ => category.to_owned(),
    }
}

fn localized_report_title(title: &str, language: &str) -> String {
    let source = "Transaction statement";
    if let Some(period) = title.strip_prefix(&format!("{source} (")) {
        format!("{} ({period}", report_label(language, source))
    } else {
        report_label(language, title)
    }
}

/// Localized statement title for the CSV/XLSX exports, with the period dates in the region's
/// format (as in the PDF and the UI) instead of ISO `YYYY-MM-DD`.
fn regional_report_title(title: &str, language: &str, region: &str) -> String {
    let localized = localized_report_title(title, language);
    let source = "Transaction statement";
    let Some(period) = title
        .strip_prefix(&format!("{source} ("))
        .and_then(|rest| rest.strip_suffix(')'))
    else {
        return localized;
    };
    let Some((start, end)) = period.split_once(" - ") else {
        return localized;
    };
    format!(
        "{} ({} - {})",
        report_label(language, source),
        pdf_date(start, region),
        pdf_date(end, region)
    )
}

#[cfg(feature = "typst-pdf")]
#[path = "typst_renderer.rs"]
mod typst_renderer;

use crate::{
    base_currency_code, current_local_date, current_local_timestamp_text, record_list_rows,
    round_money, sqlite_err,
    table_columns_for_connection, with_cached_read_connection, RecordRow, StorageResult,
};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReportFilters {
    pub wallet_id: Option<i64>,
    pub period_start: Option<String>,
    pub period_end: Option<String>,
    pub category: String,
    pub tag: String,
    pub tag_mode: String,
    pub totals_mode: String,
    pub group_by_category: bool,
    pub language: String,
    pub region: String,
}

// Every money field of the report structs below is in minor units (cents): fixed amounts in
// the base currency at the operation rate, current amounts in the base currency at today's
// rate, transfer source/target/commission amounts in their own currency, debt amounts in
// the debt's currency.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportSummary {
    pub net_worth_fixed: i64,
    pub net_worth_current: i64,
    pub initial_balance: i64,
    pub records_total_fixed: i64,
    pub records_total_current: i64,
    pub final_balance_fixed: i64,
    pub final_balance_current: i64,
    pub fx_difference: i64,
    pub records_count: i64,
    pub transfers_count: i64,
    pub transfer_net_fixed: i64,
    pub transfer_net_current: i64,
    pub balance_label: String,
    pub active_tag: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReportOperationRow {
    pub date: String,
    pub type_label: String,
    pub kind: String,
    pub category: String,
    pub tags_text: String,
    pub amount_base: i64,
    /// 0 without a rate; [`Self::incomplete`] says so.
    pub amount_current: i64,
    pub note: String,
    pub incomplete: bool,
}

impl ReportOperationRow {
    fn shown(&self, use_current: bool) -> Option<i64> {
        shown_amount(use_current, self.amount_base, self.amount_current, self.incomplete)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReportMonthlyRow {
    pub month: String,
    pub income: i64,
    pub expenses: i64,
    pub income_current: i64,
    pub expenses_current: i64,
    pub income_incomplete: bool,
    pub expenses_incomplete: bool,
}

impl ReportMonthlyRow {
    fn shown_income(&self, use_current: bool) -> Option<i64> {
        shown_amount(use_current, self.income, self.income_current, self.income_incomplete)
    }

    fn shown_expenses(&self, use_current: bool) -> Option<i64> {
        shown_amount(use_current, self.expenses, self.expenses_current, self.expenses_incomplete)
    }

    /// `name` with the mark of a month that counts only a part of its amounts.
    fn named(&self, language: &str, name: &str, use_current: bool) -> String {
        let partial = use_current && (self.income_incomplete || self.expenses_incomplete);
        let shown = self.shown_income(use_current).filter(|_| self.income_incomplete);
        let shown = shown.or(self.shown_expenses(use_current).filter(|_| self.expenses_incomplete));
        row_name(language, name, shown, partial)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReportCategoryRow {
    pub category: String,
    pub operations_count: i64,
    pub total_base: i64,
    pub total_current: i64,
    /// An amount without a rate is missing from `total_current`.
    pub incomplete: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReportTagRow {
    pub tag: String,
    pub operations_count: i64,
    pub total_base: i64,
    pub total_current: i64,
    /// An amount without a rate is missing from `total_current`.
    pub incomplete: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReportDebtRow {
    pub contact_name: String,
    pub kind: String,
    pub status: String,
    pub created_at: String,
    pub closed_at: Option<String>,
    pub currency: String,
    pub total_amount: i64,
    pub remaining_amount: i64,
    pub settled_amount: i64,
    pub progress_percent: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReportResult {
    pub title: String,
    pub base_currency: String,
    pub display_currency: String,
    pub filters: ReportFilters,
    pub summary: ReportSummary,
    pub operations: Vec<ReportOperationRow>,
    pub transfers: Vec<ReportTransferRow>,
    pub monthly: Vec<ReportMonthlyRow>,
    pub categories: Vec<ReportCategoryRow>,
    pub tags: Vec<ReportTagRow>,
    pub debts: Vec<ReportDebtRow>,
    /// Currencies of this report's amounts that have no rate on this device. The amounts at
    /// today's rate leave them out; so does the opening balance, in both modes.
    pub missing_rates: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReportExportResult {
    pub exported_rows: i64,
    pub path: String,
}

/// Colors of the PDF statement, taken from the light half of the app's active color theme.
///
/// Every field is a `#RRGGBB` hex string. Paper is always white, so callers pass the light palette
/// even when the app shows a dark one. Invalid values fall back to [`ReportPdfTheme::default`]
/// field by field, see [`ReportPdfTheme::sanitized`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReportPdfTheme {
    pub primary: String,
    pub on_primary: String,
    pub primary_container: String,
    pub on_primary_container: String,
    /// Fill of cards and alternate table rows.
    pub surface: String,
    pub surface_variant: String,
    pub on_surface: String,
    pub on_surface_variant: String,
    pub outline: String,
    pub outline_variant: String,
    pub income: String,
    pub expense: String,
}

impl Default for ReportPdfTheme {
    /// The light palette of the default "Ledgera" theme.
    fn default() -> Self {
        Self {
            primary: "#285C52".to_owned(),
            on_primary: "#FFFFFF".to_owned(),
            primary_container: "#D3ECE5".to_owned(),
            on_primary_container: "#002019".to_owned(),
            surface: "#FBF7F0".to_owned(),
            surface_variant: "#E9E3D8".to_owned(),
            on_surface: "#1D1B19".to_owned(),
            on_surface_variant: "#4B4841".to_owned(),
            outline: "#7B776F".to_owned(),
            outline_variant: "#D5CFC4".to_owned(),
            income: "#2E7D4F".to_owned(),
            expense: "#B3261E".to_owned(),
        }
    }
}

impl ReportPdfTheme {
    /// Normalizes every color to `#RRGGBB`, replacing malformed ones with the default color.
    pub fn sanitized(&self) -> Self {
        let fallback = Self::default();
        let pick = |value: &str, default: &str| -> String {
            let hex = value.trim().trim_start_matches('#');
            if hex.len() == 6 && hex.chars().all(|character| character.is_ascii_hexdigit()) {
                format!("#{}", hex.to_ascii_uppercase())
            } else {
                default.to_owned()
            }
        };
        Self {
            primary: pick(&self.primary, &fallback.primary),
            on_primary: pick(&self.on_primary, &fallback.on_primary),
            primary_container: pick(&self.primary_container, &fallback.primary_container),
            on_primary_container: pick(&self.on_primary_container, &fallback.on_primary_container),
            surface: pick(&self.surface, &fallback.surface),
            surface_variant: pick(&self.surface_variant, &fallback.surface_variant),
            on_surface: pick(&self.on_surface, &fallback.on_surface),
            on_surface_variant: pick(&self.on_surface_variant, &fallback.on_surface_variant),
            outline: pick(&self.outline, &fallback.outline),
            outline_variant: pick(&self.outline_variant, &fallback.outline_variant),
            income: pick(&self.income, &fallback.income),
            expense: pick(&self.expense, &fallback.expense),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PdfPresentationData {
    /// What the report leaves out; empty when it is whole.
    pub missing_note: String,
    pub labels: HashMap<String, String>,
    pub title: String,
    /// Report title without the ISO period suffix; the period is shown once, in `period`.
    pub heading: String,
    pub period: String,
    pub period_start: Option<String>,
    pub period_end: Option<String>,
    pub generated_at: String,
    pub base_currency: String,
    pub mode: String,
    /// Plain-language rate mode for the header chip, e.g. "Rates: operation date".
    pub rates_label: String,
    pub grouped: bool,
    pub theme: ReportPdfTheme,
    pub kpis: PdfPresentationKpis,
    pub capital_dynamics: Vec<PdfPresentationCapitalPoint>,
    pub capital_axis_ticks: Vec<PdfPresentationAxisTick>,
    pub operations: Vec<PdfPresentationOperation>,
    pub transfers: Vec<PdfPresentationTransfer>,
    pub monthly: Vec<PdfPresentationMonthly>,
    pub categories: Vec<PdfPresentationCategory>,
    pub tags: Vec<PdfPresentationTag>,
    pub debts: Vec<PdfPresentationDebt>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PdfPresentationCapitalPoint {
    pub month: String,
    pub value: f64,
    pub x: f64,
    pub position: f64,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PdfPresentationAxisTick {
    pub label: String,
    pub position: f64,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PdfPresentationKpis {
    pub opening_balance: String,
    pub income: String,
    pub expenses: String,
    pub final_balance: String,
    pub balance_delta: String,
    pub balance_delta_positive: bool,
    pub income_count: usize,
    pub expense_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PdfPresentationOperation {
    pub date: String,
    pub type_label: String,
    pub kind: String,
    pub category: String,
    pub tags: Vec<PdfPresentationTagChip>,
    pub note: String,
    pub amount: String,
    pub amount_current: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PdfPresentationTagChip {
    pub label: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PdfPresentationTransfer {
    pub transfer_id: i64,
    pub date: String,
    pub from_wallet: String,
    pub to_wallet: String,
    pub source_amount: String,
    pub target_amount: String,
    pub source_base_amount: String,
    pub target_base_amount: String,
    pub historical_rate: String,
    pub commission: String,
    pub status: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PdfPresentationMonthly {
    pub month: String,
    pub income: String,
    pub expenses: String,
    pub net: String,
    pub net_positive: bool,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PdfPresentationCategory {
    pub category: String,
    pub operations_count: i64,
    pub amount: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PdfPresentationTag {
    pub tag: String,
    pub operations_count: i64,
    pub amount: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PdfPresentationDebt {
    pub contact: String,
    pub kind: String,
    pub status: String,
    pub currency: String,
    pub total: String,
    pub remaining: String,
    pub settled: String,
    pub progress_percent: f64,
    pub progress_label: String,
}

fn normalized_optional(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

fn date_today_text() -> String {
    let (year, month, day) = current_local_date();
    format!("{year:04}-{month:02}-{day:02}")
}

fn signed_amount(record: &RecordRow) -> i64 {
    let amount = record.amount_base;
    if record.record_type == "income" {
        amount
    } else {
        -amount
    }
}

#[cfg(feature = "typst-pdf")]
fn load_report_tag_colors(db_path: &str) -> StorageResult<HashMap<String, String>> {
    Ok(crate::tag_color_rows(db_path)?
        .into_iter()
        .filter(|row| !row.color.trim().is_empty())
        .map(|row| (row.name.to_lowercase(), row.color))
        .collect())
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReportTransferRow {
    pub transfer_id: i64,
    pub date: String,
    pub from_wallet_id: i64,
    pub from_wallet_name: String,
    pub to_wallet_id: i64,
    pub to_wallet_name: String,
    pub source_amount: i64,
    pub source_currency: String,
    pub target_amount: i64,
    pub target_currency: String,
    pub historical_rate: String,
    pub source_amount_base: i64,
    pub target_amount_base: i64,
    pub source_amount_current: i64,
    pub target_amount_current: i64,
    pub commission_amount: i64,
    pub commission_currency: String,
    pub commission_amount_base: i64,
    pub commission_amount_current: i64,
    pub tags_text: String,
    pub note: String,
    pub integrity_status: String,
    pub integrity_message: String,
    pub source_incomplete: bool,
    pub target_incomplete: bool,
}

#[derive(Debug, Clone)]
struct TransferReportSource {
    id: i64,
    from_wallet_id: i64,
    to_wallet_id: i64,
    date: String,
    amount_original: i64,
    currency: String,
    amount_base: i64,
    source_amount: Option<i64>,
    source_currency: Option<String>,
    target_amount: Option<i64>,
    target_currency: Option<String>,
    conversion_rate: Option<String>,
    note: String,
}

fn transfer_report_sources(db_path: &str) -> StorageResult<Vec<TransferReportSource>> {
    with_cached_read_connection(db_path, |conn| {
        let columns = table_columns_for_connection(conn, "transfers")?;
        let optional_column = |name: &str| {
            if columns.iter().any(|column| column == name) {
                name.to_owned()
            } else {
                "NULL".to_owned()
            }
        };
        let mut stmt = conn
            .prepare(&format!(
                "SELECT id, from_wallet_id, to_wallet_id, date,
                        amount_original, currency, amount_base,
                        {source_amount} AS source_amount_original,
                        {source_currency} AS source_currency,
                        {target_amount} AS target_amount_original,
                        {target_currency} AS target_currency,
                        {conversion_rate} AS conversion_rate_text,
                        note
                 FROM transfers ORDER BY id",
                source_amount = optional_column("source_amount_original"),
                source_currency = optional_column("source_currency"),
                target_amount = optional_column("target_amount_original"),
                target_currency = optional_column("target_currency"),
                conversion_rate = optional_column("conversion_rate_text"),
            ))
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(TransferReportSource {
                    id: row.get(0)?,
                    from_wallet_id: row.get(1)?,
                    to_wallet_id: row.get(2)?,
                    date: row.get(3)?,
                    amount_original: to_minor(row.get(4)?),
                    currency: row.get(5)?,
                    amount_base: to_minor(row.get(6)?),
                    source_amount: row.get::<_, Option<f64>>(7)?.map(to_minor),
                    source_currency: row.get(8)?,
                    target_amount: row.get::<_, Option<f64>>(9)?.map(to_minor),
                    target_currency: row.get(10)?,
                    conversion_rate: row.get(11)?,
                    note: row.get(12)?,
                })
            })
            .map_err(sqlite_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
    })
}

fn report_transfer_tags(records: &[&RecordRow]) -> Vec<String> {
    let mut tags = BTreeMap::<String, String>::new();
    for record in records {
        for tag in &record.tags {
            let normalized = tag.trim().to_lowercase();
            if !normalized.is_empty() {
                tags.entry(normalized)
                    .or_insert_with(|| tag.trim().to_owned());
            }
        }
    }
    tags.into_values().collect()
}

fn build_report_transfers(
    db_path: &str,
    filters: &ReportFilters,
    all_records: &[RecordRow],
    rates: &CurrentRates,
    missing: &mut MissingRates,
    fx_sum: &mut CurrentTotal,
) -> StorageResult<(Vec<ReportTransferRow>, i64, CurrentTotal, i64)> {
    let wallets = crate::wallet_list_rows(db_path)?
        .into_iter()
        .map(|wallet| (wallet.id, wallet.name))
        .collect::<HashMap<_, _>>();
    let mut linked_by_transfer: HashMap<i64, Vec<&RecordRow>> = HashMap::new();
    let mut commissions_by_transfer: HashMap<i64, Vec<&RecordRow>> = HashMap::new();
    for record in all_records {
        if let Some(transfer_id) = record.transfer_id {
            linked_by_transfer
                .entry(transfer_id)
                .or_default()
                .push(record);
        } else if record.category.eq_ignore_ascii_case("commission")
            && let Some(id) = record
                .note
                .strip_prefix("[transfer:")
                .and_then(|value| value.strip_suffix(']'))
                .and_then(|value| value.parse::<i64>().ok())
            {
                commissions_by_transfer.entry(id).or_default().push(record);
            }
    }

    let start = filters.period_start.as_deref();
    let end = filters.period_end.as_deref();
    let use_current = filters.totals_mode.eq_ignore_ascii_case("current");
    let mut rows = Vec::new();
    let mut period_net_fixed = 0_i64;
    let mut period_net_current = CurrentTotal::default();
    let mut opening_net_fixed = 0_i64;

    for transfer in transfer_report_sources(db_path)? {
        let linked = linked_by_transfer
            .get(&transfer.id)
            .cloned()
            .unwrap_or_default();
        let tags = report_transfer_tags(&linked);
        if !filters.category.trim().is_empty()
            && !"Transfer".eq_ignore_ascii_case(filters.category.trim())
        {
            continue;
        }
        if !tag_matches(&tags, &filters.tag, &filters.tag_mode) {
            continue;
        }
        if start.is_some_and(|value| transfer.date.as_str() < value)
            || end.is_some_and(|value| transfer.date.as_str() > value)
        {
            if start.is_some_and(|value| transfer.date.as_str() < value) {
                if filters.wallet_id.is_none() {
                    continue;
                }
                let has_wallet = linked
                    .iter()
                    .any(|record| Some(record.wallet_id) == filters.wallet_id)
                    || transfer.from_wallet_id == filters.wallet_id.unwrap_or_default()
                    || transfer.to_wallet_id == filters.wallet_id.unwrap_or_default();
                if !has_wallet {
                    continue;
                }
                let source = linked.iter().find(|record| {
                    record.wallet_id == transfer.from_wallet_id && record.record_type == "expense"
                });
                let target = linked.iter().find(|record| {
                    record.wallet_id == transfer.to_wallet_id && record.record_type == "income"
                });
                if let (Some(source), Some(target)) = (source, target) {
                    opening_net_fixed += if filters.wallet_id == Some(transfer.from_wallet_id) {
                        -source.amount_base
                    } else if filters.wallet_id == Some(transfer.to_wallet_id) {
                        target.amount_base
                    } else {
                        0
                    };
                }
            }
            continue;
        }
        if filters.wallet_id.is_some_and(|wallet_id| {
            wallet_id != transfer.from_wallet_id && wallet_id != transfer.to_wallet_id
        }) {
            continue;
        }

        let source = linked.iter().find(|record| {
            record.wallet_id == transfer.from_wallet_id && record.record_type == "expense"
        });
        let target = linked.iter().find(|record| {
            record.wallet_id == transfer.to_wallet_id && record.record_type == "income"
        });
        let commissions = commissions_by_transfer
            .get(&transfer.id)
            .cloned()
            .unwrap_or_default();
        let commission = commissions.first().copied();
        let mut errors = Vec::new();
        if source.is_none() {
            errors.push("source leg is missing".to_owned());
        }
        if target.is_none() {
            errors.push("target leg is missing".to_owned());
        }
        if linked
            .iter()
            .filter(|record| record.record_type == "expense")
            .count()
            != 1
        {
            errors.push("expected exactly one source leg".to_owned());
        }
        if linked
            .iter()
            .filter(|record| record.record_type == "income")
            .count()
            != 1
        {
            errors.push("expected exactly one target leg".to_owned());
        }
        if commissions.len() > 1 {
            errors.push("multiple commission records found".to_owned());
        }

        let source_amount = source
            .map(|record| record.amount_original)
            .or(transfer.source_amount)
            .unwrap_or(transfer.amount_original);
        let target_amount = target
            .map(|record| record.amount_original)
            .or(transfer.target_amount)
            .unwrap_or(transfer.amount_original);
        let source_currency = source
            .map(|record| record.currency.clone())
            .or(transfer.source_currency.clone())
            .unwrap_or_else(|| transfer.currency.clone());
        let target_currency = target
            .map(|record| record.currency.clone())
            .or(transfer.target_currency.clone())
            .unwrap_or_else(|| source_currency.clone());
        let source_base = source
            .map(|record| record.amount_base)
            .unwrap_or(transfer.amount_base);
        let target_base = target
            .map(|record| record.amount_base)
            .unwrap_or(transfer.amount_base);
        if source.is_none() && transfer.source_amount.is_none() {
            errors.push("source amount is unavailable".to_owned());
        }
        if target.is_none() && transfer.target_amount.is_none() {
            errors.push("target amount is unavailable".to_owned());
        }
        let source_current = if use_current {
            rates.convert(source_amount, &source_currency)
        } else {
            CurrentTotal::base(source_base)
        };
        let target_current = if use_current {
            rates.convert(target_amount, &target_currency)
        } else {
            CurrentTotal::base(target_base)
        };
        let commission_amount = commission
            .map(|record| record.amount_original)
            .unwrap_or(0);
        let commission_currency = commission
            .map(|record| record.currency.clone())
            .unwrap_or_default();
        let commission_base = commission
            .map(|record| record.amount_base)
            .unwrap_or(0);
        let commission_current = if use_current && commission.is_some() {
            rates.convert(commission_amount, &commission_currency)
        } else {
            CurrentTotal::base(commission_base)
        };
        for amount in [&source_current, &target_current, &commission_current] {
            missing.note(amount);
        }
        let valid = errors.is_empty();
        let wallet_net_fixed = if valid {
            match filters.wallet_id {
                Some(wallet_id) if wallet_id == transfer.from_wallet_id => -source_base,
                Some(wallet_id) if wallet_id == transfer.to_wallet_id => target_base,
                _ => 0,
            }
        } else {
            0
        };
        let wallet_net_current = if valid {
            match filters.wallet_id {
                Some(wallet_id) if wallet_id == transfer.from_wallet_id => {
                    source_current.clone().negated()
                }
                Some(wallet_id) if wallet_id == transfer.to_wallet_id => target_current.clone(),
                _ => CurrentTotal::default(),
            }
        } else {
            CurrentTotal::default()
        };
        period_net_fixed += wallet_net_fixed;
        if !wallet_net_current.incomplete() {
            fx_sum.add(&wallet_net_current);
            fx_sum.add(&CurrentTotal::base(-wallet_net_fixed));
        }
        period_net_current.add(&wallet_net_current);
        rows.push(ReportTransferRow {
            transfer_id: transfer.id,
            date: transfer.date,
            from_wallet_id: transfer.from_wallet_id,
            from_wallet_name: wallets
                .get(&transfer.from_wallet_id)
                .cloned()
                .unwrap_or_else(|| format!("Wallet #{}", transfer.from_wallet_id)),
            to_wallet_id: transfer.to_wallet_id,
            to_wallet_name: wallets
                .get(&transfer.to_wallet_id)
                .cloned()
                .unwrap_or_else(|| format!("Wallet #{}", transfer.to_wallet_id)),
            source_amount,
            source_currency,
            target_amount,
            target_currency,
            historical_rate: transfer.conversion_rate.unwrap_or_else(|| "1".to_owned()),
            source_amount_base: source_base,
            target_amount_base: target_base,
            source_amount_current: source_current.minor(),
            target_amount_current: target_current.minor(),
            commission_amount,
            commission_currency,
            commission_amount_base: commission_base,
            commission_amount_current: commission_current.minor(),
            tags_text: tags.join(" "),
            note: transfer.note,
            integrity_status: if valid {
                "ok".to_owned()
            } else {
                "error".to_owned()
            },
            integrity_message: errors.join("; "),
            source_incomplete: source_current.incomplete(),
            target_incomplete: target_current.incomplete(),
        });
    }
    rows.sort_by(|left, right| {
        right
            .date
            .cmp(&left.date)
            .then_with(|| right.transfer_id.cmp(&left.transfer_id))
    });
    Ok((
        rows,
        period_net_fixed,
        period_net_current,
        opening_net_fixed,
    ))
}

fn tags_for_records(
    conn: &Connection,
    ids: &[i64],
) -> StorageResult<std::collections::HashMap<i64, Vec<String>>> {
    let mut result = std::collections::HashMap::new();
    for id in ids {
        let mut stmt = conn.prepare(
            "SELECT t.name FROM record_tags rt JOIN tags t ON t.id = rt.tag_id WHERE rt.record_id = ?1 ORDER BY t.name COLLATE NOCASE, t.name",
        ).map_err(sqlite_err)?;
        let rows = stmt
            .query_map([id], |row| row.get::<_, String>(0))
            .map_err(sqlite_err)?;
        let mut tags = Vec::new();
        for row in rows {
            tags.push(row.map_err(sqlite_err)?);
        }
        result.insert(*id, tags);
    }
    Ok(result)
}

fn tag_matches(tags: &[String], raw_filter: &str, mode: &str) -> bool {
    if raw_filter.trim().is_empty() {
        return true;
    }
    let wanted: Vec<String> = raw_filter
        .replace('|', ",")
        .split(',')
        .map(|v| v.trim().to_lowercase())
        .filter(|v| !v.is_empty())
        .collect();
    if wanted.is_empty() {
        return true;
    }
    let actual: Vec<String> = tags.iter().map(|v| v.trim().to_lowercase()).collect();
    if mode.eq_ignore_ascii_case("and") {
        wanted.iter().all(|v| actual.contains(v))
    } else {
        wanted.iter().any(|v| actual.contains(v))
    }
}

fn month_key(date: &str) -> Option<String> {
    if date.len() >= 7 && date.as_bytes().get(4) == Some(&b'-') {
        Some(date[..7].to_owned())
    } else {
        None
    }
}

fn debt_rows_for_period(
    conn: &Connection,
    start: &str,
    end: &str,
    wallet_id: Option<i64>,
) -> StorageResult<Vec<ReportDebtRow>> {
    let mut stmt = conn.prepare(
        "SELECT contact_name, kind, status, created_at, closed_at, currency, total_amount_minor, remaining_amount_minor FROM debts WHERE created_at <= ?2 AND (closed_at IS NULL OR closed_at >= ?1) AND (?3 IS NULL OR EXISTS (SELECT 1 FROM records WHERE records.related_debt_id = debts.id AND records.wallet_id = ?3)) ORDER BY created_at, id",
    ).map_err(sqlite_err)?;
    let rows = stmt
        .query_map((start, end, wallet_id), |row| {
            let total: i64 = row.get(6)?;
            let remaining: i64 = row.get(7)?;
            let settled = (total - remaining).max(0);
            Ok(ReportDebtRow {
                contact_name: row.get(0)?,
                kind: row.get(1)?,
                status: row.get(2)?,
                created_at: row.get(3)?,
                closed_at: row.get(4)?,
                currency: row.get(5)?,
                total_amount: total,
                remaining_amount: remaining,
                settled_amount: settled,
                progress_percent: if total > 0 {
                    round_money(settled as f64 / total as f64 * 100.0)
                } else {
                    0.0
                },
            })
        })
        .map_err(sqlite_err)?;
    let mut result = Vec::new();
    for row in rows {
        result.push(row.map_err(sqlite_err)?);
    }
    Ok(result)
}

pub fn report_generate(db_path: &str, filters: &ReportFilters) -> StorageResult<ReportResult> {
    let mut normalized = filters.clone();
    normalized.period_start = normalized_optional(&filters.period_start);
    normalized.period_end = normalized_optional(&filters.period_end);
    if normalized.period_end.is_some() && normalized.period_start.is_none() {
        return Err("Report end date requires a start date".to_owned());
    }
    if normalized.period_start.is_some() && normalized.period_end.is_none() {
        normalized.period_end = Some(date_today_text());
    }
    if let (Some(start), Some(end)) = (&normalized.period_start, &normalized.period_end) {
        crate::validate_ymd_date(start)?;
        crate::validate_ymd_date(end)?;
        if end < start {
            return Err("Report end date cannot be before start date".to_owned());
        }
        if end.as_str() > date_today_text().as_str() {
            return Err("Report dates cannot be in the future".to_owned());
        }
    }

    let base_currency = base_currency_code(db_path)?;
    let all_records = record_list_rows(db_path)?;
    let ids: Vec<i64> = all_records
        .iter()
        .filter(|r| r.transfer_id.is_none())
        .map(|r| r.id)
        .collect();
    let raw_tags = with_cached_read_connection(db_path, |conn| tags_for_records(conn, &ids))?;
    let start = normalized.period_start.as_deref();
    let end = normalized.period_end.as_deref();
    let mut period_records = Vec::new();
    let mut opening_balance = 0_i64;
    let rates = CurrentRates::load(db_path)?;
    let mut missing = MissingRates::default();
    // A category or tag report is a slice of the records, not a balance: like the Python
    // contract, it starts from zero.
    let sliced = !normalized.category.trim().is_empty() || !normalized.tag.trim().is_empty();
    let wallet_initial = if sliced {
        CurrentTotal::default()
    } else {
        with_cached_read_connection(db_path, |conn| {
            crate::wallets::initial_balance_base(conn, &rates, normalized.wallet_id)
        })?
    };
    missing.note(&wallet_initial);
    for record in all_records.iter().filter(|r| r.transfer_id.is_none()) {
        if normalized
            .wallet_id
            .is_some_and(|id| record.wallet_id != id)
        {
            continue;
        }
        if let Some(start_date) = start
            && record.date.as_str() < start_date {
                opening_balance += signed_amount(record);
                continue;
            }
        if let Some(start_date) = start
            && record.date.as_str() < start_date {
                continue;
            }
        if let Some(end_date) = end
            && record.date.as_str() > end_date {
                continue;
            }
        let tags = raw_tags.get(&record.id).cloned().unwrap_or_default();
        if !normalized.category.trim().is_empty()
            && !record
                .category
                .eq_ignore_ascii_case(normalized.category.trim())
        {
            continue;
        }
        if !tag_matches(&tags, &normalized.tag, &normalized.tag_mode) {
            continue;
        }
        period_records.push((record, tags));
    }
    period_records.sort_by(|left, right| {
        right
            .0
            .date
            .cmp(&left.0.date)
            .then_with(|| right.0.id.cmp(&left.0.id))
    });
    let mut fixed_total = 0_i64;
    let mut current_total = CurrentTotal::default();
    // An amount without a rate has no difference: it is not worth nothing today.
    let mut fx_sum = CurrentTotal::default();
    let mut operations = Vec::new();
    let mut category_totals: BTreeMap<String, (i64, i64, CurrentTotal)> = BTreeMap::new();
    let mut tag_totals: BTreeMap<String, (i64, i64, CurrentTotal)> = BTreeMap::new();
    let mut monthly: BTreeMap<String, (i64, i64, CurrentTotal, CurrentTotal)> = BTreeMap::new();
    for (record, tags) in &period_records {
        let fixed = signed_amount(record);
        let current = if normalized.totals_mode.eq_ignore_ascii_case("current") {
            let amount = rates.convert(record.amount_original, &record.currency);
            missing.note(&amount);
            if record.record_type == "income" {
                amount
            } else {
                amount.negated()
            }
        } else {
            CurrentTotal::base(fixed)
        };
        fixed_total += fixed;
        if !current.incomplete() {
            fx_sum.add(&current);
            fx_sum.add(&CurrentTotal::base(-fixed));
        }
        current_total.add(&current);
        let type_label = match record.record_type.as_str() {
            "income" => "Income",
            "mandatory_expense" => "Mandatory Expense",
            _ => "Expense",
        };
        let kind = match record.record_type.as_str() {
            "income" => "income",
            "mandatory_expense" => "mandatory",
            _ => "expense",
        };
        operations.push(ReportOperationRow {
            date: record.date.clone(),
            type_label: type_label.to_owned(),
            kind: kind.to_owned(),
            category: record.category.clone(),
            tags_text: tags.join(" "),
            amount_base: fixed,
            amount_current: current.minor(),
            note: record.note.clone(),
            incomplete: current.incomplete(),
        });
        let entry = category_totals.entry(record.category.clone()).or_default();
        entry.0 += 1;
        entry.1 += fixed;
        entry.2.add(&current);
        for tag in tags {
            let entry = tag_totals.entry(tag.clone()).or_default();
            entry.0 += 1;
            entry.1 += fixed;
            entry.2.add(&current);
        }
        if let Some(month) = month_key(&record.date) {
            let entry = monthly.entry(month).or_default();
            if record.record_type == "income" {
                entry.0 += record.amount_base;
                entry.2.add(&current);
            } else {
                entry.1 += record.amount_base;
                entry.3.add(&current.clone().negated());
            }
        }
    }
    let (transfers, transfer_net_fixed, transfer_net_current, transfer_opening_fixed) =
        build_report_transfers(db_path, &normalized, &all_records, &rates, &mut missing, &mut fx_sum)?;
    let initial = if sliced {
        0
    } else {
        wallet_initial.minor() + opening_balance + transfer_opening_fixed
    };
    let final_fixed = initial + fixed_total + transfer_net_fixed;
    // Current totals are rounded once, from the unrounded sum, as the Python contract does.
    let mut final_current_sum = current_total.clone();
    final_current_sum.add(&transfer_net_current);
    final_current_sum.add(&CurrentTotal::base(initial));
    let final_current = final_current_sum.minor();
    let summary = ReportSummary {
        net_worth_fixed: final_fixed,
        net_worth_current: final_current,
        initial_balance: initial,
        records_total_fixed: fixed_total,
        records_total_current: current_total.minor(),
        final_balance_fixed: final_fixed,
        final_balance_current: final_current,
        fx_difference: fx_sum.minor(),
        records_count: operations.len() as i64,
        transfers_count: transfers.len() as i64,
        transfer_net_fixed,
        transfer_net_current: transfer_net_current.minor(),
        balance_label: if start.is_some() {
            "Opening balance".to_owned()
        } else {
            "Initial balance".to_owned()
        },
        active_tag: normalized.tag.clone(),
    };
    let monthly = monthly
        .into_iter()
        .map(
            |(month, (income, expenses, income_current, expenses_current))| ReportMonthlyRow {
                month,
                income,
                expenses,
                income_current: income_current.minor(),
                expenses_current: expenses_current.minor(),
                income_incomplete: income_current.incomplete(),
                expenses_incomplete: expenses_current.incomplete(),
            },
        )
        .collect();
    let categories = category_totals
        .into_iter()
        .map(
            |(category, (count, total, total_current))| ReportCategoryRow {
                category,
                operations_count: count,
                total_base: total,
                total_current: total_current.minor(),
                incomplete: total_current.incomplete(),
            },
        )
        .collect();
    let tags = tag_totals
        .into_iter()
        .map(|(tag, (count, total, total_current))| ReportTagRow {
            tag,
            operations_count: count,
            total_base: total,
            total_current: total_current.minor(),
            incomplete: total_current.incomplete(),
        })
        .collect();
    let debts = with_cached_read_connection(db_path, |conn| {
        debt_rows_for_period(
            conn,
            start.unwrap_or("0000-01-01"),
            end.unwrap_or("9999-12-31"),
            normalized.wallet_id,
        )
    })?;
    let include_categories = normalized.group_by_category;
    let title = match (start, end) {
        (Some(a), Some(b)) => format!("Transaction statement ({a} - {b})"),
        _ => "Transaction statement".to_owned(),
    };
    Ok(ReportResult {
        title,
        base_currency: base_currency.clone(),
        display_currency: base_currency,
        filters: normalized,
        summary,
        operations,
        transfers,
        monthly,
        categories: if include_categories {
            categories
        } else {
            Vec::new()
        },
        tags,
        debts,
        missing_rates: missing.into_list(),
    })
}

fn atomic_replace(path: &Path, bytes: &[u8]) -> StorageResult<()> {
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
fn missing_rates_note(report: &ReportResult) -> Option<String> {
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
fn shown_amount(use_current: bool, fixed: i64, current: i64, incomplete: bool) -> Option<i64> {
    match (use_current, incomplete) {
        (false, _) => Some(fixed),
        (true, true) if current == 0 => None,
        (true, _) => Some(current),
    }
}

fn plain_amount(amount: Option<i64>) -> String {
    amount.map_or_else(|| "-".to_owned(), |minor| format!("{:.2}", money_value(minor)))
}

fn pdf_shown_amount(amount: Option<i64>, currency: &str, signed: bool) -> String {
    amount.map_or_else(|| "—".to_owned(), |minor| pdf_money(money_value(minor), currency, signed))
}

/// The name of a row whose amount counts only a part of it says so.
fn row_name(language: &str, name: &str, amount: Option<i64>, incomplete: bool) -> String {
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

fn report_amounts_note(totals_mode: &str, language: &str) -> String {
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

#[derive(Debug, Clone)]
struct PdfLayoutRow {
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
const PDF_CONTENT_WIDTH_PT: f32 = PDF_PAGE_WIDTH_PT - (PDF_MARGIN_PT * 2.0);

fn pdf_layout_row(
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

fn pdf_date(value: &str, region: &str) -> String {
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
fn pdf_month(value: &str, region: &str) -> String {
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

fn pdf_money(value: f64, currency: &str, signed: bool) -> String {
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
fn axis_tick_label(value: f64) -> String {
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

fn build_pdf_presentation_data(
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
                note: operation.note.clone(),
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

fn render_pdf_document(title: &str, rows: &[PdfLayoutRow]) -> StorageResult<Vec<u8>> {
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

fn wrap_pdf_lines(value: &str, max_chars: usize) -> Vec<String> {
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
enum PdfRowStyle {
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

fn load_report_font() -> StorageResult<Vec<u8>> {
    const BUNDLED_FONT: &[u8] = include_bytes!("../assets/DejaVuSans.ttf");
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

#[cfg(test)]
mod tests {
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
}
