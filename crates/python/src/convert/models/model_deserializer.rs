//! Direct serde input over canonical public fields and intrinsic containers.
//!
//! This adapter ends at typed data extraction. It invokes no serializer, model
//! metadata descriptor, Python arithmetic or Core policy over Python objects.

use pyo3::exceptions::{PyAttributeError, PyTypeError};
use pyo3::prelude::*;
use pyo3::types::iter::BoundDictIterator;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyList, PyString, PyTuple};
use serde::de::{self, DeserializeSeed, EnumAccess, MapAccess, SeqAccess, VariantAccess, Visitor};
use serde::{Deserialize, Deserializer, forward_to_deserialize_any};
use std::fmt;

/// Extraction failures retain the original Python exception; serde shape and
/// type failures become clear boundary TypeErrors without rewriting that cause.
#[derive(Debug)]
pub(super) enum Error {
    Python(PyErr),
    Shape(String),
}

impl Error {
    pub(super) fn into_pyerr(self) -> PyErr {
        match self {
            Self::Python(error) => error,
            Self::Shape(message) => PyTypeError::new_err(message),
        }
    }
}

impl From<PyErr> for Error {
    fn from(error: PyErr) -> Self {
        Self::Python(error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Python(_) => formatter.write_str("public model field extraction failed"),
            Self::Shape(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for Error {}

impl de::Error for Error {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self::Shape(message.to_string())
    }
}

/// One current public object and its immutable declaration identity. Canonical
/// Pydantic fields use ordinary object lookup directly, avoiding the inherited
/// missing-attribute hook on every successful read. Subclasses keep normal
/// dispatch. A missing field falls back to that same normal path so Pydantic's
/// original attribute error, including its exception context, is preserved.
pub(crate) struct PublicFieldReader<'py> {
    value: Bound<'py, PyAny>,
    exact_canonical: bool,
}

impl<'py> PublicFieldReader<'py> {
    /// Capture declaration identity once; the model stays live for this call.
    pub(crate) fn new(value: Bound<'py, PyAny>) -> PyResult<Self> {
        Ok(Self {
            exact_canonical: super::exact_canonical_type(&value)?,
            value,
        })
    }

    /// Read one current public field using its immutable Python string key.
    pub(crate) fn read(&self, attribute: &Py<PyString>) -> PyResult<Bound<'py, PyAny>> {
        let py = self.value.py();
        let attribute = attribute.bind(py);
        if !self.exact_canonical {
            return self.value.getattr(attribute);
        }
        // SAFETY: both references are live, the key is a Python string and the
        // stable ABI returns one owned reference or a pending Python exception.
        match unsafe {
            Bound::from_owned_ptr_or_err(
                py,
                pyo3::ffi::PyObject_GenericGetAttr(self.value.as_ptr(), attribute.as_ptr()),
            )
        } {
            Err(error) if error.is_instance_of::<PyAttributeError>(py) => {
                self.value.getattr(attribute)
            }
            result => result,
        }
    }
}

/// One live boundary value, never retained beyond the enclosing extraction.
pub(super) struct PublicModel<'py> {
    value: Bound<'py, PyAny>,
    attributes: Option<&'static [super::ModelAttribute]>,
}

impl<'py> PublicModel<'py> {
    pub(super) fn new(value: Bound<'py, PyAny>) -> Self {
        Self {
            value,
            attributes: None,
        }
    }

    pub(super) fn with_attributes(
        value: Bound<'py, PyAny>,
        attributes: &'static [super::ModelAttribute],
    ) -> Self {
        Self {
            value,
            attributes: Some(attributes),
        }
    }

    fn sequence(self) -> Result<Sequence<'py>, Error> {
        let values = if let Ok(list) = self.value.cast::<PyList>() {
            SequenceValues::List(list.clone())
        } else if let Ok(tuple) = self.value.cast::<PyTuple>() {
            SequenceValues::Tuple(tuple.clone())
        } else {
            return Err(Error::Shape("expected a list or tuple".into()));
        };
        Ok(Sequence { values, index: 0 })
    }

    fn mapping(self) -> Result<Mapping<'py>, Error> {
        let source = if let Ok(dictionary) = self.value.cast::<PyDict>() {
            MapSource::Dictionary(dictionary.iter())
        } else {
            let names = match self.attributes {
                Some(attributes) => Some(attributes),
                None => super::declared_attributes(&self.value)?,
            }
            .ok_or_else(|| {
                Error::Shape("expected a canonical public model or dictionary".into())
            })?;
            MapSource::Model {
                value: PublicFieldReader::new(self.value)?,
                names: names.iter(),
            }
        };
        Ok(Mapping {
            source,
            pending: None,
        })
    }
}

impl<'de, 'py> Deserializer<'de> for PublicModel<'py> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        let value = &self.value;
        if value.is_none() {
            visitor.visit_unit()
        } else if value.is_instance_of::<PyBool>() {
            visitor.visit_bool(value.extract()?)
        } else if let Ok(text) = value.cast::<PyString>() {
            visitor.visit_str(text.to_str()?)
        } else if value.is_instance_of::<PyInt>() {
            match value.extract::<i64>() {
                Ok(integer) => visitor.visit_i64(integer),
                Err(_) => visitor.visit_u64(value.extract()?),
            }
        } else if value.is_instance_of::<PyFloat>() {
            let number = value.extract::<f64>()?;
            if !number.is_finite() {
                return Err(Error::Shape("model numbers must be finite".into()));
            }
            visitor.visit_f64(number)
        } else if value.is_instance_of::<PyList>() || value.is_instance_of::<PyTuple>() {
            self.deserialize_seq(visitor)
        } else {
            self.deserialize_map(visitor)
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if self.value.is_none() {
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        let mut sequence = self.sequence()?;
        let result = visitor.visit_seq(&mut sequence)?;
        if sequence.remaining() != 0 {
            return Err(Error::Shape("unexpected trailing sequence elements".into()));
        }
        Ok(result)
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.deserialize_seq(visitor)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        len: usize,
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.deserialize_tuple(len, visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        let mut mapping = self.mapping()?;
        let result = visitor.visit_map(&mut mapping)?;
        if mapping.pending.is_some() || mapping.remaining() != 0 {
            return Err(Error::Shape("unexpected trailing map entries".into()));
        }
        Ok(result)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        if self.attributes.is_none()
            && !self.value.is_instance_of::<PyDict>()
            && let Some((attributes, indices)) = super::struct_projection(&self.value, fields)?
        {
            // The derived visitor retains its original field deserializers;
            // only repeated string-key dispatch is removed from this boundary.
            let mut values = StructValues {
                value: PublicFieldReader::new(self.value)?,
                attributes,
                indices,
                index: 0,
            };
            let result = visitor.visit_seq(&mut values)?;
            if values.index != values.indices.len() {
                return Err(Error::Shape("unexpected trailing map entries".into()));
            }
            return Ok(result);
        }
        self.deserialize_map(visitor)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        if let Ok(text) = self.value.cast::<PyString>() {
            return visitor.visit_enum(EnumValue {
                name: text.to_str()?,
                value: None,
            });
        }
        let mut mapping = self.mapping()?;
        if mapping.remaining() != 1 {
            return Err(Error::Shape(
                "expected an enum string or single-key map".into(),
            ));
        }
        let name = mapping
            .next_key::<String>()?
            .ok_or_else(|| Error::Shape("expected an enum variant".into()))?;
        visitor.visit_enum(EnumValue {
            name: &name,
            value: mapping.pending.take(),
        })
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_unit()
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct identifier
    }
}

/// Current public field values in the native struct's declared order.
struct StructValues<'py> {
    value: PublicFieldReader<'py>,
    attributes: &'static [super::ModelAttribute],
    indices: std::sync::Arc<[usize]>,
    index: usize,
}

impl<'de> SeqAccess<'de> for StructValues<'_> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Error> {
        let Some(index) = self.indices.get(self.index) else {
            return Ok(None);
        };
        self.index += 1;
        seed.deserialize(PublicModel::new(
            self.value.read(&self.attributes[*index].1)?,
        ))
        .map(Some)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.indices.len() - self.index)
    }
}

enum SequenceValues<'py> {
    List(Bound<'py, PyList>),
    Tuple(Bound<'py, PyTuple>),
}

struct Sequence<'py> {
    values: SequenceValues<'py>,
    index: usize,
}

impl Sequence<'_> {
    fn remaining(&self) -> usize {
        let length = match &self.values {
            SequenceValues::List(values) => values.len(),
            SequenceValues::Tuple(values) => values.len(),
        };
        length.saturating_sub(self.index)
    }
}

impl<'de> SeqAccess<'de> for Sequence<'_> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Error> {
        if self.remaining() == 0 {
            return Ok(None);
        }
        let value = match &self.values {
            SequenceValues::List(values) => values.get_item(self.index)?,
            SequenceValues::Tuple(values) => values.get_item(self.index)?,
        };
        self.index += 1;
        seed.deserialize(PublicModel::new(value)).map(Some)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.remaining())
    }
}

enum MapSource<'py> {
    Dictionary(BoundDictIterator<'py>),
    Model {
        value: PublicFieldReader<'py>,
        names: std::slice::Iter<'static, super::ModelAttribute>,
    },
}

struct Mapping<'py> {
    source: MapSource<'py>,
    pending: Option<Bound<'py, PyAny>>,
}

impl Mapping<'_> {
    fn remaining(&self) -> usize {
        match &self.source {
            MapSource::Dictionary(values) => values.size_hint().0,
            MapSource::Model { names, .. } => names.len(),
        }
    }
}

impl<'de> MapAccess<'de> for Mapping<'_> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Error> {
        match &mut self.source {
            MapSource::Dictionary(values) => match values.next() {
                Some((key, value)) => {
                    let key = key.cast::<PyString>().map_err(|_| {
                        Error::Shape("model dictionary keys must be strings".into())
                    })?;
                    self.pending = Some(value);
                    seed.deserialize(MapKey(key.to_str()?)).map(Some)
                }
                None => Ok(None),
            },
            MapSource::Model { value, names } => match names.next() {
                Some((name, attribute)) => {
                    self.pending = Some(value.read(attribute)?);
                    seed.deserialize(de::value::BorrowedStrDeserializer::<Error>::new(name))
                        .map(Some)
                }
                None => Ok(None),
            },
        }
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Error> {
        let value = self
            .pending
            .take()
            .ok_or_else(|| Error::Shape("map value requested before its key".into()))?;
        seed.deserialize(PublicModel::new(value))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.remaining())
    }
}

/// String keys retain JSON's typed-key conversion without constructing a DOM.
struct MapKey<'a>(&'a str);

macro_rules! key_number {
    ($($method:ident $number:ident $visit:ident;)*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            // JSON map keys previously used this same scalar parser. Retain
            // its grammar and integer/float admission without a Value tree.
            if !matches!(self.0.as_bytes().first(), Some(b'0'..=b'9' | b'-'))
                || self.0.as_bytes().last().is_some_and(u8::is_ascii_whitespace)
            {
                return Err(Error::Shape("invalid numeric map key".into()));
            }
            // Complete parsing into an owned scalar before invoking the outer
            // visitor: its output cannot borrow the temporary key text.
            let number: $number = serde_json::from_str(self.0)
                .map_err(|error| Error::Shape(error.to_string()))?;
            visitor.$visit(number)
        }
    )*};
}

impl<'de> Deserializer<'de> for MapKey<'_> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_str(self.0)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_enum(de::value::StrDeserializer::<Error>::new(self.0))
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.0 {
            "true" => visitor.visit_bool(true),
            "false" => visitor.visit_bool(false),
            _ => Err(Error::Shape("invalid boolean map key".into())),
        }
    }

    key_number! {
        deserialize_i8 i8 visit_i8;
        deserialize_i16 i16 visit_i16;
        deserialize_i32 i32 visit_i32;
        deserialize_i64 i64 visit_i64;
        deserialize_i128 i128 visit_i128;
        deserialize_u8 u8 visit_u8;
        deserialize_u16 u16 visit_u16;
        deserialize_u32 u32 visit_u32;
        deserialize_u64 u64 visit_u64;
        deserialize_u128 u128 visit_u128;
        deserialize_f32 f32 visit_f32;
        deserialize_f64 f64 visit_f64;
    }

    forward_to_deserialize_any! {
        char str string bytes byte_buf unit unit_struct seq tuple tuple_struct
        map struct identifier ignored_any
    }
}

/// Variant names are borrowed for one visitor call; no model value is cached.
struct EnumValue<'name, 'py> {
    name: &'name str,
    value: Option<Bound<'py, PyAny>>,
}

impl<'de, 'name, 'py> EnumAccess<'de> for EnumValue<'name, 'py> {
    type Error = Error;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self), Error> {
        let variant = seed.deserialize(de::value::StrDeserializer::<Error>::new(self.name))?;
        Ok((variant, self))
    }
}

impl<'de> VariantAccess<'de> for EnumValue<'_, '_> {
    type Error = Error;

    fn unit_variant(self) -> Result<(), Error> {
        match self.value {
            None => Ok(()),
            Some(value) => <()>::deserialize(PublicModel::new(value)),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Error> {
        let value = self
            .value
            .ok_or_else(|| Error::Shape("expected a newtype variant value".into()))?;
        seed.deserialize(PublicModel::new(value))
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, visitor: V) -> Result<V::Value, Error> {
        let value = self
            .value
            .ok_or_else(|| Error::Shape("expected a tuple variant value".into()))?;
        PublicModel::new(value).deserialize_seq(visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        let value = self
            .value
            .ok_or_else(|| Error::Shape("expected a struct variant value".into()))?;
        PublicModel::new(value).deserialize_map(visitor)
    }
}

#[cfg(test)]
mod tests;
