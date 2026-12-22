//! Project position results and native coverage errors after releasing the session.
use super::LebSession;
use kerykeion_core::backend::{
    libephemeris::{
        FacadePositionError, PositionBodyError, RawPositionError, missing_position_body_message,
    },
    session::configuration::PositionConfiguration,
};
use pyo3::prelude::*;

/// Construct the public exception with the actual rejected target or center ID.
pub(super) fn unknown_body(py: Python<'_>, message: String, body: i32) -> PyErr {
    match py
        .import("kerykeion.ephemeris_backend.backend")
        .and_then(|module| module.getattr("UnknownBodyError"))
        .and_then(|class| class.call1((message, body)))
    {
        Ok(error) => PyErr::from_value(error),
        Err(error) => error,
    }
}

/// A missing satellite source is not an unknown identifier or a range failure.
pub(super) fn body_error(py: Python<'_>, error: PositionBodyError) -> PyErr {
    match error {
        PositionBodyError::Unknown {
            body_id, message, ..
        } => unknown_body(py, message, body_id),
        PositionBodyError::SourceUnavailable { message, .. } => {
            crate::convert::ephe::public_error(py, "Error", message)
        }
    }
}

/// Convert a configured position failure without interpreting its message.
pub(crate) fn position_error(py: Python<'_>, error: FacadePositionError) -> PyErr {
    match error {
        FacadePositionError::Range(range) => crate::errors::ephemeris_range(py, &range),
        FacadePositionError::Body(body) => body_error(py, body),
        FacadePositionError::MissingObserver {
            message,
            suggestion,
            ..
        } => crate::errors::leb_missing_observer(py, message, suggestion),
        FacadePositionError::LebDataUnavailable(message) => {
            crate::convert::ephe::public_error(py, "DataNotFoundError", message)
        }
        FacadePositionError::SpkRequired { message, body, .. } => match py
            .import("kerykeion.ephemeris_backend.backend")
            .and_then(|module| module.getattr("SPKRequiredError"))
            .and_then(|class| class.call1((message, body)))
        {
            Ok(error) => PyErr::from_value(error),
            Err(error) => error,
        },
        FacadePositionError::Calculation(error) => crate::errors::native_error(error, &[]),
    }
}

/// Return six native position words and the actual flags at a TT Julian day.
pub(crate) fn facade_position_tt(
    owner: &Bound<'_, PyAny>,
    day: f64,
    body: i32,
    flags: i32,
    configuration: &PositionConfiguration,
) -> PyResult<([f64; 6], i32)> {
    let py = owner.py();
    let owner = owner.cast::<LebSession>()?;
    let result = {
        owner
            .try_borrow_mut()?
            .backend
            .facade_calc_tt(day, body, flags, configuration)
    };
    result.map_err(|error| match error {
        RawPositionError::Range(range) => crate::errors::ephemeris_range(py, &range),
        RawPositionError::MissingObserver => crate::convert::ephe::public_error(
            py,
            "ConfigurationError",
            "set_topo() must be called before FLG_TOPOCTR",
        ),
        RawPositionError::UncuratedAsteroid(body) => {
            unknown_body(py, missing_position_body_message(body), body)
        }
        RawPositionError::Body(body) => body_error(py, body),
        RawPositionError::LebDataUnavailable(message) => {
            crate::errors::leb_data_unavailable(message)
        }
        RawPositionError::Calculation(error) | RawPositionError::Public { cause: error, .. } => {
            crate::errors::native_error(error, &[])
        }
    })
}

/// Return the configured planet-centric TT result without converting the day to UT.
pub(crate) fn facade_position_pctr_tt(
    owner: &Bound<'_, PyAny>,
    day: f64,
    body: i32,
    center: i32,
    flags: i32,
    configuration: &PositionConfiguration,
) -> PyResult<([f64; 6], i32)> {
    let owner = owner.cast::<LebSession>()?;
    let result = {
        owner
            .try_borrow_mut()?
            .backend
            .facade_calc_pctr_tt_observed(day, body, center, flags, configuration)
    };
    result.map_err(|error| position_error(owner.py(), error))
}
