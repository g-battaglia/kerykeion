//! Direct native ISO display formatting over local civil fields and strings.
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::time::{IsoDisplayMoment, IsoDisplayProfile};
use chrono::{Datelike, Timelike};

fn invalid(message: impl Into<String>) -> KerykeionError {
    KerykeionError::InvalidDateTime(message.into())
}

/// Format whole/fractional fixed offsets as datetime's numeric primitive does.
/// Microseconds are signed east-positive; separators apply only to HH/MM/SS.
fn offset_text(microseconds: i64, separator: &str) -> String {
    let sign = if microseconds < 0 { '-' } else { '+' };
    let absolute = microseconds.unsigned_abs();
    let seconds = absolute / 1_000_000;
    let mut value = format!(
        "{sign}{:02}{separator}{:02}",
        seconds / 3600,
        seconds / 60 % 60
    );
    if !seconds.is_multiple_of(60) || !absolute.is_multiple_of(1_000_000) {
        value.push_str(&format!("{separator}{:02}", seconds % 60));
    }
    if !absolute.is_multiple_of(1_000_000) {
        value.push_str(&format!(".{:06}", absolute % 1_000_000));
    }
    value
}

/// Supply datetime-specific microsecond/offset/name directives to host strftime.
/// Escaped percents stay escaped; other directives and Unicode/NUL chunks use
/// the current native platform service. Civil fields stay local, never UTC.
/// This is datetime primitive formatting; the shared core selects its use.
pub(super) fn datetime_format(moment: IsoDisplayMoment, format: &str) -> Result<String> {
    let mut rewritten = String::new();
    let mut chars = format.chars().peekable();
    while let Some(value) = chars.next() {
        if value != '%' {
            rewritten.push(value);
            continue;
        }
        let Some(next) = chars.next() else {
            rewritten.push('%');
            break;
        };
        match next {
            'f' => rewritten.push_str(&format!("{:06}", moment.civil.nanosecond() / 1000)),
            'z' => {
                if let Some(offset) = moment.offset_microseconds {
                    rewritten.push_str(&offset_text(offset, ""));
                }
            }
            ':' if chars.peek() == Some(&'z') => {
                chars.next();
                if let Some(offset) = moment.offset_microseconds {
                    rewritten.push_str(&offset_text(offset, ":"));
                }
            }
            'Z' => {
                if let Some(offset) = moment.offset_microseconds {
                    rewritten.push_str("UTC");
                    if offset != 0 {
                        rewritten.push_str(&offset_text(offset, ":"));
                    }
                }
            }
            other => {
                rewritten.push('%');
                rewritten.push(other);
            }
        }
    }
    let civil = moment.civil;
    crate::platform::strftime(
        crate::platform::CivilFields {
            year: civil.year(),
            month: civil.month(),
            day: civil.day(),
            hour: civil.hour(),
            minute: civil.minute(),
            second: civil.second(),
            weekday: civil.weekday().num_days_from_sunday(),
            ordinal: civil.ordinal0(),
        },
        &rewritten,
    )
    .map_err(|e| invalid(e.to_string()))
}

/// Format modern local fields or ordered, unvalidated astronomical date tokens.
/// BCE/year-zero substitutions intentionally leave unsupported directives alone;
/// modern civil parsing and platform strftime use their existing native owners.
pub(super) fn format(value: &str, format: &str, profile: IsoDisplayProfile) -> Result<String> {
    let negative = value.starts_with('-');
    if !negative && !value.starts_with("0000-") {
        return datetime_format(
            crate::foundation::time::parse_iso_display_fields(value, profile)?,
            format,
        );
    }
    let rest = if negative { &value[1..] } else { value };
    let (year, remainder) = rest
        .split_once('-')
        .ok_or_else(|| invalid("expected astronomical year and date separated by '-'"))?;
    let year = if negative {
        format!("-{year}")
    } else {
        year.to_owned()
    };
    let (date, mut time) = remainder.split_once('T').unwrap_or((remainder, "00:00:00"));
    if let Some((at, _)) = time
        .char_indices()
        .rev()
        .find(|(at, c)| *at > 0 && matches!(*c, '+' | '-'))
    {
        time = &time[..at];
    }
    let date: Vec<_> = date.split('-').collect();
    let time: Vec<_> = time.split(':').collect();
    let mut result = format.replace("%Y", &year);
    for (directive, tokens, index, default) in [
        ("%m", &date, 0, "01"),
        ("%d", &date, 1, "01"),
        ("%H", &time, 0, "00"),
        ("%M", &time, 1, "00"),
        ("%S", &time, 2, "00"),
    ] {
        result = result.replace(directive, tokens.get(index).copied().unwrap_or(default));
    }
    Ok(result)
}
