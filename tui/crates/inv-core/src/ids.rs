//! Validated identifiers. Raw strings/ints never cross module boundaries.
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IdError {
    #[error("item # is required")]
    EmptySku,
    #[error("item # may be at most {max} characters")]
    SkuTooLong { max: usize },
    #[error("item # may not contain control characters")]
    SkuControlChar,
    #[error("'{0}' is not a valid number")]
    NotANumber(String),
}

/// Item number (the backend's `sku`). The backend accepts free text and existing
/// data contains plain numeric SKUs, so case is preserved; we only reject what
/// can't be typed or displayed in a fixed-width field.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Sku(String);

impl Sku {
    pub const MAX_LEN: usize = 40;

    pub fn new(raw: &str) -> Result<Self, IdError> {
        let value = raw.trim();
        if value.is_empty() {
            return Err(IdError::EmptySku);
        }
        if value.chars().count() > Self::MAX_LEN {
            return Err(IdError::SkuTooLong { max: Self::MAX_LEN });
        }
        if value.chars().any(char::is_control) {
            return Err(IdError::SkuControlChar);
        }
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Sku {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

macro_rules! int_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(i64);

        impl $name {
            pub const fn new(value: i64) -> Self {
                Self(value)
            }

            pub const fn get(self) -> i64 {
                self.0
            }

            pub fn parse(raw: &str) -> Result<Self, IdError> {
                raw.trim()
                    .parse::<i64>()
                    .ok()
                    .filter(|v| *v > 0)
                    .map(Self)
                    .ok_or_else(|| IdError::NotANumber(raw.trim().to_owned()))
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(&self.0, f)
            }
        }
    };
}

int_id!(
    /// Backend surrogate key of a product.
    ProductId
);
int_id!(
    /// Vendor number.
    VendorId
);
int_id!(
    /// Purchase order number.
    OrderId
);
int_id!(
    /// Line id within an order.
    OrderItemId
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sku_rules() {
        assert_eq!(Sku::new("  AURO-001 ").unwrap().as_str(), "AURO-001");
        assert_eq!(Sku::new("190").unwrap().as_str(), "190");
        assert_eq!(Sku::new("   "), Err(IdError::EmptySku));
        assert_eq!(Sku::new("a\tb"), Err(IdError::SkuControlChar));
        assert!(matches!(
            Sku::new(&"x".repeat(41)),
            Err(IdError::SkuTooLong { .. })
        ));
    }

    #[test]
    fn int_ids() {
        assert_eq!(VendorId::parse(" 12 ").unwrap().get(), 12);
        assert!(VendorId::parse("0").is_err());
        assert!(VendorId::parse("abc").is_err());
    }
}
