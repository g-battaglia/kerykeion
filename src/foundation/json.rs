//! Ordered JSON for configuration and typed model validation.
//!
//! The standard decoder retains object order and exact integers. Model
//! validation, merging and file access belong to the calling services.

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use std::fmt;

/// A raw value cannot be represented by the destination serde model boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectionError {
    /// The exact integer does not fit serde's i64/u64 number fields.
    IntegerCapacity,
}
impl fmt::Display for ProjectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::IntegerCapacity => {
                "native JSON projection exceeds exact i64/u64 integer capacity"
            }
        })
    }
}
impl std::error::Error for ProjectionError {}

/// Ordered JSON value; duplicate keys replace values at their first position.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Literal null.
    Null,
    /// Literal boolean.
    Bool(bool),
    /// Existing serde numeric token representation.
    Number(serde_json::Number),
    /// Arbitrary precision integer outside serde's exact integer representation.
    Integer(bigdecimal::num_bigint::BigInt),
    /// Decoded Unicode string.
    String(String),
    /// Original sequence order.
    Array(Vec<Value>),
    /// Original dictionary insertion order.
    Object(Vec<(String, Value)>),
}
impl Value {
    /// Convert at a typed serde boundary, refusing any unrepresentable value.
    /// Integers beyond serde's i64/u64 range cannot be converted without loss.
    /// The error preserves that distinction for callers choosing a typed model.
    pub fn value(&self) -> Result<serde_json::Value, ProjectionError> {
        Ok(match self {
            Self::Null => serde_json::Value::Null,
            Self::Bool(v) => serde_json::Value::Bool(*v),
            Self::Number(v) => serde_json::Value::Number(v.clone()),
            Self::String(v) => serde_json::Value::String(v.clone()),
            Self::Array(values) => {
                serde_json::Value::Array(values.iter().map(Self::value).collect::<Result<_, _>>()?)
            }
            Self::Object(values) => serde_json::Value::Object(
                values
                    .iter()
                    .map(|(key, value)| Ok((key.clone(), value.value()?)))
                    .collect::<Result<_, ProjectionError>>()?,
            ),
            Self::Integer(_) => return Err(ProjectionError::IntegerCapacity),
        })
    }
    /// Borrow the native f64 numeric projection at an actual typed field boundary.
    /// Integers whose magnitude exceeds the finite f64 range return None.
    pub fn as_f64(&self) -> Option<f64> {
        use bigdecimal::ToPrimitive;
        match self {
            Self::Number(v) => v.as_f64(),
            Self::Integer(v) => v.to_f64().filter(|v| v.is_finite()),
            _ => None,
        }
    }
    /// Wrap an existing typed/default value without another JSON parser.
    pub fn from_value(value: serde_json::Value) -> Self {
        match value {
            serde_json::Value::Null => Self::Null,
            serde_json::Value::Bool(value) => Self::Bool(value),
            serde_json::Value::Number(value) => Self::Number(value),
            serde_json::Value::String(value) => Self::String(value),
            serde_json::Value::Array(values) => {
                Self::Array(values.into_iter().map(Self::from_value).collect())
            }
            serde_json::Value::Object(values) => Self::Object(
                values
                    .into_iter()
                    .map(|(key, value)| (key, Self::from_value(value)))
                    .collect(),
            ),
        }
    }
}
/// Insert one original key, retaining its first position on replacement.
pub fn insert_ordered<K: PartialEq>(entries: &mut Vec<(K, Value)>, key: K, value: Value) {
    if let Some((_, current)) = entries.iter_mut().find(|(current, _)| current == &key) {
        *current = value;
    } else {
        entries.push((key, value));
    }
}
/// Serialize through the existing serde writer while preserving object order.
/// This projects admitted raw values only; no token parsing, schema admission,
/// numeric coercion or fallback occurs. Writer errors propagate unchanged.
impl serde::Serialize for Value {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::{SerializeMap, SerializeSeq};
        match self {
            Self::Null => serializer.serialize_unit(),
            Self::Bool(value) => serializer.serialize_bool(*value),
            Self::Number(value) => value.serialize(serializer),
            Self::Integer(_) => Err(serde::ser::Error::custom(ProjectionError::IntegerCapacity)),
            Self::String(value) => serializer.serialize_str(value),
            Self::Array(values) => {
                let mut sequence = serializer.serialize_seq(Some(values.len()))?;
                for value in values {
                    sequence.serialize_element(value)?;
                }
                sequence.end()
            }
            Self::Object(values) => {
                let mut mapping = serializer.serialize_map(Some(values.len()))?;
                for (key, value) in values {
                    mapping.serialize_entry(key, value)?;
                }
                mapping.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
        struct RawVisitor;
        impl<'de> Visitor<'de> for RawVisitor {
            type Value = Value;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON value")
            }
            fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                Ok(Value::Null)
            }
            fn visit_bool<E: serde::de::Error>(self, value: bool) -> Result<Self::Value, E> {
                Ok(Value::Bool(value))
            }
            fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<Self::Value, E> {
                Ok(Value::Number(value.into()))
            }
            fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<Self::Value, E> {
                Ok(Value::Number(value.into()))
            }
            fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<Self::Value, E> {
                serde_json::Number::from_f64(value)
                    .map(Value::Number)
                    .ok_or_else(|| E::custom("number out of range"))
            }
            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                Ok(Value::String(value.into()))
            }
            fn visit_string<E: serde::de::Error>(self, value: String) -> Result<Self::Value, E> {
                Ok(Value::String(value))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut values: A) -> Result<Self::Value, A::Error> {
                let mut result = Vec::new();
                while let Some(value) = values.next_element()? {
                    result.push(value);
                }
                Ok(Value::Array(result))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut values: A) -> Result<Self::Value, A::Error> {
                let mut result = Vec::new();
                while let Some((key, value)) = values.next_entry()? {
                    insert_ordered(&mut result, key, value);
                }
                Ok(Value::Object(result))
            }
        }
        decoder.deserialize_any(RawVisitor)
    }
}

/// Decode standard JSON while retaining object order and exact integer input.
///
/// Duplicate members keep their first position and last value. Integers beyond
/// signed or unsigned 64-bit remain available to typed consumers without
/// conversion through a float. Syntax errors carry serde_json's coordinates.
pub fn decode(text: &str) -> Result<Value, serde_json::Error> {
    project_raw(serde_json::from_str(text)?, 0)
}

/// Deserializes keys in source order without a map's key-sorting policy.
struct OrderedFields<'a>(Vec<(String, &'a serde_json::value::RawValue)>);

impl<'de> Deserialize<'de> for OrderedFields<'de> {
    fn deserialize<D: Deserializer<'de>>(parser: D) -> Result<Self, D::Error> {
        struct Fields;
        impl<'de> Visitor<'de> for Fields {
            type Value = OrderedFields<'de>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut source: A) -> Result<Self::Value, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = source.next_entry()? {
                    entries.push(entry);
                }
                Ok(OrderedFields(entries))
            }
        }
        parser.deserialize_map(Fields)
    }
}

// serde_json validates the grammar and supplies a borrowed slice for each
// value. Projecting the already parsed number token preserves large integers.
fn project_raw(
    value: &serde_json::value::RawValue,
    depth: usize,
) -> Result<Value, serde_json::Error> {
    use serde::de::Error as _;
    let text = value.get();
    if depth >= 128 && matches!(text.as_bytes().first(), Some(b'{' | b'[')) {
        return Err(serde_json::Error::custom(
            "JSON containers are nested more than 128 levels deep",
        ));
    }
    match text.as_bytes().first() {
        Some(b'{') => {
            let OrderedFields(fields) = serde_json::from_str(text)?;
            let mut entries = Vec::with_capacity(fields.len());
            for (key, field) in fields {
                insert_ordered(&mut entries, key, project_raw(field, depth + 1)?);
            }
            Ok(Value::Object(entries))
        }
        Some(b'[') => {
            let fields: Vec<&serde_json::value::RawValue> = serde_json::from_str(text)?;
            let entries = fields
                .into_iter()
                .map(|field| project_raw(field, depth + 1))
                .collect::<Result<_, _>>()?;
            Ok(Value::Array(entries))
        }
        Some(b'-' | b'0'..=b'9') if !text.contains(['.', 'e', 'E']) => {
            if let Ok(value) = text.parse::<i64>() {
                return Ok(Value::Number(value.into()));
            }
            if let Ok(value) = text.parse::<u64>() {
                return Ok(Value::Number(value.into()));
            }
            text.parse()
                .map(Value::Integer)
                .map_err(serde_json::Error::custom)
        }
        _ => serde_json::from_str(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_preserves_duplicate_order_and_exact_integers() {
        let integer = "100000000000000000000000000000000000000000000000001";
        let document = format!(r#"{{"b":1,"a":[-0.0,"\ud834\udd1e",{integer}],"b":2}}"#);
        let Value::Object(entries) = decode(&document).unwrap() else {
            panic!("expected a JSON object");
        };
        assert_eq!(
            entries
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>(),
            ["b", "a"]
        );
        assert_eq!(entries[0].1.value().unwrap(), serde_json::json!(2));
        let Value::Array(values) = &entries[1].1 else {
            panic!("expected a JSON array");
        };
        assert!(values[0].as_f64().unwrap().is_sign_negative());
        assert_eq!(values[1], Value::String("𝄞".into()));
        let Value::Integer(value) = &values[2] else {
            panic!("expected an exact wide integer");
        };
        assert_eq!(value.to_string(), integer);
        assert_eq!(values[2].value(), Err(ProjectionError::IntegerCapacity));
    }

    #[test]
    fn json_requires_standard_syntax_and_unicode_scalars() {
        for input in [
            "NaN",
            "Infinity",
            "-Infinity",
            "1e999",
            r#""\ud800""#,
            r#"{"\ud800":0}"#,
            "[1,]",
            "{} {}",
        ] {
            assert!(decode(input).is_err(), "{input}");
        }
        let error = decode("\n  !").unwrap_err();
        assert_eq!((error.line(), error.column()), (2, 3));
    }
}
