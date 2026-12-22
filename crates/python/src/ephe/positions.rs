//! Raw TT position boundaries on the real configured native ephemeris handle.
use crate::convert::ephe::EphemerisHandle;
use crate::session::native_position_tuple;
use kerykeion_core::backend::session::configuration::SessionConfiguration;
use pyo3::{
    ffi,
    prelude::*,
    types::{PyDict, PyTuple},
};

use crate::ephe_calendar::{arguments::lib_operand, rotation::operands};

/// Admit TT coordinates using the selected SDK's call signature and order.
pub(crate) fn call(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    centered: bool,
) -> PyResult<crate::session::NativePositionTuple> {
    let py = args.py();
    let (day, body, center, flags) = if handle.facade_is_leb() {
        let (day, body, center, flags) = if centered {
            let [day, body, center, flags] = operands(
                args,
                kwargs,
                ["tjdet", "planet", "center", "flags"],
                "calc_pctr",
                true,
                3,
            )?;
            (day, body, center, flags)
        } else {
            let [day, body, flags] =
                operands(args, kwargs, ["tjdet", "planet", "flags"], "calc", true, 2)?;
            (day, body, None, flags)
        };
        (
            lib_operand(&day.expect("required TT day"), "tjdet")?,
            lib_operand(&body.expect("required body"), "planet")?,
            center
                .as_ref()
                .map(|value| lib_operand(value, "center"))
                .transpose()?
                .unwrap_or_default(),
            flags
                .as_ref()
                .map(|value| lib_operand(value, "flags"))
                .transpose()?
                .unwrap_or(258),
        )
    } else {
        swiss_operands(args, kwargs, centered)?
    };
    if centered {
        calc_pctr(py, handle, day, body, center, flags)
    } else {
        calc(py, handle, day, body, flags)
    }
}

fn swiss_operands(
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    centered: bool,
) -> PyResult<(f64, i32, i32, i32)> {
    let mut names = [
        c"tjdet".as_ptr().cast_mut(),
        c"planet".as_ptr().cast_mut(),
        if centered { c"center" } else { c"flags" }
            .as_ptr()
            .cast_mut(),
        if centered {
            c"flags".as_ptr().cast_mut()
        } else {
            std::ptr::null_mut()
        },
        std::ptr::null_mut(),
    ];
    let (mut day, mut body, mut center, mut flags) = (0.0f64, 0i32, 0i32, 258i32);
    // SAFETY: the arrays are terminated and each format has matching writable
    // outputs. The fourth pointer is consumed only by the centered format.
    let parsed = unsafe {
        ffi::PyArg_ParseTupleAndKeywords(
            args.as_ptr(),
            kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
            if centered { c"dii|i" } else { c"di|i" }.as_ptr(),
            names.as_mut_ptr().cast(),
            &raw mut day,
            &raw mut body,
            if centered {
                &raw mut center
            } else {
                &raw mut flags
            },
            &raw mut flags,
        )
    };
    if parsed == 0 {
        return Err(PyErr::fetch(args.py()));
    }
    Ok((day, body, center, flags))
}

/// Read the native TT entry once; raw flags never inherit a chart perspective.
pub(crate) fn calc(
    py: Python<'_>,
    handle: &EphemerisHandle,
    day: f64,
    body: i32,
    flags: i32,
) -> PyResult<crate::session::NativePositionTuple> {
    let _scope = crate::ephe_session::enter_read(py)?;
    let configuration = handle.positions_configuration(flags, &SessionConfiguration::default())?;
    let owner = handle.facade_owner(py)?;

    crate::session::facade_position_tt(&owner, day, body, flags, &configuration)
        .map(native_position_tuple)
}

/// Read the existing planet-centric TT service, without a UT conversion/query.
pub(crate) fn calc_pctr(
    py: Python<'_>,
    handle: &EphemerisHandle,
    day: f64,
    body: i32,
    center: i32,
    flags: i32,
) -> PyResult<crate::session::NativePositionTuple> {
    let _scope = crate::ephe_session::enter_read(py)?;
    let configuration = handle.positions_configuration(flags, &SessionConfiguration::default())?;
    let owner = handle.facade_owner(py)?;

    crate::session::facade_position_pctr_tt(&owner, day, body, center, flags, &configuration)
        .map(native_position_tuple)
}
