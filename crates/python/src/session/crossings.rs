//! Typed crossing operands forwarded unchanged to the selected native SDK.
use super::LebSession;
use kerykeion_core::backend::{LunarNodeCrossing, ReturnCrossingRequest};
use kerykeion_core::backend::{
    events::crossings::{self as crossing, RawLongitudeCrossing},
    session::configuration::PositionConfiguration,
};
use kerykeion_core::configuration::settings::BodyId;
use pyo3::prelude::*;

pub(crate) fn facade_longitude_crossing(
    owner: &Bound<'_, PyAny>,
    query: RawLongitudeCrossing,
    configuration: &PositionConfiguration,
    solar: bool,
) -> PyResult<f64> {
    let RawLongitudeCrossing {
        target,
        day,
        flags,
        backwards,
        tt,
    } = query;
    let owner = owner.cast::<LebSession>()?;
    if solar {
        let result = {
            owner.try_borrow_mut()?.backend.facade_solar_crossing(
                target,
                day,
                flags,
                backwards,
                configuration,
                tt,
            )
        };
        result.map_err(|error| match error {
            kerykeion_core::backend::libephemeris::RawSolarCrossingError::Diverged => {
                crate::convert::ephe::public_error(
                    owner.py(),
                    "Error",
                    "Solar crossing search diverged",
                )
            }
            kerykeion_core::backend::libephemeris::RawSolarCrossingError::Public(message) => {
                crate::convert::ephe::public_error(owner.py(), "Error", message)
            }
            kerykeion_core::backend::libephemeris::RawSolarCrossingError::MissingObserver {
                message,
                suggestion,
            } => crate::errors::leb_missing_observer(owner.py(), message, suggestion),
            kerykeion_core::backend::libephemeris::RawSolarCrossingError::Calculation(error) => {
                crate::errors::native_error(error, &[])
            }
        })
    } else {
        let result = {
            owner.try_borrow_mut()?.backend.facade_lunar_crossing(
                target,
                day,
                flags,
                backwards,
                configuration,
                tt,
            )
        };
        result.map_err(|error| match error {
            kerykeion_core::backend::libephemeris::RawLunarCrossingError::Diverged => {
                crate::convert::ephe::public_error(
                    owner.py(),
                    "Error",
                    "Moon crossing search diverged",
                )
            }
            kerykeion_core::backend::libephemeris::RawLunarCrossingError::Public(message) => {
                crate::convert::ephe::public_error(owner.py(), "Error", message)
            }
            kerykeion_core::backend::libephemeris::RawLunarCrossingError::MissingObserver {
                message,
                suggestion,
            } => crate::errors::leb_missing_observer(owner.py(), message, suggestion),
            kerykeion_core::backend::libephemeris::RawLunarCrossingError::Calculation(error) => {
                crate::errors::native_error(error, &[])
            }
        })
    }
}

pub(crate) fn facade_node_crossing(
    owner: &Bound<'_, PyAny>,
    day: f64,
    flags: i32,
    backwards: bool,
    configuration: &PositionConfiguration,
    tt: bool,
) -> PyResult<(f64, f64, f64)> {
    let owner = owner.cast::<LebSession>()?;
    let result = {
        owner.try_borrow_mut()?.backend.facade_node_crossing(
            day,
            flags,
            backwards,
            configuration,
            tt,
        )
    };
    result.map_err(|error| match error {
        kerykeion_core::backend::libephemeris::RawNodeCrossingError::Diverged => {
            crate::convert::ephe::public_error(
                owner.py(),
                "Error",
                "Moon node crossing search diverged",
            )
        }
        kerykeion_core::backend::libephemeris::RawNodeCrossingError::Public(message) => {
            crate::convert::ephe::public_error(owner.py(), "Error", message)
        }
        kerykeion_core::backend::libephemeris::RawNodeCrossingError::MissingObserver {
            message,
            suggestion,
        } => crate::errors::leb_missing_observer(owner.py(), message, suggestion),
        kerykeion_core::backend::libephemeris::RawNodeCrossingError::Calculation(error) => {
            crate::errors::native_error(error, &[])
        }
    })
}

pub(crate) fn facade_helio_crossing(
    owner: &Bound<'_, PyAny>,
    body: i32,
    query: RawLongitudeCrossing,
    configuration: &PositionConfiguration,
) -> PyResult<f64> {
    let owner = owner.cast::<LebSession>()?;
    let result = {
        owner
            .try_borrow_mut()?
            .backend
            .facade_helio_crossing(body, query, configuration)
    };
    result.map_err(|error| match error {
        kerykeion_core::backend::libephemeris::RawHelioCrossingError::Diverged => {
            crate::convert::ephe::public_error(
                owner.py(),
                "Error",
                "Heliocentric crossing search diverged",
            )
        }
        kerykeion_core::backend::libephemeris::RawHelioCrossingError::Public(message) => {
            crate::convert::ephe::public_error(owner.py(), "Error", message)
        }
        kerykeion_core::backend::libephemeris::RawHelioCrossingError::MissingObserver {
            message,
            suggestion,
        } => crate::errors::leb_missing_observer(owner.py(), message, suggestion),
        kerykeion_core::backend::libephemeris::RawHelioCrossingError::Calculation(error) => {
            crate::errors::native_error(error, &[])
        }
    })
}

pub(crate) fn facade_configured_crossing(
    owner: &Bound<'_, PyAny>,
    request: &ReturnCrossingRequest,
    solar: bool,
    body: Option<BodyId>,
) -> PyResult<f64> {
    let owner = owner.cast::<LebSession>()?;
    let result = {
        let owner = owner.try_borrow()?;
        match body {
            Some(body) => crossing::heliocentric(&owner.backend, request, body),
            None => crossing::longitude(&owner.backend, request, solar),
        }
    };
    result.map_err(|error| crate::errors::native_error(error, &[]))
}

pub(crate) fn facade_lunar_node_crossing(
    owner: &Bound<'_, PyAny>,
    day: f64,
) -> PyResult<LunarNodeCrossing> {
    let owner = owner.cast::<LebSession>()?;
    let result = { crossing::lunar_node(&owner.try_borrow()?.backend, day) };
    result.map_err(|error| crate::errors::native_error(error, &[]))
}
