//! Exact binary64 conformance for dense modern cluster layouts.
//!
//! Engine-free deterministic angle patterns and abstract ink rectangles are
//! evaluated by the pinned pure Python resolver under Python 3.12. Cases cover
//! orientation refinement, clearance reduction, wrap-window clipping and
//! seam-crossing crowds. Every final angle and source index is exact; there is
//! no numerical allowance. Provenance accompanies the JSON fixture.

use kerykeion_core::rendering::modern_profiles::ClusterRowProfile;
use kerykeion_core::rendering::modern_separation::{
    ClusterRowRadii, SeparationEntry, resolve_planet_collisions,
};
use serde_json::Value;

fn number(value: &Value) -> f64 {
    value.as_f64().expect("binary64 number")
}

fn profile(value: &Value) -> ClusterRowProfile {
    let row = |name: &str| (number(&value[name][0]), number(&value[name][1]));
    ClusterRowProfile {
        glyph: row("glyph"),
        degrees: row("degrees"),
        sign: row("sign"),
        minutes: row("minutes"),
        rx: value.get("rx").map(|_| row("rx")),
    }
}

#[test]
fn dense_layouts_match_reference_angles_exactly() {
    let cases: Value = serde_json::from_str(include_str!(
        "../../validation/references/reference-modern-exact/cases.json"
    ))
    .expect("parse pure geometry fixtures");
    for case in cases.as_array().expect("case array") {
        let entries: Vec<_> = case["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| SeparationEntry {
                angle: number(&entry["angle"]),
                profile: Some(profile(&entry["row_half_widths"])),
            })
            .collect();
        let radii = &case["row_radii"];
        let radii = ClusterRowRadii {
            glyph: number(&radii["glyph"]),
            degrees: number(&radii["degrees"]),
            sign: number(&radii["sign"]),
            minutes: number(&radii["minutes"]),
            rx: number(&radii["rx"]),
        };
        let result = resolve_planet_collisions(
            &entries,
            number(&case["min_separation"]),
            Some(&radii),
            number(&case["clearance"]),
        )
        .unwrap();
        assert_eq!(result.settled, case["settled"].as_bool().unwrap());
        assert_eq!(
            result.effective_clearance.to_bits(),
            number(&case["effective_clearance"]).to_bits(),
            "case {} clearance",
            case["name"],
        );
        let expected = case["expected"].as_array().unwrap();
        assert_eq!(result.placed.len(), expected.len());
        for (actual, expected) in result.placed.iter().zip(expected) {
            assert_eq!(
                actual.source_index,
                expected["index"].as_u64().unwrap() as usize
            );
            assert_eq!(
                actual.display_angle.to_bits(),
                number(&expected["angle"]).to_bits(),
                "case {} source index {}: {} versus {}",
                case["name"],
                actual.source_index,
                actual.display_angle,
                number(&expected["angle"]),
            );
        }
    }
}
