//! Chart-data conformance vs pinned Python.
//!
//! Inputs: owned fixtures in `validation/references/reference-chartdata/` (Kerykeion
//! 6.0.3 + libephemeris 3.2.1, provenance in `provenance.json`; see
//! `tools/reference/dump_chartdata_reference.py`). The Rust factory re-runs on the
//! deserialized Python subject positions, so this compares pure chart-data
//! logic with identical inputs. House
//! comparison and relationship scores are covered separately in
//! `tests/sky/relationship_score_house_comparison_conformance.rs` (same reference pair).

use std::path::PathBuf;

use kerykeion_core::analysis::aspects::{Aspect, AspectMovement};
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::subjects::chart_data::{
    Angularity, ChartData, ChartDataOptions, ChartType, Stellium, create_chart_data,
};

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn load_subject(name: &str) -> Subject {
    let text = std::fs::read_to_string(
        workspace().join(format!("validation/references/reference-chartdata/{name}")),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn load_json(name: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(
        workspace().join(format!("validation/references/reference-chartdata/{name}")),
    )
    .unwrap();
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

fn check_stelliums(got: &[Stellium], expected: &serde_json::Value, context: &str) {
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

#[test]
fn natal_chart_data_matches_reference() {
    let subject = load_subject("first_subject.json");
    let expected = load_json("natal.json");
    let data = create_chart_data(
        ChartType::Natal,
        &subject,
        None,
        &ChartDataOptions::with_defaults(),
    )
    .unwrap();
    let ChartData::Single(single) = data else {
        panic!("natal chart must be single");
    };
    assert_eq!(single.chart_type, ChartType::Natal);
    check_aspects(&single.aspects, &expected["aspects"], "natal");
    check_points(&single.active_points, &expected["active_points"], "natal");
    check_distributions(
        (
            single.element_distribution.fire,
            single.element_distribution.earth,
            single.element_distribution.air,
            single.element_distribution.water,
            single.element_distribution.fire_percentage,
            single.element_distribution.earth_percentage,
            single.element_distribution.air_percentage,
            single.element_distribution.water_percentage,
        ),
        (
            single.quality_distribution.cardinal,
            single.quality_distribution.fixed,
            single.quality_distribution.mutable,
            single.quality_distribution.cardinal_percentage,
            single.quality_distribution.fixed_percentage,
            single.quality_distribution.mutable_percentage,
        ),
        &expected,
        "natal",
    );
    check_angularities(&single.angularities, &expected["angularities"], "natal");
    check_stelliums(&single.stelliums, &expected["stelliums"], "natal");
}

#[test]
fn synastry_chart_data_matches_reference() {
    let first = load_subject("first_subject.json");
    let second = load_subject("second_subject.json");
    let expected = load_json("synastry.json");
    let data = create_chart_data(
        ChartType::Synastry,
        &first,
        Some(&second),
        &ChartDataOptions::with_defaults(),
    )
    .unwrap();
    let ChartData::Dual(dual) = data else {
        panic!("synastry chart must be dual");
    };
    check_aspects(&dual.aspects, &expected["aspects"], "synastry");
    check_points(&dual.active_points, &expected["active_points"], "synastry");
    check_distributions(
        (
            dual.element_distribution.fire,
            dual.element_distribution.earth,
            dual.element_distribution.air,
            dual.element_distribution.water,
            dual.element_distribution.fire_percentage,
            dual.element_distribution.earth_percentage,
            dual.element_distribution.air_percentage,
            dual.element_distribution.water_percentage,
        ),
        (
            dual.quality_distribution.cardinal,
            dual.quality_distribution.fixed,
            dual.quality_distribution.mutable,
            dual.quality_distribution.cardinal_percentage,
            dual.quality_distribution.fixed_percentage,
            dual.quality_distribution.mutable_percentage,
        ),
        &expected,
        "synastry",
    );
    check_angularities(
        &dual.first_subject_angularities,
        &expected["first_subject_angularities"],
        "synastry first",
    );
    check_stelliums(
        &dual.first_subject_stelliums,
        &expected["first_subject_stelliums"],
        "synastry first",
    );
    check_angularities(
        &dual.second_subject_angularities,
        &expected["second_subject_angularities"],
        "synastry second",
    );
    check_stelliums(
        &dual.second_subject_stelliums,
        &expected["second_subject_stelliums"],
        "synastry second",
    );
}

#[test]
fn transit_chart_data_matches_reference() {
    let first = load_subject("first_subject.json");
    let second = load_subject("second_subject.json");
    let expected = load_json("transit.json");
    let data = create_chart_data(
        ChartType::Transit,
        &first,
        Some(&second),
        &ChartDataOptions::with_defaults(),
    )
    .unwrap();
    let ChartData::Dual(dual) = data else {
        panic!("transit chart must be dual");
    };
    check_aspects(&dual.aspects, &expected["aspects"], "transit");
    check_points(&dual.active_points, &expected["active_points"], "transit");
    check_distributions(
        (
            dual.element_distribution.fire,
            dual.element_distribution.earth,
            dual.element_distribution.air,
            dual.element_distribution.water,
            dual.element_distribution.fire_percentage,
            dual.element_distribution.earth_percentage,
            dual.element_distribution.air_percentage,
            dual.element_distribution.water_percentage,
        ),
        (
            dual.quality_distribution.cardinal,
            dual.quality_distribution.fixed,
            dual.quality_distribution.mutable,
            dual.quality_distribution.cardinal_percentage,
            dual.quality_distribution.fixed_percentage,
            dual.quality_distribution.mutable_percentage,
        ),
        &expected,
        "transit",
    );
    check_angularities(
        &dual.first_subject_angularities,
        &expected["first_subject_angularities"],
        "transit first",
    );
    check_stelliums(
        &dual.first_subject_stelliums,
        &expected["first_subject_stelliums"],
        "transit first",
    );
    check_angularities(
        &dual.second_subject_angularities,
        &expected["second_subject_angularities"],
        "transit second",
    );
    check_stelliums(
        &dual.second_subject_stelliums,
        &expected["second_subject_stelliums"],
        "transit second",
    );
}

#[test]
fn chart_type_errors_match_source_contract() {
    let subject = load_subject("first_subject.json");
    let err = create_chart_data(
        ChartType::Transit,
        &subject,
        None,
        &ChartDataOptions::with_defaults(),
    )
    .unwrap_err();
    assert!(format!("{err}").contains("Second subject is required for Transit charts."));
    let err = create_chart_data(
        ChartType::Composite,
        &subject,
        None,
        &ChartDataOptions::with_defaults(),
    )
    .unwrap_err();
    assert!(format!("{err}").contains("CompositeSubject"));
}

#[test]
fn chart_factory_accepts_return_models_in_either_dual_position() {
    use kerykeion_core::foundation::angles::point_from_degree;
    use kerykeion_core::foundation::enums::HouseName;
    use kerykeion_core::foundation::points::PointType;
    use kerykeion_core::subjects::chart_data::{ChartSubjectRef, create_chart_data_with_models};
    use kerykeion_core::techniques::returns::ReturnSubject;

    // AnySubjectModel is the declared chart subject union. These independent
    // manual points need no ephemeris, session, location or clock service.
    let manual = |name: &str| {
        let mut document = serde_json::json!({
            "name":name, "city":"Owned", "nation":"XX", "lng":0.0, "lat":0.0,
            "tz_str":"UTC", "iso_formatted_local_datetime":"2000-01-01T00:00:00+00:00",
            "iso_formatted_utc_datetime":"2000-01-01T00:00:00+00:00", "julian_day":0.0,
            "day_of_week":"Saturday", "zodiac_type":"Tropical", "houses_system_identifier":"P",
            "houses_system_name":"Owned", "perspective_type":"Apparent Geocentric",
            "year":2000, "month":1, "day":1, "hour":0, "minute":0, "is_diurnal":true,
            "houses_names_list":[], "active_points":["Sun","Moon"], "coincident_house_cusps":[]
        });
        for (index, house) in HouseName::ORDERED.into_iter().enumerate() {
            let point =
                point_from_degree(index as f64 * 30.0, house.as_str(), PointType::House).unwrap();
            document[house.as_str().to_lowercase()] = serde_json::to_value(point).unwrap();
            document["houses_names_list"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!(house.as_str()));
        }
        for (name, degree) in [("Sun", 0.0), ("Moon", 60.0)] {
            let point = point_from_degree(degree, name, PointType::AstrologicalPoint).unwrap();
            document[name.to_lowercase()] = serde_json::to_value(point).unwrap();
        }
        document
    };
    let returning = |name: &str, kind: &str| {
        let mut document = manual(name);
        for field in ["year", "month", "day", "hour", "minute"] {
            document.as_object_mut().unwrap().remove(field);
        }
        for field in [
            "city",
            "nation",
            "lng",
            "lat",
            "tz_str",
            "iso_formatted_local_datetime",
            "iso_formatted_utc_datetime",
            "julian_day",
            "day_of_week",
        ] {
            document[field] = serde_json::Value::Null;
        }
        document["return_type"] = serde_json::json!(kind);
        serde_json::from_value::<Box<ReturnSubject>>(document).unwrap()
    };
    let dated: Box<Subject> = serde_json::from_value(manual("Dated second")).unwrap();
    let first = returning("First solar return", "Solar");
    let second = returning("Second lunar return", "Lunar");
    let options = ChartDataOptions {
        include_house_comparison: true,
        include_relationship_score: false,
        ..ChartDataOptions::with_defaults()
    };
    let first_json = serde_json::to_value(first.as_ref()).unwrap();
    let second_cases: [(&str, ChartSubjectRef<'_>, serde_json::Value); 2] = [
        (
            "Return/Dated",
            dated.as_ref().into(),
            serde_json::to_value(dated.as_ref()).unwrap(),
        ),
        (
            "Return/Return",
            second.as_ref().into(),
            serde_json::to_value(second.as_ref()).unwrap(),
        ),
    ];
    let results: Vec<_> = second_cases
        .into_iter()
        .map(|(label, second, expected)| {
            (
                label,
                expected,
                create_chart_data_with_models(
                    ChartType::Transit,
                    first.as_ref().into(),
                    Some(second),
                    &options,
                ),
            )
        })
        .collect();
    // Compute both actual public inputs before asserting so the old model-rank
    // refusal remains visible for each independent canonical combination.
    let refusals: Vec<_> = results
        .iter()
        .filter_map(|(label, _, result)| {
            result
                .as_ref()
                .err()
                .map(|error| format!("{label}: {error}"))
        })
        .collect();
    assert!(
        refusals.is_empty(),
        "canonical chart inputs refused: {refusals:?}"
    );
    for (label, expected_second, result) in results {
        let result = result.expect("both canonical combinations were admitted");
        assert_eq!(result.chart_type(), ChartType::Transit, "{label}");
        assert!(!result.aspects().is_empty(), "{label}");
        let expected_points = ["Sun", "Moon"].map(str::to_owned);
        assert_eq!(
            result.active_points(),
            expected_points.as_slice(),
            "{label}"
        );
        let tagged = serde_json::to_value(&result).unwrap();
        let variants = tagged.as_object().unwrap();
        assert_eq!(
            variants.len(),
            1,
            "{label}: existing chart enum serialization"
        );
        let chart = variants.values().next().unwrap();
        assert_eq!(chart["first_subject"], first_json, "{label}");
        assert_eq!(chart["second_subject"], expected_second, "{label}");
        assert!(
            chart.get("house_comparison").is_none(),
            "{label}: first Return is outside the source house-comparison gate"
        );
        for field in ["year", "month", "day", "hour", "minute"] {
            assert!(
                chart["first_subject"].get(field).is_none(),
                "{label}: fabricated {field}"
            );
        }
    }
}

/// Stored chart analyses retain their supplied metadata; these controls read
/// owned documents and consume existing context/report paths without a factory.
mod stored_chart_result_admission {
    use kerykeion_core::analysis::house_comparison::{HouseComparison, PointInHouse};
    use kerykeion_core::reports::report::{ReportGenerator, ReportModel};
    use kerykeion_core::subjects::chart_data::{
        Angularity, AnySubject, ChartData, DualChartData, ElementDistribution, QualityDistribution,
        SingleChartData, Stellium, chart_data_from_model_document,
    };
    use kerykeion_core::subjects::context::{
        dual_chart_data_to_context, house_comparison_to_context, point_in_house_to_context,
        single_chart_data_to_context,
    };
    use serde_json::{Value, json};

    /// Plain labels deliberately exercise metadata rather than enum conversion.
    fn point() -> Value {
        json!({"point_name":"00031", "point_degree":12.5, "point_sign":"00022",
               "point_owner_name":"Owned first", "point_owner_house_number":-1,
               "point_owner_house_name":"owned house", "projected_house_number":300,
               "projected_house_name":"owned target", "projected_house_owner_name":"Owned second"})
    }

    /// Include each required and defaulted directional ring without computing it.
    fn comparison(point: Value) -> Value {
        json!({"first_subject_name":"Owned first", "second_subject_name":"Owned second",
               "first_points_in_second_houses":[point.clone()],
               "second_points_in_first_houses":[point.clone()],
               "first_cusps_in_second_houses":[point.clone()],
               "second_cusps_in_first_houses":[point]})
    }

    /// Already-recorded elemental fields need not be recomputed from a subject.
    fn element() -> Value {
        json!({"fire":25.0, "earth":3.0, "air":2.0, "water":1.0,
               "fire_percentage":10, "earth_percentage":20,
               "air_percentage":30, "water_percentage":40})
    }

    /// Already-recorded modal fields use the same scalar boundary independently.
    fn quality() -> Value {
        json!({"cardinal":1.5, "fixed":2.5, "mutable":3.5,
               "cardinal_percentage":10, "fixed_percentage":20, "mutable_percentage":70})
    }

    /// Change only scalar spellings in one owned test object, retaining its keys.
    fn numeric_text(value: &mut Value) {
        for value in value.as_object_mut().unwrap().values_mut() {
            if value.is_number() {
                *value = json!(format!(" \t{value}\n"));
            }
        }
    }

    #[test]
    fn stored_house_comparison_scalar_fields_reach_every_ring_and_context() {
        let numeric = point();
        let expected: PointInHouse = serde_json::from_value(numeric.clone()).unwrap();
        let mut raw = numeric.clone();
        raw["point_degree"] = json!("1_2.5");
        raw["point_owner_house_number"] = json!("-1.0");
        raw["projected_house_number"] = json!("3_00");
        let actual: PointInHouse = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(actual, expected);
        let expected_context = point_in_house_to_context(&expected, false, None);
        assert!(expected_context.contains("00022"));
        assert!(expected_context.contains("owned target"));
        assert_eq!(
            point_in_house_to_context(&actual, false, None),
            expected_context
        );
        let expected: HouseComparison = serde_json::from_value(comparison(numeric)).unwrap();
        let actual: HouseComparison = serde_json::from_value(comparison(raw)).unwrap();
        assert_eq!(actual, expected);
        assert_eq!(
            house_comparison_to_context(&actual, false),
            house_comparison_to_context(&expected, false)
        );
    }

    #[test]
    fn stored_distribution_angularity_and_stellium_scalars_use_shared_admission() {
        let mut raw_element = element();
        numeric_text(&mut raw_element);
        raw_element["fire"] = json!("2_5.0");
        let expected: ElementDistribution = serde_json::from_value(element()).unwrap();
        let actual: ElementDistribution = serde_json::from_value(raw_element.clone()).unwrap();
        assert_eq!(actual, expected);
        raw_element["fire"] = json!(true);
        raw_element["fire_percentage"] = json!(true);
        let actual: ElementDistribution = serde_json::from_value(raw_element).unwrap();
        assert_eq!((actual.fire, actual.fire_percentage), (1.0, 1));
        let mut raw_quality = quality();
        numeric_text(&mut raw_quality);
        let expected: QualityDistribution = serde_json::from_value(quality()).unwrap();
        let actual: QualityDistribution = serde_json::from_value(raw_quality).unwrap();
        assert_eq!(actual, expected);
        let angularity: Angularity = serde_json::from_value(json!({
            "point":"00031", "angle":"owned angle", "distance":"1_2.5"
        }))
        .unwrap();
        assert_eq!(angularity.distance, 12.5);
        assert_eq!(angularity.angle, "owned angle");
        let stellium: Stellium = serde_json::from_value(json!({
            "house":"-1.0", "points":["00031"]
        }))
        .unwrap();
        assert_eq!(stellium.house, -1);
        assert_eq!(stellium.points, ["00031"]);
    }

    /// Existing retained subjects are used only as owners of these analyses.
    /// No position, house, distribution, aspect or stellium is recalculated.
    fn chart(dual: bool) -> Value {
        let mut value = super::load_json(if dual { "synastry.json" } else { "natal.json" });
        value["aspects"] = json!([]);
        value["active_aspects"] = json!([]);
        value["element_distribution"] = element();
        value["quality_distribution"] = quality();
        let angularity = json!([{"point":"00031", "angle":"owned angle", "distance":12.5}]);
        let stellium = json!([{"house":300, "points":["00031"]}]);
        if dual {
            value["house_comparison"] = comparison(point());
            value["relationship_score"] = Value::Null;
            for field in ["first_subject_angularities", "second_subject_angularities"] {
                value[field] = angularity.clone();
            }
            for field in ["first_subject_stelliums", "second_subject_stelliums"] {
                value[field] = stellium.clone();
            }
        } else {
            value["angularities"] = angularity;
            value["stelliums"] = stellium;
        }
        value
    }

    /// Leave nominal subject payloads untouched while varying all analysis slots.
    fn raw_chart(dual: bool) -> Value {
        let mut value = chart(dual);
        numeric_text(&mut value["element_distribution"]);
        numeric_text(&mut value["quality_distribution"]);
        for &field in if dual {
            &["first_subject_angularities", "second_subject_angularities"][..]
        } else {
            &["angularities"][..]
        } {
            value[field][0]["distance"] = json!("1_2.5");
        }
        for &field in if dual {
            &["first_subject_stelliums", "second_subject_stelliums"][..]
        } else {
            &["stelliums"][..]
        } {
            value[field][0]["house"] = json!("3_00.0");
        }
        if dual {
            let mut raw = point();
            numeric_text(&mut raw);
            value["house_comparison"] = comparison(raw);
        }
        value
    }

    #[test]
    fn stored_single_dual_chart_results_retain_nominal_readers_context_and_report() {
        let raw_single = raw_chart(false);
        let raw_dual = raw_chart(true);
        // This canonical reader already serves scalar analyses through its
        // shared numeric_fields boundary; the direct declarations must agree.
        let canonical = chart_data_from_model_document(&raw_single).unwrap();
        let ChartData::CanonicalSingle(canonical) = canonical else {
            panic!("single owner");
        };
        assert!(matches!(&canonical.subject, AnySubject::Dated(_)));
        assert_eq!(canonical.element_distribution.fire, 25.0);
        let canonical = chart_data_from_model_document(&raw_dual).unwrap();
        let ChartData::CanonicalDual(canonical) = canonical else {
            panic!("dual owner");
        };
        assert!(matches!(&canonical.first_subject, AnySubject::Dated(_)));
        assert!(matches!(&canonical.second_subject, AnySubject::Dated(_)));
        assert_eq!(canonical.first_subject_stelliums[0].house, 300);
        let expected_single: Box<SingleChartData> = serde_json::from_value(chart(false)).unwrap();
        let actual_single: Box<SingleChartData> = serde_json::from_value(raw_single).unwrap();
        assert_eq!(actual_single, expected_single);
        let context = single_chart_data_to_context(&expected_single);
        assert_eq!(single_chart_data_to_context(&actual_single), context);
        let render_single = |value: &SingleChartData| {
            ReportGenerator::with_defaults(ReportModel::SingleChart(value))
                .generate_report(None, None)
                .unwrap()
        };
        assert_eq!(
            render_single(&actual_single),
            render_single(&expected_single)
        );
        let expected_dual: Box<DualChartData> = serde_json::from_value(chart(true)).unwrap();
        let actual_dual: Box<DualChartData> = serde_json::from_value(raw_dual).unwrap();
        assert_eq!(actual_dual, expected_dual);
        let context = dual_chart_data_to_context(&expected_dual);
        assert!(context.contains("00031"));
        assert_eq!(dual_chart_data_to_context(&actual_dual), context);
        let render_dual = |value: &DualChartData| {
            ReportGenerator::with_defaults(ReportModel::DualChart(value))
                .generate_report(None, None)
                .unwrap()
        };
        assert_eq!(render_dual(&actual_dual), render_dual(&expected_dual));
    }

    #[test]
    fn stored_chart_scalar_admission_preserves_required_defaults_null_and_text() {
        let mut optional = point();
        optional
            .as_object_mut()
            .unwrap()
            .remove("point_owner_house_number");
        let actual: PointInHouse = serde_json::from_value(optional.clone()).unwrap();
        assert_eq!(actual.point_owner_house_number, None);
        optional["point_owner_house_number"] = Value::Null;
        let actual: PointInHouse = serde_json::from_value(optional).unwrap();
        assert_eq!(actual.point_owner_house_number, None);
        for (field, invalid) in [
            ("point_degree", Value::Null),
            ("point_degree", json!("NaN")),
            ("projected_house_number", json!("1.5")),
            ("point_owner_house_number", json!(u64::MAX)),
            ("point_sign", json!(31)),
        ] {
            let mut value = point();
            value[field] = invalid;
            assert!(
                serde_json::from_value::<PointInHouse>(value).is_err(),
                "{field}"
            );
        }
        let mut missing = element();
        missing.as_object_mut().unwrap().remove("fire");
        assert!(serde_json::from_value::<ElementDistribution>(missing).is_err());
        let mut null = quality();
        null["cardinal"] = Value::Null;
        assert!(serde_json::from_value::<QualityDistribution>(null).is_err());
        let mut comparison = comparison(point());
        comparison
            .as_object_mut()
            .unwrap()
            .remove("first_cusps_in_second_houses");
        comparison
            .as_object_mut()
            .unwrap()
            .remove("second_cusps_in_first_houses");
        let decoded: HouseComparison = serde_json::from_value(comparison.clone()).unwrap();
        assert!(decoded.first_cusps_in_second_houses.is_empty());
        comparison
            .as_object_mut()
            .unwrap()
            .remove("first_points_in_second_houses");
        assert!(serde_json::from_value::<HouseComparison>(comparison).is_err());
        let empty: Stellium = serde_json::from_value(json!({"house":"1"})).unwrap();
        assert!(empty.points.is_empty());
        assert!(serde_json::from_value::<Stellium>(json!({"house":"1", "points":null})).is_err());
        assert!(
            serde_json::from_value::<Angularity>(
                json!({"point":"owned", "angle":"owned", "distance":null})
            )
            .is_err()
        );
    }
}
