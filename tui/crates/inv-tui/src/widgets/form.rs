//! Record-maintenance form: labelled fields, optional tabs, focus, dirty tracking.
use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::field::Field;
use crate::theme::Theme;

pub const LABEL_WIDTH: u16 = 16;

#[derive(Debug, Clone, Default)]
pub struct Form {
    fields: Vec<Field>,
    field_tab: Vec<usize>,
    notes: Vec<String>,
    tabs: Vec<&'static str>,
    tab: usize,
    focus: usize,
    baseline: Vec<String>,
}

impl Form {
    pub fn new(tabs: &[&'static str]) -> Self {
        Self {
            tabs: tabs.to_vec(),
            ..Self::default()
        }
    }

    /// Add a field to tab `tab` and return its index.
    pub fn add(&mut self, tab: usize, field: Field) -> usize {
        self.fields.push(field);
        self.field_tab.push(tab);
        self.notes.push(String::new());
        self.baseline.push(String::new());
        self.fields.len() - 1
    }

    pub fn field(&self, i: usize) -> Option<&Field> {
        self.fields.get(i)
    }

    pub fn value(&self, i: usize) -> &str {
        self.fields.get(i).map_or("", Field::trimmed)
    }

    pub fn set(&mut self, i: usize, value: impl Into<String>) {
        if let Some(f) = self.fields.get_mut(i) {
            f.set(value);
        }
    }

    /// Text shown to the right of a field (e.g. the vendor name next to Vendor #).
    pub fn note(&mut self, i: usize, text: impl Into<String>) {
        if let Some(n) = self.notes.get_mut(i) {
            *n = text.into();
        }
    }

    pub fn set_read_only(&mut self, i: usize, read_only: bool) {
        if let Some(f) = self.fields.get_mut(i) {
            f.read_only = read_only;
        }
    }

    pub const fn focus(&self) -> usize {
        self.focus
    }

    pub fn focused(&self) -> Option<&Field> {
        self.fields.get(self.focus)
    }

    pub const fn tab(&self) -> usize {
        self.tab
    }

    pub fn tab_names(&self) -> &[&'static str] {
        &self.tabs
    }

    fn editable_in_tab(&self, tab: usize) -> impl Iterator<Item = usize> + '_ {
        (0..self.fields.len()).filter(move |i| {
            self.field_tab.get(*i) == Some(&tab)
                && self.fields.get(*i).is_some_and(|f| !f.read_only)
        })
    }

    pub fn set_focus(&mut self, i: usize) {
        if let Some(tab) = self.field_tab.get(i) {
            self.tab = *tab;
            self.focus = i;
        }
    }

    /// Focus the first editable field of the current tab.
    pub fn focus_first(&mut self) {
        let first = self.editable_in_tab(self.tab).next();
        if let Some(i) = first {
            self.focus = i;
        }
    }

    /// Move to the next editable field in this tab. Returns `true` if focus
    /// wrapped from the last field back to the first.
    pub fn next_field(&mut self) -> bool {
        let order: Vec<usize> = self.editable_in_tab(self.tab).collect();
        let Some(first) = order.first().copied() else {
            return false;
        };
        let next = order
            .iter()
            .position(|i| *i == self.focus)
            .map(|p| order.get(p + 1).copied());
        match next {
            Some(Some(next)) => {
                self.focus = next;
                false
            }
            // On the last field: wrap.
            Some(None) => {
                self.focus = first;
                true
            }
            // Focus was on a read-only/other-tab field.
            None => {
                self.focus = first;
                false
            }
        }
    }

    pub fn prev_field(&mut self) {
        let order: Vec<usize> = self.editable_in_tab(self.tab).collect();
        let p = order.iter().position(|i| *i == self.focus).unwrap_or(0);
        let prev = if p == 0 {
            order.last()
        } else {
            order.get(p - 1)
        };
        if let Some(prev) = prev {
            self.focus = *prev;
        }
    }

    pub fn set_tab(&mut self, tab: usize) {
        if tab < self.tabs.len().max(1) {
            self.tab = tab;
            self.focus_first();
        }
    }

    pub fn next_tab(&mut self) {
        let count = self.tabs.len().max(1);
        self.set_tab((self.tab + 1) % count);
    }

    pub fn input(&mut self, c: char) -> bool {
        self.fields.get_mut(self.focus).is_some_and(|f| f.input(c))
    }

    pub fn backspace(&mut self) -> bool {
        self.fields
            .get_mut(self.focus)
            .is_some_and(Field::backspace)
    }

    pub fn clear_focused(&mut self) {
        if let Some(f) = self.fields.get_mut(self.focus).filter(|f| !f.read_only) {
            f.clear();
        }
    }

    pub fn clear_all(&mut self) {
        for f in &mut self.fields {
            f.clear();
        }
        for n in &mut self.notes {
            n.clear();
        }
        self.mark_clean();
    }

    /// Any editable field differs from the last `mark_clean`. Read-only
    /// fields (on-hand, computed values) never make a form dirty.
    pub fn is_dirty(&self) -> bool {
        self.fields
            .iter()
            .zip(&self.baseline)
            .any(|(f, b)| !f.read_only && f.value() != b)
    }

    pub fn mark_clean(&mut self) {
        self.baseline = self.fields.iter().map(|f| f.value().to_owned()).collect();
    }

    /// First required field that is empty, so the caller can focus it.
    pub fn missing_required(&self) -> Option<(usize, &'static str)> {
        self.fields
            .iter()
            .enumerate()
            .find(|(_, f)| f.required && !f.read_only && f.is_empty())
            .map(|(i, f)| (i, f.label))
    }

    /// Draw the tab strip (if any) and the current tab's fields.
    /// `active` = keyboard focus is inside this form.
    pub fn render(&self, frame: &mut Frame<'_>, area: Rect, theme: Theme, active: bool) {
        let mut lines: Vec<Line<'_>> = Vec::new();
        if self.tabs.len() > 1 {
            let mut spans = Vec::new();
            for (i, name) in self.tabs.iter().enumerate() {
                let text = format!(" {}:{name} ", i + 1);
                spans.push(if i == self.tab {
                    Span::styled(text, theme.selected())
                } else {
                    Span::raw(text)
                });
                spans.push(Span::raw(" "));
            }
            lines.push(Line::from(spans));
            lines.push(Line::raw(""));
        }
        let mut cursor = None;
        for (i, field) in self.fields.iter().enumerate() {
            if self.field_tab.get(i) != Some(&self.tab) {
                continue;
            }
            let focused = active && i == self.focus;
            let row = u16::try_from(lines.len()).unwrap_or(u16::MAX);
            lines.push(field_line(
                field,
                self.notes.get(i).map_or("", String::as_str),
                focused,
                theme,
            ));
            if focused && !field.read_only {
                let typed = u16::try_from(field.value().chars().count())
                    .unwrap_or(0)
                    .min(field.width);
                cursor = Some(Position::new(
                    area.x + LABEL_WIDTH + 1 + typed,
                    area.y + row,
                ));
            }
        }
        frame.render_widget(Paragraph::new(lines), area);
        if let Some(pos) = cursor.filter(|p| area.contains(*p)) {
            frame.set_cursor_position(pos);
        }
    }
}

/// `Label.......... [value     ] note`
pub fn field_line<'a>(field: &'a Field, note: &'a str, focused: bool, theme: Theme) -> Line<'a> {
    let marker = if field.required { "*" } else { "" };
    let mut label = format!("{}{marker}", field.label);
    let width = usize::from(LABEL_WIDTH);
    while label.chars().count() < width {
        label.push('.');
    }
    let value = field.display(focused);
    let style = if focused {
        theme.focus()
    } else if field.read_only {
        theme.read_only()
    } else {
        theme.value()
    };
    let mut spans = vec![
        Span::styled(label, theme.label()),
        Span::raw(" "),
        Span::styled(value, style),
    ];
    if field.lookup && focused {
        spans.push(Span::raw(" F2"));
    }
    if !note.is_empty() {
        spans.push(Span::raw(" "));
        spans.push(Span::styled(note, theme.read_only()));
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::field::Kind;

    fn sample() -> Form {
        let mut f = Form::new(&["Main", "Prices"]);
        f.add(0, Field::new("A", Kind::Text, 5));
        f.add(0, Field::new("B", Kind::Text, 5).read_only());
        f.add(0, Field::new("C", Kind::Text, 5).required());
        f.add(1, Field::new("D", Kind::Text, 5));
        f
    }

    #[test]
    fn focus_skips_read_only_and_wraps_within_tab() {
        let mut f = sample();
        f.focus_first();
        assert_eq!(f.focus(), 0);
        assert!(!f.next_field());
        assert_eq!(f.focus(), 2);
        assert!(f.next_field());
        assert_eq!(f.focus(), 0);
        f.prev_field();
        assert_eq!(f.focus(), 2);
        f.next_tab();
        assert_eq!((f.tab(), f.focus()), (1, 3));
        f.next_tab();
        assert_eq!((f.tab(), f.focus()), (0, 0));
    }

    #[test]
    fn dirty_and_required() {
        let mut f = sample();
        f.mark_clean();
        assert!(!f.is_dirty());
        assert_eq!(f.missing_required(), Some((2, "C")));
        f.set_focus(2);
        assert!(f.input('x'));
        assert!(f.is_dirty());
        assert_eq!(f.missing_required(), None);
        f.mark_clean();
        assert!(!f.is_dirty());
    }
}
