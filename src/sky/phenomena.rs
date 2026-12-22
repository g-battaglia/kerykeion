//! Planetary phenomena: elongation, phase, magnitude and solar condition.
//!
//! Sources at the pinned source: `kerykeion.planetary_phenomena.factory`
//! (`classify_solar_phase`, `PlanetaryPhenomenaFactory`) and the consumed
//! model/threshold declarations in `kerykeion.schemas.models`
//! (`PlanetaryPhenomenaModel`, `PlanetaryPhenomenaCollectionModel`,
//! `SolarPhaseThresholdsModel`) with the `SolarPhase` literal in
//! `kerykeion.schemas.literals`.
//!
//! The factory reads geocentric apparent phenomena out of a neutral
//! [`PhenomenaService`] (source
//! `ephe.pheno_ut` inside the default tropical session) and the Sun/planet
//! longitudes out of the same session for the purely geometric
//! morning/evening-star flags.
//!
//! * [`classify_solar_phase`] walks the three cut-offs inside-out with
//!   strict comparisons: a body exactly on a cut-off takes the outer name.
//! * The compared elongation — and every published float — is the
//!   bankers-rounded value the consumer sees (`round(x, 6)` / `round(x, 8)`
//!   / `round(x, 4)` via [`round_half_even`]), so a value that rounds onto
//!   a cut-off is never named one thing in the field and another in the
//!   phase. Rust [`round_half_even`] reproduces the source `round`.
//! * The elongation is the true angular separation (latitude included),
//!   not the ecliptic-longitude difference; the morning/evening flags are
//!   longitude geometry only and say nothing about visibility.
//! * `planets` stays raw strings (not a parsed enum) so unknown names
//!   reproduce the source `Unknown planets: ...` text; `None` selects the
//!   nine default bodies, `Some(&[])` scans nothing and returns an empty
//!   collection (the source all-failed guard only fires on a non-empty
//!   target set).
//! * `solar_phase` is named for every body in the set, the Moon included:
//!   its elongation is the same astronomical quantity (angular distance
//!   from the Sun) and the dark of the Moon is exactly the interval in
//!   which it is under the beams. What a school then does with a combust
//!   Moon is the school's business; withholding the datum would be a
//!   judgement, and the library does not make those.
//! * A central solar eclipse is not a promise of cazimi, and the reason is
//!   the frame: the published elongation is geocentric while an eclipse is
//!   a topocentric alignment, and lunar parallax between the two reaches
//!   about a degree. The 2026-08-12 totality bottoms out at a geocentric
//!   0.891865° (`combust`) while 2027-08-02 reaches 0.144957° (`cazimi`);
//!   cazimi at totality is what the observer under the shadow sees, the
//!   published number what the Earth's centre sees.
//! * Invalid moments and unknown planet names retain typed `ValueError`
//!   metadata. An entirely failed nonempty request is an application error;
//!   backend and supplied-provider diagnostics are preserved for logging.
//! * Per-planet backend failures are warn-and-skip inputs: the planet is
//!   omitted while the rest of the collection still computes. Only the
//!   all-failed case (a non-empty request yielding no phenomena) aborts
//!   with the source "backend may be unavailable" text. Native warning events
//!   use the existing log facade; Python invokes its current defining logger.
//! * The source `from_subject` refuses composite subjects (`julian_day`
//!   `None`) with an explicit error. Rust [`Subject`]
//!   always carries a Julian Day (composites are a separate
//!   [`CompositeSubject`](crate::subjects::composite::CompositeSubject) type that has
//!   no single moment), so there is no `None` to guard: passing a composite
//!   moment is a type error, not a runtime refusal. This is documented here
//!   instead of checked.
//! * Threshold rejection texts embed the caller-supplied floats. Python
//!   `repr` and Rust display agree on ordinary decimals and differ only on
//!   integral values (`17.0` vs `17`); integral cut-offs render with one
//!   decimal so the common texts match verbatim.

/// Typed selection, calculation and result projection shared by native callers.
mod computation;
pub use computation::{PhenomenaPlan, PhenomenaSource};

use serde::{Deserialize, Serialize};

use crate::backend::PhenomenaService;
use crate::configuration::settings::BodyId;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::Subject;
use crate::foundation::numbers::round_half_even;

// ---------------------------------------------------------------------------
// Vocabulary
// ---------------------------------------------------------------------------

/// The nine bodies phenomena are meaningful for, in source order.
///
/// The Sun is its own reference (elongation zero by definition), the lunar
/// nodes/apsides have no disc to illuminate, and fixed stars are not
/// supported by the underlying call — all are rejected as unknown names.
pub const PHENOMENA_PLANETS: [(&str, i32); 9] = [
    ("Moon", 1),
    ("Mercury", 2),
    ("Venus", 3),
    ("Mars", 4),
    ("Jupiter", 5),
    ("Saturn", 6),
    ("Uranus", 7),
    ("Neptune", 8),
    ("Pluto", 9),
];

/// Bodies that can be morning/evening stars (source `_INFERIOR_PLANETS`).
pub const INFERIOR_PLANETS: [&str; 2] = ["Mercury", "Venus"];

/// How near the Sun a body is, named as a condition of visibility.
///
/// Ordered inside-out: `"cazimi"` (in the heart of the Sun), `"combust"`
/// (burnt, invisible), `"under_the_beams"` (still in the Sun's rays),
/// `"free"` (clear). The quantity read against the cut-offs is the true
/// angular separation from the Sun (the elongation the ephemeris reports,
/// latitude included), not the ecliptic-longitude difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SolarPhase {
    /// Below `cazimi_deg`: in the heart of the Sun.
    Cazimi,
    /// Below `combust_deg`: burnt (invisible).
    Combust,
    /// Below `under_beams_deg`: within the Sun's rays.
    UnderTheBeams,
    /// At or beyond `under_beams_deg`: clear of the Sun.
    Free,
}

impl SolarPhase {
    /// Source literal spelling (`"cazimi"`, `"combust"`,
    /// `"under_the_beams"`, `"free"`).
    pub fn as_str(self) -> &'static str {
        match self {
            SolarPhase::Cazimi => "cazimi",
            SolarPhase::Combust => "combust",
            SolarPhase::UnderTheBeams => "under_the_beams",
            SolarPhase::Free => "free",
        }
    }
}

/// The three elongation cut-offs naming a body's condition near the Sun.
///
/// Each value is a half-width in degrees from the Sun's centre as a true
/// angular separation. Defaults are the classical readings most often
/// quoted — 17 arcminutes (0.2833°) for cazimi, 8°30' for combustion, 17°
/// for the beams — but they are conventions, not measurements, so they are
/// parameters: pass a different instance and the labels move with it. The
/// instance actually used is echoed on the collection.
///
/// A set that does not widen outwards would make one of the four names
/// unreachable, so construction rejects it instead of silently starving a
/// label. Every cut-off must also be greater than zero (source `gt=0`).
///
/// Labels are read inside-out with strict comparisons ([`classify_solar_phase`]):
/// below `cazimi_deg` is cazimi, below `combust_deg` combust, below
/// `under_beams_deg` under the beams, at or beyond it free — so a body
/// sitting exactly on a cut-off takes the outer name.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SolarPhaseThresholds {
    /// Below this separation the body is in the heart of the Sun.
    pub cazimi_deg: f64,
    /// Below this separation the body is burnt (invisible).
    pub combust_deg: f64,
    /// Below this separation the body is still in the Sun's rays.
    pub under_beams_deg: f64,
}

impl Default for SolarPhaseThresholds {
    fn default() -> Self {
        SolarPhaseThresholds {
            cazimi_deg: 0.2833,
            combust_deg: 8.5,
            under_beams_deg: 17.0,
        }
    }
}

impl<'de> Deserialize<'de> for SolarPhaseThresholds {
    /// Admit an owned object in declaration order before checking widening.
    /// Missing fields use the existing defaults; each present scalar passes the
    /// shared non-strict numeric reader and positivity check before the next
    /// field. This retains the first field failure independently of input-key
    /// order. Null and malformed fields remain errors; unknown keys are ignored.
    /// The checked native error reports one failure, not Pydantic's error list.
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        use serde::de::Error as _;

        let fields = serde_json::Map::<String, serde_json::Value>::deserialize(deserializer)?;
        let defaults = Self::default();
        let mut values = [
            defaults.cazimi_deg,
            defaults.combust_deg,
            defaults.under_beams_deg,
        ];
        for (name, value) in ["cazimi_deg", "combust_deg", "under_beams_deg"]
            .into_iter()
            .zip(&mut values)
        {
            if let Some(raw) = fields.get(name) {
                *value = crate::foundation::model_validation::document::numeric_fields(raw)
                    .map_err(|error| D::Error::custom(format!("{name}: {error}")))?;
            }
            positive_threshold(name, *value).map_err(D::Error::custom)?;
        }
        Self::new(values[0], values[1], values[2]).map_err(D::Error::custom)
    }
}

/// Apply one field's positive half-width constraint in degrees.
/// NaN and nonpositive values retain the existing named-field diagnostic;
/// this primitive does not coerce a scalar or apply the widening model rule.
pub(crate) fn positive_threshold(name: &str, value: f64) -> Result<()> {
    if value.is_nan() || value <= 0.0 {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "{name}: Input should be greater than 0 (got {value}).",
        )));
    }
    Ok(())
}

impl SolarPhaseThresholds {
    /// Checked constructor (source `SolarPhaseThresholdsModel` validators).
    ///
    /// Positivity is checked first, in field order, mirroring the pin: the
    /// `gt=0` field constraints run before the widening model validator, so
    /// a non-positive cut-off reports the per-field refusal even when the
    /// set also fails to widen. Deserialization applies the same field checks
    /// immediately after each scalar conversion, then calls this constructor.
    /// Factory collection construction reapplies the shared widening rule only,
    /// matching admission of an existing canonical mutable instance.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] naming the offending field
    /// when a cut-off is not greater than zero (the pin raises the
    /// `greater_than` validation error there), or with the verbatim source
    /// text when the cut-offs do not widen strictly outwards.
    pub fn new(cazimi_deg: f64, combust_deg: f64, under_beams_deg: f64) -> Result<Self> {
        for (name, value) in [
            ("cazimi_deg", cazimi_deg),
            ("combust_deg", combust_deg),
            ("under_beams_deg", under_beams_deg),
        ] {
            positive_threshold(name, value)?;
        }
        let result = SolarPhaseThresholds {
            cazimi_deg,
            combust_deg,
            under_beams_deg,
        };
        result.validate_widening()?;
        Ok(result)
    }

    /// Apply the existing model-after widening rule to admitted half-widths.
    /// Fields are degrees; positivity and scalar admission remain separate. This
    /// is the same owner used by the checked constructor and mutable collection
    /// validation, without calculating phenomena or changing supplied values.
    ///
    /// # Errors
    /// Returns the existing canonical ValueError sentence when widths do not
    /// increase strictly from cazimi through combustion to the Sun's beams.
    pub(crate) fn validate_widening(&self) -> Result<()> {
        computation::validate_thresholds(self)
    }
}

/// Name a body's condition relative to the Sun from its elongation.
///
/// The cut-offs are walked inside-out with strict comparisons, so a body
/// sitting exactly on one takes the outer name. The argument must be the
/// already-rounded elongation the collection publishes (source
/// `round(elongation, 6)`), never the raw backend value.
///
/// ```rust
/// use kerykeion_core::sky::phenomena::{classify_solar_phase, SolarPhase, SolarPhaseThresholds};
///
/// let thresholds = SolarPhaseThresholds::default();
/// assert_eq!(classify_solar_phase(0.1, &thresholds), SolarPhase::Cazimi);
/// assert_eq!(classify_solar_phase(0.2833, &thresholds), SolarPhase::Combust);
/// assert_eq!(classify_solar_phase(90.0, &thresholds), SolarPhase::Free);
/// ```
pub fn classify_solar_phase(elongation: f64, thresholds: &SolarPhaseThresholds) -> SolarPhase {
    computation::classify(elongation, thresholds)
}

// ---------------------------------------------------------------------------
// Models (source field order)
// ---------------------------------------------------------------------------

/// Observational phenomena for a single planet at a specific moment.
///
/// Data comes from the backend `pheno_ut` call; the morning/evening flags
/// are pure longitude geometry (east/west of the Sun) for Mercury and
/// Venus only, `None` for every other body.
/// Stored numeric/boolean fields use shared non-strict scalar admission without
/// computing phenomena or deriving a phase. Optional flags and phase retain
/// nullable omitted defaults; labels stay plain caller-provided text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanetaryPhenomenon {
    /// Planet name.
    pub name: String,
    /// Sun–planet–Earth angle in degrees (`round(x, 6)`).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub phase_angle: f64,
    /// Illuminated fraction of the disc, 0.0–1.0 (`round(x, 6)`).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub phase: f64,
    /// Angular distance from the Sun in degrees (`round(x, 6)`).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub elongation: f64,
    /// Angular size as seen from Earth in degrees (`round(x, 8)`).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub apparent_diameter: f64,
    /// Visual brightness, lower = brighter (`round(x, 4)`).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub apparent_magnitude: f64,
    /// True when west of the Sun in longitude (Mercury/Venus only), so the
    /// planet rises before it. Purely geometric with no visibility
    /// threshold — read `solar_phase` for whether it can be seen.
    #[serde(default)]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub is_morning_star: Option<bool>,
    /// True when east of the Sun in longitude (Mercury/Venus only), so the
    /// planet sets after it. Purely geometric with no visibility
    /// threshold — read `solar_phase` for whether it can be seen.
    #[serde(default)]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub is_evening_star: Option<bool>,
    /// Condition relative to the Sun, read off the rounded elongation.
    #[serde(default)]
    pub solar_phase: Option<SolarPhase>,
}

/// Collection of planetary phenomena for a specific datetime.
/// Stored Julian Day input reuses the scalar reader without parsing the
/// timestamp or sorting the required phenomena list. Omitted thresholds keep
/// their existing default owner and validation; no values are reclassified.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanetaryPhenomenaCollection {
    /// ISO 8601 datetime (empty for bare Julian-Day requests).
    pub iso_datetime: String,
    /// Julian Day number (UT).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub julian_day: f64,
    /// Phenomena in the requested (canonical) planet order.
    pub phenomena: Vec<PlanetaryPhenomenon>,
    /// The cut-offs every `solar_phase` was labelled with.
    ///
    /// The pin gives this arm a `default_factory`, so a document omitting
    /// the key reads the classical triple (`SolarPhaseThresholds::default`).
    #[serde(default)]
    pub solar_phase_thresholds: SolarPhaseThresholds,
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// Calculate observational phenomena for planets.
///
/// Computes elongation, illumination fraction, phase angle, apparent
/// diameter/magnitude, geometric morning/evening-star status (Mercury and
/// Venus only) and the visibility condition relative to the Sun
/// (`solar_phase`).
///
/// The class-docstring usage example (`from_subject(subject)`) needs a live
/// backend and has no doctest counterpart here; the
/// [`classify_solar_phase`] doctest below covers the pure rule.
pub struct PlanetaryPhenomenaFactory;

impl PlanetaryPhenomenaFactory {
    /// Calculate phenomena from an existing astrological subject.
    ///
    /// The phenomena frame is always the default tropical session — the
    /// subject's own zodiac does not enter — and the collection echoes the
    /// subject's UTC clock.
    pub fn from_subject<B: PhenomenaService + ?Sized>(
        backend: &B,
        subject: &Subject,
        planets: Option<&[&str]>,
        solar_phase_thresholds: Option<SolarPhaseThresholds>,
    ) -> Result<PlanetaryPhenomenaCollection> {
        computation::from_subject(backend, subject, planets, solar_phase_thresholds)
    }

    /// Calculate phenomena from a Julian Day number (tropical frame).
    pub fn from_julian_day<B: PhenomenaService + ?Sized>(
        backend: &B,
        julian_day: f64,
        planets: Option<&[&str]>,
        solar_phase_thresholds: Option<SolarPhaseThresholds>,
    ) -> Result<PlanetaryPhenomenaCollection> {
        computation::from_julian_day(backend, julian_day, planets, solar_phase_thresholds)
    }
}

// ---------------------------------------------------------------------------
// Tests (closed-form stub proofs; production runs go through SwissBackend)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{EngineId, PhenomenaData};

    /// Deterministic stub: linear elongation geometry plus scripted
    /// failures, so every branching rule has a closed-form proof.
    struct Stub {
        sun_longitude: Option<f64>,
        fail_planets: Vec<i32>,
        fail_all: bool,
    }

    impl PhenomenaService for Stub {
        fn engine(&self) -> EngineId {
            EngineId::LibEphemeris
        }

        fn phenomena(&self, _julian_day: f64, body: BodyId) -> Result<PhenomenaData> {
            if self.fail_all || self.fail_planets.contains(&body.raw()) {
                return Err(KerykeionError::BackendFailure("stub outage".to_owned()));
            }
            // Elongation grows 10° per body id: Mercury(2) -> 20° free,
            // overridden per-test where tighter geometry is needed.
            let elongation = f64::from(body.raw()) * 10.0;
            Ok(PhenomenaData {
                phase_angle: elongation / 2.0,
                phase: 0.5,
                elongation,
                apparent_diameter: 0.01,
                apparent_magnitude: 1.23456,
            })
        }

        fn sun_longitude(&self, _julian_day: f64) -> Result<f64> {
            self.sun_longitude
                .ok_or_else(|| KerykeionError::BackendFailure("no sun".to_owned()))
        }

        fn planet_longitude(&self, _julian_day: f64, body: BodyId) -> Result<f64> {
            if self.fail_all || self.fail_planets.contains(&body.raw()) {
                return Err(KerykeionError::BackendFailure("stub outage".to_owned()));
            }
            Ok((f64::from(body.raw()) * 10.0) % 360.0)
        }
    }

    fn stub() -> Stub {
        Stub {
            sun_longitude: Some(0.0),
            fail_planets: Vec::new(),
            fail_all: false,
        }
    }

    #[test]
    fn failed_sun_read_does_not_query_inner_longitudes() {
        struct MissingSun(std::cell::Cell<usize>);
        impl PhenomenaService for MissingSun {
            fn engine(&self) -> EngineId {
                EngineId::Swiss
            }
            fn phenomena(&self, jd: f64, body: BodyId) -> Result<PhenomenaData> {
                stub().phenomena(jd, body)
            }
            fn sun_longitude(&self, _: f64) -> Result<f64> {
                Err(KerykeionError::BackendFailure("missing Sun".into()))
            }
            fn planet_longitude(&self, _: f64, _: BodyId) -> Result<f64> {
                self.0.set(self.0.get() + 1);
                Ok(10.0)
            }
        }
        let backend = MissingSun(Default::default());
        let result = PlanetaryPhenomenaFactory::from_julian_day(
            &backend,
            2451545.0,
            Some(&["Mercury", "Venus"]),
            None,
        )
        .unwrap();
        assert_eq!(result.phenomena.len(), 2);
        assert!(
            result
                .phenomena
                .iter()
                .all(|row| row.is_morning_star.is_none())
        );
        assert_eq!(backend.0.get(), 0);
    }
    #[test]
    fn canonical_outer_planet_json_retains_explicit_null_star_fields() {
        let result =
            PlanetaryPhenomenaFactory::from_julian_day(&stub(), 2451545.0, Some(&["Mars"]), None)
                .unwrap();
        let value = serde_json::to_value(result).unwrap();
        let row = &value["phenomena"][0];
        for field in ["is_morning_star", "is_evening_star"] {
            assert!(row.as_object().unwrap().contains_key(field), "{field}");
            assert!(row[field].is_null());
        }
    }
    #[test]
    fn supplied_literal_thresholds_validate_at_the_collection_stage() {
        struct Traced(std::cell::RefCell<Vec<&'static str>>);
        impl PhenomenaService for Traced {
            fn engine(&self) -> EngineId {
                EngineId::Swiss
            }
            fn phenomena(&self, jd: f64, body: BodyId) -> Result<PhenomenaData> {
                self.0.borrow_mut().push("phenomena");
                stub().phenomena(jd, body)
            }
            fn sun_longitude(&self, _: f64) -> Result<f64> {
                self.0.borrow_mut().push("sun");
                Ok(0.0)
            }
            fn planet_longitude(&self, _: f64, _: BodyId) -> Result<f64> {
                unreachable!("outer planet")
            }
        }
        let backend = Traced(Default::default());
        let result = PlanetaryPhenomenaFactory::from_julian_day(
            &backend,
            2451545.0,
            Some(&["Mars"]),
            Some(SolarPhaseThresholds {
                cazimi_deg: 9.0,
                combust_deg: 8.5,
                under_beams_deg: 17.0,
            }),
        );
        assert_eq!(&*backend.0.borrow(), &["sun", "phenomena"]);
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("cazimi_deg (9.0) < combust_deg (8.5)")
        );
    }
    #[test]
    fn strict_cutoff_boundaries_take_the_outer_name() {
        let thresholds = SolarPhaseThresholds::default();
        assert_eq!(
            classify_solar_phase(0.28329, &thresholds),
            SolarPhase::Cazimi
        );
        assert_eq!(
            classify_solar_phase(0.2833, &thresholds),
            SolarPhase::Combust
        );
        assert_eq!(
            classify_solar_phase(8.5, &thresholds),
            SolarPhase::UnderTheBeams
        );
        assert_eq!(classify_solar_phase(17.0, &thresholds), SolarPhase::Free);
    }

    #[test]
    fn custom_thresholds_move_the_labels() {
        let thresholds = SolarPhaseThresholds::new(1.0, 2.0, 3.0).unwrap();
        assert_eq!(classify_solar_phase(0.5, &thresholds), SolarPhase::Cazimi);
        assert_eq!(classify_solar_phase(1.0, &thresholds), SolarPhase::Combust);
        assert_eq!(
            classify_solar_phase(2.5, &thresholds),
            SolarPhase::UnderTheBeams
        );
        assert_eq!(classify_solar_phase(3.0, &thresholds), SolarPhase::Free);
    }

    #[test]
    fn non_widening_thresholds_fail_with_the_source_text() {
        let err = SolarPhaseThresholds::new(8.5, 0.2833, 17.0).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Solar-phase thresholds must widen outwards: cazimi_deg (8.5) < combust_deg (0.2833) < under_beams_deg (17.0)."
        );
        let err = SolarPhaseThresholds::new(0.2833, 17.0, 17.0).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Solar-phase thresholds must widen outwards: cazimi_deg (0.2833) < combust_deg (17.0) < under_beams_deg (17.0)."
        );
    }

    #[test]
    fn non_positive_thresholds_fail_before_the_widening_check() {
        // Pin `gt=0` field constraints (probed): zero and negatives refuse
        // per field, before the widening validator runs.
        let err = SolarPhaseThresholds::new(0.0, 8.5, 17.0).unwrap_err();
        assert_eq!(
            err.to_string(),
            "cazimi_deg: Input should be greater than 0 (got 0)."
        );
        let err = SolarPhaseThresholds::new(0.2833, -2.0, 17.0).unwrap_err();
        assert_eq!(
            err.to_string(),
            "combust_deg: Input should be greater than 0 (got -2)."
        );
        // Positivity wins over widening when both fail (pin field order).
        let err = SolarPhaseThresholds::new(9.0, -8.5, 17.0).unwrap_err();
        assert_eq!(
            err.to_string(),
            "combust_deg: Input should be greater than 0 (got -8.5)."
        );
        let err = SolarPhaseThresholds::new(f64::NAN, 8.5, 17.0).unwrap_err();
        assert_eq!(
            err.to_string(),
            "cazimi_deg: Input should be greater than 0 (got NaN)."
        );
    }

    #[test]
    fn morning_evening_geometry_west_rises_first() {
        // Sun at 100°: Mercury at 20° is west -> morning star; Venus at
        // 30° is west as well. Flip the Sun past them for evening.
        let backend = Stub {
            sun_longitude: Some(100.0),
            ..stub()
        };
        let collection = PlanetaryPhenomenaFactory::from_julian_day(
            &backend,
            2460000.5,
            Some(&["Mercury", "Venus"]),
            None,
        )
        .unwrap();
        assert_eq!(collection.phenomena.len(), 2);
        for phenomenon in &collection.phenomena {
            assert_eq!(phenomenon.is_morning_star, Some(true));
            assert_eq!(phenomenon.is_evening_star, Some(false));
        }

        let backend = Stub {
            sun_longitude: Some(10.0),
            ..stub()
        };
        let collection = PlanetaryPhenomenaFactory::from_julian_day(
            &backend,
            2460000.5,
            Some(&["Mercury", "Venus"]),
            None,
        )
        .unwrap();
        for phenomenon in &collection.phenomena {
            assert_eq!(phenomenon.is_morning_star, Some(false));
            assert_eq!(phenomenon.is_evening_star, Some(true));
        }
    }

    #[test]
    fn morning_evening_wraps_past_zero() {
        // Planet at 350° with the Sun at 10°: the raw difference is +340°,
        // west of the Sun -> morning star despite the 0° seam.
        struct Wrap;
        impl PhenomenaService for Wrap {
            fn engine(&self) -> EngineId {
                EngineId::LibEphemeris
            }
            fn phenomena(&self, _: f64, _: BodyId) -> Result<PhenomenaData> {
                Ok(PhenomenaData {
                    phase_angle: 1.0,
                    phase: 0.9,
                    elongation: 20.0,
                    apparent_diameter: 0.01,
                    apparent_magnitude: 0.0,
                })
            }
            fn sun_longitude(&self, _: f64) -> Result<f64> {
                Ok(10.0)
            }
            fn planet_longitude(&self, _: f64, _: BodyId) -> Result<f64> {
                Ok(350.0)
            }
        }
        let collection =
            PlanetaryPhenomenaFactory::from_julian_day(&Wrap, 2460000.5, Some(&["Venus"]), None)
                .unwrap();
        assert_eq!(collection.phenomena[0].is_morning_star, Some(true));
        assert_eq!(collection.phenomena[0].is_evening_star, Some(false));
    }

    #[test]
    fn outer_planets_carry_no_star_flags() {
        let collection =
            PlanetaryPhenomenaFactory::from_julian_day(&stub(), 2460000.5, Some(&["Mars"]), None)
                .unwrap();
        assert_eq!(collection.phenomena[0].is_morning_star, None);
        assert_eq!(collection.phenomena[0].is_evening_star, None);
    }

    #[test]
    fn failed_sun_read_keeps_planets_with_null_flags() {
        let backend = Stub {
            sun_longitude: None,
            ..stub()
        };
        let collection = PlanetaryPhenomenaFactory::from_julian_day(
            &backend,
            2460000.5,
            Some(&["Mercury"]),
            None,
        )
        .unwrap();
        assert_eq!(collection.phenomena.len(), 1);
        assert_eq!(collection.phenomena[0].is_morning_star, None);
    }

    #[test]
    fn per_planet_failure_skips_while_rest_compute() {
        let backend = Stub {
            fail_planets: vec![2],
            ..stub()
        };
        let collection = PlanetaryPhenomenaFactory::from_julian_day(
            &backend,
            2460000.5,
            Some(&["Mercury", "Venus"]),
            None,
        )
        .unwrap();
        assert_eq!(collection.phenomena.len(), 1);
        assert_eq!(collection.phenomena[0].name, "Venus");
    }

    #[test]
    fn all_failed_raises_with_the_source_text() {
        let backend = Stub {
            fail_all: true,
            ..stub()
        };
        let err = PlanetaryPhenomenaFactory::from_julian_day(
            &backend,
            2460000.5,
            Some(&["Mercury", "Venus"]),
            None,
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "Failed to calculate phenomena for all requested planets (Mercury, Venus); the ephemeris backend may be unavailable or out of range. See logs for per-planet errors."
        );
    }

    #[test]
    fn empty_planet_list_returns_an_empty_collection() {
        let collection =
            PlanetaryPhenomenaFactory::from_julian_day(&stub(), 2460000.5, Some(&[]), None)
                .unwrap();
        assert!(collection.phenomena.is_empty());
    }

    #[test]
    fn unknown_planets_text_lists_sorted_names_and_valid_set() {
        let err = PlanetaryPhenomenaFactory::from_julian_day(
            &stub(),
            2460000.5,
            Some(&["mercury", "Venuss", "Venus"]),
            None,
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "Unknown planets: Venuss, mercury. Valid: Moon, Mercury, Venus, Mars, Jupiter, Saturn, Uranus, Neptune, Pluto"
        );
    }

    #[test]
    fn non_finite_julian_day_fails_with_the_source_text() {
        let err =
            PlanetaryPhenomenaFactory::from_julian_day(&stub(), f64::NAN, None, None).unwrap_err();
        assert_eq!(err.to_string(), "julian_day must be a finite number");
    }

    #[test]
    fn rounding_places_and_label_use_the_published_value() {
        // 8.49999995 rounds to 8.5 at six places: the label must read the
        // rounded value (under_the_beams), not the raw one (combust).
        struct Edge;
        impl PhenomenaService for Edge {
            fn engine(&self) -> EngineId {
                EngineId::LibEphemeris
            }
            fn phenomena(&self, _: f64, _: BodyId) -> Result<PhenomenaData> {
                Ok(PhenomenaData {
                    phase_angle: 1.0,
                    phase: 0.123456789,
                    elongation: 8.49999995,
                    apparent_diameter: 0.012345678912,
                    apparent_magnitude: 1.23455,
                })
            }
            fn sun_longitude(&self, _: f64) -> Result<f64> {
                Ok(0.0)
            }
            fn planet_longitude(&self, _: f64, _: BodyId) -> Result<f64> {
                Ok(8.49999995)
            }
        }
        let collection =
            PlanetaryPhenomenaFactory::from_julian_day(&Edge, 2460000.5, Some(&["Mars"]), None)
                .unwrap();
        let phenomenon = &collection.phenomena[0];
        assert_eq!(phenomenon.elongation, 8.5);
        assert_eq!(phenomenon.solar_phase, Some(SolarPhase::UnderTheBeams));
        assert_eq!(phenomenon.phase, round_half_even(0.123456789, 6));
        assert_eq!(
            phenomenon.apparent_diameter,
            round_half_even(0.012345678912, 8)
        );
        assert_eq!(phenomenon.apparent_magnitude, round_half_even(1.23455, 4));
    }

    #[test]
    fn collection_thresholds_default_like_pin() {
        // `PlanetaryPhenomenaCollectionModel` gives `solar_phase_thresholds`
        // a `default_factory` (probed live at the pin: not required, fills
        // 0.2833/8.5/17.0). A document omitting the key must still validate.
        let collection: PlanetaryPhenomenaCollection = serde_json::from_value(serde_json::json!({
            "iso_datetime": "2024-01-01T00:00:00",
            "julian_day": 2460310.5,
            "phenomena": [],
        }))
        .unwrap();
        assert_eq!(
            collection.solar_phase_thresholds,
            SolarPhaseThresholds::default()
        );
        // The pin defaults every cut-off too, so `{}` reads the same triple.
        let thresholds: SolarPhaseThresholds =
            serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(
            (
                thresholds.cazimi_deg,
                thresholds.combust_deg,
                thresholds.under_beams_deg
            ),
            (0.2833, 8.5, 17.0)
        );
    }
}

/// Stored phenomenon metadata is supplied directly: no ephemeris/provider,
/// solar-phase classification, threshold validation redo or moment calculation.
#[cfg(test)]
mod stored_result_admission {
    use super::{PlanetaryPhenomenaCollection, PlanetaryPhenomenon, SolarPhaseThresholds};
    use serde_json::{Value, json};

    /// A complete required leaf; the three nullable fields are initially absent.
    fn phenomenon() -> Value {
        json!({"name":"00031", "phase_angle":12.5, "phase":0.25,
               "elongation":99.5, "apparent_diameter":0.125,
               "apparent_magnitude":-2.5})
    }

    /// Supply a collection without asking the factory to derive its instant.
    fn collection(leaf: Value) -> Value {
        json!({"iso_datetime":"00012", "julian_day":1.25, "phenomena":[leaf]})
    }

    #[test]
    fn stored_phenomenon_float_fields_use_shared_scalar_admission() {
        let expected: PlanetaryPhenomenon = serde_json::from_value(phenomenon()).unwrap();
        for (field, raw) in [
            ("phase_angle", json!(" \t1_2.5\n")),
            ("phase", json!("0.25")),
            ("elongation", json!("99.5e0")),
            ("apparent_diameter", json!("0.125")),
            ("apparent_magnitude", json!("-2.5")),
        ] {
            let mut supplied = phenomenon();
            supplied[field] = raw;
            let direct: PlanetaryPhenomenon = serde_json::from_value(supplied.clone()).unwrap();
            assert_eq!(direct, expected, "{field}");
            let nested: PlanetaryPhenomenaCollection =
                serde_json::from_value(collection(supplied)).unwrap();
            assert_eq!(nested.phenomena, vec![expected.clone()], "{field}");
        }
        let mut supplied = phenomenon();
        for field in [
            "phase_angle",
            "phase",
            "elongation",
            "apparent_diameter",
            "apparent_magnitude",
        ] {
            supplied[field] = json!(true);
        }
        let direct: PlanetaryPhenomenon = serde_json::from_value(supplied).unwrap();
        assert_eq!(
            (
                direct.phase_angle,
                direct.phase,
                direct.elongation,
                direct.apparent_diameter,
                direct.apparent_magnitude
            ),
            (1.0, 1.0, 1.0, 1.0, 1.0)
        );
    }

    #[test]
    fn stored_phenomenon_optional_flags_keep_nullable_defaults_and_boolean_grammar() {
        let omitted: PlanetaryPhenomenon = serde_json::from_value(phenomenon()).unwrap();
        assert_eq!(omitted.is_morning_star, None);
        assert_eq!(omitted.is_evening_star, None);
        assert_eq!(omitted.solar_phase, None);
        for field in ["is_morning_star", "is_evening_star"] {
            for (raw, expected) in [
                (json!("TrUe"), true),
                (json!(1), true),
                (json!("off"), false),
                (json!(0), false),
            ] {
                let mut supplied = phenomenon();
                supplied[field] = raw;
                let direct: PlanetaryPhenomenon = serde_json::from_value(supplied.clone()).unwrap();
                assert_eq!(
                    serde_json::to_value(&direct).unwrap()[field],
                    json!(expected)
                );
                let nested: PlanetaryPhenomenaCollection =
                    serde_json::from_value(collection(supplied)).unwrap();
                assert_eq!(nested.phenomena, vec![direct]);
            }
            let mut supplied = phenomenon();
            supplied[field] = Value::Null;
            assert_eq!(
                serde_json::from_value::<PlanetaryPhenomenon>(supplied).unwrap(),
                omitted
            );
        }
        for label in ["cazimi", "combust", "under_the_beams", "free"] {
            let mut supplied = phenomenon();
            supplied["solar_phase"] = json!(label);
            let direct: PlanetaryPhenomenon = serde_json::from_value(supplied).unwrap();
            assert_eq!(direct.solar_phase.unwrap().as_str(), label);
        }
        let mut null = phenomenon();
        null["solar_phase"] = Value::Null;
        assert_eq!(
            serde_json::from_value::<PlanetaryPhenomenon>(null).unwrap(),
            omitted
        );
    }

    #[test]
    fn stored_phenomena_collection_admits_its_julian_day_and_retains_threshold_default() {
        let expected: PlanetaryPhenomenaCollection =
            serde_json::from_value(collection(phenomenon())).unwrap();
        for raw in [json!(" \t1.25\n"), json!("1.25e0")] {
            let mut supplied = collection(phenomenon());
            supplied["julian_day"] = raw;
            assert_eq!(
                serde_json::from_value::<PlanetaryPhenomenaCollection>(supplied).unwrap(),
                expected
            );
        }
        assert_eq!(expected.iso_datetime, "00012");
        assert_eq!(
            expected.solar_phase_thresholds,
            SolarPhaseThresholds::default()
        );
        let mut supplied = collection(phenomenon());
        supplied["julian_day"] = json!(true);
        let got: PlanetaryPhenomenaCollection = serde_json::from_value(supplied).unwrap();
        assert_eq!(got.julian_day, 1.0);
        assert_eq!(got.solar_phase_thresholds, expected.solar_phase_thresholds);
    }

    #[test]
    fn stored_phenomena_required_null_literal_and_scalar_failures_remain_checked() {
        let original = phenomenon();
        for field in original.as_object().unwrap().keys() {
            let mut missing = original.clone();
            missing.as_object_mut().unwrap().remove(field);
            let mut null = original.clone();
            null[field] = Value::Null;
            for supplied in [missing, null] {
                assert!(
                    serde_json::from_value::<PlanetaryPhenomenon>(supplied.clone()).is_err(),
                    "{field}"
                );
                assert!(
                    serde_json::from_value::<PlanetaryPhenomenaCollection>(collection(supplied))
                        .is_err(),
                    "nested {field}"
                );
            }
        }
        for (field, invalid) in [
            ("name", json!(31)),
            ("phase_angle", json!("not-angle")),
            ("phase", json!("NaN")),
            ("elongation", json!("bad")),
            ("apparent_diameter", json!("bad")),
            ("apparent_magnitude", json!("bad")),
            ("is_morning_star", json!("maybe")),
            ("is_evening_star", json!(2)),
            ("solar_phase", json!("Free")),
            ("solar_phase", json!("unknown")),
            ("solar_phase", json!(31)),
        ] {
            let mut supplied = original.clone();
            supplied[field] = invalid;
            assert!(
                serde_json::from_value::<PlanetaryPhenomenon>(supplied.clone()).is_err(),
                "{field}"
            );
            assert!(
                serde_json::from_value::<PlanetaryPhenomenaCollection>(collection(supplied))
                    .is_err(),
                "nested {field}"
            );
        }
        let original = collection(phenomenon());
        for field in ["iso_datetime", "julian_day", "phenomena"] {
            let mut missing = original.clone();
            missing.as_object_mut().unwrap().remove(field);
            let mut null = original.clone();
            null[field] = Value::Null;
            for supplied in [missing, null] {
                assert!(
                    serde_json::from_value::<PlanetaryPhenomenaCollection>(supplied).is_err(),
                    "collection {field}"
                );
            }
        }
        for (field, invalid) in [
            ("iso_datetime", json!(31)),
            ("julian_day", json!("not-day")),
            ("phenomena", json!([null])),
        ] {
            let mut supplied = original.clone();
            supplied[field] = invalid;
            assert!(
                serde_json::from_value::<PlanetaryPhenomenaCollection>(supplied).is_err(),
                "collection {field}"
            );
        }
        let mut supplied = original;
        supplied["solar_phase_thresholds"] = Value::Null;
        assert!(serde_json::from_value::<PlanetaryPhenomenaCollection>(supplied).is_err());
    }

    #[test]
    fn stored_phenomena_keep_supplied_labels_order_and_values_without_classification() {
        let mut first = phenomenon();
        first["name"] = json!("owned outer body");
        first["phase"] = json!(2.5);
        first["solar_phase"] = json!("cazimi");
        let mut second = first.clone();
        second["name"] = json!("00032");
        second["apparent_magnitude"] = json!(-99.0);
        let raw = json!({"iso_datetime":"00012", "julian_day":-1.25,
                         "phenomena":[first.clone(),second.clone(),first.clone()], "extra":"ignored"});
        let stored: PlanetaryPhenomenaCollection = serde_json::from_value(raw).unwrap();
        assert_eq!(stored.julian_day, -1.25);
        assert_eq!(
            stored
                .phenomena
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["owned outer body", "00032", "owned outer body"]
        );
        assert_eq!(stored.phenomena[0].phase, 2.5);
        assert_eq!(stored.phenomena[0].solar_phase.unwrap().as_str(), "cazimi");
        assert_eq!(stored.phenomena[1].apparent_magnitude, -99.0);
        let encoded = serde_json::to_value(stored).unwrap();
        assert_eq!(encoded["phenomena"][0]["name"], first["name"]);
        assert_eq!(encoded["phenomena"][1]["name"], second["name"]);
        assert_eq!(encoded["phenomena"][2]["name"], first["name"]);
        let empty: PlanetaryPhenomenaCollection =
            serde_json::from_value(json!({"iso_datetime":"owned","julian_day":0,"phenomena":[]}))
                .unwrap();
        assert!(empty.phenomena.is_empty());
    }
}
