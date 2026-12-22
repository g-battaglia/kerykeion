//! Shared plain model datetime admission, retaining awareness and local fields.
//!
//! The existing dependency owns ISO grammar, epoch-unit inference and fraction
//! treatment. This owner supplies its two existing raw numeric/string dispatch
//! paths once, then projects chrono civil fields without choosing a timezone.
//! Canonical JSON uses the dependency's writer. Richer native chrono values keep
//! their sub-microsecond precision, sub-minute offsets and extended years through
//! chrono's own formatter instead of being truncated to the model JSON domain.

// Existing parser profile: pydantic-core 2.50.1 / speedate 0.17.0.
// Its ISO serializer delegates to speedate Display: pydantic 2.14.1,
// pydantic-core/src/serializers/config.rs (datetime_serialize, 238-247).
// No dependency implementation is copied; the locked public parser/writer is used.

use chrono::{DateTime, Datelike, FixedOffset, NaiveDate, NaiveDateTime, TimeZone, Timelike, Utc};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use speedate::{DateTimeConfig, MicrosecondsPrecisionOverflowBehavior, TimeConfig, TimestampUnit};
use std::cmp::Ordering;

use crate::foundation::error::{KerykeionError, Result as NativeResult};

/// One checked datetime admission failure, rendered by the native Serde caller.
pub(crate) struct ModelDateTimeFailure {
    legacy: String,
}

impl ModelDateTimeFailure {
    /// Preserve the original dependency parse error without a second error model.
    fn parse(legacy: impl Into<String>) -> Self {
        Self {
            legacy: legacy.into(),
        }
    }

    /// Keep checked native projection failures distinct from canonical input errors.
    fn capacity(message: &'static str) -> Self {
        Self {
            legacy: message.into(),
        }
    }

    /// Retain the existing aware-field after-validator failure without a parse label.
    fn awareness() -> Self {
        Self {
            legacy: "sun times must be timezone-aware datetimes".into(),
        }
    }
}

impl std::fmt::Display for ModelDateTimeFailure {
    /// Forward the original Serde-facing text without classifying its spelling.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.legacy)
    }
}

/// One stored local datetime with explicit timezone presence.
///
/// Serde admits the canonical plain datetime domain: years 1..=9999, naive or
/// fixed-offset ISO strings, date-only naive midnight and inferred epoch values.
/// Numeric input has UTC offset zero; a naive string never acquires a timezone.
/// JSON bool/null/containers and invalid dates remain errors. Float and numeric
/// string timestamp algorithms remain distinct, as do truncating ISO fractions.
/// Native conversions additionally retain the complete chrono value, including
/// wider years, nanoseconds and offsets in whole seconds. This does not extend
/// the canonical JSON input grammar or invent a UTC instant for a naive value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelDateTime {
    /// Local civil fields with no timezone attached.
    Naive(NaiveDateTime),
    /// Local civil fields and their original east-positive fixed UTC offset.
    Aware(DateTime<FixedOffset>),
}

impl ModelDateTime {
    /// Return local civil fields without choosing or discarding a timezone.
    /// Native aware values at chrono's capacity return a checked range error
    /// if their offset would move the local civil fields outside that capacity.
    pub fn civil(self) -> NativeResult<NaiveDateTime> {
        match self {
            Self::Naive(value) => Ok(value),
            Self::Aware(value) => value
                .naive_utc()
                .checked_add_offset(*value.offset())
                .ok_or_else(|| {
                    KerykeionError::InvalidDateTime(
                        "model datetime local fields exceed native chrono capacity".into(),
                    )
                }),
        }
    }

    /// Return east-positive offset seconds, preserving None for a naive value.
    pub fn offset_seconds(self) -> Option<i32> {
        match self {
            Self::Naive(_) => None,
            Self::Aware(value) => Some(value.offset().local_minus_utc()),
        }
    }

    /// Explicitly project an aware native value to UTC with chrono's capacity.
    /// Naive input returns an error instead of assuming UTC or the host zone.
    pub fn to_utc(self) -> NativeResult<DateTime<Utc>> {
        match self {
            Self::Aware(value) => Ok(value.with_timezone(&Utc)),
            Self::Naive(_) => Err(KerykeionError::InvalidDateTime(
                "a timezone-naive model datetime has no UTC instant".into(),
            )),
        }
    }

    /// Serialize local fields and timezone presence without losing native data.
    /// Canonical values use the same model writer (UTC Z and six nonzero
    /// fractional digits). Richer native chrono values use chrono formatting,
    /// retaining nanoseconds, second-resolution offsets and signed wide years.
    /// A local civil projection outside chrono capacity returns its checked
    /// range error; serialization propagates that failure without panicking.
    pub fn isoformat(self) -> NativeResult<String> {
        let civil = self.civil()?;
        let offset = self.offset_seconds();
        if (1..=9999).contains(&civil.year())
            && civil.nanosecond() < 1_000_000_000
            && civil.nanosecond().is_multiple_of(1000)
            && offset.is_none_or(|seconds| seconds.unsigned_abs().is_multiple_of(60))
        {
            Ok(speedate::DateTime {
                date: speedate::Date {
                    year: civil.year() as u16,
                    month: civil.month() as u8,
                    day: civil.day() as u8,
                },
                time: speedate::Time {
                    hour: civil.hour() as u8,
                    minute: civil.minute() as u8,
                    second: civil.second() as u8,
                    microsecond: civil.nanosecond() / 1000,
                    tz_offset: offset,
                },
            }
            .to_string())
        } else {
            let mut text = civil.format("%Y-%m-%dT%H:%M:%S%.f").to_string();
            if let Self::Aware(value) = self {
                let seconds = value.offset().local_minus_utc();
                if seconds == 0 {
                    text.push('Z');
                } else {
                    text.push_str(&value.offset().to_string());
                }
            }
            Ok(text)
        }
    }
}

impl From<DateTime<Utc>> for ModelDateTime {
    /// Preserve a factory's existing UTC chrono value at the stored-model boundary.
    fn from(value: DateTime<Utc>) -> Self {
        Self::Aware(value.fixed_offset())
    }
}

impl From<DateTime<FixedOffset>> for ModelDateTime {
    /// Preserve local fields, the exact native offset and full chrono precision.
    fn from(value: DateTime<FixedOffset>) -> Self {
        Self::Aware(value)
    }
}

impl From<NaiveDateTime> for ModelDateTime {
    /// Preserve the timezone's absence; no UTC or host-zone inference occurs.
    fn from(value: NaiveDateTime) -> Self {
        Self::Naive(value)
    }
}

impl PartialOrd for ModelDateTime {
    /// Compare civil naive values or actual aware instants; mixed awareness
    /// has no ordering, rather than pretending both values use the same zone.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Self::Naive(a), Self::Naive(b)) => a.partial_cmp(b),
            (Self::Aware(a), Self::Aware(b)) => a.partial_cmp(b),
            _ => None,
        }
    }
}

impl Serialize for ModelDateTime {
    /// Emit one ISO string through the existing canonical/native writer choice.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let text = self.isoformat().map_err(serde::ser::Error::custom)?;
        serializer.serialize_str(&text)
    }
}

impl<'de> Deserialize<'de> for ModelDateTime {
    /// Dispatch the raw JSON scalar once through the same dependency parser.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(Present {
            require_aware: false,
        })
    }
}

/// Keep the existing aware-only field policy and original visitor diagnostics.
/// Parsing and civil projection are shared with the plain datetime service;
/// missing timezone is still rejected before a Sun-time model is returned.
pub(crate) fn deserialize_aware<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<DateTime<FixedOffset>, D::Error> {
    match deserializer.deserialize_any(Present {
        require_aware: true,
    })? {
        ModelDateTime::Aware(value) => Ok(value),
        ModelDateTime::Naive(_) => Err(de::Error::custom(
            "sun times must be timezone-aware datetimes",
        )),
    }
}

/// Configure inferred epoch units and UTC for numeric input.
/// Parser errors stay checked; this does not change shared POSIX primitives.
fn timestamp_config() -> DateTimeConfig {
    DateTimeConfig {
        timestamp_unit: TimestampUnit::Infer,
        time_config: TimeConfig {
            unix_timestamp_offset: Some(0),
            ..TimeConfig::default()
        },
    }
}

/// Configure the model's truncating ISO-fraction parser without changing the
/// parser's distinct numeric-string timestamp algorithm or inferred units.
fn string_config() -> DateTimeConfig {
    let mut config = timestamp_config();
    config.time_config.microseconds_precision_overflow_behavior =
        MicrosecondsPrecisionOverflowBehavior::Truncate;
    config
}

/// Check the existing civil/year invariants, retaining local offset or None.
/// The aware-only profile checks missing timezone at its original stage; the
/// plain profile never attaches an offset to a naive parsed datetime.
fn project(
    value: speedate::DateTime,
    require_aware: bool,
) -> Result<ModelDateTime, ModelDateTimeFailure> {
    if value.date.year == 0 {
        return Err(ModelDateTimeFailure::parse("year 0 is out of range"));
    }
    if require_aware && value.time.tz_offset.is_none() {
        return Err(ModelDateTimeFailure::awareness());
    }
    let civil = NaiveDate::from_ymd_opt(
        i32::from(value.date.year),
        u32::from(value.date.month),
        u32::from(value.date.day),
    )
    .and_then(|date| {
        date.and_hms_micro_opt(
            u32::from(value.time.hour),
            u32::from(value.time.minute),
            u32::from(value.time.second),
            value.time.microsecond,
        )
    })
    .ok_or_else(|| ModelDateTimeFailure::capacity("datetime civil fields are out of range"))?;
    match value.time.tz_offset {
        None => Ok(ModelDateTime::Naive(civil)),
        Some(seconds) => {
            let offset = FixedOffset::east_opt(seconds).ok_or_else(|| {
                ModelDateTimeFailure::capacity("datetime timezone offset is out of range")
            })?;
            offset
                .from_local_datetime(&civil)
                .single()
                .map(ModelDateTime::Aware)
                .ok_or_else(|| ModelDateTimeFailure::capacity("datetime instant is out of range"))
        }
    }
}

/// Present input reader; no scalar is coerced before its parser dispatch.
struct Present {
    require_aware: bool,
}

impl de::Visitor<'_> for Present {
    type Value = ModelDateTime;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(if self.require_aware {
            "an aware datetime string or numeric epoch timestamp"
        } else {
            "a datetime string or numeric epoch timestamp"
        })
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        read_string(value, self.require_aware).map_err(E::custom)
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
        read_integer(value, self.require_aware).map_err(E::custom)
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
        read_unsigned(value, self.require_aware).map_err(E::custom)
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
        read_float(value, self.require_aware).map_err(E::custom)
    }
}

/// Human-readable metadata for the locked dependency's public ParseError variants.
/// The dependency owns every parse decision; these literal descriptions retain
/// its error context without requiring a transitive trait dependency or reparsing.
pub(crate) fn temporal_parse_detail(error: &speedate::ParseError) -> &'static str {
    match error {
        speedate::ParseError::TooShort => "input is too short",
        speedate::ParseError::ExtraCharacters => {
            "unexpected extra characters at the end of the input"
        }
        speedate::ParseError::InvalidCharDateTimeSep => {
            "invalid datetime separator, expected `T`, `t`, `_` or space"
        }
        speedate::ParseError::InvalidCharDateSep => "invalid date separator, expected `-`",
        speedate::ParseError::DateNotExact => "Timestamp is not an exact date",
        speedate::ParseError::InvalidCharYear => "invalid character in year",
        speedate::ParseError::InvalidCharMonth => "invalid character in month",
        speedate::ParseError::InvalidCharDay => "invalid character in day",
        speedate::ParseError::InvalidCharTimeSep => "invalid time separator, expected `:`",
        speedate::ParseError::InvalidCharHour => "invalid character in hour",
        speedate::ParseError::InvalidCharMinute => "invalid character in minute",
        speedate::ParseError::InvalidCharSecond => "invalid character in second",
        speedate::ParseError::InvalidCharSecondFraction => "invalid character in second fraction",
        speedate::ParseError::InvalidCharTzSign => "invalid timezone sign",
        speedate::ParseError::InvalidCharTzHour => "invalid timezone hour",
        speedate::ParseError::InvalidCharTzMinute => "invalid timezone minute",
        speedate::ParseError::OutOfRangeTzMinute => {
            "timezone minute value is outside expected range of 0-59"
        }
        speedate::ParseError::OutOfRangeTz => "timezone offset must be less than 24 hours",
        speedate::ParseError::TzRequired => "timezone is required to adjust to a new timezone",
        speedate::ParseError::SystemTimeError => "Error getting system time",
        speedate::ParseError::OutOfRangeMonth => "month value is outside expected range of 1-12",
        speedate::ParseError::OutOfRangeDay => "day value is outside expected range",
        speedate::ParseError::OutOfRangeHour => "hour value is outside expected range of 0-23",
        speedate::ParseError::OutOfRangeMinute => "minute value is outside expected range of 0-59",
        speedate::ParseError::OutOfRangeSecond => "second value is outside expected range of 0-59",
        speedate::ParseError::SecondFractionTooLong => {
            "second fraction value is more than 6 digits long"
        }
        speedate::ParseError::SecondFractionMissing => "second fraction digits missing after `.`",
        speedate::ParseError::MillisecondFractionTooLong => {
            "millisecond fraction value is more than 3 digits long"
        }
        speedate::ParseError::DurationInvalidNumber => "invalid digit in duration",
        speedate::ParseError::DurationTRepeated => "`t` character repeated in duration",
        speedate::ParseError::DurationInvalidFraction => "quantity fraction invalid in duration",
        speedate::ParseError::DurationInvalidTimeUnit => {
            "quantity invalid in time part of duration"
        }
        speedate::ParseError::DurationInvalidDateUnit => {
            "quantity invalid in date part of duration"
        }
        speedate::ParseError::DurationInvalidDays => {
            "\"day\" identifier in duration not correctly formatted"
        }
        speedate::ParseError::DurationValueTooLarge => {
            "a numeric value in the duration is too large"
        }
        speedate::ParseError::DurationHourValueTooLarge => {
            "durations may not exceed 999,999,999 hours"
        }
        speedate::ParseError::DurationDaysTooLarge => "durations may not exceed 999,999,999 days",
        speedate::ParseError::DateTooSmall => {
            "dates before 0000 are not supported as unix timestamps"
        }
        speedate::ParseError::DateTooLarge => {
            "dates after 9999 are not supported as unix timestamps"
        }
        speedate::ParseError::TimeTooLarge => "numeric times may not exceed 86,399 seconds",
    }
}

/// Dispatch one raw string through the same datetime parser and lax date fallback.
/// Serde retains the datetime parser's failure when the date fallback also fails.
fn read_string(value: &str, require_aware: bool) -> Result<ModelDateTime, ModelDateTimeFailure> {
    match speedate::DateTime::parse_bytes_with_config(value.as_bytes(), &string_config()) {
        Ok(value) => project(value, require_aware),
        Err(first) => match speedate::Date::parse_bytes(value.as_bytes()) {
            Ok(date) => project(
                speedate::DateTime {
                    date,
                    time: speedate::Time {
                        hour: 0,
                        minute: 0,
                        second: 0,
                        microsecond: 0,
                        tz_offset: None,
                    },
                },
                require_aware,
            ),
            Err(_) => Err(ModelDateTimeFailure::parse(first.to_string())),
        },
    }
}

/// Preserve the existing signed timestamp path and inferred unit configuration.
fn read_integer(value: i64, require_aware: bool) -> Result<ModelDateTime, ModelDateTimeFailure> {
    let parsed = speedate::DateTime::from_timestamp_with_config(value, 0, &timestamp_config())
        .map_err(|error| ModelDateTimeFailure::parse(error.to_string()))?;
    project(parsed, require_aware)
}

/// Retain the original checked unsigned-to-signed boundary before timestamp parsing.
fn read_unsigned(value: u64, require_aware: bool) -> Result<ModelDateTime, ModelDateTimeFailure> {
    let value = i64::try_from(value).map_err(|_| {
        ModelDateTimeFailure::parse("model datetime timestamp outside native i64 capacity")
    })?;
    read_integer(value, require_aware)
}

/// Preserve the distinct finite-float timestamp algorithm, without POSIX rewriting.
fn read_float(value: f64, require_aware: bool) -> Result<ModelDateTime, ModelDateTimeFailure> {
    if !value.is_finite() {
        return Err(ModelDateTimeFailure::parse(
            "non-finite model datetime timestamps are not supported",
        ));
    }
    let parsed = speedate::DateTime::from_float_with_config(value, &timestamp_config())
        .map_err(|error| ModelDateTimeFailure::parse(error.to_string()))?;
    project(parsed, require_aware)
}

/// Admit one present aware JSON field through the same raw scalar readers.
/// Null/default handling remains with the declaration. Booleans and containers
/// are type failures; no model, timezone lookup or application code is executed.
pub(crate) fn admit_aware_json(
    value: &serde_json::Value,
) -> Result<DateTime<FixedOffset>, ModelDateTimeFailure> {
    let value = match value {
        serde_json::Value::String(value) => read_string(value, true),
        serde_json::Value::Number(value) if value.is_i64() => {
            read_integer(value.as_i64().expect("checked signed number"), true)
        }
        serde_json::Value::Number(value) if value.is_u64() => {
            read_unsigned(value.as_u64().expect("checked unsigned number"), true)
        }
        serde_json::Value::Number(value) => read_float(
            value.as_f64().expect("JSON number has a float projection"),
            true,
        ),
        _ => Err(ModelDateTimeFailure {
            legacy: "invalid model datetime input type".into(),
        }),
    }?;
    match value {
        ModelDateTime::Aware(value) => Ok(value),
        ModelDateTime::Naive(_) => Err(ModelDateTimeFailure::awareness()),
    }
}

#[cfg(test)]
mod tests {
    use super::ModelDateTime;
    use chrono::{FixedOffset, TimeZone, Timelike, Utc};
    use serde_json::json;

    #[test]
    fn native_chrono_values_retain_nanoseconds_second_offsets_and_wide_years() {
        let utc = Utc
            .with_ymd_and_hms(2000, 1, 1, 2, 3, 4)
            .single()
            .unwrap()
            .with_nanosecond(123_456_789)
            .unwrap();
        let value = ModelDateTime::from(utc);
        assert_eq!(value.to_utc().unwrap(), utc);
        assert_eq!(
            serde_json::to_value(value).unwrap(),
            serde_json::to_value(utc).unwrap()
        );
        let local = utc.with_timezone(&FixedOffset::east_opt(32).unwrap());
        let value = ModelDateTime::from(local);
        assert_eq!(value.offset_seconds(), Some(32));
        assert_eq!(value.civil().unwrap(), local.naive_local());
        assert_eq!(value.to_utc().unwrap(), utc);
        assert!(value.isoformat().unwrap().ends_with(".123456789+00:00:32"));
        let leap = Utc
            .with_ymd_and_hms(2000, 1, 1, 2, 3, 59)
            .single()
            .unwrap()
            .with_nanosecond(1_500_000_000)
            .unwrap();
        assert_eq!(
            serde_json::to_value(ModelDateTime::from(leap)).unwrap(),
            serde_json::to_value(leap).unwrap()
        );
        let edge = ModelDateTime::Aware(chrono::DateTime::from_naive_utc_and_offset(
            chrono::NaiveDateTime::MAX,
            FixedOffset::east_opt(86_399).unwrap(),
        ));
        assert!(edge.civil().is_err());
        assert!(edge.isoformat().is_err());
        assert!(serde_json::to_value(edge).is_err());
        assert_eq!(
            edge.to_utc().unwrap().naive_utc(),
            chrono::NaiveDateTime::MAX
        );
        let wide = Utc.with_ymd_and_hms(20000, 1, 1, 2, 3, 4).single().unwrap();
        let value = ModelDateTime::from(wide);
        assert_eq!(value.to_utc().unwrap(), wide);
        assert_eq!(
            serde_json::to_value(value).unwrap(),
            serde_json::to_value(wide).unwrap()
        );
    }

    #[test]
    fn awareness_remains_explicit_in_access_equality_and_ordering() {
        let utc = Utc.with_ymd_and_hms(2000, 1, 1, 2, 3, 4).single().unwrap();
        let aware = ModelDateTime::from(utc);
        let naive = ModelDateTime::from(utc.naive_utc());
        assert_eq!(aware.offset_seconds(), Some(0));
        assert_eq!(naive.offset_seconds(), None);
        assert_eq!(aware.civil().unwrap(), naive.civil().unwrap());
        assert_ne!(aware, naive);
        assert_eq!(aware.partial_cmp(&naive), None);
        assert!(naive.to_utc().is_err());
        let local = ModelDateTime::from(utc.with_timezone(&FixedOffset::east_opt(5400).unwrap()));
        assert_eq!(local, aware);
        assert_eq!(local.to_utc().unwrap(), utc);
    }

    #[test]
    fn plain_and_aware_fields_share_raw_dispatch_without_changing_aware_policy() {
        let raw = json!("2000-01-01T01:02:03.004");
        let plain: ModelDateTime = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(plain.offset_seconds(), None);
        assert_eq!(plain.isoformat().unwrap(), "2000-01-01T01:02:03.004000");
        assert!(
            super::deserialize_aware(raw)
                .unwrap_err()
                .to_string()
                .contains("sun times must be timezone-aware datetimes")
        );
        let aware = super::deserialize_aware(json!("2000-01-01T01:02:03.004+05:30")).unwrap();
        assert_eq!(aware.offset().local_minus_utc(), 19800);
        assert_eq!(aware.nanosecond(), 4_000_000);
        let numeric: ModelDateTime = serde_json::from_value(json!(0.25)).unwrap();
        assert_eq!(numeric.isoformat().unwrap(), "1970-01-01T00:00:00.250000Z");
        assert!(
            super::deserialize_aware(json!(true))
                .unwrap_err()
                .to_string()
                .contains("an aware datetime string or numeric epoch timestamp")
        );
    }
}
