//! Messages in, commands out (Elm loop, SPEC §3.3). `update()` never does IO;
//! it returns `Cmd`s which the runtime executes and answers with `Response`s.
use crossterm::event::KeyEvent;
use inv_api::ApiError;
use inv_api::model::{
    Logistics, Movement, Order, Product, ProductInput, User, Vendor, VendorInput,
};
use inv_core::{OrderId, OrderItemId, PostingKind, ProductId, Qty, Sku, VendorId};

// Messages are short-lived; boxing variants would only add noise.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum Msg {
    Key(KeyEvent),
    /// ~100 ms heartbeat; drives the "Working..." indicator.
    Tick,
    Response(Response),
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cmd {
    Api(Request),
    /// Write a report to the reports directory under `name`.
    Export {
        name: String,
        contents: String,
    },
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineFlag {
    CheckedIn,
    Processed,
}

/// A backend call. Clone-able so a failed call can be retried verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Login {
        username: String,
        passkey: String,
    },
    LoadProducts,
    LoadVendors,
    LoadOnHand(ProductId),
    LoadInquiry(ProductId),
    /// Create (`id: None`) or update. For updates, `expected` is the record as
    /// loaded; if the server copy differs, the save is refused as a conflict
    /// (the backend has no row versions, so we compare contents).
    SaveProduct {
        id: Option<ProductId>,
        input: ProductInput,
        expected: Option<Product>,
    },
    DeleteProduct(ProductId),
    SaveVendor {
        id: Option<VendorId>,
        input: VendorInput,
        expected: Option<Vendor>,
    },
    DeleteVendor(VendorId),
    PostStock {
        kind: PostingKind,
        id: ProductId,
        sku: Sku,
        qty: Qty,
        reference: String,
    },
    LoadOrders,
    SetLine {
        order: OrderId,
        line: OrderItemId,
        flag: LineFlag,
        value: bool,
    },
    LoadLogistics,
}

impl Request {
    /// What the user sees in "Working..." / failure messages.
    pub const fn describe(&self) -> &'static str {
        match self {
            Self::Login { .. } => "sign in",
            Self::LoadProducts => "load items",
            Self::LoadVendors => "load vendors",
            Self::LoadOnHand(_) => "load on-hand",
            Self::LoadInquiry(_) => "load item history",
            Self::SaveProduct { .. } => "save item",
            Self::DeleteProduct(_) => "delete item",
            Self::SaveVendor { .. } => "save vendor",
            Self::DeleteVendor(_) => "delete vendor",
            Self::PostStock { .. } => "post stock",
            Self::LoadOrders => "load orders",
            Self::SetLine { .. } => "update order line",
            Self::LoadLogistics => "load stock status",
        }
    }
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Response {
    LoggedIn(User),
    Products(Vec<Product>),
    Vendors(Vec<Vendor>),
    OnHand(ProductId, Qty),
    Inquiry {
        id: ProductId,
        on_hand: Qty,
        movements: Vec<Movement>,
    },
    ProductSaved(Product),
    /// Someone else changed the record since it was loaded; here is theirs.
    ProductConflict(Product),
    ProductDeleted(ProductId),
    VendorSaved(Vendor),
    VendorConflict(Vendor),
    VendorDeleted(VendorId),
    StockPosted {
        kind: PostingKind,
        id: ProductId,
        sku: Sku,
        qty: Qty,
        on_hand: Option<Qty>,
    },
    Orders(Vec<Order>),
    OrderUpdated(Order),
    Logistics(Logistics),
    Exported(String),
    ExportFailed(String),
    Failed {
        request: Request,
        error: ApiError,
    },
}
