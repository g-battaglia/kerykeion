//! Byte-exact conformance of the translated house-grid chaining origins
//! against the pinned Python reference.
//!
//! The cases under `validation/references/reference-house-grid-chaining/cases.json`
//! are owned synthetic fixtures (see
//! `tools/reference/dump_house_grid_chaining_reference.py` and `provenance.json`):
//! the real `ChartDrawer._house_grid_left_extent` / `_main_house_grid_x` /
//! `_secondary_house_grid_x` run once per chart language (all ten packs),
//! OOB combination and grid-shift arm over hand-built points. No backend,
//! no ephemeris, no network. The Rust helpers rebuild the same OOB
//! shapes, resolve the same `cusp` label through
//! `Translator::new(<language>)`, and must reproduce the extent float plus
//! both chained origins exactly: zero allowances.

use std::fs;
use std::path::PathBuf;

use kerykeion_core::configuration::translations::{ChartLanguage, Translator};
use kerykeion_core::foundation::models::ChartPoint;
use kerykeion_core::rendering::side_grids::{
    house_grid_left_extent, main_house_grid_x, main_house_grid_x_shifted, secondary_house_grid_x,
};

fn reference_cases() -> Vec<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-house-grid-chaining/cases.json");
    serde_json::from_str(&fs::read_to_string(&path).expect("read cases.json"))
        .expect("parse cases.json")
}

fn translator(language: &str) -> Translator {
    Translator::new(ChartLanguage::from_code(language).unwrap_or(ChartLanguage::En))
}

/// Minimal point with a controlled out-of-bounds flag: only the flag
/// feeds the chaining math (the right edge grows past the badge when any
/// point carries it and the flag is shown).
fn point(name: &str, oob: bool) -> ChartPoint {
    serde_json::from_value(serde_json::json!({
        "name": name,
        "quality": "Cardinal",
        "element": "Earth",
        "sign": "Cap",
        "sign_num": 9,
        "position": 10.0,
        "abs_pos": 280.0,
        "emoji": "*",
        "point_type": "AstrologicalPoint",
        "house": "First_House",
        "motion_state": "average",
        "speed": 1.0,
        "is_out_of_bounds": oob,
    }))
    .expect("build point")
}

#[test]
fn translated_chaining_origins_match_python() {
    let cases = reference_cases();
    assert!(!cases.is_empty(), "reference cases missing");
    let mut narrow = 0;
    for case in &cases {
        let name = case["name"].as_str().unwrap_or("?");
        let language = case["language"].as_str().unwrap_or("EN");
        let payload = &case["payload"];
        let labels = translator(language);
        let cusp = labels.translate("cusp", "Cusp");
        assert_eq!(
            cusp,
            payload["cusp"].as_str().unwrap_or("?"),
            "{name}: cusp label"
        );
        let has_oob = payload["has_oob_point"].as_bool().unwrap();
        let show_oob = payload["show_oob"].as_bool().unwrap();
        let shift = payload["shift"].as_i64().unwrap();
        let plain = point("Sun", false);
        let moon = point("Moon", has_oob);
        let rows: Vec<&ChartPoint> = vec![&plain, &moon];
        let left = house_grid_left_extent(&cusp);
        assert_eq!(left, case["left"].as_f64().unwrap(), "{name}: left extent");
        // The dual entry points always chain with shift 0; the single
        // entry point threads the drawer's multi-column shift.
        let main_x = if shift == 0 {
            main_house_grid_x(&rows, show_oob, &cusp).unwrap()
        } else {
            main_house_grid_x_shifted(&rows, show_oob, shift, &cusp).unwrap()
        };
        assert_eq!(main_x, case["main_x"].as_i64().unwrap(), "{name}: main_x");
        let second_x = secondary_house_grid_x(&rows, show_oob, &cusp).unwrap();
        assert_eq!(
            second_x,
            case["second_x"].as_i64().unwrap(),
            "{name}: second_x"
        );
        if main_x != 750 + shift {
            narrow += 1;
        }
    }
    // Guard against a degenerate battery where the minimum always wins
    // and the translated extent never matters: the OOB arms must move
    // the chained origin past the default in at least one language.
    assert!(narrow > 0, "no case exercises the chained arm");
}
