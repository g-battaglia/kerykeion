//! Typed predictive admission and calendar helpers shared by public factories.
use crate::convert::{core_error, ephe::CapturedEphe};
use kerykeion_core::techniques::predictive;
use pyo3::prelude::*;

#[pyfunction]
#[pyo3(signature = (*, value))]
fn predictive_is_iso_date_only(value: &Bound<'_, PyAny>) -> bool {
    let value = value.extract::<String>().ok();
    predictive::is_iso_date_candidate(value.as_deref())
}

#[pyfunction]
#[pyo3(signature = (*, value, name))]
fn predictive_validate_day(value: &Bound<'_, PyAny>, name: &str) -> PyResult<()> {
    predictive::admit_julian_day(value.extract::<f64>().ok(), name)
        .map(|_| ())
        .map_err(|error| core_error(value.py(), error))
}

#[pyfunction]
#[pyo3(signature = (*, start, end))]
fn predictive_validate_bounds(start: &Bound<'_, PyAny>, end: &Bound<'_, PyAny>) -> PyResult<()> {
    // Each declared number is converted once. Core owns the validation order
    // and the diagnostic; no Python math or namespace is involved.
    let start_value = start.extract::<f64>().ok();
    let end_value = end.extract::<f64>().ok();
    predictive::admit_julian_day(start_value, "start_jd")
        .and_then(|_| predictive::admit_julian_day(end_value, "end_jd"))
        .map(|_| ())
        .map_err(|error| core_error(start.py(), error))
}

#[pyfunction]
#[pyo3(signature = (*, jd))]
fn predictive_iso_utc(py: Python<'_>, jd: f64) -> PyResult<String> {
    let calendar = CapturedEphe::capture(py)?;
    predictive::jd_to_iso_utc_with_calendar(&calendar, jd).map_err(|error| core_error(py, error))
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(predictive_is_iso_date_only, module)?)?;
    module.add_function(wrap_pyfunction!(predictive_validate_day, module)?)?;
    module.add_function(wrap_pyfunction!(predictive_validate_bounds, module)?)?;
    module.add_function(wrap_pyfunction!(predictive_iso_utc, module)?)?;
    Ok(())
}
