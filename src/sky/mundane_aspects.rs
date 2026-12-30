//! Exact mundane (transiting-to-transiting) aspects over a date range.
//!
//! Sources at the pinned source: `kerykeion.mundane_aspects.factory`
//! (`MundaneAspectFactory.from_iso_range` / `from_julian_day` / `_build`,
//! `MundaneAspectModel`, `MundaneAspectsCollectionModel`, the private
//! `_to_utc_naive` / `_validate_zodiac` helpers and the module constants
//! `_CANONICAL_ORDER` / `_POINT_IDS` / `_DEFAULT_POINTS` /
//! `_ASPECT_DEGREES` / `_DEFAULT_ASPECTS`), `kerykeion.mundane_aspects.utils`
//! (`MundaneAspectEvent`, `_lon_speed`, `_signed_targets`,
//! `_bisect_aspect`, `_emit_targets_in_segment`, `scan_mundane_aspects` and
//! the module constants `_STEP_DAYS` / `_BISECTION_ITERS` / `_MAX_SAMPLES` /
//! `_MAX_SPLIT_DEPTH`), `kerykeion.predictive.utils` (`is_iso_date_only`,
//! `validate_julian_bounds`, `validate_julian_day`, `jd_to_iso_utc`),
//! `kerykeion.utilities.core` (`datetime_to_julian`), `kerykeion.aspects.utils`
//! (`difdeg2n`), `kerykeion.settings.chart_defaults`
//! (`DEFAULT_CHART_ASPECTS_SETTINGS`) and `kerykeion.settings.config_constants`
//! (`POINT_NUMBER_MAP`).
//!
//! A printed astrological calendar's *aspectarian* lists the instant each
//! aspect between two moving bodies perfects. This factory produces exactly
//! that: every exact planet-to-planet aspect within a range, with its Julian
//! Day / ISO UTC timestamp and both bodies' zodiacal state at the event.
//!
//! Aspect *times* are zodiac-independent (an ayanamsha shifts both longitudes
//! equally, leaving their separation unchanged); the reported longitudes and
//! signs follow the requested zodiac.
//!
//! Unlike the void-of-course engine — where the Moon always outruns every
//! target and Newton iteration converges safely — a mutual pair of slow
//! planets can have a relative speed arbitrarily close to zero (e.g.
//! Jupiter–Saturn near mutual stations), where Newton diverges. The engine
//! therefore samples the signed separation on a uniform 6-hour grid and
//! refines every bracketed sign change by bisection, which is unconditionally
//! convergent.
//!
//! Grid safety (source module docstring): the fastest relative motion is Moon
//! vs retrograde Mercury, ≈ 16.8°/day → ≈ 4.2° per 6-hour step. The smallest
//! gap between adjacent signed aspect targets (with the full minor-aspect
//! vocabulary enabled) is 6° (144° → 150°), so a single step can never jump
//! across two targets. The only crossing a bracket can hide is a
//! there-and-back excursion around one target, which requires a
//! relative-motion reversal inside the step — detected via the endpoint
//! relative speeds and resolved by splitting the interval at its midpoint.
//!
//! # Layering
//!
//! The engine (scan + bisection + segment emission) is generic over
//! [`MundaneEphemeris`]: chart-zodiac `(longitude, speed)` pairs for both the
//! search and the reported state (the source session carries `FLG_SIDEREAL`
//! for a sidereal scan). Unit tests run against closed-form linear stubs
//! while production runs go through [`BackendPairSpeeds`], the
//! [`PositionService`] adapter used by the backend conformance suite. The
//! engine itself performs no I/O and holds no global state.
//!
//! The direct scalar kernel owns selection, grid reuse, refinement and stable
//! second-rounded deduplication. Native adapters supply typed positions and the
//! captured calendar; Python objects never participate in the calculation.
//! Provider failures retain their original cause and the public search context.

#[cfg(test)]
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::backend::{PositionRequest, PositionService};
use crate::configuration::settings::BodyId;
#[cfg(test)]
use crate::foundation::angles::julian_day_from_utc;
use crate::foundation::enums::{Sign, ZodiacType};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::numbers::round_half_even;
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::{Perspective, SiderealMode};

mod estimated;
mod search;

// ---------------------------------------------------------------------------
// Search constants (source `mundane_aspects/utils.py` module level)
// ---------------------------------------------------------------------------

/// Uniform sampling step (days). See the module docstring for the safety
/// argument: the fastest relative motion (≈ 16.8°/day) moves ≈ 4.2° per
/// step, below the smallest 6° gap between adjacent signed targets.
const STEP_DAYS: f64 = 0.25;

/// Bisection iterations: 27 halvings on a 6-hour bracket resolve ~2 ms —
/// far below the 1-second rounding of the ISO output.
const BISECTION_ITERS: usize = 27;

/// Backstop on grid samples per scan (~1,370 years at the 6-hour step —
/// every sample costs one position lookup per requested body); oversized
/// ranges are rejected explicitly, never silently truncated.
const MAX_SAMPLES: usize = 2_000_000;

/// Midpoint-split recursion depth for relative-motion reversals inside a
/// step (source `_MAX_SPLIT_DEPTH`).
const MAX_SPLIT_DEPTH: u8 = 2;

// ---------------------------------------------------------------------------
// Body vocabulary (source `_CANONICAL_ORDER` / `_POINT_IDS` /
// `_DEFAULT_POINTS`)
// ---------------------------------------------------------------------------

/// A mundane-aspect body: source name, native ephemeris id and point
/// vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MundaneBody {
    /// Source body name (`"Moon"` … `"True_North_Lunar_Node"`).
    pub name: &'static str,
    /// Native ephemeris identifier (source `POINT_NUMBER_MAP` values).
    pub id: BodyId,
    /// Point vocabulary for backend requests.
    pub point: AstrologicalPoint,
}

const MOON: MundaneBody = MundaneBody {
    name: "Moon",
    id: BodyId(1),
    point: AstrologicalPoint::Moon,
};
const MERCURY: MundaneBody = MundaneBody {
    name: "Mercury",
    id: BodyId(2),
    point: AstrologicalPoint::Mercury,
};
const VENUS: MundaneBody = MundaneBody {
    name: "Venus",
    id: BodyId(3),
    point: AstrologicalPoint::Venus,
};
const SUN: MundaneBody = MundaneBody {
    name: "Sun",
    id: BodyId(0),
    point: AstrologicalPoint::Sun,
};
const MARS: MundaneBody = MundaneBody {
    name: "Mars",
    id: BodyId(4),
    point: AstrologicalPoint::Mars,
};
const JUPITER: MundaneBody = MundaneBody {
    name: "Jupiter",
    id: BodyId(5),
    point: AstrologicalPoint::Jupiter,
};
const SATURN: MundaneBody = MundaneBody {
    name: "Saturn",
    id: BodyId(6),
    point: AstrologicalPoint::Saturn,
};
const CHIRON: MundaneBody = MundaneBody {
    name: "Chiron",
    id: BodyId(15),
    point: AstrologicalPoint::Chiron,
};
const URANUS: MundaneBody = MundaneBody {
    name: "Uranus",
    id: BodyId(7),
    point: AstrologicalPoint::Uranus,
};
const NEPTUNE: MundaneBody = MundaneBody {
    name: "Neptune",
    id: BodyId(8),
    point: AstrologicalPoint::Neptune,
};
const PLUTO: MundaneBody = MundaneBody {
    name: "Pluto",
    id: BodyId(9),
    point: AstrologicalPoint::Pluto,
};
const MEAN_NODE: MundaneBody = MundaneBody {
    name: "Mean_North_Lunar_Node",
    id: BodyId(10),
    point: AstrologicalPoint::MeanNorthLunarNode,
};
const TRUE_NODE: MundaneBody = MundaneBody {
    name: "True_North_Lunar_Node",
    id: BodyId(11),
    point: AstrologicalPoint::TrueNorthLunarNode,
};

/// Canonical body order (fastest mean geocentric motion first, the
/// traditional aspectarian convention): each emitted event's `point_a` is the
/// pair member that appears earlier here. Also the request vocabulary.
pub const CANONICAL_ORDER: [MundaneBody; 13] = [
    MOON, MERCURY, VENUS, SUN, MARS, JUPITER, SATURN, CHIRON, URANUS, NEPTUNE, PLUTO, MEAN_NODE,
    TRUE_NODE,
];

/// Default scan set: the classical ten minus the Moon (source
/// `_DEFAULT_POINTS`). The Moon perfects every aspect family to every body
/// roughly once per 27.3-day lap (~75 events/month on its own) — noise for
/// most consumers, so it is opt-in by listing it in `points`.
pub const DEFAULT_POINTS: [&str; 9] = [
    "Sun", "Mercury", "Venus", "Mars", "Jupiter", "Saturn", "Uranus", "Neptune", "Pluto",
];

/// Look up a body name in the mundane vocabulary (`None` for unknown names).
pub fn mundane_body(name: &str) -> Option<MundaneBody> {
    CANONICAL_ORDER
        .iter()
        .find(|body| body.name == name)
        .copied()
}

// ---------------------------------------------------------------------------
// Aspect vocabulary (source `_ASPECT_DEGREES` / `_DEFAULT_ASPECTS`)
// ---------------------------------------------------------------------------

/// Longitude-aspect vocabulary (name → exact degrees) from the shared chart
/// defaults (source `DEFAULT_CHART_ASPECTS_SETTINGS` order). Declination
/// aspects (parallel/contra-parallel) are not longitude events and are
/// therefore not in this map — requesting one raises the unknown-aspect
/// error.
pub const ASPECT_DEGREES: [(&str, f64); 11] = [
    ("conjunction", 0.0),
    ("semi-sextile", 30.0),
    ("semi-square", 45.0),
    ("sextile", 60.0),
    ("quintile", 72.0),
    ("square", 90.0),
    ("trine", 120.0),
    ("sesquiquadrate", 135.0),
    ("biquintile", 144.0),
    ("quincunx", 150.0),
    ("opposition", 180.0),
];

/// The five Ptolemaic majors, the default aspect set (source
/// `_DEFAULT_ASPECTS`).
pub const DEFAULT_ASPECTS: [&str; 5] = ["conjunction", "sextile", "square", "trine", "opposition"];

/// Look up an aspect name in the longitude vocabulary (`None` for unknown
/// names, including declination aspects).
pub fn aspect_degrees(name: &str) -> Option<f64> {
    ASPECT_DEGREES
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, degrees)| *degrees)
}

// ---------------------------------------------------------------------------
// Ephemeris contract
// ---------------------------------------------------------------------------

/// Chart-zodiac `(longitude, speed)` pairs backing the mundane scan.
///
/// Both the search and the reported state read the session frame (the source
/// `_lon_speed` carries the enclosing session's `iflag`, `FLG_SIDEREAL` for
/// a sidereal scan). Longitudes are decimal degrees; speeds are
/// degrees/day; failures propagate — the engine never substitutes zeros —
/// and the factory normalizes mid-scan failures into its documented message.
pub trait MundaneEphemeris {
    /// Read one caller-supplied raw body identifier through the same provider.
    ///
    /// The default resolves the canonical body vocabulary and retains the
    /// public position failure context. Adapters may support additional IDs.
    ///
    /// # Errors
    /// Unknown IDs fail explicitly; backend failures preserve their cause.
    fn lon_speed_id(&self, julian_day: f64, id: i32) -> Result<(f64, f64)> {
        let body = CANONICAL_ORDER
            .iter()
            .find(|body| body.id.0 == id)
            .copied()
            .ok_or_else(|| {
                KerykeionError::InvalidConfiguration(format!(
                    "unsupported mundane body identifier: {id}"
                ))
            })?;
        self.lon_speed(julian_day, body).map(|(longitude, speed)| (longitude.rem_euclid(360.0), speed)).map_err(|cause| KerykeionError::ApplicationWithCause {
            message: format!("Mundane aspect search failed at JD {julian_day:.5}: {cause}. This usually means the date falls outside the available ephemeris range; narrow the date range."),
            cause: Box::new(cause),
        })
    }

    /// Proof that the search may skip reads whose outcome is already decided.
    ///
    /// See [`ContinuousMotion`](crate::backend::ContinuousMotion) before forwarding
    /// the proof of another service.
    ///
    /// The scan then reads only the instants at which an aspect may be exact.
    /// Defaults to `None`, which reads every sample in the original order.
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<crate::backend::ContinuousMotion> {
        let _ = (range, complete_reads);
        None
    }

    /// Signed difference in degrees, shared by grid and bisection stages.
    ///
    /// # Errors
    /// An extension's geometry failure propagates without a search wrapper.
    fn difference(&self, a: f64, b: f64) -> Result<f64> {
        Ok(crate::analysis::aspects::difdeg2n(a, b))
    }

    /// Chart-zodiac geocentric ecliptic longitude (degrees) and longitude
    /// speed (degrees/day) at a Julian Day.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError`] when the backend cannot serve the position
    /// (out of range, missing data, ...).
    fn lon_speed(&self, julian_day: f64, body: MundaneBody) -> Result<(f64, f64)>;
}

/// [`MundaneEphemeris`] over a [`PositionService`] backend.
///
/// Issues one geocentric longitude/speed request per lookup with the factory's
/// zodiac/sidereal configuration (mirroring the source session flags plus
/// `FLG_SPEED`). No equatorial position is consumed. No observer, no custom ayanamsa (the
/// `USER` mode is refused upstream).
pub struct BackendPairSpeeds<'a, B: PositionService + ?Sized> {
    /// Engine answering the lookups.
    pub backend: &'a B,
    /// Zodiac of the scan and the reported longitudes.
    pub zodiac: ZodiacType,
    /// Sidereal mode (sidereal charts; never `USER` here).
    pub sidereal: Option<SiderealMode>,
}

impl<B: PositionService + ?Sized> BackendPairSpeeds<'_, B> {
    /// Build a provider over `backend` with the validated chart configuration.
    pub fn new(
        backend: &B,
        zodiac: ZodiacType,
        sidereal: Option<SiderealMode>,
    ) -> BackendPairSpeeds<'_, B> {
        BackendPairSpeeds {
            backend,
            zodiac,
            sidereal,
        }
    }
}

impl<B: PositionService + ?Sized> MundaneEphemeris for BackendPairSpeeds<'_, B> {
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<crate::backend::ContinuousMotion> {
        self.backend.continuous_motion(range, complete_reads)
    }

    fn lon_speed(&self, julian_day: f64, body: MundaneBody) -> Result<(f64, f64)> {
        self.backend.ecliptic_longitude_speed(&PositionRequest {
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
        })
    }
}

// ---------------------------------------------------------------------------
// Output models
// ---------------------------------------------------------------------------

/// An exact aspect between two transiting bodies, at a Julian Day (UT).
///
/// Source: the frozen dataclass `MundaneAspectEvent` in
/// `mundane_aspects/utils.py` (`point_a`, `point_b`, `aspect`, `degrees`,
/// `julian_day`).
#[derive(Debug, Clone, PartialEq)]
pub struct MundaneAspectEvent {
    /// First body (canonical fast-to-slow order).
    pub point_a: String,
    /// Second body.
    pub point_b: String,
    /// Aspect name, e.g. `"square"`.
    pub aspect: String,
    /// The aspect's exact angle in degrees.
    pub degrees: f64,
    /// Julian Day (UT) of the exact perfection.
    pub julian_day: f64,
}

/// A single exact mundane aspect between two transiting bodies.
///
/// Source: `MundaneAspectModel` (`point_a`, `point_b`, `aspect`,
/// `aspect_degrees`, `julian_day`, `iso_utc`, `point_a_longitude`,
/// `point_b_longitude`, `point_a_sign`, `point_b_sign`,
/// `point_a_retrograde`, `point_b_retrograde` — same field names and order).
/// Stored numeric and boolean scalars reuse the shared non-strict field reader.
/// Signs retain their exact enum admission, while the other labels stay free
/// text; scan vocabularies and computed longitude domains are unchanged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MundaneAspect {
    /// First body (canonical fast-to-slow order).
    pub point_a: String,
    /// Second body.
    pub point_b: String,
    /// Aspect name, e.g. `"square"`.
    pub aspect: String,
    /// The aspect's exact angle in degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub aspect_degrees: f64,
    /// Julian Day (UT) of the exact perfection.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub julian_day: f64,
    /// ISO 8601 UTC datetime of the exact perfection.
    pub iso_utc: String,
    /// Ecliptic longitude of `point_a` at the event (requested zodiac).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub point_a_longitude: f64,
    /// Ecliptic longitude of `point_b` at the event (requested zodiac).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub point_b_longitude: f64,
    /// Sign of `point_a` at the event.
    pub point_a_sign: Sign,
    /// Sign of `point_b` at the event.
    pub point_b_sign: Sign,
    /// True if `point_a` is retrograde at the event.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub point_a_retrograde: bool,
    /// True if `point_b` is retrograde at the event.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub point_b_retrograde: bool,
}

/// Ordered list of mundane aspects within a Julian Day range.
///
/// Source: `MundaneAspectsCollectionModel` (`start_jd`, `end_jd`,
/// `aspects`). Stored bounds reuse the shared scalar reader without invoking
/// search validation, sorting or deduplication; all three fields stay required.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MundaneAspectsCollection {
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
    /// Aspects in chronological order.
    pub aspects: Vec<MundaneAspect>,
}

// ---------------------------------------------------------------------------
// Zodiac validation (source `mundane_aspects/factory.py::_validate_zodiac`)
// ---------------------------------------------------------------------------

/// Validated zodiac configuration for the mundane scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZodiacConfig {
    /// Tropical or sidereal scanned longitudes.
    pub zodiac: ZodiacType,
    /// Ayanamsa for sidereal runs (never `USER` here).
    pub sidereal: Option<SiderealMode>,
}

/// Selection of points, aspects and zodiac frame for a range scan.
#[derive(Clone, Copy, Debug)]
pub struct MundaneSearchOptions<'a> {
    /// Planet names. Omitting the list selects the nine default planets.
    pub points: Option<&'a [&'a str]>,
    /// Longitude aspect names. Omitting the list selects the five major aspects.
    pub aspects: Option<&'a [&'a str]>,
    /// Display frame for the reported longitudes and signs.
    pub zodiac: ZodiacType,
    /// Required for sidereal searches. USER mode requires an unsupported custom epoch.
    pub sidereal: Option<SiderealMode>,
}

impl Default for MundaneSearchOptions<'_> {
    fn default() -> Self {
        Self {
            points: None,
            aspects: None,
            zodiac: ZodiacType::Tropical,
            sidereal: None,
        }
    }
}

/// Select the chart frame for reported longitudes. Tropical searches ignore
/// the mode. Sidereal searches require a mode with a defined epoch.
///
/// # Errors
/// Returns an error when the sidereal mode is absent or needs a custom epoch.
pub fn validate_zodiac(zodiac: ZodiacType, sidereal: Option<SiderealMode>) -> Result<ZodiacConfig> {
    let sidereal = crate::techniques::predictive::search_sidereal_mode(
        zodiac,
        sidereal,
        "MundaneAspectFactory",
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
///
/// Proleptic Gregorian fields for every instant (the source decomposes with
/// `ephe.revjul` in `GREG_CAL`, never the Julian branch — so a BCE *event*
/// timestamp is standards-conformant). Rounds to the nearest second; an
/// instant that rounds up to 24:00:00 rolls over to 00:00:00 of the next
/// calendar day rather than clamping. Negative (BCE) years carry an
/// extended-year sign; the suffix is always `Z`.
///
/// # Errors
/// Propagates the canonical calendar failure for nonfinite UT Julian days or
/// dates whose civil year exceeds native i32 capacity; no fallback is emitted.
#[cfg(test)]
fn jd_to_iso_utc(jd: f64) -> Result<String> {
    crate::techniques::predictive::jd_to_iso_utc(jd)
}

// ---------------------------------------------------------------------------
// Mundane engine (source `_lon_speed` / `_signed_targets` /
// `_bisect_aspect` / `_emit_targets_in_segment` / `scan_mundane_aspects`)
// ---------------------------------------------------------------------------

/// Every exact aspect between distinct body pairs within
/// `[start_jd, end_jd]` (source `scan_mundane_aspects`).
///
/// `bodies` are `(name, body)` pairs, already in canonical order — each
/// emitted event keeps `point_a` = the earlier entry. `aspects` are
/// `(name, degrees)` pairs to search for.
///
/// Returns chronologically ordered, deduplicated events. Dedupe absorbs
/// grid-boundary double hits (exact node hits, or two adjacent brackets
/// converging on the same instant): identity is the pair + aspect + the
/// second-rounded instant.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] when the range is too large to
/// scan, or when a provider lookup fails mid-scan (normalized scan message).
pub fn scan_mundane_aspects<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    start_jd: f64,
    end_jd: f64,
    bodies: &[(String, MundaneBody)],
    aspects: &[(String, f64)],
) -> Result<Vec<MundaneAspectEvent>> {
    search::scan(ephemeris, start_jd, end_jd, bodies, aspects)
}

/// Scan ordered raw names/IDs through the same scalar engine as the factory.
/// Unlike factory selection, this utility does not restrict caller body names.
///
/// # Errors
/// Returns the sample cap or original typed provider/geometry failure.
pub fn scan_mundane_aspects_raw<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    start: f64,
    end: f64,
    bodies: &[(String, i32)],
    aspects: &[(String, f64)],
) -> Result<Vec<MundaneAspectEvent>> {
    search::scan_raw(ephemeris, start, end, bodies, aspects)
}

// ---------------------------------------------------------------------------
// Request resolution (source `from_julian_day` validation)
// ---------------------------------------------------------------------------

/// Find exact mundane (planet-to-planet) aspects within a date range,
/// ordered chronologically.
///
/// Source: `MundaneAspectFactory`. The pin's class-docstring example needs
/// a backend. The doctest below exercises the scan with a stub backend.
///
/// Example:
///
/// ```rust
/// use kerykeion_core::sky::mundane_aspects::{MundaneAspectFactory, MundaneBody, MundaneEphemeris, MundaneSearchOptions};
/// use kerykeion_core::foundation::error::KerykeionError;
///
/// struct Linear {
///     jupiter_lon: f64,
///     saturn_lon: f64,
/// }
/// impl MundaneEphemeris for Linear {
///     fn lon_speed(&self, jd: f64, body: MundaneBody) -> Result<(f64, f64), KerykeionError> {
///         // Jupiter laps Saturn: one conjunction per 20 years.
///         let t = jd - 2461000.5;
///         match body.name {
///             "Jupiter" => Ok(((260.0 + 0.08309 * t).rem_euclid(360.0), 0.08309)),
///             "Saturn" => Ok(((260.5 + 0.03337 * t).rem_euclid(360.0), 0.03337)),
///             _ => Err(KerykeionError::InvalidConfiguration("stub covers two bodies".into())),
///         }
///     }
/// }
/// let engine = Linear { jupiter_lon: 0.0, saturn_lon: 0.0 };
/// let found = MundaneAspectFactory::scan(
///     &engine, 2461000.5, 2461000.5 + 400.0,
///     MundaneSearchOptions {
///         points: Some(&["Jupiter", "Saturn"]),
///         aspects: Some(&["conjunction"]),
///         ..Default::default()
///     },
/// )
/// .unwrap();
/// assert_eq!(found.aspects.len(), 1);
/// assert_eq!(found.aspects[0].aspect, "conjunction");
/// ```
pub struct MundaneAspectFactory;

impl MundaneAspectFactory {
    /// Admit both UTC bounds through the shared ISO parser and diagnostic owner.
    /// Date-only upper bounds include the complete final day.
    ///
    /// # Errors
    /// Returns the public range context with the parser's original ValueError.
    pub fn iso_range_bounds(start: &str, end: &str) -> Result<(f64, f64)> {
        use chrono::{Datelike, Timelike};
        let parse = |text| -> Result<chrono::NaiveDateTime> {
            let moment = crate::foundation::time::parse_iso_display_fields(
                text,
                crate::foundation::time::IsoDisplayProfile::Python314,
            )?;
            if moment.offset_microseconds.is_some() {
                moment.naive_utc()
            } else {
                Ok(moment.civil)
            }
        };
        let (start_dt, mut end_dt) = (|| -> Result<_> { Ok((parse(start)?, parse(end)?)) })()
            .map_err(|cause| KerykeionError::ApplicationWithCause {
                message: format!(
                    "Invalid ISO date/datetime for mundane aspect range (start_date={}, end_date={}): {cause}",
                    crate::foundation::utilities::python_repr_str(start), crate::foundation::utilities::python_repr_str(end),
                ), cause: Box::new(cause),
            })?;
        if crate::techniques::predictive::is_iso_date_only(end) {
            end_dt = end_dt
                .date()
                .and_hms_micro_opt(23, 59, 59, 999999)
                .ok_or_else(|| KerykeionError::InvalidDateTime("date value out of range".into()))?;
        }
        let jd = |v: chrono::NaiveDateTime| {
            crate::foundation::angles::julian_day_from_utc(
                v.year(),
                v.month() as u8,
                v.day() as u8,
                v.hour() as u8,
                v.minute() as u8,
                v.second() as u8,
                v.nanosecond(),
            )
        };
        Ok((jd(start_dt), jd(end_dt)))
    }

    /// Scan a captured typed provider and calendar with deferred session setup.
    /// Empty ranges or selections perform no setup or position calculation.
    ///
    /// # Errors
    /// Preserves declared selection/zodiac errors and the actual provider cause.
    pub fn from_julian_day_with_calendar<E: MundaneEphemeris + ?Sized>(
        ephemeris: &E,
        start: f64,
        end: f64,
        options: MundaneSearchOptions<'_>,
        calendar: &dyn crate::techniques::progressions::ProgressionCalendar,
        configure: Option<&dyn Fn(ZodiacConfig) -> Result<()>>,
    ) -> Result<MundaneAspectsCollection> {
        search::from_jd_with_calendar(ephemeris, start, end, options, calendar, configure)
    }

    /// Find mundane aspects between two ISO date(time) strings (treated as
    /// UTC) through any [`MundaneEphemeris`].
    ///
    /// Naive inputs are read as UTC; offset-aware inputs convert to UTC
    /// first. A date-only *start* starts at 00:00 UTC; a date-only *end*
    /// widens through the end of its UTC day. An inverted range yields no
    /// events.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] with the source template for
    /// unparseable bounds (single-quote `!r` rendering of the range, as in
    /// the source), and as `from_julian_day` for contract/backend
    /// failures.
    pub fn from_iso_range<E: MundaneEphemeris + ?Sized>(
        ephemeris: &E,
        start_date: &str,
        end_date: &str,
        options: MundaneSearchOptions<'_>,
    ) -> Result<MundaneAspectsCollection> {
        let (start_jd, end_jd) = Self::iso_range_bounds(start_date, end_date)?;
        Self::from_julian_day(ephemeris, start_jd, end_jd, options)
    }

    /// Find all mundane aspects in `[start_jd, end_jd]`, ordered
    /// chronologically, through any [`MundaneEphemeris`].
    ///
    /// `None` points select the default nine (Moon opt-in); an explicit
    /// empty list scans nothing. `None` aspects select the five Ptolemaic
    /// majors. An inverted range, fewer than two bodies, or an empty aspect
    /// list yields an empty collection. The scan never returns silently
    /// truncated results: oversized ranges are refused explicitly rather
    /// than scanned partially. Event times are zodiac-independent;
    /// longitudes/signs follow the request.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] for an invalid zodiac
    /// configuration, non-finite bounds, unknown names, an oversized range,
    /// or a mid-scan backend failure (normalized scan message).
    pub fn from_julian_day<E: MundaneEphemeris + ?Sized>(
        ephemeris: &E,
        start_jd: f64,
        end_jd: f64,
        options: MundaneSearchOptions<'_>,
    ) -> Result<MundaneAspectsCollection> {
        Self::scan(ephemeris, start_jd, end_jd, options)
    }

    /// Core scan shared by both entry points (kept separate so the range
    /// template of `from_iso_range` and the bound contract of
    /// `from_julian_day` stay individually testable).
    pub fn scan<E: MundaneEphemeris + ?Sized>(
        ephemeris: &E,
        start_jd: f64,
        end_jd: f64,
        options: MundaneSearchOptions<'_>,
    ) -> Result<MundaneAspectsCollection> {
        search::from_jd(ephemeris, start_jd, end_jd, options)
    }

    /// Find mundane aspects through a [`PositionService`] backend.
    ///
    /// Convenience wrapper: validates the zodiac, builds the
    /// [`BackendPairSpeeds`] adapter and runs [`Self::scan`].
    pub fn from_julian_day_backend<B: PositionService + ?Sized>(
        backend: &B,
        start_jd: f64,
        end_jd: f64,
        options: MundaneSearchOptions<'_>,
    ) -> Result<MundaneAspectsCollection> {
        let config = validate_zodiac(options.zodiac, options.sidereal)?;
        let provider = BackendPairSpeeds::new(backend, config.zodiac, config.sidereal);
        Self::scan(&provider, start_jd, end_jd, options)
    }

    /// ISO-range scan through a [`PositionService`] backend.
    pub fn from_iso_range_backend<B: PositionService + ?Sized>(
        backend: &B,
        start_date: &str,
        end_date: &str,
        options: MundaneSearchOptions<'_>,
    ) -> Result<MundaneAspectsCollection> {
        let config = validate_zodiac(options.zodiac, options.sidereal)?;
        let provider = BackendPairSpeeds::new(backend, config.zodiac, config.sidereal);
        Self::from_iso_range(&provider, start_date, end_date, options)
    }
}

/// Build the public model for an event: one position lookup per body
/// (source `MundaneAspectFactory._build`): longitudes round to 6 decimals,
/// signs read the `SIGN_CODES` floor-division slots, retrograde flags read
/// negative speeds.
#[cfg(test)]
fn build_model<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    event: &MundaneAspectEvent,
) -> Result<MundaneAspect> {
    search::build(ephemeris, event)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Closed-form linear stub: constant speeds, exact crossing times known
    /// analytically. Longitudes wrap into 0–360 like the engine expects.
    struct Linear {
        bodies: HashMap<&'static str, (f64, f64)>,
        origin: f64,
        fail: bool,
    }

    impl Linear {
        fn new(origin: f64, speeds: &[(&'static str, f64, f64)]) -> Self {
            Linear {
                bodies: speeds
                    .iter()
                    .map(|(name, lon0, speed)| (*name, (*lon0, *speed)))
                    .collect(),
                origin,
                fail: false,
            }
        }
    }

    impl MundaneEphemeris for Linear {
        fn lon_speed(&self, julian_day: f64, body: MundaneBody) -> Result<(f64, f64)> {
            if self.fail {
                return Err(KerykeionError::InvalidConfiguration("stub blackout".into()));
            }
            let (lon0, speed) = self.bodies[body.name];
            Ok((
                (lon0 + speed * (julian_day - self.origin)).rem_euclid(360.0),
                speed,
            ))
        }
    }

    fn bodies_of(names: &[&str]) -> Vec<(String, MundaneBody)> {
        names
            .iter()
            .map(|n| ((*n).to_owned(), mundane_body(n).unwrap()))
            .collect()
    }

    fn aspects_of(names: &[&str]) -> Vec<(String, f64)> {
        names
            .iter()
            .map(|n| ((*n).to_owned(), aspect_degrees(n).unwrap()))
            .collect()
    }

    #[test]
    fn checked_timestamp_failure_propagates_from_aspect_model() {
        let provider = Linear::new(0.0, &[("Sun", 10.0, 0.0), ("Moon", 10.0, 0.0)]);
        let mut event = MundaneAspectEvent {
            point_a: "Sun".into(),
            point_b: "Moon".into(),
            aspect: "conjunction".into(),
            degrees: 0.0,
            julian_day: 1e100,
        };
        assert!(build_model(&provider, &event).is_err());
        event.julian_day = 2451545.0;
        assert_eq!(
            build_model(&provider, &event).unwrap().iso_utc,
            "2000-01-01T12:00:00Z"
        );
    }

    #[test]
    fn forward_conjunction_time_is_exact() {
        // Jupiter laps Saturn at 0.04972°/day from 0.5° behind: conjunction
        // 10.056 days after the origin.
        let engine = Linear::new(
            2461000.5,
            &[("Jupiter", 260.0, 0.08309), ("Saturn", 260.5, 0.03337)],
        );
        let events = scan_mundane_aspects(
            &engine,
            2461000.5,
            2461000.5 + 30.0,
            &bodies_of(&["Jupiter", "Saturn"]),
            &aspects_of(&["conjunction"]),
        )
        .unwrap();
        assert_eq!(events.len(), 1);
        let expected = 2461000.5 + 0.5 / (0.08309 - 0.03337);
        assert!((events[0].julian_day - expected).abs() < 1e-6);
        assert_eq!(events[0].point_a, "Jupiter");
        assert_eq!(events[0].point_b, "Saturn");
    }

    #[test]
    fn sextile_finds_both_signed_targets() {
        // Separation drifts +1°/day from 59°: +60° at t=1, never −60°.
        let engine = Linear::new(2461000.5, &[("Mercury", 59.0, 1.0), ("Venus", 0.0, 0.0)]);
        let events = scan_mundane_aspects(
            &engine,
            2461000.5,
            2461000.5 + 5.0,
            &bodies_of(&["Mercury", "Venus"]),
            &aspects_of(&["sextile"]),
        )
        .unwrap();
        assert_eq!(events.len(), 1);
        assert!((events[0].julian_day - 2461001.5).abs() < 1e-6);
    }

    #[test]
    fn wrap_crossing_is_found() {
        // A at 359° moving +2°/day, B fixed at 1°: conjunction at t=1
        // through the 0° seam (never via a raw subtraction).
        let engine = Linear::new(2461000.5, &[("Mercury", 359.0, 2.0), ("Venus", 1.0, 0.0)]);
        let events = scan_mundane_aspects(
            &engine,
            2461000.5,
            2461000.5 + 5.0,
            &bodies_of(&["Mercury", "Venus"]),
            &aspects_of(&["conjunction"]),
        )
        .unwrap();
        assert_eq!(events.len(), 1);
        assert!((events[0].julian_day - 2461001.5).abs() < 1e-6);
    }

    #[test]
    fn antipode_wrap_is_not_a_crossing() {
        // Separation swings 179° → −179° through the antipode of a 0°
        // target: the combined swing exceeds 180°, so no event.
        let engine = Linear::new(2461000.5, &[("Mercury", 179.0, 1.0), ("Venus", 0.0, 0.0)]);
        // One 6-hour step moves 0.25°: hand-roll a single segment whose
        // endpoints straddle the antipode instead of scanning.
        let mut out = Vec::new();
        search::segment(
            &engine,
            search::AspectPair {
                names: ["Mercury", "Venus"],
                ids: [MERCURY.id.0, VENUS.id.0],
                smooth: None,
            },
            search::AspectSample {
                day: 2461000.5,
                separation: 179.9,
                relative_speed: 1.0,
            },
            search::AspectSample {
                day: 2461000.75,
                separation: -179.9,
                relative_speed: 1.0,
            },
            &aspects_of(&["conjunction"]),
            &mut out,
            0,
        )
        .unwrap();
        assert!(out.is_empty());
    }

    #[test]
    fn grid_node_hit_emits_once_after_dedupe() {
        // Conjunction exactly on a grid node (t=2.0): both adjacent
        // intervals emit it; the scan dedupes to one.
        let engine = Linear::new(2461000.5, &[("Mercury", 0.0, 1.0), ("Venus", 1.0, 0.5)]);
        let events = scan_mundane_aspects(
            &engine,
            2461000.5,
            2461000.5 + 3.0,
            &bodies_of(&["Mercury", "Venus"]),
            &aspects_of(&["conjunction"]),
        )
        .unwrap();
        assert_eq!(events.len(), 1);
        assert!((events[0].julian_day - 2461002.5).abs() < 1e-9);
    }

    #[test]
    fn reversal_split_finds_hidden_recrossing() {
        // Relative speed flips sign inside one step while the endpoints
        // show no sign change for a 90° target: the midpoint split must
        // still emit both crossings. Piecewise stub: A advances to 91°
        // at mid-step then retreats.
        struct Mountain;
        impl MundaneEphemeris for Mountain {
            fn lon_speed(&self, jd: f64, body: MundaneBody) -> Result<(f64, f64)> {
                let t = jd - 2461000.5;
                let (lon, speed) = match body.name {
                    "Mercury" => {
                        if t <= 0.125 {
                            (89.0 + 16.0 * t, 16.0)
                        } else {
                            (91.0 - 16.0 * (t - 0.125), -16.0)
                        }
                    }
                    _ => (0.0, 0.0),
                };
                Ok((lon.rem_euclid(360.0), speed))
            }
        }
        let engine = Mountain;
        // Through the full scan (with its second-rounded dedupe) the hidden
        // there-and-back excursion yields exactly two square perfections;
        // the raw segment emission holds a third boundary double-hit at the
        // shared midpoint that the dedupe absorbs.
        let events = scan_mundane_aspects(
            &engine,
            2461000.5,
            2461000.75,
            &bodies_of(&["Mercury", "Venus"]),
            &aspects_of(&["square"]),
        )
        .unwrap();
        assert_eq!(events.len(), 2);
        assert!(events[0].julian_day < events[1].julian_day);
    }

    #[test]
    fn bisect_exact_zero_returns_midpoint() {
        // Symmetric conjunction at the bracket midpoint: the exact-zero
        // early return hits.
        let engine = Linear::new(2461000.5, &[("Mercury", 359.0, 2.0), ("Venus", 1.0, 0.0)]);
        let jd = search::bisect(&engine, MERCURY, VENUS, 2461000.5, 2461002.5, 0.0).unwrap();
        assert!((jd - 2461001.5).abs() < 1e-9);
    }

    #[test]
    fn canonical_order_fixes_point_roles() {
        // Caller lists slow-before-fast: the event still names Jupiter
        // (faster) as point_a.
        let engine = Linear::new(
            2461000.5,
            &[("Jupiter", 260.0, 0.08309), ("Saturn", 260.5, 0.03337)],
        );
        let found = MundaneAspectFactory::scan(
            &engine,
            2461000.5,
            2461000.5 + 30.0,
            MundaneSearchOptions {
                points: Some(&["Saturn", "Jupiter"]),
                aspects: Some(&["conjunction"]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(found.aspects.len(), 1);
        assert_eq!(found.aspects[0].point_a, "Jupiter");
        assert_eq!(found.aspects[0].point_b, "Saturn");
    }

    #[test]
    fn empty_and_inverted_scans_are_empty() {
        let engine = Linear::new(
            2461000.5,
            &[("Jupiter", 260.0, 0.08309), ("Saturn", 260.5, 0.03337)],
        );
        let empty = MundaneAspectFactory::scan(
            &engine,
            2461000.5,
            2461030.5,
            MundaneSearchOptions {
                points: Some(&[]),
                aspects: Some(&["conjunction"]),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(empty.aspects.is_empty());
        let inverted = MundaneAspectFactory::scan(
            &engine,
            2461030.5,
            2461000.5,
            MundaneSearchOptions::default(),
        )
        .unwrap();
        assert!(inverted.aspects.is_empty());
        assert!(inverted.end_jd < inverted.start_jd);
    }

    #[test]
    fn unknown_names_reproduce_source_texts() {
        assert_eq!(
            MundaneAspectFactory::from_julian_day(
                &Linear::new(0.0, &[]),
                0.0,
                0.0,
                MundaneSearchOptions {
                    points: Some(&["Mars", "Pluto2"]),
                    aspects: None,
                    ..Default::default()
                }
            )
            .unwrap_err()
            .to_string(),
            "Unknown points: Pluto2. Valid: Moon, Mercury, Venus, Sun, Mars, Jupiter, Saturn, Chiron, Uranus, Neptune, Pluto, Mean_North_Lunar_Node, True_North_Lunar_Node"
        );
        assert_eq!(
            MundaneAspectFactory::from_julian_day(
                &Linear::new(0.0, &[]),
                0.0,
                0.0,
                MundaneSearchOptions {
                    points: None,
                    aspects: Some(&["square", "parallel"]),
                    ..Default::default()
                }
            )
            .unwrap_err()
            .to_string(),
            "Unknown aspects: parallel. Valid: conjunction, semi-sextile, semi-square, sextile, quintile, square, trine, sesquiquadrate, biquintile, quincunx, opposition"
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
            "sidereal_mode='USER' requires custom ayanamsha parameters, which MundaneAspectFactory does not accept."
        );
        assert_eq!(
            crate::foundation::systems::parse_search_zodiac("Sidereal", Some("BOGUS"))
                .unwrap_err()
                .to_string(),
            "Unknown sidereal_mode: 'BOGUS'."
        );
    }

    #[test]
    fn bounds_and_size_guards_are_verbatim() {
        let engine = Linear::new(2461000.5, &[("Jupiter", 0.0, 0.08), ("Saturn", 0.0, 0.03)]);
        assert_eq!(
            MundaneAspectFactory::scan(
                &engine,
                f64::NAN,
                2461000.5,
                MundaneSearchOptions::default()
            )
            .unwrap_err()
            .to_string(),
            "start_jd must be a finite number"
        );
        assert_eq!(
            MundaneAspectFactory::scan(&engine, 0.0, 20_000_000.0, MundaneSearchOptions::default())
                .unwrap_err()
                .to_string(),
            "Date range too large to scan at the current resolution (> 2000000 samples). Narrow the date range."
        );
    }

    #[test]
    fn mid_scan_failure_uses_template() {
        let mut engine = Linear::new(2461000.5, &[("Jupiter", 0.0, 0.08), ("Saturn", 0.0, 0.03)]);
        engine.fail = true;
        let err = MundaneAspectFactory::scan(
            &engine,
            2461000.5,
            2461010.5,
            MundaneSearchOptions {
                points: Some(&["Jupiter", "Saturn"]),
                aspects: Some(&["conjunction"]),
                ..Default::default()
            },
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.starts_with("Mundane aspect search failed at JD "),
            "{err}"
        );
        assert!(err.ends_with("narrow the date range."), "{err}");
    }

    #[test]
    fn iso_range_template_and_date_only_widening() {
        let engine = Linear::new(2461000.5, &[("Mercury", 0.0, 1.0), ("Venus", 0.5, 0.0)]);
        let err = MundaneAspectFactory::from_iso_range(
            &engine,
            "not-a-date",
            "2026-02-01",
            MundaneSearchOptions {
                points: None,
                aspects: None,
                ..Default::default()
            },
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.starts_with(
                "Invalid ISO date/datetime for mundane aspect range (start_date='not-a-date', end_date='2026-02-01'): "
            ),
            "{err}"
        );
        // Conjunction at 2026-01-01T12:00Z: a date-only end on the same day
        // still contains it (end-of-day widening).
        let origin = julian_day_from_utc(2026, 1, 1, 0, 0, 0, 0);
        let dated_engine = Linear::new(origin, &[("Mercury", 0.0, 1.0), ("Venus", 0.5, 0.0)]);
        let dated = MundaneAspectFactory::from_iso_range(
            &dated_engine,
            "2026-01-01",
            "2026-01-01",
            MundaneSearchOptions {
                points: Some(&["Mercury", "Venus"]),
                aspects: Some(&["conjunction"]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(dated.aspects.len(), 1);
        assert!(dated.aspects[0].iso_utc.starts_with("2026-01-01T12:00"));
    }

    #[test]
    fn model_fields_follow_source_order_and_rounding() {
        // Conjunction at t=2 with A=4°/day from 0°, B fixed at 8°.
        let engine = Linear::new(2461000.5, &[("Mercury", 0.0, 4.0), ("Venus", 8.0, 0.0)]);
        let found = MundaneAspectFactory::scan(
            &engine,
            2461000.5,
            2461010.5,
            MundaneSearchOptions {
                points: Some(&["Mercury", "Venus"]),
                aspects: Some(&["conjunction"]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(found.aspects.len(), 1);
        let event = &found.aspects[0];
        assert_eq!(event.aspect_degrees, 0.0);
        assert_eq!(event.iso_utc, jd_to_iso_utc(event.julian_day).unwrap());
        assert_eq!(event.point_a_sign, event.point_b_sign);
        assert!(!event.point_a_retrograde && !event.point_b_retrograde);
        // Retrograde flag follows the sign of the stub speed.
        let retro = Linear::new(2461000.5, &[("Mercury", 10.0, -1.0), ("Venus", 8.0, 0.0)]);
        let back = MundaneAspectFactory::scan(
            &retro,
            2461000.5,
            2461010.5,
            MundaneSearchOptions {
                points: Some(&["Mercury", "Venus"]),
                aspects: Some(&["conjunction"]),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(back.aspects[0].point_a_retrograde);
    }

    #[test]
    fn second_rounded_dedupe_key_absorbs_subsecond_copies() {
        // Two events 0.4 s apart share the bankers-rounded second key.
        let jd = 2461000.5;
        let key = |offset: f64| round_half_even((jd + offset) * 86_400.0, 0) as i64;
        assert_eq!(key(0.0), key(0.4 / 86_400.0));
    }

    #[test]
    fn bce_timestamp_carries_extended_year() {
        assert!(jd_to_iso_utc(1720000.5).unwrap().starts_with('-'));
    }
}

#[cfg(test)]
mod stored_model_admission {
    use super::{MundaneAspect, MundaneAspectsCollection};
    use serde_json::{Value, json};

    /// Required owned metadata, without invoking the search or ephemeris.
    fn aspect_document() -> Value {
        json!({
            "point_a":"owned first body","point_b":"owned second body","aspect":"free aspect label",
            "aspect_degrees":45.5,"julian_day":1.25,"iso_utc":"owned timestamp",
            "point_a_longitude":-1.25,"point_b_longitude":361.5,
            "point_a_sign":"Ari","point_b_sign":"Pis",
            "point_a_retrograde":true,"point_b_retrograde":false
        })
    }

    #[test]
    fn stored_mundane_aspect_admits_all_ordinary_scalars_and_free_text() {
        let mut raw = aspect_document();
        let mut expected = raw.clone();
        for (field, supplied, number) in [
            ("aspect_degrees", json!(" 4_5.5 "), 45.5),
            ("julian_day", json!(true), 1.0),
            ("point_a_longitude", json!("-1.25"), -1.25),
            ("point_b_longitude", json!("3.615e2"), 361.5),
        ] {
            raw[field] = supplied;
            expected[field] = json!(number);
        }
        raw["point_a_retrograde"] = json!("TrUe");
        raw["point_b_retrograde"] = json!(0);
        let aspect: MundaneAspect = serde_json::from_value(raw).unwrap();
        assert_eq!(serde_json::to_value(&aspect).unwrap(), expected);
        assert_eq!(
            serde_json::from_value::<MundaneAspect>(expected).unwrap(),
            aspect
        );
        for field in ["point_a_retrograde", "point_b_retrograde"] {
            for (supplied, expected) in [(json!("off"), false), (json!(1), true)] {
                let mut raw = aspect_document();
                raw[field] = supplied;
                let aspect: MundaneAspect = serde_json::from_value(raw).unwrap();
                assert_eq!(
                    serde_json::to_value(aspect).unwrap()[field],
                    json!(expected)
                );
            }
        }
        for field in ["point_a", "point_b", "aspect", "iso_utc"] {
            let mut raw = aspect_document();
            raw[field] = json!("");
            let aspect: MundaneAspect = serde_json::from_value(raw).unwrap();
            assert_eq!(serde_json::to_value(aspect).unwrap()[field], json!(""));
        }
    }

    #[test]
    fn stored_mundane_collection_retains_bounds_order_duplicates_and_nested_scalars() {
        let mut first = aspect_document();
        first["julian_day"] = json!("1.25");
        first["point_a_retrograde"] = json!("off");
        let mut second = aspect_document();
        second["point_a"] = json!("another owned body");
        second["julian_day"] = json!(false);
        let raw = json!({"start_jd":" 2_0 ","end_jd":false,
            "aspects":[first.clone(),second,first]});
        let collection: MundaneAspectsCollection = serde_json::from_value(raw).unwrap();
        assert_eq!((collection.start_jd, collection.end_jd), (20.0, 0.0));
        assert_eq!(collection.aspects.len(), 3);
        assert_eq!(collection.aspects[0], collection.aspects[2]);
        assert_eq!(collection.aspects[1].point_a, "another owned body");
        assert_eq!(collection.aspects[1].julian_day, 0.0);
        assert!(!collection.aspects[0].point_a_retrograde);
        let canonical = serde_json::to_value(&collection).unwrap();
        assert_eq!(canonical["aspects"][0]["julian_day"], json!(1.25));
        assert_eq!(
            serde_json::from_value::<MundaneAspectsCollection>(canonical).unwrap(),
            collection
        );
        let empty: MundaneAspectsCollection =
            serde_json::from_value(json!({"start_jd":0.0,"end_jd":0.0,"aspects":[]})).unwrap();
        assert!(empty.aspects.is_empty());
    }

    #[test]
    fn stored_mundane_models_keep_required_null_shape_and_existing_sign_literals() {
        let aspect = aspect_document();
        let collection = json!({"start_jd":0.0,"end_jd":0.0,"aspects":[]});
        for (base, fields, leaf) in [
            (
                &aspect,
                &[
                    "point_a",
                    "point_b",
                    "aspect",
                    "aspect_degrees",
                    "julian_day",
                    "iso_utc",
                    "point_a_longitude",
                    "point_b_longitude",
                    "point_a_sign",
                    "point_b_sign",
                    "point_a_retrograde",
                    "point_b_retrograde",
                ][..],
                true,
            ),
            (&collection, &["start_jd", "end_jd", "aspects"][..], false),
        ] {
            for field in fields {
                let decode_error = |raw| {
                    if leaf {
                        serde_json::from_value::<MundaneAspect>(raw).unwrap_err()
                    } else {
                        serde_json::from_value::<MundaneAspectsCollection>(raw).unwrap_err()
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
        for field in ["point_a_sign", "point_b_sign"] {
            for sign in crate::foundation::enums::Sign::ORDERED {
                let mut raw = aspect.clone();
                raw[field] = json!(sign.code());
                let model: MundaneAspect = serde_json::from_value(raw).unwrap();
                assert_eq!(
                    serde_json::to_value(model).unwrap()[field],
                    json!(sign.code())
                );
            }
            for invalid in [json!("ari"), json!("Ari "), json!(""), json!(false)] {
                let mut raw = aspect.clone();
                raw[field] = invalid;
                assert!(serde_json::from_value::<MundaneAspect>(raw).is_err());
            }
        }
        for field in [
            "aspect_degrees",
            "julian_day",
            "point_a_longitude",
            "point_b_longitude",
        ] {
            for invalid in [json!("bad"), json!("inf"), json!([]), json!({})] {
                let mut raw = aspect.clone();
                raw[field] = invalid;
                assert!(serde_json::from_value::<MundaneAspect>(raw).is_err());
            }
        }
        for field in ["point_a_retrograde", "point_b_retrograde"] {
            for invalid in [json!(" true "), json!(2), json!([])] {
                let mut raw = aspect.clone();
                raw[field] = invalid;
                assert!(serde_json::from_value::<MundaneAspect>(raw).is_err());
            }
        }
        for field in ["point_a", "point_b", "aspect", "iso_utc"] {
            let mut raw = aspect.clone();
            raw[field] = json!(false);
            assert!(serde_json::from_value::<MundaneAspect>(raw).is_err());
        }
        for field in ["start_jd", "end_jd"] {
            let mut raw = collection.clone();
            raw[field] = json!("bad");
            assert!(serde_json::from_value::<MundaneAspectsCollection>(raw).is_err());
        }
        for invalid in [Value::Null, json!({}), json!([null])] {
            let mut raw = collection.clone();
            raw["aspects"] = invalid;
            assert!(serde_json::from_value::<MundaneAspectsCollection>(raw).is_err());
        }
    }
}

#[cfg(test)]
mod search_projection_dispatch_tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    struct ProjectionBackend {
        seen: RefCell<Vec<i32>>,
        fail: Cell<bool>,
    }
    impl PositionService for ProjectionBackend {
        fn engine(&self) -> crate::backend::EngineId {
            crate::backend::EngineId::Swiss
        }
        fn position(&self, _: &PositionRequest) -> Result<crate::backend::EclipticPosition> {
            panic!("mundane search must not request a complete chart position")
        }
        fn ecliptic_longitude(&self, _: &PositionRequest) -> Result<f64> {
            panic!("mundane search must retain the required speed")
        }
        fn ecliptic_longitude_speed(&self, request: &PositionRequest) -> Result<(f64, f64)> {
            assert_eq!(request.zodiac, ZodiacType::Sidereal);
            assert_eq!(request.sidereal, Some(SiderealMode::Lahiri));
            assert_eq!(request.perspective, Perspective::ApparentGeocentric);
            assert!(request.observer.is_none() && request.planetocentric_center.is_none());
            assert!(
                request.custom_ayanamsa_t0.is_none() && request.custom_ayanamsa_ayan_t0.is_none()
            );
            self.seen.borrow_mut().push(request.body.raw());
            if self.fail.get() {
                return Err(KerykeionError::InvalidConfiguration(
                    "original mundane failure".into(),
                ));
            }
            Ok((10.0 + f64::from(request.body.raw()), 1.0))
        }
    }
    #[test]
    fn mundane_provider_keeps_speed_configuration_order_and_original_failure() {
        let backend = ProjectionBackend {
            seen: RefCell::new(Vec::new()),
            fail: Cell::new(false),
        };
        let provider =
            BackendPairSpeeds::new(&backend, ZodiacType::Sidereal, Some(SiderealMode::Lahiri));
        assert_eq!(provider.lon_speed(2451545.0, MOON).unwrap(), (11.0, 1.0));
        assert_eq!(provider.lon_speed(2451545.0, SUN).unwrap(), (10.0, 1.0));
        assert_eq!(*backend.seen.borrow(), vec![1, 0]);
        backend.fail.set(true);
        assert!(matches!(provider.lon_speed(2451545.0, MOON),
            Err(KerykeionError::InvalidConfiguration(text)) if text == "original mundane failure"));
        assert_eq!(*backend.seen.borrow(), vec![1, 0, 1]);
    }
}
