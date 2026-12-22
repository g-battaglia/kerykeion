//! Checked keyword records at the Python boundary.

use pyo3::conversion::FromPyObjectOwned;
use pyo3::exceptions::PyTypeError;
use pyo3::prelude::*;
use pyo3::types::PyDict;

/// Read a complete request whose defaults have already been applied in Python.
///
/// An optional value may be `None`, but omitting its keyword is still an error.
pub(crate) fn extract_complete<'py, T: FromPyObjectOwned<'py>>(
    py: Python<'py>,
    input: Option<&Bound<'py, PyDict>>,
    keys: &[&str],
) -> PyResult<T> {
    extract(py, input, keys, keys)
}

/// Check the request keys, then extract the declared fields once.
pub(crate) fn extract<'py, T: FromPyObjectOwned<'py>>(
    py: Python<'py>,
    input: Option<&Bound<'py, PyDict>>,
    accepted: &[&str],
    required: &[&str],
) -> PyResult<T> {
    let empty;
    let input = match input {
        Some(input) => input,
        None => {
            empty = PyDict::new(py);
            &empty
        }
    };
    let mut required_seen = 0;
    for (key, _) in input.iter() {
        let key = key.cast::<pyo3::types::PyString>()?.to_str()?;
        if !accepted.contains(&key) {
            return Err(PyTypeError::new_err(format!("Unexpected keyword {key:?}")));
        }
        if required.contains(&key) {
            required_seen += 1;
        }
    }
    if required_seen != required.len() {
        for key in required {
            if !input.contains(key)? {
                return Err(PyTypeError::new_err(format!(
                    "Missing required keyword {key:?}"
                )));
            }
        }
    }
    input.extract::<T>().map_err(|error| {
        let error: PyErr = error.into();
        // A derived request adds an internal field label around conversion errors.
        // Return the same error object as a direct Python argument conversion.
        error.cause(py).unwrap_or(error)
    })
}
