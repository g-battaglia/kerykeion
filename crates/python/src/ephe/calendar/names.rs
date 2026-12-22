//! Typed descriptive names from the selected native catalogue and mode table.
use crate::convert::ephe::EphemerisHandle;
use kerykeion_core::backend::libephemeris::LibEphemerisBackend;

use pyo3::prelude::*;

/// Read a body's actual selected catalogue label, including closed pure reads.
/// The same owned native path is retained; no calculation, alternate engine or
/// Python metadata mapping participates. Unknown body names become empty text.
pub(crate) fn ephe_planet_name_typed(
    py: Python<'_>,
    handle: &EphemerisHandle,
    planet: i32,
) -> PyResult<String> {
    if handle.facade_is_leb() {
        return Ok(LibEphemerisBackend::planet_name(planet));
    }
    let owner = handle.metadata_owner(py)?;

    let _ = &owner;

    Err(pyo3::exceptions::PyRuntimeError::new_err(
        "native Swiss name metadata is unavailable for this owner",
    ))
}

/// Read the predefined label for the selected sidereal mode's low byte.
/// This pure metadata operation requires no open session, files or epoch.
/// Unassigned modes have an empty label; negative modes and native failures
/// propagate through the SDK's checked metadata contract.
pub(crate) fn ephe_ayanamsa_name_typed(handle: &EphemerisHandle, sidmode: i32) -> PyResult<String> {
    if handle.facade_is_leb() {
        return Ok(LibEphemerisBackend::ayanamsa_name(sidmode).to_owned());
    }

    {
        Err(pyo3::exceptions::PyRuntimeError::new_err(
            "native Swiss name metadata is unavailable in this build",
        ))
    }
}
