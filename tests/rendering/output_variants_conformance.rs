//! Byte-exact conformance of the chart output variants against the pinned
//! Python reference.
//!
//! The cases under `validation/references/reference-output-variants/cases.json` are
//! owned synthetic fixtures (see
//! `tools/reference/dump_output_variants_reference.py` and `provenance.json`):
//! fixed SVG strings through the pinned Kerykeion 6.0.3
//! `ChartDrawer._apply_svg_post_processing` (the `minify=False` arms call
//! the real method; the `minify=True` arms replicate the source
//! `svg_polish`-fallback formula guarded by a pinned-source-text check —
//! `svg_polish` output itself is never vendored), the real
//! `_wheel_only_viewbox` at several radii/margins, and the real dual
//! `draw_transit_aspect_grid` union call at the grid-only `(50, 250)`
//! origin with the real dual `_grid_only_viewbox` arm. The Rust entry
//! points must reproduce them byte-identically: zero allowances.

use std::fs;
use std::path::PathBuf;

use kerykeion_core::analysis::aspects::{Aspect, AspectSetting};
use kerykeion_core::foundation::utilities::inline_css_variables_in_svg;
use kerykeion_core::rendering::aspect_grids::GridPlanet;
use kerykeion_core::rendering::aspect_grids::{draw_transit_aspect_grid, grid_only_viewbox};
use kerykeion_core::rendering::charts::{
    apply_svg_post_processing, fallback_minify_svg, wheel_only_viewbox,
};

fn reference_cases() -> Vec<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-output-variants/cases.json");
    serde_json::from_str(&fs::read_to_string(&path).expect("read cases.json"))
        .expect("parse cases.json")
}

fn case<'a>(cases: &'a [serde_json::Value], name: &str) -> &'a serde_json::Value {
    cases
        .iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("missing case {name}"))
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

#[test]
fn post_processing_matches_pinned_arms() {
    let cases = reference_cases();
    let mut count = 0;
    for entry in &cases {
        if entry["kind"] != "post" {
            continue;
        }
        let name = entry["name"].as_str().expect("case name");
        let payload = &entry["payload"];
        let input = payload["input"].as_str().expect("input");
        let css = payload["remove_css_variables"].as_bool().expect("CSS flag");
        // These recorded minify cases intentionally capture the source
        // exception formula, not successful SVG Polish output. Exercise the
        // named fallback; native success has its own exact fixture suite.
        let actual = if payload["minify"].as_bool().expect("minify") {
            fallback_minify_svg(&if css {
                inline_css_variables_in_svg(input)
            } else {
                input.to_owned()
            })
        } else {
            apply_svg_post_processing(input, false, css)
        };
        check(name, &actual, entry["expected"].as_str().expect("expected"));
        count += 1;
    }
    assert_eq!(count, 5, "post-processing case count drifted");
}

#[test]
fn wheel_only_viewbox_matches_pinned_framing() {
    let cases = reference_cases();
    let mut count = 0;
    for entry in &cases {
        if entry["kind"] != "viewbox" {
            continue;
        }
        let name = entry["name"].as_str().expect("case name");
        let payload = &entry["payload"];
        let actual = wheel_only_viewbox(
            payload["main_radius"].as_f64().expect("main_radius"),
            payload["margin"].as_i64().expect("margin"),
        );
        check(name, &actual, entry["expected"].as_str().expect("expected"));
        count += 1;
    }
    assert_eq!(count, 4, "viewBox case count drifted");
}

#[test]
fn dual_grid_only_matches_pinned_origin_and_viewbox() {
    let cases = reference_cases();
    for name in ["dual_grid_union", "dual_grid_empty"] {
        let entry = case(&cases, name);
        let payload = &entry["payload"];
        let planets: Vec<GridPlanet> =
            serde_json::from_value(payload["planets"].clone()).expect("parse planets");
        let aspects: Vec<Aspect> =
            serde_json::from_value(payload["aspects"].clone()).expect("parse aspects");
        let settings: Vec<AspectSetting> =
            serde_json::from_value(payload["settings"].clone()).expect("parse settings");
        let grid = draw_transit_aspect_grid(
            "#000000",
            &planets,
            &aspects,
            payload["x"].as_i64().expect("x") as i32,
            payload["y"].as_i64().expect("y") as i32,
            payload["box"].as_i64().expect("box") as i32,
            Some(&settings),
        );
        check(name, &grid, entry["expected"].as_str().expect("expected"));
        let active = planets.iter().filter(|p| p.is_active).count();
        let viewbox = grid_only_viewbox(active, true, 10);
        assert_eq!(
            viewbox,
            payload["viewbox"].as_str().expect("viewbox"),
            "case {name}: dual grid-only viewBox mismatch"
        );
    }
}
