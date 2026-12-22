//! Byte-exact conformance for side-grid glyph identities.
//!
//! Replays the pinned-Python side-grid emitters
//! (`validation/references/reference-side-grid-glyphs/cases.json`, dumped from the
//! read-only Kerykeion 6.0.3 checkout by
//! `tools/reference/dump_side_grid_glyphs_reference.py` over hand-built EN rows — no
//! backend, no network) through the Rust emitters: zero allowances.
//!
//! This locks the three [`kerykeion_core::rendering::charts::resolve_glyph_id`] arms inside
//! the side grids — known names keep their own symbol (`#Sun`),
//! pair midpoints share `#Midpoint`, names with no dedicated symbol (catalog
//! stars) fall back to `#FixedStar` — in the main planet table and in both
//! house-comparison tables. Pin fact (verified at `f7608a1`): these emitters
//! resolve the glyph from the bare point name only; the settings-aware
//! `glyph_id` override lives in the aspect-grid headers and the wheel point
//! emitter.

use kerykeion_core::rendering::side_grids::{ComparisonGridOptions, PlanetGridOptions};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use kerykeion_core::analysis::house_comparison::HouseComparison;
use kerykeion_core::configuration::translations::{ChartLanguage, Translator};
use kerykeion_core::foundation::models::ChartPoint;
use kerykeion_core::rendering::side_grids::{
    draw_house_comparison_grid, draw_main_planet_grid, draw_single_house_comparison_grid,
};
use kerykeion_core::subjects::chart_data::ChartType;

fn cases() -> Vec<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-side-grid-glyphs/cases.json");
    serde_json::from_str(&fs::read_to_string(&path).expect("read cases.json"))
        .expect("parse cases.json")
}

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

fn translator() -> Translator {
    Translator::new(ChartLanguage::En)
}

#[test]
fn side_grid_glyph_identities_match_python() {
    for case in cases() {
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let expected = case["expected"].as_str().expect("svg");
        let labels = translator();
        let ink = payload["ink"].as_str().unwrap();
        let x = payload["x"].as_i64().unwrap();
        let y = payload["y"].as_i64().unwrap();
        let actual = match name {
            "planet_glyph_identities" => {
                let points: Vec<ChartPoint> =
                    serde_json::from_value(payload["points"].clone()).expect("parse points");
                let rows: Vec<&ChartPoint> = points.iter().collect();
                let kind = ChartType::parse(payload["chart_type"].as_str().unwrap())
                    .expect("parse chart type");
                draw_main_planet_grid(
                    &rows,
                    PlanetGridOptions {
                        title: payload["title"].as_str().unwrap(),
                        subject_name: payload["name"].as_str().unwrap(),
                        chart_type: kind,
                        text_color: ink,
                        x_position: x,
                        y_position: y,
                        show_out_of_bounds: payload["oob"].as_bool().unwrap(),
                    },
                    &labels,
                )
                .unwrap()
            }
            "comparison_glyph_identities" => {
                let comparison: HouseComparison =
                    serde_json::from_value(payload["comparison"].clone())
                        .expect("parse comparison");
                let active: HashSet<String> =
                    serde_json::from_value(payload["active"].clone()).expect("parse active");
                draw_house_comparison_grid(
                    &comparison,
                    &active,
                    ComparisonGridOptions {
                        owner_subject_number: payload["owner"].as_u64().unwrap_or(1) as u8,
                        text_color: ink,
                        title: payload["title"].as_str().unwrap_or(""),
                        x_position: x,
                        y_position: y,
                    },
                    payload["point_label"].as_str().unwrap(),
                    [
                        payload["first_label"].as_str().unwrap(),
                        payload["second_label"].as_str().unwrap(),
                    ],
                    &labels,
                )
                .unwrap()
            }
            "single_comparison_glyph_identities" => {
                let comparison: HouseComparison =
                    serde_json::from_value(payload["comparison"].clone())
                        .expect("parse comparison");
                let active: HashSet<String> =
                    serde_json::from_value(payload["active"].clone()).expect("parse active");
                draw_single_house_comparison_grid(
                    &comparison,
                    &active,
                    ComparisonGridOptions {
                        owner_subject_number: payload["owner"].as_u64().unwrap_or(2) as u8,
                        text_color: ink,
                        title: payload["title"].as_str().unwrap_or(""),
                        x_position: x,
                        y_position: y,
                    },
                    payload["point_label"].as_str().unwrap(),
                    payload["house_label"].as_str().unwrap(),
                    &labels,
                )
                .unwrap()
            }
            other => panic!("unknown glyph case {other}"),
        };
        check(name, &actual, expected);
    }
}
