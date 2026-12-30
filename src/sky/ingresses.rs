//! Zodiac sign ingresses (30° boundary crossings) and sign periods over a range.
//!
//! Sources at the pinned source: `kerykeion.sign_ingresses.factory`
//! (`SignIngressFactory.from_iso_range` / `from_julian_day` /
//! `sign_periods_from_iso_range` / `sign_periods_from_julian_day`,
//! `IngressModel`, `SignIngressesCollectionModel`, `SignPeriodModel`,
//! `SignPeriodsCollectionModel`, the private `_scan_planet` /
//! `_emit_segment` / `_bisect_ingress` / `_scan_edges` /
//! `_fold_sign_periods` / `_resolve_bodies` / `_ensure_scannable` /
//! `_iso_range_to_jd` / `_validate_zodiac` / `_lon` / `_ang_diff` /
//! `_sign_name` / `_build` helpers and the module constants),
//! `kerykeion.predictive.utils` (`is_iso_date_only`, `validate_julian_bounds`,
//! `validate_julian_day`, `jd_to_iso_utc`), `kerykeion.utilities.core`
//! (`datetime_to_julian`, `get_kerykeion_point_from_degree`, `wrap_180`) and
//! the zodiac validator shared with `VoidOfCourseMoonFactory`.
//!
//! An *ingress* is the instant a body crosses from one zodiac sign into the
//! next — its ecliptic longitude passes a multiple of 30°. A retrograde
//! planet near a sign boundary can cross it more than once (forward, back,
//! forward); each crossing is a real ingress and is reported.
//!
//! The factory samples ecliptic longitude across the range and,
//! whenever the sign index changes between two samples, bisects to the exact
//! 30° crossing. The per-planet step keeps every body well below one sign
//! per step, so no boundary is skipped.
//!
//! # Layering
//!
//! The engine (scan + bisection + period fold) is generic over
//! [`IngressEphemeris`]: chart-zodiac longitudes for both the search and the
//! reported signs (the source session carries `FLG_SIDEREAL` for a sidereal
//! scan, so a sidereal scan's 30° boundaries sit ~24° away from the tropical
//! ones and the ingress TIMES legitimately shift). Unit tests run against a
//! closed-form linear stub while production runs go through
//! [`BackendLongitudes`], the [`PositionService`] adapter used by the backend
//! conformance suite. The engine itself performs no I/O and holds no global
//! state.
//!
//! # Deliberate adaptations (documented, never silent)
//!
//! * All factory failures surface as [`KerykeionError::InvalidConfiguration`]
//!   carrying the source text verbatim. The source raises `KerykeionException`
//!   for contract/backend failures and bare `ValueError` for bad planet
//!   names, non-finite bounds and oversized ranges; the verbatim-text variant
//!   is the closest mapping (same convention as the orb-policy, lunation and
//!   station ports).
//! * `planets`/`zodiac_type`/`sidereal_mode` stay raw strings (not parsed
//!   enums) so unknown values reproduce the source messages
//!   (`Unknown planets: ...`, `Unknown zodiac_type: 'Foo' ...`,
//!   `Unknown sidereal_mode: 'BOGUS'.`). The sidereal check uses the parsed
//!   [`SiderealMode`] set (the 48 declared modes) instead of a
//!   backend `hasattr` probe; the `USER` refusal names
//!   `SignIngressFactory`, exactly like the source.
//! * Typed ISO ranges reuse the existing native datetime primitive's explicit
//!   Python312 profile, including civil/basic/week dates, microsecond truncation
//!   and single Unicode separators. The shared owner preserves offset fields
//!   until checked naive-UTC normalization. Parser failures retain the range
//!   wrapper; broader primitive diagnostics and runtime-version domains remain
//!   with that shared owner rather than a separate ingress subset parser.
//! * `iso_utc`/`start`/`end` mirror `predictive.jd_to_iso_utc` (proleptic
//!   Gregorian fields even for BCE instants, nearest-second rounding with
//!   24:00:00 rollover via a +0.5 s re-decomposition, extended-year sign for
//!   negative years, seconds resolution with a `Z` suffix).
//! * `ecliptic_longitude` uses [`round_half_even`], mirroring the source
//!   `round(boundary, 6)` (see [`crate::techniques::primary_directions`] for the known
//!   ~1-ulp decimal-expansion limitation, unreachable from float longitudes
//!   outside exactly representable dyadics; here the boundary is an exact
//!   multiple of 30 anyway).

mod edges;
mod estimated;
mod periods;
mod search;

pub use search::{build_ingress, emit_segment};

use serde::{Deserialize, Serialize};

use crate::backend::{PositionRequest, PositionService};
use crate::configuration::settings::BodyId;
use crate::foundation::angles::julian_day_from_utc;
use crate::foundation::enums::{Sign, ZodiacType};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::numbers::round_half_even;
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::{Perspective, SiderealMode};

/// Shared public collection callback/order policy.
/// Shared body selection and scan-limit policy.
mod selection;

// ---------------------------------------------------------------------------
// Search constants (source module level)
// ---------------------------------------------------------------------------

/// Number of zodiac signs used by the shared ingress/period modulo rule.
///
/// Calculations keep their bounded sign indices. Python object adapters may
/// apply this same divisor before extracting a canonical integer remainder,
/// without imposing native storage capacity on the original Python integer.
pub const SIGN_COUNT: i32 = 12;

/// Default sampling step (days); used for bodies without a dedicated entry
/// (the source falls back to the Moon-safe half-day step).
const SAMPLE_STEP_DAYS: f64 = 0.5;

/// Fixed number of time-bracket halvings, not an angular-accuracy certificate.
/// The remaining time width scales with the initial bracket. Built-in ISO
/// presentation uses whole seconds; custom calendar providers own their output.
const BISECTION_ITERS: usize = 27;

/// Backstop on per-planet samples per scan (~2700 years at the finest
/// half-day step, proportionally longer for slow-body-only requests). Ranges
/// that would exceed it are rejected explicitly rather than silently
/// truncated.
const MAX_SAMPLES: usize = 2_000_000;

/// Minimum time width for a further midpoint subdivision: 15 minutes in days.
/// Only a differing midpoint triggers same-endpoint subdivision; excursions
/// missed by all sampled endpoints/midpoints are not proved absent.
const MIN_SEGMENT_DAYS: f64 = 1.0 / 96.0;

/// Maximum recursion depth for hidden-excursion / multi-boundary subdivision.
const MAX_SUBDIVISION_DEPTH: u8 = 8;

/// An ingress within the solver's own resolution of a range bound IS that
/// bound: the stay it opens or closes meets the bound unclipped, and no
/// hair-thin stay is emitted on the far side of it. A twentieth of a second
/// is ten times the widest bisection error (a 7-day bracket halved 27 times:
/// ~2 ms) and still twenty times finer than the second the ISO output
/// resolves — so it absorbs the solver's error and nothing else: a crossing
/// half a second inside the range is a real boundary and stays one.
const EDGE_TOL_DAYS: f64 = 0.05 / 86_400.0;

// ---------------------------------------------------------------------------
// Planet vocabulary (source `_INGRESS_PLANETS` / `_PLANET_IDS`)
// ---------------------------------------------------------------------------

/// An ingressing body: source name, native ephemeris id and point vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IngressBody {
    /// Source planet name (`"Sun"` … `"Pluto"`, `"Moon"`).
    pub name: &'static str,
    /// Native ephemeris identifier (source `POINT_NUMBER_MAP` values).
    pub id: BodyId,
    /// Point vocabulary for backend requests.
    pub point: AstrologicalPoint,
}

/// Default scan set: Sun..Pluto without the Moon (source
/// `_INGRESS_PLANETS`). The Moon is opt-in — ~13 ingresses/month is noise
/// for most use cases — but accepted when explicitly requested.
pub const INGRESS_PLANETS: [IngressBody; 9] = [
    IngressBody {
        name: "Sun",
        id: BodyId(0),
        point: AstrologicalPoint::Sun,
    },
    IngressBody {
        name: "Mercury",
        id: BodyId(2),
        point: AstrologicalPoint::Mercury,
    },
    IngressBody {
        name: "Venus",
        id: BodyId(3),
        point: AstrologicalPoint::Venus,
    },
    IngressBody {
        name: "Mars",
        id: BodyId(4),
        point: AstrologicalPoint::Mars,
    },
    IngressBody {
        name: "Jupiter",
        id: BodyId(5),
        point: AstrologicalPoint::Jupiter,
    },
    IngressBody {
        name: "Saturn",
        id: BodyId(6),
        point: AstrologicalPoint::Saturn,
    },
    IngressBody {
        name: "Uranus",
        id: BodyId(7),
        point: AstrologicalPoint::Uranus,
    },
    IngressBody {
        name: "Neptune",
        id: BodyId(8),
        point: AstrologicalPoint::Neptune,
    },
    IngressBody {
        name: "Pluto",
        id: BodyId(9),
        point: AstrologicalPoint::Pluto,
    },
];

/// Opt-in ingressing body (source `_PLANET_IDS["Moon"]`): accepted on
/// request so the default output stays the nine slower bodies.
pub const MOON: IngressBody = IngressBody {
    name: "Moon",
    id: BodyId(1),
    point: AstrologicalPoint::Moon,
};

/// Source `Valid:` list order (default nine, then the Moon).
const VALID_PLANETS_TEXT: &str =
    "Sun, Mercury, Venus, Mars, Jupiter, Saturn, Uranus, Neptune, Pluto, Moon";

/// Look up a planet name in the ingressing set (`None` for unknown names).
pub fn ingress_body(name: &str) -> Option<IngressBody> {
    if name == MOON.name {
        return Some(MOON);
    }
    INGRESS_PLANETS
        .iter()
        .find(|body| body.name == name)
        .copied()
}

/// Sampling step in UT days for one planet; unlisted names use half a day.
///
/// The fixed table balances ordinary sign drift and brief there-and-back
/// excursions near stations. In a local constant-acceleration approximation,
/// an excursion penetrating δ degrees lasts about `2 * sqrt(2δ / accel)` days
/// when acceleration is degrees/day²; a step no larger than that duration can
/// sample the changed sign. Slower bodies use coarser steps.
///
/// This rationale is not a validated global bound or a completeness guarantee
/// for every provider. The scan's midpoint policy, minimum segment width and
/// recursion cap can miss sufficiently short or unsampled excursions. Values
/// here are preserved sampling policy, not requested event accuracy.
pub fn step_days_for(name: &str) -> f64 {
    match name {
        "Moon" => 0.5,
        "Sun" => 3.0,
        "Mercury" => 0.5,
        "Venus" => 1.0,
        "Mars" => 2.0,
        "Jupiter" => 4.0,
        "Saturn" => 5.0,
        "Uranus" | "Neptune" | "Pluto" => 7.0,
        _ => SAMPLE_STEP_DAYS,
    }
}

/// Resolve the `planets` argument: `None` selects the default nine; an
/// explicit list is validated, deduplicated (order-preserving) and resolved.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the verbatim source
/// `ValueError` text for unknown names.
pub fn resolve_planets(planets: Option<&[&str]>) -> Result<Vec<IngressBody>> {
    selection::resolve(planets)
}

// ---------------------------------------------------------------------------
// Ephemeris contract
// ---------------------------------------------------------------------------

/// Chart-zodiac longitudes backing the ingress scan.
///
/// Both the search and the reported signs read the session frame (the source
/// `_lon` carries the enclosing session's `iflag`, `FLG_SIDEREAL` for a
/// sidereal scan). Longitudes are decimal degrees; failures propagate — the
/// engine never substitutes zeros — and the factory normalizes mid-scan
/// failures into its documented messages.
pub trait IngressEphemeris {
    /// Chart-zodiac geocentric ecliptic longitude (degrees) at a Julian Day.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError`] when the backend cannot serve the position
    /// (out of range, missing data, ...).
    fn longitude(&self, julian_day: f64, body: IngressBody) -> Result<f64>;

    /// Format a UT Julian Day in the service's observed Gregorian calendar.
    /// Native clients use the canonical formatter; callback providers may keep
    /// calendar operations observable. Calendar failures propagate unchanged.
    fn iso_utc(&self, julian_day: f64) -> Result<String> {
        jd_to_iso_utc(julian_day)
    }

    /// Proof that the search may skip reads whose outcome is already decided.
    ///
    /// See [`ContinuousMotion`](crate::backend::ContinuousMotion) before forwarding
    /// the proof of another service.
    ///
    /// The search then proves most sampled signs from earlier reads and the
    /// largest speed of the body. Defaults to `None`, which reads every sample
    /// in the original order.
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<crate::backend::ContinuousMotion> {
        let _ = (range, complete_reads);
        None
    }

    /// Whether a failed outside-bound probe is an ordinary recoverable error.
    /// Native engines default to true; cancellation-like callback failures
    /// must propagate rather than being absorbed by the edge-sliver policy.
    fn edge_error_recoverable(&self) -> bool {
        true
    }

    /// Project a failed longitude read into the public search diagnostic.
    /// Native clients retain their existing error category. A documented
    /// callback adapter may retain the original error as the explicit cause.
    fn longitude_failure(&self, day: f64, error: KerykeionError) -> KerykeionError {
        scan_failed(day, &error.to_string())
    }
}

/// [`IngressEphemeris`] over a [`PositionService`] backend.
///
/// Issues one geocentric longitude/speed request per lookup with the factory's
/// zodiac/sidereal configuration, matching the source session's speed flag.
/// The scan consumes longitude only; no equatorial frame, observer or custom
/// ayanamsa is needed (`USER` mode is refused upstream).
pub struct BackendLongitudes<'a, B: PositionService + ?Sized> {
    /// Engine answering the lookups.
    pub backend: &'a B,
    /// Zodiac of the scan and the reported longitudes.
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

impl<B: PositionService + ?Sized> IngressEphemeris for BackendLongitudes<'_, B> {
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<crate::backend::ContinuousMotion> {
        self.backend.continuous_motion(range, complete_reads)
    }

    fn longitude(&self, julian_day: f64, body: IngressBody) -> Result<f64> {
        Ok(self
            .backend
            .ecliptic_longitude_speed(&PositionRequest {
                julian_day,
                body: body.id,
                point: body.point,
                zodiac: self.zodiac,
                sidereal: self.sidereal,
                custom_ayanamsa_t0: None,
                custom_ayanamsa_ayan_t0: None,
                perspective: Perspective::ApparentGeocentric,
                observer: None,
                planetocentric_center: None,
            })?
            .0)
    }
}

// ---------------------------------------------------------------------------
// Output models
// ---------------------------------------------------------------------------

/// Season marked by a Sun ingress at a cardinal boundary.
///
/// The Sun crossing a cardinal (tropical) boundary IS the astronomical season
/// definition. Month-based names stay hemisphere-neutral — `"march_equinox"`
/// is spring in the north and autumn in the south; consumers localize.
///
/// Source: the `SeasonMarker` literal in `sign_ingresses/factory.py`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeasonMarker {
    /// Sun enters Aries (0°): March equinox.
    MarchEquinox,
    /// Sun enters Cancer (90°): June solstice.
    JuneSolstice,
    /// Sun enters Libra (180°): September equinox.
    SeptemberEquinox,
    /// Sun enters Capricorn (270°): December solstice.
    DecemberSolstice,
}

impl SeasonMarker {
    /// Source literal (`"march_equinox"`, ...).
    pub fn name(self) -> &'static str {
        match self {
            SeasonMarker::MarchEquinox => "march_equinox",
            SeasonMarker::JuneSolstice => "june_solstice",
            SeasonMarker::SeptemberEquinox => "september_equinox",
            SeasonMarker::DecemberSolstice => "december_solstice",
        }
    }
}

/// Map an already reduced 0–360° boundary to its cardinal season marker.
///
/// Only the tropical cardinal boundaries mark seasons; the caller gates on
/// the Sun in a tropical scan (source `_build`).
fn season_marker_for(reduced: f64) -> Option<SeasonMarker> {
    if reduced == 0.0 {
        Some(SeasonMarker::MarchEquinox)
    } else if reduced == 90.0 {
        Some(SeasonMarker::JuneSolstice)
    } else if reduced == 180.0 {
        Some(SeasonMarker::SeptemberEquinox)
    } else if reduced == 270.0 {
        Some(SeasonMarker::DecemberSolstice)
    } else {
        None
    }
}

/// A single zodiac sign ingress (30° boundary crossing).
///
/// Source: `IngressModel` (`planet`, `julian_day`, `iso_utc`, `sign`,
/// `sign_num`, `from_sign`, `from_sign_num`, `retrograde`,
/// `ecliptic_longitude`, `season_marker` — same field names and order).
/// Stored scalar admission uses the shared non-strict model reader without
/// calculating a crossing. Planet/sign labels remain unrestricted strings;
/// sign ordinals retain checked signed-i64 metadata, independently of the
/// calculation's sign vocabulary and zero-based sign-index domain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ingress {
    /// Planet name (kerykeion `AstrologicalPoint` vocabulary).
    pub planet: String,
    /// Refined ingress estimate as a UT Julian Day; see the bounded search policy.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub julian_day: f64,
    /// UTC presentation of the refined estimate, through the selected calendar.
    pub iso_utc: String,
    /// Recorded entered-sign label; calculations emit a canonical sign code.
    pub sign: String,
    /// Recorded entered-sign ordinal; calculations emit 0 (Aries) through 11.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub sign_num: i64,
    /// Recorded left-sign label; calculations emit a canonical sign code.
    pub from_sign: String,
    /// Recorded left-sign ordinal; calculations emit 0 (Aries) through 11.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub from_sign_num: i64,
    /// True if the ingress occurs in retrograde motion.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub retrograde: bool,
    /// Recorded boundary longitude; calculations emit an exact multiple of 30°.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub ecliptic_longitude: f64,
    /// Equinox/solstice marker on tropical Sun cardinal ingresses (0/90/180/270°).
    pub season_marker: Option<SeasonMarker>,
}

/// Ordered sign ingresses within a Julian Day range.
///
/// Source: `SignIngressesCollectionModel` (`start_jd`, `end_jd`,
/// `ingresses`). Stored bounds reuse shared scalar admission; all fields
/// remain required and record order is retained without search-range guards.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignIngressesCollection {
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
    /// Ingresses in chronological order.
    pub ingresses: Vec<Ingress>,
}

/// One stay of a planet in a sign, clipped to the requested range.
///
/// Consecutive periods of the same planet are contiguous (the `end` of one
/// is the `start` of the next — the ingress instant) and together cover the
/// whole range. The clip flags say whether a bound is the range edge rather
/// than a real ingress.
///
/// Source: `SignPeriodModel` (same field names and order). Stored labels are
/// unrestricted strings; signed ordinals, bounds and clipping flags reuse the
/// shared scalar reader without timestamp parsing, range guards or folding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignPeriod {
    /// Planet name (kerykeion `AstrologicalPoint` vocabulary).
    pub planet: String,
    /// Recorded sign label; calculations emit a canonical three-letter code.
    pub sign: String,
    /// Recorded signed ordinal; calculations emit 0 (Aries) through 11.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub sign_num: i64,
    /// Julian Day (UT) the stay begins (clipped to the range start).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub start_jd: f64,
    /// Julian Day (UT) the stay ends (clipped to the range end).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub end_jd: f64,
    /// ISO 8601 UTC of `start_jd`.
    pub start: String,
    /// ISO 8601 UTC of `end_jd`.
    pub end: String,
    /// True when the sign was entered before the range.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub start_clipped: bool,
    /// True when the sign is left after the range.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub end_clipped: bool,
}

/// Sign stays of every requested planet across a Julian Day range.
///
/// Source: `SignPeriodsCollectionModel` (`start_jd`, `end_jd`, `periods`). Stored
/// bounds reuse shared scalar admission; every field remains required and list
/// order is retained independently of factory chronology and range policy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignPeriodsCollection {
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
    /// Sign stays (per-planet chronological order).
    pub periods: Vec<SignPeriod>,
}

// ---------------------------------------------------------------------------
// Zodiac validation (source `sign_ingresses/factory.py::_validate_zodiac`)
// ---------------------------------------------------------------------------

/// Validated zodiac configuration for the ingress scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZodiacConfig {
    /// Tropical or sidereal scanned longitudes.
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
        "SignIngressFactory",
    )?;
    Ok(ZodiacConfig {
        zodiac: zodiac_type,
        sidereal,
    })
}

/// Typed public admission category, independent of any Python error object.
#[derive(Debug)]
pub enum IngressAdmissionError {
    /// Finite bounds, selected planet names or sample capacity were rejected.
    Value(KerykeionError),
    /// The requested zodiac/mode is not a supported factory configuration.
    Application(KerykeionError),
}
impl IngressAdmissionError {
    /// Preserve the existing native Core factory error transport.
    pub fn into_inner(self) -> KerykeionError {
        match self {
            Self::Value(error) | Self::Application(error) => error,
        }
    }
}

/// Admitted UT bounds, requested bodies and zodiac for one ingress search.
/// It owns data only and never acquires a backend or calls a calendar.
pub struct IngressSearch {
    /// Inclusive UT Julian-day lower bound.
    pub start_jd: f64,
    /// Inclusive UT Julian-day upper bound; an inverted range is valid and empty.
    pub end_jd: f64,
    /// Validated, deduplicated bodies in the caller's requested order.
    pub bodies: Vec<IngressBody>,
    /// The validated chart frame, shared by search and report values.
    pub config: ZodiacConfig,
}
impl IngressSearch {
    /// Whether the admitted request needs any provider operation.
    pub fn is_active(&self) -> bool {
        self.end_jd > self.start_jd && !self.bodies.is_empty()
    }
    /// Execute the existing scan and stable chronological collection owner.
    pub fn events<E: IngressEphemeris + ?Sized>(
        &self,
        provider: &E,
    ) -> Result<SignIngressesCollection> {
        Ok(SignIngressesCollection {
            start_jd: self.start_jd,
            end_jd: self.end_jd,
            ingresses: scan_ingresses(
                provider,
                &self.bodies,
                self.start_jd,
                self.end_jd,
                self.config.zodiac != ZodiacType::Sidereal,
            )?,
        })
    }
    /// Execute the existing per-body edge/fold owner without global sorting.
    pub fn periods<E: IngressEphemeris + ?Sized>(
        &self,
        provider: &E,
    ) -> Result<SignPeriodsCollection> {
        Ok(SignPeriodsCollection {
            start_jd: self.start_jd,
            end_jd: self.end_jd,
            periods: scan_periods(
                provider,
                &self.bodies,
                self.start_jd,
                self.end_jd,
                self.config.zodiac != ZodiacType::Sidereal,
            )?,
        })
    }
}

/// Admit bounds, requested bodies, zodiac and sample capacity in public order.
/// Unknown planets/range limits use the value category; zodiac errors use the
/// application category. No ephemeris operation occurs, including empty ranges.
pub fn prepare_search(
    start_jd: f64,
    end_jd: f64,
    planets: Option<&[&str]>,
    zodiac_type: ZodiacType,
    sidereal_mode: Option<SiderealMode>,
) -> std::result::Result<IngressSearch, IngressAdmissionError> {
    validate_julian_bounds(start_jd, end_jd).map_err(IngressAdmissionError::Value)?;
    let bodies = resolve_planets(planets).map_err(IngressAdmissionError::Value)?;
    let config =
        validate_zodiac(zodiac_type, sidereal_mode).map_err(IngressAdmissionError::Application)?;
    if end_jd > start_jd && !bodies.is_empty() {
        ensure_scannable(start_jd, end_jd, &bodies).map_err(IngressAdmissionError::Value)?;
    }
    Ok(IngressSearch {
        start_jd,
        end_jd,
        bodies,
        config,
    })
}

/// Convert public ISO bounds with the existing native parser and Julian rule.
/// Date-only upper bounds include 23:59:59.999999. Offset labels normalize to
/// naive UTC before the shared Gregorian conversion. Parsing errors keep the
/// public wrapper and original cause; UTC normalization errors propagate.
pub fn iso_bounds(start_date: &str, end_date: &str) -> Result<(f64, f64)> {
    let wrap = |cause: KerykeionError| KerykeionError::ApplicationWithCause {
        message: format!(
            "Invalid ISO date/datetime for ingress range (start_date={}, end_date={}): {cause}",
            crate::foundation::utilities::python_repr_str(start_date),
            crate::foundation::utilities::python_repr_str(end_date)
        ),
        cause: Box::new(cause),
    };
    let parse = |value| {
        crate::foundation::time::parse_iso_display_fields(
            value,
            crate::foundation::time::IsoDisplayProfile::Python314,
        )
    };
    let start = parse(start_date).map_err(&wrap)?.naive_utc()?;
    let mut end = parse(end_date).map_err(&wrap)?.naive_utc()?;
    if crate::techniques::predictive::is_iso_date_only(end_date) {
        end = end
            .date()
            .and_hms_micro_opt(23, 59, 59, 999999)
            .expect("valid end of day");
    }
    Ok((
        bound_to_julian_day(&start, false),
        bound_to_julian_day(&end, false),
    ))
}

// ---------------------------------------------------------------------------
// Range guards (canonical: [`crate::techniques::predictive`])
// ---------------------------------------------------------------------------

use crate::techniques::predictive::validate_julian_bounds;

/// Reject ranges too long to scan (source `_ensure_scannable`).
///
/// A caller must never receive a silently truncated result whose `end_jd`
/// still claims the full requested range. The bound follows the finest
/// per-planet step actually requested: a slow-bodies-only scan costs 6–14x
/// less per year than a Moon/Mercury scan and is admitted accordingly.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the verbatim source text
/// (the source raises `ValueError`).
pub fn ensure_scannable(start_jd: f64, end_jd: f64, bodies: &[IngressBody]) -> Result<()> {
    selection::ensure(start_jd, end_jd, bodies)
}

// ---------------------------------------------------------------------------
// ISO range parsing (source `from_iso_range` + `predictive.is_iso_date_only`)
// ---------------------------------------------------------------------------

/// Parse through the same native datetime primitive as the typed lunar factory.
/// The existing Python312 profile supplies civil/basic/week grammar, single
/// Unicode separators and microsecond truncation while retaining offset fields.
/// Parser diagnostics propagate to the caller's original ingress-range wrapper;
/// UTC normalization remains a separate checked step before the next bound.
fn parse_iso_bound(value: &str) -> Result<crate::foundation::time::IsoDisplayMoment> {
    crate::foundation::time::parse_iso_display_moment(
        value,
        crate::foundation::time::IsoDisplayProfile::Python312,
    )
}

/// Project already normalized naive UTC fields through the existing Julian rule.
/// A date-only end selects 23:59:59.999999 after the shared date classifier;
/// ordinary bounds retain all parsed microseconds. No timezone is inferred and
/// this primitive neither parses nor shifts a civil date.
fn bound_to_julian_day(bound: &chrono::NaiveDateTime, end_of_day: bool) -> f64 {
    use chrono::{Datelike, Timelike};
    let (hour, minute, second, nanos) = if end_of_day {
        (23, 59, 59, 999_999_000)
    } else {
        (
            bound.hour() as u8,
            bound.minute() as u8,
            bound.second() as u8,
            bound.nanosecond(),
        )
    };
    julian_day_from_utc(
        bound.year(),
        bound.month() as u8,
        bound.day() as u8,
        hour,
        minute,
        second,
        nanos,
    )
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
fn jd_to_iso_utc(jd: f64) -> Result<String> {
    crate::techniques::predictive::jd_to_iso_utc(jd)
}

// ---------------------------------------------------------------------------
// Ingress engine (source `_lon` / `_ang_diff` / `_bisect_ingress` /
// `_scan_planet` / `_emit_segment` / `_build`)
// ---------------------------------------------------------------------------

/// Shared Source ingress error prefix; dynamic JD formatting stays caller-owned.
pub(super) const LONGITUDE_FAILURE_PREFIX: &str = "Sign ingress search failed at JD ";
/// Shared Source ingress error suffix after the original error's formatting.
pub(super) const LONGITUDE_FAILURE_SUFFIX: &str = ". This usually means the date falls outside the available ephemeris range; narrow the date range.";

/// Mid-scan failure message (source `from_julian_day` normalization).
///
/// `detail` carries the backend error text when one propagated. That tail is
/// engine-specific and intentionally not reproduced verbatim; the template
/// is exact.
/// Keep a failed documented longitude callback as the original explicit cause.
/// The message, JD precision and scope are the same as the native search owner.
pub fn longitude_callback_failure(day: f64, error: KerykeionError) -> KerykeionError {
    let message = format!("{LONGITUDE_FAILURE_PREFIX}{day:.5}: {error}{LONGITUDE_FAILURE_SUFFIX}");
    KerykeionError::ApplicationWithCause {
        message,
        cause: Box::new(error),
    }
}

fn scan_failed(julian_day: f64, detail: &str) -> KerykeionError {
    KerykeionError::InvalidConfiguration(format!(
        "{LONGITUDE_FAILURE_PREFIX}{julian_day:.5}: {detail}{LONGITUDE_FAILURE_SUFFIX}"
    ))
}

/// Signed smallest angular difference `a - b` in `[-180, 180)` (source
/// `_ang_diff` via `utilities.core::wrap_180`; canonical: [`crate::foundation::utilities::wrap_180`]).
pub fn ang_diff(a: f64, b: f64) -> f64 {
    crate::foundation::utilities::wrap_180(a - b)
}

/// Chart-zodiac longitude at `julian_day`, reduced to 0–360, normalizing a
/// provider failure into the documented scan message (source `_lon`).
pub fn read_longitude<E: IngressEphemeris + ?Sized>(
    ephemeris: &E,
    body: IngressBody,
    julian_day: f64,
) -> Result<f64> {
    ephemeris
        .longitude(julian_day, body)
        .map(|lon| lon.rem_euclid(360.0))
        .map_err(|err| ephemeris.longitude_failure(julian_day, err))
}

/// Sign index (0 = Aries) of a 0–360 longitude.
pub fn sign_index(longitude: f64) -> i32 {
    crate::foundation::numbers::float_floor_divide(longitude, 30.0) as i32
}

/// Read a sign with the source integer-conversion error for NaN longitude.
/// A failed position is wrapped by read_longitude; converting a successful
/// nonfinite value to a sign fails afterward, outside that wrapper boundary.
fn read_sign<E: IngressEphemeris + ?Sized>(
    provider: &E,
    body: IngressBody,
    jd: f64,
) -> Result<i32> {
    let longitude = read_longitude(provider, body, jd)?;
    if longitude.is_nan() {
        return Err(KerykeionError::InvalidConfiguration(
            "cannot convert float NaN to integer".into(),
        ));
    }
    Ok(sign_index(longitude))
}

/// Zodiac sign for an index (0 = Aries), via the shared ordered table —
/// the same mapping as the source `_sign_name` (which reads the sign of
/// `(sign_num % 12) * 30 + 15` through `get_kerykeion_point_from_degree`).
pub fn sign_for(sign_num: i32) -> Sign {
    Sign::ORDERED[sign_num.rem_euclid(SIGN_COUNT) as usize]
}

/// Bisect `[a, b]` to the JD where longitude equals the 30° `boundary`.
///
/// Mirrors `_bisect_ingress` exactly, including the exact-zero early return
/// and the `fa` update on the upper half only.
pub fn bisect_ingress<E: IngressEphemeris + ?Sized>(
    ephemeris: &E,
    body: IngressBody,
    a: f64,
    b: f64,
    boundary: f64,
) -> Result<f64> {
    search::bisect(ephemeris, body, a, b, boundary)
}

/// A sampled UT instant and its chart-zodiac sign.
#[derive(Clone, Copy, Debug)]
pub struct IngressSample {
    /// Evaluation instant as a UT Julian day.
    pub julian_day: f64,
    /// Zodiac sign index with zero denoting Aries.
    pub sign_number: i32,
}

/// The refined geometry of one sign-boundary crossing.
#[derive(Clone, Copy, Debug)]
pub struct IngressBoundary<'a> {
    /// Body name carried into the event record.
    pub name: &'a str,
    /// Crossing instant as a UT Julian day.
    pub julian_day: f64,
    /// Zodiac sign index before the crossing.
    pub from_sign_num: i32,
    /// Zodiac sign index after the crossing.
    pub to_sign_num: i32,
    /// Whether the crossing is in retrograde direction.
    pub retrograde: bool,
    /// Chart-zodiac longitude of the crossing, in degrees.
    pub longitude: f64,
    /// Whether to interpret the longitude in the tropical zodiac.
    pub tropical: bool,
}

/// Walk the range for one planet, emitting every sign-boundary crossing.
///
/// Mirrors `_scan_planet` with the per-planet step.
pub fn scan_planet<E: IngressEphemeris + ?Sized>(
    ephemeris: &E,
    body: IngressBody,
    start_jd: f64,
    end_jd: f64,
    tropical: bool,
) -> Result<Vec<Ingress>> {
    search::scan(ephemeris, body, start_jd, end_jd, tropical)
}

// ---------------------------------------------------------------------------
// Sign periods (source `_scan_edges` / `_fold_sign_periods`)
// ---------------------------------------------------------------------------

/// Crossings within `EDGE_TOL_DAYS` just outside either bound — an instant
/// this very factory produced, which bisection may leave a hair to either
/// side of the true crossing — so the fold can treat them as sitting on the
/// bound. Scanned apart from the range so the in-range brackets, hence the
/// in-range instants, stay exactly those of
/// [`SignIngressFactory::from_julian_day`]. At the very edge of the
/// ephemeris that sliver does not exist and the bound stands. A crossing
/// the range scan already holds is not reported twice.
pub fn scan_edges<E: IngressEphemeris + ?Sized>(
    ephemeris: &E,
    body: IngressBody,
    start_jd: f64,
    end_jd: f64,
    tropical: bool,
    found: &[Ingress],
) -> Result<Vec<Ingress>> {
    edges::scan(ephemeris, body, tropical, start_jd, end_jd, found)
}

/// Fold through the provider's calendar; projection failures propagate.
/// Turn the sign at the range start plus the scanned ingresses into
/// contiguous stays: open at `start_jd`, hand over at each ingress, close
/// the last at `end_jd`. A stay that reaches a bound is clipped — unless an
/// ingress sits on that bound (within `EDGE_TOL_DAYS`, the solver's own
/// resolution): then the bound is the ingress, the stay opens or closes
/// there unclipped, and whatever lies beyond belongs to the neighbouring
/// range. An ingress farther inside the range than that is a real boundary,
/// however close to the bound. Stored ordinals may span signed i64; the
/// source period projection observes only their modulo-12 sign. Reduce by that
/// same operation before converting the bounded 0–11 index into the calculation
/// type, without narrowing or rewriting the original stored record. Both typed
/// records and object adapters execute the same chronological fold policy.
///
/// # Errors
/// Propagates the provider's first calendar/projection failure. This helper does
/// not perform a longitude lookup, configure a session or validate new bounds.
pub fn fold_sign_periods<E: IngressEphemeris + ?Sized>(
    ephemeris: &E,
    name: &str,
    sign0: i32,
    ingresses: &[Ingress],
    start_jd: f64,
    end_jd: f64,
) -> Result<Vec<SignPeriod>> {
    periods::fold(
        ephemeris,
        name,
        i64::from(sign0),
        ingresses,
        start_jd,
        end_jd,
    )
}

/// Search already-admitted bodies/bounds through one configured provider.
///
/// Preserve per-body sampling and stable chronological tie order. Longitudes
/// are degrees, bounds UT days; backend/calendar failures propagate. Caller
/// validates finiteness, resolution limits and configuration before entering
/// any session. Empty bodies/ranges invoke no service operation.
pub fn scan_ingresses<E: IngressEphemeris + ?Sized>(
    provider: &E,
    bodies: &[IngressBody],
    start_jd: f64,
    end_jd: f64,
    tropical: bool,
) -> Result<Vec<Ingress>> {
    let mut output = Vec::new();
    if end_jd > start_jd {
        for body in bodies {
            output.extend(estimated::with_estimates(
                provider,
                *body,
                [start_jd, end_jd],
                |provider| scan_planet(provider, *body, start_jd, end_jd, tropical),
            )?);
        }
        output.sort_by(|a, b| {
            a.julian_day
                .partial_cmp(&b.julian_day)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    Ok(output)
}

/// Build contiguous stays in requested body order through one provider.
///
/// Read the initial sign, scan interior and edge slivers, then fold periods.
/// Bounds are admitted UT days and longitudes degrees; source clipping/order
/// are retained. Service errors propagate, and empty ranges make no calls.
pub fn scan_periods<E: IngressEphemeris + ?Sized>(
    provider: &E,
    bodies: &[IngressBody],
    start_jd: f64,
    end_jd: f64,
    tropical: bool,
) -> Result<Vec<SignPeriod>> {
    let mut output = Vec::new();
    if end_jd > start_jd {
        for body in bodies {
            let (seed, found) =
                estimated::with_estimates(provider, *body, [start_jd, end_jd], |provider| {
                    let seed = read_sign(provider, *body, start_jd)?;
                    let mut found = scan_planet(provider, *body, start_jd, end_jd, tropical)?;
                    let edges = scan_edges(provider, *body, start_jd, end_jd, tropical, &found)?;
                    found.extend(edges);
                    Ok((seed, found))
                })?;
            output.extend(fold_sign_periods(
                provider, body.name, seed, &found, start_jd, end_jd,
            )?);
        }
    }
    Ok(output)
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// Find zodiac sign ingresses within a date range, ordered chronologically.
///
/// Source: `SignIngressFactory` in `sign_ingresses/factory.py`. The pin's
/// class-docstring example needs a backend, so it has no doctest counterpart
/// here; the doctest on
/// [`from_iso_range`](Self::from_iso_range) pins the backend-free
/// inverted-range arm instead.
pub struct SignIngressFactory;

impl SignIngressFactory {
    /// Find ingresses between two ISO date(time) strings (treated as UTC).
    ///
    /// A date-only `start_date` starts at 00:00 UTC; a date-only `end_date`
    /// means "through the end of that UTC day". `planets` selects a subset of the ingressing names (`None` scans the
    /// default Sun..Pluto; an explicit empty list scans none; `"Moon"` is
    /// accepted on request). `zodiac_type` is `"Tropical"` or `"Sidereal"`:
    /// a sidereal scan reports sidereal signs and its ingress TIMES shift
    /// (the boundary is ~24° away); `season_marker` is tropical-only and is
    /// `None` on every sidereal ingress.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] with the source template for
    /// malformed ISO bounds (single-quote `!r` rendering of the range, as in
    /// the source), and the `from_julian_day` errors below.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use kerykeion_core::backend::{EclipticPosition, EngineId, PositionRequest, PositionService};
    /// use kerykeion_core::foundation::error::Result;
    /// use kerykeion_core::foundation::enums::ZodiacType;
    /// use kerykeion_core::sky::ingresses::SignIngressFactory;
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
    /// let collection = SignIngressFactory::from_iso_range(
    ///     &Unused,
    ///     "2026-02-01",
    ///     "2026-01-01",
    ///     None,
    ///     ZodiacType::Tropical,
    ///     None,
    /// )
    /// .unwrap();
    /// assert!(collection.ingresses.is_empty());
    /// ```
    pub fn from_iso_range<B: PositionService + ?Sized>(
        backend: &B,
        start_date: &str,
        end_date: &str,
        planets: Option<&[&str]>,
        zodiac_type: ZodiacType,
        sidereal_mode: Option<SiderealMode>,
    ) -> Result<SignIngressesCollection> {
        let wrap = |detail: &KerykeionError| {
            // Single quotes reproduce the source `{start_date!r}` rendering;
            // Rust `{:?}` would emit double quotes.
            KerykeionError::InvalidConfiguration(format!(
                "Invalid ISO date/datetime for ingress range (start_date='{start_date}', end_date='{end_date}'): {detail}"
            ))
        };
        let start = parse_iso_bound(start_date)
            .map_err(|err| wrap(&err))?
            .naive_utc()?;
        let end = parse_iso_bound(end_date)
            .map_err(|err| wrap(&err))?
            .naive_utc()?;
        let start_jd = bound_to_julian_day(&start, false);
        let end_jd = bound_to_julian_day(
            &end,
            crate::techniques::predictive::is_iso_date_only(end_date),
        );
        Self::from_julian_day(
            backend,
            start_jd,
            end_jd,
            planets,
            zodiac_type,
            sidereal_mode,
        )
    }

    /// Find all sign ingresses in `[start_jd, end_jd]`, ordered
    /// chronologically.
    ///
    /// The scan never returns silently truncated results: oversized ranges
    /// are refused explicitly rather than scanned partially.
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
    ) -> Result<SignIngressesCollection> {
        let request = prepare_search(start_jd, end_jd, planets, zodiac_type, sidereal_mode)
            .map_err(IngressAdmissionError::into_inner)?;
        let provider =
            BackendLongitudes::new(backend, request.config.zodiac, request.config.sidereal);
        request.events(&provider)
    }

    /// Where each planet is, sign by sign, between two ISO date(time)
    /// strings.
    ///
    /// Same arguments as [`from_iso_range`](Self::from_iso_range). The Moon
    /// is opt-in here too (`planets=[..., "Moon"]`).
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] with the source template for
    /// malformed ISO bounds, and the `sign_periods_from_julian_day` errors
    /// below.
    pub fn sign_periods_from_iso_range<B: PositionService + ?Sized>(
        backend: &B,
        start_date: &str,
        end_date: &str,
        planets: Option<&[&str]>,
        zodiac_type: ZodiacType,
        sidereal_mode: Option<SiderealMode>,
    ) -> Result<SignPeriodsCollection> {
        let wrap = |detail: &KerykeionError| {
            KerykeionError::InvalidConfiguration(format!(
                "Invalid ISO date/datetime for ingress range (start_date='{start_date}', end_date='{end_date}'): {detail}"
            ))
        };
        let start = parse_iso_bound(start_date)
            .map_err(|err| wrap(&err))?
            .naive_utc()?;
        let end = parse_iso_bound(end_date)
            .map_err(|err| wrap(&err))?
            .naive_utc()?;
        let start_jd = bound_to_julian_day(&start, false);
        let end_jd = bound_to_julian_day(
            &end,
            crate::techniques::predictive::is_iso_date_only(end_date),
        );
        Self::sign_periods_from_julian_day(
            backend,
            start_jd,
            end_jd,
            planets,
            zodiac_type,
            sidereal_mode,
        )
    }

    /// Sign stays of each planet across `[start_jd, end_jd]`, clipped to it.
    ///
    /// The sign at the range start is read in the same ephemeris session
    /// (same zodiac frame) as the ingress scan, so the first period and the
    /// ingresses that follow it can never disagree — a sidereal request gets
    /// sidereal stays with sidereal ingress instants. Per planet the periods
    /// are contiguous and ordered; an empty or inverted range yields none.
    ///
    /// The in-range instants are exactly those
    /// [`from_julian_day`](Self::from_julian_day) reports for the same
    /// range. The scan also looks a solver's resolution (a twentieth of a
    /// second) beyond either bound: a range that starts or ends on an
    /// ingress — on an instant this factory reported, which bisection
    /// leaves a few milliseconds off the true crossing — opens or closes
    /// the stay there unclipped instead of emitting a hair-thin stay on the
    /// wrong side of the crossing. An ingress any farther from a bound,
    /// inside or outside the range, is what it is: a boundary or not in
    /// range. Beyond that sliver nothing is searched outside the range.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] as `from_julian_day`.
    pub fn sign_periods_from_julian_day<B: PositionService + ?Sized>(
        backend: &B,
        start_jd: f64,
        end_jd: f64,
        planets: Option<&[&str]>,
        zodiac_type: ZodiacType,
        sidereal_mode: Option<SiderealMode>,
    ) -> Result<SignPeriodsCollection> {
        let request = prepare_search(start_jd, end_jd, planets, zodiac_type, sidereal_mode)
            .map_err(IngressAdmissionError::into_inner)?;
        let provider =
            BackendLongitudes::new(backend, request.config.zodiac, request.config.sidereal);
        request.periods(&provider)
    }
}

// ---------------------------------------------------------------------------
// Unit tests (closed-form linear stub: exact, backend-free proofs)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{EclipticPosition, EngineId};

    /// Linear-motion stub: longitude advances at a constant rate.
    struct Linear {
        lon0: f64,
        rate: f64,
        epoch: f64,
        fail: bool,
    }

    impl Linear {
        fn steady(lon0: f64, rate: f64, epoch: f64) -> Self {
            Linear {
                lon0,
                rate,
                epoch,
                fail: false,
            }
        }
    }

    impl IngressEphemeris for Linear {
        fn longitude(&self, julian_day: f64, _body: IngressBody) -> Result<f64> {
            if self.fail {
                return Err(KerykeionError::BackendFailure("no coverage".to_owned()));
            }
            Ok(self.lon0 + self.rate * (julian_day - self.epoch))
        }
    }

    const SUN: IngressBody = INGRESS_PLANETS[0];

    fn scan(lon0: f64, rate: f64, epoch: f64, start: f64, end: f64) -> Vec<Ingress> {
        let stub = Linear::steady(lon0, rate, epoch);
        scan_planet(&stub, SUN, start, end, true).unwrap()
    }

    #[test]
    fn checked_timestamp_failure_propagates_from_ingress_model() {
        struct Unused;
        impl IngressEphemeris for Unused {
            fn longitude(&self, _: f64, _: IngressBody) -> Result<f64> {
                panic!("timestamp-only construction must not read a position")
            }
        }
        assert!(
            build_ingress(
                &Unused,
                IngressBoundary {
                    name: "Sun",
                    julian_day: 1e100,
                    from_sign_num: 11,
                    to_sign_num: 0,
                    retrograde: false,
                    longitude: 0.0,
                    tropical: true
                }
            )
            .is_err()
        );
        assert_eq!(
            build_ingress(
                &Unused,
                IngressBoundary {
                    name: "Sun",
                    julian_day: 2451545.0,
                    from_sign_num: 11,
                    to_sign_num: 0,
                    retrograde: false,
                    longitude: 0.0,
                    tropical: true
                }
            )
            .unwrap()
            .iso_utc,
            "2000-01-01T12:00:00Z"
        );
    }

    #[test]
    fn forward_crossing_reports_top_boundary() {
        // 29° advancing 1°/day crosses 30° (Taurus) exactly at epoch + 1.
        let ingresses = scan(29.0, 1.0, 2460000.5, 2460000.5 - 5.0, 2460000.5 + 5.0);
        assert_eq!(ingresses.len(), 1);
        let ingress = &ingresses[0];
        assert!((ingress.julian_day - 2460001.5).abs() < 1.0 / 86_400.0);
        assert!(!ingress.retrograde);
        assert_eq!(ingress.sign, Sign::Tau.code());
        assert_eq!(ingress.sign_num, 1);
        assert_eq!(ingress.from_sign, Sign::Ari.code());
        assert_eq!(ingress.from_sign_num, 0);
        assert_eq!(ingress.ecliptic_longitude, 30.0);
        assert_eq!(ingress.season_marker, None);
        assert_eq!(ingress.iso_utc, jd_to_iso_utc(ingress.julian_day).unwrap());
    }

    #[test]
    fn retrograde_crossing_reports_bottom_boundary() {
        // 31° retreating 1°/day crosses 30° backward: Aries from Taurus.
        let ingresses = scan(31.0, -1.0, 2460000.5, 2460000.5 - 5.0, 2460000.5 + 5.0);
        assert_eq!(ingresses.len(), 1);
        let ingress = &ingresses[0];
        assert!(ingress.retrograde);
        assert_eq!(ingress.sign, Sign::Ari.code());
        assert_eq!(ingress.sign_num, 0);
        assert_eq!(ingress.from_sign, Sign::Tau.code());
        assert_eq!(ingress.from_sign_num, 1);
        assert_eq!(ingress.ecliptic_longitude, 30.0);
    }

    #[test]
    fn wrap_crossing_from_pisces_to_aries() {
        // 359° advancing 1°/day crosses 0° into Aries.
        let ingresses = scan(359.0, 1.0, 2460000.5, 2460000.5 - 5.0, 2460000.5 + 5.0);
        assert_eq!(ingresses.len(), 1);
        let ingress = &ingresses[0];
        assert!(!ingress.retrograde);
        assert_eq!(ingress.sign, Sign::Ari.code());
        assert_eq!(ingress.sign_num, 0);
        assert_eq!(ingress.from_sign, Sign::Pis.code());
        assert_eq!(ingress.from_sign_num, 11);
        assert_eq!(ingress.ecliptic_longitude, 0.0);
    }

    #[test]
    fn no_crossing_scans_nothing() {
        let stub = Linear::steady(10.0, 0.1, 2460000.5);
        let ingresses = scan_planet(&stub, SUN, 2460000.5, 2460000.5 + 30.0, true).unwrap();
        assert!(ingresses.is_empty());
    }

    #[test]
    fn inverted_range_scans_nothing() {
        let stub = Linear::steady(29.0, 1.0, 2460000.5);
        let ingresses = scan_planet(&stub, SUN, 2460001.5, 2460000.5, true).unwrap();
        assert!(ingresses.is_empty());
    }

    #[test]
    fn sun_cardinal_ingress_marks_season_in_tropical_scan() {
        // 89° advancing 1°/day crosses 90°: Cancer + june_solstice.
        let ingresses = scan(89.0, 1.0, 2460000.5, 2460000.5 - 5.0, 2460000.5 + 5.0);
        assert_eq!(ingresses.len(), 1);
        assert_eq!(ingresses[0].sign, Sign::Can.code());
        assert_eq!(ingresses[0].season_marker, Some(SeasonMarker::JuneSolstice));
    }

    #[test]
    fn season_marker_suppressed_outside_tropical_sun() {
        let stub = Linear::steady(89.0, 1.0, 2460000.5);
        // Sidereal scan: same boundary, no marker.
        let ingresses = scan_planet(&stub, SUN, 2460000.5 - 5.0, 2460000.5 + 5.0, false).unwrap();
        assert_eq!(ingresses.len(), 1);
        assert_eq!(ingresses[0].season_marker, None);
        // Non-Sun body in a tropical scan: no marker either.
        let mercury = INGRESS_PLANETS[1];
        let ingresses =
            scan_planet(&stub, mercury, 2460000.5 - 5.0, 2460000.5 + 5.0, true).unwrap();
        assert_eq!(ingresses.len(), 1);
        assert_eq!(ingresses[0].planet, "Mercury");
        assert_eq!(ingresses[0].season_marker, None);
    }

    #[test]
    fn fast_body_multi_boundary_interval_resolves_each() {
        // 100°/day over a 3-day (Sun) step: ten boundaries, each reported.
        let ingresses = scan(0.0, 100.0, 2460000.5, 2460000.5, 2460000.5 + 3.0);
        assert_eq!(ingresses.len(), 10);
        let mut prev = 2460000.5;
        for ingress in &ingresses {
            assert!(ingress.julian_day > prev);
            assert!(!ingress.retrograde);
            prev = ingress.julian_day;
        }
        assert_eq!(ingresses[0].sign_num, 1);
        assert_eq!(ingresses[9].sign_num, 10);
    }

    /// Excursion stub: steady drift plus a triangular spike that crosses a
    /// boundary and returns within one sampling step.
    struct Excursion {
        spike_center: f64,
        spike_half_width: f64,
        spike_height: f64,
    }

    impl IngressEphemeris for Excursion {
        fn longitude(&self, julian_day: f64, _body: IngressBody) -> Result<f64> {
            let distance = (julian_day - self.spike_center).abs();
            let spike = if distance < self.spike_half_width {
                self.spike_height * (1.0 - distance / self.spike_half_width)
            } else {
                0.0
            };
            Ok(29.5 + spike)
        }
    }

    #[test]
    fn hidden_there_and_back_excursion_reports_both_crossings() {
        // Endpoints sit at 29.5° (Aries) while the midpoint spikes 2° past
        // 30° into Taurus: forward + retrograde re-crossing in one step.
        let stub = Excursion {
            spike_center: 2460001.5,
            spike_half_width: 0.5,
            spike_height: 2.0,
        };
        let ingresses = scan_planet(&stub, SUN, 2460000.5, 2460003.0, true).unwrap();
        assert_eq!(ingresses.len(), 2);
        assert!(!ingresses[0].retrograde);
        assert_eq!(ingresses[0].sign, Sign::Tau.code());
        assert!(ingresses[1].retrograde);
        assert_eq!(ingresses[1].sign, Sign::Ari.code());
        assert!(ingresses[1].julian_day > ingresses[0].julian_day);
    }

    #[test]
    fn mid_scan_failure_carries_scan_template() {
        let stub = Linear {
            lon0: 29.0,
            rate: 1.0,
            epoch: 2460000.5,
            fail: true,
        };
        let err = scan_planet(&stub, SUN, 2460000.5, 2460001.5, true).unwrap_err();
        let text = err.to_string();
        assert!(text.starts_with("Sign ingress search failed at JD 2460000.50000: "));
        assert!(text.ends_with("narrow the date range."));
    }

    #[test]
    fn unknown_planets_text_lists_sorted_names_and_valid_set() {
        let err = resolve_planets(Some(&["Mars", "Pluto2", "Sun", "Moon", "Pluto2"])).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Unknown planets: Pluto2. Valid: Sun, Mercury, Venus, Mars, Jupiter, Saturn, Uranus, Neptune, Pluto, Moon"
        );
    }

    #[test]
    fn duplicate_planets_deduped_in_order() {
        assert_eq!(
            resolve_planets(Some(&["Mars", "Mars", "Venus"])).unwrap(),
            vec![INGRESS_PLANETS[3], INGRESS_PLANETS[2]]
        );
    }

    #[test]
    fn default_set_is_nine_without_moon() {
        let bodies = resolve_planets(None).unwrap();
        assert_eq!(bodies.len(), 9);
        assert!(!bodies.contains(&MOON));
        assert_eq!(ingress_body("Moon"), Some(MOON));
        assert_eq!(ingress_body("Chiron"), None);
    }

    #[test]
    fn per_planet_steps_match_source_table() {
        assert_eq!(step_days_for("Moon"), 0.5);
        assert_eq!(step_days_for("Sun"), 3.0);
        assert_eq!(step_days_for("Mercury"), 0.5);
        assert_eq!(step_days_for("Venus"), 1.0);
        assert_eq!(step_days_for("Mars"), 2.0);
        assert_eq!(step_days_for("Jupiter"), 4.0);
        assert_eq!(step_days_for("Saturn"), 5.0);
        assert_eq!(step_days_for("Uranus"), 7.0);
        assert_eq!(step_days_for("Neptune"), 7.0);
        assert_eq!(step_days_for("Pluto"), 7.0);
    }

    #[test]
    fn range_guards_use_source_texts() {
        assert_eq!(
            validate_julian_bounds(f64::NAN, 2460000.5)
                .unwrap_err()
                .to_string(),
            "start_jd must be a finite number"
        );
        // Default set includes Mercury (0.5-day step): 1.5M days exceeds it.
        assert_eq!(
            ensure_scannable(0.0, 1_500_000.0, &INGRESS_PLANETS)
                .unwrap_err()
                .to_string(),
            "Date range too large to scan at the current resolution (> 2000000 samples). Narrow the date range."
        );
        // Pluto-only scan admits the same range (7-day step: ~214k samples).
        assert!(ensure_scannable(0.0, 1_500_000.0, &[INGRESS_PLANETS[8]]).is_ok());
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
            "sidereal_mode='USER' requires custom ayanamsha parameters, which SignIngressFactory does not accept."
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
            fn engine(&self) -> EngineId {
                EngineId::Swiss
            }
            fn position(&self, _: &PositionRequest) -> Result<EclipticPosition> {
                panic!("must fail before any lookup")
            }
        }
        let err = SignIngressFactory::from_iso_range(
            &Unused,
            "not-a-date",
            "2026-02-01",
            None,
            ZodiacType::Tropical,
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(err.starts_with(
            "Invalid ISO date/datetime for ingress range (start_date='not-a-date', end_date='2026-02-01'): "
        ));
    }

    #[test]
    fn date_only_end_widens_through_end_of_day() {
        // An ingress at noon Jan 2 is inside the date-only range but past a
        // midnight datetime end.
        let noon_jd = bound_to_julian_day(
            &parse_iso_bound("2026-01-02T12:00:00")
                .unwrap()
                .naive_utc()
                .unwrap(),
            false,
        );
        let date_end = bound_to_julian_day(
            &parse_iso_bound("2026-01-02").unwrap().naive_utc().unwrap(),
            true,
        );
        let midnight_end = bound_to_julian_day(
            &parse_iso_bound("2026-01-02").unwrap().naive_utc().unwrap(),
            false,
        );
        assert!(midnight_end < noon_jd && noon_jd < date_end);
    }

    fn ingress_at(julian_day: f64, from: i32, to: i32, retrograde: bool) -> Ingress {
        build_ingress(
            &Linear::steady(0.0, 0.0, 0.0),
            IngressBoundary {
                name: "Sun",
                julian_day,
                from_sign_num: from,
                to_sign_num: to,
                retrograde,
                longitude: (to * 30) as f64,
                tropical: true,
            },
        )
        .unwrap()
    }

    #[test]
    fn fold_hands_over_stays_with_clip_flags() {
        // Aries at start, ingress to Taurus at 10, to Gemini at 20, range
        // ends at 30: three contiguous stays, clipped at both range edges.
        let periods = fold_sign_periods(
            &Linear::steady(0.0, 0.0, 0.0),
            "Sun",
            0,
            &[ingress_at(10.0, 0, 1, false), ingress_at(20.0, 1, 2, false)],
            0.0,
            30.0,
        )
        .unwrap();
        assert_eq!(periods.len(), 3);
        assert_eq!((periods[0].start_jd, periods[0].end_jd), (0.0, 10.0));
        assert_eq!(periods[0].sign, Sign::Ari.code());
        assert!(periods[0].start_clipped && !periods[0].end_clipped);
        assert_eq!((periods[1].start_jd, periods[1].end_jd), (10.0, 20.0));
        assert_eq!(periods[1].sign, Sign::Tau.code());
        assert!(!periods[1].start_clipped && !periods[1].end_clipped);
        assert_eq!((periods[2].start_jd, periods[2].end_jd), (20.0, 30.0));
        assert_eq!(periods[2].sign, Sign::Gem.code());
        assert!(!periods[2].start_clipped && periods[2].end_clipped);
        assert_eq!(periods[1].start, jd_to_iso_utc(10.0).unwrap());
    }

    #[test]
    fn fold_ingress_on_start_opens_unclipped() {
        // An ingress within the solver resolution of the range start IS the
        // bound: the entered sign opens the range, unclipped.
        let tol = EDGE_TOL_DAYS / 2.0;
        let periods = fold_sign_periods(
            &Linear::steady(0.0, 0.0, 0.0),
            "Sun",
            0,
            &[ingress_at(5.0 + tol, 0, 1, false)],
            5.0,
            30.0,
        )
        .unwrap();
        assert_eq!(periods.len(), 1);
        assert_eq!(periods[0].sign, Sign::Tau.code());
        assert_eq!(periods[0].start_jd, 5.0);
        assert!(!periods[0].start_clipped);
    }

    #[test]
    fn fold_ingress_on_end_closes_unclipped() {
        // An ingress within the solver resolution of the range end closes
        // the current stay there, unclipped; the entered sign belongs to
        // the next range.
        let tol = EDGE_TOL_DAYS / 2.0;
        let periods = fold_sign_periods(
            &Linear::steady(0.0, 0.0, 0.0),
            "Sun",
            0,
            &[ingress_at(30.0 - tol, 0, 1, false)],
            0.0,
            30.0,
        )
        .unwrap();
        assert_eq!(periods.len(), 1);
        assert_eq!(periods[0].sign, Sign::Ari.code());
        assert_eq!(periods[0].end_jd, 30.0);
        assert!(!periods[0].end_clipped);
    }

    #[test]
    fn fold_near_edge_ingress_stays_a_real_boundary() {
        // Half a second inside the range is a real boundary: a hair-thin
        // stay is emitted, exactly like the source.
        let half_second = 0.5 / 86_400.0;
        let periods = fold_sign_periods(
            &Linear::steady(0.0, 0.0, 0.0),
            "Sun",
            0,
            &[ingress_at(5.0 + half_second, 0, 1, false)],
            5.0,
            30.0,
        )
        .unwrap();
        assert_eq!(periods.len(), 2);
        assert_eq!(
            (periods[0].start_jd, periods[0].end_jd),
            (5.0, 5.0 + half_second)
        );
        assert!(periods[0].start_clipped && !periods[0].end_clipped);
    }

    #[test]
    fn edge_sliver_ingress_decides_open_sign() {
        // Crossing 0.01 s before the range start: inside the edge sliver, so
        // the fold treats it as sitting on the bound — the entered sign
        // opens the range, unclipped.
        let crossing = 2460000.5 - 0.01 / 86_400.0;
        let stub = Linear::steady(29.5, 1.0, crossing - 0.5);
        let start = 2460000.5;
        let end = start + 9.0;
        let mut ingresses = scan_planet(&stub, SUN, start, end, true).unwrap();
        assert!(ingresses.is_empty());
        ingresses.extend(scan_edges(&stub, SUN, start, end, true, &ingresses).unwrap());
        assert_eq!(ingresses.len(), 1);
        let periods = fold_sign_periods(
            &Linear::steady(0.0, 0.0, 0.0),
            "Sun",
            0,
            &ingresses,
            start,
            end,
        )
        .unwrap();
        assert_eq!(periods.len(), 1);
        assert_eq!(periods[0].sign, Sign::Tau.code());
        assert!(!periods[0].start_clipped);
    }

    #[test]
    fn far_outside_sliver_is_invisible() {
        // Crossing 10 s before the range start: beyond the sliver, so no
        // edge ingress and the stay opens clipped in the crossed sign...
        // (the snapshot already reads the entered sign).
        let crossing = 2460000.5 - 10.0 / 86_400.0;
        let stub = Linear::steady(29.5, 1.0, crossing - 0.5);
        let start = 2460000.5;
        let end = start + 9.0;
        let mut ingresses = scan_planet(&stub, SUN, start, end, true).unwrap();
        ingresses.extend(scan_edges(&stub, SUN, start, end, true, &ingresses).unwrap());
        assert!(ingresses.is_empty());
        let sign0 = sign_index(stub.longitude(start, SUN).unwrap());
        assert_eq!(sign0, 1);
        let periods = fold_sign_periods(
            &Linear::steady(0.0, 0.0, 0.0),
            "Sun",
            sign0,
            &ingresses,
            start,
            end,
        )
        .unwrap();
        assert_eq!(periods.len(), 1);
        assert!(periods[0].start_clipped);
    }

    #[test]
    fn ang_diff_matches_source_wrap_edges() {
        assert_eq!(ang_diff(10.0, 350.0), 20.0);
        assert_eq!(ang_diff(350.0, 10.0), -20.0);
        assert_eq!(ang_diff(0.0, 180.0), -180.0);
    }

    #[test]
    fn bce_jd_formats_with_extended_year() {
        assert!(jd_to_iso_utc(1720000.5).unwrap().starts_with('-'));
    }
}

/// Stored-model admission uses only owned metadata and the existing scalar
/// reader. Calendar-only consumers never request a longitude or backend.
#[cfg(test)]
mod stored_result_admission {
    use super::{
        Ingress, IngressBody, IngressBoundary, IngressEphemeris, SeasonMarker,
        SignIngressesCollection, SignPeriod, SignPeriodsCollection, build_ingress,
        fold_sign_periods,
    };
    use serde_json::{Value, json};

    fn ingress() -> Value {
        json!({"planet":"00031","julian_day":1.25,"iso_utc":"00012","sign":"Tau","sign_num":1,"from_sign":"Ari","from_sign_num":0,"retrograde":true,"ecliptic_longitude":30.5})
    }

    fn period() -> Value {
        json!({"planet":"00031","sign":"Tau","sign_num":1,"start_jd":1.25,"end_jd":2.5,"start":"00012","end":"00013","start_clipped":true,"end_clipped":false})
    }

    #[test]
    fn stored_ingress_scalars_are_admitted_directly_and_in_collections() {
        let expected: Ingress = serde_json::from_value(ingress()).unwrap();
        for (field, raw) in [
            ("julian_day", json!(" \t1.25\n")),
            ("ecliptic_longitude", json!("3_0.5e0")),
            ("sign_num", json!("1.0")),
            ("sign_num", json!(1.0)),
            ("from_sign_num", json!("0")),
            ("retrograde", json!("TrUe")),
            ("retrograde", json!(1)),
        ] {
            let mut supplied = ingress();
            supplied[field] = raw;
            let direct: Ingress = serde_json::from_value(supplied.clone()).unwrap();
            assert_eq!(direct, expected, "{field}");
            assert_eq!(direct.planet, "00031");
            assert_eq!(direct.iso_utc, "00012");
            let nested: SignIngressesCollection = serde_json::from_value(
                json!({"start_jd":"0.0","end_jd":"3e0","ingresses":[supplied]}),
            )
            .unwrap();
            assert_eq!((nested.start_jd, nested.end_jd), (0.0, 3.0));
            assert_eq!(nested.ingresses, vec![expected.clone()]);
        }
        let mut supplied = ingress();
        for field in [
            "julian_day",
            "ecliptic_longitude",
            "sign_num",
            "from_sign_num",
        ] {
            supplied[field] = json!(true);
        }
        let actual: Ingress = serde_json::from_value(supplied).unwrap();
        let actual = serde_json::to_value(actual).unwrap();
        for field in ["julian_day", "ecliptic_longitude"] {
            assert_eq!(actual[field], json!(1.0));
        }
        for field in ["sign_num", "from_sign_num"] {
            assert_eq!(actual[field], json!(1));
        }
    }

    #[test]
    fn stored_sign_period_scalars_and_collection_bounds_share_admission() {
        let expected: SignPeriod = serde_json::from_value(period()).unwrap();
        for (field, raw) in [
            ("sign_num", json!("1.0")),
            ("start_jd", json!("1.25")),
            ("end_jd", json!("2.5e0")),
            ("start_clipped", json!("TrUe")),
            ("start_clipped", json!(1)),
            ("end_clipped", json!("off")),
            ("end_clipped", json!(0)),
        ] {
            let mut supplied = period();
            supplied[field] = raw;
            let direct: SignPeriod = serde_json::from_value(supplied.clone()).unwrap();
            assert_eq!(direct, expected, "{field}");
            let nested: SignPeriodsCollection = serde_json::from_value(
                json!({"start_jd":"0.0","end_jd":"3e0","periods":[supplied]}),
            )
            .unwrap();
            assert_eq!((nested.start_jd, nested.end_jd), (0.0, 3.0));
            assert_eq!(nested.periods, vec![expected.clone()]);
        }
        let mut supplied = period();
        supplied["start_jd"] = json!(true);
        supplied["end_jd"] = json!(false);
        let actual: SignPeriod = serde_json::from_value(supplied).unwrap();
        assert_eq!((actual.start_jd, actual.end_jd), (1.0, 0.0));
    }

    #[test]
    fn stored_ingress_labels_and_ordinals_are_unrestricted_metadata() {
        for value in [i64::MIN, -1, 300, i64::MAX] {
            for raw in [json!(value), json!(value.to_string())] {
                let mut supplied = ingress();
                supplied["sign"] = json!("owned entered");
                supplied["from_sign"] = json!("00032");
                supplied["sign_num"] = raw.clone();
                supplied["from_sign_num"] = raw.clone();
                let direct: Ingress = serde_json::from_value(supplied.clone()).unwrap();
                let encoded = serde_json::to_value(&direct).unwrap();
                assert_eq!(encoded["planet"], json!("00031"));
                assert_eq!(encoded["sign"], json!("owned entered"));
                assert_eq!(encoded["from_sign"], json!("00032"));
                assert_eq!(encoded["sign_num"], json!(value));
                assert_eq!(encoded["from_sign_num"], json!(value));
                let nested: SignIngressesCollection =
                    serde_json::from_value(json!({"start_jd":0,"end_jd":3,"ingresses":[supplied]}))
                        .unwrap();
                assert_eq!(nested.ingresses, vec![direct]);
                let mut supplied = period();
                supplied["sign"] = json!("owned stay");
                supplied["sign_num"] = raw;
                let direct: SignPeriod = serde_json::from_value(supplied.clone()).unwrap();
                let encoded = serde_json::to_value(&direct).unwrap();
                assert_eq!(encoded["sign"], json!("owned stay"));
                assert_eq!(encoded["sign_num"], json!(value));
                let nested: SignPeriodsCollection =
                    serde_json::from_value(json!({"start_jd":0,"end_jd":3,"periods":[supplied]}))
                        .unwrap();
                assert_eq!(nested.periods, vec![direct]);
            }
        }
    }

    #[test]
    fn stored_ingress_models_keep_required_null_literal_and_invalid_boundaries() {
        for (original, is_ingress) in [(ingress(), true), (period(), false)] {
            for field in original.as_object().unwrap().keys() {
                let mut missing = original.clone();
                missing.as_object_mut().unwrap().remove(field);
                let mut null = original.clone();
                null[field] = Value::Null;
                for supplied in [missing, null] {
                    if is_ingress {
                        assert!(
                            serde_json::from_value::<Ingress>(supplied).is_err(),
                            "{field}"
                        );
                    } else {
                        assert!(
                            serde_json::from_value::<SignPeriod>(supplied).is_err(),
                            "{field}"
                        );
                    }
                }
            }
        }
        let original: Ingress = serde_json::from_value(ingress()).unwrap();
        assert_eq!(original.season_marker, None);
        let mut null = ingress();
        null["season_marker"] = Value::Null;
        assert_eq!(serde_json::from_value::<Ingress>(null).unwrap(), original);
        for marker in [
            SeasonMarker::MarchEquinox,
            SeasonMarker::JuneSolstice,
            SeasonMarker::SeptemberEquinox,
            SeasonMarker::DecemberSolstice,
        ] {
            let mut supplied = ingress();
            supplied["season_marker"] = json!(marker.name());
            assert_eq!(
                serde_json::from_value::<Ingress>(supplied)
                    .unwrap()
                    .season_marker,
                Some(marker)
            );
        }
        for (field, raw) in [
            ("julian_day", json!("not-day")),
            ("ecliptic_longitude", json!("NaN")),
            ("sign_num", json!("1.5")),
            ("from_sign_num", json!("1e0")),
            ("sign_num", json!("9223372036854775808")),
            ("from_sign_num", json!("-9223372036854775809")),
            ("sign_num", json!(u64::MAX)),
            ("retrograde", json!("maybe")),
            ("retrograde", json!(2)),
            ("sign", json!(31)),
            ("from_sign", json!(31)),
            ("planet", json!(31)),
            ("season_marker", json!("spring")),
        ] {
            let mut supplied = ingress();
            supplied[field] = raw;
            assert!(
                serde_json::from_value::<Ingress>(supplied.clone()).is_err(),
                "{field}"
            );
            assert!(
                serde_json::from_value::<SignIngressesCollection>(
                    json!({"start_jd":0,"end_jd":3,"ingresses":[supplied]})
                )
                .is_err(),
                "nested {field}"
            );
        }
        for (field, raw) in [
            ("start_jd", json!("not-day")),
            ("end_jd", json!("NaN")),
            ("sign_num", json!("1.5")),
            ("sign_num", json!(u64::MAX)),
            ("start_clipped", json!("maybe")),
            ("end_clipped", json!(2)),
            ("sign", json!(31)),
        ] {
            let mut supplied = period();
            supplied[field] = raw;
            assert!(
                serde_json::from_value::<SignPeriod>(supplied.clone()).is_err(),
                "{field}"
            );
            assert!(
                serde_json::from_value::<SignPeriodsCollection>(
                    json!({"start_jd":0,"end_jd":3,"periods":[supplied]})
                )
                .is_err(),
                "nested {field}"
            );
        }
        for is_ingress in [true, false] {
            let key = if is_ingress { "ingresses" } else { "periods" };
            let mut original = json!({"start_jd":0,"end_jd":3});
            original[key] = json!([]);
            for field in ["start_jd", "end_jd", key] {
                let mut missing = original.clone();
                missing.as_object_mut().unwrap().remove(field);
                let mut null = original.clone();
                null[field] = Value::Null;
                for supplied in [missing, null] {
                    if is_ingress {
                        assert!(
                            serde_json::from_value::<SignIngressesCollection>(supplied).is_err()
                        );
                    } else {
                        assert!(serde_json::from_value::<SignPeriodsCollection>(supplied).is_err());
                    }
                }
            }
        }
        let mut first = ingress();
        first["julian_day"] = json!(9.0);
        let second = ingress();
        let stored: SignIngressesCollection =
            serde_json::from_value(json!({"start_jd":10,"end_jd":1,"ingresses":[first,second]}))
                .unwrap();
        assert_eq!(
            stored
                .ingresses
                .iter()
                .map(|i| i.julian_day)
                .collect::<Vec<_>>(),
            [9.0, 1.25]
        );
        let stored: SignPeriodsCollection =
            serde_json::from_value(json!({"start_jd":10,"end_jd":1,"periods":[]})).unwrap();
        assert!(stored.periods.is_empty());
        assert_eq!((stored.start_jd, stored.end_jd), (10.0, 1.0));
    }

    /// Only calendar projection is available; no numerical backend is consulted.
    struct CalendarOnly;
    impl IngressEphemeris for CalendarOnly {
        fn longitude(&self, _: f64, _: IngressBody) -> crate::foundation::error::Result<f64> {
            panic!("stored metadata does not request longitude")
        }
        fn iso_utc(&self, day: f64) -> crate::foundation::error::Result<String> {
            Ok(format!("owned-{day}"))
        }
    }

    #[test]
    fn native_ingress_projection_and_period_fold_keep_calculated_sign_domains() {
        let built = build_ingress(
            &CalendarOnly,
            IngressBoundary {
                name: "Sun",
                julian_day: 1.25,
                from_sign_num: 0,
                to_sign_num: 1,
                retrograde: false,
                longitude: 30.0,
                tropical: true,
            },
        )
        .unwrap();
        let encoded = serde_json::to_value(built).unwrap();
        assert_eq!(encoded["sign"], json!("Tau"));
        assert_eq!(encoded["from_sign"], json!("Ari"));
        assert_eq!(encoded["sign_num"], json!(1));
        assert_eq!(encoded["from_sign_num"], json!(0));
        assert_eq!(encoded["iso_utc"], json!("owned-1.25"));
        assert_eq!(encoded["season_marker"], Value::Null);
        for ordinal in [i64::MIN, -1, 300, i64::MAX] {
            let mut supplied = ingress();
            supplied["sign_num"] = json!(ordinal);
            supplied["sign"] = json!("free stored label");
            let stored: Ingress = serde_json::from_value(supplied).unwrap();
            let periods =
                fold_sign_periods(&CalendarOnly, "00031", 0, &[stored], 0.0, 3.0).unwrap();
            assert_eq!(periods.len(), 2);
            let normalized = ordinal.rem_euclid(12);
            let encoded = serde_json::to_value(&periods[1]).unwrap();
            assert_eq!(encoded["sign_num"], json!(normalized));
            assert_eq!(
                encoded["sign"],
                json!(super::Sign::ORDERED[normalized as usize].code())
            );
            assert_eq!(encoded["start"], json!("owned-1.25"));
            assert_eq!(encoded["end"], json!("owned-3"));
            assert!(!periods[1].start_clipped && periods[1].end_clipped);
        }
    }
}

#[cfg(test)]
mod typed_iso_admission {
    use super::*;
    use crate::backend::{EclipticPosition, EngineId, EphemerisSource, PrecisionClass};
    use std::cell::Cell;

    /// Constant synthetic longitude, independent of any engine or data file.
    #[derive(Default)]
    struct FixedPositions(Cell<usize>);
    impl PositionService for FixedPositions {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }
        fn position(&self, _: &PositionRequest) -> Result<EclipticPosition> {
            self.0.set(self.0.get() + 1);
            Ok(EclipticPosition {
                longitude: 15.0,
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

    /// Consume each public typed ISO entry through its real scan/fold adapter.
    fn collections(
        positions: &FixedPositions,
        start: &str,
        end: &str,
    ) -> (SignIngressesCollection, SignPeriodsCollection) {
        (
            SignIngressFactory::from_iso_range(
                positions,
                start,
                end,
                Some(&["Sun"]),
                ZodiacType::Tropical,
                None,
            )
            .unwrap(),
            SignIngressFactory::sign_periods_from_iso_range(
                positions,
                start,
                end,
                Some(&["Sun"]),
                ZodiacType::Tropical,
                None,
            )
            .unwrap(),
        )
    }

    #[test]
    fn public_typed_iso_entries_reuse_week_basic_fraction_and_unicode_civil_shapes() {
        let positions = FixedPositions::default();
        for (supplied, canonical) in [
            ("2023-W24-4", "2023-06-15T00:00:00"),
            ("20230615T143000", "2023-06-15T14:30:00"),
            ("2023-06-15@14:30:00", "2023-06-15T14:30:00"),
            ("2023W244🌓143000,1234567", "2023-06-15T14:30:00.123456"),
            (
                "2023-06-15 00:30:12.123456+01:30",
                "2023-06-14T23:00:12.123456",
            ),
        ] {
            let actual = collections(&positions, supplied, "2023-06-16T00:00:00");
            let expected = collections(&positions, canonical, "2023-06-16T00:00:00");
            assert_eq!(actual, expected, "{supplied}");
            assert!(actual.0.ingresses.is_empty());
            assert_eq!(actual.1.periods.len(), 1);
            assert_eq!(actual.1.periods[0].planet, "Sun");
        }
        assert!(positions.0.get() > 0);
    }

    #[test]
    fn public_typed_iso_week_end_dates_widen_after_utc_preparation() {
        let positions = FixedPositions::default();
        let actual = collections(&positions, "2021-01-02T00:00:00", "2020-W53-7");
        let expected = collections(&positions, "2021-01-02T00:00:00", "2021-01-03");
        let midnight = collections(&positions, "2021-01-02T00:00:00", "2021-01-03T00:00:00");
        assert_eq!(actual, expected);
        assert!(actual.0.end_jd > midnight.0.end_jd);
        assert!(actual.1.end_jd > midnight.1.end_jd);
        assert_eq!(actual.1.periods.len(), 1);
        assert!(actual.1.periods[0].start_clipped && actual.1.periods[0].end_clipped);
        assert!(positions.0.get() > 0);
    }

    #[test]
    fn public_typed_iso_errors_keep_parser_wrapper_and_utc_capacity_stage() {
        let positions = FixedPositions::default();
        for raw in [
            "2021-W53-1",
            "2023-06-15🌓🌓14:30:12",
            "2023-01-01T00:00:60",
            "2023-06-15T14:30:00z",
        ] {
            for periods in [false, true] {
                let error = if periods {
                    SignIngressFactory::sign_periods_from_iso_range(
                        &positions,
                        raw,
                        "2023-06-16",
                        Some(&["Sun"]),
                        ZodiacType::Tropical,
                        None,
                    )
                    .unwrap_err()
                } else {
                    SignIngressFactory::from_iso_range(
                        &positions,
                        raw,
                        "2023-06-16",
                        Some(&["Sun"]),
                        ZodiacType::Tropical,
                        None,
                    )
                    .unwrap_err()
                };
                assert!(error.to_string().starts_with(&format!(
                    "Invalid ISO date/datetime for ingress range (start_date='{raw}', end_date='2023-06-16'): "
                )));
            }
        }
        for periods in [false, true] {
            let error = if periods {
                SignIngressFactory::sign_periods_from_iso_range(
                    &positions,
                    "0001-01-01T00:00:00+01:00",
                    "bad",
                    Some(&["Sun"]),
                    ZodiacType::Tropical,
                    None,
                )
                .unwrap_err()
            } else {
                SignIngressFactory::from_iso_range(
                    &positions,
                    "0001-01-01T00:00:00+01:00",
                    "bad",
                    Some(&["Sun"]),
                    ZodiacType::Tropical,
                    None,
                )
                .unwrap_err()
            };
            assert!(
                matches!(error, KerykeionError::InvalidDateTime(ref detail) if detail == "date value out of range")
            );
        }
        assert_eq!(positions.0.get(), 0);
    }
}
