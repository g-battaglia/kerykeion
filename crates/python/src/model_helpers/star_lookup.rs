//! Typed fixed-star name admission and original public model projection.

use pyo3::{prelude::*, types::PyList};

/// Snapshot declared names once and select through the shared typed Core kernel.
/// The returned object is the original public point, preserving shared references.
#[pyfunction]
#[pyo3(signature = (*, stars, name))]
fn model_find_fixed_star<'py>(
    stars: &Bound<'py, PyList>,
    name: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let py = stars.py();
    let records: Vec<_> = stars.iter().collect();
    let names = records
        .iter()
        .map(|point| point.getattr("name")?.extract::<String>())
        .collect::<PyResult<Vec<_>>>()?;
    let index = kerykeion_core::foundation::models::star_lookup::find_index(
        name,
        names.iter().map(String::as_str),
    );
    Ok(index.map_or_else(|| py.None().into_bound(py), |index| records[index].clone()))
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(model_find_fixed_star, module)?)
}
