//! Domain-typed views of backend resources. No floats.
use std::fmt;

use inv_core::{
    LineState, Money, OrderId, OrderItemId, ProductId, Qty, Sku, StockStatus, VendorId,
};

/// Server timestamp as sent (naive UTC ISO-8601). Kept verbatim; only
/// formatted for display.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Timestamp(pub String);

impl Timestamp {
    /// `2026-10-28T12:46:01.6` -> `2026-10-28 12:46`.
    pub fn short(&self) -> String {
        self.0
            .chars()
            .take(16)
            .map(|c| if c == 'T' { ' ' } else { c })
            .collect()
    }

    /// Date part only.
    pub fn date(&self) -> String {
        self.0.chars().take(10).collect()
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.short())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub username: String,
    pub is_admin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Product {
    pub id: ProductId,
    pub sku: Sku,
    pub name: String,
    pub category: String,
    pub description: String,
    pub unit: String,
    pub price: Money,
    pub cost: Money,
    pub last_price: Option<Money>,
    pub required_backstock: Qty,
    pub overhead_days: Qty,
    pub overhead_months: Qty,
    pub duplicate_item_numbers: Vec<String>,
    pub vendor_id: Option<VendorId>,
    pub vendor_item_id: String,
}

/// Body for creating or replacing a product (`POST`/`PUT /api/products`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductInput {
    pub sku: Sku,
    pub name: String,
    pub category: String,
    pub description: String,
    pub unit: String,
    pub price: Money,
    pub cost: Money,
    pub required_backstock: Qty,
    pub overhead_days: Qty,
    pub overhead_months: Qty,
    pub duplicate_item_numbers: Vec<String>,
    /// The backend requires a vendor on every product.
    pub vendor_id: VendorId,
    /// Blank lets the backend generate one.
    pub vendor_item_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vendor {
    pub id: VendorId,
    pub name: String,
    pub contact_name: String,
    pub email: String,
    pub phone: String,
    pub address: String,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VendorInput {
    pub name: String,
    pub contact_name: String,
    pub email: String,
    pub phone: String,
    pub address: String,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockRow {
    pub product_id: ProductId,
    pub on_hand: Qty,
    pub reserved: Qty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Movement {
    pub id: i64,
    pub kind: String,
    pub product_id: ProductId,
    /// Signed as stored by the server. Note the backend is inconsistent:
    /// `/stock/remove` stores sales negative, `/movements` stores issues positive.
    pub quantity: Qty,
    pub reference: String,
    pub created_at: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    pub id: OrderId,
    pub placed_by: String,
    pub order_date: Option<Timestamp>,
    pub vendor_id: Option<VendorId>,
    pub vendor_name: Option<String>,
    pub tracking_number: String,
    pub total_cost: Money,
    pub fulfilled: bool,
    pub lines: Vec<OrderLine>,
}

impl Order {
    pub fn lines_in_stock(&self) -> usize {
        self.lines.iter().filter(|l| l.state.in_stock()).count()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderLine {
    pub id: OrderItemId,
    pub product_id: ProductId,
    /// May be empty if the product was deleted after ordering.
    pub sku: String,
    pub name: String,
    pub vendor_item_id: String,
    pub quantity: Qty,
    pub unit_cost: Money,
    pub expected: Option<Timestamp>,
    pub state: LineState,
    pub checked_in_by: String,
    pub processed_by: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logistics {
    pub total_items: i64,
    pub total_on_hand: Qty,
    pub total_inventory_cost: Money,
    /// Sorted by the server, most urgent first.
    pub items: Vec<LogisticsItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogisticsItem {
    pub product_id: ProductId,
    pub sku: String,
    pub name: String,
    pub vendor_name: Option<String>,
    pub on_hand: Qty,
    pub required: Qty,
    pub shortage: Qty,
    pub order_quantity: Qty,
    pub cost: Money,
    pub price: Money,
    pub status: Option<StockStatus>,
}
