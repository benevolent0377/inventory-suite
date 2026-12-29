//! Monochrome-safe styling with one accent colour (SPEC §6). With `NO_COLOR`
//! every distinction is carried by modifiers (reverse/bold/underline) alone.
use ratatui::style::{Color, Modifier, Style};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub color: bool,
    pub accent: Color,
}

impl Theme {
    pub const fn mono() -> Self {
        Self {
            color: false,
            accent: Color::Reset,
        }
    }

    pub const fn accent(accent: Color) -> Self {
        Self {
            color: true,
            accent,
        }
    }

    /// Honour <https://no-color.org>: any non-empty `NO_COLOR` disables colour.
    pub fn from_env() -> Self {
        match std::env::var_os("NO_COLOR") {
            Some(v) if !v.is_empty() => Self::mono(),
            _ => Self::accent(Color::Cyan),
        }
    }

    fn fg(self, color: Color) -> Style {
        if self.color {
            Style::new().fg(color)
        } else {
            Style::new()
        }
    }

    pub fn border(self) -> Style {
        self.fg(self.accent)
    }

    pub fn title(self) -> Style {
        self.fg(self.accent).add_modifier(Modifier::BOLD)
    }

    pub const fn label(self) -> Style {
        Style::new()
    }

    pub fn value(self) -> Style {
        Style::new().add_modifier(Modifier::UNDERLINED)
    }

    pub fn read_only(self) -> Style {
        if self.color {
            Style::new().add_modifier(Modifier::DIM)
        } else {
            Style::new()
        }
    }

    pub fn focus(self) -> Style {
        Style::new().add_modifier(Modifier::REVERSED)
    }

    pub fn selected(self) -> Style {
        Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD)
    }

    pub fn hotkey(self) -> Style {
        self.fg(self.accent)
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    }

    pub fn bar(self) -> Style {
        Style::new().add_modifier(Modifier::REVERSED)
    }

    pub fn error(self) -> Style {
        if self.color {
            Style::new().fg(Color::Red).add_modifier(Modifier::BOLD)
        } else {
            Style::new().add_modifier(Modifier::BOLD)
        }
    }

    pub fn header(self) -> Style {
        Style::new().add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    }
}
