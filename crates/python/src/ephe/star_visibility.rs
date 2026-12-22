//! Typed version, fixed-star convenience and native batch boundaries.
use crate::convert::ephe::EphemerisHandle;
use kerykeion_core::backend::{
    session::configuration::SessionConfiguration,
    stars::{self as policy, StarBatchPlan},
};
use pyo3::{
    prelude::*,
    types::{PyDict, PyTuple},
};

/// Read actual selected engine version metadata, including on closed handles.
/// No position/data owner or Python version module is acquired.
pub(crate) fn version(py: Python<'_>, handle: &EphemerisHandle) -> PyResult<Option<String>> {
    if handle.facade_is_leb() {
        return Ok(
            kerykeion_core::backend::libephemeris::LibEphemerisBackend::library_version()
                .map(str::to_owned),
        );
    }

    {
        let _ = py;
        Err(pyo3::exceptions::PyNotImplementedError::new_err(
            "native Swiss metadata is unavailable",
        ))
    }
}

/// Convert one set of public options and project the same typed star service.
/// The selected owner is captured once and released before public construction.
pub(crate) fn star<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    day: f64,
    name: String,
    options: SessionConfiguration,
) -> PyResult<Bound<'py, PyDict>> {
    let _scope = crate::ephe_session::enter_read(py)?;
    let active = handle.current_position_context();
    let options = policy::inherit_star_options(&name, &options, active.as_ref())
        .map_err(pyo3::exceptions::PyValueError::new_err)?;
    let owner = handle.facade_owner(py)?;

    let result = crate::session::facade_star_position(&owner, day, &name, &options)?
        .map_err(|error| crate::errors::native_error(error, &[]))?;
    crate::session::star_position_dict(py, result)
}

/// Read full ordered native slots. Providers without batch support fail
/// explicitly, with no per-star fallback or input-protocol dispatch.
pub(crate) fn batch<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    stars: &Bound<'py, PyAny>,
    day: f64,
    flags: i32,
    skip_errors: bool,
) -> PyResult<Bound<'py, PyTuple>> {
    if !handle.facade_is_leb() {
        return Err(pyo3::exceptions::PyAttributeError::new_err(
            "The analytical selection exposes no batch_fixstars_ut extension.",
        ));
    }
    // The selected SDK declares Sequence[str]; extract that declared input
    // once rather than dispatching an arbitrary caller iterator during a call.
    let queries: Vec<String> = stars.extract()?;
    let _scope = crate::ephe_session::enter_read(py)?;
    let configuration = handle.positions_configuration(flags, &SessionConfiguration::default())?;
    let metadata = handle.metadata_owner(py)?;
    let plan = crate::session::facade_star_batch_plan(
        &metadata,
        &queries,
        flags,
        skip_errors,
        &configuration,
    )?;
    let owner = if matches!(&plan, StarBatchPlan::Empty(_)) {
        metadata
    } else {
        handle.facade_owner(py)?
    };
    let places =
        crate::session::facade_star_batch_execute(&owner, plan, day, flags, &configuration)?;
    PyTuple::new(
        py,
        places
            .into_iter()
            .map(|value| value.map(crate::session::native_star_tuple)),
    )
}
