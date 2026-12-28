use std::fmt;

use crate::decimal::{format_fixed, is_partial_fixed, parse_fixed};
use crate::{Overflow, ParseError};

/// Quantity in thousandths (3 implied decimals). Never a float.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Qty(i64);

impl Qty {
    pub const ZERO: Self = Self(0);
    pub const SCALE: u32 = 3;
    pub const FACTOR: i64 = 1000;

    pub const fn from_milli(milli: i64) -> Self {
        Self(milli)
    }

    pub const fn milli(self) -> i64 {
        self.0
    }

    pub fn from_units(units: i64) -> Result<Self, Overflow> {
        units.checked_mul(Self::FACTOR).map(Self).ok_or(Overflow)
    }

    pub fn parse(input: &str) -> Result<Self, ParseError> {
        parse_fixed(input, Self::SCALE).map(Self)
    }

    pub fn is_partial(partial: &str, allow_negative: bool) -> bool {
        is_partial_fixed(partial, Self::SCALE, allow_negative)
    }

    pub const fn is_positive(self) -> bool {
        self.0 > 0
    }

    pub const fn is_negative(self) -> bool {
        self.0 < 0
    }

    #[must_use]
    pub const fn abs(self) -> Self {
        Self(self.0.saturating_abs())
    }

    pub fn checked_add(self, other: Self) -> Result<Self, Overflow> {
        self.0.checked_add(other.0).map(Self).ok_or(Overflow)
    }

    pub fn checked_sub(self, other: Self) -> Result<Self, Overflow> {
        self.0.checked_sub(other.0).map(Self).ok_or(Overflow)
    }

    pub fn checked_neg(self) -> Result<Self, Overflow> {
        self.0.checked_neg().map(Self).ok_or(Overflow)
    }
}

impl fmt::Display for Qty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&format_fixed(self.0, Self::SCALE, 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn display() {
        assert_eq!(Qty::from_milli(12_000).to_string(), "12");
        assert_eq!(Qty::from_milli(1_500).to_string(), "1.5");
        assert_eq!(Qty::from_milli(-125).to_string(), "-0.125");
    }

    proptest! {
        #[test]
        fn roundtrip(milli in -1_000_000_000_000_i64..1_000_000_000_000) {
            let q = Qty::from_milli(milli);
            prop_assert_eq!(Qty::parse(&q.to_string()), Ok(q));
        }

        #[test]
        fn sum_is_order_independent(values in proptest::collection::vec(-1_000_000_i64..1_000_000, 0..50)) {
            let forward = values.iter().try_fold(Qty::ZERO, |acc, v| acc.checked_add(Qty::from_milli(*v))).unwrap();
            let backward = values.iter().rev().try_fold(Qty::ZERO, |acc, v| acc.checked_add(Qty::from_milli(*v))).unwrap();
            prop_assert_eq!(forward, backward);
        }
    }
}
