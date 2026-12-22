//! Shared current-moment decisions over clock, timezone and field primitives.
//!
//! Native callers resolve a typed timezone before sampling UTC. The separate
//! callback interfaces retain their ordering for callers supplying clock services.

use chrono::{DateTime, FixedOffset, NaiveDateTime, Utc};

use crate::foundation::host_timezone::{HostTimezone, HostTimezoneError, HostTimezonePaths};

/// Primitive clock/canonical-timezone services used by current-moment policies.
pub trait ClockObjects {
    /// Opaque key, callable, zone, moment or field value.
    type Value: Clone;
    /// Original primitive failure.
    type Error;
    /// Read the current datetime.now callable before its argument expression.
    fn clock(&self) -> Result<Self::Value, Self::Error>;
    /// Read the current timezone.utc object.
    fn utc(&self) -> Result<Self::Value, Self::Error>;
    /// Invoke the captured clock, with no argument or exactly one zone.
    fn now(
        &self,
        clock: Self::Value,
        zone: Option<Self::Value>,
    ) -> Result<Self::Value, Self::Error>;
    /// Apply the caller truth protocol.
    fn truth(&self, value: &Self::Value) -> Result<bool, Self::Error>;
    /// Test literal None without truth coercion.
    fn is_none(&self, value: &Self::Value) -> bool;
    /// Construct literal None in the host domain.
    fn none(&self) -> Self::Value;
}

/// Subject-local clock fallback and original exception/logging primitives.
pub trait LocalNowObjects: ClockObjects {
    /// Active handled-exception scope.
    type Handler;
    /// Read subject.tz_str with the source None default.
    fn key(&self, subject: &Self::Value) -> Result<Self::Value, Self::Error>;
    /// Invoke the canonical constructor or current caller replacement.
    fn zone(&self, key: &Self::Value) -> Result<Self::Value, Self::Error>;
    /// Remove tzinfo while retaining the caller moment's remaining fields/fold.
    fn naive(&self, moment: Self::Value) -> Result<Self::Value, Self::Error>;
    /// Retain original handler state during matching/warning effects.
    fn handling(&self, error: &Self::Error) -> Self::Handler;
    /// Match only current ZoneInfoNotFoundError/ValueError declarations.
    fn recoverable(&self, error: &Self::Error) -> Result<bool, Self::Error>;
    /// Capture logger.warning before formatting the key.
    fn warning(&self) -> Result<Self::Value, Self::Error>;
    /// Primitive repr/concatenation of source literals and the raw key.
    fn message(
        &self,
        key: &Self::Value,
        prefix: &str,
        suffix: &str,
    ) -> Result<Self::Value, Self::Error>;
    /// Invoke the captured warning service.
    fn warn(&self, warning: Self::Value, message: Self::Value) -> Result<(), Self::Error>;
    /// Preserve handled context when a matching/formatting/warning effect fails.
    fn caught(&self, error: Self::Error, context: &Self::Error) -> Self::Error;
}

/// Resolve the subject's naive local now, recovering only missing/malformed zones.
///
/// Key truth precedes the try. Clock capture precedes constructor evaluation;
/// constructor/clock/replace failures share the same two-class boundary. Warning
/// effects occur in its handler, and UTC fallback runs after that handler ends.
pub fn local_now<P: LocalNowObjects>(
    objects: &P,
    subject: &P::Value,
) -> Result<P::Value, P::Error> {
    let key = objects.key(subject)?;
    if objects.truth(&key)? {
        let attempt = (|| {
            let clock = objects.clock()?;
            let zone = objects.zone(&key)?;
            objects.naive(objects.now(clock, Some(zone))?)
        })();
        match attempt {
            Ok(moment) => return Ok(moment),
            Err(error) => {
                let _handler = objects.handling(&error);
                if !objects
                    .recoverable(&error)
                    .map_err(|effect| objects.caught(effect, &error))?
                {
                    return Err(error);
                }
                let warning = (|| {
                    let warning = objects.warning()?;
                    let message = objects.message(
                        &key,
                        "Unknown timezone ",
                        " on subject; using UTC for the current moment.",
                    )?;
                    objects.warn(warning, message)
                })();
                if let Err(effect) = warning {
                    return Err(objects.caught(effect, &error));
                }
            }
        }
    }
    let clock = objects.clock()?;
    let utc = objects.utc()?;
    objects.naive(objects.now(clock, Some(utc))?)
}

/// Current factory conversion, offset and projected-field primitives.
pub trait FactoryClockObjects: ClockObjects {
    /// Capture moment.astimezone before evaluating resolver/key arguments.
    fn converter(&self, moment: &Self::Value) -> Result<Self::Value, Self::Error>;
    /// Capture the live source safe-timezone helper.
    fn resolver(&self) -> Result<Self::Value, Self::Error>;
    /// Read a resolved location's timezone field at its original stage.
    fn location_key(&self, location: &Self::Value) -> Result<Self::Value, Self::Error>;
    /// Invoke the captured resolver.
    fn resolve(&self, resolver: Self::Value, key: &Self::Value)
    -> Result<Self::Value, Self::Error>;
    /// Invoke the captured conversion service.
    fn convert(
        &self,
        converter: Self::Value,
        zone: Self::Value,
    ) -> Result<Self::Value, Self::Error>;
    /// Read one current-moment field, only when its input is missing.
    fn field(&self, moment: &Self::Value, name: &str) -> Result<Self::Value, Self::Error>;
    /// Invoke the moment's current utcoffset service.
    fn offset(&self, moment: &Self::Value) -> Result<Self::Value, Self::Error>;
    /// Capture round before calling total_seconds.
    fn rounder(&self) -> Result<Self::Value, Self::Error>;
    /// Invoke offset.total_seconds.
    fn seconds(&self, offset: &Self::Value) -> Result<Self::Value, Self::Error>;
    /// Invoke the captured round primitive.
    fn round(&self, rounder: Self::Value, value: Self::Value) -> Result<Self::Value, Self::Error>;
}

/// Fill only absent birth fields from one UTC clock rendered in the location.
/// Present values are copied through the value type's `Clone` implementation;
/// this generic Rust API does not promise pointer identity or a deep copy.
/// No clock/zone is read when all fields exist. Conversion/resolver/property
/// errors propagate unchanged. The seventh value is a clone of the projected
/// moment, or the service's absence value when every birth field was supplied.
pub fn fill_birth<P: FactoryClockObjects>(
    objects: &P,
    location: &P::Value,
    fields: &[P::Value; 6],
) -> Result<[P::Value; 7], P::Error> {
    if fields.iter().all(|field| !objects.is_none(field)) {
        return Ok(std::array::from_fn(|index| {
            if index < 6 {
                fields[index].clone()
            } else {
                objects.none()
            }
        }));
    }
    let clock = objects.clock()?;
    let utc = objects.utc()?;
    let instant = objects.now(clock, Some(utc))?;
    let converter = objects.converter(&instant)?;
    drop(instant);
    let resolver = objects.resolver()?;
    let key = objects.location_key(location)?;
    let zone = objects.resolve(resolver, &key)?;
    let moment = objects.convert(converter, zone)?;
    let mut output = fields.clone();
    for (index, name) in ["year", "month", "day", "hour", "minute", "second"]
        .into_iter()
        .enumerate()
    {
        if objects.is_none(&fields[index]) {
            output[index] = objects.field(&moment, name)?;
        }
    }
    Ok(std::array::from_fn(|index| {
        if index < 6 {
            output[index].clone()
        } else {
            moment.clone()
        }
    }))
}

/// Capture current factory moment and its raw None/whole-second offset metadata.
/// Truthy keys use UTC clock then conversion; falsy keys use the no-argument
/// clock. Literal is_dst remains None; raw offset None bypasses round/seconds.
/// The final value retains the raw offset until the caller finishes creation,
/// preserving supplied offset destructor timing.
pub fn current<P: FactoryClockObjects>(
    objects: &P,
    key: &P::Value,
) -> Result<[P::Value; 4], P::Error> {
    if objects.truth(key)? {
        let clock = objects.clock()?;
        let utc = objects.utc()?;
        let instant = objects.now(clock, Some(utc))?;
        let converter = objects.converter(&instant)?;
        drop(instant);
        let resolver = objects.resolver()?;
        let zone = objects.resolve(resolver, key)?;
        let moment = objects.convert(converter, zone)?;
        let raw_offset = objects.offset(&moment)?;
        let offset = if objects.is_none(&raw_offset) {
            objects.none()
        } else {
            let rounder = objects.rounder()?;
            objects.round(rounder, objects.seconds(&raw_offset)?)?
        };
        Ok([moment, objects.none(), offset, raw_offset])
    } else {
        let clock = objects.clock()?;
        Ok([
            objects.now(clock, None)?,
            objects.none(),
            objects.none(),
            objects.none(),
        ])
    }
}

/// Convert through the existing host reader and recover its PEP495 fold.
/// UTC/calendar precision is unchanged; only the already-delivered offset
/// readings select fold1 when its offset uniquely matches the actual instant.
pub fn civil_at(
    zone: &HostTimezone,
    instant: DateTime<Utc>,
) -> Result<(DateTime<FixedOffset>, u8), HostTimezoneError> {
    let civil = zone.civil_at(instant)?.datetime;
    let wall = zone.wall_offsets(civil.naive_local())?;
    let fold = u8::from(
        wall.first.seconds != wall.second.seconds
            && civil.offset().local_minus_utc() == wall.second.seconds,
    );
    Ok((civil, fold))
}

/// Only absent or malformed timezone keys permit the documented UTC recovery.
fn unknown_key(error: &HostTimezoneError) -> bool {
    matches!(
        error,
        HostTimezoneError::NotFound(_) | HostTimezoneError::InvalidKey(_)
    )
}

/// Resolve the zone before sampling the clock once, returning local time and fold.
/// An empty key means UTC. A failed read of a selected file must not become UTC.
fn local_reading(
    key: &str,
    paths: &HostTimezonePaths,
    clock: impl FnOnce() -> DateTime<Utc>,
    warn: impl FnOnce(String),
) -> Result<(NaiveDateTime, u8), HostTimezoneError> {
    if !key.is_empty() {
        match paths.resolve(key) {
            Ok(zone) => {
                let (civil, fold) = civil_at(&zone, clock())?;
                return Ok((civil.naive_local(), fold));
            }
            Err(error) if unknown_key(&error) => warn(format!(
                "Unknown timezone {} on subject; using UTC for the current moment.",
                crate::foundation::utilities::python_repr_str(key)
            )),
            Err(error) => return Err(error),
        }
    }
    Ok((clock().naive_utc(), 0))
}

/// Resolve a typed subject's local now using current standalone host paths.
///
/// The shared policy recovers missing/malformed timezone keys to UTC, logs the
/// source warning, and reads the clock once. Filesystem IO/TZif failures propagate
/// explicitly; no embedded timezone lookup or Python runtime is consulted.
pub fn native_local_now(
    subject: &crate::foundation::models::Subject,
    paths: &HostTimezonePaths,
) -> crate::foundation::error::Result<NaiveDateTime> {
    native_local_now_with_clock(subject, paths, Utc::now)
}

/// Resolve a subject-local current moment with an explicit lazy UTC primitive.
///
/// Uses the same key/zone/recovery/warning owner as the default service. The
/// callback runs only at its original now stage, after the selected zone
/// construction or the existing UTC fallback decision; it is never sampled
/// for an earlier error. No timezone or calendar algorithm is duplicated.
///
/// # Errors
///
/// Retains the same selected timezone IO/data errors as [`native_local_now`].
pub fn native_local_now_with_clock(
    subject: &crate::foundation::models::Subject,
    paths: &HostTimezonePaths,
    clock: impl Fn() -> DateTime<Utc>,
) -> crate::foundation::error::Result<NaiveDateTime> {
    native_local_now_for_timezone_with_clock(&subject.tz_str, paths, clock)
}

/// Resolve a current local moment from an already captured public timezone key.
///
/// Use the same timezone lookup, warning and UTC fallback as
/// [`native_local_now_with_clock`], without requiring unrelated subject fields.
/// The UTC clock is sampled only at the selected now stage. Selected timezone
/// filesystem and data errors retain their existing checked transport.
pub fn native_local_now_for_timezone_with_clock(
    timezone: &str,
    paths: &HostTimezonePaths,
    clock: impl Fn() -> DateTime<Utc>,
) -> crate::foundation::error::Result<NaiveDateTime> {
    native_now_with_clock(timezone, paths, clock).map_err(native_clock_error)
}

/// Resolve native local now and return Kerykeion warning records for a binding.
///
/// The existing timezone and clock policy runs once. Instead of writing through
/// the Rust logger, return its messages for projection into the caller's public
/// logging service. Missing/malformed keys retain the UTC fallback; timezone IO
/// or data failures propagate. No Python clock or timezone object is required.
pub fn native_local_now_for_timezone(
    timezone: &str,
    paths: &HostTimezonePaths,
) -> crate::foundation::error::Result<(NaiveDateTime, Vec<String>)> {
    native_local_now_details_for_timezone(timezone, paths)
        .map(|(wall, _, warnings)| (wall, warnings))
}

/// Resolve subject-local now while retaining its native PEP495 fold metadata.
/// The same timezone/fallback/warning owner reads UTC exactly once. No Python
/// clock, cache or second timezone lookup determines the returned civil fields.
/// Lookup/data failures match [`native_local_now_for_timezone`].
pub fn native_local_now_details_for_timezone(
    timezone: &str,
    paths: &HostTimezonePaths,
) -> crate::foundation::error::Result<(NaiveDateTime, u8, Vec<String>)> {
    let mut warnings = Vec::new();
    let (moment, fold) = local_reading(timezone, paths, Utc::now, |message| warnings.push(message))
        .map_err(native_clock_error)?;
    Ok((moment, fold, warnings))
}

/// Preserve the typed timezone service's existing checked error transport.
fn native_clock_error(error: HostTimezoneError) -> crate::foundation::error::KerykeionError {
    crate::foundation::error::KerykeionError::BackendFailure(match error {
        HostTimezoneError::Io { error, path } => {
            format!("timezone data {}: {error}", path.display())
        }
        error => error.to_string(),
    })
}

/// Log timezone recovery for callers that need only the wall time.
fn native_now_with_clock(
    key: &str,
    paths: &HostTimezonePaths,
    clock: impl Fn() -> DateTime<Utc>,
) -> Result<NaiveDateTime, HostTimezoneError> {
    local_reading(key, paths, clock, |message| log::warn!("{message}")).map(|(moment, _)| moment)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn exact_subsecond_offset_crosses_civil_boundary_without_rounding() {
        let fields = CivilFields {
            year: 2026,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
            microsecond: 250_000,
            fold: 0,
            offset_seconds: 0,
        };
        let utc = utc_from_offset(fields, 500_000).unwrap();
        assert_eq!(
            (
                utc.year,
                utc.month,
                utc.day,
                utc.hour,
                utc.minute,
                utc.second,
                utc.microsecond
            ),
            (2025, 12, 31, 23, 59, 59, 750_000)
        );
        assert!(utc_from_offset(CivilFields { year: 1, ..fields }, 1_000_000).is_err());
        let paths = HostTimezonePaths::from_python_tzpath(None);
        let fold = CivilFields {
            year: 2026,
            month: 10,
            day: 25,
            hour: 2,
            minute: 30,
            ..fields
        };
        assert_eq!(
            host_wall_offset(&paths, "Europe/Rome", fold, 0).unwrap(),
            7200
        );
        assert_eq!(
            host_wall_offset(&paths, "Europe/Rome", fold, 1).unwrap(),
            3600
        );
    }

    #[test]
    fn host_clock_uses_selected_data_and_one_read() {
        // Use an authored TZif v1 fallback with a trailing transition to
        // bound both sampled instants independently of host timezone data.
        let transition = "2026-10-25T01:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let mut tzif = b"TZif\0".to_vec();
        tzif.extend([0; 15]);
        for count in [0_u32, 0, 0, 2, 2, 8] {
            tzif.extend(count.to_be_bytes());
        }
        tzif.extend(i32::try_from(transition.timestamp()).unwrap().to_be_bytes());
        let end = "2026-11-01T00:00:00Z".parse::<DateTime<Utc>>().unwrap();
        tzif.extend(i32::try_from(end.timestamp()).unwrap().to_be_bytes());
        tzif.extend([1, 1]);
        for (offset, abbreviation) in [(7200_i32, 0), (3600, 4)] {
            tzif.extend(offset.to_be_bytes());
            tzif.extend([0, abbreviation]);
        }
        tzif.extend(b"OLD\0NEW\0");
        let directory =
            std::env::temp_dir().join(format!("kerykeion-clock-fallback-{}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let path = directory.join("ClockFixture");
        std::fs::write(&path, &tzif).unwrap();
        let paths = HostTimezonePaths {
            directories: vec![directory.clone()],
            package_fallback: None,
            ignored_relative: Vec::new(),
        };
        let zone = paths.resolve("ClockFixture").unwrap();
        assert_eq!(zone.tzif_bytes(), tzif);
        for (label, seconds, expected_fold) in [
            ("2026-10-25T00:30:00Z", 7200, 0),
            ("2026-10-25T01:30:00Z", 3600, 1),
        ] {
            let instant = label.parse::<DateTime<Utc>>().unwrap();
            let calls = Cell::new(0);
            let moment = native_now_with_clock("ClockFixture", &paths, || {
                calls.set(calls.get() + 1);
                instant
            })
            .unwrap();
            assert_eq!(moment.to_string(), "2026-10-25 02:30:00");
            assert_eq!(calls.get(), 1);
            let (civil, fold) = civil_at(&zone, instant).unwrap();
            assert_eq!(civil.naive_local(), moment);
            assert_eq!(civil.offset().local_minus_utc(), seconds);
            assert_eq!(fold, expected_fold);
        }
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn missing_and_malformed_keys_recover_to_utc() {
        let paths = HostTimezonePaths::from_python_tzpath(Some(std::ffi::OsStr::new("")));
        let instant = "2026-06-15T12:34:56Z".parse::<DateTime<Utc>>().unwrap();
        for key in ["", "Missing/Zone", "../bad"] {
            assert_eq!(
                native_now_with_clock(key, &paths, || instant).unwrap(),
                instant.naive_utc()
            );
        }
    }

    #[test]
    fn selected_unreadable_host_file_propagates_before_clock() {
        use std::os::unix::fs::PermissionsExt;
        let temp =
            std::env::temp_dir().join(format!("kerykeion-host-clock-{}", std::process::id()));
        std::fs::create_dir_all(&temp).unwrap();
        let file = temp.join("Test");
        std::fs::write(&file, b"selected data").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o0)).unwrap();
        let paths = HostTimezonePaths {
            directories: vec![temp.clone()],
            package_fallback: None,
            ignored_relative: vec![],
        };
        let calls = Cell::new(0);
        let result = native_now_with_clock("Test", &paths, || {
            calls.set(calls.get() + 1);
            Utc::now()
        });
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::remove_dir_all(&temp).unwrap();
        assert!(matches!(result, Err(HostTimezoneError::Io { .. })));
        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn corrupt_selected_data_propagates_without_clock_or_later_path_fallback() {
        let temp =
            std::env::temp_dir().join(format!("kerykeion-corrupt-clock-{}", std::process::id()));
        std::fs::create_dir_all(&temp).unwrap();
        let mut paths = HostTimezonePaths::from_python_tzpath(None);
        paths.directories.insert(0, temp.clone());
        for bytes in [b"invalid TZif".as_slice(), b"TZif2".as_slice()] {
            std::fs::write(temp.join("UTC"), bytes).unwrap();
            let calls = Cell::new(0);
            let result = native_now_with_clock("UTC", &paths, || {
                calls.set(calls.get() + 1);
                Utc::now()
            });
            assert!(matches!(result, Err(HostTimezoneError::InvalidTzif { .. })));
            assert_eq!(calls.get(), 0);
        }
        std::fs::remove_dir_all(temp).unwrap();
    }

    /// An unreadable selected file is not an unknown timezone key.
    #[test]
    fn io_failure_is_not_recoverable() {
        assert!(!unknown_key(&HostTimezoneError::Io {
            error: std::io::Error::from_raw_os_error(13),
            path: std::path::PathBuf::from("/selected/UTC"),
        }));
    }

    /// Report a missing key before reading UTC; an empty key needs no warning.
    #[test]
    fn utc_recovery_warns_only_for_an_explicit_unknown_key() {
        let paths = HostTimezonePaths::from_python_tzpath(Some(std::ffi::OsStr::new("")));
        let instant = "2026-06-15T12:34:56Z".parse::<DateTime<Utc>>().unwrap();
        for key in ["", "Missing/Zone"] {
            let warned = Cell::new(false);
            let reading = local_reading(
                key,
                &paths,
                || {
                    assert_eq!(warned.get(), !key.is_empty());
                    instant
                },
                |message| {
                    assert_eq!(message, "Unknown timezone 'Missing/Zone' on subject; using UTC for the current moment.");
                    warned.set(true);
                },
            )
            .unwrap();
            assert_eq!(reading, (instant.naive_utc(), 0));
        }
    }
}

/// Canonical datetime fields at Python's integer-microsecond boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CivilFields {
    /// Astronomical civil year, constrained to Python's 1..=9999 domain here.
    pub year: i32,
    /// Civil month (1..=12).
    pub month: u32,
    /// Civil day (1..=31, validated with the month/year).
    pub day: u32,
    /// Civil hour (0..=23).
    pub hour: u32,
    /// Civil minute (0..=59).
    pub minute: u32,
    /// Civil second (0..=59).
    pub second: u32,
    /// Integer microseconds (0..=999999).
    pub microsecond: u32,
    /// PEP495 fold selected from the existing host wall-offset readings.
    pub fold: u8,
    /// Whole seconds east of UTC, from the native reader.
    pub offset_seconds: i32,
}

/// Checked host conversion failures at the canonical datetime field boundary.
#[derive(Debug)]
pub enum CivilFieldsError {
    /// Original native path/TZif/calendar failure, without a fallback reader.
    Timezone(HostTimezoneError),
    /// A valid UTC instant projects outside Python datetime's 1..=9999 years.
    OutOfRange,
}

impl From<HostTimezoneError> for CivilFieldsError {
    fn from(error: HostTimezoneError) -> Self {
        Self::Timezone(error)
    }
}
impl std::fmt::Display for CivilFieldsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Timezone(error) => error.fmt(f),
            Self::OutOfRange => f.write_str("date value out of range"),
        }
    }
}
impl std::error::Error for CivilFieldsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Timezone(error) => Some(error),
            Self::OutOfRange => None,
        }
    }
}

impl CivilFields {
    /// Project native calendar fields without a string parser or precision change.
    fn from_native(value: DateTime<FixedOffset>, fold: u8) -> Result<Self, CivilFieldsError> {
        use chrono::{Datelike, Timelike};
        if !(1..=9999).contains(&value.year()) {
            return Err(CivilFieldsError::OutOfRange);
        }
        Ok(Self {
            year: value.year(),
            month: value.month(),
            day: value.day(),
            hour: value.hour(),
            minute: value.minute(),
            second: value.second(),
            microsecond: value.timestamp_subsec_micros(),
            fold,
            offset_seconds: value.offset().local_minus_utc(),
        })
    }
    /// Validate UTC primitive fields using the existing chrono calendar service.
    fn utc(self) -> Result<DateTime<Utc>, HostTimezoneError> {
        chrono::NaiveDate::from_ymd_opt(self.year, self.month, self.day)
            .and_then(|date| {
                date.and_hms_micro_opt(self.hour, self.minute, self.second, self.microsecond)
            })
            .map(|moment| moment.and_utc())
            .ok_or_else(|| HostTimezoneError::InvalidData("invalid UTC datetime fields".into()))
    }
}

/// Obtain default current/UTC-to-local fields from existing native host services.
///
/// `utc=None` reads the existing UTC clock once; provided primitive fields are
/// already UTC and are merely constructed/validated. Exactly one host lookup is
/// performed, with no canonical-object/cache fallback or embedded database.
pub fn host_fields(
    paths: &HostTimezonePaths,
    key: &str,
    utc: Option<CivilFields>,
) -> Result<CivilFields, CivilFieldsError> {
    let zone = paths.resolve(key)?;
    fields_in_zone(&zone, utc)
}

/// Project UTC/current fields through an explicitly retained immutable TZif owner.
/// Explicit owners keep their selected immutable bytes; path-based callers resolve
/// anew before this projection. No canonical cache is inferred or shadowed.
pub fn fields_in_zone(
    zone: &HostTimezone,
    utc: Option<CivilFields>,
) -> Result<CivilFields, CivilFieldsError> {
    let instant = match utc {
        Some(utc) => utc.utc()?,
        None => Utc::now(),
    };
    let (civil, fold) = civil_at(zone, instant)?;
    CivilFields::from_native(civil, fold)
}

/// Interpret civil boundary fields with an exact supplied offset in microseconds.
/// Native checked calendar subtraction produces UTC fields without float timestamp
/// rounding. Invalid civil fields retain timezone errors; range overflow is explicit.
pub fn utc_from_offset(
    fields: CivilFields,
    offset_microseconds: i64,
) -> Result<CivilFields, CivilFieldsError> {
    let wall = fields.utc()?;
    let utc = wall
        .checked_sub_signed(chrono::Duration::microseconds(offset_microseconds))
        .ok_or(CivilFieldsError::OutOfRange)?;
    CivilFields::from_native(
        utc.with_timezone(&FixedOffset::east_opt(0).expect("zero offset")),
        0,
    )
}

/// Resolve either PEP495 wall reading from live host paths for canonical fields.
/// The existing TZif owner supplies pre/post-transition offsets for gaps/folds.
/// Invalid dates/keys/data propagate without a built-in timezone fallback.
pub fn host_wall_offset(
    paths: &HostTimezonePaths,
    key: &str,
    fields: CivilFields,
    fold: u8,
) -> Result<i32, CivilFieldsError> {
    wall_offset_in_zone(&paths.resolve(key)?, fields, fold)
}

/// Resolve a canonical wall reading on an explicitly retained TZif owner.
/// Calendar validation and gap/fold policy are identical to host_wall_offset;
/// this form lets a boundary preserve its already resolved object lifetime.
pub fn wall_offset_in_zone(
    zone: &HostTimezone,
    fields: CivilFields,
    fold: u8,
) -> Result<i32, CivilFieldsError> {
    let wall = fields.utc()?.naive_utc();
    let offsets = zone.wall_offsets(wall)?;
    Ok(if fold == 0 {
        offsets.first.seconds
    } else {
        offsets.second.seconds
    })
}

/// Obtain current/fixed-offset fields without requiring an IANA UTC data file.
/// The fixed offset is a supplied tzinfo primitive; native chrono owns calendar
/// conversion. UTC clock and integer-microsecond precision match `host_fields`.
pub fn fixed_fields(
    offset_seconds: i32,
    utc: Option<CivilFields>,
) -> Result<CivilFields, CivilFieldsError> {
    let instant = match utc {
        Some(utc) => utc.utc()?,
        None => Utc::now(),
    };
    let offset = FixedOffset::east_opt(offset_seconds)
        .ok_or_else(|| HostTimezoneError::InvalidData("invalid fixed timezone offset".into()))?;
    CivilFields::from_native(instant.with_timezone(&offset), 0)
}

#[cfg(test)]
mod factory_clock_tests;
