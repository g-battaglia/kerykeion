//! Serde projection of native records into the dictionaries Pydantic validates.
//!
//! Values and containers match `pythonize`. Struct field names are immutable
//! Rust declarations, so each name keeps one interned Python key per thread
//! instead of allocating and hashing a new string for every projected field.

use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyString, PyTuple};
use pythonize::{PythonizeError, Pythonizer};
use serde::ser::{
    Serialize, SerializeMap, SerializeSeq, SerializeStruct, SerializeStructVariant, SerializeTuple,
    SerializeTupleStruct, SerializeTupleVariant, Serializer,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

type Result<T> = std::result::Result<T, PythonizeError>;

/// Mix the native addresses and lengths identifying immutable declarations.
/// No caller-controlled value is ever hashed.
#[derive(Default)]
pub(super) struct AddressHasher(u64);

impl Hasher for AddressHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.write_usize(usize::from(*byte));
        }
    }

    fn write_usize(&mut self, word: usize) {
        self.0 = (self.0.rotate_left(5) ^ word as u64).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

/// Map keyed only by addresses and lengths of live immutable declarations.
pub(super) type AddressMap<Key, Value> = HashMap<Key, Value, BuildHasherDefault<AddressHasher>>;

/// Static name identity to its interned key. Length separates shared prefixes.
type FieldKeys = AddressMap<(usize, usize), Py<PyString>>;

thread_local! {
    /// Bounded by the record declarations compiled into the extension.
    static FIELD_KEYS: RefCell<FieldKeys> = RefCell::new(FieldKeys::default());
}

/// Return the interned Python key of one static field name.
fn field_key<'py>(py: Python<'py>, name: &'static str) -> Bound<'py, PyString> {
    // Creating a string neither runs Python code nor triggers a collection, so
    // the borrow can never be entered again before it ends.
    FIELD_KEYS.with_borrow_mut(|keys| {
        keys.entry((name.as_ptr() as usize, name.len()))
            .or_insert_with(|| PyString::intern(py, name).unbind())
            .bind(py)
            .clone()
    })
}

/// Convert one native record or value for a public model validator.
pub(crate) fn project<'py, T: Serialize + ?Sized>(
    py: Python<'py>,
    value: &T,
) -> Result<Bound<'py, PyAny>> {
    value.serialize(Projector { py })
}

/// Serializer retaining `pythonize` scalars with shared struct keys.
#[derive(Clone, Copy)]
struct Projector<'py> {
    py: Python<'py>,
}

/// Lists and tuples collected before their Python container is allocated.
struct Elements<'py> {
    py: Python<'py>,
    items: Vec<Bound<'py, PyAny>>,
}

/// Struct fields or map entries inserted in declaration order.
struct Fields<'py> {
    values: Bound<'py, PyDict>,
    pending_key: Option<Bound<'py, PyAny>>,
}

/// One externally tagged variant around its converted contents.
struct Variant<'py, Contents> {
    name: &'static str,
    contents: Contents,
    py: Python<'py>,
}

impl<'py> Projector<'py> {
    fn elements(self, length: usize) -> Elements<'py> {
        Elements {
            py: self.py,
            items: Vec::with_capacity(length),
        }
    }

    fn fields(self) -> Fields<'py> {
        Fields {
            values: PyDict::new(self.py),
            pending_key: None,
        }
    }
}

/// Wrap variant contents in their single-key dictionary.
fn tagged<'py>(
    py: Python<'py>,
    name: &'static str,
    contents: Bound<'py, PyAny>,
) -> Result<Bound<'py, PyAny>> {
    let values = PyDict::new(py);
    values.set_item(field_key(py, name), contents)?;
    Ok(values.into_any())
}

macro_rules! scalars {
    ($($method:ident: $scalar:ty,)*) => {$(
        fn $method(self, value: $scalar) -> Result<Self::Ok> {
            Pythonizer::new(self.py).$method(value)
        }
    )*};
}

impl<'py> Serializer for Projector<'py> {
    type Ok = Bound<'py, PyAny>;
    type Error = PythonizeError;
    type SerializeSeq = Elements<'py>;
    type SerializeTuple = Elements<'py>;
    type SerializeTupleStruct = Elements<'py>;
    type SerializeTupleVariant = Variant<'py, Elements<'py>>;
    type SerializeMap = Fields<'py>;
    type SerializeStruct = Fields<'py>;
    type SerializeStructVariant = Variant<'py, Fields<'py>>;

    scalars! {
        serialize_bool: bool,
        serialize_i8: i8,
        serialize_i16: i16,
        serialize_i32: i32,
        serialize_i64: i64,
        serialize_i128: i128,
        serialize_u8: u8,
        serialize_u16: u16,
        serialize_u32: u32,
        serialize_u64: u64,
        serialize_u128: u128,
        serialize_f32: f32,
        serialize_f64: f64,
        serialize_char: char,
        serialize_str: &str,
        serialize_bytes: &[u8],
    }

    fn serialize_none(self) -> Result<Self::Ok> {
        Ok(self.py.None().into_bound(self.py))
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Self::Ok> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<Self::Ok> {
        self.serialize_none()
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<Self::Ok> {
        self.serialize_none()
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<Self::Ok> {
        // Values keep their own string object, exactly as before.
        self.serialize_str(variant)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<Self::Ok> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<Self::Ok> {
        tagged(self.py, variant, value.serialize(self)?)
    }

    fn serialize_seq(self, length: Option<usize>) -> Result<Self::SerializeSeq> {
        Ok(self.elements(length.unwrap_or(0)))
    }

    fn serialize_tuple(self, length: usize) -> Result<Self::SerializeTuple> {
        Ok(self.elements(length))
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        length: usize,
    ) -> Result<Self::SerializeTupleStruct> {
        Ok(self.elements(length))
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        length: usize,
    ) -> Result<Self::SerializeTupleVariant> {
        Ok(Variant {
            name: variant,
            contents: self.elements(length),
            py: self.py,
        })
    }

    fn serialize_map(self, _length: Option<usize>) -> Result<Self::SerializeMap> {
        Ok(self.fields())
    }

    fn serialize_struct(self, _name: &'static str, _length: usize) -> Result<Fields<'py>> {
        Ok(self.fields())
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        _length: usize,
    ) -> Result<Self::SerializeStructVariant> {
        Ok(Variant {
            name: variant,
            contents: self.fields(),
            py: self.py,
        })
    }
}

impl<'py> SerializeSeq for Elements<'py> {
    type Ok = Bound<'py, PyAny>;
    type Error = PythonizeError;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        self.items.push(project(self.py, value)?);
        Ok(())
    }

    fn end(self) -> Result<Self::Ok> {
        Ok(PyList::new(self.py, self.items)?.into_any())
    }
}

impl<'py> SerializeTuple for Elements<'py> {
    type Ok = Bound<'py, PyAny>;
    type Error = PythonizeError;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<Self::Ok> {
        Ok(PyTuple::new(self.py, self.items)?.into_any())
    }
}

impl<'py> SerializeTupleStruct for Elements<'py> {
    type Ok = Bound<'py, PyAny>;
    type Error = PythonizeError;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<Self::Ok> {
        SerializeTuple::end(self)
    }
}

impl<'py> SerializeTupleVariant for Variant<'py, Elements<'py>> {
    type Ok = Bound<'py, PyAny>;
    type Error = PythonizeError;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        SerializeSeq::serialize_element(&mut self.contents, value)
    }

    fn end(self) -> Result<Self::Ok> {
        tagged(self.py, self.name, SerializeTuple::end(self.contents)?)
    }
}

impl<'py> SerializeMap for Fields<'py> {
    type Ok = Bound<'py, PyAny>;
    type Error = PythonizeError;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<()> {
        // Map keys are data rather than declarations and are never retained.
        self.pending_key = Some(project(self.values.py(), key)?);
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<()> {
        let key = self
            .pending_key
            .take()
            .expect("serde serializes every map key before its value");
        self.values
            .set_item(key, project(self.values.py(), value)?)?;
        Ok(())
    }

    fn end(self) -> Result<Self::Ok> {
        Ok(self.values.into_any())
    }
}

impl<'py> SerializeStruct for Fields<'py> {
    type Ok = Bound<'py, PyAny>;
    type Error = PythonizeError;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        name: &'static str,
        value: &T,
    ) -> Result<()> {
        let py = self.values.py();
        self.values
            .set_item(field_key(py, name), project(py, value)?)?;
        Ok(())
    }

    fn end(self) -> Result<Self::Ok> {
        Ok(self.values.into_any())
    }
}

impl<'py> SerializeStructVariant for Variant<'py, Fields<'py>> {
    type Ok = Bound<'py, PyAny>;
    type Error = PythonizeError;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        name: &'static str,
        value: &T,
    ) -> Result<()> {
        SerializeStruct::serialize_field(&mut self.contents, name, value)
    }

    fn end(self) -> Result<Self::Ok> {
        tagged(self.py, self.name, SerializeStruct::end(self.contents)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(serde::Serialize)]
    struct Unit;

    #[derive(serde::Serialize)]
    struct Pair(i64, f64);

    #[derive(serde::Serialize)]
    enum Choice {
        Plain,
        Wrapped(i32),
        Tuple(u8, bool),
        Record { inner: Option<char> },
    }

    #[derive(serde::Serialize)]
    struct Common {
        shared: &'static str,
    }

    #[derive(serde::Serialize)]
    struct Record<'value> {
        name: &'value str,
        negative_zero: f64,
        absent: Option<f64>,
        large: u64,
        unit: Unit,
        pair: Pair,
        fixed: (i8, u16),
        choices: Vec<Choice>,
        table: BTreeMap<i32, Vec<f64>>,
        document: serde_json::Value,
        #[serde(flatten)]
        common: Common,
    }

    /// Python type names and representations of a nested value, in order.
    fn description(value: &Bound<'_, PyAny>) -> String {
        let mut text = format!("{}:{}", value.get_type(), value.repr().unwrap());
        if let Ok(fields) = value.cast::<PyDict>() {
            for (key, value) in fields.iter() {
                text += &format!("[{}={}]", description(&key), description(&value));
            }
        }
        text
    }

    #[test]
    fn projection_matches_pythonize_and_reuses_only_declared_keys() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let record = Record {
                name: "Sun ♌",
                negative_zero: -0.0,
                absent: None,
                large: u64::MAX,
                unit: Unit,
                pair: Pair(-3, f64::NAN),
                fixed: (-1, 9),
                choices: vec![
                    Choice::Plain,
                    Choice::Wrapped(4),
                    Choice::Tuple(1, true),
                    Choice::Record { inner: Some('x') },
                ],
                table: BTreeMap::from([(2, vec![0.1]), (-1, vec![])]),
                document: serde_json::json!({"a": [1, 2.5, null, "text"], "b": {}}),
                common: Common { shared: "value" },
            };
            let expected = pythonize::pythonize(py, &record).unwrap();
            for _ in 0..2 {
                assert_eq!(
                    description(&project(py, &record).unwrap()),
                    description(&expected)
                );
            }
            let common = Common { shared: "value" };
            let [first, second] = [(); 2].map(|()| {
                project(py, &common)
                    .unwrap()
                    .cast_into::<PyDict>()
                    .unwrap()
                    .iter()
                    .next()
                    .unwrap()
            });
            assert!(first.0.is(&second.0));
            assert!(first.0.is(&PyString::intern(py, "shared")));
        });
    }
}
