//! Context serializer + motion matrix vs pinned Python.
//!
//! The reference XML in `validation/references/reference-context/` was produced by
//! `tools/reference/dump_context_reference.py` (Kerykeion 6.0.3, no ephemeris backend:
//! every model is built from fixed synthetic scalars, so the outputs are
//! deterministic formatting of authored inputs). Each test below rebuilds the
//! identical model in Rust and compares byte-exact — ordering, attribute
//! presence, number rendering, XML escaping and omission of absent fields.
//! `validation/references/reference-context/motion.json` pins the full
//! `classify_motion_state` matrix, re-checked entry by entry.

use std::path::PathBuf;

use chrono::{FixedOffset, TimeZone};
use kerykeion_core::analysis::aspects::{ActiveAspectConfig, Aspect, AspectMovement};
use kerykeion_core::analysis::house_comparison::{HouseComparison, PointInHouse};
use kerykeion_core::analysis::midpoints::{Midpoint, MidpointAspect};
use kerykeion_core::analysis::relationship::{RelationshipScore, RelationshipScoreDescription};
use kerykeion_core::foundation::enums::{Element, HouseName, Quality, Sign, ZodiacType};
use kerykeion_core::foundation::models::{
    BaseMetadata, ChartPoint, DatedMetadata, EphemerisWarning, LunarPhase, PolarHouseFallback,
    Subject, SubjectRef,
};
use kerykeion_core::foundation::points::{
    AstrologicalPoint, LunarPhaseEmoji, LunarPhaseName, LunarPhaseStage, PointType,
};
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use kerykeion_core::sky::moon_phase::{
    MoonPhaseEventMoment, MoonPhaseEvents, MoonPhaseIlluminationDetails, MoonPhaseLocation,
    MoonPhaseLunarEclipse, MoonPhaseMajorPhaseWindow, MoonPhaseMoonDetailed, MoonPhaseMoonSummary,
    MoonPhaseOptimalViewingPeriod, MoonPhaseOverview, MoonPhaseSolarEclipse, MoonPhaseSunInfo,
    MoonPhaseSunPosition, MoonPhaseUpcomingPhases, MoonPhaseViewingConditions,
    MoonPhaseViewingEquipment, MoonPhaseVisibility, MoonPhaseZodiac,
};
use kerykeion_core::subjects::chart_data::{
    AnySubject, ChartType, DualChartData, ElementDistribution, QualityDistribution, SingleChartData,
};
use kerykeion_core::subjects::composite::{
    CompositeChartType, CompositeHouseAnchor, CompositeHouseFrame, CompositeSubject,
};
use kerykeion_core::subjects::context::{
    ContextValue, aspect_to_context, astrological_subject_to_context, composite_subject_to_context,
    dual_chart_data_to_context, dual_chart_data_with_subjects_to_context,
    element_distribution_to_context, house_comparison_to_context, kerykeion_point_to_context,
    lunar_phase_to_context, midpoints_to_context, moon_phase_overview_to_context,
    point_in_house_to_context, quality_distribution_to_context, return_subject_to_context,
    single_chart_data_to_context, single_chart_data_with_subject_to_context, solar_arc_to_context,
    to_context, transit_moment_to_context, transits_time_range_to_context,
};
use kerykeion_core::techniques::motion::classify_motion_state;
use kerykeion_core::techniques::progressions::{
    SolarArcDirectedAspect, SolarArcDirectedPoint, SolarArcResult,
};
use kerykeion_core::techniques::returns::{ReturnSubject, ReturnType};
use kerykeion_core::techniques::transits::{TransitMoment, TransitsRange};

fn reference_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("validation/references/reference-context")
}

fn reference_xml(name: &str) -> String {
    let raw =
        std::fs::read_to_string(reference_dir().join(format!("{name}.xml"))).unwrap_or_else(|_| {
            panic!("missing {name}.xml; regenerate with tools/reference/dump_context_reference.py")
        });
    raw.strip_suffix('\n').unwrap_or(&raw).to_owned()
}

fn assert_context_entry(model: ContextValue<'_>, specialized: String, fixture: &str) {
    let expected = reference_xml(fixture);
    assert_eq!(specialized, expected);
    assert_eq!(to_context(model), expected);
}

// ---------------------------------------------------------------------------
// Synthetic model builders (identical values to the dump script)
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn chart_point(
    name: &str,
    quality: Quality,
    element: Element,
    sign: Sign,
    sign_num: u8,
    position: f64,
    abs_pos: f64,
    point_type: PointType,
) -> ChartPoint {
    ChartPoint {
        name: name.to_owned(),
        quality,
        element,
        sign,
        sign_num,
        position,
        abs_pos,
        emoji: "♑".to_owned(),
        point_type,
        house: None,
        retrograde: None,
        speed: None,
        motion_state: None,
        declination: None,
        ecliptic_latitude: None,
        magnitude: None,
        source: None,
        precision_class: None,
        ephemeris_coverage_start_jd: None,
        ephemeris_coverage_end_jd: None,
        source_reviewed: None,
        near_point: None,
        orb: None,
        aspect: None,
        longitude: None,
        latitude: None,
        degree: None,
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
    }
}

fn cusp(name: &str, abs_pos: f64) -> ChartPoint {
    let mut point = chart_point(
        name,
        Quality::Cardinal,
        Element::Fire,
        Sign::Ari,
        0,
        0.0,
        abs_pos,
        PointType::House,
    );
    point.emoji = "♈".to_owned();
    point
}

fn houses() -> [ChartPoint; 12] {
    let names = [
        "First_House",
        "Second_House",
        "Third_House",
        "Fourth_House",
        "Fifth_House",
        "Sixth_House",
        "Seventh_House",
        "Eighth_House",
        "Ninth_House",
        "Tenth_House",
        "Eleventh_House",
        "Twelfth_House",
    ];
    names
        .iter()
        .enumerate()
        .map(|(index, name)| cusp(name, index as f64 * 30.0))
        .collect::<Vec<_>>()
        .try_into()
        .expect("twelve cusps")
}

fn sun_point() -> ChartPoint {
    let mut point = chart_point(
        "Sun",
        Quality::Cardinal,
        Element::Earth,
        Sign::Cap,
        9,
        10.81,
        280.81,
        PointType::AstrologicalPoint,
    );
    point.house = Some(HouseName::FirstHouse);
    point.retrograde = Some(false);
    point.speed = Some(1.0195);
    point.declination = Some(-23.0);
    point
}

fn moon_point() -> ChartPoint {
    let mut point = chart_point(
        "Moon",
        Quality::Mutable,
        Element::Earth,
        Sign::Vir,
        5,
        25.125,
        175.125,
        PointType::AstrologicalPoint,
    );
    point.house = Some(HouseName::SeventhHouse);
    point.retrograde = Some(false);
    point.speed = Some(13.176);
    point.declination = Some(5.25);
    point
}

fn ascendant_point() -> ChartPoint {
    chart_point(
        "Ascendant",
        Quality::Cardinal,
        Element::Water,
        Sign::Can,
        3,
        10.0,
        100.0,
        PointType::AstrologicalPoint,
    )
}

fn mc_point() -> ChartPoint {
    chart_point(
        "Medium_Coeli",
        Quality::Cardinal,
        Element::Earth,
        Sign::Cap,
        9,
        10.0,
        10.0,
        PointType::AstrologicalPoint,
    )
}

fn lunar_phase() -> LunarPhase {
    LunarPhase {
        degrees_between_s_m: 254.32,
        moon_phase: 20,
        moon_emoji: LunarPhaseEmoji::WaningGibbous,
        moon_phase_name: LunarPhaseName::WaningGibbous,
        major_phase: LunarPhaseName::FullMoon,
        stage: LunarPhaseStage::Waning,
    }
}

#[allow(clippy::too_many_lines)]
fn subject(name: &str) -> Subject {
    let ring = houses();
    let [
        first_house,
        second_house,
        third_house,
        fourth_house,
        fifth_house,
        sixth_house,
        seventh_house,
        eighth_house,
        ninth_house,
        tenth_house,
        eleventh_house,
        twelfth_house,
    ] = ring;
    Subject {
        metadata: DatedMetadata {
            city: "Rome".to_owned(),
            nation: "IT".to_owned(),
            lng: 12.4964,
            lat: 41.9028,
            tz_str: "Europe/Rome".to_owned(),
            iso_formatted_local_datetime: "1990-06-15T14:30:00+02:00".to_owned(),
            iso_formatted_utc_datetime: "1990-06-15T12:30:00+00:00".to_owned(),
            julian_day: 2448059.020833,
            day_of_week: "Friday".to_owned(),
            year: 1990,
            month: 6,
            day: 15,
            hour: 14,
            minute: 30,
        },
        name: name.to_owned(),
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
        is_diurnal: Some(true),
        sun: Some(sun_point()),
        moon: Some(moon_point()),
        mercury: None,
        venus: None,
        mars: None,
        jupiter: None,
        saturn: None,
        uranus: None,
        neptune: None,
        pluto: None,
        ascendant: Some(ascendant_point()),
        descendant: None,
        medium_coeli: Some(mc_point()),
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
        fixed_stars: vec![],
        active_midpoints: Vec::new(),
        pars_fortunae: None,
        pars_spiritus: None,
        pars_amoris: None,
        pars_fidei: None,
        vertex: None,
        anti_vertex: None,
        first_house,
        second_house,
        third_house,
        fourth_house,
        fifth_house,
        sixth_house,
        seventh_house,
        eighth_house,
        ninth_house,
        tenth_house,
        eleventh_house,
        twelfth_house,
        mean_north_lunar_node: None,
        true_north_lunar_node: None,
        mean_south_lunar_node: None,
        true_south_lunar_node: None,
        houses_names_list: HouseName::ORDERED.to_vec(),
        active_points: vec![
            AstrologicalPoint::Sun,
            AstrologicalPoint::Moon,
            AstrologicalPoint::Ascendant,
            AstrologicalPoint::MediumCoeli,
        ],
        ephemeris_warnings: vec![],
        polar_house_fallbacks: vec![],
        coincident_house_cusps: vec![],
        lunar_phase: Some(lunar_phase()),
        gauquelin_sector_cusps: None,
        nutation: None,
    }
}

fn natal_aspect() -> Aspect {
    Aspect {
        p1_name: "Mercury".to_owned(),
        p1_owner: "Karl".to_owned(),
        p1_abs_pos: 100.0,
        p2_name: "Saturn".to_owned(),
        p2_owner: "Karl".to_owned(),
        p2_abs_pos: 110.02,
        aspect: "conjunction".to_owned(),
        orbit: 10.02,
        aspect_degrees: 0,
        diff: 10.02,
        p1: 2,
        p2: 6,
        p1_speed: 1.0,
        p2_speed: 0.05,
        aspect_movement: AspectMovement::Applying,
    }
}

fn synastry_aspect() -> Aspect {
    Aspect {
        p1_name: "Sun".to_owned(),
        p1_owner: "Karl".to_owned(),
        p1_abs_pos: 280.81,
        p2_name: "Mercury".to_owned(),
        p2_owner: "Jane".to_owned(),
        p2_abs_pos: 100.39,
        aspect: "opposition".to_owned(),
        orbit: 6.42,
        aspect_degrees: 180,
        diff: 173.58,
        p1: 0,
        p2: 2,
        p1_speed: 1.0,
        p2_speed: 1.2,
        aspect_movement: AspectMovement::Separating,
    }
}

fn element_distribution() -> ElementDistribution {
    ElementDistribution {
        fire: 3.0,
        earth: 3.0,
        air: 2.0,
        water: 2.0,
        fire_percentage: 30,
        earth_percentage: 30,
        air_percentage: 20,
        water_percentage: 20,
    }
}

fn quality_distribution() -> QualityDistribution {
    QualityDistribution {
        cardinal: 4.0,
        fixed: 3.0,
        mutable: 3.0,
        cardinal_percentage: 40,
        fixed_percentage: 30,
        mutable_percentage: 30,
    }
}

fn house_comparison() -> HouseComparison {
    HouseComparison {
        first_subject_name: "Karl".to_owned(),
        second_subject_name: "Jane".to_owned(),
        first_points_in_second_houses: vec![PointInHouse {
            point_name: "Sun".to_owned(),
            point_degree: 10.81,
            point_sign: "Cap".into(),
            point_owner_name: "Karl".to_owned(),
            point_owner_house_number: Some(1),
            point_owner_house_name: Some("First_House".into()),
            projected_house_number: 7,
            projected_house_name: "Seventh_House".into(),
            projected_house_owner_name: "Jane".to_owned(),
        }],
        second_points_in_first_houses: vec![PointInHouse {
            point_name: "Moon".to_owned(),
            point_degree: 25.13,
            point_sign: "Vir".into(),
            point_owner_name: "Jane".to_owned(),
            point_owner_house_number: None,
            point_owner_house_name: None,
            projected_house_number: 7,
            projected_house_name: "Seventh_House".into(),
            projected_house_owner_name: "Karl".to_owned(),
        }],
        first_cusps_in_second_houses: vec![PointInHouse {
            point_name: "First_House".to_owned(),
            point_degree: 0.0,
            point_sign: "Ari".into(),
            point_owner_name: "Karl".to_owned(),
            point_owner_house_number: None,
            point_owner_house_name: None,
            projected_house_number: 1,
            projected_house_name: "First_House".into(),
            projected_house_owner_name: "Jane".to_owned(),
        }],
        second_cusps_in_first_houses: vec![],
    }
}

// ---------------------------------------------------------------------------
// Point / phase / aspect / distributions
// ---------------------------------------------------------------------------

#[test]
fn point_minimal_matches_reference() {
    let point = chart_point(
        "Mars",
        Quality::Cardinal,
        Element::Fire,
        Sign::Ari,
        0,
        15.5,
        15.5,
        PointType::AstrologicalPoint,
    );
    assert_context_entry(
        ContextValue::Point(&point),
        kerykeion_point_to_context(&point),
        "point_min",
    );
}

#[test]
fn point_full_matches_reference() {
    assert_eq!(
        kerykeion_point_to_context(&sun_point()),
        reference_xml("point_full")
    );
}

#[test]
fn point_star_matches_reference() {
    let mut star = chart_point(
        "Regulus",
        Quality::Fixed,
        Element::Fire,
        Sign::Leo,
        4,
        29.99687,
        149.99687,
        PointType::AstrologicalPoint,
    );
    star.house = Some(HouseName::SeventhHouse);
    star.retrograde = Some(false);
    star.speed = Some(0.0);
    star.declination = Some(12.17);
    star.source = Some("Swiss".to_owned());
    star.precision_class = Some("ephemeris".to_owned());
    assert_eq!(
        kerykeion_point_to_context(&star),
        reference_xml("point_star")
    );
}

#[test]
fn point_nasty_name_matches_quoteattr() {
    let point = chart_point(
        "O'Brian \"Jr\"\n<>&\x01",
        Quality::Cardinal,
        Element::Fire,
        Sign::Ari,
        0,
        15.5,
        15.5,
        PointType::AstrologicalPoint,
    );
    assert_eq!(
        kerykeion_point_to_context(&point),
        reference_xml("point_nasty")
    );
}

#[test]
fn lunar_phase_matches_reference() {
    let phase = lunar_phase();
    assert_context_entry(
        ContextValue::LunarPhase(&phase),
        lunar_phase_to_context(&phase),
        "lunar_phase",
    );
}

#[test]
fn aspect_natal_matches_reference() {
    let aspect = natal_aspect();
    assert_context_entry(
        ContextValue::Aspect(&aspect),
        aspect_to_context(&aspect, false, false),
        "aspect_natal",
    );
}

#[test]
fn aspect_synastry_matches_reference() {
    assert_eq!(
        aspect_to_context(&synastry_aspect(), true, false),
        reference_xml("aspect_synastry")
    );
}

#[test]
fn aspect_transit_matches_reference() {
    assert_eq!(
        aspect_to_context(&synastry_aspect(), true, true),
        reference_xml("aspect_transit")
    );
}

#[test]
fn point_in_house_matches_reference() {
    let comparison = house_comparison();
    assert_context_entry(
        ContextValue::PointInHouse(&comparison.first_points_in_second_houses[0]),
        point_in_house_to_context(&comparison.first_points_in_second_houses[0], false, None),
        "pih_full",
    );
    assert_context_entry(
        ContextValue::PointInHouse(&comparison.first_cusps_in_second_houses[0]),
        point_in_house_to_context(&comparison.first_cusps_in_second_houses[0], false, None),
        "pih_bare",
    );
}

#[test]
fn house_comparison_matches_reference() {
    let comparison = house_comparison();
    assert_context_entry(
        ContextValue::HouseComparison(&comparison),
        house_comparison_to_context(&comparison, false),
        "hc_synastry",
    );
    assert_eq!(
        house_comparison_to_context(&comparison, true),
        reference_xml("hc_transit")
    );
}

#[test]
fn distributions_match_reference() {
    let elements = element_distribution();
    assert_context_entry(
        ContextValue::ElementDistribution(&elements),
        element_distribution_to_context(&elements),
        "element_dist",
    );
    let qualities = quality_distribution();
    assert_context_entry(
        ContextValue::QualityDistribution(&qualities),
        quality_distribution_to_context(&qualities),
        "quality_dist",
    );
}

// ---------------------------------------------------------------------------
// Subjects
// ---------------------------------------------------------------------------

#[test]
fn subject_tropical_matches_reference() {
    let dated = subject("Karl");
    assert_context_entry(
        ContextValue::Subject(&dated),
        astrological_subject_to_context(&dated),
        "subject_tropical",
    );
}

#[test]
fn subject_ref_keeps_nominal_owners_and_optional_metadata() {
    let mut dated = subject("Dated fixture");
    dated.custom_ayanamsa_t0 = Some(2_451_545.0);
    dated.custom_ayanamsa_ayan_t0 = Some(-0.0);
    let mut base = subject("Base fixture").into_base();
    base.metadata = BaseMetadata::default();
    base.custom_ayanamsa_t0 = Some(2_400_000.5);

    let dated_ref = SubjectRef::from(&dated);
    let SubjectRef::Dated(owner) = dated_ref else {
        panic!("the dated conversion must retain the dated owner");
    };
    assert!(std::ptr::eq(owner, &dated));
    assert!(std::ptr::eq(dated_ref.dated().unwrap(), &dated));
    assert!(std::ptr::eq(
        dated_ref.tz_str().unwrap(),
        dated.tz_str.as_str()
    ));
    assert_eq!(dated_ref.custom_ayanamsa_t0(), Some(2_451_545.0));
    assert_eq!(
        dated_ref.custom_ayanamsa_ayan_t0().map(f64::to_bits),
        Some((-0.0_f64).to_bits())
    );

    let base_ref = SubjectRef::from(&base);
    let SubjectRef::Base(owner) = base_ref else {
        panic!("the base conversion must retain the base owner");
    };
    assert!(std::ptr::eq(owner, &base));
    assert!(base_ref.dated().is_none());
    assert_eq!(base_ref.tz_str(), None);
    assert_eq!(base_ref.custom_ayanamsa_t0(), Some(2_400_000.5));
    assert_eq!(base_ref.custom_ayanamsa_ayan_t0(), None);
}

#[test]
fn subject_ref_borrows_each_house_independently_of_the_name_list() {
    let mut dated = subject("Dated fixture");
    dated.houses_names_list = vec![HouseName::TwelfthHouse, HouseName::FirstHouse];
    let mut base = subject("Base fixture").into_base();
    base.houses_names_list.clear();
    let accessors = [
        SubjectRef::first_house,
        SubjectRef::second_house,
        SubjectRef::third_house,
        SubjectRef::fourth_house,
        SubjectRef::fifth_house,
        SubjectRef::sixth_house,
        SubjectRef::seventh_house,
        SubjectRef::eighth_house,
        SubjectRef::ninth_house,
        SubjectRef::tenth_house,
        SubjectRef::eleventh_house,
        SubjectRef::twelfth_house,
    ];
    for (reference, names, houses) in [
        (
            SubjectRef::from(&dated),
            dated.houses_names_list.as_slice(),
            [
                &dated.first_house,
                &dated.second_house,
                &dated.third_house,
                &dated.fourth_house,
                &dated.fifth_house,
                &dated.sixth_house,
                &dated.seventh_house,
                &dated.eighth_house,
                &dated.ninth_house,
                &dated.tenth_house,
                &dated.eleventh_house,
                &dated.twelfth_house,
            ],
        ),
        (
            SubjectRef::from(&base),
            base.houses_names_list.as_slice(),
            [
                &base.first_house,
                &base.second_house,
                &base.third_house,
                &base.fourth_house,
                &base.fifth_house,
                &base.sixth_house,
                &base.seventh_house,
                &base.eighth_house,
                &base.ninth_house,
                &base.tenth_house,
                &base.eleventh_house,
                &base.twelfth_house,
            ],
        ),
    ] {
        assert!(std::ptr::eq(reference.houses_names_list(), names));
        for ((name, access), expected) in HouseName::ORDERED.iter().zip(accessors).zip(houses) {
            assert!(std::ptr::eq(reference.house(*name), expected), "{name:?}");
            assert!(std::ptr::eq(access(reference), expected), "{name:?}");
        }
    }
}

#[test]
fn subject_ref_borrows_diagnostics_and_selects_the_matching_ring() {
    let mut dated = subject("Diagnostic fixture");
    dated.gauquelin_sector_cusps = Some((0..36).map(|cusp| f64::from(cusp * 10)).collect());
    dated.ephemeris_warnings = [("coverage", "Mars", 4), ("unavailable", "Mercury", 2)]
        .map(|(code, point, body_id)| EphemerisWarning {
            code: code.into(),
            point_name: point.into(),
            body_id,
            requested_jd: dated.julian_day,
            message: point.into(),
            coverage_start_jd: None,
            coverage_end_jd: None,
        })
        .to_vec();
    dated.polar_house_fallbacks = [
        ("G", "W", "Whole Sign"),
        ("P", "O", "Porphyry"),
        ("P", "E", "Equal"),
    ]
    .map(|(requested, used, name)| PolarHouseFallback {
        strategy: "substitute_system".into(),
        requested_house_system_identifier: requested.into(),
        requested_house_system_name: None,
        used_house_system_identifier: used.into(),
        used_house_system_name: Some(name.into()),
        latitude: 71.5,
        used_latitude: 71.5,
        threshold: None,
        obliquity: None,
        affects: vec!["house_cusps".into()],
        message: name.into(),
    })
    .to_vec();
    let mut base = dated.clone().into_base();
    base.gauquelin_sector_cusps = None;
    for (reference, warnings, fallbacks) in [
        (
            SubjectRef::from(&dated),
            dated.ephemeris_warnings.as_slice(),
            dated.polar_house_fallbacks.as_slice(),
        ),
        (
            SubjectRef::from(&base),
            base.ephemeris_warnings.as_slice(),
            base.polar_house_fallbacks.as_slice(),
        ),
    ] {
        assert!(std::ptr::eq(reference.ephemeris_warnings(), warnings));
        assert_eq!(
            warnings
                .iter()
                .map(|warning| warning.body_id)
                .collect::<Vec<_>>(),
            [4, 2]
        );
        assert!(std::ptr::eq(reference.polar_house_fallbacks(), fallbacks));
        assert!(std::ptr::eq(
            reference.main_house_fallback().unwrap(),
            &fallbacks[1]
        ));
        assert_eq!(reference.effective_house_system(), HouseSystem::Porphyry);
        assert_eq!(reference.effective_house_system_name(), "Porphyry");
    }
    assert!(std::ptr::eq(
        SubjectRef::from(&dated).gauquelin_sector_cusps().unwrap(),
        dated.gauquelin_sector_cusps.as_deref().unwrap()
    ));
    assert!(SubjectRef::from(&base).gauquelin_sector_cusps().is_none());
    base.polar_house_fallbacks.truncate(1);
    let base_ref = SubjectRef::from(&base);
    assert!(base_ref.main_house_fallback().is_none());
    assert_eq!(base_ref.effective_house_system(), HouseSystem::Placidus);
    assert_eq!(base_ref.effective_house_system_name(), "Placidus");
}

#[test]
fn subject_sidereal_matches_reference() {
    let mut chart = subject("Karl");
    chart.zodiac_type = ZodiacType::Sidereal;
    chart.sidereal_mode = Some(SiderealMode::Lahiri);
    assert_eq!(
        astrological_subject_to_context(&chart),
        reference_xml("subject_sidereal")
    );
}

#[test]
fn subject_polar_matches_reference() {
    let mut chart = subject("Karl");
    chart.polar_house_fallbacks = vec![PolarHouseFallback {
        strategy: "substitute_system".to_owned(),
        requested_house_system_identifier: "P".to_owned(),
        requested_house_system_name: Some("Placidus".to_owned()),
        used_house_system_identifier: "O".to_owned(),
        used_house_system_name: Some("Porphyry".to_owned()),
        latitude: 71.5,
        used_latitude: 71.5,
        threshold: None,
        obliquity: None,
        affects: vec!["house_cusps".to_owned()],
        message: "Polar fallback".to_owned(),
    }];
    chart.coincident_house_cusps = vec![vec![1, 2], vec![7, 8]];
    let mut star = chart_point(
        "Regulus",
        Quality::Fixed,
        Element::Fire,
        Sign::Leo,
        4,
        29.99687,
        149.99687,
        PointType::AstrologicalPoint,
    );
    star.house = Some(HouseName::SeventhHouse);
    star.retrograde = Some(false);
    star.speed = Some(0.0);
    star.declination = Some(12.17);
    star.source = Some("Swiss".to_owned());
    star.precision_class = Some("ephemeris".to_owned());
    chart.fixed_stars = vec![star];
    let mut midpoint_point = chart_point(
        "Sun_Moon_Midpoint",
        Quality::Fixed,
        Element::Earth,
        Sign::Tau,
        1,
        17.9675,
        47.9675,
        PointType::Midpoint,
    );
    midpoint_point.emoji = "☍".to_owned();
    assert_eq!(
        kerykeion_core::subjects::context::subject_with_midpoints_to_context(
            &chart,
            &[midpoint_point]
        ),
        reference_xml("subject_polar")
    );
}

#[test]
fn subject_path_renders_own_active_midpoints_like_pin() {
    // Pin parity (`serializer.py`, `getattr(subject, "active_midpoints", None)
    // or []`): the subject path must render the subject's own midpoints and
    // omit the block when the field is empty.
    let mut midpoint_point = chart_point(
        "Sun_Moon_Midpoint",
        Quality::Fixed,
        Element::Earth,
        Sign::Tau,
        1,
        17.9675,
        47.9675,
        PointType::Midpoint,
    );
    midpoint_point.emoji = "☍".to_owned();
    let mut chart = subject("Karl");
    chart.active_midpoints = vec![midpoint_point.clone()];
    assert_eq!(
        astrological_subject_to_context(&chart),
        kerykeion_core::subjects::context::subject_with_midpoints_to_context(
            &chart,
            &[midpoint_point]
        ),
    );
    assert!(!astrological_subject_to_context(&subject("Karl")).contains("<active_midpoints>"));
}

#[test]
fn subject_composite_matches_reference() {
    let sun = chart_point(
        "Sun",
        Quality::Cardinal,
        Element::Fire,
        Sign::Ari,
        0,
        10.0,
        10.0,
        PointType::AstrologicalPoint,
    );
    let mut body = subject("Karl and Jane Composite Chart").into_base();
    body.metadata = BaseMetadata::default();
    body.active_points = vec![AstrologicalPoint::Sun, AstrologicalPoint::Moon];
    body.sun = Some(sun);
    body.moon = None;
    body.ascendant = None;
    body.medium_coeli = None;
    body.fixed_stars.clear();
    body.active_midpoints.clear();
    body.lunar_phase = None;
    body.is_diurnal = None;
    let mut composite = CompositeSubject {
        subject: Box::new(body),
        composite_chart_type: CompositeChartType::Midpoint,
        house_anchor: Some(CompositeHouseAnchor::Ascendant),
        house_frame: Some(CompositeHouseFrame::Anchored),
        first_subject: subject("Karl").into(),
        second_subject: subject("Jane").into(),
    };
    assert_context_entry(
        ContextValue::Composite(&composite),
        composite_subject_to_context(&composite),
        "subject_composite",
    );
    // The Source serializer iterates the twelve named cusp slots, independently
    // of houses_names_list. The canonical declaration requires those points;
    // the old private Option ring no longer substitutes an empty public body.
    composite.subject.houses_names_list.clear();
    let field_driven = composite_subject_to_context(&composite);
    assert_eq!(field_driven.matches("    <house name=").count(), 12);
    assert!(!field_driven.contains("<house name=\"\""));
}

#[test]
fn subject_return_matches_reference() {
    let returning = ReturnSubject {
        subject: subject("Karl Return").into_base().into(),
        return_type: ReturnType::Solar,
    };
    assert_context_entry(
        ContextValue::Return(&returning),
        return_subject_to_context(&returning),
        "subject_return",
    );
}

// ---------------------------------------------------------------------------
// Chart data
// ---------------------------------------------------------------------------

fn single_chart_data<S>(subject: S) -> SingleChartData<S> {
    SingleChartData {
        chart_type: ChartType::Natal,
        subject,
        aspects: vec![natal_aspect()],
        element_distribution: element_distribution(),
        quality_distribution: quality_distribution(),
        angularities: vec![],
        stelliums: vec![],
        active_points: vec![
            "Sun".to_owned(),
            "Moon".to_owned(),
            "Ascendant".to_owned(),
            "Medium_Coeli".to_owned(),
        ],
        active_aspects: vec![
            ActiveAspectConfig {
                name: "conjunction".to_owned(),
                orb: 10.0,
            },
            ActiveAspectConfig {
                name: "trine".to_owned(),
                orb: 8.0,
            },
        ],
        single_return_type: None,
        composite_info: None,
    }
}

#[test]
fn single_chart_data_matches_reference() {
    let chart = single_chart_data(subject("Karl"));
    assert_context_entry(
        ContextValue::SingleChartData(&chart),
        single_chart_data_to_context(&chart),
        "single",
    );
    let canonical = single_chart_data(AnySubject::Dated(Box::new(subject("Karl"))));
    assert_context_entry(
        ContextValue::CanonicalSingleChartData(&canonical),
        single_chart_data_with_subject_to_context(&canonical, canonical.subject.as_ref().into()),
        "single",
    );
}

fn dual_chart_data<F, S>(
    chart_type: ChartType,
    with_score: bool,
    first_subject: F,
    second_subject: S,
) -> DualChartData<F, S> {
    DualChartData {
        chart_type,
        first_subject,
        second_subject,
        aspects: vec![synastry_aspect()],
        element_distribution: element_distribution(),
        quality_distribution: quality_distribution(),
        first_subject_angularities: vec![],
        first_subject_stelliums: vec![],
        second_subject_angularities: vec![],
        second_subject_stelliums: vec![],
        house_comparison: Some(house_comparison()),
        relationship_score: if with_score {
            Some(RelationshipScore {
                v2: None,
                score_value: 12,
                score_description: RelationshipScoreDescription::Important,
                is_destiny_sign: true,
                aspects: vec![],
                score_breakdown: vec![],
                subjects: vec![subject("Karl"), subject("Jane")],
            })
        } else {
            None
        },
        active_points: vec!["Sun".to_owned(), "Moon".to_owned()],
        second_return_type: None,
        first_return_type: None,
        active_aspects: vec![ActiveAspectConfig {
            name: "conjunction".to_owned(),
            orb: 10.0,
        }],
    }
}

#[test]
fn dual_synastry_matches_reference() {
    let chart = dual_chart_data(ChartType::Synastry, true, subject("Karl"), subject("Jane"));
    assert_context_entry(
        ContextValue::DualChartData(&chart),
        dual_chart_data_to_context(&chart),
        "dual_synastry",
    );
    let canonical = dual_chart_data(
        ChartType::Synastry,
        true,
        AnySubject::Dated(Box::new(subject("Karl"))),
        AnySubject::Dated(Box::new(subject("Jane"))),
    );
    assert_context_entry(
        ContextValue::CanonicalDualChartData(&canonical),
        dual_chart_data_with_subjects_to_context(
            &canonical,
            canonical.first_subject.as_ref().into(),
            canonical.second_subject.as_ref().into(),
        ),
        "dual_synastry",
    );
}

#[test]
fn dual_transit_matches_reference() {
    let chart = dual_chart_data(ChartType::Transit, false, subject("Karl"), subject("Jane"));
    assert_context_entry(
        ContextValue::DualChartData(&chart),
        dual_chart_data_to_context(&chart),
        "dual_transit",
    );
}

// ---------------------------------------------------------------------------
// Transits
// ---------------------------------------------------------------------------

#[test]
fn transit_moments_match_reference() {
    let empty = TransitMoment {
        date: "2026-01-01T00:00:00Z".to_owned(),
        aspects: vec![],
        subject: None,
    };
    assert_context_entry(
        ContextValue::TransitMoment(&empty),
        transit_moment_to_context(&empty),
        "transit_moment_empty",
    );
    let full = TransitMoment {
        date: "2026-01-01T00:00:00Z".to_owned(),
        aspects: vec![synastry_aspect()],
        subject: None,
    };
    assert_context_entry(
        ContextValue::TransitMoment(&full),
        transit_moment_to_context(&full),
        "transit_moment",
    );
}

#[test]
fn transits_ranges_match_reference() {
    let range = TransitsRange {
        transits: vec![
            TransitMoment {
                date: "2026-01-01T00:00:00Z".to_owned(),
                aspects: vec![synastry_aspect()],
                subject: None,
            },
            TransitMoment {
                date: "2026-01-02T00:00:00Z".to_owned(),
                aspects: vec![],
                subject: None,
            },
        ],
        subject: Some(Box::new(subject("Karl"))),
        dates: Some(vec![
            "2026-01-01T00:00:00Z".to_owned(),
            "2026-01-02T00:00:00Z".to_owned(),
        ]),
    };
    assert_context_entry(
        ContextValue::TransitsRange(&range),
        transits_time_range_to_context(&range),
        "transits_range",
    );
    let bare = TransitsRange {
        transits: vec![],
        subject: None,
        dates: None,
    };
    assert_context_entry(
        ContextValue::TransitsRange(&bare),
        transits_time_range_to_context(&bare),
        "transits_range_bare",
    );
}

// ---------------------------------------------------------------------------
// Moon overview / solar arc / midpoints
// ---------------------------------------------------------------------------

fn local_moment(hour: u32, minute: u32) -> chrono::DateTime<FixedOffset> {
    FixedOffset::east_opt(7200)
        .expect("valid offset")
        .with_ymd_and_hms(2026, 6, 15, hour, minute, 0)
        .single()
        .expect("valid datetime")
}

#[test]
fn moon_overview_min_matches_reference() {
    let overview = MoonPhaseOverview {
        timestamp: 1750000000,
        datestamp: "Sun, 15 Jun 2026 12:26:40 GMT".to_owned(),
        sun: None,
        moon: MoonPhaseMoonSummary {
            phase: Some(0.684),
            phase_name: Some(LunarPhaseName::WaningGibbous),
            major_phase: Some(LunarPhaseName::FullMoon),
            stage: Some(LunarPhaseStage::Waning),
            illumination: Some("73%".to_owned()),
            age_days: Some(20),
            age_days_precise: None,
            lunar_cycle: Some("68.421%".to_owned()),
            emoji: Some(LunarPhaseEmoji::WaningGibbous),
            zodiac: Some(MoonPhaseZodiac {
                sun_sign: Sign::Gem,
                moon_sign: Sign::Cap,
            }),
            moonrise: Some("2026-06-15T22:10:00+02:00".to_owned()),
            moonrise_timestamp: Some(1750020600),
            moonset: Some("2026-06-15T07:40:00+02:00".to_owned()),
            moonset_timestamp: Some(1749968400),
            next_lunar_eclipse: None,
            detailed: Some(MoonPhaseMoonDetailed {
                position: None,
                visibility: None,
                upcoming_phases: Some(MoonPhaseUpcomingPhases {
                    new_moon: Some(MoonPhaseMajorPhaseWindow {
                        last: Some(MoonPhaseEventMoment {
                            timestamp: Some(1748750000),
                            datestamp: Some("Sun, 01 Jun 2026 00:00:00 GMT".to_owned()),
                            days_ago: Some(14),
                            days_ahead: None,
                            name: None,
                            description: None,
                        }),
                        next: Some(MoonPhaseEventMoment {
                            timestamp: Some(1751340000),
                            datestamp: Some("Tue, 01 Jul 2026 00:00:00 GMT".to_owned()),
                            days_ago: None,
                            days_ahead: Some(15),
                            name: Some("New Moon".to_owned()),
                            description: Some("Dark sky".to_owned()),
                        }),
                    }),
                    first_quarter: None,
                    full_moon: None,
                    last_quarter: None,
                }),
                illumination_details: Some(MoonPhaseIlluminationDetails {
                    percentage: Some(73.0),
                    visible_fraction: Some(0.7312),
                    phase_angle: Some(105.42),
                }),
            }),
            events: None,
        },
        location: None,
    };
    assert_eq!(
        moon_phase_overview_to_context(&overview),
        reference_xml("overview_min")
    );
}

#[test]
fn moon_overview_full_matches_reference() {
    let overview = MoonPhaseOverview {
        timestamp: 1750000000,
        datestamp: "Sun, 15 Jun 2026 12:26:40 GMT".to_owned(),
        sun: Some(MoonPhaseSunInfo {
            sunrise: Some(local_moment(5, 30)),
            sunset: Some(local_moment(21, 0)),
            solar_noon: Some(local_moment(13, 15)),
            day_length: Some(chrono::Duration::hours(15) + chrono::Duration::minutes(30)),
            position: Some(MoonPhaseSunPosition {
                altitude: Some(45.12),
                azimuth: Some(180.5),
                distance: Some(152000000.0),
            }),
            next_solar_eclipse: Some(MoonPhaseSolarEclipse {
                timestamp: Some(1754000000),
                datestamp: Some("Fri, 31 Jul 2026 00:00:00 GMT".to_owned()),
                eclipse_type: Some("Total Solar Eclipse".to_owned()),
                visibility_regions: Some("Arctic".to_owned()),
            }),
        }),
        moon: MoonPhaseMoonSummary {
            phase: Some(0.684),
            phase_name: Some(LunarPhaseName::WaningGibbous),
            major_phase: None,
            stage: None,
            illumination: Some("73%".to_owned()),
            age_days: None,
            age_days_precise: None,
            lunar_cycle: None,
            emoji: None,
            zodiac: None,
            moonrise: None,
            moonrise_timestamp: None,
            moonset: None,
            moonset_timestamp: None,
            next_lunar_eclipse: Some(MoonPhaseLunarEclipse {
                timestamp: Some(1755000000),
                datestamp: Some("Tue, 12 Aug 2026 00:00:00 GMT".to_owned()),
                eclipse_type: Some("Total Lunar Eclipse".to_owned()),
                visibility_regions: None,
            }),
            detailed: None,
            events: Some(MoonPhaseEvents {
                moonrise_visible: Some(true),
                moonset_visible: Some(false),
                optimal_viewing_period: None,
            }),
        },
        location: Some(MoonPhaseLocation {
            latitude: Some("41.9028".to_owned()),
            longitude: Some("12.4964".to_owned()),
            precision: Some(1),
            using_default_location: Some(false),
            note: Some("exact".to_owned()),
        }),
    };
    assert_eq!(
        moon_phase_overview_to_context(&overview),
        reference_xml("overview_full")
    );
}

/// Minimal overview carrying only the populated nested MoonPhase blocks, so
/// the assertion below covers exactly the new arms.
fn moon_overview_nested_blocks() -> MoonPhaseOverview {
    MoonPhaseOverview {
        timestamp: 1750000000,
        datestamp: "Sun, 15 Jun 2026 12:26:40 GMT".to_owned(),
        sun: None,
        moon: MoonPhaseMoonSummary {
            phase: Some(0.684),
            phase_name: None,
            major_phase: None,
            stage: None,
            illumination: None,
            age_days: None,
            age_days_precise: None,
            lunar_cycle: None,
            emoji: None,
            zodiac: None,
            moonrise: None,
            moonrise_timestamp: None,
            moonset: None,
            moonset_timestamp: None,
            next_lunar_eclipse: None,
            detailed: Some(MoonPhaseMoonDetailed {
                position: None,
                visibility: Some(MoonPhaseVisibility {
                    visible_hours: Some(6.5),
                    best_viewing_time: Some("21:00".to_owned()),
                    visibility_rating: None,
                    illumination: None,
                    viewing_conditions: Some(MoonPhaseViewingConditions {
                        phase_quality: Some("good".to_owned()),
                        recommended_equipment: Some(MoonPhaseViewingEquipment {
                            filters: None,
                            telescope: Some("8-inch".to_owned()),
                            best_magnification: Some("100x".to_owned()),
                        }),
                    }),
                }),
                upcoming_phases: None,
                illumination_details: None,
            }),
            events: Some(MoonPhaseEvents {
                moonrise_visible: Some(true),
                moonset_visible: None,
                optimal_viewing_period: Some(MoonPhaseOptimalViewingPeriod {
                    start_time: Some("21:00".to_owned()),
                    end_time: Some("23:30".to_owned()),
                    duration_hours: Some(2.5),
                    viewing_quality: Some("excellent".to_owned()),
                    recommendations: Some(vec![
                        "Use a filter".to_owned(),
                        "Avoid <city> lights & noise".to_owned(),
                    ]),
                }),
            }),
        },
        location: None,
    }
}

#[test]
fn moon_overview_nested_blocks_render_like_pin() {
    // Expected XML traces the pinned `serializer.py` arms line by line
    // (visibility with viewing_conditions + recommended_equipment,
    // serializer.py ~910-946; events with optimal_viewing_period +
    // recommendation items, ~993-1023): open/close vs self-close shapes,
    // `duration_hours` at one decimal, `moonrise_visible` lowercased, text
    // escaping of the `&`/`<` recommendation. The reference dump tool cannot
    // produce these blocks (the pinned factory never populates them), so the
    // expectation is inline with the pin lines as provenance.
    let expected = concat!(
        "<moon_phase_overview timestamp=\"1750000000\" datestamp=\"Sun, 15 Jun 2026 12:26:40 GMT\">\n",
        "  <moon>\n",
        "    <phase>0.684</phase>\n",
        "    <detailed>\n",
        "      <visibility visible_hours=\"6.5\" best_viewing_time=\"21:00\">\n",
        "        <viewing_conditions phase_quality=\"good\">\n",
        "          <recommended_equipment telescope=\"8-inch\" best_magnification=\"100x\" />\n",
        "        </viewing_conditions>\n",
        "      </visibility>\n",
        "    </detailed>\n",
        "    <events moonrise_visible=\"true\">\n",
        "      <optimal_viewing_period start_time=\"21:00\" end_time=\"23:30\" duration_hours=\"2.5\" viewing_quality=\"excellent\">\n",
        "        <recommendation>Use a filter</recommendation>\n",
        "        <recommendation>Avoid &lt;city&gt; lights &amp; noise</recommendation>\n",
        "      </optimal_viewing_period>\n",
        "    </events>\n",
        "  </moon>\n",
        "</moon_phase_overview>",
    );
    assert_eq!(
        moon_phase_overview_to_context(&moon_overview_nested_blocks()),
        expected
    );
}

#[test]
fn moon_overview_nested_blocks_absent_shape_is_unchanged() {
    // Without the nested models the arms keep the historical self-closing
    // shapes (`<visibility ... />`, `<events ... />`), so factory output —
    // which never populates them — is byte-identical to before.
    let mut overview = moon_overview_nested_blocks();
    let moon = &mut overview.moon;
    let detailed = moon.detailed.as_mut().expect("detailed");
    let visibility = detailed.visibility.as_mut().expect("visibility");
    visibility.viewing_conditions = None;
    moon.events.as_mut().expect("events").optimal_viewing_period = None;
    let rendered = moon_phase_overview_to_context(&overview);
    assert!(rendered.contains("<visibility visible_hours=\"6.5\" best_viewing_time=\"21:00\" />"));
    assert!(rendered.contains("<events moonrise_visible=\"true\" />"));
    assert!(!rendered.contains("viewing_conditions"));
    assert!(!rendered.contains("optimal_viewing_period"));
}

#[test]
fn moon_nested_models_serde_round_trip() {
    // The new nested models deserialize from the pinned JSON key names
    // (including `None` defaults for absent keys) and serialize back with
    // the same keys when populated.
    let json = serde_json::json!({
        "visible_hours": 6.5,
        "viewing_conditions": {
            "phase_quality": "good",
            "recommended_equipment": {"telescope": "8-inch"}
        }
    });
    let visibility: MoonPhaseVisibility = serde_json::from_value(json).expect("deserialize");
    assert_eq!(
        visibility
            .viewing_conditions
            .as_ref()
            .expect("conditions")
            .recommended_equipment
            .as_ref()
            .expect("equipment")
            .telescope
            .as_deref(),
        Some("8-inch")
    );
    let back = serde_json::to_value(&visibility).expect("serialize");
    assert_eq!(back["viewing_conditions"]["phase_quality"], "good");
    assert_eq!(
        back["viewing_conditions"]["recommended_equipment"]["telescope"],
        "8-inch"
    );

    let events = MoonPhaseEvents {
        moonrise_visible: None,
        moonset_visible: None,
        optimal_viewing_period: Some(MoonPhaseOptimalViewingPeriod {
            start_time: None,
            end_time: None,
            duration_hours: None,
            viewing_quality: None,
            recommendations: Some(vec!["Look up".to_owned()]),
        }),
    };
    let back = serde_json::to_value(&events).expect("serialize");
    assert_eq!(
        back["optimal_viewing_period"]["recommendations"],
        serde_json::json!(["Look up"])
    );
    let forth: MoonPhaseEvents = serde_json::from_value(back).expect("deserialize");
    assert_eq!(forth, events);
}

#[test]
fn solar_arc_matches_reference() {
    let result = SolarArcResult {
        natal_name: "Karl".to_owned(),
        target_iso_utc_datetime: "2026-06-15T12:00:00Z".to_owned(),
        solar_arc: 35.5,
        directed_points: vec![SolarArcDirectedPoint {
            name: "Sun".to_owned(),
            natal_abs_pos: 280.81,
            directed_abs_pos: 316.31,
            natal_sign: "Cap".to_owned(),
            directed_sign: "Aqu".to_owned(),
            directed_position: 16.31,
            sign_changed: true,
        }],
        directed_to_natal_aspects: vec![SolarArcDirectedAspect {
            directed_point: "Sun".to_owned(),
            natal_point: "Moon".to_owned(),
            directed_abs_pos: 316.31,
            natal_abs_pos: 175.13,
            aspect: "square".to_owned(),
            aspect_degrees: 90,
            orb: 1.18,
        }],
    };
    assert_eq!(solar_arc_to_context(&result), reference_xml("solar_arc"));
}

#[test]
fn midpoints_match_reference() {
    let activated = Midpoint {
        point_a: "Sun".to_owned(),
        point_b: "Moon".to_owned(),
        point_a_abs_pos: 280.81,
        point_b_abs_pos: 175.13,
        midpoint_abs_pos: 47.97,
        midpoint_sign: "Tau".to_owned(),
        midpoint_position: 17.97,
        midpoint_modulus_90: 47.97,
        aspects_to_midpoint: vec![MidpointAspect {
            point_name: "Venus".to_owned(),
            point_abs_pos: 137.5,
            aspect: "trine".to_owned(),
            aspect_degrees: 120,
            orb: 0.47,
        }],
    };
    let plain = Midpoint {
        point_a: "Sun".to_owned(),
        point_b: "Mars".to_owned(),
        point_a_abs_pos: 280.81,
        point_b_abs_pos: 15.5,
        midpoint_abs_pos: 328.16,
        midpoint_sign: "Aqu".to_owned(),
        midpoint_position: 28.16,
        midpoint_modulus_90: 58.16,
        aspects_to_midpoint: vec![],
    };
    assert_eq!(
        midpoints_to_context(&[activated, plain]),
        reference_xml("midpoints")
    );
}

// ---------------------------------------------------------------------------
// Motion matrix
// ---------------------------------------------------------------------------

#[test]
fn motion_matrix_matches_reference() {
    let raw = std::fs::read_to_string(reference_dir().join("motion.json"))
        .expect("missing motion.json; regenerate with tools/reference/dump_context_reference.py");
    let matrix: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&raw).expect("motion.json is valid JSON");
    let expected = |key: &str| match matrix.get(key) {
        Some(serde_json::Value::String(state)) => Some(state.clone()),
        Some(serde_json::Value::Null) | None => None,
        other => panic!("unexpected motion value for {key}: {other:?}"),
    };
    let state_name = |state: Option<kerykeion_core::foundation::points::MotionState>| {
        state.map(|state| {
            serde_json::to_value(state)
                .expect("motion state serializes")
                .as_str()
                .expect("motion state is a string")
                .to_owned()
        })
    };

    for (key, value) in &matrix {
        let actual = if key == "Mercury@0.05->falling" {
            state_name(classify_motion_state(
                "Mercury",
                Some(0.05),
                Some(&|_| Some(-0.1)),
            ))
        } else if key == "Mercury@-0.05->rising" {
            state_name(classify_motion_state(
                "Mercury",
                Some(-0.05),
                Some(&|_| Some(0.1)),
            ))
        } else if key == "Mercury@0.05->same" {
            state_name(classify_motion_state(
                "Mercury",
                Some(0.05),
                Some(&|_| Some(0.05)),
            ))
        } else if key == "Mercury@None" {
            state_name(classify_motion_state("Mercury", None, None))
        } else {
            let (name, speed) = key.split_once('@').expect("name@speed key");
            let speed: f64 = speed.parse().expect("numeric speed");
            state_name(classify_motion_state(name, Some(speed), None))
        };
        let want = match value {
            serde_json::Value::String(state) => Some(state.clone()),
            serde_json::Value::Null => None,
            other => panic!("unexpected motion value for {key}: {other:?}"),
        };
        assert_eq!(actual, want, "motion state for {key}");
    }
    assert!(expected("Sun@1.0").is_some(), "matrix is non-empty");
}

#[test]
fn moon_native_primitives_keep_microseconds_and_signed_duration() {
    let mut overview = moon_overview_nested_blocks();
    overview.sun = Some(kerykeion_core::sky::moon_phase::MoonPhaseSunInfo {
        sunrise: Some(
            chrono::DateTime::parse_from_rfc3339("2023-06-15T12:00:01.001000+01:00").unwrap(),
        ),
        sunset: None,
        solar_noon: None,
        day_length: Some(chrono::Duration::seconds(-91)),
        position: None,
        next_solar_eclipse: None,
    });
    let rendered = moon_phase_overview_to_context(&overview);
    assert!(rendered.contains("<sunrise>2023-06-15T12:00:01.001000+01:00</sunrise>"));
    assert!(rendered.contains("<day_length>-1:58</day_length>"));
    assert_eq!(
        rendered,
        kerykeion_core::subjects::context::to_context(
            kerykeion_core::subjects::context::ContextValue::MoonPhaseOverview(&overview)
        )
    );
    let local = chrono::NaiveDate::from_ymd_opt(2023, 6, 15)
        .unwrap()
        .and_hms_opt(12, 0, 1)
        .unwrap();
    overview.sun.as_mut().unwrap().sunrise =
        chrono::TimeZone::from_local_datetime(&chrono::FixedOffset::east_opt(31).unwrap(), &local)
            .single();
    assert!(
        moon_phase_overview_to_context(&overview)
            .contains("<sunrise>2023-06-15T12:00:01+00:00:31</sunrise>")
    );
}

#[test]
fn stored_and_native_lunar_inputs_share_one_renderer_without_integer_narrowing() {
    use kerykeion_core::{foundation::json::Value, sky::moon_phase::StoredMoonOverviewDocument};
    let native = moon_overview_nested_blocks();
    let mut document = Value::from_value(serde_json::to_value(&native).unwrap());
    let stored = StoredMoonOverviewDocument::from_model_document(&document).unwrap();
    assert_eq!(
        kerykeion_core::subjects::context::stored_moon_overview_to_context(&stored).unwrap(),
        moon_phase_overview_to_context(&native)
    );
    let exact = "9007199254740993";
    let Value::Object(fields) = &mut document else {
        unreachable!()
    };
    fields
        .iter_mut()
        .find(|(key, _)| key == "timestamp")
        .unwrap()
        .1 = Value::Number(exact.parse::<i64>().unwrap().into());
    let moon = &mut fields.iter_mut().find(|(key, _)| key == "moon").unwrap().1;
    let Value::Object(moon) = moon else {
        unreachable!()
    };
    moon.push((
        "age_days".into(),
        Value::Number(exact.parse::<i64>().unwrap().into()),
    ));
    let stored = StoredMoonOverviewDocument::from_model_document(&document).unwrap();
    let rendered =
        kerykeion_core::subjects::context::stored_moon_overview_to_context(&stored).unwrap();
    assert!(rendered.contains(&format!("timestamp=\"{exact}\"")));
    assert!(rendered.contains(&format!("<age_days>{exact}</age_days>")));
}

/// The return branch requires lng/lat/local ISO together; labels remain nullable.
/// No civil date or observer metadata is synthesized from another model.
#[test]
fn return_context_borrows_optional_metadata_without_dated_defaults() {
    let mut returning = ReturnSubject {
        subject: Box::new(subject("Owned return").into_base()),
        return_type: ReturnType::Solar,
    };
    returning.subject.metadata = BaseMetadata::default();
    let absent = return_subject_to_context(&returning);
    assert!(!absent.contains("<birth_data"));
    assert!(!absent.contains("<transit_data"));
    assert!(absent.contains("<return_info type=\"Solar\""));
    assert!(absent.contains("<config "));
    assert!(absent.contains("<houses>"));
    for missing in ["lng", "lat", "iso"] {
        returning.subject.metadata.lng = Some(0.0);
        returning.subject.metadata.lat = Some(0.0);
        returning.subject.metadata.iso_formatted_local_datetime = Some("ownedT12:34Z".into());
        match missing {
            "lng" => returning.subject.metadata.lng = None,
            "lat" => returning.subject.metadata.lat = None,
            _ => returning.subject.metadata.iso_formatted_local_datetime = None,
        }
        assert!(!return_subject_to_context(&returning).contains("<birth_data"));
    }
    returning.subject.metadata.lng = Some(0.0);
    returning.subject.metadata.lat = Some(0.0);
    returning.subject.metadata.iso_formatted_local_datetime = Some("ownedT12:34Z".into());
    let present = return_subject_to_context(&returning);
    for field in ["date=\"owned 12:34\"", "lat=\"0.00\"", "lng=\"0.00\""] {
        assert!(present.contains(field), "{field}: {present}");
    }
    for absent in [" city=", " nation=", " tz="] {
        assert!(!present.contains(absent));
    }
    returning.subject.metadata.city = Some(String::new());
    assert!(return_subject_to_context(&returning).contains("city=\"\""));
    assert!(present.find("<config ").unwrap() < present.find("<return_info ").unwrap());
}

/// Owned scalar documents exercise both midpoint declarations without running
/// midpoint geometry; numeric-looking names keep their declared text values.
fn midpoint_scalar_documents() -> (serde_json::Value, serde_json::Value) {
    let expected = serde_json::json!({
        "point_a":"0.0", "point_b":"Moon", "point_a_abs_pos":12.5,
        "point_b_abs_pos":12.5, "midpoint_abs_pos":12.5, "midpoint_sign":"Ari",
        "midpoint_position":12.5, "midpoint_modulus_90":12.5,
        "aspects_to_midpoint":[{"point_name":"1.0", "point_abs_pos":12.5,
            "aspect":"conjunction", "aspect_degrees":90, "orb":12.5}]
    });
    let mut supplied = expected.clone();
    for pointer in [
        "/point_a_abs_pos",
        "/point_b_abs_pos",
        "/midpoint_abs_pos",
        "/midpoint_position",
        "/midpoint_modulus_90",
        "/aspects_to_midpoint/0/point_abs_pos",
        "/aspects_to_midpoint/0/orb",
    ] {
        *supplied.pointer_mut(pointer).unwrap() = serde_json::json!(" 1_2.5 ");
    }
    supplied["aspects_to_midpoint"][0]["aspect_degrees"] = serde_json::json!("9_0.0");
    (supplied, expected)
}

/// Direct aspect admission retains the shared float/integer grammar, booleans
/// and full checked i64 range while leaving names and aspect strings untouched.
#[test]
fn midpoint_scalar_aspect_reader_uses_the_shared_numeric_types() {
    let (supplied, expected) = midpoint_scalar_documents();
    let aspect: MidpointAspect =
        serde_json::from_value(supplied["aspects_to_midpoint"][0].clone()).unwrap();
    assert_eq!(
        serde_json::to_value(aspect).unwrap(),
        expected["aspects_to_midpoint"][0]
    );
    let mut boolean = supplied["aspects_to_midpoint"][0].clone();
    boolean["point_abs_pos"] = serde_json::json!(true);
    boolean["aspect_degrees"] = serde_json::json!(false);
    boolean["orb"] = serde_json::json!(true);
    let aspect: MidpointAspect = serde_json::from_value(boolean).unwrap();
    assert_eq!(aspect.point_abs_pos, 1.0);
    assert_eq!(aspect.aspect_degrees, 0);
    assert_eq!(aspect.orb, 1.0);
    assert_eq!(aspect.point_name, "1.0");
    let mut wide = supplied["aspects_to_midpoint"][0].clone();
    wide["aspect_degrees"] = serde_json::json!("2_147_483_648.0");
    let aspect: MidpointAspect = serde_json::from_value(wide).unwrap();
    assert_eq!(aspect.aspect_degrees, 2_147_483_648);
}

/// The nested midpoint reader feeds the existing explicit midpoint context
/// route and dispatcher directly, retaining the admitted activation values.
#[test]
fn midpoint_scalar_nested_model_reaches_the_context_consumer() {
    let (supplied, expected) = midpoint_scalar_documents();
    let midpoint: Midpoint = serde_json::from_value(supplied).unwrap();
    assert_eq!(serde_json::to_value(&midpoint).unwrap(), expected);
    let models = std::slice::from_ref(&midpoint);
    let rendered = midpoints_to_context(models);
    for field in [
        "<midpoints_analysis count=\"1\" activated=\"1\">",
        "pair=\"0.0/Moon\"",
        "point=\"1.0\"",
        "degrees=\"90\"",
        "orb=\"12.50\"",
    ] {
        assert!(rendered.contains(field), "{field}: {rendered}");
    }
    assert_eq!(
        rendered,
        kerykeion_core::subjects::context::to_context(
            kerykeion_core::subjects::context::ContextValue::Midpoints(models)
        )
    );
}

/// Omitted activations still default to an empty list; null containers,
/// required numeric slots, malformed strings and checked limits remain errors.
#[test]
fn midpoint_scalar_models_keep_defaults_nulls_and_checked_errors() {
    let (_, expected) = midpoint_scalar_documents();
    let mut omitted = expected.clone();
    omitted
        .as_object_mut()
        .unwrap()
        .remove("aspects_to_midpoint");
    let midpoint: Midpoint = serde_json::from_value(omitted).unwrap();
    assert!(midpoint.aspects_to_midpoint.is_empty());
    for pointer in [
        "/point_a_abs_pos",
        "/point_b_abs_pos",
        "/midpoint_abs_pos",
        "/midpoint_position",
        "/midpoint_modulus_90",
        "/aspects_to_midpoint/0/point_abs_pos",
        "/aspects_to_midpoint/0/aspect_degrees",
        "/aspects_to_midpoint/0/orb",
    ] {
        let mut null = expected.clone();
        *null.pointer_mut(pointer).unwrap() = serde_json::Value::Null;
        assert!(
            serde_json::from_value::<Midpoint>(null).is_err(),
            "{pointer}"
        );
        let mut missing = expected.clone();
        let (container, field) = pointer.rsplit_once('/').unwrap();
        missing
            .pointer_mut(container)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(
            serde_json::from_value::<Midpoint>(missing).is_err(),
            "{pointer}"
        );
    }
    for (pointer, raw, message) in [
        ("/point_a_abs_pos", "1__2.5", "expected f64"),
        (
            "/aspects_to_midpoint/0/orb",
            "Infinity",
            "non-finite model float fields are not supported",
        ),
        (
            "/aspects_to_midpoint/0/aspect_degrees",
            "9223372036854775808",
            "model integer outside native i64 capacity",
        ),
        (
            "/aspects_to_midpoint/0/aspect_degrees",
            "1.5",
            "expected i64",
        ),
    ] {
        let mut malformed = expected.clone();
        *malformed.pointer_mut(pointer).unwrap() = serde_json::json!(raw);
        let error = serde_json::from_value::<Midpoint>(malformed).unwrap_err();
        assert!(error.to_string().contains(message), "{pointer}: {error}");
    }
    for pointer in [
        "/point_a",
        "/midpoint_sign",
        "/aspects_to_midpoint/0/point_name",
        "/aspects_to_midpoint/0/aspect",
    ] {
        let mut wrong_type = expected.clone();
        *wrong_type.pointer_mut(pointer).unwrap() = serde_json::json!(15);
        assert!(
            serde_json::from_value::<Midpoint>(wrong_type).is_err(),
            "{pointer}"
        );
    }
    let mut null = expected;
    null["aspects_to_midpoint"] = serde_json::Value::Null;
    assert!(serde_json::from_value::<Midpoint>(null).is_err());
}
