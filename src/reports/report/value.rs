//! One-pass typed report-data conversion from canonical native model fields.
//!
//! This serializer only projects data; it has no methods, globals or callable
//! values. Stored integers retain exact decimal text in consumed display fields.

use serde::Serialize;
use serde::ser::{
    self, SerializeMap, SerializeSeq, SerializeStruct, SerializeStructVariant, SerializeTuple,
    SerializeTupleStruct, SerializeTupleVariant,
};
use std::collections::BTreeMap;

/// Native values needed by model-independent report presentation.
#[derive(Clone, Debug)]
pub enum Value {
    /// An absent optional value.
    None,
    /// A boolean flag.
    Bool(bool),
    /// A signed integer without narrowing.
    Signed(i128),
    /// An unsigned integer without narrowing.
    Unsigned(u128),
    /// A supplied plain integer retained beyond fixed native storage domains.
    /// Stored-model adapters construct this category directly; the report uses
    /// exact decimal formatting and integer equality, without float projection.
    /// General arithmetic and nonempty numeric formats are not introduced.
    Integer(bigdecimal::num_bigint::BigInt),
    /// A floating value, including NaN and infinity.
    Float(f64),
    /// Native UTF-8 text.
    Text(String),
    /// Ordered sequence entries.
    List(Vec<Value>),
    /// Native structure fields; access order belongs to the report kernel.
    Object(BTreeMap<String, Value>),
}

/// Project a serializable native model without JSON's nonfinite float loss.
///
/// Built-in models use their established field/enum/datetime serialization
/// declarations. Serialization failures are returned, never fabricated values.
pub fn project<T: Serialize + ?Sized>(model: &T) -> Result<Value, serde_json::Error> {
    model.serialize(Serializer)
}

/// Project an admitted lossless document into the existing report primitives.
/// Keep arbitrary signed integers exact; container keys carry no schema or
/// rendering order. Field/default admission belongs to the model's reader.
pub(super) fn stored_document(value: &crate::foundation::json::Value) -> Value {
    use crate::foundation::json::Value as Raw;
    match value {
        Raw::Null => Value::None,
        Raw::Bool(value) => Value::Bool(*value),
        Raw::Integer(value) => Value::Integer(value.clone()),
        Raw::Number(value) => {
            if let Some(value) = value.as_i64() {
                Value::Signed(value.into())
            } else if let Some(value) = value.as_u64() {
                Value::Unsigned(value.into())
            } else {
                Value::Float(value.as_f64().expect("admitted JSON number"))
            }
        }
        Raw::String(value) => Value::Text(value.clone()),
        Raw::Array(values) => Value::List(values.iter().map(stored_document).collect()),
        Raw::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(name, value)| (name.clone(), stored_document(value)))
                .collect(),
        ),
    }
}

/// Scalar/container projector; it owns no rendering or model selection policy.
struct Serializer;

macro_rules! scalar {
    ($method:ident, $ty:ty, $variant:ident) => {
        fn $method(self, value: $ty) -> Result<Value, Self::Error> {
            Ok(Value::$variant(value.into()))
        }
    };
}

impl ser::Serializer for Serializer {
    type Ok = Value;
    type Error = serde_json::Error;
    type SerializeSeq = Sequence;
    type SerializeTuple = Sequence;
    type SerializeTupleStruct = Sequence;
    type SerializeTupleVariant = Sequence;
    type SerializeMap = Fields;
    type SerializeStruct = Fields;
    type SerializeStructVariant = Fields;
    scalar!(serialize_bool, bool, Bool);
    scalar!(serialize_i8, i8, Signed);
    scalar!(serialize_i16, i16, Signed);
    scalar!(serialize_i32, i32, Signed);
    scalar!(serialize_i64, i64, Signed);
    scalar!(serialize_i128, i128, Signed);
    scalar!(serialize_u8, u8, Unsigned);
    scalar!(serialize_u16, u16, Unsigned);
    scalar!(serialize_u32, u32, Unsigned);
    scalar!(serialize_u64, u64, Unsigned);
    scalar!(serialize_u128, u128, Unsigned);
    scalar!(serialize_f32, f32, Float);
    scalar!(serialize_f64, f64, Float);
    fn serialize_char(self, value: char) -> Result<Value, Self::Error> {
        Ok(Value::Text(value.to_string()))
    }
    fn serialize_str(self, value: &str) -> Result<Value, Self::Error> {
        Ok(Value::Text(value.to_owned()))
    }
    fn serialize_bytes(self, value: &[u8]) -> Result<Value, Self::Error> {
        Ok(Value::List(
            value.iter().map(|v| Value::Unsigned((*v).into())).collect(),
        ))
    }
    fn serialize_none(self) -> Result<Value, Self::Error> {
        Ok(Value::None)
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Value, Self::Error> {
        project(value)
    }
    fn serialize_unit(self) -> Result<Value, Self::Error> {
        Ok(Value::None)
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<Value, Self::Error> {
        Ok(Value::None)
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        name: &'static str,
    ) -> Result<Value, Self::Error> {
        self.serialize_str(name)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<Value, Self::Error> {
        project(value)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        name: &'static str,
        value: &T,
    ) -> Result<Value, Self::Error> {
        Ok(Value::Object(BTreeMap::from([(
            name.to_owned(),
            project(value)?,
        )])))
    }
    fn serialize_seq(self, length: Option<usize>) -> Result<Sequence, Self::Error> {
        Ok(Sequence {
            values: Vec::with_capacity(length.unwrap_or(0)),
            variant: None,
        })
    }
    fn serialize_tuple(self, length: usize) -> Result<Sequence, Self::Error> {
        self.serialize_seq(Some(length))
    }
    fn serialize_tuple_struct(
        self,
        _: &'static str,
        length: usize,
    ) -> Result<Sequence, Self::Error> {
        self.serialize_seq(Some(length))
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        name: &'static str,
        length: usize,
    ) -> Result<Sequence, Self::Error> {
        Ok(Sequence {
            values: Vec::with_capacity(length),
            variant: Some(name),
        })
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Fields, Self::Error> {
        Ok(Fields::new(None))
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Fields, Self::Error> {
        Ok(Fields::new(None))
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        name: &'static str,
        _: usize,
    ) -> Result<Fields, Self::Error> {
        Ok(Fields::new(Some(name)))
    }
}

/// Ordered sequence projection, optionally wrapped by an enum variant.
struct Sequence {
    values: Vec<Value>,
    variant: Option<&'static str>,
}
impl SerializeSeq for Sequence {
    type Ok = Value;
    type Error = serde_json::Error;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Self::Error> {
        self.values.push(project(value)?);
        Ok(())
    }
    fn end(self) -> Result<Value, Self::Error> {
        let value = Value::List(self.values);
        Ok(self.variant.map_or_else(
            || value.clone(),
            |name| Value::Object(BTreeMap::from([(name.to_owned(), value.clone())])),
        ))
    }
}
macro_rules! sequence {
    ($trait:ident, $method:ident) => {
        impl $trait for Sequence {
            type Ok = Value;
            type Error = serde_json::Error;
            fn $method<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Self::Error> {
                SerializeSeq::serialize_element(self, value)
            }
            fn end(self) -> Result<Value, Self::Error> {
                SerializeSeq::end(self)
            }
        }
    };
}
sequence!(SerializeTuple, serialize_element);
sequence!(SerializeTupleStruct, serialize_field);
sequence!(SerializeTupleVariant, serialize_field);

/// Structure/map projection with one pending map key.
struct Fields {
    values: BTreeMap<String, Value>,
    key: Option<String>,
    variant: Option<&'static str>,
}
impl Fields {
    fn new(variant: Option<&'static str>) -> Self {
        Self {
            values: BTreeMap::new(),
            key: None,
            variant,
        }
    }
}
impl SerializeMap for Fields {
    type Ok = Value;
    type Error = serde_json::Error;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Self::Error> {
        self.key = Some(match project(key)? {
            Value::Text(v) => v,
            Value::Signed(v) => v.to_string(),
            Value::Unsigned(v) => v.to_string(),
            _ => return Err(ser::Error::custom("native report field key is not scalar")),
        });
        Ok(())
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Self::Error> {
        let key = self
            .key
            .take()
            .ok_or_else(|| ser::Error::custom("missing native report field key"))?;
        self.values.insert(key, project(value)?);
        Ok(())
    }
    fn end(self) -> Result<Value, Self::Error> {
        let value = Value::Object(self.values);
        Ok(self.variant.map_or_else(
            || value.clone(),
            |name| Value::Object(BTreeMap::from([(name.to_owned(), value.clone())])),
        ))
    }
}
impl SerializeStruct for Fields {
    type Ok = Value;
    type Error = serde_json::Error;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        self.values.insert(key.to_owned(), project(value)?);
        Ok(())
    }
    fn end(self) -> Result<Value, Self::Error> {
        SerializeMap::end(self)
    }
}
impl SerializeStructVariant for Fields {
    type Ok = Value;
    type Error = serde_json::Error;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        SerializeStruct::serialize_field(self, key, value)
    }
    fn end(self) -> Result<Value, Self::Error> {
        SerializeMap::end(self)
    }
}

fn json(value: Value) -> Result<serde_json::Value, serde_json::Error> {
    use serde::ser::Error;
    Ok(match value {
        Value::None => serde_json::Value::Null,
        Value::Bool(value) => serde_json::Value::Bool(value),
        Value::Signed(value) => i64::try_from(value).map_or_else(
            |_| serde_json::Value::String(value.to_string()),
            serde_json::Value::from,
        ),
        Value::Unsigned(value) => u64::try_from(value).map_or_else(
            |_| serde_json::Value::String(value.to_string()),
            serde_json::Value::from,
        ),
        Value::Integer(value) => serde_json::Value::String(value.to_string()),
        Value::Float(value) => serde_json::Value::Number(
            serde_json::Number::from_f64(value)
                .ok_or_else(|| serde_json::Error::custom("report numbers must be finite"))?,
        ),
        Value::Text(value) => serde_json::Value::String(value),
        Value::List(values) => {
            serde_json::Value::Array(values.into_iter().map(json).collect::<Result<_, _>>()?)
        }
        Value::Object(fields) => serde_json::Value::Object(
            fields
                .into_iter()
                .map(|(name, value)| Ok((name, json(value)?)))
                .collect::<Result<_, serde_json::Error>>()?,
        ),
    })
}

pub(super) fn read<T: serde::de::DeserializeOwned>(
    model: &(impl Serialize + ?Sized),
) -> Result<T, super::table::TableError> {
    project(model)
        .and_then(json)
        .and_then(serde_json::from_value)
        .map_err(|_| super::table::TableError::InvalidModel)
}
pub(super) fn read_stored<T: serde::de::DeserializeOwned>(
    model: &crate::foundation::json::Value,
) -> Result<T, super::table::TableError> {
    json(stored_document(model))
        .and_then(serde_json::from_value)
        .map_err(|_| super::table::TableError::InvalidModel)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projection_retains_nonfinite_and_unsigned_values() {
        let Value::List(values) = project(&[f64::NAN, f64::INFINITY]).unwrap() else {
            panic!("list")
        };
        assert!(matches!(values[0], Value::Float(v) if v.is_nan()));
        assert!(matches!(values[1], Value::Float(v) if v.is_infinite()));
        assert!(matches!(
            project(&u128::MAX).unwrap(),
            Value::Unsigned(u128::MAX)
        ));
    }
}
