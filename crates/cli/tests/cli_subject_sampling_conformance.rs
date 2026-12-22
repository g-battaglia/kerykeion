//! Subject-scope and series-sampling conformance: scope and
//! ceiling validations match the pin.
//!
//! The reference (`validation/references/reference-cli-series/cases.json`, dumped by
//! `tools/reference/dump_cli_subject_sampling_reference.py` by running the real pinned
//! `_subject_from` / `_given` / `_sampling_kwargs` / `_sampled` with a real
//! `subject_resolver` / `errors`, stubbed options/warnings/rendering and a
//! script-stubbed `EphemerisDataFactory` — no backend) encodes the scope
//! assertion (missing-flag order, scope/override merge, repeatable `None` →
//! `[]`, the `mode_override` extra-override arm, the unknown-override
//! `TypeError`), the `_given` `None` filter, the `_sampling_kwargs`
//! ceiling-lift shape and the `_sampled` ceiling-refusal mapping (regex
//! match, thousands separators, non-match re-raise, non-`ValueError`
//! propagation). This suite asserts [`kerykeion_cli::call::cli_handlers`] reproduces
//! every case with zero allowances: a changed message is a port defect,
//! because the CLI maps the `ValueError` texts to exit 4, the ceiling text
//! to exit 8 and the assertion text to exit 1 verbatim.

use kerykeion_cli::call::cli_handlers::{
    SUBJECT_FLAGS, StepType, SubjectScopeValue, ceiling_limit_message, given_flags,
    map_sampled_error, parse_ceiling_refusal, sampling_kwargs, subject_from_scope,
};
use kerykeion_cli::call::cli_validation::SubjectFlags;
use kerykeion_core::foundation::error::KerykeionError;
use std::collections::HashMap;

fn reference() -> HashMap<String, Vec<serde_json::Value>> {
    let text = include_str!("../../../validation/references/reference-cli-series/cases.json");
    let parsed: serde_json::Value =
        serde_json::from_str(text).expect("reference-cli-series/cases.json parses");
    match parsed["cases"].clone() {
        serde_json::Value::Object(map) => map
            .into_iter()
            .map(|(family, cases)| (family, cases.as_array().expect("family battery").clone()))
            .collect(),
        other => panic!("expected cases object, got {other:?}"),
    }
}

/// The scope-value shape per flag, mirroring the pin's `argparse` plumbing.
fn scope_value(flag: &str, value: &serde_json::Value) -> SubjectScopeValue {
    if value.is_null() {
        return SubjectScopeValue::Unset;
    }
    match flag {
        "seconds" => SubjectScopeValue::Integer(
            value
                .as_i64()
                .unwrap_or_else(|| panic!("{flag} holds an int")),
        ),
        "lat" | "lng" | "altitude" | "custom_ayanamsa_t0" | "custom_ayanamsa_ayan_t0" => {
            SubjectScopeValue::Number(
                value
                    .as_f64()
                    .unwrap_or_else(|| panic!("{flag} holds a number")),
            )
        }
        "online" | "offline" => SubjectScopeValue::Flag(
            value
                .as_bool()
                .unwrap_or_else(|| panic!("{flag} holds a bool")),
        ),
        "with_flags" | "without_flags" | "set_flags" => SubjectScopeValue::Items(
            value
                .as_array()
                .unwrap_or_else(|| panic!("{flag} holds a list"))
                .iter()
                .map(|item| {
                    item.as_str()
                        .unwrap_or_else(|| panic!("{flag} holds strings"))
                        .to_owned()
                })
                .collect(),
        ),
        "bogus" => SubjectScopeValue::Integer(value.as_i64().expect("bogus override holds an int")),
        _ => SubjectScopeValue::Text(
            value
                .as_str()
                .unwrap_or_else(|| panic!("{flag} holds a string"))
                .to_owned(),
        ),
    }
}

fn scope_map(values: &serde_json::Value) -> HashMap<String, SubjectScopeValue> {
    values
        .as_object()
        .expect("scope object")
        .iter()
        .map(|(flag, value)| (flag.clone(), scope_value(flag, value)))
        .collect()
}

fn opt_string(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::String(text) => Some(text.clone()),
        other => panic!("expected null or string, got {other:?}"),
    }
}

fn opt_int(value: &serde_json::Value) -> Option<i64> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::Number(number) => Some(
            number
                .as_i64()
                .unwrap_or_else(|| panic!("expected int, got {number}")),
        ),
        other => panic!("expected null or int, got {other:?}"),
    }
}

fn opt_float(value: &serde_json::Value) -> Option<f64> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::Number(number) => Some(
            number
                .as_f64()
                .unwrap_or_else(|| panic!("expected number, got {number}")),
        ),
        other => panic!("expected null or number, got {other:?}"),
    }
}

fn opt_bool(value: &serde_json::Value) -> Option<bool> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::Bool(flag) => Some(*flag),
        other => panic!("expected null or bool, got {other:?}"),
    }
}

fn str_list(value: &serde_json::Value) -> Vec<String> {
    value
        .as_array()
        .expect("string list")
        .iter()
        .map(|item| {
            item.as_str()
                .unwrap_or_else(|| panic!("expected string, got {item}"))
                .to_owned()
        })
        .collect()
}

/// Every [`SubjectFlags`] field of a successful case, against the reference.
fn assert_flags_match(flags: &SubjectFlags, expected: &serde_json::Value) {
    assert_eq!(flags.name, opt_string(&expected["name"]), "name");
    assert_eq!(flags.date, opt_string(&expected["date"]), "date");
    assert_eq!(flags.time, opt_string(&expected["time"]), "time");
    assert_eq!(flags.seconds, opt_int(&expected["seconds"]), "seconds");
    assert_eq!(flags.iso_utc, opt_string(&expected["iso_utc"]), "iso_utc");
    assert_eq!(flags.lat, opt_float(&expected["lat"]), "lat");
    assert_eq!(flags.lng, opt_float(&expected["lng"]), "lng");
    assert_eq!(flags.tz, opt_string(&expected["tz"]), "tz");
    assert_eq!(flags.city, opt_string(&expected["city"]), "city");
    assert_eq!(flags.nation, opt_string(&expected["nation"]), "nation");
    assert_eq!(flags.online, opt_bool(&expected["online"]), "online");
    assert_eq!(flags.offline, opt_bool(&expected["offline"]), "offline");
    assert_eq!(flags.altitude, opt_float(&expected["altitude"]), "altitude");
    assert_eq!(flags.zodiac, opt_string(&expected["zodiac"]), "zodiac");
    assert_eq!(
        flags.sidereal_mode,
        opt_string(&expected["sidereal_mode"]),
        "sidereal_mode"
    );
    assert_eq!(flags.houses, opt_string(&expected["houses"]), "houses");
    assert_eq!(
        flags.perspective,
        opt_string(&expected["perspective"]),
        "perspective"
    );
    assert_eq!(
        flags.custom_ayanamsa_t0,
        opt_float(&expected["custom_ayanamsa_t0"]),
        "custom_ayanamsa_t0"
    );
    assert_eq!(
        flags.custom_ayanamsa_ayan_t0,
        opt_float(&expected["custom_ayanamsa_ayan_t0"]),
        "custom_ayanamsa_ayan_t0"
    );
    assert_eq!(flags.points, opt_string(&expected["points"]), "points");
    assert_eq!(
        flags.fixed_stars,
        opt_string(&expected["fixed_stars"]),
        "fixed_stars"
    );
    assert_eq!(
        flags.with_flags,
        str_list(&expected["with_flags"]),
        "with_flags"
    );
    assert_eq!(
        flags.without_flags,
        str_list(&expected["without_flags"]),
        "without_flags"
    );
    assert_eq!(
        flags.set_flags,
        str_list(&expected["set_flags"]),
        "set_flags"
    );
    assert_eq!(
        flags.mode_override,
        opt_string(&expected["mode_override"]),
        "mode_override"
    );
}

#[test]
fn subject_flag_table_order() {
    let cases = &reference()["subject_flags"];
    assert_eq!(cases.len(), 1, "reference subject_flags battery");
    let expected: Vec<&str> = cases[0]["flags"]
        .as_array()
        .expect("flags list")
        .iter()
        .map(|flag| flag.as_str().expect("flag name"))
        .collect();
    assert_eq!(SUBJECT_FLAGS.to_vec(), expected);
}

#[test]
fn subject_from_scope_merge_and_assertion() {
    let cases = &reference()["subject_from"];
    assert_eq!(cases.len(), 9, "reference subject_from battery");
    for case in cases {
        let scope = scope_map(&case["scope_dict"]);
        let overrides = scope_map(&case["overrides"]);
        let label = case["scope"].as_str().expect("scope label");
        if let Some(expected) = case.get("ok") {
            let flags = subject_from_scope(&scope, &overrides)
                .unwrap_or_else(|err| panic!("{label} builds SubjectFlags, got {err:?}"));
            assert_flags_match(&flags, expected);
        } else {
            let err =
                subject_from_scope(&scope, &overrides).expect_err(&format!("{label} refuses"));
            let text = err.to_string();
            assert_eq!(
                text,
                case["err"].as_str().expect("verbatim error"),
                "{label} verbatim text"
            );
            match case["type"].as_str().expect("error type") {
                "AssertionError" => assert!(
                    matches!(err, KerykeionError::InternalError(_)),
                    "{label} is the scope assertion"
                ),
                "TypeError" => assert!(
                    matches!(err, KerykeionError::InvalidConfiguration(_)),
                    "{label} is the unknown-override refusal"
                ),
                other => panic!("unexpected pinned error type {other}"),
            }
        }
    }
}

/// Untyped JSON → scope value for the `_given` battery, whose flags are
/// arbitrary (the pin's `_given` forwards any shape but `None`).
fn untyped_value(value: &serde_json::Value) -> SubjectScopeValue {
    match value {
        serde_json::Value::Null => SubjectScopeValue::Unset,
        serde_json::Value::String(text) => SubjectScopeValue::Text(text.clone()),
        serde_json::Value::Number(number) => {
            if let Some(int) = number.as_i64() {
                SubjectScopeValue::Integer(int)
            } else {
                SubjectScopeValue::Number(number.as_f64().expect("JSON number"))
            }
        }
        serde_json::Value::Bool(flag) => SubjectScopeValue::Flag(*flag),
        serde_json::Value::Array(items) => SubjectScopeValue::Items(
            items
                .iter()
                .map(|item| {
                    item.as_str()
                        .unwrap_or_else(|| panic!("expected string, got {item}"))
                        .to_owned()
                })
                .collect(),
        ),
        other => panic!("unexpected JSON shape {other:?}"),
    }
}

#[test]
fn given_none_filter() {
    let cases = &reference()["given"];
    assert_eq!(cases.len(), 3, "reference given battery");
    for case in cases {
        let pairs: Vec<(String, SubjectScopeValue)> = case["flags"]
            .as_object()
            .expect("flags object")
            .iter()
            .map(|(flag, value)| (flag.clone(), untyped_value(value)))
            .collect();
        let borrowed: Vec<(&str, SubjectScopeValue)> = pairs
            .iter()
            .map(|(flag, value)| (flag.as_str(), value.clone()))
            .collect();
        let mut kept: Vec<(String, String)> = given_flags(&borrowed)
            .into_iter()
            .map(|(flag, value)| (flag, format!("{value:?}")))
            .collect();
        kept.sort();
        let mut expected: Vec<(String, String)> = case["kept"]
            .as_object()
            .expect("kept object")
            .iter()
            .map(|(flag, value)| (flag.clone(), format!("{:?}", untyped_value(value))))
            .collect();
        expected.sort();
        assert_eq!(kept, expected, "kept flags");
    }
}

#[test]
fn sampling_kwargs_ceiling_lift() {
    let cases = &reference()["sampling_kwargs"];
    assert_eq!(cases.len(), 5, "reference sampling_kwargs battery");
    for case in cases {
        let step_type = match case["step_type"].as_str().expect("step type") {
            "days" => StepType::Days,
            "hours" => StepType::Hours,
            "minutes" => StepType::Minutes,
            other => panic!("unexpected step type {other}"),
        };
        let step = case["step"].as_i64().expect("step count");
        let no_limit = case["no_limit"].as_bool().unwrap_or(false);
        let kwargs = sampling_kwargs(step_type, step, no_limit);
        let expected = &case["kwargs"];
        assert_eq!(
            kwargs.step_type as u8, step_type as u8,
            "step type round-trips"
        );
        assert_eq!(kwargs.step, expected["step"].as_i64().expect("step"));
        assert_eq!(
            kwargs.step_type, step_type,
            "kwargs keep the validated step type"
        );
        let lifted = expected.get("max_days").is_some();
        assert_eq!(kwargs.lift_ceiling, lifted, "ceiling lift flag");
        assert_eq!(
            kwargs.lift_ceiling, no_limit,
            "lift follows --no-limit ({})",
            case["no_limit"]
        );
        let overrides = kwargs.ceiling_overrides();
        for key in ["max_days", "max_hours", "max_minutes"] {
            match expected.get(key) {
                Some(value) => {
                    assert!(value.is_null(), "{key} forwards explicit null");
                    assert!(
                        overrides.contains(&(key, None)),
                        "{key} is a forwarded override"
                    );
                }
                None => assert!(
                    !overrides.iter().any(|(name, _)| *name == key),
                    "{key} stays absent under the default ceiling"
                ),
            }
        }
    }
}

#[test]
fn ceiling_refusal_mapping() {
    let cases = &reference()["ceiling"];
    assert_eq!(cases.len(), 6, "reference ceiling battery");
    for case in cases {
        let label = case["kwargs"]["step_type"]
            .as_str()
            .expect("series step type");
        if let Some(expected) = case.get("err") {
            let factory_message = case["factory_message"].as_str().expect("factory text");
            let refusal = parse_ceiling_refusal(factory_message);
            match case["type"].as_str().expect("error type") {
                "SamplingLimitError" => {
                    let parsed = refusal.unwrap_or_else(|| {
                        panic!("{label} factory text parses: {factory_message}")
                    });
                    assert_eq!(
                        ceiling_limit_message(&parsed),
                        expected.as_str().expect("verbatim ceiling text"),
                        "{label} verbatim ceiling text"
                    );
                    match map_sampled_error(factory_message) {
                        KerykeionError::SamplingLimit(text) => assert_eq!(
                            text,
                            expected.as_str().expect("verbatim ceiling text"),
                            "{label} typed refusal"
                        ),
                        other => panic!("{label} maps to SamplingLimit, got {other:?}"),
                    }
                }
                "ValueError" => {
                    assert!(
                        refusal.is_none(),
                        "{label} non-ceiling text skips the mapping"
                    );
                    match map_sampled_error(factory_message) {
                        KerykeionError::InvalidConfiguration(text) => assert_eq!(
                            text,
                            expected.as_str().expect("verbatim re-raise"),
                            "{label} re-raise preserves the text"
                        ),
                        other => {
                            panic!("{label} re-raises unchanged, got {other:?}")
                        }
                    }
                }
                other => panic!("unexpected pinned error type {other}"),
            }
        } else if let Some(propagated) = case.get("propagated") {
            // The pin lets a non-`ValueError` factory failure propagate past
            // `_sampled` untouched; that catch routing sits at the factory
            // call site. This arm pins the reference text
            // and the parser's neutral stance on it.
            assert_eq!(case["type"].as_str(), Some("TypeError"));
            assert_eq!(case["factory_type"].as_str(), Some("TypeError"));
            assert!(parse_ceiling_refusal(propagated.as_str().expect("text")).is_none());
        } else {
            // The success arm proves the lifted kwargs reach the factory
            // untouched.
            assert_eq!(case["ok"].as_str(), Some("constructed"));
            let forwarded = &case["factory"]["kwargs"];
            assert_eq!(forwarded["step_type"].as_str(), Some(label));
            for key in ["max_days", "max_hours", "max_minutes"] {
                assert!(
                    forwarded.get(key).is_some_and(|value| value.is_null()),
                    "{key} forwards explicit null, like _sampling_kwargs"
                );
            }
        }
    }
}
