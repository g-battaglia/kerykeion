//! Typed pure-angle operations of the actual native facade.
use crate::convert::ephe::EphemerisHandle;
use crate::ephe_calendar::{
    arguments::{lib_operand, single_operand},
    rotation::operands,
};
use pyo3::{
    ffi,
    prelude::*,
    types::{PyDict, PyTuple},
};
use std::ffi::CStr;

/// Capture the engine before a real-number conversion can re-enter the facade.
pub(crate) fn engine(handle: &EphemerisHandle) -> &'static str {
    if handle.facade_is_leb() {
        "leb"
    } else {
        "swiss"
    }
}

pub(crate) fn scalar(
    engine: &str,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    operation: &str,
) -> PyResult<f64> {
    if engine == "leb" {
        let value = single_operand(args, kwargs, true, operation, "x")?;
        lib_operand(&value, "x")
    } else {
        swiss_angles(args, kwargs, [c"x", c""], false).map(|(value, _)| value)
    }
}

pub(crate) fn pair(
    engine: &str,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    operation: &str,
    names: [&CStr; 2],
) -> PyResult<(f64, f64)> {
    if engine == "leb" {
        let names = names.map(|name| name.to_str().expect("ASCII angle argument name"));
        let [first, second] = operands(args, kwargs, names, operation, true, 2)?;
        Ok((
            lib_operand(&first.expect("first angle"), names[0])?,
            lib_operand(&second.expect("second angle"), names[1])?,
        ))
    } else {
        swiss_angles(args, kwargs, names, true)
    }
}

fn swiss_angles(
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    names: [&CStr; 2],
    pair: bool,
) -> PyResult<(f64, f64)> {
    let mut names = [
        names[0].as_ptr().cast_mut(),
        if pair {
            names[1].as_ptr().cast_mut()
        } else {
            std::ptr::null_mut()
        },
        std::ptr::null_mut(),
    ];
    let (mut first, mut second) = (0.0f64, 0.0f64);
    // SAFETY: the keyword array is terminated and the formats take one or two double outputs.
    let parsed = unsafe {
        ffi::PyArg_ParseTupleAndKeywords(
            args.as_ptr(),
            kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
            if pair { c"dd" } else { c"d" }.as_ptr(),
            names.as_mut_ptr().cast(),
            &raw mut first,
            &raw mut second,
        )
    };
    if parsed == 0 {
        return Err(PyErr::fetch(args.py()));
    }
    Ok((first, second))
}
