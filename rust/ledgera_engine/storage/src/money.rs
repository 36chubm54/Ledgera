//! Money arithmetic in integer minor units (cents).
//!
//! Stored amounts already carry two decimals, so a sum of minor units is exact. Amounts at
//! the current rate are different: the legacy Python contract (`Report.total_current`)
//! multiplies each amount by the rate without rounding, adds the products and rounds only
//! the total. [`CurrentSum`] keeps that rule without `f64` drift by adding the products in
//! billionths of a minor unit and rounding once.

/// Billionths of a minor unit per minor unit: the precision of a current-rate product.
const RATE_SCALE: i128 = 1_000_000_000;

/// An `f64` money value with two decimals, as stored, in minor units.
pub(crate) fn to_minor(value: f64) -> i64 {
    (value * 100.0).round() as i64
}

/// A rate as an integer number of billionths.
fn rate_scaled(rate: f64) -> i128 {
    (rate * RATE_SCALE as f64).round() as i128
}

/// Rounds billionths of a minor unit to minor units, half away from zero.
fn round_scaled(value: i128) -> i64 {
    let half = RATE_SCALE / 2;
    let rounded = if value >= 0 {
        (value + half) / RATE_SCALE
    } else {
        -((-value + half) / RATE_SCALE)
    };
    rounded as i64
}

/// `amount_minor × rate`, kept exact until it is rounded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CurrentAmount(i128);

impl CurrentAmount {
    pub(crate) fn at_rate(amount_minor: i64, rate: f64) -> Self {
        Self(i128::from(amount_minor) * rate_scaled(rate))
    }

    /// An amount already in the base currency.
    pub(crate) fn base(amount_minor: i64) -> Self {
        Self(i128::from(amount_minor) * RATE_SCALE)
    }

    pub(crate) fn negated(self) -> Self {
        Self(-self.0)
    }

    /// This amount alone, rounded to minor units (what one row shows).
    pub(crate) fn minor(self) -> i64 {
        round_scaled(self.0)
    }
}

/// A running total of current-rate amounts, rounded only when read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CurrentSum(i128);

impl CurrentSum {
    pub(crate) fn add(&mut self, amount: CurrentAmount) {
        self.0 += amount.0;
    }

    pub(crate) fn add_sum(&mut self, other: CurrentSum) {
        self.0 += other.0;
    }

    pub(crate) fn negated(self) -> Self {
        Self(-self.0)
    }

    pub(crate) fn minor(self) -> i64 {
        round_scaled(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_minor_reads_stored_two_decimal_values() {
        assert_eq!(to_minor(10.01), 1001);
        assert_eq!(to_minor(-0.29), -29);
        assert_eq!(to_minor(0.1 + 0.2), 30);
    }

    #[test]
    fn rounds_half_away_from_zero() {
        assert_eq!(CurrentAmount::at_rate(1, 0.5).minor(), 1);
        assert_eq!(CurrentAmount::at_rate(-1, 0.5).minor(), -1);
        assert_eq!(CurrentAmount::at_rate(1, 0.49).minor(), 0);
    }

    #[test]
    fn sum_rounds_the_total_not_each_row() {
        // 0.01 × 0.4 three times: each row shows 0.00, the total is 0.012 → 0.01.
        let mut sum = CurrentSum::default();
        for _ in 0..3 {
            let row = CurrentAmount::at_rate(1, 0.4);
            assert_eq!(row.minor(), 0);
            sum.add(row);
        }
        assert_eq!(sum.minor(), 1);
    }

    #[test]
    fn matches_the_unrounded_f64_total() {
        let rows = [
            (12_345_i64, 503.17),
            (999, 4.8931),
            (-250, 1.0849),
            (77, 0.0071),
        ];
        let mut sum = CurrentSum::default();
        let mut float_total = 0.0;
        for (minor, rate) in rows {
            sum.add(CurrentAmount::at_rate(minor, rate));
            float_total += minor as f64 / 100.0 * rate;
        }
        assert_eq!(sum.minor(), (float_total * 100.0).round() as i64);
        assert_eq!(CurrentAmount::base(-1234).minor(), -1234);
    }
}
