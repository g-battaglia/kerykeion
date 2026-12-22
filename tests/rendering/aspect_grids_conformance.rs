//! Byte-exact conformance of the aspect-grid emitters against the pinned
//! Python reference.
//!
//! The cases under `validation/references/reference-grids/grids.json` are owned
//! synthetic fixtures (see `tools/reference/dump_grids_reference.py` and
//! `provenance.txt`): hand-built planet/aspect rows rendered by the pinned
//! Kerykeion 6.0.3 pure emitters with no backend involved. The Rust
//! emitters deserialize the same rows into their own models and must
//! re-render them byte-identically: zero allowances.

use std::fs;
use std::path::PathBuf;

use kerykeion_core::analysis::aspects::{Aspect, AspectSetting};
use kerykeion_core::rendering::aspect_grids::{
    GridPlanet, TransitAspectListOptions, draw_aspect_grid, draw_transit_aspect_grid,
    draw_transit_aspect_list,
};

fn reference_cases() -> Vec<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-grids/grids.json");
    serde_json::from_str(&fs::read_to_string(&path).expect("read grids.json"))
        .expect("parse grids.json")
}

/// Byte-exact comparison with a located first difference.
fn check(name: &str, actual: &str, expected: &str) {
    if actual != expected {
        let actual_lines: Vec<&str> = actual.split('>').collect();
        let expected_lines: Vec<&str> = expected.split('>').collect();
        let first = actual_lines
            .iter()
            .zip(expected_lines.iter())
            .position(|(a, e)| a != e)
            .unwrap_or(actual_lines.len().min(expected_lines.len()));
        panic!(
            "case {name}: mismatch at segment {first}:\n  actual:   {:?}\n  expected: {:?}",
            actual_lines.get(first),
            expected_lines.get(first),
        );
    }
}

fn planets(value: &serde_json::Value) -> Vec<GridPlanet> {
    serde_json::from_value(value["planets"].clone()).expect("parse planets")
}

fn aspects(value: &serde_json::Value) -> Vec<Aspect> {
    serde_json::from_value(value["aspects"].clone()).expect("parse aspects")
}

fn settings(value: &serde_json::Value) -> Option<Vec<AspectSetting>> {
    if value["settings"].is_null() {
        None
    } else {
        Some(serde_json::from_value(value["settings"].clone()).expect("parse settings"))
    }
}

fn render(case: &serde_json::Value) -> String {
    let name = case["name"].as_str().expect("case name");
    let kind = case["kind"].as_str().expect("case kind");
    match kind {
        "tri" => {
            let x = case["x"].as_i64().expect("x") as i32;
            let y = case["y"].as_i64().expect("y") as i32;
            let planets = planets(case);
            let aspects = aspects(case);
            let settings = settings(case);
            draw_aspect_grid("#000000", &planets, &aspects, x, y, settings.as_deref())
        }
        "transit" => {
            let x = case["x"].as_i64().expect("x") as i32;
            let y = case["y"].as_i64().expect("y") as i32;
            let boxed = case["box"].as_i64().expect("box") as i32;
            let planets = planets(case);
            let aspects = aspects(case);
            let settings = settings(case);
            draw_transit_aspect_grid(
                "#000000",
                &planets,
                &aspects,
                x,
                y,
                boxed,
                settings.as_deref(),
            )
        }
        "list" => {
            let title = case["title"].as_str().expect("title");
            let aspects = aspects(case);
            let owned;
            let settings: &[AspectSetting] = match settings(case) {
                Some(list) => {
                    owned = list;
                    &owned
                }
                None => &[],
            };
            let mut options = TransitAspectListOptions::default();
            if let Some(height) = case["options"]["chart_height"].as_f64() {
                options.chart_height = Some(height);
            }
            draw_transit_aspect_list(title, &aspects, settings, &options).unwrap()
        }
        other => panic!("case {name}: unknown kind {other}"),
    }
}

#[test]
fn aspect_grids_match_pinned_python_byte_exact() {
    let cases = reference_cases();
    assert!(!cases.is_empty(), "no reference cases");
    for case in &cases {
        let name = case["name"].as_str().expect("case name");
        let expected = case["expected"].as_str().expect("expected");
        check(name, &render(case), expected);
    }
}

#[test]
fn aspect_grid_case_names_are_stable() {
    let cases = reference_cases();
    let names: Vec<&str> = cases
        .iter()
        .map(|case| case["name"].as_str().expect("case name"))
        .collect();
    assert_eq!(
        names,
        vec![
            "tri_basic",
            "tri_no_settings",
            "tri_filtered",
            "tri_empty",
            "tri_glyph_override",
            "transit_basic",
            "transit_no_settings",
            "list_basic",
            "list_wrap",
            "list_overflow",
            "list_tall",
            "list_tall_height",
            "list_missing_symbol",
        ]
    );
}
