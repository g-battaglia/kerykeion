//! Planetary (Chaldean) hours of a moment at a location.
//!
//! Sources at the pinned source: `kerykeion.planetary_hours.factory`
//! (`PlanetaryHoursFactory.from_datetime`,
//! `_civil_day_beside`), `kerykeion.planetary_hours.utils`
//! (`CHALDEAN_ORDER`, `WEEKDAY_RULER`, `HOURS_PER_HALF`, `weekday_ruler`,
//! `build_hours`) and the `PlanetaryHourModel` / `PlanetaryHoursModel`
//! schemas in `kerykeion.schemas.models`. Sunrise/sunset come from
//! [`crate::sky::sun_times::compute_sun_events`] — the apparent (refracted)
//! upper limb, matching the sun-times convention.
//!
//! A *planetary day* runs from one sunrise to the next. Its daytime is
//! split into twelve equal day hours and its night into twelve equal
//! night hours; because daylight and night rarely last the same, day and
//! night hours differ in length (the "unequal" or "temporal" hours of
//! antiquity). The first hour of the day is ruled by the planet of the
//! weekday (Monday→Moon, Tuesday→Mars, …); each later hour advances one
//! step along the descending Chaldean order (Saturn, Jupiter, Mars, Sun,
//! Venus, Mercury, Moon), cycling through all 24. A moment falling before
//! the day's sunrise belongs to the *previous* planetary day (it is still
//! in that day's night hours), which the factory resolves automatically.
//!
//! Generated instants are timezone-aware UTC datetimes. Stored model datetimes
//! retain naive civil fields or their original fixed offsets through the shared
//! plain datetime reader; storage does not infer the factory's timezone.
//! Planetary hours are
//! undefined under polar day/night, which fails the computation. Calendar,
//! coordinate and event refusals retain [`KerykeionError::InvalidConfiguration`];
//! by-key host construction uses the shared safe-timezone
//! [`KerykeionError::ApplicationError`] wrapper. Typed compatibility results
//! preserve diagnostics, not Python frames.

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::backend::{EquatorialService, RiseSetService};
use crate::foundation::angles::{validate_latitude, validate_longitude_strict};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::time::ModelDateTime;
use crate::sky::sun_times::{
    TimezoneReader, compute_daylight_with_reader, localize_factory_moment_with_reader,
};

// ---------------------------------------------------------------------------
// Traditional tables
// ---------------------------------------------------------------------------

/// Descending Chaldean order of orbital speed.
///
/// The ruler of each successive planetary hour steps through this list
/// cyclically.
pub const CHALDEAN_ORDER: [&str; 7] = [
    "Saturn", "Jupiter", "Mars", "Sun", "Venus", "Mercury", "Moon",
];

/// Ruler of the first hour of each weekday, indexed by
/// `date.weekday()` (Monday = 0 … Sunday = 6).
///
/// The classical day-rulership that also gives each day its name (dies
/// Lunae, dies Martis, …).
pub const WEEKDAY_RULER: [&str; 7] = [
    "Moon",    // Monday
    "Mars",    // Tuesday
    "Mercury", // Wednesday
    "Jupiter", // Thursday
    "Venus",   // Friday
    "Saturn",  // Saturday
    "Sun",     // Sunday
];

/// Hours per half planetary day (twelve day hours, twelve night hours).
pub const HOURS_PER_HALF: usize = 12;

/// Refusal text when the Sun does not rise and set on the relevant date.
///
/// Source `_POLAR_MESSAGE`: polar day/night, and degenerate
/// high-latitude transition days whose bounding instants are not strictly
/// increasing, all surface as this one error rather than letting a raw
/// ordering failure escape.
pub const POLAR_MESSAGE: &str = "Planetary hours are undefined when the Sun does not rise and set (polar day/night) at this location and date.";

/// Return the planet that rules the planetary day starting on `day`.
///
/// # Example
///
/// ```rust
/// use chrono::NaiveDate;
/// use kerykeion_core::sky::planetary_hours::weekday_ruler;
///
/// // 2026-05-28 is a Thursday.
/// let thursday = NaiveDate::from_ymd_opt(2026, 5, 28).unwrap();
/// assert_eq!(weekday_ruler(thursday), "Jupiter");
/// ```
pub fn weekday_ruler(day: NaiveDate) -> &'static str {
    WEEKDAY_RULER[day.weekday().num_days_from_monday() as usize]
}

// ---------------------------------------------------------------------------
// Models (source field order)
// ---------------------------------------------------------------------------

/// A single planetary hour within the day's 24-hour Chaldean sequence.
///
/// Source: `PlanetaryHourModel` (`index`, `ruler`, `is_diurnal`, `start`,
/// `end`). Stored integer and boolean scalars reuse the shared field reader;
/// the ruler uses the existing exact classical-planet catalog. Generated hour
/// indices retain their producer checks, while stored indices have checked i64
/// capacity rather than the generated 1–24 domain. Stored datetimes preserve
/// timezone absence and original offsets; generated boundaries remain UTC.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanetaryHour {
    /// 1-based position in the sequence (1–24).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub index: i64,
    /// Classical planet ruling the hour.
    #[serde(deserialize_with = "crate::analysis::dignities::deserialize_classical_planet")]
    pub ruler: String,
    /// `true` for the 12 day hours (sunrise→sunset), `false` for the 12
    /// night hours (sunset→next sunrise).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub is_diurnal: bool,
    /// Hour start, preserving timezone presence and local fields; factories use UTC.
    pub start: ModelDateTime,
    /// Hour end, preserving timezone presence and local fields; factories use UTC.
    pub end: ModelDateTime,
}

/// The planetary (Chaldean) hours for the planetary day containing a moment.
///
/// Source: `PlanetaryHoursModel`. Day and night split at true
/// sunrise/sunset: the twelve day hours divide sunrise→sunset and the
/// twelve night hours divide sunset→next sunrise, so the hours are
/// generally unequal in length. The first hour of the day is ruled by the
/// planet of the weekday; the remaining hours follow the descending
/// Chaldean order, cycling. Stored coordinates and index reuse the shared
/// scalar reader, and both rulers use the existing classical-planet validator.
/// Factory geographic and chronological checks do not constrain stored input.
/// Stored datetimes retain awareness and fixed offsets through the shared plain
/// datetime owner. Use `ModelDateTime::to_utc` explicitly for an aware instant;
/// a naive stored value has no inferred UTC instant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanetaryHours {
    /// Civil date of the planetary day's sunrise, in the requested timezone.
    pub date: String,
    /// IANA timezone identifier.
    pub timezone: String,
    /// Observer latitude in degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub latitude: f64,
    /// Observer longitude in degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub longitude: f64,
    /// Planet ruling the whole planetary day (determined by weekday).
    #[serde(deserialize_with = "crate::analysis::dignities::deserialize_classical_planet")]
    pub day_ruler: String,
    /// 1-based index of the hour containing the requested moment.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub current_index: i64,
    /// Ruler of the hour containing the requested moment.
    #[serde(deserialize_with = "crate::analysis::dignities::deserialize_classical_planet")]
    pub current_ruler: String,
    /// Sunrise opening the day hours; stored local fields and offset are retained.
    /// Generated results use UTC.
    pub sunrise: ModelDateTime,
    /// Sunset dividing day and night hours; stored local fields and offset are retained.
    /// Generated results use UTC.
    pub sunset: ModelDateTime,
    /// Sunrise closing the night hours; stored local fields and offset are retained.
    /// Generated results use UTC.
    pub next_sunrise: ModelDateTime,
    /// All 24 planetary hours in chronological order (missing reads as
    /// empty, like the pin `Field(default_factory=list)` default).
    #[serde(default)]
    pub hours: Vec<PlanetaryHour>,
}

// ---------------------------------------------------------------------------
// Pure hour-table construction (ephemeris-free)
// ---------------------------------------------------------------------------

/// Build the 24 planetary hours of a planetary day.
///
/// The twelve day hours evenly divide `sunrise`→`sunset`; the twelve night
/// hours evenly divide `sunset`→`next_sunrise` (so day and night hours
/// differ in length unless on an equinox at the equator). The first day
/// hour is ruled by `day_ruler`; each later hour advances one step along
/// [`CHALDEAN_ORDER`].
///
/// The 13 boundary instants of each half are precomputed so consecutive
/// hours share the exact same datetime (no microsecond drift from repeated
/// duration division) and the endpoints land precisely on
/// sunrise/sunset/next_sunrise; interior boundaries round half-even to the
/// microsecond, matching the source `timedelta` multiplication.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the source text when the
/// instants are not strictly increasing
/// (`sunrise < sunset < next_sunrise`), or for an unknown `day_ruler` (the
/// factory only ever passes [`weekday_ruler`] output, so this is
/// unreachable there).
///
/// # Example
///
/// ```rust
/// use chrono::{TimeZone, Utc};
/// use kerykeion_core::sky::planetary_hours::build_hours;
///
/// let sunrise = Utc.with_ymd_and_hms(2026, 5, 28, 3, 40, 0).unwrap();
/// let sunset = Utc.with_ymd_and_hms(2026, 5, 28, 18, 40, 0).unwrap();
/// let next = Utc.with_ymd_and_hms(2026, 5, 29, 3, 40, 0).unwrap();
/// let hours = build_hours(sunrise, sunset, next, "Jupiter").unwrap();
/// assert_eq!(hours.len(), 24);
/// assert_eq!(hours[0].ruler, "Jupiter");
/// assert!(hours[0].is_diurnal && !hours[12].is_diurnal);
/// assert_eq!(hours[0].start, sunrise.into());
/// assert_eq!(hours[11].end, sunset.into());
/// assert_eq!(hours[23].end, next.into());
/// ```
pub fn build_hours(
    sunrise: DateTime<Utc>,
    sunset: DateTime<Utc>,
    next_sunrise: DateTime<Utc>,
    day_ruler: &str,
) -> Result<Vec<PlanetaryHour>> {
    if !CHALDEAN_ORDER.contains(&day_ruler) {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "Unknown planetary ruler: '{day_ruler}'."
        )));
    }
    build_hours_with_settings(
        sunrise,
        sunset,
        next_sunrise,
        day_ruler,
        &PlanetaryHoursSettings::default(),
    )
    .map_err(|error| match error {
        KerykeionError::InvalidValue(error) => {
            KerykeionError::InvalidConfiguration(error.message().to_owned())
        }
        error => error,
    })
}

/// Public rulership tables and the number of hours in each half, captured once.
/// Default callers use the same immutable traditional declarations.
#[derive(Clone, Copy)]
pub struct PlanetaryHoursSettings<'a> {
    /// Descending ruler sequence; generated rulers retain this exact order.
    pub chaldean_order: &'a [&'a str],
    /// Weekday rulers from Monday through Sunday.
    pub weekday_rulers: &'a [&'a str],
    /// Positive number of equal intervals per daylight or nighttime half.
    pub hours_per_half: usize,
}
impl Default for PlanetaryHoursSettings<'_> {
    fn default() -> Self {
        Self {
            chaldean_order: &CHALDEAN_ORDER,
            weekday_rulers: &WEEKDAY_RULER,
            hours_per_half: HOURS_PER_HALF,
        }
    }
}

/// One admitted civil clock and its optional aware instant.
/// The zone token associates equal retained timezone objects within one call.
/// It selects ordinary same-zone wall arithmetic, never a global identity cache.
#[derive(Clone, Copy, Debug)]
pub struct HourTableInput {
    /// Original local civil fields, including microseconds.
    pub wall: chrono::NaiveDateTime,
    /// Actual UTC fields for an aware input; None retains a naive clock.
    pub utc: Option<chrono::NaiveDateTime>,
    /// Entry-local timezone association; naive values share their own token.
    pub zone: usize,
}
/// One computed wall boundary, referring only to entry-local output metadata.
#[derive(Clone, Copy, Debug)]
pub struct HourTableBoundary {
    /// Local civil fields after the existing timedelta multiplication.
    pub wall: chrono::NaiveDateTime,
    /// Timezone retained from the half's starting boundary.
    pub zone: usize,
    /// Original endpoint operand, for canonical result aliases; interior is None.
    pub endpoint: Option<usize>,
}
/// Typed unequal-hour result before canonical datetime/model construction.
pub struct HourTableRow {
    /// One-based chronological index.
    pub index: i64,
    /// Ruler read from the captured traditional sequence.
    pub ruler: String,
    /// True for a day interval, false for a night interval.
    pub is_diurnal: bool,
    /// Interval's inclusive local boundary.
    pub start: HourTableBoundary,
    /// Interval's exclusive local boundary.
    pub end: HourTableBoundary,
}
fn table_value_error(message: &str) -> KerykeionError {
    KerykeionError::value_error(message)
}

fn hour_capacity() -> KerykeionError {
    KerykeionError::UnrepresentableInstant("planetary-hour datetime exceeds native capacity".into())
}
fn pair_clocks(
    a: HourTableInput,
    b: HourTableInput,
) -> Result<(chrono::NaiveDateTime, chrono::NaiveDateTime)> {
    if a.utc.is_some() != b.utc.is_some() {
        return Err(KerykeionError::InvalidType(
            "can't compare offset-naive and offset-aware datetimes".into(),
        ));
    }
    if a.zone == b.zone || a.utc.is_none() {
        Ok((a.wall, b.wall))
    } else {
        Ok((
            a.utc.ok_or_else(hour_capacity)?,
            b.utc.ok_or_else(hour_capacity)?,
        ))
    }
}
/// Resolve the weekday ruler from the caller's already captured public table.
/// Missing table entries fail explicitly; no Python weekday calculation runs.
pub fn weekday_ruler_with<'a>(day: NaiveDate, table: &'a [&str]) -> Result<&'a str> {
    table
        .get(day.weekday().num_days_from_monday() as usize)
        .copied()
        .ok_or_else(|| {
            KerykeionError::InvalidConfiguration("weekday ruler table is missing an entry".into())
        })
}
/// Build the one chronological unequal-hour table from typed civil clocks.
/// Same-zone operands use wall arithmetic; different aware zones use UTC spans.
/// Interior boundaries retain their starting zone, while original endpoints are
/// restored after half-even microsecond scaling. Invalid order/settings/capacity
/// refuse explicitly; no ephemeris, timezone lookup or Python protocol is used.
pub fn build_hour_table(
    sunrise: HourTableInput,
    sunset: HourTableInput,
    next_sunrise: HourTableInput,
    day_ruler: &str,
    settings: &PlanetaryHoursSettings<'_>,
) -> Result<Vec<HourTableRow>> {
    let (rise_axis, set_axis) = pair_clocks(sunrise, sunset)?;
    let (night_axis, next_axis) = pair_clocks(sunset, next_sunrise)?;
    if !(rise_axis < set_axis && night_axis < next_axis) {
        return Err(table_value_error(
            "Planetary hours require sunrise < sunset < next_sunrise.",
        ));
    }
    let count = settings.hours_per_half;
    if count == 0 || count > i64::MAX as usize / 2 {
        return Err(KerykeionError::InvalidConfiguration(
            "hours per half must be a positive native interval count".into(),
        ));
    }
    let bounds =
        |start: HourTableInput, span: chrono::Duration| -> Result<Vec<HourTableBoundary>> {
            let micros = span.num_microseconds().ok_or_else(hour_capacity)?;
            let mut output = Vec::new();
            output
                .try_reserve(count.checked_add(1).ok_or_else(hour_capacity)?)
                .map_err(|_| hour_capacity())?;
            for i in 0..=count {
                let micros = crate::foundation::calendar_utilities::scale_microseconds(
                    micros,
                    i as f64 / count as f64,
                )
                .ok_or_else(hour_capacity)?;
                let wall = start
                    .wall
                    .checked_add_signed(chrono::Duration::microseconds(micros))
                    .ok_or_else(hour_capacity)?;
                if !(1..=9999).contains(&wall.year()) {
                    return Err(hour_capacity());
                }
                output.push(HourTableBoundary {
                    wall,
                    zone: start.zone,
                    endpoint: None,
                });
            }
            Ok(output)
        };
    let mut day = bounds(sunrise, set_axis.signed_duration_since(rise_axis))?;
    let mut night = bounds(sunset, next_axis.signed_duration_since(night_axis))?;
    let endpoint = |value: HourTableInput, endpoint| HourTableBoundary {
        wall: value.wall,
        zone: value.zone,
        endpoint: Some(endpoint),
    };
    day[0] = endpoint(sunrise, 0);
    day[count] = endpoint(sunset, 1);
    night[0] = endpoint(sunset, 1);
    night[count] = endpoint(next_sunrise, 2);
    let start = settings
        .chaldean_order
        .iter()
        .position(|ruler| *ruler == day_ruler)
        .ok_or_else(|| table_value_error("tuple.index(x): x not in tuple"))?;
    let mut output = Vec::new();
    output.try_reserve(count * 2).map_err(|_| hour_capacity())?;
    for i in 0..count * 2 {
        let is_diurnal = i < count;
        let (bounds, index) = if is_diurnal {
            (&day, i)
        } else {
            (&night, i - count)
        };
        let ruler = settings.chaldean_order
            [start.checked_add(i).ok_or_else(hour_capacity)? % settings.chaldean_order.len()];
        output.push(HourTableRow {
            index: i as i64 + 1,
            ruler: ruler.to_owned(),
            is_diurnal,
            start: bounds[index],
            end: bounds[index + 1],
        });
    }
    Ok(output)
}
/// Build UTC model hours using the same typed civil-clock table.
/// Settings and checked failures are identical to [`build_hour_table`].
pub fn build_hours_with_settings(
    sunrise: DateTime<Utc>,
    sunset: DateTime<Utc>,
    next_sunrise: DateTime<Utc>,
    day_ruler: &str,
    settings: &PlanetaryHoursSettings<'_>,
) -> Result<Vec<PlanetaryHour>> {
    let clock = |v: DateTime<Utc>| HourTableInput {
        wall: v.naive_utc(),
        utc: Some(v.naive_utc()),
        zone: 0,
    };
    Ok(build_hour_table(
        clock(sunrise),
        clock(sunset),
        clock(next_sunrise),
        day_ruler,
        settings,
    )?
    .into_iter()
    .map(|row| PlanetaryHour {
        index: row.index,
        ruler: row.ruler,
        is_diurnal: row.is_diurnal,
        start: row.start.wall.and_utc().into(),
        end: row.end.wall.and_utc().into(),
    })
    .collect())
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// The civil date `offset_days` away, or a clean refusal at either end of
/// the range.
///
/// A planetary day runs from one sunrise to the next, so the last evening
/// of 9999 needs a sunrise on 10000-01-01 and the first morning of year 1
/// needs a sunset on the day before it; the calendar has neither.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the verbatim source text
/// at either end of the representable range.
fn civil_day_beside(year: i32, month: i32, day: i32, offset_days: i32) -> Result<NaiveDate> {
    let date = NaiveDate::from_ymd_opt(year, month as u32, day as u32);
    let shifted = date.and_then(|d| {
        if offset_days >= 0 {
            d.checked_add_days(chrono::Days::new(offset_days as u64))
        } else {
            d.checked_sub_days(chrono::Days::new(offset_days.unsigned_abs() as u64))
        }
    });
    // chrono represents years far outside the civil 1–9999 window (year 0
    // included); the source `date + timedelta` overflows there instead.
    match shifted {
        Some(d) if (1..=9999).contains(&d.year()) => Ok(d),
        Some(_) | None => {
            let which = if offset_days > 0 { "after" } else { "before" };
            Err(KerykeionError::InvalidConfiguration(format!(
                "Planetary hours for {year:04}-{month:02}-{day:02} need the sunrise of the day {which} it, \
                 and there is no civil date {which} this one: the library represents years 1 to 9999."
            )))
        }
    }
}

/// Local moment and site for the planetary hours calculation.
#[derive(Clone, Copy, Debug)]
pub struct PlanetaryHoursInput<'a> {
    /// Local Gregorian date, observer in degrees and IANA timezone.
    pub site: crate::sky::sun_times::SunTimesInput<'a>,
    /// Hour of the local wall clock.
    pub hour: i32,
    /// Minute of the local wall clock.
    pub minute: i32,
}

/// Factory for the planetary (Chaldean) hours of a moment at a location.
///
/// Source: `PlanetaryHoursFactory`. See the module documentation for the
/// technique rules.
///
/// # Example
///
/// ```rust
/// # use kerykeion_core::backend::{EngineId, EquatorialService, RiseSetEvents, RiseSetService};
/// # use kerykeion_core::configuration::settings::BodyId;
/// # use kerykeion_core::{KerykeionError, Result};
/// # struct Stub;
/// # impl RiseSetService for Stub {
/// #     fn engine(&self) -> EngineId { EngineId::External("example") }
/// #     fn rise_set(&self, jd: f64, _: BodyId, _: f64, _: f64) -> Result<RiseSetEvents> {
/// #         Ok(RiseSetEvents { rise_jd: Some(jd + 0.25), set_jd: Some(jd + 0.75) })
/// #     }
/// #     fn meridian_transit(&self, _: f64, _: BodyId, _: f64, _: f64) -> Result<Option<f64>> {
/// #         Ok(None)
/// #     }
/// # }
/// # impl EquatorialService for Stub {
/// #     fn engine(&self) -> EngineId { EngineId::External("example") }
/// #     fn equatorial(&self, _: &kerykeion_core::backend::EquatorialRequest) -> Result<kerykeion_core::backend::EquatorialPosition> {
/// #         Ok(kerykeion_core::backend::EquatorialPosition { right_ascension: 0.0, declination: 20.0 })
/// #     }
/// # }
/// use kerykeion_core::sky::planetary_hours::{PlanetaryHoursFactory, PlanetaryHoursInput};
/// use kerykeion_core::sky::sun_times::SunTimesInput;
///
/// let site = SunTimesInput {
///     date: [2026, 5, 28],
///     latitude: 41.9028,
///     longitude: 12.4964,
///     timezone: "Europe/Rome",
/// };
/// let input = PlanetaryHoursInput { site, hour: 11, minute: 30 };
/// let hours = PlanetaryHoursFactory::from_datetime(input, &Stub).unwrap();
/// assert_eq!(hours.hours.len(), 24);
/// assert_eq!(hours.day_ruler, "Jupiter");
/// ```
pub struct PlanetaryHoursFactory;

impl PlanetaryHoursFactory {
    /// Compute the planetary hours for the planetary day containing a moment.
    ///
    /// `year`/`month`/`day`/`hour`/`minute` are the civil clock time
    /// (1–9999 CE) in `tz_str`; `latitude`/`longitude` are in degrees
    /// (north/east positive); `tz_str` is the IANA identifier the clock
    /// time is expressed in. Supply these values in `input` along with the
    /// explicit `backend`. Invalid labels retain the civil-time diagnostics.
    ///
    /// Returns the day ruler, the current hour (index + ruler), the
    /// bounding sunrise/sunset/next-sunrise, and the full 24-hour table.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] with the verbatim source
    /// text for an out-of-range latitude/longitude, an invalid clock time,
    /// polar day/night on the relevant date, or a
    /// range-edge planetary day reaching past years 1–9999. Host paths honor
    /// PYTHONTZPATH with no embedded fallback. Timezone construction uses the
    /// shared [`KerykeionError::ApplicationError`] diagnostic for an unusable
    /// timezone and retains its checked cause before this typed projection.
    pub fn from_datetime<B>(input: PlanetaryHoursInput<'_>, backend: &B) -> Result<PlanetaryHours>
    where
        B: RiseSetService + EquatorialService + ?Sized,
    {
        Self::from_datetime_using(
            input,
            backend,
            crate::foundation::host_timezone::HostTimezonePaths::from_environment,
        )
    }

    /// Execute the same factory with an invocation-owned lazy timezone-path service.
    ///
    /// Coordinate checks precede zone resolution, which precedes civil clock and
    /// backend work. The public entry delegates here; no system clock or second
    /// event/table policy is introduced. Instants remain UTC and coordinates
    /// degrees. Existing validation, polar/calendar and backend errors propagate.
    pub fn from_datetime_using<B>(
        input: PlanetaryHoursInput<'_>,
        backend: &B,
        paths: impl FnOnce() -> crate::foundation::host_timezone::HostTimezonePaths,
    ) -> Result<PlanetaryHours>
    where
        B: RiseSetService + EquatorialService + ?Sized,
    {
        Self::from_datetime_with_tables(input, backend, paths, &PlanetaryHoursSettings::default())
    }

    /// Compute the same planetary day with one captured solar/calendar service.
    /// Inputs retain coordinate/date validation order; public tables are already
    /// typed and captured. Polar/calendar/backend errors retain their owners.
    pub fn from_datetime_with_services<B: RiseSetService + EquatorialService + ?Sized>(
        input: PlanetaryHoursInput<'_>,
        backend: &B,
        services: &crate::sky::sun_times::SunTimesServices<'_>,
        settings: &PlanetaryHoursSettings<'_>,
    ) -> Result<PlanetaryHours> {
        Self::from_datetime_with_tables(input, backend, || services.paths.clone(), settings)
    }
    fn from_datetime_with_tables<B: RiseSetService + EquatorialService + ?Sized>(
        input: PlanetaryHoursInput<'_>,
        backend: &B,
        paths: impl FnOnce() -> crate::foundation::host_timezone::HostTimezonePaths,
        settings: &PlanetaryHoursSettings<'_>,
    ) -> Result<PlanetaryHours> {
        let PlanetaryHoursInput { site, hour, minute } = input;
        let crate::sky::sun_times::SunTimesInput {
            date: [year, month, day],
            latitude,
            longitude,
            timezone: tz_str,
        } = site;
        validate_latitude(latitude)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
        validate_longitude_strict(longitude)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
        let tz = TimezoneReader::from_factory_host(tz_str, &paths()).map_err(
            crate::foundation::time::iso_local::HostPreparationError::into_kerykeion_error,
        )?;
        let moment_utc = localize_factory_moment_with_reader(year, month, day, hour, minute, &tz)?;

        let polar = || KerykeionError::InvalidConfiguration(POLAR_MESSAGE.to_owned());

        let daylight = |date, needs_sunset: &dyn Fn(DateTime<Utc>) -> bool| {
            compute_daylight_with_reader(date, latitude, longitude, &tz, backend, needs_sunset)
        };
        let [today_sunrise, today_sunset] =
            daylight([year, month, day], &|sunrise| moment_utc >= sunrise)?;
        let Some(today_sunrise) = today_sunrise else {
            return Err(polar());
        };

        let (sunrise, sunset, next_sunrise) = if moment_utc >= today_sunrise {
            // The moment is within today's planetary day (sunrise → next
            // sunrise).
            let Some(today_sunset) = today_sunset else {
                return Err(polar());
            };
            let tomorrow = civil_day_beside(year, month, day, 1)?;
            let [next_sunrise, _] = daylight(
                [
                    tomorrow.year(),
                    tomorrow.month() as i32,
                    tomorrow.day() as i32,
                ],
                &|_| false,
            )?;
            let Some(next_sunrise) = next_sunrise else {
                return Err(polar());
            };
            (today_sunrise, today_sunset, next_sunrise)
        } else {
            // Before today's sunrise → still in the previous planetary
            // day's night.
            let yesterday = civil_day_beside(year, month, day, -1)?;
            let previous = daylight(
                [
                    yesterday.year(),
                    yesterday.month() as i32,
                    yesterday.day() as i32,
                ],
                &|_| true,
            )?;
            match previous {
                [Some(prev_sunrise), Some(prev_sunset)] => {
                    (prev_sunrise, prev_sunset, today_sunrise)
                }
                _ => return Err(polar()),
            }
        };

        // The planetary day is named by the civil (local) date of its sunrise.
        let day_date = tz.local(sunrise)?.date_naive();
        let day_ruler = weekday_ruler_with(day_date, settings.weekday_rulers)?;
        // On degenerate high-latitude transition days the bounding instants
        // may not be strictly increasing; surface that as the polar refusal
        // rather than letting the ordering error escape.
        let hours = build_hours_with_settings(sunrise, sunset, next_sunrise, day_ruler, settings)
            .map_err(|cause| KerykeionError::ApplicationWithCause {
            message: POLAR_MESSAGE.into(),
            cause: Box::new(cause),
        })?;

        let moment_utc = ModelDateTime::from(moment_utc);
        let current = hours
            .iter()
            .find(|h| h.start <= moment_utc && moment_utc < h.end)
            .unwrap_or(&hours[hours.len() - 1]);

        Ok(PlanetaryHours {
            date: day_date.format("%Y-%m-%d").to_string(),
            timezone: tz_str.to_owned(),
            latitude,
            longitude,
            day_ruler: day_ruler.to_owned(),
            current_index: current.index,
            current_ruler: current.ruler.clone(),
            sunrise: sunrise.into(),
            sunset: sunset.into(),
            next_sunrise: next_sunrise.into(),
            hours,
        })
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{EngineId, EquatorialPosition, EquatorialRequest, RiseSetEvents};
    use crate::configuration::settings::BodyId;

    #[test]
    fn typed_hour_table_retains_wall_and_interzone_span_conventions() {
        let wall = |year, month, day, hour| {
            NaiveDate::from_ymd_opt(year, month, day)
                .unwrap()
                .and_hms_opt(hour, 0, 0)
                .unwrap()
        };
        let input = |wall: chrono::NaiveDateTime, offset: i64, zone| HourTableInput {
            wall,
            utc: Some(wall - chrono::Duration::seconds(offset)),
            zone,
        };
        let same = build_hour_table(
            input(wall(2026, 3, 28, 18), 3600, 1),
            input(wall(2026, 3, 29, 7), 7200, 1),
            input(wall(2026, 3, 29, 18), 7200, 1),
            "Saturn",
            &PlanetaryHoursSettings::default(),
        )
        .unwrap();
        assert_eq!(
            same[0].end.wall,
            wall(2026, 3, 28, 18) + chrono::Duration::minutes(65)
        );
        assert_eq!(same[0].end.zone, 1);
        assert_eq!(same[11].end.endpoint, Some(1));
        assert_eq!(same[12].start.endpoint, Some(1));
        let mixed = build_hour_table(
            input(wall(2000, 1, 1, 6), 7200, 1),
            input(wall(2000, 1, 1, 18), -10800, 2),
            input(wall(2000, 1, 2, 6), 0, 3),
            "Saturn",
            &PlanetaryHoursSettings::default(),
        )
        .unwrap();
        assert_eq!(
            mixed[0].end.wall,
            wall(2000, 1, 1, 6) + chrono::Duration::minutes(85)
        );
        assert_eq!(
            mixed[12].end.wall,
            wall(2000, 1, 1, 18) + chrono::Duration::minutes(45)
        );
        assert_eq!(mixed.last().unwrap().end.zone, 3);
        assert_eq!(mixed.last().unwrap().end.endpoint, Some(2));
    }

    /// Date-relative stub: sunrise/sunset sit at fixed fractions of the
    /// requested civil day, so today/tomorrow/yesterday lookups compose.
    struct Relative {
        declination: f64,
        polar: bool,
    }

    impl RiseSetService for Relative {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn rise_set(
            &self,
            julian_day: f64,
            _body: BodyId,
            _latitude: f64,
            _longitude: f64,
        ) -> Result<RiseSetEvents> {
            if self.polar {
                return Ok(RiseSetEvents {
                    rise_jd: None,
                    set_jd: None,
                });
            }
            Ok(RiseSetEvents {
                rise_jd: Some(julian_day + 0.25),
                set_jd: Some(julian_day + 0.75),
            })
        }

        fn meridian_transit(
            &self,
            julian_day: f64,
            _body: BodyId,
            _latitude: f64,
            _longitude: f64,
        ) -> Result<Option<f64>> {
            Ok(Some(julian_day + 0.5))
        }
    }

    impl EquatorialService for Relative {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn equatorial(&self, _request: &EquatorialRequest) -> Result<EquatorialPosition> {
            Ok(EquatorialPosition {
                right_ascension: 0.0,
                declination: self.declination,
            })
        }
    }

    fn backend() -> Relative {
        Relative {
            declination: 20.0,
            polar: false,
        }
    }

    #[test]
    fn weekday_rulers_cover_the_week() {
        // 2026-05-25 is a Monday.
        let monday = NaiveDate::from_ymd_opt(2026, 5, 25).unwrap();
        let expected = [
            "Moon", "Mars", "Mercury", "Jupiter", "Venus", "Saturn", "Sun",
        ];
        for (offset, ruler) in expected.iter().enumerate() {
            let day = monday + chrono::Duration::days(offset as i64);
            assert_eq!(weekday_ruler(day), *ruler, "{day}");
        }
    }

    #[test]
    fn build_hours_equal_halves_share_boundaries() {
        let sunrise = DateTime::parse_from_rfc3339("2026-03-20T06:00:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        let sunset = DateTime::parse_from_rfc3339("2026-03-20T18:00:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        let next = DateTime::parse_from_rfc3339("2026-03-21T06:00:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        let hours = build_hours(sunrise, sunset, next, "Sun").unwrap();
        assert_eq!(hours.len(), 24);
        // Every hour is exactly 60 minutes on the equinox ...
        for h in &hours {
            assert_eq!(
                (h.end.to_utc().unwrap() - h.start.to_utc().unwrap()).num_minutes(),
                60,
                "hour {}",
                h.index
            );
        }
        // ... consecutive hours share the exact boundary instant, and the
        // endpoints land precisely on the inputs.
        assert_eq!(hours[0].start, sunrise.into());
        assert_eq!(hours[11].end, sunset.into());
        assert_eq!(hours[12].start, sunset.into());
        assert_eq!(hours[23].end, next.into());
        for pair in hours.windows(2) {
            assert_eq!(pair[0].end, pair[1].start);
        }
        // Indices run 1–24; day hours diurnal, night hours not.
        for (i, h) in hours.iter().enumerate() {
            assert_eq!(h.index, i64::from(i as i32 + 1));
            assert_eq!(h.is_diurnal, i < 12);
        }
    }

    #[test]
    fn build_hours_rulers_cycle_chaldean_order() {
        let sunrise = DateTime::parse_from_rfc3339("2026-05-28T03:40:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        let sunset = DateTime::parse_from_rfc3339("2026-05-28T18:40:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        let next = DateTime::parse_from_rfc3339("2026-05-29T03:40:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        // Thursday → Jupiter; the Chaldean order from Jupiter steps
        // Jupiter, Mars, Sun, Venus, Mercury, Moon, Saturn, Jupiter, ...
        let hours = build_hours(sunrise, sunset, next, "Jupiter").unwrap();
        let rulers: Vec<&str> = hours.iter().map(|h| h.ruler.as_str()).collect();
        assert_eq!(
            rulers,
            [
                "Jupiter", "Mars", "Sun", "Venus", "Mercury", "Moon", "Saturn", "Jupiter", "Mars",
                "Sun", "Venus", "Mercury", "Moon", "Saturn", "Jupiter", "Mars", "Sun", "Venus",
                "Mercury", "Moon", "Saturn", "Jupiter", "Mars", "Sun",
            ]
        );
        // Unequal halves: 15 h days vs 9 h nights here.
        assert_eq!(
            (hours[0].end.to_utc().unwrap() - hours[0].start.to_utc().unwrap()).num_minutes(),
            75
        );
        assert_eq!(
            (hours[12].end.to_utc().unwrap() - hours[12].start.to_utc().unwrap()).num_minutes(),
            45
        );
    }

    #[test]
    fn build_hours_rejects_non_increasing_bounds() {
        let base = DateTime::parse_from_rfc3339("2026-05-28T03:40:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        let err = build_hours(base, base, base, "Sun").unwrap_err();
        assert_eq!(
            err.to_string(),
            "Planetary hours require sunrise < sunset < next_sunrise."
        );
        let err = build_hours(base, base, base + chrono::Duration::hours(1), "Sun").unwrap_err();
        assert_eq!(
            err.to_string(),
            "Planetary hours require sunrise < sunset < next_sunrise."
        );
    }

    #[test]
    fn civil_day_beside_refuses_range_edges_verbatim() {
        let err = civil_day_beside(1, 1, 1, -1).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Planetary hours for 0001-01-01 need the sunrise of the day before it, and there is no civil date before this one: the library represents years 1 to 9999."
        );
        let err = civil_day_beside(9999, 12, 31, 1).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Planetary hours for 9999-12-31 need the sunrise of the day after it, and there is no civil date after this one: the library represents years 1 to 9999."
        );
        assert_eq!(
            civil_day_beside(2026, 5, 28, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 5, 29).unwrap()
        );
    }

    #[test]
    fn morning_moment_belongs_to_today_planetary_day() {
        let backend = backend();
        let result = PlanetaryHoursFactory::from_datetime(
            PlanetaryHoursInput {
                site: crate::sky::sun_times::SunTimesInput {
                    date: [2026, 5, 28],
                    latitude: 41.9028,
                    longitude: 12.4964,
                    timezone: "Europe/Rome",
                },
                hour: 11,
                minute: 30,
            },
            &backend,
        )
        .unwrap();
        assert_eq!(result.date, "2026-05-28");
        assert_eq!(result.day_ruler, "Jupiter");
        assert_eq!(result.hours.len(), 24);
        assert_eq!(result.timezone, "Europe/Rome");
        // 11:30 Rome (09:30 UTC) sits inside the day hours: sunrise is
        // jd_midnight + 0.25 (05:00 UTC) and sunset + 0.75 (17:00 UTC).
        let current = &result.hours[result.current_index as usize - 1];
        assert_eq!(current.ruler, result.current_ruler);
        assert!(current.is_diurnal);
        assert!(current.start <= result.sunset && result.sunrise <= current.start);
        // Chronological order with shared boundaries.
        for pair in result.hours.windows(2) {
            assert!(pair[0].start < pair[1].start);
            assert_eq!(pair[0].end, pair[1].start);
        }
        assert_eq!(result.hours[0].start, result.sunrise);
        assert_eq!(result.hours[23].end, result.next_sunrise);
    }

    #[test]
    fn pre_sunrise_moment_belongs_to_previous_planetary_day() {
        let backend = backend();
        // 02:00 Rome (00:00 UTC) precedes today's sunrise (05:00 UTC), so
        // the moment sits in yesterday's night hours.
        let result = PlanetaryHoursFactory::from_datetime(
            PlanetaryHoursInput {
                site: crate::sky::sun_times::SunTimesInput {
                    date: [2026, 5, 28],
                    latitude: 41.9028,
                    longitude: 12.4964,
                    timezone: "Europe/Rome",
                },
                hour: 2,
                minute: 0,
            },
            &backend,
        )
        .unwrap();
        assert_eq!(result.date, "2026-05-27");
        assert_eq!(result.day_ruler, "Mercury");
        let current = &result.hours[result.current_index as usize - 1];
        assert!(!current.is_diurnal);
        assert!(current.index >= 13);
    }

    #[test]
    fn polar_day_refuses_with_verbatim_message() {
        let backend = Relative {
            declination: 23.4,
            polar: true,
        };
        let err = PlanetaryHoursFactory::from_datetime(
            PlanetaryHoursInput {
                site: crate::sky::sun_times::SunTimesInput {
                    date: [2026, 6, 21],
                    latitude: 69.6,
                    longitude: 18.9,
                    timezone: "Europe/Oslo",
                },
                hour: 12,
                minute: 0,
            },
            &backend,
        )
        .unwrap_err();
        assert_eq!(err.to_string(), POLAR_MESSAGE);
    }

    #[test]
    fn last_day_evening_reaches_past_the_calendar() {
        // 23:30 Rome on 9999-12-31 is past today's sunrise, so the factory
        // needs the sunrise of the following day — which does not exist.
        let backend = backend();
        let err = PlanetaryHoursFactory::from_datetime(
            PlanetaryHoursInput {
                site: crate::sky::sun_times::SunTimesInput {
                    date: [9999, 12, 31],
                    latitude: 41.9028,
                    longitude: 12.4964,
                    timezone: "Europe/Rome",
                },
                hour: 23,
                minute: 30,
            },
            &backend,
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "Planetary hours for 9999-12-31 need the sunrise of the day after it, and there is no civil date after this one: the library represents years 1 to 9999."
        );
    }

    #[test]
    fn factory_validates_coordinates_verbatim() {
        let backend = backend();
        let err = PlanetaryHoursFactory::from_datetime(
            PlanetaryHoursInput {
                site: crate::sky::sun_times::SunTimesInput {
                    date: [2026, 5, 28],
                    latitude: 91.0,
                    longitude: 12.5,
                    timezone: "Europe/Rome",
                },
                hour: 12,
                minute: 0,
            },
            &backend,
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "Latitude 91 is out of range; it must be between -90 and 90 degrees."
        );
        // Integral floats keep the source `str(float)` trailing decimal.
        let err = PlanetaryHoursFactory::from_datetime(
            PlanetaryHoursInput {
                site: crate::sky::sun_times::SunTimesInput {
                    date: [2026, 5, 28],
                    latitude: 41.9,
                    longitude: 200.0,
                    timezone: "Europe/Rome",
                },
                hour: 12,
                minute: 0,
            },
            &backend,
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "Longitude 200 is out of range; it must be between -180 and 180 degrees."
        );
    }

    #[test]
    fn hours_serialize_with_chronological_table() {
        let backend = backend();
        let result = PlanetaryHoursFactory::from_datetime(
            PlanetaryHoursInput {
                site: crate::sky::sun_times::SunTimesInput {
                    date: [2026, 5, 28],
                    latitude: 41.9028,
                    longitude: 12.4964,
                    timezone: "Europe/Rome",
                },
                hour: 11,
                minute: 30,
            },
            &backend,
        )
        .unwrap();
        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(json["hours"].as_array().unwrap().len(), 24);
        assert_eq!(json["day_ruler"], "Jupiter");
        let back: PlanetaryHours = serde_json::from_value(json).unwrap();
        assert_eq!(back, result);
    }

    /// Isolated selected/fallback TZif files, never process environment or backend data.
    struct HostFiles(std::path::PathBuf);
    impl HostFiles {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "kerykeion-hours-host-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            for name in ["first", "second"] {
                std::fs::create_dir_all(path.join(name).join("Scope")).unwrap();
                std::fs::copy(
                    "/usr/share/zoneinfo/Etc/GMT-2",
                    path.join(name).join("Scope/Zone"),
                )
                .unwrap();
            }
            Self(path)
        }
        fn paths(&self) -> crate::foundation::host_timezone::HostTimezonePaths {
            crate::foundation::host_timezone::HostTimezonePaths {
                directories: vec![self.0.join("first"), self.0.join("second")],
                package_fallback: None,
                ignored_relative: vec![],
            }
        }
    }
    impl Drop for HostFiles {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn planetary_hours_host_reader_is_selected_once_and_retained_between_civil_days() {
        use std::cell::Cell;
        struct Removing {
            path: std::path::PathBuf,
            backup: std::path::PathBuf,
            calls: Cell<usize>,
            inner: Relative,
        }
        impl RiseSetService for Removing {
            fn engine(&self) -> EngineId {
                EngineId::Swiss
            }
            fn rise_set(&self, jd: f64, body: BodyId, lat: f64, lng: f64) -> Result<RiseSetEvents> {
                if self.calls.replace(self.calls.get() + 1) == 0 {
                    std::fs::remove_file(&self.path).unwrap();
                    std::fs::remove_file(&self.backup).unwrap();
                }
                self.inner.rise_set(jd, body, lat, lng)
            }
            fn meridian_transit(
                &self,
                jd: f64,
                body: BodyId,
                lat: f64,
                lng: f64,
            ) -> Result<Option<f64>> {
                self.inner.meridian_transit(jd, body, lat, lng)
            }
        }
        impl EquatorialService for Removing {
            fn engine(&self) -> EngineId {
                EngineId::Swiss
            }
            fn equatorial(&self, request: &EquatorialRequest) -> Result<EquatorialPosition> {
                self.inner.equatorial(request)
            }
        }
        let files = HostFiles::new();
        let backend = Removing {
            path: files.0.join("first/Scope/Zone"),
            backup: files.0.join("second/Scope/Zone"),
            calls: Cell::new(0),
            inner: backend(),
        };
        let reads = Cell::new(0);
        let result = PlanetaryHoursFactory::from_datetime_using(
            PlanetaryHoursInput {
                site: crate::sky::sun_times::SunTimesInput {
                    date: [2026, 5, 28],
                    latitude: 41.9,
                    longitude: 12.5,
                    timezone: "Scope/Zone",
                },
                hour: 11,
                minute: 30,
            },
            &backend,
            || {
                reads.set(reads.get() + 1);
                files.paths()
            },
        )
        .unwrap();
        assert_eq!(reads.get(), 1);
        assert!(backend.calls.get() >= 2);
        assert!(!backend.path.exists());
        assert!(!backend.backup.exists());
        assert_eq!(result.timezone, "Scope/Zone");
        assert_eq!(result.date, "2026-05-28");
        assert_eq!(result.day_ruler, "Jupiter");
        assert_eq!(result.hours.len(), 24);
        assert!(
            result
                .hours
                .iter()
                .any(|h| h.start <= result.sunset && result.sunrise <= h.end)
        );
        assert_eq!(result.hours[0].start, result.sunrise);
        assert_eq!(result.hours[23].end, result.next_sunrise);
    }

    #[test]
    fn planetary_hours_host_reader_keeps_validation_and_selected_file_refusals() {
        use std::cell::Cell;
        struct Unreached;
        impl RiseSetService for Unreached {
            fn engine(&self) -> EngineId {
                EngineId::Swiss
            }
            fn rise_set(&self, _: f64, _: BodyId, _: f64, _: f64) -> Result<RiseSetEvents> {
                panic!("validation must precede rise/set service")
            }
            fn meridian_transit(&self, _: f64, _: BodyId, _: f64, _: f64) -> Result<Option<f64>> {
                panic!("validation must precede transit service")
            }
        }
        impl EquatorialService for Unreached {
            fn engine(&self) -> EngineId {
                EngineId::Swiss
            }
            fn equatorial(&self, _: &EquatorialRequest) -> Result<EquatorialPosition> {
                panic!("validation must precede equatorial service")
            }
        }
        let backend = Unreached;
        let error = PlanetaryHoursFactory::from_datetime_using(
            PlanetaryHoursInput {
                site: crate::sky::sun_times::SunTimesInput {
                    date: [2026, 13, 28],
                    latitude: 91.0,
                    longitude: 12.5,
                    timezone: "Europe/Rome",
                },
                hour: 11,
                minute: 30,
            },
            &backend,
            || panic!("latitude must be checked before paths"),
        )
        .unwrap_err();
        assert!(error.to_string().starts_with("Latitude 91"));
        let reads = Cell::new(0);
        let error = PlanetaryHoursFactory::from_datetime_using(
            PlanetaryHoursInput {
                site: crate::sky::sun_times::SunTimesInput {
                    date: [2026, 13, 28],
                    latitude: 41.9,
                    longitude: 12.5,
                    timezone: "Europe/Rome",
                },
                hour: 11,
                minute: 30,
            },
            &backend,
            || {
                reads.set(reads.get() + 1);
                crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
                    std::ffi::OsStr::new(""),
                ))
            },
        )
        .unwrap_err();
        assert!(
            matches!(error, KerykeionError::ApplicationError(ref m) if m == "Unknown timezone: 'Europe/Rome'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York').")
        );
        assert_eq!(reads.get(), 1);
        let files = HostFiles::new();
        std::fs::write(files.0.join("first/Scope/Zone"), b"invalid selected TZif").unwrap();
        let error = PlanetaryHoursFactory::from_datetime_using(
            PlanetaryHoursInput {
                site: crate::sky::sun_times::SunTimesInput {
                    date: [2026, 13, 28],
                    latitude: 41.9,
                    longitude: 12.5,
                    timezone: "Scope/Zone",
                },
                hour: 11,
                minute: 30,
            },
            &backend,
            || files.paths(),
        )
        .unwrap_err();
        assert!(
            matches!(error, KerykeionError::ApplicationError(ref m) if m == "Unknown timezone: 'Scope/Zone'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York').")
        );
        std::fs::copy(
            "/usr/share/zoneinfo/Etc/GMT-2",
            files.0.join("first/Scope/Zone"),
        )
        .unwrap();
        let error = PlanetaryHoursFactory::from_datetime_using(
            PlanetaryHoursInput {
                site: crate::sky::sun_times::SunTimesInput {
                    date: [2026, 13, 28],
                    latitude: 41.9,
                    longitude: 12.5,
                    timezone: "Scope/Zone",
                },
                hour: 11,
                minute: 30,
            },
            &backend,
            || files.paths(),
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .starts_with("Invalid or unsupported date/time")
        );
    }
}

#[cfg(test)]
mod stored_model_admission {
    use super::{PlanetaryHour, PlanetaryHours};
    use serde_json::{Value, json};

    /// Owned timestamps and labels for schema checks, without a Sun-event query.
    fn hour_document() -> Value {
        json!({"index":1,"ruler":"Sun","is_diurnal":true,
            "start":"2000-01-01T06:00:00Z","end":"2000-01-01T07:00:00Z"})
    }

    /// A stored day has no geographic, timezone-key or hour-count validator.
    fn day_document() -> Value {
        json!({"date":"owned date","timezone":"owned zone","latitude":91.5,
            "longitude":181.5,"day_ruler":"Moon","current_index":1,
            "current_ruler":"Sun","sunrise":"2000-01-01T06:00:00Z",
            "sunset":"2000-01-01T18:00:00Z","next_sunrise":"2000-01-02T06:00:00Z"})
    }

    #[test]
    fn stored_planetary_hour_admits_scalars_and_exact_ruler_literals() {
        for (index, diurnal, expected_index, expected_diurnal) in [
            (json!(" 2_5 "), json!("TrUe"), 25_i64, true),
            (json!(false), json!("off"), 0, false),
            (json!("-1"), json!(1), -1, true),
        ] {
            let mut raw = hour_document();
            raw["index"] = index;
            raw["is_diurnal"] = diurnal;
            let hour: PlanetaryHour = serde_json::from_value(raw).unwrap();
            let canonical = serde_json::to_value(&hour).unwrap();
            assert_eq!(canonical["index"], json!(expected_index));
            assert_eq!(hour.is_diurnal, expected_diurnal);
            assert_eq!(
                serde_json::from_value::<PlanetaryHour>(canonical).unwrap(),
                hour
            );
        }
        for ruler in crate::analysis::dignities::DIGNITY_PLANETS {
            let mut raw = hour_document();
            raw["ruler"] = json!(ruler);
            assert_eq!(
                serde_json::from_value::<PlanetaryHour>(raw).unwrap().ruler,
                ruler
            );
            for field in ["day_ruler", "current_ruler"] {
                let mut raw = day_document();
                raw[field] = json!(ruler);
                let canonical =
                    serde_json::to_value(serde_json::from_value::<PlanetaryHours>(raw).unwrap())
                        .unwrap();
                assert_eq!(canonical[field], json!(ruler));
            }
        }
        for invalid in [
            json!("Pluto"),
            json!("sun"),
            json!(" Sun"),
            json!(""),
            json!(false),
        ] {
            let mut raw = hour_document();
            raw["ruler"] = invalid.clone();
            assert!(serde_json::from_value::<PlanetaryHour>(raw).is_err());
            for field in ["day_ruler", "current_ruler"] {
                let mut raw = day_document();
                raw[field] = invalid.clone();
                assert!(serde_json::from_value::<PlanetaryHours>(raw).is_err());
            }
        }
    }

    #[test]
    fn stored_planetary_hours_retains_nested_values_order_and_default_list() {
        let mut first = hour_document();
        first["index"] = json!("2147483648");
        first["is_diurnal"] = json!("off");
        let mut second = hour_document();
        second["ruler"] = json!("Saturn");
        second["index"] = json!(-1);
        let mut raw = day_document();
        raw["latitude"] = json!(" 9_1.5 ");
        raw["longitude"] = json!(true);
        raw["current_index"] = json!("-2147483649");
        raw["hours"] = json!([first.clone(), second, first]);
        let day: PlanetaryHours = serde_json::from_value(raw).unwrap();
        assert_eq!((day.latitude, day.longitude), (91.5, 1.0));
        assert_eq!((&*day.date, &*day.timezone), ("owned date", "owned zone"));
        assert_eq!(day.hours.len(), 3);
        assert_eq!(day.hours[0], day.hours[2]);
        assert_eq!(day.hours[1].ruler, "Saturn");
        assert!(!day.hours[0].is_diurnal);
        let canonical = serde_json::to_value(&day).unwrap();
        assert_eq!(canonical["current_index"], json!(-2147483649_i64));
        assert_eq!(canonical["hours"][0]["index"], json!(2147483648_i64));
        assert_eq!(
            serde_json::from_value::<PlanetaryHours>(canonical).unwrap(),
            day
        );
        let default: PlanetaryHours = serde_json::from_value(day_document()).unwrap();
        assert!(default.hours.is_empty());
        let mut empty = day_document();
        empty["hours"] = json!([]);
        assert_eq!(
            serde_json::from_value::<PlanetaryHours>(empty).unwrap(),
            default
        );
    }

    #[test]
    fn stored_planetary_hours_keeps_required_null_and_checked_capacity() {
        let hour = hour_document();
        let day = day_document();
        for (base, fields, leaf) in [
            (
                &hour,
                &["index", "ruler", "is_diurnal", "start", "end"][..],
                true,
            ),
            (
                &day,
                &[
                    "date",
                    "timezone",
                    "latitude",
                    "longitude",
                    "day_ruler",
                    "current_index",
                    "current_ruler",
                    "sunrise",
                    "sunset",
                    "next_sunrise",
                ][..],
                false,
            ),
        ] {
            for field in fields {
                let decode_error = |raw| {
                    if leaf {
                        serde_json::from_value::<PlanetaryHour>(raw).unwrap_err()
                    } else {
                        serde_json::from_value::<PlanetaryHours>(raw).unwrap_err()
                    }
                };
                let mut missing = (*base).clone();
                missing.as_object_mut().unwrap().remove(*field);
                assert!(decode_error(missing).to_string().contains(*field));
                let mut null = (*base).clone();
                null[*field] = Value::Null;
                let _ = decode_error(null);
            }
        }
        for (base, field, leaf) in [(&hour, "index", true), (&day, "current_index", false)] {
            for index in [i64::MIN, i64::MAX] {
                let mut raw = (*base).clone();
                raw[field] = json!(index.to_string());
                let canonical = if leaf {
                    serde_json::to_value(serde_json::from_value::<PlanetaryHour>(raw).unwrap())
                        .unwrap()
                } else {
                    serde_json::to_value(serde_json::from_value::<PlanetaryHours>(raw).unwrap())
                        .unwrap()
                };
                assert_eq!(canonical[field], json!(index));
            }
            for invalid in [
                json!("1.25"),
                json!(1.25),
                json!([]),
                json!("9223372036854775808"),
            ] {
                let mut raw = (*base).clone();
                raw[field] = invalid;
                assert!(if leaf {
                    serde_json::from_value::<PlanetaryHour>(raw).is_err()
                } else {
                    serde_json::from_value::<PlanetaryHours>(raw).is_err()
                });
            }
        }
        for invalid in [json!(" true "), json!(2), json!([])] {
            let mut raw = hour.clone();
            raw["is_diurnal"] = invalid;
            assert!(serde_json::from_value::<PlanetaryHour>(raw).is_err());
        }
        for field in ["latitude", "longitude"] {
            for invalid in [json!("bad"), json!("inf"), json!({})] {
                let mut raw = day.clone();
                raw[field] = invalid;
                assert!(serde_json::from_value::<PlanetaryHours>(raw).is_err());
            }
        }
        for field in ["date", "timezone"] {
            let mut raw = day.clone();
            raw[field] = json!(false);
            assert!(serde_json::from_value::<PlanetaryHours>(raw).is_err());
        }
        for invalid in [Value::Null, json!({}), json!([null])] {
            let mut raw = day.clone();
            raw["hours"] = invalid;
            assert!(serde_json::from_value::<PlanetaryHours>(raw).is_err());
        }
    }
}

#[cfg(test)]
mod stored_datetime_admission {
    use super::{PlanetaryHour, PlanetaryHours};
    use serde_json::{Value, json};

    /// Stored schema values, independent of geographical or Sun-event services.
    fn hour_document() -> Value {
        json!({"index":1,"ruler":"Sun","is_diurnal":true,
            "start":"2000-01-01T06:00:00Z","end":"2000-01-01T07:00:00Z"})
    }

    /// Required day fields with no factory or chronological validation implied.
    fn day_document() -> Value {
        json!({"date":"stored date","timezone":"stored zone","latitude":0.0,
            "longitude":0.0,"day_ruler":"Moon","current_index":1,
            "current_ruler":"Sun","sunrise":"2000-01-01T06:00:00Z",
            "sunset":"2000-01-01T18:00:00Z","next_sunrise":"2000-01-02T06:00:00Z"})
    }

    #[test]
    fn stored_hour_datetimes_preserve_naive_offset_date_and_epoch_values() {
        for (input, expected) in [
            (json!("2000-01-01T06:00:00"), "2000-01-01T06:00:00"),
            (
                json!("2000-01-01T06:00:00.123456+05:45"),
                "2000-01-01T06:00:00.123456+05:45",
            ),
            (json!("2000-01-01"), "2000-01-01T00:00:00"),
            (json!(0), "1970-01-01T00:00:00Z"),
            (json!(0.25), "1970-01-01T00:00:00.250000Z"),
        ] {
            let mut raw = hour_document();
            raw["start"] = input.clone();
            raw["end"] = input;
            let hour: PlanetaryHour = serde_json::from_value(raw).unwrap();
            let canonical = serde_json::to_value(&hour).unwrap();
            assert_eq!(canonical["start"], expected);
            assert_eq!(canonical["end"], expected);
            assert_eq!(
                serde_json::from_value::<PlanetaryHour>(canonical).unwrap(),
                hour
            );
        }
    }

    #[test]
    fn stored_day_datetimes_retain_nested_order_and_timezone_presence() {
        let mut raw = day_document();
        raw["sunrise"] = json!("2000-01-01T06:00:00");
        raw["sunset"] = json!("2000-01-01T18:00:00-03:30");
        raw["next_sunrise"] = json!(946771200);
        let mut hour = hour_document();
        hour["index"] = json!(-1);
        hour["start"] = json!("2000-01-01");
        hour["end"] = json!("2000-01-01T07:00:00+05:45");
        raw["hours"] = json!([hour.clone(), hour]);
        let day: PlanetaryHours = serde_json::from_value(raw).unwrap();
        let canonical = serde_json::to_value(&day).unwrap();
        assert_eq!(canonical["sunrise"], "2000-01-01T06:00:00");
        assert_eq!(canonical["sunset"], "2000-01-01T18:00:00-03:30");
        assert_eq!(canonical["next_sunrise"], "2000-01-02T00:00:00Z");
        assert_eq!(canonical["hours"][0]["start"], "2000-01-01T00:00:00");
        assert_eq!(canonical["hours"][0]["end"], "2000-01-01T07:00:00+05:45");
        assert_eq!(canonical["hours"][0], canonical["hours"][1]);
        assert_eq!(canonical["hours"][0]["index"], -1);
        assert_eq!(
            serde_json::from_value::<PlanetaryHours>(canonical).unwrap(),
            day
        );
        let default: PlanetaryHours = serde_json::from_value(day_document()).unwrap();
        assert!(default.hours.is_empty());
    }

    #[test]
    fn stored_hour_and_day_datetimes_keep_required_and_invalid_boundaries() {
        for (leaf, fields) in [
            (true, &["start", "end"][..]),
            (false, &["sunrise", "sunset", "next_sunrise"][..]),
        ] {
            for field in fields {
                let document = if leaf {
                    hour_document()
                } else {
                    day_document()
                };
                let mut missing = document.clone();
                missing.as_object_mut().unwrap().remove(*field);
                let invalid = |raw| {
                    if leaf {
                        serde_json::from_value::<PlanetaryHour>(raw).is_err()
                    } else {
                        serde_json::from_value::<PlanetaryHours>(raw).is_err()
                    }
                };
                assert!(invalid(missing), "missing {field}");
                for value in [
                    json!(null),
                    json!(true),
                    json!(false),
                    json!("not a datetime"),
                    json!("2000-02-30T06:00:00"),
                    json!([]),
                    json!({}),
                ] {
                    let mut raw = document.clone();
                    raw[*field] = value;
                    assert!(invalid(raw), "invalid {field}");
                }
            }
        }
        let mut raw = day_document();
        raw["hours"] = json!(null);
        assert!(serde_json::from_value::<PlanetaryHours>(raw).is_err());
    }
}
