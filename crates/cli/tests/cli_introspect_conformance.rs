//! Introspect conformance: coercion, classification and help match the pin.
//!
//! The reference (`validation/references/reference-cli-introspect/cases.json`, dumped
//! by `tools/reference/dump_cli_introspect_reference.py` from the real pinned
//! `introspect.py` and `parser.py` — `git show <pin>`, stdlib + pydantic
//! only, no backend / `kerykeion` import — over synthetic annotations)
//! encodes scalar / bool / literal / union / number / temporal / sequence /
//! mapping / model coercions with verbatim error texts, the classification
//! and naming batteries, the `explain` payloads and the parser help
//! mechanics. This suite asserts [`kerykeion_cli::call::cli_introspect`] reproduces
//! every case: failure texts byte-exact, success values in the pinned
//! variant with the pinned rendering (datetimes in the documented
//! normalized ISO spelling), with the documented adaptations pinned
//! explicitly rather than silently.
//!
//! Deliberate divergences from a naive port, all recorded in the module
//! docs and pinned below: explicit integers outside `i64` fail with a capacity error,
//! calendrically impossible dates report the generic invalid-ISO text,
//! JSON-arm element failures and non-array JSON report stable texts (not
//! the installed pydantic wording), model documents ride through without
//! schema validation, and model-union names render bare.

use kerykeion_cli::call::cli_introspect::{
    CLI, CliAnnotation, CoercedValue, JSON_ONLY, LiteralChoice, ParamDefault, ParamSpec, SUBJECT,
    UNSUPPORTED, annotation_name, classify, coerce_literal, coerce_scalar, coerce_value,
    command_usage, explain, is_csv_scalar, is_subject, strip_optional, summary_of_doc,
};
use kerykeion_cli::call::cli_targets::ParamKind;
use kerykeion_core::foundation::error::KerykeionError;
use serde_json::Value;
use std::collections::BTreeMap;

fn reference() -> Value {
    let text = include_str!("../../../validation/references/reference-cli-introspect/cases.json");
    serde_json::from_str(text).expect("reference-cli-introspect/cases.json parses")
}

fn family(reference: &Value, name: &str) -> Vec<Value> {
    reference[name]
        .as_array()
        .unwrap_or_else(|| panic!("family {name} missing"))
        .clone()
}

fn invalid_message(result: Result<CoercedValue, KerykeionError>) -> String {
    match result.expect_err("reference records an error") {
        KerykeionError::InvalidConfiguration(text) => text,
        other => panic!("expected InvalidConfiguration, got {other:?}"),
    }
}

/// CPython `repr` of a short string (the battery needs quotes, backslashes
/// and ASCII controls only).
fn test_repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(text.len() + 2);
    out.push(quote);
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if c < '\x20' || c == '\x7f' => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// Python `repr(float)` spelling for finite values.
fn test_float_repr(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_owned();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-inf".to_owned()
        } else {
            "inf".to_owned()
        };
    }
    if value.fract() == 0.0 {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}

fn test_json_repr(value: &Value) -> String {
    match value {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                value.to_string()
            } else if let Some(value) = number.as_u64() {
                value.to_string()
            } else {
                test_float_repr(number.as_f64().expect("JSON number is f64"))
            }
        }
        Value::String(text) => test_repr(text),
        Value::Array(items) => format!(
            "[{}]",
            items
                .iter()
                .map(test_json_repr)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Object(map) => format!(
            "{{{}}}",
            map.iter()
                .map(|(key, item)| format!("{}: {}", test_repr(key), test_json_repr(item)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// The Python-`repr`-like rendering of a coerced scalar/collection value.
/// Datetimes, model documents and carried JSON have their own assertions.
fn canonical(value: &CoercedValue) -> String {
    match value {
        CoercedValue::Bool(true) => "True".to_owned(),
        CoercedValue::Bool(false) => "False".to_owned(),
        CoercedValue::Int(value) => value.to_string(),
        CoercedValue::Float(value) => test_float_repr(*value),
        CoercedValue::Str(text) => test_repr(text),
        CoercedValue::Null => "None".to_owned(),
        CoercedValue::List(items) => format!(
            "[{}]",
            items.iter().map(canonical).collect::<Vec<_>>().join(", ")
        ),
        CoercedValue::Set(items) => format!(
            "{{{}}}",
            items.iter().map(canonical).collect::<Vec<_>>().join(", ")
        ),
        CoercedValue::FrozenSet(items) => format!(
            "frozenset({{{}}})",
            items.iter().map(canonical).collect::<Vec<_>>().join(", ")
        ),
        CoercedValue::Tuple(items) => {
            if items.len() == 1 {
                format!("({},)", canonical(&items[0]))
            } else {
                format!(
                    "({})",
                    items.iter().map(canonical).collect::<Vec<_>>().join(", ")
                )
            }
        }
        CoercedValue::Map(map) => format!(
            "{{{}}}",
            map.iter()
                .map(|(key, item)| format!("{}: {}", test_repr(key), test_json_repr(item)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => panic!("no canonical rendering for {other:?}"),
    }
}

fn literal_choices(label: &str) -> Vec<LiteralChoice> {
    match label {
        "Literal['tropical', 'sidereal']" => vec![
            LiteralChoice::Str("tropical".to_owned()),
            LiteralChoice::Str("sidereal".to_owned()),
        ],
        "Literal['a', 'b']" => vec![
            LiteralChoice::Str("a".to_owned()),
            LiteralChoice::Str("b".to_owned()),
        ],
        "Literal[1, 2]" => vec![LiteralChoice::Int(1), LiteralChoice::Int(2)],
        "Literal[True, False]" => vec![LiteralChoice::Bool(true), LiteralChoice::Bool(false)],
        "Literal[1, True]" => vec![LiteralChoice::Int(1), LiteralChoice::Bool(true)],
        "Literal[1.5, 2.5]" => vec![LiteralChoice::Float(1.5), LiteralChoice::Float(2.5)],
        "Literal['a', 1, True]" => vec![
            LiteralChoice::Str("a".to_owned()),
            LiteralChoice::Int(1),
            LiteralChoice::Bool(true),
        ],
        "Literal[1.0, 2.0]" => vec![LiteralChoice::Float(1.0), LiteralChoice::Float(2.0)],
        "Literal['a', None]" => vec![LiteralChoice::Str("a".to_owned()), LiteralChoice::Null],
        other => panic!("unknown literal label {other}"),
    }
}

fn annotation(label: &str) -> CliAnnotation {
    match label {
        "bool" => CliAnnotation::Bool,
        "int" => CliAnnotation::Int,
        "float" => CliAnnotation::Float,
        "str" => CliAnnotation::Str,
        "datetime" => CliAnnotation::Datetime,
        "date" => CliAnnotation::Date,
        "dict" => CliAnnotation::Dict,
        "Dict[str, int]" => {
            CliAnnotation::DictOf(Box::new(CliAnnotation::Str), Box::new(CliAnnotation::Int))
        }
        "Mapping[str, int]" => {
            CliAnnotation::MappingOf(Box::new(CliAnnotation::Str), Box::new(CliAnnotation::Int))
        }
        "int | None" => CliAnnotation::Optional(Box::new(CliAnnotation::Int)),
        "int | float" => CliAnnotation::Union(vec![CliAnnotation::Int, CliAnnotation::Float]),
        "int | str" => CliAnnotation::Union(vec![CliAnnotation::Int, CliAnnotation::Str]),
        "int | str | None" => {
            CliAnnotation::NullableUnion(vec![CliAnnotation::Int, CliAnnotation::Str])
        }
        "List[int]" => CliAnnotation::List(Box::new(CliAnnotation::Int)),
        "List[str]" => CliAnnotation::List(Box::new(CliAnnotation::Str)),
        "List[datetime.datetime]" => CliAnnotation::List(Box::new(CliAnnotation::Datetime)),
        "List[Literal['a', 'b']]" => CliAnnotation::List(Box::new(CliAnnotation::Literal(
            literal_choices("Literal['a', 'b']"),
        ))),
        "List[__main__.Widget]" => {
            CliAnnotation::List(Box::new(CliAnnotation::Model("Widget".to_owned())))
        }
        "Set[int]" => CliAnnotation::Set(Box::new(CliAnnotation::Int)),
        "FrozenSet[int]" => CliAnnotation::FrozenSet(Box::new(CliAnnotation::Int)),
        "Tuple[int, str]" => CliAnnotation::Tuple {
            args: vec![CliAnnotation::Int, CliAnnotation::Str],
            variadic: false,
        },
        "Tuple[int, ...]" => CliAnnotation::Tuple {
            args: vec![],
            variadic: true,
        },
        "Sequence[str]" => CliAnnotation::Sequence(Box::new(CliAnnotation::Str)),
        "Widget" => CliAnnotation::Model("Widget".to_owned()),
        "Custom" => CliAnnotation::Custom("Custom".to_owned()),
        "AstrologicalSubjectModel" => CliAnnotation::Subject,
        "empty" | "any" => CliAnnotation::Empty,
        "Any" => CliAnnotation::Any,
        "Dict" => CliAnnotation::Dict,
        "Literal[str]" => CliAnnotation::Literal(literal_choices("Literal['a', 'b']")),
        "Literal[int]" => CliAnnotation::Literal(literal_choices("Literal[1, 2]")),
        "Tuple[int,str]" => CliAnnotation::Tuple {
            args: vec![CliAnnotation::Int, CliAnnotation::Str],
            variadic: false,
        },
        "Dict[str,int]" => {
            CliAnnotation::DictOf(Box::new(CliAnnotation::Str), Box::new(CliAnnotation::Int))
        }
        "Mapping[str,int]" => {
            CliAnnotation::MappingOf(Box::new(CliAnnotation::Str), Box::new(CliAnnotation::Int))
        }
        "Union[int,float]" => CliAnnotation::Union(vec![CliAnnotation::Int, CliAnnotation::Float]),
        "Union[int,dict]" => CliAnnotation::Union(vec![CliAnnotation::Int, CliAnnotation::Dict]),
        "Optional[int]" => CliAnnotation::Optional(Box::new(CliAnnotation::Int)),
        "PEP604" => CliAnnotation::Union(vec![CliAnnotation::Int, CliAnnotation::Float]),
        "Subject" => CliAnnotation::Subject,
        "Optional[Subject]" => CliAnnotation::Optional(Box::new(CliAnnotation::Subject)),
        "Union[Subject,int]" => {
            CliAnnotation::Union(vec![CliAnnotation::Subject, CliAnnotation::Int])
        }
        "Model" => CliAnnotation::Model("Widget".to_owned()),
        other if other.starts_with("Literal") => CliAnnotation::Literal(literal_choices(other)),
        other => panic!("unknown annotation label {other}"),
    }
}

#[test]
fn constants_match_pin() {
    assert_eq!(
        (CLI, JSON_ONLY, SUBJECT, UNSUPPORTED),
        ("cli", "json-only", "subject", "unsupported")
    );
    let cases = reference();
    assert_eq!(cases["constants"]["CLI"], "cli");
    assert_eq!(cases["constants"]["JSON_ONLY"], "json-only");
    assert_eq!(cases["constants"]["SUBJECT"], "subject");
    assert_eq!(cases["constants"]["UNSUPPORTED"], "unsupported");
}

#[test]
fn scalar_bool_and_literal_coercions_match_pin() {
    let cases = reference();
    let scalar = family(&cases, "scalar");
    assert_eq!(scalar.len(), 20, "reference scalar battery");
    for record in &scalar {
        let raw = record["raw"].as_str().expect("raw text");
        // Documented i64 adaptation (see the `int` case below).
        if raw == "123456789012345678901234567890" {
            assert_eq!(record["type"], "int");
            assert_eq!(
                invalid_message(coerce_scalar(raw)),
                format!("integer outside native i64 capacity: {}", test_repr(raw))
            );
            continue;
        }
        let value = coerce_scalar(raw).expect("representable scalar");
        assert_eq!(canonical(&value), record["repr"], "scalar {raw:?}");
        assert_eq!(
            match &value {
                CoercedValue::Bool(_) => "bool",
                CoercedValue::Int(_) => "int",
                CoercedValue::Float(_) => "float",
                CoercedValue::Str(_) => "str",
                CoercedValue::Null => "NoneType",
                other => panic!("unexpected scalar variant {other:?}"),
            },
            record["type"].as_str().expect("type text"),
            "scalar type {raw:?}"
        );
    }
    let bool_cases = family(&cases, "bool");
    assert_eq!(bool_cases.len(), 16, "reference bool battery");
    for record in &bool_cases {
        let raw = record["raw"].as_str().expect("raw text");
        let result = coerce_value(&CliAnnotation::Bool, raw);
        if record["ok"].as_bool().expect("ok flag") {
            assert_eq!(
                canonical(&result.expect("bool success")),
                record["repr"],
                "bool {raw:?}"
            );
        } else {
            assert_eq!(
                invalid_message(result),
                record["error"].as_str().expect("error text"),
                "bool miss {raw:?}"
            );
        }
    }
    let literal = family(&cases, "literal");
    assert_eq!(literal.len(), 24, "reference literal battery");
    for record in &literal {
        let label = record["annotation"].as_str().expect("annotation label");
        let raw = record["raw"].as_str().expect("raw text");
        let choices = literal_choices(label);
        let via_coerce = coerce_value(&CliAnnotation::Literal(choices.clone()), raw);
        let via_direct = coerce_literal(&choices, raw);
        assert_eq!(
            via_direct.is_ok(),
            record["ok"].as_bool().expect("ok flag"),
            "literal {label} {raw:?}"
        );
        if record["ok"].as_bool().expect("ok flag") {
            let value = via_coerce.expect("literal success");
            assert_eq!(via_direct.expect("literal success"), value);
            assert_eq!(canonical(&value), record["repr"], "literal {label} {raw:?}");
            assert_eq!(
                match &value {
                    CoercedValue::Bool(_) => "bool",
                    CoercedValue::Int(_) => "int",
                    CoercedValue::Float(_) => "float",
                    CoercedValue::Str(_) => "str",
                    other => panic!("unexpected literal variant {other:?}"),
                },
                record["type"].as_str().expect("type text"),
                "literal type {label} {raw:?}"
            );
        } else {
            let text = invalid_message(via_coerce);
            assert_eq!(
                text,
                invalid_message(via_direct),
                "both literal paths agree"
            );
            assert_eq!(
                text,
                record["error"].as_str().expect("error text"),
                "literal {label} {raw:?}"
            );
        }
    }
}

#[test]
fn union_any_number_and_fallthrough_coercions_match_pin() {
    let cases = reference();
    for family_name in ["union", "any", "numbers", "fallthrough"] {
        let battery = family(&cases, family_name);
        assert!(!battery.is_empty(), "family {family_name} present");
        for record in &battery {
            let label = record["annotation"].as_str().expect("annotation label");
            let raw = record["raw"].as_str().expect("raw text");
            // The source oracle retains arbitrary precision. The explicit
            // native i64 capacity boundary must never substitute a float.
            if label == "int" && raw == "123456789012345678901234567890" {
                assert_eq!(record["type"], "int");
                assert_eq!(
                    invalid_message(coerce_value(&annotation(label), raw)),
                    format!("integer outside native i64 capacity: {}", test_repr(raw))
                );
                continue;
            }
            let result = coerce_value(&annotation(label), raw);
            if record["ok"].as_bool().expect("ok flag") {
                let value = result.expect("success");
                assert_eq!(
                    match &value {
                        CoercedValue::Bool(_) => "bool",
                        CoercedValue::Int(_) => "int",
                        CoercedValue::Float(_) => "float",
                        CoercedValue::Str(_) => "str",
                        CoercedValue::Null => "NoneType",
                        other => panic!("unexpected variant {other:?}"),
                    },
                    record["type"].as_str().expect("type text"),
                    "{family_name} {label} {raw:?}"
                );
                assert_eq!(
                    canonical(&value),
                    record["repr"],
                    "{family_name} {label} {raw:?}"
                );
            } else {
                assert_eq!(
                    invalid_message(result),
                    record["error"].as_str().expect("error text"),
                    "{family_name} {label} {raw:?}"
                );
            }
        }
    }
}

#[test]
fn temporal_coercions_match_pin() {
    let cases = reference();
    let battery = family(&cases, "dates");
    assert_eq!(battery.len(), 12, "reference dates battery");
    // Normalized ISO spellings the port produces (the pin reports Python
    // `repr`s; value identity is the calendar instant, pinned here).
    let expected: BTreeMap<(&str, &str), CoercedValue> = BTreeMap::from([
        (
            ("datetime", "2025-06-01T10:30:00"),
            CoercedValue::Datetime("2025-06-01T10:30:00".to_owned()),
        ),
        (
            ("datetime", "2025-06-01"),
            CoercedValue::Datetime("2025-06-01T00:00:00".to_owned()),
        ),
        (
            ("datetime", "2025-06-01 10:30:00"),
            CoercedValue::Datetime("2025-06-01T10:30:00".to_owned()),
        ),
        (
            ("datetime", "2025-06-01T10:30:00.123456"),
            CoercedValue::Datetime("2025-06-01T10:30:00.123456".to_owned()),
        ),
        (
            ("datetime", "2025-06-01T10:30:00+00:00"),
            CoercedValue::AwareDatetime("2025-06-01T10:30:00+00:00".to_owned()),
        ),
        (
            ("datetime", "2025-06-01T12:30:00+02:00"),
            CoercedValue::AwareDatetime("2025-06-01T12:30:00+02:00".to_owned()),
        ),
        (
            ("datetime", "2025-06-01T10:30:00Z"),
            CoercedValue::AwareDatetime("2025-06-01T10:30:00+00:00".to_owned()),
        ),
        (
            ("date", "2025-06-01"),
            CoercedValue::Date("2025-06-01".to_owned()),
        ),
    ]);
    for record in &battery {
        let label = record["annotation"].as_str().expect("annotation label");
        let raw = record["raw"].as_str().expect("raw text");
        let result = coerce_value(&annotation(label), raw);
        if record["ok"].as_bool().expect("ok flag") {
            let value = result.expect("temporal success");
            assert_eq!(
                value,
                expected[&(label, raw)],
                "temporal value {label} {raw:?}"
            );
            // The reference records the pin accepted the same input (and
            // which Python type it produced).
            assert_eq!(
                record["type"],
                if label == "date" { "date" } else { "datetime" }
            );
        } else if raw == "1990-13-40" {
            // Documented adaptation: the pin reports the CPython range
            // message, the port the generic invalid-ISO text.
            assert_eq!(record["error"], "month must be in 1..12, not 13");
            assert_eq!(
                invalid_message(result),
                "Invalid isoformat string: '1990-13-40'"
            );
        } else {
            assert_eq!(
                invalid_message(result),
                record["error"].as_str().expect("error text"),
                "temporal miss {label} {raw:?}"
            );
        }
    }
}

#[test]
fn sequence_mapping_and_model_coercions_match_pin() {
    let cases = reference();
    let battery = family(&cases, "sequences");
    assert_eq!(battery.len(), 23, "reference sequences battery");
    for record in &battery {
        let label = record["annotation"].as_str().expect("annotation label");
        let raw = record["raw"].as_str().expect("raw text");
        let result = coerce_value(&annotation(label), raw);
        if record["ok"].as_bool().expect("ok flag") {
            // Model items retain parsed JSON. Other cases compare repr.
            if label == "List[__main__.Widget]" {
                let expected: Value = serde_json::from_str(raw).expect("valid JSON array");
                assert_eq!(
                    result.expect("model sequence success"),
                    CoercedValue::List(
                        expected
                            .as_array()
                            .expect("array")
                            .iter()
                            .cloned()
                            .map(CoercedValue::Json)
                            .collect()
                    ),
                    "model sequence {raw:?}"
                );
                continue;
            }
            let value = result.expect("sequence success");
            assert_eq!(
                match &value {
                    CoercedValue::List(_) => "list",
                    CoercedValue::Set(_) => "set",
                    CoercedValue::FrozenSet(_) => "frozenset",
                    CoercedValue::Tuple(_) => "tuple",
                    other => panic!("unexpected sequence variant {other:?}"),
                },
                record["type"].as_str().expect("type text"),
                "sequence type {label} {raw:?}"
            );
            // Temporal items pin the normalized ISO spelling (the pin
            // reports Python reprs; instants coincide).
            if label == "List[datetime.datetime]" {
                assert_eq!(
                    value,
                    CoercedValue::List(vec![
                        CoercedValue::Datetime("2025-06-01T10:30:00".to_owned()),
                        CoercedValue::Datetime("2025-06-02T10:30:00".to_owned()),
                    ])
                );
                continue;
            }
            assert_eq!(
                canonical(&value),
                record["repr"],
                "sequence {label} {raw:?}"
            );
        } else if label == "List[int]" && raw == "[\"a\"]" {
            // Documented adaptation: the pin reports the installed
            // pydantic wording; the port reports the stable element text.
            assert!(
                record["error"]
                    .as_str()
                    .expect("error text")
                    .contains("int_parsing")
            );
            assert_eq!(
                invalid_message(result),
                "invalid literal for int() with base 10: 'a'"
            );
        } else if label == "List[__main__.Widget]" {
            // Documented adaptation: the pin reports the installed
            // pydantic wording; the port reports the stable shape text.
            assert!(
                record["error"]
                    .as_str()
                    .expect("error text")
                    .contains("list_type")
            );
            assert_eq!(
                invalid_message(result),
                "'\"x\"' is not valid JSON for Widget: expected an array"
            );
        } else {
            assert_eq!(
                invalid_message(result),
                record["error"].as_str().expect("error text"),
                "sequence miss {label} {raw:?}"
            );
        }
    }
    let mappings = family(&cases, "mappings");
    assert_eq!(mappings.len(), 7, "reference mappings battery");
    for record in &mappings {
        let label = record["annotation"].as_str().expect("annotation label");
        let raw = record["raw"].as_str().expect("raw text");
        let result = coerce_value(&annotation(label), raw);
        if record["ok"].as_bool().expect("ok flag") {
            assert_eq!(
                canonical(&result.expect("mapping success")),
                record["repr"],
                "mapping {raw:?}"
            );
            assert_eq!(record["type"], "dict");
        } else {
            assert_eq!(
                invalid_message(result),
                record["error"].as_str().expect("error text"),
                "mapping miss {raw:?}"
            );
        }
    }
    let models = family(&cases, "models");
    assert_eq!(models.len(), 3, "reference models battery");
    assert_eq!(
        invalid_message(coerce_value(&annotation("Widget"), "missing_model.json")),
        models[0]["error"].as_str().expect("error text"),
        "model file-missing text verbatim"
    );
    // Coercion returns parsed JSON for a valid model document.
    let directory = std::env::temp_dir().join("kerykeion-cli-introspect");
    std::fs::create_dir_all(&directory).expect("temp dir");
    let document = directory.join("widget.json");
    std::fs::write(&document, "{\"x\": 3}").expect("temp document");
    let path = document.to_str().expect("utf-8 path").to_owned();
    assert_eq!(
        coerce_value(&annotation("Widget"), &path).expect("model document"),
        CoercedValue::ModelDocument {
            model: "Widget".to_owned(),
            json: serde_json::json!({"x": 3}),
        }
    );
    assert_eq!(models[1]["type"], "Widget");
    // Coercion returns the JSON for later model validation.
    let broken = directory.join("broken.json");
    std::fs::write(&broken, "{\"x\": \"not-an-int\"}").expect("temp document");
    let broken_path = broken.to_str().expect("utf-8 path").to_owned();
    assert!(
        models[2]["error"]
            .as_str()
            .expect("error text")
            .contains("int_parsing")
    );
    assert_eq!(
        coerce_value(&annotation("Widget"), &broken_path).expect("carried document"),
        CoercedValue::ModelDocument {
            model: "Widget".to_owned(),
            json: serde_json::json!({"x": "not-an-int"}),
        }
    );
    std::fs::remove_file(&document).ok();
    std::fs::remove_file(&broken).ok();
}

#[test]
fn classification_naming_and_subjects_match_pin() {
    let cases = reference();
    let battery = family(&cases, "classify");
    assert_eq!(battery.len(), 26, "reference classify battery");
    for record in &battery {
        let label = record["label"].as_str().expect("case label");
        let resolved = annotation(label);
        assert_eq!(
            classify(&resolved).as_str(),
            record["class"].as_str().expect("class text"),
            "classify {label}"
        );
        assert_eq!(
            is_csv_scalar(&resolved),
            record["csv_scalar"].as_bool().expect("csv flag"),
            "csv scalar {label}"
        );
        assert_eq!(
            annotation_name(&resolved),
            record["annotation"]
                .as_str()
                .expect("annotation text")
                .replace("__main__.", ""),
            "annotation name {label} (module qualification is caller context)"
        );
    }
    let names = family(&cases, "annotation_names");
    assert_eq!(names.len(), 26, "reference names battery");
    for record in &names {
        let label = record["label"].as_str().expect("case label");
        assert_eq!(
            annotation_name(&annotation(label)),
            record["name"]
                .as_str()
                .expect("name text")
                .replace("__main__.", ""),
            "name {label}"
        );
    }
    let subjects = family(&cases, "subjects");
    assert_eq!(subjects.len(), 26, "reference subjects battery");
    for record in &subjects {
        let label = record["label"].as_str().expect("case label");
        assert_eq!(
            is_subject(&annotation(label)),
            record["is_subject"].as_bool().expect("subject flag"),
            "subject detection {label}"
        );
    }
    let helpers = family(&cases, "union_helpers");
    assert_eq!(helpers.len(), 4, "reference union-helper battery");
    let stripped: Vec<(&str, &str)> = vec![
        ("typing-optional", "int"),
        ("pep604-optional", "int"),
        ("plain", "int"),
        ("multi-union", "int | str | None"),
    ];
    for (record, (label, expected)) in helpers.iter().zip(stripped.iter()) {
        assert_eq!(record["label"], *label);
        let resolved = match *label {
            "typing-optional" | "pep604-optional" => {
                CliAnnotation::Optional(Box::new(CliAnnotation::Int))
            }
            "plain" => CliAnnotation::Int,
            _ => CliAnnotation::NullableUnion(vec![CliAnnotation::Int, CliAnnotation::Str]),
        };
        assert_eq!(
            annotation_name(&strip_optional(&resolved)),
            *expected,
            "strip {label}"
        );
    }
}

fn spec(
    name: &str,
    annotation: CliAnnotation,
    kind: ParamKind,
    default: ParamDefault,
) -> ParamSpec {
    ParamSpec {
        name: name.to_owned(),
        annotation,
        kind,
        default,
        verbatim_annotation: None,
    }
}

#[test]
fn explain_payloads_match_pin() {
    let cases = reference();
    let battery = family(&cases, "explain");
    assert_eq!(battery.len(), 2, "reference explain battery");
    let explained = explain(
        &[
            spec(
                "name",
                CliAnnotation::Str,
                ParamKind::PositionalOrKeyword,
                ParamDefault::Repr("'x'".to_owned()),
            ),
            spec(
                "count",
                CliAnnotation::Int,
                ParamKind::PositionalOrKeyword,
                ParamDefault::Required,
            ),
            spec(
                "args",
                CliAnnotation::Str,
                ParamKind::VarPositional,
                ParamDefault::Required,
            ),
            spec(
                "subject",
                CliAnnotation::Subject,
                ParamKind::PositionalOrKeyword,
                ParamDefault::Required,
            ),
            spec(
                "payload",
                CliAnnotation::Model("Widget".to_owned()),
                ParamKind::PositionalOrKeyword,
                ParamDefault::Repr("None".to_owned()),
            ),
            spec(
                "mode",
                CliAnnotation::Literal(literal_choices("Literal['tropical', 'sidereal']")),
                ParamKind::PositionalOrKeyword,
                ParamDefault::Repr("'tropical'".to_owned()),
            ),
            spec(
                "tags",
                CliAnnotation::Optional(Box::new(CliAnnotation::List(Box::new(
                    CliAnnotation::Str,
                )))),
                ParamKind::KeywordOnly,
                ParamDefault::Repr("None".to_owned()),
            ),
        ],
        &[
            spec(
                "extra",
                CliAnnotation::DictOf(Box::new(CliAnnotation::Str), Box::new(CliAnnotation::Int)),
                ParamKind::KeywordOnly,
                ParamDefault::Required,
            ),
            spec(
                "kwargs",
                CliAnnotation::Str,
                ParamKind::VarKeyword,
                ParamDefault::Required,
            ),
        ],
    );
    let expected = battery[0]["params"].as_array().expect("mixed params");
    assert_eq!(explained.len(), expected.len(), "mixed explain length");
    for (info, record) in explained.iter().zip(expected.iter()) {
        assert_eq!(info.name, record["name"].as_str().expect("name text"));
        assert_eq!(
            info.annotation,
            record["annotation"].as_str().expect("annotation text")
        );
        assert_eq!(
            info.class.as_str(),
            record["cli"].as_str().expect("cli text")
        );
        assert_eq!(
            info.default,
            record["default"].as_str().expect("default text")
        );
        let fields = info.ordered_fields();
        assert_eq!(
            fields.map(|(key, _)| key),
            ["name", "annotation", "cli", "default"],
            "explain key order"
        );
    }
    let overridden = explain(
        &[spec(
            "mode",
            CliAnnotation::Str,
            ParamKind::PositionalOrKeyword,
            ParamDefault::Repr("'a'".to_owned()),
        )],
        &[spec(
            "mode",
            CliAnnotation::Int,
            ParamKind::PositionalOrKeyword,
            ParamDefault::Repr("'b'".to_owned()),
        )],
    );
    let expected_override = battery[1]["params"].as_array().expect("override params");
    assert_eq!(overridden.len(), 1);
    assert_eq!(overridden[0].name, expected_override[0]["name"]);
    assert_eq!(overridden[0].annotation, expected_override[0]["annotation"]);
    assert_eq!(overridden[0].class.as_str(), expected_override[0]["cli"]);
    assert_eq!(overridden[0].default, expected_override[0]["default"]);
}

#[test]
fn parser_help_mechanics_match_pin() {
    let cases = reference();
    let parser = &cases["parser"];
    assert_eq!(
        summary_of_doc("First line summary.\n\nSecond paragraph."),
        parser["summary_with_doc"]
    );
    assert_eq!(summary_of_doc(""), parser["summary_no_doc"]);
    assert_eq!(
        command_usage("kerykeion demo", &[("pos", false), ("req", false)]),
        parser["usage"].as_str().expect("usage text")
    );
    assert_eq!(
        command_usage("kerykeion needs", &[("req", true)]),
        parser["usage_required_positional"]
            .as_str()
            .expect("usage text")
    );
    // Reference records also cover flag defaults, usage errors and group help.
    assert_eq!(parser["parse"]["flag"], true);
    assert_eq!(parser["missing_required"]["exit"], 2);
    assert_eq!(parser["group"]["help"], "Group help.");
    assert!(parser["opt_shape"]["names"].as_array().is_some());
}

/// Retain the existing stored input without calculating or printing a chart.
fn canonical_mutable_subject_document() -> Value {
    serde_json::from_str(include_str!(
        "../../../validation/references/reference-aspects/first_subject.json"
    ))
    .expect("the admitted stored subject is valid JSON")
}

/// Reuse the stored point fixture from serialization conformance without a calculation.
fn minimal_point_json() -> serde_json::Value {
    serde_json::json!({
        "name": "Sun",
        "quality": "Cardinal",
        "element": "Fire",
        "sign": "Ari",
        "sign_num": 0,
        "position": 12.5,
        "abs_pos": 12.5,
        "emoji": "\u{2648}",
        "point_type": "AstrologicalPoint",
    })
}

#[test]
fn canonical_point_model_collections_keep_list_and_mutable_set_contracts() {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    use kerykeion_core::foundation::error::ModelErrorLocation;

    let point = minimal_point_json();
    let raw = serde_json::json!([point.clone(), point.clone()]).to_string();
    let inner = Box::new(CliAnnotation::Model("KerykeionPointModel".into()));
    let reader = |_: &std::path::Path| -> std::io::Result<String> {
        panic!("inline point elements must not be read as file paths");
    };
    let list = coerce_value_with_reader(&CliAnnotation::List(inner.clone()), &raw, &reader)
        .expect("the existing point declaration admits the synthetic document");
    assert_eq!(
        list,
        CoercedValue::List(vec![
            CoercedValue::Json(point.clone()),
            CoercedValue::Json(point.clone()),
        ])
    );
    for (annotation, container) in [
        (CliAnnotation::List(inner.clone()), "list"),
        (CliAnnotation::Set(inner.clone()), "set"),
        (CliAnnotation::FrozenSet(inner.clone()), "frozenset"),
    ] {
        let empty = coerce_value_with_reader(&annotation, "[]", &reader)
            .expect("an empty collection has no point to validate or hash");
        assert!(matches!(
            empty,
            CoercedValue::List(items) | CoercedValue::Set(items) | CoercedValue::FrozenSet(items)
                if items.is_empty()
        ));
        if container == "list" {
            continue;
        }
        let outcome = coerce_value_with_reader(&annotation, &raw, &reader);
        assert!(matches!(
            &outcome,
            Err(KerykeionError::ModelValidationErrors { .. })
        ));
        let Err(KerykeionError::ModelValidationErrors { model, errors }) = outcome else {
            unreachable!("both mutable point inputs require structured hash failures");
        };
        assert_eq!(model, format!("{container}[KerykeionPointModel]"));
        assert_eq!(errors.len(), 2);
        for (index, error) in errors.iter().enumerate() {
            assert_eq!(error.location, vec![ModelErrorLocation::Index(index)]);
            assert_eq!(error.code, "set_item_not_hashable");
            assert_eq!(error.message, "Set items should be hashable");
            assert_eq!(error.input, point);
            assert_eq!(error.context, None);
            assert!(
                error
                    .ordered_input
                    .as_ref()
                    .is_some_and(|value| { value.value().is_ok_and(|input| input == point) })
            );
        }
    }
}

#[test]
fn canonical_aspect_model_file_reuses_typed_numeric_admission_and_speed_defaults() {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    use std::cell::Cell;

    // The existing shared numeric-field test supplies these same synthetic
    // operands; admission executes no aspect calculation or ephemeris provider.
    let document = serde_json::json!({
        "p1_name":"0.0", "p1_owner":"First", "p1_abs_pos":"0.0",
        "p2_name":"Moon", "p2_owner":"Second", "p2_abs_pos":"1.0",
        "aspect":"conjunction", "orbit":"0.0", "aspect_degrees":"9223372036854775807.0",
        "diff":"1.0", "p1":"-9223372036854775808", "p2":"9223372036854775807",
        "aspect_movement":"Static"
    });
    let typed: kerykeion_core::analysis::aspects::Aspect =
        kerykeion_core::foundation::model_validation::document::numeric_fields(&document)
            .expect("the existing Aspect reader admits these operands");
    assert_eq!(typed.p1_name, "0.0");
    assert_eq!(typed.aspect_degrees, i64::MAX);
    assert_eq!((typed.p1, typed.p2), (i64::MIN, i64::MAX));
    assert_eq!((typed.p1_speed, typed.p2_speed), (0.0, 0.0));
    assert_eq!(
        typed.aspect_movement,
        kerykeion_core::analysis::aspects::AspectMovement::Static
    );

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let reads = Cell::new(0);
    let reader = |selected: &std::path::Path| -> std::io::Result<String> {
        assert_eq!(selected, path);
        reads.set(reads.get() + 1);
        Ok(document.to_string())
    };
    let value = coerce_value_with_reader(
        &CliAnnotation::Model("AspectModel".into()),
        path.to_str().expect("the existing manifest path is UTF-8"),
        &reader,
    )
    .expect("nominal admission must reuse the existing Aspect reader");
    assert_eq!(reads.get(), 1);
    assert_eq!(
        value,
        CoercedValue::ModelDocument {
            model: "AspectModel".into(),
            json: document,
        }
    );
}

/// Exercise the real nominal-model file path using an existing file and owned JSON.
fn lunar_model_file_admission(document: &Value) -> Result<CoercedValue, KerykeionError> {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    use std::cell::Cell;

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let reads = Cell::new(0);
    let reader = |selected: &std::path::Path| -> std::io::Result<String> {
        assert_eq!(selected, path);
        reads.set(reads.get() + 1);
        Ok(document.to_string())
    };
    let outcome = coerce_value_with_reader(
        &CliAnnotation::Model("LunarPhaseModel".into()),
        path.to_str().expect("the existing manifest path is UTF-8"),
        &reader,
    );
    assert_eq!(reads.get(), 1);
    outcome
}

#[test]
fn canonical_aspect_model_collections_keep_list_and_mutable_set_contracts() {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    use kerykeion_core::foundation::error::ModelErrorLocation;

    // Reuse the synthetic default-speeds aspect from serialization conformance.
    let aspect = serde_json::json!({
        "p1_name":"Sun", "p1_owner":"A", "p1_abs_pos":10.0,
        "p2_name":"Moon", "p2_owner":"B", "p2_abs_pos":101.0,
        "aspect":"square", "orbit":1.0, "aspect_degrees":90, "diff":91.0,
        "p1":0, "p2":1, "aspect_movement":"Applying"
    });
    let raw = serde_json::json!([aspect.clone(), aspect.clone()]).to_string();
    let inner = Box::new(CliAnnotation::Model("AspectModel".into()));
    let reader = |_: &std::path::Path| -> std::io::Result<String> {
        panic!("inline aspects must not be read as file paths");
    };
    let list = coerce_value_with_reader(&CliAnnotation::List(inner.clone()), &raw, &reader)
        .expect("the canonical aspect reader admits the existing synthetic document");
    assert_eq!(
        list,
        CoercedValue::List(vec![
            CoercedValue::Json(aspect.clone()),
            CoercedValue::Json(aspect.clone()),
        ])
    );
    for (annotation, container) in [
        (CliAnnotation::List(inner.clone()), "list"),
        (CliAnnotation::Set(inner.clone()), "set"),
        (CliAnnotation::FrozenSet(inner), "frozenset"),
    ] {
        let empty = coerce_value_with_reader(&annotation, "[]", &reader)
            .expect("an empty collection has no aspect to validate or hash");
        assert!(matches!(
            empty,
            CoercedValue::List(items) | CoercedValue::Set(items) | CoercedValue::FrozenSet(items)
                if items.is_empty()
        ));
        if container == "list" {
            continue;
        }
        let outcome = coerce_value_with_reader(&annotation, &raw, &reader);
        assert!(matches!(
            &outcome,
            Err(KerykeionError::ModelValidationErrors { .. })
        ));
        let Err(KerykeionError::ModelValidationErrors { model, errors }) = outcome else {
            unreachable!("the nominal mutable model requires structured hash errors");
        };
        assert_eq!(model, format!("{container}[AspectModel]"));
        assert_eq!(errors.len(), 2);
        for (index, error) in errors.iter().enumerate() {
            assert_eq!(error.location, vec![ModelErrorLocation::Index(index)]);
            assert_eq!(error.code, "set_item_not_hashable");
            assert_eq!(error.message, "Set items should be hashable");
            assert_eq!(error.input, aspect);
            assert_eq!(error.context, None);
            assert!(
                error
                    .ordered_input
                    .as_ref()
                    .is_some_and(|value| { value.value().is_ok_and(|input| input == aspect) })
            );
        }
    }
}

/// Reuse the stored elemental/modal inputs from chart-data conformance.
/// These are caller metadata, not a request to recalculate percentages.
fn canonical_distribution_documents() -> [(&'static str, Value, &'static [&'static str]); 2] {
    [
        (
            "ElementDistributionModel",
            serde_json::json!({"fire":25.0, "earth":3.0, "air":2.0, "water":1.0,
                "fire_percentage":10, "earth_percentage":20,
                "air_percentage":30, "water_percentage":40}),
            &[
                "fire",
                "earth",
                "air",
                "water",
                "fire_percentage",
                "earth_percentage",
                "air_percentage",
                "water_percentage",
            ],
        ),
        (
            "QualityDistributionModel",
            serde_json::json!({"cardinal":1.5, "fixed":2.5, "mutable":3.5,
                "cardinal_percentage":10, "fixed_percentage":20, "mutable_percentage":70}),
            &[
                "cardinal",
                "fixed",
                "mutable",
                "cardinal_percentage",
                "fixed_percentage",
                "mutable_percentage",
            ],
        ),
    ]
}

/// Exercise the actual file leg while supplying owned JSON through its reader seam.
fn coerce_distribution_model_file(
    model: &str,
    document: &Value,
) -> Result<CoercedValue, KerykeionError> {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    use std::cell::Cell;

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let reads = Cell::new(0);
    let reader = |selected: &std::path::Path| -> std::io::Result<String> {
        assert_eq!(selected, path);
        reads.set(reads.get() + 1);
        Ok(document.to_string())
    };
    let outcome = coerce_value_with_reader(
        &CliAnnotation::Model(model.into()),
        path.to_str().expect("the existing manifest path is UTF-8"),
        &reader,
    );
    assert_eq!(reads.get(), 1);
    outcome
}

#[test]
fn canonical_distribution_model_collections_preserve_mutability_and_raw_values() {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    use kerykeion_core::foundation::error::ModelErrorLocation;

    let reader = |_: &std::path::Path| -> std::io::Result<String> {
        panic!("inline distribution elements must not be read as file paths");
    };
    for (name, document, _) in canonical_distribution_documents() {
        let raw = serde_json::json!([document.clone(), document.clone()]).to_string();
        let inner = Box::new(CliAnnotation::Model(name.into()));
        let list = coerce_value_with_reader(&CliAnnotation::List(inner.clone()), &raw, &reader)
            .expect("declared distribution fields admit the stored metadata");
        assert_eq!(
            list,
            CoercedValue::List(vec![
                CoercedValue::RawModelDocument {
                    model: name.into(),
                    json: kerykeion_core::foundation::json::Value::from_value(document.clone())
                },
                CoercedValue::RawModelDocument {
                    model: name.into(),
                    json: kerykeion_core::foundation::json::Value::from_value(document.clone())
                }
            ])
        );
        for (annotation, container) in [
            (CliAnnotation::List(inner.clone()), "list"),
            (CliAnnotation::Set(inner.clone()), "set"),
            (CliAnnotation::FrozenSet(inner.clone()), "frozenset"),
        ] {
            let empty = coerce_value_with_reader(&annotation, "[]", &reader)
                .expect("an empty collection contains no model to hash");
            assert!(matches!(empty,
                CoercedValue::List(items) | CoercedValue::Set(items) | CoercedValue::FrozenSet(items)
                    if items.is_empty()
            ));
            if container == "list" {
                continue;
            }
            let outcome = coerce_value_with_reader(&annotation, &raw, &reader);
            assert!(matches!(
                &outcome,
                Err(KerykeionError::ModelValidationRawErrors { .. })
            ));
            let Err(KerykeionError::ModelValidationRawErrors { model, errors }) = outcome else {
                unreachable!("the two mutable models retain per-item hash errors");
            };
            assert_eq!(model, format!("{container}[{name}]"));
            assert_eq!(errors.len(), 2);
            for (index, error) in errors.iter().enumerate() {
                assert_eq!(error.location, vec![ModelErrorLocation::Index(index)]);
                assert_eq!(error.code, "set_item_not_hashable");
                assert_eq!(error.message, "Set items should be hashable");
                assert_eq!(
                    error.input,
                    kerykeion_core::foundation::json::Value::from_value(document.clone())
                );
                assert_eq!(error.context, None);
                assert!(
                    error.ordered_input.as_ref().is_some_and(|value| {
                        value.value().is_ok_and(|input| input == document)
                    })
                );
            }
        }
    }
}

/// Reuse the existing shared numeric-field midpoint fixture without calculation.
fn nominal_midpoint_input() -> Value {
    serde_json::json!({
        "point_a":"0.0", "point_b":"Moon", "point_a_abs_pos":"0.0",
        "point_b_abs_pos":"20.0", "midpoint_abs_pos":"10.0", "midpoint_sign":"Ari",
        "midpoint_position":"10.0", "midpoint_modulus_90":"10.0",
        "aspects_to_midpoint":[{"point_name":"1.0", "point_abs_pos":"12.0",
            "aspect":"conjunction", "aspect_degrees":0, "orb":"2.0"}]
    })
}

/// Retain the stored-house fixture's plain labels and unbounded signed metadata.
fn nominal_placement_input() -> Value {
    serde_json::json!({
        "point_name":"00031", "point_degree":"1_2.5", "point_sign":"00022",
        "point_owner_name":"Owned first", "point_owner_house_number":"-1.0",
        "point_owner_house_name":"owned house", "projected_house_number":"3_00",
        "projected_house_name":"owned target", "projected_house_owner_name":"Owned second"
    })
}

/// Exercise the nominal JSON-file route through an existing path and owned reader.
fn nominal_midpoint_placement_file(
    model: &str,
    document: &Value,
) -> Result<CoercedValue, KerykeionError> {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    use std::cell::Cell;
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let reads = Cell::new(0);
    let reader = |selected: &std::path::Path| -> std::io::Result<String> {
        assert_eq!(selected, path);
        reads.set(reads.get() + 1);
        Ok(document.to_string())
    };
    let outcome = coerce_value_with_reader(
        &CliAnnotation::Model(model.into()),
        path.to_str().expect("the existing manifest path is UTF-8"),
        &reader,
    );
    assert_eq!(reads.get(), 1);
    outcome
}

#[test]
fn canonical_midpoint_and_placement_keep_typed_success_and_mutable_set_contracts() {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    use kerykeion_core::foundation::error::ModelErrorLocation;
    let midpoint = nominal_midpoint_input();
    let typed: kerykeion_core::analysis::midpoints::Midpoint =
        kerykeion_core::foundation::model_validation::document::numeric_fields(&midpoint)
            .expect("existing midpoint reader");
    assert_eq!(typed.point_a, "0.0");
    assert_eq!(typed.aspects_to_midpoint[0].point_name, "1.0");
    assert_eq!(typed.aspects_to_midpoint[0].orb, 2.0);
    let mut legacy = midpoint.clone();
    legacy
        .as_object_mut()
        .unwrap()
        .remove("aspects_to_midpoint");
    let typed: kerykeion_core::analysis::midpoints::Midpoint =
        kerykeion_core::foundation::model_validation::document::numeric_fields(&legacy)
            .expect("default-empty aspects");
    assert!(typed.aspects_to_midpoint.is_empty());
    let placement = nominal_placement_input();
    let typed: kerykeion_core::analysis::house_comparison::PointInHouse =
        kerykeion_core::foundation::model_validation::document::numeric_fields(&placement)
            .expect("existing placement reader");
    assert_eq!(typed.point_sign, "00022");
    assert_eq!(typed.point_owner_house_number, Some(-1));
    assert_eq!(typed.projected_house_number, 300);
    let mut optional = placement.clone();
    optional
        .as_object_mut()
        .unwrap()
        .remove("point_owner_house_number");
    optional
        .as_object_mut()
        .unwrap()
        .remove("point_owner_house_name");
    let typed: kerykeion_core::analysis::house_comparison::PointInHouse =
        kerykeion_core::foundation::model_validation::document::numeric_fields(&optional)
            .expect("optional owner metadata");
    assert_eq!(typed.point_owner_house_number, None);
    assert_eq!(typed.point_owner_house_name, None);

    let reader = |_: &std::path::Path| -> std::io::Result<String> {
        panic!("inline model documents must not acquire a file");
    };
    let mut set_outcomes = Vec::new();
    for (model, document) in [
        ("MidpointModel", midpoint),
        ("PointInHouseModel", placement),
    ] {
        assert_eq!(
            nominal_midpoint_placement_file(model, &document).expect("valid nominal document"),
            CoercedValue::ModelDocument {
                model: model.into(),
                json: document.clone()
            }
        );
        let inner = Box::new(CliAnnotation::Model(model.into()));
        let raw = serde_json::json!([document.clone(), document.clone()]).to_string();
        assert_eq!(
            coerce_value_with_reader(&CliAnnotation::List(inner.clone()), &raw, &reader)
                .expect("valid list"),
            CoercedValue::List(vec![
                CoercedValue::Json(document.clone()),
                CoercedValue::Json(document.clone())
            ])
        );
        for (annotation, container) in [
            (CliAnnotation::Set(inner.clone()), "set"),
            (CliAnnotation::FrozenSet(inner.clone()), "frozenset"),
        ] {
            set_outcomes.push((
                model,
                container,
                document.clone(),
                coerce_value_with_reader(&annotation, &raw, &reader),
            ));
        }
    }
    for (expected_model, container, document, outcome) in set_outcomes {
        assert!(matches!(
            &outcome,
            Err(KerykeionError::ModelValidationErrors { .. })
        ));
        let Err(KerykeionError::ModelValidationErrors { model, errors }) = outcome else {
            unreachable!("canonical mutable models require structured hash errors");
        };
        assert_eq!(model, format!("{container}[{expected_model}]"));
        assert_eq!(errors.len(), 2);
        for (index, error) in errors.iter().enumerate() {
            assert_eq!(error.location, vec![ModelErrorLocation::Index(index)]);
            assert_eq!(error.code, "set_item_not_hashable");
            assert_eq!(error.message, "Set items should be hashable");
            assert_eq!(error.input, document);
            assert_eq!(error.context, None);
            assert!(
                error
                    .ordered_input
                    .as_ref()
                    .is_some_and(|value| { value.value().is_ok_and(|input| input == document) })
            );
        }
    }
}

/// Reuse the existing profection default-ring input without calculating a year.
fn canonical_profection_year_document() -> Value {
    serde_json::json!({
        "age": 0, "house": 1, "sign": "Ari", "lord": "Mars",
        "year_start": "2000-01-01", "year_end": "2001-01-01",
    })
}

/// Reuse the minimal stored default-ring documents from the technique tests.
fn canonical_timing_model_documents() -> [(&'static str, Value); 2] {
    [
        ("FirdariaModel", serde_json::json!({"is_diurnal": true})),
        (
            "ProfectionsModel",
            serde_json::json!({"current": canonical_profection_year_document()}),
        ),
    ]
}

/// Retain the old small-input assertions under the stored report raw carriers.
/// Every input in these controls fits ordinary JSON; projection is checked and
/// keeps locations, codes, context and the original ordered input unchanged.
fn timing_validation_outcome(
    name: &str,
    outcome: Result<CoercedValue, KerykeionError>,
) -> Result<CoercedValue, KerykeionError> {
    if !matches!(
        name,
        "FirdariaModel"
            | "ProfectionsModel"
            | "ZodiacalReleasingModel"
            | "HoraryIndicatorsModel"
            | "DominantsModel"
            | "MoonPhaseOverviewModel"
    ) {
        return outcome;
    }
    outcome.map_err(|error| {
        let KerykeionError::ModelValidationRawErrors { model, errors } = error else {
            panic!("the selected stored report declaration requires lossless diagnostics");
        };
        KerykeionError::ModelValidationErrors {
            model,
            errors: errors
                .into_iter()
                .map(|error| kerykeion_core::foundation::error::ModelFieldError {
                    location: error.location,
                    code: error.code,
                    message: error.message,
                    input: error
                        .input
                        .value()
                        .expect("the original small input is representable"),
                    ordered_input: error.ordered_input,
                    context: error.context,
                })
                .collect(),
        }
    })
}

/// Expect original file JSON under the selected declaration's actual carrier.
fn timing_file_value(name: &str, document: Value) -> CoercedValue {
    if matches!(
        name,
        "FirdariaModel"
            | "ProfectionsModel"
            | "ZodiacalReleasingModel"
            | "HoraryIndicatorsModel"
            | "DominantsModel"
            | "MoonPhaseOverviewModel"
    ) {
        CoercedValue::RawModelDocument {
            model: name.into(),
            json: kerykeion_core::foundation::json::Value::from_value(document),
        }
    } else {
        CoercedValue::ModelDocument {
            model: name.into(),
            json: document,
        }
    }
}

/// Expect original list-item JSON without changing mutable-model semantics.
fn timing_list_value(name: &str, document: Value) -> CoercedValue {
    if matches!(
        name,
        "FirdariaModel"
            | "ProfectionsModel"
            | "ZodiacalReleasingModel"
            | "HoraryIndicatorsModel"
            | "DominantsModel"
            | "MoonPhaseOverviewModel"
    ) {
        timing_file_value(name, document)
    } else {
        CoercedValue::Json(document)
    }
}

#[test]
fn canonical_timing_model_collections_keep_list_and_mutable_set_contracts() {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    use kerykeion_core::foundation::error::ModelErrorLocation;

    let reader = |_: &std::path::Path| -> std::io::Result<String> {
        panic!("inline timing model values are not file paths");
    };
    for (name, document) in canonical_timing_model_documents() {
        let raw = serde_json::json!([document.clone(), document.clone()]).to_string();
        let inner = Box::new(CliAnnotation::Model(name.into()));
        let list = coerce_value_with_reader(&CliAnnotation::List(inner.clone()), &raw, &reader)
            .expect("both stored model documents validate");
        assert_eq!(
            list,
            CoercedValue::List(vec![
                timing_list_value(name, document.clone()),
                timing_list_value(name, document.clone())
            ])
        );
        for (annotation, container) in [
            (CliAnnotation::List(inner.clone()), "list"),
            (CliAnnotation::Set(inner.clone()), "set"),
            (CliAnnotation::FrozenSet(inner.clone()), "frozenset"),
        ] {
            let empty = coerce_value_with_reader(&annotation, "[]", &reader)
                .expect("empty collections contain no model to hash");
            assert!(matches!(empty,
                CoercedValue::List(items) | CoercedValue::Set(items) | CoercedValue::FrozenSet(items)
                    if items.is_empty()
            ));
            if container == "list" {
                continue;
            }
            let outcome = timing_validation_outcome(
                name,
                coerce_value_with_reader(&annotation, &raw, &reader),
            );
            assert!(matches!(
                &outcome,
                Err(KerykeionError::ModelValidationErrors { .. })
            ));
            let Err(KerykeionError::ModelValidationErrors { model, errors }) = outcome else {
                unreachable!("canonical mutable models are not hashable set members");
            };
            assert_eq!(model, format!("{container}[{name}]"));
            assert_eq!(errors.len(), 2);
            for (index, error) in errors.iter().enumerate() {
                assert_eq!(error.location, vec![ModelErrorLocation::Index(index)]);
                assert_eq!(error.code, "set_item_not_hashable");
                assert_eq!(error.message, "Set items should be hashable");
                assert_eq!(error.input, document);
                assert_eq!(error.context, None);
                assert!(
                    error
                        .ordered_input
                        .as_ref()
                        .is_some_and(|value| value.value().is_ok_and(|input| input == document))
                );
            }
        }
    }
}

/// Use the actual nominal file-admission path with one synthetic document read.
fn solar_horary_file_admission(
    model: &str,
    document: &Value,
) -> Result<CoercedValue, KerykeionError> {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    use std::cell::Cell;

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let reads = Cell::new(0);
    let reader = |selected: &std::path::Path| -> std::io::Result<String> {
        assert_eq!(selected, path);
        reads.set(reads.get() + 1);
        Ok(document.to_string())
    };
    let result = coerce_value_with_reader(
        &CliAnnotation::Model(model.into()),
        path.to_str().expect("the existing manifest path is UTF-8"),
        &reader,
    );
    assert_eq!(reads.get(), 1);
    result
}

#[test]
fn canonical_solar_horary_models_reuse_typed_defaults_and_preserve_raw_json() {
    for (model, input) in [
        ("SolarPhaseThresholdsModel", serde_json::json!({})),
        (
            "SolarPhaseThresholdsModel",
            serde_json::json!({"cazimi_deg": "1.0", "combust_deg": 2, "under_beams_deg": "3"}),
        ),
        (
            "HoraryIndicatorsModel",
            serde_json::json!({"querent": {"house": "-7.0"}, "quesited": {"house": 7}}),
        ),
    ] {
        let outcome = solar_horary_file_admission(model, &input)
            .expect("the existing typed declarations admit the synthetic metadata");
        assert_eq!(outcome, timing_file_value(model, input));
    }
}

/// Reuse the manual transit aspect and caller-ordered date labels from call_bare.
fn nominal_transit_inputs() -> Vec<(&'static str, Value)> {
    let aspect = serde_json::json!({
        "p1_name":"Mars", "p1_owner":"Moving", "p1_abs_pos":"1.0",
        "p2_name":"Moon", "p2_owner":"Natal", "p2_abs_pos":"2.0",
        "aspect":"square", "orbit":"1.25", "aspect_degrees":"90",
        "diff":"89.0", "p1":"4", "p2":"1", "p1_speed":true,
        "p2_speed":false, "aspect_movement":"Applying"
    });
    vec![
        (
            "TransitMomentModel",
            serde_json::json!({"date":"owned date", "aspects":[aspect.clone()]}),
        ),
        (
            "TransitsTimeRangeModel",
            serde_json::json!({
                "transits":[{"date":"second", "aspects":[]}, {"date":"first", "aspects":[aspect]}],
                "dates":["last label", "first label"]
            }),
        ),
    ]
}

#[test]
fn canonical_transit_model_success_keeps_raw_dates_nulls_and_mutable_sets() {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    use kerykeion_core::foundation::error::ModelErrorLocation;
    let inputs = nominal_transit_inputs();
    let typed: kerykeion_core::techniques::transits::TransitMoment =
        kerykeion_core::foundation::model_validation::document::numeric_fields(&inputs[0].1)
            .expect("existing snapshot reader");
    assert_eq!(typed.date, "owned date");
    assert_eq!(typed.aspects[0].orbit, 1.25);
    assert_eq!(
        (typed.aspects[0].p1_speed, typed.aspects[0].p2_speed),
        (1.0, 0.0)
    );
    assert_eq!(typed.subject, None);
    let typed: kerykeion_core::techniques::transits::TransitsRange =
        kerykeion_core::foundation::model_validation::document::numeric_fields(&inputs[1].1)
            .expect("existing range reader");
    assert_eq!(
        typed
            .transits
            .iter()
            .map(|moment| moment.date.as_str())
            .collect::<Vec<_>>(),
        ["second", "first"]
    );
    assert_eq!(
        typed.dates,
        Some(vec!["last label".to_owned(), "first label".to_owned()])
    );
    assert_eq!(typed.subject, None);
    let reader = |_: &std::path::Path| -> std::io::Result<String> {
        panic!("inline transit documents must not acquire a file");
    };
    let mut set_outcomes = Vec::new();
    for (model, document) in inputs {
        for explicit_nulls in [false, true] {
            let mut input = document.clone();
            if explicit_nulls {
                input["subject"] = Value::Null;
                if model == "TransitsTimeRangeModel" {
                    input["dates"] = Value::Null;
                }
            }
            assert_eq!(
                nominal_midpoint_placement_file(model, &input).expect("valid stored transit"),
                CoercedValue::ModelDocument {
                    model: model.into(),
                    json: input
                }
            );
        }
        let inner = Box::new(CliAnnotation::Model(model.into()));
        let raw = serde_json::json!([document.clone(), document.clone()]).to_string();
        assert_eq!(
            coerce_value_with_reader(&CliAnnotation::List(inner.clone()), &raw, &reader)
                .expect("valid list"),
            CoercedValue::List(vec![
                CoercedValue::Json(document.clone()),
                CoercedValue::Json(document.clone())
            ])
        );
        for (annotation, container) in [
            (CliAnnotation::Set(inner.clone()), "set"),
            (CliAnnotation::FrozenSet(inner), "frozenset"),
        ] {
            set_outcomes.push((
                model,
                container,
                document.clone(),
                coerce_value_with_reader(&annotation, &raw, &reader),
            ));
        }
    }
    for (expected_model, container, document, outcome) in set_outcomes {
        assert!(matches!(
            &outcome,
            Err(KerykeionError::ModelValidationErrors { .. })
        ));
        let Err(KerykeionError::ModelValidationErrors { model, errors }) = outcome else {
            unreachable!("canonical mutable transit models require hash errors");
        };
        assert_eq!(model, format!("{container}[{expected_model}]"));
        assert_eq!(errors.len(), 2);
        for (index, error) in errors.iter().enumerate() {
            assert_eq!(error.location, vec![ModelErrorLocation::Index(index)]);
            assert_eq!(error.code, "set_item_not_hashable");
            assert_eq!(error.message, "Set items should be hashable");
            assert_eq!(error.input, document);
            assert_eq!(error.context, None);
            assert!(
                error
                    .ordered_input
                    .as_ref()
                    .is_some_and(|value| { value.value().is_ok_and(|input| input == document) })
            );
        }
    }
}

/// Retain the existing stored placement fixture in each required overlay ring.
fn nominal_house_comparison_input() -> Value {
    serde_json::json!({
        "first_subject_name":"Owned first", "second_subject_name":"Owned second",
        "first_points_in_second_houses":[nominal_placement_input()],
        "second_points_in_first_houses":[nominal_placement_input()]
    })
}

/// Stored solar-arc labels and scalars need not be recalculated or normalized.
fn nominal_solar_arc_input() -> Value {
    serde_json::json!({
        "natal_name":"Owned natal", "target_iso_utc_datetime":"owned target label",
        "solar_arc":"1_2.5",
        "directed_points":[{"name":"owned point", "natal_abs_pos":"0.0",
            "directed_abs_pos":"12.5", "natal_sign":"owned natal sign",
            "directed_sign":"owned directed sign", "directed_position":"12.5",
            "sign_changed":"false"}],
        "directed_to_natal_aspects":[{"directed_point":"owned directed",
            "natal_point":"owned receiving", "directed_abs_pos":"12.5",
            "natal_abs_pos":"0.0", "aspect":"owned aspect", "aspect_degrees":"0",
            "orb":"12.5"}]
    })
}

#[test]
fn canonical_house_solar_arc_collections_keep_list_and_mutable_set_contracts() {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    use kerykeion_core::foundation::error::ModelErrorLocation;
    let reader = |_: &std::path::Path| -> std::io::Result<String> {
        panic!("inline stored result elements are not file paths");
    };
    for (name, document) in [
        ("HouseComparisonModel", nominal_house_comparison_input()),
        ("SolarArcSubjectModel", nominal_solar_arc_input()),
    ] {
        let raw = serde_json::json!([document.clone(), document.clone()]).to_string();
        let inner = Box::new(CliAnnotation::Model(name.into()));
        let list = coerce_value_with_reader(&CliAnnotation::List(inner.clone()), &raw, &reader)
            .expect("the two stored metadata documents validate");
        assert_eq!(
            list,
            CoercedValue::List(vec![
                CoercedValue::Json(document.clone()),
                CoercedValue::Json(document.clone())
            ])
        );
        for (annotation, container) in [
            (CliAnnotation::List(inner.clone()), "list"),
            (CliAnnotation::Set(inner.clone()), "set"),
            (CliAnnotation::FrozenSet(inner.clone()), "frozenset"),
        ] {
            let empty = coerce_value_with_reader(&annotation, "[]", &reader)
                .expect("an empty collection contains no model to hash");
            assert!(matches!(empty,
                CoercedValue::List(items) | CoercedValue::Set(items) | CoercedValue::FrozenSet(items)
                    if items.is_empty()
            ));
            if container == "list" {
                continue;
            }
            let outcome = coerce_value_with_reader(&annotation, &raw, &reader);
            assert!(matches!(
                &outcome,
                Err(KerykeionError::ModelValidationErrors { .. })
            ));
            let Err(KerykeionError::ModelValidationErrors { model, errors }) = outcome else {
                unreachable!("each canonical mutable model retains its hash error");
            };
            assert_eq!(model, format!("{container}[{name}]"));
            assert_eq!(errors.len(), 2);
            for (index, error) in errors.iter().enumerate() {
                assert_eq!(error.location, vec![ModelErrorLocation::Index(index)]);
                assert_eq!(error.code, "set_item_not_hashable");
                assert_eq!(error.message, "Set items should be hashable");
                assert_eq!(error.input, document);
                assert_eq!(error.context, None);
                assert!(
                    error
                        .ordered_input
                        .as_ref()
                        .is_some_and(|value| value.value().is_ok_and(|input| input == document))
                );
            }
        }
    }
}

#[test]
fn canonical_dominants_and_receptions_keep_existing_typed_metadata_and_raw_storage() {
    for (model, input) in [
        (
            "DominantsModel",
            serde_json::json!({"strategy_name": "custom"}),
        ),
        ("MutualReceptionsModel", serde_json::json!({})),
        (
            "DominantsModel",
            serde_json::json!({
                "strategy_name": "custom", "method": "modern",
                "planets": [{"name": "Synthetic", "score": "-2.5", "percentage": true, "rank": "-7.0", "is_dominant": "on"}],
                "dominant_planet": "CallerChoice", "dominant_sign": "Ari", "dominant_element": "Air", "dominant_quality": "Fixed", "dominant_house": "Twelfth_House",
                "score_breakdown": [{"category": "synthetic", "target": "caller", "rule": "custom", "points": "-1.5", "detail": null}],
            }),
        ),
        (
            "MutualReceptionsModel",
            serde_json::json!({"receptions": [
                {"first_planet": "Sun", "second_planet": "Moon", "reception_type": "domicile"},
                {"first_planet": "Sun", "second_planet": "Moon", "reception_type": "domicile"},
            ]}),
        ),
    ] {
        let result = solar_horary_file_admission(model, &input)
            .expect("the existing typed reader admits stored metadata without calculating it");
        assert_eq!(result, timing_file_value(model, input));
    }
}

#[test]
fn canonical_dominants_and_receptions_collections_keep_plain_titles_and_hash_errors() {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    use kerykeion_core::foundation::error::ModelErrorLocation;
    let reader = |_: &std::path::Path| -> std::io::Result<String> {
        panic!("inline model metadata does not acquire a file")
    };
    for (model, input) in [
        (
            "DominantsModel",
            serde_json::json!({"strategy_name": "custom"}),
        ),
        ("MutualReceptionsModel", serde_json::json!({})),
    ] {
        let raw = serde_json::json!([input.clone(), input.clone()]).to_string();
        let inner = Box::new(CliAnnotation::Model(model.into()));
        let result = coerce_value_with_reader(&CliAnnotation::List(inner.clone()), &raw, &reader)
            .expect("a list retains valid original metadata without hashing");
        assert_eq!(
            result,
            CoercedValue::List(vec![
                timing_list_value(model, input.clone()),
                timing_list_value(model, input.clone())
            ])
        );
        for (annotation, container) in [
            (CliAnnotation::Set(inner.clone()), "set"),
            (CliAnnotation::FrozenSet(inner.clone()), "frozenset"),
        ] {
            let empty = coerce_value_with_reader(&annotation, "[]", &reader)
                .expect("an empty collection has no model to hash");
            assert!(
                matches!(empty, CoercedValue::Set(items) | CoercedValue::FrozenSet(items) if items.is_empty())
            );
            let outcome = timing_validation_outcome(
                model,
                coerce_value_with_reader(&annotation, &raw, &reader),
            );
            assert!(matches!(
                &outcome,
                Err(KerykeionError::ModelValidationErrors { .. })
            ));
            let Err(KerykeionError::ModelValidationErrors {
                model: title,
                errors,
            }) = outcome
            else {
                unreachable!()
            };
            assert_eq!(title, format!("{container}[{model}]"));
            assert_eq!(errors.len(), 2);
            for (index, error) in errors.iter().enumerate() {
                assert_eq!(error.location, vec![ModelErrorLocation::Index(index)]);
                assert_eq!(error.code, "set_item_not_hashable");
                assert_eq!(error.message, "Set items should be hashable");
                assert_eq!(error.input, input);
                assert_eq!(error.context, None);
            }
        }
    }
}

/// Reuse the existing minimal stored-period/default-ring input, without a search.
fn nominal_zodiacal_period_input() -> Value {
    serde_json::json!({"sign":"Ari", "level":1, "start":"2024-01-01",
        "end":"2025-01-01", "years":25.0})
}

/// Reuse the existing stored release with both default-empty rings omitted.
fn nominal_zodiacal_release_input() -> Value {
    serde_json::json!({"lot":"fortune", "lot_sign":"Leo", "lot_degree":120.0})
}

#[test]
fn canonical_zodiacal_model_collections_keep_list_and_mutable_set_contracts() {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    use kerykeion_core::foundation::error::ModelErrorLocation;
    let document = nominal_zodiacal_release_input();
    let raw = serde_json::json!([document.clone(), document.clone()]).to_string();
    let inner = Box::new(CliAnnotation::Model("ZodiacalReleasingModel".into()));
    let reader = |_: &std::path::Path| -> std::io::Result<String> {
        panic!("inline releasing-model elements are not file paths");
    };
    let list = coerce_value_with_reader(&CliAnnotation::List(inner.clone()), &raw, &reader)
        .expect("the two stored result documents validate");
    assert_eq!(
        list,
        CoercedValue::List(vec![
            timing_list_value("ZodiacalReleasingModel", document.clone()),
            timing_list_value("ZodiacalReleasingModel", document.clone())
        ])
    );
    for (annotation, container) in [
        (CliAnnotation::List(inner.clone()), "list"),
        (CliAnnotation::Set(inner.clone()), "set"),
        (CliAnnotation::FrozenSet(inner.clone()), "frozenset"),
    ] {
        let empty = coerce_value_with_reader(&annotation, "[]", &reader)
            .expect("an empty collection contains no model to hash");
        assert!(matches!(empty,
            CoercedValue::List(items) | CoercedValue::Set(items) | CoercedValue::FrozenSet(items)
                if items.is_empty()
        ));
        if container == "list" {
            continue;
        }
        let outcome = timing_validation_outcome(
            "ZodiacalReleasingModel",
            coerce_value_with_reader(&annotation, &raw, &reader),
        );
        assert!(matches!(
            &outcome,
            Err(KerykeionError::ModelValidationErrors { .. })
        ));
        let Err(KerykeionError::ModelValidationErrors { model, errors }) = outcome else {
            unreachable!("canonical mutable models retain their per-item hash errors");
        };
        assert_eq!(model, format!("{container}[ZodiacalReleasingModel]"));
        assert_eq!(errors.len(), 2);
        for (index, error) in errors.iter().enumerate() {
            assert_eq!(error.location, vec![ModelErrorLocation::Index(index)]);
            assert_eq!(error.code, "set_item_not_hashable");
            assert_eq!(error.message, "Set items should be hashable");
            assert_eq!(error.input, document);
            assert_eq!(error.context, None);
            assert!(
                error
                    .ordered_input
                    .as_ref()
                    .is_some_and(|value| value.value().is_ok_and(|input| input == document))
            );
        }
    }
}

// Required declaration order is independent of the stored map key order.
const SETTINGS_REQUIRED_LANGUAGE_FIELDS: &[&str] = &[
    "info",
    "cusp",
    "longitude",
    "latitude",
    "north",
    "east",
    "south",
    "west",
    "fire",
    "earth",
    "air",
    "water",
    "and_word",
    "transits",
    "type",
    "couple_aspects",
    "synastry_aspects",
    "transit_aspects",
    "planets_and_house",
    "transit_name",
    "lunar_phase",
    "lunation_day",
    "day",
    "celestial_points",
    "composite_chart",
    "midpoints",
    "north_letter",
    "east_letter",
    "south_letter",
    "west_letter",
    "tropical",
    "sidereal",
    "zodiac",
    "ayanamsa",
    "apparent_geocentric",
    "heliocentric",
    "topocentric",
    "true_geocentric",
    "new_moon",
    "waxing_crescent",
    "first_quarter",
    "waxing_gibbous",
    "full_moon",
    "waning_gibbous",
    "last_quarter",
    "waning_crescent",
    "houses",
    "domification",
    "houses_system_A",
    "houses_system_B",
    "houses_system_C",
    "houses_system_D",
    "houses_system_F",
    "houses_system_H",
    "houses_system_I",
    "houses_system_i",
    "houses_system_K",
    "houses_system_L",
    "houses_system_M",
    "houses_system_N",
    "houses_system_O",
    "houses_system_P",
    "houses_system_Q",
    "houses_system_R",
    "houses_system_S",
    "houses_system_T",
    "houses_system_U",
    "houses_system_V",
    "houses_system_W",
    "houses_system_X",
    "houses_system_Y",
    "Natal",
    "Synastry",
    "Transit",
    "Composite",
    "Return",
    "return_aspects",
    "solar_return",
    "lunar_return",
    "inner_wheel",
    "outer_wheel",
    "house_position_comparison",
    "return_point",
    "natal",
    "perspective_type",
    "location",
    "day_of_week",
    "elements",
    "qualities",
    "cardinal",
    "fixed",
    "mutable",
    "birth_chart",
    "chart_info_natal_label",
    "chart_info_transit_label",
];
const SETTINGS_REQUIRED_POINT_FIELDS: &[&str] = &[
    "Sun",
    "Moon",
    "Mercury",
    "Venus",
    "Mars",
    "Jupiter",
    "Saturn",
    "Uranus",
    "Neptune",
    "Pluto",
    "True_North_Lunar_Node",
    "Mean_North_Lunar_Node",
    "Chiron",
    "Ascendant",
    "Descendant",
    "Medium_Coeli",
    "Imum_Coeli",
    "Mean_Lilith",
    "True_South_Lunar_Node",
    "Mean_South_Lunar_Node",
    "True_Lilith",
    "Earth",
    "Pholus",
    "Ceres",
    "Pallas",
    "Juno",
    "Vesta",
    "Eris",
    "Sedna",
    "Haumea",
    "Makemake",
    "Ixion",
    "Orcus",
    "Quaoar",
    "Regulus",
    "Spica",
    "Pars_Fortunae",
    "Pars_Spiritus",
    "Pars_Amoris",
    "Pars_Fidei",
    "Vertex",
    "Anti_Vertex",
];

/// A required-only owned language pack; omitted labels remain decoder defaults.
fn settings_required_language() -> Value {
    let mut language = serde_json::Map::new();
    for name in SETTINGS_REQUIRED_LANGUAGE_FIELDS {
        language.insert((*name).into(), Value::String(format!("caller-{name}")));
    }
    let mut points = serde_json::Map::new();
    for name in SETTINGS_REQUIRED_POINT_FIELDS {
        points.insert((*name).into(), Value::String(format!("point-{name}")));
    }
    language.insert("celestial_points".into(), Value::Object(points));
    Value::Object(language)
}

/// Retain the complete manual declaration fixture already consumed by call_bare.
fn nominal_moon_overview_document() -> Value {
    serde_json::json!({
        "timestamp":123, "datestamp":"owned label",
        "sun":{
            "sunrise":"2025-01-01T06:00:00+01:00",
            "sunset":"2025-01-01T18:00:00+01:00",
            "solar_noon":"2025-01-01T12:00:00+01:00", "day_length":43200,
            "position":{"altitude":12.5,"azimuth":180.0,"distance":1.25},
            "next_solar_eclipse":{"timestamp":-2,"datestamp":"0.0","type":"owned","visibility_regions":"1.0"}
        },
        "moon":{
            "phase":0.25,"phase_name":"First Quarter","major_phase":"New Moon","stage":"waxing",
            "illumination":"0.0","age_days":-2,"age_days_precise":1.25,"lunar_cycle":"1.0","emoji":"🌒",
            "zodiac":{"sun_sign":"Ari","moon_sign":"Tau"},
            "moonrise":"owned moonrise","moonrise_timestamp":-3,
            "moonset":"owned moonset","moonset_timestamp":4,
            "next_lunar_eclipse":{"timestamp":5,"datestamp":"0.0","type":"owned","visibility_regions":"1.0"},
            "detailed":{
                "position":{"altitude":2.5,"azimuth":90.0,"distance":3.5,"parallactic_angle":4.5,"phase_angle":5.5},
                "visibility":{"visible_hours":6.5,"best_viewing_time":"0.0","visibility_rating":"1.0","illumination":"2.0",
                    "viewing_conditions":{"phase_quality":"3.0","recommended_equipment":{"filters":"4.0","telescope":"5.0","best_magnification":"6.0"}}},
                "upcoming_phases":{"new_moon":{"last":{"timestamp":6,"datestamp":"7.0","days_ago":8,"days_ahead":9,"name":"10.0","description":"11.0"}}},
                "illumination_details":{"percentage":12.5,"visible_fraction":0.25,"phase_angle":90.0}
            },
            "events":{"moonrise_visible":true,"moonset_visible":false,
                "optimal_viewing_period":{"start_time":"0.0","end_time":"1.0","duration_hours":2.5,"viewing_quality":"2.0","recommendations":["3.0","4.0"]}}
        },
        "location":{"latitude":"0.0","longitude":"1.0","precision":12,"using_default_location":false,"note":"2.0"}
    })
}

#[test]
fn canonical_moon_overview_keeps_complete_raw_success_and_shared_temporal_readers() {
    let document = nominal_moon_overview_document();
    let typed: kerykeion_core::sky::moon_phase::MoonPhaseOverview =
        kerykeion_core::foundation::model_validation::document::numeric_fields(&document)
            .expect("existing complete overview reader");
    assert_eq!(typed.timestamp, 123);
    assert_eq!(
        typed.sun.as_ref().unwrap().day_length,
        Some(chrono::Duration::hours(12))
    );
    let lunar = typed.moon.detailed.as_ref().unwrap();
    assert_eq!(lunar.position.as_ref().unwrap().phase_angle, Some(5.5));
    assert_eq!(
        lunar
            .visibility
            .as_ref()
            .unwrap()
            .viewing_conditions
            .as_ref()
            .unwrap()
            .recommended_equipment
            .as_ref()
            .unwrap()
            .filters
            .as_deref(),
        Some("4.0")
    );
    assert_eq!(
        lunar
            .upcoming_phases
            .as_ref()
            .unwrap()
            .new_moon
            .as_ref()
            .unwrap()
            .last
            .as_ref()
            .unwrap()
            .days_ago,
        Some(8)
    );
    assert_eq!(
        typed
            .moon
            .events
            .as_ref()
            .unwrap()
            .optimal_viewing_period
            .as_ref()
            .unwrap()
            .recommendations
            .as_ref()
            .unwrap(),
        &["3.0", "4.0"]
    );
    assert_eq!(
        nominal_midpoint_placement_file("MoonPhaseOverviewModel", &document)
            .expect("complete valid nominal file"),
        timing_file_value("MoonPhaseOverviewModel", document.clone())
    );
    for duration in [
        serde_json::json!("PT1.25S"),
        serde_json::json!("01:02:03"),
        serde_json::json!(43200),
    ] {
        let mut input = document.clone();
        input["sun"]["day_length"] = duration;
        let _: kerykeion_core::sky::moon_phase::MoonPhaseOverview =
            kerykeion_core::foundation::model_validation::document::numeric_fields(&input)
                .expect("same complete typed temporal declaration owner");
        assert_eq!(
            nominal_midpoint_placement_file("MoonPhaseOverviewModel", &input)
                .expect("same canonical duration parser"),
            timing_file_value("MoonPhaseOverviewModel", input)
        );
    }
    let numeric = serde_json::json!({"timestamp":"0", "datestamp":"", "moon":{}, "sun":{"sunrise":0,"sunset":1735689600000_i64,"solar_noon":"0.25"}});
    assert_eq!(
        nominal_midpoint_placement_file("MoonPhaseOverviewModel", &numeric)
            .expect("existing numeric-aware temporal owner"),
        timing_file_value("MoonPhaseOverviewModel", numeric)
    );
    let nulls =
        serde_json::json!({"timestamp":0,"datestamp":"","moon":{},"sun":null,"location":null});
    assert_eq!(
        nominal_midpoint_placement_file("MoonPhaseOverviewModel", &nulls)
            .expect("declared optional/default/null slots"),
        timing_file_value("MoonPhaseOverviewModel", nulls)
    );
}

/// Use retained subjects and supplied analyses without calculating chart data.
fn nominal_chart_data_input(dual: bool) -> Value {
    let subject = canonical_mutable_subject_document();
    let [(_, element, _), (_, quality, _)] = canonical_distribution_documents();
    let mut document = serde_json::json!({
        "chart_type": if dual { "Synastry" } else { "Natal" },
        "aspects": [],
        "element_distribution": element,
        "quality_distribution": quality,
        "active_points": ["Sun", "caller catalog star"],
        "active_aspects": [{"name": "conjunction", "orb": 6.0}]
    });
    if dual {
        document["first_subject"] = subject.clone();
        document["second_subject"] = subject;
    } else {
        document["subject"] = subject;
    }
    document
}

/// Exercise nominal chart admission and the existing mutable-model set owner.
fn check_chart_data_mutable_collections(name: &str, document: Value) {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    use kerykeion_core::foundation::error::ModelErrorLocation;

    assert_eq!(
        coerce_distribution_model_file(name, &document)
            .expect("the existing canonical chart reader admits stored analyses"),
        CoercedValue::RawModelDocument {
            model: name.to_owned(),
            json: kerykeion_core::foundation::json::Value::from_value(document.clone()),
        }
    );
    let reader = |_: &std::path::Path| -> std::io::Result<String> {
        panic!("inline stored chart elements must not be read as paths");
    };
    let inner = Box::new(CliAnnotation::Model(name.into()));
    let raw = serde_json::json!([document.clone(), document.clone()]).to_string();
    assert_eq!(
        coerce_value_with_reader(&CliAnnotation::List(inner.clone()), &raw, &reader)
            .expect("list admission preserves both original stored charts"),
        CoercedValue::List(vec![
            CoercedValue::RawModelDocument {
                model: name.to_owned(),
                json: kerykeion_core::foundation::json::Value::from_value(document.clone())
            },
            CoercedValue::RawModelDocument {
                model: name.to_owned(),
                json: kerykeion_core::foundation::json::Value::from_value(document.clone())
            }
        ])
    );
    for annotation in [
        CliAnnotation::List(inner.clone()),
        CliAnnotation::Set(inner.clone()),
        CliAnnotation::FrozenSet(inner.clone()),
    ] {
        let empty = coerce_value_with_reader(&annotation, "[]", &reader)
            .expect("an empty model container has no hashability failure");
        assert!(matches!(empty,
            CoercedValue::List(items) | CoercedValue::Set(items)
                | CoercedValue::FrozenSet(items) if items.is_empty()));
    }
    for (annotation, container) in [
        (CliAnnotation::Set(inner.clone()), "set"),
        (CliAnnotation::FrozenSet(inner), "frozenset"),
    ] {
        let outcome = coerce_value_with_reader(&annotation, &raw, &reader);
        assert!(matches!(
            &outcome,
            Err(KerykeionError::ModelValidationRawErrors { .. })
        ));
        let Err(KerykeionError::ModelValidationRawErrors { model, errors }) = outcome else {
            unreachable!("mutable stored charts cannot be set items");
        };
        assert_eq!(model, format!("{container}[{name}]"));
        assert_eq!(errors.len(), 2);
        for (index, error) in errors.iter().enumerate() {
            assert_eq!(error.location, vec![ModelErrorLocation::Index(index)]);
            assert_eq!(error.code, "set_item_not_hashable");
            assert_eq!(error.message, "Set items should be hashable");
            assert_eq!(error.context, None);
            assert!(
                error.input
                    == kerykeion_core::foundation::json::Value::from_value(document.clone())
            );
            assert!(error.ordered_input.is_some());
        }
    }
}

#[test]
fn canonical_chart_data_single_collections_retain_mutable_model_contract() {
    check_chart_data_mutable_collections("SingleChartDataModel", nominal_chart_data_input(false));
}

#[test]
fn canonical_chart_data_dual_collections_retain_mutable_model_contract() {
    check_chart_data_mutable_collections("DualChartDataModel", nominal_chart_data_input(true));
}

// Stored native admission checks validate values without Pydantic error-layout emulation.
#[test]
fn stored_models_reject_non_object_json() {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    for model in [
        "AstrologicalSubjectModel",
        "CompositeSubjectModel",
        "PlanetReturnModel",
        "KerykeionPointModel",
        "AspectModel",
        "MidpointModel",
        "PointInHouseModel",
        "TransitMomentModel",
        "TransitsTimeRangeModel",
        "LunarPhaseModel",
        "ElementDistributionModel",
        "QualityDistributionModel",
        "MoonPhaseOverviewModel",
        "HoraryIndicatorsModel",
        "DominantsModel",
        "MutualReceptionsModel",
        "KerykeionSettingsModel",
        "ProfectionsModel",
        "FirdariaModel",
        "HouseComparisonModel",
        "SolarArcSubjectModel",
        "ZodiacalReleasingModel",
        "SingleChartDataModel",
        "DualChartDataModel",
    ] {
        for invalid in ["null", "[]", "true", "1", "\"text\""] {
            let result = coerce_value_with_reader(
                &CliAnnotation::Model(model.into()),
                path.to_str().unwrap(),
                &|_| Ok(invalid.into()),
            );
            assert!(result.is_err(), "{model} must reject non-object JSON");
        }
    }
}

#[test]
fn stored_required_models_reject_missing_fields() {
    for name in [
        "KerykeionPointModel",
        "AspectModel",
        "MidpointModel",
        "PointInHouseModel",
        "TransitMomentModel",
        "TransitsTimeRangeModel",
        "LunarPhaseModel",
        "ElementDistributionModel",
        "QualityDistributionModel",
        "MoonPhaseOverviewModel",
        "DominantsModel",
        "ProfectionsModel",
        "FirdariaModel",
        "HouseComparisonModel",
        "SolarArcSubjectModel",
        "ZodiacalReleasingModel",
        "SingleChartDataModel",
        "DualChartDataModel",
    ] {
        assert!(
            coerce_distribution_model_file(name, &serde_json::json!({})).is_err(),
            "{name} must reject missing required fields"
        );
    }
}

#[test]
fn lunar_legacy_fields_and_explicit_null_admission() {
    let document = serde_json::json!({"degrees_between_s_m":0, "moon_phase":1,
        "moon_emoji":"🌑", "moon_phase_name":"New Moon"});
    assert_eq!(
        lunar_model_file_admission(&document).unwrap(),
        CoercedValue::ModelDocument {
            model: "LunarPhaseModel".into(),
            json: document.clone()
        }
    );
    for degree in [serde_json::json!("0"), serde_json::json!(true)] {
        let mut invalid = document.clone();
        invalid["degrees_between_s_m"] = degree;
        assert!(lunar_model_file_admission(&invalid).is_err());
    }
    let mut invalid = document;
    invalid["major_phase"] = Value::Null;
    invalid["stage"] = Value::Null;
    assert!(lunar_model_file_admission(&invalid).is_err());
}

#[test]
fn distribution_scalar_admission_and_invalid_values() {
    for (name, document, fields) in canonical_distribution_documents() {
        let mut supplied = document.clone();
        for value in supplied.as_object_mut().unwrap().values_mut() {
            *value = serde_json::json!(format!(" \t{value}\n"));
        }
        assert_eq!(
            coerce_distribution_model_file(name, &supplied).unwrap(),
            CoercedValue::RawModelDocument {
                model: name.into(),
                json: kerykeion_core::foundation::json::Value::from_value(supplied.clone())
            }
        );
        let integer = fields
            .iter()
            .copied()
            .find(|field| field.ends_with("_percentage"))
            .unwrap();
        supplied[fields[0]] = serde_json::json!("not-a-float");
        supplied[integer] = serde_json::json!("not-an-integer");
        assert!(coerce_distribution_model_file(name, &supplied).is_err());
    }
}

#[test]
fn canonical_settings_model_reuses_defaults_and_keeps_raw_language_storage() {
    let required = settings_required_language();
    let typed: kerykeion_core::configuration::chart_settings::KerykeionLanguage =
        serde_json::from_value(required.clone()).expect("existing required-only decoder");
    assert_eq!(typed.heliocentric_return, "Heliocentric Return");
    assert_eq!(typed.chart_info_progression_label, "Progression");
    assert_eq!(
        typed.celestial_points.Interpolated_Lilith,
        "Interpolated Lilith"
    );
    assert_eq!(typed.celestial_points.Alkaid, "Alkaid");
    assert!(typed.weekdays.is_none());
    let mut explicit = required.clone();
    explicit["weekdays"] = serde_json::json!({"CallerDay": "CallerLabel"});
    explicit["unrecognised"] = serde_json::json!("retained raw");
    let mut null_weekdays = required.clone();
    null_weekdays["weekdays"] = Value::Null;
    for input in [
        serde_json::json!({"language_settings": {}}),
        serde_json::json!({"language_settings": {"custom": required}}),
        serde_json::json!({"language_settings": {"custom": explicit}}),
        serde_json::json!({"language_settings": {"custom": null_weekdays}}),
    ] {
        let result = solar_horary_file_admission("KerykeionSettingsModel", &input)
            .expect("stored labels require no rendering");
        assert_eq!(
            result,
            CoercedValue::ModelDocument {
                model: "KerykeionSettingsModel".into(),
                json: input
            }
        );
    }
}

#[test]
fn canonical_timing_model_files_keep_defaults_and_plain_labels() {
    for (name, document) in canonical_timing_model_documents() {
        assert_eq!(
            coerce_distribution_model_file(name, &document).expect("stored model defaults"),
            timing_file_value(name, document)
        );
    }
    let firdaria = serde_json::json!({
        "is_diurnal": "true", "current_sub": null,
        "current": {"lord":"owned major lord", "years":"10", "age_start":"0",
            "age_end":"10", "start":"owned start", "end":"owned end",
            "sub_periods":[{"lord":"Sun", "start":"owned sub start", "end":"owned sub end"}]}
    });
    assert_eq!(
        coerce_distribution_model_file("FirdariaModel", &firdaria)
            .expect("major lords and date labels remain plain text"),
        timing_file_value("FirdariaModel", firdaria.clone())
    );
}

#[test]
fn canonical_zodiacal_model_file_keeps_defaults_plain_metadata_() {
    let minimal = nominal_zodiacal_release_input();
    assert_eq!(
        coerce_distribution_model_file("ZodiacalReleasingModel", &minimal)
            .expect("stored defaults"),
        timing_file_value("ZodiacalReleasingModel", minimal.clone())
    );
    let mut period = nominal_zodiacal_period_input();
    period["ruler"] = serde_json::json!("owned ruler");
    period["level"] = serde_json::json!("-1.0");
    period["start"] = serde_json::json!("owned start label");
    period["end"] = serde_json::json!("owned end label");
    period["years"] = serde_json::json!("2_5.0");
    period["is_angular"] = serde_json::json!("true");
    period["is_loosing_the_bond"] = serde_json::json!("false");
    let mut child = nominal_zodiacal_period_input();
    child["ruler"] = Value::Null;
    period["subperiods"] = serde_json::json!([child]);
    let mut full = minimal;
    full["lot"] = serde_json::json!("owned lot");
    full["lot_degree"] = serde_json::json!("1_2.5");
    full["periods"] = serde_json::json!([period.clone()]);
    full["current_path"] = serde_json::json!([period]);
    assert_eq!(
        coerce_distribution_model_file("ZodiacalReleasingModel", &full)
            .expect("stored metadata retains its existing scalar/literal readers"),
        timing_file_value("ZodiacalReleasingModel", full.clone())
    );
}

#[test]
fn timing_literal_and_list_boundaries_reject_invalid_documents() {
    let mut profection = canonical_profection_year_document();
    profection["lord"] = serde_json::json!("Earth");
    assert!(
        coerce_distribution_model_file(
            "ProfectionsModel",
            &serde_json::json!({"current":profection})
        )
        .is_err()
    );
    assert!(
        coerce_distribution_model_file(
            "FirdariaModel",
            &serde_json::json!({"is_diurnal":true,"periods":null})
        )
        .is_err()
    );
    let mut release = nominal_zodiacal_release_input();
    release["periods"] = Value::Null;
    assert!(coerce_distribution_model_file("ZodiacalReleasingModel", &release).is_err());
}

#[test]
fn house_and_arc_defaults_and_explicit_null_lists() {
    for (name, full, defaulted, fields) in [
        (
            "HouseComparisonModel",
            nominal_house_comparison_input(),
            serde_json::json!({
            "first_subject_name":"Owned first","second_subject_name":"Owned second",
            "first_points_in_second_houses":[],"second_points_in_first_houses":[]}),
            &[
                "first_cusps_in_second_houses",
                "second_cusps_in_first_houses",
            ][..],
        ),
        (
            "SolarArcSubjectModel",
            nominal_solar_arc_input(),
            serde_json::json!({
            "natal_name":"Owned natal","target_iso_utc_datetime":"owned target label","solar_arc":"1_2.5"}),
            &["directed_points", "directed_to_natal_aspects"][..],
        ),
    ] {
        for valid in [full, defaulted.clone()] {
            assert_eq!(
                coerce_distribution_model_file(name, &valid).unwrap(),
                CoercedValue::ModelDocument {
                    model: name.into(),
                    json: valid
                }
            );
        }
        for field in fields {
            let mut invalid = defaulted.clone();
            invalid[*field] = Value::Null;
            assert!(coerce_distribution_model_file(name, &invalid).is_err());
        }
    }
}

#[test]
fn moon_json_duration_and_mutable_collection_admission() {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    let document = nominal_moon_overview_document();
    for boolean in [true, false] {
        let mut invalid = document.clone();
        invalid["sun"]["day_length"] = serde_json::json!(boolean);
        assert!(nominal_midpoint_placement_file("MoonPhaseOverviewModel", &invalid).is_err());
    }
    let inner = Box::new(CliAnnotation::Model("MoonPhaseOverviewModel".into()));
    let raw = serde_json::json!([document.clone(), document.clone()]).to_string();
    let reader = |_: &std::path::Path| -> std::io::Result<String> {
        panic!("inline model must not read files")
    };
    assert_eq!(
        coerce_value_with_reader(&CliAnnotation::List(inner.clone()), &raw, &reader).unwrap(),
        CoercedValue::List(vec![
            timing_list_value("MoonPhaseOverviewModel", document.clone()),
            timing_list_value("MoonPhaseOverviewModel", document)
        ])
    );
    for container in [
        CliAnnotation::Set(inner.clone()),
        CliAnnotation::FrozenSet(inner),
    ] {
        assert!(coerce_value_with_reader(&container, &raw, &reader).is_err());
    }
}

#[test]
fn chart_plain_analysis_fields_keep_their_contracts() {
    for (name, dual) in [
        ("SingleChartDataModel", false),
        ("DualChartDataModel", true),
    ] {
        let mut valid = nominal_chart_data_input(dual);
        valid["active_aspects"][0]["orb"] = serde_json::json!("6.0");
        let angularities = serde_json::json!([
            {"point": "caller point", "angle": "caller angle", "distance": "1_2.5"}
        ]);
        let stelliums = serde_json::json!([{"house": "-1.0", "points": ["caller point"]}]);
        if dual {
            valid["first_subject_angularities"] = angularities.clone();
            valid["second_subject_angularities"] = angularities;
            valid["first_subject_stelliums"] = stelliums.clone();
            valid["second_subject_stelliums"] = stelliums;
            valid["house_comparison"] = Value::Null;
            valid["relationship_score"] = serde_json::json!({
                "score_value": "-7.0", "score_description": "Minimal",
                "is_destiny_sign": "off", "aspects": [
                    {"p1_name": "caller first", "p2_name": "caller second",
                     "aspect": "caller aspect", "orbit": "1.5"}
                ], "score_breakdown": [
                    {"rule": "caller rule", "description": "caller description", "points": "-3"}
                ], "subjects": []
            });
        } else {
            valid["angularities"] = angularities;
            valid["stelliums"] = stelliums;
        }
        assert_eq!(
            coerce_distribution_model_file(name, &valid)
                .expect("stored chart metadata does not run a factory or impose factory ranges"),
            CoercedValue::RawModelDocument {
                model: name.to_owned(),
                json: kerykeion_core::foundation::json::Value::from_value(valid),
            }
        );
    }
}

#[test]
fn subject_lunar_settings_lists_and_mutable_sets_use_native_admission() {
    use kerykeion_cli::call::cli_introspect::coerce_value_with_reader;
    let subject: Value = serde_json::from_str(include_str!(
        "../../../validation/references/reference-aspects/first_subject.json"
    ))
    .unwrap();
    for (model, value) in [
        ("AstrologicalSubjectModel", subject),
        (
            "LunarPhaseModel",
            serde_json::json!({"degrees_between_s_m":0,"moon_phase":1,
            "moon_emoji":"🌑","moon_phase_name":"New Moon"}),
        ),
        (
            "KerykeionSettingsModel",
            serde_json::json!({"language_settings":{}}),
        ),
        ("SolarPhaseThresholdsModel", serde_json::json!({})),
        (
            "HoraryIndicatorsModel",
            serde_json::json!({"querent":{"house":-7},"quesited":{"house":7}}),
        ),
    ] {
        let raw = serde_json::json!([value.clone(), value]).to_string();
        let inner = Box::new(CliAnnotation::Model(model.into()));
        let reader = |_: &std::path::Path| -> std::io::Result<String> {
            panic!("inline models never read files")
        };
        let list = coerce_value_with_reader(&CliAnnotation::List(inner.clone()), &raw, &reader);
        assert!(
            matches!(list,Ok(CoercedValue::List(items)) if items.len()==2),
            "{model}"
        );
        for kind in [
            CliAnnotation::Set(inner.clone()),
            CliAnnotation::FrozenSet(inner),
        ] {
            assert!(coerce_value_with_reader(&kind, &raw, &reader).is_err());
            assert!(coerce_value_with_reader(&kind, "[]", &reader).is_ok());
        }
    }
}
