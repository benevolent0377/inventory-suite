//! The one and only place keys are bound (SPEC §6). Every F-key action has a
//! Ctrl-letter alias because tmux and some SSH clients swallow F-keys.
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

/// What a keystroke means, independent of the physical key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Help,
    Lookup,
    Toggle,
    Refresh,
    NextTab,
    Export,
    CheckIn,
    Process,
    Save,
    Back,
    Quit,
    NextField,
    PrevField,
    Enter,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    FirstRecord,
    LastRecord,
    NewRecord,
    DeleteRecord,
    Backspace,
    ClearField,
    /// `Alt+1..9`: jump to tab N (1-based).
    Tab(u8),
    /// Printable character for the focused field / menu hotkey.
    Char(char),
}

/// A function-key binding with its Ctrl alias, for the status bar and help.
#[derive(Debug, Clone, Copy)]
pub struct Binding {
    pub action: Action,
    pub fkey: Option<u8>,
    pub ctrl: Option<char>,
    pub other: Option<&'static str>,
    pub label: &'static str,
}

const fn fk(action: Action, n: u8, ctrl: char, label: &'static str) -> Binding {
    Binding {
        action,
        fkey: Some(n),
        ctrl: Some(ctrl),
        other: None,
        label,
    }
}

const fn key(action: Action, other: &'static str, label: &'static str) -> Binding {
    Binding {
        action,
        fkey: None,
        ctrl: None,
        other: Some(other),
        label,
    }
}

const fn ctrl(action: Action, c: char, label: &'static str) -> Binding {
    Binding {
        action,
        fkey: None,
        ctrl: Some(c),
        other: None,
        label,
    }
}

/// Every global binding. `translate` and the help screen are both driven
/// from this table, so they cannot disagree.
pub const BINDINGS: &[Binding] = &[
    fk(Action::Help, 1, 'g', "Help"),
    fk(Action::Lookup, 2, 'l', "Lookup"),
    fk(Action::Toggle, 3, 't', "Filter"),
    fk(Action::Refresh, 4, 'r', "Refresh"),
    fk(Action::NextTab, 5, 'o', "Next tab"),
    fk(Action::Export, 6, 'e', "Export"),
    fk(Action::CheckIn, 7, 'k', "Check in"),
    fk(Action::Process, 8, 'p', "Process"),
    fk(Action::Save, 10, 's', "Save/Post"),
    key(Action::Back, "Esc", "Back"),
    ctrl(Action::NewRecord, 'n', "New"),
    ctrl(Action::DeleteRecord, 'd', "Delete"),
    ctrl(Action::ClearField, 'u', "Clear field"),
    ctrl(Action::Quit, 'q', "Quit"),
    key(Action::NextField, "Tab", "Next field"),
    key(Action::PrevField, "S-Tab", "Prev field"),
    key(Action::PageDown, "PgDn", "Next"),
    key(Action::PageUp, "PgUp", "Prev"),
    key(Action::LastRecord, "C-PgDn", "Last"),
    key(Action::FirstRecord, "C-PgUp", "First"),
    key(Action::Tab(1), "A-1..9", "Tab N"),
];

pub fn binding(action: Action) -> Option<&'static Binding> {
    BINDINGS.iter().find(|b| b.action == action)
}

/// Short status-bar label, e.g. `F2^L Lookup`, `Esc Back`.
pub fn hint(action: Action) -> String {
    match binding(action) {
        Some(b) => {
            let mut keys = String::new();
            if let Some(n) = b.fkey {
                keys.push_str(&format!("F{n}"));
            }
            if let Some(c) = b.ctrl {
                keys.push('^');
                keys.push(c.to_ascii_uppercase());
            }
            if let Some(o) = b.other {
                keys.push_str(o);
            }
            format!("{keys} {}", b.label)
        }
        None => format!("{action:?}"),
    }
}

/// Full key description for the help screen, e.g. `F2 / Ctrl+L`.
pub fn describe(b: &Binding) -> String {
    let mut parts = Vec::new();
    if let Some(n) = b.fkey {
        parts.push(format!("F{n}"));
    }
    if let Some(c) = b.ctrl {
        parts.push(format!("Ctrl+{}", c.to_ascii_uppercase()));
    }
    if let Some(o) = b.other {
        parts.push(o.to_owned());
    }
    parts.join(" / ")
}

/// Translate a terminal key event. Release/repeat events (Windows) are ignored.
pub fn translate(event: &KeyEvent) -> Option<Action> {
    if event.kind == KeyEventKind::Release {
        return None;
    }
    let mods = event.modifiers;
    let ctrl_held = mods.contains(KeyModifiers::CONTROL);
    let alt_held = mods.contains(KeyModifiers::ALT);
    match event.code {
        KeyCode::F(n) => BINDINGS
            .iter()
            .find(|b| b.fkey == Some(n))
            .map(|b| b.action),
        KeyCode::Char(c) if ctrl_held => {
            let lower = c.to_ascii_lowercase();
            if lower == 'c' {
                return Some(Action::Quit);
            }
            BINDINGS
                .iter()
                .find(|b| b.ctrl == Some(lower))
                .map(|b| b.action)
        }
        KeyCode::Char(c) if alt_held => c
            .to_digit(10)
            .and_then(|d| u8::try_from(d).ok())
            .filter(|d| *d > 0)
            .map(Action::Tab),
        KeyCode::Char(c) => Some(Action::Char(c)),
        KeyCode::Esc => Some(Action::Back),
        KeyCode::Enter => Some(Action::Enter),
        KeyCode::Tab => Some(Action::NextField),
        KeyCode::BackTab => Some(Action::PrevField),
        KeyCode::Backspace => Some(Action::Backspace),
        KeyCode::Up => Some(Action::Up),
        KeyCode::Down => Some(Action::Down),
        KeyCode::Left => Some(Action::Left),
        KeyCode::Right => Some(Action::Right),
        KeyCode::PageUp if ctrl_held => Some(Action::FirstRecord),
        KeyCode::PageDown if ctrl_held => Some(Action::LastRecord),
        KeyCode::PageUp => Some(Action::PageUp),
        KeyCode::PageDown => Some(Action::PageDown),
        KeyCode::Home => Some(Action::Home),
        KeyCode::End => Some(Action::End),
        KeyCode::Insert if ctrl_held => Some(Action::NewRecord),
        KeyCode::Delete if ctrl_held => Some(Action::DeleteRecord),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: KeyCode, mods: KeyModifiers) -> Option<Action> {
        translate(&KeyEvent::new(code, mods))
    }

    #[test]
    fn every_fkey_has_a_ctrl_alias_that_maps_to_the_same_action() {
        for b in BINDINGS.iter().filter(|b| b.fkey.is_some()) {
            let c = b
                .ctrl
                .unwrap_or_else(|| panic!("F{:?} has no Ctrl alias", b.fkey));
            assert_eq!(
                press(KeyCode::F(b.fkey.unwrap()), KeyModifiers::NONE),
                Some(b.action)
            );
            assert_eq!(
                press(KeyCode::Char(c), KeyModifiers::CONTROL),
                Some(b.action),
                "Ctrl+{c}"
            );
        }
    }

    #[test]
    fn ctrl_letters_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for c in BINDINGS.iter().filter_map(|b| b.ctrl) {
            assert!(seen.insert(c), "Ctrl+{c} bound twice");
            // Ctrl+H/I/J/M are Backspace/Tab/Enter in many terminals; Ctrl+C is quit.
            assert!(
                !['h', 'i', 'j', 'm', 'c'].contains(&c),
                "Ctrl+{c} is not safe to bind"
            );
        }
    }

    #[test]
    fn navigation_and_text() {
        assert_eq!(
            press(KeyCode::PageDown, KeyModifiers::CONTROL),
            Some(Action::LastRecord)
        );
        assert_eq!(
            press(KeyCode::PageDown, KeyModifiers::NONE),
            Some(Action::PageDown)
        );
        assert_eq!(
            press(KeyCode::Char('2'), KeyModifiers::ALT),
            Some(Action::Tab(2))
        );
        assert_eq!(
            press(KeyCode::Char('x'), KeyModifiers::SHIFT),
            Some(Action::Char('x'))
        );
        assert_eq!(
            press(KeyCode::Char('c'), KeyModifiers::CONTROL),
            Some(Action::Quit)
        );
        assert_eq!(press(KeyCode::Esc, KeyModifiers::NONE), Some(Action::Back));
        assert_eq!(press(KeyCode::F(9), KeyModifiers::NONE), None);
    }

    #[test]
    fn hints() {
        assert_eq!(hint(Action::Lookup), "F2^L Lookup");
        assert_eq!(hint(Action::Back), "Esc Back");
    }
}
