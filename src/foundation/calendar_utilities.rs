//! Typed civil calendar, ISO labels, duration presentation and Julian conversions.
//!
//! Calendar extension callbacks use the shared typed calendar service. All civil
//! decisions, arithmetic and formatting remain native; no host object operations
//! or dynamically named utility callbacks participate.

mod duration_arithmetic;
pub(crate) use duration_arithmetic::{nearest_i64_ratio, scale_microseconds};

mod native_iso_display;

/// Format an already parsed local datetime through the existing host primitive.
///
/// Civil fields and fixed microsecond offsets retain their local identity. This
/// is primitive formatting only; callers own date/offset label selection. Host
/// formatting failures retain the existing InvalidDateTime category.
pub(crate) fn native_datetime_format(
    moment: crate::foundation::time::IsoDisplayMoment,
    format: &str,
) -> crate::foundation::error::Result<String> {
    native_iso_display::datetime_format(moment, format)
}

/// Format owned native ISO text through the same live/typed application policy.
/// The internal adapter supplies text, checked local ISO and host datetime
/// formatting primitives; no provider, Python runtime or second policy is used.
pub(crate) fn native_iso_display(
    value: &str,
    format: &str,
    profile: crate::foundation::time::IsoDisplayProfile,
) -> crate::foundation::error::Result<String> {
    native_iso_display::format(value, format, profile)
}

use crate::foundation::error::{KerykeionError, Result};

/// Apply the Julian-before-CE/Gregorian-from-CE leap rule to an astronomical year.
pub fn civil_leap_year(year: i64) -> bool {
    year.rem_euclid(4) == 0 && (year < 1 || year.rem_euclid(100) != 0 || year.rem_euclid(400) == 0)
}

/// Unvalidated integer labels for an astronomical date, including year zero.
#[derive(Clone, Copy, Debug)]
pub struct IntegerDate {
    /// Astronomical year, with zero corresponding to 1 BCE.
    pub year: i64,
    /// Month label; existence validation belongs to the caller.
    pub month: i64,
    /// Day label; existence validation belongs to the caller.
    pub day: i64,
}

/// Format integer date labels without imposing Gregorian date validation.
/// Negative years use an explicit minus; year zero renders as `0000`.
pub fn format_astronomical_date(date: &IntegerDate) -> String {
    let year = if date.year < 0 {
        format!("-{:04}", date.year.unsigned_abs())
    } else {
        format!("{:04}", date.year)
    };
    format!("{year}-{:02}-{:02}", date.month, date.day)
}

/// Parse an ISO prefix with ASCII calendar digits and return its byte offset.
pub fn parse_local_iso_prefix(text: &str) -> Option<LocalIsoPrefix> {
    ascii_local_iso_prefix(text)
}

/// Parse a timezone-naive astronomical ISO moment, preserving its input label.
/// Invalid syntax, date existence and explicit offsets keep application errors.
pub fn parse_target(value: &str) -> Result<(i32, u8, u8, f64)> {
    let text = value.trim();
    crate::foundation::time::parse_astronomical_iso_moment_with_label(
        text,
        &crate::foundation::utilities::python_repr_str(value),
    )
}

/// Format a UT Julian Day using one captured calendar service and the engine's
/// Julian-before-CE/Gregorian-from-CE convention. Datetimes use a half-second
/// nudge then truncation; dates do not round. Provider errors propagate intact.
pub fn jd_iso(
    calendar: &dyn crate::techniques::progressions::ProgressionCalendar,
    jd: f64,
    include_time: bool,
) -> Result<String> {
    if !jd.is_finite() {
        return Err(KerykeionError::InvalidDateTime(
            "Julian Day must be finite".into(),
        ));
    }
    if include_time {
        crate::foundation::time::julian_day_to_iso_datetime_with_calendar(jd, |value, gregorian| {
            calendar.revjul(value, gregorian)
        })
    } else {
        let (year, month, day, _) =
            calendar.revjul(jd, jd >= crate::foundation::time::GREGORIAN_CE_EPOCH_JD)?;
        Ok(crate::foundation::time::format_astronomical_iso_date(
            year, month, day,
        ))
    }
}

/// Convert captured civil fields to UT Julian days through the shared calendar
/// service. BCE uses Julian; CE uses Gregorian. Days normalize in that owner.
pub fn civil_jd<E>(
    year: i32,
    month: i32,
    day: i32,
    hour: f64,
    calendar: impl FnOnce(i32, i32, i32, f64, bool) -> std::result::Result<f64, E>,
) -> std::result::Result<f64, E> {
    calendar(year, month, day, hour, year >= 1)
}

/// Resolve a subject's local civil anchor through the shared birth-field owner.
/// Split fields take precedence; ISO-only anchors retain BCE and local seconds.
pub fn subject_local(
    birth: &crate::foundation::time::CivilBirthMoment,
) -> Result<(i32, u8, u8, f64)> {
    birth.resolve()
}

/// Resolve a naive CE birth datetime, retaining split-first and ISO fallback
/// semantics. Invalid components keep application errors with their causes.
pub fn subject_birth_datetime(
    birth: &crate::foundation::time::CivilBirthMoment,
) -> crate::foundation::error::Result<chrono::NaiveDateTime> {
    use crate::foundation::error::KerykeionError;
    if let Some(year) = birth.year {
        let component = |value: Option<i64>| value.and_then(|value| i32::try_from(value).ok());
        let whole = |value: Option<f64>| {
            value
                .filter(|value| {
                    value.is_finite()
                        && value.fract() == 0.0
                        && *value >= i32::MIN as f64
                        && *value <= i32::MAX as f64
                })
                .map(|value| value as i32)
        };
        let fields = component(Some(year))
            .zip(component(birth.month))
            .zip(component(birth.day))
            .zip(whole(birth.hour))
            .zip(whole(birth.minute));
        let Some(((((year, month), day), hour), minute)) = fields else {
            return Err(KerykeionError::InvalidDateTime(
                "Invalid birth date on subject: missing or unsupported integer components".into(),
            ));
        };
        if let Some(detail) = crate::foundation::time::source_civil_component_failure(
            year, month, day, hour, minute, 0,
        ) {
            let prefix = "Invalid birth date on subject: ";
            return Err(KerykeionError::ApplicationWithCause {
                message: format!("{prefix}{detail}"),
                cause: Box::new(KerykeionError::value_error(detail.to_string())),
            });
        }
        return chrono::NaiveDate::from_ymd_opt(year, month as u32, day as u32)
            .and_then(|date| date.and_hms_opt(hour as u32, minute as u32, 0))
            .ok_or_else(|| {
                KerykeionError::InvalidDateTime("Invalid birth date on subject".into())
            });
    }
    let text = birth.local_iso.as_deref().filter(|text| !text.is_empty()).or(birth.utc_iso.as_deref()).ok_or_else(|| KerykeionError::InvalidDateTime(
        "Subject carries neither birth-date components nor an ISO timestamp — cannot anchor a time-lord timeline (midpoint composites have no single moment in time).".into()
    ))?;
    crate::foundation::time::parse_iso_display_fields(
        text,
        crate::foundation::time::IsoDisplayProfile::Python314,
    )
    .map(|value| value.civil)
    .map_err(|cause| KerykeionError::ApplicationWithCause {
        message: format!(
            "Cannot parse the subject's ISO timestamp {}: {cause}",
            crate::foundation::utilities::python_repr_str(text)
        ),
        cause: Box::new(cause),
    })
}

/// Fields and consumed bytes of the local ISO-prefix grammar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalIsoPrefix {
    /// One-to-six digit signed astronomical year.
    pub year: i64,
    /// Two-digit month; prefix matching deliberately does not validate ranges.
    pub month: i64,
    /// Two-digit day; prefix matching deliberately does not validate ranges.
    pub day: i64,
    /// Two-digit hour or zero if the optional time prefix did not match.
    pub hour: i64,
    /// Two-digit minute or zero if the optional time prefix did not match.
    pub minute: i64,
    /// Whole/fractional seconds parsed together, or zero when omitted.
    pub second: f64,
    /// End byte index of the complete matched prefix in normalized ASCII text.
    pub end: usize,
}
impl LocalIsoPrefix {
    /// Decimal local hours, evaluating hour + minute/60 + second/3600 in order.
    pub fn decimal_hour(&self) -> f64 {
        self.hour as f64 + self.minute as f64 / 60.0 + self.second / 3600.0
    }
}

/// Parse the shared local ISO prefix, with optional time backtracking.
///
/// One-to-six digit signed years and exactly two-digit month/day are accepted.
/// An optional T/space hh:mm[:ss[.fraction]] group is consumed only when its
/// mandatory fields match; incomplete optional seconds/fractions remain suffixes.
/// Trailing text and range validation belong to consumers. Unicode decimal digits are normalized by the shared typed entry;
/// consumed byte offsets continue to refer to the original string.
///
/// ```
/// use kerykeion_core::foundation::calendar_utilities::parse_local_iso_prefix;
/// let date = parse_local_iso_prefix("0000-01-01T12:30:59.5+02:00").unwrap();
/// assert_eq!(date.second, 59.5);
/// assert_eq!(date.end, 21);
/// ```
fn ascii_local_iso_prefix(text: &str) -> Option<LocalIsoPrefix> {
    let bytes = text.as_bytes();
    let mut at = usize::from(bytes.first() == Some(&b'-'));
    let year_start = at;
    while bytes.get(at).is_some_and(u8::is_ascii_digit) {
        at += 1;
    }
    if !(1..=6).contains(&(at - year_start)) || bytes.get(at) != Some(&b'-') {
        return None;
    }
    let year = text[..at].parse::<i64>().ok()?;
    at += 1;
    fn two(text: &str, at: &mut usize) -> Option<i64> {
        let part = text.get(*at..*at + 2)?;
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *at += 2;
        part.parse().ok()
    }
    let month = two(text, &mut at)?;
    if bytes.get(at) != Some(&b'-') {
        return None;
    }
    at += 1;
    let day = two(text, &mut at)?;
    let mut result = LocalIsoPrefix {
        year,
        month,
        day,
        hour: 0,
        minute: 0,
        second: 0.0,
        end: at,
    };
    if matches!(bytes.get(at), Some(b'T' | b' ')) {
        let mut time_at = at + 1;
        if let Some(hour) = two(text, &mut time_at)
            && bytes.get(time_at) == Some(&b':')
        {
            time_at += 1;
            if let Some(minute) = two(text, &mut time_at) {
                result.hour = hour;
                result.minute = minute;
                result.end = time_at;
                if bytes.get(time_at) == Some(&b':') {
                    time_at += 1;
                    let second_start = time_at;
                    if two(text, &mut time_at).is_some() {
                        if bytes.get(time_at) == Some(&b'.')
                            && bytes.get(time_at + 1).is_some_and(u8::is_ascii_digit)
                        {
                            time_at += 1;
                            while bytes.get(time_at).is_some_and(u8::is_ascii_digit) {
                                time_at += 1;
                            }
                        }
                        result.second = text[second_start..time_at].parse().ok()?;
                        result.end = time_at;
                    }
                }
            }
        }
    }
    Some(result)
}

/// Format a duration captured as exact microseconds as `H:MM`.
/// The source's binary64 total-seconds rounding is applied once to the exact
/// decimal value, then its thirty-second offset, truncation and floor division.
/// i128 retains the complete public timedelta range, including negative spans.
pub fn duration_hhmm(microseconds: i128) -> String {
    let magnitude = microseconds.unsigned_abs();
    let total: f64 = format!(
        "{}{}.{:06}",
        if microseconds < 0 { "-" } else { "" },
        magnitude / 1_000_000,
        magnitude % 1_000_000
    )
    .parse()
    .expect("integer microseconds have a finite decimal representation");
    let seconds = (total + 30.0).trunc() as i128;
    let minutes = seconds.div_euclid(60);
    format!("{}:{:02}", minutes.div_euclid(60), minutes.rem_euclid(60))
}

/// Format canonical duration fields without narrowing their combined microseconds.
/// Days are signed; the remaining fields use timedelta's normalized ranges.
pub fn duration_hhmm_parts(days: i32, seconds: i32, microseconds: i32) -> String {
    duration_hhmm(
        (i128::from(days) * 86_400 + i128::from(seconds)) * 1_000_000 + i128::from(microseconds),
    )
}

/// Format a native checked signed duration with the same microsecond policy.
pub fn native_duration_hhmm(duration: chrono::Duration) -> String {
    duration_hhmm(
        i128::from(duration.num_seconds()) * 1_000_000 + i128::from(duration.subsec_micros()),
    )
}

/// Extract the local year from ISO text, preserving BCE and unsigned year zero.
/// Modern timestamps use the shared ISO parser without converting their offset.
pub fn extract_year(value: &str) -> Result<i64> {
    if let Some(rest) = value.strip_prefix('-') {
        let (year, _) = rest.split_once('-').ok_or_else(|| {
            KerykeionError::InvalidDateTime("expected a year followed by '-'".into())
        })?;
        return crate::foundation::numbers::number_text::normalized_integer(year)
            .ok()
            .and_then(|year| year.parse::<i128>().ok())
            .and_then(i128::checked_neg)
            .and_then(|year| i64::try_from(year).ok())
            .ok_or_else(|| {
                KerykeionError::InvalidDateTime("invalid integer year in ISO timestamp".into())
            });
    }
    if value.starts_with("0000") {
        return Ok(0);
    }
    use chrono::Datelike;
    Ok(i64::from(
        crate::foundation::time::parse_iso_display_fields(
            value,
            crate::foundation::time::IsoDisplayProfile::Python314,
        )?
        .civil
        .year(),
    ))
}

/// Convert a captured naive UTC datetime to Gregorian Julian days.
/// Civil arithmetic and microsecond operation order use the existing sole owner.
pub fn datetime_jd(value: chrono::NaiveDateTime) -> Result<f64> {
    use chrono::{Datelike, Timelike};
    if !(1..=9999).contains(&value.year()) {
        return Err(KerykeionError::NumericalOverflow(
            "date value out of range".into(),
        ));
    }
    Ok(crate::foundation::angles::julian_day_from_utc(
        value.year(),
        value.month() as u8,
        value.day() as u8,
        value.hour() as u8,
        value.minute() as u8,
        value.second() as u8,
        value.nanosecond(),
    ))
}

/// Convert UT Julian days through one captured Gregorian reverse-calendar service.
/// Fractional hours retain the public Julian-to-datetime microsecond projection;
/// no whole-second rounding, timezone lookup or alternate calendar is applied.
/// Nonfinite days, callback errors and civil years outside 1..=9999 fail explicitly.
pub fn julian_datetime_with_calendar(
    calendar: &dyn crate::techniques::progressions::ProgressionCalendar,
    jd: f64,
) -> crate::Result<chrono::NaiveDateTime> {
    if !jd.is_finite() {
        return Err(crate::KerykeionError::InvalidDateTime(
            "Julian Day is outside the supported civil range".into(),
        ));
    }
    let (year, month, day, hours) = calendar.revjul(jd, true)?;
    civil_datetime_from_microseconds(year, month, day, hours * 3600.0 * 1e6)
}

fn civil_datetime_from_microseconds(
    year: i32,
    month: u8,
    day: u8,
    micros: f64,
) -> crate::Result<chrono::NaiveDateTime> {
    use chrono::{Datelike, Duration, NaiveDate};
    let invalid = || {
        crate::KerykeionError::InvalidDateTime(
            "Julian Day is outside the supported civil range".into(),
        )
    };
    if !(1..=9999).contains(&year)
        || !micros.is_finite()
        || micros < i64::MIN as f64
        || micros >= -(i64::MIN as f64)
    {
        return Err(invalid());
    }
    let midnight = NaiveDate::from_ymd_opt(year, u32::from(month), u32::from(day))
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .ok_or_else(invalid)?;
    let micros = crate::foundation::numbers::round_half_even(micros, 0) as i64;
    let result = midnight
        .checked_add_signed(Duration::microseconds(micros))
        .ok_or_else(invalid)?;
    if !(1..=9999).contains(&result.year()) {
        return Err(invalid());
    }
    Ok(result)
}

/// Convert a finite UT Julian Day to the public Gregorian civil datetime.
/// The arithmetic and ties-to-even microsecond normalization are shared with
/// the public Julian conversion. Years outside 1..=9999 are checked errors.
pub fn julian_datetime(jd: f64) -> crate::Result<chrono::NaiveDateTime> {
    julian_datetime_input(crate::foundation::utilities::DegreeInput::Float(jd))
}

/// Convert an ordinary numeric Julian Day while retaining its diagnostic label.
/// The arithmetic is identical to [`julian_datetime`]; integer/Boolean inputs
/// retain their original textual kind only when a BCE refusal is constructed.
pub fn julian_datetime_input(
    input: crate::foundation::utilities::DegreeInput,
) -> crate::Result<chrono::NaiveDateTime> {
    let jd = input.real();
    use crate::KerykeionError;
    use chrono::{Duration, NaiveDate};
    let invalid = || {
        KerykeionError::InvalidDateTime("Julian Day is outside the supported civil range".into())
    };
    if !jd.is_finite() || jd.abs() > 1.0e10 {
        return Err(invalid());
    }
    let (year, month, whole_day, day_fraction) =
        crate::foundation::time::gregorian_datetime_day_fraction(jd);
    if year < 1 {
        return Err(KerykeionError::InvalidDateTime(format!(
            "julian_to_datetime cannot represent JD {} (proleptic year {year} < 1 CE): Python's datetime has no BCE support. Use the ephemeris backend's revjul for BCE dates.",
            input.display()
        )));
    }
    if year > 9999 {
        return Err(KerykeionError::InvalidDateTime(format!(
            "year must be in 1..9999, not {year}"
        )));
    }
    let date = NaiveDate::from_ymd_opt(year, u32::from(month), u32::from(whole_day))
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .ok_or_else(invalid)?;
    let micros = crate::foundation::numbers::round_half_even(day_fraction * 86400.0 * 1e6, 0);
    let result = date
        .checked_add_signed(Duration::microseconds(micros as i64))
        .ok_or_else(invalid)?;
    if !(1..=9999).contains(&chrono::Datelike::year(&result)) {
        return Err(KerykeionError::NumericalOverflow(
            "date value out of range".into(),
        ));
    }
    Ok(result)
}

/// Format astronomical civil fields through the shared ancient ISO kernel.
/// Decimal hours and east-positive offsets must be finite and their rounded
/// second counts must fit i64. Civil month/day labels use the calendar domain.
pub fn ancient_iso(year: i32, month: u8, day: u8, hour: f64, offset: f64) -> Result<String> {
    if !(1..=12).contains(&month) || day == 0 || day > 31 {
        return Err(KerykeionError::InvalidDateTime(
            "ancient ISO month/day are outside the civil range".into(),
        ));
    }
    for value in [hour, offset] {
        if !value.is_finite() || (value * 3600.0).abs() >= i64::MAX as f64 {
            return Err(KerykeionError::InvalidDateTime(
                "ancient ISO hours and offset must be finite and within native capacity".into(),
            ));
        }
    }
    Ok(crate::foundation::angles::format_ancient_iso_source(
        year, month, day, hour, offset,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::techniques::progressions::NativeProgressionCalendar;

    #[test]
    fn signed_boundaries_keep_source_truncate_then_floor_order() {
        for (seconds, label) in [
            (-91.0, "-1:58"),
            (-90.0, "-1:59"),
            (-31.0, "-1:59"),
            (-30.0, "0:00"),
            (-29.5, "0:00"),
            (29.5, "0:00"),
            (30.0, "0:01"),
            (149.0, "0:02"),
        ] {
            assert_eq!(
                native_duration_hhmm(chrono::Duration::microseconds(
                    (seconds * 1_000_000.0) as i64
                )),
                label
            );
        }
    }

    #[test]
    fn astronomical_prefix_uses_ascii_digits_and_retains_byte_offsets() {
        let text = "-0550-10-07T12:30:59.5+02:00";
        let prefix = parse_local_iso_prefix(text).unwrap();
        assert_eq!((prefix.year, prefix.month, prefix.day), (-550, 10, 7));
        assert_eq!(prefix.second, 59.5);
        assert_eq!(&text[prefix.end..], "+02:00");
        assert_eq!(parse_target("\t2026-06-04 ").unwrap(), (2026, 6, 4, 0.0));
        assert!(parse_target("2025-02-29").is_err());
        assert!(parse_target("٢٠٢٦-٠٦-٠٤").is_err());
        assert!(parse_target("\u{1c}2026-06-04\u{1f}").is_err());
        assert!(parse_target("2026-06-04T12:30Z").is_err());
    }

    #[test]
    fn calendar_labels_share_bce_seam_and_distinct_second_rounding() {
        let calendar = NativeProgressionCalendar;
        for year in [-400, -1, 0, 1, 1900, 2000, 2026] {
            assert_eq!(
                civil_leap_year(year),
                crate::foundation::time::civil_leap_year(year as i32)
            );
        }
        let day = civil_jd(-1, 12, 31, 23.0, |y, m, d, h, g| {
            use crate::techniques::progressions::ProgressionCalendar;
            calendar.julday(y, m as u8, d as u8, h, g)
        })
        .unwrap();
        assert_eq!(jd_iso(&calendar, day, false).unwrap(), "-0001-12-31");
        assert_eq!(
            jd_iso(&calendar, day, true).unwrap(),
            "-0001-12-31T23:00:00"
        );
        assert_eq!(
            format_astronomical_date(&IntegerDate {
                year: i64::MIN,
                month: -1,
                day: 0
            }),
            "-9223372036854775808--1-00"
        );
        assert_eq!(
            ancient_iso(-1, 12, 31, 86399.5 / 3600.0, 0.0).unwrap(),
            "0000-01-01T00:00:00+00:00"
        );
        assert_eq!(
            ancient_iso(0, 1, 1, -1.5 / 3600.0, -0.5 / 3600.0).unwrap(),
            "0000-01-01T-1:59:58-00:00"
        );
    }

    #[test]
    fn duration_rounding_retains_negative_microseconds_and_full_public_days() {
        for (microseconds, expected) in [
            (0, "0:00"),
            (29_999_999, "0:00"),
            (30_000_000, "0:01"),
            (90_000_000, "0:02"),
            (-30_500_000, "0:00"),
            (-31_000_000, "-1:59"),
            (-91_000_000, "-1:58"),
        ] {
            assert_eq!(duration_hhmm(microseconds), expected);
        }
        assert_eq!(duration_hhmm_parts(999_999_999, 0, 0), "23999999976:00");
        assert_eq!(duration_hhmm_parts(-999_999_999, 0, 0), "-23999999976:00");
    }

    #[test]
    fn gregorian_datetime_conversion_uses_existing_microsecond_order() {
        use chrono::NaiveDate;
        let value = NaiveDate::from_ymd_opt(2000, 1, 1)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        assert_eq!(datetime_jd(value).unwrap(), 2_451_545.0);
        assert_eq!(
            julian_datetime(1_721_425.5).unwrap(),
            NaiveDate::from_ymd_opt(1, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap()
        );
        assert!(julian_datetime(0.0).is_err());
        let KerykeionError::InvalidDateTime(message) = julian_datetime(-100_000.5).unwrap_err()
        else {
            panic!("BCE datetime must keep its calendar diagnostic");
        };
        assert!(message.contains("proleptic year -4985 < 1 CE"));
    }
}
