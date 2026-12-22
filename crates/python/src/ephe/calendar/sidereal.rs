//! Typed public ayanamsa services using the actual selected owner.
use crate::convert::ephe::EphemerisHandle;
use kerykeion_core::backend::session::configuration::{
    PositionConfiguration, SessionConfiguration,
};
use pyo3::{
    ffi,
    prelude::*,
    types::{PyDict, PyTuple},
};

use crate::ephe_calendar::{
    arguments::{lib_operand, single_operand},
    rotation::operands,
};

fn configuration(handle: &EphemerisHandle, flags: i32) -> PyResult<PositionConfiguration> {
    handle.positions_configuration(flags, &SessionConfiguration::default())
}

fn mean(py: Python<'_>, handle: &EphemerisHandle, day: f64, tt: bool) -> PyResult<f64> {
    let _scope = crate::ephe_session::enter_read(py)?;
    let configuration = configuration(handle, 0)?;
    let owner = handle.facade_owner(py)?;

    crate::session::facade_ayanamsa_mean(&owner, day, &configuration, tt)
}

fn extended(
    py: Python<'_>,
    handle: &EphemerisHandle,
    day: f64,
    flags: i32,
    tt: bool,
) -> PyResult<(i32, f64)> {
    let _scope = crate::ephe_session::enter_read(py)?;
    let configuration = configuration(handle, flags)?;
    let owner = handle.facade_owner(py)?;

    crate::session::facade_ayanamsa_extended(&owner, day, flags, &configuration, tt)
}

/// Admit and read the mean tropical/sidereal offset at the requested clock.
pub(crate) fn mean_call(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    tt: bool,
) -> PyResult<f64> {
    let day = if handle.facade_is_leb() {
        let (operation, name) = if tt {
            ("get_ayanamsa", "tjdet")
        } else {
            ("get_ayanamsa_ut", "tjdut")
        };
        let operand = single_operand(args, kwargs, true, operation, name)?;
        lib_operand(&operand, name)?
    } else {
        swiss_operands(args, kwargs, tt, false)?.0
    };
    mean(args.py(), handle, day, tt)
}

/// Admit and read the actual returned flags and offset degrees.
pub(crate) fn extended_call(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    tt: bool,
) -> PyResult<(i32, f64)> {
    let (day, flags) = if handle.facade_is_leb() {
        let (operation, name) = if tt {
            ("get_ayanamsa_ex", "tjdet")
        } else {
            ("get_ayanamsa_ex_ut", "tjdut")
        };
        let [day, flags] = operands(args, kwargs, [name, "flags"], operation, true, 1)?;
        (
            lib_operand(&day.expect("required day"), name)?,
            flags
                .as_ref()
                .map(|value| lib_operand(value, "flags"))
                .transpose()?
                .unwrap_or_default(),
        )
    } else {
        swiss_operands(args, kwargs, tt, true)?
    };
    extended(args.py(), handle, day, flags, tt)
}

fn swiss_operands(
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    tt: bool,
    extended: bool,
) -> PyResult<(f64, i32)> {
    let day_name = if tt { c"tjdet" } else { c"tjdut" };
    let mut names = [
        day_name.as_ptr().cast_mut(),
        if extended {
            c"flags".as_ptr().cast_mut()
        } else {
            std::ptr::null_mut()
        },
        std::ptr::null_mut(),
    ];
    let (mut day, mut flags) = (0.0f64, 0i32);
    // SAFETY: live inputs and terminated names match the C formats. The
    // integer output is consumed only for the two-argument format.
    let parsed = unsafe {
        ffi::PyArg_ParseTupleAndKeywords(
            args.as_ptr(),
            kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
            if extended { c"di" } else { c"d" }.as_ptr(),
            names.as_mut_ptr().cast(),
            &raw mut day,
            &raw mut flags,
        )
    };
    if parsed == 0 {
        return Err(PyErr::fetch(args.py()));
    }
    Ok((day, flags))
}
