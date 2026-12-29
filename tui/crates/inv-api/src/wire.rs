//! JSON shapes exactly as the FastAPI schemas define them (`backend/app/schemas.py`),
//! plus the one place floats are converted to and from fixed-point.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

use inv_core::{
    LineState, Money, OrderId, OrderItemId, ProductId, Qty, Sku, StockStatus, VendorId,
};
use serde::{Deserialize, Serialize};

use crate::ApiError;
use crate::model::{
    Logistics, LogisticsItem, Movement, Order, OrderLine, Product, ProductInput, StockRow,
    Timestamp, User, Vendor, VendorInput,
};

// ---- float boundary -------------------------------------------------------

fn scaled(value: f64, factor: f64, what: &str) -> Result<i64, ApiError> {
    let scaled = (value * factor).round();
    // i64::MAX as f64 rounds up to 2^63, so compare with strict bounds.
    if !scaled.is_finite() || scaled >= 9.2e18 || scaled <= -9.2e18 {
        return Err(ApiError::InvalidResponse(format!(
            "{what} out of range: {value}"
        )));
    }
    Ok(scaled as i64)
}

pub(crate) fn money(value: f64) -> Result<Money, ApiError> {
    scaled(value, 100.0, "amount").map(Money::from_cents)
}

pub(crate) fn qty(value: f64) -> Result<Qty, ApiError> {
    scaled(value, 1000.0, "quantity").map(Qty::from_milli)
}

pub(crate) fn money_f64(value: Money) -> f64 {
    value.cents() as f64 / 100.0
}

pub(crate) fn qty_f64(value: Qty) -> f64 {
    value.milli() as f64 / 1000.0
}

fn sku(raw: &str) -> Result<Sku, ApiError> {
    Sku::new(raw).map_err(|e| ApiError::InvalidResponse(format!("item # '{raw}': {e}")))
}

fn ts(raw: Option<String>) -> Option<Timestamp> {
    raw.filter(|s| !s.is_empty()).map(Timestamp)
}

// ---- auth -----------------------------------------------------------------

#[derive(Serialize)]
pub(crate) struct LoginRequest<'a> {
    pub username: &'a str,
    pub passkey: &'a str,
}

#[derive(Deserialize)]
pub(crate) struct TokenResponse {
    pub access_token: String,
    pub user: UserDto,
}

#[derive(Deserialize)]
pub(crate) struct UserDto {
    id: i64,
    name: String,
    username: String,
    #[serde(default)]
    is_admin: bool,
}

impl From<UserDto> for User {
    fn from(d: UserDto) -> Self {
        Self {
            id: d.id,
            name: d.name,
            username: d.username,
            is_admin: d.is_admin,
        }
    }
}

// ---- products ---------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct ProductDto {
    id: i64,
    sku: String,
    name: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    unit: String,
    #[serde(default)]
    price: f64,
    #[serde(default)]
    cost: f64,
    last_price: Option<f64>,
    #[serde(default)]
    required_backstock: f64,
    #[serde(default)]
    order_overhead_days: f64,
    #[serde(default)]
    order_overhead_months: f64,
    #[serde(default)]
    duplicate_item_numbers: Option<Vec<String>>,
    vendor_id: Option<i64>,
    #[serde(default)]
    vendor_item_id: Option<String>,
}

impl TryFrom<ProductDto> for Product {
    type Error = ApiError;

    fn try_from(d: ProductDto) -> Result<Self, ApiError> {
        Ok(Self {
            id: ProductId::new(d.id),
            sku: sku(&d.sku)?,
            name: d.name,
            category: d.category,
            description: d.description,
            unit: d.unit,
            price: money(d.price)?,
            cost: money(d.cost)?,
            last_price: d.last_price.map(money).transpose()?,
            required_backstock: qty(d.required_backstock)?,
            overhead_days: qty(d.order_overhead_days)?,
            overhead_months: qty(d.order_overhead_months)?,
            duplicate_item_numbers: d.duplicate_item_numbers.unwrap_or_default(),
            vendor_id: d.vendor_id.map(VendorId::new),
            vendor_item_id: d.vendor_item_id.unwrap_or_default(),
        })
    }
}

#[derive(Serialize)]
pub(crate) struct ProductBody<'a> {
    sku: &'a str,
    name: &'a str,
    category: &'a str,
    description: &'a str,
    unit: &'a str,
    price: f64,
    cost: f64,
    required_backstock: f64,
    order_overhead_days: f64,
    order_overhead_months: f64,
    duplicate_item_numbers: &'a [String],
    vendor_id: i64,
    vendor_item_id: &'a str,
}

impl<'a> From<&'a ProductInput> for ProductBody<'a> {
    fn from(p: &'a ProductInput) -> Self {
        Self {
            sku: p.sku.as_str(),
            name: &p.name,
            category: &p.category,
            description: &p.description,
            unit: &p.unit,
            price: money_f64(p.price),
            cost: money_f64(p.cost),
            required_backstock: qty_f64(p.required_backstock),
            order_overhead_days: qty_f64(p.overhead_days),
            order_overhead_months: qty_f64(p.overhead_months),
            duplicate_item_numbers: &p.duplicate_item_numbers,
            vendor_id: p.vendor_id.get(),
            vendor_item_id: &p.vendor_item_id,
        }
    }
}

// ---- vendors ----------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct VendorDto {
    id: i64,
    name: String,
    #[serde(default)]
    contact_name: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    phone: Option<String>,
    #[serde(default)]
    address: Option<String>,
    #[serde(default)]
    notes: Option<String>,
}

impl From<VendorDto> for Vendor {
    fn from(d: VendorDto) -> Self {
        Self {
            id: VendorId::new(d.id),
            name: d.name,
            contact_name: d.contact_name.unwrap_or_default(),
            email: d.email.unwrap_or_default(),
            phone: d.phone.unwrap_or_default(),
            address: d.address.unwrap_or_default(),
            notes: d.notes.unwrap_or_default(),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct VendorBody<'a> {
    name: &'a str,
    contact_name: &'a str,
    email: &'a str,
    phone: &'a str,
    address: &'a str,
    notes: &'a str,
}

impl<'a> From<&'a VendorInput> for VendorBody<'a> {
    fn from(v: &'a VendorInput) -> Self {
        Self {
            name: &v.name,
            contact_name: &v.contact_name,
            email: &v.email,
            phone: &v.phone,
            address: &v.address,
            notes: &v.notes,
        }
    }
}

// ---- stock & movements --------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct StockDto {
    product_id: i64,
    on_hand: f64,
    #[serde(default)]
    reserved: f64,
}

impl TryFrom<StockDto> for StockRow {
    type Error = ApiError;

    fn try_from(d: StockDto) -> Result<Self, ApiError> {
        Ok(Self {
            product_id: ProductId::new(d.product_id),
            on_hand: qty(d.on_hand)?,
            reserved: qty(d.reserved)?,
        })
    }
}

#[derive(Deserialize)]
pub(crate) struct MovementDto {
    id: i64,
    movement_type: String,
    product_id: i64,
    quantity: f64,
    #[serde(default)]
    reference: Option<String>,
    created_at: Option<String>,
}

impl TryFrom<MovementDto> for Movement {
    type Error = ApiError;

    fn try_from(d: MovementDto) -> Result<Self, ApiError> {
        Ok(Self {
            id: d.id,
            kind: d.movement_type,
            product_id: ProductId::new(d.product_id),
            quantity: qty(d.quantity)?,
            reference: d.reference.unwrap_or_default(),
            created_at: ts(d.created_at),
        })
    }
}

#[derive(Serialize)]
pub(crate) struct MovementBody<'a> {
    pub movement_type: &'a str,
    pub product_id: i64,
    pub quantity: f64,
    pub reference: &'a str,
}

#[derive(Serialize)]
pub(crate) struct StockRemoveBody<'a> {
    pub product_sku: &'a str,
    pub quantity: f64,
    pub reason: &'a str,
    pub liquidated: bool,
}

// ---- orders -------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct OrderDto {
    id: i64,
    placed_by: String,
    order_date: Option<String>,
    vendor_id: Option<i64>,
    vendor_name: Option<String>,
    #[serde(default)]
    tracking_number: Option<String>,
    #[serde(default)]
    total_cost: f64,
    #[serde(default)]
    fulfilled: bool,
    #[serde(default)]
    items: Vec<OrderItemDto>,
}

#[derive(Deserialize)]
pub(crate) struct OrderItemDto {
    id: i64,
    product_id: i64,
    #[serde(default)]
    product_sku: String,
    #[serde(default)]
    product_name: String,
    #[serde(default)]
    product_vendor_item_id: String,
    quantity: f64,
    expected_arrival_date: Option<String>,
    #[serde(default)]
    checked_in: bool,
    #[serde(default)]
    checked_in_by: String,
    #[serde(default)]
    processed: bool,
    #[serde(default)]
    processed_by: String,
    #[serde(default)]
    unit_cost: f64,
}

impl TryFrom<OrderDto> for Order {
    type Error = ApiError;

    fn try_from(d: OrderDto) -> Result<Self, ApiError> {
        let lines = d
            .items
            .into_iter()
            .map(|i| {
                Ok(OrderLine {
                    id: OrderItemId::new(i.id),
                    product_id: ProductId::new(i.product_id),
                    sku: i.product_sku,
                    name: i.product_name,
                    vendor_item_id: i.product_vendor_item_id,
                    quantity: qty(i.quantity)?,
                    unit_cost: money(i.unit_cost)?,
                    expected: ts(i.expected_arrival_date),
                    state: LineState {
                        checked_in: i.checked_in,
                        processed: i.processed,
                    },
                    checked_in_by: i.checked_in_by,
                    processed_by: i.processed_by,
                })
            })
            .collect::<Result<Vec<_>, ApiError>>()?;
        Ok(Self {
            id: OrderId::new(d.id),
            placed_by: d.placed_by,
            order_date: ts(d.order_date),
            vendor_id: d.vendor_id.map(VendorId::new),
            vendor_name: d.vendor_name,
            tracking_number: d.tracking_number.unwrap_or_default(),
            total_cost: money(d.total_cost)?,
            fulfilled: d.fulfilled,
            lines,
        })
    }
}

#[derive(Serialize)]
pub(crate) struct CheckedInBody {
    pub checked_in: bool,
}

#[derive(Serialize)]
pub(crate) struct ProcessedBody {
    pub processed: bool,
}

// ---- logistics ----------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct LogisticsDto {
    total_items: i64,
    total_on_hand: f64,
    total_inventory_cost: f64,
    items: Vec<LogisticsItemDto>,
}

#[derive(Deserialize)]
pub(crate) struct LogisticsItemDto {
    product_id: i64,
    sku: String,
    name: String,
    vendor_name: Option<String>,
    #[serde(default)]
    on_hand: f64,
    #[serde(default)]
    required_backstock: f64,
    #[serde(default)]
    shortage: f64,
    #[serde(default)]
    order_quantity: f64,
    #[serde(default)]
    cost: f64,
    #[serde(default)]
    price: f64,
    status: String,
}

impl TryFrom<LogisticsDto> for Logistics {
    type Error = ApiError;

    fn try_from(d: LogisticsDto) -> Result<Self, ApiError> {
        let items = d
            .items
            .into_iter()
            .map(|i| {
                Ok(LogisticsItem {
                    product_id: ProductId::new(i.product_id),
                    sku: i.sku,
                    name: i.name,
                    vendor_name: i.vendor_name,
                    on_hand: qty(i.on_hand)?,
                    required: qty(i.required_backstock)?,
                    shortage: qty(i.shortage)?,
                    order_quantity: qty(i.order_quantity)?,
                    cost: money(i.cost)?,
                    price: money(i.price)?,
                    status: StockStatus::from_api(&i.status),
                })
            })
            .collect::<Result<Vec<_>, ApiError>>()?;
        Ok(Self {
            total_items: d.total_items,
            total_on_hand: qty(d.total_on_hand)?,
            total_inventory_cost: money(d.total_inventory_cost)?,
            items,
        })
    }
}

// ---- errors -------------------------------------------------------------------

/// FastAPI error bodies: `{"detail": "text"}` or, for 422, a list of
/// `{"loc": [...], "msg": "..."}`.
pub(crate) fn error_detail(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    match value.get("detail")? {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Array(items) => {
            let msgs: Vec<String> = items
                .iter()
                .filter_map(|i| {
                    let msg = i.get("msg")?.as_str()?;
                    let field = i
                        .get("loc")
                        .and_then(|l| l.as_array())
                        .and_then(|l| l.last())
                        .and_then(|f| f.as_str());
                    Some(field.map_or_else(|| msg.to_owned(), |f| format!("{f}: {msg}")))
                })
                .collect();
            (!msgs.is_empty()).then(|| msgs.join("; "))
        }
        other => Some(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_boundary_rounds_to_nearest() {
        assert_eq!(money(5.95).unwrap(), Money::from_cents(595));
        assert_eq!(
            money(619.609_999_999_999_9).unwrap(),
            Money::from_cents(61961)
        );
        assert_eq!(money(0.1 + 0.2).unwrap(), Money::from_cents(30));
        assert_eq!(qty(-112.0).unwrap(), Qty::from_milli(-112_000));
        assert!(money(f64::NAN).is_err());
        assert!(money(f64::INFINITY).is_err());
        assert!(qty(1e300).is_err());
        assert!((money_f64(Money::from_cents(595)) - 5.95).abs() < f64::EPSILON);
    }

    #[test]
    fn decodes_real_product_json() {
        let json = r#"{"sku":"190","name":"Fish","category":"food","description":"","unit":"each","price":5.95,"cost":0.5,"required_backstock":100.0,"order_overhead_days":6.0,"order_overhead_months":0.0,"duplicate_item_numbers":[],"vendor_id":1,"vendor_item_id":"FSH-6947","id":1,"last_price":2.95,"created_at":"2026-10-15T01:33:30"}"#;
        let p = Product::try_from(serde_json::from_str::<ProductDto>(json).unwrap()).unwrap();
        assert_eq!(p.sku.as_str(), "190");
        assert_eq!(p.price, Money::from_cents(595));
        assert_eq!(p.last_price, Some(Money::from_cents(295)));
        assert_eq!(p.required_backstock, Qty::from_milli(100_000));
        assert_eq!(p.vendor_id, Some(VendorId::new(1)));
    }

    #[test]
    fn decodes_order_json() {
        let json = r#"{"id":266,"placed_by":"bjorn","order_date":"2026-11-21T04:53:26","vendor_id":6,"vendor_name":"VoltEdge","tracking_number":"34343","total_cost":93.64,"status":"open","fulfilled":false,"created_at":"2026-11-21T04:53:26","items":[{"id":1019,"product_id":23,"product_sku":"VOLTS-023","product_name":"Item 3","product_vendor_item_id":"VE-E5SB","quantity":1.0,"expected_arrival_date":null,"checked_in":true,"checked_in_by":"x","checked_in_at":null,"processed":false,"processed_by":"","processed_at":null,"unit_cost":93.64}]}"#;
        let o = Order::try_from(serde_json::from_str::<OrderDto>(json).unwrap()).unwrap();
        assert_eq!(o.total_cost, Money::from_cents(9364));
        assert_eq!(o.lines.len(), 1);
        assert!(o.lines[0].state.checked_in);
        assert_eq!(o.order_date.unwrap().short(), "2026-11-21 04:53");
    }

    #[test]
    fn error_details() {
        assert_eq!(
            error_detail(r#"{"detail":"SKU already exists"}"#).as_deref(),
            Some("SKU already exists")
        );
        assert_eq!(
            error_detail(r#"{"detail":[{"loc":["body","vendor_id"],"msg":"Field required"}]}"#)
                .as_deref(),
            Some("vendor_id: Field required")
        );
        assert_eq!(error_detail("<html>"), None);
    }
}
