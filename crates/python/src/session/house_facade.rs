//! Mechanical access to the selected experimental owner's typed house services.
use super::LebSession;
use kerykeion_core::backend::{HouseRequest, HouseRing, houses::polar, libephemeris::HouseError};
use kerykeion_core::backend::{houses, session::configuration::PositionConfiguration};
use pyo3::prelude::*;

/// Selected low-level house arrays and exact selector flags.
#[derive(Clone, Copy)]
pub(crate) struct HouseArrayRequest {
    pub(crate) day: f64,
    pub(crate) latitude: f64,
    pub(crate) longitude: f64,
    pub(crate) system: u8,
    pub(crate) flags: i32,
    pub(crate) plain: bool,
}

pub(crate) fn facade_house_arrays(
    owner: &Bound<'_, PyAny>,
    request: HouseArrayRequest,
    configuration: &PositionConfiguration,
) -> PyResult<(Vec<f64>, [f64; 8])> {
    let HouseArrayRequest {
        day,
        latitude,
        longitude,
        system,
        flags,
        plain,
    } = request;
    let owner = owner.cast::<LebSession>()?;
    let result = {
        let mut owner = owner.try_borrow_mut()?;
        if plain {
            owner
                .backend
                .facade_houses(day, latitude, longitude, system, flags, configuration)
        } else {
            owner
                .backend
                .facade_houses_ex(day, latitude, longitude, system, flags, configuration)
        }
    };
    result.map_err(|error| crate::errors::native_error(error, &[]))
}

pub(crate) fn facade_house_ring(
    owner: &Bound<'_, PyAny>,
    request: &HouseRequest,
) -> PyResult<HouseRing> {
    let owner = owner.cast::<LebSession>()?;
    let result = { houses::read(&owner.try_borrow()?.backend, request) };
    result.map_err(|error| crate::errors::native_error(error, &[]))
}

/// Keep session access errors separate from classified native geometry errors.
/// The provider consumes the classification before projecting a Python error.
pub(crate) fn facade_polar_house_arrays(
    owner: &Bound<'_, PyAny>,
    day: f64,
    latitude: f64,
    longitude: f64,
    system: u8,
    flags: i32,
    configuration: &PositionConfiguration,
) -> PyResult<Result<polar::Arrays, HouseError>> {
    let owner = owner.cast::<LebSession>()?;
    let value = {
        owner
            .try_borrow_mut()?
            .backend
            .facade_houses_ex2_classified(day, latitude, longitude, system, flags, configuration)
    };
    Ok(value.map(|(cusps, angles, cusp_rates, angle_rates)| {
        [cusps, angles.to_vec(), cusp_rates, angle_rates.to_vec()]
    }))
}
