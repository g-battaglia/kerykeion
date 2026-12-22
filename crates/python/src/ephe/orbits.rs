//! Typed raw phenomena and orbital queries on the existing public owner.
use crate::{convert::ephe::EphemerisHandle, ephe_calendar::arguments::lib_operand};
use kerykeion_core::backend::{
    positions::{nodes, phenomena as pheno},
    session::configuration::SessionConfiguration,
};
use pyo3::{
    ffi,
    prelude::*,
    types::{PyDict, PyTuple},
};

/// Use the same CPython format as the compatibility wrapper, including its argument errors.
fn swiss_phenomena_operands(
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    tt: bool,
) -> PyResult<(f64, i32, i32)> {
    let day_name = if tt { c"tjdet" } else { c"tjdut" };
    let mut names = [
        day_name.as_ptr().cast_mut(),
        c"planet".as_ptr().cast_mut(),
        c"flags".as_ptr().cast_mut(),
        std::ptr::null_mut(),
    ];
    let mut day: std::ffi::c_double = 0.0;
    let mut body: std::ffi::c_int = 0;
    let mut flags: std::ffi::c_int = 2;
    // SAFETY: args and kwargs are a live tuple and optional dictionary.
    // The keyword array is null-terminated and the parser reads its strings.
    // "di|i" writes to one double and two C ints with matching storage.
    let parsed = unsafe {
        ffi::PyArg_ParseTupleAndKeywords(
            args.as_ptr(),
            kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
            c"di|i".as_ptr(),
            names.as_mut_ptr().cast(),
            &raw mut day,
            &raw mut body,
            &raw mut flags,
        )
    };
    if parsed == 0 {
        return Err(PyErr::fetch(args.py()));
    }
    Ok((day, body, flags))
}

/// Read all twenty physical-phenomena words; `tt` chooses the actual TT entry.
pub(crate) fn pheno<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    args: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
    tt: bool,
) -> PyResult<Bound<'py, PyTuple>> {
    let (day, body, flags) = if handle.facade_is_leb() {
        let (operation, day_name) = if tt {
            ("pheno", "tjdet")
        } else {
            ("pheno_ut", "tjdut")
        };
        let [day, body, flags] = crate::ephe_calendar::rotation::operands(
            args,
            kwargs,
            [day_name, "planet", "flags"],
            operation,
            true,
            2,
        )?;
        (
            lib_operand(&day.expect("required day"), day_name)?,
            lib_operand(&body.expect("required planet"), "planet")?,
            flags
                .as_ref()
                .map(|value| lib_operand(value, "flags"))
                .transpose()?
                .unwrap_or(2),
        )
    } else {
        swiss_phenomena_operands(args, kwargs, tt)?
    };
    let _scope = crate::ephe_session::enter_read(py)?;
    let configuration = handle.positions_configuration(flags, &SessionConfiguration::default())?;
    let owner = handle.facade_owner(py)?;

    let values = crate::session::facade_pheno(&owner, day, body, flags, &configuration, tt)?;
    crate::session::native_phenomena_tuple(py, values)
}

/// Parse the native node request in its native operand order before acquiring a session.
fn swiss_nodes_operands(
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    day_name: &std::ffi::CStr,
) -> PyResult<(f64, i32, i32, i32)> {
    let mut names = [
        day_name.as_ptr().cast_mut(),
        c"planet".as_ptr().cast_mut(),
        c"method".as_ptr().cast_mut(),
        c"flags".as_ptr().cast_mut(),
        std::ptr::null_mut(),
    ];
    let (mut day, mut body, mut method, mut flags) = (0.0f64, 0i32, 1i32, 258i32);
    // SAFETY: the live tuple and optional dict and the terminated keyword
    // array match CPython's `di|ii` format and its four output pointers.
    let parsed = unsafe {
        ffi::PyArg_ParseTupleAndKeywords(
            args.as_ptr(),
            kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
            c"di|ii".as_ptr(),
            names.as_mut_ptr().cast(),
            &raw mut day,
            &raw mut body,
            &raw mut method,
            &raw mut flags,
        )
    };
    if parsed == 0 {
        return Err(PyErr::fetch(args.py()));
    }
    Ok((day, body, method, flags))
}

/// Read all four native node/apsis vectors without reconstructing any component.
pub(crate) fn nod_aps(
    py: Python<'_>,
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    tt: bool,
) -> PyResult<crate::session::NativeNodesTuple> {
    let (operation, day_name, swiss_day_name) = if tt {
        ("nod_aps", "tjdet", c"tjdet")
    } else {
        ("nod_aps_ut", "tjdut", c"tjdut")
    };
    let (day, body, method, flags) = if handle.facade_is_leb() {
        let [day, body, method, flags] = crate::ephe_calendar::rotation::operands(
            args,
            kwargs,
            [day_name, "planet", "method", "flags"],
            operation,
            true,
            2,
        )?;
        (
            lib_operand(&day.expect("required day"), day_name)?,
            lib_operand(&body.expect("required planet"), "planet")?,
            method
                .as_ref()
                .map(|value| lib_operand::<i32>(value, "method"))
                .transpose()?
                .unwrap_or(1),
            flags
                .as_ref()
                .map(|value| lib_operand::<i32>(value, "flags"))
                .transpose()?
                .unwrap_or(258),
        )
    } else {
        swiss_nodes_operands(args, kwargs, swiss_day_name)?
    };
    let _scope = crate::ephe_session::enter_read(py)?;
    let configuration = handle.positions_configuration(flags, &SessionConfiguration::default())?;
    let owner = handle.facade_owner(py)?;

    crate::session::facade_nodes(&owner, day, body, method, flags, &configuration, tt)
        .map(crate::session::native_nodes_tuple)
}

/// Read the default tropical physical observation, independently of an outer chart frame.
pub(crate) fn phenomena<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    day: f64,
    body: i32,
) -> PyResult<Bound<'py, PyDict>> {
    let owner = handle.facade_owner(py)?;

    phenomena_model(py, crate::session::facade_phenomena(&owner, day, body)?)
}

/// Read default tropical nodes/apsides, independently of an outer chart frame.
pub(crate) fn nodes<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    day: f64,
    body: i32,
    method: &str,
) -> PyResult<Bound<'py, PyDict>> {
    let owner = handle.facade_owner(py)?;

    nodes_model(
        py,
        crate::session::facade_orbital_nodes(&owner, day, body, method)?,
    )
}

/// Project already admitted data once, after every native borrow has ended.
pub(crate) fn phenomena_model(
    py: Python<'_>,
    observation: pheno::Observation,
) -> PyResult<Bound<'_, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("body", observation.body.raw())?;
    out.set_item("point", observation.point.as_str())?;
    out.set_item("phase_angle", observation.data.phase_angle)?;
    out.set_item("phase", observation.data.phase)?;
    out.set_item("elongation", observation.data.elongation)?;
    out.set_item("apparent_diameter", observation.data.apparent_diameter)?;
    out.set_item("apparent_magnitude", observation.data.apparent_magnitude)?;
    Ok(out)
}

/// Project the canonical point/method and the backend's actual four longitudes.
pub(crate) fn nodes_model(
    py: Python<'_>,
    observation: nodes::Observation,
) -> PyResult<Bound<'_, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("body", observation.body.raw())?;
    out.set_item("point", observation.point.as_str())?;
    out.set_item("method", observation.method.as_str())?;
    out.set_item("ascending_longitude", observation.data.ascending_longitude)?;
    out.set_item(
        "descending_longitude",
        observation.data.descending_longitude,
    )?;
    out.set_item(
        "perihelion_longitude",
        observation.data.perihelion_longitude,
    )?;
    out.set_item("aphelion_longitude", observation.data.aphelion_longitude)?;
    Ok(out)
}
