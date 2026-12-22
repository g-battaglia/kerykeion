//! Borrowed Source-field serialization of existing canonical chart containers.
//!
//! The original derived declaration remains the sole field owner. This adapter
//! intercepts only its root struct fields, removes the four native sidecars and
//! forwards every actual nested subject/analysis unchanged to the real serializer.
//! Legacy dated containers and direct generic native serialization stay unchanged.

use super::{AnySubject, DualChartData, SingleChartData};
use serde::{
    Serialize, Serializer,
    ser::{Error as _, SerializeStruct},
};

/// Borrow the original container and the count of its present private fields.
/// No model, collection, JSON value or alternate schema is constructed.
pub(super) struct SourceFields<'a, T: ?Sized> {
    value: &'a T,
    omitted: usize,
}

/// Retain the actual declaration and its derived optional-field count.
/// Its root serializer validates that exactly that many sidecars were omitted.
pub(super) fn fields<T: ?Sized>(value: &T, omitted: usize) -> SourceFields<'_, T> {
    SourceFields { value, omitted }
}

impl<T: Serialize + ?Sized> Serialize for SourceFields<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.value.serialize(FieldsSerializer {
            inner: serializer,
            omitted: self.omitted,
        })
    }
}

/// Apply the same borrowed Source profile to an enum's canonical single payload.
/// Nested models stay in their existing canonical storage and serialization.
pub(super) fn single<S: Serializer>(
    value: &SingleChartData<AnySubject>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    value.source_fields().serialize(serializer)
}

/// Apply the same borrowed Source profile to an enum's canonical dual payload.
/// The original field declaration owns all analyses, values, order and nesting.
pub(super) fn dual<S: Serializer>(
    value: &DualChartData<AnySubject, AnySubject>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    value.source_fields().serialize(serializer)
}

/// Identify only native extension names of the root chart-data declaration.
/// Keys are compiler-owned static strings; no caller equality or conversion runs.
pub(super) fn private_field(name: &str) -> bool {
    matches!(
        name,
        "single_return_type" | "first_return_type" | "second_return_type" | "composite_info"
    )
}

/// Forward a serializer while adapting only the actual root struct's fields.
/// Each forwarded field uses the original serializer, so nested names, values,
/// class serializers and errors are neither intercepted nor rewritten.
struct FieldsSerializer<S> {
    inner: S,
    omitted: usize,
}

/// Forward an ordinary scalar exactly to the caller's original serializer.
macro_rules! scalar {
    ($method:ident, $ty:ty) => {
        fn $method(self, value: $ty) -> Result<Self::Ok, Self::Error> {
            self.inner.$method(value)
        }
    };
}

impl<S: Serializer> Serializer for FieldsSerializer<S> {
    type Ok = S::Ok;
    type Error = S::Error;
    type SerializeSeq = S::SerializeSeq;
    type SerializeTuple = S::SerializeTuple;
    type SerializeTupleStruct = S::SerializeTupleStruct;
    type SerializeTupleVariant = S::SerializeTupleVariant;
    type SerializeMap = S::SerializeMap;
    type SerializeStruct = FieldsStruct<S::SerializeStruct>;
    type SerializeStructVariant = S::SerializeStructVariant;

    scalar!(serialize_bool, bool);
    scalar!(serialize_i8, i8);
    scalar!(serialize_i16, i16);
    scalar!(serialize_i32, i32);
    scalar!(serialize_i64, i64);
    scalar!(serialize_i128, i128);
    scalar!(serialize_u8, u8);
    scalar!(serialize_u16, u16);
    scalar!(serialize_u32, u32);
    scalar!(serialize_u64, u64);
    scalar!(serialize_u128, u128);
    scalar!(serialize_f32, f32);
    scalar!(serialize_f64, f64);
    scalar!(serialize_char, char);
    scalar!(serialize_str, &str);
    scalar!(serialize_bytes, &[u8]);

    fn serialize_none(self) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_none()
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_some(value)
    }
    fn serialize_unit(self) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_unit()
    }
    fn serialize_unit_struct(self, name: &'static str) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_unit_struct(name)
    }
    fn serialize_unit_variant(
        self,
        name: &'static str,
        index: u32,
        variant: &'static str,
    ) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_unit_variant(name, index, variant)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        value: &T,
    ) -> Result<Self::Ok, Self::Error> {
        self.inner.serialize_newtype_struct(name, value)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<Self::Ok, Self::Error> {
        self.inner
            .serialize_newtype_variant(name, index, variant, value)
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        self.inner.serialize_seq(len)
    }
    fn serialize_tuple(self, len: usize) -> Result<Self::SerializeTuple, Self::Error> {
        self.inner.serialize_tuple(len)
    }
    fn serialize_tuple_struct(
        self,
        name: &'static str,
        len: usize,
    ) -> Result<Self::SerializeTupleStruct, Self::Error> {
        self.inner.serialize_tuple_struct(name, len)
    }
    fn serialize_tuple_variant(
        self,
        name: &'static str,
        index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Self::SerializeTupleVariant, Self::Error> {
        self.inner
            .serialize_tuple_variant(name, index, variant, len)
    }
    fn serialize_map(self, len: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        self.inner.serialize_map(len)
    }
    fn serialize_struct(
        self,
        name: &'static str,
        len: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        let len = len
            .checked_sub(self.omitted)
            .ok_or_else(|| S::Error::custom("canonical chart sidecar count exceeds fields"))?;
        Ok(FieldsStruct {
            inner: self.inner.serialize_struct(name, len)?,
            remaining: self.omitted,
        })
    }
    fn serialize_struct_variant(
        self,
        name: &'static str,
        index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        self.inner
            .serialize_struct_variant(name, index, variant, len)
    }
    fn collect_str<T: std::fmt::Display + ?Sized>(
        self,
        value: &T,
    ) -> Result<Self::Ok, Self::Error> {
        self.inner.collect_str(value)
    }
    fn is_human_readable(&self) -> bool {
        self.inner.is_human_readable()
    }
}

/// Forward the original root structure, removing only its present sidecars.
/// The advertised field count and observed omissions must agree; serializer
/// errors propagate without fallback, partial model copying or coercion.
struct FieldsStruct<S> {
    inner: S,
    remaining: usize,
}

impl<S: SerializeStruct> SerializeStruct for FieldsStruct<S> {
    type Ok = S::Ok;
    type Error = S::Error;

    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        if private_field(key) {
            self.remaining = self
                .remaining
                .checked_sub(1)
                .ok_or_else(|| S::Error::custom("canonical chart emitted an unexpected sidecar"))?;
            Ok(())
        } else {
            self.inner.serialize_field(key, value)
        }
    }
    fn skip_field(&mut self, key: &'static str) -> Result<(), Self::Error> {
        if private_field(key) {
            Ok(())
        } else {
            self.inner.skip_field(key)
        }
    }
    fn end(self) -> Result<Self::Ok, Self::Error> {
        if self.remaining != 0 {
            return Err(S::Error::custom("canonical chart sidecar count changed"));
        }
        self.inner.end()
    }
}
