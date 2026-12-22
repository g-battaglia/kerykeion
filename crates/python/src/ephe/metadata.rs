//! Typed public configuration and metadata of the actual Rust-owned facade.
use crate::convert::ephe::EphemerisHandle;

use kerykeion_core::backend::{
    diagnostics::{BodyCoverage, CalculationModeStatus},
    session::metadata::{self as facade_metadata, LebRead},
};
use pyo3::{
    exceptions::{PyAttributeError, PyKeyError, PyOverflowError, PyValueError},
    prelude::*,
    types::{PyBool, PyDict, PyFloat, PyInt, PyString},
};

/// Dictionary-compatible public projection of one native coverage record.
///
/// The selected SDK exposes named fields and `contains`; returning a plain
/// dictionary drops those public views. Keep the existing mapping layout while
/// resolving attributes from its current values, without a second metadata
/// cache or a Python implementation. Native-type subclassing is supported by
/// the pinned PyO3 release with this crate's minimum abi3-py312 target.
#[pyclass(module = "kerykeion._native", name = "BodyCoverage", extends = PyDict)]
struct BodyCoverageProjection;

#[pymethods]
impl BodyCoverageProjection {
    /// Read a public field from the same mutable dictionary projection.
    fn __getattr__<'py>(slf: &Bound<'py, Self>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        slf.cast::<PyDict>()?
            .get_item(name)?
            .ok_or_else(|| PyAttributeError::new_err(name.to_owned()))
    }

    /// Test an inclusive UT Julian Day against the current declared record.
    ///
    /// Extract public fields once, then delegate membership to typed Core.
    /// Mutating this returned projection never mutates the backend's inventory.
    /// Invalid caller-edited field types retain explicit conversion errors.
    fn contains(slf: &Bound<'_, Self>, julian_day: f64) -> PyResult<bool> {
        let dictionary = slf.cast::<PyDict>()?;
        let field = |name: &str| {
            dictionary
                .get_item(name)?
                .ok_or_else(|| PyKeyError::new_err(name.to_owned()))
        };
        let coverage = BodyCoverage {
            jd_start: field("jd_start")?.extract()?,
            jd_end: field("jd_end")?.extract()?,
            precision_class: field("precision_class")?.extract()?,
            reviewed: field("reviewed")?.extract()?,
        };
        Ok(coverage.contains(julian_day))
    }
}

/// Resolve a Lib-only exception class without opening or reopening a session.
///
/// # Errors
///
/// On LibEphemeris, propagate any failure to
/// load the same public class used when projecting a native calculation error.
pub(crate) fn lib_exception<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    name: &'static str,
) -> PyResult<Bound<'py, PyAny>> {
    if !handle.facade_is_leb() {
        return Err(PyAttributeError::new_err(format!(
            "The selected ephemeris has no attribute '{name}'"
        )));
    }
    py.import("kerykeion.ephemeris_backend.backend")?
        .getattr(name)
}

/// Name the current selection, independently of the import-time default.
pub(crate) fn selected_backend(handle: &EphemerisHandle) -> String {
    facade_metadata::selected_backend(handle.metadata_state().engine).to_owned()
}
pub(crate) fn is_closed(handle: &EphemerisHandle) -> bool {
    handle.metadata_state().closed
}

/// A reset override falls back to the same public per-call configuration leaf.
pub(crate) fn ephe_path<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
) -> PyResult<Option<Bound<'py, PyString>>> {
    if let Some(Some(path)) = handle.metadata_state().native_path {
        return Ok(Some(path.as_os_str().into_pyobject(py)?));
    }
    let path = py
        .import("kerykeion.ephemeris_backend.backend")?
        .getattr("EPHE_DATA_PATH")?;
    if path.is_none() {
        Ok(None)
    } else {
        Ok(Some(path.cast_into::<PyString>().map_err(PyErr::from)?))
    }
}

fn leb_owner<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    read: LebRead,
) -> PyResult<Bound<'py, PyAny>> {
    let state = handle.metadata_state();
    let owner = handle.facade_owner(py)?;
    facade_metadata::require_leb(state.engine, read).map_err(PyAttributeError::new_err)?;
    Ok(owner)
}

pub(crate) fn get_calc_mode(py: Python<'_>, handle: &EphemerisHandle) -> PyResult<String> {
    let owner = leb_owner(py, handle, LebRead::Calculation)?;
    let result = crate::session::with_captured_backend(&owner, |backend| {
        backend.calculation_mode().map(str::to_owned)
    })
    .ok_or_else(|| {
        PyAttributeError::new_err("The live selection exposes no LEB calculation-mode channel.")
    })?;
    result?.map_err(|error| crate::errors::native_error(error, &[]))
}

/// Apply one declared optional provider name to the same native owner. This
/// boundary never changes the Rust import-mode snapshot used by session cleanup.
pub(crate) fn set_calc_mode(
    py: Python<'_>,
    handle: &EphemerisHandle,
    mode: Option<&str>,
) -> PyResult<()> {
    let owner = leb_owner(py, handle, LebRead::Calculation)?;
    let result =
        crate::session::with_captured_backend(&owner, |backend| backend.set_calc_mode(mode))
            .ok_or_else(|| {
                PyAttributeError::new_err(
                    "The live selection exposes no LEB calculation-mode channel.",
                )
            })?;
    result?.map_err(|error| crate::errors::native_error(error, &[]))
}
pub(crate) fn get_network_policy(py: Python<'_>, handle: &EphemerisHandle) -> PyResult<String> {
    let owner = leb_owner(py, handle, LebRead::Network)?;
    match crate::session::facade_metadata_mode(&owner)? {
        CalculationModeStatus::LibEphemeris { network_policy, .. } => Ok(network_policy),
        _ => Err(PyAttributeError::new_err(
            "The live selection exposes no network-policy channel.",
        )),
    }
}
pub(crate) fn get_precision_tier(py: Python<'_>, handle: &EphemerisHandle) -> PyResult<String> {
    let owner = leb_owner(py, handle, LebRead::Precision)?;
    crate::session::facade_metadata_precision(&owner)
}

pub(crate) fn data_identity<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
) -> PyResult<Bound<'py, PyDict>> {
    let owner = handle.facade_owner(py)?;

    crate::session::identity_model(py, crate::session::facade_metadata_identity(&owner)?)
}

pub(crate) fn get_leb_inventory<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    let state = handle.metadata_state();
    let owner = handle.facade_owner(py)?;
    if state.engine != "leb" {
        return Err(PyAttributeError::new_err(
            "The live selection exposes no LEB inventory channel.",
        ));
    }
    let inventory = crate::session::facade_metadata_inventory(&owner)?;
    let out = PyDict::new(py);
    out.set_item("ready", inventory.ready)?;
    out.set_item("error", inventory.error)?;
    out.set_item("files", inventory.files)?;
    out.set_item("body_count", inventory.body_count)?;
    Ok(Some(out))
}

fn invalid(value: &Bound<'_, PyAny>, prefix: &str) -> PyErr {
    match value.repr() {
        Ok(text) => PyValueError::new_err(format!("{prefix}{}.", text.to_string_lossy())),
        Err(error) => error,
    }
}

/// Convert the declared primitives before checking lifecycle or querying data.
pub(crate) fn get_body_coverage<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    body: &Bound<'py, PyAny>,
    day: &Bound<'py, PyAny>,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    if body.is_instance_of::<PyBool>() || !body.is_instance_of::<PyInt>() {
        return Err(invalid(
            body,
            "body_id must be a native backend body id int, got ",
        ));
    }
    let body = body.extract::<i64>()?;
    let body = i32::try_from(body)
        .map_err(|_| PyOverflowError::new_err("body_id is outside the native backend id range"))?;
    if day.is_instance_of::<PyBool>()
        || !(day.is_instance_of::<PyInt>() || day.is_instance_of::<PyFloat>())
    {
        return Err(invalid(
            day,
            "julian_day must be a finite Julian Day number, got ",
        ));
    }
    let day_value = day.extract::<f64>()?;
    if !day_value.is_finite() {
        return Err(invalid(
            day,
            "julian_day must be a finite Julian Day number, got ",
        ));
    }
    let owner = leb_owner(py, handle, LebRead::Coverage)?;
    let Some(window) = crate::session::facade_metadata_coverage(&owner, body, day_value)? else {
        return Ok(None);
    };
    let out = Bound::new(py, BodyCoverageProjection)?
        .into_any()
        .cast_into::<PyDict>()?;
    out.set_item("precision_class", window.precision_class)?;
    out.set_item("jd_start", window.jd_start)?;
    out.set_item("jd_end", window.jd_end)?;
    out.set_item("reviewed", window.reviewed)?;
    Ok(Some(out))
}

/// Bridge retained only for actual catalog/session consumers.
#[pyfunction]
fn ephe_metadata_path(py: Python<'_>) -> PyResult<Option<Bound<'_, PyString>>> {
    crate::convert::ephe::published_ephe_path(py)
}
pub(crate) fn register(module: &Bound<'_, pyo3::types::PyModule>) -> PyResult<()> {
    module.add_class::<BodyCoverageProjection>()?;
    module.add_function(wrap_pyfunction!(ephe_metadata_path, module)?)?;
    Ok(())
}

/// Release the actual optional owner's caches without reopening or changing selection.
pub(crate) fn release_data_cache(py: Python<'_>, handle: &EphemerisHandle) -> PyResult<()> {
    let state = handle.metadata_state();
    let owner = handle.facade_owner(py)?;
    if state.engine != "leb" {
        return Err(PyAttributeError::new_err(
            "The live selection exposes no data-cache release channel.",
        ));
    }
    crate::session::facade_metadata_release_cache(&owner)
}
