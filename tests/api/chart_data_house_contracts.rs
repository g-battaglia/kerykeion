//! Direct contracts for public chart owners, assembly services and house projections.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

use kerykeion_core::KerykeionError;
use kerykeion_core::analysis::aspects::{
    ActiveAspectConfig, AspectDiagnostic, AspectRuntimeSettings,
};
use kerykeion_core::analysis::house_comparison::{
    HouseComparisonFactory, HouseComparisonPointInput, HouseComparisonPointSource,
    HouseComparisonRing, HouseComparisonSelectedPointInput, calculate_cusps_from_inputs,
    calculate_cusps_in_reciprocal_houses, calculate_points_from_inputs,
    calculate_points_in_reciprocal_houses, input_point_fields,
};
use kerykeion_core::analysis::relationship::{
    RelationshipScoreDescription, RelationshipScoreModelFields, RelationshipScoreSettings,
    ScoreVersion,
};
use kerykeion_core::foundation::enums::HouseName;
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::foundation::points::AstrologicalPoint::{Mars, Moon, Regulus, Sun};
use kerykeion_core::subjects::chart_data::{
    AnySubject, ChartData, ChartDataOptions, ChartDataServices, ChartSubjectRef, ChartType,
    CompositeInfo, DistributionMethod, DistributionPoints, calculate_dual_chart_data_for_binding,
    calculate_projected_distribution, calculate_single_chart_data_with_distribution_weights,
    calculate_synastry_quality_points, composite_wheel_subject, create_chart_data_for_binding,
    create_chart_data_with_distribution_weights, create_chart_data_with_models_and_diagnostics,
    is_terrestrial_perspective, prepare_projected_distribution_weights, subject_point_filter,
};
use kerykeion_core::techniques::returns::{ReturnSubject, ReturnType};
use serde_json::Value;

const FIRST: &str =
    include_str!("../../validation/references/reference-chartdata/first_subject.json");
const SECOND: &str =
    include_str!("../../validation/references/reference-chartdata/second_subject.json");

fn subjects() -> (Subject, Subject) {
    (
        serde_json::from_str(FIRST).unwrap(),
        serde_json::from_str(SECOND).unwrap(),
    )
}

fn conjunction(orb: f64) -> ActiveAspectConfig {
    ActiveAspectConfig {
        name: "conjunction".to_owned(),
        orb,
    }
}

#[test]
fn chart_subject_readers_borrow_nominal_models_and_keep_composite_metadata_separate() {
    let dated_raw: Value = serde_json::from_str(FIRST).unwrap();
    let midpoint_raw: Value = serde_json::from_str(include_str!(
        "../../validation/references/reference-composite-chartdata/midpoint_composite.json"
    ))
    .unwrap();
    let davison_raw: Value = serde_json::from_str(include_str!(
        "../../validation/references/reference-composite-chartdata/davison_composite.json"
    ))
    .unwrap();
    let return_raw: Value = serde_json::from_str(include_str!(
        "../../validation/references/reference-return-chartdata/solar_return_subject.json"
    ))
    .unwrap();
    let dated = AnySubject::from_model_document(&dated_raw, true).unwrap();
    let AnySubject::Dated(dated_model) = &dated else {
        panic!("dated subject");
    };
    let ChartSubjectRef::Dated(dated_borrow) = dated.as_ref() else {
        panic!("dated borrow");
    };
    assert!(std::ptr::eq(dated_model.as_ref(), dated_borrow));
    assert_eq!(dated_borrow.name, "ChartA");

    let midpoint = AnySubject::composite_from_model_document(&midpoint_raw).unwrap();
    assert_eq!(
        AnySubject::from_model_document(&midpoint_raw, true).unwrap(),
        midpoint
    );
    assert!(AnySubject::from_model_document(&midpoint_raw, false).is_err());
    let AnySubject::Composite(midpoint_model) = &midpoint else {
        panic!("midpoint model");
    };
    let ChartSubjectRef::Composite(midpoint_borrow) = midpoint.as_ref() else {
        panic!("midpoint borrow");
    };
    assert!(std::ptr::eq(midpoint_model.as_ref(), midpoint_borrow));
    assert_eq!(midpoint_model.first_subject.name, "ChartA");
    assert_eq!(midpoint_model.second_subject.name, "ChartB");
    assert!(midpoint_model.subject.city.is_none());
    assert_eq!(
        composite_wheel_subject(midpoint_model).unwrap_err(),
        KerykeionError::InvalidConfiguration(
            "Composite has no complete dated metadata; use its canonical chart subject".into()
        )
    );
    let AnySubject::Composite(davison) =
        AnySubject::composite_from_model_document(&davison_raw).unwrap()
    else {
        panic!("Davison model");
    };
    let wheel = composite_wheel_subject(&davison).unwrap();
    assert_eq!(wheel.name, davison.name);
    assert_eq!(
        (wheel.year, wheel.month, wheel.day, wheel.hour, wheel.minute),
        (1991, 3, 25, 11, 45)
    );
    assert_eq!(wheel.city, "Davison(Greenwich-Greenwich)");
    assert_eq!(
        wheel.iso_formatted_local_datetime,
        "1991-03-25T11:45:00+00:00"
    );
    assert_eq!(wheel.sun, davison.subject.sun);
    assert_eq!(wheel.first_house, davison.subject.first_house);

    let returned = AnySubject::return_from_model_document(&return_raw).unwrap();
    assert_eq!(
        AnySubject::from_model_document(&return_raw, true).unwrap(),
        returned
    );
    let AnySubject::Return(returned_model) = &returned else {
        panic!("return model");
    };
    let ChartSubjectRef::Return(returned_borrow) = returned.as_ref() else {
        panic!("return borrow");
    };
    assert!(std::ptr::eq(returned_model.as_ref(), returned_borrow));
    assert_eq!(returned_borrow.return_type, ReturnType::Solar);
    assert_eq!(returned_borrow.subject.name, "ReturnNatal Solar Return");
    let expected: ReturnSubject = serde_json::from_value(return_raw).unwrap();
    assert_eq!(*returned_borrow, expected);

    let mut info = CompositeInfo {
        first_subject: midpoint_model.first_subject.as_ref().clone(),
        second_subject: midpoint_model.second_subject.as_ref().clone(),
        is_diurnal: None,
    };
    let output = serde_json::to_value(&info).unwrap();
    assert_eq!(output["first_subject"]["name"], "ChartA");
    assert_eq!(
        output["first_subject"],
        serde_json::to_value(midpoint_model.first_subject.as_ref()).unwrap()
    );
    assert_eq!(output["second_subject"]["name"], "ChartB");
    assert!(output.get("is_diurnal").is_none());
    info.is_diurnal = Some(false);
    assert_eq!(serde_json::to_value(&info).unwrap()["is_diurnal"], false);
}

#[test]
fn chart_services_preserve_geometry_diagnostics_and_prepared_distribution_weights() {
    let (mut subject, _) = subjects();
    subject.active_points = vec![Sun, Moon];
    let sun = subject.sun.as_mut().unwrap();
    sun.abs_pos = 10.0;
    sun.sign_num = 0;
    sun.speed = None;
    let moon = subject.moon.as_mut().unwrap();
    moon.abs_pos = 80.0;
    moon.sign_num = 1;
    moon.speed = None;
    let mut settings = AspectRuntimeSettings::default();
    settings
        .celestial
        .iter_mut()
        .find(|p| p.name == "Sun")
        .unwrap()
        .id = 940;
    let captured = RefCell::new(Vec::new());
    let diagnostics = |record: AspectDiagnostic| {
        captured.borrow_mut().push(record.message);
        Ok(())
    };
    let points = RefCell::new(Vec::new());
    let geometry = |one, two| {
        points.borrow_mut().push((one, two));
        Ok(0.25)
    };
    let score = RelationshipScoreSettings::default();
    let services = ChartDataServices {
        aspects: &settings,
        geometry: &geometry,
        diagnostics: &diagnostics,
        score_aspects: &[],
        score_settings: &score,
    };
    let options = ChartDataOptions {
        active_aspects: Some(vec![conjunction(1.0)]),
        ..ChartDataOptions::default()
    };
    let ChartData::Single(normal) = create_chart_data_with_models_and_diagnostics(
        ChartType::Natal,
        (&subject).into(),
        None,
        &options,
        &services,
    )
    .unwrap() else {
        panic!("dated chart");
    };
    assert_eq!(normal.subject, subject);
    assert_eq!(points.take(), [(10.0, 80.0)]);
    assert_eq!(
        captured.take(),
        ["Calculating relevant aspects by filtering orbs..."]
    );
    assert_eq!(normal.aspects.len(), 1);
    assert_eq!(normal.aspects[0].p1, 940);
    assert_eq!(normal.aspects[0].orbit.to_bits(), 0.25_f64.to_bits());
    assert_eq!(
        [
            normal.element_distribution.fire,
            normal.element_distribution.earth
        ]
        .map(f64::to_bits),
        [2.0, 2.0].map(f64::to_bits)
    );

    let weights = prepare_projected_distribution_weights(
        DistributionMethod::Weighted,
        Some(&HashMap::from([("SUN".to_owned(), 3.25)])),
        Some(HashMap::from([("moon".to_owned(), 0.25)])),
    );
    let ChartData::Single(weighted) = create_chart_data_with_distribution_weights(
        ChartType::Natal,
        (&subject).into(),
        None,
        &options,
        &services,
        &weights,
    )
    .unwrap() else {
        panic!("weighted dated chart");
    };
    assert_eq!(
        [
            weighted.element_distribution.fire,
            weighted.element_distribution.earth
        ]
        .map(f64::to_bits),
        [3.25, 0.25].map(f64::to_bits)
    );
    assert_eq!(weighted.aspects, normal.aspects);
    let borrowed = calculate_single_chart_data_with_distribution_weights(
        ChartType::Natal,
        ChartSubjectRef::from(&subject).into(),
        None,
        &options,
        &services,
        &weights,
    )
    .unwrap();
    assert!(std::ptr::eq(borrowed.subject.dated().unwrap(), &subject));
    assert_eq!(borrowed.aspects, weighted.aspects);
    assert_eq!(borrowed.element_distribution, weighted.element_distribution);

    let stopped = KerykeionError::InvalidConfiguration("diagnostics stopped".into());
    let caught = |record: AspectDiagnostic| {
        assert_eq!(
            record.message,
            "Calculating relevant aspects by filtering orbs..."
        );
        Err(stopped.clone())
    };
    let abort = ChartDataServices {
        diagnostics: &caught,
        ..services
    };
    assert_eq!(
        create_chart_data_with_models_and_diagnostics(
            ChartType::Natal,
            (&subject).into(),
            None,
            &options,
            &abort,
        )
        .unwrap_err(),
        stopped
    );
}

#[test]
fn chart_binding_assembly_delivers_actual_v1_bands_and_borrowed_dual_owners() {
    let (mut first, _) = subjects();
    first.active_points = vec![Sun];
    first.sun.as_mut().unwrap().abs_pos = 0.0;
    first.sun.as_mut().unwrap().speed = None;
    let mut second = first.clone();
    second.name = "Second scoring owner".into();
    second.sun.as_mut().unwrap().abs_pos = 5.0;

    let options = ChartDataOptions {
        active_aspects: Some(Vec::new()),
        include_relationship_score: true,
        score_version: ScoreVersion::V1,
        ..ChartDataOptions::default()
    };
    let settings = AspectRuntimeSettings::default();
    let geometry = |one, two| Ok(kerykeion_core::analysis::aspects::difdeg2n(one, two));
    let diagnostics = |_: AspectDiagnostic| Ok(());
    let wide = [conjunction(6.0)];
    let narrow = [conjunction(1.0)];
    let scored = RelationshipScoreSettings {
        destiny_sign_points: 9,
        high_precision_orbit_threshold: 8.0,
        major_points_high_precision: 13,
        score_mapping: vec![("Medium".into(), f64::INFINITY)],
        ..RelationshipScoreSettings::default()
    };
    let invalid = RelationshipScoreSettings {
        score_mapping: vec![("fixture-only band".into(), f64::INFINITY)],
        ..scored.clone()
    };
    let weights = prepare_projected_distribution_weights(DistributionMethod::Weighted, None, None);
    let calls = Cell::new(0_u8);
    let stopped = KerykeionError::InvalidConfiguration("binding rejected selected band".into());
    let validate = |fields: &RelationshipScoreModelFields<'_>| {
        calls.set(calls.get() + 1);
        assert_eq!(fields.score_description, "fixture-only band");
        assert_eq!(fields.score_value(), 22);
        assert!(fields.is_destiny_sign());
        assert_eq!(fields.aspects().len(), 1);
        assert_eq!(fields.aspects()[0].aspect, "conjunction");
        Err(stopped.clone())
    };
    let services = ChartDataServices {
        aspects: &settings,
        geometry: &geometry,
        diagnostics: &diagnostics,
        score_aspects: &wide,
        score_settings: &scored,
    };
    let (first_ref, second_ref) = ((&first).into(), Some((&second).into()));
    let ChartData::Dual(owned) = create_chart_data_for_binding(
        ChartType::Synastry,
        first_ref,
        second_ref,
        &options,
        &services,
        &weights,
        &validate,
    )
    .unwrap() else {
        panic!("dated dual chart");
    };
    assert!(owned.aspects.is_empty());
    let score = owned.relationship_score.as_ref().unwrap();
    assert_eq!(score.score_value, 22);
    assert_eq!(
        score.score_description,
        RelationshipScoreDescription::Medium
    );
    assert_eq!(score.aspects[0].aspect, "conjunction");
    let borrowed = calculate_dual_chart_data_for_binding(
        ChartType::Synastry,
        first_ref,
        second_ref,
        &options,
        &services,
        &weights,
        &validate,
    )
    .unwrap();
    let ChartSubjectRef::Dated(first_owner) = borrowed.first_subject else {
        panic!("first borrow");
    };
    let ChartSubjectRef::Dated(second_owner) = borrowed.second_subject else {
        panic!("second borrow");
    };
    assert!(std::ptr::eq(first_owner, &first));
    assert!(std::ptr::eq(second_owner, &second));
    assert_eq!(borrowed.relationship_score.as_ref(), Some(score));
    assert_eq!(calls.get(), 0);

    let narrow = ChartDataServices {
        score_aspects: &narrow,
        ..services
    };
    let budget = calculate_dual_chart_data_for_binding(
        ChartType::Synastry,
        first_ref,
        second_ref,
        &options,
        &narrow,
        &weights,
        &validate,
    )
    .unwrap()
    .relationship_score
    .unwrap();
    assert_eq!(budget.score_value, 9);
    assert!(budget.aspects.is_empty());

    let bad = ChartDataServices {
        score_settings: &invalid,
        score_aspects: &wide,
        ..narrow
    };
    assert_eq!(
        create_chart_data_for_binding(
            ChartType::Synastry,
            first_ref,
            second_ref,
            &options,
            &bad,
            &weights,
            &validate,
        )
        .unwrap_err(),
        stopped
    );
    assert_eq!(
        calculate_dual_chart_data_for_binding(
            ChartType::Synastry,
            first_ref,
            second_ref,
            &options,
            &bad,
            &weights,
            &validate,
        )
        .unwrap_err(),
        stopped
    );
    assert_eq!(calls.get(), 2);
}

#[test]
fn projected_distribution_and_chart_filters_keep_selected_input_contracts() {
    let first = DistributionPoints {
        ordinary: vec![
            ("sun".into(), 0),
            ("sun".into(), 0),
            ("mercury".into(), 2),
            ("ignored".into(), 12),
        ],
        stars: vec![("Guide Star".into(), 1), ("Ignored Star".into(), -1)],
    };
    let second = DistributionPoints {
        ordinary: vec![("moon".into(), 0)],
        stars: vec![("Guide-Star".into(), 1)],
    };
    let supplied = HashMap::from([
        ("SUN".to_owned(), 3.25),
        ("GUIDE_STAR".to_owned(), 1.5),
        ("__DEFAULT__".to_owned(), 0.5),
    ]);
    let defaults = HashMap::from([("moon".to_owned(), 2.5)]);
    let totals = |second, percentages| {
        calculate_projected_distribution(
            &first,
            second,
            DistributionMethod::Weighted,
            Some(&supplied),
            Some(defaults.clone()),
            percentages,
            true,
        )
    };
    assert_eq!(
        totals(Some(&second), false),
        [
            ("cardinal".to_owned(), 9.0),
            ("fixed".to_owned(), 3.0),
            ("mutable".to_owned(), 0.5)
        ]
    );
    assert_eq!(
        totals(None, true),
        [
            ("cardinal".to_owned(), 6.5),
            ("fixed".to_owned(), 1.5),
            ("mutable".to_owned(), 0.5)
        ]
    );

    let (mut first, mut second) = subjects();
    first.sun.as_mut().unwrap().sign_num = 0;
    second.sun.as_mut().unwrap().sign_num = 1;
    let mut star = first.sun.as_ref().unwrap().clone();
    star.name = "Guide Star".into();
    star.sign_num = 2;
    first.fixed_stars = vec![star];
    let points = ["SUN".to_owned()];
    let calculate = |include_stars, as_percentages| {
        calculate_synastry_quality_points(
            &first,
            &second,
            &points,
            DistributionMethod::PureCount,
            None,
            include_stars,
            as_percentages,
        )
    };
    assert_eq!(
        calculate(true, false),
        HashMap::from([
            ("cardinal".to_owned(), 1.0),
            ("fixed".to_owned(), 1.0),
            ("mutable".to_owned(), 1.0)
        ])
    );
    assert_eq!(
        calculate(false, true),
        HashMap::from([
            ("cardinal".to_owned(), 50.0),
            ("fixed".to_owned(), 50.0),
            ("mutable".to_owned(), 0.0)
        ])
    );

    first.active_points = vec![Moon, Sun, Sun];
    assert_eq!(
        subject_point_filter(&first, None),
        Some(HashSet::from(["Moon".to_owned(), "Sun".to_owned()]))
    );
    assert_eq!(
        subject_point_filter(&first, Some(&["Sun".into(), "sun".into(), "Mars".into()])),
        Some(HashSet::from(["Sun".to_owned()]))
    );
    assert_eq!(
        subject_point_filter(&first, Some(&[])),
        Some(HashSet::new())
    );
    assert!(is_terrestrial_perspective(None, &[]));
    let allowed = ["Apparent Geocentric".to_owned()];
    assert!(is_terrestrial_perspective(
        Some("Apparent Geocentric"),
        &allowed
    ));
    assert!(!is_terrestrial_perspective(
        Some("apparent geocentric"),
        &allowed
    ));
    assert!(!is_terrestrial_perspective(Some("Heliocentric"), &allowed));
}

fn house_point(name: &str, longitude: f64, position: f64) -> HouseComparisonPointInput {
    HouseComparisonPointInput {
        name: name.into(),
        abs_pos: longitude,
        position,
        sign: "fixture sign".into(),
    }
}

#[test]
fn compact_house_sources_retain_order_membership_labels_and_ring_errors() {
    let owner = [
        15.0, 45.0, 75.0, 105.0, 135.0, 165.0, 195.0, 225.0, 255.0, 285.0, 315.0, 345.0,
    ];
    let target = [
        0.0, 30.0, 60.0, 90.0, 120.0, 150.0, 180.0, 210.0, 240.0, 270.0, 300.0, 330.0,
    ];
    let tracking = [Moon, Sun, Moon, Mars, Regulus];
    let wanted = [Sun, Moon, Mars, Regulus, Moon];
    assert_eq!(input_point_fields(&tracking, &wanted), [Moon, Sun, Mars]);
    let points = [
        (
            Sun,
            HouseComparisonSelectedPointInput {
                point: house_point("Sun retained label", 45.0, 1.25),
                house: Some(HouseName::SeventhHouse),
            },
        ),
        (
            Moon,
            HouseComparisonSelectedPointInput {
                point: house_point("Moon retained label", 10.0, 7.5),
                house: None,
            },
        ),
    ];
    let source = HouseComparisonPointSource {
        name: "Original point owner",
        active_points: &tracking,
        points: &points,
        house_longitudes: &owner,
    };
    let ring = HouseComparisonRing {
        name: "Original target owner",
        longitudes: &target,
    };
    let projected = calculate_points_from_inputs(source, ring, &wanted).unwrap();
    assert_eq!(
        projected
            .iter()
            .map(|p| (
                p.point_name.as_str(),
                p.point_degree.to_bits(),
                p.point_owner_house_number,
                p.projected_house_number
            ))
            .collect::<Vec<_>>(),
        [
            ("Moon retained label", 7.5_f64.to_bits(), Some(12), 1),
            ("Sun retained label", 1.25_f64.to_bits(), Some(7), 2),
            ("Moon retained label", 7.5_f64.to_bits(), Some(12), 1),
        ]
    );
    assert!(projected.iter().all(|p| {
        p.point_owner_name == "Original point owner"
            && p.projected_house_owner_name == "Original target owner"
            && p.point_sign == "fixture sign"
    }));
    let short_owner = HouseComparisonPointSource {
        house_longitudes: &owner[..11],
        ..source
    };
    assert!(calculate_points_from_inputs(short_owner, ring, &[Sun]).is_ok());
    let short = KerykeionError::InvalidConfiguration(
        "house cusp collection must contain at least twelve values".into(),
    );
    assert_eq!(
        calculate_points_from_inputs(short_owner, ring, &[Moon]).unwrap_err(),
        short
    );
    let equal = [0.0; 12];
    let degenerate = HouseComparisonRing {
        longitudes: &equal,
        ..ring
    };
    assert!(matches!(
        calculate_points_from_inputs(source, degenerate, &[Sun]),
        Err(KerykeionError::BackendFailure(_))
    ));
    let cusps = [
        house_point("Skipped", 15.0, 15.0),
        house_point("Retained", 0.0, 0.0),
    ];
    let projected = calculate_cusps_from_inputs("Original cusp owner", &cusps, degenerate).unwrap();
    assert_eq!(projected.len(), 1);
    assert_eq!(projected[0].point_name, "Retained");
    assert_eq!(projected[0].point_owner_house_number, Some(2));
    assert_eq!(
        projected[0].point_owner_house_name.as_deref(),
        Some("Retained")
    );
    assert_eq!(projected[0].point_owner_name, "Original cusp owner");
    assert_eq!(projected[0].projected_house_number, 1);
    assert_eq!(
        calculate_cusps_from_inputs(
            "Original cusp owner",
            &cusps,
            HouseComparisonRing {
                longitudes: &target[..11],
                ..ring
            },
        )
        .unwrap_err(),
        short
    );
}

#[test]
fn reciprocal_house_functions_share_factory_projection_and_owned_selection() {
    let (mut first, second) = subjects();
    first.active_points = vec![Moon, Sun, Moon];
    let mut selection = vec![Sun, Moon, Sun];
    let factory = HouseComparisonFactory::new(&first, &second, Some(selection.clone())).unwrap();
    selection.clear();
    assert_eq!(factory.active_points(), [Sun, Moon, Sun]);
    let result = factory.get_house_comparison().unwrap();
    let observed =
        calculate_points_in_reciprocal_houses(&first, &second, factory.active_points()).unwrap();
    assert_eq!(observed, result.first_points_in_second_houses);
    assert_eq!(
        observed
            .iter()
            .map(|p| p.point_name.as_str())
            .collect::<Vec<_>>(),
        ["Moon", "Sun", "Moon"],
    );
    let cusps = calculate_cusps_in_reciprocal_houses(&first, &second).unwrap();
    assert_eq!(cusps, result.first_cusps_in_second_houses);
    assert_eq!(cusps.len(), 12);
    assert_eq!(cusps[11].point_owner_house_number, Some(12));
    assert_eq!(
        cusps[11].point_owner_house_name.as_deref(),
        Some("Twelfth_House")
    );
    assert_eq!(cusps[11].projected_house_owner_name, second.name);
}
