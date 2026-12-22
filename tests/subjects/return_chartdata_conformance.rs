//! Return chart-data conformance vs pinned Python.
//!
//! Inputs: owned fixtures in `validation/references/reference-return-chartdata/`
//! (Kerykeion 6.0.3 + libephemeris 3.2.1, provenance in `provenance.json`;
//! see `tools/reference/dump_return_chartdata_reference.py`). The natal subject was
//! cast from birth data and genuine solar/lunar returns built with
//! `PlanetaryReturnFactory.next_return_from_date(2025, 1, 1)` at the natal
//! location. The Rust factory re-runs on the deserialized Python subject
//! positions, so this compares pure chart-data logic with identical inputs.
//! House comparison is only asserted
//! populated on both sides.

use std::path::PathBuf;

use kerykeion_core::analysis::aspects::{Aspect, AspectMovement};
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::subjects::chart_data::{
    Angularity, ChartData, ChartDataOptions, ChartType, DualChartData, SingleChartData,
    create_return_chart_data, create_single_wheel_return_chart_data,
};
use kerykeion_core::techniques::returns::{ReturnSubject, ReturnType};

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn ref_dir() -> PathBuf {
    workspace().join("validation/references/reference-return-chartdata")
}

fn load_subject(name: &str) -> Subject {
    let text = std::fs::read_to_string(ref_dir().join(name)).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// Load the actual dateless return fields without reconstructing civil labels.
fn load_return(name: &str) -> ReturnSubject {
    let text = std::fs::read_to_string(ref_dir().join(name)).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn load_json(name: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(ref_dir().join(name)).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn check_aspects(got: &[Aspect], expected: &serde_json::Value, context: &str) {
    let expected_aspects = expected.as_array().unwrap();
    assert_eq!(got.len(), expected_aspects.len(), "{context}: aspect count");
    for (computed, exp) in got.iter().zip(expected_aspects.iter()) {
        assert_eq!(
            computed.p1_name,
            exp["p1_name"].as_str().unwrap(),
            "{context}"
        );
        assert_eq!(
            computed.p2_name,
            exp["p2_name"].as_str().unwrap(),
            "{context}"
        );
        assert_eq!(
            computed.aspect,
            exp["aspect"].as_str().unwrap(),
            "{context}"
        );
        assert_eq!(
            computed.aspect_degrees,
            exp["aspect_degrees"].as_i64().unwrap(),
            "{context}"
        );
        for (value, key) in [
            (computed.orbit, "orbit"),
            (computed.diff, "diff"),
            (computed.p1_abs_pos, "p1_abs_pos"),
            (computed.p2_abs_pos, "p2_abs_pos"),
            (computed.p1_speed, "p1_speed"),
            (computed.p2_speed, "p2_speed"),
        ] {
            let want = exp[key].as_f64().unwrap();
            assert!(
                (value - want).abs() < 1e-6,
                "{context} {key} {}-{}: got {value}, want {want}",
                computed.p1_name,
                computed.p2_name
            );
        }
        let movement = match computed.aspect_movement {
            AspectMovement::Applying => "Applying",
            AspectMovement::Separating => "Separating",
            AspectMovement::Static => "Static",
        };
        assert_eq!(
            movement,
            exp["aspect_movement"].as_str().unwrap(),
            "{context}"
        );
    }
}

fn check_points(got: &[String], expected: &serde_json::Value, context: &str) {
    let want: Vec<String> = expected
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(got, &want, "{context}: active_points");
}

fn check_distributions(
    got_elem: (f64, f64, f64, f64, i64, i64, i64, i64),
    got_qual: (f64, f64, f64, i64, i64, i64),
    expected: &serde_json::Value,
    context: &str,
) {
    let elem = &expected["element_distribution"];
    for (got, key) in [
        (got_elem.0, "fire"),
        (got_elem.1, "earth"),
        (got_elem.2, "air"),
        (got_elem.3, "water"),
    ] {
        let want = elem[key].as_f64().unwrap();
        assert!(
            (got - want).abs() < 1e-9,
            "{context}: element {key}: got {got}, want {want}"
        );
    }
    for (got, key) in [
        (got_elem.4, "fire_percentage"),
        (got_elem.5, "earth_percentage"),
        (got_elem.6, "air_percentage"),
        (got_elem.7, "water_percentage"),
    ] {
        assert_eq!(got, elem[key].as_i64().unwrap(), "{context}: element {key}");
    }
    let qual = &expected["quality_distribution"];
    for (got, key) in [
        (got_qual.0, "cardinal"),
        (got_qual.1, "fixed"),
        (got_qual.2, "mutable"),
    ] {
        let want = qual[key].as_f64().unwrap();
        assert!(
            (got - want).abs() < 1e-9,
            "{context}: quality {key}: got {got}, want {want}"
        );
    }
    for (got, key) in [
        (got_qual.3, "cardinal_percentage"),
        (got_qual.4, "fixed_percentage"),
        (got_qual.5, "mutable_percentage"),
    ] {
        assert_eq!(got, qual[key].as_i64().unwrap(), "{context}: quality {key}");
    }
}

fn check_angularities(got: &[Angularity], expected: &serde_json::Value, context: &str) {
    let want = expected.as_array().unwrap();
    assert_eq!(got.len(), want.len(), "{context}: angularity count");
    for (computed, exp) in got.iter().zip(want.iter()) {
        assert_eq!(computed.point, exp["point"].as_str().unwrap(), "{context}");
        assert_eq!(computed.angle, exp["angle"].as_str().unwrap(), "{context}");
        let want_dist = exp["distance"].as_f64().unwrap();
        assert!(
            (computed.distance - want_dist).abs() < 1e-9,
            "{context}: {}-{} distance: got {}, want {want_dist}",
            computed.point,
            computed.angle,
            computed.distance
        );
    }
}

fn check_stelliums(
    got: &[kerykeion_core::subjects::chart_data::Stellium],
    expected: &serde_json::Value,
    context: &str,
) {
    let want = expected.as_array().unwrap();
    assert_eq!(got.len(), want.len(), "{context}: stellium count");
    for (computed, exp) in got.iter().zip(want.iter()) {
        assert_eq!(computed.house, exp["house"].as_i64().unwrap(), "{context}");
        let want_points: Vec<String> = exp["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(computed.points, want_points, "{context}");
    }
}

fn elem_tuple<S>(data: &SingleChartData<S>) -> (f64, f64, f64, f64, i64, i64, i64, i64) {
    (
        data.element_distribution.fire,
        data.element_distribution.earth,
        data.element_distribution.air,
        data.element_distribution.water,
        data.element_distribution.fire_percentage,
        data.element_distribution.earth_percentage,
        data.element_distribution.air_percentage,
        data.element_distribution.water_percentage,
    )
}

fn qual_tuple<S>(data: &SingleChartData<S>) -> (f64, f64, f64, i64, i64, i64) {
    (
        data.quality_distribution.cardinal,
        data.quality_distribution.fixed,
        data.quality_distribution.mutable,
        data.quality_distribution.cardinal_percentage,
        data.quality_distribution.fixed_percentage,
        data.quality_distribution.mutable_percentage,
    )
}

fn dual_elem_tuple<F, S>(data: &DualChartData<F, S>) -> (f64, f64, f64, f64, i64, i64, i64, i64) {
    (
        data.element_distribution.fire,
        data.element_distribution.earth,
        data.element_distribution.air,
        data.element_distribution.water,
        data.element_distribution.fire_percentage,
        data.element_distribution.earth_percentage,
        data.element_distribution.air_percentage,
        data.element_distribution.water_percentage,
    )
}

fn dual_qual_tuple<F, S>(data: &DualChartData<F, S>) -> (f64, f64, f64, i64, i64, i64) {
    (
        data.quality_distribution.cardinal,
        data.quality_distribution.fixed,
        data.quality_distribution.mutable,
        data.quality_distribution.cardinal_percentage,
        data.quality_distribution.fixed_percentage,
        data.quality_distribution.mutable_percentage,
    )
}

fn build_single(case: &str) -> SingleChartData<kerykeion_core::subjects::chart_data::AnySubject> {
    let ret = load_return(&format!("{case}_return_subject.json"));
    let data =
        create_single_wheel_return_chart_data(&ret, &ChartDataOptions::with_defaults()).unwrap();
    let ChartData::CanonicalSingle(single) = data else {
        panic!("{case}: single-wheel return chart must be single");
    };
    assert_eq!(single.chart_type, ChartType::SingleReturnChart);
    *single
}

fn build_dual(
    case: &str,
) -> DualChartData<
    kerykeion_core::subjects::chart_data::AnySubject,
    kerykeion_core::subjects::chart_data::AnySubject,
> {
    let natal = load_subject("natal_subject.json");
    let ret = load_return(&format!("{case}_return_subject.json"));
    let data = create_return_chart_data(&natal, &ret, &ChartDataOptions::with_defaults()).unwrap();
    let ChartData::CanonicalDual(dual) = data else {
        panic!("{case}: return chart must be dual");
    };
    assert_eq!(dual.chart_type, ChartType::DualReturnChart);
    *dual
}

fn check_single_case(case: &str, return_type: ReturnType) {
    let single = build_single(case);
    let expected = load_json(&format!("single_{case}.json"));
    assert_eq!(
        expected["chart_type"].as_str().unwrap(),
        "SingleReturnChart",
        "{case}: reference chart type"
    );
    // The wheel subject is the return's inner chart; the kind travels
    // alongside (the source reads it off `PlanetReturnModel.return_type`).
    let subject_value = expected["subject"].clone();
    let expected_subject: ReturnSubject = serde_json::from_value(subject_value).unwrap();
    assert_eq!(
        single.subject,
        kerykeion_core::subjects::chart_data::AnySubject::Return(Box::new(expected_subject)),
        "{case}: wheel subject"
    );
    assert_eq!(
        single.single_return_type,
        Some(return_type),
        "{case}: return kind"
    );
    assert_eq!(
        expected["subject"]["return_type"].as_str().unwrap(),
        return_type.as_str(),
        "{case}: reference return kind"
    );
    assert!(
        single.composite_info.is_none(),
        "{case}: no composite parents"
    );
    check_aspects(&single.aspects, &expected["aspects"], case);
    check_points(&single.active_points, &expected["active_points"], case);
    assert_eq!(
        single.active_aspects.len(),
        expected["active_aspects"].as_array().unwrap().len(),
        "{case}: active_aspects count"
    );
    check_distributions(elem_tuple(&single), qual_tuple(&single), &expected, case);
    check_angularities(&single.angularities, &expected["angularities"], case);
    check_stelliums(&single.stelliums, &expected["stelliums"], case);
}

fn check_dual_case(case: &str, return_type: ReturnType) {
    let dual = build_dual(case);
    let expected = load_json(&format!("dual_{case}.json"));
    assert_eq!(
        expected["chart_type"].as_str().unwrap(),
        "DualReturnChart",
        "{case}: reference chart type"
    );
    let second_value = expected["second_subject"].clone();
    let expected_second: ReturnSubject = serde_json::from_value(second_value).unwrap();
    let natal = load_subject("natal_subject.json");
    assert_eq!(
        dual.first_subject,
        kerykeion_core::subjects::chart_data::AnySubject::Dated(Box::new(natal)),
        "{case}: natal ring"
    );
    assert_eq!(
        dual.second_subject,
        kerykeion_core::subjects::chart_data::AnySubject::Return(Box::new(expected_second)),
        "{case}: return ring"
    );
    assert_eq!(
        dual.second_return_type,
        Some(return_type),
        "{case}: return kind"
    );
    assert_eq!(
        expected["second_subject"]["return_type"].as_str().unwrap(),
        return_type.as_str(),
        "{case}: reference return kind"
    );
    // No synastry-only score on return pairs on either side.
    assert!(
        dual.relationship_score.is_none(),
        "{case}: no relationship score"
    );
    // The default chart includes house comparison.
    assert_eq!(
        dual.house_comparison.is_some(),
        !expected["house_comparison"].is_null(),
        "{case}: house comparison presence"
    );
    check_aspects(&dual.aspects, &expected["aspects"], case);
    check_points(&dual.active_points, &expected["active_points"], case);
    assert_eq!(
        dual.active_aspects.len(),
        expected["active_aspects"].as_array().unwrap().len(),
        "{case}: active_aspects count"
    );
    check_distributions(
        dual_elem_tuple(&dual),
        dual_qual_tuple(&dual),
        &expected,
        case,
    );
    check_angularities(
        &dual.first_subject_angularities,
        &expected["first_subject_angularities"],
        "{case} first",
    );
    check_stelliums(
        &dual.first_subject_stelliums,
        &expected["first_subject_stelliums"],
        "{case} first",
    );
    check_angularities(
        &dual.second_subject_angularities,
        &expected["second_subject_angularities"],
        "{case} second",
    );
    check_stelliums(
        &dual.second_subject_stelliums,
        &expected["second_subject_stelliums"],
        "{case} second",
    );
}

#[test]
fn single_solar_return_matches_reference() {
    check_single_case("solar", ReturnType::Solar);
}

#[test]
fn dual_solar_return_matches_reference() {
    check_dual_case("solar", ReturnType::Solar);
}

#[test]
fn single_lunar_return_matches_reference() {
    check_single_case("lunar", ReturnType::Lunar);
}

#[test]
fn dual_lunar_return_matches_reference() {
    check_dual_case("lunar", ReturnType::Lunar);
}

#[test]
fn dual_return_shares_transit_pipeline_except_labels() {
    use kerykeion_core::subjects::chart_data::create_chart_data_with_models;

    let natal = load_subject("natal_subject.json");
    let solar = load_return("solar_return_subject.json");
    let options = ChartDataOptions::with_defaults();
    let ChartData::CanonicalDual(pair) =
        create_return_chart_data(&natal, &solar, &options).unwrap()
    else {
        panic!("return chart must be dual");
    };
    let ChartData::CanonicalDual(transit) = create_chart_data_with_models(
        ChartType::Transit,
        (&natal).into(),
        Some((&solar).into()),
        &options,
    )
    .unwrap() else {
        panic!("transit chart must be dual");
    };
    // Same pair, same defaults: aspects, distributions and analyses agree;
    // only the chart-type label differs. The same canonical return retains its
    // kind even inside a transit; stripping it to a dated subject is invalid.
    assert_eq!(pair.aspects, transit.aspects);
    assert_eq!(
        pair.element_distribution, transit.element_distribution,
        "first-subject-only distributions agree"
    );
    assert_eq!(
        pair.quality_distribution, transit.quality_distribution,
        "first-subject-only distributions agree"
    );
    assert_eq!(
        pair.first_subject_angularities,
        transit.first_subject_angularities
    );
    assert_eq!(
        pair.first_subject_stelliums,
        transit.first_subject_stelliums
    );
    assert_eq!(
        pair.second_subject_angularities,
        transit.second_subject_angularities
    );
    assert_eq!(
        pair.second_subject_stelliums,
        transit.second_subject_stelliums
    );
    assert_eq!(pair.active_points, transit.active_points);
    assert_eq!(pair.active_aspects, transit.active_aspects);
    assert_eq!(pair.second_return_type, Some(ReturnType::Solar));
    assert_eq!(transit.second_return_type, Some(ReturnType::Solar));
    assert_eq!(
        transit.second_subject.as_ref().return_type(),
        Some(solar.return_type)
    );
}

#[test]
fn factory_returns_render_end_to_end() {
    use kerykeion_core::rendering::charts::{ChartDrawer, ChartDrawerOptions, ChartStyle};

    let natal = load_subject("natal_subject.json");
    let solar = load_return("solar_return_subject.json");
    let options = ChartDrawerOptions {
        style: ChartStyle::Classic,
        ..ChartDrawerOptions::default()
    };
    let dual =
        create_return_chart_data(&natal, &solar, &ChartDataOptions::with_defaults()).unwrap();
    let drawer = ChartDrawer::with_options(&dual, options).unwrap();
    let rendered = drawer.render().unwrap();
    assert!(
        rendered.svg.contains("Solar Return"),
        "factory-built dual return chart renders with its return title"
    );
    let single =
        create_single_wheel_return_chart_data(&solar, &ChartDataOptions::with_defaults()).unwrap();
    let options = ChartDrawerOptions {
        style: ChartStyle::Classic,
        ..ChartDrawerOptions::default()
    };
    let drawer = ChartDrawer::with_options(&single, options).unwrap();
    let rendered = drawer.render().unwrap();
    assert!(
        rendered.svg.contains("Solar Return"),
        "factory-built single return chart renders with its return title"
    );
}

#[test]
fn generic_dispatcher_points_return_charts_at_typed_constructors() {
    use kerykeion_core::foundation::error::KerykeionError;
    use kerykeion_core::subjects::chart_data::create_chart_data;

    let natal = load_subject("natal_subject.json");
    let err = create_chart_data(
        ChartType::SingleReturnChart,
        &natal,
        None,
        &ChartDataOptions::with_defaults(),
    )
    .unwrap_err();
    let KerykeionError::UnsupportedCapability { reason, .. } = err else {
        panic!("single return through the generic dispatcher must stay unsupported");
    };
    assert!(
        reason.contains("create_single_wheel_return_chart_data"),
        "single-return error points at the typed constructor: {reason}"
    );
    let err = create_chart_data(
        ChartType::DualReturnChart,
        &natal,
        Some(&natal),
        &ChartDataOptions::with_defaults(),
    )
    .unwrap_err();
    let KerykeionError::UnsupportedCapability { reason, .. } = err else {
        panic!("dual return through the generic dispatcher must stay unsupported");
    };
    assert!(
        reason.contains("create_return_chart_data"),
        "dual-return error points at the typed constructor: {reason}"
    );
}

#[test]
fn canonical_chart_json_omits_private_sidecars_and_keeps_actual_subjects() {
    use kerykeion_core::subjects::chart_data::{
        CompositeInfo, create_natal_chart_data, create_transit_chart_data,
    };

    let natal = Box::new(load_subject("natal_subject.json"));
    let solar = Box::new(load_return("solar_return_subject.json"));
    let options = ChartDataOptions::with_defaults();
    let charts = [
        (
            "single",
            create_single_wheel_return_chart_data(&solar, &options).unwrap(),
            "subject",
        ),
        (
            "dual",
            create_return_chart_data(&natal, &solar, &options).unwrap(),
            "second_subject",
        ),
    ];
    let expected = serde_json::to_value(solar.as_ref()).unwrap();
    let private = [
        "single_return_type",
        "first_return_type",
        "second_return_type",
        "composite_info",
    ];
    let mut leaked = Vec::new();
    for (label, chart, slot) in charts {
        let tagged = serde_json::to_value(&chart).unwrap();
        let payload = tagged.as_object().unwrap().values().next().unwrap();
        assert_eq!(
            payload[slot], expected,
            "{label}: actual nested Return class"
        );
        assert_eq!(payload[slot]["return_type"], "Solar");
        assert!(
            payload[slot].get("year").is_none(),
            "{label}: no invented civil fields"
        );
        assert!(payload.get("aspects").unwrap().is_array());
        for name in private {
            if payload.get(name).is_some() {
                leaked.push(format!("{label}.{name}"));
            }
        }
    }
    // Native dated containers keep their existing explicit extension fields;
    // only the canonical output profile removes these Rust-private sidecars.
    let mut legacy_single = create_natal_chart_data(&natal, &options).unwrap();
    let ChartData::Single(single) = &mut legacy_single else {
        panic!("dated legacy single");
    };
    single.single_return_type = Some(ReturnType::Solar);
    single.composite_info = Some(Box::new(CompositeInfo {
        first_subject: natal.as_ref().clone(),
        second_subject: natal.as_ref().clone(),
        is_diurnal: Some(true),
    }));
    let legacy_json = serde_json::to_value(&legacy_single).unwrap();
    assert_eq!(legacy_json["Single"]["single_return_type"], "Solar");
    assert!(legacy_json["Single"]["composite_info"].is_object());
    let mut legacy_dual = create_transit_chart_data(&natal, &natal, &options).unwrap();
    let ChartData::Dual(dual) = &mut legacy_dual else {
        panic!("dated legacy dual");
    };
    dual.first_return_type = Some(ReturnType::Lunar);
    dual.second_return_type = Some(ReturnType::Solar);
    let legacy_json = serde_json::to_value(&legacy_dual).unwrap();
    assert_eq!(legacy_json["Dual"]["first_return_type"], "Lunar");
    assert_eq!(legacy_json["Dual"]["second_return_type"], "Solar");
    assert!(
        leaked.is_empty(),
        "canonical Source output leaked native fields: {leaked:?}"
    );
}

#[test]
fn canonical_chart_reader_ignores_source_unknown_native_sidecars() {
    use kerykeion_core::subjects::chart_data::chart_data_from_model_document;

    let extras = [
        ("single_return_type", serde_json::json!([])),
        ("first_return_type", serde_json::json!({"invalid":"native"})),
        ("second_return_type", serde_json::json!(false)),
        ("composite_info", serde_json::json!(42)),
    ];
    let mut refusals = Vec::new();
    for (label, filename, slot) in [
        ("single", "single_solar.json", "subject"),
        ("dual", "dual_solar.json", "second_subject"),
    ] {
        let clean = load_json(filename);
        let canonical =
            chart_data_from_model_document(&clean).expect("original Source chart input");
        let expected = serde_json::to_value(&canonical).unwrap();
        let payload = expected.as_object().unwrap().values().next().unwrap();
        assert_eq!(
            payload[slot]["return_type"], "Solar",
            "{label}: actual class"
        );
        for (field, value) in &extras {
            let mut raw = clean.clone();
            raw[*field] = value.clone();
            match chart_data_from_model_document(&raw) {
                Ok(chart) => assert_eq!(
                    serde_json::to_value(chart).unwrap(),
                    expected,
                    "{label}.{field}: ignored extra must not change classes or fields"
                ),
                Err(error) => refusals.push(format!("{label}.{field}: {error}")),
            }
        }
        // A genuine declared field remains validated rather than filtered.
        let mut invalid = clean;
        invalid["aspects"] = serde_json::Value::Null;
        assert!(
            chart_data_from_model_document(&invalid).is_err(),
            "{label}: required aspect list"
        );
    }
    assert!(
        refusals.is_empty(),
        "Source-ignored chart extras rejected: {refusals:?}"
    );
}
