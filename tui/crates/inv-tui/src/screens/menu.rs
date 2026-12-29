//! Main menu tree (SPEC §5). Digits or hotkey letters select; typing a path
//! quickly (e.g. `1` `1`) jumps straight to a screen.
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use super::{Screen, View, frame_block};
use crate::app::{Ctx, Fx};
use crate::keymap::Action;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Items,
    Adjustments,
    Inquiry,
    StockStatus,
    Vendors,
    Orders,
    Reorder,
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    digit: char,
    hotkey: char,
    label: &'static str,
    target: Target,
}

#[derive(Debug, Clone, Copy)]
struct Group {
    digit: char,
    hotkey: char,
    label: &'static str,
    entries: &'static [Entry],
}

const fn e(digit: char, hotkey: char, label: &'static str, target: Target) -> Entry {
    Entry {
        digit,
        hotkey,
        label,
        target,
    }
}

const MENU: &[Group] = &[
    Group {
        digit: '1',
        hotkey: 'I',
        label: "Inventory",
        entries: &[
            e('1', 'I', "Items", Target::Items),
            e('2', 'A', "Adjustments", Target::Adjustments),
            e('3', 'Q', "Item Inquiry", Target::Inquiry),
            e('4', 'S', "Stock Status", Target::StockStatus),
        ],
    },
    Group {
        digit: '2',
        hotkey: 'P',
        label: "Purchasing",
        entries: &[
            e('1', 'V', "Vendors", Target::Vendors),
            e('2', 'O', "Orders / Receiving", Target::Orders),
            e('3', 'R', "Reorder Report", Target::Reorder),
        ],
    },
];

const EXIT_DIGIT: char = '9';

#[derive(Debug, Clone, Default)]
pub struct MenuScreen {
    /// Highlighted top-level row (`MENU.len()` = Exit).
    selected: usize,
    /// Highlighted entry when a submenu is open.
    sub: Option<usize>,
}

impl MenuScreen {
    fn group(&self) -> Option<&'static Group> {
        MENU.get(self.selected)
    }

    /// Open a screen. The submenu closes so that, on return, typed menu
    /// paths (`1` `2`) always start from the top level; the group stays
    /// highlighted so Enter reopens it.
    fn launch(&mut self, target: Target, fx: &mut Fx) {
        self.sub = None;
        fx.push = Some(Screen::open(target));
    }

    fn top_key(&mut self, c: char, fx: &mut Fx) {
        let upper = c.to_ascii_uppercase();
        if c == EXIT_DIGIT || upper == 'X' {
            fx.quit = true;
        } else if let Some(i) = MENU.iter().position(|g| g.digit == c || g.hotkey == upper) {
            self.selected = i;
            self.sub = Some(0);
        } else {
            fx.reject("menu choice");
        }
    }

    fn sub_key(&mut self, c: char, fx: &mut Fx) {
        let upper = c.to_ascii_uppercase();
        match self
            .group()
            .and_then(|g| g.entries.iter().find(|e| e.digit == c || e.hotkey == upper))
        {
            Some(entry) => {
                self.launch(entry.target, fx);
            }
            None => fx.reject("menu choice"),
        }
    }
}

impl View for MenuScreen {
    fn title(&self) -> &'static str {
        "Main Menu"
    }

    fn hints(&self) -> Vec<Action> {
        if self.sub.is_some() {
            vec![Action::Help, Action::Back, Action::Quit]
        } else {
            vec![Action::Help, Action::Quit]
        }
    }

    fn context(&self) -> String {
        self.sub
            .and(self.group())
            .map_or_else(String::new, |g| g.label.to_owned())
    }

    fn handle(&mut self, action: Action, _ctx: &Ctx<'_>, fx: &mut Fx) {
        match (self.sub, action) {
            (None, Action::Char(c)) => self.top_key(c, fx),
            (None, Action::Up) => self.selected = self.selected.saturating_sub(1),
            (None, Action::Down) => self.selected = (self.selected + 1).min(MENU.len()),
            (None, Action::Enter | Action::Right) => {
                if self.selected >= MENU.len() {
                    fx.quit = true;
                } else {
                    self.sub = Some(0);
                }
            }
            // Esc never exits the program by accident from the root.
            (None, Action::Back) => fx.info("Press 9 or X to exit."),
            (Some(_), Action::Char(c)) => self.sub_key(c, fx),
            (Some(i), Action::Up) => self.sub = Some(i.saturating_sub(1)),
            (Some(i), Action::Down) => {
                let last = self
                    .group()
                    .map_or(0, |g| g.entries.len().saturating_sub(1));
                self.sub = Some((i + 1).min(last));
            }
            (Some(i), Action::Enter | Action::Right) => {
                if let Some(entry) = self.group().and_then(|g| g.entries.get(i)) {
                    self.launch(entry.target, fx);
                }
            }
            (Some(_), Action::Back | Action::Left) => self.sub = None,
            _ => {}
        }
    }

    fn render(&self, frame: &mut Frame<'_>, area: Rect, ctx: &Ctx<'_>) {
        let theme = ctx.theme;
        let block = frame_block("Main Menu", ctx);
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let mut lines = vec![Line::raw("")];
        for (i, g) in MENU.iter().enumerate() {
            lines.push(menu_line(
                g.digit,
                g.hotkey,
                g.label,
                i == self.selected,
                self.sub.is_none(),
                theme,
                true,
            ));
        }
        lines.push(Line::raw(""));
        lines.push(menu_line(
            EXIT_DIGIT,
            'X',
            "Exit",
            self.selected >= MENU.len(),
            self.sub.is_none(),
            theme,
            false,
        ));
        let left = Rect {
            x: inner.x + 2,
            width: 24.min(inner.width),
            ..inner
        };
        frame.render_widget(Paragraph::new(lines), left);

        if let (Some(sub), Some(group)) = (self.sub, self.group()) {
            let height = u16::try_from(group.entries.len()).unwrap_or(0) + 2;
            let row = u16::try_from(self.selected).unwrap_or(0);
            let width = 30.min(inner.width.saturating_sub(26));
            let pop = Rect {
                x: inner.x + 26,
                y: inner.y + 1 + row,
                width,
                height,
            };
            frame.render_widget(Clear, pop);
            let block = Block::default()
                .borders(Borders::ALL)
                .border_style(theme.border())
                .title(format!(" {} ", group.label))
                .title_style(theme.title());
            let sub_inner = block.inner(pop);
            frame.render_widget(block, pop);
            let lines: Vec<Line<'_>> = group
                .entries
                .iter()
                .enumerate()
                .map(|(i, e)| menu_line(e.digit, e.hotkey, e.label, i == sub, true, theme, false))
                .collect();
            frame.render_widget(Paragraph::new(lines), sub_inner);
        }

        let tip = "Type a number or highlighted letter. 1 1 = Items, 2 2 = Orders.";
        let tip_area = Rect {
            y: inner.y + inner.height.saturating_sub(1),
            height: 1,
            ..inner
        };
        frame.render_widget(
            Paragraph::new(Line::styled(tip, theme.read_only())),
            tip_area,
        );
    }
}

/// ` 1  Inventory  ›` with the hotkey letter emphasised.
fn menu_line(
    digit: char,
    hotkey: char,
    label: &'static str,
    selected: bool,
    active: bool,
    theme: crate::theme::Theme,
    arrow: bool,
) -> Line<'static> {
    let mut spans = vec![Span::raw(format!(" {digit}  "))];
    let split = label
        .find(|c: char| c.to_ascii_uppercase() == hotkey)
        .unwrap_or(0);
    let (before, rest) = label.split_at(split);
    let mut chars = rest.chars();
    let key = chars.next().map(String::from).unwrap_or_default();
    let after: String = chars.collect();
    let base = if selected && active {
        theme.selected()
    } else if selected {
        theme.focus()
    } else {
        theme.label()
    };
    spans.push(Span::styled(before.to_owned(), base));
    spans.push(Span::styled(key, base.patch(theme.hotkey())));
    spans.push(Span::styled(after, base));
    if arrow {
        spans.push(Span::raw("  ›"));
    }
    Line::from(spans)
}
