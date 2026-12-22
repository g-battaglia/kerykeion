//! Typed import-time public backend, path and mode configuration.
use kerykeion_core::backend::session::paths as policy;
use pyo3::ffi;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyString, PyTuple};
use std::ffi::CStr;
use std::path::PathBuf;

/// Convert the selected SDK's public path operand before acquiring its owner.
pub(crate) fn path_argument(
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    leb: bool,
) -> PyResult<Option<PathBuf>> {
    let py = args.py();
    if leb {
        use crate::ephe_calendar::{arguments::lib_operand, rotation::operands};
        let [path] = operands(args, kwargs, ["path"], "set_ephe_path", true, 0)?;
        return match path {
            Some(value) => lib_operand(&value, "path"),
            None => Ok(None),
        };
    }
    let mut names = [c"path".as_ptr().cast_mut(), std::ptr::null_mut()];
    let mut path: *const std::ffi::c_char = std::ptr::null();
    // SAFETY: the optional z format writes one nullable string pointer.
    // The tuple and dictionary keep the backing string alive until it is copied.
    let parsed = unsafe {
        ffi::PyArg_ParseTupleAndKeywords(
            args.as_ptr(),
            kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
            c"|z".as_ptr(),
            names.as_mut_ptr().cast(),
            &raw mut path,
        )
    };
    if parsed == 0 {
        return Err(PyErr::fetch(py));
    }
    if path.is_null() {
        return Ok(None);
    }
    // SAFETY: a successful z conversion yields a NUL-terminated UTF-8 string.
    let path = unsafe { CStr::from_ptr(path) };
    Ok(Some(PathBuf::from(
        path.to_str().expect("CPython UTF-8 path"),
    )))
}

/// Capture the documented backend request once; Core owns its vocabulary.
#[pyfunction]
fn ephe_import_backend() -> PyResult<String> {
    let request = std::env::var_os(kerykeion_core::backend::engine_selection::ENGINE_ENV_VAR)
        .unwrap_or_default();
    policy::import::backend_name_from_environment(&request)
        .map(str::to_owned)
        .map_err(pyo3::exceptions::PyValueError::new_err)
}

/// Resolve one captured path request against the supplied public default.
/// The default is already constructed by the existing Core home/path service.
#[pyfunction]
#[pyo3(signature = (*, backend, default))]
fn ephe_import_path<'py>(
    py: Python<'py>,
    backend: &str,
    default: std::path::PathBuf,
) -> PyResult<Bound<'py, PyString>> {
    let request =
        std::env::var_os(kerykeion_core::backend::data_setup::EPHE_PATH_ENV).unwrap_or_default();
    Ok(
        policy::import::import_path_from_environment(backend, &request, &default)
            .into_pyobject(py)?,
    )
}

/// Capture the experimental mode channel only for its actual selected backend.
#[pyfunction]
#[pyo3(signature = (*, backend))]
pub(super) fn ephe_import_mode(backend: &str) -> PyResult<Option<String>> {
    if backend != "libephemeris" {
        return Ok(None);
    }
    let request = std::env::var_os("KERYKEION_LEB_MODE").unwrap_or_else(|| {
        kerykeion_core::backend::diagnostics::LebCalculationMode::default()
            .as_str()
            .into()
    });
    policy::import::import_mode_from_environment(backend, &request)
        .map_err(pyo3::exceptions::PyValueError::new_err)
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(ephe_import_backend, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_import_path, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_import_mode, module)?)?;
    Ok(())
}
