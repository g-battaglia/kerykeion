//! `kr:` metadata-vocabulary parser conformance vs pinned Python.
//!
//! Inputs: owned fixtures in `validation/references/reference-svg-metadata-parse/`
//! (Kerykeion 6.0.3, no backend; see
//! `tools/reference/dump_svg_metadata_parse_reference.py`). The reference calls the
//! real `svg_metadata.parse_chart_points` / `parse_indicators` on fixed
//! synthetic SVG documents covering the full state run, shuffled trailing
//! order with single quotes, integer display angles, missing
//! `kr:horoscope` (ring `"0"`), missing `kr:slug` (skip), non-point nodes,
//! missing/non-wheel transforms, an unterminated tag, a `kr:node`-not-first
//! tag, and an escaped `kr:nearpoint` (returned raw, without unescaping).
//!
//! Comparisons are struct-for-struct. Malformed numeric state and angularity
//! distances now return checked conversion errors instead of silently dropping
//! fields; the retained source error texts are checked separately.

use std::path::PathBuf;

use kerykeion_core::rendering::charts::{
    ChartPointTag, IndicatorTag, parse_chart_points, parse_indicators,
};

fn ref_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-svg-metadata-parse")
}

fn load_cases() -> serde_json::Value {
    let text = std::fs::read_to_string(ref_dir().join("cases.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn expected_point(value: &serde_json::Value) -> ChartPointTag {
    let optional_float = |name: &str| value[name].as_f64();
    let optional_string = |name: &str| value[name].as_str().map(std::string::ToString::to_string);
    ChartPointTag {
        slug: value["slug"].as_str().unwrap().to_owned(),
        horoscope: value["horoscope"].as_str().unwrap().to_owned(),
        display_angle: value["display_angle"].as_f64().unwrap(),
        sign: optional_string("sign"),
        sign_position: optional_float("sign_position"),
        retrograde: value["retrograde"].as_bool().unwrap(),
        motion_state: optional_string("motion_state"),
        speed: optional_float("speed"),
        declination: optional_float("declination"),
        out_of_bounds: value["out_of_bounds"].as_bool().unwrap(),
        angularities: value["angularities"]
            .as_array()
            .unwrap()
            .iter()
            .map(|pair| {
                (
                    pair[0].as_str().unwrap().to_owned(),
                    pair[1].as_f64().unwrap(),
                )
            })
            .collect(),
        stellium: optional_string("stellium"),
        magnitude: optional_float("magnitude"),
        near_point: optional_string("near_point"),
        orb: optional_float("orb"),
    }
}

#[test]
fn points_match_pinned_python() {
    let cases = load_cases();
    let doc = &cases["points"];
    let svg = doc["svg"].as_str().unwrap();
    let expected: Vec<ChartPointTag> = doc["expected"]
        .as_array()
        .unwrap()
        .iter()
        .map(expected_point)
        .collect();
    assert_eq!(parse_chart_points(svg).unwrap(), expected);
}

#[test]
fn indicators_match_pinned_python() {
    let cases = load_cases();
    let doc = &cases["indicators"];
    let svg = doc["svg"].as_str().unwrap();
    let expected: Vec<IndicatorTag> = doc["expected"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| IndicatorTag {
            slug: value["slug"].as_str().unwrap().to_owned(),
            horoscope: value["horoscope"].as_str().unwrap().to_owned(),
            true_angle: value["true_angle"].as_f64().unwrap(),
        })
        .collect();
    assert_eq!(parse_indicators(svg).unwrap(), expected);
}

/// Malformed metadata retains the original checked conversion failure.
#[test]
fn malformed_numbers_fail_without_dropping_fields() {
    let cases = load_cases();
    for case in cases["adaptations"].as_array().unwrap() {
        let svg = case["svg"].as_str().unwrap();
        let error = case["python_error"].as_str().unwrap();
        let expected = error.strip_prefix("ValueError: ").unwrap();
        assert_eq!(parse_chart_points(svg).unwrap_err().to_string(), expected);
    }
}
