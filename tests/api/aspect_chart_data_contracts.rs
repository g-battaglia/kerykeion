//! Public aspect runtime options and stored chart data projections.

use std::{cell::RefCell, collections::HashMap};

use kerykeion_core::KerykeionError;
use kerykeion_core::analysis::aspects::{
    ActiveAspectConfig, Aspect, AspectDiagnostic, AspectFrame, AspectMovement, AspectOptions,
    AspectPointField, AspectPointInput, AspectRuntimeSettings, AspectSubjectInput,
    OrbAdjustmentStrategy, PointOrbAdjustment, calculate_aspect_movement_with_geometry,
    calculate_aspect_movement_with_geometry_labels, difdeg2n, dual_chart_aspects,
    dual_chart_aspects_from_inputs, natal_aspects, single_chart_aspects,
    single_chart_aspects_from_input, synastry_aspects,
};
use kerykeion_core::analysis::house_comparison::HouseComparison;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::json::Value as RawValue;
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::foundation::points::AstrologicalPoint::{Ascendant, Moon, Sun};
use kerykeion_core::foundation::systems::Perspective;
use kerykeion_core::subjects::chart_data::{
    Angularity, AnySubject, ChartData, ChartDataOptions, ChartType, DistributionMethod, Stellium,
    StoredChartDocument, create_natal_chart_data,
};
use serde_json::{Value, json};

fn conjunction() -> Vec<ActiveAspectConfig> {
    vec![ActiveAspectConfig {
        name: "conjunction".to_owned(),
        orb: 1.0,
    }]
}

fn point(name: &str, longitude: f64, speed: f64) -> AspectPointInput {
    AspectPointInput {
        name: name.into(),
        abs_pos: longitude,
        speed: Some(speed),
        declination: None,
    }
}

fn aspect_input(name: &str, moon_longitude: f64) -> AspectSubjectInput {
    AspectSubjectInput {
        name: name.into(),
        active_points: vec![Sun, Moon],
        points: vec![
            (AspectPointField::Point(Sun), point("Sun", 0.0, 1.0)),
            (
                AspectPointField::Point(Moon),
                point("Moon", moon_longitude, 0.0),
            ),
        ],
        fixed_stars: Vec::new(),
        frame: AspectFrame {
            zodiac_type: ZodiacType::Tropical,
            perspective_type: Perspective::ApparentGeocentric,
            sidereal_mode: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
        },
    }
}

fn pair_adjustments() -> HashMap<String, PointOrbAdjustment> {
    HashMap::from([
        ("Sun".to_owned(), PointOrbAdjustment::Scalar(0.75)),
        ("Moon".to_owned(), PointOrbAdjustment::Scalar(0.75)),
    ])
}

#[test]
fn aspect_runtime_settings_apply_artifacts_axes_and_captured_strategy() {
    let input = aspect_input("First input", 2.25);
    let mut settings = AspectRuntimeSettings {
        artifacts: vec![("Moon".into(), "Sun".into())],
        axes: vec!["Sun".into(), "Moon".into()],
        ..AspectRuntimeSettings::default()
    };
    let options = AspectOptions {
        active_aspects: Some(conjunction()),
        point_orb_adjustments: Some(pair_adjustments()),
        orb_strategy: OrbAdjustmentStrategy::Sum,
        ..AspectOptions::default()
    };
    let calls = RefCell::new(Vec::new());
    let geometry = |one, two| {
        calls.borrow_mut().push((one, two));
        Ok(difdeg2n(one, two))
    };
    let blocked =
        single_chart_aspects_from_input(&input, &options, &settings, &geometry, None).unwrap();
    assert!(blocked.aspects.is_empty());
    assert!(calls.borrow().is_empty());

    settings.artifacts.clear();
    let admitted =
        single_chart_aspects_from_input(&input, &options, &settings, &geometry, None).unwrap();
    assert_eq!(admitted.aspects.len(), 1);
    assert_eq!(admitted.aspects[0].aspect, "conjunction");
    assert_eq!(admitted.aspects[0].orbit.to_bits(), 2.25_f64.to_bits());
    assert_eq!(admitted.aspects[0].aspect_movement, AspectMovement::Static);
    assert_eq!(calls.take(), [(0.0, 2.25)]);

    settings.axes.clear();
    let moving =
        single_chart_aspects_from_input(&input, &options, &settings, &geometry, None).unwrap();
    assert_eq!(moving.aspects.len(), 1);
    assert_eq!(moving.aspects[0].aspect_movement, AspectMovement::Applying);
    assert_eq!(calls.take(), [(0.0, 2.25), (0.0, 2.25), (0.001, 2.25)]);

    let maximum_options = AspectOptions {
        orb_strategy: OrbAdjustmentStrategy::MaxExplicit,
        ..options.clone()
    };
    let maximum =
        single_chart_aspects_from_input(&input, &maximum_options, &settings, &geometry, None)
            .unwrap();
    assert!(maximum.aspects.is_empty());
    let summed = single_chart_aspects_from_input(
        &input,
        &AspectOptions {
            orb_strategy: OrbAdjustmentStrategy::Sum,
            ..options.clone()
        },
        &settings,
        &geometry,
        None,
    )
    .unwrap();
    assert_eq!(summed.aspects.len(), 1);
    let unadjusted = single_chart_aspects_from_input(
        &input,
        &AspectOptions {
            orb_strategy: OrbAdjustmentStrategy::Sum,
            point_orb_adjustments: None,
            ..options
        },
        &settings,
        &geometry,
        None,
    )
    .unwrap();
    assert!(unadjusted.aspects.is_empty());
}

#[test]
fn aspect_runtime_orb_validation_uses_captured_point_order_before_geometry() {
    let input = aspect_input("First input", 0.5);
    let options = AspectOptions {
        point_orb_adjustments: Some(HashMap::from([
            (
                "Moon".to_owned(),
                PointOrbAdjustment::OrderedPerAspect(vec![("unknown".to_owned(), 0.5)]),
            ),
            ("Sun".to_owned(), PointOrbAdjustment::Scalar(f64::INFINITY)),
            (
                "Mars".to_owned(),
                PointOrbAdjustment::Scalar(f64::NEG_INFINITY),
            ),
        ])),
        ..AspectOptions::default()
    };
    let geometry = |_, _| panic!("orb entries must be checked before geometry");
    for (order, first_invalid, printed_value) in [
        (["Moon", "Mars", "Sun"], "Mars", "-inf"),
        (["Moon", "Sun", "Mars"], "Sun", "inf"),
    ] {
        let settings = AspectRuntimeSettings {
            orb_point_order: Some(order.map(str::to_owned).to_vec()),
            ..AspectRuntimeSettings::default()
        };
        let warnings = RefCell::new(Vec::new());
        let error = single_chart_aspects_from_input(
            &input,
            &options,
            &settings,
            &geometry,
            Some(&|record: AspectDiagnostic| {
                warnings.borrow_mut().push(record.message);
                Ok(())
            }),
        )
        .unwrap_err();
        assert_eq!(
            error.kind(),
            kerykeion_core::foundation::error::ErrorKind::InvalidValue
        );
        assert_eq!(
            error.to_string(),
            format!(
                "point_orb_adjustments['{first_invalid}'] must be a finite number, got {printed_value}."
            )
        );
        assert_eq!(
            warnings.into_inner(),
            [
                "point_orb_adjustments['Moon'] has an unrecognized aspect name 'unknown'; it will never match a computed aspect. Check for a typo."
            ]
        );
    }
}

#[test]
fn aspect_input_star_selection_and_results_retain_actual_subject_owners() {
    let mut first = aspect_input("First input", 0.25);
    first.fixed_stars = vec![
        point("Guide Star", 45.0, 0.0),
        point("Guide Star", 0.5, 0.0),
    ];
    let second = aspect_input("Second input", 45.0);
    let options = AspectOptions {
        active_points: Some(vec!["Sun".to_owned()]),
        active_aspects: Some(conjunction()),
        ..AspectOptions::default()
    };
    let settings = AspectRuntimeSettings::default();
    let geometry = |one, two| Ok(difdeg2n(one, two));
    let single =
        single_chart_aspects_from_input(&first, &options, &settings, &geometry, None).unwrap();
    assert!(std::ptr::eq(single.subject, &first));
    assert_eq!(single.active_points, ["Sun", "Guide Star"]);
    assert_eq!(single.aspects.len(), 2);
    for aspect in &single.aspects {
        assert_eq!(
            (aspect.p1_name.as_str(), aspect.p2_name.as_str()),
            ("Sun", "Guide Star")
        );
        assert_eq!(aspect.p2_abs_pos.to_bits(), 0.5_f64.to_bits());
    }
    let dual = dual_chart_aspects_from_inputs(
        &first,
        &second,
        &options,
        kerykeion_core::analysis::aspects::FixedAspectSubjects {
            first: false,
            second: false,
        },
        &settings,
        &geometry,
        None,
    )
    .unwrap();
    assert!(std::ptr::eq(dual.first_subject, &first));
    assert!(std::ptr::eq(dual.second_subject, &second));
    assert_eq!(dual.active_points, ["Sun", "Guide Star"]);
    assert_eq!(dual.aspects.len(), 2);
    assert!(
        dual.aspects.iter().all(|aspect| {
            aspect.p1_owner == "First input" && aspect.p2_owner == "Second input"
        })
    );
}

fn chart_subject() -> Subject {
    serde_json::from_str(include_str!(
        "../../validation/references/reference-chartdata/first_subject.json"
    ))
    .unwrap()
}

#[test]
fn aspect_compatibility_aliases_keep_owner_pair_order_and_error_contracts() {
    let first = chart_subject();
    let second: Subject = serde_json::from_str(include_str!(
        "../../validation/references/reference-chartdata/second_subject.json"
    ))
    .unwrap();
    let options = AspectOptions {
        active_points: Some(["Sun", "Moon", "Mars", "Venus"].map(str::to_owned).to_vec()),
        axis_orb_limit: Some(0.5),
        ..AspectOptions::default()
    };
    let points = options.active_points.as_deref();
    let alias = natal_aspects(&first, points, None, options.axis_orb_limit).unwrap();
    let expected = single_chart_aspects(&first, &options).unwrap();
    assert_eq!(alias.subject, first);
    assert_eq!(alias, expected);
    let alias = synastry_aspects(&first, &second, points, None, options.axis_orb_limit).unwrap();
    let expected = dual_chart_aspects(&first, &second, &options, false, false).unwrap();
    assert_eq!(alias.first_subject, first);
    assert_eq!(alias.second_subject, second);
    assert_eq!(alias, expected);
    assert!(!alias.aspects.is_empty());
    assert_eq!(
        natal_aspects(&first, points, None, Some(0.0)).unwrap_err(),
        KerykeionError::InvalidConfiguration(
            "axis_orb_limit must be a positive number when provided".into()
        )
    );
    let other_frame = Subject {
        zodiac_type: ZodiacType::Sidereal,
        ..second
    };
    assert_eq!(
        synastry_aspects(&first, &other_frame, points, None, Some(0.5)).unwrap_err(),
        dual_chart_aspects(&first, &other_frame, &options, false, false).unwrap_err()
    );
}

#[test]
fn movement_geometry_preserves_samples_callback_failure_and_original_labels() {
    let calls = RefCell::new(Vec::new());
    let geometry = |one, two| {
        calls.borrow_mut().push((one, two));
        Ok(difdeg2n(one, two))
    };
    assert_eq!(
        calculate_aspect_movement_with_geometry(10.0, 12.0, 0.0, Some(2.0), Some(1.0), &geometry)
            .unwrap(),
        AspectMovement::Applying
    );
    assert_eq!(calls.take(), [(10.0, 12.0), (10.002, 12.001)]);
    assert_eq!(
        calculate_aspect_movement_with_geometry_labels(
            10.0,
            12.0,
            0.0,
            Some(2.0),
            Some(1.0),
            ["10", "12", "0"],
            &geometry,
        )
        .unwrap(),
        AspectMovement::Applying
    );
    assert_eq!(calls.take(), [(10.0, 12.0), (10.002, 12.001)]);
    for (first, angle, diagnostic) in [
        (
            -1.0,
            0.0,
            "Positions must be in range [0, 360). Got p1=raw-one, p2=raw-two",
        ),
        (
            10.0,
            -1.0,
            "Aspect degrees must be non-negative. Got raw-angle",
        ),
    ] {
        let error = calculate_aspect_movement_with_geometry_labels(
            first,
            12.0,
            angle,
            Some(2.0),
            Some(1.0),
            ["raw-one", "raw-two", "raw-angle"],
            &geometry,
        )
        .unwrap_err();
        assert_eq!(
            error.kind(),
            kerykeion_core::foundation::error::ErrorKind::InvalidValue
        );
        assert_eq!(error.to_string(), diagnostic);
        assert!(calls.borrow().is_empty());
    }
    let error = KerykeionError::InvalidConfiguration("geometry interrupted".into());
    let failed = |one, two| {
        calls.borrow_mut().push((one, two));
        Err(error.clone())
    };
    assert_eq!(
        calculate_aspect_movement_with_geometry(10.0, 12.0, 0.0, Some(2.0), Some(1.0), &failed)
            .unwrap_err(),
        error
    );
    assert_eq!(calls.into_inner(), [(10.0, 12.0)]);
}

#[test]
fn chart_options_shape_selected_pairs_axis_filter_orbs_and_distribution() {
    let mut subject = chart_subject();
    subject.active_points = vec![Sun, Moon, Ascendant];
    subject.fixed_stars.clear();
    let sun = subject.sun.as_mut().unwrap();
    sun.abs_pos = 0.0;
    sun.sign_num = 0;
    let moon = subject.moon.as_mut().unwrap();
    moon.abs_pos = 2.25;
    moon.sign_num = 1;
    subject.ascendant.as_mut().unwrap().abs_pos = 0.5;
    let options = ChartDataOptions {
        active_points: Some(
            ["Moon", "Sun", "Ascendant", "Venus"]
                .map(str::to_owned)
                .to_vec(),
        ),
        active_aspects: Some(conjunction()),
        point_orb_adjustments: Some(pair_adjustments()),
        orb_strategy: OrbAdjustmentStrategy::Sum,
        distribution_method: DistributionMethod::PureCount,
        ..ChartDataOptions::default()
    };
    let natal = |options: &ChartDataOptions| {
        let ChartData::Single(value) = create_natal_chart_data(&subject, options).unwrap() else {
            panic!("expected a single chart");
        };
        value
    };
    let complete = natal(&options);
    assert_eq!(complete.active_points, ["Sun", "Moon", "Ascendant"]);
    assert_eq!(complete.active_aspects, conjunction());
    assert_eq!(complete.aspects.len(), 3);
    let narrowed = ChartDataOptions {
        axis_orb_limit: Some(0.5),
        ..options.clone()
    };
    let filtered = natal(&narrowed);
    assert_eq!(filtered.aspects.len(), 1);
    assert_eq!(
        (
            filtered.aspects[0].p1_name.as_str(),
            filtered.aspects[0].p2_name.as_str()
        ),
        ("Sun", "Moon")
    );
    assert_eq!(filtered.aspects[0].orbit.to_bits(), 2.25_f64.to_bits());
    let no_widening = ChartDataOptions {
        point_orb_adjustments: Some(HashMap::new()),
        ..narrowed.clone()
    };
    assert!(natal(&no_widening).aspects.is_empty());
    let maximum = ChartDataOptions {
        orb_strategy: OrbAdjustmentStrategy::MaxExplicit,
        ..narrowed
    };
    assert!(natal(&maximum).aspects.is_empty());

    let distribution = ChartDataOptions {
        active_points: Some(["Moon", "Sun"].map(str::to_owned).to_vec()),
        active_aspects: Some(Vec::new()),
        ..options
    };
    let counted = natal(&distribution);
    assert!(counted.aspects.is_empty());
    assert!(counted.active_aspects.is_empty());
    assert_eq!(counted.active_points, ["Sun", "Moon"]);
    let elements = |data: &kerykeion_core::subjects::chart_data::ElementDistribution| {
        [data.fire, data.earth, data.air, data.water].map(f64::to_bits)
    };
    assert_eq!(
        elements(&counted.element_distribution),
        [1.0, 1.0, 0.0, 0.0].map(f64::to_bits)
    );
    let weighted = ChartDataOptions {
        distribution_method: DistributionMethod::Weighted,
        ..distribution
    };
    assert_eq!(
        elements(&natal(&weighted).element_distribution),
        [2.0, 2.0, 0.0, 0.0].map(f64::to_bits)
    );
    let custom = ChartDataOptions {
        custom_weights: Some(HashMap::from([("SUN".to_owned(), 3.5)])),
        ..weighted
    };
    assert_eq!(
        elements(&natal(&custom).element_distribution),
        [3.5, 2.0, 0.0, 0.0].map(f64::to_bits)
    );
}

#[test]
fn chart_distribution_method_retains_source_literals_and_factory_fallback() {
    assert_eq!(DistributionMethod::Weighted.as_str(), "weighted");
    assert_eq!(DistributionMethod::PureCount.as_str(), "pure_count");
    assert_eq!(
        DistributionMethod::from_factory_input("weighted"),
        DistributionMethod::Weighted
    );
    for spelling in ["pure_count", "Weighted", "", "other"] {
        assert_eq!(
            DistributionMethod::from_factory_input(spelling),
            DistributionMethod::PureCount
        );
    }
}

fn replace_raw_field(record: &mut RawValue, name: &str, replacement: RawValue) {
    let RawValue::Object(fields) = record else {
        panic!("expected an object for {name}");
    };
    fields.iter_mut().find(|(key, _)| key == name).unwrap().1 = replacement;
}

fn raw_field<'a>(record: &'a RawValue, name: &str) -> &'a RawValue {
    let RawValue::Object(fields) = record else {
        panic!("expected an object for {name}");
    };
    &fields.iter().find(|(key, _)| key == name).unwrap().1
}

#[test]
fn stored_chart_reads_exact_nominal_owners_and_supplied_operands() {
    for (model, fixture, kind, single) in [
        (
            "SingleChartDataModel",
            include_str!("../../validation/references/reference-chartdata/natal.json"),
            ChartType::Natal,
            true,
        ),
        (
            "DualChartDataModel",
            include_str!("../../validation/references/reference-chartdata/transit.json"),
            ChartType::Transit,
            false,
        ),
    ] {
        let input: Value = serde_json::from_str(fixture).unwrap();
        let mut raw = RawValue::from_value(input.clone());
        let percentage = 9_007_199_254_740_993_i64;
        let huge = RawValue::Integer(percentage.into());
        let admitted = RawValue::from_value(json!(percentage));
        let mut elements = RawValue::from_value(input["element_distribution"].clone());
        replace_raw_field(&mut elements, "fire_percentage", admitted.clone());
        replace_raw_field(&mut elements, "fire", RawValue::from_value(json!(1.25)));
        replace_raw_field(&mut raw, "element_distribution", elements);
        let mut qualities = RawValue::from_value(input["quality_distribution"].clone());
        replace_raw_field(&mut qualities, "fixed_percentage", admitted.clone());
        replace_raw_field(&mut qualities, "fixed", RawValue::from_value(json!(3.5)));
        replace_raw_field(&mut raw, "quality_distribution", qualities);

        let mut rejected = raw.clone();
        let mut rejected_elements = raw_field(&raw, "element_distribution").clone();
        replace_raw_field(
            &mut rejected_elements,
            "fire_percentage",
            RawValue::Integer("184467440737095516160002".parse().unwrap()),
        );
        replace_raw_field(&mut rejected, "element_distribution", rejected_elements);
        assert_eq!(
            StoredChartDocument::from_model_document(model, &rejected).unwrap_err(),
            KerykeionError::InvalidConfiguration(
                "native JSON projection exceeds exact i64/u64 integer capacity".into()
            ),
        );

        let stored = StoredChartDocument::from_model_document(model, &raw).unwrap();
        assert_eq!(stored.chart_type(), kind);
        assert_eq!(stored.is_single(), single);
        let first_key = if single { "subject" } else { "first_subject" };
        let AnySubject::Dated(first) = stored.first_subject() else {
            panic!("expected the pinned dated primary");
        };
        let expected: Subject = serde_json::from_value(input[first_key].clone()).unwrap();
        assert_eq!(**first, expected);
        let expected: Vec<Aspect> = serde_json::from_value(input["aspects"].clone()).unwrap();
        assert!(!expected.is_empty());
        assert_eq!(stored.aspects(), expected);
        let expected: Vec<String> = serde_json::from_value(input["active_points"].clone()).unwrap();
        assert_eq!(stored.active_points(), expected);
        let expected: Vec<ActiveAspectConfig> =
            serde_json::from_value(input["active_aspects"].clone()).unwrap();
        assert_eq!(stored.active_aspects(), expected);

        for (got, expected) in [
            (stored.elements(), raw_field(&raw, "element_distribution")),
            (stored.qualities(), raw_field(&raw, "quality_distribution")),
        ] {
            let RawValue::Object(fields) = expected else {
                panic!("distribution fields");
            };
            for (key, value) in fields {
                if key.ends_with("_percentage")
                    && let RawValue::Number(number) = value
                {
                    let expected = RawValue::Integer(number.as_i64().unwrap().into());
                    assert_eq!(raw_field(got, key), &expected, "{model} {key}");
                } else {
                    assert_eq!(raw_field(got, key), value, "{model} {key}");
                }
            }
        }
        assert_eq!(raw_field(stored.elements(), "fire_percentage"), &huge);
        assert_eq!(raw_field(stored.qualities(), "fixed_percentage"), &huge);
        let array = |k: &str, fields: &[&str]| {
            fields
                .iter()
                .map(|field| input[k][field].as_f64().unwrap().to_bits())
                .collect::<Vec<_>>()
        };
        let mut element_totals = array("element_distribution", &["fire", "earth", "air", "water"]);
        element_totals[0] = 1.25_f64.to_bits();
        let mut quality_totals = array("quality_distribution", &["cardinal", "fixed", "mutable"]);
        quality_totals[1] = 3.5_f64.to_bits();
        assert_eq!(
            stored.element_totals().map(f64::to_bits).as_slice(),
            element_totals
        );
        assert_eq!(
            stored.quality_totals().map(f64::to_bits).as_slice(),
            quality_totals
        );
        let angularities = if single {
            "angularities"
        } else {
            "first_subject_angularities"
        };
        let stelliums = if single {
            "stelliums"
        } else {
            "first_subject_stelliums"
        };
        let expected: Vec<Angularity> =
            serde_json::from_value(input[angularities].clone()).unwrap();
        assert!(!expected.is_empty());
        assert_eq!(stored.first_angularities(), expected);
        let expected: Vec<Stellium> = serde_json::from_value(input[stelliums].clone()).unwrap();
        assert!(!expected.is_empty());
        assert_eq!(stored.first_stelliums(), expected);
        if single {
            assert!(stored.second_subject().is_none());
            assert!(stored.second_angularities().is_empty());
            assert!(stored.second_stelliums().is_empty());
            assert!(stored.house_comparison().is_none());
        } else {
            let Some(AnySubject::Dated(second)) = stored.second_subject() else {
                panic!("expected the pinned dated secondary");
            };
            let expected: Subject =
                serde_json::from_value(input["second_subject"].clone()).unwrap();
            assert_eq!(**second, expected);
            let expected: Vec<Angularity> =
                serde_json::from_value(input["second_subject_angularities"].clone()).unwrap();
            assert!(!expected.is_empty());
            assert_eq!(stored.second_angularities(), expected);
            let expected: Vec<Stellium> =
                serde_json::from_value(input["second_subject_stelliums"].clone()).unwrap();
            assert!(!expected.is_empty());
            assert_eq!(stored.second_stelliums(), expected);
            let expected: HouseComparison =
                serde_json::from_value(input["house_comparison"].clone()).unwrap();
            assert_eq!(stored.house_comparison(), Some(&expected));
        }
    }
}
