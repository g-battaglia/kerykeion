//! Canonical optional aware Sun-time input through the shared model datetime owner.
//! Missing/null remain None; present values retain the exact aware-only policy,
//! raw scalar dispatch, local offset/microseconds and existing error messages.

use chrono::{DateTime, FixedOffset};
use serde::{Deserializer, de};

/// Existing public model representation; no parser type escapes this module.
type Moment = DateTime<FixedOffset>;

/// Read an optional canonical aware datetime without JSON normalization.
/// Missing fields use the declaration's default and null remains None. Present
/// strings, signed integers and finite floats use their distinct parser paths;
/// booleans and containers remain type errors. Parser, awareness and range
/// failures propagate as Serde errors before any overview/context execution.
pub(super) fn deserialize_optional<'de, D>(deserializer: D) -> Result<Option<Moment>, D::Error>
where
    D: Deserializer<'de>,
{
    deserializer.deserialize_option(Optional)
}

/// Option protocol retaining the difference between null and a present value.
struct Optional;

impl<'de> de::Visitor<'de> for Optional {
    type Value = Option<Moment>;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("null or an aware datetime")
    }

    fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        crate::foundation::time::deserialize_aware_model_datetime(deserializer).map(Some)
    }
}
