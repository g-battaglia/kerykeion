//! Pairwise midpoints and their aspect activations.
//!
//! Source at the pinned source: `kerykeion.midpoints.factory`
//! (`MidpointFactory.compute` / `compute_active_midpoint_points`,
//! `MidpointModel` / `MidpointAspectModel`) together with the shared
//! predictive helpers `gather_active_points` / `build_aspect_settings` in
//! `kerykeion.predictive.utils`, the aspect engine
//! `get_aspect_from_two_points` in `kerykeion.aspects.utils`, the circular
//! mean in `kerykeion.utilities.core` (`circular_mean`) and the sign/house
//! helpers (`normalize_degree`, `get_planet_house`, `HOUSE_FIELD_NAMES`).
//!
//! A *midpoint* between two zodiacal longitudes is the longitude lying
//! exactly half-way between them on the *shorter* arc — for example, the
//! midpoint of the Sun at 10° Aries (10°) and the Moon at 20° Gemini (80°)
//! is 45° = 15° Taurus. Cosmobiology and Uranian/Hamburg-school astrology
//! treat midpoints as sensitive *axes*: when a third point crosses one, the
//! energies of the defining pair are activated.
//!
//! This module computes, for every unordered pair of active points:
//!
//! - the midpoint on the shorter arc ([`Midpoint::midpoint_abs_pos`]),
//! - its sign, position within the sign and 90°-dial position
//!   (`longitude % 90`, for cosmobiology dial work),
//! - optionally, the third active points forming a configured aspect with
//!   the midpoint within the configured orb
//!   ([`Midpoint::aspects_to_midpoint`]).
//!
//! All angles are decimal degrees; longitudes live in `[0, 360)`.
//!
//! # Entry points
//!
//! - [`MidpointFactory::compute`]: the full midpoint table of a subject.
//! - [`MidpointFactory::compute_active_midpoint_points`]: materialize named
//!   pairs as [`ChartPoint`] entries so the chart
//!   drawer can render them like ordinary active points.
//!
//! ```rust
//! use kerykeion_core::analysis::midpoints::{MidpointFactory, shorter_arc_midpoint};
//! assert!((shorter_arc_midpoint(10.0, 80.0) - 45.0).abs() < 1e-9);
//! // The 0°/360° seam is crossed on the shorter arc, not averaged linearly.
//! assert!((shorter_arc_midpoint(350.0, 10.0) - 0.0).abs() < 1e-9);
//! ```

mod assembly;

pub use assembly::{
    MidpointDiagnostic, MidpointSettings, active_with_settings, compute_points,
    compute_with_settings,
};

use serde::{Deserialize, Serialize};

use crate::analysis::aspects::AspectSetting;
#[cfg(test)]
use crate::foundation::angles::point_from_degree;
use crate::foundation::error::Result;
use crate::foundation::models::{ChartPoint, Subject};
#[cfg(test)]
use crate::foundation::points::PointType;
use crate::subjects::composite::circular_mean;

// ---------------------------------------------------------------------------
// Models
// ---------------------------------------------------------------------------

/// An aspect formed between a midpoint and a third active point.
///
/// Mirrors `MidpointAspectModel`: the third point's name and longitude, the
/// matched aspect name, its exact angle in degrees and the orb (deviation
/// from exactness, in degrees).
/// Numeric JSON slots reuse shared non-strict scalar admission and its checked
/// finite-float and signed-i64 limits. Required text fields remain unchanged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MidpointAspect {
    /// Name of the third point that aspects the midpoint.
    pub point_name: String,
    /// Absolute zodiacal longitude of the third point (0–360).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub point_abs_pos: f64,
    /// Aspect name (`"conjunction"`, `"trine"`, `"square"`, ...).
    pub aspect: String,
    /// Exact aspect angle in degrees, retaining caller model integers through i64.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub aspect_degrees: i64,
    /// Orb (deviation from the exact aspect) in degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub orb: f64,
}

/// The midpoint of two zodiacal points plus optional aspect activations.
///
/// Mirrors `MidpointModel`. Field order matches the source model so
/// serialized payloads compare field-for-field.
/// Declared numeric slots use the same scalar reader as nested activations;
/// omitted activations still default to an empty list and null remains invalid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Midpoint {
    /// Name of the first point.
    pub point_a: String,
    /// Name of the second point.
    pub point_b: String,
    /// Absolute longitude of point A (0–360).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub point_a_abs_pos: f64,
    /// Absolute longitude of point B (0–360).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub point_b_abs_pos: f64,
    /// Midpoint longitude on the shorter arc (0–360).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub midpoint_abs_pos: f64,
    /// Three-letter zodiac sign code (`"Ari"`, `"Tau"`, ...).
    pub midpoint_sign: String,
    /// Position within the sign in degrees (0–30).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub midpoint_position: f64,
    /// 90° dial position (`longitude % 90`), used by cosmobiology and
    /// Uranian astrology. Computed with Euclidean modulo, which coincides
    /// with the source Python `% 90` for the non-negative longitudes this
    /// module produces (always in `[0, 360)` via [`circular_mean`]).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub midpoint_modulus_90: f64,
    /// Active points forming a configured aspect with this midpoint.
    /// An omitted JSON field defaults to an empty list; null remains invalid.
    #[serde(default)]
    pub aspects_to_midpoint: Vec<MidpointAspect>,
}

// ---------------------------------------------------------------------------
// Pure geometry
// ---------------------------------------------------------------------------

/// Midpoint of the *shorter* great-circle arc between two zodiacal
/// longitudes in `[0, 360)`.
///
/// Delegates to [`circular_mean`] (the vector mean), exactly like the source
/// `_shorter_arc_midpoint` delegates to `circular_mean`: the 0°/360° seam is
/// crossed on the shorter arc, and exactly antipodal inputs (180° apart,
/// where no unique mean exists) resolve deterministically to the plain
/// average of the normalized positions.
///
/// ```rust
/// use kerykeion_core::analysis::midpoints::shorter_arc_midpoint;
/// assert!((shorter_arc_midpoint(10.0, 80.0) - 45.0).abs() < 1e-9);
/// assert!((shorter_arc_midpoint(0.0, 180.0) - 90.0).abs() < 1e-9);
/// ```
pub fn shorter_arc_midpoint(first: f64, second: f64) -> f64 {
    circular_mean(first, second)
}

/// `(sign_code, position_within_sign)` for a longitude.
///
/// Follows the source `_sign_and_position` through
/// [`crate::foundation::angles::normalize_degree`] rather than a bare modulo: a hair-negative
/// longitude would otherwise answer exactly 360.0 and the model would carry
/// a position of 360 degrees in Aries.
///
/// # Errors
///
/// Nonfinite integer conversion fails explicitly rather than selecting Aries.
///
/// ```rust
/// use kerykeion_core::analysis::midpoints::sign_and_position;
/// assert_eq!(sign_and_position(45.0).unwrap(), ("Tau".to_owned(), 15.0));
/// ```
pub fn sign_and_position(longitude: f64) -> Result<(String, f64)> {
    assembly::sign(longitude)
}

/// Materialise an aspect-settings list with a uniform orb override.
///
/// Port of the predictive `build_aspect_settings`: entries follow
/// `DEFAULT_CHART_ASPECTS_SETTINGS` order with every orb replaced by `orb`,
/// restricted to `aspect_filter` when one is given. Unlike the progression
/// and solar-arc callers — which substitute `PTOLEMAIC_ASPECTS` before
/// calling — the midpoint factory passes its whitelist straight through, so
/// `None` here selects *all eleven* chart aspects.
///
/// # Errors
///
/// [`crate::foundation::error::KerykeionError::InvalidConfiguration`] when `orb` is not a finite
/// non-negative number (source `KerykeionException` with the same message).
/// The source also refuses a bare-string `aspect_filter` with
/// `KerykeionException`; that misuse is unrepresentable in the typed
/// `Option<&[String]>` signature here.
pub fn build_midpoint_aspect_settings(
    orb: f64,
    aspect_filter: Option<&[String]>,
) -> Result<Vec<AspectSetting>> {
    crate::techniques::predictive::build_aspect_settings(orb, aspect_filter)
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// Compute the full midpoint table of an
/// [`AstrologicalSubjectModel`](crate::foundation::models::Subject).
///
/// Port of `MidpointFactory`. See the [module](self) documentation for the
/// midpoint convention.
///
/// ```rust
/// use kerykeion_core::analysis::midpoints::{MidpointFactory, shorter_arc_midpoint};
/// assert!((shorter_arc_midpoint(359.0, 1.0) - 0.0).abs() < 1e-9);
/// ```
pub struct MidpointFactory;

impl MidpointFactory {
    /// Compute every pairwise midpoint and (optionally) its aspect
    /// activations.
    ///
    /// - `active_points`: names of the points to use as midpoint
    ///   constituents. `None` selects [`DEFAULT_PREDICTIVE_POINTS`](crate::techniques::progressions::DEFAULT_PREDICTIVE_POINTS).
    ///   Points missing from the subject (reduced `active_points`, ...) are
    ///   skipped; repeats collapse case-insensitively keeping the first.
    /// - `compute_aspects`: when `true` (the default in the source), also
    ///   compute the third points aspecting each midpoint within
    ///   `aspect_orb`. The two constituents never aspect their own midpoint.
    /// - `aspect_orb`: orb in degrees for aspect-to-midpoint detection.
    /// - `aspects`: optional whitelist of aspect names. `None` allows every
    ///   aspect in `DEFAULT_CHART_ASPECTS_SETTINGS` (all eleven — *not* just
    ///   the Ptolemaic five the progression factories default to).
    ///
    /// Returns one [`Midpoint`] per unordered pair, in deterministic order:
    /// the input order of `active_points` (or the default tuple) drives the
    /// iteration, and aspect activations follow the gathered point order.
    /// Fewer than two resolved points yields an empty list.
    ///
    /// The source declares these parameters keyword-only (`*,`); the Rust
    /// port takes them positionally, with the same names, defaults and
    /// semantics.
    ///
    /// # Errors
    ///
    /// [`crate::foundation::error::KerykeionError::InvalidConfiguration`] when `compute_aspects` is
    /// set and `aspect_orb` is not a finite non-negative number.
    pub fn compute(
        subject: &Subject,
        active_points: Option<&[String]>,
        compute_aspects: bool,
        aspect_orb: f64,
        aspects: Option<&[String]>,
    ) -> Result<Vec<Midpoint>> {
        assembly::compute(subject, active_points, compute_aspects, aspect_orb, aspects)
    }

    /// Materialize requested midpoints as chart points for rendering.
    ///
    /// Port of `compute_active_midpoint_points`: `pair_names` holds pair
    /// identifiers in the `"A_B"` form, where `A` and `B` are canonical
    /// active-point names (e.g. `"Sun_Moon"`,
    /// `"Mercury_Venus"`, `"Sun_True_North_Lunar_Node"`).
    ///
    /// Point lookup stays consistent with the chart: constituents resolve
    /// against the subject's own `active_points`. House cusps come from the
    /// subject's twelve houses; when house assignment fails the point keeps
    /// `house: None` instead of failing the whole batch (source
    /// `try/except ValueError`). The source guards the assignment with a
    /// `len(houses) == 12` check; that guard is vacuous here because the
    /// subject carries the twelve cusps as typed fields, so they are always
    /// present.
    ///
    /// Returns one [`ChartPoint`] per resolved
    /// pair, with `name = "A_B_Midpoint"`, `point_type = Midpoint`,
    /// sign/element/quality derived from the shorter-arc midpoint longitude
    /// and `retrograde = false`. Unknown pairs are skipped with a warning
    /// (source `logger.warning`); an exact duplicate or a reversed `"B_A"`
    /// twin of an already emitted pair is skipped silently — first
    /// occurrence wins, since the drawer dedups by name only and duplicates
    /// would render as overlapping glyphs. Splitting is greedy over every
    /// `"_"`: names containing underscores resolve on the first split whose
    /// sides both exist.
    ///
    /// # Errors
    ///
    /// Nonfinite midpoint integer conversion or invalid point construction fails
    /// explicitly; only house-assignment configuration errors are suppressed.
    pub fn compute_active_midpoint_points(
        subject: &Subject,
        pair_names: &[String],
    ) -> Result<Vec<ChartPoint>> {
        assembly::active(subject, pair_names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::enums::HouseName;
    use crate::foundation::enums::ZodiacType;
    use crate::foundation::points::AstrologicalPoint;
    use crate::foundation::systems::{HouseSystem, Perspective};

    fn chart_point(name: &str, abs_pos: f64) -> ChartPoint {
        let mut point = point_from_degree(abs_pos, name, PointType::AstrologicalPoint)
            .expect("finite test longitude");
        point.name = name.to_owned();
        point
    }

    fn cusp(name: &str, abs_pos: f64) -> ChartPoint {
        let mut point =
            point_from_degree(abs_pos, name, PointType::House).expect("finite test cusp");
        point.name = name.to_owned();
        point
    }

    #[allow(clippy::too_many_lines)]
    fn subject_with_points(entries: &[(&str, f64)]) -> Subject {
        let mut subject = Subject {
            name: "Test".to_owned(),
            metadata: crate::foundation::models::DatedMetadata {
                city: "Test".to_owned(),
                nation: "XX".to_owned(),
                lng: 0.0,
                lat: 0.0,
                tz_str: "Etc/UTC".to_owned(),
                iso_formatted_local_datetime: "2000-01-01T00:00:00".to_owned(),
                iso_formatted_utc_datetime: "2000-01-01T00:00:00+00:00".to_owned(),
                julian_day: 2451544.5,
                day_of_week: "Saturday".to_owned(),
                year: 2000,
                month: 1,
                day: 1,
                hour: 0,
                minute: 0,
            },
            altitude: None,
            zodiac_type: ZodiacType::Tropical,
            sidereal_mode: None,
            houses_system_identifier: HouseSystem::Placidus,
            houses_system_name: "Placidus".to_owned(),
            perspective_type: Perspective::ApparentGeocentric,
            ayanamsa_value: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            nakshatra_ayanamsa: None,
            nakshatra_ayanamsa_value: None,
            is_diurnal: Some(false),
            sun: None,
            moon: None,
            mercury: None,
            venus: None,
            mars: None,
            jupiter: None,
            saturn: None,
            uranus: None,
            neptune: None,
            pluto: None,
            ascendant: None,
            descendant: None,
            medium_coeli: None,
            imum_coeli: None,
            chiron: None,
            earth: None,
            pholus: None,
            mean_lilith: None,
            true_lilith: None,
            interpolated_lilith: None,
            mean_priapus: None,
            true_priapus: None,
            interpolated_perigee: None,
            white_moon: None,
            ceres: None,
            pallas: None,
            juno: None,
            vesta: None,
            eris: None,
            sedna: None,
            haumea: None,
            makemake: None,
            ixion: None,
            orcus: None,
            quaoar: None,
            cupido: None,
            hades: None,
            zeus: None,
            kronos: None,
            apollon: None,
            admetos: None,
            vulkanus: None,
            poseidon: None,
            fixed_stars: Vec::new(),
            active_midpoints: Vec::new(),
            pars_fortunae: None,
            pars_spiritus: None,
            pars_amoris: None,
            pars_fidei: None,
            vertex: None,
            anti_vertex: None,
            first_house: cusp("First_House", 0.0),
            second_house: cusp("Second_House", 30.0),
            third_house: cusp("Third_House", 60.0),
            fourth_house: cusp("Fourth_House", 90.0),
            fifth_house: cusp("Fifth_House", 120.0),
            sixth_house: cusp("Sixth_House", 150.0),
            seventh_house: cusp("Seventh_House", 180.0),
            eighth_house: cusp("Eighth_House", 210.0),
            ninth_house: cusp("Ninth_House", 240.0),
            tenth_house: cusp("Tenth_House", 270.0),
            eleventh_house: cusp("Eleventh_House", 300.0),
            twelfth_house: cusp("Twelfth_House", 330.0),
            mean_north_lunar_node: None,
            true_north_lunar_node: None,
            mean_south_lunar_node: None,
            true_south_lunar_node: None,
            houses_names_list: HouseName::ORDERED.to_vec(),
            active_points: Vec::new(),
            ephemeris_warnings: Vec::new(),
            polar_house_fallbacks: Vec::new(),
            coincident_house_cusps: Vec::new(),
            lunar_phase: None,
            gauquelin_sector_cusps: None,
            nutation: None,
        };
        for (name, abs_pos) in entries {
            let point = chart_point(name, *abs_pos);
            let parsed: AstrologicalPoint = name.parse().expect("test point name is a known point");
            subject.active_points.push(parsed);
            match parsed {
                AstrologicalPoint::Sun => subject.sun = Some(point),
                AstrologicalPoint::Moon => subject.moon = Some(point),
                AstrologicalPoint::Mercury => subject.mercury = Some(point),
                AstrologicalPoint::Venus => subject.venus = Some(point),
                AstrologicalPoint::Mars => subject.mars = Some(point),
                AstrologicalPoint::Jupiter => subject.jupiter = Some(point),
                AstrologicalPoint::Saturn => subject.saturn = Some(point),
                AstrologicalPoint::Uranus => subject.uranus = Some(point),
                AstrologicalPoint::Neptune => subject.neptune = Some(point),
                AstrologicalPoint::Pluto => subject.pluto = Some(point),
                AstrologicalPoint::Ascendant => subject.ascendant = Some(point),
                AstrologicalPoint::MediumCoeli => subject.medium_coeli = Some(point),
                AstrologicalPoint::TrueNorthLunarNode => {
                    subject.true_north_lunar_node = Some(point);
                }
                AstrologicalPoint::Chiron => subject.chiron = Some(point),
                _ => {}
            }
        }
        subject
    }

    #[test]
    fn actual_names_use_last_mapping_value_and_greedy_split() {
        let mut subject = subject_with_points(&[("Sun", 10.0), ("Moon", 80.0), ("Mars", 100.0)]);
        subject.sun.as_mut().unwrap().name = "A".into();
        subject.moon.as_mut().unwrap().name = "A".into();
        subject.mars.as_mut().unwrap().name = "B_C".into();
        let points = MidpointFactory::compute_active_midpoint_points(
            &subject,
            &["A_B_C".into(), "B_C_A".into()],
        )
        .unwrap();
        assert_eq!(points.len(), 1);
        assert_eq!(points[0].name, "A_B_C_Midpoint");
        assert_eq!(points[0].abs_pos, shorter_arc_midpoint(80.0, 100.0));
    }

    #[test]
    fn nonfinite_midpoint_conversion_is_checked() {
        assert_eq!(
            sign_and_position(f64::NAN).unwrap_err().to_string(),
            "cannot convert float NaN to integer"
        );
        let mut subject = subject_with_points(&[("Sun", 10.0), ("Moon", 80.0)]);
        subject.sun.as_mut().unwrap().abs_pos = f64::NAN;
        assert_eq!(
            MidpointFactory::compute_active_midpoint_points(&subject, &["Sun_Moon".into()])
                .unwrap_err()
                .to_string(),
            "cannot convert float NaN to integer"
        );
        assert!(
            MidpointFactory::compute_active_midpoint_points(&subject, &[])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn lowercase_selection_preserves_midpoint_pair() {
        let subject = subject_with_points(&[("Sun", 10.0), ("Moon", 80.0)]);
        let result = MidpointFactory::compute(
            &subject,
            Some(&["sun".into(), "moon".into()]),
            false,
            1.0,
            None,
        )
        .unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!((&*result[0].point_a, &*result[0].point_b), ("Sun", "Moon"));
    }

    #[test]
    fn shorter_arc_crosses_the_seam() {
        // Linear averaging would answer 180; the shorter arc midpoint is 0.
        assert!((shorter_arc_midpoint(350.0, 10.0) - 0.0).abs() < 1e-9);
        assert!((shorter_arc_midpoint(10.0, 80.0) - 45.0).abs() < 1e-9);
    }

    #[test]
    fn antipodal_pair_resolves_to_the_plain_average() {
        // 0° and 180° have no unique mean; the source tie-break answers 90°.
        assert!((shorter_arc_midpoint(0.0, 180.0) - 90.0).abs() < 1e-9);
    }

    #[test]
    fn sign_and_position_folds_hair_negatives() {
        // A bare modulo would carry 360° in Aries; the library rule folds to 0.
        assert_eq!(sign_and_position(-1e-14).unwrap(), ("Ari".to_owned(), 0.0));
        assert_eq!(sign_and_position(45.0).unwrap(), ("Tau".to_owned(), 15.0));
    }

    #[test]
    fn fewer_than_two_points_yields_no_table() {
        let subject = subject_with_points(&[("Sun", 10.0)]);
        let out = MidpointFactory::compute(&subject, None, true, 1.0, None).unwrap();
        assert!(out.is_empty());
    }

    #[test]
    fn constituents_never_aspect_their_own_midpoint() {
        let subject = subject_with_points(&[("Sun", 10.0), ("Moon", 80.0), ("Mars", 45.0)]);
        let active = vec!["Sun".to_owned(), "Moon".to_owned(), "Mars".to_owned()];
        let out = MidpointFactory::compute(&subject, Some(&active), true, 1.0, None).unwrap();
        assert_eq!(out.len(), 3);
        // Sun/Moon midpoint is 45°; Mars sits exactly on it.
        let sun_moon = out
            .iter()
            .find(|m| m.point_a == "Sun" && m.point_b == "Moon")
            .expect("Sun/Moon pair present");
        assert!((sun_moon.midpoint_abs_pos - 45.0).abs() < 1e-9);
        assert_eq!(sun_moon.midpoint_sign, "Tau");
        assert!((sun_moon.midpoint_position - 15.0).abs() < 1e-9);
        assert!((sun_moon.midpoint_modulus_90 - 45.0).abs() < 1e-9);
        assert_eq!(sun_moon.aspects_to_midpoint.len(), 1);
        assert_eq!(sun_moon.aspects_to_midpoint[0].point_name, "Mars");
        assert_eq!(sun_moon.aspects_to_midpoint[0].aspect, "conjunction");
    }

    #[test]
    fn skipped_aspects_leave_an_empty_activation_list() {
        let subject = subject_with_points(&[("Sun", 10.0), ("Moon", 80.0)]);
        let active = vec!["Sun".to_owned(), "Moon".to_owned()];
        let out = MidpointFactory::compute(&subject, Some(&active), false, 1.0, None).unwrap();
        assert_eq!(out.len(), 1);
        assert!(out[0].aspects_to_midpoint.is_empty());
    }

    #[test]
    fn invalid_orb_is_refused_only_when_aspects_compute() {
        let subject = subject_with_points(&[("Sun", 10.0), ("Moon", 80.0)]);
        let active = vec!["Sun".to_owned(), "Moon".to_owned()];
        let err = MidpointFactory::compute(&subject, Some(&active), true, -1.0, None).unwrap_err();
        assert!(
            err.to_string()
                .contains("`aspect_orb` must be a finite non-negative number.")
        );
        // With aspects off the orb is never validated.
        assert!(MidpointFactory::compute(&subject, Some(&active), false, -1.0, None).is_ok());
    }

    #[test]
    fn midpoint_points_dedup_reversed_and_skip_unknown() {
        let subject = subject_with_points(&[
            ("Sun", 10.0),
            ("Moon", 80.0),
            ("True_North_Lunar_Node", 200.0),
        ]);
        let pairs = vec![
            "Sun_Moon".to_owned(),
            "Moon_Sun".to_owned(),
            "Sun_Moon".to_owned(),
            "Sun_True_North_Lunar_Node".to_owned(),
            "Sun_Pluto".to_owned(),
            "Nope_Nada".to_owned(),
        ];
        let points = MidpointFactory::compute_active_midpoint_points(&subject, &pairs).unwrap();
        assert_eq!(
            points.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
            vec![
                "Sun_Moon_Midpoint".to_owned(),
                "Sun_True_North_Lunar_Node_Midpoint".to_owned()
            ]
        );
        let sun_moon = &points[0];
        assert!((sun_moon.abs_pos - 45.0).abs() < 1e-9);
        assert_eq!(sun_moon.point_type, PointType::Midpoint);
        assert_eq!(sun_moon.retrograde, Some(false));
        assert_eq!(sun_moon.house, Some(HouseName::SecondHouse));
    }
    #[test]
    fn captured_configuration_and_geometry_share_pair_order() {
        let subject = subject_with_points(&[("Sun", 350.0), ("Moon", 10.0), ("Mars", 90.0)]);
        let settings = MidpointSettings {
            predictive_points: vec!["Moon".into(), "Sun".into(), "Mars".into()],
            aspects: vec![AspectSetting {
                degree: 0,
                name: "owned".into(),
                orb: 0.0,
            }],
            signs: crate::foundation::enums::Sign::ORDERED
                .iter()
                .rev()
                .map(|sign| sign.code().to_owned())
                .collect(),
            ..Default::default()
        };
        let calls = std::cell::RefCell::new(Vec::new());
        let result =
            compute_with_settings(&subject, None, true, 1.0, None, &settings, &|one, two| {
                calls.borrow_mut().push((one, two));
                Ok(0.0)
            })
            .unwrap();
        assert_eq!((&*result[0].point_a, &*result[0].point_b), ("Moon", "Sun"));
        assert_eq!(result[0].midpoint_sign, "Pis");
        assert_eq!(result[0].aspects_to_midpoint[0].aspect, "owned");
        assert_eq!(calls.borrow().len(), 3);
        assert_eq!(calls.borrow()[0], (result[0].midpoint_abs_pos, 90.0));
    }

    #[test]
    fn active_house_value_error_and_diagnostics_keep_public_semantics() {
        let mut subject = subject_with_points(&[("Sun", 10.0), ("Moon", 80.0)]);
        for cusp in [
            &mut subject.first_house,
            &mut subject.second_house,
            &mut subject.third_house,
            &mut subject.fourth_house,
            &mut subject.fifth_house,
            &mut subject.sixth_house,
            &mut subject.seventh_house,
            &mut subject.eighth_house,
            &mut subject.ninth_house,
            &mut subject.tenth_house,
            &mut subject.eleventh_house,
            &mut subject.twelfth_house,
        ] {
            cusp.abs_pos = 0.0;
        }
        let events = std::cell::RefCell::new(Vec::new());
        let result = active_with_settings(
            &subject,
            &["missing".into(), "Sun_Moon".into(), "Moon_Sun".into()],
            &MidpointSettings::default(),
            &|event| {
                events.borrow_mut().push(match event {
                    MidpointDiagnostic::UnknownPair { pair, available } => {
                        format!("unknown:{pair}:{available}")
                    }
                    MidpointDiagnostic::DuplicatePair { pair } => format!("duplicate:{pair}"),
                });
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].house, None);
        assert_eq!(
            events.into_inner(),
            ["unknown:missing:2", "duplicate:Moon_Sun"]
        );
    }
}
