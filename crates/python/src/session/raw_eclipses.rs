//! Mechanical transport of the existing explicit experimental eclipse services.

use super::LebSession;
use kerykeion_core::backend::lunar::{Body, Request, Response};
use pyo3::prelude::*;

/// Call the existing raw service with the already admitted request. Each owner
/// borrow ends before its error is projected; no configuration, retry, search or
/// numerical rule is added by this explicit experimental transport.
pub(crate) fn facade_raw_eclipse(
    owner: &Bound<'_, PyAny>,
    request: &Request,
) -> PyResult<Response> {
    let owner = owner.cast::<LebSession>()?;
    match *request {
        Request::Global {
            body,
            day,
            flags,
            eclipse_type,
            backwards,
        } => {
            let result = {
                let owner = owner.try_borrow()?;
                match body {
                    Body::Solar => {
                        owner
                            .backend
                            .sol_eclipse_when_glob_raw(day, flags, eclipse_type, backwards)
                    }
                    Body::Lunar => {
                        owner
                            .backend
                            .lun_eclipse_when_raw(day, flags, eclipse_type, backwards)
                    }
                }
            };
            result
                .map(|(kind, times)| Response::Global { kind, times })
                .map_err(crate::errors::native_eclipse_error)
        }
        Request::Local {
            body,
            day,
            site,
            flags,
            backwards,
        } => {
            let result = {
                let owner = owner.try_borrow()?;
                match body {
                    Body::Solar => owner
                        .backend
                        .sol_eclipse_when_loc_raw(day, site, flags, backwards),
                    Body::Lunar => owner
                        .backend
                        .lun_eclipse_when_loc_raw(day, site, flags, backwards),
                }
            };
            result
                .map(|(kind, times, attributes)| Response::Local {
                    kind,
                    times,
                    attributes,
                })
                .map_err(crate::errors::native_eclipse_error)
        }
        Request::Where { day, flags } => {
            let result = {
                owner
                    .try_borrow()?
                    .backend
                    .sol_eclipse_where_raw(day, flags)
            };
            result
                .map(|(kind, geography, attributes)| Response::Where {
                    kind,
                    geography,
                    attributes,
                })
                .map_err(|error| crate::errors::native_error(error, &[]))
        }
        Request::How {
            body,
            day,
            site,
            flags,
        } => {
            let result = {
                let owner = owner.try_borrow()?;
                match body {
                    Body::Solar => owner.backend.sol_eclipse_how_raw(day, site, flags),
                    Body::Lunar => owner.backend.lun_eclipse_how_raw(day, site, flags),
                }
            };
            result
                .map(|(kind, attributes)| Response::How { kind, attributes })
                .map_err(|error| crate::errors::native_error(error, &[]))
        }
    }
}
