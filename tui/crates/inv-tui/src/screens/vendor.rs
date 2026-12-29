//! Vendor Maintenance: same interaction model as Item Maintenance. Vendor
//! numbers are assigned by the server, so new vendors start with Ctrl+N.
use inv_api::model::{Vendor, VendorInput};
use inv_core::VendorId;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use super::{View, frame_block, render_lookup, vendor_lookup};
use crate::app::{ConfirmTag, Ctx, Fx};
use crate::cache::Nav;
use crate::cmd::{Request, Response};
use crate::keymap::Action;
use crate::widgets::field::{Field, Kind};
use crate::widgets::form::{Form, LABEL_WIDTH, field_line};
use crate::widgets::lookup::{Lookup, LookupOutcome};

const NAME: usize = 0;
const CONTACT: usize = 1;
const PHONE: usize = 2;
const EMAIL: usize = 3;
const ADDRESS: usize = 4;
const NOTES: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Key,
    Edit,
}

#[derive(Debug, Clone)]
pub struct VendorScreen {
    key: Field,
    form: Form,
    mode: Mode,
    original: Option<Vendor>,
    lookup: Option<Lookup>,
    saving: bool,
}

impl Default for VendorScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl VendorScreen {
    pub fn new() -> Self {
        let mut form = Form::new(&[]);
        form.add(
            0,
            Field::new("Name", Kind::Text, 40).required().max_len(120),
        );
        form.add(0, Field::new("Contact", Kind::Text, 30).max_len(80));
        form.add(0, Field::new("Phone", Kind::Text, 20).max_len(40));
        form.add(0, Field::new("Email", Kind::Text, 40).max_len(120));
        form.add(0, Field::new("Address", Kind::Text, 50).max_len(200));
        form.add(0, Field::new("Notes", Kind::Text, 50).max_len(500));
        Self {
            key: Field::new("Vendor #", Kind::Int, 8).with_lookup(),
            form,
            mode: Mode::Key,
            original: None,
            lookup: None,
            saving: false,
        }
    }

    fn is_new(&self) -> bool {
        self.mode == Mode::Edit && self.original.is_none()
    }

    fn load(&mut self, v: &Vendor) {
        self.key.set(v.id.to_string());
        let f = &mut self.form;
        f.clear_all();
        f.set(NAME, &v.name);
        f.set(CONTACT, &v.contact_name);
        f.set(PHONE, &v.phone);
        f.set(EMAIL, &v.email);
        f.set(ADDRESS, &v.address);
        f.set(NOTES, &v.notes);
        f.mark_clean();
        f.focus_first();
        self.original = Some(v.clone());
        self.mode = Mode::Edit;
    }

    fn start_new(&mut self) {
        self.key.clear();
        self.form.clear_all();
        self.form.focus_first();
        self.original = None;
        self.mode = Mode::Edit;
    }

    fn back_to_key(&mut self) {
        self.mode = Mode::Key;
        self.original = None;
        self.form.clear_all();
    }

    fn resolve_key(&mut self, ctx: &Ctx<'_>, fx: &mut Fx) {
        match VendorId::parse(self.key.value()) {
            Ok(id) => match ctx.cache.vendor(id).cloned() {
                Some(v) => self.load(&v),
                None => fx.error(format!("Vendor {id} not found. Ctrl+N adds a new vendor.")),
            },
            Err(e) => fx.error(e.to_string()),
        }
    }

    fn navigate(&mut self, nav: Nav, ctx: &Ctx<'_>, fx: &mut Fx) {
        if self.mode == Mode::Edit && (self.form.is_dirty() || self.is_new()) {
            return fx.error("Save (F10) or discard (Esc) your changes first.");
        }
        let current = VendorId::parse(self.key.value()).ok();
        match ctx.cache.vendor_nav(current, nav).cloned() {
            Some(v) => self.load(&v),
            None => fx.info(if matches!(nav, Nav::Next | Nav::Last) {
                "End of file."
            } else {
                "Start of file."
            }),
        }
    }

    fn save(&mut self, ctx: &Ctx<'_>, fx: &mut Fx) {
        if self.saving {
            return;
        }
        if let Some((i, label)) = self.form.missing_required() {
            self.form.set_focus(i);
            return fx.error(format!("{label} is required."));
        }
        let name = self.form.value(NAME).to_owned();
        let id = self.original.as_ref().map(|v| v.id);
        if ctx
            .cache
            .vendors()
            .iter()
            .any(|v| v.name.eq_ignore_ascii_case(&name) && Some(v.id) != id)
        {
            self.form.set_focus(NAME);
            return fx.error(format!("A vendor named \"{name}\" already exists."));
        }
        let input = VendorInput {
            name,
            contact_name: self.form.value(CONTACT).to_owned(),
            email: self.form.value(EMAIL).to_owned(),
            phone: self.form.value(PHONE).to_owned(),
            address: self.form.value(ADDRESS).to_owned(),
            notes: self.form.value(NOTES).to_owned(),
        };
        self.saving = true;
        fx.request(Request::SaveVendor {
            id,
            input,
            expected: self.original.clone(),
        });
    }
}

impl View for VendorScreen {
    fn title(&self) -> &'static str {
        "Vendor Maintenance"
    }

    fn hints(&self) -> Vec<Action> {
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
                Action::DeleteRecord,
                Action::PageDown,
                Action::Back,
            ],
        }
    }

    fn context(&self) -> String {
        if self.is_new() {
            "Vendor: NEW".to_owned()
        } else if self.key.is_empty() {
            String::new()
        } else {
            format!("Vendor: {}", self.key.trimmed())
        }
    }

    fn on_enter(&mut self, _ctx: &Ctx<'_>, fx: &mut Fx) {
        fx.request(Request::LoadVendors);
    }

    fn handle(&mut self, action: Action, ctx: &Ctx<'_>, fx: &mut Fx) {
        if let Some(lookup) = self.lookup.as_mut() {
            match lookup.handle(action) {
                LookupOutcome::Pending => {}
                LookupOutcome::Cancelled => self.lookup = None,
                LookupOutcome::Chosen(key) => {
                    self.lookup = None;
                    self.key.set(key);
                    self.resolve_key(ctx, fx);
                }
            }
            return;
        }
        match (self.mode, action) {
            (Mode::Key, Action::Char(c)) => {
                if !self.key.input(c) {
                    fx.reject("vendor number");
                }
            }
            (Mode::Key, Action::Backspace) => {
                self.key.backspace();
            }
            (Mode::Key, Action::ClearField) => self.key.clear(),
            (Mode::Key, Action::Enter | Action::NextField) => {
                if self.key.is_empty() {
                    fx.info("Type a vendor #, F2 to look up, or Ctrl+N for a new vendor.");
                } else {
                    self.resolve_key(ctx, fx);
                }
            }
            (Mode::Key, Action::Lookup) => {
                self.lookup = Some(vendor_lookup(ctx, self.key.trimmed()));
            }
            (Mode::Key, Action::NewRecord) => self.start_new(),
            (Mode::Key, Action::Back) => fx.pop = true,
            (Mode::Key, Action::Refresh) => fx.request(Request::LoadVendors),
            (Mode::Edit, Action::Char(c)) => {
                if !self.form.input(c) {
                    fx.reject("character");
                }
            }
            (Mode::Edit, Action::Backspace) => {
                self.form.backspace();
            }
            (Mode::Edit, Action::ClearField) => self.form.clear_focused(),
            (Mode::Edit, Action::Enter | Action::NextField | Action::Down) => {
                self.form.next_field();
            }
            (Mode::Edit, Action::PrevField | Action::Up) => self.form.prev_field(),
            (Mode::Edit, Action::Save) => self.save(ctx, fx),
            (Mode::Edit, Action::DeleteRecord) => match &self.original {
                Some(v) => fx.confirm(
                    format!(
                        "Delete vendor {} \"{}\"? This cannot be undone. (Y/N)",
                        v.id, v.name
                    ),
                    ConfirmTag::DeleteVendor,
                ),
                None => fx.info("This vendor has not been saved yet; Esc to discard."),
            },
            (Mode::Edit, Action::Back) => {
                if self.form.is_dirty() || self.is_new() {
                    fx.confirm(
                        "Discard changes to this vendor? (Y/N)",
                        ConfirmTag::DiscardVendor,
                    );
                } else {
                    self.back_to_key();
                }
            }
            (_, Action::PageDown) => self.navigate(Nav::Next, ctx, fx),
            (_, Action::PageUp) => self.navigate(Nav::Prev, ctx, fx),
            (_, Action::FirstRecord) => self.navigate(Nav::First, ctx, fx),
            (_, Action::LastRecord) => self.navigate(Nav::Last, ctx, fx),
            _ => {}
        }
    }

    fn on_response(&mut self, resp: &Response, _ctx: &Ctx<'_>, fx: &mut Fx) {
        let current = self.original.as_ref().map(|v| v.id);
        match resp {
            Response::VendorSaved(v) => {
                self.saving = false;
                let created = current.is_none();
                self.load(v);
                fx.info(format!(
                    "Vendor {} {}.",
                    v.id,
                    if created { "added" } else { "saved" }
                ));
            }
            Response::VendorConflict(v) => {
                self.saving = false;
                fx.confirm(
                    format!("Vendor {} was changed by another user. Reload their version? (Y=reload, N=keep yours)", v.id),
                    ConfirmTag::ReloadVendor(Box::new(v.clone())),
                );
            }
            Response::VendorDeleted(id) if Some(*id) == current => {
                self.back_to_key();
                self.key.clear();
                fx.info(format!("Vendor {id} deleted."));
            }
            Response::Failed {
                request: Request::SaveVendor { .. } | Request::DeleteVendor(_),
                ..
            } => {
                self.saving = false;
            }
            _ => {}
        }
    }

    fn on_confirm(&mut self, tag: ConfirmTag, yes: bool, _ctx: &Ctx<'_>, fx: &mut Fx) {
        match (tag, yes) {
            (ConfirmTag::DiscardVendor, true) => self.back_to_key(),
            (ConfirmTag::DeleteVendor, true) => {
                if let Some(v) = &self.original {
                    fx.request(Request::DeleteVendor(v.id));
                }
            }
            (ConfirmTag::ReloadVendor(v), true) => self.load(&v),
            (ConfirmTag::ReloadVendor(v), false) => {
                self.original = Some(*v);
                fx.info("Keeping your changes. Press F10 again to overwrite.");
            }
            _ => {}
        }
    }

    fn is_dirty(&self) -> bool {
        self.mode == Mode::Edit && (self.form.is_dirty() || self.is_new())
    }

    fn render(&self, frame: &mut Frame<'_>, area: Rect, ctx: &Ctx<'_>) {
        let block = frame_block("Vendor Maintenance", ctx);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let inner = Rect {
            x: inner.x + 1,
            width: inner.width.saturating_sub(2),
            ..inner
        };
        let key_focused = self.mode == Mode::Key && self.lookup.is_none();
        let badge = match (self.is_new(), self.saving) {
            (_, true) => "saving...",
            (true, _) => "NEW VENDOR (number assigned on save)",
            _ if self.mode == Mode::Edit && self.form.is_dirty() => "changed",
            _ => "",
        };
        frame.render_widget(
            Paragraph::new(field_line(&self.key, badge, key_focused, ctx.theme)),
            Rect { height: 1, ..inner },
        );
        if key_focused {
            let typed = u16::try_from(self.key.value().len())
                .unwrap_or(0)
                .min(self.key.width);
            frame.set_cursor_position((inner.x + LABEL_WIDTH + 1 + typed, inner.y));
        }
        let body = Rect {
            y: inner.y + 2,
            height: inner.height.saturating_sub(2),
            ..inner
        };
        if self.mode == Mode::Edit {
            self.form
                .render(frame, body, ctx.theme, self.lookup.is_none());
            let count = ctx
                .cache
                .products()
                .iter()
                .filter(|p| {
                    self.original
                        .as_ref()
                        .is_some_and(|v| p.vendor_id == Some(v.id))
                })
                .count();
            if self.original.is_some() && ctx.cache.products_loaded {
                let line = Line::styled(
                    format!("{count} item(s) list this vendor as primary."),
                    ctx.theme.read_only(),
                );
                frame.render_widget(
                    Paragraph::new(line),
                    Rect {
                        y: body.y + 7,
                        height: 1,
                        ..body
                    },
                );
            }
        } else {
            let msg = if ctx.cache.vendors_loaded {
                format!(
                    "{} vendors on file. Enter a vendor #, F2 to look up, Ctrl+N for new.",
                    ctx.cache.vendors().len()
                )
            } else {
                "Loading vendors...".to_owned()
            };
            frame.render_widget(
                Paragraph::new(Line::styled(msg, ctx.theme.read_only())),
                body,
            );
        }
        render_lookup(self.lookup.as_ref(), frame, ctx);
    }
}
