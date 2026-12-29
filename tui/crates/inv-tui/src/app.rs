//! Application state and the pure `update` function.
use inv_api::ApiError;
use inv_api::model::User;

use crate::cache::Cache;
use crate::cmd::{Cmd, Msg, Request, Response};
use crate::keymap::{self, Action};
use crate::screens::{LoginScreen, MenuScreen, Screen};
use crate::theme::Theme;

/// Read-only view of shared state handed to screens.
#[derive(Clone, Copy)]
pub struct Ctx<'a> {
    pub cache: &'a Cache,
    pub theme: Theme,
    pub user: Option<&'a User>,
}

impl Ctx<'_> {
    pub fn user_name(&self) -> String {
        self.user.map_or_else(String::new, |u| {
            if u.name.is_empty() {
                u.username.clone()
            } else {
                u.name.clone()
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Info,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub severity: Severity,
    pub text: String,
}

/// Which pending decision a Y/N prompt answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmTag {
    AddItem,
    DeleteItem,
    DiscardItem,
    ReloadItem(Box<inv_api::model::Product>),
    DeleteVendor,
    DiscardVendor,
    ReloadVendor(Box<inv_api::model::Vendor>),
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    pub prompt: String,
    pub tag: ConfirmTag,
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Modal {
    Confirm(Confirm),
    Help,
    /// Server unreachable. The failed request is kept so F10 can retry it
    /// without the user losing whatever form they were in (SPEC §3.3).
    Unavailable {
        request: Request,
        error: String,
    },
}

/// Side effects requested by a screen; applied by `AppState`.
#[derive(Debug, Default)]
pub struct Fx {
    pub requests: Vec<Request>,
    pub status: Option<Status>,
    pub push: Option<Screen>,
    pub pop: bool,
    pub replace_root: Option<Screen>,
    pub confirm: Option<Confirm>,
    pub export: Option<(String, String)>,
    pub quit: bool,
}

impl Fx {
    pub fn request(&mut self, r: Request) {
        self.requests.push(r);
    }

    pub fn info(&mut self, text: impl Into<String>) {
        self.status = Some(Status {
            severity: Severity::Info,
            text: text.into(),
        });
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.status = Some(Status {
            severity: Severity::Error,
            text: text.into(),
        });
    }

    /// Rejected keystroke ("beep"): flash a short message.
    pub fn reject(&mut self, what: &str) {
        self.error(format!("Invalid {what}"));
    }

    pub fn confirm(&mut self, prompt: impl Into<String>, tag: ConfirmTag) {
        self.confirm = Some(Confirm {
            prompt: prompt.into(),
            tag,
        });
    }
}

/// Static facts shown in the header.
#[derive(Debug, Clone)]
pub struct Session {
    pub server: String,
    pub demo: bool,
    /// Pre-formatted local date (computed outside `update` to keep it pure).
    pub today: String,
}

pub struct AppState {
    pub stack: Vec<Screen>,
    pub cache: Cache,
    pub user: Option<User>,
    pub modal: Option<Modal>,
    pub status: Option<Status>,
    pub pending: usize,
    pub busy_ticks: u8,
    pub theme: Theme,
    pub session: Session,
}

impl AppState {
    pub fn new(session: Session, theme: Theme, username: Option<String>) -> Self {
        Self {
            stack: vec![Screen::Login(LoginScreen::new(username, None))],
            cache: Cache::default(),
            user: None,
            modal: None,
            status: None,
            pending: 0,
            busy_ticks: 0,
            theme,
            session,
        }
    }

    pub fn ctx(&self) -> Ctx<'_> {
        Ctx {
            cache: &self.cache,
            theme: self.theme,
            user: self.user.as_ref(),
        }
    }

    pub fn top(&self) -> Option<&Screen> {
        self.stack.last()
    }

    /// "Working..." is shown once a request has been outstanding for a tick (~100 ms).
    pub const fn is_busy(&self) -> bool {
        self.pending > 0 && self.busy_ticks >= 1
    }

    pub fn update(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Tick => {
                if self.pending > 0 {
                    self.busy_ticks = self.busy_ticks.saturating_add(1);
                }
                Vec::new()
            }
            Msg::Key(event) => {
                keymap::translate(&event).map_or_else(Vec::new, |a| self.on_action(a))
            }
            Msg::Response(resp) => self.on_response(&resp),
        }
    }

    /// Exposed for tests that drive the app with abstract actions.
    pub fn on_action(&mut self, action: Action) -> Vec<Cmd> {
        if let Some(modal) = self.modal.take() {
            return self.on_modal_action(modal, action);
        }
        self.status = None;
        let mut fx = Fx::default();
        match action {
            Action::Help => {
                self.modal = Some(Modal::Help);
                return Vec::new();
            }
            Action::Quit => {
                if self.stack.iter().any(Screen::is_dirty) {
                    fx.confirm(
                        "Unsaved changes will be lost. Quit anyway? (Y/N)",
                        ConfirmTag::Quit,
                    );
                } else {
                    return vec![Cmd::Quit];
                }
            }
            _ => {
                let cache = &self.cache;
                let ctx = Ctx {
                    cache,
                    theme: self.theme,
                    user: self.user.as_ref(),
                };
                if let Some(top) = self.stack.last_mut() {
                    top.handle(action, &ctx, &mut fx);
                }
            }
        }
        self.apply(fx)
    }

    fn on_modal_action(&mut self, modal: Modal, action: Action) -> Vec<Cmd> {
        match modal {
            Modal::Help => Vec::new(), // any key closes help
            Modal::Confirm(confirm) => {
                let answer = match action {
                    Action::Char('y' | 'Y') => Some(true),
                    Action::Char('n' | 'N') | Action::Back => Some(false),
                    _ => None,
                };
                let Some(yes) = answer else {
                    self.modal = Some(Modal::Confirm(confirm));
                    return Vec::new();
                };
                if confirm.tag == ConfirmTag::Quit {
                    return if yes { vec![Cmd::Quit] } else { Vec::new() };
                }
                let mut fx = Fx::default();
                let ctx = Ctx {
                    cache: &self.cache,
                    theme: self.theme,
                    user: self.user.as_ref(),
                };
                if let Some(top) = self.stack.last_mut() {
                    top.on_confirm(confirm.tag, yes, &ctx, &mut fx);
                }
                self.apply(fx)
            }
            Modal::Unavailable { request, error } => match action {
                Action::Save | Action::Enter => {
                    let mut fx = Fx::default();
                    fx.request(request);
                    self.apply(fx)
                }
                Action::Back => {
                    self.status = Some(Status {
                        severity: Severity::Error,
                        text: format!("Could not {}", request.describe()),
                    });
                    Vec::new()
                }
                Action::Quit => vec![Cmd::Quit],
                _ => {
                    self.modal = Some(Modal::Unavailable { request, error });
                    Vec::new()
                }
            },
        }
    }

    fn on_response(&mut self, resp: &Response) -> Vec<Cmd> {
        if !matches!(resp, Response::Exported(_) | Response::ExportFailed(_)) {
            self.pending = self.pending.saturating_sub(1);
            if self.pending == 0 {
                self.busy_ticks = 0;
            }
        }
        self.update_cache(resp);
        let mut fx = Fx::default();
        match resp {
            Response::LoggedIn(user) => self.user = Some(user.clone()),
            Response::Exported(path) => fx.info(format!("Report written to {path}")),
            Response::ExportFailed(err) => fx.error(format!("Export failed: {err}")),
            Response::Failed { request, error } => match error {
                ApiError::Unreachable(detail) => {
                    tracing::warn!(?request, %detail, "server unavailable");
                    self.modal = Some(Modal::Unavailable {
                        request: request.clone(),
                        error: detail.clone(),
                    });
                }
                ApiError::Unauthorized if !matches!(request, Request::Login { .. }) => {
                    let username = self.user.as_ref().map(|u| u.username.clone());
                    fx.push = Some(Screen::Login(LoginScreen::new(
                        username,
                        Some(request.clone()),
                    )));
                    fx.error("Session expired. Sign in again to continue.");
                }
                _ => fx.error(format!("Could not {}: {error}", request.describe())),
            },
            _ => {}
        }
        let ctx = Ctx {
            cache: &self.cache,
            theme: self.theme,
            user: self.user.as_ref(),
        };
        if let Some(top) = self.stack.last_mut() {
            top.on_response(resp, &ctx, &mut fx);
        }
        self.apply(fx)
    }

    fn update_cache(&mut self, resp: &Response) {
        match resp {
            Response::Products(p) => self.cache.set_products(p.clone()),
            Response::Vendors(v) => self.cache.set_vendors(v.clone()),
            Response::ProductSaved(p) | Response::ProductConflict(p) => {
                self.cache.upsert_product(p.clone());
            }
            Response::ProductDeleted(id) => self.cache.remove_product(*id),
            Response::VendorSaved(v) | Response::VendorConflict(v) => {
                self.cache.upsert_vendor(v.clone());
            }
            Response::VendorDeleted(id) => self.cache.remove_vendor(*id),
            _ => {}
        }
    }

    fn apply(&mut self, fx: Fx) -> Vec<Cmd> {
        let mut cmds = Vec::new();
        let mut queue = vec![fx];
        // Entering a screen can itself produce effects (initial loads), so
        // process until quiescent.
        while let Some(fx) = queue.pop() {
            if let Some(status) = fx.status {
                self.status = Some(status);
            }
            for request in fx.requests {
                self.pending += 1;
                cmds.push(Cmd::Api(request));
            }
            if let Some(confirm) = fx.confirm {
                self.modal = Some(Modal::Confirm(confirm));
            }
            if let Some((name, contents)) = fx.export {
                cmds.push(Cmd::Export { name, contents });
            }
            if fx.pop {
                self.stack.pop();
                if self.stack.is_empty() {
                    cmds.push(Cmd::Quit);
                }
            }
            let entering = if let Some(root) = fx.replace_root {
                self.stack = vec![root];
                true
            } else if let Some(screen) = fx.push {
                self.stack.push(screen);
                true
            } else {
                false
            };
            if entering {
                let mut next = Fx::default();
                let ctx = Ctx {
                    cache: &self.cache,
                    theme: self.theme,
                    user: self.user.as_ref(),
                };
                if let Some(top) = self.stack.last_mut() {
                    top.on_enter(&ctx, &mut next);
                }
                queue.push(next);
            }
            if fx.quit {
                cmds.push(Cmd::Quit);
            }
        }
        cmds
    }

    /// Jump straight to the main menu (tests, or after login).
    pub fn enter_menu(&mut self) -> Vec<Cmd> {
        let fx = Fx {
            replace_root: Some(Screen::Menu(MenuScreen::default())),
            ..Fx::default()
        };
        self.apply(fx)
    }
}
