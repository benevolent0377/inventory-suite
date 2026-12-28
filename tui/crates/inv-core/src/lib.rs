//! Pure inventory domain types. No IO, no HTTP, no UI.
//!
//! Money and quantities are fixed-point integers (SPEC §3.1). The backend speaks
//! JSON floats; conversion happens once, at the `inv-api` boundary.
#![forbid(unsafe_code)]

mod decimal;
pub mod ids;
pub mod money;
pub mod qty;
pub mod stock;

pub use decimal::ParseError;
pub use ids::{IdError, OrderId, OrderItemId, ProductId, Sku, VendorId};
pub use money::Money;
pub use qty::Qty;
pub use stock::{LineState, PostingError, PostingKind, StockStatus};

/// Overflow in checked fixed-point arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("arithmetic overflow")]
pub struct Overflow;
