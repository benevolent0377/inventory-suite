//! Orders / Receiving. Lines go into stock when both checked in (F7) and
//! processed (F8), the same two-step flow the web app uses.
use inv_api::model::Order;
use inv_core::{LineState, OrderId};
use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Row, Table, TableState};

use super::{View, frame_block};
use crate::app::{Ctx, Fx};
use crate::cmd::{LineFlag, Request, Response};
use crate::keymap::Action;

const VISIBLE: usize = 15;
const LINES_VISIBLE: usize = 12;

#[derive(Debug, Clone)]
pub struct OrdersScreen {
    orders: Vec<Order>,
    loaded: bool,
    show_fulfilled: bool,
    selected: usize,
    offset: usize,
    /// Order being received, and the highlighted line.
    detail: Option<(OrderId, usize)>,
    busy_line: bool,
}

impl Default for OrdersScreen {
    fn default() -> Self {
        Self::new()
    }
}

fn yn(b: bool) -> &'static str {
    if b { "Y" } else { "-" }
}

impl OrdersScreen {
    pub const fn new() -> Self {
        Self {
            orders: Vec::new(),
            loaded: false,
            show_fulfilled: false,
            selected: 0,
            offset: 0,
            detail: None,
            busy_line: false,
        }
    }

    fn visible(&self) -> Vec<&Order> {
        self.orders
            .iter()
            .filter(|o| self.show_fulfilled || !o.fulfilled)
            .collect()
    }

    fn current(&self) -> Option<&Order> {
        let (id, _) = self.detail?;
        self.orders.iter().find(|o| o.id == id)
    }

    fn toggle(&mut self, flag: LineFlag, fx: &mut Fx) {
        if self.busy_line {
            return fx.info("Still updating the previous line...");
        }
        let Some((_, idx)) = self.detail else { return };
        let Some(order) = self.current() else { return };
        let Some(line) = order.lines.get(idx) else {
            return;
        };
        let value = match flag {
            LineFlag::CheckedIn => !line.state.checked_in,
            LineFlag::Processed => !line.state.processed,
        };
        let next = match flag {
            LineFlag::CheckedIn => LineState {
                checked_in: value,
                ..line.state
            },
            LineFlag::Processed => LineState {
                processed: value,
                ..line.state
            },
        };
        let effect = line
            .state
            .stock_effect(next, line.quantity)
            .unwrap_or_default();
        let what = match flag {
            LineFlag::CheckedIn => {
                if value {
                    "Checking in"
                } else {
                    "Un-checking"
                }
            }
            LineFlag::Processed => {
                if value {
                    "Processing"
                } else {
                    "Un-processing"
                }
            }
        };
        let stock = if effect.is_positive() {
            format!("; adds {effect} to stock")
        } else if effect.is_negative() {
            format!("; removes {} from stock", effect.abs())
        } else {
            String::new()
        };
        fx.info(format!(
            "{what} {}{stock}...",
            if line.sku.is_empty() {
                "line"
            } else {
                &line.sku
            }
        ));
        fx.request(Request::SetLine {
            order: order.id,
            line: line.id,
            flag,
            value,
        });
        self.busy_line = true;
    }

    fn move_list(&mut self, delta: isize) {
        let last = self.visible().len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(delta).min(last);
        if self.selected < self.offset {
            self.offset = self.selected;
        } else if self.selected >= self.offset + VISIBLE {
            self.offset = self.selected + 1 - VISIBLE;
        }
    }

    fn render_list(&self, frame: &mut Frame<'_>, inner: Rect, ctx: &Ctx<'_>) {
        let theme = ctx.theme;
        let rows = self.visible();
        let open = self.orders.iter().filter(|o| !o.fulfilled).count();
        let summary = format!(
            "{open} open order(s){}. Enter to receive.",
            if self.show_fulfilled {
                ", fulfilled shown"
            } else {
                ""
            }
        );
        frame.render_widget(
            Paragraph::new(Line::raw(summary)),
            Rect { height: 1, ..inner },
        );
        let header = Row::new(vec![
            "PO #",
            "Date",
            "Vendor",
            "Lines",
            "In stk",
            "     Total",
            "Status",
        ])
        .style(theme.header());
        let body = rows.iter().skip(self.offset).take(VISIBLE).map(|o| {
            Row::new(vec![
                o.id.to_string(),
                o.order_date
                    .as_ref()
                    .map(inv_api::model::Timestamp::date)
                    .unwrap_or_default(),
                o.vendor_name.clone().unwrap_or_default(),
                format!("{:>5}", o.lines.len()),
                format!("{:>6}", o.lines_in_stock()),
                format!("{:>10}", o.total_cost.to_string()),
                (if o.fulfilled { "Filled" } else { "Open" }).to_owned(),
            ])
        });
        let widths = [
            Constraint::Length(6),
            Constraint::Length(10),
            Constraint::Min(14),
            Constraint::Length(5),
            Constraint::Length(6),
            Constraint::Length(10),
            Constraint::Length(6),
        ];
        let mut state = TableState::default()
            .with_selected((!rows.is_empty()).then_some(self.selected.saturating_sub(self.offset)));
        let table = Table::new(body, widths)
            .header(header)
            .row_highlight_style(theme.selected());
        frame.render_stateful_widget(
            table,
            Rect {
                y: inner.y + 2,
                height: inner.height.saturating_sub(2),
                ..inner
            },
            &mut state,
        );
        if rows.is_empty() {
            let msg = if self.loaded {
                "No open orders. F3 shows fulfilled orders."
            } else {
                "Loading..."
            };
            frame.render_widget(
                Paragraph::new(Line::styled(msg, theme.read_only())),
                Rect {
                    y: inner.y + 4,
                    height: 1,
                    ..inner
                },
            );
        }
    }

    fn render_detail(
        order: &Order,
        line_idx: usize,
        frame: &mut Frame<'_>,
        inner: Rect,
        ctx: &Ctx<'_>,
    ) {
        let theme = ctx.theme;
        let head = vec![
            Line::raw(format!(
                "PO {}  {}  {}  by {}",
                order.id,
                order
                    .order_date
                    .as_ref()
                    .map(inv_api::model::Timestamp::date)
                    .unwrap_or_default(),
                order.vendor_name.as_deref().unwrap_or("(no vendor)"),
                order.placed_by,
            )),
            Line::raw(format!(
                "Tracking: {}   Total: {}   {} of {} line(s) in stock{}",
                if order.tracking_number.is_empty() {
                    "-"
                } else {
                    &order.tracking_number
                },
                order.total_cost,
                order.lines_in_stock(),
                order.lines.len(),
                if order.fulfilled { "   FULFILLED" } else { "" }
            )),
        ];
        frame.render_widget(Paragraph::new(head), Rect { height: 2, ..inner });
        let header = Row::new(vec![
            "Item #",
            "Description",
            "      Qty",
            "      Cost",
            "Rcv",
            "Prc",
            "Expected",
        ])
        .style(theme.header());
        let offset = line_idx.saturating_sub(LINES_VISIBLE - 1);
        let body = order
            .lines
            .iter()
            .skip(offset)
            .take(LINES_VISIBLE)
            .map(|l| {
                Row::new(vec![
                    l.sku.clone(),
                    l.name.clone(),
                    format!("{:>9}", l.quantity.to_string()),
                    format!("{:>10}", l.unit_cost.to_string()),
                    format!(" {}", yn(l.state.checked_in)),
                    format!(" {}", yn(l.state.processed)),
                    l.expected
                        .as_ref()
                        .map(inv_api::model::Timestamp::date)
                        .unwrap_or_default(),
                ])
            });
        let widths = [
            Constraint::Length(10),
            Constraint::Min(12),
            Constraint::Length(9),
            Constraint::Length(10),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(10),
        ];
        let mut state = TableState::default().with_selected(Some(line_idx - offset));
        let table = Table::new(body, widths)
            .header(header)
            .row_highlight_style(theme.selected());
        frame.render_stateful_widget(
            table,
            Rect {
                y: inner.y + 3,
                height: inner.height.saturating_sub(4),
                ..inner
            },
            &mut state,
        );
        if let Some(line) = order.lines.get(line_idx) {
            let who = [
                (!line.checked_in_by.is_empty())
                    .then(|| format!("received by {}", line.checked_in_by)),
                (!line.processed_by.is_empty())
                    .then(|| format!("processed by {}", line.processed_by)),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ");
            let footer = Line::styled(who, theme.read_only());
            frame.render_widget(
                Paragraph::new(footer),
                Rect {
                    y: inner.y + inner.height.saturating_sub(1),
                    height: 1,
                    ..inner
                },
            );
        }
    }
}

impl View for OrdersScreen {
    fn title(&self) -> &'static str {
        "Orders / Receiving"
    }

    fn hints(&self) -> Vec<Action> {
        if self.detail.is_some() {
            vec![
                Action::Help,
                Action::CheckIn,
                Action::Process,
                Action::Refresh,
                Action::Back,
            ]
        } else {
            vec![Action::Help, Action::Toggle, Action::Refresh, Action::Back]
        }
    }

    fn context(&self) -> String {
        self.detail
            .map_or_else(String::new, |(id, _)| format!("PO: {id}"))
    }

    fn on_enter(&mut self, _ctx: &Ctx<'_>, fx: &mut Fx) {
        fx.request(Request::LoadOrders);
    }

    fn handle(&mut self, action: Action, _ctx: &Ctx<'_>, fx: &mut Fx) {
        #[allow(clippy::cast_possible_wrap)]
        let page = VISIBLE as isize;
        if let Some((id, idx)) = self.detail {
            let count = self.current().map_or(0, |o| o.lines.len());
            let last = count.saturating_sub(1);
            match action {
                Action::Up => self.detail = Some((id, idx.saturating_sub(1))),
                Action::Down => self.detail = Some((id, (idx + 1).min(last))),
                Action::Home => self.detail = Some((id, 0)),
                Action::End => self.detail = Some((id, last)),
                Action::CheckIn => self.toggle(LineFlag::CheckedIn, fx),
                Action::Process => self.toggle(LineFlag::Processed, fx),
                Action::Refresh => fx.request(Request::LoadOrders),
                Action::Back => self.detail = None,
                _ => {}
            }
            return;
        }
        match action {
            Action::Up => self.move_list(-1),
            Action::Down => self.move_list(1),
            Action::PageUp => self.move_list(-page),
            Action::PageDown => self.move_list(page),
            Action::Home => self.move_list(isize::MIN / 2),
            Action::End => self.move_list(isize::MAX / 2),
            Action::Enter => {
                if let Some(order) = self.visible().get(self.selected) {
                    if order.lines.is_empty() {
                        fx.info("This order has no lines.");
                    } else {
                        self.detail = Some((order.id, 0));
                    }
                }
            }
            Action::Toggle => {
                self.show_fulfilled = !self.show_fulfilled;
                self.selected = 0;
                self.offset = 0;
            }
            Action::Refresh => fx.request(Request::LoadOrders),
            Action::Back => fx.pop = true,
            _ => {}
        }
    }

    fn on_response(&mut self, resp: &Response, _ctx: &Ctx<'_>, fx: &mut Fx) {
        match resp {
            Response::Orders(orders) => {
                self.orders.clone_from(orders);
                self.loaded = true;
                self.selected = self.selected.min(self.visible().len().saturating_sub(1));
                self.offset = self.offset.min(self.selected);
                if self.detail.is_some() && self.current().is_none() {
                    self.detail = None;
                    fx.info("That order no longer exists.");
                }
            }
            Response::OrderUpdated(order) => {
                self.busy_line = false;
                if let Some(slot) = self.orders.iter_mut().find(|o| o.id == order.id) {
                    *slot = order.clone();
                }
                if let Some((_, idx)) = self.detail
                    && let Some(line) = order.lines.get(idx)
                {
                    let state = if line.state.in_stock() {
                        "in stock"
                    } else {
                        "not in stock"
                    };
                    fx.info(format!(
                        "Line {} updated: {state}.",
                        if line.sku.is_empty() { "?" } else { &line.sku }
                    ));
                }
                if order.fulfilled {
                    fx.info(format!("PO {} fully received.", order.id));
                }
            }
            Response::Failed {
                request: Request::SetLine { .. },
                ..
            } => self.busy_line = false,
            _ => {}
        }
    }

    fn render(&self, frame: &mut Frame<'_>, area: Rect, ctx: &Ctx<'_>) {
        let block = frame_block("Orders / Receiving", ctx);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        match (self.detail, self.current()) {
            (Some((_, idx)), Some(order)) => Self::render_detail(order, idx, frame, inner, ctx),
            _ => self.render_list(frame, inner, ctx),
        }
    }
}
