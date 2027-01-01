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

mod pdf;
mod tables;

pub use pdf::*;
pub use tables::*;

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
            income: "#297046".to_owned(),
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

#[cfg(test)]
mod tests;
