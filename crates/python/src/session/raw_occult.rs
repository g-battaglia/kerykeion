//! Mechanical transport of existing explicit experimental occultation services.
use super::LebSession;
use kerykeion_core::backend::events::occultations::{Request, Response};
use kerykeion_core::backend::session::RawOccultationQuery;
use pyo3::prelude::*;

/// Invoke the original raw service on the existing owner, without a new
/// configuration, numerical operation, retry or alternate provider. The owner
/// borrow ends before error or public-object projection.
pub(crate) fn facade_raw_occultation(
    owner: &Bound<'_, PyAny>,
    request: &Request,
) -> PyResult<
    std::result::Result<Response, kerykeion_core::backend::libephemeris::RawOccultationError>,
> {
    let owner = owner.cast::<LebSession>()?;
    let response = {
        let owner = owner.try_borrow()?;
        match request {
            Request::Global {
                day,
                target,
                flags,
                filter,
                search,
            } => owner
                .backend
                .lun_occult_when_glob_raw(
                    RawOccultationQuery {
                        julian_day: *day,
                        body: target.body,
                        star_name: target.star.as_deref(),
                        flags: *flags,
                        backward: search.backward,
                        one_try: search.one_try,
                    },
                    *filter,
                )
                .map(|(kind, times)| Response::Global { kind, times }),
            Request::Local {
                day,
                target,
                site,
                flags,
                search,
            } => owner
                .backend
                .lun_occult_when_loc_raw(
                    RawOccultationQuery {
                        julian_day: *day,
                        body: target.body,
                        star_name: target.star.as_deref(),
                        flags: *flags,
                        backward: search.backward,
                        one_try: search.one_try,
                    },
                    (site[0], site[1], site[2]),
                )
                .map(|(kind, times, attributes)| Response::Local {
                    kind,
                    times,
                    attributes,
                }),
            Request::Where { day, target, flags } => owner
                .backend
                .lun_occult_where_raw(*day, target.body, target.star.as_deref(), *flags)
                .map(|(kind, geography, attributes)| Response::Where {
                    kind,
                    geography,
                    attributes,
                }),
        }
    };
    Ok(response)
}
