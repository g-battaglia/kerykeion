//! Typed target admission and Gregorian/Julian formatting for progressions.
use crate::foundation::error::{KerykeionError, Result};
use chrono::{Datelike, Duration, Timelike};
use std::sync::OnceLock;

/// Calendar captured by one predictive calculation. Years are astronomical,
/// Julian Days are UT, and hours are decimal hours. Original failures propagate.
pub trait ProgressionCalendar {
    /// Convert civil fields in the selected Gregorian or Julian calendar.
    fn julday(&self, year: i32, month: u8, day: u8, hour: f64, gregorian: bool) -> Result<f64>;
    /// Decompose a finite Julian Day in the selected calendar.
    fn revjul(&self, jd: f64, gregorian: bool) -> Result<(i32, u8, u8, f64)>;
}
/// Existing native calendar primitives, without backend acquisition.
pub struct NativeCalendar;
impl ProgressionCalendar for NativeCalendar {
    fn julday(&self, y: i32, m: u8, d: u8, h: f64, g: bool) -> Result<f64> {
        crate::foundation::time::julian_day_calendar_real(
            f64::from(y),
            f64::from(m),
            f64::from(d),
            h,
            g,
        )
    }
    fn revjul(&self, jd: f64, g: bool) -> Result<(i32, u8, u8, f64)> {
        if !jd.is_finite() {
            return Err(invalid("Julian Day must be finite"));
        }
        let minimum = self.julday(i32::MIN, 1, 1, 0.0, g)?;
        let maximum = self.julday(i32::MAX, 12, 31, 24.0, g)?;
        if !(minimum..maximum).contains(&jd) {
            return Err(invalid("Julian Day exceeds native calendar capacity"));
        }
        Ok(if g {
            crate::foundation::time::julian_to_civil_gregorian(jd)
        } else {
            crate::foundation::time::julian_to_civil_julian(jd)
        })
    }
}
pub(super) fn invalid(message: impl Into<String>) -> KerykeionError {
    KerykeionError::InvalidConfiguration(message.into())
}
/// Round to whole seconds with ties to even, carrying midnight in the same calendar.
/// Nonfinite values and native field capacity failures return a checked error.
pub fn components_with_calendar(
    calendar: &dyn ProgressionCalendar,
    jd: f64,
    g: bool,
) -> Result<(i32, u8, u8, u8, u8, u8)> {
    let (mut y, mut m, mut d, h) = calendar.revjul(jd, g)?;
    let seconds = crate::foundation::time::rounded_whole_seconds(h * 3600.0);
    if !seconds.is_finite() || !(-9223372036854775808.0..9223372036854775808.0).contains(&seconds) {
        return Err(invalid("progression integer exceeds i64"));
    }
    let mut seconds = seconds as i64;
    if seconds >= 86400 {
        let midnight = calendar.julday(y, m, d, 0.0, g)? + 1.0;
        (y, m, d, _) = calendar.revjul(midnight, g)?;
        seconds = 0;
    }
    let h =
        u8::try_from(seconds.div_euclid(3600)).map_err(|_| invalid("invalid progression hour"))?;
    Ok((
        y,
        m,
        d,
        h,
        seconds.rem_euclid(3600).div_euclid(60) as u8,
        seconds.rem_euclid(60) as u8,
    ))
}
/// Format the progression calendar convention, including BCE Julian dates.
/// Provider and whole-second decomposition errors propagate unchanged.
pub fn label_with_calendar(
    calendar: &dyn ProgressionCalendar,
    jd: f64,
    time: bool,
) -> Result<String> {
    let g = calendar.revjul(jd, true)?.0 >= 1;
    let mut fields = components_with_calendar(calendar, jd, g)?;
    if time && g && fields.0 <= 9999 {
        fields = components_with_calendar(calendar, jd, true)?;
        if !(1..=9999).contains(&fields.0) {
            return Err(invalid(format!(
                "Julian Day {} is outside Python datetime's supported year range.",
                crate::reports::report::python_float(jd)
            )));
        }
    }
    let (y, m, d, h, minute, s) = fields;
    let year = if time && g && y > 9999 {
        format!("+{y:05}")
    } else if y < 0 {
        format!("-{:04}", i64::from(y).abs())
    } else {
        format!("{y:04}")
    };
    Ok(if time {
        format!("{year}-{m:02}-{d:02}T{h:02}:{minute:02}:{s:02}.000000Z")
    } else {
        format!("{year}-{m:02}-{d:02}")
    })
}
pub(super) fn label(jd: f64, time: bool) -> Result<String> {
    label_with_calendar(&NativeCalendar, jd, time)
}
pub(super) fn progressed(natal: f64, target: f64) -> f64 {
    natal + (target - natal) / super::DAYS_PER_TROPICAL_YEAR
}

const ANCIENT_PATTERN: &str = concat!(
    r"\A(?P<year>[+-]?\d{4,})-(?P<month>\d{2})-(?P<day>\d{2})",
    r"(?:[T\s](?P<hour>\d{2})(?::(?P<minute>\d{2})",
    r"(?::(?P<second>\d{2}(?:\.\d+)?))?)?)?",
    r"(?P<tz>Z|[+-]\d{2}:?\d{2})?\z"
);
static ANCIENT_REGEX: OnceLock<regex::Regex> = OnceLock::new();
fn ancient(calendar: &dyn ProgressionCalendar, iso: &str) -> Result<f64> {
    let regex = ANCIENT_REGEX.get_or_init(|| {
        regex::Regex::new(ANCIENT_PATTERN).expect("valid astronomical ISO pattern")
    });
    let failure = |prefix: &str| {
        invalid(format!(
            "{prefix}{}",
            crate::foundation::utilities::python_repr_str(iso)
        ))
    };
    let matched = regex
        .captures(iso)
        .ok_or_else(|| failure("Invalid ancient ISO timestamp: "))?;
    let integer = |name: &str, default: i32| -> Result<i32> {
        matched.name(name).map_or(Ok(default), |v| {
            v.as_str()
                .parse()
                .map_err(|_| invalid("progression year exceeds i32"))
        })
    };
    let (y, m, d) = (
        integer("year", 0)?,
        integer("month", 0)?,
        integer("day", 0)?,
    );
    let (h, minute) = (integer("hour", 0)?, integer("minute", 0)?);
    let seconds = matched.name("second").map_or(Ok(0.0), |v| {
        v.as_str()
            .parse::<f64>()
            .map_err(|_| failure("Invalid ancient ISO time: "))
    })?;
    let zone = matched
        .name("tz")
        .ok_or_else(|| failure("Timezone is required for target_iso_utc_datetime: "))?
        .as_str();
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return Err(failure("Invalid ancient ISO date: "));
    }
    if !(0..=23).contains(&h) || !(0..=59).contains(&minute) || !(0.0..60.0).contains(&seconds) {
        return Err(failure("Invalid ancient ISO time: "));
    }
    let offset = if zone == "Z" {
        0.0
    } else {
        let body = zone[1..].replace(':', "");
        let hours = body[..2]
            .parse::<i32>()
            .map_err(|_| failure("Invalid ancient ISO offset: "))?;
        let minutes = body[2..]
            .parse::<i32>()
            .map_err(|_| failure("Invalid ancient ISO offset: "))?;
        if hours > 23 || minutes > 59 {
            return Err(failure("Invalid ancient ISO offset: "));
        }
        (f64::from(hours) + f64::from(minutes) / 60.0)
            * if zone.starts_with('+') { 1.0 } else { -1.0 }
    };
    let hour = f64::from(h) + f64::from(minute) / 60.0 + seconds / 3600.0;
    let g = y >= 1;
    let day = calendar.julday(y, m as u8, d as u8, hour, g)?;
    let (actual_y, actual_m, actual_d, _) = calendar.revjul(day, g)?;
    if (actual_y, actual_m, actual_d) != (y, m as u8, d as u8) {
        return Err(failure("Invalid ancient ISO date: "));
    }
    Ok(day - offset / 24.0)
}
/// Admit exactly one target through the existing ISO grammar and BCE fallback.
/// Missing/both targets, absent offsets and malformed timestamps are checked errors.
pub fn target_with_calendar(
    calendar: &dyn ProgressionCalendar,
    iso: Option<&str>,
    year: Option<i32>,
) -> Result<f64> {
    match (iso, year) {
        (Some(_), Some(_)) => Err(invalid(
            "Pass exactly one of `target_iso_utc_datetime` or `target_year`.",
        )),
        (None, None) => Err(invalid(
            "Pass one of `target_iso_utc_datetime` or `target_year`.",
        )),
        (None, Some(y)) => calendar
            .julday(y, 1, 1, 0.0, y >= 1)
            .map_err(|error| match error {
                KerykeionError::InvalidValue(_) => invalid(format!("Invalid `target_year`: {y}")),
                other
                    if matches!(
                        other.callback_kind(),
                        Some(
                            crate::foundation::error::CallbackKind::InvalidValue
                                | crate::foundation::error::CallbackKind::InvalidType
                                | crate::foundation::error::CallbackKind::OutOfRange
                        )
                    ) =>
                {
                    invalid(format!("Invalid `target_year`: {y}"))
                }
                other => other,
            }),
        (Some(iso), None) => {
            if let Ok(parsed) = crate::foundation::time::parse_iso_display_moment(
                &iso.replace('Z', "+00:00"),
                crate::foundation::time::IsoDisplayProfile::Python314,
            ) {
                let offset = parsed.offset_microseconds.ok_or_else(|| {
                    invalid("`target_iso_utc_datetime` must include `Z` or an explicit UTC offset.")
                })?;
                let date = parsed
                    .civil
                    .checked_sub_signed(Duration::microseconds(offset))
                    .filter(|v| (1..=9999).contains(&v.year()))
                    .ok_or_else(|| invalid("date value out of range"))?;
                Ok(crate::foundation::angles::julian_day_from_utc(
                    date.year(),
                    date.month() as u8,
                    date.day() as u8,
                    date.hour() as u8,
                    date.minute() as u8,
                    date.second() as u8,
                    date.nanosecond(),
                ))
            } else {
                ancient(calendar, iso).map_err(|error| match error {
                    KerykeionError::InvalidConfiguration(_) | KerykeionError::InvalidValue(_) => {
                        invalid(format!(
                            "Invalid `target_iso_utc_datetime`: {}",
                            crate::foundation::utilities::python_repr_str(iso)
                        ))
                    }
                    other
                        if matches!(
                            other.callback_kind(),
                            Some(
                                crate::foundation::error::CallbackKind::InvalidValue
                                    | crate::foundation::error::CallbackKind::InvalidType
                            )
                        ) =>
                    {
                        invalid(format!(
                            "Invalid `target_iso_utc_datetime`: {}",
                            crate::foundation::utilities::python_repr_str(iso)
                        ))
                    }
                    other => other,
                })
            }
        }
    }
}
pub(super) fn target(iso: Option<&str>, year: Option<i32>) -> Result<f64> {
    target_with_calendar(&NativeCalendar, iso, year)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Half;
    impl ProgressionCalendar for Half {
        fn julday(&self, _: i32, _: u8, _: u8, _: f64, _: bool) -> Result<f64> {
            Ok(2.0)
        }
        fn revjul(&self, _: f64, _: bool) -> Result<(i32, u8, u8, f64)> {
            Ok((2000, 1, 1, 0.5 / 3600.0))
        }
    }
    #[test]
    fn ce_datetime_projection_keeps_its_calendar_callback_stage() {
        struct Sequence(std::cell::Cell<u8>);
        impl ProgressionCalendar for Sequence {
            fn julday(&self, _: i32, _: u8, _: u8, _: f64, _: bool) -> Result<f64> {
                Ok(1.0)
            }
            fn revjul(&self, _: f64, _: bool) -> Result<(i32, u8, u8, f64)> {
                let stage = self.0.get() + 1;
                self.0.set(stage);
                Ok((2000, 1, stage, 0.0))
            }
        }
        let calendar = Sequence(std::cell::Cell::new(0));
        assert_eq!(
            label_with_calendar(&calendar, 1.0, true).unwrap(),
            "2000-01-03T00:00:00.000000Z"
        );
        assert_eq!(calendar.0.get(), 3);
    }
    #[test]
    fn half_seconds_use_existing_even_rounding() {
        assert_eq!(components_with_calendar(&Half, 1.0, true).unwrap().5, 0);
    }
    #[test]
    fn checked_calendar_capacity_and_known_label() {
        for jd in [f64::NAN, f64::INFINITY, f64::MAX, -f64::MAX] {
            assert!(label(jd, true).is_err());
        }
        assert_eq!(
            label(2451545.0, true).unwrap(),
            "2000-01-01T12:00:00.000000Z"
        );
    }
}
