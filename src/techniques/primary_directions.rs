//! Placidus semi-arc primary directions ("under the pole" variant).
//!
//! Source at the pinned source: `kerykeion.primary_directions.factory`
//! (`PrimaryDirectionsFactory.compute` / `compute_speculum` with the helpers
//! `_build_speculum`, `_placidian_pole`, `_ecliptic_to_equatorial`,
//! `_ascensional_difference`, `_oblique_ascension`, `_oblique_descension`,
//! `_require_geometry` and `_session_kwargs`, plus the models
//! `SpeculumEntryModel` and `PrimaryDirectionModel`).
//!
//! The method directed here is the most widely used one in
//! classical/traditional astrology for predicting life events. Formulas
//! follow the standard recipe as documented in M. Gansten, *"Primary
//! Directions: Astrology's Old Master Technique"*:
//!
//! 1. Each point's position becomes true equatorial coordinates (RA, Dec).
//!    Planets use the backend equatorial evaluation (which accounts for
//!    ecliptic latitude); the Ascendant/Medium Coeli lie on the ecliptic
//!    (latitude 0) and convert analytically. A backend failure for a planet
//!    falls back to the subject's stored ecliptic values, exactly like the
//!    source — it never aborts the whole speculum.
//! 2. The ascensional difference at the birth latitude,
//!    `AD_phi = asin(tan(dec) * tan(geo_lat))`, gives the diurnal and
//!    nocturnal semi-arcs `DSA = 90 + AD_phi`, `NSA = 90 - AD_phi`.
//! 3. The meridian distance (MD) is measured from the nearer meridian: from
//!    the MC when the point is above the horizon (`|MD| <= DSA`), from the
//!    IC otherwise.
//! 4. The pole of the significator ("under the pole" recipe):
//!    `AD_P = (MD / SA) * AD_phi` (proportional ascensional difference),
//!    `pole = atan(sin(AD_P) / tan(dec))`. A point on the meridian
//!    (`|MD| < 1e-6`) has pole 0 — directions to the MC/IC are pure
//!    right-ascension arcs.
//! 5. Each promissor's aspect points sit on the ecliptic (longitude
//!    `lambda +/- aspect`, latitude 0) and convert to RA/Dec through the
//!    true obliquity of the date.
//! 6. The oblique ascension (eastern significators, `MD >= 0`) or oblique
//!    descension (western) of the aspect point is taken under the
//!    significator's pole: `OA = RA - AD`, `OD = RA + AD` with
//!    `AD = asin(tan(dec) * tan(pole))`.
//! 7. Arc of direction: `direct = (OA_promissor - OA_significator) mod 360`,
//!    `converse = 360 - direct`. Both are reported as separate entries
//!    (`is_converse` marker).
//!
//! > **Warning:** the converse arc here is the arithmetic complement of the
//! > direct arc, NOT the classical converse method (which swaps the roles
//! > of significator and promissor and recomputes the oblique ascension
//! > under the *promissor's* pole). Converse (`is_converse = true`)
//! > timings are therefore an approximation and should not be relied on
//! > for precise converse-direction work; direct directions are
//! > unaffected. This limitation is inherited verbatim from the source.
//!
//! 8. The arc converts to years through the rate key: Ptolemy
//!    (1 degree = 1 year) or Naibod (0.98564 degrees = 1 year, the mean
//!    daily motion of the Sun).
//!
//! Units are decimal degrees; right ascensions live in `[0, 360)`,
//! declinations in `[-90, 90]`, meridian distances in `[-180, 180]`.
//! Angular differences use Euclidean modulo (matching the source
//! floor-modulo on positive divisors); all stored fields round
//! half-to-even through the shared exact binary64 rounding primitive, mirroring
//! the source `round(x, 4)` / `round(x, 2)`.
//!
//! Two entry points mirror the source factory:
//!
//! * [`compute_speculum`] — the coordinate table only;
//! * [`compute`] — full directed results sorted by timing.
//!
//! Both need a backend implementing [`crate::backend::EquatorialService`]
//! and [`crate::backend::TimeAngleService`]. The direction loop itself
//! ([`directions_from_speculum`]) is pure and backend-independent: it runs
//! on speculum entries alone, which is what the pinned-Python conformance
//! exercises exactly.
//!
//! Typed-API adaptations (behavior preserved, messages kept): the `aspects`
//! "must be a list, not a string" refusal is unrepresentable (`Option<Vec<
//! String>>`; non-string elements are likewise unrepresentable — only unknown
//! names reach [`PrimaryDirectionOptions::resolved_aspects`]); unknown rate
//! keys surface at [`RateKey::parse`] with the source wording; the geometry
//! guard's missing-value branches are unrepresentable
//! ([`crate::foundation::models::Subject`] carries nonoptional geometry; midpoint
//! composites are the separate [`crate::subjects::composite::CompositeSubject`] type)
//! while the finite/range checks keep the source messages.
//! Index-style (`subject["sun"]`) access of the source models has no
//! equivalent; fields are plain struct members.
//!
//! The pin package exports three names (`PrimaryDirectionsFactory`,
//! `PrimaryDirectionModel`, `SpeculumEntryModel`): the factory maps to
//! [`compute`]/[`compute_speculum`] (options at
//! [`PrimaryDirectionOptions`], rates at [`RateKey`]) and the models to
//! [`PrimaryDirection`]/[`SpeculumEntry`].
//!
//! JSON field names match the Python models exactly.
//!
//! # Example
//!
//! ```rust
//! use kerykeion_core::techniques::primary_directions::{SpeculumEntry, directions_from_speculum};
//!
//! let speculum = vec![
//!     SpeculumEntry {
//!         name: "Sun".to_owned(), ecliptic_longitude: 0.0,
//!         right_ascension: 0.0, declination: 0.0, meridian_distance: 0.0,
//!         semi_arc: 90.0, is_above_horizon: true, pole: 0.0,
//!         oblique_ascension: 0.0,
//!     },
//!     SpeculumEntry {
//!         name: "Moon".to_owned(), ecliptic_longitude: 10.0,
//!         right_ascension: 10.0, declination: 0.0, meridian_distance: 10.0,
//!         semi_arc: 90.0, is_above_horizon: true, pole: 0.0,
//!         oblique_ascension: 10.0,
//!     },
//! ];
//! let directions = directions_from_speculum(
//!     &speculum, 0.0, 23.44, &["conjunction".to_owned()], 100.0, 1.0,
//! );
//! assert!(directions.iter().all(|d| d.direction_years > 0.1));
//! ```

/// Direct geometry and backend acquisition for primary directions.
mod placidus;
pub use placidus::checked_geometry;
use serde::{Deserialize, Serialize};

use crate::backend::{EquatorialService, TimeAngleService};
use crate::configuration::settings::standard_body_ids;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::{Subject, SubjectRef};
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::Perspective;
use crate::subjects::subject::planetocentric_center_id;

/// Points directed as promissors and significators, in source order.
///
/// Mirrors `PrimaryDirectionsFactory.DIRECTION_POINTS`.
pub const DIRECTION_POINTS: [&str; 9] = [
    "Sun",
    "Moon",
    "Mercury",
    "Venus",
    "Mars",
    "Jupiter",
    "Saturn",
    "Ascendant",
    "Medium_Coeli",
];

/// Directed aspects with their ecliptic separation in degrees, in source order.
///
/// Mirrors `PrimaryDirectionsFactory.ASPECT_ANGLES`.
pub const ASPECT_ANGLES: [(&str, i32); 5] = [
    ("conjunction", 0),
    ("sextile", 60),
    ("square", 90),
    ("trine", 120),
    ("opposition", 180),
];

/// Naibod rate: mean daily motion of the Sun, degrees per year-unit.
pub const NAIBOD_RATE: f64 = 0.98564;

/// Meridian distance (degrees of RA) below which a point counts as on the
/// meridian (pole 0). Mirrors `_ON_MERIDIAN_TOLERANCE`.
pub const ON_MERIDIAN_TOLERANCE: f64 = 1e-6;

/// Conversion rate from arc degrees to symbolic years.
///
/// Mirrors the `rate_key` literal of `PrimaryDirectionsFactory.compute`:
/// Ptolemy (1 degree = 1 year) or Naibod (0.98564 degrees = 1 year).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RateKey {
    /// 1 degree of arc = 1 year.
    Ptolemy,
    /// 0.98564 degrees of arc = 1 year.
    Naibod,
}

impl RateKey {
    /// Parse the source `"ptolemy"` / `"naibod"` spelling.
    ///
    /// The refusal keeps the source wording; it surfaces here (rather than
    /// inside [`compute`]) because the typed [`PrimaryDirectionOptions`]
    /// cannot hold an unknown key.
    pub fn parse(value: &str) -> Result<RateKey> {
        placidus::validate_key(value)?;
        Ok(match value {
            "ptolemy" => RateKey::Ptolemy,
            "naibod" => RateKey::Naibod,
            _ => unreachable!("validated rate literal"),
        })
    }

    /// Arc degrees per symbolic year.
    pub fn degrees_per_year(self) -> f64 {
        match self {
            RateKey::Ptolemy => 1.0,
            RateKey::Naibod => NAIBOD_RATE,
        }
    }

    /// Source spelling for the result model.
    pub fn as_str(self) -> &'static str {
        match self {
            RateKey::Ptolemy => "ptolemy",
            RateKey::Naibod => "naibod",
        }
    }
}

/// Options for [`compute`].
///
/// Mirrors the keyword arguments of
/// `PrimaryDirectionsFactory.compute`: `max_years` (default 100),
/// `rate_key` (default Ptolemy) and `aspects` (default all five major
/// aspects; `None` means all, like the source `aspects=None`).
#[derive(Debug, Clone, PartialEq)]
pub struct PrimaryDirectionOptions {
    /// Maximum symbolic years to report (inclusive upper bound).
    pub max_years: f64,
    /// Arc-to-years conversion rate.
    pub rate_key: RateKey,
    /// Aspect names to direct; `None` directs all five major aspects in
    /// [`ASPECT_ANGLES`] order. Duplicates collapse keeping first order,
    /// like the source `dict.fromkeys` pass.
    pub aspects: Option<Vec<String>>,
}

impl Default for PrimaryDirectionOptions {
    fn default() -> Self {
        PrimaryDirectionOptions {
            max_years: 100.0,
            rate_key: RateKey::Ptolemy,
            aspects: None,
        }
    }
}

impl PrimaryDirectionOptions {
    /// Resolve and validate the directed aspect list.
    ///
    /// Unknown names use the shared original ordered diagnostic and existing
    /// native string-repr primitive; repeated invalid names remain repeated.
    /// The "must be a list, not a string" refusal — and non-string elements
    /// generally — are unrepresentable: the type is already
    /// `Option<Vec<String>>`.
    pub fn resolved_aspects(&self) -> Result<Vec<String>> {
        placidus::resolve_aspects(self.aspects.as_deref())
    }

    /// Validate the timing window: finite and non-negative, like the source.
    pub fn validated_max_years(&self) -> Result<f64> {
        placidus::validate_maximum(self.max_years)
    }
}

/// Public direction tables captured once at the API boundary.
///
/// Insertion order determines speculum and tied-result order. Body identifiers
/// remain backend-neutral and are interpreted only by the selected adapter.
#[derive(Debug, Clone)]
pub struct PrimaryDirectionSettings {
    /// Point slots to acquire, in public table order.
    pub direction_points: Vec<String>,
    /// Aspect names and ecliptic angles in degrees, in public table order.
    pub aspect_angles: Vec<(String, f64)>,
    /// Public standard-body lookup, captured without private center tables.
    pub planets: std::collections::HashMap<String, crate::configuration::settings::BodyId>,
}
impl Default for PrimaryDirectionSettings {
    fn default() -> Self {
        Self {
            direction_points: DIRECTION_POINTS.iter().map(|name| (*name).into()).collect(),
            aspect_angles: ASPECT_ANGLES
                .iter()
                .map(|(name, angle)| ((*name).into(), f64::from(*angle)))
                .collect(),
            planets: standard_body_ids()
                .into_iter()
                .map(|(name, body)| (name.as_str().into(), body))
                .collect(),
        }
    }
}
/// One declared aspect-name argument or a non-name's boundary diagnostic.
/// The invalid variant contains only display text; it can never reach geometry.
#[derive(Debug, Clone)]
pub enum PrimaryDirectionAspect {
    /// An actual string supplied by the caller.
    Name(String),
    /// An invalid typed operand rendered at the language boundary.
    Invalid(String),
}

impl PrimaryDirectionSettings {
    /// Validate mixed input names before any backend service is called.
    /// Invalid operands retain their original order and duplicates in the error.
    pub fn resolve_arguments(
        &self,
        values: Option<&[PrimaryDirectionAspect]>,
    ) -> Result<Vec<String>> {
        let Some(values) = values else {
            return self.resolve_aspects(None);
        };
        let invalid: Vec<_> = values
            .iter()
            .filter_map(|value| match value {
                PrimaryDirectionAspect::Name(name)
                    if self.aspect_angles.iter().any(|(key, _)| key == name) =>
                {
                    None
                }
                PrimaryDirectionAspect::Name(name) => {
                    Some(crate::foundation::utilities::python_repr_str(name))
                }
                PrimaryDirectionAspect::Invalid(representation) => Some(representation.clone()),
            })
            .collect();
        if !invalid.is_empty() {
            return Err(self.invalid_aspects(&invalid));
        }
        let mut names = Vec::new();
        for value in values {
            if let PrimaryDirectionAspect::Name(name) = value
                && !names.contains(name)
            {
                names.push(name.clone());
            }
        }
        Ok(names)
    }
    /// Resolve public aspect selection, preserving duplicate-invalid diagnostics.
    /// A default selects the current table order; valid duplicates collapse at
    /// their first position. Unknown names return the library's explicit error.
    pub fn resolve_aspects(&self, values: Option<&[String]>) -> Result<Vec<String>> {
        let Some(values) = values else {
            return Ok(self
                .aspect_angles
                .iter()
                .map(|(name, _)| name.clone())
                .collect());
        };
        let invalid: Vec<_> = values
            .iter()
            .filter(|name| !self.aspect_angles.iter().any(|(key, _)| key == *name))
            .map(|name| crate::foundation::utilities::python_repr_str(name))
            .collect();
        if !invalid.is_empty() {
            return Err(self.invalid_aspects(&invalid));
        }
        let mut selected = Vec::new();
        for name in values {
            if !selected.contains(name) {
                selected.push(name.clone());
            }
        }
        Ok(selected)
    }
    /// Construct the same error for invalid non-name arguments at a typed
    /// language boundary. Each string is the already converted operand's repr.
    pub fn invalid_aspects(&self, representations: &[String]) -> KerykeionError {
        KerykeionError::InvalidConfiguration(format!(
            "Unknown primary-direction aspects: [{}]. Valid values: {}.",
            representations.join(", "),
            self.aspect_angles
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        ))
    }
}
/// One skipped aspect geometry diagnostic. All fields borrow the active native
/// calculation; an optional logger can project it without changing the result.
pub struct PrimaryDirectionDiagnostic<'a> {
    /// Tropical ecliptic longitude of the skipped aspect, in degrees.
    pub longitude: f64,
    /// Actual significator name.
    pub significator: &'a str,
    /// Original geometry failure.
    pub error: &'a KerykeionError,
}
/// Acquire the public speculum with captured point/body tables.
/// Geometry, coordinates and backend errors follow [`compute_speculum`].
pub fn compute_speculum_with_settings<B: EquatorialService + TimeAngleService + ?Sized>(
    backend: &B,
    subject: SubjectRef<'_>,
    settings: &PrimaryDirectionSettings,
) -> Result<Vec<SpeculumEntry>> {
    placidus::speculum_with_settings(backend, subject, settings)
}
/// Calculate directions with the current public tables and a typed diagnostic
/// sink. Key, cap and selected aspects are validated before backend acquisition.
/// Angles are degrees; timing is symbolic years. The algorithm and default
/// settings are the same as [`compute`]; errors are never retried or substituted.
#[allow(
    clippy::type_complexity,
    reason = "Preserves the public fallible diagnostic callback type without adding a public alias."
)]
pub fn compute_with_settings<B: EquatorialService + TimeAngleService + ?Sized>(
    backend: &B,
    subject: SubjectRef<'_>,
    maximum: f64,
    key: &str,
    aspects: Option<&[String]>,
    settings: &PrimaryDirectionSettings,
    diagnostic: Option<&dyn Fn(PrimaryDirectionDiagnostic<'_>) -> Result<()>>,
) -> Result<Vec<PrimaryDirection>> {
    placidus::compute_with_settings(
        backend, subject, maximum, key, aspects, settings, diagnostic,
    )
}

/// Speculum (coordinate table) entry for a single celestial point.
///
/// Mirrors `SpeculumEntryModel`: `oblique_ascension` is the oblique
/// ascension (eastern hemisphere) or oblique descension (western) under the
/// point's own pole. Stored scalar fields reuse the shared non-strict reader;
/// their calculated domains and the plain-text point label are not additional
/// constraints on stored model input.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeculumEntry {
    /// Direction-point name (`"Sun"`, `"Ascendant"`, ...).
    pub name: String,
    /// Ecliptic longitude in the subject's zodiac, degrees [0, 360).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub ecliptic_longitude: f64,
    /// Right ascension, degrees [0, 360).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub right_ascension: f64,
    /// Declination, degrees (-90 to +90).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub declination: f64,
    /// Signed angular distance from the MC in RA degrees (-180 to 180).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub meridian_distance: f64,
    /// Semi-arc (diurnal above the horizon, nocturnal below), degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub semi_arc: f64,
    /// True when the point lies above or meets the horizon under the selected
    /// [`HorizonBoundary`] rule.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub is_above_horizon: bool,
    /// Placidian pole of the point ("under the pole" recipe).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub pole: f64,
    /// Oblique ascension/descension under the point's own pole.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub oblique_ascension: f64,
}

/// A single primary direction result.
///
/// Mirrors `PrimaryDirectionModel`: `arc` is the arc of direction in
/// degrees of RA, `direction_years` its symbolic timing, `is_converse`
/// marks the arithmetic-complement (approximate) converse entries. Stored
/// scalars reuse the shared reader, and an omitted converse flag defaults to
/// false. The stored rate label is free text; calculation options still use
/// the existing checked [`RateKey`] enum.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrimaryDirection {
    /// The directed planet (moving point).
    pub promissor: String,
    /// The receiving point (fixed target).
    pub significator: String,
    /// Aspect type (conjunction, opposition, trine, square, sextile).
    pub aspect: String,
    /// Arc of direction in degrees of RA.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub arc: f64,
    /// Equivalent years under the selected rate key.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub direction_years: f64,
    /// Stored rate-key label. Factory output uses `"ptolemy"` or `"naibod"`.
    pub rate_key: String,
    /// False for direct directions (with primary motion), true for
    /// converse (against it; approximated — see the module warning).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    #[serde(default)]
    pub is_converse: bool,
}

/// Ascensional difference of a point under a given pole, in degrees.
///
/// `AD = asin(tan(dec) * tan(pole))`, clamped for circumpolar
/// combinations. Mirrors `_ascensional_difference` (whose
/// `ValueError`/`ZeroDivisionError` guard is dead for finite floats: the
/// clamp makes the finite domain total). Current NaN operands follow the
/// original ordered max/min behavior; infinite tangent operands yield zero
/// through the original geometry handler.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::techniques::primary_directions::ascensional_difference;
///
/// assert_eq!(ascensional_difference(0.0, 41.9), 0.0);
/// ```
pub fn ascensional_difference(dec: f64, pole: f64) -> f64 {
    placidus::difference(dec, pole)
}

/// Oblique ascension of a point under a given pole: `OA = RA - AD`.
///
/// Mirrors `_oblique_ascension` (the source `% 360` is floor-modulo on a
/// positive divisor, including the positive-zero remainder).
pub fn oblique_ascension(ra: f64, dec: f64, pole: f64) -> f64 {
    placidus::oblique(ra, dec, pole, false)
}

/// Oblique descension of a point under a given pole: `OD = RA + AD`.
///
/// Mirrors `_oblique_descension`.
pub fn oblique_descension(ra: f64, dec: f64, pole: f64) -> f64 {
    placidus::oblique(ra, dec, pole, true)
}

/// Convert tropical ecliptic longitude/latitude to equatorial coordinates.
///
/// Returns `(right_ascension, declination)` in degrees, RA in `[0, 360)`.
/// Mirrors `_ecliptic_to_equatorial`: `ecl_lon` MUST be tropical (sidereal
/// charts add the ayanamsa back before calling); `ecl_lat` is 0 for aspect
/// points and chart axes.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::techniques::primary_directions::ecliptic_to_equatorial;
///
/// let (ra, dec) = ecliptic_to_equatorial(0.0, 23.44, 0.0);
/// assert!((ra - 0.0).abs() < 1e-9);
/// assert!((dec - 0.0).abs() < 1e-9);
/// ```
/// # Panics
///
/// The compatible tuple shape cannot return a math error. Infinite latitude or
/// obliquity causes an explicit panic; NaN follows the scalar operations. Checked
/// factory consumers execute the same Result stages and retain their handlers.
pub fn ecliptic_to_equatorial(ecl_lon: f64, obliquity: f64, ecl_lat: f64) -> (f64, f64) {
    placidus::equatorial(ecl_lon, obliquity, ecl_lat).expect("finite native ecliptic geometry")
}

/// Placidian pole of a point ("under the pole" recipe), in degrees.
///
/// Standard formulas (Gansten):
/// `AD_phi = asin(tan(dec) * tan(geo_lat))` (AD at the birth latitude),
/// `AD_P = (MD / SA) * AD_phi` (proportional AD under the pole),
/// `pole = atan(sin(AD_P) / tan(dec))`.
///
/// `md` is the absolute meridian distance from the nearer meridian (MC
/// above the horizon, IC below) in degrees of RA; `semi_arc` is the
/// matching semi-arc. A point on the meridian (`|MD| < 1e-6`) has pole 0;
/// a degenerate collapsed semi-arc (circumpolar) also yields 0. The
/// `dec -> 0` branch is the continuous limit
/// `atan(ratio * tan(lat))`. Mirrors `_placidian_pole`.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::techniques::primary_directions::placidian_pole;
///
/// assert_eq!(placidian_pole(0.0, 90.0, 10.0, 41.9), 0.0);
/// ```
/// # Panics
///
/// The compatible scalar shape cannot return a math error. Infinite declination
/// or latitude past the meridian guards causes an explicit panic. NaN follows
/// the ordered scalar operations; checked factory consumers return uncaught errors.
pub fn placidian_pole(md: f64, semi_arc: f64, dec: f64, geo_lat: f64) -> f64 {
    placidus::pole(md, semi_arc, dec, geo_lat).expect("finite native Placidian geometry")
}

/// Build one speculum entry from resolved coordinates.
///
/// `ecl_lon` is the subject's stored ecliptic longitude (in its zodiac);
/// `ra`/`dec` are the backend equatorial coordinates (or the stored-value
/// fallback); `ramc` is the Right Ascension of the MC in degrees and
/// `geo_lat` the birth latitude. All angular derivations run at full
/// precision; stored fields round half-to-even at 4 places — and the
/// direction loop consumes these rounded values, exactly like the source
/// (whose `compute` reads the rounded `SpeculumEntryModel` fields).
/// # Panics
///
/// The compatible model shape cannot return a math error. An uncaught infinite
/// trigonometric operand causes an explicit panic. Checked factory consumers
/// construct rows through the same Result stage; NaN is not silently replaced.
pub fn build_speculum_entry(
    name: &str,
    ecl_lon: f64,
    ra: f64,
    dec: f64,
    ramc: f64,
    geo_lat: f64,
) -> SpeculumEntry {
    placidus::entry(
        name,
        ecl_lon,
        ra,
        dec,
        ramc,
        geo_lat,
        HorizonBoundary::IncludeContact,
    )
    .expect("finite native speculum coordinates")
}

/// Direct the aspect loop over speculum entries (pure, backend-independent).
///
/// For each significator/promissor pair and each directed aspect, both the
/// dexter and sinister ecliptic aspect points (`lambda -/+ aspect`,
/// latitude 0; `0` and `180` are their own mirror) convert through
/// `obliquity` to RA/Dec, take the significator's oblique ascension (east)
/// or descension (west) under the significator's pole, and emit direct and
/// converse entries whose unrounded timing passes `0.1 < years <=
/// max_years`. Results sort stably by rounded timing. `ayanamsa` is the
/// subject's stored offset (0 for tropical charts): aspect math needs
/// tropical longitudes. A degenerate aspect-point geometry (non-finite
/// conversion) skips that point, like the source debug-logged `continue`.
///
/// Mirrors the direction loop of `PrimaryDirectionsFactory.compute`.
/// # Panics
///
/// The compatible vector shape cannot return a division error. A zero rate
/// reached by an eligible pair causes an explicit panic. Checked factory
/// consumers validate options and execute the same Result stage.
pub fn directions_from_speculum(
    speculum: &[SpeculumEntry],
    ayanamsa: f64,
    obliquity: f64,
    aspects: &[String],
    max_years: f64,
    rate: f64,
) -> Vec<PrimaryDirection> {
    placidus::directions(speculum, ayanamsa, obliquity, aspects, max_years, rate)
        .expect("native resolved direction geometry")
}

/// Compute the speculum (coordinate table) for a subject.
///
/// Mirrors `PrimaryDirectionsFactory.compute_speculum`: the backend
/// supplies the true obliquity, Greenwich sidereal time (RAMC =
/// `sidtime * 15 + lng`) and each planet's equatorial coordinates in the
/// subject's own frame (perspective/topocentric flags preserved, zodiac
/// never sidereal); axes convert analytically from the stored ecliptic
/// longitude. Missing subject points are skipped, like the source `getattr`
/// guard; the planetocentric center body is skipped in its own frame.
/// The source `_build_speculum` must run inside an `ephemeris_session`;
/// here the backend owns the per-call contexts, so no caller-held session
/// is needed.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::backend::{
///     EngineId, EquatorialPosition, EquatorialRequest, EquatorialService, TimeAngleService,
/// };
/// use kerykeion_core::foundation::models::Subject;
/// use kerykeion_core::techniques::primary_directions::compute_speculum;
/// # fn subject() -> Subject { unimplemented!() }
///
/// struct Stub;
///
/// impl EquatorialService for Stub {
///     fn engine(&self) -> EngineId { EngineId::LibEphemeris }
///     fn equatorial(&self, request: &EquatorialRequest) -> kerykeion_core::Result<EquatorialPosition> {
///         Ok(EquatorialPosition { right_ascension: 100.0, declination: 5.0 })
///     }
/// }
///
/// impl TimeAngleService for Stub {
///     fn engine(&self) -> EngineId { EngineId::LibEphemeris }
///     fn true_obliquity(&self, _jd: f64) -> kerykeion_core::Result<f64> { Ok(23.44) }
///     fn greenwich_sidereal_time_hours(&self, _jd: f64) -> kerykeion_core::Result<f64> { Ok(6.0) }
/// }
///
/// # fn run(subject: &Subject) -> kerykeion_core::Result<()> {
/// let speculum = compute_speculum(&Stub, subject)?;
/// assert!(speculum.iter().any(|e| e.name == "Sun"));
/// # Ok(())
/// # }
/// ```
pub fn compute_speculum<B>(backend: &B, subject: &Subject) -> Result<Vec<SpeculumEntry>>
where
    B: EquatorialService + TimeAngleService + ?Sized,
{
    placidus::speculum(backend, subject)
}

/// Compute primary directions for a natal chart.
///
/// Mirrors `PrimaryDirectionsFactory.compute`: validates the rate key,
/// window and aspect list with the source messages, builds the speculum
/// through the backend, then runs the pure direction loop. Results sort by
/// timing; both direct and converse entries are included (`is_converse`
/// marker; converse is approximate — see the module warning).
///
/// For sextile, square and trine both the dexter and sinister aspect
/// points are directed.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::backend::{
///     EngineId, EquatorialPosition, EquatorialRequest, EquatorialService, TimeAngleService,
/// };
/// use kerykeion_core::foundation::models::Subject;
/// use kerykeion_core::techniques::primary_directions::{PrimaryDirectionOptions, compute};
/// # fn subject() -> Subject { unimplemented!() }
///
/// struct Stub;
///
/// impl EquatorialService for Stub {
///     fn engine(&self) -> EngineId { EngineId::LibEphemeris }
///     fn equatorial(&self, request: &EquatorialRequest) -> kerykeion_core::Result<EquatorialPosition> {
///         Ok(EquatorialPosition { right_ascension: 100.0, declination: 5.0 })
///     }
/// }
///
/// impl TimeAngleService for Stub {
///     fn engine(&self) -> EngineId { EngineId::LibEphemeris }
///     fn true_obliquity(&self, _jd: f64) -> kerykeion_core::Result<f64> { Ok(23.44) }
///     fn greenwich_sidereal_time_hours(&self, _jd: f64) -> kerykeion_core::Result<f64> { Ok(6.0) }
/// }
///
/// # fn run(subject: &Subject) -> kerykeion_core::Result<()> {
/// let options = PrimaryDirectionOptions { max_years: 80.0, ..Default::default() };
/// let directions = compute(&Stub, subject, &options)?;
/// assert!(directions.windows(2).all(|w| w[0].direction_years <= w[1].direction_years));
/// # Ok(())
/// # }
/// ```
pub fn compute<B>(
    backend: &B,
    subject: &Subject,
    options: &PrimaryDirectionOptions,
) -> Result<Vec<PrimaryDirection>>
where
    B: EquatorialService + TimeAngleService + ?Sized,
{
    placidus::compute(backend, subject, options)
}

/// How a point at the horizon enters a primary-direction speculum.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HorizonBoundary {
    /// Treat `abs(meridian_distance) <= diurnal_semi_arc` as above the horizon.
    Strict,
    /// Require a positive semi-arc. For arcs below 180 degrees, also include
    /// a contact within `1e-10` degrees, as in the Kerykeion 6.1 service.
    IncludeContact,
}

/// Owned direction results and the independently acquired speculum for a subject.
#[derive(Debug, Clone)]
pub struct PrimaryDirectionReport {
    /// Direct and converse results sorted by symbolic timing.
    pub directions: Vec<PrimaryDirection>,
    /// Coordinate entries in the order of the default point table.
    pub speculum: Vec<SpeculumEntry>,
}

/// Compute directions and the public speculum with an explicit horizon rule.
///
/// Use the same rule for the speculum that drives the directions and for the
/// table returned to the caller. The public table is acquired after a successful
/// direction calculation, matching the service's two calculation stages.
/// Each stage uses the supplied backend independently. The second stage can
/// return different coordinates or an error when that backend's state changes.
/// Coordinates are in degrees and directions are timed in symbolic years.
/// See [`PrimaryDirectionOptions`] for the time window, rate and aspects.
///
/// # Errors
///
/// Propagates the option, subject and ephemeris errors from [`compute`] and
/// [`compute_speculum`] in calculation order.
pub fn compute_report<B>(
    backend: &B,
    subject: &Subject,
    options: &PrimaryDirectionOptions,
    horizon: HorizonBoundary,
) -> Result<PrimaryDirectionReport>
where
    B: EquatorialService + TimeAngleService + ?Sized,
{
    placidus::compute_report(backend, subject, options, horizon)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::numbers::round_half_even;

    struct Acquisition {
        calls: std::cell::RefCell<Vec<String>>,
        requests: std::cell::RefCell<Vec<crate::backend::EquatorialRequest>>,
    }
    impl EquatorialService for Acquisition {
        fn engine(&self) -> crate::backend::EngineId {
            crate::backend::EngineId::Swiss
        }
        fn equatorial(
            &self,
            request: &crate::backend::EquatorialRequest,
        ) -> Result<crate::backend::EquatorialPosition> {
            self.requests.borrow_mut().push(request.clone());
            self.calls.borrow_mut().push("equatorial".into());
            Ok(crate::backend::EquatorialPosition {
                right_ascension: 100.0 + f64::from(request.body.0),
                declination: 5.0,
            })
        }
    }
    impl TimeAngleService for Acquisition {
        fn engine(&self) -> crate::backend::EngineId {
            crate::backend::EngineId::Swiss
        }
        fn true_obliquity(&self, _: f64) -> Result<f64> {
            self.calls.borrow_mut().push("obliquity".into());
            Ok(23.44)
        }
        fn greenwich_sidereal_time_hours(&self, _: f64) -> Result<f64> {
            self.calls.borrow_mut().push("sidereal".into());
            Ok(6.0)
        }
    }
    #[test]
    fn actual_compute_consumer_reads_obliquity_once_and_retains_ut_center_seam() {
        let mut subject: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-chartdata/first_subject.json"
        )))
        .unwrap();
        subject.perspective_type = Perspective::Selenocentric;
        let backend = Acquisition {
            calls: Default::default(),
            requests: Default::default(),
        };
        let result = compute(&backend, &subject, &PrimaryDirectionOptions::default()).unwrap();
        assert!(!result.is_empty());
        let calls = backend.calls.borrow();
        assert_eq!(calls.iter().filter(|v| *v == "obliquity").count(), 1);
        assert_eq!(&calls[..2], ["obliquity", "sidereal"]);
        for request in backend.requests.borrow().iter() {
            assert_eq!(request.julian_day.to_bits(), subject.julian_day.to_bits());
            assert_eq!(
                request.planetocentric_center,
                planetocentric_center_id(subject.perspective_type)
            );
            assert_ne!(request.point, AstrologicalPoint::Moon);
        }
    }
    #[test]
    fn captured_public_tables_reuse_the_same_acquisition_and_direction_loop() {
        let subject: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-chartdata/first_subject.json"
        )))
        .unwrap();
        let backend = Acquisition {
            calls: Default::default(),
            requests: Default::default(),
        };
        let settings = PrimaryDirectionSettings {
            direction_points: vec!["Moon".into(), "Sun".into(), "Moon".into()],
            aspect_angles: vec![("owned".into(), 40.5)],
            ..Default::default()
        };
        let rows = compute_speculum_with_settings(&backend, (&subject).into(), &settings).unwrap();
        assert_eq!(
            rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
            ["Moon", "Sun", "Moon"]
        );
        let directions = compute_with_settings(
            &backend,
            (&subject).into(),
            400.0,
            "ptolemy",
            None,
            &settings,
            None,
        )
        .unwrap();
        assert!(!directions.is_empty());
        assert!(
            directions
                .iter()
                .all(|direction| direction.aspect == "owned")
        );
        assert!(
            directions
                .windows(2)
                .all(|pair| pair[0].direction_years <= pair[1].direction_years)
        );
    }
    #[test]
    fn strict_report_preserves_separate_direction_and_speculum_acquisition() {
        let subject: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-chartdata/first_subject.json"
        )))
        .unwrap();
        let options = PrimaryDirectionOptions::default();
        let expected_backend = Acquisition {
            calls: Default::default(),
            requests: Default::default(),
        };
        let directions = compute(&expected_backend, &subject, &options).unwrap();
        let speculum = compute_speculum(&expected_backend, &subject).unwrap();
        let backend = Acquisition {
            calls: Default::default(),
            requests: Default::default(),
        };
        let report = compute_report(&backend, &subject, &options, HorizonBoundary::Strict).unwrap();
        assert_eq!(
            serde_json::to_vec(&report.directions).unwrap(),
            serde_json::to_vec(&directions).unwrap(),
        );
        assert_eq!(
            serde_json::to_vec(&report.speculum).unwrap(),
            serde_json::to_vec(&speculum).unwrap(),
        );
        assert_eq!(*backend.calls.borrow(), *expected_backend.calls.borrow());
        assert_eq!(
            *backend.requests.borrow(),
            *expected_backend.requests.borrow()
        );
    }
    #[test]
    fn absent_base_geometry_is_checked_before_the_backend() {
        let mut subject: crate::foundation::models::BaseSubject =
            serde_json::from_str(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/validation/references/reference-chartdata/first_subject.json"
            )))
            .unwrap();
        subject.julian_day = None;
        let backend = Acquisition {
            calls: Default::default(),
            requests: Default::default(),
        };
        let error = compute_speculum_with_settings(
            &backend,
            (&subject).into(),
            &PrimaryDirectionSettings::default(),
        )
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Subject is missing Julian Day — cannot compute primary directions."
        );
        assert!(backend.calls.borrow().is_empty());
    }

    #[test]
    fn resolved_loop_collapses_duplicate_names_at_first_order_position() {
        let rows = vec![
            entry("Sun", 50.0, 50.0, 5.0, 0.0, 0.0, 50.0),
            entry("Moon", 100.0, 100.0, 5.0, 0.0, 0.0, 100.0),
        ];
        let mut duplicate = rows.clone();
        duplicate.push(rows[0].clone());
        let aspects = vec!["conjunction".into()];
        assert_eq!(
            directions_from_speculum(&duplicate, 0.0, 23.44, &aspects, 100.0, 1.0),
            directions_from_speculum(&rows, 0.0, 23.44, &aspects, 100.0, 1.0)
        );
    }
    #[test]
    fn native_key_and_aspect_diagnostics_keep_source_quotes_and_duplicates() {
        let error = RateKey::parse("wrong'key").unwrap_err().to_string();
        assert!(
            error.contains("Unknown rate_key \"wrong'key\": expected"),
            "{error}"
        );
        let options = PrimaryDirectionOptions {
            aspects: Some(vec!["bogus".into(), "bogus".into()]),
            ..Default::default()
        };
        assert!(
            options
                .resolved_aspects()
                .unwrap_err()
                .to_string()
                .contains("['bogus', 'bogus']")
        );
    }
    #[test]
    fn checked_geometry_keeps_existing_native_error_categories() {
        let mut subject: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-chartdata/first_subject.json"
        )))
        .unwrap();
        let backend = Acquisition {
            calls: Default::default(),
            requests: Default::default(),
        };
        subject.lat = f64::NAN;
        assert!(matches!(
            compute_speculum(&backend, &subject),
            Err(KerykeionError::InvalidCoordinates(_))
        ));
        subject.lat = 40.0;
        subject.julian_day = f64::NAN;
        assert!(matches!(
            compute_speculum(&backend, &subject),
            Err(KerykeionError::InvalidDateTime(_))
        ));
        assert!(backend.calls.borrow().is_empty());
    }
    #[test]
    fn compatible_geometry_shapes_fail_explicitly_without_nan_fallback() {
        assert!(
            std::panic::catch_unwind(|| { ecliptic_to_equatorial(10.0, f64::INFINITY, 0.0) })
                .is_err()
        );
        assert!(
            std::panic::catch_unwind(|| { placidian_pole(10.0, 90.0, 5.0, f64::INFINITY) })
                .is_err()
        );
        assert_eq!(placidian_pole(0.0, 90.0, 5.0, f64::INFINITY), 0.0);
        assert!(matches!(
            placidus::equatorial(10.0, f64::INFINITY, 0.0),
            Err(KerykeionError::InvalidConfiguration(_))
        ));
    }
    #[test]
    fn native_positive_modulo_retains_source_zero_sign() {
        assert_eq!(
            oblique_ascension(-0.0, 0.0, 0.0).to_bits(),
            0.0_f64.to_bits()
        );
        assert_eq!(
            oblique_descension(-0.0, 0.0, 0.0).to_bits(),
            0.0_f64.to_bits()
        );
    }

    fn entry(
        name: &str,
        ecl_lon: f64,
        ra: f64,
        dec: f64,
        md: f64,
        pole: f64,
        oa: f64,
    ) -> SpeculumEntry {
        SpeculumEntry {
            name: name.to_owned(),
            ecliptic_longitude: ecl_lon,
            right_ascension: ra,
            declination: dec,
            meridian_distance: md,
            semi_arc: 90.0,
            is_above_horizon: true,
            pole,
            oblique_ascension: oa,
        }
    }

    #[test]
    fn round_half_even_cases() {
        assert_eq!(round_half_even(2.5, 0), 2.0);
        assert_eq!(round_half_even(3.5, 0), 4.0);
        assert_eq!(round_half_even(1.23455, 4), 1.2346);
        assert_eq!(round_half_even(-2.5, 0), -2.0);
        // Near-tie battery (values verified against CPython `round`): the
        // exact binary value sits strictly off the decimal tie, so the
        // float-multiply path used to take the wrong branch here.
        assert_eq!(round_half_even(0.12345, 4), 0.1235);
        assert_eq!(round_half_even(12.34565, 4), 12.3456);
        assert_eq!(round_half_even(2.675, 2), 2.67);
        assert_eq!(round_half_even(2.6755, 4), 2.6755);
        assert_eq!(round_half_even(7.99995, 4), 8.0);
        assert_eq!(round_half_even(0.8991, 4), 0.8991);
        // Negative values rounding to zero keep the source `-0.0`.
        assert!(round_half_even(-0.001, 2).is_sign_negative());
        assert_eq!(round_half_even(-0.001, 2), 0.0);
        assert!(round_half_even(f64::NAN, 4).is_nan());
        assert_eq!(round_half_even(f64::INFINITY, 2), f64::INFINITY);
    }

    #[test]
    fn rate_key_parse() {
        assert_eq!(RateKey::parse("ptolemy"), Ok(RateKey::Ptolemy));
        assert_eq!(RateKey::parse("naibod"), Ok(RateKey::Naibod));
        let err = RateKey::parse("pToLeMy").unwrap_err();
        assert_eq!(
            err.to_string(),
            "Unknown rate_key 'pToLeMy': expected 'ptolemy' or 'naibod'."
        );
    }

    #[test]
    fn options_validation() {
        let bad_years = PrimaryDirectionOptions {
            max_years: -1.0,
            ..Default::default()
        };
        assert!(bad_years.validated_max_years().is_err());
        let nan_years = PrimaryDirectionOptions {
            max_years: f64::NAN,
            ..Default::default()
        };
        assert!(nan_years.validated_max_years().is_err());
        let bad_aspects = PrimaryDirectionOptions {
            aspects: Some(vec!["quincunx".to_owned()]),
            ..Default::default()
        };
        let err = bad_aspects.resolved_aspects().unwrap_err();
        assert!(
            err.to_string()
                .contains("Unknown primary-direction aspects")
        );
        assert!(
            err.to_string()
                .contains("conjunction, sextile, square, trine, opposition")
        );
        // Duplicates collapse keeping first order.
        let dupes = PrimaryDirectionOptions {
            aspects: Some(vec![
                "square".to_owned(),
                "square".to_owned(),
                "trine".to_owned(),
            ]),
            ..Default::default()
        };
        assert_eq!(dupes.resolved_aspects().unwrap(), vec!["square", "trine"]);
        assert_eq!(
            PrimaryDirectionOptions::default()
                .resolved_aspects()
                .unwrap(),
            vec!["conjunction", "sextile", "square", "trine", "opposition"]
        );
    }

    #[test]
    fn meridian_point_has_zero_pole_and_pure_ra_arc() {
        // On the meridian MD ~ 0 forces pole 0; OA then equals RA.
        let built = build_speculum_entry("Sun", 100.0, 120.0, 10.0, 120.0, 41.9);
        assert_eq!(built.pole, 0.0);
        assert!((built.oblique_ascension - built.right_ascension).abs() < 1e-9);
    }

    #[test]
    fn horizon_point_pole_equals_latitude() {
        // MD = SA (point on the horizon) recovers the geographic latitude.
        let pole = placidian_pole(90.0, 90.0, 20.0, 41.9);
        assert!((pole - 41.9).abs() < 1e-9, "pole={pole}");
    }

    #[test]
    fn equatorial_axis_round_trip() {
        // Aries 0 at zero latitude converts to RA/Dec 0/0.
        let (ra, dec) = ecliptic_to_equatorial(0.0, 23.44, 0.0);
        assert!(ra.abs() < 1e-9);
        assert!(dec.abs() < 1e-9);
        // RA wraps into [0, 360).
        let (ra, _) = ecliptic_to_equatorial(359.9999, 23.44, 0.0);
        assert!((0.0..360.0).contains(&ra));
    }

    #[test]
    fn converse_is_arithmetic_complement() {
        // Self-consistent pair: RA/Dec from the ecliptic conversion, so the
        // Moon's conjunction point lands near the Moon itself.
        let (moon_ra, moon_dec) = ecliptic_to_equatorial(10.0, 23.44, 0.0);
        let sun = build_speculum_entry("Sun", 0.0, 0.0, 0.0, 0.0, 41.9);
        let moon = build_speculum_entry("Moon", 10.0, moon_ra, moon_dec, 0.0, 41.9);
        let speculum = vec![sun, moon];
        let found = directions_from_speculum(
            &speculum,
            0.0,
            23.44,
            &["conjunction".to_owned()],
            400.0,
            1.0,
        );
        // Sun->Moon direct + converse arcs sum to 360 (rounding may cost 1 ulp).
        let sun_moon: Vec<&PrimaryDirection> = found
            .iter()
            .filter(|d| d.promissor == "Moon" && d.significator == "Sun")
            .collect();
        assert_eq!(sun_moon.len(), 2);
        let sum: f64 = sun_moon.iter().map(|d| d.arc).sum();
        assert!((sum - 360.0).abs() < 1e-3, "arcs sum to 360: {sum}");
        assert!(sun_moon.iter().filter(|d| d.is_converse).count() == 1);
        for d in &found {
            assert!(d.direction_years > 0.1);
        }
        // Sorted by timing.
        let years: Vec<f64> = found.iter().map(|d| d.direction_years).collect();
        let mut sorted = years.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        assert_eq!(years, sorted);
    }

    #[test]
    fn sub_tenth_year_arcs_filtered() {
        // A 0.05-degree direct arc rounds to 0.05 years: filtered by 0.1 floor.
        let speculum = vec![
            entry("Sun", 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            entry("Moon", 0.05, 0.05, 0.0, 0.05, 0.0, 0.05),
        ];
        let found = directions_from_speculum(
            &speculum,
            0.0,
            23.44,
            &["conjunction".to_owned()],
            400.0,
            1.0,
        );
        // The Moon->Sun direct arc (0.05y) is dropped; converses (~360y) survive.
        assert!(found.iter().all(|d| d.direction_years > 0.1));
        assert!(!found.iter().any(|d| !d.is_converse && d.arc < 0.1));
    }

    #[test]
    fn max_years_window_clips() {
        let speculum = vec![
            entry("Sun", 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            entry("Moon", 10.0, 50.0, 0.0, 50.0, 0.0, 50.0),
        ];
        let narrow = directions_from_speculum(
            &speculum,
            0.0,
            23.44,
            &["conjunction".to_owned()],
            60.0,
            1.0,
        );
        assert!(narrow.iter().all(|d| d.direction_years <= 60.0));
        let wide = directions_from_speculum(
            &speculum,
            0.0,
            23.44,
            &["conjunction".to_owned()],
            400.0,
            1.0,
        );
        assert!(wide.len() >= narrow.len());
    }

    #[test]
    fn dexter_and_sinister_both_directed() {
        // Square (non-mirror aspect) emits both lambda+90 and lambda-90 arcs.
        let speculum = vec![
            entry("Sun", 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            entry("Moon", 100.0, 100.0, 0.0, 100.0, 0.0, 100.0),
        ];
        let found =
            directions_from_speculum(&speculum, 0.0, 23.44, &["square".to_owned()], 400.0, 1.0);
        let sun_moon: Vec<&PrimaryDirection> = found
            .iter()
            .filter(|d| d.promissor == "Moon" && d.significator == "Sun" && !d.is_converse)
            .collect();
        assert_eq!(sun_moon.len(), 2, "dexter + sinister: {found:?}");
    }

    #[test]
    fn naibod_rate_key_marks_results() {
        let (moon_ra, moon_dec) = ecliptic_to_equatorial(10.0, 23.44, 0.0);
        let sun = build_speculum_entry("Sun", 0.0, 0.0, 0.0, 0.0, 41.9);
        let moon = build_speculum_entry("Moon", 10.0, moon_ra, moon_dec, 0.0, 41.9);
        let speculum = vec![sun, moon];
        let found = directions_from_speculum(
            &speculum,
            0.0,
            23.44,
            &["conjunction".to_owned()],
            400.0,
            NAIBOD_RATE,
        );
        assert!(found.iter().all(|d| d.rate_key == RateKey::Naibod.as_str()));
        // Timing is the stored arc over the Naibod rate, rounded to 2 places.
        let direct = found.iter().find(|d| !d.is_converse).unwrap();
        assert_eq!(
            direct.direction_years,
            round_half_even(direct.arc / NAIBOD_RATE, 2)
        );
        assert!(direct.direction_years > direct.arc);
    }

    #[test]
    fn unknown_aspect_name_skipped_in_pure_loop() {
        // Unknown names never reach the pure loop (options validation
        // refuses them); a defensive skip keeps the loop total.
        let speculum = vec![
            entry("Sun", 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            entry("Moon", 10.0, 20.0, 0.0, 20.0, 0.0, 20.0),
        ];
        let found =
            directions_from_speculum(&speculum, 0.0, 23.44, &["bogus".to_owned()], 400.0, 1.0);
        assert!(found.is_empty());
    }
}
