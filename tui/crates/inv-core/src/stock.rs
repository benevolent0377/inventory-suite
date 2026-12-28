//! Stock posting rules, mirrored from the backend so the UI can reject bad
//! input before a round-trip. The backend remains the authority.
use std::fmt;

use crate::{Overflow, Qty};

/// The kinds of stock posting the backend supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PostingKind {
    /// `POST /api/movements` type `receipt`: adds stock.
    Receipt,
    /// `POST /api/movements` type `issue`: removes stock, may not go negative.
    Issue,
    /// `POST /api/movements` type `adjustment`. The backend only accepts a
    /// positive quantity here, so this is an upward correction; use `Issue`
    /// for a downward one.
    Adjust,
    /// `POST /api/stock/remove` as a sale (feeds sales reports).
    Sale,
    /// `POST /api/stock/remove` with `liquidated = true`.
    Liquidation,
}

impl PostingKind {
    pub const ALL: [Self; 5] = [
        Self::Receipt,
        Self::Issue,
        Self::Adjust,
        Self::Sale,
        Self::Liquidation,
    ];

    /// Single-letter code typed into the "Type" field.
    pub const fn code(self) -> char {
        match self {
            Self::Receipt => 'R',
            Self::Issue => 'I',
            Self::Adjust => 'A',
            Self::Sale => 'S',
            Self::Liquidation => 'L',
        }
    }

    pub fn from_code(code: char) -> Option<Self> {
        let upper = code.to_ascii_uppercase();
        Self::ALL.into_iter().find(|k| k.code() == upper)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Receipt => "Receipt",
            Self::Issue => "Issue",
            Self::Adjust => "Adjust (+)",
            Self::Sale => "Sale",
            Self::Liquidation => "Liquidation",
        }
    }

    pub const fn removes_stock(self) -> bool {
        matches!(self, Self::Issue | Self::Sale | Self::Liquidation)
    }

    /// Signed effect of posting `qty` on on-hand.
    pub fn delta(self, qty: Qty) -> Result<Qty, Overflow> {
        if self.removes_stock() {
            qty.checked_neg()
        } else {
            Ok(qty)
        }
    }

    /// Validate a posting against the last known on-hand (if any).
    pub fn validate(self, qty: Qty, on_hand: Option<Qty>) -> Result<(), PostingError> {
        if !qty.is_positive() {
            return Err(PostingError::QuantityNotPositive);
        }
        if let Some(on_hand) = on_hand
            && self.removes_stock()
            && on_hand < qty
        {
            return Err(PostingError::InsufficientStock {
                on_hand,
                requested: qty,
            });
        }
        Ok(())
    }
}

impl fmt::Display for PostingKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.label())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PostingError {
    #[error("quantity must be greater than zero")]
    QuantityNotPositive,
    #[error("insufficient stock: {on_hand} on hand, {requested} requested")]
    InsufficientStock { on_hand: Qty, requested: Qty },
}

/// Replenishment status as computed by `GET /api/logistics`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StockStatus {
    OutOfStock,
    Critical,
    Low,
    NotTracked,
    Healthy,
}

impl StockStatus {
    pub fn from_api(raw: &str) -> Option<Self> {
        match raw {
            "out_of_stock" | "out" => Some(Self::OutOfStock),
            "critical" => Some(Self::Critical),
            "low" => Some(Self::Low),
            "not_tracked" => Some(Self::NotTracked),
            "healthy" | "ok" => Some(Self::Healthy),
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::OutOfStock => "OUT",
            Self::Critical => "CRIT",
            Self::Low => "LOW",
            Self::NotTracked => "n/t",
            Self::Healthy => "OK",
        }
    }

    /// Needs reordering.
    pub const fn is_short(self) -> bool {
        matches!(self, Self::OutOfStock | Self::Critical | Self::Low)
    }
}

/// Receiving state of a purchase-order line. The backend adds the line's
/// quantity to stock only while it is both checked in *and* processed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LineState {
    pub checked_in: bool,
    pub processed: bool,
}

impl LineState {
    pub const fn in_stock(self) -> bool {
        self.checked_in && self.processed
    }

    /// Stock change caused by moving from `self` to `next` for a line of `qty`.
    pub fn stock_effect(self, next: Self, qty: Qty) -> Result<Qty, Overflow> {
        match (self.in_stock(), next.in_stock()) {
            (false, true) => Ok(qty),
            (true, false) => qty.checked_neg(),
            _ => Ok(Qty::ZERO),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn q(units: i64) -> Qty {
        Qty::from_units(units).unwrap()
    }

    #[test]
    fn posting_codes_roundtrip() {
        for kind in PostingKind::ALL {
            assert_eq!(PostingKind::from_code(kind.code()), Some(kind));
            assert_eq!(
                PostingKind::from_code(kind.code().to_ascii_lowercase()),
                Some(kind)
            );
        }
        assert_eq!(PostingKind::from_code('x'), None);
    }

    #[test]
    fn posting_validation() {
        assert_eq!(
            PostingKind::Receipt.validate(Qty::ZERO, None),
            Err(PostingError::QuantityNotPositive)
        );
        assert_eq!(
            PostingKind::Adjust.validate(q(-1), None),
            Err(PostingError::QuantityNotPositive)
        );
        assert!(PostingKind::Receipt.validate(q(5), Some(Qty::ZERO)).is_ok());
        assert!(PostingKind::Sale.validate(q(5), Some(q(5))).is_ok());
        assert_eq!(
            PostingKind::Issue.validate(q(6), Some(q(5))),
            Err(PostingError::InsufficientStock {
                on_hand: q(5),
                requested: q(6)
            })
        );
        // Unknown on-hand defers to the server.
        assert!(PostingKind::Liquidation.validate(q(6), None).is_ok());
    }

    #[test]
    fn status_parse() {
        assert_eq!(
            StockStatus::from_api("out_of_stock"),
            Some(StockStatus::OutOfStock)
        );
        assert_eq!(StockStatus::from_api("weird"), None);
        assert!(StockStatus::Low.is_short());
        assert!(!StockStatus::NotTracked.is_short());
    }

    fn any_state() -> impl Strategy<Value = LineState> {
        (any::<bool>(), any::<bool>()).prop_map(|(checked_in, processed)| LineState {
            checked_in,
            processed,
        })
    }

    proptest! {
        /// Whatever toggles happen, total stock effect equals qty if the line
        /// ends in stock and zero otherwise (no double counting).
        #[test]
        fn line_toggles_never_double_count(
            toggles in proptest::collection::vec(any::<bool>(), 0..40),
            milli in 1_i64..1_000_000,
        ) {
            let qty = Qty::from_milli(milli);
            let mut state = LineState::default();
            let mut total = Qty::ZERO;
            for toggle_checkin in toggles {
                let mut next = state;
                if toggle_checkin { next.checked_in = !next.checked_in } else { next.processed = !next.processed }
                total = total.checked_add(state.stock_effect(next, qty).unwrap()).unwrap();
                state = next;
            }
            let expected = if state.in_stock() { qty } else { Qty::ZERO };
            prop_assert_eq!(total, expected);
        }

        #[test]
        fn delta_sign_matches_kind(milli in 1_i64..1_000_000, idx in 0_usize..5) {
            let kind = PostingKind::ALL[idx];
            let delta = kind.delta(Qty::from_milli(milli)).unwrap();
            prop_assert_eq!(delta.is_negative(), kind.removes_stock());
        }

        #[test]
        fn transitions_from_any_state(a in any_state(), b in any_state(), milli in 1_i64..1000) {
            let qty = Qty::from_milli(milli);
            let there = a.stock_effect(b, qty).unwrap();
            let back = b.stock_effect(a, qty).unwrap();
            prop_assert_eq!(there.checked_add(back).unwrap(), Qty::ZERO);
        }
    }
}
