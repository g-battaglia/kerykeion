//! Typed return seed admission, whole-second ordering and crossing refinement.
use super::{
    CROSSING_ARC_LIMIT, CROSSING_RESOLUTION, ESCAPE_DAYS, KerykeionError, Result,
    civil_days_in_month,
};
use chrono::{Datelike, Duration, NaiveDateTime, Timelike};

pub(super) fn invalid(message: impl Into<String>) -> KerykeionError {
    KerykeionError::InvalidConfiguration(message.into())
}
pub(super) fn require_year(year: i32) -> Result<()> {
    if !(1..=9999).contains(&year) {
        return Err(invalid(format!(
            "Invalid year {year}. Year must be between 1 and 9999."
        )));
    }
    Ok(())
}
pub(super) fn date_seed(year: i32, month: i32, day: i32, solar: bool) -> Result<f64> {
    if !(1..=12).contains(&month) {
        return Err(invalid(format!(
            "Invalid month {month}. Month must be between 1 and 12."
        )));
    }
    if solar {
        require_year(year)?;
    }
    let count = civil_days_in_month(year, month as u8);
    if day < 1 || day > i32::from(count) {
        return Err(invalid(format!(
            "Invalid day {day} for {year}-{month:02}. Day must be between 1 and {count}."
        )));
    }
    if !solar {
        require_year(year)?;
    }
    Ok(crate::foundation::angles::julian_day_from_utc(
        year,
        month as u8,
        day as u8,
        0,
        0,
        0,
        0,
    ))
}
pub(super) fn parse_iso(value: &str) -> Result<crate::foundation::time::IsoDisplayMoment> {
    crate::foundation::time::parse_iso_display_fields_with_civil_error(
        value,
        crate::foundation::time::IsoDisplayProfile::Python314,
    )
    .map_err(|(error, _)| {
        let prefix = format!(
            "Invalid ISO timestamp {}: ",
            crate::foundation::utilities::python_repr_str(value)
        );
        let suffix = ". Expected an ISO 8601 datetime such as '2023-06-15T14:30:00Z'.";
        KerykeionError::ApplicationWithCause {
            message: format!("{prefix}{error}{suffix}"),
            cause: Box::new(error),
        }
    })
}
fn seed_second(value: &str) -> Result<NaiveDateTime> {
    let parsed = parse_iso(value)?;
    parsed.civil.checked_sub_signed(Duration::microseconds(parsed.offset_microseconds.unwrap_or(0)))
        .filter(|date| (1..=9999).contains(&date.year()))
        .and_then(|date| date.with_nanosecond(0))
        .ok_or_else(|| invalid(format!("Cannot search from {}: its UTC instant is outside the supported civil range (years 1 to 9999).", crate::foundation::utilities::python_repr_str(value))))
}
fn day(date: NaiveDateTime) -> f64 {
    crate::foundation::angles::julian_day_from_utc(
        date.year(),
        date.month() as u8,
        date.day() as u8,
        date.hour() as u8,
        date.minute() as u8,
        date.second() as u8,
        date.nanosecond(),
    )
}
pub(super) fn search_start(value: &str, backwards: bool) -> Result<f64> {
    let date = seed_second(value)?;
    date.checked_add_signed(Duration::seconds(if backwards {0} else {1}))
        .filter(|date| (1..=9999).contains(&date.year()))
        .map(day)
        .ok_or_else(|| invalid(format!("Cannot search {} from {}: the search would start outside the supported civil range (years 1 to 9999).", if backwards{"backward"}else{"forward"},crate::foundation::utilities::python_repr_str(value))))
}
/// Retain a backend failure's exact public text, without frontend prefixes.
pub(super) fn backend_error(error: &KerykeionError) -> bool {
    matches!(
        error,
        KerykeionError::BackendFailure(_) | KerykeionError::OperationFailed(_)
    ) || error.callback_kind() == Some(crate::foundation::error::CallbackKind::Failed)
}
pub(super) fn crossing(
    offset: &dyn Fn(f64) -> Result<f64>,
    mut lo: f64,
    mut hi: f64,
) -> Result<Option<f64>> {
    let mut operation = || -> Result<Option<f64>> {
        let mut f_lo = offset(lo)?;
        let f_hi = offset(hi)?;
        if f_lo.abs().max(f_hi.abs()) > CROSSING_ARC_LIMIT {
            return Ok(None);
        }
        if f_lo == 0.0 {
            return Ok(Some(lo));
        }
        if f_hi == 0.0 || (f_lo < 0.0) == (f_hi < 0.0) {
            return Ok(None);
        }
        let top = hi;
        for _ in 0..64 {
            if hi - lo < CROSSING_RESOLUTION {
                break;
            }
            let mid = 0.5 * (lo + hi);
            let f_mid = offset(mid)?;
            if f_mid == 0.0 {
                lo = mid;
                hi = mid;
                break;
            }
            if (f_mid < 0.0) == (f_lo < 0.0) {
                lo = mid;
                f_lo = f_mid;
            } else {
                hi = mid;
            }
        }
        let root = 0.5 * (lo + hi);
        Ok((top - root >= CROSSING_RESOLUTION).then_some(root))
    };
    operation().map_err(|error| {
        if backend_error(&error) {
            let detail = match &error {
                KerykeionError::BackendFailure(detail) => detail.clone(),
                _ => error.to_string(),
            };
            KerykeionError::ApplicationWithCause {
                message: format!(
                    "The crossing refinement stepped outside the available ephemeris date range; narrow the search window. ({detail})"
                ),
                cause: Box::new(error),
            }
        } else {
            error
        }
    })
}
pub(super) fn signed_arc(longitude: f64, target: f64) -> f64 {
    ((longitude - target) + 180.0).rem_euclid(360.0) - 180.0
}
/// Apply the reporting-second contract to a caller's typed recast result.
/// The two attempts use the same search algorithm and the actual recast JD.
pub fn settled_with<T>(
    iso: &str,
    backwards: bool,
    search: &dyn Fn(f64) -> Result<T>,
    reported: &dyn Fn(&T) -> Result<f64>,
) -> Result<T> {
    let seed = crate::foundation::numbers::round_half_even(day(seed_second(iso)?) * 86400.0, 0);
    let mut start = search_start(iso, backwards)?;
    for _ in 0..2 {
        let model = search(start)?;
        let jd = reported(&model)?;
        let result = crate::foundation::numbers::round_half_even(jd * 86400.0, 0);
        if if backwards {
            result < seed
        } else {
            result > seed
        } {
            return Ok(model);
        }
        start = jd + if backwards { -ESCAPE_DAYS } else { ESCAPE_DAYS };
    }
    Err(invalid(format!(
        "The return search could not move past its seed {}: the backend keeps answering with the crossing the seed came from.",
        crate::foundation::utilities::python_repr_str(iso)
    )))
}
#[cfg(test)]
use super::ReturnSubject;

#[cfg(test)]
pub(super) fn settled(
    iso: &str,
    backwards: bool,
    search: &dyn Fn(f64) -> Result<ReturnSubject>,
) -> Result<ReturnSubject> {
    settled_with(iso, backwards, search, &|model| model.require_julian_day())
}
