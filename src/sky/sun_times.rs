//! Sunrise, sunset, solar noon, day length and twilight for a civil day.
//!
//! Sources at the pinned source: `kerykeion.sun_times.factory`
//! (`SunTimesFactory.from_date`), `kerykeion.sun_times.utils`
//! (`compute_sun_events`, `compute_twilight_events`, `resolve_timezone`,
//! `localize_datetime`, `_localize_civil_midnight`,
//! `local_midnight_julian_day`, `julian_day_to_utc`, `_civil_day_bounds`,
//! `_polar_state`, `_next_event_jd`) and the `SunTimesModel` schema in
//! `kerykeion.schemas.models`. The rise/set/transit searches themselves run
//! through the neutral [`crate::backend::RiseSetService`], the twilight
//! crossings through [`crate::backend::TwilightService`], and the polar-day
//! discriminator's declination read through
//! [`crate::backend::EquatorialService`].
//!
//! Conventions (preserved from the source):
//! * Sunrise/sunset are the apparent upper limb on the horizon under a
//!   standard atmosphere (the adapter's `rise_trans` path); twilight is the
//!   Sun's geometric centre at a fixed depression angle with no refraction
//!   and no disc. Solar noon is the upper-meridian transit — true local
//!   noon, never the midpoint of the rise/set pair.
//! * All instants are timezone-aware UTC datetimes; `day_length` is the
//!   sunrise→paired-sunset duration (`None` without the full pair). A paired
//!   sunset may fall past local midnight, so `day_length` can exceed 24 h.
//! * Civil midnights resolve with the *sun-times* rule: a fall-back fold
//!   takes the smaller-offset (post-transition) reading, a spring-forward
//!   gap resolves forward past the gap. This is deliberately the opposite
//!   reading of the moon-phase overview's midnight resolver on folds (which
//!   opens the day at the first occurrence); each factory keeps its own
//!   rule, and the validation map records the Havana fold divergence.
//!
//! Backend-error policy (preserved): a failed rise/set lookup degrades to
//! an absent pair (the polar discriminator then decides); a failed transit
//! or twilight crossing degrades to `None`; a failed declination read
//! fails the computation; a (None, None) pair on non-polar geometry fails
//! the computation. Calendar, coordinate and event refusals retain
//! [`KerykeionError::InvalidConfiguration`]; by-key host construction uses
//! the shared safe-timezone [`KerykeionError::ApplicationError`] wrapper.
//! The typed compatibility result preserves diagnostics, not Python frames.
//!
//! Typed services share the existing pure Gregorian calendar and microsecond
//! projection. The public civil utilities retain their own gap/fold rules and
//! range diagnostics, without a second event search or timezone algorithm.

use chrono::{
    DateTime, Datelike, FixedOffset, LocalResult, NaiveDate, Offset, TimeZone, Timelike, Utc,
};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use crate::backend::{
    EquatorialRequest, EquatorialService, RiseSetService, TwilightKind, TwilightService,
};
use crate::configuration::settings::BodyId;
#[cfg(test)]
use crate::foundation::angles::julian_day_from_utc;
use crate::foundation::angles::{validate_latitude, validate_longitude_strict};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::Perspective;
use crate::foundation::time::ModelDateTime;
use crate::foundation::time::{
    civil_days_in_month, resolve_timezone as parse_timezone,
    source_civil_component_failure as check_civil_components,
};

/// One selected native timezone for the existing civil solar-event kernels.
///
/// Legacy public Tz-taking utilities keep their bundled representation; by-key
/// factories retain one host TZif across adjacent days and backend calls. This
/// reader supplies only offsets and UTC/local conversion, with no observer-LMT,
/// clock, ephemeris, alternate database or mutable global cache.
#[derive(Clone)]
pub(crate) enum TimezoneReader {
    /// Explicit legacy public utility input, without a new key lookup.
    Bundled(Tz),
    /// Owned immutable host data selected for this invocation.
    Host(std::sync::Arc<crate::foundation::host_timezone::HostTimezone>),
}

impl From<Tz> for TimezoneReader {
    fn from(zone: Tz) -> Self {
        Self::Bundled(zone)
    }
}
impl From<&TimezoneReader> for TimezoneReader {
    fn from(zone: &TimezoneReader) -> Self {
        zone.clone()
    }
}

impl TimezoneReader {
    /// Select one host file with its original checked key/IO/TZif cause.
    /// Paths are already captured by the caller; selected failures never try a
    /// later file/database. No civil validation, clock or backend service runs.
    pub(crate) fn from_host(
        key: &str,
        paths: &crate::foundation::host_timezone::HostTimezonePaths,
    ) -> std::result::Result<Self, crate::foundation::time::iso_local::HostPreparationError> {
        paths
            .resolve(key)
            .map(|zone| Self::Host(std::sync::Arc::new(zone)))
            .map_err(
                |cause| crate::foundation::time::iso_local::HostPreparationError::Lookup {
                    key: key.into(),
                    cause,
                },
            )
    }

    /// Resolve a timing-factory key through the shared safe-timezone policy.
    /// All native constructor failures retain the Source Unknown-timezone
    /// application diagnostic and the original checked cause. The caller may
    /// inspect that carrier before its existing lossy typed Result projection;
    /// no Python nominal exception, traceback or second lookup is fabricated.
    pub(crate) fn from_factory_host(
        key: &str,
        paths: &crate::foundation::host_timezone::HostTimezonePaths,
    ) -> std::result::Result<Self, crate::foundation::time::iso_local::HostPreparationError> {
        crate::foundation::time::timezone_admission::resolve(&FactoryTimezone { paths }, key)
    }

    /// Borrow the original IANA key without normalization or another lookup.
    pub(crate) fn key(&self) -> &str {
        match self {
            Self::Bundled(zone) => zone.name(),
            Self::Host(zone) => &zone.key,
        }
    }

    /// Convert UTC to the selected civil zone, retaining exact offset seconds.
    /// No observer-LMT replacement or extra local-year guard is applied. Host
    /// conversion errors use the existing typed compatibility projection; their
    /// interpreter nominal representation is not asserted by this utility.
    pub(crate) fn local(&self, utc: DateTime<Utc>) -> Result<DateTime<FixedOffset>> {
        match self {
            Self::Bundled(zone) => Ok(utc.with_timezone(zone).fixed_offset()),
            Self::Host(zone) => zone
                .civil_at(utc)
                .map(|local| local.datetime)
                .map_err(|cause| {
                    crate::foundation::time::iso_local::HostPreparationError::Data {
                        key: zone.key.clone(),
                        cause,
                    }
                    .into_kerykeion_error()
                }),
        }
    }

    /// Read both raw fold offsets and the nonexistent-wall classification.
    /// Legacy gap probing remains its existing owner; host values come directly
    /// from retained TZif. Offsets are seconds east of UTC, with no DST guess or
    /// longitude adjustment. Gap-edge probing runs only for a midnight that
    /// must normalize; user wall times refuse without probing. Native data
    /// failures propagate without fallback.
    fn wall_offsets(
        &self,
        wall: chrono::NaiveDateTime,
        need_gap_offsets: bool,
    ) -> Result<(i32, i32, bool)> {
        match self {
            Self::Bundled(zone) => match zone.from_local_datetime(&wall) {
                LocalResult::Single(local) => {
                    let offset = local.offset().fix().local_minus_utc();
                    Ok((offset, offset, false))
                }
                LocalResult::Ambiguous(first, second) => Ok((
                    first.offset().fix().local_minus_utc(),
                    second.offset().fix().local_minus_utc(),
                    !(rounds_trip(&wall, &first, zone) && rounds_trip(&wall, &second, zone)),
                )),
                LocalResult::None if need_gap_offsets => {
                    let (first, second) = gap_edge_offsets(wall, *zone);
                    Ok((first, second, true))
                }
                LocalResult::None => Ok((0, 0, true)),
            },
            Self::Host(zone) => zone
                .wall_offsets(wall)
                .map(|offsets| {
                    (
                        offsets.first.seconds,
                        offsets.second.seconds,
                        offsets.nonexistent,
                    )
                })
                .map_err(|cause| {
                    crate::foundation::time::iso_local::HostPreparationError::Data {
                        key: zone.key.clone(),
                        cause,
                    }
                    .into_kerykeion_error()
                }),
        }
    }
}

/// Native constructor primitives for the existing safe-timezone error boundary.
/// Only the caller's selected paths are read; the shared policy owns wrapping.
struct FactoryTimezone<'a> {
    paths: &'a crate::foundation::host_timezone::HostTimezonePaths,
}
impl crate::foundation::time::timezone_admission::Protocol for FactoryTimezone<'_> {
    type Input = str;
    type Zone = TimezoneReader;
    type Error = crate::foundation::time::iso_local::HostPreparationError;
    type Handler = ();
    type Class = ();
    type Message = String;
    fn construct(&self, key: &str) -> std::result::Result<Self::Zone, Self::Error> {
        TimezoneReader::from_host(key, self.paths)
    }
    fn handling(&self, _: &Self::Error) {}
    fn matches(&self, error: &Self::Error, _: &[&str]) -> std::result::Result<bool, Self::Error> {
        Ok(matches!(error, Self::Error::Lookup { .. }))
    }
    fn class(&self, _: &str) -> std::result::Result<(), Self::Error> {
        Ok(())
    }
    fn message(
        &self,
        key: &str,
        prefix: &str,
        suffix: &str,
    ) -> std::result::Result<String, Self::Error> {
        Ok(format!(
            "{prefix}{}{suffix}",
            crate::foundation::utilities::python_repr_str(key)
        ))
    }
    fn invalid(&self, (): (), message: String, cause: Self::Error) -> Self::Error {
        Self::Error::Application {
            error: KerykeionError::ApplicationError(message),
            cause: Box::new(cause),
        }
    }
    fn caught(&self, failed: Self::Error, _: &Self::Error) -> Self::Error {
        failed
    }
}

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Centre-of-disc altitude standing for "the apparent upper limb is on the
/// horizon", used ONLY by the polar-day/night discriminator.
///
/// The textbook 34′ of refraction plus 16′ of semidiameter. The rise/set
/// search itself does not use this number: it computes Bennett refraction
/// at standard pressure/temperature plus a semidiameter from the real
/// Earth–Sun distance, landing the centre near −0.827° (measured −0.822 to
/// −0.831 over a year). The ~0.006° gap is deliberate: the discriminator
/// only answers whether the Sun crosses the horizon AT ALL on a given day,
/// so its threshold matters only within hours of the first/last midnight-
/// sun day, and no external reference adjudicates the boundary date.
const APPARENT_UPPER_LIMB_HORIZON_DEGREES: f64 = -0.833;

/// Denominator floor for the polar hour-angle cosine.
///
/// At exactly a pole `cos(lat)·cos(decl)` vanishes and the Sun's altitude
/// equals its declination all day; below this magnitude the quotient is
/// noise, so the pole branch decides instead.
const POLAR_DENOMINATOR_EPSILON: f64 = 1e-12;

// ---------------------------------------------------------------------------
// Raw event containers (source `SunEvents` / `TwilightEvents` dataclasses)
// ---------------------------------------------------------------------------

/// Raw sun-event results for a single civil day at one location.
///
/// Instants are timezone-aware UTC datetimes when present. On polar and
/// boundary days sunrise or sunset can be missing independently; solar noon
/// (a meridian crossing, not a horizon crossing) survives polar absence.
#[derive(Debug, Clone, PartialEq)]
pub struct SunEvents {
    /// Apparent-upper-limb sunrise (UTC), or `None`.
    pub sunrise: Option<DateTime<Utc>>,
    /// Apparent-upper-limb sunset (UTC), or `None`.
    pub sunset: Option<DateTime<Utc>>,
    /// Upper-meridian transit (UTC), or `None` when the backend yields none.
    pub solar_noon: Option<DateTime<Utc>>,
    /// Sunrise→paired-sunset duration, or `None` without the full pair.
    pub day_length: Option<chrono::Duration>,
    /// The Sun stays above the horizon all day (both events absent).
    pub is_polar_day: bool,
    /// The Sun stays below the horizon all day (both events absent).
    pub is_polar_night: bool,
}

/// Civil/nautical/astronomical dawn and dusk for one civil day at a location.
///
/// Each instant marks the Sun's centre crossing the corresponding
/// depression angle (−6/−12/−18°), or `None` when that twilight does not
/// occur (high-latitude summer, polar day, ...). Dawn is the morning
/// (ascending) crossing, dusk the evening (descending) one; an evening dusk
/// may fall in the small hours of the next civil date, like the paired
/// sunset.
#[derive(Debug, Clone, PartialEq)]
pub struct TwilightEvents {
    /// Morning −6° crossing (UTC), or `None`.
    pub civil_dawn: Option<DateTime<Utc>>,
    /// Evening −6° crossing (UTC), or `None`.
    pub civil_dusk: Option<DateTime<Utc>>,
    /// Morning −12° crossing (UTC), or `None`.
    pub nautical_dawn: Option<DateTime<Utc>>,
    /// Evening −12° crossing (UTC), or `None`.
    pub nautical_dusk: Option<DateTime<Utc>>,
    /// Morning −18° crossing (UTC), or `None`.
    pub astronomical_dawn: Option<DateTime<Utc>>,
    /// Evening −18° crossing (UTC), or `None`.
    pub astronomical_dusk: Option<DateTime<Utc>>,
}

// ---------------------------------------------------------------------------
// Public model (source `SunTimesModel`, field order preserved)
// ---------------------------------------------------------------------------

/// Sunrise, sunset, solar noon and twilights for a civil date at a location.
///
/// Source: `SunTimesModel`. Factory-produced instants remain timezone-aware UTC
/// datetimes. Stored model input uses the shared plain [`ModelDateTime`] reader,
/// preserving naive civil fields, original offsets and epoch admission. No UTC
/// instant is inferred for a naive stored value; calculations retain their
/// existing UTC event types and project them only at this model boundary.
/// During polar day/night the Sun provides no complete pair, so
/// `day_length` is `None` with the matching flag set — but `solar_noon`
/// is still reported, since the Sun culminates on a day it never rises. On
/// transition dates one event can survive alone, and a paired sunset may
/// fall on the following civil date (so `day_length` can exceed 24 h) when
/// daylight spans local midnight at high latitudes.
/// Numeric JSON coordinates and polar flags reuse shared non-strict field
/// admission; missing flags remain false and required/null fields retain their
/// declaration rules. Duration inputs use the shared optional-duration reader.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SunTimes {
    /// Civil date (`YYYY-MM-DD`) in the requested timezone.
    pub date: String,
    /// IANA timezone identifier the date is anchored to.
    pub timezone: String,
    /// Observer latitude in degrees (north positive).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub latitude: f64,
    /// Observer longitude in degrees (east positive).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub longitude: f64,
    /// Apparent-upper-limb sunrise, or `None`; factory output is UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sunrise: Option<ModelDateTime>,
    /// Apparent-upper-limb sunset, or `None`; factory output is UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sunset: Option<ModelDateTime>,
    /// Upper-meridian transit — true local noon, not the pair midpoint
    /// (UTC for factory output), or `None` when the backend yields none. Away from
    /// stationary declination the midpoint drifts from the transit (see
    /// [`compute_sun_events`] for the measured values).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solar_noon: Option<ModelDateTime>,
    /// Sunrise→paired-sunset duration, or `None` without the full pair.
    ///
    /// Source `timedelta`, serialized as an ISO-8601 duration string via
    /// [`crate::foundation::utilities::iso_duration_opt`] (plain seconds also accepted
    /// on input, as the pin does).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(with = "crate::foundation::utilities::iso_duration_opt")]
    pub day_length: Option<chrono::Duration>,
    /// The Sun stays above the horizon all day (missing reads as `false`,
    /// like the pin `= False` default).
    #[serde(
        default,
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub is_polar_day: bool,
    /// The Sun stays below the horizon all day (missing reads as `false`,
    /// like the pin `= False` default).
    #[serde(
        default,
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub is_polar_night: bool,
    /// Morning −6° crossing, or `None`; factory output is UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub civil_dawn: Option<ModelDateTime>,
    /// Evening −6° crossing, or `None`; factory output is UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub civil_dusk: Option<ModelDateTime>,
    /// Morning −12° crossing, or `None`; factory output is UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nautical_dawn: Option<ModelDateTime>,
    /// Evening −12° crossing, or `None`; factory output is UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nautical_dusk: Option<ModelDateTime>,
    /// Morning −18° crossing, or `None`; factory output is UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub astronomical_dawn: Option<ModelDateTime>,
    /// Evening −18° crossing, or `None`; factory output is UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub astronomical_dusk: Option<ModelDateTime>,
}

// ---------------------------------------------------------------------------
// Timezone and wall-time resolution
// ---------------------------------------------------------------------------

/// Resolve an IANA timezone string, raising the library error for an
/// unusable key.
///
/// Port of `sun_times.resolve_timezone` (a thin alias over
/// `utilities.core.safe_timezone`, kept as its own name because the timing
/// factories import it from here). The message reproduces the source text
/// with single quotes (`{tz_str!r}` renders `'Europe/Rome'`). The source
/// keeps the wrapper partly because composite charts carry an optional zone
/// that can reach it as `None`; Rust takes `&str`, so that arm is
/// unreachable here — callers pass an already-validated identifier.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the verbatim source text
/// when `tz_str` is not a usable IANA key.
pub fn resolve_factory_timezone(tz_str: &str) -> Result<Tz> {
    parse_timezone(tz_str).map_err(|_| {
        KerykeionError::InvalidConfiguration(format!(
            "Unknown timezone: '{tz_str}'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York')."
        ))
    })
}

/// Whether `naive` round-trips through UTC back to itself under `candidate`.
///
/// Source `is_nonexistent`: a wall time inside a gap has no UTC instant
/// mapping back to it, so the round trip lands on a *different* wall time.
fn rounds_trip(naive: &chrono::NaiveDateTime, candidate: &DateTime<Tz>, tz: &Tz) -> bool {
    candidate
        .with_timezone(&Utc)
        .with_timezone(tz)
        .naive_local()
        == *naive
}

/// Offsets just outside a spring-forward gap, by probing both directions.
///
/// Returns `(pre_transition_offset_s, post_transition_offset_s)`. Falls
/// back to the zone's current offset rather than failing: the probe only
/// misses for pathologically long gaps.
fn gap_edge_offsets(naive: chrono::NaiveDateTime, tz: Tz) -> (i32, i32) {
    fn probe(naive: chrono::NaiveDateTime, tz: Tz, forward: bool) -> Option<i32> {
        let step = chrono::Duration::minutes(30);
        let mut cursor = naive;
        for _ in 0..96 {
            cursor = if forward {
                cursor + step
            } else {
                cursor - step
            };
            match tz.from_local_datetime(&cursor) {
                LocalResult::Single(dt) => return Some(dt.offset().fix().local_minus_utc()),
                LocalResult::Ambiguous(first, _) => {
                    return Some(first.offset().fix().local_minus_utc());
                }
                LocalResult::None => continue,
            }
        }
        None
    }
    let fallback = tz
        .from_utc_datetime(&Utc::now().naive_utc())
        .offset()
        .fix()
        .local_minus_utc();
    let pre = probe(naive, tz, false).unwrap_or(fallback);
    let post = probe(naive, tz, true).unwrap_or(pre);
    (pre, post)
}

/// The source gap error, verbatim (`{naive!s}` renders with a space).
fn gap_error(naive: &chrono::NaiveDateTime, key: &str) -> KerykeionError {
    KerykeionError::InvalidConfiguration(format!(
        "Non-existent local time {} in timezone '{}': it falls inside a DST spring-forward gap, so that wall-clock reading never occurs.",
        naive.format("%Y-%m-%d %H:%M:%S"),
        key,
    ))
}

/// The source range-edge error: resolving the wall time to UTC leaves years
/// 1–9999, and which edge fails is offset-sign-dependent.
fn range_edge_error(
    naive: &chrono::NaiveDateTime,
    key: &str,
    offset_seconds: i32,
) -> KerykeionError {
    let direction = if offset_seconds > 0 {
        "east-of-UTC"
    } else {
        "west-of-UTC"
    };
    KerykeionError::InvalidConfiguration(format!(
        "Unsupported date/time {} in timezone '{}': resolving it to a UTC instant subtracts the zone's {direction} offset ({}), which falls outside the supported range (1-9999 CE).",
        naive.format("%Y-%m-%d %H:%M:%S"),
        key,
        crate::foundation::utilities::format_clock_duration(offset_seconds),
    ))
}

/// Build and resolve a civil wall time in `tz_str`, mirroring
/// `sun_times.localize_datetime`.
///
/// These timing factories are anchored to civil (IANA) timezones, so they
/// operate on the years the platform `datetime` represents (1–9999 CE).
/// This factory entry accepts whole minutes. The public second-precision
/// utility uses [`localize_clock_with_paths`] and the same wall-time kernel.
/// A wall time inside a spring-forward gap is a caller error (the factory
/// only ever asks about user-supplied clock times here); an ambiguous
/// (fall-back) wall time resolves to the smaller-offset, post-transition
/// (`is_dst=False`) reading. No longitude-LMT substitution applies: the
/// factory has no observer at this point, and the source attaches the zone
/// as-is.
///
/// All messages reproduce the source texts exactly.
///
/// # Errors
///
/// Invalid components, gap times and range edges use the existing checked
/// factory errors. A host key/load failure uses the shared safe-timezone
/// application wrapper, retaining its original checked cause until compatibility
/// projection. No bundled fallback is used; exact interpreter frames and omitted
/// compatibility cause fields remain separate limitations.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::sky::sun_times::localize_factory_moment;
///
/// let utc = localize_factory_moment(2026, 5, 28, 11, 30, "Europe/Rome").unwrap();
/// assert_eq!(utc.to_rfc3339(), "2026-05-28T09:30:00+00:00");
/// ```
pub fn localize_factory_moment(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    tz_str: &str,
) -> Result<DateTime<Utc>> {
    localize_factory_moment_with_paths(
        year,
        month,
        day,
        hour,
        minute,
        tz_str,
        crate::foundation::host_timezone::HostTimezonePaths::from_environment,
    )
}

/// Execute the by-key UTC localizer with an explicit lazy host-path service.
///
/// Validate minute-precision civil fields first, then call the path service once
/// and construct one reader through the shared safe-timezone application policy.
/// The existing wall kernel refuses gaps, picks the smaller fold offset and
/// checks UTC capacity. No observer-LMT substitution, clock, backend operation
/// or second localization algorithm is introduced.
///
/// Component errors occur before path/lookup effects; constructor and selected
/// data errors retain the shared checked wrapper. Localization failures propagate
/// afterwards, without changing the public UTC result or falling back to bundled
/// rules. Owned explicit paths require no process-environment mutation.
fn localize_factory_moment_with_paths(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    tz_str: &str,
    paths: impl FnOnce() -> crate::foundation::host_timezone::HostTimezonePaths,
) -> Result<DateTime<Utc>> {
    let naive = checked_factory_wall(year, month, day, hour, minute)?;
    let zone = TimezoneReader::from_factory_host(tz_str, &paths())
        .map_err(crate::foundation::time::iso_local::HostPreparationError::into_kerykeion_error)?;
    localize_factory_wall(naive, &zone)
}

/// Localize a factory wall through an already resolved native reader.
/// The existing civil constructor validation precedes raw offset selection;
/// gaps refuse, folds choose the smaller offset, and UTC must be years 1–9999.
/// No key lookup, clock, observer-LMT or backend operation is performed.
pub(crate) fn localize_factory_moment_with_reader(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    zone: &TimezoneReader,
) -> Result<DateTime<Utc>> {
    localize_factory_wall(checked_factory_wall(year, month, day, hour, minute)?, zone)
}

/// Validate a minute-precision CE factory clock without reading a timezone.
/// The existing component order/message is retained; no default or coercion runs.
fn checked_factory_wall(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
) -> Result<chrono::NaiveDateTime> {
    checked_wall_seconds(year, month, day, hour, minute, 0)
}
fn checked_wall_seconds(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: i32,
) -> Result<chrono::NaiveDateTime> {
    if let Some(detail) = check_civil_components(year, month, day, hour, minute, second) {
        let prefix = format!(
            "Invalid or unsupported date/time ({year:04}-{month:02}-{day:02} {hour:02}:{minute:02}): "
        );
        let suffix = ". Supported civil years are 1-9999 CE.";
        return Err(KerykeionError::InvalidConfigurationWithCause {
            message: format!("{prefix}{detail}{suffix}"),
            cause: Box::new(KerykeionError::value_error(detail.to_string())),
        });
    }
    Ok(NaiveDate::from_ymd_opt(year, month as u32, day as u32)
        .expect("checked civil components define a valid date")
        .and_hms_opt(hour as u32, minute as u32, second as u32)
        .expect("checked civil components define a valid wall time"))
}

/// Apply the one timing-factory gap/fold/range policy to validated wall fields.
/// Both native readers supply the same offsets; only the smaller reading is
/// selected and modern nonexistent walls refuse before UTC range checking.
fn localize_factory_wall(
    naive: chrono::NaiveDateTime,
    zone: &TimezoneReader,
) -> Result<DateTime<Utc>> {
    let (first, second, nonexistent) = zone.wall_offsets(naive, false)?;
    if nonexistent {
        return Err(gap_error(&naive, zone.key()));
    }
    let offset = first.min(second);
    let utc = checked_fixed_at(naive, offset)?.with_timezone(&Utc);
    if !(1..=9999).contains(&utc.year()) {
        return Err(range_edge_error(&naive, zone.key(), offset));
    }
    Ok(utc)
}

/// Civil constructor operands and the selected public timezone fold.
/// These values describe the already localized result; no timezone arithmetic
/// or calendar parsing remains for the public object construction boundary.
#[derive(Clone, Copy, Debug)]
pub struct SunTimesCivilClock {
    /// Gregorian civil year.
    pub year: i32,
    /// One-based civil month.
    pub month: u32,
    /// One-based day of month.
    pub day: u32,
    /// Hour of day (0 through 23).
    pub hour: u32,
    /// Minute of hour (0 through 59).
    pub minute: u32,
    /// Second of minute (0 through 59).
    pub second: u32,
    /// Second wall reading on an ambiguous day.
    pub fold: bool,
}
/// Civil labels to localize with the solar clock's gap and fold policy.
#[derive(Clone, Copy, Debug)]
pub struct SolarWallClock<'a> {
    /// Gregorian year, month and day. Invalid labels fail during localization.
    pub date: [i32; 3],
    /// Hour, minute and whole second of the local wall clock.
    pub time: [i32; 3],
    /// IANA timezone for the local reading.
    pub timezone: &'a str,
}

/// Localize the public second-precision civil utility through the same kernel.
/// Invalid fields, gaps, UTC calendar edges and host lookup failures retain
/// their existing Kerykeion diagnostics; no default current clock is consulted.
pub fn localize_clock_with_paths(
    input: SolarWallClock<'_>,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
) -> Result<SunTimesCivilClock> {
    let SolarWallClock {
        date: [year, month, day],
        time: [hour, minute, second],
        timezone: key,
    } = input;
    let wall = checked_wall_seconds(year, month, day, hour, minute, second)?;
    let zone = TimezoneReader::from_factory_host(key, paths)
        .map_err(crate::foundation::time::iso_local::HostPreparationError::into_kerykeion_error)?;
    localize_factory_wall(wall, &zone)?;
    let (first, second_offset, _) = zone.wall_offsets(wall, false)?;
    Ok(SunTimesCivilClock {
        year,
        month: month as u32,
        day: day as u32,
        hour: hour as u32,
        minute: minute as u32,
        second: second as u32,
        fold: second_offset < first,
    })
}

/// Attach one native offset with checked chrono capacity, without localization.
/// Offsets are whole seconds east of UTC; invalid TZif offsets or calendar
/// construction fail explicitly rather than panic, round or choose another zone.
fn checked_fixed_at(naive: chrono::NaiveDateTime, seconds: i32) -> Result<DateTime<FixedOffset>> {
    let offset = FixedOffset::east_opt(seconds).ok_or_else(|| {
        KerykeionError::InvalidConfiguration("TZif offset is outside the fixed-offset range".into())
    })?;
    naive
        .and_local_timezone(offset)
        .single()
        .ok_or_else(|| KerykeionError::UnrepresentableInstant("local calendar overflow".into()))
}

/// Timezone-aware first instant of a civil day, resolving DST transitions.
///
/// Port of `sun_times._localize_civil_midnight` — used for the
/// *internally constructed* midnight bounding a civil day, where a
/// nonexistent midnight is not a caller error: the civil day exists and
/// simply begins at the end of the gap. A gap midnight resolves forward to
/// that first existing instant (the smaller-offset reading mapped through
/// UTC, which normalizes past the gap); a fold midnight resolves to the
/// smaller-offset (post-transition, second-occurrence) reading, like
/// [`localize_factory_moment`].
///
/// This fold reading is deliberately the opposite of the moon-phase
/// overview's midnight resolver (which opens the day at the first
/// occurrence, i.e. the larger offset): each factory keeps the rule its
/// source pins, so the same Havana fold midnight lands an hour apart
/// between the two families by construction.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the verbatim source text
/// when the UTC instant leaves years 1–9999.
///
/// # Example
///
/// ```rust
/// use chrono::NaiveDate;
/// use kerykeion_core::sky::sun_times::resolve_civil_day_start;
///
/// // Havana falls back at 2026-11-01 00:00: the sun-times rule opens the
/// // day at the second (smaller-offset) midnight, 05:00 UTC.
/// let tz: chrono_tz::Tz = "America/Havana".parse().unwrap();
/// let naive = NaiveDate::from_ymd_opt(2026, 11, 1).unwrap().and_hms_opt(0, 0, 0).unwrap();
/// let start = resolve_civil_day_start(naive, tz).unwrap();
/// assert_eq!(start.with_timezone(&chrono::Utc).to_rfc3339(), "2026-11-01T05:00:00+00:00");
/// ```
pub fn resolve_civil_day_start(
    naive: chrono::NaiveDateTime,
    tz: Tz,
) -> Result<DateTime<FixedOffset>> {
    resolve_civil_day_start_with_reader(naive, &TimezoneReader::Bundled(tz))
}

/// Resolve the first civil instant through the shared timing midnight policy.
/// A gap maps the smaller-offset reading through UTC into the retained zone;
/// a fold selects that smaller reading directly. UTC range errors keep the
/// existing diagnostic. No clock, lookup, observer-LMT or backend service runs.
fn resolve_civil_day_start_with_reader(
    naive: chrono::NaiveDateTime,
    zone: &TimezoneReader,
) -> Result<DateTime<FixedOffset>> {
    let (first, second, nonexistent) = zone.wall_offsets(naive, true)?;
    let local = checked_fixed_at(naive, first.min(second))?;
    let local = if nonexistent {
        zone.local(local.with_timezone(&Utc))?
    } else {
        local
    };
    let utc = local.with_timezone(&Utc);
    if !(1..=9999).contains(&utc.year()) {
        return Err(range_edge_error(
            &naive,
            zone.key(),
            local.offset().local_minus_utc(),
        ));
    }
    Ok(local)
}

/// Julian Day (UT) of the start of the local civil day.
///
/// `rise_trans` searches for the next rise/set *after* this instant, so
/// seeding it with local midnight yields that civil day's sunrise and
/// sunset. When local midnight does not exist (a DST spring-forward gap at
/// 00:00) the civil day's actual first instant — the end of the gap — is
/// used instead. The local midnight is converted to UTC before the Julian
/// Day conversion.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the verbatim source text
/// for an invalid/unsupported date or a range-edge midnight.
fn local_midnight_julian_day(year: i32, month: i32, day: i32, tz: &TimezoneReader) -> Result<f64> {
    let date = NaiveDate::from_ymd_opt(year, month as u32, day as u32);
    let naive = match date {
        Some(d) if (1..=9999).contains(&year) && (1..=12).contains(&month) => {
            d.and_time(chrono::NaiveTime::MIN)
        }
        _ => {
            let detail = if !(1..=9999).contains(&year) {
                format!("year must be in 1..9999, not {year}")
            } else if !(1..=12).contains(&month) {
                format!("month must be in 1..12, not {month}")
            } else {
                let dim = civil_days_in_month(year, month as u8);
                format!("day {day} must be in range 1..{dim} for month {month} in year {year}")
            };
            return Err(KerykeionError::InvalidConfiguration(format!(
                "Invalid or unsupported date ({year:04}-{month:02}-{day:02}): {detail}. \
                 Supported civil years are 1-9999 CE."
            )));
        }
    };
    // `resolve_civil_day_start` has already proved this conversion is
    // representable.
    let utc_midnight = resolve_civil_day_start_with_reader(naive, tz)?.with_timezone(&Utc);
    Ok(crate::foundation::angles::julian_day_from_utc(
        utc_midnight.year(),
        utc_midnight.month() as u8,
        utc_midnight.day() as u8,
        utc_midnight.hour() as u8,
        utc_midnight.minute() as u8,
        utc_midnight.second() as u8,
        utc_midnight.nanosecond(),
    ))
}

/// Julian Days (UT) of the local midnights opening and closing the civil day.
///
/// Returns `(jd_midnight, jd_next_midnight)`; the upper bound falls back to
/// `jd_midnight + 1` when the following date overflows the supported range —
/// either as a calendar overflow on 9999-12-31 or as the midnight
/// resolver's range-edge refusal when that next midnight's UTC conversion
/// leaves the representable range.
fn civil_day_bounds(
    year: i32,
    month: i32,
    day: i32,
    tz: impl Into<TimezoneReader>,
) -> Result<(f64, f64)> {
    let tz = tz.into();
    let jd_midnight = local_midnight_julian_day(year, month, day, &tz)?;
    let jd_next_midnight = match NaiveDate::from_ymd_opt(year, month as u32, day as u32)
        .and_then(|date| date.succ_opt())
    {
        Some(next) => {
            match local_midnight_julian_day(
                next.year(),
                next.month() as i32,
                next.day() as i32,
                &tz,
            ) {
                Ok(jd) => jd,
                Err(
                    error @ (KerykeionError::InvalidValue(_)
                    | KerykeionError::MissingIndex(_)
                    | KerykeionError::Callback(_)),
                ) => return Err(error),
                Err(_) => jd_midnight + 1.0,
            }
        }
        None => jd_midnight + 1.0,
    };
    Ok((jd_midnight, jd_next_midnight))
}

/// Convert a Gregorian Julian Day to an aware UTC instant.
/// The shared public utility owns arithmetic and microsecond normalization.
/// No ephemeris calendar callback is consulted. Civil range failures retain the
/// timing utility's checked application wrapper.
pub fn julian_day_to_utc(jd: f64) -> Result<DateTime<Utc>> {
    match crate::foundation::calendar_utilities::julian_datetime(jd) {
        Ok(value) => Ok(value.and_utc()),
        Err(cause) => Err(KerykeionError::ApplicationWithCause {
            message: format!(
                "Julian Day {} lies outside the civil range this library represents (years 1 to 9999): {cause}",
                jd
            ),
            cause: Box::new(cause),
        }),
    }
}

/// Civil date and observing location for solar events.
#[derive(Clone, Copy, Debug)]
pub struct SunTimesInput<'a> {
    /// Gregorian year, month and day in the named timezone. The calendar validates these labels.
    pub date: [i32; 3],
    /// Observer latitude in degrees, north positive.
    pub latitude: f64,
    /// Observer longitude in degrees, east positive.
    pub longitude: f64,
    /// IANA timezone anchoring the civil date.
    pub timezone: &'a str,
}

/// Host timezone data captured at the public solar-day boundary.
/// One civil day retains its selected native reader; no Python operation enters Core.
pub struct SunTimesServices<'a> {
    /// Explicit host timezone search paths captured once by the caller.
    pub paths: &'a crate::foundation::host_timezone::HostTimezonePaths,
}

// ---------------------------------------------------------------------------
// Polar-day/night discriminator
// ---------------------------------------------------------------------------

/// Classify a no-rise/no-set day as polar day or polar night.
///
/// Uses the textbook apparent upper-limb horizon convention — deliberately
/// not quite the one the rise/set search itself uses; the note on
/// [`APPARENT_UPPER_LIMB_HORIZON_DEGREES`] owns that gap. Reads the Sun's
/// equatorial declination for the day through `backend` (apparent
/// geocentric, the source `calc_ut` + `FLG_EQUATORIAL` read). Unlike the
/// source — whose docstring requires calling inside the process-global
/// `ephemeris_session` — there is no global session here; the read goes
/// through the injected backend.
///
/// Returns `(is_polar_day, is_polar_night)`.
///
/// # Errors
///
/// Propagates the backend failure; the caller wraps it in the source's
/// "failed to evaluate the Sun" text.
fn polar_state<B: EquatorialService + ?Sized>(
    jd_noon: f64,
    latitude: f64,
    backend: &B,
) -> Result<(bool, bool)> {
    // Equatorial coordinates: right ascension is unused here.
    let declination = backend
        .equatorial(&EquatorialRequest {
            julian_day: jd_noon,
            body: BodyId(0),
            point: AstrologicalPoint::Sun,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        })
        .map(|position| position.declination)?;
    let horizon = APPARENT_UPPER_LIMB_HORIZON_DEGREES.to_radians();
    let lat = latitude.to_radians();
    let decl = declination.to_radians();
    let denominator = lat.cos() * decl.cos();
    if denominator.abs() < POLAR_DENOMINATOR_EPSILON {
        // Exactly at a pole the Sun's altitude equals its declination all
        // day: compare against the apparent-horizon threshold (−0.833°),
        // not the sign of lat·decl — a declination in (−0.833, 0) at the
        // North Pole is still a 24 h-visible Sun, not polar night.
        let signed_altitude = if latitude > 0.0 {
            declination
        } else {
            -declination
        };
        let above = signed_altitude > APPARENT_UPPER_LIMB_HORIZON_DEGREES;
        return Ok((above, !above));
    }

    let cos_hour_angle = (horizon.sin() - lat.sin() * decl.sin()) / denominator;
    Ok((cos_hour_angle < -1.0, cos_hour_angle > 1.0))
}

// ---------------------------------------------------------------------------
// Sun events
// ---------------------------------------------------------------------------

/// Compute sunrise, sunset, solar noon, day length and polar flags.
///
/// Port of `sun_times.compute_sun_events`; see [`SunEvents`] for the
/// shape. Solar noon is the meridian transit, not the pair midpoint: the
/// two agree only while the declination is stationary, elsewhere the
/// midpoint lags or leads (measured +21 s at Rome on the equinox, +62 s at
/// Reykjavik in April). Backend lookup failures degrade to an absent pair
/// (the polar discriminator then decides); a failed transit degrades to
/// `None`.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the verbatim source text
/// when the backend cannot evaluate the Sun at all, or returns no rise/set
/// while the geometry is not polar (e.g. a date/location outside the
/// backend's supported rise/set range). Backend lookup failures that still
/// leave a classifiable day degrade to absent fields, never to an error.
///
/// # Example
///
/// ```rust
/// use chrono_tz::Tz;
/// # use kerykeion_core::backend::{EngineId, EquatorialService, RiseSetEvents, RiseSetService};
/// # use kerykeion_core::configuration::settings::BodyId;
/// # use kerykeion_core::{KerykeionError, Result};
/// # struct Stub;
/// # impl RiseSetService for Stub {
/// #     fn engine(&self) -> EngineId { EngineId::External("example") }
/// #     fn rise_set(&self, _: f64, _: BodyId, _: f64, _: f64) -> Result<RiseSetEvents> {
/// #         Ok(RiseSetEvents { rise_jd: Some(2460822.15), set_jd: Some(2460822.74) })
/// #     }
/// #     fn meridian_transit(&self, _: f64, _: BodyId, _: f64, _: f64) -> Result<Option<f64>> {
/// #         Ok(Some(2460822.44))
/// #     }
/// # }
/// # impl EquatorialService for Stub {
/// #     fn engine(&self) -> EngineId { EngineId::External("example") }
/// #     fn equatorial(&self, _: &kerykeion_core::backend::EquatorialRequest) -> Result<kerykeion_core::backend::EquatorialPosition> {
/// #         Ok(kerykeion_core::backend::EquatorialPosition { right_ascension: 0.0, declination: 20.0 })
/// #     }
/// # }
/// use kerykeion_core::sky::sun_times::compute_sun_events;
///
/// let tz: Tz = "Europe/Rome".parse().unwrap();
/// let events = compute_sun_events(2026, 5, 28, 41.9028, 12.4964, tz, &Stub).unwrap();
/// assert!(events.sunrise.is_some() && events.sunset.is_some());
/// assert!(!events.is_polar_day && !events.is_polar_night);
/// ```
pub fn compute_sun_events<B>(
    year: i32,
    month: i32,
    day: i32,
    latitude: f64,
    longitude: f64,
    tz: Tz,
    backend: &B,
) -> Result<SunEvents>
where
    B: RiseSetService + EquatorialService + ?Sized,
{
    compute_sun_events_with_reader(
        year,
        month,
        day,
        latitude,
        longitude,
        &TimezoneReader::Bundled(tz),
        backend,
    )
}

fn optional_event<T>(value: Result<T>) -> Result<Option<T>> {
    match value {
        Ok(value) => Ok(Some(value)),
        Err(
            error @ (KerykeionError::InvalidValue(_)
            | KerykeionError::MissingIndex(_)
            | KerykeionError::Callback(_)),
        ) => Err(error),
        Err(_) => Ok(None),
    }
}

/// Sunrise of a civil day and, when it is needed, the sunset that follows it.
///
/// Returns the pair that [`compute_sun_events_with_reader`] would return, without
/// its solar noon. `needs_sunset` receives the sunrise; a sunset that is not
/// needed may be absent. A backend that allows single events searches only those
/// used. Its remaining searches would run within the next days, so the Sun is
/// first read beyond them: near a coverage end, or on a day without an ordinary
/// sunrise and sunset, the complete policy decides instead.
pub(crate) fn compute_daylight_with_reader<B>(
    [year, month, day]: [i32; 3],
    latitude: f64,
    longitude: f64,
    tz: &TimezoneReader,
    backend: &B,
    needs_sunset: &dyn Fn(DateTime<Utc>) -> bool,
) -> Result<[Option<DateTime<Utc>>; 2]>
where
    B: RiseSetService + EquatorialService + ?Sized,
{
    /// Longer than two consecutive searches of one day, with their samples.
    const SEARCH_REACH_DAYS: f64 = 5.0;
    if backend.allows_single_events() {
        let ordinary = || -> Result<Option<_>> {
            let (midnight, next_midnight) = civil_day_bounds(year, month, day, tz)?;
            backend.equatorial(&EquatorialRequest {
                julian_day: midnight + SEARCH_REACH_DAYS,
                body: BodyId(0),
                point: AstrologicalPoint::Sun,
                perspective: Perspective::ApparentGeocentric,
                observer: None,
                planetocentric_center: None,
            })?;
            let sun = BodyId(0);
            let Some(rise) = backend
                .next_rise(midnight, sun, latitude, longitude)?
                .filter(|rise| *rise < next_midnight)
            else {
                return Ok(None);
            };
            let sunrise = julian_day_to_utc(rise)?;
            if !needs_sunset(sunrise) {
                return Ok(Some([Some(sunrise), None]));
            }
            let mut set = backend.next_set(midnight, sun, latitude, longitude)?;
            if set.is_some_and(|set| set <= rise || set >= next_midnight) {
                // The daylight that starts today ends with the following sunset.
                set = backend
                    .next_set(rise + 1e-6, sun, latitude, longitude)?
                    .filter(|paired| *paired > rise);
            }
            let Some(set) = set else {
                return Ok(None);
            };
            Ok(Some([Some(sunrise), Some(julian_day_to_utc(set)?)]))
        };
        match ordinary() {
            Ok(Some(daylight)) => return Ok(daylight),
            Err(error) if error.is_interruption() => return Err(error),
            Ok(None) | Err(_) => {}
        }
    }
    let events =
        compute_sun_events_with_reader(year, month, day, latitude, longitude, tz, backend)?;
    Ok([events.sunrise, events.sunset])
}

/// Execute the existing solar-event policy through one retained native reader.
/// Civil bounds, backend call/error order and UTC output projection are shared
/// with the public Tz utility. No clock, key lookup or event algorithm is added;
/// coordinates are degrees, seeds are UT Julian days, results UTC instants.
/// Existing calendar/range/backend errors and optional-event recovery propagate.
pub(crate) fn compute_sun_events_with_reader<B>(
    year: i32,
    month: i32,
    day: i32,
    latitude: f64,
    longitude: f64,
    tz: &TimezoneReader,
    backend: &B,
) -> Result<SunEvents>
where
    B: RiseSetService + EquatorialService + ?Sized,
{
    let (jd_midnight, jd_next_midnight) = civil_day_bounds(year, month, day, tz)?;

    // A backend lookup failure degrades to an absent pair — the polar
    // discriminator below then decides the day.
    let (mut sunrise_jd, mut sunset_jd) =
        match optional_event(backend.rise_set(jd_midnight, BodyId(0), latitude, longitude))? {
            Some(events) => (events.rise_jd, events.set_jd),
            None => (None, None),
        };
    // Whether a sunset exists at all (before civil-day bounding):
    // distinguishes "sunset falls just past local midnight" from "no
    // sunset today" (polar).
    let sunset_exists = sunset_jd.is_some();

    if sunrise_jd.is_some_and(|jd| jd >= jd_next_midnight) {
        sunrise_jd = None;
    }
    if sunset_jd.is_some_and(|jd| jd >= jd_next_midnight) {
        sunset_jd = None;
    }

    if let (Some(rise), Some(set)) = (sunrise_jd, sunset_jd) {
        if set <= rise {
            // The only set inside the civil day precedes sunrise (the Sun
            // was still up at local midnight): pair sunrise with its actual
            // following sunset. This paired sunset is deliberately NOT
            // re-bounded to the civil day, so on high-latitude transition
            // days it can fall on the next civil date and make day_length
            // exceed 24 h — the correct continuous daylight span here.
            let repaired =
                optional_event(backend.rise_set(rise + 1e-6, BodyId(0), latitude, longitude))?
                    .and_then(|events| events.set_jd)
                    .filter(|paired| *paired > rise);
            sunset_jd = repaired;
        }
    } else if sunrise_jd.is_some() && sunset_jd.is_none() && sunset_exists {
        // Mirror of the case above: a valid sunrise whose following sunset
        // falls just PAST local midnight (nulled by the civil-day bound).
        // Without this a high-latitude day with a real sunset after 00:00
        // returned sunset/day_length/solar_noon = None with neither polar
        // flag set — on a day that is not polar. Recompute the sunset
        // following sunrise.
        if let Some(rise) = sunrise_jd {
            let repaired =
                optional_event(backend.rise_set(rise + 1e-6, BodyId(0), latitude, longitude))?
                    .and_then(|events| events.set_jd)
                    .filter(|paired| *paired > rise);
            sunset_jd = repaired;
        }
    }

    if sunrise_jd.is_none() || sunset_jd.is_none() {
        let (mut is_polar_day, mut is_polar_night) =
            polar_state(jd_midnight + 0.5, latitude, backend).map_err(|cause| {
                KerykeionError::ApplicationWithCause {
                    message:format!("The ephemeris backend failed to evaluate the Sun for {year:04}-{month:02}-{day:02} at latitude {}: {cause}.",latitude),
                    cause:Box::new(cause),
                }
            })?;
        // Polar day/night means the Sun NEVER crosses the horizon, so a
        // polar flag is only valid when BOTH events are absent. On a
        // midnight-sun transition day one event can survive civil-day
        // bounding while the other is nulled; the single-instant noon
        // approximation can still say "polar", producing a
        // self-contradictory model (a polar-day flag beside a real
        // sunset). Clear the flags whenever an event is present.
        if sunrise_jd.is_some() || sunset_jd.is_some() {
            is_polar_day = false;
            is_polar_night = false;
        }
        if sunrise_jd.is_none() && sunset_jd.is_none() && !(is_polar_day || is_polar_night) {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "The ephemeris backend returned no sunrise or sunset for {year:04}-{month:02}-{day:02} \
                 at ({}, {}) and the geometry is not polar; the date or location may be \
                 outside the backend's supported rise/set range.",
                latitude, longitude
            )));
        }
        // The Sun still culminates on a day it never rises: a transit is an
        // hour-angle crossing, not a horizon crossing. Reporting solar noon
        // here is what lets a polar-night caller say when the sky is least
        // dark, which the old midpoint could never do because it had no
        // pair to take a midpoint of.
        let transit_jd =
            optional_event(backend.meridian_transit(jd_midnight, BodyId(0), latitude, longitude))?
                .flatten();
        return Ok(SunEvents {
            sunrise: sunrise_jd.map(julian_day_to_utc).transpose()?,
            sunset: sunset_jd.map(julian_day_to_utc).transpose()?,
            solar_noon: transit_jd.map(julian_day_to_utc).transpose()?,
            day_length: None,
            is_polar_day,
            is_polar_night,
        });
    }

    // Solar noon is the meridian transit, NOT the midpoint of the pair
    // above. The two agree only while the declination is stationary;
    // elsewhere the midpoint lags or leads (measured +21 s at Rome on the
    // equinox, +62 s at Reykjavik in April), and when the pair spans two
    // civil days it lands on the wrong date entirely.
    // Searched from local midnight so it belongs to the requested civil day
    // rather than to the sunrise that may have preceded it.
    let transit_jd =
        optional_event(backend.meridian_transit(jd_midnight, BodyId(0), latitude, longitude))?
            .flatten();

    let sunrise = julian_day_to_utc(sunrise_jd.expect("pair present"))?;
    let sunset = julian_day_to_utc(sunset_jd.expect("pair present"))?;
    let day_length = sunset.signed_duration_since(sunrise);
    let solar_noon = transit_jd.map(julian_day_to_utc).transpose()?;
    Ok(SunEvents {
        sunrise: Some(sunrise),
        sunset: Some(sunset),
        solar_noon,
        day_length: Some(day_length),
        is_polar_day: false,
        is_polar_night: false,
    })
}

// ---------------------------------------------------------------------------
// Twilight
// ---------------------------------------------------------------------------

/// Compute civil, nautical and astronomical dawn/dusk for a civil day.
///
/// Port of `sun_times.compute_twilight_events`. Dawn is the morning
/// crossing (Sun ascending to the depression angle) sought from local
/// midnight within the civil day; dusk is the evening crossing (descending
/// past it) sought from local noon, so the first descent found is the
/// evening one (not a pre-dawn small-hours crossing). Like the paired
/// sunset an evening dusk may fall in the small hours of the next civil
/// date, so its bound runs to the following local noon (rejecting
/// far-future crossings during polar day). Backend failures degrade to
/// `None` per crossing — a missing twilight is normal geometry, never an
/// error.
pub fn compute_twilight_events<B>(
    year: i32,
    month: i32,
    day: i32,
    latitude: f64,
    longitude: f64,
    tz: Tz,
    backend: &B,
) -> Result<TwilightEvents>
where
    B: TwilightService + ?Sized,
{
    compute_twilight_events_with_reader(
        year,
        month,
        day,
        latitude,
        longitude,
        &TimezoneReader::Bundled(tz),
        backend,
    )
}

/// Execute the existing twilight policy through one retained native reader.
/// Civil bounds, backend call/error order and UTC output projection are shared
/// with the public Tz utility. No clock, key lookup or event algorithm is added;
/// coordinates are degrees, seeds are UT Julian days, results UTC instants.
/// Existing calendar/range/backend errors and optional-event recovery propagate.
pub(crate) fn compute_twilight_events_with_reader<B>(
    year: i32,
    month: i32,
    day: i32,
    latitude: f64,
    longitude: f64,
    tz: &TimezoneReader,
    backend: &B,
) -> Result<TwilightEvents>
where
    B: TwilightService + ?Sized,
{
    let (jd_midnight, jd_next_midnight) = civil_day_bounds(year, month, day, tz)?;
    let jd_noon = jd_midnight + 0.5;

    // Morning ascending crossings, within the civil day.
    let dawn = |kind: TwilightKind| -> Result<Option<DateTime<Utc>>> {
        let Some(jd) = optional_event(backend.twilight_crossing(
            jd_midnight,
            kind,
            true,
            latitude,
            longitude,
        ))?
        .flatten() else {
            return Ok(None);
        };
        if jd < jd_next_midnight {
            return julian_day_to_utc(jd).map(Some);
        }
        Ok(None)
    };
    // Evening descending crossings, searched from local noon; the bound
    // runs to the following local noon.
    let dusk = |kind: TwilightKind| -> Result<Option<DateTime<Utc>>> {
        let Some(jd) =
            optional_event(backend.twilight_crossing(jd_noon, kind, false, latitude, longitude))?
                .flatten()
        else {
            return Ok(None);
        };
        if jd < jd_next_midnight + 0.5 {
            return julian_day_to_utc(jd).map(Some);
        }
        Ok(None)
    };
    Ok(TwilightEvents {
        civil_dawn: dawn(TwilightKind::Civil)?,
        civil_dusk: dusk(TwilightKind::Civil)?,
        nautical_dawn: dawn(TwilightKind::Nautical)?,
        nautical_dusk: dusk(TwilightKind::Nautical)?,
        astronomical_dawn: dawn(TwilightKind::Astronomical)?,
        astronomical_dusk: dusk(TwilightKind::Astronomical)?,
    })
}

/// Compute one civil day's Sun events through explicit host services.
/// Latitude/longitude are degrees; the output contains aware UTC instants.
/// Host construction and existing event/geometry failures propagate unchanged.
pub fn sun_events_with_services<B: RiseSetService + EquatorialService + ?Sized>(
    input: SunTimesInput<'_>,
    backend: &B,
    services: &SunTimesServices<'_>,
) -> Result<SunEvents> {
    let SunTimesInput {
        date: [year, month, day],
        latitude,
        longitude,
        timezone: key,
    } = input;
    let zone = TimezoneReader::from_factory_host(key, services.paths)
        .map_err(crate::foundation::time::iso_local::HostPreparationError::into_kerykeion_error)?;
    compute_sun_events_with_reader(year, month, day, latitude, longitude, &zone, backend)
}
/// Compute the existing six twilight crossings through captured services.
/// Missing crossings remain None; host/range and unhandled callback errors
/// preserve their checked carriers. No additional search or backend is selected.
pub fn twilight_events_with_services<B: TwilightService + ?Sized>(
    input: SunTimesInput<'_>,
    backend: &B,
    services: &SunTimesServices<'_>,
) -> Result<TwilightEvents> {
    let SunTimesInput {
        date: [year, month, day],
        latitude,
        longitude,
        timezone: key,
    } = input;
    let zone = TimezoneReader::from_factory_host(key, services.paths)
        .map_err(crate::foundation::time::iso_local::HostPreparationError::into_kerykeion_error)?;
    compute_twilight_events_with_reader(year, month, day, latitude, longitude, &zone, backend)
}
/// Resolve the opening midnight with the existing gap/fold policy and one
/// the shared pure Gregorian conversion. Invalid civil dates or zones fail.
pub fn midnight_with_services(
    year: i32,
    month: i32,
    day: i32,
    key: &str,
    services: &SunTimesServices<'_>,
) -> Result<f64> {
    let zone = TimezoneReader::from_factory_host(key, services.paths)
        .map_err(crate::foundation::time::iso_local::HostPreparationError::into_kerykeion_error)?;
    local_midnight_julian_day(year, month, day, &zone)
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// Factory for sunrise/sunset/solar-noon/day-length at a place and date.
///
/// Source: `SunTimesFactory`. A lightweight, location-only calculation: it
/// queries the backend's rise/set routine directly (with atmospheric
/// refraction) rather than building a full astrological subject, so it is
/// fast and has no geolocation dependency. The result is the apparent
/// (refracted) upper-limb sunrise/sunset, the convention used by civil
/// timekeeping.
///
/// # Example
///
/// ```rust
/// # use kerykeion_core::backend::{EngineId, EquatorialService, RiseSetEvents, RiseSetService, TwilightKind, TwilightService};
/// # use kerykeion_core::configuration::settings::BodyId;
/// # use kerykeion_core::{KerykeionError, Result};
/// # struct Stub;
/// # impl RiseSetService for Stub {
/// #     fn engine(&self) -> EngineId { EngineId::External("example") }
/// #     fn rise_set(&self, _: f64, _: BodyId, _: f64, _: f64) -> Result<RiseSetEvents> {
/// #         Ok(RiseSetEvents { rise_jd: Some(2460822.15), set_jd: Some(2460822.74) })
/// #     }
/// #     fn meridian_transit(&self, _: f64, _: BodyId, _: f64, _: f64) -> Result<Option<f64>> {
/// #         Ok(Some(2460822.44))
/// #     }
/// # }
/// # impl EquatorialService for Stub {
/// #     fn engine(&self) -> EngineId { EngineId::External("example") }
/// #     fn equatorial(&self, _: &kerykeion_core::backend::EquatorialRequest) -> Result<kerykeion_core::backend::EquatorialPosition> {
/// #         Ok(kerykeion_core::backend::EquatorialPosition { right_ascension: 0.0, declination: 20.0 })
/// #     }
/// # }
/// # impl TwilightService for Stub {
/// #     fn engine(&self) -> EngineId { EngineId::External("example") }
/// #     fn twilight_crossing(&self, _: f64, _: TwilightKind, _: bool, _: f64, _: f64) -> Result<Option<f64>> {
/// #         Ok(None)
/// #     }
/// # }
/// use kerykeion_core::sky::sun_times::SunTimesFactory;
///
/// let sun = SunTimesFactory::from_date(2026, 5, 28, 41.9028, 12.4964, "Europe/Rome", &Stub).unwrap();
/// assert!(sun.sunrise.is_some() && sun.sunset.is_some());
/// assert_eq!(sun.date, "2026-05-28");
/// ```
pub struct SunTimesFactory;

impl SunTimesFactory {
    /// Compute sun times for a civil date at a location.
    ///
    /// `year`/`month`/`day` are the Gregorian civil date (1–9999 CE) in
    /// `tz_str`; `latitude`/`longitude` are in degrees (north/east
    /// positive); `tz_str` is the IANA identifier the civil date is
    /// anchored to. The source entry point takes these as keyword-only
    /// arguments; Rust takes them positionally, and the backend is an
    /// explicit injected parameter.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] with the verbatim source
    /// text for an out-of-range latitude/longitude, an unsupported civil date,
    /// or a non-polar backend no-rise/set day. Host timezone construction uses
    /// the existing application wrapper for unknown/malformed/unreadable data;
    /// its selected cause survives until the checked compatibility projection.
    /// There is no bundled database fallback. Exact interpreter frames and the
    /// compatibility DTO's omitted cause fields remain separate limitations.
    pub fn from_date<B>(
        year: i32,
        month: i32,
        day: i32,
        latitude: f64,
        longitude: f64,
        tz_str: &str,
        backend: &B,
    ) -> Result<SunTimes>
    where
        B: RiseSetService + EquatorialService + TwilightService + ?Sized,
    {
        Self::from_date_with_paths(
            SunTimesInput {
                date: [year, month, day],
                latitude,
                longitude,
                timezone: tz_str,
            },
            backend,
            crate::foundation::host_timezone::HostTimezonePaths::from_environment,
        )
    }

    /// Execute the public factory through one retained host reader.
    ///
    /// Coordinates in degrees are checked latitude-first, then longitude. The
    /// host-path service is called once after those checks; factory construction
    /// retains the existing safe-timezone application policy. The selected TZif
    /// reader is shared by the original Sun events and twilight kernels, in that
    /// order, before projecting UTC events into the stored output model. No
    /// longitude LMT substitution, replacement data source or extra backend call
    /// occurs.
    ///
    /// Coordinate, lookup, civil-date and service errors stop at their original
    /// stages. Selected malformed/unreadable data never falls through to later
    /// paths; the checked constructor cause is projected at this typed boundary.
    /// The explicit path service permits owned controls without environment edits.
    pub fn from_date_with_paths<B>(
        input: SunTimesInput<'_>,
        backend: &B,
        paths: impl FnOnce() -> crate::foundation::host_timezone::HostTimezonePaths,
    ) -> Result<SunTimes>
    where
        B: RiseSetService + EquatorialService + TwilightService + ?Sized,
    {
        Self::from_date_using(input, backend, paths)
    }

    /// Build the same public model with one retained host selection.
    /// Coordinate/date validation, events and twilight retain their existing
    /// order, errors and absence rules. No Python object participates in Core.
    pub fn from_date_with_services<B>(
        input: SunTimesInput<'_>,
        backend: &B,
        services: &SunTimesServices<'_>,
    ) -> Result<SunTimes>
    where
        B: RiseSetService + EquatorialService + TwilightService + ?Sized,
    {
        Self::from_date_using(input, backend, || services.paths.clone())
    }

    fn from_date_using<B>(
        input: SunTimesInput<'_>,
        backend: &B,
        paths: impl FnOnce() -> crate::foundation::host_timezone::HostTimezonePaths,
    ) -> Result<SunTimes>
    where
        B: RiseSetService + EquatorialService + TwilightService + ?Sized,
    {
        let SunTimesInput {
            date: [year, month, day],
            latitude,
            longitude,
            timezone: tz_str,
        } = input;
        validate_latitude(latitude)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
        validate_longitude_strict(longitude)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
        let tz = TimezoneReader::from_factory_host(tz_str, &paths()).map_err(
            crate::foundation::time::iso_local::HostPreparationError::into_kerykeion_error,
        )?;
        let events =
            compute_sun_events_with_reader(year, month, day, latitude, longitude, &tz, backend)?;
        let twilight = compute_twilight_events_with_reader(
            year, month, day, latitude, longitude, &tz, backend,
        )?;

        Ok(SunTimes {
            date: format!("{year:04}-{month:02}-{day:02}"),
            timezone: tz_str.to_owned(),
            latitude,
            longitude,
            sunrise: events.sunrise.map(Into::into),
            sunset: events.sunset.map(Into::into),
            solar_noon: events.solar_noon.map(Into::into),
            day_length: events.day_length,
            is_polar_day: events.is_polar_day,
            is_polar_night: events.is_polar_night,
            civil_dawn: twilight.civil_dawn.map(Into::into),
            civil_dusk: twilight.civil_dusk.map(Into::into),
            nautical_dawn: twilight.nautical_dawn.map(Into::into),
            nautical_dusk: twilight.nautical_dusk.map(Into::into),
            astronomical_dawn: twilight.astronomical_dawn.map(Into::into),
            astronomical_dusk: twilight.astronomical_dusk.map(Into::into),
        })
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{EngineId, EquatorialPosition, RiseSetEvents};

    #[test]
    fn public_second_precision_retains_the_selected_fold() {
        let paths = crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
            std::ffi::OsStr::new("/usr/share/zoneinfo"),
        ));
        let clock = localize_clock_with_paths(
            SolarWallClock {
                date: [2026, 10, 25],
                time: [2, 30, 59],
                timezone: "Europe/Rome",
            },
            &paths,
        )
        .unwrap();
        assert_eq!(
            (clock.hour, clock.minute, clock.second, clock.fold),
            (2, 30, 59, true)
        );
        let gap = localize_clock_with_paths(
            SolarWallClock {
                date: [2026, 3, 29],
                time: [2, 30, 59],
                timezone: "Europe/Rome",
            },
            &paths,
        )
        .unwrap_err();
        assert!(
            gap.to_string()
                .starts_with("Non-existent local time 2026-03-29 02:30:59")
        );
    }

    /// The shared host reader keeps the timing family's ordinary gap/fold and
    /// midnight rules, including historical zone offsets without observer LMT.
    /// Files are removed after admission, proving each conversion uses its owner.
    #[test]
    fn host_reader_keeps_factory_wall_midnight_and_historical_policies() {
        struct Files(std::path::PathBuf);
        impl Drop for Files {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let files = Files(std::env::temp_dir().join(format!(
            "kerykeion-solar-reader-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        )));
        std::fs::create_dir_all(files.0.join("Scope")).unwrap();
        for (key, original) in [
            ("Rome", "Europe/Rome"),
            ("Santiago", "America/Santiago"),
            ("Havana", "America/Havana"),
        ] {
            std::fs::copy(
                std::path::Path::new("/usr/share/zoneinfo").join(original),
                files.0.join("Scope").join(key),
            )
            .unwrap();
        }
        let paths = crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
            files.0.as_os_str(),
        ));
        let rome = TimezoneReader::from_factory_host("Scope/Rome", &paths).unwrap();
        let santiago = TimezoneReader::from_factory_host("Scope/Santiago", &paths).unwrap();
        let havana = TimezoneReader::from_factory_host("Scope/Havana", &paths).unwrap();
        for key in ["Rome", "Santiago", "Havana"] {
            std::fs::remove_file(files.0.join("Scope").join(key)).unwrap();
        }
        let fold = localize_factory_moment_with_reader(2026, 10, 25, 2, 30, &rome).unwrap();
        assert_eq!(fold.to_rfc3339(), "2026-10-25T01:30:00+00:00");
        let gap = localize_factory_moment_with_reader(2026, 3, 29, 2, 30, &rome).unwrap_err();
        assert!(
            gap.to_string()
                .starts_with("Non-existent local time 2026-03-29 02:30:00")
        );
        let historic = localize_factory_moment_with_reader(1880, 1, 1, 12, 0, &rome).unwrap();
        assert_eq!(historic.to_rfc3339(), "1880-01-01T11:10:04+00:00");
        assert_eq!(
            rome.local(historic).unwrap().offset().local_minus_utc(),
            2996
        );
        for (zone, date, expected) in [
            (&santiago, (2026, 9, 6), "2026-09-06T04:00:00+00:00"),
            // Exercise an established fold, independent of revised 2026 rules.
            (&havana, (2025, 11, 2), "2025-11-02T05:00:00+00:00"),
        ] {
            let midnight = NaiveDate::from_ymd_opt(date.0, date.1, date.2)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap();
            let start = resolve_civil_day_start_with_reader(midnight, zone).unwrap();
            assert_eq!(start.with_timezone(&Utc).to_rfc3339(), expected);
        }
    }

    /// Scripted ephemeris stub: fixed rise/set/transit answers plus a
    /// fixed solar declination for the polar discriminator.
    struct Scripted {
        rise_jd: Option<f64>,
        set_jd: Option<f64>,
        /// Answer of the *repair* lookup (`rise + 1e-6`): when set, any
        /// search strictly after `repair_after` returns `repair_set`.
        repair_after: f64,
        repair_set: Option<f64>,
        transit_jd: Option<f64>,
        declination: f64,
        twilight_jd: Option<f64>,
        fail_rise_set: bool,
        fail_equatorial: bool,
    }

    impl Scripted {
        fn day(rise: f64, set: f64, transit: f64, declination: f64) -> Self {
            Self {
                rise_jd: Some(rise),
                set_jd: Some(set),
                repair_after: f64::INFINITY,
                repair_set: None,
                transit_jd: Some(transit),
                declination,
                twilight_jd: None,
                fail_rise_set: false,
                fail_equatorial: false,
            }
        }
    }

    impl RiseSetService for Scripted {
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
            if self.fail_rise_set {
                return Err(KerykeionError::BackendFailure("stub outage".to_owned()));
            }
            if julian_day > self.repair_after {
                return Ok(RiseSetEvents {
                    rise_jd: None,
                    set_jd: self.repair_set,
                });
            }
            Ok(RiseSetEvents {
                rise_jd: self.rise_jd,
                set_jd: self.set_jd,
            })
        }

        fn meridian_transit(
            &self,
            _julian_day: f64,
            _body: BodyId,
            _latitude: f64,
            _longitude: f64,
        ) -> Result<Option<f64>> {
            Ok(self.transit_jd)
        }
    }

    impl EquatorialService for Scripted {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn equatorial(&self, _request: &EquatorialRequest) -> Result<EquatorialPosition> {
            if self.fail_equatorial {
                return Err(KerykeionError::BackendFailure("stub outage".to_owned()));
            }
            Ok(EquatorialPosition {
                right_ascension: 0.0,
                declination: self.declination,
            })
        }
    }

    impl TwilightService for Scripted {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn twilight_crossing(
            &self,
            _julian_day: f64,
            _kind: TwilightKind,
            _rising: bool,
            _latitude: f64,
            _longitude: f64,
        ) -> Result<Option<f64>> {
            Ok(self.twilight_jd)
        }
    }

    fn rome() -> Tz {
        "Europe/Rome".parse().unwrap()
    }

    #[test]
    fn ordinary_day_pairs_and_day_length() {
        // jd_midnight for Rome 2026-05-28 is ~2460821.9; scripted events
        // sit inside the civil day.
        let stub = Scripted::day(2460822.15, 2460822.74, 2460822.44, 21.0);
        let events = compute_sun_events(2026, 5, 28, 41.9028, 12.4964, rome(), &stub).unwrap();
        assert!(!events.is_polar_day && !events.is_polar_night);
        let sunrise = events.sunrise.unwrap();
        let sunset = events.sunset.unwrap();
        assert!(sunset > sunrise);
        assert_eq!(
            events.day_length.unwrap(),
            sunset.signed_duration_since(sunrise)
        );
        assert_eq!(
            events.solar_noon.unwrap().to_rfc3339(),
            crate::sky::void_of_course::julian_day_to_utc(2460822.44)
                .unwrap()
                .to_rfc3339()
        );
    }

    #[test]
    fn set_before_rise_repairs_with_following_sunset() {
        // Midnight-sun transition shape: the only set after local midnight
        // precedes the sunrise; the repair lookup past sunrise finds the
        // real following sunset (deliberately unbounded: next civil date).
        let tz: Tz = "Europe/Oslo".parse().unwrap();
        let (jd_midnight, _) = civil_day_bounds(2026, 6, 21, tz).unwrap();
        let rise = jd_midnight + 0.2;
        let mut stub = Scripted::day(rise, jd_midnight + 0.1, jd_midnight + 0.5, 23.4);
        stub.repair_after = rise;
        stub.repair_set = Some(jd_midnight + 1.1);
        let events = compute_sun_events(2026, 6, 21, 69.6, 18.9, tz, &stub).unwrap();
        let sunset = events.sunset.unwrap();
        assert!(sunset > events.sunrise.unwrap());
        assert!(events.day_length.unwrap().num_hours() > 20);
        assert!(!events.is_polar_day && !events.is_polar_night);
    }

    #[test]
    fn sunrise_with_bounded_away_sunset_repairs_past_midnight() {
        // Valid sunrise whose following sunset falls just past local
        // midnight: the bound nulled it, but the backend did produce one
        // (`sunset_exists`), so it is re-searched past sunrise.
        let tz: Tz = "Europe/Oslo".parse().unwrap();
        let (jd_midnight, jd_next_midnight) = civil_day_bounds(2026, 6, 21, tz).unwrap();
        let rise = jd_midnight + 0.2;
        let past_bound_set = jd_next_midnight + 0.3;
        let mut stub = Scripted::day(rise, past_bound_set, jd_midnight + 0.7, 23.4);
        stub.repair_after = rise;
        stub.repair_set = Some(past_bound_set);
        let events = compute_sun_events(2026, 6, 21, 69.6, 18.9, tz, &stub).unwrap();
        assert_eq!(
            events.sunset.unwrap().to_rfc3339(),
            crate::sky::void_of_course::julian_day_to_utc(past_bound_set)
                .unwrap()
                .to_rfc3339()
        );
        assert!(!events.is_polar_day && !events.is_polar_night);
    }

    #[test]
    fn polar_day_flags_and_transit_without_pair() {
        let stub = Scripted {
            rise_jd: None,
            set_jd: None,
            repair_after: f64::INFINITY,
            repair_set: None,
            transit_jd: Some(2460900.5),
            // June declination at 78° N: circumpolar above the horizon.
            declination: 23.4,
            twilight_jd: None,
            fail_rise_set: false,
            fail_equatorial: false,
        };
        let tz: Tz = "Arctic/Longyearbyen".parse().unwrap();
        let events = compute_sun_events(2026, 6, 21, 78.22, 15.63, tz, &stub).unwrap();
        assert!(events.is_polar_day && !events.is_polar_night);
        assert!(events.sunrise.is_none() && events.sunset.is_none());
        assert!(events.day_length.is_none());
        assert!(events.solar_noon.is_some());
    }

    #[test]
    fn polar_night_flags() {
        let stub = Scripted {
            rise_jd: None,
            set_jd: None,
            repair_after: f64::INFINITY,
            repair_set: None,
            transit_jd: Some(2460700.5),
            // December declination at 78° N: circumpolar below.
            declination: -23.4,
            twilight_jd: None,
            fail_rise_set: false,
            fail_equatorial: false,
        };
        let tz: Tz = "Arctic/Longyearbyen".parse().unwrap();
        let events = compute_sun_events(2026, 12, 21, 78.22, 15.63, tz, &stub).unwrap();
        assert!(!events.is_polar_day && events.is_polar_night);
        assert!(events.solar_noon.is_some());
    }

    #[test]
    fn single_event_clears_spurious_polar_flag() {
        // Transition day: sunrise present, sunset absent, but the noon
        // declination still reads "polar" — the flag must clear rather
        // than contradict the real event.
        let tz: Tz = "Arctic/Longyearbyen".parse().unwrap();
        let (jd_midnight, _) = civil_day_bounds(2026, 5, 18, tz).unwrap();
        let stub = Scripted {
            rise_jd: Some(jd_midnight + 0.2),
            set_jd: None,
            repair_after: f64::INFINITY,
            repair_set: None,
            transit_jd: Some(jd_midnight + 0.5),
            declination: 23.4,
            twilight_jd: None,
            fail_rise_set: false,
            fail_equatorial: false,
        };
        let events = compute_sun_events(2026, 5, 18, 78.22, 15.63, tz, &stub).unwrap();
        assert!(events.sunrise.is_some() && events.sunset.is_none());
        assert!(!events.is_polar_day && !events.is_polar_night);
        assert!(events.solar_noon.is_some());
        assert!(events.day_length.is_none());
    }

    #[test]
    fn non_polar_void_is_an_error() {
        // No events and an equatorial declination that crosses the horizon:
        // neither polar flag can be set, so the day is a backend-coverage
        // failure, not a polar day.
        let stub = Scripted {
            rise_jd: None,
            set_jd: None,
            repair_after: f64::INFINITY,
            repair_set: None,
            transit_jd: None,
            declination: 10.0,
            twilight_jd: None,
            fail_rise_set: false,
            fail_equatorial: false,
        };
        let err = compute_sun_events(2026, 5, 28, 41.9028, 12.4964, rome(), &stub).unwrap_err();
        assert!(
            err.to_string().contains(
                "returned no sunrise or sunset for 2026-05-28 at (41.9028, 12.4964) and the geometry is not polar"
            ),
            "{err}"
        );
    }

    #[test]
    fn backend_outage_degrades_then_polar_decides() {
        // A failed rise/set lookup degrades to an absent pair; the June
        // declination at 78° N still classifies polar day.
        let stub = Scripted {
            rise_jd: None,
            set_jd: None,
            repair_after: f64::INFINITY,
            repair_set: None,
            transit_jd: Some(2460900.5),
            declination: 23.4,
            twilight_jd: None,
            fail_rise_set: true,
            fail_equatorial: false,
        };
        let tz: Tz = "Arctic/Longyearbyen".parse().unwrap();
        let events = compute_sun_events(2026, 6, 21, 78.22, 15.63, tz, &stub).unwrap();
        assert!(events.is_polar_day);
    }

    #[test]
    fn failed_declination_read_is_an_error() {
        let stub = Scripted {
            rise_jd: None,
            set_jd: None,
            repair_after: f64::INFINITY,
            repair_set: None,
            transit_jd: None,
            declination: 0.0,
            twilight_jd: None,
            fail_rise_set: false,
            fail_equatorial: true,
        };
        let err = compute_sun_events(2026, 6, 21, 78.22, 15.63, rome(), &stub).unwrap_err();
        assert!(
            err.to_string()
                .contains("failed to evaluate the Sun for 2026-06-21 at latitude 78.22"),
            "{err}"
        );
    }

    #[test]
    fn polar_discriminator_geometry() {
        // cos(H) < −1 → polar day; > +1 → polar night; inside → neither.
        // jd_noon is irrelevant to the stub (fixed declination).
        let day = Scripted::day(0.0, 0.0, 0.0, 23.4);
        let (is_day, is_night) = polar_state(0.0, 78.0, &day).unwrap();
        assert!(is_day && !is_night);
        let night = Scripted::day(0.0, 0.0, 0.0, -23.4);
        let (is_day, is_night) = polar_state(0.0, 78.0, &night).unwrap();
        assert!(!is_day && is_night);
        let mid = Scripted::day(0.0, 0.0, 0.0, 10.0);
        let (is_day, is_night) = polar_state(0.0, 41.9, &mid).unwrap();
        assert!(!is_day && !is_night);
    }

    #[test]
    fn pole_branch_uses_declination_sign() {
        // Exactly at a pole the Sun's altitude equals its declination all
        // day: at the North Pole +10° is polar day even though
        // cos(lat)·cos(decl) vanishes ...
        let stub = Scripted::day(0.0, 0.0, 0.0, 10.0);
        let (is_day, is_night) = polar_state(0.0, 90.0, &stub).unwrap();
        assert!(is_day && !is_night);
        // ... and −0.5° sits above the −0.833° apparent-horizon threshold:
        // still a 24 h-visible Sun, not polar night.
        let stub = Scripted::day(0.0, 0.0, 0.0, -0.5);
        let (is_day, is_night) = polar_state(0.0, 90.0, &stub).unwrap();
        assert!(is_day && !is_night);
        // At the South Pole the sign flips: −10° declination is polar day,
        // +10° is polar night.
        let stub = Scripted::day(0.0, 0.0, 0.0, -10.0);
        let (is_day, is_night) = polar_state(0.0, -90.0, &stub).unwrap();
        assert!(is_day && !is_night);
        let stub = Scripted::day(0.0, 0.0, 0.0, 10.0);
        let (is_day, is_night) = polar_state(0.0, -90.0, &stub).unwrap();
        assert!(!is_day && is_night);
    }

    #[test]
    fn twilight_bounds_dawn_inside_dusk_to_next_noon() {
        struct Fixed {
            dawn: f64,
            dusk: f64,
        }
        impl TwilightService for Fixed {
            fn engine(&self) -> EngineId {
                EngineId::Swiss
            }

            fn twilight_crossing(
                &self,
                _julian_day: f64,
                _kind: TwilightKind,
                rising: bool,
                _latitude: f64,
                _longitude: f64,
            ) -> Result<Option<f64>> {
                Ok(Some(if rising { self.dawn } else { self.dusk }))
            }
        }
        impl RiseSetService for Fixed {
            fn engine(&self) -> EngineId {
                EngineId::Swiss
            }

            fn rise_set(
                &self,
                _julian_day: f64,
                _body: BodyId,
                _latitude: f64,
                _longitude: f64,
            ) -> Result<RiseSetEvents> {
                Ok(RiseSetEvents {
                    rise_jd: None,
                    set_jd: None,
                })
            }

            fn meridian_transit(
                &self,
                _julian_day: f64,
                _body: BodyId,
                _latitude: f64,
                _longitude: f64,
            ) -> Result<Option<f64>> {
                Ok(None)
            }
        }
        impl EquatorialService for Fixed {
            fn engine(&self) -> EngineId {
                EngineId::Swiss
            }

            fn equatorial(&self, _request: &EquatorialRequest) -> Result<EquatorialPosition> {
                Ok(EquatorialPosition {
                    right_ascension: 0.0,
                    declination: 0.0,
                })
            }
        }
        // Dawn inside the civil day is kept; a dawn past the next
        // midnight is dropped. Dusk searched from local noon may land in
        // the next civil date's small hours (kept); a far-future polar
        // crossing is dropped.
        let (jd_midnight, _) = civil_day_bounds(2026, 5, 28, rome()).unwrap();
        let backend = Fixed {
            dawn: jd_midnight + 0.2,
            dusk: jd_midnight + 1.2,
        };
        let twilight =
            compute_twilight_events(2026, 5, 28, 41.9028, 12.4964, rome(), &backend).unwrap();
        assert!(twilight.civil_dawn.is_some());
        assert!(twilight.civil_dusk.is_some());

        let backend = Fixed {
            dawn: jd_midnight + 1.5,
            dusk: jd_midnight + 2.5,
        };
        let twilight =
            compute_twilight_events(2026, 5, 28, 41.9028, 12.4964, rome(), &backend).unwrap();
        assert!(twilight.civil_dawn.is_none());
        assert!(twilight.civil_dusk.is_none());
    }

    #[test]
    fn factory_validates_coordinates_verbatim() {
        let stub = Scripted::day(0.0, 0.0, 0.0, 0.0);
        let err =
            SunTimesFactory::from_date(2026, 5, 28, 91.0, 12.5, "Europe/Rome", &stub).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Latitude 91 is out of range; it must be between -90 and 90 degrees."
        );
        let err =
            SunTimesFactory::from_date(2026, 5, 28, 41.9, 200.0, "Europe/Rome", &stub).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Longitude 200 is out of range; it must be between -180 and 180 degrees."
        );
        let err =
            SunTimesFactory::from_date(2026, 5, 28, 41.9, 12.5, "Not/AZone", &stub).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Unknown timezone: 'Not/AZone'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York')."
        );
    }

    #[test]
    fn user_clock_gap_is_an_error_fold_takes_smaller_offset() {
        // Rome springs forward on 2026-03-29: 02:30 never occurs.
        let err = localize_factory_moment(2026, 3, 29, 2, 30, "Europe/Rome").unwrap_err();
        assert_eq!(
            err.to_string(),
            "Non-existent local time 2026-03-29 02:30:00 in timezone 'Europe/Rome': it falls inside a DST spring-forward gap, so that wall-clock reading never occurs."
        );
        // Rome falls back on 2026-10-25: 02:30 happens twice; the
        // standard-time (smaller, +01:00) reading wins → 01:30 UTC.
        let utc = localize_factory_moment(2026, 10, 25, 2, 30, "Europe/Rome").unwrap();
        assert_eq!(utc.to_rfc3339(), "2026-10-25T01:30:00+00:00");
    }

    #[test]
    fn civil_day_start_gap_resolves_past_gap() {
        // Santiago springs forward at 2026-09-06 00:00: the day opens past
        // the gap (04:00 UTC, the instant the source maps to).
        let tz: Tz = "America/Santiago".parse().unwrap();
        let naive = NaiveDate::from_ymd_opt(2026, 9, 6)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();
        let start = resolve_civil_day_start(naive, tz).unwrap();
        assert_eq!(
            start.with_timezone(&Utc).to_rfc3339(),
            "2026-09-06T04:00:00+00:00"
        );
    }

    #[test]
    fn civil_day_start_fold_takes_smaller_offset() {
        // Havana falls back at 2026-11-01 00:00: the sun-times rule opens
        // the day at the SECOND midnight (05:00 UTC) — an hour later than
        // the moon-phase overview's first-occurrence rule by construction.
        let tz: Tz = "America/Havana".parse().unwrap();
        let naive = NaiveDate::from_ymd_opt(2026, 11, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();
        let start = resolve_civil_day_start(naive, tz).unwrap();
        assert_eq!(
            start.with_timezone(&Utc).to_rfc3339(),
            "2026-11-01T05:00:00+00:00"
        );
    }

    #[test]
    fn range_edge_names_offset_direction() {
        // 0001-01-01 in a zone east of UTC cannot resolve to a UTC
        // instant inside the representable range.
        let err = localize_factory_moment(1, 1, 1, 0, 0, "Australia/Sydney").unwrap_err();
        assert!(err.to_string().contains("east-of-UTC"), "{err}");
        assert!(err.to_string().contains("1-9999 CE"), "{err}");
    }

    #[test]
    fn invalid_components_use_interpreter_tails() {
        let err = localize_factory_moment(2026, 2, 30, 0, 0, "Europe/Rome").unwrap_err();
        assert_eq!(
            err.to_string(),
            "Invalid or unsupported date/time (2026-02-30 00:00): day 30 must be in range 1..28 for month 2 in year 2026. Supported civil years are 1-9999 CE."
        );
    }

    #[test]
    fn day_length_serializes_as_iso_duration() {
        let stub = Scripted::day(2460822.15, 2460822.74, 2460822.44, 21.0);
        let sun = SunTimesFactory::from_date(2026, 5, 28, 41.9028, 12.4964, "Europe/Rome", &stub)
            .unwrap();
        let json = serde_json::to_value(&sun).unwrap();
        // Pin shape: ISO-8601 duration string, not total seconds.
        let text = json["day_length"].as_str().unwrap();
        assert!(text.starts_with("PT"), "{text}");
        let back: SunTimes = serde_json::from_value(json).unwrap();
        assert_eq!(back, sun);
        // Plain seconds stay accepted on input, as the pin coerces them.
        let seconds = (sun.sunset.unwrap().to_utc().expect("generated UTC instant")
            - sun
                .sunrise
                .unwrap()
                .to_utc()
                .expect("generated UTC instant"))
        .as_seconds_f64();
        let mut numeric = serde_json::to_value(&sun).unwrap();
        numeric["day_length"] = serde_json::json!(seconds);
        let from_numeric: SunTimes = serde_json::from_value(numeric).unwrap();
        assert_eq!(from_numeric.day_length, sun.day_length);
    }

    /// The public factory must use one selected host reader for both event
    /// families, even if a backend callback replaces the selected path.
    #[test]
    fn factory_retains_one_owned_host_reader_for_events_and_twilight() {
        let fixture = FactoryZone::new("Etc/GMT-2", "Etc/UTC");
        let backend = FactoryHostProbe::new(Some(fixture.file.clone()));
        let calls = std::cell::Cell::new(0);
        let result = SunTimesFactory::from_date_with_paths(
            SunTimesInput {
                date: [2026, 5, 28],
                latitude: 41.9,
                longitude: 12.5,
                timezone: "Etc/UTC",
            },
            &backend,
            || {
                calls.set(calls.get() + 1);
                fixture.paths()
            },
        )
        .unwrap();
        let opening = julian_day_from_utc(2026, 5, 27, 22, 0, 0, 0);
        let trace = backend.calls.borrow();
        assert_eq!(trace[0], ("rise", opening));
        assert_eq!(
            trace.as_slice(),
            [
                ("rise", opening),
                ("transit", opening),
                ("civil dawn", opening),
                ("civil dusk", opening + 0.5),
                ("nautical dawn", opening),
                ("nautical dusk", opening + 0.5),
                ("astronomical dawn", opening),
                ("astronomical dusk", opening + 0.5),
            ]
        );
        assert_eq!(calls.get(), 1);
        assert_eq!(
            std::fs::read(&fixture.file).unwrap(),
            b"changed after sunrise lookup"
        );
        assert_eq!(result.date, "2026-05-28");
        assert_eq!(result.timezone, "Etc/UTC");
        assert_eq!((result.latitude, result.longitude), (41.9, 12.5));
        assert_eq!(
            result.sunrise,
            Some(julian_day_to_utc(opening + 0.25).unwrap().into())
        );
        assert_eq!(
            result.sunset,
            Some(julian_day_to_utc(opening + 0.75).unwrap().into())
        );
        assert_eq!(
            result.solar_noon,
            Some(julian_day_to_utc(opening + 0.5).unwrap().into())
        );
        assert_eq!(result.day_length, Some(chrono::Duration::hours(12)));
        for value in [
            result.civil_dawn,
            result.nautical_dawn,
            result.astronomical_dawn,
        ] {
            assert_eq!(
                value,
                Some(julian_day_to_utc(opening + 0.125).unwrap().into())
            );
        }
        for value in [
            result.civil_dusk,
            result.nautical_dusk,
            result.astronomical_dusk,
        ] {
            assert_eq!(
                value,
                Some(julian_day_to_utc(opening + 0.625).unwrap().into())
            );
        }
    }

    /// Coordinate validation precedes lookup; lookup precedes civil-date and
    /// backend work. A malformed selected file cannot try a later directory.
    #[test]
    fn factory_host_lookup_preserves_validation_and_service_order() {
        let fixture = FactoryZone::new("Etc/UTC", "Etc/UTC");
        let backend = FactoryHostProbe::new(None);
        let calls = std::cell::Cell::new(0);
        for (lat, lng, expected) in [
            (
                91.0,
                200.0,
                "Latitude 91 is out of range; it must be between -90 and 90 degrees.",
            ),
            (
                41.9,
                200.0,
                "Longitude 200 is out of range; it must be between -180 and 180 degrees.",
            ),
        ] {
            let error = SunTimesFactory::from_date_with_paths(
                SunTimesInput {
                    date: [0, 13, 0],
                    latitude: lat,
                    longitude: lng,
                    timezone: "Missing/Zone",
                },
                &backend,
                || {
                    calls.set(calls.get() + 1);
                    fixture.paths()
                },
            )
            .unwrap_err();
            assert_eq!(error.to_string(), expected);
            assert_eq!(calls.get(), 0);
        }
        let empty = crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
            std::ffi::OsStr::new(""),
        ));
        let error = SunTimesFactory::from_date_with_paths(
            SunTimesInput {
                date: [0, 13, 0],
                latitude: 41.9,
                longitude: 12.5,
                timezone: "Etc/UTC",
            },
            &backend,
            || {
                calls.set(calls.get() + 1);
                empty
            },
        )
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Unknown timezone: 'Etc/UTC'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York')."
        );
        assert_eq!(calls.get(), 1);
        assert!(backend.calls.borrow().is_empty());

        let error = SunTimesFactory::from_date_with_paths(
            SunTimesInput {
                date: [0, 13, 0],
                latitude: 41.9,
                longitude: 12.5,
                timezone: "Etc/UTC",
            },
            &backend,
            || fixture.paths(),
        )
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Invalid or unsupported date (0000-13-00): year must be in 1..9999, not 0. Supported civil years are 1-9999 CE."
        );
        assert!(backend.calls.borrow().is_empty());

        let later = FactoryZone::new("Etc/UTC", "Etc/UTC");
        std::fs::write(&fixture.file, b"invalid selected TZif").unwrap();
        let mut paths = fixture.paths();
        paths.directories.push(later.directory.clone());
        let error = SunTimesFactory::from_date_with_paths(
            SunTimesInput {
                date: [2026, 5, 28],
                latitude: 41.9,
                longitude: 12.5,
                timezone: "Etc/UTC",
            },
            &backend,
            || paths,
        )
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Unknown timezone: 'Etc/UTC'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York')."
        );
        assert!(backend.calls.borrow().is_empty());
    }

    /// The public by-key localizer must use selected host rules for ordinary,
    /// folded and nonexistent user walls, retaining the existing smaller fold.
    #[test]
    fn by_key_localizer_uses_owned_host_rules_and_existing_fold_gap_policy() {
        let fixed = FactoryZone::new("Etc/GMT-2", "Etc/UTC");
        let calls = std::cell::Cell::new(0);
        let actual = localize_factory_moment_with_paths(2026, 5, 28, 11, 30, "Etc/UTC", || {
            calls.set(calls.get() + 1);
            fixed.paths()
        })
        .unwrap();
        assert_eq!(actual.to_rfc3339(), "2026-05-28T09:30:00+00:00");
        assert_eq!(calls.get(), 1);

        let rome = FactoryZone::new("Europe/Rome", "Local/Wall");
        let fold = localize_factory_moment_with_paths(2026, 10, 25, 2, 30, "Local/Wall", || {
            calls.set(calls.get() + 1);
            rome.paths()
        })
        .unwrap();
        assert_eq!(fold.to_rfc3339(), "2026-10-25T01:30:00+00:00");
        let gap = localize_factory_moment_with_paths(2026, 3, 29, 2, 30, "Local/Wall", || {
            calls.set(calls.get() + 1);
            rome.paths()
        })
        .unwrap_err();
        assert_eq!(
            gap.to_string(),
            "Non-existent local time 2026-03-29 02:30:00 in timezone 'Local/Wall': it falls inside a DST spring-forward gap, so that wall-clock reading never occurs."
        );
        assert_eq!(calls.get(), 3);
    }

    /// Component validation is lazy with respect to paths and lookup. For a
    /// valid wall, empty or corrupt selected data uses the shared safe wrapper.
    #[test]
    fn by_key_localizer_checks_wall_before_paths_and_never_falls_back() {
        let fixture = FactoryZone::new("Etc/UTC", "Etc/UTC");
        let calls = std::cell::Cell::new(0);
        std::fs::write(&fixture.file, b"invalid selected TZif").unwrap();
        let invalid = localize_factory_moment_with_paths(0, 13, 0, 24, 60, "Missing/Zone", || {
            calls.set(calls.get() + 1);
            fixture.paths()
        })
        .unwrap_err();
        assert_eq!(
            invalid.to_string(),
            "Invalid or unsupported date/time (0000-13-00 24:60): year must be in 1..9999, not 0. Supported civil years are 1-9999 CE."
        );
        assert_eq!(calls.get(), 0);

        let empty = crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
            std::ffi::OsStr::new(""),
        ));
        let error = localize_factory_moment_with_paths(2026, 5, 28, 11, 30, "Etc/UTC", || empty)
            .unwrap_err();
        let message = "Unknown timezone: 'Etc/UTC'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York').";
        assert_eq!(error, KerykeionError::ApplicationError(message.into()));
        let later = FactoryZone::new("Etc/UTC", "Etc/UTC");
        let mut paths = fixture.paths();
        paths.directories.push(later.directory.clone());
        let error = localize_factory_moment_with_paths(2026, 5, 28, 11, 30, "Etc/UTC", || paths)
            .unwrap_err();
        assert_eq!(error, KerykeionError::ApplicationError(message.into()));
    }

    /// Synthetic service observer. Answers are relative to the received seed,
    /// so a bundled-zone fallback cannot hide behind a fixed reference event.
    struct FactoryHostProbe {
        calls: std::cell::RefCell<Vec<(&'static str, f64)>>,
        replace_after_rise: Option<std::path::PathBuf>,
    }
    impl FactoryHostProbe {
        fn new(replace_after_rise: Option<std::path::PathBuf>) -> Self {
            Self {
                calls: std::cell::RefCell::new(Vec::new()),
                replace_after_rise,
            }
        }
    }
    impl RiseSetService for FactoryHostProbe {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }
        fn rise_set(&self, jd: f64, body: BodyId, lat: f64, lng: f64) -> Result<RiseSetEvents> {
            assert_eq!(body, BodyId(0));
            assert_eq!((lat, lng), (41.9, 12.5));
            self.calls.borrow_mut().push(("rise", jd));
            if let Some(path) = &self.replace_after_rise {
                std::fs::write(path, b"changed after sunrise lookup").unwrap();
            }
            Ok(RiseSetEvents {
                rise_jd: Some(jd + 0.25),
                set_jd: Some(jd + 0.75),
            })
        }
        fn meridian_transit(
            &self,
            jd: f64,
            body: BodyId,
            lat: f64,
            lng: f64,
        ) -> Result<Option<f64>> {
            assert_eq!(body, BodyId(0));
            assert_eq!((lat, lng), (41.9, 12.5));
            self.calls.borrow_mut().push(("transit", jd));
            Ok(Some(jd + 0.5))
        }
    }
    impl EquatorialService for FactoryHostProbe {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }
        fn equatorial(&self, _: &EquatorialRequest) -> Result<EquatorialPosition> {
            panic!("a complete synthetic rise/set pair must not query polar geometry")
        }
    }
    impl TwilightService for FactoryHostProbe {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }
        fn twilight_crossing(
            &self,
            jd: f64,
            kind: TwilightKind,
            rising: bool,
            lat: f64,
            lng: f64,
        ) -> Result<Option<f64>> {
            assert_eq!((lat, lng), (41.9, 12.5));
            let label = match (kind, rising) {
                (TwilightKind::Civil, true) => "civil dawn",
                (TwilightKind::Civil, false) => "civil dusk",
                (TwilightKind::Nautical, true) => "nautical dawn",
                (TwilightKind::Nautical, false) => "nautical dusk",
                (TwilightKind::Astronomical, true) => "astronomical dawn",
                (TwilightKind::Astronomical, false) => "astronomical dusk",
            };
            self.calls.borrow_mut().push((label, jd));
            Ok(Some(jd + 0.125))
        }
    }

    /// Isolated real TZif bytes under an owned key, with no environment edits.
    struct FactoryZone {
        directory: std::path::PathBuf,
        file: std::path::PathBuf,
    }
    impl FactoryZone {
        fn new(source: &str, key: &str) -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let directory = std::env::temp_dir().join(format!(
                "kerykeion-suntimes-zone-{}-{stamp}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let file = directory.join(key);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::copy(
                std::path::Path::new("/usr/share/zoneinfo").join(source),
                &file,
            )
            .unwrap();
            Self { directory, file }
        }
        fn paths(&self) -> crate::foundation::host_timezone::HostTimezonePaths {
            crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
                self.directory.as_os_str(),
            ))
        }
    }
    impl Drop for FactoryZone {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.directory);
        }
    }
}

#[cfg(test)]
mod stored_datetime_admission {
    use super::SunTimes;
    use serde_json::{Value, json};

    const FIELDS: [&str; 9] = [
        "sunrise",
        "sunset",
        "solar_noon",
        "civil_dawn",
        "civil_dusk",
        "nautical_dawn",
        "nautical_dusk",
        "astronomical_dawn",
        "astronomical_dusk",
    ];

    fn document() -> Value {
        json!({"date":"stored date", "timezone":"stored zone",
            "latitude":0.0, "longitude":0.0})
    }

    #[test]
    fn stored_datetime_strings_preserve_awareness_and_original_offset() {
        for (raw, expected) in [
            ("2000-01-01T06:00:00", "2000-01-01T06:00:00"),
            ("2000-01-01T06:00:00+05:45", "2000-01-01T06:00:00+05:45"),
            ("2000-01-01T06:00:00-03:30", "2000-01-01T06:00:00-03:30"),
            ("2000-01-01T06:00:00.123456", "2000-01-01T06:00:00.123456"),
            ("2000-01-01T06:00:00+00:00", "2000-01-01T06:00:00Z"),
        ] {
            let mut raw_model = document();
            for field in FIELDS {
                raw_model[field] = json!(raw);
            }
            let model: SunTimes =
                serde_json::from_value(raw_model).unwrap_or_else(|error| panic!("{raw}: {error}"));
            let serialized = serde_json::to_value(&model).unwrap();
            for field in FIELDS {
                assert_eq!(serialized[field], expected, "{field}: {raw}");
            }
            let restored: SunTimes = serde_json::from_value(serialized).unwrap();
            assert_eq!(restored, model);
        }
    }

    #[test]
    fn stored_datetime_date_and_epoch_inputs_use_the_existing_model_domain() {
        for (raw, expected) in [
            (json!("2000-01-01"), "2000-01-01T00:00:00"),
            (json!(0), "1970-01-01T00:00:00Z"),
            (json!(-1), "1969-12-31T23:59:59Z"),
            (json!(0.25), "1970-01-01T00:00:00.250000Z"),
            (json!("946684800"), "2000-01-01T00:00:00Z"),
        ] {
            let mut raw_model = document();
            for field in FIELDS {
                raw_model[field] = raw.clone();
            }
            let model: SunTimes =
                serde_json::from_value(raw_model).unwrap_or_else(|error| panic!("{raw}: {error}"));
            let serialized = serde_json::to_value(&model).unwrap();
            for field in FIELDS {
                assert_eq!(serialized[field], expected, "{field}: {raw}");
            }
            let restored: SunTimes = serde_json::from_value(serialized).unwrap();
            assert_eq!(restored, model);
        }
    }

    #[test]
    fn stored_datetime_admission_retains_required_default_null_and_invalid_fields() {
        for field in FIELDS {
            {
                let mut input = document();
                input[field] = Value::Null;
                let model: SunTimes = serde_json::from_value(input).unwrap();
                let serialized = serde_json::to_value(model).unwrap();
                for name in FIELDS {
                    assert!(serialized.get(name).is_none(), "{field}: {name}");
                }
                assert_eq!(serialized["is_polar_day"], false);
                assert_eq!(serialized["is_polar_night"], false);
            }
            for raw in [
                json!(true),
                json!(false),
                json!([]),
                json!({}),
                json!("not a date"),
                json!("2000-02-30T00:00:00Z"),
            ] {
                let mut input = document();
                input[field] = raw;
                assert!(
                    serde_json::from_value::<SunTimes>(input).is_err(),
                    "{field}"
                );
            }
        }
        let absent: SunTimes = serde_json::from_value(document()).unwrap();
        let serialized = serde_json::to_value(absent).unwrap();
        for field in FIELDS {
            assert!(serialized.get(field).is_none(), "{field}");
        }
        for field in ["date", "timezone", "latitude", "longitude"] {
            let mut missing = document();
            missing.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<SunTimes>(missing).is_err(),
                "{field}"
            );
            let mut null = document();
            null[field] = Value::Null;
            assert!(serde_json::from_value::<SunTimes>(null).is_err(), "{field}");
        }
    }
}
