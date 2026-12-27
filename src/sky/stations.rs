//! Planetary retrograde/direct stations and retrograde periods over a date range.
//!
//! Sources at the pinned source: `kerykeion.retrograde_stations.factory`
//! (`RetrogradeStationFactory.from_iso_range` / `from_julian_day` /
//! `retrograde_periods_from_iso_range` / `retrograde_periods_from_julian_day`,
//! `StationModel`, `RetrogradeStationsCollectionModel`,
//! `RetrogradePeriodModel`, `RetrogradePeriodsCollectionModel`, the private
//! `_scan_planet` / `_bisect_station` / `_scan_edges` /
//! `_fold_retrograde_periods` helpers and the module constants),
//! `kerykeion.predictive.utils` (`is_iso_date_only`, `validate_julian_bounds`,
//! `validate_julian_day`, `jd_to_iso_utc`), `kerykeion.utilities.core`
//! (`datetime_to_julian`, `get_kerykeion_point_from_degree`) and the zodiac
//! validator shared with `VoidOfCourseMoonFactory`.
//!
//! A *station* is the instant a planet's apparent longitudinal motion
//! reverses: a **retrograde station** (SR) when it turns from direct to
//! retrograde, a **direct station** (SD) when it turns back. At that instant
//! the longitudinal speed passes through zero. There is no station primitive
//! shared by both ephemeris engines, so — like the lunation factory — this
//! stays backend-agnostic: it samples the longitudinal speed across the range
//! and, on every sign change of that speed, bisects to the zero crossing.
//! Speed sign changes are weeks apart even for Mercury, so the 7-day sample
//! step never skips one.
//!
//! # Layering
//!
//! The engine (scan + bisection + period fold) is generic over
//! [`StationEphemeris`]: tropical longitudinal speeds for the search plus
//! chart-zodiac longitudes for the reported signs. Unit tests run against a
//! closed-form linear stub while production runs go through [`BackendSpeeds`],
//! the [`PositionService`] adapter used by the backend conformance suite. The
//! engine itself performs no I/O and holds no global state.
//!
//! # Deliberate adaptations (documented, never silent)
//!
//! * All factory failures surface as [`KerykeionError::InvalidConfiguration`]
//!   carrying the source text verbatim. The source raises `KerykeionException`
//!   for contract/backend failures and bare `ValueError` for bad planet
//!   names, non-finite bounds and oversized ranges; the verbatim-text variant
//!   is the closest mapping (same convention as the orb-policy and lunation
//!   ports).
//! * `planets`/`zodiac_type`/`sidereal_mode` stay raw strings (not parsed
//!   enums) so unknown values reproduce the source messages
//!   (`Unknown or non-stationing planets: ...`, `Unknown zodiac_type: 'Foo'
//!   ...`, `Unknown sidereal_mode: 'BOGUS'.`). The sidereal check uses the
//!   parsed [`SiderealMode`] set (the 48 declared modes) instead
//!   of a backend `hasattr` probe; the `USER` refusal names
//!   `RetrogradeStationFactory`, exactly like the source.
//! * ISO entry points consume the shared native civil parser and date-only
//!   predicate. Both the binding and standalone factories use the same typed
//!   admission and scan kernels; no host serializer or object policy runs.
//! * `iso_utc`/`start`/`end` mirror `predictive.jd_to_iso_utc` (proleptic
//!   Gregorian fields even for BCE instants, nearest-second rounding with
//!   24:00:00 rollover via a +0.5 s re-decomposition, extended-year sign for
//!   negative years, seconds resolution with a `Z` suffix).
//! * `degree`/`ecliptic_longitude` use the internal `round_half_even` helper, mirroring the
//!   source `round(x, 6)` (see [`crate::techniques::primary_directions`] for the known
//!   ~1-ulp decimal-expansion limitation, unreachable from float longitudes
//!   outside exactly representable dyadics).

mod search;

use serde::{Deserialize, Serialize};

use crate::backend::{PositionRequest, PositionService};
use crate::configuration::settings::BodyId;
#[cfg(test)]
use crate::foundation::enums::Sign;
use crate::foundation::enums::ZodiacType;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::{Perspective, SiderealMode};

// ---------------------------------------------------------------------------
// Search constants (source module level)
// ---------------------------------------------------------------------------

/// Sampling step (days). Stations of the same planet are ≥ ~3 weeks apart
/// (even Mercury), so a week-long step still never brackets two stations.
const SAMPLE_STEP_DAYS: f64 = 7.0;

/// Bisection iterations: sub-millisecond on a 7-day bracket — the ISO output
/// is rounded to the second, so further halvings buy nothing.
const BISECTION_ITERS: usize = 30;

/// Backstop on samples per scan (~38,000 years at the 7-day step). Ranges
/// that would exceed it are rejected explicitly rather than silently
/// truncated.
const MAX_SAMPLES: usize = 2_000_000;

/// A station within the solver's own resolution of a range bound IS that
/// bound. A twentieth of a second is far coarser than the bisection's error
/// and twenty times finer than the second the ISO output resolves.
const EDGE_TOL_DAYS: f64 = 0.05 / 86_400.0;

// ---------------------------------------------------------------------------
// Planet vocabulary (source `_STATION_PLANETS` / `_PLANET_IDS`)
// ---------------------------------------------------------------------------

/// A stationing body: source name, native ephemeris id and point vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StationBody {
    /// Source planet name (`"Mercury"` … `"Pluto"`, `"Chiron"`).
    pub name: &'static str,
    /// Native ephemeris identifier (source `POINT_NUMBER_MAP` values).
    pub id: BodyId,
    /// Point vocabulary for backend requests and point construction.
    pub point: AstrologicalPoint,
}

/// Default scan set: the eight non-luminary planets (source
/// `_STATION_PLANETS`). The Sun and Moon never station.
///
/// The default scan includes Pluto, matching the eight entries in the source list.
pub const STATION_PLANETS: [StationBody; 8] = [
    StationBody {
        name: "Mercury",
        id: BodyId(2),
        point: AstrologicalPoint::Mercury,
    },
    StationBody {
        name: "Venus",
        id: BodyId(3),
        point: AstrologicalPoint::Venus,
    },
    StationBody {
        name: "Mars",
        id: BodyId(4),
        point: AstrologicalPoint::Mars,
    },
    StationBody {
        name: "Jupiter",
        id: BodyId(5),
        point: AstrologicalPoint::Jupiter,
    },
    StationBody {
        name: "Saturn",
        id: BodyId(6),
        point: AstrologicalPoint::Saturn,
    },
    StationBody {
        name: "Uranus",
        id: BodyId(7),
        point: AstrologicalPoint::Uranus,
    },
    StationBody {
        name: "Neptune",
        id: BodyId(8),
        point: AstrologicalPoint::Neptune,
    },
    StationBody {
        name: "Pluto",
        id: BodyId(9),
        point: AstrologicalPoint::Pluto,
    },
];

/// Opt-in stationing body (source `_PLANET_IDS["Chiron"]`): accepted on
/// request so the default output stays the eight classical/modern planets.
pub const CHIRON: StationBody = StationBody {
    name: "Chiron",
    id: BodyId(15),
    point: AstrologicalPoint::Chiron,
};

/// Look up a planet name in the stationing set (`None` for unknown or
/// non-stationing names — the Sun and Moon included).
pub fn station_body(name: &str) -> Option<StationBody> {
    if name == CHIRON.name {
        return Some(CHIRON);
    }
    STATION_PLANETS
        .iter()
        .find(|body| body.name == name)
        .copied()
}

/// Resolve the `planets` argument: `None` selects the default eight; an
/// explicit list is validated, deduplicated (order-preserving) and resolved.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the verbatim source
/// `ValueError` text for unknown or non-stationing names.
pub fn resolve_planets(planets: Option<&[&str]>) -> Result<Vec<StationBody>> {
    search::resolve(planets)
}

// ---------------------------------------------------------------------------
// Ephemeris contract
// ---------------------------------------------------------------------------

/// Longitudinal speeds and longitudes backing the station scan.
///
/// The speed search is tropical-only (the source solver hard-codes
/// `FLG_SWIEPH` even inside a sidereal session), so station *instants* are
/// zodiac-independent; the reported signs come from the chart-zodiac
/// longitudes (which carry the session `FLG_SIDEREAL` under a sidereal
/// zodiac). Speeds are decimal degrees/day (negative = retrograde);
/// longitudes are decimal degrees. Failures propagate — the engine never
/// substitutes zeros — and the factory normalizes mid-scan failures into its
/// documented messages.
pub trait StationEphemeris {
    /// Tropical geocentric longitudinal speed (deg/day) at a Julian Day.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError`] when the backend cannot serve the speed
    /// (out of range, missing data, ...).
    fn speed_tropical(&self, julian_day: f64, body: StationBody) -> Result<f64>;

    /// Chart-zodiac geocentric ecliptic longitude (degrees) at a Julian Day
    /// (identical to tropical unless the factory runs sidereal).
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError`] when the backend cannot serve the position
    /// (out of range, missing data, ...).
    fn longitude_chart(&self, julian_day: f64, body: StationBody) -> Result<f64>;

    /// Format one UT instant through the same captured calendar.
    fn iso_utc(&self, julian_day: f64) -> Result<String> {
        crate::techniques::predictive::jd_to_iso_utc(julian_day)
    }
    /// Proof that the search may skip reads whose outcome is already decided.
    ///
    /// See [`ContinuousMotion`](crate::backend::ContinuousMotion) before forwarding
    /// the proof of another service.
    ///
    /// The bisection then proves most directions from earlier reads and the
    /// largest acceleration of the body. Defaults to `None`, which reads every
    /// sample in the original order.
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<crate::backend::ContinuousMotion> {
        let _ = (range, complete_reads);
        None
    }
    /// Whether an optional outside-bound probe may be unavailable.
    fn edge_error_recoverable(&self) -> bool {
        true
    }
    /// Normalize a failed speed/longitude lookup at its actual UT instant.
    fn calculation_failure(&self, julian_day: f64, error: KerykeionError) -> KerykeionError {
        KerykeionError::InvalidConfiguration(failure_message(julian_day, &error))
    }
}

/// [`StationEphemeris`] over a [`PositionService`] backend.
///
/// Issues one geocentric longitude/speed projection per lookup with the factory's
/// zodiac/sidereal configuration for the chart longitudes (mirroring the
/// source session flags: `FLG_SPEED` plus `FLG_SIDEREAL` for sidereal
/// zodiacs) and a tropical request for the speed search. No observer, no
/// custom ayanamsa (the `USER` mode is refused upstream).
pub struct BackendSpeeds<'a, B: PositionService + ?Sized> {
    /// Engine answering the lookups.
    pub backend: &'a B,
    /// Zodiac of the reported station longitudes.
    pub zodiac: ZodiacType,
    /// Sidereal mode (sidereal charts; never `USER` here).
    pub sidereal: Option<SiderealMode>,
}

impl<B: PositionService + ?Sized> BackendSpeeds<'_, B> {
    /// Build a provider over `backend` with the validated chart configuration.
    pub fn new(
        backend: &B,
        zodiac: ZodiacType,
        sidereal: Option<SiderealMode>,
    ) -> BackendSpeeds<'_, B> {
        BackendSpeeds {
            backend,
            zodiac,
            sidereal,
        }
    }

    fn request(
        &self,
        julian_day: f64,
        body: StationBody,
        zodiac: ZodiacType,
        sidereal: Option<SiderealMode>,
    ) -> PositionRequest {
        PositionRequest {
            julian_day,
            body: body.id,
            point: body.point,
            zodiac,
            sidereal,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        }
    }
}

impl<B: PositionService + ?Sized> StationEphemeris for BackendSpeeds<'_, B> {
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<crate::backend::ContinuousMotion> {
        self.backend.continuous_motion(range, complete_reads)
    }

    fn speed_tropical(&self, julian_day: f64, body: StationBody) -> Result<f64> {
        Ok(self
            .backend
            .ecliptic_longitude_speed(&self.request(julian_day, body, ZodiacType::Tropical, None))?
            .1)
    }

    fn longitude_chart(&self, julian_day: f64, body: StationBody) -> Result<f64> {
        Ok(self
            .backend
            .ecliptic_longitude_speed(&self.request(julian_day, body, self.zodiac, self.sidereal))?
            .0)
    }
}

// ---------------------------------------------------------------------------
// Output models
// ---------------------------------------------------------------------------

/// Station kind: retrograde station (direct → retrograde) or direct station
/// (retrograde → direct).
///
/// Source factory classifications use the `"SR"` / `"SD"` spellings. Stored
/// StationModel metadata separately retains its unrestricted string value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StationKind {
    /// Retrograde station: the planet turns from direct to retrograde.
    #[serde(rename = "SR")]
    Sr,
    /// Direct station: the planet turns from retrograde back to direct.
    #[serde(rename = "SD")]
    Sd,
}

impl StationKind {
    /// Source code (`"SR"` / `"SD"`).
    pub fn name(self) -> &'static str {
        match self {
            StationKind::Sr => "SR",
            StationKind::Sd => "SD",
        }
    }
}

/// A single planetary station (motion reversal).
///
/// Source: `StationModel` (`planet`, `station_type`, `julian_day`,
/// `iso_utc`, `sign`, `sign_num`, `degree`, `ecliptic_longitude` — same
/// field names and order). Stored values use the shared numeric reader without
/// calling the search or recalculating coordinates. Labels are plain strings
/// and sign ordinals use checked signed-i64 metadata, independently of the
/// calculation's StationKind, Sign and zero-based sign-number domains.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Station {
    /// Planet name (source `AstrologicalPoint` vocabulary).
    pub planet: String,
    /// Recorded station label; calculations emit `SR` or `SD`.
    pub station_type: String,
    /// Julian Day (UT) of the exact station.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub julian_day: f64,
    /// ISO 8601 UTC datetime of the exact station.
    pub iso_utc: String,
    /// Recorded sign label; calculations emit the canonical three-letter code.
    pub sign: String,
    /// Recorded signed sign ordinal; calculations emit 0 (Aries) through 11.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub sign_num: i64,
    /// Degree within the sign (0–30).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub degree: f64,
    /// Absolute ecliptic longitude (0–360).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub ecliptic_longitude: f64,
}

/// Ordered stations within a Julian Day range.
///
/// Source: `RetrogradeStationsCollectionModel` (`start_jd`, `end_jd`,
/// `stations`). All three fields are required; shared numeric admission reads
/// the two bounds without range guards, sorting or timestamp normalization.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StationsCollection {
    /// Requested range start (Julian Day, UT).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub start_jd: f64,
    /// Requested range end (Julian Day, UT).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub end_jd: f64,
    /// Stations in chronological order.
    pub stations: Vec<Station>,
}

/// One span of retrograde motion, clipped to the requested range.
///
/// Source: `RetrogradePeriodModel`. `start` is a retrograde station (or the
/// range start, flagged), `end` a direct station (or the range end,
/// flagged). Periods carry no sign: station instants are zodiac-independent.
/// Stored bounds and clipping flags reuse shared scalar admission without
/// folding stations or validating a chronology. All fields remain required.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetrogradePeriod {
    /// Planet name (source `AstrologicalPoint` vocabulary).
    pub planet: String,
    /// Julian Day (UT) the retrograde motion begins (clipped to the range start).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub start_jd: f64,
    /// Julian Day (UT) the retrograde motion ends (clipped to the range end).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub end_jd: f64,
    /// ISO 8601 UTC of `start_jd`.
    pub start: String,
    /// ISO 8601 UTC of `end_jd`.
    pub end: String,
    /// True when the planet was already retrograde at the range start.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub start_clipped: bool,
    /// True when the planet is still retrograde at the range end.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub end_clipped: bool,
}

/// Retrograde spans of every requested planet across a Julian Day range.
///
/// Source: `RetrogradePeriodsCollectionModel` (`start_jd`, `end_jd`,
/// `periods`). All fields remain required; stored bounds and list order are
/// admitted independently of the factory's range and chronological policy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetrogradePeriodsCollection {
    /// Requested range start (Julian Day, UT).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub start_jd: f64,
    /// Requested range end (Julian Day, UT).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub end_jd: f64,
    /// Retrograde periods (per-planet chronological order).
    pub periods: Vec<RetrogradePeriod>,
}

// ---------------------------------------------------------------------------
// Zodiac validation (source `retrograde_stations/factory.py::_validate_zodiac`)
// ---------------------------------------------------------------------------

/// Validated zodiac configuration for the station scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZodiacConfig {
    /// Tropical or sidereal reported longitudes.
    pub zodiac: ZodiacType,
    /// Ayanamsa for sidereal runs (never `USER` here).
    pub sidereal: Option<SiderealMode>,
}

/// Check a search frame against this factory's supported sidereal modes.
///
/// # Errors
/// Sidereal searches require an explicit mode and do not support USER.
fn validate_zodiac(
    zodiac_type: ZodiacType,
    sidereal_mode: Option<SiderealMode>,
) -> Result<ZodiacConfig> {
    let sidereal = crate::techniques::predictive::search_sidereal_mode(
        zodiac_type,
        sidereal_mode,
        "RetrogradeStationFactory",
    )?;
    Ok(ZodiacConfig {
        zodiac: zodiac_type,
        sidereal,
    })
}

// ---------------------------------------------------------------------------
// Range guards (canonical: [`crate::techniques::predictive`])
// ---------------------------------------------------------------------------

/// Reject ranges too long to scan (source `_ensure_scannable`).
///
/// A caller must never receive a silently truncated result whose `end_jd`
/// still claims the full requested range.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the verbatim source text
/// (the source raises `ValueError`).
#[cfg(test)]
fn ensure_scannable(start_jd: f64, end_jd: f64) -> Result<()> {
    search::ensure(start_jd, end_jd)
}

// ---------------------------------------------------------------------------
// ISO range parsing (source `from_iso_range` + `predictive.is_iso_date_only`)
// ---------------------------------------------------------------------------

/// A parsed ISO range bound: civil fields plus offset.
///
/// Same documented subset as the void-of-course and lunation factories:
/// extended calendar dates (`YYYY-MM-DD`, strict 4/2/2 digits) and basic
/// dates (`YYYYMMDD`), with an optional time part introduced by a single
/// separator character (`T`, `t`, space — mirroring the source, which accepts
/// any single character there): `HH:MM` with optional `:SS` and an optional
/// `.`/`,` fraction (1–6 digits), plus an optional `Z`/`z` or numeric offset
/// (`±HH[:MM[:SS]]`, `±HHMM`). Gregorian validity (including leap days) is
/// enforced; years are restricted to 1–9999.
#[cfg(test)]
struct ParsedBound {
    moment: crate::foundation::time::IsoDisplayMoment,
}
#[cfg(test)]
fn parse_iso_bound(value: &str) -> Result<ParsedBound> {
    Ok(ParsedBound {
        moment: crate::foundation::time::parse_iso_display_moment(
            value,
            crate::foundation::time::IsoDisplayProfile::Python312,
        )?,
    })
}
#[cfg(test)]
fn bound_to_julian_day(bound: &ParsedBound, end_of_day: bool) -> f64 {
    search::moment_jd(bound.moment, end_of_day).expect("checked ordinary parser fixture")
}

// ---------------------------------------------------------------------------
// ISO timestamp (source `predictive/utils.py::jd_to_iso_utc`)
// ---------------------------------------------------------------------------

/// Format a Julian Day (UT) as an ISO 8601 UTC string with seconds.
///
/// Proleptic Gregorian fields for every instant (the source decomposes with
/// `ephe.revjul` in `GREG_CAL`, never the Julian branch — so a BCE *event*
/// timestamp is standards-conformant, unlike BCE *natal* dates which use the
/// historical Julian convention). Rounds to the nearest second; an instant
/// that rounds up to 24:00:00 rolls over to 00:00:00 of the next calendar
/// day rather than clamping. Negative (BCE) years carry an extended-year
/// sign; the suffix is always `Z`.
///
/// # Errors
/// Propagates the canonical calendar failure for nonfinite UT Julian days or
/// dates whose civil year exceeds native i32 capacity; no fallback is emitted.
#[cfg(test)]
fn jd_to_iso_utc(jd: f64) -> Result<String> {
    crate::techniques::predictive::jd_to_iso_utc(jd)
}

// ---------------------------------------------------------------------------
// Station engine (source `_speed` / `_bisect_station` / `_scan_planet`)
// ---------------------------------------------------------------------------

/// Bisect `[a, b]` (speed sign differs at the ends) to the speed zero.
///
/// Mirrors `_bisect_station` exactly, including the exact-zero early return
/// and the `sa` update on the upper half only.
#[cfg(test)]
fn bisect_station<E: StationEphemeris + ?Sized>(
    ephemeris: &E,
    body: StationBody,
    a: f64,
    b: f64,
) -> Result<f64> {
    search::bisect(ephemeris, body, a, b)
}

/// Walk the range for one planet, bisecting each speed sign change.
///
/// Mirrors `_scan_planet`: a sign change in speed brackets a station; an
/// endpoint speed of exactly 0.0 is the station itself. A boundary zero is
/// claimed on `next` (not `prev`) so a zero shared by two intervals counts
/// once — except the very first sample, which no earlier interval can claim
/// and is classified from the following motion instead of dropped.
#[cfg(test)]
fn scan_planet<E: StationEphemeris + ?Sized>(
    ephemeris: &E,
    body: StationBody,
    start_jd: f64,
    end_jd: f64,
) -> Result<Vec<Station>> {
    search::scan(ephemeris, body, start_jd, end_jd)
}

// ---------------------------------------------------------------------------
// Retrograde periods (source `_scan_edges` / `_fold_retrograde_periods`)
// ---------------------------------------------------------------------------

/// Stations within [`EDGE_TOL_DAYS`] just outside either bound — an instant
/// this very factory reported, which bisection may leave a hair to either
/// side of the true zero — so the fold can treat them as sitting on the
/// bound. That sliver is a twentieth of a second (0.05 s), ten times the
/// bisection's own error and twenty times finer than the second the ISO
/// output resolves. Scanned apart from the range so the in-range brackets, hence the
/// in-range instants, stay exactly those of [`RetrogradeStationFactory::from_julian_day`].
/// At the very edge of the ephemeris that sliver does not exist and the
/// bound stands. A station the range scan already holds is not reported
/// twice.
#[cfg(test)]
fn scan_edges<E: StationEphemeris + ?Sized>(
    ephemeris: &E,
    body: StationBody,
    start_jd: f64,
    end_jd: f64,
    found: &[Station],
) -> Result<Vec<Station>> {
    search::edges(ephemeris, body, start_jd, end_jd, found)
}

/// Turn the motion state at the range start plus the scanned stations into
/// retrograde spans: SR opens, SD closes, the edges clip — unless a station
/// sits on the edge, which then opens or closes the span unclipped. Only an
/// empty span is dropped; a span is as short as the range makes it.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the verbatim source text
/// when the stations do not alternate (SR while already retrograde, SD
/// while direct) — an internal invariant, unreachable from a consistent
/// scan. Checked timestamp failures at either UT-day endpoint propagate for
/// nonfinite dates or years beyond native calendar capacity.
#[cfg(test)]
fn fold_retrograde_periods(
    name: &str,
    retro_at_start: bool,
    stations: &[Station],
    start_jd: f64,
    end_jd: f64,
) -> Result<Vec<RetrogradePeriod>> {
    search::fold(
        &NativeCalendar,
        name,
        retro_at_start,
        stations,
        start_jd,
        end_jd,
    )
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// Find planetary retrograde/direct stations within a date range.
///
/// Source: `RetrogradeStationFactory` in `retrograde_stations/factory.py`.
/// Results are ordered chronologically. The data-backed class example in the
/// source docstring has no doctest counterpart here (factory examples need a
/// backend). The executable doctests below
/// pin the backend-free arms instead.
pub struct RetrogradeStationFactory;

impl RetrogradeStationFactory {
    /// Find stations between two ISO date(time) strings (treated as UTC).
    ///
    /// A date-only `start_date` resolves to 00:00 UTC; a date-only `end_date`
    /// means "through the end of that UTC day".
    /// `planets` selects a subset of the stationing names (`None` scans the
    /// default Mercury…Pluto; an explicit empty list scans none; `"Chiron"`
    /// is accepted on request). `zodiac_type` is `"Tropical"` or
    /// `"Sidereal"`: a station is the instant longitudinal speed passes
    /// through zero, computed in the tropical frame, so the station TIMES
    /// are zodiac-independent — only the reported signs shift under a
    /// sidereal zodiac. Malformed bounds fail with the source range template
    /// rendering both inputs with single quotes (the source `{start!r}`
    /// style; Rust `{:?}` would emit double quotes).
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] with the source template for
    /// malformed ISO bounds, and the `from_julian_day` errors below.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use kerykeion_core::backend::{
    ///     EclipticPosition, EngineId, EphemerisSource, PositionRequest, PositionService,
    ///     PrecisionClass,
    /// };
    /// use kerykeion_core::foundation::error::Result;
    /// use kerykeion_core::foundation::enums::ZodiacType;
    /// use kerykeion_core::sky::stations::RetrogradeStationFactory;
    ///
    /// struct Unused;
    ///
    /// impl PositionService for Unused {
    ///     fn engine(&self) -> EngineId {
    ///         EngineId::External("example")
    ///     }
    ///     fn position(&self, _request: &PositionRequest) -> Result<EclipticPosition> {
    ///         panic!("an inverted range scans nothing and never queries the backend")
    ///     }
    /// }
    ///
    /// let collection = RetrogradeStationFactory::from_iso_range(
    ///     &Unused,
    ///     "2026-02-01",
    ///     "2026-01-01",
    ///     None,
    ///     ZodiacType::Tropical,
    ///     None,
    /// )
    /// .unwrap();
    /// assert!(collection.stations.is_empty());
    /// ```
    pub fn from_iso_range<B: PositionService + ?Sized>(
        backend: &B,
        start_date: &str,
        end_date: &str,
        planets: Option<&[&str]>,
        zodiac_type: ZodiacType,
        sidereal_mode: Option<SiderealMode>,
    ) -> Result<StationsCollection> {
        let (start_jd, end_jd) = iso_bounds(start_date, end_date)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
        let request = prepare_search(start_jd, end_jd, planets, zodiac_type, sidereal_mode)
            .map_err(StationAdmissionError::into_inner)?;
        let provider = BackendSpeeds::new(backend, request.config.zodiac, request.config.sidereal);
        request.stations(&provider)
    }

    /// Find all stations in `[start_jd, end_jd]`, ordered chronologically.
    ///
    /// `planets` selects a subset of the stationing names (`None` scans the
    /// default Mercury…Pluto; an explicit empty list scans nothing). The
    /// speed-zero search stays tropical while the reported signs come from
    /// the chart zodiac, so station instants are zodiac-independent; the
    /// merged per-planet scans sort stably chronologically (insertion order
    /// breaks ties, as in the source `list.sort(key=...)`). An empty or
    /// inverted range yields none without touching the backend.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] with the verbatim source
    /// text for non-finite bounds (`ValueError` upstream), unknown planet
    /// names, oversized ranges, zodiac misconfiguration and mid-scan backend
    /// failures (normalized into the documented scan message).
    pub fn from_julian_day<B: PositionService + ?Sized>(
        backend: &B,
        start_jd: f64,
        end_jd: f64,
        planets: Option<&[&str]>,
        zodiac_type: ZodiacType,
        sidereal_mode: Option<SiderealMode>,
    ) -> Result<StationsCollection> {
        let request = prepare_search(start_jd, end_jd, planets, zodiac_type, sidereal_mode)
            .map_err(StationAdmissionError::into_inner)?;
        let provider = BackendSpeeds::new(backend, request.config.zodiac, request.config.sidereal);
        request.stations(&provider)
    }

    /// Retrograde spans between two ISO date(time) strings (treated as UTC).
    ///
    /// Same arguments as [`from_iso_range`](Self::from_iso_range);
    /// `"Chiron"` is accepted on request.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] with the source template for
    /// malformed ISO bounds, and the `retrograde_periods_from_julian_day`
    /// errors below.
    pub fn retrograde_periods_from_iso_range<B: PositionService + ?Sized>(
        backend: &B,
        start_date: &str,
        end_date: &str,
        planets: Option<&[&str]>,
        zodiac_type: ZodiacType,
        sidereal_mode: Option<SiderealMode>,
    ) -> Result<RetrogradePeriodsCollection> {
        let (start_jd, end_jd) = iso_bounds(start_date, end_date)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
        let request = prepare_search(start_jd, end_jd, planets, zodiac_type, sidereal_mode)
            .map_err(StationAdmissionError::into_inner)?;
        let provider = BackendSpeeds::new(backend, request.config.zodiac, request.config.sidereal);
        request.periods(&provider)
    }

    /// Retrograde spans of each planet across `[start_jd, end_jd]`, clipped to it.
    ///
    /// The motion state at the range start is read from the longitudinal
    /// speed there; the in-range stations open (SR) and close (SD) the
    /// spans; spans touching an edge are clipped and flagged — unless a
    /// station sits on that edge (say, an instant this factory reported),
    /// which then opens or closes the span there unclipped. "On the edge"
    /// means within the solver's own resolution (a twentieth of a second):
    /// a station half a second inside the range is a real station. The
    /// in-range instants are exactly those
    /// [`from_julian_day`](Self::from_julian_day) reports for the same
    /// range. Beyond that sliver past either bound, nothing is searched
    /// outside the range, so a span open at the edge does not tell where its
    /// real station is. An empty or inverted range yields none; a span is as
    /// short as the range makes it.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] as `from_julian_day`, and
    /// when the stations do not alternate (SR while retrograde, SD while
    /// direct).
    pub fn retrograde_periods_from_julian_day<B: PositionService + ?Sized>(
        backend: &B,
        start_jd: f64,
        end_jd: f64,
        planets: Option<&[&str]>,
        zodiac_type: ZodiacType,
        sidereal_mode: Option<SiderealMode>,
    ) -> Result<RetrogradePeriodsCollection> {
        let request = prepare_search(start_jd, end_jd, planets, zodiac_type, sidereal_mode)
            .map_err(StationAdmissionError::into_inner)?;
        let provider = BackendSpeeds::new(backend, request.config.zodiac, request.config.sidereal);
        request.periods(&provider)
    }
}

/// Public admission category before any backend scope is entered.
#[derive(Debug)]
pub enum StationAdmissionError {
    /// Invalid finite bounds, selected body names or sample capacity.
    Value(KerykeionError),
    /// Unsupported zodiac or sidereal frame.
    Application(KerykeionError),
}
impl StationAdmissionError {
    /// Return the unchanged Core error for native Rust callers.
    pub fn into_inner(self) -> KerykeionError {
        match self {
            Self::Value(error) | Self::Application(error) => error,
        }
    }
}

/// Admitted UT-day range, requested bodies and chart frame; no engine state.
pub struct StationSearch {
    /// Inclusive lower Julian-day bound, in UT.
    pub start_jd: f64,
    /// Inclusive upper bound; inverted/empty ranges are valid and query nothing.
    pub end_jd: f64,
    /// Deduplicated stationing bodies in requested order.
    pub bodies: Vec<StationBody>,
    /// Chart longitudes use this frame; speed sampling remains tropical.
    pub config: ZodiacConfig,
}
impl StationSearch {
    /// Whether this request requires an ephemeris operation.
    pub fn is_active(&self) -> bool {
        self.end_jd > self.start_jd && !self.bodies.is_empty()
    }
    /// Search each requested body, then sort stably by UT instant.
    pub fn stations<E: StationEphemeris + ?Sized>(
        &self,
        provider: &E,
    ) -> Result<StationsCollection> {
        let mut stations = Vec::new();
        if self.is_active() {
            for body in &self.bodies {
                stations.extend(search::scan(provider, *body, self.start_jd, self.end_jd)?);
            }
            stations.sort_by(|a, b| {
                a.julian_day
                    .partial_cmp(&b.julian_day)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }
        Ok(StationsCollection {
            start_jd: self.start_jd,
            end_jd: self.end_jd,
            stations,
        })
    }
    /// Fold each body's in-range and edge stations into clipped retrograde spans.
    pub fn periods<E: StationEphemeris + ?Sized>(
        &self,
        provider: &E,
    ) -> Result<RetrogradePeriodsCollection> {
        let mut periods = Vec::new();
        if self.is_active() {
            for body in &self.bodies {
                let retro = search::speed(provider, *body, self.start_jd)? < 0.0;
                let mut stations = search::scan(provider, *body, self.start_jd, self.end_jd)?;
                let edges = search::edges(provider, *body, self.start_jd, self.end_jd, &stations)?;
                stations.extend(edges);
                periods.extend(search::fold(
                    provider,
                    body.name,
                    retro,
                    &stations,
                    self.start_jd,
                    self.end_jd,
                )?);
            }
        }
        Ok(RetrogradePeriodsCollection {
            start_jd: self.start_jd,
            end_jd: self.end_jd,
            periods,
        })
    }
}

/// Validate public bounds, names, zodiac and sample capacity in that order.
/// No provider is called, even for invalid or empty ranges.
pub fn prepare_search(
    start_jd: f64,
    end_jd: f64,
    planets: Option<&[&str]>,
    zodiac_type: ZodiacType,
    sidereal_mode: Option<SiderealMode>,
) -> std::result::Result<StationSearch, StationAdmissionError> {
    crate::techniques::predictive::validate_julian_bounds(start_jd, end_jd)
        .map_err(StationAdmissionError::Value)?;
    let bodies = search::resolve(planets).map_err(StationAdmissionError::Value)?;
    let config =
        validate_zodiac(zodiac_type, sidereal_mode).map_err(StationAdmissionError::Application)?;
    if end_jd > start_jd && !bodies.is_empty() {
        search::ensure(start_jd, end_jd).map_err(StationAdmissionError::Value)?;
    }
    Ok(StationSearch {
        start_jd,
        end_jd,
        bodies,
        config,
    })
}

/// Parse ISO bounds with the shared native parser and Gregorian conversion.
/// Date-only upper bounds extend through 23:59:59.999999; offsets normalize to
/// UTC. Parsing failures retain the public wrapper and original typed cause.
pub fn iso_bounds(start: &str, end: &str) -> Result<(f64, f64)> {
    let parse = |value| {
        crate::foundation::time::parse_iso_display_fields(
            value,
            crate::foundation::time::IsoDisplayProfile::Python314,
        )
    };
    let cause = |cause: KerykeionError| KerykeionError::ApplicationWithCause {
        message: format!(
            "Invalid ISO date/datetime for station range (start_date={}, end_date={}): {cause}",
            crate::foundation::utilities::python_repr_str(start),
            crate::foundation::utilities::python_repr_str(end)
        ),
        cause: Box::new(cause),
    };
    let first = parse(start).map_err(&cause)?;
    let last = parse(end).map_err(&cause)?;
    Ok((
        search::moment_jd(first, false)?,
        search::moment_jd(last, crate::techniques::predictive::is_iso_date_only(end))?,
    ))
}

fn failure_message(day: f64, error: &KerykeionError) -> String {
    format!(
        "Station search failed at JD {day:.5}: {error}. This usually means the date falls outside the available ephemeris range; narrow the date range."
    )
}
/// Keep a failed documented callback as the original explicit public cause.
pub fn callback_failure(day: f64, error: KerykeionError) -> KerykeionError {
    KerykeionError::ApplicationWithCause {
        message: failure_message(day, &error),
        cause: Box::new(error),
    }
}

// ---------------------------------------------------------------------------
// Unit tests (closed-form linear stub: exact, backend-free proofs)
// ---------------------------------------------------------------------------

/// Calendar-only view used by backend-independent period projection tests.
#[cfg(test)]
struct NativeCalendar;
#[cfg(test)]
impl StationEphemeris for NativeCalendar {
    fn speed_tropical(&self, _: f64, _: StationBody) -> Result<f64> {
        Err(KerykeionError::InvalidConfiguration(
            "calendar-only station projection has no position provider".into(),
        ))
    }
    fn longitude_chart(&self, _: f64, _: StationBody) -> Result<f64> {
        Err(KerykeionError::InvalidConfiguration(
            "calendar-only station projection has no position provider".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::techniques::predictive::validate_julian_bounds;

    /// Linear-motion stub: constant speed slope through `zero_at`, plus a
    /// steady chart longitude for the reported geometry.
    struct Linear {
        zero_at: f64,
        slope: f64,
        longitude: f64,
        fail: bool,
    }

    impl Linear {
        fn direct_through(zero_at: f64) -> Self {
            // Speed rises through zero: retrograde → direct (SD).
            Linear {
                zero_at,
                slope: 0.5,
                longitude: 100.0,
                fail: false,
            }
        }

        fn retro_through(zero_at: f64) -> Self {
            // Speed falls through zero: direct → retrograde (SR).
            Linear {
                zero_at,
                slope: -0.5,
                longitude: 100.0,
                fail: false,
            }
        }

        fn always_direct() -> Self {
            Linear {
                zero_at: f64::NAN,
                slope: 1.0,
                longitude: 100.0,
                fail: false,
            }
        }
    }

    impl StationEphemeris for Linear {
        fn speed_tropical(&self, julian_day: f64, _body: StationBody) -> Result<f64> {
            if self.fail {
                return Err(KerykeionError::BackendFailure("no coverage".to_owned()));
            }
            Ok(self.slope * (julian_day - self.zero_at))
        }

        fn longitude_chart(&self, _julian_day: f64, _body: StationBody) -> Result<f64> {
            if self.fail {
                return Err(KerykeionError::BackendFailure("no coverage".to_owned()));
            }
            Ok(self.longitude)
        }
    }

    const MERCURY: StationBody = STATION_PLANETS[0];

    fn scan(body_jd: f64, slope: f64, start: f64, end: f64) -> Vec<Station> {
        let stub = Linear {
            zero_at: body_jd,
            slope,
            longitude: 100.0,
            fail: false,
        };
        scan_planet(&stub, MERCURY, start, end).unwrap()
    }

    #[test]
    fn checked_timestamp_failure_propagates_from_retrograde_period_endpoints() {
        assert!(fold_retrograde_periods("Mercury", true, &[], 1e100, 2e100).is_err());
        let periods = fold_retrograde_periods("Mercury", true, &[], 2451544.5, 2451545.5).unwrap();
        assert_eq!(periods[0].start, "2000-01-01T00:00:00Z");
        assert_eq!(periods[0].end, "2000-01-02T00:00:00Z");
    }

    #[test]
    fn bisection_compares_boolean_signs_before_exact_zero() {
        let start = 2460000.5;
        let stub = Linear::direct_through(start + 0.3);
        let station = bisect_station(&stub, MERCURY, start, start + 7.0).unwrap();
        assert!((station - stub.zero_at).abs() < 1.0 / 86_400.0);
    }

    #[test]
    fn direct_to_retrograde_is_sr() {
        let stations = scan(2460000.5, -0.5, 2460000.5 - 30.0, 2460000.5 + 30.0);
        assert_eq!(stations.len(), 1);
        assert_eq!(stations[0].station_type, StationKind::Sr.name());
        assert!((stations[0].julian_day - 2460000.5).abs() < 1.0 / 86_400.0);
    }

    #[test]
    fn retrograde_to_direct_is_sd() {
        let stations = scan(2460000.5, 0.5, 2460000.5 - 30.0, 2460000.5 + 30.0);
        assert_eq!(stations.len(), 1);
        assert_eq!(stations[0].station_type, StationKind::Sd.name());
        assert!((stations[0].julian_day - 2460000.5).abs() < 1.0 / 86_400.0);
    }

    #[test]
    fn no_crossing_scans_nothing() {
        let stub = Linear::always_direct();
        let stations = scan_planet(&stub, MERCURY, 2460000.5, 2460000.5 + 365.0).unwrap();
        assert!(stations.is_empty());
    }

    #[test]
    fn station_on_first_sample_claimed_from_following_motion() {
        // Zero exactly on the range start: no earlier interval can claim it,
        // so the following (retrograde) motion classifies it as SR.
        let stations = scan(2460000.5, -0.5, 2460000.5, 2460000.5 + 30.0);
        assert_eq!(stations.len(), 1);
        assert_eq!(stations[0].station_type, StationKind::Sr.name());
        assert_eq!(stations[0].julian_day, 2460000.5);
    }

    #[test]
    fn boundary_zero_shared_by_two_intervals_counts_once() {
        // Zero exactly on a 7-day grid point: claimed on `next` only.
        let zero = 2460000.5 + 14.0;
        let stations = scan(zero, -0.5, 2460000.5, 2460000.5 + 30.0);
        assert_eq!(stations.len(), 1);
        assert_eq!(stations[0].julian_day, zero);
    }

    #[test]
    fn inverted_range_scans_nothing() {
        let stub = Linear::direct_through(2460000.5);
        let stations = scan_planet(&stub, MERCURY, 2460001.5, 2460000.5).unwrap();
        assert!(stations.is_empty());
    }

    #[test]
    fn reported_geometry_comes_from_chart_longitude() {
        // 100° → Cancer (sign 3), 10° into the sign.
        let stations = scan(2460000.5, -0.5, 2460000.5 - 30.0, 2460000.5 + 30.0);
        assert_eq!(stations[0].planet, "Mercury");
        assert_eq!(stations[0].sign, Sign::Can.code());
        assert_eq!(stations[0].sign_num, 3);
        assert_eq!(stations[0].degree, 10.0);
        assert_eq!(stations[0].ecliptic_longitude, 100.0);
        assert_eq!(
            stations[0].iso_utc,
            jd_to_iso_utc(stations[0].julian_day).unwrap()
        );
    }

    #[test]
    fn mid_scan_failure_carries_scan_template() {
        let stub = Linear {
            zero_at: 2460000.5,
            slope: 0.5,
            longitude: 100.0,
            fail: true,
        };
        let err = scan_planet(&stub, MERCURY, 2460000.5, 2460001.5).unwrap_err();
        let text = err.to_string();
        assert!(text.starts_with("Station search failed at JD 2460000.50000: "));
        assert!(text.ends_with("narrow the date range."));
    }

    #[test]
    fn unknown_planets_text_lists_sorted_names_and_valid_set() {
        let err = resolve_planets(Some(&["Mars", "Sun", "Bogus", "Moon"])).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Unknown or non-stationing planets: Bogus, Moon, Sun. Valid: Mercury, Venus, Mars, Jupiter, Saturn, Uranus, Neptune, Pluto, Chiron"
        );
    }

    #[test]
    fn duplicate_planets_deduped_in_order() {
        assert_eq!(
            resolve_planets(Some(&["Mars", "Mars", "Venus"])).unwrap(),
            vec![STATION_PLANETS[2], STATION_PLANETS[1]]
        );
    }

    #[test]
    fn default_set_is_eight_without_chiron() {
        let bodies = resolve_planets(None).unwrap();
        assert_eq!(bodies.len(), 8);
        assert!(!bodies.contains(&CHIRON));
        assert_eq!(station_body("Chiron"), Some(CHIRON));
        assert_eq!(station_body("Sun"), None);
    }

    #[test]
    fn range_guards_use_source_texts() {
        assert_eq!(
            validate_julian_bounds(f64::NAN, 2460000.5)
                .unwrap_err()
                .to_string(),
            "start_jd must be a finite number"
        );
        assert_eq!(
            ensure_scannable(0.0, 20_000_000.0).unwrap_err().to_string(),
            "Date range too large to scan at the current resolution (> 2000000 samples). Narrow the date range."
        );
    }

    #[test]
    fn zodiac_texts_are_verbatim() {
        assert_eq!(
            crate::foundation::systems::parse_search_zodiac("Martian", None)
                .unwrap_err()
                .to_string(),
            "Unknown zodiac_type: 'Martian' (expected 'Tropical' or 'Sidereal')."
        );
        assert_eq!(
            validate_zodiac(ZodiacType::Sidereal, None)
                .unwrap_err()
                .to_string(),
            "sidereal_mode is required when zodiac_type='Sidereal'."
        );
        assert_eq!(
            validate_zodiac(ZodiacType::Sidereal, Some(SiderealMode::User))
                .unwrap_err()
                .to_string(),
            "sidereal_mode='USER' requires custom ayanamsha parameters, which RetrogradeStationFactory does not accept."
        );
        assert_eq!(
            crate::foundation::systems::parse_search_zodiac("Sidereal", Some("BOGUS"))
                .unwrap_err()
                .to_string(),
            "Unknown sidereal_mode: 'BOGUS'."
        );
    }

    #[test]
    fn iso_template_wraps_parser_detail_in_single_quotes() {
        struct Unused;
        impl PositionService for Unused {
            fn engine(&self) -> crate::backend::EngineId {
                crate::backend::EngineId::Swiss
            }
            fn position(&self, _: &PositionRequest) -> Result<crate::backend::EclipticPosition> {
                panic!("must fail before any lookup")
            }
        }
        for (start, end, prefix) in [
            (
                "not-a-date",
                "2026-02-01",
                "Invalid ISO date/datetime for station range (start_date='not-a-date', end_date='2026-02-01'): ",
            ),
            (
                "2026-01-01",
                "not-a-date",
                "Invalid ISO date/datetime for station range (start_date='2026-01-01', end_date='not-a-date'): ",
            ),
        ] {
            for periods in [false, true] {
                let result = if periods {
                    RetrogradeStationFactory::retrograde_periods_from_iso_range(
                        &Unused,
                        start,
                        end,
                        None,
                        ZodiacType::Tropical,
                        None,
                    )
                    .map(|_| ())
                } else {
                    RetrogradeStationFactory::from_iso_range(
                        &Unused,
                        start,
                        end,
                        None,
                        ZodiacType::Tropical,
                        None,
                    )
                    .map(|_| ())
                };
                let error = result.unwrap_err();
                assert!(matches!(error, KerykeionError::InvalidConfiguration(_)));
                assert!(error.to_string().starts_with(prefix));
            }
        }
    }

    #[test]
    fn public_search_iso_errors_keep_the_primitive_value_error() {
        type IsoBounds = fn(&str, &str) -> Result<(f64, f64)>;
        let searches: [(&str, IsoBounds); 2] = [
            ("station", super::iso_bounds),
            ("ingress", crate::sky::ingresses::iso_bounds),
        ];
        for (kind, parse) in searches {
            let error = parse("bad-date", "2000-01-07").unwrap_err();
            let KerykeionError::ApplicationWithCause { message, cause } = error else {
                panic!("public range diagnostic must retain its primitive cause");
            };
            assert_eq!(
                message,
                format!(
                    "Invalid ISO date/datetime for {kind} range (start_date='bad-date', end_date='2000-01-07'): Invalid isoformat string: 'bad-date'"
                )
            );
            assert_eq!(cause.to_string(), "Invalid isoformat string: 'bad-date'");
            assert!(matches!(*cause, KerykeionError::InvalidValue(_)));
        }
    }

    #[test]
    fn date_only_end_widens_through_end_of_day() {
        // A station at noon Jan 2 is inside the date-only range but past a
        // midnight datetime end.
        let noon_jd = bound_to_julian_day(&parse_iso_bound("2026-01-02T12:00:00").unwrap(), false);
        let date_end = bound_to_julian_day(&parse_iso_bound("2026-01-02").unwrap(), true);
        let midnight_end = bound_to_julian_day(&parse_iso_bound("2026-01-02").unwrap(), false);
        assert!(midnight_end < noon_jd && noon_jd < date_end);
    }

    #[test]
    fn fold_opens_and_closes_spans() {
        let sr = Station {
            planet: "Mercury".to_owned(),
            station_type: StationKind::Sr.name().into(),
            julian_day: 10.0,
            iso_utc: jd_to_iso_utc(10.0).unwrap(),
            sign: Sign::Ari.code().into(),
            sign_num: 0,
            degree: 1.0,
            ecliptic_longitude: 1.0,
        };
        let mut sd = sr.clone();
        sd.station_type = StationKind::Sd.name().into();
        sd.julian_day = 20.0;
        let periods = fold_retrograde_periods("Mercury", false, &[sr, sd], 0.0, 30.0).unwrap();
        assert_eq!(periods.len(), 1);
        assert_eq!((periods[0].start_jd, periods[0].end_jd), (10.0, 20.0));
        assert!(!periods[0].start_clipped && !periods[0].end_clipped);
    }

    #[test]
    fn fold_clips_open_spans_at_both_edges() {
        // Already retrograde at the start, still retrograde at the end: one
        // span clipped on both sides.
        let periods = fold_retrograde_periods("Venus", true, &[], 0.0, 30.0).unwrap();
        assert_eq!(periods.len(), 1);
        assert_eq!((periods[0].start_jd, periods[0].end_jd), (0.0, 30.0));
        assert!(periods[0].start_clipped && periods[0].end_clipped);
    }

    #[test]
    fn fold_drops_empty_spans_and_rejects_non_alternation() {
        let sr_at = |jd: f64| Station {
            planet: "Mars".to_owned(),
            station_type: StationKind::Sr.name().into(),
            julian_day: jd,
            iso_utc: jd_to_iso_utc(jd).unwrap(),
            sign: Sign::Ari.code().into(),
            sign_num: 0,
            degree: 1.0,
            ecliptic_longitude: 1.0,
        };
        // Two opens in a row: the invariant error names the planet and JD.
        let err = fold_retrograde_periods("Mars", false, &[sr_at(10.0), sr_at(20.0)], 0.0, 30.0)
            .unwrap_err()
            .to_string();
        assert_eq!(
            err,
            "Mars: retrograde station at JD 20.00000 while already retrograde."
        );
        // A close at the exact open instant is an empty span: dropped.
        let mut sd = sr_at(10.0);
        sd.station_type = StationKind::Sd.name().into();
        let periods =
            fold_retrograde_periods("Mars", false, &[sr_at(10.0), sd], 0.0, 30.0).unwrap();
        assert!(periods.is_empty());
    }

    #[test]
    fn edge_sliver_station_decides_start_state() {
        // Zero 0.01 s before the range start: inside the edge sliver, so the
        // fold treats it as sitting on the bound — the initial state comes
        // from the SR (direct before it), and the span opens unclipped.
        let zero = 2460000.5 - 0.01 / 86_400.0;
        let stub = Linear::retro_through(zero);
        let start = 2460000.5;
        let end = start + 30.0;
        let mut stations = scan_planet(&stub, MERCURY, start, end).unwrap();
        assert!(stations.is_empty());
        stations.extend(scan_edges(&stub, MERCURY, start, end, &stations).unwrap());
        assert_eq!(stations.len(), 1);
        let periods = fold_retrograde_periods("Mercury", false, &stations, start, end).unwrap();
        assert_eq!(periods.len(), 1);
        // The fold snaps the edge station onto the bound: the span opens at
        // the range start itself, unclipped.
        assert_eq!(periods[0].start_jd, start);
        assert!(!periods[0].start_clipped);
    }

    #[test]
    fn far_outside_sliver_is_invisible() {
        // Zero 10 s before the range start: beyond the sliver, so no edge
        // station and no period opens from it.
        let zero = 2460000.5 - 10.0 / 86_400.0;
        let stub = Linear::retro_through(zero);
        let start = 2460000.5;
        let end = start + 30.0;
        let mut stations = scan_planet(&stub, MERCURY, start, end).unwrap();
        stations.extend(scan_edges(&stub, MERCURY, start, end, &stations).unwrap());
        assert!(stations.is_empty());
    }

    #[test]
    fn bce_jd_formats_with_extended_year() {
        assert!(jd_to_iso_utc(1720000.5).unwrap().starts_with('-'));
    }
}

/// Owned metadata exercises stored station/period admission without a provider,
/// station search, zodiac calculation, timestamp parsing or new astronomy.
#[cfg(test)]
mod stored_result_admission {
    use super::{RetrogradePeriod, RetrogradePeriodsCollection, Station, StationsCollection};
    use serde_json::{Value, json};

    /// A complete owned station, using deliberately numeric-looking free text.
    fn station() -> Value {
        json!({"planet":"00031", "station_type":"SR", "julian_day":1.25,
               "iso_utc":"00012", "sign":"Can", "sign_num":3,
               "degree":12.5, "ecliptic_longitude":102.5})
    }

    /// A complete owned clipped span; no duration is derived from its metadata.
    fn period() -> Value {
        json!({"planet":"00031", "start_jd":1.25, "end_jd":2.5,
               "start":"00012", "end":"00013", "start_clipped":true,
               "end_clipped":false})
    }

    #[test]
    fn stored_station_fields_use_shared_scalar_admission_direct_and_nested() {
        let expected: Station = serde_json::from_value(station()).unwrap();
        for (field, raw) in [
            ("julian_day", json!(" \t1.25\n")),
            ("degree", json!("1_2.5")),
            ("ecliptic_longitude", json!("102.5e0")),
            ("sign_num", json!("3.0")),
            ("sign_num", json!(3.0)),
        ] {
            let mut supplied = station();
            supplied[field] = raw;
            let direct: Station = serde_json::from_value(supplied.clone()).unwrap();
            assert_eq!(direct, expected, "{field}");
            let nested: StationsCollection = serde_json::from_value(json!({
                "start_jd":"0.0", "end_jd":"3e0", "stations":[supplied]
            }))
            .unwrap();
            assert_eq!((nested.start_jd, nested.end_jd), (0.0, 3.0));
            assert_eq!(nested.stations, vec![expected.clone()]);
        }
        let mut supplied = station();
        for field in ["julian_day", "degree", "ecliptic_longitude", "sign_num"] {
            supplied[field] = json!(true);
        }
        let direct: Station = serde_json::from_value(supplied).unwrap();
        let encoded = serde_json::to_value(direct).unwrap();
        for field in ["julian_day", "degree", "ecliptic_longitude"] {
            assert_eq!(encoded[field], json!(1.0));
        }
        assert_eq!(encoded["sign_num"], json!(1));
    }

    #[test]
    fn stored_period_fields_and_both_collection_bounds_use_shared_admission() {
        let expected: RetrogradePeriod = serde_json::from_value(period()).unwrap();
        for (field, raw) in [
            ("start_jd", json!("1.25")),
            ("end_jd", json!("2.5e0")),
            ("start_clipped", json!("TrUe")),
            ("start_clipped", json!(1)),
            ("end_clipped", json!("off")),
            ("end_clipped", json!(0)),
        ] {
            let mut supplied = period();
            supplied[field] = raw;
            let direct: RetrogradePeriod = serde_json::from_value(supplied.clone()).unwrap();
            assert_eq!(direct, expected, "{field}");
            let nested: RetrogradePeriodsCollection = serde_json::from_value(json!({
                "start_jd":"0.0", "end_jd":"3e0", "periods":[supplied]
            }))
            .unwrap();
            assert_eq!((nested.start_jd, nested.end_jd), (0.0, 3.0));
            assert_eq!(nested.periods, vec![expected.clone()]);
        }
        let mut supplied = period();
        supplied["start_jd"] = json!(true);
        supplied["end_jd"] = json!(false);
        let direct: RetrogradePeriod = serde_json::from_value(supplied).unwrap();
        assert_eq!((direct.start_jd, direct.end_jd), (1.0, 0.0));
    }

    #[test]
    fn stored_station_labels_and_signed_ordinals_follow_plain_source_fields() {
        for value in [i64::MIN, -1, 300, i64::MAX] {
            for raw in [json!(value), json!(value.to_string())] {
                let mut supplied = station();
                supplied["station_type"] = json!("00032");
                supplied["sign"] = json!("owned sign");
                supplied["sign_num"] = raw;
                let direct: Station = serde_json::from_value(supplied.clone()).unwrap();
                let encoded = serde_json::to_value(&direct).unwrap();
                assert_eq!(encoded["planet"], json!("00031"));
                assert_eq!(encoded["station_type"], json!("00032"));
                assert_eq!(encoded["sign"], json!("owned sign"));
                assert_eq!(encoded["sign_num"], json!(value));
                assert_eq!(encoded["iso_utc"], json!("00012"));
                let collection: StationsCollection = serde_json::from_value(json!({
                    "start_jd":0, "end_jd":3, "stations":[supplied]
                }))
                .unwrap();
                assert_eq!(collection.stations, vec![direct]);
            }
        }
    }

    #[test]
    fn stored_station_models_keep_all_required_fields_nulls_and_scalar_errors() {
        for (original, station_model) in [(station(), true), (period(), false)] {
            for field in original.as_object().unwrap().keys() {
                let mut missing = original.clone();
                missing.as_object_mut().unwrap().remove(field);
                let mut null = original.clone();
                null[field] = Value::Null;
                for supplied in [missing, null] {
                    if station_model {
                        assert!(
                            serde_json::from_value::<Station>(supplied).is_err(),
                            "{field}"
                        );
                    } else {
                        assert!(
                            serde_json::from_value::<RetrogradePeriod>(supplied).is_err(),
                            "{field}"
                        );
                    }
                }
            }
        }
        for (field, invalid) in [
            ("julian_day", json!("not-day")),
            ("degree", json!("NaN")),
            ("sign_num", json!("1.5")),
            ("sign_num", json!("1e0")),
            ("sign_num", json!(u64::MAX)),
            ("station_type", json!(31)),
            ("sign", json!(31)),
        ] {
            let mut supplied = station();
            supplied[field] = invalid;
            assert!(
                serde_json::from_value::<Station>(supplied.clone()).is_err(),
                "{field}"
            );
            assert!(
                serde_json::from_value::<StationsCollection>(json!({
                    "start_jd":0, "end_jd":3, "stations":[supplied]
                }))
                .is_err(),
                "nested {field}"
            );
        }
        for (field, invalid) in [
            ("start_jd", json!("not-day")),
            ("end_jd", json!("NaN")),
            ("start_clipped", json!("maybe")),
            ("end_clipped", json!(2)),
            ("planet", json!(31)),
        ] {
            let mut supplied = period();
            supplied[field] = invalid;
            assert!(
                serde_json::from_value::<RetrogradePeriod>(supplied.clone()).is_err(),
                "{field}"
            );
            assert!(
                serde_json::from_value::<RetrogradePeriodsCollection>(json!({
                    "start_jd":0, "end_jd":3, "periods":[supplied]
                }))
                .is_err(),
                "nested {field}"
            );
        }
        for is_station in [true, false] {
            let key = if is_station { "stations" } else { "periods" };
            let mut original = json!({"start_jd":0,"end_jd":3});
            original[key] = json!([]);
            for field in ["start_jd", "end_jd", key] {
                let mut missing = original.clone();
                missing.as_object_mut().unwrap().remove(field);
                let mut null = original.clone();
                null[field] = Value::Null;
                for supplied in [missing, null] {
                    if is_station {
                        assert!(serde_json::from_value::<StationsCollection>(supplied).is_err());
                    } else {
                        assert!(
                            serde_json::from_value::<RetrogradePeriodsCollection>(supplied)
                                .is_err()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn stored_collections_preserve_record_order_and_do_not_apply_search_guards() {
        let mut first = station();
        first["julian_day"] = json!(9.0);
        let mut second = station();
        second["julian_day"] = json!(2.0);
        let stored: StationsCollection = serde_json::from_value(json!({
            "start_jd":10, "end_jd":1, "stations":[first,second], "extra":"ignored"
        }))
        .unwrap();
        assert_eq!((stored.start_jd, stored.end_jd), (10.0, 1.0));
        assert_eq!(
            stored
                .stations
                .iter()
                .map(|s| s.julian_day)
                .collect::<Vec<_>>(),
            [9.0, 2.0]
        );
        let mut first = period();
        first["start_jd"] = json!(9.0);
        first["end_jd"] = json!(2.0);
        let mut second = period();
        second["planet"] = json!("00032");
        let stored: RetrogradePeriodsCollection = serde_json::from_value(json!({
            "start_jd":10, "end_jd":1, "periods":[first,second]
        }))
        .unwrap();
        assert_eq!((stored.start_jd, stored.end_jd), (10.0, 1.0));
        assert_eq!(
            (stored.periods[0].start_jd, stored.periods[0].end_jd),
            (9.0, 2.0)
        );
        assert_eq!(stored.periods[1].planet, "00032");
        let empty_stations: StationsCollection =
            serde_json::from_value(json!({"start_jd":0,"end_jd":0,"stations":[]})).unwrap();
        let empty_periods: RetrogradePeriodsCollection =
            serde_json::from_value(json!({"start_jd":0,"end_jd":0,"periods":[]})).unwrap();
        assert!(empty_stations.stations.is_empty());
        assert!(empty_periods.periods.is_empty());
    }
}

#[cfg(test)]
mod search_projection_dispatch_tests {
    use super::*;
    use crate::backend::{EclipticPosition, EngineId, EphemerisSource, PrecisionClass};
    use std::cell::RefCell;

    type Call = (u64, i32, ZodiacType, Option<SiderealMode>);
    #[derive(Default)]
    struct OrdinaryBackend {
        calls: RefCell<Vec<Call>>,
        fail: bool,
    }
    impl OrdinaryBackend {
        fn read(&self, request: &PositionRequest) -> Result<(f64, f64)> {
            assert_eq!(request.perspective, Perspective::ApparentGeocentric);
            assert!(request.observer.is_none() && request.planetocentric_center.is_none());
            assert!(request.custom_ayanamsa_t0.is_none());
            assert!(request.custom_ayanamsa_ayan_t0.is_none());
            self.calls.borrow_mut().push((
                request.julian_day.to_bits(),
                request.body.raw(),
                request.zodiac,
                request.sidereal,
            ));
            if self.fail {
                return Err(KerykeionError::BackendFailure(
                    "station projection failure".into(),
                ));
            }
            let t = request.julian_day - 2451544.5;
            let mut longitude =
                f64::from(request.body.raw()) * 40.0 + t * t * t / 3.0 - 3.0 * t * t + 8.0 * t;
            if request.zodiac == ZodiacType::Sidereal {
                longitude -= 24.0;
            }
            Ok((longitude.rem_euclid(360.0), (t - 2.0) * (t - 4.0)))
        }
    }
    impl PositionService for OrdinaryBackend {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }
        fn position(&self, request: &PositionRequest) -> Result<EclipticPosition> {
            let (longitude, longitude_speed) = self.read(request)?;
            Ok(EclipticPosition {
                longitude,
                latitude: 0.0,
                distance: 1.0,
                longitude_speed,
                latitude_speed: 0.0,
                distance_speed: 0.0,
                declination: 0.0,
                source: EphemerisSource::Analytical,
                precision_class: PrecisionClass::Analytical,
                source_is_requested: true,
            })
        }
    }
    #[derive(Default)]
    struct ProjectedBackend(OrdinaryBackend);
    impl PositionService for ProjectedBackend {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }
        fn position(&self, _: &PositionRequest) -> Result<EclipticPosition> {
            panic!("station searches must preserve the longitude/speed projection")
        }
        fn ecliptic_longitude(&self, _: &PositionRequest) -> Result<f64> {
            panic!("reported station longitudes must retain the source speed flag")
        }
        fn ecliptic_longitude_speed(&self, request: &PositionRequest) -> Result<(f64, f64)> {
            self.0.read(request)
        }
    }

    #[test]
    fn station_factories_keep_projected_results_and_complete_request_order() {
        // The seven-day sampler must bracket one synthetic root, not both.
        for (zodiac, mode) in [
            (ZodiacType::Tropical, None),
            (ZodiacType::Sidereal, Some(SiderealMode::Lahiri)),
        ] {
            let ordinary = OrdinaryBackend::default();
            let projected = ProjectedBackend::default();
            let expected = RetrogradeStationFactory::from_iso_range(
                &ordinary,
                "2000-01-01",
                "2000-01-03",
                Some(&["Mercury"]),
                zodiac,
                mode,
            )
            .unwrap();
            let actual = RetrogradeStationFactory::from_iso_range(
                &projected as &dyn PositionService,
                "2000-01-01",
                "2000-01-03",
                Some(&["Mercury"]),
                zodiac,
                mode,
            )
            .unwrap();
            assert!(!actual.stations.is_empty());
            assert_eq!(actual, expected);
            assert_eq!(projected.0.calls.take(), ordinary.calls.take());

            let expected = RetrogradeStationFactory::retrograde_periods_from_iso_range(
                &ordinary,
                "2000-01-01",
                "2000-01-03",
                Some(&["Mercury"]),
                zodiac,
                mode,
            )
            .unwrap();
            let actual = RetrogradeStationFactory::retrograde_periods_from_iso_range(
                &projected as &dyn PositionService,
                "2000-01-01",
                "2000-01-03",
                Some(&["Mercury"]),
                zodiac,
                mode,
            )
            .unwrap();
            assert!(!actual.periods.is_empty());
            assert_eq!(actual, expected);
            assert_eq!(projected.0.calls.take(), ordinary.calls.take());
        }
    }

    #[test]
    fn station_projections_keep_tropical_speed_chart_zodiac_and_original_errors() {
        let backend = ProjectedBackend::default();
        let provider =
            BackendSpeeds::new(&backend, ZodiacType::Sidereal, Some(SiderealMode::Lahiri));
        let body = station_body("Mercury").unwrap();
        assert_eq!(provider.speed_tropical(2451544.5, body).unwrap(), 8.0);
        assert_eq!(provider.longitude_chart(2451544.5, body).unwrap(), 56.0);
        assert_eq!(
            backend.0.calls.take(),
            vec![
                (2451544.5_f64.to_bits(), 2, ZodiacType::Tropical, None),
                (
                    2451544.5_f64.to_bits(),
                    2,
                    ZodiacType::Sidereal,
                    Some(SiderealMode::Lahiri)
                ),
            ]
        );
        let backend = ProjectedBackend(OrdinaryBackend {
            fail: true,
            ..Default::default()
        });
        let provider =
            BackendSpeeds::new(&backend, ZodiacType::Sidereal, Some(SiderealMode::Lahiri));
        for result in [
            provider.speed_tropical(2451544.5, body),
            provider.longitude_chart(2451544.5, body),
        ] {
            assert!(matches!(result,
                Err(KerykeionError::BackendFailure(message)) if message == "station projection failure"));
        }
    }
}
