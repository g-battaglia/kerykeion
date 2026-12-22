//! Analysis conformance: analysis-handler validations match the pin.
//!
//! The reference (`validation/references/reference-cli-analysis/cases.json`, dumped by
//! `tools/reference/dump_cli_analysis_reference.py` by running the real pinned
//! `analysis.py` handlers with stubbed `kerykeion_cli` / `kerykeion`
//! imports, an AST-extracted `DominantsFactory.available_methods`, queued
//! stub subjects and no backend) encodes the `aspects`
//! declination/ecliptic/axis guards, the `dominants` method and
//! `--custom-weights` guards and the `relationship-score`
//! `use_only_major_aspects` mapping. This suite asserts
//! [`kerykeion_cli::call::cli_analysis`] reproduces every case with zero allowances,
//! except the documented adaptation: the `--custom-weights` invalid-JSON
//! arm pins its prefix and suffix byte-exactly while the parenthesized
//! decoder message is the Rust decoder's wording.

use kerykeion_cli::call::cli_analysis::{
    check_axis_orb_limit, check_declination_exclusions, check_ecliptic_orb, parse_custom_weights,
    resolve_dominants_method, resolve_use_only_major,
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
    let text = include_str!("../../../validation/references/reference-cli-analysis/cases.json");
    serde_json::from_str(text).expect("reference-cli-analysis/cases.json parses")
}

fn err_text(result: Result<(), KerykeionError>) -> String {
    match result.expect_err("reference records an error") {
        KerykeionError::InvalidConfiguration(text) => text,
        other => panic!("expected InvalidConfiguration, got {other:?}"),
    }
}

fn opt_f64(value: &serde_json::Value) -> Option<f64> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::Number(number) => Some(number.as_f64().expect("f64")),
        other => panic!("expected null or number, got {other:?}"),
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
fn dominants_table_matches_pin() {
    let tables = &reference().tables;
    let available: Vec<&str> = tables["dominants_available"]
        .as_array()
        .expect("available array")
        .iter()
        .map(|name| name.as_str().expect("name"))
        .collect();
    assert_eq!(available, ["almuten_figuris", "elemental", "modern"]);
}

#[test]
fn declination_exclusion_cases() {
    for record in &reference().cases["declination_exclusions"] {
        let result = check_declination_exclusions(
            opt_strings(&record["aspect_list"]).as_deref(),
            opt_f64(&record["axis_orb_limit"]),
        )
        .map(|_| ());
        match record.get("ok") {
            Some(_) => result.expect("reference records success"),
            None => assert_eq!(
                err_text(result),
                record["err"].as_str().expect("err text"),
                "entry {record}"
            ),
        }
    }
}

#[test]
fn ecliptic_orb_and_axis_cases() {
    for record in &reference().cases["ecliptic_orb"] {
        let orb = check_ecliptic_orb(opt_f64(&record["orb"])).map(|_| ());
        let axis = check_axis_orb_limit(opt_f64(&record["axis_orb_limit"])).map(|_| ());
        // The handler checks `--orb` first, then the axis rule.
        let combined = orb.and(axis);
        match record.get("ok") {
            Some(_) => combined.expect("reference records success"),
            None => assert_eq!(
                err_text(combined),
                record["err"].as_str().expect("err text"),
                "entry {record}"
            ),
        }
    }
    for record in &reference().cases["axis_orb_limit"] {
        let result = check_axis_orb_limit(opt_f64(&record["value"])).map(|_| ());
        match record.get("ok") {
            Some(_) => result.expect("reference records success"),
            None => assert_eq!(
                err_text(result),
                record["err"].as_str().expect("err text"),
                "value {}",
                record["value"]
            ),
        }
    }
}

#[test]
fn dominants_method_cases() {
    for record in &reference().cases["dominants_method"] {
        let result = resolve_dominants_method(record["method"].as_str()).map(|_| ());
        match record.get("ok") {
            Some(_) => result.expect("reference records success"),
            None => assert_eq!(
                err_text(result),
                record["err"].as_str().expect("err text"),
                "method {}",
                record["method"]
            ),
        }
    }
    // Canonical spellings come from the library table, not the input.
    assert_eq!(
        resolve_dominants_method(Some("MODERN")).expect("canonical"),
        Some("modern")
    );
    assert_eq!(
        resolve_dominants_method(Some(" elemental ")).expect("canonical"),
        Some("elemental")
    );
}

#[test]
fn custom_weights_cases() {
    for record in &reference().cases["custom_weights"] {
        let result = parse_custom_weights(record["custom_weights"].as_str()).map(|_| ());
        match record.get("ok") {
            Some(_) => result.expect("reference records success"),
            None => {
                let text = err_text(result);
                if record.get("decoder_msg").is_some() {
                    // Documented adaptation: prefix/suffix byte-exact, inner
                    // decoder wording from the Rust decoder.
                    assert!(
                        text.starts_with("--custom-weights is not valid JSON ("),
                        "prefix for {}",
                        record["custom_weights"]
                    );
                    assert!(
                        text.ends_with("); expected an object like '{\"Sun\": 1.5}'."),
                        "suffix for {}",
                        record["custom_weights"]
                    );
                } else {
                    assert_eq!(
                        text,
                        record["err"].as_str().expect("err text"),
                        "weights {}",
                        record["custom_weights"]
                    );
                }
            }
        }
    }
    // A decoded object keeps its entries.
    let weights = parse_custom_weights(Some(r#"{"Sun": 1.5, "Moon": 2}"#)).expect("valid");
    let map = weights.expect("object");
    assert_eq!(map.len(), 2);
    assert_eq!(map["Sun"], serde_json::json!(1.5));
}

#[test]
fn use_only_major_cases() {
    for record in &reference().cases["use_only_major"] {
        let all_aspects = match &record["all_aspects"] {
            serde_json::Value::Null => None,
            serde_json::Value::Bool(flag) => Some(*flag),
            other => panic!("expected null or bool, got {other:?}"),
        };
        let mapped = resolve_use_only_major(all_aspects);
        let expected = match &record["ok"]["use_only_major_aspects"] {
            serde_json::Value::Null => None,
            serde_json::Value::Bool(flag) => Some(*flag),
            other => panic!("expected null or bool, got {other:?}"),
        };
        assert_eq!(mapped, expected, "all_aspects {}", record["all_aspects"]);
    }
}
