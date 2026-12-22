//! Typed public report entries and original-object field projection.

mod rows;
use pyo3::prelude::*;
use pyo3::types::PyList;

/// Return original supplied public point objects in Core-selected field order.
#[pyfunction]
#[pyo3(signature = (*, subject, field))]
fn report_subject_collection<'py>(
    subject: &Bound<'py, PyAny>,
    field: &str,
) -> PyResult<Bound<'py, PyList>> {
    let names: Vec<String> = subject.getattr(field)?.extract()?;
    let names = kerykeion_core::foundation::utilities::collection_fields(&names);
    PyList::new(
        subject.py(),
        names
            .iter()
            .map(|name| subject.getattr(name.as_str()))
            .collect::<PyResult<Vec<_>>>()?,
    )
}

fn effective(
    fallbacks: &Bound<'_, PyAny>,
    requested_identifier: &str,
    requested_value: &str,
    used: &str,
) -> PyResult<String> {
    let records = fallbacks.try_iter()?.collect::<PyResult<Vec<_>>>()?;
    let identifiers = records
        .iter()
        .map(|record| {
            record
                .getattr("requested_house_system_identifier")?
                .extract()
        })
        .collect::<PyResult<Vec<String>>>()?;
    let index = kerykeion_core::foundation::models::house_defaults::matching_index(
        &identifiers,
        requested_identifier,
    );
    let selected: Option<String> = index
        .map(|index| records[index].getattr(used)?.extract())
        .transpose()?
        .flatten();
    match kerykeion_core::foundation::models::house_defaults::effective_text(selected.as_deref()) {
        Some(selected) => Ok(selected.to_owned()),
        None => Ok(requested_value.to_owned()),
    }
}
#[pyfunction]
#[pyo3(signature = (*, fallbacks, requested_identifier))]
fn report_effective_houses_identifier(
    fallbacks: &Bound<'_, PyAny>,
    requested_identifier: &str,
) -> PyResult<String> {
    effective(
        fallbacks,
        requested_identifier,
        requested_identifier,
        "used_house_system_identifier",
    )
}

#[pyfunction]
#[pyo3(signature = (*, fallbacks, requested_identifier, requested_name))]
fn report_effective_houses_name(
    fallbacks: &Bound<'_, PyAny>,
    requested_identifier: &str,
    requested_name: &str,
) -> PyResult<String> {
    effective(
        fallbacks,
        requested_identifier,
        requested_name,
        "used_house_system_name",
    )
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    rows::register(module)?;
    module.add_function(wrap_pyfunction!(report_subject_collection, module)?)?;
    module.add_function(wrap_pyfunction!(
        report_effective_houses_identifier,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(report_effective_houses_name, module)?)?;
    Ok(())
}
