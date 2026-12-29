//! Item Inquiry: read-only view of an item, its on-hand and movement history.
use inv_api::model::{Movement, Product};
use inv_core::{ProductId, Qty};
use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Row, Table};

use super::{View, frame_block, item_lookup, render_lookup};
use crate::app::{Ctx, Fx};
use crate::cmd::{Request, Response};
use crate::keymap::Action;
use crate::widgets::field::{Field, Kind};
use crate::widgets::form::{LABEL_WIDTH, field_line};
use crate::widgets::lookup::{Lookup, LookupOutcome};

#[derive(Debug, Clone)]
pub struct InquiryScreen {
    key: Field,
    product: Option<ProductId>,
    on_hand: Option<Qty>,
    movements: Vec<Movement>,
    loaded: bool,
    scroll: usize,
    lookup: Option<Lookup>,
}

const HISTORY_ROWS: usize = 11;

impl InquiryScreen {
    pub fn new(product: Option<ProductId>) -> Self {
        Self {
            key: Field::new("Item #", Kind::Text, 20)
                .with_lookup()
                .max_len(inv_core::Sku::MAX_LEN),
            product,
            on_hand: None,
            movements: Vec::new(),
            loaded: false,
            scroll: 0,
            lookup: None,
        }
    }

    fn show(&mut self, p: &Product, fx: &mut Fx) {
        self.key.set(p.sku.as_str());
        self.product = Some(p.id);
        self.on_hand = None;
        self.movements.clear();
        self.loaded = false;
        self.scroll = 0;
        fx.request(Request::LoadInquiry(p.id));
    }

    fn resolve(&mut self, ctx: &Ctx<'_>, fx: &mut Fx) {
        match ctx.cache.product_by_sku(self.key.trimmed()).cloned() {
            Some(p) => self.show(&p, fx),
            None => fx.error(format!(
                "Item {} not found (F2 to look up).",
                self.key.trimmed()
            )),
        }
    }

    fn scroll_by(&mut self, delta: isize) {
        let max = self.movements.len().saturating_sub(HISTORY_ROWS);
        self.scroll = self.scroll.saturating_add_signed(delta).min(max);
    }
}

impl View for InquiryScreen {
    fn title(&self) -> &'static str {
        "Item Inquiry"
    }

    fn hints(&self) -> Vec<Action> {
        vec![
            Action::Help,
            Action::Lookup,
            Action::Refresh,
            Action::PageDown,
            Action::Back,
        ]
    }

    fn context(&self) -> String {
        if self.key.is_empty() {
            String::new()
        } else {
            format!("Item: {}", self.key.trimmed())
        }
    }

    fn on_enter(&mut self, ctx: &Ctx<'_>, fx: &mut Fx) {
        fx.request(Request::LoadProducts);
        if let Some(id) = self.product {
            if let Some(p) = ctx.cache.product(id) {
                self.key.set(p.sku.as_str());
            }
            fx.request(Request::LoadInquiry(id));
        }
    }

    fn handle(&mut self, action: Action, ctx: &Ctx<'_>, fx: &mut Fx) {
        if let Some(lookup) = self.lookup.as_mut() {
            match lookup.handle(action) {
                LookupOutcome::Pending => {}
                LookupOutcome::Cancelled => self.lookup = None,
                LookupOutcome::Chosen(key) => {
                    self.lookup = None;
                    self.key.set(key);
                    self.resolve(ctx, fx);
                }
            }
            return;
        }
        #[allow(clippy::cast_possible_wrap)]
        let page = HISTORY_ROWS as isize;
        match action {
            Action::Char(c) => {
                if !self.key.input(c) {
                    fx.reject("character");
                }
            }
            Action::Backspace => {
                self.key.backspace();
            }
            Action::ClearField => self.key.clear(),
            Action::Enter => self.resolve(ctx, fx),
            Action::Lookup => self.lookup = Some(item_lookup(ctx, self.key.trimmed())),
            Action::Refresh => {
                if let Some(id) = self.product {
                    fx.request(Request::LoadInquiry(id));
                }
            }
            Action::Up => self.scroll_by(-1),
            Action::Down => self.scroll_by(1),
            Action::PageUp => self.scroll_by(-page),
            Action::PageDown => self.scroll_by(page),
            Action::Home => self.scroll = 0,
            Action::End => self.scroll_by(isize::MAX / 2),
            Action::Back => fx.pop = true,
            _ => {}
        }
    }

    fn on_response(&mut self, resp: &Response, ctx: &Ctx<'_>, _fx: &mut Fx) {
        if matches!(resp, Response::Products(_))
            && self.key.is_empty()
            && let Some(p) = self.product.and_then(|id| ctx.cache.product(id))
        {
            self.key.set(p.sku.as_str());
        }
        if let Response::Inquiry {
            id,
            on_hand,
            movements,
        } = resp
            && Some(*id) == self.product
        {
            self.on_hand = Some(*on_hand);
            self.movements.clone_from(movements);
            self.loaded = true;
            self.scroll = 0;
        }
    }

    #[allow(clippy::too_many_lines)] // straight-line layout code
    fn render(&self, frame: &mut Frame<'_>, area: Rect, ctx: &Ctx<'_>) {
        let theme = ctx.theme;
        let block = frame_block("Item Inquiry", ctx);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let inner = Rect {
            x: inner.x + 1,
            width: inner.width.saturating_sub(2),
            ..inner
        };
        let focused = self.lookup.is_none();
        frame.render_widget(
            Paragraph::new(field_line(&self.key, "", focused, theme)),
            Rect { height: 1, ..inner },
        );
        if focused {
            let typed = u16::try_from(self.key.value().chars().count())
                .unwrap_or(0)
                .min(self.key.width);
            frame.set_cursor_position((inner.x + LABEL_WIDTH + 1 + typed, inner.y));
        }

        let Some(p) = self.product.and_then(|id| ctx.cache.product(id)) else {
            let msg = Line::styled("Enter an item # or press F2.", theme.read_only());
            frame.render_widget(
                Paragraph::new(msg),
                Rect {
                    y: inner.y + 2,
                    height: 1,
                    ..inner
                },
            );
            render_lookup(self.lookup.as_ref(), frame, ctx);
            return;
        };
        let on_hand = self
            .on_hand
            .map_or_else(|| "...".to_owned(), |q| q.to_string());
        let vendor = ctx.cache.vendor_name(p.vendor_id);
        let details = vec![
            Line::raw(format!(
                "{}  ({})",
                p.name,
                if p.category.is_empty() {
                    "no category"
                } else {
                    &p.category
                }
            )),
            Line::raw(format!(
                "Vendor: {vendor:<28} Vendor item #: {}",
                p.vendor_item_id
            )),
            Line::raw(format!(
                "Price: {:>10}   Cost: {:>10}   On hand: {on_hand:>8} {}   Min: {}",
                p.price.to_string(),
                p.cost.to_string(),
                p.unit,
                p.required_backstock
            )),
        ];
        frame.render_widget(
            Paragraph::new(details),
            Rect {
                y: inner.y + 2,
                height: 3,
                ..inner
            },
        );

        let hist_area = Rect {
            y: inner.y + 6,
            height: inner.height.saturating_sub(6),
            ..inner
        };
        if !self.loaded {
            frame.render_widget(
                Paragraph::new(Line::styled("Loading history...", theme.read_only())),
                hist_area,
            );
        } else if self.movements.is_empty() {
            frame.render_widget(
                Paragraph::new(Line::styled("No movements recorded.", theme.read_only())),
                hist_area,
            );
        } else {
            let rows = self
                .movements
                .iter()
                .skip(self.scroll)
                .take(HISTORY_ROWS)
                .map(|m| {
                    Row::new(vec![
                        m.created_at
                            .as_ref()
                            .map(ToString::to_string)
                            .unwrap_or_default(),
                        m.kind.clone(),
                        format!("{:>9}", m.quantity.to_string()),
                        m.reference.clone(),
                    ])
                });
            let header =
                Row::new(vec!["Date", "Type", "      Qty", "Reference"]).style(theme.header());
            let widths = [
                Constraint::Length(17),
                Constraint::Length(12),
                Constraint::Length(10),
                Constraint::Min(10),
            ];
            let title = format!(
                "History {}-{} of {}",
                self.scroll + 1,
                (self.scroll + HISTORY_ROWS).min(self.movements.len()),
                self.movements.len()
            );
            frame.render_widget(
                Paragraph::new(Line::styled(title, theme.read_only())),
                Rect {
                    height: 1,
                    ..hist_area
                },
            );
            let table_area = Rect {
                y: hist_area.y + 1,
                height: hist_area.height.saturating_sub(1),
                ..hist_area
            };
            frame.render_widget(Table::new(rows, widths).header(header), table_area);
        }
        render_lookup(self.lookup.as_ref(), frame, ctx);
    }
}
