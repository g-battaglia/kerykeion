use super::{input, support::SyntheticBackend};
use kerykeion_core::analysis::aspects::{
    ActiveAspectConfig, Aspect, AspectDiagnostic, AspectDiagnosticArguments, AspectDiagnosticLevel,
    AspectRuntimeSettings, AspectSetting,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::Perspective;
use kerykeion_core::foundation::utilities::DegreeInput;
use kerykeion_core::rendering::aspect_grids::{
    AspectGridLayout, AspectListError, GridPlanet, SuppliedAspectListLayout, SuppliedAspectSetting,
    SuppliedGridAspect, SuppliedGridPlanet, draw_supplied_aspect_grid,
    draw_supplied_transit_aspect_list,
};
use kerykeion_core::rendering::charts::ModernAspectValue;
use kerykeion_core::subjects::subject::create_subject;
use kerykeion_core::techniques::transits::{
    TransitLogLevel, TransitRefiner, TransitRuntime, TransitsFactory, TransitsRequest,
    validate_axis_scalar,
};
use kerykeion_core::{KerykeionError, Subject};
use serde_json::Value;
use std::cell::{Cell, RefCell};

const FIRST: &str = "2000-01-01T00:00:00+00:00";
const CENTER: &str = "2000-01-01T01:00:00+00:00";
const LAST: &str = "2000-01-01T02:00:00+00:00";

fn cases() -> Vec<Value> {
    serde_json::from_str(include_str!(
        "../../validation/references/reference-grids/grids.json"
    ))
    .unwrap()
}

#[test]
fn active_grid_row_uses_subject_name_public_id_and_active_default() {
    let subject = create_subject(&SyntheticBackend::default(), &input()).unwrap();
    let mut point = subject.moon.unwrap();
    assert_eq!(
        GridPlanet::active(&point),
        GridPlanet {
            name: "Moon".into(),
            id: 1,
            is_active: true,
            glyph_id: None,
        },
    );
    point.name = "custom point".into();
    assert_eq!(
        GridPlanet::active(&point),
        GridPlanet {
            name: point.name,
            id: 0,
            is_active: true,
            glyph_id: None,
        },
    );
}

#[test]
fn supplied_grid_keeps_signed_endpoint_identity_filtering_and_reference_bytes() {
    let mut matched = 0;
    for case in cases() {
        let Some(kind @ ("tri" | "transit")) = case["kind"].as_str() else {
            continue;
        };
        matched += 1;
        let planets: Vec<SuppliedGridPlanet> =
            serde_json::from_value(case["planets"].clone()).unwrap();
        let aspects: Vec<SuppliedGridAspect> =
            serde_json::from_value(case["aspects"].clone()).unwrap();
        let settings = case["settings"].as_array().map(|rows| {
            rows.iter()
                .map(|row| row["name"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        });
        let x = case["x"].as_i64().unwrap();
        let y = case["y"].as_i64().unwrap();
        let layout = if kind == "transit" {
            AspectGridLayout::Rectangular {
                x,
                y,
                cell_size: case["box"].as_i64().unwrap_or(14),
            }
        } else {
            AspectGridLayout::Triangular { x, y }
        };
        let svg =
            draw_supplied_aspect_grid("#000000", &planets, &aspects, layout, settings.as_deref());
        assert_eq!(svg, case["expected"].as_str().unwrap(), "{}", case["name"]);
    }
    assert_eq!(matched, 7);

    let left = 9_007_199_254_740_992;
    let right = left + 1;
    let planets = [
        SuppliedGridPlanet {
            name: "Sun".into(),
            id: left,
            is_active: true,
            glyph_id: Some(String::new()),
        },
        SuppliedGridPlanet {
            name: "Moon".into(),
            id: right,
            is_active: true,
            glyph_id: Some("caller-moon".into()),
        },
        SuppliedGridPlanet {
            name: "Mercury".into(),
            id: i64::MIN,
            is_active: false,
            glyph_id: Some("inactive".into()),
        },
    ];
    let aspects = [
        SuppliedGridAspect {
            p1: left,
            p2: right,
            aspect_degrees: -7,
            aspect: Some("keep".into()),
        },
        SuppliedGridAspect {
            p1: right,
            p2: left,
            aspect_degrees: 222,
            aspect: Some("keep".into()),
        },
        SuppliedGridAspect {
            p1: left,
            p2: right,
            aspect_degrees: 333,
            aspect: None,
        },
        SuppliedGridAspect {
            p1: left,
            p2: left,
            aspect_degrees: 444,
            aspect: None,
        },
        SuppliedGridAspect {
            p1: right,
            p2: i64::MIN,
            aspect_degrees: 555,
            aspect: Some("keep".into()),
        },
    ];
    let filter = ["keep".to_owned()];
    let triangular = draw_supplied_aspect_grid(
        "red",
        &planets,
        &aspects,
        AspectGridLayout::Triangular { x: -3, y: -5 },
        Some(&filter),
    );
    assert_eq!(triangular.matches("kr:node=\"AspectsGridRect\"").count(), 3);
    assert!(
        triangular.starts_with("<rect kr:node=\"AspectsGridRect\" x=\"-3\" y=\"-5\" width=\"14\"")
    );
    assert!(triangular.find("#caller-moon").unwrap() < triangular.find("#Sun").unwrap());
    assert!(triangular.find("#orb-7").unwrap() < triangular.find("#orb222").unwrap());
    for glyph in ["#orb333", "#orb444", "#orb555", "#inactive"] {
        assert!(!triangular.contains(glyph));
    }

    let rectangular = draw_supplied_aspect_grid(
        "red",
        &planets,
        &aspects,
        AspectGridLayout::Rectangular {
            x: -3,
            y: -5,
            cell_size: 7,
        },
        None,
    );
    assert_eq!(rectangular.matches("<rect ").count(), 10);
    assert!(rectangular.starts_with("<rect x=\"-3\" y=\"-5\" width=\"7\""));
    assert!(rectangular.contains("x=\"5\" y=\"-11\" xlink:href=\"#orb222\""));
    assert!(rectangular.contains("x=\"-2\" y=\"-18\" xlink:href=\"#orb-7\""));
    assert!(rectangular.contains("x=\"5\" y=\"-18\" xlink:href=\"#orb444\""));
    assert!(rectangular.contains("#orb333"));
    assert!(!rectangular.contains("#orb555"));
}

#[test]
fn supplied_aspect_list_retains_first_degree_metadata_and_reference_bytes() {
    let mut matched = 0;
    let mut first_aspect = None;
    for case in cases().into_iter().filter(|case| case["kind"] == "list") {
        matched += 1;
        let aspects: Vec<Aspect> = serde_json::from_value(case["aspects"].clone()).unwrap();
        if first_aspect.is_none() {
            first_aspect = aspects.first().cloned();
        }
        let settings: Vec<SuppliedAspectSetting> = if case["settings"].is_null() {
            Vec::new()
        } else {
            serde_json::from_value(case["settings"].clone()).unwrap()
        };
        let svg = draw_supplied_transit_aspect_list(
            case["title"].as_str().unwrap(),
            &aspects,
            &settings,
            SuppliedAspectListLayout {
                aspects_per_column: 14,
                column_width: 100,
                line_height: 14,
                max_columns: 6,
                chart_height: case["options"]["chart_height"].as_f64(),
                x_offset: 565,
                y_offset: 273,
            },
        )
        .unwrap();
        assert_eq!(svg, case["expected"].as_str().unwrap(), "{}", case["name"]);
    }
    assert_eq!(matched, 6);

    let aspect = first_aspect.unwrap();
    let mut metadata = SuppliedAspectSetting {
        name: aspect.aspect.clone(),
        degree: Some(ModernAspectValue::Text("caller-angle".into())),
    };
    let fallback = SuppliedAspectSetting {
        name: aspect.aspect.clone(),
        degree: Some(ModernAspectValue::Integer(77)),
    };
    let render = |settings: &[SuppliedAspectSetting]| {
        draw_supplied_transit_aspect_list(
            "A < B",
            std::slice::from_ref(&aspect),
            settings,
            SuppliedAspectListLayout {
                aspects_per_column: -1,
                column_width: -5,
                line_height: -7,
                max_columns: -1,
                chart_height: None,
                x_offset: -2,
                y_offset: -3,
            },
        )
        .unwrap()
    };
    let text = render(&[metadata.clone(), fallback.clone()]);
    assert!(text.starts_with("<g transform=\"translate(-2,-3)\">"));
    assert!(text.contains("A &lt; B:"));
    assert!(text.contains("#orbcaller-angle"));
    assert!(!text.contains("#orb77"));
    metadata.degree = None;
    assert!(!render(&[metadata, fallback]).contains("#orb"));
    assert_eq!(
        draw_supplied_transit_aspect_list(
            "empty",
            &[],
            &[],
            SuppliedAspectListLayout {
                aspects_per_column: 0,
                column_width: 0,
                line_height: 0,
                max_columns: 0,
                chart_height: None,
                x_offset: 0,
                y_offset: 0,
            },
        )
        .unwrap_err(),
        AspectListError::ZeroDivision("division by zero"),
    );
}

fn sun_series() -> (Subject, Vec<Subject>) {
    let mut birth = input();
    birth.active_points = Some(vec![AstrologicalPoint::Sun]);
    let mut natal = create_subject(&SyntheticBackend::default(), &birth).unwrap();
    natal.name = "Natal".into();
    natal.sun.as_mut().unwrap().abs_pos = 100.0;
    let samples = [(FIRST, 102.0), (CENTER, 101.0), (LAST, 102.0)]
        .into_iter()
        .map(|(date, longitude)| {
            let mut sample = natal.clone();
            sample.name = "Transit".into();
            sample.iso_formatted_utc_datetime = date.into();
            sample.sun.as_mut().unwrap().abs_pos = longitude;
            sample
        })
        .collect();
    (natal, samples)
}

fn conjunction(orb: f64) -> ActiveAspectConfig {
    ActiveAspectConfig {
        name: "conjunction".into(),
        orb,
    }
}

fn sun_request(active_aspects: Option<Vec<ActiveAspectConfig>>) -> TransitsRequest {
    TransitsRequest {
        active_points: Some(vec![AstrologicalPoint::Sun]),
        active_aspects,
        ..TransitsRequest::default()
    }
}

#[test]
fn transit_axis_scalar_retains_original_numeric_kind_in_errors() {
    for accepted in [
        None,
        Some(DegreeInput::Boolean(true)),
        Some(DegreeInput::Integer(1)),
        Some(DegreeInput::Float(0.25)),
    ] {
        validate_axis_scalar(accepted).unwrap();
    }
    for (value, shown) in [
        (DegreeInput::Boolean(false), "False"),
        (DegreeInput::Integer(0), "0"),
        (DegreeInput::Float(-0.0), "-0.0"),
        (DegreeInput::Float(f64::NAN), "nan"),
        (DegreeInput::Float(f64::INFINITY), "inf"),
    ] {
        assert_eq!(
            validate_axis_scalar(Some(value)).unwrap_err(),
            KerykeionError::ApplicationError(format!(
                "axis_orb_limit must be a positive number of degrees or None (got {shown})."
            )),
        );
    }
}

#[test]
fn transit_current_snapshot_keeps_sample_order_and_replays_warnings_explicitly() {
    let (mut natal, mut samples) = sun_series();
    natal.active_points.push(AstrologicalPoint::Moon);
    samples.reverse();
    samples[0].perspective_type = Perspective::Topocentric;
    let copy = samples.clone();
    let factory = TransitsFactory::from_current(
        natal.clone(),
        samples,
        vec!["Sun".into(), "Moon".into()],
        vec![conjunction(3.0)],
        None,
    );
    assert_eq!(factory.ephemeris(), copy);
    assert_eq!(factory.ephemeris()[0].iso_formatted_utc_datetime, LAST);

    let mut warnings = Vec::new();
    factory
        .configuration_warnings(&mut |warning| {
            warnings.push(warning.to_owned());
            Ok(())
        })
        .unwrap();
    let [frame, order, points] = warnings.as_slice() else {
        panic!("expected frame, ordering and missing-point warnings: {warnings:?}");
    };
    assert!(
        frame.starts_with("Natal chart and ephemeris data points use different calculation frames")
    );
    assert!(frame.contains("perspective_type=Topocentric"));
    assert!(order.starts_with(&format!(
        "ephemeris_data_points are not in chronological order (found {CENTER} after {LAST})."
    )));
    assert!(points.starts_with("TransitsTimeRangeFactory: ['Moon'] requested in active_points but absent from the ephemeris subjects"));

    let error = KerykeionError::BackendFailure("warning sink rejected frame".into());
    let mut delivered = Vec::new();
    assert_eq!(
        factory
            .configuration_warnings(&mut |warning| {
                delivered.push(warning.to_owned());
                Err(error.clone())
            })
            .unwrap_err(),
        error,
    );
    assert_eq!(delivered, [frame.as_str()]);

    let invalid = TransitsFactory::from_current(natal, copy, vec![], vec![], Some(0.0));
    assert_eq!(
        invalid
            .configuration_warnings(&mut |_| panic!("invalid limit is checked before warnings"))
            .unwrap_err(),
        validate_axis_scalar(Some(DegreeInput::Float(0.0))).unwrap_err(),
    );
}

#[test]
fn transit_request_distinguishes_predictive_aspects_explicit_orbs_and_empty() {
    let (natal, mut samples) = sun_series();
    samples.truncate(1);
    for (active, expected) in [
        (None, Some(2.0_f64)),
        (Some(vec![]), None),
        (Some(vec![conjunction(1.0)]), None),
        (Some(vec![conjunction(2.5)]), Some(2.0)),
    ] {
        let factory =
            TransitsFactory::new(natal.clone(), samples.clone(), sun_request(active)).unwrap();
        let result = factory.transit_moments(false).unwrap();
        let [moment] = result.transits.as_slice() else {
            panic!("expected one transit snapshot");
        };
        assert_eq!(moment.aspects.len(), usize::from(expected.is_some()));
        assert_eq!(
            moment.aspects.first().map(|aspect| {
                assert_eq!(aspect.aspect, "conjunction");
                aspect.orbit.to_bits()
            }),
            expected.map(f64::to_bits)
        );
    }
}

#[test]
fn transit_moment_runtime_uses_current_settings_geometry_and_ordered_diagnostics() {
    let (natal, samples) = sun_series();
    let factory = TransitsFactory::new(
        natal,
        samples,
        sun_request(Some(vec![
            conjunction(3.0),
            ActiveAspectConfig {
                name: "parallel".into(),
                orb: 1.0,
            },
        ])),
    )
    .unwrap();
    let settings = AspectRuntimeSettings {
        aspects: vec![AspectSetting {
            name: "conjunction".into(),
            degree: 61,
            orb: 0.0,
        }],
        axes: vec!["Sun".into()],
        ..AspectRuntimeSettings::default()
    };
    let trace = RefCell::new(Vec::new());
    let geometry = |moving, fixed| {
        trace.borrow_mut().push(("geometry", moving, fixed));
        Ok(61.25)
    };
    let diagnostics = |entry: AspectDiagnostic| {
        assert_eq!(entry.logger, "kerykeion.aspects.factory");
        let kind = match entry.level {
            AspectDiagnosticLevel::Warning => {
                assert!(
                    matches!(entry.arguments, AspectDiagnosticArguments::Names(names) if names == ["parallel"])
                );
                "warning"
            }
            AspectDiagnosticLevel::Debug => {
                assert_eq!(
                    entry.message,
                    "Calculating relevant aspects by filtering orbs..."
                );
                assert!(matches!(entry.arguments, AspectDiagnosticArguments::None));
                "filter"
            }
        };
        trace.borrow_mut().push((kind, 0.0, 0.0));
        Ok(())
    };
    let runtime = TransitRuntime {
        settings: Some(&settings),
        geometry: &geometry,
        diagnostics: Some(&diagnostics),
        ..TransitRuntime::default()
    };
    let result = factory.transit_moments_with(true, &runtime).unwrap();
    assert_eq!(result.dates.unwrap(), [FIRST, CENTER, LAST]);
    assert_eq!(*result.subject.unwrap(), *factory.natal());
    assert_eq!(result.transits.len(), factory.ephemeris().len());
    for (moment, sample) in result.transits.iter().zip(factory.ephemeris()) {
        assert_eq!(moment.subject.as_deref(), Some(sample));
        let [aspect] = moment.aspects.as_slice() else {
            panic!("expected one captured aspect");
        };
        assert_eq!(
            (aspect.p1_owner.as_str(), aspect.p2_owner.as_str()),
            ("Transit", "Natal")
        );
        assert_eq!(aspect.aspect_degrees, 61);
        assert_eq!(aspect.orbit.to_bits(), 0.25_f64.to_bits());
    }
    assert_eq!(
        *trace.borrow(),
        [
            ("warning", 0.0, 0.0),
            ("geometry", 102.0, 100.0),
            ("filter", 0.0, 0.0),
            ("warning", 0.0, 0.0),
            ("geometry", 101.0, 100.0),
            ("filter", 0.0, 0.0),
            ("warning", 0.0, 0.0),
            ("geometry", 102.0, 100.0),
            ("filter", 0.0, 0.0),
        ]
    );

    let error = KerykeionError::BackendFailure("aspect diagnostic refused".into());
    let calls = Cell::new(0);
    let reject = |_| {
        calls.set(calls.get() + 1);
        Err(error.clone())
    };
    let runtime = TransitRuntime {
        diagnostics: Some(&reject),
        geometry: &|_, _| panic!("refused diagnostics stop before geometry"),
        ..runtime
    };
    assert_eq!(
        factory.transit_moments_with(false, &runtime).unwrap_err(),
        error
    );
    assert_eq!(calls.get(), 1);

    let error = KerykeionError::BackendFailure("signed geometry refused".into());
    let calls = Cell::new(0);
    let runtime = TransitRuntime {
        geometry: &|_, _| {
            calls.set(calls.get() + 1);
            Err(error.clone())
        },
        diagnostics: None,
        ..runtime
    };
    assert_eq!(
        factory.transit_moments_with(false, &runtime).unwrap_err(),
        error
    );
    assert_eq!(calls.get(), 1);
}

#[test]
fn transit_events_use_typed_refiner_brackets_improvements_and_frame_info() {
    let (mut natal, mut samples) = sun_series();
    let request = sun_request(Some(vec![conjunction(3.0)]));
    let factory = TransitsFactory::new(natal.clone(), samples.clone(), request.clone()).unwrap();
    let runtime = TransitRuntime::default();
    let baseline = factory.transit_events_with(&runtime, None, 42).unwrap();
    let [coarse] = baseline.events.as_slice() else {
        panic!("expected one coarse pass");
    };
    assert_eq!(coarse.exact_moment, CENTER);
    assert_eq!(coarse.min_orb.to_bits(), 1.0_f64.to_bits());

    for (change, adopted) in [(0.25, true), (1.0, false), (1.25, false)] {
        let mut calls = 0;
        let mut callback = |names: [&str; 3], dates: [&str; 2], iterations| {
            calls += 1;
            assert_eq!(names, ["Sun", "Sun", "conjunction"]);
            assert_eq!(dates, [FIRST, LAST]);
            assert_eq!(iterations, 7);
            Ok(Some(("2000-01-01T01:15:00+00:00".into(), change)))
        };
        let refiner: &mut TransitRefiner<'_> = &mut callback;
        let result = factory
            .transit_events_with(&runtime, Some(refiner), 7)
            .unwrap();
        assert_eq!(calls, 1);
        let [event] = result.events.as_slice() else {
            panic!("expected one refined pass");
        };
        if adopted {
            assert_eq!(event.exact_moment, "2000-01-01T01:15:00+00:00");
            assert_eq!(event.min_orb.to_bits(), change.to_bits());
        } else {
            assert_eq!(event, coarse);
        }
    }

    let error = KerykeionError::BackendFailure("refiner rejected bracket".into());
    let mut reject = |_: [&str; 3], _: [&str; 2], _| Err(error.clone());
    assert_eq!(
        factory
            .transit_events_with(&runtime, Some(&mut reject), 7)
            .unwrap_err(),
        error
    );

    natal.perspective_type = Perspective::Topocentric;
    for sample in &mut samples {
        sample.perspective_type = Perspective::Topocentric;
    }
    let factory = TransitsFactory::new(natal, samples, request).unwrap();
    let info = RefCell::new(Vec::new());
    let log = |level, message: &str| {
        assert!(matches!(level, TransitLogLevel::Info));
        info.borrow_mut().push(message.to_owned());
        Ok(())
    };
    let runtime = TransitRuntime {
        log: Some(&log),
        ..TransitRuntime::default()
    };
    let mut forbidden =
        |_: [&str; 3], _: [&str; 2], _| panic!("unsupported frame must not invoke the refiner");
    let result = factory
        .transit_events_with(&runtime, Some(&mut forbidden), 7)
        .unwrap();
    assert_eq!(result.events, baseline.events);
    assert_eq!(
        *info.borrow(),
        [
            "Exact-moment refinement skipped for perspective_type='Topocentric' (only Apparent/True Geocentric supported); keeping coarse sample values."
        ],
    );
}

#[test]
fn direct_transit_refinement_calls_position_then_geometry_with_checked_inputs() {
    let (natal, samples) = sun_series();
    let factory = TransitsFactory::new(natal, samples, sun_request(None)).unwrap();
    let settings = AspectRuntimeSettings {
        aspects: vec![AspectSetting {
            name: "caller angle".into(),
            degree: 40,
            orb: 0.0,
        }],
        ..AspectRuntimeSettings::default()
    };
    let names = ["Sun", "sun", "caller angle"];
    let dates = [FIRST, LAST];
    let stage = Cell::new(0);
    let geometry = |moving: f64, natal: f64| {
        assert_eq!(stage.replace(2), 1);
        assert_eq!(
            (moving.to_bits(), natal.to_bits()),
            (150.0_f64.to_bits(), 100.0_f64.to_bits())
        );
        Ok(Some(-45.0))
    };
    let mut position = |jd: f64, point, body: BodyId| {
        assert_eq!(stage.replace(1), 0);
        assert_eq!(jd.to_bits(), 2_451_544.541_666_666_5_f64.to_bits());
        assert_eq!(point, AstrologicalPoint::Sun);
        assert_eq!(body.raw(), 0);
        Ok(Some(150.0))
    };
    assert_eq!(
        factory
            .refine_with(names, dates, 0, &settings, &geometry, &mut position)
            .unwrap(),
        Some((CENTER.into(), 5.0)),
    );
    assert_eq!(stage.get(), 2);
    assert_eq!(
        factory
            .refine_with(
                names,
                dates,
                5,
                &settings,
                &|_, _| panic!("absent position stops before any geometry"),
                &mut |_, _, _| Ok(None),
            )
            .unwrap(),
        None,
    );
    let error = KerykeionError::BackendFailure("geometry failed".into());
    assert_eq!(
        factory
            .refine_with(
                names,
                dates,
                0,
                &settings,
                &|_, _| Err(error.clone()),
                &mut |_, _, _| Ok(Some(150.0)),
            )
            .unwrap_err(),
        error,
    );
}

#[test]
fn backend_transit_refinement_replaces_only_usable_improvements() {
    let (natal, samples) = sun_series();
    let factory = TransitsFactory::new(natal, samples, sun_request(None)).unwrap();
    let backend = SyntheticBackend::default();
    let refined = factory.transit_events_with_refinement(&backend, 0).unwrap();
    let [event] = refined.events.as_slice() else {
        panic!("expected one refined event");
    };
    assert_eq!(event.exact_moment, CENTER);
    assert_eq!(event.min_orb.to_bits(), 0.0_f64.to_bits());
    assert_eq!(backend.calls.get(), 1);

    let failing = SyntheticBackend {
        fail_sun: true,
        ..SyntheticBackend::default()
    };
    let fallback = factory.transit_events_with_refinement(&failing, 5).unwrap();
    assert_eq!(fallback, factory.transit_events().unwrap());
    assert_eq!(failing.calls.get(), 1);
}
