//! Typed heliacal calls on the selected native owner.
use super::LebSession;
use kerykeion_core::backend::libephemeris::RawHeliacalError;
use kerykeion_core::backend::session::{HeliacalObservingConditions, RawHeliacalObservation};
use kerykeion_core::backend::{
    HeliacalAtmosphere, HeliacalEventKind, HeliacalObserver,
    events::heliacal::{self as policy, Convenience, Operation, Request, Response},
};
use pyo3::prelude::*;

/// Read the selected native service with the captured typed request.
/// The owner borrow ends before public errors and result objects are built.
/// Declared native public refusals retain their complete display text.
pub(crate) fn facade_raw_heliacal(
    owner: &Bound<'_, PyAny>,
    request: &Request,
) -> PyResult<kerykeion_core::Result<Response>> {
    let owner = owner.cast::<LebSession>()?;
    let result = {
        let owner = owner.try_borrow()?;
        match request.operation {
            Operation::Phenomena => owner
                .backend
                .heliacal_pheno_ut_raw(
                    request.day,
                    &request.name,
                    request.body,
                    request.event,
                    RawHeliacalObservation {
                        geopos: request.site,
                        atmosphere: request.atmosphere,
                        viewer: &request.observer,
                    },
                    request.flags,
                )
                .map(Response::Phenomena),
            Operation::Visibility => {
                let event = match request.event {
                    1 => HeliacalEventKind::Rising,
                    2 => HeliacalEventKind::Setting,
                    3 => HeliacalEventKind::EveningFirst,
                    _ => HeliacalEventKind::MorningLast,
                };
                owner
                    .backend
                    .heliacal_ut_raw(
                        request.day,
                        &request.name,
                        Some(request.body),
                        event,
                        HeliacalObservingConditions {
                            observer: HeliacalObserver {
                                longitude: request.site[0],
                                latitude: request.site[1],
                                altitude_m: request.site[2],
                            },
                            atmosphere: HeliacalAtmosphere {
                                pressure_mbar: request.atmosphere[0],
                                temperature_c: request.atmosphere[1],
                                humidity_pct: request.atmosphere[2],
                                extinction: request.atmosphere[3],
                            },
                            viewer_words: &request.observer,
                        },
                        request.flags,
                    )
                    .map(|result| {
                        let (a, b, c) = result.unwrap_or((0.0, 0.0, 0.0));
                        Response::Visibility(a, b, c)
                    })
                    .map_err(RawHeliacalError::Calculation)
            }
        }
    };
    match result {
        Ok(response) => Ok(Ok(response)),
        Err(RawHeliacalError::Public(message)) => Err(crate::convert::ephe::public_error(
            owner.py(),
            "Error",
            message,
        )),
        Err(RawHeliacalError::Calculation(error)) => Ok(Err(error)),
    }
}

/// Invoke the identical existing typed convenience service on the same owner.
pub(crate) fn facade_next_heliacal(
    owner: &Bound<'_, PyAny>,
    request: &Convenience,
) -> PyResult<kerykeion_core::Result<Option<f64>>> {
    let owner = owner.cast::<LebSession>()?;
    let result = { policy::next(&owner.try_borrow()?.backend, request) };
    Ok(result)
}
