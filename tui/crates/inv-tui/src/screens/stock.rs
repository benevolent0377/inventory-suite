//! Stock Status / Reorder Report (SPEC §5.6): server-computed logistics in a
//! scrollable grid; F3 toggles "short only", F6 exports fixed-width text.
use inv_api::model::{Logistics, LogisticsItem};
use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Row, Table, TableState};

use super::{InquiryScreen, Screen, View, frame_block};
use crate::app::{Ctx, Fx};
use crate::cmd::{Request, Response};
use crate::keymap::Action;

#[derive(Debug, Clone)]
pub struct StockScreen {
    data: Option<Logistics>,
    short_only: bool,
    selected: usize,
    offset: usize,
    reorder: bool,
}

impl StockScreen {
    pub const fn new(reorder: bool) -> Self {
        Self {
            data: None,
            short_only: reorder,
            selected: 0,
            offset: 0,
            reorder,
        }
    }

    fn rows(&self) -> Vec<&LogisticsItem> {
        self.data.as_ref().map_or_else(Vec::new, |d| {
            d.items
                .iter()
                .filter(|i| {
                    !self.short_only || i.status.is_some_and(inv_core::StockStatus::is_short)
                })
                .collect()
        })
    }

    fn move_by(&mut self, delta: isize, visible: usize) {
        let last = self.rows().len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(delta).min(last);
        if self.selected < self.offset {
            self.offset = self.selected;
        } else if self.selected >= self.offset + visible {
            self.offset = self.selected + 1 - visible;
        }
    }
}

const VISIBLE: usize = 15;

fn status_label(i: &LogisticsItem) -> &'static str {
    i.status.map_or("?", |s| s.label())
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_owned()
    } else {
        s.chars().take(n.saturating_sub(1)).chain(['…']).collect()
    }
}

/// 80-column plain-text report, suitable for printing.
pub fn report_text(data: &Logistics, short_only: bool, title: &str, user: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!("{title:<60}{:>20}\n", format!("by {user}")));
    out.push_str(&"=".repeat(80));
    out.push('\n');
    out.push_str(&format!(
        "{:<14} {:<26} {:>9} {:>9} {:>9} {:>4}\n",
        "Item #", "Description", "On hand", "Min", "Short", "Stat"
    ));
    out.push_str(&"-".repeat(80));
    out.push('\n');
    let mut count = 0;
    for i in data
        .items
        .iter()
        .filter(|i| !short_only || i.status.is_some_and(inv_core::StockStatus::is_short))
    {
        count += 1;
        out.push_str(&format!(
            "{:<14} {:<26} {:>9} {:>9} {:>9} {:>4}\n",
            truncate(&i.sku, 14),
            truncate(&i.name, 26),
            i.on_hand.to_string(),
            i.required.to_string(),
            i.shortage.to_string(),
            status_label(i)
        ));
    }
    out.push_str(&"-".repeat(80));
    out.push('\n');
    out.push_str(&format!(
        "{count} line(s).  Items on file: {}\nTotal on hand: {}   Inventory at cost: {}\n",
        data.total_items, data.total_on_hand, data.total_inventory_cost
    ));
    out
}

impl View for StockScreen {
    fn title(&self) -> &'static str {
        if self.reorder {
            "Reorder Report"
        } else {
            "Stock Status"
        }
    }

    fn hints(&self) -> Vec<Action> {
        vec![
            Action::Help,
            Action::Toggle,
            Action::Export,
            Action::Refresh,
            Action::Back,
        ]
    }

    fn context(&self) -> String {
        if self.short_only {
            "Filter: short".to_owned()
        } else {
            "Filter: all".to_owned()
        }
    }

    fn on_enter(&mut self, _ctx: &Ctx<'_>, fx: &mut Fx) {
        fx.request(Request::LoadLogistics);
        fx.request(Request::LoadProducts);
        fx.request(Request::LoadVendors);
    }

    fn handle(&mut self, action: Action, ctx: &Ctx<'_>, fx: &mut Fx) {
        #[allow(clippy::cast_possible_wrap)]
        let page = VISIBLE as isize;
        match action {
            Action::Up => self.move_by(-1, VISIBLE),
            Action::Down => self.move_by(1, VISIBLE),
            Action::PageUp => self.move_by(-page, VISIBLE),
            Action::PageDown => self.move_by(page, VISIBLE),
            Action::Home | Action::FirstRecord => self.move_by(isize::MIN / 2, VISIBLE),
            Action::End | Action::LastRecord => self.move_by(isize::MAX / 2, VISIBLE),
            Action::Toggle => {
                self.short_only = !self.short_only;
                self.selected = 0;
                self.offset = 0;
                fx.info(if self.short_only {
                    "Showing items below minimum."
                } else {
                    "Showing all items."
                });
            }
            Action::Refresh => fx.request(Request::LoadLogistics),
            Action::Export => match &self.data {
                Some(data) => {
                    let stem = if self.short_only {
                        "reorder"
                    } else {
                        "stock-status"
                    };
                    let text = report_text(data, self.short_only, self.title(), &ctx.user_name());
                    fx.export = Some((stem.to_owned(), text));
                }
                None => fx.error("Nothing to export yet."),
            },
            Action::Enter => {
                if let Some(item) = self.rows().get(self.selected) {
                    fx.push = Some(Screen::Inquiry(InquiryScreen::new(Some(item.product_id))));
                }
            }
            Action::Back => fx.pop = true,
            _ => {}
        }
    }

    fn on_response(&mut self, resp: &Response, _ctx: &Ctx<'_>, _fx: &mut Fx) {
        if let Response::Logistics(data) = resp {
            self.data = Some(data.clone());
            let last = self.rows().len().saturating_sub(1);
            self.selected = self.selected.min(last);
            self.offset = self.offset.min(self.selected);
        }
    }

    fn render(&self, frame: &mut Frame<'_>, area: Rect, ctx: &Ctx<'_>) {
        let theme = ctx.theme;
        let block = frame_block(self.title(), ctx);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let Some(data) = &self.data else {
            frame.render_widget(
                Paragraph::new(Line::styled("Loading...", theme.read_only())),
                inner,
            );
            return;
        };
        let rows = self.rows();
        let summary = format!(
            "{} shown of {} items   On hand: {}   At cost: {}",
            rows.len(),
            data.total_items,
            data.total_on_hand,
            data.total_inventory_cost
        );
        frame.render_widget(
            Paragraph::new(Line::raw(summary)),
            Rect { height: 1, ..inner },
        );
        let header = Row::new(vec![
            "Item #",
            "Description",
            "Vendor",
            "  On hand",
            "      Min",
            "    Short",
            "Stat",
        ])
        .style(theme.header());
        let body = rows.iter().skip(self.offset).take(VISIBLE).map(|i| {
            Row::new(vec![
                i.sku.clone(),
                i.name.clone(),
                i.vendor_name.clone().unwrap_or_default(),
                format!("{:>9}", i.on_hand.to_string()),
                format!("{:>9}", i.required.to_string()),
                format!("{:>9}", i.shortage.to_string()),
                status_label(i).to_owned(),
            ])
        });
        let widths = [
            Constraint::Length(10),
            Constraint::Min(12),
            Constraint::Length(12),
            Constraint::Length(9),
            Constraint::Length(9),
            Constraint::Length(9),
            Constraint::Length(4),
        ];
        let table = Table::new(body, widths)
            .header(header)
            .row_highlight_style(theme.selected());
        let mut state = TableState::default()
            .with_selected((!rows.is_empty()).then_some(self.selected.saturating_sub(self.offset)));
        let table_area = Rect {
            y: inner.y + 2,
            height: inner.height.saturating_sub(2),
            ..inner
        };
        frame.render_stateful_widget(table, table_area, &mut state);
        if rows.is_empty() {
            let msg = Line::styled("No items match. F3 shows all items.", theme.read_only());
            frame.render_widget(
                Paragraph::new(msg),
                Rect {
                    y: inner.y + 4,
                    height: 1,
                    ..inner
                },
            );
        }
    }
}
