//! Lunation search: New, First Quarter, Full and Last Quarter moments over a range.
//!
//! Sources at the pinned source: `kerykeion.lunations.factory`
//! (`LunationFinderFactory.from_iso_range` / `from_julian_day`, `LunationModel`,
//! `LunationsCollectionModel`), `kerykeion.moon_phase_details.utils`
//! (`compute_lunar_phase_jd`, the binary-search solver shared with moon-phase details), `kerykeion.predictive.utils`
//! (`is_iso_date_only`, `validate_julian_bounds`, `validate_julian_day`,
//! `jd_to_ymd_hms`, `jd_to_iso_utc`), `kerykeion.utilities.core`
//! (`datetime_to_julian`, `get_kerykeion_point_from_degree`, `wrap_180`) and
//! the zodiac validator shared with `VoidOfCourseMoonFactory`.
//!
//! There is no dedicated lunation-list primitive in either ephemeris engine:
//! the crossing helpers target a *fixed* longitude, not the moving Sun, so
//! syzygies cannot be located directly. Instead the Sun–Moon ecliptic
//! separation is bracketed day by day and bisected to ~1 second precision,
//! and the scan steps half a synodic month past each hit so consecutive
//! lunations (~7.4 days apart) are never skipped regardless of the solver's
//! internal search window.
//!
//! # Layering
//!
//! The engine (solver + scan) is generic over [`LunationEphemeris`]: any
//! source of tropical Sun/Moon longitudes for the solver plus chart-zodiac
//! Sun/Moon longitudes for the reported positions works, so unit tests run
//! against a closed-form linear stub while production runs go through
//! [`BackendSunMoon`], the [`PositionService`] adapter used by the backend
//! conformance suite. The engine itself performs no I/O and holds no global
//! state.
//!
//! # Boundaries
//!
//! The public typed factories and Python delegates execute the same selection,
//! validation, session, scan and model-construction policy. Phase names preserve
//! first-occurrence order before the stable chronological sort. Only solver
//! exceptions receive the documented search wrapper; position read-back and
//! model/calendar failures propagate from their original stage.
//!
//! Python retains current callables, raw canonical model references, native
//! exception classes and cause/context chains. The standalone adapter borrows
//! typed providers and projects failures into [`KerykeionError`]. Its existing
//! ISO primitive uses the Python312 civil profile; broader parser shapes and
//! parser-specific diagnostic parity remain unproved. The checked timestamp
//! owner rejects nonfinite dates and years beyond native i32 capacity instead
//! of constructing a saturated date. No source astronomical values are used.

use serde::{Deserialize, Serialize};

use crate::backend::{PositionRequest, PositionService};
use crate::configuration::settings::BodyId;
#[cfg(test)]
use crate::foundation::angles::julian_day_from_utc;
use crate::foundation::enums::ZodiacType;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::ChartPoint;
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::{Perspective, SiderealMode};

mod phase_search;

// ---------------------------------------------------------------------------
// Search constants (source module level)
// ---------------------------------------------------------------------------

/// Advance past a same-phase hit before searching for its next occurrence.
///
/// Half a synodic month keeps the search base well clear of the just-found
/// event (`compute_lunar_phase_jd` degenerates and echoes its own start when
/// called <~1 day after a phase) while staying below the ~29.53-day
/// recurrence so the next occurrence is never skipped.
const SEARCH_ADVANCE_DAYS: f64 = 15.0;

/// Runaway guard: iterations per phase (≈ enough for millennia).
const MAX_ITERATIONS: usize = 200_000;

/// Maximum angular error (degrees) for a solver hit to count as a real phase.
///
/// A genuine hit converges to <0.001°; a degenerate echo of the search start
/// is degrees off.
const PHASE_ANGLE_TOL: f64 = 0.01;

/// Solver bracketing span (days) around the search start.
const SOLVER_SEARCH_RANGE_DAYS: f64 = 30.0;

/// Solver convergence: one second in days.
const SOLVER_TOLERANCE_DAYS: f64 = 1.0 / 86_400.0;

/// Solver bisection cap (30 / 2^50 days ≈ 0.002 µs: always converges first).
const SOLVER_MAX_ITERATIONS: usize = 50;

// ---------------------------------------------------------------------------
// Phase vocabulary
// ---------------------------------------------------------------------------

/// A lunation phase: the target Sun–Moon ecliptic separation.
///
/// Source: `_PHASE_ANGLES` in `lunations/factory.py`. Serializes with the
/// source spellings (`"new"`, `"first_quarter"`, `"full"`, `"last_quarter"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LunationPhase {
    /// New Moon: Sun and Moon aligned (0°).
    New,
    /// First Quarter: Moon 90° east of the Sun.
    FirstQuarter,
    /// Full Moon: Moon opposite the Sun (180°).
    Full,
    /// Last Quarter: Moon 90° west of the Sun (270°).
    LastQuarter,
}

impl LunationPhase {
    /// Source phase name (`"new"`, ...).
    pub fn name(self) -> &'static str {
        match self {
            LunationPhase::New => "new",
            LunationPhase::FirstQuarter => "first_quarter",
            LunationPhase::Full => "full",
            LunationPhase::LastQuarter => "last_quarter",
        }
    }

    /// Target Sun–Moon ecliptic separation in degrees.
    pub fn angle(self) -> f64 {
        match self {
            LunationPhase::New => 0.0,
            LunationPhase::FirstQuarter => 90.0,
            LunationPhase::Full => 180.0,
            LunationPhase::LastQuarter => 270.0,
        }
    }

    /// Parse a source phase name; `None` for unknown names.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "new" => Some(LunationPhase::New),
            "first_quarter" => Some(LunationPhase::FirstQuarter),
            "full" => Some(LunationPhase::Full),
            "last_quarter" => Some(LunationPhase::LastQuarter),
            _ => None,
        }
    }

    /// The four phases in source dictionary order.
    pub const ORDERED: [LunationPhase; 4] = [
        LunationPhase::New,
        LunationPhase::FirstQuarter,
        LunationPhase::Full,
        LunationPhase::LastQuarter,
    ];
}

// ---------------------------------------------------------------------------
// Ephemeris contract
// ---------------------------------------------------------------------------

/// Sun/Moon longitudes backing the lunation scan.
///
/// The solver works on the Sun–Moon elongation, which is frame-independent,
/// so [`compute_lunar_phase_jd`] only ever reads the tropical pair (the
/// source solver hard-codes `FLG_SWIEPH` even inside a sidereal session);
/// the reported Sun/Moon signs come from the chart pair (which carries the
/// session `FLG_SIDEREAL` under a sidereal zodiac). Longitudes are decimal
/// degrees; failures propagate without substituting positions. The phase helper
/// handles its declared backend errors as None; the factory wraps only helper
/// search failures and preserves errors from chart-position read-back.
pub trait LunationEphemeris {
    /// Search one phase with the provider's captured setup and error handling.
    ///
    /// The default reuses the shared scalar lunar-phase solver. Adapters may
    /// establish their documented search scope before calling that same solver.
    ///
    /// # Errors
    ///
    /// Preserves a position or setup failure from the provider. An expected
    /// backend refusal is represented by `Ok(None)`.
    fn phase_search(&self, julian_day: f64, target: f64, forward: bool) -> Result<Option<f64>> {
        crate::sky::moon_phase::solve_phase(self, julian_day, target, forward)
    }

    /// Proof that the search may skip reads whose outcome is already decided.
    ///
    /// See [`ContinuousMotion`](crate::backend::ContinuousMotion) before forwarding
    /// the proof of another service.
    ///
    /// The phase solver then proves most signs from earlier reads and the speeds
    /// of the Sun and Moon. Defaults to `None`, which reads every sample in the
    /// original order.
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<crate::backend::ContinuousMotion> {
        let _ = (range, complete_reads);
        None
    }

    /// Tropical geocentric `(sun_longitude, moon_longitude)` at a Julian Day.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError`] when the backend cannot serve the
    /// positions (out of range, missing data, ...).
    fn sun_moon_tropical(&self, julian_day: f64) -> Result<(f64, f64)>;

    /// Chart-zodiac geocentric `(sun_longitude, moon_longitude)` at a Julian
    /// Day (identical to tropical unless the factory runs sidereal).
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError`] when the backend cannot serve the
    /// positions (out of range, missing data, ...).
    fn sun_moon_chart(&self, julian_day: f64) -> Result<(f64, f64)>;
}

/// [`LunationEphemeris`] over a [`PositionService`] backend.
///
/// Issues one geocentric longitude request per body with the factory's
/// zodiac/sidereal configuration for the chart pair (mirroring the source
/// session flags: `FLG_SPEED` plus `FLG_SIDEREAL` for sidereal zodiacs) and
/// a tropical longitude-only request for the solver pair. No equatorial
/// position is consumed. No observer, no custom ayanamsa
/// (the `USER` mode is refused upstream).
pub struct BackendSunMoon<'a, B: PositionService + ?Sized> {
    /// Engine answering the lookups.
    pub backend: &'a B,
    /// Zodiac of the reported Sun/Moon longitudes.
    pub zodiac: ZodiacType,
    /// Sidereal mode (sidereal charts; never `USER` here).
    pub sidereal: Option<SiderealMode>,
}

impl<B: PositionService + ?Sized> BackendSunMoon<'_, B> {
    /// Build a provider over `backend` with the validated chart configuration.
    pub fn new(
        backend: &B,
        zodiac: ZodiacType,
        sidereal: Option<SiderealMode>,
    ) -> BackendSunMoon<'_, B> {
        BackendSunMoon {
            backend,
            zodiac,
            sidereal,
        }
    }

    /// Request Sun then Moon in the selected geocentric zodiac, in UT days.
    /// Provider errors propagate from their original read; no zero pair is made.
    fn pair(
        &self,
        julian_day: f64,
        zodiac: ZodiacType,
        sidereal: Option<SiderealMode>,
        with_speed: bool,
    ) -> Result<(f64, f64)> {
        let request = |body: BodyId, point: AstrologicalPoint| PositionRequest {
            julian_day,
            body,
            point,
            zodiac,
            sidereal,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        };
        let longitude = |request: PositionRequest| {
            if with_speed {
                self.backend
                    .ecliptic_longitude_speed(&request)
                    .map(|sample| sample.0)
            } else {
                self.backend.ecliptic_longitude(&request)
            }
        };
        let sun = longitude(request(BodyId(0), AstrologicalPoint::Sun))?;
        let moon = longitude(request(BodyId(1), AstrologicalPoint::Moon))?;
        Ok((sun, moon))
    }
}

impl<B: PositionService + ?Sized> LunationEphemeris for BackendSunMoon<'_, B> {
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<crate::backend::ContinuousMotion> {
        self.backend.continuous_motion(range, complete_reads)
    }

    fn sun_moon_tropical(&self, julian_day: f64) -> Result<(f64, f64)> {
        self.pair(julian_day, ZodiacType::Tropical, None, false)
    }

    fn sun_moon_chart(&self, julian_day: f64) -> Result<(f64, f64)> {
        self.pair(julian_day, self.zodiac, self.sidereal, true)
    }
}

// ---------------------------------------------------------------------------
// Angular helper (canonical: [`crate::foundation::utilities::wrap_180`])
// ---------------------------------------------------------------------------

#[cfg(test)]
use crate::foundation::utilities::wrap_180;

// ---------------------------------------------------------------------------
// Phase solver (source `moon_phase_details/utils.py::compute_lunar_phase_jd`)
// ---------------------------------------------------------------------------

/// Julian Day when the Sun–Moon longitudinal separation reaches
/// `target_angle`, or `None` when the calculation fails or no phase occurs
/// within the ±31-day search window.
///
/// A target outside `[0, 360)` is normalized into range first (source
/// `target_angle % 360.0`, Euclidean here). `forward` selects the first
/// occurrence after `jd_start`; `!forward` selects the most recent
/// occurrence at or before `jd_start`.
///
/// Daily samples bracket the nearest genuine crossing in the requested
/// direction first — a real crossing rises ~12° between samples, unlike the
/// ~360° sawtooth wrap — then bisection converges inside that one-day bracket
/// to ~1 second precision. The shared helper handles its declared backend
/// failures as `None`; the factory treats None as a failed search and reports
/// its documented no-positions message rather than returning a partial range.
///
/// # Examples
///
/// ```rust
/// use kerykeion_core::foundation::error::Result;
/// use kerykeion_core::sky::lunations::{LunationEphemeris, compute_lunar_phase_jd};
///
/// struct Linear;
///
/// impl LunationEphemeris for Linear {
///     fn sun_moon_tropical(&self, jd: f64) -> Result<(f64, f64)> {
///         let t = jd - 2460000.5;
///         Ok((t, 10.0 + 13.1763966 * t))
///     }
///     fn sun_moon_chart(&self, jd: f64) -> Result<(f64, f64)> {
///         self.sun_moon_tropical(jd)
///     }
/// }
///
/// // Moon 10° past the Sun, separating at 12.176°/day: the next new Moon is
/// // (360 − 10) / 12.1763966 days out, to solver precision.
/// let hit = compute_lunar_phase_jd(&Linear, 2460000.5, 0.0, true).unwrap();
/// assert!((hit - (2460000.5 + 350.0 / 12.1763966)).abs() < 2.0 / 86_400.0);
/// ```
pub fn compute_lunar_phase_jd<E: LunationEphemeris + ?Sized>(
    ephemeris: &E,
    jd_start: f64,
    target_angle: f64,
    forward: bool,
) -> Option<f64> {
    lunar_phase_search(ephemeris, jd_start, target_angle, forward)
        .ok()
        .flatten()
}

/// Run the existing phase search while preserving its original backend error.
/// A missing crossing remains None; no backend error is relabeled or retried.
/// Inputs and the result are UT Julian days; target angles are degrees.
pub fn try_compute_lunar_phase_jd<E: LunationEphemeris + ?Sized>(
    ephemeris: &E,
    jd_start: f64,
    target_angle: f64,
    forward: bool,
) -> Result<Option<f64>> {
    lunar_phase_search(ephemeris, jd_start, target_angle, forward)
}

/// Fallible core of [`compute_lunar_phase_jd`].
///
/// `Ok(None)` means the search window holds no crossing (a lunar phase
/// always recurs within it, so the factory treats this as a swallowed
/// backend error rather than "no more events"); `Err` carries the first
/// backend failure with its detail for the factory's normalized message.
fn lunar_phase_search<E: LunationEphemeris + ?Sized>(
    ephemeris: &E,
    jd_start: f64,
    target_angle: f64,
    forward: bool,
) -> Result<Option<f64>> {
    phase_search::search(ephemeris, jd_start, target_angle, forward)
}

// ---------------------------------------------------------------------------
// Output models
// ---------------------------------------------------------------------------

/// A single lunation (New / First Quarter / Full / Last Quarter).
///
/// Source: `LunationModel` (`phase`, `julian_day`, `iso_utc`, `sun`, `moon`
/// — same field names and order). The Sun/Moon points carry sign geometry
/// from [`crate::foundation::angles::point_from_degree`]; speeds are not reported
/// upstream and stay absent, as do the chart-only fields (`house`,
/// `retrograde`, ...), which are `None` exactly like the source
/// `get_kerykeion_point_from_degree` defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lunation {
    /// Recorded phase label. Stored models accept plain text; the search keeps
    /// its separate four-phase vocabulary and projects the selected name here.
    pub phase: String,
    /// Julian Day (UT) of the exact phase. Stored scalars use the shared checked
    /// non-strict model reader without searching or validating the timestamp.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub julian_day: f64,
    /// ISO 8601 UTC datetime of the exact phase (source `jd_to_iso_utc`).
    pub iso_utc: String,
    /// Sun position at the phase.
    pub sun: ChartPoint,
    /// Moon position at the phase.
    pub moon: ChartPoint,
}

/// Ordered lunations within a Julian Day range.
///
/// Source: `LunationsCollectionModel` (`start_jd`, `end_jd`, `lunations`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LunationsCollection {
    /// Requested range start (Julian Day, UT). Stored input uses the shared
    /// scalar reader; range validation remains a separate factory operation.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub start_jd: f64,
    /// Requested range end (Julian Day, UT), admitted through the same scalar
    /// reader. Reading a stored collection does not sort or scan its events.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub end_jd: f64,
    /// Recorded lunations in caller order; the search sorts its produced events.
    pub lunations: Vec<Lunation>,
}

// ---------------------------------------------------------------------------
// Zodiac validation (source `lunations/factory.py::_validate_zodiac`)
// ---------------------------------------------------------------------------

/// Validated zodiac configuration for the lunation scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZodiacConfig {
    /// Tropical or sidereal reported longitudes.
    pub zodiac: ZodiacType,
    /// Ayanamsa for sidereal runs (never `USER` here).
    pub sidereal: Option<SiderealMode>,
}

/// Select the chart frame for lunation positions. Tropical searches ignore
/// the mode. Sidereal searches require a mode with a defined epoch.
///
/// # Errors
/// Returns an error when the sidereal mode is absent or needs a custom epoch.
pub fn validate_zodiac(zodiac: ZodiacType, sidereal: Option<SiderealMode>) -> Result<ZodiacConfig> {
    let sidereal = crate::techniques::predictive::search_sidereal_mode(
        zodiac,
        sidereal,
        "LunationFinderFactory",
    )
    .map_err(|error| KerykeionError::ApplicationError(error.to_string()))?;
    Ok(ZodiacConfig { zodiac, sidereal })
}

// ---------------------------------------------------------------------------
// ISO timestamp (source `predictive/utils.py::jd_to_iso_utc`)
// ---------------------------------------------------------------------------

/// Format a Julian Day (UT) as an ISO 8601 UTC string with seconds.
///
/// Canonical implementation: [`crate::techniques::predictive::jd_to_iso_utc`].
/// Proleptic Gregorian fields for every instant (the source decomposes with
/// `ephe.revjul` in `GREG_CAL`, never the Julian branch — so a BCE *event*
/// timestamp is standards-conformant, unlike BCE *natal* dates which use the
/// historical Julian convention). Rounds to the nearest second; an instant
/// that rounds up to 24:00:00 rolls over to 00:00:00 of the next calendar
/// day rather than clamping. Negative (BCE) years carry an extended-year
/// sign; the suffix is always `Z`.
#[cfg(test)]
fn jd_to_iso_utc(jd: f64) -> Result<String> {
    crate::techniques::predictive::jd_to_iso_utc(jd)
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// Validated bounds and ordered phases for a lunation scan.
#[derive(Debug, Clone)]
pub struct LunationRange {
    start: f64,
    end: f64,
    phases: Vec<LunationPhase>,
}

impl LunationRange {
    /// Select phases within the supplied bounds in Julian days (UT).
    ///
    /// An omitted phase list selects all four phases. An empty list selects
    /// no phases. Repeated phase names retain their first occurrence.
    ///
    /// # Errors
    ///
    /// Rejects invalid Julian bounds and reports unknown names in sorted order.
    pub fn from_julian_days(bounds: (f64, f64), phases: Option<&[&str]>) -> Result<Self> {
        let (start, end) = bounds;
        crate::techniques::predictive::validate_julian_bounds(start, end)
            .map_err(|error| KerykeionError::value_error(error.to_string()))?;
        Ok(Self {
            start,
            end,
            phases: phase_search::targets(phases)?,
        })
    }

    /// Scan the admitted range using explicit ephemeris and calendar services.
    ///
    /// The provider's configuration callback runs only for a nonempty scan.
    /// Returned events use whole UTC seconds and are sorted by Julian day.
    ///
    /// # Errors
    ///
    /// Reports an invalid sidereal mode, excessive range, configuration
    /// failure, or a failed search, position read or calendar conversion.
    pub fn scan_with_calendar<E: LunationEphemeris + ?Sized>(
        self,
        provider: &E,
        zodiac: ZodiacType,
        mode: Option<SiderealMode>,
        calendar: &dyn crate::techniques::progressions::ProgressionCalendar,
        configure: Option<&dyn Fn(ZodiacConfig) -> Result<()>>,
    ) -> Result<LunationsCollection> {
        phase_search::scan_with_calendar(provider, self, zodiac, mode, configure, calendar)
    }
}

/// Find lunations within a date range, ordered chronologically.
///
/// Source: `LunationFinderFactory` in `lunations/factory.py`.
pub struct LunationFinderFactory;

impl LunationFinderFactory {
    /// Admit ISO bounds using the shared UTC range parser.
    ///
    /// A date-only upper bound includes its complete final day.
    ///
    /// # Errors
    ///
    /// Returns the original ISO failure with the public lunation-range context.
    pub fn iso_range_bounds(start: &str, end: &str) -> Result<(f64, f64)> {
        phase_search::iso_bounds(start, end)
    }

    /// Scan a typed provider with an explicitly captured calendar and setup.
    ///
    /// Validation runs before `configure`; empty or inverted ranges do not
    /// open a provider scope. The calendar uses the existing predictive
    /// whole-second projection for each returned event.
    ///
    /// # Errors
    ///
    /// Preserves range, phase and zodiac validation errors. Search failures
    /// receive the public search context; read-back and calendar errors retain
    /// their original carrier.
    pub fn from_julian_day_with_calendar<E: LunationEphemeris + ?Sized>(
        provider: &E,
        bounds: (f64, f64),
        phases: Option<&[&str]>,
        zodiac: ZodiacType,
        mode: Option<SiderealMode>,
        calendar: &dyn crate::techniques::progressions::ProgressionCalendar,
        configure: Option<&dyn Fn(ZodiacConfig) -> Result<()>>,
    ) -> Result<LunationsCollection> {
        phase_search::from_julian_day_with_calendar(
            provider, bounds, phases, zodiac, mode, configure, calendar,
        )
    }

    /// Find lunations between two ISO date(time) strings (treated as UTC).
    ///
    /// A date-only `end_date` means "through the end of that UTC day".
    /// Offset-aware bounds convert to UTC first (mirroring the source
    /// `_to_utc_naive`), so `+02:00` inputs name the same instant as their
    /// naive-UTC reading. `phases` selects a subset of `"new"`/`"first_quarter"`/`"full"`/
    /// `"last_quarter"` (`None` scans all four; an explicit empty list scans
    /// none). `zodiac_type` is `"Tropical"` or `"Sidereal"`; phase *times*
    /// are the Sun–Moon elongation and are zodiac-independent (the ayanamsha
    /// cancels in the separation) — only the reported Sun/Moon signs shift
    /// under a sidereal zodiac.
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
    /// use kerykeion_core::sky::lunations::LunationFinderFactory;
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
    /// let collection = LunationFinderFactory::from_iso_range(
    ///     &Unused,
    ///     "2026-02-01",
    ///     "2026-01-01",
    ///     None,
    ///     ZodiacType::Tropical,
    ///     None,
    /// )
    /// .unwrap();
    /// assert!(collection.lunations.is_empty());
    /// ```
    pub fn from_iso_range<B: PositionService + ?Sized>(
        backend: &B,
        start_date: &str,
        end_date: &str,
        phases: Option<&[&str]>,
        zodiac_type: ZodiacType,
        sidereal_mode: Option<SiderealMode>,
    ) -> Result<LunationsCollection> {
        let provider = DeferredBackend {
            backend,
            frame: std::cell::RefCell::new(None),
        };
        let configure = |config| provider.configure(config);
        phase_search::from_iso_range(
            &provider,
            start_date,
            end_date,
            phases,
            zodiac_type,
            sidereal_mode,
            Some(&configure),
        )
    }

    /// Find all requested lunations in `[start_jd, end_jd]`.
    ///
    /// Each phase is scanned independently, stepping half a synodic month
    /// past each hit (clear of the just-found event without skipping the
    /// next occurrence); the merged results sort chronologically. An
    /// inverted range scans nothing. Only genuine hits count: a solver echo
    /// whose true angle misses the target is skipped.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] with the verbatim source
    /// text for non-finite bounds (`ValueError` upstream), unknown phase
    /// names, oversized ranges, zodiac misconfiguration and mid-scan backend
    /// failures from the phase helper. Position read-back errors propagate raw,
    /// as do checked timestamp and point/model construction failures.
    pub fn from_julian_day<B: PositionService + ?Sized>(
        backend: &B,
        start_jd: f64,
        end_jd: f64,
        phases: Option<&[&str]>,
        zodiac_type: ZodiacType,
        sidereal_mode: Option<SiderealMode>,
    ) -> Result<LunationsCollection> {
        let provider = DeferredBackend {
            backend,
            frame: std::cell::RefCell::new(None),
        };
        let configure = |config| provider.configure(config);
        phase_search::from_julian_day(
            &provider,
            start_jd,
            end_jd,
            phases,
            zodiac_type,
            sidereal_mode,
            Some(&configure),
        )
    }
}

/// Borrow a backend while deferring chart-frame projection until session entry.
/// Tropical search and chart positions reuse the existing paired position owner.
struct DeferredBackend<'a, B: ?Sized> {
    backend: &'a B,
    frame: std::cell::RefCell<Option<ZodiacConfig>>,
}
impl<B: PositionService + ?Sized> DeferredBackend<'_, B> {
    fn configure(&self, config: ZodiacConfig) -> Result<()> {
        self.frame.replace(Some(config));
        Ok(())
    }
}
impl<B: PositionService + ?Sized> LunationEphemeris for DeferredBackend<'_, B> {
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<crate::backend::ContinuousMotion> {
        self.backend.continuous_motion(range, complete_reads)
    }

    fn sun_moon_tropical(&self, jd: f64) -> Result<(f64, f64)> {
        BackendSunMoon::new(self.backend, ZodiacType::Tropical, None).sun_moon_tropical(jd)
    }
    fn sun_moon_chart(&self, jd: f64) -> Result<(f64, f64)> {
        let config = self.frame.borrow().ok_or_else(|| {
            KerykeionError::InvalidConfiguration(
                "lunation chart read outside its configured session".into(),
            )
        })?;
        BackendSunMoon::new(self.backend, config.zodiac, config.sidereal).sun_moon_chart(jd)
    }
}

// ---------------------------------------------------------------------------
// Unit tests (closed-form stub engine + contract texts)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{EclipticPosition, EngineId, EphemerisSource, PrecisionClass};

    /// Linear Sun/Moon engine: exact closed-form event times prove the
    /// bracketing/bisection loop without any backend.
    struct Linear {
        sun0: f64,
        moon0: f64,
        sun_speed: f64,
        moon_speed: f64,
    }

    impl Linear {
        fn new(sun0: f64, moon0: f64) -> Self {
            Linear {
                sun0,
                moon0,
                sun_speed: 0.98564736,
                moon_speed: 13.1763966,
            }
        }

        fn longitudes(&self, jd: f64) -> (f64, f64) {
            let t = jd - 2460000.5;
            (
                (self.sun0 + self.sun_speed * t).rem_euclid(360.0),
                (self.moon0 + self.moon_speed * t).rem_euclid(360.0),
            )
        }
    }

    impl LunationEphemeris for Linear {
        fn sun_moon_tropical(&self, jd: f64) -> Result<(f64, f64)> {
            Ok(self.longitudes(jd))
        }

        fn sun_moon_chart(&self, jd: f64) -> Result<(f64, f64)> {
            Ok(self.longitudes(jd))
        }
    }

    impl PositionService for Linear {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn position(&self, request: &PositionRequest) -> Result<EclipticPosition> {
            let t = request.julian_day - 2460000.5;
            let (longitude, longitude_speed) = match request.body.0 {
                0 => (
                    (self.sun0 + self.sun_speed * t).rem_euclid(360.0),
                    self.sun_speed,
                ),
                1 => (
                    (self.moon0 + self.moon_speed * t).rem_euclid(360.0),
                    self.moon_speed,
                ),
                other => {
                    return Err(KerykeionError::UnsupportedCapability {
                        operation: format!("linear stub body {other}"),
                        reason: "the stub serves Sun/Moon only".to_owned(),
                    });
                }
            };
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

    struct Failing(&'static str);

    impl LunationEphemeris for Failing {
        fn sun_moon_tropical(&self, _jd: f64) -> Result<(f64, f64)> {
            Err(KerykeionError::BackendFailure(self.0.to_owned()))
        }

        fn sun_moon_chart(&self, _jd: f64) -> Result<(f64, f64)> {
            Err(KerykeionError::BackendFailure(self.0.to_owned()))
        }
    }

    impl PositionService for Failing {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn position(&self, _request: &PositionRequest) -> Result<EclipticPosition> {
            Err(KerykeionError::BackendFailure(self.0.to_owned()))
        }
    }

    struct PanicBackend;

    impl PositionService for PanicBackend {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn position(&self, _request: &PositionRequest) -> Result<EclipticPosition> {
            panic!("provider must not be queried")
        }
    }

    /// Locked elongation (no crossing ever): solver finds no bracket.
    struct Locked;

    impl LunationEphemeris for Locked {
        fn sun_moon_tropical(&self, _jd: f64) -> Result<(f64, f64)> {
            Ok((100.0, 100.0))
        }

        fn sun_moon_chart(&self, _jd: f64) -> Result<(f64, f64)> {
            Ok((100.0, 100.0))
        }
    }

    impl PositionService for Locked {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn position(&self, request: &PositionRequest) -> Result<EclipticPosition> {
            let longitude = match request.body.0 {
                0 | 1 => 100.0,
                other => {
                    return Err(KerykeionError::UnsupportedCapability {
                        operation: format!("locked stub body {other}"),
                        reason: "the stub serves Sun/Moon only".to_owned(),
                    });
                }
            };
            Ok(EclipticPosition {
                longitude,
                latitude: 0.0,
                distance: 1.0,
                longitude_speed: 0.0,
                latitude_speed: 0.0,
                distance_speed: 0.0,
                declination: 0.0,
                source: EphemerisSource::Analytical,
                precision_class: PrecisionClass::Analytical,
                source_is_requested: true,
            })
        }
    }

    const REL_SPEED: f64 = 13.1763966 - 0.98564736;

    #[test]
    fn solver_finds_next_new_moon() {
        // Moon 10° past the Sun: next new Moon is (360 − 10)/rel out.
        let engine = Linear::new(0.0, 10.0);
        let hit = compute_lunar_phase_jd(&engine, 2460000.5, 0.0, true).unwrap();
        assert!((hit - (2460000.5 + 350.0 / REL_SPEED)).abs() < 2.0 / 86_400.0);
    }

    #[test]
    fn solver_finds_previous_full_moon() {
        // Separation 190° (10° past full): backward finds it 10/rel ago.
        let engine = Linear::new(0.0, 190.0);
        let hit = compute_lunar_phase_jd(&engine, 2460000.5, 180.0, false).unwrap();
        assert!((hit - (2460000.5 - 10.0 / REL_SPEED)).abs() < 2.0 / 86_400.0);
    }

    #[test]
    fn solver_returns_none_without_crossing() {
        // Locked elongation: no bracket inside the window.
        assert_eq!(
            compute_lunar_phase_jd(&Locked, 2460000.5, 180.0, true),
            None
        );
    }

    #[test]
    fn solver_degrades_backend_errors_to_none() {
        assert_eq!(
            compute_lunar_phase_jd(&Failing("boom"), 2460000.5, 0.0, true),
            None
        );
    }

    #[test]
    fn scan_counts_four_phases_over_one_synodic_month() {
        // Start just after a new Moon: one of each phase within ~30 days.
        let engine = Linear::new(0.0, 1.0);
        let start = 2460000.5;
        let collection = LunationFinderFactory::from_julian_day(
            &engine,
            start,
            start + 30.0,
            None,
            ZodiacType::Tropical,
            None,
        )
        .unwrap();
        assert_eq!(collection.lunations.len(), 4);
        let phases: Vec<&str> = collection
            .lunations
            .iter()
            .map(|lun| lun.phase.as_str())
            .collect();
        assert_eq!(phases, vec!["first_quarter", "full", "last_quarter", "new"]);
        // Chronological order and closed-form instants (separation 1° at
        // start; targets 90/180/270/360 ahead at the relative speed).
        let mut prev = start;
        for (lun, target) in collection.lunations.iter().zip([90.0, 180.0, 270.0, 360.0]) {
            assert!(lun.julian_day > prev);
            assert!((lun.julian_day - (start + (target - 1.0) / REL_SPEED)).abs() < 2.0 / 86_400.0);
            prev = lun.julian_day;
        }
    }

    #[test]
    fn scan_rejects_degenerate_echoes() {
        // Start 0.05 days after a new Moon: the solver echoes its start, the
        // angle guard drops it, and the scan continues to the next lunation.
        let rel = REL_SPEED;
        let engine = Linear::new(0.0, 0.05 * rel);
        let start = 2460000.5;
        let collection = LunationFinderFactory::from_julian_day(
            &engine,
            start,
            start + 32.0,
            Some(&["new"]),
            ZodiacType::Tropical,
            None,
        )
        .unwrap();
        assert_eq!(collection.lunations.len(), 1);
        let hit = collection.lunations[0].julian_day;
        assert!((hit - (start + (360.0 - 0.05 * rel) / rel)).abs() < 2.0 / 86_400.0);
    }

    #[test]
    fn empty_phases_scan_nothing() {
        let collection = LunationFinderFactory::from_julian_day(
            &PanicBackend,
            2460000.5,
            2460030.5,
            Some(&[]),
            ZodiacType::Tropical,
            None,
        )
        .unwrap();
        assert!(collection.lunations.is_empty());
        assert_eq!(collection.start_jd, 2460000.5);
        assert_eq!(collection.end_jd, 2460030.5);
    }

    #[test]
    fn inverted_range_scans_nothing() {
        let collection = LunationFinderFactory::from_julian_day(
            &PanicBackend,
            2460030.5,
            2460000.5,
            None,
            ZodiacType::Tropical,
            None,
        )
        .unwrap();
        assert!(collection.lunations.is_empty());
    }

    #[test]
    fn phase_subset_dedups_first_wins_and_rejects_unknowns_sorted() {
        let engine = Linear::new(0.0, 1.0);
        let collection = LunationFinderFactory::from_julian_day(
            &engine,
            2460000.5,
            2460030.5,
            Some(&["full", "new", "full"]),
            ZodiacType::Tropical,
            None,
        )
        .unwrap();
        let phases: Vec<&str> = collection
            .lunations
            .iter()
            .map(|lun| lun.phase.as_str())
            .collect();
        assert_eq!(phases, vec!["full", "new"]);

        let err = LunationFinderFactory::from_julian_day(
            &engine,
            2460000.5,
            2460030.5,
            Some(&["full", "bogus", "nope", "bogus"]),
            ZodiacType::Tropical,
            None,
        )
        .unwrap_err();
        assert_eq!(err.to_string(), "Unknown phase names: bogus, nope");
    }

    #[test]
    fn julian_bound_contracts() {
        let engine = Linear::new(0.0, 1.0);
        for (start, end, name) in [
            (f64::NAN, 2460030.5, "start_jd"),
            (2460000.5, f64::INFINITY, "end_jd"),
        ] {
            let err = LunationFinderFactory::from_julian_day(
                &engine,
                start,
                end,
                None,
                ZodiacType::Tropical,
                None,
            )
            .unwrap_err();
            assert_eq!(err.to_string(), format!("{name} must be a finite number"));
        }
        let err = LunationFinderFactory::from_julian_day(
            &engine,
            0.0,
            4_000_000.0,
            None,
            ZodiacType::Tropical,
            None,
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "Date range too large to scan at the current resolution (> 200000 search steps per phase). Narrow the date range."
        );
    }

    #[test]
    fn zodiac_contract_texts() {
        let engine = Linear::new(0.0, 1.0);
        let cases = [
            (
                "Martian",
                None,
                "Unknown zodiac_type: 'Martian' (expected 'Tropical' or 'Sidereal').",
            ),
            (
                "Sidereal",
                None,
                "sidereal_mode is required when zodiac_type='Sidereal'.",
            ),
            (
                "Sidereal",
                Some("USER"),
                "sidereal_mode='USER' requires custom ayanamsha parameters, which LunationFinderFactory does not accept.",
            ),
            ("Sidereal", Some("BOGUS"), "Unknown sidereal_mode: 'BOGUS'."),
        ];
        for (zodiac, mode, expected) in cases {
            let err = crate::foundation::systems::parse_search_zodiac(zodiac, mode)
                .and_then(|(frame, mode)| {
                    LunationFinderFactory::from_julian_day(
                        &engine,
                        2460000.5,
                        2460030.5,
                        Some(&[]),
                        frame,
                        mode,
                    )
                })
                .unwrap_err();
            assert_eq!(err.to_string(), expected, "{zodiac}/{mode:?}");
        }
    }

    #[test]
    fn sidereal_readback_failure_escapes_the_search_wrapper() {
        struct ChartFailure(Linear);
        impl PositionService for ChartFailure {
            fn engine(&self) -> EngineId {
                EngineId::Swiss
            }
            fn position(&self, request: &PositionRequest) -> Result<EclipticPosition> {
                if request.zodiac == ZodiacType::Sidereal {
                    Err(KerykeionError::BackendFailure("raw chart readback".into()))
                } else {
                    self.0.position(request)
                }
            }
        }
        let error = LunationFinderFactory::from_julian_day(
            &ChartFailure(Linear::new(0.0, 10.0)),
            2460000.5,
            2460030.5,
            Some(&["new"]),
            ZodiacType::Sidereal,
            Some(SiderealMode::Lahiri),
        )
        .unwrap_err();
        assert!(
            matches!(error, KerykeionError::BackendFailure(ref text) if text == "raw chart readback")
        );
    }

    #[test]
    fn scan_failure_messages() {
        // The shared solver handles its backend failure and returns None;
        // the factory consequently uses the Source no-positions message.
        let err = LunationFinderFactory::from_julian_day(
            &Failing("orb exploded"),
            2460000.5,
            2460030.5,
            Some(&["new"]),
            ZodiacType::Tropical,
            None,
        )
        .unwrap_err();
        let text = err.to_string();
        assert!(
            text.starts_with("Lunar phase search ('new') failed at JD 2460000.50000: "),
            "{text}"
        );
        assert!(
            text.contains("the ephemeris backend could not compute Sun/Moon positions."),
            "{text}"
        );
        assert!(!text.contains("orb exploded"), "{text}");
        assert!(text.ends_with("narrow the date range."), "{text}");

        // A provider that never brackets yields the no-positions variant.
        let err = LunationFinderFactory::from_julian_day(
            &Locked,
            2460000.5,
            2460030.5,
            Some(&["full"]),
            ZodiacType::Tropical,
            None,
        )
        .unwrap_err();
        assert!(
            err.to_string().starts_with(
                "Lunar phase search ('full') failed at JD 2460000.50000: \
                 the ephemeris backend could not compute Sun/Moon positions."
            ),
            "{}",
            err.to_string()
        );
    }

    #[test]
    fn iso_range_template_and_end_widening() {
        let engine = Linear::new(0.0, 1.0);
        let err = LunationFinderFactory::from_iso_range(
            &engine,
            "not-a-date",
            "2026-02-01",
            None,
            ZodiacType::Tropical,
            None,
        )
        .unwrap_err();
        assert!(
            err.to_string().starts_with(
                "Invalid ISO date/datetime for lunation range \
                 (start_date='not-a-date', end_date='2026-02-01'): "
            ),
            "{}",
            err.to_string()
        );

        // A date-only end widens through 23:59:59.999999 UTC.
        let collection = LunationFinderFactory::from_iso_range(
            &engine,
            "2026-01-01",
            "2026-01-31",
            Some(&[]),
            ZodiacType::Tropical,
            None,
        )
        .unwrap();
        assert_eq!(
            collection.end_jd,
            julian_day_from_utc(2026, 1, 31, 23, 59, 59, 999_999_000)
        );
        assert_eq!(
            collection.start_jd,
            julian_day_from_utc(2026, 1, 1, 0, 0, 0, 0)
        );

        // Offset-aware bounds name the same instant as naive UTC.
        let naive = LunationFinderFactory::from_iso_range(
            &engine,
            "2026-04-01T00:00:00",
            "2026-04-01T01:00:00",
            Some(&[]),
            ZodiacType::Tropical,
            None,
        )
        .unwrap();
        let offset = LunationFinderFactory::from_iso_range(
            &engine,
            "2026-04-01T02:00:00+02:00",
            "2026-04-01T01:00:00Z",
            Some(&[]),
            ZodiacType::Tropical,
            None,
        )
        .unwrap();
        assert_eq!(naive.start_jd, offset.start_jd);
        assert_eq!(naive.end_jd, offset.end_jd);
    }

    #[test]
    fn iso_timestamp_rounds_and_rolls_over() {
        // Nearest-second rounding with midnight carry.
        assert_eq!(
            jd_to_iso_utc(julian_day_from_utc(2026, 3, 1, 12, 0, 0, 0)).unwrap(),
            "2026-03-01T12:00:00Z"
        );
        // 23:59:59.6 rounds up past the day boundary.
        assert_eq!(
            jd_to_iso_utc(julian_day_from_utc(2026, 3, 1, 23, 59, 59, 600_000_000)).unwrap(),
            "2026-03-02T00:00:00Z"
        );
        // BCE instants use proleptic Gregorian fields with an extended sign
        // (midnight starting 1 January of astronomical year −1).
        let bce = jd_to_iso_utc(1_720_694.5).unwrap();
        assert_eq!(bce, "-0001-01-01T00:00:00Z");
    }

    #[test]
    fn built_points_carry_sign_geometry() {
        let engine = Linear::new(0.0, 1.0);
        let collection = LunationFinderFactory::from_julian_day(
            &engine,
            2460000.5,
            2460010.5,
            Some(&["first_quarter"]),
            ZodiacType::Tropical,
            None,
        )
        .unwrap();
        assert_eq!(collection.lunations.len(), 1);
        let lun = &collection.lunations[0];
        assert_eq!(lun.phase, LunationPhase::FirstQuarter.name());
        // Elongation at the hit is the target to solver precision.
        let elong = (lun.moon.abs_pos - lun.sun.abs_pos).rem_euclid(360.0);
        assert!((elong - 90.0).abs() < 1e-3, "{elong}");
        assert_eq!(lun.sun.name, "Sun");
        assert_eq!(lun.moon.name, "Moon");
    }

    #[test]
    fn wrap_180_matches_source_edges() {
        assert_eq!(wrap_180(0.0), 0.0);
        assert_eq!(wrap_180(180.0), -180.0);
        assert_eq!(wrap_180(-180.0), -180.0);
        assert_eq!(wrap_180(350.0), -10.0);
        assert_eq!(wrap_180(-190.0), 170.0);
        assert!((wrap_180(359.999) + 0.001).abs() < 1e-9);
    }
}

/// Stored events are caller-supplied models: reading them never scans a range,
/// validates its chronological bounds, derives a phase or queries a backend.
#[cfg(test)]
mod stored_result_admission {
    use super::{Lunation, LunationsCollection};
    use serde_json::{Value, json};

    /// A manually supplied point declaration, not a calculated position.
    fn point(name: &str) -> Value {
        json!({"name":name,"quality":"Cardinal","element":"Fire","sign":"Ari",
               "sign_num":0,"position":0.25,"abs_pos":0.25,
               "emoji":"owned glyph","point_type":"AstrologicalPoint"})
    }

    /// All required event fields with a deliberately unparsed date label.
    fn lunation() -> Value {
        json!({"phase":"new","julian_day":12.5,"iso_utc":"00012",
               "sun":point("Sun"),"moon":point("Moon")})
    }

    /// All required collection fields; no factory owns or modifies this order.
    fn collection(leaf: Value) -> Value {
        json!({"start_jd":-1.25,"end_jd":20.5,"lunations":[leaf]})
    }

    #[test]
    fn stored_lunation_and_collection_julian_days_use_shared_scalar_admission() {
        let expected: Lunation = serde_json::from_value(lunation()).unwrap();
        for raw in [json!(" \t1_2.5\n"), json!("1.25e1")] {
            let mut supplied = lunation();
            supplied["julian_day"] = raw;
            let direct: Lunation = serde_json::from_value(supplied.clone()).unwrap();
            assert_eq!(direct, expected);
            let nested: LunationsCollection = serde_json::from_value(collection(supplied)).unwrap();
            assert_eq!(nested.lunations, vec![expected.clone()]);
        }
        let expected: LunationsCollection = serde_json::from_value(collection(lunation())).unwrap();
        for (field, raw) in [("start_jd", json!("-1.25")), ("end_jd", json!("2_0.5"))] {
            let mut supplied = collection(lunation());
            supplied[field] = raw;
            assert_eq!(
                serde_json::from_value::<LunationsCollection>(supplied).unwrap(),
                expected
            );
        }
        let mut supplied = collection(lunation());
        supplied["start_jd"] = json!(false);
        supplied["end_jd"] = json!(true);
        supplied["lunations"][0]["julian_day"] = json!(true);
        let direct: LunationsCollection = serde_json::from_value(supplied).unwrap();
        assert_eq!(direct.start_jd, 0.0);
        assert_eq!(direct.end_jd, 1.0);
        assert_eq!(direct.lunations[0].julian_day, 1.0);
    }

    #[test]
    fn stored_lunation_phase_and_datetime_keep_their_plain_string_domain() {
        for phase in [
            "new",
            "first_quarter",
            "full",
            "last_quarter",
            "owned phase",
            " Full ",
            "",
            "00031",
        ] {
            let mut supplied = lunation();
            supplied["phase"] = json!(phase);
            let direct: Lunation = serde_json::from_value(supplied.clone()).unwrap();
            assert_eq!(
                serde_json::to_value(&direct).unwrap()["phase"],
                json!(phase)
            );
            assert_eq!(direct.iso_utc, "00012");
            let nested: LunationsCollection = serde_json::from_value(collection(supplied)).unwrap();
            assert_eq!(nested.lunations, vec![direct]);
        }
        for iso in ["", "not a datetime", "00012", "  owned label  "] {
            let mut supplied = lunation();
            supplied["iso_utc"] = json!(iso);
            let direct: Lunation = serde_json::from_value(supplied).unwrap();
            assert_eq!(direct.iso_utc, iso);
        }
    }

    #[test]
    fn stored_lunations_keep_required_null_and_nested_point_boundaries() {
        let original = lunation();
        for field in ["phase", "julian_day", "iso_utc", "sun", "moon"] {
            let mut missing = original.clone();
            missing.as_object_mut().unwrap().remove(field);
            let mut null = original.clone();
            null[field] = Value::Null;
            for supplied in [missing, null] {
                assert!(
                    serde_json::from_value::<Lunation>(supplied.clone()).is_err(),
                    "{field}"
                );
                assert!(
                    serde_json::from_value::<LunationsCollection>(collection(supplied)).is_err(),
                    "nested {field}"
                );
            }
        }
        for (pointer, invalid) in [
            ("/phase", json!(31)),
            ("/phase", json!(true)),
            ("/iso_utc", json!(31)),
            ("/julian_day", json!("not-jd")),
            ("/julian_day", json!("NaN")),
            ("/sun", json!([])),
            ("/sun/sign", json!("ARI")),
            ("/moon/abs_pos", Value::Null),
        ] {
            let mut supplied = original.clone();
            *supplied.pointer_mut(pointer).unwrap() = invalid;
            assert!(
                serde_json::from_value::<Lunation>(supplied.clone()).is_err(),
                "{pointer}"
            );
            assert!(
                serde_json::from_value::<LunationsCollection>(collection(supplied)).is_err(),
                "nested {pointer}"
            );
        }
        let original = collection(lunation());
        for field in ["start_jd", "end_jd", "lunations"] {
            let mut missing = original.clone();
            missing.as_object_mut().unwrap().remove(field);
            let mut null = original.clone();
            null[field] = Value::Null;
            for supplied in [missing, null] {
                assert!(
                    serde_json::from_value::<LunationsCollection>(supplied).is_err(),
                    "collection {field}"
                );
            }
        }
        for (field, invalid) in [
            ("start_jd", json!("not-jd")),
            ("end_jd", json!("not-jd")),
            ("lunations", json!([null])),
        ] {
            let mut supplied = original.clone();
            supplied[field] = invalid;
            assert!(
                serde_json::from_value::<LunationsCollection>(supplied).is_err(),
                "collection {field}"
            );
        }
        let empty: LunationsCollection =
            serde_json::from_value(json!({"start_jd":0,"end_jd":1,"lunations":[]})).unwrap();
        assert!(empty.lunations.is_empty());
    }

    #[test]
    fn stored_lunations_roundtrip_supplied_bounds_order_and_duplicate_labels() {
        let first = lunation();
        let mut second = first.clone();
        second["phase"] = json!("owned phase");
        second["julian_day"] = json!(-2.5);
        second["iso_utc"] = json!("00031");
        let supplied = json!({"start_jd":20.5,"end_jd":-1.25,
                              "lunations":[first.clone(),second,first]});
        let model: LunationsCollection = serde_json::from_value(supplied.clone()).unwrap();
        assert_eq!(model.start_jd, 20.5);
        assert_eq!(model.end_jd, -1.25);
        assert_eq!(
            model
                .lunations
                .iter()
                .map(|v| v.julian_day)
                .collect::<Vec<_>>(),
            [12.5, -2.5, 12.5]
        );
        assert_eq!(model.lunations[1].iso_utc, "00031");
        let encoded = serde_json::to_value(&model).unwrap();
        assert_eq!(encoded, supplied);
        assert_eq!(
            serde_json::from_value::<LunationsCollection>(encoded).unwrap(),
            model
        );
    }
}

#[cfg(test)]
mod search_projection_dispatch_tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    struct ProjectionBackend {
        seen: RefCell<Vec<(i32, bool, ZodiacType)>>,
        fail_moon: Cell<bool>,
    }
    impl PositionService for ProjectionBackend {
        fn engine(&self) -> crate::backend::EngineId {
            crate::backend::EngineId::Swiss
        }
        fn position(&self, _: &PositionRequest) -> Result<crate::backend::EclipticPosition> {
            panic!("longitude provider must not request a complete chart position")
        }
        fn ecliptic_longitude(&self, request: &PositionRequest) -> Result<f64> {
            self.sample(request, false)
        }
        fn ecliptic_longitude_speed(&self, request: &PositionRequest) -> Result<(f64, f64)> {
            self.sample(request, true).map(|longitude| (longitude, 1.0))
        }
    }
    impl ProjectionBackend {
        fn sample(&self, request: &PositionRequest, speed: bool) -> Result<f64> {
            assert_eq!(request.perspective, Perspective::ApparentGeocentric);
            assert!(request.observer.is_none() && request.planetocentric_center.is_none());
            self.seen
                .borrow_mut()
                .push((request.body.raw(), speed, request.zodiac));
            if self.fail_moon.get() && request.body.raw() == 1 {
                return Err(KerykeionError::InvalidConfiguration(
                    "original Moon failure".into(),
                ));
            }
            Ok(10.0 + f64::from(request.body.raw()))
        }
    }
    #[test]
    fn tropical_and_chart_pairs_keep_source_order_and_required_components() {
        let backend = ProjectionBackend {
            seen: RefCell::new(Vec::new()),
            fail_moon: Cell::new(false),
        };
        let provider =
            BackendSunMoon::new(&backend, ZodiacType::Sidereal, Some(SiderealMode::Lahiri));
        assert_eq!(provider.sun_moon_tropical(2451545.0).unwrap(), (10.0, 11.0));
        assert_eq!(provider.sun_moon_chart(2451545.0).unwrap(), (10.0, 11.0));
        assert_eq!(
            *backend.seen.borrow(),
            vec![
                (0, false, ZodiacType::Tropical),
                (1, false, ZodiacType::Tropical),
                (0, true, ZodiacType::Sidereal),
                (1, true, ZodiacType::Sidereal)
            ]
        );
        backend.seen.borrow_mut().clear();
        backend.fail_moon.set(true);
        assert!(matches!(provider.sun_moon_tropical(2451545.0),
            Err(KerykeionError::InvalidConfiguration(text)) if text == "original Moon failure"));
        assert_eq!(
            *backend.seen.borrow(),
            vec![
                (0, false, ZodiacType::Tropical),
                (1, false, ZodiacType::Tropical)
            ]
        );
    }
}
