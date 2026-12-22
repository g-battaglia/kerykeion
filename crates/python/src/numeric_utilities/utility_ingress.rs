//! Typed text conversion, logging projection and immutable declaration values.
//!
//! No caller frame, module namespace, compiled declaration or private provenance
//! participates. Each public text input is converted once before Core runs.

use kerykeion_core::foundation::utilities;
use pyo3::prelude::*;
use pyo3::types::PyDict;

/// Return the public utility logger from Python's ordinary logging service.
/// The canonical name is stable across the package's flat import facade.
#[pyfunction]
fn utility_logger(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    crate::diagnostics::python_logger(py, "kerykeion.utilities")
}

/// Configure the public logging service with Core's selected level.
/// Strings are case-insensitive; missing/unknown values select INFO. Formatting
/// and records remain Python logging's responsibility; service errors propagate.
#[pyfunction(signature=(*, level))]
fn utility_setup_logging(py: Python<'_>, level: Option<String>) -> PyResult<()> {
    let level = utilities::utility_ingress::logging_level(level.as_deref().unwrap_or_default());
    let logging = py.import("logging")?;
    let options = PyDict::new(py);
    options.set_item(
        "format",
        "%(asctime)s - %(name)s - %(levelname)s - %(message)s",
    )?;
    options.set_item("level", level)?;
    logging.getattr("basicConfig")?.call((), Some(&options))?;
    crate::diagnostics::python_logger(py, "kerykeion.utilities")?
        .call_method1("setLevel", (level,))?;
    Ok(())
}

/// Convert the public value to text once and remove illegal controls in Core.
/// Preserve tab, LF and CR; remove other C0 controls and DEL. A failing public
/// __str__ returns its original exception before any Core operation executes.
#[pyfunction]
#[pyo3(signature = (*, value))]
fn utility_strip_controls(value: &Bound<'_, PyAny>) -> PyResult<String> {
    let text = value.str()?.extract::<String>()?;
    Ok(utilities::strip_illegal_control_chars(&text))
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(utility_logger, module)?)?;
    module.add_function(wrap_pyfunction!(utility_setup_logging, module)?)?;
    module.add_function(wrap_pyfunction!(utility_strip_controls, module)?)?;
    Ok(())
}
