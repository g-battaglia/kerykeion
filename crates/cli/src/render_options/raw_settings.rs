//! Insertion-ordered JSON settings and their deferred drawer conversion.

pub use kerykeion_core::foundation::json::Value as RawJson;
use kerykeion_core::foundation::json::{decode, insert_ordered};
use kerykeion_core::foundation::utilities::python_repr_str;

const SECTION_KEYS: [&str; 4] = [
    "colors_settings",
    "celestial_points_settings",
    "aspects_settings",
    "language_pack",
];

/// Decode a JSON object and refuse its first unknown settings section.
pub fn parse(text: &str, path: &str) -> Result<Vec<(String, RawJson)>, String> {
    let document = decode(text).map_err(|error| {
        format!(
            "--chart-settings: {} is not valid JSON ({error})",
            python_repr_str(path)
        )
    })?;
    let RawJson::Object(entries) = document else {
        return Err(format!(
            "--chart-settings: {} must hold a JSON object with any of: {}",
            python_repr_str(path),
            SECTION_KEYS.join(", ")
        ));
    };
    if let Some((key, _)) = entries
        .iter()
        .find(|(key, _)| !SECTION_KEYS.contains(&key.as_str()))
    {
        return Err(format!(
            "--chart-settings: unknown key {}; valid keys are {}",
            python_repr_str(key),
            SECTION_KEYS.join(", ")
        ));
    }
    Ok(entries)
}

/// Merge two settings objects while preserving the original field positions.
/// A supplied scalar, array or null replaces the default section in full.
pub fn merge(default: RawJson, value: &RawJson) -> RawJson {
    match (default, value) {
        (RawJson::Object(mut target), RawJson::Object(values)) => {
            for (key, value) in values {
                insert_ordered(&mut target, key.clone(), value.clone());
            }
            RawJson::Object(target)
        }
        (_, value) => value.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_json_reports_the_settings_path() {
        for text in [
            "",
            "{",
            r#"{"x":}"#,
            r#"{"colors_settings" 3}"#,
            r#"{"colors_settings":{},}"#,
            "{} {}",
        ] {
            let error = parse(text, "x").unwrap_err();
            assert!(
                error.starts_with("--chart-settings: 'x' is not valid JSON ("),
                "{error}"
            );
        }
    }

    #[test]
    fn standard_json_keeps_wide_integers_and_rejects_nonstandard_values() {
        for raw in [
            r#"{"language_pack":{"v":NaN}}"#,
            r#"{"language_pack":{"v":Infinity}}"#,
            r#"{"language_pack":{"v":"\ud800"}}"#,
        ] {
            assert!(parse(raw, "x").unwrap_err().contains("not valid JSON"));
        }
        let integer = "100000000000000000000000000000000000000000000000001";
        let values = parse(&format!(r#"{{"language_pack":{{"v":{integer}}}}}"#), "x").unwrap();
        let RawJson::Object(fields) = &values[0].1 else {
            panic!("object");
        };
        let RawJson::Integer(value) = &fields[0].1 else {
            panic!("exact integer");
        };
        assert_eq!(value.to_string(), integer);
        assert!(values[0].1.value().is_err());
    }

    #[test]
    fn raw_order_duplicate_and_deferred_values() {
        assert!(
            parse(r#"{"zzz":1,"aaa":2}"#, "x")
                .unwrap_err()
                .contains("'zzz'")
        );
        let values = parse(
            r#"{"language_pack":1,"colors_settings":false,"language_pack":null}"#,
            "x",
        )
        .unwrap();
        assert_eq!(
            values,
            vec![
                ("language_pack".into(), RawJson::Null),
                ("colors_settings".into(), RawJson::Bool(false))
            ]
        );
        let default = RawJson::Object(vec![
            ("a".into(), RawJson::Bool(false)),
            ("b".into(), RawJson::Null),
        ]);
        let value = RawJson::Object(vec![
            ("a".into(), RawJson::Bool(true)),
            ("c".into(), RawJson::Null),
        ]);
        assert_eq!(
            merge(default, &value),
            RawJson::Object(vec![
                ("a".into(), RawJson::Bool(true)),
                ("b".into(), RawJson::Null),
                ("c".into(), RawJson::Null)
            ])
        );
    }

    #[test]
    fn unpaired_surrogate_keys_are_invalid_json() {
        for text in [r#"{"\ud800":1}"#, r#"{"colors_settings":{},"\udfff":1}"#] {
            assert!(
                parse(text, "settings.json")
                    .unwrap_err()
                    .contains("not valid JSON")
            );
        }
    }
}
