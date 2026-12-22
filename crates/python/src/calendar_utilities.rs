//! Typed public civil-calendar and duration boundaries over the shared Core owners.

use chrono::{Datelike, Timelike};
use kerykeion_core::KerykeionError;
use kerykeion_core::foundation::calendar_utilities as core;
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDateTime, PyDelta, PyFloat, PyInt};

use crate::convert::{core_error, ephe::CapturedEphe};

fn value_error(py: Python<'_>, error: KerykeionError) -> PyErr {
    match error {
        KerykeionError::InvalidDateTime(message) => PyValueError::new_err(message),
        error => core_error(py, error),
    }
}

fn datetime(py: Python<'_>, value: chrono::NaiveDateTime) -> PyResult<Bound<'_, PyDateTime>> {
    PyDateTime::new(
        py,
        value.year(),
        value.month() as u8,
        value.day() as u8,
        value.hour() as u8,
        value.minute() as u8,
        value.second() as u8,
        value.nanosecond() / 1000,
        None,
    )
}

#[pyfunction]
#[pyo3(signature = (*, subject))]
fn calendar_subject_birth<'py>(
    py: Python<'py>,
    subject: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDateTime>> {
    let (civil, _) = crate::convert::civil::civil_fields(subject)?;
    let value = core::subject_birth_datetime(&civil).map_err(|e| core_error(py, e))?;
    datetime(py, value)
}

#[pyfunction]
#[pyo3(signature = (*, subject))]
fn calendar_subject_local(
    py: Python<'_>,
    subject: &Bound<'_, PyAny>,
) -> PyResult<(i32, u8, u8, f64)> {
    let (civil, _) = crate::convert::civil::civil_fields(subject)?;
    core::subject_local(&civil).map_err(|e| core_error(py, e))
}

#[pyfunction]
#[pyo3(signature = (*, year, month, day))]
fn calendar_date(year: i64, month: i64, day: i64) -> String {
    core::format_astronomical_date(&core::IntegerDate { year, month, day })
}

#[pyfunction]
#[pyo3(signature = (*, year))]
fn calendar_leap(year: i64) -> bool {
    core::civil_leap_year(year)
}

#[pyfunction]
#[pyo3(signature = (*, value))]
fn calendar_parse(py: Python<'_>, value: &str) -> PyResult<(i32, u8, u8, f64)> {
    core::parse_target(value).map_err(|e| core_error(py, e))
}

#[pyfunction]
#[pyo3(signature = (*, jd))]
fn calendar_jd_date(py: Python<'_>, jd: f64) -> PyResult<String> {
    let calendar = CapturedEphe::capture(py)?;
    core::jd_iso(&calendar, jd, false).map_err(|e| core_error(py, e))
}

#[pyfunction]
#[pyo3(signature = (*, jd))]
fn calendar_jd_datetime(py: Python<'_>, jd: f64) -> PyResult<String> {
    let calendar = CapturedEphe::capture(py)?;
    core::jd_iso(&calendar, jd, true).map_err(|e| core_error(py, e))
}

#[pyfunction]
#[pyo3(signature = (*, year, month, day, hour))]
fn calendar_civil_jd(py: Python<'_>, year: i32, month: i32, day: i32, hour: f64) -> PyResult<f64> {
    let calendar = CapturedEphe::capture(py)?;
    core::civil_jd(
        year,
        month,
        day,
        hour,
        |year, month, day, hour, gregorian| {
            if calendar.original("julday") {
                // This utility normalizes overflowing civil components. The same
                // native calendar owner admits real components without the scalar
                // facade's month guard; integer input remains exact in this range.
                kerykeion_core::foundation::time::julian_day_calendar_real(
                    f64::from(year),
                    f64::from(month),
                    f64::from(day),
                    hour,
                    gregorian,
                )
                .map_err(|e| core_error(py, e))
            } else {
                calendar
                    .operation("julday")?
                    .call1((year, month, day, hour, i32::from(gregorian)))?
                    .extract()
            }
        },
    )
}

#[pyfunction]
#[pyo3(signature = (*, value, format))]
fn calendar_display(py: Python<'_>, value: &str, format: &str) -> PyResult<String> {
    // Runtime version selects only the existing ISO admission profile, never
    // Python datetime parsing or application calculation.
    let version = py.version_info();
    let profile = kerykeion_core::foundation::time::IsoDisplayProfile::for_python(
        version.major,
        version.minor,
    )
    .ok_or_else(|| PyValueError::new_err("unsupported ISO datetime profile"))?;
    kerykeion_core::foundation::utilities::format_iso_display_for_profile(value, format, profile)
        .map_err(|e| value_error(py, e))
}

#[pyfunction]
#[pyo3(signature = (*, value))]
fn calendar_year(py: Python<'_>, value: &str) -> PyResult<i64> {
    core::extract_year(value).map_err(|e| value_error(py, e))
}

#[pyfunction]
#[pyo3(signature = (*, value))]
fn calendar_duration(value: &Bound<'_, PyDelta>) -> PyResult<String> {
    let days: i32 = value.getattr("days")?.extract()?;
    let seconds: i32 = value.getattr("seconds")?.extract()?;
    let microseconds: i32 = value.getattr("microseconds")?.extract()?;
    // Width-preserving data assembly only; presentation and arithmetic are Core.
    Ok(core::duration_hhmm_parts(days, seconds, microseconds))
}

#[pyfunction]
#[pyo3(signature = (*, year, month, day, hour, offset))]
fn calendar_ancient(
    py: Python<'_>,
    year: i32,
    month: u8,
    day: u8,
    hour: f64,
    offset: f64,
) -> PyResult<String> {
    core::ancient_iso(year, month, day, hour, offset).map_err(|e| value_error(py, e))
}

#[pyfunction]
#[pyo3(signature = (*, value))]
fn calendar_datetime_jd(value: &Bound<'_, PyDateTime>) -> PyResult<f64> {
    let snapshot = crate::host_timezone_bridge::datetime_snapshots(&[value.clone().into_any()])?
        .into_iter()
        .next()
        .expect("one datetime input produces one snapshot");
    core::datetime_jd(snapshot.utc.map_or(snapshot.wall, |utc| utc.naive_utc()))
        .map_err(|e| core_error(value.py(), e))
}

#[pyfunction]
#[pyo3(signature = (*, jd))]
fn calendar_jd_python_datetime<'py>(
    py: Python<'py>,
    jd: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDateTime>> {
    use kerykeion_core::foundation::utilities::DegreeInput;
    let input = if jd.is_instance_of::<PyBool>() {
        DegreeInput::Boolean(jd.extract()?)
    } else if jd.is_instance_of::<PyInt>() {
        DegreeInput::Integer(jd.extract()?)
    } else if jd.is_instance_of::<PyFloat>() {
        DegreeInput::Float(jd.extract()?)
    } else {
        return Err(PyTypeError::new_err(
            "Julian Day must be an integer or float",
        ));
    };
    let value = core::julian_datetime_input(input).map_err(|e| value_error(py, e))?;
    datetime(py, value)
}

/// Register typed calendar boundaries; no tuple dispatcher or host policy remains.
pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(calendar_subject_birth, module)?)?;
    module.add_function(wrap_pyfunction!(calendar_subject_local, module)?)?;
    module.add_function(wrap_pyfunction!(calendar_date, module)?)?;
    module.add_function(wrap_pyfunction!(calendar_leap, module)?)?;
    module.add_function(wrap_pyfunction!(calendar_parse, module)?)?;
    module.add_function(wrap_pyfunction!(calendar_jd_date, module)?)?;
    module.add_function(wrap_pyfunction!(calendar_jd_datetime, module)?)?;
    module.add_function(wrap_pyfunction!(calendar_civil_jd, module)?)?;
    module.add_function(wrap_pyfunction!(calendar_display, module)?)?;
    module.add_function(wrap_pyfunction!(calendar_year, module)?)?;
    module.add_function(wrap_pyfunction!(calendar_duration, module)?)?;
    module.add_function(wrap_pyfunction!(calendar_ancient, module)?)?;
    module.add_function(wrap_pyfunction!(calendar_datetime_jd, module)?)?;
    module.add_function(wrap_pyfunction!(calendar_jd_python_datetime, module)?)?;
    Ok(())
}
