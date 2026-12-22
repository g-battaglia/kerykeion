//! Typed trace access on the same selected native ephemeris owner.
use crate::convert::ephe::EphemerisHandle;
use kerykeion_core::backend::session::metadata::TRACE_UNAVAILABLE;
use pyo3::{exceptions::PyAttributeError, prelude::*, types::PyDict};

fn owner<'py>(py: Python<'py>, handle: &EphemerisHandle) -> PyResult<Bound<'py, PyAny>> {
    let engine = handle.metadata_state().engine;
    // Lifecycle refusal precedes capability refusal, including a closed Swiss handle.
    let owner = handle.facade_owner(py)?;
    if engine != "leb" {
        return Err(PyAttributeError::new_err(TRACE_UNAVAILABLE));
    }
    Ok(owner)
}

/// One actual producer generation and its selected owner across a public context.
/// This owns no trace map and introduces no Python token protocol.
pub(crate) struct TraceScope {
    owner: Py<PyAny>,
    generation: u64,
}

impl TraceScope {
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn finish(self, py: Python<'_>) -> PyResult<bool> {
        crate::session::facade_trace_reset(self.owner.bind(py), self.generation)
    }
}

/// Open the existing optional trace service once, retaining its actual generation.
pub(crate) fn begin(py: Python<'_>, handle: &EphemerisHandle) -> PyResult<TraceScope> {
    let owner = owner(py, handle)?;
    begin_on_owner(owner)
}

/// Open a nested scope on an already captured LibEphemeris owner.
pub(crate) fn begin_on_owner(owner: Bound<'_, PyAny>) -> PyResult<TraceScope> {
    let generation = crate::session::facade_trace_start(&owner)?;
    Ok(TraceScope {
        owner: owner.unbind(),
        generation,
    })
}

pub(crate) fn start(py: Python<'_>, handle: &EphemerisHandle) -> PyResult<u64> {
    let owner = owner(py, handle)?;
    crate::session::facade_trace_start(&owner)
}

pub(crate) fn snapshot<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
) -> PyResult<Bound<'py, PyDict>> {
    let owner = owner(py, handle)?;
    let output = PyDict::new(py);
    for (body, source) in crate::session::facade_trace_snapshot(&owner)? {
        output.set_item(body, source)?;
    }
    Ok(output)
}

pub(crate) fn reset(py: Python<'_>, handle: &EphemerisHandle, generation: u64) -> PyResult<bool> {
    let owner = owner(py, handle)?;
    crate::session::facade_trace_reset(&owner, generation)
}
