//! Byte-exact conformance of the single-wheel dynamic sizing helpers
//! against the pinned Python reference.
//!
//! The cases under `validation/references/reference-single-sizing/cases.json` are
//! owned synthetic fixtures (see
//! `tools/reference/dump_single_sizing_reference.py`): stub single-wheel drawers
//! run the real pinned Kerykeion 6.0.3 sizing methods —
//! `_apply_dynamic_height_adjustment` (single arm),
//! `_adjust_height_for_extended_aspect_columns` (proven no-op on singles),
//! `_wheel_growth_scale`, `_calculate_grid_x_shift`,
//! `_estimate_required_width_full` (single arm),
//! `_minimum_width_for_chart_type` / `get_initial_width` and
//! `_dynamic_viewbox` — plus an `exec` of the verbatim
//! `full_wheel_transform` template block, with no backend. The Rust
//! `single_canvas_layout` / `wheel_growth_scale` /
//! `single_required_width` / `single_minimum_width` /
//! `single_full_wheel_transform` helpers rebuild the identical canvases
//! from the same inputs and must agree byte-exactly: zero allowances.
//! All reference floats are integer-valued, so JSON round-trips are exact.
//!
//! The grid shift itself is an input here, not a recomputation: its
//! estimator was proven byte-exact against the same real method in the
//! Side-grid sizing covers four shifts, including the Gauquelin layout.

use std::fs;
use std::path::PathBuf;

use kerykeion_core::rendering::charts::{
    MAIN_RADIUS, dual_viewbox, single_canvas_layout, single_full_wheel_transform,
    single_minimum_width, single_required_width, wheel_growth_scale,
};
use kerykeion_core::rendering::side_grids::gauquelin_column_width;

fn reference_cases() -> Vec<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-single-sizing/cases.json");
    serde_json::from_str(&fs::read_to_string(&path).expect("read cases.json"))
        .expect("parse cases.json")
}

fn f64_field(case: &serde_json::Value, section: &str, name: &str) -> f64 {
    case[section][name].as_f64().expect("float field")
}

fn i64_field(case: &serde_json::Value, section: &str, name: &str) -> i64 {
    case[section][name].as_i64().expect("int field")
}

/// Full single-wheel canvases: height, offsets, growth scale, width,
/// minimum, viewBox and wheel transform agree byte-exactly.
#[test]
fn layout_matches_pinned_python() {
    for case in reference_cases() {
        if case["kind"] != "layout" {
            continue;
        }
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let expected = &case["expected"];
        let n = payload["n"].as_u64().expect("n") as usize;
        let auto_size = payload["auto_size"].as_bool().expect("auto_size");
        let sectors = payload["sectors"].as_bool().unwrap_or(false);
        let shift = i64_field(&case, "expected", "grid_x_shift");

        let layout = single_canvas_layout(n);
        assert_eq!(
            layout.height,
            f64_field(&case, "expected", "height"),
            "{name}"
        );
        for key in [
            "wheel",
            "grid",
            "aspect_grid",
            "aspect_list",
            "title",
            "elements",
            "qualities",
            "lunar_phase",
            "bottom_left",
        ] {
            let actual = match key {
                "wheel" => layout.offsets.wheel,
                "grid" => layout.offsets.grid,
                "aspect_grid" => layout.offsets.aspect_grid,
                "aspect_list" => layout.offsets.aspect_list,
                "title" => layout.offsets.title,
                "elements" => layout.offsets.elements,
                "qualities" => layout.offsets.qualities,
                "lunar_phase" => layout.offsets.lunar_phase,
                _ => layout.offsets.bottom_left,
            };
            assert_eq!(
                actual,
                expected["offsets"][key].as_f64().expect("offset"),
                "{name}:{key}"
            );
        }

        let scale = wheel_growth_scale(auto_size, false, layout.height);
        assert_eq!(
            scale,
            f64_field(&case, "expected", "growth_scale"),
            "{name}:scale"
        );

        // The width estimate reads the same arms the reference stub took:
        // the unified Gauquelin column on sector-carrying wheels, the
        // standard planet/houses pair otherwise.
        let gauquelin_column = sectors.then(|| gauquelin_column_width(false));
        let required =
            single_required_width(n.max(1), shift, MAIN_RADIUS, gauquelin_column, 20).unwrap();
        let minimum = single_minimum_width(100.0 + 2.0 * MAIN_RADIUS + 20.0);
        assert_eq!(
            minimum,
            i64_field(&case, "expected", "minimum_width"),
            "{name}:minimum"
        );
        let width = if auto_size {
            required.max(minimum)
        } else {
            870
        };
        assert_eq!(width, i64_field(&case, "expected", "width"), "{name}:width");

        assert_eq!(
            dual_viewbox(width, layout.height),
            expected["viewbox"].as_str().expect("viewbox"),
            "{name}:viewbox"
        );
        let (returned_scale, translate_y, transform) =
            single_full_wheel_transform(layout.offsets.wheel, MAIN_RADIUS, scale);
        assert_eq!(returned_scale, scale, "{name}:returned scale");
        assert_eq!(
            translate_y,
            i64_field(&case, "expected", "wheel_translate_y"),
            "{name}:translate_y"
        );
        assert_eq!(
            transform,
            expected["full_wheel_transform"]
                .as_str()
                .expect("transform"),
            "{name}:transform"
        );
    }
}

/// Growth-scale gates: height ladder plus the auto-size-off and dual
/// arms, which always read 1.0.
#[test]
fn growth_scale_matches_pinned_python() {
    for case in reference_cases() {
        if case["kind"] != "scale" {
            continue;
        }
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let actual = wheel_growth_scale(
            payload["auto_size"].as_bool().expect("auto_size"),
            payload["dual"].as_bool().expect("dual"),
            payload["height"].as_f64().expect("height"),
        );
        assert_eq!(
            actual,
            f64_field(&case, "expected", "growth_scale"),
            "{name}"
        );
    }
}

/// The extended-aspect-columns pass is dual-only by construction: a
/// 14-point single wheel keeps the default height with 200 aspects, so
/// there is no second height pass to port.
#[test]
fn extended_columns_stay_dual_only() {
    let layout = single_canvas_layout(14);
    assert_eq!(layout.height, 550.0);
    for case in reference_cases() {
        if case["kind"] != "noop" {
            continue;
        }
        assert_eq!(
            case["expected"]["height_before"], case["expected"]["height_after"],
            "extended columns must not move a single-wheel canvas"
        );
    }
}
