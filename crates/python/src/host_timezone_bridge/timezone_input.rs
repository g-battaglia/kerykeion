//! Typed datetime/tzinfo boundary for the public timezone utility functions.

use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike, Utc};
use kerykeion_core::foundation::host_timezone::helpers::{
    self as core, LocalReading, OffsetReading, TimezoneService, WallReadings,
};
use kerykeion_core::foundation::host_timezone::{HostTimezone, HostTimezonePaths};
use pyo3::exceptions::{PyOSError, PyOverflowError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDateTime, PyDelta, PyDict};
use std::cell::RefCell;

use crate::convert::{callback_error, core_error};

/// One entry-local configuration snapshot, only acquired by IANA resolution.
struct Paths<'py> {
    py: Python<'py>,
    value: RefCell<Option<HostTimezonePaths>>,
}

impl<'py> Paths<'py> {
    fn new(py: Python<'py>) -> Self {
        Self {
            py,
            value: RefCell::new(None),
        }
    }

    fn get(&self) -> PyResult<HostTimezonePaths> {
        if let Some(paths) = self.value.borrow().as_ref() {
            return Ok(paths.clone());
        }
        let paths = super::python_paths(self.py)?;
        *self.value.borrow_mut() = Some(paths.clone());
        Ok(paths)
    }

    fn resolve(&self, key: &str) -> PyResult<HostTimezone> {
        self.get()?
            .resolve(key)
            .map_err(|error| super::timezone_error(self.py, error))
    }
}

/// Direct public datetime fields, before native calendar/offset work.
struct DateInput<'py> {
    wall: NaiveDateTime,
    fold: u8,
    zone: Option<Bound<'py, PyAny>>,
}

fn date_input<'py>(value: &Bound<'py, PyAny>) -> PyResult<DateInput<'py>> {
    let value = value.cast::<PyDateTime>()?;
    let year = value.getattr("year")?.extract()?;
    let month = value.getattr("month")?.extract()?;
    let day = value.getattr("day")?.extract()?;
    let hour = value.getattr("hour")?.extract()?;
    let minute = value.getattr("minute")?.extract()?;
    let second = value.getattr("second")?.extract()?;
    let microsecond = value.getattr("microsecond")?.extract()?;
    let wall = NaiveDate::from_ymd_opt(year, month, day)
        .and_then(|date| date.and_hms_micro_opt(hour, minute, second, microsecond))
        .ok_or_else(|| PyValueError::new_err("datetime components are outside the native range"))?;
    let timezone = value.getattr("tzinfo")?;
    Ok(DateInput {
        wall,
        fold: value.getattr("fold")?.extract()?,
        zone: (!timezone.is_none()).then_some(timezone),
    })
}

/// One canonical datetime converted at entry using the shared timezone owner.
/// Original timezone and fold are retained only for public output construction.
pub(crate) struct DateSnapshot<'py> {
    pub(crate) wall: NaiveDateTime,
    pub(crate) utc: Option<chrono::DateTime<Utc>>,
    pub(crate) fold: u8,
    pub(crate) zone: Option<Bound<'py, PyAny>>,
}

/// Convert one batch with a single lazy public timezone-path capture.
/// Native timezone math resolves aware instants; naive clocks remain naive.
/// Builtin timezone admission, lookup and original errors stay in this owner.
pub(crate) fn datetime_snapshots<'py>(
    values: &[Bound<'py, PyAny>],
) -> PyResult<Vec<DateSnapshot<'py>>> {
    let Some(first) = values.first() else {
        return Ok(Vec::new());
    };
    let py = first.py();
    let paths = Paths::new(py);
    snapshots_using(values, &paths)
}

/// Convert an entry's datetimes using its already captured public timezone paths.
/// This does not read TZPATH again or retain caller values across calls.
pub(crate) fn datetime_snapshots_with_paths<'py>(
    values: &[Bound<'py, PyAny>],
    paths: &HostTimezonePaths,
) -> PyResult<Vec<DateSnapshot<'py>>> {
    let Some(first) = values.first() else {
        return Ok(Vec::new());
    };
    let paths = Paths {
        py: first.py(),
        value: RefCell::new(Some(paths.clone())),
    };
    snapshots_using(values, &paths)
}

fn snapshots_using<'py>(
    values: &[Bound<'py, PyAny>],
    paths: &Paths<'py>,
) -> PyResult<Vec<DateSnapshot<'py>>> {
    let py = paths.py;
    values
        .iter()
        .map(|value| {
            let input = date_input(value)?;
            let utc = match &input.zone {
                Some(original) => {
                    let zone = Zone::capture(original.clone(), paths)?;
                    Some(
                        core::moment_to_utc(&zone, input.wall, input.fold)
                            .map_err(|e| core_error(py, e))?,
                    )
                }
                None => None,
            };
            Ok(DateSnapshot {
                wall: input.wall,
                utc,
                fold: input.fold,
                zone: input.zone,
            })
        })
        .collect()
}

fn datetime<'py>(
    py: Python<'py>,
    wall: NaiveDateTime,
    zone: Option<&Bound<'py, PyAny>>,
    fold: u8,
) -> PyResult<Bound<'py, PyAny>> {
    if !(1..=9999).contains(&wall.year()) {
        return Err(PyOverflowError::new_err("date value out of range"));
    }
    let options = PyDict::new(py);
    options.set_item("fold", fold)?;
    let zone = zone.cloned().unwrap_or_else(|| py.None().into_bound(py));
    py.import("datetime")?.getattr("datetime")?.call(
        (
            wall.year(),
            wall.month(),
            wall.day(),
            wall.hour(),
            wall.minute(),
            wall.second(),
            wall.nanosecond() / 1000,
            zone,
        ),
        Some(&options),
    )
}

fn offset(value: &Bound<'_, PyAny>) -> PyResult<Option<i64>> {
    if value.is_none() {
        return Ok(None);
    }
    let value = value.cast::<PyDelta>()?;
    core::offset_microseconds(
        value.getattr("days")?.extract()?,
        value.getattr("seconds")?.extract()?,
        value.getattr("microseconds")?.extract()?,
    )
    .map(Some)
    .map_err(|error| core_error(value.py(), error))
}

enum ZoneKind {
    Native(HostTimezone),
    Fixed(OffsetReading),
}

struct Zone<'py> {
    original: Bound<'py, PyAny>,
    kind: ZoneKind,
    label: String,
}

impl<'py> Zone<'py> {
    fn capture(value: Bound<'py, PyAny>, paths: &Paths<'py>) -> PyResult<Self> {
        let py = value.py();
        let zoneinfo = py.import("zoneinfo")?.getattr("ZoneInfo")?;
        if value.get_type().is(&zoneinfo) {
            let key = value.getattr("key")?.extract::<Option<String>>()?;
            if let Some(key) = key {
                let native = paths.resolve(&key)?;
                return Ok(Self {
                    original: value,
                    kind: ZoneKind::Native(native),
                    label: key,
                });
            }
            return Err(PyTypeError::new_err(
                "ZoneInfo must have an IANA key; opaque keyless timezone state is not supported",
            ));
        }
        let fixed_type = py.import("datetime")?.getattr("timezone")?;
        if value.get_type().is(&fixed_type) {
            let micros = offset(&value.call_method1("utcoffset", (py.None(),))?)?;
            let name = value.call_method1("tzname", (py.None(),))?.extract()?;
            let label = value.str()?.extract()?;
            return Ok(Self {
                original: value,
                kind: ZoneKind::Fixed(OffsetReading {
                    microseconds: micros,
                    name,
                }),
                label,
            });
        }
        Err(PyTypeError::new_err(
            "timezone must be an IANA ZoneInfo or datetime.timezone; overridden tzinfo protocols are not supported",
        ))
    }
}

impl TimezoneService for Zone<'_> {
    fn readings(&self, wall: NaiveDateTime) -> kerykeion_core::Result<WallReadings> {
        let py = self.original.py();
        let read = || -> PyResult<WallReadings> {
            match &self.kind {
                ZoneKind::Native(zone) => {
                    let pair = zone
                        .wall_offsets(wall)
                        .map_err(|error| super::timezone_error(py, error))?;
                    let convert = |value: kerykeion_core::foundation::host_timezone::HostOffset| -> PyResult<OffsetReading> {
                        Ok(OffsetReading { microseconds: Some(core::offset_microseconds(0, i64::from(value.seconds), 0).map_err(|error| core_error(py, error))?), name: Some(value.abbreviation) })
                    };
                    Ok(WallReadings {
                        first: convert(pair.first)?,
                        second: convert(pair.second)?,
                    })
                }
                ZoneKind::Fixed(reading) => Ok(WallReadings {
                    first: reading.clone(),
                    second: reading.clone(),
                }),
            }
        };
        read().map_err(callback_error)
    }

    fn at_utc(&self, instant: chrono::DateTime<Utc>) -> kerykeion_core::Result<LocalReading> {
        let py = self.original.py();
        let project = || -> PyResult<LocalReading> {
            match &self.kind {
                ZoneKind::Native(zone) => {
                    let (value, fold) =
                        kerykeion_core::foundation::time::clock::civil_at(zone, instant)
                            .map_err(|error| super::timezone_error(py, error))?;
                    let reading = zone
                        .offset_at(instant.timestamp())
                        .map_err(|error| super::timezone_error(py, error))?;
                    Ok(LocalReading {
                        wall: value.naive_local(),
                        fold,
                        offset: OffsetReading {
                            microseconds: Some(
                                core::offset_microseconds(0, i64::from(reading.seconds), 0)
                                    .map_err(|error| core_error(py, error))?,
                            ),
                            name: Some(reading.abbreviation),
                        },
                        fixed_seconds: None,
                        information: Vec::new(),
                    })
                }
                ZoneKind::Fixed(offset) => core::fixed_reading(instant, offset.clone())
                    .map_err(|error| core_error(py, error)),
            }
        };
        project().map_err(callback_error)
    }

    fn label(&self) -> &str {
        &self.label
    }
}

fn project<'py>(
    py: Python<'py>,
    reading: LocalReading,
    original: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    for message in &reading.information {
        crate::diagnostics::python_logger(py, "kerykeion.utilities")?
            .call_method1("info", (message,))?;
    }
    let fixed;
    let timezone = if let Some(seconds) = reading.fixed_seconds {
        let delta = py.import("datetime")?.getattr("timedelta")?.call(
            (),
            Some(&{
                let values = PyDict::new(py);
                values.set_item("seconds", seconds)?;
                values
            }),
        )?;
        fixed = py
            .import("datetime")?
            .getattr("timezone")?
            .call1((delta,))?;
        &fixed
    } else {
        original
    };
    datetime(py, reading.wall, Some(timezone), reading.fold)
}

#[pyfunction]
#[pyo3(signature = (*, wall, zone))]
fn timezone_is_nonexistent<'py>(
    py: Python<'py>,
    wall: &Bound<'py, PyAny>,
    zone: Bound<'py, PyAny>,
) -> PyResult<bool> {
    let paths = Paths::new(py);
    let wall = date_input(wall)?;
    let zone = Zone::capture(zone, &paths)?;
    core::is_nonexistent(&zone, wall.wall).map_err(|error| core_error(py, error))
}

#[pyfunction]
#[pyo3(signature = (*, wall, zone))]
fn timezone_is_ambiguous<'py>(
    py: Python<'py>,
    wall: &Bound<'py, PyAny>,
    zone: Bound<'py, PyAny>,
) -> PyResult<bool> {
    let paths = Paths::new(py);
    let wall = date_input(wall)?;
    let zone = Zone::capture(zone, &paths)?;
    core::is_ambiguous(&zone, wall.wall).map_err(|error| core_error(py, error))
}

#[pyfunction]
#[pyo3(signature = (*, wall, zone, is_dst))]
fn timezone_localize<'py>(
    py: Python<'py>,
    wall: &Bound<'py, PyAny>,
    zone: Bound<'py, PyAny>,
    is_dst: Option<Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let is_dst = is_dst.map(|value| value.is_truthy()).transpose()?;
    localize_datetime(py, wall, zone, is_dst)
}

/// Shared canonical datetime projection over the same typed localization owner.
/// The optional flag is already converted; public timezone fields/callbacks and
/// OD-1 configuration are captured once by this boundary.
pub(crate) fn localize_datetime<'py>(
    py: Python<'py>,
    wall: &Bound<'py, PyAny>,
    zone: Bound<'py, PyAny>,
    is_dst: Option<bool>,
) -> PyResult<Bound<'py, PyAny>> {
    let paths = Paths::new(py);
    let wall = date_input(wall)?;
    let zone = Zone::capture(zone, &paths)?;
    let result = core::localize(&zone, wall.wall, wall.fold, is_dst)
        .map_err(|error| core_error(py, error))?;
    project(py, result, &zone.original)
}

#[pyfunction]
#[pyo3(signature = (*, wall, zone, longitude, is_dst))]
fn timezone_localize_lmt<'py>(
    py: Python<'py>,
    wall: &Bound<'py, PyAny>,
    zone: Bound<'py, PyAny>,
    longitude: f64,
    is_dst: Option<Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let paths = Paths::new(py);
    let wall = date_input(wall)?;
    let zone = Zone::capture(zone, &paths)?;
    let is_dst = is_dst.map(|value| value.is_truthy()).transpose()?;
    let result = core::localize_with_lmt(&zone, wall.wall, wall.fold, longitude, is_dst)
        .map_err(|error| core_error(py, error))?;
    project(py, result, &zone.original)
}

#[pyfunction]
#[pyo3(signature = (*, instant, zone, longitude))]
fn timezone_utc_lmt<'py>(
    py: Python<'py>,
    instant: &Bound<'py, PyAny>,
    zone: Bound<'py, PyAny>,
    longitude: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let paths = Paths::new(py);
    let instant = date_input(instant)?;
    let source = instant
        .zone
        .ok_or_else(|| PyTypeError::new_err("datetime must be timezone-aware"))?;
    let source = Zone::capture(source, &paths)?;
    let target = Zone::capture(zone, &paths)?;
    let utc = core::moment_to_utc(&source, instant.wall, instant.fold)
        .map_err(|error| core_error(py, error))?;
    let result =
        core::utc_with_lmt(&target, utc, longitude).map_err(|error| core_error(py, error))?;
    project(py, result, &target.original)
}

#[pyfunction]
#[pyo3(signature = (*, key))]
pub(crate) fn timezone_safe<'py>(
    py: Python<'py>,
    key: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let result = (|| -> PyResult<Bound<'py, PyAny>> {
        let name = key.extract::<String>()?;
        let zone = Paths::new(py).resolve(&name)?;
        super::construct_zone(py, &name, &zone)
    })();
    result.map_err(|cause| {
        let recoverable = cause.is_instance_of::<PyTypeError>(py)
            || cause.is_instance_of::<PyValueError>(py)
            || cause.is_instance_of::<PyOSError>(py)
            || py
                .import("zoneinfo")
                .and_then(|module| module.getattr("ZoneInfoNotFoundError"))
                .and_then(|class| cause.value(py).is_instance(&class))
                .unwrap_or(false);
        if !recoverable {
            return cause;
        }
        let representation = key.repr().and_then(|value| value.extract::<String>());
        match representation {
            Ok(representation) => crate::canonical::application_error(
                py,
                &kerykeion_core::foundation::time::timezone_admission::diagnostic(&representation),
                Some(cause),
            ),
            Err(error) => error,
        }
    })
}

#[pyfunction]
#[pyo3(signature = (*, subject))]
fn timezone_subject_now<'py>(
    py: Python<'py>,
    subject: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let key = crate::canonical::optional_attr(subject, "tz_str")?
        .extract::<Option<String>>()?
        .unwrap_or_default();
    let paths = if key.is_empty() {
        HostTimezonePaths {
            directories: Vec::new(),
            package_fallback: None,
            ignored_relative: Vec::new(),
        }
    } else {
        super::python_paths(py)?
    };
    let (wall, fold, warnings) =
        kerykeion_core::foundation::time::clock::native_local_now_details_for_timezone(
            &key, &paths,
        )
        .map_err(|error| core_error(py, error))?;
    for warning in warnings {
        crate::diagnostics::python_logger(py, "kerykeion.utilities")?
            .call_method1("warning", (warning,))?;
    }
    datetime(py, wall, None, fold)
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(timezone_is_nonexistent, module)?)?;
    module.add_function(wrap_pyfunction!(timezone_is_ambiguous, module)?)?;
    module.add_function(wrap_pyfunction!(timezone_localize, module)?)?;
    module.add_function(wrap_pyfunction!(timezone_localize_lmt, module)?)?;
    module.add_function(wrap_pyfunction!(timezone_utc_lmt, module)?)?;
    module.add_function(wrap_pyfunction!(timezone_safe, module)?)?;
    module.add_function(wrap_pyfunction!(timezone_subject_now, module)?)?;
    Ok(())
}
