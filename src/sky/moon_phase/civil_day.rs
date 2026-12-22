//! Civil-day boundaries and event offsets for Moon and Sun horizon searches.
//!
//! Each search retains one set of host timezone rules. Midnight follows the
//! local calendar, not a fixed 24-hour interval or the observer's longitude.

use chrono::{DateTime, Datelike, FixedOffset, NaiveDate, Timelike, Utc};

use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::host_timezone::{
    HostTimezone, HostTimezoneError, HostTimezonePaths, WallTimeChoice, choose_wall_fold,
};
use crate::foundation::time::iso_local::HostPreparationError;
use crate::techniques::progressions::ProgressionCalendar;

/// A local date and its opening instant, resolved under one retained timezone.
#[derive(Debug)]
pub(super) struct CivilDay {
    /// The same timezone supplies both boundaries and every event offset.
    zone: HostTimezone,
    /// Civil date selected by the subject's UTC instant.
    date: NaiveDate,
    /// Julian Day in UT at the selected local midnight, inclusive.
    pub(super) opening: f64,
}

/// Resolve the closing boundary only for searches that actually need it.
impl CivilDay {
    /// Load the chosen zone once. Unknown keys and load failures mean no window;
    /// after a successful load, projection and opening errors must propagate.
    pub(super) fn open(
        key: &str,
        instant: DateTime<Utc>,
        paths: &HostTimezonePaths,
        calendar: &dyn ProgressionCalendar,
    ) -> Result<Option<Self>> {
        let Ok(zone) = paths.resolve(key) else {
            return Ok(None);
        };
        let date = local_time(&zone, instant)?.date_naive();
        let opening = midnight_jd(&zone, date, calendar)?;
        Ok(Some(Self {
            zone,
            date,
            opening,
        }))
    }

    /// Exclusive closing Julian Day in UT for the Moon's rise/set window.
    /// The Sun can still use the opening on the last representable civil date.
    pub(super) fn closing(&self, calendar: &dyn ProgressionCalendar) -> Result<f64> {
        let next = self.date.succ_opt().ok_or_else(range_error)?;
        if !(1..=9999).contains(&next.year()) {
            return Err(range_error());
        }
        midnight_jd(&self.zone, next, calendar)
    }

    /// Apply the offset in force at the event, not the offset at midnight.
    pub(super) fn local(&self, instant: DateTime<Utc>) -> Result<DateTime<FixedOffset>> {
        local_time(&self.zone, instant)
    }
}

/// Preserve the selected key and original failure after timezone acquisition.
pub(super) fn zone_error(zone: &HostTimezone, cause: HostTimezoneError) -> KerykeionError {
    HostPreparationError::Data {
        key: zone.key.clone(),
        cause,
    }
    .into_kerykeion_error()
}

/// The public calendar represents years 1 through 9999 in both UTC and local time.
fn range_error() -> KerykeionError {
    KerykeionError::UnrepresentableInstant("date value out of range".into())
}

/// Apply the selected host rules, including historical local mean time.
fn local_time(zone: &HostTimezone, instant: DateTime<Utc>) -> Result<DateTime<FixedOffset>> {
    let local = zone
        .civil_at(instant)
        .map_err(|cause| zone_error(zone, cause))?
        .datetime;
    if !(1..=9999).contains(&local.year()) {
        return Err(range_error());
    }
    Ok(local)
}

/// Resolve midnight with the same gap and fold policy at both ends of the day.
/// A gap chooses the smaller offset, a fold the larger (first) occurrence.
fn midnight_jd(
    zone: &HostTimezone,
    date: NaiveDate,
    calendar: &dyn ProgressionCalendar,
) -> Result<f64> {
    let wall = date.and_time(chrono::NaiveTime::MIN);
    let offsets = zone
        .wall_offsets(wall)
        .map_err(|cause| zone_error(zone, cause))?;
    let ambiguous = offsets.first.seconds != offsets.second.seconds;
    let choice = choose_wall_fold(
        Some(i64::from(offsets.first.seconds) * 1_000_000),
        Some(i64::from(offsets.second.seconds) * 1_000_000),
        false,
        Some(!offsets.nonexistent && ambiguous),
    );
    let seconds = match choice {
        WallTimeChoice::Unchanged | WallTimeChoice::Fold(0) => offsets.first.seconds,
        WallTimeChoice::Fold(1) => offsets.second.seconds,
        _ => {
            return Err(KerykeionError::InternalError(
                "explicit civil-midnight choice did not select a wall reading".into(),
            ));
        }
    };
    let invalid = |message: &str| zone_error(zone, HostTimezoneError::InvalidData(message.into()));
    let offset = FixedOffset::east_opt(seconds)
        .ok_or_else(|| invalid("civil midnight offset is outside the fixed-offset range"))?;
    let utc = wall
        .and_local_timezone(offset)
        .single()
        .ok_or_else(|| invalid("civil midnight converts outside the native UTC calendar"))?
        .with_timezone(&Utc);
    if !(1..=9999).contains(&utc.year()) {
        return Err(range_error());
    }
    julian_day(utc, calendar)
}

/// Convert a UTC instant to a Gregorian Julian Day, retaining the operation
/// order and microsecond precision shared by the search seed and boundaries.
pub(super) fn julian_day(moment: DateTime<Utc>, calendar: &dyn ProgressionCalendar) -> Result<f64> {
    let hours = f64::from(moment.hour())
        + f64::from(moment.minute()) / 60.0
        + f64::from(moment.second()) / 3600.0
        + f64::from(moment.timestamp_subsec_micros()) / 3_600_000_000.0;
    calendar.julday(
        moment.year(),
        moment.month() as u8,
        moment.day() as u8,
        hours,
        true,
    )
}
