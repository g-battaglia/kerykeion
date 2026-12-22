//! Typed borrowing of the captured LibEphemeris owner for optional events.
use super::LebSession;
use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
use pyo3::prelude::*;

/// Borrow the selected backend only for the duration of a native operation.
pub(crate) fn with_event_backend<T>(
    owner: &Bound<'_, PyAny>,
    project: impl FnOnce(&LibEphemerisBackend) -> T,
) -> PyResult<T> {
    let owner = owner.cast::<LebSession>()?.try_borrow()?;
    Ok(project(&owner.backend))
}

/// Release the session borrow before raising a solar maximum diagnostic.
pub(crate) fn facade_optional_maximum(
    owner: &Bound<'_, PyAny>,
    day: f64,
    site: Option<(f64, f64, f64)>,
    search_range: f64,
) -> PyResult<(f64, f64)> {
    with_event_backend(owner, |backend| {
        backend.facade_sol_eclipse_max_time(day, site, search_range)
    })?
    .map_err(|error| crate::errors::native_error(error, &[]))
}

/// Read central-phase minutes at the given UT day using the selected source bits.
pub(crate) fn facade_optional_duration(
    owner: &Bound<'_, PyAny>,
    day: f64,
    flags: i32,
) -> PyResult<f64> {
    with_event_backend(owner, |backend| {
        backend.calc_solar_eclipse_duration_raw(day, flags)
    })?
    .map_err(|error| crate::errors::native_error(error, &[]))
}
