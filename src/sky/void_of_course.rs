//! Void-of-course Moon: last in-sign aspect, ingress windows, range scans.
//!
//! Source at the pinned source: `kerykeion.void_of_course_moon.factory`
//! (`VoidOfCourseMoonFactory.from_datetime` / `from_iso_range`) and
//! `kerykeion.void_of_course_moon.utils` (the Newton-refined event engine),
//! with models from `kerykeion.schemas.models` (`VoidOfCourseAspectModel`,
//! `VoidOfCourseMoonModel`, `VoidOfCourseWindowModel`,
//! `VoidOfCourseWindowsCollectionModel`), literals from
//! `kerykeion.schemas.literals` (`VocTargetPlanet`, `VocAspectName`,
//! `SIGN_CODES`) and time helpers from `kerykeion.utilities.core`
//! (`datetime_to_julian`, `julian_to_datetime`), `kerykeion.sun_times.utils`
//! (`localize_datetime`, `resolve_timezone`, `julian_day_to_utc`) and
//! `kerykeion.predictive.utils` (`is_iso_date_only`).
//!
//! The Moon is *void of course* from the instant it perfects its last exact
//! Ptolemaic aspect (conjunction, sextile, square, trine, opposition) to a
//! traditional planet (Sun, Mercury, Venus, Mars, Jupiter, Saturn) while in
//! its current sign, until it ingresses into the next sign. The result
//! depends only on geocentric ecliptic longitudes, so no observer location
//! is needed; both the tropical and sidereal zodiacs are supported (sign
//! boundaries shift with the ayanamsa, aspect perfection times do not).
//!
//! # Layering
//!
//! The engine (the private moment/window calculators) is generic over
//! [`LongitudeProvider`]: any source of `(longitude, speed)` pairs for the
//! seven classical bodies works, so unit tests run against a closed-form
//! linear stub while production runs go through [`BackendLongitudes`], the
//! [`PositionService`] adapter used by the backend conformance suite. The
//! engine itself performs no I/O and holds no global state.
//!
//! Public factories and raw utilities share the direct typed Newton and sign-walk
//! implementation. UTC conversion, localization and ISO parsing reuse existing
//! calendar/timezone owners. Providers supply typed positions and geometry only;
//! no host object or interpreted namespace participates in the calculation.

use chrono::{DateTime, Utc};
mod search;

use serde::{Deserialize, Serialize};

use crate::backend::{PositionRequest, PositionService};
use crate::configuration::settings::BodyId;
use crate::foundation::angles::julian_day_from_utc;
use crate::foundation::enums::{Sign, ZodiacType};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::{Perspective, SiderealMode};
use crate::foundation::time::ModelDateTime;

// ---------------------------------------------------------------------------
// Closed vocabularies
// ---------------------------------------------------------------------------

/// The seven bodies the engine queries: the Moon plus its six classical
/// targets.
///
/// Source: `_VOC_BODIES` in `void_of_course_moon/utils.py` (ids from the
/// shared `POINT_NUMBER_MAP`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VocBody {
    /// The Moon (id 1): the only body whose motion is refined.
    Moon,
    /// The Sun (id 0).
    Sun,
    /// Mercury (id 2).
    Mercury,
    /// Venus (id 3).
    Venus,
    /// Mars (id 4).
    Mars,
    /// Jupiter (id 5).
    Jupiter,
    /// Saturn (id 6).
    Saturn,
}

impl VocBody {
    /// The classical seven in the immutable Source body-map declaration order.
    pub const ORDERED: [Self; 7] = [
        Self::Sun,
        Self::Moon,
        Self::Mercury,
        Self::Venus,
        Self::Mars,
        Self::Jupiter,
        Self::Saturn,
    ];
    /// Source point name (`"Moon"`, `"Sun"`, ...).
    pub fn name(self) -> &'static str {
        match self {
            VocBody::Moon => "Moon",
            VocBody::Sun => "Sun",
            VocBody::Mercury => "Mercury",
            VocBody::Venus => "Venus",
            VocBody::Mars => "Mars",
            VocBody::Jupiter => "Jupiter",
            VocBody::Saturn => "Saturn",
        }
    }

    /// Domain point for backend requests and diagnostics.
    pub fn point(self) -> AstrologicalPoint {
        match self {
            VocBody::Moon => AstrologicalPoint::Moon,
            VocBody::Sun => AstrologicalPoint::Sun,
            VocBody::Mercury => AstrologicalPoint::Mercury,
            VocBody::Venus => AstrologicalPoint::Venus,
            VocBody::Mars => AstrologicalPoint::Mars,
            VocBody::Jupiter => AstrologicalPoint::Jupiter,
            VocBody::Saturn => AstrologicalPoint::Saturn,
        }
    }

    /// Native body identifier.
    pub fn body_id(self) -> BodyId {
        BodyId(match self {
            VocBody::Moon => 1,
            VocBody::Sun => 0,
            VocBody::Mercury => 2,
            VocBody::Venus => 3,
            VocBody::Mars => 4,
            VocBody::Jupiter => 5,
            VocBody::Saturn => 6,
        })
    }
}

/// Traditional aspecting bodies: the Moon itself is excluded.
///
/// Source: `VOC_BODIES` in `void_of_course_moon/utils.py`. Serializes with
/// the source spellings (`"Sun"`, ..., `"Saturn"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VocPlanet {
    /// The Sun.
    Sun,
    /// Mercury.
    Mercury,
    /// Venus.
    Venus,
    /// Mars.
    Mars,
    /// Jupiter.
    Jupiter,
    /// Saturn.
    Saturn,
}

impl VocPlanet {
    /// Source spelling.
    pub fn name(self) -> &'static str {
        match self {
            VocPlanet::Sun => "Sun",
            VocPlanet::Mercury => "Mercury",
            VocPlanet::Venus => "Venus",
            VocPlanet::Mars => "Mars",
            VocPlanet::Jupiter => "Jupiter",
            VocPlanet::Saturn => "Saturn",
        }
    }

    /// The six targets in source iteration order.
    pub const ORDERED: [VocPlanet; 6] = [
        VocPlanet::Sun,
        VocPlanet::Mercury,
        VocPlanet::Venus,
        VocPlanet::Mars,
        VocPlanet::Jupiter,
        VocPlanet::Saturn,
    ];
}

/// The five Ptolemaic (major) aspects considered for perfection.
///
/// Source: `PTOLEMAIC_ASPECTS` in `void_of_course_moon/utils.py`.
/// Serializes with the source spellings (`"conjunction"`, ...). This is the
/// family's own name/degree tuple, not the top-level predictive aspects set:
/// the scan reads its angles from here in source order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VocAspect {
    /// 0°.
    Conjunction,
    /// 60°.
    Sextile,
    /// 90°.
    Square,
    /// 120°.
    Trine,
    /// 180°.
    Opposition,
}

impl VocAspect {
    /// Source spelling.
    pub fn name(self) -> &'static str {
        match self {
            VocAspect::Conjunction => "conjunction",
            VocAspect::Sextile => "sextile",
            VocAspect::Square => "square",
            VocAspect::Trine => "trine",
            VocAspect::Opposition => "opposition",
        }
    }

    /// Exact angle in degrees (0, 60, 90, 120, 180).
    pub fn degrees(self) -> f64 {
        match self {
            VocAspect::Conjunction => 0.0,
            VocAspect::Sextile => 60.0,
            VocAspect::Square => 90.0,
            VocAspect::Trine => 120.0,
            VocAspect::Opposition => 180.0,
        }
    }

    /// The five aspects in source order.
    pub const ORDERED: [VocAspect; 5] = [
        VocAspect::Conjunction,
        VocAspect::Sextile,
        VocAspect::Square,
        VocAspect::Trine,
        VocAspect::Opposition,
    ];
}

// ---------------------------------------------------------------------------
// Longitude provider contract
// ---------------------------------------------------------------------------

/// Source of geocentric ecliptic `(longitude, speed)` pairs for the seven
/// classical bodies.
///
/// Longitudes are decimal degrees in the chart's zodiac (tropical or
/// sidereal per the enclosing factory configuration); speeds are
/// degrees/day. Failures propagate — the engine never substitutes zeros —
/// and the factory normalizes backend range failures into its documented
/// messages.
pub trait LongitudeProvider {
    /// Signed difference in degrees through the same captured geometry service.
    ///
    /// # Errors
    /// An extension's original geometry failure propagates unchanged.
    fn difference(&self, a: f64, b: f64) -> Result<f64> {
        Ok(crate::analysis::aspects::difdeg2n(a, b))
    }

    /// `(ecliptic_longitude, longitude_speed_deg_per_day)` at a Julian Day.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError`] when the backend cannot serve the position
    /// (out of range, missing data, ...).
    fn lon_speed(&self, julian_day: f64, body: VocBody) -> Result<(f64, f64)>;

    /// Proof that the search may skip reads whose outcome is already decided.
    ///
    /// See [`ContinuousMotion`](crate::backend::ContinuousMotion) before forwarding
    /// the proof of another service.
    ///
    /// The search then skips aspect candidates that lie farther away than the
    /// Moon can travel inside one sign. Defaults to `None`, which refines
    /// every candidate in the original order.
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<crate::backend::ContinuousMotion> {
        let _ = (range, complete_reads);
        None
    }
}

/// [`LongitudeProvider`] over a [`PositionService`] backend.
///
/// Issues one geocentric longitude/speed request per lookup with the factory's
/// zodiac/sidereal configuration (no observer, no custom ayanamsa — the
/// `USER` mode is refused upstream). Mirrors the source session flags
/// (`FLG_SPEED`, plus `FLG_SIDEREAL` for sidereal zodiacs).
pub struct BackendLongitudes<'a, B: PositionService + ?Sized> {
    /// Engine answering the lookups.
    pub backend: &'a B,
    /// Zodiac of the output longitudes.
    pub zodiac: ZodiacType,
    /// Sidereal mode (sidereal charts; never `USER` here).
    pub sidereal: Option<SiderealMode>,
}

impl<B: PositionService + ?Sized> BackendLongitudes<'_, B> {
    /// Build a provider over `backend` with the validated chart configuration.
    pub fn new(
        backend: &B,
        zodiac: ZodiacType,
        sidereal: Option<SiderealMode>,
    ) -> BackendLongitudes<'_, B> {
        BackendLongitudes {
            backend,
            zodiac,
            sidereal,
        }
    }
}

impl<B: PositionService + ?Sized> LongitudeProvider for BackendLongitudes<'_, B> {
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<crate::backend::ContinuousMotion> {
        self.backend.continuous_motion(range, complete_reads)
    }

    fn lon_speed(&self, julian_day: f64, body: VocBody) -> Result<(f64, f64)> {
        self.backend.ecliptic_longitude_speed(&PositionRequest {
            julian_day,
            body: body.body_id(),
            point: body.point(),
            zodiac: self.zodiac,
            sidereal: self.sidereal,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        })
    }
}

// ---------------------------------------------------------------------------
// Output models
// ---------------------------------------------------------------------------

/// An exact Ptolemaic aspect the Moon perfects to another body.
///
/// Source: `VoidOfCourseAspectModel` (`planet`, `aspect`, `aspect_degrees`,
/// `exact_time`). JSON field names and spellings match the source payload.
/// Stored input reuses scalar admission and the same degree/aspect validator;
/// it does not refine an event or consult a provider.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VocAspectEvent {
    /// The body the Moon aspects.
    pub planet: VocPlanet,
    /// Aspect name.
    pub aspect: VocAspect,
    /// The aspect's exact angle in degrees (0, 60, 90, 120, 180).
    pub aspect_degrees: f64,
    /// Stored aspect datetime, retaining local offset or timezone absence;
    /// calculated events project their existing UTC instants here.
    pub exact_time: ModelDateTime,
}

impl<'de> Deserialize<'de> for VocAspectEvent {
    /// Read owned JSON fields in declaration order, then apply the existing
    /// aspect/degree constructor check only after every field is admitted.
    /// Exact planet/aspect labels reuse their enums, the angle uses the shared
    /// non-strict scalar reader and the datetime retains its current typed
    /// representation. Unknown keys are ignored and all four fields remain
    /// required. This first-error native boundary does not reproduce Pydantic's
    /// aggregate error list or extend datetime representation.
    ///
    /// # Errors
    /// Returns the original field conversion failure, a missing-field error or
    /// the existing aspect/degree mismatch diagnostic from the constructor.
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        use serde::de::Error as _;

        let fields = serde_json::Map::<String, serde_json::Value>::deserialize(deserializer)?;
        let field = |name: &'static str| {
            fields
                .get(name)
                .ok_or_else(|| D::Error::missing_field(name))
        };
        let planet = VocPlanet::deserialize(field("planet")?)
            .map_err(|error| D::Error::custom(format!("planet: {error}")))?;
        let aspect = VocAspect::deserialize(field("aspect")?)
            .map_err(|error| D::Error::custom(format!("aspect: {error}")))?;
        let aspect_degrees =
            crate::foundation::model_validation::document::numeric_fields(field("aspect_degrees")?)
                .map_err(|error| D::Error::custom(format!("aspect_degrees: {error}")))?;
        let exact_time = ModelDateTime::deserialize(field("exact_time")?)
            .map_err(|error| D::Error::custom(format!("exact_time: {error}")))?;
        Self::from_model_datetime(planet, aspect, aspect_degrees, exact_time)
            .map_err(D::Error::custom)
    }
}

impl VocAspectEvent {
    /// Build an event, enforcing the source degree validator.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] when `aspect_degrees` is not
    /// the exact angle of `aspect` (the source model validator rejects the
    /// same mismatch).
    pub fn new(
        planet: VocPlanet,
        aspect: VocAspect,
        aspect_degrees: f64,
        exact_time: DateTime<Utc>,
    ) -> Result<Self> {
        Self::from_model_datetime(planet, aspect, aspect_degrees, exact_time.into())
    }

    /// Apply the same degree validator to an already-admitted stored datetime.
    /// UTC factory inputs and Serde fields converge here after date admission;
    /// the original constructor diagnostic and degree catalog are unchanged.
    fn from_model_datetime(
        planet: VocPlanet,
        aspect: VocAspect,
        aspect_degrees: f64,
        exact_time: ModelDateTime,
    ) -> Result<Self> {
        let expected = aspect.degrees();
        if aspect_degrees != expected {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "aspect_degrees must be {expected} for '{}'.",
                aspect.name()
            )));
        }
        Ok(VocAspectEvent {
            planet,
            aspect,
            aspect_degrees,
            exact_time,
        })
    }
}

/// Void-of-course state of the Moon at a given moment.
///
/// The Moon is void of course from the instant it perfects its last exact
/// Ptolemaic aspect to a traditional planet while in its current sign until
/// it ingresses into the next sign.
///
/// Source: `VoidOfCourseMoonModel`. Because the result depends only on
/// geocentric ecliptic longitudes, it is independent of the observer's
/// location. Stored boolean input uses shared scalar admission without
/// recomputing the state; omitted or null aspect references remain absent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoidOfCourseState {
    /// Whether the queried moment lies in the void window.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub is_void_of_course: bool,
    /// The sign the Moon currently occupies.
    pub moon_sign: Sign,
    /// The sign the Moon ingresses into next.
    pub next_sign: Sign,
    /// Stored ingress datetime, preserving its offset or timezone absence.
    /// The factory emits UTC and uses this same instant as `void_end`.
    pub ingress: ModelDateTime,
    /// Start of the void window — the Moon's last in-sign aspect, or the
    /// sign-entry moment for a whole-sign void.
    pub void_start: ModelDateTime,
    /// Stored end datetime, with its timezone presence retained. The factory
    /// emits UTC and makes it equal to `ingress`.
    pub void_end: ModelDateTime,
    /// The last exact aspect before ingress (`None` for a whole-sign void,
    /// omitted from JSON when absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_aspect: Option<VocAspectEvent>,
    /// The Moon's first exact aspect *after* ingress into `next_sign`
    /// (`None` only when the Moon makes no aspect while traversing it,
    /// omitted from JSON when absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_aspect: Option<VocAspectEvent>,
}

/// One complete void-of-course window within a scanned range.
///
/// Source: `VoidOfCourseWindowModel` (plus `duration_minutes`, computed with
/// `round(..., 2)`). Stored duration scalars reuse shared admission and retain
/// their supplied values independently of the timestamp difference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoidWindow {
    /// The sign the Moon is leaving (the void happens here).
    pub moon_sign: Sign,
    /// The sign the Moon ingresses into, ending the void.
    pub next_sign: Sign,
    /// Stored start datetime; naive values stay naive and aware offsets remain.
    pub void_start: ModelDateTime,
    /// Stored end datetime with its original timezone presence/offset.
    /// The factory emits the UTC ingress instant.
    pub void_end: ModelDateTime,
    /// Window length in minutes (half-even rounded to 2 decimals).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub duration_minutes: f64,
    /// The aspect that opened the void (`None` for a whole-sign void,
    /// omitted from JSON when absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_aspect: Option<VocAspectEvent>,
}

/// Ordered void-of-course windows intersecting a Julian Day range.
///
/// Source: `VoidOfCourseWindowsCollectionModel`. Windows are unclipped: the
/// first may start before `start_jd` and the last may end after `end_jd`.
/// Stored bounds use shared scalar admission without range validation or
/// reordering the required windows list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoidWindows {
    /// Julian Day (UT) range start.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub start_jd: f64,
    /// Julian Day (UT) range end.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub end_jd: f64,
    /// Chronologically ordered, non-overlapping windows.
    pub windows: Vec<VoidWindow>,
}

/// Public mutable aspect settings captured once for a complete calculation.
#[derive(Clone, Debug)]
pub struct VoidOfCourseSettings {
    /// Traditional target bodies, preserving caller order and duplicates.
    pub bodies: Vec<VocPlanet>,
    /// Aspect names and signed-target magnitudes in degrees, in caller order.
    pub aspects: Vec<(VocAspect, f64)>,
}
impl Default for VoidOfCourseSettings {
    fn default() -> Self {
        Self {
            bodies: VocPlanet::ORDERED.to_vec(),
            aspects: VocAspect::ORDERED
                .iter()
                .map(|aspect| (*aspect, aspect.degrees()))
                .collect(),
        }
    }
}

/// A raw aspect event before the public model's degree validator runs.
#[derive(Clone, Debug)]
pub struct RawAspect {
    /// Traditional planet receiving the aspect.
    pub planet: VocPlanet,
    /// Public aspect label.
    pub aspect: VocAspect,
    /// Supplied target magnitude in degrees.
    pub degrees: f64,
    /// UTC perfection instant.
    pub exact_time: DateTime<Utc>,
}

/// Complete typed result of a single-moment sign scan.
#[derive(Clone, Debug)]
pub struct RawMoment {
    /// Zero-based current sign.
    pub sign_index: usize,
    /// Zero-based following sign.
    pub next_sign_index: usize,
    /// The final in-sign aspect has already perfected.
    pub is_void: bool,
    /// UTC ingress closing the void window.
    pub ingress: DateTime<Utc>,
    /// Last in-sign aspect, or sign entry for a whole-sign void.
    pub void_start: DateTime<Utc>,
    /// Last in-sign aspect, if any.
    pub last_aspect: Option<RawAspect>,
    /// First aspect in the following sign, if any.
    pub next_aspect: Option<RawAspect>,
}

/// One unclipped void window from the sign-by-sign walk.
#[derive(Clone, Debug)]
pub struct RawVoidWindow {
    /// Zero-based sign the Moon is leaving.
    pub sign_index: usize,
    /// Zero-based sign at the closing ingress.
    pub next_sign_index: usize,
    /// Window duration in minutes, rounded to two decimal places.
    pub duration_minutes: f64,
    /// UTC opening instant.
    pub void_start: DateTime<Utc>,
    /// UTC ingress closing the window.
    pub void_end: DateTime<Utc>,
    /// Final aspect that opened it, absent for a whole-sign void.
    pub last_aspect: Option<RawAspect>,
}

/// Compute a raw moment using one provider and explicit captured settings.
/// `julian_day` is the Source wall-field JD; `moment` supplies its UTC comparison.
///
/// # Errors
/// Preserves original position/geometry and checked UTC-calendar failures.
pub fn compute_void_of_course(
    provider: &dyn LongitudeProvider,
    moment: DateTime<Utc>,
    julian_day: f64,
    settings: &VoidOfCourseSettings,
) -> Result<RawMoment> {
    search::moment_raw(provider, moment, julian_day, settings)
}

/// Walk complete void windows intersecting a UT Julian Day range.
///
/// # Errors
/// Preserves original provider/calendar failures and rejects exhausted capacity.
pub fn compute_void_windows(
    provider: &dyn LongitudeProvider,
    start: f64,
    end: f64,
    settings: &VoidOfCourseSettings,
) -> Result<Vec<RawVoidWindow>> {
    search::windows_raw(provider, start, end, settings)
}

// ---------------------------------------------------------------------------
// Engine constants
// ---------------------------------------------------------------------------

/// Strict angular-residual threshold in degrees, not a universal time accuracy.
const ANGLE_EPSILON: f64 = 1e-5;

/// Fixed Newton evaluation budget; reaching it does not establish convergence.
const MAX_ITERATIONS: usize = 6;

/// Inherited mean lunar motion (degrees/day) for nonpositive coarse speed.
/// Used to seed sign/aspect estimates, never to replace refinement readings or
/// certify convergence; synthetic providers can still return zero/reverse speed.
const MEAN_LUNAR_SPEED: f64 = 13.176;

// ---------------------------------------------------------------------------
// Engine
// ---------------------------------------------------------------------------

/// Newton-refine the Julian Day at which the Moon reaches `target_longitude`.
///
/// `guess_days` seeds a UT-day offset from `jd0` under locally linear motion.
/// Zero speed or a small angular error returns the current iterate; the fixed
/// budget otherwise returns its final update without evaluating it again.
#[cfg(test)]
fn moon_crossing_jd(
    provider: &dyn LongitudeProvider,
    jd0: f64,
    target_longitude: f64,
    guess_days: f64,
) -> Result<f64> {
    search::crossing(provider, jd0, target_longitude, guess_days)
}

/// Newton-refine the Julian Day where the Moon–body separation equals
/// `signed_target`.
///
/// Source: `_aspect_perfection_jd`. Returns `None` when the iteration does
/// not reach the target within [`ANGLE_EPSILON`] after [`MAX_ITERATIONS`]
/// (or the relative speed degenerates), so a non-converged iterate is never
/// accepted as an exact aspect instant. Provider failures propagate as
/// errors (the source lets backend exceptions escape the same way).
#[cfg(test)]
fn aspect_perfection_jd(
    provider: &dyn LongitudeProvider,
    jd_guess: f64,
    body: VocBody,
    signed_target: f64,
) -> Result<Option<f64>> {
    search::perfection(provider, jd_guess, body, signed_target)
}

/// Every exact Moon→target aspect perfecting within `[win_start, win_end)`.
///
/// Source: `_aspects_in_window`. `jd_ref` seeds the linear approximation, so
/// it must lie inside (or very near) the window. `start_tol`/`end_tol`
/// (Julian Days) widen or tighten each boundary: the in-sign scan keeps the
/// entry side wide (the backward Newton seed overshoots, ~86 s) and the cusp
/// side tight; the next-sign scan tightens the entry side too so the shared
/// cusp aspect is not double-counted. The returned list is deduplicated on
/// `(planet, aspect)` identity — within one sign the Moon's separation from
/// each body is monotonic, so each pair perfects at most once (identity, not
/// a rounded instant, is the key: a minute bucket could split one event
/// whose seeds straddle a minute boundary) — and ordered
/// by `exact_time`.
#[cfg(test)]
fn aspects_in_window(
    provider: &dyn LongitudeProvider,
    jd_ref: f64,
    win_start_jd: f64,
    win_end_jd: f64,
    start_tol: f64,
    end_tol: f64,
) -> Result<Vec<VocAspectEvent>> {
    search::aspects(
        provider,
        jd_ref,
        win_start_jd,
        win_end_jd,
        start_tol,
        end_tol,
    )
}

/// Internal outcome of [`compute_moment`] before model assembly.
#[cfg(test)]
struct MomentOutcome {
    sign_index: usize,
    is_void: bool,
    ingress: DateTime<Utc>,
    void_start: DateTime<Utc>,
    last_aspect: Option<VocAspectEvent>,
    next_aspect: Option<VocAspectEvent>,
}

/// Compute the Moon's void-of-course state at a UTC instant.
///
/// Source: `compute_void_of_course`. `is_void_of_course` is true exactly
/// when the last in-sign aspect has already perfected by `moment_utc`.
/// `next_aspect` is sought in the *next* sign — never reused from the
/// current-sign list.
#[cfg(test)]
fn compute_moment(
    provider: &dyn LongitudeProvider,
    moment_utc: DateTime<Utc>,
    jd0: f64,
) -> Result<MomentOutcome> {
    search::moment(provider, moment_utc, jd0)
}

/// Every void-of-course window intersecting `[start_jd, end_jd]`.
///
/// Source: `compute_void_windows`. Walks the Moon sign by sign: for each
/// span, the last exact Ptolemaic aspect perfected inside the sign opens the
/// void, the sign ingress closes it. A sign with no aspect at all yields a
/// whole-sign void. Windows are returned **unclipped** — a window may start
/// before `start_jd` or end after `end_jd`. An inverted range scans nothing.
#[cfg(test)]
fn compute_windows(
    provider: &dyn LongitudeProvider,
    start_jd: f64,
    end_jd: f64,
) -> Result<Vec<RawWindow>> {
    search::windows(provider, start_jd, end_jd)
}

/// One engine-level window (sign indices are 0=Aries…11=Pisces).
#[cfg(test)]
struct RawWindow {
    sign_index: usize,
    void_start: DateTime<Utc>,
    void_end: DateTime<Utc>,
    last_aspect: Option<VocAspectEvent>,
}

// ---------------------------------------------------------------------------
// Julian Day ↔ UTC datetime
// ---------------------------------------------------------------------------

/// Convert a Julian Day (UT) to a timezone-aware UTC `datetime`.
///
/// Port of `julian_to_datetime` (proleptic Gregorian for all CE dates) plus
/// the `julian_day_to_utc` range guard: instants before 1 CE or after
/// 9999 CE fail, since no platform datetime represents them.
///
/// The day fraction converts via round-half-even microsecond rounding,
/// matching the probed `timedelta(days=...)` constructor behavior.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the source message shape
/// when the instant lies outside civil years 1 to 9999.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::sky::void_of_course::julian_day_to_utc;
///
/// let dt = julian_day_to_utc(2451545.0).unwrap();
/// assert_eq!(dt.to_rfc3339(), "2000-01-01T12:00:00+00:00");
/// ```
pub fn julian_day_to_utc(jd: f64) -> Result<DateTime<Utc>> {
    search::julian_utc(jd)
}

/// Render a UTC instant like the source aware-`isoformat` (`"+00:00"`
/// suffix, six fractional digits only when nonzero).
///
/// Used for the backend-range error messages, which interpolate
/// `moment_utc.isoformat()`.
///
/// # Example
///
/// ```rust
/// use chrono::{TimeZone, Utc};
/// use kerykeion_core::sky::void_of_course::format_utc_iso;
///
/// let dt = Utc.with_ymd_and_hms(2026, 6, 1, 7, 0, 0).unwrap();
/// assert_eq!(format_utc_iso(&dt), "2026-06-01T07:00:00+00:00");
/// ```
pub fn format_utc_iso(moment: &DateTime<Utc>) -> String {
    use chrono::{Datelike, Timelike};
    let date = moment.date_naive();
    let time = moment.time();
    let base = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        date.year(),
        date.month(),
        date.day(),
        time.hour(),
        time.minute(),
        time.second()
    );
    let nanos = time.nanosecond();
    if nanos == 0 {
        format!("{base}+00:00")
    } else {
        format!("{base}.{:06}+00:00", nanos / 1_000)
    }
}

// ---------------------------------------------------------------------------
// Zodiac validation
// ---------------------------------------------------------------------------

/// Validated zodiac configuration for the factories.
///
/// Source: `_validate_zodiac` in `void_of_course_moon/factory.py`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZodiacConfig {
    /// Tropical or sidereal output longitudes.
    pub zodiac: ZodiacType,
    /// Ayanamsa for sidereal charts (never `USER` here).
    pub sidereal: Option<SiderealMode>,
}

/// Check the frame selected for a void-of-course search.
///
/// # Errors
/// A sidereal search requires a mode with a built-in epoch and offset.
pub fn validate_zodiac(zodiac: ZodiacType, sidereal: Option<SiderealMode>) -> Result<ZodiacConfig> {
    let sidereal = crate::techniques::predictive::search_sidereal_mode(
        zodiac,
        sidereal,
        "VoidOfCourseMoonFactory",
    )
    .map_err(|error| KerykeionError::ApplicationError(error.to_string()))?;
    Ok(ZodiacConfig { zodiac, sidereal })
}

/// Local date and clock for a void-of-course inquiry.
#[derive(Clone, Copy, Debug)]
pub struct VoidOfCourseLocalMoment<'a> {
    /// Civil year in 1–9999.
    pub year: i32,
    /// Calendar month in 1–12.
    pub month: i32,
    /// Day within the selected month.
    pub day: i32,
    /// Local hour in 0–23.
    pub hour: i32,
    /// Local minute in 0–59.
    pub minute: i32,
    /// IANA timezone key for this wall time.
    pub zone: &'a str,
}

// ---------------------------------------------------------------------------
// Civil wall-time resolution (from_datetime path)
// ---------------------------------------------------------------------------

/// Exercise public clock stages through the same primitive adapter in tests.
#[cfg(test)]
fn resolve_factory_moment(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    zone: &str,
) -> Result<DateTime<Utc>> {
    search::local_moment(year, month, day, hour, minute, zone)
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// Factory for the void-of-course Moon at a given moment or over a range.
///
/// The Moon is *void of course* once it has perfected its last exact
/// Ptolemaic aspect to a traditional planet while in its current sign, and
/// remains void until it ingresses into the next sign. The aspecting set
/// follows the classical definition: the modern outer planets are
/// intentionally excluded. Both the tropical
/// and sidereal zodiacs are supported; under a sidereal zodiac the sign
/// boundaries (and hence the ingresses) shift by the chosen ayanamsha.
///
/// Source: `VoidOfCourseMoonFactory` in `void_of_course_moon/factory.py`.
pub struct VoidOfCourseMoonFactory;

/// Transport requests to an unsized actual backend without changing its policy.
struct BorrowedBackend<'a, B: ?Sized>(&'a B);
impl<B: PositionService + ?Sized> PositionService for BorrowedBackend<'_, B> {
    fn engine(&self) -> crate::backend::EngineId {
        self.0.engine()
    }
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<crate::backend::ContinuousMotion> {
        self.0.continuous_motion(range, complete_reads)
    }
    fn position(&self, request: &PositionRequest) -> Result<crate::backend::EclipticPosition> {
        self.0.position(request)
    }
    fn ecliptic_longitude_speed(&self, request: &PositionRequest) -> Result<(f64, f64)> {
        self.0.ecliptic_longitude_speed(request)
    }
}

impl VoidOfCourseMoonFactory {
    /// Enter a range calculation scope only when it can contain a window.
    ///
    /// # Errors
    /// Preserves an original setup error before the factory's search handler.
    pub fn configure_window_range(
        start: f64,
        end: f64,
        configure: &dyn Fn() -> Result<()>,
    ) -> Result<()> {
        if end > start {
            configure()?;
        }
        Ok(())
    }

    /// Resolve the public local clock through an explicit host timezone snapshot.
    /// Zone resolution precedes civil admission, as in the public factory.
    ///
    /// # Errors
    /// Preserves the shared timezone, civil, fold/gap and UTC capacity errors.
    pub fn local_moment_with_paths(
        moment: VoidOfCourseLocalMoment<'_>,
        paths: &crate::foundation::host_timezone::HostTimezonePaths,
    ) -> Result<DateTime<Utc>> {
        search::local_moment_with_paths(moment, paths)
    }

    /// Admit ISO bounds through the existing shared UTC range owner.
    /// Date-only upper bounds include their full final day.
    ///
    /// # Errors
    /// Parser failures retain their original cause with this factory's context.
    pub fn iso_range_bounds(start: &str, end: &str) -> Result<(f64, f64)> {
        crate::sky::lunations::LunationFinderFactory::iso_range_bounds(start, end).map_err(|error| {
            match error {
                KerykeionError::ApplicationWithCause { cause, .. } => KerykeionError::ApplicationWithCause {
                    message: format!(
                        "Invalid ISO date/datetime for void-of-course range (start_date={}, end_date={}): {cause}",
                        crate::foundation::utilities::python_repr_str(start), crate::foundation::utilities::python_repr_str(end),
                    ), cause,
                },
                error => error,
            }
        })
    }

    /// Compute the void-of-course Moon state for a civil moment.
    ///
    /// The local clock is resolved before searching. A sidereal zodiac requires
    /// a built-in ayanamsha. The tropical zodiac uses its equinox frame.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] with the verbatim source
    /// text for an unusable `tz_str`, invalid components, gap times, range
    /// edges, zodiac misconfiguration and backend range failures.
    pub fn from_datetime<B: PositionService + ?Sized>(
        backend: &B,
        moment: VoidOfCourseLocalMoment<'_>,
        zodiac_type: ZodiacType,
        sidereal_mode: Option<SiderealMode>,
    ) -> Result<VoidOfCourseState> {
        search::from_datetime(
            &BorrowedBackend(backend),
            moment,
            zodiac_type,
            sidereal_mode,
        )
    }

    /// Every void-of-course window intersecting an ISO date(time) range (UTC).
    ///
    /// The Moon is walked sign by sign across the range; each span yields one
    /// window, from the Moon's last exact in-sign Ptolemaic aspect to its
    /// ingress into the next sign. Windows are returned **unclipped**: the
    /// first may start before `start_date` and the last may end after
    /// `end_date`. A date-only `end_date` widens through the end of that UTC
    /// day. An inverted range yields no windows.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] with the source template for
    /// invalid ISO inputs, zodiac misconfiguration and backend range
    /// failures mid-scan.
    pub fn from_iso_range<B: PositionService + ?Sized>(
        backend: &B,
        start_date: &str,
        end_date: &str,
        zodiac_type: ZodiacType,
        sidereal_mode: Option<SiderealMode>,
    ) -> Result<VoidWindows> {
        search::from_iso_range(
            &BorrowedBackend(backend),
            start_date,
            end_date,
            zodiac_type,
            sidereal_mode,
        )
    }
}

// ---------------------------------------------------------------------------
// Unit tests (pure engine + contracts on an analytic stub)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Closed-form linear ephemeris: every body drifts at a constant rate
    /// from its epoch longitude (no wrapping — the engine only consumes
    /// `difdeg2n` differences plus one sign-index read, which the test keeps
    /// in range by wrapping like a backend would).
    struct AnalyticProvider {
        epoch_jd: f64,
        longitude: HashMap<VocBody, f64>,
        rate: HashMap<VocBody, f64>,
    }

    impl AnalyticProvider {
        fn new(epoch_jd: f64, bodies: &[(VocBody, f64, f64)]) -> Self {
            let mut longitude = HashMap::new();
            let mut rate = HashMap::new();
            for (body, lon, speed) in bodies {
                longitude.insert(*body, *lon);
                rate.insert(*body, *speed);
            }
            AnalyticProvider {
                epoch_jd,
                longitude,
                rate,
            }
        }
    }

    impl LongitudeProvider for AnalyticProvider {
        fn lon_speed(&self, julian_day: f64, body: VocBody) -> Result<(f64, f64)> {
            let lon = self.longitude[&body] + self.rate[&body] * (julian_day - self.epoch_jd);
            Ok((lon.rem_euclid(360.0), self.rate[&body]))
        }
    }

    const EPOCH: f64 = 2_461_192.5;

    /// Moon 10° Aries @13°/d, designed so each sign span holds known aspects:
    /// Sun 20° (conjunction at Moon 20°), Mercury 325° (sextile at Moon 25°),
    /// Mars 230° (opposition at Moon 50°, in Taurus), Venus/Jupiter/Saturn
    /// parked at 175° (aspect longitudes 55/85/115/... — nothing below the
    /// Mars opposition at Moon 50°). Verified by enumerating all eight
    /// aspect longitudes per body against the [0, 30) and [30, 60) spans.
    fn aries_fixture() -> AnalyticProvider {
        AnalyticProvider::new(
            EPOCH,
            &[
                (VocBody::Moon, 10.0, 13.0),
                (VocBody::Sun, 20.0, 0.0),
                (VocBody::Mercury, 325.0, 0.0),
                (VocBody::Venus, 175.0, 0.0),
                (VocBody::Mars, 230.0, 0.0),
                (VocBody::Jupiter, 175.0, 0.0),
                (VocBody::Saturn, 175.0, 0.0),
            ],
        )
    }

    #[test]
    fn crossing_refines_to_closed_form() {
        let provider = aries_fixture();
        // Moon 10° → 30° at 13°/day.
        let jd = moon_crossing_jd(&provider, EPOCH, 30.0, 20.0 / 13.0).unwrap();
        assert!((jd - (EPOCH + 20.0 / 13.0)).abs() < 1e-9, "got {jd}");
    }

    #[test]
    fn perfection_matches_closed_form() {
        let provider = aries_fixture();
        // Conjunction with the fixed Sun at 20°: t = 10/13 d.
        let jd = aspect_perfection_jd(&provider, EPOCH + 1.0, VocBody::Sun, 0.0)
            .unwrap()
            .expect("conjunction converges");
        assert!((jd - (EPOCH + 10.0 / 13.0)).abs() < 1e-9, "got {jd}");
        // Sextile with Mercury at 325° lands at Moon = 25° via the +60°
        // branch (the -60° branch belongs to Moon = 265°, outside the span).
        let jd = aspect_perfection_jd(&provider, EPOCH + 1.0, VocBody::Mercury, 60.0)
            .unwrap()
            .expect("sextile converges");
        assert!((jd - (EPOCH + 15.0 / 13.0)).abs() < 1e-9, "got {jd}");
    }

    #[test]
    fn degenerate_relative_speed_yields_none() {
        // Moon and Sun share the rate: the separation never changes.
        let provider = AnalyticProvider::new(
            EPOCH,
            &[
                (VocBody::Moon, 10.0, 1.0),
                (VocBody::Sun, 100.0, 1.0),
                (VocBody::Mercury, 0.0, 0.0),
                (VocBody::Venus, 0.0, 0.0),
                (VocBody::Mars, 0.0, 0.0),
                (VocBody::Jupiter, 0.0, 0.0),
                (VocBody::Saturn, 0.0, 0.0),
            ],
        );
        assert_eq!(
            aspect_perfection_jd(&provider, EPOCH, VocBody::Sun, 0.0).unwrap(),
            None
        );
    }

    #[test]
    fn in_sign_scan_finds_framing_aspects_in_order() {
        let provider = aries_fixture();
        // Conjunction (Sun, Moon 20°) perfects before the sextile
        // (Mercury, Moon 25°); every other aspect longitude falls outside
        // the Aries span by construction of the fixture.
        let entry = EPOCH - 10.0 / 13.0;
        let ingress = EPOCH + 20.0 / 13.0;
        let events = aspects_in_window(&provider, EPOCH, entry, ingress, 1e-3, 1e-6).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].planet, VocPlanet::Sun);
        assert_eq!(events[0].aspect, VocAspect::Conjunction);
        assert_eq!(events[1].planet, VocPlanet::Mercury);
        assert_eq!(events[1].aspect, VocAspect::Sextile);
        assert!(
            (events[0].exact_time.to_utc().unwrap()
                - julian_day_to_utc(EPOCH + 10.0 / 13.0).unwrap())
            .num_microseconds()
            .unwrap()
            .abs()
                <= 1
        );
        // One event per (planet, aspect): the three seeds (wraps -1/0/+1)
        // collapse onto a single instant.
        let mut keys: Vec<(VocPlanet, VocAspect)> =
            events.iter().map(|e| (e.planet, e.aspect)).collect();
        keys.sort_by_key(|k| (k.0 as u8, k.1 as u8));
        keys.dedup();
        assert_eq!(keys.len(), 2);
    }

    #[test]
    fn whole_sign_void_has_no_last_aspect() {
        // Every target parked at 175° (aspect longitudes 55/85/115/...):
        // nothing perfects while the Moon crosses Aries.
        let provider = AnalyticProvider::new(
            EPOCH,
            &[
                (VocBody::Moon, 10.0, 13.0),
                (VocBody::Sun, 175.0, 0.0),
                (VocBody::Mercury, 175.0, 0.0),
                (VocBody::Venus, 175.0, 0.0),
                (VocBody::Mars, 175.0, 0.0),
                (VocBody::Jupiter, 175.0, 0.0),
                (VocBody::Saturn, 175.0, 0.0),
            ],
        );
        let entry = EPOCH - 10.0 / 13.0;
        let ingress = EPOCH + 20.0 / 13.0;
        let events = aspects_in_window(&provider, EPOCH, entry, ingress, 1e-3, 1e-6).unwrap();
        assert!(events.is_empty());

        // The void already runs at the query moment (entry precedes it).
        let moment = julian_day_to_utc(EPOCH).unwrap();
        let outcome = compute_moment(&provider, moment, EPOCH).unwrap();
        assert_eq!(outcome.sign_index, 0);
        assert!(outcome.is_void);
        assert!(outcome.last_aspect.is_none());
        assert_eq!(outcome.void_start, julian_day_to_utc(entry).unwrap());
    }

    #[test]
    fn moment_state_tracks_void_boundaries() {
        let provider = aries_fixture();
        // Before the sextile (t = 15/13 d): not void; after it: void.
        // Ingress at t = 20/13 d; next sign Taurus; next aspect is the Mars
        // opposition at Moon = 50°.
        let early = compute_moment(&provider, julian_day_to_utc(EPOCH).unwrap(), EPOCH).unwrap();
        assert_eq!(early.sign_index, 0);
        assert!(!early.is_void);
        assert_eq!(
            early.last_aspect.as_ref().unwrap().planet,
            VocPlanet::Mercury
        );
        assert!(early.void_start > julian_day_to_utc(EPOCH).unwrap());
        assert_eq!(
            early.ingress,
            julian_day_to_utc(EPOCH + 20.0 / 13.0).unwrap()
        );
        let next = early.next_aspect.as_ref().unwrap();
        assert_eq!(next.planet, VocPlanet::Mars);
        assert_eq!(next.aspect, VocAspect::Opposition);
        assert_eq!(
            next.exact_time.to_utc().unwrap(),
            julian_day_to_utc(EPOCH + 40.0 / 13.0).unwrap()
        );

        let late_moment = julian_day_to_utc(EPOCH + 1.4).unwrap();
        let late = compute_moment(&provider, late_moment, EPOCH + 1.4).unwrap();
        assert!(late.is_void);
        assert_eq!(late.last_aspect, early.last_aspect);
        assert_eq!(late.ingress, early.ingress);
    }

    #[test]
    fn windows_walk_signs_in_order() {
        let provider = aries_fixture();
        let entry = EPOCH - 10.0 / 13.0;
        let windows = compute_windows(&provider, EPOCH, EPOCH + 6.0).unwrap();
        assert!(windows.len() >= 2);
        assert_eq!(windows[0].sign_index, 0);
        assert_eq!(windows[1].sign_index, 1);
        // Chronological and ingress-chained: each window ends at its
        // ingress, which is also the next window's sign entry, so the next
        // window cannot start before the previous one ends.
        assert_eq!(
            windows[0].void_end,
            julian_day_to_utc(entry + 30.0 / 13.0).unwrap()
        );
        for pair in windows.windows(2) {
            assert!(pair[0].void_start <= pair[0].void_end);
            assert!(pair[0].void_end <= pair[1].void_start);
            assert!(pair[0].void_end <= pair[1].void_end);
        }
        // First window opens at the Mercury sextile (Moon 25°).
        assert_eq!(
            windows[0].void_start,
            julian_day_to_utc(EPOCH + 15.0 / 13.0).unwrap()
        );
        assert_eq!(
            windows[0].last_aspect.as_ref().unwrap().planet,
            VocPlanet::Mercury
        );
    }

    #[test]
    fn inverted_range_scans_nothing() {
        let provider = aries_fixture();
        assert!(
            compute_windows(&provider, EPOCH + 1.0, EPOCH)
                .unwrap()
                .is_empty()
        );
        assert!(compute_windows(&provider, EPOCH, EPOCH).unwrap().is_empty());
    }

    #[test]
    fn retrograde_seed_guard_still_converges() {
        // Negative Moon speed: the guarded seeds (13.176°/d) still land the
        // Newton loop on the closed-form crossing.
        let provider = AnalyticProvider::new(
            EPOCH,
            &[
                (VocBody::Moon, 10.0, -5.0),
                (VocBody::Sun, 0.0, 0.0),
                (VocBody::Mercury, 0.0, 0.0),
                (VocBody::Venus, 0.0, 0.0),
                (VocBody::Mars, 0.0, 0.0),
                (VocBody::Jupiter, 0.0, 0.0),
                (VocBody::Saturn, 0.0, 0.0),
            ],
        );
        let jd =
            moon_crossing_jd(&provider, EPOCH, 30.0, (30.0 - 10.0) / MEAN_LUNAR_SPEED).unwrap();
        assert!((jd - (EPOCH - 4.0)).abs() < 1e-9, "got {jd}");
    }

    #[test]
    fn julian_day_to_utc_matches_reference_vectors() {
        // Vectors verified against the pinned `julian_to_datetime`.
        let cases = [
            (2_451_545.0, "2000-01-01T12:00:00+00:00"),
            (2_460_000.5, "2023-02-25T00:00:00+00:00"),
            (2_460_831.052_960_101_5, "2025-06-04T13:16:15.752771+00:00"),
            (2_461_193.555_045_913_4, "2026-06-02T01:19:15.966921+00:00"),
        ];
        for (jd, want) in cases {
            let got = format_utc_iso(&julian_day_to_utc(jd).unwrap());
            assert_eq!(got, want, "JD {jd}");
        }
    }

    #[test]
    fn julian_day_to_utc_refuses_bce() {
        let err = julian_day_to_utc(1_721_425.4).unwrap_err().to_string();
        assert!(
            err.contains("lies outside the civil range"),
            "unexpected: {err}"
        );
    }

    #[test]
    fn zodiac_validation_messages_match_source() {
        assert_eq!(
            crate::foundation::systems::parse_search_zodiac("Foo", None)
                .unwrap_err()
                .to_string(),
            "Unknown zodiac_type: 'Foo' (expected 'Tropical' or 'Sidereal')."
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
            "sidereal_mode='USER' requires custom ayanamsha parameters, which VoidOfCourseMoonFactory does not accept."
        );
        assert_eq!(
            crate::foundation::systems::parse_search_zodiac("Sidereal", Some("BOGUS"))
                .unwrap_err()
                .to_string(),
            "Unknown sidereal_mode: 'BOGUS'."
        );
        let config = validate_zodiac(ZodiacType::Tropical, Some(SiderealMode::Lahiri)).unwrap();
        assert_eq!(config.zodiac, ZodiacType::Tropical);
        assert_eq!(config.sidereal, None);
        let config = validate_zodiac(ZodiacType::Sidereal, Some(SiderealMode::Lahiri)).unwrap();
        assert_eq!(config.sidereal, Some(SiderealMode::Lahiri));
    }

    #[test]
    fn civil_component_messages_match_interpreter() {
        // Tails reproduce the CPython `datetime(...)` texts.
        let message = |y, mo, d, h, mi| {
            resolve_factory_moment(y, mo, d, h, mi, "Europe/Rome")
                .unwrap_err()
                .to_string()
        };
        assert_eq!(
            message(2026, 13, 1, 10, 0),
            "Invalid or unsupported date/time (2026-13-01 10:00): month must be in 1..12, not 13. Supported civil years are 1-9999 CE."
        );
        assert_eq!(
            message(2026, 2, 30, 10, 0),
            "Invalid or unsupported date/time (2026-02-30 10:00): day 30 must be in range 1..28 for month 2 in year 2026. Supported civil years are 1-9999 CE."
        );
        assert_eq!(
            message(2026, 1, 1, 25, 0),
            "Invalid or unsupported date/time (2026-01-01 25:00): hour must be in 0..23, not 25. Supported civil years are 1-9999 CE."
        );
        assert_eq!(
            message(0, 1, 1, 0, 0),
            "Invalid or unsupported date/time (0000-01-01 00:00): year must be in 1..9999, not 0. Supported civil years are 1-9999 CE."
        );
    }

    #[test]
    fn gap_time_message_matches_source() {
        let err = resolve_factory_moment(2026, 3, 29, 2, 30, "Europe/Rome")
            .unwrap_err()
            .to_string();
        assert_eq!(
            err,
            "Non-existent local time 2026-03-29 02:30:00 in timezone 'Europe/Rome': it falls inside a DST spring-forward gap, so that wall-clock reading never occurs."
        );
    }

    #[test]
    fn fold_resolves_to_smaller_offset() {
        // 2026-10-25 02:30 Europe/Rome is ambiguous; the source takes the
        // standard-time (smaller, +01:00) reading → 01:30 UTC.
        let utc = resolve_factory_moment(2026, 10, 25, 2, 30, "Europe/Rome").unwrap();
        assert_eq!(format_utc_iso(&utc), "2026-10-25T01:30:00+00:00");
    }

    #[test]
    fn unknown_timezone_message_matches_source() {
        let err = resolve_factory_moment(2026, 6, 1, 9, 0, "Mars/Olympus")
            .unwrap_err()
            .to_string();
        assert_eq!(
            err,
            "Unknown timezone: 'Mars/Olympus'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York')."
        );
    }

    #[test]
    fn iso_parser_reuses_current_shared_owner() {
        use crate::foundation::time::{IsoDisplayProfile, parse_iso_display_moment};
        for valid in [
            "2026-01-31",
            "2026-01-31T10:20:30.5",
            "2026-01-31T10:20:30Z",
            "2026-01-31 10:20:30+02:00",
            "2026-W05-3",
            "20260101T102030",
            "2024-02-29",
        ] {
            assert!(
                parse_iso_display_moment(valid, IsoDisplayProfile::Python312).is_ok(),
                "{valid}"
            );
        }
        for bad in [
            "not-a-date",
            "2026-13-01",
            "2026-02-30",
            "2026-01-01T25:00",
            "2025-02-29",
        ] {
            assert!(
                parse_iso_display_moment(bad, IsoDisplayProfile::Python312).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn signed_duration_formatting() {
        assert_eq!(
            crate::foundation::utilities::format_clock_duration(3_600),
            "1:00:00"
        );
        assert_eq!(
            crate::foundation::utilities::format_clock_duration(2_996),
            "0:49:56"
        );
        assert_eq!(
            crate::foundation::utilities::format_clock_duration(0),
            "0:00:00"
        );
        assert_eq!(
            crate::foundation::utilities::format_clock_duration(-18_000),
            "-1 day, 19:00:00"
        );
    }

    #[test]
    fn backend_range_failures_normalize_to_factory_messages() {
        use crate::backend::EngineId;

        struct NoCoverage;
        impl PositionService for NoCoverage {
            fn engine(&self) -> EngineId {
                EngineId::Swiss
            }
            fn position(
                &self,
                _request: &PositionRequest,
            ) -> Result<crate::backend::EclipticPosition> {
                Err(KerykeionError::BackendFailure("no coverage".to_owned()))
            }
        }

        let backend = NoCoverage;
        let err = VoidOfCourseMoonFactory::from_datetime(
            &backend,
            VoidOfCourseLocalMoment {
                year: 2026,
                month: 6,
                day: 1,
                hour: 9,
                minute: 0,
                zone: "Europe/Rome",
            },
            ZodiacType::Tropical,
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.starts_with("Void-of-course computation failed at 2026-06-01T07:00:00+00:00: "),
            "unexpected: {err}"
        );
        assert!(err.ends_with("narrow the date range."), "unexpected: {err}");

        let err = VoidOfCourseMoonFactory::from_iso_range(
            &backend,
            "2026-01-01",
            "2026-02-01",
            ZodiacType::Tropical,
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.starts_with("Void-of-course window scan failed for ['2026-01-01', '2026-02-01']: "),
            "unexpected: {err}"
        );
        assert!(err.ends_with("narrow the date range."), "unexpected: {err}");
    }

    #[test]
    fn factory_end_to_end_over_stub_backend() {
        use crate::backend::{EngineId, EphemerisSource, PrecisionClass};

        /// Minimal [`PositionService`] over the closed-form stub: exercises
        /// [`BackendLongitudes`] and both factory entry points without a
        /// real ephemeris.
        struct AnalyticBackend(AnalyticProvider);
        impl PositionService for AnalyticBackend {
            fn engine(&self) -> EngineId {
                EngineId::Swiss
            }
            fn position(
                &self,
                request: &PositionRequest,
            ) -> Result<crate::backend::EclipticPosition> {
                let body = match request.body.raw() {
                    0 => VocBody::Sun,
                    1 => VocBody::Moon,
                    2 => VocBody::Mercury,
                    3 => VocBody::Venus,
                    4 => VocBody::Mars,
                    5 => VocBody::Jupiter,
                    6 => VocBody::Saturn,
                    id => {
                        return Err(KerykeionError::UnsupportedCapability {
                            operation: "void-of-course stub lookup".to_owned(),
                            reason: format!("body id {id}"),
                        });
                    }
                };
                let (longitude, longitude_speed) = self.0.lon_speed(request.julian_day, body)?;
                Ok(crate::backend::EclipticPosition {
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

        // EPOCH (2461192.5) is 2026-06-01T00:00Z, i.e. 02:00 in Rome (+02:00).
        let backend = AnalyticBackend(aries_fixture());
        let state = VoidOfCourseMoonFactory::from_datetime(
            &backend,
            VoidOfCourseLocalMoment {
                year: 2026,
                month: 6,
                day: 1,
                hour: 2,
                minute: 0,
                zone: "Europe/Rome",
            },
            ZodiacType::Tropical,
            None,
        )
        .unwrap();
        assert!(!state.is_void_of_course);
        assert_eq!((state.moon_sign, state.next_sign), (Sign::Ari, Sign::Tau));
        assert_eq!(state.void_end, state.ingress);
        assert_eq!(
            state.last_aspect.as_ref().unwrap().planet,
            VocPlanet::Mercury
        );
        let next = state.next_aspect.as_ref().unwrap();
        assert_eq!(
            (next.planet, next.aspect),
            (VocPlanet::Mars, VocAspect::Opposition)
        );

        // Inverted ranges scan nothing without touching the backend.
        let empty = VoidOfCourseMoonFactory::from_iso_range(
            &backend,
            "2026-02-01",
            "2026-01-01",
            ZodiacType::Tropical,
            None,
        )
        .unwrap();
        assert!(empty.windows.is_empty());
        assert!(empty.start_jd > empty.end_jd);

        // A BCE-crossing entry passes the Julian-Day guard through unwrapped
        // (contract error), never wrapped in the scan template. The Moon at
        // 10° Aries puts the sign entry ~0.77 d before the range start
        // (BCE), and the 175° parking leaves the Aries span aspect-free so
        // the entry instant itself is converted.
        let bce_moon = AnalyticProvider::new(
            1_721_425.6,
            &[
                (VocBody::Moon, 10.0, 13.0),
                (VocBody::Sun, 175.0, 0.0),
                (VocBody::Mercury, 175.0, 0.0),
                (VocBody::Venus, 175.0, 0.0),
                (VocBody::Mars, 175.0, 0.0),
                (VocBody::Jupiter, 175.0, 0.0),
                (VocBody::Saturn, 175.0, 0.0),
            ],
        );
        let bce_backend = AnalyticBackend(bce_moon);
        let err = VoidOfCourseMoonFactory::from_iso_range(
            &bce_backend,
            "0001-01-01",
            "0001-02-01",
            ZodiacType::Tropical,
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.contains("lies outside the civil range"),
            "unexpected: {err}"
        );
        assert!(
            !err.contains("window scan failed"),
            "must pass through unwrapped: {err}"
        );
    }

    #[test]
    fn public_factories_forward_projected_positions_through_unsized_backends() {
        use std::cell::RefCell;

        struct ProjectedBackend {
            provider: AnalyticProvider,
            zodiac: ZodiacType,
            sidereal: Option<SiderealMode>,
            fail: bool,
            calls: RefCell<Vec<(u64, i32)>>,
        }
        impl PositionService for ProjectedBackend {
            fn engine(&self) -> crate::backend::EngineId {
                crate::backend::EngineId::Swiss
            }
            fn position(&self, _: &PositionRequest) -> Result<crate::backend::EclipticPosition> {
                panic!("VOC factories must preserve the backend's projected operation")
            }
            fn ecliptic_longitude_speed(&self, request: &PositionRequest) -> Result<(f64, f64)> {
                assert_eq!(request.zodiac, self.zodiac);
                assert_eq!(request.sidereal, self.sidereal);
                assert_eq!(request.perspective, Perspective::ApparentGeocentric);
                assert!(request.observer.is_none() && request.planetocentric_center.is_none());
                assert!(request.custom_ayanamsa_t0.is_none());
                assert!(request.custom_ayanamsa_ayan_t0.is_none());
                self.calls
                    .borrow_mut()
                    .push((request.julian_day.to_bits(), request.body.raw()));
                if self.fail {
                    return Err(KerykeionError::InvalidConfiguration(
                        "projected backend failure".to_owned(),
                    ));
                }
                let body = match request.body.raw() {
                    0 => VocBody::Sun,
                    1 => VocBody::Moon,
                    2 => VocBody::Mercury,
                    3 => VocBody::Venus,
                    4 => VocBody::Mars,
                    5 => VocBody::Jupiter,
                    6 => VocBody::Saturn,
                    _ => panic!("unexpected VOC body"),
                };
                self.provider.lon_speed(request.julian_day, body)
            }
        }

        for (zodiac, sidereal) in [
            (ZodiacType::Tropical, None),
            (ZodiacType::Sidereal, Some(SiderealMode::Lahiri)),
        ] {
            let mut backend = ProjectedBackend {
                provider: aries_fixture(),
                zodiac,
                sidereal,
                fail: false,
                calls: RefCell::new(Vec::new()),
            };
            let expected = search::from_datetime(
                &backend,
                VoidOfCourseLocalMoment {
                    year: 2026,
                    month: 6,
                    day: 1,
                    hour: 2,
                    minute: 0,
                    zone: "Europe/Rome",
                },
                zodiac,
                sidereal,
            )
            .unwrap();
            let expected_calls = backend.calls.take();
            assert!(!expected_calls.is_empty());
            let actual = VoidOfCourseMoonFactory::from_datetime(
                &backend as &dyn PositionService,
                VoidOfCourseLocalMoment {
                    year: 2026,
                    month: 6,
                    day: 1,
                    hour: 2,
                    minute: 0,
                    zone: "Europe/Rome",
                },
                zodiac,
                sidereal,
            )
            .unwrap();
            assert_eq!(actual, expected);
            assert_eq!(backend.calls.take(), expected_calls);

            let expected =
                search::from_iso_range(&backend, "2026-06-01", "2026-06-02", zodiac, sidereal)
                    .unwrap();
            let expected_calls = backend.calls.take();
            assert!(!expected.windows.is_empty());
            assert!(!expected_calls.is_empty());
            let actual = VoidOfCourseMoonFactory::from_iso_range(
                &backend as &dyn PositionService,
                "2026-06-01",
                "2026-06-02",
                zodiac,
                sidereal,
            )
            .unwrap();
            assert_eq!(actual, expected);
            assert_eq!(backend.calls.take(), expected_calls);

            backend.fail = true;
            let expected =
                search::from_iso_range(&backend, "2026-06-01", "2026-06-02", zodiac, sidereal)
                    .unwrap_err();
            let expected_calls = backend.calls.take();
            let actual = VoidOfCourseMoonFactory::from_iso_range(
                &backend as &dyn PositionService,
                "2026-06-01",
                "2026-06-02",
                zodiac,
                sidereal,
            )
            .unwrap_err();
            assert!(matches!(
                actual,
                KerykeionError::InvalidConfiguration(ref message)
                    if message == "projected backend failure"
            ));
            assert_eq!(actual.to_string(), expected.to_string());
            assert_eq!(backend.calls.take(), expected_calls);
        }
    }

    #[test]
    fn aspect_event_validates_degrees() {
        let when = julian_day_to_utc(EPOCH).unwrap();
        assert!(VocAspectEvent::new(VocPlanet::Sun, VocAspect::Trine, 120.0, when).is_ok());
        let err = VocAspectEvent::new(VocPlanet::Sun, VocAspect::Trine, 119.0, when)
            .unwrap_err()
            .to_string();
        assert!(err.contains("120"), "unexpected: {err}");
    }
}

/// Owned stored metadata exercises schema admission without a search or backend.
#[cfg(test)]
mod stored_result_admission {
    use super::{VocAspect, VocAspectEvent, VocPlanet, VoidOfCourseState, VoidWindow, VoidWindows};
    use serde_json::{Value, json};

    fn aspect() -> Value {
        json!({"planet":"Sun","aspect":"sextile","aspect_degrees":60.0,
               "exact_time":"2000-01-01T01:00:00Z"})
    }

    fn state() -> Value {
        json!({"is_void_of_course":true,"moon_sign":"Ari","next_sign":"Tau",
               "ingress":"2000-01-01T03:00:00Z","void_start":"2000-01-01T01:00:00Z",
               "void_end":"2000-01-01T03:00:00Z"})
    }

    fn window() -> Value {
        json!({"moon_sign":"Ari","next_sign":"Tau","void_start":"2000-01-01T01:00:00Z",
               "void_end":"2000-01-01T03:00:00Z","duration_minutes":10.5})
    }

    fn collection(leaf: Value) -> Value {
        json!({"start_jd":0.5,"end_jd":2.5,"windows":[leaf]})
    }

    #[test]
    fn stored_voc_scalar_fields_share_admission_at_leaf_and_nested_paths() {
        let expected: VocAspectEvent = serde_json::from_value(aspect()).unwrap();
        for raw in [json!(" 6_0.0 "), json!("6e1"), json!(60)] {
            let mut supplied = aspect();
            supplied["aspect_degrees"] = raw;
            let direct: VocAspectEvent = serde_json::from_value(supplied.clone()).unwrap();
            assert_eq!(direct, expected);
            let mut raw_state = state();
            raw_state["last_aspect"] = supplied.clone();
            raw_state["next_aspect"] = supplied.clone();
            let nested: VoidOfCourseState = serde_json::from_value(raw_state).unwrap();
            assert_eq!(nested.last_aspect, Some(expected.clone()));
            assert_eq!(nested.next_aspect, Some(expected.clone()));
            let mut raw_window = window();
            raw_window["last_aspect"] = supplied;
            let nested: VoidWindows = serde_json::from_value(collection(raw_window)).unwrap();
            assert_eq!(nested.windows[0].last_aspect, Some(expected.clone()));
        }
        let mut conjunction = aspect();
        conjunction["aspect"] = json!("conjunction");
        conjunction["aspect_degrees"] = json!(false);
        assert_eq!(
            serde_json::from_value::<VocAspectEvent>(conjunction)
                .unwrap()
                .aspect_degrees,
            0.0
        );
        for (raw, expected) in [
            (json!("TrUe"), true),
            (json!(1), true),
            (json!("off"), false),
            (json!(0), false),
        ] {
            let mut supplied = state();
            supplied["is_void_of_course"] = raw;
            assert_eq!(
                serde_json::from_value::<VoidOfCourseState>(supplied)
                    .unwrap()
                    .is_void_of_course,
                expected
            );
        }
        for (raw, expected) in [
            (json!("1_0.5"), 10.5),
            (json!(true), 1.0),
            (json!(false), 0.0),
        ] {
            let mut supplied = window();
            supplied["duration_minutes"] = raw;
            let direct: VoidWindow = serde_json::from_value(supplied.clone()).unwrap();
            assert_eq!(direct.duration_minutes, expected);
            let nested: VoidWindows = serde_json::from_value(collection(supplied)).unwrap();
            assert_eq!(nested.windows, vec![direct]);
        }
        for (field, raw, expected) in [
            ("start_jd", json!("0.5"), 0.5),
            ("end_jd", json!("2.5e0"), 2.5),
            ("start_jd", json!(true), 1.0),
            ("end_jd", json!(false), 0.0),
        ] {
            let mut supplied = collection(window());
            supplied[field] = raw;
            let direct: VoidWindows = serde_json::from_value(supplied).unwrap();
            assert_eq!(
                serde_json::to_value(direct).unwrap()[field],
                json!(expected)
            );
        }
    }

    #[test]
    fn stored_voc_aspect_literal_catalog_and_degree_validator_share_the_constructor() {
        for planet in VocPlanet::ORDERED {
            for angle in VocAspect::ORDERED {
                let mut supplied = aspect();
                supplied["planet"] = json!(planet.name());
                supplied["aspect"] = json!(angle.name());
                supplied["aspect_degrees"] = json!(angle.degrees());
                let direct: VocAspectEvent = serde_json::from_value(supplied).unwrap();
                assert_eq!(
                    direct,
                    VocAspectEvent::new(
                        planet,
                        angle,
                        angle.degrees(),
                        direct.exact_time.to_utc().unwrap()
                    )
                    .unwrap()
                );
            }
        }
        for raw in [json!(59.0), json!("59"), json!(true)] {
            let mut supplied = aspect();
            supplied["aspect_degrees"] = raw;
            let error = serde_json::from_value::<VocAspectEvent>(supplied.clone()).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("aspect_degrees must be 60 for 'sextile'."),
                "{error}"
            );
            let mut raw_state = state();
            raw_state["next_aspect"] = supplied.clone();
            assert!(serde_json::from_value::<VoidOfCourseState>(raw_state).is_err());
            let mut raw_window = window();
            raw_window["last_aspect"] = supplied;
            assert!(serde_json::from_value::<VoidWindows>(collection(raw_window)).is_err());
        }
        let mut invalid_later_field = aspect();
        invalid_later_field["aspect_degrees"] = json!(59.0);
        invalid_later_field["exact_time"] = json!("not a datetime");
        let error = serde_json::from_value::<VocAspectEvent>(invalid_later_field).unwrap_err();
        assert!(
            !error.to_string().contains("aspect_degrees must"),
            "{error}"
        );
    }

    #[test]
    fn stored_voc_models_keep_required_null_and_existing_literal_boundaries() {
        let original = aspect();
        for field in ["planet", "aspect", "aspect_degrees", "exact_time"] {
            let mut missing = original.clone();
            missing.as_object_mut().unwrap().remove(field);
            let mut null = original.clone();
            null[field] = Value::Null;
            for supplied in [missing, null] {
                assert!(
                    serde_json::from_value::<VocAspectEvent>(supplied.clone()).is_err(),
                    "{field}"
                );
                let mut raw_window = window();
                raw_window["last_aspect"] = supplied;
                assert!(
                    serde_json::from_value::<VoidWindows>(collection(raw_window)).is_err(),
                    "nested {field}"
                );
            }
        }
        for (field, raw) in [
            ("planet", json!("Moon")),
            ("planet", json!("sun")),
            ("planet", json!(31)),
            ("aspect", json!("parallel")),
            ("aspect", json!("Sextile")),
            ("aspect", json!(31)),
            ("aspect_degrees", json!("bad")),
            ("aspect_degrees", json!("NaN")),
            ("exact_time", json!("bad")),
        ] {
            let mut supplied = aspect();
            supplied[field] = raw;
            assert!(
                serde_json::from_value::<VocAspectEvent>(supplied).is_err(),
                "{field}"
            );
        }
        let original = state();
        for field in [
            "is_void_of_course",
            "moon_sign",
            "next_sign",
            "ingress",
            "void_start",
            "void_end",
        ] {
            let mut missing = original.clone();
            missing.as_object_mut().unwrap().remove(field);
            let mut null = original.clone();
            null[field] = Value::Null;
            for supplied in [missing, null] {
                assert!(
                    serde_json::from_value::<VoidOfCourseState>(supplied).is_err(),
                    "{field}"
                );
            }
        }
        for (field, raw) in [
            ("is_void_of_course", json!("maybe")),
            ("is_void_of_course", json!(2)),
            ("moon_sign", json!("ARI")),
            ("next_sign", json!("owned")),
        ] {
            let mut supplied = state();
            supplied[field] = raw;
            assert!(
                serde_json::from_value::<VoidOfCourseState>(supplied).is_err(),
                "{field}"
            );
        }
        let original = window();
        for field in [
            "moon_sign",
            "next_sign",
            "void_start",
            "void_end",
            "duration_minutes",
        ] {
            let mut missing = original.clone();
            missing.as_object_mut().unwrap().remove(field);
            let mut null = original.clone();
            null[field] = Value::Null;
            for supplied in [missing, null] {
                assert!(
                    serde_json::from_value::<VoidWindow>(supplied.clone()).is_err(),
                    "{field}"
                );
                assert!(
                    serde_json::from_value::<VoidWindows>(collection(supplied)).is_err(),
                    "nested {field}"
                );
            }
        }
        for (field, raw) in [
            ("moon_sign", json!("ARI")),
            ("next_sign", json!("owned")),
            ("duration_minutes", json!("bad")),
        ] {
            let mut supplied = window();
            supplied[field] = raw;
            assert!(
                serde_json::from_value::<VoidWindow>(supplied).is_err(),
                "{field}"
            );
        }
        let original = collection(window());
        for field in ["start_jd", "end_jd", "windows"] {
            let mut missing = original.clone();
            missing.as_object_mut().unwrap().remove(field);
            let mut null = original.clone();
            null[field] = Value::Null;
            for supplied in [missing, null] {
                assert!(
                    serde_json::from_value::<VoidWindows>(supplied).is_err(),
                    "{field}"
                );
            }
        }
        for (field, raw) in [
            ("start_jd", json!("bad")),
            ("end_jd", json!("NaN")),
            ("windows", json!([null])),
        ] {
            let mut supplied = original.clone();
            supplied[field] = raw;
            assert!(
                serde_json::from_value::<VoidWindows>(supplied).is_err(),
                "{field}"
            );
        }
    }

    #[test]
    fn stored_voc_optional_aspects_keep_omitted_and_explicit_null_defaults() {
        let expected: VoidOfCourseState = serde_json::from_value(state()).unwrap();
        assert_eq!(expected.last_aspect, None);
        assert_eq!(expected.next_aspect, None);
        for field in ["last_aspect", "next_aspect"] {
            let mut supplied = state();
            supplied[field] = Value::Null;
            assert_eq!(
                serde_json::from_value::<VoidOfCourseState>(supplied).unwrap(),
                expected
            );
        }
        let expected: VoidWindow = serde_json::from_value(window()).unwrap();
        assert_eq!(expected.last_aspect, None);
        let mut supplied = window();
        supplied["last_aspect"] = Value::Null;
        assert_eq!(
            serde_json::from_value::<VoidWindow>(supplied).unwrap(),
            expected
        );
        let empty: VoidWindows =
            serde_json::from_value(json!({"start_jd":0,"end_jd":1,"windows":[]})).unwrap();
        assert!(empty.windows.is_empty());
    }

    #[test]
    fn stored_voc_collection_retains_supplied_duration_bounds_and_window_order() {
        let mut first = window();
        first["duration_minutes"] = json!(-99.0);
        first["moon_sign"] = json!("Pis");
        first["next_sign"] = json!("Pis");
        let mut second = window();
        second["duration_minutes"] = json!(60.0);
        second["last_aspect"] = aspect();
        let supplied =
            json!({"start_jd":20.5,"end_jd":-1.25,"windows":[first.clone(),second,first]});
        let stored: VoidWindows = serde_json::from_value(supplied).unwrap();
        assert_eq!((stored.start_jd, stored.end_jd), (20.5, -1.25));
        assert_eq!(
            stored
                .windows
                .iter()
                .map(|w| w.duration_minutes)
                .collect::<Vec<_>>(),
            [-99.0, 60.0, -99.0]
        );
        assert_eq!(stored.windows[0].moon_sign.code(), "Pis");
        assert_eq!(stored.windows[0].next_sign.code(), "Pis");
        assert!(stored.windows[1].last_aspect.is_some());
        let encoded = serde_json::to_value(&stored).unwrap();
        assert_eq!(
            serde_json::from_value::<VoidWindows>(encoded).unwrap(),
            stored
        );
    }
}

/// Plain stored datetimes retain timezone presence and offset. These input
/// declarations never calculate a UTC event or consult a provider/timezone DB.
#[cfg(test)]
mod stored_datetime_admission {
    use super::{VocAspectEvent, VoidOfCourseState, VoidWindow, VoidWindows};
    use serde_json::{Value, json};

    fn aspect(raw: Value) -> Value {
        json!({"planet":"Sun","aspect":"sextile","aspect_degrees":60.0,"exact_time":raw})
    }

    fn state(raw: Value) -> Value {
        json!({"is_void_of_course":true,"moon_sign":"Ari","next_sign":"Tau",
               "ingress":raw.clone(),"void_start":raw.clone(),"void_end":raw})
    }

    fn window(raw: Value) -> Value {
        json!({"moon_sign":"Ari","next_sign":"Tau","void_start":raw.clone(),
               "void_end":raw,"duration_minutes":10.5})
    }

    /// Exercise all six actual public fields, including their real nesting.
    fn assert_fields(raw: Value, expected: &str) {
        let event: VocAspectEvent = serde_json::from_value(aspect(raw.clone())).unwrap();
        assert_eq!(
            serde_json::to_value(&event).unwrap()["exact_time"],
            json!(expected)
        );
        let mut supplied = state(raw.clone());
        supplied["last_aspect"] = aspect(raw.clone());
        let model: VoidOfCourseState = serde_json::from_value(supplied).unwrap();
        let encoded = serde_json::to_value(&model).unwrap();
        for field in ["ingress", "void_start", "void_end"] {
            assert_eq!(encoded[field], json!(expected), "{field}");
        }
        assert_eq!(encoded["last_aspect"]["exact_time"], json!(expected));
        assert_eq!(
            serde_json::from_value::<VoidOfCourseState>(encoded).unwrap(),
            model
        );
        let mut supplied = window(raw.clone());
        supplied["last_aspect"] = aspect(raw);
        let model: VoidWindows =
            serde_json::from_value(json!({"start_jd":0,"end_jd":1,"windows":[supplied]})).unwrap();
        let encoded = serde_json::to_value(&model).unwrap();
        for field in ["void_start", "void_end"] {
            assert_eq!(
                encoded["windows"][0][field],
                json!(expected),
                "window {field}"
            );
        }
        assert_eq!(
            encoded["windows"][0]["last_aspect"]["exact_time"],
            json!(expected)
        );
        assert_eq!(
            serde_json::from_value::<VoidWindows>(encoded).unwrap(),
            model
        );
    }

    #[test]
    fn stored_voc_plain_datetimes_keep_naive_identity_and_aware_offsets() {
        for (raw, expected) in [
            ("2000-01-02T03:04:05+05:30", "2000-01-02T03:04:05+05:30"),
            ("2000-01-02T03:04:05-08:30", "2000-01-02T03:04:05-08:30"),
            ("2000-01-02T03:04:05", "2000-01-02T03:04:05"),
            ("2000-01-02", "2000-01-02T00:00:00"),
            ("0001-01-01T00:00:00+23:59", "0001-01-01T00:00:00+23:59"),
        ] {
            assert_fields(json!(raw), expected);
        }
    }

    #[test]
    fn stored_voc_datetime_epochs_and_fractions_use_the_existing_parser_writer() {
        for (raw, expected) in [
            (json!(0), "1970-01-01T00:00:00Z"),
            (json!(0.25), "1970-01-01T00:00:00.250000Z"),
            (json!(946684800000_i64), "2000-01-01T00:00:00Z"),
            (json!("946684800000"), "2000-01-01T00:00:00Z"),
            (
                json!("2000-01-02T03:04:05.1234567+05:30"),
                "2000-01-02T03:04:05.123456+05:30",
            ),
            (
                json!("2000-01-02T03:04:05.004"),
                "2000-01-02T03:04:05.004000",
            ),
        ] {
            assert_fields(raw, expected);
        }
    }

    #[test]
    fn stored_voc_datetime_errors_precede_the_existing_after_validator() {
        for raw in [
            Value::Null,
            json!(true),
            json!([]),
            json!({}),
            json!("bad"),
            json!("0000-01-01T00:00:00Z"),
            json!("2000-02-30T00:00:00Z"),
            json!("2000-01-01T00:00:60Z"),
            json!("2000-01-01T00:00:00+24:00"),
        ] {
            assert!(serde_json::from_value::<VocAspectEvent>(aspect(raw.clone())).is_err());
            assert!(serde_json::from_value::<VoidOfCourseState>(state(raw.clone())).is_err());
            assert!(serde_json::from_value::<VoidWindow>(window(raw.clone())).is_err());
            assert!(
                serde_json::from_value::<VoidWindows>(
                    json!({"start_jd":0,"end_jd":1,"windows":[window(raw)]})
                )
                .is_err()
            );
        }
        let mut supplied = aspect(json!("not a datetime"));
        supplied["aspect_degrees"] = json!(59.0);
        let error = serde_json::from_value::<VocAspectEvent>(supplied).unwrap_err();
        assert!(
            !error.to_string().contains("aspect_degrees must"),
            "{error}"
        );
        let mut supplied = aspect(json!("2000-01-01T00:00:00"));
        supplied["aspect_degrees"] = json!(59.0);
        let error = serde_json::from_value::<VocAspectEvent>(supplied).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("aspect_degrees must be 60 for 'sextile'."),
            "{error}"
        );
    }
}

#[cfg(test)]
mod search_projection_dispatch_tests {
    use super::*;
    use std::cell::RefCell;
    struct ProjectionBackend(RefCell<Vec<i32>>);
    impl PositionService for ProjectionBackend {
        fn engine(&self) -> crate::backend::EngineId {
            crate::backend::EngineId::Swiss
        }
        fn position(&self, _: &PositionRequest) -> Result<crate::backend::EclipticPosition> {
            panic!("VOC must not request a complete chart position")
        }
        fn ecliptic_longitude(&self, _: &PositionRequest) -> Result<f64> {
            panic!("VOC must retain the required speed")
        }
        fn ecliptic_longitude_speed(&self, request: &PositionRequest) -> Result<(f64, f64)> {
            assert_eq!(request.zodiac, ZodiacType::Sidereal);
            assert_eq!(request.sidereal, Some(SiderealMode::Lahiri));
            assert_eq!(request.perspective, Perspective::ApparentGeocentric);
            assert!(request.observer.is_none() && request.planetocentric_center.is_none());
            self.0.borrow_mut().push(request.body.raw());
            Ok((10.0 + f64::from(request.body.raw()), 1.0))
        }
    }
    #[test]
    fn voc_keeps_longitude_speed_and_order_in_the_requested_zodiac() {
        let backend = ProjectionBackend(RefCell::new(Vec::new()));
        let provider =
            BackendLongitudes::new(&backend, ZodiacType::Sidereal, Some(SiderealMode::Lahiri));
        assert_eq!(
            provider.lon_speed(2451545.0, VocBody::Moon).unwrap(),
            (11.0, 1.0)
        );
        assert_eq!(
            provider.lon_speed(2451545.0, VocBody::Sun).unwrap(),
            (10.0, 1.0)
        );
        assert_eq!(*backend.0.borrow(), vec![1, 0]);
    }
}
