//! Public field conversion and explicit exception transport for typed boundaries.

use pyo3::exceptions::{PyAttributeError, PyValueError};
use pyo3::prelude::*;

/// Read an optional declared public field and propagate non-attribute failures.
pub(super) fn optional_attr<'py>(
    object: &Bound<'py, PyAny>,
    name: &str,
) -> PyResult<Bound<'py, PyAny>> {
    match object.getattr(name) {
        Ok(value) => Ok(value),
        Err(error) if error.is_instance_of::<PyAttributeError>(object.py()) => {
            Ok(object.py().None().into_bound(object.py()))
        }
        Err(error) => Err(error),
    }
}

/// Construct the public application exception with its explicit cause/context.
/// An exception-constructor failure retains the supplied cause as context.
pub(super) fn application_error(py: Python<'_>, message: &str, cause: Option<PyErr>) -> PyErr {
    match py
        .import("kerykeion.schemas.exceptions")
        .and_then(|m| m.getattr("KerykeionException"))
        .and_then(|class| class.call1((message,)))
    {
        Ok(value) => {
            let error = PyErr::from_value(value);
            if let Some(cause) = cause {
                error.set_context(py, Some(cause.clone_ref(py)));
                error.set_cause(py, Some(cause));
            }
            error
        }
        Err(error) => match cause {
            Some(context) => caught_error(py, error, context),
            None => error,
        },
    }
}

/// Attach an explicit context while preserving the original exception object.
/// Reusing the same object never creates a self-referential context.
pub(super) fn caught_error(py: Python<'_>, error: PyErr, context: PyErr) -> PyErr {
    if !error.value(py).is(context.value(py)) {
        error.set_context(py, Some(context));
    }
    error
}

/// Convert exactly the declared number of callback result values at the boundary.
/// Iterator errors propagate unchanged; malformed lengths receive a clear error.
pub(super) fn unpack<'py>(
    object: &Bound<'py, PyAny>,
    count: usize,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let mut iterator = object.try_iter()?;
    let mut values = Vec::with_capacity(count);
    for _ in 0..count {
        match iterator.next().transpose()? {
            Some(value) => values.push(value),
            None => {
                return Err(PyValueError::new_err(format!(
                    "callback result requires {count} values, received {}",
                    values.len(),
                )));
            }
        }
    }
    if iterator.next().transpose()?.is_some() {
        return Err(PyValueError::new_err(format!(
            "callback result requires exactly {count} values",
        )));
    }
    Ok(values)
}
