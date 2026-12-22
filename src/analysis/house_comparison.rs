//! Bidirectional house comparison between two subjects.
//!
//! Pinned source: `kerykeion/house_comparison/factory.py`
//! (`HouseComparisonFactory`), `kerykeion/house_comparison/utils.py`
//! (`calculate_points_in_reciprocal_houses`,
//! `calculate_cusps_in_reciprocal_houses`) and
//! `kerykeion/schemas/models.py` (`PointInHouseModel`,
//! `HouseComparisonModel`).
//!
//! Each active point of one subject is projected into the house system of
//! the other subject (and vice versa), as are the twelve house cusps. House
//! membership reuses [`crate::foundation::angles::planet_house`] — the same ring rule
//! the subject factory and the wheel drawing use — including its
//! on-cusp tolerance and shortest-arc handling for non-monotonic cusp
//! rings.
//!
//! Source-semantics preserved here:
//!
//! - Only points present in *both* the point owner's `active_points` and
//!   the factory's `active_points` list are projected, in the owner's
//!   `active_points` order; points the subject does not carry are skipped.
//! - A point's *own* house is its stored [`crate::foundation::models::ChartPoint::house`]
//!   when set (angles that coincide with several cusps own the house they
//!   open, which twelve longitudes alone cannot tell); otherwise it is
//!   derived from the owner's own cusp ring. The projected house always
//!   comes from the other subject's ring.
//! - Cusps that fall in no house of the other ring are skipped (the source
//!   `continue`s on `ValueError`); a point that falls in no house is a hard
//!   error, exactly like the source's uncaught `ValueError`.
//! - The two subjects may use different house *systems*; they must share
//!   the reference frame (zodiac, perspective, sidereal mode), checked by
//!   [`crate::analysis::aspects::require_same_frame`].
//!
//! JSON field names match the Python models exactly (`snake_case`); house
//! names keep the source spelling (`"First_House"`), numbers are one-based.

use serde::{Deserialize, Serialize};

use crate::configuration::settings::DEFAULT_ACTIVE_POINTS;
#[cfg(test)]
use crate::foundation::enums::HouseName;
use crate::foundation::error::Result;
#[cfg(test)]
use crate::foundation::models::ChartPoint;
use crate::foundation::models::SubjectRef;
use crate::foundation::points::AstrologicalPoint;

mod overlays;

/// Stored point components consumed by house projection, without ephemeris or
/// unrelated model metadata. Longitudes and in-sign positions are degrees.
#[derive(Debug, Clone, Deserialize)]
pub struct HouseComparisonPointInput {
    /// Original point or cusp label.
    pub name: String,
    /// Absolute ecliptic longitude, in degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub abs_pos: f64,
    /// Position within the original sign, in degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub position: f64,
    /// Original public sign label, retained in the output model.
    pub sign: String,
}

/// A selected point together with its optional explicitly stored owner house.
#[derive(Debug, Clone)]
pub struct HouseComparisonSelectedPointInput {
    /// Actual stored geometry and output labels.
    pub point: HouseComparisonPointInput,
    /// A stored house wins over recomputing membership in the owner's ring.
    pub house: Option<crate::foundation::enums::HouseName>,
}

/// Current fields consumed by the complete four-direction comparison.
/// This is calculation input, not a partial public subject or dated model.
#[derive(Debug, Clone)]
pub struct HouseComparisonInput {
    /// Current original subject label.
    pub name: String,
    /// Original point tracking order, including duplicates.
    pub active_points: Vec<AstrologicalPoint>,
    /// Distinct present point fields needed by the captured selection.
    pub points: Vec<(AstrologicalPoint, HouseComparisonSelectedPointInput)>,
    /// Actual ordered cusp records, including duplicates and an empty ring.
    pub houses: Vec<HouseComparisonPointInput>,
}

/// One borrowed current house ring and its original owner name.
#[derive(Clone, Copy)]
pub struct HouseComparisonRing<'a> {
    /// Original public owner label.
    pub name: &'a str,
    /// Ordered cusp longitudes, in degrees; no fixed twelve-entry assumption.
    pub longitudes: &'a [f64],
}

/// Borrowed components used by the point-only projection entry.
#[derive(Clone, Copy)]
pub struct HouseComparisonPointSource<'a> {
    /// Original public owner label.
    pub name: &'a str,
    /// Tracking order, including repeated selected points.
    pub active_points: &'a [AstrologicalPoint],
    /// Present selected fields; absent point slots remain absent.
    pub points: &'a [(AstrologicalPoint, HouseComparisonSelectedPointInput)],
    /// Owner-ring longitudes, used only when a point has no stored house.
    pub house_longitudes: &'a [f64],
}

/// Plan distinct point-field reads from the current tracking order and selection.
/// Repeated tracked names remain in the input order for the projection kernel;
/// the boundary reads each actual field once. Legacy star aliases have no
/// ordinary stored point slot, matching the complete subject reader.
pub fn input_point_fields(
    tracked: &[AstrologicalPoint],
    selected: &[AstrologicalPoint],
) -> Vec<AstrologicalPoint> {
    let mut fields = Vec::new();
    for point in tracked {
        if selected.contains(point) && !point.is_legacy_star_alias() && !fields.contains(point) {
            fields.push(*point);
        }
    }
    fields
}

/// Project selected current point components through the shared house kernel.
/// Stored owner houses take precedence; point projection failures propagate.
pub fn calculate_points_from_inputs(
    owner: HouseComparisonPointSource<'_>,
    target: HouseComparisonRing<'_>,
    active_points: &[AstrologicalPoint],
) -> Result<Vec<PointInHouse>> {
    overlays::points_from_input(owner, target, active_points)
}

/// Project ordered cusp components through the shared house kernel.
/// Ordinals count the original order, and a no-containing-house failure skips
/// only that cusp. Other ring errors propagate without changing their order.
pub fn calculate_cusps_from_inputs(
    owner_name: &str,
    cusps: &[HouseComparisonPointInput],
    target: HouseComparisonRing<'_>,
) -> Result<Vec<PointInHouse>> {
    overlays::cusps_from_input(owner_name, cusps, target)
}

/// Compare the four current compact-input directions using the same projection
/// loops as complete Core subjects. The constructor's frame check is separate;
/// getters observe current geometry and labels without revalidating the frame.
pub fn compare_houses_from_inputs(
    first: &HouseComparisonInput,
    second: &HouseComparisonInput,
    active_points: &[AstrologicalPoint],
) -> Result<HouseComparison> {
    overlays::compute_inputs(first, second, active_points)
}

// ---------------------------------------------------------------------------
// Models
// ---------------------------------------------------------------------------

/// One point (or cusp) of a subject placed in another subject's houses.
///
/// Mirrors `PointInHouseModel`. `point_degree` is the in-sign degree; sign
/// and house labels retain caller text. Computed placements use canonical
/// codes, while deserialized model metadata has no sign/house enum constraint.
/// Integer metadata is signed i64; larger values require an explicit checked
/// admission error rather than truncation or a house-range clamp.
/// Stored numeric scalars use the shared non-strict field reader. Labels,
/// optional nulls and calculated house membership retain their own contracts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointInHouse {
    /// Name of the point (e.g. `"Sun"`, `"First_House"` for cusps).
    pub point_name: String,
    /// Degree position of the point within its sign.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub point_degree: f64,
    /// Caller-provided sign label; factories emit three-letter sign codes.
    pub point_sign: String,
    /// Name of the subject owning the point.
    pub point_owner_name: String,
    /// House number in the owner's chart, when known; cusp ordinals follow
    /// the current collection order, including duplicates, with checked i64 capacity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub point_owner_house_number: Option<i64>,
    /// Raw house/cusp name in the owner's chart, including caller-provided names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point_owner_house_name: Option<String>,
    /// Target house metadata, without model range bounds; factories emit 1–12.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub projected_house_number: i64,
    /// Caller-provided target house label; factories emit canonical names.
    pub projected_house_name: String,
    /// Name of the target subject.
    pub projected_house_owner_name: String,
}

/// Bidirectional house comparison between two subjects.
///
/// Mirrors `HouseComparisonModel`: each side's points and cusps projected
/// into the other side's house system.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HouseComparison {
    /// Name of the first subject.
    pub first_subject_name: String,
    /// Name of the second subject.
    pub second_subject_name: String,
    /// First subject's points in the second subject's houses.
    pub first_points_in_second_houses: Vec<PointInHouse>,
    /// Second subject's points in the first subject's houses.
    pub second_points_in_first_houses: Vec<PointInHouse>,
    /// First subject's cusps in the second subject's houses.
    #[serde(default)]
    pub first_cusps_in_second_houses: Vec<PointInHouse>,
    /// Second subject's cusps in the first subject's houses.
    #[serde(default)]
    pub second_cusps_in_first_houses: Vec<PointInHouse>,
}

/// Project selected current points into another subject's current house ring.
///
/// Selection follows the point owner's active order. Stored owner-house labels
/// win; absent labels use the same native ring reader. Frame validation belongs
/// to the factory constructor. Projection failures are returned unchanged.
pub fn calculate_points_in_reciprocal_houses<'a>(
    point_subject: impl Into<SubjectRef<'a>>,
    house_subject: impl Into<SubjectRef<'a>>,
    active_points: &[AstrologicalPoint],
) -> Result<Vec<PointInHouse>> {
    overlays::points(point_subject.into(), house_subject.into(), active_points)
}

/// Project current ordered cusps into another subject's house ring.
///
/// Owner-house numbers are list ordinals; names remain the supplied cusp names.
/// A cusp with no containing house is skipped. Other reader failures propagate.
pub fn calculate_cusps_in_reciprocal_houses<'a>(
    cusp_subject: impl Into<SubjectRef<'a>>,
    house_subject: impl Into<SubjectRef<'a>>,
) -> Result<Vec<PointInHouse>> {
    overlays::cusps(cusp_subject.into(), house_subject.into())
}

/// Compare all four current point/cusp directions without reinitializing a factory.
///
/// This is the typed getter kernel. Subjects and selection are already admitted;
/// constructor frame validation is not repeated after public model mutation.
pub fn compare_houses<'a>(
    first_subject: impl Into<SubjectRef<'a>>,
    second_subject: impl Into<SubjectRef<'a>>,
    active_points: &[AstrologicalPoint],
) -> Result<HouseComparison> {
    overlays::compute_fields(first_subject, second_subject, active_points)
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// Projects each subject's points and cusps into the other's house system.
///
/// Port of `HouseComparisonFactory`. The `active_points` list defaults to
/// [`DEFAULT_ACTIVE_POINTS`]; it is copied on construction so later
/// mutation of the caller's list cannot affect the factory (mirroring the
/// source copy-on-store).
///
/// Inputs borrow either required dated or optional base metadata through
/// [`SubjectRef`]. Only shared geometry/configuration fields are consumed;
/// a planetary return does not need a fabricated natal location or moment.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`](crate::foundation::error::KerykeionError::InvalidConfiguration)
/// when the subjects do not share their reference frame or a used cusp
/// collection contains fewer than twelve coordinates.
/// [`KerykeionError::BackendFailure`](crate::foundation::error::KerykeionError::BackendFailure)
/// when a point falls in no house of the other ring; cusp projection skips
/// that reader failure, matching the live ValueError handler.
///
/// # Examples
///
/// Marked `no_run`: it needs two backend-computed subjects, so the same
/// factory call is exercised end to end by the house-comparison
/// conformance tests instead.
///
/// ```rust,no_run
/// use kerykeion_core::analysis::house_comparison::HouseComparisonFactory;
/// use kerykeion_core::foundation::models::Subject;
/// # fn subjects() -> (Subject, Subject) { todo!() }
/// let (first, second) = subjects();
/// let comparison = HouseComparisonFactory::new(&first, &second, None)
///     .unwrap()
///     .get_house_comparison()
///     .unwrap();
/// assert_eq!(comparison.first_subject_name, first.name);
/// ```
#[derive(Debug, Clone)]
pub struct HouseComparisonFactory<'a> {
    first_subject: SubjectRef<'a>,
    second_subject: SubjectRef<'a>,
    active_points: Vec<AstrologicalPoint>,
}

/// Constructor-time point selection detached from its subject borrows.
/// Retains the initialized order without repeating frame/selection work. The
/// consumer supplies the original subjects to the later checked getter so
/// current point, cusp and display fields remain observable.
#[derive(Debug)]
pub struct PreparedHouseComparison {
    active_points: Vec<AstrologicalPoint>,
}
impl PreparedHouseComparison {
    /// Compare the retained selection against the original subjects' current fields.
    /// Reuses the borrowed factory's four-direction compute owner. Initialization
    /// is not repeated; current field, house-projection and model errors propagate.
    pub fn get_house_comparison<'a>(
        &self,
        first_subject: impl Into<SubjectRef<'a>>,
        second_subject: impl Into<SubjectRef<'a>>,
    ) -> Result<HouseComparison> {
        overlays::compute_fields(first_subject, second_subject, &self.active_points)
    }
}

impl<'a> HouseComparisonFactory<'a> {
    /// Build the factory; `None` selects [`DEFAULT_ACTIVE_POINTS`].
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`](crate::foundation::error::KerykeionError::InvalidConfiguration)
    /// when the two subjects do not share their reference frame.
    pub fn new(
        first_subject: impl Into<SubjectRef<'a>>,
        second_subject: impl Into<SubjectRef<'a>>,
        active_points: Option<Vec<AstrologicalPoint>>,
    ) -> Result<Self> {
        let first_subject = first_subject.into();
        let second_subject = second_subject.into();
        let active = active_points.unwrap_or_else(|| DEFAULT_ACTIVE_POINTS.to_vec());
        let active_points = overlays::initialize(first_subject, second_subject, &active)?;
        Ok(Self {
            first_subject,
            second_subject,
            active_points,
        })
    }

    /// Points analysed by this factory, in construction order.
    pub fn active_points(&self) -> &[AstrologicalPoint] {
        &self.active_points
    }

    /// Move the initialized selection without cloning subjects or doing comparison.
    /// The consumer must retain the original subjects for the later checked getter.
    pub fn into_prepared(self) -> PreparedHouseComparison {
        PreparedHouseComparison {
            active_points: self.active_points,
        }
    }

    /// Run the bidirectional comparison.
    pub fn get_house_comparison(&self) -> Result<HouseComparison> {
        overlays::compute(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::angles::planet_house;
    use crate::foundation::enums::{Sign, ZodiacType};
    use crate::foundation::models::Subject;
    use crate::foundation::points::PointType;
    use crate::foundation::systems::{HouseSystem, Perspective};

    fn chart_point(name: &str, abs_pos: f64, house: Option<HouseName>) -> ChartPoint {
        let sign_num = (abs_pos.div_euclid(30.0) as u8).min(11);
        let sign = Sign::ORDERED[usize::from(sign_num)];
        ChartPoint {
            name: name.to_owned(),
            quality: sign.quality(),
            element: sign.element(),
            sign,
            sign_num,
            position: abs_pos.rem_euclid(30.0),
            abs_pos: abs_pos.rem_euclid(360.0),
            emoji: String::new(),
            point_type: PointType::AstrologicalPoint,
            house,
            retrograde: Some(false),
            speed: Some(1.0),
            motion_state: None,
            declination: None,
            ecliptic_latitude: None,
            magnitude: None,
            source: None,
            precision_class: None,
            ephemeris_coverage_start_jd: None,
            ephemeris_coverage_end_jd: None,
            source_reviewed: None,
            gauquelin_sector: None,
            azimuth: None,
            altitude_above_horizon: None,
            is_out_of_bounds: None,
            decan_number: None,
            decan_ruler: None,
            term_ruler: None,
            essential_dignity: None,
            dignity_score: None,
            nakshatra: None,
            nakshatra_number: None,
            nakshatra_pada: None,
            nakshatra_lord: None,
            near_point: None,
            orb: None,
            aspect: None,
            longitude: None,
            latitude: None,
            degree: None,
        }
    }

    /// Subject with twelve uniform whole-sign cusps and caller-chosen points.
    fn test_subject(name: &str, points: &[(AstrologicalPoint, f64)]) -> Subject {
        let cusp = |i: u8| {
            let mut cusp = chart_point(
                HouseName::from_number(i + 1).unwrap().as_str(),
                f64::from(i) * 30.0,
                None,
            );
            cusp.point_type = PointType::House;
            cusp
        };
        let mut subject = Subject {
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
            name: name.to_owned(),
            altitude: None,
            zodiac_type: ZodiacType::Tropical,
            sidereal_mode: None,
            houses_system_identifier: HouseSystem::WholeSign,
            houses_system_name: "Whole Sign".to_owned(),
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
            first_house: cusp(0),
            second_house: cusp(1),
            third_house: cusp(2),
            fourth_house: cusp(3),
            fifth_house: cusp(4),
            sixth_house: cusp(5),
            seventh_house: cusp(6),
            eighth_house: cusp(7),
            ninth_house: cusp(8),
            tenth_house: cusp(9),
            eleventh_house: cusp(10),
            twelfth_house: cusp(11),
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
        let cusps = subject.cusp_longitudes();
        for (point, abs_pos) in points {
            let mut chart = chart_point(&point.to_string(), *abs_pos, None);
            chart.house = planet_house(chart.abs_pos, &cusps).ok();
            *subject_point_slot(&mut subject, *point) = Some(chart);
            subject.active_points.push(*point);
        }
        subject
    }

    /// Mutable slot for a point on a test subject.
    fn subject_point_slot(
        subject: &mut Subject,
        point: AstrologicalPoint,
    ) -> &mut Option<ChartPoint> {
        match point {
            AstrologicalPoint::Sun => &mut subject.sun,
            AstrologicalPoint::Moon => &mut subject.moon,
            AstrologicalPoint::Ascendant => &mut subject.ascendant,
            AstrologicalPoint::MediumCoeli => &mut subject.medium_coeli,
            _ => unreachable!("test helper covers Sun/Moon/Ascendant/MC only"),
        }
    }

    #[test]
    fn prepared_comparison_moves_selection_and_reads_current_subjects() {
        let mut first = test_subject("A", &[(AstrologicalPoint::Sun, 10.0)]);
        let second = test_subject("B", &[(AstrologicalPoint::Sun, 20.0)]);
        let factory = HouseComparisonFactory::new(&first, &second, None).unwrap();
        let expected = factory.get_house_comparison().unwrap();
        let allocation = factory.active_points.as_ptr();
        let prepared = factory.into_prepared();
        assert_eq!(prepared.active_points.as_ptr(), allocation);
        assert_eq!(
            prepared.get_house_comparison(&first, &second).unwrap(),
            expected
        );
        first.name = "current name".into();
        first.sun.as_mut().unwrap().position = 11.0;
        let current = prepared.get_house_comparison(&first, &second).unwrap();
        assert_eq!(current.first_subject_name, "current name");
        assert_eq!(current.first_points_in_second_houses[0].point_degree, 11.0);
        assert_eq!(
            current,
            HouseComparisonFactory::new(&first, &second, None)
                .unwrap()
                .get_house_comparison()
                .unwrap()
        );
    }

    #[test]
    fn all_current_subject_point_fields_use_the_existing_catalog() {
        let mut first = test_subject("A", &[(AstrologicalPoint::Sun, 10.0)]);
        first.chiron = Some(chart_point("Chiron", 20.0, None));
        first.true_north_lunar_node = Some(chart_point("True_North_Lunar_Node", 40.0, None));
        first.active_points.extend([
            AstrologicalPoint::Chiron,
            AstrologicalPoint::TrueNorthLunarNode,
        ]);
        let second = test_subject("B", &[]);
        let comparison = HouseComparisonFactory::new(&first, &second, None)
            .unwrap()
            .get_house_comparison()
            .unwrap();
        assert_eq!(
            comparison
                .first_points_in_second_houses
                .iter()
                .map(|point| point.point_name.as_str())
                .collect::<Vec<_>>(),
            ["Sun", "Chiron", "True_North_Lunar_Node"]
        );
    }

    #[test]
    fn points_project_into_partner_houses() {
        // Partner cusps are rotated by 15°: a 10° Aries Sun sits in the
        // partner's twelfth house (345°–15° Pisces/Aries span).
        let first = test_subject("A", &[(AstrologicalPoint::Sun, 10.0)]);
        let mut second = test_subject("B", &[(AstrologicalPoint::Sun, 200.0)]);
        for cusp in [
            &mut second.first_house,
            &mut second.second_house,
            &mut second.third_house,
            &mut second.fourth_house,
            &mut second.fifth_house,
            &mut second.sixth_house,
            &mut second.seventh_house,
            &mut second.eighth_house,
            &mut second.ninth_house,
            &mut second.tenth_house,
            &mut second.eleventh_house,
            &mut second.twelfth_house,
        ] {
            cusp.abs_pos = (cusp.abs_pos + 15.0).rem_euclid(360.0);
            cusp.position = cusp.abs_pos.rem_euclid(30.0);
            cusp.sign = Sign::ORDERED[(cusp.abs_pos.div_euclid(30.0) as usize).min(11)];
        }
        let comparison = HouseComparisonFactory::new(&first, &second, None)
            .unwrap()
            .get_house_comparison()
            .unwrap();
        assert_eq!(comparison.first_subject_name, "A");
        let sun = &comparison.first_points_in_second_houses[0];
        assert_eq!(sun.point_name, "Sun");
        assert_eq!(sun.point_degree, 10.0);
        assert_eq!(sun.point_sign, "Ari");
        assert_eq!(sun.point_owner_house_name, Some("First_House".into()));
        assert_eq!(sun.point_owner_house_number, Some(1));
        assert_eq!(sun.projected_house_name, "Twelfth_House");
        assert_eq!(sun.projected_house_number, 12);
        assert_eq!(sun.projected_house_owner_name, "B");
    }

    #[test]
    fn stored_house_wins_over_ring_derivation() {
        // An angle standing exactly on a cusp keeps its stored house: the
        // ring alone cannot decide which of the coincident cusps it opens.
        let mut first = test_subject("A", &[(AstrologicalPoint::Ascendant, 0.0)]);
        first.ascendant.as_mut().unwrap().house = Some(HouseName::FirstHouse);
        let second = test_subject("B", &[]);
        let comparison = HouseComparisonFactory::new(&first, &second, None)
            .unwrap()
            .get_house_comparison()
            .unwrap();
        assert_eq!(
            comparison.first_points_in_second_houses[0].point_owner_house_name,
            Some("First_House".into())
        );
    }

    #[test]
    fn cusps_carry_ordinal_owner_houses() {
        let first = test_subject("A", &[]);
        let second = test_subject("B", &[]);
        let comparison = HouseComparisonFactory::new(&first, &second, None)
            .unwrap()
            .get_house_comparison()
            .unwrap();
        assert_eq!(comparison.first_cusps_in_second_houses.len(), 12);
        for (index, cusp) in comparison.first_cusps_in_second_houses.iter().enumerate() {
            let number = (index as u8) + 1;
            assert_eq!(cusp.point_owner_house_number, Some(i64::from(number)));
            assert_eq!(
                cusp.point_owner_house_name.as_deref(),
                HouseName::from_number(number).map(HouseName::as_str)
            );
            // Identical rings project each cusp into its own house.
            assert_eq!(cusp.projected_house_number, i64::from(number));
        }
    }

    #[test]
    fn source_owner_ordinals_are_not_limited_to_eight_bits() {
        let mut first = test_subject("A", &[]);
        first.houses_names_list.resize(300, HouseName::FirstHouse);
        let second = test_subject("B", &[]);
        let result = HouseComparisonFactory::new(&first, &second, Some(vec![]))
            .unwrap()
            .get_house_comparison()
            .unwrap();
        assert_eq!(result.first_cusps_in_second_houses.len(), 300);
        assert_eq!(
            result.first_cusps_in_second_houses[299].point_owner_house_number,
            Some(300)
        );
    }

    #[test]
    fn source_extra_duplicate_houses_preserve_thirteenth_owner_ordinal() {
        let mut first = test_subject("A", &[]);
        first.houses_names_list.push(HouseName::FirstHouse);
        let second = test_subject("B", &[]);
        let comparison = HouseComparisonFactory::new(&first, &second, Some(vec![]))
            .unwrap()
            .get_house_comparison()
            .unwrap();
        let rows = comparison.first_cusps_in_second_houses;
        assert_eq!(rows.len(), 13);
        assert_eq!(rows[12].point_owner_house_number, Some(13));
        assert_eq!(
            rows[12].point_owner_house_name.as_deref(),
            Some("First_House")
        );
    }

    #[test]
    fn source_collection_order_duplicates_and_raw_owner_names_survive() {
        let mut first = test_subject("A", &[]);
        first.first_house.name = "Custom_Cusp".into();
        first.houses_names_list = vec![
            HouseName::TwelfthHouse,
            HouseName::FirstHouse,
            HouseName::FirstHouse,
        ];
        first
            .houses_names_list
            .extend_from_slice(&HouseName::ORDERED[3..]);
        let second = test_subject("B", &[]);
        let comparison = HouseComparisonFactory::new(&first, &second, None)
            .unwrap()
            .get_house_comparison()
            .unwrap();
        let cusps = serde_json::to_value(comparison.first_cusps_in_second_houses).unwrap();
        assert_eq!(cusps.as_array().unwrap().len(), 12);
        assert_eq!(cusps[0]["point_name"], "Twelfth_House");
        assert_eq!(cusps[1]["point_owner_house_number"], 2);
        assert_eq!(cusps[1]["point_owner_house_name"], "Custom_Cusp");
        assert_eq!(cusps[2]["point_owner_house_number"], 3);
        assert_eq!(cusps[2]["point_owner_house_name"], "Custom_Cusp");
    }

    #[test]
    fn active_points_filter_is_membership_only() {
        let first = test_subject(
            "A",
            &[
                (AstrologicalPoint::Sun, 10.0),
                (AstrologicalPoint::Moon, 100.0),
            ],
        );
        let second = test_subject("B", &[(AstrologicalPoint::Sun, 200.0)]);
        let comparison =
            HouseComparisonFactory::new(&first, &second, Some(vec![AstrologicalPoint::Moon]))
                .unwrap()
                .get_house_comparison()
                .unwrap();
        assert_eq!(comparison.first_points_in_second_houses.len(), 1);
        assert_eq!(
            comparison.first_points_in_second_houses[0].point_name,
            "Moon"
        );
        // The second subject never carried the Moon: nothing projects back.
        assert!(comparison.second_points_in_first_houses.is_empty());
    }

    #[test]
    fn compact_geometry_reuses_stored_projection_order_and_failures() {
        fn compact(subject: &Subject, active: &[AstrologicalPoint]) -> HouseComparisonInput {
            let point = |point: &ChartPoint| HouseComparisonPointInput {
                name: point.name.clone(),
                abs_pos: point.abs_pos,
                position: point.position,
                sign: point.sign.code().into(),
            };
            HouseComparisonInput {
                name: subject.name.clone(),
                active_points: subject.active_points.clone(),
                points: input_point_fields(&subject.active_points, active)
                    .into_iter()
                    .filter_map(|name| {
                        subject.point(name).map(|value| {
                            (
                                name,
                                HouseComparisonSelectedPointInput {
                                    point: point(value),
                                    house: value.house,
                                },
                            )
                        })
                    })
                    .collect(),
                houses: crate::foundation::utilities::houses_list(subject)
                    .into_iter()
                    .map(point)
                    .collect(),
            }
        }
        let mut first = test_subject(
            "A",
            &[
                (AstrologicalPoint::Sun, 10.0),
                (AstrologicalPoint::Moon, 100.0),
            ],
        );
        let mut second = test_subject("B", &[(AstrologicalPoint::Sun, 200.0)]);
        first.active_points.push(AstrologicalPoint::Sun);
        first.sun.as_mut().unwrap().house = None;
        first.first_house.name = "Custom_Cusp".into();
        let mut extended = HouseName::ORDERED.to_vec();
        extended.push(HouseName::FirstHouse);
        let mut reversed = HouseName::ORDERED.to_vec();
        reversed.reverse();
        for order in [HouseName::ORDERED.to_vec(), extended, reversed, Vec::new()] {
            first.houses_names_list = order;
            for active in [
                Vec::new(),
                vec![
                    AstrologicalPoint::Moon,
                    AstrologicalPoint::Sun,
                    AstrologicalPoint::Sun,
                ],
            ] {
                let stored =
                    compare_houses(&first, &second, &active).map_err(|error| error.to_string());
                let inputs = compare_houses_from_inputs(
                    &compact(&first, &active),
                    &compact(&second, &active),
                    &active,
                )
                .map_err(|error| error.to_string());
                assert_eq!(inputs, stored);
            }
        }
        first.houses_names_list = HouseName::ORDERED.to_vec();
        second.houses_names_list = vec![HouseName::FirstHouse; 12];
        second.first_house.abs_pos = 0.0;
        let active = [AstrologicalPoint::Sun];
        let stored = compare_houses(&first, &second, &active)
            .unwrap_err()
            .to_string();
        let input = compare_houses_from_inputs(
            &compact(&first, &active),
            &compact(&second, &active),
            &active,
        )
        .unwrap_err()
        .to_string();
        assert_eq!(input, stored);
    }

    #[test]
    fn mixed_frames_are_rejected() {
        use crate::foundation::systems::SiderealMode;
        let first = test_subject("A", &[]);
        let mut second = test_subject("B", &[]);
        second.zodiac_type = ZodiacType::Sidereal;
        second.sidereal_mode = Some(SiderealMode::Lahiri);
        let err = HouseComparisonFactory::new(&first, &second, None).unwrap_err();
        assert!(err.to_string().contains("zodiac_type"));
    }
}
