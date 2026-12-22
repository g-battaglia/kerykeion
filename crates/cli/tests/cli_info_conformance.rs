//! `info`-command conformance: info data and validations match the pin.
//!
//! The reference (`validation/references/reference-cli-info/cases.json`, dumped by
//! `tools/reference/dump_cli_info_reference.py` by running the real pinned
//! `commands/info.py` handlers — `commands._shared`, `subject_resolver`,
//! `render_options` and `schemas.literals` exec-ed for real and wired in,
//! settings constants / `ChartDrawer` choice annotations / dominant
//! strategies AST-extracted from the pin, `_emit` captured, no backend)
//! encodes the `literals` name match (strip/case rules and the miss text,
//! hint suffix included via [`kerykeion_cli::call::cli_hints`]), the `points` /
//! `stars` / `houses` / `methods` payloads, and the difflib-hint misses as
//! `hint_cases` (now reproduced verbatim by the hint slice). This suite
//! asserts [`kerykeion_cli::call::cli_info`] reproduces every hint-free case with zero
//! allowances: a changed message is a port defect, because the CLI maps
//! these texts to exit 4 verbatim.

use kerykeion_cli::call::cli_info::{
    houses_info, methods_info, points_info, resolve_literal_name, stars_info,
};
use kerykeion_core::foundation::error::KerykeionError;
use serde::Deserialize;

#[derive(Deserialize)]
struct Reference {
    tables: serde_json::Value,
    cases: std::collections::HashMap<String, Vec<serde_json::Value>>,
    hint_cases: Vec<serde_json::Value>,
}

fn reference() -> Reference {
    let text = include_str!("../../../validation/references/reference-cli-info/cases.json");
    serde_json::from_str(text).expect("reference-cli-info/cases.json parses")
}

fn err_text(result: Result<&str, KerykeionError>) -> String {
    match result.expect_err("reference records an error") {
        KerykeionError::InvalidConfiguration(text) => text,
        other => panic!("expected InvalidConfiguration, got {other:?}"),
    }
}

fn reference_text() -> &'static str {
    include_str!("../../../validation/references/reference-cli-info/cases.json")
}

fn assert_subsequence_in_text(text: &str, keys: &[&str]) {
    let mut cursor = 0;
    for key in keys {
        let needle = format!("\"{key}\"");
        let offset = text[cursor..].find(needle.as_str()).unwrap_or_else(|| {
            panic!("key {key} not found in reference text after offset {cursor}")
        });
        cursor += offset + needle.len();
    }
}

/// Assert the reference file lists `keys` in order inside the first
/// `"emitted"` object following `section` (e.g. `"points"`).
///
/// `serde_json::Map` iterates keys sorted, so file order would otherwise go
/// unpinned on the reference side; our own order is pinned by the
/// hardcoded `names`/`keys` vectors in each payload test.
fn assert_emitted_order(section: &str, keys: &[&str]) {
    let text = reference_text();
    let section_at = text
        .find(section)
        .unwrap_or_else(|| panic!("section {section} missing"));
    let after_section = &text[section_at..];
    let emitted_at = after_section.find("\"emitted\"").expect("emitted block");
    assert_subsequence_in_text(&after_section[emitted_at..], keys);
}
fn table_names(reference: &Reference) -> Vec<&str> {
    reference.tables["literal_names"]
        .as_array()
        .expect("literal names")
        .iter()
        .map(|name| name.as_str().expect("name"))
        .collect()
}

#[test]
fn literal_match_cases() {
    let reference = reference();
    let tables = table_names(&reference);
    let cases = &reference.cases["literal_match"];
    assert_eq!(cases.len(), 6, "reference literal-match battery");
    for record in cases {
        let name = record["name"].as_str().expect("name text");
        let canonical = resolve_literal_name(name, &tables).expect("reference records success");
        let emitted = record["emitted"].as_object().expect("emitted payload");
        assert_eq!(emitted.len(), 1, "one alias emitted for {name:?}");
        let (key, members) = emitted.iter().next().expect("single entry");
        assert_eq!(canonical, key, "canonical spelling for {name:?}");
        assert_eq!(
            &reference.tables["literal_members"][key], members,
            "emitted members for {name:?}"
        );
    }
}

#[test]
fn literal_miss_cases_match_pin_verbatim() {
    let reference = reference();
    let tables = table_names(&reference);
    let cases = &reference.cases["literal_errors"];
    assert!(!cases.is_empty(), "reference keeps hint-free misses");
    for record in cases {
        let name = record["name"].as_str().expect("name text");
        assert_eq!(
            err_text(resolve_literal_name(name, &tables)),
            record["err"].as_str().expect("err text"),
            "miss {name:?}"
        );
    }
    // The difflib close-match suffix is ported (`kerykeion_cli::call::cli_hints`): the
    // port reproduces the verbatim hinted text, pinned here against the
    // same reference cases the hint slice re-records.
    assert!(
        !reference.hint_cases.is_empty(),
        "reference keeps hint cases"
    );
    for record in &reference.hint_cases {
        let name = record["name"].as_str().expect("name text");
        let hinted = record["err"].as_str().expect("hinted text");
        assert!(hinted.contains("(did you mean"), "hint case {name:?}");
        assert_eq!(
            err_text(resolve_literal_name(name, &tables)),
            hinted,
            "hinted miss {name:?}"
        );
    }
}

#[test]
fn points_payload_matches_pin() {
    let reference = reference();
    let emitted = &reference.cases["points"][0]["emitted"];
    let presets = points_info();
    let names: Vec<&str> = presets.iter().map(|preset| preset.name).collect();
    assert_eq!(
        names,
        [
            "default",
            "all",
            "traditional",
            "v5",
            "uranian",
            "main",
            "nodes",
            "axes"
        ]
    );
    assert_emitted_order("\"points\"", &names);
    let emitted_map = emitted.as_object().expect("points payload");
    // `serde_json::Map` iterates keys in sorted order, so preset order is
    // pinned by `names` above (which follows the pin's dict order); here
    // only coverage (same key set) is asserted.
    assert_eq!(emitted_map.len(), names.len(), "same preset count");
    for name in &names {
        assert!(emitted_map.contains_key(*name), "preset {name} emitted");
    }
    for preset in &presets {
        let members: Vec<String> = emitted[preset.name]
            .as_array()
            .expect("preset members")
            .iter()
            .map(|member| member.as_str().expect("member").to_owned())
            .collect();
        assert_eq!(preset.members, members, "preset {}", preset.name);
    }
    // The tables are the same constants the resolver validates against.
    let lists = &reference.tables["point_lists"];
    assert_eq!(
        presets
            .iter()
            .find(|preset| preset.name == "default")
            .expect("default")
            .members,
        lists["DEFAULT_ACTIVE_POINTS"]
            .as_array()
            .expect("list")
            .iter()
            .map(|member| member.as_str().expect("member").to_owned())
            .collect::<Vec<_>>()
    );
}

#[test]
fn stars_payload_matches_pin() {
    let reference = reference();
    let emitted = &reference.cases["stars"][0]["emitted"];
    let presets = stars_info();
    let names: Vec<&str> = presets.iter().map(|preset| preset.name).collect();
    assert_eq!(names, ["royal", "behenian", "default_stars"]);
    assert_emitted_order("\"stars\"", &names);
    let emitted_map = emitted.as_object().expect("stars payload");
    assert_eq!(emitted_map.len(), names.len(), "same preset count");
    for name in &names {
        assert!(emitted_map.contains_key(*name), "preset {name} emitted");
    }
    for preset in &presets {
        let members: Vec<String> = emitted[preset.name]
            .as_array()
            .expect("preset members")
            .iter()
            .map(|member| member.as_str().expect("member").to_owned())
            .collect();
        assert_eq!(preset.members, members, "preset {}", preset.name);
    }
}

#[test]
fn houses_payload_matches_pin() {
    let reference = reference();
    let emitted = &reference.cases["houses"][0]["emitted"];
    let (letters, names) = houses_info();
    let expected_letters: Vec<String> = emitted["letters"]
        .as_array()
        .expect("letters")
        .iter()
        .map(|letter| letter.as_str().expect("letter").to_owned())
        .collect();
    assert_eq!(letters, expected_letters, "letters are code-point sorted");
    let mut expected_names: Vec<(String, String)> = emitted["names"]
        .as_object()
        .expect("names")
        .iter()
        .map(|(name, letter)| (name.clone(), letter.as_str().expect("letter").to_owned()))
        .collect();
    expected_names.sort_by(|left, right| left.0.cmp(&right.0));
    assert_eq!(names, expected_names, "names are name-sorted");
}

#[test]
fn methods_payload_matches_pin() {
    let reference = reference();
    let emitted = &reference.cases["methods"][0]["emitted"];
    let methods = methods_info();
    let keys: Vec<&str> = methods.iter().map(|(key, _)| *key).collect();
    assert_eq!(
        keys,
        [
            "dominants_method",
            "lot",
            "directions_rate",
            "nodes_method",
            "chart_theme",
            "chart_language",
            "chart_style",
            "svg_variant"
        ]
    );
    let emitted_map = emitted.as_object().expect("methods payload");
    assert_eq!(emitted_map.len(), keys.len(), "same method count");
    assert_emitted_order("\"methods\"", &keys);
    for key in &keys {
        assert!(emitted_map.contains_key(*key), "method {key} emitted");
    }
    for (key, values) in &methods {
        let expected: Vec<String> = emitted[*key]
            .as_array()
            .expect("method values")
            .iter()
            .map(|value| value.as_str().expect("value").to_owned())
            .collect();
        assert_eq!(values, &expected, "method {key}");
    }
    // The chart families mirror the `ChartDrawer` literal members the render
    // options validate against.
    let choices = &reference.tables["chart_choices"];
    let by_key = |key: &str| {
        methods
            .iter()
            .find(|(name, _)| *name == key)
            .expect(key)
            .1
            .clone()
    };
    assert_eq!(
        by_key("chart_theme"),
        choices["theme"]
            .as_array()
            .expect("theme choices")
            .iter()
            .map(|value| value.as_str().expect("choice").to_owned())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        by_key("chart_language"),
        choices["chart_language"]
            .as_array()
            .expect("language choices")
            .iter()
            .map(|value| value.as_str().expect("choice").to_owned())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        by_key("chart_style"),
        choices["style"]
            .as_array()
            .expect("style choices")
            .iter()
            .map(|value| value.as_str().expect("choice").to_owned())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        by_key("svg_variant"),
        reference.tables["svg_variants"]
            .as_array()
            .expect("svg variants")
            .iter()
            .map(|value| value.as_str().expect("variant").to_owned())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        by_key("dominants_method"),
        reference.tables["dominant_methods"]
            .as_array()
            .expect("strategies")
            .iter()
            .map(|value| value.as_str().expect("strategy").to_owned())
            .collect::<Vec<_>>()
    );
}
