//! Selected SDK argument admission for typed ephemeris calls.
use pyo3::{
    prelude::*,
    types::{PyDict, PyTuple},
};

/// Admit the public one-operand call before integer conversion or lookup.
pub(crate) fn single_operand<'py>(
    args: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
    leb: bool,
    operation: &str,
    name: &str,
) -> PyResult<Bound<'py, PyAny>> {
    use pyo3::exceptions::PyTypeError;

    let positional = args.len();
    let keywords = kwargs.map_or(0, PyDictMethods::len);
    if !leb && positional + keywords > 1 {
        let kind = if positional == 0 {
            "keyword argument"
        } else {
            "argument"
        };
        return Err(PyTypeError::new_err(format!(
            "function takes at most 1 {kind} ({} given)",
            positional + keywords
        )));
    }
    if positional > 1 {
        return Err(PyTypeError::new_err(format!(
            "{operation}() takes 1 positional arguments but {positional} were given"
        )));
    }
    let named = kwargs
        .map(|values| values.get_item(name))
        .transpose()?
        .flatten();
    if leb && let Some(kwargs) = kwargs {
        for (key, _) in kwargs.iter() {
            if key.extract::<&str>()? != name {
                return Err(PyTypeError::new_err(format!(
                    "{operation}() got an unexpected keyword argument {}",
                    key.repr()?.to_str()?
                )));
            }
        }
    }
    if positional == 1 {
        if named.is_some() {
            return Err(PyTypeError::new_err(format!(
                "{operation}() got multiple values for argument '{name}'",
            )));
        }
        return args.get_item(0);
    }
    named.ok_or_else(|| {
        PyTypeError::new_err(if leb {
            format!("{operation}() missing 1 required positional argument: '{name}'")
        } else {
            format!("function missing required argument '{name}' (pos 1)")
        })
    })
}

/// Extract a Lib operand, retaining the typed SDK note on the original exception.
pub(crate) fn lib_operand<'a, 'py, T: FromPyObject<'a, 'py, Error = PyErr>>(
    value: &'a Bound<'py, PyAny>,
    operand: &str,
) -> PyResult<T> {
    value.extract::<T>().inspect_err(|error| {
        let _ = error.add_note(value.py(), format!("while processing '{operand}'"));
    })
}
