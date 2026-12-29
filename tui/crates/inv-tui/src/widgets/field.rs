//! Fixed-width typed input field. Invalid keystrokes are rejected on entry
//! (SPEC §6), not accepted and complained about later.
use inv_core::{Money, Qty};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    /// Forced to upper case as typed.
    Upper,
    /// Displayed as `*`.
    Secret,
    /// Positive whole number.
    Int,
    Qty {
        negative: bool,
    },
    Money {
        negative: bool,
    },
    /// One character from the given set (upper-cased), e.g. posting type codes.
    Code(&'static str),
}

impl Kind {
    pub const fn is_numeric(self) -> bool {
        matches!(self, Self::Int | Self::Qty { .. } | Self::Money { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub label: &'static str,
    pub kind: Kind,
    /// Display width in cells.
    pub width: u16,
    pub max_len: usize,
    pub required: bool,
    pub read_only: bool,
    /// F2 opens a lookup on this field.
    pub lookup: bool,
    value: String,
}

impl Field {
    pub fn new(label: &'static str, kind: Kind, width: u16) -> Self {
        let max_len = match kind {
            Kind::Code(_) => 1,
            Kind::Int => 9,
            Kind::Qty { .. } | Kind::Money { .. } => 14,
            _ => usize::from(width),
        };
        Self {
            label,
            kind,
            width,
            max_len,
            required: false,
            read_only: false,
            lookup: false,
            value: String::new(),
        }
    }

    #[must_use]
    pub const fn required(mut self) -> Self {
        self.required = true;
        self
    }

    #[must_use]
    pub const fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    #[must_use]
    pub const fn with_lookup(mut self) -> Self {
        self.lookup = true;
        self
    }

    #[must_use]
    pub const fn max_len(mut self, n: usize) -> Self {
        self.max_len = n;
        self
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn trimmed(&self) -> &str {
        self.value.trim()
    }

    pub fn set(&mut self, value: impl Into<String>) {
        self.value = value.into();
    }

    pub fn clear(&mut self) {
        self.value.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.value.trim().is_empty()
    }

    /// Apply a typed character. Returns `false` (and leaves the value
    /// unchanged) when the key is not acceptable here.
    pub fn input(&mut self, c: char) -> bool {
        if self.read_only || c.is_control() {
            return false;
        }
        if let Kind::Code(allowed) = self.kind {
            let upper = c.to_ascii_uppercase();
            if allowed.contains(upper) {
                self.value = upper.to_string();
                return true;
            }
            return false;
        }
        if self.value.chars().count() >= self.max_len {
            return false;
        }
        let c = if self.kind == Kind::Upper {
            c.to_ascii_uppercase()
        } else {
            c
        };
        let mut candidate = self.value.clone();
        candidate.push(c);
        let ok = match self.kind {
            Kind::Text | Kind::Upper | Kind::Secret | Kind::Code(_) => true,
            Kind::Int => c.is_ascii_digit(),
            Kind::Qty { negative } => Qty::is_partial(&candidate, negative),
            Kind::Money { negative } => Money::is_partial(&candidate, negative),
        };
        if ok {
            self.value = candidate;
        }
        ok
    }

    pub fn backspace(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        self.value.pop().is_some()
    }

    /// Text as it should appear in the field box, fitted to `width`:
    /// numbers right-aligned, long text showing its tail while editing.
    pub fn display(&self, focused: bool) -> String {
        let width = usize::from(self.width);
        let shown: String = match self.kind {
            Kind::Secret => "*".repeat(self.value.chars().count()),
            _ => self.value.clone(),
        };
        let len = shown.chars().count();
        let fitted: String = if len > width {
            if focused {
                shown.chars().skip(len - width).collect()
            } else {
                shown
                    .chars()
                    .take(width.saturating_sub(1))
                    .chain(std::iter::once('…'))
                    .collect()
            }
        } else {
            shown
        };
        if self.kind.is_numeric() && !focused {
            format!("{fitted:>width$}")
        } else {
            format!("{fitted:<width$}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(kind: Kind, keys: &str) -> (String, Vec<bool>) {
        let mut f = Field::new("x", kind, 12);
        let accepted = keys.chars().map(|c| f.input(c)).collect();
        (f.value().to_owned(), accepted)
    }

    #[test]
    fn money_rejects_bad_keys() {
        let (v, acc) = typed(Kind::Money { negative: false }, "12a.345-");
        assert_eq!(v, "12.34");
        assert_eq!(acc, vec![true, true, false, true, true, true, false, false]);
    }

    #[test]
    fn qty_allows_three_decimals_and_sign() {
        let (v, _) = typed(Kind::Qty { negative: true }, "-1.2345");
        assert_eq!(v, "-1.234");
        let (v, _) = typed(Kind::Qty { negative: false }, "-5");
        assert_eq!(v, "5");
    }

    #[test]
    fn upper_and_code() {
        assert_eq!(typed(Kind::Upper, "ab-1").0, "AB-1");
        let (v, acc) = typed(Kind::Code("RIASL"), "xs");
        assert_eq!(v, "S");
        assert_eq!(acc, vec![false, true]);
    }

    #[test]
    fn int_and_max_len() {
        assert_eq!(typed(Kind::Int, "1a2").0, "12");
        let mut f = Field::new("x", Kind::Text, 3);
        assert!(f.input('a') && f.input('b') && f.input('c'));
        assert!(!f.input('d'));
    }

    #[test]
    fn read_only_rejects_everything() {
        let mut f = Field::new("x", Kind::Text, 5).read_only();
        assert!(!f.input('a'));
        f.set("abc");
        assert!(!f.backspace());
        assert_eq!(f.value(), "abc");
    }

    #[test]
    fn display_alignment_and_masking() {
        let mut f = Field::new("x", Kind::Money { negative: false }, 8);
        f.set("5.95");
        assert_eq!(f.display(false), "    5.95");
        assert_eq!(f.display(true), "5.95    ");
        let mut s = Field::new("x", Kind::Secret, 6);
        s.set("abc");
        assert_eq!(s.display(false), "***   ");
        let mut t = Field::new("x", Kind::Text, 4).max_len(10);
        t.set("abcdefg");
        assert_eq!(t.display(true), "defg");
        assert_eq!(t.display(false), "abc…");
    }
}
