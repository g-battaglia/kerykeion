//! Typed coordinate, location and local-date labels for chart information rows.

use crate::foundation::time::{IsoDisplayProfile, parse_iso_display_fields};
use crate::rendering::aspect_grids::AspectListError as Error;
use bigdecimal::{BigDecimal, FromPrimitive, RoundingMode, num_bigint::BigInt};

/// Report a missing extended-year delimiter without inventing a parser cause.
fn invalid(message: impl Into<String>) -> Error {
    Error::Application(crate::foundation::error::KerykeionError::value_error(
        message,
    ))
}

/// Decode the actual finite binary64 operand and round to an arbitrary integer.
fn rounded(value: f64) -> Result<BigInt, Error> {
    if value.is_nan() {
        return Err(Error::Value("cannot convert float NaN to integer"));
    }
    if value.is_infinite() {
        return Err(Error::Overflow("cannot convert float infinity to integer"));
    }
    let (value, _) = BigDecimal::from_f64(value)
        .expect("finite binary64 conversion")
        .with_scale_round(0, RoundingMode::HalfEven)
        .into_bigint_and_exponent();
    Ok(value)
}

/// Convert degrees to signed D/M/S text after the existing half-even rounding.
/// Multiplication is binary64; the rounded seconds retain exact integer storage.
pub(crate) fn native_coordinate(
    value: f64,
    positive: &str,
    negative: &str,
) -> Result<String, Error> {
    let (magnitude, label) = if value < 0.0 {
        (value.abs(), negative)
    } else {
        (value, positive)
    };
    let seconds = rounded(magnitude * 3600.0)?;
    let degrees = &seconds / 3600_i32;
    let remainder = &seconds % 3600_i32;
    let minutes = &remainder / 60_i32;
    let seconds = &remainder % 60_i32;
    Ok(format!("{degrees}°{minutes}'{seconds}\" {label}"))
}

/// Preserve the supplied BCE/year-zero spelling without reparsing civil fields.
fn extended_datetime(value: &str) -> Result<String, Error> {
    let (sign, rest) = value
        .strip_prefix('-')
        .map_or(("", value), |rest| ("-", rest));
    let (year, remainder) = rest
        .split_once('-')
        .ok_or_else(|| invalid("not enough values to unpack (expected 2, got 1)"))?;
    let (date, time) = remainder
        .split_once('T')
        .ok_or_else(|| invalid("not enough values to unpack (expected 2, got 1)"))?;
    let (time, zone) = time
        .rfind(['+', '-'])
        .map_or((time, ""), |at| time.split_at(at));
    Ok(format!(
        "{sign}{year}-{date} {} [{zone}]",
        time.chars().take(5).collect::<String>()
    ))
}

/// Render local civil fields and a minute-rounded offset through the existing
/// ISO parser/formatter. No timezone lookup or instant conversion is performed.
pub(crate) fn native_datetime(value: &str) -> Result<String, Error> {
    if value.starts_with('-') || value.starts_with("0000-") {
        return extended_datetime(value);
    }
    let instant = parse_iso_display_fields(value, IsoDisplayProfile::Python312)
        .map_err(Error::Application)?;
    let minutes = rounded(instant.offset_microseconds.unwrap_or(0) as f64 / 1_000_000.0 / 60.0)?;
    let zero = BigInt::from(0);
    let (sign, magnitude) = if minutes < zero {
        ("-", -minutes)
    } else {
        ("+", minutes)
    };
    let hours = &magnitude / 60_i32;
    let minutes = &magnitude % 60_i32;
    let stamp =
        crate::foundation::calendar_utilities::native_datetime_format(instant, "%Y-%m-%d %H:%M")
            .map_err(Error::Application)?;
    Ok(format!("{stamp} [{sign}{hours:02}:{minutes:02}]"))
}

/// Original first/last comma-token choice and signed character-prefix slicing.
fn shortened_location(value: &str, maximum: i128) -> String {
    if value.chars().count() as i128 <= maximum {
        return value.to_owned();
    }
    let selected = value.split_once(',').map(|(first, _)| {
        let last = value.rsplit_once(',').expect("the first comma exists").1;
        format!("{first}, {last}")
    });
    let selected = selected.as_deref().unwrap_or(value);
    let length = selected.chars().count();
    if length as i128 <= maximum {
        return selected.to_owned();
    }
    let end = if maximum < 0 {
        length.saturating_sub(usize::try_from(maximum.unsigned_abs()).unwrap_or(usize::MAX))
    } else {
        length.min(usize::try_from(maximum).unwrap_or(usize::MAX))
    };
    format!("{}...", selected.chars().take(end).collect::<String>())
}

/// Shorten a location using an unsigned character budget, retaining whitespace.
pub(crate) fn native_location(value: &str, maximum: usize) -> String {
    shortened_location(value, maximum as i128)
}

/// Shorten a location using the public signed character-prefix budget.
pub(crate) fn native_location_signed(value: &str, maximum: i64) -> String {
    shortened_location(value, i128::from(maximum))
}
