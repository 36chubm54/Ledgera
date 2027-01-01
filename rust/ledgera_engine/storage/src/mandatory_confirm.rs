//! Auto-payments the user confirms: which planned dates are waiting for a
//! decision, booking them and skipping them.
//!
//! An auto-payment is never written on its own. Each planned date of a template
//! waits until the user books or skips it, and the decision is a row of
//! `mandatory_decisions`. The row is synced, so a date decided on one device is
//! decided on all of them, and a booked payment the user later deletes is not
//! offered again.
//!
//! A record added from a template by hand gets a row too, under a name of its own
//! instead of a planned date ([`link_manual_record`]). It only says which template
//! the record came from and decides nothing. Payments from before links existed get
//! such a row once ([`link_earlier_payments_once`]).

use super::*;
use crate::wallet_funds::{PlannedPayment, WalletFunds};

/// Set when the payments without links were given theirs (local).
const EARLIER_LINKED_META_KEY: &str = "mandatory_earlier_payments_linked";
/// "1" was the run for payments from before links existed. Imports of operations went on
/// dropping links after it, so those ledgers are looked at once more.
const EARLIER_LINKED: &str = "2";
/// How `planned_date` starts in the row of a record added by hand.
macro_rules! manual_prefix {
    () => {
        "manual:"
    };
}
const MANUAL_PREFIX: &str = manual_prefix!();

/// Records that stand for a planned date already; those added by hand do not.
pub(crate) const DECIDING_RECORDS_SQL: &str = concat!(
    "SELECT record_id FROM mandatory_decisions
     WHERE record_id IS NOT NULL AND planned_date NOT LIKE '",
    manual_prefix!(),
    "%'"
);

/// A record this many days around the planned date may be the same payment.
const SIMILAR_RECORD_DAYS: i32 = 3;

/// The day this ledger started asking (local, not synced): templates from
/// before it have no `confirm_from`, and nothing earlier is offered for them.
const CONFIRM_SINCE_META_KEY: &str = "mandatory_confirm_since";
/// The day the reminder was last shown on this device (local, not synced).
const REMINDED_ON_META_KEY: &str = "mandatory_reminded_on";

/// Creates the decisions table and the `confirm_from` column of the templates.
///
/// The links are kept by triggers instead of foreign keys: they follow local id
/// renumbering whoever does it, the frozen Python app included, which does not
/// know this table and would fail on its foreign keys.
pub fn ensure_mandatory_confirm_schema(conn: &Connection) -> StorageResult<()> {
    if has_confirm_schema(conn)? {
        return Ok(());
    }
    // All or nothing: a half-made schema would not adopt the booked dates.
    conn.execute_batch("SAVEPOINT mandatory_confirm_schema")
        .map_err(sqlite_err)?;
    let created = create_mandatory_confirm_schema(conn);
    let end = if created.is_ok() {
        "RELEASE mandatory_confirm_schema"
    } else {
        "ROLLBACK TO mandatory_confirm_schema; RELEASE mandatory_confirm_schema"
    };
    conn.execute_batch(end).map_err(sqlite_err)?;
    created
}

fn has_confirm_schema(conn: &Connection) -> StorageResult<bool> {
    Ok(table_has_column(conn, "mandatory_decisions", "status")?
        && table_has_column(conn, "mandatory_expenses", "confirm_from")?)
}

fn create_mandatory_confirm_schema(conn: &Connection) -> StorageResult<()> {
    if !table_has_column(conn, "mandatory_expenses", "confirm_from")? {
        conn.execute(
            "ALTER TABLE mandatory_expenses ADD COLUMN confirm_from TEXT DEFAULT NULL",
            [],
        )
        .map_err(sqlite_err)?;
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS mandatory_decisions (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             template_id INTEGER NOT NULL,
             planned_date TEXT NOT NULL,
             status TEXT NOT NULL CHECK(status IN ('paid', 'skipped')),
             record_id INTEGER DEFAULT NULL,
             UNIQUE(template_id, planned_date)
         );
         CREATE INDEX IF NOT EXISTS idx_mandatory_decisions_record_id
             ON mandatory_decisions(record_id);
         CREATE TRIGGER IF NOT EXISTS trg_mandatory_decisions_template_id
         AFTER UPDATE OF id ON mandatory_expenses WHEN OLD.id <> NEW.id
         BEGIN
             UPDATE mandatory_decisions SET template_id = NEW.id WHERE template_id = OLD.id;
         END;
         CREATE TRIGGER IF NOT EXISTS trg_mandatory_decisions_template_delete
         AFTER DELETE ON mandatory_expenses
         BEGIN
             DELETE FROM mandatory_decisions WHERE template_id = OLD.id;
         END;
         CREATE TRIGGER IF NOT EXISTS trg_mandatory_decisions_record_id
         AFTER UPDATE OF id ON records WHEN OLD.id <> NEW.id
         BEGIN
             UPDATE mandatory_decisions SET record_id = NEW.id WHERE record_id = OLD.id;
         END;
         CREATE TRIGGER IF NOT EXISTS trg_mandatory_decisions_record_delete
         AFTER DELETE ON records
         BEGIN
             UPDATE mandatory_decisions SET record_id = NULL WHERE record_id = OLD.id;
         END;",
    )
    .map_err(sqlite_err)?;
    conn.execute(
        "INSERT OR IGNORE INTO schema_meta (key, value) VALUES (?1, ?2)",
        (CONFIRM_SINCE_META_KEY, ymd_text(current_local_date())),
    )
    .map_err(sqlite_err)?;
    // What earlier versions booked in the current period is decided.
    let sql = mandatory_expense_select_sql(conn, false)?;
    for template in mandatory_expense_row_dicts(conn, &sql, &[])? {
        if parse_ymd_parts(template.date.trim()).is_ok() {
            adopt_booked_dates(conn, &template)?;
        }
    }
    Ok(())
}

/// Records decisions for dates booked without one, so that they stay decided
/// when the record or the template's wallet changes later.
pub(crate) fn adopt_booked_dates(
    conn: &Connection,
    template: &MandatoryExpenseRow,
) -> StorageResult<()> {
    for (date, record_id) in undecided_dates(conn, template, current_local_date())? {
        if record_id.is_some() {
            insert_decision(conn, template.id, &ymd_text(date), record_id)?;
        }
    }
    Ok(())
}

/// A restored ledger asks from today on: a backup carries no decisions, so
/// older dates would be offered again.
pub(crate) fn restart_mandatory_confirmation_in_tx(conn: &Connection) -> StorageResult<()> {
    set_meta(
        conn,
        CONFIRM_SINCE_META_KEY,
        &ymd_text(current_local_date()),
    )
}

fn meta(conn: &Connection, key: &str) -> StorageResult<Option<String>> {
    conn.query_row(
        "SELECT value FROM schema_meta WHERE key = ?1",
        [key],
        |row| row.get(0),
    )
    .optional()
    .map_err(sqlite_err)
}

fn set_meta(conn: &Connection, key: &str, value: &str) -> StorageResult<()> {
    conn.execute(
        "INSERT INTO schema_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        (key, value),
    )
    .map_err(sqlite_err)?;
    Ok(())
}

type Ymd = (i32, i32, i32);

/// The planned dates of a schedule from `from` to `to`, both included, never
/// before `anchor`. The last day of a short month stands in for a missing one.
fn planned_dates(period: &str, anchor: Ymd, from: Ymd, to: Ymd) -> Vec<Ymd> {
    let from = from.max(anchor);
    let mut dates = Vec::new();
    // The planned date of the period `from` falls in; it may lie before `from`.
    let Some(mut date) = mandatory_auto_pay_target_date(period, anchor, from) else {
        return dates;
    };
    let period = period.trim().to_lowercase();
    while date <= to {
        if date >= from {
            dates.push(date);
        }
        let next = match period.as_str() {
            "daily" => add_days(date, 1),
            "weekly" => add_days(date, 7),
            "monthly" => {
                let (year, month) = if date.1 == 12 {
                    (date.0 + 1, 1)
                } else {
                    (date.0, date.1 + 1)
                };
                Some((year, month, anchor.2.min(days_in_month(year, month))))
            }
            _ => {
                let year = date.0 + 1;
                Some((year, anchor.1, anchor.2.min(days_in_month(year, anchor.1))))
            }
        };
        let Some(next) = next else { break };
        date = next;
    }
    dates
}

/// Whether the schedule of an auto-pay template plans a payment on `date`.
pub(crate) fn is_due_on(template: &MandatoryExpenseRow, date: &str) -> bool {
    let (Ok(anchor), Ok(date)) = (
        parse_ymd_parts(template.date.trim()),
        parse_ymd_parts(date.trim()),
    ) else {
        return false;
    };
    template.auto_pay && !planned_dates(&template.period, anchor, date, date).is_empty()
}

/// The first date a schedule set up today asks about: the current period's one
/// when it has already come, as a new template used to be booked at once.
fn confirm_from_for_new_schedule(period: &str, date: &str, today: Ymd) -> StorageResult<String> {
    let date = date.trim();
    if date.is_empty() {
        return Ok(String::new());
    }
    let anchor = parse_ymd_parts(date)?;
    if anchor > today {
        return Ok(ymd_text(anchor));
    }
    let current = mandatory_auto_pay_target_date(period, anchor, today).unwrap_or(today);
    Ok(ymd_text(current.max(anchor)))
}

/// Sets where a template just written with a new schedule starts asking.
/// `previous` is the template as it was, `None` for a new one.
pub(crate) fn update_confirm_from_in_tx(
    conn: &Connection,
    template_id: i64,
    period: &str,
    date: &str,
    previous: Option<(&MandatoryExpenseRow, Option<String>)>,
) -> StorageResult<()> {
    let today = current_local_date();
    let from = match previous {
        Some((old, _)) if old.period == period && old.date.trim() == date.trim() => return Ok(()),
        // Dates still waiting under the old schedule keep waiting under the new
        // one; dates already decided are not offered again on their new days.
        Some((old, earliest_waiting)) if old.auto_pay && !date.trim().is_empty() => {
            earliest_waiting.unwrap_or_else(|| ymd_text(today))
        }
        _ => confirm_from_for_new_schedule(period, date, today)?,
    };
    conn.execute(
        "UPDATE mandatory_expenses SET confirm_from = ?1 WHERE id = ?2",
        ((!from.is_empty()).then_some(from), template_id),
    )
    .map_err(sqlite_err)?;
    Ok(())
}

/// The earliest date of a template that waits for a decision today.
pub(crate) fn earliest_waiting_date(
    conn: &Connection,
    template: &MandatoryExpenseRow,
) -> StorageResult<Option<String>> {
    let dates = waiting_dates(conn, template, current_local_date())?;
    Ok(dates.first().map(|date| ymd_text(*date)))
}

fn waiting_dates(
    conn: &Connection,
    template: &MandatoryExpenseRow,
    today: Ymd,
) -> StorageResult<Vec<Ymd>> {
    Ok(undecided_dates(conn, template, today)?
        .into_iter()
        .filter(|(_, record_id)| record_id.is_none())
        .map(|(date, _)| date)
        .collect())
}

/// Planned dates without a decision, each with the record that already stands
/// for it: added by hand from the template, or booked by a device that still
/// runs a version without confirmation.
fn undecided_dates(
    conn: &Connection,
    template: &MandatoryExpenseRow,
    today: Ymd,
) -> StorageResult<Vec<(Ymd, Option<i64>)>> {
    if !template.auto_pay || template.date.trim().is_empty() {
        return Ok(Vec::new());
    }
    let anchor = parse_ymd_parts(template.date.trim()).map_err(|error| {
        format!(
            "auto-pay template {} has an invalid anchor date: {error}",
            template.id
        )
    })?;
    let confirm_from: Option<String> = conn
        .query_row(
            "SELECT confirm_from FROM mandatory_expenses WHERE id = ?1",
            [template.id],
            |row| row.get(0),
        )
        .map_err(sqlite_err)?;
    let from = match confirm_from.filter(|value| !value.trim().is_empty()) {
        Some(value) => parse_ymd_parts(value.trim())?,
        None => {
            let since = meta(conn, CONFIRM_SINCE_META_KEY)?
                .map(|value| parse_ymd_parts(value.trim()))
                .transpose()?
                .unwrap_or(today)
                .min(today);
            mandatory_auto_pay_target_date(&template.period, anchor, since).unwrap_or(since)
        }
    };
    let decided: HashSet<String> = {
        let mut stmt = conn
            .prepare("SELECT planned_date FROM mandatory_decisions WHERE template_id = ?1")
            .map_err(sqlite_err)?;
        stmt.query_map([template.id], |row| row.get(0))
            .map_err(sqlite_err)?
            .collect::<Result<_, _>>()
            .map_err(sqlite_err)?
    };
    let mut undecided = Vec::new();
    for date in planned_dates(&template.period, anchor, from, today) {
        let text = ymd_text(date);
        if !decided.contains(&text) {
            undecided.push((date, mandatory_generated_record_id(conn, template, &text)?));
        }
    }
    Ok(undecided)
}

/// One planned payment that waits for the user's decision.
#[derive(Debug, Clone, PartialEq)]
pub struct MandatoryPendingRow {
    pub template_id: i64,
    pub planned_date: String,
    pub wallet_id: i64,
    /// Minor units of `currency`.
    pub amount_original: i64,
    pub currency: String,
    /// Minor units of the base currency.
    pub amount_base: i64,
    pub category: String,
    pub note: String,
    pub period: String,
    /// A record that looks like this payment, already in the journal.
    pub similar_record: Option<SimilarRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimilarRecord {
    pub id: i64,
    pub date: String,
    pub category: String,
}

/// The payments waiting for a decision and when the user was last reminded.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MandatoryPendingList {
    pub payments: Vec<MandatoryPendingRow>,
    pub reminded_on: String,
}

/// Every planned payment up to `today` that is neither booked nor skipped,
/// oldest first.
pub fn mandatory_pending_payments(
    db_path: &str,
    today: &str,
) -> StorageResult<MandatoryPendingList> {
    let today = parse_ymd_parts(today.trim())
        .map_err(|error| format!("auto-pay date is invalid: {error}"))?;
    let mut conn = open_sqlite_connection(db_path)?;
    if !has_confirm_schema(&conn)? {
        // Only a ledger that `initialize_database` never saw: upgrading it is a write.
        drop(conn);
        let setup = Setup::new().prepare(ensure_mandatory_confirm_schema);
        write_unit::write_with(db_path, setup, |_| Ok(()))?;
        conn = open_sqlite_connection(db_path)?;
    }
    let mut payments = Vec::new();
    let mut claimed = HashSet::new();
    for template in mandatory_templates_in_tx(&conn)? {
        let dates = waiting_dates(&conn, &template, today)?;
        let similar = similar_records(&conn, &template, &dates, &mut claimed)?;
        for (date, similar_record) in dates.into_iter().zip(similar) {
            payments.push(MandatoryPendingRow {
                template_id: template.id,
                planned_date: ymd_text(date),
                wallet_id: template.wallet_id,
                amount_original: template.amount_original,
                currency: template.currency.clone(),
                amount_base: template.amount_base,
                category: template.category.clone(),
                note: template.note.clone(),
                period: template.period.clone(),
                similar_record,
            });
        }
    }
    payments.sort_by(|a, b| {
        (a.planned_date.as_str(), a.template_id).cmp(&(b.planned_date.as_str(), b.template_id))
    });
    Ok(MandatoryPendingList {
        payments,
        reminded_on: meta(&conn, REMINDED_ON_META_KEY)?.unwrap_or_default(),
    })
}

/// For each date, the nearest expense of the same wallet and amount within
/// [`SIMILAR_RECORD_DAYS`] (a daily payment: the same day only). A record stands
/// for one payment at most, and never for one that is already decided.
fn similar_records(
    conn: &Connection,
    template: &MandatoryExpenseRow,
    dates: &[Ymd],
    claimed: &mut HashSet<i64>,
) -> StorageResult<Vec<Option<SimilarRecord>>> {
    let (Some(first), Some(last)) = (dates.first(), dates.last()) else {
        return Ok(Vec::new());
    };
    let reach = if template.period.trim().eq_ignore_ascii_case("daily") {
        0
    } else {
        SIMILAR_RECORD_DAYS
    };
    let day = |date: Ymd, delta: i32| add_days(date, delta).map(ymd_text).unwrap_or_default();
    let candidates: Vec<SimilarRecord> = {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT id, date, category FROM records
                 WHERE wallet_id = ?1
                   AND date BETWEEN ?2 AND ?3
                   AND type IN ('expense', 'mandatory_expense')
                   AND transfer_id IS NULL
                   AND related_debt_id IS NULL
                   AND note NOT LIKE '[transfer:%'
                   AND UPPER(TRIM(currency)) = UPPER(TRIM(?4))
                   AND COALESCE(amount_original_minor,
                                CAST(ROUND(amount_original * 100.0) AS INTEGER)) = ?5
                   AND id NOT IN ({DECIDING_RECORDS_SQL})
                 ORDER BY date, id"
            ))
            .map_err(sqlite_err)?;
        stmt.query_map(
            (
                template.wallet_id,
                day(*first, -reach),
                day(*last, reach),
                template.currency.as_str(),
                template.amount_original,
            ),
            |row| {
                Ok(SimilarRecord {
                    id: row.get(0)?,
                    date: row.get(1)?,
                    category: row.get(2)?,
                })
            },
        )
        .map_err(sqlite_err)?
        .collect::<Result<_, _>>()
        .map_err(sqlite_err)?
    };
    let mut found = Vec::with_capacity(dates.len());
    for date in dates {
        let nearest = (0..=reach)
            .flat_map(|distance| [day(*date, -distance), day(*date, distance)])
            .find_map(|text| {
                candidates
                    .iter()
                    .find(|record| record.date == text && !claimed.contains(&record.id))
            });
        if let Some(record) = nearest {
            claimed.insert(record.id);
        }
        found.push(nearest.cloned());
    }
    Ok(found)
}

/// A planned payment as the user wants it booked.
#[derive(Debug, Clone, PartialEq)]
pub struct MandatoryConfirmPayload {
    pub template_id: i64,
    pub planned_date: String,
    /// Date of the record.
    pub date: String,
    pub wallet_id: i64,
    /// Amount in the template's currency.
    pub amount_original: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MandatoryConfirmState {
    /// Can be booked, or was booked.
    Ready,
    InsufficientFunds,
    WalletUnavailable,
    InvalidDate,
    InvalidAmount,
    /// No rate on the payment's date, or none to compare it with the wallet's balance.
    NoRate,
    /// Nothing waits on this date: booked or skipped meanwhile (on another device), its
    /// template is gone, or the template plans no payment then.
    AlreadyDecided,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MandatoryConfirmRow {
    pub template_id: i64,
    pub planned_date: String,
    pub state: MandatoryConfirmState,
    /// Base-currency minor units, 0 when the payment cannot be valued.
    pub amount_base: i64,
    /// The wallet's balance once this payment and the ones before it are booked,
    /// or without it when it does not fit; minor units of `wallet_currency`.
    pub balance_after: Option<i64>,
    pub wallet_currency: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MandatoryConfirmResult {
    pub payments: Vec<MandatoryConfirmRow>,
    pub created_records: Vec<RecordRow>,
}

/// What booking `items` would do, without writing anything.
pub fn mandatory_confirm_preview(
    db_path: &str,
    items: &[MandatoryConfirmPayload],
) -> StorageResult<Vec<MandatoryConfirmRow>> {
    let conn = open_sqlite_connection(db_path)?;
    let plan = plan_confirmation(&conn, items)?;
    Ok(plan.into_iter().map(|(row, _)| row).collect())
}

/// Books the payments that can be booked and leaves the others waiting.
pub fn mandatory_confirm_payments(
    db_path: &str,
    items: &[MandatoryConfirmPayload],
) -> StorageResult<MandatoryConfirmResult> {
    let setup = Setup::new()
        .foreign_keys()
        .prepare(ensure_mandatory_confirm_schema);
    let committed = write_unit::write_with(db_path, setup, |tx| {
        let plan = plan_confirmation(tx, items)?;
        let mut record_ids = Vec::new();
        for ((_, template), item) in plan.iter().zip(items) {
            let Some(template) = template else { continue };
            insert_mandatory_record_from_template_in_tx(
                tx,
                template,
                item.date.trim(),
                item.wallet_id,
            )?;
            let record_id = tx.last_insert_rowid();
            insert_decision(tx, item.template_id, &item.planned_date, Some(record_id))?;
            record_ids.push(record_id);
        }
        tx.renumber_on_commit(IdSequence::Records);
        let rows: Vec<MandatoryConfirmRow> = plan.into_iter().map(|(row, _)| row).collect();
        Ok((rows, record_ids))
    })?;
    let (payments, record_ids) = committed.value;
    let mut created_records = Vec::with_capacity(record_ids.len());
    for id in record_ids {
        let id = committed.ids.resolve(IdSequence::Records, id);
        if let Some(row) = record_get_row(db_path, id)? {
            created_records.push(row);
        }
    }
    Ok(MandatoryConfirmResult {
        payments,
        created_records,
    })
}

/// A planned date the user will not pay: it is not offered again anywhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MandatorySkipPayload {
    pub template_id: i64,
    pub planned_date: String,
}

/// Returns how many dates were skipped; decided and unplanned ones stay as they are.
pub fn mandatory_skip_payments(
    db_path: &str,
    items: &[MandatorySkipPayload],
) -> StorageResult<i64> {
    let setup = Setup::new()
        .foreign_keys()
        .prepare(ensure_mandatory_confirm_schema);
    write_unit::write_with(db_path, setup, |tx| {
        let mut waiting = WaitingDates::load(tx)?;
        let mut skipped = 0;
        for item in items {
            validate_ymd_syntax(item.planned_date.trim())?;
            ensure_mandatory_template_exists_in_tx(tx, item.template_id)?;
            if waiting.contains(tx, item.template_id, item.planned_date.trim())? {
                skipped += insert_decision(tx, item.template_id, &item.planned_date, None)?;
            }
        }
        Ok(skipped)
    })
    .map(|unit| unit.value)
}

/// Remembers that the user saw the list on `date`: it opens by itself once a day.
pub fn mandatory_mark_reminded(db_path: &str, date: &str) -> StorageResult<()> {
    validate_ymd_syntax(date.trim())?;
    write_unit::write(db_path, |tx| {
        set_meta(tx, REMINDED_ON_META_KEY, date.trim())
    })
    .map(|unit| unit.value)
}

fn insert_decision(
    conn: &Connection,
    template_id: i64,
    planned_date: &str,
    record_id: Option<i64>,
) -> StorageResult<i64> {
    let status = if record_id.is_some() { "paid" } else { "skipped" };
    let inserted = conn
        .execute(
            "INSERT OR IGNORE INTO mandatory_decisions
                 (template_id, planned_date, status, record_id)
             VALUES (?1, ?2, ?3, ?4)",
            (template_id, planned_date.trim(), status, record_id),
        )
        .map_err(sqlite_err)?;
    Ok(i64::try_from(inserted).unwrap_or(i64::MAX))
}

/// Remembers which template a record added by hand came from. The name is random,
/// so rows of two devices never meet as one.
pub(crate) fn link_manual_record(
    conn: &Connection,
    template_id: i64,
    record_id: i64,
) -> StorageResult<()> {
    conn.execute(
        "INSERT INTO mandatory_decisions (template_id, planned_date, status, record_id)
         VALUES (?1, ?2 || lower(hex(randomblob(16))), 'paid', ?3)",
        (template_id, MANUAL_PREFIX, record_id),
    )
    .map_err(sqlite_err)?;
    Ok(())
}

/// Links the payments an earlier version wrote, or left without a link on import. Runs once
/// for a ledger: later payments are linked as they are written.
pub(crate) fn link_earlier_payments_once(conn: &Connection) -> StorageResult<()> {
    if meta(conn, EARLIER_LINKED_META_KEY)?.as_deref() == Some(EARLIER_LINKED) {
        return Ok(());
    }
    conn.execute_batch("SAVEPOINT link_earlier_payments").map_err(sqlite_err)?;
    let linked = link_earlier_payments(conn)
        .and_then(|()| set_meta(conn, EARLIER_LINKED_META_KEY, EARLIER_LINKED));
    let end = if linked.is_ok() {
        "RELEASE link_earlier_payments"
    } else {
        "ROLLBACK TO link_earlier_payments; RELEASE link_earlier_payments"
    };
    conn.execute_batch(end).map_err(sqlite_err)?;
    linked
}

/// Links every mandatory payment that has no link with the one template it can come
/// from. A payment copies the category, the note and the currency of its template, and
/// these cannot be edited in either. When several templates share them, the period and
/// the amount have to tell which one it is, or a paid date that lost its record; when they do
/// not, there is no link.
pub(crate) fn link_earlier_payments(conn: &Connection) -> StorageResult<()> {
    type Name = (String, String, String);
    let name = |category: &str, note: &str, currency: &str| -> Name {
        (
            category.trim().to_owned(),
            note.trim().to_owned(),
            currency.trim().to_uppercase(),
        )
    };
    let mut templates: HashMap<Name, Vec<MandatoryExpenseRow>> = HashMap::new();
    for template in mandatory_templates_in_tx(conn)? {
        templates
            .entry(name(&template.category, &template.note, &template.currency))
            .or_default()
            .push(template);
    }
    if templates.is_empty() {
        return Ok(());
    }

    // Two devices that link the same record have to make one row of it.
    let uuid = if table_has_column(conn, "records", "uuid")? { "uuid" } else { "NULL" };
    let mut found: Vec<(i64, i64, Option<String>, String)> = Vec::new();
    // Paid dates whose record is gone: deleted by the user, or replaced by an import.
    let mut without_record: HashSet<(i64, String)> = conn
        .prepare(
            "SELECT template_id, planned_date FROM mandatory_decisions
             WHERE status = 'paid' AND record_id IS NULL",
        )
        .map_err(sqlite_err)?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(sqlite_err)?
        .collect::<Result<_, _>>()
        .map_err(sqlite_err)?;
    {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT id, {uuid}, category, COALESCE(note, ''), currency, COALESCE(period, ''),
                        COALESCE(amount_original_minor,
                                 CAST(ROUND(amount_original * 100.0) AS INTEGER)),
                        date
                 FROM records
                 WHERE type = 'mandatory_expense'
                   AND id NOT IN (SELECT record_id FROM mandatory_decisions
                                  WHERE record_id IS NOT NULL)"
            ))
            .map_err(sqlite_err)?;
        let mut rows = stmt.query([]).map_err(sqlite_err)?;
        while let Some(row) = rows.next().map_err(sqlite_err)? {
            let text = |index: usize| row.get::<_, String>(index).map_err(sqlite_err);
            let Some(candidates) = templates.get(&name(&text(2)?, &text(3)?, &text(4)?)) else {
                continue;
            };
            let (period, amount) = (text(5)?, row.get::<_, i64>(6).map_err(sqlite_err)?);
            let date = text(7)?;
            let only = |templates: &[&MandatoryExpenseRow]| match templates {
                [template] => Some(template.id),
                _ => None,
            };
            let named: Vec<_> = candidates.iter().collect();
            let alike: Vec<_> = named
                .iter()
                .copied()
                .filter(|template| {
                    template.amount_original == amount
                        && template.period.trim().eq_ignore_ascii_case(period.trim())
                })
                .collect();
            let paid_then: Vec<_> = if alike.is_empty() { &named } else { &alike }
                .iter()
                .copied()
                .filter(|template| without_record.contains(&(template.id, date.clone())))
                .collect();
            let template = only(&named).or_else(|| only(&alike)).or_else(|| only(&paid_then));
            if let Some(template_id) = template {
                let record_id = row.get(0).map_err(sqlite_err)?;
                found.push((template_id, record_id, row.get(1).map_err(sqlite_err)?, date));
            }
        }
    }
    for (template_id, record_id, uuid, date) in found {
        let paid = (template_id, date);
        if without_record.remove(&paid) {
            conn.execute(
                "UPDATE mandatory_decisions SET record_id = ?1
                 WHERE template_id = ?2 AND planned_date = ?3",
                (record_id, paid.0, &paid.1),
            )
            .map_err(sqlite_err)?;
            continue;
        }
        conn.execute(
            "INSERT OR IGNORE INTO mandatory_decisions
                 (template_id, planned_date, status, record_id)
             VALUES (?1, ?2 || COALESCE(?3, lower(hex(randomblob(16)))), 'paid', ?4)",
            (template_id, MANUAL_PREFIX, uuid, record_id),
        )
        .map_err(sqlite_err)?;
    }
    Ok(())
}

/// What tells one mandatory payment from another in a file: date, wallet, amount, currency,
/// category, note and period.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct PaymentLooks {
    pub(crate) date: String,
    pub(crate) wallet_id: i64,
    pub(crate) amount_original_minor: i64,
    pub(crate) currency: String,
    pub(crate) category: String,
    pub(crate) note: String,
    pub(crate) period: String,
}

impl PaymentLooks {
    /// What a payment copies from its template and nobody can edit in the program.
    fn has_name_of(&self, other: &Self) -> bool {
        (&self.category, &self.note, &self.currency) == (&other.category, &other.note, &other.currency)
    }

    fn trimmed(mut self) -> Self {
        self.currency = self.currency.trim().to_uppercase();
        for text in [&mut self.category, &mut self.note, &mut self.period] {
            *text = text.trim().to_owned();
        }
        self
    }
}

/// A mandatory payment written by an import.
pub(crate) struct ImportedPayment {
    pub(crate) record_id: i64,
    /// The number the record had when the file was exported.
    pub(crate) source_record_id: Option<i64>,
    pub(crate) looks: PaymentLooks,
}

/// The links of the mandatory payments an import is about to replace: a deleted record takes
/// itself out of its decision.
pub(crate) struct ReplacedPayments {
    /// By record id.
    records: Vec<(i64, PaymentLooks)>,
    decisions: HashMap<i64, Vec<i64>>,
}

impl ReplacedPayments {
    /// `None` for a ledger of an old layout, which has no links.
    pub(crate) fn read(conn: &Connection) -> StorageResult<Option<Self>> {
        if !has_confirm_schema(conn)? {
            return Ok(None);
        }
        let records = conn
            .prepare(
                "SELECT id, date, wallet_id,
                        COALESCE(amount_original_minor, CAST(ROUND(amount_original * 100.0) AS INTEGER)),
                        currency, category, COALESCE(note, ''), COALESCE(period, '')
                 FROM records WHERE type = 'mandatory_expense' ORDER BY id",
            )
            .map_err(sqlite_err)?
            .query_map([], |row| {
                let looks = PaymentLooks {
                    date: row.get(1)?,
                    wallet_id: row.get(2)?,
                    amount_original_minor: row.get(3)?,
                    currency: row.get(4)?,
                    category: row.get(5)?,
                    note: row.get(6)?,
                    period: row.get(7)?,
                };
                Ok((row.get(0)?, looks.trimmed()))
            })
            .map_err(sqlite_err)?
            .collect::<Result<_, _>>()
            .map_err(sqlite_err)?;
        let mut decisions: HashMap<i64, Vec<i64>> = HashMap::new();
        let mut stmt = conn
            .prepare("SELECT record_id, id FROM mandatory_decisions WHERE record_id IS NOT NULL")
            .map_err(sqlite_err)?;
        let mut rows = stmt.query([]).map_err(sqlite_err)?;
        while let Some(row) = rows.next().map_err(sqlite_err)? {
            let record_id = row.get(0).map_err(sqlite_err)?;
            decisions.entry(record_id).or_default().push(row.get(1).map_err(sqlite_err)?);
        }
        Ok(Some(Self { records, decisions }))
    }

    /// Gives the links to the records that took the place of the replaced ones; what the
    /// ledger did not have is linked as an earlier payment.
    pub(crate) fn link_imported(
        &self,
        conn: &Connection,
        imported: Vec<ImportedPayment>,
    ) -> StorageResult<()> {
        for (old_id, new_id) in self.successors(imported) {
            for decision_id in self.decisions.get(&old_id).into_iter().flatten() {
                conn.execute(
                    "UPDATE mandatory_decisions SET record_id = ?1 WHERE id = ?2",
                    (new_id, decision_id),
                )
                .map_err(sqlite_err)?;
            }
        }
        link_earlier_payments(conn)
    }

    /// Replaced record and the one that took its place.
    ///
    /// Payments that look the same are paired in their order: numbers move when the journal
    /// changes after the export, the order does not. Only when their count differs does the
    /// number choose. A payment edited in the file is found by its number and its name.
    fn successors(&self, imported: Vec<ImportedPayment>) -> Vec<(i64, i64)> {
        let mut old_by_looks: HashMap<&PaymentLooks, Vec<i64>> = HashMap::new();
        for (id, looks) in &self.records {
            old_by_looks.entry(looks).or_default().push(*id);
        }
        let mut new_by_looks: HashMap<PaymentLooks, Vec<(Option<i64>, i64)>> = HashMap::new();
        for payment in imported {
            new_by_looks
                .entry(payment.looks.trimmed())
                .or_default()
                .push((payment.source_record_id, payment.record_id));
        }
        let mut pairs = Vec::new();
        let mut edited = Vec::new();
        for (looks, mut new) in new_by_looks {
            new.sort_unstable();
            let mut none = Vec::new();
            let old = old_by_looks.get_mut(&looks).unwrap_or(&mut none);
            if old.len() != new.len() {
                new.retain(|(source, record_id)| {
                    let Some(at) = old.iter().position(|id| Some(*id) == *source) else { return true };
                    pairs.push((old.remove(at), *record_id));
                    false
                });
            }
            let paired = old.len().min(new.len());
            pairs.extend(old.drain(..paired).zip(new.drain(..paired).map(|(_, record_id)| record_id)));
            edited.extend(new.into_iter().map(|(source, record_id)| (looks.clone(), source, record_id)));
        }
        let mut left: HashMap<i64, &PaymentLooks> = HashMap::new();
        for (looks, ids) in &old_by_looks {
            left.extend(ids.iter().map(|id| (*id, *looks)));
        }
        for (looks, source, record_id) in edited {
            if let Some(source) = source
                && left.get(&source).is_some_and(|old| old.has_name_of(&looks))
            {
                left.remove(&source);
                pairs.push((source, record_id));
            }
        }
        pairs
    }
}

/// The dates each template waits for today, looked up once per template.
struct WaitingDates {
    templates: HashMap<i64, MandatoryExpenseRow>,
    dates: HashMap<i64, HashSet<String>>,
}

impl WaitingDates {
    fn load(conn: &Connection) -> StorageResult<Self> {
        let templates = mandatory_templates_in_tx(conn)?
            .into_iter()
            .map(|template| (template.id, template))
            .collect();
        Ok(Self {
            templates,
            dates: HashMap::new(),
        })
    }

    fn contains(&mut self, conn: &Connection, template_id: i64, date: &str) -> StorageResult<bool> {
        let Some(template) = self.templates.get(&template_id) else {
            return Ok(false);
        };
        if let std::collections::hash_map::Entry::Vacant(entry) = self.dates.entry(template_id) {
            let dates = waiting_dates(conn, template, current_local_date())?;
            entry.insert(dates.into_iter().map(ymd_text).collect());
        }
        Ok(self.dates[&template_id].contains(date))
    }
}

/// Checks `items` in order against the balances they leave behind. A payment
/// that can be booked comes with its template, carrying the amount to book.
fn plan_confirmation(
    conn: &Connection,
    items: &[MandatoryConfirmPayload],
) -> StorageResult<Vec<(MandatoryConfirmRow, Option<MandatoryExpenseRow>)>> {
    let mut waiting = WaitingDates::load(conn)?;
    let mut wallets: HashMap<i64, Option<WalletFunds>> = HashMap::new();
    let mut seen = HashSet::new();
    let mut plan = Vec::with_capacity(items.len());
    for item in items {
        let mut row = MandatoryConfirmRow {
            template_id: item.template_id,
            planned_date: item.planned_date.trim().to_owned(),
            state: MandatoryConfirmState::AlreadyDecided,
            amount_base: 0,
            balance_after: None,
            wallet_currency: String::new(),
        };
        let mut template = None;
        if seen.insert((item.template_id, row.planned_date.clone()))
            && waiting.contains(conn, item.template_id, &row.planned_date)?
        {
            let mut priced = waiting.templates[&item.template_id].clone();
            row.state = plan_payment(conn, item, &mut priced, &mut wallets, &mut row)?;
            if row.state == MandatoryConfirmState::Ready {
                template = Some(priced);
            }
        }
        plan.push((row, template));
    }
    Ok(plan)
}

/// Values `amount` at the rate of `date`, as debts are: the rate a template was set up
/// with may be years old. False when the ledger has no rate for that date.
fn price_on_date(
    conn: &Connection,
    template: &mut MandatoryExpenseRow,
    amount: i64,
    date: &str,
) -> StorageResult<bool> {
    template.amount_original = amount;
    let base = base_currency_code_in_tx(conn)?;
    let currency = template.currency.trim().to_uppercase();
    let Ok(rate) = resolve_currency_rate_in_tx(conn, &base, &currency, date) else {
        return Ok(false);
    };
    template.amount_base = convert_minor_units_by_rate_ratio(amount, &rate, "1")?;
    template.rate_at_operation = rate
        .parse::<f64>()
        .map_err(|_| "invalid mandatory rate_at_operation".to_owned())?;
    Ok(true)
}

fn plan_payment(
    conn: &Connection,
    item: &MandatoryConfirmPayload,
    template: &mut MandatoryExpenseRow,
    wallets: &mut HashMap<i64, Option<WalletFunds>>,
    row: &mut MandatoryConfirmRow,
) -> StorageResult<MandatoryConfirmState> {
    let amount = match to_minor_units(item.amount_original.trim()) {
        Ok(amount) if amount > 0 => amount,
        _ => return Ok(MandatoryConfirmState::InvalidAmount),
    };
    let date = item.date.trim();
    let date_is_valid = validate_ymd_date(date).is_ok();
    let priced = date_is_valid && price_on_date(conn, template, amount, date)?;
    if priced {
        if template.amount_base <= 0 {
            return Ok(MandatoryConfirmState::InvalidAmount);
        }
        row.amount_base = template.amount_base;
    }
    if let std::collections::hash_map::Entry::Vacant(entry) = wallets.entry(item.wallet_id) {
        entry.insert(WalletFunds::of_active(conn, item.wallet_id)?);
    }
    let Some(wallet) = wallets.get_mut(&item.wallet_id).and_then(Option::as_mut) else {
        return Ok(MandatoryConfirmState::WalletUnavailable);
    };
    row.wallet_currency = wallet.currency.clone();
    row.balance_after = wallet.balance();
    if !date_is_valid {
        return Ok(MandatoryConfirmState::InvalidDate);
    }
    if !priced {
        return Ok(MandatoryConfirmState::NoRate);
    }
    // As the balance will count the record once it is written.
    let (cost, currency) = if template.currency.trim().eq_ignore_ascii_case(&wallet.currency) {
        (amount, template.currency.clone())
    } else {
        (template.amount_base, base_currency_code_in_tx(conn)?)
    };
    Ok(match wallet.pay(conn, cost, &currency) {
        PlannedPayment::Fits(balance_after) => {
            row.balance_after = balance_after;
            MandatoryConfirmState::Ready
        }
        PlannedPayment::TooLittle => MandatoryConfirmState::InsufficientFunds,
        PlannedPayment::NoRate => MandatoryConfirmState::NoRate,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    fn db() -> (String, Connection) {
        let path = create_balance_test_db();
        let conn = Connection::open(&path).unwrap();
        ensure_mandatory_confirm_schema(&conn).unwrap();
        conn.execute("DELETE FROM mandatory_expenses", []).unwrap();
        (path, conn)
    }

    /// A template that asks from `confirm_from` on, whatever today is.
    fn template(
        db: &str,
        wallet_id: i64,
        amount: &str,
        note: &str,
        period: &str,
        date: &str,
        confirm_from: &str,
    ) -> i64 {
        let id = mandatory_template_create(
            db,
            &MandatoryTemplateCreatePayload {
                wallet_id,
                amount_original: amount.to_owned(),
                currency: "KZT".to_owned(),
                category: "Bills".to_owned(),
                note: note.to_owned(),
                period: period.to_owned(),
                date: date.to_owned(),
            },
        )
        .unwrap()
        .id;
        set_confirm_from(db, id, Some(confirm_from));
        id
    }

    fn set_confirm_from(db: &str, id: i64, value: Option<&str>) {
        Connection::open(db)
            .unwrap()
            .execute(
                "UPDATE mandatory_expenses SET confirm_from = ?1 WHERE id = ?2",
                (value, id),
            )
            .unwrap();
    }

    fn confirm_from(db: &str, id: i64) -> Option<String> {
        Connection::open(db)
            .unwrap()
            .query_row(
                "SELECT confirm_from FROM mandatory_expenses WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .unwrap()
    }

    fn waiting(db: &str, today: &str) -> Vec<(i64, String)> {
        mandatory_pending_payments(db, today)
            .unwrap()
            .payments
            .into_iter()
            .map(|row| (row.template_id, row.planned_date))
            .collect()
    }

    fn dates(db: &str, today: &str) -> Vec<String> {
        waiting(db, today).into_iter().map(|(_, date)| date).collect()
    }

    fn pay(template_id: i64, date: &str, wallet_id: i64, amount: &str) -> MandatoryConfirmPayload {
        MandatoryConfirmPayload {
            template_id,
            planned_date: date.to_owned(),
            date: date.to_owned(),
            wallet_id,
            amount_original: amount.to_owned(),
        }
    }

    fn expense(db: &str, wallet_id: i64, amount: &str, date: &str) -> i64 {
        create_standalone_record(
            db,
            &StandaloneRecordCreatePayload {
                record_type: "expense".to_owned(),
                date: date.to_owned(),
                wallet_id,
                amount_original: amount.to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: amount.to_owned(),
                category: "Internet".to_owned(),
                note: "by hand".to_owned(),
                tags: Vec::new(),
            },
        )
        .unwrap()
        .id
    }

    fn record_count(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM records", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn schedules_list_every_date_and_clamp_short_months() {
        let text = |period: &str, anchor: &str, from: &str, to: &str| -> Vec<String> {
            let ymd = |value: &str| parse_ymd_parts(value).unwrap();
            planned_dates(period, ymd(anchor), ymd(from), ymd(to))
                .into_iter()
                .map(ymd_text)
                .collect()
        };
        assert_eq!(
            text("monthly", "2025-10-31", "2026-01-01", "2026-04-30"),
            ["2026-01-31", "2026-02-28", "2026-03-31", "2026-04-30"]
        );
        assert_eq!(
            text("weekly", "2026-06-15", "2026-06-16", "2026-06-30"),
            ["2026-06-22", "2026-06-29"]
        );
        assert_eq!(
            text("daily", "2026-02-27", "2026-01-01", "2026-03-01"),
            ["2026-02-27", "2026-02-28", "2026-03-01"]
        );
        assert_eq!(
            text("yearly", "2024-02-29", "2024-01-01", "2026-03-01"),
            ["2024-02-29", "2025-02-28", "2026-02-28"]
        );
        assert!(text("monthly", "2026-06-20", "2026-06-01", "2026-06-19").is_empty());
    }

    #[test]
    fn nothing_is_booked_until_confirmed_and_a_decision_is_final() {
        let (path, conn) = db();
        let id = template(&path, 2, "10", "Net", "monthly", "2026-01-05", "2026-01-05");
        let before = record_count(&conn);
        assert_eq!(
            dates(&path, "2026-03-10"),
            ["2026-01-05", "2026-02-05", "2026-03-05"]
        );
        assert_eq!(record_count(&conn), before);

        // Another date, wallet and amount; the template stays as it is.
        let result = mandatory_confirm_payments(
            &path,
            &[MandatoryConfirmPayload {
                date: "2026-01-07".to_owned(),
                wallet_id: 1,
                amount_original: "12.50".to_owned(),
                ..pay(id, "2026-01-05", 2, "10")
            }],
        )
        .unwrap();
        let record = &result.created_records[0];
        assert_eq!(record.record_type, "mandatory_expense");
        assert_eq!((record.date.as_str(), record.wallet_id), ("2026-01-07", 1));
        assert_eq!(record.amount_original, 1250);
        assert_eq!(mandatory_expense_rows(&path).unwrap()[0].amount_original, 1000);

        let skip = MandatorySkipPayload {
            template_id: id,
            planned_date: "2026-02-05".to_owned(),
        };
        assert_eq!(mandatory_skip_payments(&path, std::slice::from_ref(&skip)).unwrap(), 1);
        assert_eq!(mandatory_skip_payments(&path, &[skip]).unwrap(), 0);
        assert_eq!(dates(&path, "2026-03-10"), ["2026-03-05"]);

        // Deleting the booked record does not bring the date back.
        delete_standalone_record(&path, record.id).unwrap();
        assert_eq!(dates(&path, "2026-03-10"), ["2026-03-05"]);
        let again = mandatory_confirm_payments(&path, &[pay(id, "2026-01-05", 2, "10")]).unwrap();
        assert_eq!(again.payments[0].state, MandatoryConfirmState::AlreadyDecided);
        assert_eq!(record_count(&conn), before);
        remove_test_db(&path);
    }

    #[test]
    fn a_foreign_payment_is_booked_at_the_rate_of_its_date() {
        let (path, conn) = db();
        let rate = |date: &str, rate: &str| {
            let payload = CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: rate.to_owned(),
                effective_date: date.to_owned(),
                source: "test".to_owned(),
            };
            upsert_currency_rate(&path, &payload).unwrap();
        };
        rate("2025-01-01", "500");
        let id = mandatory_template_create(
            &path,
            &MandatoryTemplateCreatePayload {
                wallet_id: 2,
                amount_original: "10".to_owned(),
                currency: "USD".to_owned(),
                category: "Bills".to_owned(),
                note: "Net".to_owned(),
                period: "monthly".to_owned(),
                date: "2025-01-05".to_owned(),
            },
        )
        .unwrap()
        .id;
        set_confirm_from(&path, id, Some("2026-01-05"));
        rate("2026-01-01", "540.55");
        rate("2026-02-01", "560");

        // The same amount, then a changed one; the second is paid in the first rate's days.
        let result = mandatory_confirm_payments(
            &path,
            &[
                pay(id, "2026-01-05", 2, "10"),
                MandatoryConfirmPayload {
                    date: "2026-01-20".to_owned(),
                    ..pay(id, "2026-02-05", 2, "12.50")
                },
            ],
        )
        .unwrap();
        let booked: Vec<_> = result
            .created_records
            .iter()
            .map(|record| (record.amount_original, record.rate_at_operation, record.amount_base))
            .collect();
        assert_eq!(booked, [(1000, 540.55, 540_550), (1250, 540.55, 675_688)]);
        assert_eq!(result.payments[1].amount_base, 675_688);
        // The template keeps what it was set up with.
        assert_eq!(mandatory_expense_rows(&path).unwrap()[0].amount_base, 500_000);

        // A new amount: the base amount at the template's own rate, the next payment at its day's.
        let quote = mandatory_template_quote(
            &path,
            &MandatoryTemplateQuotePayload {
                amount_original: "20".to_owned(),
                currency: "USD".to_owned(),
                date: "2026-02-01".to_owned(),
                rate: Some("500".to_owned()),
            },
        )
        .unwrap();
        assert_eq!(quote.amount_base_minor, 1_000_000);
        let update = |amount: Option<&str>| {
            mandatory_template_update(
                &path,
                id,
                &MandatoryTemplateUpdatePayload {
                    wallet_id: 2,
                    amount_original: amount.map(str::to_owned),
                    amount_base: quote.amount_base.clone(),
                    period: "monthly".to_owned(),
                    date: "2025-01-05".to_owned(),
                },
            )
        };
        let updated = update(Some("20")).unwrap();
        assert_eq!((updated.amount_original, updated.amount_base), (2000, 1_000_000));
        assert_eq!(update(None).unwrap().amount_original, 2000);
        assert!(update(Some("0")).is_err());
        let next = mandatory_pending_payments(&path, "2026-03-10").unwrap().payments;
        let next = next.iter().find(|payment| payment.planned_date == "2026-03-05").unwrap();
        assert_eq!(next.amount_original, 2000);

        // Without a rate on the date the payment keeps waiting.
        conn.execute("DELETE FROM currency_rates", []).unwrap();
        let refused = mandatory_confirm_payments(&path, &[pay(id, "2026-03-05", 2, "10")]).unwrap();
        assert_eq!(refused.payments[0].state, MandatoryConfirmState::NoRate);
        assert!(refused.created_records.is_empty());
        assert_eq!(dates(&path, "2026-03-10"), ["2026-03-05"]);
        remove_test_db(&path);
    }

    #[test]
    fn only_a_date_that_waits_can_be_booked_or_skipped() {
        let (path, conn) = db();
        let id = template(&path, 2, "10", "Net", "monthly", "2026-01-05", "2026-02-05");
        let before = record_count(&conn);
        // Empty, not a date, off the schedule, before the template asks, in the future.
        for planned in ["", "soon", "2026-02-06", "2026-01-05", "2999-02-05"] {
            let item = MandatoryConfirmPayload {
                planned_date: planned.to_owned(),
                ..pay(id, "2026-02-05", 2, "10")
            };
            let result = mandatory_confirm_payments(&path, &[item]).unwrap();
            assert_eq!(
                result.payments[0].state,
                MandatoryConfirmState::AlreadyDecided,
                "{planned}"
            );
        }
        let skip = |date: &str| MandatorySkipPayload {
            template_id: id,
            planned_date: date.to_owned(),
        };
        let skipped =
            mandatory_skip_payments(&path, &[skip("2026-02-06"), skip("2999-02-05")]).unwrap();
        assert_eq!(skipped, 0);
        assert_eq!(record_count(&conn), before);
        let decisions: i64 = conn
            .query_row("SELECT COUNT(*) FROM mandatory_decisions", [], |row| row.get(0))
            .unwrap();
        assert_eq!(decisions, 0);
        remove_test_db(&path);
    }

    #[test]
    fn a_ledger_without_the_decisions_is_upgraded_by_the_first_look() {
        let path = create_balance_test_db();
        let conn = Connection::open(&path).unwrap();
        assert!(!has_confirm_schema(&conn).unwrap());
        mandatory_pending_payments(&path, "2026-03-10").unwrap();
        assert!(has_confirm_schema(&conn).unwrap());
        remove_test_db(&path);
    }

    #[test]
    fn a_payment_that_does_not_fit_waits_and_the_others_are_booked() {
        let (path, _conn) = db();
        let rent = template(&path, 1, "300", "Rent", "monthly", "2026-02-01", "2026-02-01");
        let net = template(&path, 1, "50", "Net", "monthly", "2026-02-02", "2026-02-02");
        let start = wallet_native_balance_minor_in_tx(&_conn, 1).unwrap();
        let too_much = (start / 100 - 60).to_string();
        let items = [
            pay(rent, "2026-02-01", 1, &too_much),
            pay(rent, "2026-03-01", 1, "300"),
            pay(net, "2026-02-02", 1, "50"),
        ];
        let preview = mandatory_confirm_preview(&path, &items).unwrap();
        let states: Vec<_> = preview.iter().map(|row| row.state).collect();
        assert_eq!(
            states,
            [
                MandatoryConfirmState::Ready,
                MandatoryConfirmState::InsufficientFunds,
                MandatoryConfirmState::Ready,
            ]
        );
        let left = start - to_minor_units(&too_much).unwrap();
        assert_eq!(preview[0].balance_after, Some(left));
        assert_eq!(preview[1].balance_after, Some(left));
        assert_eq!(preview[2].balance_after, Some(left - 5000));

        let result = mandatory_confirm_payments(&path, &items).unwrap();
        assert_eq!(result.payments, preview);
        assert_eq!(result.created_records.len(), 2);
        assert_eq!(dates(&path, "2026-03-01"), ["2026-03-01"]);
        remove_test_db(&path);
    }

    #[test]
    fn invalid_edits_block_only_their_payment() {
        let (path, _conn) = db();
        let id = template(&path, 2, "10", "Net", "daily", "2026-02-01", "2026-02-01");
        let state = |item: MandatoryConfirmPayload| {
            mandatory_confirm_preview(&path, &[item]).unwrap()[0].state
        };
        let base = pay(id, "2026-02-01", 2, "10");
        assert_eq!(state(base.clone()), MandatoryConfirmState::Ready);
        assert_eq!(
            state(MandatoryConfirmPayload { date: "2999-01-01".to_owned(), ..base.clone() }),
            MandatoryConfirmState::InvalidDate
        );
        assert_eq!(
            state(MandatoryConfirmPayload { amount_original: "0".to_owned(), ..base.clone() }),
            MandatoryConfirmState::InvalidAmount
        );
        // Wallet 3 is inactive.
        assert_eq!(
            state(MandatoryConfirmPayload { wallet_id: 3, ..base }),
            MandatoryConfirmState::WalletUnavailable
        );
        remove_test_db(&path);
    }

    #[test]
    fn a_similar_record_is_linked_to_one_payment() {
        let (path, _conn) = db();
        let id = template(&path, 2, "77", "Net", "monthly", "2026-02-10", "2026-02-10");
        template(&path, 2, "77", "Other", "monthly", "2026-02-11", "2026-02-11");
        let record = expense(&path, 2, "77", "2026-02-08");
        expense(&path, 2, "78", "2026-02-10");
        expense(&path, 1, "77", "2026-02-10");
        expense(&path, 2, "77", "2026-02-15");
        let list = mandatory_pending_payments(&path, "2026-02-12").unwrap().payments;
        let similar: Vec<_> = list
            .iter()
            .map(|row| row.similar_record.as_ref().map(|found| found.id))
            .collect();
        assert_eq!(similar, [Some(record), None]);
        assert_eq!(list[0].template_id, id);

        // A daily payment is compared with the same day only.
        let daily = template(&path, 2, "5", "Coffee", "daily", "2026-02-20", "2026-02-20");
        let coffee = expense(&path, 2, "5", "2026-02-21");
        let list = mandatory_pending_payments(&path, "2026-02-22").unwrap().payments;
        let similar: Vec<_> = list
            .iter()
            .filter(|row| row.template_id == daily)
            .map(|row| row.similar_record.as_ref().map(|found| found.id))
            .collect();
        assert_eq!(similar, [None, Some(coffee), None]);
        remove_test_db(&path);
    }

    #[test]
    fn links_follow_renumbering_and_go_with_the_template() {
        let (path, conn) = db();
        let gone = template(&path, 2, "1", "Gone", "monthly", "2026-02-01", "2026-02-01");
        let kept = template(&path, 2, "2", "Kept", "monthly", "2026-02-03", "2026-02-03");
        let result = mandatory_confirm_payments(
            &path,
            &[pay(gone, "2026-02-01", 2, "1"), pay(kept, "2026-02-03", 2, "2")],
        )
        .unwrap();
        // An older record moves the ids of both.
        expense(&path, 2, "9", "2025-01-01");
        mandatory_template_delete(&path, gone).unwrap();
        let (template_id, note): (i64, String) = conn
            .query_row(
                "SELECT d.template_id, r.note FROM mandatory_decisions d
                 JOIN records r ON r.id = d.record_id",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((template_id, note.as_str()), (gone, "Kept"));
        assert_eq!(result.created_records.len(), 2);
        assert!(dates(&path, "2026-02-28").is_empty());
        remove_test_db(&path);
    }

    #[test]
    fn a_new_schedule_keeps_waiting_dates_and_forgets_decided_ones() {
        let (path, _conn) = db();
        let today = current_local_date();
        let month_start = ymd_text((today.0, today.1, 1));
        let update = |id: i64, period: &str, date: &str, wallet_id: i64| {
            mandatory_template_update(
                &path,
                id,
                &MandatoryTemplateUpdatePayload {
                    wallet_id,
                    amount_original: None,
                    amount_base: "10".to_owned(),
                    period: period.to_owned(),
                    date: date.to_owned(),
                },
            )
            .unwrap();
        };
        let id = template(&path, 2, "10", "Net", "monthly", "2026-01-01", "2026-01-01");
        // A new template asks from the current period on.
        set_confirm_from(&path, id, Some(&month_start));
        update(id, "monthly", "2026-01-01", 1);
        assert_eq!(confirm_from(&path, id), Some(month_start.clone()));
        update(id, "weekly", "2026-01-02", 2);
        assert_eq!(confirm_from(&path, id), Some(month_start.clone()));

        // Everything decided: the new schedule starts today.
        for date in dates(&path, &ymd_text(today)) {
            let skip = MandatorySkipPayload { template_id: id, planned_date: date };
            mandatory_skip_payments(&path, &[skip]).unwrap();
        }
        update(id, "monthly", "2026-01-01", 2);
        assert_eq!(confirm_from(&path, id), Some(ymd_text(today)));
        // No date: nothing to ask about.
        update(id, "monthly", "", 2);
        assert_eq!(confirm_from(&path, id), None);
        assert!(dates(&path, "2999-01-01").is_empty());
        update(id, "monthly", "2026-01-01", 2);
        assert_eq!(confirm_from(&path, id), Some(month_start));
        remove_test_db(&path);
    }

    #[test]
    fn a_payment_booked_by_an_earlier_version_is_decided() {
        let path = create_balance_test_db();
        let conn = Connection::open(&path).unwrap();
        let today = current_local_date();
        let due = ymd_text((today.0, today.1, 1));
        conn.execute("DELETE FROM mandatory_expenses", []).unwrap();
        conn.execute(
            "INSERT INTO mandatory_expenses
                 (id, wallet_id, amount_original, amount_original_minor, currency,
                  rate_at_operation, amount_base, amount_base_minor, category, note,
                  period, date, auto_pay)
             VALUES (1, 2, 10, 1000, 'KZT', 1, 10, 1000, 'Bills', 'Net', 'monthly',
                     '2026-01-01', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO records (id, type, date, wallet_id, amount_original,
                 amount_original_minor, currency, amount_base, amount_base_minor, category,
                 note, period)
             VALUES (900, 'mandatory_expense', ?1, 2, 10, 1000, 'KZT', 10, 1000, 'Bills',
                     'Net', 'monthly')",
            [&due],
        )
        .unwrap();
        ensure_mandatory_confirm_schema(&conn).unwrap();
        assert!(dates(&path, &ymd_text(today)).is_empty());
        // Editing the record's wallet does not bring the date back.
        conn.execute("UPDATE records SET wallet_id = 1 WHERE id = 900", [])
            .unwrap();
        assert!(dates(&path, &ymd_text(today)).is_empty());
        remove_test_db(&path);
    }

    fn add_to_records(db: &str, template_id: i64, date: &str) -> i64 {
        crate::mandatory_add_to_records(
            db,
            &crate::MandatoryAddToRecordsPayload {
                template_id,
                date: date.to_owned(),
                wallet_id: 2,
            },
        )
        .unwrap()
        .id
    }

    #[test]
    fn a_payment_of_one_template_does_not_hide_its_twin() {
        let (path, conn) = db();
        let twin = |amount: &str| {
            template(&path, 2, amount, "Loan", "monthly", "2026-01-05", "2026-01-05")
        };
        let (first, second, third) = (twin("10"), twin("20"), twin("20"));
        let day = |id: i64| (id, "2026-01-05".to_owned());
        assert_eq!(waiting(&path, "2026-01-10"), [day(first), day(second), day(third)]);

        // Confirmed: the other two still wait and can be booked.
        let result = mandatory_confirm_payments(&path, &[pay(first, "2026-01-05", 2, "10")]).unwrap();
        assert_eq!(result.created_records.len(), 1);
        assert_eq!(waiting(&path, "2026-01-10"), [day(second), day(third)]);

        // Added by hand: it stands for one of the two equal ones.
        let by_hand = add_to_records(&path, third, "2026-01-05");
        assert_eq!(waiting(&path, "2026-01-10"), [day(third)]);
        // With its amount edited it still stands for one payment.
        conn.execute("UPDATE records SET amount_original_minor = 2100 WHERE id = ?1", [by_hand])
            .unwrap();
        assert_eq!(waiting(&path, "2026-01-10"), [day(third)]);
        let result = mandatory_confirm_payments(&path, &[pay(third, "2026-01-05", 2, "20")]).unwrap();
        assert_eq!(result.payments[0].state, MandatoryConfirmState::Ready);
        assert!(waiting(&path, "2026-01-10").is_empty());
        remove_test_db(&path);
    }

    #[test]
    fn a_record_added_by_hand_is_still_shown_as_a_similar_payment() {
        let (path, _conn) = db();
        let id = template(&path, 2, "10", "Net", "monthly", "2026-01-05", "2026-01-05");
        let by_hand = add_to_records(&path, id, "2026-01-04");
        let pending = mandatory_pending_payments(&path, "2026-01-10").unwrap().payments;
        assert_eq!(pending[0].planned_date, "2026-01-05");
        assert_eq!(pending[0].similar_record.as_ref().map(|record| record.id), Some(by_hand));

        // Twice on one day: both are kept, and the planned day is booked.
        for _ in 0..2 {
            add_to_records(&path, id, "2026-01-05");
        }
        assert!(waiting(&path, "2026-01-10").is_empty());
        remove_test_db(&path);
    }

    #[test]
    fn a_payment_moved_to_another_planned_day_does_not_hide_that_day() {
        let (path, _conn) = db();
        let id = template(&path, 2, "10", "Coffee", "daily", "2026-01-05", "2026-01-05");
        let moved = MandatoryConfirmPayload {
            date: "2026-01-06".to_owned(),
            ..pay(id, "2026-01-05", 2, "10")
        };
        mandatory_confirm_payments(&path, &[moved]).unwrap();
        assert_eq!(dates(&path, "2026-01-06"), ["2026-01-06"]);
        remove_test_db(&path);
    }

    #[test]
    fn a_hand_added_record_goes_to_the_template_due_that_day() {
        let (path, _conn) = db();
        // Not due on the 5th, though older and for the same amount.
        template(&path, 2, "10", "Loan", "monthly", "2026-01-20", "2026-01-20");
        let due = template(&path, 2, "10", "Loan", "monthly", "2026-01-05", "2026-01-05");
        assert_eq!(waiting(&path, "2026-01-10"), [(due, "2026-01-05".to_owned())]);
        add_to_records(&path, due, "2026-01-05");
        assert!(waiting(&path, "2026-01-10").is_empty());
        remove_test_db(&path);
    }

    #[test]
    fn the_reminder_day_is_remembered() {
        let (path, _conn) = db();
        let reminded = || mandatory_pending_payments(&path, "2026-02-01").unwrap().reminded_on;
        assert_eq!(reminded(), "");
        mandatory_mark_reminded(&path, "2026-02-01").unwrap();
        assert_eq!(reminded(), "2026-02-01");
        assert!(mandatory_mark_reminded(&path, "soon").is_err());
        remove_test_db(&path);
    }
}
