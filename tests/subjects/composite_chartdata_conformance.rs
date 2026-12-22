//! Composite chart-data conformance vs pinned Python.
//!
//! Inputs: owned fixtures in `validation/references/reference-composite-chartdata/`
//! (Kerykeion 6.0.3 + libephemeris 3.2.1, provenance in `provenance.json`;
//! see `tools/reference/dump_composite_chartdata_reference.py`). The parents are the
//! ordinary ChartA (Rome) / ChartB (Paris) pair. The Rust midpoint
//! composite is rebuilt with the Rust midpoint factory over the
//! deserialized Python parents (pure circular means over identical inputs
//! — no engine difference); the Davison wheel is the recast body carried
//! by the composite payload itself, so both cases compare pure chart-data
//! logic. The actual composite retains its own optional base metadata and
//! canonical class; no dated wheel or parent-derived civil labels are created.

use std::path::PathBuf;

use kerykeion_core::analysis::aspects::{Aspect, AspectMovement};
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::subjects::chart_data::{
    Angularity, AnySubject, ChartData, ChartDataOptions, ChartType, SingleChartData, Stellium,
    create_chart_data, create_composite_chart_data,
};
use kerykeion_core::subjects::composite::{
    CompositeChartType, CompositeHouseAnchor, CompositeSubjectFactory,
};

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn ref_dir() -> PathBuf {
    workspace().join("validation/references/reference-composite-chartdata")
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

/// Python field key for each ordinary point plus the four axes, in the
/// source model spelling.
fn ordinary_keys() -> Vec<(AstrologicalPoint, &'static str)> {
    vec![
        (AstrologicalPoint::Sun, "sun"),
        (AstrologicalPoint::Moon, "moon"),
        (AstrologicalPoint::Mercury, "mercury"),
        (AstrologicalPoint::Venus, "venus"),
        (AstrologicalPoint::Mars, "mars"),
        (AstrologicalPoint::Jupiter, "jupiter"),
        (AstrologicalPoint::Saturn, "saturn"),
        (AstrologicalPoint::Uranus, "uranus"),
        (AstrologicalPoint::Neptune, "neptune"),
        (AstrologicalPoint::Pluto, "pluto"),
        (
            AstrologicalPoint::TrueNorthLunarNode,
            "true_north_lunar_node",
        ),
        (AstrologicalPoint::Chiron, "chiron"),
        (AstrologicalPoint::Ascendant, "ascendant"),
        (AstrologicalPoint::MediumCoeli, "medium_coeli"),
        (AstrologicalPoint::Descendant, "descendant"),
        (AstrologicalPoint::ImumCoeli, "imum_coeli"),
    ]
}

fn house_keys() -> Vec<&'static str> {
    vec![
        "first_house",
        "second_house",
        "third_house",
        "fourth_house",
        "fifth_house",
        "sixth_house",
        "seventh_house",
        "eighth_house",
        "ninth_house",
        "tenth_house",
        "eleventh_house",
        "twelfth_house",
    ]
}

fn check_single_payload<S>(
    single: &SingleChartData<S>,
    expected: &serde_json::Value,
    context: &str,
) {
    assert_eq!(single.chart_type, ChartType::Composite, "{context}: kind");
    assert_eq!(
        expected["chart_type"].as_str().unwrap(),
        "Composite",
        "{context}: reference kind"
    );
    assert!(
        single.single_return_type.is_none(),
        "{context}: no return kind"
    );
    check_aspects(&single.aspects, &expected["aspects"], context);
    check_points(&single.active_points, &expected["active_points"], context);
    let want_aspects = expected["active_aspects"].as_array().unwrap();
    assert_eq!(
        single.active_aspects.len(),
        want_aspects.len(),
        "{context}: active_aspects count"
    );
    for (computed, exp) in single.active_aspects.iter().zip(want_aspects.iter()) {
        assert_eq!(computed.name, exp["name"].as_str().unwrap(), "{context}");
        let want_orb = exp["orb"].as_f64().unwrap();
        assert!(
            (computed.orb - want_orb).abs() < 1e-12,
            "{context}: aspect {} orb: got {}, want {want_orb}",
            computed.name,
            computed.orb
        );
    }
    check_distributions(elem_tuple(single), qual_tuple(single), expected, context);
    check_angularities(&single.angularities, &expected["angularities"], context);
    check_stelliums(&single.stelliums, &expected["stelliums"], context);
}

#[test]
fn midpoint_chart_data_matches_python() {
    let first = load_subject("parent_a.json");
    let second = load_subject("parent_b.json");
    let factory =
        CompositeSubjectFactory::new(&first, &second, None, CompositeHouseAnchor::Auto).unwrap();
    let composite = factory.midpoint().unwrap();
    assert_eq!(composite.composite_chart_type, CompositeChartType::Midpoint);

    // Wheel geometry: the Rust circular means reproduce the pinned averages.
    let reference = load_json("midpoint_composite.json");
    let wheel = composite.subject.as_ref();
    assert_eq!(wheel.name, reference["name"].as_str().unwrap());
    for (kind, key) in ordinary_keys() {
        let got = wheel.point(kind).map(|p| p.abs_pos);
        let want = reference[key]
            .as_object()
            .and_then(|o| o["abs_pos"].as_f64());
        match (got, want) {
            (Some(got), Some(want)) => assert!(
                (got - want).abs() < 1e-9,
                "midpoint {key}: got {got}, want {want}"
            ),
            (None, None) => {}
            (got, want) => panic!("midpoint {key}: presence differs: {got:?} vs {want:?}"),
        }
    }
    let cusps = wheel.cusp_longitudes();
    for (index, key) in house_keys().iter().enumerate() {
        let want = reference[key]["abs_pos"].as_f64().unwrap();
        assert!(
            (cusps[index] - want).abs() < 1e-9,
            "midpoint {key}: got {}, want {want}",
            cusps[index]
        );
    }

    let data = create_composite_chart_data(&composite, &ChartDataOptions::with_defaults()).unwrap();
    let ChartData::CanonicalSingle(single) = data else {
        panic!("midpoint composite chart must be single");
    };
    let expected = load_json("midpoint_chartdata.json");
    let AnySubject::Composite(stored) = &single.subject else {
        panic!("midpoint subject keeps its actual Composite class");
    };
    assert_eq!(
        stored.subject.as_ref(),
        wheel,
        "midpoint: original base fields"
    );
    assert_eq!(
        stored.first_subject.as_ref(),
        &first,
        "midpoint: first parent"
    );
    assert_eq!(
        stored.second_subject.as_ref(),
        &second,
        "midpoint: second parent"
    );
    assert_eq!(stored.is_diurnal, None, "midpoint: no sect");
    assert!(stored.city.is_none(), "midpoint: no parent location filler");
    check_single_payload(&single, &expected, "midpoint");

    // All midpoint speeds are unset, so every movement reads Static.
    assert!(
        single
            .aspects
            .iter()
            .all(|a| a.aspect_movement == AspectMovement::Static),
        "midpoint: static movements"
    );
}

#[test]
fn davison_chart_data_matches_python() {
    let first = load_subject("parent_a.json");
    let second = load_subject("parent_b.json");
    let reference = load_json("davison_composite.json");
    // The Davison recast calls the selected backend. The
    // chart-data slice reuses its positions verbatim for a pure-logic
    // comparison.
    let composite =
        kerykeion_core::subjects::composite::composite_from_model_document(&reference).unwrap();
    assert_eq!(composite.name, reference["name"].as_str().unwrap());
    assert_eq!(composite.first_subject.as_ref(), &first);
    assert_eq!(composite.second_subject.as_ref(), &second);

    let data = create_composite_chart_data(&composite, &ChartDataOptions::with_defaults()).unwrap();
    let ChartData::CanonicalSingle(single) = data else {
        panic!("davison composite chart must be single");
    };
    let expected = load_json("davison_chartdata.json");
    let AnySubject::Composite(stored) = &single.subject else {
        panic!("Davison subject keeps its actual Composite class");
    };
    assert_eq!(
        stored.as_ref(),
        &composite,
        "davison: original canonical subject"
    );
    assert_eq!(
        stored.first_subject.as_ref(),
        &first,
        "davison: first parent"
    );
    assert_eq!(
        stored.second_subject.as_ref(),
        &second,
        "davison: second parent"
    );
    assert_eq!(stored.is_diurnal, Some(true), "davison: sect");
    check_single_payload(&single, &expected, "davison");
}

#[test]
fn subject_typed_dispatcher_rejects_composite() {
    let first = load_subject("parent_a.json");
    let err = create_chart_data(
        ChartType::Composite,
        &first,
        None,
        &ChartDataOptions::with_defaults(),
    )
    .unwrap_err();
    let text = format!("{err:?}");
    assert!(
        text.contains("create_composite_chart_data"),
        "dispatcher names the typed constructor: {text}"
    );
}

#[test]
fn factory_composite_renders_classic_wheel() {
    use kerykeion_core::rendering::charts::ChartDrawer;

    let first = load_subject("parent_a.json");
    let second = load_subject("parent_b.json");
    let factory =
        CompositeSubjectFactory::new(&first, &second, None, CompositeHouseAnchor::Auto).unwrap();
    let composite = factory.midpoint().unwrap();
    let data = create_composite_chart_data(&composite, &ChartDataOptions::with_defaults()).unwrap();
    let drawer = ChartDrawer::new(&data).unwrap();
    let rendered = drawer.render().unwrap();
    assert!(
        rendered.svg.contains("Composite Chart: ChartA and ChartB"),
        "factory composite titles the wheel from both parents"
    );
    assert!(rendered.svg.contains("Composite Chart - Midpoints"));
    assert!(!rendered.svg.contains("$top_left_0"));
}
