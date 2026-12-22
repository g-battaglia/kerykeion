//! Conformance for the modern content-aware cluster separation model.
//!
//! Compares [`kerykeion_core::rendering::modern_separation`] against the pinned-Python
//! reference (`validation/references/reference-separation/cases.json`, dumped by
//! `tools/reference/dump_separation_reference.py` from AST-scoped evals of the pinned
//! `draw_modern._pair_required_separation` / `_resolve_planet_collisions` /
//! `_isotonic_non_decreasing` closed over the real constants and the real
//! `normalize_degree` — no package import, no backend).
//!
//! Coverage: ported constants (exact), the three row-radii sets (exact), 219
//! pair separations (6 profile pairs × 12 mid-angles × 3 rings + a
//! zero-clearance arm per ring), and 14 resolver wheels (comfortable, tight
//! pair, stellium, seam crowd, exact ties, a 14-point natal-like spread, an
//! over-subscribed 52-point wheel pinning the clearance-bisection arm, the
//! uniform-fallback arm, mixed missing profiles, both dual rings, marker
//! asymmetry, singleton and empty).
//!
//! Tolerance, predeclared: separations and display angles compare within
//! `1e-9` degrees. The algorithm is op-order-faithful `f64`, but the pair
//! mid-angle enters through host `sin`/`cos`, whose implementations may differ
//! by a unit in the last place across platforms; `1e-9` degrees (~4e-12 wheel
//! units at the tightest radius) absorbs that and nothing more. Everything
//! else is exact: ordering, lengths, settled flags, the clearance arms, and
//! the parsed bisection target within the source `%.2f` log rendering
//! (±0.005). All reference floats round-trip through JSON shortest-repr.
//!
//! Explicit gap: no reference wheel trips the orientation non-convergence
//! warning (the 32-round ratchet converges on every case, including the
//! over-subscribed one), so the warning arm is pinned by code review of the
//! mirrored message text, not by a runtime case.

use std::path::PathBuf;

use kerykeion_core::rendering::modern_profiles::{
    ClusterRowProfile, MODERN_NATAL_DEGREES_Y, MODERN_NATAL_MINUTES_Y, MODERN_NATAL_PLANET_GLYPH_Y,
    MODERN_NATAL_RX_Y, MODERN_NATAL_SIGN_Y, MODERN_SYN_INNER_DEGREES_Y, MODERN_SYN_INNER_MINUTES_Y,
    MODERN_SYN_INNER_PLANET_GLYPH_Y, MODERN_SYN_INNER_RX_Y, MODERN_SYN_INNER_SIGN_Y,
    MODERN_SYN_OUTER_DEGREES_Y, MODERN_SYN_OUTER_MINUTES_Y, MODERN_SYN_OUTER_PLANET_GLYPH_Y,
    MODERN_SYN_OUTER_RX_Y, MODERN_SYN_OUTER_SIGN_Y,
};
use kerykeion_core::rendering::modern_separation::{
    ClusterRowRadii, MODERN_CLEARANCE_SEARCH_ITERATIONS, MODERN_DEFAULT_CLUSTER_CLEARANCE,
    MODERN_FEASIBLE_TOTAL_DEGREES, MODERN_ORIENTATION_REFINEMENT_ROUNDS,
    MODERN_WRAP_SEARCH_ITERATIONS, SeparationEntry, pair_required_separation,
    resolve_planet_collisions,
};
use serde_json::Value;

/// Predeclared cross-implementation allowance for trig-dependent quantities.
const TRIG_ALLOWANCE: f64 = 1e-9;

fn cases() -> Value {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "validation/references",
        "reference-separation",
        "cases.json",
    ]
    .iter()
    .collect();
    let text = std::fs::read_to_string(&path).expect("read separation reference");
    serde_json::from_str(&text).expect("parse separation reference")
}

fn f64_value(value: &Value) -> f64 {
    value.as_f64().expect("float field")
}

fn profile(value: &Value) -> ClusterRowProfile {
    let row = |key: &str| -> (f64, f64) {
        let items = value
            .get(key)
            .expect("row key")
            .as_array()
            .expect("row array");
        assert_eq!(items.len(), 2, "row has two entries");
        (f64_value(&items[0]), f64_value(&items[1]))
    };
    ClusterRowProfile {
        glyph: row("glyph"),
        degrees: row("degrees"),
        sign: row("sign"),
        minutes: row("minutes"),
        rx: value.get("rx").and_then(|rx| {
            if rx.is_null() {
                None
            } else {
                let items = rx.as_array().expect("rx array");
                assert_eq!(items.len(), 2, "rx has two entries");
                Some((f64_value(&items[0]), f64_value(&items[1])))
            }
        }),
    }
}

fn radii(value: &Value) -> ClusterRowRadii {
    ClusterRowRadii {
        glyph: f64_value(&value["glyph"]),
        degrees: f64_value(&value["degrees"]),
        sign: f64_value(&value["sign"]),
        minutes: f64_value(&value["minutes"]),
        rx: f64_value(&value["rx"]),
    }
}

#[test]
fn constants_match_the_pin_exactly() {
    let constants = &cases()["constants"];
    let exact = |key: &str| -> f64 { f64_value(&constants[key]) };
    assert_eq!(exact("CENTER"), 50.0);
    assert_eq!(exact("PLANET_MIN_SEPARATION"), 7.75);
    assert_eq!(exact("SYN_OUTER_MIN_SEPARATION"), 5.75);
    assert_eq!(exact("SYN_INNER_MIN_SEPARATION"), 9.0);
    assert_eq!(
        exact("FEASIBLE_TOTAL_DEGREES"),
        MODERN_FEASIBLE_TOTAL_DEGREES
    );
    assert_eq!(
        exact("DEFAULT_CLUSTER_CLEARANCE"),
        MODERN_DEFAULT_CLUSTER_CLEARANCE
    );
    assert_eq!(exact("NATAL_PLANET_GLYPH_Y"), MODERN_NATAL_PLANET_GLYPH_Y);
    assert_eq!(exact("NATAL_DEGREES_Y"), MODERN_NATAL_DEGREES_Y);
    assert_eq!(exact("NATAL_SIGN_Y"), MODERN_NATAL_SIGN_Y);
    assert_eq!(exact("NATAL_MINUTES_Y"), MODERN_NATAL_MINUTES_Y);
    assert_eq!(exact("NATAL_RX_Y"), MODERN_NATAL_RX_Y);
    assert_eq!(
        exact("SYN_OUTER_PLANET_GLYPH_Y"),
        MODERN_SYN_OUTER_PLANET_GLYPH_Y
    );
    assert_eq!(exact("SYN_OUTER_DEGREES_Y"), MODERN_SYN_OUTER_DEGREES_Y);
    assert_eq!(exact("SYN_OUTER_SIGN_Y"), MODERN_SYN_OUTER_SIGN_Y);
    assert_eq!(exact("SYN_OUTER_MINUTES_Y"), MODERN_SYN_OUTER_MINUTES_Y);
    assert_eq!(exact("SYN_OUTER_RX_Y"), MODERN_SYN_OUTER_RX_Y);
    assert_eq!(
        exact("SYN_INNER_PLANET_GLYPH_Y"),
        MODERN_SYN_INNER_PLANET_GLYPH_Y
    );
    assert_eq!(exact("SYN_INNER_DEGREES_Y"), MODERN_SYN_INNER_DEGREES_Y);
    assert_eq!(exact("SYN_INNER_SIGN_Y"), MODERN_SYN_INNER_SIGN_Y);
    assert_eq!(exact("SYN_INNER_MINUTES_Y"), MODERN_SYN_INNER_MINUTES_Y);
    assert_eq!(exact("SYN_INNER_RX_Y"), MODERN_SYN_INNER_RX_Y);
    assert_eq!(
        constants["_WRAP_SEARCH_ITERATIONS"].as_u64().expect("int"),
        MODERN_WRAP_SEARCH_ITERATIONS as u64
    );
    assert_eq!(
        constants["_CLEARANCE_SEARCH_ITERATIONS"]
            .as_u64()
            .expect("int"),
        MODERN_CLEARANCE_SEARCH_ITERATIONS as u64
    );
    assert_eq!(
        constants["_ORIENTATION_REFINEMENT_ROUNDS"]
            .as_u64()
            .expect("int"),
        MODERN_ORIENTATION_REFINEMENT_ROUNDS as u64
    );
}

#[test]
fn row_radii_match_the_pin_exactly() {
    let sets = &cases()["radii_sets"];
    for (key, expected) in [
        ("natal", ClusterRowRadii::natal()),
        ("dual_outer", ClusterRowRadii::dual_outer()),
        ("dual_inner", ClusterRowRadii::dual_inner()),
    ] {
        let reference = radii(&sets[key]);
        assert_eq!(reference, expected, "radii set {key}");
    }
}

#[test]
fn pair_separations_match_within_trig_allowance() {
    let reference = cases();
    let profiles = &reference["profiles"];
    let radii_sets = &reference["radii_sets"];
    let pair_cases = reference["pair_cases"].as_array().expect("pair array");
    assert_eq!(pair_cases.len(), 219, "pair battery size");
    let mut worst = 0.0f64;
    for case in pair_cases {
        let first = profile(&profiles[case["first"].as_str().expect("profile key")]);
        let second = profile(&profiles[case["second"].as_str().expect("profile key")]);
        let set = radii(&radii_sets[case["radii"].as_str().expect("radii key")]);
        let mid = f64_value(&case["mid_angle"]);
        let clearance = f64_value(&case["clearance"]);
        let ceiling = f64_value(&case["ceiling"]);
        let expected = f64_value(&case["required"]);
        let got = pair_required_separation(&first, &second, mid, &set, clearance, ceiling).unwrap();
        let error = (got - expected).abs();
        worst = worst.max(error);
        assert!(
            error <= TRIG_ALLOWANCE,
            "pair {}×{} @ {mid}° ({}): got {got}, want {expected}",
            case["first"].as_str().unwrap_or("?"),
            case["second"].as_str().unwrap_or("?"),
            case["radii"].as_str().unwrap_or("?"),
        );
        assert!(got <= ceiling, "ceiling arm holds");
    }
    eprintln!("worst pair-separation deviation: {worst:.3e}°");
}

#[test]
fn resolver_wheels_match_within_trig_allowance() {
    let reference = cases();
    let profiles = &reference["profiles"];
    let radii_sets = &reference["radii_sets"];
    let resolve_cases = reference["resolve_cases"]
        .as_array()
        .expect("resolve array");
    assert_eq!(resolve_cases.len(), 14, "resolve battery size");
    let mut worst = 0.0f64;
    for case in resolve_cases {
        let name = case["name"].as_str().expect("case name");
        let angles = case["angles"].as_array().expect("angles");
        let keys = case["profiles"].as_array().expect("profile keys");
        assert_eq!(angles.len(), keys.len(), "{name}: parallel inputs");
        let entries: Vec<SeparationEntry> = angles
            .iter()
            .zip(keys.iter())
            .map(|(angle, key)| SeparationEntry {
                angle: f64_value(angle),
                profile: if key.is_null() {
                    None
                } else {
                    Some(profile(&profiles[key.as_str().expect("profile key")]))
                },
            })
            .collect();
        let row_radii = if case["radii"].is_null() {
            None
        } else {
            Some(radii(
                &radii_sets[case["radii"].as_str().expect("radii key")],
            ))
        };
        let clearance = f64_value(&case["clearance"]);
        let ceiling = f64_value(&case["ceiling"]);
        let outcome =
            resolve_planet_collisions(&entries, ceiling, row_radii.as_ref(), clearance).unwrap();
        let placed = case["placed"].as_array().expect("placed array");
        assert_eq!(outcome.placed.len(), placed.len(), "{name}: cluster count");
        // Ascending true-angle order, like the source's sorted return.
        let mut last = f64::NEG_INFINITY;
        for cluster in &outcome.placed {
            assert!(cluster.angle >= last, "{name}: ascending order");
            last = cluster.angle;
        }
        for (cluster, expected) in outcome.placed.iter().zip(placed.iter()) {
            assert_eq!(
                cluster.angle,
                f64_value(&expected["angle"]),
                "{name}: true angle"
            );
            let error = (cluster.display_angle - f64_value(&expected["display_angle"])).abs();
            worst = worst.max(error);
            assert!(
                error <= TRIG_ALLOWANCE,
                "{name}: display of {}°: got {}, want {}",
                cluster.angle,
                cluster.display_angle,
                expected["display_angle"],
            );
        }
        // Log-derived arms: the warning pins non-convergence, the info pins
        // the clearance bisection (parsed to the source %.2f rendering).
        let logs = case["logs"].as_array().expect("logs");
        let warnings = logs.iter().filter(|log| log["level"] == "WARNING").count();
        assert_eq!(outcome.settled, warnings == 0, "{name}: settled arm");
        let infos: Vec<&Value> = logs.iter().filter(|log| log["level"] == "INFO").collect();
        if infos.is_empty() {
            assert_eq!(
                outcome.effective_clearance, clearance,
                "{name}: clearance untouched"
            );
        } else {
            assert_eq!(infos.len(), 1, "{name}: single bisection log");
            let message = infos[0]["message"].as_str().expect("log text");
            let to = message
                .split(" to ")
                .nth(1)
                .and_then(|tail| tail.split(' ').next())
                .and_then(|number| number.parse::<f64>().ok())
                .expect("parse bisection target");
            assert!(
                outcome.effective_clearance < clearance,
                "{name}: air yielded"
            );
            assert!(
                (outcome.effective_clearance - to).abs() <= 0.005,
                "{name}: effective clearance {}, logged {to}",
                outcome.effective_clearance,
            );
        }
    }
    eprintln!("worst display-angle deviation: {worst:.3e}°");
}
