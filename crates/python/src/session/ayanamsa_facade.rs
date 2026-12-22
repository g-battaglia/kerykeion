//! Mechanical ayanamsa transport for the existing explicit experimental owner.
use super::LebSession;
use kerykeion_core::backend::session::configuration::PositionConfiguration;
use pyo3::prelude::*;

pub(crate) fn facade_ayanamsa_mean(
    owner: &Bound<'_, PyAny>,
    day: f64,
    configuration: &PositionConfiguration,
    tt: bool,
) -> PyResult<f64> {
    let py = owner.py();
    let owner = owner.cast::<LebSession>()?;
    let result = {
        owner
            .try_borrow_mut()?
            .backend
            .facade_ayanamsa_mean_with_diagnostic(day, configuration, tt)
    };
    let (value, diagnostic) = result.map_err(|error| crate::errors::native_error(error, &[]))?;
    crate::ephe_configuration_typed::native_user_warning(py, &diagnostic)?;
    Ok(value)
}

pub(crate) fn facade_ayanamsa_extended(
    owner: &Bound<'_, PyAny>,
    day: f64,
    flags: i32,
    configuration: &PositionConfiguration,
    tt: bool,
) -> PyResult<(i32, f64)> {
    let py = owner.py();
    let owner = owner.cast::<LebSession>()?;
    let result = {
        owner
            .try_borrow_mut()?
            .backend
            .facade_ayanamsa_extended_with_diagnostic(day, flags, configuration, tt)
    };
    let result = result.map_err(|error| crate::errors::native_error(error, &[]))?;
    crate::ephe_configuration_typed::native_user_warning(py, &result.diagnostic)?;
    Ok((result.returned_flags, result.value))
}
