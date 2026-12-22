//! Mechanical transport of the existing optional owner's raw horizon services.
use super::LebSession;
use kerykeion_core::backend::{
    events::{gauquelin, rise},
    session::configuration::PositionConfiguration,
};
use pyo3::prelude::*;

pub(crate) fn facade_rise_trans(
    owner: &Bound<'_, PyAny>,
    body: i32,
    star: Option<&str>,
    request: &rise::Request,
    configuration: &PositionConfiguration,
) -> PyResult<(i32, [f64; 10])> {
    let owner = owner.cast::<LebSession>()?;
    let result = {
        owner
            .try_borrow_mut()?
            .backend
            .facade_rise_trans(body, star, request, configuration)
    };
    result.map_err(|error| crate::errors::native_error(error, &[]))
}
pub(crate) fn facade_gauquelin(
    owner: &Bound<'_, PyAny>,
    body: i32,
    star: Option<&str>,
    request: &gauquelin::Request,
    configuration: &PositionConfiguration,
) -> PyResult<f64> {
    let owner = owner.cast::<LebSession>()?;
    let result = {
        owner
            .try_borrow_mut()?
            .backend
            .facade_gauquelin(body, star, request, configuration)
    };
    result.map_err(|error| crate::errors::native_error(error, &[]))
}
pub(crate) fn facade_azalt(
    owner: &Bound<'_, PyAny>,
    day: f64,
    flag: i32,
    site: [f64; 3],
    pressure: f64,
    temperature: f64,
    angles: [f64; 2],
) -> PyResult<[f64; 3]> {
    let owner = owner.cast::<LebSession>()?;
    let result = {
        owner
            .try_borrow()?
            .backend
            .azalt(day, flag, site, pressure, temperature, angles)
    };
    result.map_err(|error| crate::errors::native_error(error, &[]))
}

/// Borrow only the real optional backend for a typed physical horizon call.
/// Inputs were converted before entry; the result owns all values before any
/// Python projection, error construction or public callback can run.
pub(crate) fn with_horizon_backend<T>(
    owner: &Bound<'_, PyAny>,
    call: impl FnOnce(&dyn kerykeion_core::backend::events::horizon::Backend) -> T,
) -> PyResult<T> {
    let owner = owner.cast::<LebSession>()?;
    let result = {
        let owner = owner.try_borrow()?;
        call(&owner.backend)
    };
    Ok(result)
}
