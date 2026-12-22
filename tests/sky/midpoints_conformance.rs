//! Midpoints and midpoint aspects vs pinned Python.
//!
//! The reference payloads in `validation/references/reference-midpoints/` were produced by
//! `tools/reference/dump_midpoints_reference.py` (Kerykeion 6.0.3, libephemeris 3.2.1).
//! Each subject payload is deserialized into the Rust [`Subject`](kerykeion_core::foundation::models::Subject)
//! model and the midpoint factory re-run on the same positions: this checks
//! pure-logic agreement.
//!
//! Structural fields (names, signs, aspect names, counts, order) compare
//! exactly; longitudes and orbs compare within 1e-9 (the midpoint is a
//! vector mean through `cos`/`sin`/`atan2`, whose last-ulp rounding is a
//! platform libm property, not a port decision).

use std::path::PathBuf;

use kerykeion_core::analysis::midpoints::MidpointFactory;
use kerykeion_core::foundation::models::Subject;

const FLOAT_TOL: f64 = 1e-9;

fn reference_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("validation/references/reference-midpoints")
}

fn load_subject(case: &str) -> Subject {
    let raw = std::fs::read_to_string(reference_dir().join(format!("subject_{case}.json")))
        .unwrap_or_else(|_| {
            panic!("missing subject_{case}.json; regenerate with tools/reference/dump_midpoints_reference.py")
        });
    serde_json::from_str(&raw).expect("reference subject deserializes into Subject")
}

fn reference_json(name: &str) -> serde_json::Value {
    let raw = std::fs::read_to_string(reference_dir().join(name)).unwrap_or_else(|_| {
        panic!("missing {name}; regenerate with tools/reference/dump_midpoints_reference.py")
    });
    serde_json::from_str(&raw).expect("reference payload is valid JSON")
}

fn assert_float_eq(actual: f64, expected: f64, context: &str) {
    assert!(
        (actual - expected).abs() <= FLOAT_TOL,
        "{context}: {actual} vs reference {expected}"
    );
}

fn check_table(
    case: &str,
    reference_name: &str,
    actual: &[kerykeion_core::analysis::midpoints::Midpoint],
) {
    let expected = reference_json(reference_name);
    let entries = expected.as_array().expect("reference is a JSON array");
    assert_eq!(actual.len(), entries.len(), "pair count for {case}");
    for (mid, item) in actual.iter().zip(entries.iter()) {
        let ctx = format!("{case} {}/{}", mid.point_a, mid.point_b);
        assert_eq!(mid.point_a, item["point_a"].as_str().unwrap(), "{ctx}");
        assert_eq!(mid.point_b, item["point_b"].as_str().unwrap(), "{ctx}");
        assert_float_eq(
            mid.point_a_abs_pos,
            item["point_a_abs_pos"].as_f64().unwrap(),
            &ctx,
        );
        assert_float_eq(
            mid.point_b_abs_pos,
            item["point_b_abs_pos"].as_f64().unwrap(),
            &ctx,
        );
        assert_float_eq(
            mid.midpoint_abs_pos,
            item["midpoint_abs_pos"].as_f64().unwrap(),
            &ctx,
        );
        assert_eq!(
            mid.midpoint_sign,
            item["midpoint_sign"].as_str().unwrap(),
            "{ctx}"
        );
        assert_float_eq(
            mid.midpoint_position,
            item["midpoint_position"].as_f64().unwrap(),
            &ctx,
        );
        assert_float_eq(
            mid.midpoint_modulus_90,
            item["midpoint_modulus_90"].as_f64().unwrap(),
            &ctx,
        );
        let expected_aspects = item["aspects_to_midpoint"]
            .as_array()
            .expect("aspects list");
        assert_eq!(
            mid.aspects_to_midpoint.len(),
            expected_aspects.len(),
            "activation count for {ctx}"
        );
        for (hit, want) in mid.aspects_to_midpoint.iter().zip(expected_aspects.iter()) {
            let actx = format!("{ctx} <- {}", hit.point_name);
            assert_eq!(
                hit.point_name,
                want["point_name"].as_str().unwrap(),
                "{actx}"
            );
            assert_float_eq(
                hit.point_abs_pos,
                want["point_abs_pos"].as_f64().unwrap(),
                &actx,
            );
            assert_eq!(hit.aspect, want["aspect"].as_str().unwrap(), "{actx}");
            assert_eq!(
                hit.aspect_degrees,
                want["aspect_degrees"].as_i64().unwrap(),
                "{actx}"
            );
            assert_float_eq(hit.orb, want["orb"].as_f64().unwrap(), &actx);
        }
    }
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn rome_default_table_matches() {
    let subject = load_subject("rome");
    let out = MidpointFactory::compute(&subject, None, true, 1.0, None).unwrap();
    check_table("rome", "midpoints_rome_default.json", &out);
}

#[test]
fn sydney_default_table_matches() {
    let subject = load_subject("sydney");
    let out = MidpointFactory::compute(&subject, None, true, 1.0, None).unwrap();
    check_table("sydney", "midpoints_sydney_default.json", &out);
}

#[test]
fn whole_sign_default_table_matches() {
    let subject = load_subject("whole");
    let out = MidpointFactory::compute(&subject, None, true, 1.0, None).unwrap();
    check_table("whole", "midpoints_whole_default.json", &out);
}

#[test]
fn bare_tables_carry_no_activations() {
    for case in ["rome", "sydney", "whole"] {
        let subject = load_subject(case);
        let out = MidpointFactory::compute(&subject, None, false, 1.0, None).unwrap();
        assert_eq!(out.len(), 91, "pair count for {case}");
        assert!(out.iter().all(|m| m.aspects_to_midpoint.is_empty()));
        check_table(case, &format!("midpoints_{case}_bare.json"), &out);
    }
}

#[test]
fn subset_selection_matches() {
    let subject = load_subject("rome");
    let active = strings(&["Sun", "Moon", "Mars"]);
    let out = MidpointFactory::compute(&subject, Some(&active), true, 1.0, None).unwrap();
    check_table("subset", "midpoints_rome_subset.json", &out);
}

#[test]
fn narrow_orb_whitelist_matches() {
    let subject = load_subject("rome");
    let aspects = strings(&["conjunction", "opposition"]);
    let out = MidpointFactory::compute(&subject, None, true, 3.0, Some(&aspects)).unwrap();
    check_table("narrow", "midpoints_rome_narrow.json", &out);
}

#[test]
fn active_midpoint_points_match() {
    let subject = load_subject("rome");
    let pairs = strings(&[
        "Sun_Moon",
        "Moon_Sun",
        "Sun_Moon",
        "Sun_True_North_Lunar_Node",
        "Ascendant_Medium_Coeli",
        "Sun_Pluto",
        "Nope_Nada",
    ]);
    let out = MidpointFactory::compute_active_midpoint_points(&subject, &pairs).unwrap();
    let expected = reference_json("midpoint_points_rome.json");
    let entries = expected.as_array().expect("reference is a JSON array");
    assert_eq!(out.len(), entries.len(), "materialized point count");
    for (point, want) in out.iter().zip(entries.iter()) {
        let name = &point.name;
        assert_eq!(name, want["name"].as_str().unwrap());
        assert_float_eq(point.abs_pos, want["abs_pos"].as_f64().unwrap(), name);
        assert_float_eq(point.position, want["position"].as_f64().unwrap(), name);
        assert_eq!(
            serde_json::to_value(point).unwrap(),
            *want,
            "full point payload for {name}"
        );
    }
}

#[test]
fn invalid_orb_messages_match() {
    let subject = load_subject("rome");
    let errors: serde_json::Value = reference_json("errors.json");
    for (label, orb) in [("negative_orb", -1.0), ("nan_orb", f64::NAN)] {
        let err = MidpointFactory::compute(&subject, None, true, orb, None).unwrap_err();
        assert_eq!(err.to_string(), errors[label].as_str().unwrap(), "{label}");
    }
}
