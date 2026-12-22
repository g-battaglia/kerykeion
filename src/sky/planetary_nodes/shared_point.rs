//! Shared mutable chart-point storage for native node models.
use crate::foundation::models::ChartPoint;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard, TryLockError};

/// A point guard conflicts with a currently active read or write guard.
///
/// Access never waits while a caller may be holding another point guard. A
/// write conflict requires dropping all read/write guards; a read conflict
/// requires dropping the write guard. No point fields are changed on failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointBorrowError {
    /// A writer currently owns the point.
    ReadConflict,
    /// A reader or writer currently owns the point.
    WriteConflict,
}
impl fmt::Display for PointBorrowError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::ReadConflict => "chart point has an active write guard",
            Self::WriteConflict => "chart point has an active read or write guard",
        })
    }
}
impl std::error::Error for PointBorrowError {}

/// One mutable canonical point shared by any number of node fields or clones.
///
/// Cloning this handle shares its storage. Creating a new handle owns the given
/// point without recomputation. Read/write guards expose the actual fields;
/// mutations do not normalize, validate or update any related point fields.
/// Arc preserves thread transfer and sharing; access is explicitly checked.
/// A previous writer panic does not discard or taint its completed mutations.
///
/// Serialization alone captures an owned point value before invoking arbitrary
/// serializer callbacks. Persistent node fields still reference the same point.
/// Deserializing a point creates a new allocation; JSON does not encode identity.
#[derive(Debug, Clone)]
pub struct SharedChartPoint(Arc<RwLock<ChartPoint>>);
impl SharedChartPoint {
    /// Own a point in fresh shared storage without copying or calculating it.
    pub fn new(point: ChartPoint) -> Self {
        Self(Arc::new(RwLock::new(point)))
    }

    /// Borrow actual point fields without waiting for an active writer.
    ///
    /// A conflicting writer returns ReadConflict. After writer unwinding, the
    /// poisoned lock's actual point remains available with completed writes.
    pub fn try_read(&self) -> Result<RwLockReadGuard<'_, ChartPoint>, PointBorrowError> {
        match self.0.try_read() {
            Ok(guard) => Ok(guard),
            Err(TryLockError::Poisoned(error)) => Ok(error.into_inner()),
            Err(TryLockError::WouldBlock) => Err(PointBorrowError::ReadConflict),
        }
    }

    /// Mutably borrow actual fields without waiting for any active guard.
    ///
    /// Conflicting readers/writers return WriteConflict. A caller's panic is
    /// never intercepted here; later access retains its completed mutations.
    pub fn try_write(&self) -> Result<RwLockWriteGuard<'_, ChartPoint>, PointBorrowError> {
        match self.0.try_write() {
            Ok(guard) => Ok(guard),
            Err(TryLockError::Poisoned(error)) => Ok(error.into_inner()),
            Err(TryLockError::WouldBlock) => Err(PointBorrowError::WriteConflict),
        }
    }

    /// Test shared object identity without reading or comparing point values.
    pub fn shares_storage(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Compare current values in original ChartPoint field order.
    ///
    /// Read conflicts propagate instead of becoming equality or a panic. One
    /// shared allocation needs only one guard. Even that point compares its
    /// actual fields, retaining floating-point NaN's non-reflexive equality.
    pub fn try_eq(&self, other: &Self) -> Result<bool, PointBorrowError> {
        let left = self.try_read()?;
        if self.shares_storage(other) {
            return Ok(ChartPoint::eq(&left, &left));
        }
        let right = other.try_read()?;
        Ok(ChartPoint::eq(&left, &right))
    }
}
impl Serialize for SharedChartPoint {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let point = self.try_read().map_err(serde::ser::Error::custom)?.clone();
        // The guard temporary ends above, before caller-controlled serialization.
        point.serialize(serializer)
    }
}
impl<'de> Deserialize<'de> for SharedChartPoint {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        ChartPoint::deserialize(deserializer).map(Self::new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::{angles::point_from_degree, points::PointType};
    use std::panic::{AssertUnwindSafe, catch_unwind};

    fn point() -> SharedChartPoint {
        SharedChartPoint::new(
            point_from_degree(90.0, "Moon", PointType::AstrologicalPoint).unwrap(),
        )
    }

    #[test]
    fn handles_keep_send_sync_and_shared_mutation() {
        fn send_sync<T: Send + Sync>() {}
        send_sync::<SharedChartPoint>();
        let first = point();
        let second = first.clone();
        assert!(first.shares_storage(&second));
        second.try_write().unwrap().abs_pos = 123.0;
        assert_eq!(first.try_read().unwrap().abs_pos, 123.0);
        let worker = first.clone();
        std::thread::spawn(move || worker.try_write().unwrap().name = "Shared".into())
            .join()
            .unwrap();
        assert_eq!(second.try_read().unwrap().name, "Shared");
    }

    #[test]
    fn conflicts_are_checked_and_partial_mutation_survives_unwind() {
        let point = point();
        let reader = point.try_read().unwrap();
        assert!(matches!(
            point.try_write(),
            Err(PointBorrowError::WriteConflict)
        ));
        drop(reader);
        let writer = point.try_write().unwrap();
        assert!(matches!(
            point.try_read(),
            Err(PointBorrowError::ReadConflict)
        ));
        assert_eq!(point.try_eq(&point), Err(PointBorrowError::ReadConflict));
        drop(writer);
        let result = catch_unwind(AssertUnwindSafe(|| {
            point.try_write().unwrap().name = "Partial".into();
            let mut writer = point.try_write().unwrap();
            writer.abs_pos = 123.0;
            panic!("owned writer unwind");
        }));
        assert!(result.is_err());
        assert_eq!(point.try_read().unwrap().name, "Partial");
        assert_eq!(point.try_read().unwrap().abs_pos, 123.0);
    }

    #[test]
    fn checked_equality_preserves_float_and_storage_distinctions() {
        let first = point();
        let second = point();
        assert!(!first.shares_storage(&second));
        assert!(first.try_eq(&second).unwrap());
        first.try_write().unwrap().abs_pos = f64::NAN;
        assert!(!first.try_eq(&first).unwrap());
    }

    /// A serializer which re-enters point mutation before declining output.
    struct Reenter<'a>(&'a SharedChartPoint);
    type Failure = serde::de::value::Error;
    macro_rules! reject_scalar {
        ($($name:ident($type:ty)),* $(,)?) => {$ (
            fn $name(self, _value: $type) -> Result<(), Failure> {
                Err(serde::ser::Error::custom("unexpected scalar"))
            }
        )*};
    }
    impl serde::Serializer for Reenter<'_> {
        type Ok = ();
        type Error = Failure;
        type SerializeSeq = serde::ser::Impossible<(), Failure>;
        type SerializeTuple = serde::ser::Impossible<(), Failure>;
        type SerializeTupleStruct = serde::ser::Impossible<(), Failure>;
        type SerializeTupleVariant = serde::ser::Impossible<(), Failure>;
        type SerializeMap = serde::ser::Impossible<(), Failure>;
        type SerializeStruct = serde::ser::Impossible<(), Failure>;
        type SerializeStructVariant = serde::ser::Impossible<(), Failure>;
        reject_scalar!(
            serialize_bool(bool),
            serialize_i8(i8),
            serialize_i16(i16),
            serialize_i32(i32),
            serialize_i64(i64),
            serialize_u8(u8),
            serialize_u16(u16),
            serialize_u32(u32),
            serialize_u64(u64),
            serialize_f32(f32),
            serialize_f64(f64),
            serialize_char(char),
            serialize_str(&str),
            serialize_bytes(&[u8])
        );
        fn serialize_none(self) -> Result<(), Failure> {
            Err(serde::ser::Error::custom("unexpected none"))
        }
        fn serialize_some<T: ?Sized + Serialize>(self, _value: &T) -> Result<(), Failure> {
            self.serialize_none()
        }
        fn serialize_unit(self) -> Result<(), Failure> {
            self.serialize_none()
        }
        fn serialize_unit_struct(self, _name: &'static str) -> Result<(), Failure> {
            self.serialize_none()
        }
        fn serialize_unit_variant(
            self,
            _name: &'static str,
            _index: u32,
            _variant: &'static str,
        ) -> Result<(), Failure> {
            self.serialize_none()
        }
        fn serialize_newtype_struct<T: ?Sized + Serialize>(
            self,
            _name: &'static str,
            _value: &T,
        ) -> Result<(), Failure> {
            self.serialize_none()
        }
        fn serialize_newtype_variant<T: ?Sized + Serialize>(
            self,
            _name: &'static str,
            _index: u32,
            _variant: &'static str,
            _value: &T,
        ) -> Result<(), Failure> {
            self.serialize_none()
        }
        fn serialize_seq(self, _length: Option<usize>) -> Result<Self::SerializeSeq, Failure> {
            Err(serde::ser::Error::custom("unexpected sequence"))
        }
        fn serialize_tuple(self, _length: usize) -> Result<Self::SerializeTuple, Failure> {
            Err(serde::ser::Error::custom("unexpected tuple"))
        }
        fn serialize_tuple_struct(
            self,
            _name: &'static str,
            _length: usize,
        ) -> Result<Self::SerializeTupleStruct, Failure> {
            Err(serde::ser::Error::custom("unexpected tuple"))
        }
        fn serialize_tuple_variant(
            self,
            _name: &'static str,
            _index: u32,
            _variant: &'static str,
            _length: usize,
        ) -> Result<Self::SerializeTupleVariant, Failure> {
            Err(serde::ser::Error::custom("unexpected tuple"))
        }
        fn serialize_map(self, _length: Option<usize>) -> Result<Self::SerializeMap, Failure> {
            Err(serde::ser::Error::custom("unexpected map"))
        }
        fn serialize_struct(
            self,
            _name: &'static str,
            _length: usize,
        ) -> Result<Self::SerializeStruct, Failure> {
            self.0
                .try_write()
                .expect("serializer must run outside the point guard")
                .name = "Serializer callback".into();
            Err(serde::ser::Error::custom("owned serializer stop"))
        }
        fn serialize_struct_variant(
            self,
            _name: &'static str,
            _index: u32,
            _variant: &'static str,
            _length: usize,
        ) -> Result<Self::SerializeStructVariant, Failure> {
            Err(serde::ser::Error::custom("unexpected struct variant"))
        }
    }

    #[test]
    fn serializer_callbacks_run_after_point_guard_release() {
        let point = point();
        let error = point.serialize(Reenter(&point)).unwrap_err();
        assert_eq!(error.to_string(), "owned serializer stop");
        assert_eq!(point.try_read().unwrap().name, "Serializer callback");
        let writer = point.try_write().unwrap();
        assert!(serde_json::to_value(&point).is_err());
        drop(writer);
    }
}
