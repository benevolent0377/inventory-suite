//! Frame layout: header, screen body, message line, key-hint status bar, modals.
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use crate::app::{AppState, Modal, Severity};
use crate::keymap::{self, Action, BINDINGS};
use crate::widgets::lookup::centered;

pub const MIN_WIDTH: u16 = 80;
pub const MIN_HEIGHT: u16 = 24;

#[allow(clippy::too_many_lines)] // straight-line layout code
pub fn view(state: &AppState, frame: &mut Frame<'_>) {
    let area = frame.area();
    let theme = state.theme;
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        let msg = format!(
            "Terminal is {}x{}; invsys needs at least {MIN_WIDTH}x{MIN_HEIGHT}.",
            area.width, area.height
        );
        frame.render_widget(Paragraph::new(msg).wrap(Wrap { trim: true }), area);
        return;
    }
    let ctx = state.ctx();
    let title = state.top().map_or("", |s| s.title());

    // Header
    let mut right = state.session.server.clone();
    if state.session.demo {
        right.push_str(" [DEMO]");
    }
    if let Some(u) = &state.user {
        right.push_str(&format!("  {}", u.username));
    }
    right.push_str(&format!("  {}", state.session.today));
    let left = format!(" invSys │ {title}");
    frame.render_widget(
        Paragraph::new(pad_between(&left, &right, area.width)).style(theme.bar()),
        Rect { height: 1, ..area },
    );

    // Body
    let body = Rect {
        y: area.y + 1,
        height: area.height - 3,
        ..area
    };
    if let Some(top) = state.top() {
        top.render(frame, body, &ctx);
    }

    // Message line
    let msg_area = Rect {
        y: area.y + area.height - 2,
        height: 1,
        ..area
    };
    let message = if state.is_busy() {
        Line::raw(" Working...")
    } else if let Some(status) = &state.status {
        let style = if status.severity == Severity::Error {
            theme.error()
        } else {
            theme.label()
        };
        Line::styled(format!(" {}", status.text), style)
    } else {
        Line::raw("")
    };
    frame.render_widget(Paragraph::new(message), msg_area);

    // Status bar
    let hints = state
        .top()
        .map(crate::screens::Screen::hints)
        .unwrap_or_default();
    let hint_text = hints
        .iter()
        .map(|a| keymap::hint(*a))
        .collect::<Vec<_>>()
        .join("  ");
    let context = state
        .top()
        .map(crate::screens::Screen::context)
        .unwrap_or_default();
    let bar_area = Rect {
        y: area.y + area.height - 1,
        height: 1,
        ..area
    };
    frame.render_widget(
        Paragraph::new(pad_between(
            &format!(" {hint_text}"),
            &format!("{context} "),
            area.width,
        ))
        .style(theme.bar()),
        bar_area,
    );

    match &state.modal {
        Some(Modal::Confirm(c)) => {
            let text = vec![
                Line::raw(c.prompt.as_str()),
                Line::raw(""),
                Line::styled("Y = yes    N / Esc = no", theme.read_only()),
            ];
            dialog(frame, area, " Confirm ", text, 60, state);
        }
        Some(Modal::Unavailable { request, error }) => {
            let text = vec![
                Line::raw(format!(
                    "Could not {}: the server did not respond.",
                    request.describe()
                )),
                Line::raw(""),
                Line::styled(error.as_str(), theme.read_only()),
                Line::raw(""),
                Line::raw("Nothing you typed has been lost."),
                Line::styled("F10 (Ctrl+S) retry      Esc cancel", theme.read_only()),
            ];
            dialog(frame, area, " Server unavailable ", text, 70, state);
        }
        Some(Modal::Help) => help(frame, area, &hints, state),
        None => {}
    }
}

fn pad_between(left: &str, right: &str, width: u16) -> String {
    let width = usize::from(width);
    let l = left.chars().count();
    let r = right.chars().count();
    if l + r + 1 > width {
        return left.chars().take(width).collect();
    }
    format!("{left}{}{right}", " ".repeat(width - l - r))
}

fn dialog(
    frame: &mut Frame<'_>,
    area: Rect,
    title: &str,
    lines: Vec<Line<'_>>,
    width: u16,
    state: &AppState,
) {
    let inner_width = width.saturating_sub(4).max(1);
    let wrapped: u16 = lines
        .iter()
        .map(|l| {
            u16::try_from(l.width())
                .unwrap_or(u16::MAX)
                .div_ceil(inner_width)
                .max(1)
        })
        .sum();
    let rect = centered(area, width.min(area.width), (wrapped + 2).min(area.height));
    frame.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(state.theme.border())
        .title(title)
        .title_style(state.theme.title());
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    let inner = Rect {
        x: inner.x + 1,
        width: inner.width.saturating_sub(2),
        ..inner
    };
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn help(frame: &mut Frame<'_>, area: Rect, screen_hints: &[Action], state: &AppState) {
    let cell = |b: &keymap::Binding| {
        let mark = if screen_hints.contains(&b.action) {
            "›"
        } else {
            " "
        };
        format!("{mark} {:<14} {:<12}", keymap::describe(b), b.label)
    };
    let mut lines = vec![Line::styled(
        "› = active on this screen.  Any key closes help.",
        state.theme.read_only(),
    )];
    lines.push(Line::raw(""));
    // Two columns so the whole table fits in 24 rows.
    let half = BINDINGS.len().div_ceil(2);
    let (left, right) = BINDINGS.split_at(half);
    for (i, l) in left.iter().enumerate() {
        let r = right.get(i).map(cell).unwrap_or_default();
        lines.push(Line::from(vec![
            Span::raw(cell(l)),
            Span::raw("  "),
            Span::raw(r),
        ]));
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled(
        "Ctrl+C quits from anywhere. Fields reject invalid keys as you type.",
        state.theme.read_only(),
    ));
    dialog(frame, area, " Help ", lines, 72, state);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pads_to_width() {
        assert_eq!(pad_between("ab", "cd", 8), "ab    cd");
        assert_eq!(pad_between("abcdef", "ghij", 8), "abcdef");
    }
}
