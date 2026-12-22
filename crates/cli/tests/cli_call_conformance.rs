//! `call`-dispatcher conformance: dispatcher validations match the pin.
//!
//! The reference (`validation/references/reference-cli-call/cases.json`, dumped by
//! `tools/reference/dump_cli_call_reference.py` by running the real pinned
//! `commands/call.py` dispatcher with stubbed `kerykeion_cli` / `kerykeion`
//! imports, a script-driven stub registry with known parameter sets and
//! subject slots, a recording `coerce_value` and queued stub subjects —
//! factories raise if touched, no backend) encodes the missing-target guard,
//! the `--param key=value` item shape (the `=` split, the key strip, the
//! unknown-key refusal over the target's own sorted parameter names) and the
//! `-s`/`-S` subject-slot assignment. This suite asserts
//! [`kerykeion_cli::call::cli_call`] reproduces every case with zero allowances: a
//! changed message is a port defect, because the CLI maps these texts to
//! exit 4 verbatim.

use kerykeion_cli::call::cli_call::{bind_subject_slots, check_call_target, parse_param_item};
use kerykeion_core::foundation::error::KerykeionError;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
struct Reference {
    cases: HashMap<String, Vec<serde_json::Value>>,
}

fn reference() -> Reference {
    let text = include_str!("../../../validation/references/reference-cli-call/cases.json");
    serde_json::from_str(text).expect("reference-cli-call/cases.json parses")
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

/// Subject slots per stub-registry target, mirroring the dumper's `TARGETS`.
fn slots_for(target: &str) -> Vec<&str> {
    match target {
        "Prog.from_subject" => vec!["subject"],
        "Dual.compare" => vec!["natal", "transit"],
        "Misc.plain" => vec![],
        other => panic!("unknown stub target {other}"),
    }
}

/// The stub-registry parameter set per target (init + method params).
fn known_for(target: &str) -> Vec<&str> {
    match target {
        "Prog.from_subject" => vec!["subject", "target_date"],
        "Dual.compare" => vec!["natal", "transit"],
        "Misc.plain" => vec!["count"],
        other => panic!("unknown stub target {other}"),
    }
}

#[test]
fn missing_target_guard() {
    let cases = &reference().cases["target"];
    assert_eq!(cases.len(), 1, "reference target battery");
    assert_eq!(
        cases[0]["err"].as_str().expect("err text"),
        "call needs a target (Factory.method) or --list."
    );
    assert_eq!(
        err_text(check_call_target(None)),
        "call needs a target (Factory.method) or --list."
    );
    // Any given name, including the empty string, passes this guard.
    // The caller supplies the target registry.
    check_call_target(Some("Prog.from_subject")).expect("given target passes");
    check_call_target(Some("")).expect("empty string is a given name");
}

#[test]
fn param_item_cases() {
    let cases = &reference().cases["param"];
    assert_eq!(cases.len(), 7, "reference param battery");
    let known = known_for("Prog.from_subject");
    for record in cases {
        let item = record["item"].as_str().expect("item text");
        let result = parse_param_item(item, "Prog.from_subject", &known);
        match record.get("ok") {
            Some(_) => {
                let (key, raw) = result.expect("reference records success");
                let coerced = record["coerced"].as_array().expect("coerced pairs");
                assert_eq!(coerced.len(), 1, "one --param item coerces once");
                assert_eq!(
                    key,
                    coerced[0][0].as_str().expect("coerced name"),
                    "item {item}"
                );
                assert_eq!(
                    raw,
                    coerced[0][1].as_str().expect("coerced raw"),
                    "item {item}"
                );
            }
            None => assert_eq!(
                err_text(result.map(|_| ())),
                record["err"].as_str().expect("err text"),
                "item {item}"
            ),
        }
    }
}

#[test]
fn param_known_list_is_sorted_like_pin() {
    // The refusal lists the target's own parameter names in code-point
    // order, like the pin's `sorted(known)`.
    let err = parse_param_item("dat=1", "Prog.from_subject", &["target_date", "subject"])
        .map(|_| ())
        .expect_err("unknown key");
    assert_eq!(
        err.to_string(),
        "--param 'dat' is not a parameter of Prog.from_subject (known: subject, target_date)"
    );
}

#[test]
fn subject_slot_cases() {
    let cases = &reference().cases["slots"];
    assert_eq!(cases.len(), 7, "reference slots battery");
    for record in cases {
        let target = record["target"].as_str().expect("target name");
        let slots = slots_for(target);
        let result = bind_subject_slots(
            target,
            &slots,
            opt_str(&record["first"]),
            opt_str(&record["second"]),
        );
        match record.get("ok") {
            Some(_) => {
                let bound = result.expect("reference records success");
                let resolved = record["resolved"].as_array().expect("resolved calls");
                assert_eq!(
                    bound.len(),
                    resolved.len(),
                    "one resolver call per bound profile for {target}"
                );
                for ((slot, profile), call) in bound.iter().zip(resolved.iter()) {
                    assert_eq!(
                        profile,
                        call[1].as_str().expect("resolved profile"),
                        "binding order for {target}"
                    );
                    assert!(
                        slots.contains(&slot.as_str()),
                        "bound slot {slot} is a target slot for {target}"
                    );
                }
            }
            None => assert_eq!(
                err_text(result.map(|_| ())),
                record["err"].as_str().expect("err text"),
                "target {target}"
            ),
        }
    }
}

#[test]
fn second_slot_alone_binds_index_one() {
    // `-S` without `-s` binds the second slot, like the pin.
    let bound = bind_subject_slots("Dual.compare", &["natal", "transit"], None, Some("bob"))
        .expect("second alone binds");
    assert_eq!(bound, vec![("transit".to_owned(), "bob".to_owned())]);
}
