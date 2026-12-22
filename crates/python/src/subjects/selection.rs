//! Typed declaration services retained by existing transit/producer consumers.
//!
//! Point selection and birth preparation use their typed Core owners. These
//! two accessors perform no namespace, catalog, source-code or object-policy IO.

use kerykeion_core::subjects::subject_selection;
use pyo3::prelude::*;
use pyo3::types::PyFrozenSet;

/// Project the existing typed perspective's center as ordinary point names.
/// Unknown/absent private helper inputs have no center; no backend is captured.
#[pyfunction(signature=(*, perspective))]
fn subject_selection_source_center(perspective: Option<&str>) -> Vec<&'static str> {
    subject_selection::perspective_center_names(perspective)
}

/// Build the immutable geocentric body declaration from native public settings.
#[pyfunction]
fn subject_selection_geocentric_ids(py: Python<'_>) -> PyResult<Bound<'_, PyFrozenSet>> {
    PyFrozenSet::new(py, subject_selection::native_geocentric_body_ids())
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(subject_selection_source_center, module)?)?;
    module.add_function(wrap_pyfunction!(subject_selection_geocentric_ids, module)?)?;
    Ok(())
}
