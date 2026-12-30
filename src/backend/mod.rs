//! Backend-neutral ephemeris contracts.
//!
//! Source: `kerykeion.ephemeris_backend.backend` at the pin (session/flag
//! semantics, polar fallback, data-path policy). See
//! `docs/backend-contract.md` ("Types and dependency direction", "Data and
//! reproducibility") for the workspace adapter contract: that file lives
//! here, not at the pinned source (the pin carries no such document).
//!
//! The root crate owns these request/result types and the small capability
//! traits. External adapters depend on the root, never
//! the reverse. Vendor flag bits, body numbers and error types must not leak
//! past the adapter boundary: every result reports the *actual* source,
//! frame and configuration it was computed with.
//!
//! Units and conventions (all results):
//! * angles in decimal degrees, normalized to `[0, 360)` where circular;
//! * ecliptic longitude/latitude/distance in degrees/degrees/AU;
//! * speeds in degrees/day (AU/day for distances);
//! * every request Julian Day is UT; the UT→TT shift behind planetocentric
//!   reads is adapter-internal and no request field carries TT;
//! * geographic longitude east-positive, latitude north-positive, altitude
//!   in meters.

pub mod adapter;

use crate::backend::diagnostics::{CoverageService, TraceService};
use crate::configuration::settings::BodyId;
use crate::foundation::enums::ZodiacType;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::{NutationObliquity, PolarHouseFallback};
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::{HouseSystem, Perspective, SiderealMode};

// ---------------------------------------------------------------------------
// Engine identity and provenance
// ---------------------------------------------------------------------------

/// Which ephemeris engine answered a calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EngineId {
    /// Reserved identity for an external file or analytical provider.
    Swiss,
    /// Native LibEphemeris calculations from LEB files, SPK kernels or JPL requests.
    LibEphemeris,
    /// Stable provenance label supplied by a separately compiled adapter.
    External(&'static str),
}

impl EngineId {
    /// Stable identifier string for logs and comparisons.
    pub fn as_str(self) -> &'static str {
        match self {
            EngineId::Swiss => "swiss",
            EngineId::LibEphemeris => "libephemeris",
            EngineId::External(label) => label,
        }
    }
}

/// Which tabulated source served a position, as reported by the backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
pub enum EphemerisSource {
    /// Analytical series requiring no data files.
    Analytical,
    /// Compressed ephemeris files (`.se1`).
    SwissFiles,
    /// JPL Development Ephemeris file.
    Jpl,
    /// Precomputed binary (LEB) ephemeris.
    Leb,
    /// SPK kernel.
    Spk,
    /// Integrated/fallback model, or a native source unavailable/unclassified
    /// from actual returned flags. This label does not certify data support.
    Other,
}

/// Machine-readable source class shared by every traced quantity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
pub enum PrecisionClass {
    /// Interpolated from a stored ephemeris file.
    Ephemeris,
    /// Closed-form analytical series.
    Analytical,
    /// Live numerical integration or other numerical model.
    NumericalModel,
    /// Approximate (Keplerian elements, ...).
    Approximate,
    /// Mixed primaries (derived points only).
    Mixed,
    /// Geometrically derived from traced primaries (antipodes, Lots).
    Derived,
}

impl PrecisionClass {
    /// Stable label used on the public model.
    pub fn as_str(self) -> &'static str {
        match self {
            PrecisionClass::Ephemeris => "ephemeris",
            PrecisionClass::Analytical => "analytical",
            PrecisionClass::NumericalModel => "numerical-model",
            PrecisionClass::Approximate => "approximate",
            PrecisionClass::Mixed => "mixed",
            PrecisionClass::Derived => "Derived",
        }
    }
}

// ---------------------------------------------------------------------------
// Positions
// ---------------------------------------------------------------------------

/// Complete ecliptic position with speeds, both frames.
///
/// `calc_ut`-equivalent output: `longitude/latitude/distance` in the
/// chart's zodiac (tropical or sidereal per the request) plus the
/// equatorial declination from a tropical equatorial evaluation. Speeds are
/// daily motions; `longitude_speed < 0` means retrograde.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct EclipticPosition {
    /// Ecliptic longitude in the requested zodiac, degrees [0, 360).
    pub longitude: f64,
    /// Ecliptic latitude, degrees north (+)/south (−).
    pub latitude: f64,
    /// Distance in AU.
    pub distance: f64,
    /// Longitude speed, degrees/day.
    pub longitude_speed: f64,
    /// Latitude speed, degrees/day.
    pub latitude_speed: f64,
    /// Distance speed, AU/day.
    pub distance_speed: f64,
    /// Declination from the equatorial evaluation, degrees.
    pub declination: f64,
    /// Source that actually served this position.
    pub source: EphemerisSource,
    /// Source class for the public model.
    pub precision_class: PrecisionClass,
    /// Whether the requested source is what served (false on fallback).
    pub source_is_requested: bool,
}

/// A position request carrying its complete configuration.
///
/// No process-global state is involved: the adapter builds an explicitly
/// configured engine (or per-call override) from this request.
#[derive(Debug, Clone, PartialEq)]
pub struct PositionRequest {
    /// Julian Day (UT).
    pub julian_day: f64,
    /// Native body identifier in the adapter's engine.
    pub body: BodyId,
    /// Point name (for warnings and provenance).
    pub point: AstrologicalPoint,
    /// Zodiac of the output longitudes.
    pub zodiac: ZodiacType,
    /// Sidereal mode (sidereal charts; `USER` carries epoch parameters).
    pub sidereal: Option<SiderealMode>,
    /// Reference epoch (JD) of a `USER` ayanamsa definition.
    pub custom_ayanamsa_t0: Option<f64>,
    /// Ayanamsa value (degrees) at a `USER` reference epoch.
    pub custom_ayanamsa_ayan_t0: Option<f64>,
    /// Observation center / corrections.
    pub perspective: Perspective,
    /// Observer longitude/latitude/altitude-m (topocentric charts).
    pub observer: Option<(f64, f64, f64)>,
    /// Planetocentric center body id, when applicable.
    pub planetocentric_center: Option<BodyId>,
}

/// Proof that no omitted read of a search over a range could be noticed.
///
/// Only a native backend creates one, for a range in which it guarantees that:
///
/// - the apparent geocentric positions of the Sun, the Moon and the planets come
///   from published data, whose motion was measured;
/// - every read succeeds, and repeating it gives the same answer;
/// - nothing records the reads.
///
/// A service that forwards the proof of another one declares that it adds no
/// failure, position, geometry or record of its own. Any other wrapper must keep
/// the default `None`. With a proof, a failed read is an unexpected device
/// error: the search returns it at once and never repeats the read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContinuousMotion {
    range: [f64; 2],
}

impl ContinuousMotion {
    /// Declare the guarantees above over `range`, in Julian days (UT).
    #[cfg(any(feature = "libephemeris", test))]
    pub(crate) const fn over(range: [f64; 2]) -> Self {
        Self { range }
    }

    /// Proved Julian days (UT), first and last.
    pub(crate) const fn range(self) -> [f64; 2] {
        self.range
    }
}

/// Capability: ecliptic positions with speeds and both frames.
pub trait PositionService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Proof that a search over `range` may skip reads; see [`ContinuousMotion`].
    ///
    /// `complete_reads` is about how many positions the search reads without the
    /// proof. A service may decline when obtaining it would cost more. Defaults
    /// to `None`, which keeps the complete call sequence.
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<ContinuousMotion> {
        let _ = (range, complete_reads);
        None
    }

    /// Position for `request`, or a classified error.
    ///
    /// Required-point failures must surface (never zeros); optional-point
    /// failures surface too — the factory decides between failing and
    /// recording a warning.
    fn position(&self, request: &PositionRequest) -> Result<EclipticPosition>;

    /// Compute a subject point using the same frame and units as [`Self::position`].
    ///
    /// # Errors
    ///
    /// Defaults to the direct position error. Backends may distinguish failed
    /// target calculations from unsupported requests for subject warnings.
    fn subject_position(&self, request: &PositionRequest) -> Result<EclipticPosition> {
        self.position(request)
    }

    /// Ecliptic longitude in degrees for the configured request.
    ///
    /// Search providers need no latitude, distance, speeds or equatorial frame.
    /// Backends may serve this projection directly; the default preserves the
    /// existing complete-position service and its original failures.
    fn ecliptic_longitude(&self, request: &PositionRequest) -> Result<f64> {
        self.position(request).map(|position| position.longitude)
    }

    /// Ecliptic longitude and its speed in degrees and degrees per day.
    ///
    /// This projection does not require an equatorial calculation. The default
    /// delegates to the complete-position service, preserving existing backend
    /// implementations, configuration and classified errors.
    fn ecliptic_longitude_speed(&self, request: &PositionRequest) -> Result<(f64, f64)> {
        self.position(request)
            .map(|position| (position.longitude, position.longitude_speed))
    }

    /// Speed of `request.body` at `julian_day + delta_days`, for station
    /// trend classification. `None` when unavailable (the station is then
    /// reported generic rather than guessed).
    fn speed_at(&self, request: &PositionRequest, delta_days: f64) -> Option<f64> {
        let _ = (request, delta_days);
        None
    }
}

// ---------------------------------------------------------------------------
// Houses
// ---------------------------------------------------------------------------

/// Polar-fallback strategy for house systems undefined inside the polar
/// circle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PolarStrategy {
    /// Recompute the cusps with a system defined at every latitude
    /// (Porphyry) at the real latitude; angles stay exact.
    SubstituteSystem,
    /// Retry the requested system just inside the polar limit; cusps and
    /// derived angles are approximate. Honest only where the output has no
    /// angles to protect (36-sector rings).
    ClampLatitude,
}

/// Everything one house call knows about the ring it produced.
///
/// Cusps and angles come out of the same ephemeris call, and that is the
/// only moment at which anything knows both: which house each angle opens
/// and which cusps coincide are recorded here instead of being re-derived
/// downstream.
#[derive(Debug, Clone, PartialEq)]
pub struct HouseRing {
    /// Twelve cusp longitudes in house order, degrees.
    pub cusps: [f64; 12],
    /// Twelve cusp speeds, degrees/day.
    pub cusp_speeds: [f64; 12],
    /// Ascendant longitude, degrees.
    pub ascendant: f64,
    /// Medium Coeli longitude, degrees.
    pub medium_coeli: f64,
    /// Ascendant speed, degrees/day.
    pub ascendant_speed: f64,
    /// Medium Coeli speed, degrees/day.
    pub medium_coeli_speed: f64,
    /// Vertex longitude, degrees (from the same ring geometry).
    pub vertex: f64,
    /// Which house each on-cusp angle opens (`"ascendant"` → house, ...).
    ///
    /// Decided numerically where cusps and angles leave the same call
    /// ([`crate::foundation::angles::angle_house_identities`]), never from a system
    /// table: the pin `HouseRing` comment states the same usual outcomes
    /// (all four under quadrant systems, Ascendant/Descendant under equal
    /// houses, MC/IC under meridian houses, none under whole sign, Vehlow
    /// or Morinus).
    pub angle_houses: Vec<(String, crate::foundation::enums::HouseName)>,
    /// One-based house numbers sharing a longitude (empty ordinarily).
    pub coincident_cusps: Vec<Vec<u8>>,
    /// Substitution record, when the requested system was undefined here.
    pub polar_fallback: Option<PolarHouseFallback>,
    /// Identifier of the system the cusps were really computed with.
    pub effective_system: HouseSystem,
    /// Human-readable name of the effective system.
    pub effective_system_name: String,
    /// Physical source reported for this ring, or Other when unavailable.
    ///
    /// Some native house APIs expose no source flags. Metadata absence does
    /// not invalidate their geometry and cannot be inferred from a previous
    /// position or configured path. A known requested/served substitution
    /// records a structured source-fallback warning; unknown stays unknown.
    pub source: EphemerisSource,
    /// Whether the requested source is what served (false on fallback).
    pub source_is_requested: bool,
}

/// A house-ring request carrying its complete configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct HouseRequest {
    /// Julian Day (UT).
    pub julian_day: f64,
    /// Observer latitude, degrees north (real value, never clamped here).
    pub latitude: f64,
    /// Observer longitude, degrees east.
    pub longitude: f64,
    /// Requested house system.
    pub system: HouseSystem,
    /// Zodiac of the output longitudes.
    pub zodiac: ZodiacType,
    /// Sidereal mode (sidereal charts).
    pub sidereal: Option<SiderealMode>,
    /// `USER` ayanamsa epoch (JD).
    pub custom_ayanamsa_t0: Option<f64>,
    /// `USER` ayanamsa value at the epoch.
    pub custom_ayanamsa_ayan_t0: Option<f64>,
    /// Perspective (topocentric charts need `observer`).
    pub perspective: Perspective,
    /// Observer longitude/latitude/altitude-m (topocentric charts).
    pub observer: Option<(f64, f64, f64)>,
    /// Label for the fallback warning (e.g. the subject name).
    pub context: String,
    /// Polar strategy (`SubstituteSystem` normally; `ClampLatitude` only
    /// for rings with no angles to protect).
    pub polar_strategy: PolarStrategy,
}

/// Division used by a raw house calculation, including the separate sector ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HouseDivision {
    /// Twelve houses in the selected, case-sensitive system.
    Houses(HouseSystem),
    /// Thirty-six Gauquelin sector boundaries, in sector order.
    Gauquelin,
}

/// Configuration for a complete raw house calculation, without polar fallback.
///
/// Longitudes and rates are returned in degrees and degrees/day. The zodiac
/// selects only the backend's supported house rotation; no position center,
/// chart fallback policy or vendor flag word is carried across this boundary.
#[derive(Debug, Clone, PartialEq)]
pub struct HouseCalculationRequest {
    /// Julian Day on the UT timescale.
    pub julian_day: f64,
    /// Observer latitude, degrees north in [-90, 90].
    pub latitude: f64,
    /// Observer longitude, degrees east.
    pub longitude: f64,
    /// Twelve-house system or thirty-six-sector division.
    pub division: HouseDivision,
    /// Tropical or sidereal output longitudes.
    pub zodiac: ZodiacType,
    /// Sidereal mode; absent sidereal requests use Fagan-Bradley.
    pub sidereal: Option<SiderealMode>,
    /// Custom sidereal reference epoch (Julian Day), required for USER.
    pub custom_ayanamsa_t0: Option<f64>,
    /// Custom sidereal offset at the reference epoch, degrees, required for USER.
    pub custom_ayanamsa_ayan_t0: Option<f64>,
}

/// Complete native house arrays, retaining all eight auxiliary angles.
///
/// Cusps contain no reserved leading slot: index zero is house/sector one.
/// All eight auxiliary angles are retained unchanged rather than reconstructed.
/// No downstream normalization or scientific substitution
/// is performed; raw polar failures remain errors.
#[derive(Debug, Clone, PartialEq)]
pub struct HouseCalculation {
    /// Twelve cusp or thirty-six sector longitudes, degrees.
    pub cusps: Vec<f64>,
    /// Ascendant, MC, ARMC, Vertex, equatorial ascendant, Koch and Munkasey
    /// co-ascendants, and polar ascendant, in degrees. ARMC is equatorial
    /// sidereal degrees; the other words are ecliptic longitudes.
    pub angles: [f64; 8],
    /// Cusp/sector speeds matching `cusps`, degrees/day.
    pub cusp_speeds: Vec<f64>,
    /// Speeds matching all eight `angles`, degrees/day.
    pub angle_speeds: [f64; 8],
}

/// Owned synchronous preparation for a multi-service calculation.
///
/// Implementations may retain immutable provider/date reductions until drop;
/// astronomical outputs and caller configuration are never retained here. A guard
/// must not borrow the backend, so callbacks can change the same session safely.
/// This capability carries no units, performs no calculation and cannot fail.
pub trait PreparationScope {}

/// Capability: house cusps, angles and speeds with polar fallback.
pub trait HouseService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Prepare a synchronous sequence of house/observer calls, if supported.
    ///
    /// Default backends need no preparation. The owned guard ends on all return
    /// paths, without changing source tracing, errors or calculation ordering.
    fn begin_preparation_scope(&self) -> Option<Box<dyn PreparationScope>> {
        None
    }

    /// House ring for `request`.
    ///
    /// Only a polar-undefined failure of the requested system may trigger
    /// the fallback; every other failure surfaces unchanged.
    fn houses(&self, request: &HouseRequest) -> Result<HouseRing>;

    /// Compute complete raw arrays once, without a chart's polar substitution.
    ///
    /// Inputs must be finite UT days and geographic degrees, with latitude
    /// in [-90, 90]; USER sidereal requests need both finite custom values.
    /// Output order/units are defined by [`HouseCalculation`]. Invalid inputs,
    /// unsupported rotations, missing data and polar-undefined geometry remain
    /// errors. The default refuses explicitly: a partial [`HouseRing`] cannot
    /// reconstruct the missing auxiliary angles or their derivatives.
    fn houses_full(&self, _request: &HouseCalculationRequest) -> Result<HouseCalculation> {
        Err(KerykeionError::UnsupportedCapability {
            operation: "complete raw houses".to_owned(),
            reason: "backend exposes no complete cusp/angle arrays".to_owned(),
        })
    }
}

// ---------------------------------------------------------------------------
// Fixed stars and observer geometry
// ---------------------------------------------------------------------------

/// A catalog fixed-star position.
#[derive(Debug, Clone, PartialEq)]
pub struct StarPosition {
    /// Canonical catalog name.
    pub name: String,
    /// Ecliptic longitude in the requested zodiac, degrees [0, 360).
    pub longitude: f64,
    /// Ecliptic latitude, degrees.
    pub latitude: f64,
    /// Ecliptic (precession) drift speed, degrees/day.
    pub speed: f64,
    /// Declination, degrees.
    pub declination: f64,
    /// Apparent visual magnitude, when the backend reports one.
    pub magnitude: Option<f64>,
    /// Source that actually served this star (file-backed catalog vs
    /// analytical fallback), as reported by the backend.
    pub source: EphemerisSource,
    /// Source class for the public model.
    pub precision_class: PrecisionClass,
    /// Whether the requested source is what served (false on fallback).
    /// Subject construction records a structured fallback diagnostic for
    /// these stars instead of silently accepting the substitute.
    pub source_is_requested: bool,
}

/// Ecliptic fixed-star sample for a conjunction search.
///
/// Source fields describe the actual serving of these coordinates. Declination
/// is optional because a narrow provider need not acquire the equatorial frame;
/// complete-position providers may retain their already computed value.
#[derive(Debug, Clone, PartialEq)]
pub struct StarEclipticPosition {
    /// Ecliptic longitude in the requested zodiac, degrees [0, 360).
    pub longitude: f64,
    /// Ecliptic latitude, degrees.
    pub latitude: f64,
    /// Ecliptic drift speed, degrees/day.
    pub speed: f64,
    /// Already acquired tropical declination in degrees, or not yet requested.
    /// `None` never represents a fabricated numeric value.
    pub declination: Option<f64>,
    /// Source that actually served this sample.
    pub source: EphemerisSource,
    /// Precision class of the serving source.
    pub precision_class: PrecisionClass,
    /// Whether the actual serving source is the requested one.
    pub source_is_requested: bool,
}

impl From<StarPosition> for StarEclipticPosition {
    fn from(star: StarPosition) -> Self {
        Self {
            longitude: star.longitude,
            latitude: star.latitude,
            speed: star.speed,
            declination: Some(star.declination),
            source: star.source,
            precision_class: star.precision_class,
            source_is_requested: star.source_is_requested,
        }
    }
}

/// Capability: fixed-star positions (and magnitudes where catalogued).
pub trait StarService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Star position for `catalog_name` (spaces/underscores interchangeable).
    fn star(&self, catalog_name: &str, request: &PositionRequest) -> Result<StarPosition>;

    /// Ecliptic sample in the requested zodiac, with drift in degrees/day.
    ///
    /// The default preserves one complete star read and its already acquired
    /// declination. Narrow providers may defer that separate equatorial read.
    ///
    /// # Errors
    /// Preserves catalog, configuration, coverage and calculation failures from
    /// the selected provider. No unsuccessful position receives a numeric fill.
    fn star_ecliptic(
        &self,
        catalog_name: &str,
        request: &PositionRequest,
    ) -> Result<StarEclipticPosition> {
        self.star(catalog_name, request)
            .map(StarEclipticPosition::from)
    }

    /// Tropical equatorial declination in degrees at the requested UT day.
    ///
    /// The zodiac remains relevant to captured configuration, but cannot turn
    /// physical declination into a sidereal angle. The default projects the
    /// complete-position service; discovery uses it only when needed.
    ///
    /// # Errors
    /// Preserves the selected provider's catalog, data and calculation failures.
    fn star_declination(&self, catalog_name: &str, request: &PositionRequest) -> Result<f64> {
        self.star(catalog_name, request)
            .map(|star| star.declination)
    }
}

/// Horizontal geometry of the Sun for sect classification.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SunAltitude {
    /// True altitude above the horizon, degrees (≥ 0 is diurnal).
    pub altitude: f64,
}

/// Capability: observer-horizon geometry (sect, local space).
pub trait ObserverService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Tropical geocentric Sun altitude at (`julian_day`, `latitude`,
    /// `longitude`, `altitude_m`), independent of chart settings.
    fn sun_altitude(
        &self,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
        altitude_m: f64,
    ) -> Result<SunAltitude>;

    /// Local-space horizon coordinates of one on-ecliptic longitude.
    ///
    /// Horizontal coordinates for
    /// `calculate_local_space` enrichment: azimuth and true altitude of a
    /// body seen from `request.observer` at `request.julian_day`.
    fn horizontal(&self, request: &HorizontalRequest) -> Result<HorizontalPosition>;

    /// Gauquelin diurnal sector of one body (source `ephe.gauquelin_sector`
    /// with method 0, the geometric sector).
    ///
    /// The sector is a horizon-frame quantity: the backend recomputes the
    /// geocentric place and ignores chart perspective flags, so callers
    /// only invoke this for Earth-centred charts. Bodies without a native
    /// id (axes, nodes, lots) never reach this method — the caller places
    /// them by interpolating within the [`GauquelinRing`].
    fn gauquelin_sector(&self, request: &GauquelinSectorRequest) -> Result<f64>;

    /// The 36 Gauquelin sector-boundary longitudes for the chart's frame.
    ///
    /// The `houses_ex2(..., "G")` counterpart behind the source
    /// `gauquelin_sector_cusps`: boundary `cusps[i]` opens sector `i + 1`,
    /// numbered diurnally from the Ascendant, running clockwise (decreasing
    /// longitude). Longitudes follow `request.zodiac` (sidereal charts get
    /// sidereal cusps, mirroring the main houses call); only the ring is
    /// kept from this call, never angles. Inside the polar circle the ring
    /// has no 12-cusp substitute, so the backend retries just inside the
    /// polar limit and reports a `clamp_latitude` fallback record.
    fn gauquelin_ring(&self, request: &GauquelinRingRequest) -> Result<GauquelinRing>;
}

/// Local-space horizon request carrying its complete configuration.
///
/// Source: `ephe.azalt(ls_jd, ephe.ECL2HOR, ls_geopos, 0, 0, ecl_coords)`
/// in the `calculate_local_space` block of
/// `kerykeion.astrological_subject.factory`.
///
/// * `tropical_longitude` is the TROPICAL ecliptic-of-date longitude:
///   callers shift sidereal longitudes back by the chart ayanamsa before
///   projecting onto the local horizon (a sidereal longitude describes a
///   point ~24° away from the physical body).
/// * `ecliptic_latitude` is the body's true ecliptic latitude (axes, lots
///   and other on-ecliptic points use 0.0), unchanged by any ayanamsa
///   shift. Off-ecliptic bodies (Moon, Pluto, asteroids) need it to
///   project correctly.
/// * Atmospheric pressure/temperature are the source's `(0, 0)`: pressure
///   auto-estimated from observer height, 0 °C.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HorizontalRequest {
    /// Julian Day (UT).
    pub julian_day: f64,
    /// Tropical ecliptic longitude, degrees.
    pub tropical_longitude: f64,
    /// True ecliptic latitude, degrees.
    pub ecliptic_latitude: f64,
    /// Observer longitude/latitude/altitude-m (east+/north+/meters).
    pub observer: (f64, f64, f64),
}

/// Horizon coordinates of one body.
///
/// Azimuth in degrees measured from the
/// south point towards the west (0 = south, 90 = west, 180 = north,
/// 270 = east). `altitude` is the TRUE altitude (refraction not applied),
/// matching the source's `azalt_result[1]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HorizontalPosition {
    /// Azimuth, degrees in `[0, 360]` (the engine returns exactly 360.0
    /// on an axis; the value is never wrapped, like the source).
    pub azimuth: f64,
    /// True altitude above the horizon, degrees.
    pub altitude: f64,
}

/// Gauquelin-sector request carrying its complete configuration.
///
/// Source: `ephe.gauquelin_sector(jd, pid, 0, gauquelin_geopos)` in the
/// `calculate_gauquelin` block of `kerykeion.astrological_subject.factory`
/// (`pid` from `STANDARD_PLANETS`, method 0). Only bodies with a native
/// engine id reach the backend; anything else is a plain miss the caller
/// resolves through the ring. Inside the polar circle the caller passes
/// the fallback latitude recorded on the [`GauquelinRing`] so the sector
/// numbers describe the same observer as the public ring.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GauquelinSectorRequest {
    /// Julian Day (UT).
    pub julian_day: f64,
    /// Native body identifier in the adapter's engine.
    pub body: BodyId,
    /// Point name (for warnings and provenance).
    pub point: AstrologicalPoint,
    /// Observer longitude/latitude/altitude-m (east+/north+/meters).
    pub observer: (f64, f64, f64),
}

/// Gauquelin-ring request carrying its complete configuration.
///
/// Mirrors the main [`HouseRequest`] (same sidereal/topocentric handling)
/// because the ring must be expressed in the chart's own frame; the
/// requested 12-cusp `system` has no equivalent here, so it is not a
/// field. `context` labels the fallback warning (e.g. the subject name).
#[derive(Debug, Clone, PartialEq)]
pub struct GauquelinRingRequest {
    /// Julian Day (UT).
    pub julian_day: f64,
    /// Observer latitude, degrees north (real value, never clamped here).
    pub latitude: f64,
    /// Observer longitude, degrees east.
    pub longitude: f64,
    /// Zodiac of the output longitudes.
    pub zodiac: ZodiacType,
    /// Sidereal mode (sidereal charts).
    pub sidereal: Option<SiderealMode>,
    /// `USER` ayanamsa epoch (JD).
    pub custom_ayanamsa_t0: Option<f64>,
    /// `USER` ayanamsa value at the epoch.
    pub custom_ayanamsa_ayan_t0: Option<f64>,
    /// Perspective (topocentric charts need `observer`).
    pub perspective: Perspective,
    /// Observer longitude/latitude/altitude-m (topocentric charts).
    pub observer: Option<(f64, f64, f64)>,
    /// Label for the fallback warning (e.g. the subject name).
    pub context: String,
}

/// The 36 Gauquelin sector-boundary longitudes from one engine call.
///
/// Only the ring is kept from the `"G"` houses call: the chart's own cusps
/// and its four angles come from the main houses call and are identical
/// with Gauquelin switched off.
#[derive(Debug, Clone, PartialEq)]
pub struct GauquelinRing {
    /// 36 boundary longitudes in sector order (`cusps[i]` opens sector
    /// `i + 1`), degrees, in the requested zodiac.
    pub cusps: [f64; 36],
    /// Clamp record, when the ring was computed just inside the polar
    /// limit (`strategy == "clamp_latitude"`, `used_latitude` the retry
    /// latitude). The caller rescopes `affects`/`message` onto the
    /// Gauquelin products before filing it with the subject.
    pub polar_fallback: Option<PolarHouseFallback>,
    /// Source that actually served this ring (file-backed vs analytical).
    pub source: EphemerisSource,
    /// Whether the requested source is what served (false on fallback).
    pub source_is_requested: bool,
}

// ---------------------------------------------------------------------------
// Equatorial coordinates and time angles (primary directions)
// ---------------------------------------------------------------------------

/// An equatorial-coordinate request carrying its complete configuration.
///
/// Right ascension and declination are physical equatorial coordinates:
/// they preserve the chart's perspective/topocentric flags but are never
/// sidereal — the zodiac label does not rotate the equator. No
/// process-global state is involved.
#[derive(Debug, Clone, PartialEq)]
pub struct EquatorialRequest {
    /// Julian Day (UT).
    pub julian_day: f64,
    /// Native body identifier in the adapter's engine.
    pub body: BodyId,
    /// Point name (for warnings and provenance).
    pub point: AstrologicalPoint,
    /// Observation center / corrections.
    pub perspective: Perspective,
    /// Observer longitude/latitude/altitude-m (topocentric charts).
    pub observer: Option<(f64, f64, f64)>,
    /// Planetocentric center body id, when applicable.
    pub planetocentric_center: Option<BodyId>,
}

/// Right ascension and declination of one body at the requested instant.
///
/// Angles in decimal degrees: right ascension in `[0, 360)`, declination in
/// `[-90, 90]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EquatorialPosition {
    /// Right ascension, degrees [0, 360).
    pub right_ascension: f64,
    /// Declination, degrees north (+)/south (−).
    pub declination: f64,
}

/// Full equatorial state of one body at the requested instant.
///
/// Angles in decimal degrees: right ascension in `[0, 360)`, declination in
/// `[-90, 90]`; distance in AU; daily speeds in degrees/day (right
/// ascension, declination) and AU/day (radial distance). This is the
/// six-component equatorial analogue of the ecliptic position: the same
/// engine acquisition behind [`EquatorialPosition`], plus the radial
/// distance and the engine's equatorial speeds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EquatorialFullPosition {
    /// Right ascension, degrees [0, 360).
    pub right_ascension: f64,
    /// Declination, degrees north (+)/south (−).
    pub declination: f64,
    /// Radial distance, AU (frame-invariant with the ecliptic distance).
    pub distance: f64,
    /// Right-ascension rate, degrees/day.
    pub ra_speed: f64,
    /// Declination rate, degrees/day.
    pub dec_speed: f64,
    /// Radial distance rate, AU/day.
    pub distance_speed: f64,
    /// Source that actually served this acquisition.
    pub source: EphemerisSource,
    /// Whether the requested source is what served (false on fallback).
    pub source_is_requested: bool,
}

/// Capability: equatorial coordinates with full-component results.
///
/// Backs the primary-directions speculum, whose ascensional geometry needs
/// true right ascension (not an ecliptic-to-equatorial re-projection, which
/// would ignore the body's ecliptic latitude).
pub trait EquatorialService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Equatorial coordinates for `request`, or a classified error.
    ///
    /// The caller decides between failing and falling back to the stored
    /// ecliptic values; this method itself never substitutes.
    fn equatorial(&self, request: &EquatorialRequest) -> Result<EquatorialPosition>;

    /// Full equatorial state for `request`, or a classified error.
    ///
    /// Purpose: serve the source equatorial-flag (`FLG_EQUATORIAL`)
    /// six-component answer — right ascension, declination, distance and
    /// their daily rates — from the same engine acquisition as
    /// [`EquatorialService::equatorial`], without a second call or an
    /// ecliptic-speed substitution. Like `equatorial`, the request is
    /// always tropical (the zodiac never rotates the equator) and keeps
    /// the perspective/topocentric flags.
    ///
    /// Method: run exactly one engine equatorial acquisition with speeds
    /// enabled and project all six words plus the serving source. No
    /// retry, no engine fallback, no finite-difference synthesis.
    ///
    /// Units and domain: `julian_day` is UT days; angles are degrees,
    /// distance AU, speeds per day. `None` when the engine cannot serve
    /// the combination is expressed as the backend's classified error,
    /// never zeros.
    ///
    /// Errors: unknown bodies, unserved perspectives/centers and backend
    /// failures surface like `equatorial`. Engines without a full-state
    /// equatorial leg refuse with [`KerykeionError::UnsupportedCapability`].
    ///
    /// Limitations: sidereal equatorial projections stay
    /// open (no neutral carrier for the SIDBIT arms); callers fail those
    /// combinations explicitly instead of serving a tropical mis-frame.
    fn equatorial_full(&self, request: &EquatorialRequest) -> Result<EquatorialFullPosition> {
        let _ = request;
        Err(KerykeionError::UnsupportedCapability {
            operation: "full equatorial state".to_owned(),
            reason: "this backend serves no six-component equatorial leg".to_owned(),
        })
    }
}

/// Capability: UT-to-TT time offset, true obliquity and Greenwich sidereal time.
///
/// Backs the primary-directions RAMC (`local sidereal time = Greenwich
/// sidereal time + observer longitude`) and the ecliptic-to-equatorial
/// conversion of aspect points and chart axes.
pub trait TimeAngleService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// True (apparent) obliquity of the ecliptic at `julian_day` (UT),
    /// in degrees.
    fn true_obliquity(&self, julian_day: f64) -> Result<f64>;

    /// Acquire true obliquity and any reusable native nutation words at UT days.
    ///
    /// The scalar is degrees. The default uses the existing scalar capability
    /// and returns no cache, preserving engines without a four-word operation.
    /// Adapters with that operation may acquire once and return its unmodified
    /// words. Domain/backend errors propagate; absent words are never inferred.
    fn obliquity_with_nutation_cache(
        &self,
        julian_day: f64,
    ) -> Result<(f64, Option<NutationObliquity>)> {
        self.true_obliquity(julian_day).map(|value| (value, None))
    }

    /// TT minus UT at a finite UT Julian Day, in days, not seconds.
    ///
    /// Uses the selected backend's explicit model/clock. Invalid dates and
    /// unavailable models remain errors; no fixed offset or alternate model
    /// is synthesized. The default refuses for adapters without this channel.
    fn delta_t_days(&self, _julian_day: f64) -> Result<f64> {
        Err(KerykeionError::UnsupportedCapability {
            operation: "UT-to-TT offset".to_owned(),
            reason: "backend exposes no Delta-T day channel".to_owned(),
        })
    }

    /// Nutation/obliquity words at `julian_day` (UT), in degrees.
    ///
    /// Port of the source `ephe.calc_ut(jd, ephe.ECL_NUT, ...)` read behind
    /// the `calculate_nutation` block: word 0 is the true (apparent)
    /// obliquity, word 1 the mean obliquity, word 2 the nutation in
    /// longitude (Δψ) and word 3 the nutation in obliquity (Δε) — the
    /// [`NutationObliquity`] field order. Backs the subject `nutation`
    /// block only; out-of-bounds detection keeps using
    /// [`TimeAngleService::true_obliquity`].
    ///
    /// The default refuses with [`KerykeionError::UnsupportedCapability`].
    /// Engines without a served ECL_NUT composition degrade to warn-and-`None`
    /// at the factory, like the pin's try/except. Adapters with a native public
    /// four-word operation override this method without synthesizing model words.
    fn ecliptic_nutation(&self, julian_day: f64) -> Result<NutationObliquity> {
        let _ = julian_day;
        Err(KerykeionError::UnsupportedCapability {
            operation: "ecliptic nutation words".to_owned(),
            reason: "this backend serves no ECL_NUT composition".to_owned(),
        })
    }

    /// Greenwich sidereal time at `julian_day` (UT), in hours.
    ///
    /// To convert sidereal hours to degrees, multiply by 15
    /// and add the observer's east longitude for the RAMC in degrees.
    fn greenwich_sidereal_time_hours(&self, julian_day: f64) -> Result<f64>;

    /// Apparent sidereal time at a UT Julian day, in hours.
    ///
    /// Longitude is east-positive in degrees. The optional true obliquity and
    /// nutation in longitude are also degrees. The default selects the
    /// Greenwich service and applies the observer longitude. Engines that
    /// supply a public operation with its own frame acquisition and longitude
    /// arithmetic can override this method to preserve those result words.
    ///
    /// # Errors
    ///
    /// Propagates frame, clock and coordinate errors from the selected route.
    fn apparent_sidereal_time_hours(
        &self,
        julian_day: f64,
        longitude: f64,
        obliquity: Option<f64>,
        nutation: Option<f64>,
    ) -> Result<f64> {
        let greenwich_hours = if obliquity.is_none() && nutation.is_none() {
            self.greenwich_sidereal_time_hours(julian_day)?
        } else {
            self.greenwich_sidereal_time_custom(julian_day, obliquity, nutation)?
        };
        if longitude == 0.0 {
            return Ok(greenwich_hours);
        }
        crate::backend::session::configuration::local_sidereal_hours(greenwich_hours, longitude)
    }

    /// Greenwich apparent sidereal hours with optional caller-supplied angles.
    ///
    /// Inputs are finite UT days, true obliquity and longitude nutation in
    /// degrees. Each absent angle is acquired from the selected backend's
    /// own date/model chain; neither supplied angle is overwritten. Results
    /// use [0, 24) hours. Invalid inputs, date/model failures and unsupported
    /// custom geometry remain errors. The default refuses explicitly rather
    /// than ignoring a caller's angles or synthesizing missing model words.
    fn greenwich_sidereal_time_custom(
        &self,
        _julian_day: f64,
        _obliquity: Option<f64>,
        _nutation: Option<f64>,
    ) -> Result<f64> {
        Err(KerykeionError::UnsupportedCapability {
            operation: "custom sidereal time".to_owned(),
            reason: "backend exposes no custom obliquity/nutation time channel".to_owned(),
        })
    }
}

// ---------------------------------------------------------------------------
// Planetary phenomena and nodes/apsides
// ---------------------------------------------------------------------------

/// Observational phenomena of one body at one instant (`ephe.pheno_ut` attributes 0–4).
///
/// Angles in decimal degrees; `phase` is the illuminated fraction in
/// `[0, 1]`. All values are geocentric apparent quantities in the chart's
/// default (tropical) frame — the phenomena factory never runs sidereally,
/// so no zodiac travels with this result.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhenomenaData {
    /// Sun–planet–Earth angle, degrees.
    pub phase_angle: f64,
    /// Illuminated fraction of the disc, 0..1.
    pub phase: f64,
    /// Angular distance from the Sun (latitude included), degrees.
    pub elongation: f64,
    /// Apparent disc diameter, degrees.
    pub apparent_diameter: f64,
    /// Apparent visual magnitude (lower = brighter).
    pub apparent_magnitude: f64,
}

/// Capability: planetary phenomena plus the tropical longitudes behind the
/// morning/evening-star flags.
///
/// The source reads the Sun and planet longitudes out of the same default
/// (tropical, geocentric) session it passes to `pheno_ut`; the two
/// longitude methods expose exactly that session read so the geometric
/// east/west-of-Sun comparison stays on the same frame.
pub trait PhenomenaService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Phenomena of `body` at `julian_day` (UT), or a classified error.
    ///
    /// Per-planet failures are the factory's warn-and-skip input — this
    /// method itself never substitutes.
    fn phenomena(&self, julian_day: f64, body: BodyId) -> Result<PhenomenaData>;

    /// Tropical geocentric Sun longitude at `julian_day` (UT), degrees.
    fn sun_longitude(&self, julian_day: f64) -> Result<f64>;

    /// Tropical geocentric longitude of `body` at `julian_day` (UT),
    /// degrees.
    fn planet_longitude(&self, julian_day: f64, body: BodyId) -> Result<f64>;
}

/// Which element set a nodes/apsides computation uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NodesMethod {
    /// VSOP mean elements (plus mean lunar elements for the Moon).
    Mean,
    /// True instantaneous two-body ellipse at the instant.
    Osculating,
}

impl NodesMethod {
    /// Source label echoed on the collection (`"mean"` / `"osculating"`).
    pub fn as_str(self) -> &'static str {
        match self {
            NodesMethod::Mean => "mean",
            NodesMethod::Osculating => "osculating",
        }
    }
}

/// Nodes and apsides longitudes of one body at one instant (source
/// `ephe.nod_aps_ut`: ascending node, descending node, perihelion,
/// aphelion).
///
/// Longitudes are tropical ecliptic degrees in `[0, 360)`: the source
/// masks `FLG_SIDEREAL` out of the call on every backend and rotates the
/// result into the sidereal frame deterministically by subtracting the
/// session ayanamsa, so the backend always serves the tropical values and
/// the factory owns the rotation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodesApsidesData {
    /// Ascending-node longitude, degrees.
    pub ascending_longitude: f64,
    /// Descending-node longitude, degrees.
    pub descending_longitude: f64,
    /// Perihelion (perigee for the Moon) longitude, degrees.
    pub perihelion_longitude: f64,
    /// Aphelion (apogee for the Moon) longitude, degrees.
    pub aphelion_longitude: f64,
}

/// Capability: planetary nodes and apsides in the tropical frame.
pub trait NodesService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Tropical nodes/apsides of `body` at `julian_day` (UT) under
    /// `method`, or a classified error.
    ///
    /// Per-planet failures are the factory's warn-and-skip input — this
    /// method itself never substitutes.
    fn nodes_apsides(
        &self,
        julian_day: f64,
        body: BodyId,
        method: NodesMethod,
    ) -> Result<NodesApsidesData>;
}

// ---------------------------------------------------------------------------
// Return crossings: solar/lunar longitude, lunar node, heliocentric
// ---------------------------------------------------------------------------

/// A return-crossing search carrying its complete session configuration.
///
/// Mirrors [`PositionRequest`]: the adapter builds an explicitly configured
/// engine (sidereal frame, observer) from this request — no process-global
/// state. `target_longitude` is expressed in the request zodiac (tropical
/// or sidereal per `zodiac`/`sidereal`), exactly like the natal value the
/// source hands to `solcross_ut`/`mooncross_ut`/`helio_cross_ut` under the
/// session `iflag`; the heliocentric search additionally tracks the
/// drifting ayanamsa through the sidereal flag, like the source.
#[derive(Debug, Clone, PartialEq)]
pub struct ReturnCrossingRequest {
    /// Julian Day (UT) seed the search starts from.
    pub julian_day: f64,
    /// Natal-frame ecliptic longitude sought, degrees.
    pub target_longitude: f64,
    /// Zodiac of `target_longitude` and of the search.
    pub zodiac: ZodiacType,
    /// Sidereal mode (sidereal searches; `USER` carries epoch parameters).
    pub sidereal: Option<SiderealMode>,
    /// Reference epoch (JD) of a `USER` ayanamsa definition.
    pub custom_ayanamsa_t0: Option<f64>,
    /// Ayanamsa value (degrees) at a `USER` reference epoch.
    pub custom_ayanamsa_ayan_t0: Option<f64>,
    /// Observation center (`Topocentric` searches use `observer`).
    pub perspective: Perspective,
    /// Observer longitude/latitude/altitude-m (topocentric searches).
    pub observer: Option<(f64, f64, f64)>,
    /// Search direction: `false` forward, `true` backward.
    ///
    /// Backend support varies by solver. If backward search is unsupported,
    /// the factory uses its session-frame bisection to search in that direction.
    pub backwards: bool,
}

/// Lunar-node crossing found by
/// [`ReturnCrossingService::lunar_node_crossing`].
///
/// Source `ephe.mooncross_node_ut` answers the crossing instant plus the
/// Moon's position there; the longitude/latitude ride along for
/// self-consistency checks, like the source's at-crossing property. Node
/// crossings are zodiac-independent: the search runs tropical geocentric
/// with no observer, like the source session.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LunarNodeCrossing {
    /// Julian Day (UT) of the crossing.
    pub julian_day: f64,
    /// Moon ecliptic longitude at the crossing, degrees [0, 360).
    pub longitude: f64,
    /// Moon ecliptic latitude at the crossing, degrees (near zero).
    pub latitude: f64,
}

/// Capability: native return-crossing solvers.
///
/// Backs the planetary-return searches: the Sun/Moon back to a natal
/// longitude (source `solcross_ut`/`mooncross_ut`), the Moon through its
/// own node (source `mooncross_node_ut`) and a planet back to its natal
/// heliocentric longitude (source `helio_cross_ut`). Returned instants are
/// Julian Days on the UT scale. Range failures propagate — the factory
/// maps them to the verbatim per-kind texts — and this trait itself never
/// substitutes. Backends without a native solver (or without a backward
/// one) report an unsupported-capability error so the factory can serve
/// the search from its neutral position reads instead.
pub trait ReturnCrossingService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Next solar-longitude crossing of `request.target_longitude` after
    /// `request.julian_day` (UT), forward only.
    fn solar_crossing(&self, request: &ReturnCrossingRequest) -> Result<f64>;

    /// Next lunar-longitude crossing of `request.target_longitude` after
    /// `request.julian_day` (UT), forward only.
    fn lunar_crossing(&self, request: &ReturnCrossingRequest) -> Result<f64>;

    /// Next lunar-node crossing (Moon latitude zero) after
    /// `request.julian_day` (UT), forward only.
    fn lunar_node_crossing(&self, request: &ReturnCrossingRequest) -> Result<LunarNodeCrossing>;

    /// Next heliocentric-longitude crossing of `body` over
    /// `request.target_longitude` from `request.julian_day` (UT);
    /// `request.backwards` selects the search direction.
    fn heliocentric_crossing(&self, request: &ReturnCrossingRequest, body: BodyId) -> Result<f64>;
}

// ---------------------------------------------------------------------------
// Rise/set, meridian transits and global eclipse search
// ---------------------------------------------------------------------------

/// Rise and set instants of one body after a Julian Day.
///
/// `None` per event means the backend found no such event at all (polar
/// day/night, circumpolar body): the instant is absent, never zero. A
/// returned instant is only guaranteed to be the *next* event — for the
/// Moon, which rises ~50 minutes later each day, it routinely falls on the
/// following civil day, and the caller decides whether that still counts as
/// the requested day's event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RiseSetEvents {
    /// Julian Day (UT) of the next rising, when the backend finds one.
    pub rise_jd: Option<f64>,
    /// Julian Day (UT) of the next setting, when the backend finds one.
    pub set_jd: Option<f64>,
}

/// Capability: horizon rise/set and upper-meridian transit searches.
///
/// Backs the moon-phase overview (Sun/Moon rise/set, solar noon) and the
/// Sun-times family. The search is for the apparent upper limb on the
/// horizon under a standard atmosphere, matching the source
/// `rise_trans` contract; the transit is a pure hour-angle search with no
/// horizon, disc or refraction. Failures propagate — the factory degrades
/// them to absent fields per the source contract — and this method itself
/// never substitutes.
pub trait RiseSetService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Next rise and set of `body` after `julian_day` (UT) for an observer
    /// at (`latitude`, `longitude`) degrees, altitude 0 m.
    fn rise_set(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<RiseSetEvents>;

    /// Whether a caller may leave out events of the Sun that it never uses,
    /// searched between the two Julian days (UT) of `searched`.
    ///
    /// Defaults to `false`: a custom service keeps its complete call sequence.
    /// A service that returns `true` answers [`Self::next_rise`] and
    /// [`Self::next_set`] with the same values as [`Self::rise_set`], and can
    /// serve every search of the interval: an omitted one would not fail.
    fn allows_single_events(&self, searched: [f64; 2]) -> bool {
        let _ = searched;
        false
    }

    /// Next rise alone, equal to the one in [`Self::rise_set`].
    fn next_rise(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<f64>> {
        self.rise_set(julian_day, body, latitude, longitude)
            .map(|events| events.rise_jd)
    }

    /// Next set alone, equal to the one in [`Self::rise_set`].
    fn next_set(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<f64>> {
        self.rise_set(julian_day, body, latitude, longitude)
            .map(|events| events.set_jd)
    }

    /// Next upper-meridian transit (culmination) of `body` after
    /// `julian_day` (UT) for an observer at (`latitude`, `longitude`)
    /// degrees, or `None` when the backend produces none.
    fn meridian_transit(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<f64>>;
}

/// Kind of a global solar eclipse, from the search classification flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SolarEclipseKind {
    /// Total solar eclipse.
    Total,
    /// Hybrid (annular-total) solar eclipse.
    Hybrid,
    /// Annular solar eclipse.
    Annular,
    /// Partial solar eclipse.
    Partial,
    /// Any other classification the engine reports.
    Other,
}

/// Kind of a global lunar eclipse, from the search classification flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LunarEclipseKind {
    /// Total lunar eclipse.
    Total,
    /// Partial (umbral) lunar eclipse.
    Partial,
    /// Penumbral lunar eclipse.
    Penumbral,
    /// Any other classification the engine reports.
    Other,
}

/// Next global solar eclipse after a Julian Day (maximum-eclipse instant).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlobalSolarEclipse {
    /// Julian Day (UT) of maximum global eclipse as reported by the engine's
    /// shadow-geometry search (not an observer's local maximum).
    pub time_maximum_jd: f64,
    /// Eclipse-type classification.
    pub kind: SolarEclipseKind,
}

/// Next global lunar eclipse after a Julian Day (maximum-eclipse instant).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlobalLunarEclipse {
    /// Julian Day (UT) of maximum eclipse (minimum selenocentric
    /// Sun/Earth-shadow angular separation).
    pub time_maximum_jd: f64,
    /// Eclipse-type classification.
    pub kind: LunarEclipseKind,
}

/// Capability: next-global-eclipse searches (any type).
///
/// Backs the moon-phase overview's eclipse blocks and the eclipse family.
/// The searches are geocentric with no observer position. `Ok(None)` means
/// the backend reports no further eclipse (range edge); failures propagate
/// and the factory degrades them to absent fields per the source contract.
pub trait EclipseSearchService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Next global solar eclipse (any type) after `julian_day` (UT).
    fn next_solar_eclipse(&self, julian_day: f64) -> Result<Option<GlobalSolarEclipse>>;

    /// Next global lunar eclipse (any type) after `julian_day` (UT).
    fn next_lunar_eclipse(&self, julian_day: f64) -> Result<Option<GlobalLunarEclipse>>;

    /// Optional catalog Saros series for a solar maximum (UT Julian Day).
    ///
    /// Return a positive series number only when a trusted catalog matches;
    /// `None` means no match or no catalog capability (the default). A local
    /// maximum may be supplied too. Catalog/provider failures may error; the
    /// eclipse factory omits this optional field without discarding the event.
    fn solar_eclipse_saros(&self, _julian_day: f64) -> Result<Option<i32>> {
        Ok(None)
    }

    /// Optional catalog Saros series for a lunar maximum (UT Julian Day).
    ///
    /// Same positive-match/absent/error contract as [`Self::solar_eclipse_saros`].
    /// The default is unavailable, not a synthesized nearest-series guess.
    fn lunar_eclipse_saros(&self, _julian_day: f64) -> Result<Option<i32>> {
        Ok(None)
    }

    /// Optional solar shadow-axis distance from Earth's centre at the global
    /// maximum near `julian_day` (UT), in Earth radii.
    ///
    /// The backend owns the maximum-refinement algorithm/window. Raw values
    /// are returned; the factory applies decimal reporting precision. `None`
    /// is unavailable (the default); failures omit only this optional field.
    /// This global property is not evaluated for local eclipse results.
    fn solar_eclipse_gamma(&self, _julian_day: f64) -> Result<Option<f64>> {
        Ok(None)
    }

    /// Optional duration of central totality/annularity in minutes at the
    /// shadow-centre point at `julian_day` (global maximum, UT).
    ///
    /// This is the local C2-to-C3 duration at greatest eclipse, NOT the hours
    /// during which the shadow crosses Earth. `None` means unavailable or no
    /// central phase. Raw positive minutes are rounded by the factory; an
    /// optional failure does not abort the search. Not used for local results.
    fn solar_eclipse_duration_minutes(&self, _julian_day: f64) -> Result<Option<f64>> {
        Ok(None)
    }
}

/// Next local solar eclipse after a Julian Day (maximum-eclipse instant as
/// seen from the observer).
///
/// Source: the `sol_eclipse_when_loc` contract (`tret[0]`, `attr[0]` /
/// `attr[2]` / `attr[5]`): the maximum is re-anchored to sunrise/sunset
/// when the geocentric maximum is not visible from the observer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalSolarEclipse {
    /// Julian Day (UT) of maximum eclipse as seen from the observer.
    pub time_maximum_jd: f64,
    /// Eclipse-type classification.
    pub kind: SolarEclipseKind,
    /// Fraction of the solar diameter covered at maximum (`attr[0]`).
    pub magnitude: f64,
    /// Fraction of the solar disk area covered at maximum (`attr[2]`).
    pub obscuration: f64,
    /// True (geometric) altitude of the Sun above the horizon at maximum,
    /// degrees (`attr[5]`).
    pub sun_altitude: f64,
}

/// Next local lunar eclipse after a Julian Day (maximum-eclipse instant as
/// seen from the observer).
///
/// Source: the `lun_eclipse_when_loc` contract (`tret[0]`, `attr[0]` /
/// `attr[1]`): the maximum is re-anchored to moonrise/moonset when the
/// geocentric maximum is not visible from the observer. The magnitudes are
/// observer-independent; only the visibility anchoring depends on the
/// observer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalLunarEclipse {
    /// Julian Day (UT) of maximum eclipse as seen from the observer.
    pub time_maximum_jd: f64,
    /// Eclipse-type classification.
    pub kind: LunarEclipseKind,
    /// Umbral magnitude (`attr[0]`; non-positive when the Moon misses the
    /// umbra, i.e. penumbral eclipses).
    pub magnitude_umbral: f64,
    /// Penumbral magnitude (`attr[1]`).
    pub magnitude_penumbral: f64,
}

/// Capability: observer-based eclipse searches and lunar magnitudes.
///
/// Backs the eclipse family's local mode. `Ok(None)` means the backend
/// reports no further visible eclipse (range edge); failures propagate and
/// the factory aborts the scan per the source contract. Lunar magnitudes
/// are evaluated at an explicit instant (the source `lun_eclipse_how`
/// call): the geographic position only affects the local-visibility
/// attributes, not the magnitudes, so the adapter may use a dummy
/// observer there.
pub trait LocalEclipseService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Next solar eclipse visible from (`latitude`, `longitude`) degrees
    /// after `julian_day` (UT).
    fn next_solar_eclipse_local(
        &self,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<LocalSolarEclipse>>;

    /// Next lunar eclipse visible from (`latitude`, `longitude`) degrees
    /// after `julian_day` (UT).
    fn next_lunar_eclipse_local(
        &self,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<LocalLunarEclipse>>;

    /// Umbral and penumbral magnitudes at `julian_day` (UT), the source
    /// `lun_eclipse_how` `attr[0]` / `attr[1]` pair.
    fn lunar_eclipse_magnitudes(&self, julian_day: f64) -> Result<(f64, f64)>;
}

/// Which Sun depression angle a twilight crossing is searched at.
///
/// Source: the `BIT_CIVIL_TWILIGHT` / `BIT_NAUTIC_TWILIGHT` /
/// `BIT_ASTRO_TWILIGHT` selector bits of the `rise_trans` contract in
/// `kerykeion.sun_times.utils.compute_twilight_events` — the Sun's
/// geometric centre (no refraction, no disc) at a fixed depression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TwilightKind {
    /// Civil twilight: Sun's centre 6° below the horizon.
    Civil,
    /// Nautical twilight: Sun's centre 12° below the horizon.
    Nautical,
    /// Astronomical twilight: Sun's centre 18° below the horizon.
    Astronomical,
}

impl TwilightKind {
    /// Depression angle in degrees (positive depth below the horizon).
    pub fn depression_degrees(self) -> f64 {
        match self {
            TwilightKind::Civil => 6.0,
            TwilightKind::Nautical => 12.0,
            TwilightKind::Astronomical => 18.0,
        }
    }
}

/// Capability: dawn/dusk twilight crossings of the Sun.
///
/// Backs the Sun-times family's civil/nautical/astronomical dawn and dusk.
/// Each search is for the Sun's geometric centre at the kind's fixed
/// depression angle, with no refraction and no disc — the `atpress = 0` /
/// `attemp = 0` twilight path of the source `rise_trans` contract, not the
/// apparent-upper-limb horizon search of [`RiseSetService`]. `Ok(None)`
/// means the backend found no such crossing at all (polar / high-latitude
/// geometry): the twilight is absent, never zero. Failures propagate and
/// the factory degrades them to absent fields per the source contract.
pub trait TwilightService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Next crossing of `kind`'s depression angle after `julian_day` (UT)
    /// for an observer at (`latitude`, `longitude`) degrees, altitude 0 m.
    ///
    /// `rising` selects the morning (ascending) crossing — dawn — or the
    /// evening (descending) crossing — dusk. A returned instant is only
    /// guaranteed to be the *next* crossing; like the paired sunset it may
    /// fall in the small hours of the following civil date, and the caller
    /// decides whether that still counts as the requested day's twilight.
    fn twilight_crossing(
        &self,
        julian_day: f64,
        kind: TwilightKind,
        rising: bool,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<f64>>;
}

// ---------------------------------------------------------------------------
// Lunar occultations
// ---------------------------------------------------------------------------

/// Kind of a lunar occultation, from the search classification flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OccultationKind {
    /// Total occultation (the occulted disc fully immersed).
    Total,
    /// Annular occultation (a ring of the occulted disc stays visible).
    Annular,
    /// Partial occultation (grazing immersion).
    Partial,
    /// Any other classification the engine reports.
    Other,
}

/// One lunar-occultation scan hit: classification plus maximum instant.
///
/// Both search modes publish the same shape: the source
/// `OccultationModel` carries only the maximum instant and the type in
/// global and in local mode (no contact times or circumstances).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OccultationHit {
    /// Julian Day (UT) of maximum occultation.
    pub time_maximum_jd: f64,
    /// Occultation-type classification.
    pub kind: OccultationKind,
}

/// Capability: lunar-occultation searches (global and local).
///
/// Backs the occultation family. The searches cover the Moon occulting a
/// physically real body (planet or resolvable minor planet); the factory
/// rejects calculated points before reaching this service. `Ok(None)`
/// means the backend reports no further occultation (range edge);
/// failures propagate and the factory aborts the scan per the source
/// contract.
pub trait OccultationService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Next occultation of `body` by the Moon anywhere on Earth after
    /// `julian_day` (UT).
    fn next_occultation_global(
        &self,
        julian_day: f64,
        body: BodyId,
    ) -> Result<Option<OccultationHit>>;

    /// Next occultation of `body` by the Moon visible from (`latitude`,
    /// `longitude`) degrees after `julian_day` (UT).
    fn next_occultation_local(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<OccultationHit>>;
}

// ---------------------------------------------------------------------------
// Heliacal visibility events
// ---------------------------------------------------------------------------

/// Heliacal event type (source `HELIACAL_RISING` / `HELIACAL_SETTING` /
/// `EVENING_FIRST` / `MORNING_LAST` constants, values 1–4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HeliacalEventKind {
    /// Morning first: first visibility before sunrise.
    Rising,
    /// Evening last: last visibility after sunset.
    Setting,
    /// Evening first (inner planets only).
    EveningFirst,
    /// Morning last (inner planets only).
    MorningLast,
}

impl HeliacalEventKind {
    /// Source constant value (`HELIACAL_RISING = 1`, ...).
    pub fn raw_value(self) -> i32 {
        match self {
            HeliacalEventKind::Rising => 1,
            HeliacalEventKind::Setting => 2,
            HeliacalEventKind::EveningFirst => 3,
            HeliacalEventKind::MorningLast => 4,
        }
    }

    /// Human-readable label (source `EVENT_TYPE_LABELS` values).
    pub fn label(self) -> &'static str {
        match self {
            HeliacalEventKind::Rising => "heliacal_rising",
            HeliacalEventKind::Setting => "heliacal_setting",
            HeliacalEventKind::EveningFirst => "evening_first",
            HeliacalEventKind::MorningLast => "morning_last",
        }
    }
}

/// Observer position for a heliacal search.
///
/// Longitude-first (east-positive degrees), matching the source `geopos`
/// `(longitude, latitude, altitude_m)` convention.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeliacalObserver {
    /// Geographic longitude, east-positive degrees.
    pub longitude: f64,
    /// Geographic latitude, north-positive degrees.
    pub latitude: f64,
    /// Altitude above sea level, metres.
    pub altitude_m: f64,
}

/// Atmospheric parameters for a heliacal search.
///
/// Source `(pressure, temperature, humidity, extinction)` tuple.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeliacalAtmosphere {
    /// Atmospheric pressure, mbar (hPa).
    pub pressure_mbar: f64,
    /// Temperature, Celsius.
    pub temperature_c: f64,
    /// Relative humidity, percent.
    pub humidity_pct: f64,
    /// Fourth atmosphere word, labelled extinction by the consumer.
    ///
    /// Passed unchanged to the selected engine. On the sealed LEB visibility
    /// model, `0 < value < 1` overrides total extinction (mag per airmass),
    /// `value >= 1` is meteorological visual range (km), and 0 selects the
    /// model's atmospheric estimate. The source default is 0.2, not 0.2 km.
    pub extinction: f64,
}

/// Observer physiology/optics parameters for a heliacal search.
///
/// Source 6-tuple `(age, snellen, binocular, magnification, aperture,
/// transmission)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeliacalViewer {
    /// Age of the observer, years.
    pub age_years: f64,
    /// Snellen ratio (1 = normal vision).
    pub snellen_ratio: f64,
    /// Monocular (0) / binocular (1).
    pub binocular: f64,
    /// Telescope magnification (0 = naked eye).
    pub magnification: f64,
    /// Optical aperture, mm.
    pub aperture_mm: f64,
    /// Optical transmission.
    pub transmission: f64,
}

/// Capability: heliacal (first/last visibility) event searches.
///
/// Backs the heliacal family for planets and named fixed stars.
/// `Ok(None)` means the backend found no such event in its search window
/// (or rejects the body as a benign no-event, e.g. an unknown star name
/// or the Sun/Moon for the rising type). Errors such as a date/window
/// outside the ephemeris range or missing data propagate and the factory
/// surfaces them as hard search errors per the source contract.
pub trait HeliacalService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Start-of-visibility Julian Day (UT) of the next `event` for
    /// `body_name` (planet or fixed-star name, echoed verbatim by the
    /// factory) after `julian_day` (UT), or `None` for a benign no-event.
    fn next_heliacal_event(
        &self,
        julian_day: f64,
        body_name: &str,
        event: HeliacalEventKind,
        observer: HeliacalObserver,
        atmosphere: HeliacalAtmosphere,
        viewer: HeliacalViewer,
    ) -> Result<Option<f64>>;
}

// ---------------------------------------------------------------------------
// Time, sidereal mode, data identity
// ---------------------------------------------------------------------------

/// Capability: sidereal (ayanamsa) evaluation.
pub trait SiderealService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Ayanamsa offset in degrees at `julian_day` (UT) for `mode`.
    fn ayanamsa(&self, julian_day: f64, mode: SiderealModeWithParams) -> Result<f64>;

    /// Chart ayanamsa read with the session frame flags for `perspective`.
    ///
    /// The source chart stores `get_ayanamsa_ex_ut(julian_day, iflag)` with
    /// the full session `iflag` (`factory.py`: chart `ayanamsa_value`
    /// read; `backend.py`: session assembles `SWIEPH | SPEED` plus at most
    /// one of `TRUEPOS`/`HELCTR`/`BARYCTR`/`TOPOCTR` plus `SIDEREAL`), so
    /// the recorded chart value observes the perspective's center bit.
    /// For most modes the center bit is a no-op and this agrees with
    /// [`SiderealService::ayanamsa`]; galactic-center modes observe it
    /// (in the backend comparison, ~5.4e-3° in the Barycentric and
    /// Heliocentric frames). The default keeps the frame-independent
    /// read. Adapters can override it with session-equivalent
    /// flags. Nakshatra and planetary-node rotations keep the plain
    /// read, like the source `_ayanamsa_at`/node-session helpers, which
    /// deliberately strip the frame bits.
    fn ayanamsa_in_frame(
        &self,
        julian_day: f64,
        mode: SiderealModeWithParams,
        perspective: Perspective,
    ) -> Result<f64> {
        let _ = perspective;
        self.ayanamsa(julian_day, mode)
    }
}

/// A sidereal mode with its optional `USER` definition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SiderealModeWithParams {
    /// Named ayanamsa.
    pub mode: SiderealMode,
    /// Reference epoch (JD) for `USER`.
    pub custom_t0: Option<f64>,
    /// Ayanamsa value at the epoch for `USER`.
    pub custom_ayan_t0: Option<f64>,
}

impl SiderealModeWithParams {
    /// Attach `USER` epoch parameters.
    pub fn user(t0: f64, ayan_t0: f64) -> Self {
        SiderealModeWithParams {
            mode: SiderealMode::User,
            custom_t0: Some(t0),
            custom_ayan_t0: Some(ayan_t0),
        }
    }
}

/// What data actually served a computation.
///
/// The `source` / `data_path` pair always describes what *actually* served:
/// a provider that serves an analytical result in place of requested data
/// reports the analytical source with `source_is_requested = false`. The `requested_*` pair
/// preserves what was asked, so no fallback is ever silent. See
/// `docs/backend-contract.md` ("Data and reproducibility").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataIdentity {
    /// Engine that answered.
    pub engine: EngineId,
    /// Tabulated source that served (or analytical series).
    pub source: EphemerisSource,
    /// Data path or file identity, when file-backed.
    pub data_path: Option<String>,
    /// Whether the requested source is what served.
    pub source_is_requested: bool,
    /// Tabulated source that was requested.
    pub requested_source: EphemerisSource,
    /// Requested data path or file identity, when file-backed data was asked for.
    pub requested_data_path: Option<String>,
}

/// Capability: report what data would serve/actually served.
pub trait DataIdentityService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Identity of the data backing calculations.
    fn data_identity(&self) -> DataIdentity;
}

/// The full ephemeris backend consumed by subject construction.
///
/// Natal plus derived-subject recasts (composite/Davison, returns,
/// progressions, series) take this bundle; technique families instead
/// consume the narrower event services directly (`PhenomenaService`,
/// `NodesService`, `EclipseSearchService` + `LocalEclipseService`,
/// `RiseSetService`, `TwilightService`, `OccultationService`,
/// `HeliacalService`), so no factory must fake a capability it never
/// calls (workspace `docs/backend-contract.md`, "Types and dependency
/// direction").
///
/// `CoverageService` rides along because omitted optional points are
/// labelled from the backend's advisory coverage window
/// (`_append_ephemeris_warning` at the pin): `None` means the backend holds
/// no coverage channel. A missing channel never creates a window, and
/// coverage never gates source selection (it only grades the warning).
///
/// `TraceService` rides along because served points are labelled from the
/// backend's per-call trace map (the `get_trace_results` read end at the
/// pin). `None` means there is no tracing channel. An empty map means the
/// channel recorded no calls in scope.
/// Like coverage, tracing never gates source selection; it only labels the
/// result.
pub trait EphemerisBackend:
    PositionService
    + HouseService
    + StarService
    + ObserverService
    + SiderealService
    + EquatorialService
    + TimeAngleService
    + ReturnCrossingService
    + DataIdentityService
    + CoverageService
    + TraceService
{
}

impl<T> EphemerisBackend for T where
    T: PositionService
        + HouseService
        + StarService
        + ObserverService
        + SiderealService
        + EquatorialService
        + TimeAngleService
        + ReturnCrossingService
        + DataIdentityService
        + CoverageService
        + TraceService
{
}

#[cfg(test)]
mod search_projection_defaults_tests {
    use super::*;
    use std::cell::Cell;
    struct ExistingBackend(Cell<usize>);
    impl PositionService for ExistingBackend {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }
        fn position(&self, _: &PositionRequest) -> Result<EclipticPosition> {
            self.0.set(self.0.get() + 1);
            Err(
                crate::foundation::error::KerykeionError::InvalidConfiguration(
                    "original backend failure".into(),
                ),
            )
        }
    }
    #[test]
    fn projection_defaults_preserve_existing_backend_dispatch_and_errors() {
        let backend = ExistingBackend(Cell::new(0));
        let request = PositionRequest {
            julian_day: 2451545.0,
            body: BodyId(0),
            point: crate::foundation::points::AstrologicalPoint::Sun,
            zodiac: crate::foundation::enums::ZodiacType::Tropical,
            sidereal: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: crate::foundation::systems::Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        };
        let errors = [
            backend.ecliptic_longitude(&request).unwrap_err(),
            backend.ecliptic_longitude_speed(&request).unwrap_err(),
        ];
        assert_eq!(backend.0.get(), 2);
        for error in errors {
            assert!(
                matches!(error, crate::foundation::error::KerykeionError::InvalidConfiguration(text) if text == "original backend failure")
            );
        }
    }
}

#[cfg(feature = "libephemeris")]
pub mod libephemeris;

pub mod data_setup;

pub mod diagnostics;

pub mod engine_selection;

#[cfg(feature = "libephemeris")]
pub(crate) mod shared;

/// Civil calendar and Julian-day conversion.
pub mod calendar;

/// Horizon, crossing and observer-dependent event requests.
pub mod events;

/// House-ring requests and polar-house handling.
pub mod houses;

/// Solar and lunar eclipse requests and circumstances.
pub mod lunar;

/// Descriptive names and planetary position derivatives.
pub mod positions;

/// Ephemeris selection, session configuration and metadata.
pub mod session;

/// Fixed-star catalog, batch and visibility requests.
pub mod stars;

pub use crate::platform::home as platform_home;
#[cfg(feature = "libephemeris")]
pub use libephemeris::LibEphemerisBackend;
