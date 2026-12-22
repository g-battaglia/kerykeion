//! Typed birth-time conversion using the existing Julian and chrono services.
//!
//! Civil fields, longitude and an optional captured calendar enter once. The
//! shared calendar/formatting functions own all numerical work; no opaque host
//! values, arithmetic dispatch, timezone lookup or session selection is used.

use chrono::{DateTime, Datelike, FixedOffset, Timelike, Utc};

use super::{ResolvedMoment, format_local_iso, julian_to_civil_julian, pre_1ce_exception};
use crate::foundation::angles::{
    format_ancient_iso, julian_day_from_utc, julian_day_julian_calendar,
};
use crate::foundation::error::{KerykeionError, Result as NativeResult};

/// Julian-calendar operations supplied by a captured ephemeris extension.
///
/// Inputs use astronomical years, civil month/day and decimal hours; Julian
/// days are UT-compatible days. Implementations return their original checked
/// errors. Formatting, validation and longitude mean-time arithmetic stay in
/// the existing birth conversion; this is not an alternate calendar algorithm.
pub trait BceCalendar {
    /// Convert one Julian-calendar civil date to Julian days.
    fn julian_day(&self, year: i32, month: u8, day: u8, hour: f64) -> NativeResult<f64>;
    /// Convert Julian days to Julian-calendar civil fields and decimal hours.
    fn reverse_julian(&self, day: f64) -> NativeResult<(i32, u8, u8, f64)>;
}

/// Convert Julian civil labels with the ordinary native calendar services.
/// Components use astronomical years; longitude is east-positive degrees.
/// Invalid labels retain the shared civil diagnostic without any provider call.
pub(super) fn native_bce(
    components: (i32, u8, u8, u8, u8, u8),
    longitude: f64,
) -> NativeResult<ResolvedMoment> {
    resolve_bce(components, longitude, None)
}

/// Convert BCE civil labels with a captured typed Julian-calendar service.
///
/// This shares native validation, whole-second longitude-LMT rounding and ISO
/// formatting with the ordinary conversion. No clock or timezone lookup runs.
/// Calendar service failures propagate; CE input refuses rather than selecting
/// another calendar or silently bypassing the supplied service.
pub fn bce_with_calendar(
    components: (i32, u8, u8, u8, u8, u8),
    longitude: f64,
    calendar: &dyn BceCalendar,
) -> NativeResult<ResolvedMoment> {
    if components.0 >= 1 {
        return Err(KerykeionError::InvalidDateTime(format!(
            "year {} is not BCE; use resolve_moment",
            components.0
        )));
    }
    resolve_bce(components, longitude, Some(calendar))
}

/// One typed BCE path with unchanged floating-point operation order.
fn resolve_bce(
    components: (i32, u8, u8, u8, u8, u8),
    longitude: f64,
    calendar: Option<&dyn BceCalendar>,
) -> NativeResult<ResolvedMoment> {
    let (year, month, day, hour, minute, seconds) = components;
    crate::subjects::subject::preparation::validate_julian_civil([
        year,
        i32::from(month),
        i32::from(day),
        i32::from(hour),
        i32::from(minute),
        i32::from(seconds),
    ])?;
    let decimal_hour = f64::from(hour) + f64::from(minute) / 60.0 + f64::from(seconds) / 3600.0;
    let local_day = match calendar {
        Some(calendar) => calendar.julian_day(year, month, day, decimal_hour)?,
        None => julian_day_julian_calendar(year, month, day, decimal_hour),
    };
    let offset_hours = ((longitude / 15.0) * 3600.0).round_ties_even() / 3600.0;
    let julian_day = local_day - offset_hours / 24.0;
    let local_iso = format_ancient_iso(year, month, day, decimal_hour, offset_hours);
    let (utc_year, utc_month, utc_day, utc_hour) = match calendar {
        Some(calendar) => calendar.reverse_julian(julian_day)?,
        None => julian_to_civil_julian(julian_day),
    };
    let utc_iso = format_ancient_iso(utc_year, utc_month, utc_day, utc_hour, 0.0);
    Ok(ResolvedMoment {
        local_iso,
        utc_iso,
        julian_day,
    })
}

/// Finish a resolved local Gregorian moment without resolving its zone again.
/// The UTC range check and ISO/Julian formatters are the existing time owners;
/// nanoseconds contribute to the Julian day with unchanged precision.
///
/// UTC before year 1 fails; `check_upper` also rejects after 9999, retaining each
/// caller's existing range contract. No offset is re-localized or rounded.
pub(crate) fn native_ce(
    local: DateTime<FixedOffset>,
    check_upper: bool,
) -> NativeResult<ResolvedMoment> {
    let utc = local.with_timezone(&Utc);
    if utc.year() < 1 || (check_upper && utc.year() > 9999) {
        return Err(pre_1ce_exception());
    }
    let utc_iso = utc.format("%Y-%m-%dT%H:%M:%S%:z").to_string();
    let local_iso = format_local_iso(&local);
    let julian_day = julian_day_from_utc(
        utc.year(),
        utc.month() as u8,
        utc.day() as u8,
        utc.hour() as u8,
        utc.minute() as u8,
        utc.second() as u8,
        utc.nanosecond(),
    );
    Ok(ResolvedMoment {
        local_iso,
        utc_iso,
        julian_day,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Calendar {
        fail_forward: bool,
        calls: RefCell<Vec<&'static str>>,
    }
    impl BceCalendar for Calendar {
        fn julian_day(&self, _: i32, _: u8, _: u8, _: f64) -> NativeResult<f64> {
            self.calls.borrow_mut().push("forward");
            if self.fail_forward {
                Err(KerykeionError::InvalidType(
                    "supplied forward failure".into(),
                ))
            } else {
                // Deliberately synthetic calendar output, not an ephemeris vector.
                Ok(1.0)
            }
        }
        fn reverse_julian(&self, _: f64) -> NativeResult<(i32, u8, u8, f64)> {
            self.calls.borrow_mut().push("reverse");
            Err(KerykeionError::InvalidType(
                "supplied reverse failure".into(),
            ))
        }
    }

    #[test]
    fn typed_bce_admission_precedes_calendar_and_never_retries_failures() {
        let calendar = Calendar {
            fail_forward: true,
            calls: RefCell::new(Vec::new()),
        };
        assert!(matches!(
            bce_with_calendar((0, 2, 30, 12, 0, 0), 0.0, &calendar),
            Err(KerykeionError::InvalidDateTime(_))
        ));
        assert!(matches!(
            bce_with_calendar((1, 1, 1, 12, 0, 0), 0.0, &calendar),
            Err(KerykeionError::InvalidDateTime(message)) if message == "year 1 is not BCE; use resolve_moment"
        ));
        assert!(calendar.calls.borrow().is_empty());
        assert!(matches!(
            bce_with_calendar((0, 2, 29, 12, 0, 0), 0.0, &calendar),
            Err(KerykeionError::InvalidType(message)) if message == "supplied forward failure"
        ));
        assert_eq!(*calendar.calls.borrow(), ["forward"]);
        let calendar = Calendar {
            fail_forward: false,
            calls: RefCell::new(Vec::new()),
        };
        assert!(matches!(
            bce_with_calendar((-44, 3, 15, 12, 34, 17), -12.5, &calendar),
            Err(KerykeionError::InvalidType(message)) if message == "supplied reverse failure"
        ));
        assert_eq!(*calendar.calls.borrow(), ["forward", "reverse"]);
    }
}
