//! Time-series ephemeris sampling: grids of real subjects over a date range.
//!
//! Source at the pinned source: `kerykeion.ephemeris_data.factory`
//! (`EphemerisDataFactory`, including the DST-safe grid construction, the
//! per-sample `from_iso_utc_time` recast, the safety caps and the
//! `get_ephemeris_data` / `get_ephemeris_data_as_astrological_subjects`
//! outputs).
//!
//! A factory casts one real [`Subject`] per grid
//! instant through the neutral backend contracts, exactly like the source
//! recasts every sample through the single-subject factory. The grid itself
//! is pure calendar arithmetic ([`build_series`]) and needs no backend.
//!
//! # Grid semantics (ported verbatim)
//!
//! * `days` steps advance by **local calendar days at a fixed wall time**:
//!   a fixed 24 h UTC increment would drop or mistime a requested local
//!   date on a DST transition day. Each local sample is converted to its
//!   true (non-uniformly spaced) UTC instant; `is_dst` disambiguates wall
//!   times inside a fall-back fold.
//! * `hours` / `minutes` steps advance in **UTC** from the start instant,
//!   so the series stays monotonic through every fold.
//! * Sample counts use floor semantics on both branches (an inverted range
//!   yields zero samples, never a single out-of-window point).
//! * The projected count is checked against the safety caps **before**
//!   materializing the series. More than 1000 samples logs a warning.
//!
//! # Deliberate adaptations (documented, never silent)
//!
//! * Each sample uses the same native ISO preparation as `from_iso_utc_time`:
//!   its instant stays UTC while public local fields use the factory timezone.
//!   Sub-second bounds retain their original precision until the shared
//!   whole-second subject preparation and round-trip check.
//! * BCE instants (UTC year < 1) are decomposed under the crate's BCE
//!   convention (proleptic Julian calendar wall time at the observer's
//!   longitude, mirroring the Davison midpoint helper); there is no Python
//!   oracle for them because the default LEB coverage starts in 1549.
//! * [`get_ephemeris_data`] retains the raw sample shape. Canonical model
//!   consumers apply [`EphemerisSample::apply_model_defaults`] once before
//!   retaining the result; this fills model-only defaults without recasting.
//! * Python `datetime` bounds map to [`SeriesBound`]: naive wall times in
//!   the factory zone ([`SeriesBound::Wall`]) or unambiguous instants
//!   ([`SeriesBound::Instant`]).
//!
//! # Export and dependency surface (ported)
//!
//! The pin `__all__` carries only `EphemerisDataFactory`; the request,
//! grid-instant and sample models around the matching entry points
//! ([`EphemerisRequest`], [`SampleInstant`], [`EphemerisSample`]) are the
//! Rust-typed parameter/output surface. The factory dependencies named in
//! the pin module docstring map to [`create_subject`] (the single-subject
//! recast), the [`EphemerisBackend`] capability contracts, and the crate [`time`](crate::foundation::time) helpers; there
//! is no settings-file loader involved. The pin's module and class examples
//! cast real subjects, so they have no honest doctest spelling here — the
//! backend-free public shapes they exercise are doctest-pinned on
//! [`EphemerisRequest`] and [`build_series`], and full-series behavior stays
//! with the conformance suites.

use chrono::{DateTime, Datelike, NaiveDateTime, Timelike, Utc};
use log::warn;
use serde::{Deserialize, Serialize};

use crate::backend::EphemerisBackend;
use crate::configuration::settings::{
    DEFAULT_HOUSE_SYSTEM, DEFAULT_PERSPECTIVE, DEFAULT_SIDEREAL_MODE, DEFAULT_ZODIAC_TYPE,
};
use crate::foundation::angles::julian_day_from_utc;
use crate::foundation::enums::ZodiacType;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::{ChartPoint, EphemerisWarning, PolarHouseFallback, Subject};
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use crate::foundation::time::julian_to_civil_julian;
use crate::subjects::subject::{BirthData, create_subject};

// ---------------------------------------------------------------------------
// Limits
// ---------------------------------------------------------------------------

/// Default cap: ~2 years of daily data points.
pub const MAX_DAYS: u64 = 730;
/// Default cap: ~1 year of hourly data points.
pub const MAX_HOURS: u64 = 8760;
/// Default cap: ~1 year of minute-interval data points.
pub const MAX_MINUTES: u64 = 525_600;
/// Sample counts above this log a performance warning (source threshold).
pub const LARGE_SERIES_WARNING_THRESHOLD: usize = 1000;
/// UTC civil timezone used only by the native BCE series extension.
const SAMPLE_TIMEZONE: &str = "Etc/GMT";
/// Placeholder location labels the source stamps on every sample subject.
const SAMPLE_CITY: &str = "Placeholder";
/// Placeholder nation label the source stamps on every sample subject.
const SAMPLE_NATION: &str = "Placeholder";
/// Subject name the source stamps on every sample subject.
const SAMPLE_NAME: &str = "Now";

// ---------------------------------------------------------------------------
// Request types
// ---------------------------------------------------------------------------

/// Grid resolution of an ephemeris series.
///
/// Mirrors the `step_type` literal (`"days" | "hours" | "minutes"`); an
/// invalid string can never be constructed here, so the source's
/// `ValueError: Invalid step type` has no Rust counterpart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StepType {
    /// One sample per local calendar day at a fixed wall time.
    Days,
    /// UTC-stepped hourly samples.
    Hours,
    /// UTC-stepped minute samples.
    Minutes,
}

impl StepType {
    /// Source literal spelling (`"days"`, `"hours"`, `"minutes"`).
    pub fn as_str(self) -> &'static str {
        match self {
            StepType::Days => "days",
            StepType::Hours => "hours",
            StepType::Minutes => "minutes",
        }
    }

    /// Parse a source `step_type` literal.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidDateTime`] for anything but the three
    /// supported literals (the source raises `ValueError` there).
    ///
    /// ```rust
    /// use kerykeion_core::techniques::ephemeris::StepType;
    /// assert_eq!(StepType::parse("minutes").unwrap(), StepType::Minutes);
    /// let err = StepType::parse("weeks").unwrap_err();
    /// assert_eq!(err.to_string(), "Invalid birth date/time component: Invalid step type: weeks");
    /// ```
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "days" => Ok(StepType::Days),
            "hours" => Ok(StepType::Hours),
            "minutes" => Ok(StepType::Minutes),
            other => Err(KerykeionError::InvalidDateTime(format!(
                "Invalid step type: {other}"
            ))),
        }
    }
}

/// A series endpoint: either a naive wall time in the factory timezone or
/// an unambiguous instant (the source accepts naive or aware `datetime`s).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeriesBound {
    /// Naive local wall time in the factory timezone.
    Wall(NaiveDateTime),
    /// Timezone-aware instant, stepped in UTC on sub-day grids.
    Instant(DateTime<Utc>),
}

impl From<NaiveDateTime> for SeriesBound {
    fn from(value: NaiveDateTime) -> Self {
        SeriesBound::Wall(value)
    }
}

impl From<DateTime<Utc>> for SeriesBound {
    fn from(value: DateTime<Utc>) -> Self {
        SeriesBound::Instant(value)
    }
}

/// Complete configuration of an ephemeris series.
///
/// Field defaults mirror the source constructor: Greenwich observer
/// (`lat` 51.4769, `lng` 0.0005), `Etc/UTC`, tropical zodiac, Placidus
/// default house system, apparent-geocentric perspective and the three
/// safety caps (`Some(730)` / `Some(8760)` / `Some(525600)`). `is_dst`
/// selects the larger (`true`) or smaller (`false`) UTC offset for
/// non-unique sample wall times, exactly like the source flag.
///
/// The source constructor requires explicit `start_datetime` /
/// `end_datetime`; the [`Default`] impl below is a Rust-only convenience
/// (Greenwich daily grid with placeholder 1970-01-01 bounds) — override
/// `start` and `end` before casting.
///
/// ```rust
/// use kerykeion_core::techniques::ephemeris::EphemerisRequest;
/// let request = EphemerisRequest::default();
/// assert_eq!((request.lat, request.lng), (51.4769, 0.0005));
/// assert_eq!(request.tz_str, "Etc/UTC");
/// assert_eq!((request.max_days, request.max_hours, request.max_minutes),
///            (Some(730), Some(8760), Some(525_600)));
/// assert!(!request.is_dst && !request.calculate_dignities);
/// assert!(request.active_points.is_none() && request.active_fixed_stars.is_none());
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct EphemerisRequest {
    /// Series start: naive wall time or instant (no source default — the
    /// constructor takes it explicitly; [`Default`] fills 1970-01-01T00:00).
    pub start: SeriesBound,
    /// Series end, inclusive (same no-default rule as `start`).
    pub end: SeriesBound,
    /// Grid resolution (default [`StepType::Days`]).
    pub step_type: StepType,
    /// Units per sample (default 1; must be positive).
    pub step: u32,
    /// Observer latitude, degrees north (default 51.4769, Greenwich).
    pub lat: f64,
    /// Observer longitude, degrees east (default 0.0005, Greenwich).
    pub lng: f64,
    /// IANA timezone key of the observer (default `"Etc/UTC"`).
    pub tz_str: String,
    /// DST disambiguator for non-unique sample wall times (default `false`).
    pub is_dst: bool,
    /// Zodiac system of every sample (default tropical).
    pub zodiac_type: ZodiacType,
    /// Sidereal mode (default `None`; sidereal charts only).
    pub sidereal_mode: Option<SiderealMode>,
    /// House system of every sample (default Placidus).
    pub houses_system: HouseSystem,
    /// Calculation perspective of every sample (default apparent geocentric).
    pub perspective_type: Perspective,
    /// Cap on daily samples (`None` disables the check; default `Some(730)`).
    pub max_days: Option<u64>,
    /// Cap on hourly samples (`None` disables the check; default `Some(8760)`).
    pub max_hours: Option<u64>,
    /// Cap on minute samples (`None` disables the check; default `Some(525600)`).
    pub max_minutes: Option<u64>,
    /// Reference epoch (JD) of a `USER` ayanamsa definition (default `None`).
    pub custom_ayanamsa_t0: Option<f64>,
    /// Ayanamsa value at a `USER` reference epoch (default `None`).
    pub custom_ayanamsa_ayan_t0: Option<f64>,
    /// Points calculated on every sample (`None` → chart defaults).
    ///
    /// Pass the same list the consumer holds (e.g. the transit factory
    /// with asteroids/TNOs): aspects can only be detected for points
    /// present on both the natal and the series subjects.
    pub active_points: Option<Vec<AstrologicalPoint>>,
    /// Fixed stars calculated on every sample (default `None`, no key).
    pub active_fixed_stars: Option<Vec<String>>,
    /// Observer altitude in metres (default `None` = sea level;
    /// topocentric charts only, ignored by every other perspective).
    pub altitude: Option<f64>,
    /// Compute essential dignities on every sample (default `false`).
    pub calculate_dignities: bool,
}

impl Default for EphemerisRequest {
    fn default() -> Self {
        EphemerisRequest {
            start: SeriesBound::Wall(
                chrono::NaiveDate::from_ymd_opt(1970, 1, 1)
                    .expect("1970-01-01 is representable")
                    .and_hms_opt(0, 0, 0)
                    .expect("midnight is representable"),
            ),
            end: SeriesBound::Wall(
                chrono::NaiveDate::from_ymd_opt(1970, 1, 1)
                    .expect("1970-01-01 is representable")
                    .and_hms_opt(0, 0, 0)
                    .expect("midnight is representable"),
            ),
            step_type: StepType::Days,
            step: 1,
            lat: 51.4769,
            lng: 0.0005,
            tz_str: "Etc/UTC".to_owned(),
            is_dst: false,
            zodiac_type: DEFAULT_ZODIAC_TYPE,
            sidereal_mode: None,
            houses_system: DEFAULT_HOUSE_SYSTEM,
            perspective_type: DEFAULT_PERSPECTIVE,
            max_days: Some(MAX_DAYS),
            max_hours: Some(MAX_HOURS),
            max_minutes: Some(MAX_MINUTES),
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            active_points: None,
            active_fixed_stars: None,
            altitude: None,
            calculate_dignities: false,
        }
    }
}

// ---------------------------------------------------------------------------
// Sample instants (pure time grid, no backend)
// ---------------------------------------------------------------------------

/// Public grid arguments, captured once before any timezone or subject work.
#[derive(Debug, Clone)]
pub struct SeriesGridRequest {
    /// Naive factory-zone wall time or aware UTC instant.
    pub start: SeriesBound,
    /// Inclusive end, with the same wall/instant distinction.
    pub end: SeriesBound,
    /// Public resolution spelling; rejected after timezone admission.
    pub step_type: String,
    /// Number of units, strictly positive.
    pub step: i64,
    /// Observer east longitude in degrees, for historical LMT handling.
    pub longitude: f64,
    /// Factory IANA timezone key.
    pub timezone: String,
    /// Explicit larger/smaller-offset choice at folds and gaps.
    pub is_dst: bool,
    /// Source caps; absent or zero disables the corresponding check.
    pub max_days: Option<i64>,
    /// Source hourly cap.
    pub max_hours: Option<i64>,
    /// Source minute cap.
    pub max_minutes: Option<i64>,
}
impl From<&EphemerisRequest> for SeriesGridRequest {
    fn from(request: &EphemerisRequest) -> Self {
        Self {
            start: request.start,
            end: request.end,
            step_type: request.step_type.as_str().into(),
            step: i64::from(request.step),
            longitude: request.lng,
            timezone: request.tz_str.clone(),
            is_dst: request.is_dst,
            max_days: request.max_days.and_then(|n| i64::try_from(n).ok()),
            max_hours: request.max_hours.and_then(|n| i64::try_from(n).ok()),
            max_minutes: request.max_minutes.and_then(|n| i64::try_from(n).ok()),
        }
    }
}

/// Validate the grid step before timezone discovery or output allocation.
pub fn validate_grid_step(step: i64) -> Result<()> {
    if step <= 0 {
        return Err(KerykeionError::InvalidDateTime(format!(
            "step must be a positive integer, got {step}."
        )));
    }
    Ok(())
}

/// One grid instant: the UTC moment plus its ISO date label.
///
/// `date` renders exactly like the source sample key (an aware-UTC
/// `isoformat`, e.g. `"2024-01-01T00:00:00+00:00"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SampleInstant {
    /// The sample moment in UTC.
    pub utc: DateTime<Utc>,
    /// ISO label of the sample (the source `date` key).
    pub date: String,
}

/// Render a UTC instant like the source aware-UTC `isoformat`.
///
/// Whole seconds render plain; a nonzero microsecond part renders six
/// digits (Python `timespec="auto"`); a sub-microsecond remainder — which
/// no Python-equivalent bound can carry — renders nine digits.
fn format_sample_date(utc: &DateTime<Utc>) -> String {
    const BASE: &str = "%Y-%m-%dT%H:%M:%S";
    let nanos = utc.nanosecond();
    if nanos == 0 {
        return utc.format(&format!("{BASE}%:z")).to_string();
    }
    if nanos.is_multiple_of(1000) {
        return format!(
            "{}.{:06}{}",
            utc.format(BASE),
            nanos / 1000,
            utc.format("%:z")
        );
    }
    format!("{}.{:09}{}", utc.format(BASE), nanos, utc.format("%:z"))
}

/// Resolve one naive sample through the already selected host TZif/LMT owner.
/// Longitude is degrees east; the explicit flag selects fold/gap readings.
/// Conversion errors propagate without reopening data or substituting UTC.
fn localize_sample(
    naive: NaiveDateTime,
    tz: std::sync::Arc<crate::foundation::host_timezone::HostTimezone>,
    longitude: f64,
    is_dst: Option<bool>,
    information: &impl Fn(&str) -> Result<()>,
) -> Result<DateTime<Utc>> {
    Ok(
        crate::foundation::time::iso_local::host_wall_resolved_with_information(
            naive,
            tz,
            longitude,
            is_dst,
            Some(information),
        )
        .map_err(crate::foundation::time::iso_local::HostPreparationError::into_kerykeion_error)?
        .datetime
        .with_timezone(&Utc),
    )
}

/// Build the UTC sample grid for `request` without touching any backend.
///
/// Returns the instants in chronological order with their ISO labels.
/// Caps are enforced on the projected count before materializing.
/// Step zero is rejected before reading host paths. One configured TZif is
/// resolved and retained for the entire grid; PYTHONTZPATH/default host order
/// selects it without an embedded database fallback. Existing wall/UTC/LMT
/// services retain explicit DST choice and the chrono datetime domain.
///
/// # Errors
///
/// * `step == 0` → [`KerykeionError::InvalidDateTime`] (source `ValueError`).
/// * Unknown `tz_str` → [`KerykeionError::UnknownTimezone`].
/// * Selected IO/TZif failures → the existing IoError/InvalidConfiguration
///   compatibility projection, without trying a later path or bundled database.
/// * Projected count above the active cap → [`KerykeionError::InvalidDateTime`]
///   with the source message.
/// * Empty grid (inverted range) → [`KerykeionError::InvalidDateTime`]
///   (`"No dates found. Check the date range and step values."`).
///
/// ```rust
/// use chrono::NaiveDateTime;
/// use kerykeion_core::techniques::ephemeris::{EphemerisRequest, SeriesBound, StepType, build_series};
///
/// let day = |y: i32, m: u32, d: u32| {
///     chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(12, 0, 0).unwrap()
/// };
/// let request = EphemerisRequest {
///     start: SeriesBound::Wall(day(2024, 1, 1)),
///     end: SeriesBound::Wall(day(2024, 1, 3)),
///     tz_str: "Etc/UTC".to_owned(),
///     ..EphemerisRequest::default()
/// };
/// let series = build_series(&request).unwrap();
/// assert_eq!(series.len(), 3);
/// assert_eq!(series[0].date, "2024-01-01T12:00:00+00:00");
/// ```
pub fn build_series(request: &EphemerisRequest) -> Result<Vec<SampleInstant>> {
    build_series_using(request, |key| {
        grid_timezone(
            &crate::foundation::host_timezone::HostTimezonePaths::from_environment(),
            key,
        )
    })
}

/// Resolve the typed grid's selected host file without changing its key errors.
/// Missing/invalid keys retain UnknownTimezone; selected IO/TZif failures use
/// the existing host-data projection and never select a later database.
fn grid_timezone(
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    key: &str,
) -> Result<std::sync::Arc<crate::foundation::host_timezone::HostTimezone>> {
    paths
        .resolve(key)
        .map(std::sync::Arc::new)
        .map_err(|cause| match cause {
            crate::foundation::host_timezone::HostTimezoneError::NotFound(_)
            | crate::foundation::host_timezone::HostTimezoneError::InvalidKey(_) => {
                KerykeionError::UnknownTimezone(key.to_owned())
            }
            cause => crate::foundation::time::iso_local::HostPreparationError::Data {
                key: key.to_owned(),
                cause,
            }
            .into_kerykeion_error(),
        })
}

/// Build one grid after step validation and a single invocation-local lookup.
/// The owned zone retains its selected bytes through every bound/sample; wall,
/// instant, LMT, fold and gap decisions reuse the existing shared services.
/// Counts/caps precede materialization; this helper adds no calendar algorithm
/// or terminal diagnostics. Resolver and conversion errors propagate in order.
fn build_series_using(
    request: &EphemerisRequest,
    resolve: impl FnOnce(&str) -> Result<std::sync::Arc<crate::foundation::host_timezone::HostTimezone>>,
) -> Result<Vec<SampleInstant>> {
    build_grid_using(&SeriesGridRequest::from(request), resolve, &mut |message| {
        warn!("{message}");
        Ok(())
    })
}

/// Build the same DST-safe grid with a typed host resolver and warning sink.
/// Bounds are converted once; caps are checked before materializing any sample.
/// Resolver, civil range and callback errors propagate without fallback.
pub fn build_grid_using(
    request: &SeriesGridRequest,
    resolve: impl FnOnce(&str) -> Result<std::sync::Arc<crate::foundation::host_timezone::HostTimezone>>,
    warning: &mut impl FnMut(&str) -> Result<()>,
) -> Result<Vec<SampleInstant>> {
    build_grid_with_dst_using(request, Some(request.is_dst), resolve, &|_| Ok(()), warning)
}

/// Build the grid with an explicit optional wall-time choice for this call.
///
/// The supplied choice takes precedence over `request.is_dst`. `None`
/// refuses nonunique wall times from 1902 on. Earlier changes use the offset
/// in force before the transition and deliver an informational record.
/// Aware bounds retain the normal day-grid or UTC-stepping interpretation.
/// Resolver, civil range and diagnostic callback errors propagate in order.
pub fn build_grid_with_dst_using(
    request: &SeriesGridRequest,
    is_dst: Option<bool>,
    resolve: impl FnOnce(&str) -> Result<std::sync::Arc<crate::foundation::host_timezone::HostTimezone>>,
    information: &impl Fn(&str) -> Result<()>,
    warning: &mut impl FnMut(&str) -> Result<()>,
) -> Result<Vec<SampleInstant>> {
    if request.step <= 0 {
        return Err(KerykeionError::InvalidDateTime(format!(
            "step must be a positive integer, got {}.",
            request.step
        )));
    }
    let step = request.step;
    let tz = resolve(&request.timezone)?;

    let to_utc = |bound: SeriesBound| -> Result<DateTime<Utc>> {
        match bound {
            SeriesBound::Wall(naive) => {
                localize_sample(naive, tz.clone(), request.longitude, is_dst, information)
            }
            SeriesBound::Instant(instant) => Ok(instant),
        }
    };
    let to_local_naive = |bound: SeriesBound| -> Result<NaiveDateTime> {
        match bound {
            SeriesBound::Wall(naive) => Ok(naive),
            // Opening LMT renders at the observer's longitude through the same
            // resolved host owner, without reopening its file for this bound.
            SeriesBound::Instant(instant) => crate::foundation::time::iso_local::host_utc_resolved(
                instant,
                tz.clone(),
                request.longitude,
            )
            .map(|local| local.datetime.naive_local())
            .map_err(
                crate::foundation::time::iso_local::HostPreparationError::into_kerykeion_error,
            ),
        }
    };

    if is_dst.is_none() && !matches!(request.step_type.as_str(), "hours" | "minutes") {
        // Source validates both bounds before evaluating the day grid or step
        // type. An unspecified reading can produce a notice or refuse a bound.
        to_utc(request.start)?;
        to_utc(request.end)?;
    }
    let instants: Vec<DateTime<Utc>> = match request.step_type.as_str() {
        "days" => {
            // Wall-clock whole days (DST-independent): a local date is never
            // skipped and each sample keeps its wall time.
            let local_start = to_local_naive(request.start)?;
            let local_end = to_local_naive(request.end)?;
            let span_micros = (local_end - local_start).num_microseconds().unwrap_or(
                if local_end < local_start {
                    i64::MIN
                } else {
                    i64::MAX
                },
            );
            // `timedelta.days` floors; `div_euclid` reproduces it exactly.
            let whole_days = span_micros.div_euclid(86_400_000_000);
            let n_samples = whole_days.div_euclid(step) + 1;
            if let Some(cap) = request.max_days
                && cap != 0
                && n_samples > cap
            {
                return Err(KerykeionError::InvalidDateTime(format!(
                    "Too many days: {n_samples} > {cap}. To prevent this error, set max_days to a higher value or reduce the date range."
                )));
            }
            let mut out = Vec::new();
            if n_samples > 0 {
                out.reserve(n_samples as usize);
                for i in 0..n_samples {
                    let naive = local_start
                        + chrono::Duration::days(i.checked_mul(step).ok_or_else(|| {
                            KerykeionError::InvalidDateTime(
                                "Ephemeris series index overflows the representable range."
                                    .to_owned(),
                            )
                        })?);
                    out.push(localize_sample(
                        naive,
                        tz.clone(),
                        request.longitude,
                        is_dst,
                        information,
                    )?);
                }
            }
            out
        }
        "hours" | "minutes" => {
            let seconds_per_unit: i64 = match request.step_type.as_str() {
                "hours" => 3600,
                _ => 60,
            };
            let start_utc = to_utc(request.start)?;
            let end_utc = to_utc(request.end)?;
            let span_micros =
                (end_utc - start_utc)
                    .num_microseconds()
                    .unwrap_or(if end_utc < start_utc {
                        i64::MIN
                    } else {
                        i64::MAX
                    });
            // Same float operations as `total_seconds() / 3600 (or / 60)` so
            // the floor matches the source bit-for-bit.
            let total_seconds = span_micros as f64 / 1_000_000.0;
            let units = (total_seconds / seconds_per_unit as f64).floor() as i64;
            let n_samples = units.div_euclid(step) + 1;
            let (cap, label) = match request.step_type.as_str() {
                "hours" => (request.max_hours, "hours"),
                _ => (request.max_minutes, "minutes"),
            };
            if let Some(cap) = cap
                && cap != 0
                && n_samples > cap
            {
                return Err(KerykeionError::InvalidDateTime(format!(
                    "Too many {label}: {n_samples} > {cap}. To prevent this error, set max_{label} to a higher value or reduce the date range."
                )));
            }
            let mut out = Vec::new();
            if n_samples > 0 {
                out.reserve(n_samples as usize);
                for i in 0..n_samples {
                    let offset_units = i.checked_mul(step).ok_or_else(|| {
                        KerykeionError::InvalidDateTime(
                            "Ephemeris series index overflows the representable range.".to_owned(),
                        )
                    })?;
                    let offset_seconds =
                        offset_units.checked_mul(seconds_per_unit).ok_or_else(|| {
                            KerykeionError::InvalidDateTime(
                                "Ephemeris series offset overflows the representable range."
                                    .to_owned(),
                            )
                        })?;
                    out.push(start_utc + chrono::Duration::seconds(offset_seconds));
                }
            }
            out
        }
        other => {
            return Err(KerykeionError::InvalidDateTime(format!(
                "Invalid step type: {other}"
            )));
        }
    };

    if instants.is_empty() {
        return Err(KerykeionError::InvalidDateTime(
            "No dates found. Check the date range and step values.".to_owned(),
        ));
    }
    if instants.len() > LARGE_SERIES_WARNING_THRESHOLD {
        warning(&format!(
            "Large number of dates: {}. The calculation may take a while.",
            instants.len()
        ))?;
    }
    Ok(instants
        .into_iter()
        .map(|utc| {
            let date = format_sample_date(&utc);
            SampleInstant { utc, date }
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Per-sample subjects
// ---------------------------------------------------------------------------

/// UTC civil fields for one sample instant, for [`BirthData`].
///
/// CE instants decompose directly (exact fields, whole seconds — sub-second
/// bound precision is truncated per the `BirthData` contract). BCE instants
/// decompose under the crate's BCE convention: the Julian-calendar wall
/// time at the observer's longitude, so the BCE creation path recovers the
/// same Julian Day. A rounding spill across the 1 BCE/1 CE boundary clamps
/// to the last BCE second (same guard the Davison helper uses).
fn birth_fields_for_utc_instant(
    utc: &DateTime<Utc>,
    longitude: f64,
) -> (i32, i32, i32, i32, i32, u8) {
    if utc.year() >= 1 {
        return (
            utc.year(),
            utc.month() as i32,
            utc.day() as i32,
            utc.hour() as i32,
            utc.minute() as i32,
            utc.second() as u8,
        );
    }
    let jd_utc = julian_day_from_utc(
        utc.year(),
        utc.month() as u8,
        utc.day() as u8,
        utc.hour() as u8,
        utc.minute() as u8,
        utc.second() as u8,
        0,
    );
    let lmt_shift_days = longitude / 15.0 / 24.0;
    let (mut year, mut month, mut day, hour_frac) = julian_to_civil_julian(jd_utc + lmt_shift_days);
    let mut seconds_of_day = (hour_frac * 3600.0 + 0.5).floor() as i64;
    if seconds_of_day >= 86_400 {
        let rolled = julian_to_civil_julian(jd_utc + lmt_shift_days + 0.5 / 86_400.0);
        year = rolled.0;
        month = rolled.1;
        day = rolled.2;
        seconds_of_day = 0;
    }
    if year >= 1 {
        // Rounding spilled over the era boundary: clamp to the last BCE
        // second rather than switching calendar conventions mid-instant.
        return (0, 12, 31, 23, 59, 59);
    }
    (
        year,
        month as i32,
        day as i32,
        (seconds_of_day / 3600) as i32,
        ((seconds_of_day % 3600) / 60) as i32,
        (seconds_of_day % 60) as u8,
    )
}

/// Reuse the public series options as a complete typed subject template.
/// ISO preparation supplies the per-instant local civil fields; no backend or
/// model is acquired here. Horizon enrichments retain their Source defaults.
fn sample_birth_template(request: &EphemerisRequest) -> BirthData {
    BirthData {
        name: SAMPLE_NAME.to_owned(),
        year: None,
        month: None,
        day: None,
        hour: None,
        minute: None,
        seconds: 0,
        city: Some(SAMPLE_CITY.to_owned()),
        nation: Some(SAMPLE_NATION.to_owned()),
        lng: Some(request.lng),
        lat: Some(request.lat),
        tz_str: Some(request.tz_str.clone()),
        online: false,
        geonames_username: None,
        cache_expire_after_days: None,
        suppress_geonames_warning: false,
        zodiac_type: request.zodiac_type,
        sidereal_mode: request.sidereal_mode.or_else(|| {
            (request.zodiac_type == ZodiacType::Sidereal).then_some(DEFAULT_SIDEREAL_MODE)
        }),
        houses_system: request.houses_system,
        perspective_type: request.perspective_type,
        is_dst: None,
        lmt_offset_seconds: None,
        altitude: request.altitude,
        active_points: request.active_points.clone(),
        calculate_lunar_phase: true,
        calculate_dignities: request.calculate_dignities,
        calculate_nakshatra: false,
        // Grid samples are bare positional subjects: the horizon
        // enrichments stay off (the source ephemeris sampler never casts
        // Gauquelin/local-space charts), as does nutation.
        calculate_gauquelin: false,
        calculate_local_space: false,
        calculate_nutation: false,
        nakshatra_ayanamsa: None,
        custom_ayanamsa_t0: request.custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0: request.custom_ayanamsa_ayan_t0,
        active_fixed_stars: request.active_fixed_stars.clone(),
    }
}

/// Recast a typed series through the shared ISO/civil preparation owner.
/// The supplied service receives complete typed birth data and returns one
/// calculated subject; it never receives a host object or a model serializer.
/// The same paths and explicit observer settings are retained for the batch.
/// Any preparation, calculation or round-trip failure aborts the whole series.
pub fn create_subjects_using(
    template: &BirthData,
    series: &[SampleInstant],
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    calculate: &mut impl FnMut(BirthData) -> Result<Subject>,
) -> Result<Vec<Subject>> {
    collect_series(
        series
            .iter()
            .map(|instant| create_sample_subject_using(template, instant, paths, calculate)),
    )
}

/// Collect a series of known length, stopping at its first error.
///
/// Collecting into a `Result` hides the length, so the output would grow by
/// doubling: up to twice the memory of the finished series, and more while the
/// rows are moved. The reservation is only a hint. When it is refused, the
/// vector grows as usual, so a series that fails early still reports its error.
fn collect_series<T>(rows: impl ExactSizeIterator<Item = Result<T>>) -> Result<Vec<T>> {
    let mut series = Vec::new();
    let _ = series.try_reserve_exact(rows.len());
    for row in rows {
        series.push(row?);
    }
    Ok(series)
}

/// Cast one series sample through the shared ISO and civil-time preparation.
/// The result has completed calculation and Julian Day round-trip validation.
///
/// # Errors
/// Returns the first preparation, calculation or round-trip error for the sample.
pub fn create_sample_subject_using(
    template: &BirthData,
    instant: &SampleInstant,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    calculate: &mut impl FnMut(BirthData) -> Result<Subject>,
) -> Result<Subject> {
    if instant.utc.year() < 1 {
        // Rust's documented BCE series extension uses the existing Julian
        // birth convention; Python datetime cannot represent this branch.
        let (year, month, day, hour, minute, seconds) =
            birth_fields_for_utc_instant(&instant.utc, template.lng.unwrap_or(0.0));
        let mut data = template.clone();
        data.year = Some(year);
        data.month = Some(month);
        data.day = Some(day);
        data.hour = Some(hour);
        data.minute = Some(minute);
        data.seconds = seconds;
        data.tz_str = Some(SAMPLE_TIMEZONE.into());
        return calculate(data);
    }
    let request = crate::subjects::subject::IsoUtcData {
        birth: template.clone(),
        iso_utc_time: format_sample_date(&instant.utc),
    };
    let prepared = {
        let http = request
            .birth
            .online
            .then(crate::subjects::location::HttpGeonamesTransport::new);
        let transport: &dyn crate::subjects::location::GeonamesTransport = match &http {
            Some(http) => http,
            None => &crate::subjects::location::SealedTransport,
        };
        crate::subjects::subject::prepare_complete_iso_host_with_transport(
            &request, transport, paths,
        )
        .map_err(|error| error.into_kerykeion_error())?
    };
    let result = calculate(prepared.birth)?;
    crate::foundation::time::check_iso_round_trip(
        result.julian_day,
        &prepared.expected_utc,
        &request.iso_utc_time,
        &prepared.timezone,
    )?;
    Ok(result)
}

fn display_datetime_iso(wall: NaiveDateTime, offset: Option<i64>) -> Result<String> {
    match offset {
        Some(offset) => {
            let offset = crate::subjects::context::ContextDuration::from_components(0, 0, offset)?;
            Ok(crate::subjects::context::ContextDateTime::from_components(
                crate::subjects::context::ContextCivilLabel {
                    year: wall.year(),
                    month: wall.month(),
                    day: wall.day(),
                    hour: wall.hour(),
                    minute: wall.minute(),
                    second: wall.second(),
                    microsecond: wall.nanosecond() / 1000,
                },
                offset,
            )?
            .isoformat())
        }
        None => crate::foundation::time::ModelDateTime::Naive(wall).isoformat(),
    }
}

/// Preserve manually supplied date labels while resolving their calculation
/// instants with the same factory-zone/LMT owner used by the grid constructor.
/// Naive labels remain naive; aware labels retain their original UTC offset.
pub fn resolve_sample_inputs(
    values: &[(NaiveDateTime, Option<DateTime<Utc>>)],
    zone: std::sync::Arc<crate::foundation::host_timezone::HostTimezone>,
    longitude: f64,
    is_dst: bool,
) -> Result<Vec<SampleInstant>> {
    resolve_sample_inputs_with_dst(values, zone, longitude, Some(is_dst), &|_| Ok(()))
}

/// Resolve supplied date labels with an optional wall-time offset choice.
///
/// `None` refuses a fold or gap from 1902 on and reports earlier civil
/// transitions through `information`. Aware samples preserve their supplied
/// UTC instants and displayed offsets. Localization and callback errors propagate.
pub fn resolve_sample_inputs_with_dst(
    values: &[(NaiveDateTime, Option<DateTime<Utc>>)],
    zone: std::sync::Arc<crate::foundation::host_timezone::HostTimezone>,
    longitude: f64,
    is_dst: Option<bool>,
    information: &impl Fn(&str) -> Result<()>,
) -> Result<Vec<SampleInstant>> {
    values
        .iter()
        .map(|&(wall, instant)| {
            resolve_sample_input_with_dst(
                wall,
                instant,
                zone.clone(),
                longitude,
                is_dst,
                information,
            )
        })
        .collect()
}

/// Resolve one date label. A supplied UTC instant preserves its local offset.
/// Otherwise, `is_dst` selects an offset for ambiguous or skipped wall times.
/// `longitude` is east-positive degrees for local mean time calculations.
///
/// # Errors
/// Returns an error when the supplied clock cannot be localized or formatted,
/// or when the diagnostic callback fails.
pub fn resolve_sample_input_with_dst(
    wall: NaiveDateTime,
    instant: Option<DateTime<Utc>>,
    zone: std::sync::Arc<crate::foundation::host_timezone::HostTimezone>,
    longitude: f64,
    is_dst: Option<bool>,
    information: &impl Fn(&str) -> Result<()>,
) -> Result<SampleInstant> {
    let (utc, date) = match instant {
        Some(utc) => {
            let micros = wall.and_utc().timestamp_micros() - utc.timestamp_micros();
            (utc, display_datetime_iso(wall, Some(micros))?)
        }
        None => (
            localize_sample(wall, zone, longitude, is_dst, information)?,
            display_datetime_iso(wall, None)?,
        ),
    };
    Ok(SampleInstant { utc, date })
}

/// Resolve the grid once and cast each subject only when its row is visited.
///
/// The returned pairs preserve the grid's label and UTC instant, together with
/// the same subject as [`create_series_subjects`]. Days advance in local civil
/// time. Hours and minutes advance in UTC. The explicit `is_dst` overrides the
/// request's choice. Pass `Some(request.is_dst)` for the standard series or
/// `None` to reject nonunique wall readings from 1902 onward.
///
/// The iterator holds the grid and observer settings but retains no previous
/// subject. Each item reports its own error. Callers requiring a complete
/// series should stop at the first error and discard earlier output.
///
/// # Errors
///
/// Returns grid, time zone and sample limit errors before visiting any row.
/// A row can fail during UTC preparation, point calculation or the Julian day
/// round-trip check. No failed row is replaced by another instant.
///
/// ```
/// use kerykeion_core::{Result, backend::EphemerisBackend};
/// use kerykeion_core::techniques::ephemeris::{EphemerisRequest, iter_series_subjects};
///
/// fn labels(backend: &impl EphemerisBackend, request: &EphemerisRequest) -> Result<Vec<String>> {
///     iter_series_subjects(backend, request, Some(request.is_dst))?
///         .map(|row| row.map(|(instant, _)| instant.date))
///         .collect()
/// }
/// ```
pub fn iter_series_subjects<B: EphemerisBackend + ?Sized>(
    backend: &B,
    request: &EphemerisRequest,
    is_dst: Option<bool>,
) -> Result<impl ExactSizeIterator<Item = Result<(SampleInstant, Subject)>>> {
    let paths = crate::foundation::host_timezone::HostTimezonePaths::from_environment();
    let series = build_grid_with_dst_using(
        &SeriesGridRequest::from(request),
        is_dst,
        |key| grid_timezone(&paths, key),
        &|_| Ok(()),
        &mut |message| {
            warn!("{message}");
            Ok(())
        },
    )?;
    let template = sample_birth_template(request);
    Ok(series.into_iter().map(move |instant| {
        let subject = create_sample_subject_using(&template, &instant, &paths, &mut |data| {
            create_subject(backend, &data)
        })?;
        Ok((instant, subject))
    }))
}

/// Cast every grid sample to a complete subject (`get_ephemeris_data_as_astrological_subjects`).
///
/// Each subject carries the full chart for its instant — every active
/// point, the house cusps, the requested fixed stars and the lunar phase —
/// so the series supports the same downstream analysis as individually
/// cast subjects. Cost scales with the sample count; for large grids
/// (the source warns past 1000 samples) prefer batched ranges. The
/// source's unused `as_model` parameter (kept for backward compatibility,
/// ignored) has no counterpart: the return type already is the model.
///
/// # Errors
///
/// Grid errors from [`build_series`], plus any subject-creation failure
/// (required-point coverage, invalid observer, ...). One failed sample
/// fails the series, like the source (no silent gaps).
pub fn create_series_subjects<B: EphemerisBackend + ?Sized>(
    backend: &B,
    request: &EphemerisRequest,
) -> Result<Vec<Subject>> {
    collect_series(
        iter_series_subjects(backend, request, Some(request.is_dst))?
            .map(|row| row.map(|(_, subject)| subject)),
    )
}

// ---------------------------------------------------------------------------
// Lightweight samples
// ---------------------------------------------------------------------------

/// One lightweight ephemeris sample (`EphemerisDictModel` shape).
///
/// Field order matches the source model (`date`, `planets`, `houses`,
/// `fixed_stars`, `ephemeris_warnings`, `polar_house_fallbacks`).
/// Raw factory samples retain `fixed_stars = None` when stars were not requested,
/// preserving the source dictionary's intentional key omission. Stored model
/// input instead gives a missing ring its canonical empty-list default and
/// rejects explicit null. Model-producing consumers call
/// [`Self::apply_model_defaults`] before retaining raw samples as models.
/// The warning/fallback rings default to empty when absent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EphemerisSample {
    /// ISO label of the sample instant.
    pub date: String,
    /// Active points in the subject's calculation order.
    pub planets: Vec<ChartPoint>,
    /// House cusps in `houses_names_list` order.
    pub houses: Vec<ChartPoint>,
    /// Fixed-star points; raw unrequested samples omit the key, models default
    /// to a present empty list. Stored model input does not accept null.
    #[serde(
        default = "model_fixed_stars_default",
        deserialize_with = "deserialize_model_fixed_stars",
        skip_serializing_if = "Option::is_none"
    )]
    pub fixed_stars: Option<Vec<ChartPoint>>,
    /// Optional points omitted at this sample (always present, possibly empty).
    #[serde(default)]
    pub ephemeris_warnings: Vec<EphemerisWarning>,
    /// Polar house substitutions at this sample (always present, possibly empty).
    #[serde(default)]
    pub polar_house_fallbacks: Vec<PolarHouseFallback>,
}

/// Canonical non-null list default for a missing model field.
/// Raw factory projection does not call this owner, retaining key absence.
fn model_fixed_stars_default() -> Option<Vec<ChartPoint>> {
    Some(Vec::new())
}

/// Decode the declared list before preserving it in the shared raw/model
/// carrier. Explicit null and non-list values remain ordinary Serde errors;
/// element validation stays with the existing ChartPoint declaration.
fn deserialize_model_fixed_stars<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<Vec<ChartPoint>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Vec::<ChartPoint>::deserialize(deserializer).map(Some)
}

impl EphemerisSample {
    /// Materialize the canonical model's default over a raw sample in place.
    /// Only an absent fixed-star ring changes to an empty list; a present ring,
    /// point order, duplicates and every other stored value remain unchanged.
    /// Call this at the raw-to-model boundary, before retaining or rendering an
    /// `as_model` result. Raw dictionary consumers keep their original sample.
    pub fn apply_model_defaults(&mut self) {
        if self.fixed_stars.is_none() {
            self.fixed_stars = model_fixed_stars_default();
        }
    }

    /// Project one cast subject onto the lightweight sample shape.
    ///
    /// `date` is the grid label (the source keys samples by the series
    /// instant, not by a re-rendered subject field). Warnings and polar
    /// fallbacks are emitted per sample even though every sample of a
    /// series shares its latitude: the polar threshold itself (90° minus
    /// the obliquity of the sample's own epoch) drifts, so a long enough
    /// series can straddle it, and dropping the per-sample record would
    /// let such a series report requested-system cusps that are in fact
    /// substitutions.
    pub fn from_subject(date: String, subject: &Subject, include_stars: bool) -> Self {
        // A filtered iterator has no lower size bound. Count first, so that each
        // retained sample holds no spare points.
        let available = || crate::foundation::utilities::ordered_available_points(subject);
        let mut planets = Vec::with_capacity(available().count());
        planets.extend(available().cloned());
        let houses = crate::foundation::utilities::ordered_house_points(subject)
            .cloned()
            .collect();
        EphemerisSample {
            date,
            planets,
            houses,
            fixed_stars: include_stars.then(|| subject.fixed_stars.clone()),
            ephemeris_warnings: subject.ephemeris_warnings.clone(),
            polar_house_fallbacks: subject.polar_house_fallbacks.clone(),
        }
    }
}

/// Lightweight per-sample data (`get_ephemeris_data`).
///
/// Projects each subject onto [`EphemerisSample`] before casting the next one.
/// The `fixed_stars` key appears only when the request asked for stars.
/// Calculation time scales with the sample count; for large datasets
/// consider batched ranges (the grid warns past 1000 samples).
pub fn get_ephemeris_data<B: EphemerisBackend + ?Sized>(
    backend: &B,
    request: &EphemerisRequest,
) -> Result<Vec<EphemerisSample>> {
    let include_stars = request
        .active_fixed_stars
        .as_ref()
        .is_some_and(|stars| !stars.is_empty());
    collect_series(
        iter_series_subjects(backend, request, Some(request.is_dst))?.map(|row| {
            let (instant, subject) = row?;
            Ok(EphemerisSample::from_subject(
                instant.date,
                &subject,
                include_stars,
            ))
        }),
    )
}

// ---------------------------------------------------------------------------
// Unit tests (pure grid logic; backend paths go through conformance)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn collected_series_reserve_once_and_stop_at_the_first_error() {
        let series = collect_series((0..33).map(Ok)).unwrap();
        assert_eq!(series, (0..33).collect::<Vec<_>>());
        assert_eq!(series.capacity(), 33);

        let mut visited = 0;
        let failed: Result<Vec<i32>> = collect_series((0..33).map(|row| {
            visited += 1;
            if row < 2 {
                Ok(row)
            } else {
                Err(crate::KerykeionError::InvalidConfiguration(row.to_string()))
            }
        }));
        assert!(failed.unwrap_err().to_string().contains('2'));
        assert_eq!(visited, 3);
    }

    /// Own a selected copy of host TZif data outside the checkout.
    /// The key may deliberately differ from the source file's ordinary key.
    struct GridTimezone {
        directory: std::path::PathBuf,
        file: std::path::PathBuf,
    }

    impl GridTimezone {
        /// Copy a real TZif once; absent host fixture data is an explicit setup failure.
        fn new(source: &str, key: &str) -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let directory = std::env::temp_dir().join(format!(
                "kerykeion-grid-zone-{}-{stamp}-{}",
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

        /// Supply only the owned directory, never an ambient or embedded fallback.
        fn paths(&self) -> crate::foundation::host_timezone::HostTimezonePaths {
            crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
                self.directory.as_os_str(),
            ))
        }
    }

    impl Drop for GridTimezone {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.directory);
        }
    }

    /// An explicit empty path must not use embedded UTC. Step zero still wins
    /// before any resolver read, and selected corrupt files are not absence.
    #[test]
    fn host_grid_keeps_zero_step_key_and_selected_data_error_order() {
        let mut req = request(
            wall(2024, 1, 1, 12, 0),
            wall(2024, 1, 3, 12, 0),
            StepType::Days,
            1,
        );
        let paths = crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
            std::ffi::OsStr::new(""),
        ));
        for key in ["Etc/UTC", "../UTC"] {
            req.tz_str = key.into();
            let reads = std::cell::Cell::new(0);
            let error = build_series_using(&req, |key| {
                reads.set(reads.get() + 1);
                grid_timezone(&paths, key)
            })
            .unwrap_err();
            assert!(matches!(error, KerykeionError::UnknownTimezone(ref value) if value == key));
            assert_eq!(reads.get(), 1);
        }
        req.step = 0;
        let reads = std::cell::Cell::new(0);
        let error = build_series_using(&req, |key| {
            reads.set(reads.get() + 1);
            grid_timezone(&paths, key)
        })
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("step must be a positive integer")
        );
        assert_eq!(reads.get(), 0);

        req.step = 1;
        req.tz_str = "Etc/UTC".into();
        let corrupt = GridTimezone::new("Etc/UTC", &req.tz_str);
        let fallback = GridTimezone::new("Etc/UTC", &req.tz_str);
        std::fs::write(&corrupt.file, b"invalid selected TZif").unwrap();
        let mut selected = corrupt.paths();
        selected.directories.push(fallback.directory.clone());
        let expected = selected.resolve(&req.tz_str).unwrap_err().to_string();
        let error = build_series_using(&req, |key| grid_timezone(&selected, key)).unwrap_err();
        assert_eq!(error, KerykeionError::InvalidConfiguration(expected));
    }

    /// Each day/hour/minute grid observes the same selected UTC+2 bytes for
    /// wall and aware endpoints, even after the selected file has been removed.
    #[test]
    fn host_grid_retains_one_owned_zone_for_every_sample_and_bound_shape() {
        for step_type in [StepType::Days, StepType::Hours, StepType::Minutes] {
            for aware in [false, true] {
                let input = GridTimezone::new("Etc/GMT-2", "Etc/UTC");
                let start = Utc.with_ymd_and_hms(2024, 1, 1, 10, 0, 0).unwrap();
                let stride = match step_type {
                    StepType::Days => chrono::Duration::days(1),
                    StepType::Hours => chrono::Duration::hours(1),
                    StepType::Minutes => chrono::Duration::minutes(1),
                };
                let end = start + stride * 2;
                let bound = |instant: DateTime<Utc>| {
                    if aware {
                        SeriesBound::Instant(instant)
                    } else {
                        SeriesBound::Wall(instant.naive_utc() + chrono::Duration::hours(2))
                    }
                };
                let req = request(bound(start), bound(end), step_type, 1);
                let paths = input.paths();
                let reads = std::cell::Cell::new(0);
                let series = build_series_using(&req, |key| {
                    reads.set(reads.get() + 1);
                    let zone = grid_timezone(&paths, key)?;
                    std::fs::remove_file(&input.file).unwrap();
                    Ok(zone)
                })
                .unwrap();
                assert_eq!(reads.get(), 1);
                assert_eq!(series.len(), 3);
                for (index, sample) in series.iter().enumerate() {
                    assert_eq!(sample.utc, start + stride * i32::try_from(index).unwrap());
                    assert_eq!(sample.date, format_sample_date(&sample.utc));
                }
                assert!(!input.file.exists());
            }
        }
    }

    /// Host-owned aliases retain existing explicit fold/gap and observer-LMT
    /// decisions; no sample reopens its file or resolves a bundled zone.
    #[test]
    fn host_grid_reuses_existing_fold_gap_and_lmt_services() {
        for (month, day) in [(3, 31), (10, 27)] {
            for is_dst in [false, true] {
                let input = GridTimezone::new("Europe/Rome", "Grid/Seasonal");
                let bound = wall(2024, month, day, 2, 30);
                let mut req = request(bound, bound, StepType::Days, 1);
                req.tz_str = "Grid/Seasonal".into();
                req.lng = 12.4964;
                req.is_dst = is_dst;
                let series = build_series_using(&req, |key| {
                    let zone = grid_timezone(&input.paths(), key)?;
                    std::fs::remove_file(&input.file).unwrap();
                    Ok(zone)
                })
                .unwrap();
                assert_eq!(series.len(), 1);
                assert_eq!(
                    series[0].utc,
                    Utc.with_ymd_and_hms(2024, month, day, u32::from(!is_dst), 30, 0)
                        .unwrap()
                );
            }
        }
        let input = GridTimezone::new("America/New_York", "Grid/Historical");
        let start = Utc.with_ymd_and_hms(1850, 1, 1, 4, 30, 0).unwrap();
        let mut req = request(
            SeriesBound::Instant(start),
            SeriesBound::Instant(start + chrono::Duration::days(2)),
            StepType::Days,
            1,
        );
        req.tz_str = "Grid/Historical".into();
        req.lng = -87.6;
        let series = build_series_using(&req, |key| {
            let zone = grid_timezone(&input.paths(), key)?;
            std::fs::remove_file(&input.file).unwrap();
            Ok(zone)
        })
        .unwrap();
        assert_eq!(series.len(), 3);
        assert_eq!(series[0].utc, start);
        assert_eq!(series[2].utc, start + chrono::Duration::days(2));
    }

    #[test]
    fn optional_dst_choice_accepts_unique_times_and_refuses_gaps_and_folds() {
        let input = GridTimezone::new("Europe/Rome", "Grid/Seasonal");
        let zone = grid_timezone(&input.paths(), "Grid/Seasonal").unwrap();
        let information = |_: &str| Ok(());
        let grid = |bound, step_type: &str| SeriesGridRequest {
            start: bound,
            end: bound,
            step_type: step_type.into(),
            step: 1,
            longitude: 12.4964,
            timezone: "Grid/Seasonal".into(),
            is_dst: false,
            max_days: None,
            max_hours: None,
            max_minutes: None,
        };
        for step_type in ["days", "hours", "minutes"] {
            let build = |bound| {
                build_grid_with_dst_using(
                    &grid(bound, step_type),
                    None,
                    |_| Ok(zone.clone()),
                    &information,
                    &mut |_| Ok(()),
                )
            };
            let series = build(wall(2024, 1, 1, 12, 0)).unwrap();
            assert_eq!(series[0].date, "2024-01-01T11:00:00+00:00");
            assert!(matches!(
                build(wall(2024, 3, 31, 2, 30)),
                Err(KerykeionError::NonexistentWallTime(_))
            ));
            assert!(matches!(
                build(wall(2024, 10, 27, 2, 30)),
                Err(KerykeionError::AmbiguousWallTime(_))
            ));
        }
        let instant = Utc.with_ymd_and_hms(2024, 10, 27, 1, 30, 0).unwrap();
        let wall = instant.naive_utc() + chrono::Duration::hours(1);
        assert!(matches!(
            resolve_sample_inputs_with_dst(
                &[(wall, None)],
                zone.clone(),
                12.4964,
                None,
                &information
            ),
            Err(KerykeionError::AmbiguousWallTime(_))
        ));
        let samples = resolve_sample_inputs_with_dst(
            &[(wall, Some(instant))],
            zone,
            12.4964,
            None,
            &information,
        )
        .unwrap();
        assert_eq!(samples[0].utc, instant);
        assert_eq!(samples[0].date, "2024-10-27T02:30:00+01:00");
    }

    fn wall(y: i32, m: u32, d: u32, h: u32, mi: u32) -> SeriesBound {
        SeriesBound::Wall(
            chrono::NaiveDate::from_ymd_opt(y, m, d)
                .unwrap()
                .and_hms_opt(h, mi, 0)
                .unwrap(),
        )
    }

    fn request(
        start: SeriesBound,
        end: SeriesBound,
        step_type: StepType,
        step: u32,
    ) -> EphemerisRequest {
        EphemerisRequest {
            start,
            end,
            step_type,
            step,
            tz_str: "Etc/UTC".to_owned(),
            ..EphemerisRequest::default()
        }
    }

    /// Compare each moving subject and its date with the explicit full-grid
    /// calculation. The fold is rejected before the first row without a choice.
    #[cfg(feature = "libephemeris")]
    #[test]
    fn series_iterator_preserves_subjects_and_wall_time_policy() {
        let backend = crate::LibEphemerisBackend::with_default_leb_file_in(
            None,
            Some("leb"),
            std::env::temp_dir().join("kerykeion-series-no-home"),
        )
        .unwrap();
        let request = EphemerisRequest {
            lat: 41.9,
            lng: 12.5,
            tz_str: "Europe/Rome".into(),
            active_fixed_stars: Some(vec!["Sirius".into()]),
            active_points: Some(vec![AstrologicalPoint::Sun, AstrologicalPoint::Moon]),
            calculate_dignities: true,
            is_dst: true,
            ..request(
                wall(2024, 10, 26, 2, 30),
                wall(2024, 10, 28, 2, 30),
                StepType::Days,
                1,
            )
        };
        assert!(iter_series_subjects(&backend, &request, None).is_err());
        let series = build_series(&request).unwrap();
        let paths = crate::foundation::host_timezone::HostTimezonePaths::from_environment();
        let expected = create_subjects_using(
            &sample_birth_template(&request),
            &series,
            &paths,
            &mut |data| create_subject(&backend, &data),
        )
        .unwrap();
        let mut rows = iter_series_subjects(&backend, &request, Some(true)).unwrap();
        assert_eq!(rows.len(), 3);
        for (instant, original) in series.into_iter().zip(expected) {
            let (actual, subject) = rows.next().unwrap().unwrap();
            assert_eq!(actual, instant);
            assert_eq!(subject, original);
        }
        assert!(rows.next().is_none());
    }

    #[test]
    fn daily_grid_renders_lmt_era_instants_at_observer_longitude() {
        // Pin `EphemerisDataFactory` probe (KERYKEION_BACKEND=swisseph,
        // read-only pin): aware UTC bounds in America's synthetic-LMT era
        // with an observer far from the zone meridian (Chicago longitude
        // under America/New_York) round-trip to the same UTC instants —
        // the days-branch origin renders through observer-longitude LMT
        // (`utc_to_local_with_longitude_lmt`), not the zone-meridian
        // placeholder a plain `astimezone` would use (54 min earlier
        // here, which would shift every sample to 05:24:22 UTC).
        let instant = |y: i32, m: u32, d: u32, h: u32, mi: u32| {
            SeriesBound::Instant(Utc.with_ymd_and_hms(y, m, d, h, mi, 0).single().unwrap())
        };
        let mut req = request(
            instant(1850, 1, 1, 4, 30),
            instant(1850, 1, 3, 4, 30),
            StepType::Days,
            1,
        );
        req.tz_str = "America/New_York".to_owned();
        req.lng = -87.6;
        let series = build_series(&req).unwrap();
        assert_eq!(series.len(), 3);
        let dates: Vec<&str> = series.iter().map(|s| s.date.as_str()).collect();
        assert_eq!(
            dates,
            [
                "1850-01-01T04:30:00+00:00",
                "1850-01-02T04:30:00+00:00",
                "1850-01-03T04:30:00+00:00",
            ]
        );
    }

    #[test]
    fn daily_grid_counts_inclusive_endpoints() {
        let series = build_series(&request(
            wall(2024, 1, 1, 0, 0),
            wall(2024, 1, 3, 0, 0),
            StepType::Days,
            1,
        ))
        .unwrap();
        assert_eq!(series.len(), 3);
        assert_eq!(series[0].date, "2024-01-01T00:00:00+00:00");
        assert_eq!(series[2].date, "2024-01-03T00:00:00+00:00");
    }

    #[test]
    fn daily_step_two_skips_every_other_wall_date() {
        let series = build_series(&request(
            wall(2024, 1, 1, 12, 0),
            wall(2024, 1, 5, 12, 0),
            StepType::Days,
            2,
        ))
        .unwrap();
        let dates: Vec<&str> = series.iter().map(|s| s.date.as_str()).collect();
        assert_eq!(
            dates,
            [
                "2024-01-01T12:00:00+00:00",
                "2024-01-03T12:00:00+00:00",
                "2024-01-05T12:00:00+00:00",
            ]
        );
    }

    #[test]
    fn daily_grid_keeps_every_local_date_across_a_dst_day() {
        // Europe/Rome 2024-03-31 is 23 h long in UTC; a UTC-stepped grid
        // would drop or mistime 2024-04-01, the wall-stepped grid keeps it.
        let mut req = request(
            wall(2024, 3, 30, 12, 0),
            wall(2024, 4, 2, 12, 0),
            StepType::Days,
            1,
        );
        req.tz_str = "Europe/Rome".to_owned();
        req.lng = 12.4964;
        let series = build_series(&req).unwrap();
        assert_eq!(series.len(), 4);
        // The DST Sunday sample keeps its wall time with the pre-transition offset.
        assert_eq!(series[1].date, "2024-03-31T10:00:00+00:00");
        assert_eq!(series[2].date, "2024-04-01T10:00:00+00:00");
    }

    #[test]
    fn hourly_grid_steps_in_utc_and_stays_monotonic_through_the_fold() {
        // Europe/Rome 2024-10-27 repeats 02:00-03:00 (CEST→CET); the end
        // wall time resolves with the smaller offset (CET) under is_dst =
        // false, and UTC stepping never duplicates or reorders instants.
        let mut req = request(
            wall(2024, 10, 27, 0, 0),
            wall(2024, 10, 27, 6, 0),
            StepType::Hours,
            1,
        );
        req.tz_str = "Europe/Rome".to_owned();
        req.lng = 12.4964;
        let series = build_series(&req).unwrap();
        // 00:00 CEST (22:00 UTC) .. 06:00 CET (05:00 UTC): 8 samples.
        assert_eq!(series.len(), 8);
        let mut prev = series[0].utc;
        for sample in series.iter().skip(1) {
            assert_eq!((sample.utc - prev).num_seconds(), 3600);
            prev = sample.utc;
        }
    }

    #[test]
    fn hourly_grid_uses_floor_semantics() {
        // 90 minutes span hourly → floor(1.5) + 1 = 2 samples.
        let series = build_series(&request(
            wall(2024, 1, 1, 0, 0),
            wall(2024, 1, 1, 1, 30),
            StepType::Hours,
            1,
        ))
        .unwrap();
        assert_eq!(series.len(), 2);
    }

    #[test]
    fn inverted_range_reports_no_dates() {
        let err = build_series(&request(
            wall(2024, 1, 3, 0, 0),
            wall(2024, 1, 1, 0, 0),
            StepType::Days,
            1,
        ))
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "Invalid birth date/time component: No dates found. Check the date range and step values."
        );
    }

    #[test]
    fn inverted_sub_step_hourly_range_reports_no_dates() {
        // A -30 minute span floors to -1, sizing the series at zero samples
        // instead of one out-of-window point (source floor() guard).
        let err = build_series(&request(
            wall(2024, 1, 1, 1, 0),
            wall(2024, 1, 1, 0, 30),
            StepType::Hours,
            1,
        ))
        .unwrap_err();
        assert!(err.to_string().contains("No dates found"));
    }

    #[test]
    fn zero_step_is_rejected() {
        let err = build_series(&request(
            wall(2024, 1, 1, 0, 0),
            wall(2024, 1, 2, 0, 0),
            StepType::Days,
            0,
        ))
        .unwrap_err();
        assert!(err.to_string().contains("step must be a positive integer"));
    }

    #[test]
    fn caps_fire_before_materializing() {
        let mut req = request(
            wall(2024, 1, 1, 0, 0),
            wall(2024, 1, 10, 0, 0),
            StepType::Days,
            1,
        );
        req.max_days = Some(5);
        let err = build_series(&req).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Invalid birth date/time component: Too many days: 10 > 5. To prevent this error, set max_days to a higher value or reduce the date range."
        );
    }

    #[test]
    fn disabled_caps_allow_long_series() {
        let mut req = request(
            wall(2024, 1, 1, 0, 0),
            wall(2024, 1, 10, 0, 0),
            StepType::Days,
            1,
        );
        req.max_days = None;
        assert_eq!(build_series(&req).unwrap().len(), 10);
    }

    #[test]
    fn step_type_literals_round_trip() {
        assert_eq!(StepType::parse("days").unwrap(), StepType::Days);
        assert_eq!(StepType::parse("hours").unwrap(), StepType::Hours);
        assert_eq!(StepType::parse("minutes").unwrap(), StepType::Minutes);
        assert_eq!(StepType::Days.as_str(), "days");
        assert!(StepType::parse("weeks").is_err());
    }

    #[test]
    fn minute_grid_counts() {
        let series = build_series(&request(
            wall(2024, 1, 1, 0, 0),
            wall(2024, 1, 1, 0, 5),
            StepType::Minutes,
            2,
        ))
        .unwrap();
        assert_eq!(series.len(), 3);
        assert_eq!(series[1].date, "2024-01-01T00:02:00+00:00");
    }

    #[test]
    fn ce_instant_decomposes_to_exact_utc_fields() {
        let utc = Utc
            .with_ymd_and_hms(2024, 3, 31, 10, 0, 0)
            .single()
            .unwrap();
        assert_eq!(
            birth_fields_for_utc_instant(&utc, 12.4964),
            (2024, 3, 31, 10, 0, 0)
        );
    }

    #[test]
    fn sample_rings_default_like_pin() {
        // `EphemerisDictModel` gives `fixed_stars`, `ephemeris_warnings`
        // and `polar_house_fallbacks` empty-list defaults, so a document
        // omitting those keys still validates (probed live at the pin).
        // The Rust sample must accept the same shape.
        let sample: EphemerisSample = serde_json::from_value(serde_json::json!({
            "date": "2024-01-01T00:00:00+00:00",
            "planets": [],
            "houses": [],
        }))
        .unwrap();
        assert!(sample.fixed_stars.as_ref().is_some_and(Vec::is_empty));
        assert!(sample.ephemeris_warnings.is_empty());
        assert!(sample.polar_house_fallbacks.is_empty());
    }
}

#[cfg(test)]
mod stored_sample_fixed_star_admission {
    use super::EphemerisSample;
    use serde_json::{Value, json};

    fn document() -> Value {
        json!({"date":"owned sample", "planets":[], "houses":[]})
    }

    #[test]
    fn stored_sample_fixed_star_default_is_a_present_empty_list() {
        let sample: EphemerisSample = serde_json::from_value(document()).unwrap();
        assert_eq!(sample.fixed_stars.as_deref(), Some([].as_slice()));
        let canonical = serde_json::to_value(&sample).unwrap();
        assert_eq!(canonical["fixed_stars"], json!([]));
        assert_eq!(canonical["ephemeris_warnings"], json!([]));
        assert_eq!(canonical["polar_house_fallbacks"], json!([]));
        let restored: EphemerisSample = serde_json::from_value(canonical).unwrap();
        assert_eq!(restored, sample);
    }

    #[test]
    fn stored_sample_fixed_star_lists_preserve_order_and_duplicates() {
        let subject: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-report/subject_enriched.input.json"
        )))
        .unwrap();
        let points = json!([subject["sun"], subject["moon"], subject["sun"]]);
        let expected: Vec<crate::foundation::models::ChartPoint> =
            serde_json::from_value(points.clone()).unwrap();
        let mut input = document();
        input["fixed_stars"] = points;
        let sample: EphemerisSample = serde_json::from_value(input.clone()).unwrap();
        assert_eq!(sample.fixed_stars.as_ref(), Some(&expected));
        let canonical = serde_json::to_value(&sample).unwrap();
        assert_eq!(
            canonical["fixed_stars"],
            serde_json::to_value(&expected).unwrap()
        );
        let list: Vec<EphemerisSample> =
            serde_json::from_value(json!([document(), input, document()])).unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].fixed_stars.as_deref(), Some([].as_slice()));
        assert_eq!(list[1], sample);
        assert_eq!(list[2].fixed_stars.as_deref(), Some([].as_slice()));
    }

    #[test]
    fn stored_sample_fixed_star_null_and_wrong_shapes_stay_invalid() {
        for raw in [
            Value::Null,
            json!(true),
            json!(0),
            json!(""),
            json!({}),
            json!([null]),
        ] {
            let mut input = document();
            input["fixed_stars"] = raw;
            assert!(serde_json::from_value::<EphemerisSample>(input).is_err());
        }
        let mut explicit = document();
        explicit["fixed_stars"] = json!([]);
        let sample: EphemerisSample = serde_json::from_value(explicit).unwrap();
        assert_eq!(sample.fixed_stars.as_deref(), Some([].as_slice()));
        for field in ["date", "planets", "houses"] {
            let mut missing = document();
            missing.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<EphemerisSample>(missing).is_err(),
                "{field}"
            );
            let mut null = document();
            null[field] = Value::Null;
            assert!(
                serde_json::from_value::<EphemerisSample>(null).is_err(),
                "{field}"
            );
        }
        for field in ["ephemeris_warnings", "polar_house_fallbacks"] {
            let mut input = document();
            input[field] = Value::Null;
            assert!(
                serde_json::from_value::<EphemerisSample>(input).is_err(),
                "{field}"
            );
        }
    }
}
