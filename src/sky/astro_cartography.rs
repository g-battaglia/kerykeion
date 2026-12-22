//! Astro-cartography (angular planetary lines) in mundo.
//!
//! Python counterpart: `kerykeion/astro_cartography/factory.py`
//! (`AstroCartographyFactory.compute`, `ACGLineModel`, `ACGLinePointModel`)
//! at the pinned Kerykeion 6.1.1 baseline.
//!
//! The three names of the source package surface map one to one:
//! [`AstroCartographyFactory`] keeps its name, `ACGLineModel` is [`AcgLine`]
//! and `ACGLinePointModel` is [`AcgLinePoint`].
//!
//! For a fixed birth instant the factory marks where each planet's angular
//! lines fall across the globe: the **MC** line is the meridian where the
//! body culminates (geographic longitude `RA − GST`), **IC** its
//! antimeridian, and **ASC**/**DSC** the rising/setting lines obtained by
//! solving, per scanned latitude `φ`, the geometric-horizon equation
//! `cos H = −tan(φ) · tan(δ)` for the hour angle `H` (`−H₀` rising,
//! `+H₀` setting). Latitudes with `|cos H₀| > 1` are circumpolar (or never
//! rise) and contribute no ASC/DSC point.
//!
//! Symbols: `α` right ascension, `δ` declination (both true equatorial
//! coordinates of date, degrees), `GST` Greenwich sidereal time (degrees),
//! `φ` geographic latitude (degrees). Longitudes are east-positive wrapped
//! to `[-180, 180)`; latitudes stay in `[-90, 90]`.
//!
//! The lines are zodiac- and perspective-independent: equatorial coordinates
//! come from the same default-session true-equatorial fetch the source builds
//! with `FLG_EQUATORIAL` and the sidereal flag masked out of a bare
//! `ephemeris_session()` (apparent geocentric), so a tropical and a sidereal
//! chart of one instant produce identical lines — as do heliocentric,
//! planetocentric and topocentric charts (planet selection still follows the
//! subject, so a center body stays excluded). Because the fetch is equatorial
//! rather than a zodiacal projection at latitude zero, bodies with nonzero
//! ecliptic latitude (Moon, Pluto, ...) land where reference ACG maps (the
//! Jim Lewis convention, as drawn by astro.com) place them instead of where
//! their zodiacal degree would project. Atmospheric refraction is ignored
//! (geometric horizon, the Jim Lewis convention).
//!
//! Backend boundary: equatorial coordinates and Greenwich sidereal time
//! arrive through the neutral [`EquatorialService`] / [`TimeAngleService`]
//! contracts in the default apparent-geocentric frame. The provider supplies
//! both equatorial positions and `sidereal_time`.
//!
//! Both entry points share admission, the latitude grid and line geometry.
//! Typed Rust providers stream one body at a time. The Python binding reads
//! all selected bodies in one session, releases it, then projects their
//! coordinates in the same order via [`AcgPrepared::project`].
//!
//! Typed interface limitations:
//! - The midpoint-composite `julian_day=None` refusal is type-level: Rust
//!   [`Subject`] carries an `f64` Julian Day, so only the non-finite
//!   guard has a runtime text.
//! - `planets`/`lat_range` arrive typed (`Vec<String>`, `(f64, f64)`), so
//!   the source's string/bool/sequence-shape guards have no runtime arm;
//!   their texts are recorded in the module docs, not raised.
//! - Float rendering inside error texts uses the source `str(float)` shape
//!   (`200.0`, `nan`); a Rust `f64` always renders the float form, so an
//!   integer-typed caller value would print `2.0` where Python prints `2`.
//! - `lat_range` renders as a `(min, max)` pair of floats rather than the
//!   source tuple/list spelling.
//! - `ACGLineModel`/`ACGLinePointModel` subscript access (`line["planet"]`
//!   via `SubscriptableBaseModel`) has no typed equivalent: use field access.
//!
//! # Example
//!
//! ```rust
//! use kerykeion_core::sky::astro_cartography::{AcgOptions, AstroCartographyFactory};
//! use kerykeion_core::backend::{EngineId, EquatorialPosition, EquatorialRequest, EquatorialService, TimeAngleService};
//! use kerykeion_core::foundation::models::Subject;
//! # fn subject() -> Subject { unimplemented!() }
//!
//! struct Stub;
//! impl EquatorialService for Stub {
//!     fn engine(&self) -> EngineId { EngineId::LibEphemeris }
//!     fn equatorial(&self, r: &EquatorialRequest) -> kerykeion_core::Result<EquatorialPosition> {
//!         Ok(EquatorialPosition { right_ascension: 100.0, declination: 5.0 })
//!     }
//! }
//! impl TimeAngleService for Stub {
//!     fn engine(&self) -> EngineId { EngineId::LibEphemeris }
//!     fn true_obliquity(&self, _jd: f64) -> kerykeion_core::Result<f64> { Ok(23.44) }
//!     fn greenwich_sidereal_time_hours(&self, _jd: f64) -> kerykeion_core::Result<f64> { Ok(6.0) }
//! }
//!
//! # fn run(subject: &Subject) -> kerykeion_core::Result<()> {
//! let lines = AstroCartographyFactory::compute(&Stub, subject, &AcgOptions::default())?;
//! assert!(lines.iter().any(|l| l.planet == "Sun"));
//! # Ok(())
//! # }
//! ```

/// Typed input, shared latitude grid and angular-line geometry.
mod angular_lines;
pub use angular_lines::{
    AcgEphemeris, AcgLatitudes, AcgNumber, AcgPlanet, AcgPlanets, AcgPrepared, AcgPreparedOptions,
    AcgSettings, compute_prepared, prepare_options, prepare_subject,
};

use serde::{Deserialize, Serialize};
use std::fmt;

use crate::backend::{EquatorialRequest, EquatorialService, TimeAngleService};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::Subject;
use crate::foundation::numbers::round_half_even;
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::Perspective;

/// Planets the astro-cartography factory can draw lines for, in source order.
///
/// The identifiers match `POINT_NUMBER_MAP` (Sun 0 … Pluto 9); only these
/// ten bodies have angular lines. The source keeps the same list twice
/// (`_ACG_PLANET_IDS` keys and `PLANETS`); they agree here by construction.
pub const ACG_PLANETS: [&str; 10] = [
    "Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn", "Uranus", "Neptune", "Pluto",
];

/// Upper bound on the projected number of line points for one `compute` call.
///
/// Generous enough for high-resolution maps (step 0.01 over the full
/// default range with all ten planets stays under it) while still rejecting
/// pathological grids that would hang the process. Mirrors
/// `AstroCartographyFactory.MAX_PROJECTED_POINTS`.
pub const MAX_PROJECTED_POINTS: u64 = 1_000_000;

/// Angular-line kind of one [`AcgLine`].
///
/// Serializes as the source two-to-three-letter code (`"ASC"`, `"DSC"`,
/// `"MC"`, `"IC"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AcgLineType {
    /// Rising line (hour angle `−H₀`).
    #[serde(rename = "ASC")]
    Asc,
    /// Setting line (hour angle `+H₀`).
    #[serde(rename = "DSC")]
    Dsc,
    /// Culmination meridian (`RA − GST`).
    #[serde(rename = "MC")]
    Mc,
    /// Anti-culmination meridian (`MC + 180°`).
    #[serde(rename = "IC")]
    Ic,
}

impl AcgLineType {
    /// Source code of the line kind (`"ASC"`, `"DSC"`, `"MC"`, `"IC"`).
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            AcgLineType::Asc => "ASC",
            AcgLineType::Dsc => "DSC",
            AcgLineType::Mc => "MC",
            AcgLineType::Ic => "IC",
        }
    }
}

impl fmt::Display for AcgLineType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// A single geographic point on a planetary angular line.
///
/// Field order mirrors `ACGLinePointModel`: longitude first, then latitude.
/// Factory-generated longitude is east-positive in `[-180, 180)` (exactly
/// `180°` wraps to `−180°`); generated latitude is north-positive in `[-90, 90]`.
/// Stored coordinates use the shared non-strict float field reader; the source
/// descriptions do not impose geographic bounds on stored model input.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AcgLinePoint {
    /// Geographic longitude, decimal degrees, east-positive.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub longitude: f64,
    /// Geographic latitude, decimal degrees, north-positive.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub latitude: f64,
}

/// One planetary angular line on the astro-cartography map.
///
/// Field order mirrors `ACGLineModel`: planet, line type, points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcgLine {
    /// Planet name (`"Sun"` … `"Pluto"`).
    pub planet: String,
    /// Which angular line this is.
    pub line_type: AcgLineType,
    /// Geographic coordinates of the line, south to north.
    pub points: Vec<AcgLinePoint>,
}

/// Options for [`AstroCartographyFactory::compute`], mirroring the source
/// keyword arguments and defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct AcgOptions {
    /// Latitude scanning step in degrees (default `1.0`). Must be finite
    /// and positive; a non-positive step would never advance the scan loop.
    pub step: f64,
    /// Accepted and ignored since source v6 (the horizon equation is solved
    /// exactly, so there is no proximity matching). Kept for backward
    /// compatibility with callers that still pass it.
    pub tolerance: Option<f64>,
    /// `(min, max)` latitude bounds in degrees (default `(-66, 66)`,
    /// avoiding the poles). Both bounds finite, within `−90..=90`, minimum
    /// first.
    pub lat_range: (f64, f64),
    /// Planet names to draw. `None` selects Sun through Pluto; an explicit
    /// list is order-preserving deduplicated, and unknown entries raise.
    pub planets: Option<Vec<String>>,
}

impl Default for AcgOptions {
    fn default() -> Self {
        AcgOptions {
            step: 1.0,
            tolerance: None,
            lat_range: (-66.0, 66.0),
            planets: None,
        }
    }
}

/// Factory computing astro-cartography lines for a natal chart.
///
/// Mirrors `AstroCartographyFactory.compute`: one entry per planet per line
/// type (`MC`, `IC`, then `ASC`/`DSC` when the body rises at all), planets
/// in the requested order.
pub struct AstroCartographyFactory;

impl AstroCartographyFactory {
    /// Compute the angular lines for `subject` through `backend`.
    ///
    /// The backend supplies Greenwich sidereal time plus each selected
    /// planet's true equatorial coordinates in the default apparent-geocentric
    /// frame (zodiac never sidereal, subject perspective never applied). Planets missing
    /// from the subject (the source `getattr(subject, name.lower()) is None`
    /// guard, mirroring the subject's active-points selection) are skipped;
    /// when none remain the result is empty. A backend failure for a
    /// selected planet aborts the computation — the source has no
    /// warn-and-skip branch here.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] carrying the verbatim source
    /// text for unknown planets, a non-finite/non-positive step, malformed
    /// latitude bounds, a non-finite Julian Day, or a grid past the
    /// million-point safety limit. Infinite provider declination raises the
    /// checked `math domain error` at its horizon scan, before fetching the
    /// next body. Backend failures propagate unchanged.
    pub fn compute<B>(backend: &B, subject: &Subject, options: &AcgOptions) -> Result<Vec<AcgLine>>
    where
        B: EquatorialService + TimeAngleService + ?Sized,
    {
        angular_lines::compute(backend, subject, options)
    }
}

/// Whether `subject` carries the planet channel (source
/// `getattr(subject, name.lower(), None) is not None`).
fn subject_has_planet(subject: &Subject, name: &str) -> bool {
    match name {
        "Sun" => subject.sun.is_some(),
        "Moon" => subject.moon.is_some(),
        "Mercury" => subject.mercury.is_some(),
        "Venus" => subject.venus.is_some(),
        "Mars" => subject.mars.is_some(),
        "Jupiter" => subject.jupiter.is_some(),
        "Saturn" => subject.saturn.is_some(),
        "Uranus" => subject.uranus.is_some(),
        "Neptune" => subject.neptune.is_some(),
        "Pluto" => subject.pluto.is_some(),
        _ => false,
    }
}

/// Point kind of a supported ACG planet name (callers validate first).
fn acg_point(name: &str) -> AstrologicalPoint {
    match name {
        "Sun" => AstrologicalPoint::Sun,
        "Moon" => AstrologicalPoint::Moon,
        "Mercury" => AstrologicalPoint::Mercury,
        "Venus" => AstrologicalPoint::Venus,
        "Mars" => AstrologicalPoint::Mars,
        "Jupiter" => AstrologicalPoint::Jupiter,
        "Saturn" => AstrologicalPoint::Saturn,
        "Uranus" => AstrologicalPoint::Uranus,
        "Neptune" => AstrologicalPoint::Neptune,
        "Pluto" => AstrologicalPoint::Pluto,
        _ => unreachable!("ACG planet names are validated before mapping"),
    }
}

/// Wrap an angle in degrees into `[-180, 180)` (source `wrap_180`).
///
/// Canonical implementation: [`crate::foundation::utilities::wrap_180`]. Exactly `180°`
/// maps to `−180°` (same meridian). Rust `rem_euclid` on the positive
/// divisor reproduces Python floor-modulo here.
use crate::foundation::utilities::wrap_180;

/// Render a float the way a source `{value}` interpolation does: Python
/// `str(float)` — integral values keep one trailing decimal, `NaN` prints
/// `nan`, infinities print `inf`/`-inf`.
fn python_float(value: f64) -> String {
    if value.is_nan() {
        "nan".to_owned()
    } else if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{EngineId, EquatorialPosition};

    /// Deterministic stub: every body shares one RA/dec, GST is fixed.
    struct Stub {
        ra: f64,
        dec: f64,
        gst_hours: f64,
    }

    impl EquatorialService for Stub {
        fn engine(&self) -> EngineId {
            EngineId::LibEphemeris
        }

        fn equatorial(&self, _request: &EquatorialRequest) -> Result<EquatorialPosition> {
            Ok(EquatorialPosition {
                right_ascension: self.ra,
                declination: self.dec,
            })
        }
    }

    impl TimeAngleService for Stub {
        fn engine(&self) -> EngineId {
            EngineId::LibEphemeris
        }

        fn true_obliquity(&self, _julian_day: f64) -> Result<f64> {
            Ok(23.44)
        }

        fn greenwich_sidereal_time_hours(&self, _julian_day: f64) -> Result<f64> {
            Ok(self.gst_hours)
        }
    }

    fn stub() -> Stub {
        Stub {
            ra: 100.0,
            dec: 0.0,
            gst_hours: 6.0,
        }
    }

    /// Minimal subject carrying only the requested planet channels.
    fn subject_with(planets: &[&str]) -> Subject {
        let mut subject: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-subject-backend-comparison/natal-rome.json"
        )))
        .expect("back06 natal subject deserializes");
        for name in [
            "Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn", "Uranus", "Neptune",
            "Pluto",
        ] {
            let present = planets.contains(&name);
            let slot = match name {
                "Sun" => &mut subject.sun,
                "Moon" => &mut subject.moon,
                "Mercury" => &mut subject.mercury,
                "Venus" => &mut subject.venus,
                "Mars" => &mut subject.mars,
                "Jupiter" => &mut subject.jupiter,
                "Saturn" => &mut subject.saturn,
                "Uranus" => &mut subject.uranus,
                "Neptune" => &mut subject.neptune,
                _ => &mut subject.pluto,
            };
            if !present {
                *slot = None;
            }
        }
        subject
    }

    #[test]
    fn first_body_horizon_domain_failure_precedes_next_provider_read() {
        struct Ordered {
            calls: std::cell::RefCell<Vec<i32>>,
        }
        impl EquatorialService for Ordered {
            fn engine(&self) -> EngineId {
                EngineId::LibEphemeris
            }
            fn equatorial(&self, request: &EquatorialRequest) -> Result<EquatorialPosition> {
                self.calls.borrow_mut().push(request.body.raw());
                Ok(EquatorialPosition {
                    right_ascension: 50.,
                    declination: f64::INFINITY,
                })
            }
        }
        impl TimeAngleService for Ordered {
            fn engine(&self) -> EngineId {
                EngineId::LibEphemeris
            }
            fn true_obliquity(&self, _: f64) -> Result<f64> {
                Ok(23.44)
            }
            fn greenwich_sidereal_time_hours(&self, _: f64) -> Result<f64> {
                Ok(2.)
            }
        }
        let backend = Ordered {
            calls: std::cell::RefCell::new(Vec::new()),
        };
        let subject = subject_with(&["Sun", "Moon"]);
        let options = AcgOptions {
            lat_range: (0., 0.),
            planets: Some(vec!["Sun".into(), "Moon".into()]),
            ..AcgOptions::default()
        };
        let result = AstroCartographyFactory::compute(&backend, &subject, &options);
        assert!(
            result.is_err(),
            "Source math.tan(infinity) raises rather than emitting lines"
        );
        assert_eq!(backend.calls.borrow().as_slice(), &[0]);
    }

    #[test]
    fn mc_ic_meridians_follow_ra_minus_gst() {
        let subject = subject_with(&["Sun"]);
        let lines = AstroCartographyFactory::compute(&stub(), &subject, &AcgOptions::default())
            .expect("stub computes");
        // GST = 90°, RA = 100° → MC 10°, IC −170°.
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0].line_type, AcgLineType::Mc);
        assert_eq!(lines[1].line_type, AcgLineType::Ic);
        assert!((lines[0].points[0].longitude - 10.0).abs() < 1e-9);
        assert!((lines[1].points[0].longitude - -170.0).abs() < 1e-9);
        // Vertical lines: one longitude over the whole grid.
        assert!(
            lines[0]
                .points
                .iter()
                .all(|p| p.longitude == lines[0].points[0].longitude)
        );
        // Default grid: 132° at step 1 → 133 latitudes.
        assert_eq!(lines[0].points.len(), 133);
        assert_eq!(lines[0].points[0].latitude, -66.0);
        assert_eq!(lines[0].points[132].latitude, 66.0);
    }

    #[test]
    fn equatorial_body_rises_everywhere_with_quarter_turn_offsets() {
        let subject = subject_with(&["Sun"]);
        let lines = AstroCartographyFactory::compute(&stub(), &subject, &AcgOptions::default())
            .expect("stub computes");
        // dec 0 → H₀ = 90° at every latitude: ASC = 100 − 90 − 90 = −80,
        // DSC = 100 + 90 − 90 = 100.
        let asc = lines
            .iter()
            .find(|l| l.line_type == AcgLineType::Asc)
            .expect("ASC line");
        let dsc = lines
            .iter()
            .find(|l| l.line_type == AcgLineType::Dsc)
            .expect("DSC line");
        assert_eq!(asc.points.len(), 133);
        assert!((asc.points[0].longitude - -80.0).abs() < 1e-9);
        assert!((dsc.points[0].longitude - 100.0).abs() < 1e-9);
    }

    #[test]
    fn high_declination_body_rises_only_near_the_equator() {
        let backend = Stub {
            ra: 100.0,
            dec: 80.0,
            gst_hours: 6.0,
        };
        let subject = subject_with(&["Sun"]);
        let lines = AstroCartographyFactory::compute(&backend, &subject, &AcgOptions::default())
            .expect("stub computes");
        // tan(lat)·tan(80°) ≤ 1 only for |lat| ≲ 10°: ASC/DSC exist but
        // cover a short equatorial band (polar latitudes are circumpolar).
        assert_eq!(lines.len(), 4);
        let asc = lines
            .iter()
            .find(|l| l.line_type == AcgLineType::Asc)
            .expect("ASC line");
        assert!(!asc.points.is_empty() && asc.points.len() < 133);
        assert!(asc.points.iter().all(|p| p.latitude.abs() <= 10.0));
    }

    #[test]
    fn partial_horizon_gap_keeps_only_rising_latitudes() {
        // dec 60°: rises near the equator, circumpolar past 30°.
        let backend = Stub {
            ra: 100.0,
            dec: 60.0,
            gst_hours: 6.0,
        };
        let subject = subject_with(&["Sun"]);
        let lines = AstroCartographyFactory::compute(&backend, &subject, &AcgOptions::default())
            .expect("stub computes");
        let asc = lines
            .iter()
            .find(|l| l.line_type == AcgLineType::Asc)
            .expect("ASC line");
        assert!(!asc.points.is_empty() && asc.points.len() < 133);
        assert!(asc.points.iter().all(|p| p.latitude.abs() <= 30.0));
    }

    #[test]
    fn unknown_planets_raise_the_source_text() {
        let subject = subject_with(&["Sun"]);
        let options = AcgOptions {
            planets: Some(vec!["Sun".to_owned(), "Vulcan".to_owned()]),
            ..AcgOptions::default()
        };
        let err = AstroCartographyFactory::compute(&stub(), &subject, &options).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Unknown astro-cartography planets: ['Vulcan']. Valid values: Sun, Moon, Mercury, Venus, Mars, Jupiter, Saturn, Uranus, Neptune, Pluto."
        );
    }

    #[test]
    fn non_positive_and_non_finite_steps_raise_the_source_text() {
        let subject = subject_with(&["Sun"]);
        for step in [0.0, -2.0, f64::NAN, f64::INFINITY] {
            let options = AcgOptions {
                step,
                ..AcgOptions::default()
            };
            let err = AstroCartographyFactory::compute(&stub(), &subject, &options).unwrap_err();
            assert_eq!(
                err.to_string(),
                format!(
                    "step must be a finite positive number of degrees, got {}.",
                    python_float(step)
                ),
                "step {step}"
            );
        }
    }

    #[test]
    fn latitude_bound_violations_raise_the_source_texts() {
        let subject = subject_with(&["Sun"]);
        let cases = [
            (
                (f64::NAN, 10.0),
                "lat_range bounds must be finite, got (nan, 10.0).",
            ),
            (
                (-100.0, 10.0),
                "lat_range must stay within -90..90 degrees, got (-100.0, 10.0).",
            ),
            (
                (-10.0, 91.0),
                "lat_range must stay within -90..90 degrees, got (-10.0, 91.0).",
            ),
            (
                (20.0, 10.0),
                "lat_range must be (min, max) with min <= max, got (20.0, 10.0).",
            ),
        ];
        for (lat_range, expected) in cases {
            let options = AcgOptions {
                lat_range,
                ..AcgOptions::default()
            };
            let err = AstroCartographyFactory::compute(&stub(), &subject, &options).unwrap_err();
            assert_eq!(err.to_string(), expected);
        }
    }

    #[test]
    fn oversized_grid_hits_the_safety_limit() {
        let subject = subject_with(&ACG_PLANETS);
        let options = AcgOptions {
            step: 1e-9,
            ..AcgOptions::default()
        };
        let err = AstroCartographyFactory::compute(&stub(), &subject, &options).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Requested ACG grid exceeds the 1,000,000-point safety limit. Increase step, narrow lat_range, or request fewer planets."
        );
    }

    #[test]
    fn missing_planets_are_skipped_and_empty_selection_returns_empty() {
        let subject = subject_with(&["Mars"]);
        let lines = AstroCartographyFactory::compute(&stub(), &subject, &AcgOptions::default())
            .expect("stub computes");
        assert!(lines.iter().all(|l| l.planet == "Mars"));

        let none = subject_with(&[]);
        let lines = AstroCartographyFactory::compute(&stub(), &none, &AcgOptions::default())
            .expect("stub computes");
        assert!(lines.is_empty());
    }

    #[test]
    fn repeated_planets_do_not_double_lines() {
        let subject = subject_with(&["Sun", "Moon"]);
        let options = AcgOptions {
            planets: Some(vec!["Moon".to_owned(), "Sun".to_owned(), "Moon".to_owned()]),
            ..AcgOptions::default()
        };
        let lines = AstroCartographyFactory::compute(&stub(), &subject, &options).expect("dedup");
        assert_eq!(lines.len(), 8);
        assert_eq!(lines[0].planet, "Moon");
        assert_eq!(lines[4].planet, "Sun");
    }

    #[test]
    fn fractional_step_keeps_the_closing_edge() {
        let subject = subject_with(&["Sun"]);
        let options = AcgOptions {
            step: 0.5,
            lat_range: (-1.0, 1.0),
            ..AcgOptions::default()
        };
        let lines = AstroCartographyFactory::compute(&stub(), &subject, &options).expect("grid");
        let latitudes: Vec<f64> = lines[0].points.iter().map(|p| p.latitude).collect();
        assert_eq!(latitudes, vec![-1.0, -0.5, 0.0, 0.5, 1.0]);
    }

    #[test]
    fn wrap_maps_exactly_180_to_minus_180() {
        assert_eq!(wrap_180(180.0), -180.0);
        assert_eq!(wrap_180(-180.0), -180.0);
        assert_eq!(wrap_180(540.0), -180.0);
    }

    #[test]
    fn line_models_serialize_in_source_field_order() {
        let line = AcgLine {
            planet: "Sun".to_owned(),
            line_type: AcgLineType::Mc,
            points: vec![AcgLinePoint {
                longitude: 10.0,
                latitude: -66.0,
            }],
        };
        let json = serde_json::to_string(&line).expect("serializes");
        assert_eq!(
            json,
            r#"{"planet":"Sun","line_type":"MC","points":[{"longitude":10.0,"latitude":-66.0}]}"#
        );
        let back: AcgLine = serde_json::from_str(&json).expect("round trip");
        assert_eq!(back, line);
    }

    #[test]
    fn tolerance_is_accepted_and_ignored() {
        let subject = subject_with(&["Sun"]);
        let plain = AstroCartographyFactory::compute(&stub(), &subject, &AcgOptions::default())
            .expect("plain");
        let options = AcgOptions {
            tolerance: Some(0.5),
            ..AcgOptions::default()
        };
        let tolerated =
            AstroCartographyFactory::compute(&stub(), &subject, &options).expect("tolerated");
        assert_eq!(plain, tolerated);
    }
}

#[cfg(test)]
mod stored_model_admission {
    use super::{AcgLine, AcgLinePoint, AcgLineType};
    use serde_json::{Value, json};

    #[test]
    fn stored_points_use_declared_non_strict_float_admission() {
        for (document, expected) in [
            (
                json!({"longitude":"1_2.5", "latitude":" -4.5 "}),
                AcgLinePoint {
                    longitude: 12.5,
                    latitude: -4.5,
                },
            ),
            (
                json!({"longitude":true, "latitude":false}),
                AcgLinePoint {
                    longitude: 1.0,
                    latitude: 0.0,
                },
            ),
        ] {
            let point: AcgLinePoint = serde_json::from_value(document.clone()).unwrap();
            assert_eq!(point, expected);
            assert_eq!(
                point,
                crate::foundation::model_validation::document::numeric_fields::<AcgLinePoint>(
                    &document
                )
                .unwrap()
            );
            assert_eq!(
                serde_json::to_value(point).unwrap(),
                json!({"longitude":expected.longitude, "latitude":expected.latitude})
            );
        }
    }

    #[test]
    fn stored_lines_and_lists_retain_points_order_and_free_labels() {
        let document = json!({
            "planet":" Owned body ", "line_type":"MC", "points":[
                {"longitude":"1_2.5", "latitude":true},
                {"longitude":false, "latitude":"-4.5"},
                {"longitude":"1_2.5", "latitude":true}
            ]
        });
        let line: AcgLine = serde_json::from_value(document.clone()).unwrap();
        assert_eq!(line.planet, " Owned body ");
        assert_eq!(line.line_type, AcgLineType::Mc);
        assert_eq!(
            line.points,
            vec![
                AcgLinePoint {
                    longitude: 12.5,
                    latitude: 1.0
                },
                AcgLinePoint {
                    longitude: 0.0,
                    latitude: -4.5
                },
                AcgLinePoint {
                    longitude: 12.5,
                    latitude: 1.0
                }
            ]
        );
        let lines: Vec<AcgLine> = serde_json::from_value(json!([
            document,
            {"planet":"", "line_type":"IC", "points":[]}
        ]))
        .unwrap();
        assert_eq!(lines[0], line);
        assert!(lines[1].planet.is_empty());
        assert!(lines[1].points.is_empty());
        let canonical = serde_json::to_value(&lines).unwrap();
        assert_eq!(
            canonical[0]["points"][0],
            json!({"longitude":12.5,"latitude":1.0})
        );
        assert_eq!(
            canonical[0]["points"][1],
            json!({"longitude":0.0,"latitude":-4.5})
        );
        assert_eq!(canonical[0]["points"][2], canonical[0]["points"][0]);
        assert_eq!(
            serde_json::from_value::<Vec<AcgLine>>(canonical).unwrap(),
            lines
        );
    }

    #[test]
    fn stored_acg_required_null_and_literal_boundaries_remain_declared() {
        let point = json!({"longitude":181.0,"latitude":91.0,"unused":true});
        assert_eq!(
            serde_json::from_value::<AcgLinePoint>(point.clone()).unwrap(),
            AcgLinePoint {
                longitude: 181.0,
                latitude: 91.0
            }
        );
        for field in ["longitude", "latitude"] {
            let mut missing = point.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<AcgLinePoint>(missing)
                    .unwrap_err()
                    .to_string()
                    .contains(field)
            );
            for raw in [Value::Null, json!("bad coordinate"), json!([]), json!({})] {
                let mut invalid = point.clone();
                invalid[field] = raw;
                assert!(serde_json::from_value::<AcgLinePoint>(invalid).is_err());
            }
        }
        for kind in ["ASC", "DSC", "MC", "IC"] {
            let line: AcgLine = serde_json::from_value(json!({
                "planet":"free label", "line_type":kind, "points":[], "unused":true
            }))
            .unwrap();
            assert_eq!(line.line_type.code(), kind);
        }
        let line = json!({"planet":"free label","line_type":"MC","points":[point]});
        for field in ["planet", "line_type", "points"] {
            let mut missing = line.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<AcgLine>(missing)
                    .unwrap_err()
                    .to_string()
                    .contains(field)
            );
            let mut null = line.clone();
            null[field] = Value::Null;
            assert!(serde_json::from_value::<AcgLine>(null).is_err());
        }
        for (field, raw) in [
            ("planet", json!(1)),
            ("line_type", json!("mc")),
            ("points", json!({})),
        ] {
            let mut invalid = line.clone();
            invalid[field] = raw;
            assert!(serde_json::from_value::<AcgLine>(invalid).is_err());
        }
    }
}
