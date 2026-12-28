//! Inventory Adjustments (SPEC §5.3, adapted). Each F10 posts one line
//! through the same endpoint the web app uses. The backend has no batch
//! endpoint, so lines post one at a time and a session log shows what went in.
use inv_api::model::Product;
use inv_core::{PostingKind, Qty};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use super::{View, frame_block, item_lookup, render_lookup};
use crate::app::{Ctx, Fx};
use crate::cmd::{Request, Response};
use crate::keymap::Action;
use crate::widgets::field::{Field, Kind};
use crate::widgets::form::Form;
use crate::widgets::lookup::{Lookup, LookupOutcome};

const TYPE: usize = 0;
const ITEM: usize = 1;
const DESCR: usize = 2;
const ON_HAND: usize = 3;
const QTY: usize = 4;
const REF: usize = 5;

const LOG_LINES: usize = 8;

#[derive(Debug, Clone)]
pub struct AdjustScreen {
    form: Form,
    item: Option<Product>,
    on_hand: Option<Qty>,
    lookup: Option<Lookup>,
    posting: bool,
    log: Vec<String>,
}

impl Default for AdjustScreen {
    fn default() -> Self {
        Self::new()
    }
}

fn default_reference(kind: PostingKind) -> &'static str {
    match kind {
        PostingKind::Receipt => "receipt",
        PostingKind::Issue => "issue",
        PostingKind::Adjust => "adjustment",
        PostingKind::Sale => "sale",
        PostingKind::Liquidation => "liquidation",
    }
}

impl AdjustScreen {
    pub fn new() -> Self {
        let mut form = Form::new(&[]);
        form.add(0, Field::new("Type", Kind::Code("RIASL"), 1).required());
        form.add(
            0,
            Field::new("Item #", Kind::Text, 20)
                .required()
                .with_lookup()
                .max_len(inv_core::Sku::MAX_LEN),
        );
        form.add(0, Field::new("Description", Kind::Text, 40).read_only());
        form.add(
            0,
            Field::new("On hand", Kind::Qty { negative: true }, 12).read_only(),
        );
        form.add(
            0,
            Field::new("Quantity", Kind::Qty { negative: false }, 12).required(),
        );
        form.add(
            0,
            Field::new("Reason / ref", Kind::Text, 30)
                .required()
                .max_len(120),
        );
        form.set(TYPE, "S");
        form.set(REF, "sale");
        form.note(TYPE, legend());
        form.set_focus(ITEM);
        Self {
            form,
            item: None,
            on_hand: None,
            lookup: None,
            posting: false,
            log: Vec::new(),
        }
    }

    fn kind(&self) -> Option<PostingKind> {
        self.form
            .value(TYPE)
            .chars()
            .next()
            .and_then(PostingKind::from_code)
    }

    fn set_item(&mut self, product: Option<Product>, fx: &mut Fx) {
        self.on_hand = None;
        self.form.set(ON_HAND, "");
        match &product {
            Some(p) => {
                self.form.set(ITEM, p.sku.as_str());
                self.form.set(DESCR, &p.name);
                fx.request(Request::LoadOnHand(p.id));
            }
            None => self.form.set(DESCR, ""),
        }
        self.item = product;
    }

    /// Resolve the typed item #; returns false (and focuses it) if unknown.
    fn resolve_item(&mut self, ctx: &Ctx<'_>, fx: &mut Fx) -> bool {
        let typed = self.form.value(ITEM).to_owned();
        if self.item.as_ref().is_some_and(|p| p.sku.as_str() == typed) {
            return true;
        }
        if typed.is_empty() {
            self.set_item(None, fx);
            return false;
        }
        if let Some(p) = ctx.cache.product_by_sku(&typed).cloned() {
            self.set_item(Some(p), fx);
            true
        } else {
            self.set_item(None, fx);
            self.form.set_focus(ITEM);
            fx.error(format!("Item {typed} not found (F2 to look up)."));
            false
        }
    }

    fn post(&mut self, ctx: &Ctx<'_>, fx: &mut Fx) {
        if self.posting {
            return;
        }
        if let Some((i, label)) = self.form.missing_required() {
            self.form.set_focus(i);
            return fx.error(format!("{label} is required."));
        }
        let Some(kind) = self.kind() else {
            self.form.set_focus(TYPE);
            return fx.error("Type must be one of R I A S L.");
        };
        if !self.resolve_item(ctx, fx) {
            return;
        }
        let Some(product) = self.item.clone() else {
            return;
        };
        let qty = match Qty::parse(self.form.value(QTY)) {
            Ok(q) => q,
            Err(e) => {
                self.form.set_focus(QTY);
                return fx.error(format!("Quantity: {e}"));
            }
        };
        if let Err(e) = kind.validate(qty, self.on_hand) {
            self.form.set_focus(QTY);
            return fx.error(format!("Cannot post: {e}."));
        }
        self.posting = true;
        fx.info(format!(
            "Posting {} of {qty} x {}...",
            kind.label(),
            product.sku
        ));
        fx.request(Request::PostStock {
            kind,
            id: product.id,
            sku: product.sku,
            qty,
            reference: self.form.value(REF).to_owned(),
        });
    }

    fn on_char(&mut self, c: char, fx: &mut Fx) {
        let before = self.kind();
        if !self.form.input(c) {
            return fx.reject(if self.form.focus() == TYPE {
                "type (R I A S L)"
            } else {
                "character"
            });
        }
        if self.form.focus() == TYPE
            && let Some(kind) = self.kind()
        {
            let old_default = before.map(default_reference);
            if self.form.value(REF).is_empty() || old_default == Some(self.form.value(REF)) {
                self.form.set(REF, default_reference(kind));
            }
            self.form.next_field();
        }
        if self.form.focus() == ITEM {
            // Typing changes the item; forget the resolved one.
            self.item = None;
            self.form.set(DESCR, "");
            self.form.set(ON_HAND, "");
        }
    }
}

fn legend() -> String {
    PostingKind::ALL
        .iter()
        .map(|k| format!("{}={}", k.code(), k.label()))
        .collect::<Vec<_>>()
        .join(" ")
}

impl View for AdjustScreen {
    fn title(&self) -> &'static str {
        "Inventory Adjustments"
    }

    fn hints(&self) -> Vec<Action> {
        vec![Action::Help, Action::Lookup, Action::Save, Action::Back]
    }

    fn context(&self) -> String {
        self.kind()
            .map_or_else(String::new, |k| format!("Type: {}", k.label()))
    }

    fn on_enter(&mut self, _ctx: &Ctx<'_>, fx: &mut Fx) {
        fx.request(Request::LoadProducts);
    }

    fn handle(&mut self, action: Action, ctx: &Ctx<'_>, fx: &mut Fx) {
        if let Some(lookup) = self.lookup.as_mut() {
            match lookup.handle(action) {
                LookupOutcome::Pending => {}
                LookupOutcome::Cancelled => self.lookup = None,
                LookupOutcome::Chosen(key) => {
                    self.lookup = None;
                    self.form.set(ITEM, key);
                    if self.resolve_item(ctx, fx) {
                        self.form.set_focus(QTY);
                    }
                }
            }
            return;
        }
        match action {
            Action::Char(c) => self.on_char(c, fx),
            Action::Backspace => {
                self.form.backspace();
                if self.form.focus() == ITEM {
                    self.item = None;
                }
            }
            Action::ClearField => self.form.clear_focused(),
            Action::Enter | Action::NextField | Action::Down => {
                if self.form.focus() == ITEM && !self.resolve_item(ctx, fx) {
                    return;
                }
                if self.form.next_field() {
                    // Wrapped past the last field: Enter on "Reason" posts.
                    if action == Action::Enter {
                        self.form.set_focus(REF);
                        self.post(ctx, fx);
                    }
                }
            }
            Action::PrevField | Action::Up => self.form.prev_field(),
            Action::Lookup => {
                if self.form.focus() == ITEM {
                    self.lookup = Some(item_lookup(ctx, self.form.value(ITEM)));
                } else {
                    fx.info("No lookup for this field.");
                }
            }
            Action::Save => self.post(ctx, fx),
            Action::Back => {
                if self.form.value(QTY).is_empty() {
                    fx.pop = true;
                } else {
                    self.form.set(QTY, "");
                    fx.info("Line cleared. Esc again to leave.");
                }
            }
            _ => {}
        }
    }

    fn on_response(&mut self, resp: &Response, _ctx: &Ctx<'_>, fx: &mut Fx) {
        match resp {
            Response::OnHand(id, qty) if self.item.as_ref().is_some_and(|p| p.id == *id) => {
                self.on_hand = Some(*qty);
                self.form.set(ON_HAND, qty.to_string());
            }
            Response::StockPosted {
                kind,
                sku,
                qty,
                on_hand,
                ..
            } => {
                self.posting = false;
                let after = on_hand.map_or_else(|| "?".to_owned(), |q| q.to_string());
                let line = format!(
                    "{:<12} {:>10}  {:<20} on hand now {after}",
                    kind.label(),
                    qty.to_string(),
                    sku.as_str()
                );
                self.log.insert(0, line);
                self.log.truncate(LOG_LINES);
                fx.info(format!(
                    "Posted {} of {qty} x {sku}. On hand now {after}.",
                    kind.label()
                ));
                self.form.set(ITEM, "");
                self.form.set(QTY, "");
                self.set_item(None, fx);
                self.form.set_focus(ITEM);
            }
            Response::Failed {
                request: Request::PostStock { .. },
                ..
            } => self.posting = false,
            _ => {}
        }
    }

    fn is_dirty(&self) -> bool {
        !self.form.value(QTY).is_empty()
    }

    fn render(&self, frame: &mut Frame<'_>, area: Rect, ctx: &Ctx<'_>) {
        let block = frame_block("Inventory Adjustments", ctx);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let inner = Rect {
            x: inner.x + 1,
            width: inner.width.saturating_sub(2),
            ..inner
        };
        self.form.render(
            frame,
            Rect { height: 6, ..inner },
            ctx.theme,
            self.lookup.is_none() && !self.posting,
        );

        let mut lines = vec![Line::styled("Posted this session", ctx.theme.header())];
        if self.log.is_empty() {
            lines.push(Line::styled("(nothing yet)", ctx.theme.read_only()));
        }
        lines.extend(self.log.iter().map(|l| Line::raw(l.as_str())));
        let log_area = Rect {
            y: inner.y + 7,
            height: inner.height.saturating_sub(7),
            ..inner
        };
        frame.render_widget(Paragraph::new(lines), log_area);
        render_lookup(self.lookup.as_ref(), frame, ctx);
    }
}
