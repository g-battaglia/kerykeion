//! Public projections of the canonical Vedic mansion table and placement.

use kerykeion_core::analysis::vedic;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};

#[pyfunction]
#[pyo3(signature = (*, index))]
fn vedic_dasha_lord(index: i64) -> &'static str {
    vedic::dasha_lord(index)
}

#[pyfunction]
fn vedic_nakshatra_table(py: Python<'_>) -> PyResult<Bound<'_, PyList>> {
    PyList::new(py, vedic::NAKSHATRAS)
}

#[pyfunction]
#[pyo3(signature = (*, longitude))]
fn vedic_calculate_nakshatra(py: Python<'_>, longitude: f64) -> PyResult<Bound<'_, PyDict>> {
    let placement = vedic::try_calculate_nakshatra(longitude)
        .map_err(|error| crate::convert::core_error(py, error))?;
    let result = PyDict::new(py);
    result.set_item("nakshatra", placement.name)?;
    result.set_item("nakshatra_number", placement.number)?;
    result.set_item("nakshatra_pada", placement.pada)?;
    result.set_item("nakshatra_lord", placement.lord)?;
    Ok(result)
}

/// Register Vedic mansion and Dasha projections.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(vedic_dasha_lord, module)?)?;
    module.add_function(wrap_pyfunction!(vedic_nakshatra_table, module)?)?;
    module.add_function(wrap_pyfunction!(vedic_calculate_nakshatra, module)?)?;
    Ok(())
}
