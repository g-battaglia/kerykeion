//! Mechanical transport of the same experimental star and batch services.
use super::LebSession;
use kerykeion_core::backend::{
    StarPosition,
    session::configuration::{PositionConfiguration, SessionConfiguration},
    stars::{self as policy, StarBatchFailure, StarBatchPlace, StarBatchPlan},
};
use pyo3::prelude::*;

/// Read the unchanged typed catalog direction; release the borrow before errors.
pub(crate) fn facade_star_position(
    owner: &Bound<'_, PyAny>,
    day: f64,
    name: &str,
    options: &SessionConfiguration,
) -> PyResult<kerykeion_core::Result<StarPosition>> {
    let owner = owner.cast::<LebSession>()?;
    let result = { policy::read_star(&owner.try_borrow()?.backend, day, name, options) };
    Ok(result)
}

/// Attach query metadata only when the failed batch operation identifies a slot.
fn failure(
    py: Python<'_>,
    cause: StarBatchFailure<kerykeion_core::backend::libephemeris::RawStarError>,
) -> PyErr {
    let error = crate::errors::facade_star_error(py, cause.error);
    match cause.query {
        Some(query) => crate::convert::ephe::experimental_star_error(py, error, &query),
        None => error,
    }
}

/// Admit only typed lookup/branch metadata with the captured configuration.
pub(crate) fn facade_star_batch_plan(
    owner: &Bound<'_, PyAny>,
    queries: &[String],
    flags: i32,
    skip_errors: bool,
    configuration: &PositionConfiguration,
) -> PyResult<StarBatchPlan> {
    let owner = owner.cast::<LebSession>()?;
    let result = {
        owner.try_borrow_mut()?.backend.prepare_facade_star_batch(
            queries,
            flags,
            skip_errors,
            configuration,
        )
    };
    result.map_err(|cause| failure(owner.py(), cause))
}

/// Execute the actual admitted plan; no borrow survives Python projection.
pub(crate) fn facade_star_batch_execute(
    owner: &Bound<'_, PyAny>,
    plan: StarBatchPlan,
    day: f64,
    flags: i32,
    configuration: &PositionConfiguration,
) -> PyResult<Vec<Option<StarBatchPlace>>> {
    let owner = owner.cast::<LebSession>()?;
    let result = {
        owner
            .try_borrow_mut()?
            .backend
            .execute_facade_star_batch(plan, day, flags, configuration)
    };
    result.map_err(|cause| failure(owner.py(), cause))
}
