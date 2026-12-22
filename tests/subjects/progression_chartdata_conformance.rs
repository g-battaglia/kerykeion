//! Progression chart-data conformance vs pinned Python.
//!
//! Inputs: owned fixtures in `validation/references/reference-progression-chartdata/`
//! (Kerykeion 6.0.3 + libephemeris 3.2.1, provenance in `provenance.json`;
//! see `tools/reference/dump_progression_chartdata_reference.py`). The natal subject
//! was cast from birth data and the progressed chart built with the genuine
//! `SecondaryProgressionFactory.compute(target_year=2020)` day-for-a-year
//! pipeline. The Rust factory re-runs on the deserialized Python subject
//! positions, so this compares pure chart-data logic with identical inputs.
//! House comparison is covered
//! separately in `tests/sky/relationship_score_house_comparison_conformance.rs` (same pair shape).
//!
//! The suite also pins the source pipeline identity: with the same pair and
//! default options, `Progression` and `Transit` differ only in the
//! `chart_type` label (same fixed/moving flags, same predictive orbs, same
//! first-subject distributions).

use std::path::PathBuf;

use kerykeion_core::analysis::aspects::{Aspect, AspectMovement};
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::subjects::chart_data::{
    Angularity, ChartData, ChartDataOptions, ChartType, Stellium, create_progression_chart_data,
};

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn ref_dir() -> PathBuf {
    workspace().join("validation/references/reference-progression-chartdata")
}

fn load_subject(name: &str) -> Subject {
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

fn build_progression() -> kerykeion_core::subjects::chart_data::DualChartData {
    let natal = load_subject("natal_subject.json");
    let progressed = load_subject("progressed_subject.json");
    let data =
        create_progression_chart_data(&natal, &progressed, &ChartDataOptions::with_defaults())
            .unwrap();
    let ChartData::Dual(dual) = data else {
        panic!("progression chart must be dual");
    };
    assert_eq!(dual.chart_type, ChartType::Progression);
    *dual
}

#[test]
fn progression_chart_data_matches_reference() {
    let dual = build_progression();
    let expected = load_json("progression.json");
    assert_eq!(
        expected["chart_type"].as_str().unwrap(),
        "Progression",
        "reference chart type"
    );
    check_aspects(&dual.aspects, &expected["aspects"], "progression");
    check_points(
        &dual.active_points,
        &expected["active_points"],
        "progression",
    );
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
        "progression",
    );
    check_angularities(
        &dual.first_subject_angularities,
        &expected["first_subject_angularities"],
        "progression first",
    );
    check_stelliums(
        &dual.first_subject_stelliums,
        &expected["first_subject_stelliums"],
        "progression first",
    );
    check_angularities(
        &dual.second_subject_angularities,
        &expected["second_subject_angularities"],
        "progression second",
    );
    check_stelliums(
        &dual.second_subject_stelliums,
        &expected["second_subject_stelliums"],
        "progression second",
    );
    // No return kind travels on progression pairs (stays `None`, skipped
    // from JSON like the Transit payloads).
    assert!(dual.second_return_type.is_none());
}

#[test]
fn progression_matches_transit_pipeline_except_label() {
    use kerykeion_core::subjects::chart_data::{create_chart_data, create_transit_chart_data};

    let natal = load_subject("natal_subject.json");
    let progressed = load_subject("progressed_subject.json");
    let options = ChartDataOptions::with_defaults();
    let ChartData::Dual(progression) =
        create_chart_data(ChartType::Progression, &natal, Some(&progressed), &options).unwrap()
    else {
        panic!("progression chart must be dual");
    };
    let ChartData::Dual(transit) =
        create_transit_chart_data(&natal, &progressed, &options).unwrap()
    else {
        panic!("transit chart must be dual");
    };
    // Same pair, same defaults: only the chart-type label differs.
    let mut progression_as_value = serde_json::to_value(&*progression).unwrap();
    let mut transit_as_value = serde_json::to_value(&*transit).unwrap();
    progression_as_value["chart_type"] = serde_json::json!("Transit");
    transit_as_value["chart_type"] = serde_json::json!("Transit");
    assert_eq!(
        progression_as_value, transit_as_value,
        "progression and transit agree except for the chart-type label"
    );
}

#[test]
fn factory_progression_renders_end_to_end() {
    use kerykeion_core::rendering::charts::{ChartDrawer, ChartDrawerOptions, ChartStyle};

    let natal = load_subject("natal_subject.json");
    let progressed = load_subject("progressed_subject.json");
    let data =
        create_progression_chart_data(&natal, &progressed, &ChartDataOptions::with_defaults())
            .unwrap();
    let options = ChartDrawerOptions {
        style: ChartStyle::Classic,
        ..ChartDrawerOptions::default()
    };
    let drawer = ChartDrawer::with_options(&data, options).unwrap();
    let rendered = drawer.render().unwrap();
    assert!(
        rendered.svg.contains("Progression"),
        "factory-built progression chart renders with its title"
    );
}

#[test]
fn progression_requires_second_subject() {
    use kerykeion_core::subjects::chart_data::create_chart_data;

    let natal = load_subject("natal_subject.json");
    let err = create_chart_data(
        ChartType::Progression,
        &natal,
        None,
        &ChartDataOptions::with_defaults(),
    )
    .unwrap_err();
    assert!(format!("{err}").contains("Second subject is required for Progression charts."));
}
