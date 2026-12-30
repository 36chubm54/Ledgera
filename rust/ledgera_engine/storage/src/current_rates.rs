//! Amounts at today's rates, and what to do when a currency has none.
//!
//! Rates stay on the device that fetched them, so after a sync a wallet or a record can be in
//! a currency this device has no rate for. Such an amount is never guessed and never stops the
//! rest: [`CurrentTotal`] leaves it out and names its currency, and the screen shows both. This
//! differs from the Python contract, which refuses the whole report (`docs/v3_beta_plan.md`).
//! Writing is stricter: a transfer or a payment that needs a rate is still refused without it.

use std::collections::{BTreeSet, HashMap};

use crate::money::CurrentAmount;
use crate::StorageResult;

/// The rates of today on this device.
pub(crate) struct CurrentRates(HashMap<String, f64>);

impl CurrentRates {
    pub(crate) fn load(db_path: &str) -> StorageResult<Self> {
        crate::current_currency_rates(db_path).map(Self)
    }

    /// The amount in the base currency. Nothing needs no rate, whatever its currency.
    pub(crate) fn convert(&self, amount_minor: i64, currency: &str) -> CurrentTotal {
        if amount_minor == 0 {
            return CurrentTotal::default();
        }
        let currency = currency.trim().to_uppercase();
        match self.0.get(&currency) {
            Some(rate) => CurrentTotal {
                counted: CurrentAmount::at_rate(amount_minor, *rate),
                missing: BTreeSet::new(),
            },
            None => CurrentTotal {
                counted: CurrentAmount::default(),
                missing: BTreeSet::from([currency]),
            },
        }
    }

    /// A base-currency total in another currency: the result counts minor units of `currency`.
    pub(crate) fn convert_back(&self, total: &CurrentTotal, currency: &str) -> CurrentTotal {
        let mut result = CurrentTotal { counted: CurrentAmount::default(), missing: total.missing.clone() };
        let base_minor = total.minor();
        if base_minor == 0 {
            return result;
        }
        let currency = currency.trim().to_uppercase();
        match self.0.get(&currency) {
            Some(rate) if *rate > 0.0 => {
                result.counted = CurrentAmount::base((base_minor as f64 / rate).round() as i64);
            }
            _ => {
                result.missing.insert(currency);
            }
        }
        result
    }
}

/// The currencies missing from a set of figures, for the one notice a page shows.
#[derive(Debug, Clone, Default)]
pub(crate) struct MissingRates(BTreeSet<String>);

impl MissingRates {
    pub(crate) fn note(&mut self, total: &CurrentTotal) {
        self.0.extend(total.missing.iter().cloned());
    }

    /// In alphabetical order.
    pub(crate) fn into_list(self) -> Vec<String> {
        self.0.into_iter().collect()
    }
}

/// A sum at today's rates, rounded only when read, with the currencies it is missing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CurrentTotal {
    counted: CurrentAmount,
    missing: BTreeSet<String>,
}

impl CurrentTotal {
    /// An amount already in the base currency.
    pub(crate) fn base(amount_minor: i64) -> Self {
        Self {
            counted: CurrentAmount::base(amount_minor),
            missing: BTreeSet::new(),
        }
    }

    pub(crate) fn add(&mut self, other: &CurrentTotal) {
        self.counted = self.counted.plus(other.counted);
        self.missing.extend(other.missing.iter().cloned());
    }

    pub(crate) fn negated(mut self) -> Self {
        self.counted = self.counted.negated();
        self
    }

    /// The amount as a row shows it, for totals that add rounded rows.
    pub(crate) fn rounded(mut self) -> Self {
        self.counted = CurrentAmount::base(self.counted.minor());
        self
    }

    /// What could be counted, in minor units.
    pub(crate) fn minor(&self) -> i64 {
        self.counted.minor()
    }

    /// Whether an amount is missing from [`Self::minor`].
    pub(crate) fn incomplete(&self) -> bool {
        !self.missing.is_empty()
    }

    /// The currencies without a rate, in alphabetical order.
    pub(crate) fn missing_rates(&self) -> Vec<String> {
        self.missing.iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rates() -> CurrentRates {
        CurrentRates(HashMap::from([("KZT".to_owned(), 1.0), ("USD".to_owned(), 0.4)]))
    }

    #[test]
    fn an_amount_without_a_rate_is_left_out_and_named() {
        let rates = rates();
        let mut total = CurrentTotal::base(1000);
        total.add(&rates.convert(100, "usd "));
        assert_eq!((total.minor(), total.incomplete()), (1040, false));
        total.add(&rates.convert(500, "GEL"));
        total.add(&rates.convert(500, " eur"));
        assert_eq!((total.minor(), total.incomplete()), (1040, true));
        assert_eq!(total.missing_rates(), ["EUR", "GEL"]);
        assert_eq!(total.negated().minor(), -1040);
    }

    #[test]
    fn a_base_total_goes_back_to_another_currency() {
        let rates = rates();
        let mut total = CurrentTotal::base(1000);
        assert_eq!(rates.convert_back(&total, "usd").minor(), 2500);
        assert_eq!(rates.convert_back(&total, "EUR").missing_rates(), ["EUR"]);
        assert!(!rates.convert_back(&CurrentTotal::default(), "EUR").incomplete());
        total.add(&rates.convert(1, "GEL"));
        assert_eq!(rates.convert_back(&total, "USD").missing_rates(), ["GEL"]);
    }

    #[test]
    fn nothing_needs_no_rate() {
        assert!(!rates().convert(0, "EUR").incomplete());
    }

    #[test]
    fn the_total_is_rounded_not_each_amount() {
        let mut total = CurrentTotal::default();
        for _ in 0..3 {
            let row = rates().convert(1, "USD");
            assert_eq!(row.minor(), 0);
            total.add(&row);
        }
        assert_eq!(total.minor(), 1);
    }
}
