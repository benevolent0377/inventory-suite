//! Screens are enum variants on a navigation stack; `Esc` pops (SPEC §3.3).
use ratatui::Frame;
use ratatui::layout::Rect;

use crate::app::{ConfirmTag, Ctx, Fx};
use crate::cmd::Response;
use crate::keymap::Action;

mod adjust;
mod inquiry;
mod item;
mod login;
mod menu;
mod orders;
mod stock;
mod vendor;

pub use adjust::AdjustScreen;
pub use inquiry::InquiryScreen;
pub use item::ItemScreen;
pub use login::LoginScreen;
pub use menu::{MenuScreen, Target};
pub use orders::OrdersScreen;
pub use stock::StockScreen;
pub use vendor::VendorScreen;

/// Behaviour every screen provides. Default methods are no-ops.
pub trait View {
    fn title(&self) -> &'static str;
    /// Actions to advertise in the status bar, most important first.
    fn hints(&self) -> Vec<Action>;
    /// Right-hand status-bar context, e.g. `Item: AURO-001`.
    fn context(&self) -> String {
        String::new()
    }
    fn on_enter(&mut self, _ctx: &Ctx<'_>, _fx: &mut Fx) {}
    fn handle(&mut self, action: Action, ctx: &Ctx<'_>, fx: &mut Fx);
    fn on_response(&mut self, _resp: &Response, _ctx: &Ctx<'_>, _fx: &mut Fx) {}
    fn on_confirm(&mut self, _tag: ConfirmTag, _yes: bool, _ctx: &Ctx<'_>, _fx: &mut Fx) {}
    fn is_dirty(&self) -> bool {
        false
    }
    fn render(&self, frame: &mut Frame<'_>, area: Rect, ctx: &Ctx<'_>);
}

#[derive(Debug, Clone)]
pub enum Screen {
    Login(LoginScreen),
    Menu(MenuScreen),
    Item(ItemScreen),
    Vendor(VendorScreen),
    Adjust(AdjustScreen),
    Inquiry(InquiryScreen),
    Stock(StockScreen),
    Orders(OrdersScreen),
}

impl Screen {
    pub fn view(&self) -> &dyn View {
        match self {
            Self::Login(s) => s,
            Self::Menu(s) => s,
            Self::Item(s) => s,
            Self::Vendor(s) => s,
            Self::Adjust(s) => s,
            Self::Inquiry(s) => s,
            Self::Stock(s) => s,
            Self::Orders(s) => s,
        }
    }

    pub fn view_mut(&mut self) -> &mut dyn View {
        match self {
            Self::Login(s) => s,
            Self::Menu(s) => s,
            Self::Item(s) => s,
            Self::Vendor(s) => s,
            Self::Adjust(s) => s,
            Self::Inquiry(s) => s,
            Self::Stock(s) => s,
            Self::Orders(s) => s,
        }
    }

    pub fn open(target: Target) -> Self {
        match target {
            Target::Items => Self::Item(ItemScreen::new()),
            Target::Adjustments => Self::Adjust(AdjustScreen::new()),
            Target::Inquiry => Self::Inquiry(InquiryScreen::new(None)),
            Target::StockStatus => Self::Stock(StockScreen::new(false)),
            Target::Vendors => Self::Vendor(VendorScreen::new()),
            Target::Orders => Self::Orders(OrdersScreen::new()),
            Target::Reorder => Self::Stock(StockScreen::new(true)),
        }
    }

    pub fn title(&self) -> &'static str {
        self.view().title()
    }

    pub fn hints(&self) -> Vec<Action> {
        self.view().hints()
    }

    pub fn context(&self) -> String {
        self.view().context()
    }

    pub fn is_dirty(&self) -> bool {
        self.view().is_dirty()
    }

    pub fn on_enter(&mut self, ctx: &Ctx<'_>, fx: &mut Fx) {
        self.view_mut().on_enter(ctx, fx);
    }

    pub fn handle(&mut self, action: Action, ctx: &Ctx<'_>, fx: &mut Fx) {
        self.view_mut().handle(action, ctx, fx);
    }

    pub fn on_response(&mut self, resp: &Response, ctx: &Ctx<'_>, fx: &mut Fx) {
        self.view_mut().on_response(resp, ctx, fx);
    }

    pub fn on_confirm(&mut self, tag: ConfirmTag, yes: bool, ctx: &Ctx<'_>, fx: &mut Fx) {
        self.view_mut().on_confirm(tag, yes, ctx, fx);
    }

    pub fn render(&self, frame: &mut Frame<'_>, area: Rect, ctx: &Ctx<'_>) {
        self.view().render(frame, area, ctx);
    }
}

/// Shared helper: draw a lookup over the whole frame if one is open.
pub(crate) fn render_lookup(
    lookup: Option<&crate::widgets::lookup::Lookup>,
    frame: &mut Frame<'_>,
    ctx: &Ctx<'_>,
) {
    if let Some(l) = lookup {
        l.render(frame, frame.area(), ctx.theme);
    }
}

/// Item lookup rows from the cache.
pub(crate) fn item_lookup(ctx: &Ctx<'_>, initial: &str) -> crate::widgets::lookup::Lookup {
    use crate::widgets::lookup::{Column, Lookup, LookupRow};
    let rows = ctx
        .cache
        .products()
        .iter()
        .map(|p| LookupRow {
            key: p.sku.as_str().to_owned(),
            cols: vec![
                p.sku.as_str().to_owned(),
                p.name.clone(),
                p.vendor_item_id.clone(),
            ],
        })
        .collect();
    let cols = vec![
        Column {
            title: "Item #",
            width: 14,
            contains: false,
        },
        Column {
            title: "Description",
            width: 30,
            contains: true,
        },
        Column {
            title: "Vendor item",
            width: 12,
            contains: false,
        },
    ];
    Lookup::new("Items", cols, rows, initial)
}

pub(crate) fn vendor_lookup(ctx: &Ctx<'_>, initial: &str) -> crate::widgets::lookup::Lookup {
    use crate::widgets::lookup::{Column, Lookup, LookupRow};
    let rows = ctx
        .cache
        .vendors()
        .iter()
        .map(|v| LookupRow {
            key: v.id.to_string(),
            cols: vec![v.id.to_string(), v.name.clone(), v.phone.clone()],
        })
        .collect();
    let cols = vec![
        Column {
            title: "Vendor #",
            width: 8,
            contains: false,
        },
        Column {
            title: "Name",
            width: 30,
            contains: true,
        },
        Column {
            title: "Phone",
            width: 14,
            contains: false,
        },
    ];
    Lookup::new("Vendors", cols, rows, initial)
}

/// Bordered block used by every screen body.
pub(crate) fn frame_block<'a>(title: &'a str, ctx: &Ctx<'_>) -> ratatui::widgets::Block<'a> {
    use ratatui::widgets::{Block, Borders};
    Block::default()
        .borders(Borders::ALL)
        .border_style(ctx.theme.border())
        .title(format!(" {title} "))
        .title_style(ctx.theme.title())
}
