//! Day-for-year inputs, predictive contacts and typed solar-arc output writes.

use super::{SyntheticBackend, subjects};
use kerykeion_core::KerykeionError;
use kerykeion_core::analysis::aspects::{OrbAdjustmentStrategy, PointOrbAdjustment, difdeg2n};
use kerykeion_core::analysis::midpoints::MidpointFactory;
use kerykeion_core::foundation::enums::{HouseName, Sign};
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::techniques::progressions::{
    DirectedPointProjection, DirectedSubjectProjection, NativeProgressionCalendar, ProgressedPoint,
    ProgressedToNatalAspect, ProgressionOptions, ProgressionSettings, SolarArcDirectedAspect,
    SolarArcOptions, arc_from_subjects, assemble_with_services, compute_arc,
    directed_subject_projection_from_arc, directed_to_natal_aspects, gather_active_points,
    prepare_at_target, progressed_points, progressed_to_natal_aspects, validate_arc_input,
};
use std::collections::HashMap;

#[test]
fn preparation_preserves_target_and_uses_the_captured_year_scale() {
    let (natal, _) = subjects();
    let target = natal.julian_day + 800.0;
    let settings = ProgressionSettings {
        days_per_year: 400.0,
        ..ProgressionSettings::default()
    };
    let plan = prepare_at_target(
        &natal,
        target,
        "Captured progression".into(),
        &settings,
        &NativeProgressionCalendar,
        &|_| panic!("a modern recast must never emit a BCE warning"),
    )
    .unwrap();

    assert_eq!(plan.target_jd.to_bits(), target.to_bits());
    assert_eq!(
        plan.progressed_jd.to_bits(),
        (natal.julian_day + 2.0).to_bits()
    );
    assert!(plan.iso_utc.as_deref().unwrap().starts_with("1990-06-17T"));
    assert_eq!(plan.birth.name, "Captured progression");
}

#[test]
fn gather_and_compare_points_keep_the_declared_order_and_skip_absences() {
    let (mut natal, mut progressed) = subjects();
    let selection = ["moon", "SUN", "Moon", "Unknown", "Mercury"].map(str::to_owned);
    assert_eq!(
        gather_active_points(&natal, Some(&selection)),
        [(String::from("Moon"), 101.0), (String::from("Sun"), 100.0)]
    );
    assert!(gather_active_points(&natal, Some(&[])).is_empty());

    natal.active_points.swap(0, 1);
    let sun = progressed.sun.as_mut().unwrap();
    sun.abs_pos = 130.0;
    sun.sign = Sign::Leo;
    assert_eq!(
        progressed_points(&natal, &progressed),
        [
            ProgressedPoint {
                name: "Moon".into(),
                natal_abs_pos: 101.0,
                progressed_abs_pos: 101.0,
                natal_sign: "Can".into(),
                progressed_sign: "Can".into(),
                sign_changed: false,
            },
            ProgressedPoint {
                name: "Sun".into(),
                natal_abs_pos: 100.0,
                progressed_abs_pos: 130.0,
                natal_sign: "Can".into(),
                progressed_sign: "Leo".into(),
                sign_changed: true,
            }
        ]
    );
    progressed.moon = None;
    let remaining = progressed_points(&natal, &progressed);
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].name, "Sun");
}

#[test]
fn recast_arc_wraps_solar_difference_and_admits_sun_before_target() {
    let (mut natal, mut progressed) = subjects();
    natal.sun.as_mut().unwrap().abs_pos = 358.0;
    let sun = progressed.sun.as_mut().unwrap();
    sun.abs_pos = 2.0;
    sun.speed = Some(-0.75);
    let (arc, speed) = arc_from_subjects(&natal, &progressed).unwrap();
    assert_eq!(arc.to_bits(), 4.0_f64.to_bits());
    assert_eq!(speed, Some(-0.75));

    let backend = SyntheticBackend::default();
    let (arc, target, speed) = compute_arc(&backend, &natal, None, Some(2026)).unwrap();
    assert_eq!(arc.to_bits(), 102.0_f64.to_bits());
    assert_eq!(target.to_bits(), 2_461_041.5_f64.to_bits());
    assert_eq!(speed, Some(1.0));
    assert!(backend.calls.get() > 0);

    let missing = "Pass exactly one of `target_iso_utc_datetime` or `target_year`.";
    for (iso, year) in [(None, None), (Some("2026-01-01T00:00:00Z"), Some(2026))] {
        assert!(matches!(
            validate_arc_input(&natal, iso, year),
            Err(KerykeionError::InvalidConfiguration(message)) if message == missing
        ));
    }
    validate_arc_input(&natal, Some("unparsed target"), None).unwrap();

    progressed.sun = None;
    assert!(matches!(
        arc_from_subjects(&natal, &progressed),
        Err(KerykeionError::InvalidConfiguration(message))
            if message == "Progressed subject is missing the Sun — cannot compute solar arc."
    ));
    natal.sun = None;
    let missing_sun = "Natal subject is missing the Sun — cannot compute solar arc.";
    for before_recast in [
        validate_arc_input(&natal, None, None).unwrap_err(),
        arc_from_subjects(&natal, &progressed).unwrap_err(),
    ] {
        assert!(matches!(
            before_recast,
            KerykeionError::InvalidConfiguration(message) if message == missing_sun
        ));
    }
    let calls = backend.calls.get();
    assert!(matches!(
        compute_arc(&backend, &natal, None, None),
        Err(KerykeionError::InvalidConfiguration(message)) if message == missing_sun
    ));
    assert_eq!(backend.calls.get(), calls);
}

#[test]
fn typed_and_captured_orb_strategies_control_cross_contacts() {
    let (mut natal, mut progressed) = subjects();
    natal.active_points = vec![AstrologicalPoint::Moon];
    natal.moon.as_mut().unwrap().abs_pos = 0.0;
    progressed.sun.as_mut().unwrap().abs_pos = 5.5;
    let filter = Some(vec!["conjunction".into()]);
    let adjustments = HashMap::from([
        ("Sun".into(), PointOrbAdjustment::Scalar(1.0)),
        ("Moon".into(), PointOrbAdjustment::Scalar(2.0)),
    ]);

    let mut progression = ProgressionOptions {
        active_points: Some(vec!["Sun".into()]),
        aspects: filter.clone(),
        point_orb_adjustments: Some(adjustments.clone()),
        ..ProgressionOptions::default()
    };
    assert_eq!(
        progression.point_orb_adjustment_strategy,
        OrbAdjustmentStrategy::MaxExplicit
    );
    assert!(
        progressed_to_natal_aspects(&natal, &progressed, &progression)
            .unwrap()
            .is_empty()
    );
    progression.point_orb_adjustment_strategy = OrbAdjustmentStrategy::Sum;
    let expected_progressed = [ProgressedToNatalAspect {
        progressed_point: "Sun".into(),
        natal_point: "Moon".into(),
        progressed_abs_pos: 5.5,
        natal_abs_pos: 0.0,
        aspect: "conjunction".into(),
        aspect_degrees: 0,
        orb: 5.5,
    }];
    assert_eq!(
        progressed_to_natal_aspects(&natal, &progressed, &progression).unwrap(),
        expected_progressed
    );

    let settings = ProgressionSettings::default();
    let assembled = assemble_with_services(
        &natal,
        progressed,
        kerykeion_core::techniques::progressions::ProgressionJulianDays {
            target: 2_451_545.0,
            ephemeris: 2_451_546.0,
        },
        &progression,
        &settings,
        &NativeProgressionCalendar,
        &|first, second| Ok(difdeg2n(first, second)),
    )
    .unwrap();
    assert_eq!(assembled.progressed_to_natal_aspects, expected_progressed);

    let directed = [("Sun".into(), 5.5)];
    let mut solar = SolarArcOptions {
        aspects: filter,
        ..SolarArcOptions::default()
    };
    assert_eq!(
        solar.point_orb_adjustment_strategy,
        OrbAdjustmentStrategy::MaxExplicit
    );
    assert!(solar.point_orb_adjustments.is_none());
    solar.point_orb_adjustment_strategy = OrbAdjustmentStrategy::Sum;
    assert!(
        directed_to_natal_aspects(&natal, &directed, 10.0, &solar)
            .unwrap()
            .is_empty()
    );
    solar.point_orb_adjustments = Some(adjustments);
    assert_eq!(
        directed_to_natal_aspects(&natal, &directed, 10.0, &solar).unwrap(),
        [SolarArcDirectedAspect {
            directed_point: "Sun".into(),
            natal_point: "Moon".into(),
            directed_abs_pos: 5.5,
            natal_abs_pos: 0.0,
            aspect: "conjunction".into(),
            aspect_degrees: 0,
            orb: 5.5,
        }]
    );
    solar.point_orb_adjustment_strategy = OrbAdjustmentStrategy::MaxExplicit;
    assert!(
        directed_to_natal_aspects(&natal, &directed, 10.0, &solar)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn directed_write_projection_preserves_order_and_rebuilds_supplied_midpoints() {
    let (mut natal, _) = subjects();
    let bare = directed_subject_projection_from_arc(&natal, 20.0, -2.5).unwrap();
    assert!(!bare.midpoints_written);
    assert!(bare.subject.active_midpoints.is_empty());

    natal.active_midpoints =
        MidpointFactory::compute_active_midpoint_points(&natal, &["Sun_Moon".into()]).unwrap();
    assert_eq!(natal.active_midpoints.len(), 1);
    // Binary64 words from the pinned Python circular_mean for (100, 101)
    // and (120, 121), evaluated on the same qualification host.
    const NATAL_MIDPOINT_BITS: u64 = 0x4059_2000_0000_0001;
    const DIRECTED_MIDPOINT_BITS: u64 = 0x405e_2000_0000_0001;
    assert_eq!(
        natal.active_midpoints[0].abs_pos.to_bits(),
        NATAL_MIDPOINT_BITS
    );

    let DirectedSubjectProjection {
        subject,
        points,
        midpoints_written,
    } = directed_subject_projection_from_arc(&natal, 20.0, -2.5).unwrap();
    assert_eq!(subject.name, "Ada (directed)");
    assert!(midpoints_written);
    assert_eq!(subject.active_midpoints.len(), 1);
    assert_eq!(subject.active_midpoints[0].name, "Sun_Moon_Midpoint");
    assert_eq!(
        subject.active_midpoints[0].abs_pos.to_bits(),
        DIRECTED_MIDPOINT_BITS
    );
    assert_eq!(
        natal.active_midpoints[0].abs_pos.to_bits(),
        NATAL_MIDPOINT_BITS
    );

    let expected = [
        (AstrologicalPoint::Sun, 120.0_f64, HouseName::FourthHouse),
        (AstrologicalPoint::Moon, 121.0, HouseName::FourthHouse),
        (AstrologicalPoint::Ascendant, 30.0, HouseName::FirstHouse),
        (AstrologicalPoint::MediumCoeli, 300.0, HouseName::TenthHouse),
        (
            AstrologicalPoint::Descendant,
            210.0,
            HouseName::SeventhHouse,
        ),
        (AstrologicalPoint::ImumCoeli, 120.0, HouseName::FourthHouse),
    ];
    assert_eq!(points.len(), expected.len());
    for (write, (field, longitude, house)) in points.iter().zip(expected) {
        let DirectedPointProjection {
            point,
            value,
            house_written,
        } = write;
        assert_eq!(*point, field);
        assert_eq!(subject.point(*point), Some(value));
        assert_eq!(value.abs_pos.to_bits(), longitude.to_bits());
        assert_eq!(value.speed, Some(-2.5));
        assert_eq!(value.retrograde, Some(true));
        assert!(*house_written);
        assert_eq!(value.house, Some(house));
    }
    assert_eq!(points[0].value.sign, Sign::Leo);
    assert_eq!(points[1].value.sign, Sign::Leo);
    assert_eq!(
        natal.sun.as_ref().unwrap().abs_pos.to_bits(),
        100.0_f64.to_bits()
    );
    assert_eq!(
        natal.moon.as_ref().unwrap().abs_pos.to_bits(),
        101.0_f64.to_bits()
    );
}
