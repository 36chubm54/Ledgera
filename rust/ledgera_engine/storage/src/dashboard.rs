use crate::write_unit;
use crate::{StorageResult, sqlite_err, with_cached_read_connection};
use crate::current_rates::{CurrentRates, CurrentTotal, MissingRates};
use ledgera_engine_core::to_minor_units;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeSet, HashMap};

/// The days an asset stopped counting; the capital of the months before them keeps it.
///
/// * `deactivated_on`: set while the asset is inactive. Empty for assets deactivated by a build
///   without the column: the day is unknown, so they count in no month, as before.
/// * `deleted_on`: a column, not a removed row, because the snapshots stay and belong to it.
pub(crate) fn ensure_asset_history_schema(conn: &Connection) -> StorageResult<()> {
    for column in ["deactivated_on", "deleted_on"] {
        if !crate::table_has_column(conn, "assets", column)? {
            conn.execute(&format!("ALTER TABLE assets ADD COLUMN {column} TEXT DEFAULT NULL"), [])
                .map_err(sqlite_err)?;
        }
    }
    Ok(())
}

/// Where the money of a goal lies: rows of `goal_sources`, one per wallet or asset.
///
/// A goal without rows counts all the money in its currency. A row with neither a wallet nor an
/// asset stands beside the others and outlives them: it says that somebody chose. Without it a
/// goal whose only wallet was deleted would count all the money again, and look reached.
pub fn ensure_goal_sources_schema(conn: &Connection) -> StorageResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS goal_sources (
             goal_id INTEGER NOT NULL REFERENCES goals(id) ON DELETE CASCADE,
             wallet_id INTEGER DEFAULT NULL REFERENCES wallets(id) ON DELETE CASCADE,
             asset_id INTEGER DEFAULT NULL REFERENCES assets(id) ON DELETE CASCADE,
             CHECK (wallet_id IS NULL OR asset_id IS NULL)
         );
         CREATE UNIQUE INDEX IF NOT EXISTS idx_goal_sources
             ON goal_sources (goal_id, COALESCE(wallet_id, 0), COALESCE(asset_id, 0));",
    )
    .map_err(sqlite_err)
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssetPayload {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub currency: String,
    pub is_active: bool,
    pub created_at: String,
    pub note: String,
    pub current_value_minor: i64,
    pub current_snapshot_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssetBreakdownPayload {
    pub label: String,
    pub amount_base: i64,
    pub asset_count: i64,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CapitalPointPayload {
    pub month: String,
    pub balance_base: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GoalPayload {
    pub id: i64,
    pub title: String,
    pub target_amount_minor: i64,
    pub currency: String,
    pub target_date: Option<String>,
    pub is_completed: bool,
    pub created_at: String,
    pub note: String,
    /// The money of its currency held now; only `dashboard_payload` fills this and `asset_ids`.
    pub current_amount_minor: i64,
    /// The active assets counted in `current_amount_minor`.
    pub asset_ids: Vec<i64>,
    /// `None`: all the money in the currency of the goal counts.
    pub money: Option<GoalMoney>,
}

/// The wallets and assets chosen for a goal. Both lists are empty when all of them were deleted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GoalMoney {
    pub wallet_ids: Vec<i64>,
    pub asset_ids: Vec<i64>,
}

/// What a person writes about a goal.
#[derive(Debug, Clone, Copy)]
pub struct GoalDraft<'a> {
    pub title: &'a str,
    pub target_amount: &'a str,
    pub currency: &'a str,
    pub target_date: Option<&'a str>,
    pub note: &'a str,
    pub money: Option<&'a GoalMoney>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoalAmount {
    pub amount_minor: i64,
    /// Currencies without a rate on this device; the amount is without them.
    pub missing_rates: Vec<String>,
}

/// Base-currency totals are minor units at the current rates, each rounded once from the
/// exact sum.
#[derive(Debug, Clone, PartialEq)]
pub struct DashboardPayload {
    pub base_currency: String,
    /// Currencies in use that have no rate on this device: rates do not travel with sync, an
    /// asset or a wallet does. The totals are without the amounts in them.
    pub missing_rates: Vec<String>,
    pub net_worth_base: i64,
    pub total_assets_base: i64,
    pub active_asset_count: i64,
    pub total_asset_count: i64,
    pub completed_goal_count: i64,
    pub total_goal_count: i64,
    pub capital: Vec<CapitalPointPayload>,
    pub asset_breakdown: Vec<AssetBreakdownPayload>,
    pub assets: Vec<AssetPayload>,
    pub goals: Vec<GoalPayload>,
    /// The active wallets, to choose the money of a goal from.
    pub wallets: Vec<crate::WalletCurrentBalanceRow>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssetSnapshotUpdatePayload {
    pub asset_id: i64,
    pub value: String,
    pub note: String,
}

const CATEGORY_COLORS: &[(&str, &str)] = &[
    ("bank", "#4F8EF7"),
    ("crypto", "#F5C542"),
    ("cash", "#2E8B70"),
    ("other", "#858585"),
];

fn category_color(category: &str) -> String {
    CATEGORY_COLORS
        .iter()
        .find(|(key, _)| *key == category)
        .map(|(_, color)| (*color).to_owned())
        .unwrap_or_else(|| "#858585".to_owned())
}

fn validate_asset_fields(name: &str, category: &str, currency: &str) -> StorageResult<()> {
    if name.trim().is_empty() {
        return Err("Asset name is required".to_owned());
    }
    if !matches!(category, "bank" | "crypto" | "cash" | "other") {
        return Err("Invalid asset category".to_owned());
    }
    let normalized = currency.trim().to_uppercase();
    if normalized.len() != 3 || !normalized.chars().all(|value| value.is_ascii_uppercase()) {
        return Err("Invalid asset currency".to_owned());
    }
    Ok(())
}

fn asset_from_conn(conn: &Connection, asset_id: i64) -> StorageResult<AssetPayload> {
    conn.query_row(
        "SELECT a.id, a.name, a.category, a.currency, a.is_active, a.created_at, a.note,
                COALESCE(s.value_minor, 0), s.snapshot_date
         FROM assets a
         LEFT JOIN asset_snapshots s ON s.id = (
             SELECT latest.id FROM asset_snapshots latest
             WHERE latest.asset_id = a.id
             ORDER BY latest.snapshot_date DESC, latest.id DESC LIMIT 1
         )
         WHERE a.id = ?",
        [asset_id],
        |row| {
            let currency: String = row.get(3)?;
            let value_minor: i64 = row.get(7)?;
            Ok(AssetPayload {
                id: row.get(0)?,
                name: row.get(1)?,
                category: row.get(2)?,
                currency,
                is_active: row.get(4)?,
                created_at: row.get(5)?,
                note: row.get(6)?,
                current_value_minor: value_minor,
                current_snapshot_date: row.get(8)?,
            })
        },
    )
    .optional()
    .map_err(sqlite_err)?
    .ok_or_else(|| format!("Asset not found: {asset_id}"))
}

pub fn asset_rows(db_path: &str, active_only: bool) -> StorageResult<Vec<AssetPayload>> {
    with_cached_read_connection(db_path, |conn| {
        let filter = if active_only {
            "AND a.is_active = 1"
        } else {
            ""
        };
        let mut stmt = conn
            .prepare(&format!(
                "SELECT a.id FROM assets a WHERE a.deleted_on IS NULL {filter} ORDER BY a.id ASC"
            ))
            .map_err(sqlite_err)?;
        let ids = stmt
            .query_map([], |row| row.get::<_, i64>(0))
            .map_err(sqlite_err)?;
        ids.map(|id| {
            id.map_err(sqlite_err)
                .and_then(|id| asset_from_conn(conn, id))
        })
        .collect()
    })
}

pub fn asset_create(
    db_path: &str,
    name: &str,
    category: &str,
    currency: &str,
    value: &str,
    snapshot_date: &str,
    note: &str,
) -> StorageResult<AssetPayload> {
    validate_asset_fields(name, category, currency)?;
    let value_minor = to_minor_units(value)?;
    if value_minor < 0 {
        return Err("Asset value must be zero or positive".to_owned());
    }
    let id = write_unit::write(db_path, |tx| {
        tx.execute(
            "INSERT INTO assets (name, category, currency, created_at, note) VALUES (?, ?, ?, ?, ?)",
            params![name.trim(), category, currency.trim().to_uppercase(), snapshot_date, note.trim()],
        )
        .map_err(sqlite_err)?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO asset_snapshots (asset_id, snapshot_date, value_minor, currency, note) VALUES (?, ?, ?, ?, '')",
            params![id, snapshot_date, value_minor, currency.trim().to_uppercase()],
        )
        .map_err(sqlite_err)?;
        Ok(id)
    })?.value;
    let conn = crate::open_ledger(db_path).map_err(sqlite_err)?;
    asset_from_conn(&conn, id)
}

#[allow(clippy::too_many_arguments)]
pub fn asset_update(
    db_path: &str,
    asset_id: i64,
    name: &str,
    category: &str,
    currency: &str,
    value: &str,
    snapshot_date: &str,
    note: &str,
) -> StorageResult<AssetPayload> {
    validate_asset_fields(name, category, currency)?;
    let value_minor = to_minor_units(value)?;
    if value_minor < 0 {
        return Err("Asset value must be zero or positive".to_owned());
    }
    write_unit::write(db_path, |tx| {
        // The asset is worth its newest value, which would be read in the new currency.
        let newer_in_another: bool = tx
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM assets a JOIN asset_snapshots s ON s.asset_id = a.id
                     WHERE a.id = ?1 AND UPPER(a.currency) <> ?2 AND s.snapshot_date > ?3)",
                params![asset_id, currency.trim().to_uppercase(), snapshot_date],
                |row| row.get(0),
            )
            .map_err(sqlite_err)?;
        if newer_in_another {
            return Err("Asset has a newer value: change its currency on that date or later".to_owned());
        }
        let changed = tx
            .execute(
                "UPDATE assets SET name = ?, category = ?, currency = ?, note = ? WHERE id = ? AND deleted_on IS NULL",
                params![
                    name.trim(),
                    category,
                    currency.trim().to_uppercase(),
                    note.trim(),
                    asset_id
                ],
            )
            .map_err(sqlite_err)?;
        if changed == 0 {
            return Err(format!("Asset not found: {asset_id}"));
        }
        tx.execute(
            "INSERT INTO asset_snapshots (asset_id, snapshot_date, value_minor, currency, note)
             VALUES (?, ?, ?, ?, 'Updated from asset form')
             ON CONFLICT(asset_id, snapshot_date) DO UPDATE SET value_minor = excluded.value_minor, currency = excluded.currency",
            params![asset_id, snapshot_date, value_minor, currency.trim().to_uppercase()],
        )
        .map_err(sqlite_err)?;
        Ok(())
    })?;
    let conn = crate::open_ledger(db_path).map_err(sqlite_err)?;
    asset_from_conn(&conn, asset_id)
}

pub fn asset_add_snapshot(
    db_path: &str,
    asset_id: i64,
    value: &str,
    snapshot_date: &str,
    note: &str,
) -> StorageResult<AssetPayload> {
    asset_add_snapshots_bulk(
        db_path,
        &[AssetSnapshotUpdatePayload {
            asset_id,
            value: value.to_owned(),
            note: note.to_owned(),
        }],
        snapshot_date,
    )?
    .into_iter()
    .next()
    .ok_or_else(|| "Asset snapshot was not saved".to_owned())
}

pub fn asset_add_snapshots_bulk(
    db_path: &str,
    updates: &[AssetSnapshotUpdatePayload],
    snapshot_date: &str,
) -> StorageResult<Vec<AssetPayload>> {
    write_unit::write(db_path, |tx| {
        for update in updates {
            let value_minor = to_minor_units(&update.value)?;
            if value_minor < 0 {
                return Err("Asset value must be zero or positive".to_owned());
            }
            let currency: String = tx
                .query_row(
                    "SELECT currency FROM assets WHERE id = ? AND is_active = 1 AND deleted_on IS NULL",
                    [update.asset_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(sqlite_err)?
                .ok_or_else(|| format!("Active asset not found: {}", update.asset_id))?;
            tx.execute(
                "INSERT INTO asset_snapshots (asset_id, snapshot_date, value_minor, currency, note)
                 VALUES (?, ?, ?, ?, ?)
                 ON CONFLICT(asset_id, snapshot_date) DO UPDATE SET value_minor = excluded.value_minor, currency = excluded.currency, note = excluded.note",
                params![update.asset_id, snapshot_date, value_minor, currency, update.note.trim()],
            ).map_err(sqlite_err)?;
        }
        Ok(())
    })?;
    let conn = crate::open_ledger(db_path).map_err(sqlite_err)?;
    updates
        .iter()
        .map(|update| asset_from_conn(&conn, update.asset_id))
        .collect()
}

/// One change of one asset that is not deleted.
fn change_asset(
    db_path: &str,
    asset_id: i64,
    sql: &str,
    values: impl rusqlite::Params,
) -> StorageResult<()> {
    write_unit::write(db_path, |tx| {
        if tx.execute(sql, values).map_err(sqlite_err)? == 0 {
            return Err(format!("Asset not found: {asset_id}"));
        }
        Ok(())
    })?;
    Ok(())
}

/// The asset counts again, in every month.
pub fn asset_activate(db_path: &str, asset_id: i64) -> StorageResult<AssetPayload> {
    change_asset(
        db_path,
        asset_id,
        "UPDATE assets SET is_active = 1, deactivated_on = NULL WHERE id = ? AND deleted_on IS NULL",
        [asset_id],
    )?;
    let conn = crate::open_ledger(db_path).map_err(sqlite_err)?;
    asset_from_conn(&conn, asset_id)
}

/// The asset counts only in the months before that of `day`. One that is already inactive keeps
/// its first day.
pub fn asset_deactivate(db_path: &str, asset_id: i64, day: &str) -> StorageResult<AssetPayload> {
    crate::dates::validate_ymd_date(day)?;
    change_asset(
        db_path,
        asset_id,
        "UPDATE assets SET deactivated_on = CASE WHEN is_active = 1 THEN ?1 ELSE deactivated_on END,
             is_active = 0
         WHERE id = ?2 AND deleted_on IS NULL",
        params![day, asset_id],
    )?;
    let conn = crate::open_ledger(db_path).map_err(sqlite_err)?;
    asset_from_conn(&conn, asset_id)
}

/// Takes the asset away from the lists, the totals and the goals, and keeps its row and its
/// snapshots: the capital of the months before that of `day` still counts it. To peers it is an
/// edit of the asset, so a value added there meanwhile keeps its asset too.
pub fn asset_delete(db_path: &str, asset_id: i64, day: &str) -> StorageResult<()> {
    crate::dates::validate_ymd_date(day)?;
    change_asset(
        db_path,
        asset_id,
        "UPDATE assets SET deleted_on = ? WHERE id = ? AND deleted_on IS NULL",
        params![day, asset_id],
    )
}

/// Removes the asset with its snapshots, from the capital of past months too: for one made by
/// mistake. Each row leaves its own tombstone for sync, the snapshots first, so that a peer
/// never sees them without their asset.
pub fn asset_erase(db_path: &str, asset_id: i64) -> StorageResult<()> {
    write_unit::write(db_path, |tx| {
        for table in ["asset_snapshots", "goal_sources"] {
            tx.execute(&format!("DELETE FROM {table} WHERE asset_id = ?"), [asset_id])
                .map_err(sqlite_err)?;
        }
        if tx
            .execute("DELETE FROM assets WHERE id = ?", [asset_id])
            .map_err(sqlite_err)?
            == 0
        {
            return Err(format!("Asset not found: {asset_id}"));
        }
        Ok(())
    })?;
    Ok(())
}

pub fn goal_rows(db_path: &str) -> StorageResult<Vec<GoalPayload>> {
    with_cached_read_connection(db_path, |conn| {
        let mut money = goal_money_rows(conn)?;
        let mut stmt = conn.prepare(
            "SELECT id, title, target_amount_minor, currency, target_date, is_completed, created_at, note
             FROM goals ORDER BY is_completed ASC, target_date IS NULL ASC, target_date ASC, id ASC"
        ).map_err(sqlite_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(GoalPayload {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    target_amount_minor: row.get(2)?,
                    currency: row.get(3)?,
                    target_date: row.get(4)?,
                    is_completed: row.get(5)?,
                    created_at: row.get(6)?,
                    note: row.get(7)?,
                    current_amount_minor: 0,
                    asset_ids: Vec::new(),
                    money: money.remove(&row.get(0)?),
                })
            })
            .map_err(sqlite_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
    })
}

fn goal_money_rows(conn: &Connection) -> StorageResult<HashMap<i64, GoalMoney>> {
    // A ledger that is only read is not brought up to date.
    if !crate::table_has_column(conn, "goal_sources", "goal_id")? {
        return Ok(HashMap::new());
    }
    let mut stmt = conn
        .prepare("SELECT goal_id, wallet_id, asset_id FROM goal_sources ORDER BY wallet_id, asset_id")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get(1)?, row.get(2)?)))
        .map_err(sqlite_err)?;
    let mut money: HashMap<i64, GoalMoney> = HashMap::new();
    for row in rows {
        let (goal, wallet, asset): (i64, Option<i64>, Option<i64>) = row.map_err(sqlite_err)?;
        let chosen = money.entry(goal).or_default();
        chosen.wallet_ids.extend(wallet);
        chosen.asset_ids.extend(asset);
    }
    Ok(money)
}

/// Writes only what changed: every row written or removed is an edit of the goal for sync.
fn write_goal_money(
    tx: &rusqlite::Transaction<'_>,
    goal_id: i64,
    money: Option<&GoalMoney>,
) -> StorageResult<()> {
    type Source = (Option<i64>, Option<i64>);
    let mut wanted: BTreeSet<Source> = BTreeSet::new();
    if let Some(money) = money {
        wanted.insert((None, None));
        for (table, ids) in [("wallets", &money.wallet_ids), ("assets", &money.asset_ids)] {
            for id in ids {
                let known: bool = tx
                    .query_row(
                        &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?)"),
                        [id],
                        |row| row.get(0),
                    )
                    .map_err(sqlite_err)?;
                if !known {
                    return Err(if table == "wallets" {
                        format!("Wallet not found: {id}")
                    } else {
                        format!("Asset not found: {id}")
                    });
                }
                wanted.insert(if table == "wallets" { (Some(*id), None) } else { (None, Some(*id)) });
            }
        }
    }
    let stored: BTreeSet<Source> = tx
        .prepare("SELECT wallet_id, asset_id FROM goal_sources WHERE goal_id = ?")
        .map_err(sqlite_err)?
        .query_map([goal_id], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(sqlite_err)?
        .collect::<Result<_, _>>()
        .map_err(sqlite_err)?;
    for (wallet, asset) in stored.difference(&wanted) {
        tx.execute(
            "DELETE FROM goal_sources WHERE goal_id = ? AND wallet_id IS ? AND asset_id IS ?",
            params![goal_id, wallet, asset],
        )
        .map_err(sqlite_err)?;
    }
    for (wallet, asset) in wanted.difference(&stored) {
        tx.execute(
            "INSERT INTO goal_sources (goal_id, wallet_id, asset_id) VALUES (?, ?, ?)",
            params![goal_id, wallet, asset],
        )
        .map_err(sqlite_err)?;
    }
    Ok(())
}

/// The target in minor units and the currency as they are stored.
fn checked_goal(draft: &GoalDraft<'_>) -> StorageResult<(i64, String)> {
    let target_minor = to_minor_units(draft.target_amount)?;
    if draft.title.trim().is_empty() || target_minor <= 0 {
        return Err("Goal title and positive target amount are required".to_owned());
    }
    let normalized = draft.currency.trim().to_uppercase();
    if normalized.len() != 3 || !normalized.chars().all(|value| value.is_ascii_uppercase()) {
        return Err("Invalid goal currency".to_owned());
    }
    Ok((target_minor, normalized))
}

fn goal_by_id(db_path: &str, id: i64) -> StorageResult<GoalPayload> {
    goal_rows(db_path)?
        .into_iter()
        .find(|row| row.id == id)
        .ok_or_else(|| format!("Goal not found: {id}"))
}

/// A goal that counts all the money in its currency.
pub fn goal_create(
    db_path: &str,
    title: &str,
    target_amount: &str,
    currency: &str,
    target_date: Option<&str>,
    note: &str,
    created_at: &str,
) -> StorageResult<GoalPayload> {
    goal_add(
        db_path,
        &GoalDraft { title, target_amount, currency, target_date, note, money: None },
        created_at,
    )
}

pub fn goal_add(db_path: &str, draft: &GoalDraft<'_>, created_at: &str) -> StorageResult<GoalPayload> {
    let (target_minor, currency) = checked_goal(draft)?;
    let id = write_unit::write(db_path, |tx| {
        tx.execute("INSERT INTO goals (title, target_amount_minor, currency, target_date, created_at, note) VALUES (?, ?, ?, ?, ?, ?)", params![draft.title.trim(), target_minor, currency, draft.target_date, created_at, draft.note.trim()]).map_err(sqlite_err)?;
        let id = tx.last_insert_rowid();
        write_goal_money(tx, id, draft.money)?;
        Ok(id)
    })?
    .value;
    goal_by_id(db_path, id)
}

pub fn goal_update(db_path: &str, goal_id: i64, draft: &GoalDraft<'_>) -> StorageResult<GoalPayload> {
    let (target_minor, currency) = checked_goal(draft)?;
    write_unit::write(db_path, |tx| {
        if tx
            .execute(
                "UPDATE goals SET title = ?, target_amount_minor = ?, currency = ?, target_date = ?, note = ?
                 WHERE id = ?",
                params![draft.title.trim(), target_minor, currency, draft.target_date, draft.note.trim(), goal_id],
            )
            .map_err(sqlite_err)?
            == 0
        {
            return Err(format!("Goal not found: {goal_id}"));
        }
        write_goal_money(tx, goal_id, draft.money)
    })?;
    goal_by_id(db_path, goal_id)
}

/// The money of a goal at today's rates.
struct CountedMoney {
    minor: i64,
    asset_ids: Vec<i64>,
    /// The part that needed a rate, for the currencies that have none.
    converted: CurrentTotal,
}

fn count_goal_money(
    rates: &CurrentRates,
    wallets: &[crate::wallets::WalletCurrentBalance],
    active_assets: &[&AssetPayload],
    currency: &str,
    money: Option<&GoalMoney>,
) -> CountedMoney {
    // Money in the goal's own currency needs no rate; the rest does.
    let mut own = 0;
    let mut other = CurrentTotal::default();
    for wallet in wallets.iter().filter(|wallet| match money {
        Some(money) => money.wallet_ids.contains(&wallet.id),
        None => wallet.currency == currency,
    }) {
        if wallet.currency == currency {
            own += wallet.own_minor;
            other.add(&wallet.other);
        } else {
            other.add(&wallet.total);
        }
    }
    let mut asset_ids = Vec::new();
    for asset in active_assets.iter().filter(|asset| match money {
        Some(money) => money.asset_ids.contains(&asset.id),
        None => asset.currency == currency,
    }) {
        asset_ids.push(asset.id);
        if asset.currency == currency {
            own += asset.current_value_minor;
        } else {
            other.add(&rates.convert(asset.current_value_minor, &asset.currency));
        }
    }
    let converted = rates.convert_back(&other, currency);
    CountedMoney { minor: own + converted.minor(), asset_ids, converted }
}

/// What a goal in `currency` would count now, before it is saved.
pub fn goal_amount(
    db_path: &str,
    currency: &str,
    money: Option<&GoalMoney>,
) -> StorageResult<GoalAmount> {
    let currency = currency.trim().to_uppercase();
    let rates = CurrentRates::load(db_path)?;
    let wallets = crate::wallets::wallet_current_balances(db_path, &rates)?;
    let assets = asset_rows(db_path, true)?;
    let counted = count_goal_money(&rates, &wallets, &assets.iter().collect::<Vec<_>>(), &currency, money);
    Ok(GoalAmount {
        amount_minor: counted.minor,
        missing_rates: counted.converted.missing_rates(),
    })
}

pub fn goal_set_completed(db_path: &str, goal_id: i64, completed: bool) -> StorageResult<()> {
    write_unit::write(db_path, |tx| {
        if tx
            .execute(
                "UPDATE goals SET is_completed = ? WHERE id = ?",
                params![completed, goal_id],
            )
            .map_err(sqlite_err)?
            == 0
        {
            return Err(format!("Goal not found: {goal_id}"));
        }
        Ok(())
    })?;
    Ok(())
}

pub fn goal_delete(db_path: &str, goal_id: i64) -> StorageResult<()> {
    write_unit::write(db_path, |tx| {
        tx.execute("DELETE FROM goal_sources WHERE goal_id = ?", [goal_id])
            .map_err(sqlite_err)?;
        if tx
            .execute("DELETE FROM goals WHERE id = ?", [goal_id])
            .map_err(sqlite_err)?
            == 0
        {
            return Err(format!("Goal not found: {goal_id}"));
        }
        Ok(())
    })?;
    Ok(())
}

fn wallet_total_base(
    db_path: &str,
    rates: &CurrentRates,
    up_to_date: Option<&str>,
) -> StorageResult<CurrentTotal> {
    let mut total = CurrentTotal::default();
    if up_to_date.is_none() {
        for wallet in crate::wallets::wallet_current_balances(db_path, rates)? {
            total.add(&wallet.total);
        }
        return Ok(total);
    }

    // Records count at their operation rate (`amount_base`); the opening balance at the
    // current rate, as the current balance does.
    for row in crate::wallet_balance_rows(db_path, up_to_date)? {
        total.add(&rates.convert(row.3, &row.2));
        total.add(&CurrentTotal::base(row.4));
    }
    Ok(total)
}

/// Capital of the assets in a past month. An asset that has since been deleted or deactivated
/// is left out without a word when its currency has no rate any more: nobody keeps the rate of
/// a currency that is not in use.
fn asset_total_base_at(
    db_path: &str,
    rates: &CurrentRates,
    up_to_date: &str,
) -> StorageResult<CurrentTotal> {
    with_cached_read_connection(db_path, |conn| {
        let mut stmt = conn
            .prepare(
                "SELECT snapshot.value_minor, snapshot.currency,
                    asset.is_active = 1 AND asset.deleted_on IS NULL
             FROM assets AS asset JOIN asset_snapshots AS snapshot ON snapshot.asset_id = asset.id
             WHERE (asset.is_active = 1 OR ?1 < asset.deactivated_on)
             AND (asset.deleted_on IS NULL OR ?1 < asset.deleted_on)
             AND snapshot.id = (
                 SELECT previous.id FROM asset_snapshots AS previous
                 WHERE previous.asset_id = snapshot.asset_id AND previous.snapshot_date <= ?1
                 ORDER BY previous.snapshot_date DESC, previous.id DESC LIMIT 1
             )",
            )
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map([up_to_date], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, bool>(2)?))
            })
            .map_err(sqlite_err)?;
        let mut sum = CurrentTotal::default();
        for row in rows {
            let (minor, currency, still_counts) = row.map_err(sqlite_err)?;
            let amount = rates.convert(minor, &currency);
            if still_counts || !amount.incomplete() {
                sum.add(&amount);
            }
        }
        Ok(sum)
    })
}

fn current_asset_total_base(
    db_path: &str,
    rates: &CurrentRates,
) -> StorageResult<CurrentTotal> {
    let mut sum = CurrentTotal::default();
    for asset in asset_rows(db_path, true)? {
        sum.add(&rates.convert(asset.current_value_minor, &asset.currency));
    }
    Ok(sum)
}

fn net_worth_base_at(
    db_path: &str,
    rates: &CurrentRates,
    up_to_date: Option<&str>,
) -> StorageResult<CurrentTotal> {
    let mut total = wallet_total_base(db_path, rates, up_to_date)?;
    total.add(&match up_to_date {
        Some(date) => asset_total_base_at(db_path, rates, date)?,
        None => current_asset_total_base(db_path, rates)?,
    });
    Ok(total)
}

fn capital_points(
    db_path: &str,
    rates: &CurrentRates,
    missing: &mut MissingRates,
) -> StorageResult<Vec<CapitalPointPayload>> {
    let months = with_cached_read_connection(db_path, |conn| {
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT month FROM (
                    SELECT substr(snapshot_date, 1, 7) AS month FROM asset_snapshots
                    UNION
                    SELECT substr(date, 1, 7) AS month FROM records
                ) WHERE month IS NOT NULL ORDER BY month",
            )
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(sqlite_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
    })?;

    let current_date = crate::current_local_date();
    let current_month = format!("{:04}-{:02}", current_date.0, current_date.1);
    let months = if months.is_empty() {
        vec![current_month]
    } else if months.iter().any(|month| month == &current_month) {
        months
    } else {
        months
            .into_iter()
            .chain(std::iter::once(current_month))
            .collect()
    };

    months
        .into_iter()
        .map(|month| {
            let month_end = format!("{month}-31");
            let total = net_worth_base_at(db_path, rates, Some(&month_end))?;
            missing.note(&total);
            Ok(CapitalPointPayload {
                month,
                balance_base: total.minor(),
            })
        })
        .collect()
}

pub fn dashboard_payload(db_path: &str) -> StorageResult<DashboardPayload> {
    let base_currency = crate::base_currency_code(db_path)?;
    let rates = CurrentRates::load(db_path)?;
    let assets = asset_rows(db_path, false)?;
    let active_assets: Vec<_> = assets.iter().filter(|asset| asset.is_active).collect();
    let total_assets_base = current_asset_total_base(db_path, &rates)?.minor();
    let mut breakdown = Vec::new();
    for category in ["bank", "crypto", "cash", "other"] {
        let rows: Vec<_> = active_assets
            .iter()
            .filter(|asset| asset.category == category)
            .collect();
        let mut amount = CurrentTotal::default();
        for asset in &rows {
            amount.add(&rates.convert(asset.current_value_minor, &asset.currency));
        }
        if !rows.is_empty() {
            breakdown.push(AssetBreakdownPayload {
                label: category.to_owned(),
                amount_base: amount.minor(),
                asset_count: rows.len() as i64,
                color: category_color(category),
            });
        }
    }
    let mut missing = MissingRates::default();
    let wallets = crate::wallets::wallet_current_balances(db_path, &rates)?;
    let mut goals = goal_rows(db_path)?;
    for goal in &mut goals {
        let counted =
            count_goal_money(&rates, &wallets, &active_assets, &goal.currency, goal.money.as_ref());
        goal.current_amount_minor = counted.minor;
        goal.asset_ids = counted.asset_ids;
        missing.note(&counted.converted);
    }
    // A goal with enough money is reached, also before anybody presses "Complete".
    let completed_goal_count = goals
        .iter()
        .filter(|goal| goal.is_completed || goal.current_amount_minor >= goal.target_amount_minor)
        .count() as i64;
    let net_worth = net_worth_base_at(db_path, &rates, None)?;
    missing.note(&net_worth);
    let capital = capital_points(db_path, &rates, &mut missing)?;
    Ok(DashboardPayload {
        base_currency,
        missing_rates: missing.into_list(),
        net_worth_base: net_worth.minor(),
        total_assets_base,
        active_asset_count: active_assets.len() as i64,
        total_asset_count: assets.len() as i64,
        completed_goal_count,
        total_goal_count: goals.len() as i64,
        capital,
        asset_breakdown: breakdown,
        assets,
        goals,
        wallets: crate::wallets::current_balance_rows(db_path, wallets)?,
    })
}

#[cfg(test)]
mod tests {
    use crate::test_support::temp_test_path;
    use crate::{
        AssetSnapshotUpdatePayload, CurrencyRatePayload, DashboardPayload,
        StandaloneRecordCreatePayload,
        WalletCreatePayload, asset_add_snapshot, asset_add_snapshots_bulk, asset_create,
        GoalAmount, GoalDraft, GoalMoney, goal_add, goal_amount, goal_update,
        asset_activate, asset_deactivate, asset_delete, asset_erase, asset_update, create_standalone_record, create_wallet, dashboard_payload, goal_create, goal_delete,
        goal_set_completed, initialize_database, set_system_wallet_details, upsert_currency_rate,
    };

    fn test_db_path() -> String {
        temp_test_path("ledgera_dashboard", "db")
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn dashboard_uses_latest_asset_snapshot_and_builds_capital_history() {
        let db_path = test_db_path();
        initialize_database(&db_path).expect("database initialization");
        let asset = asset_create(&db_path, "Reserve", "bank", "KZT", "1000", "2026-01-01", "")
            .expect("asset creation");
        asset_add_snapshot(&db_path, asset.id, "1250", "2026-02-01", "").expect("asset snapshot");

        let snapshot = dashboard_payload(&db_path).expect("dashboard snapshot");

        assert_eq!(snapshot.total_assets_base, 125000);
        assert_eq!(snapshot.net_worth_base, 125000);
        assert_eq!(snapshot.assets[0].current_value_minor, 125000);
        assert!(snapshot.capital.len() >= 2);
        assert_eq!(snapshot.capital[0].month, "2026-01");
        assert_eq!(snapshot.capital[0].balance_base, 100000);
        assert_eq!(snapshot.capital[1].month, "2026-02");
        assert_eq!(snapshot.capital[1].balance_base, 125000);

        let goal = goal_create(
            &db_path,
            "Emergency fund",
            "5000",
            "KZT",
            None,
            "",
            "2026-01-01",
        )
        .expect("goal creation");
        asset_create(&db_path, "Broker", "bank", "USD", "10", "2026-01-01", "")
            .expect("asset in another currency");
        let counted = dashboard_payload(&db_path).unwrap().goals.remove(0);
        assert_eq!(counted.current_amount_minor, 125000);
        assert_eq!(counted.asset_ids, [asset.id]);
        asset_deactivate(&db_path, asset.id, "2026-03-01").expect("asset deactivation");
        let left = dashboard_payload(&db_path).unwrap().goals.remove(0);
        assert_eq!((left.current_amount_minor, left.asset_ids), (0, Vec::new()));
        goal_set_completed(&db_path, goal.id, true).expect("goal completion");
        assert_eq!(dashboard_payload(&db_path).unwrap().completed_goal_count, 1);
        asset_activate(&db_path, asset.id).expect("asset activation");
        for target in ["1250", "1250.01"] {
            goal_create(&db_path, "Trip", target, "KZT", None, "", "2026-01-01").expect("goal");
        }
        let reached = dashboard_payload(&db_path).unwrap();
        assert_eq!((reached.completed_goal_count, reached.total_goal_count), (2, 3));
        for goal in reached.goals.iter().filter(|other| other.id != goal.id) {
            goal_delete(&db_path, goal.id).expect("goal deletion");
        }
        goal_delete(&db_path, goal.id).expect("goal deletion");
        assert_eq!(dashboard_payload(&db_path).unwrap().total_goal_count, 0);

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn an_edit_on_an_earlier_day_does_not_turn_a_newer_value_into_another_currency() {
        let db_path = test_db_path();
        initialize_database(&db_path).expect("database initialization");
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
        .unwrap();
        let id = asset_create(&db_path, "Deposit", "bank", "KZT", "100000", "2026-03-10", "").unwrap().id;
        let edit = |currency: &str, value: &str, day: &str| {
            asset_update(&db_path, id, "Deposit", "bank", currency, value, day, "")
        };
        let worth = || dashboard_payload(&db_path).unwrap().net_worth_base;

        // 200 dollars on the first of March, and 100 000 tenge on the tenth.
        assert_eq!(
            edit("USD", "200", "2026-03-01"),
            Err("Asset has a newer value: change its currency on that date or later".to_owned()),
            "net worth {}",
            worth()
        );
        assert_eq!(worth(), 10_000_000);
        // A value of the past needs no other currency.
        edit("KZT", "90000", "2026-03-01").unwrap();
        assert_eq!(worth(), 10_000_000);
        edit("USD", "200", "2026-03-10").unwrap();
        assert_eq!(worth(), 10_000_000);
        // The day was in tenge; typed over in the table, it is in dollars.
        asset_add_snapshot(&db_path, id, "180", "2026-03-01", "").unwrap();
        edit("USD", "200", "2026-04-10").unwrap();
        assert_eq!(balance_of(&dashboard_payload(&db_path).unwrap(), "2026-03"), 10_000_000);
        let past: String = crate::open_ledger(&db_path)
            .unwrap()
            .query_row(
                "SELECT currency FROM asset_snapshots WHERE snapshot_date = '2026-03-01'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(past, "USD");

        let _ = std::fs::remove_file(db_path);
    }

    fn today() -> String {
        let today = crate::current_local_date();
        format!("{:04}-{:02}-{:02}", today.0, today.1, today.2)
    }

    fn balance_of(snapshot: &DashboardPayload, month: &str) -> i64 {
        snapshot.capital.iter().find(|point| point.month == month).expect("month").balance_base
    }

    #[test]
    fn a_deleted_asset_stays_in_the_capital_of_past_months_only() {
        let db_path = test_db_path();
        initialize_database(&db_path).expect("database initialization");
        let create = |name: &str, value: &str| {
            asset_create(&db_path, name, "bank", "KZT", value, "2026-01-01", "").expect("asset creation")
        };
        let gone = create("Broker", "1000");
        let kept = create("Reserve", "300");
        asset_add_snapshot(&db_path, gone.id, "1250", "2026-02-01", "").expect("asset snapshot");
        goal_create(&db_path, "Emergency fund", "5000", "KZT", None, "", "2026-01-01").expect("goal creation");

        asset_delete(&db_path, gone.id, &today()).expect("asset deletion");

        let snapshot = dashboard_payload(&db_path).unwrap();
        assert_eq!(snapshot.assets.iter().map(|asset| asset.id).collect::<Vec<_>>(), [kept.id]);
        assert_eq!((snapshot.active_asset_count, snapshot.total_asset_count), (1, 1));
        assert_eq!(snapshot.net_worth_base, 30000);
        assert_eq!(snapshot.goals[0].current_amount_minor, 30000);
        assert_eq!(balance_of(&snapshot, "2026-01"), 130000);
        assert_eq!(balance_of(&snapshot, "2026-02"), 155000);
        assert_eq!(snapshot.capital.last().unwrap().balance_base, 30000, "this month is without it");

        assert!(asset_delete(&db_path, gone.id, &today()).is_err());
        assert!(asset_activate(&db_path, gone.id).is_err());
        assert!(asset_add_snapshot(&db_path, gone.id, "1", "2026-03-01", "").is_err());
        assert!(asset_update(&db_path, gone.id, "X", "bank", "KZT", "1", "2026-03-01", "").is_err());

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn a_deactivated_asset_stays_in_the_capital_of_past_months_only() {
        let db_path = test_db_path();
        initialize_database(&db_path).expect("database initialization");
        let asset = asset_create(&db_path, "Broker", "bank", "KZT", "1000", "2026-01-01", "").unwrap();
        let active = dashboard_payload(&db_path).unwrap();

        asset_deactivate(&db_path, asset.id, &today()).expect("deactivation");
        let snapshot = dashboard_payload(&db_path).unwrap();
        assert_eq!((snapshot.active_asset_count, snapshot.total_asset_count), (0, 1));
        assert_eq!((snapshot.net_worth_base, snapshot.total_assets_base), (0, 0));
        assert_eq!(balance_of(&snapshot, "2026-01"), 100000);
        assert_eq!(snapshot.capital.last().unwrap().balance_base, 0, "this month is without it");

        // Once more on a later day: the first day counts.
        let conn = crate::open_ledger(&db_path).unwrap();
        conn.execute("UPDATE assets SET deactivated_on = '2026-02-10'", []).unwrap();
        asset_deactivate(&db_path, asset.id, &today()).expect("deactivation again");
        let kept: String = conn
            .query_row("SELECT deactivated_on FROM assets", [], |row| row.get(0))
            .unwrap();
        assert_eq!(kept, "2026-02-10");

        asset_activate(&db_path, asset.id).expect("activation");
        assert_eq!(dashboard_payload(&db_path).unwrap().capital, active.capital);

        // Deactivated by a build that kept no date: in no month, as it was there.
        conn.execute("UPDATE assets SET is_active = 0, deactivated_on = NULL", []).unwrap();
        assert_eq!(balance_of(&dashboard_payload(&db_path).unwrap(), "2026-01"), 0);

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn an_asset_stops_counting_from_the_chosen_month() {
        let db_path = test_db_path();
        initialize_database(&db_path).expect("database initialization");
        let create = |name: &str| {
            let asset = asset_create(&db_path, name, "bank", "KZT", "1000", "2026-01-01", "").unwrap();
            for day in ["2026-02-01", "2026-03-01"] {
                asset_add_snapshot(&db_path, asset.id, "1000", day, "").unwrap();
            }
            asset.id
        };
        let months = || {
            let snapshot = dashboard_payload(&db_path).unwrap();
            ["2026-01", "2026-02", "2026-03"].map(|month| balance_of(&snapshot, month))
        };
        let (sold, paused) = (create("Sold"), create("Paused"));
        asset_delete(&db_path, sold, "2026-02-15").expect("asset deletion");
        assert_eq!(months(), [200000, 100000, 100000]);
        asset_deactivate(&db_path, paused, "2026-03-31").expect("deactivation");
        assert_eq!(months(), [200000, 100000, 0]);

        let kept = create("Kept");
        for day in ["2999-01-01", "2026-02-30", ""] {
            assert!(asset_delete(&db_path, kept, day).is_err(), "{day}");
            assert!(asset_deactivate(&db_path, kept, day).is_err(), "{day}");
        }

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn an_erased_asset_leaves_the_past_months_too() {
        let db_path = test_db_path();
        initialize_database(&db_path).expect("database initialization");
        let create = |name: &str| {
            asset_create(&db_path, name, "bank", "KZT", "1000", "2026-01-01", "").unwrap().id
        };
        let (mistake, kept) = (create("Mistake"), create("Kept"));
        asset_erase(&db_path, mistake).expect("asset erased");
        let snapshot = dashboard_payload(&db_path).unwrap();
        assert_eq!(snapshot.assets.iter().map(|asset| asset.id).collect::<Vec<_>>(), [kept]);
        assert_eq!(balance_of(&snapshot, "2026-01"), 100000);
        let snapshots: i64 = crate::open_ledger(&db_path)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM asset_snapshots", [], |row| row.get(0))
            .unwrap();
        assert_eq!(snapshots, 1);
        assert!(asset_erase(&db_path, mistake).is_err());

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn a_former_asset_without_a_rate_does_not_stop_the_dashboard() {
        let db_path = test_db_path();
        initialize_database(&db_path).expect("database initialization");
        let rate = upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "500".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "manual".to_owned(),
            },
        )
        .expect("currency rate");
        let create = |name: &str, currency: &str| {
            asset_create(&db_path, name, "bank", currency, "1000", "2026-01-01", "").unwrap().id
        };
        create("Reserve", "KZT");
        let (sold, paused, held) = (create("Sold", "USD"), create("Paused", "USD"), create("Held", "USD"));
        asset_delete(&db_path, sold, &today()).unwrap();
        asset_deactivate(&db_path, paused, &today()).unwrap();
        assert_eq!(balance_of(&dashboard_payload(&db_path).unwrap(), "2026-01"), 150_100_000);

        crate::delete_currency_rate(&db_path, rate.id).unwrap();
        let snapshot = dashboard_payload(&db_path).unwrap();
        assert_eq!(snapshot.missing_rates, ["USD"], "an asset in use needs its rate");

        asset_delete(&db_path, held, &today()).unwrap();
        let snapshot = dashboard_payload(&db_path).unwrap();
        assert_eq!(balance_of(&snapshot, "2026-01"), 100_000);
        assert_eq!(snapshot.net_worth_base, 100_000);
        assert!(snapshot.missing_rates.is_empty());

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn a_goal_counts_only_the_money_chosen_for_it() {
        let db_path = temp_test_path("ledgera-goal-money", "db").to_string_lossy().into_owned();
        initialize_database(&db_path).unwrap();
        for (currency, rate) in [("USD", "500"), ("EUR", "600")] {
            upsert_currency_rate(
                &db_path,
                &CurrencyRatePayload {
                    base_currency: "KZT".to_owned(),
                    currency: currency.to_owned(),
                    rate: rate.to_owned(),
                    effective_date: "2026-01-01".to_owned(),
                    source: "test".to_owned(),
                },
            )
            .unwrap();
        }
        let wallet = |name: &str, currency: &str, balance: &str| {
            let payload = WalletCreatePayload {
                name: name.to_owned(),
                currency: currency.to_owned(),
                initial_balance: balance.to_owned(),
                allow_negative: false,
            };
            create_wallet(&db_path, &payload).unwrap().id
        };
        let flat = wallet("Flat", "KZT", "1000");
        let dollars = wallet("Dollars", "USD", "10");
        let empty = wallet("Empty", "KZT", "0");
        let fund = asset_create(&db_path, "Fund", "bank", "EUR", "5", "2026-01-01", "").unwrap().id;
        let draft = |money| GoalDraft {
            title: "Flat", target_amount: "5000", currency: "KZT", target_date: None, note: "", money,
        };
        let goal = || dashboard_payload(&db_path).unwrap().goals.remove(0);
        let id = goal_add(&db_path, &draft(None), "2026-01-01").unwrap().id;
        assert_eq!((goal().current_amount_minor, goal().money), (100_000, None), "all the money in tenge");

        let chosen = GoalMoney { wallet_ids: vec![flat, dollars], asset_ids: vec![fund] };
        goal_update(&db_path, id, &draft(Some(&chosen))).unwrap();
        assert_eq!(goal().money.as_ref(), Some(&chosen));
        // 1000 KZT + 10 USD + 5 EUR.
        assert_eq!((goal().current_amount_minor, goal().asset_ids), (900_000, vec![fund]));
        assert_eq!(
            goal_amount(&db_path, "kzt", Some(&chosen)).unwrap(),
            GoalAmount { amount_minor: 900_000, missing_rates: vec![] }
        );
        assert_eq!(dashboard_payload(&db_path).unwrap().completed_goal_count, 1);

        let missing = GoalMoney { wallet_ids: vec![99], asset_ids: vec![] };
        assert_eq!(goal_update(&db_path, id, &draft(Some(&missing))).unwrap_err(), "Wallet not found: 99");

        // What was chosen is gone: the goal does not fall back to all the money.
        let leaving = GoalMoney { wallet_ids: vec![empty], asset_ids: vec![fund] };
        goal_update(&db_path, id, &draft(Some(&leaving))).unwrap();
        crate::delete_wallet(&db_path, empty).unwrap();
        asset_erase(&db_path, fund).unwrap();
        assert_eq!((goal().current_amount_minor, goal().money), (0, Some(GoalMoney::default())));
        // Nor when it is edited afterwards.
        let nothing = GoalMoney::default();
        goal_update(&db_path, id, &draft(Some(&nothing))).unwrap();
        assert_eq!(
            (goal().current_amount_minor, goal().money),
            (0, Some(GoalMoney::default()))
        );

        goal_update(&db_path, id, &draft(None)).unwrap();
        assert_eq!((goal().current_amount_minor, goal().money), (100_000, None));
        goal_update(&db_path, id, &draft(Some(&chosen_wallet(flat)))).unwrap();
        goal_delete(&db_path, id).unwrap();
        let left: i64 = crate::open_ledger(&db_path)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM goal_sources", [], |row| row.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }

    fn chosen_wallet(id: i64) -> GoalMoney {
        GoalMoney { wallet_ids: vec![id], asset_ids: vec![] }
    }

    #[test]
    fn the_money_of_a_goal_survives_a_backup() {
        let db_path = temp_test_path("ledgera-goal-money-backup", "db").to_string_lossy().into_owned();
        let backup = temp_test_path("ledgera-goal-money-backup", "json").to_string_lossy().into_owned();
        initialize_database(&db_path).unwrap();
        let money = chosen_wallet(1);
        let draft = GoalDraft {
            title: "Flat", target_amount: "5000", currency: "KZT", target_date: None, note: "", money: Some(&money),
        };
        goal_add(&db_path, &draft, "2026-01-01").unwrap();
        crate::export_full_backup_json(&db_path, &backup).unwrap();
        let other = temp_test_path("ledgera-goal-money-restored", "db").to_string_lossy().into_owned();
        initialize_database(&other).unwrap();
        crate::import_full_backup_json(&other, &backup).unwrap();
        assert_eq!(crate::goal_rows(&other).unwrap()[0].money, Some(money));
    }

    #[test]
    fn a_goal_counts_a_foreign_wallet_in_the_currency_of_the_goal() {
        let db_path = test_db_path();
        initialize_database(&db_path).expect("database initialization");
        let wallet = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "Travel".to_owned(),
                currency: "USD".to_owned(),
                initial_balance: "50".to_owned(),
                allow_negative: false,
            },
        )
        .unwrap();
        let record = |kind: &str, amount: f64, currency: &str, base: f64| {
            rusqlite::Connection::open(&db_path)
                .unwrap()
                .execute(
                    "INSERT INTO records (type, date, wallet_id, amount_original, amount_original_minor, currency,
                        rate_at_operation, amount_base, amount_base_minor, category)
                     VALUES (?1, '2026-01-02', ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'Test')",
                    rusqlite::params![
                        kind, wallet.id, amount, (amount * 100.0) as i64, currency, base / amount, base,
                        (base * 100.0) as i64
                    ],
                )
                .unwrap();
            crate::storage_clear_read_connection_cache();
        };
        goal_create(&db_path, "Trip", "1000", "USD", None, "", "2026-01-01").unwrap();
        let goal = || {
            let snapshot = dashboard_payload(&db_path).unwrap();
            (snapshot.goals[0].current_amount_minor, snapshot.missing_rates)
        };

        record("income", 10.0, "USD", 5000.0);
        record("expense", 4.0, "USD", 2000.0);
        assert_eq!(goal(), (5600, vec!["USD".to_owned()]), "dollars of a goal in dollars need no rate");

        record("income", 1000.0, "KZT", 1000.0);
        assert_eq!(goal().0, 5600, "tenge without a rate are left out");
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
        .unwrap();
        assert_eq!(goal(), (5800, Vec::new()));

        let _ = std::fs::remove_file(db_path);
    }

    /// As a sync leaves it on a device that never had the currency.
    #[test]
    fn assets_and_wallets_without_a_rate_are_listed_and_named() {
        let db_path = test_db_path();
        initialize_database(&db_path).expect("database initialization");
        for (name, currency) in [("Reserve", "KZT"), ("Broker", "USD")] {
            asset_create(&db_path, name, "bank", currency, "1000", "2026-01-01", "").unwrap();
        }
        create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "Travel".to_owned(),
                currency: "EUR".to_owned(),
                initial_balance: "50".to_owned(),
                allow_negative: false,
            },
        )
        .unwrap();
        let snapshot = dashboard_payload(&db_path).unwrap();
        assert_eq!(snapshot.assets.len(), 2);
        assert_eq!(snapshot.missing_rates, ["EUR", "USD"]);
        assert_eq!((snapshot.net_worth_base, snapshot.total_assets_base), (100_000, 100_000));

        for (currency, rate) in [("USD", "500"), ("EUR", "600")] {
            upsert_currency_rate(
                &db_path,
                &CurrencyRatePayload {
                    base_currency: "KZT".to_owned(),
                    currency: currency.to_owned(),
                    rate: rate.to_owned(),
                    effective_date: "2026-01-01".to_owned(),
                    source: "manual".to_owned(),
                },
            )
            .unwrap();
        }
        let snapshot = dashboard_payload(&db_path).unwrap();
        assert!(snapshot.missing_rates.is_empty());
        assert_eq!(snapshot.net_worth_base, 100_000 + 50_000_000 + 3_000_000);

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn deleting_a_deactivated_asset_moves_no_figure() {
        let db_path = test_db_path();
        initialize_database(&db_path).expect("database initialization");
        let asset = asset_create(&db_path, "Broker", "bank", "KZT", "1000", "2026-01-01", "").unwrap();
        asset_deactivate(&db_path, asset.id, &today()).expect("deactivation");
        let before = dashboard_payload(&db_path).unwrap();

        asset_delete(&db_path, asset.id, &today()).expect("asset deletion");

        let after = dashboard_payload(&db_path).unwrap();
        assert!(after.assets.is_empty());
        assert_eq!(after.capital, before.capital);
        assert_eq!(balance_of(&after, "2026-01"), 100000);
        assert_eq!(after.net_worth_base, before.net_worth_base);

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn a_ledger_of_an_earlier_build_gets_the_columns() {
        let db_path = test_db_path();
        initialize_database(&db_path).expect("database initialization");
        crate::open_ledger(&db_path)
            .unwrap()
            .execute_batch(
                "ALTER TABLE assets DROP COLUMN deleted_on;
                 ALTER TABLE assets DROP COLUMN deactivated_on;",
            )
            .unwrap();
        initialize_database(&db_path).expect("update of the schema");
        let asset = asset_create(&db_path, "Broker", "bank", "KZT", "1000", "2026-01-01", "").unwrap();
        asset_delete(&db_path, asset.id, &today()).expect("asset deletion");
        assert!(dashboard_payload(&db_path).unwrap().assets.is_empty());

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn bulk_asset_snapshots_are_atomic() {
        let db_path = test_db_path();
        initialize_database(&db_path).expect("database initialization");
        let asset = asset_create(&db_path, "Reserve", "bank", "KZT", "1000", "2026-01-01", "")
            .expect("asset creation");
        let result = asset_add_snapshots_bulk(
            &db_path,
            &[
                AssetSnapshotUpdatePayload {
                    asset_id: asset.id,
                    value: "2000".to_owned(),
                    note: "".to_owned(),
                },
                AssetSnapshotUpdatePayload {
                    asset_id: -1,
                    value: "3000".to_owned(),
                    note: "".to_owned(),
                },
            ],
            "2026-02-01",
        );
        assert!(result.is_err());
        let snapshot = dashboard_payload(&db_path).expect("dashboard snapshot");
        assert_eq!(snapshot.assets[0].current_value_minor, 100000);
        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn net_worth_does_not_reapply_currency_rate_to_base_record_delta() {
        let db_path = test_db_path();
        initialize_database(&db_path).expect("database initialization");
        upsert_currency_rate(
            &db_path,
            &CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: "457.43".to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "test".to_owned(),
            },
        )
        .expect("currency rate");
        let wallet = create_wallet(
            &db_path,
            &WalletCreatePayload {
                name: "USD wallet".to_owned(),
                currency: "USD".to_owned(),
                initial_balance: "18.01".to_owned(),
                allow_negative: false,
            },
        )
        .expect("wallet creation");
        create_standalone_record(
            &db_path,
            &StandaloneRecordCreatePayload {
                record_type: "income".to_owned(),
                date: "2026-01-01".to_owned(),
                wallet_id: wallet.id,
                amount_original: "2988".to_owned(),
                currency: "KZT".to_owned(),
                rate_at_operation: "1".to_owned(),
                amount_base: "2988".to_owned(),
                category: "Income".to_owned(),
                note: "base-currency delta".to_owned(),
                tags: vec![],
            },
        )
        .expect("record creation");

        let snapshot = dashboard_payload(&db_path).expect("dashboard snapshot");
        assert_eq!(snapshot.net_worth_base, 1122631);

        let _ = std::fs::remove_file(db_path);
    }

    #[test]
    fn new_database_with_system_wallet_balance_counts_it_in_net_worth() {
        let db_path = test_db_path();
        initialize_database(&db_path).expect("database initialization");
        let empty = dashboard_payload(&db_path).expect("empty dashboard");
        assert_eq!(empty.total_assets_base, 0);
        assert_eq!(empty.net_worth_base, 0);

        set_system_wallet_details(&db_path, "Main Wallet", "150000").expect("initial balance");

        let snapshot = dashboard_payload(&db_path).expect("dashboard snapshot");
        assert_eq!(snapshot.net_worth_base, 15000000);
        assert_eq!(snapshot.total_assets_base, 0);
        assert_eq!(
            snapshot.capital.last().map(|p| p.balance_base),
            Some(15000000)
        );

        let _ = std::fs::remove_file(db_path);
    }
}
