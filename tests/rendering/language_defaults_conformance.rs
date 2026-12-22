//! Pure pinned model-default and optional-block compatibility checks.
//! Provenance: validation/references/reference-language-defaults/provenance.json.

use kerykeion_core::configuration::{chart_settings::KerykeionLanguage, translations::Translator};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Case {
    name: String,
    code: String,
    pack: Value,
    valid: bool,
    #[serde(default)]
    labels: BTreeMap<String, String>,
}

fn reference_cases() -> Vec<Case> {
    serde_json::from_str(include_str!(
        "../../validation/references/reference-language-defaults/cases.json"
    ))
    .unwrap()
}

#[test]
fn language_defaults_and_null_blocks_match_pinned_models() {
    let cases = reference_cases();
    assert_eq!(cases.len(), 18);
    for case in cases {
        let result = Translator::with_custom_language(&case.code, &case.pack);
        assert_eq!(result.is_ok(), case.valid, "{}: {result:?}", case.name);
        if let Ok(translator) = result {
            for (key, expected) in case.labels {
                assert_eq!(
                    translator.translate(&key, "DEFAULT"),
                    expected,
                    "{}: {key}",
                    case.name
                );
            }
        }
    }
}

#[test]
fn typed_language_and_celestial_fields_match_pinned_labels_without_lookup_fallback() {
    let mut cases = reference_cases();
    for name in [
        "new-language-all-schema-defaults",
        "new-language-null-weekdays",
    ] {
        let index = cases.iter().position(|case| case.name == name).unwrap();
        let Case {
            pack, mut labels, ..
        } = cases.remove(index);
        let model: KerykeionLanguage = serde_json::from_value(pack).unwrap();
        assert!(model.weekdays.is_none());
        let Value::Object(mut fields) = serde_json::to_value(&model).unwrap() else {
            panic!("the typed language has an object representation");
        };
        let Value::Object(celestial) = fields.remove("celestial_points").unwrap() else {
            panic!("the celestial label block has an object representation");
        };

        // These labels belong to lookup fallback. The fixture covers them via
        // Translator above; the typed model omits the weekday block in these cases.
        labels.remove("ExternalNatal");
        labels.remove("no_such_key");
        labels.retain(|key, _| !key.starts_with("weekdays."));

        let actual = fields.into_iter().chain(
            celestial
                .into_iter()
                .map(|(key, value)| (format!("celestial_points.{key}"), value)),
        );
        let actual: BTreeMap<_, _> = actual
            .map(|(key, value)| {
                let Value::String(label) = value else {
                    panic!("the typed label {key} is a string");
                };
                (key, label)
            })
            .collect();
        assert_eq!(actual.len(), 206, "{name}");
        assert_eq!(actual, labels, "{name}");
    }
}
