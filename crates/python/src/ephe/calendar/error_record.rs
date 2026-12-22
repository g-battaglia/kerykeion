//! Constructor inputs and advisory messages for public SPK errors.

use pyo3::{
    prelude::*,
    types::{PyString, PyType},
};

#[pyfunction]
#[pyo3(signature = (*, message, body_id, body_name))]
fn ephe_spk_error_fields(
    message: Bound<'_, PyString>,
    body_id: Option<i64>,
    body_name: Option<String>,
) -> (Bound<'_, PyString>, Option<i64>, Option<String>) {
    (message, body_id, body_name)
}

#[pyfunction]
#[pyo3(signature = (*, class_, body_id, body_name, horizons_id))]
fn ephe_spk_required_error_for_body<'py>(
    class_: &Bound<'py, PyType>,
    body_id: i64,
    body_name: &str,
    horizons_id: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let class = class_;
    class.call1((
        format!("SPK kernel required for {body_name} in strict precision mode. Download and register Horizons target {horizons_id}."),
        body_id,
        body_name,
    ))
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(ephe_spk_error_fields, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_spk_required_error_for_body, module)?)
}
