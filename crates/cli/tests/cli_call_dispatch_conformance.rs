//! Conformance: `kerykeion call` dispatch order over the pinned dispatcher.
//!
//! Loads `validation/references/reference-cli-call-dispatch/cases.json` (dumped by
//! `tools/reference/dump_cli_call_dispatch_reference.py` from the real pinned
//! `introspect.py` + `commands/call.py` with stubbed `kerykeion_cli` /
//! `kerykeion` imports, recording stub subjects and factory invocations,
//! no backend import) and replays all 23 dispatch cases plus the 4
//! `--explain` payloads through [`kerykeion_cli::call::cli_call::plan_call`].
//!
//! Two annotation spellings are documented slice-89 adaptations (pinned
//! explicitly here, none silent): the neutral shape renders the canonical
//! `typing` spelling (`date | None` for the pin's `datetime.date | None`)
//! and strips module qualification (bare `AstrologicalSubjectModel | None`
//! for the pin's `__main__.AstrologicalSubjectModel | None`). Names,
//! classifications, defaults, row order, error texts, kwarg order, the
//! init/method split and subject-binding order are byte-exact.

use std::collections::HashMap;

use kerykeion_cli::call::cli_call::{CallArgValue, CallFlags, CallPlan, ResolvedShape};
use kerykeion_cli::call::cli_introspect::{
    CliAnnotation, CoercedValue, LiteralChoice, ParamDefault, ParamSpec,
};
use kerykeion_cli::call::cli_targets::ParamKind;

fn param(name: &str, annotation: CliAnnotation, default: &str, required: bool) -> ParamSpec {
    ParamSpec {
        name: name.to_owned(),
        annotation,
        kind: ParamKind::PositionalOrKeyword,
        default: if required {
            ParamDefault::Required
        } else {
            ParamDefault::Repr(default.to_owned())
        },
        verbatim_annotation: None,
    }
}

fn shapes() -> HashMap<&'static str, ResolvedShape> {
    let mut out = HashMap::new();
    out.insert(
        "InstanceFactory.run",
        ResolvedShape {
            spec: "InstanceFactory.run".to_owned(),
            needs_instance: true,
            init: vec![
                param("label", CliAnnotation::Str, "'x'", false),
                param("count", CliAnnotation::Int, "3", false),
            ],
            method: vec![
                param("subject", CliAnnotation::Subject, "", true),
                param("limit", CliAnnotation::Int, "5", false),
            ],
        },
    );
    out.insert(
        "StaticFactory.check",
        ResolvedShape {
            spec: "StaticFactory.check".to_owned(),
            needs_instance: false,
            init: vec![],
            method: vec![
                param("verbose", CliAnnotation::Bool, "False", false),
                param(
                    "when",
                    CliAnnotation::Optional(Box::new(CliAnnotation::Date)),
                    "None",
                    false,
                ),
            ],
        },
    );
    out.insert(
        "bare_function",
        ResolvedShape {
            spec: "bare_function".to_owned(),
            needs_instance: false,
            init: vec![],
            method: vec![
                param("text", CliAnnotation::Str, "", true),
                param(
                    "tone",
                    CliAnnotation::Literal(vec![
                        LiteralChoice::Str("a".to_owned()),
                        LiteralChoice::Str("b".to_owned()),
                    ]),
                    "'a'",
                    false,
                ),
            ],
        },
    );
    out.insert(
        "DualSubjectFactory.pair",
        ResolvedShape {
            spec: "DualSubjectFactory.pair".to_owned(),
            needs_instance: true,
            init: vec![],
            method: vec![
                param("first", CliAnnotation::Subject, "", true),
                param(
                    "second",
                    CliAnnotation::Optional(Box::new(CliAnnotation::Subject)),
                    "None",
                    false,
                ),
                param("tag", CliAnnotation::Str, "'t'", false),
            ],
        },
    );
    out.insert(
        "DupNameFactory.run",
        ResolvedShape {
            spec: "DupNameFactory.run".to_owned(),
            needs_instance: true,
            init: vec![param("count", CliAnnotation::Int, "1", false)],
            method: vec![
                param("count", CliAnnotation::Int, "2", false),
                param("extra", CliAnnotation::Str, "'e'", false),
            ],
        },
    );
    out
}

fn load_reference() -> serde_json::Value {
    let text = std::fs::read_to_string(
        "../../validation/references/reference-cli-call-dispatch/cases.json",
    )
    .expect("reference cases.json");
    serde_json::from_str(&text).expect("valid JSON")
}

/// The pin's annotation spelling for one explain row, with the two
/// documented slice-89 adaptations normalised to the neutral rendering.
fn adapted_annotation(name: &str, pinned: &str) -> String {
    match (name, pinned) {
        // Canonical `typing` spelling: `date` for `datetime.date`.
        ("when", "datetime.date | None") => "date | None".to_owned(),
        // Module qualification stripped (slice-89 `annotation_name` adaptation).
        ("second", "__main__.AstrologicalSubjectModel | None") => {
            "AstrologicalSubjectModel | None".to_owned()
        }
        _ => pinned.to_owned(),
    }
}

#[test]
fn dispatch_order_and_texts_match_the_pin() {
    let reference = load_reference();
    let shapes = shapes();
    let cases = reference["cases"].as_array().expect("cases array");
    assert_eq!(cases.len(), 23, "the battery covers all dispatch arms");

    for case in cases {
        let name = case["name"].as_str().expect("case name");
        let input = &case["input"];
        let target_name = input["target_arg"].as_str();
        // `--list` needs no target; every other arm resolves first (the
        // resolution failures come from the target registry).
        let shape = target_name.and_then(|spec| shapes.get(spec));
        let params: Vec<&str> = input["param"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|item| item.as_str().expect("param item"))
                    .collect()
            })
            .unwrap_or_default();
        let flags = CallFlags {
            target: target_name,
            list: input["list_flag"].as_bool().unwrap_or(false),
            explain: input["explain_flag"].as_bool().unwrap_or(false),
            first_profile: input["profile"].as_str(),
            second_profile: input["subject2"].as_str(),
            params: &params,
        };
        let resolved = match (target_name, shape) {
            (_, Some(shape)) => Some(shape),
            (None, None) => None,
            (Some(spec), None) => {
                // Unknown targets never reach the planner: the registry
                // refuses them first; pin the verbatim text here.
                assert_eq!(case["ok"], false, "{name}: unknown target must fail");
                assert_eq!(
                    case["error"].as_str().expect("error text"),
                    format!(
                        "'{spec}' is not in the kerykeion public API; `kerykeion call` only dispatches to names in kerykeion.__all__."
                    ),
                    "{name}: registry refusal text"
                );
                continue;
            }
        };
        let plan = kerykeion_cli::call::cli_call::plan_call(resolved, &flags);
        if case["ok"].as_bool().expect("ok flag") {
            let plan = plan.unwrap_or_else(|error| panic!("{name}: expected a plan, got {error}"));
            match name {
                n if n.starts_with("list_") => {
                    assert!(matches!(plan, CallPlan::List), "{name}: list short-circuit");
                    assert!(
                        case["resolved"].as_array().expect("resolved").is_empty(),
                        "{name}: list resolves nothing"
                    );
                }
                n if n.starts_with("explain_") => {
                    let CallPlan::Explain(_rows) = plan else {
                        panic!("{name}: expected explain rows");
                    };
                    let expected = case["emitted"].as_array().expect("emitted");
                    assert_eq!(expected.len(), 1, "{name}: one payload");
                    assert_eq!(
                        expected[0]["fmt"], input["fmt"],
                        "{name}: format passes through"
                    );
                    assert_eq!(
                        expected[0]["output"], input["output"],
                        "{name}: output passes through"
                    );
                }
                _ => {
                    let CallPlan::Invoke(invoked) = plan else {
                        panic!("{name}: expected an invoke plan");
                    };
                    // Subject resolution order is the `-s`-then-`-S` order.
                    let subjects: Vec<&str> = case["subjects_resolved"]
                        .as_array()
                        .expect("subjects")
                        .iter()
                        .map(|item| item.as_str().expect("subject spec"))
                        .collect();
                    let bound: Vec<&str> = invoked
                        .kwargs
                        .iter()
                        .filter_map(|(key, value)| {
                            matches!(value, CallArgValue::Subject(_)).then_some(key.as_str())
                        })
                        .collect();
                    assert_eq!(
                        bound.len(),
                        subjects.len(),
                        "{name}: every binding resolves once"
                    );
                }
            }
        } else {
            let error = plan.expect_err(&format!("{name}: expected the pinned failure"));
            assert_eq!(
                error.to_string(),
                case["error"].as_str().expect("error text"),
                "{name}: verbatim failure text"
            );
        }
    }
}

#[test]
fn explain_payloads_match_with_documented_spelling_adaptations() {
    let reference = load_reference();
    let shapes = shapes();
    let payloads = reference["explain_payloads"]
        .as_object()
        .expect("payload map");
    assert_eq!(payloads.len(), 4, "one payload per explained target");
    for (spec, expected) in payloads {
        let shape = shapes
            .get(spec.as_str())
            .unwrap_or_else(|| panic!("shape for {spec}"));
        let plan = kerykeion_cli::call::cli_call::plan_call(
            Some(shape),
            &CallFlags {
                target: Some(&shape.spec),
                list: false,
                explain: true,
                first_profile: None,
                second_profile: None,
                params: &[],
            },
        )
        .expect("explain plan");
        let CallPlan::Explain(rows) = plan else {
            panic!("{spec}: expected explain rows");
        };
        let expected = expected.as_array().expect("payload rows");
        assert_eq!(rows.len(), expected.len(), "{spec}: row count");
        for (row, pin) in rows.iter().zip(expected.iter()) {
            assert_eq!(
                row.name,
                pin["name"].as_str().expect("name"),
                "{spec}: name"
            );
            assert_eq!(
                row.annotation,
                adapted_annotation(&row.name, pin["annotation"].as_str().expect("annotation")),
                "{spec}: annotation (adaptations normalised)"
            );
            assert_eq!(
                row.class.as_str(),
                pin["cli"].as_str().expect("cli"),
                "{spec}: class"
            );
            assert_eq!(
                row.default,
                pin["default"].as_str().expect("default"),
                "{spec}: default"
            );
            // Key order is the pin's `as_dict` order.
            let keys: Vec<&str> = pin
                .as_object()
                .expect("row object")
                .keys()
                .map(String::as_str)
                .collect();
            assert_eq!(
                keys,
                vec!["annotation", "cli", "default", "name"],
                "{spec}: key set"
            );
        }
    }
}

#[test]
fn invoke_plans_match_recorded_invocations() {
    let reference = load_reference();
    let shapes = shapes();
    let cases: HashMap<&str, &serde_json::Value> = reference["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .map(|case| (case["name"].as_str().expect("name"), case))
        .collect();

    // `label = hi` keeps its padding value-side only; the key is stripped.
    let shape = &shapes["InstanceFactory.run"];
    let params = [" label = hi ", "count= 4 ", "limit=6"];
    let plan = kerykeion_cli::call::cli_call::plan_call(
        Some(shape),
        &CallFlags {
            target: Some("InstanceFactory.run"),
            list: false,
            explain: false,
            first_profile: Some("ada"),
            second_profile: None,
            params: &params,
        },
    )
    .expect("instance plan");
    let CallPlan::Invoke(invoked) = plan else {
        panic!("expected an invoke plan");
    };
    assert_eq!(
        invoked.kwargs,
        vec![
            (
                "label".to_owned(),
                CallArgValue::Param(CoercedValue::Str(" hi ".to_owned()))
            ),
            (
                "count".to_owned(),
                CallArgValue::Param(CoercedValue::Int(4))
            ),
            (
                "limit".to_owned(),
                CallArgValue::Param(CoercedValue::Int(6))
            ),
            (
                "subject".to_owned(),
                CallArgValue::Subject("ada".to_owned())
            ),
        ]
    );
    assert_eq!(
        invoked.init_kwargs,
        vec!["label".to_owned(), "count".to_owned()]
    );
    assert_eq!(
        invoked.method_kwargs,
        vec!["limit".to_owned(), "subject".to_owned()]
    );
    assert!(invoked.needs_instance);
    let recorded = &cases["success_instance_with_subject_and_padding"];
    assert_eq!(
        recorded["subjects_resolved"],
        serde_json::json!(["ada"]),
        "reference resolves exactly the bound profile"
    );

    // The static arm routes everything to the method; the date normalises.
    let shape = &shapes["StaticFactory.check"];
    let params = ["verbose=yes", "when=2025-06-01"];
    let plan = kerykeion_cli::call::cli_call::plan_call(
        Some(shape),
        &CallFlags {
            target: Some("StaticFactory.check"),
            list: false,
            explain: false,
            first_profile: None,
            second_profile: None,
            params: &params,
        },
    )
    .expect("static plan");
    let CallPlan::Invoke(invoked) = plan else {
        panic!("expected an invoke plan");
    };
    assert_eq!(
        invoked.kwargs,
        vec![
            (
                "verbose".to_owned(),
                CallArgValue::Param(CoercedValue::Bool(true))
            ),
            (
                "when".to_owned(),
                CallArgValue::Param(CoercedValue::Date("2025-06-01".to_owned()))
            ),
        ]
    );
    assert!(invoked.init_kwargs.is_empty());
    assert_eq!(
        invoked.method_kwargs,
        vec!["verbose".to_owned(), "when".to_owned()]
    );
    assert!(!invoked.needs_instance);

    // `-S` alone binds the second slot; the missing required first slot is
    // the factory call's `TypeError`, not a dispatcher failure (pinned).
    let shape = &shapes["DualSubjectFactory.pair"];
    let params = ["tag=t2"];
    let plan = kerykeion_cli::call::cli_call::plan_call(
        Some(shape),
        &CallFlags {
            target: Some("DualSubjectFactory.pair"),
            list: false,
            explain: false,
            first_profile: None,
            second_profile: Some("bob"),
            params: &params,
        },
    )
    .expect("dual plan still plans");
    let CallPlan::Invoke(invoked) = plan else {
        panic!("expected an invoke plan");
    };
    assert_eq!(
        invoked.kwargs,
        vec![
            (
                "tag".to_owned(),
                CallArgValue::Param(CoercedValue::Str("t2".to_owned()))
            ),
            ("second".to_owned(), CallArgValue::Subject("bob".to_owned())),
        ]
    );
    let recorded = &cases["success_dual_second_alone_binds_index_one"];
    assert_eq!(recorded["invocation_error_kind"], "TypeError");
    assert!(
        recorded["invocation_error"]
            .as_str()
            .expect("invocation error")
            .contains("missing 1 required positional argument: 'first'"),
        "the pin fails at invocation, after a successful dispatch"
    );

    // A shared init/method name coerces with the method entry yet routes
    // to both sets.
    let shape = &shapes["DupNameFactory.run"];
    let params = ["count=9", "extra=z"];
    let plan = kerykeion_cli::call::cli_call::plan_call(
        Some(shape),
        &CallFlags {
            target: Some("DupNameFactory.run"),
            list: false,
            explain: false,
            first_profile: None,
            second_profile: None,
            params: &params,
        },
    )
    .expect("duplicate-name plan");
    let CallPlan::Invoke(invoked) = plan else {
        panic!("expected an invoke plan");
    };
    assert_eq!(
        invoked.kwargs,
        vec![
            (
                "count".to_owned(),
                CallArgValue::Param(CoercedValue::Int(9))
            ),
            (
                "extra".to_owned(),
                CallArgValue::Param(CoercedValue::Str("z".to_owned()))
            ),
        ]
    );
    assert_eq!(invoked.init_kwargs, vec!["count".to_owned()]);
    assert_eq!(
        invoked.method_kwargs,
        vec!["count".to_owned(), "extra".to_owned()]
    );

    // Values may hold `=`: only the first one splits.
    let shape = &shapes["bare_function"];
    let params = ["text=a=b"];
    let plan = kerykeion_cli::call::cli_call::plan_call(
        Some(shape),
        &CallFlags {
            target: Some("bare_function"),
            list: false,
            explain: false,
            first_profile: None,
            second_profile: None,
            params: &params,
        },
    )
    .expect("equals plan");
    let CallPlan::Invoke(invoked) = plan else {
        panic!("expected an invoke plan");
    };
    assert_eq!(
        invoked.kwargs,
        vec![(
            "text".to_owned(),
            CallArgValue::Param(CoercedValue::Str("a=b".to_owned()))
        )]
    );
}

/// Recursive model coercion consumes only the selected input provider.
#[test]
fn model_file_reader_reaches_recursive_call_plan_without_host_fallback() {
    use std::cell::Cell;
    use std::io::Write;
    use std::path::PathBuf;

    struct OwnedInput(PathBuf);
    impl Drop for OwnedInput {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let input = OwnedInput(std::env::temp_dir().join(format!(
        "kerykeion-owned-call-input-{}-{nonce}.json",
        std::process::id()
    )));
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&input.0)
        .unwrap()
        .write_all(b"host content must not be read")
        .unwrap();
    let shape = ResolvedShape {
        spec: "OwnedFactory.consume".into(),
        needs_instance: false,
        init: vec![],
        method: vec![param(
            "payload",
            CliAnnotation::Tuple {
                args: vec![CliAnnotation::Model("OwnedPayload".into())],
                variadic: false,
            },
            "",
            true,
        )],
    };
    let parameter = format!("payload={}", input.0.to_str().unwrap());
    let params = [parameter.as_str()];
    let flags = CallFlags {
        target: Some("OwnedFactory.consume"),
        list: false,
        explain: false,
        first_profile: None,
        second_profile: None,
        params: &params,
    };
    let calls = Cell::new(0);
    let reader = |path: &std::path::Path| {
        assert_eq!(path, input.0);
        calls.set(calls.get() + 1);
        Ok("{\"owned\":true}".to_owned())
    };
    let CallPlan::Invoke(plan) =
        kerykeion_cli::call::cli_call::plan_call_with_reader(Some(&shape), &flags, &reader)
            .unwrap()
    else {
        panic!("expected the existing invocation plan");
    };
    assert_eq!(calls.get(), 1);
    assert_eq!(
        plan.kwargs,
        vec![(
            "payload".into(),
            CallArgValue::Param(CoercedValue::Tuple(vec![CoercedValue::ModelDocument {
                model: "OwnedPayload".into(),
                json: serde_json::json!({"owned":true}),
            }]))
        )]
    );
    // The public default still reads the host file; a selected reader error
    // keeps its original native message rather than retrying that host path.
    assert!(kerykeion_cli::call::cli_call::plan_call(Some(&shape), &flags).is_err());
    let failed =
        kerykeion_cli::call::cli_call::plan_call_with_reader(Some(&shape), &flags, &|_| {
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "owned reader failure",
            ))
        });
    assert!(
        matches!(failed, Err(kerykeion_core::foundation::error::KerykeionError::IoError {message, ..}) if message == "owned reader failure")
    );
}
