//! Typed predictive calendar admission, rounding and timestamp formatting.

use crate::techniques::progressions::{NativeProgressionCalendar, ProgressionCalendar};
use crate::{KerykeionError, Result};

pub(super) fn date_only(value: &str) -> bool {
    crate::foundation::time::is_iso_date_primitive(value)
}
pub(super) fn bounds(start: f64, end: f64) -> Result<()> {
    super::validate_julian_day(start, "start_jd")?;
    super::validate_julian_day(end, "end_jd")
}

/// Predictive timestamps use truncation after adding half a second, rather
/// than the ties-to-even convention of the separate progression labels.
/// The carry asks the same captured calendar about the shifted original JD.
pub(super) fn components_with_calendar(
    calendar: &dyn ProgressionCalendar,
    jd: f64,
    gregorian: bool,
) -> Result<(i32, u8, u8, i64, i64, i64)> {
    let (mut year, mut month, mut day, hour) = calendar.revjul(jd, gregorian)?;
    let rounded = hour * 3600.0 + 0.5;
    if !rounded.is_finite() || !(-9223372036854775808.0..9223372036854775808.0).contains(&rounded) {
        return Err(KerykeionError::InvalidConfiguration(
            "calendar integer exceeds native i64 capacity".into(),
        ));
    }
    let mut seconds = rounded as i64;
    if seconds >= 86400 {
        (year, month, day, _) = calendar.revjul(jd + 0.5 / 86400.0, gregorian)?;
        seconds = 0;
    }
    Ok((
        year,
        month,
        day,
        seconds.div_euclid(3600),
        seconds.rem_euclid(3600).div_euclid(60),
        seconds.rem_euclid(60),
    ))
}

pub(super) fn components(jd: f64, gregorian: bool) -> Result<(i32, u8, u8, i64, i64, i64)> {
    components_with_calendar(&NativeProgressionCalendar, jd, gregorian)
}
pub(super) fn timestamp(jd: f64) -> Result<String> {
    timestamp_with_calendar(&NativeProgressionCalendar, jd)
}

pub(super) fn timestamp_with_calendar(
    calendar: &dyn ProgressionCalendar,
    jd: f64,
) -> Result<String> {
    let (y, m, d, h, minute, s) = components_with_calendar(calendar, jd, true)?;
    let year = if y < 0 {
        format!("-{:04}", i64::from(y).abs())
    } else {
        format!("{y:04}")
    };
    Ok(format!("{year}-{m:02}-{d:02}T{h:02}:{minute:02}:{s:02}Z"))
}
