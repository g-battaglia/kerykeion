//! Decimal fields in the supported civil date and time text formats.

use std::sync::OnceLock;

use super::numbers::number_text::parse_integer_checked;

/// Read year, month and day from hyphen-separated decimal text.
///
/// The year has one to five digits and may start with a minus sign. Month and
/// day each have one or two digits. Surrounding whitespace is allowed.
/// Returns None for invalid text; callers apply calendar and range rules.
pub fn parse_calendar_fields(value: &str) -> Option<[i32; 3]> {
    static PATTERN: OnceLock<regex::Regex> = OnceLock::new();
    let pattern = PATTERN.get_or_init(|| {
        regex::Regex::new(r"^[\s\x1c-\x1f]*(-?\d{1,5})-(\d{1,2})-(\d{1,2})[\s\x1c-\x1f]*$")
            .expect("valid date grammar")
    });
    decimal_fields(value, pattern)
}

/// Read hour, minute and optional seconds from colon-separated decimal text.
///
/// The hour has one or two digits. Minutes and present seconds have two digits.
/// Absent seconds are zero. Surrounding whitespace is allowed.
/// Returns None for invalid text; callers apply clock and range rules.
pub fn parse_clock_fields(value: &str) -> Option<[i32; 3]> {
    static PATTERN: OnceLock<regex::Regex> = OnceLock::new();
    let pattern = PATTERN.get_or_init(|| {
        regex::Regex::new(r"^[\s\x1c-\x1f]*(\d{1,2}):(\d{2})(?::(\d{2}))?[\s\x1c-\x1f]*$")
            .expect("valid time grammar")
    });
    decimal_fields(value, pattern)
}

fn decimal_fields(value: &str, pattern: &regex::Regex) -> Option<[i32; 3]> {
    let matched = pattern.captures(value)?;
    Some(std::array::from_fn(|index| {
        matched.get(index + 1).map_or(0, |group| {
            let value = parse_integer_checked(group.as_str())
                .expect("date and time grammar admits only signed decimal groups");
            i32::try_from(value).expect("date and time grammar admits at most five digits")
        })
    }))
}
