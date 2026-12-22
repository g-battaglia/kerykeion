//! SVG metadata-pass conformance against pinned Python.
//!
//! Inputs: owned fixtures in `validation/references/reference-svg-metadata/`
//! (Kerykeion 6.0.3, no backend; see
//! `tools/reference/dump_svg_metadata_reference.py`). The reference calls the real
//! `ChartDrawer._rebase_glyph_centers` classmethod plus the real
//! `_inject_projected_house_metadata` / `_inject_analysis_metadata`
//! methods over stub drawers whose subjects are the repo's own
//! `reference-return-chartdata/natal_subject.json` payload patched to a
//! fixed cusp/point geometry (the patch spec ships in `cases.json`, so
//! both sides rebuild identical subjects).
//!
//! Comparisons are byte-exact (zero allowances). Two pinned adaptations:
//! values `float()` rejects raise `ValueError` in Python while the Rust
//! port leaves the attribute untouched (unreachable through the
//! renderers, which only write numeric centres), and a house list that is
//! not twelve long is skipped in Rust where the source would
//! `IndexError` (likewise unreachable: subjects always carry twelve
//! houses).

use std::collections::HashMap;
use std::path::PathBuf;

use kerykeion_core::analysis::aspects::ActiveAspectConfig;
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::rendering::charts::{ChartDrawer, rebase_glyph_centers};
use kerykeion_core::subjects::chart_data::{
    Angularity, ChartData, ChartType, DualChartData, ElementDistribution, QualityDistribution,
    SingleChartData, Stellium,
};

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn ref_dir() -> PathBuf {
    workspace().join("validation/references/reference-svg-metadata")
}

fn load_cases() -> serde_json::Value {
    let text = std::fs::read_to_string(ref_dir().join("cases.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn rebase_matches_pinned_python() {
    let cases = load_cases();
    for case in cases["rebase"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        let svg = case["svg"].as_str().unwrap();
        let scale = case["scale"].as_f64().unwrap();
        let tx = case["tx"].as_f64().unwrap();
        let ty = case["ty"].as_f64().unwrap();
        if let Some(error) = case.get("python_error").and_then(|v| v.as_str()) {
            // Pinned divergence: Python raises where Rust passes through.
            assert!(
                error.starts_with("ValueError: could not convert string to float: "),
                "{id}: unexpected pinned error text: {error}"
            );
            assert_eq!(
                rebase_glyph_centers(svg, scale, tx, ty),
                svg,
                "{id}: malformed value must pass through"
            );
            continue;
        }
        let expected = case["expected"].as_str().unwrap();
        assert_eq!(rebase_glyph_centers(svg, scale, tx, ty), expected, "{id}");
    }
}

/// Load the shared base subject both sides patch to the fixed geometry.
fn load_base_subject(geometry: &serde_json::Value) -> Subject {
    const SUBJECT: &str = "reference-return-chartdata/natal_subject.json";
    let recorded = std::path::Path::new(geometry["subject_file"].as_str().unwrap());
    assert!(recorded.ends_with(SUBJECT));
    let text = std::fs::read_to_string(workspace().join("validation/references").join(SUBJECT))
        .expect("base subject fixture");
    serde_json::from_str(&text).unwrap()
}

fn set_point_abs(subject: &mut Subject, name: &str, abs_pos: f64) {
    let slot = match name {
        "Sun" => &mut subject.sun,
        "Moon" => &mut subject.moon,
        "Mercury" => &mut subject.mercury,
        "Venus" => &mut subject.venus,
        "Mars" => &mut subject.mars,
        "Jupiter" => &mut subject.jupiter,
        _ => panic!("unsupported patch point: {name}"),
    };
    slot.as_mut().expect("patch point present").abs_pos = abs_pos;
}

fn active_point(name: &str) -> AstrologicalPoint {
    match name {
        "Sun" => AstrologicalPoint::Sun,
        "Moon" => AstrologicalPoint::Moon,
        "Mercury" => AstrologicalPoint::Mercury,
        "Venus" => AstrologicalPoint::Venus,
        "Mars" => AstrologicalPoint::Mars,
        "Jupiter" => AstrologicalPoint::Jupiter,
        _ => panic!("unsupported active point: {name}"),
    }
}

fn house_slot_mut(
    subject: &mut Subject,
    index: usize,
) -> &mut kerykeion_core::foundation::models::ChartPoint {
    match index {
        0 => &mut subject.first_house,
        1 => &mut subject.second_house,
        2 => &mut subject.third_house,
        3 => &mut subject.fourth_house,
        4 => &mut subject.fifth_house,
        5 => &mut subject.sixth_house,
        6 => &mut subject.seventh_house,
        7 => &mut subject.eighth_house,
        8 => &mut subject.ninth_house,
        9 => &mut subject.tenth_house,
        10 => &mut subject.eleventh_house,
        11 => &mut subject.twelfth_house,
        _ => panic!("house index out of range: {index}"),
    }
}

/// Rebuild one patched subject from the shared geometry spec.
fn patched_subject(geometry: &serde_json::Value, cusps_key: &str, points_key: &str) -> Subject {
    let mut subject = load_base_subject(geometry);
    let cusps = geometry[cusps_key].as_array().unwrap();
    assert_eq!(cusps.len(), 12, "geometry spec carries twelve cusps");
    for (i, cusp) in cusps.iter().enumerate() {
        house_slot_mut(&mut subject, i).abs_pos = cusp.as_f64().unwrap();
    }
    let mut active = Vec::new();
    for point in geometry[points_key].as_array().unwrap() {
        let name = point["name"].as_str().unwrap();
        set_point_abs(&mut subject, name, point["abs_pos"].as_f64().unwrap());
        active.push(active_point(name));
    }
    subject.active_points = active;
    subject
}

fn empty_distributions() -> (ElementDistribution, QualityDistribution) {
    let totals = HashMap::new();
    (
        ElementDistribution::from_totals(&totals).unwrap(),
        QualityDistribution::from_totals(&totals).unwrap(),
    )
}

fn dual_data(
    first: Subject,
    second: Subject,
    first_angularities: Vec<Angularity>,
    first_stelliums: Vec<Stellium>,
    second_angularities: Vec<Angularity>,
    second_stelliums: Vec<Stellium>,
) -> ChartData {
    let (elements, qualities) = empty_distributions();
    let mut active_points: Vec<String> = first
        .active_points
        .iter()
        .map(|point| point.as_str().to_owned())
        .collect();
    for point in &second.active_points {
        let name = point.as_str().to_owned();
        if !active_points.contains(&name) {
            active_points.push(name);
        }
    }
    ChartData::Dual(Box::new(DualChartData {
        chart_type: ChartType::Transit,
        first_subject: first,
        second_subject: second,
        second_return_type: None,
        first_return_type: None,
        aspects: Vec::new(),
        element_distribution: elements,
        quality_distribution: qualities,
        first_subject_angularities: first_angularities,
        first_subject_stelliums: first_stelliums,
        second_subject_angularities: second_angularities,
        second_subject_stelliums: second_stelliums,
        house_comparison: None,
        relationship_score: None,
        active_points,
        active_aspects: vec![ActiveAspectConfig {
            name: "conjunction".to_owned(),
            orb: 10.0,
        }],
    }))
}

fn single_data(
    subject: Subject,
    angularities: Vec<Angularity>,
    stelliums: Vec<Stellium>,
) -> ChartData {
    let (elements, qualities) = empty_distributions();
    let active_points = subject
        .active_points
        .iter()
        .map(|point| point.as_str().to_owned())
        .collect();
    ChartData::Single(Box::new(SingleChartData {
        chart_type: ChartType::Natal,
        subject,
        aspects: Vec::new(),
        element_distribution: elements,
        quality_distribution: qualities,
        angularities,
        stelliums,
        active_points,
        active_aspects: vec![ActiveAspectConfig {
            name: "conjunction".to_owned(),
            orb: 10.0,
        }],
        single_return_type: None,
        composite_info: None,
    }))
}

fn load_angularities(items: &serde_json::Value) -> Vec<Angularity> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|item| Angularity {
            point: item["point"].as_str().unwrap().to_owned(),
            angle: item["angle"].as_str().unwrap().to_owned(),
            distance: item["distance"].as_f64().unwrap(),
        })
        .collect()
}

fn load_stelliums(items: &serde_json::Value) -> Vec<Stellium> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|item| Stellium {
            house: item["house"].as_i64().unwrap(),
            points: item["points"]
                .as_array()
                .unwrap()
                .iter()
                .map(|name| name.as_str().unwrap().to_owned())
                .collect(),
        })
        .collect()
}

#[test]
fn projected_matches_pinned_python() {
    let cases = load_cases();
    let geometry = &cases["geometry"];
    for case in cases["projected"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        let svg = case["svg"].as_str().unwrap();
        let expected = case["expected"].as_str().unwrap();
        let data = if id == "single-silent" {
            single_data(
                patched_subject(geometry, "first_cusps", "first_points"),
                Vec::new(),
                Vec::new(),
            )
        } else {
            dual_data(
                patched_subject(geometry, "first_cusps", "first_points"),
                patched_subject(geometry, "second_cusps", "second_points"),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
            )
        };
        let drawer = ChartDrawer::new(&data).unwrap();
        assert_eq!(
            drawer.inject_projected_house_metadata(svg),
            expected,
            "{id}"
        );
    }
}

#[test]
fn analysis_matches_pinned_python() {
    let cases = load_cases();
    let geometry = &cases["geometry"];
    for case in cases["analysis"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        let svg = case["svg"].as_str().unwrap();
        let expected = case["expected"].as_str().unwrap();
        let angularities = load_angularities(&case["angularities"]);
        let stelliums = load_stelliums(&case["stelliums"]);
        let data = if case["is_dual"].as_bool().unwrap() {
            dual_data(
                patched_subject(geometry, "first_cusps", "first_points"),
                patched_subject(geometry, "second_cusps", "second_points"),
                angularities,
                stelliums,
                load_angularities(&case["second_angularities"]),
                Vec::new(),
            )
        } else {
            single_data(
                patched_subject(geometry, "first_cusps", "first_points"),
                angularities,
                stelliums,
            )
        };
        let drawer = ChartDrawer::new(&data).unwrap();
        assert_eq!(drawer.inject_analysis_metadata(svg), expected, "{id}");
    }
}
