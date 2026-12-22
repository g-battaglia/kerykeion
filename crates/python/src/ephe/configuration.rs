//! Typed raw setter and getter boundary for the same selected ephemeris owner.
use crate::convert::ephe::EphemerisHandle;
use kerykeion_core::backend::session::updates as facade_updates;
use pyo3::{
    exceptions::{PyNotImplementedError, PyRuntimeError, PyUserWarning},
    ffi,
    prelude::*,
    types::{PyDict, PyTuple},
};

use crate::ephe_calendar::{arguments::lib_operand, rotation::operands};

/// Admit and retain the raw observer using the selected SDK's call contract.
pub(crate) fn set_topo(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<()> {
    let py = args.py();
    let site = if handle.facade_is_leb() {
        let [lon, lat, alt] = operands(args, kwargs, ["lon", "lat", "alt"], "set_topo", true, 2)?;
        let site = (
            lib_operand(&lon.expect("required longitude"), "lon")?,
            lib_operand(&lat.expect("required latitude"), "lat")?,
            alt.as_ref()
                .map(|value| lib_operand(value, "alt"))
                .transpose()?
                .unwrap_or_default(),
        );
        kerykeion_core::backend::libephemeris::LibEphemerisBackend::validate_observer(site)
            .map_err(|error| {
                let made = (|| {
                    let fields = PyDict::new(py);
                    fields.set_item("coordinate_name", error.coordinate)?;
                    fields.set_item("value", error.value)?;
                    if error.coordinate != "height_m" {
                        fields.set_item("min_value", error.minimum)?;
                        fields.set_item("max_value", error.maximum)?;
                    }
                    py.import("kerykeion.ephemeris_backend.backend")?
                        .getattr("CoordinateError")?
                        .call((error.message,), Some(&fields))
                })();
                match made {
                    Ok(value) => PyErr::from_value(value),
                    Err(error) => error,
                }
            })?
    } else {
        let (mut lon, mut lat, mut alt) = (0.0f64, 0.0f64, 0.0f64);
        let mut names = [
            c"lon".as_ptr().cast_mut(),
            c"lat".as_ptr().cast_mut(),
            c"alt".as_ptr().cast_mut(),
            std::ptr::null_mut(),
        ];
        // SAFETY: the format and terminated keyword list match the three double outputs.
        let parsed = unsafe {
            ffi::PyArg_ParseTupleAndKeywords(
                args.as_ptr(),
                kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
                c"dd|d".as_ptr(),
                names.as_mut_ptr().cast(),
                &raw mut lon,
                &raw mut lat,
                &raw mut alt,
            )
        };
        if parsed == 0 {
            return Err(PyErr::fetch(py));
        }
        (lon, lat, alt)
    };
    handle.store_raw_observer(Some(site));
    Ok(())
}

/// Admit and retain the raw sidereal selection and its ordered SDK advisories.
pub(crate) fn set_sid_mode(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<()> {
    use kerykeion_core::backend::session::configuration::SiderealSelection;

    let py = args.py();
    let (accepted, t0, ayan_t0, warnings) = if handle.facade_is_leb() {
        let [mode, t0, ayan_t0] = operands(
            args,
            kwargs,
            ["mode", "t0", "ayan_t0"],
            "set_sid_mode",
            true,
            1,
        )?;
        let mode = lib_operand(&mode.expect("required sidereal mode"), "mode")?;
        let t0 = t0
            .as_ref()
            .map(|value| lib_operand(value, "t0"))
            .transpose()?
            .unwrap_or_default();
        let ayan_t0 = ayan_t0
            .as_ref()
            .map(|value| lib_operand(value, "ayan_t0"))
            .transpose()?
            .unwrap_or_default();
        let (accepted, warnings) =
            kerykeion_core::backend::libephemeris::LibEphemerisBackend::admit_raw_sidereal(
                mode, t0, ayan_t0,
            );
        (accepted, t0, ayan_t0, warnings)
    } else {
        let (mut mode, mut t0, mut ayan_t0) = (0i32, 0.0f64, 0.0f64);
        let mut names = [
            c"mode".as_ptr().cast_mut(),
            c"t0".as_ptr().cast_mut(),
            c"ayan_t0".as_ptr().cast_mut(),
            std::ptr::null_mut(),
        ];
        // SAFETY: the format and terminated keyword list match one int and two double outputs.
        let parsed = unsafe {
            ffi::PyArg_ParseTupleAndKeywords(
                args.as_ptr(),
                kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
                c"i|dd".as_ptr(),
                names.as_mut_ptr().cast(),
                &raw mut mode,
                &raw mut t0,
                &raw mut ayan_t0,
            )
        };
        if parsed == 0 {
            return Err(PyErr::fetch(py));
        }
        (mode, t0, ayan_t0, Vec::new())
    };
    handle.store_raw_sidereal(SiderealSelection::Raw(accepted, t0, ayan_t0));
    for warning in warnings {
        native_user_warning(py, &warning)?;
    }
    Ok(())
}

/// Project the selected SDK's diagnostic at the public call site.
pub(crate) fn native_user_warning(py: Python<'_>, message: &str) -> PyResult<()> {
    if !message.is_empty() {
        let warning = std::ffi::CString::new(message)
            .map_err(|error| pyo3::exceptions::PyValueError::new_err(error.to_string()))?;
        PyErr::warn(py, &py.get_type::<PyUserWarning>(), warning.as_c_str(), 1)?;
    }
    Ok(())
}

pub(crate) fn get_sid_mode<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    full: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let (mode, epoch, offset) = facade_updates::sidereal_metadata(
        handle.raw_configuration().sidereal,
    )
    .ok_or_else(|| {
        PyRuntimeError::new_err("Raw sidereal metadata is unavailable for a named-only selection.")
    })?;
    if full {
        Ok(PyTuple::new(
            py,
            [
                mode.into_pyobject(py)?.into_any(),
                epoch.into_pyobject(py)?.into_any(),
                offset.into_pyobject(py)?.into_any(),
            ],
        )?
        .into_any())
    } else {
        Ok(mode.into_pyobject(py)?.into_any())
    }
}

pub(crate) fn set_jpl_file(
    py: Python<'_>,
    handle: &EphemerisHandle,
    filename: String,
) -> PyResult<()> {
    let owner = handle.facade_owner(py)?;
    if handle.metadata_state().engine == "leb" {
        crate::session::facade_ephemeris_file(&owner, &filename)?;
        handle.store_jpl_file(filename);
        return Ok(());
    }

    Err(PyNotImplementedError::new_err(
        "Native JPL filename selection belongs to Swiss.",
    ))
}
