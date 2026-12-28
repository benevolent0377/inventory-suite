//! Item Maintenance (SPEC §5.1): key field, F2 lookup, PgUp/PgDn browse,
//! tabbed form, F10 save, Ctrl+D delete, change detection on save.
use inv_api::model::{Product, ProductInput};
use inv_core::{Money, Qty, Sku, VendorId};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use super::{View, frame_block, item_lookup, render_lookup, vendor_lookup};
use crate::app::{ConfirmTag, Ctx, Fx};
use crate::cache::Nav;
use crate::cmd::{Request, Response};
use crate::keymap::Action;
use crate::widgets::field::{Field, Kind};
use crate::widgets::form::{Form, field_line};
use crate::widgets::lookup::{Lookup, LookupOutcome};

// Main tab
const NAME: usize = 0;
const CATEGORY: usize = 1;
const UNIT: usize = 2;
const DESCR: usize = 3;
const VENDOR: usize = 4;
const VENDOR_ITEM: usize = 5;
const ALT_SKUS: usize = 6;
// Prices tab
const PRICE: usize = 7;
const COST: usize = 8;
const LAST_PRICE: usize = 9;
const MARGIN: usize = 10;
// Stock tab
const ON_HAND: usize = 11;
const MIN_QTY: usize = 12;
const LEAD_DAYS: usize = 13;
const LEAD_MONTHS: usize = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Cursor in the Item # field.
    Key,
    /// Editing a loaded (or new) record.
    Edit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LookupFor {
    Key,
    Vendor,
}

#[derive(Debug, Clone)]
pub struct ItemScreen {
    key: Field,
    form: Form,
    mode: Mode,
    /// Record as last loaded from the server; `None` while adding.
    original: Option<Product>,
    lookup: Option<(LookupFor, Lookup)>,
    saving: bool,
}

fn build_form() -> Form {
    let mut f = Form::new(&["Main", "Prices", "Stock"]);
    f.add(
        0,
        Field::new("Description", Kind::Text, 40)
            .required()
            .max_len(120),
    );
    f.add(0, Field::new("Category", Kind::Text, 20));
    f.add(0, Field::new("Unit", Kind::Text, 10));
    f.add(0, Field::new("Long descr", Kind::Text, 40).max_len(500));
    f.add(
        0,
        Field::new("Vendor #", Kind::Int, 6)
            .required()
            .with_lookup(),
    );
    f.add(0, Field::new("Vendor item #", Kind::Text, 20).max_len(40));
    f.add(0, Field::new("Alt item #s", Kind::Text, 40).max_len(200));
    f.add(1, Field::new("Price", Kind::Money { negative: false }, 12));
    f.add(1, Field::new("Cost", Kind::Money { negative: false }, 12));
    f.add(
        1,
        Field::new("Last price", Kind::Money { negative: false }, 12).read_only(),
    );
    f.add(1, Field::new("Margin %", Kind::Text, 12).read_only());
    f.add(
        2,
        Field::new("On hand", Kind::Qty { negative: true }, 12).read_only(),
    );
    f.add(
        2,
        Field::new("Min (backstock)", Kind::Qty { negative: false }, 12),
    );
    f.add(
        2,
        Field::new("Lead days", Kind::Qty { negative: false }, 12),
    );
    f.add(
        2,
        Field::new("Lead months", Kind::Qty { negative: false }, 12),
    );
    f
}

fn parse_or_zero<T: Default, E: std::fmt::Display>(
    raw: &str,
    parse: impl Fn(&str) -> Result<T, E>,
) -> Result<T, String> {
    if raw.is_empty() {
        Ok(T::default())
    } else {
        parse(raw).map_err(|e| e.to_string())
    }
}

impl Default for ItemScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl ItemScreen {
    pub fn new() -> Self {
        Self {
            key: Field::new("Item #", Kind::Text, 20)
                .required()
                .with_lookup()
                .max_len(Sku::MAX_LEN),
            form: build_form(),
            mode: Mode::Key,
            original: None,
            lookup: None,
            saving: false,
        }
    }

    fn is_new(&self) -> bool {
        self.mode == Mode::Edit && self.original.is_none()
    }

    fn load(&mut self, p: &Product, ctx: &Ctx<'_>, fx: &mut Fx) {
        let keep_tab = if self.mode == Mode::Edit {
            self.form.tab()
        } else {
            0
        };
        self.key.set(p.sku.as_str());
        let f = &mut self.form;
        f.clear_all();
        f.set(NAME, &p.name);
        f.set(CATEGORY, &p.category);
        f.set(UNIT, &p.unit);
        f.set(DESCR, &p.description);
        f.set(
            VENDOR,
            p.vendor_id.map(|v| v.to_string()).unwrap_or_default(),
        );
        f.set(VENDOR_ITEM, &p.vendor_item_id);
        f.set(ALT_SKUS, p.duplicate_item_numbers.join(", "));
        f.set(PRICE, p.price.to_string());
        f.set(COST, p.cost.to_string());
        f.set(
            LAST_PRICE,
            p.last_price.map(|m| m.to_string()).unwrap_or_default(),
        );
        f.set(MIN_QTY, p.required_backstock.to_string());
        f.set(LEAD_DAYS, p.overhead_days.to_string());
        f.set(LEAD_MONTHS, p.overhead_months.to_string());
        self.refresh_notes(ctx);
        self.form.mark_clean();
        self.form.set_tab(keep_tab);
        self.mode = Mode::Edit;
        self.original = Some(p.clone());
        fx.request(Request::LoadOnHand(p.id));
    }

    fn start_new(&mut self, ctx: &Ctx<'_>) {
        self.form.clear_all();
        self.form.set(UNIT, "each");
        self.form.mark_clean();
        self.original = None;
        self.mode = Mode::Edit;
        self.form.set_tab(0);
        self.refresh_notes(ctx);
    }

    fn back_to_key(&mut self) {
        self.mode = Mode::Key;
        self.original = None;
        self.form.clear_all();
    }

    /// Recompute read-only/derived displays: vendor name, margin.
    fn refresh_notes(&mut self, ctx: &Ctx<'_>) {
        let vendor = VendorId::parse(self.form.value(VENDOR)).ok();
        let name = match vendor {
            Some(id) => ctx
                .cache
                .vendor(id)
                .map_or_else(|| "(not found)".to_owned(), |v| v.name.clone()),
            None => String::new(),
        };
        self.form.note(VENDOR, name);
        let margin = match (
            Money::parse(self.form.value(PRICE)),
            Money::parse(self.form.value(COST)),
        ) {
            (Ok(price), Ok(cost)) => {
                Money::margin_bp(price, cost).map(|bp| Money::from_cents(bp).to_string())
            }
            _ => None,
        };
        self.form.set(MARGIN, margin.unwrap_or_default());
        self.form.note(MIN_QTY, "reorder when on hand falls below");
    }

    fn resolve_key(&mut self, ctx: &Ctx<'_>, fx: &mut Fx) {
        let raw = self.key.trimmed().to_owned();
        let sku = match Sku::new(&raw) {
            Ok(s) => s,
            Err(e) => return fx.error(e.to_string()),
        };
        if let Some(p) = ctx.cache.product_by_sku(sku.as_str()) {
            let p = p.clone();
            self.load(&p, ctx, fx);
        } else if !ctx.cache.products_loaded {
            fx.error("Items are still loading; try again in a moment.");
        } else {
            self.key.set(sku.as_str());
            fx.confirm(
                format!("Item {sku} not found. Add new item? (Y/N)"),
                ConfirmTag::AddItem,
            );
        }
    }

    fn navigate(&mut self, nav: Nav, ctx: &Ctx<'_>, fx: &mut Fx) {
        if self.mode == Mode::Edit && self.form.is_dirty() {
            return fx.error("Save (F10) or discard (Esc) your changes first.");
        }
        let current = (!self.key.is_empty()).then(|| self.key.trimmed());
        match ctx.cache.product_nav(current, nav).cloned() {
            Some(p) => self.load(&p, ctx, fx),
            None => fx.info(if matches!(nav, Nav::Next | Nav::Last) {
                "End of file."
            } else {
                "Start of file."
            }),
        }
    }

    fn build_input(&mut self, ctx: &Ctx<'_>, fx: &mut Fx) -> Option<ProductInput> {
        let sku = match Sku::new(self.key.value()) {
            Ok(s) => s,
            Err(e) => {
                fx.error(e.to_string());
                return None;
            }
        };
        if let Some((i, label)) = self.form.missing_required() {
            self.form.set_focus(i);
            fx.error(format!("{label} is required."));
            return None;
        }
        let f = &self.form;
        let check = |i: usize, label: &str, r: Result<(), String>| {
            r.map_err(|e| (i, format!("{label}: {e}")))
        };
        let result = (|| {
            let vendor_id =
                VendorId::parse(f.value(VENDOR)).map_err(|e| (VENDOR, e.to_string()))?;
            if ctx.cache.vendors_loaded && ctx.cache.vendor(vendor_id).is_none() {
                return Err((
                    VENDOR,
                    format!("Vendor {vendor_id} does not exist (F2 to look up)."),
                ));
            }
            let price = parse_or_zero(f.value(PRICE), Money::parse)
                .map_err(|e| (PRICE, format!("Price: {e}")))?;
            let cost = parse_or_zero(f.value(COST), Money::parse)
                .map_err(|e| (COST, format!("Cost: {e}")))?;
            let qty = |i: usize, label: &str| -> Result<Qty, (usize, String)> {
                let q = parse_or_zero(f.value(i), Qty::parse)
                    .map_err(|e| (i, format!("{label}: {e}")))?;
                check(
                    i,
                    label,
                    if q.is_negative() {
                        Err("may not be negative".into())
                    } else {
                        Ok(())
                    },
                )?;
                Ok(q)
            };
            Ok(ProductInput {
                sku,
                name: f.value(NAME).to_owned(),
                category: f.value(CATEGORY).to_owned(),
                description: f.value(DESCR).to_owned(),
                unit: if f.value(UNIT).is_empty() {
                    "each".to_owned()
                } else {
                    f.value(UNIT).to_owned()
                },
                price,
                cost,
                required_backstock: qty(MIN_QTY, "Min")?,
                overhead_days: qty(LEAD_DAYS, "Lead days")?,
                overhead_months: qty(LEAD_MONTHS, "Lead months")?,
                duplicate_item_numbers: f
                    .value(ALT_SKUS)
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect(),
                vendor_id,
                vendor_item_id: f.value(VENDOR_ITEM).to_owned(),
            })
        })();
        match result {
            Ok(input) => Some(input),
            Err((i, msg)) => {
                self.form.set_focus(i);
                fx.error(msg);
                None
            }
        }
    }

    fn save(&mut self, ctx: &Ctx<'_>, fx: &mut Fx) {
        if self.saving {
            return;
        }
        let Some(input) = self.build_input(ctx, fx) else {
            return;
        };
        self.saving = true;
        let id = self.original.as_ref().map(|p| p.id);
        fx.request(Request::SaveProduct {
            id,
            input,
            expected: self.original.clone(),
        });
    }

    fn handle_lookup(&mut self, action: Action, ctx: &Ctx<'_>, fx: &mut Fx) {
        let Some((target, lookup)) = self.lookup.as_mut() else {
            return;
        };
        match lookup.handle(action) {
            LookupOutcome::Pending => {}
            LookupOutcome::Cancelled => self.lookup = None,
            LookupOutcome::Chosen(key) => {
                let target = *target;
                self.lookup = None;
                match target {
                    LookupFor::Key => {
                        self.key.set(key);
                        self.resolve_key(ctx, fx);
                    }
                    LookupFor::Vendor => {
                        self.form.set(VENDOR, key);
                        self.refresh_notes(ctx);
                        self.form.next_field();
                    }
                }
            }
        }
    }

    fn handle_key_mode(&mut self, action: Action, ctx: &Ctx<'_>, fx: &mut Fx) {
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
            Action::Enter | Action::NextField => {
                if self.key.is_empty() {
                    fx.info("Type an item # or press F2 to look one up.");
                } else {
                    self.resolve_key(ctx, fx);
                }
            }
            Action::Lookup => {
                self.lookup = Some((LookupFor::Key, item_lookup(ctx, self.key.trimmed())));
            }
            Action::NewRecord => {
                if self.key.is_empty() {
                    fx.error("Type the new item # first.");
                } else if ctx.cache.product_by_sku(self.key.trimmed()).is_some() {
                    fx.error("That item # already exists.");
                } else if Sku::new(self.key.value()).is_ok() {
                    self.start_new(ctx);
                }
            }
            Action::PageDown => self.navigate(Nav::Next, ctx, fx),
            Action::PageUp => self.navigate(Nav::Prev, ctx, fx),
            Action::FirstRecord => self.navigate(Nav::First, ctx, fx),
            Action::LastRecord => self.navigate(Nav::Last, ctx, fx),
            Action::Refresh => {
                fx.request(Request::LoadProducts);
                fx.request(Request::LoadVendors);
            }
            Action::Back => fx.pop = true,
            _ => {}
        }
    }

    fn handle_edit_mode(&mut self, action: Action, ctx: &Ctx<'_>, fx: &mut Fx) {
        match action {
            Action::Char(c) => {
                if self.form.input(c) {
                    self.refresh_notes(ctx);
                } else {
                    let what = if self.form.focused().is_some_and(|f| f.kind.is_numeric()) {
                        "number"
                    } else {
                        "character"
                    };
                    fx.reject(what);
                }
            }
            Action::Backspace => {
                self.form.backspace();
                self.refresh_notes(ctx);
            }
            Action::ClearField => {
                self.form.clear_focused();
                self.refresh_notes(ctx);
            }
            Action::Enter | Action::NextField | Action::Down => {
                self.form.next_field();
            }
            Action::PrevField | Action::Up => self.form.prev_field(),
            Action::NextTab => self.form.next_tab(),
            Action::Tab(n) => self.form.set_tab(usize::from(n).saturating_sub(1)),
            Action::Lookup => {
                if self.form.focus() == VENDOR {
                    self.lookup = Some((
                        LookupFor::Vendor,
                        vendor_lookup(ctx, self.form.value(VENDOR)),
                    ));
                } else {
                    fx.info("No lookup for this field.");
                }
            }
            Action::Save => self.save(ctx, fx),
            Action::DeleteRecord => match &self.original {
                Some(p) => fx.confirm(
                    format!(
                        "Delete item {} \"{}\"? This cannot be undone. (Y/N)",
                        p.sku, p.name
                    ),
                    ConfirmTag::DeleteItem,
                ),
                None => fx.info("This item has not been saved yet; Esc to discard."),
            },
            Action::PageDown => self.navigate(Nav::Next, ctx, fx),
            Action::PageUp => self.navigate(Nav::Prev, ctx, fx),
            Action::FirstRecord => self.navigate(Nav::First, ctx, fx),
            Action::LastRecord => self.navigate(Nav::Last, ctx, fx),
            Action::Back => {
                if self.form.is_dirty() || self.is_new() {
                    fx.confirm(
                        "Discard changes to this item? (Y/N)",
                        ConfirmTag::DiscardItem,
                    );
                } else {
                    self.back_to_key();
                }
            }
            _ => {}
        }
    }
}

impl View for ItemScreen {
    fn title(&self) -> &'static str {
        "Item Maintenance"
    }

    fn hints(&self) -> Vec<Action> {
        if self.lookup.is_some() {
            return vec![Action::Help, Action::Back];
        }
        match self.mode {
            Mode::Key => vec![
                Action::Help,
                Action::Lookup,
                Action::NewRecord,
                Action::PageDown,
                Action::Back,
            ],
            Mode::Edit => vec![
                Action::Help,
                Action::Save,
                Action::NextTab,
                Action::DeleteRecord,
                Action::Back,
            ],
        }
    }

    fn context(&self) -> String {
        if self.key.is_empty() {
            String::new()
        } else {
            format!("Item: {}", self.key.trimmed())
        }
    }

    fn on_enter(&mut self, _ctx: &Ctx<'_>, fx: &mut Fx) {
        fx.request(Request::LoadProducts);
        fx.request(Request::LoadVendors);
    }

    fn handle(&mut self, action: Action, ctx: &Ctx<'_>, fx: &mut Fx) {
        if self.lookup.is_some() {
            return self.handle_lookup(action, ctx, fx);
        }
        match self.mode {
            Mode::Key => self.handle_key_mode(action, ctx, fx),
            Mode::Edit => self.handle_edit_mode(action, ctx, fx),
        }
    }

    fn on_response(&mut self, resp: &Response, ctx: &Ctx<'_>, fx: &mut Fx) {
        let current = self.original.as_ref().map(|p| p.id);
        match resp {
            Response::OnHand(id, qty) if Some(*id) == current => {
                self.form.set(ON_HAND, qty.to_string());
            }
            Response::Vendors(_) => {
                let dirty = self.form.is_dirty();
                self.refresh_notes(ctx);
                if !dirty {
                    self.form.mark_clean();
                }
            }
            Response::ProductSaved(p) => {
                self.saving = false;
                let created = current.is_none();
                self.load(p, ctx, fx);
                fx.info(format!(
                    "Item {} {}.",
                    p.sku,
                    if created { "added" } else { "saved" }
                ));
            }
            Response::ProductConflict(p) => {
                self.saving = false;
                fx.confirm(
                    format!("Item {} was changed by another user. Reload their version? (Y=reload, N=keep yours)", p.sku),
                    ConfirmTag::ReloadItem(Box::new(p.clone())),
                );
            }
            Response::ProductDeleted(id) if Some(*id) == current => {
                let sku = self.key.trimmed().to_owned();
                self.back_to_key();
                self.key.clear();
                fx.info(format!("Item {sku} deleted."));
            }
            Response::Failed {
                request: Request::SaveProduct { .. } | Request::DeleteProduct(_),
                error,
            } => {
                self.saving = false;
                if matches!(error, inv_api::ApiError::NotFound(_)) {
                    fx.error("This item was deleted by another user. Esc to discard, or Ctrl+N to re-add it.");
                }
            }
            _ => {}
        }
    }

    fn on_confirm(&mut self, tag: ConfirmTag, yes: bool, ctx: &Ctx<'_>, fx: &mut Fx) {
        match (tag, yes) {
            (ConfirmTag::AddItem, true) => self.start_new(ctx),
            (ConfirmTag::DiscardItem, true) => self.back_to_key(),
            (ConfirmTag::DeleteItem, true) => {
                if let Some(p) = &self.original {
                    fx.request(Request::DeleteProduct(p.id));
                }
            }
            (ConfirmTag::ReloadItem(p), true) => {
                self.load(&p, ctx, fx);
                fx.info("Reloaded the current version.");
            }
            (ConfirmTag::ReloadItem(p), false) => {
                // Accept their version as the new baseline so the next F10 overwrites it.
                self.original = Some(*p);
                fx.info("Keeping your changes. Press F10 again to overwrite.");
            }
            _ => {}
        }
    }

    fn is_dirty(&self) -> bool {
        self.mode == Mode::Edit && (self.form.is_dirty() || self.is_new())
    }

    fn render(&self, frame: &mut Frame<'_>, area: Rect, ctx: &Ctx<'_>) {
        let block = frame_block("Item Maintenance", ctx);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let inner = Rect {
            x: inner.x + 1,
            width: inner.width.saturating_sub(2),
            ..inner
        };

        let key_focused = self.mode == Mode::Key && self.lookup.is_none();
        let badge = match (self.mode, self.is_new(), self.saving) {
            (_, _, true) => "saving...",
            (Mode::Edit, true, _) => "NEW ITEM",
            (Mode::Edit, false, _) if self.form.is_dirty() => "changed",
            _ => "",
        };
        let key_line = field_line(&self.key, badge, key_focused, ctx.theme);
        frame.render_widget(Paragraph::new(key_line), Rect { height: 1, ..inner });
        if key_focused {
            let typed = u16::try_from(self.key.value().chars().count())
                .unwrap_or(0)
                .min(self.key.width);
            frame.set_cursor_position((
                inner.x + crate::widgets::form::LABEL_WIDTH + 1 + typed,
                inner.y,
            ));
        }

        let body = Rect {
            y: inner.y + 2,
            height: inner.height.saturating_sub(2),
            ..inner
        };
        if self.mode == Mode::Edit {
            self.form
                .render(frame, body, ctx.theme, self.lookup.is_none());
        } else {
            let msg = if ctx.cache.products_loaded {
                format!(
                    "{} items on file. Enter an item #, F2 to look up, PgDn to browse.",
                    ctx.cache.products().len()
                )
            } else {
                "Loading items...".to_owned()
            };
            frame.render_widget(
                Paragraph::new(Line::styled(msg, ctx.theme.read_only())),
                body,
            );
        }
        render_lookup(self.lookup.as_ref().map(|(_, l)| l), frame, ctx);
    }
}

#[cfg(test)]
use inv_core::ProductId;

#[cfg(test)]
impl ItemScreen {
    pub(crate) fn form_value(&self, i: usize) -> String {
        self.form.value(i).to_owned()
    }

    pub(crate) fn in_edit(&self) -> bool {
        self.mode == Mode::Edit
    }

    pub(crate) fn current_id(&self) -> Option<ProductId> {
        self.original.as_ref().map(|p| p.id)
    }

    pub(crate) fn focus_for_test(&self) -> usize {
        self.form.focus()
    }

    pub(crate) const NAME: usize = NAME;
    pub(crate) const VENDOR: usize = VENDOR;
}
