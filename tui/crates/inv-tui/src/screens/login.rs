use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use super::{MenuScreen, Screen, View, frame_block};
use crate::app::{Ctx, Fx};
use crate::cmd::{Request, Response};
use crate::keymap::Action;
use crate::widgets::field::{Field, Kind};
use crate::widgets::form::Form;
use crate::widgets::lookup::centered;

const USERNAME: usize = 0;
const PASSKEY: usize = 1;

#[derive(Debug, Clone)]
pub struct LoginScreen {
    form: Form,
    busy: bool,
    /// A request that failed with 401; re-sent after signing in again.
    resume: Option<Request>,
}

impl LoginScreen {
    pub fn new(username: Option<String>, resume: Option<Request>) -> Self {
        let mut form = Form::new(&[]);
        form.add(0, Field::new("Username", Kind::Text, 24).required());
        form.add(
            0,
            Field::new("Passkey", Kind::Secret, 24)
                .required()
                .max_len(128),
        );
        if let Some(u) = username.filter(|u| !u.is_empty()) {
            form.set(USERNAME, u);
            form.set_focus(PASSKEY);
        }
        Self {
            form,
            busy: false,
            resume,
        }
    }

    fn submit(&mut self, fx: &mut Fx) {
        if self.busy {
            return;
        }
        if let Some((i, label)) = self.form.missing_required() {
            self.form.set_focus(i);
            fx.error(format!("{label} is required"));
            return;
        }
        self.busy = true;
        fx.info("Signing in...");
        fx.request(Request::Login {
            username: self.form.value(USERNAME).to_owned(),
            passkey: self
                .form
                .field(PASSKEY)
                .map_or_else(String::new, |f| f.value().to_owned()),
        });
    }
}

impl View for LoginScreen {
    fn title(&self) -> &'static str {
        "Sign In"
    }

    fn hints(&self) -> Vec<Action> {
        vec![Action::Help, Action::Save, Action::Quit]
    }

    fn handle(&mut self, action: Action, _ctx: &Ctx<'_>, fx: &mut Fx) {
        match action {
            Action::Save => self.submit(fx),
            Action::Enter => {
                if self.form.focus() == PASSKEY || self.form.missing_required().is_none() {
                    self.submit(fx);
                } else {
                    self.form.next_field();
                }
            }
            Action::NextField | Action::Down => {
                self.form.next_field();
            }
            Action::PrevField | Action::Up => self.form.prev_field(),
            Action::Char(c) => {
                if !self.form.input(c) {
                    fx.reject("character");
                }
            }
            Action::Backspace => {
                self.form.backspace();
            }
            Action::ClearField => self.form.clear_focused(),
            Action::Back => {
                if self.resume.is_some() {
                    fx.pop = true;
                } else {
                    fx.quit = true;
                }
            }
            _ => {}
        }
    }

    fn on_response(&mut self, resp: &Response, ctx: &Ctx<'_>, fx: &mut Fx) {
        match resp {
            Response::LoggedIn(_) => {
                self.busy = false;
                self.form.set(PASSKEY, "");
                if let Some(request) = self.resume.take() {
                    fx.pop = true;
                    fx.request(request);
                    fx.info("Signed in again; retrying.");
                } else {
                    fx.replace_root = Some(Screen::Menu(MenuScreen::default()));
                    fx.info(format!("Welcome, {}.", ctx.user_name()));
                }
            }
            Response::Failed {
                request: Request::Login { .. },
                ..
            } => {
                self.busy = false;
                self.form.set(PASSKEY, "");
                self.form.set_focus(PASSKEY);
            }
            _ => {}
        }
    }

    fn render(&self, frame: &mut Frame<'_>, area: Rect, ctx: &Ctx<'_>) {
        let boxed = centered(area, 50, 9);
        let block = frame_block("Sign In", ctx);
        let inner = block.inner(boxed);
        frame.render_widget(block, boxed);
        let intro = Paragraph::new(Line::raw("Use the same account as the web app."));
        frame.render_widget(intro, Rect { height: 1, ..inner });
        let form_area = Rect {
            x: inner.x + 1,
            y: inner.y + 2,
            width: inner.width.saturating_sub(1),
            height: 2,
        };
        self.form.render(frame, form_area, ctx.theme, !self.busy);
    }
}
