//! Typed house facade projection over the existing configured native owner.
use crate::convert::ephe::EphemerisHandle;
use crate::session::HouseArrayRequest;
use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::{houses, session::configuration::SessionConfiguration};
use pyo3::{
    exceptions::PyTypeError,
    ffi,
    prelude::*,
    types::{PyBytes, PyDict, PyString, PyTuple},
};

/// Read the selected engine's catalogue without acquiring a calculation owner.
pub(crate) fn name(handle: &EphemerisHandle, system: u8) -> String {
    let _ = handle;
    let system = if system == b'i' {
        system
    } else {
        system.to_ascii_uppercase()
    };
    crate::session::house_name(u32::from(system))
}

/// Read the pure name using the selected SDK's argument contract.
pub(crate) fn name_call(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<String> {
    if handle.facade_is_leb() {
        let value = crate::ephe_calendar::arguments::single_operand(
            args,
            kwargs,
            true,
            "house_name",
            "hsys",
        )?;
        return lib_selector(&value)
            .map(|selector| crate::session::house_name(u32::from(selector)));
    }
    let mut keywords = [c"hsys".as_ptr().cast_mut(), std::ptr::null_mut()];
    let mut selector: std::ffi::c_char = 0;
    // SAFETY: the C parser sees live arguments, terminated keyword names,
    // and a writable char for its single-byte format.
    let parsed = unsafe {
        ffi::PyArg_ParseTupleAndKeywords(
            args.as_ptr(),
            kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
            c"c".as_ptr(),
            keywords.as_mut_ptr().cast(),
            &raw mut selector,
        )
    };
    if parsed == 0 {
        return Err(PyErr::fetch(args.py()));
    }
    Ok(name(handle, selector as u8))
}

fn lib_selector(value: &Bound<'_, PyAny>) -> PyResult<char> {
    read_lib_selector(value).inspect_err(|error| {
        let _ = error.add_note(value.py(), "while processing 'hsys'");
    })
}

fn read_lib_selector(value: &Bound<'_, PyAny>) -> PyResult<char> {
    let read = |text: &str| {
        LibEphemerisBackend::house_selector_from_text(text)
            .map_err(|error| PyTypeError::new_err(error.to_string()))
    };
    if let Ok(text) = value.cast::<PyString>() {
        read(text.to_str()?)
    } else if let Ok(bytes) = value.cast::<PyBytes>() {
        let text: String = bytes.as_bytes().iter().copied().map(char::from).collect();
        read(&text)
    } else {
        Ok(LibEphemerisBackend::house_selector_from_int(
            value.extract()?,
        ))
    }
}

/// Extract typed operands in the selected native order.
pub(crate) fn operands(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    operation: &str,
    plain: bool,
) -> PyResult<(f64, f64, f64, u8, i32)> {
    if handle.facade_is_leb() {
        use crate::ephe_calendar::{arguments::lib_operand, rotation};
        let flag = if plain { "iflag" } else { "flags" };
        let [day, lat, lon, selector, flags] = rotation::operands(
            args,
            kwargs,
            ["tjdut", "lat", "lon", "hsys", flag],
            operation,
            true,
            3,
        )?;
        return Ok((
            lib_operand(&day.expect("required day"), "tjdut")?,
            lib_operand(&lat.expect("required latitude"), "lat")?,
            lib_operand(&lon.expect("required longitude"), "lon")?,
            selector
                .as_ref()
                .map(lib_selector)
                .transpose()?
                .map_or(b'P', |code| {
                    u8::try_from(u32::from(code)).unwrap_or_default()
                }),
            flags
                .as_ref()
                .map(|value| lib_operand(value, flag))
                .transpose()?
                .unwrap_or_default(),
        ));
    }
    let mut names = [
        c"tjdut".as_ptr().cast_mut(),
        c"lat".as_ptr().cast_mut(),
        c"lon".as_ptr().cast_mut(),
        c"hsys".as_ptr().cast_mut(),
        if plain {
            std::ptr::null_mut()
        } else {
            c"flags".as_ptr().cast_mut()
        },
        std::ptr::null_mut(),
    ];
    let (mut day, mut lat, mut lon, mut selector, mut flags) =
        (0.0f64, 0.0f64, 0.0f64, b'P' as std::ffi::c_char, 0i32);
    // SAFETY: the C format matches the live output slots, and the optional
    // flags slot is read only for extended operations.
    let parsed = unsafe {
        ffi::PyArg_ParseTupleAndKeywords(
            args.as_ptr(),
            kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
            if plain { c"ddd|c" } else { c"ddd|ci" }.as_ptr(),
            names.as_mut_ptr().cast(),
            &raw mut day,
            &raw mut lat,
            &raw mut lon,
            &raw mut selector,
            &raw mut flags,
        )
    };
    if parsed == 0 {
        return Err(PyErr::fetch(args.py()));
    }
    Ok((day, lat, lon, selector as u8, flags))
}

/// Read the two raw house arrays without a chart polar substitution.
pub(crate) fn pair<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    request: HouseArrayRequest,
) -> PyResult<Bound<'py, PyTuple>> {
    let word = if request.plain { 0 } else { request.flags };

    let _scope = crate::ephe_session::enter_read(py)?;
    let configuration = handle.positions_configuration(word, &SessionConfiguration::default())?;
    let owner = handle.facade_owner(py)?;

    let (cusps, angles) = crate::session::facade_house_arrays(&owner, request, &configuration)?;
    PyTuple::new(py, [PyTuple::new(py, cusps)?, PyTuple::new(py, angles)?])
}

/// Read one typed ring with the backend's existing polar fallback and metadata.
/// Configuration is captured before acquisition; public objects are constructed
/// only after every native owner borrow has ended.
pub(crate) fn ring<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    day: f64,
    arguments: houses::HouseRingArguments<'_>,
    options: SessionConfiguration,
) -> PyResult<Bound<'py, PyDict>> {
    let _scope = crate::ephe_session::enter_read(py)?;
    let active = handle.current_position_context();
    let configuration = handle.positions_configuration(0, &SessionConfiguration::default())?;
    let request = houses::configured_request(
        day,
        arguments,
        &options,
        active.as_ref(),
        configuration.observer,
    )
    .map_err(|error| crate::errors::native_error(error, &[]))?;
    let owner = handle.facade_owner(py)?;

    crate::session::house_ring_model(py, crate::session::facade_house_ring(&owner, &request)?)
}
