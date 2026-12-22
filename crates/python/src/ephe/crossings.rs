//! Typed public crossing calls on the existing selected native owner.
use crate::convert::ephe::EphemerisHandle;
use crate::ephe_calendar::{arguments::lib_operand, rotation::operands};
use kerykeion_core::backend::{
    events::crossings::{self as crossing, RawLongitudeCrossing},
    session::configuration::SessionConfiguration,
};
use pyo3::{
    prelude::*,
    types::{PyDict, PyTuple},
};

#[derive(FromPyObject)]
enum DirectionArg {
    Boolean(bool),
    Integer(i64),
    Text(String),
}

fn lib_direction(value: Option<&Bound<'_, PyAny>>) -> PyResult<bool> {
    let Some(value) = value else { return Ok(false) };
    match lib_operand(value, "backwards")? {
        DirectionArg::Boolean(value) => Ok(value),
        DirectionArg::Integer(value) => Ok(value != 0),
        DirectionArg::Text(value) => {
            kerykeion_core::backend::libephemeris::crossing_direction_word(&value)
                .map_err(pyo3::exceptions::PyTypeError::new_err)
        }
    }
}

pub(crate) fn longitude_call(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    solar: bool,
    tt: bool,
) -> PyResult<f64> {
    let day_name = if tt { "tjdet" } else { "tjdut" };
    let (target, day, flags, backwards) = if handle.facade_is_leb() {
        let operation = match (solar, tt) {
            (true, true) => "solcross",
            (true, false) => "solcross_ut",
            (false, true) => "mooncross",
            (false, false) => "mooncross_ut",
        };
        let [target, day, flags, backwards] = operands(
            args,
            kwargs,
            ["x2cross", day_name, "flags", "backwards"],
            operation,
            true,
            2,
        )?;
        (
            lib_operand(&target.expect("required target"), "x2cross")?,
            lib_operand(&day.expect("required day"), day_name)?,
            flags
                .as_ref()
                .map(|v| lib_operand(v, "flags"))
                .transpose()?
                .unwrap_or(2),
            lib_direction(backwards.as_ref())?,
        )
    } else {
        let (target, day, flags) = swiss_crossing_operands(args, kwargs, tt, false)?;
        (target, day, flags, false)
    };
    longitude(
        args.py(),
        handle,
        RawLongitudeCrossing {
            target,
            day,
            flags,
            backwards,
            tt,
        },
        solar,
    )
}

pub(crate) fn node_call(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    tt: bool,
) -> PyResult<(f64, f64, f64)> {
    let (day, flags, backwards) = if handle.facade_is_leb() {
        let (operation, day_name) = if tt {
            ("mooncross_node", "tjdet")
        } else {
            ("mooncross_node_ut", "tjdut")
        };
        let [day, flags, backwards] = operands(
            args,
            kwargs,
            [day_name, "flags", "backwards"],
            operation,
            true,
            1,
        )?;
        (
            lib_operand(&day.expect("required day"), day_name)?,
            flags
                .as_ref()
                .map(|v| lib_operand(v, "flags"))
                .transpose()?
                .unwrap_or(2),
            lib_direction(backwards.as_ref())?,
        )
    } else {
        let (_, day, flags) = swiss_crossing_operands(args, kwargs, tt, true)?;
        (day, flags, false)
    };
    node(args.py(), handle, day, flags, backwards, tt)
}

fn swiss_crossing_operands(
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    tt: bool,
    node: bool,
) -> PyResult<(f64, f64, i32)> {
    let day_name = if tt { c"tjdet" } else { c"tjdut" };
    let mut names = [
        c"x2cross".as_ptr().cast_mut(),
        day_name.as_ptr().cast_mut(),
        c"flags".as_ptr().cast_mut(),
        std::ptr::null_mut(),
    ];
    let (mut target, mut day, mut flags) = (0.0f64, 0.0f64, 2i32);
    let kwargs = kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr);
    // SAFETY: live inputs, terminated keyword slices and output pointers
    // match each C format. The node format starts at the day slot.
    let parsed = unsafe {
        if node {
            pyo3::ffi::PyArg_ParseTupleAndKeywords(
                args.as_ptr(),
                kwargs,
                c"d|i".as_ptr(),
                names[1..].as_mut_ptr().cast(),
                &raw mut day,
                &raw mut flags,
            )
        } else {
            pyo3::ffi::PyArg_ParseTupleAndKeywords(
                args.as_ptr(),
                kwargs,
                c"dd|i".as_ptr(),
                names.as_mut_ptr().cast(),
                &raw mut target,
                &raw mut day,
                &raw mut flags,
            )
        }
    };
    if parsed == 0 {
        return Err(PyErr::fetch(args.py()));
    }
    Ok((target, day, flags))
}

pub(crate) fn helio_call(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    tt: bool,
) -> PyResult<f64> {
    let day_name = if tt { c"tjdet" } else { c"tjdut" };
    let (body, target, day, flags, backwards) = if handle.facade_is_leb() {
        let operation = if tt { "helio_cross" } else { "helio_cross_ut" };
        let day_name = day_name.to_str().expect("ASCII day keyword");
        let [body, target, day, flags, backwards] = operands(
            args,
            kwargs,
            ["planet", "x2cross", day_name, "flags", "backwards"],
            operation,
            true,
            3,
        )?;
        (
            lib_operand(&body.expect("required planet"), "planet")?,
            lib_operand(&target.expect("required target"), "x2cross")?,
            lib_operand(&day.expect("required day"), day_name)?,
            flags
                .as_ref()
                .map(|v| lib_operand(v, "flags"))
                .transpose()?
                .unwrap_or(2),
            lib_direction(backwards.as_ref())?,
        )
    } else {
        let mut names = [
            c"planet".as_ptr().cast_mut(),
            c"x2cross".as_ptr().cast_mut(),
            day_name.as_ptr().cast_mut(),
            c"flags".as_ptr().cast_mut(),
            c"backwards".as_ptr().cast_mut(),
            std::ptr::null_mut(),
        ];
        let (mut body, mut target, mut day, mut flags, mut backwards) =
            (0i32, 0.0f64, 0.0f64, 2i32, 0i32);
        // SAFETY: input objects remain live, names is terminated, and
        // idd|ii corresponds to the five C output types below.
        let parsed = unsafe {
            pyo3::ffi::PyArg_ParseTupleAndKeywords(
                args.as_ptr(),
                kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
                c"idd|ii".as_ptr(),
                names.as_mut_ptr().cast(),
                &raw mut body,
                &raw mut target,
                &raw mut day,
                &raw mut flags,
                &raw mut backwards,
            )
        };
        if parsed == 0 {
            return Err(PyErr::fetch(args.py()));
        }
        (body, target, day, flags, backwards != 0)
    };
    helio(
        args.py(),
        handle,
        body,
        RawLongitudeCrossing {
            target,
            day,
            flags,
            backwards,
            tt,
        },
    )
}

/// Raw forward solar/lunar search.
fn longitude(
    py: Python<'_>,
    handle: &EphemerisHandle,
    query: RawLongitudeCrossing,
    solar: bool,
) -> PyResult<f64> {
    let flags = query.flags;

    let _scope = crate::ephe_session::enter_read(py)?;
    let configuration = handle.positions_configuration(flags, &SessionConfiguration::default())?;
    let owner = handle.facade_owner(py)?;

    crate::session::facade_longitude_crossing(&owner, query, &configuration, solar)
}

/// Raw lunar-node search, preserving the native three-word result and clock route.
fn node(
    py: Python<'_>,
    handle: &EphemerisHandle,
    day: f64,
    flags: i32,
    backwards: bool,
    tt: bool,
) -> PyResult<(f64, f64, f64)> {
    let _scope = crate::ephe_session::enter_read(py)?;
    let configuration = handle.positions_configuration(flags, &SessionConfiguration::default())?;
    let owner = handle.facade_owner(py)?;

    crate::session::facade_node_crossing(&owner, day, flags, backwards, &configuration, tt)
}

/// Raw heliocentric search, preserving the requested native direction and clock.
fn helio(
    py: Python<'_>,
    handle: &EphemerisHandle,
    body: i32,
    query: RawLongitudeCrossing,
) -> PyResult<f64> {
    let _scope = crate::ephe_session::enter_read(py)?;
    let configuration =
        handle.positions_configuration(query.flags, &SessionConfiguration::default())?;
    let owner = handle.facade_owner(py)?;

    crate::session::facade_helio_crossing(&owner, body, query, &configuration)
}

fn configured(
    py: Python<'_>,
    handle: &EphemerisHandle,
    day: f64,
    target: f64,
    options: SessionConfiguration,
    solar: bool,
    body: Option<i32>,
) -> PyResult<f64> {
    let _scope = crate::ephe_session::enter_read(py)?;
    let active = handle.current_position_context();
    let configuration = handle.positions_configuration(0, &SessionConfiguration::default())?;
    let (request, body) = match body {
        Some(body) => crossing::configured_heliocentric_request(
            day,
            target,
            body,
            &options,
            active.as_ref(),
            configuration.observer,
        )
        .map(|(request, body)| (request, Some(body))),
        None => crossing::configured_request(
            day,
            target,
            &options,
            active.as_ref(),
            configuration.observer,
        )
        .map(|request| (request, None)),
    }
    .map_err(|error| crate::errors::native_error(error, &[]))?;
    let owner = handle.facade_owner(py)?;

    crate::session::facade_configured_crossing(&owner, &request, solar, body)
}

pub(crate) fn solar(
    py: Python<'_>,
    handle: &EphemerisHandle,
    day: f64,
    target: f64,
    options: SessionConfiguration,
) -> PyResult<f64> {
    configured(py, handle, day, target, options, true, None)
}
pub(crate) fn lunar(
    py: Python<'_>,
    handle: &EphemerisHandle,
    day: f64,
    target: f64,
    options: SessionConfiguration,
) -> PyResult<f64> {
    configured(py, handle, day, target, options, false, None)
}
pub(crate) fn heliocentric(
    py: Python<'_>,
    handle: &EphemerisHandle,
    day: f64,
    body: i32,
    target: f64,
    options: SessionConfiguration,
) -> PyResult<f64> {
    configured(py, handle, day, target, options, false, Some(body))
}
pub(crate) fn lunar_node<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    day: f64,
) -> PyResult<Bound<'py, PyDict>> {
    let owner = handle.facade_owner(py)?;

    let hit = crate::session::facade_lunar_node_crossing(&owner, day)?;
    let out = PyDict::new(py);
    out.set_item("julian_day", hit.julian_day)?;
    out.set_item("longitude", hit.longitude)?;
    out.set_item("latitude", hit.latitude)?;
    Ok(out)
}
