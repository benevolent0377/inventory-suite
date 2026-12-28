//! F2 lookup pop-up (SPEC §5.2): incremental search, Tab cycles the search
//! column, Enter returns the key. Data is filtered client-side from the
//! cached lists the backend returns.
use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Row, Table, TableState};

use crate::keymap::Action;
use crate::theme::Theme;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookupRow {
    /// Value returned to the field on Enter.
    pub key: String,
    pub cols: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Column {
    pub title: &'static str,
    pub width: u16,
    /// Match anywhere (description) rather than by prefix (keys).
    pub contains: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookupOutcome {
    Pending,
    Cancelled,
    Chosen(String),
}

#[derive(Debug, Clone)]
pub struct Lookup {
    pub title: &'static str,
    columns: Vec<Column>,
    rows: Vec<LookupRow>,
    search_col: usize,
    query: String,
    matches: Vec<usize>,
    selected: usize,
    offset: usize,
}

pub const VISIBLE_ROWS: usize = 12;

impl Lookup {
    pub fn new(
        title: &'static str,
        columns: Vec<Column>,
        rows: Vec<LookupRow>,
        initial: &str,
    ) -> Self {
        let mut lookup = Self {
            title,
            columns,
            rows,
            search_col: 0,
            query: String::new(),
            matches: Vec::new(),
            selected: 0,
            offset: 0,
        };
        lookup.refilter();
        // Pre-position on the field's current value, as character-mode systems do.
        if !initial.is_empty()
            && let Some(p) = lookup
                .matches
                .iter()
                .position(|i| lookup.rows.get(*i).is_some_and(|r| r.key == initial))
        {
            lookup.selected = p;
            lookup.offset = p.saturating_sub(VISIBLE_ROWS / 2);
        }
        lookup
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn search_column(&self) -> &'static str {
        self.columns.get(self.search_col).map_or("", |c| c.title)
    }

    pub fn match_count(&self) -> usize {
        self.matches.len()
    }

    pub fn selected_key(&self) -> Option<&str> {
        self.matches
            .get(self.selected)
            .and_then(|i| self.rows.get(*i))
            .map(|r| r.key.as_str())
    }

    fn refilter(&mut self) {
        let needle = self.query.to_lowercase();
        let col = self.search_col;
        let contains = self.columns.get(col).is_some_and(|c| c.contains);
        self.matches = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                let hay = r
                    .cols
                    .get(col)
                    .map(|s| s.to_lowercase())
                    .unwrap_or_default();
                if contains {
                    hay.contains(&needle)
                } else {
                    hay.starts_with(&needle)
                }
            })
            .map(|(i, _)| i)
            .collect();
        self.selected = 0;
        self.offset = 0;
    }

    fn move_by(&mut self, delta: isize) {
        let last = self.matches.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(delta).min(last);
        if self.selected < self.offset {
            self.offset = self.selected;
        } else if self.selected >= self.offset + VISIBLE_ROWS {
            self.offset = self.selected + 1 - VISIBLE_ROWS;
        }
    }

    pub fn handle(&mut self, action: Action) -> LookupOutcome {
        #[allow(clippy::cast_possible_wrap)]
        let page = VISIBLE_ROWS as isize;
        match action {
            Action::Back => return LookupOutcome::Cancelled,
            Action::Enter => {
                return self.selected_key().map_or(LookupOutcome::Pending, |k| {
                    LookupOutcome::Chosen(k.to_owned())
                });
            }
            Action::Char(c) => {
                self.query.push(c);
                self.refilter();
            }
            Action::Backspace => {
                self.query.pop();
                self.refilter();
            }
            Action::ClearField => {
                self.query.clear();
                self.refilter();
            }
            Action::NextField => {
                self.search_col = (self.search_col + 1) % self.columns.len().max(1);
                self.refilter();
            }
            Action::Up => self.move_by(-1),
            Action::Down => self.move_by(1),
            Action::PageUp => self.move_by(-page),
            Action::PageDown => self.move_by(page),
            Action::Home | Action::FirstRecord => self.move_by(isize::MIN / 2),
            Action::End | Action::LastRecord => self.move_by(isize::MAX / 2),
            _ => {}
        }
        LookupOutcome::Pending
    }

    pub fn render(&self, frame: &mut Frame<'_>, screen: Rect, theme: Theme) {
        let width: u16 = self.columns.iter().map(|c| c.width + 1).sum::<u16>() + 2;
        #[allow(clippy::cast_possible_truncation)]
        let height = VISIBLE_ROWS as u16 + 5;
        let area = centered(screen, width.min(screen.width), height.min(screen.height));
        frame.render_widget(Clear, area);
        let title = format!(" {} ({}) ", self.title, self.matches.len());
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(theme.border())
            .title(title)
            .title_style(theme.title());
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let search = format!("Search {}: {}", self.search_column(), self.query);
        frame.render_widget(
            Paragraph::new(Line::raw(search)),
            Rect { height: 1, ..inner },
        );
        let help = "Tab column  Enter select  Esc cancel";
        let help_area = Rect {
            y: inner.y + inner.height.saturating_sub(1),
            height: 1,
            ..inner
        };
        frame.render_widget(
            Paragraph::new(Line::styled(help, theme.read_only())),
            help_area,
        );

        let rows: Vec<Row<'_>> = self
            .matches
            .iter()
            .skip(self.offset)
            .take(VISIBLE_ROWS)
            .filter_map(|i| self.rows.get(*i))
            .map(|r| Row::new(r.cols.iter().map(String::as_str)))
            .collect();
        let header = Row::new(self.columns.iter().enumerate().map(|(i, c)| {
            if i == self.search_col {
                format!("{}*", c.title)
            } else {
                c.title.to_owned()
            }
        }))
        .style(theme.header());
        let widths: Vec<Constraint> = self
            .columns
            .iter()
            .map(|c| Constraint::Length(c.width))
            .collect();
        let table = Table::new(rows, widths)
            .header(header)
            .row_highlight_style(theme.selected());
        let mut state = TableState::default()
            .with_selected((!self.matches.is_empty()).then_some(self.selected - self.offset));
        let table_area = Rect {
            y: inner.y + 1,
            height: inner.height.saturating_sub(2),
            ..inner
        };
        frame.render_stateful_widget(table, table_area, &mut state);
    }
}

pub fn centered(screen: Rect, width: u16, height: u16) -> Rect {
    Rect {
        x: screen.x + screen.width.saturating_sub(width) / 2,
        y: screen.y + screen.height.saturating_sub(height) / 2,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup() -> Lookup {
        let rows = [
            ("190", "Fish"),
            ("221", "Big Fish"),
            ("AURO-001", "Aurora 1"),
            ("AURO-002", "Aurora 2"),
        ]
        .into_iter()
        .map(|(k, d)| LookupRow {
            key: k.into(),
            cols: vec![k.into(), d.into()],
        })
        .collect();
        let cols = vec![
            Column {
                title: "Item #",
                width: 10,
                contains: false,
            },
            Column {
                title: "Description",
                width: 20,
                contains: true,
            },
        ];
        Lookup::new("Items", cols, rows, "")
    }

    #[test]
    fn prefix_search_then_choose() {
        let mut l = lookup();
        for c in "au".chars() {
            l.handle(Action::Char(c));
        }
        assert_eq!(l.match_count(), 2);
        l.handle(Action::Down);
        assert_eq!(
            l.handle(Action::Enter),
            LookupOutcome::Chosen("AURO-002".into())
        );
    }

    #[test]
    fn tab_switches_to_contains_search() {
        let mut l = lookup();
        l.handle(Action::NextField);
        for c in "fish".chars() {
            l.handle(Action::Char(c));
        }
        assert_eq!(l.match_count(), 2);
        assert_eq!(l.search_column(), "Description");
    }

    #[test]
    fn empty_results_and_cancel() {
        let mut l = lookup();
        l.handle(Action::Char('z'));
        assert_eq!(l.handle(Action::Enter), LookupOutcome::Pending);
        assert_eq!(l.handle(Action::Back), LookupOutcome::Cancelled);
    }

    #[test]
    fn initial_value_preselected() {
        let cols = vec![Column {
            title: "K",
            width: 5,
            contains: false,
        }];
        let rows = (0..30)
            .map(|i| LookupRow {
                key: i.to_string(),
                cols: vec![i.to_string()],
            })
            .collect();
        let l = Lookup::new("t", cols, rows, "25");
        assert_eq!(l.selected_key(), Some("25"));
    }
}
