//! Decimal integer and floating-point text used by model and command input.

/// Split off one ASCII sign (`int()` / `float()` strip surrounding
/// whitespace themselves and accept a single leading `+` / `-`).
fn split_sign(text: &str) -> (&str, &str) {
    if let Some(rest) = text.strip_prefix('+') {
        ("+", rest)
    } else if let Some(rest) = text.strip_prefix('-') {
        ("-", rest)
    } else {
        ("", text)
    }
}

/// Failure to read a signed 64-bit decimal integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntegerParseError {
    /// Input is not a decimal integer with optional sign/interior underscores.
    Syntax,
    /// Valid integer exceeds the native i64 domain; never round through float.
    Capacity,
}

/// Parse a signed decimal integer with checked i64 capacity.
/// Surrounding whitespace, one ASCII sign, Unicode decimal digits and single
/// interior underscores are accepted.
///
/// # Errors
///
/// Returns [`IntegerParseError::Syntax`] for invalid grammar and
/// [`IntegerParseError::Capacity`] for integers outside the i64 range.
pub fn parse_integer_checked(raw: &str) -> std::result::Result<i64, IntegerParseError> {
    normalized_integer(raw)?
        .parse()
        .map_err(|_| IntegerParseError::Capacity)
}

/// Normalize the existing signed decimal grammar without choosing integer capacity.
/// Unicode decimal membership and underscore/error order remain shared with the
/// checked public i64 reader; model fields apply their existing ASCII boundary.
pub(crate) fn normalized_integer(raw: &str) -> std::result::Result<String, IntegerParseError> {
    let decimal = decimal_grammar();
    let (sign, rest) = split_sign(raw.trim());
    let mut digits = String::new();
    let mut previous_separator = true;
    for ch in rest.chars() {
        if ch == '_' {
            if previous_separator {
                return Err(IntegerParseError::Syntax);
            }
            previous_separator = true;
        } else {
            let digit = decimal_digit(ch, decimal).ok_or(IntegerParseError::Syntax)?;
            digits.push(char::from_digit(digit, 10).expect("decimal scalar"));
            previous_separator = false;
        }
    }
    if previous_separator {
        return Err(IntegerParseError::Syntax);
    }
    if sign == "-" {
        digits.insert(0, '-');
    }
    Ok(digits)
}

/// Shared decimal membership for integer and floating-point CLI primitives.
/// This table is the same native Unicode classifier used by civil-date parsing.
fn decimal_grammar() -> &'static regex::Regex {
    use std::sync::OnceLock;
    static DECIMAL: OnceLock<regex::Regex> = OnceLock::new();
    DECIMAL.get_or_init(|| regex::Regex::new(r"^\d$").expect("decimal grammar"))
}

/// Parse supported decimal floating-point text.
/// Surrounding whitespace, an ASCII sign, exact case-insensitive inf/infinity/nan
/// words, Unicode decimal digits and underscores between digits are accepted.
/// Unicode digits normalize before decimal/exponent validation; invalid syntax
/// returns None. Signed zero, overflow to infinity and negative NaN are preserved.
pub fn parse_py_float(raw: &str) -> Option<f64> {
    let (sign, rest) = split_sign(raw.trim());
    let negative = sign == "-";
    let lowered = rest.to_ascii_lowercase();
    if lowered == "inf" || lowered == "infinity" {
        return Some(if negative {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        });
    }
    if lowered == "nan" {
        return Some(if negative { -f64::NAN } else { f64::NAN });
    }
    let decimal = decimal_grammar();
    let normalized: String = lowered
        .chars()
        .map(|ch| {
            decimal_digit(ch, decimal).map_or(ch, |digit| {
                char::from_digit(digit, 10).expect("decimal scalar")
            })
        })
        .collect();
    let compact = normalized.replace('_', "");
    if !valid_float_underscores(&normalized) || !valid_float_decimal(&compact) {
        return None;
    }
    let value: f64 = compact.parse().ok()?;
    Some(if negative { -value } else { value })
}

/// Whether `text` (lowercased, sign removed) carries underscores only
/// between digits, like the pin's `float()` accepts them.
fn valid_float_underscores(text: &str) -> bool {
    if text.starts_with('_') || text.ends_with('_') || text.contains("__") {
        return false;
    }
    let bytes = text.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        if *byte == b'_'
            && (!bytes[index - 1].is_ascii_digit() || !bytes[index + 1].is_ascii_digit())
        {
            return false;
        }
    }
    true
}

/// Whether `text` (lowercased, underscores removed, sign removed) is a
/// decimal float spelling: digits with at most one `.` and an optional
/// `e[±]digits` exponent, with at least one digit overall.
fn valid_float_decimal(text: &str) -> bool {
    let (mantissa, exponent) = match text.split_once('e') {
        Some((mantissa, exponent)) => (mantissa, Some(exponent)),
        None => (text, None),
    };
    if let Some(exponent) = exponent {
        let (_, digits) = split_sign(exponent);
        if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return false;
        }
    }
    let (int_part, frac_part) = match mantissa.split_once('.') {
        Some((int_part, frac_part)) => (int_part, Some(frac_part)),
        None => (mantissa, None),
    };
    let int_ok = !int_part.is_empty() && int_part.bytes().all(|byte| byte.is_ascii_digit());
    match frac_part {
        None => int_ok,
        Some(frac_part) => {
            let frac_ok = frac_part.bytes().all(|byte| byte.is_ascii_digit());
            frac_ok && (int_ok || !frac_part.is_empty())
        }
    }
}

/// Decode one decimal scalar using the existing native Unicode regex table.
/// ASCII takes the direct path; adjacent non-ASCII runs repeat every ten values.
/// Non-decimal input returns None without guessing another numeric category.
fn decimal_digit(ch: char, decimal: &regex::Regex) -> Option<u32> {
    if ch.is_ascii_digit() {
        return Some(ch as u32 - '0' as u32);
    }
    if !decimal.is_match(&ch.to_string()) {
        return None;
    }
    let mut first = ch as u32;
    while let Some(previous) = first.checked_sub(1).and_then(char::from_u32) {
        if !decimal.is_match(&previous.to_string()) {
            break;
        }
        first -= 1;
    }
    Some((ch as u32 - first) % 10)
}

#[cfg(test)]
mod tests {
    use super::{IntegerParseError, parse_integer_checked, parse_py_float};

    #[test]
    fn checked_render_integer_grammar_and_capacity() {
        for (raw, value) in [
            ("1_2", 12),
            (" +١٢ ", 12),
            ("-１２", -12),
            ("-9223372036854775808", i64::MIN),
            ("+0001", 1),
        ] {
            assert_eq!(parse_integer_checked(raw), Ok(value));
        }
        for raw in ["", "1.2", "1__2", "_1", "1_", "²", "0x12", "--1"] {
            assert_eq!(parse_integer_checked(raw), Err(IntegerParseError::Syntax));
        }
        assert_eq!(
            parse_integer_checked("9223372036854775808"),
            Err(IntegerParseError::Capacity)
        );
    }

    #[test]
    fn float_grammar_edges() {
        assert_eq!(parse_py_float("3.5"), Some(3.5));
        assert_eq!(parse_py_float("  -2e-3 "), Some(-0.002));
        assert_eq!(parse_py_float("+1_0.0"), Some(10.0));
        assert!(parse_py_float("nan").expect("nan").is_nan());
        assert_eq!(parse_py_float("INF"), Some(f64::INFINITY));
        assert_eq!(parse_py_float("-Infinity"), Some(f64::NEG_INFINITY));
        assert_eq!(parse_py_float("abc"), None);
        assert_eq!(parse_py_float("1__0.0"), None);
        assert_eq!(parse_py_float(""), None);
        assert_eq!(parse_py_float("1e"), None);
        assert_eq!(parse_py_float("."), None);
        assert_eq!(parse_py_float(".5"), Some(0.5));
    }
}
