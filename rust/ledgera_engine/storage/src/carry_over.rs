//! Beginning a ledger with what another one holds now.
//!
//! The wallets come with their balances as opening balances, each in its own
//! currency, together with the rates to count them in the new base currency and,
//! when asked, the tags. The history stays behind: the other ledger is read only.

use rusqlite::{Connection, params};

use crate::currency_refresh::divide_decimal_text;
use crate::ledger_identity::{read, write};
use crate::wallets::wallet_native_balance_minor_in_tx;
use crate::write_unit::{self, Setup, WriteTx};
use crate::{
    StorageResult, WalletRow, base_currency_code_in_conn, complete_initial_setup,
    current_local_date, ensure_currency_refresh_schema, open_ledger, quantize_money_text,
    resolve_currency_rate_in_tx, sqlite_err, to_minor_units, validate_currency_code,
    wallet_list_rows,
};

/// Up to this id the tags came along and stay without operations.
const CARRIED_TAGS_KEY: &str = "carried_tags";
/// Only a snapshot, not a rate set by hand: the next refresh takes its place.
const CARRIED_RATES: &str = "carried_over";

/// What a wallet of the old ledger would begin with in a new one.
#[derive(Debug, Clone, PartialEq)]
pub struct WalletOffer {
    pub wallet: WalletRow,
    /// In minor units of the wallet's currency, below zero too; `None` when a
    /// rate to count it is missing.
    pub balance: Option<i64>,
    /// Operations in other currencies were turned into the wallet's one at its current rate. A
    /// wallet in the base currency has them at their own rates, which is exact.
    pub approximate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarriedWallet {
    pub wallet_id: i64,
    /// In the wallet's currency, zero or more.
    pub balance: String,
}

/// `base_units` of the new base currency are worth `currency_units` of `currency`.
/// Two numbers because a person knows "1 EUR = 550 KZT", not its inverse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarriedRate {
    pub currency: String,
    pub base_units: String,
    pub currency_units: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarryOver {
    pub base_currency: String,
    /// The first one becomes the system wallet.
    pub wallets: Vec<CarriedWallet>,
    /// The ones [`missing_rates`] asks for.
    pub rates: Vec<CarriedRate>,
    pub tags: bool,
}

/// The active wallets with their balances now.
pub fn wallet_offers(db_path: &str) -> StorageResult<Vec<WalletOffer>> {
    let wallets = wallet_list_rows(db_path)?;
    let conn = open_ledger(db_path).map_err(sqlite_err)?;
    let base = crate::currency::base_currency_code_in_tx(&conn)?;
    wallets
        .into_iter()
        .filter(|wallet| wallet.is_active)
        .map(|wallet| {
            let foreign = !wallet.currency.trim().eq_ignore_ascii_case(base.trim());
            let approximate = foreign
                && conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM records
                     WHERE wallet_id = ?1 AND UPPER(TRIM(currency)) <> UPPER(TRIM(?2)))",
                    (wallet.id, &wallet.currency),
                    |row| row.get::<_, bool>(0),
                )
                .map_err(sqlite_err)?;
            Ok(WalletOffer {
                balance: wallet_native_balance_minor_in_tx(&conn, wallet.id).ok(),
                approximate,
                wallet,
            })
        })
        .collect()
}

/// A currency of a wallet that has no rate in the new base currency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingRate {
    pub currency: String,
    /// The rate to ask for. When only the new base is unknown to the ledger, one
    /// rate, that of the ledger's own base currency, is enough for all.
    pub ask: String,
}

/// What a person has to say before the active wallets can be counted in
/// `base_currency`.
pub fn missing_rates(db_path: &str, base_currency: &str) -> StorageResult<Vec<MissingRate>> {
    let rates = OldRates::read(db_path, &code(base_currency)?)?;
    let mut missing: Vec<MissingRate> = Vec::new();
    for wallet in wallet_list_rows(db_path)? {
        let currency = code(&wallet.currency)?;
        if !wallet.is_active || missing.iter().any(|rate| rate.currency == currency) {
            continue;
        }
        if let Err(ask) = rates.cross(&currency) {
            missing.push(MissingRate { currency, ask });
        }
    }
    Ok(missing)
}

/// The rates of the old ledger, to be turned into those of a new base currency.
struct OldRates {
    conn: Connection,
    own_base: String,
    base: String,
    today: String,
}

impl OldRates {
    fn read(db_path: &str, base: &str) -> StorageResult<Self> {
        let conn = open_ledger(db_path).map_err(sqlite_err)?;
        Ok(Self {
            own_base: base_currency_code_in_conn(&conn)?,
            base: base.to_owned(),
            today: today(),
            conn,
        })
    }

    fn own(&self, currency: &str) -> Option<String> {
        resolve_currency_rate_in_tx(&self.conn, &self.own_base, currency, &self.today).ok()
    }

    /// The rate of `currency` in the new base, or the currency to ask about.
    fn cross(&self, currency: &str) -> Result<String, String> {
        if currency == self.base {
            return Ok("1".to_owned());
        }
        match (self.own(currency), self.own(&self.base)) {
            // Too small for the twelve decimals: as good as unknown.
            (Some(rate), Some(base)) => {
                divide_decimal_text(&rate, &base).map_err(|_| currency.to_owned())
            }
            (Some(_), None) => Err(self.own_base.clone()),
            (None, _) => Err(currency.to_owned()),
        }
    }

    /// With what the person said; the ledger's own rates go first.
    fn resolve(&self, currency: &str, typed: &[CarriedRate]) -> StorageResult<String> {
        let ask = match self.cross(currency) {
            Ok(rate) => return Ok(rate),
            Err(ask) => ask,
        };
        let said = typed
            .iter()
            .find(|rate| rate.currency.trim().eq_ignore_ascii_case(&ask))
            .ok_or_else(|| format!("No currency rate for {ask}"))?;
        if ask == currency {
            return divide_decimal_text(&said.base_units, &said.currency_units);
        }
        let base = divide_decimal_text(&said.currency_units, &said.base_units)?;
        let rate = self.own(currency).ok_or("No currency rate")?;
        divide_decimal_text(&rate, &base)
    }
}

/// Sets up the just-created ledger `into` with what `request` takes from `from`.
pub fn begin_with_carry_over(from: &str, into: &str, request: &CarryOver) -> StorageResult<()> {
    let base = code(&request.base_currency)?;
    let offered = wallet_list_rows(from)?;
    let mut wallets: Vec<(&WalletRow, &str)> = Vec::new();
    for carried in &request.wallets {
        let wallet = offered
            .iter()
            .find(|wallet| wallet.id == carried.wallet_id && wallet.is_active)
            .ok_or_else(|| format!("Wallet not found: {}", carried.wallet_id))?;
        if wallets.iter().any(|(other, _)| other.id == wallet.id) {
            return Err("A wallet can be carried over only once".to_owned());
        }
        wallets.push((wallet, &carried.balance));
    }
    let Some((first, _)) = wallets.first() else {
        return Err("Choose at least one wallet".to_owned());
    };
    let old_rates = OldRates::read(from, &base)?;
    let mut rates: Vec<(String, String)> = Vec::new();
    for (wallet, _) in &wallets {
        let currency = code(&wallet.currency)?;
        if currency != base && !rates.iter().any(|(known, _)| *known == currency) {
            let rate = old_rates.resolve(&currency, &request.rates)?;
            rates.push((currency, rate));
        }
    }
    let tags = if request.tags { tags_of(from)? } else { Vec::new() };

    complete_initial_setup(into, &base, &first.name, "0")?;
    write_unit::write_with(
        into,
        Setup::new().prepare(ensure_currency_refresh_schema).foreign_keys(),
        |tx| {
            for (index, (wallet, balance)) in wallets.iter().enumerate() {
                put_wallet(tx, wallet, balance, index == 0)?;
            }
            for (currency, rate) in &rates {
                put_rate(tx, &base, currency, rate)?;
            }
            for (name, color) in &tags {
                tx.execute("INSERT INTO tags (name, color) VALUES (?1, ?2)", (name, color))
                    .map_err(sqlite_err)?;
            }
            if !tags.is_empty() {
                write(tx, CARRIED_TAGS_KEY, &tx.last_insert_rowid().to_string())?;
            }
            Ok(())
        },
    )?;
    Ok(())
}

fn put_wallet(
    tx: &WriteTx<'_>,
    wallet: &WalletRow,
    balance: &str,
    system: bool,
) -> StorageResult<()> {
    let minor = to_minor_units(balance)?;
    if minor < 0 {
        return Err("Initial balance must be zero or a positive number".to_owned());
    }
    let amount = quantize_money_text(balance)?
        .parse::<f64>()
        .map_err(|_| "invalid initial_balance".to_owned())?;
    // A new ledger has its system wallet already.
    let sql = if system {
        "UPDATE wallets SET name = ?1, currency = ?2, initial_balance = ?3,
            initial_balance_minor = ?4, allow_negative = ?5, color = ?6, icon = ?7
         WHERE system = 1"
    } else {
        "INSERT INTO wallets (name, currency, initial_balance, initial_balance_minor,
            allow_negative, color, icon, system, is_active)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, 1)"
    };
    tx.execute(
        sql,
        params![
            wallet.name,
            code(&wallet.currency)?,
            amount,
            minor,
            wallet.allow_negative,
            wallet.color,
            wallet.icon
        ],
    )
    .map(drop)
    .map_err(sqlite_err)
}

fn put_rate(tx: &WriteTx<'_>, base: &str, currency: &str, rate: &str) -> StorageResult<()> {
    let value = rate
        .parse::<f64>()
        .map_err(|_| "Invalid currency rate".to_owned())?;
    let today = today();
    tx.execute(
        "INSERT INTO currency_rate_snapshots
            (refresh_id, provider, base_currency, currency, rate, rate_text, effective_date, fetched_at, status, diagnostic)
         VALUES (?1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, 'success', '')",
        // The start of the day: rates fetched later today are newer.
        params![CARRIED_RATES, base, currency, value, rate, today, format!("{today}T00:00:00Z")],
    )
    .map(drop)
    .map_err(sqlite_err)
}

/// In the order they were made, so that their ids keep it.
fn tags_of(db_path: &str) -> StorageResult<Vec<(String, String)>> {
    let conn = open_ledger(db_path).map_err(sqlite_err)?;
    let mut stmt = conn
        .prepare("SELECT name, COALESCE(color, '') FROM tags ORDER BY id")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(sqlite_err)?;
    rows.collect::<Result<_, _>>().map_err(sqlite_err)
}

/// Tags with an id up to this one stay although no operation has them yet.
pub(crate) fn last_carried_tag(conn: &Connection) -> StorageResult<i64> {
    Ok(read(conn, CARRIED_TAGS_KEY)?
        .and_then(|id| id.parse().ok())
        .unwrap_or(0))
}

/// The tags of the ledger were replaced: none of them is a carried one.
pub(crate) fn forget_carried_tags(conn: &Connection) -> StorageResult<()> {
    conn.execute("DELETE FROM schema_meta WHERE key = ?1", [CARRIED_TAGS_KEY])
        .map(drop)
        .map_err(sqlite_err)
}

fn code(currency: &str) -> StorageResult<String> {
    let currency = currency.trim().to_uppercase();
    validate_currency_code(&currency)?;
    Ok(currency)
}

fn today() -> String {
    let (year, month, day) = current_local_date();
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::temp_test_path;
    use crate::{
        CurrencyRatePayload, audit_run, create_wallet, current_currency_rates, initialize_database,
        tag_color_rows, upsert_currency_rate, wallet_current_balance_rows,
    };

    struct Ledger(String);

    impl Ledger {
        fn new(name: &str) -> Self {
            let path = temp_test_path(name, "db").to_str().unwrap().to_owned();
            initialize_database(&path).unwrap();
            Self(path)
        }

        fn sql(&self, sql: &str) {
            open_ledger(&self.0).unwrap().execute_batch(sql).unwrap();
        }

        fn rate(&self, currency: &str, rate: &str) {
            let payload = CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: currency.to_owned(),
                rate: rate.to_owned(),
                effective_date: "2026-01-01".to_owned(),
                source: "manual".to_owned(),
            };
            upsert_currency_rate(&self.0, &payload).unwrap();
        }

        fn content(&self) -> String {
            let copy = temp_test_path("carry-copy", "json");
            crate::export_full_backup_json(&self.0, copy.to_str().unwrap()).unwrap();
            let content = std::fs::read_to_string(&copy).unwrap();
            let _ = std::fs::remove_file(copy);
            content
        }
    }

    impl Drop for Ledger {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    /// Cash in tenge: 1000 + 500 - 200 and 10 dollars; Card: 40 dollars; Debt: -5 tenge.
    fn old_ledger() -> Ledger {
        let ledger = Ledger::new("carry-old");
        complete_initial_setup(&ledger.0, "KZT", "Cash", "1000").unwrap();
        for (name, currency, balance) in [("Card", "USD", "40"), ("Debt", "KZT", "0")] {
            let wallet = crate::WalletCreatePayload {
                name: name.to_owned(),
                currency: currency.to_owned(),
                initial_balance: balance.to_owned(),
                allow_negative: name == "Debt",
            };
            create_wallet(&ledger.0, &wallet).unwrap();
        }
        ledger.rate("USD", "500");
        ledger.rate("EUR", "550");
        let entry = |wallet: i64, kind: &str, amount: i64, currency: &str, rate: i64| {
            ledger.sql(&format!(
                "INSERT INTO records (type, date, wallet_id, amount_original, amount_original_minor,
                    currency, rate_at_operation, rate_at_operation_text, amount_base, amount_base_minor, category)
                 VALUES ('{kind}', '2026-02-01', {wallet}, {amount}, {amount} * 100, '{currency}',
                    {rate}, '{rate}', {amount} * {rate}, {amount} * {rate} * 100, 'Any')"
            ));
        };
        entry(1, "income", 500, "KZT", 1);
        entry(1, "expense", 200, "KZT", 1);
        entry(1, "income", 10, "USD", 450);
        entry(3, "expense", 5, "KZT", 1);
        ledger.sql(
            "INSERT INTO tags (name, color) VALUES ('home', '#ef4444'), ('trip', '#3b82f6');
             INSERT INTO record_tags (record_id, tag_id) VALUES (1, 1), (2, 2);",
        );
        ledger
    }

    fn request(base: &str, wallets: &[(i64, &str)]) -> CarryOver {
        CarryOver {
            base_currency: base.to_owned(),
            wallets: wallets
                .iter()
                .map(|(wallet_id, balance)| CarriedWallet {
                    wallet_id: *wallet_id,
                    balance: (*balance).to_owned(),
                })
                .collect(),
            rates: Vec::new(),
            tags: true,
        }
    }

    #[test]
    fn wallets_are_offered_with_their_balance_now() {
        let old = old_ledger();
        let offers = wallet_offers(&old.0).unwrap();
        let shown: Vec<_> = offers
            .iter()
            .map(|offer| (offer.wallet.name.as_str(), offer.balance, offer.approximate))
            .collect();
        // Ten dollars at the rate of the operation, not of today.
        assert_eq!(
            shown,
            [
                ("Cash", Some(580_000), false),
                ("Card", Some(4_000), false),
                ("Debt", Some(-500), false)
            ]
        );
        // Tenge in the dollar wallet are turned into dollars, which needs the rate.
        old.sql(
            "INSERT INTO records (type, date, wallet_id, amount_original, amount_original_minor,
                currency, rate_at_operation, amount_base, amount_base_minor, category)
             VALUES ('income', '2026-02-01', 2, 1000, 100000, 'KZT', 1, 1000, 100000, 'Any')",
        );
        let card = &wallet_offers(&old.0).unwrap()[1];
        assert_eq!((card.balance, card.approximate), (Some(4_200), true));
        old.sql("DELETE FROM currency_rates; UPDATE wallets SET is_active = 0 WHERE id = 3");
        let offers = wallet_offers(&old.0).unwrap();
        assert_eq!(offers.len(), 2);
        assert_eq!(offers[0].balance, Some(580_000));
        assert_eq!(offers[1].balance, None);
    }

    #[test]
    fn a_new_ledger_begins_with_the_balances_and_the_old_one_stays_as_it_was() {
        let old = old_ledger();
        let new = Ledger::new("carry-new");
        let before = old.content();
        begin_with_carry_over(&old.0, &new.0, &request("EUR", &[(1, "6300"), (2, "40")])).unwrap();
        assert_eq!(old.content(), before);

        let wallets = wallet_list_rows(&new.0).unwrap();
        let shown: Vec<_> = wallets
            .iter()
            .map(|wallet| {
                (
                    wallet.name.as_str(),
                    wallet.currency.as_str(),
                    wallet.initial_balance,
                    wallet.system,
                )
            })
            .collect();
        assert_eq!(
            shown,
            [("Cash", "KZT", 630_000, true), ("Card", "USD", 4_000, false)]
        );
        // 6300 / 550 and 40 × 500 / 550: what the old ledger holds, in euros.
        let balances: Vec<_> = wallet_current_balance_rows(&new.0)
            .unwrap()
            .into_iter()
            .map(|row| (row.currency, row.balance))
            .collect();
        assert_eq!(balances, [("EUR".to_owned(), 1_145), ("EUR".to_owned(), 3_636)]);
        let errors: Vec<_> = audit_run(&new.0)
            .unwrap()
            .into_iter()
            .filter(|finding| finding.severity == "error")
            .collect();
        assert!(errors.is_empty(), "{errors:?}");
        // A rate set later wins, so these do not stay for ever.
        assert!(crate::currency_rate_rows(&new.0).unwrap().is_empty());
    }

    fn asked(ledger: &Ledger, base: &str) -> Vec<(String, String)> {
        missing_rates(&ledger.0, base)
            .unwrap()
            .into_iter()
            .map(|rate| (rate.currency, rate.ask))
            .collect()
    }

    fn pair(currency: &str, ask: &str) -> (String, String) {
        (currency.to_owned(), ask.to_owned())
    }

    fn said(currency: &str, units: &str) -> CarriedRate {
        CarriedRate {
            currency: currency.to_owned(),
            base_units: "1".to_owned(),
            currency_units: units.to_owned(),
        }
    }

    #[test]
    fn one_rate_is_enough_when_only_the_new_base_is_unknown() {
        let old = old_ledger();
        assert_eq!(asked(&old, "EUR"), []);
        assert_eq!(asked(&old, "KZT"), []);
        assert_eq!(asked(&old, "GEL"), [pair("KZT", "KZT"), pair("USD", "KZT")]);
        let new = Ledger::new("carry-rate");
        let mut wanted = request("GEL", &[(1, "10"), (2, "10")]);
        assert!(begin_with_carry_over(&old.0, &new.0, &wanted).is_err());
        wanted.rates.push(said("KZT", "200"));
        begin_with_carry_over(&old.0, &new.0, &wanted).unwrap();
        let rates = current_currency_rates(&new.0).unwrap();
        assert_eq!((rates["KZT"], rates["USD"]), (0.005, 2.5));
    }

    #[test]
    fn a_currency_without_a_rate_is_asked_for_itself() {
        let old = old_ledger();
        old.sql("DELETE FROM currency_rates WHERE currency = 'USD'");
        assert_eq!(asked(&old, "EUR"), [pair("USD", "USD")]);
        assert_eq!(asked(&old, "GEL"), [pair("KZT", "KZT"), pair("USD", "USD")]);
        let new = Ledger::new("carry-rate-own");
        let mut wanted = request("EUR", &[(2, "10")]);
        wanted.rates.push(said("USD", "1.25"));
        begin_with_carry_over(&old.0, &new.0, &wanted).unwrap();
        assert_eq!(current_currency_rates(&new.0).unwrap()["USD"], 0.8);
    }

    #[test]
    fn carried_tags_stay_without_operations_until_the_tags_are_replaced() {
        let old = old_ledger();
        let new = Ledger::new("carry-tags");
        begin_with_carry_over(&old.0, &new.0, &request("EUR", &[(1, "1")])).unwrap();
        new.sql("INSERT INTO tags (name, color) VALUES ('stray', '')");
        let prune = |ledger: &Ledger| {
            write_unit::write(&ledger.0, |tx| crate::prune_orphan_tags_in_tx(tx)).unwrap();
            let mut tags: Vec<_> = tag_color_rows(&ledger.0)
                .unwrap()
                .into_iter()
                .map(|tag| (tag.name, tag.color))
                .collect();
            tags.sort();
            tags
        };
        let carried = [("home", "#ef4444"), ("trip", "#3b82f6")]
            .map(|(name, color)| (name.to_owned(), color.to_owned()));
        assert_eq!(prune(&new), carried);

        let copy = temp_test_path("carry-restore", "json");
        crate::export_full_backup_json(&new.0, copy.to_str().unwrap()).unwrap();
        crate::import_full_backup_json(&new.0, copy.to_str().unwrap()).unwrap();
        let _ = std::fs::remove_file(copy);
        assert_eq!(prune(&new), []);
    }

    #[test]
    fn a_ledger_cannot_begin_with_a_debt_or_without_wallets() {
        let old = old_ledger();
        for wallets in [&[(3, "-5")][..], &[], &[(9, "1")], &[(1, "1"), (1, "1")]] {
            let new = Ledger::new("carry-refused");
            assert!(begin_with_carry_over(&old.0, &new.0, &request("EUR", wallets)).is_err());
        }
    }
}
