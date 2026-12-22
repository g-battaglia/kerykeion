//! Technique conformance: technique-handler validations match the pin.
//!
//! The reference (`validation/references/reference-cli-technique/cases.json`, dumped by
//! `tools/reference/dump_cli_technique_reference.py` by running the real pinned
//! `technique.py` handlers with stubbed `kerykeion_cli` / `kerykeion`
//! imports, an AST-extracted `ASPECT_ANGLES`, queued stub subjects and no
//! backend) encodes the `zr` levels guard, the `directions` aspect-angle
//! guard, the `acg` lat-range parse, the `heliacal` moment/place guards,
//! the `relocate` place guard and the `solar-arc` target guard. This suite
//! asserts [`kerykeion_cli::call::cli_technique`] reproduces every case with zero
//! allowances: a changed message is a port defect, because the CLI maps
//! these texts to exit 4 verbatim.

use kerykeion_cli::call::cli_technique::{
    check_directions_aspects, check_heliacal_moment, check_heliacal_place, check_relocate_place,
    check_solar_arc_targets, check_zr_levels, parse_acg_lat_range,
};
use kerykeion_core::foundation::error::KerykeionError;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
struct Reference {
    tables: HashMap<String, serde_json::Value>,
    cases: HashMap<String, Vec<serde_json::Value>>,
}

fn reference() -> Reference {
    let text = include_str!("../../../validation/references/reference-cli-technique/cases.json");
    serde_json::from_str(text).expect("reference-cli-technique/cases.json parses")
}

fn err_text(result: Result<(), KerykeionError>) -> String {
    match result.expect_err("reference records an error") {
        KerykeionError::InvalidConfiguration(text) => text,
        other => panic!("expected InvalidConfiguration, got {other:?}"),
    }
}

fn opt_str(value: &serde_json::Value) -> Option<&str> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::String(text) => Some(text),
        other => panic!("expected null or string, got {other:?}"),
    }
}

fn opt_f64(value: &serde_json::Value) -> Option<f64> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::Number(number) => Some(number.as_f64().expect("f64")),
        other => panic!("expected null or number, got {other:?}"),
    }
}

fn opt_i64(value: &serde_json::Value) -> Option<i64> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::Number(number) => Some(number.as_i64().expect("i64")),
        other => panic!("expected null or integer, got {other:?}"),
    }
}

fn opt_strings(value: &serde_json::Value) -> Option<Vec<String>> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::Array(items) => Some(
            items
                .iter()
                .map(|item| item.as_str().expect("string").to_owned())
                .collect(),
        ),
        other => panic!("expected null or array, got {other:?}"),
    }
}

#[test]
fn aspect_angle_table_matches_pin() {
    let tables = &reference().tables;
    let sorted: Vec<&str> = tables["aspect_angles_sorted"]
        .as_array()
        .expect("sorted array")
        .iter()
        .map(|name| name.as_str().expect("name"))
        .collect();
    assert_eq!(
        sorted,
        ["conjunction", "opposition", "sextile", "square", "trine"]
    );
}

#[test]
fn zr_levels_cases() {
    for record in &reference().cases["zr_levels"] {
        let result = check_zr_levels(opt_i64(&record["levels"])).map(|_| ());
        match record.get("ok") {
            Some(_) => result.expect("reference records success"),
            None => assert_eq!(
                result.expect_err("reference records refusal"),
                record["err"].as_str().expect("err text"),
                "levels {}",
                record["levels"]
            ),
        }
    }
}

#[test]
fn directions_aspects_cases() {
    for record in &reference().cases["directions_aspects"] {
        let aspects = opt_strings(&record["aspects"]);
        let result = check_directions_aspects(aspects.as_deref()).map(|_| ());
        match record.get("ok") {
            Some(_) => result.expect("reference records success"),
            None => assert_eq!(
                err_text(result),
                record["err"].as_str().expect("err text"),
                "aspects {}",
                record["aspects"]
            ),
        }
    }
}

#[test]
fn acg_lat_range_cases() {
    for record in &reference().cases["acg_lat_range"] {
        let result = parse_acg_lat_range(opt_str(&record["lat_range"]));
        match record.get("ok") {
            Some(_) => {
                let band = result.expect("reference records success");
                // Success arms carry no numeric echo in the reference (the
                // factory gate stops the handler); the float edge check is
                // pinned by unit tests. Presence of success is the pin here.
                assert!(record["lat_range"].is_string() || record["lat_range"].is_null());
                let _ = band;
            }
            None => assert_eq!(
                err_text(result.map(|_| ())),
                record["err"].as_str().expect("err text"),
                "lat_range {}",
                record["lat_range"]
            ),
        }
    }
    // The two non-degenerate success bands decode to their edges exactly.
    assert_eq!(
        parse_acg_lat_range(Some("10,20")).expect("band"),
        Some((10.0, 20.0))
    );
    assert_eq!(
        parse_acg_lat_range(Some(" 10 , 20 ")).expect("spaced band"),
        Some((10.0, 20.0))
    );
}

#[test]
fn heliacal_cases() {
    for record in &reference().cases["heliacal"] {
        let subject = &record["subject"];
        let moment = check_heliacal_moment(opt_f64(&subject["julian_day"]).is_some());
        let place = check_heliacal_place(
            opt_f64(&subject["lat"]).is_some() && opt_f64(&subject["lng"]).is_some(),
        );
        let combined = moment.and(place);
        match record.get("ok") {
            Some(_) => combined.expect("reference records success"),
            None => assert_eq!(
                combined.expect_err("reference records refusal"),
                record["err"].as_str().expect("err text"),
                "subject {}",
                subject
            ),
        }
    }
}

#[test]
fn relocate_cases() {
    for record in &reference().cases["relocate"] {
        let result = check_relocate_place(
            opt_f64(&record["new_lat"]).is_some() && opt_f64(&record["new_lng"]).is_some(),
        );
        match record.get("ok") {
            Some(_) => result.expect("reference records success"),
            None => assert_eq!(
                result.expect_err("reference records refusal"),
                record["err"].as_str().expect("err text"),
                "place {} / {}",
                record["new_lat"],
                record["new_lng"]
            ),
        }
    }
}

#[test]
fn solar_arc_cases() {
    for record in &reference().cases["solar_arc"] {
        let result = check_solar_arc_targets(
            opt_i64(&record["target_year"]).is_some() || opt_str(&record["target_iso"]).is_some(),
        );
        match record.get("ok") {
            Some(_) => result.expect("reference records success"),
            None => assert_eq!(
                result.expect_err("reference records refusal"),
                record["err"].as_str().expect("err text"),
                "targets {} / {}",
                record["target_year"],
                record["target_iso"]
            ),
        }
    }
}
