//! Typed civil/cusp admission and canonical annual-profection projection.

use std::cell::RefCell;

use kerykeion_core::foundation::enums::Sign;
use kerykeion_core::foundation::error::KerykeionError;
use kerykeion_core::techniques::profections::{
    HOUSE_CUSP_FIELDS, ProfectionsFactory, ProfectionsInput,
};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};

use crate::canonical::optional_attr;
use crate::convert::{civil_fields, core_error, validate_fields};

/// Capture only the public civil fields and cusp signs used by this calculation.
fn input(subject: &Bound<'_, PyAny>) -> PyResult<ProfectionsInput> {
    let mut cusp_signs = [None; 12];
    for (index, field) in HOUSE_CUSP_FIELDS.iter().enumerate() {
        let cusp = optional_attr(subject, field)?;
        if !cusp.is_none() {
            let sign: String = cusp.getattr("sign")?.extract()?;
            cusp_signs[index] = Some(
                Sign::ORDERED
                    .into_iter()
                    .find(|candidate| candidate.code() == sign)
                    .ok_or_else(|| PyValueError::new_err("invalid zodiac sign"))?,
            );
        }
    }
    let (birth, timezone) = civil_fields(subject)?;
    Ok(ProfectionsInput {
        birth,
        timezone,
        cusp_signs,
    })
}

/// Build each canonical year once and reuse its selected instance as current.
fn project<'py>(
    py: Python<'py>,
    value: kerykeion_core::techniques::profections::Profections,
) -> PyResult<Bound<'py, PyAny>> {
    let years = PyList::empty(py);
    let mut current = py.None().into_bound(py);
    for year in value.years {
        let fields = PyDict::new(py);
        fields.set_item("age", year.age)?;
        fields.set_item("house", year.house)?;
        fields.set_item("sign", year.sign.code())?;
        fields.set_item("lord", year.lord)?;
        fields.set_item("year_start", year.year_start)?;
        fields.set_item("year_end", year.year_end)?;
        let model = validate_fields(py, "ProfectionYearModel", fields.as_any())?;
        if year.age == value.current.age {
            current = model.clone();
        }
        years.append(model)?;
    }
    let fields = PyDict::new(py);
    fields.set_item("current", current)?;
    fields.set_item("years", years)?;
    validate_fields(py, "ProfectionsModel", fields.as_any())
}

/// Convert once, execute the shared typed Core window, and project public models.
#[pyfunction]
#[pyo3(signature=(*, subject, target_date, years_before, years_after))]
fn profections_from_subject<'py>(
    py: Python<'py>,
    subject: &Bound<'py, PyAny>,
    target_date: Option<&str>,
    years_before: i64,
    years_after: i64,
) -> PyResult<Bound<'py, PyAny>> {
    let subject = input(subject)?;
    let paths = if target_date.is_none() {
        Some(crate::host_timezone_bridge::python_paths(py)?)
    } else {
        None
    };
    let warnings = RefCell::new(Vec::new());
    let result = ProfectionsFactory::from_input(
        &subject,
        target_date,
        years_before,
        years_after,
        |timezone| {
            let paths = paths.as_ref().ok_or_else(|| {
                KerykeionError::InvalidConfiguration(
                    "current profection target requires captured timezone paths".into(),
                )
            })?;
            let (now, records) =
                kerykeion_core::foundation::time::clock::native_local_now_for_timezone(
                    timezone, paths,
                )?;
            *warnings.borrow_mut() = records;
            Ok(now)
        },
    );
    for message in warnings.into_inner() {
        crate::diagnostics::python_logger(py, "kerykeion.utilities")?
            .call_method1("warning", (message,))?;
    }
    project(py, result.map_err(|error| core_error(py, error))?)
}

/// Publish the typed public factory delegate.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(profections_from_subject, module)?)?;
    Ok(())
}
