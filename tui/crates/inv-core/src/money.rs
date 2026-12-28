use std::fmt;

use crate::decimal::{format_fixed, is_partial_fixed, parse_fixed};
use crate::{Overflow, ParseError, Qty};

/// Money in minor units (cents). Never a float.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Money(i64);

impl Money {
    pub const ZERO: Self = Self(0);
    pub const SCALE: u32 = 2;

    pub const fn from_cents(cents: i64) -> Self {
        Self(cents)
    }

    pub const fn cents(self) -> i64 {
        self.0
    }

    pub fn parse(input: &str) -> Result<Self, ParseError> {
        parse_fixed(input, Self::SCALE).map(Self)
    }

    /// Whether `partial` could still become a valid amount while typing.
    pub fn is_partial(partial: &str, allow_negative: bool) -> bool {
        is_partial_fixed(partial, Self::SCALE, allow_negative)
    }

    pub fn checked_add(self, other: Self) -> Result<Self, Overflow> {
        self.0.checked_add(other.0).map(Self).ok_or(Overflow)
    }

    pub fn checked_sub(self, other: Self) -> Result<Self, Overflow> {
        self.0.checked_sub(other.0).map(Self).ok_or(Overflow)
    }

    /// Unit price × quantity, rounded half-to-even to the cent. This is the
    /// only place money is multiplied by a quantity (SPEC §3.1).
    pub fn extend(self, qty: Qty) -> Result<Self, Overflow> {
        let product = i128::from(self.0) * i128::from(qty.milli());
        let divisor = i128::from(Qty::FACTOR);
        let quotient = product.div_euclid(divisor);
        let remainder = product.rem_euclid(divisor);
        let twice = remainder * 2;
        let rounded = if twice > divisor || (twice == divisor && quotient % 2 != 0) {
            quotient + 1
        } else {
            quotient
        };
        i64::try_from(rounded).map(Self).map_err(|_| Overflow)
    }

    /// Gross margin in basis points, `(price - cost) / price`. `None` when price is zero.
    pub fn margin_bp(price: Self, cost: Self) -> Option<i64> {
        if price.0 == 0 {
            return None;
        }
        let diff = i128::from(price.0) - i128::from(cost.0);
        i64::try_from(diff * 10_000 / i128::from(price.0)).ok()
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&format_fixed(self.0, Self::SCALE, Self::SCALE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn display_and_parse() {
        assert_eq!(Money::parse("5.95").unwrap().to_string(), "5.95");
        assert_eq!(Money::from_cents(-1).to_string(), "-0.01");
        assert_eq!(format!("{:>8}", Money::from_cents(1250)), "   12.50");
    }

    #[test]
    fn extend_rounds_half_even() {
        let price = Money::from_cents(5); // 0.05
        // 0.05 * 0.5 = 0.025 -> 0.02 (half-even)
        assert_eq!(
            price.extend(Qty::from_milli(500)).unwrap(),
            Money::from_cents(2)
        );
        // 0.05 * 1.5 = 0.075 -> 0.08
        assert_eq!(
            price.extend(Qty::from_milli(1500)).unwrap(),
            Money::from_cents(8)
        );
        // negative quantities round symmetrically toward even
        assert_eq!(
            price.extend(Qty::from_milli(-500)).unwrap(),
            Money::from_cents(-2)
        );
        assert_eq!(
            Money::from_cents(1999)
                .extend(Qty::from_milli(3000))
                .unwrap(),
            Money::from_cents(5997)
        );
    }

    #[test]
    fn margin() {
        assert_eq!(
            Money::margin_bp(Money::from_cents(1000), Money::from_cents(250)),
            Some(7500)
        );
        assert_eq!(Money::margin_bp(Money::ZERO, Money::from_cents(250)), None);
    }

    proptest! {
        #[test]
        fn parse_display_roundtrip(cents in -1_000_000_000_000_i64..1_000_000_000_000) {
            let m = Money::from_cents(cents);
            prop_assert_eq!(Money::parse(&m.to_string()), Ok(m));
        }

        #[test]
        fn extend_by_whole_units_is_exact(cents in -1_000_000_i64..1_000_000, units in -1000_i64..1000) {
            let got = Money::from_cents(cents).extend(Qty::from_milli(units * 1000)).unwrap();
            prop_assert_eq!(got.cents(), cents * units);
        }

        #[test]
        fn extend_error_is_at_most_half_cent(cents in -1_000_000_i64..1_000_000, milli in -1_000_000_i64..1_000_000) {
            let got = i128::from(Money::from_cents(cents).extend(Qty::from_milli(milli)).unwrap().cents());
            let exact_x1000 = i128::from(cents) * i128::from(milli);
            prop_assert!((got * 1000 - exact_x1000).abs() <= 500);
        }

        #[test]
        fn add_sub_inverse(a in i64::MIN/4..i64::MAX/4, b in i64::MIN/4..i64::MAX/4) {
            let (a, b) = (Money::from_cents(a), Money::from_cents(b));
            prop_assert_eq!(a.checked_add(b).unwrap().checked_sub(b).unwrap(), a);
        }
    }
}
