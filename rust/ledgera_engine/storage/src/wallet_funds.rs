//! The rule "a wallet that may not go below zero stays at zero or above", in one place.
//!
//! A change says how much money the records it touches hold in each wallet before and after
//! ([`WalletMoney`]). Only a wallet the change takes money out of is looked at, so one that is
//! already below zero can still be put right. All records count whatever their date, and a
//! disabled wallet is no exception.
//!
//! Writing a change is refused ([`ensure_funded`], called once the records are written: the
//! refusal rolls the whole write back). Deleting is only warned about ([`planned_overdrafts`]).

use crate::currency::{base_currency_code_in_tx, resolve_currency_rate_in_tx};
use crate::wallets::{wallet_money_columns, wallet_native_balance_minor_in_tx};
use crate::{
    StorageResult, WalletOverdraft, current_local_date, sqlite_err, ymd_text,
};
use ledgera_engine_core::convert_minor_units_by_rate_ratio;
use rusqlite::{Connection, OptionalExtension, Params};
use std::collections::BTreeMap;

/// What some records add to each wallet, by currency: the wallet's own one, and the base
/// currency for the records in any other ([`wallet_money_columns`]).
#[derive(Debug, Clone, Default)]
pub(crate) struct WalletMoney(BTreeMap<i64, BTreeMap<String, i64>>);

impl WalletMoney {
    /// No records: the state before they are created or after they are deleted.
    pub(crate) fn none() -> Self {
        Self::default()
    }

    /// The records that meet `condition` (SQL over `records`).
    pub(crate) fn of_records(
        conn: &Connection,
        condition: &str,
        params: impl Params,
    ) -> StorageResult<Self> {
        let base = base_currency_code_in_tx(conn)?;
        let (currency_column, minor_column) = wallet_money_columns();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT wallet_id, {currency_column} AS counted_in, SUM({minor_column})
                 FROM records
                 WHERE {condition}
                 GROUP BY wallet_id, counted_in"
            ))
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map(params, |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .map_err(sqlite_err)?;
        let mut money = Self::none();
        for row in rows {
            let (wallet_id, currency, minor): (_, Option<String>, _) = row.map_err(sqlite_err)?;
            money.add(wallet_id, currency.unwrap_or_else(|| base.clone()), minor);
        }
        Ok(money)
    }

    pub(crate) fn of_record(conn: &Connection, record_id: i64) -> StorageResult<Self> {
        Self::of_records(conn, "id = ?1", [record_id])
    }

    /// An expense that is not written yet.
    pub(crate) fn expense(wallet_id: i64, currency: &str, minor: i64) -> Self {
        let mut money = Self::none();
        money.add(wallet_id, currency.trim().to_uppercase(), -minor);
        money
    }

    fn add(&mut self, wallet_id: i64, currency: String, minor: i64) {
        *self
            .0
            .entry(wallet_id)
            .or_default()
            .entry(currency)
            .or_insert(0) += minor;
    }

    /// Whether these records take money out of the wallet.
    pub(crate) fn spends_from(&self, wallet_id: i64) -> bool {
        self.0
            .get(&wallet_id)
            .is_some_and(|sums| sums.values().any(|minor| *minor < 0))
    }

    fn change_to(&self, after: &Self) -> Self {
        let mut change = after.clone();
        for (wallet_id, sums) in &self.0 {
            for (currency, minor) in sums {
                change.add(*wallet_id, currency.clone(), -minor);
            }
        }
        for sums in change.0.values_mut() {
            sums.retain(|_, minor| *minor != 0);
        }
        change
    }
}

/// A wallet that may not go below zero and the balance it has, or would have.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Overdraft {
    pub(crate) wallet_id: i64,
    pub(crate) wallet_name: String,
    currency: String,
    balance_minor: i64,
}

impl Overdraft {
    pub(crate) fn refuse(&self) -> StorageResult<()> {
        Err(format!(
            "Insufficient funds in wallet \"{}\"",
            self.wallet_name
        ))
    }
}

impl From<Overdraft> for WalletOverdraft {
    fn from(overdraft: Overdraft) -> Self {
        Self {
            wallet_name: overdraft.wallet_name,
            currency: overdraft.currency,
            balance_after_minor: overdraft.balance_minor,
        }
    }
}

/// Refuses a change that is already written if it took money out of a wallet that may not go
/// below zero and left it there.
pub(crate) fn ensure_funded(
    conn: &Connection,
    before: &WalletMoney,
    after: &WalletMoney,
) -> StorageResult<()> {
    refuse_first(written_overdrafts(conn, before, after)?)
}

/// [`ensure_funded`] for a change that is not written yet.
pub(crate) fn ensure_can_fund(
    conn: &Connection,
    before: &WalletMoney,
    after: &WalletMoney,
) -> StorageResult<()> {
    refuse_first(planned_overdrafts(conn, before, after)?)
}

fn refuse_first(overdrafts: Vec<Overdraft>) -> StorageResult<()> {
    match overdrafts.first() {
        Some(overdraft) => overdraft.refuse(),
        None => Ok(()),
    }
}

/// The wallets a written change left below zero, in the order of their ids.
pub(crate) fn written_overdrafts(
    conn: &Connection,
    before: &WalletMoney,
    after: &WalletMoney,
) -> StorageResult<Vec<Overdraft>> {
    overdrafts(conn, &before.change_to(after), true)
}

/// The wallets a change would leave below zero once it is written.
pub(crate) fn planned_overdrafts(
    conn: &Connection,
    before: &WalletMoney,
    after: &WalletMoney,
) -> StorageResult<Vec<Overdraft>> {
    overdrafts(conn, &before.change_to(after), false)
}

fn overdrafts(
    conn: &Connection,
    change: &WalletMoney,
    written: bool,
) -> StorageResult<Vec<Overdraft>> {
    let mut found = Vec::new();
    for (wallet_id, sums) in &change.0 {
        // Nothing is taken out, so no currency rate is needed either.
        if sums.values().all(|minor| *minor > 0) {
            continue;
        }
        let Some(wallet) = wallet_rule(conn, *wallet_id)? else {
            return Err(format!("Wallet not found: {wallet_id}"));
        };
        if wallet.allow_negative {
            continue;
        }
        let only_takes = sums.values().all(|minor| *minor < 0);
        let mut change_minor = 0;
        if !(written && only_takes) {
            for (currency, minor) in sums {
                change_minor += amount_in_wallet_currency(conn, *minor, currency, &wallet.currency)?;
            }
            if change_minor >= 0 {
                continue;
            }
        }
        let pending_minor = if written { 0 } else { change_minor };
        let balance_minor = wallet_native_balance_minor_in_tx(conn, *wallet_id)? + pending_minor;
        if is_overdrawn(wallet.allow_negative, balance_minor) {
            found.push(Overdraft {
                wallet_id: *wallet_id,
                wallet_name: wallet.name,
                currency: wallet.currency,
                balance_minor,
            });
        }
    }
    Ok(found)
}

fn is_overdrawn(allow_negative: bool, balance_minor: i64) -> bool {
    !allow_negative && balance_minor < 0
}

struct WalletRule {
    name: String,
    currency: String,
    allow_negative: bool,
    is_active: bool,
}

fn wallet_rule(conn: &Connection, wallet_id: i64) -> StorageResult<Option<WalletRule>> {
    conn.query_row(
        "SELECT name, UPPER(TRIM(currency)), allow_negative, is_active FROM wallets WHERE id = ?1",
        [wallet_id],
        |row| {
            Ok(WalletRule {
                name: row.get(0)?,
                currency: row.get(1)?,
                allow_negative: row.get::<_, i64>(2)? != 0,
                is_active: row.get::<_, i64>(3)? != 0,
            })
        },
    )
    .optional()
    .map_err(sqlite_err)
}

/// A wallet's money while several payments are planned one after another.
pub(crate) struct WalletFunds {
    pub(crate) currency: String,
    allow_negative: bool,
    /// The error text when the balance cannot be computed (a missing rate).
    balance: StorageResult<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlannedPayment {
    /// The payment fits and is taken off; the balance is unknown without a rate.
    Fits(Option<i64>),
    TooLittle,
    /// A wallet that may not go below zero has to know its balance, and there is no rate.
    NoRate,
}

impl WalletFunds {
    /// Nothing for a wallet that is missing or disabled.
    pub(crate) fn of_active(conn: &Connection, wallet_id: i64) -> StorageResult<Option<Self>> {
        Ok(wallet_rule(conn, wallet_id)?
            .filter(|wallet| wallet.is_active)
            .map(|wallet| Self {
                currency: wallet.currency,
                allow_negative: wallet.allow_negative,
                balance: wallet_native_balance_minor_in_tx(conn, wallet_id),
            }))
    }

    pub(crate) fn balance(&self) -> Option<i64> {
        self.balance.as_ref().ok().copied()
    }

    pub(crate) fn pay(&mut self, conn: &Connection, minor: i64, currency: &str) -> PlannedPayment {
        let cost = amount_in_wallet_currency(conn, minor, currency, &self.currency);
        let (Ok(balance), Ok(cost)) = (&self.balance, cost) else {
            return if self.allow_negative {
                PlannedPayment::Fits(None)
            } else {
                PlannedPayment::NoRate
            };
        };
        let after = balance - cost;
        if is_overdrawn(self.allow_negative, after) {
            return PlannedPayment::TooLittle;
        }
        self.balance = Ok(after);
        PlannedPayment::Fits(Some(after))
    }
}

/// An amount in the wallet's currency at today's rates.
pub(crate) fn amount_in_wallet_currency(
    conn: &Connection,
    amount_minor: i64,
    currency: &str,
    wallet_currency: &str,
) -> StorageResult<i64> {
    let currency = currency.trim().to_uppercase();
    if currency == wallet_currency.trim().to_uppercase() {
        return Ok(amount_minor);
    }
    let base = base_currency_code_in_tx(conn)?;
    let today = ymd_text(current_local_date());
    let rate = resolve_currency_rate_in_tx(conn, &base, &currency, &today)?;
    let wallet_rate = resolve_currency_rate_in_tx(conn, &base, wallet_currency, &today)?;
    convert_minor_units_by_rate_ratio(amount_minor, &rate, &wallet_rate)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;
    use crate::{
        CurrencyTransferCreatePayload, DebtCreatePayload, DebtPaymentRequestPayload,
        DebtUpdatePayload, MandatoryAddToRecordsPayload, MandatoryTemplateCreatePayload,
        StandaloneRecordCreatePayload, StandaloneRecordUpdatePayload, TransferCreatePayload,
        TransferUpdatePayload, WalletCreatePayload, create_currency_transfer,
        create_standalone_record, create_transfer, create_wallet, currency_transfer_quote,
        debt_close_validated, debt_create, debt_register_payment_validated, debt_update,
        initialize_database, mandatory_add_to_records, mandatory_template_create,
        overdrafts_after_delete, record_list_rows, update_standalone_record, update_transfer,
    };

    const DAY: &str = "2026-01-05";

    /// A ledger with the wallet "Purse", which holds 100 and may not go below zero, and
    /// "Safe", which holds nothing and may.
    struct Ledger {
        path: String,
        purse: i64,
        safe: i64,
    }

    impl Ledger {
        fn new() -> Self {
            let path = std::env::temp_dir()
                .join(format!("ledgera_wallet_funds_{}.db", unique_number()))
                .to_string_lossy()
                .into_owned();
            initialize_database(&path).unwrap();
            let wallet = |name: &str, balance: &str, allow_negative| {
                create_wallet(
                    &path,
                    &WalletCreatePayload {
                        name: name.to_owned(),
                        currency: "KZT".to_owned(),
                        initial_balance: balance.to_owned(),
                        allow_negative,
                    },
                )
                .unwrap()
                .id
            };
            let (purse, safe) = (wallet("Purse", "100", false), wallet("Safe", "0", true));
            Self { path, purse, safe }
        }

        fn sql(&self, sql: &str) {
            Connection::open(&self.path).unwrap().execute_batch(sql).unwrap();
        }

        /// Balances and the number of records: what a refusal must leave as it was.
        fn state(&self) -> (i64, i64, usize) {
            let conn = Connection::open(&self.path).unwrap();
            let balance = |id| wallet_native_balance_minor_in_tx(&conn, id).unwrap();
            (balance(self.purse), balance(self.safe), record_list_rows(&self.path).unwrap().len())
        }

        fn record(&self, record_type: &str, amount: &str) -> StorageResult<i64> {
            create_standalone_record(
                &self.path,
                &StandaloneRecordCreatePayload {
                    record_type: record_type.to_owned(),
                    date: DAY.to_owned(),
                    wallet_id: self.purse,
                    amount_original: amount.to_owned(),
                    currency: "KZT".to_owned(),
                    rate_at_operation: "1".to_owned(),
                    amount_base: amount.to_owned(),
                    category: "Test".to_owned(),
                    note: String::new(),
                    tags: vec![],
                },
            )
            .map(|row| row.id)
        }

        fn edit_record(&self, id: i64, record_type: &str, amount: &str) -> StorageResult<()> {
            update_standalone_record(
                &self.path,
                id,
                &StandaloneRecordUpdatePayload {
                    record_type: record_type.to_owned(),
                    date: DAY.to_owned(),
                    wallet_id: self.purse,
                    amount_original: amount.to_owned(),
                    currency: "KZT".to_owned(),
                    rate_at_operation: "1".to_owned(),
                    amount_base: amount.to_owned(),
                    category: "Test".to_owned(),
                    note: "edited".to_owned(),
                    tags: vec![],
                },
            )
            .map(drop)
        }

        fn transfer(&self, from: i64, to: i64, amount: &str, fee: &str) -> StorageResult<i64> {
            create_transfer(
                &self.path,
                &TransferCreatePayload {
                    from_wallet_id: from,
                    to_wallet_id: to,
                    date: DAY.to_owned(),
                    amount: amount.to_owned(),
                    currency: "KZT".to_owned(),
                    note: String::new(),
                    commission_amount: fee.to_owned(),
                    commission_currency: "KZT".to_owned(),
                },
            )
            .map(|row| row.id)
        }

        fn currency_transfer(&self, amount: &str) -> CurrencyTransferCreatePayload {
            CurrencyTransferCreatePayload {
                from_wallet_id: self.purse,
                to_wallet_id: self.safe,
                date: DAY.to_owned(),
                amount: amount.to_owned(),
                amount_currency: "KZT".to_owned(),
                note: String::new(),
                commission_amount: "1".to_owned(),
                commission_currency: "KZT".to_owned(),
            }
        }

        fn debt(&self, kind: &str, wallet_id: i64, amount: &str) -> StorageResult<i64> {
            debt_create(
                &self.path,
                &DebtCreatePayload {
                    kind: kind.to_owned(),
                    contact_name: "Alice".to_owned(),
                    wallet_id,
                    amount: amount.to_owned(),
                    currency: "KZT".to_owned(),
                    created_at: DAY.to_owned(),
                    note: String::new(),
                },
            )
            .map(|debt| debt.id)
        }

        fn edit_debt(&self, debt_id: i64, amount: &str) -> StorageResult<()> {
            debt_update(
                &self.path,
                &DebtUpdatePayload {
                    debt_id,
                    contact_name: "Alice".to_owned(),
                    amount: amount.to_owned(),
                    created_at: DAY.to_owned(),
                },
            )
            .map(drop)
        }

        fn debt_payment(&self, debt_id: i64, amount: &str) -> DebtPaymentRequestPayload {
            DebtPaymentRequestPayload {
                debt_id,
                wallet_id: Some(self.purse),
                amount: amount.to_owned(),
                payment_date: DAY.to_owned(),
                note: String::new(),
            }
        }

        fn add_mandatory(&self, amount: &str) -> StorageResult<()> {
            let template = mandatory_template_create(
                &self.path,
                &MandatoryTemplateCreatePayload {
                    wallet_id: self.purse,
                    amount_original: amount.to_owned(),
                    currency: "KZT".to_owned(),
                    category: "Rent".to_owned(),
                    note: "Flat".to_owned(),
                    period: "monthly".to_owned(),
                    date: String::new(),
                },
            )?;
            mandatory_add_to_records(
                &self.path,
                &MandatoryAddToRecordsPayload {
                    template_id: template.id,
                    date: DAY.to_owned(),
                    wallet_id: self.purse,
                },
            )
            .map(drop)
        }
    }

    impl Drop for Ledger {
        fn drop(&mut self) {
            remove_test_db(&self.path);
        }
    }

    type Spend<'a> = Box<dyn Fn(&str) -> StorageResult<()> + 'a>;
    type Prepare = fn(&Ledger) -> Spend<'_>;

    /// Every way to take money out of a wallet. Each gets a ledger prepared so that an
    /// amount of 100 leaves the purse at exactly zero.
    fn check_every_spend(check: impl Fn(&str, &Ledger, Spend<'_>)) {
        let ways: [(&str, Prepare); 11] = [
            ("new expense", |l| Box::new(|sum| l.record("expense", sum).map(drop))),
            ("edited expense", |l| {
                let id = l.record("expense", "10").unwrap();
                Box::new(move |sum| l.edit_record(id, "expense", sum))
            }),
            ("new transfer", |l| {
                l.record("income", "1").unwrap();
                Box::new(|sum| l.transfer(l.purse, l.safe, sum, "1").map(drop))
            }),
            ("edited transfer", |l| {
                let id = l.transfer(l.purse, l.safe, "10", "0").unwrap();
                Box::new(move |sum| {
                    update_transfer(
                        &l.path,
                        id,
                        &TransferUpdatePayload {
                            from_wallet_id: l.purse,
                            to_wallet_id: l.safe,
                            date: DAY.to_owned(),
                            amount: sum.to_owned(),
                            currency: "KZT".to_owned(),
                            note: String::new(),
                        },
                    )
                    .map(drop)
                })
            }),
            ("currency transfer", |l| {
                l.record("income", "1").unwrap();
                Box::new(|sum| {
                    create_currency_transfer(&l.path, &l.currency_transfer(sum)).map(drop)
                })
            }),
            ("currency transfer quote", |l| {
                l.record("income", "1").unwrap();
                Box::new(|sum| {
                    currency_transfer_quote(&l.path, &l.currency_transfer(sum)).map(drop)
                })
            }),
            ("mandatory payment", |l| Box::new(|sum| l.add_mandatory(sum))),
            ("new loan", |l| Box::new(|sum| l.debt("loan", l.purse, sum).map(drop))),
            ("raised loan", |l| {
                let id = l.debt("loan", l.purse, "10").unwrap();
                Box::new(move |sum| l.edit_debt(id, sum))
            }),
            ("debt payment", |l| {
                let id = l.debt("debt", l.safe, "1000").unwrap();
                Box::new(move |sum| {
                    debt_register_payment_validated(&l.path, &l.debt_payment(id, sum)).map(drop)
                })
            }),
            ("closed debt", |l| {
                Box::new(|sum| {
                    // The debt itself goes to the other wallet and is not under test.
                    let id = l.debt("debt", l.safe, sum).unwrap();
                    let closed = debt_close_validated(&l.path, &l.debt_payment(id, sum)).map(drop);
                    if closed.is_err() {
                        l.sql(&format!(
                            "DELETE FROM records WHERE related_debt_id = {id};
                             DELETE FROM debts WHERE id = {id};"
                        ));
                    }
                    closed
                })
            }),
        ];
        for (name, prepare) in ways {
            let ledger = Ledger::new();
            let spend = prepare(&ledger);
            check(name, &ledger, spend);
        }
    }

    #[test]
    fn no_way_of_spending_takes_a_strict_wallet_below_zero() {
        check_every_spend(|name, ledger, spend| {
            let before = ledger.state();
            assert_eq!(
                spend("100.01").unwrap_err(),
                "Insufficient funds in wallet \"Purse\"",
                "{name}"
            );
            assert_eq!(ledger.state(), before, "{name}: a refusal leaves nothing behind");
            spend("100").unwrap_or_else(|error| panic!("{name}: to zero is allowed: {error}"));
        });
    }

    #[test]
    fn a_wallet_that_may_go_below_zero_is_never_refused() {
        check_every_spend(|name, ledger, spend| {
            ledger.sql("UPDATE wallets SET allow_negative = 1");
            spend("500").unwrap_or_else(|error| panic!("{name}: {error}"));
        });
    }

    #[test]
    fn a_debt_in_a_disabled_wallet_is_refused_only_when_the_money_is_short() {
        let ledger = Ledger::new();
        let loan = ledger.debt("loan", ledger.purse, "10").unwrap();
        ledger.sql("UPDATE wallets SET is_active = 0 WHERE name = 'Purse'");
        assert_eq!(
            ledger.edit_debt(loan, "100.01").unwrap_err(),
            "Insufficient funds in wallet \"Purse\""
        );
        ledger.edit_debt(loan, "100").unwrap();
        assert_eq!(ledger.state().0, 0);
        ledger.edit_debt(loan, "20").unwrap();
        assert_eq!(ledger.state().0, 8_000);
    }

    #[test]
    fn deleting_warns_about_a_disabled_wallet_too() {
        let ledger = Ledger::new();
        ledger.sql("UPDATE wallets SET initial_balance = 0, initial_balance_minor = 0");
        let income = ledger.record("income", "50").unwrap();
        ledger.record("expense", "50").unwrap();
        ledger.sql("UPDATE wallets SET is_active = 0 WHERE name = 'Purse'");
        assert_eq!(
            overdrafts_after_delete(&ledger.path, &[income], &[]).unwrap(),
            [WalletOverdraft {
                wallet_name: "Purse".to_owned(),
                currency: "KZT".to_owned(),
                balance_after_minor: -5_000,
            }]
        );
    }

    #[test]
    fn a_record_in_another_currency_stays_at_the_rate_of_its_operation() {
        let ledger = Ledger::new();
        let rate = |rate: &str, date: &str| {
            let payload = crate::CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: rate.to_owned(),
                effective_date: date.to_owned(),
                source: "test".to_owned(),
            };
            crate::upsert_currency_rate(&ledger.path, &payload).unwrap();
        };
        // 0.10 USD at 450 takes 45 out of the 100 of the purse.
        let spent = create_standalone_record(
            &ledger.path,
            &StandaloneRecordCreatePayload {
                record_type: "expense".to_owned(),
                date: DAY.to_owned(),
                wallet_id: ledger.purse,
                amount_original: "0.10".to_owned(),
                currency: "USD".to_owned(),
                rate_at_operation: "450".to_owned(),
                amount_base: "45".to_owned(),
                category: "Test".to_owned(),
                note: String::new(),
                tags: vec![],
            },
        )
        .unwrap()
        .id;
        let shown = || {
            let rows = crate::wallet_current_balance_rows(&ledger.path).unwrap();
            let row = rows.into_iter().find(|row| row.wallet_id == ledger.purse).unwrap();
            assert!(row.missing_rates.is_empty());
            let series =
                crate::wallet_current_balance_series(&ledger.path, current_local_date(), 30)
                    .unwrap();
            let series = series.iter().find(|row| row.wallet_id == ledger.purse).unwrap();
            assert_eq!(series.points.last().unwrap().1, row.balance);
            row.balance
        };
        // Without any rate, then at two others.
        assert_eq!((shown(), ledger.state().0), (5_500, 5_500));
        for (value, date) in [("500", "2026-01-06"), ("900", "2026-01-07")] {
            rate(value, date);
            assert_eq!((shown(), ledger.state().0), (5_500, 5_500));
        }

        // The funds check goes by the same balance, and deleting gives back what was taken.
        assert!(ledger.record("expense", "55.01").is_err());
        let income = ledger.record("income", "10").unwrap();
        ledger.record("expense", "65").unwrap();
        assert_eq!(ledger.state().0, 0);
        let after = |ids: &[i64]| overdrafts_after_delete(&ledger.path, ids, &[]).unwrap();
        assert_eq!(after(&[income])[0].balance_after_minor, -1_000);
        assert!(after(&[income, spent]).is_empty());
    }

    #[test]
    fn a_wallet_in_another_currency_follows_the_rate_with_its_own_money_only() {
        let ledger = Ledger::new();
        ledger.sql(
            "UPDATE wallets SET currency = 'USD', initial_balance = 1, initial_balance_minor = 100
             WHERE name = 'Purse'",
        );
        let rate = |rate: &str, date: &str| {
            let payload = crate::CurrencyRatePayload {
                base_currency: "KZT".to_owned(),
                currency: "USD".to_owned(),
                rate: rate.to_owned(),
                effective_date: date.to_owned(),
                source: "test".to_owned(),
            };
            crate::upsert_currency_rate(&ledger.path, &payload).unwrap();
        };
        rate("500", "2026-01-01");
        ledger.record("income", "1000").unwrap();
        let shown = || {
            let rows = crate::wallet_current_balance_rows(&ledger.path).unwrap();
            let row = rows.into_iter().find(|row| row.wallet_id == ledger.purse).unwrap();
            (row.balance, row.own_balance.unwrap().1)
        };
        // A dollar and a thousand tenge.
        assert_eq!(shown(), (150_000, 300));
        rate("250", "2026-01-02");
        assert_eq!(shown(), (125_000, 500));
    }

    #[test]
    fn a_change_that_takes_nothing_out_needs_no_rates() {
        let ledger = Ledger::new();
        let conn = Connection::open(&ledger.path).unwrap();
        let expense = |currency: &str, minor| WalletMoney::expense(ledger.purse, currency, minor);
        let less = planned_overdrafts(&conn, &expense("USD", 500), &expense("USD", 400));
        assert!(less.unwrap().is_empty());
        let same = planned_overdrafts(&conn, &expense("USD", 500), &expense("usd ", 500));
        assert!(same.unwrap().is_empty());
        planned_overdrafts(&conn, &expense("USD", 500), &expense("USD", 600))
            .expect_err("there is no dollar rate to tell the balance by");
        // Safe may go below zero, so its balance does not matter.
        let safe = WalletMoney::expense(ledger.safe, "USD", 500);
        assert!(planned_overdrafts(&conn, &WalletMoney::none(), &safe).unwrap().is_empty());
    }
}
