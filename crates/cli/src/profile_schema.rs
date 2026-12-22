//! Ordered native validation of stored Profile and ProfileInput JSON fields.
//! Existing JSON tokenization and typed records are reused; this boundary owns
//! declaration-order admission, scalar coercion, required fields and clean first
//! errors. Extended JSON numbers and full traceback projection remain separate.

use crate::{render_options::raw_settings::RawJson, shared::StoredProfile};
use kerykeion_core::KerykeionError;
use serde_json::Value;

/// Source optional field kind, independent of the original document key order.
#[derive(Clone, Copy)]
enum Kind {
    Text,
    Integer,
    Float,
    Boolean,
    Strings,
    Mapping,
}

/// ProfileInput declaration order; all these fields default to null.
const INPUT: &[(&str, Kind)] = &[
    ("name", Kind::Text),
    ("mode", Kind::Text),
    ("date", Kind::Text),
    ("time", Kind::Text),
    ("seconds", Kind::Integer),
    ("iso_utc_time", Kind::Text),
    ("lat", Kind::Float),
    ("lng", Kind::Float),
    ("tz_str", Kind::Text),
    ("city", Kind::Text),
    ("nation", Kind::Text),
    ("online", Kind::Boolean),
    ("altitude", Kind::Float),
    ("is_dst", Kind::Boolean),
    ("zodiac_type", Kind::Text),
    ("sidereal_mode", Kind::Text),
    ("houses_system_identifier", Kind::Text),
    ("perspective_type", Kind::Text),
    ("geonames_username", Kind::Text),
    ("cache_expire_after_days", Kind::Integer),
    ("active_points", Kind::Strings),
    ("active_fixed_stars", Kind::Strings),
    ("custom_ayanamsa_t0", Kind::Float),
    ("custom_ayanamsa_ayan_t0", Kind::Float),
    ("calculate_lunar_phase", Kind::Boolean),
    ("calculate_dignities", Kind::Boolean),
    ("calculate_nakshatra", Kind::Boolean),
    ("calculate_gauquelin", Kind::Boolean),
    ("calculate_nutation", Kind::Boolean),
    ("calculate_local_space", Kind::Boolean),
    ("extra", Kind::Mapping),
];

/// Project the first original field violation into the CLI clean-message role.
fn invalid(path: &str, message: &str) -> KerykeionError {
    KerykeionError::InvalidConfiguration(crate::error_presentation::native_model_validation(
        path, message,
    ))
}

/// Read an object field without mutating or reordering the supplied document.
fn get<'a>(values: &'a [(String, RawJson)], name: &str) -> Option<&'a RawJson> {
    values
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
}

/// Native integer JSON admission reuses the checked decimal parser.
/// Integral floats and booleans retain source coercion; decimal-zero suffixes
/// are admitted without exponent/fraction truncation. Values are unitless;
/// syntax/type errors retain field paths and i64 capacity fails explicitly.
fn integer(value: &RawJson, path: &str) -> Result<Value, KerykeionError> {
    use crate::call::cli_introspect::{IntegerParseError, parse_integer_checked};
    let parsed = match value {
        RawJson::Bool(v) => i64::from(*v),
        RawJson::Number(v) => {
            if let Some(v) = v.as_i64() {
                return Ok(Value::from(v));
            }
            let value = v
                .as_f64()
                .ok_or_else(|| invalid(path, "native integer capacity exceeded"))?;
            checked_integral(value, path)?
        }
        RawJson::String(text) => {
            if !text.trim().is_ascii() {
                return Err(invalid(
                    path,
                    "Input should be a valid integer, unable to parse string as an integer",
                ));
            }
            match parse_integer_checked(text) {
                Ok(v) => v,
                Err(IntegerParseError::Capacity) => {
                    return Err(invalid(path, "native integer capacity exceeded"));
                }
                Err(IntegerParseError::Syntax) => {
                    let trimmed = text.trim();
                    trimmed.split_once('.')
                        .filter(|(whole, fraction)| whole.trim() == *whole && !fraction.is_empty() && fraction.bytes().all(|b| b == b'0'))
                        .and_then(|(whole, _)| parse_integer_checked(whole).ok())
                        .ok_or_else(|| invalid(path, "Input should be a valid integer, unable to parse string as an integer"))?
                }
            }
        }
        _ => return Err(invalid(path, "Input should be a valid integer")),
    };
    Ok(Value::from(parsed))
}

/// Convert an already parsed unitless number without truncation or saturation.
/// Non-finite, fractional and out-of-i64 values return distinct checked errors;
/// only exact native integral values enter typed profile slots.
fn checked_integral(value: f64, path: &str) -> Result<i64, KerykeionError> {
    if !value.is_finite() {
        return Err(invalid(path, "Input should be a finite number"));
    }
    if value.fract() != 0.0 {
        return Err(invalid(
            path,
            "Input should be a valid integer, got a number with a fractional part",
        ));
    }
    if value < i64::MIN as f64 || value >= -(i64::MIN as f64) {
        return Err(invalid(path, "native integer capacity exceeded"));
    }
    Ok(value as i64)
}

/// Use the shared non-strict model boolean vocabulary without changing profile
/// field ordering, clean diagnostic paths or optional/default admission.
pub(crate) use kerykeion_core::foundation::model_validation::document::boolean_text;

/// Admit one optional field, retaining nested list indices in first errors.
/// Null preserves optional absence; string/float/integer/bool/list/map values
/// normalize through existing scalar primitives. Invalid shapes or spelling
/// fail before typed projection; non-finite JSON projection is explicitly refused.
fn field(kind: Kind, value: &RawJson, path: &str) -> Result<Value, KerykeionError> {
    if matches!(value, RawJson::Null) {
        return Ok(Value::Null);
    }
    match kind {
        Kind::Text => match value {
            RawJson::String(v) => Ok(Value::String(v.clone())),
            _ => Err(invalid(path, "Input should be a valid string")),
        },
        Kind::Integer => integer(value, path),
        Kind::Float => {
            let v = match value {
                RawJson::Bool(v) => f64::from(u8::from(*v)),
                RawJson::Number(v) => v
                    .as_f64()
                    .ok_or_else(|| invalid(path, "Input should be a valid number"))?,
                RawJson::String(v) => {
                    if !v.trim().is_ascii() {
                        return Err(invalid(
                            path,
                            "Input should be a valid number, unable to parse string as a number",
                        ));
                    }
                    crate::call::cli_introspect::parse_py_float(v).ok_or_else(|| {
                        invalid(
                            path,
                            "Input should be a valid number, unable to parse string as a number",
                        )
                    })?
                }
                _ => return Err(invalid(path, "Input should be a valid number")),
            };
            serde_json::Number::from_f64(v)
                .map(Value::Number)
                .ok_or_else(|| invalid(path, "native profile JSON requires a finite number"))
        }
        Kind::Boolean => {
            let v = match value {
                RawJson::Bool(v) => *v,
                RawJson::Number(v) => match v.as_f64() {
                    Some(0.0) => false,
                    Some(1.0) => true,
                    _ => {
                        return Err(invalid(
                            path,
                            "Input should be a valid boolean, unable to interpret input",
                        ));
                    }
                },
                RawJson::String(v) => boolean_text(v).ok_or_else(|| {
                    invalid(
                        path,
                        "Input should be a valid boolean, unable to interpret input",
                    )
                })?,
                _ => return Err(invalid(path, "Input should be a valid boolean")),
            };
            Ok(Value::Bool(v))
        }
        Kind::Strings => {
            let RawJson::Array(values) = value else {
                return Err(invalid(path, "Input should be a valid array"));
            };
            values
                .iter()
                .enumerate()
                .map(|(i, v)| match v {
                    RawJson::String(v) => Ok(Value::String(v.clone())),
                    _ => Err(invalid(
                        &format!("{path}.{i}"),
                        "Input should be a valid string",
                    )),
                })
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array)
        }
        Kind::Mapping => match value {
            RawJson::Object(_) => value
                .value()
                .map_err(|error| invalid(path, &error.to_string())),
            _ => Err(invalid(path, "Input should be an object")),
        },
    }
}

/// Validate ProfileInput declared fields in source order and retain first errors.
/// JSON extras precede field errors, in their original document order. Admitted
/// values are copied into a new typed projection; the raw document is unchanged.
fn recipe(value: &RawJson) -> Result<Value, KerykeionError> {
    let RawJson::Object(values) = value else {
        return Err(invalid("input", "Input should be an object"));
    };
    let mut normalized = serde_json::Map::new();
    let mut first_field_error = None;
    for (name, kind) in INPUT {
        if let Some(value) = get(values, name) {
            match field(*kind, value, &format!("input.{name}")) {
                Ok(value) => {
                    normalized.insert((*name).into(), value);
                }
                Err(error) if first_field_error.is_none() => {
                    first_field_error = Some((*name, error));
                }
                Err(_) => {}
            }
        }
    }
    // JSON model extras precede field errors in the original model error list,
    // while unknown extras themselves retain their input order.
    for (name, _) in values {
        if !INPUT.iter().any(|(field, _)| field == name) {
            return Err(invalid(
                &format!("input.{name}"),
                "Extra inputs are not permitted",
            ));
        }
    }
    if let Some((_, error)) = first_field_error {
        return Err(error);
    }
    Ok(Value::Object(normalized))
}

/// Parse ordinary JSON with the existing ordered tokenizer, then validate once.
/// Required field/type errors precede typed projection and all command effects.
/// Unknown outer fields are ignored, while input extras remain errors.
/// Returns the existing typed record or a checked clean first error. Ordinary
/// JSON uses the existing tokenizer; extended tokens, arbitrary precision and
/// complete schema error-list/traceback projection remain separate requirements.
pub(super) fn parse(text: &str) -> Result<StoredProfile, KerykeionError> {
    let raw: RawJson = serde_json::from_str(text)
        .map_err(|error| invalid("", &format!("Invalid JSON: {error}")))?;
    let RawJson::Object(values) = raw else {
        return Err(invalid("", "Input should be an object"));
    };
    let mut normalized = serde_json::Map::new();
    if let Some(v) = get(&values, "kerykeion_profile") {
        normalized.insert("kerykeion_profile".into(), integer(v, "kerykeion_profile")?);
    }
    let name = get(&values, "name").ok_or_else(|| invalid("name", "Field required"))?;
    let name = match name {
        RawJson::String(v) => Value::String(v.clone()),
        _ => return Err(invalid("name", "Input should be a valid string")),
    };
    normalized.insert("name".into(), name);
    let input = get(&values, "input").ok_or_else(|| invalid("input", "Field required"))?;
    normalized.insert("input".into(), recipe(input)?);
    if let Some(meta) = get(&values, "meta") {
        normalized.insert("meta".into(), field(Kind::Mapping, meta, "meta")?);
    }
    let mut profile: StoredProfile =
        serde_json::from_value(Value::Object(normalized)).map_err(|error| {
            KerykeionError::InternalError(format!(
                "validated native profile projection failed: {error}"
            ))
        })?;
    // Keep raw mapping insertion order after canonical scalar admission.
    profile.meta = get(&values, "meta")
        .filter(|v| !matches!(v, RawJson::Null))
        .cloned();
    if let RawJson::Object(input) = input {
        profile.input.extra = get(input, "extra")
            .filter(|v| !matches!(v, RawJson::Null))
            .cloned();
    }
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_array_is_not_a_recipe_and_nested_order_is_canonical() {
        let error = parse(r#"{"name":"ada","input":[]}"#).unwrap_err();
        assert_eq!(
            error.to_string(),
            "invalid input at input: Input should be an object"
        );
        let error = parse(r#"{"name":"ada","input":{"lat":"oops","name":1}}"#).unwrap_err();
        assert_eq!(
            error.to_string(),
            "invalid input at input.name: Input should be a valid string"
        );
        let error = parse(r#"{"name":"ada","input":{"name":1,"unknown":1}}"#).unwrap_err();
        assert_eq!(
            error.to_string(),
            "invalid input at input.unknown: Extra inputs are not permitted"
        );
    }

    #[test]
    fn admitted_metadata_and_extra_keep_original_nested_key_order() {
        let profile = parse(
            r#"{"name":"ada","input":{"extra":{"z":{"y":1,"a":2},"a":3}},"meta":{"z":1,"a":2}}"#,
        )
        .unwrap();
        let RawJson::Object(meta) = profile.meta.unwrap() else {
            panic!("mapping");
        };
        assert_eq!(meta[0].0, "z");
        let RawJson::Object(extra) = profile.input.extra.unwrap() else {
            panic!("mapping");
        };
        assert_eq!(extra[0].0, "z");
        let RawJson::Object(nested) = &extra[0].1 else {
            panic!("nested mapping");
        };
        assert_eq!(nested[0].0, "y");
    }

    #[test]
    fn admitted_json_scalars_are_normalized_before_typed_projection() {
        let profile = parse(r#"{"kerykeion_profile":"2","name":"ada","input":{"seconds":"1.0","lat":true,"online":"on","is_dst":"n"},"future":true}"#).unwrap();
        assert_eq!(profile.kerykeion_profile, 2);
        assert_eq!(profile.input.seconds, Some(1));
        assert_eq!(profile.input.lat, Some(1.0));
        assert_eq!(profile.input.online, Some(true));
        assert_eq!(profile.input.is_dst, Some(false));
        assert!(parse(r#"{"name":"ada","input":{"seconds":"1e2"}}"#).is_err());
    }
}
