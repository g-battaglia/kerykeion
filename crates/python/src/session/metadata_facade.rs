//! Mechanical transport of metadata from the existing optional selected owner.
use super::LebSession;
use kerykeion_core::backend::{
    DataIdentity, DataIdentityService,
    diagnostics::{
        BodyCoverage, CalculationModeStatus, CoverageService, DiagnosticsService, LebInventory,
    },
};
use pyo3::prelude::*;

pub(crate) fn facade_metadata_identity(owner: &Bound<'_, PyAny>) -> PyResult<DataIdentity> {
    let owner = owner.cast::<LebSession>()?;
    let result = { owner.try_borrow()?.backend.data_identity() };
    Ok(result)
}
pub(crate) fn facade_metadata_mode(owner: &Bound<'_, PyAny>) -> PyResult<CalculationModeStatus> {
    let owner = owner.cast::<LebSession>()?;
    let result = { owner.try_borrow()?.backend.diagnostics().mode };
    Ok(result)
}
pub(crate) fn facade_metadata_precision(owner: &Bound<'_, PyAny>) -> PyResult<String> {
    let owner = owner.cast::<LebSession>()?;
    let result = { owner.try_borrow()?.backend.precision_tier() };
    result.map_err(|error| crate::errors::native_error(error, &[]))
}
pub(crate) fn facade_metadata_inventory(owner: &Bound<'_, PyAny>) -> PyResult<LebInventory> {
    let owner = owner.cast::<LebSession>()?;
    let result = { owner.try_borrow()?.backend.facade_leb_inventory() };
    result.map_err(|message| {
        crate::convert::ephe::public_error(owner.py(), "DataNotFoundError", message)
    })
}
pub(crate) fn facade_metadata_coverage(
    owner: &Bound<'_, PyAny>,
    body: i32,
    day: f64,
) -> PyResult<Option<BodyCoverage>> {
    let owner = owner.cast::<LebSession>()?;
    let result = { owner.try_borrow()?.backend.body_coverage(body, day) };
    Ok(result)
}

/// Mechanical call of the same already-selected optional cache service.
/// No owner is opened or replaced, and no Python method is called.
pub(crate) fn facade_metadata_release_cache(owner: &Bound<'_, PyAny>) -> PyResult<()> {
    let owner = owner.cast::<LebSession>()?;
    {
        owner.try_borrow()?.backend.release_data_cache();
    }
    Ok(())
}
