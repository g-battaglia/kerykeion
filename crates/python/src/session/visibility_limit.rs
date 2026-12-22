//! Typed limiting-magnitude call on the selected native owner.
use super::LebSession;
use kerykeion_core::backend::libephemeris::{RawStarError, RawVisibilityError};
use kerykeion_core::backend::session::RawHeliacalObservation;
use kerykeion_core::backend::stars::VisibilityRequest;
use pyo3::{prelude::*, types::PyModule};

/// Invoke the public native Session with the captured typed request.
/// The owner borrow ends before errors and Python results are constructed.
/// No retry or alternate provider is selected at this boundary.
pub(crate) fn facade_visibility_limit(
    owner: &Bound<'_, PyAny>,
    request: &VisibilityRequest,
) -> PyResult<(f64, [f64; 10])> {
    let owner = owner.cast::<LebSession>()?;
    let result = {
        let owner = owner.try_borrow()?;
        owner.backend.vis_limit_mag_raw(
            request.day,
            &request.name,
            request.body,
            RawHeliacalObservation {
                geopos: request.site,
                atmosphere: request.atmosphere,
                viewer: &request.observer,
            },
            request.flags,
        )
    };
    match result {
        Ok(result) => Ok(result),
        Err(RawVisibilityError::Public(message)) => Err(crate::convert::ephe::public_error(
            owner.py(),
            "Error",
            message,
        )),
        Err(RawVisibilityError::Star(RawStarError::NotFound {
            message,
            search_type,
        })) => {
            let class = PyModule::import(owner.py(), "kerykeion.ephemeris_backend.backend")?
                .getattr("StarNotFoundError")?;
            Err(PyErr::from_value(class.call1((
                message,
                request.name.as_str(),
                search_type,
            ))?))
        }
        Err(RawVisibilityError::Star(error)) => Err(crate::errors::native_star_error(error)),
    }
}
