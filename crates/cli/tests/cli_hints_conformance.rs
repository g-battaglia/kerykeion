//! Hint conformance: the `difflib` close-match suffixes match the pin.
//!
//! The reference (`validation/references/reference-cli-hints/cases.json`, dumped by
//! `tools/reference/dump_cli_hints_reference.py` from the real stdlib `difflib` and
//! the real pinned helpers — `subject_resolver.resolve_sidereal_mode`,
//! `info.literals`, `introspect._coerce_literal`, `profiles.resolve_path` —
//! exec-ed from `git show <pin>`, no backend) encodes the raw matcher
//! battery plus the four hint call sites with verbatim error texts. This
//! suite asserts [`kerykeion_cli::call::cli_hints`] reproduces every case with zero
//! allowances: a changed hint is a port defect, because the CLI maps these
//! texts to exit 4 verbatim.

use kerykeion_cli::call::cli_hints::{
    close_matches, literal_choice_error, profile_not_found_message, profile_suggestions,
};
use kerykeion_cli::call::cli_info::resolve_literal_name;
use kerykeion_cli::call::cli_validation::resolve_sidereal_mode;
use kerykeion_core::foundation::error::KerykeionError;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
struct Reference {
    tables: Tables,
    cases: HashMap<String, Vec<serde_json::Value>>,
}

#[derive(Deserialize)]
struct Tables {
    sidereal_modes: Vec<String>,
    literal_names: Vec<String>,
    store_names: Vec<String>,
}

fn reference() -> Reference {
    let text = include_str!("../../../validation/references/reference-cli-hints/cases.json");
    serde_json::from_str(text).expect("reference-cli-hints/cases.json parses")
}

fn family(reference: &Reference, name: &str) -> Vec<serde_json::Value> {
    reference
        .cases
        .get(name)
        .unwrap_or_else(|| panic!("family {name} missing"))
        .clone()
}

fn invalid_message<T: std::fmt::Debug>(result: Result<T, KerykeionError>) -> String {
    match result.expect_err("reference records an error") {
        KerykeionError::InvalidConfiguration(text) => text,
        other => panic!("expected InvalidConfiguration, got {other:?}"),
    }
}

#[test]
fn raw_close_matches_reproduce_difflib() {
    let reference = reference();
    let cases = family(&reference, "raw_close_matches");
    assert_eq!(cases.len(), 12, "reference raw battery");
    for record in &cases {
        let word = record["word"].as_str().expect("word text");
        let possibilities: Vec<&str> = record["possibilities"]
            .as_array()
            .expect("possibilities")
            .iter()
            .map(|name| name.as_str().expect("possibility text"))
            .collect();
        let n = record["n"].as_u64().expect("n") as usize;
        let cutoff = record["cutoff"].as_f64().expect("cutoff");
        let expected: Vec<String> = record["expected"]
            .as_array()
            .expect("expected")
            .iter()
            .map(|name| name.as_str().expect("match text").to_owned())
            .collect();
        assert_eq!(
            close_matches(word, &possibilities, n, cutoff),
            expected,
            "close matches for {word:?}"
        );
    }
}

#[test]
fn sidereal_hints_match_pin_verbatim() {
    let reference = reference();
    let cases = family(&reference, "sidereal");
    assert_eq!(cases.len(), 13, "reference sidereal battery");
    assert!(
        cases.iter().any(|record| record
            .get("err")
            .and_then(|err| err.as_str())
            .is_some_and(|err| err.contains("Did you mean"))),
        "reference keeps hinted sidereal misses"
    );
    assert!(
        cases.iter().any(|record| record
            .get("err")
            .and_then(|err| err.as_str())
            .is_some_and(|err| !err.contains("Did you mean"))),
        "reference keeps hint-free sidereal misses"
    );
    for record in &cases {
        let raw = record["in"].as_str().expect("input text");
        match (record.get("ok"), record.get("err")) {
            (Some(ok), None) => {
                let mode = resolve_sidereal_mode(Some(raw)).expect("reference ok resolves");
                assert_eq!(
                    mode.map(|mode| mode.as_str()),
                    ok.as_str(),
                    "sidereal {raw:?}"
                );
            }
            (None, Some(err)) => {
                assert_eq!(
                    &invalid_message(resolve_sidereal_mode(Some(raw))),
                    err.as_str().expect("error text"),
                    "sidereal {raw:?}"
                );
            }
            other => panic!("case needs exactly one of ok/err: {other:?}"),
        }
    }
}

#[test]
fn sidereal_modes_feed_the_hint_table() {
    let reference = reference();
    assert_eq!(reference.tables.sidereal_modes.len(), 48);
    let modes: Vec<&str> = reference
        .tables
        .sidereal_modes
        .iter()
        .map(String::as_str)
        .collect();
    for name in &reference.tables.sidereal_modes {
        assert!(
            kerykeion_core::foundation::systems::SiderealMode::parse(name).is_ok(),
            "pinned mode parses: {name:?}"
        );
    }
    // The hint candidates are exactly the pinned member spellings.
    let ours: Vec<&str> = kerykeion_core::foundation::systems::SiderealMode::ALL
        .iter()
        .map(|mode| mode.as_str())
        .collect();
    let mut pinned = modes.clone();
    let mut owned = ours.clone();
    pinned.sort_unstable();
    owned.sort_unstable();
    assert_eq!(owned, pinned, "hint table matches the pinned members");
}

#[test]
fn info_literal_hints_match_pin_verbatim() {
    let reference = reference();
    let tables: Vec<&str> = reference
        .tables
        .literal_names
        .iter()
        .map(String::as_str)
        .collect();
    let cases = family(&reference, "info_literal");
    assert_eq!(cases.len(), 7, "reference info-literal battery");
    assert!(
        cases
            .iter()
            .any(|record| record["hinted"].as_bool().expect("hint flag")),
        "reference keeps hinted literal misses"
    );
    for record in &cases {
        let name = record["name"].as_str().expect("name text");
        assert_eq!(
            &invalid_message(resolve_literal_name(name, &tables)),
            record["err"].as_str().expect("error text"),
            "literal {name:?}"
        );
    }
}

#[test]
fn coerce_literal_string_misses_match_pin_verbatim() {
    let reference = reference();
    let cases = family(&reference, "coerce_literal");
    assert_eq!(cases.len(), 12, "reference coerce battery");
    for record in &cases {
        let choices: Vec<&str> = record["choices"]
            .as_array()
            .expect("choices")
            .iter()
            .map(|choice| choice.as_str().expect("string choice"))
            .collect();
        let raw = record["raw"].as_str().expect("raw text");
        match (record.get("ok"), record.get("err")) {
            (Some(ok), None) => {
                // A member reaches itself with no hint involved.
                assert_eq!(ok.as_str().expect("ok text"), raw, "coerce {raw:?}");
                assert!(choices.contains(&raw), "ok means membership");
            }
            (None, Some(err)) => {
                assert_eq!(
                    &literal_choice_error(raw, &choices),
                    err.as_str().expect("error text"),
                    "coerce {raw:?}"
                );
            }
            other => panic!("case needs exactly one of ok/err: {other:?}"),
        }
    }
}

#[test]
fn profile_suggestions_match_pin_verbatim() {
    let reference = reference();
    let cases = family(&reference, "profiles");
    assert_eq!(cases.len(), 7, "reference profile battery");
    for record in &cases {
        let spec = record["spec"].as_str().expect("spec text");
        let store: Vec<&str> = record["store"]
            .as_array()
            .expect("store")
            .iter()
            .map(|name| name.as_str().expect("store name"))
            .collect();
        assert_eq!(
            store,
            reference
                .tables
                .store_names
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            "profile store is the fixed battery store"
        );
        let expected: Vec<String> = record["suggestions"]
            .as_array()
            .expect("suggestions")
            .iter()
            .map(|name| name.as_str().expect("suggestion text").to_owned())
            .collect();
        assert_eq!(
            profile_suggestions(spec, &store),
            expected,
            "suggestions for {spec:?}"
        );
        let borrowed: Vec<&str> = expected.iter().map(String::as_str).collect();
        assert_eq!(
            &profile_not_found_message(spec, &borrowed),
            record["err"].as_str().expect("error text"),
            "message for {spec:?}"
        );
    }
}
