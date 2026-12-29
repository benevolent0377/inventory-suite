//! Shared fixed-point parsing/formatting for `Money` (scale 2) and `Qty` (scale 3).

/// Why a decimal string was rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ParseError {
    #[error("value is empty")]
    Empty,
    #[error("'{0}' is not a number")]
    Invalid(String),
    #[error("at most {0} decimal places allowed")]
    TooManyDecimals(u32),
    #[error("value is too large")]
    TooLarge,
}

/// Parse `[-]digits[.digits]` into an integer scaled by `10^scale`.
/// Accepts a leading `$` and `,` thousands separators for convenience.
pub(crate) fn parse_fixed(input: &str, scale: u32) -> Result<i64, ParseError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(ParseError::Empty);
    }
    let (negative, rest) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed),
    };
    let rest = rest.strip_prefix('$').unwrap_or(rest);
    let cleaned: String = rest.chars().filter(|c| *c != ',').collect();
    let (whole, frac) = match cleaned.split_once('.') {
        Some((w, f)) => (w, f),
        None => (cleaned.as_str(), ""),
    };
    let invalid = || ParseError::Invalid(input.trim().to_owned());
    if (whole.is_empty() && frac.is_empty())
        || !whole.chars().all(|c| c.is_ascii_digit())
        || !frac.chars().all(|c| c.is_ascii_digit())
    {
        return Err(invalid());
    }
    let frac_len = u32::try_from(frac.len()).map_err(|_| ParseError::TooManyDecimals(scale))?;
    if frac_len > scale {
        return Err(ParseError::TooManyDecimals(scale));
    }
    let factor = 10_i64.checked_pow(scale).ok_or(ParseError::TooLarge)?;
    let whole_val: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().map_err(|_| ParseError::TooLarge)?
    };
    let frac_val: i64 = if frac.is_empty() {
        0
    } else {
        let pad = 10_i64
            .checked_pow(scale - frac_len)
            .ok_or(ParseError::TooLarge)?;
        frac.parse::<i64>()
            .map_err(|_| invalid())?
            .checked_mul(pad)
            .ok_or(ParseError::TooLarge)?
    };
    let magnitude = whole_val
        .checked_mul(factor)
        .and_then(|v| v.checked_add(frac_val))
        .ok_or(ParseError::TooLarge)?;
    Ok(if negative { -magnitude } else { magnitude })
}

/// Format a scaled integer with exactly `min_decimals`..=`scale` decimals,
/// trimming trailing zeros beyond `min_decimals`.
pub(crate) fn format_fixed(value: i64, scale: u32, min_decimals: u32) -> String {
    let factor = 10_u64.pow(scale);
    let magnitude = value.unsigned_abs();
    let whole = magnitude / factor;
    let frac = magnitude % factor;
    let mut frac_str = format!("{frac:0width$}", width = scale as usize);
    while frac_str.len() > min_decimals as usize && frac_str.ends_with('0') {
        frac_str.pop();
    }
    let sign = if value < 0 { "-" } else { "" };
    if frac_str.is_empty() {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{frac_str}")
    }
}

/// Is `partial` an acceptable *prefix* of a decimal with `scale` places?
/// Used by numeric fields to reject bad keystrokes immediately (SPEC §6).
pub(crate) fn is_partial_fixed(partial: &str, scale: u32, allow_negative: bool) -> bool {
    let rest = match partial.strip_prefix('-') {
        Some(rest) if allow_negative => rest,
        Some(_) => return false,
        None => partial,
    };
    let mut parts = rest.splitn(2, '.');
    let whole = parts.next().unwrap_or("");
    let frac = parts.next();
    if !whole.chars().all(|c| c.is_ascii_digit()) || whole.len() > 12 {
        return false;
    }
    match frac {
        None => true,
        Some(f) => scale > 0 && f.len() <= scale as usize && f.chars().all(|c| c.is_ascii_digit()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_forms() {
        assert_eq!(parse_fixed("12.5", 2), Ok(1250));
        assert_eq!(parse_fixed("-0.05", 2), Ok(-5));
        assert_eq!(parse_fixed("$1,234.56", 2), Ok(123_456));
        assert_eq!(parse_fixed(".5", 3), Ok(500));
        assert_eq!(parse_fixed("7", 3), Ok(7000));
        assert_eq!(parse_fixed("1.234", 2), Err(ParseError::TooManyDecimals(2)));
        assert!(matches!(parse_fixed("abc", 2), Err(ParseError::Invalid(_))));
        assert!(matches!(parse_fixed("-", 2), Err(ParseError::Invalid(_))));
        assert_eq!(parse_fixed("", 2), Err(ParseError::Empty));
    }

    #[test]
    fn formats() {
        assert_eq!(format_fixed(1250, 2, 2), "12.50");
        assert_eq!(format_fixed(-5, 2, 2), "-0.05");
        assert_eq!(format_fixed(1500, 3, 0), "1.5");
        assert_eq!(format_fixed(2000, 3, 0), "2");
    }

    #[test]
    fn partial_input() {
        assert!(is_partial_fixed("", 2, true));
        assert!(is_partial_fixed("-", 2, true));
        assert!(!is_partial_fixed("-", 2, false));
        assert!(is_partial_fixed("12.", 2, false));
        assert!(is_partial_fixed("12.34", 2, false));
        assert!(!is_partial_fixed("12.345", 2, false));
        assert!(!is_partial_fixed("1.2.", 3, false));
        assert!(!is_partial_fixed("1a", 3, false));
        assert!(!is_partial_fixed("1.", 0, false));
    }
}
